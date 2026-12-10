//! A thread's collection of its pages (C511; `TODO.md` §54, a collector's
//! fourth step): Bartlett's mostly-copying collector, over objects of
//! Fixpt's layout, read by their headers alone (`laid`).
//!
//! - **The roots** (`roots::roots_from`) are ambiguous, each a word that
//!   may be a pointer: the registers and stack, the thread's owned blocks
//!   and thread locals, and its kept objects and an ended thread's, whole. An allocation one
//!   reaches is pinned, its page with it: nothing on a pinned page moves.
//!   So is the allocation before a word that is an allocation's first, as
//!   an object's word with no suffix points one past it.
//! - **A constant's** every allocation it reaches is pinned, not only the
//!   first: any thread may read it, as it runs.
//! - **The heap's words are precise**: an object's fields, each a Fixpt
//!   word, found by its header. Cheney's copy (C523): each field of what
//!   is reached is taken in turn; its target, if on a page of this
//!   thread's that nothing pins, copied to a new page (once: a forwarding
//!   word left in its first, Fixpt's tag 7, as `kcrt-core`'s collector
//!   and Fixpt's leave one), the field made to point at the copy, its
//!   offset into its allocation kept; else marked and scanned in place.
//!   The copies are scanned in the order made, Cheney's queue.
//! - **Other threads run as one collects** (C512): a live thread's object
//!   is read, never written, and what it holds of this thread's pinned;
//!   an ended thread's is written where it points to what moved, never
//!   moved. What another thread may reach of this one's is pinned whole,
//!   as a constant's is: what crosses is transmissible, never written, so
//!   it is what the other threads' lists (`roots::Reach`) reach, and what
//!   shared kept objects hold (a mailbox's messages, an I-cell's value,
//!   a group's failure closure). And each collection tells what it found
//!   the thread reaching of others', for theirs: each object of
//!   another's, the first on each path from the thread's own.
//! - **The pages copied from** are given back (`space::end_collection`);
//!   the string cursor, keyed by address, forgotten. A large object is
//!   never moved, and freed once no collection of its thread's reaches it
//!   (C513); so is what kayak-rt keeps (a continuation, a mailbox, an
//!   eq table: `roots::kept_collected`), found where a word reaches it, a
//!   root's ambiguous one or a plain word of an object (C508), as each
//!   thread's list tells what it reaches of another's. An ended thread's
//!   pages are the next collecting thread's (`space::adopt_orphans`).
//!
//! Every pin is known before anything moves (Bartlett's): the ambiguous
//! roots first, and what every kept object of this thread's holds (one
//! may be found late, by a field the copy reaches, and what it holds must
//! not have moved by then; a dead one's float a collection longer).

use crate::laid;
use crate::roots::{Gathered, KeptAt, KeptIndex};
use crate::space::{self, View, Whose};
use std::collections::HashSet;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

/// Fixpt's forwarding word's tag.
const TAG_FORWARD: u64 = kayak_layout::tag("forward");
const TAG_MASK: u64 = kayak_layout::TAG_MASK;
const TAG_PAIR: u64 = kayak_layout::tag("pair");
const TAG_OBJECT: u64 = kayak_layout::tag("bloblet");
/// A suffix ref (Fixpt's tag `010`, §63 step 6a.2, C747): a pointer into
/// a bloblet's suffix, its owner's suffix's address less the heap's
/// range's base in bits 3..37 (so that adding the distance its owner
/// moved moves it, as a pointer's word), its byte offset above.
const TAG_SUFFIX_REF: u64 = kayak_layout::tag("suffix-ref");
const SUFFIX_OWNER_FIELD: u64 = ((1u64 << kayak_layout::value::SUFFIX_OWNER_BITS) - 1) << 3;

/// A suffix ref's owner's suffix's address (C747): as a bloblet pointer's
/// word less its tag.
#[inline]
pub fn suffix_at(w: u64) -> usize {
    crate::range::base().unwrap_or(0) + (w & SUFFIX_OWNER_FIELD) as usize
}

/// The address a pointer word names, as an object pointer's: a bloblet
/// pointer's less its tag, a suffix ref's owner's suffix's (C747); `None`
/// of a word of another tag (a pair's is its own).
#[inline]
fn object_word_at(w: u64) -> Option<usize> {
    match w & TAG_MASK {
        TAG_OBJECT => Some((w & !TAG_MASK) as usize),
        TAG_SUFFIX_REF => Some(suffix_at(w)),
        _ => None,
    }
}
const TAG_HEADER: u64 = kayak_layout::tag("header");

/// Addresses, hashed by a multiply: they are spread already.
#[derive(Default)]
struct Addresses(u64);

impl Hasher for Addresses {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(8) ^ u64::from(b)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }
    fn write_usize(&mut self, n: usize) {
        self.0 = (self.0 ^ n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

type Set<T> = HashSet<T, BuildHasherDefault<Addresses>>;

/// What a collection needs of the runtime whose heap it is (C540; the
/// plan's step 3): its roots, gathered as it finds them (kayak-rt's
/// conservative stacks, its kept blocks, its constants and its threads'
/// lists), and what it is told after. The collector was kayak-rt's
/// (`obj::collect`, C511-C524); its objects' format is Fixpt's, one, so
/// that the runtimes differ only here.
pub trait Host: Sync + 'static {
    /// The registers spilled into `saved`, in the caller's frame.
    fn spill(&self, saved: &mut [usize; 12]);
    /// The roots, the stack read from `from` up.
    fn roots(&self, saved: &[usize; 12], from: usize) -> Gathered;
    /// What this thread reaches of others' kept blocks, for their
    /// collections; its list's length as the collection began.
    fn reported(&self, report: Vec<usize>, from: usize, minor: bool);
    /// This thread's kept blocks that no word reached (`reached` says),
    /// retired.
    fn retire(&self, reached: &dyn Fn(usize) -> bool);
    /// The thread's kept blocks, how many and their bytes, for a report.
    fn kept_extent(&self) -> (usize, usize);
    /// Whether its roots are all exact, so that nothing is pinned.
    fn exact(&self) -> bool {
        false
    }
}

static HOST: std::sync::OnceLock<&'static dyn Host> = std::sync::OnceLock::new();

std::thread_local! {
    /// A thread's own runtime, before the process's (K8 step 1e3: `kc
    /// run`'s program on a thread of its own, its roots exact as a built
    /// one's, in kc's process, whose roots are kayak-rt's).
    static THREAD_HOST: std::cell::Cell<Option<&'static dyn Host>> = const { std::cell::Cell::new(None) };
}

/// The runtime whose heap this is, from now on (once).
#[inline]
pub fn set_host(h: &'static dyn Host) {
    let _ = HOST.set(h);
}

/// The runtime of this thread's heap, from now on, before the process's.
#[inline]
pub fn set_thread_host(h: &'static dyn Host) {
    THREAD_HOST.set(Some(h));
}

/// Whether a runtime has given its roots: without one, no collection.
#[inline]
pub fn hosted() -> bool {
    HOST.get().is_some() || THREAD_HOST.get().is_some()
}

fn host() -> &'static dyn Host {
    THREAD_HOST.get().unwrap_or_else(|| {
        *HOST
            .get()
            .expect("a collection with no runtime's roots (`collect::set_host`)")
    })
}

/// A collection's count, for a test or a report.
static COLLECTIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[inline]
pub fn collections() -> u64 {
    COLLECTIONS.load(std::sync::atomic::Ordering::Relaxed)
}

/// What the thread's last collection did.
#[derive(Clone, Copy, Default, Debug)]
pub struct Last {
    pub reached: usize,
    pub moved: usize,
    pub pinned_pages: usize,
    pub freed_pages: usize,
}

thread_local!(static LAST: std::cell::Cell<Last> = const { std::cell::Cell::new(Last { reached: 0, moved: 0, pinned_pages: 0, freed_pages: 0 }) });

#[inline]
pub fn last() -> Last {
    LAST.get()
}

/// A collection of this thread's pages, now. Its frame a small one, a
/// safepoint's, as `roots::reached`'s: the registers spilled there, the
/// stack read from there.
#[inline(never)]
pub fn collect() {
    let _pause = crate::pauses::begin(crate::pauses::Kind::Major);
    // A cycle under way finished first (C581): its marks are on the pages
    // a whole collection would mark too.
    cycle_complete();
    collect_as(false);
}

/// A minor collection of this thread's pages, now (TODO §54 step 4b's
/// (d)): its young pages alone, its old objects neither followed nor
/// moved; the slots the barrier noted, and the fields of what it adopted
/// since its last collection, roots that are made to point where what
/// they hold went. Its thread's alone: no other thread reads its objects.
#[inline(never)]
pub fn collect_minor() {
    let _pause = crate::pauses::begin(crate::pauses::Kind::Minor);
    collect_as(true);
}

#[inline(never)]
fn collect_as(minor: bool) {
    let mut saved = [0usize; 12];
    host().spill(&mut saved);
    let saved = std::hint::black_box(saved);
    collect_from(&saved, std::ptr::from_ref(&saved).addr(), minor);
    std::hint::black_box(&saved);
}

#[inline(never)]
fn collect_from(saved: &[usize; 12], from: usize, minor: bool) {
    let mut timer = Timer::start();
    let remembered = space::remembered_len();
    space::begin_collection();
    // A major one traces anew what points to void pages (C778).
    if !minor {
        space::void_major_begin();
    }
    // A major one sweeps the shared space's pages (K8): nothing made on one
    // as it runs, nor after on one it reached nothing on.
    if !minor {
        space::shared_bump_reset();
    }
    // What threads ended with no heir left (a process's pages), this
    // thread's to collect from now.
    space::adopt_orphans();
    // A minor collection's: the young large objects; the slots the barrier
    // noted (the store buffer emptied at the collection's end), and each
    // field of what was adopted since the last collection (old, and what
    // they hold of this thread's young objects no barrier saw).
    let young_large: Set<usize> = if minor {
        space::young_large().into_iter().collect()
    } else {
        Set::default()
    };
    // A minor one as a cycle marks (C638): what the barrier logged that
    // points to a young object dropped. A young object was made since the
    // cycle began (which began with a minor one), live by the snapshot's
    // rule, so shading it is nothing; and this collection may move it, or
    // find it dead and clear it, which leaves no word of the log to it
    // that the next slice could follow (found by
    // tests/kc/tasks/many-cells.fx under `KAYAK_GC_STRESS=1`).
    if minor && space::is_marking() {
        let view = View::new();
        space::retain_overwritten(|w| {
            target_word(&view, w).is_none_or(|t| !young(&view, &young_large, t))
        });
    }
    let mut noted = if minor {
        space::remembered()
    } else {
        Vec::new()
    };
    if minor && stats_on() {
        remembered_census(&View::new(), &noted);
    }
    let mut placed_slots: Vec<usize> = Vec::new();
    let mut placed_ranges: Vec<(usize, usize)> = Vec::new();
    if minor {
        let view = View::new();
        let (pages, large) = space::received();
        let mut field = |a: usize| {
            each_object(&view, a, |o| {
                for f in o.fields {
                    noted.push(std::ptr::from_ref(f).addr());
                }
            });
        };
        for (c, p) in pages {
            c.each_start(p, &mut field);
        }
        for a in large {
            field(a);
        }
        // What was placed since the last collection (C767): only past each
        // page's mark, the rest scanned before or noted by the barrier.
        // Its fields apart (C771): each an old object's of this thread's,
        // taken without the lookups a noted slot needs, and not sorted
        // with them; a noted slot in such a range dropped instead.
        for (c, p, from) in space::placed_new() {
            let page_end = (from & !(space::PAGE_BYTES - 1)) + space::PAGE_BYTES;
            placed_ranges.push((from, page_end));
            c.each_start(p, |a| {
                if a >= from {
                    each_object(&view, a, |o| {
                        for f in o.fields {
                            placed_slots.push(std::ptr::from_ref(f).addr());
                        }
                    });
                }
            });
        }
    }
    // Each slot once: one noted twice would be read, the second time,
    // pointing into to-space.
    noted.sort_unstable();
    noted.dedup();
    if !placed_ranges.is_empty() {
        placed_ranges.sort_unstable();
        noted.retain(|&slot| {
            let i = placed_ranges.partition_point(|&(from, _)| from <= slot);
            i == 0 || slot >= placed_ranges[i - 1].1
        });
    }
    if minor && slots_on() {
        slots_census(&View::new(), &young_large, &noted);
    }
    let roots: Gathered = host().roots(saved, from);
    let mine = space::my_pages();
    // A major one's large objects at its start: one it makes as it runs (a
    // copy of an object past a page's quarter that native code made in a
    // page) is one it reached.
    let large_at_start: Set<usize> = if minor {
        Set::default()
    } else {
        View::new().my_large().collect()
    };
    let unsettled = space::unsettled();
    // The worker's buffer (K8 step 1d1), what the barrier noted since of
    // the shared space's slots with it.
    let buffer = space::shared_buffer_take(&View::new());
    if space::verifying() {
        verify_barrier(&View::new(), &mine, &unsettled);
        verify_shared(&View::new(), &mine, &buffer);
    }
    timer.lap();
    let young_at_start = if minor {
        mine.iter().filter(|&&(c, p)| c.is_young(p)).count()
    } else {
        0
    };
    let mut m = Mark {
        view: View::new(),
        kept: &roots.kept,
        kept_reached: Set::default(),
        kept_whole: Set::default(),
        kept_work: Vec::new(),
        marked: 0,
        others: Set::default(),
        pinned: Set::default(),
        work: Vec::new(),
        whole: Set::default(),
        noting: false,
        report: Set::default(),
        found: Vec::new(),
        found_kept: Vec::new(),
        fields: Vec::new(),
        minor,
        young_large: &young_large,
        moving: false,
        checked: space::verifying(),
        copies: Vec::new(),
        copy_dests: Vec::new(),
        dest: 0,
        evacuated_words: 0,
        scanned: Vec::new(),
        page_scan: 0,
        last_page: 0,
        dfs: std::collections::VecDeque::new(),
        moved_words: 0,
        snapshot: None,
        summarizing: summarizing(),
        evacuating: false,
        shared_copies: Vec::new(),
        bound_work: Vec::new(),
        buffered: Vec::new(),
    };
    // The pins, every one before anything moves (Bartlett's): first what
    // every thread may read, and what another may take as this one runs
    // (C512), each allocation it reaches pinned: the constants, what
    // shared kept objects hold, the other threads' lists.
    for &w in &roots.constants {
        m.ambiguous(w, Way::Whole);
    }
    m.drain_whole();
    let constants = m.pinned.len();
    m.noting = true;
    for &w in &roots.shared {
        m.ambiguous(w, Way::Whole);
    }
    m.drain_whole();
    m.noting = false;
    // Then the ambiguous roots, each allocation one reaches pinned and
    // queued to be scanned in place, not yet followed.
    let mut pins = [m.pinned.len(); 5];
    for (i, &w) in roots.words.iter().enumerate() {
        m.ambiguous(w, Way::Own);
        for (k, &e) in roots.ends.iter().enumerate() {
            if i + 1 == e {
                pins[k + 1] = m.pinned.len();
            }
        }
    }
    pins[4] = m.pinned.len();
    // And what this thread's kept objects hold, by ambiguous words too:
    // one may be found only by a field the copy reaches, late, and what
    // it holds must not have moved by then. A minor collection, which
    // follows no old object that may reach one, takes each as a root; a
    // major one only pins what each holds, and scans one only once a word
    // reaches it, which is what frees one no word does (C513).
    let kept_mine: Vec<_> = roots.kept.mine_unshared().collect();
    for k in kept_mine {
        if minor {
            m.kept_visit(k, Way::Own);
        } else {
            k.words(&mut |w| m.pin_word(w));
        }
    }
    m.drain_kept();
    if crate::frames::on() {
        let pinned = m.pinned.len();
        crate::frames::census(
            from,
            &roots.words[..roots.ends[0]],
            minor,
            pinned,
            |w, out| {
                m.word_pages(w, |_, k| out.push(k));
            },
        );
    }
    if verbose() {
        eprintln!(
            "kayak: pinned pages: constants {}, shared {}, stack {}, owned {}, kept {}, locals {}, kept objects {}; words: stack {}, owned {}, kept {}, shared {}; others' objects reached {}",
            constants,
            pins[0] - constants,
            pins[1] - pins[0],
            pins[2] - pins[1],
            pins[3] - pins[2],
            pins[4] - pins[3],
            m.pinned.len() - pins[4],
            roots.ends[0],
            roots.ends[1] - roots.ends[0],
            roots.ends[2] - roots.ends[1],
            roots.shared.len(),
            m.report.len(),
        );
    }

    // From-space: this thread's pages that nothing pins, but those adopted
    // that a collection on another thread may still write. A major one
    // that moves nothing (`marking`, C580) has none: what it reaches is
    // marked and scanned in place, and what it does not, swept below.
    let in_place = !minor && marking();
    // A major one copies a space's pages (C775) into new ones of the space:
    // none bumped into now.
    if !minor && !in_place {
        space::placed_bumps_reset();
    }
    let from_pages: Vec<_> = mine
        .iter()
        .copied()
        .filter(|&(c, p)| {
            let k = space::page_key(c, p);
            !in_place
                && !m.pinned.contains(&k)
                && !unsettled.contains(&k)
                && !c.is_shared(p)
                // A region constant's space (C765): copied from by a major
                // one since C775, each copy made in its space again; not a
                // place a program made (C778), whose pages are given again
                // as it closes.
                && !c.is_transient(p)
                && (!minor || c.is_young(p))
        })
        .collect();
    for &(c, p) in &from_pages {
        c.set_from(p, true);
    }
    timer.lap();

    // Cheney's copy: each field of what is reached, copied if its target
    // is in from-space (once, a forwarding word left in its first word),
    // made to point where its target went as it is scanned; each copy
    // scanned in its turn.
    m.moving = true;
    // A minor collection's first phase (K8 step 1d1): what the buffer
    // reaches young copied into the shared space, before any other root
    // moves what it reaches into the worker's pages; what it leaves
    // buffered then taken as roots (a young object pinned, or large, that
    // only a shared object reaches, kept).
    if minor {
        m.promote(&buffer);
        for slot in m.buffered.clone() {
            // SAFETY: a slot of a shared object of this thread's, read.
            let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
            let new = m.field(w, Way::Own);
            if new != w {
                // SAFETY: as above, written by this thread alone.
                unsafe { space::word_mut(&m.view, slot).write(new) };
            }
        }
    }
    // A minor collection's noted slots first, each of an old object of
    // this thread's (a young one's is scanned as its object is), taken as
    // a field is. A slot no longer of the space (an arena's dropped, a
    // stack's) left.
    let evacuate = minor && space::evacuate_to_holder();
    for &slot in &noted {
        // A placed page's slot (C771): of an old object of this thread's,
        // its page says, taken without finding the object.
        let placed_mine = m
            .view
            .page_of(slot)
            .is_some_and(|(c, p)| c.is_placed(p) && m.view.whose_page(c, p) == Whose::Mine);
        let o = if placed_mine {
            None
        } else {
            let Some(o) = m.view.object_of(slot) else {
                continue;
            };
            Some(o)
        };
        // What it holds young evacuated to its space (C773): a placed
        // page's, or a placed large object's.
        m.dest = if !evacuate {
            0
        } else if placed_mine {
            m.view
                .page_of(slot)
                .map_or(0, |(c, p)| space::space_of_page(c, p))
        } else {
            o.filter(|&o| m.view.page_of(o).is_none())
                .map_or(0, space::space_of_large)
        };
        if let Some(o) = o {
            if young(&m.view, &young_large, o) {
                continue;
            }
            if m.view.whose_of(o) != Whose::Mine {
                // An ended thread's object a store wrote (C585): told to the
                // summaries, as evacuation writes it too.
                if m.summarizing && m.view.whose_of(o) == Whose::Dead {
                    // SAFETY: a word of an allocation of the space, read.
                    let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
                    summarize(&m.view, slot, w);
                }
                continue;
            }
        }
        // SAFETY: a word of an allocation of this thread's, read.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        let new = m.field(w, Way::Own);
        if new != w {
            // SAFETY: as above, the slot written, by this thread alone.
            unsafe { space::word_mut(&m.view, slot).write(new) };
        }
        if m.summarizing {
            summarize(&m.view, slot, new);
        }
        m.dest = 0;
    }
    // What was placed since the last collection, each field (C771).
    for &slot in &placed_slots {
        m.dest = if evacuate {
            m.view
                .page_of(slot)
                .map_or(0, |(c, p)| space::space_of_page(c, p))
        } else {
            0
        };
        // SAFETY: a field of an object this thread placed, read.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        let new = m.field(w, Way::Own);
        if new != w {
            // SAFETY: as above, the slot written, by this thread alone.
            unsafe { space::word_mut(&m.view, slot).write(new) };
        }
        if m.summarizing {
            summarize(&m.view, slot, new);
        }
    }
    m.dest = 0;
    // The exact roots (C542: native code's frames and cells), each taken
    // as a field is: what only they reach moves.
    for &slot in &roots.exact {
        // SAFETY: a slot off the heap the host gave, live while the
        // collection runs (a frame below it on this thread's stack, a
        // global's cell), read and written by this thread alone.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        let new = m.field(w, Way::Own);
        if new != w {
            // SAFETY: as above.
            unsafe { std::ptr::with_exposed_provenance_mut::<u64>(slot).write(new) };
        }
    }
    m.cheney();
    timer.lap();
    // The buffer it leaves: a minor one's, its first phase's; a major
    // one's, what it was of objects it reached (it moves none there).
    let buffer_left_now = if minor {
        std::mem::take(&mut m.buffered)
    } else {
        forget_bound();
        buffer_left(&m.view, buffer, |o| {
            shared_kept()
                || match m.view.page_of(o) {
                    Some((c, _)) => c.is_marked(o),
                    None => m.others.contains(&o),
                }
        })
    };

    space::evacuated(m.evacuated_words);
    let Mark {
        view,
        marked,
        others,
        pinned,
        report,
        kept_reached,
        copies,
        moved_words,
        ..
    } = m;
    let moved = copies.len();
    if layout_on() {
        layout_census(&view, &copies, minor);
    }
    drop(copies);
    // What this thread reaches of others', for their collections; not
    // moved by this one, so told now.
    // A minor collection follows no old object, so what one of them
    // reaches of others' kept objects it does not find: added to the list.
    host().reported(report.into_iter().collect(), roots.reach_from, minor);
    // This thread's large objects not reached, freed (once no collection
    // running may read them); by a minor collection, its young ones alone;
    // by a major one, of those it began with (a copy it made it reached).
    space::free_large(|a| {
        others.contains(&a)
            || (shared_kept() && view.is_shared_large(a))
            || if minor {
                !young_large.contains(&a)
            } else {
                !large_at_start.contains(&a)
            }
    });
    // Each allocation left on a page it pinned that it did not reach,
    // dead: its fields cleared (fixnum 0), so that a stale word that
    // reaches it later (an ambiguous root's) keeps nothing more alive and
    // reads no word into a page freed and taken again since. Not on a
    // page adopted that another collection may still write.
    // Each mark cleared too, so that none is left for the next collection
    // to take as reached: made only on a page pinned, an unsettled one, or
    // one of to-space (an object reached in place there). A major one that
    // moves nothing sweeps every page so (C580): one with nothing marked
    // freed whole, the rest kept, their dead objects cleared.
    let mut swept: Vec<(&'static space::Chunk, usize)> = Vec::new();
    // The shared space's pages (K8), never copied from: a major one marks
    // what it reaches there in place and sweeps them as it sweeps a page
    // pinned, one with nothing reached freed.
    let mut shared_swept: Vec<(&'static space::Chunk, usize)> = Vec::new();
    let mut occupancy: Vec<(u32, usize)> = Vec::new();
    let from_keys: Set<(usize, usize)> = from_pages
        .iter()
        .map(|&(c, p)| space::page_key(c, p))
        .collect();
    for &(c, p) in &mine {
        let k = space::page_key(c, p);
        if unsettled.contains(&k) {
            c.clear_marks(p);
        }
        let shared = !minor && c.is_shared(p);
        // A region constant's space's page (C765) left in place, a pinned
        // one or every one as a major one marks in place: swept as the
        // shared space's is; one copied from (C775) is from-space.
        let placed = !minor && c.is_placed(p) && !from_keys.contains(&k);
        if unsettled.contains(&k) || !(pinned.contains(&k) || in_place || shared || placed) {
            continue;
        }
        if shared && shared_kept() {
            c.clear_marks(p);
            continue;
        }
        if placed && stats_on() {
            // Each space's pages and live words, as this major leaves them
            // (C774).
            let mut words = 0;
            c.each_start(p, |a| {
                if c.is_marked(a) {
                    let mut end = a;
                    each_object(&view, a, |o| end = o.end);
                    words += (end - a) / 8;
                }
            });
            occupancy.push((space::space_of_page(c, p), words));
        }
        if (shared || placed) && !in_place {
            let mut live = false;
            c.each_start(p, |a| live |= c.is_marked(a));
            if !live {
                c.clear_marks(p);
                shared_swept.push((c, p));
                continue;
            }
        }
        if in_place {
            let mut live = false;
            c.each_start(p, |a| live |= c.is_marked(a));
            if !live {
                swept.push((c, p));
                continue;
            }
        }
        c.each_start(p, |a| {
            if c.is_marked(a) {
                return;
            }
            each_object(&view, a, |o| {
                for f in o.fields {
                    // SAFETY: a field of a dead object of this thread's
                    // page, which no one reads but a stale word's
                    // collection.
                    unsafe {
                        space::word_mut(&view, std::ptr::from_ref(f).addr()).write(0);
                    }
                }
            });
        });
        c.clear_marks(p);
    }
    // To-space: the pages taken since the collection began, after those it
    // began with.
    let now = space::my_pages();
    debug_assert!(
        now.len() >= mine.len(),
        "a page given up as a collection runs"
    );
    for &(c, p) in &now[mine.len().min(now.len())..] {
        c.clear_marks(p);
        // A space's copies, each live (C775).
        if !minor && c.is_placed(p) && stats_on() {
            let mut words = 0;
            c.each_start(p, |a| {
                let mut end = a;
                each_object(&view, a, |o| end = o.end);
                words += (end - a) / 8;
            });
            occupancy.push((space::space_of_page(c, p), words));
        }
    }
    if !occupancy.is_empty() {
        occupancy_note(&occupancy);
    }
    for &(c, p) in &from_pages {
        c.set_from(p, false);
    }
    let mut from_pages = if in_place { swept } else { from_pages };
    from_pages.extend(shared_swept);
    LAST.set(Last {
        reached: marked + others.len() + moved,
        moved,
        pinned_pages: pinned.len(),
        freed_pages: from_pages.len(),
    });
    if verbose() {
        let l = LAST.get();
        let (kn, kb) = host().kept_extent();
        let (_, pages, large) = space::extent();
        eprintln!(
            "kayak: collected: {} reached, {} moved, {} pages pinned, {} freed; space {} pages, large {} B; kept {} objects, {} B; young pages at its start {}{}",
            l.reached,
            l.moved,
            l.pinned_pages,
            l.freed_pages,
            pages,
            large,
            kn,
            kb,
            young_at_start,
            // A thread named (`kc run`'s program's, `kc-program`), so
            // named: whose collections pin nothing (K8 step 1e3).
            std::thread::current()
                .name()
                .map(|n| format!("; thread {n}"))
                .unwrap_or_default()
        );
    }
    space::end_collection(&from_pages, minor);
    space::shared_buffer_set(buffer_left_now);
    if minor && stats_on() {
        let r = Ordering::Relaxed;
        STATS.minor_young_pages.fetch_add(young_at_start as u64, r);
        STATS.minor_moved_words.fetch_add(moved_words as u64, r);
        let pinned_young = mine
            .iter()
            .filter(|&&(c, p)| pinned.contains(&space::page_key(c, p)))
            .count();
        STATS.minor_pinned_pages.fetch_add(pinned_young as u64, r);
    }
    // What this thread keeps that no word reached (what was kept since
    // the roots were read, left), freed once no collection running may
    // scan it: after the collection, as a drop may allocate. Not after a
    // minor one, which takes every one as a root.
    if !minor {
        host().retire(&|k| {
            kept_reached.contains(&k) || roots.kept.find(k).is_none_or(|i| i.start != k || !i.mine)
        });
    }
    COLLECTIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    timer.lap();
    let last = LAST.get();
    timer.done(&last, roots.ends[0], remembered, minor);
}

/// The verifier's (`space::verifying`), as a collection begins: every old
/// object of this thread's, each field of it pointing to a young object of
/// the thread's a slot the barrier noted; but what was adopted since the
/// last collection (`space::received`: what it holds of this thread's
/// young objects no barrier saw), and a page adopted still unsettled.
#[inline(never)]
#[cold]
fn verify_barrier(
    view: &View,
    mine: &[(&'static space::Chunk, usize)],
    unsettled: &std::collections::HashSet<(usize, usize)>,
) {
    let remembered: Set<usize> = space::remembered().into_iter().collect();
    let young_large: Set<usize> = space::young_large().into_iter().collect();
    let (got, got_large) = space::received();
    let got: Set<(usize, usize)> = got
        .into_iter()
        .map(|(c, p)| space::page_key(c, p))
        .collect();
    let got_large: Set<usize> = got_large.into_iter().collect();
    // A placed page's objects past its mark, new (C767), as a received
    // page's are: what they hold no barrier saw.
    let placed: std::collections::HashMap<(usize, usize), usize> = space::placed_new()
        .into_iter()
        .map(|(c, p, from)| (space::page_key(c, p), from))
        .collect();
    let check = |a: usize| {
        each_object(view, a, |o| {
            for f in o.fields {
                let slot = std::ptr::from_ref(f).addr();
                if let Some(t) = target(view, *f)
                    && young(view, &young_large, t)
                    && view.whose_of(t) == Whose::Mine
                    && !remembered.contains(&slot)
                {
                    missed(a, slot, t);
                }
            }
        });
    };
    for &(c, p) in mine {
        let k = space::page_key(c, p);
        if c.is_young(p) || got.contains(&k) || unsettled.contains(&k) {
            continue;
        }
        if let Some(&from) = placed.get(&k) {
            c.each_start(p, |a| {
                if a < from {
                    check(a)
                }
            });
            continue;
        }
        c.each_start(p, check);
    }
    for a in view.my_large() {
        if !young_large.contains(&a) && !got_large.contains(&a) {
            check(a);
        }
    }
}

/// The remembered set's census (C768, `KAYAK_GC_STATS`): the slots each
/// minor collection's store buffer held, by where each is: an old page of
/// the heap's, a region constant's space (by its name), the shared space's,
/// a large object, or no page of the heap (a stack, an arena, a kept
/// block); summed over the run.
/// Where the remembered slots were, over all minor collections (C768):
/// by `WHERE_*`, or a region constant's space's number past `WHERE_SPACE`;
/// named as it is said (C771: a name made for each slot cost a cold build
/// of kc's 14 ms, its `@q` tables placed).
static REMEMBERED_WHERE: std::sync::Mutex<Vec<(u32, u64)>> = std::sync::Mutex::new(Vec::new());
const WHERE_OLD: u32 = 0;
const WHERE_SHARED: u32 = 1;
const WHERE_LARGE: u32 = 2;
const WHERE_NONE: u32 = 3;
const WHERE_SPACE: u32 = 4;

fn where_name(k: u32) -> String {
    match k {
        WHERE_OLD => "old pages".to_string(),
        WHERE_SHARED => "shared".to_string(),
        WHERE_LARGE => "large objects".to_string(),
        WHERE_NONE => "no page (stacks, arenas, blocks)".to_string(),
        _ => format!("@{}", space::space_name(k - WHERE_SPACE)),
    }
}

fn remembered_census(view: &View, slots: &[usize]) {
    let mut counts: Vec<(u32, u64)> = Vec::new();
    for &slot in slots {
        let k = match view.page_of(slot) {
            Some((c, p)) if c.is_placed(p) => WHERE_SPACE + space::space_of_page(c, p),
            Some((c, p)) if c.is_shared(p) => WHERE_SHARED,
            Some(_) => WHERE_OLD,
            None if view.object_of(slot).is_some() => WHERE_LARGE,
            None => WHERE_NONE,
        };
        match counts.iter_mut().find(|(n, _)| *n == k) {
            Some((_, c)) => *c += 1,
            None => counts.push((k, 1)),
        }
    }
    let mut all = REMEMBERED_WHERE.lock().unwrap_or_else(|e| e.into_inner());
    for (k, n) in counts {
        match all.iter_mut().find(|(m, _)| *m == k) {
            Some((_, c)) => *c += n,
            None => all.push((k, n)),
        }
    }
}

const ORDER_CDR: u8 = 1;
const ORDER_MOON: u8 = 2;
const ORDER_DFS: u8 = 4;
const ORDER_PAYLOAD: u8 = 8;
const DFS_DEPTH: usize = 64;
const KIND_SUM: u64 = kayak_layout::layout::kind("sum") as u64;

/// The copy's order (C776), fixed as kayak-heap is built:
/// `KAYAK_GC_ORDER_BUILD`, words of `cdr`, `moon`, `dfs` joined by `+`;
/// else Cheney's, every test of it folded away, the loop as before.
const COPY_ORDER: u8 = match option_env!("KAYAK_GC_ORDER_BUILD") {
    Some(v) => order_of(v.as_bytes()),
    None => 0,
};

const fn order_of(v: &[u8]) -> u8 {
    let mut order = 0;
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j < v.len() && v[j] != b'+' {
            j += 1;
        }
        order |= match (j - i, v[i]) {
            (3, b'c') => ORDER_CDR,
            (4, b'm') => ORDER_MOON,
            (3, b'd') => ORDER_DFS,
            (7, b'p') => ORDER_PAYLOAD,
            _ => 0,
        };
        i = j + 1;
    }
    order
}

#[inline(always)]
const fn copy_order() -> u8 {
    COPY_ORDER
}

/// `KAYAK_GC_LAYOUT=1` (C776): after each collection, for each pointer from
/// one of its copies to another, how far apart the two are: within a cache
/// line (64 bytes), an OS page (4 KB), a heap page (32 KB), or farther,
/// and whether the target comes after its holder (as a walk from the root
/// reads it) or before. How well the copy's order lays out what was
/// reached together, apart from what any traversal of it costs. A pass of
/// its own after Cheney's loop: nothing added to the loop.
fn layout_on() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("KAYAK_GC_LAYOUT").is_ok_and(|v| v != "0"))
}

/// By bucket (line, OS page, heap page, farther), then after / before; the
/// minors' and the majors' apart.
static LAYOUT: [[AtomicU64; 8]; 2] = [const { [const { AtomicU64::new(0) }; 8] }; 2];

fn layout_census(view: &View, copies: &[usize], minor: bool) {
    let set: Set<usize> = copies.iter().copied().collect();
    let mut n = [0u64; 8];
    for &a in copies {
        each_object(view, a, |o| {
            for f in o.fields {
                let Some(t) = target_word(view, *f) else {
                    continue;
                };
                if !set.contains(&t) {
                    continue;
                }
                let from = std::ptr::from_ref(f).addr();
                let d = from.abs_diff(t);
                let b = if d < 64 {
                    0
                } else if d < 4096 {
                    1
                } else if d < space::PAGE_BYTES {
                    2
                } else {
                    3
                };
                n[b * 2 + usize::from(t < from)] += 1;
            }
        });
    }
    let k = usize::from(!minor);
    for (i, c) in n.iter().enumerate() {
        LAYOUT[k][i].fetch_add(*c, Ordering::Relaxed);
    }
}

fn layout_report() {
    for (k, name) in [(0, "minors"), (1, "majors")] {
        let n: Vec<u64> = LAYOUT[k]
            .iter()
            .map(|a| a.load(Ordering::Relaxed))
            .collect();
        let all: u64 = n.iter().sum();
        if all == 0 {
            continue;
        }
        let pct = |x: u64| 100.0 * x as f64 / all as f64;
        eprintln!(
            "kayak-gc: layout, {name}' copies' pointers to copies ({all}): line {:.1}% ({:.1}% back), 4 KB {:.1}% ({:.1}%), 32 KB page {:.1}% ({:.1}%), farther {:.1}% ({:.1}%)",
            pct(n[0] + n[1]),
            pct(n[1]),
            pct(n[2] + n[3]),
            pct(n[3]),
            pct(n[4] + n[5]),
            pct(n[5]),
            pct(n[6] + n[7]),
            pct(n[7])
        );
    }
}

/// `KAYAK_GC_SLOTS=1` (C772): each remembered slot, after a minor
/// collection made them each once, counted by the minors that took it, by
/// the object it is a field of; said at the run's end, each object's kind,
/// size, where it is, its slots, and how many minors took them: a slot
/// taken once was written once, its young value kept; one taken in many
/// minors was written again and again, each value it held before likely
/// garbage. Which objects' targets would be placed with them, cutting the
/// remembered set, and which would be nepotism.
fn slots_on() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("KAYAK_GC_SLOTS").is_ok_and(|v| v != "0"))
}

/// Each slot's object (its first word, 0 if none) and the minors that took
/// it.
#[allow(clippy::type_complexity)]
static SLOTS: std::sync::Mutex<
    Option<std::collections::HashMap<usize, (usize, u32, String, String)>>,
> = std::sync::Mutex::new(None);

/// An object's kind's name, by its first word: `pair`, or its header's.
fn slots_kind(o: usize) -> String {
    // SAFETY: an object's first word, its object kept while it is read.
    let laid = unsafe { laid::at(std::ptr::with_exposed_provenance::<u64>(o)) };
    if laid.pair {
        return "pair".to_string();
    }
    // SAFETY: as above, its header word.
    let h = unsafe { std::ptr::with_exposed_provenance::<u64>(o).read() };
    let code = ((h >> 3) & 0xff) as u8;
    kayak_layout::layout::KINDS
        .iter()
        .find(|k| k.code == code)
        .map_or_else(|| format!("kind {code}"), |k| k.name.to_string())
}

fn slots_census(view: &View, young_large: &Set<usize>, slots: &[usize]) {
    let mut all = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_with(std::collections::HashMap::new);
    for &slot in slots {
        let e = all.entry(slot).or_insert_with(|| {
            // SAFETY: a slot the barrier noted, of an object of the space
            // (or off it, as a noted slot may be), read.
            let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
            let target = target_word(view, w).map_or_else(|| "-".to_string(), slots_kind);
            let o = view.object_of(slot).unwrap_or(0);
            let w = if o != 0 && young(view, young_large, o) {
                "young (not a root)".to_string()
            } else {
                slots_where(view, o)
            };
            (o, 0, target, w)
        });
        e.1 += 1;
    }
}

fn slots_where(view: &View, o: usize) -> String {
    match view.page_of(o) {
        Some((c, p)) if c.is_placed(p) => {
            format!("@{}", space::space_name(space::space_of_page(c, p)))
        }
        Some((c, p)) if c.is_shared(p) => "shared".to_string(),
        Some(_) => "old page".to_string(),
        None if o != 0 => "large".to_string(),
        None => "no object".to_string(),
    }
}

fn slots_report() {
    let all = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(all) = all.as_ref() else {
        return;
    };
    // By object: its slots, the minors that took them, its slots taken
    // once, in 2 to 4 minors, in 5 or more.
    let mut by: std::collections::HashMap<usize, [u64; 5]> = std::collections::HashMap::new();
    let mut targets: Vec<(String, [u64; 2])> = Vec::new();
    for (_, m, t, w) in all.values() {
        if w.starts_with("young") {
            continue;
        }
        let i = usize::from(*m != 1);
        match targets.iter_mut().find(|(n, _)| n == t) {
            Some((_, c)) => c[i] += 1,
            None => {
                let mut c = [0; 2];
                c[i] = 1;
                targets.push((t.clone(), c));
            }
        }
    }
    targets.sort_by_key(|t| std::cmp::Reverse(t.1[0] + t.1[1]));
    eprintln!(
        "kayak-gc: what the roots' slots first held, by kind (taken once / more): {}",
        targets
            .iter()
            .take(12)
            .map(|(n, c)| format!("{n} {}/{}", c[0], c[1]))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut place: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    for (o, m, _, w) in all.values() {
        let (o, m) = (*o, *m);
        place.insert(o, w.clone());
        let e = by.entry(o).or_insert([0; 5]);
        e[0] += 1;
        e[1] += u64::from(m);
        e[if m == 1 {
            2
        } else if m <= 4 {
            3
        } else {
            4
        }] += 1;
    }
    // By where each slot was as it was first taken (an object young then
    // may be old for its later slots).
    let mut wheres: Vec<(String, [u64; 5])> = Vec::new();
    for (_, m, _, w) in all.values() {
        let m = *m;
        let mut c = [1, u64::from(m), 0, 0, 0];
        c[if m == 1 {
            2
        } else if m <= 4 {
            3
        } else {
            4
        }] = 1;
        match wheres.iter_mut().find(|(n, _)| n == w) {
            Some((_, t)) => (0..5).for_each(|i| t[i] += c[i]),
            None => wheres.push((w.clone(), c)),
        }
    }
    // The holders on old pages, by kind and words (the large ones are
    // listed below, each).
    let mut holders: Vec<(String, [u64; 5])> = Vec::new();
    for (&o, c) in &by {
        if o == 0 || place[&o] != "old page" {
            continue;
        }
        // SAFETY: as below, an object's first word.
        let end = unsafe { laid::at(std::ptr::with_exposed_provenance::<u64>(o)) }.end;
        let k = format!("{} {}w", slots_kind(o), (end - o) / 8);
        match holders.iter_mut().find(|(n, _)| *n == k) {
            Some((_, t)) => (0..5).for_each(|i| t[i] += c[i]),
            None => holders.push((k, *c)),
        }
    }
    holders.sort_by_key(|h| std::cmp::Reverse(h.1[0]));
    eprintln!(
        "kayak-gc: old pages' holders by kind and size (slots, 1 / 2-4 / 5+): {}",
        holders
            .iter()
            .take(12)
            .map(|(n, c)| format!("{n} {} ({}/{}/{})", c[0], c[2], c[3], c[4]))
            .collect::<Vec<_>>()
            .join(", ")
    );
    wheres.sort_by_key(|w| std::cmp::Reverse(w.1[1]));
    eprintln!(
        "kayak-gc: remembered slots, each once a minor (KAYAK_GC_SLOTS): where, slots, minors' takings, slots taken in 1 / 2-4 / 5+ minors"
    );
    for (w, c) in &wheres {
        eprintln!(
            "kayak-gc:   {w}: {} slots, {} takings; {} / {} / {}",
            c[0], c[1], c[2], c[3], c[4]
        );
    }
    let mut objs: Vec<(usize, [u64; 5])> = by.into_iter().collect();
    objs.sort_by_key(|o| std::cmp::Reverse(o.1[1]));
    eprintln!(
        "kayak-gc: the objects whose slots were taken most: where, kind, words, slots, takings; 1 / 2-4 / 5+"
    );
    for (o, c) in objs.iter().take(25) {
        let (kind, words) = if *o == 0 {
            ("-".to_string(), 0)
        } else {
            // SAFETY: an object's first word, its object kept: the run's
            // last collection left it (no major one ran to free it, or it
            // is still reached).
            let end = unsafe { laid::at(std::ptr::with_exposed_provenance::<u64>(*o)) }.end;
            (slots_kind(*o), (end - o) / 8)
        };
        eprintln!(
            "kayak-gc:   {} {kind} {words}w: {} slots, {} takings; {} / {} / {}",
            place[o], c[0], c[1], c[2], c[3], c[4]
        );
    }
}

/// Each space's occupancy as major collections left it (C774): its pages
/// and live words at the last, its most pages at any, and the majors.
/// Its pages are swept, never compacted: a page with one object live is
/// kept whole, so pages much past its live words are its fragmentation.
static OCCUPANCY: std::sync::Mutex<Vec<Occupancy>> = std::sync::Mutex::new(Vec::new());

/// A space's: its number, pages and live words at the last major, its
/// most pages, the majors that swept it.
type Occupancy = (u32, usize, usize, usize, usize);

fn occupancy_note(pages: &[(u32, usize)]) {
    let mut by: Vec<(u32, usize, usize)> = Vec::new();
    for &(sp, w) in pages {
        match by.iter_mut().find(|b| b.0 == sp) {
            Some(b) => {
                b.1 += 1;
                b.2 += w;
            }
            None => by.push((sp, 1, w)),
        }
    }
    let mut all = OCCUPANCY.lock().unwrap_or_else(|e| e.into_inner());
    for (sp, n, w) in by {
        match all.iter_mut().find(|o| o.0 == sp) {
            Some(o) => {
                o.1 = n;
                o.2 = w;
                o.3 = o.3.max(n);
                o.4 += 1;
            }
            None => all.push((sp, n, w, n, 1)),
        }
    }
}

fn occupancy_report() {
    let all = OCCUPANCY.lock().unwrap_or_else(|e| e.into_inner());
    for &(sp, n, w, most, majors) in all.iter() {
        eprintln!(
            "kayak-gc: @{} after the last of {majors} majors: {n} pages swept, {w} words live ({:.0}% of their words); at most {most} pages",
            space::space_name(sp),
            100.0 * w as f64 / (n * space::PAGE_BYTES / 8).max(1) as f64
        );
    }
}

/// The crossings census (C773), as the run ends: each field of each object
/// in a region constant's space (its pages', and the large objects placed
/// there), by where what it points to is: the same space, another, the
/// thread's other old pages, a young page, a large object (and its space),
/// the shared space. Which spaces point into which: whether they are
/// disjoint, and could be collected apart.
fn crossings_report() {
    let view = View::new();
    let mut counts: Vec<((u32, String), u64)> = Vec::new();
    let mut add =
        |from: u32, to: String| match counts.iter_mut().find(|(k, _)| k.0 == from && k.1 == to) {
            Some((_, n)) => *n += 1,
            None => counts.push(((from, to), 1)),
        };
    let mut fields_of = |from: u32, o: &laid::Laid| {
        for &w in o.fields {
            let Some(t) = target_word(&view, w) else {
                continue;
            };
            let to = match view.page_of(t) {
                Some((c, p)) if c.is_placed(p) => {
                    let s = space::space_of_page(c, p);
                    if s == from {
                        "same space".to_string()
                    } else {
                        format!("@{}", space::space_name(s))
                    }
                }
                Some((c, p)) if c.is_shared(p) => "shared".to_string(),
                Some((c, p)) if c.is_young(p) => "young".to_string(),
                Some(_) => "old pages".to_string(),
                None => match space::space_of_large(t) {
                    0 => "large".to_string(),
                    s if s == from => "same space (large)".to_string(),
                    s => format!("@{} (large)", space::space_name(s)),
                },
            };
            add(from, to);
        }
    };
    for (c, p) in space::my_pages() {
        if !c.is_placed(p) {
            continue;
        }
        let from = space::space_of_page(c, p);
        c.each_start(p, |a| each_object(&view, a, |o| fields_of(from, o)));
    }
    for (a, from) in space::placed_large_all() {
        each_object(&view, a, |o| fields_of(from, o));
    }
    counts.sort_by_key(|c| (c.0.0, std::cmp::Reverse(c.1)));
    let mut line = String::new();
    for ((from, to), n) in &counts {
        line.push_str(&format!(" @{} -> {to} {n};", space::space_name(*from)));
    }
    eprintln!("kayak-gc: crossings, each space's objects' fields by where they point:{line}");
}

/// `KAYAK_GC_STATS=1`: each collection's phases timed, summed over the
/// run's threads, and said when the run ends (`report_stats`).
fn stats_on() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("KAYAK_GC_STATS").is_ok_and(|v| v != "0") || summary_on())
}

/// `KAYAK_GC_SUMMARY=1` (C754): one line at the run's end, as Fixpt's
/// `FIXPT_GC_SUMMARY` writes, its collections timed as `KAYAK_GC_STATS`'s
/// are; its report itself only with that.
fn summary_on() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("KAYAK_GC_SUMMARY").is_ok_and(|v| v != "0"))
}

/// The phases a collection is timed by: its roots read (and orphans
/// adopted), its pins, its copy (Cheney's, its fields fixed as it goes),
/// its end (large and kept objects freed, pages given back).
const PHASES: [&str; 4] = ["roots", "pin", "copy", "end"];

/// The run's sums, in nanoseconds and counts, over every thread's
/// collections.
struct Stats {
    phase_ns: [AtomicU64; PHASES.len()],
    max_ns: AtomicU64,
    reached: AtomicU64,
    moved: AtomicU64,
    pinned_pages: AtomicU64,
    freed_pages: AtomicU64,
    stack_words: AtomicU64,
    /// The store buffer's slots at each collection's start, summed.
    remembered: AtomicU64,
    /// The minor collections, and their pauses' sum; their young pages as
    /// each began, the words each copied, the young pages each pinned
    /// (what survived, by bytes).
    minors: AtomicU64,
    minor_ns: AtomicU64,
    minor_young_pages: AtomicU64,
    minor_moved_words: AtomicU64,
    minor_pinned_pages: AtomicU64,
    // Pauses by length: below 1 ms, 10 ms, 100 ms, and above.
    buckets: [AtomicU64; 4],
}

static STATS: Stats = Stats {
    phase_ns: [const { AtomicU64::new(0) }; PHASES.len()],
    max_ns: AtomicU64::new(0),
    reached: AtomicU64::new(0),
    moved: AtomicU64::new(0),
    pinned_pages: AtomicU64::new(0),
    freed_pages: AtomicU64::new(0),
    stack_words: AtomicU64::new(0),
    remembered: AtomicU64::new(0),
    minors: AtomicU64::new(0),
    minor_ns: AtomicU64::new(0),
    minor_young_pages: AtomicU64::new(0),
    minor_moved_words: AtomicU64::new(0),
    minor_pinned_pages: AtomicU64::new(0),
    buckets: [const { AtomicU64::new(0) }; 4],
};

/// A collection's times, phase by phase.
struct Timer(Option<(std::time::Instant, [u64; PHASES.len()], usize)>);

impl Timer {
    fn start() -> Self {
        Timer(stats_on().then(|| (std::time::Instant::now(), [0; PHASES.len()], 0)))
    }
    /// The phase now ended.
    fn lap(&mut self) {
        if let Some((t, ns, i)) = &mut self.0 {
            let now = std::time::Instant::now();
            ns[*i] = (now - *t).as_nanos() as u64;
            *t = now;
            *i += 1;
        }
    }
    fn done(self, l: &Last, stack_words: usize, remembered: usize, minor: bool) {
        let Some((_, ns, _)) = self.0 else { return };
        let r = Ordering::Relaxed;
        for (s, n) in STATS.phase_ns.iter().zip(ns) {
            s.fetch_add(n, r);
        }
        let total: u64 = ns.iter().sum();
        STATS.max_ns.fetch_max(total, r);
        if minor {
            STATS.minors.fetch_add(1, r);
            STATS.minor_ns.fetch_add(total, r);
        }
        let b = match total {
            0..1_000_000 => 0,
            1_000_000..10_000_000 => 1,
            10_000_000..100_000_000 => 2,
            _ => 3,
        };
        STATS.buckets[b].fetch_add(1, r);
        STATS.reached.fetch_add(l.reached as u64, r);
        STATS.moved.fetch_add(l.moved as u64, r);
        STATS.pinned_pages.fetch_add(l.pinned_pages as u64, r);
        STATS.freed_pages.fetch_add(l.freed_pages as u64, r);
        STATS.stack_words.fetch_add(stack_words as u64, r);
        STATS.remembered.fetch_add(remembered as u64, r);
        if verbose() {
            eprintln!(
                "kayak: pause {} us ({}): {}",
                total / 1000,
                if minor { "minor" } else { "major" },
                PHASES
                    .iter()
                    .zip(ns)
                    .map(|(p, n)| format!("{p} {}", n / 1000))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
}

/// The run's collections, said on standard error under `KAYAK_GC_STATS=1`:
/// for a program's driver to call as it ends (`crate::heap_stats_report`).
#[inline]
pub fn report_stats() {
    if slots_on() {
        slots_report();
    }
    if layout_on() {
        layout_report();
    }
    crate::pauses::write();
    if !stats_on() {
        return;
    }
    let r = Ordering::Relaxed;
    let n = COLLECTIONS.load(r);
    if summary_on() {
        let total: u64 = STATS.phase_ns.iter().map(|a| a.load(r)).sum();
        let minors = STATS.minors.load(r);
        let (taken, held) = space::summary_words();
        eprintln!(
            "; kayak: {} major collection(s), {:.1} ms; {} minor, {:.1} ms; {:.1} M words allocated (pages taken); at most {:.1} M words held after a collection",
            n - minors,
            (total - STATS.minor_ns.load(r)) as f64 / 1e6,
            minors,
            STATS.minor_ns.load(r) as f64 / 1e6,
            taken as f64 / 1e6,
            held as f64 / 1e6,
        );
        if std::env::var("KAYAK_GC_STATS").is_err() {
            return;
        }
    }
    report_cycles();
    // What `placing-in` made in region constants' spaces (C765), never young.
    let placed = space::placed_words_total();
    if placed > 0 {
        eprintln!(
            "kayak-gc: {:.1} M words placed in region constants' spaces, {:.1} M evacuated there by what held them",
            placed as f64 / 1e6,
            space::evacuated_words_total() as f64 / 1e6
        );
        crossings_report();
        occupancy_report();
    }
    let mut where_ = REMEMBERED_WHERE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if !where_.is_empty() {
        where_.sort_by_key(|w| std::cmp::Reverse(w.1));
        eprintln!(
            "kayak-gc: remembered slots by where they are, all minors: {}",
            where_
                .iter()
                .map(|(k, n)| format!("{} {n}", where_name(*k)))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let ns: Vec<u64> = STATS.phase_ns.iter().map(|a| a.load(r)).collect();
    let total: u64 = ns.iter().sum();
    let ms = |x: u64| x as f64 / 1e6;
    let per = |x: u64| if n == 0 { 0.0 } else { x as f64 / n as f64 };
    eprintln!(
        "kayak-gc: {n} collections, {:.1} ms in all, mean {:.3} ms, max {:.3} ms; pauses <1 ms {}, <10 ms {}, <100 ms {}, more {}",
        ms(total),
        per(total) / 1e6,
        ms(STATS.max_ns.load(r)),
        STATS.buckets[0].load(r),
        STATS.buckets[1].load(r),
        STATS.buckets[2].load(r),
        STATS.buckets[3].load(r),
    );
    let minors = STATS.minors.load(r);
    eprintln!(
        "kayak-gc: {minors} minor, {:.1} ms; {} major, {:.1} ms",
        ms(STATS.minor_ns.load(r)),
        n - minors,
        ms(total - STATS.minor_ns.load(r)),
    );
    if minors > 0 {
        let young = STATS.minor_young_pages.load(r) as f64 * space::PAGE_BYTES as f64;
        let moved = STATS.minor_moved_words.load(r) as f64 * 8.0;
        let pinned = STATS.minor_pinned_pages.load(r) as f64 * space::PAGE_BYTES as f64;
        eprintln!(
            "kayak-gc: minor survival: {:.1}% of the young bytes copied, {:.1}% on young pages pinned whole ({:.1} pages a minor)",
            100.0 * moved / young.max(1.0),
            100.0 * pinned / young.max(1.0),
            STATS.minor_pinned_pages.load(r) as f64 / minors as f64,
        );
    }
    eprintln!(
        "kayak-gc: phases (ms): {}",
        PHASES
            .iter()
            .zip(&ns)
            .map(|(p, &x)| format!("{p} {:.1}", ms(x)))
            .collect::<Vec<_>>()
            .join(", ")
    );
    eprintln!(
        "kayak-gc: per collection: {:.0} reached, {:.0} moved, {:.1} pages pinned, {:.1} freed, {:.0} stack words, {:.0} slots remembered",
        per(STATS.reached.load(r)),
        per(STATS.moved.load(r)),
        per(STATS.pinned_pages.load(r)),
        per(STATS.freed_pages.load(r)),
        per(STATS.stack_words.load(r)),
        per(STATS.remembered.load(r)),
    );
}

/// `KAYAK_GC_MAJOR=mark` (C580; docs/research/incremental-gc.md's third
/// step): a major collection moves nothing, marking what it reaches in
/// place and freeing the pages it reached nothing on, as incremental
/// marking's majors will (their evacuation, the heap moving again, a later
/// step); else Cheney's copy, as before.
fn marking() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("KAYAK_GC_MAJOR").is_ok_and(|v| v == "mark"))
}

/// `KAYAK_GC_VERBOSE=1`: each collection said.
fn verbose() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("KAYAK_GC_VERBOSE").is_ok_and(|v| v != "0"))
}

/// Each object of the allocation at `start`, as `laid::allocation` finds
/// them, with no `Vec`: one, or a datatype's value's two (C500).
#[inline]
pub fn each_object(view: &View, start: usize, mut f: impl FnMut(&laid::Laid)) {
    // Where the allocation may end at the most: its page's end, or its
    // large object's.
    let (chunk, limit) = match view.page_of(start) {
        Some((c, _)) => (
            Some(c),
            (start & !(space::PAGE_BYTES - 1)) + space::PAGE_BYTES,
        ),
        None => match view.large_owner(start) {
            Some((p, w, _)) => (None, p + 8 * w),
            None => return,
        },
    };
    let mut at = start;
    loop {
        // SAFETY: an allocation's first word, or the next object of the
        // same allocation, which a header begins.
        let o = unsafe { laid::at(std::ptr::with_exposed_provenance::<u64>(at)) };
        // Past where it may end: no object, but words read as another
        // thread writes them (C512), or freed and poisoned.
        if o.end > limit {
            return;
        }
        f(&o);
        if o.pair || o.end >= limit || chunk.is_some_and(|c| c.is_start(o.end)) {
            return;
        }
        // SAFETY: a word of the same allocation, past its last object.
        if unsafe { std::ptr::with_exposed_provenance::<u64>(o.end).read() } & TAG_MASK
            != TAG_HEADER
        {
            return;
        }
        at = o.end;
    }
}

/// A collection's work: the pins, then Cheney's copy. This thread's
/// allocations reached in place (on a pinned page, or one adopted and
/// unsettled), each marked on its page; an ended thread's, which may be
/// followed and written, and a large object of this thread's or an ended
/// one's (`others`); the pages pinned; the copies made, in order, each
/// scanned in its turn (Cheney's queue); and what of others' this thread
/// reaches (`report`).
struct Mark<'v> {
    /// The space, seen again when the copy takes a new chunk.
    view: View,
    /// What is kept that only a word to it keeps (C513): those reached,
    /// those of this thread's reached pinning whole and not yet followed
    /// as its own (as `whole`), and those to scan.
    kept: &'v KeptIndex,
    kept_reached: Set<usize>,
    kept_whole: Set<usize>,
    kept_work: Vec<(KeptAt, Way)>,
    /// This thread's allocations marked in place, counted.
    marked: usize,
    others: Set<usize>,
    pinned: Set<(usize, usize)>,
    /// What is reached in place, to be scanned: pinning whole, followed
    /// at once (`drain_whole`); else, in the copy.
    work: Vec<(usize, Way, Whose)>,
    /// This thread's allocations marked while pinning whole what other
    /// threads may take (not a constant, which every thread reaches for
    /// ever), not yet followed as its own: what of others' they hold is
    /// not yet told.
    whole: Set<usize>,
    /// Whether what is pinned whole now is noted in `whole`.
    noting: bool,
    report: Set<usize>,
    /// `follow`'s and `scan`'s buffers, kept between their calls.
    found: Vec<usize>,
    found_kept: Vec<KeptAt>,
    fields: Vec<(usize, u64)>,
    /// A minor collection's: this thread's old objects neither marked nor
    /// followed; its young large objects.
    minor: bool,
    young_large: &'v Set<usize>,
    /// Whether the copy has begun: no page may be pinned now.
    moving: bool,
    /// Whether a field's word is checked as an ambiguous one is (under the
    /// verifier): a precise word of a live object needs no check.
    checked: bool,
    /// Each copy's first word, in the order made: Cheney's queue.
    copies: Vec<usize>,
    /// Each copy's space (C773), as `copies`: a minor collection's copy
    /// of what a placed object held made in that object's space, and what
    /// it holds young after it; 0, the thread's old pages.
    copy_dests: Vec<u32>,
    /// The space what is copied now goes to (C773), 0 for none.
    dest: u32,
    /// Words copied into spaces (C773).
    evacuated_words: usize,
    /// Each copy scanned yet (C776: an order but Cheney's, `COPY_ORDER`).
    scanned: Vec<bool>,
    /// Moon's: the first copy on the to-space page copied into last, and
    /// that page.
    page_scan: usize,
    last_page: usize,
    /// The depth-first stack, copies' indices.
    dfs: std::collections::VecDeque<usize>,
    moved_words: usize,
    /// An incremental major cycle's (C581): the pages it began with, its
    /// snapshot's; an object on any other is live by the snapshot's rule
    /// (made since, or promoted since by a minor collection), neither
    /// marked nor followed (and a young one may move as a minor runs).
    snapshot: Option<&'v Set<(usize, usize)>>,
    /// Whether each field it scans, and each slot noted, is told to the
    /// cycle's summaries (C584: a cycle under way with candidates).
    summarizing: bool,
    /// Whether it evacuates (C585): what is not in from-space is left as
    /// it is, neither marked nor followed; only the copies are scanned.
    evacuating: bool,
    /// A minor collection's first phase (K8 step 1d1, `promote`): its
    /// copies into the shared space, to scan; the old objects it passes
    /// through, to scan; and the slots of the shared space left pointing
    /// into the worker's heap, the buffer it leaves.
    shared_copies: Vec<usize>,
    bound_work: Vec<usize>,
    buffered: Vec<usize>,
}

/// How an allocation's words are followed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    /// From what every thread may read or another may take: every
    /// allocation reached pinned, nothing of others' told.
    Whole,
    /// From this thread's roots and objects: each object of another's
    /// reached first from them told (`report`).
    Own,
    /// Below an object of another's reached from this thread's own: told
    /// already by that object, which every other collection follows.
    Below,
}

impl Mark<'_> {
    /// An ambiguous word: the allocation it is a word of, and the one
    /// before when it is an allocation's first, reached and pinned.
    fn ambiguous(&mut self, w: usize, way: Way) {
        let a = self.view.object_of(w);
        if let Some(a) = a {
            self.visit(a, true, way);
        }
        if a.is_none_or(|a| a == w & !7)
            && let Some(b) = self.view.object_of((w & !7).wrapping_sub(8))
        {
            self.visit(b, true, way);
        }
        if a.is_none()
            && let Some(k) = self.kept.find(w)
        {
            self.kept_visit(k, way);
        }
    }

    /// The pages `ambiguous` would pin for the word `w`, pinned, and
    /// nothing reached: what a kept object holds, before the copy, that a
    /// word may reach later.
    fn pin_word(&mut self, w: usize) {
        self.word_pages(w, |m, k| {
            m.pinned.insert(k);
        });
    }

    /// The pages `ambiguous` would pin for the word `w`, each given to `f`.
    fn word_pages(&mut self, w: usize, mut f: impl FnMut(&mut Self, (usize, usize))) {
        let a = self.view.object_of(w);
        if let Some(a) = a
            && let Some(k) = self.pin_page(a)
        {
            f(self, k);
        }
        if a.is_none_or(|a| a == w & !7)
            && let Some(b) = self.view.object_of((w & !7).wrapping_sub(8))
            && let Some(k) = self.pin_page(b)
        {
            f(self, k);
        }
    }

    /// The page an allocation at `a` is on, if a pin of it is this
    /// collection's: a page of this thread's, and young in a minor one.
    fn pin_page(&self, a: usize) -> Option<(usize, usize)> {
        let (c, p) = self.view.page_of(a)?;
        (self.view.whose_page(c, p) == Whose::Mine && (!self.minor || c.is_young(p)))
            .then(|| space::page_key(c, p))
    }

    /// The kept object `k`, reached (`way`): kept, told if another's and
    /// reached from this thread's own, and scanned if this thread's and
    /// not shared (a shared one's words every collection follows whole).
    fn kept_visit(&mut self, k: KeptAt, way: Way) {
        if self.evacuating {
            return;
        }
        if way == Way::Own && !k.mine {
            self.report.insert(k.start);
        }
        if !k.mine || k.shared {
            self.kept_reached.insert(k.start);
            return;
        }
        if self.kept_reached.insert(k.start) {
            if way == Way::Whole && self.noting {
                self.kept_whole.insert(k.start);
            }
            self.kept_work.push((k, way));
        } else if way == Way::Own && !self.kept_whole.is_empty() && self.kept_whole.remove(&k.start)
        {
            self.kept_work.push((k, Way::Own));
        }
    }

    /// The allocation at `a`, reached in place (`way`), its page pinned
    /// if `pin`: not in from-space (once the copy has begun, a field's
    /// target there is copied, `field`).
    #[inline]
    fn visit(&mut self, a: usize, pin: bool, way: Way) {
        if self.evacuating {
            return;
        }
        let (whose, large) = match self.view.page_of(a) {
            Some((c, p)) => {
                let whose = self.view.whose_page(c, p);
                if whose == Whose::Mine {
                    if self.minor && !c.is_young(p) {
                        return;
                    }
                    // A place's page given again (C778): a stale word to
                    // no object's start there, left.
                    if c.is_transient(p) && !c.is_start(a) {
                        return;
                    }
                    if self
                        .snapshot
                        .is_some_and(|s| !s.contains(&space::page_key(c, p)))
                    {
                        return;
                    }
                    if pin {
                        if self.moving && c.is_from(a) {
                            late_pin(a);
                        }
                        self.pinned.insert(space::page_key(c, p));
                    }
                    if c.mark(a) {
                        self.marked += 1;
                        self.push(a, way, Whose::Mine);
                    } else if way == Way::Own && !self.whole.is_empty() && self.whole.remove(&a) {
                        // Pinned whole already; followed again as this
                        // thread's own, for what of others' it holds.
                        self.work.push((a, Way::Own, Whose::Mine));
                    }
                    return;
                }
                (whose, false)
            }
            None => match self.view.large_owner(a) {
                Some((_, _, whose)) => {
                    if self.minor && whose == Whose::Mine && !self.young_large.contains(&a) {
                        return;
                    }
                    (whose, true)
                }
                None => return,
            },
        };
        // A live thread's object, or one of no thread's (a fragment's), is
        // left, neither followed nor told: no thread's heap is reached from
        // another's (TODO §54 step 4b's (c), C521), but a `par` branch's
        // from its waiting maker's, which does not move as it waits, and a
        // fragment's, which holds no thread's. An ended thread's, or a large
        // object, is written where it points to what moves.
        if whose == Whose::Live {
            // A closed place's page, not given again (C778): kept void.
            if let Some((c, p)) = self.view.page_of(a)
                && c.is_void(p)
            {
                space::void_hit(c, p);
            }
            return;
        }
        let first = self.others.insert(a);
        if first {
            self.push(a, way, whose);
        } else if large
            && whose == Whose::Mine
            && way == Way::Own
            && !self.whole.is_empty()
            && self.whole.remove(&a)
        {
            self.work.push((a, Way::Own, whose));
        }
    }

    fn push(&mut self, a: usize, way: Way, whose: Whose) {
        if way == Way::Whole && self.noting {
            self.whole.insert(a);
        }
        self.work.push((a, way, whose));
    }

    /// Pinning whole: each allocation reached followed at once, its
    /// fields' targets pinned, and what kept objects hold.
    fn drain_whole(&mut self) {
        loop {
            if let Some((a, way, whose)) = self.work.pop() {
                self.follow(a, way, whose);
            } else if !self.drain_kept_one() {
                return;
            }
        }
    }

    /// Before the copy: each kept object reached scanned, its words
    /// ambiguous, what they reach pinned and queued, not yet followed.
    fn drain_kept(&mut self) {
        while self.drain_kept_one() {}
    }

    fn drain_kept_one(&mut self) -> bool {
        let Some((k, way)) = self.kept_work.pop() else {
            return false;
        };
        let mut words = Vec::new();
        k.words(&mut |w| words.push(w));
        for w in words {
            self.ambiguous(w, way);
        }
        true
    }

    /// The allocation at `a`'s fields followed, pinning whole: what they
    /// point to in the space, and what is kept that a plain word of one is
    /// (C508).
    fn follow(&mut self, a: usize, way: Way, whose: Whose) {
        let mut found = std::mem::take(&mut self.found);
        let mut found_kept = std::mem::take(&mut self.found_kept);
        let view = &self.view;
        let kept = self.kept;
        let summarizing = self.summarizing;
        each_object(view, a, |o| {
            for f in o.fields {
                if summarizing {
                    summarize(view, std::ptr::from_ref(f).addr(), *f);
                }
                let f = *f;
                if let Some(t) = target(view, f) {
                    found.push(t);
                } else if f & 7 == 0
                    && let Some(k) = kept.find(f as usize)
                {
                    found_kept.push(k);
                }
            }
        });
        let pin = way == Way::Whole || whose == Whose::Live;
        let next = match (way, whose) {
            (Way::Whole, _) => Way::Whole,
            (_, Whose::Mine) => way,
            _ => Way::Below,
        };
        for &t in &found {
            self.visit(t, pin, next);
        }
        for &k in &found_kept {
            self.kept_visit(k, next);
        }
        found.clear();
        found_kept.clear();
        self.found = found;
        self.found_kept = found_kept;
    }

    /// Cheney's loop: what is reached in place scanned, and each kept
    /// object reached, and each copy in the order made, till none is left.
    fn cheney(&mut self) {
        if copy_order() != 0 {
            self.cheney_ordered();
            return;
        }
        let mut next = 0;
        loop {
            if let Some((a, way, whose)) = self.work.pop() {
                debug_assert!(way != Way::Whole, "pinning whole as objects move");
                self.scan(a, way, whose);
            } else if self.drain_kept_one() {
            } else if let Some(&to) = self.copies.get(next) {
                self.dest = self.copy_dests[next];
                next += 1;
                self.scan(to, Way::Own, Whose::Mine);
                self.dest = 0;
            } else {
                return;
            }
        }
    }

    /// Cheney's loop in another order (C776): what is reached in place and
    /// each kept object first, as Cheney's; then, of the copies, the
    /// current page's (Moon's), else the last made (the depth-first
    /// stack's), else the queue's next, each scanned once.
    fn cheney_ordered(&mut self) {
        let mut next = 0;
        loop {
            if let Some((a, way, whose)) = self.work.pop() {
                self.scan(a, way, whose);
                continue;
            }
            if self.drain_kept_one() {
                continue;
            }
            let n = self.copies.len();
            self.scanned.resize(n, false);
            let mut pick = None;
            if copy_order() & ORDER_MOON != 0 {
                while self.page_scan < n {
                    let i = self.page_scan;
                    self.page_scan += 1;
                    if !self.scanned[i] {
                        pick = Some(i);
                        break;
                    }
                }
            }
            if pick.is_none() && copy_order() & ORDER_DFS != 0 {
                while let Some(i) = self.dfs.pop_back() {
                    if !self.scanned[i] {
                        pick = Some(i);
                        break;
                    }
                }
            }
            if pick.is_none() {
                while next < n {
                    let i = next;
                    next += 1;
                    if !self.scanned[i] {
                        pick = Some(i);
                        break;
                    }
                }
            }
            let Some(i) = pick else {
                return;
            };
            self.scanned[i] = true;
            self.dest = self.copy_dests[i];
            let made = self.copies.len();
            self.scan(self.copies[i], Way::Own, Whose::Mine);
            self.dest = 0;
            // What the scan copied, onto the stack last first: its first
            // field's copy scanned next (a preorder, left to right).
            if copy_order() & ORDER_DFS != 0 {
                for j in (made..self.copies.len()).rev() {
                    if self.dfs.len() == DFS_DEPTH {
                        self.dfs.pop_front();
                    }
                    self.dfs.push_back(j);
                }
            }
        }
    }

    /// The allocation at `a`'s fields, each taken (`field`) and written
    /// where its target moved: an allocation of this thread's (a copy, or
    /// one in place) or of an ended thread's, which runs no Rust.
    fn scan(&mut self, a: usize, way: Way, whose: Whose) {
        let next = if whose == Whose::Mine {
            way
        } else {
            Way::Below
        };
        let mut fields = std::mem::take(&mut self.fields);
        each_object(&self.view, a, |o| {
            for f in o.fields {
                fields.push((std::ptr::from_ref(f).addr(), *f));
            }
        });
        for &(slot, w) in &fields {
            let new = self.field(w, next);
            if new != w {
                // SAFETY: a field of a reached allocation this thread may
                // write.
                unsafe { space::word_mut(&self.view, slot).write(new) };
            }
            if self.summarizing {
                summarize(&self.view, slot, new);
            }
        }
        fields.clear();
        self.fields = fields;
    }

    /// A precise word (a field's, a noted slot's), as the copy takes it:
    /// its target, if in from-space, copied (once) and the word made to
    /// point at the copy, its offset into the allocation kept; else
    /// reached in place; a plain word of a kept object, that reached.
    #[inline]
    fn field(&mut self, w: u64, way: Way) -> u64 {
        let s = match w & TAG_MASK {
            TAG_PAIR => (w & !TAG_MASK) as usize,
            TAG_OBJECT | TAG_SUFFIX_REF => match self
                .view
                .object_of(object_word_at(w).unwrap_or(0).wrapping_sub(8))
            {
                Some(s) => s,
                None => return w,
            },
            _ => {
                if w & 7 == 0
                    && let Some(k) = self.kept.find(w as usize)
                {
                    self.kept_visit(k, way);
                }
                return w;
            }
        };
        let from = self.view.page_of(s).is_some_and(|(c, _)| c.is_from(s));
        if from {
            // SAFETY: a word of an allocation in from-space, its words
            // kept till the collection's end.
            let first = unsafe { std::ptr::with_exposed_provenance::<u64>(s).read() };
            if first & TAG_MASK == TAG_FORWARD {
                let to = (first & !TAG_MASK) as usize;
                let moved = w.wrapping_add(to as u64).wrapping_sub(s as u64);
                // Checked against the copy: the original's first word is
                // its forwarding word now.
                if self.checked && target_word(&self.view, moved) != Some(to) {
                    bad_field(w, s);
                }
                debug_assert!(self.view.whose_of(s) == Whose::Mine, "another's from-space");
                return moved;
            }
        }
        // Under the verifier, a word checked as an ambiguous one is (no
        // word of a live object fails it).
        if self.checked && target_word(&self.view, w) != Some(s) {
            if self.view.object_of(s).is_none()
                || self
                    .view
                    .page_of(s)
                    .is_some_and(|(c, p)| c.is_transient(p) || c.is_void(p))
            {
                return w;
            }
            bad_field(w, s);
        }
        if from {
            // Another thread copies from a page of its own that nothing of
            // this one's reaches (no thread's heap is reached from
            // another's: C521), so the page is this thread's.
            if self.checked && self.view.whose_of(s) != Whose::Mine {
                panic!("kayak: a field's word {w:#x} reaches another thread's from-space");
            }
            let to = self.copy(s);
            return w.wrapping_add(to as u64).wrapping_sub(s as u64);
        }
        self.visit(s, false, way);
        w
    }

    /// The allocation at `s` copied (`copy_one`); with `ORDER_CDR` (C776),
    /// a pair's young cdr chain copied after it, each in its turn.
    fn copy(&mut self, s: usize) -> usize {
        let to = self.copy_one(s);
        if copy_order() & ORDER_PAYLOAD != 0 {
            // A sum's payload, its own (no other object holds it), copied
            // after it (C776).
            // SAFETY: a copy's first word, its words whole.
            let o = unsafe { laid::at(std::ptr::with_exposed_provenance::<u64>(to)) };
            // SAFETY: its main header, a word of the copy.
            if !o.pair
                && (unsafe { std::ptr::with_exposed_provenance::<u64>(o.id).read() } >> 3) & 0xff
                    == KIND_SUM
            {
                for &w in o.fields {
                    let t = match w & TAG_MASK {
                        TAG_PAIR => (w & !TAG_MASK) as usize,
                        TAG_OBJECT | TAG_SUFFIX_REF => match self
                            .view
                            .object_of(object_word_at(w).unwrap_or(0).wrapping_sub(8))
                        {
                            Some(t) => t,
                            None => continue,
                        },
                        _ => continue,
                    };
                    if !self.view.page_of(t).is_some_and(|(c, _)| c.is_from(t)) {
                        continue;
                    }
                    // SAFETY: a word of an allocation in from-space.
                    let first = unsafe { std::ptr::with_exposed_provenance::<u64>(t).read() };
                    if first & TAG_MASK != TAG_FORWARD {
                        self.copy(t);
                    }
                }
            }
        }
        if copy_order() & ORDER_CDR != 0 {
            let mut at = to;
            loop {
                // SAFETY: a copy's first word, its words whole.
                let o = unsafe { laid::at(std::ptr::with_exposed_provenance::<u64>(at)) };
                if !o.pair || o.fields.len() < 2 {
                    break;
                }
                let w = o.fields[1];
                if w & TAG_MASK != TAG_PAIR {
                    break;
                }
                let t = (w & !TAG_MASK) as usize;
                if !self.view.page_of(t).is_some_and(|(c, _)| c.is_from(t)) {
                    break;
                }
                // SAFETY: a word of an allocation in from-space.
                let first = unsafe { std::ptr::with_exposed_provenance::<u64>(t).read() };
                if first & TAG_MASK == TAG_FORWARD {
                    break;
                }
                at = self.copy_one(t);
            }
        }
        to
    }

    /// The allocation at `s` (its first word, in from-space) copied whole
    /// to a new page of the thread's, a forwarding word left in its first;
    /// the copy queued, to be scanned.
    fn copy_one(&mut self, s: usize) -> usize {
        let mut end = s;
        each_object(&self.view, s, |o| end = o.end);
        let n = self.view.extent_of(s, end);
        // A space's object copied (C775: a major one's compaction, a
        // cycle's evacuation) stays in its space.
        let own = self
            .view
            .page_of(s)
            .filter(|&(c, p)| c.is_placed(p))
            .map_or(0, |(c, p)| space::space_of_page(c, p));
        let dest = if own != 0 { own } else { self.dest };
        if crate::origins::on() {
            crate::origins::moved(s, n, self.minor, dest != 0);
            // By kind (C758): each object of the allocation, from where
            // the one before it ended.
            let (minor, mut at) = (self.minor, s);
            each_object(&self.view, s, |o| {
                crate::origins::moved_object(s, o.pair, o.id, o.fields, (o.end - at) / 8, minor);
                at = o.end;
            });
        }
        let to = if dest != 0 {
            if own == 0 {
                self.evacuated_words += n;
            }
            space::evacuated_words(dest, n)
        } else {
            space::words(n)
        };
        // SAFETY: `n` words of the allocation, read whole into `n` new
        // words of to-space, which no other object overlaps; then its
        // first word, its forwarding word.
        unsafe {
            let at = space::word_mut(&self.view, s);
            // Most are a pair's two words, or a few: copied in line.
            if n <= 4 {
                for i in 0..n {
                    to.add(i).write(at.add(i).read());
                }
            } else {
                std::ptr::copy_nonoverlapping(at, to, n);
            }
            at.write(to.addr() as u64 | TAG_FORWARD);
        }
        let to = to.addr();
        // A new chunk taken for to-space: the space seen again.
        if self.view.page_of(to).is_none() {
            self.view = View::new();
        }
        if copy_order() != 0 {
            let i = self.copies.len();
            if copy_order() & ORDER_MOON != 0 {
                let page = to / space::PAGE_BYTES;
                if page != self.last_page {
                    self.last_page = page;
                    self.page_scan = i;
                }
            }
        }
        self.copies.push(to);
        self.copy_dests.push(dest);
        self.moved_words += n;
        to
    }
}

std::thread_local! {
    /// The worker's old objects a minor collection's first phase passed
    /// through (K8 step 1d1): reached by a write, bound for the shared
    /// space, which d2's cycle moves. Not passed through again; forgotten
    /// at a major collection's end and a cycle's, which may free one.
    static BOUND: std::cell::RefCell<Set<usize>> = std::cell::RefCell::new(Set::default());
}

/// The objects bound for the shared space forgotten (`BOUND`).
fn forget_bound() {
    BOUND.with(|b| b.borrow_mut().clear());
}

impl Mark<'_> {
    /// A minor collection's first phase (K8 step 1d1, before every root
    /// but the pins): what each buffered slot reaches young copied into
    /// the shared space, recursively, by Cheney's loop over the copies; an
    /// old object of the worker's on the way passed through (its fields
    /// taken so, the object left, `BOUND`), and a young one pinned too.
    /// A large object reached moves into the shared space in place. The
    /// slots of the shared space left pointing into the worker's heap
    /// (a buffered slot's, a copy's field's), the buffer it leaves.
    fn promote(&mut self, slots: &[usize]) {
        for &slot in slots {
            self.promote_slot(slot, true);
        }
        loop {
            if let Some(to) = self.shared_copies.pop() {
                self.promote_fields(to, true);
            } else if let Some(o) = self.bound_work.pop() {
                self.promote_fields(o, false);
            } else {
                return;
            }
        }
    }

    fn promote_fields(&mut self, a: usize, shared: bool) {
        let mut fields = std::mem::take(&mut self.fields);
        each_object(&self.view, a, |o| {
            for f in o.fields {
                fields.push((std::ptr::from_ref(f).addr(), *f));
            }
        });
        for &(slot, _) in &fields {
            self.promote_slot(slot, shared);
        }
        fields.clear();
        self.fields = fields;
    }

    /// A slot of the shared space's (`shared`) or of an old object's of
    /// the worker's, its word taken by the first phase and written where
    /// its target moved; a shared one left pointing into the worker's
    /// heap, buffered.
    fn promote_slot(&mut self, slot: usize, shared: bool) {
        // SAFETY: a word of an allocation of the space, read.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        let new = self.share(w);
        if new != w {
            // SAFETY: a field of a shared object or an old one of this
            // thread's, which this thread alone writes as it collects.
            unsafe { space::word_mut(&self.view, slot).write(new) };
        }
        if self.summarizing {
            summarize(&self.view, slot, new);
        }
        if shared && target(&self.view, new).is_some_and(|t| !space::in_shared(&self.view, t)) {
            self.buffered.push(slot);
        }
    }

    /// A word as the first phase takes it: its target, if young in
    /// from-space, copied into the shared space (once, a forwarding word
    /// left) and the word made to point at the copy; an old object of the
    /// worker's (or one that cannot move) passed through; else left.
    fn share(&mut self, w: u64) -> u64 {
        // Its allocation by its tag, as `field` finds it: one copied
        // already has a forwarding word for its header, which `target`
        // would not take for one.
        let s = match w & TAG_MASK {
            TAG_PAIR => (w & !TAG_MASK) as usize,
            TAG_OBJECT | TAG_SUFFIX_REF => match self
                .view
                .object_of(object_word_at(w).unwrap_or(0).wrapping_sub(8))
            {
                Some(s) => s,
                None => return w,
            },
            _ => return w,
        };
        match self.view.page_of(s) {
            Some((c, p)) => {
                if c.is_shared(p) || self.view.whose_page(c, p) != Whose::Mine {
                    return w;
                }
                if c.is_from(s) {
                    // SAFETY: a word of an allocation in from-space, its
                    // words kept till the collection's end.
                    let first = unsafe { std::ptr::with_exposed_provenance::<u64>(s).read() };
                    let to = if first & TAG_MASK == TAG_FORWARD {
                        (first & !TAG_MASK) as usize
                    } else {
                        self.copy_shared(s)
                    };
                    return w.wrapping_add(to as u64).wrapping_sub(s as u64);
                }
            }
            None => {
                // A large object of the worker's moves into the shared
                // space in place (noted so, never copied): reached, so a
                // young one is kept; its fields taken as a copy's are.
                if !self
                    .view
                    .large_owner(s)
                    .is_some_and(|(_, _, whose)| whose == Whose::Mine)
                    || self.view.is_shared_large(s)
                    || target(&self.view, w) != Some(s)
                {
                    return w;
                }
                space::share_large(&mut self.view, s);
                self.others.insert(s);
                self.shared_copies.push(s);
                return w;
            }
        }
        // Not moving: an object of the worker's in place, checked as
        // `field` checks one (a stale word's, at no object, left).
        if target(&self.view, w) != Some(s) {
            return w;
        }
        if BOUND.with(|b| b.borrow_mut().insert(s)) {
            self.bound_work.push(s);
        }
        w
    }

    /// `copy`, into the shared space: the copy queued for the first phase.
    fn copy_shared(&mut self, s: usize) -> usize {
        let mut end = s;
        each_object(&self.view, s, |o| end = o.end);
        let n = self.view.extent_of(s, end);
        let to = space::shared_words(n);
        // SAFETY: as `copy`'s: `n` words of the allocation into `n` new
        // words of the shared space; then its forwarding word.
        unsafe {
            let at = space::word_mut(&self.view, s);
            std::ptr::copy_nonoverlapping(at, to, n);
            at.write(to.addr() as u64 | TAG_FORWARD);
        }
        let to = to.addr();
        if self.view.page_of(to).is_none() {
            self.view = View::new();
        }
        self.shared_copies.push(to);
        self.moved_words += n;
        to
    }
}

/// The buffer a major collection leaves (K8 step 1d1): each slot of a
/// shared object it reached (`live`, by the object's first word) still
/// pointing into the worker's heap; one of a dead object, whose fields its
/// sweep clears (or a large one's, freed), dropped.
/// Whether the shared space is kept whole (K8 step 3): past one worker,
/// another's roots may reach what this one's do not, so no collection of
/// one frees a shared page, a shared large object or a buffered slot of
/// an object it did not reach, till the shared space is collected across
/// the workers (step 3f).
fn shared_kept() -> bool {
    crate::sched::workers() > 1
}

fn buffer_left(view: &View, slots: Vec<usize>, live: impl Fn(usize) -> bool) -> Vec<usize> {
    slots
        .into_iter()
        .filter(|&slot| {
            let Some(o) = view.object_of(slot) else {
                return false;
            };
            // SAFETY: a word of an allocation of the space, read.
            let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
            live(o) && target(view, w).is_some_and(|t| !space::in_shared(view, t))
        })
        .collect()
}

/// The verifier's (K8 step 1d1): each slot of the worker's shared pages
/// that points into its heap is in its buffer (`buffer`, with what the
/// barrier noted since).
fn verify_shared(view: &View, mine: &[(&'static space::Chunk, usize)], buffer: &[usize]) {
    let buffered: Set<usize> = buffer.iter().copied().collect();
    let check = |a: usize| {
        each_object(view, a, |o| {
            for f in o.fields {
                let slot = std::ptr::from_ref(f).addr();
                if let Some(t) = target(view, *f)
                    && !space::in_shared(view, t)
                    && view.whose_of(t) == Whose::Mine
                    && !buffered.contains(&slot)
                {
                    panic!(
                        "kayak: a shared object's slot at {slot:#x} (of the object at {a:#x}) points to {t:#x}, in the worker's heap, and is not buffered"
                    );
                }
            }
        });
    };
    for &(c, p) in mine {
        if c.is_shared(p) {
            c.each_start(p, check);
        }
    }
    for a in view.my_large() {
        if view.is_shared_large(a) {
            check(a);
        }
    }
}

/// A field's word that points into the space at no object (the
/// verifier's): a word of a dead object not cleared, or a store of no
/// Fixpt word.
#[cold]
fn bad_field(w: u64, s: usize) -> ! {
    panic!("kayak: a field's word {w:#x} points into the allocation at {s:#x}, at no object")
}

/// An ambiguous word found as objects move, to an allocation in
/// from-space: what a kept object holds that the pins did not see.
#[cold]
fn late_pin(a: usize) -> ! {
    panic!(
        "kayak: an ambiguous word found as the copy runs reaches the allocation at {a:#x}, in from-space"
    )
}

/// Whether the object at `a` (an allocation's first word) is young: on a
/// young page, or a large object made since the last collection.
fn young(view: &View, young_large: &Set<usize>, a: usize) -> bool {
    match view.page_of(a) {
        Some((c, p)) => c.is_young(p),
        None => young_large.contains(&a),
    }
}

/// A store the barrier missed, found by the verifier: an old object's
/// slot pointing to a young object, not noted.
#[cold]
fn missed(obj: usize, slot: usize, target: usize) -> ! {
    // SAFETY: the first words of two allocations of the space, read.
    let (h, t) = unsafe {
        (
            std::ptr::with_exposed_provenance::<u64>(obj).read(),
            std::ptr::with_exposed_provenance::<u64>(target).read(),
        )
    };
    panic!(
        "kayak: the write barrier missed a store: the old object at {obj:#x} (first word {h:#x}), its slot at {slot:#x}, points to the young object at {target:#x} (first word {t:#x})"
    )
}

/// The allocation a field's word points to, if it is a pair's or an
/// object's word of one: a pair's, at an allocation's first word that is
/// no header; an object's, at the suffix of an object of the allocation it
/// is in, its header found by its trailer and checked. Checked so, since a
/// dead object on a pinned page, reached by a stale word, may hold words
/// into pages taken again since.
#[inline]
fn target(view: &View, f: u64) -> Option<usize> {
    target_word(view, f)
}

/// `target`, of a word's bits.
#[inline]
pub fn target_word(view: &View, w: u64) -> Option<usize> {
    let read = |a: usize| -> u64 {
        // SAFETY: a word of an allocation of the space, read.
        unsafe { std::ptr::with_exposed_provenance::<u64>(a).read() }
    };
    match w & TAG_MASK {
        TAG_PAIR => {
            let t = (w & !TAG_MASK) as usize;
            (view.object_of(t) == Some(t) && read(t) & TAG_MASK != TAG_HEADER).then_some(t)
        }
        TAG_OBJECT | TAG_SUFFIX_REF => {
            let at = object_word_at(w)?;
            let s = view.object_of(at.wrapping_sub(8))?;
            let before = read(at - 8);
            let main = if before & TAG_MASK == TAG_HEADER {
                at - 8
            } else {
                let back = ((before >> 3) & ((1 << 59) - 1)) as usize;
                (at - 8).checked_sub(8 * back)?
            };
            if main < s || read(main) & TAG_MASK != TAG_HEADER {
                return None;
            }
            // An extension word before a main header (Fixpt's large
            // field count) is where its object starts.
            let first = if main > s
                && (read(main - 8) >> 3) & 0xff == 255
                && read(main - 8) & TAG_MASK == TAG_HEADER
            {
                main - 8
            } else {
                main
            };
            // SAFETY: an object's first word, its header checked.
            let o = unsafe { laid::at(std::ptr::with_exposed_provenance::<u64>(first)) };
            (!o.pair && o.suffix == at).then_some(s)
        }
        _ => None,
    }
}

// ------------------------------------------------------ incremental majors (C581)

/// `KAYAK_GC_MAJOR=incremental` (C581; docs/research/incremental-gc.md): a
/// major collection is a cycle of this thread's heap, its marking spread
/// over the program's work in slices, the snapshot at the beginning's
/// (Yuasa's): what the snapshot reached stays marked, by the roots taken at
/// its start and the barrier's log of each heap pointer a store overwrites
/// (`space::before_store`); what is made since is live by its rule. It moves
/// nothing (as `KAYAK_GC_MAJOR=mark`'s): its sweep frees the snapshot's
/// pages it marked nothing on.
pub fn incremental() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // The default since C589 (the user's choice): `KAYAK_GC_MAJOR=copy`,
    // copying majors; `=mark`, stop-the-world ones that move nothing.
    *V.get_or_init(|| std::env::var("KAYAK_GC_MAJOR").map_or(true, |v| v != "copy" && v != "mark"))
}

/// The objects a slice marks at the least: `KAYAK_GC_SLICE`, else 1024.
/// Past it, pacing (C582): what is left to mark, over the pages the
/// program may still take before the cycle must end, for each page taken
/// since the last slice (Baker's), so that marking ends as the room does.
fn slice_budget() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("KAYAK_GC_SLICE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1024)
    })
}

std::thread_local! {
    /// What the thread's last cycle marked: the next's estimate of its work.
    static LAST_MARKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A cycle under way: its roots and its snapshot's pages and large objects
/// (each leaked for the cycle, the marking borrowing them, given back at its
/// end), and the marking's state, which lasts across slices.
struct Cycle {
    roots: &'static Gathered,
    snapshot: &'static Set<(usize, usize)>,
    snapshot_pages: Vec<(&'static space::Chunk, usize)>,
    none: &'static Set<usize>,
    large_at_start: Set<usize>,
    m: Mark<'static>,
    slices: u64,
    /// Pacing (C582): the work it estimates (objects to mark), the pages
    /// the program may take before it must end, and the thread's count of
    /// pages taken at its start and at its last slice.
    estimate: usize,
    allowance: u64,
    taken_at_start: u64,
    taken_at_slice: u64,
}

/// The thread's cycle, if one is under way. A thread that ends with one
/// clears its marks (its pages are the next collecting thread's, whose
/// marking would take a marked object as reached) and gives back what it
/// leaked.
struct CycleSlot(std::cell::RefCell<Option<Cycle>>);

impl Drop for CycleSlot {
    fn drop(&mut self) {
        if let Some(cy) = self.0.get_mut().take() {
            discard(cy);
        }
    }
}

/// A cycle given up: its marks cleared, what it leaked given back.
fn discard(cy: Cycle) {
    for &(c, p) in &cy.snapshot_pages {
        c.clear_marks(p);
    }
    let Cycle {
        roots,
        snapshot,
        none,
        m,
        ..
    } = cy;
    drop(m);
    // SAFETY: leaked at the cycle's start for its marking, which is
    // dropped; nothing borrows them now.
    unsafe {
        drop(Box::from_raw(std::ptr::from_ref(roots).cast_mut()));
        drop(Box::from_raw(std::ptr::from_ref(snapshot).cast_mut()));
        drop(Box::from_raw(std::ptr::from_ref(none).cast_mut()));
    }
}

/// The thread's cycle, if one is under way and its slot not yet dropped,
/// given up (as the thread ends, before its pages are handed over;
/// `space`'s `Ender`); a slot dropped already gave it up itself.
pub(crate) fn abandon_cycle() {
    let _ = CYCLE.try_with(|c| {
        if let Some(cy) = c.0.borrow_mut().take() {
            discard(cy);
            ABANDONED.fetch_add(1, Ordering::Relaxed);
        }
    });
    // Its summaries, and the barrier's log, which a next cycle would shade
    // (words of objects freed since).
    let _ = SUMMARY.try_with(|s| s.borrow_mut().take());
    space::set_marking_if_alive(false);
    space::clear_overwritten_if_alive();
}

/// Cycles given up (a thread ending mid-cycle; one beside which another
/// thread writes, C587), over every thread.
static ABANDONED: AtomicU64 = AtomicU64::new(0);

/// The cycles given up so far.
pub fn abandoned_cycles() -> u64 {
    ABANDONED.load(Ordering::Relaxed)
}

thread_local!(static CYCLE: CycleSlot = const { CycleSlot(std::cell::RefCell::new(None)) });

std::thread_local! {
    /// The pages the last cycle found sparse (`sparse_percent`), and
    /// their live bytes: the next cycle's candidates for evacuation (C583;
    /// docs/research/incremental-gc.md, remembered set summarization).
    static CANDIDATES: std::cell::RefCell<Vec<(&'static space::Chunk, usize, usize)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A cycle's summaries (C584; the user's thesis's remembered set
/// summarization): for each candidate page, the slots that may point into
/// it, found as the cycle runs (the marker's fields, each minor's noted
/// slots and the fields of what it copies or scans, which the store buffer
/// and promotion bring every store of the cycle's to). A candidate whose
/// summary passes `popular_bound` is popular: dropped, not evacuated.
struct Summary {
    /// The candidates, and each one's page and live bytes (the last
    /// cycle's count).
    pages: Vec<(&'static space::Chunk, usize, usize)>,
    cands: Set<(usize, usize)>,
    slots: std::collections::HashMap<(usize, usize), Vec<usize>>,
    popular: usize,
    /// The worker's objects a write reaches, tagged at the cycle's start
    /// (K8 step 1d2: old, not the shared space's), their pages, and each
    /// slot found pointing to one: moved into the shared space at its
    /// finish (`promote_bound`).
    bound: Set<usize>,
    bound_pages: Set<(usize, usize)>,
    bound_slots: Vec<usize>,
}

std::thread_local! {
    static SUMMARY: std::cell::RefCell<Option<Summary>> = const { std::cell::RefCell::new(None) };
}

/// A summary's most slots before its page is popular: `KAYAK_GC_POPULAR`,
/// else 4096.
fn popular_bound() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("KAYAK_GC_POPULAR")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(4096)
    })
}

/// Whether a cycle under way summarizes (a minor collection's to ask).
fn summarizing() -> bool {
    SUMMARY.with(|s| s.borrow().is_some())
}

/// Slot `slot`, holding `w`: noted in its target's summary if that is a
/// candidate's page; a summary grown past its bound, its page dropped.
fn summarize(view: &View, slot: usize, w: u64) {
    SUMMARY.with(|s| {
        if let Some(sm) = s.borrow_mut().as_mut() {
            summarize_into(sm, view, slot, w);
        }
    });
}

/// `summarize`, into a summary at hand.
fn summarize_into(sm: &mut Summary, view: &View, slot: usize, w: u64) {
    let t = match w & TAG_MASK {
        TAG_PAIR => (w & !TAG_MASK) as usize,
        TAG_OBJECT | TAG_SUFFIX_REF => object_word_at(w).unwrap_or(0).wrapping_sub(8),
        _ => return,
    };
    let Some((c, p)) = view.page_of(t) else {
        return;
    };
    let k = space::page_key(c, p);
    {
        // A slot to an object bound for the shared space (K8 step 1d2).
        if sm.bound_pages.contains(&k)
            && let Some(o) = view.object_of(t)
            && sm.bound.contains(&o)
        {
            sm.bound_slots.push(slot);
        }
        if !sm.cands.contains(&k) {
            return;
        }
        let v = sm.slots.entry(k).or_default();
        v.push(slot);
        if v.len() > popular_bound() {
            sm.cands.remove(&k);
            sm.slots.remove(&k);
            sm.popular += 1;
        }
    }
}

/// The verifier's (C584): every field of a live object of this thread's
/// (marked on a snapshot page; any on a page taken since, each of which a
/// minor copied or scanned) that points into a candidate's page is in its
/// summary.
#[cold]
#[inline(never)]
fn verify_summaries(view: &View, sm: &Summary, snapshot: &Set<(usize, usize)>) {
    let have: Set<usize> = sm.slots.values().flatten().copied().collect();
    for (c, p) in space::my_pages() {
        let in_snapshot = snapshot.contains(&space::page_key(c, p));
        c.each_start(p, |a| {
            if in_snapshot && !c.is_marked(a) {
                return;
            }
            each_object(view, a, |o| {
                for f in o.fields {
                    let w = *f;
                    let t = match w & TAG_MASK {
                        TAG_PAIR => (w & !TAG_MASK) as usize,
                        TAG_OBJECT | TAG_SUFFIX_REF => object_word_at(w).unwrap_or(0).wrapping_sub(8),
                        _ => continue,
                    };
                    let Some((tc, tp)) = view.page_of(t) else { continue };
                    let slot = std::ptr::from_ref(f).addr();
                    if sm.cands.contains(&space::page_key(tc, tp)) && !have.contains(&slot) {
                        panic!(
                            "kayak: a summary missed a slot: {slot:#x} (of the object at {a:#x}) points to {t:#x}, a candidate's page ({:?})",
                            space::page_key(tc, tp)
                        );
                    }
                }
            });
        });
    }
}

/// `KAYAK_GC_SPARSE`: a page less live than this percentage is a
/// candidate of the next cycle's (C586), else 50: wider than what one
/// finish moves, since summarization waves popular pages off after they
/// are chosen (the user's point); evacuation takes the sparsest first.
fn sparse_percent() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("KAYAK_GC_SPARSE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(50)
    })
}

/// `KAYAK_GC_EVACUATE`: the live bytes a cycle's finish moves at the most
/// (C585), else 4 MB; 0, none (the summaries built and checked alone).
fn evacuate_budget() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("KAYAK_GC_EVACUATE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(4 << 20)
    })
}

fn evacuation() -> bool {
    evacuate_budget() > 0
}

/// Evacuation (C585; the thesis's): at a cycle's finish, its marks still
/// set, the candidates nothing pins (the cycle's pins; each page an
/// ambiguous word reaches now, the stack's, the owned blocks', the kept
/// objects'; what the shared roots reach) nor any holder another thread
/// may write, sparsest first, to the budget, made from-space; each slot
/// their summaries hold, of a live object outside them, taken as a field
/// is (its target copied once, a forwarding word left), then the exact
/// roots, then the copies scanned (Cheney's). What is marked on them that
/// no slot reaches is dead by now (every pointer into them is a summary's
/// or a pin's). Their pages, given back.
/// The pages nothing may move from at a cycle's finish (evacuation's,
/// C585; promotion's, K8 step 1d2): the cycle's pins; each page an
/// ambiguous word reaches now; and what the shared roots reach.
fn pins_now(m: &mut Mark<'_>, now: &Gathered) -> Set<(usize, usize)> {
    let mut pinned = m.pinned.clone();
    for &w in &now.words {
        m.word_pages(w, |_, k| {
            pinned.insert(k);
        });
    }
    let view = &m.view;
    let mut seen: Set<usize> = Set::default();
    let mut stack: Vec<usize> = Vec::new();
    for &w in &now.shared {
        stack.extend(view.object_of(w));
        stack.extend(view.object_of((w & !7).wrapping_sub(8)));
    }
    while let Some(a) = stack.pop() {
        if !seen.insert(a) || view.whose_of(a) != Whose::Mine {
            continue;
        }
        if let Some((c, p)) = view.page_of(a) {
            pinned.insert(space::page_key(c, p));
        }
        each_object(view, a, |o| {
            for f in o.fields {
                stack.extend(target(view, *f));
            }
        });
    }
    pinned
}

/// What the worker's writes reach of its own objects (K8 step 1d2), from
/// each buffered slot: every object of a snapshot page (old, settled, not
/// the shared space's) on the way, its fields followed. A large object
/// stops the way: a minor collection (a flush's first) moves it, in
/// place, and buffers its slots.
fn writes_reach(
    view: &View,
    snapshot: &Set<(usize, usize)>,
    unsettled: &std::collections::HashSet<(usize, usize)>,
) -> Set<usize> {
    let mut bound: Set<usize> = Set::default();
    let mut stack: Vec<usize> = Vec::new();
    for slot in space::shared_buffer_peek(view) {
        // SAFETY: a slot of a shared object of this thread's, read.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        stack.extend(target(view, w));
    }
    while let Some(a) = stack.pop() {
        let Some((c, p)) = view.page_of(a) else {
            continue;
        };
        let k = space::page_key(c, p);
        if c.is_shared(p)
            || view.whose_page(c, p) != Whose::Mine
            || !snapshot.contains(&k)
            || unsettled.contains(&k)
            || !bound.insert(a)
        {
            continue;
        }
        each_object(view, a, |o| {
            for f in o.fields {
                stack.extend(target(view, *f));
            }
        });
    }
    bound
}

impl Mark<'_> {
    /// A word as promotion takes it (K8 step 1d2): its target, if one of
    /// those moving, copied into the shared space (once; `moved` told the
    /// original and its copy) and the word made to point at the copy.
    fn share_moving(
        &mut self,
        w: u64,
        moving: &Set<usize>,
        moved: &mut Vec<(usize, usize)>,
    ) -> u64 {
        let s = match w & TAG_MASK {
            TAG_PAIR => (w & !TAG_MASK) as usize,
            TAG_OBJECT | TAG_SUFFIX_REF => match self
                .view
                .object_of(object_word_at(w).unwrap_or(0).wrapping_sub(8))
            {
                Some(s) => s,
                None => return w,
            },
            _ => return w,
        };
        if !moving.contains(&s) {
            return w;
        }
        // SAFETY: a word of an allocation of this thread's, read.
        let first = unsafe { std::ptr::with_exposed_provenance::<u64>(s).read() };
        let to = if first & TAG_MASK == TAG_FORWARD {
            (first & !TAG_MASK) as usize
        } else {
            let to = self.copy_shared(s);
            moved.push((s, to));
            to
        };
        w.wrapping_add(to as u64).wrapping_sub(s as u64)
    }
}

/// A cycle's finish moves what the worker's writes reach of its old
/// objects into the shared space (K8 step 1d2): each tagged at its start
/// (`writes_reach`) that it marked, nothing pins and no holder another
/// thread may write keeps, copied (`copy_shared`); each slot summarized
/// as pointing to one, the buffer's, and the exact roots, made to point
/// to its copy; the copies' fields so too (Cheney's), one left pointing
/// into the worker's heap buffered. Each original then dead: its first
/// word its copy's again, its mark cleared, its fields cleared by the
/// sweep. The objects moved, counted.
fn promote_bound(
    m: &mut Mark<'_>,
    sm: &mut Summary,
    now: &Gathered,
    snapshot: &Set<(usize, usize)>,
    large_at_start: &Set<usize>,
) -> usize {
    if sm.bound.is_empty() {
        return 0;
    }
    m.view = View::new();
    let pinned = pins_now(m, now);
    let unsettled = space::unsettled();
    let others = &m.others;
    let live = |view: &View, o: usize| -> bool {
        match view.page_of(o) {
            Some((c, p)) => !snapshot.contains(&space::page_key(c, p)) || c.is_marked(o),
            None => !large_at_start.contains(&o) || others.contains(&o),
        }
    };
    let mut moving: Set<usize> = sm
        .bound
        .iter()
        .copied()
        .filter(|&o| {
            m.view.page_of(o).is_some_and(|(c, p)| {
                let k = space::page_key(c, p);
                c.is_marked(o) && !pinned.contains(&k) && !unsettled.contains(&k)
            })
        })
        .collect();
    let buffer = space::shared_buffer_take(&m.view);
    let mut slots: Vec<usize> = sm.bound_slots.iter().chain(&buffer).copied().collect();
    slots.sort_unstable();
    slots.dedup();
    // A holder another thread may write (a live thread's; one on a page
    // adopted and unsettled) keeps what it points to where it is.
    for &slot in &slots {
        let Some(o) = m.view.object_of(slot) else {
            continue;
        };
        if live(&m.view, o)
            && (m.view.whose_of(o) == Whose::Live
                || m.view
                    .page_of(o)
                    .is_some_and(|(c, p)| unsettled.contains(&space::page_key(c, p))))
        {
            // SAFETY: a word of a live allocation, read.
            let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
            if let Some(t) = target(&m.view, w) {
                moving.remove(&t);
            }
        }
    }
    let holders: Vec<(usize, bool)> = slots
        .iter()
        .map(|&slot| {
            let keep = m
                .view
                .object_of(slot)
                .is_some_and(|o| !moving.contains(&o) && live(&m.view, o));
            (slot, keep)
        })
        .collect();
    if moving.is_empty() {
        space::shared_buffer_set(buffer);
        return 0;
    }
    let mut moved: Vec<(usize, usize)> = Vec::new();
    let write = |m: &mut Mark<'_>,
                 sm: &mut Summary,
                 slot: usize,
                 moving: &Set<usize>,
                 moved: &mut Vec<(usize, usize)>| {
        // SAFETY: a word of a live allocation of this thread's, or of the
        // shared space, read and written by this thread in its pause.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        let new = m.share_moving(w, moving, moved);
        if new != w {
            // SAFETY: as above.
            unsafe { space::word_mut(&m.view, slot).write(new) };
        }
        summarize_into(sm, &m.view, slot, new);
        new
    };
    for &(slot, keep) in &holders {
        if keep {
            write(m, sm, slot, &moving, &mut moved);
        }
    }
    for &slot in &now.exact {
        // SAFETY: a slot off the heap the host gave, live while the pause
        // runs, read and written by this thread alone.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        let new = m.share_moving(w, &moving, &mut moved);
        if new != w {
            // SAFETY: as above.
            unsafe { std::ptr::with_exposed_provenance_mut::<u64>(slot).write(new) };
        }
    }
    let mut kept = buffer;
    let mut fields: Vec<usize> = Vec::new();
    while let Some(to) = m.shared_copies.pop() {
        each_object(&m.view, to, |o| {
            for f in o.fields {
                fields.push(std::ptr::from_ref(f).addr());
            }
        });
        for slot in fields.drain(..) {
            let new = write(m, sm, slot, &moving, &mut moved);
            if target(&m.view, new).is_some_and(|t| !space::in_shared(&m.view, t)) {
                kept.push(slot);
            }
        }
    }
    if space::verifying() {
        verify_promoted(&m.view, &moved, snapshot, now);
    }
    for &(s, to) in &moved {
        // SAFETY: the original, in the worker's page, its first word made
        // its copy's again (the forwarding word gone), so that the sweep
        // reads it as a dead object.
        unsafe {
            let h = std::ptr::with_exposed_provenance::<u64>(to).read();
            space::word_mut(&m.view, s).write(h);
        }
        if let Some((c, _)) = m.view.page_of(s) {
            c.unmark(s);
        }
    }
    space::shared_buffer_set(kept);
    PROMOTED.fetch_add(moved.len() as u64, Ordering::Relaxed);
    m.moved_words = 0;
    moved.len()
}

/// Whether a flush must force collections (K8 step 1d3): a slot of the
/// shared space, buffered or noted since, pointing to an object of the
/// worker's heap; under
/// `KAYAK_GC_STRESS`, always, so that its paths run.
pub fn flush_due() -> bool {
    if !hosted() {
        return false;
    }
    space::stressed() || flush_due_moving()
}

/// The collections a flush forces (K8 step 1d3), as its host runs them
/// (its frames known): a minor one, which moves what the writes reach
/// young; then, where the major is an incremental cycle and a write still
/// reaches an old object, the cycle under way finished and, if one is
/// still buffered (written after that cycle began), a cycle begun and run
/// whole, which tags it at its start and moves it at its finish.
pub fn flush_work() {
    collect_minor();
    if !incremental() || !flush_due_moving() {
        return;
    }
    cycle_complete();
    if flush_due_moving() {
        cycle_begin();
        cycle_complete();
    }
}

/// Whether every write the worker made has moved into the shared space:
/// no slot of it, buffered or noted since, reaches the worker's heap (K8
/// step 1e2: what a flush makes its claims full by).
pub fn writes_moved() -> bool {
    !flush_due_moving()
}

/// Whether the collections a flush forces must leave no write unmoved
/// (K8 step 1e): under the incremental cycle, its roots all exact (none
/// pinned). What the verifier checks of each flush.
pub fn flush_moves_all() -> bool {
    hosted() && incremental() && host().exact()
}

/// `flush_due`, not under stress: whether a write still reaches an
/// object of the worker's.
fn flush_due_moving() -> bool {
    let view = View::new();
    space::shared_buffer_peek(&view).into_iter().any(|slot| {
        // SAFETY: a slot of a shared object of this thread's, read.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        target(&view, w)
            .is_some_and(|t| !space::in_shared(&view, t) && view.whose_of(t) == Whose::Mine)
    })
}

/// The objects moved into the shared space at cycles' finishes (K8 step
/// 1d2), over every thread.
static PROMOTED: AtomicU64 = AtomicU64::new(0);

/// The objects promotion moved so far.
pub fn promoted_objects() -> u64 {
    PROMOTED.load(Ordering::Relaxed)
}

/// The verifier's (K8 step 1d2): after promotion, no field of a live
/// object (of the worker's, or of the shared space), nor an exact root,
/// points at an original moved.
#[cold]
#[inline(never)]
fn verify_promoted(
    view: &View,
    moved: &[(usize, usize)],
    snapshot: &Set<(usize, usize)>,
    now: &Gathered,
) {
    let gone: Set<usize> = moved.iter().map(|&(s, _)| s).collect();
    let into = |w: u64| -> Option<usize> {
        let s = match w & TAG_MASK {
            TAG_PAIR => (w & !TAG_MASK) as usize,
            TAG_OBJECT | TAG_SUFFIX_REF => {
                view.object_of(object_word_at(w).unwrap_or(0).wrapping_sub(8))?
            }
            _ => return None,
        };
        gone.contains(&s).then_some(s)
    };
    for (c, p) in space::my_pages() {
        let in_snapshot = snapshot.contains(&space::page_key(c, p));
        c.each_start(p, |a| {
            if gone.contains(&a) || (in_snapshot && !c.is_marked(a)) {
                return;
            }
            each_object(view, a, |o| {
                for f in o.fields {
                    if let Some(s) = into(*f) {
                        panic!(
                            "kayak: promotion missed a slot: {:#x} (of the object at {a:#x}) points to {s:#x}, moved into the shared space",
                            std::ptr::from_ref(f).addr()
                        );
                    }
                }
            });
        });
    }
    for &slot in &now.exact {
        // SAFETY: a slot off the heap the host gave, read.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        if let Some(s) = into(w) {
            panic!("kayak: promotion missed an exact root at {slot:#x}, pointing to {s:#x}");
        }
    }
}

fn evacuate(
    m: &mut Mark<'_>,
    sm: &Summary,
    now: &Gathered,
    snapshot: &Set<(usize, usize)>,
    large_at_start: &Set<usize>,
) -> Vec<(&'static space::Chunk, usize)> {
    let t = std::time::Instant::now();
    let pinned = pins_now(m, now);
    let unsettled = space::unsettled();
    // What it reached of large objects, apart as `m` copies (it reaches
    // nothing more as it evacuates).
    let others = std::mem::take(&mut m.others);
    // A holder's liveness: marked on a snapshot page, else live by its rule
    // (a page taken since; a large object reached, or made since).
    let live = |view: &View, o: usize| -> bool {
        match view.page_of(o) {
            Some((c, p)) => !snapshot.contains(&space::page_key(c, p)) || c.is_marked(o),
            None => !large_at_start.contains(&o) || others.contains(&o),
        }
    };
    let mut order: Vec<_> = sm
        .pages
        .iter()
        .copied()
        .filter(|&(c, p, _)| {
            let k = space::page_key(c, p);
            sm.cands.contains(&k) && !pinned.contains(&k) && !unsettled.contains(&k)
        })
        .collect();
    order.sort_by_key(|&(_, _, b)| b);
    let mut chosen: Vec<(&'static space::Chunk, usize)> = Vec::new();
    let mut bytes = 0;
    let none: Vec<usize> = Vec::new();
    for (c, p, b) in order {
        if bytes + b > evacuate_budget() {
            break;
        }
        let k = space::page_key(c, p);
        // A holder another thread may write (a live one's; one on a page
        // adopted and unsettled) keeps the page where it is.
        let slots = sm.slots.get(&k).unwrap_or(&none);
        let kept = slots.iter().any(|&slot| {
            m.view.object_of(slot).is_some_and(|o| {
                live(&m.view, o)
                    && (m.view.whose_of(o) == Whose::Live
                        || m.view
                            .page_of(o)
                            .is_some_and(|(c, p)| unsettled.contains(&space::page_key(c, p))))
            })
        });
        if kept {
            continue;
        }
        bytes += b;
        chosen.push((c, p));
    }
    if verbose() {
        eprintln!(
            "kayak: evacuation: {} candidates, {} pinned, {} chosen ({bytes} bytes)",
            sm.pages.len(),
            sm.pages
                .iter()
                .filter(|&&(c, p, _)| pinned.contains(&space::page_key(c, p)))
                .count(),
            chosen.len()
        );
    }
    if chosen.is_empty() {
        m.others = others;
        return chosen;
    }
    for &(c, p) in &chosen {
        c.set_from(p, true);
    }
    m.summarizing = false;
    m.evacuating = true;
    m.moving = true;
    m.view = View::new();
    for &(c, p) in &chosen {
        for &slot in sm.slots.get(&space::page_key(c, p)).unwrap_or(&none) {
            let Some(o) = m.view.object_of(slot) else {
                continue;
            };
            let in_from = m.view.page_of(o).is_some_and(|(c, _)| c.is_from(o));
            if in_from || !live(&m.view, o) {
                continue;
            }
            // SAFETY: a word of a live allocation, read.
            let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
            let new = m.field(w, Way::Own);
            if new != w {
                // SAFETY: as above, the slot written, by this thread in its
                // pause (or an ended thread's object, which runs no Rust).
                unsafe { space::word_mut(&m.view, slot).write(new) };
            }
        }
    }
    for &slot in &now.exact {
        // SAFETY: a slot off the heap the host gave, live while the pause
        // runs, read and written by this thread alone.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        let new = m.field(w, Way::Own);
        if new != w {
            // SAFETY: as above.
            unsafe { std::ptr::with_exposed_provenance_mut::<u64>(slot).write(new) };
        }
    }
    m.cheney();
    m.evacuating = false;
    m.others = others;
    for &(c, p) in &chosen {
        c.set_from(p, false);
        c.clear_marks(p);
    }
    EVACUATED.fetch_add(chosen.len() as u64, Ordering::Relaxed);
    if stats_on() {
        let r = Ordering::Relaxed;
        STATS_EVACUATED.fetch_add(chosen.len() as u64, r);
        STATS_EVACUATED_WORDS.fetch_add(m.moved_words as u64, r);
        EVACUATE_MAX_NS.fetch_max(t.elapsed().as_nanos() as u64, r);
    }
    m.moved_words = 0;
    m.copies.clear();
    m.copy_dests.clear();
    chosen
}

/// The verifier's (C585): after evacuation, no field of a live object of
/// this thread's, nor an exact root, points into a page evacuated.
#[cold]
#[inline(never)]
fn verify_evacuated(
    view: &View,
    gone: &Set<(usize, usize)>,
    snapshot: &Set<(usize, usize)>,
    now: &Gathered,
) {
    let into = |w: u64| -> Option<usize> {
        let t = match w & TAG_MASK {
            TAG_PAIR => (w & !TAG_MASK) as usize,
            TAG_OBJECT | TAG_SUFFIX_REF => object_word_at(w).unwrap_or(0).wrapping_sub(8),
            _ => return None,
        };
        let (c, p) = view.page_of(t)?;
        gone.contains(&space::page_key(c, p)).then_some(t)
    };
    for (c, p) in space::my_pages() {
        let k = space::page_key(c, p);
        if gone.contains(&k) {
            continue;
        }
        let in_snapshot = snapshot.contains(&k);
        c.each_start(p, |a| {
            if in_snapshot && !c.is_marked(a) {
                return;
            }
            each_object(view, a, |o| {
                for f in o.fields {
                    if let Some(t) = into(*f) {
                        panic!(
                            "kayak: evacuation left a field pointing at a page it freed: {:#x} (of the object at {a:#x}) to {t:#x}",
                            std::ptr::from_ref(f).addr()
                        );
                    }
                }
            });
        });
    }
    for &slot in &now.exact {
        // SAFETY: a slot off the heap the host gave, live while the pause
        // runs.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        if let Some(t) = into(w) {
            panic!(
                "kayak: evacuation left an exact root at {slot:#x} pointing at a page it freed, to {t:#x}"
            );
        }
    }
}

/// Evacuation's counts, over every cycle.
static STATS_EVACUATED: AtomicU64 = AtomicU64::new(0);
/// The pages evacuated, over every thread's cycles, counted always (a
/// test's to read).
static EVACUATED: AtomicU64 = AtomicU64::new(0);

/// The pages evacuated so far, by every thread's cycles.
pub fn evacuated_pages() -> u64 {
    EVACUATED.load(Ordering::Relaxed)
}
static STATS_EVACUATED_WORDS: AtomicU64 = AtomicU64::new(0);
static EVACUATE_MAX_NS: AtomicU64 = AtomicU64::new(0);

/// The summaries' counts, over every cycle.
static STATS_SUMMARIZED: AtomicU64 = AtomicU64::new(0);
static STATS_SUMMARY_SLOTS: AtomicU64 = AtomicU64::new(0);
static STATS_POPULAR: AtomicU64 = AtomicU64::new(0);

/// The candidates chosen, and their live bytes, over every cycle.
static STATS_CANDIDATES: AtomicU64 = AtomicU64::new(0);
static STATS_CANDIDATE_BYTES: AtomicU64 = AtomicU64::new(0);

/// Cycles, slices, and the longest slice's and finish's pauses, for the
/// report.
static CYCLES: AtomicU64 = AtomicU64::new(0);
static SLICES: AtomicU64 = AtomicU64::new(0);
static SLICE_MAX_NS: AtomicU64 = AtomicU64::new(0);
static EDGE_MAX_NS: AtomicU64 = AtomicU64::new(0);

/// Whether this thread's cycle is under way.
pub fn cycling() -> bool {
    CYCLE.with(|c| c.0.borrow().is_some())
}

/// A cycle begun: a minor collection first (so that no object is young in
/// the snapshot, which then holds only old pages), then, in a pause, the
/// roots taken as a major collection takes them, what every kept object of
/// the thread's holds shaded (its words change with no barrier: a kept
/// mailbox's taken message), and marking on.
#[inline(never)]
pub fn cycle_begin() {
    let _pause = crate::pauses::begin(crate::pauses::Kind::Begin);
    if cycling() {
        return;
    }
    collect_minor();
    let mut saved = [0usize; 12];
    host().spill(&mut saved);
    let saved = std::hint::black_box(saved);
    cycle_begin_from(&saved, std::ptr::from_ref(&saved).addr());
    std::hint::black_box(&saved);
}

#[inline(never)]
fn cycle_begin_from(saved: &[usize; 12], from: usize) {
    let t = std::time::Instant::now();
    space::begin_slice();
    // The shared space's bump left (K8): what is made after is on a page
    // not in the snapshot, live by its rule.
    space::shared_bump_reset();
    // Each region constant's space too (C769): what is placed as the cycle
    // marks goes to a page not in its snapshot, live by its rule, not onto
    // one the cycle sweeps with it unmarked.
    space::placed_bumps_reset();
    // What points to void pages traced anew by the cycle (C778).
    space::void_major_begin();
    // No orphans adopted here (C581): an ended thread's pages are adopted by
    // a collection, which takes their fields as noted slots (what they hold
    // of their young objects no barrier of this thread's saw); adopted in a
    // cycle's start, the next collection's verifier found an old object of
    // theirs pointing to a young one unnoted (rr, a_message_wrapped_...).
    let roots: &'static Gathered = Box::leak(Box::new(host().roots(saved, from)));
    // The snapshot's pages: the thread's, but those adopted and unsettled
    // (another thread's collection may still write them, so marking leaves
    // their objects unmarked): live by the snapshot's rule, else one
    // settled as the cycle runs would be swept, nothing on it marked
    // (found by `a_message_wrapped_and_sent_back_kept`, its list cut).
    // Their objects scanned all the same, below (C587).
    let unsettled = space::unsettled();
    let mine: Vec<_> = space::my_pages()
        .into_iter()
        .filter(|&(c, p)| !unsettled.contains(&space::page_key(c, p)))
        .collect();
    let snapshot: &'static Set<(usize, usize)> = Box::leak(Box::new(
        mine.iter().map(|&(c, p)| space::page_key(c, p)).collect(),
    ));
    let none: &'static Set<usize> = Box::leak(Box::new(Set::default()));
    let view = View::new();
    let large_at_start: Set<usize> = view.my_large().collect();
    let mut m = Mark {
        view,
        kept: &roots.kept,
        kept_reached: Set::default(),
        kept_whole: Set::default(),
        kept_work: Vec::new(),
        marked: 0,
        others: Set::default(),
        pinned: Set::default(),
        work: Vec::new(),
        whole: Set::default(),
        noting: false,
        report: Set::default(),
        found: Vec::new(),
        found_kept: Vec::new(),
        fields: Vec::new(),
        minor: false,
        young_large: none,
        moving: false,
        checked: space::verifying(),
        copies: Vec::new(),
        copy_dests: Vec::new(),
        dest: 0,
        evacuated_words: 0,
        scanned: Vec::new(),
        page_scan: 0,
        last_page: 0,
        dfs: std::collections::VecDeque::new(),
        moved_words: 0,
        snapshot: Some(snapshot),
        summarizing: false,
        evacuating: false,
        shared_copies: Vec::new(),
        bound_work: Vec::new(),
        buffered: Vec::new(),
    };
    // The last cycle's candidates still the snapshot's, summarized as this
    // one runs (C584): the marker's fields from its roots on, and each
    // minor's.
    let pages: Vec<_> = CANDIDATES
        .with(|k| std::mem::take(&mut *k.borrow_mut()))
        .into_iter()
        .filter(|&(c, p, _)| snapshot.contains(&space::page_key(c, p)))
        .collect();
    let cands: Set<(usize, usize)> = pages
        .iter()
        .map(|&(c, p, _)| space::page_key(c, p))
        .collect();
    // What the worker's writes reach of its old objects (K8 step 1d2):
    // tagged before anything is marked, so that each slot to one the
    // cycle finds is summarized, to be moved at its finish.
    let bound = writes_reach(&m.view, snapshot, &unsettled);
    if !cands.is_empty() || !bound.is_empty() {
        let bound_pages = bound
            .iter()
            .filter_map(|&o| m.view.page_of(o))
            .map(|(c, p)| space::page_key(c, p))
            .collect();
        SUMMARY.with(|s| {
            *s.borrow_mut() = Some(Summary {
                pages,
                cands,
                slots: std::collections::HashMap::new(),
                popular: 0,
                bound,
                bound_pages,
                bound_slots: Vec::new(),
            })
        });
    }
    m.summarizing = summarizing();
    for &w in &roots.constants {
        m.ambiguous(w, Way::Whole);
    }
    m.drain_whole();
    m.noting = true;
    for &w in &roots.shared {
        m.ambiguous(w, Way::Whole);
    }
    m.drain_whole();
    m.noting = false;
    for &w in &roots.words {
        m.ambiguous(w, Way::Own);
    }
    for k in roots.kept.mine_unshared() {
        m.kept_visit(k, Way::Own);
    }
    for &slot in &roots.exact {
        // SAFETY: a slot off the heap the host gave, live while the pause
        // runs, read by this thread alone.
        let w = unsafe { std::ptr::with_exposed_provenance::<u64>(slot).read() };
        m.field(w, Way::Own);
    }
    // The unsettled pages' objects, live by the snapshot's rule, each
    // scanned (C587): they were the thread's at the snapshot, and may be the
    // one way to what it marks (a `par` branch's value adopted, its cells'
    // tails the maker's), and hold slots its summaries need.
    for (c, p) in space::my_pages() {
        if unsettled.contains(&space::page_key(c, p)) {
            c.each_start(p, |a| m.work.push((a, Way::Own, Whose::Mine)));
        }
    }
    m.moving = true;
    space::set_marking(true);
    // Its work, estimated: what the last cycle marked, else a page's worth
    // of small objects for each of the snapshot's pages; its room, half the
    // snapshot's pages (at least 64), which the program may take as it
    // marks: the heap grows by half at the most before the cycle ends.
    let pages = mine.len();
    let estimate = match LAST_MARKED.get() {
        0 => pages * (space::PAGE_BYTES / 32),
        n => n,
    };
    let taken = space::taken();
    CYCLE.with(|c| {
        *c.0.borrow_mut() = Some(Cycle {
            roots,
            snapshot,
            snapshot_pages: mine,
            none,
            large_at_start,
            m,
            slices: 0,
            estimate,
            allowance: (pages as u64 / 2).max(64),
            taken_at_start: taken,
            taken_at_slice: taken,
        })
    });
    space::end_slice();
    CYCLES.fetch_add(1, Ordering::Relaxed);
    EDGE_MAX_NS.fetch_max(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
}

/// A slice of this thread's cycle, if one is under way: the words the
/// barrier logged shaded, then at most a budget of what is left to mark
/// followed; once nothing is, the cycle finished.
#[inline(never)]
pub fn cycle_slice() {
    let _pause = crate::pauses::begin(crate::pauses::Kind::Slice);
    let t = std::time::Instant::now();
    space::begin_slice();
    let done = CYCLE.with(|c| {
        let mut c = c.0.borrow_mut();
        let Some(cy) = c.as_mut() else { return false };
        cy.slices += 1;
        // Paced: what is left, over the room left, for each page taken
        // since; the room gone, finished now.
        let taken = space::taken();
        let used = taken - cy.taken_at_start;
        if used >= cy.allowance {
            return true;
        }
        if cy.m.marked > cy.estimate {
            cy.estimate = 2 * cy.m.marked;
        }
        let left = (cy.estimate - cy.m.marked) as u64;
        let since = (taken - cy.taken_at_slice).max(1);
        cy.taken_at_slice = taken;
        let paced = (left * since).div_ceil(cy.allowance - used) as usize;
        let m = &mut cy.m;
        m.view = View::new();
        for w in space::take_overwritten() {
            m.field(w, Way::Own);
        }
        let mut budget = slice_budget().max(paced);
        while budget > 0 {
            if let Some((a, way, whose)) = m.work.pop() {
                m.scan(a, way, whose);
                budget -= 1;
            } else if !m.drain_kept_one() {
                break;
            }
        }
        m.work.is_empty() && m.kept_work.is_empty()
    });
    space::end_slice();
    SLICES.fetch_add(1, Ordering::Relaxed);
    SLICE_MAX_NS.fetch_max(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
    if done {
        cycle_finish();
    }
}

/// `cycle_finish_from`, after a minor collection, its registers spilled
/// for the evacuation's roots.
fn cycle_finish() {
    let _pause = crate::pauses::begin(crate::pauses::Kind::Finish);
    collect_minor();
    let mut saved = [0usize; 12];
    host().spill(&mut saved);
    let saved = std::hint::black_box(saved);
    cycle_finish_from(&saved, std::ptr::from_ref(&saved).addr());
    std::hint::black_box(&saved);
}

/// The cycle's end, in a pause: a minor collection first (no young object
/// left untraced to be made old unseen), then the barrier's last words
/// shaded and what they reach marked, marking off, and the snapshot's pages
/// swept (as `KAYAK_GC_MAJOR=mark`'s: a page it marked nothing on freed,
/// the rest's dead objects cleared), its large objects not reached freed,
/// what this thread keeps that no word reached retired: a major
/// collection's end.
#[inline(never)]
fn cycle_finish_from(saved: &[usize; 12], from: usize) {
    let t = std::time::Instant::now();
    space::begin_collection();
    let Some(cy) = CYCLE.with(|c| c.0.borrow_mut().take()) else {
        space::end_collection(&[], true);
        return;
    };
    let Cycle {
        roots,
        snapshot,
        none,
        large_at_start,
        mut m,
        ..
    } = cy;
    m.view = View::new();
    loop {
        let ws = space::take_overwritten();
        if ws.is_empty() && m.work.is_empty() && m.kept_work.is_empty() {
            break;
        }
        for w in ws {
            m.field(w, Way::Own);
        }
        loop {
            if let Some((a, way, whose)) = m.work.pop() {
                m.scan(a, way, whose);
            } else if !m.drain_kept_one() {
                break;
            }
        }
    }
    space::set_marking(false);
    LAST_MARKED.set(m.marked.max(1));
    // The summaries (C584): checked against a whole scan under the verifier,
    // counted, then used: the candidates nothing pins evacuated (C585).
    let mut evacuated: Set<(usize, usize)> = Set::default();
    let mut freed: Vec<(&'static space::Chunk, usize)> = Vec::new();
    if let Some(mut sm) = SUMMARY.with(|s| s.borrow_mut().take()) {
        if space::verifying() {
            verify_summaries(&m.view, &sm, snapshot);
        }
        // What the worker's writes reach of its old objects moved into the
        // shared space (K8 step 1d2), before evacuation, which the copies'
        // fields are summarized for.
        {
            let now = host().roots(saved, from);
            let n = promote_bound(&mut m, &mut sm, &now, snapshot, &large_at_start);
            if verbose() && n > 0 {
                eprintln!("kayak: promoted into the shared space: {n} objects");
            }
        }
        if stats_on() {
            let r = Ordering::Relaxed;
            STATS_SUMMARIZED.fetch_add(sm.cands.len() as u64, r);
            STATS_SUMMARY_SLOTS.fetch_add(sm.slots.values().map(|v| v.len() as u64).sum(), r);
            STATS_POPULAR.fetch_add(sm.popular as u64, r);
        }
        if evacuation() {
            let now = host().roots(saved, from);
            freed = evacuate(&mut m, &sm, &now, snapshot, &large_at_start);
            evacuated = freed.iter().map(|&(c, p)| space::page_key(c, p)).collect();
            if space::verifying() {
                verify_evacuated(&m.view, &evacuated, snapshot, &now);
            }
        }
    }
    // The buffer it leaves (K8 step 1d1): what it was of objects live, a
    // page's not the snapshot's being so by its rule.
    forget_bound();
    let buffer = buffer_left(&m.view, space::shared_buffer_take(&m.view), |o| {
        shared_kept()
            || match m.view.page_of(o) {
                Some((c, p)) => !snapshot.contains(&space::page_key(c, p)) || c.is_marked(o),
                None => !large_at_start.contains(&o) || m.others.contains(&o),
            }
    });
    let Mark {
        view,
        marked,
        others,
        report,
        kept_reached,
        ..
    } = m;
    host().reported(report.into_iter().collect(), roots.reach_from, false);
    space::free_large(|a| {
        others.contains(&a)
            || (shared_kept() && view.is_shared_large(a))
            || !large_at_start.contains(&a)
    });
    let mut swept: Vec<(&'static space::Chunk, usize)> = freed;
    let mut sparse: Vec<(&'static space::Chunk, usize, usize)> = Vec::new();
    let mut occupancy: Vec<(u32, usize)> = Vec::new();
    let unsettled = space::unsettled();
    for (c, p) in space::my_pages() {
        let k = space::page_key(c, p);
        if evacuated.contains(&k) {
            continue;
        }
        if !snapshot.contains(&k) || unsettled.contains(&k) || (c.is_shared(p) && shared_kept()) {
            c.clear_marks(p);
            continue;
        }
        let mut live = false;
        c.each_start(p, |a| live |= c.is_marked(a));
        if !live {
            if c.is_placed(p) && stats_on() {
                occupancy.push((space::space_of_page(c, p), 0));
            }
            swept.push((c, p));
            continue;
        }
        // Its live bytes counted as it is swept (C583, evacuation's
        // liveness): a page sparse enough a candidate of the next cycle's.
        let mut live_bytes = 0usize;
        c.each_start(p, |a| {
            if c.is_marked(a) {
                let mut end = a;
                each_object(&view, a, |o| end = end.max(o.end));
                live_bytes += end - a;
                return;
            }
            each_object(&view, a, |o| {
                for f in o.fields {
                    // SAFETY: a field of a dead object of this thread's
                    // page, which no one reads but a stale word's
                    // collection.
                    unsafe {
                        space::word_mut(&view, std::ptr::from_ref(f).addr()).write(0);
                    }
                }
            });
        });
        c.clear_marks(p);
        if c.is_placed(p) && stats_on() {
            occupancy.push((space::space_of_page(c, p), live_bytes / 8));
        }
        // Not the shared space's (K8), which is not evacuated. A region
        // constant's space's is since C775, its objects copied within it.
        if !c.is_shared(p)
            && !c.is_transient(p)
            && live_bytes * 100 < space::PAGE_BYTES * sparse_percent()
        {
            sparse.push((c, p, live_bytes));
        }
    }
    if !occupancy.is_empty() {
        // Of the pages the cycle began with: what is placed after is live
        // by its snapshot's rule.
        occupancy_note(&occupancy);
    }
    let candidates = sparse.len();
    let moved_bytes: usize = sparse.iter().map(|&(_, _, b)| b).sum();
    CANDIDATES.with(|k| *k.borrow_mut() = sparse);
    if stats_on() {
        let r = Ordering::Relaxed;
        STATS_CANDIDATES.fetch_add(candidates as u64, r);
        STATS_CANDIDATE_BYTES.fetch_add(moved_bytes as u64, r);
    }
    LAST.set(Last {
        reached: marked + others.len(),
        moved: 0,
        pinned_pages: 0,
        freed_pages: swept.len(),
    });
    if verbose() {
        eprintln!(
            "kayak: cycle finished: {} marked, {} pages freed ({} evacuated), {} candidates for the next",
            marked,
            swept.len(),
            evacuated.len(),
            candidates
        );
    }
    space::end_collection(&swept, false);
    space::shared_buffer_set(buffer);
    host().retire(&|k| {
        kept_reached.contains(&k) || roots.kept.find(k).is_none_or(|i| i.start != k || !i.mine)
    });
    COLLECTIONS.fetch_add(1, Ordering::Relaxed);
    EDGE_MAX_NS.fetch_max(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
    // SAFETY: each leaked at the cycle's start for its marking, which is
    // done; nothing borrows them now.
    unsafe {
        drop(Box::from_raw(std::ptr::from_ref(roots).cast_mut()));
        drop(Box::from_raw(std::ptr::from_ref(snapshot).cast_mut()));
        drop(Box::from_raw(std::ptr::from_ref(none).cast_mut()));
    }
}

/// While the thread waits (the scheduler's `timers_wait`, about to sleep,
/// C582): its cycle's marking, as much as till `until` on the clock of
/// `now` (none: a slice's budget), but never its finish, which runs a minor
/// collection (objects move), left to the next refill. Marking moves
/// nothing, so a wait inside a runtime's routine may mark.
pub fn cycle_idle(now: &dyn Fn() -> i64, until: Option<i64>) {
    if !cycling() {
        return;
    }
    space::begin_slice();
    CYCLE.with(|c| {
        let mut c = c.0.borrow_mut();
        let Some(cy) = c.as_mut() else { return };
        let m = &mut cy.m;
        m.view = View::new();
        loop {
            for w in space::take_overwritten() {
                m.field(w, Way::Own);
            }
            let mut budget = slice_budget();
            while budget > 0 {
                if let Some((a, way, whose)) = m.work.pop() {
                    m.scan(a, way, whose);
                    budget -= 1;
                } else if !m.drain_kept_one() {
                    break;
                }
            }
            let done = m.work.is_empty() && m.kept_work.is_empty();
            if done || until.is_none_or(|t| now() >= t) {
                break;
            }
        }
    });
    space::end_slice();
}

/// This thread's cycle, if one is under way, finished now (a collection
/// asked for whole: `collect`).
pub fn cycle_complete() {
    let _pause = crate::pauses::begin(crate::pauses::Kind::Finish);
    while cycling() {
        cycle_slice();
    }
}

/// The cycles' report (`KAYAK_GC_STATS`): how many, their slices, the
/// longest slice and the longest start or finish.
fn report_cycles() {
    let n = CYCLES.load(Ordering::Relaxed);
    if n > 0 {
        eprintln!(
            "kayak-gc: {} incremental cycles, {} slices, the longest slice {:.3} ms, the longest start or finish {:.3} ms",
            n,
            SLICES.load(Ordering::Relaxed),
            SLICE_MAX_NS.load(Ordering::Relaxed) as f64 / 1e6,
            EDGE_MAX_NS.load(Ordering::Relaxed) as f64 / 1e6
        );
        let k = STATS_CANDIDATES.load(Ordering::Relaxed);
        eprintln!(
            "kayak-gc: evacuation's candidates: {} pages under {}% live ({:.1} MB of pages), {:.1} MB live on them to move",
            k,
            sparse_percent(),
            (k as usize * space::PAGE_BYTES) as f64 / 1e6,
            STATS_CANDIDATE_BYTES.load(Ordering::Relaxed) as f64 / 1e6
        );
        eprintln!(
            "kayak-gc: summaries: {} pages summarized, {} slots, {} popular dropped",
            STATS_SUMMARIZED.load(Ordering::Relaxed),
            STATS_SUMMARY_SLOTS.load(Ordering::Relaxed),
            STATS_POPULAR.load(Ordering::Relaxed)
        );
        eprintln!(
            "kayak-gc: evacuated: {} pages, {:.1} MB moved, the longest evacuation {:.3} ms",
            STATS_EVACUATED.load(Ordering::Relaxed),
            (8 * STATS_EVACUATED_WORDS.load(Ordering::Relaxed)) as f64 / 1e6,
            EVACUATE_MAX_NS.load(Ordering::Relaxed) as f64 / 1e6
        );
    }
}

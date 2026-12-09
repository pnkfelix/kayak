//! The heap's space (C507; `TODO.md` §54, a collector's first step): every
//! object of the heap, of Fixpt's layout or a pair, made by bumping in a
//! page of the thread's, as Fixpt's heap is one space of words. Pages are
//! `PAGE_BYTES`, taken a page at a time from chunks the process shares, so
//! that a page is one thread's (a thread's collection is of its pages,
//! `obj::collect`, `TODO.md` §55 item 2's heap per thread). Each chunk
//! keeps a bit per word, set at an object's first word: where an object
//! starts, found from any word inside it (Bartlett's ambiguous roots, an
//! interior pointer), without reading what the heap holds. An object past
//! `LARGE_BYTES` is a block of its own, noted apart.
//!
//! Allocation is the safepoint (C511): where a page is full, or at every
//! allocation under `KAYAK_GC_STRESS`, the thread's pages may be collected
//! (`obj::collect`), and the pages it frees are taken again before a chunk
//! is. A large object is never moved; one no collection of its thread's
//! reached is freed (C513), once every collection running as it was found
//! so has ended (`Epochs`: one may hold it in its view, from a stale
//! word). A thread that ends gives its pages and large objects to its
//! heir (a `par` branch's maker, C512), or else to whichever thread
//! collects next (`ORPHANS`), which copies from them once every collection
//! that may have seen them an ended thread's, to write, has ended.

use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// A page's bytes: what a thread takes at once, and what a collector
/// pins whole (Bartlett's).
pub const PAGE_BYTES: usize = 1 << 15;

/// A chunk's pages: what the process asks of the allocator at once.
const CHUNK_PAGES: usize = 64;
const CHUNK_BYTES: usize = PAGE_BYTES * CHUNK_PAGES;
/// A chunk is aligned to its size, so that a word's chunk is its address
/// shifted (C511).
const CHUNK_SHIFT: u32 = CHUNK_BYTES.trailing_zeros();
const CHUNK_WORDS: usize = CHUNK_BYTES / 8;
const PAGE_WORDS: usize = PAGE_BYTES / 8;

/// Past this, an object is a block of its own: a page holds four at least.
pub const LARGE_BYTES: usize = PAGE_BYTES / 4;

/// A chunk: its words, and a bit for each, set where an object starts.
pub struct Chunk {
    base: *mut u64,
    starts: &'static [AtomicU64],
    /// A collection's marks, a bit per word as `starts`: each word of them
    /// within one page, written by its page's thread alone.
    marks: &'static [AtomicU64],
    /// The pages a collection copies from, a bit each, while it runs.
    from: AtomicU64,
    /// The pages taken since their thread's last collection, a bit each
    /// (young: TODO §54 step 4's generations). Every other page given is
    /// old: what its last collection kept, copied or pinned.
    young: AtomicU64,
    /// The pages of the shared space (K8, docs/research/k8-threads.md:
    /// I-cells and mailboxes), a bit each: never copied from nor
    /// evacuated, never young; marked and swept by their worker's major
    /// collections and cycles, which at one worker are the shared space's
    /// stop-the-world ones.
    shared: AtomicU64,
    /// The pages of a region constant's space (C765; Fixpt's `(place-of
    /// @c)`, b3d189d8), a bit each: allocated into directly by `placing`,
    /// never young, so no minor collection copies what is there; never
    /// copied from by a major one either, which marks what it reaches there
    /// in place and frees a page with nothing reached, as it sweeps the
    /// shared space's. A constant's data so stays apart from the rest.
    placed: AtomicU64,
    /// The pages of a closed place's space (C778), a bit each: no thread's,
    /// no object on them, not yet given again, till a major collection
    /// finds no field pointing there (a dead object a stale stack word
    /// keeps may hold one; given again, the page's new objects would be
    /// read through it).
    void: AtomicU64,
    /// The pages of a place a program made (C778, a `letrena`'s), a bit
    /// each: given again to its thread's next place as soon as it closes
    /// (from its void pages), so never copied from (a stale word to an
    /// object there no longer, read as one, would be), and a word to no
    /// object's start there left as a collection meets it.
    transient: AtomicU64,
    /// For each page, the thread it is given to (its `ThreadId`'s
    /// number), 0 while no thread has it.
    owners: [AtomicU64; CHUNK_PAGES],
    /// For each placed page, its space's number (`space_named`); 0 for any
    /// other (C768: the remembered set's census by space).
    spaces: [std::sync::atomic::AtomicU32; CHUNK_PAGES],
}

// SAFETY: a chunk's words are only bumped into, and collected, by the
// thread its page is given to; its base, the address of memory kept for
// the run.
unsafe impl Send for Chunk {}
unsafe impl Sync for Chunk {}

/// The process's chunks, by their bases, and the next page not yet given
/// of the last made; the pages a collection freed, to be given again.
struct Pool {
    chunks: Vec<&'static Chunk>,
    last: Option<&'static Chunk>,
    next_page: usize,
    free: Vec<(&'static Chunk, usize)>,
}

static POOL: Mutex<Pool> = Mutex::new(Pool {
    chunks: Vec::new(),
    last: None,
    next_page: CHUNK_PAGES,
    free: Vec::new(),
});

/// Objects each a block of their own: their first word, words, and the
/// thread that made each.
static LARGE: Mutex<Vec<(usize, usize, u64)>> = Mutex::new(Vec::new());

/// The large objects of the shared space (K8): each one moved there by
/// being noted here, in place, as a large object never moves; its owner
/// the worker still, which marks and sweeps it as it does its shared
/// pages.
static SHARED_LARGE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// The thread's page: where the next object goes, where an allocation
/// goes to `refill` (the page's end; under stress, where the next goes),
/// the page's end, and its chunk; the pages it has, and how many it took
/// since its last collection.
struct Bump {
    at: Cell<*mut u64>,
    end: Cell<*mut u64>,
    limit: Cell<*mut u64>,
    chunk: Cell<Option<&'static Chunk>>,
    /// The shared space's bump (K8): its page's next word and end, and its
    /// chunk; null till its first object, and after a major collection or
    /// a cycle's start, so that what is made after is on a page the
    /// collection does not sweep.
    shared_at: Cell<*mut u64>,
    shared_limit: Cell<*mut u64>,
    shared_chunk: Cell<Option<&'static Chunk>>,
    pages: RefCell<Vec<(&'static Chunk, usize)>>,
    since: Cell<usize>,
    /// The pages (with its large objects') at which its next major
    /// collection is due: three times what its last kept (TODO §54 step
    /// 4b's (d)).
    due: Cell<usize>,
    /// While a collection runs, or a caller holds what no root sees
    /// (`NoCollect`), none starts.
    held: Cell<usize>,
    /// Allocations under stress since its last collection, and their
    /// words; its collections under stress.
    ticks_since: Cell<u64>,
    words_since: Cell<usize>,
    stressed: Cell<u64>,
    /// The thread's number, noted as it takes its first page or large
    /// object (its number's thread local may be gone as the thread ends).
    me: Cell<u64>,
    /// Pages the thread's large objects would fill, kept at its last
    /// collection or made or adopted since: counted toward the next.
    large_pages: Cell<usize>,
    /// The number of the collection running on this thread
    /// (`Epochs`).
    epoch: Cell<u64>,
    /// Pages adopted (an ended thread's) that no collection copies from
    /// until every collection running when they were adopted has ended:
    /// one of those may have seen them an ended thread's, to write.
    probation: RefCell<Vec<((usize, usize), u64)>>,
    /// The write barrier's store buffer (`remember`): the address of each
    /// slot outside the thread's current page a heap pointer was stored
    /// into since its last collection, perhaps an old object's that now
    /// points to a young one. Kept by the thread alone, so no lock.
    remembered: RefCell<Vec<usize>>,
    /// The thread's large objects made since its last collection, young
    /// (their first words): what a store as one is made puts in them
    /// passes no barrier.
    young_large: RefCell<Vec<usize>>,
    /// Pages and large objects adopted (a `par` branch's at its join, an
    /// ended thread's) since the last collection: old from then, as what
    /// they hold may point to this thread's young objects, which no
    /// barrier saw (the branch read its waiting maker's heap). A minor
    /// collection, to come, takes their fields as noted slots; the
    /// verifier leaves them (`received`).
    received: RefCell<Vec<(&'static Chunk, usize)>>,
    received_large: RefCell<Vec<usize>>,
    /// Whether an incremental major cycle marks (C581,
    /// docs/research/incremental-gc.md): the barrier's snapshot then logs
    /// each heap pointer a store overwrites (`overwritten`), which the
    /// cycle's next slice shades.
    marking: Cell<bool>,
    /// `marking` as a word (1 or 0), which kc's code reads inline (C590:
    /// its barrier's test, by the address `marking_word` gives).
    marking_word: Cell<u64>,
    overwritten: RefCell<Vec<u64>>,
    /// Pages the thread has taken, ever (large objects' too): what paces a
    /// cycle's marking (C582).
    taken: Cell<u64>,
    /// The worker's buffer (K8 step 1d1): each slot of a shared object
    /// that pointed into the worker's heap at its last collection's end,
    /// its value not yet moved into the shared space (a store since is in
    /// `remembered`, as any). Kept by the thread alone.
    shared_buffer: RefCell<Vec<usize>>,
    /// The last collection (`epoch`) to end with the buffer empty: each
    /// write made before it began is in the shared space (its claim may be
    /// made full).
    moved_through: Cell<u64>,
    /// The region constant's space being allocated into (`placing`), 0 for
    /// none; and each space's bump, by its number less one (C765).
    placing: Cell<u32>,
    spaces: RefCell<Vec<SpaceBump>>,
    /// Each placed page made into since the last collection, and its mark:
    /// where its objects then ended (C767, as Fixpt's 0c3d8bb3 scans a
    /// region's chunk only past how far the last minor collection did). A
    /// minor collection takes the fields of the objects past it as roots.
    placed_new: RefCell<Vec<(&'static Chunk, usize, usize)>>,
    /// The thread's void pages (C778), and those a collection found a
    /// field pointing to since the last major one began.
    void_pages: RefCell<Vec<(&'static Chunk, usize)>>,
    void_hit: RefCell<Vec<(usize, usize)>>,
    /// Which spaces are places this thread made (C778), by number.
    dynamic: RefCell<Vec<bool>>,
}

/// A region constant's space's bump (C765): its page's next word and end,
/// and its chunk, null till its first object and after a major collection;
/// whether its page is among those `placed_new` since the last collection,
/// past whose mark a minor one takes each object's fields as roots (what
/// is placed may point to young objects, made before it, that no barrier
/// saw).
#[derive(Clone, Copy)]
struct SpaceBump {
    at: *mut u64,
    limit: *mut u64,
    chunk: Option<&'static Chunk>,
    noted: bool,
}

impl SpaceBump {
    const NONE: SpaceBump = SpaceBump {
        at: std::ptr::null_mut(),
        limit: std::ptr::null_mut(),
        chunk: None,
        noted: false,
    };
}

thread_local! {
    static BUMP: Bump = const {
        Bump {
            at: Cell::new(std::ptr::null_mut()),
            end: Cell::new(std::ptr::null_mut()),
            limit: Cell::new(std::ptr::null_mut()),
            chunk: Cell::new(None),
            shared_at: Cell::new(std::ptr::null_mut()),
            shared_limit: Cell::new(std::ptr::null_mut()),
            shared_chunk: Cell::new(None),
            pages: RefCell::new(Vec::new()),
            since: Cell::new(0),
            due: Cell::new(0),
            held: Cell::new(0),
            ticks_since: Cell::new(0),
            words_since: Cell::new(0),
            stressed: Cell::new(0),
            me: Cell::new(0),
            large_pages: Cell::new(0),
            epoch: Cell::new(0),
            probation: RefCell::new(Vec::new()),
            remembered: RefCell::new(Vec::new()),
            young_large: RefCell::new(Vec::new()),
            received: RefCell::new(Vec::new()),
            received_large: RefCell::new(Vec::new()),
            marking: Cell::new(false),
            marking_word: Cell::new(0),
            overwritten: RefCell::new(Vec::new()),
            taken: Cell::new(0),
            shared_buffer: RefCell::new(Vec::new()),
            moved_through: Cell::new(0),
            placing: Cell::new(0),
            spaces: RefCell::new(Vec::new()),
            placed_new: RefCell::new(Vec::new()),
            void_pages: RefCell::new(Vec::new()),
            void_hit: RefCell::new(Vec::new()),
            dynamic: RefCell::new(Vec::new()),
        }
    };
    /// Touched as the thread takes its first page or large object, so that
    /// as it ends what it has is given to whichever thread collects next.
    static ENDER: Ender = const { Ender };
}

/// As its thread ends: its pages and large objects orphans (`ORPHANS`).
struct Ender;

impl Drop for Ender {
    fn drop(&mut self) {
        // A cycle under way given up first (C581), its marks cleared before
        // its pages are anyone else's: else the next collecting thread's
        // marking would race with their clearing.
        crate::collect::abandon_cycle();
        let p = hand_over();
        if !p.pages.is_empty() || p.large > 0 {
            ORPHANS.lock().unwrap_or_else(|e| e.into_inner()).push(p);
        }
    }
}

/// The pages and large objects of threads ended with no heir (a
/// process's), until a collection adopts them (`adopt_orphans`).
static ORPHANS: Mutex<Vec<Parcel>> = Mutex::new(Vec::new());

/// The thread's number, noted in its `Bump`, and its end awaited.
fn note_me(b: &Bump) {
    if b.me.get() == 0 {
        b.me.set(thread_number());
        let _ = ENDER.try_with(|_| ());
    }
}

/// The words of a new object of `w` words, zeroed, its first noted an
/// object's start. A safepoint: the thread's pages may be collected first.
#[inline]
pub fn words(w: usize) -> *mut u64 {
    debug_assert!(w > 0, "an object of no words");
    BUMP.with(|b| {
        let at = b.at.get();
        // `at` and `end` of one page (or both null), `at` not past `end`.
        let room = (b.end.get().addr() - at.addr()) / 8;
        if room >= w && w * 8 <= LARGE_BYTES {
            // SAFETY: `w` words fit before the page's end.
            b.at.set(unsafe { at.add(w) });
            if let Some(c) = b.chunk.get() {
                c.note_start(at);
            }
            at
        } else {
            refill(b, w)
        }
    })
}

/// Room lent native code that bumps a pointer of its own through it (C538:
/// kc's code, kcrt's `heap`, C541): the thread's current page from
/// its next word to its end, if `w` words fit there; else room as
/// `words(w)` makes it (a safepoint: a collection may run), the object's
/// start noted, the pointer left at it, so that the native code makes its
/// `w` words there. Its first word and end, and whether it is a large
/// object's (its own, `w` words, not a page's).
#[inline]
pub fn lend(w: usize) -> (usize, usize, bool) {
    BUMP.with(|b| {
        let at = b.at.get();
        let room = (b.limit.get().addr().saturating_sub(at.addr())) / 8;
        if !at.is_null() && room >= w && w * 8 <= LARGE_BYTES {
            return (at.addr(), b.limit.get().addr(), false);
        }
        let at = refill(b, w);
        if w * 8 > LARGE_BYTES {
            return (at.addr(), at.addr() + 8 * w, true);
        }
        b.at.set(at);
        (at.addr(), b.limit.get().addr(), false)
    })
}

/// Lent room's objects, from `from` to `next`, given back (`lend`'s, not
/// a large object's): each one's start noted as `words` notes one, read by
/// its header (`crate::object_at`), and the page's next word `next`.
#[inline]
pub fn lent_back(from: usize, next: usize) {
    BUMP.with(|b| {
        // Its words said (C616, TODO.md §64: seen three times, under a full
        // check's load alone): whether the page's next word moved since it
        // was lent, or its limit fell below what native code reached.
        assert!(
            b.at.get().addr() == from && next <= b.limit.get().addr(),
            "kayak: native code's room given back is not the room lent: lent from {:#x}, the page's next word {:#x}, given back to {:#x}, its limit {:#x}, its end {:#x}",
            from,
            b.at.get().addr(),
            next,
            b.limit.get().addr(),
            b.end.get().addr()
        );
        let c = b.chunk.get().expect("lent a page");
        let base = b.at.get();
        let mut at = from;
        while at < next {
            // SAFETY: the words native code made from `from`, each object
            // whole, within the page lent.
            let o = crate::object_at(at, |a| unsafe { *base.byte_add(a - from) });
            c.note_start(base.wrapping_byte_add(at - from));
            at = o.end;
        }
        b.at.set(base.wrapping_byte_add(next - from));
        if b.end.get().addr() < next {
            b.end.set(b.at.get());
        }
    })
}

/// A slot's address native code is about to store `new` into (C538;
/// before the store since C579), through the write barrier (`before_store`).
#[inline]
pub fn before_store_slot(slot: usize, new: u64) {
    // SAFETY: a slot of a heap object native code is storing a word into, a
    // word, alive.
    let cell = unsafe { &*std::ptr::with_exposed_provenance::<Cell<u64>>(slot) };
    before_store(cell, &new);
}

/// `words(w)`, as a slice.
#[inline]
pub fn words_slice(w: usize) -> &'static mut [u64] {
    // SAFETY: `w` zeroed words of the space, new, given to the caller
    // alone, kept while reached (a collection moves them only where no
    // ambiguous root holds them, as this slice is held).
    unsafe { std::slice::from_raw_parts_mut(words(w), w) }
}

/// `v` in the space: an object of Fixpt's layout or a pair, of whole
/// words.
#[inline]
pub fn put<'a, T: 'a>(v: T) -> &'a T {
    const {
        assert!(
            std::mem::size_of::<T>() >= 8,
            "an object of less than a word"
        );
        assert!(
            std::mem::size_of::<T>().is_multiple_of(8),
            "an object not whole words"
        );
        assert!(
            std::mem::align_of::<T>() <= 8,
            "an object aligned past a word"
        );
    };
    let p = words(std::mem::size_of::<T>() / 8).cast::<T>();
    // SAFETY: new words of the space, enough for a `T` and aligned for
    // one, written once here.
    unsafe {
        p.write(v);
        &*p
    }
}

/// `w` words in space `space` (C778: a place's, `letrena`'s), by its bump:
/// room on its page, noted since the last collection, taken at once (as the
/// nursery's `words`); else `space_words`'s page (a large object, if past a
/// page's quarter). Not zeroed: a place's page given again is not (C778).
/// Not a safepoint, as placing is not.
#[inline]
pub fn space_words_in(space: u32, w: usize) -> *mut u64 {
    BUMP.with(|b| {
        {
            let mut spaces = b.spaces.borrow_mut();
            if let Some(s) = spaces.get_mut(space as usize - 1)
                && s.noted
                && !s.at.is_null()
                && (s.limit.addr() - s.at.addr()) / 8 >= w
                && let Some(c) = s.chunk
            {
                let at = s.at;
                // SAFETY: `w` words fit before the page's end.
                s.at = unsafe { at.add(w) };
                c.note_start(at);
                return at;
            }
        }
        space_words(b, space, w)
    })
}

/// `v` in space `space` (C778), by its bump (`space_words_in`).
#[inline]
pub fn space_put<'a, T: 'a>(space: u32, v: T) -> &'a T {
    const {
        assert!(
            std::mem::size_of::<T>() >= 8 && std::mem::size_of::<T>().is_multiple_of(8),
            "an object not whole words"
        );
        assert!(
            std::mem::align_of::<T>() <= 8,
            "an object aligned past a word"
        );
    };
    let p = space_words_in(space, std::mem::size_of::<T>() / 8).cast::<T>();
    // SAFETY: new words of the space, enough for a `T` and aligned for
    // one, written once here.
    unsafe {
        p.write(v);
        &*p
    }
}

impl Chunk {
    #[inline(always)]
    fn note_start(&self, p: *mut u64) {
        // SAFETY: `p` is a word of this chunk.
        let i = unsafe { p.offset_from(self.base) } as usize;
        let s = &self.starts[i / 64];
        s.store(s.load(Ordering::Relaxed) | 1 << (i % 64), Ordering::Relaxed);
    }

    /// Whether `addr` is a word of this chunk.
    fn holds(&self, addr: usize) -> bool {
        let b = self.base.addr();
        b <= addr && addr < b + CHUNK_BYTES
    }

    /// The first word of the object `addr` is inside, if it is in a page
    /// given to a thread: the nearest start at or before it.
    #[inline]
    pub fn start_of(&self, addr: usize) -> Option<usize> {
        let i = (addr - self.base.addr()) / 8;
        let page = i * 8 / PAGE_BYTES;
        if self.owners[page].load(Ordering::Relaxed) == 0 {
            return None;
        }
        let first = page * PAGE_WORDS;
        let mut k = i;
        loop {
            let bits = self.starts[k / 64].load(Ordering::Relaxed) & (u64::MAX >> (63 - k % 64));
            if bits != 0 {
                let j = k / 64 * 64 + 63 - bits.leading_zeros() as usize;
                return (j >= first).then(|| self.base.addr() + 8 * j);
            }
            if k / 64 * 64 <= first {
                return None;
            }
            k = k / 64 * 64 - 1;
        }
    }

    /// The first word of the next object after the one at `addr`, if one
    /// is in its page.
    fn next_start(&self, addr: usize) -> Option<usize> {
        let i = (addr - self.base.addr()) / 8 + 1;
        let end = ((i - 1) / PAGE_WORDS + 1) * PAGE_WORDS;
        let mut k = i;
        while k < end {
            let bits = self.starts[k / 64].load(Ordering::Relaxed) & (u64::MAX << (k % 64));
            if bits != 0 {
                let j = k / 64 * 64 + bits.trailing_zeros() as usize;
                return Some(self.base.addr() + 8 * j);
            }
            k = k / 64 * 64 + 64;
        }
        None
    }

    /// Page `page` given back: its words poisoned under stress (else left,
    /// zeroed as it is taken again: `pool_page`), its starts cleared, no
    /// thread's.
    fn clear_page(&self, page: usize, poison: bool) {
        let first = page * PAGE_WORDS;
        if poison {
            // SAFETY: the page's words, of this chunk, given to no one
            // else while it is cleared.
            unsafe {
                let p = self.base.add(first);
                // A header of kind 0x7f and absurd counts: what reads it
                // is wrong at once.
                for k in 0..PAGE_WORDS {
                    p.add(k).write(0xdead_dead_dead_3ff6);
                }
            }
        }
        for s in &self.starts[first / 64..(first + PAGE_WORDS) / 64] {
            s.store(0, Ordering::Relaxed);
        }
        self.owners[page].store(0, Ordering::Relaxed);
        self.set_young(page, false);
        self.shared.fetch_and(!(1u64 << page), Ordering::Relaxed);
        self.placed.fetch_and(!(1u64 << page), Ordering::Relaxed);
        self.transient.fetch_and(!(1u64 << page), Ordering::Relaxed);
        self.spaces[page].store(0, Ordering::Relaxed);
    }

    /// Whether an object starts at `addr`, a word of this chunk.
    #[inline]
    pub fn is_start(&self, addr: usize) -> bool {
        let i = (addr - self.base.addr()) / 8;
        self.starts[i / 64].load(Ordering::Relaxed) & 1 << (i % 64) != 0
    }

    /// The object at `addr` marked; whether it was not before.
    #[inline]
    pub fn mark(&self, addr: usize) -> bool {
        let i = (addr - self.base.addr()) / 8;
        let m = &self.marks[i / 64];
        let was = m.load(Ordering::Relaxed);
        m.store(was | 1 << (i % 64), Ordering::Relaxed);
        was & 1 << (i % 64) == 0
    }

    /// Each allocation's first word on page `page`, in order.
    #[inline]
    pub fn each_start(&self, page: usize, mut f: impl FnMut(usize)) {
        let first = page * PAGE_WORDS;
        for k in first / 64..(first + PAGE_WORDS) / 64 {
            let mut bits = self.starts[k].load(Ordering::Relaxed);
            while bits != 0 {
                let j = k * 64 + bits.trailing_zeros() as usize;
                f(self.base.addr() + 8 * j);
                bits &= bits - 1;
            }
        }
    }

    /// Whether the allocation at `addr` (its first word) is marked.
    #[inline]
    pub fn is_marked(&self, addr: usize) -> bool {
        let i = (addr - self.base.addr()) / 8;
        self.marks[i / 64].load(Ordering::Relaxed) & 1 << (i % 64) != 0
    }

    /// The object at `addr` (its first word) no more marked (K8 step 1d2:
    /// moved into the shared space, its original dead).
    #[inline]
    pub fn unmark(&self, addr: usize) {
        let i = (addr - self.base.addr()) / 8;
        self.marks[i / 64].fetch_and(!(1 << (i % 64)), Ordering::Relaxed);
    }

    /// Page `page`'s marks cleared.
    #[inline]
    pub fn clear_marks(&self, page: usize) {
        let first = page * PAGE_WORDS / 64;
        for m in &self.marks[first..first + PAGE_WORDS / 64] {
            m.store(0, Ordering::Relaxed);
        }
    }

    /// Page `page` one a collection copies from, or no more.
    #[inline]
    pub fn set_from(&self, page: usize, from: bool) {
        let bit = 1u64 << page;
        if from {
            self.from.fetch_or(bit, Ordering::Relaxed);
        } else {
            self.from.fetch_and(!bit, Ordering::Relaxed);
        }
    }

    /// Page `page` young (taken since its thread's last collection), or
    /// old.
    fn set_young(&self, page: usize, young: bool) {
        let bit = 1u64 << page;
        if young {
            self.young.fetch_or(bit, Ordering::Relaxed);
        } else {
            self.young.fetch_and(!bit, Ordering::Relaxed);
        }
    }

    /// Whether page `page` is young.
    #[inline]
    pub fn is_young(&self, page: usize) -> bool {
        self.young.load(Ordering::Relaxed) & 1 << page != 0
    }

    /// Whether page `page` is of the shared space (K8).
    #[inline]
    pub fn is_shared(&self, page: usize) -> bool {
        self.shared.load(Ordering::Relaxed) & 1 << page != 0
    }

    /// Whether page `page` is a place's a program made (C778).
    #[inline]
    pub fn is_transient(&self, page: usize) -> bool {
        self.transient.load(Ordering::Relaxed) & 1 << page != 0
    }

    /// Whether page `page` is a closed place's, not yet given again (C778).
    #[inline]
    pub fn is_void(&self, page: usize) -> bool {
        self.void.load(Ordering::Relaxed) & 1 << page != 0
    }

    /// Whether page `page` is of a region constant's space (C765).
    #[inline]
    pub fn is_placed(&self, page: usize) -> bool {
        self.placed.load(Ordering::Relaxed) & 1 << page != 0
    }

    /// Whether `addr` is on a page a collection copies from.
    #[inline]
    pub fn is_from(&self, addr: usize) -> bool {
        self.from.load(Ordering::Relaxed) & 1 << ((addr - self.base.addr()) / PAGE_BYTES) != 0
    }

    /// Page `page`'s first word.
    fn page_start(&self, page: usize) -> *mut u64 {
        // SAFETY: a page of this chunk.
        unsafe { self.base.add(page * PAGE_WORDS) }
    }
}

/// The thread's page full, or none yet, or under stress: perhaps a
/// collection first; then an object of its own if large, else room in
/// the page, else a new page.
#[cold]
fn refill(b: &Bump, w: usize) -> *mut u64 {
    // In a region constant's space (C765): not a safepoint, as the shared
    // space's is not, so that what `placing` builds is made whole there.
    if b.placing.get() != 0 {
        return placed_words(b, w);
    }
    let stress = stress();
    if b.held.get() == 0 && enabled() {
        // A collection due: under stress, at every `stress`th allocation,
        // three in four minor (Fixpt's); else a minor one once the pages
        // taken since the last fill the nursery, whatever the heap's size
        // (C578: below its least it waited, the young pages growing to the
        // least's 2048, and the first minors copied them all, kfx's longest
        // 43 ms); a major one once the old pages are three times what the
        // last major one kept, the heap past its least.
        let nursery = nursery();
        let (due, major) = if stress > 0 {
            // Every `stress`th; or, with `KAYAK_GC_STRESS_GROWTH=k` (C749),
            // no sooner than `stress` allocations and the heap grown by a
            // kth since the last (an inverse load of 1 + 1/k): a
            // collection's cost, the heap's, then paid for by the k-th of
            // it allocated, linear in what a program allocates, where a
            // fixed interval's grows with the heap too.
            b.ticks_since.set(b.ticks_since.get() + 1);
            b.words_since.set(b.words_since.get() + w);
            let growth = stress_growth();
            let due = b.ticks_since.get() >= stress
                && (growth == 0
                    || b.words_since.get() * growth
                        >= (b.pages.borrow().len() + b.large_pages.get()) * PAGE_WORDS);
            if due {
                b.ticks_since.set(0);
                b.words_since.set(0);
                b.stressed.set(b.stressed.get() + 1);
            }
            (due, nursery == 0 || b.stressed.get().is_multiple_of(4))
        } else {
            let total = b.pages.borrow().len() + b.large_pages.get();
            let old = if nursery > 0 {
                total.saturating_sub(b.since.get())
            } else {
                total
            };
            let major = old >= b.due.get().max(min_due());
            let minor = nursery > 0 && b.since.get() >= nursery;
            (major || minor, major)
        };
        // The collector's, once a runtime gave it its roots (C540). While
        // an incremental major cycle marks (C581), each refill a slice of
        // it, and a major due none more; minors as ever.
        if concurrent() == 0 && crate::collect::hosted() {
            if b.marking.get() {
                if due && !major {
                    crate::collect::collect_minor()
                }
                crate::collect::cycle_slice()
            } else if due {
                if major && crate::collect::incremental() {
                    crate::collect::cycle_begin()
                } else if major {
                    crate::collect::collect()
                } else {
                    crate::collect::collect_minor()
                }
            }
        }
    }
    if w * 8 > LARGE_BYTES {
        return large(b, w);
    }
    let at = b.at.get();
    let room = (b.limit.get().addr() - at.addr()) / 8;
    if room < w {
        take_page(b);
    }
    let at = b.at.get();
    // SAFETY: `w` words fit before the page's end.
    b.at.set(unsafe { at.add(w) });
    b.end.set(if stress > 0 {
        b.at.get()
    } else {
        b.limit.get()
    });
    b.chunk.get().expect("a page").note_start(at);
    at
}

/// A page from the pool, freed by a collection or new, zeroed, given to
/// `owner`.
fn pool_page(owner: u64) -> (&'static Chunk, usize) {
    let (chunk, page, fresh) = {
        let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((c, p)) = pool.free.pop() {
            (c, p, false)
        } else {
            if pool.next_page == CHUNK_PAGES {
                let c = new_chunk();
                let i = pool
                    .chunks
                    .partition_point(|k| k.base.addr() < c.base.addr());
                pool.chunks.insert(i, c);
                pool.last = Some(c);
                pool.next_page = 0;
            }
            let page = pool.next_page;
            pool.next_page += 1;
            (pool.last.expect("a chunk"), page, true)
        }
    };
    let start = chunk.page_start(page);
    if !fresh {
        // SAFETY: the page's words, now its taker's alone.
        unsafe { start.write_bytes(0, PAGE_WORDS) };
    }
    chunk.owners[page].store(owner, Ordering::Relaxed);
    (chunk, page)
}

/// A page for the thread, freed by a collection or new, now its page.
fn take_page(b: &Bump) {
    note_me(b);
    TAKEN_WORDS.fetch_add(PAGE_WORDS as u64, Ordering::Relaxed);
    let (chunk, page) = pool_page(b.me.get());
    let start = chunk.page_start(page);
    if crate::origins::on() {
        crate::origins::page_taken(start.addr(), b.held.get() > 0);
    }
    chunk.set_young(page, true);
    b.pages.borrow_mut().push((chunk, page));
    b.since.set(b.since.get() + 1);
    b.taken.set(b.taken.get() + 1);
    b.chunk.set(Some(chunk));
    b.at.set(start);
    // SAFETY: as above; its end, one past its last word.
    b.limit.set(unsafe { start.add(PAGE_WORDS) });
    b.end.set(b.limit.get());
}

/// The words of a new object of `w` words in the shared space (K8,
/// docs/research/k8-threads.md: an I-cell, a mailbox), zeroed, its first
/// noted an object's start. Not a safepoint: no collection runs. At one
/// worker the shared space's pages are the thread's own, marked shared:
/// what reaches them is the thread's alone. One past a page's quarter (a
/// copy of one native code made in a page) a large object of the shared
/// space's.
pub fn shared_words(w: usize) -> *mut u64 {
    assert!(w > 0, "kayak: an object of the shared space of no words");
    if w * 8 > LARGE_BYTES {
        let p = BUMP.with(|b| large(b, w));
        SHARED_LARGE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(p.addr());
        return p;
    }
    BUMP.with(|b| {
        let at = b.shared_at.get();
        if at.is_null() || (b.shared_limit.get().addr() - at.addr()) / 8 < w {
            note_me(b);
            let (chunk, page) = pool_page(b.me.get());
            chunk.set_young(page, false);
            chunk.shared.fetch_or(1u64 << page, Ordering::Relaxed);
            b.pages.borrow_mut().push((chunk, page));
            b.taken.set(b.taken.get() + 1);
            let start = chunk.page_start(page);
            b.shared_chunk.set(Some(chunk));
            b.shared_at.set(start);
            // SAFETY: the page's end, one past its last word.
            b.shared_limit.set(unsafe { start.add(PAGE_WORDS) });
        }
        let at = b.shared_at.get();
        // SAFETY: `w` words fit before the page's end.
        b.shared_at.set(unsafe { at.add(w) });
        b.shared_chunk.get().expect("a page").note_start(at);
        at
    })
}

/// Whether the allocation at `a` (its first word) is in the shared space.
#[inline]
pub fn in_shared(view: &View, a: usize) -> bool {
    match view.page_of(a) {
        Some((c, p)) => c.is_shared(p),
        None => large_of(&view.large, a).is_some_and(|(p, _, _)| view.is_shared_large(p)),
    }
}

/// The worker's large object at `a` (its first word) moved into the
/// shared space (K8): noted, in place, here and in `view`.
pub fn share_large(view: &mut View, a: usize) {
    if view.shared_large.insert(a) {
        SHARED_LARGE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(a);
    }
}

/// Large objects freed, no longer of the shared space.
fn unshare_large(gone: &std::collections::HashSet<usize>) {
    if gone.is_empty() {
        return;
    }
    SHARED_LARGE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|p| !gone.contains(p));
}

/// The worker's buffer (K8 step 1d1), taken, with each slot of a shared
/// object a store wrote since the last collection (the remembered set's,
/// which stays as it is): each slot once.
pub fn shared_buffer_take(view: &View) -> Vec<usize> {
    BUMP.with(|b| {
        let mut v = std::mem::take(&mut *b.shared_buffer.borrow_mut());
        v.extend(
            b.remembered
                .borrow()
                .iter()
                .copied()
                .filter(|&slot| in_shared(view, slot)),
        );
        v.sort_unstable();
        v.dedup();
        v
    })
}

/// The worker's buffer as `shared_buffer_take` gives it, left as it is (a
/// cycle's start, K8 step 1d2).
pub fn shared_buffer_peek(view: &View) -> Vec<usize> {
    let v = shared_buffer_take(view);
    BUMP.with(|b| *b.shared_buffer.borrow_mut() = v.clone());
    v
}

/// The worker's buffer as a collection leaves it; empty, each write made
/// before the collection began moved (`moved_through`).
pub fn shared_buffer_set(v: Vec<usize>) {
    BUMP.with(|b| {
        if v.is_empty() {
            b.moved_through.set(b.epoch.get());
        }
        *b.shared_buffer.borrow_mut() = v;
    });
}

/// The last collection to end with the buffer empty (`epoch`'s count): a
/// write made at an epoch before it has moved into the shared space.
pub fn moved_through() -> u64 {
    BUMP.with(|b| b.moved_through.get())
}

/// The shared space's bump left (a major collection's start, a cycle's):
/// what is made next goes to a page of its own.
pub fn shared_bump_reset() {
    BUMP.with(|b| {
        b.shared_at.set(std::ptr::null_mut());
        b.shared_limit.set(std::ptr::null_mut());
        b.shared_chunk.set(None);
    });
}

/// The region constants' spaces' names, the first numbered 1 (C765).
static SPACE_NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The number of region constant `name`'s space (C765; `@db`'s, `"db"`),
/// the same for the run: 1 for the first named, and so on.
pub fn space_named(name: &str) -> u32 {
    let mut names = SPACE_NAMES.lock().unwrap_or_else(|e| e.into_inner());
    match names.iter().position(|n| n == name) {
        Some(i) => i as u32 + 1,
        None => {
            names.push(name.to_string());
            names.len() as u32
        }
    }
}

/// Spaces opened as a program runs (C778, step 3: a `letrena`'s place),
/// numbered as constants' are, each number given again once its space is
/// gone: retired as it is closed, free once a major collection leaves
/// none of its pages.
static SPACES_FREE: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static SPACES_RETIRED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// A space of its own for a place a program makes (C778): a `letrena`'s,
/// closed (`space_close`) as it ends.
pub fn space_open() -> u32 {
    let n = match SPACES_FREE.lock().unwrap_or_else(|e| e.into_inner()).pop() {
        Some(n) => n,
        None => {
            let mut names = SPACE_NAMES.lock().unwrap_or_else(|e| e.into_inner());
            names.push("%place".to_string());
            names.len() as u32
        }
    };
    BUMP.with(|b| {
        let mut d = b.dynamic.borrow_mut();
        if d.len() < n as usize {
            d.resize(n as usize, false);
        }
        d[n as usize - 1] = true;
    });
    n
}

/// Space `n`, opened by `space_open`, closed (C778): nothing placed there
/// after. No program reaches what it holds (FX-26's escape check on
/// `letrena`), so its pages are taken from the thread now and made void:
/// no thread's, no object on them, what the barrier noted there and what
/// was placed there since the last collection forgotten; but not given
/// again till a major collection finds no field pointing there (a stale
/// stack word may keep a dead object holding one: found under
/// `KAYAK_GC_STRESS=97` with the verifier, a field into a page freed,
/// poisoned and given again). As a cycle marks (its snapshot may hold
/// them), or as a collection runs, the space is retired instead, its pages
/// the collector's, freed as it finds nothing on them. Its large objects,
/// ordinary ones (C771), a collection's to free as any.
pub fn space_close(n: u32) {
    PLACED_LARGE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|_, s| *s != n);
    let voided = BUMP.with(|b| {
        if let Some(sp) = b.spaces.borrow_mut().get_mut(n as usize - 1) {
            *sp = SpaceBump::NONE;
        }
        if b.marking.get() || b.held.get() != 0 {
            return false;
        }
        let mut gone: Vec<(&'static Chunk, usize)> = Vec::new();
        b.pages.borrow_mut().retain(|&(c, p)| {
            let it = c.is_placed(p) && c.spaces[p].load(Ordering::Relaxed) == n;
            if it {
                gone.push((c, p));
            }
            !it
        });
        if gone.is_empty() {
            return true;
        }
        let ranges: Vec<(usize, usize)> = gone
            .iter()
            .map(|&(c, p)| {
                let a = c.page_start(p).addr();
                (a, a + PAGE_BYTES)
            })
            .collect();
        let inside = |a: usize| ranges.iter().any(|&(lo, hi)| a >= lo && a < hi);
        b.remembered.borrow_mut().retain(|&slot| !inside(slot));
        b.placed_new
            .borrow_mut()
            .retain(|&(c, p, _)| !gone.iter().any(|&(d, q)| std::ptr::eq(c, d) && p == q));
        let poison = stress() > 0 || poison();
        for &(c, p) in &gone {
            c.clear_page(p, poison);
            c.void.fetch_or(1u64 << p, Ordering::Relaxed);
        }
        b.void_pages.borrow_mut().extend_from_slice(&gone);
        true
    });
    let list = if voided {
        &SPACES_FREE
    } else {
        &SPACES_RETIRED
    };
    list.lock().unwrap_or_else(|e| e.into_inner()).push(n);
}

/// A field a collection traced pointing to void page `page` (C778): kept
/// void past this major one.
pub fn void_hit(c: &'static Chunk, page: usize) {
    BUMP.with(|b| b.void_hit.borrow_mut().push(page_key(c, page)));
}

/// A major collection begins (C778): the void pages' hits forgotten, to be
/// found again as it traces.
pub fn void_major_begin() {
    BUMP.with(|b| b.void_hit.borrow_mut().clear());
}

/// A major collection ends (C778): each void page no field pointed to
/// since it began given to the pool again.
fn void_release(b: &Bump) {
    let hit: std::collections::HashSet<(usize, usize)> =
        b.void_hit.borrow().iter().copied().collect();
    let mut released = Vec::new();
    b.void_pages.borrow_mut().retain(|&(c, p)| {
        if hit.contains(&page_key(c, p)) {
            true
        } else {
            c.void.fetch_and(!(1u64 << p), Ordering::Relaxed);
            released.push((c, p));
            false
        }
    });
    if !released.is_empty() {
        POOL.lock()
            .unwrap_or_else(|e| e.into_inner())
            .free
            .extend_from_slice(&released);
    }
}

/// The retired spaces (`space_close`) none of whose pages is left, after a
/// major collection or a cycle's end: their numbers free.
pub fn spaces_retired_release() {
    let mut retired = SPACES_RETIRED.lock().unwrap_or_else(|e| e.into_inner());
    if retired.is_empty() {
        return;
    }
    let left: Vec<u32> = BUMP.with(|b| {
        b.pages
            .borrow()
            .iter()
            .filter(|&&(c, p)| c.is_placed(p))
            .map(|&(c, p)| c.spaces[p].load(Ordering::Relaxed))
            .collect()
    });
    let mut free = SPACES_FREE.lock().unwrap_or_else(|e| e.into_inner());
    retired.retain(|n| {
        if left.contains(n) {
            true
        } else {
            free.push(*n);
            false
        }
    });
}

/// Whether the allocation at `a` is on a page of a region constant's
/// space (C765; its tests').
pub fn placed_at(a: usize) -> bool {
    View::new().page_of(a).is_some_and(|(c, p)| c.is_placed(p))
}

/// The space the word at `a` is in (C773): its placed page's, 0 if none.
pub fn space_at(a: usize) -> u32 {
    View::new()
        .page_of(a)
        .filter(|&(c, p)| c.is_placed(p))
        .map_or(0, |(c, p)| space_of_page(c, p))
}

/// The space a placed page is of (C768), 0 if none.
#[inline]
pub fn space_of_page(c: &Chunk, page: usize) -> u32 {
    c.spaces[page].load(Ordering::Relaxed)
}

/// Space `n`'s name (`space_named`'s), or `?`.
pub fn space_name(n: u32) -> String {
    let names = SPACE_NAMES.lock().unwrap_or_else(|e| e.into_inner());
    names
        .get(n as usize - 1)
        .cloned()
        .unwrap_or_else(|| "?".to_string())
}

/// Words placed in region constants' spaces, the run's (C765).
static PLACED_WORDS: AtomicU64 = AtomicU64::new(0);

/// The space each large object made as one was placed (C773): none of its
/// own, a large object being a block apart, but its space's for what a
/// minor collection evacuates of what it holds.
static PLACED_LARGE: std::sync::Mutex<std::collections::BTreeMap<usize, u32>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The space the large object at `start` was placed in, 0 if none.
pub fn space_of_large(start: usize) -> u32 {
    PLACED_LARGE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&start)
        .copied()
        .unwrap_or(0)
}

/// Each large object placed (its first word) and its space.
pub fn placed_large_all() -> Vec<(usize, u32)> {
    PLACED_LARGE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(&a, &s)| (a, s))
        .collect()
}

/// Words a minor collection evacuated into region constants' spaces
/// (C773), each by what held it.
static EVACUATED_WORDS: AtomicU64 = AtomicU64::new(0);

/// Words evacuated into spaces so far.
pub fn evacuated_words_total() -> u64 {
    EVACUATED_WORDS.load(Ordering::Relaxed)
}

/// Whether a minor collection copies a young object a placed object holds
/// into that object's space (C773; `KAYAK_GC_EVACUATE_TO_HOLDER=0` not).
pub fn evacuate_to_holder() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| {
        env_number("KAYAK_GC_EVACUATE_TO_HOLDER") != Some(0)
            && env_number("KAYAK_GC_PLACING") != Some(0)
    })
}

/// `n` words for a collection's copy in space `space` (C773): as
/// `placing` would make them, the space's page noted (cleared as the
/// collection ends, its copies scanned by it). Counted by the collection
/// (`evacuated`).
#[inline]
pub fn evacuated_words(space: u32, n: usize) -> *mut u64 {
    BUMP.with(|b| space_words(b, space, n))
}

/// What a collection evacuated, counted once (`evacuated_words_total`).
pub fn evacuated(n: usize) {
    EVACUATED_WORDS.fetch_add(n as u64, Ordering::Relaxed);
}

/// Words placed in region constants' spaces so far (`KAYAK_GC_SUMMARY`).
pub fn placed_words_total() -> u64 {
    PLACED_WORDS.load(Ordering::Relaxed)
}

/// While a value is built in a region constant's space (C765; Fixpt's
/// `placing-in`): each object the thread makes goes there
/// (`placed_words`), its page's room hidden from `words`'s bump so that
/// each one is a refill; given back as it is dropped.
pub struct Placing {
    was: u32,
    end: *mut u64,
    off: bool,
}

/// Placing in space `space` (`space_named`) until what it gives is
/// dropped: what the thread allocates meanwhile is made in that space,
/// never young. Not a safepoint.
pub fn placing(space: u32) -> Placing {
    assert!(space > 0, "kayak: a space numbered 0");
    // `KAYAK_GC_PLACING=0`: nothing placed, each object made as any is (to
    // measure what placing gains).
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *OFF.get_or_init(|| env_number("KAYAK_GC_PLACING") == Some(0)) {
        return BUMP.with(|b| Placing {
            was: b.placing.get(),
            end: b.end.get(),
            off: true,
        });
    }
    BUMP.with(|b| {
        let p = Placing {
            was: b.placing.replace(space),
            end: b.end.get(),
            off: false,
        };
        b.end.set(b.at.get());
        p
    })
}

impl Drop for Placing {
    fn drop(&mut self) {
        if self.off {
            return;
        }
        let _ = BUMP.try_with(|b| {
            b.placing.set(self.was);
            if self.was == 0 {
                b.end.set(self.end);
            }
        });
    }
}

/// The words of a new object of `w` words in the space `b` places in, as
/// `shared_words` makes one in the shared space: its pages old, of the
/// thread's, each among those received since the last collection (a
/// minor one takes its fields as roots); one past a page's quarter, a
/// large object, as any: young till a minor collection reaches it, as no
/// collection moves one, so nothing is copied for its being placed (C771;
/// taken as received too, its fields were each a root to look up and skip,
/// it being young, 690,000 in a cold build of kc's).
fn placed_words(b: &Bump, w: usize) -> *mut u64 {
    PLACED_WORDS.fetch_add(w as u64, Ordering::Relaxed);
    space_words(b, b.placing.get(), w)
}

/// `w` words in space `space` (`placed_words`'s, uncounted).
#[inline]
fn space_words(b: &Bump, space: u32, w: usize) -> *mut u64 {
    if w * 8 > LARGE_BYTES {
        let p = large(b, w);
        PLACED_LARGE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(p.addr(), space);
        return p;
    }
    let i = space as usize - 1;
    let mut spaces = b.spaces.borrow_mut();
    if spaces.len() <= i {
        spaces.resize(i + 1, SpaceBump::NONE);
    }
    let mut s = spaces[i];
    if s.at.is_null() || (s.limit.addr() - s.at.addr()) / 8 < w {
        note_me(b);
        let dynamic = b.dynamic.borrow().get(i).copied().unwrap_or(false);
        // A place's (C778): a closed place's page first, given again; not
        // zeroed (its starts cleared as it closed, each object written
        // whole as it is made: what is between them no one reads; 2 ms of
        // `lists-region`'s 28).
        let reused = if dynamic {
            b.void_pages.borrow_mut().pop()
        } else {
            None
        };
        let (chunk, page) = match reused {
            Some((c, p)) => {
                c.void.fetch_and(!(1u64 << p), Ordering::Relaxed);
                c.owners[p].store(b.me.get(), Ordering::Relaxed);
                (c, p)
            }
            None => {
                TAKEN_WORDS.fetch_add(PAGE_WORDS as u64, Ordering::Relaxed);
                pool_page(b.me.get())
            }
        };
        chunk.set_young(page, false);
        chunk.placed.fetch_or(1u64 << page, Ordering::Relaxed);
        if dynamic {
            chunk.transient.fetch_or(1u64 << page, Ordering::Relaxed);
        }
        chunk.spaces[page].store(space, Ordering::Relaxed);
        b.pages.borrow_mut().push((chunk, page));
        b.taken.set(b.taken.get() + 1);
        let start = chunk.page_start(page);
        s.chunk = Some(chunk);
        s.at = start;
        // SAFETY: the page's end, one past its last word.
        s.limit = unsafe { start.add(PAGE_WORDS) };
        s.noted = false;
    }
    let chunk = s.chunk.expect("a page");
    if !s.noted {
        let page = (s.at.addr() - chunk.base.addr()) / PAGE_BYTES;
        b.placed_new.borrow_mut().push((chunk, page, s.at.addr()));
        s.noted = true;
    }
    let at = s.at;
    // SAFETY: `w` words fit before the page's end.
    s.at = unsafe { at.add(w) };
    chunk.note_start(at);
    spaces[i] = s;
    at
}

/// Each region constant's space's bump reset (C769), as the shared
/// space's is as a cycle begins: what is placed next goes to a new page.
pub fn placed_bumps_reset() {
    BUMP.with(|b| {
        for sp in b.spaces.borrow_mut().iter_mut() {
            *sp = SpaceBump::NONE;
        }
    });
}

/// A chunk, zeroed, kept for the run.
fn new_chunk() -> &'static Chunk {
    let base = chunk_memory();
    // A collection's copies written by their addresses (`word_mut`).
    let _ = base.expose_provenance();
    let starts: &'static [AtomicU64] =
        Box::leak((0..CHUNK_WORDS / 64).map(|_| AtomicU64::new(0)).collect());
    let marks: &'static [AtomicU64] =
        Box::leak((0..CHUNK_WORDS / 64).map(|_| AtomicU64::new(0)).collect());
    Box::leak(Box::new(Chunk {
        base,
        starts,
        marks,
        from: AtomicU64::new(0),
        young: AtomicU64::new(0),
        shared: AtomicU64::new(0),
        placed: AtomicU64::new(0),
        void: AtomicU64::new(0),
        transient: AtomicU64::new(0),
        owners: std::array::from_fn(|_| AtomicU64::new(0)),
        spaces: std::array::from_fn(|_| std::sync::atomic::AtomicU32::new(0)),
    }))
}

/// A chunk's memory, zeroed, aligned to its size, never given back. On
/// Linux (C568) mapped, the kernel's zeroed pages, and advised as huge
/// pages: one fault for the chunk, where `alloc_zeroed`'s `memset` of it
/// faulted each of its 512 small pages (most of a short `kc run`'s
/// faults); without transparent huge pages, small pages as they are
/// touched. Elsewhere `alloc_zeroed`.
#[cfg(target_os = "linux")]
fn chunk_memory() -> *mut u64 {
    // From the heap's one range (C747), aligned to its size; advised as
    // huge pages, one fault for the chunk (C568).
    let p = crate::range::take(CHUNK_BYTES, CHUNK_BYTES);
    // SAFETY: the chunk just taken, ours; the advice only a hint.
    unsafe { libc::madvise(p.cast(), CHUNK_BYTES, libc::MADV_HUGEPAGE) };
    p.cast::<u64>()
}

#[cfg(not(target_os = "linux"))]
fn chunk_memory() -> *mut u64 {
    let layout = std::alloc::Layout::from_size_align(CHUNK_BYTES, CHUNK_BYTES).expect("a chunk");
    // SAFETY: a layout of nonzero size.
    let base = unsafe { std::alloc::alloc_zeroed(layout) }.cast::<u64>();
    if base.is_null() {
        std::alloc::handle_alloc_error(layout)
    }
    base
}

/// The pages `w` words would fill.
fn pages_of(w: usize) -> usize {
    (8 * w).div_ceil(PAGE_BYTES)
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
fn large_layout(w: usize) -> std::alloc::Layout {
    std::alloc::Layout::array::<u64>(w)
        .and_then(|l| l.align_to(PAGE_BYTES))
        .expect("a large object")
}

/// The span of the range a large object of `w` words takes: whole pages
/// (C750). Aligned to a page, it leaves the rest of its last page to no
/// one either way; taken whole, the range's free runs are whole pages, each
/// fitting the next, where a span of the system's pages left a sliver
/// behind each (kc serve's: thousands, each `take` passing them all).
/// What it does not write is never committed.
#[cfg(target_os = "linux")]
fn large_span(w: usize) -> usize {
    (8 * w).next_multiple_of(PAGE_BYTES)
}

/// A large object's `w` words, zeroed, aligned to a page: on Linux of the
/// heap's one range (C747), elsewhere the allocator's.
fn large_memory(w: usize) -> *mut u64 {
    #[cfg(target_os = "linux")]
    {
        crate::range::take(large_span(w), PAGE_BYTES).cast::<u64>()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let layout = large_layout(w);
        // SAFETY: a layout of nonzero size (`w` past a page's quarter).
        let p = unsafe { std::alloc::alloc_zeroed(layout) }.cast::<u64>();
        if p.is_null() {
            std::alloc::handle_alloc_error(layout)
        }
        p
    }
}

/// A large object's words given back (`large_memory`'s).
///
/// # Safety
///
/// `at` a large object of `w` words `large_memory` made, which no one
/// reaches; given back once.
unsafe fn large_free(at: *mut u64, w: usize) {
    PLACED_LARGE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&at.addr());
    #[cfg(target_os = "linux")]
    crate::range::give_back(at.cast(), large_span(w), false);
    #[cfg(not(target_os = "linux"))]
    // SAFETY: as the caller says.
    unsafe {
        std::alloc::dealloc(at.cast(), large_layout(w))
    };
}

/// An object of `w` words, a block of its own, zeroed: counted as the
/// pages it would fill, toward the next collection.
fn large(b: &Bump, w: usize) -> *mut u64 {
    TAKEN_WORDS.fetch_add(w as u64, Ordering::Relaxed);
    let p = large_memory(w);
    // Written again by a collection, by its address (`word_mut`).
    let _ = p.expose_provenance();
    note_me(b);
    b.since.set(b.since.get() + pages_of(w));
    b.large_pages.set(b.large_pages.get() + pages_of(w));
    b.taken.set(b.taken.get() + pages_of(w) as u64);
    let mut large = LARGE.lock().unwrap_or_else(|e| e.into_inner());
    let i = large.partition_point(|&(q, _, _)| q < p.addr());
    large.insert(i, (p.addr(), w, b.me.get()));
    b.young_large.borrow_mut().push(p.addr());
    p
}

/// This thread's number, never 0.
#[inline]
pub fn thread_number() -> u64 {
    thread_local!(static N: Number = const { Number(Cell::new(0)) });
    static NEXT: AtomicU64 = AtomicU64::new(1);
    N.try_with(|n| {
        if n.0.get() == 0 {
            n.0.set(NEXT.fetch_add(1, Ordering::Relaxed));
        }
        n.0.get()
    })
    .unwrap_or(u64::MAX)
}

/// The numbers of threads ended: their objects no thread writes, so a
/// collection may follow and write them (C511).
static DEAD: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// A thread's number, noted dead when its thread ends.
struct Number(Cell<u64>);

impl Drop for Number {
    fn drop(&mut self) {
        if self.0.get() != 0 {
            DEAD.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(self.0.get());
        }
    }
}

/// The first word of the space's object that `addr` is a word of, if any
/// (an ambiguous root's object, Bartlett's: a word of the stack, perhaps
/// a tagged or interior pointer); past a page's last object, that object,
/// as the page is pinned whole.
#[inline]
pub fn object_of(addr: usize) -> Option<usize> {
    {
        let pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = chunk_of(&pool.chunks, addr) {
            return c.start_of(addr);
        }
    }
    let large = LARGE.lock().unwrap_or_else(|e| e.into_inner());
    large_of(&large, addr).map(|(p, _, _)| p)
}

fn chunk_of(chunks: &[&'static Chunk], addr: usize) -> Option<&'static Chunk> {
    let i = chunks.partition_point(|c| c.base.addr() <= addr);
    (i > 0 && chunks[i - 1].holds(addr)).then(|| chunks[i - 1])
}

fn large_of(large: &[(usize, usize, u64)], addr: usize) -> Option<(usize, usize, u64)> {
    let i = large.partition_point(|&(p, _, _)| p <= addr);
    (i > 0 && addr < large[i - 1].0 + 8 * large[i - 1].1).then(|| large[i - 1])
}

/// What the space holds: its chunks' bytes, the pages given, the large
/// objects' bytes.
#[inline]
pub fn extent() -> (usize, usize, usize) {
    let pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let pages = pool.chunks.len().saturating_sub(1) * CHUNK_PAGES
        + if pool.chunks.is_empty() {
            0
        } else {
            pool.next_page
        }
        - pool.free.len();
    let large: usize = LARGE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|&(_, w, _)| 8 * w)
        .sum();
    (pool.chunks.len() * CHUNK_BYTES, pages, large)
}

// What a collection needs of the space (`obj::collect`).

/// The space as a collection sees it: the chunks and large objects, read
/// once, and the thread's number.
pub struct View {
    /// The chunks by number (address shifted), less `lo`'s: a table, as
    /// chunks lie near one another; a map where they lie too far apart.
    table: Vec<Option<&'static Chunk>>,
    lo: usize,
    chunks:
        std::collections::HashMap<usize, &'static Chunk, std::hash::BuildHasherDefault<Shifted>>,
    large: Vec<(usize, usize, u64)>,
    shared_large: std::collections::HashSet<usize>,
    me: u64,
    dead: std::collections::HashSet<u64>,
}

/// The most chunks a view's table spans (by address, 128 GB), past which
/// it keeps a map.
const TABLE_CHUNKS: usize = 1 << 16;

/// Whose an object is, as a collection sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Whose {
    /// This thread's.
    Mine,
    /// A thread's that has ended: read and written, never moved, till a
    /// thread adopts it (`adopt`, `adopt_orphans`), its own then.
    Dead,
    /// A live thread's: never written, and read only where it crossed to
    /// this thread, which no thread writes (C512).
    Live,
}

/// A chunk's number (its address shifted), hashed by a multiply.
#[derive(Default)]
pub struct Shifted(u64);

impl std::hash::Hasher for Shifted {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(8) ^ u64::from(b)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }
    fn write_usize(&mut self, n: usize) {
        self.0 = (n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

impl View {
    #[inline]
    // Its `new` has an effect (a hold taken, the pool read): no `Default`.
    #[allow(clippy::new_without_default)]
    pub fn new() -> View {
        let all: Vec<&'static Chunk> = POOL
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .chunks
            .clone();
        // Sorted by address (`pool_page`).
        let lo = all.first().map_or(0, |c| c.base.addr() >> CHUNK_SHIFT);
        let hi = all.last().map_or(0, |c| c.base.addr() >> CHUNK_SHIFT);
        let (table, chunks) = if hi - lo < TABLE_CHUNKS {
            let mut t = vec![None; if all.is_empty() { 0 } else { hi - lo + 1 }];
            for &c in &all {
                t[(c.base.addr() >> CHUNK_SHIFT) - lo] = Some(c);
            }
            (t, std::collections::HashMap::default())
        } else {
            (
                Vec::new(),
                all.iter()
                    .map(|&c| (c.base.addr() >> CHUNK_SHIFT, c))
                    .collect(),
            )
        };
        View {
            table,
            lo,
            chunks,
            large: LARGE.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            shared_large: SHARED_LARGE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .copied()
                .collect(),
            me: thread_number(),
            dead: DEAD
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .copied()
                .collect(),
        }
    }

    fn whose(&self, owner: u64) -> Whose {
        if owner == self.me {
            Whose::Mine
        } else if self.dead.contains(&owner) {
            Whose::Dead
        } else {
            Whose::Live
        }
    }

    #[inline]
    fn chunk(&self, addr: usize) -> Option<&'static Chunk> {
        let n = addr >> CHUNK_SHIFT;
        if !self.table.is_empty() {
            return self.table.get(n.wrapping_sub(self.lo)).copied().flatten();
        }
        self.chunks.get(&n).copied()
    }

    /// The chunk `addr` is a word of, and its page.
    #[inline]
    pub fn page_of(&self, addr: usize) -> Option<(&'static Chunk, usize)> {
        self.chunk(addr)
            .map(|c| (c, (addr - c.base.addr()) / PAGE_BYTES))
    }

    /// Whose the page is.
    #[inline]
    pub fn whose_page(&self, c: &Chunk, page: usize) -> Whose {
        self.whose(c.owners[page].load(Ordering::Relaxed))
    }

    /// The large object `addr` is a word of: its first word, its words,
    /// whose.
    #[inline]
    pub fn large_owner(&self, addr: usize) -> Option<(usize, usize, Whose)> {
        large_of(&self.large, addr).map(|(p, w, o)| (p, w, self.whose(o)))
    }

    /// Whether the large object at `start` (its first word) is of the
    /// shared space.
    #[inline]
    pub fn is_shared_large(&self, start: usize) -> bool {
        self.shared_large.contains(&start)
    }

    /// This thread's large objects, each by its first word.
    #[inline]
    pub fn my_large(&self) -> impl Iterator<Item = usize> + '_ {
        self.large
            .iter()
            .filter(|&&(_, _, o)| o == self.me)
            .map(|&(p, _, _)| p)
    }

    /// `object_of`, against this view.
    #[inline]
    pub fn object_of(&self, addr: usize) -> Option<usize> {
        if let Some(c) = self.chunk(addr) {
            return c.start_of(addr);
        }
        large_of(&self.large, addr).map(|(p, _, _)| p)
    }

    /// Whether the object at `start` (an object's first word) is of no
    /// thread's (a fragment's: a message's, an I-cell's, the constants'),
    /// which no collection frees as another reads it.
    #[inline]
    pub fn of_no_thread(&self, start: usize) -> bool {
        if let Some((c, p)) = self.page_of(start) {
            return c.owners[p].load(Ordering::Relaxed) == FRAGMENT;
        }
        large_of(&self.large, start).is_some_and(|(_, _, o)| o == FRAGMENT)
    }

    /// Whose the object at `start` (an object's first word) is.
    #[inline]
    pub fn whose_of(&self, start: usize) -> Whose {
        if let Some((c, p)) = self.page_of(start) {
            return self.whose_page(c, p);
        }
        let (_, _, owner) = large_of(&self.large, start).expect("an object of the space");
        self.whose(owner)
    }

    /// The words of the allocation at `start` (its first word, in a
    /// page): to the next allocation's first, so that nothing between is
    /// left behind; the last of its page, to its last object's `end`.
    #[inline]
    pub fn extent_of(&self, start: usize, end: usize) -> usize {
        let c = self.chunk(start).expect("an object in a page");
        let to = c.next_start(start).unwrap_or(end);
        debug_assert!(to >= end, "an allocation past the next");
        (to - start) / 8
    }
}

/// The owner of a fragment's pages and large objects: no thread's.
pub const FRAGMENT: u64 = u64::MAX;

/// Pages and large objects of no thread's (TODO §54 step 4b's (b),
/// Erlang's): a message's, or a spawn's environment, copied into them by
/// its sender (`obj::publish`), reached only from where it waits, till a
/// thread adopts them as its own young ones (`adopt_fragment`). Given back
/// if none does (`Drop`).
pub struct Fragment {
    pages: Vec<(&'static Chunk, usize)>,
    large: Vec<(usize, usize)>,
    at: *mut u64,
    limit: *mut u64,
}

// SAFETY: its pages and large objects are no thread's while it holds them;
// only its holder writes or adopts them.
unsafe impl Send for Fragment {}
// SAFETY: shared, it is only read (`is_empty`, `holds`); what writes or
// adopts it takes it by `&mut` or by value.
unsafe impl Sync for Fragment {}

impl Default for Fragment {
    fn default() -> Self {
        Fragment::new()
    }
}

impl Fragment {
    pub const fn new() -> Fragment {
        Fragment {
            pages: Vec::new(),
            large: Vec::new(),
            at: std::ptr::null_mut(),
            limit: std::ptr::null_mut(),
        }
    }

    /// Whether nothing was copied into it.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.large.is_empty()
    }

    /// Whether the object at `a` (its first word) is one of its own.
    #[inline]
    pub fn holds(&self, a: usize) -> bool {
        self.pages
            .iter()
            .any(|&(c, p)| c.holds(a) && (a - c.base.addr()) / PAGE_BYTES == p)
            || self.large.iter().any(|&(p, w)| p <= a && a < p + 8 * w)
    }

    /// `w` new words, zeroed, their first noted an object's start.
    #[inline]
    pub fn words(&mut self, w: usize) -> *mut u64 {
        if w * 8 > LARGE_BYTES {
            let p = large_memory(w);
            // Written again by a collection, by its address (`word_mut`).
            let _ = p.expose_provenance();
            let mut large = LARGE.lock().unwrap_or_else(|e| e.into_inner());
            let i = large.partition_point(|&(q, _, _)| q < p.addr());
            large.insert(i, (p.addr(), w, FRAGMENT));
            self.large.push((p.addr(), w));
            return p;
        }
        if self.at.is_null() || (self.limit.addr() - self.at.addr()) / 8 < w {
            let (c, page) = pool_page(FRAGMENT);
            self.pages.push((c, page));
            self.at = c.page_start(page);
            // SAFETY: the page's end, one past its last word.
            self.limit = unsafe { self.at.add(PAGE_WORDS) };
        }
        let p = self.at;
        // SAFETY: `w` words fit before the page's end.
        self.at = unsafe { p.add(w) };
        let (c, _) = *self.pages.last().expect("a page");
        c.note_start(p);
        p
    }
}

impl Drop for Fragment {
    /// Never adopted (a mailbox dropped with it in, an I-cell's freed): its
    /// pages given back and its large objects freed, once no collection
    /// running may have seen them (a mailbox's words are read by all).
    fn drop(&mut self) {
        if self.is_empty() {
            return;
        }
        let stamp = Epochs::lock().next;
        let large: std::collections::HashSet<usize> = self.large.iter().map(|&(p, _)| p).collect();
        LARGE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|&(p, _, _)| !large.contains(&p));
        unshare_large(&large);
        RETIRED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(self.large.iter().map(|&(p, w)| (p, w, stamp)));
        RETIRED_PAGES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(self.pages.iter().map(|&(c, p)| (c, p, stamp)));
    }
}

/// Pages of fragments dropped, each given back once no collection that
/// began before is running (`free_retired`).
static RETIRED_PAGES: Mutex<Vec<(&'static Chunk, usize, u64)>> = Mutex::new(Vec::new());

/// `f`'s pages and large objects this thread's, young (`f` a message
/// taken, a spawn's environment as its process starts): counted as taken,
/// and copied from by none of its collections until every collection that
/// may have read them as no thread's has ended (`unsettled`).
#[inline]
pub fn adopt_fragment(mut f: Fragment) {
    if f.is_empty() {
        return;
    }
    let pages = std::mem::take(&mut f.pages);
    let large = std::mem::take(&mut f.large);
    let me = BUMP.with(|b| {
        note_me(b);
        b.me.get()
    });
    for &(c, page) in &pages {
        c.owners[page].store(me, Ordering::Relaxed);
        c.set_young(page, true);
    }
    let theirs: std::collections::HashSet<usize> = large.iter().map(|&(p, _)| p).collect();
    for l in LARGE.lock().unwrap_or_else(|e| e.into_inner()).iter_mut() {
        if theirs.contains(&l.0) {
            l.2 = me;
        }
    }
    let stamp = Epochs::lock().next;
    BUMP.with(|b| {
        let large_pages: usize = large.iter().map(|&(_, w)| pages_of(w)).sum();
        b.since.set(b.since.get() + pages.len() + large_pages);
        b.large_pages.set(b.large_pages.get() + large_pages);
        b.young_large
            .borrow_mut()
            .extend(large.iter().map(|&(p, _)| p));
        b.probation
            .borrow_mut()
            .extend(pages.iter().map(|&(c, page)| (page_key(c, page), stamp)));
        b.pages.borrow_mut().extend(pages);
    });
}

/// The write barrier, before each store into a heap slot (C579; its
/// generations' duty since TODO §54 step 4, after the store till then):
/// `new` the word about to be stored in `cell`.
/// - **Generations**: the slot noted if `new` is a heap pointer (a pair's
///   or an object's tag) and the slot is not in the thread's current page,
///   where only young objects are. What is noted is checked when used, by
///   the slot's word then, so noting it before the store is as good; a
///   slot of a stack, an arena or a kept block noted too costs a word.
/// - **Incremental marking** (docs/research/incremental-gc.md, the
///   snapshot at the beginning, Yuasa's): while a cycle marks, the word
///   about to be overwritten, if a heap pointer, shaded. No cycle marks
///   yet (its commit is the next): the place is here, the store sites
///   all before their stores.
#[inline]
pub fn before_store<T: Copy>(cell: &Cell<T>, new: &T) {
    const {
        assert!(
            std::mem::size_of::<T>() == 8,
            "a slot of one word (a Fixpt word)"
        )
    };
    let slot = cell.as_ptr().addr();
    BUMP.with(|b| {
        if b.marking.get() {
            // SAFETY: the cell's one word, a `T` of 8 bytes, read as its
            // bits: the word about to be overwritten.
            let old = unsafe { cell.as_ptr().cast::<u64>().read() };
            // A suffix ref (`010`, C747) a pointer as a pair's and an
            // object's are.
            if matches!(old & 0b111, 0b001 | 0b010 | 0b100) {
                b.overwritten.borrow_mut().push(old);
            }
        }
    });
    // SAFETY: the new value's one word, a `T` of 8 bytes, read as its bits.
    let w = unsafe { std::ptr::from_ref(new).cast::<u64>().read() };
    let tag = w & 0b111;
    if tag != 0b001 && tag != 0b010 && tag != 0b100 {
        return;
    }
    BUMP.with(|b| {
        let limit = b.limit.get().addr();
        if limit != 0 && slot < limit && slot >= limit - PAGE_BYTES {
            return;
        }
        b.remembered.borrow_mut().push(slot);
    });
}

/// Whether the thread's incremental major cycle marks, set by the cycle.
pub fn set_marking(on: bool) {
    BUMP.with(|b| {
        b.marking.set(on);
        b.marking_word.set(u64::from(on));
    });
}

/// As `set_marking`, where the thread's state may be gone (it ends).
pub fn set_marking_if_alive(on: bool) {
    let _ = BUMP.try_with(|b| {
        b.marking.set(on);
        b.marking_word.set(u64::from(on));
    });
}

/// The address of the thread's `marking_word` (C590): a word, 1 while an
/// incremental cycle marks, that kc's code reads before a store, the
/// thread's for as long as it lives.
pub fn marking_word() -> usize {
    BUMP.with(|b| b.marking_word.as_ptr().addr())
}

/// The barrier's log emptied, where the thread's state may be gone.
pub fn clear_overwritten_if_alive() {
    let _ = BUMP.try_with(|b| b.overwritten.borrow_mut().clear());
}

pub fn is_marking() -> bool {
    BUMP.with(|b| b.marking.get())
}

/// The pages the thread has taken, ever (`Bump::taken`).
pub fn taken() -> u64 {
    BUMP.with(|b| b.taken.get())
}

/// The words the barrier logged as overwritten while marking, those `keep`
/// keeps left.
pub fn retain_overwritten(keep: impl Fn(u64) -> bool) {
    BUMP.with(|b| b.overwritten.borrow_mut().retain(|&w| keep(w)));
}

/// The words the barrier logged as overwritten while marking, taken.
pub fn take_overwritten() -> Vec<u64> {
    BUMP.with(|b| std::mem::take(&mut *b.overwritten.borrow_mut()))
}

/// The number of the thread's last collection to begin (`Epochs`): one
/// that differs from one read before says a collection ran since.
#[inline]
pub fn epoch() -> u64 {
    BUMP.with(|b| b.epoch.get())
}

/// How many slots the thread's store buffer holds.
#[inline]
pub fn remembered_len() -> usize {
    BUMP.with(|b| b.remembered.borrow().len())
}

/// The pages and large objects adopted since the last collection.
#[inline]
pub fn received() -> (Vec<(&'static Chunk, usize)>, Vec<usize>) {
    BUMP.with(|b| {
        (
            b.received.borrow().clone(),
            b.received_large.borrow().clone(),
        )
    })
}

/// The placed pages made into since the last collection, each with its
/// mark (C767): the objects from it on are new.
#[inline]
pub fn placed_new() -> Vec<(&'static Chunk, usize, usize)> {
    BUMP.with(|b| b.placed_new.borrow().clone())
}

/// The thread's store buffer, a copy (the verifier's).
#[inline]
pub fn remembered() -> Vec<usize> {
    BUMP.with(|b| b.remembered.borrow().clone())
}

/// The thread's young large objects (their first words).
#[inline]
pub fn young_large() -> Vec<usize> {
    BUMP.with(|b| b.young_large.borrow().clone())
}

/// `KAYAK_GC_VERIFY=1`, or under stress: each collection checks, as it
/// begins, that every old object of the thread's that points to a young
/// one does so from a slot the barrier noted (Fixpt's verifier,
/// `generational-gc.md`; every one, reached or not, since C523), and, as
/// it copies, that each field's word points at an object.
#[inline]
pub fn verifying() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| match env_number("KAYAK_GC_VERIFY") {
        Some(n) => n != 0,
        None => stress() > 0,
    })
}

/// A page's identity: its chunk's base and its number.
#[inline]
pub fn page_key(c: &'static Chunk, page: usize) -> (usize, usize) {
    (c.base.addr(), page)
}

/// The thread's pages, from its first.
#[inline]
pub fn my_pages() -> Vec<(&'static Chunk, usize)> {
    BUMP.with(|b| b.pages.borrow().clone())
}

/// A collection's start: no page bumped into until the next allocation
/// takes one, and none started while it runs.
#[inline]
pub fn begin_collection() {
    let n = Epochs::begin();
    BUMP.with(|b| {
        b.epoch.set(n);
        b.held.set(b.held.get() + 1);
        b.at.set(std::ptr::null_mut());
        b.end.set(std::ptr::null_mut());
        b.limit.set(std::ptr::null_mut());
        b.chunk.set(None);
    });
}

/// A slice of an incremental major cycle (C581): a collection's epoch and
/// hold, nothing else, the thread's current page kept (a slice moves and
/// frees nothing).
#[inline]
pub fn begin_slice() {
    let n = Epochs::begin();
    BUMP.with(|b| {
        b.epoch.set(n);
        b.held.set(b.held.get() + 1);
    });
}

#[inline]
pub fn end_slice() {
    BUMP.with(|b| {
        b.held.set(b.held.get() - 1);
        Epochs::end(b.epoch.get());
    });
}

/// A collection's end: the pages it freed given back (each zeroed when
/// taken again, poisoned now under stress), the thread's the rest, and the
/// next due when as many pages again are taken.
#[inline]
pub fn end_collection(freed: &[(&'static Chunk, usize)], minor: bool) {
    let poison = stress() > 0 || poison();
    let keys: std::collections::HashSet<(usize, usize)> =
        freed.iter().map(|&(c, p)| page_key(c, p)).collect();
    for &(c, p) in freed {
        c.clear_page(p, poison);
    }
    POOL.lock()
        .unwrap_or_else(|e| e.into_inner())
        .free
        .extend_from_slice(freed);
    BUMP.with(|b| {
        let mut pages = b.pages.borrow_mut();
        pages.retain(|&(c, p)| !keys.contains(&page_key(c, p)));
        // What it kept, old now: no young object is left for an old one to
        // point to, so the store buffer is emptied; the page its copies
        // went to left, so that what is made next goes to a young one.
        for &(c, p) in pages.iter() {
            c.set_young(p, false);
        }
        b.remembered.borrow_mut().clear();
        b.young_large.borrow_mut().clear();
        b.received.borrow_mut().clear();
        b.received_large.borrow_mut().clear();
        b.placed_new.borrow_mut().clear();
        // Each space's page noted again as more is placed (C765); after a
        // major one, which may have freed it, a new page.
        for sp in b.spaces.borrow_mut().iter_mut() {
            if minor {
                sp.noted = false;
            } else {
                *sp = SpaceBump::NONE;
            }
        }
        b.at.set(std::ptr::null_mut());
        b.end.set(std::ptr::null_mut());
        b.limit.set(std::ptr::null_mut());
        b.chunk.set(None);
        // After a major one, the heap may grow to three times what it kept
        // before the next.
        if !minor {
            b.due.set(3 * (pages.len() + b.large_pages.get()));
            void_release(b);
        }
        MOST_HELD.fetch_max(
            ((pages.len() + b.large_pages.get()) * PAGE_WORDS) as u64,
            Ordering::Relaxed,
        );
        b.since.set(0);
        b.held.set(b.held.get() - 1);
        Epochs::end(b.epoch.get());
    });
    free_retired();
    // Spaces closed as a cycle marked, none of their pages left (C778).
    if !minor {
        spaces_retired_release();
    }
}

/// Words the program took to allocate in (C754, `KAYAK_GC_SUMMARY`): each
/// page its bump took, whole, and each large object's; the collector's
/// copies not among them.
static TAKEN_WORDS: AtomicU64 = AtomicU64::new(0);
/// The most words a thread held after one of its collections: its pages
/// and its large objects' pages.
static MOST_HELD: AtomicU64 = AtomicU64::new(0);

/// What the run allocated in (`TAKEN_WORDS`) and the most a collection left
/// held (`MOST_HELD`), in words: Fixpt's `FIXPT_GC_SUMMARY`'s "words
/// allocated" and "at most … words in use", as near as pages count them.
pub fn summary_words() -> (u64, u64) {
    (
        TAKEN_WORDS.load(Ordering::Relaxed),
        MOST_HELD.load(Ordering::Relaxed),
    )
}

/// A thread's pages and large objects, given to another as the thread
/// ends: a `par` branch's to its maker at the join (C512), what the
/// branch's value holds, the maker's to collect; any other's to whichever
/// thread collects next (`ORPHANS`).
pub struct Parcel {
    pages: Vec<(&'static Chunk, usize)>,
    from: u64,
    /// The pages its large objects would fill.
    large: usize,
}

/// This thread's pages, given up as it ends: none bumped into again (a
/// page taken after is its own, an ended thread's). Still its, as other
/// threads see them, until `adopt`.
#[inline]
pub fn hand_over() -> Parcel {
    BUMP.with(|b| {
        b.at.set(std::ptr::null_mut());
        b.end.set(std::ptr::null_mut());
        b.limit.set(std::ptr::null_mut());
        b.chunk.set(None);
        b.since.set(0);
        b.probation.borrow_mut().clear();
        Parcel {
            pages: std::mem::take(&mut *b.pages.borrow_mut()),
            from: b.me.get(),
            large: b.large_pages.replace(0),
        }
    })
}

/// `p`'s pages and large objects, this thread's now, collected with its
/// own; counted as taken, so that a collection comes as soon as if it had
/// made them. The thread that gave them has ended, so no collection of
/// its runs; one running on another thread may have seen them an ended
/// thread's, to write where they point to what it moves, so none of this
/// thread's copies from them until every one running now has ended
/// (`unsettled`).
#[inline]
pub fn adopt(p: Parcel) {
    if p.from == 0 {
        return;
    }
    let me = BUMP.with(|b| {
        note_me(b);
        b.me.get()
    });
    // Old, all of them (`received`): the giver's store buffer of no use.
    for &(c, page) in &p.pages {
        c.owners[page].store(me, Ordering::Relaxed);
        c.set_young(page, false);
    }
    let mut large_got = Vec::new();
    for l in LARGE.lock().unwrap_or_else(|e| e.into_inner()).iter_mut() {
        if l.2 == p.from {
            l.2 = me;
            large_got.push(l.0);
        }
    }
    let stamp = Epochs::lock().next;
    BUMP.with(|b| {
        b.since.set(b.since.get() + p.pages.len() + p.large);
        b.large_pages.set(b.large_pages.get() + p.large);
        b.probation
            .borrow_mut()
            .extend(p.pages.iter().map(|&(c, page)| (page_key(c, page), stamp)));
        b.received.borrow_mut().extend_from_slice(&p.pages);
        b.received_large.borrow_mut().extend(large_got);
        b.pages.borrow_mut().extend(p.pages);
    });
}

/// The orphans whose threads have ended, this thread's (a collection's
/// first act).
#[inline]
pub fn adopt_orphans() {
    let ready: Vec<Parcel> = {
        let mut o = ORPHANS.lock().unwrap_or_else(|e| e.into_inner());
        if o.is_empty() {
            return;
        }
        let dead = DEAD.lock().unwrap_or_else(|e| e.into_inner());
        let (ready, wait) = std::mem::take(&mut *o)
            .into_iter()
            .partition(|p| dead.contains(&p.from));
        *o = wait;
        ready
    };
    for p in ready {
        adopt(p);
    }
}

/// The thread's adopted pages a collection may not copy from yet: some
/// collection running when they were adopted runs still.
#[inline]
pub fn unsettled() -> std::collections::HashSet<(usize, usize)> {
    BUMP.with(|b| {
        let mut p = b.probation.borrow_mut();
        if p.is_empty() {
            return std::collections::HashSet::new();
        }
        let e = Epochs::lock();
        p.retain(|&(_, stamp)| !e.quiesced(stamp, b.epoch.get()));
        p.iter().map(|&(k, _)| k).collect()
    })
}

/// The collections running, each by its number, given as it begins: what
/// another thread frees or adopts as they run, one of them may have seen
/// as it was (in its `View`), so it is freed, or copied from, once every
/// one that began before has ended.
struct Epochs {
    next: u64,
    running: Vec<u64>,
}

static EPOCHS: Mutex<Epochs> = Mutex::new(Epochs {
    next: 1,
    running: Vec::new(),
});

impl Epochs {
    fn lock() -> std::sync::MutexGuard<'static, Epochs> {
        EPOCHS.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn begin() -> u64 {
        let mut e = Epochs::lock();
        let n = e.next;
        e.next += 1;
        e.running.push(n);
        n
    }

    fn end(n: u64) {
        let mut e = Epochs::lock();
        if let Some(i) = e.running.iter().position(|&k| k == n) {
            e.running.swap_remove(i);
        }
    }

    /// Whether every collection running but `except` began at `stamp` or
    /// after (a stamp is `next` when taken).
    fn quiesced(&self, stamp: u64, except: u64) -> bool {
        self.running.iter().all(|&k| k == except || k >= stamp)
    }
}

/// A stamp: what is retired now is freed once `quiesced` says.
#[inline]
pub fn stamp() -> u64 {
    Epochs::lock().next
}

/// Whether every collection running but this thread's began at `stamp`
/// or after.
#[inline]
pub fn quiesced(stamp: u64) -> bool {
    let me = BUMP.with(|b| if b.held.get() > 0 { b.epoch.get() } else { 0 });
    Epochs::lock().quiesced(stamp, me)
}

/// Whether freed memory is poisoned (under stress, or
/// `KAYAK_GC_POISON`).
#[inline]
pub fn poisoning() -> bool {
    stress() > 0 || poison()
}

/// Large objects no collection reached, out of `LARGE`, each with the
/// stamp of when: freed once every collection that began before has ended.
static RETIRED: Mutex<Vec<(usize, usize, u64)>> = Mutex::new(Vec::new());

/// This thread's large objects a collection did not reach (`reached`
/// says), retired: no view taken from now has them. A collection running
/// on another thread may have one in its view, and read it from a stale
/// word, so it is freed once every such collection has ended
/// (`free_retired`).
#[inline]
pub fn free_large(reached: impl Fn(usize) -> bool) {
    BUMP.with(|b| {
        let me = b.me.get();
        if me == 0 {
            return;
        }
        let mut dead = Vec::new();
        let mut kept = 0;
        let mapped: Vec<usize> = MAPPED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|&(q, _, _)| q)
            .collect();
        LARGE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|&(p, w, o)| {
                if o != me {
                    true
                } else if reached(p) {
                    // A file mapped counts as its first page, as it was
                    // counted when made (`mapped_words`): the file's pages
                    // are the page cache's, read where touched.
                    kept += if mapped.contains(&p) { 1 } else { pages_of(w) };
                    true
                } else {
                    dead.push((p, w));
                    false
                }
            });
        b.large_pages.set(kept);
        unshare_large(&dead.iter().map(|&(p, _)| p).collect());
        if !dead.is_empty() {
            let stamp = Epochs::lock().next;
            RETIRED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .extend(dead.into_iter().map(|(p, w)| (p, w, stamp)));
        }
    });
}

/// The large objects retired before every collection running now began,
/// freed (poisoned first, under stress or `KAYAK_GC_POISON`).
fn free_retired() {
    // A dropped fragment's pages, given back once quiesced.
    let pages: Vec<(&'static Chunk, usize, u64)> = {
        let mut r = RETIRED_PAGES.lock().unwrap_or_else(|e| e.into_inner());
        if r.is_empty() {
            Vec::new()
        } else {
            let e = Epochs::lock();
            let (ready, wait) = std::mem::take(&mut *r)
                .into_iter()
                .partition(|&(_, _, stamp)| e.quiesced(stamp, 0));
            *r = wait;
            ready
        }
    };
    if !pages.is_empty() {
        let poison = stress() > 0 || poison();
        for &(c, p, _) in &pages {
            c.clear_page(p, poison);
        }
        POOL.lock()
            .unwrap_or_else(|e| e.into_inner())
            .free
            .extend(pages.iter().map(|&(c, p, _)| (c, p)));
    }
    let ready: Vec<(usize, usize, u64)> = {
        let mut r = RETIRED.lock().unwrap_or_else(|e| e.into_inner());
        if r.is_empty() {
            return;
        }
        let e = Epochs::lock();
        let (ready, wait) = std::mem::take(&mut *r)
            .into_iter()
            .partition(|&(_, _, stamp)| e.quiesced(stamp, 0));
        *r = wait;
        ready
    };
    let poison = stress() > 0 || poison();
    for (p, w, _) in ready {
        if let Some((base, len)) = mapped_taken(p) {
            // A file mapped (`mapped_words`): unmapped, no longer watched.
            crate::bus::unwatch(base + os_page());
            // SAFETY: the mapping `mapped_words` made, which no thread
            // reaches and no collection's view has; unmapped once, as it
            // left `MAPPED` once.
            // The span the heap's range's again (C747).
            crate::range::give_back(std::ptr::with_exposed_provenance_mut::<u8>(base), len, true);
            continue;
        }
        let at = std::ptr::with_exposed_provenance_mut::<u64>(p);
        // SAFETY: a large object `large` made, of `w` words, which no
        // thread reaches (no collection did) and no collection's view
        // has; freed once, as it left `LARGE` once.
        unsafe {
            if poison {
                for k in 0..w {
                    at.add(k).write(0xdead_dead_dead_3ff6);
                }
            }
            large_free(at, w);
        }
    }
}

/// The word at `addr` of the space, to write (a collection's).
///
/// # Safety
/// `addr` is a word of an object of the space, reached, of this thread's
/// or of a thread that runs no Rust while this one collects.
#[inline]
pub unsafe fn word_mut(view: &View, addr: usize) -> *mut u64 {
    if let Some(c) = view.chunk(addr) {
        return c.base.with_addr(addr);
    }
    std::ptr::with_exposed_provenance_mut(addr)
}

/// While this lives, no collection starts on this thread: kayak-rt's code
/// that holds what no root sees (values in a `Vec` of its own) across an
/// allocation.
pub struct NoCollect(());

impl NoCollect {
    #[inline]
    // Its `new` has an effect (a hold taken, the pool read): no `Default`.
    #[allow(clippy::new_without_default)]
    pub fn new() -> NoCollect {
        BUMP.with(|b| b.held.set(b.held.get() + 1));
        NoCollect(())
    }
}

impl Drop for NoCollect {
    fn drop(&mut self) {
        // While the thread ends, nothing collects anyway.
        let _ = BUMP.try_with(|b| b.held.set(b.held.get() - 1));
    }
}

/// `par` branches that share what may be written (`par2_shared`, the
/// `unsafe-par` feature) while they run: one writes into the other's
/// objects, where no collection of the writer's sees, so none collects
/// (`TODO.md` §54, step 4). A process or a plain `par` branch shares only
/// what is never written, and collects beside the rest (C512).
#[cfg_attr(not(feature = "unsafe-par"), allow(dead_code))]
static CONCURRENT: AtomicUsize = AtomicUsize::new(0);

fn concurrent() -> usize {
    CONCURRENT.load(Ordering::Acquire)
}

/// A thread run beside the program's, while this lives.
#[cfg_attr(not(feature = "unsafe-par"), allow(dead_code))]
pub struct Concurrent(());

#[cfg_attr(not(feature = "unsafe-par"), allow(dead_code))]
impl Concurrent {
    #[inline]
    // Its `new` has an effect (a hold taken, the pool read): no `Default`.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Concurrent {
        // This thread's incremental cycle under way, given up first (C587):
        // the thread beside it writes this one's objects through its own
        // barrier, whose log and store buffer this cycle never sees (its
        // snapshot, its summaries); none collects as they run, and a cycle
        // begun after the join sees what they wrote.
        crate::collect::abandon_cycle();
        CONCURRENT.fetch_add(1, Ordering::AcqRel);
        Concurrent(())
    }
}

impl Drop for Concurrent {
    fn drop(&mut self) {
        CONCURRENT.fetch_sub(1, Ordering::AcqRel);
    }
}

fn env_number(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|s| s.parse().ok())
}

/// Whether collections run: `KAYAK_GC=0` says not. Not in a census's
/// build (`heap-stats`), whose census keeps objects' addresses, unless
/// `KAYAK_GC=1` says so.
fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match env_number("KAYAK_GC") {
        Some(n) => n != 0,
        None => !cfg!(feature = "heap-stats"),
    })
}

/// `KAYAK_GC_STRESS=n`: a collection at every `n`th allocation; 0, none.
pub fn stress() -> u64 {
    static N: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *N.get_or_init(|| env_number("KAYAK_GC_STRESS").unwrap_or(0))
}

/// `KAYAK_GC_STRESS_GROWTH=k`: under stress, a collection no sooner than
/// the thread's heap has grown by a kth since its last (C749); 0, none.
fn stress_growth() -> usize {
    static K: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *K.get_or_init(|| env_number("KAYAK_GC_STRESS_GROWTH").map_or(0, |k| k as usize))
}

/// Whether collections run under stress.
#[inline]
pub fn stressed() -> bool {
    stress() > 0
}

/// `KAYAK_GC_POISON=1`: freed pages poisoned, as under stress.
fn poison() -> bool {
    static P: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *P.get_or_init(|| env_number("KAYAK_GC_POISON").is_some_and(|n| n != 0))
}

/// The nursery's pages: those taken since the last collection that make a
/// minor one due (TODO §54 step 4b's (d)): `KAYAK_GC_NURSERY`, else 256
/// (8 MB, Fixpt's, 2^20 words; since C578, 1024 before: a minor's pause is
/// what survives it, so the smaller bounds kfx's, 27 minors of 10 to 100
/// ms making itself to 15, at 12% more collection, its time and kc's
/// building `expander-facts.fx` alike); 0, no minor collections.
fn nursery() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| env_number("KAYAK_GC_NURSERY").map_or(256, |n| n as usize))
}

/// Pages taken before a first collection, and at least between two:
/// `KAYAK_GC_PAGES`, else the program's (`set_min_heap`), else 64 MB's.
fn min_due() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        env_number("KAYAK_GC_PAGES").map_or_else(
            || match MIN_HEAP.load(Ordering::Relaxed) {
                0 => (64 << 20) / PAGE_BYTES,
                b => b / PAGE_BYTES,
            },
            |n| n as usize,
        )
    })
}

/// The program's least heap, in bytes, before its first major collection
/// (`set_min_heap`); 0, the runtime's.
static MIN_HEAP: AtomicUsize = AtomicUsize::new(0);

/// A program's least heap before its first major collection, said before
/// it allocates (C752: kc's, whose database stays in its heap: a cold
/// build of macros-300 marked it twice, ~30% of its time, for little
/// freed). `KAYAK_GC_PAGES` says otherwise.
pub fn set_min_heap(bytes: usize) {
    MIN_HEAP.store(bytes, Ordering::Relaxed);
}

/// The bytes of this thread's large objects (a test's).
/// For a runtime's tests of its collector (C539: they were this
/// module's, `cfg(test)`, when it was kayak-rt's).
#[doc(hidden)]
#[inline]
pub fn my_large_bytes() -> usize {
    let me = BUMP.with(|b| b.me.get());
    LARGE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|l| l.2 == me)
        .map(|l| 8 * l.1)
        .sum()
}

/// The thread a page is given to, by a word of it; 0, none (a test's).
#[doc(hidden)]
#[inline]
pub fn page_owner(addr: usize) -> u64 {
    let pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let c = chunk_of(&pool.chunks, addr).expect("a word of a page");
    c.owners[(addr - c.base.addr()) / PAGE_BYTES].load(Ordering::Relaxed)
}

/// The thread's pages, a word of each (a test's).
#[doc(hidden)]
#[inline]
pub fn my_page_words() -> Vec<usize> {
    my_pages()
        .iter()
        .map(|&(c, p)| c.page_start(p).addr())
        .collect()
}

/// This thread's number, as its pages say (a test's).
#[doc(hidden)]
#[inline]
pub fn my_number() -> u64 {
    BUMP.with(|b| b.me.get())
}

/// Large objects that are files mapped (`mmap-file`, Fixpt's `TODO.md`
/// §337, 2): each one's first word, and its mapping's start and bytes,
/// unmapped where another large object is freed (`free_retired`).
static MAPPED: Mutex<Vec<(usize, usize, usize)>> = Mutex::new(Vec::new());

/// The system's page, in bytes.
fn os_page() -> usize {
    static PAGE: AtomicUsize = AtomicUsize::new(0);
    match PAGE.load(Ordering::Relaxed) {
        0 => {
            // SAFETY: asking the system its page size.
            let p = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap_or(4096);
            PAGE.store(p, Ordering::Relaxed);
            p
        }
        p => p,
    }
}

/// A large object of the `n` bytes of open file `fd` (`n` past 0), not
/// read (`mmap-file`, Fixpt's `Heap::map_bytes`): a page of its own, its
/// last two words `head` (a bytevector's header and length), then the
/// file mapped privately and read-only from the next page, so that only
/// the pages touched are read. A read past the file's end, it cut short by
/// another program meanwhile, ends the run, said (`bus`). Counted toward
/// the next collection as one page; one that no collection reaches is
/// unmapped. None where it cannot be mapped (the caller reads the file).
pub fn mapped_words(fd: i32, n: usize, head: [u64; 2]) -> Option<*mut u64> {
    let page = os_page();
    let len = page + n.div_ceil(page) * page;
    // SAFETY: an anonymous private mapping, of no memory of ours; then the
    // file over all of it but its first page, which that mapping holds.
    let base = unsafe {
        // Of the heap's one range (C747), the file over all of it but its
        // first page.
        let m = crate::range::take(len, page).cast::<libc::c_void>();
        let f = libc::mmap(
            m.cast::<u8>().add(page).cast(),
            len - page,
            libc::PROT_READ,
            libc::MAP_PRIVATE | libc::MAP_FIXED,
            fd,
            0,
        );
        if f == libc::MAP_FAILED {
            crate::range::give_back(m.cast(), len, true);
            return None;
        }
        m.cast::<u8>()
    };
    if !crate::bus::watch(base.addr() + page, base.addr() + len) {
        crate::range::give_back(base, len, true);
        return None;
    }
    // Unmapped by its address (`free_retired`).
    let _ = base.expose_provenance();
    // SAFETY: the first page's last two words, of the mapping just made.
    let p = unsafe { base.add(page - 16) }.cast::<u64>();
    // SAFETY: as above: ours, writable, aligned.
    unsafe {
        p.write(head[0]);
        p.add(1).write(head[1]);
    }
    // Found again by its address, as any large object (`word_mut`).
    let _ = p.expose_provenance();
    let w = 2 + n.div_ceil(8);
    BUMP.with(|b| {
        note_me(b);
        b.since.set(b.since.get() + 1);
        b.large_pages.set(b.large_pages.get() + 1);
        b.taken.set(b.taken.get() + 1);
        let mut large = LARGE.lock().unwrap_or_else(|e| e.into_inner());
        let i = large.partition_point(|&(q, _, _)| q < p.addr());
        large.insert(i, (p.addr(), w, b.me.get()));
        b.young_large.borrow_mut().push(p.addr());
    });
    MAPPED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((p.addr(), base.addr(), len));
    Some(p)
}

/// The mapping of large object `p`, if it is a file mapped, taken out of
/// `MAPPED`: its start and bytes.
fn mapped_taken(p: usize) -> Option<(usize, usize)> {
    let mut m = MAPPED.lock().unwrap_or_else(|e| e.into_inner());
    let i = m.iter().position(|&(q, _, _)| q == p)?;
    let (_, base, len) = m.swap_remove(i);
    Some((base, len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_found_from_any_of_its_words() {
        let _held = NoCollect::new();
        let a = words(3);
        let b = words(5);
        let big = words(LARGE_BYTES / 8 + 1);
        for (p, n) in [(a, 3), (b, 5), (big, LARGE_BYTES / 8 + 1)] {
            for k in 0..n {
                // SAFETY: a word of the object.
                let q = unsafe { p.add(k) }.addr();
                assert_eq!(object_of(q), Some(p.addr()));
                // A tagged pointer to it, as a pair's or an object's word.
                assert_eq!(object_of(q | 0b100), Some(p.addr()));
            }
        }
        assert!(object_of(std::ptr::from_ref(&a).addr()).is_none());
    }

    #[test]
    fn pages_one_threads_each() {
        let _held = NoCollect::new();
        let here = words(1).addr();
        let there = std::thread::spawn(|| words(1).addr()).join().unwrap();
        assert_ne!(here / PAGE_BYTES, there / PAGE_BYTES);
        let mut seen = Vec::new();
        for _ in 0..3 * PAGE_BYTES / 64 {
            seen.push(words(8));
        }
        for p in seen {
            assert_eq!(object_of(p.addr() + 9), Some(p.addr()));
        }
    }
}

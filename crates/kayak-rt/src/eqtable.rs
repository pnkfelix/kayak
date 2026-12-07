#![allow(unsafe_code)]
//! FX-26's mappings, `(mapping k v r)` (Fixpt's fx26.md, "Mappings",
//! `eqtable` until Fixpt's 4b4da4fc; C194, C634), keyed by identity: keys
//! whose identity is their address, mutable objects alone (a reference, an
//! array, an I-cell). Its type carries the keys' lifetime, so that rustc
//! refuses a mapping that outlives a `letrena` whose objects key it. No
//! operation iterates, so the order of addresses is never seen. A pair's
//! identity waits (TODO §36): a list seen as a union might be rebuilt.
//!
//! In the heap, of its format (C755; the user: "make kayak's general
//! mapping (eq tables) heap-format first"), as Fixpt's table is
//! (`fixpt_runtime::eqtable`): a bloblet of kind `eqtable` whose fields are
//! Fixpt's, its entries a vector of three words each — key, value, kept
//! hash — dense, in the order they were added (CPython's since 3.6), and
//! its index a flat array the collector does not trace, open addressing
//! with linear probing, each slot empty or an entry's number plus one in
//! its low half and its kept hash in its high, twice the entries' places.
//! Its keys and values are Fixpt words, which a collection follows and
//! moves, through the write barrier when written; before, a block of its
//! own (a Rust `HashMap`), each of whose entries every minor collection
//! read, pinning its keys.
//!
//! A key hashed by its address goes stale when a collection moves it: the
//! table is stamped with the heap's count of collections when its keys
//! were last hashed, and an operation that finds the count moved rehashes
//! every entry first (Larceny's design, `hashtable.sch`, as Fixpt's). Here
//! allocation is the safepoint, so an operation that allocates (a table
//! grown) looks again after it. The hash is Fixpt's: FNV-1a over the key's
//! word, a `u32` at a time, MurmurHash3's finalizer at its end.

use std::marker::PhantomData;

use crate::array::Array;
use crate::obj::HeapWord;
use crate::trace::{Slot, Trace, Tracer};
use crate::{FlatArray, Int, int_lit};

/// A mapping's key, as its type compares it (`(identity-of k)`, Fixpt's
/// descriptions): by identity, a mutable object, its word (code `0`), a
/// hash that holds an address; or by value (code `1`, C756), a number,
/// a boolean or a character. Held as a Fixpt word.
pub trait Key: Trace<Stored = HeapWord> {
    /// Its description's code.
    const CODE: i64;
    /// Whether its hash holds an address, which a collection may move.
    const MOVES: bool;
    /// The hash of a key held as `w`, before the finalizer.
    fn fold_into(h: u32, w: HeapWord) -> u32;
    /// Whether keys held as `a` and `b` are one key.
    fn same(a: HeapWord, b: HeapWord) -> bool;
}

/// A key by identity: its word whole.
macro_rules! by_identity {
    () => {
        const CODE: i64 = BY_IDENTITY;
        const MOVES: bool = true;
        #[inline]
        fn fold_into(h: u32, w: HeapWord) -> u32 {
            fold(h, w.raw() as u64)
        }
        #[inline]
        fn same(a: HeapWord, b: HeapWord) -> bool {
            a.raw() == b.raw()
        }
    };
}

/// A ref (C498): its word, its box's address tagged.
impl<T: crate::Trace> Key for crate::RefAt<'_, T> {
    by_identity!();
}

impl<T: crate::Trace + 'static> Key for Array<T> {
    by_identity!();
}

/// A key by value whose word is the value: an immediate (a boolean, a
/// character), its word whole, as Fixpt's `whole_hash` folds one.
macro_rules! by_word_value {
    ($($t:ty),*) => {$(
        impl Key for $t {
            const CODE: i64 = BY_VALUE;
            const MOVES: bool = false;
            #[inline]
            fn fold_into(h: u32, w: HeapWord) -> u32 {
                fold(h, w.raw() as u64)
            }
            #[inline]
            fn same(a: HeapWord, b: HeapWord) -> bool {
                a.raw() == b.raw()
            }
        }
    )*};
}
by_word_value!(bool, char);

/// An integer's hash by value (Fixpt's `number_hash`): a fixnum's, or an
/// `i64`'s, its value; past that, its `i128`'s halves, else its digits.
fn int_fold(h: u32, n: Int) -> u32 {
    match crate::int_to_i128(n) {
        Some(i) if i64::try_from(i).is_ok() => fold(h, i as i64 as u64),
        Some(i) => fold(fold(h, 0x9e37), i as u64),
        None => crate::int_to_string(n)
            .text()
            .bytes()
            .fold(fold(h, 0x9e38), |h, b| fold32(h, u32::from(b))),
    }
}

impl Key for Int {
    const CODE: i64 = BY_VALUE;
    const MOVES: bool = false;
    #[inline]
    fn fold_into(h: u32, w: HeapWord) -> u32 {
        match w.small() {
            Some(i) => fold(h, i as u64),
            None => int_fold(h, Int::load(w)),
        }
    }
    #[inline]
    fn same(a: HeapWord, b: HeapWord) -> bool {
        a.raw() == b.raw()
            || (a.small().is_none()
                && b.small().is_none()
                && crate::_eq(Int::load(a), Int::load(b)))
    }
}

impl Key for i64 {
    const CODE: i64 = BY_VALUE;
    const MOVES: bool = false;
    #[inline]
    fn fold_into(h: u32, w: HeapWord) -> u32 {
        fold(h, i64::load(w) as u64)
    }
    #[inline]
    fn same(a: HeapWord, b: HeapWord) -> bool {
        a.raw() == b.raw() || i64::load(a) == i64::load(b)
    }
}

/// `(identity k)`: how a mapping compares keys `k`, made only by
/// `(identity-of k)`: by identity (C634) or by value (C756).
pub struct IdentityOf<K>(PhantomData<K>);

impl<K> Clone for IdentityOf<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for IdentityOf<K> {}

/// `(identity-of k)`, `k` rustc's.
pub fn identity_of<K: Key>() -> IdentityOf<K> {
    IdentityOf(PhantomData)
}

/// `flush` (Fixpt's 3d3fb596, kayak's request; C634): every I-cell write
/// of the task's seen by every task. Here a write is seen once made.
pub fn flush() {}

/// A Fixpt word as an entry holds it: a key, a value, or a kept hash.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct Word(HeapWord);

impl Trace for Word {
    #[inline(always)]
    fn trace<'a>(self, _: &mut Tracer<'a>)
    where
        Self: 'a,
    {
    }
    type Stored = HeapWord;
    #[inline(always)]
    fn store(self) -> HeapWord {
        self.0
    }
    #[inline(always)]
    fn load(w: HeapWord) -> Self {
        Word(w)
    }
}

/// The keys' descriptions' codes (Fixpt's): by identity, by value.
const BY_IDENTITY: i64 = 0;
const BY_VALUE: i64 = 1;
/// An entry's words.
const KEY: usize = 0;
const VALUE: usize = 1;
const HASH: usize = 2;
const ENTRY_WORDS: usize = 3;
/// A new table's room.
const FIRST_CAPACITY: usize = 4;
/// No stamp: hashes that hold no address (Fixpt's `#f`).
const UNSTAMPED: i64 = -1;

/// A table: Fixpt's fields, in its order (`fixpt_runtime::eqtable`'s
/// `STAMP` .. `LAST_VERSION`), then its trailer; no plan in its suffix, its
/// keys' description a code alone.
#[repr(C)]
pub struct TableObj {
    header: u64,
    /// The heap's count of collections when its hashes were made.
    stamp: Slot<i64>,
    /// How many keys it has.
    count: Slot<i64>,
    /// Its entries, `ENTRY_WORDS` each.
    entries: Slot<Array<Word>>,
    /// Its keys' description.
    keys: Slot<i64>,
    /// Its plan's tags (Fixpt's): none.
    tags: Slot<bool>,
    /// Its plan's bytes: none.
    plan_bytes: Slot<i64>,
    /// Its index.
    index: Slot<FlatArray<i64>>,
    /// How many entries' places are taken.
    used: Slot<i64>,
    /// Its count of changes to which entries are where.
    version: Slot<i64>,
    /// Whether it is ordered (Fixpt's ordered mapping; not kayak's yet).
    ordered: Slot<bool>,
    /// Fixpt's `mapping-update!`'s last entry found (not kayak's yet).
    last_key: Slot<Word>,
    last_entry: Slot<i64>,
    last_version: Slot<i64>,
    trailer: u64,
}

impl TableObj {
    /// Its fields as Fixpt counts them, its trailer one.
    const FIELDS: usize = std::mem::offset_of!(TableObj, trailer) / 8;
    /// From its start to its suffix's, where its word points.
    const TO_SUFFIX: usize = std::mem::offset_of!(TableObj, trailer) + 8;

    #[inline(always)]
    fn word(&self) -> HeapWord {
        HeapWord::object_at(
            std::ptr::from_ref(self)
                .cast::<u64>()
                .wrapping_byte_add(Self::TO_SUFFIX),
        )
    }

    #[inline(always)]
    fn of_word<'a>(w: HeapWord) -> &'a TableObj {
        // SAFETY: a word `word` made, of a table in the heap's space, kept
        // while a word reaches it.
        unsafe {
            &*w.object_ptr()
                .wrapping_byte_sub(Self::TO_SUFFIX)
                .cast::<TableObj>()
        }
    }

    fn entry(&self, i: usize, part: usize) -> HeapWord {
        crate::array_ref(self.entries.get(), int_lit((ENTRY_WORDS * i + part) as i64)).0
    }

    fn put(&self, i: usize, part: usize, w: HeapWord) {
        crate::array_set_x(
            self.entries.get(),
            int_lit((ENTRY_WORDS * i + part) as i64),
            Word(w),
        );
    }

    fn capacity(&self) -> usize {
        self.entries.get().len() / ENTRY_WORDS
    }
}

/// `(mapping k v r)`, as long as its keys live, `'t`: a word to its table.
pub struct MappingAt<'t, K, V>(&'t TableObj, PhantomData<(K, V)>);

impl<K, V> Clone for MappingAt<'_, K, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K, V> Copy for MappingAt<'_, K, V> {}

/// One whose keys live as long as the heap.
pub type Mapping<K, V> = MappingAt<'static, K, V>;

/// Held as its table's word, which a collection follows and moves.
impl<K, V> Trace for MappingAt<'_, K, V> {
    #[inline(always)]
    fn trace<'a>(self, _: &mut Tracer<'a>)
    where
        Self: 'a,
    {
    }
    type Stored = HeapWord;
    #[inline(always)]
    fn store(self) -> HeapWord {
        self.0.word()
    }
    #[inline(always)]
    fn load(w: HeapWord) -> Self {
        MappingAt(TableObj::of_word(w), PhantomData)
    }
}

/// `h` with one `u32` folded in (Fixpt's FNV-1a).
#[inline(always)]
fn fold32(h: u32, x: u32) -> u32 {
    (h ^ x).wrapping_mul(16_777_619)
}

/// `h` with word `x` folded in: its low half, then its high.
#[inline(always)]
fn fold(h: u32, x: u64) -> u32 {
    fold32(fold32(h, x as u32), (x >> 32) as u32)
}

/// MurmurHash3's `fmix32`.
#[inline(always)]
fn finish(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

/// A key's hash, as its type folds it (Fixpt's `whole_hash`).
#[inline]
fn key_hash<K: Key>(key: HeapWord) -> u32 {
    finish(K::fold_into(2_166_136_261, key))
}

/// The count a table is stamped with.
#[inline]
fn moves() -> i64 {
    kayak_heap::collect::collections() as i64
}

/// An index of `n` slots, each empty (0).
fn index_made(n: usize) -> FlatArray<i64> {
    use kayak_jit::layout as l;
    let all = crate::obj::kept_cells::<i64>(crate::obj::FLAT_PREFIX + n);
    all[0].set(l::header(l::KIND_FLAT_ARRAY, 2, 8 * n, false, false) as i64);
    all[1].set((l::FLAT_I64 << l::FIXNUM_SHIFT) as i64);
    all[2].set((2 << 3 | l::TAG_TRAILER) as i64);
    FlatArray::of_cells(all)
}

/// The slot naming entry `i`, of hash `h`.
#[inline]
fn slot_word(h: u32, i: usize) -> i64 {
    ((u64::from(h) << 32) | (i as u64 + 1)) as i64
}

#[inline]
fn slot_entry(x: i64) -> usize {
    (x as u64 & 0xffff_ffff) as usize - 1
}

#[inline]
fn slot_hash(x: i64) -> u32 {
    (x as u64 >> 32) as u32
}

/// Entry `i`, of hash `h`, named in `idx` at the first empty slot from
/// its home.
fn index_entry(idx: FlatArray<i64>, h: u32, i: usize) {
    let cells = idx.cells();
    let n = cells.len();
    let mut s = h as usize & (n - 1);
    while cells[s].get() != 0 {
        s = (s + 1) & (n - 1);
    }
    cells[s].set(slot_word(h, i));
}

/// Slot `s` emptied, the slots after it in its run moved back where a probe
/// from their homes still finds them (linear probing's deletion).
fn unindex(idx: FlatArray<i64>, mut s: usize) {
    let cells = idx.cells();
    let n = cells.len();
    let mut j = s;
    loop {
        cells[s].set(0);
        loop {
            j = (j + 1) & (n - 1);
            let x = cells[j].get();
            if x == 0 {
                return;
            }
            let k = slot_hash(x) as usize & (n - 1);
            let stays = if s <= j {
                s < k && k <= j
            } else {
                s < k || k <= j
            };
            if !stays {
                cells[s].set(x);
                s = j;
                break;
            }
        }
    }
}

/// `t`'s index made anew from its entries, each rehashed first if
/// `rehash`; an index of the size wanted emptied and used again, so a
/// rehash allocates nothing. Where it allocates, it does so first, and the
/// stamp is the count after it.
fn reindex<K: Key>(t: &TableObj, rehash: bool) {
    let cap = t.capacity();
    let old = t.index.get();
    let idx = if old.len() == 2 * cap {
        for c in old.cells() {
            c.set(0);
        }
        old
    } else {
        index_made(2 * cap)
    };
    let stamp = moves();
    for i in 0..t.used.get() as usize {
        let mut h = t.entry(i, HASH);
        if rehash {
            let k = key_hash::<K>(t.entry(i, KEY));
            h = HeapWord::fixnum(i64::from(k));
            t.put(i, HASH, h);
        }
        index_entry(idx, h.small().expect("a kept hash") as u32, i);
    }
    t.index.set(idx);
    if rehash {
        t.stamp.set(stamp);
    }
}

/// `t`'s entries made `cap` places, in order, and indexed anew. The new
/// vector made of the old's words as it is allocated (`array_made`: no
/// collection between), through no write barrier: young, a minor
/// collection reads it whole, so no slot of it need be noted (each noted
/// before, a grown table's every entry a slot in the store buffer).
fn rebuild<K: Key>(t: &TableObj, cap: usize) {
    let used = t.used.get() as usize;
    let old = t.entries.get();
    let es: Array<Word> = crate::obj::array_made((0..ENTRY_WORDS * cap).map(|i| {
        if i < ENTRY_WORDS * used {
            crate::array_ref(old, int_lit(i as i64))
        } else {
            Word(HeapWord::boolean(false))
        }
    }));
    t.entries.set(es);
    bump(t);
    reindex::<K>(t, false);
}

/// `t`'s index made anew if a collection may have moved its keys.
#[inline]
fn fresh<K: Key>(t: &TableObj) {
    let stamp = t.stamp.get();
    if stamp != UNSTAMPED && stamp != moves() {
        reindex::<K>(t, true);
    }
}

fn bump(t: &TableObj) {
    t.version.set(t.version.get() + 1);
}

/// Where `key` is in `t`: `Ok((entry, slot))`, or `Err(slot)`; and its
/// hash. Allocates nothing.
fn find<K: Key>(t: &TableObj, key: HeapWord) -> (Result<(usize, usize), usize>, u32) {
    fresh::<K>(t);
    let h = key_hash::<K>(key);
    let idx = t.index.get();
    let cells = idx.cells();
    let n = cells.len();
    let mut s = h as usize & (n - 1);
    loop {
        let x = cells[s].get();
        if x == 0 {
            return (Err(s), h);
        }
        let i = slot_entry(x);
        if slot_hash(x) == h && K::same(t.entry(i, KEY), key) {
            return (Ok((i, s)), h);
        }
        s = (s + 1) & (n - 1);
    }
}

/// `make-mapping`.
pub fn make_mapping<'t, K: Key + 't, V: Trace<Stored = HeapWord> + 't>(
    _: IdentityOf<K>,
) -> MappingAt<'t, K, V> {
    let es: Array<Word> = crate::obj::array_made(std::iter::repeat_n(
        Word(HeapWord::boolean(false)),
        ENTRY_WORDS * FIRST_CAPACITY,
    ));
    let idx = index_made(2 * FIRST_CAPACITY);
    let t: &'t TableObj = crate::obj::space::put(TableObj {
        header: kayak_jit::layout::header(
            kayak_layout::kind("eqtable"),
            TableObj::FIELDS,
            0,
            false,
            true,
        ),
        stamp: Slot::new(if K::MOVES { moves() } else { UNSTAMPED }),
        count: Slot::new(0),
        entries: Slot::new(es),
        keys: Slot::new(K::CODE),
        tags: Slot::new(false),
        plan_bytes: Slot::new(0),
        index: Slot::new(idx),
        used: Slot::new(0),
        version: Slot::new(0),
        ordered: Slot::new(false),
        last_key: Slot::new(Word(HeapWord::boolean(false))),
        last_entry: Slot::new(0),
        last_version: Slot::new(-1),
        trailer: kayak_jit::layout::trailer(TableObj::FIELDS),
    });
    // Hashed by address: a collection between its index's making and here
    // leaves no entry to rehash.
    if K::MOVES {
        t.stamp.set(moves());
    }
    MappingAt(t, PhantomData)
}

/// `mapping-ref`: the value of `k`, or `none` if it has none.
pub fn mapping_ref<K: Key, V: Trace<Stored = HeapWord>>(
    t: MappingAt<'_, K, V>,
    k: K,
    none: V,
) -> V {
    match find::<K>(t.0, k.store()).0 {
        Ok((i, _)) => V::load(t.0.entry(i, VALUE)),
        Err(_) => none,
    }
}

/// `mapping-has?`.
pub fn mapping_has_p<K: Key, V: Trace<Stored = HeapWord>>(t: MappingAt<'_, K, V>, k: K) -> bool {
    find::<K>(t.0, k.store()).0.is_ok()
}

/// `mapping-set!`: a new key's entry after the last, the entries made
/// twice the room when full; a grown table looked in again, as its
/// growing may have collected.
pub fn mapping_set_x<K: Key, V: Trace<Stored = HeapWord>>(t: MappingAt<'_, K, V>, k: K, v: V) {
    let t = t.0;
    loop {
        let (found, h) = find::<K>(t, k.store());
        if let Ok((i, _)) = found {
            t.put(i, VALUE, v.store());
            return;
        }
        let (cap, used, n) = (t.capacity(), t.used.get() as usize, t.count.get() as usize);
        if used == cap {
            rebuild::<K>(t, if 2 * n <= cap { cap } else { 2 * cap });
            continue;
        }
        t.put(used, KEY, k.store());
        t.put(used, VALUE, v.store());
        t.put(used, HASH, HeapWord::fixnum(i64::from(h)));
        index_entry(t.index.get(), h, used);
        t.used.set(used as i64 + 1);
        t.count.set(n as i64 + 1);
        bump(t);
        return;
    }
}

/// `mapping-delete!`: the last entry moved to its place, so the entries
/// stay dense.
pub fn mapping_delete_x<K: Key, V: Trace<Stored = HeapWord>>(t: MappingAt<'_, K, V>, k: K) {
    let t = t.0;
    let (Ok((i, s)), _) = find::<K>(t, k.store()) else {
        return;
    };
    let idx = t.index.get();
    unindex(idx, s);
    let used = t.used.get() as usize;
    t.count.set(t.count.get() - 1);
    bump(t);
    let last = used - 1;
    if i != last {
        let (key, value, h) = (
            t.entry(last, KEY),
            t.entry(last, VALUE),
            t.entry(last, HASH),
        );
        let hh = h.small().expect("a kept hash") as u32;
        // The slot naming the last entry now names `i`.
        let cells = idx.cells();
        let n = cells.len();
        let mut s = hh as usize & (n - 1);
        while cells[s].get() != slot_word(hh, last) {
            s = (s + 1) & (n - 1);
        }
        cells[s].set(slot_word(hh, i));
        t.put(i, KEY, key);
        t.put(i, VALUE, value);
        t.put(i, HASH, h);
    }
    let f = HeapWord::boolean(false);
    t.put(last, KEY, f);
    t.put(last, VALUE, f);
    t.put(last, HASH, f);
    t.used.set(last as i64);
}

/// `mapping-count`.
pub fn mapping_count<K: Key, V>(t: MappingAt<'_, K, V>) -> Int {
    int_lit(t.0.count.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_address() {
        let a = crate::heap_new(1i64);
        let b = crate::heap_new(1i64);
        let t: Mapping<crate::Ref<i64>, i64> = make_mapping(identity_of());
        mapping_set_x(t, a, 10);
        mapping_set_x(t, b, 20);
        mapping_set_x(t, a, 30);
        assert_eq!(mapping_ref(t, a, 0) + mapping_ref(t, b, 0), 50);
        mapping_delete_x(t, b);
        assert!(mapping_has_p(t, a) && !mapping_has_p(t, b));
    }

    /// Many keys, past its first room, each found; some deleted; across
    /// collections, which move the keys and so its hashes. The keys held in
    /// a heap array, which a collection updates as they move.
    #[test]
    fn many_across_collections() {
        let n = 500i64;
        let keys: Array<crate::Ref<i64>> = crate::make_array(int_lit(n), crate::heap_new(0i64));
        for i in 0..n {
            crate::array_set_x(keys, int_lit(i), crate::heap_new(i));
        }
        let key = |i: i64| crate::array_ref(keys, int_lit(i));
        let t: Mapping<crate::Ref<i64>, i64> = make_mapping(identity_of());
        for i in 0..n {
            mapping_set_x(t, key(i), i);
        }
        kayak_heap::collect::collect();
        for i in 0..n {
            assert_eq!(mapping_ref(t, key(i), -1), i);
        }
        for i in (0..n).step_by(3) {
            mapping_delete_x(t, key(i));
        }
        kayak_heap::collect::collect();
        for i in 0..n {
            let want = if i % 3 == 0 { -1 } else { i };
            assert_eq!(mapping_ref(t, key(i), -1), want);
        }
        assert_eq!(crate::int_to_i64(mapping_count(t)), 333);
    }

    /// Keys by value (C756): `i64`s, many, a third deleted, across a
    /// collection; and `int`s, a bignum among them, two words alike in value
    /// one key.
    #[test]
    fn by_value() {
        let t: Mapping<i64, i64> = make_mapping(identity_of());
        for i in 0..1000i64 {
            mapping_set_x(t, i * 7919, i);
        }
        for i in (0..1000i64).step_by(3) {
            mapping_delete_x(t, i * 7919);
        }
        kayak_heap::collect::collect();
        for i in 0..1000i64 {
            let want = if i % 3 == 0 { -1 } else { i };
            assert_eq!(mapping_ref(t, i * 7919, -1), want);
        }
        assert_eq!(crate::int_to_i64(mapping_count(t)), 666);
        let u: Mapping<Int, i64> = make_mapping(identity_of());
        let big = crate::int_text("123456789012345678901234567890");
        mapping_set_x(u, int_lit(5), 1);
        mapping_set_x(u, big, 2);
        mapping_set_x(u, crate::int_text("123456789012345678901234567890"), 3);
        assert_eq!(mapping_ref(u, big, 0) + mapping_ref(u, int_lit(5), 0), 4);
        assert_eq!(crate::int_to_i64(mapping_count(u)), 2);
    }
}

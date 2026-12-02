//! FX-26's mappings keyed by identity, `(mapping k v r)` (Fixpt's fx26.md,
//! "Mappings", `eqtable` until Fixpt's 4b4da4fc; C194, C634): keys whose
//! identity is their address, mutable objects alone, a reference (`&Cell`),
//! an array (a slice of `Cell`s) or an I-cell, none of which is copied where
//! a `Value` boxes it (`value::other` boxes the pointer). A mapping is a map
//! from a key's address to its entry; its type carries the keys' lifetime,
//! so that rustc refuses a mapping that outlives a `letrena` whose objects
//! key it. No operation iterates, so the order of addresses is never seen:
//! answers are the same on every run, and Fixpt's. A pair's identity waits
//! (TODO §36): a list seen as a union might be rebuilt.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::marker::PhantomData;

use crate::array::Array;
use crate::process::ICellBox;
use crate::{Int, int_lit};

/// What has identity: a mutable object, by its address.
pub trait Identity: Copy {
    fn address(self) -> usize;
}

impl<T> Identity for &Cell<T> {
    fn address(self) -> usize {
        std::ptr::from_ref(self) as usize
    }
}

/// A ref, a handle of a cell (C478): its cell's address.
impl<T: crate::Trace> Identity for &crate::Slot<T> {
    fn address(self) -> usize {
        std::ptr::from_ref(self) as usize
    }
}

/// A ref (C498): its word, its box's address tagged.
impl<T: crate::Trace> Identity for crate::RefAt<'_, T> {
    fn address(self) -> usize {
        self.word().raw()
    }
}

impl<T: crate::Trace> Identity for Array<T> {
    fn address(self) -> usize {
        self.addr()
    }
}

impl<T> Identity for &ICellBox<T> {
    fn address(self) -> usize {
        std::ptr::from_ref(self) as usize
    }
}

/// `(identity k)`: how a mapping compares keys `k`, made only by
/// `(identity-of k)`; here by identity alone, a mutable object (C634).
pub struct IdentityOf<K>(PhantomData<K>);

impl<K> Clone for IdentityOf<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for IdentityOf<K> {}

/// `(identity-of k)`, `k` rustc's, a mutable object compared by identity.
pub fn identity_of<K: Identity>() -> IdentityOf<K> {
    IdentityOf(PhantomData)
}

/// `flush` (Fixpt's 3d3fb596, kayak's request; C634): every I-cell write
/// of the task's seen by every task. Here a write is seen once made.
pub fn flush() {}

/// An address's hash: the address itself, its low bits (alignment) mixed
/// in; fixed, so no run differs from another.
#[derive(Default)]
pub struct AddressHasher(u64);

impl Hasher for AddressHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(*b);
        }
    }
    fn write_usize(&mut self, n: usize) {
        self.0 = (n as u64) ^ ((n as u64) >> 7);
    }
}

/// A mapping: each key's address to the key and its value.
// Aligned to a word, so a heap object may hold its address (C508).
#[repr(align(8))]
pub struct MappingBox<K, V> {
    entries: RefCell<HashMap<usize, (K, V), BuildHasherDefault<AddressHasher>>>,
}

/// `(mapping k v r)`, as long as its keys live, `'t`.
pub type MappingAt<'t, K, V> = &'t MappingBox<K, V>;
/// One whose keys live as long as the heap.
pub type Mapping<K, V> = MappingAt<'static, K, V>;

/// `make-mapping`.
pub fn make_mapping<'t, K: Identity + 't, V: Copy + 't>(_: IdentityOf<K>) -> MappingAt<'t, K, V> {
    // Scanned by its entries (C511): its keys and values roots, so that a
    // key, found by its address, never moves.
    crate::leak_scanned(MappingBox {
        entries: RefCell::new(HashMap::default()),
    })
}

impl<K, V> crate::obj::roots::Scanned for MappingBox<K, V> {
    fn scanned(&self, f: &mut dyn FnMut(usize)) {
        let entries = self
            .entries
            .try_borrow()
            .unwrap_or_else(|_| crate::fail("a collection while a mapping is changed"));
        for e in entries.values() {
            crate::obj::roots::words_of_val(e, f);
        }
    }
}

/// `mapping-ref`: the value of `k`, or `none` if it has none.
pub fn mapping_ref<K: Identity, V: Copy>(t: MappingAt<'_, K, V>, k: K, none: V) -> V {
    t.entries
        .borrow()
        .get(&k.address())
        .map_or(none, |(_, v)| *v)
}

/// `mapping-has?`.
pub fn mapping_has_p<K: Identity, V: Copy>(t: MappingAt<'_, K, V>, k: K) -> bool {
    t.entries.borrow().contains_key(&k.address())
}

/// `mapping-set!`.
pub fn mapping_set_x<K: Identity, V: Copy>(t: MappingAt<'_, K, V>, k: K, v: V) {
    t.entries.borrow_mut().insert(k.address(), (k, v));
}

/// `mapping-delete!`.
pub fn mapping_delete_x<K: Identity, V: Copy>(t: MappingAt<'_, K, V>, k: K) {
    t.entries.borrow_mut().remove(&k.address());
}

/// `mapping-count`.
pub fn mapping_count<K: Identity, V: Copy>(t: MappingAt<'_, K, V>) -> Int {
    int_lit(t.entries.borrow().len() as i64)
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
}

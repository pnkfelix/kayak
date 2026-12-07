#![allow(unsafe_code)]
//! A module maker's instance (C753): the values its module makes as the
//! maker is called (C433), an object of the heap's own format — a header,
//! a field of one Fixpt word for each value, a trailer, no suffix — put in
//! the heap's space (`obj::space::put`), as a native closure is (C501).
//!
//! It was a block of its own (`alloc`'s, `Box::leak`ed), each of its values
//! a `Cell<Option<T>>` held as itself: kept while a word reached it, its
//! words read whole by every minor collection, freed only once no
//! collection reached it (kc's cold build of macros-300: 303 instances,
//! one an expansion, 880 KB, scanned by each of its 113 minors). In the
//! heap, an instance no longer reached is a young object's garbage; what it
//! holds is traced by its layout, and its one store of each value goes
//! through the write barrier (`Slot::set`).
//!
//! A value not yet made holds `UNBOUND` (Fixpt's, a global's before its
//! definition runs), which no program's value is: read so, a failure.

use crate::obj::HeapWord;
use crate::trace::{Slot, Trace};

/// One of an instance's values: unset until the maker makes it.
#[repr(transparent)]
pub struct StateSlot<T: Trace<Stored = HeapWord>>(Slot<T>);

impl<T: Trace<Stored = HeapWord>> StateSlot<T> {
    /// Not yet made.
    #[inline(always)]
    pub fn unset() -> Self {
        StateSlot(Slot::of_stored(HeapWord::UNBOUND))
    }

    /// Its value, made.
    #[inline(always)]
    pub fn get(&self) -> T {
        if self.0.stored().raw() == HeapWord::UNBOUND.raw() {
            unset_read()
        }
        self.0.get()
    }

    /// Its value, if made (a trace's).
    #[inline(always)]
    pub fn made(&self) -> Option<T> {
        (self.0.stored().raw() != HeapWord::UNBOUND.raw()).then(|| self.0.get())
    }

    /// Made: written through the write barrier.
    #[inline(always)]
    pub fn set(&self, v: T) {
        self.0.set(v)
    }
}

#[cold]
fn unset_read() -> ! {
    crate::fail("a module maker's value read before it was made")
}

/// An instance: its header, its values (`V`, the maker's, each a
/// `StateSlot`, so of whole words), its trailer; no suffix. Read as its
/// values are (`Deref`).
#[repr(C)]
pub struct StateObj<V> {
    header: u64,
    values: V,
    trailer: u64,
}

impl<V> StateObj<V> {
    /// Its values' count: each a word.
    const N: usize = {
        assert!(
            std::mem::size_of::<V>().is_multiple_of(8),
            "a module maker's values not whole words"
        );
        std::mem::size_of::<V>() / 8
    };
    /// From its start to its suffix's, where its word points.
    const TO_SUFFIX: usize = std::mem::offset_of!(StateObj<V>, trailer) + 8;

    /// An instance of `values` (each unset), put in the heap's space.
    #[inline]
    pub fn put<'a>(values: V) -> &'a StateObj<V>
    where
        V: 'a,
    {
        crate::stats::note::<StateObj<V>>(std::mem::size_of::<StateObj<V>>());
        crate::obj::space::put(StateObj {
            header: kayak_jit::layout::header(
                kayak_jit::layout::KIND_BLOBLET,
                Self::N + 1,
                0,
                false,
                true,
            ),
            values,
            trailer: kayak_jit::layout::trailer(Self::N + 1),
        })
    }

    /// The word to it: what a heap object holds of it, which a collection
    /// follows and moves.
    #[inline(always)]
    pub fn word(&self) -> HeapWord {
        HeapWord::object_at(
            std::ptr::from_ref(self)
                .cast::<u64>()
                .wrapping_byte_add(Self::TO_SUFFIX),
        )
    }

    /// The instance a word is to (`word`'s, as every `Trace::load` takes
    /// the word it was given as `store` made it).
    #[inline(always)]
    pub fn of_word<'a>(w: HeapWord) -> &'a StateObj<V> {
        // SAFETY: a word `word` made, of an instance in the heap's space,
        // kept while a word reaches it, its type the one asked.
        unsafe {
            &*w.object_ptr()
                .wrapping_byte_sub(Self::TO_SUFFIX)
                .cast::<StateObj<V>>()
        }
    }
}

impl<V> std::ops::Deref for StateObj<V> {
    type Target = V;
    #[inline(always)]
    fn deref(&self) -> &V {
        &self.values
    }
}

/// Its values traced (a census's, the typed tracer's).
impl<V: crate::Visit> crate::Visit for StateObj<V> {
    fn visit<'a>(&'a self, t: &mut crate::Tracer<'a>) {
        self.values.visit(t);
    }
}

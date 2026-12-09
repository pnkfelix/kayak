//! FX-26's `letrena`: a region whose data lives while its body runs and is
//! freed, all at once, when the body ends. In Rust, a value of the region's
//! type (one the emitter writes for each `letrena`, `Region0<'r>`) holding
//! an [`Arena`] for each type the region holds, borrowed for `'r`: the
//! borrow checker keeps anything made in it from outliving it, as FX-26's
//! checker keeps the region out of the body's type.
//!
//! In safe Rust: an arena holds one type, in chunks of `OnceCell`s, each
//! chunk twice the last, hung on a `OnceCell` of the one before; a chunk
//! past [`BLOCK`] cells in blocks of that many, each made when first
//! reached (C364), so that the chunk's unused part is not made, as a chunk
//! made whole was: a third of a compile's memory, written and never used.
//! Nothing
//! is ever taken out of a `OnceCell`, so a value's reference is good for
//! as long as the arena is borrowed. KFX's values are `Copy`, so no
//! destructor is ever wanted.

use crate::{Cons, ListAt, RefAt};
use std::cell::{Cell, OnceCell};

/// The first chunk's cells; each chunk after has twice the last's.
const FIRST: usize = 16;

/// The most cells a chunk makes at once: a block of a larger chunk.
const BLOCK: usize = FIRST << 8;

/// Chunks enough for any arena memory could hold: the last alone is
/// `FIRST << 47` cells.
const CHUNKS: usize = 48;

/// A block's cells, each filled once.
type Block<T> = Box<[OnceCell<T>]>;

/// A chunk's blocks, each made when first reached.
type Chunk<T> = Box<[OnceCell<Block<T>>]>;

/// A place a program makes (C778, step 3): a space of the heap's, opened
/// as the first object is placed there and closed as the place is
/// dropped (`space_close`: its pages void, given again). A region's one
/// (3b, `HasPlace`). Aligned to a word: a region holding it alone is held
/// by its address as a word (`HeapWord::outside`).
#[repr(align(8))]
pub struct Place {
    /// Its space's number, 0 till it is opened (atomic, so that a
    /// constant's, `ConstPlace`, may be a static's).
    space: std::sync::atomic::AtomicU32,
    /// Whether its space is a region constant's (C781), never closed.
    constant: bool,
}

impl Place {
    /// A place, none of its space taken yet.
    pub const fn new() -> Self {
        Place {
            space: std::sync::atomic::AtomicU32::new(0),
            constant: false,
        }
    }

    /// Its space's number, opened at the first call.
    #[inline]
    pub fn space(&self) -> u32 {
        use std::sync::atomic::Ordering::Relaxed;
        match self.space.load(Relaxed) {
            0 => {
                let n = kayak_heap::space::space_open();
                self.space.store(n, Relaxed);
                n
            }
            n => n,
        }
    }
}

/// A region constant's place (C781, step 3c: `(place-of @c)` as a value),
/// its space the constant's (`space_named`), kept for the run:
/// `kayak_rt::place_of!("q")` for `@q`'s, a `&'static ConstPlace`, given
/// to a procedure poly in a place as a `letrena`'s region is.
pub struct ConstPlace(Place);

impl ConstPlace {
    /// Region constant `name`'s place.
    pub fn named(name: &str) -> Self {
        ConstPlace(Place {
            space: std::sync::atomic::AtomicU32::new(crate::space_named(name)),
            constant: true,
        })
    }
}

impl HasPlace for ConstPlace {
    fn place(&self) -> &Place {
        &self.0
    }
}

/// A constant's place holds nothing of its own to trace: its objects are
/// its space's.
impl crate::Visit for ConstPlace {
    fn visit<'a>(&'a self, _: &mut crate::Tracer<'a>) {}
}

/// Region constant `name`'s place (`ConstPlace`), found once at each place
/// kfx writes it: `kayak_rt::place_of!("q")`.
#[macro_export]
macro_rules! place_of {
    ($name:literal) => {{
        static P: ::std::sync::OnceLock<$crate::ConstPlace> = ::std::sync::OnceLock::new();
        P.get_or_init(|| $crate::ConstPlace::named($name))
    }};
}

impl Default for Place {
    fn default() -> Self {
        Place::new()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let n = *self.space.get_mut();
        if n != 0 && !self.constant {
            kayak_heap::space::space_close(n);
        }
    }
}

/// How an arena keeps a type (C778): of the heap's format, in its place's
/// space (a pair, a reference's cell); else in cells of its own, rooted
/// (a bloblet, a bytevector's words, a datatype's box).
pub trait InPlace {
    const HEAP: bool;
}

impl<T: crate::Trace> InPlace for Cons<'_, T> {
    const HEAP: bool = true;
}

impl<T: crate::Trace> InPlace for crate::RefObj<T> {
    const HEAP: bool = true;
}

impl<Fs> InPlace for crate::obj::Bloblet<Fs> {
    const HEAP: bool = false;
}

impl<Fs, S> InPlace for crate::obj::TBloblet<Fs, S> {
    const HEAP: bool = false;
}

impl InPlace for crate::obj::BytesCells {
    const HEAP: bool = false;
}

impl InPlace for crate::data::DataBox {
    const HEAP: bool = false;
}

/// Values of one type, freed together when the arena is.
pub struct Arena<T> {
    /// Its place (C778): where a type of the heap's format is made.
    place: Place,
    chunks: [OnceCell<Chunk<T>>; CHUNKS],
    used: Cell<usize>,
    /// Its blocks, each a root while the arena lives (`TODO.md` §54's
    /// step 3): what a region holds may be the heap's words. Of no `T`, so
    /// that dropping an arena asks nothing of what it holds.
    rooted: std::cell::RefCell<Vec<crate::obj::roots::Owned>>,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Arena {
            place: Place::new(),
            chunks: std::array::from_fn(|_| OnceCell::new()),
            used: Cell::new(0),
            rooted: std::cell::RefCell::new(Vec::new()),
        }
    }
}

/// The chunk the `i`th value is in, and where in it: chunk `k` holds
/// `FIRST << k` cells, after `FIRST * (2^k - 1)` in the chunks before it,
/// so no walk finds it (the chunk a current one, without a reference into
/// the arena that safe Rust would not let it keep).
#[inline]
fn place(i: usize) -> (usize, usize) {
    let q = i / FIRST + 1;
    let k = (usize::BITS - 1 - q.leading_zeros()) as usize;
    (k, i - FIRST * ((1 << k) - 1))
}

impl<T: InPlace> Arena<T> {
    /// `v`, kept in the arena: in its own place's space, if of the heap's
    /// format (C778); else in the next free cell.
    #[inline]
    pub fn alloc(&self, v: T) -> crate::Handle<'_, T> {
        self.alloc_in(&self.place, v)
    }

    /// `v`, kept in the arena: in `place`'s space, its region's (C778, step
    /// 3b: one space a region), if of the heap's format; else in the next
    /// free cell.
    #[inline]
    pub fn alloc_in<'a>(&'a self, at: &'a Place, v: T) -> crate::Handle<'a, T> {
        if T::HEAP {
            return crate::Handle::made(crate::obj::space::put_in(at.space(), v));
        }
        let i = self.used.get();
        self.used.set(i + 1);
        let (k, at) = place(i);
        let size = FIRST << k;
        let len = size.min(BLOCK);
        let blocks =
            self.chunks[k].get_or_init(|| (0..size / len).map(|_| OnceCell::new()).collect());
        let block = blocks[at / len].get_or_init(|| {
            let b: Block<T> = (0..len).map(|_| OnceCell::new()).collect();
            if let Some(o) = crate::obj::roots::owned_val(&*b) {
                self.rooted.borrow_mut().push(o);
            }
            b
        });
        crate::Handle::made(block[at % len].get_or_init(|| v))
    }
}

/// An arena: each value it holds reached (C492), as a region's, which is
/// a place a closure or a module's state may hold.
impl<T: crate::Visit> crate::Visit for Arena<T> {
    fn visit<'a>(&'a self, t: &mut crate::Tracer<'a>) {
        for chunk in self.chunks.iter().filter_map(OnceCell::get) {
            for block in chunk.iter().filter_map(OnceCell::get) {
                for v in block.iter().filter_map(OnceCell::get) {
                    t.reach(v);
                }
            }
        }
    }
}

/// A bytevector's words in a region (`BytesCells`): plain bytes.
impl crate::Visit for Box<[Cell<u64>]> {
    fn visit<'a>(&'a self, _: &mut crate::Tracer<'a>) {}
    fn visit_size(&self) -> usize {
        self.len() * 8
    }
}

/// A region that holds values of type `T`: its arena for them.
pub trait Holds<T> {
    fn arena(&self) -> &Arena<T>;
}

/// A place (C778, step 3b): the one its region's objects of the heap's
/// format are made in, whatever their types; what `placing-in` names.
pub trait HasPlace {
    fn place(&self) -> &Place;
}

/// `(rcons r x xs)`: a pair made in the region `r`, in its place's space
/// (C781: no arena of the region's needed, so a constant's place, which has
/// none, makes one too).
pub fn rcons<'r, T: crate::Trace, R: HasPlace + ?Sized>(
    r: &'r R,
    car: T,
    cdr: ListAt<'r, T>,
) -> ListAt<'r, T> {
    ListAt::of_pair(crate::Handle::made(crate::obj::space::put_in(
        r.place().space(),
        Cons::new(car, cdr),
    )))
}

/// `(rnew r v)`: a reference made in the region `r`, in its place's space.
pub fn rnew<'r, T: crate::Trace, R: HasPlace + ?Sized>(r: &'r R, v: T) -> RefAt<'r, T> {
    RefAt::of_obj(crate::Handle::made(crate::obj::space::put_in(
        r.place().space(),
        crate::RefObj::new(v),
    )))
}

/// `(placing-in p e)` at a place variable (C778, step 3c): what `f` makes,
/// made in `p`'s space.
#[inline]
pub fn placing_in<P: HasPlace + ?Sized, R>(p: &P, f: impl FnOnce() -> R) -> R {
    crate::placed(p.place().space(), f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{car, cdr, nil, null_p};

    #[derive(Default)]
    struct Region<'r> {
        pairs: Arena<Cons<'r, i64>>,
        cells: Arena<crate::RefObj<i64>>,
        place: Place,
    }

    impl HasPlace for Region<'_> {
        fn place(&self) -> &Place {
            &self.place
        }
    }

    impl<'r> Holds<Cons<'r, i64>> for Region<'r> {
        fn arena(&self) -> &Arena<Cons<'r, i64>> {
            &self.pairs
        }
    }

    impl Holds<crate::RefObj<i64>> for Region<'_> {
        fn arena(&self) -> &Arena<crate::RefObj<i64>> {
            &self.cells
        }
    }

    fn sum(mut xs: ListAt<'_, i64>) -> i64 {
        let mut n = 0;
        while !null_p(xs) {
            n += car(xs);
            xs = cdr(xs);
        }
        n
    }

    #[test]
    fn places_follow_on() {
        let mut want = (0, 0);
        for i in 0..100_000 {
            assert_eq!(place(i), want, "at {i}");
            want.1 += 1;
            if want.1 == FIRST << want.0 {
                want = (want.0 + 1, 0);
            }
        }
    }

    #[test]
    fn many_pairs_and_cells() {
        let region = Region::default();
        let r = &region;
        let mut xs = nil();
        for i in 0..100_000 {
            xs = rcons(r, i, xs);
        }
        let c = rnew(r, 0i64);
        c.set(sum(xs));
        assert_eq!(c.get(), 4_999_950_000);
    }
}

//! FX-26's `letrena`: a region whose data lives while its body runs and is
//! no program's when the body ends. In Rust, a value of the region's type
//! (one the emitter writes for each `letrena`, `Region_R<'r>`) holding the
//! region's [`Place`], borrowed for `'r`: the borrow checker keeps anything
//! made in it from outliving it, as FX-26's checker keeps the region out of
//! the body's type. Since step 3 (C778-C784) what a region makes is in its
//! place's space of the heap's, of Fixpt's format, by the space's bump (its
//! typed arenas of `OnceCell`s, C30-C364, gone).

use crate::{Cons, ListAt, RefAt};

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

/// A place (C778, step 3b): the one its region's objects are made in,
/// whatever their types; what `placing-in` names.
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
    struct Region {
        place: Place,
    }

    impl HasPlace for Region {
        fn place(&self) -> &Place {
            &self.place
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

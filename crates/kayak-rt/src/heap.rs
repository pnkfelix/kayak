//! The heap's data, made by bumping (C43): since C507, in the heap's space
//! (`obj/space.rs`), every object of every type in the thread's page, of
//! Fixpt's layout or a pair, where each type had an arena of its own,
//! found by its `TypeId` at each allocation. Collected since C511
//! (`obj::collect`). The emitter makes heap data so only where every type
//! is `'static`: no `letrena`, no place, no region binder around (else
//! `cons` and `new`, in the space as well since C510).

use crate::{Cons, List, Ref};

/// `v`, in the heap, by bumping.
#[inline]
pub fn heap_alloc<T: 'static + crate::Visit>(v: T) -> crate::Handle<'static, T> {
    crate::stats::note::<T>(std::mem::size_of::<T>());
    #[cfg(feature = "heap-stats")]
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNT: AtomicU64 = AtomicU64::new(0);
        static EVERY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        let every = *EVERY.get_or_init(|| {
            std::env::var("KAYAK_HEAP_MARK")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0)
        });
        let n = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
        if every > 0 && n.is_multiple_of(every) {
            crate::census::mark(n);
        }
        let r = crate::obj::space::put(v);
        crate::census::kept(r);
        crate::Handle::made(r)
    }
    #[cfg(not(feature = "heap-stats"))]
    crate::Handle::made(crate::obj::space::put(v))
}

/// `cons`, in the heap's arena of pairs.
#[inline]
pub fn heap_cons<T: 'static + crate::Trace>(car: T, cdr: List<T>) -> List<T> {
    crate::ListAt::of_pair(heap_alloc(Cons::new(car, cdr)))
}

/// Region constant `name`'s space's number (C765; Fixpt's `(place-of
/// @c)`), found once at each place kfx writes it: `space_named!("db")`.
#[macro_export]
macro_rules! space_named {
    ($name:literal) => {{
        static ID: ::std::sync::OnceLock<u32> = ::std::sync::OnceLock::new();
        *ID.get_or_init(|| $crate::space_named($name))
    }};
}

/// Region constant `name`'s space's number (`space_named!`).
pub fn space_named(name: &str) -> u32 {
    crate::obj::space::space_named(name)
}

/// What `f` makes, made in space `space` (C765): each object it allocates
/// there, never young, so no minor collection copies it. What `placing-in`
/// builds at a region constant's place, its parts made before.
#[inline]
pub fn placed<R>(space: u32, f: impl FnOnce() -> R) -> R {
    let _p = crate::obj::space::placing(space);
    f()
}

/// A sum, as `sum_tagged`'s, made in space `space` with its payload's
/// product (C765).
#[inline]
pub fn placed_sum_tagged<T: 'static + crate::Trace>(
    space: u32,
    tag: &'static crate::SymObj,
    payload: T,
) -> crate::Sum {
    placed(space, move || crate::sum_tagged(tag, payload))
}

/// `cons` at a place's lifetime (C781, step 3c: `placing-in` at a place
/// variable, its list `(acyclic p)`), its pair (and its head's product)
/// made in space `space`; a constant's, `'static`, as `placed_cons`.
#[inline]
pub fn placed_cons_at<'r, T: 'static + crate::Trace>(
    space: u32,
    car: T,
    cdr: crate::ListAt<'r, T>,
) -> crate::ListAt<'r, T> {
    placed(space, move || {
        crate::ListAt::of_pair(crate::space_alloc(crate::Cons::new(car, cdr)))
    })
}

/// `cons`, as `heap_cons`'s, its pair (and its head's product) made in space
/// `space` (C765).
#[inline]
pub fn placed_cons<T: 'static + crate::Trace>(space: u32, car: T, cdr: List<T>) -> List<T> {
    placed(space, move || heap_cons(car, cdr))
}

/// A standard procedure's call that makes mutable data at a region
/// constant (C771): `kayak_rt::In(space_named!("q")).new(v)`, the call's
/// arguments made first, as a call's are, where it allocates placed in
/// the constant's space, never young; else as the procedure itself.
#[derive(Clone, Copy)]
pub struct In(pub u32);

impl In {
    /// `new`: named as the standard procedure is, which kfx writes after
    /// `In(..).`.
    #[inline]
    #[allow(clippy::new_ret_no_self)]
    pub fn new<'r, T: crate::Trace>(self, v: T) -> crate::RefAt<'r, T> {
        placed(self.0, move || crate::new(v))
    }

    #[inline]
    pub fn make_array<T: crate::Trace + 'static>(self, n: crate::Int, v: T) -> crate::Array<T> {
        placed(self.0, move || crate::make_array(n, v))
    }

    #[inline]
    pub fn make_mapping<
        't,
        K: crate::Key + 't,
        V: crate::Trace<Stored = crate::obj::HeapWord> + 't,
    >(
        self,
        k: crate::IdentityOf<K>,
    ) -> crate::MappingAt<'t, K, V> {
        placed(self.0, move || crate::make_mapping(k))
    }

    #[inline]
    pub fn mapping_set_x<K: crate::Key, V: crate::Trace<Stored = crate::obj::HeapWord>>(
        self,
        t: crate::MappingAt<'_, K, V>,
        k: K,
        v: V,
    ) {
        placed(self.0, move || crate::mapping_set_x(t, k, v))
    }
}

/// `new`, in the heap's arena of cells.
#[inline]
pub fn heap_new<T: Copy + 'static + crate::Trace>(v: T) -> Ref<T> {
    crate::RefAt::of_obj(heap_alloc(crate::RefObj::new(v)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_apart() {
        let xs = heap_cons(1i64, heap_cons(2i64, crate::nil()));
        let r = heap_new(7i64);
        let s = heap_new(true);
        let ys = heap_cons(crate::str_lit("a"), crate::nil());
        r.set(8);
        assert_eq!(
            xs.pair().unwrap().car() + xs.pair().unwrap().cdr.pair().unwrap().car(),
            3
        );
        assert_eq!(
            (r.get(), s.get(), ys.pair().unwrap().car().text().as_str()),
            (8, true, "a")
        );
        // A `Vec` of what no root sees, held across allocations.
        let _held = crate::obj::space::NoCollect::new();
        let many: Vec<Ref<i64>> = (0..1000).map(heap_new).collect();
        assert!(many.iter().enumerate().all(|(i, v)| v.get() == i as i64));
    }
}

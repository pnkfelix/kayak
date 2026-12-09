//! kayak-rt's collector, the shared heap's since C540
//! (`kayak_heap::collect`, which was this file): kayak-rt gives it its
//! roots, as it finds them (`obj::roots`: its stacks, scanned
//! conservatively; its kept blocks; its constants; its threads' lists),
//! and is told what it reached of others' and what it did not of its own.
//! The collector's tests, of kayak-rt's types, are kayak-rt's still.

pub(crate) use kayak_heap::collect::*;

/// kayak-rt as the collector's runtime.
pub(crate) struct Rt;

impl Host for Rt {
    fn spill(&self, saved: &mut [usize; 12]) {
        super::roots::spill(saved);
    }
    fn roots(&self, saved: &[usize; 12], from: usize) -> kayak_heap::roots::Gathered {
        super::roots::roots_from(saved, from)
    }
    fn reported(&self, report: Vec<usize>, from: usize, minor: bool) {
        super::roots::reported(report, from, minor);
    }
    fn retire(&self, reached: &dyn Fn(usize) -> bool) {
        super::roots::retire_kept(reached);
    }
    fn kept_extent(&self) -> (usize, usize) {
        super::roots::kept_extent()
    }
}

#[cfg(test)]
mod tests {
    use crate::{Int, List, heap_cons, heap_new, i64_to_int, int_to_i64, nil};

    fn list(n: i64) -> List<Int> {
        (0..n)
            .rev()
            .fold(nil(), |acc, i| heap_cons(i64_to_int(i * 1000), acc))
    }

    trait PipeFirst {
        fn pipe_first(self, i: i64) -> Self;
    }
    /// A list with `i` before it.
    impl PipeFirst for List<Int> {
        fn pipe_first(self, i: i64) -> Self {
            heap_cons(i64_to_int(i), self)
        }
    }

    fn sum(xs: List<Int>) -> i64 {
        let mut s = 0;
        let mut at = xs;
        while let Some(c) = at.pair() {
            s += int_to_i64(c.car());
            at = c.cdr;
        }
        s
    }

    /// Ten lists made together, then promoted by a minor collection,
    /// whose copy (breadth first) lays their cells side by side; the first
    /// alone returned, the rest garbage: a tenth of their pages live (a
    /// fifth, if a stale word keeps one more).
    #[inline(never)]
    fn one_of_ten(n: i64) -> List<Int> {
        let mut ls = [nil(); 10];
        for i in (0..n).rev() {
            for l in &mut ls {
                *l = heap_cons(i64_to_int(i * 1000), *l);
            }
        }
        let ls = std::hint::black_box(ls);
        super::collect_minor();
        std::hint::black_box(ls)[0]
    }

    /// What `placing-in` builds at a region constant's place (C765): pairs
    /// made in its space, each holding a young list made just before, and
    /// garbage between; across a minor collection, which copies the young
    /// lists out (the placed pairs' fields its roots) and moves no placed
    /// pair, and a major one, which keeps them in their space too.
    #[test]
    fn placed_pairs_stay_in_their_space_across_collections() {
        let db = crate::space_named("collect-test");
        let mut kept: List<List<Int>> = nil();
        for i in 0..3000 {
            let young = list(3).pipe_first(i);
            kept = crate::placed_cons(db, young, kept);
            let _ = std::hint::black_box(list(20));
        }
        let kept = std::hint::black_box(kept);
        let check = |kept: List<List<Int>>| {
            let mut at = kept;
            let mut n = 3000;
            while let Some(c) = at.pair() {
                n -= 1;
                assert!(
                    kayak_heap::space::placed_at(std::ptr::from_ref(c.to_ref()).addr()),
                    "a placed pair out of its space"
                );
                assert_eq!(sum(c.car()), n + 3000);
                at = c.cdr;
            }
            assert_eq!(n, 0);
        };
        check(kept);
        super::collect_minor();
        check(std::hint::black_box(kept));
        let _ = std::hint::black_box(list(5_000));
        kayak_heap::collect::collect();
        check(std::hint::black_box(kept));
        super::collect_minor();
        check(std::hint::black_box(kept));
    }

    /// Mutable data made at a region constant (C771, `In`, as kfx writes
    /// `new` and `make-array` at `@q`): a reference and an array in the
    /// constant's space, a large array an ordinary large object; each
    /// written young lists as it is made and after, across minor and major
    /// collections.
    #[test]
    fn placed_mutable_data_holds_young_values_across_collections() {
        let q = crate::In(crate::space_named("collect-test-q"));
        let r = q.new(list(3).pipe_first(-1));
        let a: crate::Array<List<Int>> = q.make_array(i64_to_int(64), nil());
        let big: crate::Array<List<Int>> = q.make_array(i64_to_int(8192), nil());
        let placed = |addr: usize| kayak_heap::space::placed_at(addr);
        assert!(
            placed(std::ptr::from_ref(r.obj()).addr()),
            "a placed reference out of its space"
        );
        assert!(
            placed(std::ptr::from_ref(&a.cells()[0]).addr()),
            "a placed array out of its space"
        );
        assert!(
            !placed(std::ptr::from_ref(&big.cells()[0]).addr()),
            "a large array in a page"
        );
        for round in 0..6 {
            for i in 0..64 {
                crate::array_set_x(a, i64_to_int(i), list(3).pipe_first(i + round));
            }
            crate::array_set_x(big, i64_to_int(8191), list(3).pipe_first(round));
            r.set(list(3).pipe_first(round * 7));
            let _ = std::hint::black_box(list(5_000));
            if round % 3 == 2 {
                kayak_heap::collect::collect();
            } else {
                super::collect_minor();
            }
            for i in 0..64 {
                assert_eq!(sum(crate::array_ref(a, i64_to_int(i))), 3000 + i + round);
            }
            assert_eq!(sum(crate::array_ref(big, i64_to_int(8191))), 3000 + round);
            assert_eq!(sum(r.get()), 3000 + round * 7);
        }
        assert!(
            placed(std::ptr::from_ref(r.obj()).addr()),
            "a placed reference moved"
        );
    }

    /// What a placed array holds young evacuated to its space by a minor
    /// collection (C773): lists stored as it is new (its fields scanned as
    /// what was placed since) and after a collection (its slots noted by
    /// the barrier), each pair of each in the array's space after the next
    /// minor; and so after a major one.
    #[test]
    fn what_a_placed_array_holds_is_evacuated_to_its_space() {
        if !kayak_heap::space::evacuate_to_holder() {
            return;
        }
        let space = crate::space_named("collect-test-evacuate");
        let a: crate::Array<List<Int>> = crate::In(space).make_array(i64_to_int(16), nil());
        // Under stress, a collection may run as a list is made, before it
        // is stored: what it made so far, the stack's alone, goes to the
        // old pages, as any.
        let where_checked = kayak_heap::space::stress() == 0;
        let in_space = |xs: List<Int>| {
            if !where_checked {
                return;
            }
            let mut at = xs;
            while let Some(c) = at.pair() {
                assert_eq!(
                    kayak_heap::space::space_at(std::ptr::from_ref(c.to_ref()).addr()),
                    space,
                    "a pair the placed array holds out of its space"
                );
                at = c.cdr;
            }
        };
        // Made in a frame of its own, then the stack scrubbed: a stale word
        // to a list pins its page, which then turns old in place.
        #[inline(never)]
        fn fill(a: crate::Array<List<Int>>, round: i64) {
            for i in 0..16 {
                crate::array_set_x(a, i64_to_int(i), list(4).pipe_first(i + round));
            }
            let _ = std::hint::black_box(list(2_000));
        }
        for round in 0..3 {
            fill(a, round);
            scrub_stack();
            super::collect_minor();
            for i in 0..16 {
                let xs = crate::array_ref(a, i64_to_int(i));
                assert_eq!(sum(xs), 6000 + i + round);
                in_space(xs);
            }
        }
        kayak_heap::collect::collect();
        for i in 0..16 {
            let xs = crate::array_ref(a, i64_to_int(i));
            assert_eq!(sum(xs), 6000 + i + 2);
            in_space(xs);
        }
    }

    /// A placed table whose values churn (C775, an experiment, ignored): a
    /// tenth of 10,000 slots given new lists each round, 200 rounds, a
    /// minor collection after each, a major one each 20th instead; each
    /// space's occupancy said as the run
    /// ends (`KAYAK_GC_STATS=1`, `--nocapture`), with evacuation to the
    /// holder (`KAYAK_GC_EVACUATE_TO_HOLDER`) and without.
    #[test]
    #[ignore]
    fn a_churning_placed_table() {
        let space = crate::space_named("churn");
        let n = 10_000i64;
        let a: crate::Array<List<Int>> = crate::In(space).make_array(i64_to_int(n), nil());
        #[inline(never)]
        fn round(a: crate::Array<List<Int>>, n: i64, r: i64) {
            let mut x = r.wrapping_mul(2_654_435_761) as u64;
            for _ in 0..n / 10 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let i = (x % n as u64) as i64;
                crate::array_set_x(a, i64_to_int(i), list(5).pipe_first(r));
            }
            let _ = std::hint::black_box(list(3_000));
        }
        // `KAYAK_CHURN_CYCLES=1`: incremental cycles, as kc's majors are,
        // each of 20 rounds, a slice each round.
        let cycles = std::env::var("KAYAK_CHURN_CYCLES").is_ok_and(|v| v == "1");
        for r in 0..200 {
            round(a, n, r);
            scrub_stack();
            if cycles {
                if r % 20 == 0 {
                    kayak_heap::collect::cycle_begin();
                }
                super::collect_minor();
                kayak_heap::collect::cycle_slice();
                if r % 20 == 19 {
                    kayak_heap::collect::cycle_complete();
                }
            } else if r % 20 == 19 {
                kayak_heap::collect::collect();
            } else {
                super::collect_minor();
            }
        }
        let mut kept = 0;
        for i in 0..n {
            kept += i64::from(crate::array_ref(a, i64_to_int(i)).pair().is_some());
        }
        eprintln!("churn: {kept} of {n} slots hold a list");
        kayak_heap::collect::report_stats();
    }

    /// The copy's order, as a mutator sees it (C776, an experiment,
    /// ignored; `--nocapture`): 64 lists of 4,000 cells made a cell of each
    /// in turn, and 16 binary trees of depth 14 made one by one (children
    /// before parents), each walked as made and again after a minor
    /// collection copied them; nanoseconds a cell or node, the least of 7
    /// walks.
    #[test]
    #[ignore]
    fn the_copy_order_walked() {
        use crate::value::{ToValue, Value};
        // `KAYAK_COPY_ORDER_BIG=1`: past a 3990X's 16 MB L3 a complex, lists
        // of 40,000 cells (41 MB) and trees of depth 17 (67 MB).
        let big = std::env::var("KAYAK_COPY_ORDER_BIG").is_ok_and(|v| v == "1");
        const K: i64 = 64;
        let l: i64 = if big { 40_000 } else { 4_000 };
        const T: i64 = 16;
        let d: u32 = if big { 17 } else { 14 };
        #[inline(never)]
        #[allow(non_snake_case)]
        fn lists(L: i64) -> crate::Array<List<Int>> {
            let a: crate::Array<List<Int>> = crate::make_array(i64_to_int(K), nil());
            for j in 0..L {
                for i in 0..K {
                    let xs = crate::array_ref(a, i64_to_int(i));
                    crate::array_set_x(a, i64_to_int(i), heap_cons(i64_to_int(j), xs));
                }
            }
            a
        }
        fn tree(d: u32, n: &mut i64) -> Value {
            if d == 0 {
                *n += 1;
                return n.to_value();
            }
            let l = tree(d - 1, n);
            let r = tree(d - 1, n);
            crate::value::cons(l, r)
        }
        #[inline(never)]
        #[allow(non_snake_case)]
        fn trees(D: u32) -> crate::Array<Value> {
            let a: crate::Array<Value> = crate::make_array(i64_to_int(T), ().to_value());
            let mut n = 0;
            for i in 0..T {
                crate::array_set_x(a, i64_to_int(i), tree(D, &mut n));
            }
            a
        }
        fn walk_tree(v: Value) -> i64 {
            if v.is_pair() {
                walk_tree(crate::value::car(v)) + walk_tree(crate::value::cdr(v))
            } else {
                crate::value::unbox::<i64>(v)
            }
        }
        let time = |f: &dyn Fn() -> i64, per: i64| {
            let mut best = u128::MAX;
            let mut sum = 0;
            for _ in 0..7 {
                let t = std::time::Instant::now();
                sum = std::hint::black_box(f());
                best = best.min(t.elapsed().as_nanos());
            }
            (best as f64 / per as f64, sum)
        };
        let la = lists(l);
        let ta = trees(d);
        let walk_lists = || {
            let mut s = 0;
            for i in 0..K {
                s += sum(crate::array_ref(la, i64_to_int(i)));
            }
            s
        };
        let walk_trees = || {
            let mut s = 0;
            for i in 0..T {
                s += walk_tree(crate::array_ref(ta, i64_to_int(i)));
            }
            s
        };
        let nodes = T * ((1 << (d + 1)) - 1);
        let (l0, s0) = time(&walk_lists, K * l);
        let (t0, u0) = time(&walk_trees, nodes);
        scrub_stack();
        super::collect_minor();
        let (l1, s1) = time(&walk_lists, K * l);
        let (t1, u1) = time(&walk_trees, nodes);
        assert_eq!((s0, u0), (s1, u1));
        eprintln!(
            "copy order: lists {l0:.2} ns a cell as made, {l1:.2} copied; trees {t0:.2} ns a node as made, {t1:.2} copied"
        );
        kayak_heap::collect::report_stats();
    }

    /// Stack words below the caller's frame overwritten: no stale word left
    /// of a callee's to keep its garbage.
    #[inline(never)]
    fn scrub_stack() {
        let words = std::hint::black_box([0u64; 4096]);
        std::hint::black_box(&words);
    }

    /// A quoted datum laid out as rustc builds (C677, `quoted!`): its pairs
    /// statics, held by a young list's car and by the stack across a minor
    /// and a major collection, neither moved nor followed, read whole.
    #[test]
    fn a_static_quoted_list_held_across_collections() {
        let shown = |v: crate::value::Value| {
            let mut out = String::new();
            crate::Show::show(&v, &mut out);
            out
        };
        let q = crate::quoted!(
            r##"(asm-item (x 1 -7) #\x41 #\c #\( #\space #t #f "s \"q\"" |a b| . tail)"##
        );
        let want = shown(q);
        assert_eq!(
            want,
            r##"(asm-item (x 1 -7) #\A #\c #\( #\space #t #f "s \"q\"" |a b| . tail)"##
        );
        let held = crate::heap_cons(q, nil());
        let held = std::hint::black_box(held);
        // Garbage enough that a minor collection runs, then one.
        let _ = std::hint::black_box(list(5_000));
        super::collect_minor();
        kayak_heap::collect::collect();
        let back = std::hint::black_box(held).pair().expect("a pair").car();
        assert_eq!(shown(back), want);
        assert_eq!(shown(q), want);
        // One object for the quote: the same word each time it is made.
        let again = || crate::quoted!("(1 2)");
        assert!(again().word() == again().word());
        assert_eq!(shown(again()), "(1 2)");
    }

    /// A view of bytes (C682, kind `bytes-slice`): a slice of a slice its
    /// first's owner's, held by a young pair across a minor and a full
    /// collection, its owner kept and its bytes read through it; its word
    /// read back as itself.
    #[test]
    fn a_bytes_slice_held_across_collections() {
        let b = crate::world::make_bytevector(i64_to_int(10), 0);
        for i in 0..10 {
            crate::world::bytevector_u8_set_x(b, i64_to_int(i), (i * 3) as u8);
        }
        let s = crate::world::bytes_slice(b, i64_to_int(2), i64_to_int(8));
        let s2 = crate::world::bytes_slice(s, i64_to_int(1), i64_to_int(4));
        assert_eq!(int_to_i64(crate::world::bytes_length(s2)), 3);
        let held = std::hint::black_box(crate::heap_cons(s2, nil()));
        let _ = std::hint::black_box(list(5_000));
        super::collect_minor();
        kayak_heap::collect::collect();
        let back = std::hint::black_box(held).pair().expect("a pair").car();
        let got: Vec<u8> = back.cells().iter().map(std::cell::Cell::get).collect();
        assert_eq!(got, vec![9, 12, 15]);
        let again = crate::BytesAt::of_word(back.word());
        assert_eq!(int_to_i64(crate::world::bytes_length(again)), 3);
        assert!(crate::world::bytes_eq_p(again, back));
        let copy = crate::world::bytes_to_bytevector(again);
        assert_eq!(copy.len(), 3);
        assert_eq!(
            int_to_i64(crate::world::bytes_u16_ref(
                back,
                i64_to_int(0),
                crate::sym_lit!("big")
            )),
            9 * 256 + 12
        );
    }

    #[test]
    fn sparse_pages_evacuated_by_incremental_majors() {
        // The pages the list kept is on a tenth live: a cycle finds them
        // sparse, the next evacuates them (C585), the list whole.
        if !kayak_heap::collect::incremental() {
            return;
        }
        // Under stress, which collects at each allocation and so lays no
        // list out side by side, a few: it checks the list alone there.
        let n = if crate::obj::space::stressed() {
            200
        } else {
            20_000
        };
        let kept = std::hint::black_box(one_of_ten(n));
        scrub_stack();
        let before = kayak_heap::collect::evacuated_pages();
        for _ in 0..2 {
            kayak_heap::collect::cycle_begin();
            kayak_heap::collect::cycle_complete();
        }
        assert!(
            crate::obj::space::stressed() || kayak_heap::collect::evacuated_pages() > before,
            "no page evacuated"
        );
        assert_eq!(sum(std::hint::black_box(kept)), 1000 * (n - 1) * n / 2);
    }

    #[cfg(feature = "unsafe-par")]
    #[test]
    fn a_cycle_given_up_beside_a_shared_par() {
        // A `par` whose branches share what is written runs one on another
        // thread, writing through its own barrier: the maker's cycle under
        // way is given up first (C587), and the list both write kept whole.
        if !kayak_heap::collect::incremental() {
            return;
        }
        let r = heap_new(list(3000));
        let r = std::hint::black_box(r);
        kayak_heap::collect::cycle_begin();
        let began = kayak_heap::collect::cycling();
        let given_up = kayak_heap::collect::abandoned_cycles();
        let ((), ()) = crate::process::par2_shared(
            || {
                let _ = std::hint::black_box(list(2000));
            },
            || r.set(before(1000, r.get())),
        );
        assert!(!kayak_heap::collect::cycling());
        assert!(!began || kayak_heap::collect::abandoned_cycles() > given_up);
        for _ in 0..2 {
            kayak_heap::collect::cycle_begin();
            kayak_heap::collect::cycle_complete();
        }
        assert_eq!(sum(r.get()), 1000 * 2999 * 3000 / 2 + 999 * 1000 / 2);
    }

    #[test]
    fn what_the_stack_holds_kept_the_rest_freed() {
        // Garbage first, then what is kept: a list held by the stack, its
        // cells' cdrs precise words of the heap.
        let _ = std::hint::black_box(list(5000));
        let xs = std::hint::black_box(list(3000));
        let before = super::collections();
        super::collect();
        assert!(super::collections() > before);
        let _ = std::hint::black_box(list(5000));
        super::collect();
        let l = super::last();
        assert!(
            crate::obj::space::stressed() || (l.moved > 0 && l.freed_pages > 0),
            "{l:?}"
        );
        assert_eq!(sum(std::hint::black_box(xs)), 1000 * 2999 * 3000 / 2);
    }

    #[test]
    fn a_list_only_a_box_holds_moved_and_followed() {
        // The box is held by the stack (pinned); its list, by its field
        // alone, a precise word: copied, and the field made to follow.
        let ys = list(4000);
        let r = heap_new(ys);
        let r = std::hint::black_box(r);
        super::collect();
        let l = super::last();
        // Under stress, moved already.
        assert!(
            crate::obj::space::stressed() || (l.moved >= 1000 && l.freed_pages >= 1),
            "{l:?}"
        );
        assert_eq!(sum(r.get()), 1000 * 3999 * 4000 / 2);
    }

    /// Garbage made between collections: less under stress, where each
    /// allocation may collect already.
    fn garbage() -> i64 {
        if crate::obj::space::stressed() {
            100
        } else {
            3000
        }
    }

    fn of_word(w: crate::obj::HeapWord) -> List<Int> {
        crate::obj::ListAt(w, std::marker::PhantomData)
    }

    /// `n` cells of this thread's before `tail`: 0, 1, …, n - 1.
    fn before(n: i64, tail: List<Int>) -> List<Int> {
        (0..n)
            .rev()
            .fold(tail, |acc, i| heap_cons(i64_to_int(i), acc))
    }

    #[test]
    fn a_par_branch_collects_beside_its_maker() {
        // The branch puts cells of its own before its maker's list, which
        // its closure holds, collecting as it goes; the maker collects all
        // the while. After the join, the branch's pages are the maker's.
        let xs = list(2000);
        let w = xs.0;
        let (mine, theirs) = crate::process::par2(
            || {
                for _ in 0..30 {
                    let _ = std::hint::black_box(list(garbage()));
                    super::collect();
                }
                sum(xs)
            },
            move || {
                let mut ys = of_word(w);
                for _ in 0..30 {
                    ys = before(100, ys);
                    let _ = std::hint::black_box(list(garbage()));
                    super::collect();
                }
                ys.0
            },
        );
        assert_eq!(mine, 1000 * 1999 * 2000 / 2);
        for _ in 0..3 {
            let _ = std::hint::black_box(list(garbage()));
            super::collect();
        }
        assert_eq!(
            sum(of_word(theirs)),
            30 * 99 * 100 / 2 + 1000 * 1999 * 2000 / 2
        );
    }

    #[test]
    fn a_minor_collection_reads_the_young_alone() {
        // An old list (a major collection made it so) is neither read nor
        // moved by a minor one: a major one right after reaches its 300
        // cells more than the minor did, and both keep both lists.
        let old = list(300);
        super::collect();
        let old_at = old.0.raw();
        let young = list(300);
        super::collect_minor();
        let minor = super::last().reached;
        assert_eq!(
            old.0.raw(),
            old_at,
            "an old object moved by a minor collection"
        );
        super::collect();
        let major = super::last().reached;
        assert!(
            minor + 300 <= major,
            "a minor collection reached {minor}, a major {major}"
        );
        assert_eq!(sum(old), 1000 * 299 * 300 / 2);
        assert_eq!(sum(young), 1000 * 299 * 300 / 2);
    }

    #[test]
    fn a_young_list_an_old_box_holds_kept_by_a_minor_collection() {
        // A box made old, then given a young list (the barrier notes its
        // slot): a minor collection keeps the list through the slot alone
        // and makes the slot point where the list went. Without the
        // barrier (`Slot::set`'s `remember`), the list's pages are freed.
        let r = heap_new(nil::<Int>());
        super::collect();
        crate::set(r, list(500));
        for _ in 0..3 {
            let _ = std::hint::black_box(list(garbage()));
            super::collect_minor();
        }
        assert_eq!(sum(crate::get(r)), 1000 * 499 * 500 / 2);
    }

    /// A box holding a kept cell (kayak-rt's own memory, whose stores no
    /// barrier sees), made old, the cell then reached by the box alone.
    #[inline(never)]
    fn an_old_box_of_a_kept_cell() -> crate::Ref<&'static std::cell::Cell<List<Int>>> {
        let r = heap_new(crate::leak_collected(std::cell::Cell::new(nil::<Int>())));
        super::collect();
        r
    }

    #[inline(never)]
    fn given_a_young_list(r: crate::Ref<&'static std::cell::Cell<List<Int>>>) {
        crate::get(r).set(list(500));
    }

    #[test]
    fn a_young_list_a_kept_cell_an_old_box_holds_kept_by_a_minor_collection() {
        // A minor collection follows no old object, so a kept object only
        // an old one reaches it takes as a root (C523): else the young
        // list the cell holds, which no barrier noted, freed.
        let r = an_old_box_of_a_kept_cell();
        given_a_young_list(r);
        for _ in 0..3 {
            let _ = std::hint::black_box(list(garbage()));
            super::collect_minor();
        }
        assert_eq!(sum(crate::get(r).get()), 1000 * 499 * 500 / 2);
    }

    fn text_of(n: usize) -> String {
        (0..n).map(|i| if i % 3 == 0 { 'é' } else { 'x' }).collect()
    }

    /// The strings of each length to 40 in a list, which a box alone holds,
    /// made after them, so that no word of the stack reaches the strings'
    /// pages.
    #[inline(never)]
    fn strings_boxed() -> crate::Ref<List<crate::Str>> {
        let xs: List<crate::Str> = (0..40).rev().fold(nil(), |acc, n| {
            heap_cons(crate::leak_string(text_of(n)), acc)
        });
        for _ in 0..4 {
            let _ = std::hint::black_box(list(garbage()));
        }
        heap_new(xs)
    }

    /// Strings of each length, moved by collections, as they were made
    /// (C533: a string's second word, its count, any bits at all, not read
    /// as a trailer).
    #[test]
    fn strings_of_each_length_moved() {
        let r = strings_boxed();
        for _ in 0..3 {
            let _ = std::hint::black_box(list(garbage()));
            super::collect();
        }
        let mut at = crate::get(r);
        for n in 0..40 {
            let c = at.pair().expect("40 strings");
            assert_eq!(c.car().text(), text_of(n));
            at = c.cdr;
        }
    }

    #[test]
    fn large_objects_not_reached_freed() {
        // A large string held by the stack, kept as large garbage is made
        // and freed around it.
        let big = "ab".repeat(3 * crate::obj::space::PAGE_BYTES);
        let held = std::hint::black_box(crate::str_of_parts(&[&big]));
        for i in 0..40 {
            let _ = std::hint::black_box(crate::str_of_parts(&[&big, &i.to_string()]));
            if i % 8 == 0 {
                super::collect();
            }
        }
        super::collect();
        // What is left: the string held, and perhaps one more a stale word
        // pins; with incremental majors (C582) one more again, as another
        // thread's cycle tells what it reaches of this one's by its
        // snapshot's words, stale ones too, which this thread then keeps
        // (kept a cycle longer: never too little, which would be unsafe).
        let pins = if kayak_heap::collect::incremental() {
            3
        } else {
            2
        };
        assert!(
            // Its object's bytes: four a code point (C533).
            crate::obj::space::my_large_bytes() <= pins * (8 * crate::string_words(big.len()) + 64),
            "{} bytes of large objects",
            crate::obj::space::my_large_bytes()
        );
        assert_eq!(std::hint::black_box(held).text(), big);
    }

    #[test]
    fn an_ended_threads_pages_adopted() {
        // A thread makes garbage and a list, which it leaves in an I-cell,
        // and ends: its pages are given to the next thread that collects,
        // which frees those holding nothing and keeps the list.
        let c = crate::process::make_icell::<List<Int>>();
        let (pages, number) = std::thread::spawn(move || {
            for _ in 0..20 {
                let _ = std::hint::black_box(list(garbage()));
            }
            crate::process::icell_put_x(c, list(500));
            (
                crate::obj::space::my_page_words(),
                crate::obj::space::my_number(),
            )
        })
        .join()
        .unwrap();
        assert!(!pages.is_empty());
        for _ in 0..3 {
            let _ = std::hint::black_box(list(garbage()));
            super::collect();
        }
        for p in pages {
            assert_ne!(crate::obj::space::page_owner(p), number);
        }
        assert_eq!(sum(crate::process::icell_get(c)), 1000 * 499 * 500 / 2);
    }

    #[inline(never)]
    fn marks_made(n: i64) -> i64 {
        let key = crate::marks::make_continuation_mark_key::<i64>();
        (0..n)
            .map(|i| crate::marks::with_mark(key, i, || crate::marks::first_mark(key, -1)))
            .sum()
    }

    /// `n` I-cells, each in a box, the boxes in a list: each I-cell held
    /// by a plain word of the heap alone (C508).
    #[inline(never)]
    fn icells_in_boxes(n: i64) -> List<crate::Ref<crate::ICell<i64>>> {
        (0..n).fold(nil(), |acc, i| {
            let c = crate::process::make_icell::<i64>();
            crate::process::icell_put_x(c, i);
            heap_cons(heap_new(c), acc)
        })
    }

    fn icells_sum(mut xs: List<crate::Ref<crate::ICell<i64>>>) -> i64 {
        let mut s = 0;
        while let Some(c) = xs.pair() {
            s += crate::process::icell_get(c.car().get());
            xs = c.cdr;
        }
        s
    }

    #[test]
    fn kept_objects_no_word_reaches_freed() {
        // Marks' values, each kept while its mark is pushed, then reached
        // by no word: freed. I-cells the heap alone holds: kept, as their
        // boxes move.
        let bs = std::hint::black_box(icells_in_boxes(50));
        let before = crate::obj::roots::my_kept();
        assert_eq!(marks_made(300), 299 * 300 / 2);
        for _ in 0..3 {
            let _ = std::hint::black_box(list(garbage()));
            super::collect();
        }
        let after = crate::obj::roots::my_kept();
        assert!(after < before + 10, "{after} kept, {before} before");
        assert!(after + 5 >= before, "{after} kept, {before} before");
        assert_eq!(icells_sum(std::hint::black_box(bs)), 49 * 50 / 2);
    }

    #[inline(never)]
    fn sent(p: crate::Addr<(List<Int>, crate::ICell<List<Int>>)>) -> crate::ICell<List<Int>> {
        let c = crate::process::make_icell();
        crate::process::send(p, (list(300), c));
        c
    }

    #[test]
    fn a_message_wrapped_and_sent_back_kept() {
        // A process puts cells of its own before each list it is sent, and
        // sends it back: the list then this thread's only below another's
        // cells, each side collecting as it goes.
        const ROUNDS: usize = 40;
        let p = crate::process::spawn(|b: crate::Inbox<(List<Int>, crate::ICell<List<Int>>)>| {
            for _ in 0..ROUNDS {
                let (w, c) = crate::process::receive(b);
                let ys = before(100, w);
                let _ = std::hint::black_box(list(garbage()));
                super::collect();
                crate::process::icell_put_x(c, ys);
            }
        });
        for _ in 0..ROUNDS {
            let c = sent(p);
            let _ = std::hint::black_box(list(garbage()));
            super::collect();
            let w = crate::process::icell_get(c);
            let _ = std::hint::black_box(list(garbage()));
            super::collect();
            assert_eq!(sum(w), 99 * 100 / 2 + 1000 * 299 * 300 / 2);
        }
    }
}

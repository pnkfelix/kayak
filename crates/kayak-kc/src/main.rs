//! kc, kayak's compiler from scratch (`docs/research/kc.md`): `kc/main.kfx`'s
//! `main`, run on a big stack. Generated from `kc/` (`scripts/regen.sh
//! --all`); this file is the only hand-written part.

#[allow(warnings, clippy::all)]
#[rustfmt::skip]
mod kc;

use kayak_rt::{int_to_i64, with_big_stack};

/// kayak's own allocator (C370).
#[global_allocator]
static ALLOC: kayak_sys::Alloc = kayak_sys::Alloc;

fn main() {
    // Its database stays in its heap (C752): no major collection before
    // 256 MB, where a cold build of a few hundred forms ran two to free
    // little, and serve's next edits paid a third.
    kayak_rt::set_min_heap(256 << 20);
    kayak_rt::set_args(std::env::args().skip(1).collect());
    // Its programs' code runs on kcrt, whose conventions its checker
    // compares a declared one with (C819).
    kayak_rt::use_kc_conventions();
    // Its programs run in process on a thread of their own (K8 step 1e3).
    kayak_rt::run_native_apart();
    let status = with_big_stack(|| int_to_i64(kc::main()));
    kayak_rt::finish();
    // What the heap was given, by type, with the `heap-stats` feature
    // (as `boot`'s and tier 1's); nothing without it.
    kayak_rt::heap_stats_report();
    std::process::exit(status as i32);
}

//! The collector's pauses, each one, logged (C807, `KAYAK_GC_PAUSES=FILE`):
//! its thread, its start and its end in the run's clock, its kind; written
//! to FILE as the run ends, a line a pause, for `scripts/pauses.py`'s
//! percentiles and minimum mutator utilization (MMU, bounded MMU).
//!
//! A pause is what stops its thread for the collector: a minor or a whole
//! collection, an incremental cycle's start, slice or finish. One inside
//! another (a slice that finishes its cycle, a minor a cycle's start runs)
//! is the outer one's, its kind the larger: the log's pauses never overlap
//! on a thread. Off, a pause costs a thread-local read.
//!
//! The clock is [`now_ns`], which kayak-rt's `clock` is too (C807): what a
//! program says of its own times (kc's requests) lines up with the log.

use std::cell::Cell;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// The kinds, least to greatest: a pause holding several is the greatest's.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
    Minor = 0,
    Slice = 1,
    Begin = 2,
    Finish = 3,
    Major = 4,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Minor => "minor",
            Kind::Slice => "slice",
            Kind::Begin => "begin",
            Kind::Finish => "finish",
            Kind::Major => "major",
        }
    }
}

static START: OnceLock<Instant> = OnceLock::new();

/// Monotonic nanoseconds since the run's clock was first read, by any
/// thread: kayak-rt's `clock` too.
pub fn now_ns() -> i64 {
    START.get_or_init(Instant::now).elapsed().as_nanos() as i64
}

fn path() -> Option<&'static str> {
    static P: OnceLock<Option<String>> = OnceLock::new();
    P.get_or_init(|| {
        std::env::var("KAYAK_GC_PAUSES")
            .ok()
            .filter(|s| !s.is_empty())
    })
    .as_deref()
}

/// Whether pauses are logged.
pub fn on() -> bool {
    path().is_some()
}

/// The log: (thread, start, end, kind).
static LOG: Mutex<Vec<(u32, i64, i64, Kind)>> = Mutex::new(Vec::new());

thread_local! {
    /// This thread's pause under way: how deep, its start, its kind so far.
    static OPEN: Cell<(u32, i64, Kind)> = const { Cell::new((0, 0, Kind::Minor)) };
    static TID: u32 = {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    };
}

/// A pause, logged as it is dropped (when outermost).
pub struct Pause(bool);

/// A pause of `kind` begun now.
#[inline]
pub fn begin(kind: Kind) -> Pause {
    if !on() {
        return Pause(false);
    }
    OPEN.with(|o| {
        let (depth, at, k) = o.get();
        o.set(if depth == 0 {
            (1, now_ns(), kind)
        } else {
            (depth + 1, at, k.max(kind))
        });
    });
    Pause(true)
}

impl Drop for Pause {
    fn drop(&mut self) {
        if !self.0 {
            return;
        }
        OPEN.with(|o| {
            let (depth, at, k) = o.get();
            o.set((depth - 1, at, k));
            if depth == 1 {
                let end = now_ns();
                let t = TID.with(|t| *t);
                LOG.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((t, at, end, k));
            }
        });
    }
}

/// The log written to `KAYAK_GC_PAUSES`'s file, if asked: for a program's
/// driver to call as it ends (`collect::report_stats`).
pub fn write() {
    let Some(p) = path() else { return };
    let log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = String::with_capacity(32 * log.len() + 64);
    s.push_str("# kayak pauses (C807): thread start_ns end_ns kind\n");
    for &(t, a, b, k) in log.iter() {
        s.push_str(&format!("{t} {a} {b} {}\n", k.name()));
    }
    if let Err(e) = std::fs::write(p, s) {
        eprintln!("kayak: KAYAK_GC_PAUSES: {p}: {e}");
    }
}

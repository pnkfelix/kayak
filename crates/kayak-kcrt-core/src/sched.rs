//! `%sched` for kc's code (C544): the operations and their state are
//! kayak-heap's since C575 (`kayak_heap::sched`, one-runtime step 5), one
//! scheduler's for every runtime of Fixpt's heap; here kc's host of them:
//! its heap's room (`heap::words`) and barrier, its operands the stack
//! words its routine's wrapper put them in (x64.kfx's `x64-heap-routine`,
//! read again after room is had), its symbols kcrt's, its standard input
//! and output `stdio`'s, and its prompts' chain on kc's stack, where a
//! failure or a preemption finds the scheduler's prompt.

use kayak_heap::sched::{self, Host, Io};

/// kc's code's: a routine's operands and the block it was given.
struct Kc {
    args: *const u64,
    block: *mut u64,
}

impl Io for Kc {
    fn stdin_ready(&self) -> bool {
        crate::stdio::ready()
    }
    fn read_byte(&self) -> i64 {
        crate::stdio::read_byte()
    }
    fn write_some(&self, fd: i32, bytes: &[u8]) -> std::io::Result<usize> {
        crate::stdio::write_some(fd, bytes)
    }
    fn write_all(&self, fd: i32, bytes: &[u8]) -> i64 {
        crate::stdio::write_all(fd, bytes)
    }
    fn wait_any(&self, until: Option<i64>, input: bool, outs: &[i32]) {
        crate::stdio::wait_any(until, input, outs)
    }
    fn failed(&self, e: &std::io::Error) -> i64 {
        crate::stdio::failed(e)
    }
    fn detail(&self) -> String {
        crate::stdio::detail()
    }
    /// In process, the standard output the values' (`OUTPUT`), so that
    /// they keep their order.
    fn taken(&self, fd: i32, text: &str) -> bool {
        if fd == 1 && crate::here() {
            crate::output_push(text);
            true
        } else {
            false
        }
    }
}

impl Host for Kc {
    /// kc's code is not preempted by `PREEMPT_WANTED` yet (only at its
    /// polls, `preempt_due`), nor raises a task's failure (38).
    fn preempts(&self) -> bool {
        false
    }
    /// A suffix ref's owner counted from the heap's one range's start
    /// (C747), as Fixpt's heap counts from its memory's.
    fn suffix_ref_base(&self) -> Option<u64> {
        kayak_heap::range::base().map(|b| b as u64)
    }
    fn raises_failures(&self) -> bool {
        false
    }
    fn room(&mut self, words: u64) -> Result<u64, String> {
        crate::heap::words(self.block, words)
    }
    fn operand(&self, k: u64) -> u64 {
        super::arg(self.args, k)
    }
    fn before_store(&self, at: u64, new: u64) {
        crate::heap::before_store(at, new)
    }
    fn symbol(&self, name: &str) -> u64 {
        super::kc_intern(super::make_string(name))
    }
    /// This thread's worker (K8 step 3a; 1, the run's first): a put
    /// claims its cell, made full at a flush.
    fn worker(&self) -> u64 {
        sched::this_worker()
    }
    /// The state block, the routine's block's address less its offset,
    /// 688 (x64.kfx's `kc_gc`): what a worker's is made from (K8 step 3).
    fn run_state(&self) -> u64 {
        if self.block.is_null() {
            0
        } else {
            self.block as u64 - BLOCK_AT
        }
    }
    /// The shared space's (K8): I-cells and mailboxes made there.
    fn shared_room(&mut self, words: u64) -> Result<u64, String> {
        Ok(kayak_heap::space::shared_words(words as usize).addr() as u64)
    }
    /// A flush's collections (K8 step 1d3), as room is made: within an
    /// operation of kc's code's (its frames known); none at a run's end,
    /// where no frame of its is live and its form's values are settled.
    fn flush_collections(&mut self, work: &mut dyn FnMut()) -> Result<(), String> {
        if self.block.is_null() {
            return Ok(());
        }
        crate::heap::collecting(self.block, work)
    }
}

/// `%sched`'s operation, its operands the stack words `args` (`n`, `a`,
/// `b`), in kc's heap where it makes something.
pub(crate) fn op(args: *const u64, block: *mut u64) -> Result<u64, String> {
    kayak_heap::roots::runtime_slots(Some(crate::made::roots));
    sched::op(&mut Kc { args, block })
}

pub(crate) use sched::{clock_ns, preempt_done, unit};

/// A run's start: no task but the first, nothing queued; the state's
/// values exact roots of this thread's heap.
pub(crate) fn reset() {
    sched::reset();
    kayak_heap::roots::runtime_slots(Some(crate::made::roots));
}

/// The state block's words (x64.kfx's layout, kcrt's `STATE_WORDS`) and
/// those a worker's own is made from or sets apart: the stack's limit,
/// kc's run's words from 664 (the prompts, the run's base, the heap's next
/// word), the collector's block from 688 (its space, end, stack base,
/// globals' cells' run), the marking word's address, and what a worker
/// calls, `kc_call2`, `%adopt` and `%turn`.
const STATE_WORDS: usize = 156;
const BLOCK_AT: u64 = 688;
const W_STACK_LIMIT: usize = 16 / 8;
const W_RUN: usize = 664 / 8;
const W_RUN_END: usize = 752 / 8;
const W_MARKING: usize = 1216 / 8;
const W_CALL2: usize = 1224 / 8;
const W_ADOPT: usize = 1232 / 8;
const W_TURN: usize = 1240 / 8;
const WORKER_STACK: usize = 64 << 20;
const WORKER_STACK_ROOM: usize = 1 << 20;

/// `#f`'s word, and `#t`'s.
const FALSE: u64 = kayak_layout::value::Value::FALSE.raw();
const TRUE: u64 = kayak_layout::value::Value::TRUE.raw();

/// `%adopt`'s second operand: whether the task is a monitored process's
/// (K8 step 3.6, Fixpt's 4372677f), its failure relayed back.
fn monitored(m: bool) -> u64 {
    if m { TRUE } else { FALSE }
}

/// `kc_call2`: procedure `p` of kc's code called on `a` and `b` on state
/// `state`, the heap as the state keeps it between calls.
type Call2 = unsafe extern "C" fn(u64, u64, u64, u64, *const u64) -> u64;

/// A worker's state block, made from the first worker's (`template`, kc's
/// code's): its code's distance, fuel and routines the same; its stack's
/// limit this thread's; its run's words, its heap's (none yet, so its first
/// object asks for room, lent from this thread's pages) and its marking
/// word's, its own; the globals' cells no roots of its collections, which
/// are the first worker's.
fn worker_state(template: u64) -> &'static mut [u64] {
    // SAFETY: the first worker's state block, alive for the run, read whole.
    let from = unsafe { std::slice::from_raw_parts(template as *const u64, STATE_WORDS) };
    let s: &'static mut [u64] = Vec::leak(from.to_vec());
    let here = 0u8;
    s[W_STACK_LIMIT] =
        (&here as *const u8 as usize).saturating_sub(WORKER_STACK - WORKER_STACK_ROOM) as u64;
    for w in &mut s[W_RUN..W_RUN_END] {
        *w = 0;
    }
    s[W_MARKING] = 0;
    s
}

/// A worker's loop past the first (K8 step 3): each task placed on it
/// adopted (`%adopt`, forked by its own scheduler), then turns (`%turn`)
/// till nothing is left to run; idle till the next.
fn worker_loop(n: u64) -> ! {
    reset();
    let mut state: Option<&'static mut [u64]> = None;
    let mut seen = 0;
    loop {
        let next = sched::worker_next(n, seen);
        seen = sched::events();
        let s = match (next, state.as_mut()) {
            (Some((template, _, _)), None) => state.insert(worker_state(template)),
            (_, Some(s)) => s,
            (None, None) => continue,
        };
        let (adopt, turn) = (s[W_ADOPT], s[W_TURN]);
        if s[W_CALL2] == 0 || adopt == 0 || turn == 0 {
            super::failed("kc: a process placed on a worker, and no scheduler to run it");
        }
        // SAFETY: `kc_call2`, kc's code's, its address `kc_gc_init` kept.
        let call2: Call2 = unsafe { std::mem::transmute::<usize, Call2>(s[W_CALL2] as usize) };
        let at = s.as_ptr();
        match next {
            // SAFETY: kc's code's procedures, on this worker's state block.
            Some((_, task, m)) => unsafe { call2(adopt, task, monitored(m), 0, at) },
            // I-cells made full or messages delivered by another worker
            // since this one idled, its waiters to look at (K8 steps 3.3,
            // 3.4), or its earliest deadline due: a turn looks and fires
            // (`timers_wait`).
            // SAFETY: as above.
            None => unsafe { call2(turn, 0, 0, 0, at) },
        };
        // Turns till nothing is left to run, and its claims made full: a
        // turn flushes first (`%turn`'s deadlines, `timers_wait`), so one
        // more after a task's last write, before the worker idles (FX-26:
        // a flush before a worker waits). Under the cycle a flush's
        // collections move every write (K8 step 1e2), so few suffice.
        // A flush that delivered messages or made cells full (`events`
        // moved) made progress: a round of two processes' exchange on this
        // worker may take one (K8 step 3.4).
        let mut flushes = 0;
        let mut told = sched::events();
        while sched::worker_has_work() || sched::worker_has_claims() {
            let now_told = sched::events();
            flushes = if sched::worker_has_work() || now_told != told {
                0
            } else {
                flushes + 1
            };
            told = now_told;
            if flushes > 64 {
                super::failed("kc: a worker's writes not made visible after 64 flushes");
            }
            // One placed on it since, adopted (K8 step 3.4): it may be
            // behind a process that never ends.
            if let Some((task, m)) = sched::worker_arrival(n) {
                // SAFETY: as above.
                unsafe { call2(adopt, task, monitored(m), 0, at) };
            }
            sched::worker_turning(n);
            // SAFETY: as above.
            unsafe { call2(turn, 0, 0, 0, at) };
        }
    }
}

/// The run's end (K8 step 3): every worker idle, what was placed run.
pub fn run_ended() {
    sched::run_ended()
}

/// The run's workers past the first (K8 step 3a, `KAYAK_WORKERS`): each a
/// thread of a built program's stack, its roots exact
/// (`roots::Exact`), its heap and `%sched` its own; each runs what is
/// placed on it (step 3). Once per process. A count the collector cannot
/// serve (`sched::workers_refused`) ends the process, said.
pub fn start_workers() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        if let Some(why) = sched::workers_refused() {
            eprintln!("{why}");
            std::process::exit(2);
        }
        // A worker's idle wait with I/O parked polls as the first's does
        // (K8 step 3.5), its doorbell among the descriptors.
        sched::poller_set(crate::stdio::wait_any);
        for n in 2..=sched::workers() {
            std::thread::Builder::new()
                .name(format!("kc-worker-{n}"))
                .stack_size(WORKER_STACK)
                .spawn(move || {
                    kayak_heap::collect::set_thread_host(&kayak_heap::roots::Exact);
                    sched::worker_started(n);
                    worker_loop(n)
                })
                .expect("a worker's thread");
        }
    });
}

/// Each write parked written (`kayak_heap::sched::drained`), by kc's stdio.
pub(crate) fn drained(fd: Option<i32>) {
    let io = Kc {
        args: std::ptr::null(),
        block: std::ptr::null_mut(),
    };
    sched::drained(&io, fd)
}

/// A run's end, FX-26's form's end: a flush (`kayak_heap::sched::flush`).
pub(crate) fn flushed() {
    let mut h = Kc {
        args: std::ptr::null(),
        block: std::ptr::null_mut(),
    };
    // No collection runs here (`flush_collections`), the one failure.
    let _ = sched::flush(&mut h);
}

/// The current task failed (`kayak_heap::sched::task_failed`): the
/// scheduler's prompt looked for on kc's stack.
pub(crate) fn task_failed(message: &str, state: *const u64) -> Option<u64> {
    sched::task_failed(message, |tag| prompted(tag, state))
}

/// At a poll whose slice is spent (`kayak_heap::sched::preempt_due`).
pub(crate) fn preempt_due(state: *const u64) -> u64 {
    sched::preempt_due(clock_ns(), &|tag| prompted(tag, state))
}

/// The innermost record of a prompt of `tag` on kc's stack, if any: its
/// prompts' chain, from the state block's word 664, each record its tag at
/// 8 (x64.kfx's `x64-emit-prompt`; `R_TAG`).
fn prompted(tag: u64, state: *const u64) -> Option<u64> {
    if state.is_null() {
        return None;
    }
    // SAFETY: the state kc's code runs on, given by its shim, its word 664
    // the innermost prompt's record or 0.
    let mut r = unsafe { *state.add(664 / 8) };
    while r != 0 {
        if super::word(r + super::R_TAG) == tag {
            return Some(r);
        }
        r = super::word(r + super::R_PREV);
    }
    None
}

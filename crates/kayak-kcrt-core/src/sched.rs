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
    kayak_heap::roots::runtime_slots(Some(sched::roots));
    sched::op(&mut Kc { args, block })
}

pub(crate) use sched::{clock_ns, preempt_done, unit};

/// A run's start: no task but the first, nothing queued; the state's
/// values exact roots of this thread's heap.
pub(crate) fn reset() {
    sched::reset();
    kayak_heap::roots::runtime_slots(Some(sched::roots));
}

/// The run's workers past the first (K8 step 3a, `KAYAK_WORKERS`): each a
/// thread of a built program's stack, its roots exact
/// (`roots::Exact`), its heap and `%sched` its own; idle till given work
/// (step 3b). Once per process. A count the collector cannot serve
/// (`sched::workers_refused`) ends the process, said.
pub fn start_workers() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        if let Some(why) = sched::workers_refused() {
            eprintln!("{why}");
            std::process::exit(2);
        }
        for n in 2..=sched::workers() {
            std::thread::Builder::new()
                .name(format!("kc-worker-{n}"))
                .stack_size(64 << 20)
                .spawn(move || {
                    kayak_heap::collect::set_thread_host(&kayak_heap::roots::Exact);
                    sched::worker_main(n)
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

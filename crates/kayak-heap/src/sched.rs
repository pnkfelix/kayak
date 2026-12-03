//! `%sched` (C544; moved here, C575, one-runtime step 5): what FX-26's
//! processes and `par` need of a runtime, as Fixpt's runtime has it
//! (`fixpt_runtime::sched`, ported). The scheduler itself is FX-26,
//! `fx26:processes.fx`, compiled with the program: a task is a thunk run
//! under the scheduler's prompt, which waits by capturing the rest of
//! itself (a one-shot continuation) and aborting. Here is only what the
//! tasks share: the run queue, the I-cells' and mailboxes' waiters,
//! timers, the tasks cancelled, monitored groups, and messages copied.
//!
//! Over any runtime whose heap is Fixpt's words at their addresses, its
//! [`Host`]: kc's native code's (kcrt-core) first; the cells machine's and
//! the engine's next, by a syscall (`docs/research/one-runtime.md`, step
//! 5). The state is Rust's, a thread's, each value it holds (a task's
//! thunk, a waker, a handler, the prompt's tag) a word the collector takes
//! as an exact root (`roots`; kc's host registers them,
//! `crate::roots::runtime_slots`; a guest's has them as words) and rewrites
//! where its object moves. What is in the heap is Fixpt's: an I-cell (kind
//! `icell`, its fields whether it is full, its value, its waiters) and a
//! mailbox (kind `mailbox`, its messages oldest first then newest first,
//! its waiter), each a bloblet with a trailer, their lists pairs.
//!
//! Each operation that makes something in the heap takes its room first,
//! all it needs at once, before it changes any state, and reads its
//! operands after, as the host has them then (a collection may have moved
//! them); the state is never borrowed across that.

// Ported from Fixpt (C544; one port since C577, the cells machine's and
// the engine's too; scripts/fixpt-drift.py):
// fixpt-source: crates/fixpt-runtime/src/sched.rs@4372677

use std::cell::RefCell;
use std::collections::VecDeque;

use kayak_layout as layout;
use layout::value::Value;

const TAG_MASK: u64 = layout::TAG_MASK;
const TAG_PAIR: u64 = layout::tag("pair");
const TAG_BLOBLET: u64 = layout::tag("bloblet");
const TAG_HEADER: u64 = layout::tag("header");
const TAG_TRAILER: u64 = layout::tag("trailer");
const KIND_STRING: u64 = layout::kind("string") as u64;
const KIND_BLOBLET: u64 = layout::kind("bloblet") as u64;
const KIND_SUM: u64 = layout::kind("sum") as u64;
const KIND_PRODUCT: u64 = layout::kind("product") as u64;
const KIND_BIGNUM: u64 = layout::kind("bignum") as u64;

/// What a runtime's standard input and output are to the scheduler: its
/// readiness, its reads and writes, how long to wait for them, and a
/// failure's words.
pub trait Io {
    /// Whether a read of the standard input would not wait.
    fn stdin_ready(&self) -> bool;
    /// A byte of the standard input, `-1` at its end, or a failure's number.
    fn read_byte(&self) -> i64;
    /// As much of `bytes` as `fd` takes without waiting.
    fn write_some(&self, fd: i32, bytes: &[u8]) -> std::io::Result<usize>;
    /// `bytes` written to `fd` whole, waiting as it must: 0 or a failure's
    /// number.
    fn write_all(&self, fd: i32, bytes: &[u8]) -> i64;
    /// Until the deadline (the clock's), the input is ready (if `input`),
    /// or one of `outs` is writable, whichever is first.
    fn wait_any(&self, until: Option<i64>, input: bool, outs: &[i32]);
    /// A failure's number, of an error.
    fn failed(&self, e: &std::io::Error) -> i64;
    /// The last failure's words.
    fn detail(&self) -> String;
    /// Text written to `fd` taken by the runtime itself, if it takes it
    /// (kc's in process: the standard output its values' too, in order).
    fn taken(&self, fd: i32, text: &str) -> bool;
    /// Programs run beside this one (C298; Heist's F6), where the runtime
    /// has them: whether process `p` has output to take; whether it has
    /// ended, its output all read; whether any has news (its number, or
    /// -1); and a wait until one has news, the input is ready (if
    /// `input`) or the deadline (-1: none) comes.
    fn process_output_ready(&self, _p: i64) -> Result<bool, String> {
        Err(NO_PROCESSES.to_string())
    }
    fn process_ended(&self, _p: i64) -> Result<bool, String> {
        Err(NO_PROCESSES.to_string())
    }
    fn process_news(&self) -> Result<i64, String> {
        Err(NO_PROCESSES.to_string())
    }
    fn process_wait(&self, _until: i64, _input: bool) {}
    /// The clock the program's deadlines are of, in nanoseconds
    /// (`clock_ns`; kayak-rt's `world::clock` for a guest of it).
    fn now(&self) -> i64 {
        clock_ns()
    }
}

const NO_PROCESSES: &str = "kc: not yet: a task that waits for a process";

/// A runtime the operations run in: room in its heap, its operands, its
/// barrier and its symbols.
pub trait Host: Io {
    /// Room of `words` words, its first's address; a collection may move
    /// the operands, which `operand` then gives as they are.
    fn room(&mut self, words: u64) -> Result<u64, String>;
    /// Operand `k`: 0 the operation's number, 1 `a`, 2 `b`.
    fn operand(&self, k: u64) -> u64;
    /// Slot `at` about to be given `new`: the heap's barrier, before the
    /// store (C579).
    fn before_store(&self, at: u64, new: u64);
    /// The symbol named `name`.
    fn symbol(&self, name: &str) -> u64;
    /// Whether the runtime's code is preempted by its slices
    /// (`PREEMPT_WANTED`, 31): kc's is not yet.
    fn preempts(&self) -> bool {
        true
    }
    /// Whether a task's failure is raised by FX-26 code (`TASK_FAILED`, 38),
    /// and its group's prompt on the runtime's stack then: kc's, not yet.
    fn raises_failures(&self) -> bool {
        true
    }
    /// A region entered (`REAP_ENTER`, 16), its number as the runtime has
    /// one; unit where a place is nothing at run time (kc's).
    fn region_enter(&mut self) -> u64 {
        unit()
    }
    /// The scheduler's `preempt` set (26): what the runtime makes once to
    /// call it at a poll (the cells machine's trampoline).
    fn preempt_set(&mut self) {}
    /// The address a suffix ref's owner is counted from, in words, where
    /// the runtime makes them (the cells machine's heap's base); none, kc.
    fn suffix_ref_base(&self) -> Option<u64> {
        None
    }
    /// The worker this runs on, which a put claims its I-cell for (K8,
    /// `docs/research/k8-threads.md`, "Claimed at the put"); 0 where a
    /// put fills its cell at once, a runtime of one heap and no buffer
    /// (the engine's, the cells machine's).
    fn worker(&self) -> u64 {
        0
    }
    /// The state block kc's code runs on, its address (K8 step 3): what a
    /// worker's own is made from, to run a process placed on it; 0 for a
    /// host whose code no worker runs, which places none.
    fn run_state(&self) -> u64 {
        0
    }
    /// Room of `words` words in the shared space (K8: an I-cell's, a
    /// mailbox's), its first's address; no collection runs. The heap's own
    /// room where the runtime has no shared space.
    fn shared_room(&mut self, words: u64) -> Result<u64, String> {
        self.room(words)
    }
    /// `work`, collections a flush forces (K8 step 1d3), run as the
    /// runtime runs a collection where it makes room: its frames known.
    /// None where the runtime has no shared space, or none may run here.
    fn flush_collections(&mut self, work: &mut dyn FnMut()) -> Result<(), String> {
        let _ = work;
        Ok(())
    }
}

std::thread_local! {
    /// What a host's value's address is from the memory it is in: 0 where
    /// its values are their words' addresses (kc's, the cells machine's);
    /// the heap's array's address less its values' base where they are
    /// offsets into it (the engine's, its `vbase` 0). Set for a guest's
    /// operation (`guest_op`), 0 else.
    static OFFSET: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The host's heap's word at `addr`, in its values' terms.
fn word(addr: u64) -> u64 {
    raw_word(addr.wrapping_add(OFFSET.get()))
}

fn set(addr: u64, w: u64) {
    raw_set(addr.wrapping_add(OFFSET.get()), w)
}

#[allow(unsafe_code)]
fn raw_word(addr: u64) -> u64 {
    // SAFETY: an address the host's heap has an object's word at (or the
    // state's own slot, or a guest's exchange), which lives as long as the
    // run or the call.
    unsafe { *(addr as *const u64) }
}

#[allow(unsafe_code)]
fn raw_set(addr: u64, w: u64) {
    // SAFETY: as `raw_word`: a word live and writable, the heap's, the
    // state's slot or a guest's exchange.
    unsafe { *(addr as *mut u64) = w }
}

/// A bloblet's header: the word before its suffix, or, before that, a
/// trailer saying how far back the header is.
fn header(v: u64) -> u64 {
    let p = v - TAG_BLOBLET;
    let w = word(p - 8);
    if w & TAG_MASK == TAG_TRAILER {
        word(p - 8 - 8 * (w >> 3))
    } else {
        w
    }
}

fn kind(v: u64) -> u64 {
    (header(v) >> 3) & 0xff
}

fn pair(v: u64) -> (u64, u64) {
    (word(v - TAG_PAIR), word(v - TAG_PAIR + 8))
}

fn null() -> u64 {
    Value::NULL.raw()
}

fn boolean(b: bool) -> u64 {
    if b {
        Value::TRUE.raw()
    } else {
        Value::FALSE.raw()
    }
}

fn fixnum(n: i64) -> u64 {
    (n << 3) as u64
}

/// A string's code points.
fn string_points(v: u64) -> Vec<u32> {
    let p = v - TAG_BLOBLET;
    let n = word(p) as usize;
    (0..n)
        .map(|i| (word(p + 8 + 8 * (i as u64 / 2)) >> (32 * (i as u64 % 2))) as u32)
        .collect()
}

/// A string of `text` made in room `r`.
fn string_made(r: &mut Room, text: &str) -> u64 {
    let ps: Vec<u32> = text.chars().map(|c| c as u32).collect();
    let mut ws = vec![0; crate::text::string_words(ps.len())];
    crate::text::fill_string(&ps, &mut ws);
    let at = r.take(ws.len() as u64);
    for (k, &w) in ws.iter().enumerate() {
        set(at + 8 * k as u64, w);
    }
    at + 8 + TAG_BLOBLET
}

const KIND_ICELL: u64 = kayak_layout::kind("icell") as u64;
const KIND_MAILBOX: u64 = kayak_layout::kind("mailbox") as u64;
const KIND_BYTEVECTOR: u64 = kayak_layout::kind("bytevector") as u64;
const KIND_FLAT_ARRAY: u64 = kayak_layout::kind("flat-array") as u64;

/// An I-cell's fields, and a mailbox's, by Fixpt's numbering: field `k`
/// the word `k` before the value's suffix (field 1 the trailer).
const ICELL_FULL: u64 = 2;
const ICELL_VALUE: u64 = 3;
// Field 4, its waiters, Fixpt's, left empty: kayak keeps them in the
// state (`Sched::icell_waiters`, K8).
const MB_FRONT: u64 = 2;
const MB_BACK: u64 = 3;
const MB_WAITER: u64 = 4;

/// kc's own operation, past Fixpt's: `(make-icell)`, an I-cell, empty
/// (Fixpt's is a primitive of its own, `%fx26-make-icell`).
pub const MAKE_ICELL: i64 = 100;
/// And `(clock)`: nanoseconds since the run began (Fixpt's `clock_ns`).
pub const CLOCK: i64 = 101;
/// And `(sleep-until t)`: until the clock reaches `t`; unit.
pub const SLEEP_UNTIL: i64 = 102;
/// And the standard input and output (C546, `stdio`): `(read-byte)`, a
/// byte, `-1` at the end, or a failure's number; `(write-out s)`,
/// `(write-err s)`, 0 or a failure's number; a failure's words, a string.
pub const READ_BYTE: i64 = 103;
pub const WRITE_OUT: i64 = 104;
pub const WRITE_ERR: i64 = 105;
pub const IO_DETAIL: i64 = 106;
/// And `(flush)` (FX-26's, Fixpt's 3d3fb596): this worker's writes made
/// visible to every worker, each I-cell it claimed full (K8: its value
/// moved into the shared space, once there is one). Unit.
pub const FLUSH: i64 = 107;
/// And an I-cell's put as kc makes it (C637): its claim and its value, as
/// `icell-put!`'s (14), and whether it claimed it; a writer that did not
/// fails in its task (kc's `error`), where 14's failure ends the run.
pub const PUT_CLAIMED: i64 = 108;
/// And a global's value as its definition stores it, one of a type that
/// may cross (K8 step 3.3, the checker's `(%shared NAME)`): past one
/// worker, promoted into the shared space (`promoted`), so that a process
/// on another reads it there; else, or if it could not move, as it is.
pub const SHARED: i64 = 109;
/// What a read or write given an I-cell answers when it would block
/// (C547): parked, the I-cell filled with its answer once the descriptor
/// is ready, which its task waits for (`icell-get`).
const PARKED: i64 = -100;

/// A write parked (C547): its descriptor, its bytes, how many written,
/// and the I-cell its answer goes to.
struct Pending {
    fd: i32,
    bytes: Vec<u8>,
    at: usize,
    cell: u64,
}

const FIXNUM_MAX: i64 = layout::value::FIXNUM_MAX;
const FIXNUM_MIN: i64 = layout::value::FIXNUM_MIN;

/// An `int` operand, a fixnum or a bignum, as an `i64`, or "expected an
/// i64" past one.
fn i64_of(v: u64) -> Result<i64, String> {
    if v & TAG_MASK == 0 {
        return Ok((v as i64) >> 3);
    }
    if is_kind(v, KIND_BIGNUM) {
        let p = v - TAG_BLOBLET;
        let n = crate::num::bignum_count(word(p + 8));
        let suffix: Vec<u64> = (0..2 + n as u64).map(|k| word(p + 8 * k)).collect();
        if let Some(x) = crate::num::of_suffix(&suffix).to_i64() {
            return Ok(x);
        }
    }
    Err("expected an i64".to_string())
}

/// `n` as an `int`: a fixnum, or past one a bignum in the host's heap.
fn int_made(h: &mut dyn Host, n: i64) -> Result<u64, String> {
    if (FIXNUM_MIN..=FIXNUM_MAX).contains(&n) {
        return Ok(fixnum(n));
    }
    let ws = crate::num::bignum_words(&crate::num::Wide::of_i64(n));
    let at = Room::get(h, ws.len() as u64)?.0;
    for (k, &w) in ws.iter().enumerate() {
        set(at + 8 * k as u64, w);
    }
    Ok(at + 8 + TAG_BLOBLET)
}

pub fn unit() -> u64 {
    Value::UNIT.raw()
}

fn falsity() -> u64 {
    boolean(false)
}

#[derive(Default)]
struct Sched {
    /// Tasks to run, oldest first.
    queue: VecDeque<u64>,
    /// The scheduler's prompt tag, once made; 0 before.
    tag: u64,
    /// Waker run when the clock reaches the time (`clock_ns`), in the
    /// order they were set.
    timers: Vec<(i64, u64)>,
    cancelled: Vec<i64>,
    /// The scheduler's `preempt`; 0 if none.
    preempt: u64,
    /// Tasks stopped at a poll, oldest first.
    parked: Vec<u64>,
    running: i64,
    /// Each task of a monitored group, and its group.
    groups: Vec<(i64, i64)>,
    /// Each group's handler.
    monitors: Vec<(i64, u64)>,
    /// Each `race` branch's group, and the group it is inside.
    parents: Vec<(i64, i64)>,
    /// Each task that waits, and how it stops waiting.
    waiting: Vec<(i64, u64)>,
    /// Which tasks live (task 0, the first, always).
    live: Vec<bool>,
    current: usize,
    /// Each task's quiet count (how deep it is in what may not be
    /// preempted) and, bit 7, its grace (Fixpt's `Regions::quiet`).
    quiet: Vec<u8>,
    /// Words copied into messages.
    copied: i64,
    /// A failure caught (`task_failed`): its message, and its group's
    /// handler, for the scheduler to call (`TAKE_FAILURE`).
    failure: Option<(String, u64)>,
    /// Wakers run once a read of the standard input would not wait,
    /// newest first (Fixpt's `STDIN_WAITERS`).
    stdin_waiters: Vec<u64>,
    /// Reads parked, oldest first: each I-cell given the next byte (C547).
    reads: VecDeque<u64>,
    /// Writes parked, oldest first, each descriptor's in order.
    writes: Vec<Pending>,
    /// Wakers waiting for a process's output, and for its end, each
    /// `(p, waker)`, newest first; and those waiting for any process's
    /// news (C298).
    output: Vec<(i64, u64)>,
    exit: Vec<(i64, u64)>,
    news: Vec<u64>,
    /// Each task waiting for an I-cell, `(cell, waker)`, in the order they
    /// began to wait (K8: kept here, not in the cell, which will be in the
    /// shared space and hold nothing of a worker's heap but its value).
    icell_waiters: Vec<(u64, u64)>,
    /// The I-cells this worker claimed and has not made full (K8's
    /// buffer: a flush makes them full, and so does an operation once a
    /// collection has moved each write made before it began, K8 step
    /// 1d1), each with the collection count (`space::epoch`) at its put.
    claimed: Vec<(u64, u64)>,
    /// The holder of a value being promoted (`promoted`), a pair of the
    /// shared space, or 0.
    promoting: u64,
    /// Past one worker (K8 step 3.4): each message sent and not yet
    /// delivered, `(mailbox, message)`, the message copied into this
    /// worker's heap, oldest first; the next flush promotes them all and
    /// delivers each (`outbox_delivered`).
    outbox: Vec<(u64, u64)>,
    /// Past one worker: each task waiting for a message, `(mailbox,
    /// waker)`, kept here, as an I-cell's are, not in the mailbox, which
    /// another worker's sender writes.
    mail_waiters: Vec<(u64, u64)>,
    /// On the worker that spawned them (K8 step 3.6): each placed
    /// monitored process's handler, by its relay's number, kept here till
    /// its failure is relayed back (`TAKE_RELAYED`) or its group ends
    /// (`Pool::released`).
    relays: Vec<(u64, u64)>,
    /// On the worker that adopted them: each monitored group whose
    /// handler relays its failure (Fixpt's `%adopt`), and its relay's
    /// worker and number.
    relaying: Vec<(i64, Relay)>,
}

/// A placed monitored process's relay (K8 step 3.6): the worker that
/// spawned it, where its handler is, and its number there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Relay {
    worker: u64,
    id: u64,
}

impl Sched {
    /// Each word of the heap it holds, by its slot's address.
    fn slots(&self, f: &mut dyn FnMut(usize)) {
        let (a, b) = self.queue.as_slices();
        for w in a.iter().chain(b) {
            f(std::ptr::from_ref(w).addr());
        }
        for w in [&self.tag, &self.preempt] {
            f(std::ptr::from_ref(w).addr());
        }
        for (_, w) in &self.timers {
            f(std::ptr::from_ref(w).addr());
        }
        for w in &self.parked {
            f(std::ptr::from_ref(w).addr());
        }
        for (_, w) in &self.monitors {
            f(std::ptr::from_ref(w).addr());
        }
        for (_, w) in &self.waiting {
            f(std::ptr::from_ref(w).addr());
        }
        if let Some((_, h)) = &self.failure {
            f(std::ptr::from_ref(h).addr());
        }
        for w in &self.stdin_waiters {
            f(std::ptr::from_ref(w).addr());
        }
        let (a, b) = self.reads.as_slices();
        for w in a.iter().chain(b) {
            f(std::ptr::from_ref(w).addr());
        }
        for p in &self.writes {
            f(std::ptr::from_ref(&p.cell).addr());
        }
        for (_, w) in self.output.iter().chain(&self.exit) {
            f(std::ptr::from_ref(w).addr());
        }
        for w in &self.news {
            f(std::ptr::from_ref(w).addr());
        }
        for (c, w) in &self.icell_waiters {
            f(std::ptr::from_ref(c).addr());
            f(std::ptr::from_ref(w).addr());
        }
        for (c, _) in &self.claimed {
            f(std::ptr::from_ref(c).addr());
        }
        f(std::ptr::from_ref(&self.promoting).addr());
        for (m, v) in self.outbox.iter().chain(&self.mail_waiters) {
            f(std::ptr::from_ref(m).addr());
            f(std::ptr::from_ref(v).addr());
        }
        for (_, w) in &self.relays {
            f(std::ptr::from_ref(w).addr());
        }
    }

    fn task_live(&self, t: i64) -> bool {
        t == 0 || (t > 0 && self.live.get(t as usize).copied().unwrap_or(false))
    }

    fn quiet_mut(&mut self) -> &mut u8 {
        let t = self.current;
        if self.quiet.len() <= t {
            self.quiet.resize(t + 1, 0);
        }
        &mut self.quiet[t]
    }

    fn quiet_enter(&mut self) {
        let q = self.quiet_mut();
        *q = (*q & 0x80) | ((*q & 0x7f) + 1).min(0x7f);
    }

    /// Out of what may not be preempted; out of the last, a grace begins.
    fn quiet_leave(&mut self) {
        let q = self.quiet_mut();
        let d = (*q & 0x7f).saturating_sub(1);
        *q = d | if d == 0 { 0x80 } else { *q & 0x80 };
    }

    fn task_quiet(&self) -> bool {
        self.quiet.get(self.current).is_some_and(|q| q & 0x7f != 0)
    }

    fn take_grace(&mut self) -> bool {
        let q = self.quiet_mut();
        let g = *q & 0x80 != 0;
        *q &= 0x7f;
        g
    }

    /// Whether the current task would be preempted here (Fixpt's
    /// `wanted`): 0, no; 1, yes; 2, in a task, if the scheduler's prompt is
    /// on its stack, which the host looks for only then. Its grace taken.
    fn wanted_how(&mut self, now: i64) -> u8 {
        if self.task_quiet() || self.take_grace() {
            0
        } else if self.current == 0 {
            let runnable = !self.queue.is_empty()
                || !self.parked.is_empty()
                || self.timers.iter().any(|&(t, _)| t <= now);
            u8::from(runnable && self.running == 0)
        } else if self.tag == 0 {
            0
        } else {
            2
        }
    }

    fn group_of(&self, t: i64) -> Option<i64> {
        self.groups.iter().find(|&&(u, _)| u == t).map(|&(_, g)| g)
    }

    fn forget(&mut self, t: i64) {
        self.cancelled.retain(|&c| c != t);
        self.groups.retain(|&(u, _)| u != t);
        // A relaying group whose last task ended without failing: its
        // handler on the spawner's worker no longer needed (K8 step 3.6).
        if !self.relaying.is_empty() {
            let groups = &self.groups;
            let (done, keep): (Vec<_>, Vec<_>) = self
                .relaying
                .iter()
                .partition(|&&(g, _)| !groups.iter().any(|&(_, h)| h == g));
            if !done.is_empty() {
                self.relaying = keep;
                let mut p = pool();
                p.released.extend(done.into_iter().map(|(_, r)| r));
            }
        }
        self.monitors.retain(|&(u, _)| u != t);
        self.parents.retain(|&(a, b)| a != t && b != t);
        self.waiting.retain(|&(u, _)| u != t);
    }

    /// Task `t` ended, not the first; if it is current, the first is
    /// (Fixpt's `Heap::task_end`).
    fn end(&mut self, t: i64) {
        if t > 0 && self.task_live(t) {
            self.live[t as usize] = false;
            if self.current == t as usize {
                self.current = 0;
            }
            self.forget(t);
        }
    }
}

std::thread_local! {
    static SCHED: RefCell<Sched> = RefCell::new(Sched::default());
}

/// The state's values, the collector's exact roots (registered with the
/// heap at a run's start, `reset`).
fn slots(f: &mut dyn FnMut(usize)) {
    SCHED.with(|s| {
        if let Ok(s) = s.try_borrow() {
            s.slots(f);
        } else {
            panic!("kc: a collection while the scheduler's state is borrowed");
        }
    });
}

/// A run's start: no task but the first, nothing queued (Fixpt's
/// `sched::reset`); the state's values roots of this thread's heap.
pub fn reset() {
    SCHED.with(|s| *s.borrow_mut() = Sched::default());
}

/// Each word of the heap the state holds, by its slot's address: for a
/// host whose collector takes them as exact roots (kc's registers them,
/// `crate::roots::runtime_slots`). A guest's collector, which cannot take
/// a Rust address, has them as words (`root_words`) and gives them back
/// moved (`root_words_set`), in the same order, nothing run between.
pub fn roots(f: &mut dyn FnMut(usize)) {
    slots(f)
}

pub fn root_words() -> Vec<u64> {
    let mut ws = Vec::new();
    slots(&mut |a| ws.push(raw_word(a as u64)));
    ws
}

pub fn root_words_set(ws: &[u64]) {
    let mut k = 0;
    slots(&mut |a| {
        if let Some(&w) = ws.get(k) {
            raw_set(a as u64, w);
        }
        k += 1;
    });
}

fn with<R>(f: impl FnOnce(&mut Sched) -> R) -> R {
    SCHED.with(|s| f(&mut s.borrow_mut()))
}

// ------------------------------------------------------------- workers (K8)

/// `KAYAK_WORKERS` (K8 step 3a): the workers a run has, each a thread with
/// its own heap and `%sched` state; 1 by default, Fixpt's turns exactly.
pub fn workers() -> u64 {
    static N: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("KAYAK_WORKERS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(1)
            .max(1)
    })
}

/// Why `workers()` cannot be had, if it cannot: past one, the collector
/// must move every write a flush makes visible, which the `mark` and
/// `copy` majors do not (K8 step 1e2).
pub fn workers_refused() -> Option<String> {
    (workers() > 1 && !crate::collect::incremental()).then(|| {
        format!(
            "kayak: KAYAK_WORKERS={} needs the incremental cycle; KAYAK_GC_MAJOR={} moves no old object a write reaches",
            workers(),
            std::env::var("KAYAK_GC_MAJOR").unwrap_or_default()
        )
    })
}

std::thread_local! {
    /// This thread's worker's number, from 1 (the run's first thread's).
    static WORKER: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

/// This thread's worker's number.
pub fn this_worker() -> u64 {
    WORKER.get()
}

/// The workers but the first, each idle or busy, and what is placed on
/// them (K8 step 3): each arrival, the worker it is for and the task, a
/// copy in the shared space; the state block a worker's is made from (the
/// first worker's, kc's code's); the next worker a spawn is placed on; and
/// how many were placed and adopted, said at the run's end in the test
/// mode.
struct Pool {
    /// The workers past the first started and idle now.
    idle: u64,
    arrivals: Vec<(u64, u64, Option<Relay>)>,
    template: u64,
    next: u64,
    placed: u64,
    adopted: u64,
    /// How many times a worker made I-cells full (K8 step 3.2): a waiter
    /// on another worker looks again at each.
    events: u64,
    /// Each idle worker's last look at its waiters (K8 step 3.3), by its
    /// number less 2: the `events` it had seen before it looked, or
    /// `NO_WAITERS`. A worker idle with an event unlooked at may still run
    /// a waiter, so is not yet quiet.
    looked: Vec<u64>,
    /// Each idle worker's having a deadline (K8 step 3.4), by its number
    /// less 2: it wakes at its earliest, so it is not quiet.
    timed: Vec<bool>,
    /// Each busy worker's having only parked tasks to run, none queued,
    /// no deadline due, nothing to flush (K8 step 3.4), by its number less
    /// 2: one spinning, as a process that never ends spins. The run may
    /// end with it so, as at one worker, whose end runs no parked task.
    spinning: Vec<bool>,
    /// The doorbells of the threads in a poll now (K8 step 3.5): rung at
    /// each change, as the condition variable is notified, so that a
    /// thread waiting for descriptors or a deadline wakes for the pool's
    /// news too.
    bells: Vec<i32>,
    /// Failures relayed (K8 step 3.6, `RELAY`), each to the worker that
    /// spawned its process, for its scheduler to take (`TAKE_RELAYED`):
    /// the relay and the message. Something to wait for there: a
    /// supervisor waiting for its `on-fail` message, nothing runnable,
    /// is not deadlocked (Fixpt's `docs/fx26.md`).
    relayed: Vec<(Relay, String)>,
    /// Relays whose group ended without failing, their handlers to drop.
    released: Vec<Relay>,
    /// The last relay's number.
    relays: u64,
}

/// An idle worker's `looked` when it has no waiter to look at.
const NO_WAITERS: u64 = u64::MAX;

impl Pool {
    /// Whether every worker but the first is idle, nothing placed on one
    /// still to take, each having looked at its waiters since the last
    /// I-cells made full: nothing more can run on them.
    fn quiet(&self) -> bool {
        self.idle == workers() - 1
            && self.arrivals.is_empty()
            && self
                .looked
                .iter()
                .all(|&l| l == NO_WAITERS || l == self.events)
            && !self.timed.iter().any(|&t| t)
    }

    /// Whether the run may end (K8 step 3.4): every worker but the first
    /// quiet (`quiet`), or busy only spinning (`spinning`).
    fn ended(&self) -> bool {
        let spinning = self.spinning.iter().filter(|&&b| b).count() as u64;
        self.idle + spinning == workers() - 1
            && self.arrivals.is_empty()
            && self
                .looked
                .iter()
                .all(|&l| l == NO_WAITERS || l == self.events)
            && !self.timed.iter().any(|&t| t)
    }
}

static POOL: std::sync::Mutex<Pool> = std::sync::Mutex::new(Pool {
    idle: 0,
    arrivals: Vec::new(),
    template: 0,
    next: 0,
    placed: 0,
    adopted: 0,
    events: 0,
    looked: Vec::new(),
    timed: Vec::new(),
    spinning: Vec::new(),
    bells: Vec::new(),
    relayed: Vec::new(),
    released: Vec::new(),
    relays: 0,
});
static POOL_CHANGED: std::sync::Condvar = std::sync::Condvar::new();

fn pool() -> std::sync::MutexGuard<'static, Pool> {
    POOL.lock().unwrap_or_else(|e| e.into_inner())
}

/// The pool changed: every thread waiting on its condition variable woken,
/// and every one in a poll (its doorbell rung, `Pool::bells`).
#[allow(unsafe_code)]
fn changed(p: &Pool) {
    POOL_CHANGED.notify_all();
    for &fd in &p.bells {
        let one: u64 = 1;
        // SAFETY: an eventfd of a thread in a poll, open for the run; eight
        // bytes written from a live `u64`. A full count (never, at 2^64)
        // would only fail the write, the bell rung already.
        unsafe { libc::write(fd, std::ptr::from_ref(&one).cast(), 8) };
    }
}

std::thread_local! {
    /// This thread's doorbell (K8 step 3.5): an eventfd, made the first
    /// time it is asked for past one worker; -1 before.
    static BELL: std::cell::Cell<i32> = const { std::cell::Cell::new(-1) };
}

/// This thread's doorbell, past one worker, for a poll to watch beside its
/// descriptors (`Pool::bells`): read ready once the pool has changed since
/// the thread joined the poll's bells. None at one worker.
#[allow(unsafe_code)]
pub fn bell() -> Option<i32> {
    if workers() == 1 {
        return None;
    }
    if BELL.get() < 0 {
        // SAFETY: a new eventfd, no pointer given.
        let fd = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
        assert!(fd >= 0, "kayak: no eventfd for a worker's doorbell");
        BELL.set(fd);
    }
    Some(BELL.get())
}

/// This thread's doorbell emptied, after a poll.
#[allow(unsafe_code)]
pub fn bell_drained() {
    let fd = BELL.get();
    if fd >= 0 {
        let mut n: u64 = 0;
        // SAFETY: the thread's own nonblocking eventfd; eight bytes read
        // into a live `u64`; nothing to read fails harmlessly.
        unsafe { libc::read(fd, std::ptr::from_mut(&mut n).cast(), 8) };
    }
}

/// A host's wait: until a deadline, the input ready (if asked), or one of
/// the descriptors writable (`Io::wait_any`).
pub type Poller = fn(Option<i64>, bool, &[i32]);

/// The host's wait for descriptors or a deadline (`Io::wait_any`'s, which
/// watches the thread's doorbell too past one worker), for a worker's
/// idle wait with I/O parked (K8 step 3.5): set by the host that starts
/// workers.
static POLLER: std::sync::OnceLock<Poller> = std::sync::OnceLock::new();

/// The host's poll given (`POLLER`).
pub fn poller_set(f: Poller) {
    let _ = POLLER.set(f);
}

/// `wait` run with this thread's doorbell among the pool's bells (unless
/// the pool already changed since `seen`, the events it had seen, when it
/// is not run): a poll the pool's news ends.
fn polled_with_bell(seen: u64, wait: impl FnOnce()) {
    let Some(b) = bell() else {
        wait();
        return;
    };
    {
        let mut p = pool();
        if p.events != seen {
            return;
        }
        p.bells.push(b);
    }
    wait();
    pool().bells.retain(|&x| x != b);
    bell_drained();
}

/// `KAYAK_PLACE=spread` (K8 step 3, the user's: a test mode first): each
/// process the first worker spawns placed on the next of the others in
/// turn. Else none is placed, each forked where it is spawned.
pub fn place_mode() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("KAYAK_PLACE").is_ok_and(|v| v == "spread"))
}

/// A worker's thread past the first (its host made it, its roots exact):
/// its number noted.
pub fn worker_started(n: u64) {
    WORKER.set(n);
}

std::thread_local! {
    /// The relay of the monitored process this worker is adopting (K8 step
    /// 3.6), for its group's monitor (35) to take as `%adopt` forks it.
    static ADOPTING: std::cell::Cell<Option<Relay>> = const { std::cell::Cell::new(None) };
    /// The relay of the failure just taken (37), for its group's handler
    /// to relay (`RELAY`).
    static FAILED_RELAY: std::cell::Cell<Option<Relay>> = const { std::cell::Cell::new(None) };
}

/// Arrival `i`, taken for adoption: its task, and whether it is a
/// monitored process's (`%adopt`'s second operand), its relay noted for
/// the group `%adopt` makes (`ADOPTING`).
fn arrival_taken(p: &mut Pool, i: usize) -> (u64, bool) {
    let (_, task, relay) = p.arrivals.remove(i);
    p.adopted += 1;
    ADOPTING.set(relay);
    (task, relay.is_some())
}

/// A task placed on worker `n`, taken if there is one, without waiting
/// (K8 step 3.4): a busy worker takes its arrivals between turns, so that
/// one placed behind a process that never ends still runs. With whether
/// it is monitored (K8 step 3.6).
pub fn worker_arrival(n: u64) -> Option<(u64, bool)> {
    let mut p = pool();
    let i = p.arrivals.iter().position(|&(w, _, _)| w == n)?;
    Some(arrival_taken(&mut p, i))
}

std::thread_local! {
    /// What this worker last told the pool of its spinning.
    static SPINNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Worker `n` about to turn (K8 step 3.4): whether it has only parked
/// tasks to run told the pool (`Pool::spinning`), when that changes.
pub fn worker_turning(n: u64) {
    let now = clock_ns();
    let spinning = with(|s| {
        s.queue.is_empty()
            && !s.parked.is_empty()
            && !s.timers.iter().any(|&(t, _)| t <= now)
            && s.claimed.is_empty()
            && s.outbox.is_empty()
    });
    if SPINNING.get() != spinning {
        SPINNING.set(spinning);
        let k = (n - 2) as usize;
        let mut p = pool();
        if p.spinning.len() <= k {
            p.spinning.resize(k + 1, false);
        }
        p.spinning[k] = spinning;
        changed(&p);
    }
}

/// How many times a worker has made I-cells full so far (K8 step 3.3): a
/// worker reads it before it looks at its waiters.
pub fn events() -> u64 {
    pool().events
}

/// What worker `n` is given next, waited for, idle meanwhile: a task placed
/// on it, a copy in the shared space, with the state block its own is made
/// from; or, if it has waiters, I-cells made full since `seen` (the
/// `events` it read before it last looked at them, K8 step 3.3), `None`,
/// for it to look again; or, if it has a deadline (K8 step 3.4), once its
/// earliest is due, `None`, for a turn to fire it; or, with I/O parked (K8
/// step 3.5), once a descriptor is ready or the pool changed, `None`, for
/// a turn to look.
pub fn worker_next(n: u64, seen: u64) -> Option<(u64, u64, bool)> {
    let waiting = with(|s| !s.icell_waiters.is_empty() || !s.mail_waiters.is_empty());
    // Parked reads or writes, or a waiter of the input (K8 step 3.5): the
    // worker polls their descriptors and its doorbell till one is ready,
    // its deadline comes, or the pool changes, then turns (`io_done`).
    let (input, outs) = with(|s| {
        let mut outs: Vec<i32> = s.writes.iter().map(|p| p.fd).collect();
        outs.dedup();
        (!s.reads.is_empty() || !s.stdin_waiters.is_empty(), outs)
    });
    let io = input || !outs.is_empty();
    let earliest = with(|s| s.timers.iter().map(|&(t, _)| t).min());
    let k = (n - 2) as usize;
    let mut p = pool();
    if p.looked.len() <= k {
        p.looked.resize(k + 1, NO_WAITERS);
        p.timed.resize(k + 1, false);
    }
    if SPINNING.get() {
        SPINNING.set(false);
        if let Some(b) = p.spinning.get_mut(k) {
            *b = false;
        }
    }
    p.idle += 1;
    p.looked[k] = if waiting { seen } else { NO_WAITERS };
    p.timed[k] = earliest.is_some() || io;
    changed(&p);
    let woken = |p: &mut Pool| {
        p.idle -= 1;
        p.looked[k] = NO_WAITERS;
        p.timed[k] = false;
    };
    loop {
        if let Some(i) = p.arrivals.iter().position(|&(w, _, _)| w == n) {
            woken(&mut p);
            let (task, monitored) = arrival_taken(&mut p, i);
            return Some((p.template, task, monitored));
        }
        if (waiting && p.events != seen) || p.relayed.iter().any(|(r, _)| r.worker == n) {
            woken(&mut p);
            return None;
        }
        if io && let Some(poll) = POLLER.get() {
            if earliest.is_some_and(|t| t <= clock_ns()) {
                woken(&mut p);
                return None;
            }
            let Some(b) = bell() else {
                unreachable!("past one worker")
            };
            p.bells.push(b);
            drop(p);
            poll(earliest, input, &outs);
            p = pool();
            p.bells.retain(|&x| x != b);
            bell_drained();
            woken(&mut p);
            return None;
        }
        match earliest {
            None => p = POOL_CHANGED.wait(p).unwrap_or_else(|e| e.into_inner()),
            Some(t) => {
                let now = clock_ns();
                if t <= now {
                    woken(&mut p);
                    return None;
                }
                let d = std::time::Duration::from_nanos((t - now) as u64);
                p = POOL_CHANGED
                    .wait_timeout(p, d)
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
        }
    }
}

/// Whether this worker's scheduler has a task to run, queued or parked,
/// or a deadline due (a worker's loop turns till it has none).
pub fn worker_has_work() -> bool {
    let now = clock_ns();
    with(|s| !s.queue.is_empty() || !s.parked.is_empty() || s.timers.iter().any(|&(t, _)| t <= now))
}

/// Whether this worker holds claims a flush has not yet made full (its loop
/// flushes before it idles: FX-26's flush before a worker waits); or
/// messages sent, not yet delivered (K8 step 3.4).
pub fn worker_has_claims() -> bool {
    with(|s| !s.claimed.is_empty() || !s.outbox.is_empty())
}

/// I-cells made full by this worker (K8 step 3.2), or messages it
/// delivered (3.4), told to the others, each waiter of theirs to look
/// again.
fn others_told() {
    if workers() > 1 {
        let mut p = pool();
        p.events += 1;
        changed(&p);
    }
}

/// The waiters of this worker's whose I-cell is full now, or whose
/// mailbox has a message (K8 step 3.4), run (another worker's flush told
/// of it): whether any. Each worker looks at each turn (`timers_wait`),
/// and an idle one at each telling (`worker_next`).
fn full_waiters_woken(h: &dyn Host) -> bool {
    let ws = with(|s| s.icell_waiters.clone());
    let full: Vec<(u64, u64)> = ws.into_iter().filter(|&(c, _)| icell_full(h, c)).collect();
    let ms = with(|s| s.mail_waiters.clone());
    let mail: Vec<(u64, u64)> = ms.into_iter().filter(|&(mb, _)| mail_there(mb)).collect();
    if full.is_empty() && mail.is_empty() {
        return false;
    }
    with(|s| {
        s.icell_waiters.retain(|x| !full.contains(x));
        s.mail_waiters.retain(|x| !mail.contains(x));
        s.queue.extend(full.iter().chain(&mail).map(|&(_, w)| w));
    });
    true
}

std::thread_local! {
    /// The tellings (`Pool::events`) the first worker's main task had
    /// seen when it last waited for the others (`others_waited`).
    static LOOKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Nothing left to run on the first worker, past one (K8 step 3.2): what
/// another worker does waited for. A waiter of a cell it made full run;
/// else, once every other worker is quiet (`Pool::quiet`), nothing can be
/// (a deadlock, or the form's tasks done). No barrier at a form's end:
/// a placed process's effects may come after it (the user's: concurrency
/// is nondeterministic). Whether anything was told (a waiter may run, or
/// the main task, which waits by looking, K8 step 3.4, may find what it
/// waits for), or, quiet, whether a waiter runs.
fn others_waited(h: &dyn Host) -> bool {
    // The tellings since the main task last waited here, it having looked
    // after that (a telling between its look and this wait not lost: K8
    // step 3.4, `spinner.fx` at four workers, the other worker spinning
    // for ever, so never quiet).
    let seen = LOOKED.get();
    let me = this_worker();
    let (now, relayed) = {
        let p = pool();
        (p.events, p.relayed.iter().any(|(r, _)| r.worker == me))
    };
    LOOKED.set(now);
    if now != seen || relayed || full_waiters_woken(h) {
        return true;
    }
    let mut p = pool();
    while p.events == now && !p.quiet() && !p.relayed.iter().any(|(r, _)| r.worker == me) {
        p = POOL_CHANGED.wait(p).unwrap_or_else(|e| e.into_inner());
    }
    let told = p.events != now || p.relayed.iter().any(|(r, _)| r.worker == me);
    LOOKED.set(p.events);
    drop(p);
    full_waiters_woken(h) || told
}

/// The barrier at the run's end (K8): the first worker waits till every
/// other is quiet or only spinning (`Pool::ended`), so no placed
/// process's output is lost that one worker would have written.
fn barrier() {
    if workers() == 1 {
        return;
    }
    let mut p = pool();
    while !p.ended() {
        p = POOL_CHANGED.wait(p).unwrap_or_else(|e| e.into_inner());
    }
}

/// A run's end (K8 step 3): the barrier, every placed process run; in the
/// test mode, how many were placed and adopted said on the standard
/// error, for the tests to see that they were.
pub fn run_ended() {
    if this_worker() != 1 || workers() == 1 {
        return;
    }
    barrier();
    let mut p = pool();
    p.relayed.clear();
    p.released.clear();
    if place_mode() && p.placed > 0 {
        eprintln!("kayak: placed {}, adopted {}", p.placed, p.adopted);
        (p.placed, p.adopted) = (0, 0);
    }
}

/// TAKE_RELAYED (58, K8 step 3.6): the oldest failure relayed to this
/// worker, `(message . handler)`, else `#f`; the handlers of relays
/// released (`Pool::released`) dropped.
fn relay_taken(h: &mut dyn Host) -> Result<u64, String> {
    if workers() == 1 {
        return Ok(falsity());
    }
    let me = this_worker();
    let n = {
        let mut p = pool();
        let gone: Vec<u64> = p
            .released
            .iter()
            .filter(|r| r.worker == me)
            .map(|r| r.id)
            .collect();
        if !gone.is_empty() {
            p.released.retain(|r| r.worker != me);
            with(|s| s.relays.retain(|(id, _)| !gone.contains(id)));
        }
        match p.relayed.iter().find(|(r, _)| r.worker == me) {
            None => return Ok(falsity()),
            Some((_, m)) => m.chars().count(),
        }
    };
    let mut r = Room::get(h, crate::text::string_words(n) as u64 + 2)?;
    let (relay, m) = {
        let mut p = pool();
        let i = p
            .relayed
            .iter()
            .position(|(r, _)| r.worker == me)
            .expect("a relay");
        p.relayed.remove(i)
    };
    let handler = with(|s| {
        let i = s
            .relays
            .iter()
            .position(|&(id, _)| id == relay.id)
            .expect("a relay's handler");
        s.relays.remove(i).1
    });
    let m = string_made(&mut r, &m);
    Ok(r.cons(m, handler))
}

/// PLACE (56): the task a spawn offers, placed on the next worker, if the
/// test mode is on and this is the first worker; else not (`#f`), the
/// spawn forks it here. A monitored one's handler (operand 2) stays here
/// (K8 step 3.6; Fixpt's `spawn-monitored`: `on-fail` need not cross),
/// kept by its relay's number (`Sched::relays`); the worker that adopts
/// it relays its failure back (`RELAY`, `TAKE_RELAYED`). The task is promoted into the shared space (`promoted`), what
/// it reaches with it, closures too, each the same object still (an
/// I-cell it holds is its spawner's: K8 step 3.3; 3.1 copied them); one
/// that could not move forked here.
fn place(h: &mut dyn Host) -> Result<u64, String> {
    if !(place_mode() && workers() > 1 && this_worker() == 1 && h.run_state() != 0) {
        return Ok(falsity());
    }
    let Some(task) = promoted(h, 1)? else {
        return Ok(falsity());
    };
    let state = h.run_state();
    let handler = h.operand(2);
    let mut p = pool();
    let w = 2 + p.next % (workers() - 1);
    p.next += 1;
    p.template = state;
    p.placed += 1;
    let relay = (handler != falsity()).then(|| {
        p.relays += 1;
        Relay {
            worker: this_worker(),
            id: p.relays,
        }
    });
    if let Some(r) = relay {
        with(|s| s.relays.push((r.id, handler)));
    }
    p.arrivals.push((w, task, relay));
    changed(&p);
    Ok(boolean(true))
}

/// Operand `k`'s value promoted into the shared space (K8 step 3.3): what
/// it reaches of this worker's heap moved there, each object kept the same
/// (every reference to it now to its new place), as a flush moves what a
/// write into the shared space reaches. It is stored into a pair of the
/// shared space, through the barrier, and flushed: the collections the
/// flush forces move it. Its new word, or `None` if a collection could
/// not move it all (one pinned, or old under the `mark` or `copy`
/// majors), left where it is. A flush's other work done too: this
/// worker's claims made full.
fn promoted(h: &mut dyn Host, k: u64) -> Result<Option<u64>, String> {
    let mut r = Room::shared(h, 2)?;
    let holder = r.cons(falsity(), null());
    with(|s| s.promoting = holder);
    let v = h.operand(k);
    let at = holder - TAG_PAIR;
    h.before_store(at, v);
    set(at, v);
    flush(h)?;
    let holder = with(|s| std::mem::replace(&mut s.promoting, 0));
    let moved = crate::collect::writes_moved();
    Ok(moved.then(|| pair(holder).0))
}

/// Nanoseconds since the run began, Fixpt's `clock_ns` (which counts from
/// its process's start too), a fixnum's for years.
pub fn clock_ns() -> i64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_nanos() as i64
}

fn is_kind(v: u64, k: u64) -> bool {
    v & TAG_MASK == TAG_BLOBLET && kind(v) == k
}

/// Field `k` of bloblet `v` (Fixpt's `bloblet_slot`), and its address.
fn slot_at(v: u64, k: u64) -> u64 {
    v - TAG_BLOBLET - 8 * k
}

fn slot(v: u64, k: u64) -> u64 {
    word(slot_at(v, k))
}

/// Field `k` of `v` set, through the heap's barrier: `v` may be old.
fn set_slot(h: &dyn Host, v: u64, k: u64, x: u64) {
    let a = slot_at(v, k);
    h.before_store(a, x);
    set(a, x);
}

/// Room taken at once, made into objects from its start.
struct Room(u64);

impl Room {
    fn get(h: &mut dyn Host, words: u64) -> Result<Room, String> {
        Ok(Room(if words == 0 { 0 } else { h.room(words)? }))
    }

    /// Room in the shared space (K8).
    fn shared(h: &mut dyn Host, words: u64) -> Result<Room, String> {
        Ok(Room(h.shared_room(words)?))
    }

    fn take(&mut self, n: u64) -> u64 {
        let at = self.0;
        self.0 += 8 * n;
        at
    }

    fn cons(&mut self, a: u64, d: u64) -> u64 {
        let at = self.take(2);
        set(at, a);
        set(at + 8, d);
        at + TAG_PAIR
    }

    /// A bloblet of kind `k` with a trailer, its fields `fs` from field 2
    /// on (as kc's code makes one, x64.kfx's `x64-emit-bloblet`).
    fn bloblet(&mut self, k: u64, fs: &[u64]) -> u64 {
        let n = fs.len() as u64;
        let at = self.take(n + 2);
        set(at, TAG_HEADER | (k << 3) | ((n + 1) << 14));
        for (i, &f) in fs.iter().enumerate() {
            set(at + 8 * (n - i as u64), f);
        }
        set(at + 8 * (n + 1), TAG_TRAILER | ((n + 1) << 3));
        at + 8 * (n + 2) + TAG_BLOBLET
    }

    fn list(&mut self, xs: &[u64]) -> u64 {
        let mut l = null();
        for &x in xs.iter().rev() {
            l = self.cons(x, l);
        }
        l
    }
}

fn list_items(mut l: u64) -> Vec<u64> {
    let mut v = Vec::new();
    while l & TAG_MASK == TAG_PAIR {
        let (a, d) = pair(l);
        v.push(a);
        l = d;
    }
    v
}

/// `%sched`'s operation `n` on `a` and `b`, its operands the stack words
/// `args` (`n`, `a`, `b`), in kc's heap where it makes something.
pub fn op(h: &mut dyn Host) -> Result<u64, String> {
    if h.worker() != 0 {
        settle_claims(h);
    }
    let n = (h.operand(0) as i64) >> 3;
    let a = h.operand(1);
    let b = h.operand(2);
    let task = (a as i64) >> 3;
    match n {
        1 | 2 | 24 | 35 | 36 | 39 | 40 if a & TAG_MASK != 0 || !with(|s| s.task_live(task)) => {
            return Err(format!("%fx26-sched: no such task (op {n})"));
        }
        6..=9 | 17 | 23 if n != 6 && !is_kind(a, KIND_MAILBOX) => {
            return Err("expected a mailbox".to_string());
        }
        10 | 11 | 14 | 15 | 22 | 34 if !is_kind(a, KIND_ICELL) => {
            return Err("expected an i-cell".to_string());
        }
        _ => {}
    }
    Ok(match n {
        // TASK_NEW: the lowest number free.
        0 => with(|s| {
            let t = (1..s.live.len())
                .find(|&i| !s.live[i])
                .unwrap_or(s.live.len().max(1));
            if t >= s.live.len() {
                s.live.resize(t + 1, false);
            }
            s.live[t] = true;
            if s.quiet.len() <= t {
                s.quiet.resize(t + 1, 0);
            }
            s.quiet[t] = 0;
            fixnum(t as i64)
        }),
        // TASK_SWITCH: the task before.
        1 => with(|s| {
            let before = s.current;
            s.current = task as usize;
            fixnum(before as i64)
        }),
        2 => {
            with(|s| s.end(task));
            unit()
        }
        3 => fixnum(with(|s| s.current) as i64),
        4 => {
            with(|s| s.queue.push_back(a));
            unit()
        }
        5 => with(|s| s.queue.pop_front()).unwrap_or_else(falsity),
        6 => {
            let mut r = Room::shared(h, 5)?;
            r.bloblet(KIND_MAILBOX, &[null(), null(), falsity()])
        }
        7 => mailbox_put(h)?,
        8 => mailbox_take(h)?,
        // MAILBOX_WAIT: run at once if a message is there.
        9 => {
            if mail_there(a) {
                with(|s| s.queue.push_back(b));
            } else if workers() > 1 {
                with(|s| s.mail_waiters.push((a, b)));
            } else {
                set_slot(h, a, MB_WAITER, b);
            }
            unit()
        }
        10 => boolean(icell_full(h, a)),
        11 => {
            if icell_full(h, a) {
                with(|s| s.queue.push_back(b));
            } else {
                with(|s| s.icell_waiters.push((a, b)));
            }
            unit()
        }
        // TAG: `(sum some tag)`, or `(sum none #u)` before one is made.
        12 => {
            let (some, none) = (h.symbol("some"), h.symbol("none"));
            let mut r = Room::get(h, 4)?;
            let t = with(|s| s.tag);
            if t == 0 {
                r.bloblet(KIND_SUM, &[none, unit()])
            } else {
                r.bloblet(KIND_SUM, &[some, t])
            }
        }
        13 => {
            with(|s| s.tag = a);
            unit()
        }
        14 => icell_put(h)?,
        15 => slot(a, ICELL_VALUE),
        // REAP_ENTER: the task's place, as the host has one (kc's code has
        // none at run time, a place unit, `kc/front.kfx`'s `letrena`).
        16 => h.region_enter(),
        17 => boolean(mail_there(a)),
        18 => {
            let t = i64_of(a)?.clamp(FIXNUM_MIN, FIXNUM_MAX);
            if h.now() >= t {
                with(|s| s.queue.push_back(b));
            } else {
                with(|s| s.timers.push((t, b)));
            }
            unit()
        }
        19 => boolean(h.now() >= i64_of(a)?),
        20 => {
            with(|s| s.timers.retain(|&(_, w)| w != a));
            unit()
        }
        21 => timers_wait(h, true)?,
        22 => {
            with(|s| s.icell_waiters.retain(|&(c, w)| (c, w) != (a, b)));
            unit()
        }
        23 => {
            if workers() > 1 {
                with(|s| s.mail_waiters.retain(|&(m, w)| (m, w) != (a, b)));
            } else if slot(a, MB_WAITER) == b {
                set_slot(h, a, MB_WAITER, falsity());
            }
            unit()
        }
        24 => {
            if task != 0 {
                with(|s| s.cancelled.push(task));
            }
            unit()
        }
        25 => boolean(with(|s| s.cancelled.contains(&task))),
        26 => {
            with(|s| s.preempt = a);
            h.preempt_set();
            unit()
        }
        27 => {
            with(|s| s.parked.push(a));
            unit()
        }
        28 => with(|s| {
            s.queue
                .pop_front()
                .or_else(|| (!s.parked.is_empty()).then(|| s.parked.remove(0)))
        })
        .unwrap_or_else(falsity),
        29 => {
            with(|s| s.running = (s.running + if a & TAG_MASK == 0 { task } else { 0 }).max(0));
            unit()
        }
        30 => timers_wait(h, false)?,
        // PREEMPT_WANTED: whether the current task would be preempted here,
        // its scheduler's prompt taken as on the stack (`wanted(true)`); the
        // task quiet then. kc's code is not preempted yet (`preempts`).
        31 => {
            let now = h.now();
            let w = h.preempts() && with(|s| s.wanted_how(now) != 0);
            if w {
                with(|s| s.quiet_enter());
            }
            boolean(w)
        }
        32 => {
            with(|s| s.quiet_leave());
            unit()
        }
        33 => {
            with(|s| s.quiet_enter());
            unit()
        }
        // RACE_FILL: the put's claim, its failure (the cell claimed or
        // full already) ignored.
        34 => {
            let (c, v) = (h.operand(1), h.operand(2));
            if icell_claim(h, c) {
                icell_filled(h, c, v);
            }
            unit()
        }
        35 | 39 => {
            with(|s| {
                if n == 39
                    && let Some(p) = s.group_of(s.current as i64)
                {
                    s.parents.push((task, p));
                }
                s.groups.push((task, task));
                s.monitors.push((task, b));
                // The group `%adopt` makes of a placed monitored process
                // (K8 step 3.6): its failure relayed.
                if n == 35
                    && let Some(r) = ADOPTING.take()
                {
                    s.relaying.push((task, r));
                }
            });
            unit()
        }
        36 => {
            with(|s| {
                if let Some(g) = s.group_of(s.current as i64) {
                    s.groups.push((task, g));
                }
            });
            unit()
        }
        // TAKE_FAILURE: the failure `task_failed` caught, if any, `(message
        // . handler)`, the current task, which failed, ended; else `#f`.
        37 => {
            let n = with(|s| s.failure.as_ref().map(|(m, _)| m.chars().count()));
            match n {
                None => falsity(),
                Some(n) => {
                    let mut r = Room::get(h, crate::text::string_words(n) as u64 + 2)?;
                    let (m, handler) = with(|s| {
                        let f = s.failure.take().expect("a failure");
                        let t = s.current as i64;
                        // A relaying group's failure (K8 step 3.6): its
                        // handler, `%adopt`'s, relays it (`RELAY`).
                        if let Some(g) = s.group_of(t)
                            && let Some(i) = s.relaying.iter().position(|&(u, _)| u == g)
                        {
                            FAILED_RELAY.set(Some(s.relaying.remove(i).1));
                        }
                        s.end(t);
                        f
                    });
                    let m = string_made(&mut r, &m);
                    r.cons(m, handler)
                }
            }
        }
        // TASK_FAILED: the current task failed with message `a`, its prompt
        // on the stack: the scheduler's tag to abort to, or `#f`.
        38 => {
            if !h.raises_failures() {
                return Err("kc: not yet: a task's failure caught by its group".to_string());
            }
            if !is_kind(a, KIND_STRING) {
                return Err("expected a string".to_string());
            }
            let m: String = string_points(a)
                .iter()
                .map(|&c| char::from_u32(c).unwrap_or('\u{fffd}'))
                .collect();
            task_failed(&m, Some).unwrap_or_else(falsity)
        }
        40 => {
            with(|s| s.waiting.push((task, b)));
            unit()
        }
        41 => {
            with(|s| s.waiting.retain(|&(t, _)| t != task));
            unit()
        }
        // REAP: each cancelled task that waits, `(task . stop)`, taken.
        42 => {
            let k = with(|s| {
                s.waiting
                    .iter()
                    .filter(|(t, _)| s.cancelled.contains(t))
                    .count()
            }) as u64;
            let mut r = Room::get(h, 4 * k)?;
            let reaped: Vec<(i64, u64)> = with(|s| {
                let (out, keep): (Vec<_>, Vec<_>) =
                    s.waiting.iter().partition(|(t, _)| s.cancelled.contains(t));
                s.waiting = keep;
                out
            });
            let es: Vec<u64> = reaped.iter().map(|&(t, w)| r.cons(fixnum(t), w)).collect();
            r.list(&es)
        }
        // Whether a read of the standard input would not wait; waker `a`
        // run once it would not, and taken back (Fixpt's 43-45).
        43 => boolean(h.stdin_ready()),
        44 => {
            with(|s| s.stdin_waiters.insert(0, a));
            unit()
        }
        45 => {
            with(|s| s.stdin_waiters.retain(|&w| w != a));
            unit()
        }
        // A read given an I-cell (`a`) parks if it would wait (C547); given
        // unit, a program's with no tasks, it waits.
        READ_BYTE => fixnum(
            if a == unit() || (with(|s| s.reads.is_empty()) && h.stdin_ready()) {
                h.read_byte()
            } else {
                with(|s| s.reads.push_back(a));
                PARKED
            },
        ),
        // A write of `a`; given an I-cell (`b`), parked if it would wait.
        WRITE_OUT | WRITE_ERR => fixnum(written(h, a, if n == WRITE_ERR { 2 } else { 1 }, b)),
        IO_DETAIL => {
            let d = h.detail();
            let mut r = Room::get(h, crate::text::string_words(d.chars().count()) as u64)?;
            string_made(&mut r, &d)
        }
        // A process's output ready, its end, any's news (C298, Heist's F6);
        // a waker waiting for each, and taken back.
        46 => boolean(h.process_output_ready(task)?),
        47 => {
            with(|s| s.output.insert(0, (task, b)));
            unit()
        }
        48 => {
            with(|s| s.output.retain(|&(_, w)| w != a));
            unit()
        }
        49 => boolean(h.process_ended(task)?),
        50 => {
            with(|s| s.exit.insert(0, (task, b)));
            unit()
        }
        51 => {
            with(|s| s.exit.retain(|&(_, w)| w != a));
            unit()
        }
        52 => boolean(h.process_news()? >= 0),
        53 => {
            with(|s| s.news.insert(0, a));
            unit()
        }
        54 => {
            with(|s| s.news.retain(|&w| w != a));
            unit()
        }
        // `attempt-within`'s deadline (Fixpt's 3e026d63): the clock `a`
        // milliseconds from now.
        55 => {
            let ms = i64_of(a)?.max(0);
            let now = h.now();
            int_made(h, now.saturating_add(ms.saturating_mul(1_000_000)))?
        }
        // PLACE (Fixpt's 3b43f52f, kayak's request): whether the runtime
        // takes a spawned process's task `a` and its monitor's handler `b`
        // to run on another worker. Not yet (K8 step 3): the spawn forks it
        // here.
        56 => place(h)?,
        // RELAY (Fixpt's 4372677f, kayak's
        // `docs/requests/fixpt-sched-monitored.md`; K8 step 3.6): a placed
        // monitored process's failure, message `a`, handed back to the
        // worker that spawned it (`Pool::relayed`), the others told. A
        // relay of no failure taken here is a fault, as in Fixpt's
        // runtime.
        57 => {
            let Some(r) = FAILED_RELAY.take() else {
                return Err("%fx26-sched: a failure relayed, and no worker to take it".to_string());
            };
            if !is_kind(a, KIND_STRING) {
                return Err("expected a string".to_string());
            }
            let m: String = string_points(a)
                .iter()
                .map(|&c| char::from_u32(c).unwrap_or('\u{fffd}'))
                .collect();
            let mut p = pool();
            p.relayed.push((r, m));
            p.events += 1;
            changed(&p);
            unit()
        }
        // TAKE_RELAYED: a failure relayed to this worker, `(message .
        // handler)`, its handler the one kept at its placing; else `#f`.
        // The handlers of groups that ended without failing dropped first.
        58 => relay_taken(h)?,
        CLOCK => fixnum(h.now()),
        SLEEP_UNTIL => {
            let t = (a as i64) >> 3;
            let now = h.now();
            if t > now {
                std::thread::sleep(std::time::Duration::from_nanos((t - now) as u64));
            }
            unit()
        }
        PUT_CLAIMED => {
            if !is_kind(a, KIND_ICELL) {
                return Err("expected an i-cell".to_string());
            }
            let claimed = icell_claim(h, a);
            if claimed {
                icell_filled(h, a, b);
            }
            boolean(claimed)
        }
        FLUSH => {
            flush(h)?;
            unit()
        }
        SHARED => {
            if workers() > 1 && h.worker() != 0 && h.run_state() != 0 {
                promoted(h, 1)?.unwrap_or_else(|| h.operand(1))
            } else {
                a
            }
        }
        MAKE_ICELL => {
            let mut r = Room::shared(h, 5)?;
            r.bloblet(KIND_ICELL, &[falsity(), falsity(), null()])
        }
        _ => return Err(format!("%fx26-sched: no such operation {n}")),
    })
}

/// `(icell-put! c v)`: [`icell_fill`].
fn icell_put(h: &mut dyn Host) -> Result<u64, String> {
    let (c, v) = (h.operand(1), h.operand(2));
    icell_fill(h, c, v)?;
    Ok(unit())
}

/// String `s` written to `fd` (C546, C547): in process, the standard
/// output the values' (`OUTPUT`), so that they keep their order; else as
/// much as it takes without blocking, the rest parked with I-cell `cell`
/// (`PARKED`), or, given no cell (unit), written waiting. Behind writes
/// parked before it, it is parked too, so that each descriptor's keep
/// their order.
fn written(h: &mut dyn Host, s: u64, fd: i32, cell: u64) -> i64 {
    let text: String = string_points(s)
        .iter()
        .map(|&c| char::from_u32(c).unwrap_or('\u{fffd}'))
        .collect();
    if h.taken(fd, &text) {
        return 0;
    }
    let bytes = text.into_bytes();
    if cell == unit() {
        drained(h, Some(fd));
        return h.write_all(fd, &bytes);
    }
    if with(|s| s.writes.iter().any(|p| p.fd == fd)) {
        with(|s| {
            s.writes.push(Pending {
                fd,
                bytes,
                at: 0,
                cell,
            })
        });
        return PARKED;
    }
    match h.write_some(fd, &bytes) {
        Err(e) => h.failed(&e),
        Ok(n) if n == bytes.len() => 0,
        Ok(n) => {
            with(|s| {
                s.writes.push(Pending {
                    fd,
                    bytes,
                    at: n,
                    cell,
                })
            });
            PARKED
        }
    }
}

/// Each write parked (to `fd`, or to any) written, waiting as it must,
/// its I-cell not filled: before a value is written on the standard output
/// (`kc_show`), and as the run ends, what its tasks wrote not lost.
pub fn drained(io: &dyn Io, fd: Option<i32>) {
    let ps: Vec<(i32, Vec<u8>)> = with(|s| {
        let (go, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut s.writes)
            .into_iter()
            .partition(|p| fd.is_none_or(|f| f == p.fd));
        s.writes = keep;
        go.into_iter()
            .map(|p| (p.fd, p.bytes[p.at..].to_vec()))
            .collect()
    });
    for (f, b) in ps {
        io.write_all(f, &b);
    }
}

/// Whether I-cell `c` is full to this worker: full, or claimed by it.
fn icell_full(h: &dyn Host, c: u64) -> bool {
    let f = slot(c, ICELL_FULL);
    f == boolean(true) || (f != falsity() && f == fixnum(h.worker() as i64))
}

/// I-cell `c` claimed for this worker's write (K8, "Claimed at the put"):
/// one compare-and-swap of its state from empty, to this worker's number
/// (full, where the runtime fills at once). Whether it was empty.
#[allow(unsafe_code)]
fn icell_claim(h: &dyn Host, c: u64) -> bool {
    let to = match h.worker() {
        0 => boolean(true),
        w => fixnum(w as i64),
    };
    let at = slot_at(c, ICELL_FULL).wrapping_add(OFFSET.get());
    // SAFETY: the state's word of an I-cell of the host's heap, aligned and
    // live for the operation (as `raw_word`'s); other workers touch it
    // only by this swap and by reading it. Its old and new words are
    // immediate, so the heap's barrier has nothing to note.
    let state = unsafe { std::sync::atomic::AtomicU64::from_ptr(at as *mut u64) };
    state
        .compare_exchange(
            falsity(),
            to,
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Acquire,
        )
        .is_ok()
}

/// I-cell `c` given `v`, its one write: claimed, or the writer fails, as
/// Fixpt's; the tasks waiting for it run, in the order they began to wait.
fn icell_fill(h: &mut dyn Host, c: u64, v: u64) -> Result<(), String> {
    if !icell_claim(h, c) {
        return Err("an i-cell written twice".to_string());
    }
    icell_filled(h, c, v);
    Ok(())
}

/// The value of I-cell `c`, claimed by this write, put; its waiters run
/// (on this worker: a claim of its own is full to it); the claim kept for
/// the next flush.
fn icell_filled(h: &mut dyn Host, c: u64, v: u64) {
    set_slot(h, c, ICELL_VALUE, v);
    with(|s| {
        if h.worker() != 0 {
            s.claimed.push((c, crate::space::epoch()));
        }
        let mut k = 0;
        while k < s.icell_waiters.len() {
            if s.icell_waiters[k].0 == c {
                let (_, w) = s.icell_waiters.remove(k);
                s.queue.push_back(w);
            } else {
                k += 1;
            }
        }
    });
}

/// This worker's writes made visible to every worker (K8's flush): what
/// they reach moved into the shared space (the collections it forces),
/// then each I-cell it claimed whose write has moved full (at one worker
/// its waiters ran at the write): every one, if no write reaches the
/// worker's heap now; else those made before the last collection that
/// left none (K8 step 1e2). One a collection could not move (one pinned,
/// where the roots are conservative; an old one under the `mark` or
/// `copy` majors) stays claimed, full to this worker alone, till one
/// does: never made full with what it reaches still the worker's.
pub fn flush(h: &mut dyn Host) -> Result<(), String> {
    if h.worker() == 0 {
        let cs = with(|s| std::mem::take(&mut s.claimed));
        for (c, _) in cs {
            set_slot(h, c, ICELL_FULL, boolean(true));
        }
        return Ok(());
    }
    // The outbox's messages (K8 step 3.4) each stored into a pair of the
    // shared space through the barrier, so that the collections below move
    // them, the outbox's roots then the moved: delivered after, with the
    // claims.
    outbox_held(h)?;
    // What the worker's writes reach moved into the shared space first (K8
    // step 1d3): collections forced while any is buffered (under
    // `KAYAK_GC_STRESS`, at every flush).
    let mut forced = false;
    if crate::collect::flush_due() {
        h.flush_collections(&mut || {
            crate::collect::flush_work();
            forced = true;
        })?;
    }
    // Sound at many workers (K8 step 1e): under the cycle, its roots
    // exact, the collections forced leave no write unmoved; checked.
    if forced && crate::space::verifying() && crate::collect::flush_moves_all() {
        assert!(
            crate::collect::writes_moved(),
            "kayak: a flush's collections left a write unmoved into the shared space"
        );
    }
    if crate::collect::writes_moved() {
        // The messages first, then the cells: what this worker did seen
        // by another in the order it did it (a send, then a put, as
        // `pselect-stop.fx` has it).
        outbox_delivered(h)?;
        let cs = with(|s| std::mem::take(&mut s.claimed));
        let any = !cs.is_empty();
        for (c, _) in cs {
            set_slot(h, c, ICELL_FULL, boolean(true));
        }
        if any {
            others_told();
        }
    } else {
        settle_claims(h);
    }
    Ok(())
}

/// Each I-cell this worker claimed whose value a collection has moved into
/// the shared space (K8 step 1d1: one that began after its put and ended
/// with the buffer empty, `space::moved_through`) made full.
fn settle_claims(h: &dyn Host) {
    let moved = crate::space::moved_through();
    let cs = with(|s| {
        // Not while a message sent before is still to be delivered (K8
        // step 3.4): the next flush delivers it, then makes these full.
        if !s.outbox.is_empty() || s.claimed.first().is_none_or(|&(_, e)| e >= moved) {
            return Vec::new();
        }
        let k = s.claimed.partition_point(|&(_, e)| e < moved);
        s.claimed.drain(..k).collect::<Vec<_>>()
    });
    let any = !cs.is_empty();
    for (c, _) in cs {
        set_slot(h, c, ICELL_FULL, boolean(true));
    }
    if any {
        others_told();
    }
}

/// What is parked and now ready done (C547): the reads, while the input
/// is ready, each I-cell given its byte; each descriptor's first writes, as
/// much as it takes, each I-cell given 0 (or a failure's number) once its
/// bytes are all written.
fn io_done(h: &mut dyn Host) -> Result<(), String> {
    let mut filled: Vec<(u64, i64)> = Vec::new();
    while let Some(c) = with(|s| s.reads.front().copied()) {
        if !h.stdin_ready() {
            break;
        }
        with(|s| s.reads.pop_front());
        filled.push((c, h.read_byte()));
    }
    let fds: Vec<i32> = with(|s| {
        let mut f: Vec<i32> = s.writes.iter().map(|p| p.fd).collect();
        f.dedup();
        f
    });
    for fd in fds {
        while let Some(k) = with(|s| s.writes.iter().position(|p| p.fd == fd)) {
            let (bytes, at) = with(|s| (s.writes[k].bytes.clone(), s.writes[k].at));
            match h.write_some(fd, &bytes[at..]) {
                Err(e) => {
                    let p = with(|s| s.writes.remove(k));
                    filled.push((p.cell, h.failed(&e)));
                }
                Ok(n) if at + n == bytes.len() => {
                    let p = with(|s| s.writes.remove(k));
                    filled.push((p.cell, 0));
                }
                Ok(n) => {
                    with(|s| s.writes[k].at += n);
                    break;
                }
            }
        }
    }
    for (c, v) in filled {
        icell_fill(h, c, fixnum(v))?;
    }
    Ok(())
}

/// When no task can run and the first waits: `#f` if no timer is set and
/// nothing waits for the standard input or a write (C547); else, having
/// slept (if `sleep`) until the earliest timer, or until the input is
/// ready or a descriptor written to writable, whichever is first, in one
/// `poll` (no spin), what is parked and ready done (`io_done`), the
/// input's wakers run if it is ready, and each timer due taken, its waker
/// run (in the order of their times), and `#t` (Fixpt's `timers_wait`).
fn timers_wait(h: &mut dyn Host, sleep: bool) -> Result<u64, String> {
    // Nothing to run (FX-26: a flush before a worker idles, and before a
    // deadlock is declared).
    flush(h)?;
    // Past one worker, each waiter whose I-cell another worker made full
    // run (K8 step 3.3); then no sleep.
    let woken = workers() > 1 && full_waiters_woken(h);
    let sleep = sleep && !woken;
    let (earliest, input, outs, news, processes) = with(|s| {
        let mut outs: Vec<i32> = s.writes.iter().map(|p| p.fd).collect();
        outs.dedup();
        (
            s.timers.iter().map(|&(t, _)| t).min(),
            !s.stdin_waiters.is_empty() || !s.reads.is_empty(),
            outs,
            !s.news.is_empty(),
            !s.news.is_empty() || !s.output.is_empty() || !s.exit.is_empty(),
        )
    });
    if earliest.is_none() && !input && outs.is_empty() && !processes {
        // Nothing left here: past one worker, the first waits for what
        // the others do (K8 step 3.2), when its main task waits (`sleep`).
        if woken || (sleep && this_worker() == 1 && workers() > 1 && others_waited(h)) {
            return Ok(boolean(true));
        }
        return Ok(falsity());
    }
    if sleep {
        // The wait first given to this thread's collection (C582): a cycle
        // under way marks till the earliest timer (or a slice's worth).
        crate::collect::cycle_idle(&|| h.now(), earliest);
        if processes {
            h.process_wait(earliest.unwrap_or(-1), input);
        } else if workers() > 1 {
            // Past one worker (K8 step 3.5), the wait ends too at another's
            // news (its doorbell, `polled_with_bell`): a cell it filled, a
            // message, which this worker's tasks may wait for.
            // News it has not looked at since its last wait: none slept.
            let now = pool().events;
            if LOOKED.replace(now) == now {
                polled_with_bell(now, || h.wait_any(earliest, input, &outs));
            }
        } else if input || !outs.is_empty() {
            h.wait_any(earliest, input, &outs);
        } else if let Some(t) = earliest {
            let now = h.now();
            if t > now {
                std::thread::sleep(std::time::Duration::from_nanos((t - now) as u64));
            }
        }
    }
    io_done(h)?;
    if with(|s| !s.stdin_waiters.is_empty()) && h.stdin_ready() {
        with(|s| {
            let ws = std::mem::take(&mut s.stdin_waiters);
            for w in ws.into_iter().rev() {
                s.queue.push_back(w);
            }
        });
    }
    if news && h.process_news()? >= 0 {
        with(|s| {
            let ws = std::mem::take(&mut s.news);
            for w in ws.into_iter().rev() {
                s.queue.push_back(w);
            }
        });
    }
    if processes {
        processes_woken(h, true)?;
        processes_woken(h, false)?;
    }
    let now = h.now();
    with(|s| {
        let (mut due, keep): (Vec<_>, Vec<_>) = s.timers.iter().partition(|&&(t, _)| t <= now);
        s.timers = keep;
        due.sort_by_key(|&(t, _)| t);
        for (_, w) in due {
            s.queue.push_back(w);
        }
    });
    Ok(boolean(true))
}

/// The wakers waiting for a process's output (if `output`), or for its end,
/// whose process is ready, run, oldest first; the rest kept, in order
/// (Fixpt's `timers_wait`).
fn processes_woken(h: &mut dyn Host, output: bool) -> Result<(), String> {
    let ws = with(|s| {
        if output {
            s.output.clone()
        } else {
            s.exit.clone()
        }
    });
    let mut kept = Vec::new();
    let mut woken = Vec::new();
    for &(p, w) in ws.iter().rev() {
        let ready = if output {
            h.process_output_ready(p)?
        } else {
            h.process_ended(p)?
        };
        if ready {
            woken.push(w);
        } else {
            kept.push((p, w));
        }
    }
    kept.reverse();
    with(|s| {
        if output {
            s.output = kept;
        } else {
            s.exit = kept;
        }
        s.queue.extend(woken);
    });
    Ok(())
}

/// Whether a message shares `v` with its sender rather than copies it:
/// what is never written, procedures, and the capabilities (Fixpt's
/// `shared`).
fn shared(v: u64) -> bool {
    if v & TAG_MASK == TAG_PAIR {
        return false;
    }
    if v & TAG_MASK != TAG_BLOBLET {
        return true;
    }
    let k = kind(v);
    ![
        KIND_STRING,
        KIND_BYTEVECTOR,
        KIND_BLOBLET,
        KIND_SUM,
        KIND_PRODUCT,
        KIND_FLAT_ARRAY,
    ]
    .contains(&k)
}

/// A suffix ref's owner, the bloblet whose suffix it is in, where the host
/// counts owners from `base` (`Host::suffix_ref_base`); none if it makes none.
fn suffix_ref_owner(v: u64, base: Option<u64>) -> Option<u64> {
    let base = base.filter(|_| v & TAG_MASK == layout::value::TAG_SUFFIX_REF)?;
    Some(base + 8 * Value::from_raw(v).owner() as u64 + TAG_BLOBLET)
}

/// The words of `v`'s copy, and of what it holds that is copied too, each
/// object once (`seen`); a suffix ref's, its owner's (`base`, as
/// `suffix_ref_owner`).
fn copy_words(v: u64, base: Option<u64>, seen: &mut std::collections::HashSet<u64>) -> u64 {
    if let Some(o) = suffix_ref_owner(v, base) {
        return copy_words(o, base, seen);
    }
    if shared(v) || !seen.insert(v) {
        return 0;
    }
    if v & TAG_MASK == TAG_PAIR {
        let (a, d) = pair(v);
        return 2 + copy_words(a, base, seen) + copy_words(d, base, seen);
    }
    let (h, o) = object_of(v);
    let mut n = (o.end - o.main) as u64 / 8;
    for k in 1..=o.traced as u64 {
        n += copy_words(word(h + 8 * k), base, seen);
    }
    n
}

/// A bloblet's first word (its header's address) and its extent.
fn object_of(v: u64) -> (u64, crate::Object) {
    let p = v - TAG_BLOBLET;
    let before = word(p - 8);
    let h = if before & TAG_MASK == TAG_TRAILER {
        p - 8 - 8 * (before >> 3)
    } else {
        let mut h = p - 8;
        while word(h) & TAG_MASK != TAG_HEADER {
            h -= 8;
        }
        h
    };
    (h, crate::object_at(h as usize, |a| word(a as u64)))
}

/// `v` copied into room `r`, what it holds that is not shared copied too,
/// each object once (`done`); a suffix ref into its owner's copy, at the
/// same offset (the cells machine's `copied-value`).
fn copied(
    v: u64,
    base: Option<u64>,
    r: &mut Room,
    done: &mut std::collections::HashMap<u64, u64>,
) -> u64 {
    if let (Some(o), Some(b)) = (suffix_ref_owner(v, base), base) {
        let c = copied(o, base, r, done);
        return if c == o {
            v
        } else {
            let owner = ((c - TAG_BLOBLET - b) / 8) as usize;
            Value::suffix_ref(owner, Value::from_raw(v).offset()).map_or(v, |x| x.raw())
        };
    }
    if shared(v) {
        return v;
    }
    if let Some(&c) = done.get(&v) {
        return c;
    }
    if v & TAG_MASK == TAG_PAIR {
        let at = r.take(2);
        done.insert(v, at + TAG_PAIR);
        let (a, d) = pair(v);
        let (a, d) = (copied(a, base, r, done), copied(d, base, r, done));
        set(at, a);
        set(at + 8, d);
        return at + TAG_PAIR;
    }
    let (h, o) = object_of(v);
    let n = (o.end - o.main) as u64 / 8;
    let at = r.take(n);
    for k in 0..n {
        set(at + 8 * k, word(h + 8 * k));
    }
    let c = at + (v - h);
    done.insert(v, c);
    for k in 1..=o.traced as u64 {
        let f = copied(word(h + 8 * k), base, r, done);
        set(at + 8 * k, f);
    }
    c
}

/// The lock of every mailbox's lists past one worker (K8 step 3.4): a
/// sender's delivery and a receiver's look and take, each on a worker of
/// its own. One for all, for now (a mailbox's own word, later).
static MAIL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn mail_lock() -> Option<std::sync::MutexGuard<'static, ()>> {
    (workers() > 1).then(|| MAIL.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Whether mailbox `mb` holds a message.
fn mail_there(mb: u64) -> bool {
    let _l = mail_lock();
    slot(mb, MB_FRONT) & TAG_MASK == TAG_PAIR
        || slot(mb, MB_BACK) & TAG_MASK == TAG_PAIR
        || with(|s| s.outbox.iter().any(|&(m, _)| m == mb))
}

/// MAILBOX_PUT: the message copied, at the back; the receiver, if it
/// waits, run. Past one worker (K8 step 3.4), the copy is put in the
/// outbox instead, which the next flush promotes and delivers (a flush's
/// batch: the user's, of `flush`'s purpose); its receiver may be another
/// worker's.
fn mailbox_put(h: &mut dyn Host) -> Result<u64, String> {
    let base = h.suffix_ref_base();
    let words = copy_words(h.operand(2), base, &mut std::collections::HashSet::new());
    // Past one worker no pair is made here: the room the copy alone (a
    // room's words each an object's, every one written).
    let outbox = workers() > 1 && h.worker() != 0;
    let mut r = Room::get(h, words + if outbox { 0 } else { 2 })?;
    let (mb, msg) = (h.operand(1), h.operand(2));
    let msg = copied(msg, base, &mut r, &mut std::collections::HashMap::new());
    with(|s| s.copied += words as i64);
    if outbox {
        // Sent, to this worker's tasks at once (as a cell it claimed is
        // full to it): a waiter of its for the mailbox run.
        with(|s| {
            s.outbox.push((mb, msg));
            if let Some(k) = s.mail_waiters.iter().position(|&(m, _)| m == mb) {
                let (_, w) = s.mail_waiters.remove(k);
                s.queue.push_back(w);
            }
        });
        return Ok(unit());
    }
    let back = r.cons(msg, slot(mb, MB_BACK));
    set_slot(h, mb, MB_BACK, back);
    let w = slot(mb, MB_WAITER);
    if w != falsity() {
        set_slot(h, mb, MB_WAITER, falsity());
        with(|s| s.queue.push_back(w));
    }
    Ok(unit())
}

/// MAILBOX_TAKE: the oldest message, taken; the back turned to the front
/// first if the front is empty.
fn mailbox_take(h: &mut dyn Host) -> Result<u64, String> {
    if workers() > 1 && h.worker() != 0 {
        return shared_mail_taken(h);
    }
    let a = h.operand(1);
    if slot(a, MB_FRONT) & TAG_MASK != TAG_PAIR {
        let back = list_items(slot(a, MB_BACK));
        if back.is_empty() {
            return Err("%fx26-sched: an empty mailbox taken from".to_string());
        }
        let mut r = Room::get(h, 2 * back.len() as u64)?;
        let a = h.operand(1);
        let mut back = list_items(slot(a, MB_BACK));
        back.reverse();
        let front = r.list(&back);
        set_slot(h, a, MB_FRONT, front);
        set_slot(h, a, MB_BACK, null());
    }
    let a = h.operand(1);
    let (m, rest) = pair(slot(a, MB_FRONT));
    set_slot(h, a, MB_FRONT, rest);
    Ok(m)
}

/// A pair of the shared space, an allocation of its own: the shared space
/// knows its objects by where each allocation begins (a run of pairs
/// carved from one would be one object to it).
fn shared_cons(h: &mut dyn Host, a: u64, d: u64) -> Result<u64, String> {
    Room::shared(h, 2).map(|mut r| r.cons(a, d))
}

/// MAILBOX_TAKE past one worker (K8 step 3.4): the oldest message, under
/// the lock; the back's turned to the front made in the shared space, as
/// all the mailbox holds is (its messages promoted at delivery). Room of
/// the shared space runs no collection, so it is made under the lock. If
/// none was delivered, one this worker sent, not yet delivered.
fn shared_mail_taken(h: &mut dyn Host) -> Result<u64, String> {
    let _l = mail_lock();
    let a = h.operand(1);
    if slot(a, MB_FRONT) & TAG_MASK != TAG_PAIR {
        let back = list_items(slot(a, MB_BACK));
        if back.is_empty() {
            // None delivered: this worker's own, sent and not yet
            // delivered, its oldest (each delivered one came before it).
            return with(|s| {
                let k = s.outbox.iter().position(|&(m, _)| m == a)?;
                Some(s.outbox.remove(k).1)
            })
            .ok_or_else(|| "%fx26-sched: an empty mailbox taken from".to_string());
        }
        let mut front = null();
        for &m in &back {
            front = shared_cons(h, m, front)?;
        }
        let a = h.operand(1);
        set(slot_at(a, MB_FRONT), front);
        set(slot_at(a, MB_BACK), null());
    }
    let (m, rest) = pair(slot(a, MB_FRONT));
    set(slot_at(a, MB_FRONT), rest);
    Ok(m)
}

/// The outbox's messages held from the shared space (K8 step 3.4): each
/// stored into a pair of it, through the barrier, which buffers each that
/// is this worker's; a flush's collections then move them (the outbox's
/// roots updated). The pairs are reached by nothing else.
fn outbox_held(h: &mut dyn Host) -> Result<(), String> {
    let n = with(|s| s.outbox.len()) as u64;
    if n == 0 {
        return Ok(());
    }
    for (_, msg) in with(|s| s.outbox.clone()) {
        let at = shared_cons(h, falsity(), null())? - TAG_PAIR;
        h.before_store(at, msg);
        set(at, msg);
    }
    Ok(())
}

/// This worker's outbox delivered (K8 step 3.4), its messages promoted
/// already (`flush`): each put at the back of its mailbox, in a pair of
/// the shared space, under the lock; a waiter of this worker's for it run;
/// the others told. Whether any was.
fn outbox_delivered(h: &mut dyn Host) -> Result<bool, String> {
    let n = with(|s| s.outbox.len()) as u64;
    if n == 0 {
        return Ok(false);
    }
    let out = with(|s| std::mem::take(&mut s.outbox));
    {
        let _l = mail_lock();
        for &(mb, msg) in &out {
            let back = shared_cons(h, msg, slot(mb, MB_BACK))?;
            set(slot_at(mb, MB_BACK), back);
        }
    }
    with(|s| {
        let mut k = 0;
        while k < s.mail_waiters.len() {
            if out.iter().any(|&(mb, _)| mb == s.mail_waiters[k].0) {
                let (_, w) = s.mail_waiters.remove(k);
                s.queue.push_back(w);
            } else {
                k += 1;
            }
        }
    });
    others_told();
    Ok(true)
}

/// The current task failed with `message` (C544; Fixpt's
/// `sched::task_failed`): if it is of a monitored group (a monitored
/// process's, a `race` branch's, an `attempt`'s), and the scheduler's
/// prompt is on kc's stack (its prompts' chain, the state block's word
/// 664, has its tag), the failure is the group's, not the run's: the rest
/// of the group cancelled, and every group inside it; the failure kept for
/// the scheduler to give the group's handler (`TAKE_FAILURE`); and the
/// prompt's record given back (its tag the scheduler's), for kc's code to
/// abort to with unit, as a task that waits does. Else none, and the run
/// fails.
/// `reach` is the host's search of its stack for the scheduler's prompt,
/// of its tag: what it finds is what this gives back (kc's, the prompt's
/// record; FX-26's `TASK_FAILED`, the tag).
pub fn task_failed<R>(message: &str, reach: impl FnOnce(u64) -> Option<R>) -> Option<R> {
    SCHED.with(|s| {
        let mut s = s.try_borrow_mut().ok()?;
        let cur = s.current as i64;
        if cur == 0 || s.tag == 0 || s.failure.is_some() {
            return None;
        }
        let g = s.group_of(cur)?;
        let h = s
            .monitors
            .iter()
            .rev()
            .find(|&&(t, _)| t == g)
            .map(|&(_, h)| h)?;
        let at = reach(s.tag)?;
        let mut groups = vec![g];
        loop {
            let before = groups.len();
            for &(a, b) in &s.parents {
                if groups.contains(&b) && !groups.contains(&a) {
                    groups.push(a);
                }
            }
            if groups.len() == before {
                break;
            }
        }
        let others: Vec<i64> = s
            .groups
            .iter()
            .filter(|&&(t, g)| groups.contains(&g) && t != cur)
            .map(|&(t, _)| t)
            .collect();
        s.cancelled.extend(others);
        s.failure = Some((message.to_string(), h));
        while s.task_quiet() {
            s.quiet_leave();
        }
        Some(at)
    })
}

/// At a poll whose slice is spent (C544; Fixpt's `sched::preempt_due`):
/// the scheduler's `preempt`, for kc's code to call there and go on, if
/// another task could run and preempting is safe here; else 0. The first
/// task is preempted if another is queued or parked, or a deadline is due,
/// and it is not running one already; another task, if the scheduler's
/// prompt is on its stack, which `preempt` captures up to. Marked quiet
/// until `preempt_done`, so that the scheduler's own code is not
/// preempted meanwhile, nor at the next slice's end.
pub fn preempt_due(now: i64, prompted: &dyn Fn(u64) -> Option<u64>) -> u64 {
    let w = preempt_wanted(now);
    let tag = with(|s| s.tag);
    if w == 1 || (w == 2 && prompted(tag).is_some()) {
        preempt_take()
    } else {
        0
    }
}

/// At a poll whose slice is spent, for a host that looks for the
/// scheduler's prompt itself (the cells machine's `preempt-wanted!`): 0, no
/// preemption; 1, yes; 2, in a task, if the prompt is on its stack. 0 if
/// no `preempt` is set.
pub fn preempt_wanted(now: i64) -> u8 {
    SCHED.with(|s| match s.try_borrow_mut() {
        Ok(mut s) if s.preempt != 0 => s.wanted_how(now),
        _ => 0,
    })
}

/// Whether the current task would be preempted here, `reach` whether the
/// scheduler's prompt is on its stack (Fixpt's `wanted`; the engine's at
/// a poll, the cells machine's `wanted!`), its grace taken.
pub fn wanted(now: i64, reach: bool) -> bool {
    let w = with(|s| s.wanted_how(now));
    w == 1 || (w == 2 && reach)
}

/// Into what may not be preempted; out of it (a grace begins out of the
/// last); the grace taken, whether there was one.
pub fn quiet_enter() {
    with(|s| s.quiet_enter());
}
pub fn quiet_leave() {
    with(|s| s.quiet_leave());
}
pub fn take_grace() -> bool {
    with(|s| s.take_grace())
}

/// The scheduler's prompt tag, and its `preempt`: 0 before either is set.
pub fn tag() -> u64 {
    with(|s| s.tag)
}
pub fn preempt() -> u64 {
    with(|s| s.preempt)
}

/// The scheduler's `preempt`, wanted (`preempt_wanted`), for the host to
/// call at the poll, the task quiet until `preempt_done`.
pub fn preempt_take() -> u64 {
    with(|s| {
        s.quiet_enter();
        s.preempt
    })
}

/// A call of `preempt` at a poll returned: the task may be preempted again,
/// after a slice of its own.
pub fn preempt_done() {
    with(|s| s.quiet_leave());
}

// ------------------------------------------------- a guest's host (C577)

/// A guest's operation (the cells machine's and the engine's, through
/// kayak-rt's syscall `kayak:sched-op/1`): its operands, its room and its
/// answer in an exchange of words `x`, an `i64` flat array of the guest's,
/// as the syscall gives it:
/// - `x[0]` the operation's number (a fixnum, as kc's), `x[1]` `a`, `x[2]` `b`;
/// - `x[3]` the room's first word's address (0, none), `x[4]` its words;
/// - `x[5]` its values' base (`vbase`): the address its heap's first word
///   is to its values, suffix refs' owners counted from it too, which a
///   collection moves (the heap's array itself the syscall's second
///   argument, `guest_op`'s `mem`);
/// - `x[6]`, `x[7]` the symbols `some` and `none` (`TAG`, 12);
/// - `x[8]` the answer.
///
/// The guest's values are its heap's words at their addresses, Fixpt's,
/// which no collection moves while an operation runs (its collector runs
/// at its safepoints only). Room the guest makes: an operation that needs
/// some fails asking for it ([`guest_op`]'s answer), having changed no
/// state (each takes its room first), and is asked again with it.
pub const X_OP: usize = 0;
pub const X_A: usize = 1;
pub const X_B: usize = 2;
pub const X_ROOM: usize = 3;
pub const X_ROOM_WORDS: usize = 4;
pub const X_BASE: usize = 5;
pub const X_SOME: usize = 6;
pub const X_NONE: usize = 7;
pub const X_ANSWER: usize = 8;
/// The exchange's words.
pub const X_WORDS: usize = 9;

const NEED_ROOM: &str = "%sched: room asked of the guest";

struct Guest<'a> {
    x: *mut u64,
    io: &'a dyn Io,
    need: u64,
}

impl Guest<'_> {
    fn get(&self, k: usize) -> u64 {
        raw_word(self.x as u64 + 8 * k as u64)
    }
    fn put(&self, k: usize, w: u64) {
        raw_set(self.x as u64 + 8 * k as u64, w)
    }
}

impl Io for Guest<'_> {
    fn stdin_ready(&self) -> bool {
        self.io.stdin_ready()
    }
    fn read_byte(&self) -> i64 {
        self.io.read_byte()
    }
    fn write_some(&self, fd: i32, bytes: &[u8]) -> std::io::Result<usize> {
        self.io.write_some(fd, bytes)
    }
    fn write_all(&self, fd: i32, bytes: &[u8]) -> i64 {
        self.io.write_all(fd, bytes)
    }
    fn wait_any(&self, until: Option<i64>, input: bool, outs: &[i32]) {
        self.io.wait_any(until, input, outs)
    }
    fn failed(&self, e: &std::io::Error) -> i64 {
        self.io.failed(e)
    }
    fn detail(&self) -> String {
        self.io.detail()
    }
    fn taken(&self, fd: i32, text: &str) -> bool {
        self.io.taken(fd, text)
    }
    fn process_output_ready(&self, p: i64) -> Result<bool, String> {
        self.io.process_output_ready(p)
    }
    fn process_ended(&self, p: i64) -> Result<bool, String> {
        self.io.process_ended(p)
    }
    fn process_news(&self) -> Result<i64, String> {
        self.io.process_news()
    }
    fn process_wait(&self, until: i64, input: bool) {
        self.io.process_wait(until, input)
    }
    fn now(&self) -> i64 {
        self.io.now()
    }
}

impl Host for Guest<'_> {
    fn room(&mut self, words: u64) -> Result<u64, String> {
        let at = self.get(X_ROOM);
        if at != 0 && self.get(X_ROOM_WORDS) >= words {
            self.put(X_ROOM, 0);
            Ok(at)
        } else {
            self.need = words;
            Err(NEED_ROOM.to_string())
        }
    }
    fn operand(&self, k: u64) -> u64 {
        self.get(k as usize)
    }
    /// The guest's collector copies its whole heap: no barrier.
    fn before_store(&self, _at: u64, _new: u64) {}
    fn symbol(&self, name: &str) -> u64 {
        self.get(if name == "some" { X_SOME } else { X_NONE })
    }
    fn suffix_ref_base(&self) -> Option<u64> {
        Some(self.get(X_BASE))
    }
}

std::thread_local! {
    /// The last guest operation's failure, its words.
    static GUEST_FAILURE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// A guest's operation, of the exchange at `x` ([`X_OP`] ...): 0, done, its
/// answer at `X_ANSWER`; `n > 0`, `n` words of room wanted, the guest to ask
/// again with them at `X_ROOM`; -1, failed, its words [`guest_failure`]'s.
/// `mem` the guest's heap's array, its first word's address: its values
/// are taken as `X_BASE` and on, offsets from it.
pub fn guest_op(x: *mut u64, mem: u64, io: &dyn Io) -> i64 {
    let mut g = Guest { x, io, need: 0 };
    OFFSET.set(mem.wrapping_sub(g.get(X_BASE)));
    let r = op(&mut g);
    OFFSET.set(0);
    match r {
        Ok(v) => {
            g.put(X_ANSWER, v);
            0
        }
        Err(_) if g.need > 0 => g.need as i64,
        Err(m) => {
            GUEST_FAILURE.with(|f| *f.borrow_mut() = m);
            -1
        }
    }
}

/// The words the last guest operation failed with.
pub fn guest_failure() -> String {
    GUEST_FAILURE.with(|f| f.borrow().clone())
}

/// The state's words written at `x`, at most `len`: how many there are (a
/// guest whose array is too short asks again with a longer one).
pub fn guest_roots(x: *mut u64, len: usize) -> usize {
    let ws = root_words();
    for (k, &w) in ws.iter().take(len).enumerate() {
        raw_set(x as u64 + 8 * k as u64, w);
    }
    ws.len()
}

/// The state's words, as a guest's collection moved them, read back from
/// `x` (`n` of them, in `guest_roots`' order).
pub fn guest_roots_set(x: *const u64, n: usize) {
    let ws: Vec<u64> = (0..n).map(|k| raw_word(x as u64 + 8 * k as u64)).collect();
    root_words_set(&ws);
}

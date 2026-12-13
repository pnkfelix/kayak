//! Code a program makes and runs (C814; TODO §63 step 6a.4; Fixpt's TODO
//! §97): FX-26's `seal-code`, `native-procedure` and `native-code?` for
//! kc's code, over kayak-jit's code area, in the native convention this
//! runtime declares (`(native-convention)`, kayak-jit's file, Fixpt's at
//! the pin), kept at the boundary alone: kc's own calls keep kc's
//! convention (C451).
//!
//! - **`seal-code`**: a copy of a plain bloblet in the code area, its
//!   reference the value (Fixpt's model: the code bloblet is in the area,
//!   never moving; `bloblet-ref` reads its fields there). Its fields are
//!   roots of the collector, exact, each collection's (`slots`), so that
//!   what made code reads RIP-relatively from them moves with the heap.
//!   Never freed yet: what a code bloblet's fields reach lives as long as
//!   the run (a debt: Fixpt's area is marked and swept).
//! - **A native procedure** is a closure of kc's (kind 8, C412) over the
//!   code: kc's code calls it as any closure, its code `%native-call`,
//!   which calls this module's [`call`]; its field 2, which the
//!   convention's `closures` clause names the code (`code-field 2`), the
//!   code bloblet's reference, so that made code calling it runs the code
//!   itself (`code-always-runs`).
//! - **The call** enters the code on kc's own state (`%r15`, laid out as
//!   kayak-jit's), its code area's fields and routines lent for the call
//!   (`kayak_jit::lend_state`) and given back after; no card table, as
//!   kc's heap's barrier is not one (C815).
//! - **The routines** made code calls: `cons` and `bloblet` this
//!   runtime's, making their objects in kc's heap (C816), where made code's
//!   frames, read by their maps, and the routine's inputs are exact roots
//!   of a collection, as kc's own frames are; `foreign`, which calls a
//!   closure of kc's code (its code no native code), on the same state, a
//!   run nested in this one (`kcrt_call_closure`); `poll`, `overflow` and
//!   `trap` kayak-jit's, which keep to the state alone.
//!
//! **Roots while made code runs.** kc's frames are a run of words, each a
//! value or reaching no object, scanned whole (kayak-heap's
//! `with_native_frames`); made code's are read by their maps (kayak-jit's
//! `traced_slots`). Each routine that may collect keeps made code's
//! frames (and, for `foreign`, the kc frames outside them, from the stack
//! pointer of `kc_native_call`'s wrapper to the run's base) in `HELD`,
//! exact roots of this runtime's, a stack as calls nest.

use std::cell::RefCell;
use std::sync::Mutex;

use crate::{B_HI, B_NEXT, TAG_BLOBLET, TAG_MASK, TAG_PAIR, layout, set, word};

/// The collector's block's words for the stack: the run's base, and a heap
/// routine's stack pointer (kcrt-core's `heap.rs`).
const B_STACK: usize = 2;
const B_SP: usize = 6;

/// The code bloblets sealed, each its suffix and its count of fields (the
/// trailer counted): every thread's, as code is the process's.
static SEALED: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

/// Each sealed field's slot, by its address (the area's writable view): an
/// exact root, as a global's cell is.
pub(crate) fn slots(f: &mut dyn FnMut(usize)) {
    let sealed = SEALED.lock().unwrap_or_else(|e| e.into_inner());
    for &(suffix, fields) in sealed.iter() {
        // Slot 1 is the trailer; fields 0 on are slots 2 on.
        for k in 2..=fields {
            f(suffix - 8 * k);
        }
    }
}

std::thread_local! {
    /// While a routine of made code's makes room: the words its frames
    /// hold as values, and the routine's inputs.
    static HELD: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// The runtime's slots off the heap, a collection's exact roots: the
/// scheduler's, the sealed fields, and what made code holds while one of
/// its routines makes room.
pub(crate) fn roots(f: &mut dyn FnMut(usize)) {
    kayak_heap::sched::roots(f);
    slots(f);
    HELD.with(|h| h.borrow().iter().for_each(|&at| f(at)));
}

/// Room for `n` words in kc's heap, for a routine made code called on
/// state `state`: taken from what kc's code left (its block's next word
/// and end, which its heap routine's wrapper keeps), or made, the words
/// `held` and `inputs` exact roots while it is, as the native frames and
/// the routine's own inputs; the heap after it the block's, which
/// `kc_native_call`'s wrapper makes kc's code's.
fn room(state: usize, n: usize, held: &[usize], inputs: &mut [u64]) -> Result<u64, String> {
    let block = state + BLOCK_AT;
    let (next, hi) = (
        word((block + 8 * B_NEXT) as u64),
        word((block + 8 * B_HI) as u64),
    );
    let bytes = 8 * n as u64;
    if next.checked_add(bytes).is_some_and(|e| e <= hi) {
        set((block + 8 * B_NEXT) as u64, next + bytes);
        return Ok(next);
    }
    let at = inputs.as_mut_ptr() as usize;
    holding(
        held.iter()
            .copied()
            .chain((0..inputs.len()).map(|k| at + 8 * k)),
        || crate::heap::words(block as *mut u64, n as u64),
    )
}

/// `f` run with the words at `slots` exact roots too, as well as those
/// held already (a call nested in another's).
pub(crate) fn holding<R>(slots: impl Iterator<Item = usize>, f: impl FnOnce() -> R) -> R {
    let mark = HELD.with(|h| {
        let mut h = h.borrow_mut();
        let mark = h.len();
        h.extend(slots);
        mark
    });
    let r = f();
    HELD.with(|h| h.borrow_mut().truncate(mark));
    r
}

/// The `foreign` routine (`(foreign (in (closure rbx) (count r10)
/// (arguments …)) (out rax) (may-collect))`) for a closure of kc's code:
/// called on `args` on the state, a run nested in this one
/// (`kcrt_call_closure`), the native frames (`held`) and kc's frames
/// outside them (from `kc_native_call`'s wrapper's stack pointer to the
/// run's base as they were) exact roots while it runs.
///
/// A debt (TODO §63 6a.4): a failure or an abort in the closure's run
/// goes to a prompt outside the native frames, past this runtime's and
/// kayak-jit's Rust frames, the state still lent.
fn foreign(state: usize, closure: u64, args: &[u64], held: &[usize]) -> Result<u64, String> {
    if closure & TAG_MASK != TAG_BLOBLET
        || crate::kind(closure) != u64::from(layout::kind("closure"))
    {
        return Err(format!(
            "native code: called something not a procedure ({closure:#x}, header {:#x})",
            if closure & TAG_MASK == TAG_BLOBLET {
                crate::header(closure)
            } else {
                0
            }
        ));
    }
    let block = state + BLOCK_AT;
    let (sp, base) = (
        word((block + 8 * B_SP) as u64) as usize,
        word((block + 8 * B_STACK) as u64) as usize,
    );
    let mut a = [0u64; 8];
    a[..args.len()].copy_from_slice(args);
    let outer = (sp..base).step_by(8);
    holding(held.iter().copied().chain(outer), || {
        // SAFETY: kc's code's closure, called on its own state, its heap's
        // next word and end the block's, the run's words kept and given
        // back by the wrapper.
        Ok(unsafe { kcrt_call_closure(state, closure, a.as_ptr()) })
    })
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
unsafe extern "C" {
    /// A closure of kc's code called on state `state` with the eight words
    /// at `args` (the first six in registers, the rest in the state's words
    /// from 752, as kc's code passes them), a run nested in the one the
    /// state has (its base, `kc_run_base` and the collector's, and a heap
    /// routine's stack pointer, kept and given back); the heap's next word
    /// and end from the collector's block and back into it after.
    fn kcrt_call_closure(state: usize, closure: u64, args: *const u64) -> u64;
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
unsafe fn kcrt_call_closure(_: usize, _: u64, _: *const u64) -> u64 {
    panic!("native code: none on this machine")
}

// `kcrt_call_closure`: Rust's callee-saved registers pushed, then the
// state's 672 (`kc_run_base`), 704 (the collector's stack base) and 736 (a
// heap routine's stack pointer), so the stack is 16-byte aligned at the
// call, as `kc_call2`'s is.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
std::arch::global_asm!(
    ".globl kcrt_call_closure",
    ".p2align 4",
    "kcrt_call_closure:",
    "push rbp",
    "mov rbp, rsp",
    "push rbx",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "push qword ptr [rdi + 672]",
    "push qword ptr [rdi + 704]",
    "push qword ptr [rdi + 736]",
    "mov r15, rdi",
    "mov r10, rsi",
    "mov r11, rdx",
    "mov rax, [r11 + 48]",
    "mov [r15 + 752], rax",
    "mov rax, [r11 + 56]",
    "mov [r15 + 760], rax",
    "mov rdi, [r11]",
    "mov rsi, [r11 + 8]",
    "mov rdx, [r11 + 16]",
    "mov rcx, [r11 + 24]",
    "mov r8, [r11 + 32]",
    "mov r9, [r11 + 40]",
    "mov r12, [r15 + 728]",
    "mov r13, [r15 + 696]",
    "mov [r15 + 704], rsp",
    "mov [r15 + 672], rsp",
    "call [r10 - 28]",
    "mov [r15 + 728], r12",
    "mov [r15 + 696], r13",
    "pop qword ptr [r15 + 736]",
    "pop qword ptr [r15 + 704]",
    "pop qword ptr [r15 + 672]",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rbx",
    "pop rbp",
    "ret",
);

/// The barrier's routine (C819; the convention's `(barrier (before-store
/// (entry state remember) (in (slot r11) (value r9)) (keeps general))
/// …)`, kcrt's `native-x86_64.conv`): what kc's code's `kc_remember` does,
/// the heap told of `new` about to be stored in the slot at `slot`, which
/// still holds the old value. Called by [`kcrt_made_remember`].
extern "C" fn made_remember(slot: u64, new: u64) {
    crate::heap::before_store(slot, new);
}

// `kcrt_made_remember`, the routine made code calls through the state's
// word 584 (`remember`) where none of its skips held: every general
// register kept (`keeps general`), the stack aligned for the call whatever
// it was (a leaf's store, no frame made), the slot in `r11`, the value in
// `r9`.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
std::arch::global_asm!(
    ".globl kcrt_made_remember",
    ".p2align 4",
    "kcrt_made_remember:",
    "push rax",
    "push rcx",
    "push rdx",
    "push rsi",
    "push rdi",
    "push r8",
    "push r9",
    "push r10",
    "push r11",
    "push rbx",
    "mov rbx, rsp",
    "and rsp, -16",
    "mov rdi, r11",
    "mov rsi, r9",
    "call {remember}",
    "mov rsp, rbx",
    "pop rbx",
    "pop r11",
    "pop r10",
    "pop r9",
    "pop r8",
    "pop rdi",
    "pop rsi",
    "pop rdx",
    "pop rcx",
    "pop rax",
    "ret",
    remember = sym made_remember,
);

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
unsafe extern "C" {
    fn kcrt_made_remember();
}

/// The state's word the convention names `remember` (kcrt's
/// `native-x86_64.conv`): the barrier routine's entry. `marking`, 1216,
/// is kc's own (`heap::know_marking`).
const REMEMBER: usize = 584;

/// The `cons` routine (the convention's `(cons (in (car rdi) (cdr rsi))
/// (out rax) (may-collect))`): a pair in kc's heap.
fn cons(state: usize, car: u64, cdr: u64, held: &[usize]) -> Result<u64, String> {
    let mut v = [car, cdr];
    let at = room(state, 2, held, &mut v)?;
    set(at, v[0]);
    set(at + 8, v[1]);
    Ok(at + TAG_PAIR)
}

/// The `bloblet` routine (`(makes (kind bloblet) (trailer 1) zeroed)
/// (traps-when-refused 3)`): a plain bloblet in kc's heap of `bytes`
/// suffix bytes and `fields` fields, each the fixnum 0, its suffix zeroed;
/// sizes the header cannot say refused, as kayak-jit's and Fixpt's are.
fn bloblet(state: usize, bytes: u64, fields: u64, held: &[usize]) -> Result<u64, String> {
    let size = |w: u64, most: u64| {
        (w & TAG_MASK == crate::TAG_FIXNUM && (w as i64) >= 0 && (w >> layout::TAG_BITS) < most)
            .then_some((w >> layout::TAG_BITS) as usize)
    };
    let (Some(b), Some(f)) = (size(bytes, 1 << 32), size(fields, (1 << 18) - 1)) else {
        let n = |w: u64| (w as i64) >> layout::TAG_BITS;
        return Err(format!(
            "bloblet: no bloblet of {} bytes and {} fields",
            n(bytes),
            n(fields)
        ));
    };
    // The header, the fields, the trailer (counted a field), the suffix.
    let suffix = b.div_ceil(8);
    let at = room(state, f + 2 + suffix, held, &mut [])?;
    set(
        at,
        layout::value::make_header(layout::kind("bloblet"), f + 1, b),
    );
    for k in 1..=f {
        set(at + 8 * k as u64, 0);
    }
    let trailer = at + 8 * (f + 1) as u64;
    set(
        trailer,
        layout::tag("trailer") | ((f as u64 + 1) << layout::TAG_BITS),
    );
    for i in 0..suffix {
        set(trailer + 8 + 8 * i as u64, 0);
    }
    Ok(trailer + 8 + TAG_BLOBLET)
}

/// `(native-code?)`: whether this machine runs the code a program makes.
pub(crate) fn native_code() -> bool {
    kayak_jit::native_code()
}

/// `(seal-code b)`: a copy of plain bloblet `b` in the code area, its
/// suffix frozen, its fields as they were, its reference.
pub(crate) fn seal(b: u64) -> Result<u64, String> {
    if !native_code() {
        return Err("seal-code: this machine runs no native code".to_string());
    }
    let p = (b.wrapping_sub(TAG_BLOBLET)) as usize;
    let h = match (b & TAG_MASK == TAG_BLOBLET)
        .then(|| kayak_heap::header_of_suffix(p, |a| word(a as u64)))
        .flatten()
    {
        Some(h) => word(h as u64),
        None => return Err("seal-code: expected a bloblet".to_string()),
    };
    if layout::value::header_is_large(h) {
        return Err("seal-code: a bloblet too large to seal".to_string());
    }
    let kind = layout::value::header_kind(h);
    let fields = layout::H_FIELDS.get(h) as usize;
    let bytes = layout::value::header_bytes(h);
    let frozen = layout::H_FIELDS_FROZEN.get(h) != 0;
    let slots: Vec<u64> = (1..=fields).map(|k| word((p - 8 * k) as u64)).collect();
    let suffix: Vec<u8> = (0..bytes)
        .map(|i| (word((p + (i & !7)) as u64) >> (8 * (i & 7))) as u8)
        .collect();
    let code = kayak_jit::seal(kind, &slots, frozen, &suffix);
    let r = code.reference();
    SEALED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(((r - TAG_BLOBLET) as usize, fields));
    Ok(r)
}

/// Where kc's collector's block is in its state (`kc_gc`, the state's
/// words from 688).
const BLOCK_AT: usize = 688;

/// kc's state block, from its collector's block.
fn state_of(block: *mut u64) -> usize {
    block as usize - BLOCK_AT
}

/// The cards' base lent to made code: not canonical on x86_64, so any card
/// mark through it faults.
const NO_CARDS: u64 = 1 << 63;

/// Where kc's code puts a native call's closure and arguments: the state's
/// words for arguments past the sixth (x64.kfx's `x64-state-args`).
const CALL_WORDS: usize = 752;

/// A native procedure's call, `%native-call`: its closure (the code's
/// reference) and its `n` arguments in the state's words from
/// [`CALL_WORDS`], read before anything runs; the code's answer, or why it
/// failed, as Fixpt's machines say its traps.
pub(crate) fn call(n: u64, block: *mut u64) -> Result<u64, String> {
    let state = state_of(block);
    let n = (n >> layout::TAG_BITS) as usize;
    let at = |k: usize| word((state + CALL_WORDS + 8 * k) as u64);
    let closure = at(0);
    let args: Vec<u64> = (1..=n).map(at).collect();
    if args.len() > 8 {
        return Err(
            "native code: a call of more than eight arguments, which kayak cannot yet make"
                .to_string(),
        );
    }
    // Field 2, at -20 from the value (its tag counted), as kc's code stores it.
    let code = word(closure.wrapping_sub(20));
    kayak_jit::set_lent_routines(cons, bloblet, foreign);
    // What made code holds a root of every collection while it runs: a
    // built program's scheduler may not have made this runtime's slots
    // known yet (its first operation does).
    kayak_heap::roots::runtime_slots(Some(roots));
    let lent = kayak_jit::lend_state(state)
        .ok_or_else(|| "native-procedure: this machine runs no native code".to_string())?;
    // No card table (`docs/requests/fixpt-runtime-chosen-barrier.md`,
    // C815): kc's heap remembers slots before a store, with the value
    // overwritten while a cycle marks, which a card marked after it cannot
    // give back. So the cards' base is no address: a card mark (code made
    // under kayak-jit's convention, the second kc supports) faults rather
    // than writing anywhere.
    crate::set((state + kayak_jit::state::CARDS) as u64, NO_CARDS);
    // kc's barrier (C819), for code made under kcrt's own convention: its
    // routine's entry, and the marking word's address its skips read.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    crate::set(
        (state + REMEMBER) as u64,
        kcrt_made_remember as unsafe extern "C" fn() as usize as u64,
    );
    crate::heap::know_marking(state as *mut u64);
    let delta = word((state + kayak_jit::state::DELTA) as u64);
    let entry = code.wrapping_add(delta) as usize;
    let r = kayak_jit::call_on(state, closure, entry, &args);
    kayak_jit::restore_state(state, lent);
    match r {
        Ok(w) => Ok(w),
        Err(kayak_jit::Trap::Kind(k)) => Err(match k {
            1 => "evaluation step limit exceeded",
            2 => "stack overflow",
            3 => "a primitive failed",
            4 => "car or cdr of a non-pair",
            5 => "division by zero",
            _ => "native code trapped, of a kind the convention does not declare",
        }
        .to_string()),
        Err(kayak_jit::Trap::Failed(m)) => Err(m),
        Err(kayak_jit::Trap::Routine(r)) => Err(format!(
            "native code called the `{r}` routine, which kc's runtime does not have yet (C814)"
        )),
    }
}

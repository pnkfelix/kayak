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

use std::sync::Mutex;

use crate::{TAG_BLOBLET, TAG_MASK, layout, word};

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

/// The runtime's slots off the heap, a collection's exact roots: the
/// scheduler's and the sealed fields.
pub(crate) fn roots(f: &mut dyn FnMut(usize)) {
    kayak_heap::sched::roots(f);
    slots(f);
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

/// kc's state block, from its collector's block (`kc_gc`, the state's
/// words from 688).
fn state_of(block: *mut u64) -> usize {
    block as usize - 688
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
    let lent = kayak_jit::lend_state(state)
        .ok_or_else(|| "native-procedure: this machine runs no native code".to_string())?;
    // No card table (`docs/requests/fixpt-runtime-chosen-barrier.md`,
    // C815): kc's heap remembers slots before a store, with the value
    // overwritten while a cycle marks, which a card marked after it cannot
    // give back. So the cards' base is no address: a card mark faults
    // rather than writing anywhere.
    crate::set((state + kayak_jit::state::CARDS) as u64, NO_CARDS);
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

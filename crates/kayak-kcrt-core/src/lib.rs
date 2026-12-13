//! The runtime of kc's native code (`docs/research/kc.md`), grown with kc's
//! steps, as Ghuloum's is: a `main` that runs the program's `kc_entry` and
//! writes the value it gives, in Fixpt's format (`fixpt-heap`'s `value.rs`),
//! as Fixpt writes it (`fixpt-runtime`'s `print.rs`). Step 1: fixnums (three
//! tag bits, tag 0, the value above them). Step 2: immediates (tag 3, a kind
//! in the five bits above it, a payload from bit 8). Step 3: a failure,
//! `kc_fail`, said as Fixpt says it. Step 7: the heap, given to `kc_entry`,
//! and pairs (tag 1, the address of a cell of two words) written as lists.
//! Step 8: a program of many forms, each top-level expression's value
//! written by `kc_show`, called by kc's code, on a line of its own.
//! Step 9: closures, bloblets (tag 4) of Fixpt's layout, written by their
//! kind. Step 11: strings and symbols (C421), of Fixpt's layout too
//! (`fixpt-heap`'s `make_string`, `intern`): a string's words its length
//! and its code points, two a word; a symbol's fields its name, its hash and
//! its global slot. What kc's code makes of them past a literal (a
//! string appended, a substring, an append's pairs) is made here, in kc's
//! own heap, which is collected (C455; since C541 the shared heap's,
//! `heap.rs`): a routine that makes one is given its arguments where a
//! collection finds them. A symbol is
//! this runtime's own, interned for the run, as Fixpt's symbol table keeps
//! each symbol for its heap's life.
//!
//! kc's code is called through `extern "C"`: the one place here that is
//! not safe Rust.
//!
//! The routines alone (C452): `kayak-kcrt` adds a built program's `main`
//! and state; kayak-rt links this crate into a KFX program (kc), whose
//! syscall `kayak:kc-routine/1` gives each routine's address by name, so
//! that kc's code run in process (`kc run`) calls these same routines. A
//! routine that fails ends a built program (`failed`); in process its
//! variant (`routine`'s, `here_…`) keeps the words and answers 0, and the
//! code goes back to the trampoline (x64.kfx's `kc_failed`), as Fixpt's
//! call-outs keep their message and say they failed.
#![allow(unsafe_code)]

mod heap;
mod made;
mod sched;
mod stdio;
pub use heap::{B_CELLS_HI, B_CELLS_LO, B_HI, B_NEXT, Heap, collections, done};
pub use sched::{run_ended, start_workers};

// Fixpt's tags, immediates and kinds, from kayak-layout's table, Fixpt's
// own (TODO §56, step 1), under this crate's names.
use kayak_layout as layout;
const TAG_MASK: u64 = layout::TAG_MASK;
const TAG_FIXNUM: u64 = layout::tag("fixnum");
const TAG_PAIR: u64 = layout::tag("pair");
const TAG_IMMEDIATE: u64 = layout::tag("immediate");
const TAG_BLOBLET: u64 = layout::tag("bloblet");
const IMM_SHIFT: u32 = layout::TAG_BITS;
const IMM_MASK: u64 = 0b1_1111;
const IMM_PAYLOAD_SHIFT: u32 =
    (Value::char('\u{1}').raw() ^ Value::char('\0').raw()).trailing_zeros();
use kayak_heap::num::Wide;
use kayak_heap::write::{put_char, put_string};
use layout::value::Value;
/// An immediate's subtag, as Fixpt's `Value` makes its word.
const fn subtag(v: Value) -> u64 {
    (v.raw() >> IMM_SHIFT) & IMM_MASK
}
const IMM_FALSE: u64 = subtag(Value::FALSE);
const IMM_TRUE: u64 = subtag(Value::TRUE);
const IMM_NULL: u64 = subtag(Value::NULL);
const IMM_UNIT: u64 = subtag(Value::UNIT);
const IMM_CHAR: u64 = subtag(Value::char('\0'));

/// A pair's car and cdr.
fn pair(v: u64) -> (u64, u64) {
    let p = (v - TAG_PAIR) as *const u64;
    // SAFETY: a pair's value is its cell's address, tag 1, a cell of two
    // words kc's code made on the heap, which lives as long as the run.
    unsafe { (*p, *p.add(1)) }
}

/// A value as Fixpt writes it.
pub fn written(v: u64) -> String {
    let mut out = String::new();
    put(&mut out, v);
    out
}

/// A list as Fixpt writes it (`print.rs`'s `put`): its elements, and a
/// tail that is not a list after ` . `.
fn put(out: &mut String, v: u64) {
    // A vector (C470), as Fixpt writes one: `#(`, its elements, `)`.
    if v & TAG_MASK == TAG_BLOBLET && kind(v) == KIND_VECTOR {
        out.push_str("#(");
        let n = vector_length(v);
        for k in 0..n {
            if k > 0 {
                out.push(' ');
            }
            put(out, word(v - TAG_BLOBLET - 8 * (n + 1) + 8 * k));
        }
        out.push(')');
        return;
    }
    if v & TAG_MASK != TAG_PAIR {
        out.push_str(&atom(v));
        return;
    }
    out.push('(');
    let (car, mut rest) = pair(v);
    put(out, car);
    loop {
        if rest == null() {
            break;
        }
        if rest & TAG_MASK == TAG_PAIR {
            let (a, d) = pair(rest);
            out.push(' ');
            put(out, a);
            rest = d;
        } else {
            out.push_str(" . ");
            put(out, rest);
            break;
        }
    }
    out.push(')');
}

const fn null() -> u64 {
    (IMM_NULL << IMM_SHIFT) | TAG_IMMEDIATE
}

// ------------------------------------------------------------ objects

const KIND_STRING: u64 = layout::kind("string") as u64;
const KIND_SYMBOL: u64 = layout::kind("symbol") as u64;
const KIND_CLOSURE: u64 = layout::kind("closure") as u64;
const KIND_BOX: u64 = layout::kind("box") as u64;
const KIND_BLOBLET: u64 = layout::kind("bloblet") as u64;
const KIND_SUM: u64 = layout::kind("sum") as u64;
const KIND_PRODUCT: u64 = layout::kind("product") as u64;
const TAG_HEADER: u64 = layout::tag("header");
const TAG_TRAILER: u64 = layout::tag("trailer");

fn word(addr: u64) -> u64 {
    // SAFETY: an address kc's code or this runtime made an object at, the
    // object's own words, which live as long as the run.
    unsafe { *(addr as *const u64) }
}

/// A bloblet's header (its suffix's address `v - 4`): the word before it,
/// or, before that, a trailer saying how far back the header is.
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

/// Whether closure `v` is a continuation's (C620): of one free value, its
/// copy, a bloblet of the continuation's kind (`captured`).
fn continuation_closure(v: u64) -> bool {
    let free = word(v - TAG_BLOBLET - 32);
    (header(v) >> 14) & 0x3ffff == 4
        && free & TAG_MASK == TAG_BLOBLET
        && kind(free) == KIND_CONTINUATION
}

#[cfg(not(target_endian = "little"))]
compile_error!(
    "a string's code points are read as one `[u32]`: memory's order on a little-endian machine alone"
);

/// A string's code points (C536): its suffix's count, then the points,
/// two a word, the first in the low half, so one `[u32]` in memory.
fn string_points(v: u64) -> &'static [u32] {
    let p = v - TAG_BLOBLET;
    let n = word(p) as usize;
    // SAFETY: a string's suffix, its count then `n` points, within its
    // object, which nothing writes and which lives while kc's code holds
    // it (a collection moves it only where no routine is reading it).
    unsafe { std::slice::from_raw_parts((p + 8) as *const u32, n) }
}

/// A string's text, for what Rust takes as text (a failure's message, a
/// symbol's name).
fn string_text(v: u64) -> String {
    string_points(v)
        .iter()
        .map(|&c| char::from_u32(c).unwrap_or('\u{fffd}'))
        .collect()
}

/// String `ps`'s words written at `at`, room `heap::words` gave for them.
fn write_string(at: u64, ps: &[u32]) -> u64 {
    for (k, &x) in string_words(ps).iter().enumerate() {
        set(at + 8 * k as u64, x);
    }
    at + 8 + TAG_BLOBLET
}

/// Words this runtime makes, as long as the run: a symbol and its name.
fn made(words: Vec<u64>) -> u64 {
    Vec::leak(words).as_ptr() as u64
}

fn set(addr: u64, w: u64) {
    // SAFETY: a word of room `heap::words` gave in kc's heap, live and
    // writable for the run.
    unsafe { *(addr as *mut u64) = w }
}

/// Argument `k` of a routine that makes something in kc's heap (C455):
/// from the stack word its wrapper put it in (x64.kfx's
/// `x64-heap-routine`), which the collector moves, so read after room is
/// had.
fn arg(args: *const u64, k: u64) -> u64 {
    word(args as u64 + 8 * k)
}

/// A string of `s`, in this runtime's own memory: a symbol's name.
fn make_string(s: &str) -> u64 {
    made(string_words(&points_of(s))) + 8 + TAG_BLOBLET
}

/// A Rust text's code points.
fn points_of(s: &str) -> Vec<u32> {
    s.chars().map(|c| c as u32).collect()
}

/// A string of `s` in kc's heap (C455), its block's.
fn string_in(block: *mut u64, s: &str) -> Result<u64, String> {
    points_in(block, &points_of(s))
}

/// A string of code points `ps` in kc's heap, its block's: written there
/// whole, its words kayak-rt's strings' (`kayak_heap::text`, C536).
fn points_in(block: *mut u64, ps: &[u32]) -> Result<u64, String> {
    let w = string_words(ps);
    let at = heap::words(block, w.len() as u64)?;
    for (k, &x) in w.iter().enumerate() {
        set(at + 8 * k as u64, x);
    }
    Ok(at + 8 + TAG_BLOBLET)
}

/// A string's words, as Fixpt lays one out (`kayak_heap::text`): a header
/// of kind 1, its words all suffix; the count; the code points, two a
/// word.
fn string_words(ps: &[u32]) -> Vec<u64> {
    let mut w = vec![0; kayak_heap::text::string_words(ps.len())];
    kayak_heap::text::fill_string(ps, &mut w);
    w
}

/// The symbols, by name: the process's, one table every thread interns
/// in (C467, TODO §55 item 3; K8), so that a name is one symbol whichever
/// thread made it, as `symbol=?` (identity) and FX-26's processes, which
/// send symbols, need, and as the image's cells of quoted symbols
/// (`kcy_…`, x64.kfx's `x64-emit-symbol`), which every thread running it
/// reads, assume. It was a thread's own. A symbol is made under the lock,
/// so two threads interning one name at once get one. Interning is rare
/// (once per quoted name per image, and each `string->symbol`), so a lock,
/// not yet a cache per thread. Symbols live in kcrt's own memory, outside
/// kc's heap, never moved; into the shared heap with §55 item 2.
static SYMBOLS: std::sync::Mutex<Option<std::collections::HashMap<String, u64>>> =
    std::sync::Mutex::new(None);

/// A symbol of the name string `s`, the one of that name: as Fixpt's
/// `intern` makes one, its fields its name, its hash (FNV-1a, a fixnum) and
/// a global slot (none here, -1), and a trailer.
#[unsafe(no_mangle)]
pub extern "C" fn kc_intern(s: u64) -> u64 {
    let name = string_text(s);
    let mut table = SYMBOLS.lock().unwrap_or_else(|e| e.into_inner());
    let t = table.get_or_insert_with(std::collections::HashMap::new);
    {
        if let Some(&v) = t.get(&name) {
            return v;
        }
        // kayak-rt's tags' too (`kayak_heap::text`, C536), a fixnum.
        let hash = (kayak_heap::text::symbol_hash(&name) << 3) as u64;
        let name_v = make_string(&name);
        // Header (kind 2, four fields with the trailer), the fields, the
        // trailer four back to the header; the value past it.
        let w = vec![
            TAG_HEADER | (KIND_SYMBOL << 3) | (4 << 14),
            name_v,
            hash,
            (-1i64 << 3) as u64,
            TAG_TRAILER | (4 << 3),
        ];
        let v = made(w) + 40 + TAG_BLOBLET;
        t.insert(name, v);
        v
    }
}

#[cfg(test)]
mod symbols_shared {
    use super::*;

    /// One name, one symbol, whichever thread interns it (C467, TODO §55
    /// item 3): eight threads interning the same names at once.
    #[test]
    fn a_name_is_one_symbol_across_threads() {
        let names: Vec<String> = (0..64).map(|k| format!("sym-{k}")).collect();
        let seen: Vec<Vec<u64>> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..8)
                .map(|_| {
                    sc.spawn(|| {
                        names
                            .iter()
                            .map(|n| kc_intern(make_string(n)))
                            .collect::<Vec<u64>>()
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for s in &seen[1..] {
            assert_eq!(s, &seen[0]);
        }
        // And each its own name's.
        for (n, &v) in names.iter().zip(&seen[0]) {
            assert_eq!(&string_text(kc_symbol_to_string(v)), n);
        }
    }
}

fn boolean(b: bool) -> u64 {
    if b {
        (IMM_TRUE << IMM_SHIFT) | TAG_IMMEDIATE
    } else {
        (IMM_FALSE << IMM_SHIFT) | TAG_IMMEDIATE
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kc_string_eq(a: u64, b: u64) -> u64 {
    boolean(string_points(a) == string_points(b))
}

#[unsafe(no_mangle)]
pub extern "C" fn kc_string_lt(a: u64, b: u64) -> u64 {
    boolean(string_points(a) < string_points(b))
}

fn string_appended(args: *const u64, block: *mut u64) -> Result<u64, String> {
    // Room first, its arguments read after (the collector may move them).
    let n = string_points(arg(args, 0)).len() + string_points(arg(args, 1)).len();
    let at = heap::words(block, kayak_heap::text::string_words(n) as u64)?;
    let ps: Vec<u32> = [string_points(arg(args, 0)), string_points(arg(args, 1))].concat();
    Ok(write_string(at, &ps))
}

/// `string-append` of its two arguments, in kc's heap (C455), as each
/// routine that makes something there is called: its arguments' stack
/// words and the block (x64.kfx's `x64-heap-routine`).
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_string_append(args: *const u64, block: *mut u64) -> u64 {
    string_appended(args, block).unwrap_or_else(|m| failed(&m))
}

fn substring_of(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let n = string_points(arg(args, 0)).len();
    let (i, j) = ((arg(args, 1) as i64) >> 3, (arg(args, 2) as i64) >> 3);
    if i < 0 || j < i || j as usize > n {
        return Err("substring range out of bounds".to_string());
    }
    let at = heap::words(
        block,
        kayak_heap::text::string_words((j - i) as usize) as u64,
    )?;
    let ps = string_points(arg(args, 0))[i as usize..j as usize].to_vec();
    Ok(write_string(at, &ps))
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_substring(args: *const u64, block: *mut u64) -> u64 {
    substring_of(args, block).unwrap_or_else(|m| failed(&m))
}

/// `(%sched n a b)` (C544): the scheduler's operation `n` on `a` and `b`
/// (`sched.rs`), in kc's heap where it makes something.
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_sched(args: *const u64, block: *mut u64) -> u64 {
    sched::op(args, block).unwrap_or_else(|m| failed(&m))
}

/// In process, its value in `%rax` and whether it failed in `%rdx`: its
/// value may be 0 (a fixnum 0), which says a failure of the other
/// routines (x64.kfx's `x64-may-fail-in-rdx`).
#[repr(C)]
pub struct Answered {
    value: u64,
    failed: u64,
}

/// At a poll whose slice is spent (C544, x64.kfx's `kc_poll`): the
/// scheduler's `preempt` to call, or 0.
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_preempt_due(state: *const u64) -> u64 {
    sched::preempt_due(state)
}

/// Its call returned.
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_preempt_done() {
    sched::preempt_done()
}

extern "C" fn here_sched(args: *const u64, block: *mut u64) -> Answered {
    HERE.set(true);
    let r = sched::op(args, block);
    HERE.set(false);
    match r {
        Ok(value) => Answered { value, failed: 0 },
        Err(m) => Answered {
            value: failed_here(m),
            failed: 1,
        },
    }
}

/// A symbol's name: its field 0, the string it was made of.
#[unsafe(no_mangle)]
pub extern "C" fn kc_symbol_to_string(v: u64) -> u64 {
    word(v - TAG_BLOBLET - 40 + 8)
}

/// A bytevector's length (C529), its suffix's first word (Fixpt's, C534),
/// a fixnum.
#[unsafe(no_mangle)]
pub extern "C" fn kc_bytevector_length(v: u64) -> u64 {
    word(v - TAG_BLOBLET) << 3
}

/// Bytevector `v`'s byte at fixnum `i`, plus one, a fixnum (kc's code
/// takes the one off), or the index's failure: answered plus one so that
/// in process a failure's 0 is no byte's.
fn bytevector_u8_ref(v: u64, i: u64) -> Result<u64, String> {
    let n = word(v - TAG_BLOBLET);
    let k = (i as i64) >> 3;
    if i & TAG_MASK != TAG_FIXNUM || k < 0 || k as u64 >= n {
        return Err(format!("bytevector index out of range (length {n})"));
    }
    // SAFETY: a bytevector's suffix, its length then its `n` bytes,
    // within its object, alive for the run.
    let b = unsafe { *((v - TAG_BLOBLET + 8 + k as u64) as *const u8) };
    Ok((b as u64 + 1) << 3)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_bytevector_u8_ref(v: u64, i: u64) -> u64 {
    bytevector_u8_ref(v, i).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_bytevector_u8_ref(v: u64, i: u64) -> u64 {
    bytevector_u8_ref(v, i).unwrap_or_else(failed_here)
}

// ------------------------------------------------------------ bloblets

/// FX-26's bloblets (§63 step 6a, C746), as Fixpt's runtime has them
/// (`fixpt-runtime`'s `%make-bloblet`, `%bloblet-byte`, ...): a bloblet the
/// program made is of kind `bloblet` (32, an array's), its fields before
/// its suffix, field `i` the `i + 2`th word back (the trailer the first),
/// its suffix its bytes.
const PLAIN_BLOBLET: u64 = layout::kind("bloblet") as u64;

/// The main header of bloblet `v`'s object (a value tagged `100`), as
/// Fixpt finds it (`kayak_heap::header_of_suffix`).
fn bloblet_header_at(v: u64) -> u64 {
    let p = (v - TAG_BLOBLET) as usize;
    kayak_heap::header_of_suffix(p, |a| word(a as u64)).map_or(0, |h| h as u64)
}

/// `(make-bloblet BYTES F...)`'s object (Fixpt's `%make-bloblet`): `bytes`
/// a fixnum of 0 to 4 GiB, `n` fields (a fixnum) and a trailer, the fields
/// 0 (kc's code stores each after, through its barrier), the suffix zero.
fn bloblet_made(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let (b, n) = (arg(args, 0), arg(args, 1));
    let bytes = (b as i64) >> 3;
    if b & TAG_MASK != TAG_FIXNUM || !(0..=u32::MAX as i64).contains(&bytes) {
        return Err("a bloblet's suffix is 0 to 4 GiB".to_string());
    }
    let f = ((n as i64) >> 3) as u64 + 1;
    if f > layout::H_FIELDS.max() {
        return Err("a bloblet's field count must be non-negative".to_string());
    }
    bloblet_object(block, PLAIN_BLOBLET, f, bytes as u64)
}

/// A bloblet of kind `kind` in kc's heap: `f` fields, the last its
/// trailer, the others 0 (fixnums), and `bytes` of suffix, zero.
fn bloblet_object(block: *mut u64, kind: u64, f: u64, bytes: u64) -> Result<u64, String> {
    let words = 1 + f + bytes.div_ceil(8);
    let at = heap::words(block, words)?;
    set(
        at,
        layout::value::make_header(kind as u8, f as usize, bytes as usize),
    );
    for k in 1..words {
        set(at + 8 * k, 0);
    }
    set(at + 8 * f, layout::T_DISTANCE.put(TAG_TRAILER, f));
    Ok(at + 8 * (1 + f) + TAG_BLOBLET)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_make_bloblet(args: *const u64, block: *mut u64) -> u64 {
    bloblet_made(args, block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_make_bloblet(args: *const u64, block: *mut u64) -> u64 {
    bloblet_made(args, block).unwrap_or_else(failed_here)
}

/// `bloblet-bytes`: its suffix's length, a fixnum.
#[unsafe(no_mangle)]
pub extern "C" fn kc_bloblet_bytes(v: u64) -> u64 {
    layout::value::header_bytes(word(bloblet_header_at(v))) as u64 * 8
}

/// `bloblet-byte`: byte `i` of the suffix, plus one, a fixnum (as
/// `bytevector-u8-ref`'s, so that a failure's 0 is no byte's).
fn bloblet_byte(v: u64, i: u64) -> Result<u64, String> {
    let n = layout::value::header_bytes(word(bloblet_header_at(v))) as i64;
    let k = (i as i64) >> 3;
    if i & TAG_MASK != TAG_FIXNUM || k < 0 || k >= n {
        return Err("bloblet byte: out of range".to_string());
    }
    // SAFETY: byte `k` of the bloblet's suffix, within its object.
    let b = unsafe { *((v - TAG_BLOBLET + k as u64) as *const u8) };
    Ok((b as u64 + 1) << 3)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_bloblet_byte(v: u64, i: u64) -> u64 {
    bloblet_byte(v, i).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_bloblet_byte(v: u64, i: u64) -> u64 {
    bloblet_byte(v, i).unwrap_or_else(failed_here)
}

/// Bloblet `v`'s main header's address, if it is a bloblet the program
/// made (kind `bloblet`), the only kind the program may change.
fn plain_bloblet_header(v: u64) -> Result<u64, String> {
    let h = bloblet_header_at(v);
    if v & TAG_MASK != TAG_BLOBLET
        || h == 0
        || layout::value::header_kind(word(h)) as u64 != PLAIN_BLOBLET
    {
        return Err("expected a bloblet the program made".to_string());
    }
    Ok(h)
}

/// `bloblet-set-byte!`: byte `i` of the suffix := `x`, a byte; unit.
fn bloblet_byte_set(v: u64, i: u64, x: u64) -> Result<u64, String> {
    let h = plain_bloblet_header(v)?;
    let b = (x as i64) >> 3;
    if x & TAG_MASK != TAG_FIXNUM || !(0..=255).contains(&b) {
        return Err("bloblet byte: not a byte".to_string());
    }
    let k = (i as i64) >> 3;
    if i & TAG_MASK != TAG_FIXNUM || k < 0 {
        return Err("bloblet byte: out of range".to_string());
    }
    let head = word(h);
    if k as usize >= layout::value::header_bytes(head) {
        return Err(format!(
            "bloblet byte: the bloblet's suffix has no byte {k}"
        ));
    }
    if layout::H_SUFFIX_FROZEN.get(head) != 0 {
        return Err("bloblet byte: the bloblet's suffix is frozen".to_string());
    }
    // SAFETY: byte `k` of the bloblet's suffix, within its object.
    unsafe { *((v - TAG_BLOBLET + k as u64) as *mut u8) = b as u8 };
    Ok(Value::UNIT.raw())
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_bloblet_set_byte(v: u64, i: u64, x: u64) -> u64 {
    bloblet_byte_set(v, i, x).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_bloblet_set_byte(v: u64, i: u64, x: u64) -> u64 {
    bloblet_byte_set(v, i, x).unwrap_or_else(failed_here)
}

/// Whether `bloblet-set!` may set field `i` (a fixnum) of `v` (Fixpt's
/// `%bloblet-set!` before its store): a bloblet the program made, the
/// field one of its own, its fields not frozen; `v` if so (kc's code then
/// stores, through its barrier).
fn bloblet_settable(v: u64, i: u64) -> Result<u64, String> {
    let h = plain_bloblet_header(v)?;
    let head = word(h);
    let k = ((i as i64) >> 3) + 2;
    let fields = layout::H_FIELDS.get(head) as i64;
    if k < 1 || k > fields {
        return Err(format!("bloblet field: the bloblet has no field -{k}"));
    }
    if word(v - TAG_BLOBLET - 8 * k as u64) & TAG_MASK == TAG_TRAILER {
        return Err(
            "bloblet field: field -1 is the bloblet's trailer, which only the runtime writes"
                .to_string(),
        );
    }
    if layout::H_FIELDS_FROZEN.get(head) != 0 {
        return Err("bloblet field: the bloblet's fields are frozen".to_string());
    }
    Ok(v)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_bloblet_settable(v: u64, i: u64) -> u64 {
    bloblet_settable(v, i).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_bloblet_settable(v: u64, i: u64) -> u64 {
    bloblet_settable(v, i).unwrap_or_else(failed_here)
}

/// `bloblet-freeze` (Fixpt's lowering: `%bloblet-freeze!` of the fields,
/// not the suffix): `v`.
fn bloblet_frozen(v: u64) -> Result<u64, String> {
    let h = plain_bloblet_header(v)?;
    set(h, layout::H_FIELDS_FROZEN.put(word(h), 1));
    Ok(v)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_bloblet_freeze(v: u64) -> u64 {
    bloblet_frozen(v).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_bloblet_freeze(v: u64) -> u64 {
    bloblet_frozen(v).unwrap_or_else(failed_here)
}

// ------------------------------------------------------------ fixed widths

/// FX-26's fixed-width integers (§63's small forms, C747), as Fixpt's
/// runtime has them (`prim.rs`'s `fixed_op`): their arithmetic wraps; an
/// operand not of the width fails, "expected T"; `int->T` wraps any
/// integer; `T->int` its value. Code `w * 32 + op`, `w` the width's index
/// in `FIXED_WIDTHS`, `op` in `FIXED_OPS`.
const FIXED_WIDTHS: [(&str, u32, bool); 8] = [
    ("i8", 8, true),
    ("u8", 8, false),
    ("i16", 16, true),
    ("u16", 16, false),
    ("i32", 32, true),
    ("u32", 32, false),
    ("i64", 64, true),
    ("u64", 64, false),
];
const FIXED_OPS: [&str; 18] = [
    "add", "sub", "mul", "quot", "rem", "and", "or", "xor", "lt", "le", "gt", "ge", "eq", "shl",
    "shr", "not", "from", "to",
];

/// `x` wrapped to `bits`, signed or not.
fn fixed_wrap(x: i128, bits: u32, signed: bool) -> i128 {
    let m = (1i128 << bits) - 1;
    let low = x & m;
    if signed && low >> (bits - 1) == 1 {
        low - (1i128 << bits)
    } else {
        low
    }
}

/// An integer's value as an `i128`, if its magnitude is 64 bits at most.
fn int_i128(v: u64) -> Option<i128> {
    let w = int_wide(v).ok()?;
    let ls = w.limbs();
    match ls.len() {
        0 => Some(0),
        1 => Some(if w.negative {
            -(ls[0] as i128)
        } else {
            ls[0] as i128
        }),
        _ => None,
    }
}

/// `x` (64 bits' magnitude at most) as an `int` in kc's heap.
fn int_of_i128(block: *mut u64, x: i128) -> Result<u64, String> {
    int_made(block, &Wide::of_limbs(x < 0, &[x.unsigned_abs() as u64]))
}

fn fixed_op_of(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let code = (arg(args, 0) as i64) >> 3;
    let (a, b) = (arg(args, 1), arg(args, 2));
    let (name, bits, signed) = FIXED_WIDTHS[(code / 32) as usize];
    let op = FIXED_OPS[(code % 32) as usize];
    let lo: i128 = if signed { -(1i128 << (bits - 1)) } else { 0 };
    let hi: i128 = if signed {
        (1i128 << (bits - 1)) - 1
    } else {
        (1i128 << bits) - 1
    };
    let fixed_in = |v: u64| -> Result<i128, String> {
        match int_i128(v) {
            Some(x) if (lo..=hi).contains(&x) => Ok(x),
            _ => Err(format!("expected {name}")),
        }
    };
    if op == "from" {
        // Any exact integer, wrapped: its low 64 bits, two's complement.
        let w = int_wide(a).map_err(|_| "expected an exact integer".to_string())?;
        let low = w.wrapped_i64() as i128;
        return int_of_i128(block, fixed_wrap(low, bits, signed));
    }
    let x = fixed_in(a)?;
    let out = |r: i128| int_of_i128(block, fixed_wrap(r, bits, signed));
    match op {
        "to" => return int_of_i128(block, x),
        "not" => return out(!x),
        "shl" | "shr" => {
            let k = if b & TAG_MASK == TAG_FIXNUM {
                (((b as i64) >> 3) as u32) & (bits - 1)
            } else {
                let w = int_wide(b).map_err(|_| "expected an exact integer".to_string())?;
                (w.wrapped_i64() as u32) & (bits - 1)
            };
            return out(if op == "shl" { x << k } else { x >> k });
        }
        _ => {}
    }
    let y = fixed_in(b)?;
    let truth = |t: bool| {
        Ok(if t {
            Value::TRUE.raw()
        } else {
            Value::FALSE.raw()
        })
    };
    match op {
        "add" => out(x + y),
        "sub" => out(x - y),
        "mul" => out(x.wrapping_mul(y)),
        "quot" | "rem" if y == 0 => Err("division by zero".to_string()),
        "quot" => out(x / y),
        "rem" => out(x % y),
        "and" => out(x & y),
        "or" => out(x | y),
        "xor" => out(x ^ y),
        "lt" => truth(x < y),
        "le" => truth(x <= y),
        "gt" => truth(x > y),
        "ge" => truth(x >= y),
        _ => truth(x == y),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_fixed_op(args: *const u64, block: *mut u64) -> u64 {
    fixed_op_of(args, block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_fixed_op(args: *const u64, block: *mut u64) -> Answered {
    match fixed_op_of(args, block) {
        Ok(value) => Answered { value, failed: 0 },
        Err(m) => Answered {
            value: failed_here(m),
            failed: 1,
        },
    }
}

// ------------------------------------------------------------ suffix refs

/// Blobrefs (§63 step 6a.2, C747): Fixpt's suffix refs (tag `010`,
/// `object-model.md`), a byte offset (bits 37..64) into the suffix of an
/// owner its address less the heap's range's base names (bits 3..37), as
/// Fixpt's `%suffix-ref`, `%suffix-ref+`, `%fx26-suffix-ref-get`, ...
const TAG_SUFFIX_REF: u64 = layout::tag("suffix-ref");
const SUFFIX_OWNER_FIELD: u64 = ((1u64 << layout::value::SUFFIX_OWNER_BITS) - 1) << 3;
const SUFFIX_OFFSET_SHIFT: u32 = layout::value::SUFFIX_OFFSET_SHIFT;
const KIND_FLAT_ARRAY: u64 = layout::kind("flat-array") as u64;

fn range_base() -> u64 {
    kayak_heap::range::base().unwrap_or(0) as u64
}

/// Suffix ref `r`'s owner's suffix's address, and its offset.
fn suffix_parts(r: u64) -> (u64, u64) {
    (
        range_base() + (r & SUFFIX_OWNER_FIELD),
        r >> SUFFIX_OFFSET_SHIFT,
    )
}

/// The suffix's length of the bloblet whose suffix is at `at`.
fn suffix_bytes(at: u64) -> u64 {
    layout::value::header_bytes(word(bloblet_header_at(at + TAG_BLOBLET))) as u64
}

/// A suffix ref to byte `i` of the suffix at `at` (Fixpt's
/// `Heap::suffix_ref`): refused if the suffix has no such byte, or is too
/// large to point into; the words its failure says, past `suffix ref: `.
fn suffix_ref_at(at: u64, i: i64) -> Result<u64, String> {
    let bytes = suffix_bytes(at);
    if bytes >= layout::value::SUFFIX_OFFSET_LIMIT as u64 {
        return Err(format!(
            "a suffix of {bytes} bytes is too large to point into (a suffix ref's offset is below 2^27)"
        ));
    }
    if i < 0 || i as u64 >= bytes {
        return Err(format!("the bloblet's suffix has no byte {}", i.max(0)));
    }
    Ok(((i as u64) << SUFFIX_OFFSET_SHIFT) | (at - range_base()) | TAG_SUFFIX_REF)
}

/// `blobref-at`: `(%suffix-ref OWNER I)`.
fn suffix_ref_made(v: u64, i: u64) -> Result<u64, String> {
    let k = (i as i64) >> 3;
    if i & TAG_MASK != TAG_FIXNUM || k < 0 {
        return Err("suffix ref: a negative offset".to_string());
    }
    suffix_ref_at(v - TAG_BLOBLET, k).map_err(|e| format!("suffix ref: {e}"))
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_suffix_ref(v: u64, i: u64) -> u64 {
    suffix_ref_made(v, i).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_suffix_ref(v: u64, i: u64) -> u64 {
    suffix_ref_made(v, i).unwrap_or_else(failed_here)
}

/// A new blobref's flat checked (`%fx26-suffix-fits`): `size` bytes from
/// it in its owner's suffix; `r`.
fn suffix_fitting(r: u64, size: u64) -> Result<u64, String> {
    let (at, off) = suffix_parts(r);
    let n = (size as i64) >> 3;
    if (suffix_bytes(at).saturating_sub(off) as i64) < n {
        return Err(format!(
            "suffix ref: a flat of {n} bytes at byte {off} runs past the end of the suffix"
        ));
    }
    Ok(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_suffix_fits(r: u64, size: u64) -> u64 {
    suffix_fitting(r, size).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_suffix_fits(r: u64, size: u64) -> u64 {
    suffix_fitting(r, size).unwrap_or_else(failed_here)
}

/// `blobref+` (`%suffix-ref+`): `r` moved `d` bytes, checked again.
fn suffix_ref_moved(r: u64, d: u64) -> Result<u64, String> {
    let (at, off) = suffix_parts(r);
    let k = off as i64 + ((d as i64) >> 3);
    if k < 0 {
        return Err("suffix ref: before the start of the suffix".to_string());
    }
    suffix_ref_at(at, k).map_err(|e| format!("suffix ref: {e}"))
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_suffix_ref_add(r: u64, d: u64) -> u64 {
    suffix_ref_moved(r, d).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_suffix_ref_add(r: u64, d: u64) -> u64 {
    suffix_ref_moved(r, d).unwrap_or_else(failed_here)
}

/// `blobref-owner`: the bloblet.
#[unsafe(no_mangle)]
pub extern "C" fn kc_suffix_ref_owner(r: u64) -> u64 {
    suffix_parts(r).0 + TAG_BLOBLET
}

/// `blobref-offset`: a fixnum.
#[unsafe(no_mangle)]
pub extern "C" fn kc_suffix_ref_offset(r: u64) -> u64 {
    suffix_parts(r).1 << 3
}

/// The `width` bytes at suffix ref `r`, little-endian (Fixpt's
/// `suffix_ref_read`), or where they run past the suffix.
fn suffix_read(r: u64, width: u64) -> Result<u64, String> {
    let (at, off) = suffix_parts(r);
    if off + width > suffix_bytes(at) {
        return Err(format!(
            "suffix ref: the bloblet's suffix has no byte {}",
            off + width - 1
        ));
    }
    Ok((0..width).fold(0u64, |acc, k| {
        // SAFETY: a byte of the owner's suffix, within its object.
        let b = unsafe { *((at + off + k) as *const u8) } as u64;
        acc | (b << (8 * k))
    }))
}

/// `blobref-get` (`%fx26-suffix-ref-get`): the scalar of layout `code` (a
/// fixnum, `layout::FLAT_*`) at `r`, as Fixpt's `flat_value` makes it.
fn blobref_got(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let (r, code) = (arg(args, 0), (arg(args, 1) as i64) >> 3);
    let bits = suffix_read(r, layout::flat_size(code) as u64)?;
    flat_value(block, code, bits)
}

/// The value `bits` of layout `code` stand for (Fixpt's `flat_value`).
fn flat_value(block: *mut u64, code: i64, bits: u64) -> Result<u64, String> {
    match code {
        layout::FLAT_I32 => Ok(fixnum(bits as u32 as i32 as i64)),
        layout::FLAT_U32 => Ok(fixnum(bits as u32 as i64)),
        layout::FLAT_I64 => int_made(block, &Wide::of_i64(bits as i64)),
        layout::FLAT_U64 => int_made(block, &Wide::of_limbs(false, &[bits])),
        layout::FLAT_F32 => Ok(f32_word(f32::from_bits(bits as u32))),
        _ => flonum_in(block, f64::from_bits(bits)),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_blobref_get(args: *const u64, block: *mut u64) -> u64 {
    blobref_got(args, block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_blobref_get(args: *const u64, block: *mut u64) -> Answered {
    match blobref_got(args, block) {
        Ok(value) => Answered { value, failed: 0 },
        Err(m) => Answered {
            value: failed_here(m),
            failed: 1,
        },
    }
}

/// `blobref-set!` (`%fx26-suffix-ref-set!`): `v`'s bits of layout `code`
/// (Fixpt's `flat_bits_of`: an integer of the width, a float of its
/// kind) written at `r`, only into a bloblet the program may change (its
/// own, or a flat array) and not a frozen suffix; unit.
fn blobref_set(r: u64, code: u64, v: u64) -> Result<u64, String> {
    let code = (code as i64) >> 3;
    let bits = flat_bits_of(code, v)?;
    suffix_write(r, layout::flat_size(code) as u64, bits)
}

/// `v`'s bits as layout `code` (Fixpt's `flat_bits_of`): an integer of
/// the width, a float of its kind.
fn flat_bits_of(code: i64, v: u64) -> Result<u64, String> {
    let fixed = |name: &str, lo: i128, hi: i128| -> Result<u64, String> {
        // The integer, if one of 64 bits' magnitude at most, as an `i128`.
        let as_i128 = |w: Wide| -> Option<i128> {
            let ls = w.limbs();
            match ls.len() {
                0 => Some(0),
                1 => Some(if w.negative {
                    -(ls[0] as i128)
                } else {
                    ls[0] as i128
                }),
                _ => None,
            }
        };
        match int_wide(v).ok().and_then(as_i128) {
            Some(x) if (lo..=hi).contains(&x) => Ok(x as u64),
            _ => Err(format!("expected {name}")),
        }
    };
    let bits = match code {
        layout::FLAT_I32 => fixed("i32", i32::MIN as i128, i32::MAX as i128)? & 0xffff_ffff,
        layout::FLAT_U32 => fixed("u32", 0, u32::MAX as i128)?,
        layout::FLAT_I64 => fixed("i64", i64::MIN as i128, i64::MAX as i128)?,
        layout::FLAT_U64 => fixed("u64", 0, u64::MAX as i128)?,
        layout::FLAT_F32 => f32_of(v)
            .map_err(|_| "expected an f32".to_string())?
            .to_bits() as u64,
        _ => f64_of(v)
            .map_err(|_| "expected an f64".to_string())?
            .to_bits(),
    };
    Ok(bits)
}

/// The `width` bytes at suffix ref `r` := `bits`, little-endian (Fixpt's
/// `suffix_write`): only into a bloblet the program may change (its own,
/// or a flat array), and not a frozen suffix; unit.
fn suffix_write(r: u64, width: u64, bits: u64) -> Result<u64, String> {
    let (at, off) = suffix_parts(r);
    let h = bloblet_header_at(at + TAG_BLOBLET);
    let kind = layout::value::header_kind(word(h)) as u64;
    if kind != PLAIN_BLOBLET && kind != KIND_FLAT_ARRAY {
        return Err("expected a suffix ref into a bloblet the program may change".to_string());
    }
    if off + width > suffix_bytes(at) {
        return Err(format!(
            "suffix ref: the bloblet's suffix has no byte {}",
            off + width - 1
        ));
    }
    if layout::H_SUFFIX_FROZEN.get(word(h)) != 0 {
        return Err("suffix ref: the bloblet's suffix is frozen".to_string());
    }
    for k in 0..width {
        // SAFETY: a byte of the owner's suffix, within its object, which
        // may be written.
        unsafe { *((at + off + k) as *mut u8) = (bits >> (8 * k)) as u8 };
    }
    Ok(Value::UNIT.raw())
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_blobref_set(r: u64, code: u64, v: u64) -> u64 {
    blobref_set(r, code, v).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_blobref_set(r: u64, code: u64, v: u64) -> u64 {
    blobref_set(r, code, v).unwrap_or_else(failed_here)
}

// ------------------------------------------------------------ flat arrays

/// FX-26's flat arrays (`flatarrayof`, §63 step 6a.3), as Fixpt's heap has
/// them (`make_flat_array`): a bloblet of kind `flat-array` (42), its one
/// value its elements' layout (`FLAT_*`, a fixnum), then its trailer, its
/// suffix the elements, each `flat_size` bytes, little-endian.
fn flat_array_code(a: u64) -> i64 {
    (word(a - TAG_BLOBLET - 16) as i64) >> 3
}

/// `make-flatarray` (`%fx26-make-flatarray`): `n` elements of layout
/// `code`, each `v`'s bits.
fn flat_array_made(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let (code, n, v) = ((arg(args, 0) as i64) >> 3, arg(args, 1), arg(args, 2));
    let k = (n as i64) >> 3;
    if n & TAG_MASK != TAG_FIXNUM || k < 0 {
        return Err("make-flatarray: a negative length".to_string());
    }
    let bits = flat_bits_of(code, v)?;
    let size = layout::flat_size(code) as u64;
    let a = bloblet_object(block, KIND_FLAT_ARRAY, 2, k as u64 * size)?;
    set(a - TAG_BLOBLET - 16, fixnum(code));
    if bits != 0 {
        for i in 0..k as u64 {
            for b in 0..size {
                // SAFETY: element `i`'s bytes, within the suffix just made.
                unsafe { *((a - TAG_BLOBLET + i * size + b) as *mut u8) = (bits >> (8 * b)) as u8 };
            }
        }
    }
    Ok(a)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_make_flatarray(args: *const u64, block: *mut u64) -> u64 {
    flat_array_made(args, block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_make_flatarray(args: *const u64, block: *mut u64) -> u64 {
    flat_array_made(args, block).unwrap_or_else(failed_here)
}

/// `flatarray-length` (`%fx26-flatarray-length`): a fixnum.
#[unsafe(no_mangle)]
pub extern "C" fn kc_flatarray_length(a: u64) -> u64 {
    let bytes = layout::value::header_bytes(word(bloblet_header_at(a))) as i64;
    fixnum(bytes / layout::flat_size(flat_array_code(a)) as i64)
}

/// Flat array `a`'s suffix's suffix ref to element `i` (a fixnum), in its
/// range (Fixpt's `flat_at`): its address, and its size.
fn flat_at(a: u64, i: u64) -> Result<(u64, u64), String> {
    let size = layout::flat_size(flat_array_code(a)) as i64;
    let n = (kc_flatarray_length(a) as i64) >> 3;
    let k = (i as i64) >> 3;
    if i & TAG_MASK != TAG_FIXNUM || !(0..n).contains(&k) {
        return Err("flatarray: index out of range".to_string());
    }
    Ok((a - TAG_BLOBLET + (k * size) as u64, size as u64))
}

/// `flatarray-ref` (`%fx26-flatarray-ref`): element `i`'s value.
fn flat_array_got(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let a = arg(args, 0);
    let (at, size) = flat_at(a, arg(args, 1))?;
    // SAFETY: an element's bytes, within the array's suffix.
    let bits = (0..size).fold(0u64, |acc, b| {
        acc | (unsafe { *((at + b) as *const u8) } as u64) << (8 * b)
    });
    flat_value(block, flat_array_code(a), bits)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_flatarray_ref(args: *const u64, block: *mut u64) -> u64 {
    flat_array_got(args, block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_flatarray_ref(args: *const u64, block: *mut u64) -> Answered {
    match flat_array_got(args, block) {
        Ok(value) => Answered { value, failed: 0 },
        Err(m) => Answered {
            value: failed_here(m),
            failed: 1,
        },
    }
}

/// `flatarray-set!` (`%fx26-flatarray-set!`): element `i` := `v`'s bits;
/// unit.
fn flat_array_set(a: u64, i: u64, v: u64) -> Result<u64, String> {
    let (at, size) = flat_at(a, i)?;
    let bits = flat_bits_of(flat_array_code(a), v)?;
    for b in 0..size {
        // SAFETY: an element's bytes, within the array's suffix.
        unsafe { *((at + b) as *mut u8) = (bits >> (8 * b)) as u8 };
    }
    Ok(Value::UNIT.raw())
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_flatarray_set(a: u64, i: u64, v: u64) -> u64 {
    flat_array_set(a, i, v).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_flatarray_set(a: u64, i: u64, v: u64) -> u64 {
    flat_array_set(a, i, v).unwrap_or_else(failed_here)
}

/// A flat array's length and element's size from its operand `code` (a
/// fixnum, `layout::array_operand`), as Fixpt's `flat_index_bound`: its
/// length as the checker knew it, or, for one that runs to the end of the
/// suffix (`FLAT_TO_THE_END`), the whole elements left after `r`.
fn flat_index_bound(r: u64, code: u64) -> (i64, i64) {
    let (n, size) = layout::array_operand_parts((code as i64) >> 3);
    if n == layout::FLAT_TO_THE_END && size > 0 {
        let (at, off) = suffix_parts(r);
        return (suffix_bytes(at).saturating_sub(off) as i64 / size, size);
    }
    (n, size)
}

/// `blobref-length` (`%fx26-suffix-ref-length`): a fixnum.
#[unsafe(no_mangle)]
pub extern "C" fn kc_blobref_length(r: u64, code: u64) -> u64 {
    fixnum(flat_index_bound(r, code).0)
}

/// `blobref-index` (`%fx26-suffix-ref-index`): element `i` (a fixnum) of
/// the flat array at `r`, its operand `code`.
fn blobref_indexed(r: u64, i: u64, code: u64) -> Result<u64, String> {
    let (n, size) = flat_index_bound(r, code);
    let k = (i as i64) >> 3;
    if i & TAG_MASK != TAG_FIXNUM || !(0..n).contains(&k) {
        return Err("blobref-index: out of range".to_string());
    }
    suffix_ref_moved(r, fixnum(k * size))
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_blobref_index(r: u64, i: u64, code: u64) -> u64 {
    blobref_indexed(r, i, code).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_blobref_index(r: u64, i: u64, code: u64) -> u64 {
    blobref_indexed(r, i, code).unwrap_or_else(failed_here)
}

/// Value `i` of bloblet `o` (Fixpt's `bloblet_value_checked`): its fields
/// less its trailer, from 0; `None` past them.
fn bloblet_value_checked(o: u64, i: u64) -> Option<u64> {
    let fields = layout::H_FIELDS.get(word(bloblet_header_at(o)));
    let trailer = fields > 0 && word(o - TAG_BLOBLET - 8) & TAG_MASK == TAG_TRAILER;
    let len = fields - u64::from(trailer);
    (i < len).then(|| word(o - TAG_BLOBLET - 8 * (i + 1 + u64::from(trailer))))
}

/// A flat sum's tag at `r` as its label (`%fx26-flat-tag`), its layout's
/// code `w + 8 * numeric + 256 * p` (a fixnum): a number as it is, else
/// the owner's field it indexes, which holds the label.
fn flat_tagged(r: u64, code: u64) -> Result<u64, String> {
    let code = (code as i64) >> 3;
    let bits = suffix_read(r, (code & 7) as u64)?;
    if code & 8 != 0 {
        return Ok(fixnum(bits as i64));
    }
    bloblet_value_checked(suffix_parts(r).0 + TAG_BLOBLET, bits)
        .ok_or_else(|| "flat sum: its tag names no field of its owner".to_string())
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_flat_tag(r: u64, code: u64) -> u64 {
    flat_tagged(r, code).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_flat_tag(r: u64, code: u64) -> Answered {
    match flat_tagged(r, code) {
        Ok(value) => Answered { value, failed: 0 },
        Err(m) => Answered {
            value: failed_here(m),
            failed: 1,
        },
    }
}

/// `blobref-variant!` (`%fx26-flat-variant!`): the tag at `r` made label
/// `lab`'s, a number as it is, or else the index of the first of the
/// owner's fields holding it; then a ref to the variant.
fn flat_variant(r: u64, code: u64, lab: u64) -> Result<u64, String> {
    let code = (code as i64) >> 3;
    let w = (code & 7) as u64;
    let tag = if code & 8 != 0 {
        (lab as i64 >> 3) as u64
    } else {
        let o = suffix_parts(r).0 + TAG_BLOBLET;
        let mut i = 0;
        loop {
            match bloblet_value_checked(o, i) {
                Some(l) if l == lab => break i,
                Some(_) => i += 1,
                None => {
                    return Err(
                        "blobref-variant!: no field of the owner holds the label".to_string()
                    );
                }
            }
        }
    };
    if tag >> (8 * w) != 0 {
        return Err("blobref-variant!: the tag does not fit its key".to_string());
    }
    suffix_write(r, w, tag)?;
    suffix_ref_moved(r, fixnum(code >> 8))
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_flat_variant(r: u64, code: u64, lab: u64) -> u64 {
    flat_variant(r, code, lab).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_flat_variant(r: u64, code: u64, lab: u64) -> u64 {
    flat_variant(r, code, lab).unwrap_or_else(failed_here)
}

/// A flat sum's `tagcase` that no arm takes (`%fx26-flat-no-arm`).
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_flat_no_arm(_tag: u64) -> u64 {
    failed("tagcase: no arm for this flat sum's tag")
}

extern "C" fn here_flat_no_arm(_tag: u64) -> u64 {
    failed_here("tagcase: no arm for this flat sum's tag".to_string())
}

const KIND_UTF8: u64 = layout::kind("utf8") as u64;
const KIND_UTF8_ASCII: u64 = layout::kind("utf8-ascii") as u64;
const KIND_UTF8_SLICE: u64 = layout::kind("utf8-slice") as u64;

/// Whether `v` is a `utf8`, whole (either kind) or a slice, as Fixpt's
/// `Heap::is_utf8` says.
#[unsafe(no_mangle)]
pub extern "C" fn kc_is_utf8(v: u64) -> u64 {
    boolean(
        v & TAG_MASK == TAG_BLOBLET
            && matches!(kind(v), KIND_UTF8 | KIND_UTF8_ASCII | KIND_UTF8_SLICE),
    )
}

/// A `utf8`'s text: a whole one's suffix, its header's count of bytes; a
/// slice's piece of its owner's suffix (`layout::utf8_slice`, fields by
/// negative offset from the slice's empty suffix).
fn utf8_text(v: u64) -> String {
    let (at, len) = if kind(v) == KIND_UTF8_SLICE {
        let p = v - TAG_BLOBLET;
        let field = |k: usize| word(p - 8 * k as u64);
        let (owner, start, end) = (
            field(layout::utf8_slice::OWNER),
            field(layout::utf8_slice::START) >> 3,
            field(layout::utf8_slice::END) >> 3,
        );
        (owner - TAG_BLOBLET + start, end - start)
    } else {
        (v - TAG_BLOBLET, layout::H_BYTES.get(header(v)))
    };
    // SAFETY: a utf8's bytes, `len` of them from `at`, within its object
    // (or its owner's), alive for the run, valid UTF-8 as it was made.
    let bytes = unsafe { std::slice::from_raw_parts(at as *const u8, len as usize) };
    String::from_utf8_lossy(bytes).into_owned()
}

/// `(utf8->string u)`: its text, a string in kc's heap.
fn utf8_string(args: *const u64, block: *mut u64) -> Result<u64, String> {
    string_in(block, &utf8_text(arg(args, 0)))
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_utf8_to_string(args: *const u64, block: *mut u64) -> u64 {
    utf8_string(args, block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_utf8_to_string(args: *const u64, block: *mut u64) -> u64 {
    utf8_string(args, block).unwrap_or_else(failed_here)
}

#[unsafe(no_mangle)]
pub extern "C" fn kc_is_string(v: u64) -> u64 {
    boolean(v & TAG_MASK == TAG_BLOBLET && kind(v) == KIND_STRING)
}

#[unsafe(no_mangle)]
pub extern "C" fn kc_is_symbol(v: u64) -> u64 {
    boolean(v & TAG_MASK == TAG_BLOBLET && kind(v) == KIND_SYMBOL)
}

#[unsafe(no_mangle)]
pub extern "C" fn kc_is_procedure(v: u64) -> u64 {
    boolean(v & TAG_MASK == TAG_BLOBLET && kind(v) == KIND_CLOSURE)
}

/// Whether `v` is a bloblet of `kind` (C448: a `typecase`'s shapes, as
/// Fixpt's heap has them).
#[unsafe(no_mangle)]
pub extern "C" fn kc_is_kind(v: u64, kind_wanted: u64) -> u64 {
    boolean(v & TAG_MASK == TAG_BLOBLET && kind(v) == kind_wanted)
}

/// `a`'s pairs copied, the last's cdr `b` (C447: a quasiquote's `,@`), in
/// kc's heap (C455), the room for them all had at once and `a` and `b`
/// read again after; `a` not a list fails as `cdr` of a non-pair does.
fn appended(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let mut n = 0;
    let mut rest = arg(args, 0);
    while rest != null() {
        if rest & TAG_MASK != TAG_PAIR {
            return Err(fail_words(4).to_string());
        }
        n += 1;
        rest = pair(rest).1;
    }
    if n == 0 {
        return Ok(arg(args, 1));
    }
    let at = heap::words(block, 2 * n)?;
    let mut rest = arg(args, 0);
    for k in 0..n {
        let (car, cdr) = pair(rest);
        let tail = if k + 1 < n {
            at + 16 * (k + 1) + TAG_PAIR
        } else {
            arg(args, 1)
        };
        set(at + 16 * k, car);
        set(at + 16 * k + 8, tail);
        rest = cdr;
    }
    Ok(at + TAG_PAIR)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_append(args: *const u64, block: *mut u64) -> u64 {
    appended(args, block).unwrap_or_else(|m| failed(&m))
}

/// `(reverse l)` (C462), as Fixpt's: a new list of `l`'s elements, last
/// first, in kc's heap, the room for it had at once and `l` read again
/// after; `l` not a list fails as `cdr` of a non-pair does.
fn reversed(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let mut n = 0;
    let mut rest = arg(args, 0);
    while rest != null() {
        if rest & TAG_MASK != TAG_PAIR {
            return Err(fail_words(4).to_string());
        }
        n += 1;
        rest = pair(rest).1;
    }
    if n == 0 {
        return Ok(null());
    }
    let at = heap::words(block, 2 * n)?;
    let mut rest = arg(args, 0);
    // The first element the last pair's, each next one the pair before.
    let mut head = null();
    for k in (0..n).rev() {
        let (car, cdr) = pair(rest);
        set(at + 16 * k, car);
        set(at + 16 * k + 8, head);
        head = at + 16 * k + TAG_PAIR;
        rest = cdr;
    }
    Ok(head)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_reverse(args: *const u64, block: *mut u64) -> u64 {
    reversed(args, block).unwrap_or_else(|m| failed(&m))
}

/// `(int->string n)` (C462), Fixpt's `number->string`: its decimal
/// digits, a `-` before a negative one's; a bignum's too (C572).
fn int_string(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let text = int_wide(arg(args, 0))?.decimal();
    string_in(block, &text)
}

// ------------------------------------------------- integers past a fixnum (C572)

const KIND_BIGNUM: u64 = layout::kind("bignum") as u64;

/// An `int`, a fixnum or Fixpt's bignum (its value its suffix's address,
/// tag 4), as kayak-heap's arithmetic has one (`kayak_heap::num`, kayak-rt's
/// too: one way to compute).
fn int_wide(v: u64) -> Result<Wide, String> {
    if v & TAG_MASK == TAG_FIXNUM {
        return Ok(Wide::of_i64((v as i64) >> 3));
    }
    if v & TAG_MASK == TAG_BLOBLET && kind(v) == KIND_BIGNUM {
        let p = v - TAG_BLOBLET;
        let n = kayak_heap::num::bignum_count(word(p + 8));
        let suffix: Vec<u64> = (0..2 + n as u64).map(|k| word(p + 8 * k)).collect();
        return Ok(kayak_heap::num::of_suffix(&suffix));
    }
    Err(format!("kc: an integer expected, not {}", written(v)))
}

/// `w` as an `int` in kc's heap: a fixnum if it fits, else a bignum made
/// in the block's heap.
fn int_made(block: *mut u64, w: &Wide) -> Result<u64, String> {
    if let Some(f) = w.to_fixnum() {
        return Ok(fixnum(f));
    }
    let ws = kayak_heap::num::bignum_words(w);
    let at = heap::words(block, ws.len() as u64)?;
    for (k, &x) in ws.iter().enumerate() {
        set(at + 8 * k as u64, x);
    }
    Ok(at + 8 + TAG_BLOBLET)
}

/// The operations kc's code calls past a fixnum (x64.kfx's `x64-int-op`),
/// by number, as their fixnums' fast paths cannot: an operand a bignum, or
/// a result past a fixnum.
const INT_OPS: [&str; 20] = [
    "+",
    "-",
    "*",
    "quotient",
    "remainder",
    "modulo",
    "compare",
    "max",
    "min",
    "int->i64",
    "bitwise-and",
    "bitwise-ior",
    "bitwise-xor",
    "arithmetic-shift",
    // An `i64`'s (C611): wrapping at 64 bits, each operand the integer it
    // stands for, a fixnum or a bignum (Fixpt's `docs/fx26.md`,
    // "Fixed-width integers").
    "i64+",
    "i64-",
    "i64*",
    "i64-quotient",
    "i64-remainder",
    "i64-modulo",
];

/// `(OP a b)` of ints, operation `OP` its number in `INT_OPS`: its value
/// in kc's heap; `compare` -1, 0 or 1, so that kc's code compares it with 0
/// as it would have `a` with `b`; `int->i64` (of `a`) kc's `i64`, a fixnum.
fn int_op(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let op = arg(args, 0) >> 3;
    let (a, b) = (int_wide(arg(args, 1))?, int_wide(arg(args, 2))?);
    let divided = |a: &Wide, b: &Wide| a.divide(b).ok_or_else(|| "division by zero".to_string());
    let r = match INT_OPS.get(op as usize).copied() {
        Some("+") => a.add(&b),
        Some("-") => a.sub(&b),
        Some("*") => a.mul(&b),
        Some("quotient") => divided(&a, &b)?.0,
        Some("remainder") => divided(&a, &b)?.1,
        Some("modulo") => {
            let r = divided(&a, &b)?.1;
            if r.sign() != 0 && r.sign() != b.sign() {
                r.add(&b)
            } else {
                r
            }
        }
        Some("compare") => return Ok(fixnum(a.compare(&b) as i64)),
        Some("max") => {
            return Ok(if a.compare(&b).is_lt() {
                arg(args, 2)
            } else {
                arg(args, 1)
            });
        }
        Some("min") => {
            return Ok(if b.compare(&a).is_lt() {
                arg(args, 2)
            } else {
                arg(args, 1)
            });
        }
        // An `i64` past a fixnum a bignum (C611), as Fixpt's.
        Some("int->i64") => Wide::of_i64(a.wrapped_i64()),
        Some(o) if o.starts_with("i64") => {
            let (x, y) = (a.wrapped_i64(), b.wrapped_i64());
            let zero = || "division by zero".to_string();
            Wide::of_i64(match o {
                "i64+" => x.wrapping_add(y),
                "i64-" => x.wrapping_sub(y),
                "i64*" => x.wrapping_mul(y),
                _ if y == 0 => return Err(zero()),
                "i64-quotient" => x.wrapping_div(y),
                "i64-remainder" => x.wrapping_rem(y),
                _ => {
                    let r = x.wrapping_rem(y);
                    if r != 0 && (r < 0) != (y < 0) {
                        r.wrapping_add(y)
                    } else {
                        r
                    }
                }
            })
        }
        // Two's complement of any size (C573), as kayak-rt's.
        Some("bitwise-and") => a.bitwise(&b, |p, q| p & q),
        Some("bitwise-ior") => a.bitwise(&b, |p, q| p | q),
        Some("bitwise-xor") => a.bitwise(&b, |p, q| p ^ q),
        Some("arithmetic-shift") => shifted(&a, &b)?,
        _ => return Err(format!("kc: no integer operation {op}")),
    };
    int_made(block, &r)
}

/// `(arithmetic-shift a k)`, as kayak-rt's (`int.rs`): left by a positive
/// count, right (the floor) by a negative one; a count past 2^24 too large
/// unless `a` is 0, and one past an `i64`, right, leaves the sign alone.
fn shifted(a: &Wide, k: &Wide) -> Result<Wide, String> {
    let too_large = || "arithmetic-shift: the count is too large".to_string();
    if a.sign() == 0 {
        return Ok(Wide::of_i64(0));
    }
    let k = match k.to_i64() {
        Some(k) => k,
        None if k.negative => return Ok(Wide::of_i64(if a.negative { -1 } else { 0 })),
        None => return Err(too_large()),
    };
    if k > 1 << 24 {
        return Err(too_large());
    }
    Ok(if k >= 0 {
        a.shifted_left(k as usize)
    } else {
        a.shifted_right(k.unsigned_abs().min(1 << 32) as usize)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_int_op(args: *const u64, block: *mut u64) -> u64 {
    int_op(args, block).unwrap_or_else(|m| failed(&m))
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_int_to_string(args: *const u64, block: *mut u64) -> u64 {
    int_string(args, block).unwrap_or_else(|m| failed(&m))
}

/// `(%written d)` (Fixpt's 33b3eb34): datum `d` as the machines write it,
/// a string, by this runtime's writer (`written`), Fixpt's.
fn written_string(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let text = written(arg(args, 0));
    string_in(block, &text)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_written(args: *const u64, block: *mut u64) -> u64 {
    written_string(args, block).unwrap_or_else(|m| failed(&m))
}

// ------------------------------------------------- the expander's rest (C470)

/// A character's code point (an immediate, its payload from bit 8).
fn char_of(v: u64) -> char {
    char::from_u32((v >> IMM_PAYLOAD_SHIFT) as u32).unwrap_or('\u{fffd}')
}

/// A fixnum of `n`.
fn fixnum(n: i64) -> u64 {
    (n << 3) as u64
}

/// `(char->string c)`: a string of the one character.
fn char_string(args: *const u64, block: *mut u64) -> Result<u64, String> {
    string_in(block, &char_of(arg(args, 0)).to_string())
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_char_to_string(args: *const u64, block: *mut u64) -> u64 {
    char_string(args, block).unwrap_or_else(|m| failed(&m))
}

/// `(char-whitespace? c)` and `(char-numeric? c)`, as Fixpt's: Rust's
/// Unicode `is_whitespace` and `is_numeric` (so `½` is numeric).
#[unsafe(no_mangle)]
pub extern "C" fn kc_char_whitespace(v: u64) -> u64 {
    boolean(char_of(v).is_whitespace())
}

#[unsafe(no_mangle)]
pub extern "C" fn kc_char_numeric(v: u64) -> u64 {
    boolean(char_of(v).is_numeric())
}

/// `(string-hash s)`, Fixpt's `%string-hash` (`Heap::string_fnv`): FNV-1a
/// of the code points, each a `u64`, shifted right 4 into a fixnum. Of the
/// contents alone, never the address (TODO §55: the heap may move).
#[unsafe(no_mangle)]
pub extern "C" fn kc_string_hash(v: u64) -> u64 {
    fixnum(kayak_heap::text::string_hash(string_points(v)))
}

/// `(symbol-name-hash s)`, Fixpt's `%symbol-hash`: the hash kept with the
/// symbol when it was interned (its field 1, `kc_intern`'s: FNV-1a of the
/// name's UTF-8 bytes, its top bit cleared, wrapped to a fixnum).
#[unsafe(no_mangle)]
pub extern "C" fn kc_symbol_hash(v: u64) -> u64 {
    word(v - TAG_BLOBLET - 40 + 16)
}

const KIND_VECTOR: u64 = layout::kind("vector") as u64;

/// A vector's element count: its header's fields, less the trailer.
fn vector_length(v: u64) -> u64 {
    ((header(v) >> 14) & MOST_FIELDS).saturating_sub(1)
}
const KIND_FLONUM: u64 = layout::kind("flonum") as u64;

/// A flonum's value: a bloblet of kind 5, its suffix the bits (Fixpt's).
fn f64_string(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let v = arg(args, 0);
    if v & TAG_MASK != TAG_BLOBLET || kind(v) != KIND_FLONUM {
        return Err("kc: f64->string of a value not an f64".to_string());
    }
    string_in(
        block,
        &kayak_heap::write::f64_text(f64::from_bits(word(v - TAG_BLOBLET))),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_f64_to_string(args: *const u64, block: *mut u64) -> u64 {
    f64_string(args, block).unwrap_or_else(|m| failed(&m))
}

// ------------------------------------------------------------ floats (C623)

/// An `f32`'s immediate's subtag (Fixpt's: its bits in the word's high
/// half, the engine's `numbers.kfx`).
const IMM_F32: u64 = 9;

/// A flonum of `x` in kc's heap: a header of no fields and 8 bytes, frozen,
/// then the bits (kayak-rt's `HeapWord::flonum`, Fixpt's `make_flonum`).
fn flonum_in(block: *mut u64, x: f64) -> Result<u64, String> {
    let at = heap::words(block, 2)?;
    set(
        at,
        layout::value::make_header(KIND_FLONUM as u8, 0, 8) | (1 << 12) | (1 << 13),
    );
    set(at + 8, x.to_bits());
    Ok(at + 8 + TAG_BLOBLET)
}

fn f64_of(v: u64) -> Result<f64, String> {
    if v & TAG_MASK == TAG_BLOBLET && kind(v) == KIND_FLONUM {
        Ok(f64::from_bits(word(v - TAG_BLOBLET)))
    } else {
        Err("an f64 expected".to_string())
    }
}

fn is_f32(v: u64) -> bool {
    v & TAG_MASK == TAG_IMMEDIATE && (v >> IMM_SHIFT) & IMM_MASK == IMM_F32
}

fn f32_word(x: f32) -> u64 {
    ((x.to_bits() as u64) << 32) | (IMM_F32 << IMM_SHIFT) | TAG_IMMEDIATE
}

fn f32_of(v: u64) -> Result<f32, String> {
    if is_f32(v) {
        Ok(f32::from_bits((v >> 32) as u32))
    } else {
        Err("an f32 expected".to_string())
    }
}

/// An integer's double, correctly rounded (kayak-rt's `int_to_f64`).
fn int_f64(v: u64) -> Result<f64, String> {
    let w = int_wide(v)?;
    Ok(match w.to_i64() {
        Some(n) => n as f64,
        None => w.decimal().parse().unwrap_or(f64::NAN),
    })
}

/// An integral double's integer, exact, a bignum past a fixnum (kayak-rt's
/// `f64_to_int`); else a failure.
fn f64_int(block: *mut u64, x: f64, what: &str) -> Result<u64, String> {
    if !(x.is_finite() && x.fract() == 0.0) {
        return Err(format!("{what}: not an integer"));
    }
    let w = if x.abs() < 9.2e18 {
        Wide::of_i64(x as i64)
    } else {
        let bits = x.abs().to_bits();
        let exponent = ((bits >> 52) & 0x7ff) as i64 - 1075;
        let mut n = Wide::of_i64(((bits & ((1 << 52) - 1)) | (1 << 52)) as i64);
        for _ in 0..exponent {
            n = n.add(&n);
        }
        if x < 0.0 { Wide::of_i64(0).sub(&n) } else { n }
    };
    int_made(block, &w)
}

/// FX-26's floats' operations kc's code calls (x64.kfx's `x64-float-ops`),
/// by number: IEEE's, as kayak-rt's `float.rs` makes them (Fixpt's
/// `prim.rs` the reference: rounding ties to even; `f64->int` exact).
/// An `f64` a flonum; an `f32` an immediate. Operand `b` unused by those of
/// one.
fn float_op(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let op = arg(args, 0) >> 3;
    let (a, b) = (arg(args, 1), arg(args, 2));
    let d = |x: f64| flonum_in(block, x);
    match op {
        0..=11 => {
            let (x, y) = (f64_of(a)?, f64_of(b)?);
            match op {
                0 => d(x + y),
                1 => d(x - y),
                2 => d(x * y),
                3 => d(x / y),
                4 => d(x.min(y)),
                5 => d(x.max(y)),
                6 => Ok(boolean(x < y)),
                7 => Ok(boolean(x <= y)),
                8 => Ok(boolean(x > y)),
                9 => Ok(boolean(x >= y)),
                10 => Ok(boolean(x == y)),
                _ => d(x.atan2(y)),
            }
        }
        20..=39 if op != 29 && op != 31 => {
            let x = f64_of(a)?;
            match op {
                20 => d(-x),
                21 => d(x.abs()),
                22 => d(x.sqrt()),
                23 => d(x.floor()),
                24 => d(x.ceil()),
                25 => d(x.trunc()),
                26 => d(x.round_ties_even()),
                27 => d(x.exp()),
                28 => f64_int(block, x, "f64->int"),
                30 => Ok(f32_word(x as f32)),
                32 => d(x.ln()),
                33 => d(x.sin()),
                34 => d(x.cos()),
                35 => d(x.tan()),
                36 => d(x.atan()),
                37 => Ok(boolean(x.is_nan())),
                38 => Ok(boolean(x.is_infinite())),
                _ => Ok(boolean(x.is_finite())),
            }
        }
        29 => d(int_f64(a)?),
        // A literal's text, as Rust reads it, as Fixpt's reader does.
        31 => d(string_text(a)
            .parse::<f64>()
            .map_err(|_| "kc: an f64 literal not read".to_string())?),
        40..=50 => {
            let (x, y) = (f32_of(a)?, f32_of(b)?);
            Ok(match op {
                40 => f32_word(x + y),
                41 => f32_word(x - y),
                42 => f32_word(x * y),
                43 => f32_word(x / y),
                44 => f32_word(x.min(y)),
                45 => f32_word(x.max(y)),
                46 => boolean(x < y),
                47 => boolean(x <= y),
                48 => boolean(x > y),
                49 => boolean(x >= y),
                _ => boolean(x == y),
            })
        }
        68 => {
            // Rounded once, from the integer (kayak-rt's `int_to_f32`).
            let w = int_wide(a)?;
            Ok(f32_word(match w.to_i64() {
                Some(n) => n as f32,
                None => w.decimal().parse().unwrap_or(f32::NAN),
            }))
        }
        71 => Ok(boolean(is_f32(a))),
        60..=70 => {
            let x = f32_of(a)?;
            match op {
                60 => Ok(f32_word(-x)),
                61 => Ok(f32_word(x.abs())),
                62 => Ok(f32_word(x.sqrt())),
                63 => Ok(f32_word(x.floor())),
                64 => Ok(f32_word(x.ceil())),
                65 => Ok(f32_word(x.trunc())),
                66 => Ok(f32_word(x.round_ties_even())),
                67 => f64_int(block, x as f64, "f32->int"),
                69 => d(x as f64),
                _ => string_in(block, &kayak_heap::write::f32_text(x)),
            }
        }
        _ => Err(format!("kc: no float operation {op}")),
    }
}

// ------------------------------------------------------------ datums made (C625)

/// A datum a literal writes, made (x64.kfx's `%utf8-of`, `%bytes-of`): of
/// op 0 a `utf8` of string `a`'s text, kayak-rt's `Utf8::of_str`'s layout
/// (a header of its bytes, kind utf8 or utf8-ascii, frozen, the bytes); of
/// op 1 a bytevector of list `a`'s bytes, kayak-rt's `bytes_object`'s (a
/// header, the count, the bytes); of op 2 a bytevector of `utf8` `a`'s
/// bytes (`utf8->bytes`). What `a` holds copied out first, as the
/// room had may move it.
fn datum_made(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let op = arg(args, 0) >> 3;
    let a = arg(args, 1);
    let (kind, bytes, count_word): (u64, Vec<u8>, bool) = if op == 0 {
        let t = string_text(a);
        let k = if t.is_ascii() {
            KIND_UTF8_ASCII
        } else {
            KIND_UTF8
        };
        (k, t.into_bytes(), false)
    } else if op == 2 {
        // `utf8->bytes`: a `utf8`'s bytes, a bytevector.
        if !(a & TAG_MASK == TAG_BLOBLET
            && matches!(kind(a), KIND_UTF8 | KIND_UTF8_ASCII | KIND_UTF8_SLICE))
        {
            return Err("utf8->bytes of a value not a utf8".to_string());
        }
        (
            layout::kind("bytevector") as u64,
            utf8_text(a).into_bytes(),
            true,
        )
    } else {
        let mut bs = Vec::new();
        let mut rest = a;
        while rest != null() {
            if rest & TAG_MASK != TAG_PAIR {
                return Err(fail_words(4).to_string());
            }
            let (car, cdr) = pair(rest);
            bs.push(((car as i64) >> 3) as u8);
            rest = cdr;
        }
        (layout::kind("bytevector") as u64, bs, true)
    };
    let n = bytes.len();
    let lead = if count_word { 1 } else { 0 };
    let words = 1 + lead + n.div_ceil(8);
    let at = heap::words(block, words as u64)?;
    let suffix_bytes = if count_word { 8 * (words - 1) } else { n };
    let frozen_suffix = if count_word { 0 } else { 1 << 13 };
    set(
        at,
        layout::value::make_header(kind as u8, 0, suffix_bytes) | (1 << 12) | frozen_suffix,
    );
    if count_word {
        set(at + 8, n as u64);
    }
    for (i, chunk) in bytes.chunks(8).enumerate() {
        let mut w = [0u8; 8];
        w[..chunk.len()].copy_from_slice(chunk);
        set(at + 8 * (1 + lead + i) as u64, u64::from_ne_bytes(w));
    }
    Ok(at + 8 + TAG_BLOBLET)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_datum_made(args: *const u64, block: *mut u64) -> u64 {
    datum_made(args, block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_datum_made(args: *const u64, block: *mut u64) -> u64 {
    datum_made(args, block).unwrap_or_else(failed_here)
}

// ------------------------------------------------------------ conventions (C624)

/// The native convention kc's runtime keeps on this machine, declared,
/// one clause a line (C819): on x86_64 its own, kayak-jit's but for its
/// barrier, kc's (`before-store`, Fixpt's 8d6c8a65: kc's code's tests in
/// line, the routine `made.rs`'s `kcrt_made_remember`) and the state's
/// words that barrier reads; elsewhere kayak-jit's file, Fixpt's at the pin.
#[cfg(target_arch = "x86_64")]
pub const DECLARATION: &str = include_str!("native-x86_64.conv");
#[cfg(not(target_arch = "x86_64"))]
pub const DECLARATION: &str = include_str!("../../kayak-jit/src/native-arm64.conv");

/// Every convention kc's runtime supports, its own first (`native-
/// conventions`, C819): and kayak-jit's, Fixpt's whose barrier marks cards,
/// whose made code is lent no card table (`made.rs`), so that a program
/// written for it runs as long as it stores nothing.
#[cfg(target_arch = "x86_64")]
pub const DECLARATIONS: &[&str] = &[
    DECLARATION,
    include_str!("../../kayak-jit/src/native-x86_64.conv"),
];
#[cfg(not(target_arch = "x86_64"))]
pub const DECLARATIONS: &[&str] = &[DECLARATION];

/// `(native-convention)`: its clauses, each a string, a list, in order
/// (kayak-rt's `native_convention`). `(native-conventions)` (Fixpt's
/// 8d6c8a65; C818, C819), its argument the fixnum 1: every convention kc's
/// runtime supports ([`DECLARATIONS`]), each a list so, in a list.
///
/// Each string its own room (C819): made in one room, as since C624, the
/// strings and pairs of a declaration (some 14 KB) were past
/// `LARGE_BYTES`, so the room was a large object of its own, which the
/// collector takes for one object, the strings and pairs in it none (the
/// stress mode's verification: "a field's word … points into the
/// allocation …, at no object"). The strings made so far held as exact
/// roots (`made::holding`) while the next is made; then the pairs, room
/// had at once (a few dozen), filled from what is held, as a collection
/// may have moved it.
fn native_convention_list(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let every = arg(args, 0) == fixnum(1);
    let decls: &[&str] = if every { DECLARATIONS } else { &[DECLARATION] };
    let each: Vec<Vec<Vec<u32>>> = decls
        .iter()
        .map(|d| d.lines().filter(|l| !l.is_empty()).map(points_of).collect())
        .collect();
    let strings: usize = each.iter().map(|ss| ss.len()).sum();
    let lists = if every { decls.len() } else { 0 };
    // The strings' values, exact roots while the others are made: a fixnum
    // till its string is.
    let mut made = vec![fixnum(0); strings].into_boxed_slice();
    let slots: Vec<usize> = made.iter_mut().map(|w| w as *mut u64 as usize).collect();
    kayak_heap::roots::runtime_slots(Some(made::roots));
    made::holding(slots.into_iter(), || {
        let mut k = 0;
        for ss in &each {
            for ps in ss {
                let v = points_in(block, ps)?;
                // SAFETY: `made`'s word `k`, this thread's, which no
                // collection reads but through its slot.
                unsafe { std::ptr::write_volatile(&mut made[k], v) };
                k += 1;
            }
        }
        let at = heap::words(block, 2 * (strings + lists) as u64)?;
        let mut p = at;
        let mut k = 0;
        let mut heads = Vec::with_capacity(each.len());
        for ss in &each {
            let first = k;
            k += ss.len();
            let mut head = null();
            for j in (first..k).rev() {
                // SAFETY: as above; read after the room, which may have moved it.
                set(p, unsafe { std::ptr::read_volatile(&made[j]) });
                set(p + 8, head);
                head = p + TAG_PAIR;
                p += 16;
            }
            heads.push(head);
        }
        if !every {
            return Ok(heads[0]);
        }
        let mut all = null();
        for &h in heads.iter().rev() {
            set(p, h);
            set(p + 8, all);
            all = p + TAG_PAIR;
            p += 16;
        }
        Ok(all)
    })
}

// ------------------------------------------------------------ made code (C814)

/// `(native-code?)`: whether this machine runs code a program makes.
#[unsafe(no_mangle)]
pub extern "C" fn kc_native_code() -> u64 {
    boolean(made::native_code())
}

/// `(seal-code b)` (`made.rs`): its code bloblet's reference.
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_seal_code(args: *const u64, _block: *mut u64) -> u64 {
    made::seal(arg(args, 0)).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_seal_code(args: *const u64, _block: *mut u64) -> u64 {
    made::seal(arg(args, 0)).unwrap_or_else(failed_here)
}

/// A native procedure's call (`made.rs`), its closure and arguments in
/// the state's words, their count the stack word.
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_native_call(args: *const u64, block: *mut u64) -> u64 {
    made::call(arg(args, 0), block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_native_call(args: *const u64, block: *mut u64) -> Answered {
    match made::call(arg(args, 0), block) {
        Ok(value) => Answered { value, failed: 0 },
        Err(m) => Answered {
            value: failed_here(m),
            failed: 1,
        },
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_native_convention(args: *const u64, block: *mut u64) -> u64 {
    native_convention_list(args, block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_native_convention(args: *const u64, block: *mut u64) -> u64 {
    native_convention_list(args, block).unwrap_or_else(failed_here)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_float_op(args: *const u64, block: *mut u64) -> u64 {
    float_op(args, block).unwrap_or_else(|m| failed(&m))
}

/// `(datum-list->vector l)`, Fixpt's `list->vector`: a vector (kind 3) of
/// `l`'s elements, laid out as Fixpt's `alloc` lays one: the header, the
/// elements, a trailer, the value past it; none, a header alone. The room
/// had at once and `l` read again after; `l` not a list fails as `cdr` of
/// a non-pair does.
fn list_vector(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let mut n = 0;
    let mut rest = arg(args, 0);
    while rest != null() {
        if rest & TAG_MASK != TAG_PAIR {
            return Err(fail_words(4).to_string());
        }
        n += 1;
        rest = pair(rest).1;
    }
    if n == 0 {
        let at = heap::words(block, 1)?;
        set(at, TAG_HEADER | (KIND_VECTOR << 3));
        return Ok(at + 8 + TAG_BLOBLET);
    }
    if n + 1 > MOST_FIELDS {
        return Err("kc: not yet: a vector of more than 262142 elements".to_string());
    }
    let at = heap::words(block, n + 2)?;
    set(at, TAG_HEADER | (KIND_VECTOR << 3) | ((n + 1) << 14));
    let mut rest = arg(args, 0);
    for k in 0..n {
        let (car, cdr) = pair(rest);
        set(at + 8 * (k + 1), car);
        rest = cdr;
    }
    set(at + 8 * (n + 1), TAG_TRAILER | ((n + 1) << 3));
    Ok(at + 8 * (n + 2) + TAG_BLOBLET)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_list_to_vector(args: *const u64, block: *mut u64) -> u64 {
    list_vector(args, block).unwrap_or_else(|m| failed(&m))
}

/// `(string-search s sub from)` (C474), Fixpt's (`Heap::string_search`):
/// where `sub` is first in `s` at or after `from` (taken as 0 if below it),
/// by code points, as a fixnum; -1 if it is not.
#[unsafe(no_mangle)]
pub extern "C" fn kc_string_search(s: u64, sub: u64, from: u64) -> u64 {
    let from = ((from as i64) >> 3).max(0) as usize;
    let found = kayak_heap::text::search(string_points(s), string_points(sub), from);
    fixnum(found.map_or(-1, |i| i as i64))
}

/// `(error message)`, FX-26's: the run fails, saying the message.
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_error(v: u64, state: *const u64) -> Raised {
    raised(&string_text(v), state)
}

// ------------------------------------------------------------ control

/// A prompt's record (C458, x64.kfx's `x64-emit-prompt`): the prompt
/// before it, its tag, its frame's stack pointer, its handler's call.
const R_PREV: u64 = 0;
const R_TAG: u64 = 8;
const R_SP: u64 = 16;
/// An offset of no record, in a continuation's copy: past its segment.
const NO_RECORD: u64 = (-8i64) as u64;
/// A continuation's copy's kind (C620): Fixpt's continuation's, traced as
/// an array's, so that a value is written as Fixpt writes one
/// (`#<continuation>`, the engine's `show.rs`: a closure over one).
const KIND_CONTINUATION: u64 = layout::kind("continuation") as u64;
const ONCE: u64 = 8;
const RESUMED: u64 = 16;
const WHOLE: u64 = 32;
/// A mark's value in its record (C460): where a prompt's handler is.
const R_VALUE: u64 = 24;
/// The most fields a header holds (Fixpt's 18 bits; kc makes no large one).
const MOST_FIELDS: u64 = layout::H_FIELDS.max();

/// A continuation's copy's word `k` (C459): a bloblet of kind 14 (C620), its
/// fields below its trailer, the first just below it, so that `kc_resume`
/// reads its bytes at -20 from the value. Its words: the segment's bytes,
/// the innermost prompt's record's offset in it (or `NO_RECORD`), its
/// flags (8 once only, 16 resumed, 32 whole: C460's `cwcc`), then the
/// segment's words, each record's (a prompt's or a mark's) stack addresses
/// made offsets in it.
fn copy_at(v: u64, k: u64) -> u64 {
    v - TAG_BLOBLET - 8 * (k + 2)
}

/// `(call-with-composable-continuation f tag)` and its one-shot twin
/// (C459), as Fixpt's native convention takes one: the frames from the
/// capture's return (`args + 40`, x64.kfx's `kc_capture`) up to the return
/// to the prompt of `tag` (just below its record's stack pointer) copied
/// into the heap, and a closure of `kc_resume` over the copy. Its stack
/// words: the procedure, the tag, the innermost prompt, `kc_resume`'s
/// address, and its flags (8 once only; 32 whole, C460's `cwcc`, whose
/// second word is the run's stack pointer, `kc_run_base`, not a tag: the
/// segment then up to the run's return).
fn captured(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let chain = arg(args, 2);
    let top = args as u64 + 40;
    let end = if arg(args, 4) & WHOLE != 0 {
        arg(args, 1) - 8
    } else {
        let mut at = chain;
        while at != 0 && word(at + R_TAG) != arg(args, 1) {
            at = word(at + R_PREV);
        }
        if at == 0 {
            return Err(fail_words(11).to_string());
        }
        word(at + R_SP) - 8
    };
    if end < top {
        return Err("kc: a continuation taken outside a run".to_string());
    }
    let len = (end - top) / 8;
    let fields = 3 + len;
    if fields + 1 > MOST_FIELDS {
        return Err("kc: not yet: a continuation of more than 262140 words".to_string());
    }
    // The copy and its closure at once; the stack's words moved by any
    // collection, so read after.
    let room = heap::words(block, fields + 2 + 5)?;
    let suffix = room + 8 * (fields + 2);
    set(
        room,
        TAG_HEADER | (KIND_CONTINUATION << 3) | ((fields + 1) << 14),
    );
    set(suffix - 8, TAG_TRAILER | ((fields + 1) << 3));
    let v = suffix + TAG_BLOBLET;
    for j in 0..len {
        set(copy_at(v, 3 + j), word(top + 8 * j));
    }
    // The records inside the segment, innermost first: their stack
    // addresses made offsets in it.
    let inside = |r: u64| r >= top && r < end;
    set(copy_at(v, 0), 8 * len);
    set(
        copy_at(v, 1),
        if inside(chain) {
            chain - top
        } else {
            NO_RECORD
        },
    );
    set(copy_at(v, 2), arg(args, 4));
    let mut r = chain;
    while inside(r) {
        let j = (r - top) / 8;
        let prev = word(r + R_PREV);
        set(
            copy_at(v, 3 + j),
            if inside(prev) { prev - top } else { NO_RECORD },
        );
        set(copy_at(v, 3 + j + 2), word(r + R_SP) - top);
        r = prev;
    }
    // The closure (x64.kfx's `x64-emit-closure`, of one free value).
    let c = suffix;
    set(c, TAG_HEADER | (KIND_CLOSURE << 3) | (4 << 14));
    set(c + 8, v);
    set(c + 16, arg(args, 3));
    set(c + 24, 0);
    set(c + 32, TAG_TRAILER | (4 << 3));
    Ok(c + 40 + TAG_BLOBLET)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_capture(args: *const u64, block: *mut u64) -> u64 {
    captured(args, block).unwrap_or_else(|m| failed(&m))
}

/// A continuation resumed (C459, x64.kfx's `kc_resume`): its copy `v` put
/// at `dest`, its prompts' records made the innermost on the current ones
/// (`chain`; of a whole one, none: what it replaces had them); the
/// innermost record then, with 1 added (so never 0, which says a failure
/// in process).
fn resumed(v: u64, dest: u64, chain: u64) -> Result<u64, String> {
    let flags = word(copy_at(v, 2));
    if flags & ONCE != 0 {
        if flags & RESUMED != 0 {
            return Err(fail_words(12).to_string());
        }
        set(copy_at(v, 2), flags | RESUMED);
    }
    let chain = if flags & WHOLE != 0 { 0 } else { chain };
    let len = word(copy_at(v, 0)) / 8;
    for j in 0..len {
        set(dest + 8 * j, word(copy_at(v, 3 + j)));
    }
    let mut off = word(copy_at(v, 1));
    let head = if off == NO_RECORD { chain } else { dest + off };
    while off != NO_RECORD {
        let r = dest + off;
        let prev = word(r + R_PREV);
        set(r + R_SP, dest + word(r + R_SP));
        set(
            r + R_PREV,
            if prev == NO_RECORD {
                chain
            } else {
                dest + prev
            },
        );
        off = prev;
    }
    Ok(head | 1)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_resume_copy(v: u64, dest: u64, chain: u64) -> u64 {
    resumed(v, dest, chain).unwrap_or_else(|m| failed(&m))
}

/// A list of `values`, innermost first, in kc's heap (C460), room had at
/// once; `values` read after, as the collection may have moved them.
fn listed(block: *mut u64, n: u64, values: impl Fn() -> Vec<u64>) -> Result<u64, String> {
    if n == 0 {
        return Ok(null());
    }
    let at = heap::words(block, 2 * n)?;
    let vs = values();
    for (k, &x) in vs.iter().enumerate() {
        let k = k as u64;
        set(at + 16 * k, x);
        set(
            at + 16 * k + 8,
            if k + 1 < n {
                at + 16 * (k + 1) + TAG_PAIR
            } else {
                null()
            },
        );
    }
    Ok(at + TAG_PAIR)
}

/// The marks of key `arg 0` on the chain from `arg 1` (C460,
/// `current-marks`), innermost first.
fn current_marks(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let of = || {
        let mut out = Vec::new();
        let mut r = arg(args, 1);
        while r != 0 {
            if word(r + R_TAG) == arg(args, 0) {
                out.push(word(r + R_VALUE));
            }
            r = word(r + R_PREV);
        }
        out
    };
    listed(block, of().len() as u64, of)
}

/// The marks of key `arg 1` a continuation `arg 0` took (C460,
/// `marks-of`): in its copy (the closure's free value), innermost first.
fn marks_of(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let of = || {
        let v = word(arg(args, 0) - TAG_BLOBLET - 32);
        let mut out = Vec::new();
        let mut off = word(copy_at(v, 1));
        while off != NO_RECORD {
            let j = off / 8;
            if word(copy_at(v, 3 + j + 1)) == arg(args, 1) {
                out.push(word(copy_at(v, 3 + j + 3)));
            }
            off = word(copy_at(v, 3 + j));
        }
        out
    };
    listed(block, of().len() as u64, of)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_current_marks(args: *const u64, block: *mut u64) -> u64 {
    current_marks(args, block).unwrap_or_else(|m| failed(&m))
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_marks_of(args: *const u64, block: *mut u64) -> u64 {
    marks_of(args, block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_current_marks(args: *const u64, block: *mut u64) -> u64 {
    current_marks(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_marks_of(args: *const u64, block: *mut u64) -> u64 {
    marks_of(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_capture(args: *const u64, block: *mut u64) -> u64 {
    captured(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_resume_copy(v: u64, dest: u64, chain: u64) -> u64 {
    resumed(v, dest, chain).unwrap_or_else(failed_here)
}

/// An array's index past its end, or below 0 (C422): kc's words, in a
/// string's way; Fixpt's machines each say it their own way.
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_array_index_fail(len: u64, state: *const u64) -> Raised {
    raised(&format!("array index out of range (length {len})"), state)
}

/// `make-array` of a length below 0.
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_make_array_fail(_: u64, state: *const u64) -> Raised {
    raised("a bloblet's field count must be non-negative", state)
}

/// `string-ref` past its string's end, as Fixpt says it.
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_string_index_fail(len: u64, state: *const u64) -> Raised {
    raised(&format!("string index out of range (length {len})"), state)
}

/// Room in the heap (C453; C541, the shared heap's), asked by kc's code
/// (x64.kfx's `kc_gc_call`) where an allocation of `need` bytes does not fit: its stack pointer
/// `sp`, its block `block` (the writable address of `kc_gc`). The heap
/// after, or the run ended.
#[unsafe(no_mangle)]
pub extern "C" fn kc_collect(need: u64, sp: u64, block: *mut u64) -> Heap {
    heap::collect(need, sp, block).unwrap_or_else(|m| failed(&m))
}

/// A built program's failure: said, as `fixpt eval` says one, and the run
/// ended.
pub fn failed(message: &str) -> ! {
    eprintln!("evaluation failed: {message}");
    std::process::exit(1)
}

// ------------------------------------------------------------ in process

std::thread_local! {
    /// What the last routine that failed in process said (C452).
    static FAILURE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// A routine's failure in process: its words kept, and 0, which no value
/// these routines make is, for the code to go back to the trampoline.
fn failed_here(message: String) -> u64 {
    FAILURE.with(|f| *f.borrow_mut() = Some(message));
    0
}

/// What the last failure in process said, taken (`kayak:kc-failure/1`).
pub fn failure_taken() -> String {
    FAILURE.with(|f| f.borrow_mut().take()).unwrap_or_default()
}

/// What kc's code wrote in process (C454), each value's line: given to
/// KFX (`kayak:kc-output/1`), which writes it (`kc run`) or reads its last
/// line (a transformer's answer). The process's, not a thread's (K8 step
/// 3.5): a process placed on another worker writes here too, in one order
/// with the first worker's values.
static OUTPUT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn output() -> std::sync::MutexGuard<'static, String> {
    OUTPUT.lock().unwrap_or_else(|e| e.into_inner())
}

std::thread_local! {
    /// What a transformer's run in process is given (C454,
    /// `kayak:kc-give/1`): its expansion's tag and its use, as a built
    /// transformer's `--apply` reads them from its standard input.
    static GIVEN: std::cell::RefCell<(String, String)> = const { std::cell::RefCell::new((String::new(), String::new())) };
}

/// Text kc's code wrote in process (C546, `write-out`), after the values
/// written before it.
pub(crate) fn output_push(s: &str) {
    output().push_str(s);
}

std::thread_local! {
    /// Whether kc's code runs in process (`here_sched`), not built.
    static HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether kc's code runs in process.
pub(crate) fn here() -> bool {
    HERE.get()
}

/// kc's code's output in process, taken.
pub fn output_taken() -> String {
    std::mem::take(&mut *output())
}

/// A transformer's input in process: the tag on its first line, the use
/// after.
pub fn give(input: &str) {
    let (tag, used) = input.split_once('\n').unwrap_or((input, ""));
    GIVEN.with(|g| *g.borrow_mut() = (tag.to_string(), used.to_string()));
}

extern "C" fn here_show(v: u64) {
    let line = written(v);
    let mut o = output();
    o.push_str(&line);
    o.push('\n');
}

/// What the transformer is given (`give`): the use (0) or the tag (the
/// fixnum 1), a string in kc's heap (C455).
fn given_in(args: *const u64, block: *mut u64) -> Result<u64, String> {
    let s = GIVEN.with(|g| {
        let g = g.borrow();
        if arg(args, 0) == 0 {
            g.1.clone()
        } else {
            g.0.clone()
        }
    });
    string_in(block, &s)
}

#[unsafe(no_mangle)]
pub extern "C" fn kcrt_given(args: *const u64, block: *mut u64) -> u64 {
    given_in(args, block).unwrap_or_else(|m| failed(&m))
}

extern "C" fn here_given(args: *const u64, block: *mut u64) -> u64 {
    given_in(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_string_append(args: *const u64, block: *mut u64) -> u64 {
    string_appended(args, block).unwrap_or_else(failed_here)
}

/// A run's start in process (C454): the heap the code is given is the
/// first space again, the collector's own spaces dropped (the run
/// before's region, dropped whole, what this runtime made there with it,
/// C455).
/// kc's code's write barrier (C538): before each store of a value into a
/// heap object (`set`, `array-set!`; after it till C579), the slot's
/// address and the value, the heap's barrier's (C541: a built program's
/// heap has generations too; incremental marking's snapshot reads the
/// value overwritten). Its state block's word 1216 given the address of
/// the thread's marking word (C590), which kc's code tests inline first.
#[unsafe(no_mangle)]
pub extern "C" fn kc_remember(slot: u64, new: u64, state: *mut u64) {
    heap::before_store(slot, new);
    heap::know_marking(state);
}

extern "C" fn here_remember(slot: u64, new: u64, state: *mut u64) {
    heap::before_store(slot, new);
    heap::know_marking(state);
}

extern "C" fn here_gc_reset() {
    heap::reset();
}

extern "C" fn here_fail(what: u64, state: *const u64) -> Raised {
    raised_here(fail_words(what).to_string(), state)
}

extern "C" fn here_array_index_fail(len: u64, state: *const u64) -> Raised {
    raised_here(format!("array index out of range (length {len})"), state)
}

extern "C" fn here_make_array_fail(_: u64, state: *const u64) -> Raised {
    raised_here(
        "a bloblet's field count must be non-negative".to_string(),
        state,
    )
}

extern "C" fn here_string_index_fail(len: u64, state: *const u64) -> Raised {
    raised_here(format!("string index out of range (length {len})"), state)
}

extern "C" fn here_substring(args: *const u64, block: *mut u64) -> u64 {
    substring_of(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_collect(need: u64, sp: u64, block: *mut u64) -> Heap {
    heap::collect(need, sp, block).unwrap_or_else(|m| {
        failed_here(m);
        Heap { next: 0, end: 0 }
    })
}

extern "C" fn here_append(args: *const u64, block: *mut u64) -> u64 {
    appended(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_reverse(args: *const u64, block: *mut u64) -> u64 {
    reversed(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_int_to_string(args: *const u64, block: *mut u64) -> u64 {
    int_string(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_written(args: *const u64, block: *mut u64) -> u64 {
    written_string(args, block).unwrap_or_else(failed_here)
}

/// Its value may be 0, a fixnum's (C572: `(- n n)`), so its failure is
/// said apart, as `%sched`'s is.
extern "C" fn here_float_op(args: *const u64, block: *mut u64) -> Answered {
    match float_op(args, block) {
        Ok(value) => Answered { value, failed: 0 },
        Err(m) => Answered {
            value: failed_here(m),
            failed: 1,
        },
    }
}

extern "C" fn here_int_op(args: *const u64, block: *mut u64) -> Answered {
    match int_op(args, block) {
        Ok(value) => Answered { value, failed: 0 },
        Err(m) => Answered {
            value: failed_here(m),
            failed: 1,
        },
    }
}

extern "C" fn here_char_to_string(args: *const u64, block: *mut u64) -> u64 {
    char_string(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_f64_to_string(args: *const u64, block: *mut u64) -> u64 {
    f64_string(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_list_to_vector(args: *const u64, block: *mut u64) -> u64 {
    list_vector(args, block).unwrap_or_else(failed_here)
}

extern "C" fn here_error(v: u64, state: *const u64) -> Raised {
    raised_here(string_text(v), state)
}

/// The address of the routine kc's code names `name` (`kc_show`, ...), as
/// it is called in process (`kayak:kc-routine/1`): the routine itself, or,
/// of one that may fail, its variant that answers 0 instead of ending the
/// run; 0 if there is none of that name.
pub fn routine(name: &str) -> u64 {
    let f: *const () = match name {
        "kc_show" => here_show as *const (),
        "kcrt_given" => here_given as *const (),
        "kc_gc_reset" => here_gc_reset as *const (),
        "kc_remember" => here_remember as *const (),
        "kc_fail" => here_fail as *const (),
        "kc_intern" => kc_intern as *const (),
        "kc_string_eq" => kc_string_eq as *const (),
        "kc_string_lt" => kc_string_lt as *const (),
        "kcrt_string_append" => here_string_append as *const (),
        "kcrt_substring" => here_substring as *const (),
        "kcrt_sched" => here_sched as *const (),
        "kcrt_preempt_due" => kcrt_preempt_due as *const (),
        "kcrt_preempt_done" => kcrt_preempt_done as *const (),
        "kc_symbol_to_string" => kc_symbol_to_string as *const (),
        "kc_is_string" => kc_is_string as *const (),
        "kc_is_symbol" => kc_is_symbol as *const (),
        "kc_is_procedure" => kc_is_procedure as *const (),
        "kc_is_kind" => kc_is_kind as *const (),
        "kcrt_append" => here_append as *const (),
        "kcrt_reverse" => here_reverse as *const (),
        "kcrt_int_to_string" => here_int_to_string as *const (),
        "kcrt_written" => here_written as *const (),
        "kcrt_int_op" => here_int_op as *const (),
        "kcrt_float_op" => here_float_op as *const (),
        "kcrt_native_convention" => here_native_convention as *const (),
        "kc_native_code" => kc_native_code as *const (),
        "kcrt_seal_code" => here_seal_code as *const (),
        "kcrt_native_call" => here_native_call as *const (),
        "kcrt_datum_made" => here_datum_made as *const (),
        "kcrt_char_to_string" => here_char_to_string as *const (),
        "kc_char_whitespace" => kc_char_whitespace as *const (),
        "kc_char_numeric" => kc_char_numeric as *const (),
        "kc_string_hash" => kc_string_hash as *const (),
        "kc_symbol_hash" => kc_symbol_hash as *const (),
        "kcrt_f64_to_string" => here_f64_to_string as *const (),
        "kcrt_list_to_vector" => here_list_to_vector as *const (),
        "kc_error" => here_error as *const (),
        "kc_string_search" => kc_string_search as *const (),
        "kc_bytevector_length" => kc_bytevector_length as *const (),
        "kcrt_bytevector_u8_ref" => here_bytevector_u8_ref as *const (),
        "kcrt_make_bloblet" => here_make_bloblet as *const (),
        "kc_bloblet_bytes" => kc_bloblet_bytes as *const (),
        "kcrt_bloblet_byte" => here_bloblet_byte as *const (),
        "kcrt_bloblet_set_byte" => here_bloblet_set_byte as *const (),
        "kcrt_bloblet_settable" => here_bloblet_settable as *const (),
        "kcrt_bloblet_freeze" => here_bloblet_freeze as *const (),
        "kcrt_suffix_ref" => here_suffix_ref as *const (),
        "kcrt_suffix_fits" => here_suffix_fits as *const (),
        "kcrt_suffix_ref_add" => here_suffix_ref_add as *const (),
        "kc_suffix_ref_owner" => kc_suffix_ref_owner as *const (),
        "kc_suffix_ref_offset" => kc_suffix_ref_offset as *const (),
        "kcrt_blobref_get" => here_blobref_get as *const (),
        "kcrt_blobref_set" => here_blobref_set as *const (),
        "kc_blobref_length" => kc_blobref_length as *const (),
        "kcrt_blobref_index" => here_blobref_index as *const (),
        "kcrt_flat_tag" => here_flat_tag as *const (),
        "kcrt_flat_variant" => here_flat_variant as *const (),
        "kcrt_flat_no_arm" => here_flat_no_arm as *const (),
        "kcrt_make_flatarray" => here_make_flatarray as *const (),
        "kc_flatarray_length" => kc_flatarray_length as *const (),
        "kcrt_flatarray_ref" => here_flatarray_ref as *const (),
        "kcrt_flatarray_set" => here_flatarray_set as *const (),
        "kcrt_fixed_op" => here_fixed_op as *const (),
        "kc_is_utf8" => kc_is_utf8 as *const (),
        "kcrt_utf8_to_string" => here_utf8_to_string as *const (),
        "kc_array_index_fail" => here_array_index_fail as *const (),
        "kc_make_array_fail" => here_make_array_fail as *const (),
        "kc_string_index_fail" => here_string_index_fail as *const (),
        "kc_collect" => here_collect as *const (),
        "kcrt_capture" => here_capture as *const (),
        "kcrt_resume_copy" => here_resume_copy as *const (),
        "kcrt_current_marks" => here_current_marks as *const (),
        "kcrt_marks_of" => here_marks_of as *const (),
        _ => return 0,
    };
    f as usize as u64
}

/// A value other than a pair as Fixpt writes it.
fn atom(v: u64) -> String {
    match v & TAG_MASK {
        TAG_FIXNUM => ((v as i64) >> 3).to_string(),
        TAG_IMMEDIATE => {
            let payload = v >> IMM_PAYLOAD_SHIFT;
            match (v >> IMM_SHIFT) & IMM_MASK {
                IMM_FALSE => "#f".into(),
                IMM_TRUE => "#t".into(),
                IMM_NULL => "()".into(),
                IMM_UNIT => "#u".into(),
                // An `f32` (C623), as Fixpt writes one.
                IMM_F32 => kayak_heap::write::f32_text(f32::from_bits((v >> 32) as u32)),
                IMM_CHAR => {
                    let mut out = String::new();
                    put_char(
                        &mut out,
                        char::from_u32(payload as u32).unwrap_or('\u{fffd}'),
                    );
                    out
                }
                k => format!("#<immediate {k}>"),
            }
        }
        // A bloblet, by its kind: a string, a symbol (C421); a closure
        // (C412), which Fixpt writes by its machine's name for it, this
        // kc's.
        TAG_BLOBLET => match kind(v) {
            KIND_STRING => {
                let mut out = String::new();
                put_string(&mut out, &string_text(v));
                out
            }
            // Between bars where it would not read back bare (Fixpt's
            // 33b3eb34); a keyword, a symbol named `#:NAME` here, as one.
            KIND_SYMBOL => {
                let mut out = String::new();
                kayak_heap::write::put_symbol_or_keyword(
                    &mut out,
                    &string_text(kc_symbol_to_string(v)),
                );
                out
            }
            // A bignum (C572), its decimal digits.
            KIND_BIGNUM => int_wide(v).map_or_else(|m| m, |w| w.decimal()),
            // An `f64` (C623).
            KIND_FLONUM => kayak_heap::write::f64_text(f64::from_bits(word(v - TAG_BLOBLET))),
            // A `utf8` and a bytevector (C625), as Fixpt writes them.
            KIND_UTF8 | KIND_UTF8_ASCII | KIND_UTF8_SLICE => {
                let mut out = String::from("#utf8");
                put_string(&mut out, &utf8_text(v));
                out
            }
            k if k == layout::kind("bytevector") as u64 => {
                let n = word(v - TAG_BLOBLET);
                // SAFETY: a bytevector's `n` bytes, after its count's word,
                // within its object, alive for the run.
                let bytes = unsafe {
                    std::slice::from_raw_parts((v - TAG_BLOBLET + 8) as *const u8, n as usize)
                };
                let parts: Vec<String> = bytes.iter().map(|b| b.to_string()).collect();
                format!("#u8({})", parts.join(" "))
            }
            // A continuation, a closure over its copy (`captured`), as
            // Fixpt writes one (C620).
            KIND_CLOSURE if continuation_closure(v) => "#<continuation>".into(),
            KIND_CLOSURE => "#<procedure>".into(),
            // A ref, Fixpt's box, by what it holds (C424).
            KIND_BOX => format!("#<box {}>", written(word(v - TAG_BLOBLET - 16))),
            // A sum, by its tag; a product, by how many fields (C423), as
            // Fixpt writes them: its tag field 2 back, a symbol.
            KIND_SUM => format!(
                "#<sum {}>",
                string_text(kc_symbol_to_string(word(v - TAG_BLOBLET - 16)))
            ),
            KIND_PRODUCT => format!("#<product of {}>", (word(v - TAG_BLOBLET - 8) >> 3) - 1),
            // An array (C422), as Fixpt writes a bloblet: its fields with its
            // trailer.
            KIND_BLOBLET => format!(
                "#<bloblet {} fields 0 bytes>",
                word(v - TAG_BLOBLET - 8) >> 3
            ),
            k => format!("#<object of kind {k}>"),
        },
        _ => format!("#<value {v:#x}>"),
    }
}

/// A failure of kc's code, by number (`kc/x64.kfx`'s `fail-…`), in
/// Fixpt's words.
pub fn fail_words(what: u64) -> &'static str {
    match what {
        1 => "not a Unicode scalar value",
        4 => "car or cdr of a non-pair",
        // kc's own: the collector's space past its most (C453).
        5 => "kc: the heap past its most (2^31 words)",
        // kc's own, not Fixpt's: its `i64`s are fixnums alone, as yet
        // (its `int`s past one bignums since C572).
        2 => "kc: not yet: an i64 past a fixnum",
        3 => "division by zero",
        // kc's own: the checker finds every tag a sum may have its arm.
        7 => "kc: a sum no arm of its tagcase is for",
        // The stack past its limit (C451), as kayak-rt says Fixpt's trap.
        8 => "stack overflow",
        // kc's own: a transformer's program run with no transformer (C448).
        9 => "kc: this program has no transformer to apply",
        // An abort no prompt of its tag delimits (C458), as Fixpt's native
        // machines say it.
        10 => "abort: no prompt for this tag",
        // A capture no prompt of its tag delimits (C459), as Fixpt's native
        // machines say it.
        11 => "call-with-composable-continuation: no prompt for this tag",
        // A one-shot continuation resumed again (C459), FX-26's words.
        12 => "a one-shot continuation resumed twice",
        _ => "a failure kc's runtime has no words for",
    }
}

/// A failure of kc's code, said as `fixpt eval` says a failure, and the
/// run ended.
#[unsafe(no_mangle)]
pub extern "C" fn kcrt_fail(what: u64, state: *const u64) -> Raised {
    raised(fail_words(what), state)
}

/// What a failure of kc's code comes to (C544): the record of the
/// scheduler's prompt, if the failing task is of a monitored group, and
/// the value to abort to it with (unit), for kc's code to abort there as
/// `kc_abort` does (`kayak-kcrt`'s shims, x64.kfx's stubs in process): the
/// record and those inside it taken off the prompts' chain, the stack
/// pointer the record's, its handler's call taken; a record of 0, a
/// failure in process, said (`failed_here`).
#[repr(C)]
pub struct Raised {
    at: u64,
    value: u64,
}

fn caught(message: &str, state: *const u64) -> Option<Raised> {
    sched::task_failed(message, state).map(|at| Raised {
        at,
        value: sched::unit(),
    })
}

/// A built program's: caught, or the run ended.
fn raised(message: &str, state: *const u64) -> Raised {
    caught(message, state).unwrap_or_else(|| failed(message))
}

/// In process: caught, or said, and 0.
fn raised_here(message: String, state: *const u64) -> Raised {
    caught(&message, state).unwrap_or_else(|| Raised {
        at: failed_here(message),
        value: 0,
    })
}

/// A top-level expression's value, written on a line of its own, as
/// `fixpt eval` writes each (C407).
#[unsafe(no_mangle)]
pub extern "C" fn kc_show(v: u64) {
    // What a task's writes left parked written first (C547), so that no
    // value's line comes inside a write's bytes.
    sched::drained(Some(1));
    println!("{}", written(v));
}

/// A built run over (C547): what its tasks' writes left parked written,
/// not lost.
pub fn io_drained() {
    sched::drained(None);
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    /// The constants drawn from Fixpt's table (TODO §56, step 1) are those
    /// this crate wrote out before.
    #[test]
    fn the_table_gives_the_values_written_before() {
        assert_eq!(
            (
                TAG_MASK,
                TAG_FIXNUM,
                TAG_PAIR,
                TAG_IMMEDIATE,
                TAG_BLOBLET,
                TAG_TRAILER,
                TAG_HEADER
            ),
            (7, 0, 1, 3, 4, 5, 6)
        );
        assert_eq!((IMM_SHIFT, IMM_MASK, IMM_PAYLOAD_SHIFT), (3, 0b1_1111, 8));
        assert_eq!(
            (IMM_FALSE, IMM_TRUE, IMM_NULL, IMM_UNIT, IMM_CHAR),
            (0, 1, 2, 3, 8)
        );
        assert_eq!(
            (
                KIND_STRING,
                KIND_SYMBOL,
                KIND_VECTOR,
                KIND_FLONUM,
                KIND_CLOSURE,
                KIND_BOX
            ),
            (1, 2, 3, 5, 8, 10)
        );
        assert_eq!(
            (
                KIND_BLOBLET,
                KIND_CONTINUATION,
                KIND_SUM,
                KIND_PRODUCT,
                MOST_FIELDS
            ),
            (32, 14, 36, 37, 0x3_ffff)
        );
    }
}

#[cfg(test)]
mod strings_as_points {
    use super::*;

    /// kc's string routines over code points (C536): equal, ordered,
    /// hashed and searched as kayak-rt's strings are (`kayak_heap::text`).
    #[test]
    fn compared_hashed_searched() {
        let (a, b, c) = (
            make_string("héllo"),
            make_string("héllo"),
            make_string("hëllo"),
        );
        assert_eq!(kc_string_eq(a, b), boolean(true));
        assert_eq!(kc_string_eq(a, c), boolean(false));
        assert_eq!(kc_string_lt(a, c), boolean(true));
        assert_eq!(kc_string_lt(c, a), boolean(false));
        assert_eq!(kc_string_hash(a), kc_string_hash(b));
        assert_eq!(
            kc_string_hash(a),
            fixnum(kayak_heap::text::string_hash(&points_of("héllo")))
        );
        assert_eq!(kc_string_search(a, make_string("l"), fixnum(0)), fixnum(2));
        assert_eq!(kc_string_search(a, make_string("l"), fixnum(4)), fixnum(-1));
        assert_eq!(string_text(a), "héllo");
    }
}

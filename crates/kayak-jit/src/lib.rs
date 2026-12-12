//! Machine code a program made, placed and run (`docs/research/native.md`,
//! decision 4; `CLAUDES_CHOICES.md` C116): FX-26's `seal-code` and
//! `native-procedure` (Fixpt's TODO §97), under Fixpt's native convention
//! (`(native-convention)`, Fixpt's `native-arm64.conv`, or on x86_64 its
//! `native-x86_64.conv`).
//!
//! - **The code area**: code bloblets, laid out as Fixpt's (a header, the
//!   fields, a trailer, the suffix), mapped twice, as Fixpt's is
//!   (`docs/object-model.md`, "A collected code area"): written through a
//!   read+write view, run from a read+execute view of the same pages, at a
//!   fixed distance, so nothing is ever both and nothing is re-protected.
//!   Its room taken first fit and given back ([`free`], C456), as Fixpt's
//!   area's is, never moving, a block freed joined to the free ones beside
//!   it; what frees it is the runtime's word, as kayak's heap collects
//!   nothing (C116). A block's generation, in a table beside the area, is
//!   each call's check ([`live`]): code freed is never run.
//! - **Objects in Fixpt's layout** that code reads and makes (closures,
//!   pairs), in memory of their own, never freed either.
//! - **The trampoline**: from Rust into the convention (on arm64 the
//!   state in `x24`, fuel `x28`, the stack's limit `x27`, the code's
//!   distance `x26`, the closure `x10`, the arguments `x1`–`x8`, their
//!   count `x9`; on x86_64 the state in `r15`, and fuel, the limit and the
//!   distance in it, the closure `rbx`, the arguments `rdi`, `rsi`, `r8`
//!   and the state's `reg4`–`reg8`, their count `r10`) and back, every
//!   register Rust keeps kept; nested, as native code calls Rust that
//!   calls native code.
//! - **The routines** the convention declares (`routines`), at the state's
//!   fields: `poll` gives the next slice of fuel; `overflow` and `trap` end
//!   the call in a failure; `cons` makes a pair; `foreign` calls what is
//!   not native code, a Rust procedure here ([`foreign_procedure`]), whose
//!   panic goes back through the native frames by the way the trampoline
//!   left and is resumed beyond. `bloblet` and `closure` are not kayak's
//!   yet: they end the call, naming themselves.
//!
//! Only on arm64 macOS and x86_64 Linux; elsewhere [`native_code`] is
//! false, and FX-26's `native-code?` with it.
//!
//! Ported from Fixpt's object model (C121; `scripts/fixpt-drift.py`); its
//! constants are tested against Fixpt's own (`tests/layout.rs`,
//! `tests/declaration.rs`):
//! fixpt-source: docs/object-model.md@5a102d2

use std::cell::Cell;
use std::sync::{Mutex, OnceLock};

/// The native convention kayak keeps on this machine, declared: one clause
/// a line, Fixpt's at the pin (`scripts/built-in.py` copies both), which
/// the constants below are tested against (`tests/declaration.rs`):
/// x86_64's on x86_64, arm64's everywhere else, as Fixpt chooses.
#[cfg(target_arch = "x86_64")]
pub const DECLARATION: &str = include_str!("native-x86_64.conv");
#[cfg(not(target_arch = "x86_64"))]
pub const DECLARATION: &str = include_str!("native-arm64.conv");

/// Fixpt's value layout, as its native convention declares it (`values`):
/// each from kayak-layout's table, Fixpt's own (TODO §56, step 1), under
/// the names this crate's users know.
pub mod layout {
    use kayak_layout as l;
    pub const TAG_MASK: u64 = l::TAG_MASK;
    pub const TAG_FIXNUM: u64 = l::tag("fixnum");
    pub const TAG_IMMEDIATE: u64 = l::tag("immediate");
    pub const TAG_BLOBLET: u64 = l::tag("bloblet");
    pub const TAG_TRAILER: u64 = l::tag("trailer");
    pub const TAG_HEADER: u64 = l::tag("header");
    pub const FIXNUM_SHIFT: u32 = l::TAG_BITS;
    pub const FIXNUM_BITS: u32 = l::value::FIXNUM_BITS;
    pub const FALSE: u64 = l::imm::FALSE;
    pub const TRUE: u64 = l::imm::TRUE;
    pub const NULL: u64 = l::imm::NULL;
    pub const UNIT: u64 = l::imm::UNIT;
    /// A character: its code point above bit 8, subtag 8.
    pub const CHAR_SUBTAG: u64 = (l::value::Value::char('\0').raw() >> l::TAG_BITS) & 0b1_1111;
    pub const CHAR_SHIFT: u32 =
        (l::value::Value::char('\u{1}').raw() ^ l::value::Value::char('\0').raw()).trailing_zeros();
    pub const TAG_PAIR: u64 = l::tag("pair");
    pub const KIND_STRING: u8 = l::kind("string");
    pub const KIND_BLOBLET: u8 = l::kind("bloblet");
    pub const KIND_CELLULAR_CLOSURE: u8 = l::kind("cellular-closure");
    pub const KIND_NATIVE_CLOSURE: u8 = l::kind("native-closure");
    pub const KIND_FLAT_ARRAY: u8 = l::kind("flat-array");
    /// A flat array's element code for `i64` (Fixpt's `FLAT_I64`), its one
    /// field, slot 2, beside its trailer.
    pub const FLAT_I64: u64 = 2;
    pub const FLAT_CODE: usize = 2;
    /// A native closure's fields, numbered as slots: the trailer is 1.
    pub const CLOSURE_CODE: usize = 2;

    /// A header: kind bits 3–10, fields frozen 12, suffix frozen 13, the
    /// count of fields (the trailer one) 14–31, the suffix's bytes 32–63.
    pub const fn header(
        kind: u8,
        fields: usize,
        bytes: usize,
        fields_frozen: bool,
        suffix_frozen: bool,
    ) -> u64 {
        TAG_HEADER
            | (kind as u64) << 3
            | (fields_frozen as u64) << 12
            | (suffix_frozen as u64) << 13
            | (fields as u64) << 14
            | (bytes as u64) << 32
    }

    /// A trailer, `distance` words after its header.
    pub const fn trailer(distance: usize) -> u64 {
        (distance as u64) << 3 | TAG_TRAILER
    }
}

/// The state's fields code reads and writes, by their byte offsets
/// (`state`), and its size in words.
pub mod state {
    pub const RUST_SP: usize = 0;
    pub const STACK_LIMIT: usize = 16;
    pub const FUEL: usize = 24;
    pub const TRAP: usize = 32;
    pub const PC: usize = 40;
    pub const ARGS: usize = 48;
    pub const CALLOUT: usize = 112;
    pub const NATIVE_SP: usize = 136;
    pub const FP: usize = 144;
    pub const TOP: usize = 152;
    pub const WORDS: usize = 160;
    pub const ALLOC_LIMIT: usize = 168;
    pub const CODE: usize = 176;
    pub const AUX: usize = 184;
    pub const NARGS: usize = 192;
    pub const CLO: usize = 200;
    pub const DELTA: usize = 208;
    pub const CODE_LO: usize = 216;
    pub const TRAP_STUB: usize = 280;
    pub const FOREIGN: usize = 288;
    pub const CLOSURE: usize = 296;
    pub const CARDS: usize = 304;
    pub const OVERFLOW: usize = 480;
    pub const RESERVE: usize = 552;
    pub const POLL: usize = 560;
    pub const CONS: usize = 568;
    pub const BLOBLET: usize = 576;
    /// x86_64's arguments past the third (`(state reg4)` … `(state reg8)`).
    pub const REG4: usize = 616;
    /// kayak's own, past what either machine's convention declares: where
    /// a routine that ends the call goes back to the trampoline.
    pub const LEAVE: usize = 656;
    /// kc's run's own words, past `LEAVE` (C466, kc/x64.kfx's
    /// `x64-state-args` and the layout above it): its prompts, run base,
    /// heap's next word, collector's block, entry's stack pointer, and its
    /// arguments past the sixth; one per run, never the image's.
    pub const KC_RUN: usize = 664;
    pub const WORDS_IN_STATE: usize = 156;
    /// kc's run's words fit: 3, the collector's 7, the entry's stack
    /// pointer, and 58 arguments, from `KC_RUN`.
    const _: () = assert!(KC_RUN + 8 * (3 + 7 + 1 + 58) <= 8 * WORDS_IN_STATE);
}

/// Whether this machine runs native code: arm64 macOS or x86_64 Linux, its
/// code area made.
pub fn native_code() -> bool {
    area().is_some()
}

/// `prefix`, then `n` cells of 0, in memory reserved and committed only as
/// it is touched (C139): a flat array too big to write out whole, as
/// tier 1's heap, reserved once at its most so that it never moves. None
/// where nothing can be reserved.
pub fn zeroed_cells(prefix: &[i64], n: usize) -> Option<&'static [Cell<i64>]> {
    let words = prefix.len().checked_add(n)?;
    let at = sys::reserve(words.checked_mul(8)?)?;
    if let Ok(mut r) = RESERVED.lock() {
        r.push((at, words * 8));
    }
    // SAFETY: a fresh private mapping of `words` words, zero and never
    // unmapped, so `'static`; `Cell<i64>` has `i64`'s layout.
    let all: &'static [Cell<i64>] =
        unsafe { std::slice::from_raw_parts(at as *const Cell<i64>, words) };
    for (c, &w) in all.iter().zip(prefix) {
        c.set(w);
    }
    Some(all)
}

/// The reservations `zeroed_cells` made, each its start and bytes, and the
/// ranges of them given an execute view: so that `exec_view` makes one only
/// of memory reserved here, page by page, once.
static RESERVED: std::sync::Mutex<Vec<(usize, usize)>> = std::sync::Mutex::new(Vec::new());
static VIEWED: std::sync::Mutex<Vec<(usize, usize, usize)>> = std::sync::Mutex::new(Vec::new());

/// The bytes of one page of this machine.
pub fn page_bytes() -> usize {
    sys::page_bytes()
}

/// A read+execute view of the `bytes` bytes at `at`, which must be whole
/// pages of a reservation `zeroed_cells` made, none of them viewed before:
/// those pages replaced by shared ones, zero as they were (so nothing should
/// have been written there), and mapped a second time, read+execute
/// (Fixpt's `exec_view`; the syscall `code:exec-view/1`). Its address, or
/// None where that cannot be.
pub fn exec_view(at: usize, bytes: usize) -> Option<usize> {
    let page = page_bytes();
    if bytes == 0 || !at.is_multiple_of(page) || !bytes.is_multiple_of(page) {
        return None;
    }
    let end = at.checked_add(bytes)?;
    let inside = RESERVED
        .lock()
        .ok()?
        .iter()
        .any(|&(s, n)| s <= at && end <= s + n);
    let mut viewed = VIEWED.lock().ok()?;
    if !inside || viewed.iter().any(|&(s, n, _)| at < s + n && s < end) {
        return None;
    }
    let rx = sys::exec_alias(at, bytes)?;
    viewed.push((at, bytes, rx));
    Some(rx)
}

/// After instructions are written in a view `exec_view` made, at `rx..rx +
/// len` (its addresses): make the instruction cache see them.
pub fn flush_view(rx: usize, len: usize) {
    sys::flush(rx, len)
}

/// The same, given the range by its read+write addresses, `at..at + len`,
/// which must lie in one view `exec_view` made: whether it did.
pub fn flush_written(at: usize, len: usize) -> bool {
    let Ok(viewed) = VIEWED.lock() else {
        return false;
    };
    match viewed
        .iter()
        .find(|&&(s, n, _)| s <= at && at.saturating_add(len) <= s + n)
    {
        Some(&(s, _, rx)) => {
            sys::flush(rx + (at - s), len);
            true
        }
        None => false,
    }
}

// ---------------------------------------------------------------- the area

/// The code area's size: reserved whole, nothing committed until touched.
const AREA_BYTES: usize = 256 << 20;

struct Area {
    /// Where the area's first byte is, in each view.
    rw: usize,
    rx: usize,
    /// Its room (C456).
    room: Mutex<Room>,
    /// Each 16-byte granule's generation, reserved whole: the one of the
    /// block that starts there while it lives, else 0.
    ids: usize,
}

/// The code area's room: the offset past every block ever taken, the
/// blocks given back below it (each offset's bytes, in order), and the
/// generations given so far.
struct Room {
    top: usize,
    free: std::collections::BTreeMap<usize, usize>,
    sealed: u64,
}

/// Where the area's granule of `at` (a read+write address) keeps its
/// generation.
fn id_at(a: &Area, at: usize) -> usize {
    a.ids + 8 * ((at - a.rw) / 16)
}

/// The code area and the data region after it, one reservation, so that
/// one card table covers both: a store into a code bloblet's field marks
/// a card as a store into any object's does.
struct Space {
    area: Area,
    data: Data,
}

fn space() -> Option<&'static Space> {
    static SPACE: OnceLock<Option<Space>> = OnceLock::new();
    SPACE
        .get_or_init(|| {
            let (rw, rx) = sys::map_space(AREA_BYTES, DATA_BYTES)?;
            let cards = sys::reserve((AREA_BYTES + DATA_BYTES) >> CARD_SHIFT)?;
            let ids = sys::reserve(AREA_BYTES / 2)?;
            Some(Space {
                area: Area {
                    rw,
                    rx,
                    room: Mutex::new(Room {
                        top: 0,
                        free: std::collections::BTreeMap::new(),
                        sealed: 0,
                    }),
                    ids,
                },
                data: Data {
                    base: rw + AREA_BYTES,
                    top: std::sync::atomic::AtomicUsize::new(0),
                    cards,
                },
            })
        })
        .as_ref()
}

fn area() -> Option<&'static Area> {
    space().map(|s| &s.area)
}

/// A code bloblet in the code area: where its suffix, its code, is in the
/// read+write view; how many fields it has, its trailer counted; its
/// suffix's bytes; and its block, where it starts and its bytes, and its
/// generation (C456). It never moves; it lives until [`free`]d.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Code {
    suffix: usize,
    fields: usize,
    bytes: usize,
    block: usize,
    size: usize,
    id: u64,
}

/// Room for `n` words in the code area, 16-byte aligned: the first block
/// given back that holds them, else past the top. Where, its bytes, and
/// its generation, which its first granule keeps.
fn take(n: usize) -> (usize, usize, u64) {
    let a = area().unwrap_or_else(|| panic!("seal-code: this machine runs no native code"));
    let mut r = a.room.lock().unwrap_or_else(|e| e.into_inner());
    let size = (8 * n).next_multiple_of(16);
    let fit = r
        .free
        .iter()
        .find(|&(_, &len)| len >= size)
        .map(|(&at, &len)| (at, len));
    let at = match fit {
        Some((at, len)) => {
            r.free.remove(&at);
            if len > size {
                r.free.insert(at + size, len - size);
            }
            at
        }
        None => {
            let at = r.top;
            if at + size > AREA_BYTES {
                panic!("seal-code: the code area is full");
            }
            r.top = at + size;
            at
        }
    };
    r.sealed += 1;
    let id = r.sealed;
    sys::put(id_at(a, a.rw + at), id);
    (a.rw + at, size, id)
}

/// Whether `code` still lives (C456): its block's generation its own.
#[inline]
pub fn live(code: Code) -> bool {
    match area() {
        Some(a) => sys::get(id_at(a, code.block)) == code.id,
        None => false,
    }
}

/// The code that runs at `entry` ([`Code::entry`], what [`last_sealed`]
/// gives) freed (C456): its block given back, joined to the free ones
/// beside it, the top lowered if it ends there, and its generation gone,
/// so that [`live`] says no of it. Whether it was code that lived; an
/// address of none, nothing done.
pub fn free(entry: usize) -> bool {
    let Some(a) = area() else { return false };
    if entry < a.rx || entry >= a.rx + AREA_BYTES {
        return false;
    }
    let suffix = entry - a.rx + a.rw;
    let mut r = a.room.lock().unwrap_or_else(|e| e.into_inner());
    let Some(code) = LIVE_CODE.with_lock(|l| l.remove(&suffix)) else {
        return false;
    };
    sys::put(id_at(a, code.block), 0);
    let (mut at, mut len) = (code.block - a.rw, code.size);
    if let Some((&before, &blen)) = r.free.range(..at).next_back()
        && before + blen == at
    {
        r.free.remove(&before);
        at = before;
        len += blen;
    }
    if let Some(&alen) = r.free.get(&(at + len)) {
        r.free.remove(&(at + len));
        len += alen;
    }
    if at + len == r.top {
        r.top = at;
    } else {
        r.free.insert(at, len);
    }
    true
}

/// The code area's use: the bytes below its top, and of them those given
/// back (C456; a test's).
pub fn area_use() -> (usize, usize) {
    area().map_or((0, 0), |a| {
        let r = a.room.lock().unwrap_or_else(|e| e.into_inner());
        (r.top, r.free.values().sum())
    })
}

/// The code that lives, by its suffix's read+write address.
struct LiveCode(Mutex<Option<std::collections::HashMap<usize, Code>>>);
static LIVE_CODE: LiveCode = LiveCode(Mutex::new(None));
impl LiveCode {
    fn with_lock<T>(&self, f: impl FnOnce(&mut std::collections::HashMap<usize, Code>) -> T) -> T {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        f(g.get_or_insert_with(std::collections::HashMap::new))
    }
}

/// Seal a copy of a bloblet into the code area (FX-26's `seal-code`): of
/// kind `kind`, its fields `fields` (slot 1 first: the trailer, if it has
/// one, then field 0, ...), its suffix `suffix`, `bytes` long, frozen and
/// flushed from the instruction cache.
pub fn seal(kind: u8, fields: &[u64], fields_frozen: bool, suffix: &[u8]) -> Code {
    let n = fields.len();
    let words = suffix.len().div_ceil(8);
    // The header, so that the suffix is 16-byte aligned: instructions need
    // only 4, but frames and literal pools are simpler so, and kayak's
    // tier 5 keeps its 8-aligned return points in frames as fixnums
    // (C131; `tests/code.rs` holds this to it).
    let pad = (1 + n) % 2;
    let (base, size, id) = take(pad + 1 + n + words);
    let header = base + 8 * pad;
    let code = Code {
        suffix: header + 8 * (1 + n),
        fields: n,
        bytes: suffix.len(),
        block: base,
        size,
        id,
    };
    LIVE_CODE.with_lock(|l| l.insert(code.suffix, code));
    sys::put(
        header,
        layout::header(kind, n, suffix.len(), fields_frozen, true),
    );
    for (k, &w) in fields.iter().enumerate() {
        code.set_slot(k + 1, w);
    }
    for (i, chunk) in suffix.chunks(8).enumerate() {
        let mut w = [0u8; 8];
        w[..chunk.len()].copy_from_slice(chunk);
        sys::put(code.suffix + 8 * i, u64::from_le_bytes(w));
    }
    sys::flush(code.entry(), suffix.len().max(4));
    LAST_SEALED.with(|l| l.set(code.entry()));
    code
}

std::thread_local! {
    /// Where the code this thread's `seal` sealed last runs: for a runtime
    /// to name what it placed there, for profilers (kayak-rt's
    /// `kayak:last-sealed/1`, C239), and for kc to free it (C456). The
    /// thread's own (C466, TODO §55 item 7): one the process shared let a
    /// thread sealing just after another's seal give the first its code's
    /// address, which kc would then free.
    static LAST_SEALED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn last_sealed() -> usize {
    LAST_SEALED.with(|l| l.get())
}

impl Code {
    /// Its six parts, each less than 2^60 (an address, a count, its
    /// generation): what a heap object holds of it, each a fixnum (C749).
    pub fn parts(self) -> [u64; 6] {
        [
            self.suffix as u64,
            self.fields as u64,
            self.bytes as u64,
            self.block as u64,
            self.size as u64,
            self.id,
        ]
    }

    /// The code whose parts `parts` gave.
    pub fn of_parts(p: [u64; 6]) -> Code {
        Code {
            suffix: p[0] as usize,
            fields: p[1] as usize,
            bytes: p[2] as usize,
            block: p[3] as usize,
            size: p[4] as usize,
            id: p[5],
        }
    }

    /// Its reference, a value of Fixpt's layout: its suffix, tagged.
    pub fn reference(self) -> u64 {
        self.suffix as u64 | layout::TAG_BLOBLET
    }

    /// Where its code runs: its suffix in the execute view.
    pub fn entry(self) -> usize {
        let a = area().unwrap_or_else(|| panic!("native code: no code area"));
        self.suffix - a.rw + a.rx
    }

    pub fn fields(self) -> usize {
        self.fields
    }

    pub fn bytes(self) -> usize {
        self.bytes
    }

    /// Slot `k` (1 the trailer, if any): a word `8k` bytes before the code.
    pub fn slot(self, k: usize) -> u64 {
        assert!((1..=self.fields).contains(&k), "a code bloblet's field");
        sys::get(self.suffix - 8 * k)
    }

    /// Write slot `k`. A field is data: no flush.
    pub fn set_slot(self, k: usize, w: u64) {
        assert!((1..=self.fields).contains(&k), "a code bloblet's field");
        sys::put(self.suffix - 8 * k, w)
    }

    /// The suffix's byte `i`.
    pub fn byte(self, i: usize) -> u8 {
        assert!(i < self.bytes, "a code bloblet's byte");
        (sys::get(self.suffix + (i & !7)) >> (8 * (i & 7))) as u8
    }
}

// ---------------------------------------------------------------- objects

/// The memory objects of Fixpt's layout are made in: reserved whole,
/// nothing committed until touched, never freed; and its card table, a
/// byte for each 512 bytes, which made code marks as the convention's
/// `barrier` says (`cards + (address >> 9)`).
struct Data {
    base: usize,
    top: std::sync::atomic::AtomicUsize,
    cards: usize,
}

const DATA_BYTES: usize = 64 << 30;
const CARD_SHIFT: u32 = 9;

fn data() -> Option<&'static Data> {
    space().map(|s| &s.data)
}

/// The card table's address biased by the space's start, as the
/// convention's state gives it: `cards + (address >> 9)` is an address's
/// card.
fn biased_cards() -> u64 {
    space().map_or(0, |s| {
        (s.data.cards as u64).wrapping_sub((s.area.rw >> CARD_SHIFT) as u64)
    })
}

/// Whether the card of `address` is marked; a test's.
pub fn card_marked(address: u64) -> bool {
    sys::get_byte((biased_cards().wrapping_add(address >> CARD_SHIFT)) as usize) != 0
}

/// Words of memory for objects, 16-byte aligned, never freed: this
/// thread's chunk of the data region, taken from in turn.
fn words(n: usize) -> usize {
    thread_local! {
        static CHUNK: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    }
    if let Some((next, end)) = HOST.get() {
        let at = next.next_multiple_of(16);
        if at + 8 * n > end {
            panic!("native code: the heap it was given is full");
        }
        HOST.set(Some((at + 8 * n, end)));
        return at;
    }
    let d = data().unwrap_or_else(|| panic!("native code: no memory for objects on this machine"));
    CHUNK.with(|c| {
        let (mut at, mut end) = c.get();
        let bytes = (8 * n).next_multiple_of(16);
        if at + bytes > end {
            let size = (1 << 16).max(bytes);
            let off = d.top.fetch_add(size, std::sync::atomic::Ordering::Relaxed);
            if off + size > DATA_BYTES {
                panic!("native code: the memory for objects is full");
            }
            at = d.base + off;
            end = at + size;
        }
        c.set((at + bytes, end));
        at
    })
}

/// An object of Fixpt's layout outside the code area: a header, its slots
/// (`slots[0]` slot 1), and its suffix's words, `bytes` of them used.
/// Never freed.
fn object_with(kind: u8, slots: &[u64], suffix: &[u64], bytes: usize) -> u64 {
    let n = slots.len();
    // The suffix 16-byte aligned, as references are made to it.
    let pad = (1 + n) % 2;
    let header = words(pad + 1 + n + suffix.len()) + 8 * pad;
    let at = header + 8 * (1 + n);
    sys::put(header, layout::header(kind, n, bytes, false, false));
    for (k, &w) in slots.iter().enumerate() {
        sys::put(at - 8 * (k + 1), w);
    }
    for (i, &w) in suffix.iter().enumerate() {
        sys::put(at + 8 * i, w);
    }
    at as u64 | layout::TAG_BLOBLET
}

/// An object of no suffix.
fn object(kind: u8, slots: &[u64]) -> u64 {
    object_with(kind, slots, &[], 0)
}

/// What an object of Fixpt's layout is: its kind, its count of fields
/// (the trailer counted), its suffix's bytes; none if `w` is no bloblet.
pub fn header_of(w: u64) -> Option<(u8, usize, usize)> {
    (w & layout::TAG_MASK == layout::TAG_BLOBLET).then(|| {
        let h = slot_of(w, 0);
        (
            ((h >> 3) & 0xff) as u8,
            ((h >> 14) & 0x3_ffff) as usize,
            (h >> 32) as usize,
        )
    })
}

/// Its slot `k` (0, the header, if it has no fields; 1, the trailer, if it
/// has some); trusted to be within it.
pub fn slot_of(w: u64, k: usize) -> u64 {
    let at = (w & !layout::TAG_MASK) as usize;
    if k == 0 {
        // The header: just before the fields, or the suffix if none.
        let fields = (sys::get(at - 8) & layout::TAG_MASK == layout::TAG_TRAILER)
            .then(|| (sys::get(at - 8) >> 3) as usize);
        sys::get(at - 8 * (1 + fields.unwrap_or(0)))
    } else {
        sys::get(at - 8 * k)
    }
}

/// Its suffix's word `i`.
pub fn suffix_word(w: u64, i: usize) -> u64 {
    sys::get((w & !layout::TAG_MASK) as usize + 8 * i)
}

/// A plain bloblet (kind `bloblet`) of `fields` (a trailer before them,
/// as the object model has it) and `bytes` suffix bytes, `suffix` its words.
pub fn bloblet(fields: &[u64], suffix: &[u64], bytes: usize) -> u64 {
    let mut slots = vec![layout::trailer(fields.len() + 1)];
    slots.extend_from_slice(fields);
    object_with(layout::KIND_BLOBLET, &slots, suffix, bytes)
}

/// A string of Fixpt's layout: its length, then its code points two to a
/// word, the first in the low half.
pub fn string(s: &str) -> u64 {
    let points: Vec<u32> = s.chars().map(|c| c as u32).collect();
    string_of_points(&points)
}

/// A string of Fixpt's layout of code points `points` (C533: kayak-rt's
/// strings' own, so copied word for word).
pub fn string_of_points(points: &[u32]) -> u64 {
    let mut suffix = vec![points.len() as u64];
    suffix.extend(
        points
            .chunks(2)
            .map(|p| p[0] as u64 | p.get(1).map_or(0, |&c| (c as u64) << 32)),
    );
    object_with(layout::KIND_STRING, &[], &suffix, 8 * suffix.len())
}

/// A string's text; none if `w` is no string.
pub fn string_of(w: u64) -> Option<String> {
    match header_of(w) {
        Some((layout::KIND_STRING, 0, _)) => {
            let n = suffix_word(w, 0) as usize;
            (0..n)
                .map(|i| char::from_u32((suffix_word(w, 1 + i / 2) >> (32 * (i % 2))) as u32))
                .collect()
        }
        _ => None,
    }
}

/// A native closure of `code` over nothing (FX-26's `native-procedure`).
pub fn closure(code: Code) -> u64 {
    object(
        layout::KIND_NATIVE_CLOSURE,
        &[layout::trailer(2), code.reference()],
    )
}

/// What a closure's code is, its slot 2.
pub fn closure_code(closure: u64) -> u64 {
    sys::get((closure & !layout::TAG_MASK) as usize - 8 * layout::CLOSURE_CODE)
}

/// A pair of Fixpt's layout: its car at the reference less 1, its cdr at
/// 7 more (`(pair (car -1) (cdr 7))`).
pub fn cons(car: u64, cdr: u64) -> u64 {
    let at = words(2);
    sys::put(at, car);
    sys::put(at + 8, cdr);
    at as u64 | layout::TAG_PAIR
}

/// A pair's car and cdr; none if `w` is not a pair.
pub fn pair(w: u64) -> Option<(u64, u64)> {
    (w & layout::TAG_MASK == layout::TAG_PAIR).then(|| {
        let at = (w & !layout::TAG_MASK) as usize;
        (sys::get(at), sys::get(at + 8))
    })
}

/// A procedure of Rust's, given Fixpt's values and giving one, that native
/// code calls by the `foreign` routine.
pub type Foreign = Box<dyn Fn(&[u64]) -> u64>;
type Given = &'static dyn Fn(&[u64]) -> u64;

thread_local! {
    /// A runtime's own heap that the native code it calls allocates in,
    /// as `call_mailbox` gives it (tier 1's): the next free address and
    /// the end; none, kayak-jit's own space.
    static HOST: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
    /// A card table for such a heap's addresses, from its lowest, and its
    /// size: reserved once for each range.
    static HOST_CARDS: Cell<(usize, usize, usize)> = const { Cell::new((0, 0, 0)) };
}

/// A procedure of the host runtime's that native code calls (`foreign`
/// given a closure not kayak-rt's): the closure, its arguments, the values
/// the native frames hold (to keep where its collector finds them, and
/// give back moved, C229), and the host heap's next free address; its
/// answer, or that it failed (the host keeps why), and the host heap's
/// next free address and end after it (a collection moves them).
pub type HostForeign = fn(u64, &[u64], &mut [u64], usize) -> (Result<u64, ()>, usize, usize);
static HOST_FOREIGN: std::sync::OnceLock<HostForeign> = std::sync::OnceLock::new();

/// The host runtime's procedure calls, given once by its binary (tier 1's,
/// `kayak-cells`).
pub fn set_host_foreign(f: HostForeign) {
    let _ = HOST_FOREIGN.set(f);
}

thread_local! {
    /// The Rust procedures made closures of on this thread, by number.
    static FOREIGN: std::cell::RefCell<Vec<Given>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A closure of Fixpt's layout over a procedure of Rust's: of kind
/// `cellular-closure`, its code field a fixnum, its number here, which is
/// below the code area as the convention has it of what is not native
/// code, so that native code calls it by `foreign`. On this thread only.
pub fn foreign_procedure(f: Foreign) -> u64 {
    let f: Given = Box::leak(f);
    let k = FOREIGN.with(|t| {
        let mut t = t.borrow_mut();
        t.push(f);
        t.len() - 1
    });
    object(
        layout::KIND_CELLULAR_CLOSURE,
        &[layout::trailer(2), (k as u64) << layout::FIXNUM_SHIFT],
    )
}

// ---------------------------------------------------------------- calls

thread_local! {
    /// This thread's state, at an address that never changes.
    static STATE: &'static [Cell<u64>] = new_state();
    /// A panic a foreign procedure ended in, carried past native frames.
    static UNWOUND: Cell<Option<Box<dyn std::any::Any + Send>>> = const { Cell::new(None) };
    /// What a routine that refused said, as Fixpt's says it.
    static REFUSAL: Cell<Option<String>> = const { Cell::new(None) };
}

/// What ends a call other than its code's returning, as the trap word
/// says it: the routine's number above bit 8, a trap's kind below.
const BY_TRAP: u64 = 1;
const BY_UNWINDING: u64 = 8;
const NOT_KAYAKS: [(&str, u64); 4] = [
    ("closure", 7),
    ("cons", 9),
    ("bloblet", 10),
    ("foreign", 11),
];

/// What made code ended in, when not by returning: one of the
/// convention's traps (by the `trap` routine, or `overflow`'s, a stack
/// overflow), or a routine kayak does not have yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trap {
    Kind(u64),
    Routine(&'static str),
    /// A trap a routine said more of, as Fixpt's says it.
    Failed(String),
}

/// A call of native code with its words in a mailbox (the syscall
/// `kayak:call-native/1`, for a runtime of KFX whose values are Fixpt's
/// words, as tier 1's): at `m`, a flat array's first element, the closure,
/// the entry's address, then `n` arguments (at most eight, from `m[2]`);
/// `m[10]` to `m[13]` the host heap and its cards' range (above); `m[14]`
/// and `m[15]`, if `m[14]` is not 0, the caller's code area as the state
/// says one, its lowest reference and the distance from a reference to
/// where its code runs, for the call (C230); the
/// answer put in the first, the host heap's next free address in `m[10]`;
/// for a trap said otherwise (7), what it said, a string in the host heap,
/// in the first. 0, or why not: a trap's kind (1 to 5), 6 a routine the
/// caller's runtime is not given yet, 7 a trap said otherwise.
pub fn call_mailbox(m: usize, n: usize) -> i64 {
    let at = |i: usize| sys::get(m + 8 * i);
    let args: Vec<u64> = (0..n.min(8)).map(|i| at(2 + i)).collect();
    // A host heap (`m[10]`, the next free address; `m[11]`, its end; 0, none)
    // and the range its cards cover (`m[12]` to `m[13]`).
    let host = at(11) != 0;
    let was = HOST.get();
    let cards_were = STATE.with(|s| s[state::CARDS / 8].get());
    if host {
        HOST.set(Some((at(10) as usize, at(11) as usize)));
        let (lo, hi) = (at(12) as usize, at(13) as usize);
        let (clo, chi, table) = HOST_CARDS.get();
        let table = if (clo, chi) == (lo, hi) && table != 0 {
            table
        } else {
            let t = sys::reserve(((hi - lo) >> CARD_SHIFT) + 1).unwrap_or(0);
            HOST_CARDS.set((lo, hi, t));
            t
        };
        STATE.with(|s| {
            s[state::CARDS / 8].set((table as u64).wrapping_sub((lo >> CARD_SHIFT) as u64))
        });
    }
    let area_was = STATE.with(|s| (s[state::CODE_LO / 8].get(), s[state::DELTA / 8].get()));
    if at(14) != 0 {
        STATE.with(|s| {
            s[state::CODE_LO / 8].set(at(14));
            s[state::DELTA / 8].set(at(15));
        });
    }
    let answer = std::panic::catch_unwind(|| call(at(0), at(1) as usize, &args));
    STATE.with(|s| {
        s[state::CODE_LO / 8].set(area_was.0);
        s[state::DELTA / 8].set(area_was.1);
    });
    // What a trap said, as a string of the host's heap, for it to say too.
    if host && let Ok(Err(Trap::Failed(said))) = &answer {
        sys::put(m, string(said));
    }
    if host {
        if let Some((next, _)) = HOST.get() {
            sys::put(m + 80, next as u64);
        }
        HOST.set(was);
        STATE.with(|s| s[state::CARDS / 8].set(cards_were));
    }
    // A routine's Rust that panics (`foreign` with no host to call) is
    // resumed past native code: here it is the routine's want, 6.
    match answer {
        Ok(Ok(w)) => {
            sys::put(m, w);
            0
        }
        Ok(Err(Trap::Kind(k))) => k.min(5) as i64,
        Ok(Err(Trap::Routine(_))) | Err(_) => 6,
        Ok(Err(Trap::Failed(_))) => 7,
    }
}

/// `n` words from address `at`, a flat array's elements a syscall was
/// given (kayak-rt's `io:write-points/1`, C233): read here, kayak-rt being
/// built with unsafe code refused.
pub fn words_at(at: usize, n: usize) -> Vec<u64> {
    // SAFETY: the caller's runtime gave the array, `n` words of it from
    // `at` within it, its own code's syscall (none but a runtime's may
    // declare one, C224).
    (0..n)
        .map(|i| unsafe { std::ptr::read((at + 8 * i) as *const u64) })
        .collect()
}

/// Words `ws` written from address `at`, a flat array's elements a syscall
/// was given (`io:take-points/1`, C233).
pub fn words_put(at: usize, ws: &[u64]) {
    for (i, &w) in ws.iter().enumerate() {
        // SAFETY: as `words_at`'s, the range within the array given.
        unsafe { std::ptr::write((at + 8 * i) as *mut u64, w) };
    }
}

/// Linux `perf`'s jitdump (C240; `tools/perf/Documentation/
/// jitdump-specification.txt`): with `KAYAK_JITDUMP` set (kayak-rt's
/// `code_noted`), `/tmp/jit-PID.dump`, its header, then for each piece of
/// machine code named a `JIT_CODE_LOAD` record, its address, size, name
/// and bytes, so that `perf inject --jit` gives `perf annotate` the code.
/// The file mapped executable once, which is how `perf record` notes it;
/// times by the monotonic clock, `perf record -k 1`'s.
#[cfg(target_os = "linux")]
pub mod jitdump {
    use std::io::Write;
    use std::os::unix::io::AsRawFd;
    use std::sync::Mutex;

    #[repr(C)]
    struct Timespec {
        sec: i64,
        nsec: i64,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: i32, ts: *mut Timespec) -> i32;
        fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
        fn gettid() -> i32;
    }
    const CLOCK_MONOTONIC: i32 = 1;
    const MAGIC: u32 = 0x4A69_5444;
    #[cfg(target_arch = "aarch64")]
    const ELF_MACHINE: u32 = 183;
    #[cfg(not(target_arch = "aarch64"))]
    const ELF_MACHINE: u32 = 62;

    fn now() -> u64 {
        let mut t = Timespec { sec: 0, nsec: 0 };
        // SAFETY: one `timespec`, valid for the call.
        unsafe { clock_gettime(CLOCK_MONOTONIC, &mut t) };
        t.sec as u64 * 1_000_000_000 + t.nsec as u64
    }

    struct Dump {
        file: std::fs::File,
        index: u64,
    }
    static DUMP: Mutex<Option<Dump>> = Mutex::new(None);

    fn opened() -> Option<Dump> {
        let pid = std::process::id();
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(format!("/tmp/jit-{pid}.dump"))
            .ok()?;
        // SAFETY: a fresh mapping of the file, read+execute, never read
        // through: only so that `perf record` sees the file's name.
        unsafe { mmap(std::ptr::null_mut(), 4096, 1 | 4, 2, file.as_raw_fd(), 0) };
        let mut h = Vec::with_capacity(40);
        for w in [MAGIC, 1, 40, ELF_MACHINE, 0, pid] {
            h.extend(w.to_le_bytes());
        }
        h.extend(now().to_le_bytes());
        h.extend(0u64.to_le_bytes());
        (&file).write_all(&h).ok()?;
        Some(Dump { file, index: 0 })
    }

    fn prefix(r: &mut Vec<u8>, id: u32, total: usize) {
        r.extend(id.to_le_bytes());
        r.extend((total as u32).to_le_bytes());
        r.extend(now().to_le_bytes());
    }

    /// The source lines of the code at `start`, to come next (C246): a
    /// `JIT_CODE_DEBUG_INFO` record, each entry an address, from which on
    /// the code is that line's of `file`, until the next entry's.
    pub fn debug_info(start: usize, file: &str, lines: &[(u64, u32)]) {
        let mut d = DUMP.lock().unwrap_or_else(|p| p.into_inner());
        if d.is_none() {
            *d = opened();
        }
        let Some(dump) = d.as_mut() else { return };
        let total = 16 + 16 + lines.len() * (16 + file.len() + 1);
        let mut r = Vec::with_capacity(total);
        prefix(&mut r, 2, total);
        r.extend((start as u64).to_le_bytes());
        r.extend((lines.len() as u64).to_le_bytes());
        for &(at, line) in lines {
            r.extend(at.to_le_bytes());
            r.extend(line.to_le_bytes());
            r.extend(0u32.to_le_bytes());
            r.extend(file.as_bytes());
            r.push(0);
        }
        let _ = dump.file.write_all(&r);
    }

    /// Code at `start`, `len` bytes, named `name`: a `JIT_CODE_LOAD` record.
    pub fn code_load(start: usize, len: usize, name: &str) {
        let mut d = DUMP.lock().unwrap_or_else(|p| p.into_inner());
        if d.is_none() {
            *d = opened();
        }
        let Some(dump) = d.as_mut() else { return };
        // SAFETY: the code just placed, `len` bytes from `start`, mapped
        // readable (the code area's execute view).
        let code: Vec<u8> = (0..len)
            .map(|i| unsafe { std::ptr::read((start + i) as *const u8) })
            .collect();
        let total = 16 + 8 + 32 + name.len() + 1 + len;
        let mut r = Vec::with_capacity(total);
        prefix(&mut r, 0, total);
        r.extend(std::process::id().to_le_bytes());
        // SAFETY: no memory is passed.
        r.extend((unsafe { gettid() } as u32).to_le_bytes());
        for w in [start as u64, start as u64, len as u64, dump.index] {
            r.extend(w.to_le_bytes());
        }
        r.extend(name.as_bytes());
        r.push(0);
        r.extend(code);
        dump.index += 1;
        let _ = dump.file.write_all(&r);
    }
}

/// Elsewhere none: `perf`'s format is Linux's.
#[cfg(not(target_os = "linux"))]
pub mod jitdump {
    pub fn code_load(_: usize, _: usize, _: &str) {}
    pub fn debug_info(_: usize, _: &str, _: &[(u64, u32)]) {}
}

/// Whether the standard input's descriptor has a byte, or its end, now
/// (`poll`, no wait): for kayak-rt's `stdin-ready?`, which is no unsafe
/// code's, as Fixpt's `tty::ready(0)` (C232).
pub fn stdin_readable() -> bool {
    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }
    #[cfg(target_os = "macos")]
    type Nfds = u32;
    #[cfg(not(target_os = "macos"))]
    type Nfds = u64;
    unsafe extern "C" {
        fn poll(fds: *mut PollFd, n: Nfds, timeout: i32) -> i32;
    }
    const POLLIN: i16 = 1;
    let mut p = PollFd {
        fd: 0,
        events: POLLIN,
        revents: 0,
    };
    loop {
        // SAFETY: one `pollfd`, valid for the call; no wait.
        let n = unsafe { poll(&mut p, 1, 0) };
        if n >= 0 {
            return n > 0;
        }
        if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            return true;
        }
    }
}

/// The trap kind of a stack overflow (`(trap (kinds (2 stack-overflow)))`).
pub const STACK_OVERFLOW: u64 = 2;
/// Fuel given at each `poll`.
const SLICE: u64 = 1 << 20;

fn new_state() -> &'static [Cell<u64>] {
    let s: &'static [Cell<u64>] =
        Box::leak((0..state::WORDS_IN_STATE).map(|_| Cell::new(0)).collect());
    let set = |off: usize, w: u64| s[off / 8].set(w);
    if let Some(a) = area() {
        set(
            state::DELTA,
            (a.rx as u64)
                .wrapping_sub(a.rw as u64)
                .wrapping_sub(layout::TAG_BLOBLET),
        );
        set(state::CODE_LO, a.rw as u64);
        set(state::CARDS, biased_cards());
        for (field, at) in sys::routines() {
            set(field, at as u64);
        }
    }
    set(state::RESERVE, SLICE);
    set(state::FUEL, SLICE);
    set(state::STACK_LIMIT, sys::stack_limit() as u64);
    s
}

/// A job for the thread native code runs on apart (`apart`), and where its
/// answer goes: a panic's payload, or nothing.
type Job = Box<dyn FnOnce() + Send>;

/// The thread native code runs on apart, once `set_apart` made it.
static APART: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<Job>>> =
    std::sync::OnceLock::new();

/// The stack of the thread apart: a built program's (kcrt's `STACK_BYTES`).
const APART_STACK: usize = 64 << 20;

thread_local! {
    /// Whether this is the thread apart.
    static ON_APART: Cell<bool> = const { Cell::new(false) };
}

/// From now on, `apart`'s work runs on a thread of its own, made now,
/// `init` run first there (K8 step 1e3: `kc run`'s program, its heap the
/// thread's and its roots exact, as a built program's, away from the
/// host's Rust frames, whose words would pin its pages). Once.
pub fn set_apart(init: fn()) {
    let (tx, rx) = std::sync::mpsc::channel::<Job>();
    if APART.set(std::sync::Mutex::new(tx)).is_err() {
        return;
    }
    std::thread::Builder::new()
        .name("kc-program".into())
        .stack_size(APART_STACK)
        .spawn(move || {
            ON_APART.set(true);
            init();
            while let Ok(job) = rx.recv() {
                job();
            }
        })
        .expect("the thread native code runs on apart");
}

/// `f` run on the thread apart (`set_apart`), the caller waiting; a panic
/// there goes on here. Here, if there is none, or this is it.
pub fn apart<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    let Some(tx) = APART.get() else {
        return f();
    };
    if ON_APART.get() {
        return f();
    }
    let (back, answer) = std::sync::mpsc::channel();
    let job: Job = Box::new(move || {
        let _ = back.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)));
    });
    tx.lock()
        .unwrap_or_else(|e| e.into_inner())
        .send(job)
        .expect("the thread apart, running");
    match answer.recv().expect("the thread apart's answer") {
        Ok(r) => r,
        Err(p) => std::panic::resume_unwind(p),
    }
}

/// Call native closure `closure` (a reference of Fixpt's layout), whose
/// code runs at `entry`, with `args`, Fixpt's values, at most eight; its
/// answer, one too, or the trap it ended in. A panic of a foreign procedure
/// it called goes on here.
pub fn call(closure: u64, entry: usize, args: &[u64]) -> Result<u64, Trap> {
    STATE.with(|s| call_on(s.as_ptr() as usize, closure, entry, args))
}

/// [`call`] on another runtime's state, `state` (kcrt's, kc's code's
/// `%r15`, C814): a block of [`state::WORDS_IN_STATE`] words laid out as
/// this crate's, its routines' fields and the code area's as
/// [`lend_state`] set them. The trampoline keeps what a trampoline outside
/// it left in the state, so calls on one state nest.
pub fn call_on(state: usize, closure: u64, entry: usize, args: &[u64]) -> Result<u64, Trap> {
    assert!(
        args.len() <= 8,
        "a native procedure called with more than eight arguments"
    );
    let mut a = [0u64; 8];
    a[..args.len()].copy_from_slice(args);
    {
        let answer = sys::enter(state, entry, closure, &a, args.len());
        let trap = sys::get(state + state::TRAP);
        sys::put(state + state::TRAP, 0);
        match trap >> 8 {
            0 => Ok(answer),
            BY_TRAP => Err(match REFUSAL.with(|r| r.take()) {
                Some(m) => Trap::Failed(m),
                None => Trap::Kind(trap & 0xff),
            }),
            BY_UNWINDING => match UNWOUND.with(|u| u.take()) {
                Some(p) => std::panic::resume_unwind(p),
                None => panic!("native code: unwound, and nothing to resume"),
            },
            k => match NOT_KAYAKS.iter().find(|(_, n)| *n == k) {
                Some((r, _)) => Err(Trap::Routine(r)),
                None => panic!("native code: ended by {trap:#x}, which nothing of kayak's says"),
            },
        }
    }
}

/// A state's fields as they were before [`lend_state`], for
/// [`restore_state`].
pub struct Lent(Vec<(usize, u64)>);

thread_local! {
    /// How many states this thread lent, not given back: while any is,
    /// a `foreign` call is the lending runtime's.
    static LENDING: Cell<usize> = const { Cell::new(0) };
}

/// The fields of another runtime's state (kcrt's, C814) that code in this
/// crate's area reads, set as this thread's own state has them: the code
/// distance, the area's lowest reference, the card table, and each
/// routine's entry; what they were given back, for [`restore_state`].
/// The routines of this crate's heap and host (`cons`, `bloblet`,
/// `foreign`), which are not the other runtime's, end the call instead,
/// naming themselves ([`Trap::Routine`]), on x86_64 Linux, kc's machine;
/// but all three are the other runtime's own once it gave them
/// ([`set_lent_routines`], C816). None where this machine runs no
/// native code.
pub fn lend_state(state: usize) -> Option<Lent> {
    native_code().then(|| {
        LENDING.set(LENDING.get() + 1);
        STATE.with(|s| {
            let mut fields = vec![state::DELTA, state::CODE_LO, state::CARDS];
            fields.extend(sys::routines().iter().map(|&(f, _)| f));
            let unlent = sys::unlent();
            let hosts = sys::lent();
            // The other runtime's routines, once given; its `foreign` is
            // this crate's routine, which hands a call on another state to
            // it (`foreign`).
            let given = LENT_ALLOC.get().is_some();
            let hosts: &[(usize, usize)] = if given { &hosts } else { &[] };
            let unlent: &[(usize, usize)] = if given { &[] } else { &unlent };
            Lent(
                fields
                    .into_iter()
                    .map(|f| {
                        let was = sys::get(state + f);
                        let w = hosts
                            .iter()
                            .chain(unlent.iter())
                            .find(|&&(g, _)| g == f)
                            .map_or(s[f / 8].get(), |&(_, at)| at as u64);
                        sys::put(state + f, w);
                        (f, was)
                    })
                    .collect(),
            )
        })
    })
}

/// A routine that makes an object in another runtime's heap (kcrt's,
/// C816), lent to code in this crate's area on that runtime's state
/// ([`lend_state`]): given the state, the routine's two inputs (`cons`'s
/// car and cdr, `bloblet`'s bytes and fields, as the convention's
/// `routines` clause says them) and the addresses of the words the native
/// frames hold as values (the frames' maps read, Fixpt's `traced`), which
/// its collector, if it runs, keeps and moves as exact roots, the inputs
/// with them; the object, or why it was refused (the convention's
/// `traps-when-refused`, a primitive's failure).
pub type LentAlloc = fn(state: usize, a: u64, b: u64, held: &[usize]) -> Result<u64, String>;

/// Another runtime's `foreign` (C816): on its state, the closure called
/// (one of its own, its code no native code's), its arguments, and the
/// words the native frames hold as values, as [`LentAlloc`]'s; its answer,
/// or why it failed.
pub type LentForeign =
    fn(state: usize, closure: u64, args: &[u64], held: &[usize]) -> Result<u64, String>;

/// The routines another runtime lends: `cons`'s, `bloblet`'s, `foreign`'s.
type Lending = (LentAlloc, LentAlloc, LentForeign);
static LENT_ALLOC: std::sync::OnceLock<Lending> = std::sync::OnceLock::new();

/// From now on, [`lend_state`] lends `cons`, `bloblet` and `foreign` as
/// these, the other runtime's; once, the process's.
pub fn set_lent_routines(cons: LentAlloc, bloblet: LentAlloc, foreign: LentForeign) {
    let _ = LENT_ALLOC.set((cons, bloblet, foreign));
}

/// A lent routine's Rust (`which` 0 `cons`, 1 `bloblet`): the frames from
/// the caller's, `caller_fp`, out to the trampoline's traced; a refusal
/// said, and the trap word set, so that the routine goes back.
// Called only from x86_64 Linux's trampoline.
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    allow(dead_code)
)]
extern "C" fn lent_routine(state: usize, a: u64, b: u64, caller_fp: usize, which: u64) -> u64 {
    let Some(&(cons, bloblet, _)) = LENT_ALLOC.get() else {
        panic!("native code: a routine lent, and none given")
    };
    let held = traced_slots(caller_fp, sys::get(state + state::RUST_SP) as usize);
    let f = if which == 0 { cons } else { bloblet };
    match f(state, a, b, &held) {
        Ok(w) => w,
        Err(m) => {
            REFUSAL.with(|r| r.set(Some(m)));
            sys::put(state + state::TRAP, BY_TRAP << 8 | PRIMITIVE_FAILED);
            0
        }
    }
}

/// A state's fields put back as [`lend_state`] found them.
pub fn restore_state(state: usize, lent: Lent) {
    LENDING.set(LENDING.get() - 1);
    for (f, w) in lent.0 {
        sys::put(state + f, w);
    }
}

/// The `foreign` routine's Rust: the procedure closure `closure` is over,
/// called with `count` arguments from the state; a panic kept, and the
/// trap word set so that the routine goes back to the trampoline.
// Called only from the trampoline: arm64 macOS's and x86_64 Linux's.
#[cfg_attr(
    not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64")
    )),
    allow(dead_code)
)]
extern "C" fn foreign(state: usize, closure: u64, count: u64, caller_fp: usize) -> u64 {
    let s = |off: usize| sys::get(state + off);
    // A state lent (kcrt's, C816; in process kc's state is this thread's
    // own, so the lending, not the state, says whose call it is): the
    // other runtime's own `foreign`, given the native frames' values to
    // keep.
    if let Some(&(_, _, lent)) = LENT_ALLOC.get()
        && LENDING.get() > 0
    {
        let r = if count > 8 {
            Err("native code: called a procedure with more than eight arguments, which kayak cannot yet".to_string())
        } else {
            let args: Vec<u64> = (0..count as usize)
                .map(|i| s(state::ARGS + 8 * i))
                .collect();
            let held = traced_slots(caller_fp, s(state::RUST_SP) as usize);
            lent(state, closure, &args, &held)
        };
        return match r {
            Ok(w) => w,
            Err(m) => {
                REFUSAL.with(|r| r.set(Some(m)));
                sys::put(state + state::TRAP, BY_TRAP << 8 | PRIMITIVE_FAILED);
                0
            }
        };
    }
    // The thread apart runs native code alone: no procedure of the host's,
    // whose Rust frames its collector does not read (K8 step 1e3).
    assert!(
        !ON_APART.get(),
        "native code run apart called a procedure of its host's"
    );
    // A closure of the host runtime's (its code no number of ours): its own
    // procedure call, which allocates in the host heap from where native
    // code left it, and leaves it on from there.
    if let (Some((next, end)), Some(f)) = (HOST.get(), HOST_FOREIGN.get())
        && closure_code(closure) & layout::TAG_MASK != layout::TAG_FIXNUM
    {
        let args: Vec<u64> = (0..count.min(8) as usize)
            .map(|i| s(state::ARGS + 8 * i))
            .collect();
        // What the native frames hold, from the caller's out to the
        // trampoline's: the host keeps them while it runs, where its
        // collector moves them, and gives them back (Fixpt's `call_foreign`).
        let slots = traced_slots(caller_fp, s(state::RUST_SP) as usize);
        let mut held: Vec<u64> = slots.iter().map(|&at| sys::get(at)).collect();
        let (answer, next, end2) = f(closure, &args, &mut held, next);
        for (&at, &w) in slots.iter().zip(&held) {
            sys::put(at, w);
        }
        let _ = end;
        HOST.set(Some((next, end2)));
        return match answer {
            Ok(w) => w,
            Err(()) => {
                REFUSAL.with(|r| {
                    r.set(Some(
                        "native code: a procedure it called failed".to_string(),
                    ))
                });
                sys::put(state + state::TRAP, BY_TRAP << 8 | PRIMITIVE_FAILED);
                0
            }
        };
    }
    let run = || {
        let k = (closure_code(closure) >> layout::FIXNUM_SHIFT) as usize;
        let f = FOREIGN.with(|t| t.borrow().get(k).copied());
        let f = f.unwrap_or_else(|| {
            panic!("native code: called a procedure of another thread's, or none")
        });
        if count > 8 {
            panic!(
                "native code: called a procedure with more than eight arguments, which kayak cannot yet"
            )
        }
        let args: Vec<u64> = (0..count as usize)
            .map(|i| s(state::ARGS + 8 * i))
            .collect();
        f(&args)
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(w) => w,
        Err(p) => {
            UNWOUND.with(|u| u.set(Some(p)));
            sys::put(state + state::TRAP, BY_UNWINDING << 8);
            0
        }
    }
}

/// Where a frame's map is, from its frame pointer; its values from the
/// word after; a stub's frame is no more than `STUB_FRAME` bytes, and
/// has none (the convention's `frames`: `(map fp 16 (live-slots-below 48)
/// (fields-above 48 …) (all-live negative)) (values-from fp 24) (stub 32)`).
const FRAME_MAP: usize = 16;
const MAP_BITS: u32 = 48;
const STUB_FRAME: usize = 32;
/// The trampoline's frame pointer, from its Rust stack pointer (`rust-sp`):
/// x86_64's pushes six words after its frame pointer; arm64's none.
#[cfg(target_arch = "x86_64")]
const ENTER_FP: usize = 48;
#[cfg(not(target_arch = "x86_64"))]
const ENTER_FP: usize = 0;

/// The addresses of the words the native frames from `fp` out hold as
/// values (Fixpt's `frames_from` and `traced`): each frame from the word
/// below its link to the next one's, the outermost's to where the
/// trampoline entered (`rust_sp`); of a procedure's frame, the values its
/// map says, or all of them for a map too wide (negative); of a control
/// frame (its third word no fixnum), the four from there.
fn traced_slots(mut fp: usize, rust_sp: usize) -> Vec<usize> {
    let enter = rust_sp + ENTER_FP;
    let mut out = Vec::new();
    while fp != 0 && fp >= 8 && fp < enter {
        let lo = fp - 8;
        let caller = sys::get(fp) as usize;
        let hi = if caller == enter {
            rust_sp
        } else {
            caller.saturating_sub(8)
        };
        if hi > lo + STUB_FRAME {
            let head = sys::get(fp + FRAME_MAP);
            if head & layout::TAG_MASK != layout::TAG_FIXNUM {
                out.extend((0..4).map(|k| fp + FRAME_MAP + 8 * k));
            } else {
                let m = (head as i64) >> layout::FIXNUM_SHIFT;
                let (fields, mask) = if m < 0 {
                    ((-m) as usize, u64::MAX)
                } else {
                    (
                        (m as u64 >> MAP_BITS) as usize,
                        ((m as u64) & ((1 << MAP_BITS) - 1)) << 1 | 1,
                    )
                };
                let values = fields.saturating_sub(3);
                out.extend(
                    (0..values)
                        .filter(|&k| k + 1 >= 64 || mask & (1 << (k + 1)) != 0)
                        .map(|k| fp + FRAME_MAP + 8 + 8 * k),
                );
            }
        }
        fp = if caller == enter || caller <= fp {
            0
        } else {
            caller
        };
    }
    out
}

/// The trap kind of a routine's refusal (`(3 a-primitive-failed)`).
pub const PRIMITIVE_FAILED: u64 = 3;

/// The `bloblet` routine's Rust: a plain bloblet of `bytes` suffix bytes
/// and `fields` fields, each a fixnum, zeroed (`(makes (kind bloblet)
/// (trailer 1) zeroed)`); or, for sizes the header cannot say, the trap
/// word set (`(traps-when-refused 3)`), so that the routine goes back.
// Called only from the trampoline: arm64 macOS's and x86_64 Linux's.
#[cfg_attr(
    not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64")
    )),
    allow(dead_code)
)]
extern "C" fn bloblet_routine(state: usize, bytes: u64, fields: u64) -> u64 {
    let size = |w: u64, most: u64| {
        (w & layout::TAG_MASK == layout::TAG_FIXNUM
            && (w as i64) >= 0
            && (w >> layout::FIXNUM_SHIFT) < most)
            .then_some((w >> layout::FIXNUM_SHIFT) as usize)
    };
    match (size(bytes, 1 << 32), size(fields, (1 << 18) - 1)) {
        (Some(b), Some(f)) => bloblet(&vec![0; f], &vec![0; b.div_ceil(8)], b),
        _ => {
            let n = |w: u64| (w as i64) >> layout::FIXNUM_SHIFT;
            REFUSAL.with(|r| {
                r.set(Some(format!(
                    "bloblet: no bloblet of {} bytes and {} fields",
                    n(bytes),
                    n(fields)
                )))
            });
            sys::put(state + state::TRAP, BY_TRAP << 8 | PRIMITIVE_FAILED);
            0
        }
    }
}

/// The `cons` routine's Rust.
// Called only from the trampoline: arm64 macOS's and x86_64 Linux's.
#[cfg_attr(
    not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64")
    )),
    allow(dead_code)
)]
extern "C" fn cons_routine(car: u64, cdr: u64) -> u64 {
    cons(car, cdr)
}

// ---------------------------------------------------------------- the system

/// Words of memory read and written, on the machines that run native code.
#[cfg(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(target_os = "linux", target_arch = "x86_64")
))]
mod memory {
    /// The word at `at`: an 8-aligned address of a word `take` or `words`
    /// handed out, or of the state, or one native code gave as a pair's or
    /// a closure's (trusted, as the code is, by `(io native)`).
    pub(crate) fn get(at: usize) -> u64 {
        // SAFETY: as said; all such words are mapped and never freed.
        unsafe { std::ptr::read_volatile(at as *const u64) }
    }

    pub(crate) fn put(at: usize, w: u64) {
        // SAFETY: as `get`.
        unsafe { std::ptr::write_volatile(at as *mut u64, w) }
    }

    /// The byte at `at`: of the card table, which is mapped for good.
    pub(crate) fn get_byte(at: usize) -> u8 {
        // SAFETY: as `get`.
        unsafe { std::ptr::read_volatile(at as *const u8) }
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod sys {
    use super::state;

    type Port = u32;
    unsafe extern "C" {
        fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
        fn mprotect(addr: *mut u8, len: usize, prot: i32) -> i32;
        fn munmap(addr: *mut u8, len: usize) -> i32;
        fn sys_icache_invalidate(start: *mut u8, len: usize);
        fn mach_task_self() -> Port;
        fn sysconf(name: i32) -> i64;
        fn mach_vm_remap(
            target: Port,
            target_addr: *mut u64,
            size: u64,
            mask: u64,
            flags: i32,
            src_task: Port,
            src_addr: u64,
            copy: u32,
            cur: *mut i32,
            max: *mut i32,
            inherit: u32,
        ) -> i32;
        fn pthread_self() -> usize;
        fn pthread_get_stackaddr_np(t: usize) -> *mut u8;
        fn pthread_get_stacksize_np(t: usize) -> usize;
        fn kayak_jit_enter(
            state: usize,
            entry: usize,
            closure: u64,
            args: *const u64,
            count: u64,
        ) -> u64;
        fn kayak_jit_leave();
        fn kayak_jit_trap();
        fn kayak_jit_overflow();
        fn kayak_jit_poll();
        fn kayak_jit_cons();
        fn kayak_jit_foreign();
        fn kayak_jit_bloblet();
        fn kayak_jit_closure();
    }
    const PROT_READ: i32 = 1;
    const PROT_WRITE: i32 = 2;
    const PROT_EXEC: i32 = 4;
    const MAP_SHARED: i32 = 1;
    const MAP_PRIVATE: i32 = 2;
    const MAP_FIXED: i32 = 0x10;
    const MAP_ANON: i32 = 0x1000;
    const VM_FLAGS_ANYWHERE: i32 = 1;
    const VM_INHERIT_SHARE: u32 = 1;

    /// Memory reserved: read+write, private, nothing committed until
    /// touched; none if the system says no.
    pub(super) fn reserve(bytes: usize) -> Option<usize> {
        // SAFETY: a fresh mapping the kernel places; nothing refers to it.
        let at = unsafe {
            mmap(
                std::ptr::null_mut(),
                bytes,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANON,
                -1,
                0,
            )
        };
        (at as isize != -1).then_some(at as usize)
    }

    /// The space: `code + data` bytes reserved; the first `code` of them
    /// replaced by a shared anonymous mapping, read+write, which a second
    /// view, read+execute, shares (as Fixpt's `exec_view`). The code
    /// area's two addresses.
    pub(super) fn map_space(code: usize, data: usize) -> Option<(usize, usize)> {
        let base = reserve(code + data)?;
        match exec_alias(base, code) {
            Some(rx) => Some((base, rx)),
            None => {
                // SAFETY: unmapping the reservation just made, which nothing holds.
                unsafe { munmap(base as *mut u8, code + data) };
                None
            }
        }
    }

    /// The `bytes` bytes at `at`, page-aligned, of a reservation nothing
    /// has written there, replaced by a shared anonymous mapping, zero as
    /// they were; and a second view of the same pages, read+execute, made
    /// by `mach_vm_remap`: its address (as Fixpt's `exec_view`).
    pub(super) fn exec_alias(at: usize, bytes: usize) -> Option<usize> {
        // SAFETY: the caller's pages, which nothing has written, replaced,
        // zero as they were.
        let rw = unsafe {
            mmap(
                at as *mut u8,
                bytes,
                PROT_READ | PROT_WRITE,
                MAP_FIXED | MAP_SHARED | MAP_ANON,
                -1,
                0,
            )
        };
        if rw as isize == -1 {
            return None;
        }
        let mut rx: u64 = 0;
        let (mut cur, mut max) = (0, 0);
        // SAFETY: remaps the shared mapping just made at an address the
        // kernel chooses, sharing its pages.
        let kr = unsafe {
            mach_vm_remap(
                mach_task_self(),
                &mut rx,
                bytes as u64,
                0,
                VM_FLAGS_ANYWHERE,
                mach_task_self(),
                rw as u64,
                0,
                &mut cur,
                &mut max,
                VM_INHERIT_SHARE,
            )
        };
        // SAFETY: `rx` is the view just made, `bytes` long.
        if kr != 0 || unsafe { mprotect(rx as *mut u8, bytes, PROT_READ | PROT_EXEC) } != 0 {
            if kr == 0 {
                // SAFETY: unmapping the view made above, which nothing holds.
                unsafe { munmap(rx as *mut u8, bytes) };
            }
            return None;
        }
        Some(rx as usize)
    }

    /// The bytes of one page.
    pub(super) fn page_bytes() -> usize {
        // SAFETY: asks the system; `_SC_PAGESIZE` is 29 on macOS.
        unsafe { sysconf(29) as usize }
    }

    pub(super) use super::memory::{get, get_byte, put};

    pub(super) fn flush(rx: usize, len: usize) {
        // SAFETY: a range of the execute view, mapped for good.
        unsafe { sys_icache_invalidate(rx as *mut u8, len) }
    }

    /// The lowest address this thread's stack may reach, less room for
    /// Rust's own frames below native code's (a call-out's).
    pub(super) fn stack_limit() -> usize {
        // SAFETY: asks of this thread, which is running.
        let (top, size) = unsafe {
            let t = pthread_self();
            (
                pthread_get_stackaddr_np(t) as usize,
                pthread_get_stacksize_np(t),
            )
        };
        top - size + (1 << 20)
    }

    /// Each routine's state field and where it runs; and the way back.
    pub(super) fn routines() -> [(usize, usize); 8] {
        let at = |f: unsafe extern "C" fn()| f as *const () as usize;
        [
            (state::TRAP_STUB, at(kayak_jit_trap)),
            (state::OVERFLOW, at(kayak_jit_overflow)),
            (state::POLL, at(kayak_jit_poll)),
            (state::CONS, at(kayak_jit_cons)),
            (state::FOREIGN, at(kayak_jit_foreign)),
            (state::BLOBLET, at(kayak_jit_bloblet)),
            (state::CLOSURE, at(kayak_jit_closure)),
            (state::LEAVE, at(kayak_jit_leave)),
        ]
    }

    /// The routines lent as this crate's own here (`lend_state`): none
    /// apart, kc running on x86_64 Linux alone.
    pub(super) fn unlent() -> [(usize, usize); 0] {
        []
    }

    /// Nor any other runtime's (`set_lent_routines`).
    pub(super) fn lent() -> [(usize, usize); 0] {
        []
    }

    pub(super) fn enter(
        state: usize,
        entry: usize,
        closure: u64,
        args: &[u64; 8],
        count: usize,
    ) -> u64 {
        // SAFETY: `entry` is a sealed code bloblet's code, which keeps the
        // native convention by the program's word (`(io native)`, the one
        // trusted step); the trampoline keeps every register Rust keeps.
        unsafe { kayak_jit_enter(state, entry, closure, args.as_ptr(), count as u64) }
    }

    // The trampoline. In: x0 the state, x1 the entry, x2 the closure, x3
    // the arguments, x4 their count. Rust's callee-saved registers (x19–x28,
    // d8–d15, the frame and link) kept on the stack, with the state's
    // `rust-sp` of a trampoline outside this one; the convention's pinned
    // registers set from the state, and fuel given back to it after.
    //
    // The routines, each where the state's field says. `leave`: the trap
    // word in x16 kept, Rust's stack as the innermost trampoline left it,
    // and back as from code. `foreign` and `cons` call Rust (C's
    // convention keeps x19–x28, so the pinned registers), the arguments in
    // the state's `args`, and fuel there too, for a trampoline inside.
    std::arch::global_asm!(
        ".globl _kayak_jit_enter",
        ".p2align 2",
        "_kayak_jit_enter:",
        "stp x29, x30, [sp, #-176]!",
        "mov x29, sp",
        "stp x19, x20, [sp, #16]",
        "stp x21, x22, [sp, #32]",
        "stp x23, x24, [sp, #48]",
        "stp x25, x26, [sp, #64]",
        "stp x27, x28, [sp, #80]",
        "stp d8, d9, [sp, #96]",
        "stp d10, d11, [sp, #112]",
        "stp d12, d13, [sp, #128]",
        "stp d14, d15, [sp, #144]",
        "mov x24, x0",
        "ldr x17, [x24, #0]",
        "str x17, [sp, #160]",
        "mov x17, sp",
        "str x17, [x24, #0]",
        "ldr x28, [x24, #24]",
        "ldr x27, [x24, #16]",
        "ldr x26, [x24, #208]",
        "mov x16, x1",
        "mov x10, x2",
        "mov x9, x4",
        "mov x11, x3",
        "ldp x1, x2, [x11]",
        "ldp x3, x4, [x11, #16]",
        "ldp x5, x6, [x11, #32]",
        "ldp x7, x8, [x11, #48]",
        "blr x16",
        "1:",
        "str x28, [x24, #24]",
        "ldr x17, [sp, #160]",
        "str x17, [x24, #0]",
        "ldp d14, d15, [sp, #144]",
        "ldp d12, d13, [sp, #128]",
        "ldp d10, d11, [sp, #112]",
        "ldp d8, d9, [sp, #96]",
        "ldp x27, x28, [sp, #80]",
        "ldp x25, x26, [sp, #64]",
        "ldp x23, x24, [sp, #48]",
        "ldp x21, x22, [sp, #32]",
        "ldp x19, x20, [sp, #16]",
        "ldp x29, x30, [sp], #176",
        "ret",
        ".globl _kayak_jit_leave",
        ".p2align 2",
        "_kayak_jit_leave:",
        "str x16, [x24, #32]",
        "ldr x17, [x24, #0]",
        "mov sp, x17",
        "mov x0, #0",
        "b 1b",
        ".globl _kayak_jit_trap",
        ".p2align 2",
        "_kayak_jit_trap:",
        "add x16, x9, #256",
        "b _kayak_jit_leave",
        ".globl _kayak_jit_overflow",
        ".p2align 2",
        "_kayak_jit_overflow:",
        "movz x16, #258",
        "b _kayak_jit_leave",
        ".globl _kayak_jit_bloblet",
        ".p2align 2",
        "_kayak_jit_bloblet:",
        "stp x29, x30, [sp, #-16]!",
        "mov x29, sp",
        "mov x0, x24",
        "bl {bloblet}",
        "ldr x16, [x24, #32]",
        "cbnz x16, 3f",
        "ldp x29, x30, [sp], #16",
        "ret",
        "3:",
        "b _kayak_jit_leave",
        ".globl _kayak_jit_closure",
        ".p2align 2",
        "_kayak_jit_closure:",
        "movz x16, #1792",
        "b _kayak_jit_leave",
        ".globl _kayak_jit_poll",
        ".p2align 2",
        "_kayak_jit_poll:",
        "ldr x28, [x24, #552]",
        "ret",
        ".globl _kayak_jit_cons",
        ".p2align 2",
        "_kayak_jit_cons:",
        "stp x29, x30, [sp, #-16]!",
        "mov x29, sp",
        "mov x0, x1",
        "mov x1, x2",
        "bl {cons}",
        "ldp x29, x30, [sp], #16",
        "ret",
        ".globl _kayak_jit_foreign",
        ".p2align 2",
        "_kayak_jit_foreign:",
        "stp x29, x30, [sp, #-16]!",
        "mov x29, sp",
        "stp x1, x2, [x24, #48]",
        "stp x3, x4, [x24, #64]",
        "stp x5, x6, [x24, #80]",
        "stp x7, x8, [x24, #96]",
        "str x28, [x24, #24]",
        "mov x0, x24",
        "mov x1, x10",
        "mov x2, x9",
        "ldr x3, [x29]",
        "bl {foreign}",
        "ldr x28, [x24, #24]",
        "ldr x16, [x24, #32]",
        "cbnz x16, 2f",
        "ldp x29, x30, [sp], #16",
        "ret",
        "2:",
        "b _kayak_jit_leave",
        cons = sym super::cons_routine,
        bloblet = sym super::bloblet_routine,
        foreign = sym super::foreign,
    );
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod sys {
    use super::state;

    unsafe extern "C" {
        fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
        fn mremap(old: *mut u8, old_len: usize, new_len: usize, flags: i32, ...) -> *mut u8;
        fn sysconf(name: i32) -> i64;
        fn mprotect(addr: *mut u8, len: usize, prot: i32) -> i32;
        fn munmap(addr: *mut u8, len: usize) -> i32;
        fn pthread_self() -> usize;
        fn pthread_getattr_np(t: usize, attr: *mut u64) -> i32;
        fn pthread_attr_getstack(attr: *const u64, addr: *mut *mut u8, size: *mut usize) -> i32;
        fn pthread_attr_destroy(attr: *mut u64) -> i32;
        fn kayak_jit_enter(
            state: usize,
            entry: usize,
            closure: u64,
            args: *const u64,
            count: u64,
        ) -> u64;
        fn kayak_jit_leave();
        fn kayak_jit_trap();
        fn kayak_jit_overflow();
        fn kayak_jit_poll();
        fn kayak_jit_cons();
        fn kayak_jit_foreign();
        fn kayak_jit_bloblet();
        fn kayak_jit_closure();
        fn kayak_jit_unlent_cons();
        fn kayak_jit_unlent_bloblet();
        fn kayak_jit_unlent_foreign();
        fn kayak_jit_lent_cons();
        fn kayak_jit_lent_bloblet();
    }
    const PROT_READ: i32 = 1;
    const PROT_WRITE: i32 = 2;
    const PROT_EXEC: i32 = 4;
    const MAP_SHARED: i32 = 1;
    const MAP_PRIVATE: i32 = 2;
    const MAP_FIXED: i32 = 0x10;
    const MAP_ANON: i32 = 0x20;
    const MAP_NORESERVE: i32 = 0x4000;
    const MREMAP_MAYMOVE: i32 = 1;

    pub(super) use super::memory::{get, get_byte, put};

    /// Memory reserved: read+write, private, nothing committed until
    /// touched, nor counted against the system's commit; none if the
    /// system says no.
    pub(super) fn reserve(bytes: usize) -> Option<usize> {
        // SAFETY: a fresh mapping the kernel places; nothing refers to it.
        let at = unsafe {
            mmap(
                std::ptr::null_mut(),
                bytes,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANON | MAP_NORESERVE,
                -1,
                0,
            )
        };
        (at as isize != -1).then_some(at as usize)
    }

    /// The space, as arm64 macOS's: `code + data` bytes reserved, the first
    /// `code` of them a shared anonymous mapping, read+write, and a second
    /// view of the same pages, read+execute, made by `mremap` of size 0
    /// (as Fixpt's `fixpt-memmgmt` makes its own).
    pub(super) fn map_space(code: usize, data: usize) -> Option<(usize, usize)> {
        let base = reserve(code + data)?;
        match exec_alias(base, code) {
            Some(rx) => Some((base, rx)),
            None => {
                // SAFETY: unmapping the reservation just made, which nothing holds.
                unsafe { munmap(base as *mut u8, code + data) };
                None
            }
        }
    }

    /// The `bytes` bytes at `at`, page-aligned, of a reservation nothing
    /// has written there, replaced by a shared anonymous mapping, zero as
    /// they were; and a second view of the same pages, read+execute, made
    /// by `mremap` of size 0: its address (as Fixpt's `exec_view`).
    pub(super) fn exec_alias(at: usize, bytes: usize) -> Option<usize> {
        // SAFETY: the caller's pages, which nothing has written, replaced,
        // zero as they were.
        let rw = unsafe {
            mmap(
                at as *mut u8,
                bytes,
                PROT_READ | PROT_WRITE,
                MAP_FIXED | MAP_SHARED | MAP_ANON,
                -1,
                0,
            )
        };
        if rw as isize == -1 {
            return None;
        }
        // SAFETY: a second mapping of the shared one just made, where the
        // kernel chooses; then that one made read+execute.
        let rx = unsafe { mremap(rw, 0, bytes, MREMAP_MAYMOVE) };
        // SAFETY: `rx` is the view just made, `bytes` long.
        if rx as isize == -1 || unsafe { mprotect(rx, bytes, PROT_READ | PROT_EXEC) } != 0 {
            if rx as isize != -1 {
                // SAFETY: unmapping the view made above, which nothing holds.
                unsafe { munmap(rx, bytes) };
            }
            return None;
        }
        Some(rx as usize)
    }

    /// The bytes of one page.
    pub(super) fn page_bytes() -> usize {
        // SAFETY: asks the system; `_SC_PAGESIZE` is 30 on Linux.
        unsafe { sysconf(30) as usize }
    }

    /// x86_64's instruction fetch sees what was written to the same pages
    /// by another view: nothing to flush.
    pub(super) fn flush(_: usize, _: usize) {}

    /// The lowest address this thread's stack may reach, less room for
    /// Rust's own frames below native code's (a call-out's).
    pub(super) fn stack_limit() -> usize {
        // glibc's `pthread_attr_t`, 56 bytes on x86_64, here in 64.
        let mut attr = [0u64; 8];
        let (mut low, mut size) = (std::ptr::null_mut(), 0usize);
        // SAFETY: asks of this thread, which is running, into `attr`,
        // which is big enough, and frees what it filled.
        let ok = unsafe {
            pthread_getattr_np(pthread_self(), attr.as_mut_ptr()) == 0 && {
                let r = pthread_attr_getstack(attr.as_ptr(), &mut low, &mut size);
                pthread_attr_destroy(attr.as_mut_ptr());
                r == 0
            }
        };
        if !ok {
            panic!("native code: this thread's stack cannot be found");
        }
        low as usize + (1 << 20)
    }

    /// Each routine's state field and where it runs; and the way back.
    pub(super) fn routines() -> [(usize, usize); 8] {
        let at = |f: unsafe extern "C" fn()| f as *const () as usize;
        [
            (state::TRAP_STUB, at(kayak_jit_trap)),
            (state::OVERFLOW, at(kayak_jit_overflow)),
            (state::POLL, at(kayak_jit_poll)),
            (state::CONS, at(kayak_jit_cons)),
            (state::FOREIGN, at(kayak_jit_foreign)),
            (state::BLOBLET, at(kayak_jit_bloblet)),
            (state::CLOSURE, at(kayak_jit_closure)),
            (state::LEAVE, at(kayak_jit_leave)),
        ]
    }

    /// The routines of this crate's heap and host as another runtime's
    /// state has them (`lend_state`, C814): each ends the call, naming
    /// itself.
    pub(super) fn unlent() -> [(usize, usize); 3] {
        let at = |f: unsafe extern "C" fn()| f as *const () as usize;
        [
            (state::CONS, at(kayak_jit_unlent_cons)),
            (state::BLOBLET, at(kayak_jit_unlent_bloblet)),
            (state::FOREIGN, at(kayak_jit_unlent_foreign)),
        ]
    }

    /// The other runtime's own `cons` and `bloblet` (`set_lent_routines`,
    /// C816), each calling its Rust by `lent_routine`.
    pub(super) fn lent() -> [(usize, usize); 2] {
        let at = |f: unsafe extern "C" fn()| f as *const () as usize;
        [
            (state::CONS, at(kayak_jit_lent_cons)),
            (state::BLOBLET, at(kayak_jit_lent_bloblet)),
        ]
    }

    pub(super) fn enter(
        state: usize,
        entry: usize,
        closure: u64,
        args: &[u64; 8],
        count: usize,
    ) -> u64 {
        // SAFETY: `entry` is a sealed code bloblet's code, which keeps the
        // native convention by the program's word (`(io native)`, the one
        // trusted step); the trampoline keeps every register Rust keeps.
        unsafe { kayak_jit_enter(state, entry, closure, args.as_ptr(), count as u64) }
    }

    // The trampoline. In (C's convention): rdi the state, rsi the entry,
    // rdx the closure, rcx the arguments, r8 their count. Rust's
    // callee-saved registers (rbx, rbp, r12–r15) pushed, and the state's
    // `rust-sp` of a trampoline outside this one; the state in r15, the
    // arguments past the third in its `reg4`–`reg8`. Fuel, the stack's
    // limit and the code's distance are the state's already.
    //
    // The routines, each entered by `call [r15 + field]`. `leave`: the trap
    // word in r11 kept, Rust's stack as the innermost trampoline left it,
    // and back as from code. `foreign`, `cons` and `bloblet` call Rust on
    // a stack 16-byte aligned (C's convention keeps r15); `foreign` with
    // its arguments in the state's `args`.
    std::arch::global_asm!(
        ".globl kayak_jit_enter",
        ".p2align 4",
        "kayak_jit_enter:",
        "push rbp",
        "mov rbp, rsp",
        "push rbx",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "push qword ptr [rdi]",
        "mov r15, rdi",
        "mov [r15], rsp",
        "mov rbx, rdx",
        "mov r10, r8",
        "mov r11, rsi",
        "mov r9, rcx",
        "mov rax, [r9 + 24]",
        "mov [r15 + 616], rax",
        "mov rax, [r9 + 32]",
        "mov [r15 + 624], rax",
        "mov rax, [r9 + 40]",
        "mov [r15 + 632], rax",
        "mov rax, [r9 + 48]",
        "mov [r15 + 640], rax",
        "mov rax, [r9 + 56]",
        "mov [r15 + 648], rax",
        "mov rdi, [r9]",
        "mov rsi, [r9 + 8]",
        "mov r8, [r9 + 16]",
        "call r11",
        ".Lkayak_jit_back:",
        "pop qword ptr [r15]",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop rbx",
        "pop rbp",
        "ret",
        ".globl kayak_jit_leave",
        ".p2align 4",
        "kayak_jit_leave:",
        "mov [r15 + 32], r11",
        "mov rsp, [r15]",
        "xor eax, eax",
        "jmp .Lkayak_jit_back",
        ".globl kayak_jit_trap",
        ".p2align 4",
        "kayak_jit_trap:",
        "lea r11, [r10 + 256]",
        "jmp kayak_jit_leave",
        ".globl kayak_jit_overflow",
        ".p2align 4",
        "kayak_jit_overflow:",
        "mov r11d, 258",
        "jmp kayak_jit_leave",
        ".globl kayak_jit_closure",
        ".p2align 4",
        "kayak_jit_closure:",
        "mov r11d, 1792",
        "jmp kayak_jit_leave",
        ".globl kayak_jit_unlent_cons",
        ".p2align 4",
        "kayak_jit_unlent_cons:",
        "mov r11d, 2304",
        "jmp kayak_jit_leave",
        ".globl kayak_jit_unlent_bloblet",
        ".p2align 4",
        "kayak_jit_unlent_bloblet:",
        "mov r11d, 2560",
        "jmp kayak_jit_leave",
        ".globl kayak_jit_unlent_foreign",
        ".p2align 4",
        "kayak_jit_unlent_foreign:",
        "mov r11d, 2816",
        "jmp kayak_jit_leave",
        ".globl kayak_jit_poll",
        ".p2align 4",
        "kayak_jit_poll:",
        "push rax",
        "mov rax, [r15 + 552]",
        "mov [r15 + 24], rax",
        "pop rax",
        "ret",
        ".globl kayak_jit_cons",
        ".p2align 4",
        "kayak_jit_cons:",
        "push rbp",
        "mov rbp, rsp",
        "and rsp, -16",
        "call {cons}",
        "mov rsp, rbp",
        "pop rbp",
        "ret",
        ".globl kayak_jit_bloblet",
        ".p2align 4",
        "kayak_jit_bloblet:",
        "push rbp",
        "mov rbp, rsp",
        "and rsp, -16",
        "mov rdx, rsi",
        "mov rsi, rdi",
        "mov rdi, r15",
        "call {bloblet}",
        "mov rsp, rbp",
        "pop rbp",
        "mov r11, [r15 + 32]",
        "test r11, r11",
        "jnz kayak_jit_leave",
        "ret",
        ".globl kayak_jit_foreign",
        ".p2align 4",
        "kayak_jit_foreign:",
        "push rbp",
        "mov rbp, rsp",
        "and rsp, -16",
        "mov [r15 + 48], rdi",
        "mov [r15 + 56], rsi",
        "mov [r15 + 64], r8",
        "mov rax, [r15 + 616]",
        "mov [r15 + 72], rax",
        "mov rax, [r15 + 624]",
        "mov [r15 + 80], rax",
        "mov rax, [r15 + 632]",
        "mov [r15 + 88], rax",
        "mov rax, [r15 + 640]",
        "mov [r15 + 96], rax",
        "mov rax, [r15 + 648]",
        "mov [r15 + 104], rax",
        "mov rdi, r15",
        "mov rsi, rbx",
        "mov rdx, r10",
        "mov rcx, [rbp]",
        "call {foreign}",
        "mov rsp, rbp",
        "pop rbp",
        "mov r11, [r15 + 32]",
        "test r11, r11",
        "jnz kayak_jit_leave",
        "ret",
        // The other runtime's `cons` and `bloblet` (C816): its Rust given
        // the state, the two inputs, the caller's frame pointer and which.
        ".globl kayak_jit_lent_cons",
        ".p2align 4",
        "kayak_jit_lent_cons:",
        "xor r8d, r8d",
        "jmp .Lkayak_jit_lent",
        ".globl kayak_jit_lent_bloblet",
        ".p2align 4",
        "kayak_jit_lent_bloblet:",
        "mov r8d, 1",
        ".Lkayak_jit_lent:",
        "push rbp",
        "mov rbp, rsp",
        "and rsp, -16",
        "mov rdx, rsi",
        "mov rsi, rdi",
        "mov rdi, r15",
        "mov rcx, [rbp]",
        "call {lent}",
        "mov rsp, rbp",
        "pop rbp",
        "mov r11, [r15 + 32]",
        "test r11, r11",
        "jnz kayak_jit_leave",
        "ret",
        cons = sym super::cons_routine,
        bloblet = sym super::bloblet_routine,
        foreign = sym super::foreign,
        lent = sym super::lent_routine,
    );
}

#[cfg(not(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(target_os = "linux", target_arch = "x86_64")
)))]
mod sys {
    pub(super) fn map_space(_: usize, _: usize) -> Option<(usize, usize)> {
        None
    }
    pub(super) fn reserve(_: usize) -> Option<usize> {
        None
    }
    pub(super) fn exec_alias(_: usize, _: usize) -> Option<usize> {
        None
    }
    pub(super) fn page_bytes() -> usize {
        4096
    }
    pub(super) fn get_byte(_: usize) -> u8 {
        panic!("native code: none on this machine")
    }
    pub(super) fn get(_: usize) -> u64 {
        panic!("native code: none on this machine")
    }
    pub(super) fn put(_: usize, _: u64) {
        panic!("native code: none on this machine")
    }
    pub(super) fn flush(_: usize, _: usize) {}
    pub(super) fn stack_limit() -> usize {
        0
    }
    pub(super) fn routines() -> [(usize, usize); 0] {
        []
    }
    pub(super) fn unlent() -> [(usize, usize); 0] {
        []
    }
    pub(super) fn lent() -> [(usize, usize); 0] {
        []
    }
    pub(super) fn enter(_: usize, _: usize, _: u64, _: &[u64; 8], _: usize) -> u64 {
        panic!("native code: none on this machine")
    }
}

#[cfg(test)]
mod exec_view_tests {
    /// The two views are the same pages: a word written through the
    /// reservation is read through the execute view (Fixpt's
    /// `the_views_share_their_pages`). Nothing runs, so on any machine that
    /// makes views; and a range viewed once, or not reserved here, is not
    /// viewed again.
    #[test]
    fn the_views_share_their_pages() {
        let page = super::page_bytes();
        let words = 4 * page / 8;
        let Some(cells) = super::zeroed_cells(&[], words) else {
            return;
        };
        let base = cells.as_ptr() as usize;
        let Some(rx) = super::exec_view(base + page, 2 * page) else {
            return;
        };
        let at = page / 8 + 5;
        cells[at].set(0xfeed_f00d);
        // SAFETY: an aligned word inside the view, which is readable.
        let seen = unsafe { ((rx + 40) as *const u64).read_volatile() };
        assert_eq!(seen, 0xfeed_f00d);
        super::flush_view(rx + 40, 8);
        assert!(super::exec_view(base + page, page).is_none());
        assert!(super::exec_view(base + 1, page).is_none());
        let other = [0u64; 1024];
        assert!(super::exec_view(other.as_ptr() as usize & !(page - 1), page).is_none());
    }
}

#[cfg(test)]
mod layout_tests {
    use super::layout::*;

    /// The constants drawn from Fixpt's table (TODO §56, step 1) are those
    /// this crate wrote out before, and Fixpt's native convention declares.
    #[test]
    fn the_table_gives_the_values_written_before() {
        assert_eq!(
            (TAG_MASK, TAG_FIXNUM, TAG_PAIR, TAG_IMMEDIATE),
            (0b111, 0, 1, 3)
        );
        assert_eq!((TAG_BLOBLET, TAG_TRAILER, TAG_HEADER), (4, 5, 6));
        assert_eq!((FIXNUM_SHIFT, FIXNUM_BITS), (3, 61));
        assert_eq!((FALSE, TRUE, NULL, UNIT), (3, 11, 19, 27));
        assert_eq!((CHAR_SUBTAG, CHAR_SHIFT), (8, 8));
        assert_eq!(
            (
                KIND_STRING,
                KIND_BLOBLET,
                KIND_CELLULAR_CLOSURE,
                KIND_NATIVE_CLOSURE,
                KIND_FLAT_ARRAY
            ),
            (1, 32, 38, 41, 42)
        );
    }
}

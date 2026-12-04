//! Data in a binary form (C683; Fixpt's `fixpt-runtime/src/data.rs`, its
//! `docs/fx26.md` "Data as bytes"; kayak's `docs/research/data-bytes.md`):
//! `(data->bytes T x)` and `(bytes->data T b)`, frozen data of type `T`
//! written as bytes and read back, the same value the same bytes on every
//! machine, run and version: Fixpt's bytes, byte for byte, and the same
//! offset of a byte found wrong.
//!
//! `T` reaches here as its *data description* (the checker's, a datum:
//! `2` a string, `3` a `utf8`, `4` a bytevector, `11`…`27` an atom of a
//! kind, `(8 k …)` a union of atoms, `(5 (label d) …)` a product, `(6 (tag
//! d) …)` a sum, `(7 a d)` a pair or `nil`, `(9 n d)` and `(10 n)` a
//! recursive type).
//!
//! Encoding reads the value's words by the description alone, as Fixpt's
//! reads its heap's: kayak-rt's objects are Fixpt's layout (C506), a sum's
//! tag and payload its fields 0 and 1 (its payload's Rust type after them,
//! kayak's own, C499). Decoding is typed (`docs/research/data-bytes.md`): a
//! sum's payload keeps its Rust type, which every read checks, so kfx
//! writes the decoder of each `T` of this module's readers ([`Reader`]),
//! each part made at its type; a reference back to a part is that part's
//! bytes read again, at the type where it is read.
//!
//! fixpt-source: crates/fixpt-runtime/src/data.rs@91d966c

use crate::value::Value;
use crate::{HeapWord, Int, Sum, Symbol};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;

/// The encoder's tables' hash (C685: SipHash was a fifth of a save): an
/// address's or a number's, multiplied; a key's bytes, FNV-1a's.
#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0 ^ 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(u64::from(n));
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0 ^ n)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(29);
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

type Fast = BuildHasherDefault<Mix>;

/// The format's first bytes and version.
const MAGIC: &[u8; 3] = b"FXD";
const VERSION: u8 = 1;
/// The header: magic, version, the shape's fingerprint.
const HEADER: usize = 4 + 8;

/// The description's codes.
const D_STRING: i64 = 2;
const D_UTF8: i64 = 3;
const D_BYTEVECTOR: i64 = 4;
const D_PRODUCT: i64 = 5;
const D_SUM: i64 = 6;
const D_PAIR: i64 = 7;
const D_KINDS: i64 = 8;
const D_NAMED: i64 = 9;
const D_NAME: i64 = 10;

/// The tags of the bytes.
pub const T_REF: u8 = 0x00;
pub const T_INT: u8 = 0x01;
pub const T_F64: u8 = 0x03;
pub const T_F32: u8 = 0x04;
pub const T_CHAR: u8 = 0x05;
pub const T_FALSE: u8 = 0x06;
pub const T_TRUE: u8 = 0x07;
pub const T_UNIT: u8 = 0x08;
pub const T_NIL: u8 = 0x09;
pub const T_SYMBOL: u8 = 0x0a;
pub const T_KEYWORD: u8 = 0x0b;
pub const T_STRING: u8 = 0x0c;
pub const T_UTF8: u8 = 0x0d;
pub const T_BYTEVECTOR: u8 = 0x0e;
pub const T_PAIR: u8 = 0x0f;
pub const T_PRODUCT: u8 = 0x10;
pub const T_SUM: u8 = 0x11;

const PRODUCT_KIND: u8 = kayak_layout::kind("product");
const SUM_KIND: u8 = kayak_layout::kind("sum");
const STRING_KIND: u8 = kayak_layout::kind("string");
const SYMBOL_KIND: u8 = kayak_layout::kind("symbol");
const BYTEVECTOR_KIND: u8 = kayak_layout::kind("bytevector");
const UTF8_KIND: u8 = kayak_layout::kind("utf8");
const UTF8_ASCII_KIND: u8 = kayak_layout::kind("utf8-ascii");
const FLONUM_KIND: u8 = kayak_layout::kind("flonum");
const BIGNUM_KIND: u8 = kayak_layout::kind("bignum");

/// An atom's kind, as a data description names it, `11` on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Int,
    I8,
    U8,
    I32,
    U32,
    I64,
    U64,
    Nat,
    F64,
    F32,
    Char,
    Bool,
    False,
    Unit,
    Symbol,
    Keyword,
    Nil,
}

const KINDS: [Kind; 17] = [
    Kind::Int,
    Kind::I8,
    Kind::U8,
    Kind::I32,
    Kind::U32,
    Kind::I64,
    Kind::U64,
    Kind::Nat,
    Kind::F64,
    Kind::F32,
    Kind::Char,
    Kind::Bool,
    Kind::False,
    Kind::Unit,
    Kind::Symbol,
    Kind::Keyword,
    Kind::Nil,
];

impl Kind {
    fn of_code(c: i64) -> Option<Kind> {
        usize::try_from(c - 11)
            .ok()
            .and_then(|i| KINDS.get(i).copied())
    }

    fn code(self) -> i64 {
        11 + KINDS.iter().position(|k| *k == self).expect("a kind") as i64
    }

    /// Its code in the shape: every integer type one.
    fn shape(self) -> i64 {
        match self {
            Kind::Int
            | Kind::I8
            | Kind::U8
            | Kind::I32
            | Kind::U32
            | Kind::I64
            | Kind::U64
            | Kind::Nat => 11,
            k => k.code(),
        }
    }

    /// The integers of the kind, an inclusive range; `None` for any (`int`),
    /// or for no integer kind.
    pub fn range(self) -> Option<(i128, i128)> {
        Some(match self {
            Kind::I8 => (-128, 127),
            Kind::U8 => (0, 255),
            Kind::I32 => (i128::from(i32::MIN), i128::from(i32::MAX)),
            Kind::U32 => (0, i128::from(u32::MAX)),
            Kind::I64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
            Kind::U64 => (0, i128::from(u64::MAX)),
            Kind::Nat => (0, i128::MAX),
            _ => return None,
        })
    }

    fn is_integer(self) -> bool {
        self.shape() == 11
    }
}

// ---------------------------------------------------------------- the plan

/// A description compiled: its parts, each at an index, a name's the index
/// of what it names.
enum Node {
    Atoms(Vec<Kind>),
    Str,
    Utf8,
    Bytes,
    Product(Vec<usize>),
    /// The arms, in the order of their names, which is their numbers'.
    Sum(Vec<Arm>),
    /// A pair, its `car`'s and `cdr`'s, or `nil`.
    Pair(usize, usize),
}

struct Arm {
    name: String,
    node: usize,
}

/// A data description compiled, and its shape's fingerprint.
pub struct Plan {
    nodes: Vec<Node>,
    start: usize,
    fingerprint: u64,
}

fn malformed(d: Value) -> ! {
    let mut s = String::new();
    crate::Show::show(&d, &mut s);
    crate::fail(&format!("data->bytes: no data description: {s}"))
}

/// List `l`'s items, if it is a proper list.
fn items(mut l: Value) -> Option<Vec<Value>> {
    let mut out = Vec::new();
    while let Some((a, d)) = pair(l) {
        out.push(a);
        l = d;
    }
    l.is_nil().then_some(out)
}

fn pair(v: Value) -> Option<(Value, Value)> {
    v.is_pair().then(|| {
        let (a, d) = v.word().pair_words();
        (Value::of_word(a), Value::of_word(d))
    })
}

fn fixnum(v: Value) -> Option<i64> {
    v.word().small()
}

fn symbol_name(w: HeapWord) -> Option<String> {
    (w.kind() == Some(SYMBOL_KIND)).then(|| Symbol::of_word(w).name().text())
}

thread_local! {
    /// Each description compiled once (C685): kfx's are static quotes
    /// (`quoted!`), so a description's word names it for the run.
    static PLANS: std::cell::RefCell<HashMap<usize, Rc<Plan>, Fast>> = Default::default();
}

impl Plan {
    /// Description `d` compiled, once a thread (`PLANS`).
    pub fn cached(d: Value) -> Rc<Plan> {
        let key = d.word().raw();
        if let Some(p) = PLANS.with(|m| m.borrow().get(&key).cloned()) {
            return p;
        }
        let p = Rc::new(Plan::of(d));
        PLANS.with(|m| m.borrow_mut().insert(key, p.clone()));
        p
    }

    /// Description `d` compiled.
    pub fn of(d: Value) -> Plan {
        let mut c = Compiler {
            nodes: Vec::new(),
            names: Vec::new(),
        };
        let start = c.part(d).unwrap_or_else(|| malformed(d));
        let mut shape = Vec::new();
        shape_of(d, &mut shape).unwrap_or_else(|| malformed(d));
        Plan {
            nodes: c.nodes,
            start,
            fingerprint: fnv(&shape),
        }
    }
}

/// FNV-1a 64 (Fixpt's `fingerprint`).
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

struct Compiler {
    nodes: Vec<Node>,
    names: Vec<(i64, usize)>,
}

impl Compiler {
    fn part(&mut self, d: Value) -> Option<usize> {
        let at = self.nodes.len();
        if let Some(c) = fixnum(d) {
            let node = match c {
                D_STRING => Node::Str,
                D_UTF8 => Node::Utf8,
                D_BYTEVECTOR => Node::Bytes,
                c => Node::Atoms(vec![Kind::of_code(c)?]),
            };
            self.nodes.push(node);
            return Some(at);
        }
        let all = items(d)?;
        let (head, rest) = all.split_first()?;
        match fixnum(*head)? {
            D_KINDS => {
                let ks = rest
                    .iter()
                    .map(|k| fixnum(*k).and_then(Kind::of_code))
                    .collect::<Option<Vec<_>>>()?;
                self.nodes.push(Node::Atoms(ks));
            }
            D_PRODUCT => {
                self.nodes.push(Node::Product(Vec::new()));
                let mut fs = Vec::new();
                for f in rest {
                    let [label, d] = items(*f)?[..] else {
                        return None;
                    };
                    symbol_name(label.word())?;
                    fs.push(self.part(d)?);
                }
                self.nodes[at] = Node::Product(fs);
            }
            D_SUM => {
                self.nodes.push(Node::Sum(Vec::new()));
                let mut arms = Vec::new();
                for a in rest {
                    let [tag, d] = items(*a)?[..] else {
                        return None;
                    };
                    let name = symbol_name(tag.word())?;
                    let node = self.part(d)?;
                    arms.push(Arm { name, node });
                }
                arms.sort_by(|a, b| a.name.cmp(&b.name));
                if arms.windows(2).any(|w| w[0].name == w[1].name) {
                    return None;
                }
                self.nodes[at] = Node::Sum(arms);
            }
            D_PAIR => {
                let [a, b] = rest[..] else { return None };
                self.nodes.push(Node::Pair(0, 0));
                let (a, b) = (self.part(a)?, self.part(b)?);
                self.nodes[at] = Node::Pair(a, b);
            }
            D_NAMED => {
                let [n, body] = rest[..] else { return None };
                let n = fixnum(n)?;
                if items(body)
                    .and_then(|b| b.first().copied())
                    .and_then(fixnum)
                    == Some(D_NAME)
                {
                    return None;
                }
                self.names.push((n, at));
                let i = self.part(body);
                self.names.pop();
                return i;
            }
            D_NAME => {
                let [n] = rest[..] else { return None };
                let n = fixnum(n)?;
                return self
                    .names
                    .iter()
                    .rev()
                    .find(|(m, _)| *m == n)
                    .map(|(_, i)| *i);
            }
            _ => return None,
        }
        Some(at)
    }
}

/// Description `d`'s shape written onto `out`, canonically (Fixpt's
/// `shape_of`): lists in brackets, integers and symbols tagged; every
/// integer kind one, a union's kinds sorted and one alone as the atom it
/// is, a sum's arms in the order of their names, a product's fields
/// labeled, in their order.
fn shape_of(d: Value, out: &mut Vec<u8>) -> Option<()> {
    let int = |out: &mut Vec<u8>, n: i64| {
        out.push(b'i');
        sleb_i128(out, i128::from(n));
    };
    if let Some(c) = fixnum(d) {
        int(out, Kind::of_code(c).map_or(c, Kind::shape));
        return Some(());
    }
    let all = items(d)?;
    let (head, rest) = all.split_first()?;
    let head = fixnum(*head)?;
    if head == D_KINDS {
        let mut ks = rest
            .iter()
            .map(|k| fixnum(*k).and_then(Kind::of_code).map(Kind::shape))
            .collect::<Option<Vec<_>>>()?;
        ks.sort_unstable();
        ks.dedup();
        if let [k] = ks[..] {
            int(out, k);
            return Some(());
        }
        out.push(b'(');
        int(out, D_KINDS);
        ks.into_iter().for_each(|k| int(out, k));
        out.push(b')');
        return Some(());
    }
    out.push(b'(');
    int(out, head);
    if matches!(head, D_SUM | D_PRODUCT) {
        let mut arms = Vec::new();
        for a in rest {
            let [tag, d] = items(*a)?[..] else {
                return None;
            };
            arms.push((symbol_name(tag.word())?, d));
        }
        if head == D_SUM {
            arms.sort_by(|a, b| a.0.cmp(&b.0));
        }
        for (name, d) in arms {
            out.push(b'(');
            out.push(b's');
            uleb(out, name.len() as u64);
            out.extend_from_slice(name.as_bytes());
            shape_of(d, out)?;
            out.push(b')');
        }
    } else {
        for x in rest {
            shape_of(*x, out)?;
        }
    }
    out.push(b')');
    Some(())
}

// ---------------------------------------------------------------- numbers

fn uleb(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn sleb_i128(out: &mut Vec<u8>, mut n: i128) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        let done = (n == 0 && b & 0x40 == 0) || (n == -1 && b & 0x40 != 0);
        out.push(if done { b } else { b | 0x80 });
        if done {
            return;
        }
    }
}

/// A bignum past `i128`, as signed LEB128: its two's complement, a
/// little-endian bit string, seven bits at a time to where the rest is its
/// sign alone.
fn sleb_limbs(out: &mut Vec<u8>, negative: bool, magnitude: &[u64]) {
    // Two's complement, one word wider than the magnitude.
    let mut w: Vec<u64> = magnitude.to_vec();
    w.push(0);
    if negative {
        let mut carry = true;
        for x in &mut w {
            let (y, c) = (!*x).overflowing_add(u64::from(carry));
            *x = y;
            carry = c;
        }
    }
    let bits = 64 * w.len();
    let bit = |i: usize| -> u8 {
        if i >= bits {
            u8::from(negative)
        } else {
            ((w[i / 64] >> (i % 64)) & 1) as u8
        }
    };
    let mut i = 0;
    loop {
        let mut b = 0u8;
        for k in 0..7 {
            b |= bit(i + k) << k;
        }
        i += 7;
        // Done once every bit from here is the sign's, as `b`'s top is.
        let sign = u8::from(negative);
        let rest_sign = (i..bits.max(i)).all(|j| bit(j) == sign);
        let done = rest_sign && ((b & 0x40 != 0) == negative);
        out.push(if done { b } else { b | 0x80 });
        if done {
            return;
        }
    }
}

// ---------------------------------------------------------------- encoding

/// Why a value has no bytes.
#[derive(Debug, PartialEq, Eq)]
pub enum Unwritable {
    Cyclic,
    Gensym,
}

/// What a word is, as the encoder sees it.
fn kind_of(w: HeapWord) -> Option<u8> {
    w.kind()
}

fn is_unit(w: HeapWord) -> bool {
    w.raw() == HeapWord::UNIT.raw() || symbol_name(w).is_some_and(|n| n == "#u")
}

/// A part a reference may stand for: a pair, a product, a sum, a symbol, a
/// string, a `utf8`, a bytevector; unit never.
fn is_node(w: HeapWord) -> bool {
    !is_unit(w)
        && (w.is_pair()
            || matches!(
                kind_of(w),
                Some(
                    PRODUCT_KIND
                        | SUM_KIND
                        | SYMBOL_KIND
                        | STRING_KIND
                        | BYTEVECTOR_KIND
                        | UTF8_KIND
                        | UTF8_ASCII_KIND
                )
            ))
}

/// An object's field `i`, counted from its header: a product's `i`th, a
/// sum's tag (0) and payload (1).
fn field(w: HeapWord, i: usize) -> HeapWord {
    w.object_field(i)
}

/// An object's fields as Fixpt counts them, but its trailer.
fn field_count(w: HeapWord) -> usize {
    w.object_field_count()
}

fn write_int(out: &mut Vec<u8>, n: Int) {
    match n.view() {
        crate::IntView::Small(v) => sleb_i128(out, i128::from(v)),
        crate::IntView::Big(b) => match crate::int::int_to_i128(n) {
            Some(v) => sleb_i128(out, v),
            None => sleb_limbs(out, b.negative(), b.limbs()),
        },
    }
}

/// Atom `w` written onto `out`, by its representation; `None` if it is no
/// atom the format has.
fn write_atom(w: HeapWord, out: &mut Vec<u8>) -> Option<()> {
    if is_unit(w) {
        out.push(T_UNIT);
    } else if w.small().is_some() || kind_of(w) == Some(BIGNUM_KIND) {
        out.push(T_INT);
        write_int(out, w.to_int());
    } else if w.raw() == HeapWord::NULL.raw() {
        out.push(T_NIL);
    } else if w.raw() == HeapWord::boolean(false).raw() {
        out.push(T_FALSE);
    } else if w.raw() == HeapWord::boolean(true).raw() {
        out.push(T_TRUE);
    } else if w.is_char() {
        out.push(T_CHAR);
        uleb(out, u64::from(u32::from(w.to_char())));
    } else if w.is_f32() {
        out.push(T_F32);
        out.extend_from_slice(&w.to_f32().to_bits().to_le_bytes());
    } else if kind_of(w) == Some(FLONUM_KIND) {
        out.push(T_F64);
        out.extend_from_slice(&w.to_f64().to_bits().to_le_bytes());
    } else {
        return None;
    }
    Some(())
}

/// Node `w`'s own bytes, written in full (its children not): its tag and
/// contents.
fn leaf_bytes(w: HeapWord, out: &mut Vec<u8>) {
    let text = |out: &mut Vec<u8>, tag: u8, bytes: &[u8]| {
        out.push(tag);
        uleb(out, bytes.len() as u64);
        out.extend_from_slice(bytes);
    };
    match kind_of(w) {
        Some(SYMBOL_KIND) => points_utf8(Symbol::of_word(w).name().points(), T_SYMBOL, out),
        Some(STRING_KIND) => points_utf8(w.to_str().points(), T_STRING, out),
        Some(UTF8_KIND | UTF8_ASCII_KIND) => {
            text(out, T_UTF8, crate::Utf8::of_word(w).as_str().as_bytes())
        }
        Some(BYTEVECTOR_KIND) => text(
            out,
            T_BYTEVECTOR,
            &crate::world::to_vec(crate::BytesAt::of_word(w)),
        ),
        _ => unreachable!("a leaf"),
    }
}

/// The parts of node `w` that are parts of the value, into `out` (cleared
/// first): a pair's two, a product's fields, a sum's value.
fn parts(w: HeapWord, out: &mut Vec<HeapWord>) {
    out.clear();
    if w.is_pair() {
        let (a, d) = w.pair_words();
        out.extend([a, d]);
        return;
    }
    match kind_of(w) {
        Some(PRODUCT_KIND) => out.extend((0..field_count(w)).map(|i| field(w, i))),
        Some(SUM_KIND) => out.push(field(w, 1)),
        _ => {}
    }
}

/// A text's code points as the format writes a text: `tag`, its UTF-8's
/// length, its UTF-8 (C685: from the string where it is, no `String` made).
fn points_utf8(ps: &[u32], tag: u8, out: &mut Vec<u8>) {
    let ch = |c: u32| char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER);
    out.push(tag);
    if ps.iter().all(|&c| c < 0x80) {
        uleb(out, ps.len() as u64);
        out.extend(ps.iter().map(|&c| c as u8));
    } else {
        uleb(out, ps.iter().map(|&c| ch(c).len_utf8() as u64).sum());
        let mut buf = [0u8; 4];
        for &c in ps {
            out.extend_from_slice(ch(c).encode_utf8(&mut buf).as_bytes());
        }
    }
}

/// A sum's tag's name, its code points: how the encoder matches it to an
/// arm (kayak's tags are one object a crate, not interned, C504).
fn sum_tag(w: HeapWord) -> &'static [u32] {
    let t = field(w, 0);
    if t.kind() == Some(SYMBOL_KIND) {
        Symbol::of_word(t).name().points()
    } else {
        &[]
    }
}

/// The structures seen, each numbered (`number`): a structure's key's
/// bytes in one arena, found by their hash, so a node costs no allocation
/// of its own (C685: a `Vec` a key was a third of a large value's encoding).
struct Keys {
    arena: Vec<u8>,
    spans: Vec<(u32, u32)>,
    /// A hash's first structure, and each structure's next of the same hash.
    first: HashMap<u64, u32, Fast>,
    next: Vec<u32>,
}

impl Keys {
    /// Key `k`'s number: an earlier structure's, or the next.
    fn intern(&mut self, k: &[u8]) -> u32 {
        let mut h = Mix::default();
        h.write(k);
        let h = h.finish();
        let mut at = self.first.get(&h).copied().unwrap_or(u32::MAX);
        while at != u32::MAX {
            let (s, l) = self.spans[at as usize];
            if &self.arena[s as usize..(s + l) as usize] == k {
                return at;
            }
            at = self.next[at as usize];
        }
        let id = self.spans.len() as u32;
        self.spans.push((self.arena.len() as u32, k.len() as u32));
        self.arena.extend_from_slice(k);
        self.next.push(self.first.insert(h, id).unwrap_or(u32::MAX));
        id
    }
}

/// An object entered and not yet numbered (`number`): met again before it
/// is, it is its own part, a cycle.
const PENDING: u32 = u32::MAX;

/// Each node of `x` numbered by its structure (Fixpt's first pass): two
/// nodes equal in structure, one number. Keyed by object, so a shared
/// object is walked once. With the count of distinct structures.
fn number(x: HeapWord) -> Result<(HashMap<usize, u32, Fast>, usize), Unwritable> {
    let mut ids: HashMap<usize, u32, Fast> = HashMap::default();
    let mut keys = Keys {
        arena: Vec::new(),
        spans: Vec::new(),
        first: HashMap::default(),
        next: Vec::new(),
    };
    let mut ps: Vec<HeapWord> = Vec::new();
    let mut key: Vec<u8> = Vec::with_capacity(64);
    // Post-order: each node's number pushed on `got` as it is found, so a
    // node expanded finds its parts' numbers there, last first, with no
    // lookup (C685: two hash operations a node, not one more a part).
    let mut got: Vec<u32> = Vec::new();
    enum Step {
        Visit(HeapWord),
        Expand(HeapWord, usize),
    }
    let mut stack = vec![Step::Visit(x)];
    while let Some(step) = stack.pop() {
        match step {
            Step::Visit(v) => {
                // The value itself an atom: nothing numbered (its parts are
                // pushed only if nodes).
                if !is_node(v) {
                    continue;
                }
                match ids.entry(v.raw()) {
                    std::collections::hash_map::Entry::Occupied(o) => {
                        if *o.get() == PENDING {
                            return Err(Unwritable::Cyclic);
                        }
                        got.push(*o.get());
                        continue;
                    }
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(PENDING);
                    }
                }
                parts(v, &mut ps);
                let nodes = ps.iter().filter(|p| is_node(**p)).count();
                stack.push(Step::Expand(v, nodes));
                for &p in ps.iter().rev() {
                    if is_node(p) {
                        stack.push(Step::Visit(p));
                    }
                }
            }
            Step::Expand(v, nodes) => {
                key.clear();
                parts(v, &mut ps);
                if v.is_pair() {
                    key.push(T_PAIR);
                } else if kind_of(v) == Some(PRODUCT_KIND) {
                    key.push(T_PRODUCT);
                    uleb(&mut key, ps.len() as u64);
                } else if kind_of(v) == Some(SUM_KIND) {
                    key.push(T_SUM);
                    let t = sum_tag(v);
                    uleb(&mut key, t.len() as u64);
                    for &c in t {
                        uleb(&mut key, u64::from(c));
                    }
                } else {
                    leaf_bytes(v, &mut key);
                }
                let first = got.len() - nodes;
                let mut k = first;
                for &p in &ps {
                    if is_node(p) {
                        key.push(0xff);
                        key.extend_from_slice(&got[k].to_le_bytes());
                        k += 1;
                    } else if write_atom(p, &mut key).is_none() {
                        key.push(0xfe);
                        key.extend_from_slice(&p.raw().to_le_bytes());
                    }
                }
                got.truncate(first);
                let id = keys.intern(&key);
                got.push(id);
                if let Some(slot) = ids.get_mut(&v.raw()) {
                    *slot = id;
                }
            }
        }
    }
    Ok((ids, keys.spans.len()))
}

/// Whether atom `w` is of kind `k`: an integer in its range too.
fn admits(k: Kind, w: HeapWord) -> bool {
    if k.is_integer() {
        if !(w.small().is_some() || kind_of(w) == Some(BIGNUM_KIND)) {
            return false;
        }
        return match k.range() {
            None => true,
            Some((lo, hi)) => {
                crate::int::int_to_i128(w.to_int()).is_some_and(|n| lo <= n && n <= hi)
            }
        };
    }
    match k {
        Kind::F64 => kind_of(w) == Some(FLONUM_KIND),
        Kind::F32 => w.is_f32(),
        Kind::Char => w.is_char(),
        Kind::Bool => {
            w.raw() == HeapWord::boolean(true).raw() || w.raw() == HeapWord::boolean(false).raw()
        }
        Kind::False => w.raw() == HeapWord::boolean(false).raw(),
        Kind::Unit => is_unit(w),
        Kind::Symbol => kind_of(w) == Some(SYMBOL_KIND) && !is_unit(w),
        Kind::Keyword => false,
        Kind::Nil => w.raw() == HeapWord::NULL.raw(),
        _ => false,
    }
}

/// `x`, of the type `plan` describes, as bytes; or why it has none.
pub fn encode(plan: &Plan, x: HeapWord) -> Result<Vec<u8>, Unwritable> {
    let (ids, distinct) = number(x)?;
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&plan.fingerprint.to_le_bytes());
    // Each distinct part's number in the bytes, once written (`u64::MAX` not).
    let mut written: Vec<u64> = vec![u64::MAX; distinct];
    let mut count = 0u64;
    let ill = |_: HeapWord| -> ! { crate::fail("data->bytes: a value not of the type described") };
    let mut stack = vec![(x, plan.start)];
    while let Some((v, n)) = stack.pop() {
        if is_node(v) {
            let id = ids[&v.raw()];
            let k = written[id as usize];
            if k != u64::MAX {
                out.push(T_REF);
                uleb(&mut out, k);
                continue;
            }
        }
        match &plan.nodes[n] {
            Node::Atoms(ks) => {
                if !ks.iter().any(|k| admits(*k, v)) {
                    ill(v);
                }
                let as_unit = ks.contains(&Kind::Unit) && is_unit(v);
                if !as_unit && kind_of(v) == Some(SYMBOL_KIND) {
                    if is_node(v) {
                        written[ids[&v.raw()] as usize] = count;
                    }
                    count += 1;
                    leaf_bytes(v, &mut out);
                } else if write_atom(v, &mut out).is_none() {
                    ill(v);
                }
            }
            Node::Str | Node::Utf8 | Node::Bytes => {
                let ok = match plan.nodes[n] {
                    Node::Str => kind_of(v) == Some(STRING_KIND),
                    Node::Utf8 => matches!(kind_of(v), Some(UTF8_KIND | UTF8_ASCII_KIND)),
                    _ => kind_of(v) == Some(BYTEVECTOR_KIND),
                };
                if !ok {
                    ill(v);
                }
                written[ids[&v.raw()] as usize] = count;
                count += 1;
                leaf_bytes(v, &mut out);
            }
            Node::Pair(_, _) if v.raw() == HeapWord::NULL.raw() => out.push(T_NIL),
            Node::Pair(a, d) => {
                if !v.is_pair() {
                    ill(v);
                }
                written[ids[&v.raw()] as usize] = count;
                count += 1;
                out.push(T_PAIR);
                let (car, cdr) = v.pair_words();
                stack.push((cdr, *d));
                stack.push((car, *a));
            }
            Node::Product(fs) => {
                if !(kind_of(v) == Some(PRODUCT_KIND) && field_count(v) == fs.len()) {
                    ill(v);
                }
                written[ids[&v.raw()] as usize] = count;
                count += 1;
                out.push(T_PRODUCT);
                for (i, f) in fs.iter().enumerate().rev() {
                    stack.push((field(v, i), *f));
                }
            }
            Node::Sum(arms) => {
                if kind_of(v) != Some(SUM_KIND) {
                    ill(v);
                }
                let tag = sum_tag(v);
                let k = arms
                    .iter()
                    .position(|a| a.name.chars().map(u32::from).eq(tag.iter().copied()))
                    .unwrap_or_else(|| ill(v));
                written[ids[&v.raw()] as usize] = count;
                count += 1;
                out.push(T_SUM);
                uleb(&mut out, k as u64);
                stack.push((field(v, 1), arms[k].node));
            }
        }
    }
    Ok(out)
}

/// `(data->bytes T x)` (kfx's call, the description its quote): `(data
/// BYTES)`, `(cyclic #u)` or `(gensym #u)`.
pub fn data_to_bytes<T: crate::Trace<Stored = HeapWord>>(desc: Value, x: T) -> Sum {
    let plan = Plan::cached(desc);
    match encode(&plan, crate::Trace::store(x)) {
        Ok(bytes) => crate::sum_of(crate::tag_lit!("data"), crate::world::bytes_of(bytes)),
        Err(Unwritable::Cyclic) => crate::sum_of(crate::tag_lit!("cyclic"), ()),
        Err(Unwritable::Gensym) => crate::sum_of(crate::tag_lit!("gensym"), ()),
    }
}

// ---------------------------------------------------------------- decoding

/// A part numbered as it began (a symbol, string, `utf8`, bytevector, pair,
/// product or sum): where its bytes start, and whether it is complete (a
/// reference to one still being read is `bad`, so no cycle is made).
struct Part {
    start: usize,
    done: bool,
}

/// The bytes being decoded, and where (C683): the readers kfx's decoder of
/// a type is made of. Each gives its part, or the offset of the first byte
/// found wrong, as Fixpt's `decode` gives it.
pub struct Reader<'b> {
    bytes: &'b [u8],
    at: usize,
    parts: Vec<Part>,
    /// How deep in parts read again for references: their parts numbered
    /// already, none numbered anew.
    replaying: u32,
}

/// Whether an atom of tag `tag` may be of kind `k`.
fn tag_fits(tag: u8, k: Kind) -> bool {
    match tag {
        T_INT => k.is_integer(),
        T_F64 => k == Kind::F64,
        T_F32 => k == Kind::F32,
        T_CHAR => k == Kind::Char,
        T_FALSE => matches!(k, Kind::Bool | Kind::False),
        T_TRUE => k == Kind::Bool,
        T_UNIT => k == Kind::Unit,
        T_NIL => k == Kind::Nil,
        T_SYMBOL => k == Kind::Symbol,
        _ => false,
    }
}

impl<'b> Reader<'b> {
    fn byte(&mut self) -> Result<u8, usize> {
        let b = *self.bytes.get(self.at).ok_or(self.at)?;
        self.at += 1;
        Ok(b)
    }

    fn peek(&self) -> Result<u8, usize> {
        self.bytes.get(self.at).copied().ok_or(self.at)
    }

    fn uleb(&mut self) -> Result<u64, usize> {
        let start = self.at;
        let mut n: u64 = 0;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            let low = u64::from(b & 0x7f);
            if shift == 63 && low > 1 {
                return Err(start);
            }
            n |= low << shift;
            if b & 0x80 == 0 {
                return Ok(n);
            }
        }
        Err(start)
    }

    /// A length, at most what is left.
    fn len(&mut self) -> Result<usize, usize> {
        let start = self.at;
        let n = self.uleb()?;
        usize::try_from(n)
            .ok()
            .filter(|n| *n <= self.bytes.len() - self.at)
            .ok_or(start)
    }

    fn take(&mut self, n: usize) -> Result<&'b [u8], usize> {
        let s = self.bytes.get(self.at..self.at + n).ok_or(self.at)?;
        self.at += n;
        Ok(s)
    }

    /// A signed integer, any size.
    fn sleb(&mut self) -> Result<Int, usize> {
        let mut groups = Vec::new();
        loop {
            let b = self.byte()?;
            groups.push(b & 0x7f);
            if b & 0x80 == 0 {
                break;
            }
        }
        let negative = groups.last().is_some_and(|g| g & 0x40 != 0);
        if groups.len() * 7 <= 126 {
            let mut n: i128 = 0;
            for (i, g) in groups.iter().enumerate() {
                n |= i128::from(*g) << (7 * i);
            }
            if negative {
                n -= 1i128 << (7 * groups.len());
            }
            return Ok(int_of_i128(n));
        }
        // Past `i128`: its two's complement bits, then its magnitude.
        let bits = 7 * groups.len();
        let mut w = vec![0u64; bits.div_ceil(64) + 1];
        for (i, g) in groups.iter().enumerate() {
            for k in 0..7 {
                if (g >> k) & 1 == 1 {
                    let b = 7 * i + k;
                    w[b / 64] |= 1 << (b % 64);
                }
            }
        }
        if negative {
            // Sign-extended, then negated: the magnitude.
            for b in bits..64 * w.len() {
                w[b / 64] |= 1 << (b % 64);
            }
            let mut carry = true;
            for x in &mut w {
                let (y, c) = (!*x).overflowing_add(u64::from(carry));
                *x = y;
                carry = c;
            }
        }
        while w.len() > 1 && w.last() == Some(&0) {
            w.pop();
        }
        Ok(Int::bignum(negative, &w))
    }

    /// A part begun: numbered, unless read again for a reference.
    fn begin(&mut self, start: usize) -> Option<usize> {
        if self.replaying > 0 {
            return None;
        }
        self.parts.push(Part { start, done: false });
        Some(self.parts.len() - 1)
    }

    /// A part completed.
    fn end(&mut self, k: Option<usize>) {
        if let Some(k) = k {
            self.parts[k].done = true;
        }
    }

    /// A part that may be a reference (a symbol, string, `utf8`, bytevector,
    /// pair, product or sum): read by `f` where it is, or, where it is a
    /// reference, `f` reading again the bytes of the part it refers to, at
    /// this type (Fixpt checks a reference against the type where it is
    /// read); a reference not of this type `bad` at the reference.
    pub fn node<T>(&mut self, f: impl Fn(&mut Self) -> Result<T, usize>) -> Result<T, usize> {
        let at = self.at;
        if self.peek()? != T_REF {
            return f(self);
        }
        self.at += 1;
        let k = self.uleb()?;
        let start = usize::try_from(k)
            .ok()
            .and_then(|k| self.parts.get(k))
            .filter(|p| p.done)
            .map(|p| p.start)
            .ok_or(at)?;
        let back = self.at;
        self.at = start;
        self.replaying += 1;
        let v = f(self);
        self.replaying -= 1;
        self.at = back;
        v.map_err(|_| at)
    }

    /// An atom's tag, checked against the kinds the type allows.
    fn atom_tag(&mut self, ks: &[Kind]) -> Result<u8, usize> {
        let at = self.at;
        let tag = self.byte()?;
        if ks.iter().any(|k| tag_fits(tag, *k)) {
            Ok(tag)
        } else {
            Err(at)
        }
    }

    /// An integer of kind `k`, in its range.
    pub fn int(&mut self, k: Kind) -> Result<Int, usize> {
        let at = self.at;
        self.atom_tag(&[k])?;
        let n = self.sleb()?;
        match k.range() {
            Some((lo, hi)) if !crate::int::int_to_i128(n).is_some_and(|v| lo <= v && v <= hi) => {
                Err(at)
            }
            _ => Ok(n),
        }
    }

    pub fn f64(&mut self) -> Result<f64, usize> {
        self.atom_tag(&[Kind::F64])?;
        Ok(f64::from_bits(u64::from_le_bytes(
            self.take(8)?.try_into().expect("eight bytes"),
        )))
    }

    pub fn f32(&mut self) -> Result<f32, usize> {
        self.atom_tag(&[Kind::F32])?;
        Ok(f32::from_bits(u32::from_le_bytes(
            self.take(4)?.try_into().expect("four bytes"),
        )))
    }

    pub fn char(&mut self) -> Result<char, usize> {
        let at = self.at;
        self.atom_tag(&[Kind::Char])?;
        let c = self.uleb()?;
        u32::try_from(c).ok().and_then(char::from_u32).ok_or(at + 1)
    }

    pub fn bool(&mut self) -> Result<bool, usize> {
        Ok(self.atom_tag(&[Kind::Bool])? == T_TRUE)
    }

    pub fn false_(&mut self) -> Result<bool, usize> {
        self.atom_tag(&[Kind::False])?;
        Ok(false)
    }

    pub fn unit(&mut self) -> Result<(), usize> {
        self.atom_tag(&[Kind::Unit])?;
        Ok(())
    }

    pub fn nil(&mut self) -> Result<(), usize> {
        self.atom_tag(&[Kind::Nil])?;
        Ok(())
    }

    /// A text's bytes after its tag: its length, then UTF-8.
    fn text(&mut self) -> Result<&'b str, usize> {
        let len = self.len()?;
        let text_at = self.at;
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes).map_err(|e| text_at + e.valid_up_to())
    }

    /// A symbol (a reference to one too).
    pub fn symbol(&mut self) -> Result<Symbol, usize> {
        self.node(|r| {
            let at = r.at;
            if r.byte()? != T_SYMBOL {
                return Err(at);
            }
            let k = r.begin(at);
            let s = Symbol::new(crate::leak_string(r.text()?.to_string()));
            r.end(k);
            Ok(s)
        })
    }

    /// A string, a `utf8`, a bytevector.
    fn leaf<T>(&mut self, tag: u8, make: impl Fn(&[u8]) -> Result<T, usize>) -> Result<T, usize> {
        self.node(|r| {
            let at = r.at;
            if r.byte()? != tag {
                return Err(at);
            }
            let k = r.begin(at);
            let v = if tag == T_BYTEVECTOR {
                let len = r.len()?;
                make(r.take(len)?)?
            } else {
                make(r.text()?.as_bytes())?
            };
            r.end(k);
            Ok(v)
        })
    }

    pub fn string(&mut self) -> Result<crate::Str, usize> {
        self.leaf(T_STRING, |b| {
            Ok(crate::leak_string(
                std::str::from_utf8(b).expect("UTF-8, read").to_string(),
            ))
        })
    }

    pub fn utf8(&mut self) -> Result<crate::Utf8, usize> {
        self.leaf(T_UTF8, |b| {
            Ok(crate::Utf8::of_str(
                std::str::from_utf8(b).expect("UTF-8, read"),
            ))
        })
    }

    pub fn bytevector(&mut self) -> Result<crate::Bytes, usize> {
        self.leaf(T_BYTEVECTOR, |b| Ok(crate::world::bytes_of(b.to_vec())))
    }

    /// A union of atoms (`(8 k …)`): its word, of one of kinds `ks`.
    pub fn atoms(&mut self, ks: &[Kind]) -> Result<Value, usize> {
        let at = self.at;
        match self.peek()? {
            T_SYMBOL | T_REF if ks.contains(&Kind::Symbol) => {
                Ok(crate::value::ToValue::to_value(self.symbol()?))
            }
            T_INT => {
                self.byte()?;
                let n = self.sleb()?;
                let ok = ks.iter().any(|k| {
                    k.is_integer()
                        && k.range().is_none_or(|(lo, hi)| {
                            crate::int::int_to_i128(n).is_some_and(|v| lo <= v && v <= hi)
                        })
                });
                if ok {
                    Ok(crate::value::ToValue::to_value(n))
                } else {
                    Err(at)
                }
            }
            T_F64 if ks.contains(&Kind::F64) => Ok(crate::value::ToValue::to_value(self.f64()?)),
            T_CHAR if ks.contains(&Kind::Char) => Ok(crate::value::ToValue::to_value(self.char()?)),
            T_TRUE if ks.contains(&Kind::Bool) => Ok(crate::value::ToValue::to_value(self.bool()?)),
            T_FALSE if ks.contains(&Kind::Bool) || ks.contains(&Kind::False) => {
                self.byte()?;
                Ok(crate::value::ToValue::to_value(false))
            }
            T_UNIT if ks.contains(&Kind::Unit) => {
                self.byte()?;
                Ok(crate::value::ToValue::to_value(()))
            }
            T_NIL if ks.contains(&Kind::Nil) => {
                self.byte()?;
                Ok(Value::Nil)
            }
            _ => Err(at),
        }
    }

    /// A compound begun: its tag checked, numbered; its number, to end it.
    pub fn open(&mut self, tag: u8) -> Result<Option<usize>, usize> {
        let at = self.at;
        if self.byte()? != tag {
            return Err(at);
        }
        Ok(self.begin(at))
    }

    /// A sum begun: its arm's number, one of `arms`.
    pub fn open_sum(&mut self, arms: usize) -> Result<(Option<usize>, usize), usize> {
        let at = self.at;
        let k = self.open(T_SUM)?;
        let arm = self.uleb()?;
        usize::try_from(arm)
            .ok()
            .filter(|a| *a < arms)
            .map(|a| (k, a))
            .ok_or(at + 1)
    }

    /// A compound completed.
    pub fn close(&mut self, k: Option<usize>) {
        self.end(k);
    }

    /// A list (`(7 a (10 n))` under its name): its items, each by `item`, in
    /// a loop, not a recursion; a pair or its tail a reference too. The
    /// items read so far a list in the heap, reversed (C685: the stack's
    /// words are the roots, conservative, so a `Vec` of them would not be,
    /// and a collection while a long list is read moved them).
    pub fn list<T: crate::Trace + 'static>(
        &mut self,
        item: &dyn Fn(&mut Self) -> Result<T, usize>,
    ) -> Result<crate::List<T>, usize> {
        let mut items: crate::List<T> = crate::nil();
        let mut opened = Vec::new();
        let mut back: Vec<usize> = Vec::new();
        loop {
            let at = self.at;
            match self.peek()? {
                T_NIL => {
                    self.byte()?;
                    break;
                }
                T_PAIR => {
                    let k = self.open(T_PAIR)?;
                    opened.push(k);
                    let x = item(self)?;
                    items = crate::heap_cons(x, items);
                }
                T_REF => {
                    // A tail read again where it was written first.
                    self.byte()?;
                    let n = self.uleb()?;
                    let start = usize::try_from(n)
                        .ok()
                        .and_then(|n| self.parts.get(n))
                        .filter(|p| p.done)
                        .map(|p| p.start)
                        .ok_or(at)?;
                    back.push(self.at);
                    self.at = start;
                    self.replaying += 1;
                }
                _ => return Err(at),
            }
        }
        while let Some(b) = back.pop() {
            self.replaying -= 1;
            self.at = b;
        }
        for k in opened.into_iter().rev() {
            self.end(k);
        }
        Ok(crate::reverse(items))
    }

    /// The value read, if nothing follows it.
    pub fn finished<T>(&self, v: T) -> Result<T, usize> {
        if self.at == self.bytes.len() {
            Ok(v)
        } else {
            Err(self.at)
        }
    }
}

/// An integer of an `i128`, an `Int`.
fn int_of_i128(n: i128) -> Int {
    match i64::try_from(n) {
        Ok(v) => crate::i64_to_int(v),
        Err(_) => {
            let m = n.unsigned_abs();
            let limbs = [m as u64, (m >> 64) as u64];
            let k = if limbs[1] == 0 { 1 } else { 2 };
            Int::bignum(n < 0, &limbs[..k])
        }
    }
}

/// `(bytes->data T b)` (kfx's call): `b` decoded by `decode`, kfx's decoder
/// of `T`, after the header (`FXD`, the version, `T`'s shape's fingerprint,
/// the description's): `(data V)`, or `(bad K)`, `K` the first byte found
/// wrong.
pub fn bytes_to_data<T: crate::Trace + 'static>(
    desc: Value,
    b: crate::BytesAt<'_>,
    decode: impl Fn(&mut Reader) -> Result<T, usize>,
) -> Sum {
    let bytes = crate::world::to_vec(b);
    let plan = Plan::cached(desc);
    let bad = |k: usize| crate::sum_of(crate::tag_lit!("bad"), crate::i64_to_int(k as i64));
    if bytes.len() < HEADER || &bytes[..3] != MAGIC || bytes[3] != VERSION {
        return bad(0);
    }
    if bytes[4..HEADER] != plan.fingerprint.to_le_bytes() {
        return bad(4);
    }
    let mut r = Reader {
        bytes: &bytes,
        at: HEADER,
        parts: Vec::new(),
        replaying: 0,
    };
    match decode(&mut r).and_then(|v| r.finished(v)) {
        Ok(v) => crate::sum_of(crate::tag_lit!("data"), v),
        Err(k) => bad(k),
    }
}

#[cfg(test)]
mod tests {
    use crate::{heap_cons, i64_to_int, nil};

    /// Fixpt's example (`fx26.md`, "Data as bytes"): `(list 1 -2)` at
    /// `(listof int acyclic)` is these 19 bytes, its shape's fingerprint
    /// among them.
    #[test]
    fn fixpts_example_byte_for_byte() {
        let desc = crate::quoted!(r##"(9 0 (7 11 (10 0)))"##);
        let xs = heap_cons(i64_to_int(1), heap_cons(i64_to_int(-2), nil()));
        let bytes = super::encode(&super::Plan::of(desc), crate::Trace::store(xs)).expect("bytes");
        assert_eq!(
            bytes,
            vec![
                b'F', b'X', b'D', 0x01, 0x2f, 0xfb, 0x6a, 0x4c, 0xaf, 0x84, 0xc6, 0x50, 0x0f, 0x01,
                0x01, 0x0f, 0x01, 0x7e, 0x09
            ]
        );
    }

    /// A long list of strings read back with collections, minor and full,
    /// while it is read (C685: its items were a `Vec`, which no root sees,
    /// and a collection moved them; kc's 773 KB `checks` read so failed).
    #[test]
    fn a_list_read_across_collections() {
        use super::Reader;
        let strs = crate::quoted!(r##"(9 0 (7 2 (10 0)))"##);
        let xs = (0..400).rev().fold(nil(), |acc, i| {
            heap_cons(crate::leak_string(format!("s{i}")), acc)
        });
        let enc = super::encode(&super::Plan::of(strs), crate::Trace::store(xs)).expect("bytes");
        let n = std::cell::Cell::new(0);
        let got = super::bytes_to_data(strs, bytes_of(&enc), |r: &mut Reader| {
            r.list(&|r: &mut Reader| {
                n.set(n.get() + 1);
                if n.get() % 50 == 0 {
                    crate::obj::collect::collect_minor();
                    kayak_heap::collect::collect();
                }
                r.string()
            })
        });
        let want: Vec<String> = (0..400).map(|i| format!("\"s{i}\"")).collect();
        assert_eq!(
            shown_as::<crate::List<crate::Str>>(got),
            format!("(data ({}))", want.join(" "))
        );
    }

    /// A decoding's answer: `(data V)`, `V` shown at its type `T`, or
    /// `(bad K)`.
    fn shown_as<T: crate::Trace + crate::Show + 'static>(v: crate::Sum) -> String {
        let tag = crate::sum_name(v);
        let mut s = format!("({tag} ");
        if tag == "data" {
            crate::Show::show(&crate::sum_payload::<T>(v), &mut s);
        } else {
            crate::Show::show(&crate::sum_payload::<crate::Int>(v), &mut s);
        }
        s.push(')');
        s
    }

    fn bytes_of(v: &[u8]) -> crate::Bytes {
        crate::world::bytes_of(v.to_vec())
    }

    /// Fixpt's example read back; a list of strings, one repeated (a
    /// reference); a bignum past `i128`; and the first byte found wrong of a
    /// range, a cut, a magic.
    #[test]
    fn round_trips_and_refusals() {
        use super::{Kind, Reader};
        let ints = crate::quoted!(r##"(9 0 (7 11 (10 0)))"##);
        let b = bytes_of(&[
            b'F', b'X', b'D', 1, 0x2f, 0xfb, 0x6a, 0x4c, 0xaf, 0x84, 0xc6, 0x50, 0x0f, 0x01, 0x01,
            0x0f, 0x01, 0x7e, 0x09,
        ]);
        let got = super::bytes_to_data(ints, b, |r: &mut Reader| {
            r.list(&|r: &mut Reader| r.int(Kind::Int))
        });
        assert_eq!(shown_as::<crate::List<crate::Int>>(got), "(data (1 -2))");

        let strs = crate::quoted!(r##"(9 0 (7 2 (10 0)))"##);
        let s = |t: &str| crate::leak_string(t.to_string());
        let xs = heap_cons(s("ab"), heap_cons(s("cd"), heap_cons(s("ab"), nil())));
        let enc = super::encode(&super::Plan::of(strs), crate::Trace::store(xs)).expect("bytes");
        // The second "ab" a reference to part 1 (the first pair is part 0).
        assert!(enc.windows(2).any(|w| w == [super::T_REF, 1]));
        let got = super::bytes_to_data(strs, bytes_of(&enc), |r: &mut Reader| {
            r.list(&|r: &mut Reader| r.string())
        });
        assert_eq!(
            shown_as::<crate::List<crate::Str>>(got),
            "(data (\"ab\" \"cd\" \"ab\"))"
        );

        let big = crate::int::_star(
            i64_to_int(i64::MAX),
            crate::int::_star(i64_to_int(i64::MAX), i64_to_int(-3)),
        );
        let one = crate::quoted!(r##"11"##);
        let enc = super::encode(&super::Plan::of(one), crate::Trace::store(big)).expect("bytes");
        let got = super::bytes_to_data(one, bytes_of(&enc), |r: &mut Reader| r.int(Kind::Int));
        let mut want = String::from("(data ");
        crate::Show::show(&big, &mut want);
        want.push(')');
        assert_eq!(shown_as::<crate::Int>(got), want);

        // 300 where a `u8` is wanted: bad at its tag, 12.
        let u8s = crate::quoted!(r##"13"##);
        let enc = super::encode(&super::Plan::of(one), crate::Trace::store(i64_to_int(300)))
            .expect("bytes");
        let mut enc_u8 = enc.clone();
        enc_u8[4..12].copy_from_slice(&super::Plan::of(u8s).fingerprint.to_le_bytes());
        let got = super::bytes_to_data(u8s, bytes_of(&enc_u8), |r: &mut Reader| r.int(Kind::U8));
        assert_eq!(shown_as::<crate::Int>(got), "(bad 12)");
        // Cut short: bad where the bytes end.
        let ints_enc = super::encode(
            &super::Plan::of(ints),
            crate::Trace::store(heap_cons(i64_to_int(5), nil())),
        )
        .expect("bytes");
        let cut = &ints_enc[..ints_enc.len() - 1];
        let got = super::bytes_to_data(ints, bytes_of(cut), |r: &mut Reader| {
            r.list(&|r: &mut Reader| r.int(Kind::Int))
        });
        assert_eq!(
            shown_as::<crate::List<crate::Int>>(got),
            format!("(bad {})", cut.len())
        );
        let mut magic = ints_enc.clone();
        magic[0] = b'G';
        let got = super::bytes_to_data(ints, bytes_of(&magic), |r: &mut Reader| {
            r.list(&|r: &mut Reader| r.int(Kind::Int))
        });
        assert_eq!(shown_as::<crate::List<crate::Int>>(got), "(bad 0)");
    }
}

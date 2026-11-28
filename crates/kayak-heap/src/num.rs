//! Integers past a fixnum, as arithmetic over a sign and a magnitude (C570;
//! one-runtime step 4): kayak-rt's `int.rs` moved here, over no runtime's
//! values, so that kc's native code (kcrt-core) and kayak-rt compute one
//! way. A runtime reads its bignum's object (Fixpt's kind 6, its suffix
//! `[negative?, limb count, limbs…]`, 64-bit limbs, the least first) into a
//! [`Wide`] (`of_limbs`), and makes its result one again: a fixnum if it
//! fits ([`Wide::to_i64`], then its own 61 bits), else the object of
//! [`Wide::limbs`].
//!
//! The operations mean what FX-26's mean: `quotient` truncates toward zero,
//! the remainder has the dividend's sign; bitwise operations are on two's
//! complement of any size.

use kayak_layout as layout;
use std::cmp::Ordering;

/// A bignum's object, of `n` limbs, as Fixpt's runtime writes one
/// (`fixpt-runtime`'s `write_bignum`): a header of kind 6, no fields, its
/// suffix `[negative?, limb count, limbs…]`, the two first fixnums (C572;
/// kayak-rt wrote them raw before), the limbs raw bits; frozen.
#[inline]
pub const fn bignum_header(n: usize) -> u64 {
    layout::tag("header")
        | layout::H_KIND.put(0, layout::kind("bignum") as u64)
        | layout::H_FIELDS_FROZEN.put(0, 1)
        | layout::H_SUFFIX_FROZEN.put(0, 1)
        | layout::H_BYTES.put(0, 8 * (2 + n as u64))
}

/// The words of a bignum's object, header first; the value is its suffix's
/// address (the second word's), tagged as an object.
pub fn bignum_words(w: &Wide) -> Vec<u64> {
    let limbs = w.limbs();
    let mut ws = Vec::with_capacity(3 + limbs.len());
    ws.push(bignum_header(limbs.len()));
    ws.push((w.negative as u64) << 3);
    ws.push((limbs.len() as u64) << 3);
    ws.extend_from_slice(&limbs);
    ws
}

/// A bignum's limb count, of its suffix's second word.
#[inline]
pub const fn bignum_count(count_word: u64) -> usize {
    (count_word >> 3) as usize
}

/// The integer a bignum's suffix (`[negative?, count, limbs…]`) is.
pub fn of_suffix(suffix: &[u64]) -> Wide {
    Wide::of_limbs(suffix[0] != 0, &suffix[2..2 + bignum_count(suffix[1])])
}

/// A signed magnitude: base 2^32, least significant first, no zero at the
/// top (`trimmed`); zero is the empty magnitude, never negative.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wide {
    pub negative: bool,
    pub magnitude: Vec<u32>,
}

impl Wide {
    /// An `i64`'s.
    pub fn of_i64(v: i64) -> Wide {
        let m = v.unsigned_abs();
        Wide::made(v < 0, vec![m as u32, (m >> 32) as u32])
    }

    /// A bignum's: its sign and its 64-bit limbs, the least first.
    pub fn of_limbs(negative: bool, limbs: &[u64]) -> Wide {
        let magnitude = limbs
            .iter()
            .flat_map(|l| [*l as u32, (*l >> 32) as u32])
            .collect();
        Wide::made(negative, magnitude)
    }

    /// Trimmed, and zero not negative.
    fn made(negative: bool, mut magnitude: Vec<u32>) -> Wide {
        trim(&mut magnitude);
        Wide {
            negative: negative && !magnitude.is_empty(),
            magnitude,
        }
    }

    /// It as an `i64`, if it is one.
    pub fn to_i64(&self) -> Option<i64> {
        if self.magnitude.len() > 2 {
            return None;
        }
        let m = self.magnitude.first().copied().unwrap_or(0) as u64
            | (self.magnitude.get(1).copied().unwrap_or(0) as u64) << 32;
        if !self.negative && m <= i64::MAX as u64 {
            Some(m as i64)
        } else if self.negative && m <= 1u64 << 63 {
            Some((m as i64).wrapping_neg())
        } else {
            None
        }
    }

    /// It as a fixnum's value, if it fits one's 61 bits.
    pub fn to_fixnum(&self) -> Option<i64> {
        self.to_i64()
            .filter(|v| (layout::value::FIXNUM_MIN..=layout::value::FIXNUM_MAX).contains(v))
    }

    /// Its 64-bit limbs, the least first, as a bignum's suffix holds them.
    pub fn limbs(&self) -> Vec<u64> {
        self.magnitude
            .chunks(2)
            .map(|c| c[0] as u64 | (c.get(1).copied().unwrap_or(0) as u64) << 32)
            .collect()
    }

    /// -1, 0 or 1.
    pub fn sign(&self) -> i32 {
        if self.magnitude.is_empty() {
            0
        } else if self.negative {
            -1
        } else {
            1
        }
    }

    pub fn negated(&self) -> Wide {
        Wide::made(!self.negative, self.magnitude.clone())
    }

    pub fn add(&self, b: &Wide) -> Wide {
        if self.negative == b.negative {
            return Wide::made(self.negative, add_magnitudes(&self.magnitude, &b.magnitude));
        }
        match compare_magnitudes(&self.magnitude, &b.magnitude) {
            Ordering::Less => Wide::made(b.negative, sub_magnitudes(&b.magnitude, &self.magnitude)),
            _ => Wide::made(self.negative, sub_magnitudes(&self.magnitude, &b.magnitude)),
        }
    }

    pub fn sub(&self, b: &Wide) -> Wide {
        self.add(&b.negated())
    }

    pub fn mul(&self, b: &Wide) -> Wide {
        Wide::made(
            self.negative != b.negative,
            mul_magnitudes(&self.magnitude, &b.magnitude),
        )
    }

    /// Quotient, truncated toward zero, and remainder, of the dividend's
    /// sign; none of a divisor of zero.
    pub fn divide(&self, b: &Wide) -> Option<(Wide, Wide)> {
        if b.magnitude.is_empty() {
            return None;
        }
        let (q, r) = divide_magnitudes(&self.magnitude, &b.magnitude);
        Some((
            Wide::made(self.negative != b.negative, q),
            Wide::made(self.negative, r),
        ))
    }

    pub fn compare(&self, b: &Wide) -> Ordering {
        match (self.negative, b.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => compare_magnitudes(&self.magnitude, &b.magnitude),
            (true, true) => compare_magnitudes(&b.magnitude, &self.magnitude),
        }
    }

    /// Its decimal text, `-` first if it is negative.
    pub fn decimal(&self) -> String {
        if let Some(v) = self.to_i64() {
            return v.to_string();
        }
        // Nine decimal digits at a time, least significant first.
        let mut m = self.magnitude.clone();
        let mut chunks = Vec::new();
        while !m.is_empty() {
            let (q, r) = divide_magnitudes(&m, &[1_000_000_000]);
            chunks.push(r.first().copied().unwrap_or(0));
            m = q;
        }
        let mut s = String::new();
        if self.negative {
            s.push('-');
        }
        s.push_str(&chunks.last().copied().unwrap_or(0).to_string());
        for c in chunks.iter().rev().skip(1) {
            s.push_str(&format!("{c:09}"));
        }
        s
    }

    /// Of decimal digits, `-` first if it is negative.
    pub fn of_decimal(s: &str) -> Wide {
        let (negative, digits) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s),
        };
        let ten = Wide::of_i64(10);
        let n = digits.bytes().fold(Wide::of_i64(0), |n, d| {
            n.mul(&ten).add(&Wide::of_i64(i64::from(d - b'0')))
        });
        if negative { n.negated() } else { n }
    }

    /// The low 64 bits, two's complement, as FX-26's `int->i64` wraps.
    pub fn wrapped_i64(&self) -> i64 {
        let low = self.limbs().first().copied().unwrap_or(0);
        if self.negative {
            low.wrapping_neg() as i64
        } else {
            low as i64
        }
    }

    /// `f` of each 32 bits of the two's complements.
    pub fn bitwise(&self, b: &Wide, f: impl Fn(u32, u32) -> u32) -> Wide {
        let len = self.magnitude.len().max(b.magnitude.len()) + 1;
        let (tx, ty) = (twos(self, len), twos(b, len));
        from_twos(tx.iter().zip(&ty).map(|(p, q)| f(*p, *q)).collect())
    }

    /// Left by `k` bits.
    pub fn shifted_left(&self, k: usize) -> Wide {
        Wide::made(self.negative, shifted_left(&self.magnitude, k))
    }

    /// Right by `n` bits, the floor.
    pub fn shifted_right(&self, n: usize) -> Wide {
        if !self.negative {
            return Wide::made(false, shifted_right(&self.magnitude, n));
        }
        // The floor of a negative: -((|a| - 1) >> n) - 1.
        let less = sub_magnitudes(&self.magnitude, &[1]);
        Wide::made(true, add_magnitudes(&shifted_right(&less, n), &[1]))
    }
}

fn trim(m: &mut Vec<u32>) {
    while m.last() == Some(&0) {
        m.pop();
    }
}

fn compare_magnitudes(a: &[u32], b: &[u32]) -> Ordering {
    a.len()
        .cmp(&b.len())
        .then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

fn add_magnitudes(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len().max(b.len()) + 1);
    let mut carry = 0u64;
    for i in 0..a.len().max(b.len()) {
        let s =
            a.get(i).copied().unwrap_or(0) as u64 + b.get(i).copied().unwrap_or(0) as u64 + carry;
        out.push(s as u32);
        carry = s >> 32;
    }
    if carry != 0 {
        out.push(carry as u32);
    }
    out
}

/// `a - b`, for `a` at least `b`.
fn sub_magnitudes(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for (i, &x) in a.iter().enumerate() {
        let mut d = x as i64 - b.get(i).copied().unwrap_or(0) as i64 - borrow;
        borrow = 0;
        if d < 0 {
            d += 1 << 32;
            borrow = 1;
        }
        out.push(d as u32);
    }
    trim(&mut out);
    out
}

fn mul_magnitudes(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = vec![0u32; a.len() + b.len()];
    for (i, &x) in a.iter().enumerate() {
        let mut carry = 0u64;
        for (j, &y) in b.iter().enumerate() {
            let t = out[i + j] as u64 + x as u64 * y as u64 + carry;
            out[i + j] = t as u32;
            carry = t >> 32;
        }
        let mut k = i + b.len();
        while carry != 0 {
            let t = out[k] as u64 + carry;
            out[k] = t as u32;
            carry = t >> 32;
            k += 1;
        }
    }
    trim(&mut out);
    out
}

/// Quotient and remainder of magnitudes, `b` not zero: long division, a
/// bit at a time, which is slow for big divisors and simple to trust.
fn divide_magnitudes(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if b.len() == 1 {
        let d = b[0] as u64;
        let mut q = vec![0u32; a.len()];
        let mut r = 0u64;
        for i in (0..a.len()).rev() {
            let cur = (r << 32) | a[i] as u64;
            q[i] = (cur / d) as u32;
            r = cur % d;
        }
        trim(&mut q);
        let mut rem = vec![r as u32];
        trim(&mut rem);
        return (q, rem);
    }
    // A power of two (the engine's limbs are taken by 2^32): a shift and
    // the bits below it.
    if b[..b.len() - 1].iter().all(|x| *x == 0) && b[b.len() - 1].is_power_of_two() {
        let k = (b.len() - 1) * 32 + b[b.len() - 1].trailing_zeros() as usize;
        let mut q = shifted_right(a, k);
        trim(&mut q);
        let mut r: Vec<u32> = a.iter().take(k.div_ceil(32)).copied().collect();
        if !k.is_multiple_of(32) && r.len() == k.div_ceil(32) {
            let last = r.len() - 1;
            r[last] &= (1u32 << (k % 32)) - 1;
        }
        trim(&mut r);
        return (q, r);
    }
    let mut q = vec![0u32; a.len()];
    let mut r: Vec<u32> = Vec::new();
    for i in (0..a.len() * 32).rev() {
        // r = r * 2 + bit i of a
        let bit = (a[i / 32] >> (i % 32)) & 1;
        let mut carry = bit;
        for limb in r.iter_mut() {
            let next = *limb >> 31;
            *limb = (*limb << 1) | carry;
            carry = next;
        }
        if carry != 0 {
            r.push(carry);
        }
        if compare_magnitudes(&r, b) != Ordering::Less {
            sub_in_place(&mut r, b);
            q[i / 32] |= 1 << (i % 32);
        }
    }
    trim(&mut q);
    trim(&mut r);
    (q, r)
}

/// `r - b`, into `r`, for `r >= b`, with no zero left at the top.
fn sub_in_place(r: &mut Vec<u32>, b: &[u32]) {
    let mut borrow = 0i64;
    for (i, x) in r.iter_mut().enumerate() {
        let d = *x as i64 - b.get(i).copied().unwrap_or(0) as i64 - borrow;
        (*x, borrow) = if d < 0 {
            ((d + (1 << 32)) as u32, 1)
        } else {
            (d as u32, 0)
        };
    }
    trim(r);
}

/// `w`, two's complement, in `len` 32-bit words, the low first.
fn twos(w: &Wide, len: usize) -> Vec<u32> {
    let mut m = w.magnitude.clone();
    m.resize(len, 0);
    if w.negative {
        let mut carry = 1u64;
        for x in m.iter_mut() {
            let v = (!*x) as u64 + carry;
            *x = v as u32;
            carry = v >> 32;
        }
    }
    m
}

/// The integer whose two's complement `m` is, its top bit its sign.
fn from_twos(mut m: Vec<u32>) -> Wide {
    let negative = m.last().is_some_and(|x| x >> 31 == 1);
    if negative {
        let mut carry = 1u64;
        for x in m.iter_mut() {
            let v = (!*x) as u64 + carry;
            *x = v as u32;
            carry = v >> 32;
        }
    }
    Wide::made(negative, m)
}

fn shifted_left(m: &[u32], k: usize) -> Vec<u32> {
    let (words, bits) = (k / 32, k % 32);
    let mut out = vec![0u32; words];
    let mut carry = 0u32;
    for &x in m {
        out.push(if bits == 0 { x } else { (x << bits) | carry });
        carry = if bits == 0 { 0 } else { x >> (32 - bits) };
    }
    out.push(carry);
    out
}

fn shifted_right(m: &[u32], k: usize) -> Vec<u32> {
    let (words, bits) = (k / 32, k % 32);
    if words >= m.len() {
        return Vec::new();
    }
    let rest = &m[words..];
    (0..rest.len())
        .map(|i| {
            let lo = rest[i] >> bits;
            let hi = if bits == 0 {
                0
            } else {
                rest.get(i + 1).map_or(0, |x| x << (32 - bits))
            };
            lo | hi
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bit at a time division, as it was before the fast paths.
    fn divided_slowly(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
        let mut q = vec![0u32; a.len()];
        let mut r: Vec<u32> = Vec::new();
        for i in (0..a.len() * 32).rev() {
            r.insert(0, 0);
            r = shifted_right(&r, 31);
            trim(&mut r);
            if (a[i / 32] >> (i % 32)) & 1 == 1 {
                r = add_magnitudes(&r, &[1]);
            }
            if compare_magnitudes(&r, b) != Ordering::Less {
                r = sub_magnitudes(&r, b);
                q[i / 32] |= 1 << (i % 32);
            }
        }
        trim(&mut q);
        trim(&mut r);
        (q, r)
    }

    #[test]
    fn division_by_powers_of_two_and_by_many_limbs_as_by_bits() {
        let a: Vec<u32> = (1..40u32).map(|i| i.wrapping_mul(2654435761)).collect();
        let mut divisors: Vec<Vec<u32>> =
            vec![vec![0, 1], vec![0, 0, 8], vec![1 << 31], vec![0, 1 << 31]];
        divisors.push(vec![7, 9]);
        divisors.push(vec![0xffff_ffff, 0xffff_ffff, 3]);
        divisors.push(a[..20].to_vec());
        for b in &divisors {
            assert_eq!(divide_magnitudes(&a, b), divided_slowly(&a, b), "by {b:?}");
        }
    }

    #[test]
    fn limbs_and_back() {
        let w = Wide::of_decimal("-36893488147419103233");
        assert_eq!(w.limbs(), vec![1, 2]);
        assert_eq!(Wide::of_limbs(true, &w.limbs()), w);
        assert_eq!(w.decimal(), "-36893488147419103233");
        assert_eq!(Wide::of_i64(i64::MIN).to_i64(), Some(i64::MIN));
        assert_eq!(Wide::of_i64(0), Wide::of_limbs(true, &[0]));
        // Fixpt's object: its sign and count fixnums, its limbs raw.
        let ws = bignum_words(&w);
        assert_eq!(layout::H_BYTES.get(ws[0]), 8 * 4);
        assert_eq!(&ws[1..3], &[8, 16]);
        assert_eq!(of_suffix(&ws[1..]), w);
        assert_eq!(
            Wide::of_i64(layout::value::FIXNUM_MAX + 1).to_fixnum(),
            None
        );
    }
}

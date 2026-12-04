//! `int`: FX-26's integer, which has no bound (`CLAUDES_CHOICES.md`, C15).
//!
//! A value that fits a fixnum is one; one that does not is Fixpt's bignum
//! (kind 6: a sign and 64-bit limbs), its arithmetic kayak-heap's
//! (`kayak_heap::num`, C570, kcrt-core's too). Every result that fits is
//! made a fixnum, so that each value has one representation and the common
//! case stays cheap.
//!
//! The operations mean what FX-26's mean: `quotient` truncates toward zero,
//! `remainder` has the dividend's sign and `modulo` the divisor's; division
//! by zero is an error; `int->i64` keeps the low 64 bits, two's complement.

use crate::{Str, leak_string};
use std::cmp::Ordering;

pub use crate::obj::{BigAt, FIXNUM_MAX, FIXNUM_MIN, Int, IntView};

/// A literal: KFX's literals are those of an `i64`.
#[inline]
pub fn int_lit(n: i64) -> Int {
    Int::of_i64(n)
}

// The arithmetic past a fixnum is kayak-heap's (`kayak_heap::num`, C570),
// kcrt-core's too: here an `Int` read into its `Wide` and made of one.
use kayak_heap::num::Wide;

fn wide(n: Int) -> Wide {
    match n.view() {
        IntView::Small(v) => Wide::of_i64(v),
        IntView::Big(b) => Wide::of_limbs(b.negative(), b.limbs()),
    }
}

/// A `Wide` as an `Int`: a fixnum if it fits 61 bits (by `of_i64`), else a
/// bignum.
fn int(w: Wide) -> Int {
    match w.to_i64() {
        Some(v) => Int::of_i64(v),
        None => Int::bignum(w.negative, &w.limbs()),
    }
}

#[inline]
pub fn _plus(a: Int, b: Int) -> Int {
    if let (Some(x), Some(y)) = (a.small(), b.small())
        && let Some(s) = x.checked_add(y)
    {
        return Int::of_i64(s);
    }
    added(a, b)
}

#[inline]
pub fn _minus(a: Int, b: Int) -> Int {
    if let (Some(x), Some(y)) = (a.small(), b.small())
        && let Some(s) = x.checked_sub(y)
    {
        return Int::of_i64(s);
    }
    subtracted(a, b)
}

#[inline]
pub fn _star(a: Int, b: Int) -> Int {
    if let (Some(x), Some(y)) = (a.small(), b.small())
        && let Some(s) = x.checked_mul(y)
    {
        return Int::of_i64(s);
    }
    multiplied(a, b)
}

/// Quotient, truncated toward zero, and remainder, of the dividend's sign.
/// A divisor of zero fails in Fixpt's words, `division by zero` (C403;
/// `name` was said before them).
fn divide(a: Int, b: Int, _name: &str) -> (Int, Int) {
    if let (Some(x), Some(y)) = (a.small(), b.small()) {
        if y == 0 {
            crate::error(leak_string("division by zero".to_string()));
        }
        if let (Some(q), Some(r)) = (x.checked_div(y), x.checked_rem(y)) {
            return (Int::of_i64(q), Int::of_i64(r));
        }
    }
    match wide(a).divide(&wide(b)) {
        Some((q, r)) => (int(q), int(r)),
        None => crate::error(leak_string("division by zero".to_string())),
    }
}

#[inline]
pub fn quotient(a: Int, b: Int) -> Int {
    divide(a, b, "quotient").0
}

#[inline]
pub fn remainder(a: Int, b: Int) -> Int {
    divide(a, b, "remainder").1
}

/// The remainder of the divisor's sign.
#[inline]
pub fn modulo(a: Int, b: Int) -> Int {
    let r = remainder(a, b);
    if sign(r) != 0 && sign(r) != sign(b) {
        _plus(r, b)
    } else {
        r
    }
}

fn sign(n: Int) -> i32 {
    match n.view() {
        IntView::Small(v) => v.signum() as i32,
        IntView::Big(b) => {
            if b.negative() {
                -1
            } else {
                1
            }
        }
    }
}

fn compare(a: Int, b: Int) -> Ordering {
    if let (Some(x), Some(y)) = (a.small(), b.small()) {
        return x.cmp(&y);
    }
    compared(a, b)
}

#[inline]
pub fn _eq(a: Int, b: Int) -> bool {
    compare(a, b) == Ordering::Equal
}

#[inline]
pub fn _lt(a: Int, b: Int) -> bool {
    compare(a, b) == Ordering::Less
}

#[inline]
pub fn _gt(a: Int, b: Int) -> bool {
    compare(a, b) == Ordering::Greater
}

#[inline]
pub fn _lt_eq(a: Int, b: Int) -> bool {
    compare(a, b) != Ordering::Greater
}

#[inline]
pub fn _gt_eq(a: Int, b: Int) -> bool {
    compare(a, b) != Ordering::Less
}

pub fn int_to_string(n: Int) -> Str {
    match n.view() {
        IntView::Small(v) => leak_string(v.to_string()),
        IntView::Big(_) => leak_string(wide(n).decimal()),
    }
}

/// The low 64 bits, two's complement, as FX-26's `int->i64` wraps.
#[inline]
pub fn int_to_i64(n: Int) -> i64 {
    match n.small() {
        Some(v) => v,
        None => wrapped(n),
    }
}

// Each operation's bignum arm out of line and cold (C570), so that its
// fixnum path stays small enough to inline: `int_to_i64`'s, a `Wide`
// made in it, was not inlined, and the engine's `bench/loop.fx` 7% slower.

#[cold]
#[inline(never)]
fn wrapped(n: Int) -> i64 {
    wide(n).wrapped_i64()
}

#[cold]
#[inline(never)]
fn added(a: Int, b: Int) -> Int {
    int(wide(a).add(&wide(b)))
}

#[cold]
#[inline(never)]
fn subtracted(a: Int, b: Int) -> Int {
    int(wide(a).sub(&wide(b)))
}

#[cold]
#[inline(never)]
fn multiplied(a: Int, b: Int) -> Int {
    int(wide(a).mul(&wide(b)))
}

#[cold]
#[inline(never)]
fn compared(a: Int, b: Int) -> Ordering {
    wide(a).compare(&wide(b))
}

#[inline]
pub fn i64_to_int(n: i64) -> Int {
    Int::of_i64(n)
}

/// An `int` as an `i128`, if it is one of `i64`'s range or `u64`'s
/// (all the multi-byte writes take, C674); else none.
pub fn int_to_i128(n: Int) -> Option<i128> {
    match n.view() {
        IntView::Small(v) => Some(v as i128),
        IntView::Big(b) => match (b.negative(), b.limbs()) {
            (false, [m]) => Some(*m as i128),
            (true, [m]) if *m <= 1 << 63 => Some(-(*m as i128)),
            _ => None,
        },
    }
}

#[inline]
pub fn zero_p(n: Int) -> bool {
    n.small() == Some(0)
}

#[inline]
pub fn max(a: Int, b: Int) -> Int {
    if _lt(a, b) { b } else { a }
}

#[inline]
pub fn min(a: Int, b: Int) -> Int {
    if _lt(b, a) { b } else { a }
}

/// An integer literal past an `i64`, from its decimal digits, `-` first if
/// it is negative.
#[inline]
pub fn int_text(s: &str) -> Int {
    int(Wide::of_decimal(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(n: Int) -> String {
        int_to_string(n).text().to_owned()
    }

    fn power(b: i64, e: u32) -> Int {
        (0..e).fold(int_lit(1), |acc, _| _star(acc, int_lit(b)))
    }

    #[test]
    fn a_fixnum_to_61_bits_and_one_word() {
        assert_eq!(std::mem::size_of::<Int>(), 8);
        assert_eq!(int_lit(FIXNUM_MAX).small(), Some(FIXNUM_MAX));
        assert_eq!(int_lit(FIXNUM_MIN).small(), Some(FIXNUM_MIN));
        assert_eq!(int_lit(-5).word(), (-5i64 << 3) as usize);
        // Past 61 bits a bignum, and back a fixnum: one representation each.
        let past = _plus(int_lit(FIXNUM_MAX), int_lit(1));
        assert_eq!(past.small(), None);
        assert_eq!(past.word() & 0b111, 0b100);
        assert_eq!(show(past), "1152921504606846976");
        assert_eq!(_minus(past, int_lit(1)).small(), Some(FIXNUM_MAX));
        assert!(_eq(past, _plus(int_lit(FIXNUM_MAX), int_lit(1))));
        let below = _minus(int_lit(FIXNUM_MIN), int_lit(1));
        assert_eq!(below.small(), None);
        assert_eq!(int_to_i64(below), FIXNUM_MIN - 1);
        assert_eq!(int_lit(i64::MIN).small(), None);
        assert_eq!(show(int_lit(i64::MIN)), "-9223372036854775808");
        // Its object Fixpt's: kind 6, its suffix [negative?, count, limbs].
        if let IntView::Big(b) = below.view() {
            assert!(b.negative());
            assert_eq!(b.limbs(), &[(FIXNUM_MIN - 1).unsigned_abs()]);
        } else {
            panic!("a bignum");
        }
    }

    #[test]
    fn grows_past_an_i64_and_back() {
        let big = _plus(int_lit(i64::MAX), int_lit(1));
        assert_eq!(show(big), "9223372036854775808");
        assert_eq!(int_to_i64(_minus(big, int_lit(1))), i64::MAX);
        assert_eq!(_minus(big, int_lit(1)).small(), None);
        assert_eq!(
            show(_minus(int_lit(i64::MIN), int_lit(1))),
            "-9223372036854775809"
        );
        assert_eq!(show(power(2, 100)), "1267650600228229401496703205376");
        assert_eq!(show(power(-3, 41)), "-36472996377170786403");
    }

    #[test]
    fn divides_as_fx26_does() {
        let n = power(10, 30);
        let d = _plus(power(2, 70), int_lit(12345));
        let (q, r) = (quotient(n, d), remainder(n, d));
        assert!(_eq(_plus(_star(q, d), r), n));
        assert!(_lt(r, d));
        assert_eq!(show(quotient(int_lit(-7), int_lit(2))), "-3");
        assert_eq!(show(remainder(int_lit(-7), int_lit(2))), "-1");
        assert_eq!(show(modulo(int_lit(-7), int_lit(2))), "1");
        assert_eq!(show(modulo(int_lit(7), int_lit(-2))), "-1");
        let neg = _star(n, int_lit(-1));
        assert_eq!(
            show(remainder(neg, int_lit(7))),
            show(_star(remainder(n, int_lit(7)), int_lit(-1)))
        );
    }

    #[test]
    fn wraps_to_an_i64() {
        assert_eq!(int_to_i64(_plus(power(2, 64), int_lit(5))), 5);
        assert_eq!(int_to_i64(power(2, 63)), i64::MIN);
        assert_eq!(int_to_i64(_star(power(2, 64), int_lit(-1))), 0);
    }
}

// Bitwise operations, as FX-26's: on two's complement, of any size.

fn bitwise(a: Int, b: Int, f: impl Fn(u32, u32) -> u32) -> Int {
    if let (Some(x), Some(y)) = (a.small(), b.small()) {
        return Int::of_i64(
            f(x as u32, y as u32) as i64 & 0xffff_ffff
                | ((f((x >> 32) as u32, (y >> 32) as u32) as i64) << 32),
        );
    }
    int(wide(a).bitwise(&wide(b), f))
}

pub fn bitwise_and(a: Int, b: Int) -> Int {
    bitwise(a, b, |p, q| p & q)
}

pub fn bitwise_ior(a: Int, b: Int) -> Int {
    bitwise(a, b, |p, q| p | q)
}

pub fn bitwise_xor(a: Int, b: Int) -> Int {
    bitwise(a, b, |p, q| p ^ q)
}

pub fn bitwise_not(a: Int) -> Int {
    _minus(int_lit(-1), a)
}

/// Left by a positive count, right (the floor) by a negative one; a count
/// past 2^24 is too large unless `a` is 0, and a count past an `i64`,
/// right, leaves the sign alone.
pub fn arithmetic_shift(a: Int, k: Int) -> Int {
    let zero = sign(a) == 0;
    let k = match k.view() {
        IntView::Small(k) => k,
        IntView::Big(b) if b.negative() => {
            return if sign(a) < 0 { int_lit(-1) } else { int_lit(0) };
        }
        IntView::Big(_) if zero => return int_lit(0),
        IntView::Big(_) => crate::fail("arithmetic-shift: the count is too large"),
    };
    if zero {
        return int_lit(0);
    }
    if k > 1 << 24 {
        crate::fail("arithmetic-shift: the count is too large")
    }
    if k >= 0 {
        int(wide(a).shifted_left(k as usize))
    } else {
        int(wide(a).shifted_right(k.unsigned_abs().min(1 << 32) as usize))
    }
}

#[cfg(test)]
mod bitwise_tests {
    use super::*;

    fn n(s: &str) -> Int {
        int_text(s)
    }

    fn text(i: Int) -> String {
        int_to_string(i).text().to_string()
    }

    #[test]
    fn as_scheme_does() {
        assert_eq!(text(bitwise_and(int_lit(12), int_lit(10))), "8");
        assert_eq!(text(bitwise_ior(int_lit(-12), int_lit(10))), "-2");
        assert_eq!(text(bitwise_xor(int_lit(-1), int_lit(5))), "-6");
        assert_eq!(text(bitwise_not(int_lit(0))), "-1");
        assert_eq!(
            text(bitwise_and(
                n("-36893488147419103232"),
                n("36893488147419103231")
            )),
            "0"
        );
        assert_eq!(
            text(bitwise_ior(n("36893488147419103232"), int_lit(1))),
            "36893488147419103233"
        );
        assert_eq!(
            text(arithmetic_shift(int_lit(1), int_lit(70))),
            "1180591620717411303424"
        );
        assert_eq!(text(arithmetic_shift(int_lit(-5), int_lit(-1))), "-3");
        assert_eq!(
            text(arithmetic_shift(n("-1180591620717411303424"), int_lit(-70))),
            "-1"
        );
        assert_eq!(
            text(arithmetic_shift(n("-1180591620717411303425"), int_lit(-70))),
            "-2"
        );
        assert_eq!(text(arithmetic_shift(int_lit(7), int_lit(-3))), "0");
        assert_eq!(
            text(arithmetic_shift(i64_to_int(i64::MIN), int_lit(1))),
            "-18446744073709551616"
        );
    }
}

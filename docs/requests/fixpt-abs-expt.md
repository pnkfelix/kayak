# A request to the Fixpt team: `abs` and `expt` in FX-26's standard environment

Status: asked 2026-11-28 by kayak (C574), on Fixpt a36fb655 (kayak's pin).
Not yet answered.

## What we'd like

Two `int` primitives in FX-26's standard environment (`standard.rs`), beside
`max`, `min`, the `bitwise-…` operations and `arithmetic-shift`:

```scheme
(abs n)     ; (subr pure (int) int): n's magnitude, a bignum's too
(expt b e)  ; (subr pure (int int) int): b to the power e, for e >= 0
```

They are what a program reaches for first and writes worst by hand: `abs`
as `(if (< n 0) (- 0 n) n)` at every use, and `expt` as a loop of `*`,
where the runtime could square as it goes. With bignums both are exact.
For `expt` of a negative exponent we'd expect a refusal at run time
("`expt`: the exponent is negative"), as FX-26 has no ratios. `(expt 0 0)`
would be 1, as R7RS has it.

## What happens now

```
$ cat p.fx
(list (abs -5) (expt 2 70))
$ fixpt --fx26-machine fx-cells-rsinterp eval p.fx
fixpt: p.fx:1:8: unbound variable `abs`
```

`expt` is unbound too. Both are Fixpt's Scheme runtime's
(`fixpt-runtime/src/prim.rs`), not FX-26's. kayak takes FX-26's primitives
from Fixpt first (KFX is a subset of FX-26), so it waits on this before
giving either to its compilers.

## What FX-26 has already, and we don't need

`string->number`, which we first thought to ask for too, is covered:
`(parse-number "-12" 10)` gives `(-12)`, `(parse-number "x" 10)` gives `()`,
and bignums parse (`(parse-number "18446744073709551616" 10)`); `parse-nat`
reads a natural in any radix, or -1.

## What kayak would do with them

kayak's two runtimes share one integer arithmetic since C570/C572
(`kayak_heap::num`), so each would be one function there: `abs` the sign
cleared, `expt` by squaring. kc's native code would give a fixnum's `abs`
in line (`negq`, its overflow, the least fixnum's, a bignum) and call the
shared routine for `expt`, as it does for the bit operations (C573).

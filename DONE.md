# Done

What [`TODO.md`](TODO.md) listed, once it was finished, under the same
section number. Tasks tried and abandoned are here too, each with a short
note on what was explored and why it was dropped. Sections are in number
order, and each says when it was done.

---

## 1. The plan, drafts 1 and 2 (the user, 2026-10-11)

The user's brief: a sublanguage of FX-26, KFX, each of whose constructs
maps trivially to something in Rust; a transpiler from KFX to Rust; the
transpiler written in KFX, its Rust generated from that source; and from
there, a self-hosted compiler for the broader FX-26.

Draft 1 planned broadly: a mapping for most of FX-26, eight milestones,
and a hand-written stage 0 in Rust. The user's direction replaced it:
*close the local loop as fast as possible*, the shortest path to KFX
source that transpiles to the Rust that builds it. Draft 2 is that path,
with everything else deferred.

Also from the user: Fixpt and coopt move fast on their own, so analysis
is done on clones, in `~/Dev/Rust/kayak-refs` (`CLAUDES_CHOICES.md`, C1).

**Abandoned: a hand-written stage 0.** Draft 1's `kfx0`, a transpiler
written in Rust, would have meant writing the transpiler twice. A probe
showed that Fixpt can run a KFX transpiler directly, since KFX is
FX-26, so stage 0 is Fixpt (C2).

## 2. The closed loop (2026-10-11)

- `crates/kayak-rt`: `List`, `Cons`, `Str`, allocation by `Box::leak`,
  and the primitives the compiler's source uses, each named by the
  mangling (`PLAN.md` §2).
- `kfx/kfx.kfx`: the transpiler, in KFX-0, about 600 lines:
  - a reader, from characters to a `sexp` datatype;
  - a first pass, noting datatypes' tags and constants;
  - an emitter, writing Rust onto a list of characters newest first,
    reversed once at the end.
- `scripts/stage0.py`: Fixpt runs the compiler on its own source, and the
  result is `boot/src/kfx.rs`. FX-26 has no file I/O, so the source goes
  in as a string literal and the Rust comes out as the last form's value.
- `boot/`: the generated `kfx.rs`, and a hand-written `main` of ten lines.
- `scripts/fixpoint.sh`: the built `kfx` makes `boot/src/kfx.rs` again,
  byte for byte, and so does Fixpt running the source.

Fixpt accepted the compiler as FX-26 with one change: its `length` took
only an `nlist`, so the compiler counts with its own `size` (§6).
Building the generated Rust gave no errors the first time, and the
fixed point held at once. Stage 0 takes 0.13 s; compiling the compiler
peaks at 10 MB.

## 3. Comments that survive, and an emitter that indents (2026-10-11)

The user noticed that comments were lost: the reader drops `;` comments.

- **Comments are strings**, where FX-26 accepts one and a body's value is
  not taken. FX-26 checks a string there as pure, its value dropped.
  - A string at the top level becomes a `//` comment.
  - A string first in a procedure's body, with more after it, is its
    docstring: `///` on the `fn`.
  - Any other string in a body, not last, becomes a `//` comment.
- **The emitter indents**, in rustfmt's style. A body's last `let`,
  `let*`, `begin` or `tagcase` is written into the enclosing block. The
  generated `kfx.rs` went from one line per function to 1074 lines.

Done through the bootstrap in two steps: first the compiler learnt to
write comments, and was regenerated; then its own comments became
strings (a one-off script), and it was regenerated again.

**Abandoned: a string before a definition as its doc comment.** A section
header such as `"Reading"`, followed directly by `define-datatype sexp`,
would have become `sexp`'s documentation. The docstring convention
avoids that.

**Abandoned: running `rustfmt` on the output.** The fixed point would then
depend on `rustfmt`'s version as well as on the compiler.

## 4. The Fixpt pin: `FIXPT_REV` (the user, 2026-10-11)

The user asked how kayak tracked its dependency on a version of Fixpt.
It did not: the pin was a sentence in `PLAN.md`, and stage 0 ran
whatever binary was in the clone.

- `FIXPT_REV` holds the full hash of the commit stage 0 runs.
- `scripts/fixpt.sh` checks that the clone's `HEAD` is that commit, with
  no changes of its own, builds it, and prints the binary's path. It never
  checks out by itself. With no clone it exits 3, and `fixpoint.sh` then
  skips stage 0, saying so; at another commit it fails, and says how to
  check out or move the pin.
- The `KAYAK_FIXPT` override, which could name any binary, is gone;
  `KAYAK_FIXPT_CLONE` names the clone instead.

Tested: at the pin, both checks; with no clone, stage 0 skipped; at
another commit, a failure naming both commits.

## 5. No `int`: `i64`, and the prelude (the user, 2026-10-11)

KFX-0 first mapped `int` to an `i64` whose overflow panicked: K1's one
licence, since FX-26's `int` is a bignum. The user's ruling: `+` on `int`
implies a meaning Rust's does not have, and KFX is the kernel whose
meaning is known because its mapping is. So KFX writes `i64+` and the
rest, and has no `int`.

- FX-26's `i64` operations, probed at their edges, are Rust's `wrapping_*`
  exactly: wrapping `+ - *`; truncating `quotient` and `remainder`, with
  `MIN / -1` giving `MIN` and remainder 0; an error on division by zero;
  shifts counted modulo 64, `shr` arithmetic.
- `kfx/prelude.fx`, FX-26 and not KFX, defines `string-length-i64`,
  `string-ref-i64`, `char->i64` and `i64->string` from the standard
  environment's `int` primitives. Fixpt reads it before a KFX program; the
  transpiler never sees it, since each name is a `kayak-rt` function.
- Done through the bootstrap in three steps: the compiler learnt `i64`
  (and that a `-` ending a name is `_minus`, so `i64-` is `i64_minus`);
  its source moved to `i64`; then `int` became an error, and the `int`
  primitives left `kayak-rt`.

**Abandoned: `int` as an `i64` that panics on overflow** (above).

**Not asked for: `i64` twins of Fixpt's primitives.** FX-26's whole string
and character interface is at `int`. Twins of all of it would duplicate a
large part of the standard environment for one client, so the conversions
are kayak's prelude.

## 6. Requests for Fixpt (2026-10-11)

Written as feature requests, which the user passed to Fixpt's workers.
None was blocking. Each, once landed, was pinned and checked:

1. **A literal checks as a fixed-width type that is expected**: `fb86975`.
   `(i64+ 1 2)` is `3 : i64`, and `(define y u32 -1)` is refused with the
   range. A real literal against `f32` is still to come (Fixpt's own
   note).
2. **`fixpt eval --raw`**: `e287634`. Stage 0 uses it, and the decoder of
   printed strings in `stage0.py` is gone.
3. **`length` of a list**: `b5ae910`. `length` takes a list at `acyclic`,
   and of a list at a region the error names `list-length`. The compiler
   keeps its own `size`, since `length` gives an `int`.

The pin is now `35b071f`.

## 8. A corpus of KFX programs (2026-10-11)

`tests/kfx/NAME.kfx`, each a program whose `main` gives its answer as a
string, and beside each, kept by `scripts/corpus.py`:
- `NAME.rs`, the Rust `kfx` makes of it, golden: a change to the compiler
  shows in every program it changes;
- `NAME.out`, its answer as Fixpt gives it, running the prelude and the
  program as FX-26.

`crates/kfx-corpus` builds every `NAME.rs`, and its test requires each
one's answer to be `NAME.out`: K1, program by program. `--bless` rewrites
the files instead of checking them. Eight programs, one for each part of
the mapping: `i64` arithmetic at its edges, control, `let` and `let*`,
datatypes, lists, strings and characters (escapes included), `define-rec`
and a 200000-deep recursion, and the mangling. All eight gave Fixpt's
answers at once. A planted wrong answer is caught by both the test and the
script.

What writing them taught is in `TODO.md` §17: FX-26's `case` takes no
`i64` key, a literal with nothing expected is an `int`, FX-26's keywords
(`sum`) cannot name procedures, and shifts take an `int` count.

## 9. Guardrails (2026-10-11)

- `scripts/check.sh`: `cargo fmt --check`, clippy with `-D warnings`, the
  tests, `scripts/corpus.py`, and `scripts/fixpoint.sh`. Run before every
  commit.
- `unsafe_code = "deny"` across the workspace. Generated code is compiled
  in `boot` and `kfx-corpus`, so K4 is rustc's to enforce.
- `kfx-corpus`'s `tidy` test: KFX sources are ASCII (C4).
- Generated modules are `#[rustfmt::skip]`, since their layout is the
  compiler's, and allow every warning and clippy lint: generated code
  says what its source says (`true && true`, for `(and #t #t)`). Which
  warnings it should be free of is still open (`TODO.md` §17).

**Abandoned: a test that generated Rust has no `unsafe` in it, by text.**
The compiler's list of Rust's keywords has the string `"unsafe"`; the lint
is the check.

## 10. Self tail calls as loops (2026-10-11)

A procedure that calls itself in tail position is a Rust `loop`: the call
assigns the parameters it changes, all at once (`(a, b) = (b, a)`), and
`continue`s; whatever else it could end with is `return`ed. Tail positions
are a body's last expression and the arms of `if`, `cond`, `case`,
`tagcase`, `let`, `let*` and `begin`. Under a binding that hides a
parameter, a self call stays a call, since an assignment would reach the
binding. A pre-scan (`tail-calls?`) decides whether a procedure loops, so
one that does not is written as before.

In the emitter, a `tail` datatype says where an expression stands:
`value`, or `returns`, with the procedure's name and parameters and
whether they are hidden.

26 of the compiler's own procedures loop. `tests/kfx/tails.kfx` has each
case (unchanged arguments, a swap, tail calls in `cond`, `case` and
`tagcase`, a hidden parameter), and `kfx-corpus` runs it on a stack of
256 KiB, which three million frames would overflow.

The bootstrap caught a bug that Fixpt's check could not, since Fixpt only
checks the compiler and does not run it on itself: the pre-scan gave a
`case`'s key to the walk of its arms. Generation 1 failed on its own
source. And the regenerating loop had copied that failure's empty output
over the seed; restored from git, and generations are now kept apart.

## 11. First-class procedures, and 12. `poly` (2026-10-11)

- A `(subr E (T…) R)` that is a value's type is `&'static dyn Fn(T…) -> R`:
  `Copy`, as every KFX value is.
- A `lambda` that is a value is `lambdaN(move |x, …| { body })`. The
  helpers in `kayak-rt` take an `impl Fn` and give the `&'static dyn Fn`,
  so that rustc finds the closure's parameter and result types from where
  it is used, as FX-26's checking does: probed by hand first, `nil()` in a
  closure's body included. A parameter written `(x T)` is `x: T`.
- A global procedure named as a value is `&f`: a `fn` item promoted to
  `'static`, coerced to `dyn Fn`.
- A call whose operator is an expression, `((adder 3) 4)`, is
  `(adder(3i64))(4i64)`.
- A definition's type `(poly ((a type) …) T)` makes the `fn` generic,
  `<A: Copy + 'static, …>`; an effect binder is erased, a region one
  refused. Its value may be a `lambda` (FX-26 puts the binders in scope)
  or a `plambda`. Instantiation is inferred, by FX-26 and rustc alike.

**Scope.** That a name is a global procedure, not a local, is something
the emitter had not known. A procedure the program defines could be
listed, but a primitive (`i64->string`, named as `map`'s argument) cannot,
since `kayak-rt` is not read. So the emitter now keeps the names bound
where it writes (parameters, `let`, `let*`, `tagcase`'s fields): a name is
a local, a constant, or else a global procedure. This also mends a hazard
`TODO.md` §17 listed, a local named like a constant.

`tests/kfx/procs.kfx`: `map` and `fold` over several types, a global
procedure, a primitive and lambdas as arguments, a capturing closure, one
that makes another, a procedure in a datatype, and an expression as an
operator. Its first run found the primitive case.

`scripts/regen.sh` regenerates through the bootstrap safely: only a
successful run's output replaces the seed, and on failure the seed is
restored.

Then the second step of the bootstrap: the compiler's own source uses
them. A generic `map`, `any?`, `size` and `last` replace six typed copies
of the same walks (`sym-names`, `param-names`, `strings-size`, …), and one
higher-order `put-sep` writes every comma-separated list (names, types,
expressions). FX-26 infers the lambdas' parameter types from `put-sep`'s
signature, as rustc does from the generated `lambda2`.

## 13. A KFX checker, in KFX (2026-10-11)

`kfx` checks a program's types and effects before it writes any Rust, and
refuses, naming the definition and saying why, what is not KFX: so it
needs neither Fixpt nor rustc's messages to refuse. About 700 lines of
the compiler's 1900; bidirectional, as FX-26's checking is. A `poly`
procedure's call is instantiated with inference variables, solved as the
arguments are checked; effects are sets of atoms (`spin`, `@globals`, a
global read), and a procedure's body's effect must be within its type's.
KFX's types are those of PLAN.md §2, its lists at `acyclic`, the
primitives typed in a table at KFX's types (where making and reading
lists at `acyclic` are pure).

K1 is that it accepts nothing FX-26 refuses. Where FX-26 is clever, it is
plain: every recursion says `spin` (FX-26 proves termination by
size-change); a call of a procedure value, and a global procedure named
as a value, are `spin`; `poly` is over types. And two rules come from
Rust, not FX-26:
- **A call's arguments are checked in order.** FX-26 checks lambdas last;
  rustc finds a closure's parameter types only from the arguments before
  it, since the generated closure is inside a `lambdaN(…)` call, checked
  in order. So a lambda parameter whose type no earlier argument gives
  must be written `(x T)`. Found when generation 1 did not build: four
  of the compiler's own lambdas were so.
- **A keyword may name a local but not be called** (`(sum 1 2)` is FX-26's
  sum form, whatever `sum` is bound to), nor name a global. The first
  version refused keywords as locals altogether; the compiler's own
  `put-define` has a parameter named `type`, which FX-26 accepts.

Also: a number literal past an `i64` is refused as it is read; digits are
accumulated negated, so that `-9223372036854775808` reads.

Tests, in `scripts/corpus.py`:
- the corpus and the compiler itself, which it accepts;
- `tests/kfx-refused`, 14 programs FX-26 refuses, which it must refuse
  too: wrong types, unbound and forward names, effects, `spin`, `cond`
  without `else`, `tagcase` arms missing, mistaken and of the wrong shape,
  arity, a literal past `i64`, branches, a lambda's effect, a keyword
  called. Each refused by both, for the same reason;
- `tests/kfx-stricter`, 4 programs FX-26 accepts and KFX refuses on
  purpose: `int`, a literal with nothing expected, a recursion FX-26
  proves ends, and a lambda before the argument that types it.

The bootstrap's second step needed none: the checker accepted the
compiler as soon as it built. Stage 0 now runs it too, under Fixpt, in
0.75 s; the Rust compiler checks and translates its own source in 10 ms.

## Programs of several files, and the compiler in six (2026-10-11)

Done at the user's question of how to break up the compiler, without a
TODO number of its own.
- A manifest, `NAME.unit`, lists a program's files in order; `kfx
  PROGRAM.unit DIR` writes a module per file and a `mod.rs`
  (`compile-units`). Each module imports the others' names by glob, so
  the checker refuses a name defined twice, a primitive defined again,
  and `kayak-rt`'s own names (`tests/kfx-stricter`).
- Stage 0 gets one string from Fixpt, so the outputs are bundled, each
  after a line beginning `@@kfx-file`. The first splitter split anywhere
  the marker appeared, and the compiler's own docstring and string
  literal contain it: it now splits only at line starts, which no line of
  generated Rust begins with.
- The compiler is `kfx/base.kfx`, `read.kfx`, `names.kfx`, `check.kfx`,
  `emit.kfx` and `compile.kfx`, and `boot/src/kfx/` a module of each. The
  checker had borrowed `param-name` and `procedure?` from the emitter;
  they moved to `read.kfx`, so the checker comes before the emitter.
- In two steps, as ever: the compiler learnt manifests as one file (and
  `boot/src/kfx.rs` became `boot/src/kfx/`, one module), then was split.
  The corpus gains `tests/kfx/two`, a program of two files whose second
  takes apart the first's datatype.

## 7. Errors that point at KFX source (2026-10-11)

`kfx`'s messages now say where: `kfx: tests/kfx-refused/branches.kfx:3: in
f: a string is here, where a i64 is expected`.
- A list remembers where it began, `(lst sexps file line)`: the file's
  name (a shared reference, nothing allocated) and the line of its `(`.
- The reader counts lines as it reads: `skip` counts the newlines it
  passes, `string-body` those in a string, and each result carries the
  line it leaves off at. Its own errors (an unclosed string or list, a
  literal past `i64`, an unknown character name) say the line.
- The checker's `cv` carries the position of the innermost list being
  checked, set as `synth`, `check` and `check-top` enter one; `refuse`
  says it, then the definition.
- `compile-named` names the file; `kfx FILE.kfx` gives it the path, a
  manifest's files their own names.
- `scripts/corpus.py` requires every refusal, of the 20, to say its file
  and line.

What is left is in `TODO.md` §7: positions of atoms, columns, and
positions in generated Rust.

## 15. Mutable data: flat arrays of i64, and references (2026-10-11)

KFX's first mutable data, and its first regions.
- `(ref T R)` with `new`, `get` and `set`, and `(flatarrayof i64 R)`
  through the prelude's `make-flatarray-i64`, `flatarray-ref-i64`,
  `flatarray-set-i64!` and `flatarray-length-i64` (FX-26's take `int`s).
  In Rust, cells (C9): `&'static Cell<T>`, `&'static [Cell<i64>]`, bounds
  checked as FX-26 checks them.
- Regions: constants `@a`, and `(r region)` binders of a `poly`, erased in
  Rust (C10). The checker has region types and effect atoms `read:R`,
  `write:R`, `alloc:R`; a call instantiates its region binders with
  inference variables, which the expected type, fitted first, and the
  arguments solve; its latent effect then names the regions found, and
  one still unsolved is refused (C13).
- A constant may only read globals (C11).
- **A K1 hole, closed:** the prelude's names had been bound as primitives,
  with no effect; to FX-26 they are globals, and calling one reads it. A
  `pure` procedure calling `string-length-i64` was accepted by `kfx` and
  refused by Fixpt (`tests/kfx-refused/prelude-global`).
- `tests/kfx/mutable.kfx`: arrays filled, summed and sorted in place by
  region-polymorphic procedures, copied across two regions, a cell
  written through one name and read through another, a cell in a
  datatype, and closures sharing it. Rust's answer is Fixpt's.
  Refused by both: a write and a read the effect does not say, and the
  prelude case; by KFX alone: a constant making an array, a `distinct`
  binder, a region no one names.

Also: the pin moved to Fixpt `95c5605`; `onto` and `concat` moved to
`base.kfx`, the checker needing them.

## A survey of Fixpt's programs; refusals that do not crash (2026-10-11)

`scripts/survey-fixpt.py` gives `kfx` each FX-26 test program Fixpt
checks, and counts first refusals: `docs/survey.md`. KFX accepts 1 of 286,
being a kernel; the ranking says what FX-26 at large asks for first. It
found `kfx` crashing on 70, at a source's first non-ASCII byte: the driver
now refuses such a source, naming its line. Also: a name expected where
there is none, and a type with parameters, are refused with a place;
FX-26's forms that KFX lacks (`define*`, `proj`, `module`, …) are named as
such, not as calls of keywords.

## Strings of characters (2026-10-11)

C14. In three steps through the bootstrap: the emitter wrote literals as
`str_lit("…")`, and the reader took its source with FX-26's `string->list`
(a primitive the checker had to know before the compiler could use it:
the first try failed at generation 1, as it should); then `Str` became a
struct that knows whether it is ASCII; then the driver's ASCII guard went,
and the tidy test with it. `tests/kfx/unicode.kfx` takes lengths, indices
and `char->i64` of strings that are not ASCII, with Rust's answers
Fixpt's.

## Definitions with no type: elaboration (2026-10-11)

`(define x e)` is KFX now. The checker finds `e`'s type, as FX-26 does;
the emitter, which knows no types, is told it, as though it had been
written: `check-program` gives the elaborated types (`typed`), `ctx`
carries them, and `put-top` writes such a definition with its type. The
type is never `poly`, must be known whole (no inference variable left),
and the name is not in scope in `e`, a lambda's body included, as in
FX-26. A constant's value may only read globals, as a typed constant's
(C11). `tests/kfx/untyped.kfx`, and `kfx-refused/untyped-recursive`.

## `define*` (2026-10-11)

`(define* name type lambda)` is KFX: the body is checked as though its
type read every global, and the global is then of the type written, its
effect with the globals found (`check-define*`, after FX-26's "checked
twice"). In Rust, a `fn`, as `define`. `tests/kfx/define-star.kfx`: pure
procedures reading globals, one calling the other; and
`kfx-refused/define-star-write`, a write no effect covers.

## `int`, and the checker's facts (2026-10-11)

C15. `int` is `kayak-rt`'s bignum (`crates/kayak-rt/src/int.rs`, with unit
tests), with `+`, `-`, `*`, `quotient`, `remainder`, `modulo`, `=`, `<`,
`>`, `<=`, `>=`, `int->string`, `int->i64` and `i64->int`. A literal with
nothing expected is an `int`, as in FX-26 (so `tests/kfx-stricter/int` and
`let-literal` are gone: KFX accepts them). The reader gives places
(file, offset) to lists and numbers; the checker's facts about places go
to the emitter (`ctx-fact?`), the first being which literals are `int`s.
`tests/kfx/bignum.kfx`: factorial 30, Fibonacci 150, powers, division of
every sign, wrapping to `i64`, comparisons across the `i64` boundary,
with Rust's answers Fixpt's. The first run lost the facts of a list's
elements: `elements` dropped its state, harmless until the state carried
facts; it threads it now.

## Fixpt's programs, run both ways (2026-10-11)

`kfx --toplevel FILE` adds a `Show` for each datatype and `kfx_toplevel`,
which writes the values of the program's top-level expressions as `fixpt
eval` does (`kayak-rt`'s `Show`, `#<sum TAG>`, `#<box V>`, FX-26's string
and character syntax). `scripts/run-fixpt-programs.py` compiles each of
Fixpt's test programs that `kfx` accepts, builds them into one runner,
and compares each one's values with Fixpt's, by aligning `fixpt eval`'s
lines with the program's forms (a definition prints a line for each name
it binds, `define-effect` and `define-type` none). A procedure is any
`#<...closure...>`. Fixpt's `diverge/` programs, meant to loop, are
skipped. 17 programs, all agreeing: K1 on programs not written for
kayak. `scripts/check.sh` runs it when there is a Fixpt clone.

## Type families, and lists at any region (2026-10-11)

C17. Datatypes and type abbreviations with type and region parameters:
in the checker, `ty-data` has arguments, a `tagcase` instantiates its
variants' fields, an abbreviation applied is expanded; in Rust, generic
enums, constructors, aliases and `Show`s, regions erased. `replace-var`
moved ahead of the type parser, whose abbreviations need it.

With them, lists at any region, which a rose tree over a region needs:
`cons` and `list` allocate at the list's region and `car` and `cdr` read
it, as in FX-26; effects on `acyclic` are pure, and dropped wherever
effects meet; mutable data is refused at `acyclic`. In Rust a list is a
`List` at any region, since KFX writes no list. A region no one names is
`acyclic` (C16, revising C13).

`run-fixpt-programs.py` found a K1 hole: `kfx` accepted `@globals` as a
region in a type, which Fixpt refuses; now refused
(`kfx-refused/globals-region`). The harness had called that program
skipped; a program `kfx` accepts and Fixpt refuses is now a failure.
24 of Fixpt's programs accepted, all agreeing. `tests/kfx/families.kfx`.

## `letrec` (2026-10-11)

`(letrec ((f T lambda) ...) body ...)`: in the checker, `let` with written
types, every procedure in scope in each lambda and in the body. In Rust,
closures cannot name themselves, so each is reached through a `Knot`
(`kayak-rt`), a cell made empty, then tied once the closures are made,
as FX-26's I-cells tie a knot; FX-26's `letrec` binds only lambdas, so no
knot is read untied. The emitter knows a group's names as knots inside
its lambdas (`local-kind`), the innermost binding counting, so a
parameter named as the procedure is the parameter. Also: a call of a
constant whose value is a procedure (a definition made by a `letrec`,
not a lambda) calls its `fn` first, `fib()(…)`, which Fixpt's
`redefine/local-fib.fx` found. `tests/kfx/letrec.kfx`, and
`kfx-refused/letrec-value`. 28 of Fixpt's programs accepted, all agreeing.

## `letregion`, `nat`, and type variables in scope (2026-10-11)

- `cv` has the type and region variables in scope, so `(the a e)`, a
  lambda's written parameter types and a `letrec`'s types may name a
  `poly`'s binders (a gap `TODO.md` §13 listed).
- `(letregion r body ...)`: `r` in scope for the body's types; what the
  body does to `r` masked, and a value whose type mentions `r` refused, as
  in FX-26. A `letregion` naming a region already in scope is refused, so
  that masking, by name, cannot mask an outer region's effects. In Rust,
  a block: the region's data is the heap's.
- `nat`: below `int` (a `nat` fits where an `int` is expected, not the
  other way); a literal checks as one if it is not negative; `Int` in
  Rust. `string-length`, `length` (of a list at `acyclic`, as FX-26's)
  and `list-length` give `nat`s; arithmetic gives `int`s, where FX-26 may
  keep a `nat` (stricter).
- `zero?`, `max`, `min`, `append`, `reverse`.

`tests/kfx/letregion-nat.kfx` (a pure procedure with a private counter),
`kfx-refused/letregion-escape`. 30 of Fixpt's programs, all agreeing.

## `define-generative`; `nil` heard last; type definitions checked where they stand (2026-10-11)

- `(define-generative t T)`, and with type parameters: a new type,
  distinct from its representation, with `up-t` and `down-t`; in Rust a
  `Copy` newtype and two functions, and a `Show` that writes the
  representation, as Fixpt does. Variance marks (`(a type +)`) are
  refused: KFX's families are invariant, and FX-26 checks marks KFX would
  not (`kfx-refused/variance`, found by `run-fixpt-programs`:
  `generative/bad-variance.fx`).
- A call's `nil` whose parameter is an inference variable is heard after
  the other arguments, as FX-26 hears it. Literals were deferred too, at
  first, which made `kfx` accept `tests/kfx/generative.kfx` where Fixpt
  refuses it: the corpus caught it, and only `nil` is deferred.
- A type abbreviation is read where it is defined, used or not, and one
  that mentions itself is refused: a Rust type alias cannot
  (`generative/unguarded-cycle.fx`, which Fixpt refuses too, `kfx` had
  accepted, never reading the unused abbreviation).
- `run-fixpt-programs.py` counts a `define-generative`'s two lines.

32 of Fixpt's programs accepted, all agreeing.

## `f64` (2026-10-11)

Real literals (a point, no exponent: FX-26's reading of an exponent was
not what Rust's is), the type `f64`, and FX-26's double operations: the
arithmetic, comparisons, `f64-min`, `f64-max`, `f64-abs`, `f64-neg`,
`f64-sqrt`, the roundings (`f64-round` ties to even), the predicates, and
`int->f64`, `f64->int` (exact, an error for a value not integral) and
`f64->string`. In Rust, `f64` and its own operations, written as Fixpt
writes a double (`fixpt-runtime`'s `format_flonum`, its writer's rule for
values), read from Fixpt's source rather than guessed: an integral value
below 1e21 with one decimal, any other as Rust writes it, `+inf.0`,
`+nan.0`. `tests/kfx/floats.kfx`, every edge Fixpt's printer has, with
Rust's answers Fixpt's.

## Escapes (2026-10-11)

FX-26's typed control, as far as Rust has it (C18,
`docs/research/escapes.md`): `(prompt-tag A H D R)`, which is `Tag<A, H>`;
`make-continuation-prompt-tag`; `prompt`; `abort-current-continuation`,
whose effect is `(goto R)`. A procedure whose effect may `goto` returns
`Result<T, Unwind>`, its tail positions `Ok(..)` (a self tail call still a
loop); a call the checker found may abort takes `?`; an abort is
`return Err(unwind(tag, v))`; a prompt is a closure returning a `Result`,
its tag's abort handled, any other passed on, or, where the checker found
the prompt contains every abort its body may make, unreachable. A
procedure that may abort is a value too, a `&dyn Fn(..) -> Result<..>`,
and a lambda of such a type a closure returning a `Result`. In toplevel
mode each expression is in such a closure. Kept continuations
(`comefrom`) are refused, with a message (`kfx-stricter/comefrom`).

`tests/kfx/escapes.kfx`: a loop that may leave, a procedure value that
may, and an abort through a prompt of another tag to an outer one.

Found on the way, both K1 holes, now closed:
- `global-atom?` looked at an atom's first letter only, so every `goto:`
  was taken as a read of a global, within any effect that reads them:
  `kfx` accepted a prompt whose body aborts to a tag the prompt's own does
  not allow (`kfx-refused/prompt-effect`).
- A latent effect that names a region not yet solved (`(goto ?4)`, a
  `poly`'s region at a call) was compared as text; now the region is
  solved from the actual's, as regions in types are.

## Modules, the first step (2026-10-11)

FX-26's modules where they map (C19): `(define m (module item ...))` at
the top level, a Rust `pub mod m`, its items a program's definitions;
`(with m body ...)`, the names `m` gives written as paths (`m::x`), since
FX-26's `with` hides locals and Rust's `use` would not; `(select m t)`,
`m::T`. A generative type in a module is abstract: a newtype with a
private field and private conversions. The checker reads a module's items
in their own scope, names its types `m..t` (as FX-26 writes them), and
gives the program its values as `m x`, which `with` opens; naming an
item inside its module reads no global, as FX-26's `letrec*` has it, and
`with m` reads the global `m`. Modules as values, `load-module`,
`include`, `extend`, `hide`, and items naming later ones are refused
(`tests/kfx-stricter/module-*`). A module's datatype is an enum in its
`mod`, taken apart outside by `tagcase` (`m::Shape::Circle(r)`); its tags
may be no other datatype's.

`tests/kfx/modules.kfx`; `tests/kfx-refused/module-{abstract,opaque,global}`.
46 of Fixpt's programs accepted (32 before), all agreeing.

## A global that reads itself says `spin` (2026-10-11)

A K1 hole, found reading Fixpt's termination checker: a global whose
latent effect reads itself (`(read (globals f))`), or a member of its
`define-rec` group, may reach itself through the store, and FX-26 refuses
it unless its type says `spin` (`no_reaching_itself`), recursive or not.
`kfx` accepted it. Now refused, for `define`, `define-rec` and `define*`
(`kfx-refused/reaches-itself`).

## Termination: recursion that ends needs no `spin` (2026-10-11)

FX-26's size-change check, a subset measure for measure (C20): a group
whose calls pass parts of finite data (`car`/`cdr` at `acyclic`,
`tagcase` fields), or `int`/`nat` counts down to a fixed bound or up to
one, needs no `spin`; the parameters every call passes on unchanged are
bounds too. For `define`, `define-rec`, `define*` and `letrec` (a group
that ends is bound `ends`, its calls no `spin`). A group's `spin` is now
only for calls of the global itself, not of a local that hides it.

Found on the way: a `letrec`'s closure whose first use of a parameter is
a `match` needs its type written; the emitter now writes the binding's
parameter types on the closure.

`tests/kfx/terminate.kfx` (lists, counts down and up, a tree, Ackermann,
`ev?`/`od?` reading globals); `tests/kfx-refused/ends-*` (no bound, a
moving bound, a member given away, nothing smaller, `i64`, a shadowed
`-`), each refused by Fixpt too, for the same reason. 50 of Fixpt's
programs accepted, all agreeing.

## Constants made once; no knots through the store (2026-10-11)

A constant whose value allocates is made at its first use and kept
(C21): `thread_local!` and `kayak_rt::once`. Its value may read globals
and allocate; one that reads mutable data is refused, since it would be
read later than FX-26 reads it (`kfx-stricter/constant-reads`).
`tests/kfx/constants.kfx`: a cell at the top level, a closure over state
of its own, both one however often named.

`run-fixpt-programs` then found three programs `kfx` accepted and Fixpt
refuses: knots through the store, a procedure kept at a region reading
that region without `spin`, now reachable since constants may make
cells. FX-26's `no_knot` is KFX's too, on written types and on each
call's instance (`kfx-refused/knot-store`, `knot-generative`).

Also: the corpus's programs no longer end with `(main)`, which made Fixpt
run `main` twice, a difference once `main` has state.

55 of Fixpt's programs accepted, all agreeing.

## `case` on ints, strings and booleans (2026-10-11)

FX-26's `case` compares a character, an integer, a string or a boolean
with literals of its type; KFX's had characters only. A `match` still: a
character's and a boolean's data its patterns, an int's or a string's
compared in a guard (`case_ if _eq(case_, int_lit(0)) => ...`). Not on
`i64`, whose comparison with FX-26's literals is not clear.
`tests/kfx/cases.kfx`.

## Two K1 holes an adversarial probe found (2026-10-11)

A probe of about 200 small programs, each run through `kfx` and Fixpt,
found two holes in what had just been built:
- termination's integer offsets wrapped (`0 - i64::MIN`, `MAX + MAX`),
  making a count up look like one down; now, as FX-26's `checked_add`, an
  offset that would overflow is no longer known (`kfx-refused/ends-wrap-*`);
- a `define-rec` group proved to end skipped the rule that a global
  reading itself says `spin`, since one list stood for both; now two
  (`kfx-refused/rec-reaches-itself*`).
It also found Rust that did not compile, for programs both accept, now
fixed: an abort where no `Result` is returned (its region masked, no
prompt for it can be running) is `unreachable_unwind`, failing as FX-26
does when it runs; a lambda applied where it is made, that may abort, is a
closure returning a `Result`, its call a `?` (`tests/kfx/escapes.kfx`);
and whether a `Result` is returned is the innermost function's to say.

## Integer literals past an i64 (2026-10-11)

The reader read them as an error; FX-26 reads them as `int`s. Now a
datum of its own, `big`, its digits kept: an `int`, or a `nat` if not
negative, refused where an `i64` is expected; in Rust `int_text("...")`.
A `case` on an int may compare with one. 56 of Fixpt's programs accepted.

## Products and sums (2026-10-11)

FX-26's structural data (C22): `productof`/`product`/`extract` and
`sumof`/`sum`/`tagcase` (a member bound whole, `(tag x ...)`, or a product
taken apart, `(tag (a b) ...)`), as one generic tuple struct or enum for
each list of labels, declared where the program's file begins.
`tests/kfx/shapes.kfx`; `kfx-refused/sum-tag`, `sum-arms`,
`extract-label`; `kfx-stricter/sum-unknown`, `sum-width`.

Found on the way: a name or number at the top level made the emitter
fail; and `run-fixpt-programs.py` counted none of their values. 60 of
Fixpt's programs accepted, all agreeing.

## A second probe's findings (2026-10-11)

A probe of 339 programs on what had been added found: `case` data given
twice, or a clause of none (refused now, as FX-26 does); `nat` literals
past 2^60 - 1, FX-26's limit; termination knowing literals past 2^60,
which FX-26's check does not; a knot through a generative type of no
parameters (its representation now looked into); a cell made at a region
nothing named, which KFX had at `acyclic` and so lost its effects (now
refused: write its region); an `i64` expected of a call reaching a `list`
given for an instance's parameter. Rust that did not compile, for programs
both accept: an abort inside `and` (`return` took the rest of the
expression; now parenthesized), and a call that may abort where no
`Result` is returned (now `unwrap_or_else(unreachable_unwind)`). Left:
`TODO.md` §17. The probe's 339 programs then agree but for those.

## Module parameters (2026-10-11)

C24: a module type is a trait, a module parameter a type parameter, a
module given for one its marker type, which implements the trait.
`tests/kfx/module-params.kfx` (two modules, one abstract, one
transparent, through two module types, one with fewer values and in
another order); `kfx-refused/module-arg-missing`, `module-param-abstract`;
`kfx-stricter/module-arg-inline`. A module type's items are checked as
FX-26 checks them (`abs` of kind `type`, no name twice: found by
`run-fixpt-programs`). Also C23: places, not now. 67 of Fixpt's programs
accepted, all agreeing.

## Effects in modules (2026-10-11)

A module's `define-effect` is its own inside, `(select m e)` outside, and
`with m` opens it, as FX-26 has them; one that may abort is refused (the
emitter would need its fallibility through the module). A top-level
effect that selects a module's is read where it stands, after the
module. `tests/kfx/modules.kfx` (`cells`, `touches`). 68 of Fixpt's
programs accepted, all agreeing.

## A call of a procedure given is not `spin` (2026-10-11)

KFX said `spin` for every call of a procedure a local names, so no
higher-order procedure could be `pure`. FX-26 says it only for a type
recursive through a parameter, where self-application can loop with no
recursive call. KFX now says it where the parameters or the result may
hold any procedure (through lists, cells, shapes, datatypes, a generative
type's representation), more cautious than FX-26, and for a `letrec`
member that may not end (bound `rec`, whose naming is `spin` too).
`tests/kfx/terminate.kfx`'s `map-pure`; `kfx-refused/self-application`.

And a `list` given for a parameter is found by itself only where the
result expected fixed the parameter's type, not an earlier argument, as
FX-26 does (`(map-pure f (list 1 2))` checks the list's literals as `i64`
where `f` takes one).
A global procedure named as a value is `spin` only within its own group,
as FX-26 has it; one defined before cannot reach back, since KFX defines
each name once (`kfx-refused/gives-itself`).

## A third probe's findings (2026-10-11)

524 programs on products and sums, module parameters and literals: no
value differed. K1 holes, now closed: branches joined though FX-26 does
not (each is now found by itself where nothing is expected, then fitted:
a literal is an `int` beside an `i64`); a `with`'s or `letregion`'s body
checked against the type expected rather than found and fitted; `*`,
`max`, `min` of nats `nat` (`int` to FX-26); nats sharing a list, or an
inference variable (FX-26 gives each its own `(nat v)`; KFX makes such a
variable an `int`, and refuses a list of more than one); a label or tag
given twice; a `tagcase` of a generative type. Rust that did not
compile, now refused or written right: a closure whose parameters'
types Rust could not find (the checker now gives them, where it found
them whole); a procedure of a module parameter as a value, a lambda of
one, a module given back; a description named under `with` on a module
parameter; names that collided in Rust (shapes now `Product_1x_1y`,
module parameters `ModM`, Rust's and kayak-rt's type names refused).
Left (`TODO.md` §17): a nested call given the type expected (`(car
(cons 5 ...))`), a `list` under `with` at `acyclic` where FX-26's is a
fresh region, and names that differ only in case or in `-` and `_`.

## A procedure that cannot abort, given where one that may is (2026-10-11)

Its Rust type returns no `Result`; the checker notes the call's argument
(`lift-arg`), and the emitter wraps it, `lambda1(move |a0| Ok((&skip)(a0)))`.
And a `goto` on `acyclic`, which only a region nothing named gives (no tag
is at `acyclic`), is pure, as FX-26's fresh region, masked, is: so a
procedure that may abort to a region of its own can be given one that
cannot (`tests/kfx/escapes.kfx`'s `skips`).

## `include` and `hide` in modules (2026-10-11)

As FX-26 has them: an included module's values and types are the
module's own, in scope in all its items, given on unless hidden; a hidden
item is the module's, not in its type (a hidden generative type or
datatype is refused). In a module that includes another, FX-26 finds
each definition's value by itself, then fits it (a literal there is an
`int`): KFX too, so a lambda there needs its parameters' types written
(`kfx-refused/include-literal`). In Rust, `pub use super::n::{x, y, T};`
(plain `use` when hidden), named, so that an item of the module included
hides a global of the same name, as in FX-26. `tests/kfx/modules.kfx`'s
`both`; `kfx-refused/module-hidden`. 70 of Fixpt's programs accepted, all
agreeing.

## Fixed-width integers; a fourth probe (2026-10-11)

`i32`, `u32`, `u64` beside `i64`, as FX-26 has them: each `T+`, `T-`,
`T*`, `T-quotient`, `T-remainder`, `T-and`, `T-or`, `T-xor`, `T-not`,
`T-shl`, `T-shr` (the count an `int`, modulo the width), the comparisons,
`int->T` (wrapping) and `T->int`, and `i64-shl`, `i64-shr`; a literal in
its type's range where one is expected (`5u32`, `18446744073709551615u64`).
In Rust, Rust's types and their `wrapping_` operations (`kayak-rt`'s
`fixed.rs`). FX-26's `i32` and `u32` are `int`s too, where one is
expected; KFX's are not, which Rust would need converted.
`tests/kfx/fixed.kfx`; `kfx-refused/u32-range`, `i32-range`.

A fourth probe (330 programs) on `spin`, joins and termination found: a
local named `down-g` hiding a generative type's conversion, so its
representation was not looked into (a K1 hole: now the conversion is the
global's); Rust's path keywords (`self`, `super`, `crate`, `Self`) as
names (now `self_`); type abbreviations with parameters not checked
against the names the generated Rust uses. Left (`TODO.md` §17): a list
made where nothing says its region, at `acyclic` to KFX and a fresh
region to FX-26 (the commonest gap: FX-26 refuses it where `acyclic` is
expected later; matching needs FX-26's rule for which argument fixed a
parameter's type, tried and put back); a `nil` whose element type nothing
fixes (a Rust error); a `void` at the top level (a Rust error; both fail
when run); and self-application through a type variable, which FX-26
accepts and loops on too (a question for Fixpt, `TODO.md` §17).

73 of Fixpt's programs accepted, all agreeing.

## Lists made where nothing says their region (2026-10-11)

A `list` with no type to go by, and one given for a parameter whose type
is not known whole yet, is at a region of its own, `%fresh`, as FX-26's
is at a fresh region: it fits no `acyclic` expected later (a `let`-bound
list given to a procedure of an `acyclic` list is refused, as in FX-26);
effects on it are pure, KFX's lists never written. The rule for when a
`list` argument is found by itself, from the fourth probe's cases: when
its parameter's type has an inference variable not yet solved. The
fourth probe's K1 cases went from 36 to 17, the rest `void`s and
failures when run in both.

## A fifth probe's findings (2026-10-11)

395 programs on fixed widths, `include`/`hide`, escapes and `void`. K1
holes, now closed: a token a digit begins that is no number (`1x`,
`0x10`, `1_000`) was read as one, each character a digit (now a name, as
FX-26 reads it; `kfx-refused/token-not-number`); a `goto` on `acyclic`
taken as pure, wrong where a poly constructor makes a tag there (put back;
a tag at a region nothing names is refused, `kfx-stricter/tag-at-no-region`);
names given twice through `include` (`kfx-refused/include-twice`); in a
module that includes, a value through `the`, a `nil`, a `define-rec`
(FX-26 finds each by itself there; KFX looks through `the`, and refuses
the others). Rust that did not compile: `unwrap_or_else` given the
function item where a closure is needed. Left (`TODO.md` §17): a `cons`
in a module that includes, at `acyclic` where FX-26's is fresh; a
procedure that cannot abort reaching a type that may by other ways than
as a call's argument (`the`, `list`, branches: a Rust error); `void` in a
type (`!` is unstable in Rust); a value holding a `void` at the top level
(a Rust error; both fail when run); shift counts past 2^59, where Fixpt's
answers vary (a Fixpt bug, it seems: it wants a fixnum).

## A sixth, broad probe's findings (2026-10-11)

405 realistic programs mixing everything. The worst findings of the day,
now closed: a KFX name could be a kayak-rt function's Rust name and hide
it (`(define i64_plus ...)` changed what `(i64+ 1 2)` gave), and the
emitter's temporaries could meet a program's names (`tagcase_`,
`prompt_tag__`, `u`, `v`, `out`, `a0`): wrong answers, not errors. KFX's
names now have no `_` (C27), and the temporaries without one have one.
Also: a type abbreviation's parameters were substituted one by one, so
`(rev string i64)` of `(pair b a)` was `(pair string string)` (now all
at once; `kfx-refused/alias-capture`); a real of 1e21 or more, which
FX-26 reads as an `int`, is refused; a double at 1e21 or more is shown
with its point, as Fixpt shows it; `char-upcase` and `char-numeric?` are
Unicode's, as Fixpt's. The probe's other differences are the documented
gaps of `TODO.md` §17, and runs both fail.

## A seventh probe, on names (2026-10-11)

300 programs. Two wrong-answer classes, now closed: the emitter's own
calls behind a program's back (`cons` and `nil` for `list`,
`string_eq_p` and `_eq` for `case`) were captured by a local of that
name (now `kayak_rt::cons` and the rest); and a self tail call through a
`let` that rebinds the procedure's own name was a loop (`hide` now ends
the loop for the procedure's name too; `tests/kfx/tails.kfx`'s
`rebound`). And KFX's names are now what Rust can carry (C27): a
lower-case letter or an operator's character first, then those, digits
and `-`; no `--`; none whose Rust name kayak-rt or the emitter writes
(`kfx-stricter/name-of-runtime`). Left (`TODO.md` §17): type-level names
that camel-case alike (`point` and `point-`, `a-b` and `a--b` types, a
type `mod-m` and a module parameter `m`), labels and module and type
names with `_`: Rust errors, no wrong answers.

## Fixpt moved to 7851654 (2026-10-11)

The Fixpt team took the two questions the probes raised: F17,
self-application through a `poly` type binder now says `spin`; and a
fixed-width shift's count past a fixnum is taken modulo the width. KFX
mirrors F17, more cautiously: a call of a `poly` procedure one of whose
parameters is a procedure over a type variable, given a type that may
hold a procedure, says `spin` (`kfx-refused/self-application-poly`). At
the new pin Fixpt accepts two programs it refused, a literal checked
against the type expected under `with` and in a module that includes
another; KFX still refuses them (`kfx-stricter/with-body-alone`,
`include-literal`). 73 of Fixpt's programs accepted, all agreeing.

## `void` as `Void` (2026-10-11)

C28: `kayak_rt::Void`, an empty enum, for FX-26's `void`; a call giving
one, `match f(...) {}`; an `error` for an inference variable,
`the::<Void>(error(...))`. The fifth probe's `void` programs that did not
compile do now, but for a poly call whose type nothing fixes (`(mk)`,
which wants `mk::<T>()`) and a global procedure shown at the top level,
both for after every datum has a place.

## No Rust keywords (2026-10-11)

The user's: a Rust keyword (and `self`, `super`, `crate`, `union`, `raw`,
`safe`, `macro-rules`, a type variable camel-cased `Self`) is no KFX name,
wherever bound (C27's addendum). The compiler's own `as`, `where` and
`type` are `als`, `wher`, `typ`; `tests/kfx/names` names no keyword, and
`kfx-stricter/rust-keyword` and `self-name` show the refusal.

## Every datum has a place (2026-10-11)

The user's: each `sexp`, not only a list or an integer literal, carries
the file it was read from and its offset there (`sym`, `str`, `chr` and
`real` gain them; one the compiler makes has ``, 0). `datum-file` and
`datum-pos` read them, and the emitter's `fact-at?` and `fact-with` find
the checker's facts about any datum, a name too: for what the checker
learns about a name's use (a poly value's type arguments, a global
procedure shown at the top level), which waited on it.

## Type variables held apart (2026-10-11)

A type variable, a `poly`'s or a family's, is a KFX name, no two of one
binder camel-case alike, and none is named as a type the program defines
(C27's addendum; `kfx-stricter/type-variable-hides-type`,
`type-variables-alike`, `family-parameter-hides-type`). A primitive's own
type variables are exempt. The two TODO entries on type-level names
colliding were partly stale (types, tags and labels already had these
checks) and are closed.

## Open types told to Rust (2026-10-11)

C29: a poly call's type binders solved at the call or refused, as FX-26
refuses them (three K1 violations of the fourth and seventh probes, now
`kfx-refused/poly-result-open`, `poly-nil-argument`, `cdr-of-error`,
`empty-list-open`); `nil`, an empty `(list)`, and a poly procedure whose
binder is its result's alone written with a turbofish, an inference
variable left open `Void`. The lifting closures' `a_0` is `a__0`. Of the
fourteen probe programs rustc could not infer, all fourteen compile and
agree with Fixpt, or are refused with it (`tests/kfx/open-types`).

## `letrena` as an arena (2026-10-11)

C30: `letrena`, `rcons` and `rnew`, as a `fn` of the region's lifetime
given a struct of safe typed arenas (`kayak_rt::Arena`, `Holds`), freed
when the block ends. `tests/kfx/letrena` (Fixpt's `run/arena.fx` and
`run/regions.fx` at i64, nesting, an abort through one); refusals for the
region or place escaping and, KFX's alone, for a place as a value and a
letrena in a procedure poly over types. Fixpt's programs kfx accepts: 67.

## Bloblets and blobrefs (2026-10-11)

C31: bloblets and blobrefs in safe Rust, FX-26's model whole (a suffix
read as several flats, any offset, `blobref+`): `Bloblet<Fs>`, a suffix
of `Cell<u64>` words; `BlobRef<B>`, an owner and a byte offset; flat
products and arrays laid out as C does, the checker telling the emitter
each offset, element and scalar. `rmake-bloblet` in a `letrena`'s arena.
`tests/kfx/bloblets` (Fixpt's `point.fx` and `flat-product.fx`, an odd
offset across words and overlapping a field, a flat array in an arena).
Of Fixpt's 45 bloblet programs: 4 accepted and agreeing, 29 refused by
both, 12 by KFX alone (`f32`, width, flat sums, arrays of values, ...);
none a K1 violation or a Rust error. Fixpt's programs kfx accepts: 71, all
agreeing (a run-time failure in both counted so). And a K1 violation found
on the way: a type named as an effect, now refused.

## Typed suffixes, and KFX's code as fast as Rust written by hand (2026-10-11)

C32: a bloblet type the program reads only as one flat from offset 0
holds that flat typed, `TBloblet<Fs, S>`, and a blobref into it is a
reference, `&'r S`; others keep C31's words. kayak-rt's small functions
are `#[inline]`. On a million 24-byte products, KFX's generated code reads
and writes as fast as a hand-written `#[repr(C)]` struct of cells (10.5
and 5.0 ms against 10.4 and 4.9). The emitter's fact lookups are searches,
no longer lists made: the compiler compiles itself in 0.46 s.

## `f32` (2026-10-11)

FX-26's `f32`: the type, its operations (`f32+` ... `f32-finite?`,
`int->f32` rounded once from the integer, `f32->int` exact, `f32->string`
as Fixpt writes one, `f32->f64`, `f64->f32`, `f32->bits`, `bits->f32`, and
`f64->bits`, `bits->f64`), and as a flat scalar, 4 bytes, in a suffix
(`get_f32`) and a typed one (`Cell<f32>`). `tests/kfx/f32`. Fixpt's
programs kfx accepts: 73, all agreeing.

## Keyed flat sums (2026-10-11)

C33: `(sumof u8|u16|u32 (label F) ...)` as a flat, `blobref-variant!`, and
`tagcase` on a blobref to one, in C31's words (never typed: a sum's
variants share bytes). `tests/kfx/flat-sums` (Fixpt's `flat-inlined.fx`,
a stale variant's blobref, `else` catching a tag no label has); four
refusals Fixpt shares. Of Fixpt's 45 bloblet programs, 7 accepted, all
agreeing. Fixpt's programs kfx accepts: 75, all agreeing.

## Places given to procedures (2026-10-11)

C34: `(poly ((p place)) ...)`, `(place p)`, and calls giving a place, in
Rust `<'p, Place_P: Holds<T> + ...>` and `&'p Place_P`, the bounds each
procedure's needs (its own makings and its callees'), and a `letrena`'s
arenas all its body makes or needs. `tests/kfx/places` (Fixpt's
`place-is-a-region.fx`; a place given on; a reference and a bloblet made
through one; a local lambda taking one). Of Fixpt's 38 region and place
programs, 3 accepted and agreeing, 21 refused by both, 14 by KFX alone;
none a K1 violation or a Rust error.

## `letreap` (2026-10-11)

As a `letrena` (C30): FX-26 types the two alike; a reap is collected as
it runs and an arena is not, a difference only in when memory comes back.
`tests/kfx/letreap` (Fixpt's `run/regions.fx`).

## Lifting wherever, and branches found by themselves (2026-10-11)

C35: `lift N` at any expression, not only a named argument: the probes'
E0271s (a pure procedure in a list, a product, a branch where one that may
abort is wanted) compile and agree. And a control form for a parameter
not known whole is found by itself, as FX-26 finds it (K1: a probe's
branches of two types). `tests/kfx/lifted`,
`kfx-refused/branches-unknown-parameter`.

## Arguments found by themselves, lists at fresh regions (2026-10-11)

C36 (K1): seven of the fourteen differences the probes left agree now
(`l6`, `l53`, `y14`, `h8`, `x14`, `y04`, and the K1 half of `l23`).
`kfx-refused/literal-in-unknown-argument`, `fresh-list-region`. The rest
are recorded in C36 and TODO.md.

## The probes' Rust errors, nearly all (2026-10-11)

C35 to C37: of the sweep's 28 Rust errors, all but one compile and agree
or are refused (a list of a global's procedures shown at the top level
remains). No probe program gives a wrong value.

## A letrena naming an outer one's place (2026-10-11)

The inner `letrena`'s fn is given the outer place as any local, typed
`&'r Region_R<'r, ...>`; the outer region's arenas hold what its whole
body makes, the inner's included. `tests/kfx/letrena-nested`.

## A letrena in a procedure poly over types (2026-10-11)

Its fn and its region's type declare the procedure's type parameters
again, `A: Copy + 'static`, as a nested Rust item must; the region's
`Default` written out, a type parameter having none. `tests/kfx/letrena-poly`.

## `rlambda` (2026-10-11)

C38: closures made in a region, typed as FX-26 types them, written as a
lambda's; heap lists of a region's data at its lifetime. `tests/kfx/rlambda`
(Fixpt's `run/region-closures.fx`).

## Type abbreviations over regions (2026-10-11)

C39: Rust aliases over lifetimes; `tests/kfx/region-alias` (Fixpt's
`run/region-closures.fx` as written).

## The probes' K1 differences, all but one kind (2026-10-11)

Of the fourteen the sweeps left, twelve agree now (C36): `+` keeps a
`nat` as FX-26's does; a product of a bare `nil` found by itself refused;
F17 seen through products. Left: a pair whose tail is a pair, found by
itself, given where a list is (`r7`, `r8`).

## Regions within places, families over places, `proj` (2026-10-11)

C40. `tests/kfx/caller-place`, `kfx-refused/caller-region-outside`; three
more of Fixpt's region programs agree. Fixpt's programs kfx accepts: 79,
all agreeing.

## Places in mutually recursive procedures (2026-10-11)

Each member of a `define-rec` given places is given all the group makes
in a place of its name. `tests/kfx/places-mutual`.

## A letrec's procedure that calls itself last loops (2026-10-11)

As a top-level procedure's does: its closure's body a `loop`, its
parameters `mut`, a call of itself an assignment and a `continue`. Fixpt's
`bench/loop.fx` (ten million calls) no longer overflows the stack.

## The arena's chunks found, not walked (2026-10-11)

C30's arena computes a value's chunk from its index (each chunk twice the
last), no walk: Fixpt's `bench/lists-region.fx` 45 ms to 7.8.

## Benchmarks, and ports of them to KFX's paths (2026-10-11)

`bench/ports/`: Fixpt's benchmarks as KFX does them well (`i64` for
`int`, each round's list in a `letrena`'s arena); `scripts/bench.py` times
the originals and the ports as kfx's Rust and on each of Fixpt's machines,
answers compared. As Rust, the ports run as fast as Fixpt's fastest
machine or faster (fib 1.2 ms to its 2.6, tak 0.5 to 1.0, lists 5.4 to
6.0); `closures` 21 to its 14 (a closure each round, leaked).
`helpers` and `loop` rustc computes whole at compile time.

## Rust's keywords as KFX's names (2026-10-11)

C41: `loop`, `move`, `fn`, ... are names again, Rust's `r#loop`; only
`self`, `super`, `crate` refused. `tests/kfx/rust-keywords.kfx` names
values, parameters, locals, types, labels, modules, effects, places and
regions so. Fixpt's programs kfx accepts: 79 to 90.

## Procedures over regions take lifetimes (2026-10-11)

C42: `(poly ((r region)) ...)` is `fn f<'r>(xs: ListAt<'r, i64>)`, so a
top-level helper may be given a `letrena`'s list (`tests/kfx/region-poly`).
A type variable at such a region's type refused (its parameter is
`'static`); `define*` keeps a place's needs as `define` does. The `lists`
port's helpers are top-level now.

## The heap in typed arenas (2026-10-11)

C43: outside regions, the heap's data is bumped into one safe `Arena<T>`
per type (`kayak-rt/src/heap.rs`), found by `TypeId`. `lists` 21.9 ms to
15.6; the compiler on itself 4.19 s to 3.97 (memory 7.4 GB to 7.8).

## The compiler's allocation, measured and cut (2026-10-11)

C44: `heap-stats` showed 82% of the compiler's 6.9 GB was character lists
made to compare strings. Comparing in place, and searching facts only
where they can be, took it to 228 MB: the compiler on itself 3.97 s to
0.34 s, peak memory 7.8 GB to 0.31.

## The compiler on itself, benchmarked (2026-10-11)

`scripts/bench.py` now also times the compiler compiling itself, as kfx's
Rust and on Fixpt's machines (`--compiler-runs`, default 1: a Fixpt round
is about 2 minutes). kfx's Rust 0.34 s; Fixpt's best 2.67 s
(rs-regs-rsjit-cellcc), its slowest 38.5 s; before C44 kfx's took 3.97 s.

## Suspension: tasks in KFX, as Rust futures (2026-10-12)

C45, `docs/research/async-rust.md`; `PLAN.md` §6.5, A1 and the first of
A's steps. A task suspends by `abort-with-continuation` (FX-26 in
`kfx/prelude.fx`, its continuation resumed once in both), and a
procedure that may suspend is an `async fn`. The scheduler is the
program's own: Fixpt's ping-pong and promise examples, in KFX, give
Fixpt's answers (`tests/kfx/tasks.kfx`, `promises.kfx`). kayak-rt's
part, `suspend.rs`: the capture, the prompt that polls, the top level.

## Effects as parameters, and a library of tasks (2026-10-12)

C46: `poly` over effects, families over effects, effect rows inferred at
calls; a procedure whose effect is a binder's is an `async fn`. C47:
`lib/tasks.kfx`, a loop with a virtual clock, `spawn!`, `yield!`,
`sleep!`, ivars, in KFX, generic in what its tasks do. One more of
Fixpt's programs is accepted (91).

## Runners: record and replay, in KFX (2026-10-12)

C48: `lib/runner.kfx`, operations as suspensions to a runner's prompt;
the sim, a recording runner and a replaying one, which fails where a run
parts from its log. `tests/kfx/replay.unit`.

## I/O and bytes, as FX-26 now has them (2026-10-12)

C49: Fixpt 17ac0c5 built kayak's request (`docs/requests/fixpt-world-io.md`):
`u8`, `i8`, `(bytevectorof r)`, the `(io k)` effects and their
primitives, `io-error`. KFX takes them at FX-26's types; kayak-rt's
`world.rs`. `tests/kfx-io/` run both ways by `scripts/io-programs.py`;
`tests/kfx/bytes.kfx`. The reader's hex string escape.

## The compiler's driver in KFX; stage 0 by `fixpt run` (2026-10-12)

C50: `kfx/main.kfx` reads, compiles and writes; `boot/src/main.rs` calls
it. Stage 0 is `fixpt run` of the same compiler with the same arguments,
so K1 covers the driver and its I/O.

## Tasks that wait on the world; a live runner (2026-10-12)

C51: `lib/world.kfx` (operations filed by tasks, answered when the loop is
idle), `lib/live.kfx`, the log as text. `tests/kfx-io/tasks-world.unit`:
two tasks live, recorded to a file, replayed from it; Fixpt and Rust
agree.

## A compile recorded and replayed (2026-10-12)

C52: `kfx --record LOG` and `kfx --replay LOG`; the compiler's reads and
writes are runner operations. `scripts/fixpoint.sh` records the
self-compile and replays it as Rust and on Fixpt.

## Seeded simulation (2026-10-12)

C53: `lib/sim.kfx`, a seed that picks the order of answers and injects
faults; `tests/kfx/seeded.unit`, one seed twice the same, compared with
Fixpt.

## The first query: each form's Rust kept between compiles (2026-10-12)

C54: `kfx/incr.kfx`, `kfx --cache FILE`; `scripts/incremental.py`, a
compile with memos against one without, under edits. The compiler on
itself: 0.82 s cold, 0.32 s warm.

## The second query: each form's check kept between compiles (2026-10-12)

C55: the checker's change per form, chained by fingerprint. The compiler
on itself warm: 0.12 s; after a body edit, 0.12 s.

## The front end, stage 1 (2026-10-12)

C56: standard operations, symbols and quote, arrays of values;
`tests/kfx/standard.kfx`. kfx accepts 105 of Fixpt's programs.

## FX-26's engine begun (2026-10-12)

C58: `fx26/`, an interpreter in KFX (IR, lowering, CEK machine), built
as `kayak-fx26`; 21 of the corpus's 53 programs agree with Fixpt on it.

## The engine collected; the second self-hosting; a REPL (2026-10-12)

C64: the engine's heap of its own, words in flat arrays, a Cheney collector
in KFX. C65: `kayak-fx26 repl`. C66: the compiler on the engine compiles
itself to `boot/src/kfx/` exactly (`scripts/selfhost-engine.sh`, 278 s).

## The REPL, live: entries that run while the next is typed (2026-10-13)

C94: `fx26/live-repl.kfx` (a module, `session`), the machine's fuel and
parked registers (`vm.kfx`), the Rust shell as a shuttle of bytes and
time (`crates/kayak-fx26/src/main.rs`), `--keys` sessions in virtual
time; `tests/repl/`, `scripts/repl-sessions.py` in the check.

## The REPL's editing and commands (2026-10-13)

C95: the draft edited as Fixpt's REPL edits one, history in
`~/.kayak_fx26_history`, Tab completing names; `,help`, `,type`, `,time`,
`,load`, `,pending`, `,cancel`, `,step-limit`, `,apropos`, `,quit`;
`tests/repl/editing.keys`, `commands.keys`.


## Checking as you type (2026-10-13)

C96: the REPL's draft closed off and checked on each change, as Fixpt's
REPL checks one; a refusal believed only if about what was finished
(`refuse` says an offset in a `<draft>`), else a hint for the argument;
a finished expression that only reads and allocates run early as the
task in slot 0, its IR given back when the draft changes; pasted
entries' lines in order. `tests/repl/speculation.keys`, `paste.keys`.

## Hints at a hole, and the refused subform underlined (2026-10-13)

C97: the checker, at the REPL's `%hole` in a `<draft>`, says what goes
there: an argument's type as those before it solve it, a `tagcase`'s arms
not taken, a `sum`'s tags; fillers so that a form missing its later parts
reaches the hole; the speculation a sequence of tries; a refused subform
(an argument, a name) underlined. `tests/repl/hints.keys`.

## Inference variables by their binders' names (2026-10-13)

C98: in a REPL draft or entry, a message says `(listof t 'r)`, not
`(listof ?1 ?0)`; a second variable of one name primed, `'r'`, as Fixpt.
`tests/repl/hints.keys`.

## Typing never waits on a computation (2026-10-13)

C99: a slice of the machine ends by the clock (4 ms), every transition
counted; a key is drawn before the next slice, within 5 ms while `(fact
30000)` runs (`scripts/repl-latency.py`). Bignums taken apart and put
together by halves; division by a power of two a shift (`(fact 3000)`:
355 s to 0.4 s). The prompt drawn before the first key; `kayak-fx26
--help`.

## FX-26's processes and `par` in KFX (2026-10-14)

C100–C102: the pin at Fixpt fea5c66; `spawn`, `send`, `receive`,
I-cells, `par`, `pselect` checked as Fixpt's rules say, and emitted: a
process an OS thread, mailboxes and I-cells in safe Rust; transmissible
types `Send + Sync` in the Rust, so rustc checks the crossing again;
`par` on threads where its branches share nothing written, else in turn
(dataflow first), or at once with the `unsafe-par` feature (`kayak-sync`,
the one crate with `unsafe`). `tests/kfx/processes.kfx`; Fixpt's 156
programs kfx accepts agree.

## The REPL's front and its machine on two threads (2026-10-14)

C103: keys, editing, checking and the screen on one thread; the entries'
runs on another, each with a copy of the session of its own, the two
speaking by `request`s and `news` (live-repl.kfx). A key is drawn at
once (0 ms in `scripts/repl-latency.py`, while `(fact 30000)` runs),
whatever one step of a run takes. Scripted sessions run the two in step:
all eight as before.

## FX-26's conditions in KFX (2026-10-14)

C104–C107: the pin at Fixpt e0418bd; escape-only tags; continuation
marks in the Rust, a body that may suspend marked for each poll; types
polymorphic in regions as parameters' (rank 2); Fixpt's
`fx26:conditions.fx` built in, `handle`, `with-handler` and `raise`
checked and run as Fixpt's text has them, in kfx and in the engine.
`tests/kfx/conditions.kfx`; kfx accepts 163 of Fixpt's programs, all
agreeing.

## Monitors in KFX (2026-10-14)

C108: the pin at Fixpt 0a0e277, which has process monitors, built at
kayak's request. `spawn-monitored`, `self` and `pselect`'s deadline arm
in KFX; in kayak-rt a process and its `par` branches a group, its first
failure the watcher's message and the rest cancelled. `race` and
`spawn-monitored` heads refused as forms, as FX-26 parses them.
`tests/kfx/monitors.kfx`; kfx accepts 164 of Fixpt's programs, all
agreeing.

## Keys and the terminal in KFX (2026-10-14)

C109: the pin at Fixpt 09acf16. `read-byte`, `read-bytes`,
`stdin-ready?`, `pselect`'s key arm, and `terminal-raw`,
`terminal-restore` and `terminal-size` (`(io terminal)`), in safe Rust: a
reader thread for the one stream, `stty` for the modes.
`tests/kfx-io/keys.kfx`; kfx accepts 167 of Fixpt's programs, all
agreeing.

## The REPL as FX-26 processes (2026-10-14)

C110, C111: the engine's failures are values; the REPL is
`fx26/repl-tasks.kfx`, the machine the program's own computation, the
front a process with its state in its place, each check a monitored
worker, a relay for the machine's mailbox; kayak-fx26's Rust only gives
the history's path. C103's REPL is kept behind `rust-repl` to compare: the
eight sessions give the same bytes both ways, and the latency is the same.

## §28: a quick check (2026-10-14)

C112: `scripts/check.sh --quick`, 49 s warm (the full check, about 5
minutes): no stage 0 on Fixpt, fewer incremental edits.

## §29: a failure's backtrace on the engine (2026-10-14)

C113: the procedures a failing run's continuation holds, innermost first,
with a recursion's calls counted; in the REPL and in `kayak-fx26 --run`,
which now ends as Fixpt's run does (status 70). `tests/repl/backtrace.keys`.

## §31: code a program makes and runs (2026-10-15)

Fixpt pinned at `bc3890e` (its §97, our request). KFX has `seal-code`,
`native-procedure`, `native-code?`, `(io native)` and `(subr (conv native)
...)`; `crates/kayak-jit` maps the code area twice, seals copies laid out
as Fixpt's, and enters code by a trampoline in the native convention, the
routines stubs back to it. `tests/kfx/made-code.kfx` (Fixpt's
`leaves.fx`'s adder) answers `native 42` as Rust and on Fixpt; four
programs KFX refuses and Fixpt does not, two both refuse. C116.

Then (C116): kayak-jit's routines (`poll`, `overflow`, `trap`, `cons`,
`foreign`, with panics carried past native frames, trampolines nested),
lists and fx procedures crossing, `(subr (conv fx) ...)`,
`define-convention` (Fixpt's declaration, copied at the pin) and
`native-convention`. Fixpt's `frames.fx` (a frame, a million pairs by
`cons`, `poll`, a KFX procedure called back, made at every depth of a
recursion 3000 deep) and `declared.fx` run on kayak as on Fixpt.

Then: `load-input` of a built-in file, `#x` literals, and Fixpt's arm64
encoder (`fx26:arm64.fx`) through KFX as it is: `made-encoded` encodes
`sub` by it and runs the code, as on Fixpt.

Then: Fixpt's `generated.fx` as it is (`made-generated`): a convention
read as data by Fixpt's `convention.fx`, code made from it by Fixpt's
encoder, run on kayak as on Fixpt.

Then: Fixpt's `allocated.fx` (the `bloblet` routine, cards marked) and
`linked.fx` (procedures in a code bloblet's fields, `*` and a program's
own, called by native code) run on kayak as on Fixpt.

Then (C118): Fixpt pinned at `7641962`, our requests A, B and C done
there (the reader's states and working types apart from `syn`'s, the
parser loading no reader, one-shot continuations). KFX names a type of a
load bound in a module by `select`, as Fixpt's `parser-types.fx` does;
`tests/kfx/loaded-select.kfx`, with files of its own. The survey: 11 of
150 files accepted, 59 next at a type-polymorphic `val` in a `moduleof`.

Then (C119): module types' values polymorphic in a type and that may
abort; knots through arrays, I-cells and bloblets checked as Fixpt does
(a K1 breach closed: arrays went unchecked), a bloblet's fields generic;
FX-26's `import`; `symbol-name-hash` and `string-hash`. Fixpt's
`modules/import.fx` agrees. Then a module's family named by a
parameterless abbreviation and applied, and effects selected from a
shared load: the survey, 54 of 150 files accepted.

## §31: strategy B, and Fixpt followed upstream (2026-10-16, C120, C121)

Stage A by B: kayak's front end, Fixpt's compilers ported onto it.
Fixpt's object layout built in (`fx26:layout.fx` and its signatures),
`kayak-jit`'s constants tested against it (`tests/layout.rs`); ported
files marked `fixpt-source: PATH@REV`, `scripts/fixpt-drift.py --check`
in `check.sh`; PLAN.md's pin move says so. `tests/kfx/layout.kfx` makes
a header from Fixpt's layout, as Fixpt does.

## §31: tier 1, Fixpt's cellular machine in KFX (2026-10-16, C122)

`cells/` and `crates/kayak-cells`: the heap in Fixpt's format, the
machine routine by routine as Fixpt's Rust interpreter, its words read
from Fixpt's compiler's listing. 175 of Fixpt's FX-26 programs give
Fixpt's answers (`scripts/cells-programs.py`, in `check.sh`), none
differ; seven of its eight benchmarks.
Then collected (Coopt's Cheney baseline), and with prompts, marks and
continuations: 190, all eight benchmarks.

## The pin at Fixpt 1925bca: `->`, `->*`, full literals (2026-10-16, C123)

Fixpt's `fixpt compile --full-literals`, asked for tier 1, and ten
commits of FX-26's `(-> …)` and `(->* …)`, which Fixpt's built-in
`arm64.fx` and `convention.fx` now use: KFX reads both (`(->* …)`'s
effect found from its definition's `lambda`, alone, in a `define-rec`,
in a module), and the float operations FX-26 has beyond KFX's. Two K1
breaches found and closed on the way: branches mixing a `cons` with a
list, and a module value calling its module's `->*` procedure. 194 of
Fixpt's programs agree on tier 1.

## §31: tier 1's primitives (2026-10-16, C124)

Fixpt's runtime primitives in KFX, about 300, each with Fixpt's checks
and failure messages: strings, the fixed widths, floats, bignums,
bloblets, suffix refs, flat arrays, bytevectors. 292 of Fixpt's programs
agree on tier 1, none differ.

## §31: tier 1's scheduler (2026-10-16, C125)

What FX-26's processes, `par`, `race`, `pselect` and monitors need of the
runtime, as Fixpt's `sched.rs` has it, in KFX (`cells/sched.kfx`): the
run queue, mailboxes with messages copied, I-cells, timers, cancelling,
monitored groups; the machine's poll at a time slice's end, and a
monitored task's failure caught. The scheduler itself is Fixpt's FX-26,
in the words its compiler makes. 326 of Fixpt's programs agree on tier 1,
none differ.

## The pin at Fixpt bb3f570 (2026-10-17)

Seventeen commits: one wording for each failure on every machine, calls
between the machines too deep an overflow, included names bound once at
the module, raw scalars written up for the user. Nothing kayak ported
needed carrying over. 338 of Fixpt's programs agree on tier 1, 12 new.

## Fixpt's programs and answers kept in kayak (2026-10-17, C132)

The user's: Fixpt's FX-26 test programs, 710 files, in
`tests/fx26/programs/`, and Fixpt's answers to every run the checks ask
for in `tests/fixpt-answers/`, so that the checks against Fixpt's
programs run without a clone of Fixpt, and moving the pin shows, as a
diff, how its answers moved.

## §34: the pin on Fixpt's x86_64 branch; kayak's checks on Linux (2026-10-18, C134)

The pin moved to `35c59a3`, the tip of Fixpt's `x86_64-fxjit-nativecc`,
where Fixpt builds on Linux; its drift decided (nothing carried: C134).
`scripts/check.sh` passes on Linux x86_64 for the first time, stage 0
included: Fixpt's answering machine named, answers kept by machine where
Fixpt's differ, `kayak-jit`'s arm64-only routines allowed as dead
elsewhere. Tier 1 agrees on 338 of Fixpt's programs.

## §34: made code on x86_64 Linux, the pin on Fixpt's §97 there (2026-10-19, C135)

The pin moved to `5ef9fe8`, where Fixpt's §97 runs on x86_64 (kayak's
request). `kayak-jit` runs made code on Linux x86_64 to Fixpt's
`native-x86_64.conv`: its code area, trampoline and routines, all its
tests on both machines' code. kfx's checker compares a declared
convention with the running machine's, as Fixpt's do; the corpus keeps
programs of one machine, and the five that declare arm64's convention
have x86_64 twins, which run their x86_64 code here and agree with
Fixpt.

## §34: tier 2 on x86_64 Linux (2026-10-22, C136)

The pin moved to `4caffc2`, Fixpt's `main`, where its x86_64 work now is.
`cells/hand-x64.kfx`: tier 2's machine for x86_64, `hand.kfx`'s routine
for routine, by Fixpt's FX-26 x86_64 encoder; `--hand` chooses the
machine's own. The 338 of Fixpt's programs tier 1 runs agree under it.

## §34: tiers 4 and 5 on x86_64 Linux (2026-10-22, C137)

`--compiled` on x86_64: the listing's words and register words compiled
into tier 2's x86_64 machine, as hand.kfx compiles them on arm64, by the
same tables at the same places. Every `--compiled` way of
`cells-programs.py` now runs on Linux too. `bench/fib.fx`: 0.85 s on
tier 1, 0.05 s on tier 4, 0.03 s on tier 5.

## §34: tier 6 begun on x86_64 Linux (2026-10-23, C138)

Register code as native procedures (`--direct`): no step counted at each
instruction, no return entry pushed by each call, leaving for tier 5
where tier 5 would give back. The 338 programs agree under it.
`helpers` −54%, `loop` −46%, `fib` −32% against tier 5.

## §34: tier 6 on arm64 macOS (2026-10-24, C210)

`--direct` on arm64: C138's tier 6 beside hand.kfx's tier 5, calling by
`bl` and returning by `ret`, the caller keeping its link in its record.
What decides which words and their blocks is shared by both machines now.
The 338 programs agree under it, and the 85 of kayak's own words.
`helpers` −72%, `loop` −69%, `tak` −37%, `fib` −33% against tier 5.

## §34: tier 6 allocates, on arm64 (2026-10-24, C211)

Tier 6 now allocates what tier 5 allocates itself (`cons`,
`%region-cons`, closures), leaving for tier 5 when a collection is due,
and its frames keep tier 5's links, so that once left they return by
them. The 338 programs agree under it. Against tier 5: `lists` −34%
(from −21%), `closures` −11% (from −14%: leaving at each of its 750
collections, 1000 calls deep, costs about what it saves).

## §34: more of `prim` in tiers 5 and 6, on arm64 (2026-10-24, C212)

arm64's tier 5 now does `setfield`, `%make-box`, `%make-frozen`,
`%fx26-procedure?` and `%fx26-mul` of fixnums itself, rather than give
them back, and tier 6 takes the words that have them: 52% of the 338
programs' register words are tier 6's (from 42%), 85% of those not the
scheduler's. The 338 programs agree under every way.

---

The sections below came from a survey of `TODO.md` on 2026-12-12 (C820):
what was finished, or tried and dropped, by then, under the section
numbers it had there. Where a number also appears above (§13, §15), both
parts are that section's. A section still partly open is in `TODO.md` too,
under the same number.

## Next, in order (the user, 2026-10-27; C258-C366)

The user's order: "File all of these as todo's. Then do tier 1's missing
primitives. After that, register code stage 3. After that,
specialization." What was done of it; what each step found and left is in
`TODO.md`'s section of the same name.

- **Tier 1's missing primitives** (C258): `string->list` and
  `symbol->string`, each a `prim` of tier 1's (`o-string-list`,
  `o-symbol-string`), the tiers after it calling out to it; the 64-bit
  integers' operations tier 1 had already. `kayak/datum/string-list.fx` on
  every tier. `scheme-bench/peval.fx` then ran on tiers 1-6, its answer
  Fixpt's (2000 iterations 281 s on tier 6, a benchmark to measure
  against Fixpt's). The KFX compiler run on tier 6 grew its heap to
  248 GB (filed in `TODO.md`); C366 found most of tier 1's share of it
  (two bignums for every `i64` operation, `list->string` a character at a
  time) and put the compiler on tier 1 in the full check
  (`scripts/selfhost-cells.sh`).
- **Register code stage 3** (C259, `docs/research/register-code.md`):
  regions (`letregion`, closures made in a region), bloblets and
  blobrefs as Fixpt's `r-bloblet-op`, a flat sum's `tagcase`, modules,
  `with` and reshaping, in `fx26/regs-gen.kfx`. Where kayak's stack words
  were Fixpt's, 830 register words Fixpt's exactly, 9 differing, none
  declined.
- **Specialization** (C260): a procedure taking a lambda it only calls
  copied for the lambda given (`map-add@lambda@730`), as Fixpt's
  `c-record-inline`, `c-make-copy` and `r-specialize`
  (`r-call-only`, `r-twins-copies!`, `r-specialized-call`). The 4
  programs with copies had Fixpt's stack words (299 in all), 910 register
  words were Fixpt's exactly, 7 differ (item 8 of the TODO section).
  `bench/closures` on tier 6 220 million cycles, Fixpt's listing 218
  (from 253).
- **Compile memory and time** (C261-C266, C269, C476): kayak compiled
  10-30x slower than Fixpt, mostly in page faults. The listing joined at
  once rather than appended piece by piece (C261, `string-list-append`);
  kayak-rt's primitives' table read once (C262); the analyses' name lists
  made once (C264); words named apart without making their names'
  characters, which had been quadratic in the words (C265); the listing
  written word by word, globals and call facts by name (C266); the
  checker's cheap fixes (C269). The 55 GB case, kayak's FX-26 compiler
  compiling the KFX compiler to cells, went to 3.65 s and 2.2 GB
  (Fixpt: 4.0 s, 0.49 GB). Fixpt made the syscall change asked of it
  (5731f52, the pin since C263): syscalls of no required effect, and
  `kayak:string-utf8-length/1`, which kayak-rt, the engine and tier 1
  give. The plan of a `string-list-append` as one buffer sized by that
  syscall, in the engine's own files, was not built: kfx's Rust joins the
  strings once instead (`kayak_rt::strings_joined`, C476), the KFX
  definition, pairwise, kept as the meaning Fixpt, tier 1 and the engine
  run.
- **FX-26's features since the pin moved to 5731f52** (item 4b), done
  of it: `attempt` in the checker, the engine and tier 1 (C297), in KFX
  (C415), the processes' primitives (C295, C298); strings at a region,
  `(stringof r)`, in kayak's FX-26 (C285); module parameters of every
  kind, `(module-parameters ())`, a module's expressions as its items,
  `load-moduleof` (C286); `restrict` and `the` sealing a module (C287);
  local modules, shared loads, includes of loads (C288); a program's
  top-level `include`, in the engine and kc, KFX still refusing it
  (C599); a list nothing places at `(acyclic heap)` (Fixpt's e4af8997),
  with frozen covariance and masking's reads and writes (C284).
- **FX-26's features since the pin moved to 63b95ef** (item 4c), done of
  it:
  - `stage`, evidence and sessions on the compiled tiers (C335-C344,
    `docs/research/compiled-stage.md`): 22 of Fixpt's 23 stage programs
    on all seven tiers, staged words compiled to machine code on x86_64.
    Not KFX (not needed there).
  - From Fixpt 19b31f1 and 8616f2f (C314, C341): a compiled word's code in
    its own bloblet (Fixpt's 516abc8e) on x86_64, C342 to C344
    (`docs/research/word-code.md`); `attempt-within` and `dlambda`
    descriptions (C315). arm64's part is left.
  - A query layer keyed by the names a form's check reads, not the chain
    of every form before it (the user's Salsa-like idea, 2026-11-06):
    `lib/query.kfx` (C384), then kc, a compiler that stays running (C398
    on).
  - Reps compared byte for byte with Fixpt's (C346-C349, C352): `fixpt
    check --reps` (asked of Fixpt, C350), `tests/reps-passing`,
    `checks-summary reps`; 431 programs the same at C352 (445 on the list
    since C558). What differs is left.
  - Types as reps, Fixpt's "heap types" (`docs/research/type-reps.md`,
    C299): the crate taken whole and `rep-of-nodes`/`rep-nodes` (C300),
    kayak's export and import (C301-C303, 1334 of 1365 definitions round
    trip), `stage` on reps (C304-C315, C337-C340). The facts by rep and
    the 31 declined are left.
  - **The race in Fixpt's `process/basic.fx`** (seen once, 2026-11-01,
    under `--regs --compiled --gc-stress`: its `wait-for` returned on
    `exited` without a last `process-output`): Fixpt's to fix, and fixed
    by Fixpt's 19b31f10 ("`process/basic.fx` takes the output once
    more"), taken with the pin in C314.
  - Fixpt's e2f3f0f6 (a bloblet's values by their index, its §205): its
    Rust heap's accessors and a lint, nothing of FX-26's; nothing to port.
  - **Abandoned: the compiler on the IR engine again** (found 2026-11-03,
    C318: the engine has no `rep-nodes` or `rep-of-nodes`, which the
    checker uses since C301, so `kayak-fx26 --run kfx/…` failed). The
    plan was the engine's ops, a check that runs it, and an
    `engine-bench.py` row. C366 restored the second self-hosting on tier
    1's cellular path instead (`scripts/selfhost-cells.sh`, in the full
    check), and `docs/direction.md` §7 retires the IR engine; the broken
    path is noted in `TODO.md` §21.
- **Tiny slices, measured** (6b, 2026-10-28; C280):
  `preempt/allocating.fx`'s `--slice 2` ways were the check's longest
  tests (`--compiled --slice 2` 116 s alone). At 25,000 iterations, slice
  2, tier 1 ran 325M cells, about 6,500 a loop iteration, `%sched` 28% of
  them, and collected 226 times (8 at slice 16): the scheduler's design,
  ported from Fixpt, whose interpreter has the same steep curve. Tiers 2
  and 4 were slower there than tier 1, the hand machine entered 180M times.
  Not worth fixing for real slices (65,536 polls). Done instead: the
  check's slices four or five, jittered by a fixed-seed generator
  (`--slice 4 --slice-jitter 1`), every such way 16-24 s.

## 13. The checker: what it no longer lacks (C20, C46)

- **Effect polymorphism** (C46): `(poly ((e effect) …) …)`, effect rows
  solved at calls, families over effects; a procedure whose effect is a
  binder's is an `async fn`.
- **Messages say the line**: they name the file and line of the innermost
  list, then the definition (`DONE.md` §7); what is left of positions is
  `TODO.md` §7.
- **`spin` only where needed** (C20): FX-26's size-change check, a subset,
  so a recursion that ends needs no `spin` (see "Termination: recursion
  that ends needs no `spin`").

## 14. Places as lifetimes (C30-C42, C270, C478, C778-C784)

The rule (`docs/research/places.md`): a region's Rust lifetime is the
lifetime of the place its data lives in; a region variable is a lifetime
parameter, ranging over places. Built:
- **`letrena r`** an arena for its body, `'r` its lifetime, `rcons` and
  `rnew` made in it, freed when the body ends (C30); a `letrena` naming
  an outer one's place.
- **Places given to procedures** (C34), `<'p, …>` and `&'p Place_P`;
  regions within places, `(r region p)` at `'p`, families over places
  (C40); `rlambda` (C38); type abbreviations over regions as aliases over
  lifetimes (C39).
- **Region polymorphism as lifetime polymorphism** (C42):
  `fn f<'r>(xs: ListAt<'r, i64>)`.
- **Datatypes over regions** at their lifetimes, `Rose<'r, T>`, with heap
  twins (C270, C271); every reference a `Handle<'r, T>` (C478).
- **`letregion`** makes no place: its data is the heap's.
- **`letreap`** was taken as a `letrena` (see "`letreap`"), not excluded
  as the rule first said.
- **Frozen data into a place** (C780, C783), and since step 3 a region's
  every object, pairs, cells, bloblets, bytevectors and datatypes, in its
  place's space of the collected heap, by the space's bump; the typed
  arenas gone (C778-C784). What is left (the heap's own lifetime) is in
  `TODO.md` §14.

## 15. Flat data: blobrefs, flat sums, masking (C31-C33, C182)

- **Flat products and arrays reached through `blobref`** (C31, C32):
  bloblets and blobrefs in safe Rust, FX-26's model whole (any offset,
  `blobref+`), a typed suffix where the program reads one flat from
  offset 0 (`TBloblet<Fs, S>`), as fast as a hand-written `#[repr(C)]`
  struct of cells.
- **Flat sums** (C33): keyed `(sumof u8|u16|u32 …)`, `blobref-variant!`,
  `tagcase` on a blobref, in C31's words.
- **Masking** (C182): FX-87's masking at Fixpt's forms, in the checker
  KFX shares.

## 16. Escapes, then FX-26 at large (C46, C58-C66, C105, C106, C398 on)

Escapes were done first (C18). The rest of the section:
- **Marks** (C106): `make-continuation-mark-key`, `with-mark`,
  `first-mark` in KFX's Rust, a thread's stack of marks, futures' marks
  per poll. `current-marks` and `marks-of` are left in `TODO.md` §27.
- **`proj` of `abort-current-continuation`**, as Fixpt's `control/` tests
  write it (C105): an abort or escape through `proj`s, called, written as
  the primitive's call.
- **A `poly` over effects** (C46), so a procedure taking a procedure that
  may abort need not say on which region.
- **The broader FX-26**: FX-26's engine, with a collected heap (C58,
  C64), bignums, unions (C57, C62, C75, C353-C357), delimited control and
  marks (C72), modules as values (C170, C171, C286-C288); Fixpt's ladder of
  tiers to native code (§31, §34); kc, a compiler of FX-26 with both a
  Rust and a native back end (C398, C399). The question whether to keep
  targeting Rust (`PLAN.md` §5) was answered by having both.

## 17. Small things noticed (several dates)

- **`letrena`'s rest, datatypes**: datatypes over regions used in a
  `letrena` keep their regions as lifetimes and are made in the place
  (C270, C271; in its space since C784).
- **`(define x e)` with no type** is KFX (commit c212539e03, "Definitions
  with no type: elaboration"): the checker finds the type and tells the
  emitter. A literal with nothing expected is still refused, by KFX's own
  rule (`kfx-stricter`).
- **`proj` of a primitive** (C105): an abort or escape through `proj`s,
  called; `proj` was checked, its arguments in its binders' order, since
  C40.
- **A `lambda` of more than four parameters** (C493): `lambdaN` gone; a
  closure has `closure0` to `closure6`.
- **Allocation**, `Box::leak` one object at a time: safe typed arenas
  (C43), then kayak-rt's own heap of Fixpt's words, collected (C495,
  C507-C511), closures in it (C481, C501), a region's data in its place's
  space (C778-C784).
- **Shifts**: KFX has `int` (C15), and `i64-shl` and `i64-shr` take their
  count as one (`check-defs.kfx`); tier 1, the engine and `lib/db.kfx`
  use them.

## 19. Modules (C85, C88, C89, C408)

After the first step (C19):
- **A module's datatype whose tag another has** (C408): the checker notes
  at each `tagcase` which datatype (`tagcase-datatype D`), the emitter
  writes the arms' enum from it; `tests/kfx/module-shared-tag.kfx`.
- **A module's types with parameters** (C89): families inside and out,
  expanded where applied.
- **Items naming later items**, as FX-26's `letrec*` (C85): checked in an
  order their references allow, groups as `define-rec`.
- **`load-module` of a file** (C88): the driver reads it and those it
  loads, each load spliced in as a module, its own Rust `mod`.

## 20. Performance: what the benchmarks showed (C41-C43, C481, C778-C784)

- **Procedures over regions take lifetimes** (C42).
- **Heap allocation, a `malloc` each**: safe typed arenas only, the
  user's ruling (C43); a closure then still a `Box` each, and a region's
  heap data too. Both gone since: closures are objects of kayak-rt's heap
  (C481, C501), a region's data is in its place's space (C778-C784).
- **The arena's cells were `OnceCell`s**, a flag at each allocation: the
  typed arenas are gone, a region's objects made by its space's bump
  (C778-C784).
- **Rust's keywords as names** (C41): `r#loop`.

## 21. FX-26 as well, on an asynchronous runtime (2026-10-12 to 2026-11-22; C45-C66, C267, C366, C371-C387, C478-C523)

The user's next goal after the closed loop (`PLAN.md` §6, §6.5): the
compiler async, a runtime for FX-26 at large, in phases A to D.

Phase A:
- **The research note**: `docs/research/async-rust.md`, with the
  prototype `kayak-rt/src/suspend.rs` (C45).
- **Suspension in the checker and emitter** (C45): `(comefrom r)`,
  `abort-with-continuation`, `async fn` by effect, suspending prompts and
  procedure values; ping-pong and promises in the corpus.
- **A library of tasks in KFX**: `lib/tasks.kfx` (C47), the scheduler a
  KFX library over `abort-with-continuation`, no executor in Rust.
- **Record and replay** in KFX (C48), live and joined to the loop (C51,
  `lib/world.kfx`, `lib/live.kfx`), the log as text; seeded delays and
  faults and the determinism check (C53, `lib/sim.kfx`).
- **I/O and bytes** as Fixpt 17ac0c5 has them (C49); a bytevector at a
  place's (a `letrena`'s) region, made in its arena and freed with it
  (`BytesAt<'r>`, `make_bytevector_in`; C267).
- **Corpus programs, compared with Fixpt**: ping-pong and promises (C45);
  the whole corpus in the async mode gives Fixpt's answers
  (`scripts/async-check.sh`, in the full check; C376).
- **Incremental compiling**: `Emit(form)` and `Check(form)` kept between
  compiles (C54, C55), each keyed by what the form reads, by name (C384),
  the machinery a library, `lib/query.kfx`; the memo format made for
  reading (C386); the compiler's identity in the memo file (C387).

Phase B: the checker grown to FX-26's: by C208 it refused none of the
433 programs Fixpt accepted (§30).

Phase C:
- **An IR** for FX-26 (`fx26/ir.kfx`, C58), and **the engine in KFX**
  (K7): a CEK machine over it, its frames in its heap, composable
  continuations (C58); its own collected heap (C64); a REPL (C65); its
  tasks on tier 1's scheduler (C219, C334).
- **K6**: Fixpt's programs run on the engine and compared (C59: 97 of the
  105 kfx accepted agreed, none differed; since then
  `tests/engine-fixpt-passing`, `tests/engine-beyond-passing`).
- **Reclaiming kayak-rt's heap**, tabled on 2026-11-07, was taken up
  under TODO §54: a census of what the stack reaches (C480), then a
  mostly-copying collector of a thread's pages, Bartlett's, rather than
  the non-moving mark-sweep sketched here (C507-C513), a write barrier
  and minor collections (C516, C522), the heap shared as `kayak-heap`
  (C535-C540). Research note: `docs/research/kayak-rt-gc.md`.
- **The emitter's async mode** (C371-C382): every procedure an `async
  fn`; the compiler built so makes itself, and each corpus program gives
  Fixpt's answer (`scripts/async-check.sh`). Leaves plain `fn`s (C377: 494
  of the compiler's; 3.65 s to 3.43 s). Fuel charged, `main` a
  `kayak-sched` task (C378); calls boxed and charged only within
  recursion groups, the call graph's strongly connected components
  (C379: 21.9 G instructions, the synchronous build 12.1 G); processes
  tasks of the same scheduler (C380); the standard streams and
  `sleep-until` through kayak-runner (C381), and files, the terminal's
  modes and programs run beside this one (C382). Waits where nothing may
  wait refused by effect where kayak's code runs to its end (C388);
  masking a wait leaves `spin` and the `io` split, at Fixpt 0d933ff
  (C393).
- **The second self-hosting** restored on tier 1 (C366): the compiler on
  tier 1 makes `boot/src/kfx/` byte for byte, checked in the full check
  (`scripts/selfhost-cells.sh`, 97 s, 7.5 GB). Earlier, on the IR engine
  (C66, 278 s).
- **Abandoned: the IR engine's self-hosting path**
  (`scripts/selfhost-engine.sh`, C66): broken (no `rep-nodes`) and left,
  as `docs/direction.md` §7 retires that runtime in favour of one in
  Rust, Coopt's style.

Phase D: more code generators: compiled words (tier 4, C128), register
code and native code (tiers 5 and 6, C129-C131, C136-C138, C210-C212),
and kc's two back ends (C399 on).

## 22. The front end, shared (2026-10-12 to 2026-10-30; C56, C62, C71, C75, C88, C119, C157-C163, C170-C175, C187, C286-C288)

`docs/research/front-end.md`'s plan, the checker grown to FX-26's in
place:
- Stage 1, the cheap names (C56): standard operations, symbols, arrays
  of values; `string-hash` and `symbol-name-hash` as Fixpt's FNV-1a, to
  the bit (C119).
- Stage 3, unions of shapes and `datum`: first the checker's and the
  engine's, refused for Rust (C62); then in KFX too, as a uniform
  `Value` (C75, C77; §24), reversing C57.
- Stage 4, modules' remaining forms: `load-module` and modules in
  modules (C88), first-class modules, loads, `extend` (C170-C172),
  module parameters of every kind, `restrict`, local modules and shared
  loads (C286-C288).
- Stage 5 in the checker and the engine: variadic procedures (C71),
  sizes (C157-C163, lemmas C185), higher kinds (C173), recursive types
  (C174). KFX refuses each in its restriction pass.
- **First-class polymorphism** for the engine's checker: rank 2 in
  regions (C107), then poly types of types and sizes written in a type,
  `plambda`/`proj`/calls of one (C159), effect binders (C288); KFX
  refuses them (Rust has no type-polymorphic closure).

By C208 the checker refused none of the 433 programs Fixpt accepted.

## 23. FX-26's engine (2026-10-12 to 2026-10-28; C58-C60, C64-C66, C68-C74, C77, C215, C219, C224, C334)

- The core, the corpus's forms, Fixpt's programs compared (C58, C59): 49
  of 53 corpus programs and 97 of the 105 Fixpt programs kfx accepted
  agreed; none differed.
- The collector (C64, in KFX); the second self-hosting (C66: the compiler
  on the engine makes `boot/src/kfx/`, 278 s); a REPL (C65).
- Bloblets and blobrefs on the engine (C215).
- FX-26 beyond KFX: rather than an FX-26 mode in the checker, one checker
  saying what FX-26 says and KFX's restrictions a pass after it, which
  the engine does not run (C60): composable continuations at FX-26's
  type, `proj` of control primitives, then unions (C62), `cwcc` (C168).
- On the engine too: pairs and `nil` (C68), variadics (C71), marks
  (C72), `datum` and quotes (C77, C79), sizes and the rest
  (`tests/engine-beyond-passing`).
- Its tasks on the scheduler: processes on the engine's scheduler (C219),
  tier 1's scheduler state shared (C334).
- A GC for kayak-rt itself, a research note: `docs/research/kayak-rt-gc.md`
  (built later under TODO §54).
- Raised with Fixpt: `native/mixed.fx`'s `#<continuation>` on its default
  machine; fixed by Fixpt `19973abf`, at the pin since C224.

## 24. A uniform value beside unboxed generics (2026-10-12 to 2026-11-25; C75, C77, C79, C80, C82, C84, C187, C529)

The user's proposal: unions, `datum` and first-class `poly` for KFX, as a
`Value` where types are not known and Rust's generics, unboxed, where
they are (`docs/research/uniform-values.md`).
- Step 1 (C75): unions, `typecase`, the shape tests, `false`, `pairof` of
  a list: `Value`, boxed and unboxed at the checker's facts.
- Step 2 (C77): `datum`; pairs of a union's as `Value`s; `car` and `cdr`
  of a union; `quote` of any datum KFX reads; a typed list given as a
  datum by a view; `typecase` as FX-26 writes it.
- Quasiquote; quotes interned in the engine (C79). The reader's `#(...)`
  and dotted lists, in quotes (C80).
- A procedure given where one of a union's parameters or result is
  wanted, wrapped (C82).
- Datatypes as union members; the first union in the compiler's own code
  (`find-family`) (C84).
- A local named `nil` (or `cons`, `append`): the checker takes it, as
  FX-26 does (`datum/quote-shadowed`); KFX's restriction pass refuses it
  (`reserved-bound`; C187).
- `bytevector` in `datum`: `(bytevectorof const)` a member, `bytevector?`
  its test (C529).

## 25. FX-26 beyond KFX: what is left, by subsystem (2026-10-12 to 2026-10-30; C88, C157-C175, C185, C215, C257, C286-C288)

After C68-C74 the engine agreed on 31 of Fixpt's programs beyond KFX and
its checker refused 165. Each subsystem was taken on in the checker and
the engine:
- Modules, FX-26's: first-class modules, parameterised module types,
  `extend`, `load-module` (C87-C89, C170-C172, C213, C286-C288).
- Sizes: `(nat k)`, `nlist`, a test's propositions, `proves`, lemmas
  (C157-C163, C185, C207).
- Higher kinds (C173). First-class `poly` (C159) and recursive types,
  `mu` (C174). `datum` with C75's uniform values, `letfreeze`, `const`
  (C161), quasiquote, vectors (C77-C80).
- Bloblets in the engine (C215).
- The K1 gap (C81, C88): FX-26's typing of `cons` taken, a pair at a
  region of its own where nothing says one (C257).

By C208 the checker refused none of the programs Fixpt accepted; the
engine runs Fixpt's modules, sizes, higher-kinds, datum and lemmas
programs (`tests/engine-fixpt-passing`, `tests/engine-beyond-passing`). Fixpt's newer programs brought refusals back (40 of 535 at C279; 150
at C819): TODO §25.

## 26. The compiler in modules (2026-10-12/13; C91-C93)

- Modules `termination`, `restrictions`, `incremental`, `expressions`,
  `emitter`, `writing`; memos per item inside a module, for checking and
  emitting; a warm compile 0.02 s dearer than with no modules (C91, C92).
- Comments between a module's items: strings again, as FX-26 now takes
  them, and comments in the Rust (C93).

## 27. The REPL (2026-10-13 to 2026-11-12; C94-C98, C103, C111, C179, C219, C387, C397)

- Stage 1 (C94): entries run while the next is typed, each a task on the
  machine (fuel, parked registers), a live line rewritten in place, `%k`,
  waiting on a pending `%k`, ^C, effects deciding which run together;
  scripted sessions (`tests/repl/`, `scripts/repl-sessions.py`).
- Stages 2 and 3 (C95): editing, history, Tab; Fixpt's commands.
- Checking as you type (C96), hints at a hole and the underline (C97);
  type variables said by their binders' names (C98).
- The machine on a thread of its own (C103).
- Processes: the engine's (C219, its scheduler `fx26:processes.fx`,
  C218); the REPL's front and machine as FX-26 processes, a `spawn`
  (C111). Monitors on the engine too (C219).
- The emitter's memos gave wrong Rust (2026-10-14 and 2026-10-16): a memo
  file made by an intermediate compiler held, under a key today's sources
  made, Rust without today's checker facts. Fixed by the compiler's
  identity in the memo file: a file of another compiler gives no memos
  (C387).
- A local lambda's reads of globals inside a global's value: a local
  `letrec`'s procedures need not name the globals they read, as Fixpt's
  (C179); `processes/pselect-stop.fx` accepted.
- `(listof int)`, a `listof` with no region, crashed the checker (`car:
  nil`); it is `(listof T acyclic)`, as Fixpt has it (C397).

## 28. A quick check (2026-10-14 to 2026-10-27; C112, C141, C254)

- `scripts/check.sh --quick`, 49 s warm against about 5 minutes: every
  step but Fixpt's runs of the compiler (stage 0), fewer incremental
  edits (C112).
- Stage 0 on Fixpt's fastest machine sped up in Fixpt (`4ab77e92`): about
  610 s to 25 s a run (C141).
- A cheaper K1 than running the compiler on Fixpt: `fixpt check` of each
  KFX unit (the compiler, the engine, tier 1), `scripts/fixpt-accepts.py`,
  under 4 s for the three against stage 0's 25 s, in every check (C254).

## 29. KFX-level backtraces on the engine (2026-10-14; C113)

A failure on the engine says its procedures, innermost first (at most 16
lines and a count of the rest), in the REPL and in `kayak-fx26 --run`,
which now ends with status 70, as Fixpt's run does. Fixpt has no
backtrace on any machine: a kayak addition.

## 30. The checker for FX-26 at large (2026-10-14 to 2026-11-03; C114, C154-C208, C312)

The measure (C114): `crates/kayak-checks/tests/checkers.rs`; the plan,
`docs/research/fx26-checker.md`. On 2026-10-14, of 357 programs Fixpt
accepted: 22 the same, 52 alike, 110 different, 173 refused by kayak.
- Printing as Fixpt prints: effects sorted, abbreviations by name (C164;
  base types by the latest, C165), module types for most (C165:
  datatypes, nested and loaded modules), a fresh region's name (C166).
- The restriction pass begun (C154): `kfx-restricted` notes, kfx's
  `restrict` refuses; moved: a constant's effects (C154), reals written
  past KFX's way (C155), FX-26's names (C156), sizes (C157-C160), `const`
  regions and `letfreeze` (C161), specifications (C162), what a test
  proves (C163), a bloblet's width (C167), `cwcc` (C168), `race` (C169),
  first-class modules (C170-C172), higher kinds (C173), `mu` (C174),
  general flat arrays (C175).
- The programs the comparison left, each accepted: redefinition at
  another type under `--check` (C202; C180 a placeholder binding no
  redefinition), `modules/load-layers.fx` (C203), `regions/distinct-swap.fx`
  (C204), `conventions/poly.fx` (C205; convention binders, C181),
  `run/acyclic-in-a-place.fx` and `run/letfreeze-into-place.fx` (C206),
  `sizes/narrayof-lengths.fx` (C207), `made-code/leaves.fx` and
  `made-code-x86_64/leaves.fx` (C208). Also: `nat?`, `certify-nat` (C187),
  fixed widths (C183), the kinds `data`, `sendable`, `flat` (C186),
  termination as Fixpt's (C179), paths narrowed by a test (C196), `cons`
  as a value at Fixpt's type (C197). On 2026-10-25 (C208): of the 433
  programs Fixpt accepted none refused, 369 the same, 64 differing in
  printing; the 336 it refused all refused.
- Refusals in Fixpt's words, compared by the checkers' test (C312): of
  406 programs Fixpt refused, 46 in Fixpt's words before, 122 after.

## 31. FX-26 to native code, as Fixpt's ladder (2026-10-15 to 2026-10-27, C116–C260; parts later, C435, C594)

The plan (`docs/research/native.md`): tiers 0 to 6 (the engine; cells
interpreted; the hand machine; stencils; cells compiled; register code;
the native convention), Fixpt's formats taken whole, code bloblets in a
double-mapped code area, `unsafe` in one crate (`kayak-jit`). What is
left of it is in TODO §31.

**Stage A's source, step 1.** Module files in KFX, and Fixpt's front
end's files surveyed again to choose where stage A comes from
(`scripts/survey-front-end.py`; C117–C119: loads shared, files of
`module-parameters`, module types' polymorphic and aborting values,
`import`; at Fixpt `7641962`, 54 of 150 files accepted). Chosen:
strategy B (the user, 2026-10-16; C120, C121): Fixpt's compilers, which
use `wcell`, `tword`, `wglobal`, ported onto kayak's checker, not taken
through KFX; Fixpt followed upstream by the pin (`built-in.py`,
`fixpt-drift.py`, words compared). Fixed on the way: kfx's stack
overflow on `check-holds-types.fx` and `check-modules-types.fx` (C119,
56 accepted then); a nested load's path joined to an absolute one
(C121, `input-nested`).

**Tier 1, cells interpreted** (`cells/`):
- The layout table for KFX: Fixpt's `layout.fx` built in, `kayak-jit`'s
  constants tested against it (C121).
- The heap in Fixpt's format and Fixpt's cellular machine in KFX, on the
  words Fixpt's compiler lists, with Coopt's Cheney collector as its
  baseline; prompts, marks and continuations but routines 51–55 (C122;
  at Fixpt 1925bca, 194 of Fixpt's programs agree, 0 differ).
- Fixpt's full listings (`--full-literals`) read; three gaps in them
  worked around (C123).
- The primitives, Fixpt's runtime's (C124; 292 agree), and the
  scheduler's runtime (C125; 326 agree): processes, `par`, `race`,
  `pselect`, monitors, preemption, the clock.
- Processes on kayak's own words and on the engine (C219): the forms
  made as Fixpt's parser makes them, the engine's scheduler
  `vsched.kfx`. Then (C220) `cwcc`, `f32`, flat arrays, eqtables,
  `native-convention` on the engine; eqtables, `assume`, `assert`,
  `list->string`, `string->symbol` on tier 1. `%sched`'s standard input
  (op 43) with `read-byte`, on both, came with FX-26's I/O (C232).
- Kayak's compiler to cells (C221), adapters too (C230).
- Code a program makes, on tier 1 (C226, by syscalls, C225): a code
  area, `seal-code`, native closures called; the convention's routines
  on tier 1's heap (C227); callbacks on every tier (C228); collections
  under native frames, by their stack maps, and code no longer reached
  freed (C229); adapters between the conventions (C230).
- Weak pairs and `%fx26-intern-datum` (Fixpt's weak table) on tier 1,
  quoted data interned (C231). FX-26's I/O on every machine, the input
  waited for by one kayak-rt syscall, `io:stdin-wait/1` (C232).

**The departures review** (the user, 2026-10-26: "I'm sure some are
totally reasonable, but I'd like to have better awareness of them
regardless"). The note, each departure what kayak does, what Fixpt does
or means to, and why: `docs/research/departures.md` (C231). The review
was done the same day (C233), its decisions recorded there and in TODO
§31; those that defer work (departures 1–4, 7–10, 12, the object-model
probe, space efficiency) stay in TODO. Done of it:
- **Convention changes go to Fixpt first** (departure 4: "We can try
  delivering the request to the fixpt team"): the suffix stub written as
  a request, `docs/research/code-stubs.md` (C230), its prompt given to
  the user; Fixpt did it the same night (`8c7111d`), and kayak took it
  with the pin (C234): the code area in two parts, every cellular word
  with the stub that enters `foreign` as its suffix, `(code-always-runs)`.
- **Departure 13, values as addresses** (the user: "Let's kill
  `--indexes`"): addresses the one mode; `--indexes` removed from tier 1
  and tiers 2-6 and from `cells-programs`' ways (C244). arm64's base
  register is left (TODO).
- **Departure 3**: `run-fixpt-programs` reports
  `native/crossing-overflow.fx` as a known difference, not a failure
  (`BEYOND_KNOWN`, C594).
- **KFX a sublanguage of FX-26** (C254): Fixpt accepts each of kayak's
  KFX units (`fixpt-accepts.py`); the knot rule through conventions
  (C255), `car`/`cdr` of a union's pair (C256), `cons` at a region of its
  own (C257); `scheme-bench/` and kayak's own programs in the checkers'
  comparison.

**Performance before the Coopt adoption** (departure 11; the user:
"Frankly I was shocked by the overheads you measured, so hopefully we can
address the bulk of that *before* undertaking the Coopt adoption").
Measured 2026-10-26, x86_64 Linux, best of 3, ms, kayak's ~6 ms start-up
taken off, kayak's tier against Fixpt's machine of the same kind:

| program  | t1/rsinterp | t2/asminterp | t4/rsjit-cellcc | t5/regs-rsjit-cellcc | t6/regs-rsjit-nativecc |
| fib      | 753/292     | 91/38        | 54/27           | 21/12.5              | 16/6.3  |
| tak      | 342/104     | 35/16        | 20/10           | 11/3.7               | 10/2.0  |
| loop     | 3062/868    | 297/117      | 122/77          | 36/24                | 22/9.5  |
| lists    | 1912/634    | 201/119      | 118/102         | 58/15                | 48/11   |
| closures | 2604/962    | 280/154      | 171/123         | 89/25                | 81/18   |
| helpers  | 4128/1637   | 336/159      | 240/122         | 32/14                | 23/6.4  |

- **0. The I/O leak** (departure 14), in part (C233): KFX's built-ins'
  constant results made once, the standard streams' text and the input's
  read-ahead no longer leaking per call (tier 1's `write-out` had grown
  ~32 bytes a call). `read-file`, `list-dir`, `args`, `write-file` are
  left (TODO).
- **0a. The engine's tail calls through `tagcase`** (C236): `vm.kfx`'s
  `run` and `tagcase-step` called each other, a Rust call each time (10M
  iterations 930 MB, 40M an abort); the engine's steps now in one loop,
  proper tail calls through every helper.
- **0b. Fixpt's backward scan for a bloblet's header** (departure 15;
  C237): tier 1 assumed the header just before the suffix whenever there
  was no trailer, a latent bug for trailer-less bloblets with fields. One
  lookup, `header-index`, for `forward-object!`, `weak-after` and
  `code-marked!`; weak pairs in Fixpt's layout.
- **1. Heap sizing as Fixpt's** (C238): tier 1's first space a nursery's
  size, growth by what lives; collections were a quarter of the gap, not
  most.
- **2. `perf` of `tak` and `lists` on tier 6** (C239): 2.8x and 1.7x
  behind at a measurable size, 93-95% in tier 6's own code. Then a
  jitdump for `perf annotate` (C240), and start-up on its own (C243):
  the stacks reserved, not written, 1.3 ms a start; tier 2's encoding
  0.3 ms, not the cost guessed; the rest the kernel's loading of the
  binary.
- **3. The call protocol**, in part: from C240's annotation, no bounds
  check on a slot the frame holds, a frame's slots in one move, a
  comparison fused with its branch (C241); registers' knowledge of the
  frame (C242); the entry's fills, guard count and fuel (C251, -14.6%
  cycles). The call itself is left (TODO).
- **Debug info for FX-26**: tier 1's listings carry each word's line
  table and `kayak-cells --profile` counts cells by source line (C245);
  tier 4's jitdump `JIT_CODE_DEBUG_INFO` records, so `perf annotate -l`
  shows FX-26 lines (C246); columns by `KAYAK_JITDUMP=expr` and
  `scripts/perf-expr.py` (C247); register code's line tables, tiers 5-6
  (C249).
- **Register code from kayak's compiler** (`docs/research/
  register-code.md`): stage 1 (C248); inlining, unrolling and constant
  globals (C252); stage 2, closures, `letrec`, `tagcase`, `apply`, `list`
  (C253: 733 register words Fixpt's exactly); stage 3, regions,
  bloblets, flat sums, modules (C259: 830); stage 4, specialization
  (C260: 910, 7 differ).

**`->*` groups as Fixpt's.** A `define-rec`'s members found callees
first, each by the members it calls, and `->*` in a local `letrec`
(C191); a module maker's `->*` items found in order (C435). (The item
said KFX took a `define-rec` as one component, C123, and refused `->*`
in a module's items and `letrec`.)

**Tier 2, the hand machine** (`cells/hand.kfx`, emitted by KFX with
`fx26:arm64.fx`, on tier 1's memory shared; C126): flat arrays shared
with native code; entry, `NEXT`, exit, stack and control routines (23
routines, 326 agree, `--hand`); calls (`call`, `tailcall`, `tcall`,
`ttailcall`), `free`, `field`, allocation (`cons`, `closure`), `prim`'s
`%region-cons`, `global!`, `field@`: every routine Fixpt's hand machine
has in arm64 but `halt` and `execute`. A native procedure of four
parameters (`native_procedure4`).

**Tiers 4, 5 and 6.** Tier 4 (C128): the listing's words compiled with
tier 2's routines (`--compiled`), 326 agree. Tier 5 (C129): register
code read from Fixpt's listings and interpreted by tier 1 (`--regs`),
then compiled into the hand machine (C130, `helpers` 99 ms to 21); its
calls by link (`blr`), and calls of stack code (C131); more of `prim`
done itself (C212). Tier 6 (C138 on x86_64, C210 on arm64): register
code as native procedures.

**Made code** (Fixpt's §97 operations in KFX, the code area, the
trampoline, `tests/kfx/made-code.kfx`; C116): the routines `poll`,
`overflow`, `trap`, `cons`, `foreign`; lists and fx procedures crossing;
`define-convention`, `native-convention` (Fixpt's `frames.fx`,
`declared.fx`); `load-input` of a built-in file, `fx26:arm64.fx` and
`fx26:convention.fx` as they are (`made-encoded`, `made-generated`);
`allocated.fx`, `linked.fx` (`made-allocated`, `made-linked`); fields
beside code, written through; the `bloblet` routine; the write barrier's
cards.

**Kayak's own code generator** (`fx26/cg.kfx`, `kayak-fx26 --cells`;
C133): Fixpt's compiler written in FX-26 ported to KFX, its words run
every way Fixpt's are (`cells-programs.py --ours`; 77 programs agree at
first). Then modules (C144), regions (C145), prompts (C146), bloblets
and floats (C152), `case` and `typecase` (C153), calls in the fx
convention and `proj` (C209); flat sums' `tagcase` of a blobref,
quasiquotes, `vlambda`, case trees for a `case` of many data, `#%fx`,
includes of expressions (C221); literals shared and written labelled
(`#0=`), as Fixpt's (C231); a standard operation as a value of any
arity (C234). Fixpt's middle phase: inlining (C252), specialization
(C260), register code (above).

**Coopt's collector's steps past Cheney**, on kayak-heap, the runtime
kc and kfx now share (not tier 1's heap): the heap one space of pages
and a mark by roots and layout (C507, C509); minor collections (C522),
due at a full nursery (C578); majors that move nothing, incremental, paced
by allocation and idleness, then the default (C580–C582, C589);
evacuation chosen by remembered-set summaries (C583, C584); spaces for
places and region constants (C765, C773–C775). Measured against what came
before at each step (C514 and after).

**Tier 1 on a long run** (C142, the user: "support long running
programs/services"): the scheduler's lists and closures let go (C148), a
message's copy by a table (C149), the primitives of any number of
arguments and the strings' code points (C150), UTF-8 and
`list->bytevector` (C151): a run's own memory is the listing read,
whatever the run's length.

**Tier 1 at `--slice 2`** (C143): its slice's end asked lazily.

## 34. Tiers 2 and up on x86_64 Linux: what DONE.md's §34 entries do not yet say (2026-10-23 to 2026-10-24; C137, C139, C147)

DONE.md already has §34's pin moves and tiers (C134 to C138, C210 to
C212). Also done:
- `REG1`, `REG2` in machine registers (C137); `REG3` in `r10`, with
  addresses (C139).
- **Values as tagged machine addresses** (C139): a value is its object's
  address, tagged; on x86_64 with no base register (each heap access
  emitted for the mode, `[value + off]`), so register code keeps `REG3`
  in `r10`; cycles 1-3% fewer at tier 5. Indices as a mode went later
  (tier 1 always addressed). arm64 keeps its `x19` (still in TODO).
- **Tier 6 allocates on x86_64** (C147): `cons`, `%region-cons`, a
  closure of at most `REGS` values, as tier 5 does in place; where tier 5
  would collect, tier 6 leaves first. `lists` 201M to 190M cycles,
  `closures` 327M to 315M.
- **Abandoned (looked at 2026-10-24, on x86_64)**: making the runtime
  primitives register code calls most (`%fx26-sched`, `%make-box`,
  `%make-frozen`, `setfield`) run in place. Every hot word of the
  benchmarks and of `preempt/allocating.fx` was tier 6's already; what
  those primitives keep out is the scheduler's library and words run once
  a spawn, a send or a preemption, so there was little to gain.

## 35. An index of the checker's bindings (the Fixpt team, 2026-10-25; C176, C177)

The Fixpt team measured `find-bind` (kfx/check.kfx) at 12.2% of stage 0's
cycles and 52% of its L2 data misses (Fixpt ae397dc8): a walk of
`cv-binds` from the innermost, `string=?` on each, and a lookup that finds
nothing (the markers `%module`, `%loaded`, `%toplambda`, `%instance`,
`%type NAME`, the form-head checks) walking it all. They proposed two
parts, both done at once (C176):
- **An index**: `cv` gains `bix`, a persistent AVL tree keyed by name,
  each name's bindings innermost first, grown where the list grows
  (`bix-adds`) and rebuilt where it is rebuilt (`cv-reindexed`); `cv` is
  passed functionally, so a scope needs no undo. `scope-bind name v`
  answers as `(find-bind name (cv-binds v))` did; 64 callers moved.
- **The markers apart**: `%module`, `%loaded`, `%instance`, `%toplambda`
  kept in a short list of their own (`marks-adds`) as well.
- Shown the same before trusted: every lookup answered both ways and
  compared over the fixed point, Fixpt's corpus through the engine and the
  full check, then the walk taken out.
- Measured (pinned Fixpt 8f76d65): stage 0 102G cycles to 65G, L2 misses
  1.04G to 0.56G; at the pin ae397dc (C177) 21.7G and 0.27G. Names
  interned to symbols not done (the team: not needed for the main gain).

## 36. `letfreeze` and eq-tables in KFX (the Fixpt team, 2026-10-25; C193, C194, C195, C780)

For the compiler on kayak's own runtime, frozen data shared by tasks
without copying, and tables keyed by identity; KFX had refused
`letfreeze`, `const` regions and eq-tables.
- **`letfreeze` into the heap** (step 1, C193): the restriction pass takes
  it (plain and `(r heap)`) and `const`; the emitter writes it as a
  `letregion` whose data is at the heap; kayak-rt's `Cons` has no `Cell`,
  so a frozen list is `Send` and `Sync` where its elements are, rustc
  checking it. `tests/kfx/frozen-shared.kfx`: a frozen list read by three
  `par` branches on threads.
- **Frozen data holding a mutable kind** (step 2): the team's choice (a),
  frozen to the checker and crossing no thread
  (`tests/kfx-refused/frozen-ref-sent.kfx`, C193).
- **Eq-tables keyed by references, arrays and I-cells** (step 3, C194):
  the checker's `identity` and `eqtable` types and operations at Fixpt's
  types; kayak-rt's `eqtable.rs`, a map by address with the keys'
  lifetime in its type, so rustc refuses a table outliving its keys'
  `letrena`; no iteration, so answers are Fixpt's. Since renamed
  `mapping`s with `identity-of`, as Fixpt's (C635).
- **The corpus under `unsafe-par`** in the check (C195).
- **`(letfreeze (r p) ...)` into another place** (C780): the checker had
  it since C206; now KFX writes it, the frozen region's lifetime the
  place's (`tests/kfx/frozen-in-place.kfx`).

## 50. Taken from Fixpt 0d933ff in part (C393; done part C431-C446)

- Procedural macros (`%fx26-expand-procedural`, Fixpt's TODO §228),
  hygiene and binding shapes, taken with §51 (C431-C446).

## 51. FX-26 as Fixpt has it (the user, 2026-11-12; C397 to C608)

Track A's stages 0 to 5, Fixpt's macros ported:
- **Stage 0**, `#%toplevel` (C397).
- **Stage 1, the expander** (C429-C431): Fixpt's, made KFX by
  `scripts/macros-port.py` (`fx26/macros/expander.kfx`), driven by the
  engine (`fx26/macros-driver.kfx`); 379 of Fixpt's programs beyond KFX
  agreed (296 before). Each file expanded as read, before kayak's own
  rewrites (C432).
- **The driver's not-yets, done**: a file's own macros, as Fixpt's parser
  expands them (`drive-file-own`, by the engine and kc, C595); a
  program's `import-with-syntax` in the engine (C600), one in a loaded
  file (C601), a file's frame (C602), paths through a module parameter's
  modules (C603), a module's `include` of a path (C604), a `plambda`'s
  binders (`main-pairs`, C605), an instance made again (C606),
  `main-poly` and `frame/` (C607): every one of Fixpt's CLI's import
  programs as Fixpt's in the engine; in kc, a program's
  `import-with-syntax`, incremental (`file-macros FILE`, `ltext FILE`;
  33 of the CLI's 45 `main*.fx`, C608).
- **Stages 2-4**: a shape's definition, `modnames` and `#:relied` (C440);
  a file of a place loaded as an instance, and the expander one (C442,
  C443); the REPL expands, its front loading an instance of the expander
  (C444).
- **Each form's expansion cached, folded into kc** (C445, kc's step 15,
  `kc/expand.kfx`, `scripts/kc-expanded.py`: 261 of Fixpt's 269 macro
  programs as the engine expands them); what no written definition gives
  a later form (a macro a use makes, a global a use defines, C592;
  kc-expanded 292 of 295).
- **Stage 5, procedural macros** (C446-C449, C454): each transformer's
  request (`%forms`, `%define`, `%apply`) answered by the engine's
  `--phase1`, in kc by kc's own native code (C447), a transformer's
  program built once and each use a run of it (C448), in the REPL by the
  engine (C448); `begin-for-syntax` with them; a transformer's image kept
  sealed in process (C454).
- **No expansion run again for each new request** (C449, the user:
  "remove the quadratic case"): a request asked as the expansion goes; a
  renaming chain of 200 uses, cold, in kc 18.6 s to 0.57 s.
- **Found by macros' expansions, the checker's, mended**: a keyword's
  construction, `(#:circle 2)` (`keyword-constructed`, C597:
  `macros/define-data*.fx`, `run/keyword-construct.fx` agree); `->*`
  where a definition's type is not (`macros/defn-rec.fx`, agreeing in
  `tests/engine-beyond-passing` since C594).

## 52. kc (the user, 2026-11-12; C398 to C619)

- **K0**, the engine, `lib/db.kfx` (C398); **K1**, step 1 end to end
  (C399): the driver, the front end as queries, integers to async Rust
  and to native code, the harness.
- **A refusal a value** (C415): KFX takes `attempt`, written as a
  `catch_unwind`; `checked` is `(ok TYPES)` or `(refused MESSAGE)`, kept
  as any value, so a refusal no longer ends the run and loses its work.
- **Forms not read again from the text** (C414): what is syntax alone is
  inputs, set by the driver from one reading (`form PATH KEY`, `position
  PATH KEY`); `kc-forms`' re-reading gone. A file read once (C688).
- **kc's edit loop's first steps** (C414, C415): the bench
  (`scripts/kc-bench.py`), the check memoized, `kc serve` keeping the
  database in memory.
- **Step 15's macros**: each form's expansion a query (C445); procedural
  macros and `begin-for-syntax`, their transformers compiled by kc and run
  (C446, C447); a file's own macros (C595) and a program's
  `import-with-syntax` (C608).
- **kc's code in memory** (the user, 2026-11-17, C449), steps 1-5:
  (1-2) kc's own assembler, `kc/asm.kfx`, its ELF objects `kc build`'s,
  byte for byte as `as` makes them (C450; since C549 only as asked);
  (3) kc's own convention, code run in process in kayak-jit's area (C451),
  kcrt reached by a syscall (C452), no absolute address in the image
  (C454), `poll`'s fuel taken by the scheduler's `preempt` (C544);
  (4) a collector over Fixpt's layout (C453), kcrt's objects in kc's heap
  (C455), kc's sealed code freed first fit (C456), then kc's heap the
  shared kayak-heap, generational, kcrt's Cheney copy gone (C516, C522,
  C541); (5) `phase1` a call of the compiled transformer in process, no
  process (C454).
- **kc's modules** (C425's list): modules as values (C614), `include`,
  `extend` and a module's own modules (C615), loads of files of module
  parameters made at each call (C619).
- **`kc build`'s objects no longer listed** pruned from `EXE.o.d/` (C448).
- **Abandoned: structural datatypes in KFX** (C410): `define-datatype`
  expanded as FX-26's (a `sumof` of products), built to the fixed point,
  then measured: the compiler compiling itself 2.31 s and 1.2 GB to
  10.6 s and 7.5 GB, `cells.unit` killed at 15 GB, the checker's types
  being trees copied by every walk. The user chose nominal datatypes
  ("it will probably be a better match for Rust code gen anyway"); only
  `sumof` is structural. Revisiting would first need the checker's types
  shared (Fixpt's `TyId` arena) or a datatype kept by name; the work is
  `git stash` "C410 WIP".

## 53. Taken from Fixpt 120b70e in part (C428; done part C429-C446)

- Fixpt's macros since 2026-11-07 (typed tier, `(macro σ made)`
  signatures, `desc`, trailmarks, `begin-for-syntax`, procedural macros in
  a phase-1 namespace, expansion limits): the pin's expander ported with
  §51 (C429-C446, `docs/research/fx26-macros.md`).

## 54. The expander's state in kc's collected heap (2026-11-17 to 2026-12-07; C457–C524, C533, C534, C545, C569–C625, C755)

The user wanted the expander's state in a collected heap, as Fixpt has
it: the expander runs in the heap its transformers do, its bindings
traced roots, a transformer's code freed by the collector. The plan's
seven steps; steps 1 and 6 are done, and step 2's code generator part.
On the way, the user turned the work to kc's own code on a collected
heap, which became kayak-rt's collector (C478–C524); the expander kfx
compiles into kc has run on that collected heap since.

**Step 1, the survey** (C457): kc made to compile the expander, flattened
(its types file inlined, its place one region, its items a `module`'s);
its code generator refused 335 of 1664 definitions, sized by kind.

**Step 2, the code generator's gaps closed** (C458–C470): by C470 no item
refused and no `not yet`: kc compiles the whole expander, its 9.4 MB of
assembly accepted by GNU `as` (1583 procedures).
- Delimited control (C458): prompts as frames, aborts that walk them;
  capture too (C459), composable and one-shot continuations, the frames
  to the prompt copied into the heap; whole continuations and marks
  (C460).
- Tuples (C461): Fixpt's products; KFX's checker expands a `tuple` an
  unquote holds.
- List procedures as forms (`reverse`, `append`, `length`), `int->string`
  and the `i64`s (C462): an `i64` an `int`, a fixnum.
- More than six parameters or arguments (C464): to 64, the rest in
  `kc_args`; `string-append` of any count. `vlambda`, `vsubr` and `apply`,
  left then, came with C621.
- Type-level names reached as values (C469): not names at all, the data
  of two `case`s compared with a variable of the datum's name; a
  miscompile, as was a `case` on strings compared by `eq?`. Both fixed.
- Strings and characters (`char->string`, `char-whitespace?`,
  `char-numeric?`, `string-hash`, `symbol-name-hash`), `f64` (`f64?`,
  `f64->string`), a vector (`datum-list->vector`) and `error` (C470):
  Fixpt's layouts (a flonum kind 5, a vector kind 3) and Fixpt's hashes.
  kc's programs made no `f64` then; floats in kc came with C623.
- An `int` past a fixnum, which kc failed: bignums over kayak-heap's
  arithmetic (C572).

**The `utf8` and bytevector gaps of the pins c5b5991, 06a3666, 3569ce51**
(C525–C532, C625), in part: `#utf8"…"` within quoted data a datum, `utf8`
in KFX's `datum`, `utf8?` and a `typecase` arm (C531); kayak-rt's `Utf8`
Fixpt's object, kinds 49/50 (C530); `#u8"…"`, `#u8(…)` and `bytevector`
(C527), within quoted data (C529); kc's `utf8?` and `utf8->string`, and
the expander's shim for them gone (C532); kc's `#utf8"…"` and `#u8(…)`
literals, `string->utf8`, `utf8->bytes`, written as Fixpt writes them
(C625); views of bytes, `(bytesof r)` and `bytes-slice` and kin (C682).

**`|…|` symbols, the writers' half** (C650): kayak-heap's `put_symbol`
(`symbol_needs_bars`) and `cells/show.kfx`'s `symbol-written` bar a name
that needs it; `%written` in kc, KFX's Rust, the engine and the cells
machine.

**A file of a place, and loads** (C471, C569, C595, C599): kc reads what
a program loads, splices it in (kfx's `with-loads`), and lowers a file of
a place's maker, each instance a tuple of its interface; a kc program
loads the expander under a `letrena` and its native code gives Fixpt's
answer (`tests/kc/loads/expander-facts.fx`, 4 ms where Fixpt's
interpreter takes 3.4 s). A loaded file's macros refused plainly (C569),
then expanded as Fixpt's parser expands them (C595). A program's
top-level `include` of a loaded module (C599).

**kc atop kc, the survey** (C477): kc's own program, 32,723 lines, taken
whole by kc's checker (48 s); its code generator's refusals sized by kind
(the kinds left are in TODO §54). Products by field name (543) came with
C545. The other way weighed then, a collector in kayak-rt, is what the
user chose next.

**What a fresh `kc` allocates** (C476; the user's "what the hell"): an
edit's build at 1000 procedures allocated 154 MB, kept for the run, half
its time the kernel's page faults. Answered by kc's code on a collected
heap (kayak-rt's collector, C511 onward) and by its parts: the reader
indexes its text instead of a list of its characters (C669); the
checker's forms given as data, not written and read back (C662); a file
read once (C688); the database's nodes in arrays and keys in a table,
not trees copied at each change (C670).

**kayak-rt's heap in Fixpt's grammar** (C478–C506, C533, C534; the user's
intermediate step after C477's weighing, then "everything conversion if
you can swing it"):
- Handles (C478): every datatype's value, list pair and ref of KFX's Rust
  a `kayak_rt::Handle<'r, T>`, made only by the heap's and regions'
  allocations.
- A `Trace` the emitter writes for each datatype and shape (C479); a
  census of what the stack reaches (C480: 2.5 to 8 MB of values and 2 to
  4.4 MB of strings reachable of 155 MB allocated at an edit's build).
- Closures as FX-26's heap grammar has them (C481); kc's Rust back end's
  closures kayak-rt's, `lambdaN` gone (C493); a `letrec`'s knot visited
  (C492), a continuation conservative (C493); a closure of no captures
  allocating nothing (C494).
- Strings one word to an object of Fixpt's layout (C482), bytevectors
  (C483), bloblets (C484), typed-suffix bloblets and arrays (C485), each
  object reached once by a trace (C486), arrays in a typed suffix
  (C487, `Flat` an `unsafe` marker), integers one word, a fixnum or a
  bignum object of kind 6 (C488), flat arrays one word (C489), products
  boxed where a heap object holds them, kind 37 (C490).
- Fixpt words in the heap (the user's choice, 2026-11-20): `HeapWord`,
  `Trace::Stored` (C495); a closure's captures and a product's object
  (C496); a list one word, a pair Fixpt's two-word cell (C497); a ref
  one word to Fixpt's box, kind 10 (C498); a sum one word to Fixpt's sum,
  kind 36, its tag a Fixpt symbol, its discriminant `symbol_hash_of`
  (C499); a datatype's value one word to a sum of a product, as Fixpt's
  `define-datatype` expands (C500; heap +33%, an edit's build +20%); a
  procedure value one word to Fixpt's native closure, kind 41 (C501); an
  array as Fixpt's vector word, kind 3, a flat array kind 42 (C502); a
  bloblet's fields each a Fixpt word (C503); `symbol` values Fixpt's
  symbols, `sym_lit!` (C504); the datum vector Fixpt's vector (C505); a
  dynamic value (`Value`) one Fixpt word, its shape its tag's or its
  object's kind's (C491, C506); what was traced as a plain reference
  visited (C492).
- A datatype's fields of a closure, an array or a union one word with
  them (C501, C502, C506); a place's values no longer boxed one by one
  (`DataBox` gone with the arenas, C784). A closure no longer in a box of
  its own: every heap object made in the one space (C507).
- kayak-rt's string Fixpt's, UTF-32, no trailer (C533): the ASCII-keeping
  trailer of C482 and the UTF-8 layout gone; kayak-rt's bytevector
  Fixpt's, no trailer, its header counting its suffix (C534). (The user's
  UTF-8 request to Fixpt, `docs/requests/fixpt-utf8-strings.md`, is
  Fixpt's to answer.)

**The collector** (C507–C524; the user, after C506: "Go for it"),
Bartlett's mostly-copying, the Rust stack conservative and the heap
precise, with a stress mode at every allocation:
1. One space (C507): every heap object bumped in a page of the thread's
   (32 KB, from 2 MB chunks), a bit per word where an object starts, an
   object past 8 KB a block of its own; the arenas per type gone. An
   edit's build at 1000 procedures −15% instructions.
2. What is held as itself (C508): no heap object holds a value as itself,
   asserted as rustc builds (`Trace::WHOLE`); a plain reference a word of
   tag `000`; objects read by layout alone (`obj::laid`). kayak-jit's
   `Code` in a native procedure's closure now six fixnums (C749).
3. Roots (C509): `obj::roots`, each thread's stack, spilled callee-saved
   registers, the constants' slots, owned blocks, kayak-rt's kept
   objects, thread locals; its cost measured (C510).
4. Collect (C511–C513): a thread's pages, those ambiguous roots reach
   pinned, the rest copied, forwarding words Fixpt's tag 111; allocation
   the safepoint; `KAYAK_GC_STRESS` under the check
   (`scripts/gc-stress.sh`); kept objects freed after a grace
   (`space::Epochs`), ended threads' pages adopted (`ORPHANS`). kfx making
   itself 5.26 s at 377 MB (3.85 s, 2.16 GB uncollected); kc building
   `expander-facts.fx` 1.97 GB, was 31.8 GB.
4b. Generations (C516–C522): young and old pages, the barrier and its
   verifier (C516). A minor collection over C512's cross-thread lists
   worked but was parked (the user: "The generational GC should be
   entirely thread local"); the design agreed instead: a thread's heap
   reached only from that thread. Environment records at spawn sites
   (C517); publishing as Erlang's, a send copying into a fragment its
   receiver adopts, a spawn's environment and an I-cell's value likewise,
   constants and symbols in an immortal area (C519; a message is copied,
   no longer shared); `par`'s branches each on a thread, `WHOLE` values
   refused where they would cross (C520); a collection stops at another
   live thread's object and a fragment's, the lists telling kept objects
   alone (C521); minor collections each thread's alone, C512's whole
   pinning for others gone (C522).
5. Measured (C514: collection 3.1 of kfx's 5.2 s, 52 of kc's 89 s);
   Cheney's copy in place of mark, copy and fix-up (C523: kfx's
   collections 1328 to 703 ms, kc's 16.8 to 10.8 s); the frames' census
   and kc's deep recursions made loops (C524: kc's majors 49 to 11, 2.01
   to 1.64 GB at its peak). Eq tables that rehash themselves, so that no
   key is pinned: done with FX-26's mappings in the heap, of Fixpt's
   table's format (C755, C756): a table stamped with the heap's
   collection count, rehashed whole when the count moved (Larceny's
   design, as Fixpt's), its keys and values Fixpt words the collector
   moves; not the per-class rehash (Ghuloum and Dybvig) first proposed.

**Step 6, incremental collection** (C578–C589; the user: "Go to step 6"):
designed (`docs/research/incremental-gc.md`), the user choosing it now,
a snapshot-at-the-beginning barrier and capped minors (C578); the write
barrier before the store everywhere (C579); majors that move nothing
(C580), incremental (C581), paced by allocation and idleness (C582);
evacuation by remembered-set summarization (C583–C586, C588); cycles
with other threads (C587); incremental majors the default (C589).

## 55. Debts against K8: what works against parallelism (2026-11-18 to 2026-12-03; C466, C467, C472–C475, C517–C522, C541, C636–C657)

The user, on kc's `kc_args` (C464) being the image's, so that two threads
running one image would clash, asked for a list of every place kayak had
opted for something that works against a multi-threaded program, and the
objective behind it, PLAN.md's K8 (C465). The yardstick is FX-26's: a
program means the same whether its processes take turns or run on threads
of their own, each with a heap of its own. Done of that list:

- **Item 1, a run's state in cells of the image** (`kc/x64.kfx`, `.bss`,
  reached `%rip`-relative: `kc_args`, `kc_prompts`, `kc_run_base`,
  `kc_gc`, `kc_heap_next`), moved into the state block `%r15` holds, one
  per run: its words from 664, past `LEAVE`, 152 words in all, and the
  entry's stack pointer too (it was the heap array's word 4). The image
  keeps the globals' cells, which processes share (C466).
- **Item 7, `kayak:last-sealed/1` the process's** (kayak-jit's
  `LAST_SEALED`): two threads sealing at once could be told each other's
  code and free it. Now the thread's own, as each caller asks on the
  thread that sealed; tested from eight threads (C466).
- **Item 12, kc's database read and written whole at each run** (found at
  C471: kc-steps' shared database grew to 43 MB once a program loaded the
  expander, and each small run took 0.94 s, not 0.012 s). `kayak-db 3`: a
  head, the graph in shards (a program's file's keys one), each read when
  asked for and written when changed, each value a file of its own; a
  run beside the expander 0.012 s again (C472). A value of 4096
  characters or fewer kept in its shard's file, since `write-file`
  flushes each file (C473). Fixpt's `write-file-unflushed` asked for and
  taken (6f7bd73, C474), the value files and shards written with it, an
  edit's save one flush, the head's (C475). The head's list of every
  shard went with C565 (a head names no shard, §59).
- **Item 3, symbols interned per thread, in part** (C467): one table the
  process shares (`SYMBOLS` in kcrt-core), locked (the user: "for right
  now I'm fine with a shared synchronized intern table"), tested from
  eight threads; the image's cells of quoted symbols agree with what any
  thread's `string->symbol` gives. The cache per thread and the symbols
  in the shared heap stay in TODO.
- **Item 5, a built program's one state, one heap, one stack**
  (`crates/kayak-kcrt/src/lib.rs`): `HEAP_WORDS` went with kcrt's Cheney
  (C541: a built program's heap starts empty and asks kayak-heap's space
  for room); under K8's M:N model each worker thread has its own state
  block (`worker_state`, made from the first worker's), its own stack
  limit and its own heap (C648, `kayak-kcrt-core/src/sched.rs`).
- **Item 4, what a run writes, in part**: `OUTPUT` is the process's, not a
  thread's, so a process placed on another worker writes to its run, in
  one order with the first worker's values (C655). `FAILURE` and `GIVEN`
  stay thread-local, in TODO.
- **Item 2, a heap per thread and a shared heap, in part**: kayak-rt's
  side redesigned with the user (C517: "The generational GC should be
  entirely thread local"): a spawn's environment one value (C517); a
  message, a spawn's environment and an I-cell's value copied into a
  fragment, Erlang's way (C519); `par`'s branches both on threads, what
  still crossed closed (C520); a collection stops at another thread's
  object (C521); a minor collection each thread's alone (C522). kc's
  side: kcrt's Cheney (C453) gone, a built program's heap kayak-heap's
  (C541), kc's frames exact roots (C542); then K8 step 1 (C636–C647):
  every I-cell and mailbox made in kayak-heap's shared space, a put's
  claim one compare-and-swap, waiters out of the cell, the promoting
  barrier and its buffer, writes promoted at minor collections and at a
  cycle's finish, a flush forcing the collections that move its writes,
  a large object moved into the shared space in place, `kc run`'s program
  on a thread of its own with exact roots; worker threads each with its
  own heap (C648); globals and placed tasks promoted into the shared
  space (C653). The shared space's collection across workers, then
  incremental and moving, stays in TODO.
- **Item 10, no concurrency in kc, in part**: kc compiles `spawn`,
  `send`, `receive`, `par`, I-cells, `pselect` and `race` since C544, as
  Fixpt runs them (green threads on one OS thread, `%sched`). The model
  for threads was settled with the user (C610, `docs/research/k8-threads.md`:
  M:N, a heap per worker; I-cells and mailboxes in a shared heap; frozen
  data copied; `par`'s worker yielding). Done of its steps: step 1, the
  shared heap at one worker (C636–C647); step 2 dropped as not needed
  (2026-12-02); step 3 by small end-to-end programs in
  `tests/kc/workers/`: worker threads (C648), a placed process that only
  ends (C651), one filling cells its spawner waits on, with no barrier at
  a form's end (C652), waits across workers both ways (C653), messages
  across workers, deadlines and spinners (C654), a placed process's
  output and doorbells (C655), monitored spawns placed, their failures
  relayed back (Fixpt's 4372677, C656, C657).
- **Item 13, what crosses between kayak-rt's threads followed whole by
  every pass, in part** (C512's debt): the emitter writes a process's body
  apart with its environment one value (C517), so what crosses is copied
  into fragments (C519, C520), and no collection follows or pins another
  thread's heap (C521, C522). Each thread's list of others' kept objects
  (groups, mailboxes, I-cells), still read by every collection, stays in
  TODO.

## 56. One runtime: kayak-rt's and kcrt's unified (2026-11-25 to 2026-11-28; C528–C543, C570–C577, C578–C590)

The user: "I didn't intend for us to end with two wildly diverging
runtimes"; the plan, the user's to carry out without review, is
`docs/research/one-runtime.md`, which also holds the survey of every
format difference made first.

- **Step 1, one layout crate** (C528): `crates/kayak-layout`, Fixpt's
  `layout.rs` and `value.rs`, every crate's tags, kinds and headers drawn
  from it.
- **Step 2, kayak-rt's formats made Fixpt's** (C529–C534): `bytevector`
  and `utf8` in KFX's `datum`, the expander's dropped arms restored (C529,
  C531, C532); `utf8` its own object, kind 49/50 (C530); kayak-rt's
  `string` Fixpt's UTF-32 (C533); its `bytevector` Fixpt's (C534).
- **Step 3, the collector over its roots** (C535, C537–C542):
  `crates/kayak-heap`, its object walk (C535), the `Roots` seam (C537),
  kc's code in kayak-rt's heap in process (C538), the space (C539) and
  the collector (C540) moved there, a built kc program's heap the same
  one and kcrt's Cheney gone (C541), kc's frames exact roots (C542).
- **Step 4, the primitives over words once** (C536, C543, C570, C572):
  strings and hashes (`kayak_heap::text`), Fixpt's writers
  (`kayak_heap::write`), bignum arithmetic (`kayak_heap::num`), kc's
  `int` past a fixnum a bignum. The two printers stay two by choice: they
  read values two ways, not one format twice (C543).
- **Step 5, one `%sched`** (C575–C577): kcrt-core's `%sched` moved to
  `kayak_heap::sched` over a `Host`, then made the cells machine's and the
  engine's too (`cells/sched.kfx` 700 lines to 198, `fx26/vsched.kfx` 110
  to 29). Since C544 kc's tasks are Fixpt's green threads, so the step
  shares `%sched`'s state, not native stacks; kayak-rt's own processes
  stay apart (in TODO).
- **Step 6, incremental collection designed once in kayak-heap** (C578–
  C590): the design (`docs/research/incremental-gc.md`, snapshot at the
  beginning, minors capped), incremental majors (C581), paced by
  allocation and idleness (C582), evacuation at a cycle's finish (C585),
  other threads (C587), the default (C589), kc's barrier tested inline
  (C590).

## 57. kc: one macro's template expanded in two loaded files (2026-11-28, C569)

Folded into §51's "a file's macros" item (C569). The bug filed (C557's
again: two files loaded by one program, each using a third's macro,
numbering their expansions from 1 each, so that their parts at the
template share a key) was found unreachable: neither the engine nor kc
expands a loaded file's macros. Since C569 such a file is refused
plainly ("a loaded file's macros (`define-syntax`): not yet",
`loaded-macros-refused` in kfx/check-defs.kfx, `kc-set-spliced!` in
kc/expand.kfx); numbering each loaded file's expansions apart is part of
§51's item.

## 58. kc: `#utf8"…"` and bytevector constants (2026-11-30, C625)

kc refused a quoted, quasiquoted or written `#utf8"…"`, `#u8(…)` or
`#u8"…"` (C561; before that it made the reader's list silently). Now
kcrt's `kc_datum_made` makes a `utf8` of a string, a bytevector of a
list of bytes, and a `utf8`'s bytes; l0 makes each where it is met,
quoted, quasiquoted or written, a quoted list holding one too (as a
vector, C622, a fresh one each time, not a constant made once); kc
writes them as Fixpt does (`kc_show`). kc-parity's `run/quoted-parts`
and `run/bytevector-printed` alike (C625). Made anew at each evaluation,
not once as Fixpt's, an identity differed (found by the survey, C820);
since C821 each literal is a constant of the image: a `#utf8"…"` and a
`#u8(…)` data in `.rodata`, a label each as a string's (one object each
time it is met; not interned), a quoted vector a block of `.data`
interned with its quote (`(qvector …)`), as Fixpt's equal quotes are one; `tests/kc/heap/literals-once.fx`. Left: an `f64` in a
quote (TODO §58).

## 59. kc's database: an open's cost by heads (2026-11-28; C565–C568)

Every open read and put together each head no head named (about 45 ms
each; kc-steps' warm sweep 97 s against a cold one's 65).
- `kayak-db 6` (C565, `docs/research/db-stores.md` §7): a head names no
  shard; a group's files found by the listing, each naming those it
  replaces. kc-steps 52 s cold, 19 s warm.
- No group written for a node verified or made again as it was (C566).
- kc's assembler reads its text by index, not as lists of characters
  (C567, kc/asm.kfx): `kc --image` of marks.fx 20.0 ms of CPU to 11.8.
- kayak-heap's chunks mapped (`mmap`) and advised as huge pages on Linux,
  no `memset` over pages the kernel gave zeroed (C568,
  `space.rs`'s `chunk_memory`): 2,954 page faults to 907; kc-steps 44 s
  cold, 15 s warm.

## 62. Guards against what is no part of a form's meaning (2026-11-30, C612)

- **Item 2, a taint check in the engine, its reads** (C612): lib/db.kfx's
  `db-guard!`, which queries may read which, the read failing where it is
  made, naming both; kc's `kc-guard!` (kc/main.kfx) its list: `text`,
  `expanded` and `file-places` read by no query, `ltext` by
  `file-macros` and `file-places` alone, `fplaces` (C694; `fplace`, each
  form's, before) by `phase1`, each with its reason. Always on. Every
  program (1933) run by `--asm`, `--expanded-located` and `run` with no
  read refused; tests/kfx/db's `guarded`. The check of values stays in
  TODO.
- **Item 3, a rule** (C612): a memory, "Real places: guard list" (there
  is no CLAUDE.md): a query that needs a real place goes on `kc-guard!`'s
  list, with its reason.

## 63. kc toward Fixpt's FX-26: the order of work (C611 to C625, C636 to C657, C746 to C748, C814 to C819)

The user, after C610's survey of kc and the engine on the pinned Fixpt's
1405 programs, put the language before the incremental foundations, in
seven steps. Done of them:

- **The survey a check step** (C611): `scripts/kc-parity.py`, a step of
  the full check, each program's status (`alike`, `differs`, `refused`,
  `not-yet`, `accepted`, `both-refused`) against `tests/kc/parity.txt`,
  any moved a failure, `--bless` after a step that moves programs on; the
  count of `alike` kept as kc-bench's times are.
- **1. kc's wrong answers** (C611): the 4 answered otherwise
  (`datum/quote-identity`, `macros/tagcase-label-tag`, `modules/strings`,
  `run/case`), the 15 refused and the 3 the engine refuses, each by the
  program that showed it: `case` of a bignum compared by `=`; a module's
  strings dropped as comments; a tag written as a keyword or a macro's
  alias read as the checker reads a label; quotes interned (constant
  pairs made once in `.data`, named by a fingerprint); a module's
  `define-datatype` constructors qualified, and kc's assembler refusing a
  label defined twice; `i64` wrapping at 64 bits as Fixpt has it; `->*`
  in a module refused by the memos' check too. The modules' refusals went
  to step 3. `native/deep-control` and `preempt/spinner`, which kc runs
  and the engine fails, are the engine's.
- **2. The taint check** (C612, §62 item 2): only the edge queries read
  real places, a guard in the database, so the features after add no
  leak. Its further half is §62's.
- **3. Modules in kc** (C613 to C619), incremental from the start:
  - 3a, a generative type's conversions (C613); 3b, modules as values by
    the checker's facts (C614); 3c, `include`, `import`, `hide`, `extend`
    of modules kc flattens, a module's items one group, a module's own
    modules (C615).
  - 3d: a module's `include` of a module made in place (C616:
    `include-abstract*`, `extend-abstract`, `include-bound-once`,
    `include-two-of-one-type`); paths `m::x` (C617: the expander's note of
    a path's last `with`, a whole top-level form, taken by the widest note
    at its start, so the engine refuses `colons-outer` and `colons-missing`
    as Fixpt does; kc expands a program that writes a path, `colons`
    alike); a flattened module's `define*`s definitions to kc (C617: the
    crash of `module-parameters-qualified`, `-modules` and
    `dependent-moduleof-param-path-direct`, which was not kfx's
    `place-made`); `#%toplevel:x` (C618); a file of module parameters made
    at each call inside a procedure, as FX-26 does and not as KFX's
    `made--load--K` splice (C619, `modules/load-parameters`; the user: kc
    follows FX-26, not KFX's limits).
  - Conventions, left by step 3, went to step 4 (C624).
- **4. The small forms** (C620 to C625): `set-car!`, `set-cdr!`, a
  continuation written as Fixpt writes one (C620); variadic procedures,
  `vlambda` and `apply` (C621); `assert`, `assume`, quoted and
  quasiquoted vectors (C622); floats, `f64` and `f32` (C623);
  `define-convention` and conventions, a standard operation as a value
  (C624, `macros/toplevel-shadowed-standard` alike with it); a `utf8` and
  a bytevector written (C625).
- **5. K8's processes on threads, its first steps**
  (`docs/research/k8-threads.md`):
  - Step 1, the shared heap at one worker: C633's I-cell shared by its
    type reverted, every I-cell and mailbox shared (C636); a put's claim
    by one compare-and-swap, waiters out of the cell, `flush` (C637); the
    shared space (C639); a built program's roots all exact (C640); writes
    buffered and promoted into the shared space at a minor (C641) and at a
    cycle's finish (C642); a flush forcing the collections that move its
    writes (C643); a large object moved into the space in place (C645); a
    flush making full only the claims whose writes moved (C646); `kc
    run`'s program on a thread of its own (C647).
  - Step 2, `%sched` per worker: dropped (2026-12-02, the user's "if you
    think step 2 is useful"): `%sched`'s state is a thread's already, and
    what it would have brought needs other workers, so it went to step 3.
  - Step 3, workers: worker threads, nothing placed (3a, C648); then, re-
    planned in small steps each driven by a program in
    `tests/kc/workers/` and on Fixpt's hooks for workers (`PLACE`,
    `%adopt`, `%turn`, in the pin since C650): a placed process that only
    ends (3.1, C651); one that fills cells its spawner waits on, no
    barrier at a form's end (3.2, C652); waits across workers both ways,
    globals and placed tasks promoted into the shared space (3.3, C653);
    messages across workers, deadlines on a worker, spinners (3.4, C654);
    a placed process's output, doorbells for a worker's waits (3.5,
    C655); monitored spawns placed, their failures relayed back (3.6,
    C657, on Fixpt's 4372677f).
- **6. Bloblets** (the user, 2026-12-06: bloblets first, the largest group
  of kc-parity's `not yet`s):
  - 6a.1 Plain bloblets (C746): `make-bloblet`, `rmake-bloblet` (its
    place nothing), `bloblet-ref`, `-set!`, `-byte`, `-set-byte!`,
    `-bytes`, `-freeze` (the checker's too, `%fbloblet`).
  - 6a.2 Suffix refs (C747): the heap one reserved range (the user's),
    tag `010` in the collector and the barriers, `blobref-at`, `blobref+`,
    `-owner`, `-offset`, `-get`, `-set!`; and the fixed-width integers'
    operations (`i8` to `u64`), which their programs read.
  - 6a.3 Flat layouts (C748): `blobref-index`, `-length`, `-variant!` by
    the checker's operands (`blob-element`, `blob-variant`), a blobref's
    `extract` (`blob-offset`), a flat sum's `tagcase` (`blob-tagcase`,
    Fixpt's `flat_arms`); flat arrays (`flatarrayof`, kind 42). No bloblet
    or flat program `not yet` after it.
  - 6a.4 Code bloblets, its first stages:
    - A, the leaves (C814): `seal-code` copies a bloblet into kayak-jit's
      area, its fields exact roots; `native-procedure` a kc closure whose
      field 2 is the code (`code-always-runs`); the call on kc's own
      state, the area lent (`made::call`); `(native-code?)` `#t` on x86_64
      Linux, and kc-parity holding such programs to Fixpt's native
      answers. 5 programs alike.
    - B and C (C816): kcrt's `cons` and `bloblet` in kc's heap, `foreign`
      into kc's closures as a nested run (`kcrt_call_closure`), made
      code's frames read by their maps and the outer kc frames held as
      roots: `frames`, `generated`, `linked` alike, in process and built.
    - kc's barrier declared (C815's request to Fixpt, landed as its §347,
      the pin since C818; C819): kcrt's own convention
      (`crates/kayak-kcrt-core/src/native-x86_64.conv`) with kc's barrier
      in the `before-store` form, its skips kc's code's fast path, its
      `remember` routine `kcrt_made_remember`; kc supports it first,
      kayak-jit's second; `allocated` runs on kc,
      `tests/kc/made/made-barrier.fx`. A bug of C624's found on the way
      (a convention list made in one large room) mended.
- **7. The incremental speedups, `checked` a query a form**: the check as
  queries a form, made beside the whole check and compared (C708 to
  C713), `checked` of the forms' queries under `--forms-check` (C714), as
  the whole check on every one of Fixpt's programs (C737), its
  program-wide queries roots over chunks (C738), kc's default (C739).

## 64. Flakes seen, not yet reproduced (C614 to C616)

- **`tests/kc/tasks/allocating-short.fx` under `kc run --heap 64`**: seen
  three times in full checks (C614's, C616's first and second): a panic in
  kcrt's `here_sched` (`panic_cannot_unwind`), its message cut off, then
  kayak-heap's `lent_back` assertion ("native code's room given back is
  not the room lent"); not reproduced in 40 runs alone, 320 at 32 at once,
  960 at 48 under load, nor 1200 `rr --chaos` recordings. kc-steps was
  made to say a long output's start (`said`, C616) and the assertion its
  addresses. Found by those words (C616): kc's `kc_gc_call` kept the
  heap's new end in `%r13` alone, not in the block's word 696, which a
  heap routine that made nothing (a `%sched` op's) and `kc_capture` read
  `%r13` back from, so kc's code bumped past its page by an old end. Now
  `kc_gc_call` writes it there too.

## 65. Fixpt's mappings and keys, past identity (C650 to C703, C755 to C784)

What of the pins after C634 kayak has carried:
- **KFX's mappings** (C755, C756): a mapping a heap object as Fixpt's
  table is (`eqtable`, dense entries, an index of `i64` slots, Fixpt's
  hash, rehashed in place when its keys moved), and keyed by value for
  `int`, `i64`, `bool` and `char` keys (C756). Pairs and other keys by
  value or structure wait (§74).
- **From b7396c3a (C650)**: the writers write a symbol between bars where
  it would not read back bare (33b3eb34, `%written`). A standard type
  family read in the right table (11b93cca) was a bug of Fixpt's Rust
  checker alone: nothing to carry.
- **From 4372677 (C656)**: a placed monitored process's failure relayed
  (4372677f), carried by K8 step 3.6 (C657).
- **From 5a102d2d (C762)**: `mmap-file`'s `(full unit)` arm (7e76ca11;
  kayak-rt never full, its own large objects); the generative types
  `socket` and `listener` (49c24454), which the scheduler module's socket
  events need to check; the kind `mapped-table` (54) in the convention.
- **From 81b50638 (C763)**: tier 1's `%fx26-heap-place` (`#f`, the heap's
  handle).
- **Placed data** (Fixpt's e8ceea8f, d245b09e, afce3154, 0c3d8bb3 at C762;
  b3d189d8, our request `docs/requests/fixpt-constant-places.md`, and
  81b50638's `cons` placed at C763), the user's "go all in" on the
  placement Fixpt added for kayak: sums' and products' `#:at`,
  `placing-in` (sums, products, pairs, a datatype's value made as Fixpt
  expands `define-datatype`), `place-of`, `(acyclic @c)` the heap's, in
  the checker KFX, the engine and kc share (C764); the engine erases
  places as Fixpt's evaluator does; KFX at a region constant's place,
  made in a space of its own in kayak's heap, never young, scanned past
  its mark, swept by majors (C765, C767); datatypes placed and kc's
  records read from disk at `@db` (C766); the remembered set's census by
  space (C768); kc builds `placing-in` (C770). Step 3 (C778 to C784): a
  `letrena`'s place a space of the heap's, its every object there, no
  arenas; data frozen into a place, `placing-in` at a place variable,
  `(place-of @c)` a value, in KFX; a sum of a place's data refused by KFX
  (a datatype holds it). Fixpt's placed programs (`run/placing-in*.fx`,
  `run/arena-data.fx`, `native/region-made.fx`,
  `procedural/placed-datatype.fx`, `regions/placing-in-fields.fx`) alike
  on kc and the engine; the `regions/` refusals refused by both, as by
  Fixpt.
- **From 91d966cc (C681)**: views of bytes, `bytesof`, in KFX (C682:
  `bytes-slice` objects in kayak-rt, `bytevector <: bytes`, the readers
  Fixpt widened to a view) and on cells tier 1 (C703, `cells/cprims.kfx`);
  data as bytes in KFX (C683, C684: `data->bytes`, `bytes->data`, Fixpt's
  descriptions, decoders kfx writes) and kc's database's datum values as
  bytes (C685, C686, kayak-db 10); `map-file` renamed `mmap-file` carried
  (C689: mapped into a large object of kayak-rt's heap, unmapped once
  unreached; the engine and tier 1 read it whole).
- **From 405e0505 (C673)**: kayak's fast-data request
  (`docs/requests/fixpt-fast-data.md`, items 1, 2 and 4), carried (C674):
  multi-byte integers in bytevectors, `append-file`, `rename-file`,
  `delete-file`, `make-directory`, in KFX, the engine and tier 1;
  `bytes-…-ref` and `append-file` of a view in KFX with its views (C682),
  `native/byte-int-edges.fx` KFX's.

## 72. kayak-db 10's costs left: a node's key parsed (C693, 2026-12-04)

- **A lazy node's key no longer parsed as it is loaded** (C693). A lazy
  shard's node became `node-at`, its segment's bytes, directory and record
  index, the rest read from the record when asked; `lazy-node!` takes the
  key's text from `db-id`, which has it, and `node-key` parses it only when
  asked; `node-key-text` gives a record's key text as it is, which the save
  writes. The census (`plain` 1000 body) moved by minors 38.1 → 30.3 MB,
  the database's decoding gone from its top; kc-bench 1000: comment 114 →
  102, body 222 → 214 ms. A whole shard read and the other groups' keys
  still parse each key (TODO §72).

## 74. Value-keyed mappings in KFX (C755–C757, 2026-12-07)

- **The mapping in the heap, of Fixpt's table's format** (C755): kayak-rt's
  `eqtable` a bloblet of kind `eqtable`, Fixpt's fields in its order, its
  entries a dense vector of key, value and kept hash, its index a flat
  `i64` array with linear probing, Fixpt's hash; a table whose keys moved
  rehashed in place, stamped by the heap's count of collections;
  `MappingAt<'t, K, V>` a word to its table, traced, the generated Rust
  unchanged.
- **Keys by value: `int`, `i64`, `bool`, `char`** (C756): KFX's checker's
  `identity-of-form` takes them, as Fixpt's description `1`; kayak-rt's
  `Key` per type (no stamp for keys by value; an `int` past a fixnum
  compared by value); tests `by_value` and the corpus's `eqtables`.
- **The database's six per-node tables** (`parsed`, `fresh`, `edges`,
  `inq`, `bars`, `rest`) mappings by node number, `(mapping i64 pentry
  @q)` (C757): macros-300 cold 132.7 → 109.3 M words allocated (−18%);
  cold builds 2–6% faster, serve's warm edits of plain 1000 faster
  (comment 30 → 17, add 87 → 65 ms).

## 75. A one-form edit's rebuild: the roadmap (C699–C742, 2026-12-05/06)

The user's roadmap (docs/planning/kc-rebuild-roadmap.html), from a profile
of a body edit of kc-bench's plain 1000 at C698 (~154 ms in kc: the check
46, of which the primitive scope 16 and the memos' replay 9; `objects` 36;
assembly and the other queries 54). The user: "Then start in C1 and C5, in
that order."
- **C1. The primitive scope's cost** (C699, C712, C742). Profiled, its
  reading was ~0.7 ms; the cost was `with-binds`' `mangled-clash` of each
  of the standard scope's ~500 names against every other, quadratic. Names
  mangled alike are found by sorting (`binds-mangled-alike?`, check.kfx),
  ~8–12 ms an edit (C699). The scope a form is checked in is made once a
  process (`kc-program-base`, C712), and indexed once (C742: a cold build
  of 1000 procedures, queries 1570 → 845 ms).
- **C5. The scope a lookup, not a walk**, for a plain program (C700–C714,
  C737–C739). Stage 1, the forms after one checked anew found by links
  (C700); the memos each a node of the database (C701); stage 2a, the
  forms before it by links too (C707). Then revised by the user (at 5000
  forms the check's output, summaries and suffix grew too): the check a
  query a form, docs/research/check-per-form.md. Built beside the whole
  check and compared (C708–C713: a form's own scope, the forms' queries,
  `cform` by fingerprint, the refusals); `checked` of the forms' queries
  under `--forms-check` (C714); as the whole check on every one of
  Fixpt's programs (C737); its program-wide queries roots over a query a
  chunk (C738: body edit 70 → 54 ms at 1000, 232 → 125 at 5000); kc's
  default (C739, `--whole-check` the old). A program not plain is still
  checked whole (TODO §75).
- **Stale memos pruned** (C704): the check names every memo it used; a
  file's others are dropped at its shard's whole save.
- **C2–C4, dropped**: memos as lines, a form's reads' key from its
  summary, a lazy replay, each to be done only if C5 stalled. C5 did not
  stall: the forms' check replays no memo for a plain program.
- **L1. A form put in or taken out mid-file loaded alone** (C735):
  positions as gapped labels (`kc-gap`), a nameless form's check key by
  the nameless forms before it, `kc-load-local!` taking a change of the
  forms' count; with C736 a form put in at 5000 forms ~1450 → ~263 ms,
  1000 ~230 → ~76. (Its kc-bench step is left, TODO §75.)
- **B1. `objects` and assembly profiled** (C722): nearly every cost of an
  edit grew with the program; whole-file values rewritten and read whole
  on every edit; the spines designed (docs/research/spines.md).
- **Spines**:
  - S0, in part (C723): `kc --phases` says the files and bytes each save
    wrote (`written-said`); kc-bench shows them.
  - S1 (C724): a long chain's deltas merged into one delta over its whole,
    the whole rewritten only when the deltas are half its size or more: no
    whole written after the first, a merge's bytes about a delta's.
  - S2 (C726): `lib/spine.kfx`, a sequence a tree of content-cut chunks in
    the database, positions summed on the way down; the corpus's `spine`
    property test.
  - S3, in part (C727–C731): `keys:PATH` (C727), `lsum:PATH` (C729),
    `cforms:PATH` and `fsum:PATH` (C730), the load of the forms an edit
    touched spliced alone (C731: load ~60 → ~11 ms, save ~40 → ~4.5 at
    5000); `ckeys:PATH` (C738). Done in place, not beside the old layer
    behind a flag.
  - S4, in part: `objects` a root over `objects-chunk` (C727), `asm-entry`
    over `entry-chunk` (C736), `checked`'s output over `fcheck-chunk`
    (C738).
  - S5 (C738): the check on spines, as the forms' check's program-wide
    queries (`pplain`, `ptypes`, `plemmas`, `pcheck`, `pforms`,
    `checked`) roots over `fpre-chunk` and `fcheck-chunk` of the
    `ckeys:PATH` spine, in place of check-lookup.md's stage 2.
- **The forms' check the default** (C737–C739; see C5).

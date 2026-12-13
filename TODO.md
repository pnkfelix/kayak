# Things to do

Every task thought of and not yet finished is here: what is left of
[`PLAN.md`](PLAN.md), and what was noticed while building something
else. Each says what it is, and for anything deferred, why it was
deferred and where to start, because the reason is the part that goes
stale first.

When a task is finished it moves to [`DONE.md`](DONE.md) under the same
section number, so "§7" means the same thing in both files. Numbers are
never reused. A section partly done appears in both files. A task tried
and abandoned also moves to `DONE.md`, with a short note on what was
explored and why it was dropped.

A change to the language the compiler is written in goes through the
bootstrap in two steps: teach the compiler (`kfx/`) the feature and
regenerate `boot/`, and only then use it in the compiler (`README.md`).

---

## Next, in order (the user, 2026-10-27)

Done so far: DONE.md, "Next, in order".

"File all of these as todo's. Then do tier 1's missing primitives. After
that, register code stage 3. After that, specialization." Each in its own
section below where it has one; here the order, and what each is. Tier 1's
missing primitives (C258), register code stage 3 (C259), specialization
(C260) and compile memory (C261-C266, C476) are done; what each found and
left is here.

1. **What tier 1's missing primitives found**: **the KFX compiler on
   tier 6 grows its heap without bound** (C258: killed at 248 GB; Fixpt
   runs it in 0.6 GB): a leak, or what tier 1 keeps reachable; first to
   find, with `--gc-stats` on a shorter run, what the heap holds. C366
   found and cut most of tier 1's growth (every `i64` operation two
   bignums, `list->string` a character at a time), and
   `scripts/selfhost-cells.sh` runs the compiler on tier 1 with
   `--compiled`; it has not been measured again on tier 6.
2. **What register code stage 3 found** (C259): Fixpt's `r-collects`
   takes a `case`'s comparison for a call where a local of its name
   shadows it (the checker leaves its `(with #%fx …)`); kayak matches it,
   a question for Fixpt's team whether to keep.
3. **What specialization found** (C260): kayak keeps a global's inlining
   after it is defined again, where Fixpt drops it (`c-push-global`); its
   specializations now follow Fixpt's, its inlinings to do.
4b. **FX-26's features since the pin moved to 5731f52 (C263)**, which
   kayak's checker refuses for now (so their programs are not in the
   passing lists): `type-at`; `load-input-moduleof`, `load-typeof`,
   `load-input-typeof`; a file's abstract types one for every load of it.
   Fixpt's `gdb`/`lldb` support (code named and its frames told, source
   lines) is not taken either; kayak has perf's (C246). Then KFX's own
   `load-module` of files, so that kayak's units say their layers'
   interfaces (`load-moduleof`, `restrict`), as the user suggested.
   Since 6447f9b (C275): strings at a region, `(stringof r)`, in KFX (kayak's
   FX-26 has them since C285; KFX's waits for plan B, which needs it).
   Since 0c2e4dd: arm64's native makers and in-line allocation, and `lldb`
   (Fixpt's own). Not yet: a `load-input` maker whose loads are given its own
   binders (`modules/load-moduleof.fx`, `restrict-parameter.fx`, the
   `made-*` files), which a static splice cannot make; a family imported
   into another module (`import-list-and-family.fx`). Also `.fasl`s, heap
   images, a native front end, and a place's limits: Fixpt's own, nothing
   of kayak's ported.
4c. **FX-26's features since the pin moved to 63b95ef (C290)**, which
   kayak's FX-26 has not yet; the ported sources' marks moved with none
   of them carried over (the runtime's, tier 1's and the code generator's
   parts of each to come with it):
   - **Keywords** in KFX: the checker, the engine and tier 1 have them
     (C291, C294); kayak-rt has not (KFX refuses keyword values); nor the
     reader `#:|a b|`.
   - **Joins**, beyond `list`'s elements (C292): any call's arguments
     instantiating one type binder bounded only from below by a sum
     (Fixpt's `sum_lower_only`, 39318012).
   - **The engine's primitives and constructors within data** (C333): a
     list of them prints as tier 1 sees them (`#<immediate>`, `#<? 2
     fields 0 bytes>`), not `#<procedure>`, until they are Fixpt's objects
     (one heap, step 4).
   - **The live REPL's early run of a draft** (`live-repl.kfx`, the
     in-process speculation) lowers it with no checker facts: a module
     given where its type orders it otherwise is not reshaped there (C328),
     nor a `with` of a module value opened. The machine's speculation
     (`repl-tasks.kfx`) has them.
   - **Refusals in Fixpt's words** (C312; 122 of 406 so far): Fixpt's
     termination reasons after a `spin` mismatch ("; it may not end:
     …"); the storage knot's "and it is a T" (no type printer before
     `show-ty` in check.kfx); types printed alike (`car`'s parameter,
     inference variables `?` against kayak's `?1`); the tail
     (`target/kayak-checks/checkers`, `both`). `session.fx` on the
     compiled tiers differs only in a refusal's type printed.
   - **Fixpt's bb635fe8 on arm64**: a compiled word's code kept in its own
     bloblet (Fixpt's 516abc8e, x86_64's done, C342 to C344); arm64
     compiles nothing, Fixpt's interim, until bb635fe8 is ported, on an
     arm64 to run it on; arm64's register code (6c46d762).
   - **Exporting a new item from check-exprs.kfx's `expressions` module**
     (`mtype-opened`, at C315) broke the bootstrap's second generation:
     the Rust it emitted did not build (`expected &Res, found Void`, 382
     errors). Not looked into.
   - **The compile's remaining cost** (C361-C365): the compiler on
     itself, warm with memos 1.36 s (0.92 GB), plain 2.38 s (1.26 GB);
     of either, about a third is still the kernel faulting in memory the
     heap never frees. What makes most now (plain, 1.19 GB in all): list
     cells of characters (290 MB: the emitter's output, a module's body
     copied at each module around it in `put-module-around`, the output
     made a string by `rev->string`), the checker's `bix` index
     (180 MB: a path of the tree copied for each binding, and batching
     the bindings did not help, C365), lists of strings (112 MB), the
     read forms. The time left in kfx's own code is spread thin: no
     function has more than 2% of it (C365's profile); checking is half
     of a plain compile, emitting a seventh. Huge pages for the heap
     (`GLIBC_TUNABLES=glibc.malloc.hugetlb=1` took a warm run 2.96 s to
     2.29 s, C362's) would want `unsafe` in kayak-rt, which has none. A
     form's facts from the emitter's tree (`fidx`) instead of a scan of
     the whole list was tried, and was slower (0.94 s against 0.64 s):
     the tree mixes files' positions.
   - **Reps byte for byte Fixpt's**: what still differs from `fixpt check
     --reps` (C352: 431 programs the same, 445 on `tests/reps-passing`
     since C558): 63 differ (mostly modules' reps: abstract types,
     descriptions and their order; nested `poly`s; `param-sel`), four
     whose module type as a value kayak cannot read (C352).
   - **Staged code and sessions never give memory back** (the user's
     concern, 2026-11-03; corrected 2026-11-05): kayak's own doing, not
     FX-26's nor Fixpt's compiled machines', whose session is all in the
     heap (`sessions26.rs`, 6ddd924d: its front end in the session's
     third field, its globals cells of that front end's compiler, its code
     its words', which the machine keeps nothing of since 516abc8e), so
     that an unreachable session is collected, code and all. Only Fixpt's
     path on its Rust checker (`sessions.rs`'s thread-local `SESSIONS`,
     never shrunk) grows, as kayak does. kayak's: every word a listing
     reads is named, so a root forever (`named!`, `named-forwarded!`),
     a plain `stage`'s too; a session's globals are tier 1's (and the
     engine's) flat table, `fx26-session-K:NAME` (C311, from Fixpt's
     lowered path); `sessions` and `pendings` keep every session's
     checker state and every definition checked. The plan:
     `docs/research/session-memory.md`. (The user's tree of environment
     frames, each session a leaf, is what Fixpt's heap session amounts to.)
   - **I/O**: a child in a session of its own, not only a group (needs
     `setsid`, so `unsafe` or a helper); `dump-heap!` (59114584).
   - Fixpt's re-architecture, "heap types": types as reps
     (`docs/research/type-reps.md`, C299): what is left, the facts by rep
     (its step 3: the emitter, the lowering and tier 1's code generator
     reading a type's rep, not its printed text) and the 31 types kayak's
     export declines.
5. **The call protocol on tier 6** (performance item 3 below): the
   entry's stack bounds, the frame's header word, values kept in
   registers across calls; each part measured by the line tables (C250).
6. **arm64**: nothing of C241-C253 has run there (the Mac).
6a. **A memo the incremental compile reuses wrongly (2026-10-30, C54)**:
   `scripts/regen.sh`, with its memos (`kfx --cache`), made Rust that does
   not build, where the same compile without them is the fixed point. The
   compiler of 6fc82507, on the sources of the `stringof` change (C285),
   with the memos it had kept: `check_exprs.rs` lacks `nil`'s turbofish
   (`nil::<Str>()`) and `refuse`'s `match … {}` in 669 lines, facts the
   forms have now that a memo made before did not. The memo file and the
   sources' diff are in target/memo-repro/. The incremental tests' edits
   do not make this case: find what the memo's key leaves out (a fact
   outside the form's span the emission reads? the module's context?).
7. **Checker completeness**: the 12 of `scheme-bench/` kayak refuses
   (`checks-summary checkers --list refused`, after the `checkers` tests run); the knot rule at a poly's
   instantiation; `set-car!`/`set-cdr!` of a union's pair; the 69 programs
   whose types print otherwise.
8. **Register code's remaining differences from Fixpt's**: globals
   holding constant lists (`unrolled-lists.fx`), a module's member
   re-exported and inlined (`reexport-inlined.fx`).

## 7. Errors that point at KFX source: what is left

Done is `DONE.md` §7. Left:
- **Atoms have no position**: a message gives the line of the innermost
  list around what is wrong, which may be a line or two before it.
  Positions on atoms would need `sym` and the rest to carry them too.
- **No column**, only a line.
- **Generated Rust carries no `// file:line`.** The generated functions
  keep their KFX names (the mangling is reversible), and `kfx` checks
  before rustc sees anything, so a rustc error in generated code should
  be the compiler's bug. If that changes, a comment per `fn` is cheap.
- **Run-time errors** (`error`, `car` of `nil`) name nothing but their
  message: a Rust backtrace names the generated functions, so the KFX
  procedure, but not the line.

## 13. The checker: what it does not do yet

What it does is `DONE.md` §13. What is left:
- **What it does not check that rustc does**: nothing known. Each such
  case, when found, belongs in `tests/kfx-stricter` or `kfx-refused`.

## 14. Places as lifetimes

Done so far: DONE.md §14.

The cost, and what to decide: `docs/research/places.md`.

A Rust lifetime says how long memory stays valid, and in FX-26 what has
a memory lifetime is a *place*, not a region: a region is "a name in
types and effects, erased before anything runs", a place "memory that
data is put in" (`fixpt/docs/fx26.md`, "Regions and places"). The rule:

> a region's Rust lifetime is the lifetime of the place its data lives in;
> a region variable is a lifetime parameter, ranging over places.

KFX has it for `letrena`, places given to procedures, regions within
places, region polymorphism, datatypes over regions and handles
(`DONE.md` §14). Left:
- **The heap** is a place too (FX-26's `heap`): its handles are still
  `'static` (`Handle<'static, T>`, C478), though kayak-rt now collects
  it (C507-C511); a branded `'gc`, as coopt's `Value<'gc>` is, is what
  the rule asks once a collector has come.

Effects stay FX's: lifetimes check memory, not `(read r)` or `(write r)`
(§18).

## 15. Flat data: what is left

Done so far: DONE.md §15.

Flat arrays of `i64` and references are done (`DONE.md` §15). Left:
- other element types (`f64` first, which needs real literals and
  arithmetic in KFX), through a `(flatlayout T)` as a Rust trait (the
  checker has FX-26's general flat arrays since C175; KFX refuses all but
  the `-i64` prelude's);
- `distinct` region binders in KFX: the checker checks them as Fixpt does
  (C204), and KFX's restriction pass refuses them.

## 17. Small things noticed

Done so far: DONE.md §17.

- **Another machine's programs in tier 1's tests, to look at together**
  (the user, 2026-10-28, not high priority): C283 keeps a program that
  declares another machine's convention as it was there, unrun, as C135
  does for the corpus. The user is not certain that pinning such a
  program to its convention's machine is best. To look at: whether tier 1,
  which runs no native code of its own, could check such a program's
  words on any machine (Fixpt refuses the convention elsewhere, so its
  listing would have to be the other machine's, kept); or whether the
  program should say which machines it is for some other way.

- **K1 gaps a probe found, left** (2026-10-11):
  - a constant whose value fails and is never named does not fail in Rust
    (FX-26 makes it where it is defined; KFX at its first use, C21): a
    program FX-26 stops, KFX's Rust runs on;
  - an `i64` expected of a call reaches its arguments' calls in KFX, not
    in FX-26: `(define b i64 (car (cons 1 nil)))` and `(get (new 5))` are
    KFX's, not FX-26's (the values are the same). FX-26 checks a call
    argument against its parameter when an earlier argument fixed its
    type (`tests/kfx/families.kfx`), and finds it alone when only the
    result expected did; KFX's rule is a `list` alone;
  - a `list` made under `with` or `letregion` is at `acyclic` to KFX and
    at a fresh region to FX-26, which then refuses it where `acyclic` is
    expected; KFX would need FX-26's masking of fresh regions;
  - a list made where nothing says its region is at `%fresh`, one region
    for them all (FX-26 makes one for each): two such lists are joined
    where FX-26's may not be;

- **K1 differences left** (C36): a pair whose tail is a pair, found by
  itself, given where a list is; a literal in such a pair's tail.
- **A `cons`'s or `rcons`'s value is a pair to FX-26**, `(pairof T (listof
  T r) r)`, which it will not give where a procedure value wants a list
  (`(f (cons 1 (cons 2 nil)))`, `f` a local lambda): KFX, whose `cons` is
  a list's, accepts it (K1). Nor does FX-26 type a literal in a pair
  constructor at what the list's type says (`(the i64 (car (cons 1
  nil)))`, `(rcons r k (rcons r 1 nil))`); KFX does.
- **Bloblets' rest** (C31, C32):
  frozen bloblets; width; flat sums without a key (they need symbols);
  families over `flat`.
- **`letrena`'s rest** (C30, C34, C40): an alias body's `(place r)` of a
  plain region parameter (accepted; FX-26 refuses it);
  `rmake-array`, `rmake-icell` (KFX has no arrays of values, nor I-cells).
- **`null?` of an argument whose element nothing says**, other than a name
  or an `error` (`(null? (car (cons nil nil)))`), is refused; FX-26, whose
  `null?`'s binder is its argument's whole type, accepts it (C29).
- **A looping procedure's parameters are all `mut`**, even those no self
  tail call changes (`count-up`'s `n`). Only the changed ones need be.
- **Non-tail recursion is still as deep as its data**: a walk that builds
  a list on the way back (`string-chars-from`) needs `with_big_stack`.
- **Tail calls between procedures** of a `define-rec` or a `letrec` are
  calls, and grow the stack: only a procedure's calls of itself loop (a
  top-level one's, and a `letrec`'s closure's).
- **Warnings in generated code** are all allowed. Unused bindings (a
  `tagcase` arm ignoring fields) are the common ones; whether the emitter
  should avoid them is open.
- **`(the T e)`** is written as `e`. Rust could check `T` too:
  `{ let v: T = e; v }`.
- **`case` on an `i64`** is refused by FX-26, whose `case` compares integer
  keys as `int`s; KFX's `case` is on characters, and an `i64` dispatch is a
  `cond`. A request for Fixpt, if it matters: `case` on fixed-width keys.

## 19. Modules

Done so far: DONE.md §19.

The first step is done (`DONE.md`, C19): top-level modules, `with`,
`select`; and since, a datatype's tag shared (C408), a module's types with
parameters (C89), items naming later items (C85), `load-module` of a file
as a Rust module (C88). Next, by what Fixpt's `modules/` programs use:
- `the` sealing a module defined at the top level to fewer values or
  abstract types: a second `mod` re-exporting;
- modules as values beyond C24's parameters: made where given, sealed
  with `the`, passed on; dependent parameters.

Files are units in order, with no interfaces: every name is visible
everywhere after its definition, and every Rust item is `pub`. FX-26's
modules (`module`, `load-module`, `moduleof`, `with`, `select`) would give
interfaces and abstraction; they are first-class values, so their mapping
needs designing, perhaps a `moduleof` as a Rust module's `pub` surface,
or a trait.

## 20. Performance: what the benchmarks showed (2026-10-11)

Done so far: DONE.md §20.

`scripts/bench.py` times Fixpt's benchmarks and their ports
(`bench/ports/`) as kfx's Rust and on Fixpt's machines. What they showed,
and is left:

- **A type variable at a type over a region is refused** (procedures over
  regions take lifetimes since C42): its Rust type parameter being
  `'static`; dropping the bound needs to know which procedures need it (a
  datatype's constructor, `alloc`, and so whatever calls them at the
  type), a fixed point over the call graph.
- **A closure that does not escape is leaked all the same**: a closure
  object for every lambda (C481; `lambdaN` before), one each round in
  `closures`. One the checker finds stays within its scope could be a
  local, borrowed as `&dyn CallN`.
- **`rlambda`'s closure is the heap's**, not its region's: a `Box<dyn Fn>`
  in the region's arena would be freed with it.
- **`int` is twice `i64`** (fib 4.2 ms to 1.2): `Int`'s small case could be
  cheaper (a smaller representation, its overflow a branch rustc
  predicts).
- **Benchmarks whose inputs rustc sees are computed at compile time**
  (`helpers`, `loop`: 0.0 ms): a bench mode whose literals the emitter
  gives `std::hint::black_box`.
- **Tail calls between procedures grow the stack** (section 17).
- Fixpt runs the `i64` ports slower than the `int` originals on every
  machine: Fixpt's, if the user would tell its team.

## 21. FX-26 as well, on an asynchronous runtime (`PLAN.md` §6; the user, 2026-10-12)

Done so far: DONE.md §21.

The next goal. Phase A, in order (`PLAN.md` §6.5):
- **A library of tasks in KFX** (`lib/tasks.kfx`, C47): next in it:
  channels; nurseries and cancel scopes (continuation marks, which KFX
  takes from FX-26 when they are needed); Fixpt's `cancel.fx` and
  `context.fx` as corpus programs.
- **Effect polymorphism's cost** (C46): a box per call of an effect-poly
  procedure and per closure given one; monomorphise by colour if it is
  measured to matter. A datatype over an effect is refused.
- **Boxing only what recursion needs**: every suspending call is boxed
  now; a call outside its callee's recursive group need not be. (The
  async mode boxes only within recursion groups since C379; the
  effect-driven mode, `suspending-call`, still boxes every call:
  `boxed-call?` in `kfx/emit.kfx`.)
- **Record and replay** (C48, C51, C53). Left: I/O that does not block,
  answered as it arrives; the arguments in the log's header; more kinds
  of fault.
- **I/O and bytes** (C49). Left: `rmake-bytevector` when Fixpt has it.
- **Incremental compiling** (Q5, answered; `docs/research/queries.md`;
  the memos, keys and identity done, C54, C55, C384, C386, C387). Next:
  the library's names given in Rust (kayak-rt, from Coopt's
  `coopt-query`: coopt-adoption.md step 3's second stage), when a
  long-running compiler wants them; query runs as tasks when the
  compiler has a reason to wait. A warm compile's cost now is spread out
  (C386): emitting and checking from memos, the reader, the keys.

Phase B, the compiler for two languages:
- **The front end shared**: the checker grown to FX-26's is done (C208);
  KFX's restrictions a pass of their own is begun (C60, C154; §22 stage
  2, §30 step 2).

Phase C, FX-26's runtime:
- **The emitter's async mode** (C371-C382). Next: the rest of the
  overhead, futures' boxes and moves in recursive walks and in
  higher-order procedures (`any?`, `map`) given procedure values. Waits
  where nothing may wait: Fixpt's markers in progress (masking a wait
  leaves `spin` and the `io` split are in at 0d933ff, C393; markers,
  marker bounds and `effect-case` to come), then `waits?` replaced by
  their table; `docs/requests/fixpt-responsive-effects.md` asks Fixpt for
  sleeping apart from the clock, inspectable evidence and bounded effect
  variables. Next: `--async` with `--cache` (the mode in the memo key); a
  maker's poly or failing items; native code calling back a procedure
  that may abort.
- **The second self-hosting** (C366): tier 1's start-up never frees its
  listing's text or its compiled words (4 GB).
- **The second self-hosting**: the compiler built into an image of
  kayak's runtime (run on it, its output compared with the Rust build's:
  C66, C366).

Phase D: `unsafe` in a few runtime crates alone (Q7).

Throughout: where KFX or FX-26 lacks what runtime code in KFX needs,
raise it with the user first (`PLAN.md` K7, §8).

## 18. Research: regions as exclusive borrows (GhostCell tokens)

Places are lifetimes (§14), but regions are something else: permission
to touch data, which must not alias. Lucassen's anti-aliasing rule in
FX-87 (the user's observation, 2026-10-11) is the `&mut` discipline. FX-87's
checker (`GiffordHistory/mit-psrg-fx/fx87/old-impl/type-check.lisp`,
`no-aliasing?`, from `desc-of-proj`) refused:
1. a `proj` whose region arguments are not pairwise distinct, regions
   free in effect arguments included, the immutable region excepted
   ("Region conflict on arguments to PROJ"): Rust's refusal of
   `f(&mut t, &mut t)`;
2. a `proj` whose region argument is free in the `poly` instantiated
   ("Region conflict between arguments and POLY type"): Rust's refusal
   to pass `&mut t` to a closure that has captured `&mut t`.

**FX-26 does not have the rule.** `fixpt/docs/fx26.md` follows PLDI '89,
which assumes "the anti-aliasing rule of FX-87 is eliminated": "So do
we, until something needs it". Probed at `35b071f`: `(proj swap @c @c)`,
`swap` reading and writing both its regions, is accepted, and runs.

The mapping this would allow, after GhostCell (Yanovski, Dang, Jung and
Dreyer, ICFP 2021): each region a branded `GhostToken<'r>` (`'r` a brand,
invariant, not a memory lifetime), `(ref T r)` a `GhostCell<'r, T>`, a
procedure with `(read r)` taking `&GhostToken<'r>` and with `(write r)`
taking `&mut GhostToken<'r>`. rustc would then check FX's region effects
as borrows. It needs the rule: without it `swap` at `@c @c` borrows
`@c`'s token mutably twice. Rust's rule is finer than Lucassen's (shared
borrows may alias; only `&mut` must be unique), so with Lucassen's KFX
refuses a little more than Rust would, which K1 allows.

To decide (the user's): KFX reinstates the rule itself, in its checker
(§13), or FX-26 does, perhaps as an opt-in, so that stage 0 checks it.

**Deferred** (the user, 2026-10-11): regions, and `&mut`, wait until
this is settled; KFX avoids both meanwhile.

**Fixpt's answer** (2026-10-11, `fixpt/docs/research/region-anti-aliasing.md`,
on Fixpt's `origin/main`, past the pin). A survey found the full rule
costly (274 places would break, mostly `append` and `reverse`'s two-region
types) and Rust's own (aliasing XOR mutation) nearly free (9). Built, in
`31eebfb`: an opt-in `distinct` on a region binder, `(poly ((r1 region
distinct) (r2 region)) …)`, refused at any instantiation that does not give
`r1` a region provably apart from the other binders' and from the
procedure's type's. Proposed next there: `blobref-split`, flat data's
`split_at_mut`, whose pieces refuse `blobref+`.

**What kayak concluded** (2026-10-11, `CLAUDES_CHOICES.md` C9): since
every KFX value is `Copy`, a reference can always be duplicated, so even
at a `distinct` region two copies may alias, and `&mut` is out of reach
without an affine discipline. Mutable data is cells. What `distinct`
would still give is the checker's: effects on distinct regions commute.
What Fixpt's note says it gives a Rust transpiler: `&mut` between
parameters at `distinct` regions, and for flat data (§15) down to
`split_at_mut`; not `&mut` into heap data,
which may share within a region and would need a substructural
discipline. KFX's heap data is all frozen (`acyclic`), so `&` covers it,
as today. So the first `&mut` is flat data: a written `distinct` region
`&'r mut`, a read one `&'r`, `blobref-split` `split_at_mut`. That needs
no GhostCell tokens: Fixpt checks the distinctness, in stage 0.

The hard part either way is effect polymorphism: a latent effect that is
a variable, or a `maxeff` over regions, needs a procedure generic over
sets of tokens. A research note first: which of FX's rules carry over,
and what the generated code looks like for the compiler's own source.

## 22. The front end, shared (`docs/research/front-end.md`)

Done so far: DONE.md §22.

- Left of stage 1 (C56): `set-car!` and `set-cdr!` (KFX's pairs are
  immutable in Rust), `apply` and variadic procedures (stage 5), each
  still refused for KFX by its restriction pass.
- Stage 2: the restriction pass split off the checker.

## 23. FX-26's engine (`docs/research/engine.md`, C58)

Done so far: DONE.md §23.

- Next: the engine's speed (thread-local lookups, dispatch).

## 24. A uniform value beside unboxed generics (`docs/research/uniform-values.md`)

Done so far: DONE.md §24.

The user's proposal (2026-10-12), agreed to follow the checker's current
growth: unions, `datum` and first-class `poly` for KFX, as a `Value` where
types are not known and Rust's generics, unboxed, where they are;
coercions at the checker's subsumption points, views for lists. Reverses
C57 when done.
- **Left of step 2**: coercions more than one level down (C78, C82: a
  list of lists; a wrapper's procedure argument); rustc refuses them, not
  kfx; `datum-int?`; `no-pair`.
- **Step 3**: first-class `poly`, a generic instantiated at `Value`.
- More lookups as unions, one at a time (C83, C84).

## 25. FX-26 beyond KFX: what is left, by subsystem (2026-10-12, after C68–C74)

Done so far: DONE.md §25.

- **The engine's checker still refuses 150 of Fixpt's programs beyond
  KFX** (run-fixpt-programs at C819: 529 agree, 0 differ). The
  subsystems of C74's list (modules, sizes, higher kinds, first-class
  `poly`, `datum`) were each taken on, and by C208 nothing Fixpt then
  accepted was refused; the refusals since are Fixpt's newer programs
  (C279 found 40 of 535). Left: which subsystem each falls in, then each,
  as before.

## 26. The compiler in modules (the user's, 2026-10-12; C91, C92)

Done so far: DONE.md §26.

- Next by what each would hide: check-defs.kfx (98 of 127 names), check.kfx
  (82 of 215: a large interface), read.kfx (22), names.kfx (7). base.kfx
  and compile.kfx are mostly interface.
- The 0.02 s left: each module's scope (`module-prep`) made each compile;
  keep it by the module's text and the chain before it, as items are.

## 27. The REPL (the user's, 2026-10-13; `docs/research/repl.md`, C94)

Done so far: DONE.md §27.

- Fixpt's commands not yet: `,fits TYPE`, `,returns TYPE`, `,help` as a
  hole inside a form, `,disassemble`, `,list-outdated` and
  `,rerun-outdated` (redefinition at another type), `,redefine b|r`.
- Speculating `,type E`'s and `,time E`'s forms.
- Left on the front's thread: the check of a large draft, which runs to
  its end before the next key is drawn (a third thread for speculation,
  or the check in slices).
- Bignums in the engine leak (C99): KFX's `int`s are never freed, so each
  step on a bignum leaks its operands' conversions (500 MB for `(fact
  3000)`). Arithmetic on the limbs in the heap, or a free in `kayak-rt`.
- **Processes, the rest (C101, C102):** entries as processes of their
  own would need the machine's state out of globals and its heap split
  by region. Measure `par`'s threads against running in turn, and a pool
  if a thread a branch costs too much.
- **Conditions, what is left (C105–C107):** `current-marks` and
  `marks-of` (a `with-mark` in tail position replacing its key's mark);
  a procedure deeper in a mark's value than the key's own, lifted; a poly
  type with type or effect binders (rank 2 beyond regions); a `let`'s
  `nil` generalized, as FX-26's is; `load-module` in the REPL; Fixpt's
  other built-in modules (beyond `fx26:processes.fx`, loaded since C218,
  C219).
- **The REPL in processes (C111), what is left**: the draft's check
  still holds up keys, the front waiting for its worker (spawning the
  front's checks off, their outcomes as messages, would free it); the
  machine's failures not yet values (`exit`, a stack overflow, the
  heap's invariant) end the REPL, as nothing catches them in the program's
  own computation (the engine in a place, a monitored machine, would);
  whether to drop C103's REPL (`rust-repl`) once compared enough, the
  user's call.
- **KFX: a procedure polymorphic in a place alone** (its place only its
  mailbox's) leaves the Rust type parameter for the place unconstrained
  (rustc: "cannot infer type"); found by C111's relay.
- **From Fixpt 0a0e277 (C108), not yet in KFX:** `race` (cancellable
  branches; a failed one lost), the `sendable` kind.
- A skimmer in KFX, after Coopt's (repl.md, Coopt's skimmer): forms and
  the names they define, found lexically; for `incr.kfx` (measure first
  whether reading costs in a warm compile), and the REPL's names before
  checking.
- Stage 4: `load-module` in the REPL; an entry's output beside its line.
- Stage 5: behaviors (FrTime), a design first.
- A refusal is caught by the Rust as a failure, so the checker's state
  after one is whatever the failed check left (as before C94).
- kfx: a file `f.kfx` whose module is named `f` makes ambiguous Rust
  (`pub use f::*` beside `f::f`); refuse it, or name the file's Rust
  module apart.

- The KFX REPL (C111) starts some 7 ms slower than C103's (17 against 10 ms for an empty plain session), cause not found (not the per-thread constants); and some 55 µs more per entry, its worker and relay threads.

## 29. KFX-level backtraces on the engine (the user, 2026-10-14: second)

Done so far: DONE.md §29.

- The compiler loaded into the engine's REPL (`load-module` in the REPL,
  §27), to call its procedures on small inputs.
- A panic of the compiled Rust naming the KFX definition it came from.
- A test of `kayak-fx26 --run`'s failure (its stderr and status): the
  REPL's session (`tests/repl/backtrace.keys`) is the only one now.

## 30. The checker for FX-26 at large (the user, 2026-10-14: third; PLAN §9)

Done so far: DONE.md §30.

PLAN §6.5 step 8, now first among the steps to kayak being the reference.
The measure (C114): `crates/kayak-checks/tests/checkers.rs` (was `scripts/compare-checkers.py`); the plan,
`docs/research/fx26-checker.md`.
1. Printing as Fixpt prints, in `show-ty`: `poly` as written; a module's
   own effect (module types otherwise done, C165).
2. The restriction pass split off the checker (`front-end.md` stage 2),
   begun (C154–C175). What is left of what the comparison found
   (2026-10-25):
   - Redefinition at another type: done under `--check` (C202); the
     REPL and the engine's run still refuse it.
   - `conventions/poly.fx`: converting between a binder's convention and
     another, not yet.
   - `modules/load-layers.fx` (accepted, C203): its printing differs.
   The user (2026-10-25), on C183: Fixpt taking fixed-width integers as
   `int`s was probably a mistake, an ABI matter (an `i64` boxed where an
   `int` is wanted); perhaps `(raw i32)` apart from `i32`. Kayak follows
   Fixpt's checker for now, KFX refusing each use; if Fixpt changes it,
   the one rule in `fits` goes.
   Flaky: `processes/pselect-deadline.fx` under `cells-programs.py`'s
   `--slice 2` reported a deadlock Fixpt's run has not, twice in the full
   check (C184, C187); never in 300 runs alone, idle or with every core
   busy. Again in C680's full check (kayak-checks' cells, `--slice 4
   --slice-jitter 1`: "an i-cell read before it was written, and no task
   is left to write it: a deadlock", 8 s under the check's load); six runs
   alone after, each passed (0.27 s).
   Of modules left: printing, where Fixpt names a shared type by the
   latest abbreviation or description of it (`include-types.fx`), a
   module's own making's effect, a family's description `(dlambda ...)`,
   loads' names `%shared:PATH` (Fixpt's absolute).
3. FX-26's subsystems: modules, sizes, processes, higher kinds, bloblets,
   recursive types, unions; each a note first.
4. Refusals' places compared, for what both refuse, and the rest of
   their messages (the words compared since C312: 122 of the 406
   programs Fixpt refuses then said in Fixpt's words).
- `higher-kinds/proj-await.fx`: refused by `--check` alone, its constant's
  value checked again by the printer (a `proj` there).
- Of Fixpt's 143 front-end files, kfx accepts 7 as they are; 121 are
  refused first at a module file's form (`(module ...)`, its `hide`).

## 31. FX-26 to native code, as Fixpt's ladder (the user, 2026-10-14; PLAN §9, the main line)

Done so far: DONE.md §31.

`docs/research/native.md`: tiers 0 to 6 (the engine; cells interpreted;
the hand machine; stencils from kayak-rt; cells compiled; register code;
the native convention), Fixpt's formats taken whole, code bloblets in a
double-mapped code area as Fixpt's (code beside its fields), `unsafe` in one crate (`kayak-jit`).
1. What strategy A left open, for whatever else of Fixpt's we take as
   written (stage A is strategy B, C120, C121). **At Fixpt `7641962`
   (C119)**: 54 of 150 accepted. Next, by files: `atom is made from atom`
   in `parser.fx`'s module order (4); `table.fx` (3, now at
   `rehash-array`: KFX's `spin` for a call of a procedure over a type
   variable, C25, more cautious than FX-26's; TODO §30's kind); **the
   functor files** (62, looked at 2026-10-16, not taken on): each a
   `let*` of loads around a `lambda` taking modules by signature and
   giving a module that includes them, applied once each in
   `conductor.fx`'s one `let*`. KFX could expand each application
   statically (known modules, applied once), as C117 does a file's
   regions; a hand-made probe of `check-types.fx` so stopped first in
   `table.fx`. The cost is less the form than what follows it: the
   bodies are Fixpt's checker, and every place KFX's checker is more
   cautious than Fixpt's (TODO §30) stops one. Strategy B is the likelier
   road for much of it (the user: "strategy B is inevitable in some
   cases"); the eager reader's own states (2, expected). And
   `call-with-oneshot-continuation` whose procedure ends in an abort to
   its tag, as C45's form (C118; KFX still refuses `oneshot`,
   `kfx/restrict.kfx`).
2. Tier 1, what is left: prompts, marks and continuations' routines
   51–55; the three gaps in Fixpt's full listings worked around (C123),
   to be raised with Fixpt; words not Fixpt's exactly in
   `bloblet/flat-inlined`, `native/flat-keyed`, `native/variadic`,
   `run/variadic`, `run/case-tree`. The departures review
   (`docs/research/departures.md`, C231, C233) is done; what it left:
   - **Departure 7, Cheney's collector, no barrier read** (the user: "just
     leave this for now. We will revise the runtime entirely when we start
     pulling in Coopt's runtime and codegen design"): left; the runtime's
     collector and code generation to be revised whole then, from Coopt's.
   - **Departure 8, regions and reaps in the one heap** (the user,
     "Sure"): left for the same revision; unobservable, even in space
     (what a region held is unreachable once it exits, and collected).
   - **Departure 9, tier 6's frames kayak's own** (the user, "Yeah
     okay"): left for the revision from Coopt's code generation; the
     native-frame flushing work (departures 1, 5, 6) overlaps it, and
     would give tier 6 real frames.
   - **Departure 10, register code's registers on x86_64** (the user,
     "Okay"): left for the code-generation revision; `--fixpt-calls`
     (C140) already gives Fixpt's, checked every way.
   - **Departure 11, tiers 2-5 on tier 1's state**, and **performance
     before the Coopt adoption** (the user: "Frankly I was shocked by the
     overheads you measured, so hopefully we can address the bulk of that
     *before* undertaking the Coopt adoption"). The 2026-10-26
     measurements and items 0a, 0b, 1, 2 are in DONE.md §31. Left:
     0. **The I/O leak**, the rest (C233 did the results, the standard
        streams' text and the input's read-ahead): `read-file`,
        `list-dir`, `args`, `write-file` (KFX data per call); then each
        machine's peak memory flat over a 10x longer loop.
     3. The call protocol (values in registers across calls, frames on the
        machine stack), with the frame-flushing work (departures 1, 5, 6).
        Of what tier 6's code does (C240), a slot's bounds check, a
        frame's slots in one move, a comparison fused with its branch
        (C241), registers' knowledge of the frame (C242) and the entry's
        fills, guard and fuel (C251) are done; what is left of the gap is
        the call itself: each call's frame on tier 1's data stack, a
        record on the machine stack, the link and its reloading, fuel at
        each block (C242), and the entry's three stack bounds (C251).
        Each its own improvement, measured against C239's runs (`tak 30
        21 12`, `lists` 60000 rounds).
     Debug info for FX-26 itself, what is left (tiers 1, 4, 5, 6 done,
        C245, C246, C249; columns C247): `scripts/perf-expr.py` ported to
        KFX, and all of this a REPL `,profile` command (the user). A word
        from a module file of its own is given the program's file;
        positions are characters, not bytes; a listing's relative path
        read from where kayak-cells runs (no lines if not found there).
     Register code from kayak's compiler (`docs/research/
        register-code.md`; stages 1 to 4 done, C248, C252, C253, C259,
        C260): left, globals holding constant lists unrolled (5 words
        differ) and a module's member re-exported and inlined (2), C252's
        remainder.
     4. Tier 1's own 2.5-3.5x (KFX's representation: bounds-checked flat
        arrays, words through calls), if it still matters. Among it, from
        departure 13: tier 1's `word-at` and `word-set!` test every index
        for the code area (`code-on`, two compares; C226), on its hottest
        path: accessors of their own for the code area, or one
        reservation.
   - **Departure 12, the native tiers' code never freed** (the user,
     "Yep"): no action; tier 1 compiles a listing's fixed words once at
     start, so the code is bounded by the program. Relevant when tier 1
     makes words at run time (a REPL, `eval`): the code-stubs design
     (words in the collected code area) covers it. Compiling every word
     up front lengthens start-up for big listings: lazily, in the
     code-generation revision.
   - **Departure 13, values as addresses**: done (C244) but arm64's base
     register `x19` (`x-mem` in `cells/hand.kfx`), left until arm64 runs.
     Heap images do not need indices (the user): a dump
     with addresses normalizes as it writes, each pointer word an offset
     from its space's base (the code area's from its own), its tag kept,
     and a load adds the new base, a linear pass each way; the code's
     bytes need none while made code addresses through the state and
     reference plus `delta`, as the convention has it (a rule to state
     when images come).
   - **KFX a sublanguage of FX-26** (the user, C254): Fixpt accepts each
     of kayak's KFX units, checked (`fixpt-accepts.py`). Left: the 12 of
     `scheme-bench/` kayak refuses (`checks-summary checkers --list
     refused`, after the `checkers` tests run); the knot rule at a poly's
     instantiation, as Fixpt checks it there too; `set-car!` and
     `set-cdr!` of a union's pair.
   - **KFX's own object model** (the review's last item; the user: "these
     differences are reasonably motivated"): KFX may differ from FX-26 by
     refusing, as K1 allows (its continuations Rust futures, resumed once,
     C45). One possible hole to probe: values crossing into made code are
     copied (C116, "a copy native code keeps does not see KFX's later
     writes"), which would be reinterpretation, not refusal. The probe: a
     KFX program that gives made code a bloblet, writes it after, and has
     the made code read it, on kayak and on Fixpt. If they part, the
     remedy the user points to: FX-26's flat data and blobrefs, added for
     a value model laid out as Rust's, shared in place across the
     boundary (as syscalls pass `flatarrayof` and `bytevectorof`), copying
     left only for KFX's Rust-shaped values, which have no FX-26 layout.
   - **Self-hosting, after the Coopt revision** (agreed with the user):
     kayak's runtimes (tier 1, the engine, KFX's compiler) compiled by
     kayak's own FX-26 native compiler, standalone with their own
     runtime routines; KFX to Rust then only the bootstrap. Not possible
     before: today's native code runs on tier 1's state, so compiling
     tier 1 by it would be circular.
   - **Departure 1, made code's `poll`** (the user, 2026-10-26: "we will
     want all of 1,2,3 at once"): one piece of work, not split. `poll`
     as Fixpt's `common_poll`: (1) the step limit, the slice charged to
     tier 1's count, trap kind 1 when spent; (2) a collection at a `poll`
     (`may-collect`); (3) preemption with made code's frames live, those
     frames captured as Fixpt flushes its native stack into heap
     `native-frame` objects, so that a task switch with them on the
     machine stack is whole. Reaching tier 1 as `foreign` does (C228,
     C229). With departure 5 folded in (the user, "Yep"): the mechanism
     is Fixpt's, made code's frames flushed into the heap Larceny's way
     (`flush_all`, `restore`, a stack cache returned into by underflow;
     `fixpt-native/src/direct.rs`, `callout`, `overflow`), which gives
     preemption with them live, `overflow` going on instead of trapping,
     and a collection that reads no stack, retiring C229's copy of their
     values onto tier 1's data stack and back (correct, kept until then). With
     departure 6 folded in too (the user, "Yep"): every `may-collect`
     routine can collect, as Fixpt's `callout` does. Today made code's
     `cons` and `bloblet` bump through all of tier 1's reservation
     (`box[11] = heap-capacity`), never collect, and `panic!` when it is
     full ("the heap it was given is full"): a program bounded in space
     on Fixpt crashes kayak (read in the code, not run). To be: the bump
     against the state's `alloc-limit`, tier 1's threshold; past it, the
     slow path to tier 1 as `foreign` goes, which collects (frames
     flushed) and retries; `poll` alike; the slow path's logic tier 1's,
     in KFX, as C116 and `native.md` decision 6 meant. (On kc's own heap,
     made code's `cons` and `bloblet` do collect, C816; tier 1's still
     do not.)
   - **Departure 2, the step limit's scope** (the user: kayak to be the
     reference, "we will stop depending on details of Fixpt's listing
     format"): the rule, each top-level form its own budget, a step a cell
     run, is FX-26's, to be written down as kayak's definition says it.
     Kayak's compiler marks each form's start (a primitive cell, `%form`,
     beginning a budget); tier 1 obeys it, and so matches Fixpt and the
     engine on kayak's words. Fixpt's listings, run on tier 1 as a
     cross-check, have no marks: their program one form there, a limit of
     the cross-check, not kayak's. `cells-programs` leaves the marks out
     when it compares kayak's words with Fixpt's. Counting (a step a cell
     on every tier) stays: it is Fixpt's cellular machine's, the one
     compared with.
   - **Departure 3, the engine not Fixpt's evaluator** (reviewed): both
     its effects kept. `native/crossing-overflow.fx`, 3 million crossings
     deep: Fixpt overflows its Rust stack, the engine answers. Messages
     shared, not copied: tier 1 copies (`eq?` of a sent string `#f`, as
     Fixpt), the engine shares (`#t`), both as FX-26's `eq?` allows on
     immutable data (`fx26.md` "Identity": `#f` says nothing). To do:
     C219's note corrected (the `eq?` rule permits the sharing, not the
     transmissible rule).
   - **Space efficiency** (the user: "some kind of formal safe-for-space
     property, a la Will Clinger's asymptotic space efficiency classes";
     Clinger, "Proper Tail Recursion and Space Efficiency", PLDI 1998):
     kayak's definition of FX-26 to state the class every machine must
     meet (proper tail calls at least; which of Clinger's, `S_sfs` the
     aim, to be settled), and that running out of a resource is an
     implementation limit only where the program's needs under that
     class pass what the machine was given. Then tests of the class, each
     machine's, among them a bounded-memory loop per class of operation
     (I/O, allocation, calls, scheduling), each machine's peak memory
     flat over a 10x longer run (departure 14): Fixpt's crossing (Rust frames per crossing) would not
     meet it. These are FX-26's guarantees, not KFX's (the user: "it's
     okay for KFX to not enjoy the same guarantees that FX26 does"): KFX,
     kayak's language for writing its runtimes, may promise less; what it
     lacks matters only where it keeps one of kayak's FX-26 machines from
     FX-26's promises (so departure 14, kayak-rt freeing nothing, and KFX's
     own object model are KFX's, reviewed as such).
   - **Departure 4, tier 1's code area its own reservation** (the user:
     option 1): kept until the suffix stub lands, then its ordering check
     dropped. To do, on the user's arm64 Mac: kayak's made-code programs
     (`made-code/*.fx`, and kayak's own) every way, which tries both the
     code area reserved above the heap after the spaces (bottom-up) and
     made code run from a `mach_vm_remap` view. The user asked whether
     macOS needs code pages flipped between writable and executable: no,
     not as Fixpt and kayak map them, twice (read+write and read+execute
     views of shared pages, a fixed distance apart, nothing re-protected;
     Fixpt's `exec.rs`); flipping (`MAP_JIT`, per-thread
     `pthread_jit_write_protect_np`) is Apple's blessed way, kept per
     address by dual mapping only in letter. Not known: whether a signed,
     hardened kayak needs `allow-unsigned-executable-memory` for dual
     mapping, as `allow-jit` for `MAP_JIT`.
     **Decided** (the user, "sounds fine"): dual mapping the baseline on
     both systems (no kernel entry when code is written: tier 1 writes
     code bloblets at every seal and every collection's forwarding and
     sweep); `MAP_JIT` with per-thread toggling on macOS a hardening
     option, for W^X in substance or a signed, hardened kayak: the
     state's `delta` then cancels only the tag, tier 1's writes into the
     code area wrapped in toggles, made code unchanged. The instruction
     cache flushed after code is sealed (only instructions; fields are
     data), by user-mode cache maintenance (`dc cvau`, `ic ivau`) on
     arm64 Linux; on the Mac, `sys_icache_invalidate` disassembled to see
     that it enters no kernel.
   - **Through the review**: each rule that is FX-26's meaning, not an
     implementation's choice, flagged to be written down as kayak's
     definition of FX-26. So far: the step limit per top-level form
     (departure 2); `eq?` on immutable data (departure 3, as Fixpt's
     `fx26.md` has it); the space-efficiency class and resource limits
     (above).
   Next: native code's primitives with tier 2; of Coopt's collector's
   steps past Cheney, those not yet taken (kayak-heap has generations,
   marking, paced incremental majors, evacuation by summaries and spaces
   for places: DONE.md §31): heap regions collected one at a time (a
   regional collector), and tier 1's own heap, still Cheney's
   (departure 7); then stage A ported (`compile*.fx`, each marked
   `fixpt-source:`), its words compared with the listing.
   - Tier 1's step limit is the whole program's, Fixpt's each form's
     (C125): the listing has one `program` word. Marks between forms in
     Fixpt's listing would let tier 1 count as Fixpt does.
   - Tier 1's clock is the wall clock, as Fixpt's (C125); kayak's own
     runtime, later, Coopt's virtual clock of steps.
   - `scripts/gen-vprims.py` is stale: `fx26/vprims.kfx` was edited by
     hand since (C110's refusals), so regenerating drops them. Bring the
     generator up to the file, or retire it.
3. Tier 2, what is left (C126): given back still, as Fixpt's calls out
   for them: the other primitives, prompts, marks, continuations, `rest`,
   `field!`; each moved when a program gives it back often
   (`--gc-stats`). Tier 5: what register code gives back most
   (`cellular`'s control routines, the other primitives; C212 took more
   of `prim`). Tier 3, stencils, last (`native.md` step 5). Made code
   (begun C116), toward Fixpt's `made-code/frames.fx` and `generated.fx`
   on kayak, left:
   - `load-input` of a program's file; Fixpt's masking of reads of what a
     procedure made itself (`allocated.fx`'s `pack-code`);
   - a bytevector, shared rather than copied (a header of Fixpt's before
     its bytes), so that native code and KFX see one heap's data: the way
     to the heap a compiled program runs in (`native.md` decision 6);
   - more than four parameters (four since C126, `native_procedure4`;
     more KFX refuses, C208); integers past a fixnum (Fixpt's bignum); a
     procedure native code gives back.
4. Tier 3 (tiers 4, 5 and 6 done: DONE.md §31).
5. Twobit's passes; the compiler compiled into its own heap. Kayak's own
   code generator (`fx26/cg.kfx`, C133) compiles what its gaps list
   named, and register code, inlining and specialization are done
   (DONE.md §31). Left: Fixpt's lambda lifting, so that the words are
   Fixpt's; then the REPL's forms through it (§33's `,disassemble`).
   Most programs not compiled wait on the checker (§30).
- Tier 1 on a long run (C142, the user: "support long running
  programs/services"): what it makes of the runtime's own, never let go
  (C43), on a path a program takes again and again. A run's own memory
  is now the listing read, whatever the run's length (C148–C151). Left,
  as found: whatever `heap-stats` shows growing with a run's length.
- Tier 1 at `--slice 2` (C143): a resumed task has a step or two
  before its next preemption, so each turn of a loop costs some 6,700
  steps (C142 put that at each preemption; one is some 160). Fixpt's
  machine runs the same rule; tier 1's step is what costs, its slice's
  end now asked lazily. Left: `--compiled --slice 2` of
  `preempt/allocating.fx`, 139 s, gives tier 1 back nearly every cell
  (21.6 million entries in the short one), the hand-back itself
  (`hand!`'s copies of the registers) its cost; and fat LTO, 18% more
  of tier 1, not taken: every release build of the check would be under
  it (C143).

- KFX bug (C215): a local `lambda` whose captures include a list of data
  holding `Cell`s (the engine's IR) is emitted `Send + Sync`
  (`lambda3s`), which rustc refuses; the checker's crossing analysis of a
  closure should look at its captures' types. Worked around in
  `fx26/lower.kfx`.

## 32. `wcell`, `tword`, `wglobal` out of FX-26 (the user, 2026-10-16; C120)

Fixpt's grammar has them as base types beside `int` and `string`, and its
checker makes them at its start (`check.rs`, "Cellular code, for the
compiler written in FX-26"), with standard constants (`wcell-unit`,
`wcell-global`, `wcell-sum`, ...): handles on Fixpt's cellular machine,
added with its compiler in FX-26 (`61369385`, 2026-09-26). They belong to
an implementation, not the language: they should leave FX-26 proper, as
a built-in module, say, as native code's operations came with `(io
native)`. **Not raised with Fixpt yet** (the user: not to bother them
about it for now). Until then KFX refuses them, which K1 allows.


## 33. The REPL's commands, as Fixpt's has them (the user, 2026-10-16)

Fixpt's FX-26 REPL (`fixpt-cli/src/fx26.rs`, `help.rs`) has commands ours
(`fx26/live-repl.kfx`'s `command!`, and `repl-tasks.kfx`'s) lacks; fill the
gap where it makes sense. Ours already has `,help`, `,type`, `,time`,
`,load`, `,pending`, `,cancel`, `,step-limit`, `,apropos`, `,quit`.
- Now, on what we have:
  - `,fits TYPE`, `,returns TYPE`: what accepts, and what produces, a
    value of a type, by subtyping over the environment's types;
  - `,help` inside a form: a hole, answered from the types (what fits
    there) and by running the form up to it. In FX-26 Fixpt checks the
    hole and does not hold it, so no `,resume` or `,where`;
  - `,list-outdated`, `,rerun-outdated`, `,redefine b|r`: definitions
    using a global since defined again at another type;
  - `,code`: each form's generated code shown, on or off;
  - `,at FILE LINE COL` under an `--emacs` option: where the next form
    came from;
  - `,apropos KIND TEXT`, narrowed to one namespace (value, type, family,
    generative, effect, region, base);
  - the short forms `,h`, `,?`, `,a`, `,f`, `,r`.
- Once the REPL's forms reach the cells machine (our FX-26 to cells code
  generator, §31 item 5; kayak-fx26 linking kayak-cells):
  `,disassemble E`, `,disassemble-asm E` (`cells/show.kfx`, `hand.kfx`);
  `,native NAME [ARG…]` with tier 6's convention; `,inliners NAME` once
  register code inlines.
- Not to copy as is: Fixpt's `,pending [clear]` is about entries waiting
  on types not defined yet, while ours lists the entries not ended; if
  we come to have the former, it wants another name.

## 34. Tiers 2 and up on x86_64 Linux (the user, 2026-10-18; C134)

Done so far: DONE.md §34.

Fixpt has the whole ladder on x86_64 (`cellular/x64.rs`, its stencils,
`x86_64.fx`, `native-x64.fx`, `native-x64-regs.fx`, `direct/x64.rs`).
kayak's tiers 2, 4 and 5 run on x86_64, and tier 6 on both machines,
allocating as tier 5 does (DONE.md §34). Left, by what keeps words out
of tier 6 or makes them leave:
- x86_64's tier 5 to have what arm64's does itself since C212
  (`setfield`, `%make-box`, `%make-frozen`, `%fx26-procedure?`,
  `%fx26-mul` on fixnums) before `fuller` is turned on there
  (`direct-op?`'s second flag; `cells/hand-x64.kfx` passes `allocs`
  alone).
- Left, by words kept out on arm64: `%fx26-sched` (1564, the scheduler's
  own, tier 1's by nature); `%fx26-make-icell` (37), `prompt` (13),
  `%stay-cellular` (13), `modulo` (13), `abort` (12), `%fx26-error` (11),
  `exact-integer?` (11); the control routines (`prompt`, `callcomp`,
  `abort`, in `captures`).
- Noticed on the way (C210): x86_64's tables never send a block's first
  to its way in to tier 6, as C138 says they do: `yregister-compiled!`
  writes them after `h-6-on` is reset, so `t6-to` gives tier 5's label.
  Tier 5's calls and branches still go in. arm64's tables do (its calls
  are found by them); x86_64's to be made so and measured on Linux.
- Values as tagged addresses (C139): done on x86_64, without the base
  register; on arm64, `x19` to go the same way, and the arm64 side
  tried on macOS.
- `--fixpt-calls` (C140): Fixpt's tier 5 convention on x86_64, a toggle;
  the default if it ever measures better, or dropped if it never does.
- On arm64, measured on macOS: register code's return by `ret` (x30), not
  `br x30`, so that the processor predicts it, as x86_64's `ret` (C137);
  `bl`/`blr` already push to its predictor.
- Noticed on the way: Fixpt's `native/crossing-overflow.fx` (its §93, new
  at this pin) fails on Fixpt, a Rust stack too deep for calls between
  machines, and runs on the engine, which has no such calls:
  `run-fixpt-programs.py`'s one "beyond KFX" difference.
- The corpus's answers now differ by machine (C134): libm's last bit in
  `floats`, and `made-code`/`made-flat` say whether made code ran
  natively. If FX-26 is to say what `f64-tan` gives, as a reference
  must, that is for its definition (§9 of PLAN).

## 36. `letfreeze` and eq-tables in KFX (the Fixpt team, 2026-10-25)

Done so far: DONE.md §36.

Left: pair keys. Fixpt keys its tables by identity (`mapping`s since
C635, a key's identity made by `identity-of`) by mutable objects, a pair
among them; KFX refuses a pair's (`tests/kfx-stricter/pair-identity.kfx`):
§24's list-as-union view might rebuild a list, until the emitter shows
no conversion copies a pair at a writable region. `eq?` may stay
refused; later, perhaps, at those kinds' types.

## 50. Taken from Fixpt 0d933ff in part (C393)

Done so far: DONE.md §50.

- A quoted list or vector compiled as one constant (Fixpt's TODO §229), in
  `fx26/cg.kfx`'s port: an optimization, not taken yet.
- Bounded effect variables, `(e effect (within E))` (TODO §226), in Fixpt's
  checkers: kayak's checker refuses them, stricter, as yet.
- `allof` calls fitting a member by conversion or a module's reshape, and
  a `lambda` argument of no types (Fixpt d667f281): kayak refuses them.
- Macro provenance (`%provenance-id`, the heap's provenances, Fixpt
  9e75efab): with procedural macros, if kayak's front end takes them.

## 51. FX-26 as Fixpt has it (the user, 2026-11-12; `docs/research/fx26-macros.md`)

Done so far: DONE.md §51.

Track A, by stage: 0 to 5 done (`#%toplevel`, the expander's core,
inferred signatures and ellipsis, macros that make definitions and
descriptions, `import-with-syntax`, binding shapes and hygiene,
procedural macros); left, 6 the rest of the refusals and the differing
lines. Track B after it: the Rust runtime (`coopt-adoption.md` steps
4-6), and Twobit-style optimizations in KFX.
- `listof/nested.fx`: a list of lists against `(mu t (oneof (listof t)
  symbol))` refused ("a symbol is expected here").
- A family through `#%toplevel` reads its arguments at the top level too
  (C397): to read them in place.
- The driver's not-yets, what is left of stage 1's list:
  - in kc (C608, `docs/research/kc.md`, "A file's macros imported"): a
    loaded file's own import (`kc-file-own` given no loads: 7), a frame
    (a module in the file's module, and the path `(with (with %shared:K
    %frame:H) n)` to it, 5 with `main-own.fx`'s unframed; a frame named by
    a digest of its file's text, as Fixpt's, so an edit of a framed file
    expands its importers' uses again), `list-length` (`main-pairs`);
    instances (`main-instances`), `frame/` (its module `core`, a Rust
    crate's name), a type through a nested module definition, `(select
    (with m inner) t)` (its aliases named `inner..t`);
  - the engine's `--expanded-located` reads no loaded file, so
    kc-expanded compares none;
  - kc's `build` of a program that defines again a global an `include`
    gave (`main.fx`'s `limit`): two objects' `kcg_limit`, a link's
    failure, where kc refuses a top-level one defined again ("not yet: a
    global") and `kc run` gives the program's value: to refuse it so, or
    define it again;
  - a top-level module defined again, refused (C602) where Fixpt checks
    its uses again;
  - in kc a file whose expansion is a query of each form, as a program's
    are (a loaded file's is made whole, again when its text is not as it
    was); and when another file's are, each loaded file's expansions
    numbered apart, as Fixpt's tags are of the file's key (`m{F}m…`), or
    two files' uses of a third's template are one place, C557's bug
    again: §57, folded in here;
  - a `modnames` inside a shape's definition not yet; the `#:relied`
    check's names all the body's symbols, stricter than Fixpt's;
  - the REPL: the legacy `rust-repl` (live-repl.kfx) not yet; a live
    session's drafts and hints with macros untested; the `expands`
    effect, which C437's instance, made in a `letrena`, masks (still
    carried by `engine-main` and start.kfx's `main`);
  - two `define-syntax`es of one name each given, untested beyond a
    trailmark's;
  - procedural macros: not yet a transformer's answer a vector, nor, in
    kc, a use or a quoted datum that is one; a typecase of an `f64` or
    `f32` in kc not yet (kc had no floats when written; it has since §63
    step 4); the driver's lines (each list's, met; an atom's, the last
    list's before it).
- What is left of C449 (a transformer's request asked as the expansion
  goes): the engine's asker runs the engine again for each request (5 s
  at 200, kc's being a run of a transformer built once), and in-memory
  code (the user's steps 1-5, C449: one byte emitter, kc's own
  convention) would make each a call; `models/db.qnt` has no input set
  fresh (C449's `db-set!` of a key no node is of, no new revision); the
  expander written twice (expander.fx, expander-kc.fx), one asker's
  effect each, as KFX's Rust writes no module type of an effect
  parameter (a file of a place and an effect, FX-26's, kfx's to take).
- A loaded file's type named as one of the program's (the expander's
  `part`, lib/db.kfx's datatype `part`, C445): one type in the Rust kfx
  makes, which rustc refused. The port names the expander's apart; kfx
  should refuse it, as a module's ("a module's type named as the
  program's"), or keep a load's types apart.
- Found by macros' expansions, the checker's (C432): a `moduleof` a
  template makes, its labels keywords (`macros/desc-moduleof-given.fx`),
  which fails, "car or cdr of a non-pair", where it should refuse (TODO
  §53); a definition of no type whose type is not known
  (`macros/defn-hidden.fx`); mutable data at no region (`macros/swap.fx`,
  `many.fx`).
- A datatype's constructor named as a global already is (`place-named`,
  C442): kfx took it and its synchronous Rust built, the async mode's not
  (a call of the function then a future no one awaits). To refuse it, as a
  name defined twice.
- `(with #%toplevel get)`, as an expansion writes it (C444): the effect
  says the region unsolved, `(read ?0)`, where `get` says `(read @g)`.
- A unit's loads (C443) are in no memo's key: `kfx --cache` would keep
  a form's Rust though a file it loads changed.
- `kfx --cache` on the engine's unit fails, "substring range out of
  bounds", with or without the expander (C432, found measuring): the
  memos are used for kfx's own unit alone, so far.
- A `datum` shared, in Rust: it is data made and never written, but it is
  a `Value`, which holds a union's procedures and cells too, so no
  procedure another thread may run holds one (C102). Three of Fixpt's
  expander's procedure types are given `(read rs)` for it
  (`macros-port.py`'s `PATCHES`, C430); a `Datum` of its own in kayak-rt,
  `Sync`, would end them.

## 53. Taken from Fixpt 120b70e in part (C428)

Done so far: DONE.md §53.

- A `moduleof`'s label and binder written apart, `(abs #:t u type)`,
  `(desc #:d u D)`, and a `val`'s label a keyword, `(val #:x T)` (Fixpt
  687accf1): kayak's checker refuses them ("a module type's item KFX does
  not have"), stricter, as yet (`modules/moduleof-*-apart.fx`,
  `moduleof-label-with.fx`). Where the label is named nowhere free after,
  the binder renamed to it is the old form; where it is (an outer `t`
  beside the label `t`), module specs need a label and a binder apart.
  Program text is read at many places (kfx, the engine, kc), so the
  rewrite wants one pass they share, not the reader (quoted data).
- `get-environment-variable`, `(subr (io env-read) (string) (sumof (value
  string) (unset unit) (not-text unit)))`, and the I/O kind `env-read`
  (Fixpt be3b4291): kayak's checker does not bind it (stricter); every
  layer would take it as `read-symlink` was taken (C293): the checker's
  standard list, the emitter's I/O names, kayak-rt, the engine's
  primitives, tier 1's `cprims.kfx` (primitive 526).

## 52. kc (the user, 2026-11-12; `docs/research/kc.md`)

Done so far: DONE.md §52.

The compiler from scratch, of FX-26 and KFX, its passes queries. K0 and
K1 done (DONE.md §52); K2 onward Ghuloum's steps; the service after K2's
first steps.
- The engine: generic over effects and regions; values kept decoded in
  memory beside their text (each read decodes it now); a body that fails
  leaves its frame (an error ends the run today); asynchronous bodies on
  kayak-sched (Coopt's: a waited-on query a task); nodes no key reaches
  any longer collected; durability's shortcut measured.
- kc's step 15, macros: a macro's checks (a typed one's hidden
  definitions) checked with the program; a loaded file's own import, not
  yet in kc (§51). Step 14 (the effects that need the runtime) not done
  before it: the macro programs kc takes are those its back ends take.
- kc's code in memory (the user, 2026-11-17, C449; steps 1-5 done,
  DONE.md §52). Left of it:
  - (1-2) the assembly text made instructions as data (C450 assembles
    kc's text instead; one byte emitter either way, no byte changed);
  - (4) a large bloblet (more than 2^18 fields); what the program forgets
    to free of its code stays, where Fixpt's collector would find it
    (C456); tier 1's collector, KFX's, beside the Rust one, two
    collectors over Fixpt's layout (to-discuss 15; kcrt's own Cheney
    copy gone since C541);
  - (5) a transformer's run no longer a process of its own, so a fault of
    its code (a bad store, a loop with no end) is kc's.
- kc's front end fails (`car or cdr of a non-pair`, in `kc-unlocated`)
  on a transformer's `(typecase (car (cdr form)) ...)`, a typecase of no
  local, where the engine refuses it ("a typecase of a local of a union",
  C62): a refusal, not a crash (found by C454's benchmark).
- Models (`docs/research/models.md`): exhaustive checking (Java 17+ for
  Apalache; the snap's OpenJDK 27 works with `QUINT_HOME` and a temporary
  directory it can see); the model of the asynchronous engine when it is;
  the model's traces replayed against the KFX engine; Kani, if wanted.
- The checker refuses `(null? '())` ("a type null? is called at that
  nothing here says"), which Fixpt takes (`#t`): stricter, a gap (found by
  kc's step 3, C402).
- The checker refuses `((proj new @h) 5)` ("a proj of new given the wrong
  number of arguments"), which Fixpt takes: 8 of Fixpt's programs (C426's
  sweep of kc over the corpus).
- The checker refuses `(cons (list 1) (list 2))` ("a int is expected
  here"), which Fixpt takes as a pair whose tail is a list of another
  type, `((1) 2)`: stricter, a gap (found by kc's step 7, C406).
- kc's edit loop (C414, C415, `scripts/kc-bench.py`): the check is
  memoized and a refusal a value, and `kc serve` keeps the database in
  memory; still of the whole program, the memoized check's walk over every
  form (0.6 s at 5000 procedures): a form's check a query of its own, its
  inputs its form and the bindings it reads. A `not yet` of kc's own still
  ends `kc serve` (an `attempt` around a request needs the request
  cancellable, which a database's writes are not). kc's modules (C425;
  as values, makers, nested modules and `extend` done, C614, C615, C619):
  modules in kc's Rust back end. kc's types (C423): a product's field by
  name is done (C545), but an `extract` by label inside a quasiquote's
  unquote isn't placed (`extracts-placed`), and numbered fields out of
  order are refused; sums, products and datatypes in kc's Rust back end.
  kc's standard I/O (C546): `read-line`, `read-bytes`, the terminal's and
  the file system's primitives not yet; kcrt-core's input a buffer of its
  own beside kayak-rt's (`world.rs`'s `Input`), to share
  (`one-runtime.md`); a task's read or write parks rather than blocks
  (C547, unlike Fixpt's; a program with no tasks waits, one task the
  same); still blocking: a top-level value's line (`kc_show`, after what
  is parked), kayak-rt's engine's own I/O, and a socket's write past its
  room (a chunk is a pipe's `PIPE_BUF`); once processes' output waits too
  (46-54), one wait over every source (kayak-sys's `Poller`, epoll)
  rather than `poll` of a list rebuilt each wait.
- kc's compile time (C548): l0's variables are looked up by a walk of
  every binding (`l0-number-of`), a third of a large program's cold
  build; `kc run` assembles the whole program each run (its in-process
  image), where `kc build` reuses each object. `kc build` (C419): an
  edited procedure an object of its own (weak symbols in its run) should
  reassembling its run of 64 ever be seen.
- `lang-items.py` lists the emitter's calls of kayak-rt by `NAME(`, so
  `sum_tagged::<P>(` (C499; `sum_new` before) and `sum_payload::<T>(`
  are not listed (C409), nor the macro `tag_lit!(`.

## 54. The expander's state in kc's collected heap (the user, 2026-11-17)

Done so far: DONE.md §54.

The user: "I believe I do want the expander's state in the collected
heap", and "work via those steps". As Fixpt has it: the expander runs in
the heap its transformers do, its bindings traced roots, a transformer's
code freed when its binding is, by the collector. kc's expander today is
Fixpt's (fx26/macros/expander-kc.fx), compiled by kfx into kc, on
kayak-rt (collected since C511; kc's own native code on the same heap
since C538, C541); C456 frees a transformer's image when kc's cache drops
it (16 kept, `transformers-most`), not when nothing reaches it. Steps (1,
the survey, and 6, incremental collection, done: DONE.md §54):
2. **The gaps closed** in kc's native compiler, each a step with its
   tests, until `kc build` makes the expander and it expands as kc's KFX
   one does (`kc-expanded` the yardstick). The code generator's gaps are
   closed (C458–C470: kc compiles the whole expander); what is left of
   step 2 is below.
3. **A heap that persists**: one for the expander, collected, never
   reset between forms and requests.
4. **Transformers as closures in that heap**: a `define-syntax`'s
   transformer compiled into a code bloblet of a collected code area,
   its binding the closure; a use a call of it.
5. **Code collected**: kcrt's collector marks code bloblets the heap
   reaches and sweeps the rest, as Fixpt's area (C456's room and
   generations under it); the cap of 16 gone.
7. **The database at the boundary**: kc's front end asks the native
   expander a form at a time; memos hold data (expansions' text), never
   heap pointers.

What is left of step 2 (the survey, C457, and its follow-ons):
- **Delimited control, left of C458–C460**: a copy past a header's
  fields (C460: past 262140 words), `letregion`, the Rust back end's
  control.
- **The pin at c5b5991 (C525): what was carried as a gap.** Fixpt's
  `utf8` (279c16cf, TODO §306/§310 there) in KFX: the type and the four
  conversions (`string->utf8`, `utf8->string`, `bytes->utf8`,
  `utf8->bytes`), each of the whole buffer where Fixpt's takes a view;
  `utf8?`, a `utf8` in `datum` and `typecase` since C531, `(bytesof r)`
  since C682; not yet `utf8-length`, `-byte-length`, `-ref`, `-next`,
  `-substring`, `-slice`, `utf8=?`, `bytes-as-utf8`, nor the view
  `(strof r)` and its operations. kayak-rt's `Utf8` Fixpt's own object,
  kind 49/50, since C530. Tier 1's and the engine's `utf8` are Fixpt's
  object; the IR evaluator's (`prims.kfx`, called by nothing) a string's
  value. kc's native back end has `utf8?`, `utf8->string` (C532),
  `string->utf8`, `utf8->bytes` and the `#utf8"…"`/`#u8(…)` literals
  (C625), not the rest. In the expander's port (`macros-port.py`):
  Fixpt's `table.fx`, generic hash tables of a `(oneof nil (pairof k v
  r))` lookup (C75), stood in for by the shim's set of symbols; its
  parametric abbreviations written out at each use, as kfx's checker
  binds none across a module maker's `include` nor in its items
  (`maker-items-found`); a poly of a poly merged, as C70 asks. Phase 1's
  forms carry their file's directory now (Fixpt's 6851f807): a load in a
  `begin-for-syntax` read from the engine's directory, not the form's
  file's (kc-expanded's KNOWN, `PHASE1_DIR`; seen again at C671 as kc's
  panic on `procedural/for-syntax-load-macro.fx`). The engine's plain
  driver refuses a redefinition of a module global with abstract types
  (Fixpt's 029bad8c reruns its users), as it refuses any change of type;
  its `--check` driver reruns.
- **kfx's reader has no `|…|` symbols** (found at C470): `kfx/read.kfx`,
  kc's and kfx's reader, reads `'||` as the symbol of two bars, Fixpt as
  the empty name (R7RS). The expander's source has none. To be fixed in
  the shared reader (a kfx change: its fixpoint). The writers bar a name
  that needs it since C650 (`put_symbol`, `symbol-written`); the
  reader's half is noted in TODO §65 too.
- **Left of loads** (C471's): a `define-datatype` in a file of a place
  (`not yet`).
- **Module paths, `a::b`** (Fixpt's TODO §296, at the pin since C474):
  kc's expansion a form at a time knows not `m`'s shape where a path's
  `with` asks it (`#:relied #f`), so kc refuses `m::x`, which the engine's
  expansion of the whole program, and Fixpt, take
  (`modules/colons-macro.fx`, kc-expanded's KNOWN). And the engine's `with`
  takes a variable alone, not a path (`parser-exps.fx`'s `with-module`).
- **Gaps of the pin's (C474)**: Fixpt's interned symbol's name now a
  *text* (an immediate, its heap's name's number, `value.rs`'s
  `IMM_TEXT`), not a string; kayak's symbols, kc's and the engine's, hold
  a string still (Fixpt's formats everywhere: to follow with §55 item 2's
  heap design, a name table each heap). `gensym` (FX-26's, its own effect)
  neither kc nor the engine has.
- Not seen by a survey of the code generator: the expander's host: its
  asker, the bridge's data, its files read.

- **kc atop kc: what the survey found** (C477; the user, after C476,
  asked for kc's code on a collected heap, then "Survey first, then
  decide"; recorded at their word, not chosen; the collected heap came
  by kayak-rt's collector instead, C478–C524). kc's own program, its
  unit's 26 files made one (32,723 lines), its syscalls let declare. kc's
  checker takes it whole (48 s); kc's code generator refused 355 items,
  `not yet` 4956 times, of 107 kinds:
  - **`i64`** (3222): KFX's names (`i64->string` 1843,
    `string-length-i64` 481, `string-ref-i64` 301, `char->i64`,
    `i64-and`, `-shl`, `-shr`, `-xor`, `fnv-string`), and 17 literals
    past a fixnum (FNV's): kc's `i64` a fixnum (61 bits) where kc's
    hashes wrap at 64; a 64-bit integer in kc's native code, boxed or not,
    the new mechanism.
  - **Modules' `define-rec`s** (647, the largest names `place-of` 224,
    `poly-type?` 114, `expressions..nlist-size` 41): kc flattens a
    module's `define`s by renaming (C425), not its `define-rec`s, so the
    calls renamed find nothing.
  - **Strings and characters** (264): `list->string`, `string->list`,
    `char-downcase`, `has-char?`.
  - **The system** (170): files, processes, `args`, output, `exit`,
    `define-syscall`, the code area (`seal-code`, `kc-routine`).
  - **Bytes** (99): bytevectors, flat arrays, `make-bloblet`,
    `utf8->string`.
  - **`attempt`** (11): a failure caught as a value (the database's
    refusals); kc's native code's failures end the run.
  (Products by field name, 543 then, kc has since C545.) Not seen:
  whether the native kc answers as kfx's Rust does; the bootstrap to a
  fixed point. Each kind's state since not surveyed again.

- **Left of kayak-rt's heap in Fixpt's grammar** (C478–C506; what is
  done, DONE.md §54):
  - The corpus's programs of another machine (`made-*.rs` but x86_64's)
    are to be blessed again on it.
  - A sum: its payload's type kept in one field Fixpt's has not, before
    its trailer (`SumDesc`, what traces it and checks a read of its
    payload), until its payload's word says its type itself; a tag
    symbol's name a string's word, where Fixpt's is its heap's text, and
    no global's place (−1).
  - kayak's symbols not yet one of each name (each `string->symbol` a
    new object; `eq?` compares objects, then hashes and names).
  - Peak memory up 3 to 6% at C495, not explained; a cold build's
    bignums, 82,546 (2.6 MB, of 36.0 million allocations) with kc's object
    cache empty, not yet traced to where its 64-bit integers are made.
  - A dynamic value (C506): a member narrowed by its kind, not its type,
    its element types the checker's to keep, as Fixpt's native code's,
    to-discuss 17; a member whose stored word is not Fixpt's own, as yet
    `&Slot`'s, copied where given, not narrowed again; a census reaches an
    array's, a box's, a product's, a bloblet's and a datatype's value's
    object from a value by its block, so a trace without one counts them
    opaque.
  - Left opaque, each by an impl of its own: a continuation, scanned as a
    stack is (C493), and a blobref into a typed suffix, an interior
    pointer.
  - A product left in line: an `Option`, a datatype's field of a product
    type (none in kc), a message, an I-cell's value, a continuation's and
    a knot's.

- **Left of the collector's steps** (Bartlett's mostly-copying, the Rust
  stack conservative and the heap precise; the user, after C506: "Go for
  it"; what is done, DONE.md §54):
  1. *One space* (C507): a big flat array of 0s (`zeroed_cells`,
     reserved, C139) not the space's; the space's chunks only appended to.
  2. *What is held as itself* (C508): `Option`, a handle, a continuation
     and a blobref still held as themselves, which the assertion keeps
     out of every heap object (none is, in the workspace's programs and
     the check's). Not so (C749): a closure's free values (`Free`,
     `closureN`'s) were never asserted; `Code` now six fixnums (C749).
     Still raw there, asserting `Free` finds: a continuation's `&Cont`
     (`suspend`), a `&FlatArr` (`bloblets.kfx`'s `total`), a place's
     handles (`module-place-held`, `-star`'s `Cnt`, a module maker's
     instance: its state a heap object since C753, held as its word, its
     place still its address): each an aligned address, tag `000`, which
     no collector reads as a pointer, so the assertion waits on their
     Fixpt words; an I-cell and a mailbox kayak-rt's, not Fixpt's objects
     (kinds 46, 47), what they hold the roots' (step 3), as the shared
     heap's to be (§55 item 2).
  3. *Roots* (C509): a thread's roots its own (a future or region moved
     to another thread under its maker's); a continuation never resumed
     keeps its future a root; not yet roots: a procedure given to native
     code (`foreign_procedure`), a capture on its way to its prompt
     (`CAPTURE`), a `spawn`'s closure before its thread runs; tables keyed
     by address (a sealed bloblet's copy, the string cursor) to update
     when an object moves; stale words in frames pin (kcrt-core zeroes its
     frames, C453). Its cost (C510): every boxed future still registered
     and given back, its thread's slab with no lock, which leaves the
     async compiler 11–14% slower than at C508. To come, if it matters:
     only a task's first future registered, the mark following words into
     kayak-sys's allocator's blocks (C370's, made for these boxes)
     instead.
  4. *Collect* (C511–C513): `par2_shared`'s branches (`unsafe-par`)
     collect not at all while they run (`space::Concurrent`), as each
     writes the other's objects; large objects never moved; a procedure
     given to native code kept for the run (no root shows it); every
     mailbox and I-cell still scanned by every pass while it lives, and
     one whose contents reach it (a pending message of its own address)
     kept till they go; an ended thread's kept objects roots till a thread
     takes its registry; a future's box a root while it lives (a cycle
     through a continuation's body keeps it); pages a thread takes after
     its end began (an allocation in a thread local's drop) never adopted;
     kayak-rt code holding values in a `Vec` across an allocation marked
     by hand (`space::NoCollect`: C513 found five unmarked, by the stress
     step at every allocation); a scheduler's boxed tasks not yet roots;
     aarch64's d8–d15 not spilled; a sealed bloblet's copy pinned through
     its table, not moved; the census's mark (`roots::reached`)
     heap-stats only.
  4b. *Generations and publishing* (C516–C522): the copier's test of its
     own fragment's pages a walk of them; a value held as itself
     (`WHOLE`) shared, not copied, at a send (C519's debt), and
     `unsafe-par`'s constants' blobrefs left in place (C520); (e) the
     shared heap's own incremental collector, which waits till something
     needs a shared heap that changes.
  5. *Measured* (C514, C523, C524): about 50 ns an object, spread over
     the scan's calls (each field's page found, a header decoded for each
     object's extent), and a page's zeroing as it is taken (2.7% of kfx's
     run). Pins of smaller lines than a page (Immix's), promotion filling
     the free lines of pinned old pages, for programs kayak does not
     write; and the emitter's self tail call where a binding hides a
     parameter (`hide`, emit.kfx: a call, not a loop), to be renamed by
     the emitter, not by hand (C524 renamed the two the census found
     deep). The frames' census (`KAYAK_GC_FRAMES`,
     `scripts/deep-frames.py`): run it on a new load to find the next.

- **`kc build` with no linker** (parked, the user, 2026-11-18): a
  prebuilt runner (kcrt and a loader) sealing the program's image as `kc
  run` does (C451, C454), the image beside it or appended; no `cc`,
  `collect2`, `ld`, `mkdir`, `rm`; one code path for a built program and
  one run in process. Measured first (after C475): an edit's build at
  1000 procedures 0.35 s, its processes 0.030 s (the link against the
  shared runtime 0.024 s): 9%, so parked for kc's own 0.32 s. To settle
  when taken: how the image travels, what becomes of objects by
  fingerprint (C419) and kc-objects, a built program's start.

- **A race in tier 1's `pselect` over processes** (found at C475's check,
  2026-11-18): `kayak/io/pselect-processes.fx`, under `--regs --compiled
  --gc-stress` on a loaded machine (7.7 s, not 0.7), gave `"0 one\nexited
  4"`, its second line lost: the process's end seen before its last
  output taken, which the program's `pselect` says cannot be (C296). Six
  runs alone, each right. To find: whether tier 1 marks a process ended
  while its output's pipe still holds text (kayak-rt's polling, C295).
  Again at C504's check (2026-11-21), the machine at a load average of
  ~450 from elsewhere: under cells, timed out at 600 s (a hang, not a
  lost line); 30 runs alone after, each right in under a second. Again at
  C757's check (2026-12-07), under cells, a 600 s hang; 5 runs alone
  after, each right in 0.7 s.

- **`cargo build --workspace --all-targets` fails to link kayak-kcrt's
  lib test** (found at C506, 2026-11-21; so at C505 too): its `#[no_mangle]
  main` and the test harness's are two `main`s. The check builds no such
  target (clippy checks it, unlinked). To mend: `#[cfg(not(test))]` on it,
  or `test = false` for the lib.

## 55. Debts against K8: what works against parallelism (the user, 2026-11-18)

Done so far: DONE.md §55.

The user, on kc's `kc_args` (C464) being the image's, so that two
threads running one image would clash: "I had hoped that Kayak and kc
were taking a more forward thinking approach to this. Can you make a
list of all the known places where we have opted for things that
actively work against a multi threaded program?"; then "record this
list", and the objective behind it, PLAN.md's K8. The yardstick is
FX-26's: a program means the same whether its processes take turns or
run on threads of their own, each with a heap of its own; they share
frozen data and the globals' bindings, read only.

kayak-rt (KFX's Rust) was built for threads (C101, C102: each process an
OS thread, its state thread-local, `SCHED` locked, `Send` checked by
rustc); nothing of it is on this list but items 13, 14 and 17. kc's
native side is, nearly all of it chosen in C448–C464 (items 1, 5, 7 and
12 are done, DONE.md §55):

2. **The shared heap's collection, across workers, then incremental
   and moving.** The design (the user, 2026-11-18): **a heap per thread
   and a shared heap**, as OCaml 5's domains and Erlang's processes have
   them; built in part (DONE.md §55: kcrt's Cheney gone, C541; the
   shared space, its promoting barrier and buffer, C636–C647; a heap per
   worker, C648; globals and placed tasks promoted, C653). Left: the
   shared space's collection across workers (K8 step 3f: stop-the-world
   at each worker's safepoint, marking from every worker's roots; past
   one worker no worker sweeps the shared pages yet), then incremental,
   then moving (K8 step 6). The shared heap is where collection must be
   incremental (K8). **The
   shared heap is not assumed not to move** (the user: "we may still put
   a moving collector there at some point; we will just have to ensure
   it remains incremental"): so every pointer into it is one its
   collector can update (a thread heap's, by a remembered set or as
   roots; the symbol table's and its caches'; native code's registers at
   safepoints), and no address is an identity or a hash. That needs no
   read barrier: the user's thesis (Klock, *Scalable Garbage Collection
   via Remembered Set Summarization and Refinement*, Northeastern, 2011;
   Klock and Clinger, "Bounded-latency regional garbage collection", DLS
   2011) moves objects incrementally, one region at a time, with bounded
   pauses, utilization and space, by a write barrier, summaries of the
   locations that point into a region, and snapshot marking; the user:
   "We can accomplish this; the only question is whether we can bear the
   cost." Coopt read it (`../coopt/docs/research/heap-regions.md`, R5)
   and built it (M12, `coopt-heap`: its pauses bounded in work units and
   tested, no full collection under the generational adversary), for one
   mutator; its throughput, the cost, was planned to be measured
   (R5 §4.6) and is not yet. Coopt's crates are kayak's forks, so
   `coopt-heap` is the place to start. What threads add: each mutator's
   barrier and snapshot log, each thread's stack and heap among the
   shared regions' roots, and an evacuation's O(R) step with every
   thread stopped at a safepoint, or handed what moved. Code is apart:
   the code area (C456) does not move it, on purpose. To take with
   to-discuss 16 and §54's steps 3 to 6, which decide kc's heap.
3. **Symbols in the shared heap, with a cache per thread** (`kcrt-core`,
   `SYMBOLS`; one table the process shares, locked, since C467, DONE.md
   §55). Interned per thread, one name on two threads was two symbols, where `symbol=?` is identity and FX-26's
   symbols are transmissible: wrong under threads, not only unready.
   Unifying symbols as a thread's are promoted into the shared heap (the
   user's question, 2026-11-18) fixes the one promoted, not another
   thread's of the same name: A's `foo` sent to B, promoted, and B's own
   `foo` never promoted, so B holds two, not `eq?`; mending that where
   they meet (B's references rewritten, a forwarding word followed at
   each comparison, or names compared) costs every comparison. So a
   symbol is interned in the shared heap, in one table the process
   shares, a concurrent map mostly read, with a cache per thread of name
   to symbol; a comparison stays one word's. Fixpt's symbol has a global
   binding's slot, process-wide by design; Java's `intern`, Erlang's
   atoms and Racket's symbols are so too. A gensym, uninterned, may be a
   thread's and promoted as any object. The symbols hash by name (FNV,
   Fixpt's), so the shared heap may move them (item 2); the table's
   policy for symbols nothing reaches, weak or kept, to choose. With
   item 2's shared heap, of which it is the first object.
   Left: the cache per thread, once interning shows in a profile; the
   symbols in the shared heap (today in kcrt's own memory, outside kc's
   heap), with item 2.
   An idea of the user's, not dug into (2026-11-18): whether "A sends
   to B" has an encoding as a distributed-systems problem, N systems
   collectively and incrementally negotiating a shared vocabulary.
4. **What a run writes and its failure, per thread** (`FAILURE`,
   `GIVEN`, kcrt-core's thread-locals): a second thread's never reaches
   the run that began it. Per run, with item 1. (`OUTPUT` is the
   process's since C655, DONE.md §55: a placed process's output reaches
   its run, but two runs at once in one process would share it.)
6. **In process, a heap per size, every run of the size given it again**
   (`kc/native.kfx`, `heaps`, C454): two runs of one size at once share
   it. A heap per run, or a pool.
8. **Code freed while it may run** (C456): kc frees a transformer's image
   when its cache drops it; kayak-rt checks the code is live at entry
   only, so a thread inside it could have it freed under it. §54's step 5
   (code collected) to take every thread's stack as roots of code.
9. **kc's caches, one writer assumed** (`kc/main.kfx`'s `transformers`,
   C454, C456): harmless while `kc` and `kc serve` take one request at a
   time; a lock, if `kc serve` takes many at once.
10. **kc's processes on threads, the rest of K8's steps**
    (`docs/research/k8-threads.md`: M:N, a heap per worker; I-cells and
    mailboxes in a shared heap, collected; frozen data copied; a `par`'s
    worker yielding, its heap held). Steps 1 and 3.1–3.6 done (DONE.md
    §55, C636–C657: the shared space, worker threads, placed processes,
    messages and waits across workers, relayed failures, `KAYAK_PLACE`
    a test mode). Left: the shared space's collection across workers
    (3f) and the check at 2 and 4 workers under gc-stress's modes (3g);
    migration, an idle worker taking a parked process (4); `par`, the
    worker yielding and holding its heap, the branches on others (5);
    the shared heap's collection incremental, then moving (6). Each item
    above, once done, gets a program run with processes on threads of
    their own (K8).
11. **A file of a place, one item to kc's database** (C471,
    incrementality): kc lowers a file of a place as its maker, one form,
    whose body holds every procedure of the file (each instance's items
    scoped as a program's globals, its values in an array of its own).
    An edit of one procedure in it lowers and assembles the whole file
    again: the expander's, its 1583 procedures, where a program's are an
    item each. To come: an instance's procedures items of their own,
    each taking its instance's environment (the array) as a closure's,
    the maker making the closures alone.
13. **kayak-rt's lists of kept objects, read by every collection**
    (C521): what crosses is copied now and no collection follows another
    thread's heap (DONE.md §55, C517–C522), but a process's group and
    mailbox and an I-cell are kept objects of the thread that made them,
    and only each thread's list tells it another holds them: every
    collection still reads every other thread's list. The scalable way
    is item 2's: such objects in a shared heap (as kc's are since C639),
    so that a thread's pass reads only its own heap and the shared
    heap's remembered set. With items 14 and 17.

14. **What a collection frees, kept in lists the process shares** (C513):
    the large objects one sorted list under one lock (`space::LARGE`),
    copied into every collection's view and walked whole by each one's
    free, an insertion moving what follows; what is kept found by an
    index each collection rebuilds from every thread's registry; an
    ended thread's pages adopted by whichever thread collects first,
    which then does their collection alone. The scalable way: a thread's
    large objects its own (as its pages), found from a word by a table of
    the address ranges large objects are given from, as chunks are; kept
    objects in the space (item 2's heap per thread), so that no index is
    needed; orphans shared out among the threads that collect. Not taken
    now: the cost is not that of what was done (a large object's lookup
    would need its own allocator of aligned runs, as Fixpt's regions
    have), and kc's programs make few large objects once they are freed
    (55 MB at `expander-facts.fx`'s peak).

15. **A loaded file's forms found by offset, a walk** (C609):
    `kc-tops-from` finds the top-level form holding a node of a loaded
    file from the file's first form, so that relocating a program that
    loads a file of n forms, each met in another file's forms, takes
    n²/2 steps (a program's own, walked in order from a cursor, n). Not
    of parallelism but of K8's scalable way: an index by offset (a
    sorted array, searched by halves, as fx26/macros-driver.kfx's
    `drive-search` does) when a loaded file's forms are many.

16. **Frozen data copied at every crossing** (2026-11-30,
    `k8-threads.md`, as Fixpt's H3 decided): a large frozen message costs
    its copy, nine tenths of which sharing would save. When a measured
    program sends thousands of words often: frozen data past a size in
    the shared heap, sent by reference.
17. **kayak-rt's I-cells and mailboxes leaked** (`leak_shared`, never
    freed): a server making an I-cell a request grows without bound.
    The shared heap's first step (`k8-threads.md`) frees them.

Order: 3 moved into the shared heap with 2; 2 with §54's heap steps and
to-discuss 16; 4, 6, 8, 9 and 10 with kc's processes.

## 56. One runtime: kayak-rt's and kcrt's unified (the user, 2026-11-24)

Done so far: DONE.md §56.

The plan (`docs/research/one-runtime.md`) is carried out but for step 5's
`Task` trait: kayak-rt's own processes (KFX compiled to Rust, OS threads
or futures on `kayak-sched`) stay apart from `%sched` until kc compiles
itself (`k8-threads.md`, "kc's own compiler"). Left besides:

- A flaky collector test (C535): `what_the_stack_holds_kept_the_rest_freed`
  fails about one run in ten (as before C535), its `moved > 0 &&
  freed_pages > 0` resting on no stale stack word pinning the list's
  pages. Make it hold its list only through the heap, as
  `strings_of_each_length_moved` does (C533).
- UTF-32's memory (C533, measured 2026-11-25; the user's question, "can't
  you use utf8 strings to address the compactness issue?"): kfx compiling
  itself, peak 206 MB (C532) to 296 MB, time the same. Live strings stay
  under 17 MB (about 170k, mostly symbol names; ~8 MB as UTF-8), the live
  heap under ~75 MB; the peak is the collector's sizing over what
  survives (three times what a major collection kept, plus a 32 MB
  nursery), majors 143 to 232 ms. In the programs, not the runtime
  (`string` stays Fixpt's): (1) the reader over the source as `utf8` by
  byte offset (Fixpt's `utf8-ref`, `utf8-next`, which kayak has not
  carried), not a `string` (2 MB of source, 8 MB as UTF-32); (2) the
  emitter's characters straight to bytes, no `string` between (3.2 MB of
  Rust, 13 MB as UTF-32), first measuring whether the output is held at
  once; (3) symbol names as `utf8` last (the checker throughout). And
  apart from the format, the growth policy's factor of three.

## 59a. `abs` and `expt`, asked of Fixpt (C574)

`docs/requests/fixpt-abs-expt.md`: two `int` primitives FX-26 lacks
(Fixpt's Scheme runtime has them; `string->number` is `parse-number`
already). When Fixpt has them and the pin moves: each in
`kayak_heap::num` (`abs` the sign cleared, `expt` by squaring), kayak-rt's
and kcrt's; kc's `abs` of a fixnum in line, `expt` kcrt's (as C573's
bits).

## 58. kc: `#utf8"…"` and bytevector constants (C561)

Done so far: DONE.md §58.

- **kc makes a literal anew each time it is evaluated, where Fixpt makes
  it once** (found 2026-12-12, reopening the survey's C820 verdict): a
  `#u8(…)`, a `#utf8"…"`, a vector `'#(…)` and a quoted list that holds
  any of them are made where met (C622, C625, `kc_datum_made` at each
  evaluation), so the same literal evaluated twice is two objects. A
  program that compares them by identity gets another answer: of a
  procedure returning each literal, `(eq? (f) (f))` is `#t` on Fixpt and
  the engine for all six kinds tried, `#f` on kc for those four (strings
  and plain quoted lists are constants on kc too). Mutation is no
  difference: a literal is frozen, its write refused by the checker on
  each. To do: each made once, a constant of the image as kc's strings
  and plain quoted lists are (made at the image's start, or the first
  time met, then kept: a global cell's or a constant's slot, rooted), and
  a kc-parity program of the identities (`(list (eq? (fb) (fb)) …)`).
  Also an allocation at every evaluation of a literal in a loop.

## 59. kc's database: an open's cost by heads (C563)

Done so far: DONE.md §59.

Left of what a warm sweep waits on: `kc run`'s assembly (`asm-image`, no
query) is made again at each run from the `asm` text (`kc build`'s
objects are kept), though reading the text by index made it about twice
as fast (C567); kernel time under kc's run thread not yet attributed
(`kptr_restrict`).

## 60. What the tree generates, kayak's incremental database's (the user, 2026-11-28)

The user, of the rules kept by hand (run the port after a KFX edit, then
fmt, the identity, regen; C593's and C595's checks failed on one missed):
"build scripts/gen.py now, but file a todo to have Kayak's incremental
database handle this eventually". scripts/gen.py (C596) declares each step,
what it reads and writes, and makes the stale in order, each stamped by a
hash of its files. Eventually: each generated file a query of lib/db.kfx's
database, as kc's passes are (C417), its inputs the files it reads, so that
an edit makes again only what it changes, with early cutoff (a step whose
output is as it was stops there: today a comment's edit runs regen's 95 s
whole), and the order is the queries' own, not a list kept by hand. Then
gen.py's steps are the queries' bodies, and the pre-check asks them.

## 61. kc's derived values by content: a move between files cached (the user, 2026-11-29)

The user: "will a refactoring that moves content from one file to another
but conceptually keeps the same structure and expressions ... end up
causing all downstream content to be recompiled?" Today, yes for the moved
forms: each query is keyed by identity, `(PATH, KEY)` (`form`, `l0-item`,
`asm-item`, `expansion`), and the database cuts off only where a key's
value is as it was; a new key's value equal to an old key's is not seen.
(C415's checker memos are content-addressed, but by the chain of forms
before too, so they miss.) The way, as Bazel, ccache and Nix do it, in a
salsa-like engine: a second layer keyed by content. `l0-item PATH KEY` a
thin query that makes a digest of all the item really depends on (its
datum in relative coordinates, C609; the *resolved* interfaces of the
names it mentions) and asks `l0-of DIGEST`, the costly part, by content;
likewise `expansion` and `asm-item`. For that, no derived value may hold
its file: identities `%form:#n`, not `%form:PATH#KEY`, and link names
(`kcg_x`) a parameter applied at the edge, as places are (C609). A move
that changes what a name resolves to (into a module, another name, an
effect naming the global) is a different digest, rightly. Measure first:
a kc-steps case "a definition moved to a loaded file", what runs; the
database's storage of values by digest (and their collection, C563) is
the larger part of the work.

## 62. Guards against what is no part of a form's meaning (the user, 2026-11-29)

Done so far: DONE.md §62.

The user, after C609 found places leaking into kc's derived values a
second time (C414 and C420 were the first round): "how are we going to
prevent that sort of design mistake going forward?" Then: "file all
these as potential todo's. For now we will just need to sanity check
things periodically." Why the first round did not hold: kc-steps asks
what an edit runs again, never what a change of nothing that matters
runs; and its expected sets were written from what ran, so a leak became
the expected answer (the `42` case expected `checked`, until C609). The
candidates, in order of worth:

1. **An invariance fuzzer** (a metamorphic test): over the corpus
   programs, changes that keep a program's meaning (blank lines and
   comments between forms, whitespace inside one, independent forms
   reordered, a form moved to a loaded file once §61 is done, a file
   renamed), each run incrementally with `--stats --why`, and the bodies
   run checked against what that kind of change may run. The allowed set
   is written once for each kind, with the reason, never blessed from
   what ran. A fixed seed's sample in the full check, more under `--all`.
2. **A check of values** (left of the taint check, C612, DONE.md §62,
   which guards reads): no value outside the edge set holds a file name
   but `%form:…`, or an expansion number below the span.
4. **An adversarial audit, once**: an agent looking for other things
   that are no part of a program's meaning reaching derived values, each
   found a new change for (1): gensym counters, the order of fmap and
   hash iteration, interning ids, the order of memos, the order files
   load in. Not a gate: costly, and its answers vary.

Until then: sanity checks now and then, by hand, with `--stats --why`
on such changes.

## 63. kc toward Fixpt's FX-26: the order of work (the user, 2026-11-30)

Done so far: DONE.md §63.

The user, after a survey (C610: kc and the engine on the pinned Fixpt's
1405 programs; of the 636 the engine runs, kc runs 383 alike, stops at a
`not yet` in 234, refuses 15, answers 4 otherwise, and runs 3 the engine
refuses) and the advice to put the language before the incremental
foundations: "go back to the suggested order". Steps 1 and 2 are done, and
3 and 4 but for what is listed under them. In order:

3. **Modules in kc**, what is left (C613 to C619 did the rest):
   - `same-name-apart` (Fixpt refuses it, kc too: kc-parity counts it
     `not-yet` for its message's words "not yet past (C107)");
   - an `include` of a module that is not one kc flattens (a module
     value's): not yet.
   - Left, not modules': of macros' hygiene, a standard name the program's
     own hides (`macros/toplevel-standard`, `not-yet`), and a global
     defined twice (step 4's, below).
4. **The small forms**, what is left (C620 to C625 did the rest; the
   bloblets' part, the `made-code-*` programs, is step 6a.4): a global
   defined twice, its uses after the second the second's
   (`native/raw-args-across-forms`'s `scale`, `macros/toplevel-redefined`),
   kc keying a form by its name: filed here, after step 5.
5. **K8's processes on threads** (`docs/research/k8-threads.md`, its six
   steps): step 1 (the shared heap, one worker), step 2 (dropped) and step
   3's workers through 3.6 are done. Left: the shared space's collection
   across workers (the doc's 3f: past one worker no collection frees a
   shared page, a shared large object or a buffered slot), the processes
   corpus at 2 and 4 workers under gc-stress's modes (3g), migration (4),
   `par` (5), the shared heap's collection incremental (6).
   (2026-11-30: no `not yet` of kc-parity's 127 is of this step; they
   stop at bloblets (~39), regions (~17), `letfreeze` (10),
   `stay-cellular` (10), a global defined twice (7), and small forms
   (~17: `u32`/`u64` operations, `list->string`, `confirm-length`,
   `read-line`, `read-file`, `read-bytes`, `terminal-raw`,
   `process-status`, `map1`). The user kept this order.)
6. **Regions, bloblets, cellular code and the rest of concurrency** on
   that model: `letregion`, `rlambda`, `rnew`, `letfreeze`, the `up-*`
   forms, `stay-cellular` (`make-bloblet` and blobrefs done, 6a.1 to 6a.3).
   **Bloblets first** (the user, 2026-12-06: kc-parity's 151 `not yet`s
   grouped, bloblets the largest, ~38; K8's steps 4 to 6 wait no
   program):
   - 6a.4 **Code bloblets**: `seal-code`, `native-procedure`,
     `native-code?` (the `made-code-*` programs). kcrt honours the
     convention it declares, at the boundary (C814). Stages A, B and C
     and kc's barrier declared in Fixpt's `before-store` form are done
     (C814, C816, C819). Still: the `check` routine (checking mode); a
     test where the marking skip matters (a store while a cycle marks);
     `barrier.fx` and `modules/barrier-read.fx` read Fixpt's own second
     convention's shape (its `gens` table), known (kayak-checks' cells
     `KNOWN`).
     - Debt (C816): a failure or abort inside a callback (`foreign`'s
       kc closure) goes to a prompt outside the native frames, past
       kcrt's and kayak-jit's Rust frames, the state still lent. A
       barrier prompt at `kcrt_call_closure` that turns it into the
       routine's refusal, then the trap word.
     - D. `code-always-runs` for kc's own closures: field 2 a stub from
       the native convention into their kc code (`stubs.fx`, after
       `stay-cellular`).
     - Debt: sealed code never freed (Fixpt marks and sweeps its area).
   - **Lowering parametric over a convention** (the user, 2026-12-12):
     each runtime supplies the convention it expects, as data, and the
     code generators are parametric over it. kc's own convention (C451)
     is written only as code in `kc/x64.kfx`: first write it as a
     declaration in `define-convention`'s clauses, then have the emitter's
     entry, stack check, fuel and state register read it; C814's boundary
     stubs likewise.
   - Found on the way, the engine's (`kayak-fx26`), not kc's: a
     `bloblet-byte` past the suffix answers 0, and a `bloblet-set-byte!`
     of a value past 255 takes it, where the pinned Fixpt fails (`bloblet
     byte: out of range`, `not a byte`; `tests/kc/bloblets/byte-range.fx`,
     `not-a-byte.fx`). kc-parity reads the engine, so these are not in it.
7. **The incremental speedups**, the language whole (`checked` a query a
   form done, C708 to C714, the default since C739): the database's
   durability shortcut, `asm` and the link by parts, §61's
   content-addressed layer.

## 65. Fixpt's mappings and keys, past identity (C634)

Done so far: DONE.md §65.

The pin moved to Fixpt 3d3fb596 (the user, 2026-12-01: "Update fixpt
from github main"). C634 carried what kept the engine's answers: `eqtable`
renamed `mapping`, `(mapping k v r)`, a lookup a read; `(identity-of T)`
for keys compared by identity (a ref, array, i-cell or pair at a region
not frozen), its region written; `flush`. The engine's checker refuses the
rest, counted so (`run-fixpt-programs`, 102), and kc has none of it:
- **Keys by value and by structure** (Fixpt's 9a5d6a07, 1ec0cf35,
  fb40aadf, 39279b74): `identity-of` of an atom, a string, frozen data, a
  product, a sum, a datatype; its description (`keys.rs`'s `Desc`), the
  runtime's hash and comparison by it, a mapping's dense entries and its
  index, the key's plan compiled once. `regions/identity-of-two-regions.fx`,
  `regions/mapping-read-only.fx`, `run/eqtable-keys.fx`,
  `native/eqtable-keys.fx`.
- **`#:identity-via-rep`** (ee0d086f): a generative type compared as its
  representation, `%keys-t` in a module's type. C634 took only the rule
  that no module item defines a `%keys-` name.
- **`equal?`, `eqv?`, `eqv-by?`** (0d0d8e5b, 7e2b0c4b, 799d0ed5).
- **`mapping-update!`, `mapping-lookup`, `mapping-clear!`, walks, ordered
  mappings** (6e9869aa, 0ba9b30d, 4fbd1a81): generative types 24 to 26
  (kfx/reps.kfx lists them, the checker has them not), the absent word
  (`Value::ABSENT`, kayak-layout's copy has it), `fx26:mappings.fx`.
- **Syntax types for literals, named syntax types, narrowing** (12b50915,
  106dabae, 70ea8611): the expander's, ported whole by `macros-port.py`;
  whatever of it the checker or kc lacks shows in their counts. A float
  in a macro's use the macros bridge takes not (`fx26/macros-bridge.kfx`,
  `bridge-unsupported`): KFX has no `string->f64` yet. kc-expanded's
  `FLOAT`, `macros/leaf-kinds.fx` and `match-quasi.fx`.
- **Fixpt's compiler inlining a module's members** (24e6baa1, 3c5d5a89):
  `fx26/cg.kfx`'s port has it not; an optimization, no answer changes.
- **KFX**: a mapping keyed by pairs still waits (C194, §36); KFX's
  mapping keys by value only an `int`, `i64`, `bool` or `char` (C756),
  every other key by identity (§74).
- **Since the pin moved to Fixpt b7396c3a (C650)**, refused by the engine's
  checker (108) and by kc, or not carried:
  - **`|…|` symbols and raw strings** (33b3eb34, 4f96367a, 7dc8d09e):
    kayak's reader (`kfx/read.kfx`) reads neither a symbol between bars
    nor `#r"…"`, `#utf8r"…"`. `run/written-atoms.fx`, `run/raw-strings.fx`.
  - **`equal?` by the operands' types, of a quoted symbol** (d7827d3d,
    155c8862), `eqv?`'s witness's plan (b5226f6e): with `equal?` above.
    `run/equal-kinds.fx`, `run/string-symbol.fx`; `run/equal-symbol.fx`
    needs `gensym` too.
  - **`(string->symbol "lit")` compiled as the quote** (07b3b623): an
    optimization of Fixpt's compiler, not in `fx26/cg.kfx`'s port.
  - **A module file's members inlined into another, and a member that
    reads a field** (a8bf94fe, 3e5a1c35): with the inlining above.
    `module-files/import-members.fx` (its `hide` in a module file).
  - **A table's hash, 32 bits, its index slot keeping it** (7f216a08,
    bd090a49): the runtime of keys by value above.
  - **What a heap dump keeps** (451fa7ca): kayak makes no dump.
- **Since the pin moved to Fixpt 4372677 (C656)**, not carried:
  - **`eqv?` run as its witness says** (ad3fd59d): with `equal?` by the
    operands' types above; kc and the engine have no `eqv?` yet
    (`run/eqv.fx`, `run/eqv-kinds.fx`). Nor the runtime's key comparison
    a word at a time (`eqtable.rs`): the runtime of keys by value above.
- **Placed data, what is left** (carried C764 to C784, DONE.md §65). Not
  yet: mutable data placed by its region constant
  beyond kc's `@q` (C771: `new`, `make-array`, `make-mapping`,
  `mapping-set!` at a constant of the emitter's `placed-regions`; the
  engine's `@c`/`@g` and the scheduler's `@sched` not, unmeasured; kc's
  own compiled programs not), a space collected apart (C773: a minor
  collection evacuates what a placed object holds to its space, `@q` 86%
  within itself; the crossings census by space, `KAYAK_GC_STATS`), a
  a place closed as a cycle marks (C778: retired, its pages left to the
  collector, since the cycle's mark stack and the barrier's log may hold
  its objects; the user's idea: a mark stack for each place, dropped
  whole as the place closes; not urgent), the copy's order (C776: `cdr`, `moon`, `dfs`, `payload` as build options,
  Cheney's kept; `cdr` -2% on kc, lists' walks 3.4x faster with any; to
  measure again as kc's data changes), a space's holes filled by a
  minor's copies (C775 compacts a space by
  majors, copied within it, and a cycle's candidates; a cycle leaves a
  churning space 35% live, a stop-the-world major 97%),
  `kc serve` keeping ~12 M words more each build (C774: 30 edited builds
  held 360 M words; with evacuation or without), the barrier's young
  holders (C772: 173,000 of a cold build's 233,000 distinct noted slots are
  in young objects, mostly grown tables, looked up and skipped by each
  minor; a cheap test at the store, a young page's bit or a young large
  object's range, would drop them), the roots' targets placed (C772:
  ~60,000 slots, lists and strings kc's tables keep), `run/constant-place.fx` (a global named `frozen`, a keyword KFX does not
  let a definition take). Measured in kc (C766): placing every node made a
  cold build's minors 9% slower (a dead placed node keeps its young fields
  alive); placed only where read from disk.
- **Since the pin moved to Fixpt 81b50638 (C763)**, left:
  - **A region constant's place** (b3d189d8), carried (C764, C765, C782).
    Not done in Fixpt: declared constants (our question 4); a never-ended
    reap per constant (the user: "heap dumping is probably more
    important"). For kayak, of the space per constant (C765): its own
    remembered set (a store into it is the barrier's as any old
    object's).
  - **KFX's `form-keyword?` behind Fixpt's `top.rs` `KEYWORDS`** (found
    in C763): 51 of Fixpt's keywords missing (`placing-in`, `place-of`,
    `letregion`, `letfreeze`, `typecase`, `spawn`, `tupleof`, …). Fixpt
    parses a keyword as its form even where a program binds the name, so
    KFX accepts programs Fixpt refuses (KFX ⊂ FX-26): C763's fixpoint
    failed on KFX's own local `place-of`. `top.rs` has no stamp, so drift
    does not see it; bring the list level and stamp it.
- **Since the pin moved to Fixpt 5a102d2d (C762)**, not carried:
  - **Mapping files and stores** (9cbeafae, e9a22721, dcef97ad, 62601054):
    `mapping->file`, `mmap-mapping-file`, `mmap-mapping-store`,
    `mapping-store-add!`, `-merge!`, `-commit!` (optimistic transactions);
    the kind `mapped-table` has no maker in kayak. Perhaps a form for
    the db's on-disk tables, read in place, a value decoded when found.
  - **Sockets** (e99906f1, 49c24454): `listen-local`, `connect-local`,
    `accept`, `socket-read`, `-read-exactly`, `-write`, closes,
    `sockets-reclaim!`, the effect `(io socket)`, io_uring or poll; the
    scheduler's ops 59-61 and its 21st slot (kayak-heap's `sched.rs`
    has 20). For `kc serve` over a socket, later.
- **Since the pin moved to Fixpt 91d966cc (C681)**, not carried:
  - **Fingerprints** (81f77cc4; our request's item 3): `bytes-fingerprint`,
    `utf8-fingerprint`, `string-fingerprint`, FNV-1a 64 as kc's files
    have it; the table hash of a key specified (unchanged). With TODO
    §69: kc's `fnv-string` and `db-fnv-chars` could be these, the same
    numbers; XXH3-64 only if Fixpt moves.
  - **Views of bytes** (Fixpt's `bytesof`; `docs/research/data-bytes.md`
    step 1), in KFX since C682 and on cells tier 1 since C703. Not yet:
    the engine's (`run/byte-ints.fx`, `native/byte-int-edges.fx`: "the
    engine: nothing is named bytes-u32-ref"); `bytes-as-utf8` (a `utf8`
    view); `strof` (string views, `run/views.fx`).
  - **Data as bytes** (b8a6074b, 91d966cc; item 5): `(data->bytes T x)`,
    `(bytes->data T b)`, `gensym?`, in KFX since C684 and kc's database's
    values since C686: Fixpt's `run/data-bytes.fx` still refused by both
    the engine and kc (the engine's and tier 1's forms not yet).
  - **`mmap-file`** (5f014d1a), carried (C689). Not yet: kc's back end (no
    file I/O for a program, as below); `bytes-as-utf8`.
- **Since the pin moved to Fixpt 405e0505 (C673)**, not carried:
  - **kayak's fast-data request** (`docs/requests/fixpt-fast-data.md`),
    carried (C674, and views C682), but kc's native back end: no file I/O
    for a program (`read-file`, `write-file`, `append-file`,
    `rename-file`, `delete-file`, `make-directory`), and of bytevectors
    only `bytevector-u8-ref` (C529): the multi-byte ones with the rest.
  - **`make-pinned-bytevector`** (74ab64ff): a bytevector that never
    moves, its run of chunks marked in place (`run/pinned-bytevector.fx`);
    `map-file`'s bytes are such a run.
  - **A flat array's integer element by its layout** (a19b587d): the
    checker's `note_flat_at` (tier 1 runs `prim4imm` and the two
    primitives Fixpt's compiler gives, C673; kayak's checkers and kc's
    back end do not give them). kc and the engine refuse
    `native/flat-int-layouts.fx` (`native/flat-ints.fx` alike since the
    flat layouts, C748).
  - **Heist's surprises 43 and 50** (064f9817): `modules/side-text-paths.fx`
    and `modules/effect-through-parameter.fx`, of module parameters
    (`load-moduleof`), refused by both as 16 of kayak's 20 such programs;
    30, `procedural/for-syntax-load-macro.fx`, is C525's phase-1 load of
    `../…` (§54), kc's failure a panic. Fixpt's `proj_args` and
    `d_as_kind` are its Rust checker's; kayak's checker is its own.

- **Since the pin moved to Fixpt c4c848d (C817)**, Fixpt's `TODO.md`
  §341: kernel words bindable, modules giving kernel words, macros and
  trailmarks. Carried in the engine: the expander's new steps around a form
  (the driver's port of `parser-top.fx`: `given-for!`, `kernel-heads-written`,
  `%app` as `((begin f) …)`, the shaper given the loaded files), a kernel
  word heading a list its form even where bound. Not yet:
  - **KFX's checker and parser**: a local or global named as a kernel word
    and called (`tests/kfx-stricter/keyword-call.kfx`,
    `race-of-a-procedure.kfx`, `spawn-monitored-of-a-procedure.kfx`); `with`
    of a module expression (`modules/with-expression.fx`); KFX refuses them,
    and an `else` clause under a bound `else` as Fixpt does.
  - **The engine**: a `with` of a module that gives a kernel word heading a
    list (`with-gives-words`, `with-kernel-word`, `with-gives-param`), a
    top-level module's macros (`module-gives-macros`, `module-gives-marks`,
    `%module-syntax` dropped at the driver's output), a module file's
    items' kernel words where the file has no macros of its own
    (`parser-top.fx`'s `words-headed`, files the engine does not own-expand).
  - **kc's expansion of a form alone**: it is given no loaded file, so a
    `with` of a module of no shape known whose body may read a name it gives
    is refused as not yet (`with-gives-marks`); a macro named as a kernel
    word too (whether an earlier macro's template writes the word needs
    every macro; `module-macro-writes-if`). Both want kc to give a form the
    shapes of what it loads, and the macros whose templates write a word.
  - **An `include`'s `#:relied`** dropped at the driver's output: held to
    the module's type as a `with`'s is (`relied-wrong`), in each place a
    module's `include` is read.
  - Driver debt: `drive-written` shapes a module file's items always, where
    Fixpt's `own-expanded` shapes them only where the file opens a module.

## 66. KFX's procedures with precise global reads, so checks may cross into processes again (the user, 2026-12-02)

Since Fixpt's 89c267c0 (C650) a procedure crosses into a process only if
each global it reads holds what may cross, and one that reads any global,
`@globals`, never. KFX's sources declare `(define-effect kfx (maxeff (read
@globals) spin))` everywhere, so no KFX procedure may cross: the live
REPL's checks, workers since C111, run in its one loop now (a long check
stops the machine's slices), and staging's under `attempt`. The checker
defines no mutable global (none in `kfx/base` to `kfx/check-defs`), so
with precise effects its procedures would cross.

FX-26 has every piece (no new research): the atom `(read (globals g …))`;
`define*`, whose type takes the reads its body is found to have (C179; the
checker finds them for every body, to check them against what is
declared); and transmissibility judged by recursing into each global a
procedure reads (89c267c0). The design:
1. **In the types, not beside them.** Fixpt judges a procedure by its
   type, so the checker may not use the reads it found while the declared
   type says `@globals`: that would accept a spawn Fixpt refuses (KFX ⊂
   FX-26). The precision is the sources'.
2. **`kfx` without `@globals`**: `(maxeff spin)`, and each definition whose
   effect named it a `define*` (a `define-rec` group's members alike,
   module members too), so that the checker writes its reads in. By a
   script, mechanically; what a hand-written effect names, kept.
3. **Measured**: the checker's own time and kfx's self-compile, the types
   longer by the globals they name (`absorbed` keeps them in order).
4. **Then the REPL's checks back on worker processes** (C111's `worked`,
   its refusal a monitored failure), the front still the program's own
   computation: its state is the REPL's mutable globals (`m-entries` and
   eleven more) and it does terminal I/O.

## 67. A `begin-for-syntax`'s loads read from its file's directory (C525's gap, the user's question, 2026-12-04)

Fixpt's 6851f807 (pinned since C525) reads a load in a `begin-for-syntax`
relative to the directory of the file the form is in. kayak's engine and
kc read it from their own directory instead: the engine refuses
("`begin-for-syntax`: cannot read ../module-files/…"), and kc panics
(kc-driver's `phase1-image` → `kc-load-file!` → `spliced`: a failed read
is a `fail`, not a refusal). Programs: `procedural/for-syntax-load.fx`
(since C525) and `procedural/for-syntax-load-macro.fx` (C673), both
refused by both in `tests/kc/parity.txt`, and both in `kc-expanded.py`'s
KNOWN (`PHASE1_DIR`). Until C673 this was only a sentence in §54.
- kc: give the phase-1 program (`%phase1-NAME.fx`) the directory of the
  file its forms came from, so that its loads resolve there; and make a
  read that fails while it loads a refusal, said, not a panic.
- The engine (fx26/main.kfx's phase 1): the same directory.
- Done when both programs run in both (13 and 1, as in Fixpt), leave
  KNOWN, and parity is re-blessed.

## 68. A memoized kayak-checks lets the prune drop answers it never stamped (C673)

check.sh's kayak-checks is a memo job (`scripts/memo.py`): when its inputs
are unchanged it is skipped and its `target/fixpt-answers-used` put back,
and the check's last step prunes (`fx26-tests.py --prune`) this machine's
keys at other pins and every answer left with none. After a pin move, a
check that runs kayak-checks (stamping the answers at the new pin in the
snapshot's copy) and then fails brings nothing back; the next check, its
inputs unchanged, skips kayak-checks, so no answer in the tree is
stamped at the new pin, and the prune drops every one held only at the
old pin. C673's commit lost 5131 so; restored from C672 and stamped by a
`--all` check, which runs every job.
- Fix: key kayak-checks' memo by the answers' stamps too (or by whether
  the tree's answers hold this machine's key at FIXPT_REV), or have the
  prune drop nothing a memo put back unless its key is at the pin; or
  bring the answers back from a check that fails after kayak-checks ran.
- Meanwhile: after a pin move, check with `--all` before committing.

## 69. XXH3-64 for hashing and fingerprinting (the user, 2026-12-04)

The user: "File a Todo to look into XXH3-64 for hashing/fingerprinting".
Today every hash and fingerprint is FNV-1a 64, a character at a time:
lib/db.kfx's (`db-fnv-chars`, `db-fnv-text`, `fnv-string`: each value's
fingerprint, each key's in the `ktab`, C670), kayak-heap's string and
symbol hashes (`text.rs`, Fixpt's `symbol_hash_of`, which tables' bucket
order follows), the shard format's. XXH3-64 reads 8 to 64 bytes a step
(SIMD where there is any), so long text costs a fraction: the db's
values are 2.48 MB of a plain-1000 shard. To look into:
- **Measure first**: an edit's time in FNV (perf on plain 1000: the
  values' fingerprints at save, the keys' at lookup); `fnv` against
  XXH3-64 in kayak-rt on the same strings (short keys, long values).
- **Where it may go**: the db's fingerprints (a format version: kayak-db
  9 may carry it, its records binary); the `ktab`'s key hash (in memory
  only, free to change); not the symbol and string hashes Fixpt's
  tables share (`symbol-name-hash`, bucket order), unless Fixpt moves.
- **Fixpt first**: a KFX primitive for it is Fixpt's to add first
  (`docs/requests/fixpt-fast-data.md` item 3, `bytes-fingerprint`,
  offered FNV-1a 64, XXH3-64 or SipHash-1-3: the algorithm Fixpt picks is
  the one kc's files should use, so that a fingerprint means the same on
  both sides). Until then kayak-rt may use it beneath an existing
  operation only where nothing on disk or shared with Fixpt depends on
  the numbers.
- **The code**: the `xxhash-rust` crate (its `xxh3` feature, no
  `unsafe` in kayak's own code) or a port of the reference; a
  dependency to weigh against kayak's few.

## 70. Where KFX's Rust should use `kayak_rt::quoted!` (the user, 2026-12-04)

The user: "file a Todo to survey KFX for places where we should leverage
the new `kayak_rt::quoted!` form". C677 lays a quoted list out as
statics where kfx writes a quote whose atoms a static can be. To survey:
- **Quotes it does not take yet**: a list with a bignum, a float, `#u`,
  a vector, bytes or `utf8` in it (`qs-static?` refuses the whole list):
  `quoted!` could take each (a static bignum's and flonum's object, as
  `str_lit!`'s; Fixpt's vectors' and bytevectors' layouts).
- **Quasiquote**: `put-quasi` `cons`es every pair, the constant parts
  too; a template's constant tail and its constant sublists could be
  `quoted!` statics, the unquoted parts consed onto them.
- **Data built at run time that is constant**: KFX code that builds a
  constant list with `list`/`cons` of literals (tables of names: kfx's
  `not-yet-names`, the checker's standard names, kc's query names,
  `macro-heads`), each built at a global's initialization or, in a
  procedure, at each call; as quotes, statics. Typed lists
  (`(listof string acyclic)`) as well as `datum`: what a static typed
  list needs (its elements' words as `Trace` stores them).
- **kc's own data**: keys made as `sexp`s of literals (`key3`'s
  `(sym "global-in" "" 0)`), the asm templates; whether a constant
  `sexp` could be one too.
- **Measure**: allocation per edit (C671's census: 7.2 M), what of it is
  such constants.

## 71. KFX code that hand-writes what a primitive would do (the user's question, 2026-12-04)

The user, after C678's `char-in?`: "Are there other cases like `char-in?`
where we added extra work into the KFX code path rather than extend KFX
itself?" A survey (read-only, by grep and reading; not measured), its
findings to check each before acting:
- **KFX has the primitive; the code does not use it** (edits alone):
  `kc/front.kfx` `kc-search` (a `substring` at each position: use
  `string-search`); the `char-from` copies (`lib/query.kfx`,
  `kfx/incr-check.kfx`, `kc/asm.kfx`) and `colons-at` (`kfx/check.kfx`);
  `kfx/read.kfx`'s `has-char?`/`only-of?` (a list of the allowed
  characters: `char-in?`) and `token-atom` (each atom made a list);
  `has-suffix?` (both strings reversed through lists) and
  `written-binder` (`kfx/check.kfx`); `concat-strings` (`emit.kfx`) and
  `db-words-joined` (`lib/db.kfx`), right-nested `string-append`s
  (`string-list-append`).
  kfx runs on tier 1 (the self-hosting check): its own sources may use
  only what tier 1 has. Tier 1 has `string-search` since C679 (C677's
  emitter used it and the check's self-hosting failed); `colons-at`'s
  comment that it has not is stale.
- **No FX-26 procedure; kayak-rt could** (a KFX extension, a type line,
  a runtime fn, a tier-1 entry): a string's prefix (`has-prefix?`, ~475
  uses, every fact the checker searches; `db-prefix?`); FNV onto a
  running hash (`fnv-string`, `db-fnv-chars`: the numbers kept on disk,
  so the same numbers; TODO §69); a decimal's digits at an index and
  where they end (`sc-digits`, `number-from`, `digits-at`; kayak-db 9
  drops the db's).
- **FX-26 has it, KFX does not declare it**: `parse-nat` (the
  whole-string digit parsers: `digits-value`, `digits-number`,
  `digits-of`, `digits`, `digits-int`).
- **Small**: hex writers (four copies), splits through character lists
  (`before-last`/`after-last`, `before-dots`, `split-at-char`,
  `words-split`), `split-words-check` running the reader to split at
  spaces.
- `kfx/base.kfx`'s comment that indexing a string counts from its start
  is stale since C533 (strings are UTF-32).

## 72. kayak-db 10's costs left: a node's key parsed, the comment step's load (C686)

Done so far: DONE.md §72.

kayak-db 10 (C686) made kc's edits faster (plain 1000: body 321 → 259 ms,
fix-forward 310 → 271, against C684's kayak-db 9, the same sequence), but
the comment step's load is ~10 ms slower (133 → 145 ms), and these stay:
- **A node's key parsed from text, where it still is.** Since C693 a lazy
  node's key is not parsed as it is loaded (`lazy-node!` takes its text
  from `db-id`; `node-key` parses it when asked). Still parsed: a whole
  shard read (`recs-noted!`, not lazily) makes stub nodes and parses each
  key (`rec-key`, `key-of-text`, the scanner `sc-parts`); the other
  groups' keys a segment reads (`seg-foreign`); `node-key` of a node in
  place, at each ask; and `db-id` makes each key's text to look it up.
  Keys as data bytes (`data->bytes` of the key's `sexp`), or compared as
  text and parsed only when needed.
- **The comment step's load**: 1000 forms' fingerprints one by one, the
  last fingerprints read (`checks`), `fresh` 1000 entries, and more
  collected (~40% of either step is the collector).
- **Fixpt's numbering of parts by structure** costs ~200 ns a part
  (`fxdata::number`: a 289,054-part value 55 ms): kc writes none so large
  since C686, but a value of many parts pays it; a cheaper numbering
  giving the same bytes (Fixpt's `data.rs` hashes too) is open.

## 73. Frozen bytes shareable in KFX (C697)

A KFX procedure whose effect a process may have may be held on another
thread, so it may hold only what Rust can share (C102); `(bytesof const)`
is not, as kayak-rt has one type, `BytesAt` (cells), for bytes written and
frozen alike. Frozen bytes are never written, so FX-26 lets any procedure
hold them. C697 gave the check its stubs' segments as a value of a type
parameter, `ctx`, passed to the fetch, not held by it. The fix: a type of
frozen bytes of their own in kayak-rt (a view, `Send + Sync`), the
emitter writing it for `(bytesof const)`, and `sync-type?` (check-exprs.kfx)
taking it as shared.

## 74. Value-keyed mappings in KFX (the user, 2026-12-04)

Done so far: DONE.md §74.

The user, of C696's AVL index of the check's memos: "should we consider
extending KFX with FX26's primitive `mapping` structure, and transpile
each mapping to a native Rust hashmap or similar?"; then "File a todo".
FX-26 has them already (Fixpt's fx26.md, "Mappings"; in the pin): `(mapping
k v r)` made with `(identity-of T)`, keys compared by value (atoms), by
contents (strings), by structure (frozen data), or by identity (mutable
objects); `mapping-lookup` allocating nothing in a `tagcase`, a lookup a
read (so in an `attempt`). KFX has the mapping in the heap, keyed by
identity or by the value of an `int`, `i64`, `bool` or `char` (C755,
C756). Left:
- **`string` keys** (compared by contents); `mapping-lookup`,
  `mapping-update!`, `mapping-clear!`, walks. Frozen data's keys, by their
  description (Fixpt's `keys.rs`), after.
- **Where it would pay, not yet moved**: lib/db.kfx's persistent trees
  `imap` and `kmap` (each put copies a path); the two local `pmap` sets
  (`deps-set`, `kept-texts`); the check's memo index (C696's `mindex`,
  made once a check and only read: a mapping in a region the check masks);
  the checker's `fmap`s, but only where no older version is kept (the
  reads' fingerprints are carried form to form). Where a walk's order is
  seen (the save writes nodes by place), ordered mappings or walks (§65's
  last item) too.
- **Measure** each of those maps before and after.
- **The engine's table** (`fx26/vprims.kfx`, C220) compares and hashes a
  key by its word, so two `int` keys alike but each a bignum made apart
  are two keys there (kayak-rt's compares them by value):
  `eqtables.kfx` keys fixnums alone till it does.

## 75. A one-form edit's rebuild: the roadmap (the user, 2026-12-05)

Done so far: DONE.md §75.

docs/planning/kc-rebuild-roadmap.html, with diagrams; one profile of a body
edit of kc-bench's plain 1000 at C698: ~154 ms in kc, of which the load 12,
the check 46 (the primitive scope 16, the memos' replay 9, the reads' keys
9, the rest 12), `objects` 36, assembly and the other queries 54, the save
6; collection ~40 spread through all. (C1, C5 for a plain program, B1 and
most of the spines are done: DONE.md §75.)
- **C5, beyond a plain program**: the forms' check (the default since
  C739, docs/research/check-per-form.md) checks a form alone only in a
  plain program (`pplain`: no module, no imports, no name defined twice;
  `pforms`: none `%later`); any other program is checked whole. Left, the
  design's stage 4: modules as forms of their own, a KFX-language file's
  restrictions a form at a time (`restrict` asks every fact now),
  expansions. And its cold build, three times the whole check's at C739
  (each form's scope its own: interfaces parsed again), cheaper since
  C742 (1000 procedures, queries 1570 → 845 ms) but not yet the whole
  check's.
- **L1, its bench step**: kc-bench given a step that puts a form in (or
  takes one out) mid-file (its `add` step appends a definition), so that
  C735's path is measured at every check. **L2. Modules** on that path
  (unmeasured; M–L). **L3. Macros** on it: a macro's users made again
  when it changes, nothing else (unmeasured, maybe large; L; measure
  macros-300 first).
- **Spines, left** (docs/research/spines.md):
  - S0's rest: the bytes a save writes (said since C723, shown by
    kc-bench) recorded in bench/kc.tsv; a test that a body edit at 5000
    writes no more than at 1000 but a constant.
  - S3's rest: `fplaces` (a program not plain) and `text` as spines, so
    that a save writes the chunk edited.
  - S4's rest: `kc-get-all`'s callers that read every key (`asm`'s
    `asm-item` and `l0-item`, `rust-item`), per chunk where on an edit's
    path.
- M1. Collection falls with the rest (C1 alone ~8 ms of it); M2, a
  `tenured` place, deferred by the user. E1 (§74) a better base for C5's
  and L1's indexes, not needed first; E2 (§73) not on this path.

- **Found (C819): bodies beyond the need on `plain`'s edits.** kc-bench's
  `plain` 100 and 1000, the `error`, `undo`, `error2` and `fix-forward`
  edits: `checked` run twice, `ffiles` and `interface` too where the edit
  needs them not (18 bodies at `error` where it was 1). Recorded so in
  bench/kc.tsv at every check since C761's (`bb47a4187`); the rows before
  it (C669's, `b9322cf86`) say none, and none were recorded between. Not
  `modules`, `macros` nor `variadic`. To find: which commit of C670-C761,
  and what the second `checked` reads.

## 76. The models' checking: traces kept, and exhaustive (low priority; the user, 2026-12-05)

The user, of Quint giving no trace in our script: "File a low priority
todo for me to fix our quint setup". `quint run` gives a failing trace
(and its seed; `--out-itf` as JSON), but scripts/models.py says only
pass or fail; and it samples, so "no violation" is of the runs it took
(C718: `sound` found wanting at 100,000 samples, its parts not at 30,000).
- **scripts/models.py**: on a failure, the seed said and the trace kept
  (`--out-itf` under target/), so that a finding is read, not re-run.
- **Exhaustive** (`quint verify`, Apalache): it wants a Java of 17 or
  more, which this machine has not; with one, the `push` and `marks`
  instances checked at small bounds, beside the simulator.

## 77. The check split: a cheap speculative stage, and the full check that confirms it (to consider; the user, 2026-12-06)

The user, of C732's finding (under `--marks`, the drain ran a form's item
before `checked` refused: a later stage relying on an earlier's
invariant): "One could try to break the earlier check stage into two: a
cheap speculative one that downstream stage continues to depend upon,
and the full check itself that confirms the speculation. Maybe we do (3)
but add this split as a todo to consider?" ((3): the drain makes current
only what a request reaches, the pipeline's order kept.)
- **The cheap stage**, a query a form: what the lowering (`l0`) and the
  code after it assume of the program, each name it calls defined, the
  forms the shapes `l0` takes. Read by the items as any input is, so the
  precondition is a dependency the database sees (not C415's whole
  check, which a refusal then a fix would make every item's change).
- **The full check** confirms it; the build links nothing until it has.
- **What it buys**: the stages' invariant recorded, not assumed; code
  made while the full check runs (K8's parallelism).
- **To weigh**: two stages kept in agreement; a speculation wrong, its
  code made and dropped.

## 78. Lists built backwards and reversed (the user, 2026-12-09)

The accumulate-then-`reverse` way of building a list (a loop's results
consed onto an accumulator, the list reversed at the end), used to keep a
recursion from overflowing the stack, makes every list twice: the first
copy garbage as soon as the reverse is done. Found in `lib/db.kfx`'s
`db-execute` (C786): a run's dependencies `reverse`d into its node, three
times over, each a list's copy the next minor collection then had to
deal with.
- **Survey**: how many times `reverse` (and `reverse-onto`, `rev-onto`,
  `rev->string` and the like) is used, in `kfx/`, `kc/`, `lib/`, `fx26/`,
  `cells/` (a first count: 401 calls of `reverse` alone); which build a
  list only to reverse it, which reverse for a reason of their own; their
  cost where it is measured (kc-bench, the survivors' census, C692).
- **Then how to avoid them**: building in order where the stack allows
  (a list made forward by a self tail call KFX writes as a loop with a
  tail pointer: destination-passing, "tail recursion modulo cons", which
  Rust could write safely through the list's cell); a primitive that
  builds a list in order (`list-from` of a generator, `map` already in
  order); or keeping the reversed list where its order does not matter.
  Which of these KFX/FX-26 has, or would need (Fixpt first for language,
  a prototype first: `prototype-before-fixpt-request`).

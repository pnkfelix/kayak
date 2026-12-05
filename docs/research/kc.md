# kc: kayak's compiler, from scratch, incremental, of two languages

Status: the plan, 2026-11-12, the user's direction the same day. It
supersedes the ordering of `fx26-macros.md` (whose measurements, and its
reading of Fixpt's macros, stand) and builds on
`compilation-service.md` (its engine and service, the user's answers
there: the engine in KFX, the graph persisted).

## 1. The user's direction

- "think harder about making this as incremental as possible. I want the
  system to eg store the dynamic dependence graph, salsa style."
- "think of Kayak as being a compilation service rather than a batch
  compiler. It's quite fitting given that it's meant to be transpiling to
  async Rust."
- "part of me thinks you should plan to start from scratch, maybe in the
  style of Abdulaziz Ghuloum's micro pass compiler tutorial."
- "your new compiler should start off treating both FX26 and KFX as its
  source languages. And it should handle transpiling KFX to async Rust as
  one backend, and then also compile both FX26 and KFX to whatever other
  backends you choose to make (obviously one native one with our own
  async and parallel runtime and incremental GC, that's part of the whole
  point; but we might want to also have a wasm backend, maybe)."
- Earlier the same day: Twobit-style optimizations, which one source makes
  practical (Fixpt's two kept them out).

## 2. What kc is

One compiler, written in KFX (so the single source still runs on Fixpt as
FX-26, and both of kayak's builds compile it), whose:
- **sources** are FX-26 and KFX, one front end: KFX is FX-26 with the
  restrictions that give it a Rust meaning, a mode of the same checker,
  not a second front end;
- **back ends** are: async Rust, of KFX (what `kfx` does today); native
  code, of both, on kayak's own runtime (async, parallel, incremental
  GC: track B of `fx26-macros.md`, now grown with kc rather than after
  it); and later, perhaps, wasm;
- **passes** are many and small (nanopass: Sarkar, Waddell and Dybvig;
  Ghuloum's tutorial grows a compiler that way), each a function from one
  small language to the next, each run per definition as a **query** on
  the engine (`compilation-service.md`), its reads recorded, its graph
  persisted; Twobit's analyses and rewrites are passes among them;
- **service** is the long-running form: `kayak serve` holds the database;
  the command lines are its clients, or run it in process for one
  request.

## 3. Grown Ghuloum's way

Each step is a working compiler for a larger language, tested end to end
before the next: programs of that language compiled by each back end that
takes them, run, and their answers compared with Fixpt's (the corpus and
its kept answers, `tests/fixpt-answers`), the set of programs that pass
only growing. Ghuloum's order, adapted:

1. integers; 2. immediates (booleans, characters, unit, the empty list);
3. unary primitives; 4. binary primitives; 5. `let`; 6. `if` and the
derived conditionals; 7. pairs and the heap (allocation first, no
collection, as Ghuloum's; the collector when programs need it);
8. procedures; 9. closures; 10. tail calls; 11. strings, vectors,
symbols; 12. assignment (`ref`, `set`); 13. modules; 14. the effects that
need the runtime (regions, prompts and continuations, processes);
15. macros (the expander, `fx26-macros.md` stages 1-5, as passes); and
FX-26's remainder, until kc takes the corpus.

From step 1 the front end is the checker (types are what the Rust back
end is written from, and what KFX is told apart by), and every pass a
query. The native back end's runtime grows with it: step 1's is a
function that prints a value.

## 4. What is kept, what is retired

- **Kept**: the reader; kfx's checker (`kfx/check*.kfx`), wrapped as the
  front end's passes, converging on Fixpt's as it has been; the corpus,
  Fixpt's answers, the comparisons; `lib/query.kfx`, grown into the
  engine; the lang items (`lang/items.sexp`), the vocabulary kc's runtime
  and back ends share; Coopt's runtime crates (kayak-sched, kayak-runner)
  under the native runtime.
- **Retired once kc covers what each does**: `kfx`'s emitter
  (`kfx/emit*.kfx`), when kc's Rust back end makes the compiler's own Rust
  and the fixpoint check moves to it; `fx26/cg*.kfx`, its register code
  and listings, and the cellular machine (`cells/`), when kc's native
  back end takes the corpus; the IR engine (`fx26/v*`).
- **Parity**: with Fixpt's answers, not its listings: kc's code is its
  own. The listing checks stay with what they check until it is retired.

## 5. Choices made here, to revisit

- **Native code, first form**: x86-64 assembly text, assembled and linked
  with the system's `cc` against a small runtime crate (Ghuloum's way):
  readable and easy to check. kayak's own encoder (`kfx/regs-isa.kfx`'s
  encodings) when the service compiles in memory.
- **Where it lives**: `kc/`, a unit of its own (`kc/kc.unit`), beside
  `kfx/` and `fx26/`; its tests in `tests/kc/`.
- **First step's harness**: a program compiled by kc, run, its printed
  value compared with Fixpt's for the corpus programs in the language so
  far (`scripts/kc-corpus.py`), and with kayak's own small programs per
  step (`tests/kc/stepN/`).

## 6. Order of work

- **K0. The engine** (`compilation-service.md` Q1): inputs, queries,
  recorded reads in order, revisions, durabilities, verification, early
  cutoff, the graph and memos persisted; synchronous first; tested
  against a from-scratch run.
- **K0** done (C398). **K1** done (C399). Step 2, the immediates, done (C401). Step 3, unary primitives, done (C402). Step 4, binary primitives, done (C403). Step 5, `let`, done (C404). Step 6, `if` and the derived conditionals, done (C405). Step 7, pairs and the heap, done (C406). Step 8, procedures, and a query for each form, done (C407). kc's files as modules, each hiding its helpers (C411). Step 9, closures, done (C412). Step 10, tail calls, done (C413). Each step from here measured against Fixpt, edit by edit (`scripts/kc-bench.py`, `bench/kc.tsv`; C414). The check memoized, a refusal a value, and `kc serve` (C415). Items depend on the names they look up (C416). The database's keys data, its files a graph and a payload (C417). The graph read as needed (C418). `kc build`, objects by fingerprint (C419). Step 11: strings and symbols (C421), arrays (C422). Types in kc's core: abbreviations, products, sums, datatypes (C423). Step 12, refs (C424). Step 13, modules (C425). `define*`, `define-rec`, `letrec`, `plambda`, `proj` (C426). Step 15, macros, begun before step 14: each form's expansion a query of the names it reads (C445). Procedural macros and `begin-for-syntax` (C446): each transformer's request an input, answered by the engine. Answered by kc's own native code (C447): a request's phase-1 program a file of the database, compiled, built and run; `datum` data, `quasiquote`, `typecase`. A transformer's program built once, each use a run of it given the use (C448). Each request asked as the expansion goes (C449): `phase1 REQUEST` a query whose body runs the transformer, no expansion run again. kc's own assembler (C450): x64.kfx's text an ELF object, as `as` makes it, object for object; `kc build` links kc's objects. kc's own convention and `kc run` (C451): the state in `%r15`, a stack's limit and fuel checked at each entry, a failure back to the trampoline; the program's image sealed in kayak-jit's code area and called, each step program answering in process as its executable does. Its runtime kcrt's, one copy (C452): each routine's address by a syscall of kayak-rt's, in a table of the image. Its collector (C453): Cheney's, kcrt-core's, built and in process alike, its roots every word of kc's stack (each frame zeroed when made) and the globals' cells. A transformer in process (C454): its image sealed once, each use a call, no process. What kcrt makes for kc's code made in kc's heap and collected (C455). kc's sealed code freed, the code area's room given back first fit (C456). Delimited control: prompts as frames, aborts that walk them (C458). Continuations captured: the frames to the prompt copied into the heap (C459). Whole continuations and marks (C460). Tuples (C461). Lists and numbers: `reverse`, `append`, `length`, `int->string`, `i64` (C462). Incrementality checked warm and for the kinds of item since, and kc-bench recorded at each step by the snapshot check (C463). More than six arguments, and `string-append` of any count (C464). K8 and its debts listed (C465). A run's state in the `%r15` state block, and what a thread sealed its own (C466). Symbols interned in one table the process shares (C467). `case`'s data quoted, strings compared by contents (C469). The expander's rest: characters, Fixpt's hashes, `f64`, a vector, `error`; kc compiles the whole expander, no item refused (C470). Loads: what a program loads read and spliced in, a file of a place's instances made at each call; a kc program loads Fixpt's expander and its native code expands (C471). The database in shards and a file a value, a run reading and writing what it uses (C472). Small values in their shard's file, each file written being flushed (C473). A program's `import-with-syntax`, the import a maker each use replays, what it reads of a file a query of the file's text alone (C608; "A file's macros imported" below). Places relative to their forms, so that a form moved is a form unchanged, in the expander and the checker alike (C609; "Places relative to their forms" below). kc against the engine on every one of Fixpt's programs, a step of the check (`scripts/kc-parity.py`), and its wrong answers mended: quotes interned, `case` of a bignum, a tag a keyword or an alias, a module's strings and constructors, `i64` wrapping and a bignum past a fixnum, `->*` refused in a module (C611).
- **K1. Step 1 end to end**: kc's driver; the front end (read, check) as
  queries; the passes from checked integers to each back end (Rust:
  a `main` that prints; native: assembly and a runtime that prints);
  the harness.
- **K2 onward**: Ghuloum's steps, each with its tests.
- **The service** (`kayak serve`) once the engine has a client worth
  keeping warm: after K2's first steps.

## A file's macros imported (the user, 2026-11-29; C608)

A program's `(import-with-syntax lib)` defines the macros of the file
`lib` loads, each as the file means it, and includes the rest. kc expands
each form alone, so the import is a form that makes macros (C592): its
expansion's entries name them (kind 2), `made` finds them, and a later
use's instance replays it, as it replays a use that makes a macro. Kept
incremental:

- **`ltext FILE`**, an input of each loaded file, its text; `lpaths PATH`,
  which files the program loads, as the engine's driver is given them.
  The program's `loads PATH`, every loaded file's text in one, is still
  what tells `kc-load-file!` to set its forms again.
- **`file-macros FILE`**, a query of `ltext FILE` (and the texts its
  frame's parameters bring): what an import reads of the file (Fixpt's
  `file-macros-of`): its forms, framed, a definition of a value but a load
  cut to its name and `0`. A body's edit leaves it as it was: early
  cutoff, and no expansion in the program again (scripts/kc-steps.py,
  "an import"). Its forms packed, each where the one before ends (C609,
  "Places relative to their forms" below): an edit that moves a macro
  expands nothing again.
- **The import's expansion**, and each that replays it, given the files
  (`drive-given`'s `ls`, each `(PATH KEY FORMS)` of its `file-macros`) and
  the standard names; `macros-for` adds the definition of the import's
  module, its load, which the driver notes (`note-load-def!`).
- **A macro made with a global's name** before it, refused after the
  form's expansion (`taken-why`), as `drive-taken` refuses it in a
  program expanded whole: the import names neither, so its instance has
  no such global.

Not yet: a loaded file's own import (`kc-file-own` given its loads, as the
engine's `drive-file-own` is), a frame in kc's back end (a module inside
a file's module, and the path to it), paths `env::m` and instances. A
file with a frame names it by a digest of its whole text (Fixpt's
`frame_text`), which its importers' expansions write, so any edit of such
a file expands their uses again.

## Places relative to their forms (the user, 2026-11-29; C609)

The user: "I really want to avoid these irrelevant artifacts in the
incremental architecture. I want you to figure out how to get it out of
the checker too." Where a form is in its file is no part of what it
means; what kc keeps of a form says only where its parts are within it.
So a form moved (a blank line or a comment above it, a form put before
it, in its file or in a file it loads) is a form as it was, and nothing
made of it is made again. Where forms really are is an input read at
the edges: a refusal's message, and `--expanded-located`.

- **A form's text ends where it does** (`form-texts`, `datum-end`): not
  at the next form's start, so the whitespace and comments after a form
  are none of its text, the expander's `written` or the checker's memo
  key.
- **The checker's forms relocated** (`kc-forms-relocated!`, front.kfx):
  each node of a file's top-level form `K` is of the file `%form:K`
  (`%form:FILE#K` of a loaded file's), its line and offset from the
  form's first; `K` the name the form defines, or a fingerprint of its
  datum. `checks PATH`, the checker's one input, is of them; `fplaces
  PATH` (C694: one input of the file, not one of each form) says where
  each form is, read by `kc-placed` alone, which
  says a refusal's `%form:K:LINE` where it is. `extract`'s keys for the
  index the checker found (C545) are of relative places too.
- **The memos keyed so** (incr-check.kfx): a form's memo by its located
  datum; a module's items, of texts not cut from a file's (kc's), each
  by its own located datum, not the form's text cut at its offsets; a
  module's order names an item by its file and offset (an item of each
  loaded form begins at 0 of its own).
- **Whether a name comes before a form** a query of its own, `seen PATH
  KEY NAME`: a form put first moves every other, and makes these
  comparisons again, each the same, and no item.
- **A loaded file's forms packed** (`file-macros`): each where the one
  before it ends, a form kept as written its own layout, one cut to its
  name and `0` as its text reads; `file-places` says where they are, and
  `expand-each` says a template's parts there (`kx-unpacked`).

Measured (scripts/kc-steps.py, "moves"): blank lines above every form,
or a comment after one, run nothing; a form put first runs its own
item, the check, the program's assembly and three `seen`s; a comment at
the top of a loaded file runs `file-macros` and `file-places`, each cut
off. Not yet: a form put into a loaded file before a macro expands its
uses again (the forms after it are packed elsewhere, so the expansions'
places differ), and a frame's file is one form, packed as one. A form
moved to another file is made again whole: kc's queries are keyed by
where a form is, not what it is (TODO §61).

## Sums in the Rust back end (the user, 2026-11-13; C408)

FX-26's sums and unions are structural: a tag is the sum's, the same tag
in every sum that has it. kc's Rust back end will write each sum type's
enum with explicit discriminants, `#[repr(u64)]`, each tag's a fixed hash
of its name (SipHash, a fixed key): one tag one discriminant everywhere,
so that widening a sum to one with more tags keeps each value's
discriminant (a plain match, or a reinterpretation where the payloads'
layouts agree), and a keyword is a plain `u64`. A collision within one
enum is a duplicate discriminant, which rustc refuses: never silent. Which
enum an arm or a construction is of comes from the term's type, as the
checker found it, never from a tag alone (as kfx's emitter now does, C408).
The native back end keeps Fixpt's own representation of sums.

Since then: kfx's sums are one erased `Sum`, its tag hashed (C409), and
KFX's datatypes stay nominal, Rust's types of their own, the cost of
expanding them into sums measured too high for the checker (C410). At
C499 a sum became Fixpt's own object (kind 36: its tag, a word to
Fixpt's symbol, and its payload, a word), and a tag's discriminant its
symbol's hash, Fixpt's (FNV-1a, `symbol_hash_of`), not SipHash: one
representation for both back ends, a collision still a build's failure
(`tags_apart_from_runtime`). At C500 a datatype's value became Fixpt's too: a
sum whose payload is a product of its variant's fields, as Fixpt's
`define-datatype` expands one; its Rust enum stays, as the value taken
apart.


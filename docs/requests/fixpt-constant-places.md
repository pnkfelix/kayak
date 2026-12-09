# A request to the Fixpt team: a place for a region constant

Status: drafted 2026-12-08 by kayak, on Fixpt 5a102d2d (kayak's pin),
from the user's idea (2026-12-08: placing-in with region constants, "a
no-op in Fixpt that just falls back to the heap ... so that they end up
collocated and with distinct remembered set structures"). Done in Fixpt
b3d189d8 (2026-12-08; `docs/fx26.md`, "A region constant's place"): items
1 and 2 as asked. Its answers: the name `place-of` (1); frozen data the
heap's `acyclic` (2); `rcons` at a constant mutable at `@c`, or told
`acyclic` frozen as it is made, and since 81b50638 `placing-in` places a
plain `cons` too (3); constants not declared (4). kayak's pin moved there
in C763; not yet carried (TODO §65).

One addition, and a shorthand for it. Neither changes what an existing
program means, and in Fixpt both may cost nothing: data placed at a
region constant is in the heap, as the evaluator written in FX-26 already
erases places. The names are ours to suggest and yours to choose.

## Why kayak wants it

kc, kayak's compiler, keeps an incremental database in memory for a
whole run (and for a whole session of `kc serve`). Collection is its
largest overhead after its own work, and the cost is copying what
survives, not allocating. In a cold build of a 300-procedure program
with macros (kayak's C758–C761 census):

- minor collections copied 114 MB (C758; 92 MB after C759 sorted in
  place); by kind, products 37%, sums 21%, pairs 19%, strings 11%,
  bignums 10%;
- at the end of the run, about half of what is live is the reader's
  datums (`sexp`, a sum and a product each): the database's keys (85 K
  datums for 18.6 K nodes), its values held as data (42 K), the
  database's reads (57 K records);
- what survives a minor collection mostly lives for the run, so each
  object is copied once (out of the nursery) for nothing, and old space
  is then scanned and marked with everything else.

FX-26 can now say where data is built (`placing-in`, `rcons`, `rnew`,
`rmake-array`, `rmake-string`), but only into a place a `letrena` or
`letreap` binds, which must end before what encloses it. Data that lives
as long as the program has no place to go but the heap, mixed with
everything else.

What kayak would do with a place for a region constant: give each
constant a space of its own in the heap, allocated into directly (never
the nursery), with its own remembered set; scanned at a minor collection
only past where the last one stopped, and by its dirty cards (as your
0c3d8bb3 does for an arena); and collected or compacted on its own
schedule (for kc's database, when it saves, which walks every node
anyway). kc's data is already partitioned by constant regions in its
types (`@q` for a query's mutable state, `@io`, and so on); a new `@db`
would hold the database's own.

## 1. A place from a region constant

```
(place-of @c)  : (place @c)
```

A region constant `@c` (`R ::= I | @I`) as a place value. Proposed rules:

- **Kinds.** `(place-of @c)` makes `@c` stand where a place does: as
  `placing-in`'s first operand, as `rcons`'s, `rnew`'s, `rmake-array`'s,
  `rmake-string`'s, `rmake-bloblet`'s, `rlambda`'s; and as the
  instantiation of a `(p place)` binder, so that a procedure that builds
  for its caller's place (`fx26.md`'s `icons`) builds at `@c` unchanged.
- **Lifetimes.** A region constant outlives every place and region a
  program binds; nothing ends it. A place value of `@c` may go anywhere,
  be stored in data, and outlive any body: its type names only a constant.
- **Effects.** Allocating there is `(alloc @c)`, as any allocation at a
  place is.
- **Frozen data.** What `placing-in` builds at `(place-of @c)` is typed
  at the heap's `acyclic`, as `synth_placed` already types a place whose
  region is not a variable (`Region::DATA`). So it fits wherever the
  heap's data does, needs no escape check, and no consumer is retyped.
- **Mutable data.** `(rnew (place-of @c) v)` is a `(ref t @c)`, as `new`
  typed at `@c` is today; the same for arrays, strings and the rest.
- **At run time, in Fixpt:** the heap. Where Fixpt has a place's chunks
  for a variable, it may keep allocating in the heap for a constant (or,
  if you like, a reap per constant, never ended).

## 2. A shorthand

```
(placing-in @c e)   ≡   (placing-in (place-of @c) e)
```

Optional. kayak would write it often, but `(1)` alone is enough.

## What we do not ask

- **Region variables mapped to spaces.** How a `letrena`'s or a
  `letreap`'s place is kept at run time is each implementation's (kayak
  will keep them in the heap's format and scan them by a mark, as your
  arenas now are); no language change is needed for that.
- **`define-datatype`'s `#:at`** (your TODO §340, 4): kayak can write its
  placed types with `define-type` and constructors that take the place,
  as `procedural/placed-datatype.fx` does.

## Alternatives we weighed

- **`placing-in` accepting a constant, and nothing more.** Covers sums
  and products only; pairs and strings (30% of what kc's minor
  collections copy) still could not be placed, and a builder could not
  be told by its caller to build at a constant, so each would name its
  constant in its own text.
- **kayak alone, by the region a type names.** FX-26 already lets an
  implementation put `(new v)` typed `(ref t @q)` wherever it likes
  ("plain `cons` allocates in the heap, whatever region its type names,
  which is always sound"), so kayak may place mutable data by its type's
  constant without asking. But frozen data, most of what survives, is
  typed at the heap's `acyclic` and names no region to go by.
- **A top-level reap**, `(define-reap name)` binding a place for the whole
  program. Much the same, but a new kind of definition; a region constant
  is already in the grammar, and already how kayak's code names its
  regions.

## Questions for you

1. The name: `place-of`, or `(place @c)` as an expression (it is the
   type's spelling), or another.
2. Frozen data at a constant's place: the heap's `acyclic` (our
   preference), or `(acyclic @c)`, a type of its own that the heap's data
   fits where it is expected.
3. `rcons` at a constant's place: a mutable `(pairof t1 t2 @c)`, as today
   for a region its type names; or, for a list built to stay, a way to
   build it frozen there (kc's lists are `(listof T acyclic)`), as
   `placing-in` builds frozen sums and products.
4. Whether a constant used as a place should be declared (say,
   `(define-region @db)`), so that two libraries' `@q`s are not one space
   unawares. kayak can live with either: the space is a hint.

## Tests we would expect

- `run/constant-place.fx`: a list type built at `(place-of @c)` by a
  builder polymorphic in its place, the same builder at a `letrena`'s
  place; the data returned from where it was made and kept in a global;
  the same answers on every machine.
- `run/constant-place-mutable.fx`: `rnew`, `rmake-array`, `rmake-string`
  at a constant's place.
- Refused: `(place-of r)` of a region variable (use `r`); `(place-of
  acyclic)` and `(place-of const)`, which are not places.

# Spines: whole-program values in chunks (design, 2026-12-06)

The user, after B1's profile (TODO §75): "I want more confidence this is
even the right road to go down. I'm worried there are deeper
architectural problems here." Then, to drafting this design first: "Yes".

## What B1 found

A one-form body edit of `plain`, query phase, at C721:

| | 1000 forms | 5000 forms |
|---|---|---|
| default | ~125 ms | ~500 ms |
| `--marks` | ~86 ms | ~337 ms |
| load phase | 12 ms | ~105 ms |
| save, every 9th run | ~300 ms | **~2000 ms** |

The edited form's own queries (`l0-item`, `asm-item`, `interface`) take
about 0.1 ms. Everything else is bookkeeping over every form, and it grows
linearly with the program. Shares of a 5000-form `--marks` edit, sampled
(`perf --call-graph fp`):

| stage | share | what it does with N |
|---|---|---|
| `checked` | 28% | replays every form's memo (C5's target) |
| load fast path | 17%, +~11% in helpers | splits `lsum`, renames, shifts and re-renders every later entry |
| `kc-get-all` | 9% | reads every form's node again |
| save (not counting compaction) | 8% | writes the whole-file values below |
| verify, `objects` | 11% | the build reads N fingerprints (106 ms in default mode, 22 ms with `--marks`) |
| `ld` | ~10% | relinks every object |
| collection | ~35%, inside the stages above | lists and strings the size of the program, made each run |

Counting compaction (kayak-db 7's chain of 9, `chain-most`), the save
averages ~250 ms per edit at 5000 forms. That is more than the check.

### The values an edit rewrites whole

`kc-plain-set!` (kc/front.kfx), the load's fast path, sets seven
whole-file nodes on every edit. Five of them change on a body edit, so
their value files are written again. At 5000 forms:

| node | size | why it changes on a body edit |
|---|---|---|
| `fplaces PATH` | 676 KB | every later name's absolute line and column |
| `text PATH` | 422 KB | the input itself |
| `lsum PATH` | 378 KB | every later entry's absolute start and line |
| `fsum PATH` | 276 KB | the edited form's entry |
| `checks PATH` | 93 KB | the edited form's fingerprint |
| `ckeys`, `keys` | 29 KB each | set whole, but unchanged |

So about 1.9 MB is written, and as much read, parsed and fingerprinted,
for an edit of one 80-byte form. `checked PATH` and `objects PATH` are
whole-file values too.

## The diagnosis

The leaf work is per form, as it should be. The spine of a build is not.
The file's text, its form list, its summaries, the check's output, the
objects list and the link are each a single value whose size is the
program's. Every edit rebuilds these values, fingerprints them, stores
them, and reads them back. Each database node touched also costs about
10 µs, because keys are parsed as text (`key-of-text`, `sc-parts`) and
nodes are decoded lazily. So an edit costs roughly N nodes touched times
a fixed cost per node.

The engine is not the problem. `--marks` (C718–C721) skips clean work
soundly: it cut verify and `objects` by four fifths. What no engine can
fix is a query whose value is as big as the program. Content addressing
and early cutoff work per node, so a node that holds everything changes
on every edit.

This is the same lesson as Coopt's absolute positions (queries.md,
finding 3), one level up: positions made every later form's facts change;
whole-file values make every node holding them change.

C716 saw it first: its dirty marks reached most of the graph through
`checks` and `checked`, so they gained nothing (the user kept it; C719's
queue made marks pay). It was read then as a flaw of the marks, not of
the aggregates.

### Not a rewrite of kc, nor a backtrack

The user asked whether to start kc again, or go back to an earlier
point on main. Neither: spines touch the load layer (`kc/front.kfx`'s
fast paths and its 32 `db-set!`s), `objects`, `checked`'s output and
the save, some 1500–2500 lines of ~49,000. The checker, reader,
expander, l0, x64, emitter, runtime and engine are per form already, and
the corpus, kc-steps and Fixpt parity hold as they are. The marks
(C716–C721) are what spines need, and C686's per-form inputs are their
shape. But the load layer is **rewritten** around spines, beside the old
one behind a flag, compared with it, then the old one deleted, not
patched fast path by fast path.

## The design: spines

A **spine** is a whole-program sequence, or a sorted map, stored as a
tree of chunks. Each chunk is an ordinary database node. An edit changes
one leaf chunk and its path to the root, so about B·log_B N entries
are written and read, where B is the chunk size.

### Chunks by content, not by position

A chunk ends after an entry whose fingerprint is 0 modulo B (B = 64 to
start), with at most 4B entries in a chunk. This is content-defined
chunking, as in rsync and Dolt's prolly trees.
- A body edit changes one entry's fingerprint, so at most two chunks
  change: the one holding it, and its neighbour if a boundary moves.
- An insert or a delete changes the same, not every later chunk. Today's
  `objects` runs (`x64-chunk`, C419) are positional, so an insert shifts
  every later run. This is L1's problem, and spines solve it for every
  spine at once.
- A chunk's node is keyed by its fingerprint, as a `cform` is (C711).
  A chunk that exists already is found, not rebuilt.

Each level above the leaves is chunked the same way, over the
fingerprints of the chunks below it. The root stays small at any size:
5000 forms give 78 leaves under one root, and 100,000 forms give three
levels.

### Positions relative to the chunk

An entry's start and line are stored relative to its chunk's start. Each
chunk, and each entry for it in the level above, carries its length in
bytes and in lines. An absolute position is a prefix sum along the path
from the root, so it costs log N to compute and nothing to store. This
means a line inserted in form 2500 changes no other chunk. `fplaces` and
`lsum` change this way. Where a consumer needs absolute positions (error
messages, line tables), it sums them when asked.

### A library, not an engine change

Spines live in KFX (`lib/spine.kfx`), built on `db-get` and `db-set!`:
- `spine-build`: a list into chunks.
- `spine-splice`: replace a range, re-chunking only around it.
- `spine-chunks`: the root's chunks, for per-chunk consumers.
- `spine-at`: an entry by index or key, with positions resolved.

Chunks are ordinary nodes, so kayak-db, its push queue, its barriers and
its models (`models/db.qnt`) are unchanged, and none of this needs Fixpt
to change. A spine's correctness is that its splice equals rebuilding the
flat list. That is a property test under random edits, the same shape as
Coopt's incremental verifier.

### Consumers per chunk

A spine helps only if its readers are per chunk too. Otherwise a reader
that walks every chunk is O(N) again. So each whole-file query becomes:
- a **per-chunk query**, keyed by the chunk's fingerprint, that does the
  work for that chunk's forms;
- a **root query** that reads only the per-chunk results.

With early cutoff, an edit reruns one per-chunk query, and the root
reads about N/B fingerprints.

| today | becomes |
|---|---|
| `objects PATH`, positional runs | one object per leaf chunk, keyed by content; `objects` reads the chunks' fingerprints |
| `kc-get-all` over `keys` | per-chunk gets |
| `checked PATH`, every form's output | the output per chunk; `checked` holds the verdict and the chunks' fingerprints. `kc --check` assembles the text when it prints it |
| `lsum`, `fplaces`, `fsum`, `checks`, `ckeys`, `keys` | spines; the load's fast path splices them |
| `text PATH` | the file is still read and compared whole (a 400 KB memcmp is ~20 µs), but stored as a spine aligned with the forms, so a save writes the changed chunk |

### Where C5 fits

C5's stage 2 keeps the scope as indexes: name → binds, plus the
program-wide indexes 1–5 (check-lookup.md). Those are spines too: sorted
maps, chunked by key. If they were built as single values, they would
have this same problem. So spines come first, and C5 builds on them.
Spines alone do not remove the check's walk; C5 still does that.

## S3 in practice (2026-12-06)

The first slice (C727, exp/spine-objects): the keys a spine, `keys:PATH`,
its chunks 16 (an object a leaf, assembled whole when one of its
procedures changes, and the chunk an edit falls in is twice the mean, by
size), `objects` a root over `objects-chunk PATH CFP`. A body edit,
`--marks`, queries: 81 → 63 ms at 1000, 328 → 214 at 5000; `objects` and
verification 22 → 2 ms. `ld` links four times the objects (16 a chunk,
not runs of 64): ~16 → ~28 ms at 5000, a partial link a chunk of chunks
its fix later. Then (C728) the load's keys gone found by a set: the
load at 5000, 110 → 74 ms.

What the load sets is not one sequence: `checks` is the cforms' (a form
may make several), `fsum` the keys' (a `define-rec` several), `lsum` the
forms' and only a plain program's, `fplaces` every file's forms, the
files it loads too. So a spine each, each of its own granularity:
1. `cforms:PATH`, an entry a cform (its fingerprint); `checks PATH` the
   count and the spine's root's fingerprint, or the refusal: what the
   check notes a read of, changing when a cform does, as before.
2. `fsum:PATH`, an entry a key (`KEY FP`, its position its index).
3. `lsum:PATH`, an entry a form, its start and line not stored (its
   bytes the span to the next form's start, its lines theirs);
   `lsum PATH` the header (`plain TEXTFP`).
4. A plain program's places from `lsum:PATH` (`kc-placed`, a refusal's
   message alone); `fplaces` as it is for the rest.
Both load paths write them (a splice of all, the chunks as they were
found again: what is written is what changed); the readers read the
spines. Then **the same-names path**: an edit whose made forms define the
names, keys and expressions of the forms they replace (a body edit, an
edit inside a form), its spines spliced at the forms found by bytes
(`spine-at` down by sums), nothing else read: O(log N). Inserts, deletes
and renames keep today's path until L1. `text` last: a spine of the
forms' text, so that a save writes the chunk edited.

## L1: inserts and deletes (2026-12-06)

After C734 (the marks the default), a form put in mid-file at 5000 forms
costs ~1.4 s (load ~770 ms, queries ~610, save ~50), a body edit ~240:
13 bodies run, the time is the load's and the program-wide reads.
- **The load** takes the general path: C698's fast path refuses a change
  of the forms' count, as what is keyed by a form's index would move:
  `cpos PATH K` (a form's place), `position PATH K` (a key's), `#I` (the
  check key of a form that names nothing), `#exprN` (an expression's
  key, its count before it). Their readers compare order alone (`seen`,
  a definition before its use; `scope-keys`, the forms before one).
- **The plan**: (1) positions as gapped labels, an inserted form's
  between its neighbours', none other moved (all made anew only when a
  gap is spent); (2) the keys of forms that name nothing by their
  content, not their count; (3) `kc-load-local!` taking a change of the
  forms' count, the spines spliced with it, new names' `cname` set, gone
  forms unset, falling back where a name's meaning would change; (4)
  then measured: `asm-entry` reads every form's interface when the keys
  change (~20% of the insert at 5000).

## Compaction (separate, first)

kayak-db 7 rewrites a shard whole when its chain reaches 9 segments.
That happens on every 9th save whatever the edit, and it costs the size
of the database: 40 MB at 5000 forms, ~2 s. The fix is the usual one for
log-structured stores: compact a shard when its deltas' bytes reach a
fraction of its base's. Then a compaction's average cost per edit is
proportional to what the edits wrote. This is independent of spines,
small, and worth ~200 ms per edit at 5000 forms, so it goes first.

## Not in this design

- **The cost per node** (text keys, lazy decoding): binary keys would cut
  the ~10 µs per node. Spines cut the number of nodes, which matters more.
- **The link.** One object per chunk makes the link N/B objects, but `ld`
  still reads every one. Partial links (`ld -r`) per upper-level chunk
  would cut that. Measure after spines.
- **Modules and macros** (L2, L3): their load is not on the plain fast
  path. Spines give them the same structure to aim at.

## Order of work

Each step on an `exp/` branch, promoted with the full gate, measured at
1000 and 5000 forms.

0. **Measure what is written.** `--stats` reports the nodes set and the
   bytes written per run, and kc-bench records them at 1000 and 5000.
   A test fails if a body edit writes more at 5000 than at 1000 beyond a
   constant. This is the O(N) detector the sprint has lacked.
1. **Compaction by size.** kayak-db's trigger, as above.
2. **`lib/spine.kfx`** and its property test.
3. **The load's spines**: `lsum`, `fplaces`, `fsum`, `checks`, `ckeys`,
   `keys`, then `text`, with relative positions.
4. **Per-chunk consumers**: `objects` by content-defined chunks (this
   also gives inserts the fast path, much of L1), `kc-get-all`'s callers,
   and `checked`'s output.
5. **C5 on spines**: check-lookup.md's stage 2, its indexes as sorted
   spines.

### What it should come to

These are estimates from the shares above, not yet measured. For a body
edit at 5000 forms with `--marks`, about 480 ms by wall clock today,
plus ~220 ms of compaction averaged in:
- step 1 removes most of the averaged compaction;
- steps 3–4 remove most of the load, `kc-get-all`, save, verify and
  `objects` shares, and the collection inside them: roughly 480 to
  250 ms;
- step 5 takes most of the check's 28%.

What remains is the link, about 10%, and fixed costs. The gain at 1000
forms is smaller; the point is that the cost stops growing with N.

## Open decisions

- **Where spines live.** A KFX library over ordinary nodes (recommended:
  the engine and its models are unchanged), or a value type inside
  kayak-db.
- **Content-defined or positional chunks.** Content-defined is
  recommended: inserts stay cheap, at the cost of variable chunk sizes.
- **B.** 64 to start, the same as `x64-chunk`, then tuned with step 0's
  numbers.

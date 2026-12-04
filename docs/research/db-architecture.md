# kc's database rearchitected: a survey (2026-12-04)

The user, after C668's profile of an edit: "Do a broader survey of how to
rearchitect the db", then "Also look into what data formats FX26 can read
most quickly in *principle* (not necessarily the way Fixpt does it), and
use that to inform both db changes *and* KFX changes".

The earlier surveys (`db-stores.md`, 2026-11-28; `db-segments.md`,
kayak-db 7 and 8) asked how processes at once share files and how a save
costs what changed. This one asks what an edit costs **in one process**,
now that those are done, and what the format and the language make cheap.

## 0. Where an edit's time goes (C668, plain 1000, one body edited)

kc-bench: 362 ms (`kc`), `serve` 98-112 for a comment but 220 to 380 for
a body (three sessions: not reliably below `kc`; to be explained, §2.A).
`perf`, six runs:

| part | share | what it is |
|---|---|---|
| verifying, outside bodies | ~14% | `db-made-current` over ~9,000 nodes not run |
| the same, under `objects` | ~8% | its reads of every `asm-item`'s fingerprint |
| `checked` | ~13% | the check, walking every form for its memos' keys |
| load: the shard's file | ~6% | 4.4 MB read, made a UTF-32 string (17.6 MB) |
| load: `fsum` read | ~6% | ~35 KB through `read-all` |
| load: the source read | ~3.5% | ~33 KB through `read-all` |
| load: the rest | ~8% | `modules-expanded`, relocation, fingerprints |
| save | ~7% | a delta; one save in nine a whole (180-200 ms more) |
| link | ~7% | `ld` |
| the collector, and stacks past perf's depth | ~25% | |

Verification's own share: the collector and allocation ~33%, the
text-keyed AVL maps (`km-get`, `km-put`: string compares, a path copied
each insert) ~26%, records parsed from the shard's text as first touched
(`sc-*`, `lazy-node!`) ~15%. About 8 µs a node.

The shard: 10,033 places, 2.48 MB of values inline, 4.45 MB in all, one
file for the program's group.

## 1. What FX-26 reads fastest, in principle

Ranked by work per byte a reader touches, what FX-26 at the pin offers:

1. **Fixed-width binary at offsets, read in place.** `read-file` gives a
   `(bytevectorof r)` (one copy, the kernel's into the heap); a record at
   an offset is `bytevector-u8-ref`s, in line in native code. Only the
   records touched are touched: O(touched), not O(file). FX-26 has no
   multi-byte read (R6RS's `bytevector-u64-ref` and kin) nor a blobref
   into a bytevector, so an `i64` is 8 byte reads and shifts; still no
   allocation and no pass over the rest.
2. **Length-prefixed binary, scanned** (coopt's `log.rs`: kind, LEB128
   length, body, a check): one pass, no tokenizing, a record skipped by
   its length.
3. **ASCII text, by byte, in place.** `read-file`, `letfreeze` (frozen,
   nothing copied: fx26.md "Bytevectors"), `bytes-as-utf8` (a `utf8`
   viewing those bytes, validated, nothing copied), then `utf8-ref` /
   `utf8-next` (O(1), in line for a byte's character) and `utf8-slice`
   (a view). Text no wider than its bytes; atoms sliced, not copied.
4. **Text as a `string`**, indexed (`string-ref`, O(1)): kc's shard
   scanner (`sc-*`) does this. The bytes copied twice and widened to
   4 bytes a character first (`utf8->string`).
5. **Text as a list of characters**: `read-all` (kfx/read.kfx) begins
   `(string-chars text)`, a pair a character (24 bytes a byte of text)
   before the first token. ~0.5 µs a byte measured (`fsum`'s 35 KB,
   ~20 ms). Every value kc reads as data, every source, every `.kfx`
   kfx compiles goes this way.

Not in FX-26 at the pin, each a Fixpt request first (the user's rule;
drafted with the file operations and a local socket in
`docs/requests/fixpt-fast-data.md`, the user's: "We can also make
requests upstream of FX26 features we should add to enable faster paths
here"):
- **Multi-byte reads**: `bytevector-{u,s}{16,32,64}-ref` (little-endian)
  and `bytes-` ones, in line: an `i64` field one load.
- **A file mapped**: `map-file`, frozen `bytes` the page cache backs, read
  lazily: an open that copies nothing, pages read as touched (LMDB's way;
  Fixpt's own startup note, `fixpt-load-time.md`: read the index, not the
  file).
- **Data in a binary form**: `datum->bytes` / `bytes->datum`, a stable
  encoding of frozen data (coopt's `StableEncode`: tagged,
  length-prefixed, no addresses) decoded by the runtime at memory speed;
  the FX-26-level counterpart of `.fasl` images, for data.

## 2. The axes of a redesign

### A. Process: one run a build, or one resident

Each `kc` is a fresh process: it opens the shard, reads its file, parses
the records it touches, rebuilds its maps, and verifies from nothing. A
resident one (`kc serve`, rust-analyzer, Bazel's server, Buck2's DICE)
keeps all of that: an edit pays only the inputs changed and what they
reach. `serve` already shows a comment at ~105 ms against 187, but a
body edit not reliably faster: something it does grows (the collector
over a heap that keeps growing, a compaction, or verification it still
repeats); found before anything is built on it.
- Gains: §0's shard read, record parse and map building gone; compaction
  in idle time; the AVL maps' cost met once.
- Needs: a client that finds or starts the server (FX-26 has stdin and
  stdout, no sockets nor FIFOs a client could find: a Fixpt request, or
  a client that is the server's parent); one owner per database (the
  union of runs at once, C559, stays for runs without one).

### B. Verification: pull, push, or fewer nodes

kc verifies by pulling (Salsa, rustc's red-green): a read is made current
by walking its reads, in the order read (coopt's `queries.md` §2). A body
edit's inputs are one form's (C665), yet ~9,000 nodes are each walked to
an input to learn that.
- **B1, cheaper per node** (§C, §D): the walk kept, ~8 µs to ~1.
- **B2, push from the changed inputs** (Adapton, Jane Street's
  Incremental, Turbopack): each node keeps its readers; a set input marks
  what reads it, transitively, dirty; a node not marked is current
  without a walk. An edit then costs what it reaches, not the program.
  Readers kept on disk too (the reverse of each record's reads), and
  `models/db.qnt` extended; runs at once (C559) mark by revisions as now.
- **B3, fewer, coarser nodes**: `objects` reads 1000 `asm-item`s; read
  instead 16 chunks' (x64's `x64-chunk` already groups 64), each reading
  64. Verification of `objects` is then 16 reads, each a walk only if
  its chunk's inputs changed. Likewise a form's `l0-item`, `asm-item`,
  `asm-quotes`, `ffiles` could be one node of a product (fewer nodes,
  cutoff coarser).

### C. In memory: maps by text to tables by number

`imap` (nodes by number) and `kmap` (numbers by key text) are persistent
AVL trees: a lookup compares strings, an insert copies a path. Nothing
needs their persistence (one db, one thread; a frame's list is its own).
KFX has what replaces them:
- `mapping` with keys compared by value (`identity-of i64`): a key's
  number by the key's 64-bit fingerprint, its text compared once on a
  hit (a collision), interned once.
- `flatarrayof i64`: each node's fields (verified, changed, fingerprint,
  durability, value's place) in parallel flat arrays by number; its
  reads a slice of one flat array of numbers and fingerprints. No
  collector scans them (fx26.md, flat arrays), no node object made to
  be verified, a verification an in-place store, not `db-put-quiet!`'s
  new node in a new tree.

### D. Keys: text to numbers

A key is `(asm-item "PATH" "KEY")`, built as data, made text
(`key-text`) to be looked up. Typed keys: a query's number and its
arguments' interned numbers, hashed as integers; text only written to
disk and in messages. kc's queries take and give numbers (`db-get-id`).

### E. Values: text, data, or a binary form

C659 to C667 made values data in the run that makes them; read back,
they are text parsed (§1's 5) on first use. With §1's 3 (the reader on
`utf8` by byte) the parse is several times cheaper; with a binary form
(§1, `bytes->datum`) cheaper again, and the fingerprint the encoding's
hash (coopt: the stored form is the stable encoding; a value read checks
itself). Located data (lform, checks) is most of the 2.48 MB: a compact
binary form of it the largest saving on disk and in reading.

### F. On disk: records apart from values, fixed width

Today a segment is text: values inline, then keys, reads, records, and
two fixed-width tables (`index`, `places`) in decimal. An edit reads
the whole 4.4 MB file to reach a few hundred records.
- **Records and values in two files** each segment: verification reads
  only records (§0: values are 2.48 of 4.45 MB); a value read at its
  offset when asked for.
- **Records fixed width, binary** (§1's 1): a node's record at
  `place × width`, its reads in a side table; no `sc-digits`, no parse,
  no table of offsets. Readable in place with a map (§1, `map-file`).
- **Shards smaller** (the user's (1a)): a group's keys over several
  shards by key hash or by query, so that a save's delta and a
  compaction are a shard's, not the program's: compaction's 180-200 ms
  spike a fraction. Worth most with B2 or a resident process, where an
  edit stops touching every shard.
- **Compaction tiered** (`db-stores.md` §2.1) or in idle time (§A).

### G. Load: reading what changed (the user's (2))

The source read is ~3.5%; with §1's 3 it is less; an edit's region
alone (the old text's prefix and suffix kept) less again. Worth it at
larger files and once the passes after the read (`modules-expanded`,
relocation, ~8%) are made per form.

## 3. KFX changes the formats ask for

- **`utf8`, `bytes` and their operations in KFX** (FX-26 has them: KFX
  is behind): `bytes-as-utf8`, `utf8-ref`, `utf8-next`, `utf8-slice`,
  `utf8-byte-length`, `bytes-u8-ref`, `bytes-slice`; in the Rust back end
  as kayak-rt's views (kind 49, 50, 52).
- **kfx's reader over `utf8` by byte offset**, not a list of characters:
  every `.kfx` kfx compiles, every source and value kc reads. Its tokens
  sliced, numbers read from the bytes. Measured first on `fsum` and
  `plain` 1000's source.
- **`mapping` and `flatarrayof` used where the db's AVL trees are** (§C),
  and wherever kc keeps text-keyed trees (`fmap`, the checker's maps).
- **The multi-byte reads, `map-file`, `bytes->datum`** once Fixpt has
  them (§1), in KFX the same commit.

## 4. Three architectures

1. **The same shape, made cheap**: §3's reader and views; §C's tables;
   §D's numbered keys; §F's records apart and fixed width, smaller
   shards. Format kayak-db 9. Expect an edit's verification and load to
   fall by most of their ~45%; no change of what runs.
2. **Resident**: 1, and `kc` a client of one server a database (§A):
   the open, the reads and compaction leave an edit. Needs the client's
   way to the server (a Fixpt request, or a parent process).
3. **Push**: 1 or 2, and B2: an edit costs what it reaches. The largest
   change of what the engine means (`models/db.qnt`, runs at once).

## 5. Recommendation

1. First, kfx's reader on `utf8` by byte (§3), its KFX operations with
   it: every read of text gains, the db's and the compiler's; small,
   measured at once (`fsum`, sources, kfx's own build).
2. §C and §D (tables, numbered keys): verification's ~22%; lib/db.kfx
   alone, the corpus re-blessed, the format unchanged.
3. §F, kayak-db 9: records apart, binary, fixed width; smaller shards
   (the user's (1a)) with it, compaction a shard's.
4. B3 (`objects` by chunks), then measure again before B2 or §A.
5. Requests to Fixpt, written once 1-3 show what is left: multi-byte
   reads and `map-file` (§F's records in place), `bytes->datum` (§E).

What to measure before 2: verification's cost with the AVL trees
replaced in one place (`ids` first); and why `serve`'s body edits are no
faster (§A), since that decides whether a resident process is the
larger gain.

## Prior art read

coopt (`docs/research/queries.md`, `coopt-query`, `values.rs`, `log.rs`):
an in-memory Salsa of `BTreeMap`s, reads by number in read order, a
binary content-addressed value file read whole, a log with checks a
crashed run's tail is cut at. Fixpt: whole-file caches by hash (`.fasl`,
images, facts), a header read before the rest; no graph kept. Larceny:
file times. None keeps a graph on disk; kc's is its own.

# kayak-db 9: a segment's records in binary (design, 2026-12-04)

The user: "resume: kayak-db 9: binary records using the new multi-byte
integers" (C674 carried Fixpt's `bytevector-{u,s}{16,32,64}-ref` and
`-set!` into KFX); the survey's step 3 (`db-architecture.md` §F).

## Why

A one-body edit of `plain` 1000 (C670, C671's census) spends ~110 ms
loading and ~185 ms in queries, most of the latter verifying ~9,000 nodes
it never runs, and allocates 305 MB. What kayak-db 8's text costs there:

- **The file widened whole.** A segment is read (`read-file`), made a
  `utf8`, then a `string`: 4.4 MB of bytes become 17.6 MB of code points
  before a byte of it is looked at.
- **Each record parsed from decimal.** `lazy-node!` finds a place by a
  binary search of the `places` table in decimal (`places-find`,
  `sc-digits`), rebuilds the key's text from its atoms (`seg-key-at`),
  and parses the record (`node-record`): each number a `scanned` pair
  (45 MB of them an edit), each list a cons.
- **Values escaped.** A value past ASCII is written `\u{…}` and
  unescaped when read (`ascii-unescaped`), so that an offset is a
  character's.

With records of fixed width at known offsets, read by
`bytevector-u32-ref` and `bytevector-s64-ref`, a node's record is a few
loads and no allocation but its key's text and its reads' list.

## The format: a segment is bytes

One file a segment, named as now (`gMARKHASH.RUN`); a head's file and a
value's own file (`vMARK…`) stay text. All integers little-endian.

    (kayak-shard 9 NEXT VLEN KIND NAME ...)\n     ASCII, as kayak-db 8's first line
    directory: 8 × u64                            where each section starts, and counts
    values     UTF-8, each value's bytes          no escapes: an offset is a byte's
    keys       UTF-8, each key's whole text       no atoms
    reads      the other groups' keys: u32 count, then (u32 off, u32 len) each, then their texts
    records    64 bytes each, sorted by place
    deps       16 bytes each
    index      16 bytes each, sorted by hash

The directory: the offsets of `values`, `keys`, `reads`, `records`,
`deps`, `index`, the file's end, and the count of records.

A **record** (64 bytes):

| bytes | field |
|---|---|
| 0-3 | place (u32) |
| 4-7 | flags (u32): bit 0 an input; bits 1-2 the value's kind (0 in the segment's values, 1 its own file, 2 none); bit 3 (kayak-db 10) the value a datum's bytes, `data->bytes` of a `sexp`, not text; bits 4-7 its durability |
| 8-15 | verified (s64) |
| 16-23 | changed (s64) |
| 24-31 | fingerprint (s64) |
| 32-35, 36-39 | its value's offset and length in `values` (u32 each) |
| 40-43, 44-47 | its key's offset and length in `keys` (u32 each) |
| 48-51, 52-55 | its first read's index in `deps`, and how many (u32 each) |
| 56-63 | zero |

A **read** (16 bytes): what it read (s64: a place of this shard, 0 or
more; another group's key, `-1 - J`, `J` its index in `reads`), and the
fingerprint it had when read (s64).

An **index entry** (16 bytes): a key's hash (s64, its text's FNV-1a, its
sign cleared, as kayak-db 8's) and its place (u32), four bytes zero.

Records sorted by place replace kayak-db 8's `places` table: place `p`
is found by a binary search of fixed-width records, a load a step. A key
not yet interned is found by the index as now.

## Reading

- `reader`, what the database reads its files with, gives bytes (FX-26's
  `read-file`, as it is: one copy, the kernel's into the heap). A head's
  file and a value's own are decoded as text where read, as small as
  they are.
- A segment kept as its bytes (`seg`): its directory read once; a
  record read where it is when its node is first asked for; its key's
  text and its value's decoded then (`bytes->utf8` of a copy of the
  slice). Nothing else decoded.
- The union of runs at once (C559) and a shard read whole walk the
  records in order, as kayak-db 8's `nodes-scanned!` walked the text.

## Writing

A segment is made as a bytevector: its sections' sizes known before
(each value's and key's UTF-8 length), so it is made once, its size
whole, and filled (`bytevector-u32-set!`, `bytevector-s64-set!`, the
texts' bytes copied). A save's files are bytes (`db-file`'s payload a
bytevector), written as now (`write-file-unflushed`).

## Kept

What a node holds, its revisions, fingerprints and durabilities;
deltas, compaction (`chain-most`), the union; heads; values' own files;
the lazy open (kayak-db 8). `models/db.qnt` models none of the format.
A database of kayak-db 8 is not read: a head names its format
(`db-format`), and kc then starts from nothing, as at each format before.

## Order of commits

1. **Bytes at the edges** (no format change): `reader` gives bytes and a
   save's files are bytes; kayak-db 8's text decoded at the edge, as
   before. kc, the corpus's `db` and `db-verify` tests, kc-steps.
2. **kayak-db 9**: segments as above, written and read; the scanner
   (`sc-*`) and the `atoms` gone from the db. Measured: kc-bench, the
   census, perf of a one-body edit.
3. Then, as the measures say: values in a file apart from records
   (§F), smaller shards (the user's (1a)), XXH3-64 (TODO §69).

## What it came to (C680, kc-bench `plain` 1000, best of 3)

| step | C679 | kayak-db 9 |
|---|---|---|
| cold | 808 ms | 675 |
| same | 45.7 | 27.3 |
| comment | 167.8 | 140.5 |
| body | 342.3 | 313.7 (load 105 → 88, queries 189 → 155, save 38 → 62) |
| undo | 276.2 | 256 |
| fix-forward | 355.5 | 319.5 |

A whole segment 3.66 MB (kayak-db 8's text 4.45 MB). A save's time
grew: a collection now falls in it (`perf`: half its samples
`collect_as`), the allocation moved from the reads before it; the edit's
whole less. The endianness compared in place (`Str::is`, not a `String`
each read and write): queries 165 → 155 ms.

## kayak-db 10 (C686): datum values as bytes

A value kc made as data (`v-data`, C659) is written as `data->bytes` of a
`sexp` (`docs/research/data-bytes.md` step 3), in the segment's values if
it fits (`inline-most`), else as its own file; its record's flags' bit 3
says so. Read back by `bytes->data`, no text made; one cut out of a segment
merged kept as its bytes (`v-bin`), written again as they are.

Measured first with kc's forms one value (`checks`, 773 KB, 289,054
parts): no faster, each save encoding it (~75 ms, Fixpt's numbering of
parts by structure). So each form is an input of its own (`cform PATH I`),
`checks` their count and fingerprints, which the check reads, each form
by its fingerprint with no read noted (`db-data-known`), the ones
unchanged as the load made them (`db-data-as-was!`). Against kayak-db 9,
the same sequence (plain 1000, mean of 3, ms):

| step | kayak-db 9 | kayak-db 10 |
|---|---|---|
| comment | 133 | 145 |
| body | 321 | 259 |
| error | 170 | 160 |
| undo | 223 | 214 |
| fix-forward | 310 | 271 |

A save of an edit 8-15 ms (kayak-db 9: 32-79); a load ~10 ms more (TODO
§72).

## Segments mapped (C690)

A segment is read by `mmap-file` (C689): mapped into kayak-rt's heap, so
a lazy shard (kayak-db 8) reads only the pages its tables and the records
asked for are on, where `read-file` read and copied a whole file (the
program's 4.8 MB shard of `plain` 1000: 8.3 ms of a body edit's load).
`dbytes` is `bytes`, a view: the reads are `bytes-…-ref`, a slice
(`b-slice`, a value cut out for a merge) is `bytes-slice`, not a copy; a
datum's bytes are `data->bytes`'s own. A segment is built at a
`letfreeze`'s region and frozen whole, so the one a save writes is the
shard's bytes after, not copied. A file a save replaces is renamed over,
never written in place, so a mapping of it keeps the old one.

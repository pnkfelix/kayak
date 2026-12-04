# A request to the Fixpt team: reading and writing data at the speed of its bytes

Status: drafted 2026-12-04 by kayak, on Fixpt 4372677f (kayak's pin),
from the survey `docs/research/db-architecture.md`. Not yet sent.

Six additions, each standing alone, in the order kayak would use them.
None changes what an existing program means. The names are ours to
suggest and yours to choose.

## Why kayak wants them

kc keeps its incremental compilation's database in files (kayak-db 8: a
shard of node records, values inline, two fixed-width tables). An edit
of one procedure in a program of 1000 costs 362 ms, and about half of it
is reading and finding: the shard's 4.4 MB file read whole and widened to
a `string` (17.6 MB); each record touched parsed from decimal text; each
value kc reads back parsed by a reader over a list of characters (~0.5
µs a byte); fingerprints computed a character at a time in FX-26 code;
files deleted and directories made by starting `rm` and `mkdir`.

What FX-26 offers already goes a long way, and kayak will use it first:
`read-file`, `letfreeze` and `bytes-as-utf8` read text with no copy, and
`utf8-ref` and `utf8-next` walk it in line. What it lacks is below. With
it, a record is read where it lies, by a load or two, from a file the
kernel need not copy; a value is decoded at the speed of its bytes; a
save appends what changed.

## 1. Multi-byte integers in bytes

R6RS's, little-endian (the byte order every kayak and Fixpt file
already writes), in line in native code as `bytevector-u8-ref` is:

| operation | type |
|---|---|
| `bytevector-s64-ref`, `-u64-`, `-s32-`, `-u32-`, `-s16-`, `-u16-` | `(subr (read r) ((bytevectorof r) int) int)` |
| `bytevector-s64-set!` and kin | `(subr (write r) ((bytevectorof r) int int) unit)` |
| `bytes-s64-ref` and kin | `(subr (read r) ((bytesof r) int) int)`, a slice too |

Any offset (unaligned allowed, as x86-64 and AArch64 read it); out of
range fails the run, as a byte's does; a `u64` above `i64`'s range a
bignum or refused, as you prefer (kayak needs `s64` and `u32` most).
Without them a fixed-width record's `i64` is eight byte reads and seven
shifts.

## 2. A file mapped: `map-file`

```
(map-file path)  : (subr (io fs-read) (string) (sumof (data bytes) (failed io-error)))
```

The file's bytes as frozen `bytes`, backed by a read-only mapping the
runtime owns (`mmap`, `MAP_PRIVATE`), unmapped when the `bytes` (and any
slice of it, any `utf8` viewing it) is collected. Nothing is read until
touched, so a reader of an index and a few records pays for those pages.
Its contents are the file's while no one writes the file; a program that
maps a file another writes in place sees what the OS gives (kayak's
files are never written in place: written whole, then renamed). A small
file may be read instead of mapped, unseen.

## 3. A stable fingerprint of bytes and text

```
(bytes-fingerprint b)    : (subr (read r) ((bytesof r)) int)
(utf8-fingerprint u)     : (subr pure (utf8) int)
(string-fingerprint s)   : (subr (read r) ((strof r)) int)       ; of its UTF-8
```

A 64-bit hash whose algorithm is specified, so that it is the same on
every machine, run and version, and may be kept on disk (FNV-1a 64 as
kayak's files use today, or XXH3-64 or SipHash-1-3 if you prefer one;
the name of the algorithm in its documentation). `string-fingerprint` and
`utf8-fingerprint` of the same text agree. kc fingerprints every value it
makes and every key it looks up, today in a loop of `char->integer`s.

## 4. Files: append, rename, delete, make a directory

```
(append-file path data)   : (subr (maxeff (io fs-write) (read r)) (string (bytesof r)) (sumof (done unit) (failed io-error)))
(rename-file from to)     : (subr (io fs-write) (string string) (sumof (done unit) (failed io-error)))
(delete-file path)        : (subr (io fs-write) (string) (sumof (done unit) (gone unit) (failed io-error)))
(make-directory path)     : (subr (io fs-write) (string) (sumof (done unit) (exists unit) (failed io-error)))
```

`rename-file` atomic as POSIX's `rename` is (a reader sees the old file
or the new); `append-file` one `write` of the bytes at the end (`O_APPEND`),
not flushed (as `write-file-unflushed`). With append, a save adds its
delta to a log instead of writing a file each save, and a crashed run's
torn tail is cut by a check on each record; with delete and make, kc
starts no `rm` and no `mkdir`.

## 5. Data in a binary form

```
(data->bytes x)        : (poly ((t type)) (subr pure (t) bytevector)),  t frozen data
(bytes->data T b)      : a form: T's value, or (sum bad k)
```

A specified, versioned encoding of frozen data (the kinds
`(identity-of T)` compares by structure: numbers, characters, strings,
`utf8`, bytevectors, symbols, products, sums, lists, datatypes,
recursive ones too): tagged, length-prefixed, no addresses, so the same
value gives the same bytes everywhere, and `(bytes-fingerprint
(data->bytes x))` is a fingerprint of `x`. Decoded by the runtime in one
pass, its strings sliced or copied as you choose. kc's values are its
own datatype (a datum with its file and place), so a typed form, not a
`datum` one, is what kayak needs. This is the largest of the six; if
`.fasl`'s heap images could carry a single value, that may be the way.

## 6. Later, for a resident compiler: a local socket

A `kc` that finds a running server for its database and asks it, rather
than opening the database itself (as Bazel and Gradle do): Unix-domain
sockets, `listen-local`, `accept`, `connect-local`, reads and writes as
the process ones are. kayak will measure whether a resident `kc serve`
is the larger gain before asking for this; listed so you see where the
others lead.

## What kayak does meanwhile

- Uses what FX-26 has: text read in place as `utf8` (KFX gains the
  `utf8` and `bytes` operations it lacks), its reader walking bytes, not
  a list of characters; `mapping` and `flatarrayof` for the database's
  tables in memory.
- Writes each format so that these slot in: records of fixed width,
  little-endian, so that 1 and 2 make them loads; fingerprints FNV-1a 64,
  so that 3 is the same numbers.

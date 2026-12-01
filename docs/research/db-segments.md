# kayak-db 7: a shard in segments (design, 2026-11-30)

The user, after C628's phase timings: "Okay. Let's do steps 1,2,3 that you
listed", then "No do bigger and slower": (2) a save that costs what
changed, (1) an open that reads the keys it needs, through an index
saved, (3) located text made cheaper; the union of runs at once (C559)
kept working on the new format.

## Why (kc-bench, C628's phases; `perf` of a comment's edit, 1000 procedures)

- A save regenerates its shard whole: `shards-saved` walks every place
  from 0 to `next`, reads each node's record (`db-node-at`), and writes
  every key, value, read and record again as text (`nodes-files`): 15% of
  the run, 80 to 140 ms; `macros` 300, a cold save 2.4 s.
- An open scans its shard whole at the first look-up: every key
  interned (`keys-scanned!`), the other groups' reads, every record's
  offset (`nodes-scanned!`): 14% of the run, ~100 ms of an unchanged
  program's 129 ms load.
- Nothing in a shard's file is stable across saves, so a record cannot be
  copied: the other groups' reads are labelled anew (`@J@`), values'
  offsets moved (`at O L`), the keys' shared atoms labelled anew (`#n=`).

## The format: a shard is a chain of segments

A **segment** is a file of the shard's group, `gMARKHASH.RUN` as now,
self-contained: its own values, keys, reads and records, every label in
it its own (atoms, reads, value offsets), and places (`#L`) the shard's,
which never change. Its first line:

    (kayak-shard 7 NEXT VLEN KIND NAME ...)

`KIND` is `whole` (every node of the shard, as kayak-db 6's one file) or
`delta` (only nodes changed since the segments it names were written).
`NAME`s: its values' own files, and the segments it is made over (a
delta's chain, newest first) or replaces (a whole's).

- **Save** (step 2): a dirty shard writes a `delta` of the nodes changed
  since it was read (each `db-put!`, not a quiet re-verification: as
  today, a quiet change is saved only incidentally), and of new keys:
  its cost is what changed. A record's value goes in the delta whatever
  segment held it (its text is in memory, `v-text`, or read from its
  segment). A **compaction** writes `whole` instead when the chain is
  long (more than 8 deltas, or the deltas' bytes more than half the
  base's): the shard as kayak-db 6 writes it, the chain dropped.
- **Open**: the segments oldest first, each scanned as kayak-db 6's one
  file is, a later record of a place replacing an earlier: as now, but
  over a chain. (Step 1 makes this lazy.)
- **Runs at once** (C559's union): two runs each writing a delta over one
  base, neither naming the other, are two chains; the later delta's
  record of a place wins, and, as before, verification by fingerprints
  settles what either got wrong. (Not by revision, as this note first
  said: two runs at once count revisions from one base, so theirs are not
  comparable; C630.) A delta writes every place past its chain's next, so
  that two that put keys at one place are seen to, the second put in by
  the union. A compaction over both names both.

## The index (step 1, after step 2; kayak-db 8, C631)

A key's record named its texts by labels defined where first written,
anywhere before it in the file, so one record could not be read alone:
kayak-db 8 defines them in an `(atoms #N="TEXT" ...)` table before
`(keys`, and the keys only refer to them. Each segment then ends with
two tables of fixed width and a last line that says where they are:

    (index  HASH19 PLACE8 ...)            by hash: a key text's FNV-1a, sign cleared
    (places PLACE8 KEYAT10 NODEAT10 ...)  by place: its key's and node's records
    (at READS INDEX COUNT PLACES)

An open reads a segment's atoms and its other groups' reads, nothing
else: `db-id` of a key not yet interned binary-searches the chain's
indexes, newest first, reads that key's record to compare its text,
and reads its node (`lazy-node!`); `db-node-at` of a place not yet read
searches the places. A shard is opened so when each segment has its
tables, no other run's file is to be put in, and each delta names the
files after it in its chain (one run's after another's); else it is read
whole, as kayak-db 7 read it (`delta-applied!`, C559's union).

## Kept

- Values' own files (C473), fingerprints, durabilities, the head's form
  (kayak-db 6 heads name no shard: a listing finds them).
- `models/db.qnt` models revisions, durabilities, verification and runs at
  once, not files: unchanged; `tests/kfx/db` and `db-verify` gain a chain
  (saves, a compaction, two runs' deltas over one base).

## Order of commits

1. Segments and deltas written; compaction; the bench's saves measured
   (C629: one commit).
2. The union of runs at once over chains (C630).
3. The index; lazy nodes; the bench's opens measured (C631).
4. (Step 3) located text made cheaper (C632): plain strings written as
   they are, a node's file's text its parent's, a short form for what kc
   alone reads back, a file's text compared by fingerprint.

## What it came to (kc-bench, `plain` 1000, C630 -> C632)

| step | C630 | C631 | C632 |
|---|---|---|---|
| unchanged | 188 ms | 52 | 49 |
| comment | 353 | 249 | 193 |
| body | 672 | 604 | 450 |
| cold | 1131 | 1143 | 890 |

`macros` 300, an unchanged program 301 -> 59 ms (C631). Left: the
per-file digest of forms (an edit sets only the inputs of the forms that
changed), and a changed program's load growing with its chain's deltas.

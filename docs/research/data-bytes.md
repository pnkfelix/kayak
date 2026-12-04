# Data as bytes in kayak: `data->bytes`, `bytes->data`, and the views they need (plan, 2026-12-04)

The user, after the allocation census of a one-body edit (C681: of 214 MB
allocated, ≈ 35-47 MB is db values parsed from text, 5.4 MB datums
written as text): "Do option 2, in its full form. Don't worry about
specializing it to a subset of the types; support everything Fixpt does".

Fixpt's specification: `docs/fx26.md`, "Data as bytes" (b8a6074b,
91d966cc; pinned since C681) and "A slice" (views, `TODO.md` §310 there).

## What Fixpt has that KFX lacks

1. **Views of bytes.** `data->bytes` gives `(sumof (data bytes) (cyclic
   unit) (gensym unit))`, `bytes` being `(bytesof const)`; `bytes->data`
   takes a `(bytesof r)`. KFX has no `bytesof`: no type, no subtyping
   `(bytevectorof r) <: (bytesof r)`, no `bytes-length`, `bytes-u8-ref`,
   `bytes-slice`, `bytes=?`, `bytes->bytevector`, nor the multi-byte
   `bytes-…-ref` (C674's "not yet"); and the readers Fixpt widened to a
   view (`bytevector-copy`'s and `-copy!`'s source, `bytes->utf8`,
   `write-file`, `write-file-unflushed`, `append-file`) take KFX's whole
   bytevector.
2. **The forms.** `(data->bytes T x)` and `(bytes->data T b)`, read as
   `((proj %data->bytes T) '(0) x)`, the checker making the first operand
   `T`'s *data description* (codes in `fixpt_runtime::data`'s comment);
   refused for a mutable or abstract part.
3. **The runtime.** Fixpt's `fixpt-runtime/src/data.rs` (Rust, ~1000
   lines: numbering parts by structure, hashed; references back; a
   reader with its own stack, every byte checked) and
   `fixpt-fx26/src/eval-data.fx` (FX-26, its evaluator's: the same bytes
   and offsets).

## kayak's way

- **`(bytesof r)` is kayak-rt's `BytesAt` too.** A word to a whole
  bytevector (kind 4) or to a `bytes-slice` object (kind 52, Fixpt's: a
  frozen bloblet, fields owner, start, end; a slice of a slice the first's
  owner's). `BytesAt`'s `len` and `cells` look at the kind. So the
  subtyping needs no conversion in the Rust kfx writes (as a sum of fewer
  tags is the very `Sum` of more, C409), and a view held in a datatype is
  a Fixpt word as any value (the user's rule, "Fixpt words in the heap").
- **The checker**: `(bytesof R)` a data type `%bytesof`, `bytes` its
  `const`; `fits` takes `%bytes r` below `%bytesof r` (the region the
  same, invariant). The primitives' types Fixpt's.
- **`data->bytes`/`bytes->data` in kayak-rt**: Fixpt's `data.rs` ported
  (`fixpt-source` mark), over kayak-rt's words, which are Fixpt's layout
  (C506): the same bytes, the same offsets of a byte found wrong.
- **The engine and tier 1**: their own heaps (the word machine's, tier 1's
  `cells/heap.kfx`): the views and the two forms by Fixpt's `eval-data.fx`
  ported to KFX.
- **kc's native back end**: not this plan (it has no bytevectors past
  `bytevector-u8-ref`).

## Order of commits

1. Views of bytes: KFX's checker and primitives, kayak-rt's slice object
   and `BytesAt`, the widened readers; the engine and tier 1. Fixpt's
   `run/views.fx` (its bytes part), `run/byte-ints.fx`,
   `native/byte-int-edges.fx` run.
2. `data->bytes` and `bytes->data`: the forms and data descriptions in
   the checker; kayak-rt's port of `data.rs`; the engine's and tier 1's
   of `eval-data.fx`. Fixpt's `run/data-bytes.fx` runs; kfx-io tests.
3. kc's database: its values (`v-data`, C659) written as `data->bytes` of
   kc's datum type in segments and values' own files (kayak-db 10), read
   back by `bytes->data` with no text; `fsum`, the check's memo,
   `db-get-data`'s values first. Measured: the census, kc-bench.

## Decisions in step 2 (2026-12-04)

The user, correcting: "support everything Fixpt does for it" (all of
`data->bytes`'s types), as read.

- **Encoding is generic, decoding typed.** kayak-rt's objects are Fixpt's
  layout but for one field: a sum keeps its payload's Rust type
  (`SumDesc`), which every typed read checks (`sum_payload`), and all sums
  are one Rust type, `Sum`. So `data->bytes` reads a value's words, as
  Fixpt's `data.rs` reads its heap's, by the data description alone; but
  `bytes->data` cannot make a sum or a datatype's value from the
  description: kfx writes a decoder for `T` at each `(bytes->data T b)`,
  of kayak-rt's readers (a tag, an integer in LEB128 within a width's
  range, text, a reference), each sum's arm made at its payload's type
  (`sum_of`), each datatype's value by its constructor. As the user
  wants the Rust kfx writes to read as a transcription.
- **References read again.** A reference to an earlier part is decoded
  from that part's bytes again, at the type where the reference is read
  (Fixpt checks a reference against that type; kayak's representations
  differ by type where Fixpt's do not). KFX has no `eq?`, so no program
  sees that the part is not one object.
- **KFX's checker has no key description yet** (its `identity-of` takes
  keys by identity alone, C634): the data description is written anew,
  after Fixpt's `key_desc` and `desc_syn` (`keys.rs`).

## Step 3 (C686)

kc's datum values as bytes: kayak-db 10 (`docs/research/db-binary.md`,
its section of that name). Queries no faster by reading bytes for text;
the gain is the save's, once kc's forms are each a value of its own.

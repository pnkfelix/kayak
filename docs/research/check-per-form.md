# The check as a query a form (TODO §75, C5 revised)

The user, 2026-12-05, of C5's stage 2: "I think we continue C5 stage 2.
It's the option that actually *scales*, right?"; then, shown what else
grows with the program, chose this design over stage 2 as written
(docs/research/check-lookup.md, whose stages 1 and 2a are C700 and C707).

## Why

A body edit of kc-bench's plain program, profiled at C707 (ms; the rows
overlap, collection runs within the rest):

| part | 1000 forms | 5000 forms |
|---|---|---|
| the check | ~20 | ~145 |
| └ the forms before the edit made again (`change-applied`) | ~6 | ~36 |
| └ the memo store's lookups | ~6 | ~52 |
| └ every stub's summary read (`stubs-read`) | ~4 | ~38 |
| the load (`kc-load-plain`) | ~11 | ~111 |
| `objects` | ~18 | ~103 |
| the save | ~5 | ~42 |
| collection | ~36 | ~170 |

Every row grows with the program. The check grows because it is one
query of the whole file. `checked PATH` is one text, every form's found
types and indices, and its only memoization is inside: memos, links and
summaries, each found by walking the forms. Stage 2 as written (a scope
looked up for the first form checked anew) removes the replay and most
lookups, ~60–70 of the 145 ms at 5000 forms. Three things stay a walk of
the program:
- the output, one text of every form's types and indices, which
  `type`, `index` and the refusal read;
- the passes before the forms (datatypes declared, labels compared,
  `shapes-apart`), which need every form, so every stub's summary;
- the forms after the edit, a link each.

## The design

The check becomes queries of the database: each form's own, depending
on the interfaces of the names it mentions. An edit then re-runs its
form's check, and the checks of the forms whose names' interfaces it
changed; the database's early cutoff (a value's fingerprint the same,
nothing after it runs) does what the memos, links and summaries do now.
As rust-analyzer's queries do (salsa, which kayak's database follows).

**Queries** (names provisional):
- `form-summary PATH KEY`: what the passes before the forms need of a
  form, and what other forms' checks need of it without checking it: the
  names it defines, the labels of its products and sums, its datatype and
  abbreviation declarations, the names it mentions. From the form alone
  (C697's summary, as a query).
- `program-scope PATH`: the passes before the forms, from every form's
  summary: datatypes, abbreviations, effects declared, the duplicate
  names refused, `shapes-apart`'s label clashes refused, and the indexes
  a form's check asks of the whole program (names by their mangling;
  `%`-names: conversions, lemmas, relied names). A body edit leaves every
  summary as it was, so this does not run: early cutoff.
- `form-check PATH KEY`: the checker on one form. Its scope: the standard
  scope (C699's), `program-scope`'s, and for each name it mentions,
  `form-iface PATH NAME` of the definition before it (`seen`, C609, says
  which). Its value: the bindings it adds (their codes, as a memo's first
  line is now), its found types, its facts the later stages read
  (indices, module facts), its interface facts (`place-needs`,
  `region-within`), or its refusal's message.
- `form-iface PATH NAME`: the bindings, and interface facts, of `NAME`'s
  definition, from its `form-check`: what another form's check reads of
  it. A body edited, its type the same, leaves it as it was.
- The readers of today's `checked`: `type PATH NAME` from its form's
  `form-check`; `index PATH FILE:POS` from the `form-check` of the form at
  `POS`; the program's refusal, `program-scope`'s or the first form's in
  order that refused, a query over the forms' (each a node read and
  compared, no check run: verified, not made).

**What the checker needs.** Checking one form in a scope built from
interfaces needs what the checker reads of the scope to be by name. The
audit of 2026-12-05 (check-lookup.md) found that so, but for: the names
a new name mangles as (an index in `program-scope`); conversions and
lemmas reached through types, and the relied names (`%`-names, in
`program-scope`); globals named in callees' effects (their interfaces,
asked as the effects are met); modules' members (a module stays checked
whole at first, as a form of its own).

**The checker as it is runs inside.** `form-check` calls the checker as
now, on a scope (`cv`) made of the interfaces: the standard scope,
`program-scope`'s declarations, then the mentioned names' bindings in
their definitions' order, a `%toplevel` marker before the form as now.
`check-top` and `change-of` give its bindings and facts as now.

## Stages

Each exact: the same refusals and messages, types and facts as the
whole-file check, which stays until the last stage, and a mode that runs
both and compares them, in kc-steps and the corpus.

1. **`form-summary` and `program-scope`**: the passes before the forms
   as queries; the check's `stubs-read` and prepasses read
   `program-scope`. Ends the every-stub read.
2. **`form-check` and `form-iface`** for a plain program (C698's: no
   macros, modules, loads, processes); the whole-file check compares.
3. **The readers moved**: `type`, `index`, the refusal from the forms'
   queries; `checked`, memos, links and summaries no longer made for a
   plain program.
4. **Beyond plain**: modules as forms of their own, a KFX-language file's
   restrictions a form at a time (`restrict` asks every fact now),
   expansions.

## Costs to watch

- A node costs ~13 µs to save (C705): three or four nodes a form is
  ~50 µs a form at a cold build, ~250 ms at 5000 forms. A form's nodes
  could share one where they are always made together.
- The refusal over every form is O(forms) at each run, though each step
  is a fingerprint compared, not a check; a program-wide query of the
  refused forms alone would make it O(refusals).
- The load (~111 ms at 5000) and `objects` (~103) grow with the program
  too, and need the same treatment after.

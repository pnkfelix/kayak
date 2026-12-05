# The check's scope by lookup, not by a walk (TODO §75, C5)

The user, 2026-12-05: "start in C1 and C5, in that order". C1 became
C699. This is C5's design and its stages.

## Where it starts

`check-program-memo-fps` (kfx/incr-check.kfx) walks a program's top-level
forms in order (`check-tops-memo`). Each form is checked in the scope the
forms before it made, the `cv`. A form's memo is keyed by
`fnv(form fp, reads-key)`. `reads-key` covers:
- the fingerprints of the bindings of each name the form reads, counted
  at its position;
- the innermost marker of each kind;
- the `where` text;
- the `chain`, a fingerprint of the *ambient* changes before it: effects
  named, and interface facts (`interface-fact?`).

The memo's text holds what the form *added* to the scope: binds, effect
definitions, found types and facts. On a hit, `change-applied` parses that
text and adds it to the `cv`. So checking one edited form of 1000 costs
999 replays and 999 key walks. At C699 on plain 1000, a body edit's check
is ~30 ms: the walk ~16 ms (`change-applied` ~9, `reads-key` ~5), and
the stubs, prepasses and output around it ~8.

The check's result is whole-program, as kc uses it (`check-outcome-of`,
kc/front.kfx). The `checked` node's text is every form's found types,
then `check-indices` of every fact. A KFX-language program is also put
through `restrict` over every fact. So skipping the walk needs the output
assembled without decoding every memo too.

## What a form's check reads of the scope

From an audit of every whole-scope read in check.kfx, check-exprs.kfx,
check-defs.kfx and incr-check.kfx (2026-12-05).

**By a name the form mentions** (fine with a partial scope):
- `scope-bind` (the name index `ix`, markers in `mk`);
- `find-alias`, `find-effdef`, `dt-named?`;
- `%conversion g` and `%lemma f` of a mentioned `g` or `f`;
- `bind-origin`, `refs-in` (`"m n"`);
- the redefinition check of `global`, which needs the binds *before* the
  form;
- the `%toplevel` reads, which are positional but relative to the
  marker's own count;
- `facts-after` reads of `place-needs N` and `region-within N`, whose `N`
  is the callee. These are exactly the interface facts.

**Program-wide**, each needing an index:
1. **Manglings** (`scope-mangled-clash`, from every `with-binds`): the
   names that mangle as a new name does. Index: names by mangling.
2. **Reached through types, not text**: `%down D` (`knot-in`,
   `unguarded?`, `holds-procedure?`, `generative-rep`) and the lemmas
   (`lemmas-of`, all `%lemma *`). Index: conversions by type name; all
   lemmas.
3. **Globals in callees' effects** (`fx-crossing-atom?`,
   `atoms-relied`): the `g:x` of an effect. Index: globals by name,
   reached through effects.
4. **`%relied X`** (`relied-defined`): left by earlier forms that used
   `X` before its definition. Index: relied names.
5. **Module members** (`module-type-of`, `opened`, `reexported`,
   `module-prep`, `loaded-scope`, `standard-scope`): a form names `m`,
   not `m`'s members. Index: members by module.
6. **The prepasses** (`declare-types`, `declare-datatypes`,
   `shapes-apart`): all datatypes, aliases and labels. These already run
   over every form, or stub, each check; they are cheap and stay whole.

**Local** (unaffected): the form's own additions, inner scopes, and
`%size-fact`s.

## The stages

Each stage is exact: the same verdicts, messages and output as the
walk. Each is verified the way C697 and C698 were: kc-steps against a
cold build, and the corpus.

### Stage 1: the output from fragments, and no walk past an unchanged interface

- **Fragments.** Each memo also keeps its form's output fragment: its
  found types as `(n ty)` text, and its `check-indices` lines. The
  `checked` text is then the fragments joined, with no memo decoded for
  it. A KFX-language program, which `restrict` needs every fact of,
  keeps the walk.
- **The suffix.** The walk replays up to the first miss as now, and
  checks it. If the miss's change is the old memo's change, compared as
  text, then every later form's key is unchanged and is a hit. Its
  binds, effect definitions and ambient text are the same; its facts
  may be placed elsewhere, but they reach no key except as ambient. So
  the walk stops there, and the later forms' memos and fragments are
  kept as they were. The change is the old memo's for a body edit, an
  error and its undo.
- Saves the replay and key walk of every form after the edit (half, for
  kc-bench's middle edit), and the output's decoding.

### Stage 2: the prefix by lookup

- **The scope in the db.** After a check, `checked` also keeps the
  top-level scope as indexes:
  - name → the binds' codes, and the form that made each;
  - each of the program-wide indexes 1–5 above;
  - the interface facts by name;
  - the chain and markers before each form.
- **The miss's scope.** The first miss is checked in a `cv` made from
  those indexes, with no replay:
  - the standard scope;
  - the binds of the names it mentions (the summary's walk, C697) and
    of its program-wide reads, each decoded on its own;
  - the ambient chain at its position.
- **Checked against the walk.** A flag makes both scopes and compares
  their verdicts. kc-steps and the corpus run with it before the walk's
  replay is dropped.

### Stage 3: misses after an interface change

A form whose interface changed makes later forms that read its names
miss. Each of those is found from the index (who reads which name, from
the summaries), not by computing every later key. Each is checked in
its own looked-up scope. The indexes are then updated by difference.

## Not yet

- Modules' items (`check-items-memo`) keep their walk until index 5
  covers them.
- E1 (TODO §74, value-keyed mappings) would be a better base for the
  indexes than C696's AVL trees, but is not needed to start.

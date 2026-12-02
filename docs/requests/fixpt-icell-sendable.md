# A request to the Fixpt team: an I-cell holds only what may cross

Status: drafted 2026-12-02 by kayak (K8, its threads: `docs/research/k8-threads.md`,
decision 2), on Fixpt 3d3fb596 (kayak's pin). Not yet sent.

## What we'd like

`make-icell` and `rmake-icell` would bind their `t` as `sendable`, not `type`:

```scheme
(make-icell)    ; (poly ((r region)) (poly ((t sendable)) (subr (alloc r) () (icell t r))))
(rmake-icell r) ; (poly ((p place) (r region p)) (poly ((t sendable)) (subr ... ((place p)) (icell t r))))
```

So every I-cell holds a transmissible value, whether or not it ever leaves
the process that made it. Today fx26.md requires that only of an I-cell that
crosses ("What a process may hold").

`par` and `race` make cells of `(outcome a)` for any `a`, and Fixpt's
evaluator makes cells of any value. They need a cell that holds anything and
never crosses. We'd suggest an internal one, say `%make-local-icell`, with
today's type. It would be used by `processes.fx` and `eval-prims.fx` and not
offered to programs.

## Why kayak wants it

kayak's runtime will run FX-26 processes on several worker threads, each
with a heap of its own. I-cells and mailboxes live in a heap the workers
share. An `icell-put!` *moves* the graph its value reaches into that shared
heap, so `eq?` stays exact and a reader on any worker reads it in place.

Today a cell that never crosses may hold an array or a reference. kayak must
then move mutable objects into the shared heap and keep, for every later
store into them, a barrier that moves what the store reaches. That barrier
is the costliest part of kayak's design, and the hardest to make sound with
many workers. It exists only for cells that, by the rule's own reasoning,
never needed to be shared.

With this rule the shared heap holds only immutable data, besides the
I-cells and mailboxes themselves. Nothing in it is ever written again but
those. Its collection needs no barrier for stores into moved objects.

kayak first tried to decide by type, at each `make-icell`, whether its cell
could cross. That fails: code polymorphic over a `type` binder makes cells
that a caller may instantiate at a transmissible type and send. The type at
the making cannot say. Restricting the cell's contents removes the question.

## What it costs programs

We measured it with a patched clone of Fixpt at 3d3fb596 (the patch is the
rule above plus `%make-local-icell` in `processes.fx` and `eval-prims.fx`):

- **Fixpt's corpus:** of the 959 programs Fixpt accepts today, none is
  refused. Three already refused are now refused earlier, at an I-cell
  holding a continuation or a `goto` procedure.
- **kayak's corpus** (its kc and fx26 tests): of 1,414 accepted programs,
  2 are refused. Both are kayak's own tests of exactly this case, an array
  in an I-cell and a reference in a cell its process keeps.

An unannotated `(listof int)` is frozen and so transmissible. The common
cells (numbers, lists, strings, procedures that only await or send) are
unaffected.

## Globals, for context (no change asked)

Processes may only read globals, and a definition writes a global once, at
its form's end. kayak will move a transmissible global's value into the
shared heap at its definition, behind the barrier across workers that ends
each form. Non-transmissible globals stay in the main heap; a process cannot
name them, since spawn's free variables must be transmissible.

We measured what that moves over Fixpt's 1,458 test programs, as data
reachable from globals at each run's end (code and symbols not counted):
23% of such data overall, 42% without one outlier. Per program it is
bimodal: of the 866 programs with any global data, 333 would move all of it
and 414 none. We mention it because it, with the I-cell rule, means the
shared heap holds only immutable data plus cells and mailboxes.

## What we'd ask you to decide

1. **Whether to adopt the rule.** If you'd rather keep unrestricted I-cells
   for programs, a second, sendable-only cell type would serve kayak too,
   but every cell that crosses would have to be of it, which is today's
   rule restated as a type.
2. **The internal local cell.** Its name, and whether it is ever exposed
   (for example to programs that use `par` directly without processes).
3. **A procedure that reads a global's binding.** `crossing_effect` lets a
   crossing procedure read globals' bindings. We'd like to confirm that a
   procedure reading a global whose value is not transmissible (an array,
   say) is itself untransmissible, so that no process on another worker
   reaches a global kayak left in the main heap.

## What kayak does meanwhile

kc keeps FX-26's present rule (kayak's rule: extensions land in Fixpt first).
Its multi-worker work goes ahead on cells of transmissible values. Until
Fixpt decides, kayak will refuse more than one worker for a program that
makes a cell of a non-transmissible value, rather than build the barrier.

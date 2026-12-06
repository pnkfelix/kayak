# The database marks what an edit can reach (reverse edges)

The user, 2026-12-05: "You can do the reverse edge thing. The popular nodes
problem sounds real (and maybe we could take inspiration from my regional
GC work for a solution there?? Not *every* node can be popular forever
...)".

## Why

kc's database (lib/db.kfx) is salsa's design: a query's node remembers
what it read, and asked again it is verified by pulling. Asking a node
does three things:
- if it was verified this revision, it is current;
- else, by the durability shortcut, if no input of its durability changed
  since it was verified, it is current;
- else each of its reads is made current in turn, and their fingerprints
  compared with those it read.

Each kc run is a new process and revision, and every edit sets an input
of the lowest durability. So asking `checked` walks everything reachable
from it, even when one form changed. The check as queries a form (C714,
`--forms-check`) makes that ~10,000 nodes at 5000 forms, ~25 µs each,
mostly loading nodes from segments. That costs more than the walk with
links it would replace.

The graph says what each node read, not which of those changed. The
loader knows exactly which inputs it set. Marking forward from those
inputs, through each input's readers, reaches only what an edit can
change.

## The design

**A dirty mark a node, kept on disk.** It means that something the node
read, transitively, may have changed since it was last verified.
- **The invariant**: the dirty nodes are closed upward. A dirty node's
  readers are dirty too.
- **Marking.** When an input's value changes (`db-set!` making a new
  revision), its readers are marked, then theirs, stopping at a node
  already dirty: its readers were marked when it was. **Every** mark goes
  on so, whatever made it: a reader kept that no longer reads, a popular
  node's group. The model found that a node marked alone (its readers
  left clean) breaks the invariant: a later change, stopping at it, never
  reaches its clean reader, which keeps a stale value (C715). Inputs set during
  a run, by a query's body, are marked when set, as those set by the load
  before the run are.
- **Asking.**
  - A clean node is current: nothing is read, its reads are not visited,
    and it is not loaded unless its value is wanted.
  - A dirty node is verified as now, by its reads, and its mark is
    cleared when it is current or has run again. Its readers stay
    dirty, which is the invariant.
- **Why it must persist.** A node marked in one run and not asked then
  must still be dirty in the next, whose edit may not reach it. A mark
  only for the run would take it as current, wrongly.
- **New nodes.** A node with no record runs, as now. It joins its reads'
  readers then.

**Reverse edges: who read a node.** They are kept beside a node's reads
(its record's forward edges). When a node's body runs again and its reads
change:
- each read added gains it as a reader, at once, exactly;
- a read dropped need not lose it: a reader recorded that no longer reads
  costs a mark that verification clears, never a wrong value.

So the reverse edges need only be a **superset** of the true readers.
Dropped readers are swept at compaction (a shard written whole), where
every node's reads are at hand.

**Popular nodes, as the regional collector's popular regions** (the
user's thesis, Klock 2011; Coopt's collector, docs/research/coopt-heap.md).
That collector keeps for each region a summary of where it is pointed to
from. A region whose summary grows past S·R entries is waved off as
popular, not summarized entry by entry, and its popularity is decided
anew at the next summarization. Here:
- **A node of more than P readers is popular.** Its readers are kept by
  group (the shard, kc's file), not by node: "some node of group G
  reads it". `ptypes`, `ckeys` and the standard scope are each read by
  every form's `fcheck`.
- **Marking a popular node marks every node of each of its groups
  dirty.** A superset, so sound. It costs what the group holds, which is
  the price of a change that most of the group read anyway: a type
  declared, a form put in.
- **Not popular forever.** At compaction a popular node's readers are
  counted again from the forward edges. One under P (half, so that it
  does not flip back and forth) is kept by node again.

**Storage.** Reverse edges are a table of each segment, as its reads are
(kayak-db 9's `reads` and index). A reader is added by a delta's record
of the node read (its readers since its whole), and a whole save writes
them merged and swept. The dirty mark is a bit of a record's flags.

## What it does not change

- Pulling stays the means of verifying a dirty node, and of early
  cutoff: a dirty node whose reads have their fingerprints is current,
  and one that runs again to the same value leaves its readers marked but
  unchanged when they are asked.
- The durability shortcut stays, for a node marked dirty by an input of
  higher durability that did not change its own durability's (the
  marking is by input, the shortcut by level).

## Revised: a queue, not a closure (C717, C718)

Made (C716), the closure ignored early cutoff: kc's edit changes a form's
`ck`, whose `fpre` every program query (`ptypes`, `pplain`) reads, and which
every form's queries read; so every edit marked the program, though `fpre`
came out as it was, and each node marked was written twice. So:
- **A mark is a queue.** An input's change queues its readers alone.
- **The queue is drained before a clean node is believed**: each queued
  node made current by its reads (run again if one changed), its readers
  queued only if its value changed. Early cutoff stops the marks.
- **In any order**: a reader drained too soon, against a read not yet
  made current, is queued again when that read's value changes; if it
  does not, the reader was right. Lower first only spares work.
- **A queued node takes no shortcut**: not "verified this revision", not
  the durability shortcut. Drained once and queued again in the same
  revision, its read changed after it was verified, which neither says
  (both found by the model).
- **The queue a small list**, kept on disk while not empty, not a bit in
  every record: clearing a mark writes no record.

## The model first

models/db.qnt, extended (`MARKS`):
- each node's dirty mark;
- the reverse edges, derived from the nodes' reads, and on a choice a
  superset (readers kept that no longer read);
- marking on an input's change;
- asking: clean is current.

The properties are the model's own: every value the database gives is the
value a run from scratch gives (`answerIsSpec`), and every node taken as
current by a clean mark is (`cleanSound`). A popular node is modelled as
one whose readers are all nodes, which it marks wholesale.

## Stages

1. The model, its properties checked by Quint's simulator
   (scripts/models.py).
2. The dirty bit and marking from inputs, the reverse edges kept exactly
   (no popular nodes yet), behind a flag, checked by the database's own
   tests (tests/kfx/db, db-verify) and kc-steps.
3. Popular nodes by group; their sweep and re-counting at compaction.
4. On by default, `--forms-check` measured again at 1000 and 5000 forms.

## Revised: barriers (C720)

Drained in any order, a queued node may be run whose read a refusal
makes meaningless: kc's `mfacts-all` past `checked` refused, which pulling
never asks. So:
- **A barrier** is a node of a named query whose value begins with a
  named prefix (kc: `checked`, `"(refused "`).
- **Draining, a node whose read is a barrier or held is held**, its reads
  checked in order so that none past the barrier is made current; its
  readers are held too (else one drained earlier keeps a stale value the
  shortcuts trust: the model's). The drain skips held nodes.
- **Released** when queued again (a read changed), with its held readers;
  asked outside the drain, pulled as before.
- **The cost**: releasing re-verifies the held closure. Where most of the
  program reads the barrier (kc without `--forms-check`) fixing an error
  costs what a pull walk does.

## Revised: released with cutoff (C721)

Releasing every held node to be drained verified the closure a refusal
held: most of kc's program without `--forms-check`. So a node held as a
reader of a held node, while clean (not queued), is clean again when its
held reads are released, if none of its reads is held or a barrier: not
loaded, not verified. A released read that changes queues it then, as any
read does. A node held while queued (a read changed) is queued, as
before. The model's must-fail case (every released reader cleaned) needs a
node queued by one read and held by another.

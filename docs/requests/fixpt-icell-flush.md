# A request to the Fixpt team: I-cell writes visible late, and `(flush)`

Status: asked 2026-12-01 by kayak (K8, its threads: `docs/research/k8-threads.md`,
decision 2), on Fixpt a36fb655 (kayak's pin). Not yet answered.

## What we'd like

Two things, one of meaning and one a form:

1. **An I-cell's write may become visible to other tasks late.** FX-26
   would say that `(icell-put! c v)` is surely seen by its own task at
   once, and by every other task no later than the writer's next
   *flush*, which may be done by the runtime or by the program. Before
   that flush, another task may see the write, or may not yet see it.
2. **A form `(flush)`** that makes every I-cell write its task has made
   visible to every task before it returns. It would sit with
   `icell-put!` and `icell-get` as a form, not a procedure:

   ```scheme
   (flush)   ; unit: every icell-put! this task made, visible to all tasks
   ```

Under Fixpt's own schedulers every write is visible at once, so `(flush)`
would do nothing there, and no program that is correct now would mean
anything different. What changes is what an implementation is allowed to
do.

## Why kayak wants it

kayak's runtime is going multi-threaded (M:N): several workers, each with a
heap of its own, running FX-26 processes and `par` branches. I-cells are
how two workers talk soundly, so every I-cell and every mailbox is made in
a heap the workers share. `icell-put!` *moves* the graph its value reaches
into that shared heap. It does not copy, so `eq?` stays exact, and a reader
on any worker reads the value in place.

A move costs a rewrite of every reference to what moved. That is a
collection's work, and a collection does it anyway. So kayak would buffer
each write and let the next collection of the writer's heap do the move.
The write is visible to other workers once moved, and surely so after a
flush, which is a major collection. On the writer's own worker the write is
visible at once (a read there takes it from the buffer). So a program run
on one worker is Fixpt's turns exactly.

kayak's runtime flushes on its own:
- when a worker has nothing left to run;
- at the end of a top-level form, where fx26.md already has every task that
  can run having run;
- at least every so many time slices, so that a worker that never idles,
  such as a server, never holds a write forever.

So item 1 alone keeps every program live. `(flush)` is for a program that
wants a reply seen *sooner* than the runtime would choose, for example
before a long computation of its own. That is a matter of latency. It is
not needed for a correct answer.

## Why we believe FX-26's meaning is kept

- **A reader waits anyway.** `icell-get` on an empty cell waits for the
  write, and a cell is written once. A late-visible write makes some
  waits longer. It gives no new answer: a reader never sees a different
  value, only the same value later.
- **`pselect`'s `(icell-get c)` arm** is ready once the write is visible.
  Which arm wins already depends on scheduling, and `pselect` is
  `nondet`.
- **Deadlock** ("the program waiting with nothing left to run") stays as
  it is: a worker flushes before it idles. A deadlock is declared only
  after every buffered write has been made visible and woken its
  waiters.
- **`eq?`, transmissibility and `par`'s interference table** are
  unchanged. `(init R)` is still the write. Only when other tasks see it
  is loosened.

## What we'd ask you to decide

1. **`(flush)`'s effect.** It must not be dropped as dead code. It must
   not move before a write its task made. We would suggest a new atom,
   `flush`, which has no region (like `spin` and `nondet`) and which no
   masking removes. An optimizer would keep it in order with every
   `(init R)`. Against `par`, it would interfere with nothing: two branches
   flushing never change an answer. You may prefer to give it an
   existing effect instead.
2. **An I-cell written twice.** fx26.md says a second write is an error.
   Fixpt fails the second writer at its `icell-put!` ("an i-cell written
   twice"). With buffering, two workers' writes to one cell are seen to
   clash only when the second is moved, at a collection after both
   `icell-put!`s have returned. We would ask that FX-26 allow:
   - the error to be reported late, no later than the second writer's
     next flush;
   - the error to be reported to either writer when the two writes come
     from different tasks.

   It is still an error, and still ends the program as it does now. Only
   when and where it is said would change. kayak has not yet settled
   which writer it reports. We'd like to know what FX-26 allows before we
   choose. (`race`'s fill-if-empty, which never errs, is not affected.)
3. **Whether `(flush)` should also cover `send`.** kayak's messages are
   copied into the shared heap at once, not buffered, so we do not need
   this. A future implementation might want the same freedom for
   mailboxes. That is your call.

## What kayak does meanwhile

Nothing in FX-26's surface. kayak's runtime builds the buffered writes with
its own flushes (item 1 is what it relies on), checked at one worker, with a
stress mode that moves every buffered write at every collection. kc does not
accept `(flush)` until it is in Fixpt and kayak's pin moves to include it
(kayak's rule: FX-26 extensions land in Fixpt first). If you decide against
item 1, kayak will move at every `icell-put!` instead, rewriting every reference
to what moved at each write rather than once per collection. We would
rather not.

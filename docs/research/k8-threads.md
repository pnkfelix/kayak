# K8: FX-26's processes on threads (decided 2026-11-30)

The user, after a survey of where kc stands against Fixpt (2026-11-30):
"Can we try to Settle the K8 threading and heap model now?" Four
questions were put, and the user took each recommendation. This note says
what was already settled, what was decided, and the steps.

## What was settled before

- **The yardstick** (Fixpt's `docs/fx26.md`, "Concurrency"): a program
  means the same whether its processes take turns under one scheduler or
  run on threads of their own, each with a heap of its own. No rule
  relies on turns, a process never sees another's mutable data, and the
  one nondeterminism is said in the types, `nondet`. A top-level form
  ends when every task that can run has run: under threads, a barrier.
- **The heap** (TODO §54 step 4b, C511 to C590; `incremental-gc.md`):
  - a heap per OS thread, each collected by its own thread alone;
  - generations, with a barrier before the store;
  - incremental majors (Yuasa's snapshot at the beginning);
  - evacuation by remembered set summarization (Klock 2011);
  - what crosses threads is copied into fragments, which the receiver
    adopts;
  - constants and interned symbols in an immortal area;
  - symbols in one table the process shares (C467).
- **kc's processes** (C544): Fixpt's own scheduler, `fx26:processes.fx`,
  over `%sched` (`kayak_heap::sched` since C575), green threads on one
  OS thread, preempted by fuel. The cells machine and the engine share
  that `%sched` (C576, C577).
- **kayak-rt's processes** (KFX compiled to Rust, C101 and C102): each an
  OS thread or a future on `kayak-sched`; their I-cells and mailboxes
  leaked, never freed (`leak_shared`).

## What was decided

1. **M:N, a heap per worker.**
   - One worker OS thread per core, each with its own kayak-heap heap
     and its own `%sched` state and run queue.
   - A process lives on the worker that spawned it, placed at its spawn.
   - An idle worker takes a *parked* process from a busy one by copying
     it over: its continuation and what it reaches, by the fragment
     copier, as a message crosses.
   - A worker's collection pauses only that worker's processes, which
     are its green threads.
   - Rejected:
     - A heap per process (Erlang's): it would turn kayak-heap's "a heap
       is a thread's" into "a process's", a rework, with a 32 KB page
       per process.
     - A thread per process: it doesn't scale to many processes.
   - Fixpt's transmissible rule keeps a heap per process open as a later
     choice: nothing a process can write is reachable by another.
2. **A shared heap, collected, of identity-bearing objects.**
   - I-cells and mailboxes (addresses) have identity, and messages share
     them, so they live outside every worker's heap. They live in one
     shared heap, which points into no worker's heap. An I-cell's value
     is kept in a fragment of its own, as now.
   - **Amended (2026-11-30, C633): which I-cells, by type.** FX-26 lets an
     I-cell that never leaves its process hold anything (`(make-icell)` is
     `(icell t r)` for any `t`): a reference, an array, where `eq?` is
     exact, so a copy of its value would change an answer at one worker.
     But an I-cell may cross into another process only if its values are
     transmissible (fx26.md, "What a process may hold"), and copying
     those is sound (`eq?` of immutable data may say `#f` of a copy). So
     the checker settles each `make-icell`'s type with its definition's
     (`settle-facts`): `icell-shared` if its values are transmissible (a
     concrete transmissible type, or a binder of kind `sendable`), made in
     the shared heap, its value copied into a fragment at its fill; else
     made in the worker's heap, as Fixpt makes it, its value shared. No
     I-cell is promoted later: one that may cross is shared from its
     making. (The user, of the alternatives, promoting on crossing or on
     each fill: I-cells are how processes on two workers answer each
     other, so the shared case is the common one, not a rare one.)
   - A `par` branch on another worker may fill a local I-cell of its
     maker's (decision 4: the maker's heap held, read in place): `par`'s
     step (5) says how.
   - Its collection is a cycle across the workers. Its roots are each
     worker's pointers into it: the barrier's store buffer, the stacks,
     and the `%sched` states.
   - First stop-the-world at a safepoint of every worker. Then
     incremental, and moving per the thesis (the memory "Shared heap may
     move"): no address an identity or a hash.
   - Procedures in a message are copied, not shared: their environments
     are transmissible.
   - The same heap replaces kayak-rt's `leak_shared` I-cells and
     mailboxes.
3. **Frozen data copied, as Fixpt does** (Fixpt's `processes.md`, H3: a
   message's copy costs as much as its switch at about 50 cells).
   - Frozen data is copied on send, spawn and `par` like any data.
   - Sharing it is unobservable, since frozen data has no identity a
     program tests. It waits for a measured program that needs it, then
     goes past a size into the shared heap (TODO §55).
4. **`par`: the worker yields, its heap held.**
   - While a process's `par` runs, its worker gives its other runnable
     processes to idle workers (as 1's migration).
   - It moves nothing of its heap meanwhile: no minor collection, no
     evacuation. Marking may go on.
   - The branches run as tasks on other workers and read the maker's
     data in place, as kayak-rt's `par` does with the maker's thread
     waiting.

## What follows from it

- **Tasks** are numbered across workers: a worker's number and its own.
  A send to a process on another worker copies the message into a
  fragment and pushes it on that worker's queue of arrivals (many
  writers, one reader). The receiver adopts it at its `%sched`'s next
  poll. A send within a worker copies within its heap, as Fixpt's
  `copy_within` does.
- **A top-level form's end** is a barrier across the workers: every
  worker idle, its run queue empty, nothing in flight.
- **Monitors and groups** across workers: a failure is a message, so it
  crosses as a message does.
- **Timers and I/O** are per worker. I/O parks the task, not the worker
  (C547).
- **Code freed while it may run** (TODO §55 item 8): every worker's
  stacks are roots of code.
- **The check**:
  - Fixpt's answers stay at one worker, Fixpt's turns exactly.
  - The processes corpus also runs at N workers. A program whose
    top-level effects have no `nondet` must give the same answers there;
    the rest must not fail.
- **kc's own compiler** (KFX compiled to Rust) keeps kayak-rt's threads
  until kc compiles itself (one-runtime step 5's `Task` trait, kc atop kc).

## The steps, each a commit with its tests

1. **The shared heap, one worker.**
   - Which I-cells (C633): the checker's `icell-shared`, kc's `%sched`
     operation 107 (`MAKE_SHARED_ICELL`), made as before until the space
     holds them.
   - kayak-heap's `shared` space, holding I-cells and mailboxes.
   - kc's shared I-cells and mailboxes made there, and kayak-rt's
     `leak_shared` ones too.
   - Its collection stop-the-world from every thread's roots, checked by
     the verifier: nothing in it points into a thread's heap, and every
     pointer into it is found.
2. **`%sched` per worker, tasks numbered across workers**, still one
   worker. The form's end as the barrier it will be.
3. **Workers**:
   - `KAYAK_WORKERS`, 1 by default;
   - spawns placed;
   - sends, I-cell fills and wakeups across workers, by fragments and
     arrival queues;
   - the processes corpus at N workers in the check.
   - TODO §55 items 4, 5 and 6 with it: a run's output, a built
     program's states, a heap per run.
4. **Migration**: an idle worker takes a parked process, copied.
5. **`par`**: the worker yields and holds its heap, and the branches run
   on others.
6. **The shared heap's collection incremental**, then moving.

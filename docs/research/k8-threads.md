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
2. **A shared heap, collected: I-cells and mailboxes, and what a write
   puts in them, moved there.** (Revised 2026-12-01; the first version
   and its amendment are below, superseded.)
   - **Every I-cell and mailbox is made in the shared heap**, which points
     into no worker's heap. No rule by type decides it (C633's
     `icell-shared` is to be reverted: polymorphic code makes cells whose
     crossing no type at their making can say).
   - **A write moves, it does not copy.** `icell-put!` moves the graph its
     value reaches, what is not shared already, into the shared heap; its
     old places forwarded, every reference rewritten. So identity is kept:
     `eq?` stays exact, on mutable objects too, and a value is read in
     place by any worker. A transmissible value is immutable, read by
     many; one that is not is reachable from its own process alone (a
     cell of it cannot cross), so its being moved changes nothing a
     program sees.
   - **Writes are buffered** (the user's): a write is enqueued, not moved
     at once, and is moved by a collection, which rewrites every
     reference anyway: the move's fix-up costs nothing past it. A write
     may become visible to other workers at any point after it (any
     collection before a flush may move it; a minor one, where what it
     reaches is young), and is surely visible after a **flush**, which
     does a major collection.
     - **On its own worker a write is visible at once**: a get there
       finds the value in the buffer, a wait there is woken at the write,
       as now. So one worker is Fixpt's turns exactly.
     - **The runtime flushes** when a worker has nothing to run, before it
       idles, and before a deadlock is declared; and at most every so many
       slices, so that a worker that never idles (a server) holds no write
       for ever (`docs/fx26.md`, "When a write is seen: `flush`", Fixpt's
       3d3fb596).
     - **No barrier at a form's end** (the user's, 2026-12-02: "it's okay
       for the visible effects to occur late"; "It's concurrency, it's non
       deterministic": the schedule is kayak's to choose, Fixpt's order one
       of many, no request needed). A placed process's output, sends and
       fills may come after the form that spawned it. Every worker quiet
       only before a deadlock is declared, and at the run's end, so that
       nothing a process would do is lost. fx26.md's "a form still ends with
       every task that can run having run" (from kayak's flush request) is
       Fixpt's schedule, not kayak's.
     - **`flush`, FX-26's standard procedure** too (the user's: both), for
       a program that wants its writes visible sooner. Proposed to Fixpt
       first (`docs/requests/fixpt-icell-flush.md`); Fixpt made it a
       procedure, `(subr flush () unit)`, not the form asked for, its effect
       the atom `flush`, no region, never masked; a no-op under its
       scheduler. kc's since C634, a no-op at one worker.
     - Until it is moved, what a buffered write reaches is held by the
       worker (the buffer a root), as a local value is.
   - **A promoting barrier.** A store of a worker's object into a shared
     one (a moved mutable object, written by its process) moves what the
     stored value reaches too; buffered as a write is, the stored value
     held meanwhile. Meanwhile that shared slot points into the worker's
     heap: the invariant is "nothing in the shared heap points into a
     worker's heap, but the slots in that worker's buffers", which that
     worker's collections take as roots (rewriting them where what they
     point to moves) and no other worker can reach (only a non-transmissible
     object is written, so only its own process holds it).
   - **Mailboxes**: a message is copied, as Fixpt copies it, into the
     shared heap now, on its mailbox's queue; taken, it is read in place.
   - **Waiters** are tasks, of their worker's heap: kept in each worker's
     `%sched` state, by the cell or mailbox they wait on, not in it. A
     flush wakes, on each worker, the waiters of what it made visible.
   - **A cell written twice by two workers**, found only when the second
     write is moved: settled by FX-26 (Fixpt's 3d3fb596). The writer whose
     value the cell does not keep fails, at its `icell-put!` or no later
     than its next flush; the other, and every reader, sees the value kept.
     Which is kept may differ from run to run. So the move that finds a
     cell full keeps the first value moved and fails the task whose write
     it was moving.
     - **Claimed at the put** (the user's, 2026-12-02, of the two ways
       out of the clash with "on its own worker a write is visible at
       once"): a cell's state is one word, *empty*, *claimed by worker W*
       (its value not yet moved, in W's buffer) or *full*. An `icell-put!`
       claims the cell with one compare-and-swap from empty; if the swap
       fails, the cell is claimed or full already and this writer fails at
       its put, as Fixpt finds the clash. So no two tasks can have seen two
       values. A get or wait on W of a cell claimed by W reads W's buffer;
       on another worker a claimed cell is empty (it waits, and the flush
       that moves the value wakes it). `race`'s fill-if-empty (the engine's
       operation 34) is the same swap, its failure ignored. The swap is
       almost never contended (a cell is written once). Rejected: a get on
       the writer's worker waiting for the move, which breaks the rule.
       The move that finds the cell full, above, then cannot happen; the
       move only sets *claimed* to *full*.
   - **Its collection**: a cycle across the workers, its roots each
     worker's pointers into it (the barrier's store buffer, the stacks,
     the `%sched` states, the write buffers). First stop-the-world at a
     safepoint of every worker; then incremental, and moving (the memory
     "Shared heap may move": no address an identity or a hash). It holds
     mutable objects, written by their own process alone: the barrier
     tells its incremental marking of each store.
   - Procedures a write reaches are moved with what they reach (their
     environments); a message's are copied.
   - The same heap replaces kayak-rt's `leak_shared` I-cells and
     mailboxes.
   - **Globals** (2026-12-02, the user's: not every global shared, and
     uniform at any number of workers). A process only reads globals, and
     a definition writes its global once, at its form's end. So a
     transmissible global's value moves into the shared heap at its
     definition, at one worker too (its cell written after: a process on
     another worker reads the value moved, or the global not yet defined;
     with no form-end barrier, which is the schedule's, as a read of an
     undefined global's is at one worker); the rest
     stay in the main heap, which no process can name (spawn's free
     variables are transmissible). No change to FX-26. Measured over
     Fixpt's 1,458 test programs (a census in a scratch clone of the pin,
     data reachable from globals at the run's end, code and symbols not
     counted): 23% of it moves, 42% without one outlier; per program
     bimodal, 333 programs all, 414 none, of 866 with any. Fixpt plans
     (told the user, 2026-12-02) a procedure sendable only if all it can
     reach is: what it captures, its parameters and result, and the
     globals it reads, globals treated as captured variables. Then a
     process on another worker reads only globals that moved; kc takes it
     when the pin moves, and till then only kayak's own tests run at more
     than one worker, kept within it.
   - **An I-cell holds only what may cross** (asked of Fixpt:
     `docs/requests/fixpt-icell-sendable.md`): `make-icell`'s `t` of kind
     `sendable`, an internal cell of any value for `par`, `race` and the
     evaluator, which never crosses. Then the shared heap holds immutable
     data besides cells and mailboxes, and the promoting barrier above is
     not needed. Measured: none of Fixpt's 959 accepted programs refused;
     2 of kayak's 1,414, both tests of this very case. Until Fixpt
     decides, more than one worker is refused for a program that makes a
     cell of a non-transmissible value.
   - **Superseded (kept for the record):**
     > - I-cells and mailboxes (addresses) have identity, and messages share
     > them, so they live outside every worker's heap. They live in one
     > shared heap, which points into no worker's heap. An I-cell's value
     > is kept in a fragment of its own, as now.
     > - **Amended (2026-11-30, C633): which I-cells, by type.** FX-26 lets an
     > I-cell that never leaves its process hold anything (`(make-icell)` is
     > `(icell t r)` for any `t`): a reference, an array, where `eq?` is
     > exact, so a copy of its value would change an answer at one worker.
     > But an I-cell may cross into another process only if its values are
     > transmissible (fx26.md, "What a process may hold"), and copying
     > those is sound (`eq?` of immutable data may say `#f` of a copy). So
     > the checker settles each `make-icell`'s type with its definition's
     > (`settle-facts`): `icell-shared` if its values are transmissible (a
     > concrete transmissible type, or a binder of kind `sendable`), made in
     > the shared heap, its value copied into a fragment at its fill; else
     > made in the worker's heap, as Fixpt makes it, its value shared. No
     > I-cell is promoted later: one that may cross is shared from its
     > making. (The user, of the alternatives, promoting on crossing or on
     > each fill: I-cells are how processes on two workers answer each
     > other, so the shared case is the common one, not a rare one.)
     > - A `par` branch on another worker may fill a local I-cell of its
     > maker's (decision 4: the maker's heap held, read in place): `par`'s
     > step (5) says how.
     > - **Found after C633 (2026-12-01), step 1 paused, the model to be
     > rethought (the user's choice):** the type at a `make-icell` cannot
     > always say whether its cell will cross. Code polymorphic over a
     > binder of kind `type` (Fixpt's `par` and `race`, `(icell (outcome
     > a) @par)`) makes a cell C633 counts local, which a caller may
     > instantiate at a transmissible type and send. So a copy that
     > crosses may meet a local cell (and procedures, which today's copy
     > shares), and a cell would have to be promoted then; `eq?`, exact on
     > I-cells, would tell the promoted cell from its old local object.
     > C633's `icell-shared` is then an optimization at most, not the rule.
     > - Its collection is a cycle across the workers. Its roots are each
     > worker's pointers into it: the barrier's store buffer, the stacks,
     > and the `%sched` states.
     > - First stop-the-world at a safepoint of every worker. Then
     > incremental, and moving per the thesis (the memory "Shared heap may
     > move"): no address an identity or a hash.
     > - Procedures in a message are copied, not shared: their environments
     > are transmissible.
     > - The same heap replaces kayak-rt's `leak_shared` I-cells and
     > mailboxes.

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
- **A top-level form's end** is no barrier across the workers (revised
  2026-12-02, the user's; decision 2, "No barrier at a form's end"): only
  a deadlock's declaring and the run's end wait for every worker idle,
  its run queue empty, nothing in flight.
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

1. **The shared heap, one worker** (revised 2026-12-01, decision 2):
   - C633's `icell-shared` reverted: every `make-icell` and mailbox made
     in kayak-heap's `shared` space (kc's, then the engine's and the
     cells machine's, which share `%sched`).
   - A put's claim, one compare-and-swap of the cell's state (decision
     2, "Claimed at the put"); `race`'s fill the same swap.
   - Writes buffered; a collection moves what they reach into the shared
     space, forwarding and rewriting; a get or wait on the writer's own
     worker served from the buffer.
   - The promoting barrier.
   - The runtime's flushes (one worker: at a form's end, and as it would
     idle); `flush` (C634 took it, a no-op until now) doing one.
   - The shared space's collection, stop-the-world, checked by the
     verifier: nothing in it points into a thread's heap, and every
     pointer into it is found.
   - A stress mode: every collection moves every buffered write, so that
     the moves run in the check at one worker.
   - **Its commits** (planned 2026-12-02, after reading kayak-heap):
     a. C633's rule reverted (C636).
     b. **The claim and the waiters out of the cell** (C637) (`sched.rs`, every
        host: kc's, the engine's, the cells machine's). An I-cell's
        `full` field is `#f` (empty), a worker's number (claimed by it,
        its value not yet moved) or `#t` (full). A put claims it by one
        compare-and-swap, to its worker's number (`Host::worker`; a
        guest, which has no buffer, to `#t` at once); `full?`, `get` and
        a wait take a claim of their own worker's as full; a flush (kc's
        operation 107, `flush`; the runtime's at a run's end and before it
        idles) makes its worker's claims full. Waiters kept in
        the `%sched` state, by cell (exact roots, as its other values
        are), not in the cell, so that a shared cell holds nothing of a
        worker's heap but its buffered value. At one worker no answer
        changes.
     c. **The shared space** (C639; kc's runtime first; `space.rs`, `collect.rs`):
        pages of no worker's (an owner of their own, as a fragment's),
        bumped under a lock; `make-icell` and mailboxes made there; the
        barrier, given a slot of a shared object and a value of a worker's
        heap, puts the slot in the worker's **buffer**, which the worker's
        collections take as exact roots. The invariant, checked by the
        verifier: no slot of the shared space points into a worker's heap
        but one in that worker's buffer. At one worker the shared pages
        are collected with the worker's major (stop-the-world being one
        worker stopping), copied into shared pages. Nothing is moved into
        the space yet: a value stays where it was put, buffered.
        (As made, C639: a page bit, `shared`, on the worker's own pages,
        bumped apart (`space::shared_words`); never from-space nor an
        evacuation's candidate; a major collection marks there in place
        and sweeps, a page of nothing reached freed; a cycle's snapshot
        holds them. The buffer of slots and its verifier wait for d,
        whose moves are what use them. A claimed cell is held by the
        worker's claims till a flush, so a program that never idles keeps
        each, its value too: d's collections, moving, will make them
        full.)
     d. **The moves** (revised 2026-12-02, the user's: the barrier
        notes each write, and the collections between it and the flush
        promote what it reaches; a flush may force collection work). The
        default major is the incremental cycle (C589), which marks in
        place and evacuates sparse pages at its finish (C585), so no
        copying major is asked for. In four commits:
        - d0. **A built program's roots all exact** (no pins there):
          kc's frames and cells are exact already (C542); the Rust
          frames' words and the spilled registers, ambiguous now, are
          dropped once kc's code is shown to hold no heap value in a
          register across `kc_collect` and its heap routines, and the
          runtime none in a Rust local across a collection. Pins stay
          the in-process runs' (kayak-rt's conservative roots), step 3's
          question. (As made: `roots::exact_stack_roots`. kc's code uses
          no callee-saved register for a value, and pushes what it holds
          before `kc_gc_call`; a built program collects only in
          `heap::lent`, its frames known (an idle slice marks alone). A
          Rust local relied on would be found by the stress mode with
          poison, not by a verifier, which a stale word would fool;
          gc-stress fails a built program whose collections pin a page.
          Before: two or three pages pinned at each major, of some 950
          ambiguous words.)
        - d1. **The buffer, and promotion at a minor**: the barrier puts
          a shared slot given a worker's value in the buffer (exact
          roots); the verifier checks that no shared slot points into
          the worker's heap but a buffered one. A minor copies what a
          buffered slot reaches young into shared pages, not the old
          generation, the buffer first; a copy's field pointing at an
          old object is buffered in turn. A claim is made full once the
          buffer has nothing of its value left (first: once the buffer
          is empty). The first phase passes through an old object of the
          worker's (the user's, 2026-12-02): its young targets copied
          into the space at once, not promoted into the worker's pages
          and moved again by d2, and the object tagged bound for d2, not
          passed through again.
          (As made, C641: the buffer is gathered at each collection's
          start, the remembered set's slots on shared pages with it, so
          the barrier is as it was. A minor's first phase runs after the
          pins and before every other root; what it leaves buffered is
          then a root (a young large object only a shared one reaches,
          kept). A major keeps the slots of objects it reached; a cycle's
          finish too, a page not the snapshot's live by its rule; both
          forget the tags. A claim carries the collection count at its
          put, and an operation of `%sched` makes full each claim made
          before the last collection that ended with the buffer empty.
          The verifier checks the invariant at each collection's start.
          200,000 cells in a loop that never flushes, `KAYAK_GC_PAGES=64`:
          500 pages at the most before, 319 now, as with a flush.)
        - d2. **Promotion at a cycle's finish**: a cycle traces from the
          buffer first and tags what it reaches (the writes' old
          graphs), and its marking notes each slot pointing at a tagged
          object (the barrier the stores made during the cycle, as
          evacuation's summaries); at its finish the tagged objects are
          copied into shared pages, the noted slots rewritten. A write
          made during a cycle waits for the next one. What a write
          reaches is never written (Fixpt shares nothing writable), so
          only pointers to it move.
          (As made, C642: `writes_reach` tags at the cycle's start, after
          its minor; the summary of evacuation (C584) gains the tagged
          objects, so that `summarize` notes a slot to one wherever it
          notes one to a candidate's page: the marker's fields, a minor's
          noted slots and scans, d1's first phase. At the finish, before
          evacuation, `promote_bound` copies each tagged object marked,
          not pinned (`pins_now`, evacuation's pins) and kept by no holder
          another thread may write; rewrites the summarized slots, the
          buffer's and the exact roots, then the copies' fields (a field
          left pointing into the worker's heap buffered); and makes each
          original dead (its first word its copy's again, unmarked, its
          fields cleared by the sweep). The verifier checks that no live
          field or exact root points at an original. A large object stays
          buffered; since C645 a minor moves it, in place.)
        - d3. **Flush**: the runtime's flushes (a form's end, as it would
          idle) and `flush` force what is left: a minor, the cycle under
          way finished, and, if the buffer still holds an old graph, a
          cycle run whole. The stress mode (`KAYAK_GC_STRESS`'s
          collections each promoting every buffered write), in the
          check. Mailboxes' messages moved into the space alike.
          (As made, C643: `sched::flush` asks the host to run
          `collect::flush_work` (`Host::flush_collections`; kc's runs it
          as it makes room, its frames known: `heap::collecting`) when a
          buffered slot still reaches a small object of the worker's
          (`flush_due`), and under `KAYAK_GC_STRESS` at every flush: a
          minor, then with incremental majors the cycle under way
          finished and, if a write still reaches an old object, a cycle
          run whole. A flush at a run's end (`heap::done`) forces none:
          no frame of kc's is live there. What no collection moves (a
          large object, a pinned one, any old one under `mark` or `copy`
          majors) stays buffered and its claim is made full all the same,
          which at one worker no one sees. A mailbox's message is a
          shared slot, so it moves as an I-cell's value does.)
     Open for step 3: `KAYAK_GC_MAJOR=mark` and `=copy` majors move no
     old object of a write's (d2 is the cycle's; a copying major's first
     phase would copy onto shared pages its own sweep then frees); in
     process, a write whose graph has a pinned object stays buffered till
     the pin goes; and the tagging at a cycle's start is in its pause,
     its cost the old part of the writes' graphs.
   e. **Sound at many workers** (the user's, 2026-12-02: "I want to
      support multiple workers soundly; I don't want to have to do crazy
      things"): a claim is made full only once the buffer is empty, which
      the flush's forced collections must reach; what stays buffered is
      a fault, not a claim made full all the same. Three steps, each its
      own commit, before step 2:
      - e1. **A large object moves in place**: its pages noted the shared
        space's, nothing copied. (As made, C645: `space::share_large`, a
        set of the shared space's large objects that `in_shared` reads; a
        minor's first phase notes one a write reaches, keeps it if
        young, and takes its fields as a copy's. A copy of one past a
        page's quarter (made by kc's code in a page) is a large object of
        the shared space. A major's buffer keeps a large object's slots
        by its reach; the verifier checks shared large objects' slots.)
      - e2. **Many workers only under the cycle**: the `mark` and `copy`
        majors stay for one worker. (As made, C646: a flush makes full
        every claim if no write reaches the worker's heap after its
        collections (`collect::writes_moved`), else only those made
        before the last collection that left none (`settle_claims`); a
        claim never full with what it reaches still the worker's. One
        the `mark` or `copy` majors never move stays claimed, full to its
        worker alone, which at one worker is all there is. Step 3's
        `KAYAK_WORKERS` past 1 is refused under those majors.)
      - e3. **`kc run`'s program on a thread of its own**, as a built
        program's is: kc's Rust frames (the conservative roots) on
        another stack, so that in process too no page is pinned. (As
        made, C647: `kayak_jit::set_apart`/`apart`, a thread of 64 MB
        made once (`kc-program`), kc's (`kayak_rt::run_native_apart`,
        from kc's `main`): each native call runs there, and what kc gives
        it and takes back (`kc-give`, `kc-output`, `kc-failure`,
        `kc-done`), the runtime's state being that thread's; its heap that
        thread's, its runtime `roots::Exact` (a thread's own host,
        `collect::set_thread_host`; was kcrt's `Built`). Native code
        there that calls a procedure of the host's fails. And the check:
        under the cycle, the roots exact (`Host::exact`), a flush whose
        collections ran asserts no write left unmoved, under the
        verifier; gc-stress fails a program's collection in process that
        pins a page, as a built one's.)
2. **`%sched` per worker, tasks numbered across workers**: dropped
   (2026-12-02, the user's "if you think step 2 is useful"). `%sched`'s
   state is a thread's already (`SCHED`), and Fixpt's `processes.fx` keeps
   none in globals; a task's number reaches no program, and needs a
   worker's number only once a reference to a task crosses workers; the
   form's end is a barrier only once there are other workers. Each went to
   step 3, where it can be tested.
3. **Workers** (the user's "Go ahead", 2026-12-02), seven commits:
   - 3a. **Worker threads, nothing placed**: `KAYAK_WORKERS`, 1 by
     default; past 1, refused under the `mark` and `copy` majors (step
     1e2). Each worker a thread with its own heap and `%sched`, its roots
     exact (`roots::Exact`); in process, `kc-program` is worker 1. Work
     stays on worker 1, the others idle. The form's end the barrier: every
     worker idle, its queue empty. Tests: the task programs at 2
     workers, built and in process. (As made, C648: `sched::workers`,
     `workers_refused`, `this_worker`, `worker_main`; kcrt-core's
     `start_workers` makes threads `kc-worker-N` of a built program's
     stack, at a built program's start and with `kc-program` in process;
     `Kc::worker` this thread's. The barrier where the first worker finds
     nothing left (`timers_wait`): every other worker started and idle.
     kc-steps runs each task program at 2 workers, built and in process,
     against its executable at 1.)
   - 3b. **Arrival queues, spawns placed**: each worker's queue of
     fragments (many writers, one reader); tasks numbered by their
     worker's number and their own; a spawn placed round robin, its
     closure copied into a fragment, adopted at the worker's next poll.
     From here, at more than one worker, no worker sweeps the shared
     space's pages, nor drops a buffered slot of an object it did not
     reach (another worker's roots may reach it): not reclaimed till 3f.
     The processes corpus at 2 workers: a program whose top-level effects
     have no `nondet` gives Fixpt's answers, the rest do not fail.
   - 3c. **Mailboxes across workers**: a mailbox's waiter out of it, into
     its worker's `%sched`; a mailbox its owner's worker's; a send from
     another worker copied into a fragment on the owner's queue.
   - 3d. **I-cell fills and wakeups across workers**: a flush that makes
     claims full tells the other workers, each waking its waiters of
     cells full now; `race`'s fill alike; a monitored group's failure
     crosses as a message.
   - 3e. **Idle and deadlock**: a worker flushes, then sleeps; a deadlock
     only with every worker idle and nothing in flight. Timers and I/O
     per worker.
   - 3f. **The shared space's collection across workers**: stop-the-world
     at each worker's safepoint, marking from every worker's roots, then
     the sweep; 3a's restriction lifted.
   - 3g. **The check**: the processes corpus at 2 and 4 workers, built and
     in process, under gc-stress's modes, timed.
   - TODO §55 items 4, 5 and 6 with it: a run's output, a built
     program's states, a heap per run.
   - **Re-planned (2026-12-02, proposed, not yet started)**: 3b is heavy
     for a placement model (round robin) not meant to last. Instead, in
     Ghuloum's way, small steps each end to end, each driven by a program
     in `tests/kc/workers/` that runs at 2 workers: first a spawned
     process on worker 2 that only ends; then one that sends its maker a
     number; one that fills an I-cell; then globals read across workers;
     each step building only what its program needs. 3c and 3d come
     early this way; 3f last.
   - **Fixpt's hooks for workers, asked and landed** (the user's choice,
     to wait for them: `docs/requests/fixpt-sched-workers.md`; Fixpt's
     3b43f52f, in the pin since C650). A spawn offers the runtime its task
     and its monitor's handler, `%sched` operation 56 (`PLACE`), before
     forking it; `%adopt` forks a task given; `%turn` fires the deadlines
     due, drains, then runs at most one parked task (Fixpt's amendment: a
     process preempted as it spins would never run again on a worker that
     only drains). kayak's 56 answers `#f` until step 3 places a process;
     the placement at first a test mode (each spawn the next worker's, the
     user's), an idle worker taking a process not yet started later.
   - **3.1, a process placed that only ends** (`tests/kc/workers/ends.fx`;
     as made, C651):
     - `KAYAK_PLACE=spread`, a test mode: a spawn the first worker makes,
       not monitored, placed on the next of the others in turn (56 answers
       `#t`). Its task copied whole into the shared space, closures too (a
       spawn's body holds only what may cross, so the copy is sharing);
       the copy on the worker's arrivals.
     - A worker's loop (kcrt-core's `worker_loop`): its state block made
       from the first worker's (its stack's limit, its run's words, its
       heap's, its own; the globals' cells no roots of its collections),
       then `%adopt` and `%turn` called by `kc_call2`, whose addresses
       `kc_gc_init` keeps in the state (words 1224 to 1240; 156 words now),
       turning till nothing is queued, parked or due.
     - The run's end waits for every worker idle, nothing left to take
       (`sched::run_ended`); in the test mode it says how many were placed
       and adopted, which kc-steps and gc-stress check.
     - Past one worker no collection frees a shared page, a shared large
       object or a buffered slot (3b's restriction, here; lifted in 3f).
     - Not yet: a placed process that writes, sends or fails; reading a
       global (none moved into the shared space yet); a failure on a worker
       in process.
   - **3.2, a placed process fills cells its spawner waits on**
     (`tests/kc/workers/fills.fx`; as made, C652):
     - A worker turns while it holds claims, so that a turn's flush (its
       first act) makes its last writes full before it idles.
     - A flush that makes cells full tells the others (`Pool::events`).
     - The first worker, its main task with nothing to run, waits for the
       others (`others_waited`): its waiters of cells full now run; once
       every other is idle with nothing to take and none woke, nothing can,
       and the deadlock is said as at one worker.
     - Not yet: a waiter on a worker but the first (a placed process
       waiting for a cell another fills), a deadline or input waited for
       while another worker runs.
   - **3.3, waits both ways; globals and tasks promoted, not copied**
     (`tests/kc/workers/waits.fx`, a hundred rounds of asks and answers
     between a spawner and a placed process; `captures.fx`, a local I-cell
     the placed process captures; as made, C653):
     - Every worker looks at its waiters at each turn (`timers_wait`); an
       idle worker with waiters wakes at each I-cells made full
       (`worker_next` given the `events` it read before it last looked),
       and turns once.
     - Quiet (`Pool::quiet`, before a deadlock is said and at the run's
       end): every other worker idle, nothing to take, and each with
       waiters having looked since the last cells made full.
     - Found by `waits.fx` under stress: the placed process read the
       globals' values in the first worker's heap, which its collections
       moved under it; and 3.1's copy of a task made a captured I-cell
       another cell. Both now go through promotion (`sched::promoted`): the
       value stored into a pair of the shared space through the barrier,
       then flushed, so that the collections it forces move what it
       reaches, each object kept the same. A spawn placed promotes its task
       (one that could not move is forked here); a global's definition
       promotes its value if its type may cross (the checker's fact
       `shared NAME`, kc's `(%index "%shared NAME" 1)`, its item's value
       given to kc's operation 109, `SHARED`), decision 2's rule.
     - Past one worker only, for now: at one, 109 gives its value back
       as it is (decision 2 says at one worker too; a flush per definition
       costs a minor collection, to be batched first).
     - Not yet: a deadline or input waited for while another worker runs;
       a placed process that writes, sends or fails.
   - **3.4, messages across workers; deadlines on a worker** (a survey
     first, the user's: the 50 programs that spawn, Fixpt's 24 kc runs
     alike and kayak's 26, each placed at two workers; 32 the same, the
     rest failing on sends (7), deadlines (2) and a spinner (1).
     `tests/kc/workers/messages.fx`, a thousand rounds between two placed
     processes; as made, C654):
     - **A send past one worker goes to its worker's outbox**, the message
       copied into the sender's heap as before; the next flush promotes
       the outbox in its collections (each message stored into a pair of
       the shared space through the barrier) and delivers each, in a pair
       of its own of the shared space, under one lock of every mailbox
       (`MAIL`; a mailbox's own word later). The batch is flush's purpose
       (the user's).
     - **A receiver's waiter is its worker's** (`Sched::mail_waiters`, as an
       I-cell's), never the mailbox's, which another worker's sender
       writes: 3.1's mailbox held it, and a sender ran another worker's
       task (`no such task (op 1)`).
     - **Order**: a worker's sends seen before its later puts. Its own tasks
       see its outbox at once (as a cell it claimed is full to it), a local
       waiter run at the send; a flush delivers the outbox before it makes
       claims full; a claim is not settled while a send before it waits
       (`pselect-stop.fx`).
     - **Deadlines**: an idle worker with a deadline waits till its earliest
       (`worker_next`), and is not quiet meanwhile (`Pool::timed`).
     - **A busy worker takes its arrivals between turns** (`worker_arrival`):
       one placed behind a process that spins for ever ran never.
     - **The run's end** waits for every worker quiet or only spinning, with
       nothing queued (`Pool::ended`, `worker_turning`), as one worker's
       run ends with a parked spinner.
     - **The main task's wait** returns on any telling since it last waited
       (`LOOKED`), not only on its own waiters: it waits by looking, and a
       telling between its look and its wait was lost while another worker
       spun.
     - **Globals promoted besides** (both found by the placed programs under
       stress): a module's members kc flattens (`M..N`, the scheduler's own
       procedures every process calls; by name, after the check), and a
       poly `define*`'s closure that may cross (the checker's fact).
     - **Checks**: kc-steps runs each task program placed at two workers
       too; gc-stress runs each placed, stressed and verified, against its
       run at one worker, and the heap's task programs placed.
     - **Debts**: one lock for every mailbox; two processes exchanging on
       one worker take a flush, so a forced minor collection, a round
       (a receiver known to be on the sender's worker could take the copy
       as it is); module members promoted by kc's naming.
     - Not yet: a placed process that writes output or fails; monitored
       spawns placed; input waited for on a worker.
   - **3.5, output and failures of a placed process** (probes first:
     `tests/kc/workers/output.fx`, three thousand lines; as made, C655):
     - A placed process's output, and its failure unmonitored, are as at
       one worker already (its failure ends the run, said as there; what
       the first worker's forms wrote before it may come first, a late
       effect, admissible).
     - A write the descriptor cannot take at once is parked on the worker;
       idle, it went quiet, and the first worker said a deadlock. Now an
       idle worker with I/O parked, or a waiter of the input, is not quiet,
       and waits in one poll of those descriptors and its doorbell (an
       eventfd per thread, `sched::bell`), with its earliest deadline as
       the timeout; each change of the pool rings the doorbells of the
       threads in such a poll (`changed`, `Pool::bells`). No CPU while it
       waits (measured: 0.00 s over two seconds blocked).
     - The first worker's sleep, on its deadlines or its own I/O, watches
       its doorbell too past one worker (`polled_with_bell`): another
       worker's fill or message ends it (`tests/kc/workers/wakes.fx`: 50 ms,
       not its deadline's two seconds). Before, it slept on till its
       deadline.
     - In process (`kc run`), what kc's code writes is the process's one
       buffer, not a thread's (`OUTPUT`): a placed process's output went
       to its worker's own, which no one took.
     - Not yet: monitored spawns placed. A placed process's handler runs
       where it was spawned (Fixpt's `spawn-monitored`: `on-fail` need not
       cross), so the failure is relayed back and the handler called on
       the first worker, which needs the scheduler's code there: a hook
       of Fixpt's, as `%adopt` and `%turn` were. Fixpt's 4372677f (C656)
       has it: `%adopt`'s bool, `%sched` 57 (RELAY) and 58
       (TAKE_RELAYED, by `relayed`, in `main-wait` and `%turn`).
   - **3.6, monitored spawns placed** (`tests/kc/workers/relays.fx`; as
     made, C657):
     - PLACE keeps a monitored process's handler on the spawner's worker,
       rooted in its scheduler by a relay's number (`Sched::relays`); the
       arrival carries the relay. The adopting worker calls `%adopt` with
       `#t`; the group its monitor (35) makes is noted relaying
       (`ADOPTING`, `Sched::relaying`).
     - Its failure taken (37) notes the group's relay; the handler
       `%adopt` gave it relays the message (57), a Rust string, nothing of
       either heap crossing, to `Pool::relayed`, a telling. The spawner's
       scheduler takes it (58) as `(message . handler)`, its own handler,
       and runs it as a failure of its own: `on-fail`'s message sent from
       there.
     - Fixpt's warning: a relay is something to wait for. The first
       worker's wait (`others_waited`) returns on one for it, and an idle
       worker wakes for one (`worker_next`); the telling rings doorbells.
       `relays.fx`: the main task waits, nothing runnable, 50 ms for the
       failure: an answer, not a deadlock.
     - A relaying group that ends without failing releases its relay
       (`Pool::released`), its handler dropped at the spawner's next take.
     - `tasks/icell-claim.fx` at four workers: its two waiters on two
       workers, their sends' order is free (1042 or 1033), as
       `schedules/arrival-order.fx`'s.
4. **Migration**: an idle worker takes a parked process, copied.
5. **`par`**: the worker yields and holds its heap, and the branches run
   on others.
6. **The shared heap's collection incremental**, then moving.

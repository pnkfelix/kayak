# A request to the Fixpt team: a monitored process's failure relayed to where it was spawned

Status: drafted 2026-12-03 by kayak (K8, its threads:
`docs/research/k8-threads.md`, step 3.5), on Fixpt b7396c3a (kayak's pin).
Not yet sent.

## What we'd like

Two small changes to `crates/fixpt-fx26/src/processes.fx`, after the
hooks of `docs/requests/fixpt-sched-workers.md` (your 3b43f52f). Neither
changes what a program means, and under Fixpt's runtime neither does
anything new.

1. **On the worker that runs it, a placed monitored process's group gets a
   handler that hands the failure back to the runtime.** `%adopt` is told
   only whether the process is monitored, not given the handler, which
   stays where the process was spawned:

   ```scheme
   ;; The handler of a group whose own handler is on another worker: the
   ;; failure's message given to the runtime (RELAY), which takes it to
   ;; the worker that spawned the process.
   (define relay (subr any (string) unit)
     (lambda (m) ((proj %sched string unit unit) RELAY m #u)))
   (define %adopt (subr any (thunk bool) unit)
     (lambda (t monitored) (begin (if monitored (fork-group t relay) (fork t)) #u)))
   ```

2. **Where the process was spawned, the runtime's relayed failures are
   taken and handled, as `run-task` handles one.** A procedure that asks
   the runtime for one (TAKE_RELAYED: a failure, `(message . handler)`,
   or `#f`), called once a round by the first task's `main-wait`, and by
   `%turn`:

   ```scheme
   (define relayed (subr any () unit)
     (lambda ()
       (let ((f ((proj %sched unit unit failure) TAKE_RELAYED #u #u)))
         (if (pair? f) (begin ((cdr f) (car f)) (reap)) #u))))
   ```

   In `main-wait`, beside operation 30 each time round; in `%turn`, after
   operation 30.

The operations' numbers and the names are yours.

## Why kayak wants it

Today kayak places only processes spawned unmonitored: `PLACE` answers
`#f` when given a handler. Every other kind now runs on another worker
(kayak's C654 and C655: messages, deadlines, preemption and output across workers; 50 of your
and kayak's programs that spawn behave as at one worker when placed). A
monitored process stays on its spawner's worker, so a supervisor's
workers never spread.

The handler must run where the process was spawned: as
`spawn-monitored` says, `on-fail` need not cross, and it may touch what
only that worker's tasks may. So the failure must come back to that
worker, and the handler run there in a task, with the cancelled tasks
reaped after, as `run-task` does. That needs the scheduler's own code on
that worker at a point where it waits or turns, which only
`processes.fx` has.

What the runtime does between the two halves is kayak's: it keeps the
handler rooted on the spawning worker, knows which placed process each
group on the other worker is, and on RELAY copies the message into the
shared space and queues it for the spawning worker, waking it.

## Why we believe FX-26's meaning is kept

- **Under Fixpt's runtime**, nothing is placed: `%adopt` is never called,
  RELAY never happens, TAKE_RELAYED always answers `#f`. `main-wait` and
  `%turn` do one more operation a round.
- **Under kayak's**, the handler runs with the failure's message on the
  spawner's worker, as at one worker, a little later. The rest of the
  failed process's group is cancelled on the worker that ran it, by the
  runtime, as now. FX-26 leaves when a monitor's message arrives to the
  schedule.

## What we'd ask you to decide

1. **Whether to add the hook**, and in what form.
2. **Where the spawning worker takes relayed failures.** `main-wait` and
   `%turn` cover a first task that waits and a worker that turns. A first
   task that computes without waiting would see the failure when it next
   waits or is preempted. Calling `relayed` in `preempt` too would make
   that sooner, but we don't need it.

## What kayak does meanwhile

Places no monitored process (as now), and goes on with the rest of step 3.

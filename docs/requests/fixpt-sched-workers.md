# A request to the Fixpt team: two hooks in `processes.fx` for a runtime with workers

Status: drafted 2026-12-02 by kayak (K8, its threads: `docs/research/k8-threads.md`,
step 3), on Fixpt 3d3fb596 (kayak's pin). Not yet sent.

## What we'd like

Two additions to `crates/fixpt-fx26/src/processes.fx`. Neither changes
what a program means, and under Fixpt's runtime both do nothing new:

1. **A spawn asks the runtime whether it will run the process elsewhere.**
   `spawn-process` and `spawn-monitored` would offer the runtime the task
   they are about to fork before forking it, through a new `%sched`
   operation:

   ```scheme
   ;; #t: the runtime has taken the task (and, if monitored, its handler)
   ;; and will run it, so this worker forks nothing; #f: fork it here.
   ((proj %sched thunk (oneof false handler) bool) PLACE task handler)
   ```

   Fixpt's runtime always answers `#f`, so its behavior is today's exactly.
   `task` is `(process-task body mb)`, and `handler` is the monitored
   group's (or `#f` for `spawn-process`). The `(settle)` after it stays as
   it is.

2. **An entry by which a runtime runs processes it was given.** Two
   procedures reachable from the module's value (for example
   `(proj %processes %adopt)`), not offered to programs:

   ```scheme
   ;; Fork `task` here, as `spawn-process` or `spawn-monitored` would have
   ;; (fork, or fork-group with `handler`); run nothing yet.
   (define %adopt (subr any (thunk (oneof false handler)) unit) ...)
   ;; Fire the deadlines due, then run every task that can run here, until
   ;; none can (operation 30, then `drain`).
   (define %turn (subr any () unit) ...)
   ```

   Both are a line or two over what the `hide` already has (`fork`,
   `fork-group`, `drain`), which is why we ask rather than reach in.

We'd leave the operation's number, the names, and how they are exported
to you.

## Why kayak wants it

kayak's runtime is going M:N: several worker threads, each with a heap
and `%sched` state of its own (`docs/research/k8-threads.md`, decision 1).
kc compiles your `processes.fx` unchanged, and we want to keep it that way
rather than carry a fork of it. Two things are missing for a worker to run
a process:

- **Where a process goes.** Today `spawn-process` forks on the spawning
  worker, with no point at which the runtime can hand it elsewhere. With
  item 1, kayak copies the task (its closure is transmissible, as spawn's
  free variables must be, so a copy is sound, as a message's is) onto
  another worker's arrival queue and answers `#t`.
- **How a worker runs it.** Only the first task runs the scheduler, and
  `fork` and `drain` are hidden. A worker other than the first has no
  first task of its own: its loop is the runtime's. With item 2, that loop
  calls `%adopt` for each arrival and `%turn` whenever something it waits
  for may have become ready, in a task of its own playing the first
  task's part (its `main?` true).

kayak's policy of placement is its own. At first, a test mode that gives
each spawn to the next worker in turn. Later, an idle worker taking a
process that has not started. Neither needs anything more of `processes.fx`.

## Why we believe FX-26's meaning is kept

- **Under Fixpt's runtime**, `PLACE` answers `#f`, and the code then runs
  exactly as it does now. `%adopt` and `%turn` are never called.
- **Under kayak's**, a placed process is a task that starts later, on
  another worker. FX-26 already leaves when a spawned process runs to the
  scheduler, and a process shares nothing writable with its spawner.
  Every task that can run has still run before the form ends: kayak's
  barrier at a form's end waits for every worker to be idle.
- **A monitored process's failure.** Its handler sends its watcher a
  message. kayak would keep the handler on the spawner's worker and run it
  there when the placed process fails, so the handler need not cross.
  That is why `PLACE` is given the handler separately from the task.

## What we'd ask you to decide

1. **Whether to add the hooks**, and in what form.
2. **The handler's crossing.** If you'd rather the handler be sendable
   (so a runtime could run it on the worker where the process failed),
   `spawn-monitored`'s `on-fail` would have to be checked transmissible.
   We don't need that and would rather not add a rule for it.

## What kayak does meanwhile

Waits (the user's choice): kayak does not patch its copy of `processes.fx`.
The rest of step 3 that needs nothing of this file goes ahead: a state
block per worker, the entry by which a worker calls into kc's code, a
copied closure adopted into a worker's heap, and the globals' cells kept
out of other workers' roots.

# Incremental collection: a design (one-runtime step 6; TODO §54 step 6)

Status: decided 2026-11-28. The user, asked (§54 step 6: "Its design to
the user first; whether in this plan or after, to ask"): **now**, as the
plan's last step; the barrier **snapshot at the beginning** (Yuasa), not
the incremental update first proposed; the minors **kept stop-the-world,
the nursery capped**. The design below is as decided.

## Where the collector is

`kayak-heap`'s collector (C511–C541) is both runtimes': kayak-rt's
(KFX compiled to Rust) and kc's native code's, in process and built.
- **Per thread** (C512, C522): each thread collects its own pages as the
  others run; what crosses threads is transmissible, copied into
  fragments (C519), so no collection reads another thread's heap.
- **Generational** (C516, C522): minor collections of the young pages,
  majors of all; a post-store write barrier (`space::remember`, kc's
  `kc_remember`, C538) records each slot outside the current page that is
  given a heap pointer, a store buffer.
- **Mostly-copying** (Bartlett, C511): the roots are ambiguous (Rust
  stacks and registers, conservatively scanned); what one reaches pins
  its page, nothing on a pinned page moves. The heap's fields are precise
  (Fixpt's words, by their headers), and everything else reached is
  copied, Cheney's queue (C523), a forwarding word left (Fixpt's tag 7).
- **Every collection stops its thread** until it is done. A major comes
  due at three times what the last kept.

Measured now (2026-11-28, `KAYAK_GC_STATS=1`, kfx compiling itself, 2.8 s):
69 collections, 743 ms, mean 10.8 ms, longest 124 ms; 66 minor (551 ms,
22 of them 10 to 100 ms), 3 major (192 ms); 704 ms of it copying, 211k
objects reached and 206k moved a collection. kc building `expander-facts.fx`
(C523): 10.8 s of collection, its longest pause 0.79 s, 22 M objects reached.

So the pauses are of both kinds: the majors' (whole old heap, proportional
to what lives) and the minors' (proportional to what survives a nursery
that grows with the heap). An incremental major alone bounds the first.

## What constrains the design

1. **No read barrier.** kayak-rt's code is Rust reading heap words
   directly (`Cell::get`, slices), and kc's code reads fields in line. A
   collector that needs every read checked (Baker 1978's incremental
   copying, or Brooks' indirection) is out: the reads are everywhere and
   the layout has no word for an indirection (Fixpt's, which every value
   must keep: the memory "Fixpt's formats everywhere").
2. **The write barrier exists, post-store**, at every heap store in both
   runtimes (kayak-rt's `remember`, kc's `kc_remember` after `set` and
   `array-set!`). A barrier that needs the value overwritten (a
   snapshot's, Yuasa 1990) would move every store site to before the
   store; one that needs the value stored (Dijkstra 1978's incremental
   update) is the barrier we have, given one more duty.
3. **Ambiguous roots pin.** Whatever a stack word may reach cannot move;
   a moving step must know its pins before it moves anything (Bartlett).
4. **The heap may move** (the memory "Shared heap may move"): never
   assume a non-moving heap; a moving collector, kept incremental, is the
   intent. So marking may be incremental and non-moving, but space must
   be reclaimed by moving too, in bounded steps.
5. **K8** (the memory "forward-thinking runtime"): incremental from the
   start where the cost is alike; and parallel later (each thread's heap
   its own already, so the design is per thread, no global pause).

## Per thread, as the heap is

There is no shared heap that changes (TODO §54 step 4b's "Publishing,
revised", C518, C519): a message, a spawn's environment, an I-cell's value
cross in fragments, pages of no thread's that the receiver adopts as young
pages of its own; constants and interned symbols are in an immortal area,
made once, never written after nor collected; a `par` branch's pages are
its maker's at the join, an ended thread's the next collecting thread's.
So everything below is per thread, a cycle of each thread's heap, no
global pause: the immortal area needs no marking, fragments are young
once adopted (the minors' to trace), and what another thread may reach of
this one's stays pinned whole, as now. A changing shared heap (step 4b's
(e)) would want a collector of its own, when something needs one.

## The design proposed

**A. Majors: incremental marking, then evacuation in bounded steps.**
- *Start* (a short pause): the roots scanned (ambiguous: stacks,
  registers, owned blocks, kept objects), what they reach shaded grey,
  their pages pinned for this cycle. Marking is then *on*: a flag the
  barrier and the allocator read (kc's in its state block).
- *Marking* in slices, interleaved with the program (not concurrent: one
  thread, its own heap): each slice takes grey objects off a mark stack
  and marks what their fields reach, until a budget of work is spent.
  Marks are the pages' mark bits (`Chunk::marks`, which exist).
- *The barrier* (Yuasa's snapshot at the beginning, the user's choice):
  before each store of a heap slot, while marking is on, the value about
  to be overwritten, if a heap pointer, is shaded grey (logged, and
  shaded at the next slice): whatever the snapshot reached stays marked.
  One barrier before the store does both duties, this and the
  generations' (the slot noted, as now: what is noted is checked when
  used, by the slot's value then, so noting it before the store is as
  good). Every store site moves to before the store: kayak-rt's
  (`remember` after a `Cell::set`, and its runtime's own stores), kc's
  (`kc_remember` after `set` and `array-set!`, x64.kfx), kayak-heap's
  (`sched`'s `set_slot`, the fragments' copier).
- *Allocation while marking*: new objects are live by the snapshot's
  rule (allocated black): young ones are the nursery's, which a minor
  collection traces from its roots as now; objects promoted by a minor
  during a cycle are marked as they are copied.
- *Termination* (a short pause): the barrier's log drained and its
  objects marked, until no grey is left. No stack rescan: the snapshot's
  roots were taken at the start, and what the program has loaded since
  was reachable then or allocated since.
- *Reclaiming*: pages with nothing marked freed at once; the rest swept
  lazily, page by page, as the allocator takes them (Immix's lines or a
  page's free runs: a choice for the first commit).
- *Evacuation* (the heap may move): pages that are sparse, and not
  pinned, chosen at termination; the stacks scanned once more before any
  moves (they are not barriered, so what they reach now is pinned), and
  their objects copied in later slices,
  a bounded number of pages a slice, each page's incoming pointers found
  through a per-page remembered set kept by the barrier while the page is
  a candidate (G1's regions, Detlefs et al. 2004), or by a short
  re-scan of the objects marked into it. Until evacuated, a page is used
  as it is. This is the part that keeps the heap moving, incrementally.

**B. Minors: kept stop-the-world, bounded by the nursery's size.**
A minor's pause is what survives the nursery. Making minors incremental
would need young objects' moves coordinated with the program (a read
barrier, constraint 1). Found as step 1 was measured (C578): the nursery
was fixed already (1024 pages, 32 MB), not growing with the heap as first
written here; but no minor ran until the whole heap reached its least
(2048 pages), so the young pages grew to that, and the first minors
copied them all (kfx's longest, 43 ms, began with 1530 young pages). Now
a minor is due when the nursery is full, at any size of heap, and the
nursery is Fixpt's 8 MB: kfx's minors of 10 to 100 ms 27 to 15, at 12%
more collection; kc building `expander-facts.fx` the same (105 such, its
minors' survivors under 8 MB already), its 3 pauses past 100 ms majors
(longest 589 ms). Bounding a minor further costs throughput (128 pages:
5 such in kfx, at 50% more); the pauses that matter are the majors'.

**C. Pacing.** Allocation-driven (Baker's): each page the thread takes
while marking is on buys a slice of marking proportional to the heap
still to mark over the room left before the next major would be due, so
marking ends before the heap is full; and idle time: the scheduler's waits
(`%sched`'s `timers_wait`, kayak-rt's processes blocking) run slices. A
cycle begins where a major is due today.

**D. kc's code.** Its barrier calls `kc_remember` out of line already
(C538), after the store; it moves before the store, given the slot, and
the flag test goes in line before the call, so a store costs a compare
when marking is off. Its allocation (a bump in `%r12`) is
unchanged; its refill (`kc_collect`) runs slices.

**E. Verification and tests.** The collector's verifier (C516) extended:
at termination, under `KAYAK_GC_VERIFY`, every object the roots reach
marked. gc-stress (C555) gains a mode of a slice at every allocation and
a cycle always on, for the corpus, kc's code and the processes programs.

## Evacuation: remembered set summarization (decided 2026-11-28)

The user, asked how evacuation should find the pointers into what it
moves ("Have you read my thesis?"; then, of a summary of it, "I think
you've captured the salient points"): as F. S. Klock II's thesis, *Scalable
Garbage Collection via Remembered Set Summarization and Refinement*
(Northeastern, 2011; Larceny's regional collector, with W. D. Clinger).
Its ideas, as they fit kayak's heap:
- **Regions** are pages (32 KB); a cycle evacuates a bounded few.
- **Refinement and liveness** are the snapshot marker's (C581, C582): each
  cycle counts each snapshot page's live bytes, and what it marks is what
  a summary keeps.
- **Summarization**: a page's incoming pointers are not kept for every
  page at all times, but summarized for the pages chosen to be evacuated:
  candidates chosen at a cycle's finish (sparse, nothing pinning them),
  their summaries built as the next cycle runs (each field the marker
  scans that points into a candidate, each slot the barrier sees given
  one, each field of what a minor promotes, which covers a new object's
  initializing stores), evacuated at that cycle's finish.
- **Popular pages**: a candidate whose summary passes a bound is dropped,
  its evacuation deferred: neither a summary's space nor a pause grows
  without bound.
- **What differs from Larceny's**: ambiguous roots pin a page, so the
  evacuation's pause rescans the stacks (and the kept blocks' words, which
  no barrier sees) and leaves what they reach; exact roots (native frames,
  cells) are patched with the summaries.
The pause is bounded by the candidates' live bytes and their summaries,
not by the heap. Three commits: (5a) liveness counted and candidates
chosen, nothing moved, measured; (5b) summaries built, checked against a
full scan under `KAYAK_GC_VERIFY`; (5c) evacuation at the finish, each
summary's slot patched (one in a dead object, or overwritten since,
dropped; one in an object that moved itself followed to its copy).

## The order, each a commit with its tests

1. **Pauses measured and the nursery capped** (B): the minors' pauses
   bounded first, cheapest, and measured before and after.
2. **The barrier before the store**, everywhere (kayak-rt's, kc's,
   kayak-heap's), the generations' duty only, no behaviour changed: every
   site moved and tested before marking relies on it.
3. **Marking incremental, majors non-moving** (A's marking, the
   snapshot's shading, termination, sweep), copying majors still there
   behind a switch, so each is compared with the other on the same runs.
4. **Pacing** (C), and the idle slices.
5. **Evacuation in bounded steps** (A's last part): the heap moving
   again, incrementally; copying majors retired.
6. **kc's in-line barrier test** (D), measured.

## Progress

- C578: minors due at a full nursery, Fixpt's 8 MB.
- C579: the barrier before every store.
- C580: majors that mark in place, stop-the-world (`KAYAK_GC_MAJOR=mark`).
- C581: incremental majors (`KAYAK_GC_MAJOR=incremental`): a cycle's
  start (a minor first, so the snapshot is old pages alone; the roots, what
  kept objects hold shaded), slices at each refill (the barrier's log, then
  a budget of marking, `KAYAK_GC_SLICE`), its finish (a minor first, the
  log drained, the snapshot's pages swept). One bitmap serves both kinds
  of collection: a minor pins and marks young pages alone. Pages adopted
  and unsettled at the start, and those taken since, are not the
  snapshot's: live by its rule. A thread that ends mid-cycle gives it up
  before its pages are handed over.
- C582: pacing, by allocation (each page taken buys what is left to mark
  over the room left, the room half the snapshot's pages; the room gone,
  the cycle finished) and by idleness (the scheduler's waits mark, never
  finishing). Left for later: the finish's sweep, its longest pause (28 ms
  in kfx), lazy.
- C583: evacuation's liveness (each kept snapshot page's live bytes, at
  the sweep) and candidates (pages under a quarter live).
- C584: the candidates' summaries, built as the next cycle runs: each
  field the marker scans or follows (pinned objects' too), from its roots
  on, and each minor's noted slots (the barrier's store buffer: every
  pointer stored into an old object) and the fields of what it copies;
  checked against a whole scan under `KAYAK_GC_VERIFY`. A page a pinned
  object is on is a candidate still; 5c must leave such pages.
- C585: evacuation at the finish, its marks still set: candidates nothing
  pins (the cycle's pins; each page an ambiguous word reaches now; what
  the shared roots reach) nor a holder another thread may write, sparsest
  first, to `KAYAK_GC_EVACUATE` live bytes (4 MB), made from-space; each
  summary's slot of a live holder taken as a field is (copied once,
  forwarded), the exact roots, the copies scanned; the pages given back.
  Checked under the verifier: no live field nor exact root left pointing
  into a page evacuated.
- C587: other threads. A plain `par`'s branches write none of the maker's
  objects (they hold only what may cross, `Send`; another live thread's
  objects are never written, C512), and the maker waits in a join; their
  pages adopted at the join are scanned by the next minor. A `par` whose
  branches share what is written (`unsafe-par`) runs one on another
  thread, writing through its own barrier, which the maker's cycle never
  sees: so taking `Concurrent` gives up the thread's cycle under way, and
  none runs beside (collections are off while concurrent). Its branch's
  pages are now handed to the maker and adopted at the join, as a plain
  `par`'s are (they were left as an orphan's, any thread's to adopt). And
  a cycle's start scans every object on its unsettled pages: out of the
  snapshot (never swept), but the thread's at it, and perhaps the one way
  to what it marks.
- C589: incremental majors the default (the user's choice);
  `KAYAK_GC_MAJOR=copy` the copying ones, `=mark` those that move nothing,
  both under stress in the check.
- C590: kc's barrier tested inline: the call out only while a cycle marks
  (the thread's marking word, its address in the state block's word 1216)
  or for a heap pointer stored; 200 million fixnum stores 1.53 to 1.02 s.

## What was asked, and decided

- **When**: now, in this plan (the user).
- **The barrier**: snapshot at the beginning (Yuasa, before the store),
  not the incremental update first proposed (Dijkstra, after it): no stack
  rescan at termination, at the cost of moving every store site (step 2
  above, a commit of its own) and reading each store's old value.
- **The minors**: capped and kept stop-the-world, as proposed.

## Sources

- E. W. Dijkstra, L. Lamport et al., "On-the-fly garbage collection: an
  exercise in cooperation", CACM 21(11), 1978 (incremental update).
- T. Yuasa, "Real-time garbage collection on general-purpose machines",
  JSS 11(3), 1990 (snapshot at the beginning).
- H. G. Baker, "List processing in real time on a serial computer", CACM
  21(4), 1978 (incremental copying, its read barrier; allocation pacing).
- J. F. Bartlett, "Compacting garbage collection with ambiguous roots",
  DEC WRL 88/2, 1988 (mostly-copying, the collector we have).
- S. M. Blackburn and K. S. McKinley, "Immix: a mark-region garbage
  collector with space efficiency, fast collection, and mutator
  performance", PLDI 2008 (lines, opportunistic evacuation).
- D. Detlefs, C. Flood, S. Heller, T. Printezis, "Garbage-first garbage
  collection", ISMM 2004 (regions, remembered sets, evacuation in
  bounded pauses).

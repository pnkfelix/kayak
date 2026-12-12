# A request to the Fixpt team: a runtime declares its own write barrier

Status: proposed 2026-12-12 by kayak (C815), on Fixpt 81b50638 (kayak's
pin). Nothing of it has landed yet.

## What we ask

The native convention's `barrier` clause (`docs/research/
declared-conventions.md`, "barrier") states one mechanism, a card table:

```
(barrier (cards state cards) (card-shift 9) (mark 1))
```

"a store of a value into a heap object marks the byte for its card,
`cards + (address >> 9)`". Which barrier a heap uses is its runtime's
choice, though, made with its collector, not something every runtime can
share. We ask that a declaration be able to state the barrier its runtime
needs, and that `fx26:convention.fx` and the code made from it follow
whatever the declaration says. How you generalize it is yours to decide.
Below are our needs as precisely as we can state them, and an example of
one shape that would meet them.

## kayak's barrier

kc, kayak's native compiler, compiles FX-26 programs whose heap is in
Fixpt's layout (tags, headers, kinds, frames), collected by kayak's own
collector. That collector is generational and marks its old generation
incrementally, interleaved with the program. So one barrier serves two
purposes. kc emits it in line before every store of a value into a heap
object's field (`kc/x64.kfx`'s `x64-barrier`, C579, C590, C591):

1. **Before the store, not after.** The barrier runs while the slot
   still holds its old value.
2. **Generational (a remembered set of slots).** When the value stored
   is a heap pointer, the runtime is told the slot's **address** and the
   **new value**. Our remembered set is precise, per slot, not per card.
3. **Snapshot-at-the-beginning marking.** While a marking cycle runs,
   the **old value** overwritten, if it is a heap pointer, must reach the
   marker before it is lost. Whether a cycle is running is a word the
   runtime keeps per thread, which the fast path reads.
4. **A fast path in line, the rest in a routine.** A fixnum stored over
   a fixnum does nothing. A store of a non-pointer while no cycle runs
   does nothing. Everything else calls `kc_remember(slot, new, state)`.
   That routine keeps every register and never collects.

A card byte marked after the store meets neither need. It names 64 words,
not a slot, and by the time anything reads it the old value is gone, so
need 3 cannot be met after the fact at all. A runtime whose collector
marks incrementally with a snapshot cannot honour today's clause, however
it scans its cards.

## Why it matters now

kayak runs the code FX-26 programs make, and C814 has it running your
`made-code-x86_64/` leaves on kc's runtime. Most of the rest of
`made-code-x86_64/` is held up only by routines we have still to write. But
`allocated.fx` takes the convention as data (`fx26:convention.fx`) and
emits the barrier from the clause: four instructions after each field
store (`shr`, then a load of the table, then a byte store). It is right to
do so, since the runtime's declaration is where a program should learn
what a store requires. But the clause can only say "cards", so the code it
makes cannot be correct on kayak's heap. Any made code that stores into
an object it is given has the same problem, so `allocated.fx` is only
the first case.

## What would meet our needs

The design principle in your note ("Routines, not inline sequences, are
the contract wherever fixpt's own code has a sequence too intricate to
standardise") already points the way. One shape, offered only as an
example:

```
;; Fixpt's, as today.
(barrier (cards state cards) (card-shift 9) (mark 1))

;; A runtime's routine, called before the store, given the slot and the
;; value; it keeps every register and never collects.
(barrier (before-store (routine remember (in (slot rdi) (value rsi)))
                       (keeps all)))
```

If the obligation itself were in the convention, as a **store of a value
into a field** with the barrier part of its lowering, then each generator
would emit one operation and never compose the barrier itself. In
`convention.fx`, that would be a helper the generators call instead of
`x86-store` plus a hand-written card mark. That would also leave room for a
runtime that keeps a fast path in line, as ours does:

- the fixnum-over-fixnum and non-pointer tests (tags, which the
  declaration's `values` clause already states);
- the read of a marking word through the state;
- then the routine.

Whether that fast path is declared or always a call is your choice; a
plain call before every pointer store would be correct for us, and slower.

What we need from whatever you choose:

- a declaration that can say "before the store, call this routine with
  the slot's address and the new value" (the routine reads the old value
  itself, since the slot still holds it);
- the routine's register contract stated (ours keeps all registers and
  never collects, so no stack map is needed at it);
- `fx26:convention.fx` reading that form, and `made-code-*/allocated.fx`
  (and any other program that makes code that stores) emitting it when
  declared, so that one program runs on either runtime;
- the supported-set comparison (`Accepted, or refused`) treating the form
  as part of the convention, so a program written for cards is refused by
  a runtime that declares a routine, and the reverse.

## What kayak does meanwhile

kcrt declares Fixpt's x86_64 convention, as it has since C624, and the
code a program makes runs on kc's state (C814). Until a declaration can say
what kc's heap needs, kcrt lends made code no card table, so a card mark
fails loudly rather than corrupting memory or the collector's invariants,
and `allocated.fx` stays unrun on kc. We will not emulate card marks over
our heap, since need 3 makes that unsound.

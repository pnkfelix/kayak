// A model of kc's query database (lib/db.kfx; docs/research/models.md).
//
// The engine's algorithm, abstractly: inputs with a value and a
// durability; queries whose bodies read inputs and other queries, what
// they read depending on what they read; each node remembering what it
// read in order, the revision it was verified in, the one its value
// changed in, and the least durability of its reads. Asking a node: current
// if verified this revision; else current at once if no input of its least
// durability changed since (the durability shortcut); else each read made
// current in order, and if each has the fingerprint it had when the node
// read it (kayak-db 4; before, if none changed after the node was
// verified), the node is current; else its body runs again, and if its value is the same,
// its revision of change is kept (early cutoff).
//
// The bodies are fixed, three levels deep, as recursion is not Quint's:
//   m0, m1, m2  read x_i; give x_i mod 2 (so that edits often leave them
//               as they were)
//   s           reads m0; then m1 and m2 if m0 is 0, else m2 alone
//   u           reads s; then x0 if s > 0; gives s + x0, else 0
//
// The property: every value the database gives is the value a run from
// scratch gives (`answerIsSpec`), and every node the durability shortcut
// would take as current is (`shortcutSound`).
//
// FIXED chooses the engine as fixed or as it was: true, an edit counts at
// the higher of the input's old and new durability (lib/db.kfx since C399,
// the bug tests/kfx/db-verify found), and a node verified by its reads takes
// their least durability as it is now (C400, the bug this model found);
// false, neither.
module dbModel {
  const FIXED: bool
  // BYFP chooses verification: true, by each read's fingerprint as read
  // (kayak-db 4, docs/research/parallel-db.md); false, by revisions.
  const BYFP: bool
  // MERGES: whether another run's nodes are put into the database
  // (`merge`), as a save of a run at once with this one would.
  const MERGES: bool
  // Edits stop at this revision, so that the states are finite for an
  // exhaustive check (TLC); asking goes on.
  const MAXREV: int
  // MARKS: each node's dirty mark (docs/research/db-reverse-edges.md):
  // an input changed marks its readers, by the reverse of the nodes'
  // reads, and theirs, stopping at one marked already; a clean node is
  // current, nothing of it read. DEEP: marking goes on through readers'
  // readers; false, only an input's own readers (which the model must find
  // wanting).
  const MARKS: bool
  const DEEP: bool
  // PUSH (with MARKS, DEEP false): a mark is a queue, not a closure
  // (docs/research/db-reverse-edges.md, revised): an input's change queues
  // its readers alone; asking first drains the queue, each queued node made
  // current (by its reads), its readers queued only if its value changed
  // (early cutoff), until none is queued; a clean node is then current.
  // PASSES: the drain's passes over the nodes, readers first (the worst
  // order); enough that the queue empties (3), or one (which the model
  // must find wanting: a reader drained before its read changed, not
  // queued again).
  const PUSH: bool
  const PASSES: int
  // BARRIERS (with PUSH): a node's value may be a barrier (here `s` of 0,
  // as kc's `checked` refused): the drain runs no body past it (C720,
  // docs/research/db-reverse-edges.md). Draining a queued node walks its
  // reads in order, each made current, as verifying does; a read whose
  // value is a barrier, or that is held, holds the node, else the first
  // read changed runs it. A node held is left queued, not drained (so it
  // takes no shortcut, made current by its reads when asked, as a run
  // without marks would), and so is each node reading it, by its readers
  // (CASCADE; found by this model: a reader drained before its read was
  // held kept its old value as verified this revision, and by the
  // durability shortcut). A held node queued by a read's change is
  // released, with the held nodes reading it, to be drained again.
  // CASCADE: false, the node alone held (which the model must find
  // wanting).
  const BARRIERS: bool
  const CASCADE: bool
  // CUTOFF (with BARRIERS): 1, a node held while clean (not queued: held
  // as a reader of a held node, `heldClean`), when a held read is released,
  // is clean again at once, not drained, if none of its reads is held or a
  // barrier: its value is what it was, and a released read that changes
  // queues it as any read does. 2, every held reader released so cleaned,
  // held while queued too (which the model must find wanting). 0, none:
  // each released held reader queued, verified by its reads.
  const CUTOFF: int
  // GATED (C733): `w`, a node after the check, as kc's items are: it reads
  // `m0`, not `s`, and its body assumes `s` passed (`s` not 0, as `l0`
  // assumes a program `checked` passed); its body run while `s` refuses
  // is `ranUngated` (kc's `not yet: a form` of a deleted callee, C732). An
  // ask of a node past the check (rank above `s`'s) asks `s` first, and
  // stops there if it refuses, as kc's driver does. STAGED: the drain in
  // the pipeline's order: an ask of a node drains only the nodes of its
  // rank or below (each reads only nodes of its rank or below), what is
  // past the check left queued until it is asked; false, the whole queue
  // (which the model must find wanting: `w` drained while `s` refuses).
  const GATED: bool
  const STAGED: bool

  type Input = { value: int, dur: int, changed: int }
  // What a node read: each key and the fingerprint it had when read (a
  // value is its own fingerprint here).
  type Node = { verified: int, changed: int, value: int, deps: List[(str, int)], dur: int, dirty: bool }
  type St = { rev: int, inputs: str -> Input, nodes: str -> Node, last: int -> int, runs: int,
              held: Set[str], heldClean: Set[str], ranPast: bool, draining: bool, ranUngated: bool }

  pure val INPUTS = Set("x0", "x1", "x2")
  // `t` (BARRIERS alone): a reader of `u`, so of what may be held, and of
  // `m1`.
  pure val QUERIES0 = if (BARRIERS) Set("m0", "m1", "m2", "s", "u", "t") else Set("m0", "m1", "m2", "s", "u")
  pure val QUERIES = if (GATED) QUERIES0.union(Set("w")) else QUERIES0
  // A query's rank in the pipeline (C733): what it reads is of its rank or
  // below; `s` the check, 2.
  pure def rank(k: str): int =
    if (k == "s") 2 else if (k == "u" or k == "w") 3 else if (k == "t") 4 else if (INPUTS.contains(k)) 0 else 1
  pure val DURS = 0.to(2)
  pure val TOP = 2

  // ---------------------------------------------------------------- the spec

  pure def x(st: St, k: str): int = st.inputs.get(k).value
  pure def specM(st: St, i: str): int = x(st, i) % 2
  pure def specS(st: St): int =
    if (specM(st, "x0") == 0) specM(st, "x1") + specM(st, "x2") else specM(st, "x2")
  pure def specU(st: St): int = if (specS(st) > 0) specS(st) + x(st, "x0") else 0
  pure def spec(st: St, k: str): int =
    if (k == "m0") specM(st, "x0")
    else if (k == "m1") specM(st, "x1")
    else if (k == "m2") specM(st, "x2")
    else if (k == "s") specS(st)
    else if (k == "u") specU(st)
    else if (k == "t") specU(st) + specM(st, "x1") + 1
    else if (k == "w") specM(st, "x0") + 10
    else x(st, k)

  // ---------------------------------------------------------- the engine

  pure def minI(a: int, b: int): int = if (a < b) a else b
  pure def maxI(a: int, b: int): int = if (a > b) a else b

  pure def changedOf(st: St, k: str): int =
    if (INPUTS.contains(k)) st.inputs.get(k).changed else st.nodes.get(k).changed
  pure def durOf(st: St, k: str): int =
    if (INPUTS.contains(k)) st.inputs.get(k).dur else st.nodes.get(k).dur

  // A read, made current, unchanged since the node was verified: by its
  // fingerprint as read and as it is now (`BYFP`, kayak-db 4); or, as
  // before, by its revision of change and the node's of verification.
  pure def unchanged(st: St, kf: (str, int), now: int, since: int): bool =
    if (BYFP) kf._2 == now else changedOf(st, kf._1) <= since

  pure def marked(st: St, k: str): St =
    { ...st, nodes: st.nodes.set(k, { ...st.nodes.get(k), verified: st.rev, dirty: false }) }

  // A node verified by its reads, each made current: its least durability
  // theirs now, which an input's lowered durability may have lowered
  // (`FIXED`; found by this model, C400). Unfixed, as it was.
  pure def reverified(st: St, k: str, dur: int): St =
    { ...st, nodes: st.nodes.set(k, { ...st.nodes.get(k), verified: st.rev, dirty: false,
                                     dur: if (FIXED) dur else st.nodes.get(k).dur }) }

  // A body's reads so far: the state, what it read in order, the least
  // durability, and the last value read.
  type Reading = { st: St, reads: List[(str, int)], dur: int, v: int }

  pure def stored(r: Reading, k: str, v: int): St = {
    val st = r.st
    val old = st.nodes
    val changed =
      if (old.keys().contains(k) and old.get(k).value == v) old.get(k).changed else st.rev
    // A body run while draining that read a barrier (`noRunPastBarrier`;
    // kc's raises its refusal).
    val past = BARRIERS and st.draining and r.reads.foldl(false, (b, kv) => b or isBarrier(kv._1, kv._2))
    val s0 = { ...st,
      nodes: old.put(k, { verified: st.rev, changed: changed, value: v, deps: r.reads, dur: r.dur, dirty: false }),
      runs: st.runs + 1,
      ranPast: st.ranPast or past }
    // PUSH: run to a new value, its readers queued (and released), wherever
    // it ran, as `db-execute` does (C719): not only a node the drain ran
    // itself (found by this model, C721: a read pulled by the walk of a
    // reader's reads changed, its other readers left clean).
    if (PUSH and old.keys().contains(k) and old.get(k).value != v) {
      val rs = readers(s0, k)
      if (BARRIERS) released(dirtied(s0, rs), rs) else dirtied(s0, rs)
    } else s0
  }

  // Level 0: inputs, always current.
  pure def current0(st: St, k: str): (St, int) = (st, st.inputs.get(k).value)
  pure def read0(r: Reading, k: str): Reading = {
    val got = current0(r.st, k)
    { st: got._1, reads: r.reads.append((k, got._2)), dur: minI(r.dur, durOf(got._1, k)), v: got._2 }
  }
  pure def depsOk0(st: St, deps: List[(str, int)], since: int): (St, bool, int) =
    deps.foldl((st, true, TOP), (acc, kf) =>
      if (not(acc._2)) acc
      else { val got = current0(acc._1, kf._1); (got._1, unchanged(got._1, kf, got._2, since), minI(acc._3, durOf(got._1, kf._1))) })

  // Level 1: m0, m1, m2.
  pure def body1(st: St, k: str): (St, int) = {
    val i = if (k == "m0") "x0" else if (k == "m1") "x1" else "x2"
    val r = read0({ st: st, reads: [], dur: TOP, v: 0 }, i)
    val v = r.v % 2
    (stored(r, k, v), v)
  }
  pure def asked1(st: St, k: str): (St, int) =
    if (not(st.nodes.keys().contains(k))) body1(st, k)
    else {
      val n = st.nodes.get(k)
      // Held, while draining: not made current (C720).
      if (BARRIERS and st.draining and st.held.contains(k)) (st, n.value) else
      // Queued again this revision (PUSH): made current again, though
      // verified this revision before (found by this model: a reader
      // drained, then queued by its read's change, kept its old value).
      if (n.verified == st.rev and not(PUSH and n.dirty)) (st, n.value)
      else if (MARKS and not(n.dirty)) (st, n.value)
      // Nor by the durability shortcut, when queued (PUSH): its read changed
      // within this revision, which `last` does not say (found by this model).
      else if (st.last.get(n.dur) <= n.verified and not(PUSH and n.dirty)) (marked(st, k), n.value)
      else {
        val ok = depsOk0(st, n.deps, n.verified)
        if (ok._2) (reverified(ok._1, k, ok._3), n.value) else body1(ok._1, k)
      }
    }
  pure def current1(st: St, k: str): (St, int) =
    if (INPUTS.contains(k)) current0(st, k) else asked1(st, k)
  pure def read1(r: Reading, k: str): Reading = {
    val got = current1(r.st, k)
    { st: got._1, reads: r.reads.append((k, got._2)), dur: minI(r.dur, durOf(got._1, k)), v: got._2 }
  }
  pure def depsOk1(st: St, deps: List[(str, int)], since: int): (St, bool, int, bool) =
    deps.foldl((st, true, TOP, false), (acc, kf) =>
      if (not(acc._2) or acc._4) acc
      else {
        val got = current1(acc._1, kf._1)
        // While draining, a read a barrier or held stops it (C720).
        if (blocks(got._1, kf._1, got._2)) (got._1, true, acc._3, true)
        else (got._1, unchanged(got._1, kf, got._2, since), minI(acc._3, durOf(got._1, kf._1)), false)
      })

  // Level 2: s, its reads depending on what it read.
  pure def body2(st: St, k: str): (St, int) = {
    val r0 = read1({ st: st, reads: [], dur: TOP, v: 0 }, "m0")
    val m0 = r0.v
    if (m0 == 0) {
      val r1 = read1(r0, "m1")
      val r2 = read1(r1, "m2")
      val v = r1.v + r2.v
      (stored(r2, k, v), v)
    } else {
      val r2 = read1(r0, "m2")
      (stored(r2, k, r2.v), r2.v)
    }
  }
  pure def asked2(st: St, k: str): (St, int) =
    if (not(st.nodes.keys().contains(k))) body2(st, k)
    else {
      val n = st.nodes.get(k)
      // Held, while draining: not made current (C720).
      if (BARRIERS and st.draining and st.held.contains(k)) (st, n.value) else
      // Queued again this revision (PUSH): made current again, though
      // verified this revision before (found by this model: a reader
      // drained, then queued by its read's change, kept its old value).
      if (n.verified == st.rev and not(PUSH and n.dirty)) (st, n.value)
      else if (MARKS and not(n.dirty)) (st, n.value)
      // Nor by the durability shortcut, when queued (PUSH): its read changed
      // within this revision, which `last` does not say (found by this model).
      else if (st.last.get(n.dur) <= n.verified and not(PUSH and n.dirty)) (marked(st, k), n.value)
      else {
        val ok = depsOk1(st, n.deps, n.verified)
        if (ok._4) (heldFrom(ok._1, k), n.value)
        else if (ok._2) (reverified(ok._1, k, ok._3), n.value) else body2(ok._1, k)
      }
    }
  pure def current2(st: St, k: str): (St, int) =
    if (k == "s") asked2(st, k) else current1(st, k)
  pure def read2(r: Reading, k: str): Reading = {
    val got = current2(r.st, k)
    { st: got._1, reads: r.reads.append((k, got._2)), dur: minI(r.dur, durOf(got._1, k)), v: got._2 }
  }
  pure def depsOk2(st: St, deps: List[(str, int)], since: int): (St, bool, int, bool) =
    deps.foldl((st, true, TOP, false), (acc, kf) =>
      if (not(acc._2) or acc._4) acc
      else {
        val got = current2(acc._1, kf._1)
        // While draining, a read a barrier or held stops it (C720).
        if (blocks(got._1, kf._1, got._2)) (got._1, true, acc._3, true)
        else (got._1, unchanged(got._1, kf, got._2, since), minI(acc._3, durOf(got._1, kf._1)), false)
      })

  // Level 3: u, which reads an input only sometimes.
  pure def body3(st: St, k: str): (St, int) = {
    val r0 = read2({ st: st, reads: [], dur: TOP, v: 0 }, "s")
    if (r0.v > 0) {
      val r1 = read2(r0, "x0")
      val v = r0.v + r1.v
      (stored(r1, k, v), v)
    } else (stored(r0, k, 0), 0)
  }
  pure def asked3(st: St, k: str): (St, int) =
    if (not(st.nodes.keys().contains(k))) body3(st, k)
    else {
      val n = st.nodes.get(k)
      // Held, while draining: not made current (C720).
      if (BARRIERS and st.draining and st.held.contains(k)) (st, n.value) else
      // Queued again this revision (PUSH): made current again, though
      // verified this revision before (found by this model: a reader
      // drained, then queued by its read's change, kept its old value).
      if (n.verified == st.rev and not(PUSH and n.dirty)) (st, n.value)
      else if (MARKS and not(n.dirty)) (st, n.value)
      // Nor by the durability shortcut, when queued (PUSH): its read changed
      // within this revision, which `last` does not say (found by this model).
      else if (st.last.get(n.dur) <= n.verified and not(PUSH and n.dirty)) (marked(st, k), n.value)
      else {
        val ok = depsOk2(st, n.deps, n.verified)
        if (ok._4) (heldFrom(ok._1, k), n.value)
        else if (ok._2) (reverified(ok._1, k, ok._3), n.value) else body3(ok._1, k)
      }
    }
  // Level 3 (GATED): w, after the check, reading m0 alone; its body
  // assumes the program passed the check (`s` not 0).
  pure def bodyW(st: St, k: str): (St, int) = {
    val st0 = { ...st, ranUngated: st.ranUngated or specS(st) == 0 }
    val r0 = read2({ st: st0, reads: [], dur: TOP, v: 0 }, "m0")
    val v = r0.v + 10
    (stored(r0, k, v), v)
  }
  pure def askedW(st: St, k: str): (St, int) =
    if (not(st.nodes.keys().contains(k))) bodyW(st, k)
    else {
      val n = st.nodes.get(k)
      if (BARRIERS and st.draining and st.held.contains(k)) (st, n.value) else
      if (n.verified == st.rev and not(PUSH and n.dirty)) (st, n.value)
      else if (MARKS and not(n.dirty)) (st, n.value)
      else if (st.last.get(n.dur) <= n.verified and not(PUSH and n.dirty)) (marked(st, k), n.value)
      else {
        val ok = depsOk2(st, n.deps, n.verified)
        if (ok._4) (heldFrom(ok._1, k), n.value)
        else if (ok._2) (reverified(ok._1, k, ok._3), n.value) else bodyW(ok._1, k)
      }
    }
  pure def current3(st: St, k: str): (St, int) =
    if (k == "u") asked3(st, k) else if (k == "w") askedW(st, k) else current2(st, k)
  pure def read3(r: Reading, k: str): Reading = {
    val got = current3(r.st, k)
    { st: got._1, reads: r.reads.append((k, got._2)), dur: minI(r.dur, durOf(got._1, k)), v: got._2 }
  }
  pure def depsOk3(st: St, deps: List[(str, int)], since: int): (St, bool, int, bool) =
    deps.foldl((st, true, TOP, false), (acc, kf) =>
      if (not(acc._2) or acc._4) acc
      else {
        val got = current3(acc._1, kf._1)
        // While draining, a read a barrier or held stops it (C720).
        if (blocks(got._1, kf._1, got._2)) (got._1, true, acc._3, true)
        else (got._1, unchanged(got._1, kf, got._2, since), minI(acc._3, durOf(got._1, kf._1)), false)
      })

  // Level 4 (BARRIERS): t, a reader of u, then of m1 (C721: so that a
  // node may be queued by one read's change, m1's, and held by another,
  // u: held while queued, which the cutoff must not clean).
  pure def body4(st: St, k: str): (St, int) = {
    val r0 = read3({ st: st, reads: [], dur: TOP, v: 0 }, "u")
    val r1 = read3(r0, "m1")
    (stored(r1, k, r0.v + r1.v + 1), r0.v + r1.v + 1)
  }
  pure def asked4(st: St, k: str): (St, int) =
    if (not(st.nodes.keys().contains(k))) body4(st, k)
    else {
      val n = st.nodes.get(k)
      if (BARRIERS and st.draining and st.held.contains(k)) (st, n.value) else
      if (n.verified == st.rev and not(PUSH and n.dirty)) (st, n.value)
      else if (MARKS and not(n.dirty)) (st, n.value)
      else if (st.last.get(n.dur) <= n.verified and not(PUSH and n.dirty)) (marked(st, k), n.value)
      else {
        val ok = depsOk3(st, n.deps, n.verified)
        if (ok._4) (heldFrom(ok._1, k), n.value)
        else if (ok._2) (reverified(ok._1, k, ok._3), n.value) else body4(ok._1, k)
      }
    }
  pure def current4(st: St, k: str): (St, int) =
    if (k == "t") asked4(st, k) else current3(st, k)

  // ------------------------------------------------------------- marking

  // The nodes that read `k`, by the reverse of their reads.
  pure def readers(st: St, k: str): Set[str] =
    st.nodes.keys().filter(n => st.nodes.get(n).deps.foldl(false, (b, kf) => b or kf._1 == k))
  // Of `ks`, their readers not marked yet.
  pure def readersOf(st: St, ks: Set[str]): Set[str] =
    ks.fold(Set(), (acc, k) => acc.union(readers(st, k))).filter(n => not(st.nodes.get(n).dirty))
  pure def dirtied(st: St, ns: Set[str]): St =
    { ...st, nodes: st.nodes.keys().mapBy(n => if (ns.contains(n)) { ...st.nodes.get(n), dirty: true } else st.nodes.get(n)) }
  // An input's change marked: its readers, and `extra`, any nodes (readers
  // kept that no longer read, a popular node's whole groups: a superset),
  // and (`DEEP`) their readers, stopping at a node marked already.
  // A node marked for any reason (`extra`) is marked as one an input's
  // change reaches: its readers too, so that the marks stay closed upward
  // (found by this model: `extra` marked alone left a clean reader of a
  // marked node, which a later change stopping there never reached).
  pure def markedFrom(st: St, k: str, extra: Set[str]): St = {
    val m1 = readersOf(st, Set(k)).union(extra.intersect(st.nodes.keys()).filter(n => not(st.nodes.get(n).dirty)))
    val s1 = dirtied(st, m1)
    val m2 = if (DEEP) readersOf(s1, m1) else Set()
    val s2 = dirtied(s1, m2)
    val m3 = if (DEEP) readersOf(s2, m2) else Set()
    dirtied(s2, m3)
  }

  // --------------------------------------------------------------- barriers

  pure def isBarrier(k: str, v: int): bool = BARRIERS and k == "s" and v == 0
  pure def blocks(st: St, k: str, v: int): bool =
    BARRIERS and st.draining and (isBarrier(k, v) or st.held.contains(k))
  // `ns` and what reads them, through readers (three levels: the graph's
  // depth above a barrier).
  pure def upward(st: St, ns: Set[str]): Set[str] = {
    val h2 = ns.union(ns.fold(Set(), (acc, n) => acc.union(readers(st, n))))
    h2.union(h2.fold(Set(), (acc, n) => acc.union(readers(st, n))))
  }
  // `k` held (CASCADE: and what reads it).
  pure def heldFrom(st: St, k: str): St = {
    val h = if (CASCADE) upward(st, Set(k)) else Set(k)
    val c = h.filter(n => not(st.nodes.get(n).dirty) and not(st.held.contains(n)))
    { ...dirtied(st, h), held: st.held.union(h), heldClean: st.heldClean.union(c) }
  }
  // Whether none of a node's reads is held or a barrier.
  pure def freeOfHeld(st: St, n: str): bool =
    st.nodes.get(n).deps.foldl(true, (b, kf) => b and not(st.held.contains(kf._1))
      and not(st.nodes.keys().contains(kf._1) and isBarrier(kf._1, st.nodes.get(kf._1).value)))
  // Of the candidates `cs` still held, those free of held reads cleaned.
  pure def cleanedRound(st: St, cs: Set[str]): St = {
    val ok = cs.filter(n => st.held.contains(n) and freeOfHeld(st, n))
    { ...st,
      nodes: st.nodes.keys().mapBy(n => if (ok.contains(n)) { ...st.nodes.get(n), dirty: false } else st.nodes.get(n)),
      held: st.held.exclude(ok), heldClean: st.heldClean.exclude(ok) }
  }
  // Of `ns`, those held released, and the held nodes reading them: queued.
  pure def released(st: St, ns: Set[str]): St = {
    val r1 = ns.intersect(st.held)
    val r2 = r1.union(r1.fold(Set(), (acc, n) => acc.union(readers(st, n))).intersect(st.held))
    val r3 = r2.union(r2.fold(Set(), (acc, n) => acc.union(readers(st, n))).intersect(st.held))
    // CUTOFF: the readers held while clean (2: all) left held, to be cleaned.
    val cs = if (CUTOFF == 1) r3.exclude(r1).intersect(st.heldClean)
             else if (CUTOFF == 2) r3.exclude(r1)
             else Set()
    val q = r3.exclude(cs)
    val s1 = { ...dirtied(st, q), held: st.held.exclude(q), heldClean: st.heldClean.exclude(q) }
    if (cs == Set()) s1 else cleanedRound(cleanedRound(cleanedRound(s1, cs), cs), cs)
  }
  // Whether a node reads a barrier now.
  pure def readsBarrier(st: St, k: str): bool =
    st.nodes.get(k).deps.foldl(false, (b, kf) => b or (st.nodes.keys().contains(kf._1) and isBarrier(kf._1, st.nodes.get(kf._1).value)))

  // ---------------------------------------------------------------- the drain

  // A pass over the nodes, readers first: each queued node made current
  // (it is dirty: by its reads), and its readers queued if its value is new.
  pure def drainPass(st: St, upTo: int): St =
    ["t", "w", "u", "s", "m0", "m1", "m2"].foldl(st, (s0, k) =>
      if (rank(k) <= upTo and s0.nodes.keys().contains(k) and s0.nodes.get(k).dirty and not(BARRIERS and s0.held.contains(k))) {
        val before = s0.nodes.get(k).value
        // Its reads walked in order, each made current, to the first that
        // is a barrier (it is held) or changed (it runs).
        val w = if (not(BARRIERS)) (s0, false, false)
                else s0.nodes.get(k).deps.foldl((s0, false, false), (acc, kf) =>
                  if (acc._2 or acc._3) acc
                  else {
                    val g = current4(acc._1, kf._1)
                    (g._1, isBarrier(kf._1, g._2) or g._1.held.contains(kf._1), g._2 != kf._2)
                  })
        if (BARRIERS and w._2) heldFrom(w._1, k)
        else {
          // The drain runs no node past a barrier (`noRunPastBarrier`).
          val s0b = w._1
          val past = BARRIERS and readsBarrier(s0b, k) and s0b.nodes.get(k).dirty
          val got = current4({ ...s0b, ranPast: s0b.ranPast or past }, k)
          val s1 = got._1
          if (got._2 == before) s1
          else {
            // Its readers queued, and released.
            val rs = readers(s1, k)
            released(dirtied(s1, rs), rs)
          }
        }
      } else s0)
  pure def drainedUpTo(st: St, upTo: int): St = {
    val s1 = 1.to(PASSES).fold({ ...st, draining: true }, (s0, i) => drainPass(s0, upTo))
    { ...s1, draining: false }
  }
  pure def drained(st: St): St = drainedUpTo(st, 4)
  pure def queueEmpty(st: St): bool = st.nodes.keys().forall(k => not(st.nodes.get(k).dirty) or (BARRIERS and st.held.contains(k)))

  // -------------------------------------------------------------- the system

  var st: St
  var answer: { key: str, got: int, want: int }

  action init = all {
    nondet d0 = DURS.oneOf()
    nondet d1 = DURS.oneOf()
    nondet d2 = DURS.oneOf()
    st' = {
      rev: 1,
      inputs: Map("x0" -> { value: 0, dur: d0, changed: 1 },
                  "x1" -> { value: 0, dur: d1, changed: 1 },
                  "x2" -> { value: 0, dur: d2, changed: 1 }),
      nodes: Map(),
      last: DURS.mapBy(i => 1),
      runs: 0,
      held: Set(),
      heldClean: Set(),
      ranPast: false,
      draining: false,
      ranUngated: false
    },
    answer' = { key: "", got: 0, want: 0 },
  }

  // An input set to a value at a durability: a new revision if either is new.
  action edit = {
    nondet k = INPUTS.oneOf()
    nondet v = 0.to(2).oneOf()
    nondet d = DURS.oneOf()
    nondet extra = QUERIES.powerset().oneOf()
    val old = st.inputs.get(k)
    all {
      st.rev < MAXREV,
      not(old.value == v and old.dur == d),
      val r = st.rev + 1
      val counted = if (FIXED) maxI(old.dur, d) else d
      val st0 = if (MARKS) markedFrom(st, k, extra) else st
      // Barriers: what it queued, released.
      val st1 = if (BARRIERS) released(st0, readers(st, k).union(extra)) else st0
      st' = { ...st1,
              rev: r,
              inputs: st.inputs.set(k, { value: v, dur: d, changed: r }),
              last: st.last.keys().mapBy(i => if (i <= counted) r else st.last.get(i)) },
      answer' = answer,
    }
  }

  // A query asked. GATED: one past the check asks `s` first, and stops
  // there if it refuses (kc's driver: `checked`, then the build). STAGED:
  // the drain to the asked node's rank alone.
  action ask = {
    nondet k = QUERIES.oneOf()
    val upTo = if (STAGED) rank(k) else 4
    if (GATED and rank(k) > 2) {
      val sc = current4(if (PUSH) drainedUpTo(st, if (STAGED) 2 else 4) else st, "s")
      if (sc._2 == 0)
        all { st' = sc._1, answer' = { key: "s", got: sc._2, want: spec(st, "s") } }
      else {
        val got = current4(if (PUSH) drainedUpTo(sc._1, upTo) else sc._1, k)
        all { st' = got._1, answer' = { key: k, got: got._2, want: spec(st, k) } }
      }
    } else {
      val got = current4(if (PUSH) drainedUpTo(st, upTo) else st, k)
      all { st' = got._1, answer' = { key: k, got: got._2, want: spec(st, k) } }
    }
  }

  // Another run's nodes put in (docs/research/parallel-db.md): a run from
  // this database at once with this one, its inputs as it set them, its
  // nodes made as its asks made them, and its revisions its own count from
  // a revision this one had. Of each key, its node or ours. Our inputs
  // stay, as each run sets its own. The merge moves `last` at every
  // durability, so the shortcut takes no node across it.
  action merge = all {
    MERGES,
    st.rev < MAXREV,
    nondet a0 = 0.to(2).oneOf()
    nondet a1 = 0.to(2).oneOf()
    nondet a2 = 0.to(2).oneOf()
    nondet asked = QUERIES.oneOf()
    nondet taken = QUERIES.powerset().oneOf()
    nondet v = 1.to(MAXREV).oneOf()
    nondet c = 1.to(MAXREV).oneOf()
    val theirInputs = Map("x0" -> { ...st.inputs.get("x0"), value: a0 },
                          "x1" -> { ...st.inputs.get("x1"), value: a1 },
                          "x2" -> { ...st.inputs.get("x2"), value: a2 })
    val theirs = current4({ ...st, inputs: theirInputs, nodes: Map() }, asked)._1.nodes
    val took = taken.intersect(theirs.keys())
    val r = st.rev + 1
    all {
      v <= st.rev,
      c <= v,
      st' = { ...st,
              rev: r,
              // Marked, every node (MARKS): what the other run changed reaches
              // them by no edit of this one's.
              nodes: st.nodes.keys().union(took).mapBy(k =>
                if (took.contains(k)) { ...theirs.get(k), verified: v, changed: c, dirty: true } else { ...st.nodes.get(k), dirty: true }),
              last: st.last.keys().mapBy(i => r),
              // Nothing held is clean after it: every node is marked.
              heldClean: Set() },
      answer' = answer,
    }
  }

  action step = any { edit, ask, merge }

  // ----------------------------------------------------------- properties

  // What the database gives is what a run from scratch gives.
  val answerIsSpec = answer.got == answer.want

  // A node the durability shortcut would take as current has the value a
  // run from scratch gives.
  val shortcutSound =
    st.nodes.keys().forall(k => {
      val n = st.nodes.get(k)
      // Under PUSH no node is taken so: a queued one is made current by its
      // reads, a clean one by its mark.
      (not(PUSH) and st.last.get(n.dur) <= n.verified) implies (n.value == spec(st, k))
    })

  // A node verified this revision has the value a run from scratch gives
  // (PUSH: but a queued node, held ones too, which that shortcut does not
  // believe: queued again since, by a read's change after it was verified,
  // C721).
  val verifiedSound =
    st.nodes.keys().forall(k => {
      val n = st.nodes.get(k)
      (n.verified == st.rev and not(PUSH and n.dirty) and not(BARRIERS and st.held.contains(k))) implies (n.value == spec(st, k))
    })

  // A clean node (MARKS) has the value a run from scratch gives.
  val cleanSound =
    st.nodes.keys().forall(k => {
      val n = st.nodes.get(k)
      (MARKS and not(n.dirty) and (not(PUSH) or queueEmpty(st))) implies (n.value == spec(st, k))
    })

  // The drain ran no node that reads a barrier (BARRIERS).
  val noRunPastBarrier = not(st.ranPast)

  val sound = answerIsSpec and shortcutSound and verifiedSound and cleanSound and noRunPastBarrier

  // No body after the check ran while the program refuses it (GATED, C733).
  val gated = not(st.ranUngated)
  val soundGated = sound and gated
}

// The engine as lib/db.kfx has it (kayak-db 4): verified by fingerprints,
// another run's nodes put in.
module fixed {
  import dbModel(FIXED = true, BYFP = true, MERGES = true, MAXREV = 6, MARKS = false, DEEP = true, PUSH = false, PASSES = 1, BARRIERS = false, CASCADE = true, CUTOFF = 0, GATED = false, STAGED = false).*
}

// The engine before C399's and C400's fixes, which the model must find
// wanting.
module unfixed {
  import dbModel(FIXED = false, BYFP = true, MERGES = false, MAXREV = 6, MARKS = false, DEEP = true, PUSH = false, PASSES = 1, BARRIERS = false, CASCADE = true, CUTOFF = 0, GATED = false, STAGED = false).*
}

// Verified by revisions (kayak-db 3) with another run's nodes put in, which
// the model must find wanting: one run's revisions say nothing of the
// other's changes.
module byRevisions {
  import dbModel(FIXED = true, BYFP = false, MERGES = true, MAXREV = 6, MARKS = false, DEEP = true, PUSH = false, PASSES = 1, BARRIERS = false, CASCADE = true, CUTOFF = 0, GATED = false, STAGED = false).*
}

// Verified by revisions, one run alone (kayak-db 3 as it was): sound.
module oneRun {
  import dbModel(FIXED = true, BYFP = false, MERGES = false, MAXREV = 6, MARKS = false, DEEP = true, PUSH = false, PASSES = 1, BARRIERS = false, CASCADE = true, CUTOFF = 0, GATED = false, STAGED = false).*
}

// Marks (docs/research/db-reverse-edges.md): a clean node current, an
// input's change marking its readers' closure, and any superset.
module marks {
  import dbModel(FIXED = true, BYFP = true, MERGES = true, MAXREV = 6, MARKS = true, DEEP = true, PUSH = false, PASSES = 1, BARRIERS = false, CASCADE = true, CUTOFF = 0, GATED = false, STAGED = false).*
}

// Marks of an input's own readers alone, which the model must find
// wanting: a reader's reader, clean, keeps a value its read no longer gives.
module marksShallow {
  import dbModel(FIXED = true, BYFP = true, MERGES = false, MAXREV = 6, MARKS = true, DEEP = false, PUSH = false, PASSES = 1, BARRIERS = false, CASCADE = true, CUTOFF = 0, GATED = false, STAGED = false).*
}

// A queue, not a closure: an input's readers queued; asking drains it,
// readers first, until none is queued, a node's readers queued only if its
// value changed. Sound in any order (a reader drained too soon is queued
// again by its read's change).
module push {
  import dbModel(FIXED = true, BYFP = true, MERGES = true, MAXREV = 6, MARKS = true, DEEP = false, PUSH = true, PASSES = 3, BARRIERS = false, CASCADE = true, CUTOFF = 0, GATED = false, STAGED = false).*
}

// One pass of the drain, readers first, which the model must find wanting:
// a reader drained before its read changed is queued again, and left so,
// and asked it gives its stale value.
module pushOnce {
  import dbModel(FIXED = true, BYFP = true, MERGES = false, MAXREV = 6, MARKS = true, DEEP = false, PUSH = true, PASSES = 1, BARRIERS = false, CASCADE = true, CUTOFF = 0, GATED = false, STAGED = false).*
}

// Barriers (C720): the drain runs nothing past a barrier value; what reads
// a held node is held too, made current by its reads when asked.
module barriers {
  import dbModel(FIXED = true, BYFP = true, MERGES = false, MAXREV = 6, MARKS = true, DEEP = false, PUSH = true, PASSES = 4, BARRIERS = true, CASCADE = true, CUTOFF = 0, GATED = false, STAGED = false).*
}

// A node held alone, its readers not, which the model must find wanting: a
// reader drained before its read was held keeps its old value.
module barriersAlone {
  import dbModel(FIXED = true, BYFP = true, MERGES = false, MAXREV = 6, MARKS = true, DEEP = false, PUSH = true, PASSES = 4, BARRIERS = true, CASCADE = false, CUTOFF = 0, GATED = false, STAGED = false).*
}

// Released, a reader held while clean is clean again if none of its reads
// is held or a barrier (C721): not drained, not verified.
module barriersCutoff {
  import dbModel(FIXED = true, BYFP = true, MERGES = false, MAXREV = 6, MARKS = true, DEEP = false, PUSH = true, PASSES = 4, BARRIERS = true, CASCADE = true, CUTOFF = 1, GATED = false, STAGED = false).*
}

// Every held reader released cleaned, one held while queued too, which the
// model must find wanting: its read changed before it was held.
module barriersCutoffAll {
  import dbModel(FIXED = true, BYFP = true, MERGES = false, MAXREV = 6, MARKS = true, DEEP = false, PUSH = true, PASSES = 4, BARRIERS = true, CASCADE = true, CUTOFF = 2, GATED = false, STAGED = false).*
}

// Gated (C733): a node after the check, its body assuming the check
// passed; the drain staged, in the pipeline's order: asking the check
// drains nothing past it.
module gated {
  import dbModel(FIXED = true, BYFP = true, MERGES = false, MAXREV = 6, MARKS = true, DEEP = false, PUSH = true, PASSES = 4, BARRIERS = true, CASCADE = true, CUTOFF = 1, GATED = true, STAGED = true).*
}

// The whole queue drained, as before C733, which the model must find
// wanting: the node after the check run while the check refuses (C732).
module gatedUnstaged {
  import dbModel(FIXED = true, BYFP = true, MERGES = false, MAXREV = 6, MARKS = true, DEEP = false, PUSH = true, PASSES = 4, BARRIERS = true, CASCADE = true, CUTOFF = 1, GATED = true, STAGED = false).*
}

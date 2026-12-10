#!/usr/bin/env python3
"""A run's pauses and latencies (C807): percentiles, MMU, bounded MMU.

    scripts/pauses.py PAUSES [KC-STDERR] [--json]

PAUSES is the collector's log (`KAYAK_GC_PAUSES=FILE`): a line a pause,
`thread start_ns end_ns kind`, in the run's clock. KC-STDERR, if given, is
a `kc --stats serve`'s standard error: its `kc: request T0 T1 T2` lines,
the same clock, give each request's latency (T1 - T0, read to answered)
and the work after its answer (T2 - T1, eviction), which blocks the next
request as a collection does and so counts as a pause.

Said, one line each:
  gc:       the collector's pauses: count, sum, p50, p95, p99, max (ms)
  requests: latency p50, p95, max; and the pauses after them (evictions)
  mmu:      minimum mutator utilization at 10 ms, 100 ms and 1 s windows, and
            bounded (the least at that window or any wider), over the
            thread that paused most, from the run's first event to its
            last: its collector's pauses alone; then, with KC-STDERR, with
            the work after each answer (eviction) merged in as pauses.

MMU(w) is the least share of a window of w the program ran in, over
every window of the run; bounded MMU(w) is the least MMU(w') for w' >= w,
so that it falls as w shrinks (Cheng and Blelloch's MMU; Sachindran et
al.'s BMU).
"""

import bisect
import json
import sys

WINDOWS_MS = [10, 100, 1000]


def pct(xs, p):
    if not xs:
        return 0.0
    s = sorted(xs)
    i = min(len(s) - 1, max(0, int(round(p / 100 * (len(s) - 1)))))
    return s[i]


def merged(iv):
    out = []
    for a, b in sorted(iv):
        if out and a <= out[-1][1]:
            out[-1][1] = max(out[-1][1], b)
        else:
            out.append([a, b])
    return out


class Paused:
    """Disjoint sorted intervals; paused time in any [x, y]."""

    def __init__(self, iv):
        self.s = [a for a, _ in iv]
        self.e = [b for _, b in iv]
        self.cum = [0]
        for a, b in iv:
            self.cum.append(self.cum[-1] + (b - a))

    def before(self, x):
        k = bisect.bisect_left(self.s, x)  # intervals starting before x
        if k == 0:
            return 0
        return self.cum[k - 1] + min(x, self.e[k - 1]) - self.s[k - 1]

    def within(self, x, y):
        return self.before(y) - self.before(x)


def mmu(p, lo, hi, w):
    """The least utilization over windows of w in [lo, hi]."""
    span = hi - lo
    if span <= 0:
        return 1.0
    w = min(w, span)
    worst = 0
    for a in p.s:
        x = min(max(a, lo), hi - w)
        worst = max(worst, p.within(x, x + w))
    for b in p.e:
        x = min(max(b - w, lo), hi - w)
        worst = max(worst, p.within(x, x + w))
    return max(0.0, 1 - worst / w)


def bmmu(p, lo, hi, w):
    span = hi - lo
    least = 1.0
    x = w
    while True:
        least = min(least, mmu(p, lo, hi, x))
        if x >= span:
            return least
        x = min(span, x * 1.1)


def main(argv):
    as_json = "--json" in argv
    args = [a for a in argv if a != "--json"]
    if not args:
        sys.exit(__doc__)
    pauses = []
    for line in open(args[0]):
        if line.startswith("#") or not line.strip():
            continue
        t, a, b, k = line.split()
        pauses.append((int(t), int(a), int(b), k))
    requests = []
    if len(args) > 1:
        for line in open(args[1], errors="replace"):
            if line.startswith("kc: request "):
                t0, t1, t2 = map(int, line.split()[2:5])
                requests.append((t0, t1, t2))

    by_thread = {}
    for t, a, b, _ in pauses:
        by_thread[t] = by_thread.get(t, 0) + (b - a)
    main_t = max(by_thread, key=by_thread.get) if by_thread else 0
    ms = lambda ns: ns / 1e6
    durs = [ms(b - a) for _, a, b, _ in pauses]
    after = [ms(t2 - t1) for _, t1, t2 in requests]
    lat = [ms(t1 - t0) for t0, t1, _ in requests]

    gc_iv = [(a, b) for t, a, b, _ in pauses if t == main_t]
    iv = gc_iv + [(t1, t2) for _, t1, t2 in requests if t2 > t1]
    ends = [x for a, b in iv for x in (a, b)] + [x for r in requests for x in r]
    lo, hi = (min(ends), max(ends)) if ends else (0, 0)
    p = Paused(merged(iv))
    pg = Paused(merged(gc_iv))
    w_ns = [w * 1_000_000 for w in WINDOWS_MS]
    r = {
        "gc": {
            "count": len(durs),
            "sum_ms": sum(durs),
            "p50_ms": pct(durs, 50),
            "p95_ms": pct(durs, 95),
            "p99_ms": pct(durs, 99),
            "max_ms": max(durs, default=0.0),
            "kinds": {k: sum(1 for x in pauses if x[3] == k) for k in sorted({x[3] for x in pauses})},
        },
        "requests": {
            "count": len(lat),
            "p50_ms": pct(lat, 50),
            "p95_ms": pct(lat, 95),
            "max_ms": max(lat, default=0.0),
            "after_count": sum(1 for x in after if x >= 1.0),
            "after_max_ms": max(after, default=0.0),
            "after_sum_ms": sum(after),
        },
        "span_ms": ms(hi - lo),
        "mmu": {f"{w}ms": mmu(p, lo, hi, n) for w, n in zip(WINDOWS_MS, w_ns)},
        "bmmu": {f"{w}ms": bmmu(p, lo, hi, n) for w, n in zip(WINDOWS_MS, w_ns)},
        "gc_mmu": {f"{w}ms": mmu(pg, lo, hi, n) for w, n in zip(WINDOWS_MS, w_ns)},
        "gc_bmmu": {f"{w}ms": bmmu(pg, lo, hi, n) for w, n in zip(WINDOWS_MS, w_ns)},
    }
    if as_json:
        print(json.dumps(r))
        return
    g, q = r["gc"], r["requests"]
    print(
        f"gc: {g['count']} pauses ({', '.join(f'{k} {n}' for k, n in g['kinds'].items())}), "
        f"{g['sum_ms']:.1f} ms; p50 {g['p50_ms']:.2f} p95 {g['p95_ms']:.2f} p99 {g['p99_ms']:.2f} max {g['max_ms']:.2f} ms"
    )
    if q["count"]:
        print(
            f"requests: {q['count']}; latency p50 {q['p50_ms']:.1f} p95 {q['p95_ms']:.1f} max {q['max_ms']:.1f} ms; "
            f"after them (eviction) {q['after_count']} of 1 ms or more, max {q['after_max_ms']:.1f}, sum {q['after_sum_ms']:.1f} ms"
        )
    pr = lambda d: " ".join(f"{k} {100 * v:.1f}%" for k, v in d.items())
    print(f"mmu, collector alone: {pr(r['gc_mmu'])}; bounded: {pr(r['gc_bmmu'])}; over {r['span_ms']:.0f} ms")
    if requests:
        print(f"mmu, evictions too: {pr(r['mmu'])}; bounded: {pr(r['bmmu'])}")


if __name__ == "__main__":
    main(sys.argv[1:])

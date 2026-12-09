"""The survivors' census by origin (C692): what collections move, by
where it was made.

usage: KAYAK_GC_ORIGINS=FILE PROGRAM ...; python3 -I scripts/gc-origins.py FILE [--depth N] [--top N] [--kinds REGEX]

FILE is what kayak-heap's `origins` writes at a process's exit (appended,
a process after another): each stack that took a page (its return
addresses), the pages it took, and the words collections moved from its
pages, minor and major. Each stack is named by its first DEPTH frames of
the program's own (not kayak-rt's, kayak-heap's, Rust's library's, nor a
list's `map`), and those sharing a name summed: pages made (in MB),
moved by minors and majors (MB), and the share of what it made that
minors moved. Origin "(to-space)" is a collection's own pages.

With --kinds REGEX (C758): what minors moved from the origins whose name
REGEX matches, by kind, fields and a sum's tag, in MB and objects.

Of what minors moved, what they evacuated to a space (C773: a placed
table's young data, to the table's space) is its own column (C785); with
--placed, the origins sorted by it: where the data a space keeps is made.
"""

import argparse
import collections
import importlib.util
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("deep_frames", os.path.join(HERE, "deep-frames.py"))
deep = importlib.util.module_from_spec(spec)
spec.loader.exec_module(deep)

PAGE_MB = 32768 / 1e6
SKIP = re.compile(r"^(kayak_rt|kayak_heap|core::|alloc::|std::|<|\?|_start|__libc|main$)|::map_at|kc::kc::base::")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("census")
    ap.add_argument("--depth", type=int, default=2)
    ap.add_argument("--top", type=int, default=30)
    ap.add_argument("--kinds", help="by kind, of the origins this matches")
    ap.add_argument("--placed", action="store_true", help="sorted by what minors evacuated to spaces")
    a = ap.parse_args()
    rows = collections.defaultdict(lambda: [0, 0, 0, 0])
    maps = []
    names = {}
    ids = []
    kinds = collections.defaultdict(lambda: [0, 0])

    def name(ret):
        if ret not in names:
            n = "<unmapped>"
            for lo, hi, off, exe in maps:
                if lo <= ret < hi:
                    e = deep.Exe.of(exe)
                    n = e.name(ret - lo + off) if e else exe
                    break
            names[ret] = n
        return names[ret]

    for line in open(a.census):
        p = line.split()
        if not p:
            continue
        if p[0] == "process":
            maps, names, ids = [], {}, []
        elif p[0] == "map":
            lo, hi = (int(x, 16) for x in p[1].split("-"))
            maps.append((lo, hi, int(p[3], 16), p[6] if len(p) > 6 else ""))
        elif p[0] in ("stack", "stackp"):
            # `stackp` (C785): the words minors evacuated to a space too.
            pages, minor, major = int(p[1]), int(p[2]), int(p[3])
            placed = int(p[4]) if p[0] == "stackp" else 0
            first = 5 if p[0] == "stackp" else 4
            rets = [int(x, 16) for x in p[first:]]
            if not rets:
                key = "(to-space)"
            else:
                own = [re.sub(r"::h[0-9a-f]{16}$", "", name(r)) for r in rets]
                own = [n.replace("kc::kc::", "") for n in own if not SKIP.search(n)]
                key = " < ".join(own[: a.depth]) or "(runtime)"
            ids.append(key)
            r = rows[key]
            r[0] += pages
            r[1] += minor
            r[2] += major
            r[3] += placed
        elif p[0] == "okind" and a.kinds:
            if re.search(a.kinds, ids[int(p[1])]):
                k = kinds[(p[2], p[3], p[4])]
                k[0] += int(p[5])
                k[1] += int(p[6])
    if a.kinds:
        total = sum(k[1] for k in kinds.values())
        print(f"moved by minors from origins matching {a.kinds!r}: {total * 8 / 1e6:.2f} MB")
        print(f"{'MB':>7} {'share':>5} {'objects':>9}  kind fields tag")
        for (kind, n, tag), (c, w) in sorted(kinds.items(), key=lambda kv: -kv[1][1])[: a.top]:
            print(f"{w * 8 / 1e6:7.2f} {100 * w / max(total, 1):4.0f}% {c:9}  {kind} {n} {tag}")
        return
    total = [sum(r[i] for r in rows.values()) for i in range(4)]
    print(f"made {total[0] * PAGE_MB:.1f} MB; moved by minors {total[1] * 8 / 1e6:.1f} MB (to spaces {total[3] * 8 / 1e6:.1f}), by majors {total[2] * 8 / 1e6:.1f} MB")
    print(f"{'made MB':>8} {'minor MB':>8} {'spaces':>7} {'major MB':>8} {'kept':>5}  origin")
    by = 3 if a.placed else 1
    for k, r in sorted(rows.items(), key=lambda kv: -kv[1][by])[: a.top]:
        made = r[0] * PAGE_MB
        mi = r[1] * 8 / 1e6
        share = f"{100 * mi / made:4.0f}%" if made else "    "
        print(f"{made:8.2f} {mi:8.2f} {r[3] * 8 / 1e6:7.2f} {r[2] * 8 / 1e6:8.2f} {share}  {k[:140]}")


if __name__ == "__main__":
    main()

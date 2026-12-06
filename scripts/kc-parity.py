"""kc against the engine on every one of the pinned Fixpt's programs (C611;
TODO.md §63): how far kc is from compiling FX-26 as Fixpt does.

Each program is run by the engine (`kayak-fx26 PROGRAM`, whose answers
the check holds to Fixpt's) and by kc (`kc run PROGRAM`, a database of its
own), and given a status:

  alike         both ran, and wrote the same
  differs       both ran, and wrote otherwise
  refused       the engine ran it, kc refused it (no `not yet`)
  not-yet       kc stopped at a `not yet`
  accepted      the engine refused it, or failed, and kc ran it
  both-refused  neither ran it

At C611 two are `accepted` where kc is right and the engine is not:
`native/deep-control.fx` (the engine's stack too shallow; kc writes Fixpt's
native answers) and `preempt/spinner.fx` (the engine runs past the
timeout; kc writes Fixpt's answer).

`tests/kc/parity.txt` holds each program's status as last blessed. Any
program whose status is otherwise fails the check, with both statuses
said; `--bless` writes the file anew, after a step that moves programs
on. The count of `alike` is the measure, kept as kc-bench's times are.

usage: python3 -I scripts/kc-parity.py [--bless] [-v] [--forms-check] [--no-marks] [PROGRAM ...]
"""

import collections
import concurrent.futures
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ENGINE = os.path.join(ROOT, "target", "release", "kayak-fx26")
KC = os.path.join(ROOT, "target", "release", "kc")
PROGRAMS = os.path.realpath(os.path.join(ROOT, "..", "kayak-refs", "fixpt", "crates", "fixpt-fx26", "tests", "programs"))
EXPECTED = os.path.join(ROOT, "tests", "kc", "parity.txt")
TIMEOUT = 60
# kc's own options a run is given (C737): `--forms-check`, so that its
# status is checked against the same list (the whole check's).
KC_FLAGS = [f for f in ("--forms-check", "--no-marks", "--whole-check") if f in sys.argv[1:]]


def programs():
    return sorted(os.path.relpath(os.path.join(d, f), PROGRAMS)
                  for d, _, fs in os.walk(PROGRAMS) for f in fs if f.endswith(".fx"))


def run(argv, cwd):
    try:
        r = subprocess.run(argv, capture_output=True, text=True, timeout=TIMEOUT, cwd=cwd,
                           stdin=subprocess.DEVNULL, errors="replace")
        return r.returncode, r.stdout, r.stderr
    except subprocess.TimeoutExpired:
        return "timeout", "", ""


def status(rel, scratch):
    path = os.path.join(PROGRAMS, rel)
    cwd = os.path.dirname(path)
    db = tempfile.mkdtemp(dir=scratch)
    e = run([ENGINE, path], cwd)
    k = run([KC] + KC_FLAGS + ["--db", os.path.join(db, "db"), "run", path], cwd)
    shutil.rmtree(db, ignore_errors=True)
    if k[0] == 0:
        if e[0] != 0:
            return "accepted"
        return "alike" if k[1] == e[1] else "differs"
    if k[0] != "timeout" and re.search(r"not yet", k[2]):
        return "not-yet"
    return "refused" if e[0] == 0 else "both-refused"


def main():
    args = sys.argv[1:]
    bless = "--bless" in args
    verbose = "-v" in args
    given = [a for a in args if not a.startswith("-")]
    ps = given or programs()
    scratch = tempfile.mkdtemp(prefix="kc-parity-")
    try:
        with concurrent.futures.ThreadPoolExecutor(max_workers=os.cpu_count() or 4) as ex:
            got = dict(zip(ps, ex.map(lambda p: status(p, scratch), ps)))
    finally:
        shutil.rmtree(scratch, ignore_errors=True)
    counts = collections.Counter(got.values())
    summary = ", ".join("%d %s" % (counts[s], s) for s in
                        ("alike", "differs", "refused", "not-yet", "accepted", "both-refused") if counts[s])
    if bless:
        if given:
            sys.exit("kc-parity: --bless is of every program, not some")
        with open(EXPECTED, "w", encoding="utf-8") as f:
            f.write("".join("%s %s\n" % (got[p], p) for p in ps))
        print("kc-parity: %d programs: %s; blessed" % (len(ps), summary))
        return
    expected = {}
    with open(EXPECTED, encoding="utf-8") as f:
        for line in f:
            s, p = line.split(None, 1)
            expected[p.strip()] = s
    moved = [(p, expected.get(p, "(none)"), got[p]) for p in ps if expected.get(p) != got[p]]
    for p, was, now in moved:
        print("kc-parity: %s: %s, was %s" % (p, now, was))
    if verbose:
        for p in ps:
            print(got[p], p)
    print("kc-parity: %d programs: %s; %d moved" % (len(ps), summary, len(moved)))
    if moved:
        sys.exit("kc-parity: programs moved; if for the better, `python3 -I scripts/kc-parity.py --bless`")


if __name__ == "__main__":
    main()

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

A program that asks `native-code?` is held, on x86_64 Linux, to Fixpt's
native machine's answers instead (C814): there kc's code runs the code a
program makes, as Fixpt's native machines do, where the engine, as Fixpt's
evaluator, runs none (C222).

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
import importlib.util

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fixptcache  # noqa: E402

_spec = importlib.util.spec_from_file_location(
    "run_fixpt_programs", os.path.join(os.path.dirname(os.path.abspath(__file__)), "run-fixpt-programs.py"))
RUN_FIXPT = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(RUN_FIXPT)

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


# Where kc's code runs code a program makes (C814: kcrt's `made.rs`, on
# kayak-jit's code area), as Fixpt's native machines do: x86_64 Linux.
NATIVE_HERE = fixptcache.PLATFORM == "x86_64-linux"
_FIXPT = []


def fixpt_binary():
    """The pinned Fixpt, asked once; None with no clone (its kept answers)."""
    if not _FIXPT:
        _FIXPT.append(fixptcache.binary())
    return _FIXPT[0]


def native_expected(path, text):
    """What kc's run of a program that asks `native-code?` is held to where
    kc's code runs code a program makes (C814): Fixpt's native machine's
    values (`fixptcache.ANSWERING`, run-fixpt-programs' reading of them),
    a line each, as kc and the engine write them; None if Fixpt refused it.
    The engine, as Fixpt's evaluator, runs none (C222), and answers otherwise."""
    values, _ = RUN_FIXPT.fixpt_values_run(fixpt_binary(), path, text)
    return None if values is None else "".join(v + "\n" for v in values)


def status(rel, scratch):
    path = os.path.join(PROGRAMS, rel)
    cwd = os.path.dirname(path)
    db = tempfile.mkdtemp(dir=scratch)
    e = run([ENGINE, path], cwd)
    with open(path, encoding="utf-8", errors="replace") as g:
        text = g.read()
    if NATIVE_HERE and "(native-code?)" in text:
        want = native_expected(path, text)
        e = (1, "", "") if want is None else (0, want, "")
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

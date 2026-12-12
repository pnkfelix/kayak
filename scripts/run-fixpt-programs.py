"""Fixpt's FX-26 programs that kfx accepts, run both ways (PLAN.md, K1).

usage: python3 -I scripts/run-fixpt-programs.py [--list] [--quick | --bless | --bless-drop]

Each of Fixpt's programs (as kept in tests/fx26/programs, C132) that kfx accepts
is compiled with `kfx --toplevel`, whose `kfx_toplevel` writes the values
of its top-level expressions as `fixpt eval` does. All are built into one
runner, in target/fixpt-programs, and each is run there and by Fixpt,
with a time limit; the values are compared, line by line. A procedure is
written as its machine made it, by Fixpt, so any `#<...>` naming a
closure matches any procedure. Exits 1 if any program's values differ.

Each program's time on the engine is kept (target/fixpt-programs-times.tsv,
C571), by each run of those it ran. With --quick (the pre-check's), the
engine skips those a run before found slower than QUICK_SKIP seconds (a few benchmarks, the spinners that
run past the limit: most of its time); the rest are run as ever, and a
skipped one is not counted lost. The programs' Rust is built in a target
directory of its own (target/fixpt-programs-target), each file written
only when it changes, so that what has not changed is not built again.
"""

import os
import re
import shutil
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fixptcache  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RUNNER = os.path.join(ROOT, "target", "fixpt-programs")
RUNNER_TARGET = os.path.join(ROOT, "target", "fixpt-programs-target")
TIMES = os.path.join(ROOT, "target", "fixpt-programs-times.tsv")
QUICK_SKIP = 2.0
QUICK = "--quick" in sys.argv[1:]
# Each program's engine time, this run's: path -> seconds.
ENGINE_TIMES = {}


def recorded_times():
    """The engine times the last full run kept: path -> seconds."""
    out = {}
    if os.path.exists(TIMES):
        for line in open(TIMES):
            parts = line.rstrip("\n").split("\t")
            if len(parts) == 2:
                out[parts[1]] = float(parts[0])
    return out


def quick_skipped(paths):
    """Of `paths`, those --quick skips: none, if not quick."""
    if not QUICK:
        return set()
    was = recorded_times()
    return {p for p in paths if was.get(p, 0.0) > QUICK_SKIP}


def written(path, text):
    """`text` written at `path` unless it is there already, so that cargo
    sees no change where there is none."""
    if os.path.exists(path):
        with open(path) as g:
            if g.read() == text:
                return
    with open(path, "w") as g:
        g.write(text)
LIMIT = 30
STARTED = time.monotonic()


def phase(name):
    """How long since the last phase, to standard error: `time: N s NAME`."""
    global STARTED
    now = time.monotonic()
    sys.stderr.write("time: %6.1f s  run-fixpt-programs: %s\n" % (now - STARTED, name))
    STARTED = now


def run(args, **kw):
    """`args` run, its standard input empty, at its end at once, whatever
    this script's is: a program that reads it, or waits for a key
    (C109), gets `eof`, as Fixpt's run gets it (fixptcache.py)."""
    return subprocess.run(args, capture_output=True, text=True, stdin=subprocess.DEVNULL, **kw)


def forms(text):
    """The top-level forms' heads and sizes: (head, items), where items is
    what each binds, for definitions; a string's head is `"`, and a name's
    or a number's, an expression's."""
    out, i, n = [], 0, len(text)
    while i < n:
        c = text[i]
        if c in " \t\r\n":
            i += 1
        elif c == ";":
            while i < n and text[i] != "\n":
                i += 1
        elif c == "#" and text.startswith("#|", i):
            i = text.index("|#", i) + 2
        elif c == "#" and raw_end(text, i) is not None:
            i = raw_end(text, i)
            out.append(('"', 1))
        elif c == '"':
            i = skip_string(text, i)
            out.append(('"', 1))
        elif c == "(":
            j = skip_list(text, i)
            out.append(head_of(text[i:j]))
            i = j
        else:
            # An atom, or a prefix and what it makes one datum of (`'(…)`,
            # `#(…)`, `#u8(…)`, `#u8"…"`, `'#utf8"…"`, C527): its string's
            # text and its list are its own, spaces and all.
            j = i
            while j < n and text[j] not in " \t\r\n)":
                if text[j] == "#" and raw_end(text, j) is not None:
                    j = raw_end(text, j)
                elif text[j] == '"':
                    j = skip_string(text, j)
                elif text[j] == "(":
                    j = skip_list(text, j) if j > i else j
                    break
                else:
                    j += 1
            out.append(("expression", 1))
            i = j
    return out


def skip_string(text, i):
    i += 1
    while text[i] != '"':
        i += 2 if text[i] == "\\" else 1
    return i + 1


def raw_end(text, i):
    """Past a raw string at `i` (Fixpt's 4f96367a, 7dc8d09e): `#r`, or
    `#utf8r`, some `#`s, `"`, its text with no escape, `"` and as many
    `#`s; None if none starts at `i`."""
    for opening in ("#r", "#utf8r"):
        if text.startswith(opening, i):
            j = i + len(opening)
            k = j
            while k < len(text) and text[k] == "#":
                k += 1
            if k < len(text) and text[k] == '"':
                close = '"' + "#" * (k - j)
                return text.index(close, k + 1) + len(close)
    return None


def skip_list(text, i):
    depth = 0
    while True:
        c = text[i]
        if c == "#" and raw_end(text, i) is not None:
            i = raw_end(text, i)
            continue
        if c == '"':
            i = skip_string(text, i)
            continue
        if c == ";":
            while text[i] != "\n":
                i += 1
            continue
        if c == "#" and text[i + 1] == "\\":
            i += 3
            continue
        if c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1


def items(form):
    """A list's items, each a string of its text."""
    out, i = [], 1
    while i < len(form) - 1:
        c = form[i]
        if c in " \t\r\n":
            i += 1
        elif c == ";":
            while form[i] != "\n":
                i += 1
        elif c == "#" and raw_end(form, i) is not None:
            j = raw_end(form, i)
            out.append(form[i:j])
            i = j
        elif c == '"':
            j = skip_string(form, i)
            out.append(form[i:j])
            i = j
        elif c == "(":
            j = skip_list(form, i)
            out.append(form[i:j])
            i = j
        elif c == "#" and form[i + 1] == "\\":
            out.append(form[i : i + 3])
            i += 3
        else:
            j = i
            while j < len(form) and form[j] not in " \t\r\n()":
                j += 1
            out.append(form[i:j])
            i = j
    return out


def head_of(form):
    xs = items(form)
    head = xs[0] if xs else ""
    if head in ("define-effect", "define-type", "define-convention"):
        return (head, 0)
    if head == "define-rec":
        return (head, len(xs) - 1)
    if head == "define-datatype":
        return (head, len(xs) - 2)
    if head == "define-generative":
        return (head, 2)
    if head in ("define", "define*"):
        # A typed macro's template's check (C431), hidden: Fixpt writes no line.
        if len(xs) > 1 and xs[1].startswith("%template:"):
            return (head, 0)
        return (head, 1)
    if head == "import":
        # One line for each value it defines; `(type ...)` and `(effect ...)`
        # none (C119).
        return (head, len([x for x in xs[2:] if not x.startswith("(")]))
    if head in ("include", "import-with-syntax"):
        # A top-level `include` (C599): a line for each value of its module
        # it defines, which its text does not say: what the other forms
        # leave (`fixpt_values_run`), of one alone.
        return (head, None)
    return ("expression", 1)


VALUES = {}


def fixpt_values(binary, path, text):
    """The values Fixpt gives the program's top-level expressions, or why
    there are none; each program's once, and cached (fixptcache.py)."""
    if path not in VALUES:
        VALUES[path] = fixpt_values_run(binary, path, text)
    return VALUES[path]


def prefetch(binary, paths):
    """Fixpt's values for each of `paths`, many at once."""
    def one(path):
        with open(path) as g:
            return path, fixpt_values_run(binary, path, g.read())
    for path, v in fixptcache.parallel(one, [p for p in paths if p not in VALUES]):
        VALUES[path] = v


EVALUATOR = {}


def evaluator_values(binary, path, text):
    """Fixpt's evaluator's values (`fx-ast-eval`), for a program that asks
    `native-code?` (C222): the engine, as that evaluator, runs no code a
    program makes, where Fixpt's default machine does, and such a program
    answers by what runs it. Its values are the engine's to agree with."""
    if path not in EVALUATOR:
        EVALUATOR[path] = fixpt_values_run(binary, path, text, ["--fx26-machine", "fx-ast-eval"])
    return EVALUATOR[path]


def engine_expected(binary, path, text):
    """What the engine's values are compared with: Fixpt's, or its
    evaluator's for a program that asks `native-code?`."""
    return evaluator_values(binary, path, text) if "(native-code?)" in text else fixpt_values(binary, path, text)


def written_as_expanded(path, text):
    """A program that defines a macro, as the engine's expander makes it
    (`kayak-fx26 --expanded`, C431): the forms whose values Fixpt writes are
    its expansion's (a use of a macro that makes definitions writes a line
    for each); else, or if it cannot, the text as it is."""
    # A program that imports a file's macros too (C599): its imports' uses
    # make definitions, and each import an `include` (`head_of`).
    if "define-syntax" not in text and "import-with-syntax" not in text:
        return text
    engine = os.path.join(ROOT, "target", "release", "kayak-fx26")
    r = run([engine, "--expanded", path], cwd=os.path.dirname(path))
    return r.stdout if r.returncode == 0 else text


def fixpt_values_run(binary, path, text, machine=None):
    try:
        r = fixptcache.run(binary, ["--dialect", "fx26"] + (machine or fixptcache.ANSWERING) + ["--step-limit", "none", "eval", path], [path], timeout=LIMIT)
    except subprocess.TimeoutExpired:
        return None, "Fixpt runs past %ds" % LIMIT
    if r.returncode != 0:
        said = r.stderr.strip()
        stated = [l[len(";; => "):].strip() for l in text.splitlines() if l.startswith(";; => ")]
        if "evaluation failed: check: cannot read" in said and len(stated) == 1:
            # Fixpt's evaluator, unlike its checker, does not find a file a
            # loaded file loads from its own directory (a Fixpt bug, C88):
            # the value the program says it gives stands for Fixpt's.
            return stated, None
        return None, "REFUSED: " + said[:200]
    # A type's definition Fixpt writes, `NAME = TYPE` (a module type a
    # `define-type` names, C286), is no value.
    lines = [l for l in r.stdout.splitlines() if not l.startswith(";") and not re.match(r"^[^\s\"]+ = ", l)]
    values = []
    fs = forms(written_as_expanded(path, text))
    unknown = [f for f in fs if f[1] is None]
    if len(unknown) == 1:
        rest = len(lines) - sum(c for _, c in fs if c is not None)
        fs = [(h, rest if c is None else c) for h, c in fs]
    else:
        fs = [(h, 0 if c is None else c) for h, c in fs]
    for head, count in fs:
        taken, lines = lines[:count], lines[count:]
        if head in ("expression", '"'):
            for l in taken:
                values.append(l.rsplit(" ! ", 1)[0].rsplit(" : ", 1)[0])
    return values, None


def same(fixpt, rust):
    if fixpt == rust:
        return True
    return rust in ("#<procedure>", "#<closure>") and re.match(r"#<.*(closure|procedure).*>$", fixpt) is not None


ENGINE_PASSING = os.path.join(ROOT, "tests", "engine-fixpt-passing")


def engine_runs(accepted, fixpt, listing, bless):
    """FX-26's engine (C58) on the same programs: K6. A wrong value fails;
    a program it cannot run yet is counted; one in tests/engine-fixpt-passing
    that no longer agrees fails."""
    engine = os.path.join(ROOT, "target", "release", "kayak-fx26")
    if run(["cargo", "build", "--release", "--quiet", "-p", "kayak-fx26"], cwd=ROOT).returncode != 0:
        sys.exit("run-fixpt-programs: the engine does not build")
    agree, differ, cannot = [], [], []
    skipped = quick_skipped([p for _, _, p in accepted])
    if skipped:
        print("run-fixpt-programs: the engine: %d skipped (--quick, past %g s before)" % (len(skipped), QUICK_SKIP))
    accepted = [a for a in accepted if a[2] not in skipped]
    ran = dict(zip([p for _, _, p in accepted], fixptcache.parallel(lambda p: engine_timed(engine, p), [p for _, _, p in accepted])))
    for name, rel, path in accepted:
        with open(path) as g:
            text = g.read()
        expected, why = engine_expected(fixpt, path, text)
        r = ran[path]
        if r is None:
            cannot.append((rel, "runs past %ds" % LIMIT))
            continue
        if expected is None and why.startswith("REFUSED: ! evaluation failed"):
            if r.returncode != 0:
                agree.append(rel)
            else:
                differ.append((rel, "Fixpt fails when run, and the engine does not"))
            continue
        if expected is None:
            continue
        if r.returncode != 0:
            said = [l for l in r.stderr.splitlines() if "engine" in l or "kfx:" in l]
            cannot.append((rel, (said or r.stderr.strip().splitlines()[-1:] or ["?"])[0][:160]))
            continue
        got = r.stdout.splitlines()
        if len(got) == len(expected) and all(same(e, g) for e, g in zip(expected, got)):
            agree.append(rel)
        else:
            differ.append((rel, "Fixpt %r, the engine %r" % (expected[:6], got[:6])))
    if listing:
        for rel, why in cannot:
            print("engine cannot yet %s: %s" % (rel, why))
    for rel, why in differ:
        print("ENGINE DIFFERS  %s: %s" % (rel, why))
    was = set(open(ENGINE_PASSING).read().split()) if os.path.exists(ENGINE_PASSING) else set()
    # What --quick did not run is not lost.
    was -= {os.path.relpath(p, fixptcache.PROGRAMS) for p in skipped}
    lost = sorted(was - set(agree))
    if bless and fixptcache.drop_refused(lost, "run-fixpt-programs"):
        return True
    if bless:
        with open(ENGINE_PASSING, "w") as g:
            g.write("".join(r + "\n" for r in agree))
        lost = []
    for rel in lost:
        print("ENGINE NO LONGER AGREES  %s" % rel)
    print("run-fixpt-programs: the engine: %d agree, %d differ, %d not run yet" % (len(agree), len(differ), len(cannot)))
    return bool(differ or lost)


def timed(binary, *args):
    """A run, or None if it runs past the limit."""
    try:
        return run([binary] + list(args), timeout=LIMIT)
    except subprocess.TimeoutExpired:
        return None


def engine_timed(engine, path):
    """`timed` of the engine on `path`, its time kept (`ENGINE_TIMES`)."""
    started = time.monotonic()
    r = timed(engine, path)
    ENGINE_TIMES[path] = time.monotonic() - started
    return r


BEYOND_PASSING = os.path.join(ROOT, "tests", "engine-beyond-passing")
# Programs beyond KFX whose run by the engine differs from Fixpt's, known,
# each with why; any other that differs fails (C594).
BEYOND_KNOWN = {
    "native/crossing-overflow.fx":
        "Fixpt's run overflows its Rust stack 3 000 000 calls deep between its machines; "
        "the engine's, on a stack of 1 GB (`with_big_stack`), does not (since C590 at least)",
}


def beyond_runs(refused, fixpt, listing, bless):
    """The engine on Fixpt's programs that kfx refuses, and kayak's own
    (tests/fx26-kayak): FX-26 beyond KFX, what the engine is for (C58,
    C60). A program the engine's checker refuses, or it cannot run yet, is
    counted; one that differs fails, but those known (`BEYOND_KNOWN`); one
    in tests/engine-beyond-passing that no longer agrees fails (C594: till
    then none was failed, so nothing kept what the engine got right)."""
    engine = os.path.join(ROOT, "target", "release", "kayak-fx26")
    agree, differ, checker, cannot = [], [], [], []
    refused_all = refused
    skipped = quick_skipped([p for _, _, p in refused])
    if skipped:
        print("run-fixpt-programs: beyond KFX, the engine: %d skipped (--quick, past %g s before)" % (len(skipped), QUICK_SKIP))
    refused = [r for r in refused if r[2] not in skipped]
    ran = dict(zip([p for _, _, p in refused], fixptcache.parallel(lambda p: engine_timed(engine, p), [p for _, _, p in refused])))
    for _, rel, path in refused:
        with open(path) as g:
            text = g.read()
        expected, why = engine_expected(fixpt, path, text)
        if expected is None and not why.startswith("REFUSED: ! evaluation failed"):
            continue
        r = ran[path]
        if r is None:
            cannot.append((rel, "runs past %ds" % LIMIT))
            continue
        if expected is None:
            (agree if r.returncode != 0 else differ).append(rel if r.returncode != 0 else (rel, "Fixpt fails when run, the engine not"))
            continue
        if r.returncode != 0:
            said = [l for l in r.stderr.splitlines() if "engine" in l or "kfx:" in l]
            line = (said or r.stderr.strip().splitlines()[-1:] or ["?"])[0]
            (cannot if "the engine" in line else checker).append((rel, line[:160]))
            continue
        got = r.stdout.splitlines()
        if len(got) == len(expected) and all(same(e, g) for e, g in zip(expected, got)):
            agree.append(rel)
        else:
            differ.append((rel, "Fixpt %r, the engine %r" % (expected[:6], got[:6])))
    if listing:
        for rel in agree:
            print("beyond agree %s" % rel)
        for rel, why in checker:
            print("beyond, the checker refuses %s: %s" % (rel, why))
        for rel, why in cannot:
            print("beyond, the engine cannot yet %s: %s" % (rel, why))
    known = [(rel, why) for rel, why in differ if rel in BEYOND_KNOWN]
    differ = [(rel, why) for rel, why in differ if rel not in BEYOND_KNOWN]
    for rel, why in known:
        print("beyond, the engine differs, known: %s: %s" % (rel, BEYOND_KNOWN[rel]))
    for rel, why in differ:
        print("BEYOND, THE ENGINE DIFFERS  %s: %s" % (rel, why))
    for rel in sorted(set(BEYOND_KNOWN) - {r for r, _ in known} - {os.path.relpath(p, fixptcache.PROGRAMS) for p in skipped}):
        print("beyond, known to differ, does not now: %s (take it out of BEYOND_KNOWN)" % rel)
    was = set(open(BEYOND_PASSING).read().split()) if os.path.exists(BEYOND_PASSING) else set()
    # What --quick did not run is not lost.
    rel_of = {path: rel for _, rel, path in refused_all}
    was -= {rel_of.get(p, "") for p in skipped}
    lost = sorted(was - set(agree))
    if bless and fixptcache.drop_refused(lost, "run-fixpt-programs"):
        return True
    if bless:
        with open(BEYOND_PASSING, "w") as g:
            g.write("".join(r + "\n" for r in sorted(agree)))
        lost = []
    for rel in lost:
        print("BEYOND, THE ENGINE NO LONGER AGREES  %s" % rel)
    print("run-fixpt-programs: beyond KFX, the engine: %d agree, %d differ (%d known), %d its checker refuses, %d not run yet"
          % (len(agree), len(differ) + len(known), len(known), len(checker), len(cannot)))
    return bool(differ or lost)


def main():
    listing = "--list" in sys.argv[1:]
    bless = fixptcache.blessing()
    if QUICK and bless:
        sys.exit("run-fixpt-programs: --quick blesses nothing; bless with every program run")
    fixpt = fixptcache.binary()
    programs_dir = fixptcache.PROGRAMS
    if run(["cargo", "build", "--release", "--quiet", "-p", "kfx"], cwd=ROOT).returncode != 0:
        sys.exit("run-fixpt-programs: kfx does not build")
    kfx = os.path.join(ROOT, "target", "release", "kfx")
    phase("kfx built")

    # Kept from run to run (C571), its build in a target of its own: each
    # file written only if it changed, those of programs gone removed.
    os.makedirs(os.path.join(RUNNER, "src"), exist_ok=True)
    shutil.rmtree(os.path.join(RUNNER, "target"), ignore_errors=True)
    accepted, refused = [], []
    paths = []
    for d, _, fs in sorted(os.walk(programs_dir)):
        # Fixpt's diverge/ programs are meant to run for ever.
        if os.path.relpath(d, programs_dir).startswith("diverge"):
            continue
        # Of Fixpt's CLI's `import-with-syntax/` (C598), its `main*.fx`
        # alone, as `fixptcache.programs` lists them: the rest are loaded.
        nested = os.path.relpath(d, programs_dir).split(os.sep)[0] == "import-with-syntax"
        paths.extend(os.path.join(d, f) for f in sorted(fs) if f.endswith(".fx") and not (nested and not f.startswith("main")))
    compiled = fixptcache.parallel(lambda path: run([kfx, "--toplevel", path], timeout=LIMIT), paths)
    for path, r in zip(paths, compiled):
        if r.returncode != 0:
            refused.append(("", os.path.relpath(path, programs_dir), path))
            continue
        name = "p%d" % len(accepted)
        written(os.path.join(RUNNER, "src", name + ".rs"), r.stdout)
        accepted.append((name, os.path.relpath(path, programs_dir), path))
    kept = {"main.rs"} | {n + ".rs" for n, _, _ in accepted}
    for f in os.listdir(os.path.join(RUNNER, "src")):
        if f not in kept:
            os.remove(os.path.join(RUNNER, "src", f))
    phase("each program compiled by kfx")
    prefetch(fixpt, paths)
    phase("Fixpt's answers (cached)")

    written(os.path.join(RUNNER, "Cargo.toml"),
            '[package]\nname = "fixpt-programs"\nversion = "0.1.0"\nedition = "2024"\n\n'
            '[dependencies]\nkayak-rt = { path = "%s" }\n\n[workspace]\n'
            % os.path.join(ROOT, "crates", "kayak-rt"))
    main_rs = "".join("#[allow(warnings, clippy::all)]\nmod %s; // %s\n" % (name, rel) for name, rel, _ in accepted)
    main_rs += "\nfn main() {\n    let which = std::env::args().nth(1).unwrap();\n    let f: fn() -> kayak_rt::Str = match which.as_str() {\n"
    main_rs += "".join('        "%s" => %s::kfx_toplevel,\n' % (name, name) for name, _, _ in accepted)
    main_rs += ('        _ => panic!("no program {which}"),\n    };\n'
                '    print!("{}", kayak_rt::with_big_stack(f));\n}\n')
    written(os.path.join(RUNNER, "src", "main.rs"), main_rs)
    built = run(["cargo", "build", "--release", "--quiet"], cwd=RUNNER, env=dict(os.environ, CARGO_TARGET_DIR=RUNNER_TARGET))
    if built.returncode != 0:
        sys.stderr.write(built.stderr[-4000:])
        sys.exit("run-fixpt-programs: the programs' Rust does not build")
    runner = os.path.join(RUNNER_TARGET, "release", "fixpt-programs")
    phase("the programs' Rust built")

    agree, differ, skipped = 0, [], []
    rust_ran = dict(zip([n for n, _, _ in accepted], fixptcache.parallel(lambda n: timed(runner, n), [n for n, _, _ in accepted])))
    phase("the programs' Rust run")
    for name, rel, path in accepted:
        with open(path) as g:
            text = g.read()
        expected, why = fixpt_values(fixpt, path, text)
        if expected is None and why.startswith("REFUSED: ! evaluation failed"):
            # A run-time error, Fixpt's: the Rust must fail too.
            r = rust_ran[name]
            if r is None:
                differ.append((rel, "Rust runs past %ds" % LIMIT))
                continue
            if r.returncode != 0:
                agree += 1
                if listing:
                    print("agree   %s (both fail when run)" % rel)
            else:
                differ.append((rel, "Fixpt fails when run, and Rust does not: " + why))
            continue
        if expected is None and why.startswith("REFUSED"):
            # kfx accepted what Fixpt refuses: K1's other half, broken.
            differ.append((rel, "kfx accepts it, and Fixpt " + why))
            continue
        if expected is None:
            skipped.append((rel, why))
            continue
        r = rust_ran[name]
        if r is None:
            differ.append((rel, "Rust runs past %ds" % LIMIT))
            continue
        if r.returncode != 0:
            differ.append((rel, "Rust fails: " + r.stderr.strip()[-200:]))
            continue
        got = r.stdout.splitlines()
        if len(got) == len(expected) and all(same(e, g) for e, g in zip(expected, got)):
            agree += 1
            if listing:
                print("agree   %s" % rel)
        else:
            differ.append((rel, "Fixpt %r, Rust %r" % (expected, got)))
    for rel, why in skipped:
        print("skipped %s: %s" % (rel, why))
    for rel, why in differ:
        print("DIFFER  %s: %s" % (rel, why))
    print("run-fixpt-programs: %d of Fixpt's programs kfx accepts; %d agree, %d differ, %d skipped"
          % (len(accepted), agree, len(differ), len(skipped)))
    engine_failed = engine_runs(accepted, fixpt, listing, bless)
    phase("the engine on them")
    # Kayak's own FX-26 programs (tests/fx26-kayak) too, which no other
    # check runs on the engine (C296).
    beyond_failed = beyond_runs(refused + [("", rel, path) for rel, path in fixptcache.kayak_programs()], fixpt, listing, bless)
    phase("the engine beyond KFX")
    # Each program's time kept, those this run skipped as they were.
    times = dict(recorded_times(), **ENGINE_TIMES)
    with open(TIMES, "w") as g:
        g.write("".join("%.2f\t%s\n" % (t, p) for p, t in sorted(times.items())))
    sys.exit(1 if differ or engine_failed or beyond_failed else 0)


# Run as a script; kc-parity imports its readings of Fixpt (C814).
if __name__ == "__main__":
    main()

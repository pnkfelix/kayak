"""kc's expansion, a form at a time, against the engine's, a program at a
time (C445).

kc expands each top-level form of a file that defines a macro as a query
of its own (kc/expand.kfx; docs/research/kc.md, step 15), in an instance
of the expander given none of the forms before it but the definitions of
the macros it names, to a fixed point, the shapes of the globals it names,
and how many forms of each hash were begun before it: so that what a form
makes depends on what it names alone. The engine expands the program as
one, as Fixpt's parser does (`fx26/main.kfx`'s `expanded`).

For each of the pinned Fixpt's programs that defines a macro, kc's
`--expanded-located` and the engine's must write the same: each node and
where it is, or the same refusal.

usage: python3 -I scripts/kc-expanded.py [-v] [PROGRAM ...]

The programs known to differ, and why, are KNOWN; any other that differs
fails the check, and a KNOWN one that agrees is said, to be taken out.
"""

import concurrent.futures
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ENGINE = os.path.join(ROOT, "target", "release", "kayak-fx26")
KC = os.path.join(ROOT, "target", "release", "kc")
PROGRAMS = os.path.join(ROOT, "..", "kayak-refs", "fixpt", "crates", "fixpt-fx26", "tests", "programs")

PATHED = "a path `m::x` (Fixpt's TODO §296, at the pin since C474): kc's expansion a form at a time knows not `m`'s shape where the path's `with` asks it (`#:relied #f`), the engine's of the whole program does; kc refuses, not yet (TODO §54)"
WORDS = "kc's own native code runs the transformer (C447) and says Fixpt's words, `car or cdr of a non-pair`; the engine says its own, `car of nil`"
# Programs whose expansion by kc differs from the engine's, each with why.
PHASE1_DIR = ("a `begin-for-syntax`'s load read from its file's directory (Fixpt 6851f807): "
              "kayak's phase-1 host reads it from the engine's, a gap (C525, TODO §54)")
FLOAT = ("a float in a macro's use (Fixpt 12b50915's `real` literals): the macros bridge takes none yet, KFX having no "
         "`string->f64`; both refuse, the engine as a refusal, kc as its compiler's panic (C635, TODO §65)")
SECTION_341 = ("Fixpt's `TODO.md` §341 (the pin c4c848d, C817): a module's macros, names a `with` gives, a "
               "macro named as a kernel's word; kc expands a form alone, given no loaded file and only the "
               "macros it names, so it writes other or refuses, and runs none of these (kc-parity: refused, "
               "not yet or both refused; TODO §65)")
KNOWN = {
    "macros/leaf-kinds.fx": FLOAT,
    "macros/match-quasi.fx": FLOAT,
    "procedural/transformer-fails.fx": WORDS,
    "modules/colons-macro.fx": PATHED,
    "procedural/for-syntax-load.fx": PHASE1_DIR,
    "procedural/for-syntax-load-macro.fx": PHASE1_DIR,
    "macros/kernel-word-macro-template.fx": SECTION_341,
    "macros/kernel-word-macro.fx": SECTION_341,
    "macros/module-macro-around-macro.fx": SECTION_341,
    "macros/module-macro-around-with.fx": SECTION_341,
    "macros/module-macro-around.fx": SECTION_341,
    "macros/module-macro-conversions.fx": SECTION_341,
    "macros/module-macro-desc-escape.fx": SECTION_341,
    "macros/module-macro-desc-place.fx": SECTION_341,
    "macros/module-macro-desc-shadowed.fx": SECTION_341,
    "macros/module-macro-descs-around.fx": SECTION_341,
    "macros/module-macro-descs.fx": SECTION_341,
    "macros/module-macro-frame-global.fx": SECTION_341,
    "macros/module-macro-frame.fx": SECTION_341,
    "macros/module-macro-hidden.fx": SECTION_341,
    "macros/module-macro-nested.fx": SECTION_341,
    "macros/module-macro-unnamed-nested.fx": SECTION_341,
    "macros/module-macro-unnamed.fx": SECTION_341,
    "macros/module-macro-with-desc-unknown.fx": SECTION_341,
    "macros/module-macro-with-desc.fx": SECTION_341,
    "macros/module-macro-with-known.fx": SECTION_341,
    "macros/module-macro-writes-if.fx": SECTION_341,
    "module-files/gives-macros.fx": SECTION_341,
    "module-files/with-gives-items.fx": SECTION_341,
    "modules/module-gives-macros.fx": SECTION_341,
    "modules/module-gives-marks.fx": SECTION_341,
    "modules/module-macros-paths.fx": SECTION_341,
    "modules/with-expression.fx": SECTION_341,
    "modules/with-gives-macros.fx": SECTION_341,
    "modules/with-gives-marks.fx": SECTION_341,
    "top-include/include-gives-marks.fx": SECTION_341,
    "top-include/include-module-frame.fx": SECTION_341,
    "top-include/module-macro-include.fx": SECTION_341,
}


def programs():
    out = []
    for d, _, fs in os.walk(PROGRAMS):
        for f in sorted(fs):
            if f.endswith(".fx"):
                p = os.path.join(d, f)
                with open(p, encoding="utf-8", errors="replace") as h:
                    if "define-syntax" in h.read():
                        out.append(p)
    return sorted(out)


def run(argv):
    try:
        r = subprocess.run(argv, capture_output=True, text=True, timeout=300)
    except subprocess.TimeoutExpired:
        return "timeout"
    if r.returncode != 0:
        return "status %d: %s" % (r.returncode, (r.stderr.strip().splitlines() or [""])[-1])
    return r.stdout


# A node's head, `(KIND "FILE" LINE POSITION`: a part an expansion made has
# that expansion's number above EXPANSION_SPAN in its position (C557,
# fx26/macros-driver.kfx's `drive-position`), the engine's of the program
# and kc's of the form, so the two are compared below it.
NODE = re.compile(r'\((0|1) ("(?:[^"\\]|\\.)*") (-?\d+) (\d+)')
EXPANSION_SPAN = 1 << 32


def placed(text):
    """`text`, each node's position below EXPANSION_SPAN."""
    return NODE.sub(lambda m: "(%s %s %s %d" % (m.group(1), m.group(2), m.group(3), int(m.group(4)) % EXPANSION_SPAN), text)


def compare(path):
    whole = run([ENGINE, "--expanded-located", path])
    alone = run([KC, "--expanded-located", path])
    whole, alone = placed(whole), placed(alone)
    if whole == alone:
        return path, None
    w, a = whole.splitlines(), alone.splitlines()
    for i in range(max(len(w), len(a))):
        x = w[i] if i < len(w) else "(none)"
        y = a[i] if i < len(a) else "(none)"
        if x != y:
            k = next((j for j in range(min(len(x), len(y))) if x[j] != y[j]), min(len(x), len(y)))
            return path, "line %d, at %d:\n  engine: %s\n  kc:     %s" % (i + 1, k, x[max(0, k - 150):k + 250], y[max(0, k - 150):k + 250])
    return path, "differ"


def main():
    verbose = "-v" in sys.argv[1:]
    given = [a for a in sys.argv[1:] if a != "-v"]
    ps = given or programs()
    with concurrent.futures.ThreadPoolExecutor(max_workers=os.cpu_count() or 4) as ex:
        results = list(ex.map(compare, ps))
    bad, known_agree, known = [], [], 0
    for p, why in results:
        rel = os.path.relpath(p, PROGRAMS)
        if why is None:
            if rel in KNOWN:
                known_agree.append(rel)
        elif rel in KNOWN:
            known += 1
            if verbose:
                print("known: %s: %s" % (rel, KNOWN[rel]))
        else:
            bad.append((rel, why))
    for rel, why in bad:
        print("DIFFERS: %s: %s" % (rel, why))
    for rel in known_agree:
        print("agrees now, take it out of KNOWN: %s" % rel)
    print("kc-expanded: %d programs, %d agree, %d known to differ, %d differ"
          % (len(results), sum(1 for _, w in results if w is None), known, len(bad)))
    sys.exit(1 if bad or known_agree else 0)


if __name__ == "__main__":
    main()

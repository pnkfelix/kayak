"""kc's steps (docs/research/kc.md): each program of tests/kc/stepN/,
compiled by each of kc's back ends that takes it, run, and its value
compared with the one it states (`;; => V`), which must be Fixpt's (the
pinned Fixpt's `eval`, on the fx-cells-rsinterp machine).

usage: python3 -I scripts/kc-steps.py [--edits] [--scope-compare] [--forms-check] [--no-marks] [--marks-check]

  --edits  the edits alone (`cutoff`, `moves`, `expansions`, `plains`): what runs
           again as programs are edited, each its own database, cold; no
           sweep, no Fixpt, no Rust (scripts/pre-check.sh runs it, C664,
           the user: "especially while we are doing surgery on the
           incremental internals").

  native  every program: `kc build` (C419), its objects assembled and
          linked by kc with the system's cc against crates/kayak-kcrt, run;
          and `kc run` (C451), the same code in process, its output and
          status the executable's;
  rust    the KFX programs (`.kfx`): `kc --rust`, each a module of one
          crate (target/kc-rust), built once and run.

The programs are swept by WORKERS at once (C551), every worker on one
database (C560, kc's database safe for runs at once since C559:
target/kc-steps/shared.db), kept from run to run, so that a run whose kc
is the last's begins warm (a database of another kc's identity reads as
empty); each program built by the first worker free, the slowest begun
first; beside them, the edits (`cutoff`, `expansions`), the convention and
the Rust crate, each its own database, cold, or none. Fixpt's answer to a program that reads nothing of the world is
asked once at the pin (scripts/fixptcache.py, target/fixpt-cache/).

And early cutoff, as kc's database does it (C399): a program compiled,
then edited to text that means the same (spaces, a comment) runs again
only what reads the text (`checked`, `l0`), not the back end after it,
whose input, `l0`'s value, is as it was; edited to another value, the back
end runs too.

And warm (C463): after the sweep, each program built again, nothing
changed, with the database its worker left: no query body may run. And
early cutoff of the kinds of item kc has grown since (C463): a datatype,
a module's value, a global a closure captures, a prompt's body; a core
form's keyword and a literal never looked up as a global's name.

And a file's macros (C445): each form's expansion a query of its own, an
edit expands again only the forms that name what it changed.

And kc's own convention (C451): a recursion past the stack's limit fails
as kc says it, and a loop past a slice of fuel runs on, built and in
process alike.

And kc's collector (C453): each program in process again with a heap of a
few words, so that nearly every allocation collects, its output and status
the executable's; and a program whose garbage passes a built program's
heap many times over.
"""

import concurrent.futures
import importlib.util
import os
import queue
import re
import shutil
import subprocess
import sys
import threading

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fixptcache  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TESTS = os.path.join(ROOT, "tests", "kc")
WORK = os.path.join(ROOT, "target", "kc-steps")
KC = os.path.join(ROOT, "target", "release", "kc")
RT = os.path.join(ROOT, "target", "release", "libkayak_kcrt.a")
LIBS = ["-lgcc_s", "-lutil", "-lrt", "-lpthread", "-lm", "-ldl", "-lc"]


def fixpt():
    rev = open(os.path.join(ROOT, "FIXPT_REV")).read().strip()
    p = os.path.join(ROOT, "target", "fixpt", "fixpt-" + rev)
    return p if os.path.exists(p) else None


def stated(path):
    for line in open(path):
        if line.startswith(";; => "):
            return line[len(";; => "):].strip()
    sys.exit("kc-steps: %s states no value" % path)


def programs():
    out = []
    for step in sorted(os.listdir(TESTS)):
        d = os.path.join(TESTS, step)
        if os.path.isdir(d):
            for f in sorted(os.listdir(d)):
                if f.endswith(".fx") or f.endswith(".kfx"):
                    out.append(os.path.join(d, f))
    return out


# `--scope-compare` (C708): every kc run so, each form checked anew
# checked too in the scope a query of it would have, a difference a refusal.
# `--forms-check` (C714): every kc run so, `checked` its forms' queries'.
# `--no-marks` (C734), `--whole-check` (C739): the default's opposites.
KC_FLAGS = [f for f in ("--scope-compare", "--forms-check", "--marks", "--marks-check", "--no-marks", "--whole-check") if f in sys.argv[1:]]


def run(args, **kw):
    # Its standard input empty, at its end (C546), as Fixpt's tests have
    # it: a program that reads (`read-byte`) takes nothing of the check's.
    kw.setdefault("stdin", subprocess.DEVNULL)
    if KC_FLAGS and args and args[0] == KC:
        args = [args[0]] + KC_FLAGS + list(args[1:])
    return subprocess.run(args, capture_output=True, text=True, **kw)


def bodies_ran(stderr):
    """The queries `kc --stats` says ran."""
    for line in stderr.splitlines():
        if "query bodies ran:" in line:
            return sorted(line.split("query bodies ran:")[1].split())
    return None


# The check's own queries (C714's forms' check, under `--forms-check`;
# `mfacts`, `mfacts-all`, made of the check either way): what an edit
# runs is compared without them. These lists are of what runs after the
# check, the items, their code, `objects`; the check's own cutoff is its
# queries' (docs/research/check-per-form.md).
CHECK_QUERIES = {"fcheck", "fpre", "fshown", "fiface", "pcheck", "ptypes", "pplain", "pforms", "plemmas", "fpre-chunk", "fcheck-chunk", "cname", "mfacts", "mfacts-all"}


def ran_as(got, want):
    """Whether the bodies `got` ran are `want`, the check's own aside."""
    if got is None:
        return False
    return [g for g in got if g not in CHECK_QUERIES] == [w for w in want if w not in CHECK_QUERIES]


TWO = """(define inc (subr pure (int) int) (lambda (n) %s))
(define dbl (subr pure (int) int) (lambda (n) (* n 2)))
(dbl (inc 3))
"""


def moves():
    """Forms moved (C609): the wrongs found."""
    wrong = []
    p = os.path.join(WORK, "moves.fx")
    db = os.path.join(WORK, "moves.db")
    s = os.path.join(WORK, "moves.s")
    fresh(db)
    for (pre, mid), want, why in [(("", ""), None, "cold"),
                                  (("\n\n", ""), [], "blank lines above every form"),
                                  (("\n\n", "\n  ; a comment\n"), [], "a comment after a form"),
                                  # (C735: positions labels, an inserted form's below the
                                  # first's, no other moved: `seen` not again, as it was.)
                                  (("(define zz int 1)\n", "\n  ; a comment\n"),
                                   ["asm", "asm-item", "checked", "ffiles", "l0-item", "mfacts"], "a form put first: it alone")]:
        open(p, "w").write(MOVES % (pre, mid))
        r = run([KC, "--db", db, "--stats", "--asm", p, s])
        got = bodies_ran(r.stderr)
        if r.returncode != 0:
            wrong.append("moves: %s: kc --asm: %s" % (why, r.stderr.strip()[-300:]))
        elif want is not None and not ran_as(got, want):
            wrong.append("moves: %s: ran %s, not %s" % (why, got, want))
    # A file's macros imported (C608), the file's forms moved: `file-macros`
    # packs them (each where the one before ends), its value as it was, so
    # no expansion again; `file-places` says where they are.
    main = os.path.join(WORK, "moves-imports.fx")
    lib = os.path.join(WORK, "moves-imports-lib.fx")
    fresh(db)
    for pre, mid, want, why in [("", "", None, "an import, cold"),
                                (";; a comment\n\n", "", ["file-macros", "file-places"], "an import, the loaded file's forms moved"),
                                (";; a comment\n\n", "\n\n", [], "an import, a blank line in the program")]:
        open(lib, "w").write(pre + IMPORTS_LIB % (">", "2"))
        open(main, "w").write(IMPORTS.replace('"imports-lib.fx"', '"moves-imports-lib.fx"').replace("(define y", mid + "(define y"))
        r = run([KC, "--db", db, "--stats", "--check", main])
        got = bodies_ran(r.stderr)
        if r.returncode != 0:
            wrong.append("moves: %s: kc --check: %s" % (why, r.stderr.strip()[-300:]))
        elif want is not None and not ran_as(got, want):
            wrong.append("moves: %s: ran %s, not %s" % (why, got, want))
    # A refusal said where it is, its form moved: a form's places are its
    # own, `fplace` says where it is (`kc-placed`).
    fresh(db)
    for pre in ["", "\n\n\n"]:
        open(p, "w").write(pre + "(define a int 1)\n(define b int (+ a #t))\n")
        r = run([KC, "--db", db, "--check", p])
        line = 2 + len(pre)
        if "%s:%d:" % (p, line) not in r.stderr:
            wrong.append("moves: a refusal after %d blank lines: not said at line %d: %s" % (len(pre), line, r.stderr.strip()[-300:]))
    return wrong


def refusals():
    """kc-bench's session (C721): a form's edit refused, undone, refused
    again, then fixed by another edit; each step's build, run, against one
    built from scratch. A node held past the refusal and cleaned when it
    is fixed must be current then (the reload that lost a read's change)."""
    spec = importlib.util.spec_from_file_location("kc_bench", os.path.join(ROOT, "scripts", "kc-bench.py"))
    kb = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(kb)
    wrong = []
    p = os.path.join(WORK, "refusals.fx")
    db = os.path.join(WORK, "refusals.db")
    fresh(db)

    def built(d, out):
        r = run([KC, "--db", d, "--rt", RT, "build", p, out])
        if r.returncode != 0:
            return ("refused", r.returncode)
        x = subprocess.run([out], capture_output=True, text=True)
        return ("ran", x.returncode, x.stdout)

    for name, text, need in kb.session(20):
        open(p, "w").write(text)
        got = built(db, os.path.join(WORK, "refusals"))
        scratch = os.path.join(WORK, "refusals-scratch.db")
        fresh(scratch)
        want = built(scratch, os.path.join(WORK, "refusals-scratch"))
        if got != want:
            wrong.append("refusals: %s: %s, from scratch %s" % (name, got, want))
    return wrong


def structure():
    """Edits of a plain program's shape mid-file (C732): a form put in, and
    called; taken out again; one put in that nothing calls, taken out; a
    form renamed with its call; one moved; one deleted that another calls
    (refused), and put back. Each step's build, run, against one built from
    scratch. Taking a form out crashed kc (its item asked as a reader of it
    was verified, of a key the program no longer defines)."""
    spec = importlib.util.spec_from_file_location("kc_bench", os.path.join(ROOT, "scripts", "kc-bench.py"))
    kb = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(kb)
    base = kb.program(20, {}).rstrip("\n").split("\n")
    procs = [i for i, l in enumerate(base) if l.startswith("(define p")]
    mid, last = procs[10], len(base) - 1
    extra = "(define extra (subr pure (int) int) (lambda (n) (- n 1)))"

    def text(lines):
        return "\n".join(lines) + "\n"

    called = base[:mid] + [extra] + base[mid:last] + ["(+ (extra 4) " + base[last] + ")"]
    unused = base[:mid] + [extra] + base[mid:]
    renamed = [l.replace("p12", "q12") for l in base]
    moved = base[:procs[3]] + base[procs[3] + 1:procs[15]] + [base[procs[3]]] + base[procs[15]:]
    callee = re.search(r"\((p[0-9]+) ", base[last]).group(1)
    used = [l for l in base if not l.startswith("(define %s " % callee)]
    steps = [("base", base), ("put in, called", called), ("taken out", base), ("put in", unused), ("taken out again", base),
             ("renamed", renamed), ("named back", base), ("moved", moved), ("moved back", base),
             ("deleted, called", used), ("put back", base)]
    wrong = []
    p = os.path.join(WORK, "structure.fx")
    db = os.path.join(WORK, "structure.db")
    fresh(db)

    def built(d, out):
        r = run([KC, "--db", d, "--rt", RT, "build", p, out])
        if r.returncode != 0:
            return ("refused", r.returncode, [l for l in r.stderr.splitlines() if "panicked" in l or "non-pair" in l])
        x = subprocess.run([out], capture_output=True, text=True)
        return ("ran", x.returncode, x.stdout)

    for name, lines in steps:
        open(p, "w").write(text(lines))
        got = built(db, os.path.join(WORK, "structure"))
        scratch = os.path.join(WORK, "structure-scratch.db")
        fresh(scratch)
        want = built(scratch, os.path.join(WORK, "structure-scratch"))
        if got != want:
            wrong.append("structure: %s: %s, from scratch %s" % (name, got, want))
    return wrong


def cutoff():
    """What runs again after edits: the wrongs found."""
    p = os.path.join(WORK, "cutoff.fx")
    db = os.path.join(WORK, "cutoff.db")
    s = os.path.join(WORK, "cutoff.s")
    fresh(db)
    wrong = []
    # The forms are inputs, set by the driver from one reading of the text
    # (C414): no query reads the whole program but the checker. The whole
    # program's assembly is not kept in the database's files (C417): the
    # file it was written to is, its fingerprint the one the database has.
    # A form's item asks its module facts (C614, `mfacts`), made again when
    # its located form is another; once a check, the program's
    # (`mfacts-all`), cut off when they are as they were.
    for text, want in [("42\n", ["asm", "asm-item", "checked", "ffiles", "l0-item", "mfacts", "mfacts-all"]),
                       # The same datum: the forms' inputs the same, all else
                       # spared; the check too, its forms' places their own
                       # (C609), a form laid out anew where it was.
                       ("  42   ; the same value, written otherwise\n", []),
                       ("42\n", []),
                       ("43\n", ["asm", "asm-item", "checked", "ffiles", "l0-item", "mfacts"]),
                       ("43\n", []),
                       # Two procedures and a call: one body edited, the other's
                       # form, item and code spared; the edited one's interface the
                       # same, so no other item again (C407, C414).
                       (TWO % "(+ n 1)", None),
                       (TWO % "(+ n 2)", ["asm", "asm-item", "checked", "ffiles", "interface", "l0-item"])]:
        open(p, "w").write(text)
        r = run([KC, "--db", db, "--stats", "--asm", p, s])
        got = bodies_ran(r.stderr)
        if want is not None and not ran_as(got, want):
            wrong.append("cutoff: after %r, ran %s, not %s" % (text, got, want))
    # A core form's keyword and a literal, never a global's name (C463): a
    # program of them, cold, runs what `42` does, no `form` or `interface`
    # of `lambda`, `if`, `#t` ...
    for text in ["(let ((x 1)) (if (and #t #f) ((lambda ((y int)) y) x) (begin #u 2)))\n"]:
        fresh(db)
        open(p, "w").write(text)
        got = bodies_ran(run([KC, "--db", db, "--stats", "--asm", p, s]).stderr)
        if not ran_as(got, ["asm", "asm-item", "checked", "ffiles", "l0-item", "mfacts", "mfacts-all"]):
            wrong.append("cutoff: %r, cold, ran %s, not as `42`" % (text, got))
    # The kinds of item since (C463), each: cold; the same; another
    # procedure's body edited, it alone; then the kind's own edit.
    one = ["asm", "asm-item", "checked", "ffiles", "interface", "l0-item"]
    for kind, tmpl, edit, want in GROWN:
        fresh(db)
        for args, w in [(("a", "(* n 2)"), None), (("a", "(* n 2)"), []), (("a", "(* 2 n)"), one), (("b", "(* 2 n)"), want)]:
            open(p, "w").write(tmpl % (edit[args[0]], args[1]))
            r = run([KC, "--db", db, "--stats", "--asm", p, s])
            got = bodies_ran(r.stderr)
            if r.returncode != 0:
                wrong.append("cutoff: %s: kc --asm: %s" % (kind, r.stderr.strip()[-300:]))
                break
            if w is not None and not ran_as(got, w):
                wrong.append("cutoff: %s, edit %s %s: ran %s, not %s" % (kind, args[0], args[1], got, w))
    # A load (C471): what a program loads an input too, its forms spliced in
    # as the program's; an edit of the loaded file, the program's own text as
    # it was, runs what an edit of one item does. A file of no parameters'
    # value; a file of a place's procedure (its maker one item, C471).
    for kind, prog, name, loaded, edits in LOADS:
        fresh(db)
        open(p, "w").write(prog)
        for k, w in [(0, None), (0, []), (1, one)]:
            open(os.path.join(WORK, name), "w").write(loaded % edits[k])
            r = run([KC, "--db", db, "--stats", "--asm", p, s])
            got = bodies_ran(r.stderr)
            if r.returncode != 0:
                wrong.append("cutoff: %s: kc --asm: %s" % (kind, r.stderr.strip()[-300:]))
                break
            if w is not None and not ran_as(got, w):
                wrong.append("cutoff: %s, edit %s: ran %s, not %s" % (kind, edits[k], got, w))
    return wrong


# Each: the program, the file it loads (written beside it), that file's
# text with a slot, and the slot's text before and after the edit.
LOADS = [
    ("a loaded file's value", """(define m (load-module "cutoff-loaded.fx"))
(define dbl (subr pure (int) int) (lambda (n) (* n 2)))
(+ (with m (get)) (dbl 3))
""", "cutoff-loaded.fx", """(define v int %s)
(define get (subr pure () int) (lambda () (* v 2)))
""", ["5", "6"]),
    ("a file of a place's procedure", """(define f (subr (maxeff (alloc @w) (read @globals) spin) (int) int)
  (lambda (a) (letrena q (let ((x ((proj (load-module "cutoff-place.fx") q)))) (with x (bump a))))))
(define dbl (subr pure (int) int) (lambda (n) (* n 2)))
(+ (f 3) (dbl 3))
""", "cutoff-place.fx", """(module-parameters ((p place)))
(define n (ref int p) (new 0))
(define bump (subr (maxeff (read p) (write p)) (int) int)
  (lambda (k) (begin (set n %s) (get n))))
""", ["(+ k (get n))", "(+ (get n) k)"]),
]


# Each: its program, a slot for the kind's own text (`a`, then `b`) and one
# for another procedure's body; what the kind's edit runs. A datatype's
# variants changed: a `tagcase` of it lowered again, its code the same,
# cut off; the datatype's own code made again. A module's value, a
# captured global's: that item alone. A prompt's body made an abort: that
# item, and `abort-current-continuation` looked up as a global's name
# (unlike a keyword, a program may define one), whether one comes before
# it a query of its own (`seen`, C609), only where the program defines the
# name (C627): here none. A datatype's edit asks its type's form's and its
# constructor's files again (`ffiles`, C663; C627: keyed as data, each
# located), their module facts not (the files as they were).
GROWN = [
    ("a datatype", """(define-datatype shape (circle int) (square %s))
(define area (subr pure (shape) int) (lambda (s) (tagcase s (circle (r) (* 3 (* r r))) (else x 0))))
(define dbl (subr pure (int) int) (lambda (n) %s))
(+ (area (circle 2)) (dbl 3))
""", {"a": "int", "b": "int int"}, ["asm", "asm-item", "checked", "ffiles", "ffiles", "interface", "l0-item", "l0-item"]),
    ("a module's value", """(define m (module (define v int %s) (define get (subr pure () int) (lambda () (* v 2)))))
(define dbl (subr pure (int) int) (lambda (n) %s))
(+ (with m (get)) (dbl 3))
""", {"a": "5", "b": "6"}, ["asm", "asm-item", "checked", "ffiles", "interface", "l0-item"]),
    # A module made as a value (C614): its maker's item alone, its files
    # asked again (its located form another; `ffiles`, C663), no other's.
    ("a module made as a value", """(define-type box (moduleof (val get (subr pure () int))))
(define mk (subr pure (int) box) (lambda (n) (module (define get (subr pure () int) (lambda () (+ n %s))))))
(define dbl (subr pure (int) int) (lambda (n) %s))
(+ (let ((m (mk 1))) (with m (get))) (dbl 3))
""", {"a": "1", "b": "2"}, ["asm", "asm-item", "checked", "ffiles", "interface", "l0-item"]),
    ("a captured global", """(define k int %s)
(define mk (subr (read (globals k)) () (subr pure (int) int)) (lambda () (let ((j k)) (lambda ((x int)) (* x j)))))
(define dbl (subr pure (int) int) (lambda (n) %s))
(+ ((mk) 2) (dbl 3))
""", {"a": "5", "b": "6"}, ["asm", "asm-item", "checked", "ffiles", "interface", "l0-item"]),
    ("a prompt's body", """(define t (prompt-tag int int (maxeff spin (read (globals t))) @p) (make-continuation-prompt-tag))
(define f (subr (maxeff spin (read (globals t))) (int) int) (lambda (n) (prompt t %s (lambda ((v int)) (+ v 1)))))
(define dbl (subr pure (int) int) (lambda (n) %s))
(+ (f 3) (dbl 3))
""", {"a": "(+ n 1)", "b": "(abort-current-continuation t n)"},
     ["asm", "asm-item", "checked", "ffiles", "form", "interface", "interface", "l0-item"]),
]


# Forms moved, and nothing else (C609): what kc keeps of a form says where
# its parts are within it, so a form moved is a form as it was. Each step:
# the program and the loaded file, what may run (`seen`, whether a name
# comes before a form, as positions move, cut off there) and what must not.
MOVES = """%s(define inc (subr pure (int) int) (lambda (n) (+ n 1)))
(define h (subr pure ((productof (#:w int) (#:h int))) int) (lambda (r) (extract r #:h)))
(define dbl (subr pure (int) int) (lambda (n) (* n 2)))%s
(dbl (inc (h (product (#:w 1) (#:h 2)))))
"""


MACROS = """(define-syntax inc
  (macro (_ expr) expr)
  (syntax-rules ((_ e) %s)))
(define double (subr pure (int) int) (lambda (n) %s))
(define-syntax inc2
  (macro (_ expr) expr)
  (syntax-rules ((_ e) (inc (inc e)))))
(define f (subr pure (int) int) (lambda (n) (inc2 n)))
(+ (f 3) (- (double 1) 2))
"""


def expansions():
    """What a file's macros expand again after edits (C445): each form a
    query of its own, reading the macros it names, and the shapes of the
    globals it names, alone: the wrongs found. `(expansion, macros-for)`,
    how many of each ran."""
    p = os.path.join(WORK, "expansions.fx")
    db = os.path.join(WORK, "expansions.db")
    fresh(db)
    wrong = []
    body = "(* n 2)"
    for text, want, why in [(MACROS % ("(+ e 1)", body), (5, 5), "cold"),
                            (MACROS % ("(+ e 1)", body), (0, 0), "the same"),
                            # A procedure's body: its form alone; what names it,
                            # its entry the same, spared.
                            (MACROS % ("(+ e 1)", "(* 2 n)"), (1, 1), "a body edited"),
                            # A macro: it, and what names it, to a fixed point
                            # (`inc2`'s definition, `f`), and no other.
                            (MACROS % ("(+ 1 e)", "(* 2 n)"), (3, 3), "a macro edited"),
                            # A form put first: it alone expanded; the scopes'
                            # queries again, their values the same.
                            ("(define unused int 9)\n" + MACROS % ("(+ 1 e)", "(* 2 n)"), (1, 3), "a form put first")]:
        open(p, "w").write(text)
        r = run([KC, "--db", db, "--stats", "--check", p])
        got = bodies_ran(r.stderr) or []
        n = (got.count("expansion"), got.count("macros-for"))
        if r.returncode != 0:
            wrong.append("expansions: %s: kc --check: %s" % (why, r.stderr.strip()))
        elif n != want:
            wrong.append("expansions: %s: ran %d expansions and %d macros-for, not %d and %d" % (why, n[0], n[1], want[0], want[1]))
    # A procedural macro (C446): its transformer's answers queries' values,
    # kept in the database; a use's expansion again only when its form is
    # edited. Each form is expanded once (C449): a request is asked as the
    # expansion goes, of the `phase1` query, not answered between runs of
    # it (C446's restart, which ran the `define-syntax`'s and `f`'s twice).
    # The transformer compiled by kc (C447), its phase-1 program a file of
    # the database: cold, its 9 definitions' code (the prelude's 6, the
    # transformer, kc's reader and `%phase1-apply`, C448); a use's operand
    # edited, none: the use is given to the program built, a run alone.
    fresh(db)
    for text, want, why in [(PROCEDURAL % "n", (4, 4, 9), "procedural, cold"),
                            (PROCEDURAL % "n", (0, 0, 0), "procedural, the same"),
                            (PROCEDURAL % "(+ n 1)", (1, 1, 0), "procedural, a use's operand edited")]:
        open(p, "w").write(text)
        r = run([KC, "--db", db, "--stats", "--check", p])
        got = bodies_ran(r.stderr) or []
        n = (got.count("expansion"), got.count("macros-for"), got.count("asm-item"))
        if r.returncode != 0:
            wrong.append("expansions: %s: kc --check: %s" % (why, r.stderr.strip()))
        elif n != want:
            wrong.append("expansions: %s: ran %d expansions, %d macros-for and %d asm-items, not %d, %d and %d" % ((why,) + n + want))
    # A program's `import-with-syntax` (C608): what it reads of the loaded
    # file a query of its own, `file-macros` (the file's forms, but that a
    # definition's body is its name alone), of the file's text alone, an
    # input of its own (`ltext`). A body edited, in place or longer: that
    # query again, its value the same, and no expansion; the macro edited:
    # the import, and each use of it, and no other.
    main = os.path.join(WORK, "imports.fx")
    lib = os.path.join(WORK, "imports-lib.fx")
    fresh(db)
    open(main, "w").write(IMPORTS)
    for (op, body), want, why in [((">", "2"), (5, 5, 1), "an import, cold"),
                                  ((">", "2"), (0, 0, 0), "an import, the same"),
                                  ((">", "3"), (0, 0, 1), "an import, a loaded body edited"),
                                  ((">", "(+ 1 2)"), (0, 0, 1), "an import, a loaded body longer"),
                                  ((">=", "(+ 1 2)"), (3, 0, 1), "an import, its macro edited")]:
        open(lib, "w").write(IMPORTS_LIB % (op, body))
        r = run([KC, "--db", db, "--stats", "--check", main])
        got = bodies_ran(r.stderr) or []
        n = (got.count("expansion"), got.count("macros-for"), got.count("file-macros"))
        if r.returncode != 0:
            wrong.append("expansions: %s: kc --check: %s" % (why, r.stderr.strip()))
        elif n != want:
            wrong.append("expansions: %s: ran %d expansions, %d macros-for and %d file-macros, not %d, %d and %d" % ((why,) + n + want))
    return wrong


IMPORTS = """(define lib (load-module "imports-lib.fx"))
(import-with-syntax lib)
(define x int (clamp 30))
(define y int (clamp 3))
(+ x (+ y (scale 2)))
"""

IMPORTS_LIB = """(define limit int 10)
(define-syntax clamp (macro (_ expr) expr)
  (syntax-rules ((_ e) (let ((v e)) (if (%s v limit) limit v)))))
(define scale (subr pure (int) int) (lambda (n) (* n %s)))
"""


PROCEDURAL = """(define-syntax twice
  (er-macro-transformer
    (lambda (form rename compare) `(,(rename '+) ,(car (cdr form)) ,(car (cdr form))))))
(define f (subr pure (int) int) (lambda (n) (twice %s)))
(define g (subr pure (int) int) (lambda (n) (* n 2)))
(+ (f 3) (g 1))
"""


# What a task program may also write at more than one worker: each an
# order its tasks may run in (FX-26 admits it), not the one a worker runs
# them in. `icell-claim` (C657): its two waiters on two workers send to the
# counter in either order, 10 times the first's then the second's.
ADMITTED_AT_MANY = {
    os.path.join("tasks", "icell-claim.fx"): ["#u\n#u\n#u\n#u\n#u\n1042\n"],
}

# The heap `kc run --heap` is given (C453): its words.
TINY_HEAP = 64

CONVENTION = {
    # Past the stack's limit (C451): a failure, as kc says it, by both.
    "deep": ("(define down (subr (maxeff spin (read (globals down))) (int) int) (lambda (n) (if (zero? n) 0 (+ 1 (down (- n 1))))))\n"
             "(down 1000)\n(down 100000000)\n",
             "1000\n", "evaluation failed: stack overflow\n", 1),
    # Fuel spent and given again by `poll`, a slice at a time (2^20 calls).
    # Garbage past the heap many times over (C453): 20000 rounds of a list
    # of 1000, an array and a closure, some 330 MB made, a list a global
    # keeps and a closure another keeps across every collection.
    "collected": ("(define build (subr (maxeff spin (read (globals build))) (int (listof int)) (listof int))\n"
                  "  (lambda (n acc) (if (zero? n) acc (build (- n 1) (cons n acc)))))\n"
                  "(define total (subr (maxeff spin (read (globals total))) ((listof int) int) int)\n"
                  "  (lambda (l acc) (if (null? l) acc (total (cdr l) (+ acc (car l))))))\n"
                  "(define keep (listof int) (build 100 nil))\n"
                  "(define adder (subr (maxeff) (int) (subr (maxeff) (int) int)) (lambda (k) (lambda (x) (+ x k))))\n"
                  "(define add7 (subr (maxeff) (int) int) (adder 7))\n"
                  "(define churn (subr (maxeff spin (read (globals churn build total adder))) (int int) int)\n"
                  "  (lambda (k acc)\n"
                  "    (if (zero? k) acc\n"
                  "        (let* ((a (make-array 50 k)) (f (adder k)) (l (build 1000 nil)))\n"
                  "          (churn (- k 1) (+ acc (+ (total l 0) (f (array-ref a 49)))))))))\n"
                  "(churn 20000 0)\n(total keep 0)\n(add7 1)\n",
                  "10410020000\n5050\n8\n", "", 0),
    "fuel": ("(define loop (subr (maxeff spin (read (globals loop))) (int int) int) (lambda (n acc) (if (zero? n) acc (loop (- n 1) (+ acc 1)))))\n"
             "(loop 3000000 0)\n",
             "3000000\n", "", 0),
}


# A task's read or write parked, not the thread blocked (C547): a ticker
# task sleeping 100 ms wakes in time (1) though another task reads a byte
# that comes 0.8 s late, or writes 1 MB to a pipe not read for 0.8 s.
# Fixpt's block the thread (it gives 0); kc's is the async form, the
# user's choice, so these are checked here, not against Fixpt.
PARKING = {
    "read": ('(define-type byte-result (sumof (byte u8) (eof unit) (failed io-error)))\n(define* code (subr pure (byte-result) int)\n  (lambda (b) (tagcase b (byte k (u8->int k)) (eof u -1) (failed e -2))))\n(define start i64 (clock))\n(define got (icell int @g) (make-icell))\n(define woke (icell i64 @w) (make-icell))\n(define reader (addr int @p) (spawn (box int r) (icell-put! got (code (read-byte)))))\n(define ticker (addr int @p) (spawn (box int r) (begin (sleep-until (i64+ start (int->i64 100000000))) (icell-put! woke (i64- (clock) start)))))\n(let* ((w (icell-get woke)) (b (icell-get got)))\n  (list b (if (i64< w (int->i64 400000000)) 1 0)))\n', "(90 1)"),
    "write": ('(define* done? (subr pure ((sumof (done unit) (failed io-error))) int)\n  (lambda (r) (tagcase r (done u 1) (failed e 0))))\n(define* doubled (subr spin (string int) string) (lambda (s n) (if (= n 0) s (doubled (string-append s s) (- n 1)))))\n(define big string (doubled "0123456789abcdef" 16))\n(define start i64 (clock))\n(define wrote (icell int @g) (make-icell))\n(define woke (icell i64 @w) (make-icell))\n(define writer (addr int @p) (spawn (box int r) (icell-put! wrote (done? (write-err big)))))\n(define ticker (addr int @p) (spawn (box int r) (begin (sleep-until (i64+ start (int->i64 100000000))) (icell-put! woke (i64- (clock) start)))))\n(let* ((w (icell-get woke)) (b (icell-get wrote)))\n  (list b (if (i64< w (int->i64 400000000)) 1 0) (string-length big)))\n', "(1 1 1048576)"),
}


def parking():
    import time
    wrong = []
    for name, (text, want) in PARKING.items():
        src = os.path.join(WORK, "parking-%s.fx" % name)
        open(src, "w").write(text)
        exe = src[:-3]
        r = run([KC, "--rt", RT, "build", src, exe])
        if r.returncode != 0:
            wrong.append("parking %s: kc build: %s" % (name, r.stderr.strip()))
            continue
        for how, args in (("built", [exe]), ("kc run", [KC, "run", src])):
            p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            time.sleep(0.8)
            out, err = p.communicate(b"Z" if name == "read" else b"", timeout=120)
            got = (out.decode().strip().splitlines() or [""])[-1]
            if got != want or (name == "write" and len(err) != 1048576):
                wrong.append("parking %s: %s gives %r and %d bytes of error, not %r"
                             % (name, how, got, len(err), want))
    return wrong


def convention():
    """kc's own convention (C451), in a built program and in process: a
    stack's limit checked at each entry, and fuel."""
    wrong = []
    for name, (text, out, err, status) in CONVENTION.items():
        src = os.path.join(WORK, "convention-%s.kfx" % name)
        open(src, "w").write(text)
        exe = src[:-4]
        r = run([KC, "--rt", RT, "build", src, exe])
        if r.returncode != 0:
            wrong.append("convention %s: kc build: %s" % (name, r.stderr.strip()))
            continue
        for how, args in (("built", [exe]), ("kc run", [KC, "run", src])):
            r = run(args)
            if (r.stdout, r.stderr, r.returncode) != (out, err, status):
                wrong.append("convention %s: %s gives %r %r %d, not %r %r %d"
                             % (name, how, r.stdout, r.stderr, r.returncode, out, err, status))
    return wrong


# How many programs are swept at once (C551), each worker with a database
# of its own: a program's cold build compiles what it shares with the others
# (the runtime's routines, the prelude's items) once in each.
WORKERS = 16
# The sweep's one database (C559's step 3): every worker's at once, kept
# from one run to the next, so that a run whose kc is the last's begins
# warm (a database of another kc's identity is read as empty).
SHARED = os.path.join(WORK, "shared.db")

# Programs that read the world (a file by a path from where they are, the
# clock, the standard input): Fixpt asked each time, in their directory.
WORLDLY = ("loads", "tasks", "io")


def fixpt_gives(fx, p):
    """What Fixpt's `eval` says `p` is, as kc-steps reads its answer."""
    args = ["--fx26-machine", "fx-cells-rsinterp", "eval", p]
    if os.path.relpath(p, TESTS).split(os.sep)[0] in WORLDLY:
        r = run([fx] + args, cwd=os.path.dirname(p))
    else:
        r = fixptcache.run(fx, args, [p], keep=False)
    # Fixpt's warnings no part of the answer (C558): on stderr, after it,
    # they were taken for it.
    lines = [l for l in (r.stdout + fixptcache.unwarned(r.stderr)).splitlines() if l.strip() and not l.startswith(";")]
    got = lines[-1].split(" : ")[0] if lines else "(none)"
    if got.startswith("! evaluation failed: "):
        got = "! " + got[len("! evaluation failed: "):]
    return got


PLAIN = """;; a plain program (C698)%(lead)s
(define-datatype shape (circle int) (square int))
(define area (subr pure (shape) int)
  (lambda (s) (tagcase s (circle r (* 3 r)) (square w %(sq)s))))
(define a int 1)
(define-rec
  (ev? (subr pure (int) bool) (lambda (n) (if (= n 0) #t (od? (- n 1)))))
  (od? (subr pure (int) bool) (lambda (n) (if (= n 0) #f (ev? (- n 1))))))
%(e0)s(+ a 1)
(define %(b)s int 2)%(mid)s
%(pad)s%(dup)s%(ins)s(define c int (+ %(b)s (area (square %(k)s))))
(+ a 1)%(gap)s
(if (ev? 4) c 0)%(tail)s
"""

PLAIN_BASE = {"lead": "", "sq": "(* w w)", "e0": "", "b": "b", "mid": "", "dup": "", "ins": "", "k": "3", "gap": "", "tail": "", "pad": ""}

# Forms much alike between the edits (C740): an edit in two places far
# apart loaded as one in each, through a text of the first alone.
PLAIN_PAD = "".join("(define pad%d int %d)\n" % (i, i) for i in range(80))


def plains():
    """A plain program's load of the forms an edit touched alone (C698):
    each edit's build, from the last one's database, as a cold build of the
    same text gives (its refusal and its places, or its answer); and so
    with many forms between (C740: a name, and lines above it, edits in two
    places far apart)."""
    return plains_with("") + plains_with(PLAIN_PAD)


def plains_with(pad):
    wrong = []
    tag = "-pad" if pad else ""
    p = os.path.join(WORK, "plains%s.fx" % tag)
    db = os.path.join(WORK, "plains%s.db" % tag)
    cold = os.path.join(WORK, "plains%s-cold.db" % tag)
    exe = os.path.join(WORK, "plains%s.exe" % tag)
    fresh(db)

    def outcome(d):
        r = run([KC, "--db", d, "--rt", RT, "build", p, exe])
        if r.returncode != 0:
            # A panic's thread's number, each run's own.
            return ("refused", r.returncode, re.sub(r"\(\d+\) panicked", "panicked", r.stderr.strip()))
        x = run([exe])
        return ("ran", x.returncode, x.stdout)

    steps = [("cold", {}),
             ("a body", {"k": "4"}),
             ("a body's lines", {"sq": "(* w\n                 w)"}),
             ("a comment between forms", {"mid": "\n;; between\n"}),
             ("a comment first", {"lead": "\n;; first\n"}),
             ("a name", {"b": "bb"}),
             ("a definition put between", {"ins": "(define d int 5)\n"}),
             ("an expression put first", {"e0": "(+ a 2)\n"}),
             ("a form alike another", {"dup": "(+ a 1)\n"}),
             ("it taken out", {"dup": ""}),
             ("a parenthesis taken out", {"b": "b int 2 (define x"}),
             ("put back", {}),
             ("a type wrong", {"k": "#t"}),
             ("lines above it", {"lead": "\n\n\n", "k": "#t"}),
             ("right again", {}),
             ("the last form", {"tail": "\n(+ c 7)"}),
             ("a form after it", {"tail": "\n(+ c 7)\n(define z int 9)"}),
             ("a macro", {"tail": "\n(define-syntax m (syntax-rules () ((m x) x)))"}),
             ("none again", {}),
             ("two bodies far apart", {"sq": "(* w (+ w 1))", "k": "5"}),
             ("a comment first, a form last", {"lead": "\n;; first\n", "tail": "\n(+ c 8)"}),
             ("a form first, a body", {"e0": "(+ a 3)\n", "k": "6"}),
             ("none at last", {})]
    for why, edit in steps:
        args = dict(PLAIN_BASE, pad=pad)
        args.update(edit)
        open(p, "w").write(PLAIN % args)
        got = outcome(db)
        fresh(cold)
        want = outcome(cold)
        if got != want:
            wrong.append("plains%s: %s: %s, a cold build %s" % (tag, why, said(repr(got)), said(repr(want))))
    return wrong


def fresh(db):
    """Database `db` removed, its head and its files (`DB.d`), so that a
    worker begins cold."""
    if os.path.exists(db):
        os.remove(db)
    shutil.rmtree(db + ".d", ignore_errors=True)


def said(t):
    """A run's output for a wrong: its end, and its start too if it is long
    (C616: a panic's message is at its start, its backtrace after)."""
    return repr(t) if len(t) <= 600 else "%r ... %r" % (t[:300], t[-300:])


def swept(p, db):
    """`p` built, run, run in process and with a tiny heap, against what it
    states: the wrongs, the query bodies ran, and whether it ran in process
    and collected as its executable."""
    name = os.path.relpath(p, TESTS)
    want = stated(p)
    wrong, ran = [], 0
    exe = os.path.join(WORK, name.replace("/", "--"))
    # `kc build` (C419): its objects assembled and linked by kc.
    r = run([KC, "--db", db, "--rt", RT, "--stats", "build", p, exe])
    ran += int(r.stderr.split("kc: ")[-1].split()[0]) if "query bodies ran" in r.stderr else 0
    if r.returncode != 0:
        return ["%s: kc build: %s" % (name, r.stderr.strip())], ran, False, False
    r = run([exe])
    # Each top-level expression's value on a line; the last is stated.
    got = (r.stdout.strip().splitlines() or [""])[-1]
    if r.returncode != 0:
        # A failure, as `fixpt eval` says one: `! MESSAGE`.
        got = "! " + r.stderr.strip().split("evaluation failed: ")[-1]
    if got != want:
        wrong.append("%s: native gives %s, not %s" % (name, got, want))
    # `kc run` (C451): the same code in process, sealed in the code area
    # and called, its runtime KFX's: what it writes, and its status, the
    # executable's own.
    q = run([KC, "--db", db, "run", p])
    in_process = (q.stdout, q.stderr, q.returncode) == (r.stdout, r.stderr, r.returncode)
    if not in_process:
        wrong.append("%s: kc run gives %s %s %d, the executable %s %s %d"
                     % (name, said(q.stdout), said(q.stderr), q.returncode, said(r.stdout), said(r.stderr), r.returncode))
    # At two workers (K8 step 3a, `KAYAK_WORKERS`): a task program, built
    # and in process, as its executable at one; and so with each process
    # it spawns unmonitored placed on the second (K8 step 3.4,
    # `KAYAK_PLACE=spread`; what it says of how many, aside: a program that
    # fails says none).
    if name.split(os.sep)[0] == "tasks":
        also = ADMITTED_AT_MANY.get(name, [])
        for where, two in (("", dict(os.environ, KAYAK_WORKERS="2")),
                           ("placed ", dict(os.environ, KAYAK_WORKERS="2", KAYAK_PLACE="spread"))):
            for how, q in (("built", run([exe], env=two)), ("kc run", run([KC, "--db", db, "run", p], env=two))):
                rest = "".join(l + "\n" for l in q.stderr.splitlines() if not l.startswith("kayak: placed "))
                if (q.stdout, rest, q.returncode) != (r.stdout, r.stderr, r.returncode) and \
                        (q.stdout not in also or (rest, q.returncode) != (r.stderr, r.returncode)):
                    wrong.append("%s: %sat 2 workers, %s gives %s %s %d, the executable at 1 %s %s %d"
                                 % (name, where, how, said(q.stdout), said(q.stderr), q.returncode, said(r.stdout), said(r.stderr), r.returncode))
    # Placed (K8 step 3): a workers' program at two workers, each process
    # the first spawns placed on the second (`KAYAK_PLACE=spread`), built and
    # in process; as its executable at one, but that it says it placed some
    # and the second adopted each.
    if name.split(os.sep)[0] == "workers":
        two = dict(os.environ, KAYAK_WORKERS="2", KAYAK_PLACE="spread")
        for how, q in (("built", run([exe], env=two)), ("kc run", run([KC, "--db", db, "run", p], env=two))):
            lines = q.stderr.splitlines()
            told = [l for l in lines if l.startswith("kayak: placed ")]
            rest = "".join(l + "\n" for l in lines if not l.startswith("kayak: placed "))
            counts = [l[len("kayak: placed "):].split(", adopted ") for l in told]
            placed_ok = len(counts) == 1 and counts[0][0] == counts[0][1] and int(counts[0][0]) > 0
            if (q.stdout, rest, q.returncode) != (r.stdout, r.stderr, r.returncode) or not placed_ok:
                wrong.append("%s: placed at 2 workers, %s gives %s %s %d, the executable at 1 %s %s %d"
                             % (name, how, said(q.stdout), said(q.stderr), q.returncode, said(r.stdout), said(r.stderr), r.returncode))
    # And with a heap of a few words (C453): the collector called at
    # nearly every allocation, the program's answer its executable's.
    q = run([KC, "--db", db, "run", "--heap", str(TINY_HEAP), p])
    collected = (q.stdout, q.stderr, q.returncode) == (r.stdout, r.stderr, r.returncode)
    if not collected:
        wrong.append("%s: kc run --heap %d gives %s %s %d, the executable %s %s %d"
                     % (name, TINY_HEAP, said(q.stdout), said(q.stderr), q.returncode, said(r.stdout), said(r.stderr), r.returncode))
    return wrong, ran, in_process, collected


def warmed(p, db):
    """`p` built again, nothing changed, with the database that built it: a
    wrong if any query body ran (C463)."""
    name = os.path.relpath(p, TESTS)
    exe = os.path.join(WORK, name.replace("/", "--"))
    r = run([KC, "--db", db, "--rt", RT, "--stats", "--why", "build", p, exe])
    got = bodies_ran(r.stderr)
    if r.returncode == 0 and got == []:
        return None
    if r.returncode == 0:
        # Why each ran (C559, kc's `--why`), the first few.
        whys = [l[len("kc: why: "):] for l in r.stderr.splitlines() if l.startswith("kc: why: ")][:3]
        return "%s: built again, nothing changed, ran %s%s" % (name, " ".join(got or ["(no stats)"]),
                                                               "".join("\n    why: " + w for w in whys))
    return "%s: built again: %s" % (name, r.stderr.strip())


def slowest_first(ps):
    """The programs, those that take longest (a load of a large file, the
    scheduler's) begun first, so that no worker is left with one at the end."""
    def rank(p):
        top = os.path.relpath(p, TESTS).split(os.sep)[0]
        return (0 if top == "loads" else 1 if top in ("tasks", "workers") else 2, p)
    return sorted(ps, key=rank)


def sweep(ps):
    """Every program swept (`swept`) and built again warm (`warmed`) by
    WORKERS, all on one database (SHARED, kept): the wrongs, the query
    bodies ran, how many ran in process and collected, how many warm."""
    todo = queue.Queue()
    for p in slowest_first(ps):
        todo.put(p)
    lock = threading.Lock()
    totals = {"wrong": [], "ran": 0, "in_process": 0, "collected": 0, "warm": 0}

    def worker(k):
        db = SHARED
        mine = []
        while True:
            try:
                p = todo.get_nowait()
            except queue.Empty:
                break
            wrong, ran, in_process, collected = swept(p, db)
            with lock:
                totals["wrong"] += wrong
                totals["ran"] += ran
                totals["in_process"] += in_process
                totals["collected"] += collected
            # Built: to be built again warm.
            if not (wrong and ": kc build: " in wrong[0]):
                mine.append(p)
        # Warm (C463): each built again, nothing changed: no query body runs.
        for p in mine:
            w = warmed(p, db)
            with lock:
                if w is None:
                    totals["warm"] += 1
                else:
                    totals["wrong"].append(w)

    threads = [threading.Thread(target=worker, args=(k,)) for k in range(WORKERS)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    return totals


def rust(ps):
    """The KFX programs by `kc --rust`, each a module of one crate
    (target/kc-rust), built once and run: the wrongs, the query bodies ran."""
    db = os.path.join(WORK, "rust.db")
    fresh(db)
    wrong, ran = [], 0
    kfx = [p for p in ps if p.endswith(".kfx")]
    crate = os.path.join(ROOT, "target", "kc-rust")
    os.makedirs(os.path.join(crate, "src"), exist_ok=True)
    mods, calls = [], []
    for i, p in enumerate(kfx):
        out = os.path.join(crate, "src", "p%d.rs" % i)
        r = run([KC, "--db", db, "--stats", "--rust", p, out])
        ran += int(r.stderr.split("kc: ")[-1].split()[0]) if "query bodies ran" in r.stderr else 0
        if r.returncode != 0:
            wrong.append("%s: kc --rust: %s" % (os.path.relpath(p, TESTS), r.stderr.strip()))
            continue
        mods.append("mod p%d;" % i)
        calls.append('    shown(%r, std::panic::catch_unwind(p%d::main));' % (os.path.relpath(p, TESTS), i))
    open(os.path.join(crate, "Cargo.toml"), "w").write(
        '[package]\nname = "kc-rust"\nversion = "0.1.0"\nedition = "2024"\n\n[workspace]\n\n'
        '[dependencies]\nkayak-rt = { path = "%s" }\n' % os.path.join(ROOT, "crates", "kayak-rt"))
    open(os.path.join(crate, "src", "main.rs"), "w").write(
        "\n".join(mods) + "\n\n"
        "/// A program's value, or its failure as `fixpt eval` says one: `! MESSAGE`.\n"
        "fn shown(name: &str, r: std::thread::Result<kayak_rt::Str>) {\n"
        "    match r {\n"
        "        Ok(v) => println!(\"{}\\t{}\", name, v.text()),\n"
        "        Err(e) => {\n"
        "            let m = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();\n"
        "            println!(\"{}\\t! {}\", name, m)\n"
        "        }\n"
        "    }\n"
        "}\n\n"
        "fn main() {\n    std::panic::set_hook(Box::new(|_| {}));\n" + "\n".join(calls).replace("'", '"') + "\n}\n")
    r = run(["cargo", "run", "--release", "-q"], cwd=crate,
            env=dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "target", "kc-rust-target")))
    if r.returncode != 0:
        wrong.append("rust: the crate does not build or run: %s" % r.stderr.strip()[-2000:])
    else:
        for line in r.stdout.splitlines():
            name, got = line.split("\t")
            want = stated(os.path.join(TESTS, name))
            if got != want:
                wrong.append("%s: rust gives %s, not %s" % (name, got, want))
    return wrong, ran


def edits_only():
    """The edits alone, at once (`--edits`)."""
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as ex:
        fs = [ex.submit(f) for f in (cutoff, moves, expansions, plains, refusals, structure)]
        wrong = [w for f in fs for w in f.result()]
    for w in wrong:
        print("kc-steps: " + w)
    print("kc-steps --edits: %d wrong" % len(wrong))
    sys.exit(1 if wrong else 0)


def main():
    argv = [a for a in sys.argv[1:] if a not in ("--scope-compare", "--forms-check", "--marks", "--marks-check", "--no-marks", "--whole-check")]
    if argv == ["--edits"]:
        os.makedirs(WORK, exist_ok=True)
        edits_only()
    if argv:
        sys.exit(__doc__)
    os.makedirs(WORK, exist_ok=True)
    fx = fixpt()
    ps = programs()
    with concurrent.futures.ThreadPoolExecutor(max_workers=32) as ex:
        # Beside the sweep: Fixpt's answers, the edits, the convention, the
        # crate, none sharing a database with another.
        said = [ex.submit(fixpt_gives, fx, p) for p in ps] if fx else []
        edits = [ex.submit(f) for f in (cutoff, moves, expansions, plains, convention, refusals, structure)]
        crate = ex.submit(rust, ps)
        totals = sweep(ps)
        wrong = totals["wrong"]
        for p, f in zip(ps, said):
            got, want = f.result(), stated(p)
            if got != want:
                wrong.append("%s: states %s, Fixpt gives %s" % (os.path.relpath(p, TESTS), want, got))
        rust_wrong, rust_ran = crate.result()
        wrong += rust_wrong
        for f in edits:
            wrong += f.result()
    # Last, alone: what parks waits on the clock, a machine left to it.
    wrong += parking()
    kfx = [p for p in ps if p.endswith(".kfx")]
    for w in wrong:
        print("kc-steps: " + w)
    print("kc-steps: %d programs, %d by native code (%d of them in process as their executables, %d with a heap of %d words, %d built again warm, no body run), %d by Rust; %d wrong; %d query bodies ran%s"
          % (len(ps), len(ps), totals["in_process"], totals["collected"], TINY_HEAP, totals["warm"], len(kfx), len(wrong),
             totals["ran"] + rust_ran, "" if fx else "; Fixpt not here, its answers unchecked"))
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()

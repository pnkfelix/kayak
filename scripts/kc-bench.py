"""kc against Fixpt (docs/research/kc.md; the user, 2026-11-13: "start
benchmarking it relative to Fixpt, especially when it comes to
responsiveness to incremental changes to code ... make such evaluations
part of our workflow now", and: "make sure that we cover edits that
introduce errors and then undo them, as well as introducing an error
followed by fixing forward ... I want to check that we are leveraging
incremental compilation cache in smart way, where we don't throw things
away too safely").

usage: python3 -I scripts/kc-bench.py [--sizes N,...] [--runs R] [--record | --rows FILE]
       python3 -I scripts/kc-bench.py --tag FILE COMMIT

A program of N procedures is made (each a small arithmetic procedure, the
last expression calling a few), then put through a session of edits, each
timed end to end as a person at the keyboard meets it, best of R:

  kc     `kc --db DB --stats build` (C419: each procedure an object of its
         own, assembled once; linked only if an object is new), then the
         program run: the edit's answer, or its error;
  serve  the same build asked of one `kc --stats serve` (C415), which keeps
         its database in memory for the whole session;
  Fixpt  `fixpt eval FILE` on its fastest machine: the same answer, or
         error (its own caches, its `.fasl`s, as it keeps them).

and for kc, which query bodies ran, against what the edit needs at least
(its `need`): a body run beyond that is work the database threw away. The
session, each step from the one before:

  cold          the program, no database
  same          run again, nothing changed
  comment       a comment added: the same forms
  body          one procedure's body edited, its interface the same
  error         that body made a type error
  undo          the error undone: the text of `body` again
  error2        the error again
  fix-forward   fixed another way: a body neither `body`'s nor the error's
  add           a procedure added at the end, and called

Each row: the step; kc's ms, its build (compile, assemble, link), then
serve's, then the run's; Fixpt's ms; kc's bodies run, and those beyond the need
(serve's are the same, or said apart). With --record, each size's rows are
appended to bench/kc.tsv with the commit, so that the numbers are kept
step by step (they gate nothing: a speed's change is for discussion).

As a step's workflow has it (C463; the user: "make gathering those
timings part of the default workflow"): scripts/check-snapshot.sh runs
this after each check that passes, `--rows FILE`, the rows kept apart, their
commit not yet made; and when the next check begins, the commit that
was made of that snapshot known (after any amend), `--tag FILE COMMIT`
appends them to bench/kc.tsv, so that each step's rows go in with the
step after it.
"""

import os
import shutil
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fixptcache  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WORK = os.path.join(ROOT, "target", "kc-bench")
KC = os.path.join(ROOT, "target", "release", "kc")
RT = os.path.join(ROOT, "target", "release", "libkayak_kcrt.a")
LIBS = ["-lgcc_s", "-lutil", "-lrt", "-lpthread", "-lm", "-ldl", "-lc"]
RECORD = os.path.join(ROOT, "bench", "kc.tsv")


def fixpt():
    rev = open(os.path.join(ROOT, "FIXPT_REV")).read().strip()
    p = os.path.join(ROOT, "target", "fixpt", "fixpt-" + rev)
    return p if os.path.exists(p) else None


# The programs' families (C626; the user: "Finish step 4, then embark on
# your proposed {1,2,3}"): the bench's end moved as kc's language grows,
# each family the same session of edits. `plain`, the first, as it was;
# `modules`, its procedures in ten modules, called through `with`, and a
# functor's module made and opened; `macros`, each body using a
# `syntax-rules` macro; `variadic`, each calling a `vlambda`.
FAMILIES = ["plain", "modules", "macros", "variadic"]
# The size each family other than `plain` is measured at (`plain` at the
# sizes asked, its rows' history unbroken).
FAMILY_SIZE = 300
MODULES = 10


def default_body(kind, k):
    if kind == "macros":
        return "(if (< n %d) (twice n) (- n %d))" % (k, k)
    if kind == "variadic":
        return "(if (< n %d) (first-of n %d) (- n %d))" % (k, k, k)
    return "(if (< n %d) (* n 2) (- n %d))" % (k, k)


def proc(k, body=None, kind="plain"):
    b = body or default_body(kind, k)
    # A call of the global `first-of` reads it.
    eff = "(read (globals first-of))" if kind == "variadic" else "pure"
    return "(define p%d (subr %s (int) int) (lambda (n) %s))\n" % (k, eff, b)


def call(kind, k, arg):
    """A call of procedure `k` where the program's last expression is."""
    if kind == "modules":
        return "(with m%d (p%d %d))" % (k % MODULES, k, arg)
    return "(p%d %d)" % (k, arg)


def program(n, edits, extra="", kind="plain", added=False):
    """N procedures, `edits` replacing some bodies, then an expression; of
    `added`, `extra` defines `extra`, which the expression calls."""
    out = []
    if kind == "macros":
        out.append("(define-syntax twice (macro (_ expr) expr) (syntax-rules ((_ e) (* 2 e))))\n")
    if kind == "variadic":
        out.append("(define first-of (vsubr pure int int) (vlambda xs (if (null? xs) 0 (car xs))))\n")
    if kind == "modules":
        for m in range(MODULES):
            out.append("(define m%d\n  (module\n" % m)
            for k in range(m, n, MODULES):
                out.append("    " + proc(k, edits.get(k), kind))
            out.append("))\n")
        out.append("(define mk (subr pure (int) (moduleof (val get (subr pure () int))))\n"
                   "  (lambda (k) (module (define get (subr pure () int) (lambda () k)))))\n")
    else:
        for k in range(n):
            out.append(proc(k, edits.get(k), kind))
    out.append(extra)
    last = ("(extra 3)" if added else call(kind, 0, 3))
    tail = "(+ %s (+ %s %s))" % (call(kind, n - 1, 5), call(kind, n // 2, 7), last)
    if kind == "modules":
        tail = "(+ %s (let ((q (mk 1))) (with q (get))))" % tail
    out.append(tail + "\n")
    return "".join(out)


def session(n, kind="plain"):
    """The edits: (name, text, need), `need` the query bodies the edit needs
    run at least, as `kc --stats` names them, or None where any will do
    (each of a family but `plain`'s, whose bodies are said, compared with
    the last commit's, C626)."""
    m = n // 2
    base = program(n, {}, kind=kind)
    body = program(n, {m: "(+ n 1)"}, kind=kind)
    error = program(n, {m: "(+ n #t)"}, kind=kind)
    fixed = program(n, {m: "(* n 3)"}, kind=kind)
    added = program(n, {m: "(* n 3)"}, "(define extra (subr pure (int) int) (lambda (n) (- n 1)))\n", kind=kind, added=True)
    if kind != "plain":
        return [("cold", base, None), ("same", base, None), ("comment", "; an edit that means nothing\n" + base, None),
                ("body", body, None), ("error", error, None), ("undo", body, None), ("error2", error, None),
                ("fix-forward", fixed, None), ("add", added, None)]
    # The edited form's own queries, and the whole program's: no other
    # form's.
    # (`objects`, C419: what a build is assembled of, by fingerprint;
    # `ffiles`, C663: the files the form's nodes are of, its facts' keys;
    # `asm-quotes`, C666: its quotes, what `asm-entry` reads of a procedure.)
    # (`objects-chunk`, C727: the object of the keys' leaf chunk the form
    # is in.)
    one = ["asm-item", "asm-quotes", "checked", "ffiles", "interface", "l0-item", "objects", "objects-chunk"]
    return [
        ("cold", base, None),
        ("same", base, []),
        ("comment", "; an edit that means nothing\n" + base, ["checked"]),
        ("body", body, one),
        # A refusal is `checked`'s value (C415): the run ends as any other,
        # its work kept; undone, the edited form's interface and item are made
        # again (the engine keeps a query's last value, not each before it),
        # and found as they were, so nothing after them runs.
        ("error", error, ["checked"]),
        ("undo", body, ["checked", "interface", "l0-item"]),
        ("error2", error, ["checked"]),
        ("fix-forward", fixed, one),
        ("add", added, None),
    ]


def run(args, **kw):
    return subprocess.run(args, capture_output=True, text=True, **kw)


def ran(stderr):
    for line in stderr.splitlines():
        if "query bodies ran:" in line:
            return sorted(line.split("query bodies ran:")[1].split())
    return []


# The check's own queries (C734: under `--forms-check`; as
# kc-steps' `CHECK_QUERIES`): an edit's need is of what runs after it.
CHECK_QUERIES = {"fcheck", "fpre", "fshown", "fiface", "pcheck", "ptypes", "pplain", "pforms", "plemmas", "fpre-chunk", "fcheck-chunk", "cname", "mfacts", "mfacts-all"}


def beyond(got, need):
    """The bodies run beyond `need`, as a multiset, the check's own aside."""
    left = list(need)
    out = []
    for g in [g for g in got if g not in CHECK_QUERIES]:
        if g in left:
            left.remove(g)
        else:
            out.append(g)
    return out


def said(text, marks):
    """A failure's message: the first line with the first of `marks` that
    one has."""
    for m in marks:
        for line in text.splitlines():
            if m in line and "query bodies ran" not in line:
                return "! " + line.split(m, 1)[1].strip()[:50]
    return "! ?"


def counted(names):
    """`form×50 keys`: each name, and how many times, if more than once."""
    out = []
    for n in sorted(set(names)):
        k = names.count(n)
        out.append(n if k == 1 else "%s×%d" % (n, k))
    return " ".join(out)


def kc_step(src, db, path, exe):
    """`kc build` (C419: assembling and linking only what is new), then the
    run, in seconds; its bodies; its answer."""
    t0 = time.perf_counter()
    r = run([KC, "--db", db, "--rt", RT, "--stats", "--phases", "build", path, exe])
    t1 = time.perf_counter()
    bodies = ran(r.stderr)
    ph = phases_of(r.stderr)
    if r.returncode != 0:
        return t1 - t0, 0.0, bodies, said(r.stderr, [".fx:", "kc: "]), ph
    r3 = run([exe])
    return t1 - t0, time.perf_counter() - t1, bodies, (r3.stdout.strip().splitlines() or ["?"])[-1], ph


def phases_of(stderr):
    """kc's phases (C628, `--phases`): `load L queries Q save S` in ms, the
    database's opening, lazy, within `load`; then the KB the save wrote
    (`kc: written:`, spines S0, C723: a one-form edit's should not grow
    with the program)."""
    ph, kb = "-", ""
    for line in stderr.splitlines():
        if line.startswith("kc: phases:"):
            ws = line.split()[2:-1]
            d = dict(zip(ws[0::2], ws[1::2]))
            ph = "%s/%s/%s" % (d.get("load", "?"), d.get("queries", "?"), d.get("save", "?"))
        elif line.startswith("kc: written:"):
            kb = " %dK" % (int(line.split()[4]) // 1024)
    return ph + kb


class Serve:
    """One `kc --stats serve`, asked a line at a time."""

    def __init__(self):
        self.p = subprocess.Popen([KC, "--rt", RT, "--stats", "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def ask(self, line):
        t0 = time.perf_counter()
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()
        answer = self.p.stdout.readline()
        t = time.perf_counter() - t0
        head, _, names = answer.rstrip("\n").partition("\t")
        return t, sorted(names.split()), head

    def close(self):
        self.p.stdin.write("quit\n")
        self.p.stdin.close()
        self.p.wait()


def fixpt_step(fx, path):
    t0 = time.perf_counter()
    r = run([fx, "eval", path], cwd=os.path.dirname(path))
    # Fixpt's warnings no part of the answer (C558).
    err = fixptcache.unwarned(r.stderr)
    lines = [l for l in (r.stdout + err).splitlines() if l.strip() and not l.startswith(";")]
    if r.returncode != 0:
        return time.perf_counter() - t0, said(r.stdout + r.stderr, [".fx:"])
    got = (lines[-1] if lines else "?").split(" : ")[0]
    return time.perf_counter() - t0, got[:60]


def bench(n, runs, fx, kind="plain"):
    d = os.path.join(WORK, "n%d" % n if kind == "plain" else "%s%d" % (kind, n))
    os.makedirs(d, exist_ok=True)
    rows = []
    best = {}
    for rnd in range(runs):
        db = os.path.join(d, "kc.db")
        # Cold: no database, its files in DB.d too (kayak-db 5, C559: its
        # heads there, so that removing DB alone left it warm).
        if os.path.exists(db):
            os.remove(db)
        shutil.rmtree(db + ".d", ignore_errors=True)
        server = Serve()
        for i, (name, text, need) in enumerate(session(n, kind)):
            # One file for kc, one for Fixpt, so that neither's caches are
            # the other's.
            kp, fp = os.path.join(d, "prog.fx"), os.path.join(d, "fixpt", "prog.fx")
            os.makedirs(os.path.dirname(fp), exist_ok=True)
            open(kp, "w").write(text)
            open(fp, "w").write(text)
            kc_t, link_t, bodies, kgot, ph = kc_step(text, db, kp, os.path.join(d, "prog"))
            kt = kc_t + link_t
            sp = os.path.join(d, "serve", "prog.fx")
            os.makedirs(os.path.dirname(sp), exist_ok=True)
            open(sp, "w").write(text)
            sv_t, sv_bodies, sv_head = server.ask("build %s %s" % (sp, sp[:-3]))
            if sorted(sv_bodies) != sorted(bodies):
                kgot = kgot + " (serve ran %s)" % counted(sv_bodies)
            ft, fgot = fixpt_step(fx, fp) if fx else (float("nan"), "-")
            over = beyond(bodies, need) if need is not None else []
            prev = best.get(i)
            if prev is None or kt < prev[1] + prev[2]:
                best[i] = (name, kc_t, link_t, ft if prev is None else min(ft, prev[3]), len(bodies), over, kgot, fgot, need,
                           sv_t if prev is None else min(sv_t, prev[9]), ph)
            else:
                best[i] = prev[:3] + (min(ft, prev[3]),) + prev[4:9] + (min(sv_t, prev[9]), prev[10])
        server.close()
    for i in sorted(best):
        rows.append(best[i])
    return rows


def main():
    sizes, runs, record, rows = [100, 1000], 3, False, None
    args = sys.argv[1:]
    if args[:1] == ["--tag"] and len(args) == 3:
        tagged(args[1], args[2])
        return
    while args:
        a = args.pop(0)
        if a == "--sizes":
            sizes = [int(x) for x in args.pop(0).split(",")]
        elif a == "--runs":
            runs = int(args.pop(0))
        elif a == "--record":
            record = True
        elif a == "--rows" and args:
            rows = args.pop(0)
        else:
            sys.exit(__doc__)
    fx = fixpt()
    commit = run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT).stdout.strip()
    out = []
    for kind, n in [("plain", n) for n in sizes] + [(k, FAMILY_SIZE) for k in FAMILIES if k != "plain"]:
        label = str(n) if kind == "plain" else "%s-%d" % (kind, n)
        print("kc-bench: %s, %d procedures, best of %d (ms)" % (kind, n, runs))
        print("  %-12s %8s %8s %8s %8s %7s  %-26s %-24s %s" % ("step", "kc", "serve", "+run", "Fixpt", "bodies", "load/queries/save written", "beyond the need", "answers (kc / Fixpt)"))
        for name, kc_t, link_t, ft, nb, over, kgot, fgot, need, sv_t, ph in bench(n, runs, fx, kind):
            extra = "-" if need is None else (counted(over) or "none")
            print("  %-12s %8.1f %8.1f %8.1f %8.1f %7d  %-26s %-24s %s / %s" % (name, kc_t * 1000, sv_t * 1000, link_t * 1000,
                                                                            ft * 1000, nb, ph, extra, kgot, fgot))
            out.append("\t".join([commit, label, name, "%.1f" % (kc_t * 1000), "%.1f" % (sv_t * 1000), "%.1f" % (link_t * 1000), "%.1f" % (ft * 1000), str(nb), extra]))
    verdicts(out)
    if record:
        recorded(out)
    if rows:
        # Their commit not made yet: `-`, which `--tag` names.
        with open(rows, "w") as f:
            f.write("".join("-" + r[len(commit):] + "\n" for r in out))


def verdicts(out):
    """Each row against the last commit's of the same family, size and step
    in bench/kc.tsv (C626; the user asked whether incrementality is tracked
    end to end, and the rows had been kept, not read: C609's and C614's
    costs went unsaid): a build's time past 15% (and 5 ms) either way of the
    median of the last five commits' (a run's own noise is about that: a
    loaded machine's, a quiet one's), its bodies another count than the
    last commit's, bodies run beyond the need. Said, a line each,
    `kc-bench: verdict: ...`, which check-snapshot shows; nothing gated."""
    prev, last, times = {}, None, {}
    if os.path.exists(RECORD):
        rows = [l.split("\t") for l in open(RECORD).read().splitlines()[1:] if l.strip()]
        if rows:
            last = rows[-1][0]
            prev = {(r[1], r[2]): r for r in rows if r[0] == last}
            commits = []
            for r in rows:
                if r[0] not in commits:
                    commits.append(r[0])
            recent = set(commits[-5:])
            for r in rows:
                if r[0] in recent:
                    times.setdefault((r[1], r[2]), []).append(float(r[3]))
    said, new = [], []
    for line in out:
        r = line.split("\t")
        key, p = (r[1], r[2]), prev.get((r[1], r[2]))
        if r[8] not in ("-", "none"):
            said.append("%s %s: bodies beyond the need: %s" % (r[1], r[2], r[8]))
        if p is None:
            if r[1] not in new:
                new.append(r[1])
            continue
        ts = sorted(times.get(key, [float(p[3])]))
        t, pt = float(r[3]), ts[len(ts) // 2]
        if pt > 0 and abs(t - pt) > 5 and abs(t - pt) / pt > 0.15:
            said.append("%s %s: %.1f ms, the last %d commits' median %.1f (%+.0f%%)" % (r[1], r[2], t, len(ts), pt, 100 * (t - pt) / pt))
        if r[7] != p[7]:
            said.append("%s %s: bodies %s -> %s" % (r[1], r[2], p[7], r[7]))
    for n in new:
        said.append("%s: new, no row before" % n)
    if not said:
        said.append("as %s's: no time past 15%%, no bodies otherwise or beyond the need" % (last or "none"))
    for l in said:
        print("kc-bench: verdict: %s (against %s)" % (l, last or "none"))


def recorded(out):
    new = not os.path.exists(RECORD)
    with open(RECORD, "a") as f:
        if new:
            f.write("commit\tprocedures\tstep\tkc_ms\tserve_ms\tlink_run_ms\tfixpt_ms\tbodies\tbeyond_need\n")
        f.write("\n".join(out) + "\n")


def tagged(path, commit):
    """`--rows`' rows, each its commit's now that it is made, recorded."""
    out = [commit + l[1:] for l in open(path).read().splitlines() if l.startswith("-\t")]
    if out:
        recorded(out)


if __name__ == "__main__":
    main()

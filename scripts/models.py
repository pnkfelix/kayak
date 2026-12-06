"""kayak's models (docs/research/models.md), checked by Quint's simulator:
each model's fixed instance must keep its invariant over many random runs,
and its unfixed instance, the engine as it was before the bugs the model
stands for were fixed, must be found wanting (so that the model is shown
to see them).

usage: python3 -I scripts/models.py

Quint is pinned in tools/quint, installed there (`npm ci`) if it is not;
if that fails, the models are not checked, and the script says so. Exhaustive checking (`quint verify`)
is not run here: it needs a Java of 17 or more for Apalache.
"""

import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
QUINT = os.path.join(ROOT, "tools", "quint")

# (file, invariant, instance that must hold, instances that must fail):
# db's `byRevisions`, verified by revisions with another run's nodes put
# in, the reason kayak-db 4 verifies by fingerprints (docs/research/parallel-db.md).
MODELS = [
    ("models/db.qnt", "sound", "fixed", ["unfixed", "byRevisions"]),
    # Marks (docs/research/db-reverse-edges.md): sound; an input's own
    # readers alone marked, not theirs, wanting.
    ("models/db.qnt", "sound", "marks", ["marksShallow"]),
    # Marks as a queue (C718): an input's readers queued, drained before a
    # clean node is believed, a node's readers queued only if its value
    # changed; one pass of the drain in the worst order, wanting.
    ("models/db.qnt", "sound", "push", ["pushOnce"]),
    # Barriers (C720): the drain runs no body past a barrier value, holding
    # what reads one, and what reads a held node; held alone, its readers
    # not, wanting.
    ("models/db.qnt", "sound", "barriers", ["barriersAlone"]),
    # Released, a node held while clean is clean again if none of its reads
    # is held (C721); every held reader so, one held while queued too,
    # wanting.
    ("models/db.qnt", "sound", "barriersCutoff", ["barriersCutoffAll"]),
    # Staged (C733): the drain in the pipeline's order, an ask of the check
    # draining nothing past it; a node after the check, its body assuming
    # it passed, never run while it refuses. The whole queue drained, as
    # before, wanting (C732's deleted callee).
    ("models/db.qnt", "soundGated", "gated", ["gatedUnstaged"]),
]


def simulate(path, main, invariant):
    r = subprocess.run(
        ["npx", "quint", "run", os.path.join(ROOT, path), "--main=" + main, "--init=init", "--step=step",
         "--invariant=" + invariant, "--max-steps=30", "--max-samples=10000", "--seed=20261112"],
        cwd=QUINT, capture_output=True, text=True)
    return r.returncode == 0, (r.stdout + r.stderr).strip().splitlines()[-1:]


def main():
    if not os.path.isdir(os.path.join(QUINT, "node_modules", "@informalsystems", "quint")):
        # The lockfile's version, from npm's cache where it can (a snapshot
        # of the tree has no node_modules).
        subprocess.run(["npm", "ci", "--prefer-offline", "--no-fund", "--no-audit"], cwd=QUINT, capture_output=True)
    if not os.path.isdir(os.path.join(QUINT, "node_modules", "@informalsystems", "quint")):
        print("models: no Quint in tools/quint (npm ci there failed), so the models are not checked")
        return
    wrong = []
    for path, inv, good, bads in MODELS:
        ok, said = simulate(path, good, inv)
        if not ok:
            wrong.append("%s: %s breaks %s: %s" % (path, good, inv, said))
        for bad in bads:
            ok, said = simulate(path, bad, inv)
            if ok:
                wrong.append("%s: %s keeps %s, which it should not: the model no longer sees the bug" % (path, bad, inv))
    for w in wrong:
        print("models: " + w)
    print("models: %d model(s), %d wrong" % (len(MODELS), len(wrong)))
    sys.exit(1 if wrong else 0)


main()

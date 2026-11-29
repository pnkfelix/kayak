"""What the tree generates of itself, made in order, each step when its
inputs changed (C596; the user, 2026-11-28, of the rules kept by hand:
"build scripts/gen.py now, but file a todo to have Kayak's incremental
database handle this eventually", TODO §60).

Each step: what it reads, what it writes, the command that makes it, and
the one that checks it without writing. In order, each after what it
reads of the steps before:

  macros-port  fx26/macros/ from Fixpt's expander at the pin; its renames
               of Fixpt's names apart from kayak's own read fx26/fx26.unit's
               files, so a new name of kayak's changes it (missed twice,
               C593, C595)
  fmt          the workspace's Rust, `cargo fmt`
  identity     kfx/identity.kfx and kc/identity.kfx (C387, C399), of the
               compilers' sources and kc's runtime's Rust, formatted first
  regen        boot/src/kfx/ and the crates' Rust kfx makes (`regen.sh
               --all`), of the KFX sources, identity.kfx among them
  lang-items   lang/items.sexp, of the syscalls the sources declare

A step with a stamp (macros-port, regen: their checks cost as making
them does, 3 s and 95 s) is run only when the hash of what it reads and
writes is not the one recorded when it was last made or checked
(target/gen/stamps.json); the others' checks are cheap, so always run.

Not a step: `corpus.py --bless` after an edit of lib/db.kfx, kfx/base.kfx
or kfx/read.kfx. A bless accepts new answers as right; that is a decision,
not a file made of others, so the check's `corpus` job says it.

usage: python3 -I scripts/gen.py [--check] [--list]
  (none)   each step stale made, in order
  --check  nothing in the tree written: each stale step said; exit 1 if any
  --list   the steps, what each reads and writes
"""

import hashlib
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STAMPS = os.path.join(ROOT, "target", "gen", "stamps.json")
CLONE = os.environ.get("KAYAK_FIXPT_CLONE", os.path.join(ROOT, "..", "kayak-refs", "fixpt"))

SOURCES = (".kfx", ".fx", ".unit", ".sexp")


def unit_files(unit):
    """The files a unit lists, as paths from the root."""
    here = os.path.dirname(unit)
    out = [unit]
    for line in open(os.path.join(ROOT, unit)):
        line = line.strip()
        if line and not line.startswith((";", "--")):
            out.append(os.path.normpath(os.path.join(here, line)))
    return out


# name, reads (paths: a file, or a directory's files of `SOURCES` or `.rs`),
# writes, make, check, stamped.
STEPS = [
    ("macros-port",
     lambda: ["scripts/macros-port.py", "FIXPT_REV", "fx26/macros-driver.kfx", "fx26/macros-shim.kfx",
              os.path.relpath(os.path.join(CLONE, "crates", "fixpt-fx26", "src"), ROOT)]
     + [f for f in unit_files("fx26/fx26.unit") + unit_files("kc/kc.unit") if not f.startswith("fx26/macros/")],
     ["fx26/macros"],
     ["python3", "-I", "scripts/macros-port.py"], ["python3", "-I", "scripts/macros-port.py", "--check"], True),
    ("fmt", lambda: [], [], ["cargo", "fmt", "--all"], ["cargo", "fmt", "--all", "--check"], False),
    ("identity", lambda: [], [],
     ["python3", "-I", "scripts/compiler-identity.py"], ["python3", "-I", "scripts/compiler-identity.py", "--check"], False),
    ("regen",
     lambda: ["kfx", "fx26", "cells", "kc", "lib", "scripts/regen.sh"],
     ["boot/src/kfx", "crates/kayak-cells/src/cells", "crates/kayak-fx26/src/fx26", "crates/kayak-kc/src/kc"],
     ["scripts/regen.sh", "--all"], ["scripts/regen.sh", "--all", "--check"], True),
    ("lang-items", lambda: [], [],
     ["python3", "-I", "scripts/lang-items.py", "--update"], ["python3", "-I", "scripts/lang-items.py", "--check"], False),
]


def files_of(path):
    """`path`'s files, from the root: itself, or a directory's sources."""
    full = os.path.join(ROOT, path)
    if os.path.isfile(full):
        return [path]
    out = []
    for base, ds, fs in os.walk(full):
        ds[:] = sorted(d for d in ds if d not in ("target", ".git"))
        for f in sorted(fs):
            if f.endswith(SOURCES) or f.endswith(".rs"):
                out.append(os.path.relpath(os.path.join(base, f), ROOT))
    return out


def digest(paths):
    """A hash of each file's path and contents."""
    h = hashlib.sha256()
    for p in paths:
        for f in files_of(p):
            h.update(f.encode() + b"\0")
            with open(os.path.join(ROOT, f), "rb") as g:
                h.update(g.read())
            h.update(b"\0")
    return h.hexdigest()


def stamp_of(reads, writes):
    return digest(reads()) + digest(writes)


def load():
    try:
        with open(STAMPS) as g:
            return json.load(g)
    except (OSError, ValueError):
        return {}


def save(stamps):
    os.makedirs(os.path.dirname(STAMPS), exist_ok=True)
    with open(STAMPS, "w") as g:
        json.dump(stamps, g, indent=1, sort_keys=True)


def quiet(cmd):
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)


def main():
    args = sys.argv[1:]
    if args not in ([], ["--check"], ["--list"]):
        sys.exit(__doc__)
    if args == ["--list"]:
        for name, reads, writes, make, check, stamped in STEPS:
            print("%-12s reads %s; writes %s; made by `%s`%s" % (
                name, " ".join(reads()) or "(its check says)", " ".join(writes) or "(its check says)",
                " ".join(make), ", stamped" if stamped else ""))
        return
    checking = args == ["--check"]
    stamps = load()
    stale = []
    for name, reads, writes, make, check, stamped in STEPS:
        if stamped and stamps.get(name) == stamp_of(reads, writes):
            continue
        # Made: a stamped step is made at once (its check costs what making
        # it does, and making it reaches what the check asks: regen.sh's
        # fixed point); another, only if its check fails.
        if not checking and stamped:
            pass
        elif quiet(check).returncode == 0:
            if stamped:
                stamps[name] = stamp_of(reads, writes)
                save(stamps)
            continue
        elif checking:
            stale.append(name)
            print("gen: %s stale (`%s` failed): run scripts/gen.py" % (name, " ".join(check)))
            continue
        print("gen: %s: %s" % (name, " ".join(make)), flush=True)
        r = subprocess.run(make, cwd=ROOT)
        if r.returncode != 0 or (not stamped and quiet(check).returncode != 0):
            sys.exit("gen: %s failed (`%s`)" % (name, " ".join(make)))
        if stamped:
            stamps[name] = stamp_of(reads, writes)
            save(stamps)
    if stale:
        sys.exit(1)
    print("gen: each step current")


main()

"""A lint of the KFX sources (C706; the user, 2026-12-05: "How many times
have we rediscovered the performance pitfall of a repeated string-append
... maybe we should set up a lint"). What it refuses:

  quadratic-append  a `string-append` one of whose arguments calls the
                    procedure it is in (or one of its `define-rec`'s) on
                    the `cdr` of something: a list's text made by appending
                    each element's onto the rest's, every round copying all
                    made so far. Instead: each piece onto a list, then one
                    `string-list-append` (C524, C705).

kfx's emitter joins a `string-append` of many, or of nested ones, at once
(C706), so nesting alone costs nothing and is not refused; recursion it
cannot see through.

What was there when the lint was made is kept in scripts/lint-kfx-baseline.txt,
a line a procedure (`FILE PROCEDURE`): the lint fails if a procedure not
there does it, or if one there no longer does (take its line out: the
baseline only shrinks).

usage: python3 -I scripts/lint-kfx.py [--update]
  --update  write the baseline as found (to take out what was fixed;
            adding to it needs a reason the commit gives).
"""
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASELINE = os.path.join(ROOT, "scripts", "lint-kfx-baseline.txt")


def tokens(s):
    i, n = 0, len(s)
    while i < n:
        c = s[i]
        if c == ";":
            while i < n and s[i] != "\n":
                i += 1
        elif c in "()":
            yield c, i
            i += 1
        elif c == '"':
            j = i + 1
            while s[j] != '"':
                if s[j] == "\\":
                    j += 1
                j += 1
            yield '"', i
            i = j + 1
        elif c.isspace():
            i += 1
        elif c == "#" and s[i + 1:i + 2] == "\\":
            j = i + 3
            while j < n and not s[j].isspace() and s[j] not in "()":
                j += 1
            yield "#\\", i
            i = j
        else:
            j = i
            while j < n and not s[j].isspace() and s[j] not in '()"':
                j += 1
            yield s[i:j], i
            i = j


class Form(list):
    """A list form, and where it starts."""
    at = 0


def parse(s):
    stack = [Form()]
    for t, i in tokens(s):
        if t == "(":
            f = Form()
            f.at = i
            stack.append(f)
        elif t == ")":
            f = stack.pop()
            stack[-1].append(f)
        else:
            stack[-1].append(t)
    return stack[0]


def head(x):
    return x[0] if isinstance(x, Form) and x and isinstance(x[0], str) else None


def on_cdr(call):
    return any(head(a) == "cdr" for a in call[1:])


def findings(path):
    s = open(path, encoding="utf-8").read()
    found = set()

    def walk(x, group, proc):
        if not isinstance(x, Form):
            return
        h = head(x)
        if h in ("define", "define*") and len(x) > 1 and isinstance(x[1], str):
            group, proc = {x[1]}, x[1]
        elif h == "define-rec":
            group = {head(m) for m in x[1:] if head(m)}
            for m in x[1:]:
                walk(m, group, head(m))
            return
        if h == "string-append" and group:
            for a in x[1:]:
                if head(a) in group and on_cdr(a):
                    found.add(proc)
        for y in x:
            walk(y, group, proc)

    for t in parse(s):
        walk(t, set(), None)
    return found


def main():
    update = sys.argv[1:] == ["--update"]
    files = subprocess.run(["git", "ls-files", "*.kfx"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.split()
    now = set()
    for f in files:
        for p in findings(os.path.join(ROOT, f)):
            now.add("%s %s" % (f, p))
    if update:
        with open(BASELINE, "w") as out:
            out.write("".join(x + "\n" for x in sorted(now)))
        print("lint-kfx: baseline written, %d procedures" % len(now))
        return 0
    try:
        kept = {l.strip() for l in open(BASELINE) if l.strip() and not l.startswith("#")}
    except FileNotFoundError:
        kept = set()
    new, gone = sorted(now - kept), sorted(kept - now)
    for x in new:
        print("lint-kfx: quadratic-append: %s: a `string-append` of its own call on a `cdr`;"
              " put each piece onto a list and `string-list-append` it once" % x)
    for x in gone:
        print("lint-kfx: %s no longer appends so: take its line out of scripts/lint-kfx-baseline.txt" % x)
    if new or gone:
        return 1
    print("lint-kfx: no new quadratic appends (%d procedures kept from before)" % len(kept))
    return 0


if __name__ == "__main__":
    sys.exit(main())

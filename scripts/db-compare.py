#!/usr/bin/env python3
"""Two saved kc databases compared, file by file (C808).

    scripts/db-compare.py DIR-A DIR-B

Each shard file's first line with run names and the mark (the compiler's
identity) normalized, then each section of its bytes as its directory places
them, so that a mark of another length moving every offset is no
difference; other files normalized whole; heads skipped. Exit 1 if any
differ: the check that a change to the save writes what it wrote."""
import sys, os, re, struct
# Two saved databases compared (C808): each shard file's first line (run names
# and the mark normalized), then each section of its bytes as its directory
# places them, so that a mark of another length (the compiler's identity) moving
# every offset is no difference. Other files compared normalized whole.
A, B = sys.argv[1], sys.argv[2]
run = re.compile(rb'\d{12}-\d+-\d{10}')
def marks(d): return set(re.match(r'[gv](-?\d+)-', n).group(1) for n in os.listdir(d) if re.match(r'[gv](-?\d+)-', n))
def norm(b, ms):
    b = run.sub(b'RUN', b)
    for m in ms: b = b.replace(m.encode(), b'MARK')
    return b
def parts(x, ms):
    if not x.startswith(b'(kayak-shard'): return [norm(x, ms)]
    h = x.index(b"\n") + 1
    d = struct.unpack_from("<8q", x, h)
    cuts = [h + 64] + list(d[:7])
    return [norm(x[:h], ms), d[7].to_bytes(8, 'little')] + [x[cuts[i]:cuts[i+1]] for i in range(7)]
ma, mb = marks(A), marks(B)
fa = {norm(n.encode(), ma): n for n in os.listdir(A) if not n.startswith('h.')}
fb = {norm(n.encode(), mb): n for n in os.listdir(B) if not n.startswith('h.')}
bad = 0
if set(fa) != set(fb): print("names differ:", len(set(fa) ^ set(fb))); bad += 1
for k in sorted(set(fa) & set(fb)):
    pa = parts(open(os.path.join(A, fa[k]), 'rb').read(), ma)
    pb = parts(open(os.path.join(B, fb[k]), 'rb').read(), mb)
    if pa != pb:
        bad += 1
        if bad <= 5: print("differs:", k.decode(), [i for i in range(min(len(pa), len(pb))) if pa[i] != pb[i]])
print("files", len(fa), "differing", bad)
sys.exit(1 if bad else 0)

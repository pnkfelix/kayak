#!/bin/sh
# The collector's stress mode (C511; TODO §54, step 4): collections where
# no threshold would make them, each at a different allocation, so that a
# root missed, or a word not followed, shows. `KAYAK_GC_STRESS=n`: a
# collection at every nth allocation; freed pages poisoned. With
# `KAYAK_GC_STRESS_GROWTH=k` too (C749), no sooner than the heap has grown
# by a kth since the last: linear in what a program allocates.
#
# usage: scripts/gc-stress.sh [rt | corpus | kc | compiler]...
#
# Its parts (C555), all if none is named: kayak-rt's own tests; the
# corpus; kc's code in the heap; the compiler making itself. The check
# runs each a job of its own, kc's every time and the others when what
# they read changed (scripts/memo.py).
set -eu
parts=${*:-rt corpus kc compiler}
for part in $parts; do
    case $part in rt | corpus | kc | compiler) ;; *) echo "usage: scripts/gc-stress.sh [rt | corpus | kc | compiler]..." >&2; exit 2 ;; esac
done
# Timed whole (`scripts/timed`): `gc-stress`, `-in-check` in the check; a
# part alone, `gc-stress-PART`.
name=gc-stress
[ $# = 1 ] && name=gc-stress-$1
[ -z "${TIMED_GC_STRESS-}" ] && TIMED_GC_STRESS=1 exec "$(dirname "$0")/timed" "$name${KAYAK_TIMED_IN-}" "$0" "$@"
cd "$(dirname "$0")/.."
wants() { case " $parts " in *" $1 "*) return 0 ;; esac; return 1; }
if wants rt; then
# kayak-rt's own tests, every 7th allocation, their threads each
# collecting its own pages at once (the long loops left out: quadratic).
KAYAK_GC_STRESS=7 cargo test --release --quiet -p kayak-rt -p kayak-heap --lib -- --skip a_long_ > /dev/null
echo "gc-stress: kayak-rt's tests, a collection every 7 allocations"
# And at every allocation, what is freed poisoned at once, the tests'
# threads ending as the others collect, each one's pages then another's
# (C513): a word to what moved, or was freed, read soon after.
KAYAK_GC_STRESS=1 KAYAK_GC_POISON=1 cargo test --release --quiet -p kayak-rt -p kayak-heap --lib -- --skip a_long_ > /dev/null
echo "gc-stress: kayak-rt's tests, a collection at every allocation, freed memory poisoned"
fi
if wants corpus; then
# The corpus, every 97th allocation at the least, and no sooner than the
# heap has grown by a 64th (C749: a fixed interval's cost grows with the
# heap as well as the allocations, spine's alone 418 s; so, 6 s). Every
# program so: the longest two, once every 9973rd (C555), now take 2 s at
# 97 fixed.
env KAYAK_GC_STRESS=97 KAYAK_GC_STRESS_GROWTH=64 cargo nextest run --release -p kfx-corpus \
    --hide-progress-bar --status-level fail -E 'test(every_program_gives_fixpts_answer)' > /dev/null 2>&1 \
    || { echo "gc-stress: the corpus, every 97 (the heap grown by a 64th), differs or fails" >&2; exit 1; }
echo "gc-stress: the corpus gives Fixpt's answers, a collection every 97 allocations, the heap grown by a 64th"
# Its programs of processes and `par`, small, at every allocation, their
# freed pages poisoned: each thread collecting as the others run (C512).
threads=processes,tasks,monitors,promises,frozen-shared,responsive
env KAYAK_GC_STRESS=1 KAYAK_GC_POISON=1 KAYAK_CORPUS_ONLY=$threads cargo nextest run --release -p kfx-corpus \
    --hide-progress-bar --status-level fail -E 'test(every_program_gives_fixpts_answer)' > /dev/null 2>&1 \
    || { echo "gc-stress: the corpus's programs of threads, at every allocation, differ or fail" >&2; exit 1; }
echo "gc-stress: its programs of processes and par, a collection at every allocation"
fi
if wants kc; then
# kc's code in process, its objects in kayak-rt's heap (C538): its
# programs of it (tests/kc/heap), a collection every 31st allocation, freed
# pages poisoned, each collection verified (the barrier's slots among it).
# And each built (C541), its heap the shared heap too, its roots its own.
cargo build --release --quiet -p kayak-kc -p kayak-kcrt
# Each program beside the others (C555), each its own database.
kcdb=$(mktemp -d)
heap_program() {
    f=$1
    db=$2
    want=$(sed -n '1s/^;; => //p' "$f")
    # Compiled first, unstressed (C544: a program of processes compiles the
    # scheduler too, which stressed would take kc minutes); then run
    # stressed, its database warm, no query body run.
    ./target/release/kc --db "$db/db" run "$f" >/dev/null 2>&1
    # A program of processes (its name `tasks…`), in process, every 997th:
    # kc reads its database, the scheduler's items in it, under the stress
    # too, every 31st taking it minutes. Built, every 31st as the others.
    every=31
    case "$(basename "$f")" in tasks*) every=997 ;; esac
    # Its program on a thread of its own (K8 step 1e3, `kc-program`),
    # whose collections, its roots exact, pin no page; kc's own do.
    got=$(KAYAK_GC_STRESS=$every KAYAK_GC_POISON=1 KAYAK_GC_VERIFY=1 KAYAK_GC_VERBOSE=1 ./target/release/kc --db "$db/db" run "$f" 2>"$db/err" | tail -1)
    [ "$got" = "$want" ] || { echo "gc-stress: kc's $f in process: $got, not $want" >&2; tail -3 "$db/err" >&2; return 1; }
    pinned=$(grep -E 'thread kc-program$' "$db/err" | grep -oE '[0-9]+ pages pinned' | grep -cvE '^0 ' || true)
    [ "$pinned" = 0 ] || { echo "gc-stress: kc's $f in process: $pinned of its program's collections pinned pages" >&2; return 1; }
    ./target/release/kc --db "$db/db" --rt target/release/libkayak_kcrt.a build "$f" "$db/exe" >/dev/null 2>&1 \
        || { echo "gc-stress: kc's $f: kc build fails" >&2; return 1; }
    # Built, every 31st; `tasks-cells.fx` at every one (C638: a minor
    # collection between a store a cycle logged and its next slice), and
    # `tasks-shared-writes.fx` (K8 step 1d2: at every 31st no cycle
    # finishes, which moves what its writes reach of old objects).
    built=31
    case "$(basename "$f")" in tasks-cells* | tasks-shared-writes*) built=1 ;; esac
    # Under each major collector (C644: `copy` freed the large copy it made
    # of an array kc's code made in a page). Its roots all exact (K8 step
    # 1d0): no page pinned, by its collections' reports.
    for major in cycle mark copy; do
        got=$(KAYAK_GC_MAJOR=$major KAYAK_GC_STRESS=$built KAYAK_GC_POISON=1 KAYAK_GC_VERIFY=1 KAYAK_GC_VERBOSE=1 "$db/exe" 2>"$db/err" | tail -1)
        [ "$got" = "$want" ] || { echo "gc-stress: kc's $f built, major $major: $got, not $want" >&2; return 1; }
        pinned=$(grep -oE '[0-9]+ pages pinned' "$db/err" | grep -cvE '^0 ' || true)
        [ "$pinned" = 0 ] || { echo "gc-stress: kc's $f built, major $major: $pinned collections pinned pages" >&2; return 1; }
    done
    # A program of processes, at two workers, each process placed on the
    # second (K8 step 3.4: placed, `tasks-cells.fx` called the scheduler's
    # procedures, globals of the first worker's heap, as its collections
    # moved them).
    case "$(basename "$f")" in tasks*)
        got=$(KAYAK_GC_MAJOR=cycle KAYAK_WORKERS=2 KAYAK_PLACE=spread KAYAK_GC_STRESS=$built KAYAK_GC_POISON=1 KAYAK_GC_VERIFY=1 "$db/exe" 2>"$db/err" | tail -1)
        [ "$got" = "$want" ] || { echo "gc-stress: kc's $f built, placed at 2 workers: $got, not $want" >&2; tail -3 "$db/err" >&2; return 1; }
        ;;
    esac
}
# A workers' program (K8 step 3), built: at two workers, each process the
# first spawns placed on the second (`KAYAK_PLACE=spread`), a collection
# every 31st allocation on each, verified, under the cycle (past one
# worker the others are refused); placed and adopted alike.
workers_program() {
    f=$1
    db=$2
    want=$(sed -n '1s/^;; => //p' "$f")
    ./target/release/kc --db "$db/db" --rt target/release/libkayak_kcrt.a build "$f" "$db/exe" >/dev/null 2>&1 \
        || { echo "gc-stress: kc's $f: kc build fails" >&2; return 1; }
    got=$(KAYAK_GC_MAJOR=cycle KAYAK_WORKERS=2 KAYAK_PLACE=spread KAYAK_GC_STRESS=31 KAYAK_GC_POISON=1 KAYAK_GC_VERIFY=1 "$db/exe" 2>"$db/err" | tail -1)
    [ "$got" = "$want" ] || { echo "gc-stress: kc's $f built, placed at 2 workers: $got, not $want" >&2; tail -3 "$db/err" >&2; return 1; }
    grep -qE '^kayak: placed ([1-9][0-9]*), adopted \1$' "$db/err" \
        || { echo "gc-stress: kc's $f built, placed at 2 workers: $(grep 'kayak: placed' "$db/err" || echo 'none placed')" >&2; return 1; }
}
# A task program (K8 step 3.4), built: at two workers, each process it
# spawns unmonitored placed on the second, a collection every 31st
# allocation on each, verified, under the cycle; what it writes and its
# status as at one worker, unstressed (what it says of how many placed
# aside; one that fails says none).
tasks_program() {
    f=$1
    db=$2
    ./target/release/kc --db "$db/db" --rt target/release/libkayak_kcrt.a build "$f" "$db/exe" >/dev/null 2>&1 \
        || { echo "gc-stress: kc's $f: kc build fails" >&2; return 1; }
    # Each status kept (`set -e`: a program that fails, as one may mean to).
    rc1=0
    KAYAK_WORKERS=1 "$db/exe" >"$db/out1" 2>"$db/err1" </dev/null || rc1=$?
    rc2=0
    KAYAK_GC_MAJOR=cycle KAYAK_WORKERS=2 KAYAK_PLACE=spread KAYAK_GC_STRESS=31 KAYAK_GC_POISON=1 KAYAK_GC_VERIFY=1 "$db/exe" >"$db/out2" 2>"$db/err2" </dev/null || rc2=$?
    grep -v '^kayak: placed ' "$db/err2" >"$db/err2b" || true
    # What a task program may also write at more than one worker (C667,
    # kc-steps' `ADMITTED_AT_MANY`): `icell-claim.fx`'s two waiters' sends
    # in either order, 1042 where one worker writes 1033 (C657).
    case "$(basename "$f")" in
        icell-claim.fx) printf '#u\n#u\n#u\n#u\n#u\n1042\n' >"$db/also" ;;
        *) : >"$db/also" ;;
    esac
    if [ -s "$db/also" ] && cmp -s "$db/also" "$db/out2"; then cp "$db/out1" "$db/out2"; fi
    if [ $rc1 != $rc2 ] || ! cmp -s "$db/out1" "$db/out2" || ! cmp -s "$db/err1" "$db/err2b"; then
        echo "gc-stress: kc's $f built, placed at 2 workers: status $rc2, not $rc1; or what it writes differs" >&2
        tail -3 "$db/err2" >&2
        return 1
    fi
}
pids=
k=0
# The bloblets' too (C747): fields stored through the barrier, blobrefs
# (tag 010) whose owners the collections move; those that answer (one
# that fails, `;; => !`, fails its first run, which `set -e` ends).
for f in tests/kc/heap/*.fx $(grep -L '^;; => !' tests/kc/bloblets/*.fx); do
    k=$((k + 1))
    mkdir "$kcdb/$k"
    heap_program "$f" "$kcdb/$k" &
    pids="$pids $!"
done
for f in tests/kc/workers/*.fx; do
    k=$((k + 1))
    mkdir "$kcdb/$k"
    workers_program "$f" "$kcdb/$k" &
    pids="$pids $!"
done
for f in tests/kc/tasks/*.fx; do
    k=$((k + 1))
    mkdir "$kcdb/$k"
    tasks_program "$f" "$kcdb/$k" &
    pids="$pids $!"
done
failed=0
for p in $pids; do wait "$p" || failed=1; done
[ $failed = 0 ] || { rm -rf "$kcdb"; exit 1; }
rm -rf "$kcdb"
echo "gc-stress: kc's code in kayak-rt's heap, in process and built (each major), a collection every 31 allocations, verified; the workers' and the task programs placed at 2 workers"
fi
if wants compiler; then
# The compiler making itself, every 300007th: boot/src/kfx/ again.
cargo build --release --quiet -p kfx
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
KAYAK_GC_STRESS=300007 ./target/release/kfx kfx/kfx.unit "$tmp"
diff -r "$tmp" boot/src/kfx
echo "gc-stress: the compiler makes boot/src/kfx/ again, a collection every 300007 allocations"
fi

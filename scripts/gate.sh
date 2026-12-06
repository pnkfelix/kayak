#!/bin/sh
# Any command run on a snapshot of the working tree, or on a commit, in a
# worktree of its own, ../kayak-gate (C725; the user: "Should we start
# using worktrees and use them to run each test suite, so that we can
# speculatively start the next phase of work while the tests run"): the
# pre-check, the corpus, kc-steps, a branch's promotion gate, while the
# work goes on here. scripts/check-snapshot.sh is the full check's, in
# ../kayak-snapshot; this is the rest's.
#
# usage: scripts/gate.sh [--at REV] [--name NAME] -- CMD [ARG...]
#
# Without --at, the snapshot is every file git would add (`git add -A`,
# .gitignore respected), as a commit on HEAD made through an index of its
# own, as check-snapshot's. The worktree is ../kayak-NAME (NAME `gate` by
# default; two at once need two names), kept from run to run so that its
# target/ builds incrementally; its target/fixpt-cache is this tree's,
# shared. CMD runs there, its output in ../kayak-NAME/gate.log, its last
# lines said after, its exit status this script's.
#
# CPUs: CMD runs on KAYAK_CHECK_CPUS (default 0-63), as check-snapshot's
# check does, so that work here on the others (scripts/dev, 64-127) does
# not skew kc-bench's timings.
set -eu
at=""
name=gate
while [ $# -gt 0 ]; do
    case "$1" in
    --at) at=$2; shift 2 ;;
    --name) name=$2; shift 2 ;;
    --) shift; break ;;
    *) echo "gate: usage: scripts/gate.sh [--at REV] [--name NAME] -- CMD [ARG...]" >&2; exit 2 ;;
    esac
done
[ $# -gt 0 ] || { echo "gate: no command" >&2; exit 2; }
cd "$(dirname "$0")/.."
here=$(pwd)
wt=$(cd .. && pwd)/kayak-$name
if [ -n "$at" ]; then
    commit=$(git rev-parse --verify "$at^{commit}")
else
    idx=$(mktemp)
    cp "$(git rev-parse --git-dir)/index" "$idx"
    GIT_INDEX_FILE=$idx git add -A
    tree=$(GIT_INDEX_FILE=$idx git write-tree)
    rm -f "$idx"
    commit=$(git commit-tree "$tree" -p HEAD -m "gate snapshot of $tree")
fi
if [ ! -d "$wt" ]; then
    git worktree add --detach "$wt" "$commit" > /dev/null
fi
git -C "$wt" checkout --quiet --detach --force "$commit"
git -C "$wt" clean --quiet -ffdx -e /target -e /gate.log
mkdir -p "$wt/target" target/fixpt-cache
[ -L "$wt/target/fixpt-cache" ] || { rm -rf "$wt/target/fixpt-cache"; ln -s "$here/target/fixpt-cache" "$wt/target/fixpt-cache"; }
echo "gate: directory $wt"
echo "gate: commit $commit"
echo "gate: log $wt/gate.log"
status=0
(cd "$wt" && taskset -c "${KAYAK_CHECK_CPUS-0-63}" "$@") > "$wt/gate.log" 2>&1 || status=$?
tail -n 5 "$wt/gate.log"
if [ "$status" -ne 0 ]; then
    echo "gate: FAILED, status $status (directory $wt, log $wt/gate.log)"
else
    echo "gate: passed (directory $wt)"
fi
exit "$status"

#!/bin/sh
# What is run before a full check (scripts/check-snapshot.sh), so that
# what would fail it fails sooner and alone, in under a minute (C571; the
# user: "I'd like to get it down to like 30 to 60 seconds"): what the tree
# generates of itself, where stale (scripts/gen.py, C596), clippy of the workspace and of kayak-rt
# with each feature the check does not lint so, kc's edits (what runs
# again as programs are edited: `kc-steps.py --edits`, C664, under a
# second), and Fixpt's programs but
# the few slowest on the engine (`run-fixpt-programs.py --quick`). The
# collector's stress, the `rust-repl` and `unsafe-par` builds and the
# slowest programs are the full check's alone (they were 2 of this
# script's 3 minutes, and the full check runs each). Each
# step timed by name (`scripts/timed`), the whole too (`pre-check`); every
# step run, and the script exits 1 if any failed, so that a failed run is
# never recorded as a time.
#
# usage: scripts/pre-check.sh
set -u
[ -z "${TIMED_PRE_CHECK-}" ] && TIMED_PRE_CHECK=1 exec "$(dirname "$0")/timed" pre-check "$0" "$@"
cd "$(dirname "$0")/.."
failed=
# A step timed by its name, NAME; noted if it fails. A clippy or a build
# may find its work done (nothing changed since): one under 5 s is not
# recorded (`--at-least`).
run() {
    name=$1
    shift
    scripts/timed --at-least 5 "$name" "$@" || failed="$failed $name"
}
# What the tree generates, made where stale, in order (C596, scripts/gen.py:
# the expander's port, formatting, the identity, regen, lang items).
scripts/timed --at-least 5 gen python3 -I scripts/gen.py || failed="$failed gen"
# No new quadratic `string-append` in the KFX sources (C706): under a second.
python3 -I scripts/lint-kfx.py || failed="$failed lint-kfx"
# Fast, not because its work is done: recorded however short.
scripts/timed kc-steps-edits python3 -I scripts/kc-steps.py --edits || failed="$failed kc-steps-edits"
# The marks, the default (C734), checked on the edits: a node they took as
# current verified by its reads too.
scripts/timed kc-steps-edits-marks-check python3 -I scripts/kc-steps.py --edits --marks-check || failed="$failed kc-steps-edits-marks-check"
run clippy-workspace cargo clippy --release --workspace --all-targets --quiet -- -D warnings
run clippy-heap-stats cargo clippy --release -p kayak-rt --all-targets --features heap-stats --quiet -- -D warnings
run clippy-unsafe-par cargo clippy --release -p kayak-rt --all-targets --features unsafe-par --quiet -- -D warnings
run fixpt-programs-quick sh -c 'python3 -I scripts/run-fixpt-programs.py --quick > target/fixpt-programs.log 2>&1; s=$?; tail -3 target/fixpt-programs.log; exit $s'
if [ -n "$failed" ]; then
    echo "pre-check: failed:$failed" >&2
    exit 1
fi
echo "pre-check: all passed"

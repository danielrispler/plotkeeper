#!/bin/sh
# `sh scripts/check/muzzle.sh <rule> <command...>`: what `npm run check`, `npm run check:fast`, `npm run snap` and
# `npm run snap:all` run first.
# With `muzzle` on PATH, the command waits in muzzle's queue, which every worktree, clone and agent on the machine shares, for
# the slots `~/.config/muzzle/config.toml` gives <rule> (`rust-full`, `check-fast`, `snap-focused` or `snap-all`; never pinned
# here, so the weights stay tunable there; muzzle gives a rule that is missing there 1 slot, with a warning), then runs with
# its own parallelism capped to that share. Without muzzle it runs as before: `npm run check` then takes one of slot.mjs's two
# check slots. A muzzle that is installed but fails (a full queue past `--timeout`, an unwritable state folder) fails the
# command with muzzle's own message; it never reruns unqueued.
# Muzzle's opt-in recipe (its D20): `IN_MUZZLE` marks the rerun inside the claim, so it does not queue again.
# GATE_REPORT=<file> has muzzle write the run's report (its wait and run times) to that file.
set -eu
rule=$1
shift
if [ -z "${IN_MUZZLE:-}" ]; then
  if ! command -v muzzle >/dev/null 2>&1; then
    echo "check: muzzle is not on PATH, so $rule runs without its queue" >&2
    exec "$@"
  fi
  set -- -- sh "$0" "$rule" "$@"
  if [ -n "${GATE_REPORT:-}" ]; then set -- --report "$GATE_REPORT" "$@"; fi
  export IN_MUZZLE=1
  # Separate limits for the queue and the run: an outer `timeout` would count the wait.
  exec muzzle run --rule "$rule" --timeout 600 --run-timeout 900 "$@"
fi
if [ -z "${MUZZLE_HOLD:-}" ]; then
  echo "check: IN_MUZZLE is set but muzzle gave no MUZZLE_HOLD, so $rule stops before it runs" >&2
  exit 125
fi
# After admission: muzzle sets its own compiler limits from the slots, and these replace them.
case $rule in rust-full | check-fast) export CARGO_BUILD_JOBS=5 NEXTEST_TEST_THREADS=4 ;; esac
exec "$@"

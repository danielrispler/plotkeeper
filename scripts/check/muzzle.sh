#!/bin/sh
# `sh scripts/check/muzzle.sh <rule> <command...>`: what every heavy npm script runs its heavy command through, and what an
# agent runs any other heavy command through (`AGENTS.md`, "Checks").
# With `muzzle` on PATH, the command waits in muzzle's queue, which every worktree, clone and agent on the machine shares, for
# the slots `~/.config/muzzle/config.toml` gives <rule> (`rust-full`, `check-fast`, `snap-focused` or `snap-all`; never pinned
# here, so the weights stay tunable there; muzzle gives a rule that is missing there 1 slot, with a warning), then runs with
# its own parallelism capped to that share. Any other <rule> is a label for muzzle's reports and claims 3 slots; muzzle warns
# that its config lacks it. Without muzzle it runs as before, and says so once: `npm run check` then takes one of slot.mjs's
# two check slots. A muzzle that is installed but fails (a full queue past `--timeout`, an unwritable state folder) fails the
# command with muzzle's own message; it never reruns unqueued.
# Muzzle's opt-in recipe (its D20): `IN_MUZZLE` marks the rerun inside the claim, so a command in it that comes through here
# too, such as `npm run check`'s clippy, runs at once in that claim: it never waits for slots its own caller holds.
# GATE_REPORT=<file> has muzzle write the run's report (its wait and run times) to that file.
set -eu
rule=$1
shift
# On macOS `/usr/bin/git` is a stub that asks `xcrun` for the real `git` on every call, and under a temporary HOME, as in
# most tests, each call also runs `xcodebuild -license check`: about 83 ms of processor against 4 for the real one. A
# check's tests make about 18,000 `git` calls (#803). So when the stub is the first `git` on PATH, the folder of the `git`
# it forwards to goes right before `/usr/bin`. Every folder before `/usr/bin` keeps its place, and the folder's other tools
# pass over only `/usr/bin`'s stubs, which run those same tools. Any other first `git`, such as Homebrew's or a test's fake,
# is left first.
if [ "$(command -v git)" = /usr/bin/git ] && [ "$(uname)" = Darwin ] && real=$(xcrun -f git 2>/dev/null) && [ -n "$real" ]; then
  path=:$PATH:
  path=${path%%:/usr/bin:*}:${real%/git}:/usr/bin:${path#*:/usr/bin:}
  path=${path#:}
  export PATH="${path%:}"
fi
if [ -z "${IN_MUZZLE:-}" ]; then
  if ! command -v muzzle >/dev/null 2>&1; then
    [ -n "${MUZZLE_MISSING:-}" ] || echo "check: muzzle is not on PATH, so $rule runs without its queue" >&2
    export MUZZLE_MISSING=1
    exec "$@"
  fi
  set -- -- sh "$0" "$rule" "$@"
  if [ -n "${GATE_REPORT:-}" ]; then set -- --report "$GATE_REPORT" "$@"; fi
  case $rule in
    rust-full | check-fast | snap-focused | snap-all) ;;
    demo-check) set -- --slots 99 "$@" ;; # It measures the processor, so it runs alone: muzzle cuts a claim to its budget.
    *) set -- --slots 3 "$@" ;;
  esac
  export IN_MUZZLE=1
  # Separate limits for the queue and the run: an outer `timeout` would count the wait.
  exec muzzle run --rule "$rule" --timeout 600 --run-timeout 900 "$@"
fi
if [ -z "${MUZZLE_HOLD:-}" ]; then
  echo "check: IN_MUZZLE is set but muzzle gave no MUZZLE_HOLD, so $rule stops before it runs" >&2
  exit 125
fi
# After admission: muzzle sets its own compiler limits from the slots, and these replace them.
# Muzzle caps cargo's jobs to the slots, but not nextest's tests.
case $rule in
  rust-full | check-fast) export CARGO_BUILD_JOBS=5 NEXTEST_TEST_THREADS=4 ;;
  snap-focused | snap-all) ;;
  *) export NEXTEST_TEST_THREADS="${NEXTEST_TEST_THREADS:-${MUZZLE_SLOTS:-3}}" ;;
esac
exec "$@"

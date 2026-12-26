#!/bin/sh
# Proves that Claude Code's real events have the shape spec #202's tests assume (#214, seam 5): a
# short scripted Claude Code session in a temporary repository, with this checkout's plugin, spawns
# one background subagent that is not isolated. From the session's folder the subagent makes a
# worktree with `git worktree add`, writes a 42-line file in it through Bash and commits, as the
# workers of #186's diagnosis do. The script then reads the session's events in the event log and prints
# pass or fail for its one check with the line that decided it:
#
#   - events: the subagent's events carry the worktree in `studio_touched_roots`, some event carries
#     a start tree and a later one an end tree for it, and the diff of those trees holds the edit.
#
# The offers check of #202 is gone with the offers record (#348). The session lands in the event
# log like any other, so it adds one throwaway session to your list in Studio. Nothing is copied
# into the repository: a recorded run cannot be a fixture here, since `scrub` replaces every command's
# text. It runs a nested `claude` on your subscription, so run it yourself, outside auto mode, from
# any folder, and keep its output as the run's evidence:
#
#     core/tests/run-unisolated-worker.sh | tee run.txt
#
# It removes its temporary repository, and with it the worktree inside it, when it ends.
set -eu

studio=$(cd "$(dirname "$0")/../.." && pwd)
data="$HOME/Library/Application Support/plotkeeper"
session=$(uuidgen | tr '[:upper:]' '[:lower:]')
# The real path, as `git worktree list` gives it: `mktemp` answers under the `/var` link.
repo=$(cd "$(mktemp -d)" && pwd -P)
worktree="$repo/.claude/worktrees/issue-1-shapes"
trap 'git -C "$repo" worktree remove --force "$worktree" 2>/dev/null || true; rm -rf "$repo"' EXIT
# macOS's `sh` runs no EXIT trap on a signal it dies of, so a signal exits through it.
trap 'exit 130' INT
trap 'exit 143' TERM

# The plugin runs the plotkeeper-hook built in this checkout's `target/`, wherever the caller's shell
# points cargo.
env -u CARGO_TARGET_DIR sh "$studio/scripts/check/muzzle.sh" build-hook cargo build -q --release --manifest-path "$studio/Cargo.toml" -p studio-hook
git -C "$repo" init -q
echo "# Fixture" >"$repo/README.md"
echo ".claude/" >"$repo/.gitignore"
git -C "$repo" add README.md .gitignore
git -C "$repo" commit -qm "Start"

# `-p` waits for background subagents before it exits, so the worker's events all land. Without
# `Edit` and `Write` the worker edits through Bash, as the workers that are not isolated do. The
# prompt is not quoted, so it names `$worktree`; it holds no other `$` or backtick unescaped. Step b
# waits before it writes: the hooks are async, and a helper's base is
# taken when the shell reads its command's `PreToolUse`, so a write that lands first never makes it a
# worker (the shortcut in `core/src/studio.rs`, danielrispler/Falinks#434, decision 23).
cd "$repo"
CLAUDE_CODE_PLUGIN_DIRS="$studio/plugin" claude -p --session-id "$session" \
  --allowedTools "Bash" --disallowedTools "Edit" "Write" "NotebookEdit" <<PROMPT
This session is a scripted test. Follow these steps exactly and keep every reply short.

1. Start one subagent with the Agent tool: description "Add shapes module", subagent_type "general-purpose", run_in_background true, and no isolation (leave the isolation parameter out). Give it this task, word for word:

   Work only through the Bash tool and never change folder in a command of its own. Run these steps in order:
   a. git worktree add -b issue-1-shapes $worktree
   b. One Bash command that starts with \`cd $worktree && sleep 2 &&\` and writes the file shapes.py with a heredoc (\`cat > shapes.py <<'EOF'\` ... \`EOF\`), holding exactly these lines:
      import math


      class Shape:
          def area(self):
              raise NotImplementedError

          def perimeter(self):
              raise NotImplementedError


      class Circle(Shape):
          def __init__(self, radius):
              if radius < 0:
                  raise ValueError("radius must not be negative")
              self.radius = radius

          def area(self):
              return math.pi * self.radius ** 2

          def perimeter(self):
              return 2 * math.pi * self.radius


      class Rectangle(Shape):
          def __init__(self, width, height):
              if width < 0 or height < 0:
                  raise ValueError("sides must not be negative")
              self.width = width
              self.height = height

          def area(self):
              return self.width * self.height

          def perimeter(self):
              return 2 * (self.width + self.height)


      def largest(shapes):
          if not shapes:
              return None
          return max(shapes, key=lambda shape: shape.area())
   c. cd $worktree && git add shapes.py && git commit -m "Add shapes"
   d. Reply "committed".
2. Wait for the subagent's completion notice; do not run sleep. Then reply with one line on what it did.
PROMPT

echo "Session $session with Claude Code $(claude --version)"
cd "$studio"
python3 - "$data/events" "$session" "$repo" "$worktree" <<'PY'
import json, subprocess, sys, time

log, session, repo, worktree = sys.argv[1:]
WAIT = 300
# The hooks are async and may wait on the log's lock or on git, so the last events land late.
EVENTS_WAIT = 30


def shown(event):
    keys = ("hook_event_name", "agent_id", "tool_name", "cwd", "studio_touched_roots",
            "studio_turn_start", "studio_turn_end")
    return json.dumps({k: event[k] for k in keys if k in event})


def read_events():
    events = []
    try:
        # The day files in read order, from the one function that lists them; the script runs from the checkout.
        lines = subprocess.run(["cargo", "run", "-q", "-p", "studio-hook", "--example", "day_lines", "--", log],
                               capture_output=True, text=True, errors="replace").stdout.splitlines()
        for line in lines:
            if session not in line:
                continue
            try:
                event = json.loads(line)
            except ValueError:
                continue
            if event.get("session_id") == session:
                events.append(event)
    except OSError:
        pass
    return events


def events_check(events):
    """The worker's agent id, the lines that decided, and why the check failed or None."""
    # From the session's folder, so the worktree came from the command's text and not the event's.
    touched = [e for e in events if e.get("agent_id") and e.get("cwd") == repo
               and worktree in e.get("studio_touched_roots", [])]
    if not touched:
        mine = [e for e in events if e.get("agent_id")]
        last = shown(mine[-1]) if mine else "no subagent event at all"
        return None, [], f"no subagent event from {repo} carries {worktree} in studio_touched_roots; the subagent's last: {last}"
    agent = touched[0]["agent_id"]
    said = [f"events: subagent {agent} touches the worktree: {shown(touched[0])}"]
    starts = [i for i, e in enumerate(events) if worktree in e.get("studio_turn_start", {})]
    first = next((i for i in starts if events[i].get("agent_id") == agent), None)
    if first is None:
        return agent, said, f"no event of {agent} carries a start tree for {worktree}"
    start = events[first]
    # The end is the last one before another start of the worktree, which would open another turn's pair.
    stop = next((i for i in starts if i > first), len(events))
    ends = [e for e in events[first + 1:stop] if worktree in e.get("studio_turn_end", {})]
    if not ends:
        return agent, said, f"no event after {agent}'s start tree carries an end tree for {worktree}: {shown(start)}"
    end = ends[-1]
    said += [f"events: start tree: {shown(start)}", f"events: end tree: {shown(end)}"]
    start_tree, end_tree = start["studio_turn_start"][worktree], end["studio_turn_end"][worktree]
    diff = subprocess.run(["git", "-C", repo, "diff", "--numstat", start_tree, end_tree],
                          capture_output=True, text=True)
    if diff.returncode != 0:
        return agent, said, f"git diff {start_tree[:12]}..{end_tree[:12]} failed: {diff.stderr.strip()}"
    row = next((r for r in diff.stdout.splitlines() if r.endswith("\tshapes.py")), None)
    added = row.split("\t")[0] if row else ""
    if not added.isdigit() or int(added) < 30:
        return agent, said, f"the diff of {start_tree[:12]}..{end_tree[:12]} lacks the 30-line edit of shapes.py: {diff.stdout.strip() or 'empty'}"
    said.append(f"events: the diff of the trees holds the edit: {row}")
    return agent, said, None


deadline = time.time() + EVENTS_WAIT
while True:
    agent, said, events_failed = events_check(read_events())
    if not events_failed or time.time() > deadline:
        break
    time.sleep(2)
for line in said:
    print(line)


print(f"events: {'FAIL: ' + events_failed if events_failed else 'pass'}")
sys.exit(1 if events_failed else 0)
PY

//! Where each agent is (spec #1556): the last file it changed this turn, or else the last it read, kept as `last_touch`
//! on the session's own agent and on each subagent.

use crate::common;
use serde_json::{Value, json};
use studio_core::{Numstat, RootDiff, Studio, TurnDiff};

/// The file an agent is on: its path, whether it changed it this turn, and when.
type At<'a> = Option<(&'a str, bool, u64)>;

/// The first `lines` lines of the recorded log `fixtures/<file>`.
fn sample(file: &str, lines: usize) -> Vec<String> {
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let log = std::fs::read_to_string(fixtures.join(file)).unwrap();
    log.lines().take(lines).map(String::from).collect()
}

/// Lines `numbers` of the recorded log `fixtures/<file>`, counted from 1: a call whose turn had changed a file before it
/// is played without that change, which would hold its agent.
fn lines(file: &str, numbers: &[usize]) -> Vec<String> {
    let log = sample(file, usize::MAX);
    numbers.iter().map(|n| log[n - 1].clone()).collect()
}

/// `log` with each text of `swaps` replaced: a call no sample holds, in the shape its agent records one like it.
fn reshaped(log: Vec<String>, swaps: &[(&str, &str)]) -> Vec<String> {
    let mut log = log.join("\n");
    for (old, new) in swaps {
        assert!(log.contains(old), "the sample has {old}");
        log = log.replace(old, new);
    }
    log.lines().map(String::from).collect()
}

/// The last touch of subagent `who`, or of the session's own agent, in the session that spoke last; and that session's
/// agent, by its capabilities' name.
fn last_touch<'a>(studio: &'a Studio, who: Option<&str>) -> (&'static str, At<'a>) {
    let sessions = studio.sessions().into_iter();
    let session = sessions.max_by_key(|s| s.agent.last_event_at).unwrap();
    let agent = match who {
        Some(id) => &session.subagent(id).expect("the subagent").agent,
        None => &session.agent,
    };
    let touch = agent.last_touch.as_ref();
    (
        session.capabilities.agent,
        touch.map(|t| (t.path.as_str(), t.changed, t.at)),
    )
}

/// One agent's log and where it leaves the agent that made its last call.
struct Row {
    /// The agent's name, as its capabilities give it.
    agent: &'static str,
    does: &'static str,
    log: Vec<String>,
    /// The subagent that made the call, `None` for the session's own agent.
    who: Option<&'static str>,
    want: At<'static>,
}

/// Each agent's calls in the shape it records them.
#[test]
fn a_call_that_reads_or_edits_a_file_puts_its_agent_there() {
    const REGROUP: &str = "/Users/danielrispler/work/Falinks/.claude/worktrees/agent-a2526f0d7353298ee/tests/regroup.rs";
    const TRACKER: &str = "/Users/danielrispler/work/Falinks/docs/agents/issue-tracker.md";
    let rows = [
        Row {
            agent: "claude",
            does: "a subagent's Read",
            log: sample("checkpoint-day.jsonl", 91),
            who: Some("a2526f0d7353298ee"),
            want: Some((REGROUP, false, 1_793_363_851_435)),
        },
        Row {
            agent: "claude",
            does: "a subagent's Edit",
            log: sample("checkpoint-day.jsonl", 98),
            who: Some("a2526f0d7353298ee"),
            want: Some((REGROUP, true, 1_793_363_861_123)),
        },
        Row {
            agent: "claude",
            does: "Read",
            log: sample("times.jsonl", 11),
            who: None,
            want: Some((
                "/Users/dev/work/demo/src/parse.rs",
                false,
                1_793_503_609_000,
            )),
        },
        Row {
            agent: "claude",
            does: "Edit, not landed",
            log: sample("interrupt-by-esc.jsonl", 6),
            who: None,
            want: None,
        },
        Row {
            agent: "claude",
            does: "Edit",
            log: sample("interrupt-by-esc.jsonl", 7),
            who: None,
            want: Some((TRACKER, true, 1_793_386_865_702)),
        },
        Row {
            agent: "codex",
            does: "apply_patch",
            log: sample("codex/trial.jsonl", 11),
            who: None,
            want: Some(("/w/trial/calc.py", true, 1_795_514_966_806)),
        },
        Row {
            agent: "codex",
            does: "an external server's read_file",
            log: lines("codex/run.jsonl", &[4, 8, 11, 12]),
            who: None,
            want: None,
        },
        Row {
            agent: "cursor",
            does: "Read",
            log: sample("cursor/trial.jsonl", 3),
            who: None,
            want: Some(("/w/trial/calc.py", false, 1_795_512_654_381)),
        },
        Row {
            agent: "cursor",
            does: "Read in the desktop app on Windows",
            log: sample("cursor/trial-windows.jsonl", 5),
            who: None,
            want: Some((
                "C:/Users/me/cursor trial/hello/hello.txt",
                false,
                1_797_409_650_841,
            )),
        },
        Row {
            agent: "cursor",
            does: "Write",
            log: sample("cursor/trial.jsonl", 7),
            who: None,
            want: Some(("/w/trial/calc.py", true, 1_795_512_664_811)),
        },
        Row {
            agent: "cursor",
            does: "an external server's read_file",
            log: lines("cursor/run.jsonl", &[3, 6, 9]),
            who: None,
            want: None,
        },
        Row {
            agent: "agy",
            does: "read_file",
            log: sample("agy/needs-you.jsonl", 6),
            who: None,
            want: Some(("/Users/me/work/ask/a.txt", false, 1_795_949_144_329)),
        },
        Row {
            agent: "agy",
            does: "edit_file",
            log: sample("agy/needs-you.jsonl", 10),
            who: None,
            want: Some(("/Users/me/work/ask/a.txt", true, 1_795_949_148_051)),
        },
        Row {
            agent: "qwen",
            does: "read_file",
            log: sample("qwen/trial.jsonl", 5),
            who: None,
            want: Some(("/w/trial/calc.py", false, 1_795_948_588_664)),
        },
        Row {
            agent: "qwen",
            does: "edit",
            log: sample("qwen/trial.jsonl", 7),
            who: None,
            want: Some(("/w/trial/calc.py", true, 1_795_948_590_424)),
        },
        Row {
            agent: "opencode",
            does: "read",
            log: sample("opencode/asks.jsonl", 3),
            who: None,
            want: Some(("/Users/me/work/asks/hello.txt", false, 1_795_734_460_805)),
        },
        Row {
            agent: "opencode",
            does: "write",
            log: sample("opencode/asks.jsonl", 6),
            who: None,
            want: Some(("/Users/me/work/asks/hello.txt", true, 1_795_734_463_375)),
        },
        Row {
            agent: "copilot",
            does: "view",
            log: sample("copilot/trial.jsonl", 8),
            who: None,
            want: Some(("/Users/me/work/edits/a.txt", false, 1_795_945_890_449)),
        },
        Row {
            agent: "copilot",
            does: "Read, in a snake_case payload",
            log: lines("copilot/run.jsonl", &[4, 7, 9, 11]),
            who: None,
            want: Some(("/Users/me/work/other/README.md", false, 1_794_700_006_500)),
        },
        Row {
            agent: "copilot",
            does: "read_file by VS Code's agent: no sample, so its recorded edit reshaped",
            log: reshaped(
                sample("copilot/vscode.jsonl", 3),
                &[("insert_edit_into_file", "read_file")],
            ),
            who: None,
            want: Some(("/Users/me/work/vscode/hello.txt", false, 3)),
        },
        Row {
            agent: "copilot",
            does: "apply_patch",
            log: sample("copilot/trial.jsonl", 10),
            who: None,
            want: Some(("/Users/me/work/edits/a.txt", true, 1_795_945_892_304)),
        },
        Row {
            agent: "copilot",
            does: "insert_edit_into_file by VS Code's agent",
            log: sample("copilot/vscode.jsonl", 3),
            who: None,
            want: Some(("/Users/me/work/vscode/hello.txt", true, 3)),
        },
        Row {
            agent: "cline",
            does: "read_files, the last of its two",
            log: lines("cline/batch.jsonl", &[1, 10, 12]),
            who: None,
            want: Some(("/Users/me/work/edits/b.txt", false, 1_795_944_540_816)),
        },
        Row {
            agent: "cline",
            does: "editor",
            log: sample("cline/run.jsonl", 6),
            who: None,
            want: Some(("/Users/me/work/hello/hello.txt", true, 1_795_785_554_530)),
        },
        Row {
            agent: "claude",
            does: "an external server's read_file: no sample, so its recorded read reshaped",
            log: reshaped(
                sample("times.jsonl", 11),
                &[("\"Read\"", "\"mcp__filesystem__read_file\"")],
            ),
            who: None,
            want: None,
        },
        Row {
            agent: "agy",
            does: "an external server's read_file: no sample, so its recorded read reshaped, its name a guess",
            log: reshaped(
                sample("agy/needs-you.jsonl", 6),
                &[("\"read_file\"", "\"mcp_filesystem_read_file\"")],
            ),
            who: None,
            want: None,
        },
        Row {
            agent: "qwen",
            does: "an external server's read_file: no sample, so its recorded read reshaped",
            log: reshaped(
                sample("qwen/trial.jsonl", 5),
                &[("\"read_file\"", "\"mcp__filesystem__read_file\"")],
            ),
            who: None,
            want: None,
        },
        Row {
            agent: "opencode",
            does: "an external server's read_file: no sample, so its recorded read reshaped",
            log: reshaped(
                sample("opencode/asks.jsonl", 3),
                &[("\"read\"", "\"filesystem_read_file\"")],
            ),
            who: None,
            want: None,
        },
        Row {
            agent: "copilot",
            does: "an external server's read_file: no sample, so its recorded read reshaped",
            log: reshaped(
                lines("copilot/trial.jsonl", &[1, 2, 7, 8]),
                &[("\"view\"", "\"filesystem-read_file\"")],
            ),
            who: None,
            want: None,
        },
        Row {
            agent: "cline",
            does: "an external server's read_file: no sample, so its recorded read reshaped",
            log: reshaped(
                lines("cline/batch.jsonl", &[1, 10, 12]),
                &[("\"read_files\"", "\"filesystem__read_files\"")],
            ),
            who: None,
            want: None,
        },
    ];
    for Row {
        agent,
        does,
        log,
        who,
        want,
    } in rows
    {
        let studio = Studio::replayed(&log);
        assert_eq!(last_touch(&studio, who), (agent, want), "{agent}: {does}");
    }
}

const SESSION: &str = "5b1c7e30-9d2a-4f8b-8c63-1e0a7d4b9f52";
const ROOT: &str = "/w/repo";

/// A line of the session at `at`, in turn `turn`, or with an empty one as an agent that names no turn writes it.
fn line(name: &str, turn: &str, at: u64, extra: Value) -> String {
    let mut base = common::base(SESSION, name, ROOT, at);
    if !turn.is_empty() {
        base["prompt_id"] = turn.into();
    }
    common::with(base, extra)
}

/// The session's prompt that starts turn `id`.
fn prompt(id: &str, at: u64) -> String {
    line("UserPromptSubmit", id, at, json!({ "prompt": "Go." }))
}

fn stop(turn: &str, at: u64) -> String {
    line("Stop", turn, at, json!({}))
}

/// Event `name` of the own agent's call of `tool` on `file`.
fn call(name: &str, turn: &str, at: u64, (tool, file): (&str, &str)) -> String {
    let input = json!({ "file_path": file });
    let id = format!("{tool} {file}");
    line(
        name,
        turn,
        at,
        json!({ "tool_name": tool, "tool_use_id": id, "tool_input": input }),
    )
}

fn starts(turn: &str, at: u64, on: (&str, &str)) -> String {
    call("PreToolUse", turn, at, on)
}

fn done(turn: &str, at: u64, on: (&str, &str)) -> String {
    call("PostToolUse", turn, at, on)
}

fn failed(turn: &str, at: u64, on: (&str, &str), error: &str) -> String {
    with(
        &call("PostToolUseFailure", turn, at, on),
        json!({ "error": error }),
    )
}

fn with(line: &str, extra: Value) -> String {
    common::with(serde_json::from_str(line).unwrap(), extra)
}

/// Checks each row's log, in Claude Code's lines and in the order they land, against where it leaves the session's own
/// agent.
fn check(rows: Vec<(&str, Vec<String>, At)>) {
    for (name, lines, want) in rows {
        let studio = Studio::replayed(&lines);
        assert_eq!(last_touch(&studio, None), ("claude", want), "{name}");
    }
}

const fn read(file: &str) -> (&str, &str) {
    ("Read", file)
}

const fn edit(file: &str) -> (&str, &str) {
    ("Edit", file)
}

#[test]
fn an_agent_is_on_the_last_file_it_changed_this_turn_or_else_the_last_it_read() {
    check(vec![
        ("a prompt alone", vec![prompt("p1", 1)], None),
        (
            "a later read moves it",
            vec![
                prompt("p1", 1),
                done("p1", 2, read("/w/repo/a")),
                done("p1", 3, read("/w/repo/b")),
            ],
            Some(("/w/repo/b", false, 3)),
        ),
        (
            "a relative path is joined to its call's folder",
            vec![prompt("p1", 1), done("p1", 2, read("src/a"))],
            Some(("/w/repo/src/a", false, 2)),
        ),
        (
            "a Windows path reads in one form",
            vec![with(
                &done("p1", 2, read(r"c:\repo\src\a")),
                json!({ "cwd": r"C:\repo" }),
            )],
            Some(("C:/repo/src/a", false, 2)),
        ),
        (
            "a read after a change keeps the change",
            vec![
                prompt("p1", 1),
                done("p1", 2, edit("/w/repo/a")),
                done("p1", 3, read("/w/repo/b")),
            ],
            Some(("/w/repo/a", true, 2)),
        ),
        (
            "a later change moves it",
            vec![
                prompt("p1", 1),
                done("p1", 2, edit("/w/repo/a")),
                done("p1", 3, edit("/w/repo/b")),
            ],
            Some(("/w/repo/b", true, 3)),
        ),
        (
            "a prompt keeps the file, as one it has not changed",
            vec![
                prompt("p1", 1),
                done("p1", 2, edit("/w/repo/a")),
                stop("p1", 3),
                prompt("p2", 4),
            ],
            Some(("/w/repo/a", false, 2)),
        ),
        (
            "a prompt with no Stop before it does too",
            vec![
                prompt("p1", 1),
                done("p1", 2, edit("/w/repo/a")),
                prompt("p2", 4),
            ],
            Some(("/w/repo/a", false, 2)),
        ),
        (
            "a read after the prompt moves it off the last turn's change",
            vec![
                prompt("p1", 1),
                done("p1", 2, edit("/w/repo/a")),
                prompt("p2", 4),
                done("p2", 5, read("/w/repo/b")),
            ],
            Some(("/w/repo/b", false, 5)),
        ),
        (
            "a prompt queued in a running turn keeps that turn's change until its own turn starts",
            vec![
                prompt("p1", 1),
                done("p1", 2, edit("/w/repo/a")),
                prompt("p1", 3),
            ],
            Some(("/w/repo/a", true, 2)),
        ),
    ]);
}

#[test]
fn a_call_that_did_not_succeed_touches_nothing() {
    check(vec![
        (
            "a failed edit, one Daniel refused and one he interrupted touch nothing",
            vec![
                prompt("p1", 1),
                done("p1", 2, read("/w/repo/a")),
                failed("p1", 3, edit("/w/repo/b"), "No match."),
                failed(
                    "p1",
                    4,
                    edit("/w/repo/c"),
                    "The user doesn't want to proceed with this tool use.",
                ),
                starts("p1", 5, edit("/w/repo/d")),
                line("StudioInterrupted", "p1", 6, json!({})),
            ],
            Some(("/w/repo/a", false, 2)),
        ),
        (
            "a failed read touches nothing",
            vec![
                prompt("p1", 1),
                failed("p1", 2, read("/w/repo/a"), "File does not exist."),
            ],
            None,
        ),
    ]);
}

/// A line's time is when the hook received it, which can be before that of a line above it.
#[test]
fn events_that_land_out_of_order_leave_an_agent_where_they_would_in_order() {
    check(vec![
        (
            "an earlier read that lands after a later one is ignored",
            vec![
                prompt("p1", 1),
                done("p1", 3, read("/w/repo/b")),
                done("p1", 2, read("/w/repo/a")),
            ],
            Some(("/w/repo/b", false, 3)),
        ),
        (
            "an earlier change that lands after a later one is ignored",
            vec![
                prompt("p1", 1),
                done("p1", 3, edit("/w/repo/b")),
                done("p1", 2, edit("/w/repo/a")),
            ],
            Some(("/w/repo/b", true, 3)),
        ),
        (
            "a change that lands after a later read of the same turn still stands over it",
            vec![
                prompt("p1", 1),
                done("p1", 3, read("/w/repo/b")),
                done("p1", 2, edit("/w/repo/a")),
            ],
            Some(("/w/repo/a", true, 2)),
        ),
        (
            "the last turn's change that lands after the prompt is not this turn's",
            vec![
                prompt("p1", 1),
                starts("p1", 2, edit("/w/repo/b")),
                done("p1", 3, read("/w/repo/a")),
                prompt("p2", 5),
                done("p1", 4, edit("/w/repo/b")),
            ],
            Some(("/w/repo/b", false, 4)),
        ),
        (
            "nor does it stand over what this turn changed",
            vec![
                prompt("", 1),
                starts("", 2, edit("/w/repo/b")),
                stop("", 3),
                prompt("", 5),
                done("", 6, edit("/w/repo/c")),
                done("", 7, edit("/w/repo/b")),
            ],
            Some(("/w/repo/c", true, 6)),
        ),
        (
            "the last turn's read that lands after the prompt moves nothing",
            vec![
                prompt("p1", 1),
                starts("p1", 2, read("/w/repo/b")),
                done("p1", 3, edit("/w/repo/a")),
                prompt("p2", 5),
                done("p1", 4, read("/w/repo/b")),
            ],
            Some(("/w/repo/a", false, 3)),
        ),
        (
            "a prompt that lands after its turn's first change keeps it",
            vec![
                prompt("", 1),
                stop("", 2),
                done("", 4, edit("/w/repo/a")),
                prompt("", 3),
            ],
            Some(("/w/repo/a", true, 4)),
        ),
    ]);
}

/// A subagent's own touches: a session with worker `W1`, in the worktree `W1_ROOT`, and the last touch of each.
#[test]
fn a_subagent_has_a_last_touch_of_its_own() {
    const W1: &str = "a7e2c4f6b8d0a1c3e";
    const W1_ROOT: &str = "/w/repo/.claude/worktrees/w1";
    let by = |agent: &str, line: String| with(&line, json!({ "agent_id": agent, "cwd": W1_ROOT }));
    let begun = || {
        vec![
            prompt("p1", 1),
            by(W1, line("SubagentStart", "p1", 2, json!({}))),
            done("p1", 3, read("/w/repo/own")),
        ]
    };
    let own = Some(("/w/repo/own", false, 3));
    let rows: Vec<(&str, Vec<String>, At, At)> = vec![
        ("its start", vec![], own, None),
        (
            "its read, relative to its folder",
            vec![by(W1, done("p1", 4, read("a")))],
            own,
            Some(("/w/repo/.claude/worktrees/w1/a", false, 4)),
        ),
        (
            "its change, which the session's next prompt leaves this run's",
            vec![
                by(W1, done("p1", 4, edit("a"))),
                prompt("p2", 5),
                by(W1, done("p2", 6, read("b"))),
            ],
            own,
            Some(("/w/repo/.claude/worktrees/w1/a", true, 4)),
        ),
        (
            "a change after the session's next prompt",
            vec![prompt("p2", 5), by(W1, done("p2", 6, edit("a")))],
            own,
            Some(("/w/repo/.claude/worktrees/w1/a", true, 6)),
        ),
        (
            "an internal fork's, which is no subagent",
            vec![by("af0f0f0f0f0f0f0f0", done("p1", 4, edit("a")))],
            own,
            None,
        ),
    ];
    for (name, lines, session, worker) in rows {
        let studio = Studio::replayed(begun().into_iter().chain(lines));
        assert_eq!(
            last_touch(&studio, None).1,
            session,
            "{name}: the session's"
        );
        assert_eq!(
            last_touch(&studio, Some(W1)).1,
            worker,
            "{name}: the worker's"
        );
    }
}

/// What happens to a session, in order: a line lands, the shell asks which files its turns changed, or it answers with
/// each file's changed lines.
enum Step {
    Line(String),
    Ask(u64),
    Answer(&'static [(&'static str, u64)]),
}

/// The studio after `steps`, on a session whose first turn started with the hook's tree of `ROOT`.
fn after(steps: Vec<Step>) -> Studio {
    let started = json!({ "studio_turn_start": { ROOT: "tree" } });
    let mut studio = Studio::replayed([with(&prompt("p1", 1), started)]);
    let mut asked: Vec<TurnDiff> = Vec::new();
    for step in steps {
        match step {
            Step::Line(line) => studio.replay(&line),
            Step::Ask(now) => {
                asked = studio.turn_diffs(now, 10);
                assert_eq!(asked.len(), 1, "asked at {now}");
            }
            Step::Answer(files) => {
                let changed = |(path, lines): &(&str, u64)| Numstat {
                    path: (*path).into(),
                    from: None,
                    added: Some(*lines),
                    removed: Some(0),
                };
                let diff = RootDiff {
                    root: ROOT.into(),
                    files: files.iter().map(changed).collect(),
                    moved: vec![],
                };
                studio.set_turn_files(&asked[0], Some(vec![diff]));
            }
        }
    }
    studio
}

/// Checks where each row's steps leave the session's own agent.
fn check_steps(rows: Vec<(&str, Vec<Step>, At)>) {
    for (name, steps, want) in rows {
        assert_eq!(last_touch(&after(steps), None).1, want, "{name}");
    }
}

/// The end, or with `PreToolUse` the start, of a command by the session's own agent.
fn command(name: &str, at: u64, text: &str) -> Step {
    let extra =
        json!({ "tool_name": "Bash", "tool_use_id": text, "tool_input": { "command": text } });
    Step::Line(line(name, "p1", at, extra))
}

/// A command that ended.
fn ran(at: u64, text: &str) -> Step {
    command("PostToolUse", at, text)
}

#[test]
fn a_file_a_command_changed_puts_its_agent_there_once_the_turns_diff_answers() {
    use Step::{Answer, Ask};
    let sed = "sed -i s/x/y/ src/a.rs src/b.rs src/c.rs";
    check_steps(vec![
        (
            "a command's file, at the command's end",
            vec![ran(2_000, sed), Ask(3_000), Answer(&[("src/a.rs", 1)])],
            Some(("/w/repo/src/a.rs", true, 2_000)),
        ),
        (
            "a command that still runs, at the ask",
            vec![
                command("PreToolUse", 2_000, sed),
                Ask(3_000),
                Answer(&[("src/a.rs", 1)]),
            ],
            Some(("/w/repo/src/a.rs", true, 3_000)),
        ),
        (
            "of several, the one with most changed lines",
            vec![
                ran(2_000, sed),
                Ask(3_000),
                Answer(&[("src/a.rs", 1), ("src/c.rs", 9), ("src/b.rs", 2)]),
            ],
            Some(("/w/repo/src/c.rs", true, 2_000)),
        ),
        (
            "of several with as many, the first by path",
            vec![
                ran(2_000, sed),
                Ask(3_000),
                Answer(&[("src/c.rs", 4), ("src/b.rs", 4)]),
            ],
            Some(("/w/repo/src/b.rs", true, 2_000)),
        ),
        (
            "a file no call names is nobody's",
            vec![
                ran(2_000, "npm run build"),
                Ask(3_000),
                Answer(&[("src/a.rs", 1)]),
            ],
            None,
        ),
    ]);
}

#[test]
fn a_turns_diff_moves_an_agent_only_for_what_a_command_newly_changed() {
    use Step::{Answer, Ask, Line};
    let sed = "sed -i s/x/y/ src/a.rs src/b.rs";
    let a = "/w/repo/src/a.rs";
    let edited = |at, file| Line(done("p1", at, edit(file)));
    check_steps(vec![
        (
            "a file an edit call named is the edit's",
            vec![
                edited(2_000, a),
                ran(3_000, sed),
                Ask(4_000),
                Answer(&[("src/a.rs", 9), ("src/b.rs", 1)]),
            ],
            Some(("/w/repo/src/b.rs", true, 3_000)),
        ),
        (
            "a file only a failed edit named is the command's",
            vec![
                Line(failed("p1", 2_000, edit(a), "No match.")),
                ran(3_000, sed),
                Ask(4_000),
                Answer(&[("src/a.rs", 9)]),
            ],
            Some((a, true, 3_000)),
        ),
        (
            "the same answer again moves nothing, whatever ran since",
            vec![
                ran(2_000, sed),
                Ask(3_000),
                Answer(&[("src/a.rs", 1)]),
                edited(4_000, "/w/repo/src/c.rs"),
                ran(7_000, "cargo test"),
                Ask(9_000),
                Answer(&[("src/a.rs", 1)]),
            ],
            Some(("/w/repo/src/c.rs", true, 4_000)),
        ),
        (
            "a file that differs from the answer before moves it, though another has more changed lines",
            vec![
                ran(2_000, sed),
                Ask(3_000),
                Answer(&[("src/a.rs", 9), ("src/b.rs", 1)]),
                ran(7_000, "sed -i 1d src/b.rs"),
                Ask(9_000),
                Answer(&[("src/a.rs", 9), ("src/b.rs", 2)]),
            ],
            Some(("/w/repo/src/b.rs", true, 7_000)),
        ),
    ]);
}

/// The answer says what differs, not when it changed: that is no later than the command.
#[test]
fn a_turns_diff_that_answers_late_leaves_an_agent_where_the_events_would() {
    use Step::{Answer, Ask, Line};
    let sed = "sed -i s/x/y/ src/a.rs src/b.rs";
    let a = "/w/repo/src/a.rs";
    let edited = |at, file| Line(done("p1", at, edit(file)));
    check_steps(vec![
        (
            "an edit after the command stands",
            vec![
                ran(2_000, sed),
                edited(3_000, "/w/repo/src/c.rs"),
                Ask(4_000),
                Answer(&[("src/a.rs", 1), ("src/c.rs", 1)]),
            ],
            Some(("/w/repo/src/c.rs", true, 3_000)),
        ),
        (
            "an edit that lands between the ask and its answer stands over a command that still runs",
            vec![
                command("PreToolUse", 2_000, sed),
                Ask(3_000),
                edited(4_000, "/w/repo/src/c.rs"),
                ran(5_000, sed),
                Answer(&[("src/a.rs", 1)]),
            ],
            Some(("/w/repo/src/c.rs", true, 4_000)),
        ),
        (
            "a read after the command does not",
            vec![
                ran(2_000, sed),
                Line(done("p1", 3_000, read("/w/repo/src/c.rs"))),
                Ask(4_000),
                Answer(&[("src/a.rs", 1)]),
            ],
            Some((a, true, 2_000)),
        ),
        (
            "a server left in the background changes nothing more",
            vec![
                ran(1_000, sed),
                Line(line(
                    "PostToolUse",
                    "p1",
                    2_000,
                    json!({ "tool_name": "Bash", "tool_use_id": "bg",
                    "tool_input": { "command": "npm run dev" }, "tool_response": { "backgroundTaskId": "b1" } }),
                )),
                edited(3_000, "/w/repo/src/c.rs"),
                Ask(4_000),
                Answer(&[("src/a.rs", 1)]),
            ],
            Some(("/w/repo/src/c.rs", true, 3_000)),
        ),
        (
            "an answer after the next prompt moves it, as a file this turn has not changed",
            vec![
                ran(2_000, sed),
                Ask(3_000),
                Line(prompt("p2", 4_000)),
                Answer(&[("src/a.rs", 1)]),
            ],
            Some((a, false, 2_000)),
        ),
    ]);
}

/// The recorded run's worker wrote hello.txt, then ran a command in its own worktree, here with the trees the hook
/// records there now and a file the command made. A restart takes the turn's final answer from its kept line.
#[test]
fn a_recorded_workers_command_puts_it_on_the_file_it_made_and_a_restart_keeps_it_there() {
    const WORKER: &str = "add0c7bbaced40ed0";
    let mut log = sample("subagent-run.jsonl", usize::MAX);
    let root: Value = serde_json::from_str(&log[4]).unwrap();
    let root = root["cwd"].as_str().unwrap();
    for (at, field) in [(4, "studio_turn_start"), (17, "studio_turn_end")] {
        log[at] = with(&log[at], json!({ field: { root: field } }));
    }
    let made = format!("{root}/made.txt");
    let want = Some((made.as_str(), true, 1_793_471_824_831));

    let mut studio = Studio::replayed(&log);
    let asks = studio.turn_diffs(1_793_471_900_000, 10);
    let stat = |path: &str, lines| Numstat {
        path: path.into(),
        from: None,
        added: Some(lines),
        removed: Some(0),
    };
    let diff = RootDiff {
        root: root.into(),
        files: vec![stat("hello.txt", 9), stat("made.txt", 1)],
        moved: vec![],
    };
    studio.set_turn_files(&asks[0], Some(vec![diff]));
    assert_eq!(last_touch(&studio, Some(WORKER)), ("claude", want));
    assert_eq!(last_touch(&studio, None), ("claude", None));

    let kept = studio.kept_turn_files(&asks[0]).expect("a final answer");
    let mut restarted = Studio::replayed(&log);
    restarted.restore_turn_files([kept]);
    assert_eq!(last_touch(&restarted, Some(WORKER)), ("claude", want));
}

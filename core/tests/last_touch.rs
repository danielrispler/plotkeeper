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
    does: &'static str,
    log: Vec<String>,
    /// The subagent that made the call, `None` for the session's own agent.
    who: Option<&'static str>,
    want: At<'static>,
}

const EXTERNAL: &str = "an external server's read_file: no sample, so its recorded read reshaped";
const SHELL: &str = "a command that reads: no sample, so a recorded one reshaped";

fn claude_calls() -> Vec<Row> {
    const REGROUP: &str = "/Users/danielrispler/work/Falinks/.claude/worktrees/agent-a2526f0d7353298ee/tests/regroup.rs";
    const TRACKER: &str = "/Users/danielrispler/work/Falinks/docs/agents/issue-tracker.md";
    vec![
        Row {
            does: "a subagent's Read",
            log: sample("checkpoint-day.jsonl", 91),
            who: Some("a2526f0d7353298ee"),
            want: Some((REGROUP, false, 1_793_363_851_435)),
        },
        Row {
            does: "a subagent's Edit",
            log: sample("checkpoint-day.jsonl", 98),
            who: Some("a2526f0d7353298ee"),
            want: Some((REGROUP, true, 1_793_363_861_123)),
        },
        Row {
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
            does: "Edit, not landed",
            log: sample("interrupt-by-esc.jsonl", 6),
            who: None,
            want: None,
        },
        Row {
            does: "Edit",
            log: sample("interrupt-by-esc.jsonl", 7),
            who: None,
            want: Some((TRACKER, true, 1_793_386_865_702)),
        },
        Row {
            does: SHELL,
            log: reshaped(
                sample("times.jsonl", 4),
                &[("cargo run --bin ci-checks", "cat src/parse.rs")],
            ),
            who: None,
            want: Some((
                "/Users/dev/work/demo/src/parse.rs",
                false,
                1_793_500_370_000,
            )),
        },
        Row {
            does: EXTERNAL,
            log: reshaped(
                sample("times.jsonl", 11),
                &[("\"Read\"", "\"mcp__filesystem__read_file\"")],
            ),
            who: None,
            want: None,
        },
    ]
}

/// A Codex `command` that printed `said`, as JSON text: `run.jsonl`'s first call reshaped, as Codex answers a failed command
/// with its output alone.
fn missing(command: &str, said: &str) -> Vec<String> {
    let said = format!(r#""tool_response":"{said}""#);
    let swaps = [
        ("cat hello.txt", command),
        (r#""tool_response":"hello\n""#, said.as_str()),
    ];
    reshaped(sample("codex/run.jsonl", 5), &swaps)
}

/// A Codex `command` that exited 1 and printed nothing.
fn exited_one(command: &str) -> Vec<String> {
    reshaped(
        missing(command, ""),
        &[(
            r#""hook_event_name":"PostToolUse""#,
            r#""exit_code":1,"hook_event_name":"PostToolUse""#,
        )],
    )
}

/// #1670: a failed command still read the files it surely printed.
fn codex_failures() -> Vec<Row> {
    vec![
        Row {
            does: "a failed command: its first read ran, and the search after it failed (#1670)",
            log: exited_one("sed -n 1,80p a.rs; rg missing"),
            who: None,
            want: Some(("/Users/me/work/hello/a.rs", false, 1_794_700_003_000)),
        },
        Row {
            does: "a failed command: its last file is only read when the one before it did not fail",
            log: exited_one("npm test; cat a.rs | head -5; cat b.rs && rg missing && cat c.rs"),
            who: None,
            want: Some(("/Users/me/work/hello/b.rs", false, 1_794_700_003_000)),
        },
        Row {
            does: "a failed command that is a read",
            log: exited_one("cat a.rs | head -5"),
            who: None,
            want: None,
        },
        Row {
            does: "a failed command whose read may never have run",
            log: exited_one("rg missing && cat a.rs; false && (true; cat b.rs); rg missing"),
            who: None,
            want: None,
        },
        Row {
            does: "a failed command that may have stopped before its read",
            log: exited_one("set -e; rg missing; cat a.rs; true"),
            who: None,
            want: None,
        },
    ]
}

fn codex_calls() -> Vec<Row> {
    vec![
        Row {
            does: "apply_patch",
            log: sample("codex/trial.jsonl", 11),
            who: None,
            want: Some(("/w/trial/calc.py", true, 1_795_514_966_806)),
        },
        Row {
            does: "two sed -n, one outside the checkout",
            log: sample("codex/trial.jsonl", 9),
            who: None,
            want: Some(("/w/trial/calc.py", false, 1_795_514_946_342)),
        },
        Row {
            does: "a cat of a file that is not there (#1588)",
            log: lines("codex/not-found.jsonl", &[2]),
            who: None,
            want: None,
        },
        Row {
            does: "a cat of two files, the second not there",
            log: lines("codex/not-found.jsonl", &[3]),
            who: None,
            want: Some(("/w/trial/hello.txt", false, 1_798_130_522_000)),
        },
        Row {
            does: "the same cat, with the exit code the hook adds (#1670)",
            log: reshaped(
                lines("codex/not-found.jsonl", &[3]),
                &[(r#""tool_use_id""#, r#""exit_code":1,"tool_use_id""#)],
            ),
            who: None,
            want: None,
        },
        Row {
            does: "sed -n and head of files that are not there, after a read",
            log: lines("codex/not-found.jsonl", &[1, 4]),
            who: None,
            want: Some(("/w/trial/hello.txt", false, 1_798_130_520_000)),
        },
        Row {
            does: "GNU's words for a file that is not there, in two readers",
            log: missing(
                "head 'a b.txt'; sed -n 1,9p gone.txt",
                r"head: cannot open 'a b.txt' for reading: No such file or directory\nsed: can't read gone.txt: No such file or directory",
            ),
            who: None,
            want: None,
        },
        Row {
            does: "less, which does not say its name, and a cat after a file with no last newline",
            log: missing(
                "less gone.txt; cat a.yml none.txt",
                r"gone.txt: No such file or directory\nkey: 1cat: none.txt: No such file or directory",
            ),
            who: None,
            want: Some(("/Users/me/work/hello/a.yml", false, 1_794_700_003_000)),
        },
        Row {
            does: "less alone of a file that is not there",
            log: missing("less gone.txt", "gone.txt: No such file or directory"),
            who: None,
            want: None,
        },
        Row {
            does: "a cat of a file whose text names another that is not there",
            log: missing("cat hello.txt", "cat: gone.txt: No such file or directory"),
            who: None,
            want: Some(("/Users/me/work/hello/hello.txt", false, 1_794_700_003_000)),
        },
        Row {
            does: "sed -n of files outside the checkout alone",
            log: sample("codex/trial.jsonl", 7),
            who: None,
            want: None,
        },
        Row {
            does: "an external server's read_file",
            log: lines("codex/run.jsonl", &[4, 8, 11, 12]),
            who: None,
            want: None,
        },
    ]
}

fn cursor_calls() -> Vec<Row> {
    vec![
        Row {
            does: "Read",
            log: sample("cursor/trial.jsonl", 3),
            who: None,
            want: Some(("/w/trial/calc.py", false, 1_795_512_654_381)),
        },
        Row {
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
            does: "Write",
            log: sample("cursor/trial.jsonl", 7),
            who: None,
            want: Some(("/w/trial/calc.py", true, 1_795_512_664_811)),
        },
        Row {
            does: SHELL,
            log: reshaped(
                lines("cursor/trial.jsonl", &[2, 5]),
                &[("\"python3 calc.py\"", "\"cat calc.py\"")],
            ),
            who: None,
            want: Some(("/w/trial/calc.py", false, 1_795_512_662_313)),
        },
        Row {
            does: "a command in the folder its call names, which no sample fills: a recorded one reshaped",
            log: reshaped(
                lines("cursor/trial.jsonl", &[2, 5]),
                &[(
                    r#""python3 calc.py","cwd":"""#,
                    r#""cat calc.py","cwd":"/w/trial/src""#,
                )],
            ),
            who: None,
            want: Some(("/w/trial/src/calc.py", false, 1_795_512_662_313)),
        },
        Row {
            does: "an external server's read_file",
            log: lines("cursor/run.jsonl", &[3, 6, 9]),
            who: None,
            want: None,
        },
    ]
}

fn agy_calls() -> Vec<Row> {
    vec![
        Row {
            does: "read_file",
            log: sample("agy/needs-you.jsonl", 6),
            who: None,
            want: Some(("/Users/me/work/ask/a.txt", false, 1_795_949_144_329)),
        },
        Row {
            does: "edit_file",
            log: sample("agy/needs-you.jsonl", 10),
            who: None,
            want: Some(("/Users/me/work/ask/a.txt", true, 1_795_949_148_051)),
        },
        Row {
            does: SHELL,
            log: reshaped(
                lines("agy/trees/run.jsonl", &[14, 16, 17, 20]),
                &[("sleep 8; echo done", "cat a.txt")],
            ),
            who: None,
            want: Some(("/Users/me/work/agy/a.txt", false, 1_795_947_441_053)),
        },
        Row {
            does: "an external server's read_file: no sample, so its recorded read reshaped, its name a guess",
            log: reshaped(
                sample("agy/needs-you.jsonl", 6),
                &[("\"read_file\"", "\"mcp_filesystem_read_file\"")],
            ),
            who: None,
            want: None,
        },
    ]
}

fn qwen_calls() -> Vec<Row> {
    vec![
        Row {
            does: "read_file",
            log: sample("qwen/trial.jsonl", 5),
            who: None,
            want: Some(("/w/trial/calc.py", false, 1_795_948_588_664)),
        },
        Row {
            does: "edit",
            log: sample("qwen/trial.jsonl", 7),
            who: None,
            want: Some(("/w/trial/calc.py", true, 1_795_948_590_424)),
        },
        Row {
            does: "cat",
            log: sample("qwen/run.jsonl", 5),
            who: None,
            want: Some(("/Users/me/work/hello/hello.txt", false, 1_794_700_003_000)),
        },
        Row {
            does: EXTERNAL,
            log: reshaped(
                sample("qwen/trial.jsonl", 5),
                &[("\"read_file\"", "\"mcp__filesystem__read_file\"")],
            ),
            who: None,
            want: None,
        },
    ]
}

fn opencode_calls() -> Vec<Row> {
    vec![
        Row {
            does: "read",
            log: sample("opencode/asks.jsonl", 3),
            who: None,
            want: Some(("/Users/me/work/asks/hello.txt", false, 1_795_734_460_805)),
        },
        Row {
            does: "write",
            log: sample("opencode/asks.jsonl", 6),
            who: None,
            want: Some(("/Users/me/work/asks/hello.txt", true, 1_795_734_463_375)),
        },
        Row {
            does: "cat",
            log: lines("opencode/asks.jsonl", &[1, 7, 9]),
            who: None,
            want: Some(("/Users/me/work/asks/hello.txt", false, 1_795_734_465_207)),
        },
        Row {
            does: EXTERNAL,
            log: reshaped(
                sample("opencode/asks.jsonl", 3),
                &[("\"read\"", "\"filesystem_read_file\"")],
            ),
            who: None,
            want: None,
        },
    ]
}

fn copilot_calls() -> Vec<Row> {
    vec![
        Row {
            does: "view",
            log: sample("copilot/trial.jsonl", 8),
            who: None,
            want: Some(("/Users/me/work/edits/a.txt", false, 1_795_945_890_449)),
        },
        Row {
            does: "Read, in a snake_case payload",
            log: lines("copilot/run.jsonl", &[4, 7, 9, 11]),
            who: None,
            want: Some(("/Users/me/work/other/README.md", false, 1_794_700_006_500)),
        },
        Row {
            does: "read_file by VS Code's agent: no sample, so its recorded edit reshaped",
            log: reshaped(
                sample("copilot/vscode.jsonl", 3),
                &[("insert_edit_into_file", "read_file")],
            ),
            who: None,
            want: Some(("/Users/me/work/vscode/hello.txt", false, 3)),
        },
        Row {
            does: "apply_patch",
            log: sample("copilot/trial.jsonl", 10),
            who: None,
            want: Some(("/Users/me/work/edits/a.txt", true, 1_795_945_892_304)),
        },
        Row {
            does: "insert_edit_into_file by VS Code's agent",
            log: sample("copilot/vscode.jsonl", 3),
            who: None,
            want: Some(("/Users/me/work/vscode/hello.txt", true, 3)),
        },
        Row {
            does: "cat",
            log: sample("copilot/trial.jsonl", 5),
            who: None,
            want: Some(("/Users/me/work/edits/b.txt", false, 1_795_945_885_830)),
        },
        Row {
            does: EXTERNAL,
            log: reshaped(
                lines("copilot/trial.jsonl", &[1, 2, 7, 8]),
                &[("\"view\"", "\"filesystem-read_file\"")],
            ),
            who: None,
            want: None,
        },
    ]
}

fn cline_calls() -> Vec<Row> {
    vec![
        Row {
            does: "read_files, the last of its two",
            log: lines("cline/batch.jsonl", &[1, 10, 12]),
            who: None,
            want: Some(("/Users/me/work/edits/b.txt", false, 1_795_944_540_816)),
        },
        Row {
            does: "editor",
            log: sample("cline/run.jsonl", 6),
            who: None,
            want: Some(("/Users/me/work/hello/hello.txt", true, 1_795_785_554_530)),
        },
        Row {
            does: "cd and cat, in a call whose other command failed",
            log: lines("cline/run.jsonl", &[1, 5, 7]),
            who: None,
            want: None,
        },
        Row {
            does: "a command that reads: no sample of one that succeeded, so the failed one reshaped",
            log: reshaped(
                lines("cline/run.jsonl", &[1, 5, 7]),
                &[
                    ("\"error\":\"Command exited with code 1\"", "\"error\":null"),
                    ("\"success\":false", "\"success\":true"),
                ],
            ),
            who: None,
            want: Some(("/Users/me/work/hello/hello.txt", false, 1_795_785_554_540)),
        },
        Row {
            does: EXTERNAL,
            log: reshaped(
                lines("cline/batch.jsonl", &[1, 10, 12]),
                &[("\"read_files\"", "\"filesystem__read_files\"")],
            ),
            who: None,
            want: None,
        },
    ]
}

/// Each agent's calls in the shape it records them: its reads, its edits, its reads through the shell, and those that touch
/// nothing.
#[test]
fn a_call_that_reads_or_edits_a_file_puts_its_agent_there() {
    for (agent, rows) in [
        ("claude", claude_calls()),
        ("codex", codex_calls()),
        ("codex", codex_failures()),
        ("cursor", cursor_calls()),
        ("agy", agy_calls()),
        ("qwen", qwen_calls()),
        ("opencode", opencode_calls()),
        ("copilot", copilot_calls()),
        ("cline", cline_calls()),
    ] {
        for Row {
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

/// A file no part of the repository's map can own moves nobody, so it neither takes an agent off its file nor holds it.
#[test]
fn a_file_outside_the_repository_touches_nothing() {
    let from = |cwd: &str, line: String| with(&line, json!({ "cwd": cwd }));
    check(vec![
        (
            "a change outside it does not hold the turn's reads",
            vec![
                prompt("p1", 1),
                done("p1", 2, edit("/tmp/notes.md")),
                done("p1", 3, read("/w/repo/a")),
            ],
            Some(("/w/repo/a", false, 3)),
        ),
        (
            "nor does it take the place of a change",
            vec![
                prompt("p1", 1),
                done("p1", 2, edit("/w/repo/a")),
                done("p1", 3, edit("/w/repository/b")),
            ],
            Some(("/w/repo/a", true, 2)),
        ),
        (
            "a read outside it leaves the agent where it was",
            vec![
                prompt("p1", 1),
                done("p1", 2, read("/w/repo/a")),
                done("p1", 3, read("/w/home/SKILL.md")),
            ],
            Some(("/w/repo/a", false, 2)),
        ),
        (
            "a worktree of it is inside, from another one",
            vec![
                prompt("p1", 1),
                from(TREE, done("p1", 2, edit("/w/repo/.claude/worktrees/t2/a"))),
            ],
            Some(("/w/repo/.claude/worktrees/t2/a", true, 2)),
        ),
        (
            "so is the session's project after a cd out of it",
            vec![
                prompt("p1", 1),
                from("/w/lib", done("p1", 2, edit("/w/repo/a"))),
            ],
            Some(("/w/repo/a", true, 2)),
        ),
        (
            "and the call's own folder, as for a worktree beside the repository",
            vec![prompt("p1", 1), from("/w/beside", done("p1", 2, edit("a")))],
            Some(("/w/beside/a", true, 2)),
        ),
        (
            "a relative path of a call that names no folder is taken as recorded",
            vec![prompt("p1", 1), from("", done("p1", 2, read("src/a")))],
            Some(("src/a", false, 2)),
        ),
    ]);
    // A subagent beside the repository, whose session has gone to a third folder.
    let root = |folder: &str| match folder {
        "/tmp/link" => Some("/private/tmp/link".into()),
        _ => (folder.starts_with("/w/beside")).then(|| "/w/beside".into()),
    };
    let beside = "/w/beside/src";
    for (does, cwd, file, want) in [
        ("its repository's", beside, "/w/beside/a", true),
        ("its folder's, a symlink", "/tmp/link", "/tmp/link/a", true),
        ("its session's folder's", beside, "/w/lib/a", true),
        ("nobody's", beside, "/w/b", false),
    ] {
        let worker = |line: String| with(&line, json!({ "agent_id": W1, "cwd": cwd }));
        let mut studio = Studio::with_roots(root);
        for line in [
            prompt("p1", 1),
            worker(line("SubagentStart", "p1", 2, json!({}))),
            from("/w/lib", done("p1", 3, read("/w/lib/own"))),
            worker(done("p1", 4, edit(file))),
        ] {
            studio.replay(&line);
        }
        let want = want.then_some((file, true, 4));
        assert_eq!(last_touch(&studio, Some(W1)).1, want, "{does}");
    }
    // A command's change in another repository that the turn touched.
    let started = json!({ "studio_turn_start": { ROOT: "tree", "/w/lib": "tree" } });
    let sed = json!({ "tool_name": "Bash", "tool_use_id": "c",
        "tool_input": { "command": "sed -i s/x/y/ /w/lib/src/b.rs" } });
    let mut studio = Studio::replayed([
        with(&prompt("p1", 1), started),
        done("p1", 2, read("/w/repo/a")),
        line("PostToolUse", "p1", 3, sed),
    ]);
    let ask = studio.turn_diffs(4, 10).remove(0);
    let root = "/w/lib".into();
    let diff = RootDiff {
        root,
        ..numstat(&[("src/b.rs", 9)])
    };
    studio.set_turn_files(&ask, Some(vec![diff]));
    assert_eq!(last_touch(&studio, None).1, Some(("/w/repo/a", false, 2)));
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
        (
            "a command that failed touches nothing",
            vec![
                prompt("p1", 1),
                line(
                    "PostToolUseFailure",
                    "p1",
                    2,
                    json!({
                        "tool_name": "Bash",
                        "tool_use_id": "c",
                        "tool_input": { "command": "cat a b" },
                        "error": "Exit code 1\ncat: b: No such file or directory",
                    }),
                ),
            ],
            None,
        ),
    ]);
}

/// The studio after a command that succeeded in folder `cwd`: `/w/repo` is a repository with worktrees under it, and
/// `/tmp/link` a symlink to another.
fn after_command(cwd: &str, text: &str) -> Studio {
    let root = |folder: &str| match folder {
        TREE => Some(TREE.into()),
        "/tmp/link" => Some("/private/tmp/link".into()),
        _ => folder.starts_with(ROOT).then(|| ROOT.into()),
    };
    let extra =
        json!({ "tool_name": "Bash", "tool_use_id": "c", "tool_input": { "command": text } });
    let mut studio = Studio::with_roots(root);
    studio.replay(&common::event(SESSION, "PostToolUse", cwd, 2, extra));
    studio
}

const TREE: &str = "/w/repo/.claude/worktrees/t1";

#[test]
fn a_command_puts_its_agent_on_the_last_file_it_reads() {
    const A: Option<&str> = Some("/w/repo/a");
    for (cwd, text, want) in [
        // The spec's own.
        (ROOT, "cat a", A),
        (ROOT, "sed -n '1,200p' a", A),
        (ROOT, "nl -ba a | sed -n '1,40p'", A),
        (ROOT, "cd x && cat a", Some("/w/repo/x/a")),
        (ROOT, "cat a && cat /w/home/SKILL.md", A),
        (ROOT, "cat /w/home/SKILL.md; cat a", A),
        (ROOT, "cat a && cat b", Some("/w/repo/b")),
        (ROOT, "rg foo src", None),
        (ROOT, "cat > a", None),
        (ROOT, "sed -i s/x/y/ a", None),
        (r"C:\repo", "Get-Content -Raw a", Some("C:/repo/a")),
        (
            r"C:\repo",
            r"Get-Content -Raw C:\repo\src\a",
            Some("C:/repo/src/a"),
        ),
        (ROOT, "cat 'my notes/a'", Some("/w/repo/my notes/a")),
        // Flags, and their values.
        (ROOT, "cat -A a", A),
        (ROOT, "head -n 20 a", A),
        (ROOT, "head a -n 20", A),
        (ROOT, "tail -5 a", A),
        (ROOT, "tail +5 a", A),
        (ROOT, "nl -b a a", A),
        (ROOT, "sed -ne 1,5p a", A),
        (ROOT, "sed -n -e 1p a", A),
        (ROOT, "bat --line-range 1:9 a", A),
        (ROOT, "less +G -- a", A),
        (ROOT, "/usr/bin/cat a", A),
        (ROOT, "env X=1 cat a", A),
        (ROOT, "sed 1d a", None),
        (ROOT, "sed -n -i 1p a", None),
        (ROOT, "sed -n 1,5p", None),
        (ROOT, "head -n 20", None),
        (ROOT, "cat", None),
        // What a statement writes, and what it only quotes.
        (ROOT, "cat a 2>/dev/null", A),
        (ROOT, "cat a 2>&1 | grep x", A),
        (ROOT, "cat a > b", None),
        (ROOT, "cat a>b", None),
        (ROOT, "cat > b <<EOF\ncat a\nEOF", None),
        (ROOT, "cat a; echo 'cat b'", A),
        // What the text does not tell.
        (ROOT, "cat $F", None),
        (ROOT, r#"cat "$D/a""#, None),
        (ROOT, "cat $(ls)", None),
        (ROOT, "cat x/*", None),
        (ROOT, "cat ~/a", None),
        (ROOT, "cd ~ && cat a", None),
        (ROOT, "cd - && cat a", None),
        (ROOT, "cat a; cat $F", A),
        (ROOT, "cat '$F'", Some("/w/repo/$F")),
        // Folders.
        (ROOT, "cat ./x/../a", A),
        (ROOT, "cat ../../../../a", None),
        (ROOT, "cat .", None),
        (ROOT, "cd x\ncat ../a", A),
        (ROOT, "(cd x && cat b); cat a", A),
        (ROOT, "(cd x && ls) && (cd y && cat a)", Some("/w/repo/y/a")),
        ("/w/repo/x", "cat ../a", A),
        (
            TREE,
            "cat /w/repo/.claude/worktrees/t2/a",
            Some("/w/repo/.claude/worktrees/t2/a"),
        ),
        ("/tmp/link", "cat a", Some("/tmp/link/a")),
        ("", "cat /w/repo/a", None),
        // Odd text.
        (ROOT, "cat 'a", A),
        (ROOT, r#"cat """#, None),
        (ROOT, r"cat my\ notes/a", Some("/w/repo/my notes/a")),
        (ROOT, "cat ñ/日本.md", Some("/w/repo/ñ/日本.md")),
        (ROOT, "cat a &&", A),
        (ROOT, ";; && ||", None),
        // Windows: PowerShell, then Git Bash.
        (
            r"C:\repo",
            r"(Get-Content -Path 'src\a').Count",
            Some("C:/repo/src/a"),
        ),
        (
            r"C:\repo",
            "Get-Content a -TotalCount 20 | Select-String x",
            Some("C:/repo/a"),
        ),
        (r"C:\repo", "get-content -Tail 5 a", Some("C:/repo/a")),
        (r"C:\repo", "Get-Content $env:X", None),
        (r"C:\repo", r"Get-Content D:\a", None),
        (
            r"C:\repo",
            r#"cat "C:\repo\my notes\a""#,
            Some("C:/repo/my notes/a"),
        ),
        (r"C:\repo", "cat /c/repo/a", Some("C:/repo/a")),
        (
            r"C:\repo",
            r"cd src && cat my\ notes/a",
            Some("C:/repo/src/my notes/a"),
        ),
    ] {
        let studio = after_command(cwd, text);
        let want = want.map(|path| (path, false, 2));
        assert_eq!(last_touch(&studio, None).1, want, "{text:?} in {cwd}");
    }
}

/// A command is whatever an agent wrote: cut short anywhere, or very long, it is read all the same.
#[test]
fn a_command_of_any_text_is_read() {
    let odd = r#"cat 'é"' "日"本$(x '`)" <<-'E' && cd "../..";sed -n -e '' -- \ñ 2>&1 >|b|Get-Content -Path "C:\é" -Tail"#;
    for (at, _) in odd.char_indices() {
        for cwd in [ROOT, r"C:\repo", "/"] {
            after_command(cwd, &odd[..at]);
            after_command(cwd, &odd[at..]);
        }
    }
    let long = format!("{}cat a", "cd x && cat 'b' ../é; ".repeat(20_000));
    after_command(ROOT, &long);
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
            "nor over what this turn read, though it lands after it",
            vec![
                prompt("", 1),
                starts("", 2, edit("/w/repo/b")),
                stop("", 3),
                prompt("", 5),
                done("", 6, read("/w/repo/c")),
                done("", 7, edit("/w/repo/b")),
            ],
            Some(("/w/repo/c", false, 6)),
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

/// What happens to a session, in order: a line lands; the shell asks which files its turns changed; it answers with each
/// file's changed lines, or git fails; or plotkeeper restarts, with the log and the kept final answers.
enum Step {
    Line(String),
    Ask(u64),
    Answer(&'static [(&'static str, u64)]),
    Fail,
    Restart,
}

/// What git says of `ROOT`: each file with its changed lines, a renamed one as `old => new`.
fn numstat(files: &[(&str, u64)]) -> RootDiff {
    let changed = |(path, lines): &(&str, u64)| {
        let renamed = path.split_once(" => ");
        Numstat {
            path: renamed.map_or(*path, |(_, new)| new).into(),
            from: renamed.map(|(old, _)| old.into()),
            added: Some(*lines),
            removed: Some(0),
            not_kept: false,
        }
    };
    RootDiff {
        root: ROOT.into(),
        files: files.iter().map(changed).collect(),
        moved: vec![],
    }
}

/// The studio after `steps`, on a session whose first turn started with the hook's tree of `ROOT`.
fn after(steps: Vec<Step>) -> Studio {
    let started = json!({ "studio_turn_start": { ROOT: "tree" } });
    let mut log = vec![with(&prompt("p1", 1), started)];
    let mut studio = Studio::replayed(&log);
    let mut asked: Vec<TurnDiff> = Vec::new();
    let mut kept = Vec::new();
    for step in steps {
        match step {
            Step::Line(line) => {
                studio.replay(&line);
                log.push(line);
            }
            Step::Fail => drop(studio.set_turn_files(&asked[0], None)),
            Step::Restart => {
                studio = Studio::replayed(&log);
                studio.restore_turn_files(kept.clone());
            }
            Step::Ask(now) => {
                asked = studio.turn_diffs(now, 10);
                assert_eq!(asked.len(), 1, "asked at {now}");
            }
            Step::Answer(files) => {
                studio.set_turn_files(&asked[0], Some(vec![numstat(files)]));
                kept.extend(studio.kept_turn_files(&asked[0]));
            }
        }
    }
    studio
}

/// Checks where each row's steps leave the session's own agent.
fn check_steps(rows: Vec<(&str, Vec<Step>, At)>) {
    for (name, steps, want) in rows {
        let studio = after(steps);
        assert_eq!(last_touch(&studio, None).1, want, "{name}");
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

/// The end of the session's first turn, with the hook's tree of `ROOT`.
fn stopped(at: u64) -> Step {
    let ended = json!({ "studio_turn_end": { ROOT: "end" } });
    Step::Line(with(&stop("p1", at), ended))
}

/// The answer says what differs, not when it changed: the last command that names a file does, whatever ran after it.
#[test]
fn a_file_of_a_diff_is_as_old_as_the_last_command_that_names_it() {
    use Step::{Answer, Ask, Fail, Line};
    let sed = "sed -i s/x/y/ src/a.rs";
    let c = "/w/repo/src/c.rs";
    let edited = |at, file| Line(done("p1", at, edit(file)));
    let on_c = |at| Some((c, true, at));
    check_steps(vec![
        (
            "a first answer after a later edit and with a later command running",
            vec![
                ran(2_000, sed),
                edited(3_000, c),
                command("PreToolUse", 3_500, "cargo test"),
                Ask(4_000),
                Answer(&[("src/a.rs", 9), ("src/c.rs", 1)]),
            ],
            on_c(3_000),
        ),
        (
            "an answer after git failed to give one twice",
            vec![
                ran(2_000, sed),
                Ask(3_000),
                Answer(&[("src/a.rs", 9)]),
                ran(6_000, "sed -i 1d src/b.rs"),
                Ask(8_000),
                Fail,
                edited(8_500, c),
                ran(9_000, "cat src/a.rs"),
                Ask(13_000),
                Fail,
                ran(14_000, "ls"),
                Ask(18_000),
                Answer(&[("src/a.rs", 9), ("src/b.rs", 1), ("src/c.rs", 1)]),
            ],
            on_c(8_500),
        ),
        (
            "a command that names it again after the shell looked",
            vec![
                ran(2_000, sed),
                Ask(3_000),
                ran(3_500, "sed -i 1d src/a.rs"),
                Answer(&[("src/a.rs", 9)]),
            ],
            Some(("/w/repo/src/a.rs", true, 2_000)),
        ),
        (
            "a command with no end, in a turn that ended before the shell looked",
            vec![
                command("PreToolUse", 2_000, sed),
                stopped(5_000),
                Ask(9_000),
                Answer(&[("src/a.rs", 9)]),
            ],
            Some(("/w/repo/src/a.rs", true, 5_000)),
        ),
        (
            "a server left in the background, which names it",
            vec![
                Line(line(
                    "PostToolUse",
                    "p1",
                    2_000,
                    json!({ "tool_name": "Bash", "tool_use_id": "bg",
                    "tool_input": { "command": "node src/a.rs" }, "tool_response": { "backgroundTaskId": "b1" } }),
                )),
                edited(3_000, c),
                Ask(4_000),
                Answer(&[("src/a.rs", 9), ("src/c.rs", 1)]),
            ],
            on_c(3_000),
        ),
        (
            "a file it renamed, by its old name",
            vec![
                ran(2_000, "git mv src/a.rs $NEW"),
                edited(3_000, c),
                ran(3_500, "cargo test"),
                Ask(4_000),
                Answer(&[("src/a.rs => src/z.rs", 9), ("src/c.rs", 1)]),
            ],
            on_c(3_000),
        ),
    ]);
}

/// A restart takes a turn's kept answer whole, with no answer before it.
#[test]
fn a_restart_leaves_an_agent_on_the_file_it_last_changed() {
    use Step::{Answer, Ask, Line, Restart};
    let sed = "sed -i s/x/y/ src/a.rs";
    let c = "/w/repo/src/c.rs";
    check_steps(vec![
        (
            "after a later edit and a later command",
            vec![
                ran(2_000, sed),
                Ask(3_000),
                Answer(&[("src/a.rs", 9)]),
                Line(done("p1", 9_000, edit(c))),
                ran(20_000, "cargo test"),
                stopped(21_000),
                Ask(22_000),
                Answer(&[("src/a.rs", 9), ("src/c.rs", 1)]),
                Restart,
            ],
            Some((c, true, 9_000)),
        ),
        (
            "after two commands that each changed a file",
            vec![
                ran(2_000, sed),
                Ask(3_000),
                Answer(&[("src/a.rs", 9)]),
                ran(7_000, "sed -i 1d src/b.rs"),
                stopped(8_000),
                Ask(9_000),
                Answer(&[("src/a.rs", 9), ("src/b.rs", 1)]),
                Restart,
            ],
            Some(("/w/repo/src/b.rs", true, 7_000)),
        ),
    ]);
}

/// A Codex patch of two files leaves its agent on the first, and Codex reads its files by command, which names the second.
#[test]
fn the_second_file_of_a_codex_patch_does_not_stand_over_a_later_patch() {
    let line = |name: &str, at: u64, extra: Value| {
        let base = common::base(SESSION, name, ROOT, at);
        let base = common::with(base, json!({ "studio_agent": "codex", "turn_id": "t1" }));
        common::with(serde_json::from_str(&base).unwrap(), extra)
    };
    let call = |name: &str, at: u64, tool: &str, text: &str| {
        let input = json!({ "command": text });
        line(
            name,
            at,
            json!({ "tool_name": tool, "tool_use_id": text, "tool_input": input }),
        )
    };
    let patch = |files: &[&str]| {
        let files = files
            .iter()
            .map(|f| format!("*** Update File: {f}\n@@\n-x\n+y\n"));
        format!(
            "*** Begin Patch\n{}*** End Patch",
            files.collect::<String>()
        )
    };
    let started = json!({ "prompt": "Go.", "studio_turn_start": { ROOT: "tree" } });
    let mut studio = Studio::replayed([
        line("UserPromptSubmit", 1, started),
        call("PostToolUse", 1_000, "Bash", "sed -n 1,200p src/b.rs"),
        call(
            "PostToolUse",
            2_000,
            "apply_patch",
            &patch(&["src/a.rs", "src/b.rs"]),
        ),
        call("PostToolUse", 3_000, "apply_patch", &patch(&["src/c.rs"])),
        call("PreToolUse", 3_500, "Bash", "cargo test"),
    ]);
    let ask = studio.turn_diffs(4_000, 10).remove(0);
    studio.set_turn_files(
        &ask,
        Some(vec![numstat(&[
            ("src/a.rs", 1),
            ("src/b.rs", 1),
            ("src/c.rs", 1),
        ])]),
    );
    assert_eq!(
        last_touch(&studio, None),
        ("codex", Some(("/w/repo/src/c.rs", true, 3_000)))
    );
}

/// Checks each row's steps against where they leave subagent `who`, or with none the session's own agent.
fn check_agents(rows: Vec<(&str, Vec<Step>, Option<&str>, At)>) {
    for (name, steps, who, want) in rows {
        let studio = after(steps);
        assert_eq!(last_touch(&studio, who).1, want, "{name}");
    }
}

const W1: &str = "a7e2c4f6b8d0a1c3e";
const W2: &str = "b7e2c4f6b8d0a1c3e";

/// `step`'s line as subagent `agent`'s.
fn by(agent: &str, step: Step) -> Step {
    match step {
        Step::Line(line) => Step::Line(with(&line, json!({ "agent_id": agent }))),
        _ => panic!("only a line has an agent"),
    }
}

/// Every command that names a file is a candidate for its change, `cat` too, so an edit call that names it, whoever's,
/// says who changed it: an agent that only read it stays a reader.
#[test]
fn a_file_an_edit_call_named_is_no_commands_change() {
    use Step::{Answer, Ask, Line};
    const OTHER: &str = "6b1c7e30-9d2a-4f8b-8c63-1e0a7d4b9f53";
    let a = "/w/repo/src/a.rs";
    let cat = |at| ran(at, "cat src/a.rs");
    let edited = |at| Line(done("p1", at, edit(a)));
    let others = |line: String| Line(with(&line, json!({ "session_id": OTHER })));
    const FILES: &[(&str, u64)] = &[("src/a.rs", 9)];
    check_agents(vec![
        (
            "its subagent's",
            vec![cat(2_000), by(W1, edited(3_000)), Ask(4_000), Answer(FILES)],
            None,
            Some((a, false, 2_000)),
        ),
        (
            "its session's",
            vec![by(W1, cat(2_000)), edited(3_000), Ask(4_000), Answer(FILES)],
            Some(W1),
            Some((a, false, 2_000)),
        ),
        (
            "another session's",
            vec![
                others(prompt("q1", 1)),
                cat(2_000),
                others(done("q1", 3_000, edit(a))),
                ran(3_500, "ls"),
                Ask(4_000),
                Answer(FILES),
            ],
            None,
            Some((a, false, 2_000)),
        ),
        (
            "another session's before the turn",
            vec![
                others(prompt("q1", 0)),
                others(done("q1", 0, edit(a))),
                ran(2_000, "sed -i s/x/y/ src/a.rs"),
                Ask(4_000),
                Answer(FILES),
            ],
            None,
            Some((a, true, 2_000)),
        ),
    ]);
}

#[test]
fn a_subagents_command_puts_it_alone_on_the_file_it_changed() {
    use Step::{Answer, Ask, Line};
    let sed = || ran(3_000, "sed -i s/x/y/ src/a.rs");
    let spawned = |agent: &str| {
        let input = json!({ "description": "fix it", "prompt": "Fix." });
        let call = json!({ "tool_name": "Agent", "tool_use_id": agent, "tool_input": input,
            "tool_response": { "agentId": agent, "status": "async_launched" } });
        Line(line("PostToolUse", "p1", 2_000, call))
    };
    const FILES: &[(&str, u64)] = &[("src/a.rs", 9)];
    check_agents(vec![
        (
            "in its run, which its session's next prompt does not end",
            vec![
                by(W1, sed()),
                Line(prompt("p2", 5_000)),
                Ask(6_000),
                Answer(FILES),
            ],
            Some(W1),
            Some(("/w/repo/src/a.rs", true, 3_000)),
        ),
        (
            "but not one of two with one name, which the answer cannot tell apart",
            vec![
                spawned(W1),
                spawned(W2),
                by(W1, sed()),
                Ask(6_000),
                Answer(FILES),
            ],
            Some(W1),
            None,
        ),
    ]);
}

/// What an answer leaves an agent on when more happens around it.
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
        (
            "an answer about the last turn does not move it off what this turn read",
            vec![
                Line(with(
                    &line("SubagentStart", "p1", 1_000, json!({})),
                    json!({ "agent_id": W1 }),
                )),
                command("PreToolUse", 2_000, sed),
                Line(prompt("p2", 5_000)),
                Line(done("p2", 6_000, read("/w/repo/src/c.rs"))),
                Ask(8_000),
                Answer(&[("src/a.rs", 1)]),
            ],
            Some(("/w/repo/src/c.rs", false, 6_000)),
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
        not_kept: false,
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

//! The Qwen Code adapter (#360; spec #320, Harnesses): Qwen Code's hook payloads replayed into
//! sessions, turns and tools.
//!
//! `fixtures/qwen/run.jsonl` is built from Qwen Code's hook docs
//! (https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/, read 2026-11-23), not from a
//! real run: the common fields (`session_id`, `transcript_path`, `cwd`, `hook_event_name`,
//! `timestamp`, `permission_mode`, `prompt_id`), each event's own fields and the runtime tool ids
//! (`run_shell_command`, `write_file`, `edit`) are the docs'; the ids, the `tool_response` values, the
//! model name and the transcript path are made up, since the docs give no example of them. Two
//! sessions run at once.

use crate::common;
use serde_json::{Value, json};
use studio_core::{Outcome, QWEN_CAPABILITIES, State, Studio};

const RUN: &str = include_str!("fixtures/qwen/run.jsonl");
const TRIAL: &str = include_str!("fixtures/qwen/trial.jsonl");
const FIRST: &str = "5c0e1f7a-2b3d-4e8f-9a10-b2c3d4e5f601";
const SECOND: &str = "9d8c7b6a-5f4e-4d3c-8b2a-1f0e9d8c7b02";

fn fixture() -> Vec<&'static str> {
    RUN.lines().collect()
}

/// The tool and turn of each call of session `id`, in order.
fn calls(studio: &Studio, id: &str) -> Vec<(String, String, Option<usize>)> {
    let session = studio.session(id).unwrap();
    let rows = session.ledger.rows().iter();
    rows.map(|r| (r.call.clone(), r.tool.clone(), r.turn))
        .collect()
}

#[test]
fn the_documented_run_replays_into_its_sessions_turns_and_tools() {
    let studio = Studio::replayed(fixture());

    let first = studio.session(FIRST).expect("the first Qwen session");
    assert_eq!(first.capabilities, QWEN_CAPABILITIES);
    assert_eq!(first.capabilities.agent, "qwen");
    assert_eq!(first.model.as_deref(), Some("qwen3-coder-plus"));
    assert_eq!(first.permission_mode.as_deref(), Some("default"));
    assert_eq!(first.pid, Some(5151));
    assert_eq!(
        first.turns[0].message.as_deref(),
        Some("hello.txt now says hello, world.")
    );
    let check = first.ledger.row(None, "toolu_1").unwrap();
    assert_eq!(check.command.as_deref(), Some("cat hello.txt"));
    assert_eq!(check.duration_ms, Some(42));
    assert_eq!(check.outcome, Some(Outcome::Succeeded));
    let write = first.ledger.row(None, "toolu_2").unwrap();
    assert_eq!(
        write.file.as_deref(),
        Some("/Users/me/work/hello/hello.txt")
    );

    let second = studio.session(SECOND).expect("the second Qwen session");
    assert_eq!(second.capabilities, QWEN_CAPABILITIES);
    assert_eq!(second.turns.len(), 1);
    assert_eq!(second.turns[0].prompt, "Fix the typo in README.md");
    assert_eq!(second.state, State::YourTurn);
    assert_eq!(
        calls(&studio, SECOND),
        [("toolu_b1".into(), "edit".into(), Some(0))]
    );
    let edit = second.ledger.row(None, "toolu_b1").unwrap();
    assert_eq!(edit.file.as_deref(), Some("/Users/me/work/other/README.md"));
    assert_eq!(edit.outcome, Some(Outcome::Failed { exit_code: None }));
    assert!(studio.agy_drift().is_empty(), "{:?}", studio.agy_drift());
}

#[test]
fn an_event_the_adapter_does_not_map_is_no_drift() {
    let mut lines: Vec<String> = fixture().iter().map(ToString::to_string).collect();
    lines.insert(
        2,
        json!({
            "session_id": FIRST, "cwd": "/Users/me/work/hello", "hook_event_name": "SubagentStart",
            "agent_id": "sub_1", "agent_type": "Explorer", "studio_agent": "qwen",
            "studio_received_ms": 1_794_700_001_500u64,
        })
        .to_string(),
    );
    let studio = Studio::replayed(&lines);
    assert_eq!(studio.session(FIRST).unwrap().state, State::Ended);
    assert!(studio.agy_drift().is_empty(), "{:?}", studio.agy_drift());
}

/// A turn that wrote a file lists it, taken live with the trees the hook records for it (#857), as a
/// Codex turn does: the first turn of `FIRST` in the docs-built `run.jsonl` wrote `hello.txt` with
/// `write_file`, and the real run of `trial.jsonl` edited `calc.py` with `edit`.
#[test]
fn a_qwen_turn_that_writes_a_file_lists_it() {
    let first_turn = |run: &str, id: &str| {
        let mut turn = Vec::new();
        for line in run.lines().filter(|l| l.contains(id)) {
            turn.push(line.to_owned());
            if line.contains("\"Stop\"") {
                break;
            }
        }
        turn.join("\n")
    };
    let rows = [
        (first_turn(RUN, FIRST), "/Users/me/work/hello", "hello.txt"),
        (TRIAL.to_owned(), "/w/trial", "calc.py"),
    ];
    for (turn, root, file) in rows {
        let (listed, _) = common::trial_files(&turn, ("UserPromptSubmit", "Stop"), (root, &[file]));
        assert_eq!(listed, [file]);
    }
    let studio = Studio::replayed(RUN.lines());
    let capabilities = &studio.session(FIRST).unwrap().capabilities;
    assert!(capabilities.turn_trees && capabilities.context);
}

/// A `StopFailure` ends its turn as a `Stop` does; a turn whose end never came (an aborted one sends
/// no `Stop`) is ended by the next prompt, and each turn keeps its own trees. A row: the case, its
/// lines, how many turns end, the trees each keeps in `FIRST`'s `/Users/me/work/hello`, and the session's
/// state after. The real run's row is `trial.jsonl` with its `Stop` made a `StopFailure`; it
/// recorded no trees.
#[test]
fn a_stop_failure_or_the_next_prompt_ends_a_turn_and_each_turn_lists_only_its_own_files() {
    let root = "/Users/me/work/hello";
    let at = std::cell::Cell::new(1_795_800_000_000u64);
    let line = |name: &str, prompt: &str, fields: serde_json::Value| {
        at.set(at.get() + 10);
        let mut line = json!({
            "session_id": FIRST, "cwd": root, "hook_event_name": name, "studio_agent": "qwen",
            "prompt_id": prompt, "studio_received_ms": at.get(),
        });
        line.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        line.to_string()
    };
    let lines = [
        line(
            "UserPromptSubmit",
            "p_1",
            json!({ "prompt": "a", "studio_turn_start": { root: "t0" } }),
        ),
        line(
            "StopFailure",
            "p_1",
            json!({ "studio_turn_end": { root: "t1" } }),
        ),
        line(
            "UserPromptSubmit",
            "p_2",
            json!({ "prompt": "b", "studio_turn_start": { root: "t1" } }),
        ),
        // Turn 2 is aborted: no `Stop`; the next prompt carries its end.
        line(
            "UserPromptSubmit",
            "p_3",
            json!({ "prompt": "c", "studio_turn_end": { root: "t2" }, "studio_turn_start": { root: "t2" } }),
        ),
    ];
    let real: Vec<String> = TRIAL
        .lines()
        .map(|l| l.replace("\"Stop\"", "\"StopFailure\""))
        .collect();
    type Row<'a> = (
        &'a str,
        &'a [String],
        usize,
        &'a [(&'a str, &'a str)],
        State,
    );
    let rows: [Row; 2] = [
        ("the real run", &real, 1, &[], State::YourTurn),
        (
            "an aborted turn",
            &lines,
            2,
            &[("t0", "t1"), ("t1", "t2")],
            State::Running,
        ),
    ];
    for (case, lines, ended, trees, state) in rows {
        let studio = Studio::replayed(lines);
        let session = &studio.sessions()[0];
        let ends = session.turns.iter().filter(|t| t.ended_at.is_some());
        assert_eq!(ends.count(), ended, "{case}");
        assert_eq!(session.state, state, "{case}");
        for (turn, (start, end)) in trees.iter().enumerate() {
            let tree = studio.turn_trees(FIRST, turn, root);
            assert_eq!(tree, Some(((*start).into(), Some((*end).into()))), "{case}");
        }
    }
}

/// A subagent's line, which carries an `agent_id`, shows as its parent's: under a prompt id of its own it starts no turn,
/// and the parent's turn ends by its own `Stop` (#1601).
#[test]
fn a_qwen_subagents_line_starts_no_turn_and_leaves_its_parents_to_end() {
    let line = |name: &str, at: u64, prompt: &str, extra: Value| {
        let mut base = common::base(FIRST, name, "/w/repo", at);
        base["studio_agent"] = "qwen".into();
        base["prompt_id"] = prompt.into();
        common::with(base, extra)
    };
    let sub = json!({ "agent_id": "sub_1", "tool_name": "read_file", "tool_use_id": "s", "tool_input": {} });
    let lines = [
        line("UserPromptSubmit", 1, "p-1", json!({ "prompt": "Go." })),
        line("PreToolUse", 2, "p-sub", sub),
        line(
            "Stop",
            3,
            "p-1",
            json!({ "last_assistant_message": "Done." }),
        ),
    ];

    let studio = Studio::replayed(&lines);

    let session = studio.session(FIRST).unwrap();
    let replies: Vec<&str> = session.turns.iter().map(|t| t.reply.as_str()).collect();
    assert_eq!((session.state, replies), (State::YourTurn, vec!["Done."]));
}

/// A turn a `StopFailure` ended says the agent's reason in one line (#1672): the documented `error_details`, else the message
/// the interactive UI sets, else the kind of error in words; one that finished or was interrupted has none. The fields are the
/// hook docs' (read 2026-12-26); no real failed turn was recorded. A row: the case, the turn's last line and its error.
#[test]
fn a_qwen_turn_that_ended_on_an_error_says_the_agents_reason() {
    let rows = [
        (
            "its details",
            "StopFailure",
            json!({ "error": "rate_limit", "error_details": "429 Too Many\n Requests", "last_assistant_message": "[API Error]" }),
            Some("429 Too Many Requests"),
        ),
        (
            "its message",
            "StopFailure",
            json!({ "error": "server_error", "last_assistant_message": "[API Error: 500]" }),
            Some("[API Error: 500]"),
        ),
        (
            "its kind alone",
            "StopFailure",
            json!({ "error": "loop_detected" }),
            Some("loop detected"),
        ),
        ("nothing", "StopFailure", json!({}), Some("")),
        (
            "a turn that finished",
            "Stop",
            json!({ "last_assistant_message": "Done." }),
            None,
        ),
        (
            "an interrupted turn",
            "StudioInterrupted",
            json!({ "studio_agent": null }),
            None,
        ),
    ];
    for (case, name, fields, error) in rows {
        let line = |name: &str, at: u64, extra: Value| {
            let mut base = common::base(FIRST, name, "/w/repo", at);
            base["studio_agent"] = "qwen".into();
            base["prompt_id"] = "p-1".into();
            common::with(base, extra)
        };
        let lines = [
            line("UserPromptSubmit", 1, json!({ "prompt": "Go." })),
            line(name, 2, fields),
        ];
        let studio = Studio::replayed(&lines);
        let session = studio.session(FIRST).unwrap();
        assert_eq!(session.state, State::YourTurn, "{case}");
        assert_eq!(session.turns[0].error.as_deref(), error, "{case}");
    }
}

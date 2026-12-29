//! `session_calls` (#1086, spec #1085): every call of a session's step ledger that has a time, as Timeline mode reads it,
//! through `api::call` on sessions built from hook lines. And `sessions`, the list whose rows leave those calls out (#1533).

mod isolated_home;
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};
use studio_core::TaskFacts;
use studio_server::App;
use studio_understanding::{CardStore, Effects, FakeWriter, RiskNotes};

struct NoEffects;

impl Effects for NoEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
}

struct NoPage;

impl studio_server::api::Page for NoPage {
    fn focus(&self, _: bool) {}
}

/// A hook line of session `session`, `name` at `at`, with `extra`'s fields.
fn line(session: &str, name: &str, at: u64, extra: Value) -> String {
    let mut line = json!({ "session_id": session, "hook_event_name": name, "cwd": "/repo",
        "studio_received_ms": at });
    let fields = extra.as_object().unwrap().clone();
    line.as_object_mut().unwrap().extend(fields);
    line.to_string()
}

/// The call `id` to `tool` with `input`: its start at `at`, by subagent `agent` when one is named.
fn starts(
    session: &str,
    tool: &str,
    input: Value,
    id: &str,
    at: u64,
    agent: Option<&str>,
) -> String {
    let fields =
        json!({ "tool_name": tool, "tool_use_id": id, "tool_input": input, "agent_id": agent });
    line(session, "PreToolUse", at, fields)
}

/// The call's result at `at`, by subagent `agent` when one is named: a success, or a failure with `error`.
fn ends(
    session: &str,
    tool: &str,
    input: Value,
    id: &str,
    at: u64,
    agent: Option<&str>,
    error: Option<&str>,
) -> String {
    let mut fields =
        json!({ "tool_name": tool, "tool_use_id": id, "tool_input": input, "agent_id": agent });
    match error {
        Some(error) => {
            fields["error"] = json!(error);
            line(session, "PostToolUseFailure", at, fields)
        }
        None => {
            fields["tool_response"] = json!({});
            line(session, "PostToolUse", at, fields)
        }
    }
}

/// A session `session` started at 1000 with its first prompt at 1500, then `lines`.
fn session(session: &str, lines: Vec<String>) -> Vec<String> {
    let mut all = vec![
        line(
            session,
            "SessionStart",
            1_000,
            json!({ "source": "startup" }),
        ),
        line(
            session,
            "UserPromptSubmit",
            1_500,
            json!({ "prompt": "Fix it." }),
        ),
    ];
    all.extend(lines);
    all
}

fn app(lines: &[String]) -> Arc<App> {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("events.jsonl");
    let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
    let app = App::open_with(
        &log,
        cards,
        notes,
        Arc::new(FakeWriter),
        Arc::new(NoEffects),
    )
    .unwrap();
    for line in lines {
        app.core().apply(line);
    }
    Arc::new(app)
}

#[test]
fn a_session_s_calls_are_sent_with_their_kind_turn_agent_time_and_outcome() {
    let edit =
        json!({ "file_path": "/repo/core/src/lib.rs", "old_string": "a", "new_string": "b" });
    let read = json!({ "file_path": "/repo/ui/map.ts" });
    let check = json!({ "command": "npm run check" });
    let patch =
        "*** Update File: ui/map.ts\n@@\n-a\n+b\n*** Update File: core/src/lib.rs\n@@\n-a\n+b\n";
    let fields = json!({ "studio_agent": "codex", "tool_name": "apply_patch", "tool_use_id": "p1",
        "tool_input": { "command": patch } });
    let patched = line("s1", "PreToolUse", 2_000, fields);
    let cases: Vec<(&str, Vec<String>, &str, Value)> = vec![
        (
            "an edit: its fields and kind",
            session(
                "s1",
                vec![
                    starts("s1", "Edit", edit.clone(), "c1", 2_000, None),
                    ends("s1", "Edit", edit.clone(), "c1", 2_030, None, None),
                ],
            ),
            "s1",
            json!([{ "call": "c1", "tool": "Edit", "kind": "Edit", "file": "/repo/core/src/lib.rs", "command": null,
                "turn": 0, "agent": null, "at": 2_000, "duration_ms": 30, "failed": false }]),
        ),
        (
            "a subagent's read",
            session(
                "s1",
                vec![
                    starts("s1", "Read", read.clone(), "r1", 2_000, Some("a1")),
                    ends("s1", "Read", read.clone(), "r1", 2_005, Some("a1"), None),
                ],
            ),
            "s1",
            json!([{ "call": "r1", "tool": "Read", "kind": "Other", "file": "/repo/ui/map.ts", "command": null,
                "turn": 0, "agent": "a1", "at": 2_000, "duration_ms": 5, "failed": false }]),
        ),
        (
            "a failed command",
            session(
                "s1",
                vec![
                    starts("s1", "Bash", check.clone(), "b1", 2_000, None),
                    ends(
                        "s1",
                        "Bash",
                        check.clone(),
                        "b1",
                        9_000,
                        None,
                        Some("Exit code 1\nerror: 2 tests failed"),
                    ),
                ],
            ),
            "s1",
            json!([{ "call": "b1", "tool": "Bash", "kind": "Command", "file": null, "command": "npm run check",
                "turn": 0, "agent": null, "at": 2_000, "duration_ms": 7_000, "failed": true }]),
        ),
        (
            "a result with no start: sent at its result's time",
            session(
                "s1",
                vec![ends("s1", "Bash", check.clone(), "b2", 4_000, None, None)],
            ),
            "s1",
            json!([{ "call": "b2", "tool": "Bash", "kind": "Command", "file": null, "command": "npm run check",
                "turn": 0, "agent": null, "at": 4_000, "duration_ms": null, "failed": false }]),
        ),
        (
            "a Codex patch of two files: its call once for each (#1784)",
            session("s1", vec![patched]),
            "s1",
            json!([{ "call": "p1", "tool": "apply_patch", "kind": "Edit", "file": "/repo/ui/map.ts", "command": null,
                "turn": 0, "agent": null, "at": 2_000, "duration_ms": null, "failed": false },
                { "call": "p1", "tool": "apply_patch", "kind": "Edit", "file": "/repo/core/src/lib.rs", "command": null,
                "turn": 0, "agent": null, "at": 2_000, "duration_ms": null, "failed": false }]),
        ),
        (
            "a session with no calls",
            session("s1", vec![]),
            "s1",
            json!([]),
        ),
        (
            "a session not known",
            session("s1", vec![]),
            "s9",
            json!([]),
        ),
    ];
    for (name, lines, id, want) in cases {
        let app = app(&lines);
        let got =
            studio_server::api::call(&app, &NoPage, "session_calls", json!({ "id": id })).unwrap();
        assert_eq!(got, want, "{name}");
    }
}

/// The session list as the page gets it.
fn listed(app: &Arc<App>) -> Vec<Value> {
    let list = studio_server::api::call(app, &NoPage, "sessions", json!({})).unwrap();
    list.as_array().unwrap().clone()
}

#[test]
fn a_row_of_the_list_is_the_session_with_whether_it_landed_and_its_line() {
    const TASK: &str = "/repo/.claude/worktrees/issue-7-done";
    let check = json!({ "command": "npm run check" });
    let question = json!({ "questions": [{ "question": "Which one?", "header": "One", "multiSelect": false,
        "options": [{ "label": "A", "description": "a" }, { "label": "B", "description": "b" }] }] });
    let lines = [
        session("new", vec![]),
        session(
            "asks",
            vec![
                starts(
                    "asks",
                    "AskUserQuestion",
                    question.clone(),
                    "q1",
                    60_000,
                    None,
                ),
                line(
                    "asks",
                    "PermissionRequest",
                    60_000,
                    json!({ "tool_name": "AskUserQuestion", "tool_input": question }),
                ),
            ],
        ),
        session(
            "runs",
            vec![starts("runs", "Bash", check, "b1", 2_000, None)],
        ),
        vec![
            line(
                "done",
                "UserPromptSubmit",
                1_500,
                json!({ "prompt": "Fix it.", "cwd": TASK }),
            ),
            line(
                "done",
                "Stop",
                3_000,
                json!({ "last_assistant_message": "Fixed.\nAll tests pass.", "cwd": TASK }),
            ),
        ],
    ]
    .concat();
    let app = app(&lines);
    let shipped = TaskFacts {
        safe: true,
        merged: true,
        issue_closed: true,
    };
    app.core().set_task_facts(TASK, Some(shipped));
    app.core().tick(60_000 + 5 * 60_000);

    let rows = listed(&app);
    let shown: Vec<Value> = (rows.iter())
        .map(|row| json!([row["id"], row["landed"], row["line"]]))
        .collect();
    let want = [
        json!(["asks", false, "AskUserQuestion Which one? · 5m"]),
        json!(["new", false, "No step yet"]),
        json!(["runs", false, "Bash npm run check"]),
        json!(["done", true, "Fixed."]),
    ];
    assert_eq!(shown, want);
    // The rest of a row is its session as the selection sends it.
    for mut row in rows {
        let id = row["id"].as_str().unwrap().to_owned();
        row.as_object_mut().unwrap().remove("line").unwrap();
        row["landed"] = false.into();
        let selected = studio_server::select(&app, Some(id.clone())).unwrap();
        assert_eq!(row, selected["session"], "{id}");
    }
}

/// What History names a hidden session by (#1536, #1531): its own name, else its first prompt that no wake-up sent.
#[test]
fn a_hidden_session_is_named_by_its_first_prompt_only_while_it_has_no_name() {
    let prompt = |at: u64, words: &str| {
        let fields = json!({ "prompt": words, "prompt_id": format!("p-{at}") });
        line("s1", "UserPromptSubmit", at, fields)
    };
    let named = |name: &str| line("s1", name, 9_000, json!({ "studio_name": "The parser" }));
    let wake_up =
        "<task-notification><task-id>w1</task-id><status>completed</status></task-notification>";
    let spawn = json!({ "prompt_id": "p-1", "tool_name": "Agent", "tool_use_id": "a1",
        "tool_input": { "description": "Look into it" }, "tool_response": { "agentId": "w1" } });
    let woken = vec![
        line("s1", "PostToolUse", 1_000, spawn),
        prompt(1_500, wake_up),
    ];
    for (case, lines, name) in [
        ("no name", vec![], "Add a parser"),
        ("named by Daniel", vec![named("StudioRename")], "The parser"),
        (
            "named by its prompt",
            vec![named("StudioPromptName")],
            "The parser",
        ),
        ("a log that starts before a wake-up", woken, "Add a parser"),
    ] {
        let mut log = [
            lines,
            vec![prompt(2_000, "Add a parser"), prompt(3_000, "Go on")],
            vec![line("s1", "StudioDelete", 9_500, json!({}))],
        ]
        .concat();
        log.sort_by_key(|line| {
            serde_json::from_str::<Value>(line).unwrap()["studio_received_ms"].as_u64()
        });
        let app = app(&log);
        let row =
            studio_server::api::call(&app, &NoPage, "history_row", json!({ "id": "s1" })).unwrap();
        assert_eq!(
            (&row["name"], &row["hidden"]),
            (&json!(name), &json!(true)),
            "{case}"
        );
    }
}

#[test]
fn the_core_is_free_while_the_list_waits_for_the_card_store() {
    let app = app(&session("s1", vec![]));
    let held = app.cards();
    let list = thread::spawn({
        let app = app.clone();
        move || listed(&app).len()
    });
    // The list has no sign of its own for where it waits: a start slower than this passes the test, and fails nothing.
    thread::sleep(Duration::from_millis(200));
    let (free, freed) = mpsc::channel();
    thread::spawn({
        let app = app.clone();
        move || free.send(app.core().now())
    });
    let core = freed.recv_timeout(Duration::from_secs(10));
    drop(held);
    assert!(core.is_ok(), "the list holds the core while it waits");
    assert_eq!(list.join().unwrap(), 1);
}

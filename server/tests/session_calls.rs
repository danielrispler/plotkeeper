//! `session_calls` (#1086, spec #1085): every call of a session's step ledger that has a time, as Timeline mode reads it,
//! through `api::call` on sessions built from hook lines.

mod isolated_home;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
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

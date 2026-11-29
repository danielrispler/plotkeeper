//! The asks pass (#892): it removes an ask once the core saw its call's block open and then close, so the answer hook
//! ends a wait the terminal answered, and keeps every other ask.

use serde_json::{Value, json};
use studio_core::Studio;
use studio_hook::answer;

const SESSION: &str = "s1";

/// A hook line of `SESSION`, `name` at `at`, with `extra`'s fields.
fn line(name: &str, at: u64, extra: Value) -> String {
    let mut line = json!({ "session_id": SESSION, "hook_event_name": name, "cwd": "/",
        "studio_received_ms": at });
    let fields = extra.as_object().unwrap().clone();
    line.as_object_mut().unwrap().extend(fields);
    line.to_string()
}

fn plan() -> (&'static str, Value) {
    ("ExitPlanMode", json!({ "plan": "# Plan\n\nDo it." }))
}

fn question() -> (&'static str, Value) {
    let questions = json!([{ "question": "Which base?", "options": [] }]);
    ("AskUserQuestion", json!({ "questions": questions }))
}

fn bash() -> (&'static str, Value) {
    ("Bash", json!({ "command": "npm run check" }))
}

/// The call `id` to `call`'s tool starts at `at`: its `PreToolUse`, which opens a plan's or a question's block.
fn starts(call: (&str, Value), id: &str, at: u64) -> String {
    let (tool, input) = call;
    let fields = json!({ "tool_name": tool, "tool_use_id": id, "tool_input": input });
    line("PreToolUse", at, fields)
}

/// Claude Code asks for `call`'s permission at `at`, which opens any other tool's block.
fn asks_permission(call: (&str, Value), at: u64) -> String {
    let (tool, input) = call;
    line(
        "PermissionRequest",
        at,
        json!({ "tool_name": tool, "tool_input": input }),
    )
}

/// The call `id` to `call`'s tool ends at `at`: its `PostToolUse`.
fn ends(call: (&str, Value), id: &str, at: u64) -> String {
    let (tool, input) = call;
    let fields = json!({ "tool_name": tool, "tool_use_id": id, "tool_input": input,
        "tool_response": {} });
    line("PostToolUse", at, fields)
}

/// The answer hook's ask `nonce` on `call`, written at `at`.
fn ask(nonce: &'static str, call: (&str, Value), at: u64) -> (&'static str, Value) {
    let (tool, input) = call;
    let ask = json!({ "nonce": nonce, "hook_event_name": "PermissionRequest", "tool_name": tool,
        "tool_input": input, "agent_id": null, "asked_ms": at });
    (nonce, ask)
}

/// A case: its lines, read before the pass, its asks and the nonces with an answer file beside them; the pass leaves the
/// asks `kept` and the answers `answers_kept`, and removes the others: an answer whose ask is gone has no hook to take it.
struct Case {
    name: &'static str,
    lines: Vec<String>,
    asks: Vec<(&'static str, Value)>,
    kept: Vec<&'static str>,
    answered: Vec<&'static str>,
    answers_kept: Vec<&'static str>,
}

/// A case with no answer files.
fn case(
    name: &'static str,
    lines: Vec<String>,
    asks: Vec<(&'static str, Value)>,
    kept: Vec<&'static str>,
) -> Case {
    Case {
        name,
        lines,
        asks,
        kept,
        answered: vec![],
        answers_kept: vec![],
    }
}

fn cases() -> Vec<Case> {
    vec![
        case(
            "a plan answered in the terminal",
            vec![starts(plan(), "p1", 2_000), ends(plan(), "p1", 5_000)],
            vec![ask("n1", plan(), 2_100)],
            vec![],
        ),
        case(
            "a plan that waits",
            vec![starts(plan(), "p1", 2_000)],
            vec![ask("n1", plan(), 2_100)],
            vec!["n1"],
        ),
        case(
            "a plan whose PreToolUse, from an async hook, has not landed",
            vec![],
            vec![ask("n1", plan(), 2_100)],
            vec!["n1"],
        ),
        case(
            "a plan whose turn ended",
            vec![starts(plan(), "p1", 2_000), line("Stop", 5_000, json!({}))],
            vec![ask("n1", plan(), 2_100)],
            vec![],
        ),
        case(
            "a permission answered in the terminal",
            vec![
                starts(bash(), "b1", 2_000),
                asks_permission(bash(), 2_050),
                ends(bash(), "b1", 5_000),
            ],
            vec![ask("n1", bash(), 2_100)],
            vec![],
        ),
        case(
            "of two asks, the one whose block closed",
            vec![
                starts(plan(), "p1", 2_000),
                starts(question(), "q1", 2_200),
                ends(question(), "q1", 5_000),
            ],
            vec![ask("n1", plan(), 2_100), ask("n2", question(), 2_300)],
            vec!["n1"],
        ),
        case(
            "a call asked again whose new block has not landed, the earlier one closed",
            vec![
                starts(bash(), "b1", 2_000),
                asks_permission(bash(), 2_050),
                ends(bash(), "b1", 5_000),
            ],
            vec![ask("n2", bash(), 6_000)],
            vec!["n2"],
        ),
        Case {
            answered: vec!["n1"],
            answers_kept: vec!["n1"],
            ..case(
                "a waiting plan's answer, not taken yet",
                vec![starts(plan(), "p1", 2_000)],
                vec![ask("n1", plan(), 2_100)],
                vec!["n1"],
            )
        },
        Case {
            answered: vec!["n1", "n2"],
            answers_kept: vec![],
            ..case(
                "answers whose hook ended: one with its ask gone, one whose block closed",
                vec![starts(plan(), "p1", 2_000), ends(plan(), "p1", 5_000)],
                vec![ask("n2", plan(), 2_100)],
                vec![],
            )
        },
    ]
}

#[test]
fn the_pass_removes_an_ask_only_once_its_block_opened_and_closed() {
    for case in cases() {
        let data = tempfile::tempdir().unwrap();
        let mut studio = Studio::default();
        studio.apply(&line("SessionStart", 1_000, json!({ "source": "startup" })));
        let prompt = json!({ "prompt": "Plan it.", "prompt_id": "p-1" });
        studio.apply(&line("UserPromptSubmit", 1_500, prompt));
        for line in &case.lines {
            studio.apply(line);
        }
        for (nonce, ask) in &case.asks {
            answer::write_private(&answer::ask_file(data.path(), SESSION, nonce), ask).unwrap();
        }

        for nonce in &case.answered {
            let answer = json!({ "nonce": nonce, "decision": "allow", "mode": "auto" });
            answer::write_private(&answer::answer_file(data.path(), SESSION, nonce), &answer)
                .unwrap();
        }

        studio_server::asks::pass(data.path(), &studio);

        let kept: Vec<&str> = (case.asks.iter())
            .map(|(nonce, _)| *nonce)
            .filter(|nonce| answer::ask_file(data.path(), SESSION, nonce).exists())
            .collect();
        assert_eq!(kept, case.kept, "{}", case.name);
        let answers_kept: Vec<&str> = (case.answered.iter().copied())
            .filter(|nonce| answer::answer_file(data.path(), SESSION, nonce).exists())
            .collect();
        assert_eq!(answers_kept, case.answers_kept, "{}: answers", case.name);
    }
}

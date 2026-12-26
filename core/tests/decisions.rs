//! Seam 1 (danielrispler/Falinks#461, Testing Decisions) for the decision history (danielrispler/Falinks#479, decision 17): an answered
//! question, plan or permission leaves the open list and enters its session's history, with what it
//! asked, the answer, when, and whether the plotkeeper card or the terminal answered it.

use crate::common;
use serde_json::{Value, json};
use studio_core::{Answer, Decision, PlanMode, Source, Studio};

const ASKER: &str = "2d8a6f41-c95e-4b37-a1d0-7e3f8b2c6a95";
const PROBE: &str = "7f3c2a9e-4b1d-4c8e-9a2f-1d6b5e8c0a31";

/// The answer hook's `StudioAnswer` line for `line`'s call: Daniel's `answer` from the plotkeeper card
/// (danielrispler/Falinks#478), 1 ms after the line.
fn card_answer(line: &str, answer: Value) -> String {
    let mut event: Value = serde_json::from_str(line).unwrap();
    event["studio_asked_by"] = event["hook_event_name"].clone();
    event["hook_event_name"] = "StudioAnswer".into();
    event["studio_answer"] = answer;
    event["studio_received_ms"] = (event["studio_received_ms"].as_u64().unwrap() + 1).into();
    event.to_string()
}

fn replayed(lines: &[&str]) -> Studio {
    Studio::replayed(lines)
}

/// The history of `session`, as (tool, answer, time, source).
fn history(studio: &Studio, session: &str) -> Vec<(String, Value, u64, Source)> {
    let decisions: &[Decision] = &studio.session(session).unwrap().decisions;
    decisions
        .iter()
        .map(|d| (d.tool.clone(), d.answer.clone(), d.at, d.source))
        .collect()
}

#[test]
fn a_question_and_a_plan_answered_in_the_terminal_leave_the_open_list_for_the_history() {
    let lines: Vec<&str> = include_str!("fixtures/ask-then-plan.jsonl")
        .lines()
        .collect();

    // Asked, and not answered yet: open, and no history.
    let studio = replayed(&lines[..4]);
    let session = studio.session(ASKER).unwrap();
    assert_eq!(session.questions[0].answer, Answer::Open);
    assert!(session.decisions.is_empty());

    let studio = replayed(&lines);
    let session = studio.session(ASKER).unwrap();
    assert!(session.questions.iter().all(|q| q.answer != Answer::Open));
    assert_eq!(
        history(&studio, ASKER),
        [
            (
                "AskUserQuestion".into(),
                json!({"Which README section should I fix?": "Install"}),
                1_793_262_013_905,
                Source::Terminal
            ),
            (
                "ExitPlanMode".into(),
                json!("allow"),
                1_793_262_074_933,
                Source::Terminal
            ),
        ]
    );
    // It keeps what was asked: the question and its options, the plan.
    let decisions = &session.decisions;
    assert_eq!(
        decisions[0].input["questions"][0]["options"][1]["label"],
        "Usage"
    );
    assert!(
        decisions[1].input["plan"]
            .as_str()
            .unwrap()
            .starts_with("# Fix the README")
    );
}

/// `line` with `planFilePath` added to its plan's input, as Claude Code 2.1.326 sends a plan's permission request
/// (#892, the grilling's round-2 logs).
fn with_plan_file(line: &str) -> String {
    let mut event: Value = serde_json::from_str(line).unwrap();
    event["tool_input"]["planFilePath"] =
        "/Users/danielrispler/.claude/plans/fix-readme-install.md".into();
    event.to_string()
}

/// A card's answer is matched to its call by tool, input and agent, so an answer asked at the permission request,
/// which names no call id (#892), and a plan whose input there carries `planFilePath` are the card's too, recorded
/// under the call's own id; as is an answer from a log of the hook's `PreToolUse` wait.
#[test]
fn a_question_and_a_plan_answered_on_the_card_are_the_cards() {
    let lines: Vec<&str> = include_str!("fixtures/ask-then-plan.jsonl")
        .lines()
        .collect();
    let plan_request = with_plan_file(lines[12]);
    // Each case: the lines the question's and the plan's card answers were asked at.
    let cases: [(&str, &str, &str); 2] = [
        ("asked at PreToolUse", lines[1], lines[11]),
        ("asked at PermissionRequest", lines[2], &plan_request),
    ];
    for (case, question_asked, plan_asked) in cases {
        let answer = card_answer(
            question_asked,
            json!({"answers": {"Which README section should I fix?": "Install"}}),
        );
        let rejected = card_answer(plan_asked, json!({"decision": "deny"}));
        let mut log = vec![lines[0], lines[1], lines[2], &answer, lines[4]];
        log.extend(&lines[5..12]);
        log.push(&rejected);
        let studio = replayed(&log);

        let rejected_at = 1
            + serde_json::from_str::<Value>(plan_asked).unwrap()["studio_received_ms"]
                .as_u64()
                .unwrap();
        assert_eq!(
            history(&studio, ASKER),
            [
                (
                    "AskUserQuestion".into(),
                    json!({"Which README section should I fix?": "Install"}),
                    1_793_262_013_905,
                    Source::Card
                ),
                // A rejected plan may get no result, so the card's answer is the record.
                (
                    "ExitPlanMode".into(),
                    json!("deny"),
                    rejected_at,
                    Source::Card
                ),
            ],
            "{case}"
        );
        let calls: Vec<&str> = (studio.session(ASKER).unwrap().decisions.iter())
            .map(|d| d.call.as_str())
            .collect();
        assert_eq!(
            calls,
            [
                "toolu_01Ae3Qw7Zr5Ty9Ui1Op4As6D",
                "toolu_01Qa4Ws6Ed8Rf0Tg2Yh4Uj6I"
            ],
            "{case}"
        );
        assert_eq!(
            studio.session(ASKER).unwrap().state,
            studio_core::State::Running,
            "{case}"
        );
    }
}

#[test]
fn a_permission_is_the_cards_when_decided_there_and_the_terminals_otherwise() {
    let lines: Vec<&str> = include_str!("fixtures/permission-write.jsonl")
        .lines()
        .collect();
    let allowed = card_answer(lines[2], json!({"decision": "allow"}));
    let studio = replayed(&[lines[0], lines[1], lines[2], lines[3], &allowed, lines[4]]);
    assert_eq!(
        history(&studio, PROBE),
        [(
            "Write".into(),
            json!("allow"),
            1_793_260_023_456,
            Source::Card
        )]
    );
    assert_eq!(
        studio.session(PROBE).unwrap().decisions[0].input["file_path"],
        "/Users/danielrispler/work/Falinks/probe.txt"
    );

    let studio = replayed(
        &include_str!("fixtures/permission-write.jsonl")
            .lines()
            .collect::<Vec<_>>(),
    );
    assert_eq!(
        history(&studio, PROBE),
        [(
            "Write".into(),
            json!("allow"),
            1_793_260_034_880,
            Source::Terminal
        )]
    );

    let denied: Vec<&str> = include_str!("fixtures/permission-denied.jsonl")
        .lines()
        .collect();
    let studio = replayed(&denied);
    assert_eq!(
        history(&studio, PROBE),
        [(
            "Bash".into(),
            json!("deny"),
            1_793_260_051_877,
            Source::Terminal
        )]
    );
}

#[test]
fn a_call_with_no_permission_asked_leaves_no_history() {
    let lines: Vec<&str> = include_str!("fixtures/bash-steps.jsonl").lines().collect();
    let studio = replayed(&lines);
    assert!(studio.sessions().iter().all(|s| s.decisions.is_empty()));
}

/// A plan answered on the card keeps how (#892): approved with its `mode`, `auto` or `review`, or sent back with
/// Daniel's `message`; a plan answered in the terminal, and a permission, have neither.
#[test]
fn a_plan_answered_on_the_card_keeps_its_mode_or_message() {
    let lines: Vec<&str> = include_str!("fixtures/ask-then-plan.jsonl")
        .lines()
        .collect();
    let plan_request = with_plan_file(lines[12]);
    // Each case: the card's answer, and the decision's mode and message.
    type Case = (&'static str, Value, Option<PlanMode>, Option<&'static str>);
    let cases: [Case; 3] = [
        (
            "approved in auto mode",
            json!({"decision": "allow", "mode": "auto"}),
            Some(PlanMode::Auto),
            None,
        ),
        (
            "approved, reviewing edits",
            json!({"decision": "allow", "mode": "review"}),
            Some(PlanMode::Review),
            None,
        ),
        (
            "sent back",
            json!({"decision": "deny", "message": "Fix Usage too."}),
            None,
            Some("Fix Usage too."),
        ),
    ];
    for (case, answer, mode, message) in cases {
        let answered = card_answer(&plan_request, answer);
        let mut log = lines[..12].to_vec();
        log.push(&answered);
        let studio = replayed(&log);
        let decisions = &studio.session(ASKER).unwrap().decisions;
        let plan = decisions.last().unwrap();
        assert_eq!(plan.tool, "ExitPlanMode", "{case}");
        assert_eq!(
            (plan.mode, plan.message.as_deref()),
            (mode, message),
            "{case}"
        );
    }

    let studio = replayed(&lines);
    for decision in &studio.session(ASKER).unwrap().decisions {
        assert_eq!((&decision.mode, &decision.message), (&None, &None));
    }
    let lines: Vec<&str> = include_str!("fixtures/permission-write.jsonl")
        .lines()
        .collect();
    let allowed = card_answer(lines[2], json!({"decision": "allow"}));
    let studio = replayed(&[lines[0], lines[1], lines[2], lines[3], &allowed, lines[4]]);
    let decision = &studio.session(PROBE).unwrap().decisions[0];
    assert_eq!((&decision.mode, &decision.message), (&None, &None));
}

/// #1670: a command Daniel allowed in the terminal went on when it exited, whatever its code; one that never ran records nothing.
#[test]
fn a_command_allowed_in_the_terminal_is_a_decision_whatever_its_exit_code() {
    let line = |agent: &str, name: &str, ms: u64, extra: Value| {
        let mut base = common::base("s", name, "/w/trial", ms);
        base["studio_agent"] = agent.into();
        base["turn_id"] = "t1".into();
        base["prompt_id"] = "t1".into();
        base["tool_name"] = "Bash".into();
        base["tool_input"] = json!({ "command": "cargo test" });
        common::with(base, extra)
    };
    let id = json!({ "tool_use_id": "c1" });
    let ended =
        |code: Value| json!({ "tool_use_id": "c1", "tool_response": "", "exit_code": code });
    let failed = |error: &str| json!({ "tool_use_id": "c1", "error": error });
    let allow = Some("allow");
    let rows = [
        ("codex", "PostToolUse", ended(json!(0)), allow),
        ("codex", "PostToolUse", ended(json!(1)), allow),
        ("codex", "PostToolUse", ended(Value::Null), allow),
        (
            "claude",
            "PostToolUseFailure",
            failed("Exit code 1\nboom"),
            allow,
        ),
        (
            "claude",
            "PostToolUseFailure",
            failed("The user doesn't want to proceed with this tool use."),
            Some("deny"),
        ),
        ("claude", "PostToolUseFailure", failed("it timed out"), None),
    ];
    for (agent, name, end, expected) in rows {
        let case = format!("{agent} {end}");
        let studio = Studio::replayed([
            line(agent, "UserPromptSubmit", 1, json!({ "prompt": "Go." })),
            line(agent, "PreToolUse", 2, id.clone()),
            line(agent, "PermissionRequest", 3, json!({})),
            line(agent, name, 4, end),
        ]);
        let session = studio.session("s").unwrap();
        let answers: Vec<_> = (session.decisions.iter())
            .map(|d| d.answer.as_str())
            .collect();
        let expected: Vec<_> = expected.into_iter().map(Some).collect();
        assert_eq!(answers, expected, "{case}");
    }
}

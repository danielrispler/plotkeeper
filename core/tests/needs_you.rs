//! Seam 1 (danielrispler/Falinks#328, Testing Decisions) for "needs you" (danielrispler/Falinks#349): replay hook events through the core and
//! check each session's state after every line, and the notices only live events give. The fixtures
//! follow the real v0 payload sequences
//! (https://github.com/danielrispler/Falinks/issues/321#issuecomment-6492980442, "Hook payloads").

use studio_core::{Output, State, Studio};

use crate::common::states;
use State::{NeedsYou, Running, YourTurn};

/// The "needs you" notices when the log's lines arrive live.
fn live(log: &str) -> Vec<Output> {
    let mut studio = Studio::default();
    let outputs = log.lines().flat_map(|line| studio.apply(line));
    outputs
        .filter(|output| matches!(output, Output::NeedsYou { .. }))
        .collect()
}

fn notice(session: &str) -> Output {
    Output::NeedsYou {
        session_id: session.into(),
        agent: None,
    }
}

const PROBE: &str = "7f3c2a9e-4b1d-4c8e-9a2f-1d6b5e8c0a31";

#[test]
fn each_time_a_session_newly_needs_you_gives_one_notice() {
    let permission = include_str!("fixtures/permission-write.jsonl");
    let background = include_str!("fixtures/background-agent.jsonl");
    let ask_then_plan = include_str!("fixtures/ask-then-plan.jsonl");
    let asker = "2d8a6f41-c95e-4b37-a1d0-7e3f8b2c6a95";

    // The Notification that follows a PermissionRequest gives no second notice.
    assert_eq!(live(permission), [notice(PROBE)]);
    assert_eq!(
        live(background),
        [notice("c41d8e27-6a3f-4b90-8e15-2f7a9b0c3d64")]
    );
    // AskUserQuestion, ExitPlanMode; the Stop that asks in text gives none (danielrispler/Falinks#540).
    assert_eq!(live(ask_then_plan), [asker, asker].map(notice));
    assert_eq!(live(include_str!("fixtures/failing-bash.jsonl")), []);
}

#[test]
fn a_stop_clears_every_block_even_when_its_message_asks() {
    let lines: Vec<&str> = include_str!("fixtures/sandbox-network.jsonl")
        .lines()
        .collect();
    // The network request's command never reports back, so only the turn's end clears it.
    let unasked = [lines[0], lines[1], lines[2], lines[4]].join("\n");
    let asking = lines[4].replace(
        "`cargo fetch` finished; the crates are in the local registry.",
        "`cargo fetch` finished. Should I run the tests now?",
    );
    let asked = [lines[0], lines[1], lines[2], &asking].join("\n");

    assert_eq!(
        states(&unasked, PROBE),
        [Running, Running, NeedsYou, YourTurn].map(Some)
    );
    assert_eq!(
        states(&asked, PROBE),
        [Running, Running, NeedsYou, YourTurn].map(Some)
    );
    assert_eq!(live(&asked), [notice(PROBE)]);
}

/// `log`'s lines in `order`: the hooks are async, so a line can land before the one it follows.
fn reordered(log: &str, order: &[usize]) -> String {
    let lines: Vec<&str> = log.lines().collect();
    let lines: Vec<&str> = order.iter().map(|&i| lines[i]).collect();
    lines.join("\n")
}

const PERMISSION: &str = include_str!("fixtures/permission-write.jsonl");
const ELICITATION: &str = include_str!("fixtures/elicitation.jsonl");
const SANDBOX: &str = include_str!("fixtures/sandbox-network.jsonl");

#[test]
fn a_permission_notification_that_lands_before_its_request_gives_one_notice() {
    let log = reordered(PERMISSION, &[0, 1, 3, 2, 4]);

    assert_eq!(live(&log), [notice(PROBE)]);
}

type PermissionCase = (&'static str, String, &'static str, Vec<State>);

/// Two Codex patches of one secret-named file, of which the log keeps the file and how much went; the first asks.
fn two_patches() -> String {
    let patch = |id: &str, not_kept: u64| {
        serde_json::json!({
            "studio_agent": "codex", "tool_name": "apply_patch", "tool_use_id": id,
            "tool_input": {"command": "*** Update File: .env", "studio_not_kept": not_kept},
        })
    };
    let patches = [
        (
            "UserPromptSubmit",
            serde_json::json!({"studio_agent":"codex","prompt":"Go"}),
        ),
        ("PreToolUse", patch("a", 10)),
        ("PreToolUse", patch("b", 20)),
        ("PermissionRequest", patch("", 10)),
        ("PostToolUse", patch("b", 20)),
        ("PostToolUse", patch("a", 10)),
    ];
    let lines: Vec<_> = (patches.into_iter().zip(1..))
        .map(|((name, fields), at)| ev(name, at, None, fields))
        .collect();
    lines.join("\n")
}

fn permission_input_cases() -> [PermissionCase; 6] {
    use serde_json::json;
    // #1430: Codex adds fields to the request that neither call event carries.
    let command = json!({"command":"cargo test"});
    let ask = json!({
        "command": "cargo test",
        "description": "Run tests",
        "sandbox_permissions": "require_escalated",
    });
    let permission =
        |agent: &str, tool: &str, input: &serde_json::Value, requested: &serde_json::Value| {
            let fields =
                json!({"studio_agent":agent,"tool_name":tool,"tool_input":input,"tool_use_id":"a"});
            [
                ev(
                    "UserPromptSubmit",
                    1,
                    None,
                    json!({"studio_agent":agent,"prompt":"Go"}),
                ),
                ev("PreToolUse", 2, None, fields.clone()),
                ev(
                    "PermissionRequest",
                    3,
                    None,
                    json!({"studio_agent":agent,"tool_name":tool,"tool_input":requested}),
                ),
                ev("PostToolUse", 4, None, fields),
            ]
            .join("\n")
        };
    let codex = permission("codex", "Bash", &command, &ask);
    let bash = |id: &str, command: &str| {
        json!({
            "studio_agent": "codex", "tool_name": "Bash",
            "tool_input": {"command": command}, "tool_use_id": id,
        })
    };
    let other = bash("b", "cargo check");
    let mut concurrent: Vec<_> = codex.lines().map(String::from).collect();
    concurrent.insert(2, ev("PreToolUse", 2, None, other.clone()));
    concurrent.insert(4, ev("PostToolUse", 3, None, other));
    concurrent.push(ev("PreToolUse", 5, None, bash("c", "cargo build")));
    [
        (
            "Codex MCP with different input",
            permission(
                "codex",
                "mcp__files__read",
                &json!({"path":"a"}),
                &json!({"path":"b"}),
            ),
            "s1",
            vec![Running, Running, NeedsYou, NeedsYou],
        ),
        (
            "Codex MCP with identical input",
            permission(
                "codex",
                "mcp__files__read",
                &json!({"path":"a"}),
                &json!({"path":"a"}),
            ),
            "s1",
            vec![Running, Running, NeedsYou, Running],
        ),
        (
            "Claude Code with different input",
            permission("claude", "Bash", &command, &ask),
            "s1",
            vec![Running, Running, NeedsYou, NeedsYou],
        ),
        (
            "Codex concurrent commands and a later command",
            concurrent.join("\n"),
            "s1",
            vec![
                Running, Running, Running, NeedsYou, NeedsYou, Running, Running,
            ],
        ),
        (
            "Codex patches of one file that differ in what is not kept",
            two_patches(),
            "s1",
            vec![Running, Running, Running, NeedsYou, NeedsYou, Running],
        ),
        (
            "Codex request first",
            reordered(&codex, &[0, 2, 1, 3]),
            "s1",
            vec![Running, NeedsYou, NeedsYou, Running],
        ),
    ]
}

/// A session's state after each line of a log: it needs Daniel from its request for input until its
/// tool, or the turn, ends.
#[test]
fn a_request_for_input_needs_you_until_its_tool_ends() {
    use State::*;
    let background = "c41d8e27-6a3f-4b90-8e15-2f7a9b0c3d64";
    let plan = "5b9e1c7a-2f4d-4a6b-8e0c-3d5f7a9b1c24";
    let asker = "2d8a6f41-c95e-4b37-a1d0-7e3f8b2c6a95";
    let cases = [
        (
            "a permission prompt",
            PERMISSION.to_string(),
            PROBE,
            // UserPromptSubmit, PreToolUse, PermissionRequest, Notification, PostToolUse.
            vec![Running, Running, NeedsYou, NeedsYou, Running],
        ),
        (
            "a denied permission",
            include_str!("fixtures/permission-denied.jsonl").to_string(),
            PROBE,
            // UserPromptSubmit, PreToolUse, PermissionRequest, PostToolUseFailure.
            vec![Running, Running, NeedsYou, Running],
        ),
        (
            "a permission request before its tool call",
            reordered(PERMISSION, &[0, 2, 1, 3, 4]),
            PROBE,
            // UserPromptSubmit, PermissionRequest, PreToolUse, Notification, PostToolUse.
            vec![Running, NeedsYou, NeedsYou, NeedsYou, Running],
        ),
        (
            "a permission notification before its request",
            reordered(PERMISSION, &[0, 1, 3, 2, 4]),
            PROBE,
            // UserPromptSubmit, PreToolUse, Notification, PermissionRequest, PostToolUse.
            vec![Running, Running, NeedsYou, NeedsYou, Running],
        ),
        (
            "a background agent's events around the main agent's block",
            include_str!("fixtures/background-agent.jsonl").to_string(),
            background,
            vec![
                // UserPromptSubmit, a background Agent's PreToolUse and PostToolUse.
                Running, Running, Running,
                // The main agent's Write: PreToolUse, PermissionRequest.
                Running, NeedsYou,
                // The background agent's Glob and failing Bash, each PreToolUse and its result.
                NeedsYou, NeedsYou, NeedsYou, NeedsYou,
                // Notification, then the Write's PostToolUse.
                NeedsYou, Running,
            ],
        ),
        (
            "a sandboxed command's network request",
            SANDBOX.to_string(),
            PROBE,
            // UserPromptSubmit, PreToolUse, Notification `permission_prompt` with no
            // PermissionRequest, PostToolUse, Stop.
            vec![Running, Running, NeedsYou, Running, YourTurn],
        ),
        (
            "an MCP server's request for input",
            ELICITATION.to_string(),
            PROBE,
            // UserPromptSubmit, PreToolUse, Elicitation, PostToolUse, Stop.
            vec![Running, Running, NeedsYou, Running, YourTurn],
        ),
        (
            "an elicitation before its tool call",
            reordered(ELICITATION, &[0, 2, 1, 3, 4]),
            PROBE,
            // UserPromptSubmit, the request, PreToolUse, PostToolUse, Stop.
            vec![Running, NeedsYou, NeedsYou, Running, YourTurn],
        ),
        (
            "a network request before its tool call",
            reordered(SANDBOX, &[0, 2, 1, 3, 4]),
            PROBE,
            vec![Running, NeedsYou, NeedsYou, Running, YourTurn],
        ),
        (
            "a session closed at a plan approval",
            include_str!("fixtures/closed-at-plan.jsonl").to_string(),
            plan,
            // UserPromptSubmit, PreToolUse, PermissionRequest, SessionEnd: no PostToolUse, no Stop.
            vec![Running, NeedsYou, NeedsYou, Ended],
        ),
        (
            "a question and a plan",
            include_str!("fixtures/ask-then-plan.jsonl").to_string(),
            asker,
            vec![
                // AskUserQuestion: UserPromptSubmit, PreToolUse, PermissionRequest, Notification,
                // PostToolUse.
                Running, NeedsYou, NeedsYou, NeedsYou, Running,
                // Stop: "Should I plan the fix first, or edit it directly?" A text question blocks
                // nothing.
                YourTurn,
                // UserPromptSubmit, then a Bash and a plan file, each PreToolUse and PostToolUse.
                Running, Running, Running, Running, Running,
                // ExitPlanMode: PreToolUse, PermissionRequest, Notification, PostToolUse.
                NeedsYou, NeedsYou, NeedsYou, Running,
                // An Edit, then Stop: "Fixed the install line in `README.md`."
                Running, Running, YourTurn,
            ],
        ),
    ];

    for (name, log, session, expected) in cases.into_iter().chain(permission_input_cases()) {
        let expected: Vec<Option<State>> = expected.into_iter().map(Some).collect();
        assert_eq!(states(&log, session), expected, "{name}");
    }
}

#[test]
fn a_command_that_never_reported_back_holds_no_block_in_the_next_turn() {
    let lines: Vec<&str> = include_str!("fixtures/sandbox-network.jsonl")
        .lines()
        .collect();
    let next = |line: &str| line.replace("toolu_01Pq5Rs7Tu9Vw1Xy3Za5Bc7D", "toolu_01Next");
    // The first turn's command never reports back. In the next turn, the network request lands
    // before its own command's PreToolUse.
    let log = [
        lines[0].into(),
        lines[1].into(),
        lines[2].into(),
        lines[4].into(),
        lines[0].into(),
        lines[2].into(),
        next(lines[1]),
        next(lines[3]),
    ]
    .join("\n");

    assert_eq!(states(&log, PROBE).last(), Some(&Some(Running)));
}

// Needs you across agents (danielrispler/Falinks#434, decisions 24 to 26): the four cases of danielrispler/Falinks#434's first version (B4) and
// the dead call (B3), hand-written in the day log's shapes.

/// Session `s1`'s event `name` at `at`, by subagent `agent` (`None` for its own agent), with `fields`.
fn ev(name: &str, at: u64, agent: Option<&str>, fields: serde_json::Value) -> String {
    let mut event = serde_json::json!({
        "session_id": "s1",
        "hook_event_name": name,
        "cwd": "/w",
        "prompt_id": "p1",
        "studio_received_ms": at,
    });
    if let Some(agent) = agent {
        event["agent_id"] = agent.into();
    }
    let fields = fields.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(fields);
    event.to_string()
}

/// A call `id` of `tool` with `command`, by `agent`: its `name` event at `at`.
fn call(name: &str, at: u64, agent: Option<&str>, id: &str, tool: &str, command: &str) -> String {
    let fields = serde_json::json!({"tool_name": tool, "tool_use_id": id,
        "tool_input": {"command": command}});
    ev(name, at, agent, fields)
}

/// A permission notice, which names no agent.
fn notification(at: u64) -> String {
    let fields = serde_json::json!({"notification_type": "permission_prompt"});
    ev("Notification", at, None, fields)
}

/// The permission request of `agent` for `tool` with `command`.
fn request(at: u64, agent: Option<&str>, tool: &str, command: &str) -> String {
    let fields = serde_json::json!({"tool_name": tool, "tool_input": {"command": command}});
    ev("PermissionRequest", at, agent, fields)
}

/// `s1`'s state and who blocks it, as its row names them, after each of `lines`.
fn blocks(studio: &mut Studio, lines: &[String]) -> Vec<(State, Option<Option<String>>)> {
    let blocks = lines.iter().map(|line| {
        studio.apply(line);
        let session = studio.session("s1").unwrap();
        (
            session.state,
            session.asker.as_ref().map(|a| a.agent.clone()),
        )
    });
    blocks.collect()
}

/// `s1` in a turn, with subagent `w1` started.
fn started() -> Studio {
    let mut studio = Studio::default();
    studio.apply(&ev(
        "UserPromptSubmit",
        1,
        None,
        serde_json::json!({"prompt": "Go"}),
    ));
    studio
}

const W1: Option<&str> = Some("w1");

#[test]
fn the_asker_says_what_the_session_waits_on_and_gives_only_question_text() {
    use serde_json::json;
    let questions = json!({"tool_name": "AskUserQuestion", "tool_use_id": "q",
        "tool_input": {"questions": [{"question": "Which base?", "header": "Base"}, {"question": "Which head?"}]}});
    let question = ev("PreToolUse", 3, None, questions);
    let text = Some("Which base?\nWhich head?");
    let plan = call("PreToolUse", 3, None, "p", "ExitPlanMode", "");
    let denied = ev(
        "PermissionDenied",
        2,
        None,
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "tool_use_id":"d"}),
    );
    for (lines, on, text) in [
        (vec![request(2, None, "Bash", "ls")], "permission", None),
        (vec![notification(2)], "permission", None),
        (vec![question.clone()], "question", text),
        (vec![plan.clone()], "other", None),
        (vec![ev("Elicitation", 2, None, json!({}))], "other", None),
        (vec![denied], "other", None),
        (vec![stop_asking(10), round(12, 10)], "other", None),
        // The notification can land before the call that tells us what the prompt is for.
        (vec![notification(2), question], "question", text),
        (vec![notification(2), plan], "other", None),
    ] {
        let studio = Studio::replayed(std::iter::once(prompt(1)).chain(lines.iter().cloned()));
        let asker = serde_json::to_value(&studio.session("s1").unwrap().asker).unwrap();
        assert_eq!(asker["on"], on, "{lines:?}");
        assert_eq!(
            asker.get("text"),
            text.map(|t| json!(t)).as_ref(),
            "{lines:?}"
        );
    }
}

#[test]
fn a_notice_that_could_be_several_agents_names_none_and_clears_when_all_their_calls_resolve() {
    let mut studio = started();
    let lines = [
        call("PreToolUse", 2, None, "own", "Bash", "cargo fetch"),
        call("PreToolUse", 3, W1, "w1-test", "Bash", "cargo test"),
        notification(4),
        call("PostToolUse", 5, W1, "w1-test", "Bash", "cargo test"),
        call("PostToolUse", 6, None, "own", "Bash", "cargo fetch"),
    ];

    assert_eq!(
        blocks(&mut studio, &lines),
        [
            (Running, None),
            (Running, None),
            (NeedsYou, Some(None)),
            (NeedsYou, Some(None)),
            (Running, None),
        ]
    );
}

#[test]
fn a_second_agents_notice_is_kept_while_another_agent_asks() {
    let mut studio = started();
    let lines = [
        call("PreToolUse", 2, None, "own", "Write", "probe.txt"),
        request(3, None, "Write", "probe.txt"),
        // The request's own notice.
        notification(4),
        call("PreToolUse", 5, W1, "w1-test", "Bash", "cargo test"),
        // `w1`'s prompt, which fires only a notice.
        notification(6),
        call("PostToolUse", 7, None, "own", "Write", "probe.txt"),
        call("PostToolUse", 8, W1, "w1-test", "Bash", "cargo test"),
    ];

    let states: Vec<State> = blocks(&mut studio, &lines)
        .into_iter()
        .map(|w| w.0)
        .collect();
    assert_eq!(
        states,
        [
            Running, NeedsYou, NeedsYou, NeedsYou, NeedsYou, NeedsYou, Running
        ]
    );
}

/// danielrispler/Falinks#434, decision 26: the session's open spawn of a foreground subagent waits on no permission.
#[test]
fn a_notice_does_not_wait_on_the_open_spawn_of_the_subagent_that_asks() {
    let mut studio = started();
    let w1 = Some(Some("w1".to_string()));
    let lines = [
        call("PreToolUse", 2, None, "spawn", "Agent", ""),
        call("PreToolUse", 3, W1, "w1-test", "Bash", "cargo test"),
        notification(4),
        call("PostToolUse", 5, W1, "w1-test", "Bash", "cargo test"),
    ];

    assert_eq!(
        blocks(&mut studio, &lines),
        [
            (Running, None),
            (Running, None),
            (NeedsYou, w1),
            (Running, None),
        ]
    );
}

/// danielrispler/Falinks#434, story 29: a notice that names its agent echoes only that agent's request.
#[test]
fn a_notice_naming_one_agent_is_not_taken_as_another_agents_echo() {
    let mut studio = started();
    let (w1, w2) = (Some(Some("w1".to_string())), Some(Some("w2".to_string())));
    let named = serde_json::json!({"notification_type": "permission_prompt"});
    let lines = [
        call("PreToolUse", 2, W1, "w1-test", "Bash", "cargo test"),
        call("PreToolUse", 3, Some("w2"), "w2-test", "Bash", "cargo test"),
        request(4, Some("w2"), "Bash", "cargo test"),
        ev("Notification", 5, W1, named),
        call(
            "PostToolUse",
            6,
            Some("w2"),
            "w2-test",
            "Bash",
            "cargo test",
        ),
        call("PostToolUse", 7, W1, "w1-test", "Bash", "cargo test"),
    ];

    assert_eq!(
        blocks(&mut studio, &lines),
        [
            (Running, None),
            (Running, None),
            (NeedsYou, w2.clone()),
            (NeedsYou, w2),
            (NeedsYou, w1),
            (Running, None),
        ]
    );
}

#[test]
fn a_permission_request_leaves_another_agents_notice_in_place() {
    let mut studio = started();
    let w1 = Some(Some("w1".to_string()));
    let lines = [
        call("PreToolUse", 2, W1, "w1-test", "Bash", "cargo test"),
        notification(3),
        call("PreToolUse", 4, None, "own", "Write", "probe.txt"),
        request(5, None, "Write", "probe.txt"),
        call("PostToolUse", 6, None, "own", "Write", "probe.txt"),
        call("PostToolUse", 7, W1, "w1-test", "Bash", "cargo test"),
    ];

    assert_eq!(
        blocks(&mut studio, &lines),
        [
            (Running, None),
            (NeedsYou, w1.clone()),
            (NeedsYou, w1.clone()),
            (NeedsYou, w1.clone()),
            (NeedsYou, w1),
            (Running, None),
        ]
    );
}

#[test]
fn a_permission_request_binds_only_to_its_own_agents_call() {
    let mut studio = started();
    let w1 = Some(Some("w1".to_string()));
    let lines = [
        call("PreToolUse", 2, W1, "w1-test", "Bash", "cargo test"),
        call("PreToolUse", 3, Some("w2"), "w2-test", "Bash", "cargo test"),
        request(4, W1, "Bash", "cargo test"),
        call(
            "PostToolUse",
            5,
            Some("w2"),
            "w2-test",
            "Bash",
            "cargo test",
        ),
        call("PostToolUse", 6, W1, "w1-test", "Bash", "cargo test"),
    ];

    assert_eq!(
        blocks(&mut studio, &lines),
        [
            (Running, None),
            (Running, None),
            (NeedsYou, w1.clone()),
            (NeedsYou, w1),
            (Running, None),
        ]
    );
}

#[test]
fn a_call_that_never_reported_back_holds_no_wait_past_its_sessions_turn() {
    let mut studio = started();
    let dead = Some(Some("d1".to_string()));
    let stop = |at| {
        ev(
            "Stop",
            at,
            None,
            serde_json::json!({"last_assistant_message": "Done."}),
        )
    };
    let lines = [
        // Subagent `d1`'s command, which never reports back, as `a4376`'s in the day log.
        call("PreToolUse", 2, Some("d1"), "d1-ls", "Bash", "ls"),
        // A sandboxed command's network notice, which lands before its own `PreToolUse`.
        notification(3),
        call("PreToolUse", 4, None, "own", "Bash", "cargo fetch"),
        call("PostToolUse", 5, None, "own", "Bash", "cargo fetch"),
        stop(6),
    ];

    assert_eq!(
        blocks(&mut studio, &lines),
        [
            (Running, None),
            (NeedsYou, dead.clone()),
            (NeedsYou, dead.clone()),
            (NeedsYou, dead),
            (YourTurn, None),
        ]
    );
}

/// The answer hook's `StudioAnswer` line for `line`'s call: Daniel's `answer` from the plotkeeper card
/// (danielrispler/Falinks#478).
fn card_answer(line: &str, answer: serde_json::Value) -> String {
    let mut event: serde_json::Value = serde_json::from_str(line).unwrap();
    event["studio_asked_by"] = event["hook_event_name"].clone();
    event["hook_event_name"] = "StudioAnswer".into();
    event["studio_answer"] = answer;
    event["studio_received_ms"] = (event["studio_received_ms"].as_u64().unwrap() + 1).into();
    event.to_string()
}

fn decision(decision: &str) -> serde_json::Value {
    serde_json::json!({ "decision": decision })
}

#[test]
fn a_permission_decided_on_the_card_stops_needing_you_at_once() {
    let lines: Vec<&str> = include_str!("fixtures/permission-write.jsonl")
        .lines()
        .collect();
    let allowed = card_answer(lines[2], decision("allow"));
    let log = [lines[0], lines[1], lines[2], lines[3], &allowed, lines[4]].join("\n");

    // UserPromptSubmit, PreToolUse, PermissionRequest, Notification, the card's answer, PostToolUse.
    let expected = [Running, Running, NeedsYou, NeedsYou, Running, Running].map(Some);
    assert_eq!(states(&log, PROBE), expected);

    let lines: Vec<&str> = include_str!("fixtures/permission-denied.jsonl")
        .lines()
        .collect();
    let denied = card_answer(lines[2], decision("deny"));
    let log = [lines[0], lines[1], lines[2], &denied].join("\n");
    let expected = [Running, Running, NeedsYou, Running].map(Some);
    assert_eq!(states(&log, PROBE), expected);
}

#[test]
fn a_plan_rejected_on_the_card_stops_needing_you_with_no_result() {
    let asker = "2d8a6f41-c95e-4b37-a1d0-7e3f8b2c6a95";
    let lines: Vec<&str> = include_str!("fixtures/ask-then-plan.jsonl")
        .lines()
        .collect();
    // Up to ExitPlanMode's PreToolUse, then the card's rejection: a denied call may get no result.
    let rejected = card_answer(lines[11], decision("deny"));
    let mut log = lines[..12].to_vec();
    log.push(&rejected);
    let states = states(&log.join("\n"), asker);
    assert_eq!(states[11..], [Some(NeedsYou), Some(Running)]);
}

#[test]
fn a_question_answered_on_the_card_waits_for_its_result() {
    let asker = "2d8a6f41-c95e-4b37-a1d0-7e3f8b2c6a95";
    let lines: Vec<&str> = include_str!("fixtures/ask-then-plan.jsonl")
        .lines()
        .collect();
    let answer = card_answer(
        lines[1],
        serde_json::json!({ "answers": { "Which?": "A" } }),
    );
    let log = [lines[0], lines[1], &answer].join("\n");
    // Its PostToolUse carries the answer, so it stays open until then.
    assert_eq!(states(&log, asker)[2], Some(NeedsYou));
}

/// The answer hook's `StudioWaitEnded` line for `line`'s call (#892): it stopped waiting for the card, at its
/// deadline.
fn wait_ended(line: &str) -> String {
    let mut event: serde_json::Value = serde_json::from_str(line).unwrap();
    event["studio_asked_by"] = event["hook_event_name"].clone();
    event["hook_event_name"] = "StudioWaitEnded".into();
    event["studio_wait_ended"] = "deadline".into();
    event["studio_received_ms"] = (event["studio_received_ms"].as_u64().unwrap() + 1).into();
    event.to_string()
}

/// `line` with `planFilePath` added to its plan's input, as Claude Code 2.1.326 sends a plan's permission request.
fn with_plan_file(line: &str) -> String {
    let mut event: serde_json::Value = serde_json::from_str(line).unwrap();
    event["tool_input"]["planFilePath"] = "/Users/danielrispler/.claude/plans/fix.md".into();
    event.to_string()
}

/// #892: when the answer hook gives up on the card, the plan's block still needs you, marked "stopped waiting" on the
/// session the page reads, until the call ends.
#[test]
fn a_wait_ended_marks_its_block_stopped_waiting_until_it_closes() {
    let asker = "2d8a6f41-c95e-4b37-a1d0-7e3f8b2c6a95";
    let lines: Vec<&str> = include_str!("fixtures/ask-then-plan.jsonl")
        .lines()
        .collect();
    let request = with_plan_file(lines[12]);
    let ended = wait_ended(&request);
    let mut studio = Studio::default();
    for line in &lines[..12] {
        studio.replay(line);
    }
    studio.replay(&request);
    assert_eq!(studio.session(asker).unwrap().stopped_waiting, []);
    studio.replay(&ended);
    let session = studio.session(asker).unwrap();
    assert_eq!(session.state, NeedsYou);
    let plan: serde_json::Value = serde_json::from_str(lines[11]).unwrap();
    assert_eq!(
        session.stopped_waiting,
        [studio_core::AskedCall {
            tool: "ExitPlanMode".into(),
            input: plan["tool_input"].clone(),
            agent: None,
        }]
    );
    for line in &lines[13..15] {
        studio.replay(line);
    }
    assert_eq!(studio.session(asker).unwrap().stopped_waiting, []);
}

/// #892, the core query the asks pass and the `answer` command read: where an ask's call stands, by its tool, input
/// and agent, for a plan whose ask carries `planFilePath` and for a question.
#[test]
fn an_asks_call_is_unseen_then_open_then_stopped_waiting_or_closed_by_the_card_or_the_terminal() {
    use studio_core::{AskState, Source};
    let asker = "2d8a6f41-c95e-4b37-a1d0-7e3f8b2c6a95";
    let lines: Vec<&str> = include_str!("fixtures/ask-then-plan.jsonl")
        .lines()
        .collect();
    let plan = with_plan_file(lines[12]);
    let question = lines[2].to_string();
    let allowed = card_answer(&plan, decision("allow"));
    let answered = card_answer(
        &question,
        serde_json::json!({ "answers": { "Which README section should I fix?": "Install" } }),
    );
    let (plan_ended, question_ended) = (wait_ended(&plan), wait_ended(&question));
    let seq = |range: std::ops::Range<usize>| {
        lines[range]
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    let then = |mut log: Vec<String>, more: &[&str]| {
        log.extend(more.iter().map(ToString::to_string));
        log
    };
    // Each case: the ask's line, the log replayed, and where its call stands.
    let cases: Vec<(&str, &str, Vec<String>, AskState)> = vec![
        (
            "a plan before its PreToolUse",
            &plan,
            seq(0..11),
            AskState::Unseen,
        ),
        ("a plan open", &plan, seq(0..13), AskState::Open),
        (
            "a plan the hook gave up on",
            &plan,
            then(seq(0..13), &[&plan_ended]),
            AskState::StoppedWaiting,
        ),
        (
            "a plan allowed on the card",
            &plan,
            then(seq(0..13), &[&allowed]),
            AskState::Closed(Source::Card),
        ),
        (
            "a plan approved in the terminal",
            &plan,
            seq(0..15),
            AskState::Closed(Source::Terminal),
        ),
        (
            "a question before its PreToolUse",
            &question,
            seq(0..1),
            AskState::Unseen,
        ),
        ("a question open", &question, seq(0..3), AskState::Open),
        (
            "a question the hook gave up on",
            &question,
            then(seq(0..3), &[&question_ended]),
            AskState::StoppedWaiting,
        ),
        (
            "a question answered on the card",
            &question,
            then(seq(0..3), &[&answered, lines[3], lines[4]]),
            AskState::Closed(Source::Card),
        ),
        (
            "a question answered in the terminal",
            &question,
            seq(0..5),
            AskState::Closed(Source::Terminal),
        ),
        (
            "a question its turn's end left",
            &question,
            then(seq(0..3), &[lines[5]]),
            AskState::Closed(Source::Terminal),
        ),
    ];
    for (case, ask, log, expected) in cases {
        let studio = Studio::replayed(&log);
        let ask: serde_json::Value = serde_json::from_str(ask).unwrap();
        let call = studio_core::AskedCallRef {
            tool: ask["tool_name"].as_str().unwrap(),
            input: &ask["tool_input"],
            agent: None,
        };
        let state = (studio.session(asker).unwrap()).ask_state(call, 0);
        assert_eq!(state, expected, "{case}");
    }
}

// Needs you for an extracted round (spec #967, Q39): the line the understanding layer logs when a turn's reply asks
// Daniel at least one question.

/// The studio's `StudioRound` line at `at` for `s1`'s turn that ended at `ended`, which asks 2 questions.
fn round(at: u64, ended: u64) -> String {
    serde_json::json!({ "session_id": "s1", "hook_event_name": studio_core::ROUND,
        "studio_turn": format!("s1@{ended}"), "studio_questions": 2, "studio_received_ms": at })
    .to_string()
}

/// `s1`'s prompt at `at`.
fn prompt(at: u64) -> String {
    ev(
        "UserPromptSubmit",
        at,
        None,
        serde_json::json!({"prompt": "Go"}),
    )
}

/// `s1`'s `Stop` at `at`, its reply asking.
fn stop_asking(at: u64) -> String {
    let reply = "Q1: which store? I recommend the file. Q2: keep the old one?";
    ev(
        "Stop",
        at,
        None,
        serde_json::json!({"last_assistant_message": reply}),
    )
}

/// A round's line puts its session in Needs you, its own agent asking since the line, live and after the log is
/// replayed into a fresh core; the round gives no needs-you notice of its own (its alert is the `Stop`'s, retitled).
#[test]
fn a_rounds_line_makes_its_session_need_you_live_and_after_a_replay() {
    let lines = [prompt(1), stop_asking(10), round(12, 10)];
    let mut studio = Studio::default();

    assert_eq!(
        blocks(&mut studio, &lines),
        [(Running, None), (YourTurn, None), (NeedsYou, Some(None)),]
    );
    assert_eq!(
        studio.session("s1").unwrap().asker.as_ref().unwrap().since,
        12
    );
    assert_eq!(live(&lines.join("\n")), []);
    let replayed = Studio::replayed(&lines);
    assert_eq!(replayed.session("s1").unwrap().state, NeedsYou);
}

/// A row of `a_rounds_block_closes_on_daniels_next_prompt_and_a_newer_round_replaces_it`: its case, the lines after the
/// first turn, and `s1`'s state and since when it is asked.
type RoundBlockRow = (&'static str, Vec<String>, State, Option<u64>);

/// The rows of `a_rounds_block_closes_on_daniels_next_prompt_and_a_newer_round_replaces_it`.
fn round_block_rows() -> Vec<RoundBlockRow> {
    let woken =
        serde_json::json!({ "prompt": crate::common::task_notification("a1", "completed") });
    let wake_up = || ev("UserPromptSubmit", 20, None, woken.clone());
    let done = ev(
        "Stop",
        30,
        None,
        serde_json::json!({"last_assistant_message": "Done."}),
    );
    // The next turn's first step, which takes the prompts queued in the turn before.
    let next = ev(
        "PreToolUse",
        35,
        None,
        serde_json::json!({"tool_name": "Read", "tool_input": {}, "tool_use_id": "r9", "prompt_id": "p2"}),
    );
    let queued = || vec![round(12, 10), wake_up(), prompt(25), done.clone()];
    vec![
        // A prompt of Daniel's queued for the next turn answers the wake-up turn's round too, whichever comes first: the
        // round's line or the next turn.
        (
            "Daniel's prompt queued in the wake-up turn, then its round's line",
            [queued(), vec![round(32, 30)]].concat(),
            YourTurn,
            None,
        ),
        (
            "Daniel's prompt queued in the wake-up turn, its round's line, then the next turn",
            [queued(), vec![round(32, 30), next.clone()]].concat(),
            Running,
            None,
        ),
        (
            "Daniel's prompt queued in the wake-up turn, the next turn, then its round's line",
            [queued(), vec![next, round(36, 30)]].concat(),
            Running,
            None,
        ),
        (
            "the next prompt",
            vec![round(12, 10), prompt(20)],
            Running,
            None,
        ),
        (
            "a wake-up",
            vec![round(12, 10), wake_up()],
            NeedsYou,
            Some(12),
        ),
        (
            "the end of the turn a wake-up opened",
            vec![round(12, 10), wake_up(), done.clone()],
            NeedsYou,
            Some(12),
        ),
        (
            "Daniel's prompt queued in the wake-up turn",
            vec![round(12, 10), wake_up(), prompt(25)],
            Running,
            None,
        ),
        (
            "Daniel's prompt after the wake-up turn's end",
            vec![round(12, 10), wake_up(), done.clone(), prompt(40)],
            Running,
            None,
        ),
        (
            "the wake-up turn's round",
            vec![round(12, 10), wake_up(), done, round(32, 30)],
            NeedsYou,
            Some(32),
        ),
        (
            "the next turn's round",
            vec![round(12, 10), prompt(20), stop_asking(30), round(32, 30)],
            NeedsYou,
            Some(32),
        ),
        (
            "a newer round of the same turn",
            vec![round(12, 10), round(15, 10)],
            NeedsYou,
            Some(15),
        ),
        (
            "a late line of a turn a prompt followed",
            vec![prompt(20), stop_asking(30), round(32, 10)],
            YourTurn,
            None,
        ),
    ]
}

/// A round's block closes on Daniel's next prompt (spec #967, Q18) and stays through a worker's wake-up and the end of
/// the turn it opened (spec #998), and a newer round's line replaces it; a line that lands after the turn it names was
/// followed by a prompt opens none. A row is the lines after a first turn, which spawned worker `a1`, ended at 10, and
/// `s1`'s state and since when it is asked, live and replayed.
#[test]
fn a_rounds_block_closes_on_daniels_next_prompt_and_a_newer_round_replaces_it() {
    for (case, after, state, since) in round_block_rows() {
        let spawned = serde_json::json!({"tool_name": "Agent", "tool_input": {},
            "tool_use_id": "toolu_a1", "tool_response": {"agentId": "a1"}});
        let mut lines = vec![
            prompt(1),
            ev("PostToolUse", 5, None, spawned),
            stop_asking(10),
        ];
        lines.extend(after);
        let mut studio = Studio::default();
        lines.iter().for_each(|line| drop(studio.apply(line)));
        for studio in [studio, Studio::replayed(&lines)] {
            let session = studio.session("s1").unwrap();
            let asked = session.asker.as_ref().map(|a| a.since);
            assert_eq!((session.state, asked), (state, since), "{case}");
        }
    }
}

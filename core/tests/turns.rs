//! Seam 1 (danielrispler/Falinks#434, Testing Decisions) for turns (danielrispler/Falinks#434, decisions 3 to 7): a turn is keyed by Claude
//! Code's prompt id. Two fixtures are cut from the checkpoint day (danielrispler/Falinks#370): the wake-up turn of session
//! 2afc85f5 and the prompt Daniel queued during it, and the Esc in session 5bb84a4a.

use serde_json::{Value, json};
use studio_core::{CardRequest, Change, Output, Purpose, State, Studio};

use crate::common;
use State::{NeedsYou, Running, YourTurn};

/// Lines 1297 to 1329 of the day, session 2afc85f5 only: its worker's handback (lines 1 to 5), the
/// wake-up (line 6) and its step, the prompt Daniel queued (line 9, the running turn's prompt id),
/// the wake-up turn's `Stop` (line 10), then the queued prompt's steps (lines 11 to 14, a new prompt
/// id and no prompt event of their own) and its `Stop` (line 15).
const QUEUED: &str = include_str!("fixtures/queued-prompt.jsonl");
const QUEUED_SESSION: &str = "2afc85f5-22b5-4ffc-b65e-ab6d69faf302";

/// Lines 923 to 970 of the day, session 5bb84a4a only: a prompt and its steps, a command Daniel
/// interrupted with Esc (line 20, no result and no `Stop`), his next prompt (line 21, still the
/// interrupted turn's prompt id), and the next turn's step (lines 22 and 23, a new prompt id) and
/// `Stop` (line 24).
const ESC: &str = include_str!("fixtures/interrupt-by-esc.jsonl");
const ESC_SESSION: &str = "5bb84a4a-6f08-46b4-8329-b0b88df06518";

/// The session's state after each line of `log`, replayed.
fn states(log: &str, session: &str) -> Vec<State> {
    let states = common::states(log, session);
    states
        .into_iter()
        .map(|s| s.expect("the session"))
        .collect()
}

fn received(line: &str) -> u64 {
    let event: Value = serde_json::from_str(line).unwrap();
    event["studio_received_ms"].as_u64().unwrap()
}

/// What the fingerprint finds at each look: a change, so every turn end makes a card.
fn found() -> Change {
    Change {
        base: Default::default(),
        head: None,
    }
}

/// The session's looks and card requests when the lines of `log` arrive live, each look finding
/// `found`: each look as its line number and purpose.
fn live(log: &str, session: &str) -> (Vec<(usize, Purpose)>, Vec<CardRequest>) {
    let mut studio = Studio::default();
    let mut looks = Vec::new();
    let mut cards = Vec::new();
    for (index, line) in log.lines().enumerate() {
        let outputs = common::apply_looking(&mut studio, line, |look| {
            if look.key == session {
                looks.push((index + 1, look.purpose));
            }
            Some(found())
        });
        for output in outputs {
            if let Output::Card(request) = output {
                cards.push(request);
            }
        }
    }
    (looks, cards)
}

#[test]
fn a_queued_prompt_runs_as_its_own_turn_after_the_one_it_was_typed_in() {
    let expected = [
        // The worker's steps, the previous turn's `Stop`, the worker's handback.
        Running, Running, YourTurn, YourTurn, YourTurn,
        // The wake-up, its step, the queued prompt, the wake-up turn's `Stop`.
        Running, Running, Running, Running, YourTurn,
        // The queued prompt's steps, then its `Stop`.
        Running, Running, Running, Running, YourTurn,
    ];

    assert_eq!(states(QUEUED, QUEUED_SESSION), expected);
}

#[test]
fn a_queued_prompts_text_is_the_prompt_of_the_turn_it_starts() {
    let lines: Vec<&str> = QUEUED.lines().collect();
    let texts = |upto: usize| {
        let studio = Studio::replayed(&lines[..upto]);
        let session = studio.session(QUEUED_SESSION).unwrap();
        let prompts = session.prompts.iter().map(|p| p.text.clone());
        prompts.collect::<Vec<String>>()
    };
    let wake_up = r#"<agent-message from="aaf57a4236e21f65b">…</agent-message>"#;
    let queued = r#"<pasted_content id="8720">…</pasted_content id="8720">"#;

    // Up to the wake-up turn's `Stop`, the queued prompt is not that turn's.
    assert_eq!(texts(10), [wake_up]);
    assert_eq!(texts(11), [wake_up, queued]);

    // The wake-up turn's card belongs to no prompt of Daniel's; the queued turn's to his queued one.
    let (_, cards) = live(QUEUED, QUEUED_SESSION);
    let prompts: Vec<(u64, Option<u64>)> = cards
        .iter()
        .map(|c| (c.id.rsplit('@').next().unwrap().parse().unwrap(), c.prompt))
        .collect();
    assert_eq!(
        prompts,
        [
            // The turn before, whose prompt is not in the cut.
            (received(lines[2]), None),
            // The wake-up turn's `Stop` gives two cards: the worker's end card first, since the
            // `Stop` lists it no longer and its spawn is not in the cut (danielrispler/plotkeeper#67).
            // It belongs to the turn it was first seen in.
            (received(lines[9]), Some(received(lines[0]))),
            (received(lines[9]), None),
            (received(lines[14]), Some(received(lines[8]))),
        ]
    );
}

#[test]
fn an_interrupted_turn_ends_at_the_next_turns_first_event_with_its_own_card() {
    let lines: Vec<&str> = ESC.lines().collect();

    let (looks, cards) = live(ESC, ESC_SESSION);

    // The prompt's base, the interrupted turn's end at the next turn's first step, and its `Stop`.
    assert_eq!(
        looks,
        [
            (1, Purpose::Base),
            (22, Purpose::TurnEnd),
            (24, Purpose::TurnEnd)
        ]
    );
    let prompts: Vec<Option<u64>> = cards.iter().map(|c| c.prompt).collect();
    // The prompt typed after Esc is the next turn's.
    assert_eq!(
        prompts,
        [Some(received(lines[0])), Some(received(lines[20]))]
    );
    assert_eq!(
        states(ESC, ESC_SESSION),
        vec![Running; 23]
            .into_iter()
            .chain([YourTurn])
            .collect::<Vec<_>>()
    );
}

#[test]
fn an_idle_prompt_with_no_agent_ends_an_interrupted_turn() {
    let lines: Vec<&str> = ESC.lines().collect();
    let mut idle: Value = serde_json::from_str(lines[19]).unwrap();
    for key in ["tool_name", "tool_input", "tool_use_id", "effort"] {
        idle.as_object_mut().unwrap().remove(key);
    }
    idle["hook_event_name"] = json!("Notification");
    idle["notification_type"] = json!("idle_prompt");
    idle["studio_received_ms"] = json!(received(lines[19]) + 60_000);
    let log = [lines[..20].join("\n"), idle.to_string()].join("\n");

    let (looks, cards) = live(&log, ESC_SESSION);

    assert_eq!(states(&log, ESC_SESSION).last(), Some(&YourTurn));
    assert_eq!(looks.last(), Some(&(21, Purpose::TurnEnd)));
    assert_eq!(cards.len(), 1);
}

/// The session's turns after `log`, as each one's prompt and whether a wake-up opened it.
fn opened(log: &str) -> Vec<(String, bool)> {
    let lines: Vec<&str> = log.lines().collect();
    let studio = Studio::replayed(&lines);
    let session = studio.session(QUEUED_SESSION).unwrap();
    (session.turns.iter())
        .map(|t| (t.prompt.clone(), t.wake_up))
        .collect()
}

/// danielrispler/plotkeeper#675: a queued prompt's turn is marked by who sent it, a wake-up's or
/// Daniel's, as a prompt that opens its turn is. Daniel's is named by its prompt's first line once
/// every pasted-content tag (#824) and Herdr tag (spec #967) is removed, a wake-up's by the worker
/// that returned.
#[test]
fn a_queued_prompt_marks_and_names_the_turn_it_starts() {
    let queued = r#"<pasted_content id=\"8720\">…</pasted_content id=\"8720\">"#;
    let rows = [
        // The fixture's own prompt.
        ("a one-line paste", queued, "…", false),
        (
            "a paste over several lines",
            r#"<pasted_content id=\"6286\">\n\n  First pasted line\nsecond\n</pasted_content id=\"6286\">"#,
            "First pasted line",
            false,
        ),
        (
            "typed text before the paste",
            r#"\nLook at this:\n<pasted_content id=\"7\">pasted</pasted_content id=\"7\">"#,
            "Look at this:",
            false,
        ),
        (
            "a paste inside a typed line",
            r#"Fix <pasted_content id=\"7\">the bug</pasted_content id=\"7\"> now"#,
            "Fix the bug now",
            false,
        ),
        (
            "an empty paste",
            r#"<pasted_content id=\"3\"></pasted_content id=\"3\">"#,
            "Pasted text",
            false,
        ),
        (
            "a paste of blank lines",
            r#"<pasted_content id=\"3\">\n \n</pasted_content id=\"3\">"#,
            "Pasted text",
            false,
        ),
        // A reply Herdr's `hc send` typed in (spec #967).
        (
            "Herdr's tags",
            r#"<hc from=\"t12\">Q6: yes</hc>"#,
            "Q6: yes",
            false,
        ),
        (
            "Herdr's tags around lines",
            r#"<hc from=\"t12\">\nQ6: (b), with a .bak\nQ7: a <b> tag</hc>"#,
            "Q6: (b), with a .bak",
            false,
        ),
        (
            "a wake-up",
            r#"<agent-message from=\"aaf57a4236e21f65b\">…</agent-message>"#,
            "worker ",
            true,
        ),
    ];
    for (case, prompt, line, woken) in rows {
        let log = QUEUED.replacen(queued, prompt, 1);
        assert!(log.contains(prompt), "{case}");

        let turns = opened(&log);

        // The turn before has no prompt in the cut; the wake-up turn is marked either way.
        assert_eq!(turns.len(), 3, "{case}");
        assert!(turns[1].1, "{case}");
        // The turn the queued prompt starts.
        assert_eq!(turns[2].1, woken, "{case}");
        if woken {
            assert!(turns[2].0.starts_with(line), "{case}: {turns:?}");
        } else {
            assert_eq!(turns[2].0, line, "{case}");
        }
    }
}

/// danielrispler/plotkeeper#675: a queued wake-up's turn names the worker that returned even when the running turn's own step
/// came between, which clears the row's "returned" before the turn the wake-up starts.
#[test]
fn a_queued_wake_up_names_its_worker_after_a_step_of_the_turn_it_was_queued_in() {
    let wake_up = r#"<agent-message from=\"aaf57a4236e21f65b\">…</agent-message>"#;
    let queued = r#"<pasted_content id=\"8720\">…</pasted_content id=\"8720\">"#;
    let woken = QUEUED.replacen(queued, wake_up, 1);
    let mut lines: Vec<&str> = woken.lines().collect();
    // The running turn's own step (line 7's), after the wake-up was queued and before that turn's `Stop`.
    let own_step = lines[6].replace("1793387634301", "1793387650000");
    lines.insert(9, &own_step);

    let wakes = opened(&lines.join("\n"));

    assert_eq!(wakes.len(), 3);
    assert!(wakes[2].1, "{wakes:?}");
    assert!(wakes[2].0.starts_with("worker "), "{wakes:?}");
}

const LATE: &str = "7d0e4c52-1b3a-4f86-9e27-5a8c6b1d0f43";

/// A line of session `LATE` at `at`, under prompt `id`.
fn under(id: &str, name: &str, at: u64, extra: Value) -> String {
    let mut base = common::base(LATE, name, "/w/repo", at);
    base["prompt_id"] = id.into();
    common::with(base, extra)
}

fn prompted(id: &str, at: u64) -> String {
    under(
        id,
        "UserPromptSubmit",
        at,
        json!({ "prompt": format!("Go {id}.") }),
    )
}

fn called(id: &str, name: &str, at: u64, (tool, file): (&str, &str)) -> String {
    let call =
        json!({ "tool_name": tool, "tool_use_id": file, "tool_input": { "file_path": file } });
    under(id, name, at, call)
}

/// Session `LATE` after `lines`, taken live, once a replay of them is checked to give the same.
fn taken(case: &str, lines: &[String]) -> Studio {
    let mut studio = Studio::default();
    for line in lines {
        common::apply_looking(&mut studio, line, |_| None);
    }
    let seen = |studio: &Studio| {
        let session = studio.session(LATE).unwrap();
        let rows = session.ledger.rows().to_vec();
        (
            session.state,
            session.turns.clone(),
            session.agent.last_touch.clone(),
            rows,
        )
    };
    assert_eq!(seen(&studio), seen(&Studio::replayed(lines)), "{case}");
    studio
}

/// What a late line may not move, and what it may add to: the session's state, its folder, the file of its step, and
/// each turn's prompt and reply.
type Shown<'a> = (State, &'a str, &'a str, Vec<(&'a str, &'a str)>);

/// #1601: the hooks are async, so a line of an earlier prompt can land once the next prompt's turn runs, or after it
/// ended. It starts no turn and ends none, and what it reports goes to its own turn.
#[test]
#[allow(clippy::too_many_lines, reason = "one table of late lines")]
fn a_late_line_of_an_earlier_prompt_starts_no_turn_and_ends_none() {
    let old = ("Read", "/w/repo/a");
    let step = called("p2", "PreToolUse", 5, ("Edit", "/w/repo/b"));
    let running = vec![
        prompted("p1", 1),
        called("p1", "PreToolUse", 2, old),
        prompted("p2", 4),
        step.clone(),
    ];
    let and = |lines: &[String], more: &[String]| [lines, more].concat();
    let moved = |line: String| {
        let line: Value = serde_json::from_str(&line).unwrap();
        common::with(line, json!({ "cwd": "/w/other" }))
    };
    let said = |id: &str, at: u64, reply: &str| {
        let fields = json!({ "last_assistant_message": reply, "background_tasks": [] });
        under(id, "Stop", at, fields)
    };
    let idle = json!({ "notification_type": "idle_prompt" });
    let notice = |id: &str, at: u64| {
        let fields = json!({ "notification_type": "permission_prompt" });
        under(id, "Notification", at, fields)
    };
    let asked = |name: &str, at: u64| {
        let questions = json!({ "questions": [{ "question": "Which?" }] });
        let call =
            json!({ "tool_name": "AskUserQuestion", "tool_use_id": "q", "tool_input": questions });
        under("p1", name, at, call)
    };
    let command = json!({ "tool_name": "Bash", "tool_use_id": "x", "tool_input": { "command": "x" }, "reason": "No." });
    let asks_leave = under("p1", "PermissionRequest", 6, command.clone());
    let blocked = under("p2", "PermissionDenied", 6, command.clone());
    let (p1, p2) = (("Go p1.", ""), ("Go p2.", ""));
    let rows: Vec<(&str, Vec<String>, Shown)> = vec![
        (
            "a result",
            and(&running, &[called("p1", "PostToolUse", 6, old)]),
            (Running, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "a call that ran in another folder",
            and(
                &running,
                &[moved(called("p1", "PreToolUse", 6, ("Read", "/w/repo/c")))],
            ),
            (Running, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "its end, whose reply is its own turn's",
            and(&running, &[said("p1", 6, "Did p1.")]),
            (Running, "/w/repo", "b", vec![("Go p1.", "Did p1."), p2]),
        ),
        (
            "an end with a reply does not give it to the running turn",
            and(&running, &[said("p1", 6, "Did p1."), said("p2", 7, "")]),
            (YourTurn, "/w/repo", "b", vec![("Go p1.", "Did p1."), p2]),
        ),
        (
            "a call while the running turn's blocked command waits",
            and(
                &running,
                &[
                    blocked,
                    called("p1", "PreToolUse", 7, ("Read", "/w/repo/c")),
                ],
            ),
            (NeedsYou, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "a question's call whose result never lands",
            and(&running, &[asked("PreToolUse", 6)]),
            (Running, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "a permission request",
            and(&running, &[asks_leave]),
            (Running, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "a command auto mode blocked",
            and(
                &running,
                &[under("p1", "PermissionDenied", 6, command.clone())],
            ),
            (Running, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "a question's call that lands after its result",
            [
                &running[..2],
                &[asked("PostToolUse", 3)],
                &running[2..],
                &[asked("PreToolUse", 6)],
            ]
            .concat(),
            (Running, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "a call whose result never lands, before the running turn's permission notice",
            and(
                &running,
                &[
                    called("p1", "PreToolUse", 6, ("Read", "/w/repo/c")),
                    notice("p2", 7),
                    called("p2", "PostToolUse", 8, ("Edit", "/w/repo/b")),
                ],
            ),
            (Running, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "a permission notice, which may be of a worker that still runs",
            and(&running, &[notice("p1", 6)]),
            (NeedsYou, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "an MCP server's question",
            and(&running, &[under("p1", "Elicitation", 6, json!({}))]),
            (Running, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "its idle notice",
            and(&running, &[under("p1", "Notification", 6, idle)]),
            (Running, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "a result once the next turn ended",
            and(
                &running,
                &[
                    said("p2", 6, "Did p2."),
                    called("p1", "PostToolUse", 7, old),
                ],
            ),
            (YourTurn, "/w/repo", "b", vec![p1, ("Go p2.", "Did p2.")]),
        ),
        (
            "a prompt once the next turn ended",
            and(&running, &[said("p2", 6, "Did p2."), prompted("p1", 7)]),
            (YourTurn, "/w/repo", "b", vec![p1, ("Go p2.", "Did p2.")]),
        ),
        (
            "the prompt of a turn that opened on its step",
            and(&running[1..], &[prompted("p1", 6)]),
            (Running, "/w/repo", "b", vec![p1, p2]),
        ),
        (
            "a prompt queued in it names the turn it started",
            vec![
                prompted("p1", 1),
                step.clone(),
                under("p1", "UserPromptSubmit", 6, json!({ "prompt": "Queued." })),
            ],
            (Running, "/w/repo", "b", vec![p1, ("Queued.", "")]),
        ),
        // As before #1601: a prompt with the last turn's own id.
        (
            "the last turn's prompt sent again after it ended opens a turn",
            and(&running, &[said("p2", 6, "Did p2."), prompted("p2", 7)]),
            (Running, "/w/repo", "b", vec![p1, ("Go p2.", "Did p2."), p2]),
        ),
    ];
    let mut wrong = Vec::new();
    for (case, lines, want) in &rows {
        let studio = taken(case, lines);
        let session = studio.session(LATE).unwrap();
        let step = session.agent.last_step.as_ref().unwrap();
        let turns = session.turns.iter();
        let shown = (
            session.state,
            session.cwd.as_str(),
            step.detail.as_deref().unwrap_or_default(),
            turns
                .map(|t| (t.prompt.as_str(), t.reply.as_str()))
                .collect(),
        );
        if shown != *want {
            wrong.push(format!("{case}: {shown:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// #1601's sequence: a late call and its result are of their own turn, whichever lands first, and the agent stays on the
/// file it edited since.
#[test]
fn a_late_call_is_its_own_turns_and_leaves_the_agent_on_its_file() {
    let edit = ("Edit", "/w/repo/b");
    let (old, unseen) = (("Read", "/w/repo/a"), ("Read", "/w/repo/d"));
    let question = json!({ "tool_name": "AskUserQuestion", "tool_use_id": "q",
        "tool_input": { "questions": [{ "question": "Which?" }] } });
    let lines = [
        prompted("p1", 1),
        called("p1", "PreToolUse", 2, old),
        prompted("p2", 3),
        called("p2", "PostToolUse", 4, edit),
        called("p1", "PostToolUse", 5, old),
        called("p1", "PostToolUse", 6, unseen),
        under("p1", "PreToolUse", 7, question),
        called("p2", "PostToolUse", 8, ("Read", "/w/repo/c")),
    ];

    let studio = taken("late calls", &lines);

    let session = studio.session(LATE).unwrap();
    assert_eq!(session.turns.len(), 2);
    let on = session.agent.last_touch.as_ref().unwrap();
    assert_eq!((on.path.as_str(), on.changed), (edit.1, true));
    for (_, call) in [old, unseen] {
        let row = session.ledger.row(None, call).unwrap();
        assert_eq!((row.turn, row.outcome.is_some()), (Some(0), true), "{call}");
    }
    assert_eq!(session.questions[0].turn, Some(0));
}

/// #1601: a late prompt's place is before the later turns' prompts, as the last of Daniel's is the one a card is on.
#[test]
fn a_late_prompt_is_not_the_latest() {
    let lines = [
        called("p1", "PreToolUse", 1, ("Read", "/w/repo/a")),
        prompted("p2", 2),
        prompted("p1", 3),
    ];

    let studio = taken("a late prompt", &lines);

    let prompts = studio.session(LATE).unwrap().prompts.iter();
    let prompts: Vec<_> = prompts.map(|p| (p.text.as_str(), p.turn)).collect();
    assert_eq!(prompts, [("Go p1.", Some(0)), ("Go p2.", Some(1))]);
}

/// #1601: Daniel's prompt queued in a turn, whose line lands once the turn it started runs, still does what a prompt does:
/// it starts planning and answers the round.
#[test]
fn a_queued_prompt_that_lands_late_starts_planning_and_answers_the_round() {
    let step = |at: u64| called("p2", "PreToolUse", at, ("Read", "/w/repo/a"));
    let round = json!({ "studio_turn": format!("{LATE}@2"), "studio_questions": 1 });
    let mut lines = vec![
        prompted("p1", 1),
        under("p1", "Stop", 2, json!({})),
        common::event(LATE, studio_core::ROUND, "/w/repo", 3, round),
        step(4),
    ];
    let shown = |lines: &[String]| {
        let studio = taken("a queued prompt", lines);
        let session = studio.session(LATE).unwrap();
        (
            session.state,
            session.work.planning.is_some(),
            session.turns.len(),
        )
    };
    assert_eq!(shown(&lines), (NeedsYou, false, 2));

    lines.push(under(
        "p1",
        "UserPromptSubmit",
        5,
        json!({ "prompt": "/grilling 12" }),
    ));

    assert_eq!(shown(&lines), (Running, true, 2));

    // A round of the turn it started came after it, so it is no answer to that.
    let round = json!({ "studio_turn": format!("{LATE}@5"), "studio_questions": 1 });
    let own = [
        prompted("p1", 1),
        step(4),
        under("p2", "Stop", 5, json!({})),
        common::event(LATE, studio_core::ROUND, "/w/repo", 6, round),
        under(
            "p1",
            "UserPromptSubmit",
            7,
            json!({ "prompt": "/grilling 12" }),
        ),
    ];
    assert_eq!(shown(&own), (NeedsYou, true, 2));
}

/// #1601: a late line, in a folder the running turn has not touched, has no worktree looked at, and its end makes no card.
#[test]
fn a_late_line_has_no_worktree_looked_at() {
    let elsewhere = |line: String| line.replace("/w/repo", "/w/other");
    let log = [
        prompted("p1", 1),
        prompted("p2", 2),
        elsewhere(called("p1", "PostToolUse", 3, ("Read", "/w/repo/a"))),
        elsewhere(under("p1", "Stop", 4, json!({}))),
        under("p2", "Stop", 5, json!({})),
    ];

    let (looks, cards) = live(&log.join("\n"), LATE);

    let ends = [(2, Purpose::TurnEnd), (5, Purpose::TurnEnd)];
    assert_eq!(looks, [&[(1, Purpose::Base)][..], &ends].concat());
    assert_eq!(cards.len(), 2);
}

/// #1601: the hook takes a late line for a turn of its own, so its start trees are no turn's, and its end trees are those
/// of the turn it took it to end, the running one, which keeps them until a later end. A worker a late spawn names first
/// is of the turn that spawned it.
#[test]
fn a_late_lines_end_trees_are_the_running_turns_and_its_worker_is_its_own_turns() {
    let tree = |line: String, start: &str, end: &str| {
        let root = |tree: &str| json!({ "/w/repo": tree });
        let line = serde_json::from_str(&line).unwrap();
        common::with(
            line,
            json!({ "studio_turn_start": root(start), "studio_turn_end": root(end) }),
        )
    };
    let spawn = json!({ "tool_name": "Agent", "tool_use_id": "spawn", "tool_input": { "description": "Look" },
        "tool_response": { "agentId": "w1", "isAsync": true } });
    let mut lines = vec![
        tree(prompted("p1", 1), "t1", "none"),
        tree(prompted("p2", 2), "t2", "t2"),
        tree(under("p1", "PostToolUse", 3, spawn), "late", "late").replace("/w/repo", "/w/side"),
        tree(under("p1", "Stop", 4, json!({})), "late", "late"),
    ];

    let studio = taken("late trees", &lines);

    assert_eq!(studio.turn_trees(LATE, 1, "/w/side"), None);
    let trees = |studio: &Studio, turn| studio.turn_trees(LATE, turn, "/w/repo").unwrap();
    assert_eq!(trees(&studio, 0), ("t1".into(), Some("t2".into())));
    // The running turn's diff goes on to its live tree.
    assert_eq!(trees(&studio, 1), ("t2".into(), None));
    let worker = studio.session(LATE).unwrap().subagent("w1").unwrap();
    assert_eq!(worker.turn, Some(0));

    let bare = [&lines[..], &[under("p2", "Stop", 5, json!({}))]].concat();
    let ended = taken("late trees, then an end with none", &bare);
    assert_eq!(trees(&ended, 1), ("t2".into(), Some("late".into())));

    let end = under(
        "p2",
        "Stop",
        5,
        json!({ "studio_turn_end": { "/w/repo": "t3" } }),
    );
    lines.push(end);
    // A line that lands once the running turn ended says nothing of its trees.
    lines.push(tree(
        called("p1", "PostToolUse", 6, ("Read", "/w/repo/a")),
        "later",
        "later",
    ));
    let ended = taken("late trees after the end", &lines);
    assert_eq!(trees(&ended, 1), ("t2".into(), Some("t3".into())));
}

/// #1601: agy's ids count steps, which `/rewind` takes back, and Qwen Code's count prompts, so a new prompt can carry an
/// earlier turn's id: it still opens its turn, though the turn before never ended.
#[test]
fn a_prompt_of_an_agent_that_repeats_ids_opens_a_turn_with_an_earlier_ones() {
    let agy = |steps: u64, at: u64| {
        json!({ "conversationId": LATE, "hookEventName": "PreInvocation", "cwd": "/w/repo", "modelName": "m",
            "invocationNum": 0, "initialNumSteps": steps, "lastUserInput": "go", "studio_received_ms": at })
        .to_string()
    };
    let qwen = |count: u64, at: u64| {
        let id = format!("{LATE}########{count}");
        let fields = json!({ "prompt": "go", "studio_agent": "qwen" });
        under(&id, "UserPromptSubmit", at, fields)
    };
    for (agent, lines) in [
        ("agy", [agy(1, 1), agy(5, 2), agy(9, 3), agy(5, 4)]),
        ("qwen", [qwen(0, 1), qwen(1, 2), qwen(2, 3), qwen(1, 4)]),
    ] {
        let studio = taken(agent, &lines);
        let session = studio.session(LATE).unwrap();
        assert_eq!(session.capabilities.agent, agent);
        assert_eq!(session.turns.len(), 4, "{agent}");
    }
}

//! The Codex adapter (#359; spec #320, Harnesses): Codex's hook payloads replayed into sessions,
//! turns and tools.
//!
//! `fixtures/codex/run.jsonl` is built from Codex's hook docs (https://learn.chatgpt.com/docs/hooks,
//! read 2026-11-23), not from a real run: the common fields, each event's own fields and the tool
//! names (`Bash`, `apply_patch`, `mcp__…`) are the docs'; the ids, the `tool_response` values and the
//! rollout path are made up, since the docs give no example of them. Two sessions run at once.

use crate::common;
use serde_json::{Value, json};
use studio_core::{CODEX_CAPABILITIES, Kind, Parent, State, Studio};

const RUN: &str = include_str!("fixtures/codex/run.jsonl");
const TRIAL: &str = include_str!("fixtures/codex/trial.jsonl");
const FIRST: &str = "thr_7f3c2a";
const SECOND: &str = "thr_9b41d0";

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

    let first = studio.session(FIRST).expect("the first Codex session");
    assert_eq!(first.capabilities, CODEX_CAPABILITIES);
    assert_eq!(first.capabilities.agent, "codex");
    assert_eq!(first.model.as_deref(), Some("gpt-5.5-codex"));
    assert_eq!(first.permission_mode.as_deref(), Some("default"));
    assert_eq!(first.pid, Some(4242));
    assert_eq!(
        first.turns[0].message.as_deref(),
        Some("hello.txt now says hello, world.")
    );
    let check = first.ledger.row(None, "call_1").unwrap();
    assert_eq!(check.command.as_deref(), Some("cat hello.txt"));

    let second = studio.session(SECOND).expect("the second Codex session");
    assert_eq!(second.capabilities, CODEX_CAPABILITIES);
    assert_eq!(second.turns.len(), 1);
    assert_eq!(second.turns[0].prompt, "What does this repo do?");
    assert_eq!(second.state, State::YourTurn);
    assert_eq!(
        calls(&studio, SECOND),
        [(
            "call_b1".into(),
            "mcp__filesystem__read_file".into(),
            Some(0)
        )]
    );
    assert!(studio.agy_drift().is_empty(), "{:?}", studio.agy_drift());
}

/// Wave 1's trial (#369): a Codex TUI turn that ran `calc.py`, patched it and ran it again, as Codex
/// sent its lines (`fixtures/codex/trial.jsonl`, the trial's folder written `/w/trial`). Its
/// summary said nothing was recorded, as Codex recorded no turn trees (#426).
#[test]
fn a_codex_turn_that_patches_a_file_lists_it_and_its_summarys_facts_carry_it() {
    let (listed, carried) = common::trial_files(
        TRIAL,
        ("UserPromptSubmit", "Stop"),
        ("/w/trial", &["calc.py"]),
    );
    assert_eq!(listed, ["calc.py"]);
    assert_eq!(carried, Some(vec!["calc.py".to_owned()]));
}

/// The studio after a Codex turn in folder `cwd` whose one call, `p-1`, is `patch`.
fn patched(cwd: &str, patch: &str) -> Studio {
    let call = |name: &str, at: u64| {
        let mut base = common::base(FIRST, name, cwd, at);
        base["studio_agent"] = "codex".into();
        base["turn_id"] = "t-1".into();
        let input = json!({ "command": patch });
        let extra = json!({ "prompt": "Go.", "tool_name": "apply_patch", "tool_use_id": "p-1", "tool_input": input });
        common::with(base, extra)
    };
    let lines = [
        ("UserPromptSubmit", 1),
        ("PreToolUse", 2),
        ("PostToolUse", 3),
    ];
    Studio::replayed(lines.map(|(name, at)| call(name, at)))
}

/// #1784: a row is what a patch does, its folder, its lines, the files its call is on and what its step says.
#[test]
fn a_patch_is_on_every_file_it_names_and_its_step_names_them() {
    let four = "*** Begin Patch\n*** Update File: app.ts\n@@\n-a\n+b\n*** Add File: src/new.ts\n+x\n\
        *** Update File: old.ts\n*** Move to: lib/moved.ts\n@@\n-a\n+b\n*** Delete File: gone.ts\n*** End Patch";
    let rows: [(&str, &str, &str, &[&str], &str); 10] = [
        (
            "changes a file",
            "/w/repo",
            "*** Begin Patch\n*** Update File: app.ts\n@@\n-a\n+b\n*** End Patch",
            &["/w/repo/app.ts"],
            "app.ts",
        ),
        (
            "changes, adds, moves and deletes files",
            "/w/repo",
            four,
            &[
                "/w/repo/app.ts",
                "/w/repo/src/new.ts",
                "/w/repo/old.ts",
                "/w/repo/lib/moved.ts",
                "/w/repo/gone.ts",
            ],
            "app.ts and 3 more",
        ),
        (
            "moves a file",
            "/w/repo",
            "*** Update File: a.ts\n*** Move to: src/b.ts",
            &["/w/repo/a.ts", "/w/repo/src/b.ts"],
            "src/b.ts",
        ),
        (
            "names files by their whole path, one outside the folder",
            "/w/repo",
            "*** Add File: /w/repo/src/a.ts\n+x\n*** Add File: /w/other/b.ts\n+x",
            &["/w/repo/src/a.ts", "/w/other/b.ts"],
            "src/a.ts and 1 more",
        ),
        (
            "is outside the folder",
            "/w/repo",
            "*** Add File: /w/other/b.ts\n+x",
            &["/w/other/b.ts"],
            "/w/other/b.ts",
        ),
        (
            "is from Windows",
            r"C:\w\repo",
            "*** Update File: src\\app.ts\r\n@@\r\n-a\r\n+b\r\n*** Delete File: c:\\w\\repo\\b.ts\r\n",
            &["C:/w/repo/src/app.ts", "C:/w/repo/b.ts"],
            "src/app.ts and 1 more",
        ),
        (
            "is on a secret-named file, whose text the hook left out (#1737)",
            "/w/repo",
            "*** Update File: .env.local\n*** Update File: app.ts",
            &["/w/repo/.env.local", "/w/repo/app.ts"],
            ".env.local and 1 more",
        ),
        (
            "changes a file that holds a patch",
            "/w/repo",
            "*** Update File: a.md\n@@\n *** Update File: b.ts\n-*** Delete File: c.ts\n+*** Add File: d.ts\n",
            &["/w/repo/a.md"],
            "a.md",
        ),
        (
            "changes one file twice",
            "/w/repo",
            "*** Update File: a.ts\n@@\n+x\n*** Add File: b.ts\n+x\n*** Update File: a.ts\n@@\n+y\n",
            &["/w/repo/a.ts", "/w/repo/b.ts"],
            "a.ts and 1 more",
        ),
        (
            "names no file",
            "/w/repo",
            "*** Begin Patch\n*** End Patch",
            &[],
            "*** Begin Patch",
        ),
    ];
    for (case, cwd, patch, files, step) in rows {
        let studio = patched(cwd, patch);
        let session = studio.session(FIRST).unwrap();
        let row = session.ledger.row(None, "p-1").unwrap();
        assert_eq!(row.files().collect::<Vec<_>>(), files, "{case}");
        for file in files {
            assert_eq!(session.ledger.file(file).count(), 1, "{case}: {file}");
        }
        let said = session.agent.last_step.as_ref().unwrap();
        assert_eq!(said.detail.as_deref(), Some(step), "{case}");
    }
}

const QUESTION: &str = include_str!("fixtures/codex/question.jsonl");
const ASKING: &str = "01a29c30-ee2b-7100-b5e5-67acc3bc703c";

/// #1435's trial (Codex 0.179.0, `fixtures/codex/question.jsonl`): Codex asked with `request_user_input_async`, whose
/// call returned at once, slept, and Daniel's answer came as a `UserPromptSubmit` of the same turn. Its lines by
/// position: 0 start, 1 prompt, 2 and 3 the question's call, 4 and 5 the sleep, 6 the answer, 7 `Stop`, 8 the next
/// prompt, 9 `Stop`, 10 the end.
#[test]
fn codexs_question_needs_you_with_its_text_until_it_is_answered_or_the_session_moves_on() {
    let lines: Vec<String> = QUESTION.lines().map(String::from).collect();
    let pick = |at: &[usize]| -> Vec<String> { at.iter().map(|i| lines[*i].clone()).collect() };
    let interrupt = serde_json::json!({"session_id": ASKING, "hook_event_name": "Interrupt",
        "turn_id": "01a29c31-921b-74b1-b257-1b5bc9993c10", "studio_agent": "codex",
        "studio_received_ms": 1_797_916_835_000_u64})
    .to_string();
    // A round's line for the turn that `Stop` (line 7) ended.
    let round = serde_json::json!({"session_id": ASKING, "hook_event_name": studio_core::ROUND,
        "studio_turn": format!("{ASKING}@1797916847383"), "studio_questions": 2,
        "studio_received_ms": 1_797_916_848_000_u64})
    .to_string();
    let text = "Should the theme in settings.toml be \"light\" or \"dark\"?";
    let asks = Some(("question", Some(text)));
    let round_asks = Some(("other", None));
    let with = |mut picked: Vec<String>, line: &str| {
        picked.push(line.to_owned());
        picked
    };
    for (name, picked, state, asker) in [
        ("asked", pick(&[0, 1, 2, 3]), State::NeedsYou, asks),
        (
            "its two events the other way",
            pick(&[0, 1, 3, 2]),
            State::NeedsYou,
            asks,
        ),
        (
            "only its start landed",
            pick(&[0, 1, 2]),
            State::NeedsYou,
            asks,
        ),
        (
            "while Codex sleeps",
            pick(&[0, 1, 2, 3, 4]),
            State::NeedsYou,
            asks,
        ),
        (
            "answered",
            pick(&[0, 1, 2, 3, 4, 5, 6]),
            State::Running,
            None,
        ),
        (
            "answer before the sleep's end",
            pick(&[0, 1, 2, 3, 4, 6]),
            State::Running,
            None,
        ),
        (
            "through the turn's end",
            pick(&[0, 1, 2, 3, 7]),
            State::NeedsYou,
            asks,
        ),
        (
            "Daniel's next prompt",
            pick(&[0, 1, 2, 3, 7, 8]),
            State::Running,
            None,
        ),
        (
            "an interrupt",
            with(pick(&[0, 1, 2, 3]), &interrupt),
            State::YourTurn,
            None,
        ),
        (
            "the session's end",
            pick(&[0, 1, 2, 3, 10]),
            State::Ended,
            None,
        ),
        (
            "a round after it",
            with(pick(&[0, 1, 2, 3, 7]), &round),
            State::NeedsYou,
            asks,
        ),
        (
            "it after a round",
            [with(pick(&[0, 1, 7]), &round), pick(&[2, 3])].concat(),
            State::NeedsYou,
            round_asks,
        ),
        ("the whole trial", lines.clone(), State::Ended, None),
    ] {
        let studio = Studio::replayed(&picked);
        let session = studio.session(ASKING).unwrap();
        let shown = serde_json::to_value(&session.asker).unwrap();
        let seen =
            (!shown.is_null()).then(|| (shown["on"].as_str().unwrap(), shown["text"].as_str()));
        assert_eq!((session.state, seen), (state, asker), "{name}");
    }
    // The answer is no prompt of Daniel's: the next turn is his "thanks".
    let studio = Studio::replayed(&lines);
    let turns = &studio.session(ASKING).unwrap().turns;
    let prompts: Vec<&str> = turns.iter().map(|t| t.prompt.as_str()).collect();
    assert_eq!(prompts[1], "thanks");
}

const BLOCKING: &str = include_str!("fixtures/codex/question-blocking.jsonl");

/// #1463's trial (Codex 0.179.0, `fixtures/codex/question-blocking.jsonl`): Codex asked with `request_user_input`, whose
/// call waits for the answer and returns it. Its lines by position: 0 start, 1 prompt, 2 and 3 a command, 4 and 5 the
/// question's call, 6 `Stop`, 7 the end.
#[test]
fn codexs_blocking_question_needs_you_until_its_call_ends_or_the_session_moves_on() {
    let lines: Vec<&str> = BLOCKING.lines().collect();
    let session = "01a29e73-c658-7c90-9f24-fae0587828fd";
    let answers = r#"\"date_format\":{\"answers\":[\"YYYY-MM-DD (Recommended)\"]}"#;
    assert!(lines[5].contains(answers));
    let unanswered = lines[5].replace(answers, "");
    let prompt = lines[1].replace("01a29e75-ac4c", "01a29e76-ac4c");
    let interrupt = lines[6].replace(r#""Stop""#, r#""Interrupt""#);
    // The other tool's question, whose call returned at once, asked in the same turn.
    let sleeping = lines[4]
        .replace("request_user_input", "request_user_input_async")
        .replace("exec-24e4e122", "call-24e4e122")
        .replace(r#""question":"Which date"#, r#""title":"Which other date"#);
    let asks = Some("Which date format should todo due dates use?");
    let other = Some("Which other date format should todo due dates use?");
    let (start, stop, end) = (lines[0], lines[6], lines[7]);
    let (asked, answered) = (lines[4], lines[5]);
    let next = |line: &str| line.replace("01a29e75-ac4c", "01a29e76-ac4c");
    let (next_asked, next_interrupt) = (next(asked), next(&interrupt));
    for (name, then, state, text, decided) in [
        ("asked", vec![asked], State::NeedsYou, asks, 0),
        (
            "another call ends while it waits",
            vec![lines[2], asked, lines[3]],
            State::NeedsYou,
            asks,
            0,
        ),
        ("answered", vec![asked, answered], State::Running, None, 1),
        (
            "ended with no answer",
            vec![asked, &unanswered],
            State::Running,
            None,
            0,
        ),
        (
            "its end lands before its start",
            vec![answered, asked],
            State::Running,
            None,
            1,
        ),
        (
            "its end never lands, and the turn ends",
            vec![asked, stop],
            State::YourTurn,
            None,
            0,
        ),
        (
            "Daniel's next prompt",
            vec![asked, &prompt],
            State::Running,
            None,
            0,
        ),
        (
            "an interrupt",
            vec![asked, &interrupt],
            State::YourTurn,
            None,
            0,
        ),
        ("the session's end", vec![asked, end], State::Ended, None, 0),
        (
            "answered while the other tool's question waits",
            vec![&sleeping, asked, answered],
            State::NeedsYou,
            other,
            1,
        ),
        (
            "asked before its own turn's prompt lands",
            vec![stop, &next_asked, &prompt],
            State::NeedsYou,
            asks,
            0,
        ),
        (
            "interrupted, its turn's prompt never landed",
            vec![stop, &next_asked, &next_interrupt],
            State::YourTurn,
            None,
            0,
        ),
    ] {
        let studio = Studio::replayed([vec![start, lines[1]], then].concat());
        let session = studio.session(session).unwrap();
        let shown = serde_json::to_value(&session.asker).unwrap();
        assert_eq!(
            (session.state, shown["text"].as_str()),
            (state, text),
            "{name}"
        );
        if text.is_some() {
            assert_eq!(shown["on"], "question", "{name}");
        }
        assert_eq!(session.decisions.len(), decided, "{name}");
    }
}

/// A Codex hook line of session `FIRST` in turn `turn`; a subagent's with its id and its own turn.
fn hook(name: &str, at: u64, turn: &str, extra: Value) -> String {
    let mut base = common::base(FIRST, name, "/w/repo", at);
    base["studio_agent"] = "codex".into();
    base["turn_id"] = turn.into();
    base["model"] = "big".into();
    common::with(base, extra)
}

/// Subagent `agent`'s line, of a turn of its own.
fn worker_hook(agent: &str, name: &str, at: u64, extra: Value) -> String {
    let of = json!({ "agent_id": agent, "agent_type": "default", "model": "small",
        "transcript_path": format!("/c/sessions/rollout-{agent}.jsonl") });
    let of = serde_json::from_str(&common::with(of, extra)).unwrap();
    hook(name, at, &format!("t-{agent}"), of)
}

fn bash(id: &str, command: &str) -> Value {
    json!({ "tool_name": "Bash", "tool_use_id": id, "tool_input": { "command": command } })
}

/// The two lines of call `id` that starts a subagent on task `task`, as Codex 0.180.0 names its tool; its message is sealed.
pub(crate) fn spawn(at: u64, turn: &str, id: &str, task: &str) -> [String; 2] {
    let call = json!({ "tool_name": "collaborationspawn_agent", "tool_use_id": id,
        "tool_input": { "message": "gAAAAsealed", "task_name": task } });
    let response = json!({ "tool_response": format!(r#"{{"task_name":"/root/{task}"}}"#) });
    let ended = serde_json::from_str(&common::with(call.clone(), response)).unwrap();
    [
        hook("PreToolUse", at, turn, call),
        hook("PostToolUse", at + 1, turn, ended),
    ]
}

/// A turn with two subagents, one started after the other's first call. The first runs on in the next turn.
pub(crate) fn two_workers() -> Vec<String> {
    let patch = json!({ "tool_name": "apply_patch", "tool_use_id": "w-2",
        "tool_input": { "command": "*** Update File: a.ts\n@@\n-a\n+b" } });
    let [reads, read] = spawn(2, "t-1", "s-1", "read_docs");
    let [fixes, fixed] = spawn(7, "t-1", "s-2", "fix_tests");
    vec![
        hook("UserPromptSubmit", 1, "t-1", json!({ "prompt": "Go." })),
        reads,
        read,
        worker_hook("a-1", "PreToolUse", 4, bash("w-1", "cat docs.md")),
        hook("PreToolUse", 5, "t-1", bash("own-1", "sleep 9")),
        worker_hook("a-1", "PostToolUse", 6, bash("w-1", "cat docs.md")),
        fixes,
        fixed,
        worker_hook("a-2", "PreToolUse", 10, patch.clone()),
        worker_hook("a-2", "PostToolUse", 11, patch),
        hook("PostToolUse", 12, "t-1", bash("own-1", "sleep 9")),
        hook(
            "Stop",
            13,
            "t-1",
            json!({ "last_assistant_message": "Done." }),
        ),
        hook("UserPromptSubmit", 14, "t-2", json!({ "prompt": "On." })),
        worker_hook("a-1", "PreToolUse", 15, bash("w-3", "cat more.md")),
        worker_hook(
            "a-2",
            "Stop",
            16,
            json!({ "last_assistant_message": "Fixed." }),
        ),
    ]
}

/// Codex's subagents send their calls under their session's id, with an `agent_id` and a `turn_id` of their own among the
/// session's (#1601; 40 real sessions). Each is a subagent with its task's name, its own steps and its own end (#1785), its
/// calls are in the turn that started it, and nothing it does is its session's own.
#[test]
fn a_codex_session_with_two_workers_shows_each_with_its_own_steps_and_leaves_its_turns_alone() {
    let mut lines = two_workers();
    let studio = Studio::replayed(&lines);
    let session = studio.session(FIRST).unwrap();
    let agents: Vec<_> = (session.agents.iter())
        .map(|a| {
            let step = a.agent.last_step.as_ref().unwrap();
            let step = step.command.as_deref().unwrap().lines().next().unwrap();
            let is = (a.agent.id.as_str(), a.name.as_str(), &a.parent, a.turn);
            (is, a.kind, step, a.ended_at, a.agent_type.as_deref())
        })
        .collect();
    let root = &Parent::Session;
    assert_eq!(
        agents,
        [
            (
                ("a-1", "read_docs", root, Some(0)),
                Kind::Helper,
                "cat more.md",
                None,
                None
            ),
            (
                ("a-2", "fix_tests", root, Some(0)),
                Kind::Worker,
                "*** Update File: a.ts",
                Some(16),
                None
            ),
        ]
    );
    assert_eq!(session.agents[1].result.as_deref(), Some("Fixed."));
    let rows: Vec<_> = (session.ledger.rows().iter())
        .map(|r| (r.agent.as_deref(), r.call.as_str(), r.turn))
        .collect();
    assert_eq!(
        rows,
        [
            (None, "s-1", Some(0)),
            (Some("a-1"), "w-1", Some(0)),
            (None, "own-1", Some(0)),
            (None, "s-2", Some(0)),
            (Some("a-2"), "w-2", Some(0)),
            (Some("a-1"), "w-3", Some(0)),
        ]
    );
    let own = session.agent.last_step.as_ref().unwrap();
    assert_eq!(own.tool, "collaborationspawn_agent");
    assert_eq!(session.model.as_deref(), Some("big"));
    let replies: Vec<&str> = session.turns.iter().map(|t| t.reply.as_str()).collect();
    assert_eq!(
        (session.state, replies),
        (State::Running, vec!["Done.", ""])
    );

    lines.push(hook("SessionEnd", 20, "", json!({ "reason": "other" })));
    let studio = Studio::replayed(&lines);
    let ended: Vec<_> = (studio.session(FIRST).unwrap().agents.iter())
        .map(|a| (a.status.to_string(), a.ended_at))
        .collect();
    let completed = || "completed".to_owned();
    assert_eq!(ended, [(completed(), Some(20)), (completed(), Some(16))]);
}

/// A Codex subagent's tool lines come under its session's id with an `agent_id` and a `turn_id` of their own, among the
/// session's (#1601; 40 real sessions). They start no turn, and the session's turn goes on and ends as its own lines say, also
/// when no line of the spawn was recorded.
#[test]
fn a_codex_subagents_lines_start_no_turn_and_leave_its_parents_running() {
    let line = |name: &str, at: u64, turn: &str, extra: Value| {
        let mut base = common::base(FIRST, name, "/w/repo", at);
        base["studio_agent"] = "codex".into();
        base["turn_id"] = turn.into();
        common::with(base, extra)
    };
    let call = |name: &str, at: u64, agent: bool, id: &str| {
        let mut extra =
            json!({ "tool_name": "Bash", "tool_use_id": id, "tool_input": { "command": "ls" } });
        if agent {
            extra["agent_id"] = "sub".into();
            extra["agent_type"] = "default".into();
        }
        line(name, at, if agent { "t-sub" } else { "t-1" }, extra)
    };
    let mut lines = vec![
        line("UserPromptSubmit", 1, "t-1", json!({ "prompt": "Go." })),
        call("PreToolUse", 2, true, "sub-1"),
        call("PreToolUse", 3, false, "own-1"),
        call("PostToolUse", 4, true, "sub-1"),
        call("PostToolUse", 5, false, "own-1"),
    ];
    let own = |id: &str| (id.to_owned(), "Bash".to_owned(), Some(0));
    let running = Studio::replayed(&lines);
    assert_eq!(running.session(FIRST).unwrap().state, State::Running);
    assert_eq!(calls(&running, FIRST), [own("sub-1"), own("own-1")]);

    lines.push(line(
        "Stop",
        6,
        "t-1",
        json!({ "last_assistant_message": "Done." }),
    ));
    // The subagent runs on after its parent's turn.
    lines.push(call("PreToolUse", 7, true, "sub-2"));

    let studio = Studio::replayed(&lines);
    let session = studio.session(FIRST).unwrap();
    let replies: Vec<&str> = session.turns.iter().map(|t| t.reply.as_str()).collect();
    assert_eq!((session.state, replies), (State::YourTurn, vec!["Done."]));
}

/// A subagent goes on after its session's turn ended, and asks for permission: the session needs you for it until its call
/// ends, and the turn stays ended, the hook's own end after the file's included (#1785).
#[test]
fn a_worker_that_outlives_its_sessions_turn_moves_only_its_own_state() {
    let ended = json!({ "session_id": FIRST, "hook_event_name": studio_core::TURN_ENDED, "prompt_id": "t-1",
        "studio_received_ms": 13 });
    let stop = |at: u64| {
        hook(
            "Stop",
            at,
            "t-1",
            json!({ "last_assistant_message": "Done." }),
        )
    };
    for (case, first, late) in [
        ("the hook's end", stop(13), None),
        (
            "the file's end, then the hook's",
            ended.to_string(),
            Some(stop(18)),
        ),
    ] {
        let mut lines = two_workers();
        lines.truncate(11);
        let mut asks = bash("w-9", "rm x");
        lines.extend([first, worker_hook("a-1", "PreToolUse", 14, asks.clone())]);
        asks.as_object_mut().unwrap().remove("tool_use_id");
        lines.push(worker_hook("a-1", "PermissionRequest", 15, asks));
        let state = |lines: &[String]| Studio::replayed(lines).session(FIRST).unwrap().state;
        assert_eq!(state(&lines), State::NeedsYou, "{case}");
        // What a file says of the other subagent answers nothing.
        let other = json!({ "studio_agent": "codex", "session_id": FIRST, "hook_event_name": studio_core::SUBAGENT_ENDED,
            "studio_subagent": "a-2", "studio_status": "completed", "studio_received_ms": 16 });
        lines.push(other.to_string());
        assert_eq!(state(&lines), State::NeedsYou, "{case}");
        lines.push(worker_hook("a-1", "PostToolUse", 17, bash("w-9", "rm x")));
        lines.extend(late);

        let studio = Studio::replayed(&lines);
        let session = studio.session(FIRST).unwrap();
        assert_eq!(session.state, State::YourTurn, "{case}");
        assert_eq!(session.turns.len(), 1, "{case}");
        assert_eq!(session.turns[0].reply, "Done.", "{case}");
        let ends: Vec<_> = session.agents.iter().map(|a| a.ended_at).collect();
        assert_eq!(ends, [None, Some(16)], "{case}");
    }
}

/// Codex has no forks of a subagent: one seen in a worktree that another one works in is its own, whatever started it.
#[test]
fn a_worker_in_another_workers_worktree_is_shown() {
    let mut studio = Studio::with_roots(|folder| Some(folder.into()));
    studio.replay(&hook(
        "UserPromptSubmit",
        1,
        "t-1",
        json!({ "prompt": "Go." }),
    ));
    for (agent, at) in [("a-1", 2), ("a-2", 3)] {
        let mut call = bash("w", "ls");
        call["cwd"] = "/w/other".into();
        studio.replay(&worker_hook(agent, "PreToolUse", at, call));
    }
    assert_eq!(studio.session(FIRST).unwrap().agents.len(), 2);
}

/// #1601: a line of a turn already past, which lands once the next turn runs, neither asks Daniel nor settles what the next
/// turn asks.
#[test]
fn a_late_line_of_the_last_turn_opens_no_question_and_closes_none_of_the_next_ones() {
    let line = |name: &str, at: u64, turn: &str, extra: serde_json::Value| {
        let mut base = common::base(FIRST, name, "/w/repo", at);
        base["studio_agent"] = "codex".into();
        base["turn_id"] = turn.into();
        common::with(base, extra)
    };
    let asks = |name: &str, at: u64, turn: &str| {
        let question = json!({ "tool_name": "request_user_input_async", "tool_use_id": format!("q-{turn}"),
            "tool_input": { "questions": [{ "title": "Which?" }] } });
        line(name, at, turn, question)
    };
    let blocking = json!({ "tool_name": "request_user_input", "tool_use_id": "b",
        "tool_input": { "questions": [{ "question": "Which?" }] } });
    let answer = json!({ "prompt": "<send_user_message_question_reply>[]</send_user_message_question_reply>" });
    let rows = [
        (
            "its interrupt",
            true,
            line("Interrupt", 5, "t-1", json!({})),
            State::NeedsYou,
        ),
        (
            "its answer",
            true,
            line("UserPromptSubmit", 5, "t-1", answer),
            State::NeedsYou,
        ),
        (
            "its question",
            false,
            asks("PostToolUse", 5, "t-1"),
            State::Running,
        ),
        (
            "its blocking question",
            false,
            line("PreToolUse", 5, "t-1", blocking),
            State::Running,
        ),
    ];
    for (case, next_asks, late, want) in rows {
        let mut lines = vec![
            line("UserPromptSubmit", 1, "t-1", json!({ "prompt": "Go." })),
            asks("PreToolUse", 2, "t-1"),
            line("UserPromptSubmit", 3, "t-2", json!({ "prompt": "On." })),
        ];
        if next_asks {
            lines.push(asks("PreToolUse", 4, "t-2"));
        }
        lines.push(late);

        let studio = Studio::replayed(&lines);

        let session = studio.session(FIRST).unwrap();
        assert_eq!((session.state, session.turns.len()), (want, 2), "{case}");
    }

    // The next turn started on a step, so the last one's question is still open when its answer lands.
    let step =
        json!({ "tool_name": "exec_command", "tool_use_id": "c", "tool_input": { "cmd": "ls" } });
    let answer = json!({ "prompt": "<send_user_message_question_reply>[]</send_user_message_question_reply>" });
    let mut lines = vec![
        line("UserPromptSubmit", 1, "t-1", json!({ "prompt": "Go." })),
        asks("PreToolUse", 2, "t-1"),
        line("PreToolUse", 3, "t-2", step),
    ];
    let state = |lines: &[String]| Studio::replayed(lines).session(FIRST).unwrap().state;
    assert_eq!(state(&lines), State::NeedsYou);
    lines.push(line("UserPromptSubmit", 4, "t-1", answer));
    assert_eq!(state(&lines), State::Running);
}

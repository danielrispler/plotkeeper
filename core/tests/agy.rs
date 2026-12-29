//! Seams 2 and 3 of danielrispler/plotkeeper#43 for the agy adapter: the fixture recorded from real
//! agy (`record-agy-run.sh`) replayed through the core, and hand-written cases for its rules.

use crate::common;
use serde_json::{Value, json};
use std::path::PathBuf;
use studio_core::{AgyDriftKind, State, Studio};

const PARENT: &str = "145c3c4a-3fac-4c6c-8ffc-b1bd95c0f78a";
const CHILD: &str = "c267ee38-db35-4a6f-a334-e63925cb0847";

fn brain() -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/agy/brain");
    dir.display().to_string()
}

fn fixture() -> Vec<String> {
    fixture_from(&brain())
}

/// agy's recorded run with `@BRAIN@` read from `brain`, which may be a copy holding a cut transcript.
fn fixture_from(brain: &str) -> Vec<String> {
    crate::common::agy_run_in(brain)
        .lines()
        .map(Into::into)
        .collect()
}

/// A copy of the brain fixtures with every transcript cut after `lines` records.
fn brain_cut_after(lines: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for conversation in [PARENT, CHILD] {
        let logs = dir.path().join(conversation).join(".system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        let source = PathBuf::from(brain())
            .join(conversation)
            .join(".system_generated/logs/transcript_full.jsonl");
        let text = std::fs::read_to_string(source).unwrap();
        let cut: String = text.lines().take(lines).map(|l| format!("{l}\n")).collect();
        std::fs::write(logs.join("transcript_full.jsonl"), cut).unwrap();
    }
    dir
}

#[test]
fn the_recorded_run_replays_to_its_turns_steps_and_a_subagent_of_its_own() {
    let studio = Studio::replayed(fixture());

    let session = studio.session(PARENT).expect("the agy session");
    let senders: Vec<bool> = session
        .prompts
        .iter()
        .map(|p| p.sender.is_daniels())
        .collect();
    // Daniel's three prompts, and the wake-up the subagent's report caused.
    assert_eq!(senders, [true, true, true, false]);
    assert_eq!(session.turns.len(), 4);
    assert_eq!(session.model.as_deref(), Some("gemini-3.8-flash-high"));
    assert_eq!(session.state, State::YourTurn);
    // The run is of an agy below 1.5.22, whose payloads name no root: its subagent is a session of its own.
    assert!(session.agents.is_empty());
    let child = studio.session(CHILD).expect("the subagent's own row");
    assert_eq!(child.prompts.len(), 1);
    assert!(studio.agy_drift().is_empty(), "{:?}", studio.agy_drift());
}

#[test]
fn the_recorded_run_has_an_edit_and_a_check_as_steps() {
    let lines = fixture();
    let studio = Studio::replayed(&lines[..9]);

    let session = studio.session(PARENT).unwrap();
    let step = session.agent.last_step.as_ref().unwrap();
    assert_eq!(step.tool, "run_command");
    assert_eq!(step.command.as_deref(), Some("cat hello.txt"));
}

#[test]
fn the_intention_comes_from_the_transcript() {
    let mut studio = Studio::replayed(fixture());
    studio.follow_transcripts(|_| {});

    let session = studio.session(PARENT).unwrap();
    assert!(session.transcript.unavailable.is_none());
    assert!(session.transcript.intention.is_some());
}

/// `fixtures/agy/trees/run.jsonl` is the hook's own log of a real run (agy 1.5.20, #861), its folder
/// written `/Users/me/work/agy`: one `agy -p` turn that edited `a.txt` and started a subagent in the
/// background, whose return woke the conversation for a turn that created `c.txt`. Its trees are the
/// ones the hook recorded; `git diff --numstat` of each pair in the trial's repository gave the files
/// below. The prompt's turn lists `a.txt` and the wake-up's only its own `c.txt`; it replaces
/// `an_agy_session_reports_no_turn_files_and_its_capability_says_so` (`turn_files.rs`).
#[test]
fn an_agy_turn_lists_the_files_it_changed_and_a_wake_ups_turn_only_its_own() {
    use studio_core::{Numstat, RootDiff};
    const TREES: &str = include_str!("fixtures/agy/trees/run.jsonl");
    const ROOT: &str = "/Users/me/work/agy";
    let diffs = [
        (
            "2e81171448eb9f2ee3821e3d447aa6b2fe3ddba1",
            "84b96548bb025a5a2268359142acbc80bc5511e1",
            ("a.txt", 1, 1),
        ),
        (
            "84b96548bb025a5a2268359142acbc80bc5511e1",
            "2316ffd743a8258cb91e1fc5473a2019c0a70f77",
            ("c.txt", 1, 0),
        ),
    ];
    let mut studio = Studio::replayed(TREES.lines());
    let now = (TREES.lines())
        .filter_map(|l| serde_json::from_str::<Value>(l).ok()?["studio_received_ms"].as_u64())
        .max()
        .unwrap();
    for ask in studio.turn_diffs(now + 20_000, 10) {
        let files = (ask.trees.iter())
            .filter(|t| t.end.as_ref() != Some(&t.start))
            .map(|t| {
                let found = diffs
                    .iter()
                    .find(|(start, end, _)| t.start == *start && t.end.as_deref() == Some(*end));
                let (_, _, (path, added, removed)) = found.unwrap_or_else(|| panic!("{t:?}"));
                Numstat {
                    path: (*path).into(),
                    from: None,
                    added: Some(*added),
                    removed: Some(*removed),
                    not_kept: false,
                }
            })
            .collect();
        let diff = RootDiff {
            root: ROOT.into(),
            moved: vec![],
            files,
        };
        studio.set_turn_files(&ask, Some(vec![diff]));
    }
    let session = studio
        .session("680280b7-5091-4e3b-a138-11a3435f86e5")
        .unwrap();
    assert!(session.capabilities.turn_trees);
    let senders: Vec<bool> = (session.prompts.iter())
        .map(|p| p.sender.is_daniels())
        .collect();
    assert_eq!(senders, [true, false]);
    let listed: Vec<Vec<String>> = (session.turns.iter())
        .map(|turn| {
            let files = turn.files.iter().flat_map(|f| f.files.iter());
            files.map(|f| f.path.clone()).collect()
        })
        .collect();
    assert_eq!(listed, [["a.txt"], ["c.txt"]]);
}

#[test]
fn the_adapter_declares_what_it_reports_and_emits_no_claude_only_variant() {
    let studio = Studio::replayed(fixture());
    let session = studio.session(PARENT).unwrap();
    assert_eq!(session.capabilities, studio_core::AGY_CAPABILITIES);
    assert!(session.capabilities.context);
    assert!(session.capabilities.asks);
    assert!(!session.capabilities.background_tasks);
    // The recorded run calls no question tool, so nothing waits on Daniel and no question card shows.
    assert!(session.questions.is_empty());
    assert_ne!(session.state, State::NeedsYou);
}

/// The context size of the recorded run replayed with its transcript read from `brain`.
fn context_of_run(brain: &str) -> Option<u64> {
    let mut studio = Studio::replayed(fixture_from(brain));
    studio.follow_transcripts(|_| {});
    let session = studio.session(PARENT).unwrap();
    assert!(
        session.transcript.unavailable.is_none(),
        "{:?}",
        session.transcript.unavailable
    );
    session.transcript.context.as_ref().map(|c| c.tokens)
}

/// agy's token fields are undocumented (Q8): the reader takes the latest `PLANNER_RESPONSE`'s
/// `input_tokens + cache_read_tokens`, so the recorded run's last record (line 16) gives
/// 2204 + 13770 and the transcript cut after line 6 gives that record's 2181 + 12268.
#[test]
fn an_agy_sessions_context_size_is_its_latest_planner_responses_input_and_cache_read_tokens() {
    assert_eq!(context_of_run(&brain()), Some(15_974));
    let cut = brain_cut_after(6);
    assert_eq!(
        context_of_run(&cut.path().display().to_string()),
        Some(14_449)
    );
}

/// The fields are undocumented: a transcript whose records lack them gives no context size and no
/// error, as before.
#[test]
fn a_planner_response_without_token_fields_gives_no_context_size_and_no_error() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("s/.system_generated/logs");
    std::fs::create_dir_all(&logs).unwrap();
    let file = logs.join("transcript_full.jsonl");
    let records = [
        json!({ "step_index": 0, "created_at": "2026-11-15T10:22:44Z", "type": "USER_INPUT", "content": "explain" }),
        json!({ "step_index": 1, "created_at": "2026-11-15T10:22:44Z", "type": "PLANNER_RESPONSE", "content": "Done." }),
    ];
    let text: String = records.iter().map(|r| format!("{r}\n")).collect();
    std::fs::write(&file, text).unwrap();
    let at = |event: &str, t: u64, fields: Value| {
        let mut l: Value = serde_json::from_str(&line("s", event, t, fields)).unwrap();
        l["transcriptPath"] = file.display().to_string().into();
        l.to_string()
    };
    let mut studio = Studio::default();
    studio.apply(&at("SessionStart", 1, json!({})));
    studio.apply(&at(
        "PreInvocation",
        2,
        json!({ "invocationNum": 0, "initialNumSteps": 1, "lastUserInput": "explain" }),
    ));
    studio.apply(&at("Stop", 3, json!({ "fullyIdle": true })));
    studio.follow_transcripts(|_| {});

    let session = studio.session("s").unwrap();
    assert_eq!(session.transcript.context, None);
    assert!(session.transcript.unavailable.is_none());
    assert!(
        session.transcript.intention.is_some(),
        "the transcript was read"
    );
}

fn line(session: &str, event: &str, at: u64, fields: Value) -> String {
    let base = json!({
        "conversationId": session,
        "hookEventName": event,
        "cwd": "/tmp/agy-fixture",
        "modelName": "m",
        "studio_received_ms": at,
        "transcriptPath": format!("{}/{session}/.system_generated/logs/transcript_full.jsonl", brain()),
    });
    common::with(base, fields)
}

fn tool(session: &str, event: &str, at: u64, step: u64) -> String {
    line(
        session,
        event,
        at,
        json!({ "stepIdx": step, "toolCall": { "name": "run_command", "args": { "CommandLine": "ls", "toolSummary": "List" } } }),
    )
}

#[test]
fn a_swapped_tool_pair_leaves_no_running_step() {
    let studio = Studio::replayed([
        line("s", "SessionStart", 1, json!({})),
        line(
            "s",
            "PreInvocation",
            2,
            json!({ "invocationNum": 0, "initialNumSteps": 1, "lastUserInput": "go" }),
        ),
        tool("s", "PostToolUse", 3, 2),
        tool("s", "PreToolUse", 4, 2),
    ]);

    let session = studio.session("s").unwrap();
    assert_eq!(
        session.agent.last_step, None,
        "the late start opened a step"
    );
}

#[test]
fn a_turn_origin_that_disagrees_at_the_stop_counts_as_drift() {
    // The transcript says step 0 is Daniel's prompt, the hook's wake-up guess is not asked: the
    // turn starts at step 3, which holds no `USER_INPUT`, then the check at its stop agrees; so
    // the disagreement is built by a turn that starts at a step the file lacks until later.
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("s/.system_generated/logs");
    std::fs::create_dir_all(&logs).unwrap();
    let file = logs.join("transcript_full.jsonl");
    let path = file.display().to_string();
    let at = |event: &str, t: u64, fields: Value| {
        let mut l: Value = serde_json::from_str(&line("s", event, t, fields)).unwrap();
        l["transcriptPath"] = path.clone().into();
        l.to_string()
    };
    let mut studio = Studio::default();
    studio.replay(&at("SessionStart", 1, json!({})));
    // Not on disk yet when the turn starts, so it reads as a wake-up.
    std::fs::write(&file, "{\"step_index\":0,\"type\":\"GENERIC\"}\n").unwrap();
    studio.replay(&at(
        "PreInvocation",
        2,
        json!({ "invocationNum": 0, "initialNumSteps": 2, "lastUserInput": "x" }),
    ));
    std::fs::write(
        &file,
        "{\"step_index\":0,\"type\":\"GENERIC\"}\n{\"step_index\":1,\"type\":\"USER_INPUT\"}\n",
    )
    .unwrap();
    studio.replay(&at("Stop", 3, json!({ "fullyIdle": true })));

    let kinds: Vec<_> = studio.agy_drift().iter().map(|d| d.kind).collect();
    assert_eq!(kinds, [AgyDriftKind::TurnOrigin]);
}

#[test]
fn an_unknown_shape_counts_as_drift() {
    let mut studio = Studio::default();
    studio.replay(&line("s", "SessionStart", 1, json!({})));
    studio.replay(&line("s", "Teleport", 2, json!({})));
    studio.replay(&line("s", "PreToolUse", 3, json!({})));

    let kinds: Vec<_> = studio.agy_drift().iter().map(|d| d.kind).collect();
    assert_eq!(kinds, [AgyDriftKind::HookEvent, AgyDriftKind::ToolShape]);
}

#[test]
fn an_unknown_transcript_record_counts_as_drift() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("s/.system_generated/logs");
    std::fs::create_dir_all(&logs).unwrap();
    let file = logs.join("transcript_full.jsonl");
    std::fs::write(
        &file,
        "{\"step_index\":0,\"type\":\"USER_INPUT\"}\n{\"step_index\":1,\"type\":\"HOLOGRAM\"}\n",
    )
    .unwrap();
    let path = file.display().to_string();
    let mut l: Value =
        serde_json::from_str(&line("s", "Stop", 2, json!({ "fullyIdle": true }))).unwrap();
    l["transcriptPath"] = path.into();
    let mut studio = Studio::default();
    studio.replay(&l.to_string());

    let kinds: Vec<_> = studio.agy_drift().iter().map(|d| d.kind).collect();
    assert_eq!(kinds, [AgyDriftKind::Record]);
}

#[test]
fn a_session_names_its_agent_for_its_mark() {
    assert_eq!(studio_core::AGY_CAPABILITIES.agent, "agy");
    assert_eq!(studio_core::CLAUDE_CAPABILITIES.agent, "claude");
    let json = serde_json::to_value(Studio::replayed(fixture()).session(PARENT).unwrap()).unwrap();
    assert_eq!(json["capabilities"]["agent"], "agy");
    assert_eq!(json["capabilities"]["asks"], true);
}

#[test]
fn an_agy_sessions_first_stop_asks_for_agys_version_once() {
    let mut studio = Studio::default();
    let at = |n| {
        line(
            "s",
            "PreInvocation",
            n,
            json!({ "invocationNum": 0, "initialNumSteps": 1, "lastUserInput": "go" }),
        )
    };
    let asked = |outputs: Vec<studio_core::Output>| {
        let version = studio_core::Output::Version {
            agent: "agy",
            transcript: None,
        };
        outputs.iter().filter(|o| **o == version).count()
    };
    studio.apply(&line("s", "SessionStart", 1, json!({})));
    studio.apply(&at(2));
    let first = studio.apply(&line("s", "Stop", 3, json!({})));
    studio.apply(&at(4));
    let second = studio.apply(&line("s", "Stop", 5, json!({})));
    assert_eq!((asked(first), asked(second)), (1, 0));
}

#[test]
fn a_json_line_with_no_conversation_or_event_name_counts_as_drift() {
    let mut studio = Studio::default();
    studio.replay(&json!({ "studio_received_ms": 5, "hookEventName": "Stop" }).to_string());
    studio.replay(&json!({ "studio_received_ms": 6, "conversationId": "s" }).to_string());

    let seen: Vec<_> = studio.agy_drift().iter().map(|d| (d.at, d.kind)).collect();
    assert_eq!(
        seen,
        [(5, AgyDriftKind::HookEvent), (6, AgyDriftKind::HookEvent)]
    );
}

#[test]
fn a_command_of_an_agy_session_that_runs_a_list_entry_is_a_check() {
    let call = |event: &str, at: u64| {
        line(
            "s",
            event,
            at,
            json!({ "stepIdx": 2, "toolCall": { "name": "run_command", "args": { "CommandLine": "cargo test", "toolSummary": "Test" } } }),
        )
    };
    let studio = Studio::replayed([
        line("s", "SessionStart", 1, json!({})),
        line(
            "s",
            "PreInvocation",
            2,
            json!({ "invocationNum": 0, "initialNumSteps": 1, "lastUserInput": "go" }),
        ),
        call("PreToolUse", 3),
        call("PostToolUse", 4),
    ]);

    let checks = &studio.session("s").unwrap().turns[0].checks;

    let found: Vec<&str> = checks.iter().map(|c| c.suite.as_str()).collect();
    assert_eq!(found, ["cargo test"]);
}

/// A line the server writes itself into the event log for session `id`, shaped as Claude Code's
/// lines are: the process check's `SessionEnd` (#330) or an interrupted turn's line (#352).
fn server_line(id: &str, name: &str, at: u64, fields: Value) -> String {
    let mut line = json!({ "session_id": id, "hook_event_name": name, "studio_received_ms": at });
    line.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    line.to_string()
}

fn ended_by_process_check(id: &str, at: u64) -> String {
    server_line(id, "SessionEnd", at, json!({ "reason": "process_gone" }))
}

fn interrupted(id: &str, at: u64) -> String {
    server_line(id, "StudioInterrupted", at, json!({ "prompt_id": "p-1" }))
}

/// The session keeps agy's capabilities, so its transcript, read once selected (an ended session's
/// is read only then), is still read as agy's.
fn assert_still_agy(studio: &mut Studio) {
    let session = studio.session(PARENT).unwrap();
    assert_eq!(session.capabilities, studio_core::AGY_CAPABILITIES);
    studio.select(PARENT);
    studio.follow_transcripts(|_| {});
    let session = studio.session(PARENT).unwrap();
    assert!(
        session.transcript.unavailable.is_none(),
        "{:?}",
        session.transcript.unavailable
    );
    assert!(session.transcript.intention.is_some());
}

#[test]
fn an_agy_session_ended_by_the_process_check_stays_agy_live_and_after_a_restart() {
    let mut lines = fixture();
    let end = ended_by_process_check(PARENT, 1_794_738_300_000);

    let mut studio = Studio::replayed(&lines);
    studio.apply(&end);
    assert_eq!(studio.session(PARENT).unwrap().state, State::Ended);
    assert_still_agy(&mut studio);

    lines.push(end);
    let mut restarted = Studio::replayed(&lines);
    assert_eq!(restarted.session(PARENT).unwrap().state, State::Ended);
    assert_still_agy(&mut restarted);
}

#[test]
fn an_agy_session_ended_stale_stays_agy_live_and_after_a_restart() {
    let mut lines = fixture();
    let end = server_line(
        PARENT,
        "SessionEnd",
        1_794_738_300_000 + 25 * 60 * 60 * 1000,
        json!({ "reason": "stale" }),
    );

    let mut studio = Studio::replayed(&lines);
    studio.apply(&end);
    assert_eq!(studio.session(PARENT).unwrap().state, State::Ended);
    assert_still_agy(&mut studio);

    lines.push(end);
    let mut restarted = Studio::replayed(&lines);
    assert_eq!(restarted.session(PARENT).unwrap().state, State::Ended);
    assert_still_agy(&mut restarted);
}

#[test]
fn an_interrupted_agy_turn_stays_agy_live_and_after_a_restart() {
    let mut lines = fixture();
    let line = interrupted(PARENT, 1_794_738_300_000);

    let mut studio = Studio::replayed(&lines);
    studio.apply(&line);
    assert_still_agy(&mut studio);

    lines.push(line);
    let mut restarted = Studio::replayed(&lines);
    assert_still_agy(&mut restarted);
}

#[test]
fn a_claude_session_ended_or_interrupted_by_the_server_stays_claude() {
    let claude = |name: &str, at: u64, extra: Value| common::event("c1", name, "/repo", at, extra);
    let lines = [
        claude("SessionStart", 1, json!({ "source": "startup" })),
        claude(
            "UserPromptSubmit",
            2,
            json!({ "prompt": "go", "prompt_id": "p-1" }),
        ),
        interrupted("c1", 3),
        ended_by_process_check("c1", 4),
    ];
    let studio = Studio::replayed(lines.iter().map(String::as_str));
    let session = studio.session("c1").unwrap();
    assert_eq!(session.state, State::Ended);
    assert_eq!(session.capabilities, studio_core::CLAUDE_CAPABILITIES);
}

/// The outputs of one agy turn whose transcript holds Daniel's prompt at step 0 and `reply` as the
/// final response at step 1, as the trial of #358 recorded them.
fn turn_outputs(reply: &str) -> Vec<studio_core::Output> {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("s/.system_generated/logs");
    std::fs::create_dir_all(&logs).unwrap();
    let file = logs.join("transcript_full.jsonl");
    let records = [
        json!({ "step_index": 0, "created_at": "2026-11-15T10:22:44Z", "type": "USER_INPUT", "content": "explain" }),
        json!({ "step_index": 1, "created_at": "2026-11-15T10:22:44Z", "type": "PLANNER_RESPONSE", "content": reply }),
    ];
    let text: String = records.iter().map(|r| format!("{r}\n")).collect();
    std::fs::write(&file, text).unwrap();
    let at = |event: &str, t: u64, fields: Value| {
        let mut l: Value = serde_json::from_str(&line("s", event, t, fields)).unwrap();
        l["transcriptPath"] = file.display().to_string().into();
        l.to_string()
    };
    let mut studio = Studio::default();
    studio.apply(&at("SessionStart", 1, json!({})));
    studio.apply(&at(
        "PreInvocation",
        2,
        json!({ "invocationNum": 0, "initialNumSteps": 1, "lastUserInput": "explain" }),
    ));
    studio.apply(&at("Stop", 3, json!({ "fullyIdle": true })))
}

#[test]
fn an_agy_turn_with_a_long_final_response_asks_for_its_summary() {
    let reply = "word ".repeat(200);
    let summaries: Vec<_> = turn_outputs(&reply)
        .into_iter()
        .filter_map(|o| match o {
            studio_core::Output::Summary(request) => Some(request),
            _ => None,
        })
        .collect();
    assert_eq!(summaries.len(), 1, "one summary request");
    assert!(summaries[0].wanted);
    assert_eq!(
        summaries[0].responses.last().map(|r| r.trim()),
        Some(reply.trim())
    );
}

#[test]
fn an_agy_turn_with_a_short_final_response_asks_for_no_summary() {
    let outputs = turn_outputs("Hi! The folder is empty.");
    assert!(
        !outputs
            .iter()
            .any(|o| matches!(o, studio_core::Output::Summary(_)))
    );
}

#[test]
fn a_replayed_agy_run_gives_each_turn_its_own_final_response() {
    // A replay reads the final transcript, which holds the later turns too.
    let studio = Studio::replayed(fixture());
    let session = studio.session(PARENT).unwrap();
    let firsts: Vec<String> = session
        .turns
        .iter()
        .map(|t| {
            t.reply
                .split_whitespace()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    assert_eq!(
        firsts,
        ["I have created", "ok", "I have started", "The subagent has"]
    );
}

/// The final response each turn of a replayed session gets, for a transcript of `records` and turns
/// starting at `starts` (their `initialNumSteps`).
fn replayed_replies(records: &[Value], starts: &[u64]) -> Vec<String> {
    let (_dir, file) = transcript_of(records);
    let at = |event: &str, t: u64, fields: Value| at(&file, event, t, fields);
    let mut lines = vec![at("SessionStart", 1, json!({}))];
    for (n, start) in starts.iter().enumerate() {
        let t = 10 * (n as u64 + 1);
        lines.push(at(
            "PreInvocation",
            t,
            json!({ "invocationNum": 0, "initialNumSteps": start, "lastUserInput": format!("p{n}") }),
        ));
        lines.push(at("Stop", t + 1, json!({ "fullyIdle": true })));
    }
    let studio = Studio::replayed(lines.iter().map(String::as_str));
    let session = studio.session("s").unwrap();
    session.turns.iter().map(|t| t.reply.clone()).collect()
}

/// A transcript of `records` for session `s`, in a folder that lasts while the first value does.
fn transcript_of(records: &[Value]) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("s/.system_generated/logs");
    std::fs::create_dir_all(&logs).unwrap();
    let file = logs.join("transcript_full.jsonl");
    let text: String = records.iter().map(|r| format!("{r}\n")).collect();
    std::fs::write(&file, text).unwrap();
    (dir, file.display().to_string())
}

/// Hook line `event` of session `s`, whose transcript is `file`.
fn at(file: &str, event: &str, t: u64, fields: Value) -> String {
    let mut l: Value = serde_json::from_str(&line("s", event, t, fields)).unwrap();
    l["transcriptPath"] = file.into();
    l.to_string()
}

/// A turn's start the hook took late (`studio_late`), as agy's backgrounded hooks land in any order
/// (#861), is of a turn already past: taken after its turn's `Stop` it opens no turn, and taken
/// while a later turn runs it leaves that turn's start, so that turn's `Stop` takes its own reply.
#[test]
fn an_agy_turn_start_the_hook_took_late_opens_no_turn_and_leaves_the_running_turns_reply() {
    let records = [
        json!({ "step_index": 0, "created_at": "2026-11-15T10:22:44Z", "type": "USER_INPUT" }),
        json!({ "step_index": 1, "created_at": "2026-11-15T10:22:44Z", "type": "PLANNER_RESPONSE", "content": "first" }),
        json!({ "step_index": 2, "created_at": "2026-11-15T10:22:44Z", "type": "USER_INPUT" }),
        json!({ "step_index": 3, "created_at": "2026-11-15T10:22:44Z", "type": "PLANNER_RESPONSE", "content": "second" }),
    ];
    let (_dir, file) = transcript_of(&records);
    let start = |t: u64, steps: u64, late: bool| {
        let fields = json!({ "invocationNum": 0, "initialNumSteps": steps, "lastUserInput": format!("p{steps}"), "studio_late": late });
        at(&file, "PreInvocation", t, fields)
    };
    let stop = |t: u64| at(&file, "Stop", t, json!({ "fullyIdle": true }));
    // Each case: the lines after the session's start, and the replies of its turns.
    let cases = [
        (
            "the second turn's start taken after its stop",
            vec![start(10, 0, false), stop(11), stop(21), start(20, 2, true)],
            vec!["first"],
        ),
        (
            "the first turn's start taken while the second runs",
            vec![start(20, 2, false), start(10, 0, true), stop(21)],
            vec!["second"],
        ),
    ];
    for (case, after, replies) in cases {
        let mut lines = vec![at(&file, "SessionStart", 1, json!({}))];
        lines.extend(after);
        let studio = Studio::replayed(&lines);
        let session = studio.session("s").unwrap();
        let got: Vec<&str> = session.turns.iter().map(|t| t.reply.as_str()).collect();
        assert_eq!(got, replies, "{case}");
        assert_eq!(session.state, State::YourTurn, "{case}");
    }
}

#[test]
fn a_replayed_turn_that_ends_on_a_tool_result_takes_no_later_reply() {
    let records = [
        json!({ "step_index": 0, "created_at": "2026-11-15T10:22:44Z", "type": "USER_INPUT" }),
        json!({ "step_index": 1, "created_at": "2026-11-15T10:22:44Z", "type": "PLANNER_RESPONSE", "content": "", "tool_calls": [{}] }),
        json!({ "step_index": 2, "created_at": "2026-11-15T10:22:44Z", "type": "GENERIC" }),
        json!({ "step_index": 3, "created_at": "2026-11-15T10:22:44Z", "type": "USER_INPUT" }),
        json!({ "step_index": 4, "created_at": "2026-11-15T10:22:44Z", "type": "PLANNER_RESPONSE", "content": "second" }),
    ];
    assert_eq!(replayed_replies(&records, &[1, 4]), ["", "second"]);
}

#[test]
fn a_system_message_while_a_tool_runs_does_not_end_the_turn() {
    let records = [
        json!({ "step_index": 0, "created_at": "2026-11-15T10:22:44Z", "type": "USER_INPUT" }),
        json!({ "step_index": 1, "created_at": "2026-11-15T10:22:44Z", "type": "PLANNER_RESPONSE", "content": "Starting it now.", "tool_calls": [{}] }),
        json!({ "step_index": 2, "created_at": "2026-11-15T10:22:44Z", "type": "SYSTEM_MESSAGE" }),
        json!({ "step_index": 3, "created_at": "2026-11-15T10:22:44Z", "type": "PLANNER_RESPONSE", "content": "All done." }),
    ];
    assert_eq!(replayed_replies(&records, &[1]), ["All done."]);
}

/// agy's `ask_question` and `ask_permission` tools wait on Daniel from their `PreToolUse` to their
/// `PostToolUse` (#862); an ordinary call does not, and no other call keeps it waiting once the
/// question's ends. `fixtures/agy/needs-you.jsonl` is a real interactive run (agy 1.5.20): `agy -i`
/// told to use `ask_question`, which Daniel answered "alpha"; its folder is written
/// `/Users/me/work/ask`. Its question call's lines are renamed here to check the other tool and an
/// ordinary one, and a command that runs beside the question is made from its start.
#[test]
fn an_agy_question_or_permission_tool_needs_you_until_its_call_ends() {
    const RUN: &str = include_str!("fixtures/agy/needs-you.jsonl");
    let session = "7d165897-a34b-4f62-990f-ac90ffce0e25";
    let lines: Vec<&str> = RUN.lines().collect();
    // A `run_command` at step 9 that starts before the question and still runs after it.
    let beside = {
        let mut line: Value = serde_json::from_str(lines[2]).unwrap();
        line["stepIdx"] = 9.into();
        line["toolCall"] = json!({ "name": "run_command", "args": { "CommandLine": "sleep 9" } });
        line.to_string()
    };
    // The question's `PreToolUse` is the third line, its `PostToolUse` the fourth.
    for (tool, waits, running_beside) in [
        ("ask_question", true, false),
        ("ask_permission", true, false),
        ("read_file", false, false),
        ("ask_question", true, true),
    ] {
        let rename = |n: usize| {
            let mut line: Value = serde_json::from_str(lines[n]).unwrap();
            line["toolCall"]["name"] = tool.into();
            line.to_string()
        };
        let mut log: Vec<String> = lines[..2].iter().map(ToString::to_string).collect();
        log.extend(running_beside.then(|| beside.clone()));
        log.push(rename(2));
        let asking = Studio::replayed(&log);
        let session_asking = asking.session(session).unwrap();
        assert_eq!(
            session_asking.state == State::NeedsYou,
            waits,
            "{tool}, beside: {running_beside}"
        );
        assert!(session_asking.questions.is_empty(), "{tool}");
        if tool == "ask_permission" {
            assert_eq!(
                session_asking.asker.as_ref().unwrap().on,
                studio_core::WaitingOn::Permission
            );
        }
        log.push(rename(3));
        let moved = Studio::replayed(&log);
        assert_ne!(
            moved.session(session).unwrap().state,
            State::NeedsYou,
            "{tool}, beside: {running_beside}"
        );
    }
}

/// A turn that ended on an error says so in one line, the agent's own words once (#1672): agy's `Stop` then has the
/// `terminationReason` `ERROR` and an `error`, which says its reason twice, wrapped. The first row's is of a recorded turn. The
/// other reasons are recorded ends of a turn that finished. A row: the case, its `Stop`'s fields and the turn's error.
#[test]
fn an_agy_turn_that_ended_on_an_error_says_the_agents_reason() {
    let quota = "generating and executing: transport error (ResourceExhausted, HTTP 429): Individual quota reached. Please \
                 upgrade your subscription to increase your limits. Resets in 1h10m5s.: RESOURCE_EXHAUSTED (code 429): \
                 Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 1h10m5s.";
    let rows = [
        (
            "a quota error",
            json!({ "terminationReason": "ERROR", "error": quota, "fullyIdle": true }),
            Some(
                "Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 1h10m5s.",
            ),
        ),
        (
            "an error of another shape, over two lines",
            json!({ "terminationReason": "ERROR", "error": "the stream broke\n  (code 7): " }),
            Some("the stream broke (code 7):"),
        ),
        (
            "an error with no text",
            json!({ "terminationReason": "ERROR" }),
            Some(""),
        ),
        (
            "a turn that finished",
            json!({ "terminationReason": "NO_TOOL_CALL", "fullyIdle": true }),
            None,
        ),
        (
            "one that ended on a last step",
            json!({ "terminationReason": "TERMINAL_STEP_TYPE", "fullyIdle": true }),
            None,
        ),
    ];
    for (case, stop, error) in rows {
        let lines = [
            line("s", "SessionStart", 1, json!({})),
            line(
                "s",
                "PreInvocation",
                2,
                json!({ "invocationNum": 0, "initialNumSteps": 1, "lastUserInput": "go" }),
            ),
            line("s", "Stop", 3, stop),
        ];
        let studio = Studio::replayed(&lines);
        let session = studio.session("s").unwrap();
        assert_eq!(session.turns[0].error.as_deref(), error, "{case}");
        assert_eq!(session.state, State::YourTurn, "{case}");
    }
}

/// Hook line `event` of `session`, started from conversation `root`, as agy 1.5.22 and later send it: every line names
/// the root, which for a session of its own is itself.
fn rooted(root: &str, session: &str, event: &str, at: u64, fields: Value) -> String {
    let fields = common::with(fields, json!({ "rootConversationId": root })).to_string();
    line(session, event, at, serde_json::from_str(&fields).unwrap())
}

/// The start of a turn of `session`, asked `prompt`.
fn turn_start(root: &str, session: &str, at: u64, prompt: &str) -> String {
    let fields = json!({ "invocationNum": 0, "initialNumSteps": 1, "lastUserInput": prompt });
    rooted(root, session, "PreInvocation", at, fields)
}

/// Call `step` of `session`: tool `name` with `args`, at its `PreToolUse` or `PostToolUse`.
fn call(
    root: &str,
    session: &str,
    event: &str,
    at: u64,
    step: u64,
    name: &str,
    args: Value,
) -> String {
    let fields = json!({ "stepIdx": step, "toolCall": { "name": name, "args": args } });
    rooted(root, session, event, at, fields)
}

/// The start and the end of the call by which `session` starts worker `child`, whose `result` names it as agy's does.
fn spawn(root: &str, session: &str, child: &str, at: u64, step: u64, role: &str) -> [String; 2] {
    let args = json!({ "Prompt": format!("{role}, please.\nAll of it."), "Role": role, "TypeName": "self" });
    let result = format!(
        "Created the following subagent:\n{{\n  \"conversationId\":  \"{child}\",\n  \"workspaceUris\":  []\n}}\nThe \
         subagent will send you a message when it has completed its task {{or requires guidance}}."
    );
    let end = json!({ "stepIdx": step, "error": "", "result": result,
        "toolCall": { "name": "invoke_subagent", "args": args } });
    [
        call(
            root,
            session,
            "PreToolUse",
            at,
            step,
            "invoke_subagent",
            args,
        ),
        rooted(root, session, "PostToolUse", at + 1, end),
    ]
}

fn list(args: &str) -> Value {
    json!({ "CommandLine": args })
}

/// A root with two workers, in the order a real run's lines came (agy 1.5.22 and later): each worker's first line lands
/// between its spawn's start and end, or just after it, the root's turn ends while they work, and each one's report wakes it.
/// The workers' steps have the numbers of the root's and of each other's.
pub(crate) fn root_with_two_workers() -> Vec<String> {
    let stop = |session: &str, at: u64, idle: bool| {
        let fields = json!({ "fullyIdle": idle, "terminationReason": "NO_TOOL_CALL" });
        rooted("root", session, "Stop", at, fields)
    };
    let [a_starts, a_started] = spawn("root", "root", "worker-a", 20, 2, "Standards Reviewer");
    let [b_starts, b_started] = spawn("root", "root", "worker-b", 22, 3, "Spec Reviewer");
    vec![
        rooted("root", "root", "SessionStart", 1, json!({})),
        turn_start("root", "root", 10, "review it"),
        a_starts,
        a_started,
        rooted("root", "worker-a", "SessionStart", 21, json!({})),
        b_starts,
        rooted("root", "worker-b", "SessionStart", 22, json!({})),
        b_started,
        turn_start("root", "worker-a", 24, "Standards Reviewer, please."),
        turn_start("root", "worker-b", 25, "Spec Reviewer, please."),
        call(
            "root",
            "root",
            "PreToolUse",
            26,
            4,
            "run_command",
            list("sleep 9"),
        ),
        call(
            "root",
            "worker-a",
            "PreToolUse",
            27,
            4,
            "run_command",
            list("cat a.txt"),
        ),
        call(
            "root",
            "worker-a",
            "PostToolUse",
            28,
            4,
            "run_command",
            list("cat a.txt"),
        ),
        call(
            "root",
            "worker-b",
            "PreToolUse",
            29,
            4,
            "run_command",
            list("cat b.txt"),
        ),
        stop("worker-a", 40, true),
    ]
}

/// Since 1.5.22 every payload names its root conversation (#1786): one with another root than itself is the root's
/// subagent, with a name, steps and an end of its own, and no row beside it. What it does moves nothing of its session's.
#[test]
fn an_agy_root_with_two_workers_is_one_session_with_two_subagents() {
    use studio_core::{Parent, Status};
    let mut lines = root_with_two_workers();
    // Its model, the latest one named, is not the session's.
    let model = json!({ "fullyIdle": true, "modelName": "small" });
    lines.push(rooted("root", "worker-a", "Stop", 40, model));
    let studio = Studio::replayed(&lines);
    assert_eq!(studio.sessions().len(), 1);
    let root = studio.session("root").unwrap();
    let agents: Vec<_> = (root.agents.iter())
        .map(|a| {
            let step = a
                .agent
                .last_step
                .as_ref()
                .and_then(|s| s.command.as_deref());
            (
                a.agent.id.as_str(),
                a.name.as_str(),
                &a.parent,
                step,
                a.ended_at,
            )
        })
        .collect();
    assert_eq!(
        agents,
        [
            (
                "worker-a",
                "Standards Reviewer",
                &Parent::Session,
                Some("cat a.txt"),
                Some(40)
            ),
            (
                "worker-b",
                "Spec Reviewer",
                &Parent::Session,
                Some("cat b.txt"),
                None
            ),
        ]
    );
    assert_eq!(root.agents[0].status, Status::Completed);
    assert_eq!(root.agents[1].status, Status::Running);
    assert_eq!(
        root.agents[0].prompt,
        "Standards Reviewer, please.\nAll of it."
    );
    assert_eq!(root.turns.len(), 1);
    assert_eq!(root.prompts.len(), 1);
    assert_eq!(root.model.as_deref(), Some("m"));
    let step = root.agent.last_step.as_ref().unwrap();
    assert_eq!(step.command.as_deref(), Some("sleep 9"));
    assert_eq!(
        root.agent.step_span.unwrap().end,
        None,
        "a worker's end of step 4"
    );
    assert_eq!(root.state, State::Running);
    // Its id names its session from then on, as every place that finds a session by a line's id reads it.
    assert_eq!(studio.session("worker-a").unwrap().agent.id, "root");
    assert_eq!(
        studio.ids_in_memory("root"),
        ["root", "worker-a", "worker-b"]
    );
}

/// The root wakes for the first report while the second worker goes on, whose lines are later: the turn is named after the
/// one that ended. Once nothing runs any more, a worker that sent no `Stop` ended too, at its last event.
#[test]
fn an_agy_root_woken_by_a_worker_names_the_one_that_ended() {
    let idle =
        |at: u64, idle: bool| rooted("root", "root", "Stop", at, json!({ "fullyIdle": idle }));
    let mut lines = root_with_two_workers();
    lines.extend([
        call(
            "root",
            "worker-b",
            "PreToolUse",
            41,
            5,
            "run_command",
            list("cat c.txt"),
        ),
        idle(41, false),
        turn_start("root", "root", 42, "review it"),
        idle(43, false),
    ]);
    let mut studio = Studio::replayed(&lines);
    let root = studio.session("root").unwrap();
    assert_eq!(root.turns[1].prompt, "worker Standards Reviewer returned");
    assert_eq!(root.agents[1].ended_at, None);
    // The next report wakes it before its worker's `Stop` lands.
    studio.apply(&call(
        "root",
        "worker-b",
        "PostToolUse",
        44,
        5,
        "run_command",
        list("cat c.txt"),
    ));
    studio.apply(&turn_start("root", "root", 45, "review it"));
    let root = studio.session("root").unwrap();
    assert_eq!(root.turns[2].prompt, "worker Spec Reviewer returned");
    studio.apply(&idle(50, true));
    assert_eq!(studio.session("root").unwrap().agents[1].ended_at, Some(44));
}

/// The lines of a worker that wrote a file, then `after`, whose transcript holds its last message.
fn worker_that_edits(after: Vec<String>) -> (tempfile::TempDir, Vec<String>) {
    let transcript = [
        json!({ "step_index": 0, "type": "USER_INPUT" }),
        json!({ "step_index": 1, "type": "PLANNER_RESPONSE", "content": "Fine.\nAll of it." }),
    ];
    let (dir, file) = transcript_of(&transcript);
    let edit = json!({ "TargetFile": "/tmp/agy-fixture/a.txt" });
    let write =
        |event: &str, at: u64| call("root", "worker", event, at, 2, "write_file", edit.clone());
    let mut lines = vec![
        turn_start("root", "worker", 10, "Review it.\nAll of it."),
        write("PreToolUse", 20),
        write("PostToolUse", 21),
    ];
    lines.extend(after);
    let at_file = |line: String| {
        let mut line: Value = serde_json::from_str(&line).unwrap();
        line["transcriptPath"] = file.clone().into();
        line.to_string()
    };
    (dir, lines.into_iter().map(at_file).collect())
}

/// A worker's lines can come before its root's first, as when plotkeeper was connected while they ran: it is a session of
/// its own until the root is there, then a subagent of it, with its steps, its end and what it asks. A row: the case, the
/// worker's lines after its first call, the root's first line, and the worker's status, end and last message then.
#[test]
fn an_agy_worker_seen_before_its_root_joins_it_once_the_root_is_there() {
    use studio_core::{Parent, Status};
    let question = json!({ "questions": [{ "question": "Which one?" }] });
    let asks = |event: &str, at: u64| {
        call(
            "root",
            "worker",
            event,
            at,
            3,
            "ask_question",
            question.clone(),
        )
    };
    let stop = |fields: Value| rooted("root", "worker", "Stop", 30, fields);
    let prompt = turn_start("root", "root", 40, "review it");
    let [_, spawned] = spawn("root", "root", "worker", 39, 2, "Reviewer");
    let rows = [
        (
            "one that works",
            vec![],
            prompt.clone(),
            (Status::Running, None, None),
        ),
        (
            "one that asks",
            vec![asks("PreToolUse", 30)],
            rooted("root", "root", "SessionStart", 40, json!({})),
            (Status::Running, None, None),
        ),
        (
            "one that ended, whose spawn's end is the root's first line",
            vec![stop(json!({ "fullyIdle": true }))],
            spawned,
            (Status::Completed, Some(30), Some("Fine.")),
        ),
        (
            "one that ended on an error",
            vec![stop(
                json!({ "terminationReason": "ERROR", "error": "no quota" }),
            )],
            prompt,
            (Status::Ended("failed".into()), Some(30), Some("Fine.")),
        ),
    ];
    for (case, after, first_of_root, (status, ended_at, result)) in rows {
        let asks_you = !after.is_empty() && ended_at.is_none();
        let (_dir, lines) = worker_that_edits(after);
        let mut studio = Studio::replayed(&lines);
        let alone = studio.session("worker").unwrap();
        assert_eq!(alone.agent.id, "worker", "{case}: with no root yet");
        assert!(alone.agents.is_empty(), "{case}");

        studio.select("worker");
        studio.apply(&first_of_root);
        assert_eq!(studio.sessions().len(), 1, "{case}");
        let root = studio.session("root").unwrap();
        let [worker] = root.agents.as_slice() else {
            panic!("{case}: {:?}", root.agents)
        };
        assert_eq!(worker.agent.id, "worker", "{case}");
        assert_eq!(worker.parent, Parent::Session, "{case}");
        assert_eq!(worker.kind, studio_core::Kind::Worker, "{case}");
        assert_eq!(worker.agent.started_at, 10, "{case}");
        assert_eq!(worker.prompt, "Review it.\nAll of it.", "{case}");
        assert_eq!(
            (&worker.status, worker.ended_at, worker.result.as_deref()),
            (&status, ended_at, result),
            "{case}"
        );
        assert_eq!(
            worker.message,
            if result.is_some() {
                "Fine.\nAll of it."
            } else {
                ""
            },
            "{case}"
        );
        assert_eq!(root.state == State::NeedsYou, asks_you, "{case}");
        assert_eq!(
            root.asker.as_ref().and_then(|a| a.agent.as_deref()),
            asks_you.then_some("worker"),
            "{case}"
        );
        assert_eq!(studio.ids_in_memory("root"), ["root", "worker"], "{case}");
        // He looked at the worker's row: its view shows in the root's.
        let shown = studio.selection().unwrap();
        assert_eq!(
            (shown.session.agent.id.as_str(), shown.agent),
            ("root", Some("worker")),
            "{case}"
        );

        // What the worker does next is its own in the root's session: the end of its question's call closes it.
        if asks_you {
            studio.apply(&asks("PostToolUse", 50));
            let root = studio.session("root").unwrap();
            assert_ne!(root.state, State::NeedsYou, "{case}");
            assert_eq!(root.agents.len(), 1, "{case}");
            assert!(root.agents[0].agent.step_span.unwrap().end.is_some());
        }
    }
}

/// A worker's turn and its question, then the first lines of the root that started it.
pub(crate) fn worker_before_its_root() -> Vec<String> {
    let asks = json!({ "questions": [{ "question": "Which one?" }] });
    vec![
        turn_start("root", "worker", 10, "Review it."),
        call(
            "root",
            "worker",
            "PreToolUse",
            20,
            2,
            "run_command",
            list("ls"),
        ),
        call(
            "root",
            "worker",
            "PostToolUse",
            21,
            2,
            "run_command",
            list("ls"),
        ),
        call(
            "root",
            "worker",
            "PreToolUse",
            30,
            3,
            "ask_question",
            asks.clone(),
        ),
        turn_start("root", "root", 40, "go on"),
        call("root", "worker", "PostToolUse", 50, 3, "ask_question", asks),
        rooted("root", "root", "Stop", 60, json!({ "fullyIdle": false })),
    ]
}

/// What a worker asks shows on its session's row, with the worker's name on it (#1786), also when it is a worker's worker,
/// which shows one level up. Neither the root's turn's end nor its call of the same number closes it.
#[test]
fn an_agy_workers_question_needs_you_on_its_sessions_row() {
    use studio_core::Parent;
    let question = json!({ "questions": [{ "question": "Which one?" }] });
    let mut lines = vec![
        rooted("root", "root", "SessionStart", 1, json!({})),
        turn_start("root", "root", 2, "go"),
        call(
            "root",
            "root",
            "PreToolUse",
            3,
            9,
            "run_command",
            list("ls"),
        ),
    ];
    lines.extend(spawn("root", "root", "worker", 4, 10, "Reviewer"));
    lines.push(turn_start("root", "worker", 6, "Reviewer, please."));
    lines.extend(spawn("root", "worker", "helper", 7, 2, "Searcher"));
    lines.extend([
        turn_start("root", "helper", 9, "Searcher, please."),
        call(
            "root",
            "helper",
            "PreToolUse",
            10,
            9,
            "ask_question",
            question.clone(),
        ),
    ]);
    let mut studio = Studio::replayed(&lines);
    let own = [
        call(
            "root",
            "root",
            "PostToolUse",
            11,
            9,
            "run_command",
            list("ls"),
        ),
        rooted("root", "root", "Stop", 12, json!({ "fullyIdle": false })),
    ];
    for line in [None, Some(&own[0]), Some(&own[1])] {
        line.map(|line| studio.apply(line));
        let root = studio.session("root").unwrap();
        assert_eq!(root.state, State::NeedsYou, "after {line:?}");
        let asker = root.asker.as_ref().unwrap();
        assert_eq!(asker.agent.as_deref(), Some("helper"));
        assert_eq!(
            asker.on,
            studio_core::WaitingOn::Question {
                text: Some("Which one?".into())
            }
        );
    }
    let root = studio.session("root").unwrap();
    let agents: Vec<_> = root
        .agents
        .iter()
        .map(|a| (a.name.as_str(), &a.parent))
        .collect();
    assert_eq!(
        agents,
        [
            ("Reviewer", &Parent::Session),
            ("Searcher", &Parent::Session)
        ]
    );
    assert_eq!(studio.sessions().len(), 1);

    studio.apply(&call(
        "root",
        "helper",
        "PostToolUse",
        13,
        9,
        "ask_question",
        question,
    ));
    assert_eq!(studio.session("root").unwrap().state, State::YourTurn);
}

/// A worker is a session of its own when no payload names its root, when plotkeeper knows no session of that root, and when
/// its row is from before plotkeeper read the root (#1786): the state an earlier version saved has none. That row stays
/// where it was, and so does one that has a file of its own, whatever its lines and its root's say later.
#[test]
fn an_agy_worker_with_no_root_known_or_a_row_from_before_stays_a_session_of_its_own() {
    let unrooted = |line: &String| {
        let mut line: Value = serde_json::from_str(line).unwrap();
        line.as_object_mut().unwrap().remove("rootConversationId");
        line.to_string()
    };
    let start = |session: &str, at: u64| turn_start("root", session, at, "go");
    let step = call(
        "root",
        "worker",
        "PreToolUse",
        30,
        2,
        "run_command",
        list("ls"),
    );
    let alone = |studio: &Studio, case: &str| {
        let worker = studio.session("worker").unwrap();
        assert_eq!(worker.agent.id, "worker", "{case}");
        let step = worker.agent.last_step.as_ref();
        assert_eq!(
            step.and_then(|s| s.command.as_deref()),
            Some("ls"),
            "{case}"
        );
        let root = studio.session("root");
        assert!(root.is_none_or(|root| root.agents.is_empty()), "{case}");
    };

    let mut lines = vec![start("root", 1)];
    lines.extend(spawn("root", "root", "worker", 2, 2, "Reviewer"));
    lines.extend([start("worker", 20), step.clone()]);
    let below = Studio::replayed(lines.iter().map(unrooted));
    alone(&below, "agy below 1.5.22");

    alone(
        &Studio::replayed([start("worker", 20), step.clone()]),
        "no root",
    );

    // What such a worker starts names the same root, so it is no subagent of the worker: it shows once.
    let mut nested = vec![start("worker", 20)];
    nested.extend(spawn("root", "worker", "helper", 21, 1, "Searcher"));
    nested.extend([start("helper", 23), step.clone()]);
    let nested = Studio::replayed(nested);
    alone(&nested, "one that started another");
    let agents = &nested.session("worker").unwrap().agents;
    assert_eq!((nested.sessions().len(), agents.len()), (2, 0));

    let mut from_before = Studio::default();
    let saved =
        Studio::replayed([start("root", 1), start("worker", 20)].iter().map(unrooted)).save();
    // `replayed` reads no day file, and a state is resumed only in one.
    let saved = String::from_utf8(saved)
        .unwrap()
        .replace(r#""file":"""#, r#""file":"day""#);
    from_before
        .resume(saved.as_bytes(), |_| Some(u64::MAX))
        .expect("it reads");
    for line in [&step, &rooted("root", "root", "Stop", 40, json!({}))] {
        from_before.apply(line);
    }
    alone(&from_before, "a row an earlier version saved");

    let mut with_file = Studio::replayed([start("worker", 20)]);
    let stored = with_file.stored("worker").unwrap();
    with_file.let_go(&["worker".into()]);
    with_file.come_back(stored);
    for line in [&start("root", 25), &step] {
        with_file.apply(line);
    }
    alone(&with_file, "one with a file of its own");
}

/// A worker's log is its own conversation's transcript, beside its session's.
#[test]
fn an_agy_workers_log_is_read_from_its_own_transcript() {
    let studio = Studio::replayed([
        turn_start(PARENT, PARENT, 1_794_738_000_000, "go"),
        turn_start(PARENT, CHILD, 1_794_738_000_001, "look"),
    ]);
    let file = studio.subagent_log_file(PARENT, CHILD, 0).unwrap();
    let log = file.read().unwrap();
    let own = format!(
        "{}/{CHILD}/.system_generated/logs/transcript_full.jsonl",
        brain()
    );
    assert!(!log.entries.is_empty());
    assert_eq!(log.offset, std::fs::metadata(own).unwrap().len());
}

/// A worker's own `Stop` ends it, as failed when its turn ended on an error, but not while it waits for what it started
/// itself. No spawn of it is in the log here, and it is its session's all the same. A row: the `Stop`, then the worker's
/// status and end.
#[test]
fn an_agy_workers_stop_ends_it_unless_it_waits() {
    use studio_core::{Parent, Status};
    let rows = [
        (json!({ "fullyIdle": true }), Status::Completed, Some(4)),
        (json!({}), Status::Completed, Some(4)),
        (json!({ "fullyIdle": false }), Status::Running, None),
        (
            json!({ "fullyIdle": false, "terminationReason": "ERROR", "error": "no quota" }),
            Status::Ended("failed".into()),
            Some(4),
        ),
    ];
    for (stop, status, ended_at) in rows {
        let lines = [
            turn_start("root", "root", 1, "go"),
            turn_start("root", "worker", 2, "look"),
            rooted("root", "worker", "Stop", 4, stop.clone()),
        ];
        // agy's hooks run in the background, so its `Stop` can be its first line to land.
        let first = Studio::replayed([&lines[0], &lines[2]]);
        let worker = &first.session("root").unwrap().agents[0];
        assert_eq!(
            (&worker.status, worker.ended_at),
            (&status, ended_at),
            "{stop}: alone"
        );
        let studio = Studio::replayed(&lines);
        let root = studio.session("root").unwrap();
        assert_eq!(
            root.state,
            State::Running,
            "{stop}: its session's turn goes on"
        );
        assert_eq!(root.turns[0].error, None, "{stop}");
        let worker = &root.agents[0];
        assert_eq!(worker.parent, Parent::Session, "{stop}");
        assert_eq!(
            (&worker.status, worker.ended_at),
            (&status, ended_at),
            "{stop}"
        );
    }
}

/// A root that comes back to memory by no line of its own, as when Daniel opens it, takes in a worker that has a row of its
/// own by then at its next line, not at the worker's: the worker never has two places.
#[test]
fn an_agy_worker_with_a_row_joins_a_root_that_came_back_at_the_roots_next_line() {
    let step = |at: u64| {
        call(
            "root",
            "worker",
            "PreToolUse",
            at,
            at,
            "run_command",
            list("ls"),
        )
    };
    let mut studio = Studio::replayed([turn_start("root", "root", 1, "go")]);
    let root = studio.stored("root").unwrap();
    studio.let_go(&["root".into()]);
    studio.apply(&step(2));
    studio.come_back(root);

    studio.apply(&step(3));
    assert_eq!(studio.session("worker").unwrap().agent.id, "worker");
    assert!(studio.session("root").unwrap().agents.is_empty());

    studio.apply(&rooted(
        "root",
        "root",
        "Stop",
        4,
        json!({ "fullyIdle": false }),
    ));
    assert_eq!(studio.sessions().len(), 1);
    assert_eq!(studio.session("root").unwrap().agents.len(), 1);
}

/// What a worker's lines say of its end holds in any order: a step it took before its `Stop` lands late and leaves it ended,
/// and a turn it starts after runs it again, also with no call. A row: the lines after its `Stop` at 10, then its status and end.
#[test]
fn an_agy_worker_runs_again_only_by_what_came_after_its_stop() {
    use studio_core::Status;
    let stop = |at: u64, fields: Value| rooted("root", "worker", "Stop", at, fields);
    let step =
        |event: &str, at: u64| call("root", "worker", event, at, 7, "run_command", list("ls"));
    let failed = json!({ "terminationReason": "ERROR", "error": "no quota" });
    let again = |at: u64| {
        let fields = json!({ "invocationNum": 0, "initialNumSteps": 8, "lastUserInput": "Again." });
        rooted("root", "worker", "PreInvocation", at, fields)
    };
    let rows = [
        (
            json!({}),
            vec![step("PreToolUse", 8), step("PostToolUse", 9)],
            Status::Completed,
            Some(10),
        ),
        (
            json!({}),
            vec![step("PreToolUse", 12)],
            Status::Running,
            None,
        ),
        (failed.clone(), vec![again(12)], Status::Running, None),
        (
            failed.clone(),
            vec![again(8)],
            Status::Ended("failed".into()),
            Some(10),
        ),
        (
            failed,
            vec![again(12), stop(14, json!({}))],
            Status::Completed,
            Some(14),
        ),
    ];
    for (n, (first, after, status, ended_at)) in rows.into_iter().enumerate() {
        let mut lines = vec![
            turn_start("root", "root", 1, "go"),
            turn_start("root", "worker", 2, "look"),
            stop(10, first),
        ];
        lines.extend(after);
        let studio = Studio::replayed(&lines);
        let root = studio.session("root").unwrap();
        let worker = &root.agents[0];
        assert_eq!(
            (&worker.status, worker.ended_at),
            (&status, ended_at),
            "row {n}"
        );
        assert_eq!(root.turns.len(), 1, "row {n}");
    }
}

/// What was said of a worker while it was a session of its own is not its session's once it joined: a name written for its
/// first prompt, a hide from a page that still showed its row, the end of its process.
#[test]
fn a_line_that_names_a_joined_agy_worker_leaves_its_session_as_it_was() {
    let mut studio = Studio::replayed([
        turn_start("root", "worker", 10, "Review it."),
        turn_start("root", "root", 20, "Ship it."),
    ]);
    let says = |id: &str, event: &str, fields: Value| common::event(id, event, "/w", 30, fields);
    studio.apply(&says(
        "root",
        studio_core::PROMPT_NAME,
        json!({ "studio_name": "Ship release" }),
    ));
    for line in [
        says(
            "worker",
            studio_core::PROMPT_NAME,
            json!({ "studio_name": "Review diff" }),
        ),
        says(
            "worker",
            studio_core::RENAME,
            json!({ "studio_name": "Review" }),
        ),
        says("worker", studio_core::DELETE, json!({})),
        says("worker", "SessionEnd", json!({ "reason": "process_gone" })),
    ] {
        studio.apply(&line);
        let root = studio.session("root").unwrap();
        assert_eq!(
            (root.prompt_name.as_deref(), root.name.as_deref()),
            (Some("Ship release"), None),
            "{line}"
        );
        assert_eq!(
            (root.is_deleted(), root.has_ended(), root.state),
            (false, false, State::Running),
            "{line}"
        );
    }
}

/// A state an older build saved again has a worker's id for its session's but not the root it names: its lines stay a worker's.
#[test]
fn an_agy_worker_stays_one_in_a_state_an_older_build_saved_again() {
    let lines = root_with_two_workers();
    let saved = String::from_utf8(Studio::replayed(&lines).save()).unwrap();
    let older = saved
        .replace(r#","root":"root""#, "")
        .replace(r#""file":"""#, r#""file":"day""#);
    assert_ne!(older.len(), saved.len());
    let mut studio = Studio::default();
    studio
        .resume(older.as_bytes(), |_| Some(u64::MAX))
        .expect("it reads");
    studio.apply(&turn_start("root", "worker-b", 50, "And the docs."));
    studio.apply(&rooted("root", "worker-b", "Stop", 60, json!({})));
    let root = studio.session("root").unwrap();
    assert_eq!((root.turns.len(), root.state), (1, State::Running));
    assert_eq!(root.agents[1].ended_at, Some(60));
}

/// A worker's hook records its own trees, and its line can land after its session's: the turn keeps the later tree as its end.
#[test]
fn an_agy_workers_earlier_end_tree_does_not_replace_its_sessions() {
    let line = |session: &str, event: &str, at: u64, mut fields: Value| {
        fields["cwd"] = "/w".into();
        rooted("root", session, event, at, fields)
    };
    let start = |session: &str, at: u64, tree: &str| {
        let fields = json!({ "invocationNum": 0, "initialNumSteps": 1, "lastUserInput": "go", "studio_turn_start": { "/w": tree } });
        line(session, "PreInvocation", at, fields)
    };
    let stop = |session: &str, at: u64, tree: &str| {
        line(
            session,
            "Stop",
            at,
            json!({ "studio_turn_end": { "/w": tree } }),
        )
    };
    // The root's own end tree, or none where its hook recorded none there.
    for (worker_at, root_end, end) in [
        (5, Some("root-end"), "root-end"),
        (12, Some("root-end"), "worker-end"),
        (5, None, "worker-end"),
    ] {
        let studio = Studio::replayed([
            start("root", 1, "root-start"),
            start("worker", 2, "worker-start"),
            root_end.map_or_else(
                || line("root", "Stop", 9, json!({})),
                |tree| stop("root", 9, tree),
            ),
            stop("worker", worker_at, "worker-end"),
        ]);
        let trees = studio.turn_trees("root", 0, "/w");
        assert_eq!(
            trees,
            Some(("root-start".into(), Some(end.into()))),
            "worker at {worker_at}"
        );
    }
}

/// A worker whose process ended before its root's first line has ended when it joins.
#[test]
fn an_agy_worker_whose_session_ended_joins_as_ended() {
    // It had no turn, whose end would say so.
    let gone = common::event(
        "worker",
        "SessionEnd",
        "/w",
        20,
        json!({ "reason": "process_gone" }),
    );
    let studio = Studio::replayed([
        rooted("root", "worker", "SessionStart", 10, json!({})),
        gone,
        turn_start("root", "root", 30, "go on"),
    ]);
    let root = studio.session("root").unwrap();
    assert_eq!(
        (root.state, root.agents[0].ended_at),
        (State::Running, Some(20))
    );
}

/// What two workers did before their root's first line comes with them, in the order they started: their calls, of no turn of
/// the session, their folder, and what one asks, which its end closes. A third one that starts in their worktree is no fork
/// of theirs, as an unknown agent of Claude Code's would be.
#[test]
fn what_agy_workers_did_before_their_root_comes_with_them() {
    let at_folder = |folder: &str, line: String| {
        let mut line: Value = serde_json::from_str(&line).unwrap();
        line["cwd"] = folder.into();
        line.to_string()
    };
    let asks = json!({ "questions": [{ "question": "Which one?" }] });
    let mut studio = Studio::with_roots(|folder| Some(folder.into()));
    for line in [
        turn_start("root", "a", 10, "Review it."),
        turn_start("root", "b", 12, "Test it."),
        call("root", "a", "PreToolUse", 13, 2, "run_command", list("ls")),
        call("root", "b", "PreToolUse", 14, 2, "ask_question", asks),
    ] {
        studio.apply(&at_folder("/w2", line));
    }
    studio.apply(&at_folder("/w", turn_start("root", "root", 20, "go on")));
    let root = studio.session("root").unwrap();
    let agents: Vec<_> = (root.agents.iter())
        .map(|a| (a.agent.id.as_str(), a.folder.as_deref()))
        .collect();
    assert_eq!(agents, [("a", Some("/w2")), ("b", Some("/w2"))]);
    let calls = root.ledger.rows().iter();
    let mut calls: Vec<_> = calls
        .map(|r| (r.call.as_str(), r.agent.as_deref(), r.turn))
        .collect();
    calls.sort_unstable();
    assert_eq!(calls, [("a/2", Some("a"), None), ("b/2", Some("b"), None)]);
    assert_eq!(root.state, State::NeedsYou);

    studio.apply(&at_folder(
        "/w2",
        rooted("root", "b", "Stop", 30, json!({})),
    ));
    studio.apply(&at_folder(
        "/w2",
        turn_start("root", "c", 31, "Write it up."),
    ));
    let root = studio.session("root").unwrap();
    assert_eq!((root.state, root.agents.len()), (State::Running, 3));
}

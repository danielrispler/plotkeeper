//! Saved state (danielrispler/plotkeeper#134): a launch that takes the state a replay made, and
//! replays only the log's tail, gives what a full replay of the log gives.

use serde_json::{Value, json};
use std::{fs, path::PathBuf};
use studio_core::{Position, StoredSession, Studio, line_session, whole_json};

/// The day file the tests' logs are read as.
const DAY: &str = "2026-12-02.jsonl";

/// The length of `log` when `file` is the day file it is read as.
fn len_of(log: &str) -> impl Fn(&str) -> Option<u64> + '_ {
    move |file| (file == DAY).then_some(log.len() as u64)
}

/// Every recorded log of the tests: Claude Code's, agy's, Codex's, Qwen Code's, Cursor's, Copilot's, OpenCode's and Cline's, as the log file holds them, each line
/// ending in a newline.
fn fixtures() -> Vec<(String, Vec<String>)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut found = Vec::new();
    for dir in [
        root.clone(),
        root.join("agy"),
        root.join("codex"),
        root.join("cursor"),
        root.join("qwen"),
        root.join("copilot"),
        root.join("opencode"),
        root.join("cline"),
    ] {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "jsonl") {
                let text = fs::read_to_string(&path).unwrap();
                let lines = text.lines().map(String::from).collect();
                found.push((path.display().to_string(), lines));
            }
        }
    }
    assert!(found.len() > 20, "the fixtures are found");
    found
}

fn file(lines: &[String]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

fn replayed(file: &str) -> Studio {
    let mut studio = Studio::default();
    studio.next_file(DAY);
    file.split_inclusive('\n').for_each(|l| studio.replay(l));
    studio
}

/// A studio that took the state of the log's first `at` lines and replayed what came after.
fn resumed(lines: &[String], at: usize) -> Studio {
    let saved = replayed(&file(&lines[..at])).save();
    let log = file(lines);
    let mut studio = Studio::default();
    let from = studio.resume(&saved, len_of(&log)).expect("it reads");
    let offset = file(&lines[..at]).len();
    assert_eq!(
        from,
        Position {
            file: DAY.into(),
            offset: offset as u64
        },
        "it goes on from where the state stopped"
    );
    log[..offset].lines().for_each(|l| studio.replay_pid(l));
    log[offset..]
        .split_inclusive('\n')
        .for_each(|l| studio.replay(l));
    studio
}

/// A session that grills with no issue, then triages one, Skill calls between, and whose reply asks a round of
/// questions, then a newer round (spec #967): its planning state, the command's issue and the round's block are saved
/// fields the pane's JSON leaves out.
fn planning() -> (String, Vec<String>) {
    // Each line of the first turn until 2 s, then of the second.
    let line = |name: &str, ms: u64, mut extra: serde_json::Value| {
        extra["prompt_id"] = if ms < 2_000 { "p1" } else { "p2" }.into();
        crate::common::event("s1", name, "/w", 1_800_000_000_000 + ms, extra)
    };
    let skill = |ms: u64, skill: &str| {
        let call = serde_json::json!({ "tool_name": "Skill", "tool_input": { "skill": skill }, "tool_use_id": format!("s{ms}") });
        line("PreToolUse", ms, call)
    };
    let prompt = |ms: u64, prompt: &str| {
        line(
            "UserPromptSubmit",
            ms,
            serde_json::json!({ "prompt": prompt }),
        )
    };
    let round = |ms: u64| {
        let round = serde_json::json!({ "studio_turn": "s1@1800000004000", "studio_questions": 2 });
        crate::common::event(
            "s1",
            studio_core::ROUND,
            "/w",
            1_800_000_000_000 + ms,
            round,
        )
    };
    let lines = vec![
        prompt(0, "/grilling"),
        skill(1_000, "tdd"),
        prompt(2_000, "/triage 935"),
        skill(3_000, "grill-with-docs"),
        line("Stop", 4_000, serde_json::json!({})),
        round(4_500),
        round(5_000),
    ];
    ("planning, built here".into(), lines)
}

/// A resume starts a new process between two events of the same session.
fn resumed_pid() -> (String, Vec<String>) {
    let lines = [(10, 100), (20, 200), (30, 200)].map(|(ms, pid)| {
        crate::common::event(
            "s",
            "SessionStart",
            "/w",
            ms,
            serde_json::json!({ "studio_pid": pid }),
        )
    });
    ("resumed pid".into(), lines.into())
}

/// A session Daniel cleared off the list, then ended.
fn cleared() -> (String, Vec<String>) {
    let line = |name: &str, ms: u64, extra| crate::common::event("s", name, "/w", ms, extra);
    let lines = [
        line("UserPromptSubmit", 10, json!({ "prompt": "Go." })),
        line("Stop", 20, json!({})),
        line(studio_core::CLEAR, 30, json!({})),
        line("SessionEnd", 40, json!({ "reason": "other" })),
    ];
    ("cleared, built here".into(), lines.into())
}

/// A result of the first prompt that lands once the second's turn runs (#1601), saved before it.
fn late() -> (String, Vec<String>) {
    let line = |name: &str, ms: u64, extra| crate::common::event("s", name, "/w", ms, extra);
    let read = json!({ "prompt_id": "p1", "tool_name": "Read", "tool_use_id": "t", "tool_input": { "file_path": "/w/a" } });
    let lines = [
        line(
            "UserPromptSubmit",
            10,
            json!({ "prompt_id": "p1", "prompt": "Go." }),
        ),
        line("PreToolUse", 20, read.clone()),
        line(
            "UserPromptSubmit",
            30,
            json!({ "prompt_id": "p2", "prompt": "On." }),
        ),
        line("PostToolUse", 40, read),
    ];
    ("a late result, built here".into(), lines.into())
}

/// An agy session with two workers, each a conversation of its own whose lines go to that session (#1786).
fn workers() -> (String, Vec<String>) {
    let lines = crate::agy::root_with_two_workers();
    ("agy's workers, built here".into(), lines)
}

/// One whose worker's lines came first. It is no case of a session that left memory: a worker with a file stays alone.
fn worker_first() -> (String, Vec<String>) {
    let lines = crate::agy::worker_before_its_root();
    ("agy's worker before its root, built here".into(), lines)
}

/// Codex's two workers, with what its session's file and one's own say of them between their lines (#1785).
fn codex_workers() -> (String, Vec<String>) {
    let mut lines = crate::codex::two_workers();
    let says = |name: &str, at: u64, of: Value| {
        let line = json!({ "studio_agent": "codex", "session_id": "thr_7f3c2a", "hook_event_name": name,
            "studio_received_ms": at });
        crate::common::with(line, of)
    };
    let started = |id: &str, call: &str| {
        let of = json!({ "studio_subagent": id, "tool_use_id": call });
        says(studio_core::SUBAGENT_STARTED, 12, of)
    };
    let ended = json!({ "studio_subagent": "a-1", "studio_status": "failed" });
    lines.insert(11, started("a-1", "s-1"));
    lines.push(started("a-2", "s-2"));
    lines.push(says(studio_core::SUBAGENT_ENDED, 17, ended));
    ("Codex's workers, built here".into(), lines)
}

/// The planning session's saved state holds its round's block: resumed before the newer round, it needs Daniel since
/// that round.
/// A round's block, and Codex's question (#1435), which no call holds.
#[test]
fn saved_state_holds_a_block_that_no_call_holds() {
    let codex =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/codex/question.jsonl");
    let codex: Vec<String> = fs::read_to_string(codex)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    let (_, planning) = planning();
    for (lines, at, id, since) in [
        (&planning[..], planning.len() - 1, "s1", 1_800_000_005_000),
        // Saved once the question's call returned, then Codex goes to sleep.
        (
            &codex[..5],
            4,
            "01a29c30-ee2b-7100-b5e5-67acc3bc703c",
            1_797_916_827_638,
        ),
    ] {
        let studio = resumed(lines, at);
        let session = studio.session(id).unwrap();
        let since = Some(since);
        let asked = session.asker.as_ref().map(|a| a.since);
        assert_eq!(
            (session.state, asked),
            (studio_core::State::NeedsYou, since),
            "{id}"
        );
    }
}

#[test]
fn a_launch_with_saved_state_gives_what_a_full_replay_gives() {
    let mut run_again = false;
    for (name, lines) in [
        resumed_pid(),
        planning(),
        cleared(),
        late(),
        workers(),
        worker_first(),
        codex_workers(),
    ]
    .into_iter()
    .chain(fixtures())
    {
        let studio = replayed(&file(&lines));
        run_again |= (studio.sessions().iter())
            .flat_map(|s| s.turns.iter().flat_map(|t| &t.checks))
            .any(|check| check.runs.len() > 1);
        let full = format!("{studio:#?}");
        // At the log's end nothing is replayed, so the state alone holds every run of a check, which the page's JSON
        // trims (#1436).
        for at in [
            1,
            lines.len() / 2,
            lines.len().saturating_sub(1),
            lines.len(),
        ] {
            let restored = format!("{:#?}", resumed(&lines, at));
            assert!(
                restored == full,
                "{name}, restored after {at} of {} lines",
                lines.len()
            );
        }
    }
    assert!(run_again, "a fixture runs a check twice in a turn");
}

/// A state of another format, one that does not read, or one whose day file is gone or shorter than its position, is
/// ignored, and the replay reads the whole log.
#[test]
fn saved_state_of_another_format_or_beside_a_shorter_or_missing_day_file_is_ignored() {
    let (_, lines) = fixtures()
        .into_iter()
        .find(|(n, _)| n.ends_with("subagent-run.jsonl"))
        .unwrap();
    let log = file(&lines);
    let saved = replayed(&log).save();
    let again = |saved: &[u8], len: Option<u64>| {
        let mut studio = Studio::default();
        assert_eq!(
            studio.resume(saved, |file| len.filter(|_| file == DAY)),
            None
        );
        // Nothing of it was taken, so a full replay from the start is the whole state.
        studio.next_file(DAY);
        log.split_inclusive('\n').for_each(|l| studio.replay(l));
        assert_eq!(format!("{studio:#?}"), format!("{:#?}", replayed(&log)));
    };

    let newline = saved.iter().position(|b| *b == b'\n').unwrap();
    // Format 10 is the build's before #824, whose turns kept a pasted prompt's tag as their line; 12 the build's
    // before spec #967, with no planning state and Herdr's tags in its turns' lines; 13 the build's before #974, whose
    // replay opened no block for a round's line; 14 the build's before the day files (spec #1072), whose positions were
    // offsets in the one log file; 15 kept the agent’s spelling of Windows paths. Format 16 could keep a
    // Codex permission open after its command ended (#1430). Format 17 lacked what a block waits on (#1434), and 18
    // Codex's question (#1435).
    let len = Some(log.len() as u64);
    for format in [
        "studio-state 0",
        "studio-state 10",
        "studio-state 12",
        "studio-state 13",
        "studio-state 14",
        "studio-state 15",
        "studio-state 16",
        "studio-state 17",
        "studio-state 18",
    ] {
        let mut other_format = format.as_bytes().to_vec();
        other_format.extend(&saved[newline..]);
        again(&other_format, len);
    }
    again(&with_terminals(&saved), len);
    again(&saved, Some(log.len() as u64 - 1));
    again(&saved, None);
    again(&saved[..saved.len() / 2], len);
    again(b"", len);
}

/// The saved state `saved` as the build before #725 wrote it, format 8: the studio and its
/// sessions kept the terminal list's fields.
fn with_terminals(saved: &[u8]) -> Vec<u8> {
    let at = saved.iter().position(|b| *b == b'\n').unwrap() + 1;
    let mut state: serde_json::Value = serde_json::from_slice(&saved[at..]).unwrap();
    let terminal = serde_json::json!({
        "awaiting": null, "mismatched": {}, "listed": true, "live_terminals": ["claude-1"],
    });
    state
        .as_object_mut()
        .unwrap()
        .extend(terminal.as_object().unwrap().clone());
    for session in state["sessions"].as_object_mut().unwrap().values_mut() {
        let fields = serde_json::json!({
            "terminal": "claude-1", "started_mode": null, "asks_before_closing": false,
            "status_only": false, "shell": false, "terminal_blocked": false, "reported_turn": 0,
            "background": false,
        });
        session
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
    }
    let mut old = b"studio-state 8\n".to_vec();
    old.extend(serde_json::to_vec(&state).unwrap());
    old
}

/// An event log's lines from before #725 carry the session's studio terminal: they replay as if
/// they did not, and the log is not rewritten.
#[test]
fn a_logs_terminal_fields_replay_as_if_absent() {
    for (name, lines) in fixtures() {
        // A key of the same length that nothing reads keeps every line's byte offsets.
        let renamed: Vec<String> = (lines.iter())
            .map(|line| line.replace("\"studio_terminal_id\"", "\"unknown_field_name\""))
            .collect();
        let as_logged = format!("{:#?}", replayed(&file(&lines)));
        let without = format!("{:#?}", replayed(&file(&renamed)));
        assert!(as_logged == without, "{name}");
    }
}

/// The saved state `saved` as a build from before the session field `field` wrote it: its sessions lack it.
fn without(field: &str, saved: &[u8]) -> Vec<u8> {
    let at = saved.iter().position(|b| *b == b'\n').unwrap() + 1;
    let mut state: serde_json::Value = serde_json::from_slice(&saved[at..]).unwrap();
    let sessions = state["sessions"].as_object_mut().unwrap();
    for session in sessions.values_mut() {
        session.as_object_mut().unwrap().remove(field).unwrap();
    }
    let mut old = saved[..at].to_vec();
    old.extend(serde_json::to_vec(&state).unwrap());
    old
}

/// A saved state of the build before the project folder (spec #659) gives each session the project it showed then: its
/// saved folder, a task's worktree's main checkout.
#[test]
fn saved_state_before_the_project_folder_gives_each_session_the_project_of_its_saved_folder() {
    let log = crate::common::TWO;
    let old = without("project", &replayed(log).save());
    let mut studio = Studio::default();
    assert_eq!(
        studio.resume(&old, len_of(log)).map(|at| at.offset),
        Some(log.len() as u64),
        "it reads"
    );

    let projects: Vec<(&str, &str)> = studio
        .sessions()
        .iter()
        .map(|s| (s.cwd.as_str(), s.project.as_str()))
        .collect();
    assert_eq!(
        projects,
        [
            (
                "/Users/danielrispler/work/Falinks/.claude/worktrees/issue-322-terminals",
                "/Users/danielrispler/work/Falinks"
            ),
            (
                "/Users/danielrispler/work/Falinks",
                "/Users/danielrispler/work/Falinks"
            ),
        ]
    );
}

/// A saved state of the build before Clear landed had a line of its own (#1523) has no session cleared.
#[test]
fn saved_state_before_the_clear_line_reads_with_no_session_cleared() {
    let log = crate::common::TWO;
    let replayed = replayed(log);
    let mut studio = Studio::default();
    let from = studio.resume(&without("off_list", &replayed.save()), len_of(log));
    assert_eq!(from.map(|at| at.offset), Some(log.len() as u64), "it reads");
    let off_list: Vec<bool> = studio.sessions().iter().map(|s| s.off_list).collect();
    assert_eq!(off_list, [false, false]);
}

/// A saved state of the build before the last touch (spec #1556), at the same format, reads with none, and the session's
/// next read gives it one.
#[test]
fn saved_state_before_the_last_touch_reads_with_none_until_the_next_call() {
    let log = include_str!("fixtures/times.jsonl");
    let on = |studio: &Studio| {
        let sessions = studio.sessions();
        let last = sessions
            .iter()
            .find(|s| s.cwd == "/Users/dev/work/demo" && s.turns.len() == 2);
        last.unwrap().agent.last_touch.clone().map(|t| t.path)
    };
    let parse = Some("/Users/dev/work/demo/src/parse.rs".to_owned());
    let replayed = replayed(log);
    assert_eq!(on(&replayed), parse);
    let old = without("last_touch", &replayed.save());
    assert!(old.starts_with(b"studio-state 19\n"));
    let mut studio = Studio::default();
    let from = studio.resume(&old, len_of(log)).map(|at| at.offset);
    assert_eq!(from, Some(log.len() as u64), "it reads");
    assert_eq!(on(&studio), None);
    let read = serde_json::from_str(log.lines().nth(10).unwrap()).unwrap();
    let next = json!({ "prompt_id": "p-2", "tool_use_id": "toolu_next" });
    studio.replay(&crate::common::with(read, next));
    assert_eq!(on(&studio), parse);
}

/// A saved state of 0.12.0, before a turn kept its error and a session its wait for the usage limit (#1672), reads at the
/// same format with neither, and its next failed turn has its error.
#[test]
fn saved_state_before_a_turns_error_reads_with_none_until_the_next_failure() {
    let line = |name: &str, at: u64, prompt: &str, extra: serde_json::Value| {
        let mut base = crate::common::base("s-1", name, "/work/repo", at);
        base["prompt_id"] = prompt.into();
        crate::common::with(base, extra)
    };
    let failed = json!({ "error": "unknown", "last_assistant_message": "API Error: 400" });
    let log = file(&[
        line("UserPromptSubmit", 1_000, "p-1", json!({ "prompt": "Go." })),
        line("StopFailure", 2_000, "p-1", failed.clone()),
    ]);
    let saved = replayed(&log).save();
    let at = saved.iter().position(|b| *b == b'\n').unwrap() + 1;
    let mut state: serde_json::Value = serde_json::from_slice(&saved[at..]).unwrap();
    let session = &mut state["sessions"]["s-1"];
    let removed = [
        session["turns"][0].as_object_mut().unwrap().remove("error"),
        (session["transcript"].as_object_mut().unwrap()).remove("limit_wait"),
    ];
    assert_eq!(removed, [Some(json!("API Error: 400")), Some(json!(false))]);
    let mut old = b"studio-state 19\n".to_vec();
    old.extend(serde_json::to_vec(&state).unwrap());

    let mut studio = Studio::default();
    let from = studio.resume(&old, len_of(&log)).map(|at| at.offset);
    assert_eq!(from, Some(log.len() as u64), "it reads");
    studio.replay(&line(
        "UserPromptSubmit",
        3_000,
        "p-2",
        json!({ "prompt": "Again." }),
    ));
    studio.replay(&line("StopFailure", 4_000, "p-2", failed));
    let session = studio.session("s-1").unwrap();
    let errors: Vec<_> = session.turns.iter().map(|t| t.error.as_deref()).collect();
    assert_eq!(errors, [None, Some("API Error: 400")]);
    assert!(!session.transcript.limit_wait);
}

/// A saved state of the build before this one, at the same format: each subagent kept when it ran again, and each
/// blocked command when and by whom it was retried. Nothing read them, so it reads as if it lacked them.
#[test]
fn saved_state_with_the_retry_and_resume_fields_reads_without_them() {
    let line = |name: &str, at: u64, extra: serde_json::Value| {
        crate::common::event("s-1", name, "/work/repo", at, extra)
    };
    let log = file(&[
        line("SessionStart", 1_000, json!({ "source": "startup" })),
        line(
            "UserPromptSubmit",
            2_000,
            json!({ "prompt": "Go.", "prompt_id": "p-1" }),
        ),
        line(
            "PermissionDenied",
            3_000,
            json!({ "tool_name": "Bash", "tool_use_id": "toolu_1", "prompt_id": "p-1", "agent_id": "a-7aaaa",
                "tool_input": { "command": "claude -p x" }, "reason": "Blocked.", "permission_mode": "auto" }),
        ),
    ]);
    let replayed = replayed(&log);
    let saved = replayed.save();
    let at = saved.iter().position(|b| *b == b'\n').unwrap() + 1;
    let mut state: serde_json::Value = serde_json::from_slice(&saved[at..]).unwrap();
    let session = &mut state["sessions"]["s-1"];
    session["agents"][0]
        .as_object_mut()
        .unwrap()
        .insert("resumes".into(), json!([[2_500, 0], [2_600, null]]));
    let card = session["blocked_commands"][0].as_object_mut().unwrap();
    card.insert("run_at".into(), json!(2_700));
    card.insert("run_by".into(), json!("a-7aaaa"));
    let mut old = saved[..at].to_vec();
    old.extend(serde_json::to_vec(&state).unwrap());

    let mut studio = Studio::default();
    let from = studio.resume(&old, len_of(&log)).map(|at| at.offset);
    assert_eq!(from, Some(log.len() as u64), "it reads");
    assert_eq!(format!("{studio:#?}"), format!("{replayed:#?}"));
}

/// What a replay of `lines` leaves when each session left memory after the first `at` of them, as a value, and came back
/// before its next line, under whichever of its ids.
fn stored_at(lines: &[String], at: usize) -> Studio {
    let mut studio = replayed(&file(&lines[..at]));
    let ids: Vec<String> = (studio.sessions().iter())
        .chain(&studio.hidden_sessions())
        .map(|s| s.agent.id.clone())
        .collect();
    let mut away = Vec::new();
    for id in ids {
        let stored = studio.stored(&id).expect("a session in memory");
        let read: StoredSession = serde_json::from_slice(&whole_json(&stored)).unwrap();
        assert_eq!(read, stored, "it reads as it was");
        let mut gone = studio.let_go(std::slice::from_ref(&id));
        gone.sort();
        let mut named: Vec<String> = read.ids().cloned().collect();
        named.sort();
        assert_eq!(gone, named, "it left with every id");
        away.push(read);
    }
    let left = String::from_utf8(studio.save()).unwrap();
    for id in away.iter().flat_map(StoredSession::ids) {
        let named = left.contains(&format!("\"{id}\""));
        assert!(!named, "the saved state still names {id}");
    }
    for line in &lines[at..] {
        let id = line_session(line);
        let back = (away.iter()).position(|s| s.ids().any(|own| Some(own) == id.as_ref()));
        if let Some(back) = back {
            studio.come_back(away.swap_remove(back));
        }
        studio.replay(line);
    }
    for stored in away {
        studio.come_back(stored);
    }
    studio
}

/// A session that left memory as a value and came back on its next line is the one that never left, field by field, for
/// every agent: also by an id a `/clear` gave it, by a subagent's line, and with agy's own state of it.
#[test]
fn a_session_that_left_memory_and_came_back_is_the_one_that_never_left() {
    for (name, lines) in [
        resumed_pid(),
        planning(),
        cleared(),
        late(),
        workers(),
        codex_workers(),
    ]
    .into_iter()
    .chain(fixtures())
    {
        let full = format!("{:#?}", replayed(&file(&lines)));
        for at in [1, lines.len() / 2, lines.len() - 1, lines.len()] {
            let back = format!("{:#?}", stored_at(&lines, at));
            let differs = (back.lines().zip(full.lines())).find(|(back, full)| back != full);
            assert!(
                back == full,
                "{name}, away after {at} of {} lines: {differs:?}",
                lines.len()
            );
        }
    }
}

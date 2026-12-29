//! Seam 1 (danielrispler/Falinks#474, danielrispler/Falinks#461 decision 18): `/clear` keeps the session's row. Claude Code ends the session
//! with reason `clear` and starts a new one, under a new id, with source `clear`. The new one continues
//! the row in the same folder.

use crate::common;
use serde_json::{Value, json};
use std::time::Duration;
use studio_core::{Notifications, Output, State, Studio};

const FOLDER: &str = "/Users/danielrispler/work/Falinks/.claude/worktrees/issue-474-clear";
const OLD: &str = "5b1e0c7a-2d94-4f63-a8e1-9c3f6d20b417";
const NEW: &str = "9a7d3e21-0c4b-4e8f-b6a2-71d5c0e9f384";
const OTHER: &str = "c3f0a8d2-6e17-4b59-9d4c-2a8e5f1b7c06";

fn event(id: &str, name: &str, at: u64, extra: Value) -> String {
    let base = common::base(id, name, FOLDER, at);
    common::with(base, extra)
}

/// A session that asked a question Daniel answered, renamed, then cleared.
fn cleared(id: &str, new: &str) -> Vec<String> {
    let ask = json!({
        "tool_name": "AskUserQuestion",
        "tool_use_id": "toolu_ask",
        "tool_input": { "questions": [{ "question": "Which base?", "options": [] }] },
        "prompt_id": "p-1",
    });
    let mut answered = ask.clone();
    answered["tool_response"] = json!({ "answers": { "Which base?": "origin/main" } });
    vec![
        event(id, "SessionStart", 1_000, json!({ "source": "startup" })),
        event(id, "UserPromptSubmit", 2_000, json!({ "prompt": "Plan it.", "prompt_id": "p-1" })),
        event(id, "PreToolUse", 3_000, ask),
        event(id, "PostToolUse", 4_000, answered),
        event(id, "Stop", 5_000, json!({ "last_assistant_message": "Done." })),
        json!({ "session_id": id, "hook_event_name": "StudioRename", "studio_name": "Clear keeps the row", "studio_received_ms": 6_000 }).to_string(),
        event(id, "SessionEnd", 7_000, json!({ "reason": "clear" })),
        event(new, "SessionStart", 7_100, json!({ "source": "clear" })),
    ]
}

#[test]
fn a_clear_continues_the_row_with_a_cleared_marker() {
    let mut studio = Studio::replayed(cleared(OLD, NEW));

    assert_eq!(studio.sessions().len(), 1, "one row, not a new one");
    let row = studio.sessions()[0];
    assert_eq!(row.name.as_deref(), Some("Clear keeps the row"));
    assert_eq!(row.questions.len(), 1, "its decisions stay");
    assert_eq!(row.prompts.len(), 1, "its history stays");
    assert_eq!(row.cleared, vec![7_100]);
    assert_eq!(row.state, State::YourTurn);
    assert_eq!(
        row.resume_id, NEW,
        "`claude --resume` takes the new conversation"
    );

    // The new conversation's events, and a rename the row's view sends, land on the same row.
    studio.replay(&event(
        NEW,
        "UserPromptSubmit",
        8_000,
        json!({ "prompt": "Next.", "prompt_id": "p-2" }),
    ));
    let rename = json!({ "session_id": NEW, "hook_event_name": "StudioRename", "studio_name": "Renamed", "studio_received_ms": 9_000 });
    studio.replay(&rename.to_string());
    assert_eq!(studio.sessions().len(), 1);
    let row = studio.sessions()[0];
    assert_eq!(row.state, State::Running);
    assert_eq!(row.prompts.len(), 2);
    assert_eq!(row.name.as_deref(), Some("Renamed"));
}

#[test]
fn of_two_sessions_in_one_folder_only_the_cleared_one_continues() {
    let mut lines = vec![
        event(OTHER, "SessionStart", 500, json!({ "source": "startup" })),
        event(
            OTHER,
            "UserPromptSubmit",
            600,
            json!({ "prompt": "Other work.", "prompt_id": "o-1" }),
        ),
    ];
    lines.extend(cleared(OLD, NEW));
    let studio = Studio::replayed(lines);

    assert_eq!(studio.sessions().len(), 2);
    let other = studio.session(OTHER).unwrap();
    assert!(other.cleared.is_empty(), "the other one is untouched");
    assert_eq!(other.state, State::Running);
    assert_eq!(other.resume_id, OTHER);
    let row = studio.session(OLD).unwrap();
    assert_eq!(row.cleared, vec![7_100]);
    assert_eq!(row.name.as_deref(), Some("Clear keeps the row"));
    assert_eq!(row.resume_id, NEW);
}

#[test]
fn a_session_end_with_another_reason_still_ends_the_row() {
    let mut lines = cleared(OLD, NEW);
    lines.truncate(6);
    lines.push(event(
        OLD,
        "SessionEnd",
        7_000,
        json!({ "reason": "prompt_input_exit" }),
    ));
    // A later fresh session in the same folder is a new row.
    lines.push(event(
        NEW,
        "SessionStart",
        8_000,
        json!({ "source": "startup" }),
    ));
    let studio = Studio::replayed(lines);

    assert_eq!(studio.sessions().len(), 2);
    let old = studio.session(OLD).unwrap();
    assert_eq!(old.state, State::Ended);
    assert!(old.cleared.is_empty());
    assert_eq!(studio.session(NEW).unwrap().name, None);
}

/// Claude Code's hooks are async too: the start can land before the end that says `clear` (#1784).
#[test]
fn a_clear_whose_start_lands_first_continues_the_row() {
    let mut lines = cleared(OLD, NEW);
    lines.swap(6, 7);
    let from_41 = |line: &String| {
        let line: Value = serde_json::from_str(line).unwrap();
        common::with(line, json!({ "studio_pid": 41 }))
    };
    let studio = Studio::replayed(lines.iter().map(from_41));

    assert_eq!(studio.sessions().len(), 1);
    let row = studio.sessions()[0];
    assert_eq!(row.cleared, vec![7_100]);
    assert_eq!((row.state, row.resume_id.as_str()), (State::YourTurn, NEW));
}

/// A session that Claude Code cleared is not the one a Codex start continues, though both are in one folder (#1784).
#[test]
fn a_clear_continues_no_other_agents_row() {
    let mut lines = cleared(OLD, NEW);
    lines.pop();
    let start = json!({ "source": "clear" });
    lines.push(codex(NEW, "SessionStart", 7_100, (None, None), start));
    let studio = Studio::replayed(lines);

    assert_eq!(studio.sessions().len(), 2);
    assert_eq!(studio.session(NEW).unwrap().agent.id, NEW);
}

/// The checkpoint day's log (danielrispler/Falinks#370) holds two real clears, each a `SessionEnd` then a `SessionStart`
/// about 60 ms later, in the main checkout.
#[test]
fn the_checkpoint_days_clears_each_keep_their_row() {
    let studio = Studio::replayed(include_str!("fixtures/checkpoint-day.jsonl").lines());

    for (old, new) in [
        (
            "5d7f69ab-91ca-427e-9d9c-9180c2c0c74b",
            "6641e809-ea82-462a-8082-497560f88bae",
        ),
        (
            "5bb84a4a-6f08-46b4-8329-b0b88df06518",
            "0222b62d-188d-42fa-8baf-8353313fc719",
        ),
    ] {
        let row = studio.session(new).expect("the row");
        assert_eq!(row.agent.id, old, "{new} continues {old}'s row");
        assert_eq!(row.cleared.len(), 1);
    }
}

/// danielrispler/Falinks#522: after a `/clear`, the new conversation's `Stop` notifies "your turn" under the row's id,
/// the one the selection names, so a focused window raises no toast for the session Daniel looks at.
#[test]
fn your_turn_after_a_clear_names_the_selected_row() {
    let mut studio = Studio::replayed(cleared(OLD, NEW));
    studio.select(NEW);
    studio.apply(&event(
        NEW,
        "UserPromptSubmit",
        8_000,
        json!({ "prompt": "Next.", "prompt_id": "p-2" }),
    ));
    let mut notifications = Notifications::default();

    let stop = event(NEW, "Stop", 9_000, json!({ "prompt_id": "p-2" }));
    let your_turn = Output::YourTurn {
        session_id: OLD.into(),
    };
    assert!(studio.apply(&stop).contains(&your_turn));
    notifications.push_your_turn(OLD, String::new(), Duration::ZERO);

    let selected = studio.selected().map(|s| s.agent.id.clone());
    assert_eq!(selected.as_deref(), Some(OLD));
    let due = notifications.due(
        Duration::from_secs(10),
        || true,
        |_| false,
        || selected.into_iter().collect(),
    );
    assert_eq!(due.finished, Vec::<String>::new());
    assert_eq!(due.sound, None);
}

/// A process and a Herdr terminal, each `None` where the hook found none.
type Place = (Option<u32>, Option<&'static str>);
const HERE: Place = (Some(41), Some("t1"));
const THERE: Place = (Some(42), Some("t2"));

/// One of Codex's hook lines, from a place.
fn codex(id: &str, name: &str, at: u64, (pid, herdr): Place, extra: Value) -> String {
    let mut base = common::base(id, name, FOLDER, at);
    base["studio_agent"] = "codex".into();
    base["transcript_path"] = format!("/home/.codex/sessions/{id}.jsonl").into();
    base["studio_terminal"] = json!({ "program": "ghostty", "herdr": herdr });
    if let Some(pid) = pid {
        base["studio_pid"] = pid.into();
    }
    common::with(base, extra)
}

/// Codex's lines, in the order they came: a session at `old` with one turn, another's prompt `THERE`, and at 60 s the start from
/// `/clear` of a new one at `new`, with its first prompt. The old one ends at `ended`, if ever.
fn codex_cleared(old: Place, new: Place, ended: Option<u64>) -> Vec<String> {
    let prompt = |turn: &str| json!({ "prompt": turn, "turn_id": turn });
    let done = json!({ "turn_id": "t-1", "last_assistant_message": "Done." });
    let mut lines = vec![
        (
            OLD,
            "SessionStart",
            1_000,
            old,
            json!({ "source": "startup" }),
        ),
        (OLD, "UserPromptSubmit", 1_100, old, prompt("t-1")),
        (OLD, "Stop", 2_000, old, done),
        (OTHER, "UserPromptSubmit", 30_000, THERE, prompt("o-1")),
        (
            NEW,
            "SessionStart",
            60_000,
            new,
            json!({ "source": "clear" }),
        ),
        (NEW, "UserPromptSubmit", 60_130, new, prompt("t-2")),
    ];
    lines.extend(ended.map(|at| (OLD, "SessionEnd", at, old, json!({ "reason": "other" }))));
    lines.sort_by_key(|line| line.2);
    let lines = lines.into_iter();
    lines
        .map(|(id, name, at, place, extra)| codex(id, name, at, place, extra))
        .collect()
}

/// #1784: Codex says `clear` at the new session's first prompt, and ends the old one about a minute after the `/clear`, with
/// the reason `other`: later than the new start in most of the recorded clears, earlier when the prompt took its time. A row:
/// the case, where the old session and the new one ran, when the old one ended (the new one starts at 60 s), and whether
/// they are one row. Another session works in the same folder all along, in a terminal and a process of its own.
#[test]
fn a_codex_clear_keeps_one_row_in_its_own_terminal_or_process() {
    let rows: [(&str, Place, Place, Option<u64>, bool); 11] = [
        ("the old end later", HERE, HERE, Some(100_000), true),
        ("the old end just before", HERE, HERE, Some(59_990), true),
        ("the old end long before", HERE, HERE, Some(20_000), true),
        ("no old end", HERE, HERE, None, true),
        (
            "only the process known",
            (Some(41), None),
            (Some(41), None),
            Some(100_000),
            true,
        ),
        (
            "only the terminal known",
            (None, Some("t1")),
            (None, Some("t1")),
            Some(100_000),
            true,
        ),
        (
            "one process for two terminals",
            (Some(41), Some("t1")),
            (Some(41), Some("t3")),
            None,
            false,
        ),
        (
            "a session that ended in the terminal before this process",
            (Some(40), Some("t1")),
            HERE,
            Some(20_000),
            false,
        ),
        (
            "another terminal and process",
            (Some(40), Some("t3")),
            HERE,
            None,
            false,
        ),
        ("neither known", (None, None), (None, None), None, false),
        (
            "neither known of the old one",
            (None, None),
            HERE,
            None,
            false,
        ),
    ];
    for (case, old, new, ended, one) in rows {
        let lines = codex_cleared(old, new, ended);
        let mut live = Studio::default();
        for line in &lines {
            live.apply(line);
        }
        let replayed = Studio::replayed(&lines);
        assert_eq!(
            format!("{live:?}"),
            format!("{replayed:?}"),
            "{case}: a restart"
        );

        assert_eq!(live.sessions().len(), if one { 2 } else { 3 }, "{case}");
        let other = live.session(OTHER).unwrap();
        assert!(
            other.cleared.is_empty(),
            "{case}: the other one is left alone"
        );
        assert_eq!(other.turns.len(), 1, "{case}");
        let row = live.session(NEW).unwrap();
        assert_eq!(row.state, State::Running, "{case}");
        assert_eq!(row.resume_id, NEW, "{case}");
        assert_eq!(row.agent.id, if one { OLD } else { NEW }, "{case}");
        let turns: Vec<_> = row.turns.iter().map(|t| t.prompt.as_str()).collect();
        let want: &[&str] = if one { &["t-1", "t-2"] } else { &["t-2"] };
        assert_eq!(turns, want, "{case}: its history");
        assert_eq!(
            row.cleared,
            if one { vec![60_000] } else { vec![] },
            "{case}"
        );
    }
}

/// Which row Codex's start from `/clear` joins when more than one could be it, or none (#1784). A row: the case, the old
/// session's folder and end, where the other one of `FOLDER` runs, and the row that the start `HERE` joins, its own when none.
#[test]
fn a_codex_clear_joins_an_open_row_first_and_only_one_in_its_folder() {
    let rows = [
        ("alone in its place", FOLDER, None, THERE, OLD),
        (
            "one that ended later in the same process",
            FOLDER,
            Some(50_000),
            HERE,
            OTHER,
        ),
        ("another folder", "/w/elsewhere", None, THERE, NEW),
    ];
    for (case, folder, ended, place, joined) in rows {
        let prompt = |id: &str, at, place, cwd| {
            let extra = json!({ "prompt": "go", "turn_id": id, "cwd": cwd });
            codex(id, "UserPromptSubmit", at, place, extra)
        };
        let mut lines = vec![
            prompt(OLD, 1_000, HERE, folder),
            prompt(OTHER, 30_000, place, FOLDER),
        ];
        let end = json!({ "reason": "other" });
        lines.extend(ended.map(|at| codex(OLD, "SessionEnd", at, HERE, end)));
        let start = json!({ "source": "clear" });
        lines.push(codex(NEW, "SessionStart", 60_000, HERE, start));
        let studio = Studio::replayed(lines);
        assert_eq!(studio.session(NEW).unwrap().agent.id, joined, "{case}");
    }
}

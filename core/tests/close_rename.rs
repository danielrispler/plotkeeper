//! Seam 1 (danielrispler/Falinks#469): replay hook events through the core and check what closing and renaming a session
//! rest on. A session's name is a line of the event log, so a restart, which replays the log,
//! keeps it.

use crate::common;
use serde_json::{Value, json};
use studio_core::{Output, State, Studio};

const ID: &str = "5b1e0c7a-2d94-4f63-a8e1-9c3f6d20b417";

fn event(name: &str, at: u64, extra: Value) -> String {
    let cwd = "/Users/danielrispler/work/Falinks/.claude/worktrees/issue-469-close-rename";
    let base = common::base(ID, name, cwd, at);
    common::with(base, extra)
}

#[test]
fn a_renamed_session_keeps_its_name_when_the_log_is_replayed() {
    let log = [
        event("SessionStart", 1_000, json!({ "source": "startup" })),
        event("UserPromptSubmit", 2_000, json!({ "prompt": "Go.", "prompt_id": "p-1" })),
        // The line the shell appends when Daniel renames the session.
        json!({ "session_id": ID, "hook_event_name": "StudioRename", "studio_name": "close button", "studio_received_ms": 2_500 }).to_string(),
    ];
    // A restart replays the whole log.
    let studio = Studio::replayed(&log);
    let session = studio.session(ID).unwrap();
    assert_eq!(session.name.as_deref(), Some("close button"));
    // The rename is not the session's event: it keeps its state.
    assert_eq!(session.state, State::Running);
    let row = serde_json::to_value(session).unwrap();
    assert_eq!(row["name"], "close button");

    // An empty name gives the row its folder's again.
    let mut studio = studio;
    let clear = json!({ "session_id": ID, "hook_event_name": "StudioRename", "studio_name": "", "studio_received_ms": 3_000 });
    studio.replay(&clear.to_string());
    assert_eq!(studio.session(ID).unwrap().name, None);
}

#[test]
fn a_rename_of_an_unknown_session_adds_no_row() {
    let rename = json!({ "session_id": "nobody", "hook_event_name": "StudioRename", "studio_name": "x", "studio_received_ms": 1 });
    let studio = Studio::replayed([rename.to_string()]);
    assert!(studio.sessions().is_empty());
}

// Story 15, decision 8: after Close, the shell appends a `SessionEnd` for each session of the closed
// terminal, as Claude Code may die before its own hook runs.
#[test]
fn the_shells_end_line_after_close_ends_the_row_and_a_late_real_one_is_harmless() {
    let mut studio = Studio::default();
    studio.apply(&event(
        "SessionStart",
        1_000,
        json!({ "source": "startup" }),
    ));
    let prompt = json!({ "prompt": "Go.", "prompt_id": "p-1" });
    studio.apply(&event("UserPromptSubmit", 2_000, prompt));
    let folder = studio.session(ID).unwrap().folder_name.clone();

    let closed = json!({ "session_id": ID, "hook_event_name": "SessionEnd", "reason": "studio_close", "studio_received_ms": 3_000 });
    assert!(studio.apply(&closed.to_string()).is_empty());
    let session = studio.session(ID).unwrap();
    assert_eq!(session.state, State::Ended);
    assert_eq!(session.folder_name, folder, "the line has no cwd");

    let late = event("SessionEnd", 3_100, json!({ "reason": "other" }));
    assert!(studio.apply(&late).is_empty());
    assert_eq!(studio.session(ID).unwrap().state, State::Ended);
    assert_eq!(studio.sessions().len(), 1);
}

// Delete: a `StudioDelete` line hides the row, after a restart too, and drops the selection; a late
// `SessionEnd` leaves it hidden, and a `SessionStart` of it brings it back.
#[test]
fn a_deleted_session_leaves_the_list_until_it_starts_again() {
    let delete =
        json!({ "session_id": ID, "hook_event_name": "StudioDelete", "studio_received_ms": 3_000 });
    let log = [
        event("SessionStart", 1_000, json!({ "source": "startup" })),
        event(
            "SessionEnd",
            2_000,
            json!({ "reason": "prompt_input_exit" }),
        ),
    ];
    let mut studio = Studio::replayed(&log);
    studio.select(ID);
    studio.apply(&delete.to_string());
    assert!(studio.sessions().is_empty());
    assert!(studio.selected().is_none(), "the view no longer shows it");

    let replayed = Studio::replayed(log.iter().cloned().chain([delete.to_string()]));
    assert!(replayed.sessions().is_empty(), "a restart keeps it deleted");

    let mut studio = replayed;
    studio.apply(&event("SessionEnd", 3_100, json!({ "reason": "other" })));
    assert!(studio.sessions().is_empty(), "a late end");
    studio.apply(&event("SessionStart", 4_000, json!({ "source": "resume" })));
    assert_eq!(studio.sessions().len(), 1, "a resume");
}

// A deleted session stays out of the list while its tool and prompt events keep arriving; only a
// resume's `SessionStart` brings it back.
#[test]
fn a_deleted_session_stays_deleted_while_its_events_keep_arriving() {
    let mut studio = Studio::default();
    studio.apply(&event(
        "SessionStart",
        1_000,
        json!({ "source": "startup" }),
    ));
    assert_eq!(studio.sessions().len(), 1);
    studio.apply(
        &json!({ "session_id": ID, "hook_event_name": "StudioDelete", "studio_received_ms": 2_000 })
            .to_string(),
    );
    assert!(studio.sessions().is_empty());

    studio.apply(&event(
        "UserPromptSubmit",
        3_000,
        json!({ "prompt": "More.", "prompt_id": "p-1" }),
    ));
    studio.apply(&event(
        "PreToolUse",
        3_100,
        json!({ "tool_name": "Bash", "tool_input": { "command": "ls" }, "tool_use_id": "t-1" }),
    ));
    studio.apply(&event("Stop", 3_200, json!({})));
    assert!(
        studio.sessions().is_empty(),
        "its events do not bring it back"
    );

    studio.apply(&event("SessionStart", 4_000, json!({ "source": "resume" })));
    assert_eq!(studio.sessions().len(), 1, "a resume does");
}

// Unhide (#1536): a `StudioUnhide` line puts a hidden session back where its state says, live, after a restart from the
// saved state and after a full replay, and is no event of the session.
#[test]
fn an_unhidden_session_is_back_where_its_state_says_live_and_after_each_kind_of_restart() {
    let line = |name: &str, at: u64| {
        json!({ "session_id": ID, "hook_event_name": name, "studio_received_ms": at }).to_string()
    };
    let day = "2026-12-02.jsonl";
    let start = event("SessionStart", 1_000, json!({ "source": "startup" }));
    let end = event("SessionEnd", 2_000, json!({ "reason": "other" }));
    // What came before the hide, and the state and `off_list` the session is back with.
    for (case, before, back) in [
        ("its agent open", vec![&start], (State::YourTurn, false)),
        ("ended", vec![&start, &end], (State::Ended, false)),
        (
            "cleared too",
            vec![&start, &line("StudioClear", 2_000)],
            (State::YourTurn, true),
        ),
    ] {
        let log: Vec<String> = (before.into_iter().cloned())
            .chain([line("StudioDelete", 3_000), line("StudioUnhide", 4_000)])
            .collect();
        let (unhide, hidden) = log.split_last().unwrap();
        let mut live = Studio::default();
        live.next_file(day);
        for line in hidden {
            live.apply(line);
        }
        assert!(live.sessions().is_empty(), "{case}: hidden");
        let mut restarted = Studio::default();
        assert!(restarted.resume(&live.save(), |_| Some(u64::MAX)).is_some());
        let session_id = ID.to_owned();
        assert_eq!(
            live.apply(unhide),
            [Output::Unhidden { session_id }],
            "{case}"
        );
        restarted.replay(unhide);
        for (how, studio) in [
            ("live", &live),
            ("after a restart", &restarted),
            ("a full replay", &Studio::replayed(&log)),
        ] {
            let rows: Vec<_> = (studio.sessions().iter())
                .map(|s| (s.state, s.off_list))
                .collect();
            assert_eq!(rows, [back], "{case}, {how}");
            let last = studio.session(ID).unwrap().agent.last_event_at;
            assert!(last < 3_000, "{case}, {how}: the line is no event of it");
        }
    }

    // In a running turn a line of the session's own that names a new folder asks for its fingerprint; the unhide never does.
    let prompt = json!({ "prompt": "Go.", "prompt_id": "p-1" });
    let running = Studio::replayed([start, event("UserPromptSubmit", 2_000, prompt)]);
    let named = |name: &str| {
        let line = json!({ "session_id": ID, "hook_event_name": name, "cwd": "/elsewhere", "studio_received_ms": 5_000 });
        running.fingerprint_folders(&line.to_string()).len()
    };
    assert_eq!((named("PreToolUse"), named("StudioUnhide")), (1, 0));

    let nobody = Studio::replayed([line("StudioUnhide", 1)]);
    assert!(nobody.sessions().is_empty(), "an unknown session adds none");
}

#[test]
fn the_hidden_sessions_come_newest_first_by_their_last_event_and_leave_out_the_listed() {
    // Each session's last event, in no order; "6" stays in the list.
    let log = [3, 7, 1, 6, 5, 2, 4].map(|n: u64| {
        let start = json!({ "session_id": n.to_string(), "hook_event_name": "SessionStart", "studio_received_ms": n * 1_000 });
        let hide = json!({ "session_id": n.to_string(), "hook_event_name": "StudioDelete", "studio_received_ms": 9_000 });
        [start, hide].map(|line| line.to_string())
    });
    let lines = log.iter().flatten().filter(|line| {
        let line: Value = serde_json::from_str(line).unwrap();
        line["session_id"] != "6" || line["hook_event_name"] == "SessionStart"
    });
    let studio = Studio::replayed(lines);
    let hidden: Vec<&str> = (studio.hidden_sessions().into_iter())
        .map(|s| s.agent.id.as_str())
        .collect();
    assert_eq!(hidden, ["7", "5", "4", "3", "2", "1"]);
}

/// Whether the list sends the session, and with which `off_list`.
fn sent_off_list(studio: &Studio) -> Vec<Value> {
    let sent = serde_json::to_value(studio.sessions()).unwrap();
    let off = |s: &Value| s["off_list"].clone();
    sent.as_array().unwrap().iter().map(off).collect()
}

// Clear landed: a `StudioClear` line takes the session off the list and leaves it in the reply, for
// History, after a restart too; its next prompt or start puts it back, and no other event does (#1523).
#[test]
fn a_cleared_session_is_sent_off_the_list_until_its_next_prompt_or_start() {
    let clear =
        json!({ "session_id": ID, "hook_event_name": "StudioClear", "studio_received_ms": 3_000 })
            .to_string();
    let log = [
        event("SessionStart", 1_000, json!({ "source": "startup" })),
        event(
            "UserPromptSubmit",
            2_000,
            json!({ "prompt": "Go.", "prompt_id": "p-1" }),
        ),
        event("Stop", 2_500, json!({ "prompt_id": "p-1" })),
    ];
    let cleared = || Studio::replayed(log.iter().chain([&clear]));
    let mut live = Studio::replayed(&log);
    live.select(ID);
    assert_eq!(sent_off_list(&live), [false]);
    assert_eq!(live.fingerprint_folders(&clear), []);
    assert!(live.apply(&clear).is_empty());
    assert_eq!(sent_off_list(&live), [true]);
    assert!(live.selected().is_some(), "its story still shows");
    let last = live.session(ID).unwrap().agent.last_event_at;
    assert_eq!(last, 2_500, "the line is no event of the session");
    assert_eq!(sent_off_list(&cleared()), [true], "a full replay");

    let bash = json!({ "tool_name": "Bash", "tool_input": { "command": "ls" }, "tool_use_id": "t-1", "prompt_id": "p-1" });
    for (name, extra, off_list) in [
        ("SessionEnd", json!({ "reason": "other" }), true),
        ("PreToolUse", bash, true),
        ("Stop", json!({ "prompt_id": "p-1" }), true),
        (
            "UserPromptSubmit",
            json!({ "prompt": "More.", "prompt_id": "p-2" }),
            false,
        ),
        ("SessionStart", json!({ "source": "resume" }), false),
    ] {
        let mut studio = cleared();
        studio.apply(&event(name, 4_000, extra));
        assert_eq!(sent_off_list(&studio), [off_list], "{name}");
    }

    let nobody = json!({ "session_id": "nobody", "hook_event_name": "StudioClear", "studio_received_ms": 1 });
    let studio = Studio::replayed([nobody.to_string()]);
    assert!(
        studio.sessions().is_empty(),
        "an unknown session's adds none"
    );
}

// A clear the page sent before it knew of a prompt or a start: the work that began is never hidden (#1521, story 22).
#[test]
fn a_clear_from_before_the_sessions_last_prompt_or_start_is_ignored_live_and_after_each_restart() {
    let day = "2026-12-02.jsonl";
    let prompt = json!({ "prompt": "More.", "prompt_id": "p-2" });
    let resume = json!({ "source": "resume" });
    let end = json!({ "reason": "other" });
    // The event the session got at 4,000, the `last_event_at` the page saw, and whether the clear takes it off the list.
    for (name, extra, seen, off_list) in [
        ("UserPromptSubmit", &prompt, Some(2_500), false),
        ("SessionStart", &resume, Some(2_500), false),
        ("UserPromptSubmit", &prompt, Some(4_000), true),
        ("SessionEnd", &end, Some(2_500), true),
        // A line from before the field.
        ("UserPromptSubmit", &prompt, None, true),
    ] {
        let before = [
            event("SessionStart", 1_000, json!({ "source": "startup" })),
            event("Stop", 2_500, json!({ "prompt_id": "p-1" })),
            event(name, 4_000, extra.clone()),
        ];
        let mut clear = json!({ "session_id": ID, "hook_event_name": "StudioClear", "studio_received_ms": 5_000 });
        if let Some(seen) = seen {
            clear["studio_last_event_at"] = seen.into();
        }
        let clear = clear.to_string();
        let case = format!("{name}, seen {seen:?}");

        let mut live = Studio::default();
        live.next_file(day);
        for line in &before {
            live.apply(line);
        }
        let mut restarted = Studio::default();
        assert!(restarted.resume(&live.save(), |_| Some(u64::MAX)).is_some());
        for (how, studio) in [("live", &mut live), ("after a restart", &mut restarted)] {
            studio.apply(&clear);
            assert_eq!(sent_off_list(studio), [off_list], "{case}, {how}");
        }
        let replayed = Studio::replayed(before.iter().chain([&clear]));
        assert_eq!(
            sent_off_list(&replayed),
            [off_list],
            "{case}, a full replay"
        );
    }
}

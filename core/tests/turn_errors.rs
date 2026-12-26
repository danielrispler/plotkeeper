//! A Claude Code turn that ended on an error, and one that ended at the usage limit and waits for it to reset (#1672). The
//! payloads and the transcript's notices are those of real Claude Code 2.1.358 sessions against a stand-in API that refused
//! the request, 2026-12-26; the older notice's words are 2.1.326's.

use crate::common;
use serde_json::{Value, json};
use std::{fs, io::Write, path::PathBuf};
use studio_core::{Output, State, Studio};

const ID: &str = "95dd3565-0c1b-4f0e-9a51-2f6f3f6d7a10";
const T0: u64 = 1_798_279_248_000;
const LIMIT: &str = "You've hit your 5-hour limit · resets 12:01pm (Asia/Jerusalem)";
const REACHED: &str = "Usage limit reached · set to continue automatically at 12:01pm";

/// A session and its transcript, in a folder that lasts as long as it.
struct Trial {
    _dir: tempfile::TempDir,
    transcript: PathBuf,
    studio: Studio,
}

impl Trial {
    fn new() -> Trial {
        let dir = tempfile::tempdir().unwrap();
        let transcript = dir.path().join("t.jsonl");
        fs::write(&transcript, "").unwrap();
        let mut studio = Studio::default();
        studio.next_file("2026-12-26.jsonl");
        Trial {
            _dir: dir,
            transcript,
            studio,
        }
    }

    fn line(&self, name: &str, at: u64, prompt: &str, extra: Value) -> String {
        let mut base = common::base(ID, name, "/w/repo", T0 + at);
        base["transcript_path"] = json!(self.transcript);
        base["prompt_id"] = prompt.into();
        common::with(base, extra)
    }

    fn send(&mut self, name: &str, at: u64, prompt: &str, extra: Value) -> Vec<Output> {
        let line = self.line(name, at, prompt, extra);
        self.studio.apply(&line)
    }

    /// The transcript gains Claude Code's own notice `text`, and is read.
    fn notes(&mut self, text: &str) {
        self.notes_at(text, "2026-12-26T10:00:48.435Z");
    }

    fn notes_at(&mut self, text: &str, at: &str) {
        let line = json!({ "type": "system", "subtype": "informational", "content": text, "isMeta": false,
            "level": "notice", "timestamp": at });
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(&self.transcript)
            .unwrap();
        writeln!(file, "{line}").unwrap();
        self.studio.follow_transcripts(|why| panic!("{why}"));
    }

    /// Prompt `p-1`, refused at the usage limit.
    fn at_the_limit() -> Trial {
        let mut trial = Trial::new();
        trial.send(
            "UserPromptSubmit",
            0,
            "p-1",
            json!({ "prompt": "say done" }),
        );
        trial.send("StopFailure", 200, "p-1", limit());
        trial
    }

    /// Its state, and whether it waits for the limit to reset.
    fn now(&self) -> (State, bool) {
        let session = self.studio.session(ID).unwrap();
        (session.state, session.transcript.limit_wait)
    }
}

fn limit() -> Value {
    json!({ "error": "rate_limit", "last_assistant_message": LIMIT })
}

/// A row: the case, the line that ends the turn, and the turn's error.
#[test]
fn a_claude_turn_that_ended_on_an_error_is_at_your_turn_at_once_and_says_why() {
    let refused = "API Error: 400 stand-in: the request was refused";
    let rows = [
        (
            "an API error",
            "StopFailure",
            json!({ "error": "unknown", "last_assistant_message": refused }),
            Some(refused),
        ),
        ("the usage limit", "StopFailure", limit(), Some(LIMIT)),
        (
            "only its details",
            "StopFailure",
            json!({ "error": "rate_limit", "error_details": "429 Too Many Requests" }),
            Some("429 Too Many Requests"),
        ),
        (
            "a turn that finished",
            "Stop",
            json!({ "last_assistant_message": "done" }),
            None,
        ),
        ("an interrupted turn", "StudioInterrupted", json!({}), None),
    ];
    for (case, name, fields, error) in rows {
        let mut trial = Trial::new();
        trial.send(
            "UserPromptSubmit",
            0,
            "p-1",
            json!({ "prompt": "say done" }),
        );
        let outputs = trial.send(name, 200, "p-1", fields);
        let session = trial.studio.session(ID).unwrap();
        assert_eq!(session.state, State::YourTurn, "{case}");
        assert_eq!(session.turns.len(), 1, "{case}");
        assert_eq!(session.turns[0].error.as_deref(), error, "{case}");
        assert_eq!(session.turns[0].ended_at, Some(T0 + 200), "{case}");
        let told = outputs
            .iter()
            .filter(|o| matches!(o, Output::YourTurn { .. }));
        assert_eq!(told.count(), 1, "{case}");
    }
}

/// A subagent's own error ends no turn of its session's.
#[test]
fn a_subagents_stop_failure_leaves_its_sessions_turn_running() {
    let mut trial = Trial::new();
    trial.send("UserPromptSubmit", 0, "p-1", json!({ "prompt": "go" }));
    let mut fields = limit();
    fields["agent_id"] = "a1".into();
    trial.send("StopFailure", 200, "p-1", fields);

    let session = trial.studio.session(ID).unwrap();
    assert_eq!(session.state, State::Running);
    assert_eq!(session.turns[0].error, None);
}

/// A row: the case, what the transcript gains after the refused turn, and whether the session waits.
#[test]
fn a_session_waits_for_the_limit_while_claude_code_says_it_will_continue_alone() {
    let cancelled = "Automatic continue cancelled · /rate-limit-options to wait again";
    let rows: [(&str, &[&str], bool); 6] = [
        ("it will continue", &[REACHED], true),
        (
            "2.1.326's words",
            &["Usage limit reached · continuing automatically at 10:10pm · esc to cancel"],
            true,
        ),
        ("cancelled by Esc", &[REACHED, cancelled], false),
        (
            "waiting again after Esc",
            &[REACHED, cancelled, REACHED],
            true,
        ),
        ("continuing alone is off", &[], false),
        ("another notice", &["Usage limit reached"], false),
    ];
    for (case, notices, waits) in rows {
        let mut trial = Trial::at_the_limit();
        for notice in notices {
            trial.notes(notice);
        }
        let state = if waits {
            State::Running
        } else {
            State::YourTurn
        };
        assert_eq!(trial.now(), (state, waits), "{case}");
        // The wait is the state's: a launch that reads it back goes on waiting.
        let saved = trial.studio.save();
        let mut resumed = Studio::default();
        let at = resumed.resume(&saved, |_| Some(u64::MAX));
        assert!(at.is_some(), "{case}: it reads");
        resumed.follow_transcripts(|why| panic!("{why}"));
        let session = resumed.session(ID).unwrap();
        let read = (session.state, session.transcript.limit_wait);
        assert_eq!(read, (state, waits), "{case}: after a restart");
    }
}

/// What ends the wait. A row: the case, the hook event, its prompt id and fields, and the state after.
#[test]
fn the_wait_ends_at_the_next_prompt_or_when_claude_code_waits_for_input() {
    let notice = |kind: &str| json!({ "notification_type": kind });
    let rows = [
        (
            "the limit reset",
            "UserPromptSubmit",
            "p-2",
            json!({ "prompt": "Your claude.ai usage limit has reset. Continue the task" }),
            State::Running,
        ),
        (
            "it waits for input",
            "Notification",
            "p-1",
            notice("idle_prompt"),
            State::YourTurn,
        ),
        (
            "it gave up waiting",
            "Notification",
            "p-1",
            notice("quota_auto_resume_disabled"),
            State::YourTurn,
        ),
        (
            "the computer slept past the reset",
            "Notification",
            "p-1",
            notice("quota_auto_resume_stale"),
            State::YourTurn,
        ),
        (
            "the session was opened again",
            "SessionStart",
            "p-1",
            json!({ "source": "resume" }),
            State::YourTurn,
        ),
        (
            "the session ended",
            "SessionEnd",
            "p-1",
            json!({ "reason": "prompt_input_exit" }),
            State::Ended,
        ),
    ];
    for (case, name, prompt, fields, state) in rows {
        let mut trial = Trial::at_the_limit();
        trial.notes(REACHED);
        assert_eq!(trial.now(), (State::Running, true), "{case}");
        trial.send(name, 60_000, prompt, fields);
        assert_eq!(trial.now(), (state, false), "{case}");
        // The transcript's next read brings nothing back.
        trial.studio.follow_transcripts(|why| panic!("{why}"));
        assert_eq!(trial.now(), (state, false), "{case}");
    }
}

/// A start replays every hook line and only then reads the transcript, whose old notice must not bring back a wait that a hook
/// line ended. A row: the lines after the refused turn.
#[test]
fn a_restart_does_not_bring_back_a_wait_that_ended() {
    let notice = |kind: &str| ("Notification", json!({ "notification_type": kind }));
    let rows = [
        vec![notice("idle_prompt")],
        vec![notice("quota_auto_resume_stale")],
        vec![notice("quota_auto_resume_disabled")],
        vec![
            ("SessionEnd", json!({ "reason": "prompt_input_exit" })),
            ("SessionStart", json!({ "source": "resume" })),
        ],
    ];
    for row in rows {
        let mut trial = Trial::at_the_limit();
        for (name, fields) in &row {
            trial.send(name, 60_000, "p-1", fields.clone());
        }
        trial.notes(REACHED);
        assert_eq!(trial.now(), (State::YourTurn, false), "{row:?}");
        // A later limit still waits.
        trial.send("UserPromptSubmit", 61_000, "p-2", json!({ "prompt": "go" }));
        trial.send("StopFailure", 62_000, "p-2", limit());
        trial.notes_at(REACHED, "2026-12-26T10:01:50.000Z");
        assert_eq!(trial.now(), (State::Running, true), "{row:?}");
    }
}

/// The limit resets a moment before Claude Code's own prompt says that it goes on: the session is not at your turn between.
#[test]
fn the_reset_shows_no_your_turn_before_claude_codes_own_prompt() {
    let mut trial = Trial::at_the_limit();
    trial.notes(REACHED);
    trial.notes("Usage limit reset · Continuing automatically");
    assert_eq!(trial.now(), (State::Running, false));
}

/// A `StopFailure` that lands once the next turn runs is its own turn's, as a late `Stop` is.
#[test]
fn a_late_stop_failure_tells_its_own_turns_error() {
    let mut trial = Trial::new();
    trial.send(
        "UserPromptSubmit",
        0,
        "p-1",
        json!({ "prompt": "say done" }),
    );
    trial.send(
        "UserPromptSubmit",
        100,
        "p-2",
        json!({ "prompt": "and again" }),
    );
    trial.send("StopFailure", 200, "p-1", limit());
    let session = trial.studio.session(ID).unwrap();
    assert_eq!(session.state, State::Running);
    let errors: Vec<_> = session.turns.iter().map(|t| t.error.as_deref()).collect();
    assert_eq!(errors, [Some(LIMIT), None]);
}

/// The hours a session waits are no work of its agent's, and what it worked before counts, whichever of the hook line and the
/// transcript's notice is read first.
#[test]
fn the_wait_for_the_limit_is_no_work_time() {
    let worked = |waits: bool, notice_first: bool| {
        let mut trial = Trial::new();
        trial.send(
            "UserPromptSubmit",
            0,
            "p-1",
            json!({ "prompt": "say done" }),
        );
        trial.send(
            "PreToolUse",
            50,
            "p-1",
            json!({ "tool_name": "Bash", "tool_use_id": "t", "tool_input": { "command": "ls" } }),
        );
        if notice_first {
            trial.notes(REACHED);
        }
        trial.send("StopFailure", 600_000, "p-1", limit());
        if waits && !notice_first {
            trial.notes(REACHED);
        }
        trial.send(
            "UserPromptSubmit",
            3_600_000,
            "p-2",
            json!({ "prompt": "Continue" }),
        );
        let work = &trial.studio.session(ID).unwrap().work;
        serde_json::to_value(work).unwrap()
    };
    assert_eq!(worked(true, false), worked(false, false));
    assert_eq!(worked(true, true), worked(false, false));
}

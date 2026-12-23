//! Session ending (danielrispler/plotkeeper#330, spec #319): a session whose leader pid is gone
//! ends; one with no pid shows idle after 2 hours without events and comes back on its next event.
//! The process table is a fake: a closure over the pids it lists, so no real process is signalled.

use crate::common;
use serde_json::{Value, json};
use studio_core::{State, Studio};

const SESSION: &str = "7a1d3c5e-2b4f-4a6c-8d0e-9f1a2b3c4d5e";
const OTHER: &str = "8b2e4d6f-3c5a-4b7d-9e1f-0a2b3c4d5e6f";
const CWD: &str = "/Users/danielrispler/work/plotkeeper";
const START: u64 = 1_793_262_000_000;
const HOUR: u64 = 60 * 60 * 1000;
const DAY: u64 = 24 * HOUR;

fn event(session: &str, name: &str, at: u64, extra: Value) -> String {
    common::event(session, name, CWD, at, extra)
}

fn prompt(session: &str, at: u64, pid: Option<u32>) -> String {
    let mut extra = json!({ "prompt": "Go.", "prompt_id": "p-1" });
    if let Some(pid) = pid {
        extra["studio_pid"] = json!(pid);
    }
    event(session, "UserPromptSubmit", at, extra)
}

fn started(session: &str, pid: Option<u32>) -> String {
    let mut extra = json!({ "source": "startup" });
    if let Some(pid) = pid {
        extra["studio_pid"] = json!(pid);
    }
    event(session, "SessionStart", START, extra)
}

/// A process table that lists `pids` as alive.
fn table(pids: &'static [u32]) -> impl Fn(u32, u64) -> bool {
    move |pid, _| pids.contains(&pid)
}

#[test]
fn a_session_whose_pid_is_gone_is_due_to_end_and_a_live_one_is_not() {
    let mut lines = vec![
        started(SESSION, Some(4001)),
        prompt(SESSION, START + 1, Some(4001)),
    ];
    lines.push(started(OTHER, Some(4002)));
    let studio = Studio::replayed(&lines);
    assert_eq!(studio.gone(table(&[4002])), [SESSION]);
    assert!(studio.gone(table(&[4001, 4002])).is_empty());
    assert_eq!(studio.gone(table(&[])), [SESSION, OTHER]);
}

#[test]
fn a_session_with_no_pid_is_never_due_to_end() {
    let studio = Studio::replayed(&[started(SESSION, None), prompt(SESSION, START + 1, None)]);
    assert!(studio.gone(table(&[])).is_empty());
}

#[test]
fn an_ended_session_is_not_due_again_and_a_synthetic_end_ends_it() {
    let mut lines = vec![started(SESSION, Some(4001))];
    let studio = Studio::replayed(&lines);
    assert_eq!(studio.gone(table(&[])), [SESSION]);
    lines.push(event(
        SESSION,
        "SessionEnd",
        START + 2,
        json!({ "reason": "process_gone" }),
    ));
    let studio = Studio::replayed(&lines);
    assert_eq!(studio.session(SESSION).unwrap().state, State::Ended);
    assert!(studio.gone(table(&[])).is_empty());
}

#[test]
fn the_latest_pid_wins() {
    // A resume in a new process reports its own pid.
    let lines = vec![
        started(SESSION, Some(4001)),
        event(
            SESSION,
            "SessionStart",
            START + 10,
            json!({ "source": "resume", "studio_pid": 4005 }),
        ),
        prompt(SESSION, START + 20, Some(4005)),
    ];
    let studio = Studio::replayed(&lines);
    assert_eq!(studio.gone(table(&[4005])), Vec::<String>::new());
    assert_eq!(studio.gone(table(&[4001])), [SESSION]);
    for (started, gone) in [(START + 5, false), (START + 11, true)] {
        let ends = studio.gone(|pid, seen| pid == 4005 && started <= seen);
        assert_eq!(!ends.is_empty(), gone, "process started at {started}");
    }
    let mut undated = Studio::replayed([
        started(SESSION, Some(4001)),
        event(SESSION, "SessionStart", 0, json!({ "studio_pid": 4005 })),
    ]);
    assert!(
        undated
            .gone(|pid, seen| pid == 4005 && seen == 0)
            .is_empty(),
        "an undated resume has no timestamp from its new process yet"
    );
    undated.apply(&prompt(SESSION, START + 10, Some(4005)));
    undated.apply(&prompt(SESSION, START + 20, Some(4005)));
    assert!(
        undated.gone(|_, seen| seen == START + 10).is_empty(),
        "a pid first reported on an undated line takes its first dated observation"
    );
}

#[test]
fn a_running_session_with_no_pid_goes_idle_after_two_hours_and_a_new_event_revives_it() {
    let mut studio = Studio::replayed(&[started(SESSION, None), prompt(SESSION, START + 1, None)]);
    assert_eq!(studio.session(SESSION).unwrap().state, State::Running);
    assert!(!studio.tick(START + 2 * HOUR));
    assert_eq!(studio.session(SESSION).unwrap().state, State::Running);
    assert!(studio.tick(START + 1 + 2 * HOUR));
    assert_eq!(studio.session(SESSION).unwrap().state, State::Idle);
    // Never ended.
    assert!(studio.gone(table(&[])).is_empty());
    let tool = event(
        SESSION,
        "PostToolUse",
        START + 3 * HOUR,
        json!({
            "tool_name": "Bash", "tool_use_id": "t1", "tool_input": { "command": "ls" }, "prompt_id": "p-1",
        }),
    );
    studio.replay(&tool);
    assert_eq!(studio.session(SESSION).unwrap().state, State::Running);
}

#[test]
fn a_running_session_with_a_pid_stays_running_however_quiet() {
    let mut studio = Studio::replayed(&[
        started(SESSION, Some(4001)),
        prompt(SESSION, START + 1, Some(4001)),
    ]);
    studio.tick(START + 5 * HOUR);
    assert_eq!(studio.session(SESSION).unwrap().state, State::Running);
}

/// An `AskUserQuestion` call: the session needs Daniel until it resolves.
fn asking(session: &str, at: u64) -> String {
    event(
        session,
        "PreToolUse",
        at,
        json!({
            "tool_name": "AskUserQuestion", "tool_use_id": "q1", "prompt_id": "p-1",
            "tool_input": { "questions": [{ "question": "Which?", "options": [{ "label": "A" }] }] },
        }),
    )
}

/// A session with no pid, quiet since `START + 1`, in each state the stale rule covers.
fn quiet(state: State) -> Studio {
    let mut lines = vec![started(SESSION, None)];
    match state {
        State::YourTurn => {}
        State::Idle => {}
        State::Running => lines.push(prompt(SESSION, START + 1, None)),
        State::NeedsYou => {
            lines.push(prompt(SESSION, START + 1, None));
            lines.push(asking(SESSION, START + 1));
        }
        State::Ended => unreachable!(),
    }
    let mut studio = Studio::replayed(&lines);
    if state == State::Idle {
        studio.tick(START + 3 * HOUR);
    }
    studio
}

#[test]
fn a_session_with_no_pid_is_stale_after_a_day_in_every_state_and_not_a_millisecond_before() {
    for state in [
        State::YourTurn,
        State::Idle,
        State::Running,
        State::NeedsYou,
    ] {
        let studio = quiet(state);
        // Replayed lines set no tick, so the state is still the one the events left.
        let last = studio.session(SESSION).unwrap().agent.last_event_at;
        assert_eq!(studio.session(SESSION).unwrap().state, state, "{state:?}");
        assert!(
            studio.stale(last + DAY - 1).is_empty(),
            "{state:?} at 24 h - 1 ms"
        );
        assert_eq!(studio.stale(last + DAY), [SESSION], "{state:?} at 24 h");
    }
}

#[test]
fn a_session_with_a_pid_is_never_stale_and_a_dead_pid_still_ends_process_gone() {
    let studio = Studio::replayed(&[started(SESSION, Some(4001))]);
    assert!(studio.stale(START + 30 * DAY).is_empty());
    assert_eq!(studio.gone(table(&[])), [SESSION]);
}

/// Off the page is not off the sweeps (#1523): a hidden or cleared session whose agent is gone, or silent for a day,
/// ends as a listed one does, and its end puts it back nowhere.
#[test]
fn a_hidden_or_cleared_session_ends_as_any_other() {
    for (mark, sent) in [(studio_core::DELETE, 0), (studio_core::CLEAR, 1)] {
        for (pid, reason) in [(Some(4001), "process_gone"), (None, "stale")] {
            let mut studio = Studio::replayed(&[
                started(SESSION, pid),
                event(SESSION, mark, START + 1, json!({})),
            ]);
            let due =
                |studio: &Studio| [studio.gone(table(&[])), studio.stale(START + DAY)].concat();
            assert_eq!(due(&studio), [SESSION], "{mark}, {reason}");
            studio.apply(&event(
                SESSION,
                "SessionEnd",
                START + DAY,
                json!({ "reason": reason }),
            ));
            assert_eq!(
                studio.session(SESSION).unwrap().state,
                State::Ended,
                "{mark}, {reason}"
            );
            assert!(due(&studio).is_empty(), "{mark}, {reason}: once");
            let listed: Vec<bool> = studio.sessions().iter().map(|s| s.off_list).collect();
            assert_eq!(listed, vec![true; sent], "{mark}, {reason}");
        }
    }
}

#[test]
fn an_ended_session_is_not_stale() {
    let end = event(
        SESSION,
        "SessionEnd",
        START + 1 + DAY,
        json!({ "reason": "stale" }),
    );
    let studio = Studio::replayed(&[started(SESSION, None), end]);
    assert!(studio.stale(START + 30 * DAY).is_empty());
}

#[test]
fn a_stale_end_ends_the_session_and_its_next_event_revives_it_live_and_after_a_restart() {
    let end = event(
        SESSION,
        "SessionEnd",
        START + 1 + DAY,
        json!({ "reason": "stale" }),
    );
    let again = prompt(SESSION, START + 2 * DAY, None);
    let mut lines = vec![started(SESSION, None), prompt(SESSION, START + 1, None)];

    let mut live = Studio::replayed(&lines);
    live.apply(&end);
    lines.push(end);
    let restarted = Studio::replayed(&lines);
    for studio in [&live, &restarted] {
        assert_eq!(studio.session(SESSION).unwrap().state, State::Ended);
    }
    live.apply(&again);
    lines.push(again);
    let restarted = Studio::replayed(&lines);
    for studio in [&live, &restarted] {
        assert_eq!(studio.session(SESSION).unwrap().state, State::Running);
    }
}

#[test]
fn a_session_that_ended_stale_mid_turn_is_running_again_at_its_next_tool_call() {
    let mut studio = Studio::replayed(&[started(SESSION, None), prompt(SESSION, START + 1, None)]);
    let end = event(
        SESSION,
        "SessionEnd",
        START + 1 + DAY,
        json!({ "reason": "stale" }),
    );
    studio.apply(&end);
    assert_eq!(studio.session(SESSION).unwrap().state, State::Ended);
    let tool = event(
        SESSION,
        "PreToolUse",
        START + 2 * DAY,
        json!({
            "tool_name": "Bash", "tool_use_id": "t1", "prompt_id": "p-1", "tool_input": { "command": "ls" },
        }),
    );
    studio.apply(&tool);
    assert_eq!(studio.session(SESSION).unwrap().state, State::Running);
    let stop = event(
        SESSION,
        "Stop",
        START + 2 * DAY + 1,
        json!({ "prompt_id": "p-1" }),
    );
    studio.apply(&stop);
    assert_eq!(studio.session(SESSION).unwrap().state, State::YourTurn);
}

#[test]
fn a_stale_end_written_before_the_session_had_been_quiet_a_day_is_ignored() {
    // The sweep read the log just before the session's last event landed: the line's own time
    // says the session spoke less than a day before it.
    let lines = [
        started(SESSION, None),
        prompt(SESSION, START + 1, None),
        event(
            SESSION,
            "SessionEnd",
            START + DAY,
            json!({ "reason": "stale" }),
        ),
    ];
    let studio = Studio::replayed(&lines);
    assert_eq!(studio.session(SESSION).unwrap().state, State::Running);
}

#[test]
fn a_stale_end_adds_no_work_time_though_a_replay_never_ticked_the_session_idle() {
    let mut lines = vec![started(SESSION, None), prompt(SESSION, START + 1, None)];
    let before = Studio::replayed(&lines)
        .session(SESSION)
        .unwrap()
        .work
        .agent_ms;
    lines.push(event(
        SESSION,
        "SessionEnd",
        START + 1 + DAY,
        json!({ "reason": "stale" }),
    ));
    let after = Studio::replayed(&lines)
        .session(SESSION)
        .unwrap()
        .work
        .agent_ms;
    assert_eq!(after, before);
}

//! A session deleted for good (spec #1521, "Permanent deletion"; #1540): the studio loses it, a late line does not bring it
//! back, a resume makes a new one, and a saved state's text loses it with no other byte changed.

use crate::common;
use serde_json::{Value, json};
use studio_core::{Erasure, NotAState, StoredWork, Studio, is_state_without, state_without};

const GONE: &str = "5b1e0c7a-2d94-4f63-a8e1-9c3f6d20b417";
/// The id a `/clear` gave it.
const GONE_2: &str = "9a7d3e21-0c4b-4e8f-b6a2-71d5c0e9f384";
const OTHER: &str = "c3f0a8d2-6e17-4b59-9d4c-2a8e5f1b7c06";
/// An agy conversation.
const AGY: &str = "e1b7c2d4-93a5-4f08-8c6e-5d2f7a90b3c1";
/// A worker of it.
const WORKER: &str = "7f3e9d10-5b28-4c6a-b1d7-0e4a8c2f6b95";
/// When it was deleted.
const AT: u64 = 100_000;

fn event(id: &str, name: &str, at: u64, extra: Value) -> String {
    common::event(id, name, "/w/app", at, extra)
}

fn turn(id: &str, prompt: &str, at: u64) -> Vec<String> {
    vec![
        event(
            id,
            "UserPromptSubmit",
            at,
            json!({ "prompt": prompt, "prompt_id": prompt }),
        ),
        event(
            id,
            "Stop",
            at + 1_000,
            json!({ "prompt_id": prompt, "last_assistant_message": "Done." }),
        ),
    ]
}

/// A turn, a `/clear`, a turn under the second id, and the end.
fn whole_session() -> Vec<String> {
    let mut lines = turn(GONE, "p1", 1_000);
    lines.push(event(
        GONE,
        "SessionEnd",
        3_000,
        json!({ "reason": "clear" }),
    ));
    lines.push(event(
        GONE_2,
        "SessionStart",
        3_100,
        json!({ "source": "clear" }),
    ));
    lines.extend(turn(GONE_2, "p2", 4_000));
    lines.push(event(
        GONE_2,
        "SessionEnd",
        6_000,
        json!({ "reason": "other" }),
    ));
    lines
}

fn agy(at: u64) -> String {
    json!({ "conversationId": AGY, "hookEventName": "PreInvocation", "cwd": "/w/app", "studio_agent": "agy",
        "invocationNum": 0, "initialNumSteps": 1, "lastUserInput": "Look.", "studio_received_ms": at })
    .to_string()
}

/// agy's conversation `WORKER`, which works for `AGY` (#1786).
fn agy_worker(at: u64) -> String {
    let mut line: Value = serde_json::from_str(&agy(at)).unwrap();
    line["conversationId"] = WORKER.into();
    line["rootConversationId"] = AGY.into();
    line.to_string()
}

fn erasure(ids: &[&str]) -> Erasure {
    Erasure {
        ids: ids.iter().map(|id| (*id).to_owned()).collect(),
        at: AT,
    }
}

/// What `studio` saves of its sessions: not its place in the log, nor how long its checks took.
fn kept(studio: &Studio) -> Value {
    let saved = String::from_utf8(studio.save()).unwrap();
    let mut state: Value = serde_json::from_str(saved.split_once('\n').unwrap().1).unwrap();
    let fields = state.as_object_mut().unwrap();
    fields.remove("log_end");
    fields.remove("durations");
    state
}

#[test]
fn an_erased_session_leaves_the_studio_as_if_it_had_never_been_there() {
    let never = kept(&Studio::replayed(turn(OTHER, "p1", 2_000)));
    let mut lines = whole_session();
    lines.extend(turn(OTHER, "p1", 2_000));
    lines.extend([agy(2_500), agy_worker(2_600)]);
    let mut studio = Studio::replayed(&lines);
    studio.select(GONE_2);
    studio.mark_unseen(GONE_2);

    studio.erase(&erasure(&[GONE, GONE_2]));
    let agys = studio.ids_in_memory(AGY);
    assert_eq!(agys, [AGY, WORKER], "a worker's lines go with its session");
    studio.erase(&erasure(&[AGY, WORKER]));
    assert_eq!(kept(&studio), never);
    assert!(studio.selection().is_none());

    // A hook's line that lands after the deletion, a second read of the log, and the deletion's own line.
    let late = event(
        GONE_2,
        "Notification",
        AT,
        json!({ "notification_type": "idle_prompt" }),
    );
    let own = erasure(&[GONE, GONE_2]).line().to_string();
    for line in lines[..lines.len() - 4]
        .iter()
        .chain([&agy(AT), &agy_worker(AT), &late, &own])
    {
        if !line.contains(OTHER) {
            assert_eq!(studio.apply(line), []);
        }
    }
    assert_eq!(kept(&studio), never);
}

/// The stored session that Daniel has open and the work of a stored one go too, but not that of one that began after the deletion.
#[test]
fn an_erased_session_leaves_the_viewing_slot_and_the_stored_work() {
    let mut studio = Studio::replayed(whole_session());
    let stored = studio.stored(GONE).unwrap();
    studio.let_go(&[GONE.into()]);
    let work = |id: &str, started_at: u64| StoredWork {
        id: id.into(),
        started_at,
        work: Default::default(),
    };
    studio.keep_stored_work(vec![work(GONE, AT), work(OTHER, 1), work(GONE, AT + 1)]);
    studio.view_stored(stored);
    assert!(studio.session(GONE).is_some());

    studio.erase(&erasure(&[GONE, GONE_2]));

    assert!(studio.in_slot().is_none() && studio.selection().is_none());
    let left = studio.stored_work().iter();
    let left: Vec<_> = left.map(|w| (w.id.as_str(), w.started_at)).collect();
    assert_eq!(left, [(OTHER, 1), (GONE, AT + 1)]);
}

/// A session deleted for good has an id that another one still lists as a `/clear` gave it (#1726): from then on it names no session,
/// so a resume is a new one.
#[test]
fn an_erased_id_is_no_longer_another_sessions() {
    let mut studio = Studio::replayed(whole_session());
    studio.erase(&erasure(&[GONE_2]));
    assert!(studio.in_memory(GONE_2).is_none());
    for line in turn(GONE_2, "p3", AT + 1) {
        studio.apply(&line);
    }

    let prompts = |id: &str| {
        let turns = studio.in_memory(id).unwrap().turns.iter();
        turns.map(|t| t.prompt.clone()).collect::<Vec<_>>()
    };
    assert_eq!(
        (prompts(GONE), prompts(GONE_2)),
        (vec!["p1".into(), "p2".into()], vec!["p3".into()])
    );
}

/// A resume after the deletion starts a session of its own, under either id, which a second reading of the deletion leaves.
#[test]
fn a_resumed_session_has_only_what_came_after_its_deletion() {
    for id in [GONE, GONE_2] {
        let mut studio = Studio::replayed(whole_session());
        studio.erase(&erasure(&[GONE, GONE_2]));
        for line in turn(id, "p3", AT + 1) {
            studio.apply(&line);
        }

        studio.erase(&erasure(&[GONE, GONE_2]));

        let session = studio.session(id).expect("resumed");
        assert_eq!(
            (session.agent.id.as_str(), session.agent.started_at),
            (id, AT + 1)
        );
        let prompts: Vec<&str> = session.turns.iter().map(|t| t.prompt.as_str()).collect();
        assert_eq!(prompts, ["p3"], "{id}");
        assert_eq!(studio.sessions().len(), 1);
    }
}

#[test]
fn the_deletions_line_reads_back_and_no_other_line_reads_as_one() {
    let erasure = erasure(&[GONE, GONE_2]);
    let line = erasure.line();
    assert_eq!(Erasure::of_line(&line.to_string()), Some(erasure));
    // An older build makes a session of any line with this field.
    assert_eq!(line.get("session_id"), None);

    let quoted = event(
        OTHER,
        "UserPromptSubmit",
        1,
        json!({ "prompt": line.to_string() }),
    );
    assert_eq!(Erasure::of_line(&quoted), None);
    let mut studio = Studio::replayed([line.to_string()]);
    assert_eq!(kept(&studio), kept(&Studio::default()), "it is no drift");
    studio.replay(&quoted);
    assert_eq!(studio.sessions().len(), 1);
}

/// The frozen saved state of format 19, with no session of the deletion.
const STATE: &str =
    include_str!("../../understanding/tests/fixtures/stored/state-v19/studio-state.json");

/// `STATE` with the session put in where `at` says, among the others' entries.
fn with_session(state: &str, before: &str, started_at: u64) -> String {
    let session = format!(
        r#""{GONE}":{{"id":"{GONE}","started_at":{started_at},"turns":[{{"reply":"a \"}},{{\" b"}}]}},"#
    );
    let agy = format!(r#""conversations":{{"{GONE}":{{"cwd":"/w"}},"#);
    let put = |text: &str, at: &str, new: String| {
        assert_eq!(text.matches(at).count(), 1, "{at}");
        text.replace(at, &new)
    };
    let state = put(state, before, format!("{session}{before}"));
    let state = put(&state, r#""conversations":{"#, agy);
    put(
        &state,
        r#""rows":{"#,
        format!(r#""rows":{{"{GONE_2}":"{GONE}","#),
    )
}

#[test]
fn a_saved_states_text_loses_the_session_and_no_other_byte() {
    let both = erasure(&[GONE, GONE_2]);
    // Its entry is the first, or between others.
    for before in [r#""sess-3":{"id""#, r#""sess-4":{"id""#] {
        let state = with_session(STATE, before, 5_000);
        assert_eq!(
            state_without(&state, &both),
            Ok(Some(STATE.into())),
            "{before}"
        );
    }
    // The last entry, spaced as no build writes it.
    let spaced = r#"studio-state 19
{ "sessions" : { "a" : {"started_at" : 1} , "GONE" : {"started_at" : 2 } } , "rows" : {"GONE_2" : "GONE" } , "selected" : "GONE" }
"#;
    let spaced = spaced.replace("GONE_2", GONE_2).replace("GONE", GONE);
    let left = "studio-state 19\n{ \"sessions\" : { \"a\" : {\"started_at\" : 1}  } , \"rows\" : { } , \"selected\" : null }\n";
    assert_eq!(state_without(&spaced, &both), Ok(Some(left.into())));
    // Of an older format, and with a header plotkeeper doesn't know.
    for header in ["studio-state 16\n", "studio-state next\n", ""] {
        let older = STATE.replace("studio-state 19\n", header);
        let state = with_session(&older, r#""sess-4":{"id""#, 5_000);
        assert_eq!(state_without(&state, &both), Ok(Some(older)), "{header}");
    }
    // The selection and the mark that name it.
    let marks = |id: &str| format!(r#""selected":{id},"viewed":{id},"held":{id}"#);
    assert_eq!(STATE.matches(&marks("null")).count(), 1);
    let named = STATE.replace(&marks("null"), &marks(&format!("\"{GONE_2}\"")));
    assert_eq!(state_without(&named, &both), Ok(Some(STATE.into())));
}

#[test]
fn a_saved_state_without_the_session_or_that_does_not_read_is_left() {
    let both = erasure(&[GONE, GONE_2]);
    assert_eq!(state_without(STATE, &both), Ok(None));
    let resumed = with_session(STATE, r#""sess-4":{"id""#, AT + 1);
    assert_eq!(
        state_without(&resumed, &both),
        Ok(None),
        "it began after the deletion"
    );

    let state = with_session(STATE, r#""sess-4":{"id""#, 5_000);
    let elsewhere = state.replace(r#""drift":[]"#, &format!(r#""drift":["{GONE}"]"#));
    assert_ne!(elsewhere, state);
    for broken in [
        &state[..state.len() / 2],
        "studio-state 19\n",
        "studio-state 16\n[1]",
        "studio-state 16\n{\"rows\":{}}",
        // A place of the session this build doesn't know.
        &elsewhere,
    ] {
        assert_eq!(state_without(broken, &both), Err(NotAState));
    }
}

/// What is read back before it takes a state's place: the state without the session, and nothing else.
#[test]
fn only_the_state_without_the_session_passes_as_it() {
    let both = erasure(&[GONE, GONE_2]);
    let state = with_session(STATE, r#""sess-4":{"id""#, 5_000);
    assert!(is_state_without(STATE, &state, &both));

    let other = STATE.replacen("Light or dark?", "Light or Dark?", 1);
    let header = STATE.replace("studio-state 19", "studio-state 18");
    let half = &STATE[..STATE.len() / 2];
    for wrong in [
        state.as_str(),
        &other,
        &header,
        half,
        "",
        "studio-state 19\n{\"sessions\":{}}",
    ] {
        assert!(!is_state_without(wrong, &state, &both), "{wrong:.60}");
    }
}

/// A worker with a row of its own, whose root was deleted, waits for it no more: no saved state names a deleted session.
#[test]
fn a_saved_states_worker_forgets_its_deleted_root() {
    let saved = String::from_utf8(Studio::replayed([agy_worker(AT + 1)]).save()).unwrap();
    assert!(saved.contains(AGY));
    let left = state_without(&saved, &erasure(&[AGY])).unwrap().unwrap();
    assert!(!left.contains(AGY));
    assert!(
        left.contains(&format!(r#""{WORKER}":{{"#)),
        "the worker stays"
    );
    assert!(is_state_without(&left, &saved, &erasure(&[AGY])));

    // Nor does the studio, so a resume of the deleted session does not take it in.
    let mut studio = Studio::replayed([agy_worker(AT + 1)]);
    studio.erase(&erasure(&[AGY]));
    studio.apply(&agy(AT + 2));
    assert_eq!(studio.ids_in_memory(AGY), [AGY]);
    assert_eq!(studio.ids_in_memory(WORKER), [WORKER]);
}

/// A stored session whose worker became a session of its own meanwhile comes back without it, and leaves that one as it is.
#[test]
fn a_stored_session_comes_back_without_a_worker_that_is_a_session_of_its_own() {
    let mut studio = Studio::replayed([agy(1_000), agy_worker(1_100)]);
    let mut stored = studio.stored(AGY).unwrap();
    studio.let_go(&[AGY.into()]);
    studio.apply(&agy_worker(2_000));
    stored.keep_aliases(&[AGY.into()]);
    let text = serde_json::to_string(&stored).unwrap();
    let conversations = text.split_once("subagent_conversations");
    assert!(conversations.is_none(), "no part of it stays in the file");
    studio.come_back(stored);

    assert_eq!(studio.ids_in_memory(WORKER), [WORKER]);
    assert_eq!(studio.ids_in_memory(AGY), [AGY]);
}

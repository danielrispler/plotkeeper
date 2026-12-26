//! Seam 1 (danielrispler/Falinks#369, Testing Decisions) for notifications (danielrispler/Falinks#380): replay hook events live through the
//! core and check its notices. Each belongs to a top-level session and names the subagent it comes
//! from (danielrispler/Falinks#369, decision 22).

use crate::common::{FIRST, SECOND, TWO, stop};
use std::time::Duration;
use studio_core::{Due, Notifications, Output, State, Studio};

/// The scripted session of `record-subagent-run.sh` (danielrispler/Falinks#370): a worktree worker completes, and a
/// helper is stopped mid-step (line 25 says `killed`).
const RUN: &str = include_str!("fixtures/subagent-run.jsonl");
const RUN_SESSION: &str = "40e8e6ef-9b2f-4467-9b55-87c2d053b616";
const RUN_HELPER: &str = "a551b1ece0a4430ce";

/// The notices other than "needs you" when the log's lines arrive live.
fn failures(log: &str) -> Vec<Output> {
    let mut studio = Studio::default();
    let outputs = log.lines().flat_map(|line| studio.apply(line));
    outputs
        .filter(|o| matches!(o, Output::Failed { .. }))
        .collect()
}

#[test]
fn a_failed_helper_raises_no_notice() {
    assert_eq!(failures(RUN), []);
}

#[test]
fn a_failed_worker_raises_one_notice_on_its_sessions_line_naming_it() {
    // The same run, with the stopped subagent spawned in its own worktree (lines 6 and 7).
    let log = RUN.replace(
        r#""description":"Wait and report","prompt""#,
        r#""description":"Wait and report","isolation":"worktree","prompt""#,
    );

    assert_eq!(
        failures(&log),
        [Output::Failed {
            session_id: RUN_SESSION.into(),
            agent: RUN_HELPER.into(),
        }]
    );
}

/// Hand-written (danielrispler/Falinks#379): a background helper asks a question across its session's `Stop`.
const CHILD: &str = include_str!("fixtures/child-question.jsonl");

#[test]
fn a_childs_question_raises_one_needs_you_naming_the_child() {
    let mut studio = Studio::default();
    let outputs = CHILD.lines().flat_map(|line| studio.apply(line));
    let notices: Vec<Output> = outputs
        .filter(|o| matches!(o, Output::NeedsYou { .. } | Output::Failed { .. }))
        .collect();

    assert_eq!(
        notices,
        [Output::NeedsYou {
            session_id: "b8d4f2a6-3c71-4e9b-8a05-6f1d2c7e9b43".into(),
            agent: Some("a2c6e8f0b4d1a3c5e".into()),
        }]
    );
}

/// Hand-written: a worktree worker's `Explore` helper waits on Daniel's permission.
const TREE: &str = include_str!("fixtures/subagent-tree.jsonl");
const TREE_SESSION: &str = "e3b1c7a2-5d84-4f19-9a6e-2c8d0f4b7e15";
const TREE_EXPLORE: &str = "a5d9f1b3c7e2a4b6d";

#[test]
fn a_notice_says_its_sessions_folder_and_short_id_and_the_child_it_names() {
    let studio = Studio::replayed(TREE.lines());

    assert_eq!(studio.notice_body(TREE_SESSION, None), "Falinks e3b1c7a2");
    assert_eq!(
        studio.notice_body(TREE_SESSION, Some(TREE_EXPLORE)),
        "Falinks e3b1c7a2 · Find the session tests"
    );
}

#[test]
fn a_notice_names_a_child_with_no_description_by_its_short_id() {
    let log = TREE.replace(r#""description":"Find the session tests","#, "");
    let studio = Studio::replayed(log.lines());

    assert_eq!(
        studio.notice_body(TREE_SESSION, Some(TREE_EXPLORE)),
        "Falinks e3b1c7a2 · a5d9f"
    );
}

#[test]
fn a_folder_ending_in_a_slash_shows_its_whole_cwd() {
    let log = TREE.replace(
        r#""cwd":"/Users/danielrispler/work/Falinks""#,
        r#""cwd":"/Users/danielrispler/work/Falinks/""#,
    );
    let studio = Studio::replayed(log.lines());

    assert_eq!(
        studio.notice_body(TREE_SESSION, None),
        "/Users/danielrispler/work/Falinks/ e3b1c7a2"
    );
    let session = studio.session(TREE_SESSION).expect("the session");
    assert_eq!(session.folder_name, "/Users/danielrispler/work/Falinks/");
}

/// `ms` milliseconds after the app started, on the monotonic clock the notices are combined on
/// (danielrispler/Falinks#434, decision 28).
fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// The notification due at `ms`, from a window that is not focused, with no session needing Daniel.
fn due(notifications: &mut Notifications, ms: u64) -> Option<(String, String)> {
    notifications
        .due(at(ms), || false, |_| false, Vec::new)
        .notification
        .map(|n| (n.title, n.body))
}

#[test]
fn notices_within_3_seconds_of_the_first_give_one_notification() {
    let mut notifications = Notifications::default();
    notifications.push(
        "Worker failed",
        FIRST,
        "Falinks e3b1c7a2".into(),
        at(10_000),
    );
    notifications.push("New card", SECOND, "Falinks 5d7f69ab".into(), at(11_500));

    assert_eq!(due(&mut notifications, 12_999), None);
    assert_eq!(
        due(&mut notifications, 13_000),
        Some((
            "2 notices".into(),
            "Worker failed: Falinks e3b1c7a2\nNew card: Falinks 5d7f69ab".into()
        ))
    );
    assert_eq!(due(&mut notifications, 20_000), None);

    // A later notice starts its own.
    notifications.push(
        "Worker failed",
        SECOND,
        "Falinks 5d7f69ab · Implement #355".into(),
        at(21_000),
    );
    assert_eq!(
        due(&mut notifications, 24_000),
        Some((
            "Worker failed".into(),
            "Falinks 5d7f69ab · Implement #355".into()
        ))
    );
}

/// Notices pushed, each its title and session.
type Pushed<'a> = &'a [(&'a str, &'a str)];

/// A notification of one notice names its session, so that pressing it selects that session; notices combined into one
/// name none (spec #873). A row is the notices pushed 1 second apart, the sessions still needing Daniel, and the session
/// the notification names.
#[test]
fn a_notification_names_its_session_when_it_is_one_notice() {
    let rows: [(Pushed, &[&str], Option<&str>); 4] = [
        (&[("Worker failed", FIRST)], &[], Some(FIRST)),
        (&[("Needs you", SECOND)], &[SECOND], Some(SECOND)),
        // The needs-you no longer needs Daniel when it is due, so one notice is left.
        (
            &[("Needs you", SECOND), ("Worker failed", FIRST)],
            &[],
            Some(FIRST),
        ),
        (&[("Worker failed", FIRST), ("Your turn", FIRST)], &[], None),
    ];
    for (pushed, needing, named) in rows {
        let mut notifications = Notifications::default();
        for (i, (title, session)) in pushed.iter().enumerate() {
            let now = at(10_000 + 1_000 * i as u64);
            match *title {
                "Needs you" => notifications.push_needs_you(session, String::new(), now),
                "Your turn" => notifications.push_your_turn(session, String::new(), now),
                title => notifications.push(title, session, String::new(), now),
            }
        }
        let due = notifications.due(at(14_000), || false, |id| needing.contains(&id), Vec::new);
        let notification = due.notification.expect("a notification");
        assert_eq!(notification.session.as_deref(), named, "{pushed:?}");
    }
}

#[test]
fn a_focused_window_gets_no_notification() {
    let mut notifications = Notifications::default();
    notifications.push("New card", FIRST, "Falinks e3b1c7a2".into(), at(10_000));

    // Daniel is looking at the list, so the notice is dropped, not held for later.
    assert_eq!(
        notifications
            .due(at(13_000), || true, |_| false, Vec::new)
            .notification,
        None
    );
    assert_eq!(due(&mut notifications, 14_000), None);
}

/// `permission-write.jsonl`'s session: a `Write` waits on Daniel's permission (line 3), and he
/// allows it (line 5).
const PERMISSION: &str = include_str!("fixtures/permission-write.jsonl");

/// The notification due 3 seconds after the log's first `upto` lines arrive live, each queued as
/// the shell queues it, with the window unfocused.
fn needs_you_notification(upto: usize) -> Option<(String, String)> {
    let mut studio = Studio::default();
    let mut notifications = Notifications::default();
    for line in PERMISSION.lines().take(upto) {
        for output in studio.apply(line) {
            if let Output::NeedsYou { session_id, agent } = output {
                let body = studio.notice_body(&session_id, agent.as_deref());
                notifications.push_needs_you(&session_id, body, at(1_000));
            }
        }
    }
    let needs_you = |id: &str| {
        studio
            .session(id)
            .is_some_and(|s| s.state == State::NeedsYou)
    };
    notifications
        .due(at(4_000), || false, needs_you, Vec::new)
        .notification
        .map(|n| (n.title, n.body))
}

#[test]
fn a_needs_you_notice_shows_while_its_session_still_needs_you() {
    assert_eq!(
        needs_you_notification(3),
        Some(("Needs you".into(), "Falinks 7f3c2a9e".into()))
    );
}

#[test]
fn a_permission_answered_within_3_seconds_shows_no_needs_you_notice() {
    assert_eq!(needs_you_notification(5), None);
}

/// What is due 3 seconds after the sessions `stopped` reach "your turn" live, each queued as the
/// shell queues it, with the first session selected and the window `focused` or not.
fn your_turn_due(stopped: &[&str], focused: bool) -> Due {
    let mut studio = Studio::replayed(TWO.lines());
    studio.select(FIRST);
    let mut notifications = Notifications::default();
    for id in stopped {
        for output in studio.apply(&stop(id)) {
            if let Output::YourTurn { session_id } = output {
                let body = studio.notice_body(&session_id, None);
                notifications.push_your_turn(&session_id, body, at(1_000));
            }
        }
    }
    let on_screen = studio
        .selected()
        .map(|s| s.agent.id.clone())
        .into_iter()
        .collect();
    notifications.due(at(4_000), || focused, |_| false, || on_screen)
}

/// The notification of `your_turn_due`.
fn your_turn_notification(stopped: &[&str], focused: bool) -> Option<(String, String)> {
    your_turn_due(stopped, focused)
        .notification
        .map(|n| (n.title, n.body))
}

#[test]
fn a_session_starting_raises_no_your_turn() {
    // Line 4 is the second session's `SessionStart`: at your turn, with no turn ended.
    let mut studio = Studio::default();
    let outputs = TWO.lines().flat_map(|line| studio.apply(line));
    assert!(
        !outputs
            .into_iter()
            .any(|o| matches!(o, Output::YourTurn { .. }))
    );
}

#[test]
fn your_turn_notifies_while_not_focused_for_the_selected_session_too() {
    assert_eq!(
        your_turn_notification(&[FIRST], false),
        Some(("Your turn".into(), "Falinks c41d8e27".into()))
    );
}

#[test]
fn two_sessions_reaching_your_turn_together_give_one_notification() {
    assert_eq!(
        your_turn_notification(&[FIRST, SECOND], false),
        Some((
            "2 notices".into(),
            "Your turn: Falinks c41d8e27\nYour turn: issue-322-terminals 9e0b5f13".into()
        ))
    );
}

/// A your-turn notice still held when its session turns out to wait for its agent's usage limit (#1672) never shows; another
/// session's does.
#[test]
fn a_session_that_waits_for_the_limit_drops_its_held_your_turn() {
    let mut notifications = Notifications::default();
    notifications.push_your_turn(FIRST, "first".into(), at(1_000));
    notifications.push_your_turn(SECOND, "second".into(), at(1_000));
    notifications.drop_your_turn(|id| id == FIRST);
    let due = notifications.due(at(4_000), || false, |_| false, Vec::new);
    assert_eq!(due.notification.map(|n| n.body), Some("second".into()));
}

/// Takes `line` live at `ms`, queueing its your-turn and round notices as the shell queues them.
fn take_live(studio: &mut Studio, notifications: &mut Notifications, line: &str, ms: u64) {
    for output in studio.apply(line) {
        match output {
            Output::YourTurn { session_id } => {
                notifications.push_your_turn(&session_id, String::new(), at(ms));
            }
            Output::QuestionsInReply { session_id } => {
                notifications.push_round(&session_id, String::new(), at(ms));
            }
            _ => {}
        }
    }
}

/// Spec #967, Q39: a round's line turns its session's your-turn alert into a needs-you one, with no second sound. A row
/// is when the round's line lands after the `Stop` at 1 s, whether Daniel prompted half a second later, and what is due
/// at 4 s and 3 seconds after the line, unfocused: the notification's title and the sound.
#[test]
fn a_rounds_line_retitles_its_turns_alert_needs_you_with_no_second_sound() {
    use studio_core::Sound::{self, YourTurn};
    let shown = |title: &str, sound| (Some(title.to_owned()), sound);
    /// What is due: the notification's title and the sound.
    type Due = (Option<String>, Option<Sound>);
    let rows: [(&str, u64, bool, [Due; 2]); 4] = [
        (
            "before the your-turn shows",
            2_000,
            false,
            [shown("Needs you", Some(YourTurn)), (None, None)],
        ),
        // The retitled alert is a needs-you one: it is dropped once the session no longer needs Daniel.
        (
            "before the your-turn shows, and Daniel prompted",
            2_000,
            true,
            [(None, None), (None, None)],
        ),
        (
            "after it showed",
            5_000,
            false,
            [shown("Your turn", Some(YourTurn)), shown("Needs you", None)],
        ),
        (
            "after it showed, and Daniel prompted",
            5_000,
            true,
            [shown("Your turn", Some(YourTurn)), (None, None)],
        ),
    ];
    let line = |name: &str, ms: u64, extra: serde_json::Value| {
        crate::common::event("s1", name, "/w/plotkeeper", 1_800_000_000_000 + ms, extra)
    };
    for (case, round_at, prompted, expected) in rows {
        let round = serde_json::json!({ "session_id": "s1", "hook_event_name": studio_core::ROUND,
            "studio_turn": "s1@1800000001000", "studio_questions": 1,
            "studio_received_ms": 1_800_000_000_000 + round_at })
        .to_string();
        let (mut studio, mut notifications) = (Studio::default(), Notifications::default());
        let grill = line(
            "UserPromptSubmit",
            0,
            serde_json::json!({ "prompt": "Grill me", "prompt_id": "p1" }),
        );
        take_live(&mut studio, &mut notifications, &grill, 0);
        let reply =
            serde_json::json!({ "last_assistant_message": "Q1: which store?", "prompt_id": "p1" });
        take_live(
            &mut studio,
            &mut notifications,
            &line("Stop", 1_000, reply),
            1_000,
        );
        let due = |studio: &Studio, notifications: &mut Notifications, ms: u64| {
            let needs_you = |id: &str| {
                studio
                    .session(id)
                    .is_some_and(|s| s.state == State::NeedsYou)
            };
            let due = notifications.due(at(ms), || false, needs_you, Vec::new);
            (due.notification.map(|n| n.title), due.sound)
        };
        let answer = line(
            "UserPromptSubmit",
            round_at + 500,
            serde_json::json!({ "prompt": "Q1: the file", "prompt_id": "p2" }),
        );
        if round_at < 4_000 {
            take_live(&mut studio, &mut notifications, &round, round_at);
            if prompted {
                take_live(&mut studio, &mut notifications, &answer, round_at + 500);
            }
        }
        let first = due(&studio, &mut notifications, 4_000);
        if round_at >= 4_000 {
            take_live(&mut studio, &mut notifications, &round, round_at);
            if prompted {
                take_live(&mut studio, &mut notifications, &answer, round_at + 500);
            }
        }
        let second = due(&studio, &mut notifications, round_at + 3_000);
        assert_eq!([first, second], expected, "{case}");
    }
}

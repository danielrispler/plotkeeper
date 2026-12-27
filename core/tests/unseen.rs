//! Seam 1 for danielrispler/Falinks#556: a your-turn session stays unseen until the page sees it on Daniel's act (#1019),
//! and the sounds that go with needs you and your turn.

use crate::common::{FIRST, SECOND, TWO, event, stop};
use serde_json::json;
use std::time::Duration;
use studio_core::{Due, LiveFacts, Notifications, Output, SeenTurns, Sound, State, Studio};

fn unseen(studio: &Studio, id: &str) -> bool {
    studio.session(id).expect("the session").unseen
}

/// What the store is told once the second session's only turn is seen.
fn second_seen() -> Option<(String, SeenTurns)> {
    let last_started_at = Some(1_793_261_009_550);
    Some((
        SECOND.into(),
        SeenTurns {
            count: 1,
            last_started_at,
        },
    ))
}

/// Both sessions replayed, the first selected, and the second's turn ended live.
fn second_stopped() -> Studio {
    let mut studio = Studio::replayed(TWO.lines());
    studio.select(FIRST);
    studio.apply(&stop(SECOND));
    studio
}

/// What Daniel does to the second session, in order.
enum Act {
    Select(&'static str),
    See(&'static str),
}

/// The second session's read point (#1019, "The read point"): whether it is unseen, its turns seen, and the turns seen when it was
/// selected, which "Since you looked" counts from.
fn read_point(studio: &Studio) -> (bool, u64, u64) {
    let state = serde_json::to_value(studio.session(SECOND).expect("the session")).unwrap();
    let count = |key: &str| state[key].as_u64().expect("a count");
    (
        unseen(studio, SECOND),
        count("seen"),
        count("seen_at_selection"),
    )
}

#[test]
fn the_read_point_moves_only_when_the_page_sees_the_selected_session() {
    use Act::{See, Select};
    // (what, the acts after both replayed with the first selected and the second's turn ended, each `see_session`'s answer, the
    // second's read point after them)
    let rows = [
        (
            "a session that is not selected stays unseen",
            vec![See(SECOND)],
            vec![None],
            (true, 0, 0),
        ),
        (
            "selecting a session does not see it",
            vec![Select(SECOND)],
            vec![],
            (true, 0, 0),
        ),
        (
            "seeing the selected session marks its turns seen, once",
            vec![Select(SECOND), See(SECOND), See(SECOND)],
            vec![Some(1), None],
            (false, 1, 0),
        ),
        (
            "the turns seen when it was selected move only at the next selection",
            vec![Select(SECOND), See(SECOND), Select(FIRST), Select(SECOND)],
            vec![Some(1)],
            (false, 1, 1),
        ),
    ];
    for (what, acts, answers, after) in rows {
        let mut studio = second_stopped();
        let mut seen = Vec::new();
        for act in acts {
            match act {
                Select(id) => studio.select(id),
                See(id) => seen.push(studio.see_session(id).map(|(row, turns)| {
                    assert_eq!(
                        row, SECOND,
                        "{what}: the store keeps the turns seen by the row's id"
                    );
                    turns.count
                })),
            }
        }
        assert_eq!(seen, answers, "{what}");
        assert_eq!(read_point(&studio), after, "{what}");
    }
}

#[test]
fn going_idle_keeps_the_mark_until_daniel_sees_it() {
    let mut studio = second_stopped();
    studio.tick(1_793_261_020_000 + 3 * 60 * 60 * 1000);
    assert_eq!(studio.session(SECOND).unwrap().state, State::Idle);
    assert!(unseen(&studio, SECOND));
    studio.select(SECOND);
    assert_eq!(studio.see_session(SECOND), second_seen());
    assert!(!unseen(&studio, SECOND));
}

#[test]
fn a_running_session_is_never_unseen() {
    let studio = second_stopped();
    assert!(!unseen(&studio, FIRST));
}

#[test]
fn a_turn_ending_while_selected_is_seen_only_when_the_page_sees_it_after() {
    let mut studio = Studio::replayed(TWO.lines());
    studio.select(SECOND);
    // Seeing it while it runs sees nothing, so the turn's end is not seen early.
    assert_eq!(studio.see_session(SECOND), None);
    studio.apply(&stop(SECOND));
    assert!(unseen(&studio, SECOND));
    assert_eq!(studio.see_session(SECOND), second_seen());
}

#[test]
fn mark_unseen_brings_the_mark_back_until_the_session_is_selected_again() {
    let mut studio = second_stopped();
    studio.select(SECOND);
    studio.see_session(SECOND);

    let none = SeenTurns {
        count: 0,
        last_started_at: None,
    };
    assert_eq!(studio.mark_unseen(SECOND), Some((SECOND.into(), none)));
    assert!(unseen(&studio, SECOND));
    // Still on screen, it stays unseen until Daniel selects it again.
    assert_eq!(studio.see_session(SECOND), None);
    assert!(unseen(&studio, SECOND));
    studio.select(FIRST);
    studio.select(SECOND);
    assert_eq!(studio.see_session(SECOND), second_seen());
}

/// The facts the card store keeps once session `s1` has `count` turns seen, the last of them started at `last`; from a
/// build before #1528, which kept only the count, with no `last`.
fn seen_facts(count: usize, last: Option<u64>) -> LiveFacts {
    LiveFacts {
        seen: [("s1".to_string(), count)].into(),
        seen_at: last.map(|at| ("s1".to_string(), at)).into_iter().collect(),
        ..LiveFacts::default()
    }
}

/// #1528: a session whose saved state is lost is rebuilt from what the log still holds, with fewer turns, and still shows
/// the right ones as new. The turns of `s1` are named by when they started, each ended 5 ms later.
#[test]
fn a_rebuilt_session_shows_the_turns_he_has_not_seen_as_new() {
    let all: Vec<u64> = (1..=35).map(|n| n * 10).collect();
    // (what, the facts stored, the turns it is rebuilt with, how many of those are seen)
    let rows = [
        ("whole, all seen", seen_facts(35, Some(350)), &all[..], 35),
        (
            "its last turn, seen",
            seen_facts(35, Some(350)),
            &all[34..],
            1,
        ),
        (
            "whole, the last marked unseen",
            seen_facts(34, Some(340)),
            &all[..],
            34,
        ),
        (
            "its last turn, marked unseen",
            seen_facts(34, Some(340)),
            &all[34..],
            0,
        ),
        (
            "its last 3, one unseen",
            seen_facts(34, Some(340)),
            &all[32..],
            2,
        ),
        ("nothing seen", seen_facts(0, None), &all[..], 0),
        ("no facts of it", LiveFacts::default(), &all[..], 0),
        ("an older count, whole", seen_facts(35, None), &all[..], 35),
        (
            "an older count, one unseen",
            seen_facts(34, None),
            &all[..],
            34,
        ),
        (
            "an older count, its last turn",
            seen_facts(35, None),
            &all[34..],
            1,
        ),
        // The count tells turns of one time apart: lines from before the hook dated them all say 0.
        (
            "undated turns, one unseen",
            seen_facts(2, Some(0)),
            &[0, 0, 0],
            2,
        ),
        ("a clock set back", seen_facts(1, Some(50)), &[50, 20], 1),
    ];
    let turn = |start: u64| {
        let id = json!({ "prompt": "go", "prompt_id": format!("p{start}") });
        ["UserPromptSubmit", "Stop"].map(|name| {
            let at = start + if name == "Stop" { 5 } else { 0 };
            event(
                "s1",
                name,
                "/w",
                if start == 0 { 0 } else { at },
                id.clone(),
            )
        })
    };
    for (what, mut facts, turns, seen) in rows {
        let mut studio = Studio::replayed(turns.iter().flat_map(|start| turn(*start)));
        assert_eq!(studio.session("s1").unwrap().turns.len(), turns.len());
        studio.restore(&mut facts, &[]);
        let session = studio.session("s1").unwrap();
        assert_eq!(session.seen(), seen, "{what}");
        assert_eq!(session.unseen, seen < turns.len(), "{what}");

        // The facts of the session alone, on it as rebuilt, are the same, and so are they applied again.
        let mut again = session.clone();
        again.restore(&mut facts, &[]);
        assert_eq!(&again, session, "{what}: applied twice");

        let next = 1_000;
        for line in turn(next) {
            studio.apply(&line);
        }
        assert!(unseen(&studio, "s1"), "{what}: its next turn is new");
        // An older count is converted once: rebuilt again with its next turn only, that turn is still new.
        let mut studio = Studio::replayed(turn(next));
        studio.restore(&mut facts, &[]);
        assert!(unseen(&studio, "s1"), "{what}: rebuilt with its next turn");
    }
}

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// `permission-write.jsonl`'s session waits on Daniel's permission at line 3.
const PERMISSION: &str = include_str!("fixtures/permission-write.jsonl");
const ASKING: &str = "7f3c2a9e-4b1d-4c8e-9a2f-1d6b5e8c0a31";

/// What is due 3 seconds after the session asks, as the shell queues it, with `selected` selected,
/// the window `focused` or not and the sounds `sounds` on or off.
fn needs_you(selected: Option<&str>, focused: bool, sounds: bool) -> Due {
    let mut studio = Studio::default();
    let mut notifications = Notifications::default();
    notifications.sounds = sounds;
    for line in PERMISSION.lines().take(3) {
        for output in studio.apply(line) {
            if let Output::NeedsYou { session_id, .. } = output {
                notifications.push_needs_you(&session_id, String::new(), at(1_000));
            }
        }
    }
    let on_screen = selected.map(String::from).into_iter().collect();
    notifications.due(at(4_000), || focused, |_| true, || on_screen)
}

/// What is due 3 seconds after the second session's turn ends, with the first selected, and the
/// second in the split's other pane when `split`.
fn your_turn(focused: bool, split: bool) -> Due {
    let mut studio = second_stopped();
    let mut notifications = Notifications::default();
    studio.select(FIRST);
    notifications.push_your_turn(SECOND, String::new(), at(1_000));
    let mut on_screen: Vec<String> = studio
        .selected()
        .map(|s| s.agent.id.clone())
        .into_iter()
        .collect();
    if split {
        on_screen.push(SECOND.into());
    }
    notifications.due(at(4_000), || focused, |_| false, || on_screen)
}

#[test]
fn focused_a_needs_you_on_another_session_sounds_with_no_notification() {
    let due = needs_you(Some(FIRST), true, true);
    assert_eq!(due.sound, Some(Sound::NeedsYou));
    assert_eq!(due.notification, None);
}

#[test]
fn focused_a_needs_you_sounds_at_once_with_its_toast_and_once_only() {
    let mut notifications = Notifications::default();
    notifications.push_needs_you(ASKING, String::new(), at(1_000));
    let selected = || vec![FIRST.to_owned()];
    let due = notifications.due(at(1_200), || true, |_| true, selected);
    assert_eq!(
        due,
        Due {
            sound: Some(Sound::NeedsYou),
            ..Due::default()
        }
    );
    assert_eq!(
        notifications.due(at(1_400), || true, |_| true, selected),
        Due::default()
    );
    assert_eq!(
        notifications.due(at(4_000), || true, |_| true, selected),
        Due::default()
    );
    // A block that cleared before the toast showed never sounds.
    notifications.push_needs_you(ASKING, String::new(), at(5_000));
    assert_eq!(
        notifications.due(at(5_200), || true, |_| false, selected),
        Due::default()
    );
}

#[test]
fn focused_the_viewed_session_makes_no_sound() {
    assert_eq!(needs_you(Some(ASKING), true, true).sound, None);
}

#[test]
fn focused_your_turn_off_screen_sounds_and_toasts_with_no_notification() {
    let due = your_turn(true, false);
    assert_eq!(
        due,
        Due {
            notification: None,
            sound: Some(Sound::YourTurn),
            finished: vec![SECOND.into()],
        }
    );
}

#[test]
fn focused_your_turn_in_the_split_pane_is_on_screen_and_raises_nothing() {
    assert_eq!(your_turn(true, true), Due::default());
}

#[test]
fn focused_your_turn_is_silent_with_sounds_off_but_still_toasts() {
    let mut notifications = Notifications::default();
    notifications.sounds = false;
    notifications.push_your_turn(SECOND, String::new(), at(1_000));
    let due = notifications.due(at(4_000), || true, |_| false, || vec![FIRST.into()]);
    assert_eq!((due.sound, due.finished), (None, vec![SECOND.to_owned()]));
}

#[test]
fn unfocused_a_sound_plays_with_each_needs_you_or_your_turn_notification() {
    let due = needs_you(None, false, true);
    assert!(due.notification.is_some());
    assert_eq!(due.sound, Some(Sound::NeedsYou));
    let due = your_turn(false, false);
    assert_eq!(due.finished, Vec::<String>::new());
    assert!(due.notification.is_some());
    assert_eq!(due.sound, Some(Sound::YourTurn));
}

#[test]
fn unfocused_no_notification_means_no_sound() {
    let mut notifications = Notifications::default();
    notifications.push_needs_you(ASKING, String::new(), at(1_000));
    // Answered within 3 seconds: no notification, so no sound.
    let due = notifications.due(at(4_000), || false, |_| false, Vec::new);
    assert_eq!((due.notification, due.sound), (None, None));
    // A failed worker notifies with no sound.
    notifications.push("Worker failed", ASKING, String::new(), at(5_000));
    let due = notifications.due(at(8_000), || false, |_| false, Vec::new);
    assert!(due.notification.is_some());
    assert_eq!(due.sound, None);
}

#[test]
fn sounds_off_plays_none() {
    assert_eq!(needs_you(Some(FIRST), true, false).sound, None);
    assert_eq!(needs_you(None, false, false).sound, None);
}

// Seam 1 for danielrispler/plotkeeper#124: what happened since Daniel looked, counted from the turns after the
// last one he saw, from hook events replayed through the core.
mod since {
    use serde_json::{Value, json};
    use studio_core::{Numstat, RootDiff, SeenTurns, Studio};

    const ID: &str = "5b1c7e30-9d2a-4f8b-8c63-1e0a7d4b9f52";
    const ROOT: &str = "/w/repo";
    const AT: u64 = 1_800_000_000_000;

    fn line(name: &str, turn: u32, ms: u64, extra: Value) -> String {
        let mut base = crate::common::base(ID, name, ROOT, AT + ms);
        base["prompt_id"] = json!(format!("p{turn}"));
        crate::common::with(base, extra)
    }

    /// Turn `turn`: a prompt, an edit of `file`, `npm run check` with `exit_code`, and a `Stop`.
    fn turn(turn: u32, file: &str, exit_code: i32) -> Vec<String> {
        let base = u64::from(turn) * 100_000;
        let tree = |end: bool| json!({ ROOT: format!("{}{turn}", if end { "e" } else { "s" }) });
        let call = |id: &str, tool: &str, input: Value| json!({ "tool_name": tool, "tool_input": input, "tool_use_id": id });
        let mut check = call(
            &format!("c{turn}"),
            "Bash",
            json!({ "command": "npm run check" }),
        );
        check["tool_response"] = json!({ "stdout": "done", "stderr": "", "exit_code": exit_code });
        let mut edit = call(
            &format!("e{turn}"),
            "Edit",
            json!({ "file_path": format!("{ROOT}/{file}") }),
        );
        edit["tool_response"] = json!({});
        let mut check_failed = check.clone();
        check_failed["error"] = format!("Exit code {exit_code}").into();
        check_failed
            .as_object_mut()
            .unwrap()
            .remove("tool_response");
        vec![
            line(
                "UserPromptSubmit",
                turn,
                base,
                json!({ "prompt": "go", "studio_turn_start": tree(false) }),
            ),
            line("PostToolUse", turn, base + 1_000, edit),
            line(
                "PreToolUse",
                turn,
                base + 2_000,
                call(
                    &format!("c{turn}"),
                    "Bash",
                    json!({ "command": "npm run check" }),
                ),
            ),
            if exit_code == 0 {
                line("PostToolUse", turn, base + 3_000, check)
            } else {
                line("PostToolUseFailure", turn, base + 3_000, check_failed)
            },
            line(
                "Stop",
                turn,
                base + 9_000,
                json!({ "studio_turn_end": tree(true) }),
            ),
        ]
    }

    /// The first `turns` turns seen.
    fn seen(turns: u32) -> SeenTurns {
        SeenTurns {
            count: turns as usize,
            last_started_at: Some(AT + u64::from(turns) * 100_000),
        }
    }

    fn stat(path: &str) -> Numstat {
        Numstat {
            path: path.into(),
            from: None,
            added: Some(2),
            removed: Some(1),
            not_kept: false,
        }
    }

    /// Three turns replayed, their trees diffed: a.rs, then b.rs, then a.rs again with a failing check.
    fn replayed() -> Studio {
        let lines: Vec<String> =
            [turn(1, "a.rs", 0), turn(2, "b.rs", 0), turn(3, "a.rs", 1)].concat();
        let mut studio = Studio::replayed(&lines);
        for ask in studio.turn_diffs(AT + 1_000_000, 10) {
            let path = ["a.rs", "b.rs", "a.rs"][ask.turn];
            studio.set_turn_files(
                &ask,
                Some(vec![RootDiff {
                    root: ROOT.into(),
                    moved: vec![],
                    files: vec![stat(path)],
                }]),
            );
        }
        studio
    }

    #[test]
    fn the_turns_after_the_seen_ones_are_counted_with_their_files_and_check_results() {
        let studio = replayed();
        let session = studio.session(ID).unwrap();
        assert_eq!(session.seen(), 0);
        let all = session.since();
        assert_eq!((all.turns, all.files), (3, 2));
        assert_eq!((all.passed, all.failed, all.ran), (2, 1, 0));
    }

    #[test]
    fn what_he_has_seen_is_left_out() {
        let mut studio = replayed();
        studio.select(ID);
        assert_eq!(studio.see_session(ID), Some((ID.into(), seen(3))));
        // Seeing marked the turns seen, but "since you looked" counts from before this selection.
        assert_eq!(studio.session(ID).unwrap().since().turns, 3);
        // Selected again, nothing is new.
        studio.select(ID);
        assert_eq!(studio.session(ID).unwrap().since().turns, 0);
        // Marked unseen again, the last turn is what he has not seen.
        assert_eq!(studio.mark_unseen(ID), Some((ID.into(), seen(2))));
        let since = studio.session(ID).unwrap().since();
        assert_eq!(
            (since.turns, since.files, since.passed, since.failed),
            (1, 1, 0, 1)
        );
    }

    /// #1019 (D3): seeing the selected session marks the turns that have ended seen, in any state, not only at Your turn: an answer
    /// sent from the dock while it needs Daniel moves the read point over the turns before the one asking, and never over a turn still
    /// running. `seen_at_selection` stays.
    #[test]
    fn seeing_marks_the_ended_turns_seen_in_any_state() {
        use studio_core::State;
        let ask = json!({ "tool_name": "Write", "tool_input": { "file_path": format!("{ROOT}/c.rs"), "content": "c" }, "tool_use_id": "w4" });
        let prompt = line("UserPromptSubmit", 4, 400_000, json!({ "prompt": "go" }));
        let rows = [
            (
                "running its fourth turn",
                vec![prompt.clone()],
                State::Running,
            ),
            (
                "asking permission in its fourth turn",
                vec![
                    prompt.clone(),
                    line("PreToolUse", 4, 401_000, ask.clone()),
                    line("PermissionRequest", 4, 402_000, ask),
                ],
                State::NeedsYou,
            ),
        ];
        for (what, lines, state) in rows {
            let mut studio = replayed();
            for one in &lines {
                studio.apply(one);
            }
            studio.select(ID);
            assert_eq!(studio.session(ID).unwrap().state, state, "{what}");
            assert_eq!(
                studio.see_session(ID),
                Some((ID.into(), seen(3))),
                "{what}: the 3 ended turns"
            );
            let state = serde_json::to_value(studio.session(ID).unwrap()).unwrap();
            assert_eq!(
                (&state["seen"], &state["seen_at_selection"]),
                (&json!(3), &json!(0)),
                "{what}"
            );
            assert_eq!(studio.see_session(ID), None, "{what}: nothing more ended");
        }
    }

    #[test]
    fn the_seen_count_reaches_the_ui_state() {
        let mut studio = replayed();
        studio.select(ID);
        studio.see_session(ID);
        let state = serde_json::to_value(studio.session(ID).unwrap()).unwrap();
        assert_eq!(state["seen"], 3);
        // The banner reads what happened since before the selection, not after the poll saw it.
        assert_eq!(state["since_looked"]["turns"], 3);
    }
}

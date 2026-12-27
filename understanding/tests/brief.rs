//! The Brief's slots (danielrispler/plotkeeper#122): Open is computed from the core's facts and the
//! turns' summaries, Decisions from the decision history.

use crate::common::{Answer, Scripted};
use serde_json::json;
use std::sync::Mutex;
use studio_core::{Check, Decision, Session, SummaryRequest, TaskFacts, Turn, answered};
use studio_understanding::{
    CardStore, Line, LineKind, Mark, OpenKind, TurnSummary, open_items, write_design,
};

fn line(kind: LineKind, text: &str) -> Line {
    Line {
        kind,
        text: text.into(),
    }
}

/// A turn that ended, named `id`, with the files and the checks `files` and `checks` say.
fn turn(id: &str, files: bool, checks: &[(&str, &str)]) -> Turn {
    let checks: Vec<Check> = checks
        .iter()
        .map(|(suite, status)| {
            let check = json!({"suite": suite, "status": status, "retries": 0, "runs": []});
            serde_json::from_value(check).unwrap()
        })
        .collect();
    let files = files.then(|| {
        let file = json!({"root": "/r", "path": "a.rs", "from": null, "added": 1, "removed": 0});
        serde_json::from_value(json!({"files": [file]})).unwrap()
    });
    let mut turn = Turn::default();
    (turn.ended_at, turn.id) = (Some(2), Some(id.into()));
    (turn.files, turn.checks) = (files, checks);
    turn
}

/// A session with an open question, a suite that ended failed, and a second turn that changed files
/// and ran no check.
fn session() -> Session {
    let question = json!({"tool_use_id": "t1", "agent": null, "turn": 0, "answer": "open",
        "questions": [{"question": "Anchor the hunks under a ref?", "options": []}]});
    let mut session = Session::default();
    session.questions = vec![serde_json::from_value(question).unwrap()];
    session.turns = vec![
        turn("s@1", true, &[("cargo test", "failed")]),
        turn("s@2", true, &[]),
    ];
    session.identity.pr = Some(7);
    session
}

/// A store holding the canned summary of turn `s@2`, with an `open` and an `ask` line.
fn store(dir: &std::path::Path) -> CardStore {
    let mut store = CardStore::open(dir.join("cards.json")).unwrap();
    let request = SummaryRequest {
        id: "s@2".into(),
        ..SummaryRequest::default()
    };
    let summary = TurnSummary {
        summary: "Done.".into(),
        headline: Some("Done.".into()),
        lines: vec![
            line(LineKind::Why, "It was the cheaper way."),
            line(LineKind::Open, "The hunk cap is untested."),
            line(LineKind::Ask, "Should the ref be pruned?"),
        ],
        quiz: None,
        next: None,
        did: None,
        prompts: None,
    };
    store.add_summary(request, summary, Vec::new()).unwrap();
    store
}

const UNSETTLED: TaskFacts = TaskFacts {
    safe: false,
    merged: false,
    issue_closed: false,
};

fn kinds(session: &Session, task: Option<TaskFacts>, store: &CardStore) -> Vec<OpenKind> {
    open_items(session, task, store)
        .iter()
        .map(|item| item.kind)
        .collect()
}

#[test]
fn open_lists_each_unsettled_thing_and_drops_each_once_it_is_settled() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    let mut session = session();

    let items = open_items(&session, Some(UNSETTLED), &store);
    let texts: Vec<_> = items.iter().map(|i| (i.kind, i.text.as_str())).collect();
    assert_eq!(
        texts,
        [
            (OpenKind::Question, "Anchor the hunks under a ref?"),
            (OpenKind::Check, "cargo test ended failed"),
            (OpenKind::Unchecked, "Files changed, no check run since"),
            (OpenKind::Open, "The hunk cap is untested."),
            (OpenKind::Ask, "Should the ref be pruned?"),
            (OpenKind::Unpushed, "Uncommitted or unpushed work"),
            (OpenKind::Pr, "PR #7 is not merged"),
        ]
    );

    // The question is answered.
    session.questions[0].answer = studio_core::Answer::NotAnswered;
    assert!(!kinds(&session, Some(UNSETTLED), &store).contains(&OpenKind::Question));
    // The work is pushed and its PR merged.
    let landed = TaskFacts {
        safe: true,
        merged: true,
        ..UNSETTLED
    };
    let after = kinds(&session, Some(landed), &store);
    assert!(!after.contains(&OpenKind::Unpushed) && !after.contains(&OpenKind::Pr));
    // A later turn passes the suite, which also is a check run since the files changed. Its own
    // summary has no lines, so the earlier turn's open and ask lines go with it.
    session
        .turns
        .push(turn("s@3", false, &[("cargo test", "passed")]));
    assert_eq!(kinds(&session, Some(landed), &store), []);
}

/// A turn with the checks `checks` says: suite, worktree, status; a worktree but "/r" is foreign.
fn turn_in(id: &str, checks: &[(&str, &str, &str)]) -> Turn {
    let checks: Vec<Check> = checks
        .iter()
        .map(|(suite, worktree, status)| {
            let check = json!({"suite": suite, "worktree": worktree, "foreign": *worktree != "/r",
                "status": status, "retries": 0, "runs": []});
            serde_json::from_value(check).unwrap()
        })
        .collect();
    let mut turn = Turn::default();
    (turn.ended_at, turn.id, turn.checks) = (Some(2), Some(id.into()), checks);
    turn
}

fn open_checks(session: &Session) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let store = CardStore::open(dir.path().join("cards.json")).unwrap();
    let items = open_items(session, None, &store);
    let checks = items.into_iter().filter(|i| i.kind == OpenKind::Check);
    checks.map(|i| i.text).collect()
}

#[test]
fn a_failed_check_stays_open_after_the_suite_passes_in_another_worktree_and_closes_in_its_own() {
    for (failed, other, passed, line) in [
        ("/r", "/w/other", "/r", "cargo test ended failed"),
        (
            "C:/Work/Checkout",
            "D:/Work/Checkout",
            "C:/work/checkout",
            "cargo test in Checkout ended failed",
        ),
    ] {
        let mut session = Session::default();
        session.turns = vec![
            turn_in("s@1", &[("cargo test", failed, "failed")]),
            turn_in("s@2", &[("cargo test", other, "passed")]),
        ];

        assert_eq!(open_checks(&session), [line]);

        session
            .turns
            .push(turn_in("s@3", &[("cargo test", passed, "passed")]));
        assert_eq!(open_checks(&session), Vec::<String>::new(), "{failed}");
    }
}

#[test]
fn the_open_line_names_a_worktree_that_is_not_the_sessions_own() {
    let mut session = Session::default();
    session.turns = vec![turn_in("s@1", &[("cargo test", "/w/other", "failed")])];

    assert_eq!(open_checks(&session), ["cargo test in other ended failed"]);
}

#[test]
fn a_turn_still_running_drops_the_lines_of_the_one_before_and_no_task_facts_show_no_git_items() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    let mut session = session();
    session.turns.push(Turn::default());

    let shown = kinds(&session, None, &store);

    assert!(!shown.contains(&OpenKind::Open) && !shown.contains(&OpenKind::Ask));
    assert!(!shown.contains(&OpenKind::Unpushed) && !shown.contains(&OpenKind::Pr));
}

#[test]
fn decisions_list_each_answered_question_with_daniels_reply_in_order() {
    let decision = |call: &str, tool: &str, input, answer| -> Decision {
        serde_json::from_value(
            json!({"call": call, "agent": null, "tool": tool, "input": input,
            "answer": answer, "at": 1, "source": "card"}),
        )
        .unwrap()
    };
    let decisions = [
        decision(
            "t1",
            "AskUserQuestion",
            json!({"questions": [{"question": "Which store?"}, {"question": "Prune when?"}]}),
            json!({"Which store?": "Refs", "Prune when?": "At merge"}),
        ),
        decision("t2", "Bash", json!({}), json!("allow")),
        decision(
            "t3",
            "AskUserQuestion",
            json!({"questions": [{"question": "Cap?"}]}),
            json!({"Cap?": "40 lines"}),
        ),
    ];

    let shown: Vec<_> = answered(&decisions)
        .into_iter()
        .map(|a| (a.question, a.reply))
        .collect();

    let pairs = [
        ("Which store?", "Refs"),
        ("Prune when?", "At merge"),
        ("Cap?", "40 lines"),
    ];
    let pairs: Vec<_> = pairs.map(|(q, r)| (q.to_string(), r.to_string())).into();
    assert_eq!(shown, pairs);
}

/// A store with the summary of turn `s@2`, whose `why` line is a source.
fn design_store(dir: &std::path::Path) -> Mutex<CardStore> {
    Mutex::new(store(dir))
}

fn design_of(store: &Mutex<CardStore>) -> Vec<(String, String)> {
    let design = store.lock().unwrap().session_cards("sess").design;
    design.into_iter().map(|l| (l.text, l.cite)).collect()
}

#[test]
fn design_keeps_cited_lines_and_drops_the_uncited_the_unknown_and_a_sixth() {
    let dir = tempfile::tempdir().unwrap();
    let store = design_store(dir.path());
    let line = |text: &str, cite: Option<&str>| json!({"text": text, "cite": cite});
    let reply = json!({"design": [
        line("One, because a.", Some("s@2")),
        line("Two, with no citation.", None),
        line("Three, citing a turn not in the session.", Some("s@99")),
        line("Four, because d.", Some("s@1")),
        line("Five, because e.", Some("s@2")),
        line("Six, because f.", Some("s@1")),
        line("Seven, because g.", Some("s@1")),
        line("Eight, because h.", Some("s@2")),
    ]});
    let writer = Scripted {
        design: Answer::ok(reply.to_string()),
        ..Scripted::bare()
    };
    let turns = vec!["s@1".to_string(), "s@2".to_string()];
    let mut logged = Vec::new();

    let changed = write_design(&store, &writer, "sess", &turns, Mark::default(), |l| {
        logged.push(l);
    });

    let texts: Vec<_> = design_of(&store).into_iter().map(|(t, _)| t).collect();
    assert!(changed);
    assert_eq!(
        texts,
        [
            "One, because a.",
            "Four, because d.",
            "Five, because e.",
            "Six, because f.",
            "Seven, because g."
        ]
    );
    assert_eq!(logged, ["3 design lines of sess dropped"]);
}

#[test]
fn design_is_written_again_only_when_its_sources_changed_and_not_without_any() {
    let dir = tempfile::tempdir().unwrap();
    let store = design_store(dir.path());
    let reply = json!({"design": [{"text": "One, because a.", "cite": "s@2"}]});
    let writer = Scripted {
        design: Answer::ok(reply.to_string()),
        ..Scripted::bare()
    };
    let turns = vec!["s@2".to_string()];

    assert!(write_design(
        &store,
        &writer,
        "sess",
        &turns,
        Mark::default(),
        drop
    ));
    assert!(!write_design(
        &store,
        &writer,
        "sess",
        &turns,
        Mark::default(),
        drop
    ));
    assert_eq!(writer.calls("design"), 1);

    // A session whose turns have no summary and which has no card has no Design so far.
    let none = Scripted {
        design: Answer::ok(reply.to_string()),
        ..Scripted::bare()
    };
    assert!(!write_design(
        &store,
        &none,
        "other",
        &["s@7".to_string()],
        Mark::default(),
        drop
    ));
    assert_eq!(none.calls("design"), 0);
    assert!(
        store
            .lock()
            .unwrap()
            .session_cards("other")
            .design
            .is_empty()
    );
}

#[test]
fn a_running_check_is_not_ended_so_it_neither_closes_nor_opens_a_failed_one() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    let mut session = session();
    session
        .turns
        .push(turn("s@3", false, &[("cargo test", "running")]));

    let items = open_items(&session, None, &store);
    let texts: Vec<&str> = items.iter().map(|i| i.text.as_str()).collect();
    assert!(texts.contains(&"cargo test ended failed"));
}

#[test]
fn a_turn_whose_only_check_is_still_running_leaves_the_files_unchecked() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    let mut session = session();
    session
        .turns
        .push(turn("s@3", false, &[("cargo test", "running")]));

    assert!(kinds(&session, Some(UNSETTLED), &store).contains(&OpenKind::Unchecked));

    session.turns[2] = turn("s@3", false, &[("cargo test", "passed")]);
    assert!(!kinds(&session, Some(UNSETTLED), &store).contains(&OpenKind::Unchecked));
}

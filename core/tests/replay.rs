//! Seam 1 (danielrispler/Falinks#328, Testing Decisions): replay JSON Lines fixtures of hook events through the core and
//! check what the pane would show. The fixtures follow the real v0 payload sequences
//! (https://github.com/danielrispler/Falinks/issues/321#issuecomment-6492980442, "Hook payloads").

use crate::common::replay;
use studio_core::{Step, Studio};

fn step(tool: &str, detail: Option<&str>) -> Option<Step> {
    Some(Step {
        tool: tool.into(),
        detail: detail.map(Into::into),
        command: None,
    })
}

/// The session of `failing-bash.jsonl`, `permission-write.jsonl` and others.
const PROBE: &str = "7f3c2a9e-4b1d-4c8e-9a2f-1d6b5e8c0a31";

#[test]
fn a_permission_prompt_keeps_the_step_it_asks_about() {
    let log = include_str!("fixtures/permission-write.jsonl");
    for (cwd, raw_file) in [
        (
            "/Users/danielrispler/work/Falinks",
            "/Users/danielrispler/work/Falinks/probe.txt",
        ),
        (r"c:\Repo", r"C:\REPO\probe.txt"),
    ] {
        let studio = Studio::replayed(log.lines().map(|line| {
            let mut event: serde_json::Value = serde_json::from_str(line).unwrap();
            event["cwd"] = cwd.into();
            if event["tool_input"]["file_path"].is_string() {
                event["tool_input"]["file_path"] = raw_file.into();
            }
            event.to_string()
        }));
        let probe = studio.session(PROBE).expect("the session");
        assert_eq!(probe.agent.last_step, step("Write", Some("probe.txt")));
    }
}

/// Before danielrispler/Falinks#371 the pane followed the session prompted last (danielrispler/Falinks#328, user story 33). Now only Daniel's
/// click changes it (danielrispler/Falinks#369, decision 20).
#[test]
fn the_selection_holds_when_another_session_is_prompted() {
    let log = include_str!("fixtures/two-sessions.jsonl");
    let lines: Vec<&str> = log.lines().collect();
    let first = "c41d8e27-6a3f-4b90-8e15-2f7a9b0c3d64";
    let mut studio = replay(&lines[..3].join("\n"));
    studio.select(first);

    for line in &lines[3..] {
        studio.replay(line);
    }

    let selected = studio.selected().expect("a selected session");
    assert_eq!(selected.agent.id, first);
    assert_eq!(selected.agent.last_step, step("Edit", Some("src/lib.rs")));
    let other = studio
        .session("9e0b5f13-d72a-4c6e-b8f4-61a3c2d9e807")
        .expect("the session prompted last");
    assert_eq!(
        other.cwd,
        "/Users/danielrispler/work/Falinks/.claude/worktrees/issue-322-terminals"
    );
    assert_eq!(
        other.agent.last_step,
        step("Grep", Some("STUDIO_TERMINAL_ID"))
    );
}

#[test]
fn questions_and_plan_approvals_inside_a_wait_leave_the_steps_in_order() {
    let log = include_str!("fixtures/ask-then-plan.jsonl");
    let lines: Vec<&str> = log.lines().collect();
    let at_question = replay(&lines[..5].join("\n"));
    let at_end = replay(log);

    let asker = "2d8a6f41-c95e-4b37-a1d0-7e3f8b2c6a95";
    let asked = at_question.session(asker).expect("the session");
    assert_eq!(
        asked.agent.last_step,
        step(
            "AskUserQuestion",
            Some("Which README section should I fix?")
        )
    );
    let done = at_end.session(asker).expect("the session");
    assert_eq!(done.agent.last_step, step("Edit", Some("README.md")));
}

#[test]
fn lines_that_are_not_hook_events_are_skipped() {
    let mut log = String::from("not json\n{\"hook_event_name\":\"Stop\"}\n\n");
    log += include_str!("fixtures/failing-bash.jsonl");
    log += "{\"session_id\":\"7f3c2a9e-4b1d-4c8e-9a2f-1d6b5e8c0a31\",\"hook_event_name\":\"PreToolUse\",\"tool_na";

    let studio = replay(&log);

    let probe = studio.session(PROBE).expect("the session");
    assert_eq!(
        probe.agent.last_step,
        Some(Step {
            command: Some("ls does-not-exist".into()),
            ..step("Bash", Some("List a path that does not exist")).unwrap()
        })
    );
}

/// The two recorded logs (danielrispler/Falinks#370), scrubbed of their content: the checkpoint day's events, and the
/// scripted session that spawns a worker and a helper (`record-subagent-run.sh`). Each line names a
/// session, and the core holds every session named.
#[test]
fn the_recorded_logs_replay_through_the_core() {
    for log in [
        include_str!("fixtures/checkpoint-day.jsonl"),
        include_str!("fixtures/subagent-run.jsonl"),
    ] {
        let studio = replay(log);

        assert_ne!(log, "");
        for line in log.lines() {
            let event: serde_json::Value = serde_json::from_str(line).expect("a JSON line");
            let id = event["session_id"]
                .as_str()
                .expect("an event names its session");
            assert!(studio.session(id).is_some(), "session {id} was dropped");
        }
    }
}

/// Only four fields of a tool response are read, and lazily (danielrispler/Falinks#410, decision 20). A response that is
/// not a JSON object yields none of them and still counts as an event.
#[test]
fn a_tool_response_that_is_a_string_still_updates_its_session() {
    let line = r#"{"session_id":"s1","cwd":"/work","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"ls"},"tool_use_id":"t1","tool_response":"plain text","studio_received_ms":1}"#;

    let studio = replay(line);

    let session = studio.session("s1").expect("the session");
    assert_eq!(session.cwd, "/work");
}

/// A launch takes the worktree roots the last one found (danielrispler/plotkeeper#132), so a folder
/// it knows asks `git` nothing, and the replay comes out the same.
#[test]
fn known_roots_need_no_lookup_and_replay_the_same() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let log = include_str!("fixtures/two-sessions.jsonl");
    let counted = |asked: &Arc<AtomicUsize>| {
        let asked = asked.clone();
        move |_: &str| {
            asked.fetch_add(1, Ordering::Relaxed);
            Some("/root".to_owned())
        }
    };
    let first_asked = Arc::new(AtomicUsize::new(0));
    let mut first = Studio::with_roots(counted(&first_asked));
    log.lines().for_each(|line| first.replay(line));
    let asked = Arc::new(AtomicUsize::new(0));
    let mut second = Studio::with_roots(counted(&asked));

    second.know_roots(first.known_roots());
    log.lines().for_each(|line| second.replay(line));

    assert!(first_asked.load(Ordering::Relaxed) > 0);
    assert_eq!(asked.load(Ordering::Relaxed), 0);
    assert_eq!(second.sessions(), first.sessions());

    second.know_roots([(r"c:\Repo\src".into(), r"\\?\C:\Repo".into())].into());
    second.replay(&crate::common::base("win", "SessionStart", "C:/Repo/src", 1).to_string());
    assert_eq!(second.session("win").unwrap().project, "C:/Repo");
    assert_eq!(asked.load(Ordering::Relaxed), 0);
}

//! Seam 1 (danielrispler/Falinks#369, Testing Decisions) for the subagent tree (danielrispler/Falinks#372): replay hook events through the core
//! and check each session's subagents: who spawned them, worker or helper, their status and result,
//! and the waits they raise on their session.

use serde_json::json;
use std::collections::BTreeMap;
use studio_core::{
    Asker, Base, Change, Fingerprint, Kind, Output, Parent, Purpose, State, Status, Step, Studio,
    Subagent,
};

use crate::common::{self, replay};
use Kind::{Helper, Worker};
use State::{NeedsYou, Running, YourTurn};

/// The checkpoint day of danielrispler/Falinks#347, scrubbed (danielrispler/Falinks#370).
const DAY: &str = include_str!("fixtures/checkpoint-day.jsonl");

#[test]
fn the_days_subagents_are_5_workers_and_7_helpers_and_no_unattached_agent() {
    let studio = replay(DAY);

    let mut tree: Vec<(&str, &str, Kind, Parent)> = studio
        .sessions()
        .into_iter()
        .flat_map(|s| s.agents.iter().map(|a| (&s.agent.id[..8], a)))
        .map(|(session, a)| (session, &a.agent.id[..5], a.kind, a.parent.clone()))
        .collect();
    tree.sort();

    // By decision 6: 4 workers by their worktree, and the research helper of `2afc85f5` by its Write.
    // `a4376` has one Bash step and no known spawn, in the worktree of worker `a96cd`: an internal fork
    // of it (danielrispler/plotkeeper#37), so it gets no row.
    let session = || Parent::Session;
    assert_eq!(
        tree,
        [
            ("2afc85f5", "a5824", Helper, session()),
            ("2afc85f5", "aaf57", Worker, session()),
            ("596c28a1", "a66b1", Helper, session()),
            ("596c28a1", "a6838", Helper, session()),
            // `0222b62d`'s, whose `/clear` continued `5bb84a4a`'s row (danielrispler/Falinks#474).
            ("5bb84a4a", "a5532", Helper, session()),
            ("5bb84a4a", "ac32f", Helper, session()),
            ("5d7f69ab", "a1191", Worker, session()),
            ("5d7f69ab", "a2526", Worker, session()),
            ("5d7f69ab", "a3c3f", Helper, session()),
            ("5d7f69ab", "a96cd", Worker, session()),
            ("5d7f69ab", "ac088", Worker, session()),
            ("5d7f69ab", "aed99", Helper, session()),
        ]
    );
}

/// The scripted session of `record-subagent-run.sh` (danielrispler/Falinks#370): a worktree worker writes and commits a
/// file, and a helper is stopped mid-step.
const RUN: &str = include_str!("fixtures/subagent-run.jsonl");
const RUN_SESSION: &str = "40e8e6ef-9b2f-4467-9b55-87c2d053b616";
const RUN_WORKER: &str = "add0c7bbaced40ed0";
const RUN_HELPER: &str = "a551b1ece0a4430ce";

/// A subagent of the session, by id.
fn agent<'a>(studio: &'a Studio, session: &str, id: &str) -> &'a Subagent {
    let session = studio.session(session).expect("the session");
    session
        .agents
        .iter()
        .find(|a| a.agent.id == id)
        .expect("the agent")
}

#[test]
fn the_runs_worker_completes_with_its_last_message_and_its_killed_helper_stays_visible() {
    let mut studio = replay(RUN);

    let worker = agent(&studio, RUN_SESSION, RUN_WORKER);
    assert_eq!(
        (worker.kind, &worker.parent, worker.name.as_str()),
        (Worker, &Parent::Session, "Add hello file")
    );
    // It ends at its `SubagentStop` (line 18), with that event's last message, scrubbed to `…`; its
    // wake-up (line 22) says `completed`.
    assert_eq!(
        (
            worker.status.to_string().as_str(),
            worker.ended_at,
            worker.result.as_deref()
        ),
        ("completed", Some(1_793_471_826_289), Some("…"))
    );
    let helper = agent(&studio, RUN_SESSION, RUN_HELPER);
    assert_eq!(
        (
            helper.kind,
            helper.agent_type.as_deref(),
            helper.name.as_str()
        ),
        (Helper, Some("general-purpose"), "Wait and report")
    );
    // Only its wake-up (line 25) tells it was killed; it has no `SubagentStop` and no result.
    assert_eq!(
        (
            helper.status.to_string().as_str(),
            helper.ended_at,
            helper.result.as_deref()
        ),
        ("killed", Some(1_793_471_842_241), None)
    );
    assert_eq!(helper.agent.started_at, 1_793_471_818_599);
    // The pane draws it as failed from the core's flag, not from its status.
    assert!(helper.failed());
    assert!(
        !helper.faded(),
        "a killed helper stays on its parent's line"
    );

    studio.open(RUN_HELPER);

    assert!(agent(&studio, RUN_SESSION, RUN_HELPER).faded());
}

/// danielrispler/Falinks#434, decision 39: opening a running subagent's line records nothing, so a helper opened while it
/// ran and then killed stays on its parent's line as failed.
#[test]
fn a_helper_opened_while_running_and_then_killed_stays_visible_and_failed() {
    let lines: Vec<&str> = RUN.lines().collect();
    // Up to the wake-up that reports the helper killed (line 25).
    let mut studio = replay(&lines[..24].join("\n"));
    assert!(
        !studio.open(RUN_HELPER),
        "a running line's opening counts for nothing"
    );

    for line in &lines[24..] {
        studio.replay(line);
    }

    let helper = agent(&studio, RUN_SESSION, RUN_HELPER);
    assert!(helper.failed() && !helper.opened && !helper.faded());
    assert!(studio.open(RUN_HELPER), "a failed line's opening counts");
}

#[test]
fn a_helper_or_worker_that_succeeds_fades() {
    let studio = replay(DAY);

    // The review helper handed back (line 530); the session's next `Stop` (line 534) no longer lists
    // it among its running tasks.
    let review = agent(
        &studio,
        "5d7f69ab-91ca-427e-9d9c-9180c2c0c74b",
        "aed99c8576ffec532",
    );
    assert_eq!(
        (
            review.status.to_string().as_str(),
            review.ended_at,
            review.faded()
        ),
        ("completed", Some(1_793_376_171_071), true)
    );
    let worker = agent(
        &studio,
        "5d7f69ab-91ca-427e-9d9c-9180c2c0c74b",
        "a1191df87fb730aa0",
    );
    assert_eq!(
        (worker.status.to_string().as_str(), worker.faded()),
        ("completed", true),
        "a finished worker folds into its parent's line too (danielrispler/Falinks#535)"
    );
}

#[test]
fn a_worker_its_parent_continues_runs_again_until_its_next_wake_up() {
    let lines: Vec<&str> = DAY.lines().collect();
    let status = |upto: usize| {
        let studio = replay(&lines[..upto].join("\n"));
        let worker = agent(
            &studio,
            "5d7f69ab-91ca-427e-9d9c-9180c2c0c74b",
            "a1191df87fb730aa0",
        );
        (worker.status.to_string(), worker.ended_at)
    };

    // Its first wake-up (line 378), then the parent's `SendMessage` (line 442) and its next steps.
    assert_eq!(status(378), ("completed".into(), Some(1_793_364_970_106)));
    assert_eq!(status(471), ("running".into(), None));
    assert_eq!(status(482), ("completed".into(), Some(1_793_375_994_142)));
}

/// Hand-written: the session spawns a worktree worker and a review helper; the worker spawns an
/// `Explore` helper, whose test command waits on Daniel's permission across the session's `Stop`;
/// the review helper then edits a file.
const TREE: &str = include_str!("fixtures/subagent-tree.jsonl");
const TREE_SESSION: &str = "e3b1c7a2-5d84-4f19-9a6e-2c8d0f4b7e15";
const TREE_WORKER: &str = "a7e2c4f6b8d0a1c3e";
const TREE_REVIEW: &str = "a3f8b2d6c1e9a7f40";
const TREE_EXPLORE: &str = "a5d9f1b3c7e2a4b6d";

/// The studio after the first `upto` lines of `TREE`.
fn tree_upto(upto: usize) -> Studio {
    let lines: Vec<&str> = TREE.lines().collect();
    replay(&lines[..upto].join("\n"))
}

#[test]
fn a_subagent_of_a_subagent_sits_under_it() {
    let studio = replay(TREE);

    let session = studio.session(TREE_SESSION).expect("the session");
    let tree: Vec<(&str, &Parent, Option<&str>, &Status)> = session
        .agents
        .iter()
        .map(|a| {
            (
                a.agent.id.as_str(),
                &a.parent,
                a.agent_type.as_deref(),
                &a.status,
            )
        })
        .collect();
    let worker = Parent::Agent(TREE_WORKER.into());
    assert_eq!(
        tree,
        [
            (
                TREE_WORKER,
                &Parent::Session,
                Some("general-purpose"),
                &Status::Running
            ),
            (
                TREE_REVIEW,
                &Parent::Session,
                Some("general-purpose"),
                &Status::Running
            ),
            (TREE_EXPLORE, &worker, Some("Explore"), &Status::Completed),
        ]
    );
    let explore = agent(&studio, TREE_SESSION, TREE_EXPLORE);
    assert_eq!(
        explore.result.as_deref(),
        Some("The session tests are in core/tests/sessions.rs, and they pass.")
    );
}

#[test]
fn a_helper_that_edits_a_file_is_a_worker_from_that_step() {
    let kind = |upto| agent(&tree_upto(upto), TREE_SESSION, TREE_REVIEW).kind;

    // Its Read (lines 16 and 17), then its Edit's start (line 18) and result (line 19).
    assert_eq!([kind(17), kind(18), kind(19)], [Helper, Helper, Worker]);
}

#[test]
fn a_helper_whose_command_changed_its_worktree_is_a_worker_from_that_step() {
    let mut studio = tree_upto(17);
    let command = json!({
        "session_id": TREE_SESSION,
        "hook_event_name": "PostToolUse",
        "agent_id": TREE_REVIEW,
        "agent_type": "general-purpose",
        "cwd": "/Users/danielrispler/work/Falinks",
        "tool_name": "Bash",
        "tool_input": {"command": "cargo fmt", "description": "Format the code"},
        "tool_response": {"interrupted": false, "stderr": "", "stdout": ""},
        "tool_use_id": "toolu_01TreeHelperFormat000000007",
        "studio_received_ms": 1_793_480_193_500_u64,
    })
    .to_string();

    // The shell's fingerprint after the step: nothing changed, then a file changed.
    studio.apply_with_changes(&command, BTreeMap::new());
    assert_eq!(agent(&studio, TREE_SESSION, TREE_REVIEW).kind, Helper);
    let change = Change {
        base: Base::default(),
        diff: "+fn element<'a>\n".into(),
        head: None,
    };
    studio.apply_with_changes(&command, BTreeMap::from([(TREE_REVIEW.into(), change)]));
    assert_eq!(agent(&studio, TREE_SESSION, TREE_REVIEW).kind, Worker);
}

#[test]
fn a_childs_permission_request_makes_its_session_need_you_until_its_step_resolves() {
    let states: Vec<(State, Option<Asker>)> = (1..=TREE.lines().count())
        .map(|upto| {
            let studio = tree_upto(upto);
            let session = studio.session(TREE_SESSION).expect("the session");
            (session.state, session.asker.clone())
        })
        .collect();

    let explore = Some(Asker {
        agent: Some(TREE_EXPLORE.into()),
        since: 1_793_480_012_050,
        on: studio_core::WaitingOn::Permission,
    });
    let mut expected = vec![(YourTurn, None)];
    expected.extend(vec![(Running, None); 11]);
    // The Explore helper's PermissionRequest, then the session's `Stop`, which leaves the child's
    // wait in place.
    expected.extend([(NeedsYou, explore.clone()), (NeedsYou, explore)]);
    // Its command's result clears it.
    expected.extend(vec![(YourTurn, None); 6]);
    assert_eq!(states, expected);

    // One notice, on the session's line, naming the grandchild who asks (danielrispler/Falinks#369, decision 22). The
    // `Stop` while it waits gives no second one.
    let mut studio = Studio::default();
    let notices = TREE.lines().flat_map(|line| studio.apply(line));
    let notices: Vec<Output> = notices
        .filter(|o| matches!(o, Output::NeedsYou { .. }))
        .collect();
    assert_eq!(
        notices,
        [Output::NeedsYou {
            session_id: TREE_SESSION.into(),
            agent: Some(TREE_EXPLORE.into()),
        }]
    );
}

#[test]
fn a_child_that_ends_while_it_waits_clears_its_wait() {
    let lines: Vec<&str> = TREE.lines().collect();
    // The Explore helper asks (line 13) and ends (line 20) with no result for its command.
    let log = [&lines[..13], &lines[19..]].concat().join("\n");

    let studio = replay(&log);

    let session = studio.session(TREE_SESSION).expect("the session");
    assert_eq!((session.state, &session.asker), (Running, &None));
}

#[test]
fn a_childs_steps_are_its_own_not_its_sessions() {
    let lines: Vec<&str> = RUN.lines().collect();
    // Up to the worker's Write (line 11), after the session's own ToolSearch (lines 9 and 10).
    let studio = replay(&lines[..11].join("\n"));

    let session = studio.session(RUN_SESSION).expect("the session");
    let own = Step {
        tool: "ToolSearch".into(),
        detail: Some("…".into()),
        command: None,
    };
    assert_eq!(session.agent.last_step.as_ref(), Some(&own));
    assert_eq!(
        session.cwd,
        "/private/var/folders/fx/plr3nrp54xbfybl8_00tqm5r0000gn/T/tmp.61uRkuHpH8"
    );
    let write = Step {
        tool: "Write".into(),
        detail: Some("hello.txt".into()),
        command: None,
    };
    assert_eq!(
        agent(&studio, RUN_SESSION, RUN_WORKER).agent.last_step,
        Some(write)
    );
}

/// Decision 18 of danielrispler/Falinks#410: a session's live keys last until its `SessionEnd`, and come back when it
/// starts again.
#[test]
fn a_session_and_its_subagents_are_live_until_it_ends_and_again_once_it_resumes() {
    let lines: Vec<&str> = include_str!("fixtures/subagent-run.jsonl")
        .lines()
        .collect();
    let (last, before) = lines.split_last().unwrap();
    let session = "40e8e6ef-9b2f-4467-9b55-87c2d053b616";
    let mut studio = Studio::replayed(before);
    let mut expected: Vec<String> = studio
        .session(session)
        .unwrap()
        .agents
        .iter()
        .map(|a| a.agent.id.clone())
        .collect();
    assert_eq!(expected.len(), 2);
    expected.push(session.into());
    expected.sort();
    let mut live: Vec<String> = studio.live_keys().into_iter().collect();
    live.sort();
    assert_eq!(live, expected);

    studio.replay(last);
    assert!(studio.live_keys().is_empty());

    studio.replay(&lines[0].replace("\"source\":\"startup\"", "\"source\":\"resume\""));
    assert!(studio.live_keys().contains(session));
}

#[test]
fn the_selection_names_the_opened_subagent_until_a_session_is_selected() {
    let mut studio = replay(RUN);
    assert!(studio.selection().is_none());

    studio.select(RUN_SESSION);
    studio.open(RUN_WORKER);
    let selection = studio.selection().expect("a selection");
    assert_eq!(
        (selection.session.agent.id.as_str(), selection.agent),
        (RUN_SESSION, Some(RUN_WORKER))
    );
    assert_eq!(
        serde_json::to_value(&selection).unwrap()["agent"],
        json!(RUN_WORKER)
    );

    studio.select(RUN_SESSION);
    assert_eq!(studio.selection().expect("a selection").agent, None);
}

/// Session `s1`'s event `name` at `at`, in prompt `prompt`'s turn, with `fields` added.
fn ev(name: &str, at: u64, prompt: &str, fields: serde_json::Value) -> String {
    let mut event = json!({
        "session_id": "s1",
        "hook_event_name": name,
        "cwd": "/w",
        "prompt_id": prompt,
        "studio_received_ms": at,
    });
    let fields = fields.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(fields);
    event.to_string()
}

/// The `PreToolUse` of a spawn by `caller`, `None` for the session's own agent.
fn spawn(at: u64, call: &str, caller: Option<&str>) -> String {
    let mut fields = json!({"tool_name": "Agent", "tool_use_id": call, "tool_input": {}});
    if let Some(caller) = caller {
        fields["agent_id"] = caller.into();
    }
    ev("PreToolUse", at, "p1", fields)
}

/// A step of subagent `agent` in `cwd`: a Bash `PreToolUse`.
fn step(at: u64, agent: &str, cwd: &str) -> String {
    let fields = json!({"agent_id": agent, "cwd": cwd, "tool_name": "Bash",
        "tool_use_id": format!("{agent}-{at}"), "tool_input": {"command": "sleep 60"}});
    ev("PreToolUse", at, "p1", fields)
}

/// A background spawn's response by `caller`, which names its child at once.
fn launched(
    at: u64,
    call: &str,
    caller: Option<&str>,
    child: &str,
    input: serde_json::Value,
) -> String {
    let mut fields = json!({"tool_name": "Agent", "tool_use_id": call, "tool_input": input,
        "tool_response": {"agentId": child, "status": "async_launched"}});
    if let Some(caller) = caller {
        fields["agent_id"] = caller.into();
    }
    ev("PostToolUse", at, "p1", fields)
}

/// Subagent `id` of `s1`: its status and when it ended.
fn status(studio: &Studio, id: &str) -> (String, Option<u64>) {
    let agent = agent(studio, "s1", id);
    (agent.status.to_string(), agent.ended_at)
}

#[test]
fn a_foreground_subagent_whose_spawn_is_interrupted_ends_as_interrupted() {
    let mut studio = Studio::default();
    studio.apply(&ev(
        "UserPromptSubmit",
        1,
        "p1",
        json!({"prompt": "Review it"}),
    ));
    studio.apply(&spawn(2, "t1", None));
    studio.apply(&step(3, "c1", "/w"));

    let failure = json!({"tool_name": "Agent", "tool_use_id": "t1", "tool_input": {},
        "error": "Interrupted by user", "is_interrupt": true});
    studio.apply(&ev("PostToolUseFailure", 4, "p1", failure));

    assert_eq!(status(&studio, "c1"), ("interrupted".into(), Some(4)));
}

#[test]
fn a_turn_that_ends_without_its_stop_ends_its_foreground_subagents_not_its_background_ones() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 1, "p1", json!({"prompt": "Do it"})));
    studio.apply(&spawn(2, "t1", None));
    studio.apply(&launched(3, "t1", None, "w1", json!({})));
    studio.apply(&step(4, "w1", "/w"));
    studio.apply(&spawn(5, "t2", None));
    studio.apply(&step(6, "c1", "/w"));

    // Esc, then the next prompt under a new prompt id.
    studio.apply(&ev(
        "UserPromptSubmit",
        10,
        "p2",
        json!({"prompt": "Stop that"}),
    ));

    assert_eq!(status(&studio, "c1"), ("interrupted".into(), Some(10)));
    assert_eq!(status(&studio, "w1"), ("running".into(), None));
}

#[test]
fn a_turn_the_shells_interrupted_line_ends_ends_its_foreground_subagents_only() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 1, "p1", json!({"prompt": "Do it"})));
    studio.apply(&spawn(2, "t1", None));
    studio.apply(&launched(3, "t1", None, "w1", json!({})));
    studio.apply(&step(4, "w1", "/w"));
    studio.apply(&spawn(5, "t2", None));
    studio.apply(&step(6, "c1", "/w"));

    // Esc; the line that says so ends the turn.
    studio.apply(&ev("StudioInterrupted", 10, "p1", json!({})));

    assert_eq!(status(&studio, "c1"), ("interrupted".into(), Some(10)));
    assert_eq!(status(&studio, "w1"), ("running".into(), None));
}

#[test]
fn a_sessions_subagents_end_at_its_session_end() {
    // An unknown id with one Bash step in no subagent's worktree stays unattached; the session ends at
    // line 816.
    let stray = json!({"agent_id": "astray", "cwd": "/Users/danielrispler/work/Falinks",
        "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_use_id": "stray-1",
        "tool_input": {"command": "sleep 60"}, "studio_received_ms": 1793385974000_u64,
        "session_id": "5d7f69ab-91ca-427e-9d9c-9180c2c0c74b"})
    .to_string();
    let mut lines: Vec<&str> = DAY.lines().collect();
    lines.insert(815, &stray);
    let studio = Studio::replayed(lines);
    let session = studio
        .sessions()
        .into_iter()
        .find(|s| s.agent.id.starts_with("5d7f69ab"))
        .unwrap();
    let orphan = session.agents.iter().find(|a| a.agent.id == "astray");
    assert_eq!(orphan.unwrap().parent, Parent::Unattached);
    assert!(orphan.unwrap().ended_at.is_some());
    assert!(session.agents.iter().all(|a| a.ended_at.is_some()));
}

#[test]
fn a_killed_subagents_running_descendants_end_with_it() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 1, "p1", json!({"prompt": "Do it"})));
    studio.apply(&launched(2, "t1", None, "w1", json!({})));
    studio.apply(&step(3, "w1", "/w"));
    studio.apply(&launched(4, "t2", Some("w1"), "c1", json!({})));
    studio.apply(&step(5, "c1", "/w"));
    // A foreground child of the child, which no spawn response has named yet.
    studio.apply(&spawn(6, "t3", Some("c1")));
    studio.apply(&step(7, "g1", "/w"));
    studio.apply(&ev(
        "Stop",
        8,
        "p1",
        json!({"background_tasks": [{"id": "w1"}]}),
    ));

    let killed = common::task_notification("w1", "killed");
    studio.apply(&ev(
        "UserPromptSubmit",
        9,
        "p2",
        json!({ "prompt": killed }),
    ));

    assert_eq!(status(&studio, "c1"), ("killed".into(), Some(9)));
    assert_eq!(status(&studio, "g1"), ("killed".into(), Some(9)));
}

#[test]
fn a_killed_worker_that_its_sessions_stop_ended_first_still_gets_its_end_look() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 1, "p1", json!({"prompt": "Do it"})));
    let worktree = json!({"isolation": "worktree"});
    studio.apply(&launched(2, "t1", None, "w1", worktree));
    studio.apply(&step(3, "w1", "/w/.claude/worktrees/w1"));

    // The `Stop` no longer lists it, and its "killed" wake-up comes later.
    let stop = ev("Stop", 8, "p1", json!({"background_tasks": []}));
    let looks = studio.fingerprint_folders(&stop);

    let end = Fingerprint {
        key: "w1".into(),
        folder: "/w/.claude/worktrees/w1".into(),
        purpose: Purpose::Card,
        began: Some(2),
    };
    assert!(looks.contains(&end), "{looks:?}");
}

/// danielrispler/plotkeeper#204: a worktree made after the turn or worker began is its own creation, so
/// each look says when its turn or worker began.
#[test]
fn a_workers_end_look_and_a_new_turns_base_look_say_when_theirs_began() {
    let mut studio = Studio::default();
    studio.apply(&ev(
        "UserPromptSubmit",
        1000,
        "p1",
        json!({"prompt": "Do it"}),
    ));
    let worktree = json!({"isolation": "worktree"});
    studio.apply(&launched(2000, "t1", None, "w1", worktree));
    studio.apply(&step(3000, "w1", "/w/.claude/worktrees/w1"));
    studio.apply(&ev(
        "Stop",
        4000,
        "p1",
        json!({"background_tasks": [{"id": "w1"}]}),
    ));

    let end = ev(
        "SubagentStop",
        5000,
        "p1",
        json!({"agent_id": "w1", "agent_type": "general-purpose"}),
    );
    let looks = studio.fingerprint_folders(&end);
    let worker = looks
        .iter()
        .find(|l| l.key == "w1" && l.purpose == Purpose::Card);
    assert_eq!(worker.map(|l| l.began), Some(Some(2000)), "{looks:?}");

    // The previous turn began at 1000; the new one at its prompt.
    let next = ev("UserPromptSubmit", 6000, "p2", json!({"prompt": "More"}));
    let looks = studio.fingerprint_folders(&next);
    let base = looks
        .iter()
        .find(|l| l.key == "s1" && l.purpose == Purpose::Base);
    assert_eq!(base.map(|l| l.began), Some(Some(6000)), "{looks:?}");
}

/// What the rail reads off the wire of one subagent.
#[derive(Debug, PartialEq, serde::Deserialize)]
struct Wire {
    id: String,
    name: String,
    asked: Option<String>,
    result: Option<String>,
    agent_type: Option<String>,
    started_at: u64,
    ended_at: Option<u64>,
    kind: String,
    status: String,
    failed: bool,
    faded: bool,
}

/// The wire of the subagents of `session`, as the shell sends them to the rail.
fn wire(studio: &Studio, session: &str) -> Vec<Wire> {
    let json = serde_json::to_value(studio.session(session).unwrap()).unwrap();
    serde_json::from_value(json["agents"].clone()).unwrap()
}

/// danielrispler/Falinks#535: the rail's history of a session's subagents reads each one off the wire, faded or not: its
/// purpose (its name and its prompt's first line), its result, type, times and kind. The summary
/// call reads its whole prompt and last message. A killed subagent keeps its status and stays
/// failed, and fades once opened.
#[test]
fn the_wire_keeps_every_subagents_history_status_failed_and_faded() {
    let mut studio = Studio::default();
    let input = json!({"description": "Review the diff", "subagent_type": "code-reviewer",
        "prompt": "\n  Review the parser change.\nLook for off-by-ones."});
    studio.apply(&launched(1, "t1", None, "c1", input.clone()));
    studio.apply(&launched(
        2,
        "t2",
        None,
        "c2",
        json!({"description": "Implement #9"}),
    ));
    let message = "Done.\nThe parser change is fine.";
    let stop = json!({"agent_id": "c1", "last_assistant_message": message});
    studio.apply(&ev("SubagentStop", 60_002, "p1", stop));

    let c1 = agent(&studio, "s1", "c1");
    assert_eq!(
        (c1.prompt.as_str(), c1.message.as_str()),
        (input["prompt"].as_str().unwrap(), message)
    );
    assert_eq!(
        wire(&studio, "s1"),
        [
            Wire {
                id: "c1".into(),
                name: "Review the diff".into(),
                asked: Some("Review the parser change.".into()),
                result: Some("Done.".into()),
                agent_type: Some("code-reviewer".into()),
                started_at: 1,
                ended_at: Some(60_002),
                kind: "helper".into(),
                status: "completed".into(),
                failed: false,
                faded: true,
            },
            Wire {
                id: "c2".into(),
                name: "Implement #9".into(),
                asked: None,
                result: None,
                agent_type: None,
                started_at: 2,
                ended_at: None,
                kind: "helper".into(),
                status: "running".into(),
                failed: false,
                faded: false,
            },
        ]
    );

    // The run's killed wake-up (line 25) names the worker instead of the helper.
    let killed = RUN.replace(
        &format!("<task-id>{RUN_HELPER}</task-id>"),
        &format!("<task-id>{RUN_WORKER}</task-id>"),
    );
    let studio = replay(&killed);
    let worker = wire(&studio, RUN_SESSION)
        .into_iter()
        .find(|a| a.id == RUN_WORKER);
    let worker = worker.unwrap();
    assert_eq!(
        (worker.status.as_str(), worker.failed, worker.faded),
        ("killed", true, false)
    );

    let mut studio = replay(RUN);
    studio.open(RUN_HELPER);
    let helper = wire(&studio, RUN_SESSION)
        .into_iter()
        .find(|a| a.id == RUN_HELPER);
    let helper = helper.unwrap();
    assert_eq!(
        (helper.status.as_str(), helper.failed, helper.faded),
        ("killed", true, true)
    );
}

#[test]
fn a_subagents_result_is_the_first_non_blank_line_of_its_last_message() {
    let mut studio = Studio::default();
    studio.apply(&step(1, "c1", "/w"));

    let message = "\n   \n  Found 3 callers.\nDetails";
    let stop = json!({"agent_id": "c1", "last_assistant_message": message});
    studio.apply(&ev("SubagentStop", 2, "p1", stop));

    assert_eq!(
        agent(&studio, "s1", "c1").result.as_deref(),
        Some("Found 3 callers.")
    );
}

/// Helper `h1`'s step `name` with `tool` in session `s1`'s worktree `/w` at `at`, failed with
/// `error` when it is a `PostToolUseFailure`.
fn helper_step(name: &str, tool: &str, at: u64, error: &str) -> String {
    json!({
        "session_id": "s1",
        "hook_event_name": name,
        "agent_id": "h1",
        "agent_type": "general-purpose",
        "cwd": "/w",
        "tool_name": tool,
        "tool_input": {"command": "cargo test", "file_path": "/w/lib.rs"},
        "tool_use_id": "toolu_h1",
        "error": error,
        "studio_received_ms": at,
    })
    .to_string()
}

/// Session `s1`, in a turn at `/w` since 0, whose helper `h1` started a Bash step at `at`.
fn helper_in_turn(at: u64) -> Studio {
    let prompt = json!({"session_id": "s1", "hook_event_name": "UserPromptSubmit", "cwd": "/w",
        "prompt": "Run the tests", "studio_received_ms": 0});
    let mut studio = replay(&prompt.to_string());
    studio.apply(&helper_step("PreToolUse", "Bash", at, ""));
    studio
}

/// A change found in the worktree of fingerprint key `key`.
fn changed(key: &str) -> BTreeMap<String, Change> {
    let change = Change {
        base: Base::default(),
        diff: "+fn element<'a>\n".into(),
        head: None,
    };
    BTreeMap::from([(key.into(), change)])
}

/// danielrispler/Falinks#434, decision 21: a failed command that ran changed files all the same.
#[test]
fn a_helper_whose_failed_command_changed_its_worktree_is_a_worker() {
    let mut studio = helper_in_turn(1_000);
    let error = "Exit code 101\nerror: test failed";
    let failed = helper_step("PostToolUseFailure", "Bash", 2_000, error);

    studio.apply_with_changes(&failed, changed("h1"));

    assert_eq!(agent(&studio, "s1", "h1").kind, Worker);
}

#[test]
fn a_helper_whose_edit_failed_stays_a_helper() {
    let mut studio = helper_in_turn(1_000);
    let error = "String to replace not found";
    let failed = helper_step("PostToolUseFailure", "Edit", 2_000, error);

    studio.apply_with_changes(&failed, changed("h1"));

    assert_eq!(agent(&studio, "s1", "h1").kind, Helper);
}

/// danielrispler/Falinks#434, decision 22: the due fallback's look comes beside the helper's own.
#[test]
fn a_helper_whose_command_changed_its_worktree_while_the_fallback_was_due_is_a_worker() {
    let late = 21 * 60 * 1000;
    let mut studio = helper_in_turn(late);
    let step = helper_step("PostToolUse", "Bash", late + 1_000, "");

    let looks = studio.fingerprint_folders(&step);
    let keys: Vec<&str> = looks.iter().map(|look| look.key.as_str()).collect();
    assert_eq!(keys, ["s1", "h1"]);
    let mut changes = changed("h1");
    changes.extend(changed("s1"));
    let outputs = studio.apply_with_changes(&step, changes);

    assert_eq!(agent(&studio, "s1", "h1").kind, Worker);
    assert!(outputs.iter().any(|o| matches!(o, Output::Card(_))));
}

/// danielrispler/plotkeeper#37: Claude Code runs a short internal fork of a worktree subagent under
/// an `agent_id` of its own, with no spawn. It draws no row, while an unknown id outside any
/// subagent's worktree stays unattached.
#[test]
fn an_unknown_id_in_a_subagents_worktree_is_its_fork_and_gets_no_row() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 1, "p1", json!({"prompt": "Do it"})));
    let worktree = json!({"isolation": "worktree"});
    studio.apply(&launched(2, "t1", None, "w1", worktree));
    studio.apply(&step(3, "w1", "/w/.claude/worktrees/w1"));

    studio.apply(&step(4, "fork1", "/w/.claude/worktrees/w1"));
    studio.apply(&step(5, "stray1", "/elsewhere"));

    let session = studio.session("s1").expect("the session");
    assert!(session.subagent("fork1").is_none());
    assert_eq!(agent(&studio, "s1", "stray1").parent, Parent::Unattached);
}

/// danielrispler/plotkeeper#67: an unknown id seen once, in the session's own folder, with no spawn:
/// a merger's check command, and its interim `SubagentHandback`s. The session's `Stop` lists no such
/// task, so its row ends there, at its last event; one that the `Stop` lists keeps running.
#[test]
fn an_unattached_subagent_that_its_sessions_stop_does_not_list_ends_at_its_last_event() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 1, "p1", json!({"prompt": "Do it"})));
    studio.apply(&step(2, "stray1", "/w"));
    let handback = json!({"agent_id": "stray2", "tool_name": "SubagentHandback",
        "tool_use_id": "h1", "tool_input": {"message": "Interim status: not finished."}});
    studio.apply(&ev("PreToolUse", 3, "p1", handback));
    studio.apply(&step(4, "live1", "/w"));
    assert_eq!(status(&studio, "stray2"), ("running".into(), None));

    let tasks = json!({"background_tasks": [{"id": "live1", "type": "subagent"}]});
    studio.apply(&ev("Stop", 8, "p1", tasks));

    assert_eq!(agent(&studio, "s1", "stray1").parent, Parent::Unattached);
    assert_eq!(status(&studio, "stray1").1, Some(2));
    assert_eq!(status(&studio, "stray2").1, Some(3));
    assert_eq!(status(&studio, "live1"), ("running".into(), None));
}

/// A forked skill's call by `caller` in `cwd`: its `PreToolUse`, its child's `SubagentStart`, then
/// its response, which names the child, as session `13449ddd` recorded them on 2026-11-20
/// (danielrispler/plotkeeper#223).
fn forked_skill(at: u64, caller: Option<&str>, cwd: &str, child: &str) -> [String; 3] {
    let mut fields = json!({"cwd": cwd, "tool_name": "Skill", "tool_use_id": "skill1",
        "tool_input": {"skill": "code-review", "args": "high origin/main...HEAD"}});
    if let Some(caller) = caller {
        fields["agent_id"] = caller.into();
    }
    let start = json!({"cwd": cwd, "agent_id": child, "agent_type": "general-purpose"});
    let mut response = fields.clone();
    response["tool_response"] = json!({"agentId": child, "background": true,
        "commandName": "code-review", "result": "Running in the background as @code-review",
        "status": "forked", "success": true});
    [
        ev("PreToolUse", at, "p1", fields),
        ev("SubagentStart", at + 1, "p1", start),
        ev("PostToolUse", at + 2, "p1", response),
    ]
}

/// danielrispler/plotkeeper#223: a skill with forked execution starts its subagent with no `Agent`
/// call, and its response names the child as a spawn's does.
#[test]
fn a_forked_skills_subagent_sits_under_the_agent_that_called_the_skill() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 1, "p1", json!({"prompt": "Do it"})));
    for line in forked_skill(2, None, "/w", "r1") {
        studio.apply(&line);
    }
    studio.apply(&step(5, "r1", "/w"));

    let review = agent(&studio, "s1", "r1");
    assert_eq!(review.parent, Parent::Session);
    assert_eq!(status(&studio, "r1"), ("running".into(), None));
}

/// A worker's forked skill: its child's first event is in the worker's worktree with no spawn
/// call open, as an internal fork's is (danielrispler/plotkeeper#37), until the response names it.
#[test]
fn a_workers_forked_skills_subagent_sits_under_the_worker() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 1, "p1", json!({"prompt": "Do it"})));
    let worktree = json!({"isolation": "worktree"});
    studio.apply(&launched(2, "t1", None, "w1", worktree));
    let home = "/w/.claude/worktrees/w1";
    studio.apply(&step(3, "w1", home));

    for line in forked_skill(4, Some("w1"), home, "r1") {
        studio.apply(&line);
    }
    studio.apply(&step(8, "r1", home));

    assert_eq!(
        agent(&studio, "s1", "r1").parent,
        Parent::Agent("w1".into())
    );
}

/// The row reads as Claude Code's own task list names the child: the skill's slash command.
#[test]
fn a_forked_skills_subagent_is_named_by_its_slash_command() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 1, "p1", json!({"prompt": "Do it"})));
    for line in forked_skill(2, None, "/w", "r1") {
        studio.apply(&line);
    }

    let review = agent(&studio, "s1", "r1");
    assert_eq!(review.name, "/code-review high origin/main...HEAD");
}

/// A forked skill Daniel types: no `Skill` call, only his prompt and its child's `SubagentStart`,
/// which share the prompt's id, as session `0451d8cc` recorded them on 2026-11-21.
fn typed_skill(at: u64) -> String {
    ev(
        "UserPromptSubmit",
        at,
        "p1",
        json!({"prompt": "/code-review high pr 274"}),
    )
}

fn subagent_start(at: u64, child: &str, prompt: &str) -> String {
    let start = json!({"agent_id": child, "agent_type": "general-purpose"});
    ev("SubagentStart", at, prompt, start)
}

/// A slash command Daniel types forks its skill with no call to name the child; the prompt's id
/// ties them.
#[test]
fn a_typed_forked_skills_subagent_sits_under_the_session_named_by_its_slash_command() {
    let mut studio = Studio::default();
    studio.apply(&typed_skill(1));
    studio.apply(&subagent_start(2, "r1", "p1"));
    studio.apply(&step(3, "r1", "/w"));

    let review = agent(&studio, "s1", "r1");
    assert_eq!(review.parent, Parent::Session);
    assert_eq!(review.name, "/code-review high pr 274");
}

/// The hooks are async: session `77cc968f` recorded the child's start before the prompt.
#[test]
fn a_typed_forked_skills_subagent_that_starts_before_the_prompt_sits_under_the_session() {
    let mut studio = Studio::default();
    studio.apply(&subagent_start(1, "r1", "p1"));
    studio.apply(&typed_skill(2));

    assert_eq!(agent(&studio, "s1", "r1").parent, Parent::Session);
}

/// A skill typed inline that spawns: a child whose start beats its spawn call is taken for the
/// fork until its spawn's response names it.
#[test]
fn an_inline_typed_skills_spawned_child_ends_named_by_its_spawn() {
    let mut studio = Studio::default();
    studio.apply(&typed_skill(1));
    studio.apply(&subagent_start(2, "c1", "p1"));
    studio.apply(&spawn(3, "t1", None));
    studio.apply(&launched(
        4,
        "t1",
        None,
        "c1",
        json!({"description": "Find X"}),
    ));

    let child = agent(&studio, "s1", "c1");
    assert_eq!(child.parent, Parent::Session);
    assert_eq!(child.name, "Find X");
}

/// Only a child of that prompt is tied to it, and a stray id with no type (danielrispler/plotkeeper#67)
/// is not.
#[test]
fn a_typed_slash_command_ties_no_child_of_another_prompt_nor_a_stray_id() {
    let mut studio = Studio::default();
    studio.apply(&typed_skill(1));
    studio.apply(&subagent_start(2, "r0", "p0"));
    studio.apply(&ev(
        "SubagentStop",
        3,
        "p1",
        json!({"agent_id": "x1", "agent_type": ""}),
    ));

    assert_eq!(agent(&studio, "s1", "r0").parent, Parent::Unattached);
    assert_eq!(agent(&studio, "s1", "x1").parent, Parent::Unattached);
}

/// Seam 1 (danielrispler/plotkeeper#206): a subagent not spawned isolated reports its session's folder
/// `/w`; the touched roots its hook lists tell where it works.
fn bash_of(agent: &str, name: &str, at: u64, roots: &[&str]) -> String {
    let fields = json!({"agent_id": agent, "agent_type": "general-purpose", "cwd": "/w",
        "tool_name": "Bash", "tool_use_id": format!("{agent}-{at}"),
        "tool_input": {"command": "cd /w2 && sed -i s/a/b/ f"}, "studio_touched_roots": roots});
    ev(name, at, "p1", fields)
}

/// Session `s1` in a turn at `/w` whose subagent `h1` made its first event at 1 000 and its second,
/// a Bash step that touches `/w2`, at 2 000.
fn homed() -> Studio {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 0, "p1", json!({"prompt": "Do it"})));
    studio.apply(&bash_of("h1", "PreToolUse", 1_000, &["/w"]));
    studio.apply(&bash_of("h1", "PostToolUse", 1_500, &["/w"]));
    studio.apply(&bash_of("h1", "PreToolUse", 2_000, &["/w", "/w2"]));
    studio
}

fn folders(studio: &Studio, line: &str) -> Vec<(String, String, Purpose)> {
    let looks = studio.fingerprint_folders(line);
    looks
        .into_iter()
        .map(|l| (l.key, l.folder, l.purpose))
        .collect()
}

#[test]
fn a_subagent_whose_second_event_touches_a_worktree_is_fingerprinted_there() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 0, "p1", json!({"prompt": "Do it"})));
    studio.apply(&bash_of("h1", "PreToolUse", 1_000, &["/w"]));
    studio.apply(&bash_of("h1", "PostToolUse", 1_500, &["/w"]));

    let second = bash_of("h1", "PreToolUse", 2_000, &["/w", "/w2"]);
    assert_eq!(
        folders(&studio, &second),
        [("h1".into(), "/w2".into(), Purpose::Base)]
    );
    studio.apply(&second);

    let after = bash_of("h1", "PostToolUse", 2_500, &["/w", "/w2"]);
    assert_eq!(
        folders(&studio, &after),
        [("h1".into(), "/w2".into(), Purpose::Commit)]
    );
}

/// danielrispler/plotkeeper#206: whatever tool first names a worktree gives the subagent its base of it,
/// so its later edits there are not absorbed into a base.
#[test]
fn a_subagents_first_edit_or_write_of_a_worktree_takes_its_base_there() {
    for tool in ["Edit", "Write"] {
        let mut studio = Studio::default();
        studio.apply(&ev("UserPromptSubmit", 0, "p1", json!({"prompt": "Do it"})));
        studio.apply(&bash_of("h1", "PreToolUse", 1_000, &["/w"]));
        let fields = json!({"agent_id": "h1", "agent_type": "general-purpose", "cwd": "/w",
            "tool_name": tool, "tool_use_id": "e1", "tool_input": {"file_path": "/w2/f.rs"},
            "studio_touched_roots": ["/w2"]});
        let edit = ev("PreToolUse", 2_000, "p1", fields);
        assert_eq!(
            folders(&studio, &edit),
            [("h1".into(), "/w2".into(), Purpose::Base)],
            "{tool}"
        );
    }
}

#[test]
fn a_subagent_that_touched_a_worktree_is_a_helper_until_something_changes_there_then_a_worker() {
    let mut studio = homed();
    let after = bash_of("h1", "PostToolUse", 2_500, &["/w", "/w2"]);

    studio.apply_with_changes(&after, BTreeMap::new());
    assert_eq!(agent(&studio, "s1", "h1").kind, Helper);

    studio.apply_with_changes(
        &bash_of("h1", "PostToolUse", 2_600, &["/w2"]),
        changed("h1"),
    );
    assert_eq!(agent(&studio, "s1", "h1").kind, Worker);

    // A worker is fingerprinted for its card at its end and, 20 minutes on, as a fallback, in `/w2`.
    let late = bash_of("h1", "PostToolUse", 2_600 + 21 * 60 * 1000, &["/w2"]);
    assert!(folders(&studio, &late).contains(&("h1".into(), "/w2".into(), Purpose::Fallback)));
    let stop = ev(
        "SubagentStop",
        3_000,
        "p1",
        json!({"agent_id": "h1", "cwd": "/w"}),
    );
    assert!(
        folders(&studio, &stop)
            .iter()
            .any(|(k, f, _)| k == "h1" && f == "/w2")
    );
}

#[test]
fn a_subagent_that_touches_no_other_worktree_stays_in_its_sessions() {
    let mut studio = Studio::default();
    studio.apply(&ev("UserPromptSubmit", 0, "p1", json!({"prompt": "Do it"})));
    let line = bash_of("h1", "PreToolUse", 1_000, &["/w"]);
    assert_eq!(
        folders(&studio, &line),
        [("h1".into(), "/w".into(), Purpose::Base)]
    );
    studio.apply(&line);

    let after = bash_of("h1", "PostToolUse", 1_500, &["/w"]);
    assert_eq!(
        folders(&studio, &after),
        [("h1".into(), "/w".into(), Purpose::Commit)]
    );
}

#[test]
fn a_workers_touch_of_a_second_worktree_leaves_its_home() {
    let mut studio = homed();
    studio.apply_with_changes(
        &bash_of("h1", "PostToolUse", 2_600, &["/w2"]),
        changed("h1"),
    );

    let third = bash_of("h1", "PreToolUse", 3_000, &["/w", "/w3"]);
    studio.apply(&third);

    let after = bash_of("h1", "PostToolUse", 3_500, &["/w3"]);
    assert_eq!(
        folders(&studio, &after),
        [("h1".into(), "/w2".into(), Purpose::Commit)]
    );
}

#[test]
fn a_sessions_touch_of_a_running_workers_home_asks_for_no_fingerprint_of_the_sessions() {
    let mut studio = homed();
    let own = |name: &str, at: u64| {
        let fields = json!({"tool_name": "Bash", "tool_use_id": format!("s-{at}"),
            "tool_input": {"command": "cd /w2 && ls"}, "studio_touched_roots": ["/w", "/w2"]});
        ev(name, at, "p1", fields)
    };
    // While `h1` is a helper, the session's touch is fingerprinted as before.
    assert!(folders(&studio, &own("PreToolUse", 2_100)).contains(&(
        "s1".into(),
        "/w2".into(),
        Purpose::Base
    )));

    studio.apply_with_changes(
        &bash_of("h1", "PostToolUse", 2_600, &["/w2"]),
        changed("h1"),
    );

    let looks = folders(&studio, &own("PreToolUse", 2_700));
    assert!(
        looks
            .iter()
            .all(|(key, folder, _)| !(key == "s1" && folder == "/w2"))
    );
}

#[test]
fn a_hook_root_spelled_through_a_symlink_is_the_sessions_own_root() {
    let at = |name: &str, ms: u64, roots: &[&str]| {
        let fields = json!({"agent_id": "h1", "agent_type": "general-purpose", "cwd": "/var/w",
            "tool_name": "Bash", "tool_use_id": format!("h1-{ms}"),
            "tool_input": {"command": "cd /var/w2 && ls"}, "studio_touched_roots": roots});
        ev(name, ms, "p1", fields)
    };
    // The app's resolver spells a root as git does.
    let mut studio = Studio::with_roots(|folder| Some(format!("/private{folder}")));
    let start = json!({"prompt": "Do it", "cwd": "/var/w"});
    studio.apply(&ev("UserPromptSubmit", 0, "p1", start));
    studio.apply(&at("PreToolUse", 1_000, &["/private/var/w"]));
    studio.apply(&at("PostToolUse", 1_500, &["/private/var/w"]));

    // Git spells the roots through `/private`, the event's folder does not.
    let second = at("PreToolUse", 2_000, &["/private/var/w", "/private/var/w2"]);
    assert_eq!(
        folders(&studio, &second),
        [("h1".into(), "/private/var/w2".into(), Purpose::Base)]
    );
}

/// A subagent's reply is the subagent's: a main-agent `Stop` with no reply of its own does not take it.
#[test]
fn a_subagents_reply_never_becomes_its_parents_turn_reply() {
    let id = "c0ffee00-0000-4000-8000-000000000001";
    let at = |name: &str, ms: u64, extra: serde_json::Value| {
        common::with(common::base(id, name, "/repo", ms), extra)
    };
    let mut studio = Studio::default();
    let mut outputs = Vec::new();
    for line in [
        at("SessionStart", 1_000, json!({ "source": "startup" })),
        at(
            "UserPromptSubmit",
            2_000,
            json!({ "prompt": "Review it.", "prompt_id": "p-1" }),
        ),
        at(
            "SubagentStop",
            3_000,
            json!({ "agent_id": "a-review", "agent_type": "general-purpose", "prompt_id": "p-1",
                "last_assistant_message": "Which option should the parent take, A or B?" }),
        ),
        at("Stop", 4_000, json!({ "prompt_id": "p-1" })),
    ] {
        outputs.extend(studio.apply(&line));
    }
    let taken: Vec<_> = outputs
        .iter()
        .filter_map(|o| match o {
            Output::Summary(request) => Some(request.responses.clone()),
            Output::Name(request) => request.response.clone().map(|r| vec![r]),
            _ => None,
        })
        .filter(|texts| texts.iter().any(|t| t.contains("A or B")))
        .collect();
    assert!(taken.is_empty(), "{taken:?}");
}

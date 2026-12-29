//! A Codex turn's end and error from Codex's own session file (#1783). Every file here is written by hand from the format in
//! Codex's public source (`codex-rs/protocol/src/protocol.rs`, December 2026), none from a real session.

use crate::common;
use serde_json::{Value, json};
use std::{fs, io::Write, path::PathBuf};
use studio_core::{Output, Parent, Session, State, Studio};

const ID: &str = "thr_made_up";
/// 2026-12-29T10:00:00Z.
const T0: u64 = 1_798_538_400_000;
const REFUSED: &str = "stream disconnected before completion: the request was refused";

/// `T0` and `seconds`, as the file writes a time.
fn time(seconds: u64) -> String {
    format!("2026-12-29T10:{:02}:{:02}.000Z", seconds / 60, seconds % 60)
}

/// One line of a session file, `seconds` after `T0`.
fn record(seconds: u64, kind: &str, payload: Value) -> String {
    json!({ "timestamp": time(seconds), "type": kind, "payload": payload }).to_string() + "\n"
}

fn event(seconds: u64, kind: &str, turn: &str, extra: Value) -> String {
    let base = json!({ "type": kind, "turn_id": turn });
    let payload: Value = serde_json::from_str(&common::with(base, extra)).unwrap();
    record(seconds, "event_msg", payload)
}

fn started(seconds: u64, turn: &str) -> String {
    event(seconds, "task_started", turn, json!({}))
}

fn done(seconds: u64, turn: &str) -> String {
    let extra = json!({ "last_agent_message": "done", "duration_ms": 5 });
    event(seconds, "task_complete", turn, extra)
}

fn failed(seconds: u64, turn: &str, message: &str) -> String {
    let extra = json!({ "last_agent_message": null, "error": { "message": message } });
    event(seconds, "task_complete", turn, extra)
}

fn aborted(seconds: u64, turn: &str) -> String {
    event(
        seconds,
        "turn_aborted",
        turn,
        json!({ "reason": "interrupted" }),
    )
}

/// The two ways a session's file says that its call `call` started subagent `id`: as an event, and as an item, by its history mode.
fn found(seconds: u64, call: &str, id: &str) -> [String; 2] {
    let path = "/root/some_task";
    let says =
        json!({ "event_id": call, "agent_thread_id": id, "agent_path": path, "kind": "started" });
    [
        event(seconds, "sub_agent_activity", "t-1", says),
        activity(seconds, "started", call, id),
    ]
}

/// An item of a session's file about subagent `id`.
fn activity(seconds: u64, kind: &str, item: &str, id: &str) -> String {
    let item = json!({ "type": "SubAgentActivity", "id": item, "agent_thread_id": id, "agent_path": "/root/some_task",
        "kind": kind });
    event(seconds, "item_completed", "t-1", json!({ "item": item }))
}

fn ran(id: &str) -> Value {
    json!({ "tool_name": "Bash", "tool_use_id": id, "tool_input": { "command": "ls" } })
}

fn append(file: &PathBuf, text: &str) {
    let mut file = (fs::OpenOptions::new().create(true).append(true))
        .open(file)
        .unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

/// A session and its file, in a sessions folder that lasts as long as it. The studio's clock is `now`.
struct Trial {
    dir: tempfile::TempDir,
    file: PathBuf,
    studio: Studio,
    now: u64,
}

impl Trial {
    fn new() -> Trial {
        let dir = tempfile::tempdir().unwrap();
        let day = dir.path().join("sessions/2026/12/29");
        fs::create_dir_all(&day).unwrap();
        let mut studio = Studio::default();
        studio.set_codex_sessions(dir.path().join("sessions"));
        Trial {
            file: day.join("rollout-made-up.jsonl"),
            dir,
            studio,
            now: T0,
        }
    }

    /// [`Trial::new`] with turn `t-1` started at `T0`.
    fn prompted() -> Trial {
        let mut trial = Trial::new();
        trial.hook("UserPromptSubmit", 0, "t-1", json!({ "prompt": "go" }));
        trial
    }

    /// Codex's hook line `name`, `seconds` after `T0`.
    fn hook(&mut self, name: &str, seconds: u64, turn: &str, extra: Value) -> Vec<Output> {
        let mut base = common::base(ID, name, "/w/repo", T0 + seconds * 1000);
        base["studio_agent"] = "codex".into();
        base["transcript_path"] = json!(self.file);
        base["turn_id"] = turn.into();
        self.studio.apply(&common::with(base, extra))
    }

    fn write(&self, text: &str) {
        append(&self.file, text);
    }

    /// Subagent `id`'s own session file, beside its session's.
    fn file_of(&self, id: &str) -> PathBuf {
        self.file.with_file_name(format!("rollout-{id}.jsonl"))
    }

    /// Subagent `id`'s hook line `name`, of its own turn `t-<id>`.
    fn worker(&mut self, id: &str, name: &str, seconds: u64, extra: Value) -> Vec<Output> {
        let of =
            json!({ "agent_id": id, "agent_type": "default", "transcript_path": self.file_of(id) });
        let extra = serde_json::from_str(&common::with(of, extra)).unwrap();
        self.hook(name, seconds, &format!("t-{id}"), extra)
    }

    /// The session's call `call`, which starts a subagent on `task`, in turn `turn`.
    fn spawns(&mut self, seconds: u64, turn: &str, call: &str, task: &str) {
        let input = json!({ "tool_name": "collaborationspawn_agent", "tool_use_id": call,
            "tool_input": { "message": "gAAAAsealed", "task_name": task },
            "tool_response": format!(r#"{{"task_name":"/root/{task}"}}"#) });
        self.hook("PreToolUse", seconds, turn, input.clone());
        self.hook("PostToolUse", seconds, turn, input);
    }

    /// Subagent `id`'s own call `call`, which starts another on `task`.
    fn worker_spawns(&mut self, id: &str, seconds: u64, call: &str, task: &str) {
        let input = json!({ "tool_name": "collaborationspawn_agent", "tool_use_id": call,
            "tool_input": { "message": "gAAAAsealed", "task_name": task },
            "tool_response": format!(r#"{{"task_name":"/root/up/{task}"}}"#) });
        self.worker(id, "PreToolUse", seconds, input.clone());
        self.worker(id, "PostToolUse", seconds, input);
    }

    /// Each subagent's name, status and end, in seconds after `T0`.
    fn workers(&self) -> Vec<(&str, String, Option<u64>)> {
        let agents = self.session().agents.iter();
        let after = |at: u64| (at - T0) / 1000;
        agents
            .map(|a| (a.name.as_str(), a.status.to_string(), a.ended_at.map(after)))
            .collect()
    }

    /// The lines the files give `seconds` after `T0`, on their way to the event log.
    fn read(&mut self, seconds: u64) -> Vec<Value> {
        self.now = T0 + seconds * 1000;
        self.studio.tick(self.now);
        self.studio
            .follow_session_files(self.now, |said| Some(said.to_owned()))
    }

    /// One pass of the server's loop `seconds` after `T0`: the lines the files gave, taken from the event log.
    fn pass(&mut self, seconds: u64) -> (Vec<Value>, Vec<Output>) {
        let lines = self.read(seconds);
        let outputs = (lines.iter())
            .flat_map(|line| self.studio.apply(&line.to_string()))
            .collect();
        (lines, outputs)
    }

    fn session(&self) -> &Session {
        self.studio.session(ID).unwrap()
    }

    fn errors(&self) -> Vec<Option<&str>> {
        let turns = self.session().turns.iter();
        turns.map(|t| t.error.as_deref()).collect()
    }
}

/// How many of `outputs` say that the session is at your turn.
fn told(outputs: &[Output]) -> usize {
    let told = |o: &&Output| matches!(o, Output::YourTurn { .. });
    outputs.iter().filter(told).count()
}

/// A row: the case, what the session's file holds after the prompt, and what it is long after with no `Stop`: when its turn
/// ended, in seconds after the prompt, and the turn's error. A turn with no end is running.
#[test]
fn a_turn_with_no_stop_ends_as_its_session_file_says() {
    type Row = (&'static str, String, Option<(u64, Option<&'static str>)>);
    let go = started(1, "t-1");
    let half = |line: String| line[..line.len() / 2].to_owned();
    let unended = |line: String| line.trim_end().to_owned();
    let unknown = record(3, "telepathy", json!({ "type": "task_complete" }));
    let (split, joined) = ("status 503\n  Unavailable", "status 503 Unavailable");
    let failure = failed(5, "t-1", REFUSED);
    let rows: [Row; 11] = [
        (
            "a normal end",
            go.clone() + &done(5, "t-1"),
            Some((5, None)),
        ),
        ("an error", go.clone() + &failure, Some((5, Some(REFUSED)))),
        (
            "an error over two lines",
            failed(5, "t-1", split),
            Some((5, Some(joined))),
        ),
        (
            "an error with no words",
            failed(5, "t-1", " "),
            Some((5, Some("no details"))),
        ),
        (
            "an interrupt",
            go.clone() + &aborted(5, "t-1"),
            Some((5, None)),
        ),
        ("no end yet", go.clone(), None),
        ("an unknown record", unknown.clone(), None),
        (
            "an end after an unknown record",
            unknown + &done(5, "t-1"),
            Some((5, None)),
        ),
        ("half a last line", go + &half(done(5, "t-1")), None),
        ("a last line with no newline yet", unended(failure), None),
        ("another turn's end", failed(5, "t-0", REFUSED), None),
    ];
    for (case, text, end) in rows {
        let mut trial = Trial::prompted();
        trial.write(&text);
        trial.pass(6);
        trial.pass(1800);
        let state = if end.is_some() {
            State::YourTurn
        } else {
            State::Running
        };
        assert_eq!(trial.session().state, state, "{case}");
        assert_eq!(trial.errors(), [end.and_then(|(_, error)| error)], "{case}");
        let at = end.map(|(seconds, _)| T0 + seconds * 1000);
        assert_eq!(trial.session().turns[0].ended_at, at, "{case}");
        assert!(trial.pass(1801).0.is_empty(), "{case}: said once");
    }
}

/// A row: the case, what happens after the prompt, in order, and how many lines the file gives, the turn's reply, its error
/// and its end. Either word of an end can come first, and the turn ends once.
#[test]
fn a_turn_that_ends_in_the_file_and_by_its_hook_ends_once() {
    enum Then {
        File(String),
        Hook(&'static str, u64),
        Pass(u64),
    }
    use Then::{File, Hook, Pass};
    let rows = [
        (
            "the hook soon after",
            vec![File(done(5, "t-1")), Pass(5), Hook("Stop", 6), Pass(60)],
            (0, "All done.", None, 6),
        ),
        (
            "the hook first",
            vec![Hook("Stop", 5), File(done(5, "t-1")), Pass(6), Pass(60)],
            (0, "All done.", None, 5),
        ),
        (
            "the hook after the file's end was taken",
            vec![File(done(5, "t-1")), Pass(20), Hook("Stop", 21), Pass(60)],
            (1, "All done.", None, 5),
        ),
        (
            "an error, then a hook",
            vec![
                File(failed(5, "t-1", REFUSED)),
                Pass(5),
                Hook("Stop", 6),
                Pass(60),
            ],
            (1, "All done.", Some(REFUSED), 5),
        ),
        (
            "a hook, then an error",
            vec![
                Hook("Stop", 5),
                File(failed(6, "t-1", REFUSED)),
                Pass(6),
                Pass(60),
            ],
            (1, "All done.", Some(REFUSED), 5),
        ),
        (
            "an interrupt and its hook",
            vec![
                File(aborted(5, "t-1")),
                Pass(5),
                Hook("Interrupt", 6),
                Pass(60),
            ],
            (0, "", None, 6),
        ),
    ];
    for (case, steps, (given, reply, error, ended)) in rows {
        let mut trial = Trial::prompted();
        let (mut lines, mut ends) = (0, 0);
        for step in steps {
            let outputs = match step {
                File(text) => {
                    trial.write(&text);
                    Vec::new()
                }
                Hook(name, at) => {
                    let extra = match name {
                        "Stop" => json!({ "last_assistant_message": "All done." }),
                        _ => json!({}),
                    };
                    trial.hook(name, at, "t-1", extra)
                }
                Pass(at) => {
                    let (gave, outputs) = trial.pass(at);
                    lines += gave.len();
                    outputs
                }
            };
            ends += told(&outputs);
        }
        assert_eq!((lines, ends), (given, 1), "{case}: lines, notices");
        assert_eq!(trial.errors(), [error], "{case}");
        let session = trial.session();
        assert_eq!(session.state, State::YourTurn, "{case}");
        let turn = &session.turns[0];
        assert_eq!(turn.reply, reply, "{case}");
        assert_eq!(turn.ended_at, Some(T0 + ended * 1000), "{case}");
    }
}

/// A subagent's hook line names the subagent's own file, which is not its session's.
#[test]
fn a_subagents_line_does_not_move_its_session_to_the_subagents_file() {
    let mut trial = Trial::prompted();
    let workers = trial.file.with_file_name("rollout-worker.jsonl");
    fs::write(&workers, failed(3, "t-1", "the worker's own")).unwrap();
    let call = json!({ "transcript_path": workers, "agent_id": "a-1", "tool_name": "Bash", "tool_use_id": "c",
        "tool_input": { "command": "ls" } });
    trial.hook("PreToolUse", 2, "t-9", call);
    trial.write(&failed(5, "t-1", REFUSED));
    trial.pass(6);
    assert_eq!(trial.errors(), [Some(REFUSED)]);
}

/// Two subagents whose first calls come in the other order than their spawns: each has the task of the call that started it,
/// as the session's file says, and ends as its own file says (#1785). A row is how the second one ends.
#[test]
fn two_workers_have_the_tasks_of_their_spawns_and_end_as_their_own_files_say() {
    let rows = [
        ("done", done(30, "t-b"), "completed"),
        ("an error", failed(30, "t-b", REFUSED), "failed"),
        ("cut short", aborted(30, "t-b"), "interrupted"),
    ];
    for (shape, (case, end, status)) in [0, 1]
        .into_iter()
        .flat_map(|s| rows.clone().map(|r| (s, r)))
    {
        let mut trial = Trial::prompted();
        trial.spawns(1, "t-1", "c-a", "read_docs");
        trial.spawns(1, "t-1", "c-b", "fix_tests");
        trial.worker("b", "PreToolUse", 5, ran("b-1"));
        trial.worker("a", "PreToolUse", 6, ran("a-1"));
        let (a, b) = (found(1, "c-a", "a"), found(1, "c-b", "b"));
        trial.write(&(a[shape].clone() + &b[shape]));
        assert_eq!(trial.pass(7).0.len(), 2, "{case}");
        assert!(trial.pass(8).0.is_empty(), "{case}: said once");
        // A subagent's file can begin with what its session did, in lines written anew.
        let copied = started(5, "t-1") + &done(5, "t-1") + &b[shape];
        append(&trial.file_of("b"), &(copied + &started(5, "t-b") + &end));
        append(&trial.file_of("a"), &started(6, "t-a"));

        let (lines, _) = trial.pass(31);
        assert_eq!(lines.len(), 1, "{case}: {lines:?}");
        assert!(!lines[0].to_string().contains(REFUSED), "{case}");
        let running = ("read_docs", "running".to_owned(), None);
        let ended = ("fix_tests", status.to_owned(), Some(30));
        assert_eq!(trial.workers(), [ended.clone(), running], "{case}");
        assert_eq!(trial.session().state, State::Running, "{case}");
        assert!(trial.pass(60).0.is_empty(), "{case}: said once");
        // A subagent outlives its session's turn, and ends with the session.
        trial.hook("Stop", 61, "t-1", json!({}));
        assert_eq!(trial.workers()[1].1, "running", "{case}");
        trial.hook("SessionEnd", 70, "", json!({ "reason": "other" }));
        let over = ("read_docs", "completed".to_owned(), Some(70));
        assert_eq!(trial.workers(), [ended, over], "{case}");
    }
}

/// A subagent whose spawn's line comes late is taken for the one known spawn's, until the session's file says that this one
/// started another: it then has no task, until its own spawn is found.
#[test]
fn a_spawn_is_taken_from_the_worker_it_was_first_matched_to() {
    let mut trial = Trial::prompted();
    let names = |trial: &Trial| -> Vec<String> {
        let agents = trial.session().agents.iter();
        agents.map(|a| a.name.clone()).collect()
    };
    trial.spawns(1, "t-1", "c-a", "read_docs");
    trial.worker("b", "PreToolUse", 2, ran("b-1"));
    assert_eq!(names(&trial), ["read_docs"]);
    trial.write(&found(1, "c-a", "a")[0]);
    trial.pass(3);
    assert_eq!(names(&trial), ["b", "read_docs"]);
    trial.spawns(4, "t-1", "c-b", "fix_tests");
    trial.write(&found(1, "c-b", "b")[0]);
    trial.pass(5);
    assert_eq!(names(&trial), ["fix_tests", "read_docs"]);
}

/// A subagent that makes no call sends no hook line: the session's file alone names it and says that it completed (#1785).
#[test]
fn a_worker_that_makes_no_call_is_shown_and_ends_as_its_sessions_file_says() {
    let mut trial = Trial::prompted();
    trial.spawns(1, "t-1", "c-a", "think");
    trial.write(&found(1, "c-a", "a")[0]);
    trial.pass(2);
    assert_eq!(trial.workers(), [("think", "running".into(), None)]);
    assert_eq!(trial.session().agents[0].turn, Some(0));
    trial.write(&activity(9, "completed", "subagent-completed-t-a", "a"));
    trial.pass(10);
    assert_eq!(trial.workers(), [("think", "completed".into(), Some(9))]);
    assert!(trial.pass(11).0.is_empty());

    // plotkeeper was not running meanwhile: one pass finds both.
    let mut later = Trial::prompted();
    later.spawns(1, "t-1", "c-a", "think");
    fs::copy(&trial.file, &later.file).unwrap();
    later.pass(3600);
    assert_eq!(later.workers(), trial.workers());

    // One that made a call has a file of its own, which alone says that it ended.
    let mut called = Trial::prompted();
    called.spawns(1, "t-1", "c-a", "think");
    called.worker("a", "PreToolUse", 2, ran("a-1"));
    fs::copy(&trial.file, &called.file).unwrap();
    called.pass(10);
    assert_eq!(called.workers(), [("think", "running".into(), None)]);
}

/// A subagent starts one too: its own file says which, and the row is under it (#1785).
#[test]
fn a_worker_that_a_worker_started_is_under_it() {
    let mut trial = Trial::prompted();
    trial.spawns(1, "t-1", "c-a", "fix_tests");
    trial.worker("a", "PreToolUse", 2, ran("a-1"));
    trial.worker_spawns("a", 3, "c-n", "look");
    trial.write(&found(1, "c-a", "a")[0]);
    append(&trial.file_of("a"), &found(3, "c-n", "n")[0]);
    trial.pass(4);
    let parents: Vec<_> = (trial.session().agents.iter())
        .map(|a| (a.name.as_str(), a.parent.clone(), a.turn))
        .collect();
    let under = Parent::Agent("a".into());
    assert_eq!(
        parents,
        [
            ("fix_tests", Parent::Session, Some(0)),
            ("look", under, Some(0))
        ]
    );
}

/// Of the two that a subagent started, the one that made a call has a file of its own, so it runs on when the one that started
/// it fails, until that file says how it ended. The other made none, so nothing else would say that it is over.
#[test]
fn a_worker_with_a_file_of_its_own_outlives_the_worker_that_started_it() {
    for (end, status) in [
        (failed(6, "t-a", REFUSED), "failed"),
        (aborted(6, "t-a"), "interrupted"),
    ] {
        let mut trial = Trial::prompted();
        trial.spawns(1, "t-1", "c-a", "fix_tests");
        trial.worker("a", "PreToolUse", 2, ran("a-1"));
        trial.worker_spawns("a", 3, "c-n", "look");
        trial.worker_spawns("a", 3, "c-m", "think");
        trial.write(&found(1, "c-a", "a")[0]);
        let theirs = found(3, "c-n", "n")[0].clone() + &found(3, "c-m", "m")[0];
        append(&trial.file_of("a"), &theirs);
        trial.pass(4);
        trial.worker("n", "PreToolUse", 5, ran("n-1"));

        append(&trial.file_of("a"), &end);
        trial.pass(7);
        let over = |name| (name, status.to_owned(), Some(6));
        let runs = ("look", "running".to_owned(), None);
        assert_eq!(trial.workers(), [over("fix_tests"), runs, over("think")]);
        append(&trial.file_of("n"), &done(20, "t-n"));
        trial.pass(21);
        let look = ("look", "completed".to_owned(), Some(20));
        assert_eq!(trial.workers(), [over("fix_tests"), look, over("think")]);
    }
}

/// A subagent that its session gives more to do runs again at its next call, in a turn of its own that ends as the first did.
#[test]
fn a_worker_given_more_to_do_runs_again_until_that_turn_ends() {
    let mut trial = Trial::prompted();
    trial.spawns(1, "t-1", "c-a", "fix_tests");
    trial.worker("a", "PreToolUse", 2, ran("a-1"));
    append(&trial.file_of("a"), &(done(5, "t-a") + &started(9, "t-a2")));
    trial.pass(6);
    let more = json!({ "turn_id": "t-a2" });
    let call = serde_json::from_str(&common::with(ran("a-2"), more)).unwrap();
    trial.worker("a", "PreToolUse", 10, call);
    trial.pass(30);
    assert_eq!(trial.workers(), [("fix_tests", "running".into(), None)]);
    append(&trial.file_of("a"), &failed(31, "t-a2", REFUSED));
    trial.pass(32);
    assert_eq!(trial.workers(), [("fix_tests", "failed".into(), Some(31))]);
    assert_eq!(trial.session().agents[0].ends, [T0 + 5_000, T0 + 31_000]);
}

/// A hook starts after what it tells of, so a line of a subagent's turn can be later than that turn's end in its file: the turn
/// is over all the same, whether the line lands before the end is found or after.
#[test]
fn a_line_later_than_the_end_of_its_own_turn_keeps_no_worker_running() {
    for (first, last) in [(6, None), (2, Some(6))] {
        let mut trial = Trial::prompted();
        trial.spawns(1, "t-1", "c-a", "fix_tests");
        trial.worker("a", "PreToolUse", first, ran("a-1"));
        append(&trial.file_of("a"), &done(5, "t-a"));
        trial.pass(7);
        if let Some(last) = last {
            trial.worker("a", "PreToolUse", last, ran("a-2"));
            trial.pass(8);
        }
        let status = trial.workers()[0].1.clone();
        assert_eq!(status, "completed", "first {first}, last {last:?}");
    }
}

/// The end of a subagent's turn `t-a`, at 5 s, reaches the event log after lines of its next turn, `t-a2`: a row is the calls
/// that landed before it, each by its second and its turn, how `t-a2` ended meanwhile, and what the subagent is then.
#[test]
fn an_end_that_lands_after_the_worker_runs_again_does_not_end_that_run() {
    type Row = (
        &'static str,
        &'static [(u64, &'static str)],
        Option<String>,
        (&'static str, Option<u64>),
    );
    let rows: [Row; 4] = [
        ("it runs again", &[(10, "t-a2")], None, ("running", None)),
        (
            "a call of the turn before lands late too",
            &[(10, "t-a2"), (4, "t-a")],
            None,
            ("running", None),
        ),
        (
            "it ended again",
            &[(10, "t-a2")],
            Some(failed(12, "t-a2", REFUSED)),
            ("failed", Some(12)),
        ),
        (
            "a call of the turn that ended",
            &[(6, "t-a")],
            None,
            ("completed", Some(5)),
        ),
    ];
    for (case, calls, again, (status, ended)) in rows {
        let mut trial = Trial::prompted();
        trial.spawns(1, "t-1", "c-a", "fix_tests");
        trial.worker("a", "PreToolUse", 2, ran("a-1"));
        append(&trial.file_of("a"), &done(5, "t-a"));
        let held = trial.read(6);
        assert_eq!(held.len(), 1, "{case}");
        for (at, turn) in calls {
            let of = json!({ "turn_id": turn });
            let call = common::with(ran(&format!("a-{at}")), of);
            trial.worker("a", "PreToolUse", *at, serde_json::from_str(&call).unwrap());
        }
        if let Some(end) = again {
            append(&trial.file_of("a"), &end);
            trial.pass(13);
        }
        trial.studio.apply(&held[0].to_string());
        let worker = ("fix_tests", status.to_owned(), ended);
        assert_eq!(trial.workers(), [worker], "{case}");
    }
}

/// A subagent's own file is read under the rules of its session's: one outside Codex's sessions folder is not opened.
#[test]
fn a_workers_file_outside_codexs_sessions_folder_is_not_read() {
    for (inside, status) in [(true, "completed"), (false, "running")] {
        let mut trial = Trial::prompted();
        let mut file = trial.file_of("a");
        if !inside {
            file = trial.dir.path().join("elsewhere.jsonl");
        }
        append(&file, &done(5, "t-a"));
        let call = common::with(ran("a-1"), json!({ "transcript_path": file }));
        trial.worker("a", "PreToolUse", 2, serde_json::from_str(&call).unwrap());
        trial.pass(60);
        assert_eq!(trial.workers()[0].1, status, "inside: {inside}");
    }
}

/// Two spawns of two turns whose first call names neither: once the file says which it was, its calls are of the turn that
/// started it.
#[test]
fn a_workers_first_calls_move_to_the_turn_that_started_it() {
    let mut trial = Trial::prompted();
    trial.spawns(1, "t-1", "c-a", "read_docs");
    trial.hook("Stop", 2, "t-1", json!({}));
    trial.hook("UserPromptSubmit", 3, "t-2", json!({ "prompt": "on" }));
    trial.spawns(4, "t-2", "c-b", "fix_tests");
    let edit = json!({ "tool_name": "apply_patch", "tool_use_id": "a-1",
        "tool_input": { "command": "*** Update File: a.ts\n@@\n-a\n+b" } });
    trial.worker("a", "PreToolUse", 5, edit.clone());
    trial.write(&(found(1, "c-a", "a")[0].clone() + &found(4, "c-b", "b")[0]));
    trial.pass(6);
    trial.worker("a", "PostToolUse", 7, edit);

    let session = trial.session();
    let turns: Vec<_> = (session.agents.iter())
        .map(|a| (a.name.as_str(), a.turn))
        .collect();
    assert_eq!(turns, [("read_docs", Some(0)), ("fix_tests", Some(1))]);
    let row = session.ledger.row(Some("a"), "a-1").unwrap();
    assert_eq!(row.turn, Some(0));
    assert_eq!(session.ledger.file("/w/repo/a.ts").count(), 1);
}

/// #1784: a `/clear` starts a new conversation in the row, so the subagents of the one before are over: a late line of one
/// is a step of it, and runs it no more.
#[test]
fn a_clear_ends_the_workers_of_the_conversation_it_left() {
    let mut trial = Trial::new();
    let terminal = json!({ "herdr": "t1" });
    let start = json!({ "prompt": "go", "studio_terminal": terminal });
    trial.hook("UserPromptSubmit", 0, "t-1", start);
    trial.spawns(1, "t-1", "c-a", "read_docs");
    trial.worker("a", "PreToolUse", 2, ran("a-1"));
    trial.spawns(3, "t-1", "c-b", "never_seen");
    let new = json!({ "session_id": "thr_new", "source": "clear", "studio_terminal": terminal,
        "transcript_path": trial.file_of("new") });
    trial.hook("SessionStart", 8, "", new);
    let over = [("read_docs", "completed".to_owned(), Some(8))];
    assert_eq!(trial.workers(), over);

    trial.worker("a", "PreToolUse", 9, ran("a-2"));
    trial.pass(10);
    assert_eq!(trial.workers(), over);
    assert!(trial.session().ledger.row(Some("a"), "a-2").is_some());
    assert_eq!(trial.studio.sessions().len(), 1);
    // The new conversation's own runs.
    trial.hook(
        "UserPromptSubmit",
        11,
        "t-2",
        json!({ "session_id": "thr_new", "prompt": "on" }),
    );
    let call = common::with(ran("n-1"), json!({ "session_id": "thr_new" }));
    trial.worker("n", "PreToolUse", 12, serde_json::from_str(&call).unwrap());
    assert_eq!(trial.workers()[1], ("n", "running".into(), None));
}

/// #1784: after a `/clear` the row follows the new session's file from its start, and nothing of the old one's: neither an end
/// that still waited for its hook, nor how far it was read, nor what it says later.
#[test]
fn a_cleared_row_follows_the_new_sessions_file_alone() {
    let mut trial = Trial::new();
    let terminal = json!({ "herdr": "t1" });
    let start = json!({ "prompt": "go", "studio_terminal": terminal });
    trial.hook("UserPromptSubmit", 0, "t-1", start);
    trial.write(&(started(1, "t-1").repeat(20) + &done(5, "t-1")));
    assert!(trial.pass(6).0.is_empty(), "the end waits for its hook");

    let new = trial.file.with_file_name("rollout-new.jsonl");
    let of_new =
        json!({ "session_id": "thr_new", "transcript_path": new, "studio_terminal": terminal });
    let with = |extra: Value| serde_json::from_str(&common::with(of_new.clone(), extra)).unwrap();
    trial.hook("SessionStart", 8, "", with(json!({ "source": "clear" })));
    trial.hook(
        "UserPromptSubmit",
        9,
        "t-2",
        with(json!({ "prompt": "next" })),
    );
    trial.write(&failed(10, "t-1", "the old file's own"));
    fs::write(&new, started(9, "t-2")).unwrap();
    assert!(trial.pass(40).0.is_empty(), "the old file says no more");
    trial.hook("SessionEnd", 60, "", json!({ "reason": "other" }));
    assert_eq!(trial.session().state, State::Running);

    fs::write(&new, started(9, "t-2") + &failed(70, "t-2", REFUSED)).unwrap();
    let (lines, outputs) = trial.pass(71);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["session_id"], "thr_new");
    assert_eq!(told(&outputs), 1);
    assert_eq!(trial.errors(), [None, Some(REFUSED)]);
    let ended: Vec<_> = trial.session().turns.iter().map(|t| t.ended_at).collect();
    assert_eq!(ended, [Some(T0 + 8_000), Some(T0 + 70_000)]);
    // The hook's own end of that turn, later, adds its reply and ends nothing.
    let stop = with(json!({ "last_assistant_message": "All done." }));
    assert_eq!(told(&trial.hook("Stop", 72, "t-2", stop)), 0);
    assert_eq!(trial.session().turns[1].reply, "All done.");
    assert_eq!(trial.studio.sessions().len(), 1);
}

/// The hook gives a turn it saw no end of its end trees on the next prompt's line, so the turn's files are found then.
#[test]
fn a_turn_the_file_ended_takes_its_end_trees_from_the_next_prompts_line() {
    let mut trial = Trial::new();
    let start = json!({ "prompt": "go", "studio_turn_start": { "/w/repo": "tree-1" } });
    trial.hook("UserPromptSubmit", 0, "t-1", start);
    trial.write(&failed(5, "t-1", REFUSED));
    trial.pass(6);
    let next = json!({ "prompt": "again", "studio_turn_end": { "/w/repo": "tree-2" },
        "studio_turn_start": { "/w/repo": "tree-2" } });
    trial.hook("UserPromptSubmit", 60, "t-2", next);

    let trees: Vec<_> = trial.session().turns.iter().map(|t| &t.trees).collect();
    let tree = |start: &str, end: Option<&str>| {
        let trees = (start.to_owned(), end.map(str::to_owned));
        std::collections::BTreeMap::from([("/w/repo".to_owned(), trees)])
    };
    assert_eq!(
        trees,
        [&tree("tree-1", Some("tree-2")), &tree("tree-2", None)]
    );
}

/// An end found long after it happened, as by a start of plotkeeper, tells no one: a row is how long after, and the notices.
#[test]
fn an_end_found_long_after_it_happened_raises_no_notice() {
    for (after, notices) in [(5, 1), (3600, 0)] {
        let mut trial = Trial::prompted();
        trial.write(&failed(5, "t-1", REFUSED));
        let (_, outputs) = trial.pass(5 + after);
        assert_eq!(trial.session().state, State::YourTurn, "{after} s after");
        assert_eq!(told(&outputs), notices, "{after} s after: {outputs:?}");
    }
}

/// A file that lost what was read is read from its start again: what it said once is not said twice, and what it gains is.
#[test]
fn a_file_that_shrank_is_read_again_and_repeats_nothing() {
    let mut trial = Trial::prompted();
    trial.write(&(started(1, "t-1") + &failed(5, "t-1", REFUSED)));
    assert_eq!(trial.pass(6).0.len(), 1);
    fs::write(&trial.file, failed(5, "t-1", REFUSED)).unwrap();
    assert!(trial.pass(7).0.is_empty());

    trial.hook("UserPromptSubmit", 60, "t-2", json!({ "prompt": "again" }));
    trial.write(&failed(65, "t-2", "and refused again"));
    assert_eq!(trial.pass(66).0.len(), 1);
    assert_eq!(trial.errors(), [Some(REFUSED), Some("and refused again")]);
}

/// A row: how plotkeeper first meets the session, the time of its file's older lines in seconds before `T0`, and the turn they
/// name. The older turns' errors are not the session's; its own next one is.
#[test]
fn an_older_turns_error_is_not_taken_by_a_session_plotkeeper_first_meets_later() {
    let rows = [
        ("running before plotkeeper", None, 600, "t-1"),
        ("a resume", Some("resume"), 600, "t-1"),
        (
            "a resume whose old turn ended a moment ago",
            Some("resume"),
            5,
            "t-1",
        ),
        ("a fork", Some("fork"), 600, "t-0"),
        (
            "a fork that wrote its copied lines anew",
            Some("fork"),
            0,
            "t-0",
        ),
    ];
    for (case, source, before, turn) in rows {
        let mut trial = Trial::new();
        let at = |seconds: u64| {
            let old = failed(0, turn, "an old error");
            let early = format!("2026-12-29T09:{:02}:{:02}.000Z", 59 - seconds / 60, 59);
            if seconds == 0 {
                old
            } else {
                old.replace(&time(0), &early)
            }
        };
        trial.write(&(at(before) + "\n"));
        if let Some(source) = source {
            trial.hook(
                "SessionStart",
                0,
                "",
                json!({ "source": source, "turn_id": null }),
            );
            trial.pass(1);
        }
        trial.hook("UserPromptSubmit", 10, "t-1", json!({ "prompt": "go" }));
        assert!(trial.pass(11).0.is_empty(), "{case}");
        assert_eq!(trial.session().state, State::Running, "{case}");
        trial.write(&failed(15, "t-1", REFUSED));
        trial.pass(16);
        assert_eq!(trial.errors(), [Some(REFUSED)], "{case}");
    }
}

/// A row: the case, and what the hook's path is made to be. None is opened, and the hooks' word stands.
#[test]
fn only_a_regular_file_in_codexs_sessions_folder_is_read() {
    type Make = fn(&mut Trial);
    let text = || started(1, "t-1") + &failed(5, "t-1", REFUSED);
    let rows: Vec<(&str, bool, Make)> = vec![
        ("in the folder", true, |_| {}),
        ("outside the folder", false, |t| {
            t.file = t.dir.path().join("elsewhere.jsonl");
        }),
        ("outside through `..`", false, |t| {
            t.file = t.dir.path().join("sessions/../elsewhere.jsonl");
        }),
        ("a folder whose name starts like it", false, |t| {
            let near = t.dir.path().join("sessions-old");
            fs::create_dir(&near).unwrap();
            t.file = near.join("rollout.jsonl");
        }),
        ("not a .jsonl file", false, |t| {
            t.file = t.dir.path().join("sessions/auth.json");
        }),
        ("no sessions folder known", false, |t| {
            t.studio = Studio::default();
        }),
        ("a sessions folder that is not there", false, |t| {
            t.studio.set_codex_sessions(t.dir.path().join("none"));
        }),
    ];
    // Unix only: a link needs a right on Windows that a test run may not have.
    #[cfg(unix)]
    let linked: Vec<(&str, bool, Make)> = vec![
        (
            "a sessions folder that is itself a link",
            true,
            (|t| {
                let link = t.dir.path().join("linked");
                std::os::unix::fs::symlink(t.dir.path().join("sessions"), &link).unwrap();
                t.studio.set_codex_sessions(link);
            }) as Make,
        ),
        ("a link to a file elsewhere", false, |t| {
            let real = t.dir.path().join("elsewhere.jsonl");
            fs::write(&real, "").unwrap();
            std::os::unix::fs::symlink(real, &t.file).unwrap();
        }),
        ("a link to a file in the folder", false, |t| {
            let real = t.dir.path().join("sessions/other.jsonl");
            fs::write(&real, "").unwrap();
            std::os::unix::fs::symlink(real, &t.file).unwrap();
        }),
        ("a file in a linked folder", false, |t| {
            let real = t.dir.path().join("elsewhere");
            fs::create_dir(&real).unwrap();
            let link = t.dir.path().join("sessions/linked");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            t.file = link.join("rollout.jsonl");
        }),
    ];
    #[cfg(not(unix))]
    let linked: Vec<(&str, bool, Make)> = Vec::new();
    for (case, read, make) in rows.into_iter().chain(linked) {
        let mut trial = Trial::new();
        make(&mut trial);
        trial.write(&text());
        trial.hook("UserPromptSubmit", 0, "t-1", json!({ "prompt": "go" }));
        trial.pass(6);
        let error = read.then_some(REFUSED);
        assert_eq!(trial.errors(), [error], "{case}");
        // The hooks' own end still counts.
        trial.hook(
            "Stop",
            8,
            "t-1",
            json!({ "last_assistant_message": "All done." }),
        );
        assert_eq!(trial.session().state, State::YourTurn, "{case}");
        assert_eq!(trial.session().turns[0].reply, "All done.", "{case}");
    }

    // A folder under a file's name.
    let mut trial = Trial::prompted();
    fs::create_dir(&trial.file).unwrap();
    assert!(trial.pass(6).0.is_empty());
    assert_eq!(trial.session().state, State::Running);
}

/// With no word from the file, a session is what its hooks make it: a row is what is wrong with the file.
#[test]
fn a_file_that_cannot_be_read_leaves_what_the_hooks_said() {
    let run = include_str!("fixtures/codex/run.jsonl");
    let sessions = |studio: &Studio| {
        let list = studio.sessions();
        serde_json::to_value(list.iter().collect::<Vec<_>>()).unwrap()
    };
    let hooks_alone = sessions(&Studio::replayed(run.lines()));
    let dir = tempfile::tempdir().unwrap();
    for case in ["gone", "refused", "garbage"] {
        let file = dir.path().join(format!("{case}.jsonl"));
        match case {
            "gone" => {}
            "refused" => fs::write(&file, failed(5, "turn_1", REFUSED)).unwrap(),
            _ => fs::write(&file, b"\xff\xfe\n{\n[]\n\n{}\n").unwrap(),
        }
        // Unix only: Windows has no mode; the two other rows run there.
        #[cfg(unix)]
        if case == "refused" {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        }
        #[cfg(not(unix))]
        if case == "refused" {
            continue;
        }
        let mut studio = Studio::default();
        studio.set_codex_sessions(dir.path().to_owned());
        for line in run.lines() {
            let mut line: Value = serde_json::from_str(line).unwrap();
            line["transcript_path"] = json!(file);
            studio.apply(&line.to_string());
            let lines = studio.follow_session_files(u64::MAX, |said| Some(said.to_owned()));
            assert!(lines.is_empty(), "{case}: {lines:?}");
        }
        assert_eq!(sessions(&studio), hooks_alone, "{case}");
    }
}

/// Codex's version and the lines of no known shape, for the drift notice: a row is a file's lines and what is kept of them.
#[test]
fn the_reader_keeps_codexs_version_and_counts_the_lines_it_does_not_know() {
    let meta = |version: Value| {
        record(
            0,
            "session_meta",
            json!({ "id": ID, "cli_version": version }),
        )
    };
    let rows: [(&str, Vec<String>, Option<&str>, u64); 10] = [
        (
            "a version",
            vec![meta(json!("0.181.0-alpha.2"))],
            Some("0.181.0-alpha.2"),
            0,
        ),
        (
            "the first of two",
            vec![meta(json!("0.181.0")), meta(json!("0.150.0"))],
            Some("0.181.0"),
            0,
        ),
        (
            "a version that is some other text",
            vec![meta(json!("my prompt"))],
            None,
            1,
        ),
        ("no version", vec![meta(json!(null))], None, 1),
        (
            "known lines",
            vec![
                started(1, "t-1"),
                record(
                    1,
                    "response_item",
                    json!({ "type": "message", "error": "text" }),
                ),
                record(1, "turn_context", json!({})),
                event(2, "token_count", "t-1", json!({})),
                record(
                    3,
                    "event_msg",
                    json!({ "type": "turn_aborted", "reason": "interrupted" }),
                ),
            ],
            None,
            0,
        ),
        (
            "an unknown record",
            vec![record(1, "telepathy", json!({}))],
            None,
            1,
        ),
        (
            "an unknown event",
            vec![event(1, "turn_exploded", "t-1", json!({}))],
            None,
            1,
        ),
        (
            "an end of another shape",
            vec![event(1, "task_complete", "t-1", json!({ "error": "text" }))],
            None,
            1,
        ),
        (
            "no line at all",
            vec!["not json\n".into(), "{\"type\":\"event_msg\"}\n".into()],
            None,
            2,
        ),
        (
            "a version from before plotkeeper knew the session",
            vec![
                meta(json!("0.181.0")).replace(&time(0), "2026-12-29T09:00:00.000Z"),
                record(1, "telepathy", json!({})),
            ],
            None,
            1,
        ),
    ];
    for (case, lines, version, unknown) in rows {
        let mut trial = Trial::prompted();
        trial.write(&lines.concat());
        trial.pass(6);
        let said = said(&mut trial.studio);
        let expected = (version.is_some() || unknown > 0)
            .then(|| ("codex", version.map(String::from), unknown));
        assert_eq!(said, Vec::from_iter(expected), "{case}");
        assert_eq!(trial.session().state, State::Running, "{case}");
    }
}

/// What the session files newly say of their agent.
fn said(studio: &mut Studio) -> Vec<(&'static str, Option<String>, u64)> {
    let said = studio.session_files_said().into_iter();
    said.map(|f| (f.agent, f.version, f.unknown_lines))
        .collect()
}

#[test]
fn a_session_file_says_its_version_once_and_that_it_has_unknown_lines_once_until_a_restart() {
    let mut trial = Trial::prompted();
    let version = Some("0.181.0".to_owned());
    let unknown = || record(1, "telepathy", json!({}));
    let mut passes = Vec::new();
    for lines in [
        record(0, "session_meta", json!({ "cli_version": "0.181.0" })),
        started(1, "t-1"),
        unknown() + &unknown(),
        unknown(),
    ] {
        trial.write(&lines);
        trial.pass(2);
        passes.push(said(&mut trial.studio));
    }
    let known = ("codex", version.clone(), 0);
    let changed = ("codex", version.clone(), 2);
    assert_eq!(passes, [vec![known], vec![], vec![changed], vec![]]);

    // A start reads the file again, whole.
    let mut again = Trial::prompted();
    fs::copy(&trial.file, &again.file).unwrap();
    again.pass(3);
    assert_eq!(said(&mut again.studio), [("codex", version, 3)]);
}

/// Its subagents' files are read by the same reader, so what none of them knows is told once for the session (#1787).
#[test]
fn unknown_lines_in_two_workers_files_are_told_once_with_their_sessions() {
    let mut trial = Trial::prompted();
    trial.write(&record(
        0,
        "session_meta",
        json!({ "cli_version": "0.181.0" }),
    ));
    for id in ["a", "b"] {
        trial.worker(id, "PreToolUse", 1, ran(id));
        append(&trial.file_of(id), &record(1, "telepathy", json!({})));
    }
    let changed = ("codex", Some("0.181.0".to_owned()), 1);
    trial.pass(2);
    assert_eq!(said(&mut trial.studio), [changed]);
    append(&trial.file_of("b"), &record(3, "telepathy", json!({})));
    trial.pass(4);
    assert_eq!(said(&mut trial.studio), []);
}

/// A subagent's failure from while plotkeeper was not running is no news.
#[test]
fn a_workers_failure_found_long_after_it_happened_raises_no_notice() {
    for (after, notices) in [(5, 1), (3600, 0)] {
        let mut trial = Trial::prompted();
        let edit = json!({ "tool_name": "apply_patch", "tool_use_id": "a-1",
            "tool_input": { "command": "*** Update File: a.ts" } });
        trial.worker("a", "PreToolUse", 1, edit.clone());
        trial.worker("a", "PostToolUse", 2, edit);
        append(&trial.file_of("a"), &failed(5, "t-a", REFUSED));
        let (_, outputs) = trial.pass(5 + after);
        assert_eq!(trial.workers()[0].1, "failed", "{after} s after");
        let failures = (outputs.iter()).filter(|o| matches!(o, Output::Failed { .. }));
        assert_eq!(failures.count(), notices, "{after} s after: {outputs:?}");
    }
}

/// A day of passes over a file that grows now and then leaves its bytes and times as Codex left them.
#[test]
fn a_day_of_reading_changes_neither_the_files_bytes_nor_its_times() {
    let mut trial = Trial::prompted();
    let facts = |file: &PathBuf| {
        let found = fs::metadata(file).unwrap();
        let times = (found.modified().unwrap(), found.created().ok());
        (fs::read(file).unwrap(), times, found.permissions())
    };
    // Every 5 minutes: the loop's own beat is 200 ms, and a pass over a file with nothing new does the same each time.
    for pass in 0..288 {
        if pass % 48 == 0 {
            trial.write(&(started(pass, "t-1") + "{\"half\":"));
        }
        let before = facts(&trial.file);
        trial.pass(pass * 300);
        assert_eq!(facts(&trial.file), before, "pass {pass}");
    }
    let beside = fs::read_dir(trial.file.parent().unwrap()).unwrap();
    assert_eq!(beside.count(), 1, "nothing was put beside it");
}

/// A `codex exec` that fails exits at once: its error is found though the session has ended, for a day. A row is how long after
/// the session's end the file is read, in seconds, and the turn's error.
#[test]
fn a_session_that_ended_with_no_word_of_its_turn_still_says_the_error_for_a_day() {
    const DAY: u64 = 86_400;
    for (after, error) in [(1, Some(REFUSED)), (DAY - 1, Some(REFUSED)), (DAY, None)] {
        let mut trial = Trial::prompted();
        let gone = common::event(
            ID,
            "SessionEnd",
            "",
            T0 + 6000,
            json!({ "reason": "process_gone" }),
        );
        trial.studio.apply(&gone);
        trial.write(&failed(5, "t-1", REFUSED));
        trial.pass(6 + after);
        assert_eq!(trial.session().state, State::Ended, "{after} s after");
        assert_eq!(trial.errors(), [error], "{after} s after");
    }
}

/// The lines the file gave are in the event log, so a start gives the same session, also once Codex's file is gone.
#[test]
fn a_restart_keeps_the_end_when_the_file_is_gone() {
    let mut trial = Trial::prompted();
    trial.write(&failed(5, "t-1", REFUSED));
    let (lines, _) = trial.pass(6);
    let prompt = common::event(
        ID,
        "UserPromptSubmit",
        "/w/repo",
        T0,
        json!({ "studio_agent": "codex", "transcript_path": trial.file, "turn_id": "t-1", "prompt": "go" }),
    );
    let log = [prompt, lines[0].to_string()];
    let again = Studio::replayed(&log);
    assert_eq!(again.session(ID).unwrap().turns, trial.session().turns);
    assert_eq!(again.session(ID).unwrap().state, State::YourTurn);
    // Its session deleted for good, the line makes no new one.
    let mut subagents = Trial::prompted();
    subagents.spawns(1, "t-1", "c-a", "think");
    subagents.write(&(found(1, "c-a", "a")[0].clone() + &activity(9, "completed", "done", "a")));
    let (told, _) = subagents.pass(10);
    assert_eq!(told.len(), 2);
    for line in log[1..]
        .iter()
        .cloned()
        .chain(told.iter().map(Value::to_string))
    {
        assert!(Studio::replayed([&line]).session(ID).is_none(), "{line}");
    }
}

/// A resume can move the session to another file, which is read from its start.
#[test]
fn a_session_that_moves_to_another_file_reads_that_one_from_its_start() {
    let mut trial = Trial::prompted();
    trial.write(&failed(5, "t-1", REFUSED));
    trial.pass(6);
    trial.file.set_file_name("rollout-moved.jsonl");
    // Longer than the first, with the end where that one was read.
    let after = record(66, "response_item", json!({ "text": "x".repeat(500) }));
    trial.write(&(failed(65, "t-2", "and refused again") + &after));
    trial.hook("UserPromptSubmit", 60, "t-2", json!({ "prompt": "again" }));
    trial.pass(66);
    assert_eq!(trial.errors(), [Some(REFUSED), Some("and refused again")]);
}

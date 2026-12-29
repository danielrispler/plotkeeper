//! The read loop over a recorded log into a fake sink (danielrispler/plotkeeper#324): what it sends, when it sends it again,
//! and where its focus input comes from; where a start resumes the day files from, and how the loop reads them live
//! (spec #1072), and how the first start moves the old `events.jsonl` into them.

mod isolated_home;
use axum::body::Bytes;
use std::{
    collections::HashSet,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use studio_server::{App, Follower, Notice, ServerEffects, Sink, hook_copies, migrate, tell};
use studio_understanding::{CardStore, Effects, FakeWriter, RiskNotes};

const LOG: &str = include_str!("../../core/tests/fixtures/two-sessions.jsonl");
/// The fixture's day file.
const FIXTURE_DAY: &str = "2026-10-28.jsonl";
/// A day after the fixture's last line, the prune's clock: by the real one, the fixture's sessions
/// left the log on 2026-11-28, 30 days after it.
const NOW: u64 = 1_793_261_013_520 + 24 * 60 * 60 * 1000;
const OTHER: &str = "9e0b5f13-d72a-4c6e-b8f4-61a3c2d9e807";
const FIRST: &str = "c41d8e27-6a3f-4b90-8e15-2f7a9b0c3d64";

#[derive(Default)]
struct FakeSink {
    events: Mutex<Vec<(String, serde_json::Value)>>,
    /// The rows of the last list sent by them.
    rows: Mutex<Vec<Bytes>>,
    focused: AtomicBool,
    replayed: AtomicBool,
}

impl Sink for FakeSink {
    fn emit(&self, name: &str, payload: serde_json::Value) {
        self.events.lock().unwrap().push((name.into(), payload));
    }
    fn emit_rows(&self, name: &str, rows: &[Bytes]) {
        *self.rows.lock().unwrap() = rows.to_vec();
        let items = rows
            .iter()
            .map(|row| serde_json::from_slice::<serde_json::Value>(row).unwrap());
        self.emit(name, items.collect());
    }
    fn focused(&self) -> bool {
        self.focused.load(Ordering::Acquire)
    }
    fn replayed(&self) {
        self.replayed.store(true, Ordering::Release);
    }
}

impl FakeSink {
    /// The payloads of event `name` sent so far, then forgotten.
    fn take(&self, name: &str) -> Vec<serde_json::Value> {
        let mut events = self.events.lock().unwrap();
        let (taken, kept) = std::mem::take(&mut *events)
            .into_iter()
            .partition::<Vec<_>, _>(|(n, _)| n == name);
        *events = kept;
        drop(events);
        taken.into_iter().map(|(_, p)| p).collect()
    }
}

struct NoEffects;

impl Effects for NoEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
}

fn app(log: &Path) -> (Arc<App>, Arc<FakeSink>) {
    isolated_home::set();
    let cards = Arc::new(Mutex::new(CardStore::open_beside(log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(log).unwrap()));
    let app = App::open_with(log, cards, notes, Arc::new(FakeWriter), Arc::new(NoEffects)).unwrap();
    let sink = Arc::new(FakeSink::default());
    app.events.set(sink.clone());
    (Arc::new(app), sink)
}

/// An event log in `dir` whose one day file holds the fixture; the log and that file.
fn fixture_log(dir: &Path) -> (PathBuf, PathBuf) {
    let log = dir.join("events");
    std::fs::create_dir_all(&log).unwrap();
    let day = log.join(FIXTURE_DAY);
    std::fs::write(&day, LOG).unwrap();
    (log, day)
}

fn ids(list: &serde_json::Value) -> Vec<&str> {
    let mut ids: Vec<_> = (list.as_array().unwrap().iter())
        .map(|row| row["id"].as_str().unwrap())
        .collect();
    ids.sort();
    ids
}

#[test]
fn the_replay_sends_the_list_once_and_a_live_line_sends_it_again() {
    let dir = tempfile::tempdir().unwrap();
    let (log, day) = fixture_log(dir.path());
    let (app, sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, NOW);

    follower.pass();
    let lists = sink.take("sessions");
    // The replay's list, and the one that marks the fixture's missing transcripts.
    assert_eq!(lists.len(), 2);
    assert_eq!(ids(&lists[0]), [OTHER, FIRST]);
    assert!(sink.replayed.load(Ordering::Acquire));

    follower.pass();
    assert!(
        sink.take("sessions").is_empty(),
        "an unchanged list is not sent again"
    );

    let mut file = std::fs::OpenOptions::new().append(true).open(&day).unwrap();
    writeln!(
        file,
        r#"{{"session_id":"third","prompt_id":"p","cwd":"/nowhere","hook_event_name":"UserPromptSubmit","prompt":"Hello","studio_received_ms":1793261100000}}"#
    )
    .unwrap();
    follower.pass();
    let lists = sink.take("sessions");
    assert_eq!(lists.len(), 1);
    assert!(ids(&lists[0]).contains(&"third"));
}

/// The writer's jobs run on threads of their own: a list one sent could come before an older one of the loop's (#1718).
#[test]
fn a_row_the_writer_changed_is_sent_by_the_loop_alone_on_its_next_pass() {
    let dir = tempfile::tempdir().unwrap();
    let (log, _) = fixture_log(dir.path());
    let (app, sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, NOW);
    follower.pass();
    sink.take("sessions");
    // A change of a row with no line for the loop to read, as a writer's is.
    let renamed = serde_json::json!({
        "session_id": FIRST, "hook_event_name": "StudioRename", "studio_name": "Renamed", "studio_received_ms": NOW,
    });
    app.core().apply(&renamed.to_string());
    let effects = ServerEffects::default();
    effects.attach(&app);

    effects.list();
    assert!(sink.take("sessions").is_empty(), "not by the writer");
    follower.pass();

    let lists = sink.take("sessions");
    assert_eq!(lists.len(), 1);
    let mut rows = lists[0].as_array().unwrap().iter();
    let row = rows.find(|row| row["id"] == FIRST).unwrap();
    assert_eq!(row["name"], "Renamed");
}

/// The list is megabytes, and each line of the log can change it: a row that did not change is not written again (#1718).
#[test]
fn the_rows_that_did_not_change_are_sent_from_the_same_memory() {
    let dir = tempfile::tempdir().unwrap();
    let (log, _) = fixture_log(dir.path());
    let (app, sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, NOW);
    // The second pass writes to today's file that the fixture's sessions ended, and the third reads it.
    for _ in 0..3 {
        follower.pass();
    }
    let before = sink.rows.lock().unwrap().clone();
    let now = studio_understanding::millis();
    let prompt = serde_json::json!({
        "session_id": "third", "prompt_id": "p", "cwd": "/nowhere", "hook_event_name": "UserPromptSubmit", "prompt": "Hello",
        "studio_received_ms": now,
    });
    let day = format!("{}.jsonl", studio_workbench::clock::utc_date(now));
    let mut file = (std::fs::OpenOptions::new().create(true).append(true))
        .open(log.join(day))
        .unwrap();
    writeln!(file, "{prompt}").unwrap();

    follower.pass();

    let after = sink.rows.lock().unwrap().clone();
    let addresses =
        |rows: &[Bytes]| -> HashSet<_> { rows.iter().map(|row| row.as_ptr()).collect() };
    assert_eq!((before.len(), after.len()), (2, 3));
    assert!(addresses(&before).is_subset(&addresses(&after)));
}

struct NoPage;

impl studio_server::api::Page for NoPage {
    fn focus(&self, _: bool) {}
}

/// Clear landed's commit (#1523): one line of the log, which takes the session off the list at once, after a restart
/// from the saved state, and after one that reads the whole log.
#[test]
fn a_cleared_session_is_sent_off_the_list_live_and_after_each_kind_of_restart() {
    isolated_home::set();
    let log = studio_hook::event_log(&std::env::home_dir().unwrap());
    std::fs::create_dir_all(&log).unwrap();
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let line = serde_json::json!({
        "session_id": "s1", "cwd": "/nowhere", "hook_event_name": "SessionStart", "studio_received_ms": now,
    });
    studio_server::append(&[line]).unwrap();
    let lines = || -> Vec<serde_json::Value> {
        let files = studio_hook::day_files(&log).unwrap().into_iter();
        let text: String = files.map(|f| std::fs::read_to_string(f).unwrap()).collect();
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    };
    let last_sent = |sink: &FakeSink| {
        let list = sink.take("sessions").pop().unwrap();
        let rows = list.as_array().unwrap().iter();
        rows.map(|row| {
            (
                row["id"].as_str().unwrap().to_owned(),
                row["off_list"].clone(),
            )
        })
        .collect::<Vec<_>>()
    };
    let state = studio_hook::state_file(&log);
    let first_pass = |follower: &mut Follower| first_pass(follower, &state);
    let (live, sink) = app(&log);
    let mut follower = Follower::start_at(&live, &log, now);
    first_pass(&mut follower);
    assert_eq!(last_sent(&sink), [("s1".to_owned(), false.into())]);

    let args = serde_json::json!({ "id": "s1", "lastEventAt": now });
    studio_server::api::call(&live, &NoPage, "clear_session", args).unwrap();
    let written = lines();
    assert_eq!(written.len(), 2, "one line");
    assert_eq!(written[1]["hook_event_name"], "StudioClear");
    assert_eq!(written[1]["session_id"], "s1");
    assert_eq!(
        written[1]["studio_last_event_at"], now,
        "as the page saw it"
    );
    follower.pass();
    let cleared = [("s1".to_owned(), true.into())];
    assert_eq!(last_sent(&sink), cleared);

    for (start, whole_log) in [
        ("a state from before the clear", false),
        ("a state that holds it", false),
        ("no state", true),
    ] {
        if whole_log {
            std::fs::remove_file(&state).unwrap();
        }
        assert_ne!(state.exists(), whole_log, "{start}");
        let (again, sink) = app(&log);
        first_pass(&mut Follower::start_at(&again, &log, now));
        assert_eq!(last_sent(&sink), cleared, "{start}");
    }
}

/// A start's first pass. The start saves `state` on a thread: the next one must not meet the state of the start before,
/// nor race its save.
fn first_pass(follower: &mut Follower, state: &Path) {
    let written_at = || std::fs::metadata(state).and_then(|state| state.modified());
    let before = written_at().ok();
    follower.pass();
    wait_for("no state saved", || written_at().ok() != before);
}

/// Each row's id and state.
type Rows = Vec<(String, String)>;

/// What a page has when `list` is read and sent alike, and `hidden` are the hidden sessions, read and counted.
fn both(
    list: &[&(String, String)],
    hidden: &[&(String, String)],
) -> ([Option<Rows>; 2], Vec<String>, Option<u64>) {
    let list: Rows = list.iter().map(|row| (*row).clone()).collect();
    let ids = hidden.iter().map(|(id, _)| id.clone()).collect();
    (
        [Some(list.clone()), Some(list)],
        ids,
        Some(hidden.len() as u64),
    )
}

/// Hide, then Unhide (#1536), each one line of the log: the hidden session is out of the list and in the Hidden view's
/// reply, live and after a restart, and an unhide or a start of its own puts it back.
#[test]
fn a_hidden_session_is_in_the_hidden_view_until_it_is_unhidden_or_starts_across_restarts() {
    isolated_home::set();
    let log = studio_hook::event_log(&std::env::home_dir().unwrap());
    std::fs::create_dir_all(&log).unwrap();
    let state = studio_hook::state_file(&log);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let write = |session: &str, name: &str, prompt: &str| {
        let line = serde_json::json!({
            "session_id": session, "cwd": "/nowhere", "hook_event_name": name, "prompt": prompt, "prompt_id": "p-1",
            "studio_received_ms": now,
        });
        studio_server::append(&[line]).unwrap();
    };
    write("s1", "SessionStart", "");
    write("s1", "UserPromptSubmit", "Stop sending the deleted shapes");
    write("s1", "SessionEnd", "");
    write("s2", "SessionStart", "");
    // A call as the page makes it; one that fails replies nothing.
    let call = |app: &Arc<App>, name: &str, args: serde_json::Value| {
        studio_server::api::call(app, &NoPage, name, args).ok()
    };
    let rows = |list: &serde_json::Value| -> Rows {
        let word = |row: &serde_json::Value, key: &str| row[key].as_str().unwrap().to_owned();
        let mut rows: Vec<_> = (list.as_array().into_iter().flatten())
            .map(|row| (word(row, "id"), word(row, "state")))
            .collect();
        rows.sort();
        rows
    };
    let row = |id: &str, state: &str| (id.to_owned(), state.to_owned());
    let (s1, s2) = (row("s1", "ended"), row("s2", "your_turn"));
    // The rows of the Hidden view, which a page asks for.
    let hidden = |app: &Arc<App>| {
        let args = serde_json::json!({ "query": "", "view": "hidden", "before": null });
        call(app, "history", args).unwrap()["rows"].take()
    };
    // The list as a page that opens reads it and as the stream last sent it, then the hidden sessions as a page reads them and
    // how many the stream last said there are.
    let shown = |app: &Arc<App>, sink: &FakeSink| {
        let read = call(app, "sessions", serde_json::json!({}));
        let sent = sink.take("sessions").pop();
        let ids = (hidden(app).as_array().unwrap().iter())
            .map(|row| row["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        let count = sink.take("history").pop();
        (
            [read, sent].map(|list| list.map(|l| rows(&l))),
            ids,
            count.and_then(|counts| counts["hidden"].as_u64()),
        )
    };

    let (live, sink) = app(&log);
    let mut follower = Follower::start_at(&live, &log, now);
    first_pass(&mut follower, &state);
    assert_eq!(shown(&live, &sink), both(&[&s1, &s2], &[]));
    call(&live, "delete_session", serde_json::json!({ "id": "s1" }));
    follower.pass();
    assert_eq!(shown(&live, &sink), both(&[&s2], &[&s1]), "hidden");
    let name = hidden(&live)[0]["name"].take();
    assert_eq!(name, "Stop sending the deleted shapes", "its first prompt");
    // Another line's pass looks at both again.
    write("s2", "SessionStart", "");
    follower.pass();
    assert_eq!(
        sink.take("history"),
        Vec::<serde_json::Value>::new(),
        "unchanged"
    );

    let (live, sink) = app(&log);
    let mut follower = Follower::start_at(&live, &log, now);
    first_pass(&mut follower, &state);
    assert_eq!(shown(&live, &sink), both(&[&s2], &[&s1]), "a restart");
    call(&live, "unhide_session", serde_json::json!({ "id": "s1" }));
    let lines = studio_hook::day_lines(&log).unwrap();
    let last: serde_json::Value = serde_json::from_str(lines.last().unwrap()).unwrap();
    assert_eq!(last["hook_event_name"], "StudioUnhide");
    follower.pass();
    assert_eq!(shown(&live, &sink), both(&[&s1, &s2], &[]), "unhidden");
    for (start, whole_log) in [
        ("a state from before the unhide", false),
        ("a state that holds it", false),
        ("no state", true),
    ] {
        if whole_log {
            std::fs::remove_file(&state).unwrap();
        }
        let (again, sink) = app(&log);
        first_pass(&mut Follower::start_at(&again, &log, now), &state);
        assert_eq!(shown(&again, &sink), both(&[&s1, &s2], &[]), "{start}");
    }

    let (live, sink) = app(&log);
    let mut follower = Follower::start_at(&live, &log, now);
    first_pass(&mut follower, &state);
    call(&live, "delete_session", serde_json::json!({ "id": "s1" }));
    follower.pass();
    assert_eq!(shown(&live, &sink), both(&[&s2], &[&s1]), "hidden again");
    write("s1", "SessionStart", "");
    follower.pass();
    let back = row("s1", "your_turn");
    assert_eq!(
        shown(&live, &sink),
        both(&[&back, &s2], &[]),
        "started again"
    );
}

/// A hidden session's task is not looked up, and the first lookup drops what was found of it; its unhide looks it up again,
/// so a landed one is back as landed (#1536).
#[test]
fn an_unhide_looks_its_sessions_task_up_again() {
    isolated_home::set();
    let log = studio_hook::event_log(&std::env::home_dir().unwrap());
    std::fs::create_dir_all(&log).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let task = dir.path().join(".claude/worktrees/task");
    std::fs::create_dir_all(&task).unwrap();
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let (app, _sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, now);
    let mut take = |name: &str| {
        let line = serde_json::json!({
            "session_id": "s1", "cwd": task, "hook_event_name": name, "studio_received_ms": now,
        });
        studio_server::append(&[line]).unwrap();
        follower.pass();
    };
    let found = || app.core().task_facts("s1").is_some();
    take("SessionStart");
    take("SessionEnd");
    studio_server::refresh_landed(&app, None);
    wait_for("the listed session's task is not looked up", found);
    take("StudioDelete");
    studio_server::refresh_landed(&app, None);
    wait_for("the hidden session's task is still known", || !found());
    take("StudioUnhide");
    wait_for("the unhidden session's task is not looked up", found);
}

#[test]
fn version_changes_are_logged_without_sending_the_page_a_notice() {
    struct Warnings(Mutex<Vec<String>>);
    impl log::Log for Warnings {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            studio_server::logged(metadata)
        }
        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata()) && record.level() == log::Level::Warn {
                self.0.lock().unwrap().push(record.args().to_string());
            }
        }
        fn flush(&self) {}
    }
    static WARNINGS: Warnings = Warnings(Mutex::new(Vec::new()));
    log::set_logger(&WARNINGS).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    let dir = tempfile::tempdir().unwrap();
    // Unix only: the server asks the login shell for agy's version only on Unix.
    #[cfg(unix)]
    {
        let shell = studio_test_support::fake(
            dir.path(),
            "login",
            &studio_test_support::Behaviour {
                stdout: "agy-test-version".into(),
                ..Default::default()
            },
        );
        // SAFETY: nextest runs this test in its own process, before any worker threads start.
        unsafe { std::env::set_var("SHELL", shell) };
    }
    let (log, day) = fixture_log(dir.path());
    let (app, sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, NOW);
    follower.pass();
    let transcript = dir.path().join("session.jsonl");
    std::fs::write(&transcript, r#"{"version":"2.0"}"#).unwrap();
    std::fs::write(dir.path().join("claude-versions.txt"), "1 1.0\n").unwrap();
    #[allow(
        clippy::single_element_loop,
        reason = "on Windows the agy row is gone and one row is left"
    )]
    for (stop, expected) in [
        (
            serde_json::json!({"session_id":"claude", "hook_event_name":"Stop",
            "transcript_path":transcript, "studio_received_ms":NOW}),
            "Claude Code changed from 1.0 to 2.0",
        ),
        // Unix only: Windows has no agy version probe.
        #[cfg(unix)]
        (
            serde_json::json!({"conversationId":"agy", "hookEventName":"Stop",
            "cwd":"/nowhere", "studio_received_ms":NOW}),
            "agy is agy-test-version",
        ),
    ] {
        append(&day, &format!("{stop}\n"));
        follower.pass();
        let warnings = std::mem::take(&mut *WARNINGS.0.lock().unwrap());
        assert!(
            warnings.iter().any(|line| line.starts_with(expected)),
            "{expected}: {warnings:?}"
        );
    }
    assert_eq!(sink.take("notice"), Vec::<serde_json::Value>::new());
}

/// A warm Windows start checks the process against its first hook observation even when a later
/// hook with the same pid was already in the saved prefix.
#[cfg(windows)]
#[test]
fn the_read_loop_ends_a_reused_pid_and_keeps_a_resumed_process_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("events");
    std::fs::create_dir(&log).unwrap();
    let now = studio_workbench::clock::now_ms();
    let file = format!("{}.jsonl", studio_workbench::clock::utc_date(now));
    let pid = std::process::id();
    let mut cached = studio_core::Studio::default();
    cached.next_file(&file);
    for (session, seen, agent) in [
        ("reused", now - DAY_MS, pid),
        ("resumed", now - DAY_MS, pid + 1),
        ("resumed", now, pid),
        ("reused", now, pid),
    ] {
        let line = serde_json::json!({ "session_id": session, "hook_event_name": "SessionStart",
            "studio_pid": agent, "studio_received_ms": seen })
        .to_string();
        append(&log.join(&file), &format!("{line}\n"));
        cached.replay(&line);
    }
    studio_server::save_state(&log, &cached.save());
    let (app, _sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, now);
    follower.pass(); // Finish replay.
    follower.pass(); // Write the synthetic ends.
    let ends: Vec<_> = studio_hook::day_lines(&log)
        .unwrap()
        .iter()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|line| line["reason"] == "process_gone")
        .map(|line| line["session_id"].clone())
        .collect();
    assert_eq!(ends, ["reused"]);
}

/// A turn's kept files (#1082), as `turn-files.jsonl` holds them, of a turn that ended at `at`.
fn kept(turn: usize, at: u64) -> String {
    let kept = studio_core::KeptTurnFiles {
        session_id: "s".into(),
        turn,
        at,
        trees: [("/r".to_string(), ("a".to_string(), Some("b".to_string())))].into(),
        files: studio_core::TurnFiles::default(),
    };
    serde_json::to_string(&kept).unwrap()
}

/// A start keeps every turn's kept files, whatever their age (#1522), and drops only a line that does not parse, before
/// it appends any.
#[test]
fn a_start_keeps_every_turns_kept_files_and_drops_a_torn_last_line() {
    const WEEK: u64 = 7 * 24 * 60 * 60 * 1000;
    let (recent, old) = (kept(1, NOW - WEEK), kept(0, NOW - 60 * WEEK));
    let whole = format!("{old}\n{recent}\n");
    for (row, before) in [
        ("kept", whole.clone().into_bytes()),
        // A start after a crash mid-append: the next append must not run onto the torn line.
        (
            "torn",
            format!("{whole}{{\"session_id\":\"s\",\"tu").into_bytes(),
        ),
        (
            "torn inside a character",
            [whole.as_bytes(), b"{\"session_id\":\"\xd7"].concat(),
        ),
        ("only its newline missing", whole.trim_end().into()),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (log, _) = fixture_log(dir.path());
        let file = dir.path().join("turn-files.jsonl");
        std::fs::write(&file, before).unwrap();
        let (app, _sink) = app(&log);
        Follower::start_at(&app, &log, NOW).pass();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), whole, "{row}");
    }
}

#[test]
fn a_finished_turn_is_seen_only_when_the_page_sees_its_session() {
    let dir = tempfile::tempdir().unwrap();
    let (log, day) = fixture_log(dir.path());
    let (app, sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, NOW);
    follower.pass();
    studio_server::select(&app, Some(FIRST.into())).unwrap();
    let mut file = std::fs::OpenOptions::new().append(true).open(&day).unwrap();
    writeln!(
        file,
        r#"{{"session_id":"{FIRST}","prompt_id":"e2a7c9d1-3f5b-4a8e-9c6d-0b1a2f3e4d5c","cwd":"/nowhere","hook_event_name":"Stop","last_assistant_message":"Done.","studio_received_ms":1793261100000}}"#
    )
    .unwrap();
    let unseen = |sink: &FakeSink| {
        let lists = sink.take("sessions");
        let last = lists.last().cloned().expect("the list was sent");
        let row = (last.as_array().unwrap().iter())
            .find(|row| row["id"] == FIRST)
            .cloned()
            .unwrap();
        row["unseen"].as_bool().unwrap()
    };
    // Selected in a focused window, the read loop no longer sees it on its own (#1019, "The read point").
    sink.focused.store(true, Ordering::Release);
    follower.pass();
    assert!(unseen(&sink), "selected and focused: the turn stays unseen");
    studio_server::see_session(&app, OTHER.into());
    assert!(
        app.core().session(FIRST).unwrap().unseen,
        "seeing another session does not see the selected one"
    );
    let kept = || app.cards().facts().seen_at.get(FIRST).copied();
    assert_eq!(kept(), None);
    studio_server::see_session(&app, FIRST.into());
    follower.pass();
    assert!(!unseen(&sink), "the page saw it: the turn is seen");
    // Kept for the next start by when the turn started (#1528), which `core/tests/unseen.rs` reads back.
    let started = app.core().session(FIRST).unwrap().turns[0].started_at;
    assert_eq!(kept(), Some(started));
}

#[test]
fn a_due_notice_goes_to_the_page_as_an_event_only_while_it_is_unfocused() {
    let dir = tempfile::tempdir().unwrap();
    let (log, _) = fixture_log(dir.path());
    let (app, sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, NOW);
    follower.pass();
    sink.take("notification");
    tell(&app, Notice::Titled("A card is ready"), FIRST, None);
    // Notices wait 3 seconds to be combined.
    std::thread::sleep(std::time::Duration::from_millis(3200));
    follower.pass();
    let sent = sink.take("notification");
    assert_eq!(sent.len(), 1, "no tab is focused: the page is told");
    assert_eq!(sent[0]["title"], "A card is ready");
    // Its session, so that pressing it selects that session (spec #873).
    assert_eq!(sent[0]["session"], FIRST);

    sink.focused.store(true, Ordering::Release);
    tell(&app, Notice::Titled("Another"), FIRST, None);
    std::thread::sleep(std::time::Duration::from_millis(3200));
    follower.pass();
    assert!(
        sink.take("notification").is_empty(),
        "a focused tab looks at the page itself"
    );
}

/// A cleared session says nothing until its next prompt (#1524), and a hidden one until it is unhidden (#1536).
#[test]
fn a_cleared_or_hidden_session_is_left_out_of_the_notices_until_it_is_back_in_the_list() {
    isolated_home::set();
    let log = studio_hook::event_log(&std::env::home_dir().unwrap());
    std::fs::create_dir_all(&log).unwrap();
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let write = |session: &str, name: &str| {
        let line = serde_json::json!({
            "session_id": session, "cwd": "/nowhere", "hook_event_name": name, "prompt": "Go on.", "prompt_id": "p-1",
            "studio_received_ms": now,
        });
        studio_server::append(&[line]).unwrap();
    };
    write("s1", "SessionStart");
    write("s2", "SessionStart");
    let (app, sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, now);
    follower.pass();
    // Two notices, one of them on s1, told after its line `name`.
    let mut told_after = |name: &str| {
        write("s1", name);
        follower.pass();
        sink.take("notification");
        for session in ["s1", "s2"] {
            tell(&app, Notice::Titled("A command waits"), session, None);
        }
        // Notices wait 3 seconds to be combined.
        std::thread::sleep(std::time::Duration::from_millis(3200));
        follower.pass();
        let sent = sink.take("notification");
        assert_eq!(sent.len(), 1, "{name}");
        sent[0]["session"].clone()
    };
    // One notice names its session, a combined one none.
    assert_eq!(told_after("StudioClear"), "s2");
    assert_eq!(told_after("UserPromptSubmit"), serde_json::Value::Null);
    assert_eq!(told_after("StudioDelete"), "s2");
    assert_eq!(told_after("StudioUnhide"), serde_json::Value::Null);
}

const MIDNIGHT: u64 = 1_796_169_600_000; // 2026-12-02T00:00:00Z
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const HOUR: u64 = 60 * 60 * 1000;

/// A prompt line of session `session`, its prompt `prompt`, at `ms`.
fn prompt(session: &str, prompt: &str, ms: u64) -> String {
    let line = serde_json::json!({
        "session_id": session, "prompt_id": prompt, "cwd": "/nowhere", "hook_event_name": "UserPromptSubmit",
        "prompt": prompt, "studio_received_ms": ms,
    });
    format!("{line}\n")
}

fn append(file: &Path, text: &str) {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

/// Each session's turns, sessions by id, each turn `session/prompt`.
fn turns(app: &App) -> Vec<String> {
    let core = app.core();
    let mut sessions = core.sessions();
    sessions.sort_by(|a, b| a.agent.id.cmp(&b.agent.id));
    let turns = (sessions.iter())
        .flat_map(|s| (s.turns.iter()).map(|t| format!("{}/{}", s.agent.id, t.prompt)))
        .collect();
    drop(core);
    turns
}

/// A line of the log from before the day files: a prompt of session `s`, `prompt` also its id, at `ms` when it is
/// dated, and with a `bashEditDiff` the trim leaves out.
fn old_line(prompt: &str, ms: Option<u64>) -> String {
    let mut line = serde_json::json!({
        "session_id": "s", "prompt_id": prompt, "cwd": "/nowhere", "hook_event_name": "UserPromptSubmit",
        "prompt": prompt, "tool_response": { "bashEditDiff": "-a\n+b" },
    });
    if let Some(ms) = ms {
        line["studio_received_ms"] = ms.into();
    }
    format!("{line}\n")
}

/// Every file in the log's folder, in read order, with its lines' prompts; a file there that is no day file fails.
fn day_prompts(log: &Path) -> Vec<(String, Vec<String>)> {
    let all = std::fs::read_dir(log).map_or(0, Iterator::count);
    let files = studio_hook::day_files(log).unwrap();
    assert_eq!(files.len(), all, "a file that is no day file in {log:?}");
    (files.iter())
        .map(|file| {
            let text = std::fs::read_to_string(file).unwrap();
            let prompts = (text.lines())
                .map(|l| {
                    serde_json::from_str::<serde_json::Value>(l).unwrap()["prompt"]
                        .as_str()
                        .unwrap()
                        .to_owned()
                })
                .collect();
            (
                file.file_name().unwrap().to_string_lossy().into_owned(),
                prompts,
            )
        })
        .collect()
}

/// How the log changes between two starts.
enum Change {
    /// Its first day file is emptied, so a read from its start finds no `old`, and `new` is appended to its second.
    EmptyFirst,
    /// `new` is appended to its second day file.
    AppendNew,
    /// Its second day file, where the state stops, holds only `new`: shorter than the state's position.
    ShortenSecond,
    /// Its second day file is deleted and a third holds `new`.
    DeleteSecond,
    /// Its first day file is emptied, `new` is appended to its second, and the state's bytes are made these.
    State(fn(&[u8]) -> Vec<u8>),
}

/// What the data folder holds before a start.
enum Before<'a> {
    /// The state a start before saved, the log changed since.
    Saved(Change),
    /// The log from before the day files, `events.jsonl`, with its lines' prompts and times, a time missing on an undated
    /// line, and that time's state and archive.
    OldLog(&'a [(&'a str, Option<u64>)]),
    /// A migration stopped in its second step: `events/legacy.jsonl` holds these lines, the first day's migrated part in
    /// `events/migrating/` its first line, untrimmed, and the last day's live file `live`, which a hook appended after
    /// the first step. While the start runs, a hook holds the log's lock and appends `late`.
    Stopped(&'a [(&'a str, u64)]),
    /// A migration stopped while it moved its parts in: `legacy.jsonl` is deleted, the first day's migrated part of these
    /// lines is moved in, each later day's is still in `events/migrating/`, and the old state is still there.
    Placing(&'a [(&'a str, u64)]),
    /// A start at the same moment, `today`, migrated an old log of the first lines, which set its state aside; then a hook
    /// appended `live` to 2026-12-02's live file, and a hook still running the old binary wrote the old log again, of the second lines, with a state and an archive.
    Again(&'a [(&'a str, Option<u64>)], &'a [(&'a str, Option<u64>)]),
    /// The old log, `plotkeeper-answer` missing beside plotkeeper.
    OldHooks,
}

/// What a start does.
enum Then<'a> {
    /// Reads these turns, each `session/prompt`.
    Reads(&'a [&'a str]),
    /// Moves the old log into these day files, each with its lines' prompts, trimmed, deletes `events.jsonl`, the state
    /// and the archive, says so in one line, and reads these turns.
    Migrates(&'a [(&'a str, &'a [&'a str])], &'a [&'a str]),
    /// Stops before the migration, naming the missing binary, with `events.jsonl` untouched.
    Stops,
}

/// A start runs the migration, when the old log is there, and then takes the state the start before it saved when its
/// day file is there to its position, and reads on from there, never from byte 0; a prune that deleted an older day
/// changes nothing of that (the slow restarts, spec #1072). A state whose day file is gone or shorter, of the old
/// format or that does not parse, is refused and the log is read in full. A state it refuses, or that the migration
/// finds, is kept beside the log, byte for byte (#1522). The migration moves the old log into migrated parts by its lines'
/// days, trimmed, takes the lock only to set the old log aside, so a hook holding it never stops it, finishes one that
/// stopped midway, and does not run while the hooks' copies are not this build's.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one row per case: the table reads as one"
)]
fn a_start_resumes_from_the_saved_state_when_its_day_file_holds_its_position() {
    use Before::{Again, OldHooks, OldLog, Placing, Saved, Stopped};
    use Then::{Migrates, Reads, Stops};
    let first_start = MIDNIGHT - 12 * DAY_MS + DAY_MS / 2; // 2026-11-20T12:00Z
    let after_prune = MIDNIGHT + 3 * DAY_MS + DAY_MS / 2; // 2026-12-05T12:00Z
    let today = MIDNIGHT + DAY_MS / 2; // 2026-12-02T12:00Z
    let (nov30, dec1, dec2) = (MIDNIGHT - 2 * DAY_MS, MIDNIGHT - DAY_MS, MIDNIGHT);
    let cases = [
        (
            "a plain start resumes",
            Saved(Change::EmptyFirst),
            first_start,
            Reads(&["kept/p1", "new/p1", "old/p1"]),
        ),
        (
            "a start after a prune resumes",
            Saved(Change::AppendNew),
            after_prune,
            Reads(&["kept/p1", "new/p1", "old/p1"]),
        ),
        (
            "a shorter day file is refused",
            Saved(Change::ShortenSecond),
            first_start,
            Reads(&["new/p1", "old/p1"]),
        ),
        (
            "a deleted day file is refused",
            Saved(Change::DeleteSecond),
            first_start,
            Reads(&["new/p1", "old/p1"]),
        ),
        (
            "the old format is refused",
            Saved(Change::State(|state| {
                let body = state.iter().position(|b| *b == b'\n').unwrap();
                [b"studio-state 14", &state[body..]].concat()
            })),
            first_start,
            Reads(&["kept/p1", "new/p1"]),
        ),
        (
            "a state cut short is refused",
            Saved(Change::State(|state| state[..state.len() / 2].to_vec())),
            first_start,
            Reads(&["kept/p1", "new/p1"]),
        ),
        (
            "a state with no header is refused",
            Saved(Change::State(|_| b"studio-state 1".to_vec())),
            first_start,
            Reads(&["kept/p1", "new/p1"]),
        ),
        (
            "the old log of three days moves into three migrated parts",
            OldLog(&[
                ("p1", Some(nov30 + HOUR)),
                ("p2", Some(dec1 + HOUR)),
                ("p3", Some(dec1 + 2 * HOUR)),
                ("p4", Some(dec2 + HOUR)),
            ]),
            today,
            Migrates(
                &[
                    ("2026-11-30.migrated.jsonl", &["p1"]),
                    ("2026-12-01.migrated.jsonl", &["p2", "p3"]),
                    ("2026-12-02.migrated.jsonl", &["p4"]),
                ],
                &["s/p1", "s/p2", "s/p3", "s/p4"],
            ),
        ),
        (
            "an undated line goes with the line before, a leading one with the first dated",
            OldLog(&[
                ("p1", None),
                ("p2", Some(nov30 + HOUR)),
                ("p3", None),
                ("p4", Some(dec1 + HOUR)),
                ("p5", None),
            ]),
            today,
            Migrates(
                &[
                    ("2026-11-30.migrated.jsonl", &["p1", "p2", "p3"]),
                    ("2026-12-01.migrated.jsonl", &["p4", "p5"]),
                ],
                &["s/p1", "s/p2", "s/p3", "s/p4", "s/p5"],
            ),
        ),
        (
            "an old log with no dated line goes to today",
            OldLog(&[("p1", None), ("p2", None)]),
            today,
            Migrates(
                &[("2026-12-02.migrated.jsonl", &["p1", "p2"])],
                &["s/p1", "s/p2"],
            ),
        ),
        (
            "a migration stopped midway finishes, a hook's lines read after it",
            Stopped(&[
                ("p1", nov30 + HOUR),
                ("p2", dec1 + HOUR),
                ("p3", dec2 + HOUR),
            ]),
            today,
            Migrates(
                &[
                    ("2026-11-30.migrated.jsonl", &["p1"]),
                    ("2026-12-01.migrated.jsonl", &["p2"]),
                    ("2026-12-02.migrated.jsonl", &["p3"]),
                    ("2026-12-02.jsonl", &["live", "late"]),
                ],
                &["s/p1", "s/p2", "s/p3", "s/live", "s/late"],
            ),
        ),
        (
            "a migration stopped while it moved its parts in moves the rest",
            Placing(&[
                ("p1", nov30 + HOUR),
                ("p2", dec1 + HOUR),
                ("p3", dec2 + HOUR),
            ]),
            today,
            Migrates(
                &[
                    ("2026-11-30.migrated.jsonl", &["p1"]),
                    ("2026-12-01.migrated.jsonl", &["p2"]),
                    ("2026-12-02.migrated.jsonl", &["p3"]),
                ],
                &["s/p1", "s/p2", "s/p3"],
            ),
        ),
        (
            "a second migration adds to the parts of the first, and its state takes no name of the first's",
            Again(
                &[("a", Some(dec2 + HOUR)), ("b", Some(dec2 + 2 * HOUR))],
                &[("late", Some(dec2 + 4 * HOUR))],
            ),
            today,
            Migrates(
                &[
                    ("2026-12-02.migrated.jsonl", &["a", "b", "late"]),
                    ("2026-12-02.jsonl", &["live"]),
                ],
                &["s/a", "s/b", "s/late", "s/live"],
            ),
        ),
        ("old hooks stop the migration", OldHooks, today, Stops),
    ];
    for (name, before, now, then) in cases {
        start(name, &before, now, then);
    }
}

/// A start of `name` at `now`, in Unix milliseconds, on a data folder that holds `before`, and what it does, `then`.
fn start(name: &str, before: &Before, now: u64, then: Then) {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("events");
    let (old, state) = (studio_hook::old_log(&log), studio_hook::state_file(&log));
    let archive = dir.path().join("events-archive.jsonl");
    let (copies, held) = make(dir.path(), before);
    let old_text = std::fs::read(&old).ok();
    let mut kept = backups(dir.path());
    let taken = matches!(
        before,
        Before::Saved(Change::EmptyFirst | Change::AppendNew)
    );
    if let Some(state) = std::fs::read(&state).ok().filter(|_| !taken) {
        let head = String::from_utf8_lossy(&state);
        let format = head.split_once('\n').map(|(head, _)| &head[13..]);
        kept.push((format.unwrap_or("unknown").to_owned(), state.clone()));
    }

    let migrating = {
        let log = log.clone();
        std::thread::spawn(move || {
            let mut said = Vec::new();
            let done = migrate::migrate(&log, copies, now, &mut said);
            (done, String::from_utf8(said).unwrap())
        })
    };
    if held.is_some() {
        append(
            &log.join("2026-12-02.jsonl"),
            &prompt("s", "late", MIDNIGHT + 3 * HOUR),
        );
    }
    // A hook waits 1 s for the lock at most.
    let began = std::time::Instant::now();
    while !migrating.is_finished() && began.elapsed() < std::time::Duration::from_secs(1) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let finished = migrating.is_finished();
    drop(held);
    assert!(finished, "{name}: the migration waited on a hook's lock");
    let (done, said) = migrating.join().unwrap();

    let reads = match then {
        Then::Stops => {
            let line = done.unwrap_err();
            assert!(
                line.contains(studio_hook::HOOK_BINARIES[1]),
                "{name}: {line}"
            );
            assert_eq!(
                std::fs::read(&old).ok(),
                old_text,
                "{name}: events.jsonl touched"
            );
            assert_eq!(day_prompts(&log), [], "{name}");
            assert!(state.exists(), "{name}: the state moved");
            return;
        }
        Then::Reads(reads) => {
            done.unwrap();
            assert_eq!(said, "", "{name}");
            reads
        }
        Then::Migrates(files, reads) => {
            done.unwrap();
            assert_eq!(said.lines().count(), 1, "{name}: {said}");
            let expected: Vec<(String, Vec<String>)> = (files.iter())
                .map(|(f, p)| (f.to_string(), p.iter().map(ToString::to_string).collect()))
                .collect();
            assert_eq!(day_prompts(&log), expected, "{name}");
            for file in studio_hook::day_files(&log).unwrap() {
                let text = std::fs::read_to_string(&file).unwrap();
                assert!(!text.contains("bashEditDiff"), "{name}: {file:?} untrimmed");
            }
            for gone in [&old, &state, &archive] {
                assert!(!gone.exists(), "{name}: {gone:?} is still there");
            }
            reads
        }
    };

    let (app, _sink) = app(&log);
    Follower::start_at(&app, &log, now).pass();

    assert_eq!(turns(&app), reads, "{name}");
    assert_eq!(backups(dir.path()), kept, "{name}");
    if matches!(before, Before::Saved(Change::AppendNew)) {
        wait_for("the prune left the old day", || {
            !log.join("2026-11-01.jsonl").exists()
        });
    }
}

/// The states set aside in the data folder `data`, oldest first, each with the format its name gives.
fn backups(data: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found: Vec<(u64, String, Vec<u8>)> = std::fs::read_dir(data)
        .unwrap()
        .filter_map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_name()?.to_str()?;
            let name = name.strip_prefix("studio-state.format-")?;
            let (format, ms) = name.strip_suffix(".json")?.split_once('.')?;
            let bytes = std::fs::read(&path).unwrap();
            Some((ms.parse().unwrap(), format.to_owned(), bytes))
        })
        .collect();
    found.sort();
    (found.into_iter())
        .map(|(_, format, bytes)| (format, bytes))
        .collect()
}

/// Makes the data folder `data` hold `before`; returns what the start knows of the hooks' copies, and the lock a hook
/// holds while the start runs, if one does.
fn make(data: &Path, before: &Before) -> (Result<(), String>, Option<std::fs::File>) {
    let log = data.join("events");
    match before {
        Before::Saved(change) => saved(&log, change),
        Before::OldLog(lines) => old_log(&log, lines),
        Before::OldHooks => {
            old_log(&log, &[("p1", Some(MIDNIGHT + HOUR))]);
            let beside = data.join("beside");
            std::fs::create_dir_all(&beside).unwrap();
            std::fs::write(beside.join(studio_hook::HOOK_BINARIES[0]), "hook").unwrap();
            let done = hook_copies::refresh(&beside, &data.join("bin")).unwrap();
            return (
                hook_copies::missing(&done, &beside).map_or(Ok(()), Err),
                None,
            );
        }
        Before::Stopped(lines) => {
            std::fs::create_dir_all(&log).unwrap();
            let text = lines.iter().map(|(p, ms)| old_line(p, Some(*ms)));
            std::fs::write(log.join("legacy.jsonl"), text.collect::<String>()).unwrap();
            let (first, ms) = lines[0];
            let staging = studio_hook::staging_dir(&log);
            std::fs::create_dir(&staging).unwrap();
            std::fs::write(
                staging.join("2026-11-30.migrated.jsonl"),
                old_line(first, Some(ms)),
            )
            .unwrap();
            append(
                &log.join("2026-12-02.jsonl"),
                &prompt("s", "live", MIDNIGHT + 2 * HOUR),
            );
            // The lock alone, as a hook holds it.
            let lock = std::fs::File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(studio_hook::lock_file(&log))
                .unwrap();
            lock.lock().unwrap();
            return (Ok(()), Some(lock));
        }
        Before::Placing(lines) => {
            let staging = studio_hook::staging_dir(&log);
            std::fs::create_dir_all(&staging).unwrap();
            for (i, (p, ms)) in lines.iter().enumerate() {
                let part = format!("{}.migrated.jsonl", studio_workbench::clock::utc_date(*ms));
                let folder = if i == 0 { &log } else { &staging };
                append(&folder.join(part), &prompt("s", p, *ms));
            }
            std::fs::write(studio_hook::state_file(&log), "studio-state 15\n{}").unwrap();
        }
        Before::Again(first, then) => {
            old_log(&log, first);
            migrate::migrate(&log, Ok(()), MIDNIGHT + DAY_MS / 2, &mut Vec::new()).unwrap();
            append(
                &log.join("2026-12-02.jsonl"),
                &prompt("s", "live", MIDNIGHT + 3 * HOUR),
            );
            old_log(&log, then);
        }
    }
    (Ok(()), None)
}

/// The log from before the day files beside `log`, `events.jsonl`, of `lines`, with a state and an archive of its time.
fn old_log(log: &Path, lines: &[(&str, Option<u64>)]) {
    let text: String = lines.iter().map(|(p, ms)| old_line(p, *ms)).collect();
    std::fs::write(studio_hook::old_log(log), text).unwrap();
    std::fs::write(studio_hook::state_file(log), "studio-state 14\n{}").unwrap();
    std::fs::write(
        log.with_file_name("events-archive.jsonl"),
        old_line("archived", Some(MIDNIGHT - 2 * DAY_MS)),
    )
    .unwrap();
}

/// A log in `log` of two day files, `old` in 2026-11-01's and `kept` in 2026-11-20's, read by a start that saved its
/// state, and then changed by `change`.
fn saved(log: &Path, change: &Change) {
    let first_start = MIDNIGHT - 12 * DAY_MS + DAY_MS / 2;
    std::fs::create_dir_all(log).unwrap();
    let (first, second) = (log.join("2026-11-01.jsonl"), log.join("2026-11-20.jsonl"));
    append(&first, &prompt("old", "p1", MIDNIGHT - 31 * DAY_MS));
    append(&second, &prompt("kept", "p1", MIDNIGHT - 12 * DAY_MS));
    let state = studio_hook::state_file(log);
    {
        let (app, _sink) = app(log);
        Follower::start_at(&app, log, first_start).pass();
        let began = std::time::Instant::now();
        while !state.exists() {
            assert!(
                began.elapsed() < std::time::Duration::from_secs(10),
                "no state saved"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // Its write is atomic, so the file is whole once it is there.
    }
    let new = prompt("new", "p1", MIDNIGHT - 11 * DAY_MS);
    match change {
        Change::EmptyFirst => {
            std::fs::write(&first, "").unwrap();
            append(&second, &new);
        }
        Change::AppendNew => append(&second, &new),
        // Its line is one byte shorter than `kept`'s.
        Change::ShortenSecond => std::fs::write(&second, &new).unwrap(),
        Change::DeleteSecond => {
            std::fs::remove_file(&second).unwrap();
            append(&log.join("2026-11-21.jsonl"), &new);
        }
        Change::State(make) => {
            std::fs::write(&first, "").unwrap();
            append(&second, &new);
            std::fs::write(&state, make(&std::fs::read(&state).unwrap())).unwrap();
        }
    }
}

/// Waits up to 10 s for `done`, which a start's save thread makes true; `what` it waits for names a failure.
fn wait_for(what: &str, done: impl Fn() -> bool) {
    let began = std::time::Instant::now();
    while !done() {
        assert!(
            began.elapsed() < std::time::Duration::from_secs(10),
            "{what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Midnight of a day `days` days into a span the real clock is not in, so no pass ends a session as idle.
fn far(days: u64) -> u64 {
    MIDNIGHT + (18_250 + days) * DAY_MS
}

/// The name of the day file of [`far`]'s day.
fn day_file(days: u64) -> String {
    format!("{}.jsonl", studio_workbench::clock::utc_date(far(days)))
}

/// A start 40 days after the last one reads every day the saved state has not read before it deletes any, and a
/// plotkeeper left running keeps the days from its saved state's position on, so the next start still takes that state.
#[test]
fn a_long_break_or_a_long_run_loses_no_session_and_no_event() {
    for (name, runs) in [("a long break", false), ("a long run", true)] {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events");
        std::fs::create_dir_all(&log).unwrap();
        let write = |day: u64, p: &str| {
            let ms = far(day) + HOUR;
            append(&log.join(day_file(day)), &prompt("s", p, ms));
        };
        write(0, "p0");
        write(1, "p1");
        let clock = Arc::new(AtomicU64::new(far(1) + 2 * HOUR));
        let start = || {
            let (app, _sink) = app(&log);
            let clock = clock.clone();
            let clock = Box::new(move || clock.load(Ordering::Acquire));
            let mut follower = Follower::with_clock(&app, &log, clock);
            follower.pass();
            (app, follower)
        };
        let (_app, mut follower) = start();
        wait_for("no state saved", || studio_hook::state_file(&log).exists());
        // Unread by the saved state: its own day's tail, days that turn over 30 days old, and a recent one.
        for (day, p) in [(1, "p2"), (2, "p3"), (5, "p4"), (32, "p5"), (41, "p6")] {
            write(day, p);
            clock.store(far(day) + 2 * HOUR, Ordering::Release);
            if runs {
                follower.pass();
            }
        }
        drop(follower);
        let read = log.join(day_file(0));
        assert_eq!(read.exists(), !runs, "{name}: the day the state has read");

        let (app, _follower) = start();

        let expected = ["s/p0", "s/p1", "s/p2", "s/p3", "s/p4", "s/p5", "s/p6"];
        assert_eq!(turns(&app), expected, "{name}");
        wait_for("the read days over 30 days old stay", || {
            let files = studio_hook::day_files(&log).unwrap();
            files == [log.join(day_file(32)), log.join(day_file(41))]
        });
    }
}

/// While it lives, the saved state in a data folder can be read but not renamed or replaced, as on a full or read-only
/// disk, and the log's own folder still takes writes.
struct Stuck {
    #[cfg(unix)]
    data: PathBuf,
    #[cfg(windows)]
    _open: std::fs::File,
}

impl Stuck {
    #[cfg(unix)]
    fn new(data: &Path) -> Self {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(data, std::fs::Permissions::from_mode(0o555)).unwrap();
        Stuck { data: data.into() }
    }

    /// Holds the state open without sharing its deletion, which a rename of it or over it needs.
    #[cfg(windows)]
    fn new(data: &Path) -> Self {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        let state = studio_hook::state_file(&data.join("events"));
        let open = std::fs::File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(state);
        Stuck {
            _open: open.unwrap(),
        }
    }
}

#[cfg(unix)]
impl Drop for Stuck {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&self.data, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// What keeps a start from saving its state.
enum Fails {
    /// The state is refused and can't be renamed.
    Rename,
    /// The new state can't be written.
    Save,
    /// A day can't be read: a folder has its name, which Unix opens and then can't read, and Windows can't open.
    Read,
    /// A day can't be opened: a link to itself has its name.
    // Unix only: a link on Windows needs a right the runner may lack, and `Read` fails to open there.
    #[cfg(unix)]
    Open,
}

impl Fails {
    /// Whether what fails is one day, not the data folder.
    fn at_a_day(&self) -> bool {
        !matches!(self, Fails::Rename | Fails::Save)
    }
}

/// A start that can't set a refused state aside, can't save its own, or can't read a day leaves the state on disk as it
/// was and deletes no day that state has not read, also when the UTC day changes; the next start loses nothing.
#[test]
fn a_start_that_saves_no_state_keeps_the_old_one_and_every_day_it_has_not_read() {
    for (name, fails) in [
        ("a failed rename", Fails::Rename),
        ("a failed save", Fails::Save),
        ("an unread day", Fails::Read),
        #[cfg(unix)]
        ("a day that does not open", Fails::Open),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events");
        std::fs::create_dir_all(&log).unwrap();
        let write = |day: u64, p: &str| {
            append(&log.join(day_file(day)), &prompt("s", p, far(day) + HOUR));
        };
        write(0, "p0");
        // An old session, which leaves memory only for a start that saves.
        let gone = serde_json::json!({ "session_id": "old", "hook_event_name": "SessionEnd", "reason": "other", "cwd": "/nowhere",
            "studio_received_ms": far(0) + HOUR });
        let old = prompt("old", "o0", far(0)) + &format!("{gone}\n");
        append(&log.join(day_file(0)), &old);
        let state = studio_hook::state_file(&log);
        {
            let (app, _sink) = app(&log);
            Follower::start_at(&app, &log, far(0) + 2 * HOUR).pass();
            wait_for("no state saved", || state.exists());
        }
        write(1, "p1");
        write(40, "p2");
        if matches!(fails, Fails::Rename) {
            std::fs::write(&state, "studio-state 14\n{}").unwrap();
        }
        let before = std::fs::read(&state).unwrap();
        let unread = log.join(day_file(2));
        match fails {
            Fails::Rename | Fails::Save => {}
            Fails::Read => std::fs::create_dir(&unread).unwrap(),
            #[cfg(unix)]
            Fails::Open => std::os::unix::fs::symlink(&unread, &unread).unwrap(),
        }
        let clock = Arc::new(AtomicU64::new(far(40) + 2 * HOUR));
        {
            let (app, _sink) = app(&log);
            let mut stuck = (!fails.at_a_day()).then(|| Stuck::new(dir.path()));
            let now = clock.clone();
            let now = Box::new(move || now.load(Ordering::Acquire));
            let mut follower = Follower::with_clock(&app, &log, now);
            if matches!(fails, Fails::Rename) {
                // The disk is well again by the time the start would save.
                stuck = None;
            }
            follower.pass();
            // A save would be over by then.
            std::thread::sleep(std::time::Duration::from_millis(500));
            clock.store(far(41) + 2 * HOUR, Ordering::Release);
            follower.pass();
            drop(stuck);
            // With a failed save alone the start does save, as far as it knows by then.
            if !matches!(fails, Fails::Save) {
                assert!(app.core().in_memory("old").is_some(), "{name}: it left");
            }
        }
        assert_eq!(std::fs::read(&state).unwrap(), before, "{name}: the state");
        assert_eq!(backups(dir.path()), [], "{name}");
        for day in [1, 40] {
            assert!(log.join(day_file(day)).exists(), "{name}: day {day}");
        }

        let mut expected = vec!["s/p0", "s/p1", "s/p2"];
        if fails.at_a_day() {
            if unread.is_dir() {
                std::fs::remove_dir(&unread).unwrap();
            } else {
                std::fs::remove_file(&unread).unwrap();
            }
            write(2, "late");
            expected.insert(2, "s/late");
        }
        let (app, _sink) = app(&log);
        Follower::start_at(&app, &log, far(41) + 2 * HOUR).pass();
        assert_eq!(turns(&app), expected, "{name}");
    }
}

/// One file's change before a pass: lines appended, or the file deleted.
enum Step {
    Append(&'static str, &'static [&'static str]),
    Delete(&'static str),
}

/// The read loop reads each day file to its end and then the next, so lines appended across a day change are read once
/// and in order; a day's migrated part is read before its live file; and a day file deleted under it is passed over.
#[test]
fn the_read_loop_reads_the_day_files_in_order_each_line_once() {
    use Step::{Append, Delete};
    type Passes = &'static [&'static [Step]];
    let cases: [(&str, Passes, &[&str]); 3] = [
        (
            "lines across a day change",
            &[
                &[Append("2026-12-01.jsonl", &["p1"])],
                &[
                    Append("2026-12-01.jsonl", &["p2"]),
                    Append("2026-12-02.jsonl", &["p3"]),
                ],
                &[Append("2026-12-02.jsonl", &["p4"])],
            ],
            &["p1", "p2", "p3", "p4"],
        ),
        (
            "a migrated part before its live file",
            &[&[
                Append("2026-12-01.jsonl", &["p3"]),
                Append("2026-12-01.migrated.jsonl", &["p1", "p2"]),
            ]],
            &["p1", "p2", "p3"],
        ),
        (
            "a day file deleted under it",
            &[
                &[Append("2026-11-01.jsonl", &["p1"])],
                &[
                    Delete("2026-11-01.jsonl"),
                    Append("2026-12-02.jsonl", &["p2"]),
                ],
            ],
            &["p1", "p2"],
        ),
    ];
    for (name, passes, expected) in cases {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events");
        std::fs::create_dir_all(&log).unwrap();
        let (app, _sink) = app(&log);
        let mut follower = Follower::start_at(&app, &log, MIDNIGHT);
        let mut ms = MIDNIGHT;
        for steps in passes {
            for step in *steps {
                match step {
                    Append(file, prompts) => {
                        for p in *prompts {
                            ms += 1000;
                            append(&log.join(file), &prompt("s", p, ms));
                        }
                    }
                    Delete(file) => std::fs::remove_file(log.join(file)).unwrap(),
                }
            }
            follower.pass();
        }

        let prompts: Vec<String> = (app.core().session("s").unwrap().turns.iter())
            .map(|t| t.prompt.clone())
            .collect();
        assert_eq!(prompts, expected, "{name}");
    }
}

/// The check of what landed runs `git` on a thread of its own (#1685): while a `git` does not answer, the loop's next pass sends what is new.
#[test]
fn a_check_of_what_landed_held_by_git_holds_up_no_pass() {
    use studio_test_support::{
        fake::{Behaviour, fake, fake_by_args},
        git, repo,
    };
    isolated_home::set();
    let home = std::env::home_dir().unwrap();
    let (_repo, main) = repo();
    let dir = Path::new(&main);
    let commit = |name: &str, text: &str| {
        std::fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", name]);
        git(dir, &["rev-parse", "HEAD"])
    };
    let map = r#"{"version":2,"parts":[{"id":"a","name":"A","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["a/"]}],
        "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    let first = commit("system-map.json", map);
    let path = std::env::var_os("PATH").unwrap();
    let real = std::env::split_paths(&path)
        .map(|folder| folder.join(if cfg!(windows) { "git.exe" } else { "git" }))
        .find(|git| git.is_file());
    let real = Behaviour {
        real,
        record: true,
        ..Behaviour::default()
    };
    let bin = tempfile::tempdir().unwrap();
    let says = |name: &str, stdout: String| {
        let behaviour = Behaviour {
            stdout,
            ..Behaviour::default()
        };
        fake(bin.path(), name, &behaviour)
    };
    let gh = says("gh", "[]".into());
    let shell = says("gh-lookup", gh.display().to_string());
    fake_by_args(bin.path(), "git", &real, &[]);
    let paths = std::iter::once(bin.path().to_path_buf()).chain(std::env::split_paths(&path));
    // SAFETY: nextest runs each test in a process of its own, and this one starts no thread before this.
    unsafe {
        std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
        std::env::set_var("SHELL", shell);
    }
    let log = studio_hook::event_log(&home);
    std::fs::create_dir_all(&log).unwrap();
    let (app, sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, far(1));
    follower.pass();

    let read = |fetch: bool| {
        let args = serde_json::json!({ "project": main, "fetch": fetch });
        studio_server::api::call(&app, &NoPage, "map_state", args).unwrap()
    };
    read(true);
    let opened = || read(false)["user"]["fog"]["processed"] == first.as_str();
    wait_for("the first open", opened);
    // It lands once its walk is held: the thread that opened the project may still check what landed.
    git(dir, &["checkout", "-q", "-b", "next"]);
    let landed = commit("a/x", "2");
    git(dir, &["checkout", "-q", "-"]);
    let held = home.join("held");
    std::fs::write(&held, "").unwrap();
    let holds = Behaviour {
        hold_while: Some(held.clone()),
        ..Behaviour::default()
    };
    let walk = ["--name-only", &first, &landed];
    let fake_git = fake_by_args(bin.path(), "git", &real, &[(&walk, holds)]);
    git(dir, &["merge", "-q", "--ff-only", "next"]);
    let checking = || read(false)["landed_check"]["state"] == "checking";
    assert!(checking());
    let calls = || studio_test_support::fake::calls(&fake_git);
    wait_for("the held git", || {
        calls()
            .iter()
            .any(|call| call.args.ends_with(&walk.map(String::from)))
    });

    sink.take("sessions");
    append(
        &log.join(day_file(1)),
        &prompt("s1", "While git is held", far(1)),
    );
    follower.pass();
    let lists = sink.take("sessions");
    assert!(ids(lists.last().unwrap()).contains(&"s1"));
    assert!(checking(), "the git still held");
    std::fs::remove_file(held).unwrap();
    wait_for("the end of the check", || !checking());
}

/// A Claude Code session refused at its usage limit says in its transcript that it goes on alone (#1672): the page gets no
/// "your turn" for it, though its turn ended.
#[test]
fn a_session_that_waits_for_the_usage_limit_gives_no_your_turn_notice() {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let (log, day) = fixture_log(dir.path());
    let (app, sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, NOW);
    follower.pass();
    let transcript = dir.path().join("t.jsonl");
    std::fs::write(
        &transcript,
        "{\"type\":\"system\",\"subtype\":\"informational\",\"content\":\"Usage limit reached · set to continue automatically at 12:01pm\"}\n",
    )
    .unwrap();
    let line = |session: &str, name: &str, at: u64| {
        let mut line = serde_json::json!({
            "session_id": session, "cwd": "/nowhere", "hook_event_name": name, "prompt": "Go.", "prompt_id": "p-limit",
            "error": "rate_limit", "last_assistant_message": "You've hit your 5-hour limit", "studio_received_ms": NOW + at,
        });
        if session == "waits" {
            line["transcript_path"] = serde_json::json!(transcript);
        }
        line.to_string()
    };
    let mut file = std::fs::OpenOptions::new().append(true).open(&day).unwrap();
    for session in ["waits", "stops"] {
        writeln!(file, "{}", line(session, "UserPromptSubmit", 1)).unwrap();
        writeln!(file, "{}", line(session, "StopFailure", 2)).unwrap();
    }
    follower.pass();
    sink.take("notification");
    // Notices wait 3 seconds to be combined.
    std::thread::sleep(std::time::Duration::from_millis(3200));
    follower.pass();
    let sent = sink.take("notification");
    let told: Vec<_> = sent.iter().map(|n| n["session"].as_str()).collect();
    assert_eq!(told, [Some("stops")], "{sent:?}");
}

/// `ms` as Codex writes a time.
fn codex_time(ms: u64) -> String {
    let (seconds, date) = (ms / 1000, studio_workbench::clock::utc_date(ms));
    let clock = [seconds / 3600 % 24, seconds / 60 % 60, seconds % 60].map(|n| format!("{n:02}"));
    format!("{date}T{}.{:03}Z", clock.join(":"), ms % 1000)
}

/// The text of every file in `folder` and the folders in it.
fn text_in(folder: &Path) -> String {
    let entries = std::fs::read_dir(folder).unwrap();
    let texts = entries.map(|entry| {
        let path = entry.unwrap().path();
        if path.is_dir() {
            text_in(&path)
        } else {
            String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned()
        }
    });
    texts.collect()
}

/// Every line logged from here on, in this test's own process.
fn everything_logged() -> &'static Mutex<Vec<String>> {
    struct Everything(Mutex<Vec<String>>);
    impl log::Log for Everything {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }
        fn log(&self, record: &log::Record) {
            self.0.lock().unwrap().push(record.args().to_string());
        }
        fn flush(&self) {}
    }
    static LOGGED: Everything = Everything(Mutex::new(Vec::new()));
    log::set_logger(&LOGGED).unwrap();
    log::set_max_level(log::LevelFilter::Trace);
    &LOGGED.0
}

/// Stands in every field that holds text in the session files that [`marked_files`] makes.
const MARKER: &str = "xyzzy";

/// The lines of a session's file, whose turn `t-1` fails on `error`, and of the file of its subagent `caller`, which fails too.
/// Its subagent `silent` has no file.
fn marked_files(now: u64, error: &str) -> [Vec<String>; 2] {
    let record = |kind: &str, payload: serde_json::Value| {
        serde_json::json!({ "timestamp": codex_time(now), "type": kind, "payload": payload, "ordinal": MARKER })
            .to_string()
    };
    // What the session's file says of a subagent, as an event and as an item.
    let activity = |event: &str, child: &str, kind: &str| {
        record(
            "event_msg",
            serde_json::json!({ "type": "sub_agent_activity", "event_id": event, "agent_thread_id": child,
                "agent_path": MARKER, "kind": kind, "turn_id": MARKER, "prompt": MARKER, "note": MARKER }),
        )
    };
    let item = |id: &str, child: &str, kind: &str| {
        record(
            "event_msg",
            serde_json::json!({ "type": "item_completed", "thread_id": MARKER, "turn_id": MARKER, "note": MARKER,
                "item": { "type": "SubAgentActivity", "id": id, "agent_thread_id": child, "agent_path": MARKER, "kind": kind,
                    "result": MARKER } }),
        )
    };
    let session = vec![
        record(
            "session_meta",
            serde_json::json!({ "id": MARKER, "session_id": MARKER, "cwd": MARKER, "originator": MARKER, "source": MARKER,
                "model_provider": MARKER, "base_instructions": { "text": MARKER }, "git": { "branch": MARKER },
                "cli_version": "0.181.0" }),
        ),
        record(
            "turn_context",
            serde_json::json!({ "turn_id": MARKER, "cwd": MARKER, "model": MARKER }),
        ),
        record(
            "response_item",
            serde_json::json!({ "type": "message", "content": [{ "type": "output_text", "text": MARKER }] }),
        ),
        record(
            "event_msg",
            serde_json::json!({ "type": "user_message", "message": MARKER, "images": [MARKER] }),
        ),
        record(
            "event_msg",
            serde_json::json!({ "type": "error", "message": MARKER, "codex_error_info": MARKER }),
        ),
        record("event_msg", serde_json::json!({ "type": MARKER })),
        record(MARKER, serde_json::json!({ "message": MARKER })),
        MARKER.to_owned(),
        activity("c-1", "silent", "started"),
        item("c-2", "caller", "started"),
        item(MARKER, "silent", "completed"),
        activity(MARKER, MARKER, "started"),
        item(MARKER, MARKER, "completed"),
        record(
            "event_msg",
            serde_json::json!({ "type": "task_complete", "turn_id": "t-1", "last_agent_message": MARKER, "note": MARKER,
                "error": { "message": error, "codex_error_info": MARKER } }),
        ),
    ];
    let worker = vec![
        record(
            "session_meta",
            serde_json::json!({ "id": MARKER, "cwd": MARKER, "source": { "subagent": MARKER }, "agent_nickname": MARKER,
                "agent_path": MARKER, "cli_version": "0.181.0" }),
        ),
        record(
            "event_msg",
            serde_json::json!({ "type": "user_message", "message": MARKER }),
        ),
        record(MARKER, serde_json::json!({ "message": MARKER })),
        activity(MARKER, MARKER, "started"),
        record(
            "event_msg",
            serde_json::json!({ "type": "task_complete", "turn_id": "t-w", "last_agent_message": MARKER, "note": MARKER,
                "error": { "message": MARKER, "codex_error_info": MARKER } }),
        ),
    ];
    [session, worker]
}

/// The hook's lines of that session, whose calls `c-1` and `c-2` start the two, and of `caller`.
fn marked_hook_lines(now: u64, rollout: &Path, workers: &Path) -> Vec<serde_json::Value> {
    let prompt = serde_json::json!({ "session_id": "thr", "studio_agent": "codex", "hook_event_name": "UserPromptSubmit",
        "prompt": "go", "turn_id": "t-1", "cwd": "/nowhere", "transcript_path": rollout, "studio_received_ms": now });
    let call = |name: &str, id: &str, tool: &str, extra: serde_json::Value| {
        let mut line = serde_json::json!({ "session_id": "thr", "studio_agent": "codex", "hook_event_name": name, "turn_id": "t-1",
            "cwd": "/nowhere", "transcript_path": rollout, "studio_received_ms": now, "tool_use_id": id, "tool_name": tool });
        let fields = line.as_object_mut().unwrap();
        fields.extend(extra.as_object().unwrap().clone());
        line
    };
    let spawn = |id: &str, task: &str| {
        let extra = serde_json::json!({ "tool_input": { "message": "sealed", "task_name": task },
            "tool_response": format!(r#"{{"task_name":"/root/{task}"}}"#) });
        ["PreToolUse", "PostToolUse"]
            .map(|name| call(name, id, "collaborationspawn_agent", extra.clone()))
    };
    let of_worker = serde_json::json!({ "agent_id": "caller", "agent_type": "default", "turn_id": "t-w",
        "transcript_path": workers, "tool_input": { "command": "ls" } });
    let mut lines = vec![prompt];
    lines.extend(spawn("c-1", "think"));
    lines.extend(spawn("c-2", "fix_tests"));
    lines.push(call("PreToolUse", "w-1", "Bash", of_worker));
    lines
}

/// Codex's session file, made by hand with a marker in every field that holds text, tells a turn's error (#1783): only that
/// error, on one line and with its secret out, Codex's version with a count of the lines not known (#1787), and of its
/// subagents, one with a session file of its own, the ids and how they ended (#1785), get into the data folder, the log and
/// the page. A start finds the error there once Codex's file is gone, and tells no count again.
#[test]
fn of_codexs_session_files_only_the_error_and_the_subagents_ends_are_kept() {
    isolated_home::set();
    let logged = everything_logged();
    let sessions = std::env::home_dir().unwrap().join(".codex/sessions/2026");
    std::fs::create_dir_all(&sessions).unwrap();
    let rollout = sessions.join("rollout-made-up.jsonl");
    let workers = sessions.join("rollout-worker.jsonl");
    let now = studio_workbench::clock::now_ms();
    let secret = format!("sk-ant-{}", "a1B2".repeat(10));
    let error = format!("the request was refused\nfor key {secret}");
    let [records, theirs] = marked_files(now, &error);
    std::fs::write(&rollout, records.join("\n") + "\n").unwrap();
    std::fs::write(&workers, theirs.join("\n") + "\n").unwrap();

    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("events");
    std::fs::create_dir(&log).unwrap();
    studio_server::append_to(&log, &marked_hook_lines(now, &rollout, &workers)).unwrap();
    let said = Some("the request was refused for key [secret removed]");
    let page = |sink: &FakeSink| format!("{:?}", sink.events.lock().unwrap());

    let mut shown = String::new();
    for start in [
        "the first start",
        "a restart",
        "a restart with Codex's file gone",
    ] {
        if start.ends_with("gone") {
            std::fs::remove_file(&rollout).unwrap();
            std::fs::remove_file(&workers).unwrap();
        }
        std::fs::remove_file(studio_hook::state_file(&log)).ok();
        let (app, sink) = app(&log);
        let mut follower = Follower::start_at(&app, &log, now);
        for _ in 0..3 {
            follower.pass();
        }
        let core = app.core();
        let session = core.session("thr").unwrap();
        assert_eq!(session.turns[0].error.as_deref(), said, "{start}");
        assert_eq!(session.state, studio_core::State::YourTurn, "{start}");
        let mut agents: Vec<_> = (session.agents.iter())
            .map(|a| (a.name.as_str(), a.status.to_string()))
            .collect();
        agents.sort();
        let ended = [("fix_tests", "failed"), ("think", "completed")];
        assert_eq!(
            agents,
            ended.map(|(name, how)| (name, how.to_owned())),
            "{start}"
        );
        drop(core);
        shown += &page(&sink);
        wait_for("the state is saved", || {
            studio_hook::state_file(&log).exists()
        });
    }

    let logged = logged.lock().unwrap().join("\n");
    // Three of the lines above, told once (#1787).
    let unknown = "Codex 0.181.0 wrote 3 lines in its session file that plotkeeper doesn't know";
    assert_eq!(logged.matches(unknown).count(), 1, "{logged}");
    let kept = |file: &str| {
        let text = std::fs::read_to_string(dir.path().join(file)).unwrap();
        let lines = text
            .lines()
            .map(|l| l.split_once(' ').unwrap().1.to_owned());
        lines.collect::<Vec<_>>()
    };
    assert_eq!(kept("codex-versions.txt"), ["0.181.0"]);
    assert_eq!(kept("codex-unknown-lines.txt"), ["0.181.0 3"]);
    let kept = [logged, shown, text_in(dir.path())].concat();
    for (line, times) in [
        ("StudioTurnEnded", 1),
        ("StudioSubagentStarted", 2),
        ("StudioSubagentEnded", 2),
    ] {
        assert_eq!(kept.matches(line).count(), times, "{line}: logged once");
    }
    for (what, text) in [("a marker", MARKER), ("the secret", &secret)] {
        let at = kept.find(text).map(|at| &kept[at.saturating_sub(200)..at]);
        assert_eq!(at, None, "{what} was kept, after this");
    }
}

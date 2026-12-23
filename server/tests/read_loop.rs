//! The read loop over a recorded log into a fake sink (danielrispler/plotkeeper#324): what it sends, when it sends it again,
//! and where its focus input comes from; where a start resumes the day files from, and how the loop reads them live
//! (spec #1072), and how the first start moves the old `events.jsonl` into them.

mod isolated_home;
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use studio_server::{App, Follower, Notice, Sink, hook_copies, migrate, tell};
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
    focused: AtomicBool,
    replayed: AtomicBool,
}

impl Sink for FakeSink {
    fn emit(&self, name: &str, payload: serde_json::Value) {
        self.events.lock().unwrap().push((name.into(), payload));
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
    let (live, sink) = app(&log);
    let mut follower = Follower::start_at(&live, &log, now);
    follower.pass();
    assert_eq!(last_sent(&sink), [("s1".to_owned(), false.into())]);

    let args = serde_json::json!({ "id": "s1" });
    studio_server::api::call(&live, &NoPage, "clear_session", args).unwrap();
    let written = lines();
    assert_eq!(written.len(), 2, "one line");
    assert_eq!(written[1]["hook_event_name"], "StudioClear");
    assert_eq!(written[1]["session_id"], "s1");
    follower.pass();
    let cleared = [("s1".to_owned(), true.into())];
    assert_eq!(last_sent(&sink), cleared);

    let state = studio_hook::state_file(&log);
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
        Follower::start_at(&again, &log, now).pass();
        assert_eq!(last_sent(&sink), cleared, "{start}");
    }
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

#[test]
fn a_start_prunes_the_kept_turn_files_to_the_last_seven_days_and_drops_a_torn_last_line() {
    const WEEK: u64 = 7 * 24 * 60 * 60 * 1000;
    let (recent, old) = (kept(1, NOW - WEEK), kept(0, NOW - WEEK - 1));
    for (row, before, after) in [
        ("old", format!("{old}\n{recent}\n"), format!("{recent}\n")),
        // A start after a crash mid-append: the next append must not run onto the torn line.
        (
            "torn",
            format!("{recent}\n{{\"session_id\":\"s\",\"tu"),
            format!("{recent}\n"),
        ),
        ("kept", format!("{recent}\n"), format!("{recent}\n")),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (log, _) = fixture_log(dir.path());
        let file = dir.path().join("turn-files.jsonl");
        std::fs::write(&file, before).unwrap();
        let (app, _) = app(&log);
        Follower::start_at(&app, &log, NOW);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), after, "{row}");
    }
}

#[test]
fn a_finished_turn_is_seen_only_when_the_page_sees_its_session() {
    let dir = tempfile::tempdir().unwrap();
    let (log, day) = fixture_log(dir.path());
    let (app, sink) = app(&log);
    let mut follower = Follower::start_at(&app, &log, NOW);
    follower.pass();
    studio_server::select(&app, Some(FIRST.into()));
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
    studio_server::see_session(&app, FIRST.into());
    follower.pass();
    assert!(!unseen(&sink), "the page saw it: the turn is seen");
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
    /// Its first day file is emptied, `new` is appended to its second, and the state is of the format before day files.
    OldFormat,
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
    /// A start migrated an old log of the first lines; then a hook appended `live` to 2026-12-02's live file, and a hook
    /// still running the old binary wrote the old log again, of the second lines, with a state and an archive.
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
/// changes nothing of that (the slow restarts, spec #1072). A state whose day file is gone or shorter, or of the old
/// format, is refused and the log is read in full. The migration moves the old log into migrated parts by its lines'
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
            "the old format is ignored",
            Saved(Change::OldFormat),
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
            "a second migration adds to the parts of the first",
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
    if matches!(before, Before::Saved(Change::AppendNew)) {
        assert!(
            !log.join("2026-11-01.jsonl").exists(),
            "{name}: the prune deleted the old day"
        );
    }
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
            migrate::migrate(&log, Ok(()), MIDNIGHT, &mut Vec::new()).unwrap();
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
        Change::OldFormat => {
            std::fs::write(&first, "").unwrap();
            append(&second, &new);
            let saved = std::fs::read(&state).unwrap();
            let body = &saved[saved.iter().position(|b| *b == b'\n').unwrap()..];
            std::fs::write(&state, [b"studio-state 14".as_slice(), body].concat()).unwrap();
        }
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

//! The read loop over a recorded log into a fake sink (danielrispler/plotkeeper#324): what it sends, when it sends it again,
//! and where its focus input comes from; where a start resumes the day files from, and how the loop reads them live
//! (spec #1072).

mod isolated_home;
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use studio_server::{App, Follower, Notice, Sink, tell};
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

/// The ids of the sessions the core holds, sorted.
fn sessions(app: &App) -> Vec<String> {
    let mut ids: Vec<String> = (app.core().sessions().iter())
        .map(|s| s.agent.id.clone())
        .collect();
    ids.sort();
    ids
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

/// A start takes the state the start before it saved when its day file is there to its position, and reads on from
/// there, never from byte 0; a prune that deleted an older day changes nothing of that (the slow restarts, spec #1072).
/// A state whose day file is gone or shorter, or of the old format, is refused and the log is read in full.
#[test]
fn a_start_resumes_from_the_saved_state_when_its_day_file_holds_its_position() {
    let first_start = MIDNIGHT - 12 * DAY_MS + DAY_MS / 2; // 2026-11-20T12:00Z
    let after_prune = MIDNIGHT + 3 * DAY_MS + DAY_MS / 2; // 2026-12-05T12:00Z
    let cases = [
        (
            "a plain start resumes",
            Change::EmptyFirst,
            first_start,
            &["kept", "new", "old"][..],
        ),
        (
            "a start after a prune resumes",
            Change::AppendNew,
            after_prune,
            &["kept", "new", "old"],
        ),
        (
            "a shorter day file is refused",
            Change::ShortenSecond,
            first_start,
            &["new", "old"],
        ),
        (
            "a deleted day file is refused",
            Change::DeleteSecond,
            first_start,
            &["new", "old"],
        ),
        (
            "the old format is ignored",
            Change::OldFormat,
            first_start,
            &["kept", "new"],
        ),
    ];
    for (name, change, second_start, expected) in cases {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events");
        std::fs::create_dir_all(&log).unwrap();
        let (first, second) = (log.join("2026-11-01.jsonl"), log.join("2026-11-20.jsonl"));
        append(&first, &prompt("old", "p1", MIDNIGHT - 31 * DAY_MS));
        append(&second, &prompt("kept", "p1", MIDNIGHT - 12 * DAY_MS));
        let state = studio_hook::state_file(&log);
        {
            let (app, _sink) = app(&log);
            Follower::start_at(&app, &log, first_start).pass();
            let began = std::time::Instant::now();
            while !state.exists() {
                assert!(
                    began.elapsed() < std::time::Duration::from_secs(10),
                    "{name}: no state saved"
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

        let (app, _sink) = app(&log);
        Follower::start_at(&app, &log, second_start).pass();

        assert_eq!(sessions(&app), expected, "{name}");
        if second_start == after_prune {
            assert!(!first.exists(), "{name}: the prune deleted the old day");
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

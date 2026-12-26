//! An old session leaves memory for a file of its own and comes back on its next event (spec #1521, #1529): starts and day
//! changes over a data folder made for the test, compared with a start that never stored the session.

mod isolated_home;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use studio_server::{App, Follower};
use studio_understanding::{CardStore, Effects, FakeWriter, RiskNotes};

const DAY: u64 = 24 * 60 * 60 * 1000;
/// 50 years after 2026-12-02, a span the real clock is not in, so no pass ends a session as idle.
const MIDNIGHT: u64 = 1_796_169_600_000 + 18_250 * DAY;
const HOUR: u64 = 60 * 60 * 1000;

/// The file of the turns' file lists.
const KEPT: &str = "turn-files.jsonl";

struct NoEffects;

impl Effects for NoEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
}

/// A data folder of the test's own.
struct Folder(tempfile::TempDir);

/// A plotkeeper that runs on a [`Folder`], its clock the test's.
struct Running {
    app: Arc<App>,
    follower: Follower,
    clock: Arc<AtomicU64>,
}

impl Folder {
    fn new() -> Self {
        isolated_home::set();
        let folder = Folder(tempfile::tempdir().unwrap());
        std::fs::create_dir(folder.log()).unwrap();
        folder
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn log(&self) -> PathBuf {
        self.path("events")
    }

    /// Appends `lines` to the day file of each one's time.
    fn write(&self, lines: &[Value]) {
        for line in lines {
            let at = line["studio_received_ms"].as_u64().unwrap();
            let day = format!("{}.jsonl", studio_workbench::clock::utc_date(at));
            self.append(&format!("events/{day}"), &format!("{line}\n"));
        }
    }

    fn append(&self, name: &str, text: &str) {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path(name))
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    /// The ids whose sessions have a file, by the files' names.
    fn stored(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.path("sessions")) else {
            return Vec::new();
        };
        let mut ids: Vec<String> = entries
            .filter_map(|e| {
                let name = e.unwrap().file_name().into_string().unwrap();
                name.strip_suffix(".session").map(str::to_owned)
            })
            .collect();
        ids.sort();
        ids
    }

    /// A start at `now`, its replay and its save done.
    fn start(&self, now: u64) -> Running {
        let log = self.log();
        let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
        let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
        let app = App::open_with(
            &log,
            cards,
            notes,
            Arc::new(FakeWriter),
            Arc::new(NoEffects),
        )
        .unwrap();
        let app = Arc::new(app);
        let clock = Arc::new(AtomicU64::new(now));
        let time = clock.clone();
        let state = studio_hook::state_file(&log);
        let before = modified(&state);
        let mut follower =
            Follower::with_clock(&app, &log, Box::new(move || time.load(Ordering::Acquire)));
        follower.pass();
        let began = std::time::Instant::now();
        while modified(&state) == before && began.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        Running {
            app,
            follower,
            clock,
        }
    }
}

fn modified(file: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(file).and_then(|m| m.modified()).ok()
}

impl Running {
    fn pass_at(&mut self, now: u64) {
        self.clock.store(now, Ordering::Release);
        self.follower.pass();
    }

    /// The sessions in memory, hidden ones too.
    fn in_memory(&self) -> Vec<String> {
        let core = self.app.core();
        let mut ids: Vec<String> = (core.sessions().iter())
            .chain(&core.hidden_sessions())
            .map(|s| s.agent.id.clone())
            .collect();
        drop(core);
        ids.sort();
        ids
    }

    /// Session `id` in memory, every field of it, but for the time a pass asked for a turn's files, which is the real clock's.
    fn session(&self, id: &str) -> String {
        let session = format!("{:#?}", self.app.core().session(id).expect("in memory"));
        let mut lines: Vec<&str> = session.lines().collect();
        for at in (2..lines.len()).rev() {
            if lines[at - 2].ends_with("files_asked: Some(") {
                lines.remove(at);
            }
        }
        lines.join("\n")
    }

    fn turns(&self, id: &str) -> Vec<String> {
        let core = self.app.core();
        let session = core.session(id).expect("in memory");
        let turns = session.turns.iter().map(|t| t.prompt.clone()).collect();
        drop(core);
        turns
    }
}

/// A hook line of session `id` at `at`, with the fields of `extra`.
fn line(id: &str, name: &str, at: u64, extra: Value) -> Value {
    let mut line = json!({
        "session_id": id, "hook_event_name": name, "cwd": "/w/app", "studio_received_ms": at, "studio_agent": "claude",
    });
    let fields = extra.as_object().unwrap().clone();
    line.as_object_mut().unwrap().extend(fields);
    line
}

/// One turn of session `id` from `at` on, whose prompt is `prompt`, of a process of its own, with an edit, a check and its trees.
fn turn(id: &str, prompt: &str, at: u64) -> Vec<Value> {
    let edit = json!({ "prompt_id": prompt, "tool_name": "Edit", "tool_use_id": format!("e-{prompt}"),
        "tool_input": { "file_path": "/w/app/a.rs", "old_string": "a", "new_string": "b" } });
    let check = json!({ "prompt_id": prompt, "tool_name": "Bash", "tool_use_id": format!("c-{prompt}"),
        "tool_input": { "command": "cargo test" } });
    vec![
        line(
            id,
            "UserPromptSubmit",
            at,
            json!({ "prompt": prompt, "prompt_id": prompt, "studio_pid": at / HOUR % 10_000,
            "studio_turn_start": { "/w/app": format!("{prompt}-start") } }),
        ),
        line(id, "PreToolUse", at + 1_000, edit.clone()),
        line(id, "PostToolUse", at + 2_000, edit),
        line(id, "PreToolUse", at + 3_000, check.clone()),
        line(id, "PostToolUse", at + 9_000, check),
        line(
            id,
            "Stop",
            at + 10_000,
            json!({ "prompt_id": prompt, "last_assistant_message": format!("Did {prompt}."),
            "studio_turn_end": { "/w/app": format!("{prompt}-end") } }),
        ),
    ]
}

fn end(id: &str, at: u64) -> Value {
    line(id, "SessionEnd", at, json!({ "reason": "other" }))
}

fn rename(id: &str, at: u64) -> Value {
    line(id, "StudioRename", at, json!({ "studio_name": "Back" }))
}

/// Session `id`'s turn `prompt` and its end.
fn ended(id: &str, prompt: &str, at: u64) -> Vec<Value> {
    let mut lines = turn(id, prompt, at);
    lines.push(end(id, at + HOUR));
    lines
}

/// A turn of agy's conversation `id`, whose prompt is `prompt`, then the end the sweep writes a day later. With no
/// transcript, agy's state alone tells that a prompt given again is a wake-up.
fn agy(id: &str, prompt: &str, steps: u64, at: u64) -> Vec<Value> {
    let hook = |name: &str, at: u64, extra: Value| {
        let mut line = json!({
            "conversationId": id, "hookEventName": name, "cwd": "/w/app", "studio_received_ms": at, "studio_agent": "agy",
        });
        let fields = extra.as_object().unwrap().clone();
        line.as_object_mut().unwrap().extend(fields);
        line
    };
    let call = json!({ "stepIdx": steps + 1, "toolCall": { "name": "run_command", "args": { "CommandLine": "ls" } } });
    vec![
        hook("SessionStart", at, json!({})),
        hook(
            "PreInvocation",
            at + 1_000,
            json!({ "invocationNum": 0, "initialNumSteps": steps, "lastUserInput": prompt }),
        ),
        hook("PreToolUse", at + 2_000, call.clone()),
        hook("PostToolUse", at + 3_000, call),
        hook("Stop", at + 4_000, json!({})),
        line(
            id,
            "SessionEnd",
            at + 4_000 + DAY,
            json!({ "reason": "stale" }),
        ),
    ]
}

/// The kept file list of turn `index` of session `id`, whose prompt was `prompt`.
fn kept(id: &str, index: usize, prompt: &str) -> String {
    let file = studio_core::TurnFile {
        root: "/w/app".into(),
        path: format!("{prompt}.rs"),
        from: None,
        added: Some(3),
        removed: Some(1),
        agent: None,
    };
    let trees = (format!("{prompt}-start"), Some(format!("{prompt}-end")));
    let line = studio_core::KeptTurnFiles {
        session_id: id.into(),
        turn: index,
        at: MIDNIGHT,
        trees: [("/w/app".to_string(), trees)].into(),
        files: studio_core::TurnFiles {
            files: vec![file],
            merged: 0,
        },
    };
    let line = serde_json::to_string(&line).unwrap();
    format!("{line}\n")
}

/// How a session gets old, is resumed and gets old again.
struct Life {
    name: &'static str,
    /// Its own id, and the one its later lines name it by.
    id: &'static str,
    later_id: &'static str,
    first: Vec<Value>,
    then: Vec<Value>,
    /// Its turns, each by its prompt.
    turns: &'static [&'static str],
}

fn lives() -> Vec<Life> {
    let back = MIDNIGHT + 20 * DAY;
    let mut cleared = ended("a", "p1", MIDNIGHT);
    *cleared.last_mut().unwrap() = line(
        "a",
        "SessionEnd",
        MIDNIGHT + HOUR,
        json!({ "reason": "clear" }),
    );
    let start = json!({ "source": "clear" });
    cleared.push(line("a-2", "SessionStart", MIDNIGHT + HOUR + 1, start));
    cleared.extend(ended("a-2", "p2", MIDNIGHT + 2 * HOUR));
    let spawn = json!({ "prompt_id": "p1", "tool_name": "Agent", "tool_use_id": "s1",
        "tool_input": { "description": "Look", "prompt": "Look.", "run_in_background": true } });
    let mut spawned = ended("a", "p1", MIDNIGHT);
    spawned.insert(5, line("a", "PreToolUse", MIDNIGHT + 9_100, spawn));
    let worker = |name: &str, at: u64| {
        line(
            "a",
            name,
            at,
            json!({ "agent_id": "w1", "agent_type": "Explore", "prompt_id": "p1" }),
        )
    };
    spawned.insert(6, worker("SubagentStart", MIDNIGHT + 9_200));
    let mut from_worker = vec![worker("SubagentStop", back)];
    from_worker.extend(ended("a", "p2", back + HOUR));
    vec![
        Life {
            name: "by its own id",
            id: "a",
            later_id: "a",
            first: ended("a", "p1", MIDNIGHT),
            then: ended("a", "p2", back),
            turns: &["p1", "p2"],
        },
        Life {
            name: "by a /clear alias",
            id: "a",
            later_id: "a-2",
            first: cleared,
            then: ended("a-2", "p3", back),
            turns: &["p1", "p2", "p3"],
        },
        Life {
            name: "by a subagent's line",
            id: "a",
            later_id: "a",
            first: spawned,
            then: from_worker,
            turns: &["p1", "p2"],
        },
        Life {
            name: "as agy's",
            id: "a",
            later_id: "a",
            first: agy("a", "p1", 1, MIDNIGHT),
            then: agy("a", "p1", 4, back),
            turns: &["p1", "worker  returned"],
        },
    ]
}

/// Stored at a start, resumed, stored again at a day change, and read back after another start: the session is the one a
/// plotkeeper that never stored it has, field by field. Also when the last start refuses the saved state, as after a
/// change of its format, and so reads the whole log again.
#[test]
fn a_session_stored_resumed_and_stored_again_is_the_one_never_stored() {
    for refused in [false, true] {
        for life in lives() {
            let name = format!(
                "{}, {}",
                life.name,
                if refused {
                    "state refused"
                } else {
                    "state taken"
                }
            );
            let folder = Folder::new();
            folder.write(&life.first);
            folder.append(KEPT, &kept("a", 0, "p1"));

            // Seen before it gets old, so its later turns are new.
            let running = folder.start(MIDNIGHT + 3 * DAY);
            studio_server::select(&running.app, Some(life.id.into()));
            studio_server::see_session(&running.app, life.id.into());
            let seen = running.turns(life.id).len();
            drop(running);
            let mut running = folder.start(MIDNIGHT + 12 * DAY);
            assert_eq!(folder.stored(), [life.id], "{name}: at a start");
            assert_eq!(running.in_memory(), [""; 0], "{name}: at a start");

            folder.write(&life.then);
            running.pass_at(MIDNIGHT + 21 * DAY);
            assert_eq!(running.turns(life.id), life.turns, "{name}: resumed");
            running.pass_at(MIDNIGHT + 30 * DAY);
            assert_eq!(running.in_memory(), [""; 0], "{name}: at a day change");
            drop(running);

            if refused {
                let state = studio_hook::state_file(&folder.log());
                let text = std::fs::read_to_string(&state).unwrap();
                let (_, sessions) = text.split_once('\n').unwrap();
                std::fs::write(&state, format!("studio-state 18\n{sessions}")).unwrap();
            }
            let mut running = folder.start(MIDNIGHT + 30 * DAY);
            assert_eq!(running.in_memory(), [""; 0], "{name}: after a restart");
            folder.write(&[rename(life.later_id, MIDNIGHT + 30 * DAY)]);
            running.pass_at(MIDNIGHT + 30 * DAY);

            // The same lines, read by a plotkeeper whose clock stands still, so no session gets old.
            let other = Folder::new();
            other.write(&life.first);
            other.append(KEPT, &kept("a", 0, "p1"));
            let facts = "live-facts.json";
            std::fs::copy(folder.path(facts), other.path(facts)).unwrap();
            let mut never = other.start(MIDNIGHT + 3 * DAY);
            other.write(&life.then);
            other.write(&[rename(life.later_id, MIDNIGHT + 30 * DAY)]);
            never.pass_at(MIDNIGHT + 3 * DAY);
            assert_eq!(other.stored(), [""; 0], "{name}: the other one");
            let app = running.app.core();
            assert_eq!(
                app.session(life.id).unwrap().seen(),
                seen,
                "{name}: turns seen"
            );
            let files = app.session(life.id).unwrap().turns[0].files.is_some();
            drop(app);
            assert_eq!(
                files,
                life.name != "as agy's",
                "{name}: its first turn's files"
            );
            let (back, never) = (running.session(life.id), never.session(life.id));
            let differs = back.lines().zip(never.lines()).find(|(a, b)| a != b);
            assert!(back == never, "{name}: {differs:?}");
        }
    }
}

/// How session `a` of the cases below got old.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Past {
    /// With one turn.
    Once,
    /// Stored after its first turn, then resumed before the last start.
    Resumed,
    /// Resumed after the last start, so the saved state has its first turn alone.
    ResumedLive,
}

/// A folder whose session `a` has just moved to its file at a day change, while `b` works on. Returns what was on the disk
/// before that, from the last start on.
fn stored_beside_another(folder: &Folder, past: Past) -> BTreeMap<&'static str, Vec<u8>> {
    let began = match past {
        Past::ResumedLive => MIDNIGHT + 10 * DAY,
        _ => MIDNIGHT,
    };
    folder.write(&ended("a", "p1", began));
    folder.append(KEPT, &kept("a", 0, "p1"));
    folder.write(&turn("b", "b1", began + HOUR));
    if past == Past::Resumed {
        folder.start(MIDNIGHT + 12 * DAY);
        folder.write(&ended("a", "p2", MIDNIGHT + 12 * DAY));
        folder.append(KEPT, &kept("a", 1, "p2"));
    }
    folder.write(&turn("b", "b2", MIDNIGHT + 13 * DAY));
    let mut running = folder.start(MIDNIGHT + 13 * DAY);
    assert_eq!(
        running.in_memory().contains(&"a".into()),
        past != Past::Once
    );
    let names = ["studio-state.json", KEPT];
    let before = names.map(|name| (name, std::fs::read(folder.path(name)).unwrap()));
    if past == Past::ResumedLive {
        folder.write(&ended("a", "p2", MIDNIGHT + 13 * DAY));
        running.pass_at(MIDNIGHT + 13 * DAY);
    }
    folder.write(&turn("b", "b3", MIDNIGHT + 21 * DAY));
    running.pass_at(MIDNIGHT + 21 * DAY);
    assert_eq!(running.in_memory(), ["b"], "a is stored");
    drop(running);
    folder.start(MIDNIGHT + 21 * DAY);
    before.into()
}

/// The folder's session `a` as the next start and a line of it bring it back, with `b`'s turns.
fn after_a_start(folder: &Folder) -> (String, Vec<String>) {
    let mut running = folder.start(MIDNIGHT + 21 * DAY);
    assert_eq!(running.in_memory(), ["b"], "one copy, in its file");
    folder.write(&[rename("a", MIDNIGHT + 21 * DAY)]);
    running.pass_at(MIDNIGHT + 21 * DAY);
    (running.session("a"), running.turns("b"))
}

/// Whatever a stop between two steps of a cleanup leaves on the disk, and whatever an older plotkeeper does there, the next
/// start has every turn of the stored session once, and every line of the others.
#[test]
fn a_start_after_a_stop_at_any_step_loses_no_turn_and_doubles_none() {
    type Undo = fn(&Folder, &BTreeMap<&'static str, Vec<u8>>);
    let rows: [(&str, Undo); 7] = [
        ("nothing undone", |_, _| {}),
        ("a half-written file beside the old one", |folder, _| {
            std::fs::write(folder.path("sessions/.tmpAbC123"), "{\"vers").unwrap();
        }),
        ("the state not saved yet", |folder, before| {
            std::fs::write(
                folder.path("studio-state.json"),
                &before["studio-state.json"],
            )
            .unwrap();
        }),
        ("the turn files not rewritten yet", |folder, before| {
            std::fs::write(folder.path(KEPT), &before[KEPT]).unwrap();
        }),
        ("neither", |folder, before| {
            for (name, bytes) in before {
                std::fs::write(folder.path(name), bytes).unwrap();
            }
        }),
        ("no state", |folder, _| {
            std::fs::remove_file(folder.path("studio-state.json")).unwrap();
        }),
        ("an older plotkeeper ran meanwhile", |folder, _| {
            as_an_older_one(folder, |folder| {
                folder.start(MIDNIGHT + 21 * DAY);
            });
        }),
    ];
    for past in [Past::Once, Past::Resumed, Past::ResumedLive] {
        let folder = Folder::new();
        stored_beside_another(&folder, past);
        let whole = after_a_start(&folder);
        for (name, undo) in rows {
            let folder = Folder::new();
            let before = stored_beside_another(&folder, past);
            undo(&folder, &before);
            let name = format!("{name}, {past:?}");
            let back = after_a_start(&folder);
            let differs = back.0.lines().zip(whole.0.lines()).find(|(a, b)| a != b);
            assert!(back == whole, "{name}: {differs:?}");
        }
    }
}

/// Runs `work` on `folder` as a plotkeeper of before the session files would, which passes over their folder.
fn as_an_older_one(folder: &Folder, work: impl FnOnce(&Folder)) {
    std::fs::rename(folder.path("sessions"), folder.path("away")).unwrap();
    work(folder);
    std::fs::rename(folder.path("away"), folder.path("sessions")).unwrap();
}

/// An older plotkeeper that met a stored session again made a copy of its later lines alone. Back on this one, the file and
/// those lines are one session again, by a `/clear` alias too, and no other session's line is applied twice.
#[test]
fn a_session_an_older_plotkeeper_met_again_is_whole_again() {
    let start = json!({ "source": "clear" });
    let cleared = vec![
        line(
            "a",
            "SessionEnd",
            MIDNIGHT + 2 * HOUR,
            json!({ "reason": "clear" }),
        ),
        line("a-2", "SessionStart", MIDNIGHT + 2 * HOUR + 1, start),
        end("a-2", MIDNIGHT + 3 * HOUR),
    ];
    for (first, later) in [(vec![], "a"), (cleared, "a-2")] {
        let folder = Folder::new();
        folder.write(&ended("a", "p1", MIDNIGHT));
        folder.write(&first);
        folder.write(&turn("b", "b1", MIDNIGHT + 12 * DAY));
        folder.start(MIDNIGHT + 12 * DAY);
        assert_eq!(folder.stored(), ["a"]);

        as_an_older_one(&folder, |folder| {
            folder.write(&turn(later, "p2", MIDNIGHT + 13 * DAY));
            folder.write(&turn("b", "b2", MIDNIGHT + 13 * DAY));
            let older = folder.start(MIDNIGHT + 13 * DAY);
            assert_eq!(older.turns(later), ["p2"], "all the older one knows");
        });
        folder.write(&turn("b", "b3", MIDNIGHT + 14 * DAY));
        let running = folder.start(MIDNIGHT + 14 * DAY);
        assert_eq!(running.in_memory(), ["a", "b"], "{later}");
        assert_eq!(running.turns("a"), ["p1", "p2"], "{later}");
        assert_eq!(running.turns("b"), ["b1", "b2", "b3"], "{later}");
    }
}

/// Lines that a later migration adds to a migrated part a stored session was read through are the session's too, once the log
/// is read again: they come after the turns it has.
#[test]
fn lines_a_later_migration_adds_reach_a_stored_session() {
    let folder = Folder::new();
    let day = studio_workbench::clock::utc_date(MIDNIGHT);
    let part = format!("events/{day}.migrated.jsonl");
    let lines = |prompt: &str| -> String {
        let lines = turn("a", prompt, MIDNIGHT);
        lines.iter().map(|line| format!("{line}\n")).collect()
    };
    folder.append(&part, &lines("p1"));
    folder.write(&[end("a", MIDNIGHT + HOUR)]);
    folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(folder.stored(), ["a"]);

    folder.append(&part, &lines("p0"));
    std::fs::remove_file(folder.path("studio-state.json")).unwrap();
    let mut running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(running.in_memory(), [""; 0], "old again at once");
    folder.write(&[rename("a", MIDNIGHT + 12 * DAY)]);
    running.pass_at(MIDNIGHT + 12 * DAY);
    assert_eq!(running.turns("a"), ["p1", "p0"]);
}

fn hide(id: &str, at: u64) -> Value {
    line(id, "StudioDelete", at, json!({}))
}

/// Makes a folder's session `a` wait on something, `running` on it.
type Wait = fn(&Running);

/// A session that Daniel has open, that still runs or that has something pending is not moved, however long it is silent,
/// and is once that is over. A hidden one needs no end.
#[test]
fn a_session_in_use_or_with_something_pending_stays_in_memory() {
    let round = |status: &str| {
        let round = json!({ "session_id": "a", "turn": "a@1", "status": status, "added_at": 1 });
        serde_json::from_value(round).unwrap()
    };
    let nothing: Wait = |_| {};
    let open: Wait = |running| {
        studio_server::select(&running.app, Some("a".into()));
    };
    let unended = |last: Option<Value>| -> Vec<Value> {
        let mut lines = turn("a", "p1", MIDNIGHT);
        lines.extend(last);
        lines
    };
    let ask =
        json!({ "tool_name": "Bash", "tool_use_id": "q1", "tool_input": { "command": "ls" } });
    let mut asks = unended(Some(line("a", "PermissionRequest", MIDNIGHT + HOUR, ask)));
    asks.push(hide("a", MIDNIGHT + HOUR + 1));
    let mut runs = turn("a", "p1", MIDNIGHT);
    runs.pop();
    let mut runs_hidden = runs.clone();
    runs_hidden.push(hide("a", MIDNIGHT + HOUR));
    let rows: [(&str, Vec<Value>, Wait, bool); 7] = [
        ("ended", ended("a", "p1", MIDNIGHT), nothing, true),
        (
            "hidden",
            unended(Some(hide("a", MIDNIGHT + HOUR))),
            nothing,
            true,
        ),
        ("at your turn", unended(None), nothing, false),
        ("running", runs, nothing, false),
        ("running and hidden", runs_hidden, nothing, false),
        ("asking and hidden", asks, nothing, false),
        ("open on the page", ended("a", "p1", MIDNIGHT), open, false),
    ];
    for (name, lines, wait, moves) in rows {
        let folder = Folder::new();
        folder.write(&lines);
        let mut running = folder.start(MIDNIGHT + 3 * DAY);
        wait(&running);
        running.pass_at(MIDNIGHT + 12 * DAY);
        assert_eq!(running.in_memory().is_empty(), moves, "{name}");
        assert_eq!(folder.stored().is_empty(), !moves, "{name}");
    }

    let folder = Folder::new();
    folder.write(&ended("a", "p1", MIDNIGHT));
    let mut running = folder.start(MIDNIGHT + 3 * DAY);
    for (day, status) in [(12, "extracting"), (13, "open"), (14, "answered")] {
        running.app.cards().put_round(round(status)).unwrap();
        running.pass_at(MIDNIGHT + day * DAY);
        let stays = running.in_memory() == ["a"];
        assert_eq!(stays, status != "answered", "its round is {status}");
    }
}

/// A summary that waits for Daniel to open its turn keeps the session in memory while plotkeeper runs.
#[test]
fn a_session_with_a_summary_to_come_stays_in_memory() {
    let folder = Folder::new();
    folder.write(&turn("b", "b1", MIDNIGHT));
    let mut running = folder.start(MIDNIGHT);
    running.app.core().set_summaries_on_open(true);
    let mut lines = ended("a", "p1", MIDNIGHT);
    let stop = lines.iter_mut().find(|l| l["hook_event_name"] == "Stop");
    stop.unwrap()["last_assistant_message"] = "A long reply to sum up. ".repeat(60).into();
    folder.write(&lines);
    running.pass_at(MIDNIGHT + 2 * HOUR);
    let began = std::time::Instant::now();
    while !running.app.writing.busy("a") {
        assert!(
            began.elapsed() < std::time::Duration::from_secs(10),
            "it waits"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
        running.follower.pass();
    }
    running.pass_at(MIDNIGHT + 12 * DAY);
    assert_eq!(running.in_memory(), ["a", "b"]);
}

/// However many sessions are stored, the saved state and memory hold the others alone.
#[test]
fn memory_and_the_saved_state_do_not_grow_with_the_stored_sessions() {
    let sizes = [10, 100].map(|stored| {
        let folder = Folder::new();
        for index in 0..stored {
            folder.write(&ended(&format!("a{index}"), "p1", MIDNIGHT));
        }
        folder.write(&turn("b", "b1", MIDNIGHT + 12 * DAY));
        let running = folder.start(MIDNIGHT + 12 * DAY);
        assert_eq!(folder.stored().len(), stored);
        assert_eq!(running.in_memory(), ["b"]);
        let state = std::fs::read_to_string(folder.path("studio-state.json")).unwrap();
        let (_, state) = state.split_once('\n').unwrap();
        let mut state: Value = serde_json::from_str(state).unwrap();
        // How long each check took, one number a run: the studio's, not a session's.
        state.as_object_mut().unwrap().remove("durations");
        state.to_string().len()
    });
    assert_eq!(sizes[0], sizes[1]);
}

/// An id is what an agent says, so one that is no file's name still has a file, in the folder, and comes back.
#[test]
fn an_id_that_is_no_file_name_has_a_file_too() {
    let folder = Folder::new();
    let id = "../c:d é";
    folder.write(&ended(id, "p1", MIDNIGHT));
    let mut running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(folder.stored(), ["%2e%2e%2fc%3ad%20%c3%a9"]);
    folder.write(&ended(id, "p2", MIDNIGHT + 12 * DAY));
    running.pass_at(MIDNIGHT + 12 * DAY);
    assert_eq!(running.turns(id), ["p1", "p2"]);
}

/// A turn's line goes from `turn-files.jsonl` once its session's file has its files, and no other: not of a session in memory,
/// of one that is nowhere, nor one whose turn has other trees, so its files are not in the file.
#[test]
fn only_the_turn_files_in_a_sessions_own_file_leave_the_kept_ones() {
    let folder = Folder::new();
    folder.write(&ended("a", "p1", MIDNIGHT));
    folder.write(&ended("a", "p2", MIDNIGHT + 2 * HOUR));
    folder.write(&ended("b", "b1", MIDNIGHT + 11 * DAY));
    let theirs = [
        kept("a", 1, "other"),
        kept("b", 0, "b1"),
        kept("c", 0, "c1"),
    ]
    .concat();
    folder.append(KEPT, &(kept("a", 0, "p1") + &theirs));
    folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(folder.stored(), ["a"]);
    assert_eq!(std::fs::read_to_string(folder.path(KEPT)).unwrap(), theirs);
}

/// A session whose file could not be written, or does not read back as the session, stays in memory and in the saved state;
/// the others move, and it does at a later start.
// @law: stored-before-forgotten
#[test]
fn a_session_whose_file_fails_stays_in_memory() {
    let folder = Folder::new();
    folder.write(&ended("a", "p1", MIDNIGHT));
    folder.write(&ended("b", "b1", MIDNIGHT));
    std::fs::create_dir_all(folder.path("sessions/a.session")).unwrap();
    let running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(running.in_memory(), ["a"]);
    let state = std::fs::read_to_string(folder.path("studio-state.json")).unwrap();
    assert!(state.contains("\"p1\"") && !state.contains("\"b1\""));
    drop(running);

    std::fs::remove_dir(folder.path("sessions/a.session")).unwrap();
    let running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(running.in_memory(), [""; 0]);
    assert_eq!(folder.stored(), ["a", "b"]);

    // Questions nested so deep that their hook line can just be read, and the file, where they lie deeper, can't.
    let deep = "[".repeat(125) + &"]".repeat(125);
    let ask = json!({ "prompt_id": "p1", "tool_name": "AskUserQuestion", "tool_use_id": "q1",
        "tool_input": { "questions": serde_json::from_str::<Value>(&deep).unwrap() } });
    let folder = Folder::new();
    let mut lines = ended("a", "p1", MIDNIGHT);
    lines.insert(1, line("a", "PreToolUse", MIDNIGHT + 1, ask.clone()));
    lines.insert(2, line("a", "PostToolUse", MIDNIGHT + 2, ask));
    folder.write(&lines);
    folder.write(&ended("b", "b1", MIDNIGHT));
    let running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(folder.stored(), ["a", "b"]);
    assert_eq!(running.in_memory(), ["a"], "its file does not read back");

    // Where the folder should be is a file: no session can be stored, and none leaves.
    let folder = Folder::new();
    folder.write(&ended("a", "p1", MIDNIGHT));
    folder.append("sessions", "");
    assert_eq!(folder.start(MIDNIGHT + 12 * DAY).in_memory(), ["a"]);
}

/// A stored session's file that can't be read, or that a newer plotkeeper wrote, is never written over: the session's later
/// lines make a session of their own beside it, which stays in memory, and the log's own lines of it are applied.
#[test]
fn a_file_that_cannot_be_read_stays_as_it_is() {
    type Damage = fn(Vec<u8>) -> Vec<u8>;
    let rows: [(&str, Damage, &[&str]); 4] = [
        (
            "cut short",
            |bytes| bytes[..bytes.len() - 20].to_vec(),
            &["p2"],
        ),
        ("no summary", |bytes| bytes[40..].to_vec(), &["p2"]),
        (
            "newer",
            |bytes| {
                let mut newer = bytes;
                newer.splice(..12, *b"{\"version\":2");
                newer
            },
            &["p2"],
        ),
        ("whole", |bytes| bytes, &["p1", "p2"]),
    ];
    for (name, damage, turns) in rows {
        let folder = Folder::new();
        folder.write(&ended("a", "p1", MIDNIGHT));
        folder.start(MIDNIGHT + 12 * DAY);
        let file = folder.path("sessions/a.session");
        let bytes = damage(std::fs::read(&file).unwrap());
        std::fs::write(&file, &bytes).unwrap();

        folder.write(&ended("a", "p2", MIDNIGHT + 12 * DAY));
        let mut running = folder.start(MIDNIGHT + 13 * DAY);
        assert_eq!(running.turns("a"), turns, "{name}");
        running.pass_at(MIDNIGHT + 23 * DAY);
        let stays = std::fs::read(&file).unwrap() == bytes;
        assert_eq!(stays, name != "whole", "{name}");
        assert_eq!(running.in_memory().is_empty(), name == "whole", "{name}");
    }
}

/// Each saved state of the format this plotkeeper reads, from a build that kept every session in it, gives each of its
/// sessions a file at the first start that finds them old, also when the log has none of their lines, and loses none.
#[test]
fn the_first_start_moves_every_old_session_of_an_older_state() {
    let samples =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../understanding/tests/fixtures/stored");
    for (sample, day, length) in [
        ("state-v19", "2026-12-01.jsonl", 14_384),
        ("state-v19-2", "2026-12-24.jsonl", 3_476),
        ("state-v19-3", "2026-12-26.jsonl", 1_450),
    ] {
        let state = std::fs::read(samples.join(sample).join("studio-state.json")).unwrap();
        let mut whole = studio_core::Studio::default();
        let at = whole.resume(&state, |file| (file == day).then_some(length));
        assert!(at.is_some(), "{sample} is taken");
        let ids: Vec<String> = (whole.sessions().iter())
            .chain(&whole.hidden_sessions())
            .map(|s| s.agent.id.clone())
            .collect();

        let folder = Folder::new();
        std::fs::write(folder.path("studio-state.json"), state).unwrap();
        // The log is there to its length, with none of the sessions' lines in it, and then each one's end.
        let filler = " ".repeat(length as usize - 1) + "\n";
        folder.append(&format!("events/{day}"), &filler);
        for id in &ids {
            let last = whole.session(id).unwrap().agent.last_event_at;
            let end = end(id, last + 1).to_string();
            folder.append(&format!("events/{day}"), &format!("{end}\n"));
            whole.replay(&end);
        }
        let running = folder.start(1_798_279_309_300 + 40 * DAY);
        assert_eq!(running.in_memory(), [""; 0], "{sample}");
        let files = running.app.session_files();
        for id in &ids {
            let stored = files.load(id).unwrap();
            assert_eq!(Some(stored), whole.stored(id), "{sample}: {id}");
        }
        assert_eq!(folder.stored().len(), ids.len(), "{sample}");
        drop(files);
    }
}

/// The frozen files of the format, one of a session with a `/clear` alias, a worker, a file list, an answered question and a
/// name of its own, and one of agy's, read back whole. A newer version adds its samples beside these
/// (`understanding/tests/fixtures/stored/README.md`).
// @law: old-stored-files-load
#[test]
fn the_frozen_session_files_of_version_1_load() {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../understanding/tests/fixtures/stored/session-v1");
    let folder = Folder::new();
    std::fs::create_dir(folder.path("sessions")).unwrap();
    for name in ["sample", "agy"] {
        let to = folder.path(&format!("sessions/{name}.session"));
        std::fs::copy(samples.join(format!("{name}.session")), to).unwrap();
    }
    let files = studio_server::SessionFiles::open(folder.path("sessions"));

    let summary = files.find("sample-2").expect("by its alias");
    assert_eq!(summary.ids, ["sample", "sample-2"]);
    let through = &summary.through;
    assert_eq!(
        (through.file.as_str(), through.offset),
        ("2026-12-03.jsonl", 143)
    );
    assert_eq!(
        (
            summary.name.as_str(),
            summary.project.as_str(),
            summary.folder.as_str()
        ),
        ("Sample name", "/w/app", "/w/app")
    );
    assert_eq!((summary.agent.as_str(), summary.turns), ("claude", 2));
    assert_eq!(
        (summary.ended, summary.hidden, summary.off_list),
        (true, false, false)
    );
    assert_eq!(summary.last_event_at, 1_796_180_400_000);
    assert_eq!(summary.roots, ["/w/app"]);

    let mut studio = studio_core::Studio::default();
    studio.come_back(files.load("sample-2").unwrap());
    let session = studio.session("sample-2").expect("by its alias");
    let turns: Vec<_> = (session.turns.iter())
        .map(|t| {
            (
                t.prompt.as_str(),
                t.files.as_ref().map(|f| f.files.len()),
                t.checks.len(),
            )
        })
        .collect();
    assert_eq!(
        turns,
        [("Add a counter", Some(1), 1), ("Document it", None, 1)]
    );
    assert_eq!(session.agents[0].agent.id, "worker-1");
    assert_eq!(session.ledger.rows().len(), 5);

    assert_eq!(files.find("agy").unwrap().name, "Look around");
    studio.come_back(files.load("agy").unwrap());
    // Its conversation came with it: the prompt it already had, given again, is a wake-up.
    for line in &agy("agy", "Look around", 4, 1_796_300_000_000)[..2] {
        studio.replay(&line.to_string());
    }
    let turns = studio.session("agy").unwrap().turns.iter();
    assert_eq!(turns.map(|t| t.wake_up).collect::<Vec<_>>(), [false, true]);
}

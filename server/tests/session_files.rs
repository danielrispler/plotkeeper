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
use studio_test_support::git;
use studio_understanding::{
    CardStore, Effects, FakeWriter, MapParts, PartGroup, RiskNotes, TurnPaths,
};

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
    fn map_parts(&self, _: &str) -> Option<MapParts> {
        Some(MapParts {
            project: "/w/app".into(),
            parts: Vec::new(),
        })
    }
    /// Every path is a part of its own.
    fn part_groups(&self, changed: &[TurnPaths]) -> Vec<PartGroup> {
        let paths = changed
            .iter()
            .flat_map(|t| t.paths.iter().map(|path| (t.turn, path)));
        let groups = paths.map(|(turn, path)| PartGroup {
            part: path.clone(),
            paths: vec![path.clone()],
            turns: vec![turn],
        });
        groups.collect()
    }
}

struct NoPage;

impl studio_server::api::Page for NoPage {
    fn focus(&self, _: bool) {}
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

    /// The page's call `name`.
    fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        studio_server::api::call(&self.app, &NoPage, name, args).map_err(|e| match e {
            studio_server::api::Failure::Failed(why) => why,
            other => panic!("{name}: {other:?}"),
        })
    }

    /// The first page of History's `view` that `query` matches.
    fn history(&self, view: &str, query: &str) -> Value {
        let args = json!({ "view": view, "query": query, "before": null });
        self.call("history", args).unwrap()
    }

    /// The ids of the rows of a view, those that can't be read with a `!` after them.
    fn rows(&self, view: &str, query: &str) -> Vec<String> {
        shown(&self.history(view, query))
    }

    /// The ended sessions page by page, as the page asks for them: how many rows each page has, then every row's id.
    fn pages(&self) -> (Vec<usize>, Vec<String>) {
        let (mut before, mut pages, mut ids) = (Value::Null, Vec::new(), Vec::new());
        loop {
            let args = json!({ "view": "ended", "query": "", "before": before });
            let page = self.call("history", args).unwrap();
            let rows = page["rows"].as_array().unwrap();
            pages.push(rows.len());
            ids.extend(shown(&page));
            if page["more"] == false {
                return (pages, ids);
            }
            before = rows.last().unwrap().clone();
        }
    }

    fn turns(&self, id: &str) -> Vec<String> {
        let core = self.app.core();
        let session = core.session(id).expect("in memory");
        let turns = session.turns.iter().map(|t| t.prompt.clone()).collect();
        drop(core);
        turns
    }
}

fn shown(history: &Value) -> Vec<String> {
    let rows = history["rows"].as_array().unwrap().iter();
    let mark = |row: &Value| if row["unreadable"] == true { "!" } else { "" };
    rows.map(|row| format!("{}{}", row["id"].as_str().unwrap(), mark(row)))
        .collect()
}

/// Waits for what a thread of the server's own does.
fn wait_for(what: &str, done: impl Fn() -> bool) {
    let began = std::time::Instant::now();
    while !done() {
        assert!(
            began.elapsed() < std::time::Duration::from_secs(10),
            "{what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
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
            studio_server::select(&running.app, Some(life.id.into())).unwrap();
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

/// When the log lost the lines between a session's file and what an older plotkeeper read of it, the two can't be one session
/// again: History has a row of each, the file's says that it does not open, and neither is lost.
#[test]
fn a_file_the_log_no_longer_reaches_keeps_its_row_beside_the_later_part() {
    let removed: fn(PathBuf) = |day| std::fs::remove_file(day).unwrap();
    let cut: fn(PathBuf) = |day| {
        let text = std::fs::read_to_string(&day).unwrap();
        std::fs::write(&day, text.split_inclusive('\n').next().unwrap()).unwrap();
    };
    for lose in [removed, cut] {
        the_log_loses_what_followed_a_file(lose);
    }
}

/// The later part of a session that went on by a `/clear` has the second id, which names it alone from then on: its next lines
/// go to it, and the file's session opens and goes on beside it, also once both are stored again.
#[test]
fn a_later_part_under_a_second_id_is_a_session_of_its_own() {
    let folder = Folder::new();
    folder.write(&turn("a", "p1", MIDNIGHT));
    folder.write(&[
        line(
            "a",
            "SessionEnd",
            MIDNIGHT + HOUR,
            json!({ "reason": "clear" }),
        ),
        line(
            "a-2",
            "SessionStart",
            MIDNIGHT + HOUR + 1,
            json!({ "source": "clear" }),
        ),
        end("a-2", MIDNIGHT + 2 * HOUR),
    ]);
    folder.write(&turn("b", "b1", MIDNIGHT + 12 * DAY));
    let running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(folder.stored(), ["a"]);
    let row = running.call("history_row", json!({ "id": "a-2" })).unwrap();
    assert_eq!(row["id"], "a", "one session still");
    drop(running);
    as_an_older_one(&folder, |folder| {
        folder.write(&ended("a-2", "p2", MIDNIGHT + 13 * DAY));
        folder.start(MIDNIGHT + 13 * DAY);
    });
    let day = studio_workbench::clock::utc_date(MIDNIGHT + 12 * DAY);
    std::fs::remove_file(folder.path(&format!("events/{day}.jsonl"))).unwrap();

    let mut turns = [vec!["p1"], vec!["p2"]];
    let check = |running: &Running, turns: &[Vec<&str>; 2]| {
        let mut rows = running.rows("ended", "");
        // Its agent, which never ran, is found gone at some pass.
        rows.retain(|row| row != "b");
        rows.sort();
        assert_eq!(rows, ["a", "a-2"], "{turns:?}");
        for (id, turns) in ["a", "a-2"].into_iter().zip(turns) {
            let row = running.call("history_row", json!({ "id": id })).unwrap();
            assert_eq!(
                (&row["id"], &row["turns"]),
                (&json!(id), &json!(turns.len()))
            );
            running.call("select", json!({ "id": id })).unwrap();
            assert_eq!(&running.turns(id), turns);
        }
    };
    let mut running = folder.start(MIDNIGHT + 14 * DAY);
    check(&running, &turns);
    for (at, id, prompt) in [(1, "a-2", "p3"), (0, "a", "p4"), (1, "a-2", "p5")] {
        folder.write(&ended(id, prompt, MIDNIGHT + 14 * DAY));
        running.pass_at(MIDNIGHT + 14 * DAY);
        turns[at].push(prompt);
        let back = running.in_memory().contains(&"a".into());
        assert_eq!(back, prompt != "p3", "only its own line brings it back");
        check(&running, &turns);
    }
    running.call("select", json!({ "id": null })).unwrap();
    running.pass_at(MIDNIGHT + 23 * DAY);
    for now in [23, 24] {
        assert!(!running.in_memory().contains(&"a".into()));
        assert!(folder.stored().contains(&"a-2".into()));
        check(&running, &turns);
        running = folder.start(MIDNIGHT + now * DAY);
    }
    folder.write(&ended("a-2", "p6", MIDNIGHT + 24 * DAY));
    running.pass_at(MIDNIGHT + 24 * DAY);
    turns[1].push("p6");
    check(&running, &turns);
}

/// A folder with two stored sessions that share an id. `a` went on as `a-2` and then as `a-3` by a `/clear` each, and was
/// stored. An older plotkeeper then read a new turn of `a-2`, which it knew nothing of, and the log lost the day in between.
/// So the file of `a` has the ids `a`, `a-2` and `a-3`, and `a-2` is a session of its own. Both are hidden when `hidden`.
fn two_with_one_id(hidden: bool) -> Folder {
    let folder = one_id_met_again(hidden);
    folder.start(MIDNIGHT + 23 * DAY);
    assert_eq!(folder.stored(), ["a", "a-2", "b"]);
    folder
}

/// [`two_with_one_id`] before `a-2` has a file: it is in the saved state.
fn one_id_met_again(hidden: bool) -> Folder {
    let folder = Folder::new();
    let clear = json!({ "reason": "clear" });
    let start = json!({ "source": "clear" });
    folder.write(&turn("a", "p1", MIDNIGHT));
    folder.write(&[
        line("a", "SessionEnd", MIDNIGHT + HOUR, clear.clone()),
        line("a-2", "SessionStart", MIDNIGHT + HOUR + 1, start.clone()),
        line("a-2", "SessionEnd", MIDNIGHT + 2 * HOUR, clear),
        line("a-3", "SessionStart", MIDNIGHT + 2 * HOUR + 1, start),
        end("a-3", MIDNIGHT + 3 * HOUR),
    ]);
    let hides = |id: &str, at: u64| hidden.then(|| hide(id, at));
    folder.write(hides("a", MIDNIGHT + 4 * HOUR).as_slice());
    folder.write(&ended("b", "b1", MIDNIGHT + 12 * DAY));
    folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(folder.stored(), ["a"]);
    as_an_older_one(&folder, |folder| {
        folder.write(&ended("a-2", "p2", MIDNIGHT + 13 * DAY));
        folder.write(hides("a-2", MIDNIGHT + 13 * DAY + 2 * HOUR).as_slice());
        folder.start(MIDNIGHT + 13 * DAY);
    });
    let day = studio_workbench::clock::utc_date(MIDNIGHT + 12 * DAY);
    std::fs::remove_file(folder.path(&format!("events/{day}.jsonl"))).unwrap();
    folder
}

/// Whatever Daniel does with an id reaches the session that has it as its own, wherever the session that has it as a `/clear`
/// alias is, and leaves that one as it was.
#[test]
fn an_id_reaches_the_session_that_has_it_as_its_own() {
    type Place = fn(&Folder, &mut Running);
    const NOW: u64 = MIDNIGHT + 23 * DAY;
    let places: [(&str, Place); 3] = [
        ("in its file", |_, _| {}),
        ("in the slot", |_, running| {
            running.call("select", json!({ "id": "a" })).unwrap();
        }),
        ("in memory", |folder, running| {
            folder.write(&[rename("a", NOW)]);
            running.pass_at(NOW);
            assert_eq!(running.in_memory(), ["a"]);
        }),
    ];
    let facts = |running: &Running, id: &str| {
        let row = running.call("history_row", json!({ "id": id })).unwrap();
        assert_eq!(
            (&row["id"], &row["unreadable"]),
            (&json!(id), &json!(false))
        );
        (
            row["name"].as_str().unwrap().to_owned(),
            row["hidden"] == true,
            row["turns"].as_u64().unwrap(),
        )
    };
    for hidden in [false, true] {
        let folder = two_with_one_id(hidden);
        let names = files_of(&folder);
        for (place, put) in places {
            for id in ["a-2", "a"] {
                let actions: &[&str] = if hidden {
                    &["unhide"]
                } else {
                    &["open", "hide", "rename", "ruled out", "a new turn"]
                };
                for action in actions {
                    let name = format!("{action} {id}, a {place}");
                    let folder = Folder::new();
                    for (file, bytes) in &names {
                        std::fs::create_dir_all(folder.0.path().join(file).parent().unwrap())
                            .unwrap();
                        std::fs::write(folder.0.path().join(file), bytes).unwrap();
                    }
                    let mut running = folder.start(NOW);
                    put(&folder, &mut running);
                    let other = if id == "a" { "a-2" } else { "a" };
                    let (mut given, kept) = (facts(&running, id), facts(&running, other));
                    let lines = match *action {
                        "open" => {
                            let opened = running.call("select", json!({ "id": id })).unwrap();
                            assert_eq!(opened["session"]["id"], id, "{name}");
                            vec![]
                        }
                        "ruled out" => {
                            // It has no transcript to read, which is said once the session was found.
                            let args = json!({ "session": id, "redo": false });
                            running.call("ruled_out_plan", args).unwrap_err();
                            assert!(running.in_memory().contains(&id.into()), "{name}");
                            vec![]
                        }
                        "hide" => {
                            given.1 = true;
                            vec![hide(id, NOW)]
                        }
                        "unhide" => {
                            given.1 = false;
                            vec![line(id, "StudioUnhide", NOW, json!({}))]
                        }
                        "rename" => {
                            given.0 = "Named".into();
                            vec![line(
                                id,
                                "StudioRename",
                                NOW,
                                json!({ "studio_name": "Named" }),
                            )]
                        }
                        _ => {
                            given.2 += 1;
                            ended(id, "p9", NOW)
                        }
                    };
                    folder.write(&lines);
                    running.pass_at(NOW);
                    assert_eq!(facts(&running, id), given, "{name}");
                    assert_eq!(facts(&running, other), kept, "{name}: the other one");
                }
            }
        }
    }
}

/// The lines of two sessions that share an id go each to its own, by an alias that no other session has too, and each turn is in
/// one of them: after every line, after a restart, after a read of the whole log, and once both were stored again.
#[test]
fn the_lines_of_two_sessions_that_share_an_id_stay_apart() {
    let folder = one_id_met_again(false);
    let check = |running: &Running, turns: &[Vec<&str>; 2], name: &str| {
        for (id, turns) in ["a", "a-2"].into_iter().zip(turns) {
            running.call("select", json!({ "id": id })).unwrap();
            assert_eq!(&running.turns(id), turns, "{name}: {id}");
        }
        let mut rows = running.rows("ended", "");
        rows.sort();
        assert_eq!(rows, ["a", "a-2", "b"], "{name}");
        running.call("select", json!({ "id": null })).unwrap();
    };
    let mut turns = [vec!["p1"], vec!["p2"]];
    let mut running = folder.start(MIDNIGHT + 14 * DAY);
    assert_eq!(running.in_memory(), ["a-2", "b"]);
    running.call("select", json!({ "id": "a" })).unwrap();
    running.pass_at(MIDNIGHT + 23 * DAY);
    assert_eq!(folder.stored(), ["a", "a-2", "b"]);
    check(&running, &turns, "stored while the other one was open");

    for (day, id, at, prompt) in [
        (23, "a-3", 0, "p3"),
        (23, "a-2", 1, "p4"),
        (32, "a-3", 0, "p5"),
        (32, "a-2", 1, "p6"),
        (41, "a-2", 1, "p7"),
        (41, "a-3", 0, "p8"),
    ] {
        let now = MIDNIGHT + day * DAY;
        running.pass_at(now);
        if ["p3", "p5", "p7"].contains(&prompt) {
            assert_eq!(running.in_memory(), [""; 0], "{prompt}: both are stored");
        }
        folder.write(&ended(id, prompt, now));
        running.pass_at(now);
        turns[at].push(prompt);
        check(&running, &turns, prompt);
        running = folder.start(now);
        check(&running, &turns, &format!("{prompt}, restarted"));
        std::fs::remove_file(folder.path("studio-state.json")).unwrap();
        running = folder.start(now);
        check(&running, &turns, &format!("{prompt}, the state refused"));
    }
}

/// A file that lists an id as an alias has no say over the session that has it as its own: a start takes nothing from that one,
/// though the log still reaches the file. Here the file could not be read when the later part came, and can again.
#[test]
fn a_start_leaves_a_session_whole_beside_a_file_that_lists_its_id() {
    let folder = Folder::new();
    folder.write(&turn("a", "p1", MIDNIGHT));
    let (clear, start) = (json!({ "reason": "clear" }), json!({ "source": "clear" }));
    folder.write(&[
        line("a", "SessionEnd", MIDNIGHT + HOUR, clear),
        line("a-2", "SessionStart", MIDNIGHT + HOUR + 1, start),
        end("a-2", MIDNIGHT + 2 * HOUR),
    ]);
    folder.write(&ended("b", "b1", MIDNIGHT + 12 * DAY));
    folder.start(MIDNIGHT + 12 * DAY);
    let file = folder.path("sessions/a.session");
    let whole = std::fs::read(&file).unwrap();
    std::fs::write(&file, &whole[..whole.len() - 20]).unwrap();
    folder.write(&ended("a-2", "p2", MIDNIGHT + 13 * DAY));
    folder.start(MIDNIGHT + 13 * DAY);
    folder.start(MIDNIGHT + 23 * DAY);
    assert_eq!(folder.stored(), ["a", "a-2", "b"]);

    std::fs::write(&file, &whole).unwrap();
    folder.write(&ended("a-2", "p3", MIDNIGHT + 23 * DAY));
    folder.write(&ended("b", "b2", MIDNIGHT + 24 * DAY));
    folder.start(MIDNIGHT + 24 * DAY);
    let day = studio_workbench::clock::utc_date(MIDNIGHT + 23 * DAY);
    std::fs::remove_file(folder.path(&format!("events/{day}.jsonl"))).unwrap();
    let running = folder.start(MIDNIGHT + 24 * DAY);
    for (id, turns) in [("a-2", &["p2", "p3"][..]), ("a", &["p1"])] {
        running.call("select", json!({ "id": id })).unwrap();
        assert_eq!(running.turns(id), turns);
    }
}

/// Every file under `folder` with its bytes, by its path in it.
fn files_of(folder: &Folder) -> BTreeMap<PathBuf, Vec<u8>> {
    let (mut files, mut folders) = (BTreeMap::new(), vec![folder.0.path().to_owned()]);
    while let Some(within) = folders.pop() {
        for entry in std::fs::read_dir(within).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(folder.0.path()).unwrap().to_owned();
                files.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn the_log_loses_what_followed_a_file(lose: fn(PathBuf)) {
    let folder = Folder::new();
    folder.write(&ended("a", "p1", MIDNIGHT));
    folder.write(&turn("b", "b1", MIDNIGHT + 12 * DAY));
    folder.start(MIDNIGHT + 12 * DAY);
    let bytes = std::fs::read(folder.path("sessions/a.session")).unwrap();
    as_an_older_one(&folder, |folder| {
        folder.write(&ended("a", "p2", MIDNIGHT + 13 * DAY));
        folder.start(MIDNIGHT + 13 * DAY);
    });
    let day = studio_workbench::clock::utc_date(MIDNIGHT + 12 * DAY);
    lose(folder.path(&format!("events/{day}.jsonl")));

    // The second start would store what memory has, if that did not lose the file's turns.
    for now in [MIDNIGHT + 14 * DAY, MIDNIGHT + 23 * DAY] {
        let running = folder.start(now);
        assert_eq!(running.rows("ended", ""), ["a", "a!"]);
        assert_eq!(running.rows("ended", "p1"), ["a!"]);
        assert_eq!(running.history("ended", "")["history"], 2);
        running.call("select", json!({ "id": "a" })).unwrap();
        assert_eq!(running.turns("a"), ["p2"]);
        assert!(std::fs::read(folder.path("sessions/a.session")).unwrap() == bytes);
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
        studio_server::select(&running.app, Some("a".into())).unwrap();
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

/// What a transcript says for a turn alone, which no saved state holds, keeps no session in memory: one that was read before a
/// restart, or whose last turn never stopped, is stored as any other. The transcript has a line of each kind that says something.
#[test]
fn a_session_is_stored_whatever_its_transcript_said_last() {
    let handback = r#"<agent-message from="w1">Looked.</agent-message>"#;
    // After every event of the test.
    let at = "2100-01-01T00:00:00.000Z";
    let user = |content: &str| json!({ "type": "user", "timestamp": at, "message": { "content": content } });
    let mut woken = user(handback);
    woken["isMeta"] = true.into();
    let notice = |text: &str| json!({ "type": "system", "content": text });
    let said = json!({ "type": "assistant", "timestamp": at, "gitBranch": "dates", "effort": "high", "message": { "model": "claude-opus-5-6",
        "usage": { "input_tokens": 10 }, "content": [{ "type": "text", "text": "Done." }, { "type": "tool_use", "name": "Read" }] } });
    let transcript = [
        user("p1"),
        woken,
        notice("Usage limit reached · continuing automatically at 10:10pm"),
        notice("Usage limit reset"),
        notice("Automatic continue cancelled"),
        said,
    ];
    let transcript: String = transcript.iter().map(|line| format!("{line}\n")).collect();
    for (name, stops) in [
        ("read at a start", true),
        ("ended in the turn it woke", false),
    ] {
        let folder = Folder::new();
        folder.append("a.jsonl", &transcript);
        let mut lines = turn("a", "p1", MIDNIGHT);
        if !stops {
            let wake = json!({ "prompt": handback, "prompt_id": "p2" });
            lines.push(line("a", "UserPromptSubmit", MIDNIGHT + HOUR, wake));
        }
        for line in &mut lines {
            line["transcript_path"] = folder.path("a.jsonl").to_str().unwrap().into();
        }
        folder.write(&lines);
        let mut running = folder.start(MIDNIGHT + 2 * HOUR);
        folder.write(&[end("a", MIDNIGHT + 3 * HOUR)]);
        running.pass_at(MIDNIGHT + 3 * HOUR);
        running.pass_at(MIDNIGHT + 12 * DAY);
        assert_eq!(folder.stored(), ["a"], "{name}");
        assert_eq!(running.in_memory(), [""; 0], "{name}");
    }
}

/// However many sessions are stored, the saved state and memory hold the others alone.
/// An end of a session plotkeeper does not have makes none (spec #1521, decision 9), but a stored one it has: its file is
/// brought back first, live and at a start.
#[test]
fn a_late_end_reaches_a_stored_session() {
    for live in [true, false] {
        let folder = Folder::new();
        folder.write(&ended("a", "p1", MIDNIGHT));
        folder.write(&turn("b", "b1", MIDNIGHT + 12 * DAY));
        let mut running = folder.start(MIDNIGHT + 12 * DAY);
        assert_eq!(folder.stored(), ["a"]);
        folder.write(&[
            end("a", MIDNIGHT + 13 * DAY),
            end("never", MIDNIGHT + 13 * DAY),
        ]);
        if live {
            running.pass_at(MIDNIGHT + 13 * DAY);
        } else {
            drop(running);
            running = folder.start(MIDNIGHT + 13 * DAY);
        }
        assert_eq!(running.in_memory(), ["a", "b"], "live: {live}");
        assert_eq!(running.turns("a"), ["p1"], "live: {live}");
    }
}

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

    let deep = "[".repeat(125) + &"]".repeat(125);
    let number = "9.383354118578802";
    for (name, questions) in [
        // Their hook line can just be read, and the file, where they lie deeper, can't.
        ("nested too deep", serde_json::from_str(&deep).unwrap()),
        // `serde_json` reads some numbers of 16 digits as the one beside them, so its file's is another than the log gave.
        ("a number that reads as another", json!(number)),
    ] {
        let ask = json!({ "prompt_id": "p1", "tool_name": "AskUserQuestion", "tool_use_id": "q1",
            "tool_input": { "questions": questions } });
        let folder = Folder::new();
        let mut lines = ended("a", "p1", MIDNIGHT);
        lines.insert(1, line("a", "PreToolUse", MIDNIGHT + 1, ask.clone()));
        lines.insert(2, line("a", "PostToolUse", MIDNIGHT + 2, ask));
        folder.write(&lines);
        folder.write(&ended("b", "b1", MIDNIGHT));
        // The number as an agent writes it, digit by digit.
        let day = studio_workbench::clock::utc_date(MIDNIGHT);
        let day = folder.path(&format!("events/{day}.jsonl"));
        let log = std::fs::read_to_string(&day).unwrap();
        std::fs::write(&day, log.replace(&format!("\"{number}\""), number)).unwrap();
        let running = folder.start(MIDNIGHT + 12 * DAY);
        assert_eq!(folder.stored(), ["a", "b"], "{name}");
        assert_eq!(running.in_memory(), ["a"], "its file is another: {name}");
    }

    // Where the folder should be is a file: no session can be stored, and none leaves, also once the folder can be made, as
    // that start can't tell what is stored.
    let folder = Folder::new();
    folder.write(&ended("a", "p1", MIDNIGHT));
    folder.append("sessions", "");
    let mut running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(running.in_memory(), ["a"]);
    std::fs::remove_file(folder.path("sessions")).unwrap();
    running.pass_at(MIDNIGHT + 13 * DAY);
    assert_eq!(running.in_memory(), ["a"]);
    assert_eq!(folder.start(MIDNIGHT + 13 * DAY).in_memory(), [""; 0]);
}

/// A session that Daniel opens while its file is written stays in memory, open, and moves once he left it.
#[test]
fn a_session_opened_while_its_file_is_written_stays_in_memory() {
    let folder = Folder::new();
    folder.write(&ended("a", "p1", MIDNIGHT));
    let mut running = folder.start(MIDNIGHT + 3 * DAY);
    running.clock.store(MIDNIGHT + 12 * DAY, Ordering::Release);
    let Running { app, follower, .. } = &mut running;
    // The write waits for the card store, after it chose the sessions and made their folder.
    let cards = app.cards();
    std::thread::scope(|threads| {
        threads.spawn(|| follower.pass());
        wait_for("no session is written", || folder.path("sessions").exists());
        app.core().select("a");
        drop(cards);
    });
    assert_eq!(folder.stored(), ["a"]);
    assert_eq!(running.in_memory(), ["a"]);
    let selected = running.call("selected", json!({})).unwrap();
    assert_eq!(selected["session"]["id"], "a");

    running.call("select", json!({ "id": null })).unwrap();
    running.pass_at(MIDNIGHT + 13 * DAY);
    assert_eq!(running.in_memory(), [""; 0]);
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
        ("state-v19-4", "2026-12-26.jsonl", 578),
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

/// `lines` as those of a session whose agent runs: this process.
fn alive(mut lines: Vec<Value>) -> Vec<Value> {
    lines[0]["studio_pid"] = std::process::id().into();
    lines
}

/// `lines` as those of a session that works in `folder`.
fn within(folder: &str, mut lines: Vec<Value>) -> Vec<Value> {
    for line in &mut lines {
        line["cwd"] = folder.into();
    }
    lines
}

/// History holds the sessions in memory and those in files together, newest first: the ended and the cleared ones in one view,
/// the hidden ones in the other, each found by its name, its project's name or its branch, whatever the case.
#[test]
fn history_finds_sessions_in_memory_and_in_files() {
    let folder = Folder::new();
    let transcript = folder.path("a.jsonl");
    std::fs::write(
        &transcript,
        "{\"type\":\"user\",\"timestamp\":\"2100-01-01T00:00:00.000Z\",\"gitBranch\":\"feature/dates\",\"message\":{\"content\":\"Fix it\"}}\n",
    )
    .unwrap();
    let mut on_branch = turn("a", "Fix the parser", MIDNIGHT);
    for line in &mut on_branch {
        line["transcript_path"] = transcript.to_str().unwrap().into();
    }
    folder.write(&on_branch);
    let mut running = folder.start(MIDNIGHT + HOUR);
    let late = MIDNIGHT + 8 * DAY;
    folder.write(&[end("a", MIDNIGHT + HOUR)]);
    folder.write(&within(
        "/w/Site",
        ended("b", "Login page", MIDNIGHT + HOUR),
    ));
    folder.write(&ended("c", "Old login", MIDNIGHT + 2 * HOUR));
    folder.write(&[hide("c", MIDNIGHT + 4 * HOUR)]);
    folder.write(&within("/w/Site", ended("d", "Parser again", late)));
    folder.write(&alive(turn("e", "Live parser", late + HOUR)));
    folder.write(&turn("f", "Cleared", late + 2 * HOUR));
    folder.write(&[line("f", "StudioClear", late + 3 * HOUR, json!({}))]);
    folder.write(&alive(turn("g", "Hidden login", late + 3 * HOUR)));
    folder.write(&[hide("g", late + 4 * HOUR)]);
    running.pass_at(MIDNIGHT + 2 * DAY);
    running.pass_at(MIDNIGHT + 9 * DAY);
    assert_eq!(folder.stored(), ["a", "b", "c"]);

    for (view, query, ids) in [
        ("ended", "", vec!["f", "d", "b", "a"]),
        ("hidden", "", vec!["g", "c"]),
        ("ended", " PARSER ", vec!["d", "a"]),
        ("ended", "site", vec!["d", "b"]),
        ("ended", "feature/D", vec!["a"]),
        ("ended", "/w/", vec![]),
        ("ended", "login", vec!["b"]),
        ("hidden", "login", vec!["g", "c"]),
        ("hidden", "parser", vec![]),
    ] {
        let history = running.history(view, query);
        assert_eq!(shown(&history), ids, "{view} {query}");
        assert_eq!(history["more"], false, "{view} {query}");
        let counts = (&history["history"], &history["hidden"]);
        assert_eq!(counts, (&json!(4), &json!(2)), "whatever the query");
    }
    let stored = json!({ "id": "a", "name": "Fix the parser", "project": "/w/app", "folder": "/w/app",
        "branch": "feature/dates", "agent": "claude", "last_event_at": MIDNIGHT + HOUR, "turns": 1,
        "hidden": false, "in_history": true, "unreadable": false });
    assert_eq!(running.history("ended", "dates")["rows"], json!([stored]));
    let row = |id: &str| running.call("history_row", json!({ "id": id })).unwrap();
    assert_eq!(row("a"), stored);
    assert_eq!(
        (&row("c")["hidden"], &row("c")["in_history"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(
        (&row("g")["hidden"], &row("g")["in_history"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(
        (row("e"), row("nobody")),
        (Value::Null, Value::Null),
        "in no view"
    );
}

/// The session that Cursor.app's empty window starts at its launch is in no view until its first prompt (#427), in memory as in
/// its file: no row, and not counted.
#[test]
fn an_empty_windows_session_is_in_no_view_in_memory_or_stored() {
    let cursor = |id: &str, name: &str, at: u64| {
        json!({ "conversation_id": id, "hook_event_name": name, "workspace_roots": [], "prompt": "What is 2 + 2?",
            "generation_id": format!("{id}-1"), "studio_received_ms": at, "studio_agent": "cursor" })
    };
    let folder = Folder::new();
    folder.write(&[
        cursor("empty", "sessionStart", MIDNIGHT),
        cursor("asked", "sessionStart", MIDNIGHT + 1),
        cursor("asked", "beforeSubmitPrompt", MIDNIGHT + 2),
        cursor("asked", "stop", MIDNIGHT + 3),
        cursor("asked", "sessionEnd", MIDNIGHT + HOUR),
        cursor("empty", "sessionEnd", MIDNIGHT + HOUR),
    ]);
    for (now, stored) in [
        (MIDNIGHT + 3 * DAY, vec![]),
        (MIDNIGHT + 12 * DAY, vec!["asked", "empty"]),
    ] {
        let running = folder.start(now);
        assert_eq!(folder.stored(), stored);
        assert_eq!(running.pages(), (vec![1], vec!["asked".into()]));
        assert_eq!(running.history("ended", "")["history"], 1);
        let row = |id: &str| running.call("history_row", json!({ "id": id })).unwrap();
        assert_eq!(
            (&row("empty"), &row("asked")["turns"]),
            (&Value::Null, &json!(1))
        );
    }
}

/// A view gives 100 rows at a time, each page after the last row of the one before, also among sessions of the same moment.
#[test]
fn history_goes_on_after_its_first_hundred_rows() {
    let folder = Folder::new();
    for index in 0..150 {
        folder.write(&ended(&format!("s{index:03}"), "p1", MIDNIGHT));
    }
    for index in 150..230 {
        folder.write(&ended(&format!("s{index:03}"), "p1", MIDNIGHT + 11 * DAY));
    }
    let running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(folder.stored().len(), 150);
    let (pages, ids) = running.pages();
    assert_eq!(pages, [100, 100, 30]);
    let expected = (150..230).chain(0..150).map(|index| format!("s{index:03}"));
    assert_eq!(ids, expected.collect::<Vec<_>>());
}

/// A damaged file and what the log still has of its session are two rows of one id, and of one moment when the log lost only
/// the session's start. A page that ends between them loses neither (#1531).
#[test]
fn a_page_that_ends_between_two_rows_of_one_session_loses_neither() {
    let folder = Folder::new();
    folder.write(&turn("two", "p1", MIDNIGHT));
    folder.write(&ended("two", "p2", MIDNIGHT + DAY));
    for index in 0..99 {
        folder.write(&ended(&format!("s{index:02}"), "p1", MIDNIGHT + 2 * DAY));
    }
    folder.write(&ended("last", "p1", MIDNIGHT + 12 * HOUR));
    folder.start(MIDNIGHT + 12 * DAY);
    index(&folder);
    let file = folder.path("sessions/two.session");
    let bytes = std::fs::read(&file).unwrap();
    std::fs::write(&file, &bytes[..bytes.len() - 20]).unwrap();
    let first_day = studio_workbench::clock::utc_date(MIDNIGHT);
    std::fs::remove_file(folder.path(&format!("events/{first_day}.jsonl"))).unwrap();
    std::fs::remove_file(folder.path("studio-state.json")).unwrap();

    let running = folder.start(MIDNIGHT + 12 * DAY);
    // The file's row has the name of its first prompt, and what the log still has starts at the second.
    wait_for("the damaged row does not say so", || {
        running.rows("ended", "p1").contains(&"two!".into())
    });
    assert_eq!(running.rows("ended", "p2"), ["two"]);
    let (pages, ids) = running.pages();
    assert_eq!(pages, [100, 2]);
    assert_eq!(ids[99..], ["two", "two!", "last"]);
}

/// The rows of the index, by their sessions' ids, once the server has written it for the files there are.
fn index(folder: &Folder) -> BTreeMap<String, String> {
    let read = || -> BTreeMap<String, String> {
        let text = std::fs::read_to_string(folder.path("sessions/index.jsonl")).unwrap_or_default();
        let rows = text.lines().filter_map(|line| {
            let row: Value = serde_json::from_str(line).ok()?;
            Some((
                row["summary"]["ids"][0].as_str()?.to_owned(),
                line.to_owned(),
            ))
        });
        rows.collect()
    };
    wait_for("no index of every file", || {
        let ids = read().into_keys().map(|id| id.replace('%', "%25"));
        ids.collect::<Vec<_>>() == folder.stored()
    });
    read()
}

fn write_index(folder: &Folder, rows: &BTreeMap<String, String>) {
    let text: String = rows.values().map(|row| format!("{row}\n")).collect();
    std::fs::write(folder.path("sessions/index.jsonl"), text).unwrap();
}

/// Whatever is wrong with the index, a start lists each session as its file says, and the index is whole after it. A row that
/// still fits its file is taken, so the file is not read.
#[test]
fn a_start_lists_every_stored_session_whatever_the_index_holds() {
    type Undo = fn(&Folder, BTreeMap<String, String>, BTreeMap<String, String>);
    let rows: [(&str, Undo); 8] = [
        ("whole", |_, _, _| {}),
        ("a missing row", |folder, mut rows, _| {
            rows.remove("a");
            write_index(folder, &rows);
        }),
        ("a row with no file", |folder, mut rows, _| {
            let extra = rows["a"].replace("\"a\"", "\"z\"");
            rows.insert("z".into(), extra);
            write_index(folder, &rows);
        }),
        ("a torn row", |folder, mut rows, _| {
            let half = rows["b"][..rows["b"].len() / 2].to_owned();
            rows.insert("b".into(), half);
            write_index(folder, &rows);
        }),
        ("a newer plotkeeper's row", |folder, mut rows, _| {
            let newer = rows["a"].replace("\"version\":1", "\"version\":2");
            let newer = newer.replace("\"turns\":2", "\"turns\":9");
            assert_ne!(newer, rows["a"]);
            rows.insert("a".into(), newer);
            write_index(folder, &rows);
        }),
        ("no index", |folder, _, _| {
            std::fs::remove_file(folder.path("sessions/index.jsonl")).unwrap();
        }),
        ("no word of it reads", |folder, _, _| {
            std::fs::write(folder.path("sessions/index.jsonl"), [0xff, 0, b'\n']).unwrap();
        }),
        ("a stop before the index was written", |folder, _, older| {
            write_index(folder, &older);
        }),
    ];
    for (name, undo) in rows {
        let folder = Folder::new();
        folder.write(&ended("a", "p1", MIDNIGHT));
        folder.write(&ended("b", "b1", MIDNIGHT + HOUR));
        folder.start(MIDNIGHT + 12 * DAY);
        let older = index(&folder);
        // A new file, and one written again.
        folder.write(&ended("a", "p2", MIDNIGHT + 12 * DAY));
        folder.write(&ended("c", "c1", MIDNIGHT + 13 * DAY));
        folder.start(MIDNIGHT + 23 * DAY);
        wait_for("a's row is the older one", || {
            index(&folder)["a"] != older["a"]
        });
        undo(&folder, index(&folder), older);

        let running = folder.start(MIDNIGHT + 23 * DAY);
        let history = running.history("ended", "");
        assert_eq!(shown(&history), ["c", "a", "b"], "{name}");
        assert_eq!(history["rows"][1]["turns"], 2, "{name}");
        assert_eq!(history["history"], 3, "{name}");
        wait_for(&format!("{name}: the index is not whole again"), || {
            index(&folder)["a"].contains("\"turns\":2")
        });
    }

    let folder = Folder::new();
    folder.write(&ended("a", "p1", MIDNIGHT));
    folder.start(MIDNIGHT + 12 * DAY);
    let mut rows = index(&folder);
    let renamed = rows["a"].replace("\"name\":\"p1\"", "\"name\":\"From the index\"");
    rows.insert("a".into(), renamed);
    write_index(&folder, &rows);
    let history = folder.start(MIDNIGHT + 12 * DAY).history("ended", "");
    assert_eq!(history["rows"][0]["name"], "From the index");
}

/// A session whose file is damaged keeps its row, which says so, by the index or, with none, by the file's name. It does not
/// open, the selection stays, and the file stays as it is. What the log brings of it later is a session of its own beside it.
#[test]
fn a_damaged_file_keeps_its_row_and_does_not_open() {
    type Damage = fn(Vec<u8>) -> Vec<u8>;
    let cut: Damage = |bytes| bytes[..bytes.len() - 20].to_vec();
    let headless: Damage = |bytes| bytes[40..].to_vec();
    let newer: Damage = |mut bytes| {
        bytes.splice(..12, *b"{\"version\":2");
        bytes
    };
    for (name, damage, indexed, called) in [
        ("cut short", cut, true, "Fix it"),
        ("cut short, with no index", cut, false, "Fix it"),
        ("no summary", headless, true, "Fix it"),
        ("no summary, with no index", headless, false, "%a"),
        ("a newer plotkeeper's", newer, false, "Fix it"),
    ] {
        let folder = Folder::new();
        folder.write(&ended("%a", "Fix it", MIDNIGHT));
        folder.write(&ended("b", "b1", MIDNIGHT + 11 * DAY));
        folder.start(MIDNIGHT + 12 * DAY);
        index(&folder);
        let file = folder.path("sessions/%25a.session");
        let bytes = damage(std::fs::read(&file).unwrap());
        std::fs::write(&file, &bytes).unwrap();
        if !indexed {
            std::fs::remove_file(folder.path("sessions/index.jsonl")).unwrap();
        }

        for start in ["first", "second"] {
            let running = folder.start(MIDNIGHT + 12 * DAY);
            wait_for(&format!("{name}: its row does not say so"), || {
                running.rows("ended", "").contains(&"%a!".into())
            });
            let row = running.call("history_row", json!({ "id": "%a" })).unwrap();
            assert_eq!(row["name"], called, "{name}, {start} start");
            running.call("select", json!({ "id": "b" })).unwrap();
            let refused = running.call("select", json!({ "id": "%a" })).unwrap_err();
            assert!(refused.contains("can't be read"), "{name}: {refused}");
            assert_eq!(
                running.call("selected", json!({})).unwrap()["session"]["id"],
                "b",
                "{name}"
            );
            for change in ["unhide_session", "delete_session"] {
                let refused = running.call(change, json!({ "id": "%a" })).unwrap_err();
                assert!(refused.contains("can't be read"), "{name}: {refused}");
            }
            assert!(std::fs::read(&file).unwrap() == bytes, "{name}: as it was");
            index(&folder);
        }

        let mut running = folder.start(MIDNIGHT + 12 * DAY);
        folder.write(&ended("%a", "Go on", MIDNIGHT + 12 * DAY));
        running.pass_at(MIDNIGHT + 12 * DAY);
        wait_for(name, || running.rows("ended", "").contains(&"%a!".into()));
        let mut rows = running.rows("ended", "");
        rows.sort();
        assert_eq!(rows, ["%a", "%a!", "b"], "{name}");
        assert_eq!(running.history("ended", "")["history"], 3, "{name}");
        let opened = running.call("select", json!({ "id": "%a" })).unwrap();
        assert_eq!(
            opened["session"]["turns"].as_array().unwrap().len(),
            1,
            "{name}"
        );
        assert!(std::fs::read(&file).unwrap() == bytes, "{name}: as it was");
        drop(running);

        // A whole read of the log gives memory the session from its start, which stands for the file when that is known.
        std::fs::remove_file(folder.path("studio-state.json")).unwrap();
        let running = folder.start(MIDNIGHT + 12 * DAY);
        assert_eq!(running.turns("%a"), ["Fix it", "Go on"], "{name}");
        index(&folder);
        let alone = !running.rows("ended", "").contains(&"%a!".into());
        assert_eq!(alone, called == "Fix it", "{name}");
    }
}

/// Hide and Unhide, each with a restart after it, move a session between the views, in memory or in its file: once its line
/// is read, and for good.
#[test]
fn a_hidden_session_goes_to_the_hidden_view_and_back_across_restarts() {
    for (name, now, stored) in [
        ("in memory", MIDNIGHT + 3 * DAY, false),
        ("in its file", MIDNIGHT + 12 * DAY, true),
    ] {
        let folder = Folder::new();
        folder.write(&ended("a", "p1", MIDNIGHT));
        let mut running = folder.start(now);
        for (mark, views) in [
            ("StudioDelete", ["hidden", "ended"]),
            ("StudioUnhide", ["ended", "hidden"]),
        ] {
            assert_eq!(running.in_memory().is_empty(), stored, "{name}");
            folder.write(&[line("a", mark, now, json!({}))]);
            running.pass_at(now);
            let rows = |running: &Running| views.map(|view| running.rows(view, ""));
            assert_eq!(
                rows(&running),
                [vec!["a".to_owned()], vec![]],
                "{name}, {mark}"
            );
            running = folder.start(now);
            assert_eq!(
                rows(&running),
                [vec!["a".to_owned()], vec![]],
                "{name}, {mark}: restarted"
            );
        }
        assert_eq!(folder.stored().is_empty(), !stored, "{name}");
        let row = running.call("history_row", json!({ "id": "a" })).unwrap();
        assert_eq!(row["turns"], 1, "{name}");
    }
}

/// A session hidden while its agent ran, and stored so, is ended once it is unhidden and its agent is found gone.
#[test]
fn an_unhidden_session_whose_agent_died_while_it_was_stored_ends() {
    let folder = Folder::new();
    let mut lines = turn("a", "p1", MIDNIGHT);
    lines[0]["studio_pid"] = 999_999_999.into();
    lines.push(hide("a", MIDNIGHT + HOUR));
    folder.write(&lines);
    // Stored by the start's cleanup, before the agents are looked for.
    let running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(running.in_memory(), [""; 0]);
    assert_eq!(running.rows("hidden", ""), ["a"]);
    drop(running);
    folder.write(&[line("a", "StudioUnhide", MIDNIGHT + 12 * DAY, json!({}))]);
    let mut running = folder.start(MIDNIGHT + 12 * DAY);
    // One pass finds the agent gone, the next reads the line that says so.
    running.pass_at(MIDNIGHT + 12 * DAY);
    running.pass_at(MIDNIGHT + 12 * DAY);
    assert_eq!(running.rows("ended", ""), ["a"]);
    assert_eq!(running.rows("hidden", ""), [""; 0]);
}

/// However many stored sessions Daniel opens, one is open, in no list and counted once. Its next line brings it back to
/// memory, still selected, and the next selection drops one that got no line.
#[test]
fn one_stored_session_is_open_at_a_time() {
    let folder = Folder::new();
    for index in 0..100 {
        folder.write(&ended(&format!("s{index:02}"), "p1", MIDNIGHT));
    }
    let mut running = folder.start(MIDNIGHT + 12 * DAY);
    let known = |running: &Running| {
        let core = running.app.core();
        (0..100)
            .filter(|index| core.session(&format!("s{index:02}")).is_some())
            .collect::<Vec<_>>()
    };
    for index in 0..100 {
        let id = format!("s{index:02}");
        let opened = running.call("select", json!({ "id": id })).unwrap();
        assert_eq!(opened["session"]["id"], id.as_str());
        assert_eq!(known(&running), [index]);
    }
    assert_eq!(running.in_memory(), [""; 0]);
    assert_eq!(running.call("sessions", json!({})).unwrap(), json!([]));
    assert_eq!(running.history("ended", "")["history"], 100);

    let start = line("s99", "SessionStart", MIDNIGHT + 12 * DAY, json!({}));
    folder.write(&[start]);
    folder.write(&alive(turn("s99", "p2", MIDNIGHT + 12 * DAY)));
    running.pass_at(MIDNIGHT + 12 * DAY);
    assert_eq!(running.in_memory(), ["s99"]);
    assert_eq!(running.turns("s99"), ["p1", "p2"]);
    let selected = running.call("selected", json!({})).unwrap();
    assert_eq!(selected["session"]["turns"].as_array().unwrap().len(), 2);
    assert_eq!(running.history("ended", "")["history"], 99, "it runs again");

    running.call("select", json!({ "id": "s01" })).unwrap();
    running.call("select", json!({ "id": null })).unwrap();
    assert_eq!(known(&running), [99], "in memory for good");
}

/// Selections that come at once, as two open pages send them, each answer with the session they asked for, a stored one too.
#[test]
fn selections_at_once_each_answer_with_their_session() {
    let folder = Folder::new();
    folder.write(&ended("stored", "p1", MIDNIGHT));
    folder.write(&ended("live", "p1", MIDNIGHT + 11 * DAY));
    let running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(folder.stored(), ["stored"]);
    std::thread::scope(|threads| {
        for id in ["stored", "live", "live", "live"] {
            let app = &running.app;
            threads.spawn(move || {
                for _ in 0..500 {
                    let shown = studio_server::select(app, Some(id.into())).unwrap();
                    assert_eq!(shown["session"]["id"], id);
                }
            });
        }
    });
}

/// What the page asks of a stored session it opened is what it got while the session was in memory.
#[test]
fn a_stored_session_reads_as_it_did_in_memory() {
    let asks = json!({ "prompt_id": "p1", "tool_name": "AskUserQuestion", "tool_use_id": "q1", "tool_input": { "questions": [
        { "question": "Which one?", "header": "One", "multiSelect": false, "options": [{ "label": "A", "description": "a" }] }] } });
    let mut answered = asks.clone();
    answered["tool_response"] = json!({ "answers": { "Which one?": "A" } });
    let mut first = turn("a", "p1", MIDNIGHT);
    first.insert(1, line("a", "PreToolUse", MIDNIGHT + 100, asks));
    first.insert(2, line("a", "PostToolUse", MIDNIGHT + 200, answered));
    let worker = json!({ "agent_id": "w1", "agent_type": "Explore", "prompt_id": "p1", "last_assistant_message": "Looked." });
    first.insert(
        3,
        line("a", "SubagentStart", MIDNIGHT + 300, worker.clone()),
    );
    first.insert(4, line("a", "SubagentStop", MIDNIGHT + 400, worker));
    first.push(end("a", MIDNIGHT + HOUR));
    first.extend(ended("a", "p2", MIDNIGHT + 2 * HOUR));
    let read = |now: u64| {
        let folder = Folder::new();
        let mut lines = first.clone();
        for line in &mut lines {
            line["transcript_path"] = folder.path("a.jsonl").to_str().unwrap().into();
        }
        folder.write(&lines);
        folder.append(KEPT, &kept("a", 0, "p1"));
        let id = format!("a@{}", MIDNIGHT + 10_000);
        let summary = json!([{ "request": { "session_id": "a", "id": id, "prompt": "p1", "responses": [], "intentions": [] },
            "summary": { "summary": "Did it.", "headline": "Did it." }, "added_at": MIDNIGHT }]);
        folder.append("summaries.json", &summary.to_string());
        let mut running = folder.start(now);
        let calls = [
            ("select", json!({ "id": "a" })),
            ("cards", json!({})),
            ("turn_reply", json!({ "id": "a", "index": 0 })),
            ("session_calls", json!({ "id": "a" })),
            ("turn_summary", json!({ "id": id })),
            ("agent_summary", json!({ "agentId": "w1" })),
            ("open", json!({ "agentId": "w1" })),
        ];
        let mut replies = calls
            .map(|(name, args)| (name, running.call(name, args).unwrap()))
            .to_vec();
        // Opened again after he saw it, and then its transcript goes on.
        running.call("see_session", json!({ "id": "a" })).unwrap();
        running.call("select", json!({ "id": null })).unwrap();
        let again = running.call("select", json!({ "id": "a" })).unwrap();
        assert_eq!(again["session"]["unseen"], false);
        replies.push(("select again", again));
        let said = json!({ "type": "user", "timestamp": "2100-01-01T00:00:00.000Z", "gitBranch": "dates",
            "message": { "content": "p2" } });
        folder.append("a.jsonl", &format!("{said}\n"));
        running.pass_at(now);
        let followed = running.call("selected", json!({})).unwrap();
        assert_eq!(followed["session"]["transcript"]["branch"], "dates");
        replies.push(("selected", followed));
        (running.in_memory(), replies)
    };
    let (memory, before) = read(MIDNIGHT + 3 * DAY);
    let (gone, after) = read(MIDNIGHT + 12 * DAY);
    assert_eq!((memory, gone), (vec!["a".to_owned()], vec![]));
    for ((name, before), (_, after)) in before.into_iter().zip(after) {
        assert_ne!(before, Value::Null, "{name}");
        assert_eq!(after, before, "{name}");
    }
}

/// With summaries written on open, opening a stored session writes the behaviour lines that opening it in memory writes: of its
/// own files alone, also when another session worked beside it and is in a file of its own by then.
#[test]
fn opening_a_stored_session_writes_its_behaviour_lines() {
    let repo = tempfile::tempdir().unwrap();
    isolated_home::set();
    git(repo.path(), &["init", "-q"]);
    let tree = |code: &str| {
        for file in ["a.rs", "b.rs"] {
            std::fs::write(repo.path().join(file), code).unwrap();
        }
        let (root, tree) = studio_hook::record_tree(repo.path()).expect("a tree");
        json!({ root: tree })
    };
    let (start, stop) = (tree("fn a() {}\n"), tree("fn b() {}\n"));
    let works = |id: &str| {
        let mut lines = within(repo.path().to_str().unwrap(), ended(id, "p1", MIDNIGHT));
        for line in &mut lines {
            match line["hook_event_name"].as_str().unwrap() {
                "UserPromptSubmit" => line["studio_turn_start"] = start.clone(),
                "Stop" => line["studio_turn_end"] = stop.clone(),
                _ if line["tool_name"] == "Edit" => {
                    let file = repo.path().join(format!("{id}.rs"));
                    line["tool_input"]["file_path"] = file.to_str().unwrap().into();
                }
                _ => {}
            }
        }
        lines
    };
    // Opened at the last of `days`, after a run on each.
    let part_lines = |days: &[u64]| {
        let folder = Folder::new();
        folder.write(&works("a"));
        folder.write(&works("b"));
        let mut running = folder.start(MIDNIGHT + days[0] * DAY);
        for day in &days[1..] {
            running.pass_at(MIDNIGHT + day * DAY);
        }
        running.app.core().set_summaries_on_open(true);
        let in_memory = running.in_memory();
        running.call("select", json!({ "id": "a" })).unwrap();
        let written = || running.call("part_lines", json!({ "id": "a" })).unwrap();
        wait_for(&format!("no line, in memory: {in_memory:?}"), || {
            written() != json!([])
        });
        (in_memory, written())
    };
    let (memory, before) = part_lines(&[3]);
    let (gone, after) = part_lines(&[3, 12]);
    assert_eq!((memory, gone), (vec!["a".to_owned(), "b".into()], vec![]));
    let parts = |lines: &Value| -> Vec<Value> {
        let lines = lines.as_array().unwrap().iter();
        lines.map(|line| line["part"].clone()).collect()
    };
    assert_eq!(parts(&before), ["a.rs"]);
    assert_eq!(after, before);
    // Its files were never listed while it was in memory, so they are what its trees say.
    let (gone, never) = part_lines(&[12]);
    assert_eq!(
        (gone, parts(&never)),
        (vec![], vec!["a.rs".into(), "b.rs".into()])
    );
}

/// The run over a past session finds a stored one, by the start of its id too, and brings it back to memory to do so.
#[test]
fn ruled_out_runs_over_a_stored_session() {
    let folder = Folder::new();
    let transcript = folder.path("a.jsonl");
    let at = studio_workbench::clock::utc_date(MIDNIGHT);
    let said = [
        json!({ "type": "user", "timestamp": format!("{at}T00:00:00.000Z"), "message": { "role": "user", "content": "p1" } }),
        json!({ "type": "assistant", "timestamp": format!("{at}T00:00:05.000Z"),
            "message": { "role": "assistant", "content": [{ "type": "text", "text": "Go on?" }] } }),
    ];
    let said: String = said.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(&transcript, said).unwrap();
    let mut lines = ended("stored-1", "p1", MIDNIGHT);
    for line in &mut lines {
        line["transcript_path"] = transcript.to_str().unwrap().into();
        if line["hook_event_name"] == "Stop" {
            line["last_assistant_message"] = "Go on?".into();
        }
    }
    folder.write(&lines);
    folder.write(&ended("stored-10", "p1", MIDNIGHT));
    let running = folder.start(MIDNIGHT + 12 * DAY);
    assert_eq!(folder.stored(), ["stored-1", "stored-10"]);
    let plan = |id: &str| running.call("ruled_out_plan", json!({ "session": id, "redo": false }));
    let two = plan("stored-").unwrap_err();
    assert!(two.contains("stored-1, stored-10"), "{two}");
    // The whole id is that session's, though another's starts with it.
    assert_eq!(plan("stored-1"), Ok(json!(1)));
    assert_eq!(plan("stored-1"), Ok(json!(1)), "asked again");
    let run = json!({ "session": "stored-1", "redo": false });
    assert_eq!(running.call("ruled_out_run", run), Ok(json!([])));
    assert_eq!(plan("stored-1"), Ok(json!(0)), "distilled");
}

/// Keeps what the server sends the page.
#[derive(Default)]
struct Sent(Mutex<Vec<(String, Value)>>);

impl studio_server::Sink for Sent {
    fn emit(&self, name: &str, payload: Value) {
        self.0.lock().unwrap().push((name.into(), payload));
    }
    fn focused(&self) -> bool {
        false
    }
    fn replayed(&self) {}
}

/// The page is sent how many sessions each view holds when a number or a row changes, and the core is given the work of the
/// stored sessions at a start and after each cleanup.
#[test]
fn the_counts_go_to_the_page_and_the_stored_work_to_the_core() {
    let folder = Folder::new();
    folder.write(&ended("a", "p1", MIDNIGHT));
    folder.write(&ended("b", "b1", MIDNIGHT + 10 * DAY));
    folder.start(MIDNIGHT + 12 * DAY);
    let mut running = folder.start(MIDNIGHT + 12 * DAY);
    let work = |running: &Running| {
        let core = running.app.core();
        let mut ids: Vec<_> = core
            .stored_work()
            .iter()
            .map(|w| (w.id.clone(), w.started_at))
            .collect();
        drop(core);
        ids.sort();
        ids
    };
    assert_eq!(work(&running), [("a".into(), MIDNIGHT)]);

    let sent = Arc::new(Sent::default());
    running.app.events.set(sent.clone());
    let counts = || -> Vec<Value> {
        let sent = std::mem::take(&mut *sent.0.lock().unwrap());
        let counts = sent.into_iter().filter(|(name, _)| name == "history");
        counts.map(|(_, counts)| counts).collect()
    };
    folder.write(&[hide("a", MIDNIGHT + 12 * DAY)]);
    running.pass_at(MIDNIGHT + 12 * DAY);
    assert_eq!(counts(), [json!({ "history": 1, "hidden": 1 })]);
    // A row changes and no number does: a name Daniel gave a hidden session, which no other event tells of.
    folder.write(&[rename("a", MIDNIGHT + 12 * DAY + HOUR)]);
    running.pass_at(MIDNIGHT + 12 * DAY + HOUR);
    assert_eq!(counts(), [json!({ "history": 1, "hidden": 1 })]);
    assert_eq!(running.history("hidden", "")["rows"][0]["name"], "Back");
    folder.write(&[rename("a", MIDNIGHT + 12 * DAY + HOUR)]);
    running.pass_at(MIDNIGHT + 12 * DAY + HOUR);
    assert_eq!(counts(), Vec::<Value>::new(), "no row changed");
    running.pass_at(MIDNIGHT + 20 * DAY);
    assert_eq!(
        counts(),
        Vec::<Value>::new(),
        "stored, and counted as before"
    );
    assert_eq!(running.in_memory(), [""; 0]);
    assert_eq!(
        work(&running),
        [("a".into(), MIDNIGHT), ("b".into(), MIDNIGHT + 10 * DAY)]
    );

    // A file found damaged as Daniel opens it.
    let file = folder.path("sessions/b.session");
    let bytes = std::fs::read(&file).unwrap();
    std::fs::write(&file, &bytes[..bytes.len() - 20]).unwrap();
    running.call("select", json!({ "id": "b" })).unwrap_err();
    running.pass_at(MIDNIGHT + 20 * DAY);
    assert_eq!(counts(), [json!({ "history": 1, "hidden": 1 })]);
    assert_eq!(running.rows("ended", ""), ["b!"]);
}

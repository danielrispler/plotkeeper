//! A data folder of a test's own, a plotkeeper that runs on it, and the hook's lines of the sessions in its log.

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
use studio_understanding::{
    CardStore, Effects, FakeWriter, MapParts, PartGroup, RiskNotes, TurnPaths,
};

pub(crate) const DAY: u64 = 24 * 60 * 60 * 1000;
/// 50 years after 2026-12-02, a span the real clock is not in, so no pass ends a session as idle.
pub(crate) const MIDNIGHT: u64 = 1_796_169_600_000 + 18_250 * DAY;
pub(crate) const HOUR: u64 = 60 * 60 * 1000;

pub(crate) struct NoEffects;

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

pub(crate) struct NoPage;

impl studio_server::api::Page for NoPage {
    fn focus(&self, _: bool) {}
}

/// A data folder of the test's own.
pub(crate) struct Folder(pub(crate) tempfile::TempDir);

/// A plotkeeper that runs on a [`Folder`], its clock the test's.
pub(crate) struct Running {
    pub(crate) app: Arc<App>,
    pub(crate) follower: Follower,
    pub(crate) clock: Arc<AtomicU64>,
}

impl Folder {
    pub(crate) fn new() -> Self {
        crate::isolated_home::set();
        let folder = Folder(tempfile::tempdir().unwrap());
        std::fs::create_dir(folder.log()).unwrap();
        folder
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    pub(crate) fn log(&self) -> PathBuf {
        self.path("events")
    }

    /// Appends `lines` to the day file of each one's time.
    pub(crate) fn write(&self, lines: &[Value]) {
        for line in lines {
            let at = line["studio_received_ms"].as_u64().unwrap();
            let day = format!("{}.jsonl", studio_workbench::clock::utc_date(at));
            self.append(&format!("events/{day}"), &format!("{line}\n"));
        }
    }

    pub(crate) fn append(&self, name: &str, text: &str) {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path(name))
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    /// The ids whose sessions have a file, by the files' names.
    pub(crate) fn stored(&self) -> Vec<String> {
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

    /// The state a start opens, its log not read yet.
    pub(crate) fn open(&self) -> Arc<App> {
        let log = self.log();
        let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
        let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
        let app = App::open_with(
            &log,
            cards,
            notes,
            Arc::new(FakeWriter),
            Arc::new(NoEffects),
        );
        Arc::new(app.unwrap())
    }

    /// A start at `now`, its replay and its save done.
    pub(crate) fn start(&self, now: u64) -> Running {
        let log = self.log();
        let app = self.open();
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

pub(crate) fn modified(file: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(file).and_then(|m| m.modified()).ok()
}

impl Running {
    pub(crate) fn pass_at(&mut self, now: u64) {
        self.clock.store(now, Ordering::Release);
        self.follower.pass();
    }

    /// Waits until no job of the writer waits or runs: a session with one stays in memory, whatever its age.
    pub(crate) fn written(&self) {
        wait_for("the writer is done", || self.app.writing.queues() == 0);
    }

    /// The sessions in memory, hidden ones too.
    pub(crate) fn in_memory(&self) -> Vec<String> {
        let core = self.app.core();
        let mut ids: Vec<String> = (core.sessions().iter())
            .chain(&core.hidden_sessions())
            .map(|s| s.agent.id.clone())
            .collect();
        drop(core);
        ids.sort();
        ids
    }

    /// The page's call `name`.
    pub(crate) fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        studio_server::api::call(&self.app, &NoPage, name, args).map_err(|e| match e {
            studio_server::api::Failure::Failed(why) => why,
            other => panic!("{name}: {other:?}"),
        })
    }

    /// The first page of History's `view` that `query` matches.
    pub(crate) fn history(&self, view: &str, query: &str) -> Value {
        let args = json!({ "view": view, "query": query, "before": null });
        self.call("history", args).unwrap()
    }

    /// The ids of the rows of a view, those that can't be read with a `!` after them.
    pub(crate) fn rows(&self, view: &str, query: &str) -> Vec<String> {
        shown(&self.history(view, query))
    }

    pub(crate) fn turns(&self, id: &str) -> Vec<String> {
        let core = self.app.core();
        let session = core.session(id).expect("in memory");
        let turns = session.turns.iter().map(|t| t.prompt.clone()).collect();
        drop(core);
        turns
    }
}

pub(crate) fn shown(history: &Value) -> Vec<String> {
    let rows = history["rows"].as_array().unwrap().iter();
    let mark = |row: &Value| if row["unreadable"] == true { "!" } else { "" };
    rows.map(|row| format!("{}{}", row["id"].as_str().unwrap(), mark(row)))
        .collect()
}

/// Waits for what a thread of the server's own does.
pub(crate) fn wait_for(what: &str, done: impl Fn() -> bool) {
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
pub(crate) fn line(id: &str, name: &str, at: u64, extra: Value) -> Value {
    let mut line = json!({
        "session_id": id, "hook_event_name": name, "cwd": "/w/app", "studio_received_ms": at, "studio_agent": "claude",
    });
    let fields = extra.as_object().unwrap().clone();
    line.as_object_mut().unwrap().extend(fields);
    line
}

/// One turn of session `id` from `at` on, whose prompt is `prompt`, of a process of its own, with an edit, a check and its trees.
pub(crate) fn turn(id: &str, prompt: &str, at: u64) -> Vec<Value> {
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

pub(crate) fn end(id: &str, at: u64) -> Value {
    line(id, "SessionEnd", at, json!({ "reason": "other" }))
}

/// Session `id`'s turn `prompt` and its end.
pub(crate) fn ended(id: &str, prompt: &str, at: u64) -> Vec<Value> {
    let mut lines = turn(id, prompt, at);
    lines.push(end(id, at + HOUR));
    lines
}

/// Runs `work` on `folder` as a plotkeeper of before the session files would, which passes over their folder.
pub(crate) fn as_an_older_one(folder: &Folder, work: impl FnOnce(&Folder)) {
    // A start writes the index on a thread of its own, and Windows renames no folder while a file in it is open.
    let rename = |from: &str, to: &str| {
        wait_for("a file in the sessions folder stays open", || {
            std::fs::rename(folder.path(from), folder.path(to)).is_ok()
        });
    };
    rename("sessions", "away");
    work(folder);
    rename("away", "sessions");
}

/// Every file under `folder` with its bytes, by its path in it. A lock is empty and is not read: a start still holds the log's while
/// it prunes, and Windows lets no one read a file that is locked.
pub(crate) fn files_of(folder: &Folder) -> BTreeMap<PathBuf, Vec<u8>> {
    let (mut files, mut folders) = (BTreeMap::new(), vec![folder.0.path().to_owned()]);
    while let Some(within) = folders.pop() {
        for entry in std::fs::read_dir(within).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(folder.0.path()).unwrap().to_owned();
                let bytes = if path.extension().is_some_and(|e| e == "lock") {
                    assert_eq!(path.metadata().unwrap().len(), 0, "{}", path.display());
                    Vec::new()
                } else {
                    std::fs::read(&path).unwrap()
                };
                files.insert(name, bytes);
            }
        }
    }
    files
}

/// A folder with two stored sessions that share an id. `a` went on as `a-2` and then as `a-3` by a `/clear` each, and was
/// stored. An older plotkeeper then read a new turn of `a-2`, which it knew nothing of, and the log lost the day in between.
/// So the file of `a` has the ids `a`, `a-2` and `a-3`, and `a-2` is a session of its own. Both are hidden when `hidden`.
pub(crate) fn two_with_one_id(hidden: bool) -> Folder {
    let folder = one_id_met_again(hidden);
    folder.start(MIDNIGHT + 23 * DAY);
    assert_eq!(folder.stored(), ["a", "a-2", "b"]);
    folder
}

/// [`two_with_one_id`] before `a-2` has a file: it is in the saved state.
pub(crate) fn one_id_met_again(hidden: bool) -> Folder {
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

pub(crate) fn hide(id: &str, at: u64) -> Value {
    line(id, "StudioDelete", at, json!({}))
}

/// Keeps what the server sends the page.
#[derive(Default)]
pub(crate) struct Sent(pub(crate) Mutex<Vec<(String, Value)>>);

impl studio_server::Sink for Sent {
    fn emit(&self, name: &str, payload: Value) {
        self.0.lock().unwrap().push((name.into(), payload));
    }
    fn focused(&self) -> bool {
        false
    }
    fn replayed(&self) {}
}

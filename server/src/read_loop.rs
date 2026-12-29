//! The read loop (danielrispler/plotkeeper#324, spec #319 "The server"): it reads the event log's day files from where the
//! saved state stopped, or from the first, each to its end and then the next (spec #1072), and sends what changed to the
//! [`Sink`](crate::Sink) the shell set: the session list, History's counts, the selection, the cards, the notices (a
//! `notification` event). It holds no window: whether Daniel is looking comes from the sink's `focused`. It never marks a
//! session seen: the page does, on Daniel's act (`see_session`, #1019).

use crate::{
    App, CardsKey, HistoryCounts, PROCESS_CHECK, append_to, cards, current_cards_key, erase,
    history_mark, process_ends, refresh_landed, report, resume, save_roots, save_state, selected,
    session_files::{self, Again, Moved, SessionFiles},
    session_view::session_rows,
    set_state_aside, unsaved, warn_log,
};
use axum::body::Bytes;
use std::{
    collections::HashMap,
    fs::File,
    io::{self, BufRead, BufReader, ErrorKind, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, OnceLock, Weak, atomic::Ordering},
    thread,
    time::{Duration, Instant},
};
use studio_core::{
    KeptTurnFiles, Output, Position, State::NeedsYou, compute_turn_files, line_session,
};
use studio_understanding::{
    Cleared, Effects, Fingerprints, MapParts, PartGroup, TurnPaths, Versions, diff_turn,
    fingerprint_changes, found_files, millis, transcript_version,
};

/// What the read loop last sent, so it sends each again only when it changes.
#[derive(Default)]
struct Sent {
    list: Option<Vec<Bytes>>,
    history: Option<(HistoryCounts, u64)>,
    projects: Option<Vec<crate::projects::Project>>,
    selected: Option<serde_json::Value>,
    cards: Option<CardsKey>,
    settings: Option<serde_json::Value>,
}

impl Sent {
    /// Sends the text of `settings.json` and `keymap.json` when either changed, as the `settings_files` command gives
    /// it: a hand edit or another tab's save reaches the open page, whose next save then names the text the file holds.
    fn settings(&mut self, app: &App) {
        let files = crate::settings::settings_files();
        if self.settings.as_ref() != Some(&files) {
            app.events.emit("settings-files", files.clone());
            self.settings = Some(files);
        }
    }

    /// Sends the session list, how many History holds, the saved projects and the selection, each only if it changed. History's
    /// counts are also sent when a row of it changed, which tells an open History to ask again. A session in a repository not
    /// yet saved adds it first (`projects.rs`).
    fn list(&mut self, app: &App) {
        see_projects(app);
        let projects = app.projects.list();
        if self.projects.as_ref() != Some(&projects) {
            app.events
                .emit("projects", serde_json::to_value(&projects).unwrap());
            self.projects = Some(projects);
        }
        let list = session_rows(app, self.list.as_deref().unwrap_or_default());
        if self.list.as_ref() != Some(&list) {
            app.events.emit_rows("sessions", &list);
            self.list = Some(list);
        }
        let history = history_mark(app);
        if self.history != Some(history) {
            app.events
                .emit("history", serde_json::to_value(history.0).unwrap());
            self.history = Some(history);
        }
        let selected = selected(app);
        if self.selected.as_ref() != Some(&selected) {
            app.events.emit("selected", selected.clone());
            self.selected = Some(selected);
        }
    }

    /// Sends the cards when the viewed owner, the store's revision or the minute changed.
    fn cards(&mut self, app: &App) {
        let key = current_cards_key(app);
        if self.cards.as_ref() != Some(&key) {
            let cards = serde_json::to_value(cards(app)).expect("cards serialize");
            app.events.emit("cards", cards);
            self.cards = Some(key);
        }
    }
}

/// Saves the project of each session in memory that is in no saved one yet.
fn see_projects(app: &App) {
    // Copied out first, so the core is unlocked while `see` runs `git`.
    let looked = crate::projects::Seen::of(&app.core().sessions());
    if let Err(e) = app.projects.see(&looked) {
        log::error!(target: crate::SAVE_TARGET, "save the project list: {e}");
    }
}

/// The turns whose files the core asks for (danielrispler/plotkeeper#111): each is diffed by `git`
/// with the core unlocked, then handed back. An ended one's trees are saved first, unless a deletion of the saved
/// diffs came after its start (`clean_up`). A final answer is also kept in `kept` (`turn-files.jsonl`, #1082), so a
/// restart takes it instead of diffing the turn again. Returns whether any was asked, and what the stores asked for: a
/// turn's round and summary, which its `Stop` held until its files were stored or given up on (spec #967).
fn turn_files(app: &App, kept: &Path) -> (bool, Vec<Output>) {
    /// At most this many turns a pass, so a launch over a long log does not hold the loop.
    const PER_PASS: usize = 8;
    let state = &app.core;
    let (asks, mut outputs) = {
        let mut core = state.lock().unwrap();
        (core.turn_diffs(millis(), PER_PASS), core.released())
    };
    for ask in &asks {
        app.clean_up.save(state, ask);
        let diffs = diff_turn(state, ask, &mut warn_log);
        let found = found_files(state, ask, diffs, compute_turn_files);
        // Held until the line is written, so a deletion for good (`erase.rs`) comes before both or after.
        let files = app.session_files();
        let line = {
            let mut core = state.lock().unwrap();
            outputs.extend(core.store_turn_files(ask, found));
            core.kept_turn_files(ask)
        };
        if let Some(line) = line {
            keep_turn_files(kept, &line);
        }
        drop(files);
    }
    (!asks.is_empty(), outputs)
}

/// The file in the data folder that keeps the turns' final files (#1082).
const KEPT_FILE: &str = "turn-files.jsonl";

/// The kept turn files beside the log `log`.
pub(crate) fn kept_file(log: &Path) -> PathBuf {
    log.with_file_name(KEPT_FILE)
}

/// The lines `kept` holds; a missing file has none, and a line that does not parse is passed over.
pub(crate) fn read_kept(kept: &Path) -> Vec<KeptTurnFiles> {
    let text = std::fs::read_to_string(kept).unwrap_or_default();
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Appends `line` to `kept`. A failed write is logged: the turn is diffed again at the next start.
fn keep_turn_files(kept: &Path, line: &KeptTurnFiles) {
    let written = serde_json::to_string(line)
        .map_err(io::Error::from)
        .and_then(|mut text| {
            text.push('\n');
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(kept)
                .and_then(|mut file| file.write_all(text.as_bytes()))
        });
    if let Err(e) = written {
        log::warn!("keep a turn's files: {e}");
    }
}

/// Rewrites `kept` without a line that does not parse, such as one a crash cut short, which the next append would run
/// onto, and without the lines whose turn's files are `stored` in its session's own file; through a new file that takes the
/// old one's place, and only when that changes it. Any other line stays whatever its age: it is the only copy of its turn's
/// files (#1522).
fn tidy_kept(kept: &Path, mut stored: impl FnMut(&KeptTurnFiles) -> bool) {
    let before = std::fs::read(kept).unwrap_or_default();
    let mut after = String::new();
    for line in String::from_utf8_lossy(&before).lines() {
        if serde_json::from_str(line).is_ok_and(|line| !stored(&line)) {
            after.push_str(line);
            after.push('\n');
        }
    }
    if after.as_bytes() == before {
        return;
    }
    if let Err(e) = studio_workbench::write_atomic(kept, after.as_bytes()) {
        log::warn!("tidy the kept turn files: {e}");
    }
}

/// Whether the turn of `line` has its files in its session's own file, which stands for the session: it is not in memory.
/// `lists` keeps what each file read so far holds, those just `Moved` first.
fn in_file(app: &App, files: &SessionFiles, lists: &mut Moved, line: &KeptTurnFiles) -> bool {
    let id = &line.session_id;
    if app.core().in_memory(id).is_some() || files.find(id).is_none() {
        return false;
    }
    let lists = lists.entry(id.clone()).or_insert_with(|| {
        let turns = files.load(id).map(|stored| stored.session().turns.clone());
        let turns = turns.unwrap_or_default().into_iter();
        turns.map(|turn| turn.files.is_some()).collect()
    });
    lists.get(line.turn) == Some(&true)
}

/// The part of Turn writing that needs the whole [`App`]: the writer's threads call it, and it reaches the state once
/// [`attach`](Self::attach)ed. It holds the app weakly, as the app holds it.
#[derive(Default)]
pub struct ServerEffects(OnceLock<Weak<App>>);

impl ServerEffects {
    /// Gives the effects the state they work on; the first call wins.
    pub fn attach(&self, app: &Arc<App>) {
        // Set once; a later set keeps the first value, which is the same.
        self.0.set(Arc::downgrade(app)).ok();
    }

    fn app(&self) -> Option<Arc<App>> {
        self.0.get().and_then(Weak::upgrade)
    }
}

impl Effects for ServerEffects {
    fn list(&self) {
        if let Some(app) = self.app() {
            // Only the read loop sends the list: one sent from here could come before an older one of the loop's.
            app.list_changed();
        }
    }

    fn name(&self, session_id: &str, name: &str) {
        let line = serde_json::json!({
            "session_id": session_id,
            "hook_event_name": studio_core::PROMPT_NAME,
            "studio_name": name,
            "studio_received_ms": millis(),
        });
        if let Err(e) = crate::append(&[line]) {
            log::error!(target: crate::SAVE_TARGET, "save the name of {session_id}: {e}");
        }
    }

    fn log(&self, line: String) {
        report(line);
    }

    fn part_groups(&self, changed: &[TurnPaths]) -> Vec<PartGroup> {
        crate::part_lines::groups(changed, crate::part_lines::placed)
    }

    fn map_parts(&self, cwd: &str) -> Option<MapParts> {
        crate::part_lines::map_parts(cwd)
    }

    fn round(&self, session_id: &str, turn: &str, questions: usize) {
        let line = serde_json::json!({
            "session_id": session_id,
            "hook_event_name": studio_core::ROUND,
            "studio_turn": turn,
            "studio_questions": questions,
            "studio_received_ms": millis(),
        });
        if let Err(e) = crate::append(&[line]) {
            log::error!(target: crate::SAVE_TARGET, "save the round of {turn}: {e}");
        }
    }
}

/// Adds a notice on session `session_id`'s line, naming its subagent `agent`, if any; the read loop
/// shows it. A cleared session has none until its next prompt or start (#1524), and a hidden one while it is hidden
/// (#1536). Called without the core's lock held.
pub fn tell(app: &App, notice: Notice, session_id: &str, agent: Option<&str>) {
    let studio = app.core();
    if (studio.session(session_id)).is_some_and(|s| s.off_list || s.is_deleted()) {
        return;
    }
    let body = studio.notice_body(session_id, agent);
    drop(studio);
    let mut notices = app.notices();
    match notice {
        Notice::Titled(title) => notices.push(title, session_id, body, uptime()),
        Notice::NeedsYou => notices.push_needs_you(session_id, body, uptime()),
        Notice::YourTurn => notices.push_your_turn(session_id, body, uptime()),
        Notice::Round => notices.push_round(session_id, body, uptime()),
    }
}

/// What a notice says: that a session needs you, which shows only if it still needs Daniel when
/// it is due, or its own title.
pub enum Notice<'a> {
    NeedsYou,
    YourTurn,
    /// A turn's reply asks questions plotkeeper extracted: its your-turn reads as needs you (spec #967, Q39).
    Round,
    Titled(&'a str),
}

/// Time since the process started, a monotonic clock for combining notices (danielrispler/Falinks#434, decision 28).
pub fn uptime() -> Duration {
    static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);
    STARTED.elapsed()
}

/// Says the notice of an agent's version or format, if there is one.
fn warn_of(agent: &str, notice: std::io::Result<Option<String>>) {
    match notice {
        Ok(Some(notice)) => log::warn!("{notice}"),
        Ok(None) => {}
        Err(e) => log::warn!("keep {agent}'s version: {e}"),
    }
}

#[cfg(windows)]
fn program_version(_program: &str) -> Option<String> {
    None
}

/// The version `program --version` says, run in Daniel's login shell, so a Dock-started app finds it on his `PATH`; `None`
/// when it is missing or fails.
#[cfg(unix)]
fn program_version(program: &str) -> Option<String> {
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    let out = std::process::Command::new(shell)
        .args(["-lc", &format!("{program} --version")])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let version = text.lines().last()?.trim();
    (out.status.success() && !version.is_empty()).then(|| version.to_owned())
}

/// Reads the log, pass after pass, for the life of the process; see [`Follower`].
// shortcut: polls every 200 ms; switch to file-system events if the delay or the wake-ups matter.
pub fn follow(app: &Arc<App>, log: &Path) {
    let mut follower = Follower::start(app, log);
    loop {
        follower.pass();
        thread::sleep(Duration::from_millis(200));
    }
}

/// The read loop's state between passes. It reads the day files in order, each to its end, and goes on to the next once
/// one exists; a day file deleted under it is passed over. The lines there at start are replayed, so steps that ran while
/// the app was down get no cards and no notifications, but for the turns of the last 24 hours with no card, which get one
/// on the hook's trees (danielrispler/Falinks#486). Live lines get the worktree fingerprint the core asks for; replayed
/// ones get none. Each pass ends with a tick, the first right after the replay.
pub struct Follower {
    app: Arc<App>,
    log: PathBuf,
    /// Where the next read starts: a day file, by name, and the offset in it; `None` before the first file.
    read_to: Option<Position>,
    /// What the start reads again before it goes on from where the state stops, for sessions an older build met again.
    again: Option<Again>,
    /// Whether the start saves its state: not over a refused one it could not set aside, nor past a day it could not read,
    /// so the next start tries both again (#1522).
    saves: bool,
    /// The day file the saved state on disk stops in, which the start's save thread moves on; `None` when none is there
    /// that this start took or saved. A prune keeps every day from it on, and with none it deletes nothing (#1522).
    saved_to: Arc<Mutex<Option<String>>>,
    /// The UTC day of the last prune, and the clock that tells when the day changes and names a refused state, in Unix
    /// milliseconds.
    pruned: String,
    clock: Box<dyn Fn() -> u64 + Send>,
    roots_saved: usize,
    live: bool,
    /// Each session's and each subagent's own, so another's prompt or step in the same worktree moves no base.
    fingerprints: HashMap<String, Fingerprints>,
    versions: Versions,
    sent: Sent,
    /// When the sessions' agent processes were last checked (#330).
    checked: Option<Instant>,
    /// The lines on what the agents' session files told of their turns (#1783) and subagents (#1785) that are not in the log yet.
    file_lines: Vec<serde_json::Value>,
}

impl Follower {
    /// Takes the saved state, when there is one that fits the log, which starts the replay from where it stopped
    /// (danielrispler/plotkeeper#134). The first pass reads the log and saves the state, and only then is the log pruned
    /// (#1522), and again each time the UTC day changes.
    pub fn start(app: &Arc<App>, log: &Path) -> Self {
        Self::with_clock(app, log, Box::new(millis))
    }

    /// [`Follower::start`] with the prune's clock standing at `now`, in Unix milliseconds, for a test whose log is
    /// dated: by the real clock, a recorded log's day is deleted 30 days after it.
    pub fn start_at(app: &Arc<App>, log: &Path, now: u64) -> Self {
        Self::with_clock(app, log, Box::new(move || now))
    }

    /// [`Follower::start`] with the clock of the prune and of a refused state's name given, for a test whose days pass while it runs.
    pub fn with_clock(app: &Arc<App>, log: &Path, clock: Box<dyn Fn() -> u64 + Send>) -> Self {
        // Held until the deletions are done with, so none comes between the state, the files and the index.
        let mut files = app.session_files();
        let mut read_to = resume(&app.core, log);
        let saves = read_to.is_some()
            || match set_state_aside(log, clock()) {
                Ok(()) => true,
                Err(e) => {
                    log::error!(
                        target: crate::SAVE_TARGET,
                        "set the refused state aside, so this start saves none: {e}"
                    );
                    false
                }
            };
        let saved_to = Arc::new(Mutex::new(read_to.as_ref().map(|at| at.file.clone())));
        erase::leave(app, &files, log, read_to.as_ref());
        let again = (read_to.as_ref()).and_then(|at| files.settle(app, log, at));
        if let Some(again) = &again {
            app.core().read_from(again.from.clone());
            read_to = Some(again.from.clone());
            erase::leave(app, &files, log, read_to.as_ref());
        }
        drop(files);
        session_files::hand_work(app);
        Follower {
            app: app.clone(),
            log: log.to_path_buf(),
            saves,
            saved_to,
            read_to,
            again,
            pruned: studio_workbench::clock::utc_date(clock()),
            clock,
            roots_saved: 0,
            live: false,
            fingerprints: HashMap::new(),
            versions: Versions::beside(log),
            sent: Sent::default(),
            checked: None,
            file_lines: Vec::new(),
        }
    }

    /// One pass: reads what the log gained, applies it, and sends what changed to the sink.
    pub fn pass(&mut self) {
        let shared = self.app.clone();
        let app: &App = &shared;
        let now = (self.clock)();
        let today = studio_workbench::clock::utc_date(now);
        // Not before the start's own read and save.
        if self.live && today != self.pruned {
            erase::retry(app);
            self.store_old(now, &[]);
            let saved_to = self.saved_to.lock().unwrap().clone();
            if let Some(file) = saved_to {
                prune(&self.log, now, &file);
            }
            // A stored session's lines stay until the next start: the state on disk may still have the session without them.
            let files = app.session_files();
            tidy_kept(&kept_file(&self.log), |_| false);
            drop(files);
            self.pruned = today;
        }
        let read = self.read_log();
        // A session whose agent is gone ends within about 30 s (#330); the lines are read on the next pass.
        let check = self.live && self.checked.is_none_or(|at| at.elapsed() >= PROCESS_CHECK);
        if check {
            self.checked = Some(Instant::now());
            let ends = process_ends(&app.core, studio_hook::sys::session_pid_alive, millis());
            if !ends.is_empty()
                && let Err(e) = append_to(&self.log, &ends)
            {
                log::warn!("end the sessions whose process is gone: {e}");
            }
        }
        // Reads the transcripts' lines and nothing else (`AGENTS.md`).
        let transcripts_changed = app.core().follow_transcripts(report);
        if self.live {
            self.log_session_files(app, check);
            let said = app.core().session_files_said();
            for file in said {
                let (agent, version, now) = (file.agent, file.version.as_deref(), millis());
                if let Some(version) = version {
                    warn_of(agent, self.versions.check(agent, version, now));
                }
                let unknown = file.unknown_lines;
                warn_of(
                    agent,
                    self.versions.unknown_lines(agent, version, unknown, now),
                );
            }
        }
        let list_changed = app.list_changed.swap(false, Ordering::AcqRel);
        let (files_changed, held) = turn_files(app, &kept_file(&self.log));
        for output in held {
            self.act(output);
        }
        let changed = read || transcripts_changed || list_changed || files_changed;
        // Before the asks are sent, so the page drops an ask the terminal answered in the same pass.
        end_answered_waits(app);
        emit_watched(app);
        if app.core().tick(millis()) || changed {
            self.sent.list(app);
        }
        notify(app);
        // The cards also change with no line read: a card arrives, or one turns 30 minutes old.
        self.sent.cards(app);
        self.sent.settings(app);
        self.live = true;
        erase::rest_later(&shared);
        // Also when the log did not open, so its replay block never ran.
        app.events.replayed();
    }

    /// Writes what only the agents' session files told, a turn's end (#1783) and a subagent's start and end (#1785), to the log,
    /// which the next pass reads. `retry` writes again what the log did not take before.
    fn log_session_files(&mut self, app: &App, retry: bool) {
        let clean = |said: &str| Some(Cleared::check(said).ok()?.text().to_owned());
        let found = app.core().follow_session_files(millis(), clean);
        let retry = retry && !self.file_lines.is_empty();
        if found.is_empty() && !retry {
            return;
        }
        self.file_lines.extend(found);
        match append_to(&self.log, &self.file_lines) {
            Ok(()) => self.file_lines.clear(),
            Err(e) => log::warn!("log the turns and subagents the session files told of: {e}"),
        }
    }

    /// Reads what the log gained and applies it: replayed before the first pass ends, live after,
    /// with the outputs acted on. Returns whether a line was read.
    fn read_log(&mut self) -> bool {
        let shared = self.app.clone();
        let app: &App = &shared;
        // Listed before any is read: a writer appends only to the newest day file there is, so each file before the
        // last one listed is whole by now.
        let files = studio_hook::day_files(&self.log).unwrap_or_default();
        let names: Vec<String> = (files.iter())
            .filter_map(|f| Some(f.file_name()?.to_str()?.to_owned()))
            .collect();
        // A file the loop stopped in that is gone was pruned, and every file left comes after it.
        let first = match &self.read_to {
            Some(at) => names.iter().position(|n| *n == at.file).unwrap_or(0),
            None => 0,
        };
        let mut outputs = Vec::new();
        let mut read = false;
        for name in names.iter().skip(first) {
            if self.read_to.as_ref().is_none_or(|at| at.file != *name) {
                self.read_to = Some(Position {
                    file: name.clone(),
                    offset: 0,
                });
                app.core().next_file(name);
            }
            read |= self.read_file(&mut outputs);
        }
        if !self.live {
            self.replayed();
        }
        for output in outputs {
            self.act(output);
        }
        if read {
            let roots = app.core().known_roots();
            if roots.len() != self.roots_saved {
                self.roots_saved = roots.len();
                save_roots(&self.log, &roots);
            }
            let keys = app.core().live_keys();
            self.fingerprints.retain(|key, _| keys.contains(key));
            // The decision history goes to the store, which keeps it across restarts (danielrispler/Falinks#479).
            let (studio, mut store) = app.core_and_cards();
            for session in studio.sessions() {
                unsaved(store.keep_decisions(&session.agent.id, &session.decisions));
            }
        }
        read
    }

    /// Reads the whole lines of the day file the loop is in from where it stopped, replayed or applied live, the live
    /// lines' outputs added to `outputs`. A line a writer is still writing waits for the next pass. A file gone under it
    /// reads nothing. Returns whether a line was read.
    fn read_file(&mut self, outputs: &mut Vec<Output>) -> bool {
        let shared = self.app.clone();
        let app: &App = &shared;
        let Some(at) = self.read_to.as_mut() else {
            return false;
        };
        let mut file = match File::open(self.log.join(&at.file)) {
            Err(e) if e.kind() == ErrorKind::NotFound => return false,
            Err(e) => {
                log::warn!("read the event log's {}: {e}", at.file);
                self.saves = false;
                return false;
            }
            Ok(file) => file,
        };
        if let Err(e) = file.seek(SeekFrom::Start(at.offset)) {
            log::warn!("read the event log's {}: {e}", at.file);
            self.saves = false;
            return false;
        }
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        let read_from = at.offset;
        // The core is locked per line, and not while the fingerprint runs `git`, so the pane's
        // commands do not wait on it.
        loop {
            match reader.read_until(b'\n', &mut line) {
                Ok(_) if line.ends_with(b"\n") => {}
                Ok(_) => break,
                Err(e) => {
                    log::warn!("read the event log's {}: {e}", at.file);
                    self.saves = false;
                    break;
                }
            }
            let starts = at.clone();
            at.offset += line.len() as u64;
            let text = String::from_utf8_lossy(&line);
            if !erase::accepts(app, &text) {
                app.core().pass_over(&text);
                // The next start reads it again.
                self.saves = false;
            } else if !takes(app, self.again.as_ref(), &text, &starts, self.live) {
                app.core().pass_over(&text);
            } else if self.live {
                // shortcut: fingerprints when the line is read, up to one poll after the prompt,
                // so an edit in between counts as Daniel's; take the fingerprint in the hook if a
                // card ever misses one.
                let looks = app.core().fingerprint_folders(&text);
                let changes = fingerprint_changes(looks, &mut self.fingerprints);
                outputs.extend(app.core().apply_with_changes(&text, changes));
            } else {
                app.core().replay(&text);
            }
            line.clear();
        }
        at.offset > read_from
    }

    /// The replay is done. A worktree's first fingerprint only records it, so the turns still open
    /// after the replay get their base now, and their `Stop` has something to compare with. The
    /// list goes first, so Daniel sees it while `git` runs.
    fn replayed(&mut self) {
        let shared = self.app.clone();
        let app: &App = &shared;
        self.again = None;
        app.replayed.store(true, Ordering::Release);
        app.refs.all_read.store(self.saves, Ordering::Release);
        // The final files a run before kept, so this pass diffs only the turns whose trees changed since (#1082).
        let kept = kept_file(&self.log);
        let lines = read_kept(&kept);
        // An old session's project joins the saved ones before the session leaves the list.
        see_projects(app);
        let mut lists = self.store_old((self.clock)(), &lines);
        let (mut studio, mut store) = app.core_and_cards();
        // What the replay made, before the card store's facts change it.
        let replayed = studio.save();
        let erased = studio.erased().clone();
        unsaved(store.restore(&mut studio));
        drop((store, studio));
        // A prompt replayed raised no output, so the rounds it answered are read now (spec #967).
        app.writing.replayed();
        // A log with no day file makes no state, which the next start would refuse.
        if let Some(at) = self.read_to.clone().filter(|_| self.saves) {
            let (log, now) = (self.log.clone(), (self.clock)());
            let saved_to = self.saved_to.clone();
            let shared = shared.clone();
            thread::spawn(move || {
                let held = shared.saved_state.lock().unwrap();
                let state = erase::cut_since(&shared, &erased, replayed);
                if state.is_none() {
                    log::error!(target: crate::SAVE_TARGET, "keep the replayed state: a deleted session can't be cut out of it");
                }
                let saved = state.is_some_and(|state| save_state(&log, &state));
                drop(held);
                if saved {
                    *saved_to.lock().unwrap() = Some(at.file.clone());
                    prune(&log, now, &at.file);
                }
            });
        }
        // Before this pass appends, which would run onto a torn last line.
        let files = app.session_files();
        tidy_kept(&kept, |line| in_file(app, &files, &mut lists, line));
        drop(files);
        app.core().restore_turn_files(lines);
        app.core().tick(millis());
        self.sent.list(app);
        // The sink hears the replay is done before this pass's `git` work, which can take a minute
        // on a long log (#182).
        app.events.replayed();
        // The first lookup of the PRs, which writes the briefs of the ready ones the start picks (`pr_briefs::Startup`).
        crate::prs::ask_later(&shared, crate::prs::Trigger::TurnEnd, None);
        let waiting = app.core().waiting_folders();
        fingerprint_changes(waiting, &mut self.fingerprints);
    }

    /// Moves the old sessions to their files, each with its turns' files of `kept`. Not when a day could not be read, as
    /// their files would say that it was, nor when a refused state could not be set aside: the next start tries both again.
    /// Either way the index then follows the files.
    fn store_old(&self, now: u64, kept: &[KeptTurnFiles]) -> Moved {
        let moved = match self.read_to.as_ref().filter(|_| self.saves) {
            Some(through) => session_files::store_old(&self.app, &self.log, now, through, kept),
            None => Moved::new(),
        };
        if !moved.is_empty() {
            session_files::hand_work(&self.app);
        }
        session_files::tend(&self.app);
        moved
    }

    /// Does what one live line's output asks.
    fn act(&mut self, output: Output) {
        let shared = self.app.clone();
        let app: &App = &shared;
        let writing = &app.writing;
        match output {
            Output::Card(request) | Output::Brief(request) => writing.brief(request),
            Output::Summary(request) => writing.summary(request),
            Output::Name(request) => writing.name(request),
            Output::Round(request) => writing.round(request),
            Output::Prompted { session_id } => writing.prompted(session_id),
            Output::NeedsYou { session_id, agent } => {
                tell(app, Notice::NeedsYou, &session_id, agent.as_deref());
            }
            Output::YourTurn { session_id } => {
                // The behaviour lines of the parts its new turns changed (spec #1019), unless they wait for Daniel's opening.
                writing.your_turn(session_id.clone());
                refresh_landed(&shared, Some(session_id.clone()));
                crate::prs::ask_later(&shared, crate::prs::Trigger::TurnEnd, None);
                // A merge that landed in the turn gets its part catch-ups written before the map is next shown.
                let folder = app.core().session(&session_id).map(|s| s.cwd.clone());
                if let Some(folder) = folder.filter(|f| !f.is_empty()) {
                    crate::part_catch_ups::turn_ended(&shared, folder);
                }
                tell(app, Notice::YourTurn, &session_id, None);
            }
            Output::Unhidden { session_id } => refresh_landed(&shared, Some(session_id)),
            Output::QuestionsInReply { session_id } => {
                tell(app, Notice::Round, &session_id, None);
            }
            Output::CommandBlocked { session_id, agent } => {
                tell(
                    app,
                    Notice::Titled("Auto mode blocked a command"),
                    &session_id,
                    agent.as_deref(),
                );
            }
            Output::Failed { session_id, agent } => {
                tell(
                    app,
                    Notice::Titled("Worker failed"),
                    &session_id,
                    Some(&agent),
                );
            }
            Output::Promoted { agent } => {
                // Its session can have been deleted for good since the line was read.
                let core = app.core();
                if core.with_subagent(&agent).next().is_some() {
                    unsaved(app.cards().promoted(&agent));
                }
                drop(core);
            }
            Output::Unrecognised {
                session_id,
                task_id,
            } => log::warn!(
                "unrecognised wake-up: a prompt of session {session_id} names \
                 task {task_id} in markup the studio does not know"
            ),
            // Reads the transcript's lines and nothing else (`AGENTS.md`).
            Output::Version { agent, transcript } => {
                let version = match transcript {
                    Some(path) => transcript_version(Path::new(&path)),
                    None => {
                        let version = program_version(agent);
                        if version.is_none() {
                            log::warn!("{agent}'s version: `{agent} --version` did not run");
                        }
                        version
                    }
                };
                if let Some(version) = version {
                    warn_of(agent, self.versions.check(agent, &version, millis()));
                }
            }
        }
    }
}

/// Whether the log line `text`, which starts at `at`, is to be applied: not one whose session's own file holds it, nor one the
/// saved state holds, which the start passes on its way through what it reads `again`.
fn takes(app: &App, again: Option<&Again>, text: &str, at: &Position, live: bool) -> bool {
    if app.session_files().is_empty() {
        return true;
    }
    let id = line_session(text);
    let held = again.is_some_and(|again| {
        session_files::before(at, &again.until)
            && !id.as_ref().is_some_and(|id| again.ids.contains(id))
    });
    !held && id.is_none_or(|id| app.session_files().takes(app, &id, at, live))
}

/// Prunes the log `log` by the clock's `now`, in Unix milliseconds, but for the days from `read_to` on, the day file the
/// saved state on disk stops in. A failed prune is said and tried again when the day changes.
fn prune(log: &Path, now: u64, read_to: &str) {
    match studio_hook::prune(log, now, read_to) {
        Ok(deleted) if !deleted.is_empty() => {
            log::info!("pruned the event log: {} day files deleted", deleted.len());
        }
        Ok(_) => {}
        Err(e) => log::warn!("prune the event log: {e}"),
    }
}

/// Removes the asks whose block the core saw open and then close, which ends their hooks' waits (#892).
fn end_answered_waits(app: &App) {
    if let Ok(data) = crate::answer::data() {
        crate::asks::pass(&data, &app.core());
    }
}

/// Sends the watched session's open answer requests, every one (#892), when they changed. They go
/// in the same pass as the list that shows "needs you" (danielrispler/Falinks#569).
fn emit_watched(app: &App) {
    if let Ok(data) = crate::answer::data()
        && let Some(asks) = app.watching().pass(&data, studio_hook::answer::now_ms())
    {
        app.events.emit("ask", asks);
    }
}

/// Shows the notices that are due, as one notification, and sends the sessions whose turn finished.
fn notify(app: &App) {
    // Asking for focus waits on the main thread, which never takes this lock.
    let focused = || app.events.focused();
    // Takes the core's lock under the notices' lock; `tell` never holds both.
    let needs_you = |id: &str| {
        let studio = app.core();
        studio.session(id).is_some_and(|s| s.state == NeedsYou)
    };
    let waits = |id: &str| {
        let studio = app.core();
        studio.session(id).is_some_and(|s| s.transcript.limit_wait)
    };
    app.notices().drop_your_turn(waits);
    let due = app.notices().due(uptime(), focused, needs_you, || {
        let studio = app.core();
        let selected = studio.selected().map(|s| s.agent.id.clone());
        let on_screen: Vec<String> = selected.into_iter().collect();
        drop(studio);
        on_screen
    });
    if let Some(notification) = due.notification {
        // The page shows it as a browser notification, when no tab of it is visible and focused (#331), and pressing
        // it selects its session, when it names one (spec #873).
        let studio_core::Notification {
            title,
            body,
            session,
        } = notification;
        app.events.emit(
            "notification",
            serde_json::json!({ "title": title, "body": body, "session": session }),
        );
    }
    if !due.finished.is_empty() {
        app.events
            .emit("finished", serde_json::to_value(&due.finished).unwrap());
    }
}

#[cfg(test)]
mod tests;

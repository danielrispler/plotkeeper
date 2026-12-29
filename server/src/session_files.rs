//! The sessions that left memory, each in a file of its own, `sessions/<id>.session` beside the event log (spec #1521,
//! "Session files"): one uncompressed JSON line, its [`Summary`], then the whole session, gzipped JSON.
//!
//! A session that ended, or was hidden, and has been silent for a week moves to its file at a start and when the UTC day
//! changes (`store_old`), and leaves memory only once the file was read back equal. Its next line in the log brings it back
//! (`SessionFiles::takes`). The file stays where it is then, so a session can be in both: the copy read through the later
//! place in the log wins, and no line at or before the file's place is applied to it again.
//!
//! The files are the truth. `sessions/index.jsonl` keeps their summaries, so a start reads only the files it has no fitting
//! row of (#1530).

use crate::{App, SAVE_TARGET, erase::Unfinished, unsaved};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::{self, BufRead, BufReader, ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::UNIX_EPOCH,
};
use studio_core::{
    Erasure, KeptTurnFiles, Position, Session, StoredSession, StoredWork, Studio, Work,
    empty_window, whole_json,
};
use studio_understanding::RoundStatus;

/// The file format's version, its own and not the saved state's `FORMAT`. A new field has a default and leaves it. A change
/// an older build must not read raises it, and adds the reader of the version before with its frozen sample.
const VERSION: u32 = 1;

/// How long a session is silent before it leaves memory.
const SILENT_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// What a session's file says of it on its first line, read without the rest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub version: u32,
    /// Its own id, then the ones a `/clear` gave it.
    pub ids: Vec<String>,
    /// The place in the event log it was read through.
    pub through: Position,
    /// How much of each migrated part before `through` it was read through, for one a later migration adds lines to.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub migrated: BTreeMap<String, u64>,
    /// What the page calls it.
    pub name: String,
    pub project: String,
    /// The folder it worked in last.
    pub folder: String,
    pub branch: Option<String>,
    pub agent: String,
    pub started_at: u64,
    pub last_event_at: u64,
    /// How many turns it has.
    pub turns: usize,
    /// Its agent had gone: a hidden session can leave memory before that.
    pub ended: bool,
    pub hidden: bool,
    pub off_list: bool,
    pub work: Work,
    /// The worktree roots its turns name.
    pub roots: Vec<String>,
}

impl Summary {
    fn of(stored: &StoredSession, through: &Position, migrated: BTreeMap<String, u64>) -> Self {
        let session = stored.session();
        let roots: BTreeSet<&str> = session.turn_roots().collect();
        Summary {
            version: VERSION,
            ids: stored.ids().cloned().collect(),
            through: through.clone(),
            migrated,
            name: shown_name(session),
            project: session.project.clone(),
            folder: session.cwd.clone(),
            branch: shown_branch(session).cloned(),
            agent: session.capabilities.agent.into(),
            started_at: session.agent.started_at,
            last_event_at: session.agent.last_event_at,
            turns: session.turns.len(),
            ended: session.has_ended(),
            hidden: session.is_deleted(),
            off_list: session.off_list,
            work: session.work.clone(),
            roots: roots.into_iter().map(str::to_owned).collect(),
        }
    }

    /// What is left to say of session `id` whose file can't say it, last written at `modified`.
    fn unread(id: String, modified: u64) -> Self {
        Summary {
            version: VERSION,
            name: id.clone(),
            ids: vec![id],
            through: Position {
                file: String::new(),
                offset: 0,
            },
            migrated: BTreeMap::new(),
            project: String::new(),
            folder: String::new(),
            branch: None,
            agent: String::new(),
            started_at: 0,
            last_event_at: modified,
            turns: 0,
            ended: true,
            hidden: false,
            off_list: false,
            work: Work::default(),
            roots: Vec::new(),
        }
    }

    /// Its session's own id.
    pub fn id(&self) -> &str {
        &self.ids[0]
    }

    /// Whether the session was read through the log line that starts at `at`.
    fn covers(&self, at: &Position) -> bool {
        // A migration can add lines to a migrated part that was read before (`migrate.rs`), after the ones it had.
        let read = match studio_hook::day_of(&at.file) {
            Some((_, false)) if at.file != self.through.file => {
                self.migrated.get(&at.file).copied().unwrap_or_default()
            }
            _ => u64::MAX,
        };
        before(at, &self.through) && at.offset < read
    }
}

/// Whether `a` comes before `b` in the log.
pub(crate) fn before(a: &Position, b: &Position) -> bool {
    let order = |at: &Position| {
        let day = studio_hook::day_of(&at.file);
        (day.map(|(day, live)| (day.to_owned(), live)), at.offset)
    };
    order(a) < order(b)
}

/// The page's branch of `session`: its transcript's, else the one that names it.
pub(crate) fn shown_branch(session: &Session) -> Option<&String> {
    (session.transcript.branch.as_ref()).or(session.identity.branch.as_ref())
}

/// The page's name of `session` (`sessionName` in `ui/list-model.ts`).
pub(crate) fn shown_name(session: &Session) -> String {
    if let Some(name) = &session.name {
        return name.clone();
    }
    let about = match &session.prompt_name {
        Some(name) => name.clone(),
        None => first_words(session),
    };
    match (about.is_empty(), session.identity.issue) {
        (false, Some(issue)) => format!("#{issue} · {about}"),
        (false, None) => about,
        (true, _) if session.identity.name.is_empty() => session.folder_name.clone(),
        (true, _) => session.identity.name.clone(),
    }
}

/// The first words of Daniel's first prompt, up to 40 characters, cut at a word where one ends by then.
fn first_words(session: &Session) -> String {
    const MOST: usize = 40;
    let first = (session.turns.iter()).find(|turn| !turn.prompt.is_empty() && !turn.wake_up);
    let prompt = first.map_or("", |turn| turn.prompt.as_str());
    let prompt = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = prompt.chars().take(MOST).collect();
    let whole = matches!(prompt[cut.len()..].chars().next(), None | Some(' '));
    match cut.rsplit_once(' ') {
        Some((words, _)) if !whole => words.into(),
        _ => cut,
    }
}

/// How a file was when its row was written: one that differs is another file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Stamp {
    bytes: u64,
    /// When it was last written, in nanoseconds of Unix time.
    modified: u64,
}

impl Stamp {
    fn of(file: &Path) -> Option<Self> {
        let metadata = fs::metadata(file).ok()?;
        let modified = metadata.modified().ok()?;
        Some(Stamp {
            bytes: metadata.len(),
            modified: (modified.duration_since(UNIX_EPOCH).ok()?.as_nanos())
                .try_into()
                .ok()?,
        })
    }
}

/// A line of the index: a file's summary, and how the file was. With no stamp the next start reads the file again.
#[derive(Clone, Serialize, Deserialize)]
struct Row {
    stamp: Option<Stamp>,
    summary: Summary,
}

/// The index's name in the folder of the files.
const INDEX: &str = "index.jsonl";

/// The name of the file of the session whose own id is `id`.
fn file_name(id: &str) -> String {
    written(id) + ".session"
}

/// `id` as a file's name has it. An id is an agent's word, so what no file's name may hold is written as `%` and its bytes in
/// hex.
pub(crate) fn written(id: &str) -> String {
    let written = id.bytes().map(|byte| match byte {
        b'-' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => char::from(byte).to_string(),
        _ => format!("%{byte:02x}"),
    });
    written.collect()
}

/// The id that `file_name` wrote as `name`.
pub(crate) fn id_of(name: &str) -> String {
    let mut parts = name.trim_end_matches(".session").split('%');
    let mut id = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        let byte = part
            .get(..2)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        id.extend(byte);
        id.extend(part.get(2..).unwrap_or_default().bytes());
    }
    String::from_utf8_lossy(&id).into_owned()
}

/// What is known of one session's file.
struct Entry {
    row: Row,
    state: FileState,
}

/// Whether a session's file reads whole, as far as this run looked.
#[derive(Clone, Copy, PartialEq)]
enum FileState {
    Unchecked,
    Whole,
    Damaged,
}

/// The stored sessions' files. Whoever moves a session to its file or back holds this for as long, and takes it before the
/// core.
pub struct SessionFiles {
    dir: PathBuf,
    /// Whether the folder could be listed. A start that could not tell what is stored stores nothing.
    listed: bool,
    /// What is known of each file, by its session's own id. A year has 15,000 of them: a hash table of that size is half empty, and
    /// macOS keeps the memory of the ones it outgrew for the process (#1720). Boxed, as a tree has empty places too.
    entries: BTreeMap<String, Box<Entry>>,
    /// The session's own id by each of its other ids, which may be another session's own (`own_id`).
    aliases: BTreeMap<String, String>,
    /// The files the index had no fitting row of, by their sessions' own ids: `tend` reads each whole.
    unchecked: Vec<String>,
    /// Whether the index on the disk differs from `entries`.
    changed: bool,
    /// The deletions for good that are not finished (`erase.rs`), which this lock orders with the moves and the index.
    pub(crate) deletions: Vec<Unfinished>,
}

impl SessionFiles {
    /// The files in the folder `dir`, each known by its row in the index or, when that doesn't fit it, by its first line. One
    /// whose first line can't be read either stays as it is, known by its row or else by its name.
    pub fn open(dir: PathBuf) -> Self {
        let mut files = SessionFiles {
            dir,
            listed: true,
            entries: BTreeMap::new(),
            aliases: BTreeMap::new(),
            unchecked: Vec::new(),
            changed: false,
            deletions: Vec::new(),
        };
        let listed = match fs::read_dir(&files.dir) {
            Err(e) if e.kind() == ErrorKind::NotFound => return files,
            Err(e) => {
                log::error!(
                    "list the stored sessions, so none is stored until plotkeeper restarts: {e}"
                );
                files.listed = false;
                return files;
            }
            Ok(listed) => listed,
        };
        let mut unfit = files.read_index();
        let names = listed.flatten().filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let id = name.ends_with(".session").then(|| id_of(&name))?;
            let known = files.entries.contains_key(&id) && file_name(&id) == name;
            (!known).then_some(name)
        });
        let names: Vec<String> = names.collect();
        files.changed = !names.is_empty() || !unfit.is_empty();
        for name in names {
            let path = files.dir.join(&name);
            let stamp = Stamp::of(&path);
            let (row, state) = match read_summary(&path) {
                Ok(summary) => (Row { stamp, summary }, FileState::Unchecked),
                Err((e, newer)) => {
                    log::warn!("read the stored session {}: {e}", path.display());
                    let modified = stamp.map_or(0, |s| s.modified / 1_000_000);
                    let summary = newer
                        .map(|newer| *newer)
                        .or_else(|| Some(unfit.remove(&name)?.summary))
                        .unwrap_or_else(|| Summary::unread(id_of(&name), modified));
                    let row = Row {
                        stamp: None,
                        summary,
                    };
                    (row, FileState::Damaged)
                }
            };
            // A copy that someone left beside the session's own file, which stands.
            let id = row.summary.id();
            if files.entries.contains_key(id) && file_name(id) != name {
                continue;
            }
            if state == FileState::Unchecked {
                files.unchecked.push(id.to_owned());
            }
            files.know(row, state);
        }
        files
    }

    /// Takes each row of the index that fits its file and that this build can read. Returns the other rows, by their files' names,
    /// which may have no file. A line that does not read has no row, and neither has its file.
    fn read_index(&mut self) -> HashMap<String, Row> {
        let mut unfit = HashMap::new();
        let Ok(index) = File::open(self.dir.join(INDEX)) else {
            return unfit;
        };
        let mut index = BufReader::new(index);
        let mut line = Vec::new();
        // One line at a time: macOS keeps the memory of the whole text for the process (#1720).
        while index
            .read_until(b'\n', &mut line)
            .is_ok_and(|read| read > 0)
        {
            let row = serde_json::from_slice::<Row>(&line).ok();
            line.clear();
            let Some((name, row)) =
                row.and_then(|row| Some((file_name(row.summary.ids.first()?), row)))
            else {
                continue;
            };
            let stamp = Stamp::of(&self.dir.join(&name));
            // A row of a newer format may leave out what this build should say of its file.
            if stamp.is_some() && row.stamp == stamp && row.summary.version <= VERSION {
                self.know(row, FileState::Unchecked);
            } else {
                unfit.insert(name, row);
            }
        }
        unfit
    }

    /// Keeps what is known of a file.
    fn know(&mut self, mut row: Row, state: FileState) {
        // A row that was read has room for more in each list than it holds, and all are kept as long as the server runs.
        row.summary.ids.shrink_to_fit();
        row.summary.roots.shrink_to_fit();
        row.summary.work.phases.shrink_to_fit();
        let id = row.summary.id().to_owned();
        for alias in &row.summary.ids[1..] {
            self.aliases.insert(alias.clone(), id.clone());
        }
        self.entries.insert(id, Box::new(Entry { row, state }));
    }

    /// The own id of the session that id `id` names among the files. An id names the session that has it as its own, in memory and in
    /// the files, and the one that has it as an alias only while there is none: a session that went on by a `/clear` goes on under the
    /// second id as a session of its own once its file is damaged, or the log lost what followed it.
    fn own_id(&self, id: &str) -> Option<&String> {
        let own = self.entries.get_key_value(id).map(|(own, _)| own);
        own.or_else(|| self.aliases.get(id))
    }

    /// Whether no session is stored, so no line of the log needs a look.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every stored session's summary, in the order of their ids, those of sessions that came back to memory since among them.
    pub fn summaries(&self) -> impl Iterator<Item = &Summary> {
        self.entries.values().map(|entry| &entry.row.summary)
    }

    /// The files whose first lines could not be read, so what they say may be missing from `summaries`; the folder itself
    /// when it could not be listed. Only as `open` found them.
    pub fn unread(&self) -> Vec<PathBuf> {
        if !self.listed {
            return vec![self.dir.clone()];
        }
        let damaged = (self.entries.iter()).filter(|(_, entry)| entry.state == FileState::Damaged);
        let mut files: Vec<PathBuf> = damaged.map(|(id, _)| self.file(id)).collect();
        files.sort();
        files
    }

    /// The stored sessions to show beside those in memory, `core`'s, each with whether it can't be opened. One that came back is
    /// memory's alone. But when memory has only a later part of a file's session, as the file is damaged or the log lost the lines
    /// between the two (`settle`), both show. The file's can't be opened then, unless the later part has another id of the session's. An empty window's session is left out, as memory's is.
    pub(crate) fn beside<'a>(
        &'a self,
        core: &'a Studio,
    ) -> impl Iterator<Item = (&'a Summary, bool)> {
        self.entries.values().filter_map(|entry| {
            let summary = &entry.row.summary;
            if !summary.hidden && empty_window(&summary.agent, &summary.folder, summary.turns) {
                return None;
            }
            let held = summary.ids.iter().find_map(|id| core.in_memory(id));
            let shows = held.is_none_or(|s| {
                (s.agent.id.as_str(), s.agent.started_at) != (summary.id(), summary.started_at)
            });
            let taken = core.in_memory(summary.id()).is_some();
            shows.then_some((summary, taken || entry.state == FileState::Damaged))
        })
    }

    /// The summary of the session that has id `id`, any of its ids.
    pub fn find(&self, id: &str) -> Option<&Summary> {
        Some(&self.entries.get(self.own_id(id)?)?.row.summary)
    }

    /// The whole session of the file of `id`, any of its ids.
    pub fn load(&self, id: &str) -> io::Result<StoredSession> {
        let own = self.own_id(id).ok_or(ErrorKind::NotFound)?;
        Ok(read(&self.file(own))?.1)
    }

    /// The file of the session whose own id is `id`.
    fn file(&self, id: &str) -> PathBuf {
        self.dir.join(file_name(id))
    }

    /// `load`, by the session's own id, and keeps whether the file read whole: a damaged one is said, and stands for nothing. The
    /// error is in the page's words.
    fn load_noting(&mut self, own: &str) -> Result<StoredSession, String> {
        let loaded = self.load(own);
        if let Err(e) = &loaded {
            log::warn!("read the stored session {own}: {e}");
        }
        if let Some(entry) = self.entries.get_mut(own) {
            entry.state = match &loaded {
                Ok(_) => FileState::Whole,
                Err(_) => FileState::Damaged,
            };
            if loaded.is_err() && entry.row.stamp.take().is_some() {
                self.changed = true;
            }
        }
        loaded.map_err(|e| {
            let file = self.file(own);
            format!(
                "This session can't be read from its file, {}: {e}",
                file.display()
            )
        })
    }

    /// The own id of the session that `id` names, in `core`'s memory or in its file: the one that has it as its own, wherever that
    /// is, else the one that has it as a `/clear` alias. Memory can answer first, as a session comes there with none of its aliases
    /// that another has as its own (`with_ids_alone`), and `own_id` keeps the same rule among the files.
    pub(crate) fn named(&self, core: &Studio, id: &str) -> Option<String> {
        let here = core.in_memory(id).map(|s| &s.agent.id);
        here.or_else(|| self.own_id(id)).cloned()
    }

    /// The ids that name session `own` and no other, `own` its own id: that one, then the aliases memory and its file have of it.
    /// One that is another session's own is not among them, though the file of `own` may still list it.
    pub(crate) fn ids_alone(&self, core: &Studio, own: &str) -> Vec<String> {
        let mut ids = core.ids_in_memory(own);
        if let Some(entry) = self.entries.get(own) {
            ids.extend(entry.row.summary.ids.iter().cloned());
        }
        let mut seen = HashSet::new();
        ids.retain(|id| seen.insert(id.clone()) && self.named(core, id).as_deref() == Some(own));
        ids
    }

    /// `stored`, just read from its file, as memory and the viewing slot take it: with the ids that name it alone.
    fn with_ids_alone(&self, core: &Studio, mut stored: StoredSession) -> StoredSession {
        stored.keep_aliases(&self.ids_alone(core, &stored.session().agent.id));
        stored
    }

    /// The own id of the session that has id `id`, any of its ids, when it is in its file and not in memory.
    fn out_of_memory(&self, app: &App, id: &str) -> Option<String> {
        let own = self.own_id(id)?;
        app.core().in_memory(id).is_none().then(|| own.clone())
    }

    /// Whether the file of the session `own` reads whole, read once a run.
    fn reads(&mut self, own: &str) -> bool {
        match self.entries.get(own).map(|entry| entry.state) {
            Some(FileState::Whole) => true,
            Some(FileState::Damaged) => false,
            Some(FileState::Unchecked) | None => self.load_noting(own).is_ok(),
        }
    }

    /// Brings the stored session `own` back to memory: the one Daniel has open as it is, any other from its file, with the
    /// card store's facts when `facts`.
    fn bring_back(&mut self, app: &App, own: &str, facts: bool) -> Result<(), String> {
        if app.core().slot_comes_back(own) {
            return Ok(());
        }
        let mut stored = self.load_noting(own)?;
        if facts {
            unsaved(app.cards().restore_session(stored.session_mut()));
        }
        let mut core = app.core();
        let stored = self.with_ids_alone(&core, stored);
        core.come_back(stored);
        drop(core);
        Ok(())
    }

    /// Session `id` in memory, any of its ids, brought back to it when it is stored; `None` for one that is nowhere, and why
    /// when its file can't be read.
    pub(crate) fn whole_session(&mut self, app: &App, id: &str) -> Result<Option<Session>, String> {
        if let Some(own) = self.out_of_memory(app, id) {
            self.bring_back(app, &own, true)?;
        }
        Ok(app.core().in_memory(id).cloned())
    }

    /// Session `id`, any of its ids, as the core's viewing slot takes it, when it is not in memory; `None` when it is nowhere
    /// either. A file that can't be read says why.
    pub(crate) fn load_to_view(
        &mut self,
        app: &App,
        id: &str,
    ) -> Result<Option<StoredSession>, String> {
        let Some(own) = self.out_of_memory(app, id) else {
            return Ok(None);
        };
        let mut stored = self.load_noting(&own)?;
        unsaved(app.cards().restore_session(stored.session_mut()));
        Ok(Some(self.with_ids_alone(&app.core(), stored)))
    }

    /// Refuses a line of the log about session `id` that nothing would apply: it is only in a file that can't be read.
    pub(crate) fn changeable(&mut self, app: &App, id: &str) -> Result<(), String> {
        let stored = self.out_of_memory(app, id);
        // The one in the viewing slot comes back from there.
        match stored.filter(|_| app.core().session(id).is_none()) {
            Some(own) => self.load_noting(&own).map(drop),
            None => Ok(()),
        }
    }

    /// The session in the file of the session whose own id is `own`, `None` when it has no file. The error is in the page's words.
    pub(crate) fn copy(&mut self, own: &str) -> Option<Result<StoredSession, String>> {
        (self.entries.contains_key(own)).then(|| self.load_noting(own))
    }

    /// The files of all sessions but `own`.
    pub(crate) fn others(&self, own: &str) -> Vec<PathBuf> {
        let others = self.entries.keys().filter(|id| *id != own);
        others.map(|id| self.file(id)).collect()
    }

    /// Those of `agents`, subagents of the session `own`, that another stored session has too: a fork goes on with the subagents of the
    /// session it copies. A file that is as it was for `read` is not read again. One that can't be read tells of none.
    pub(crate) fn shared_agents(
        &self,
        own: &str,
        agents: &BTreeSet<String>,
        read: &OthersAgents,
    ) -> BTreeSet<String> {
        if agents.is_empty() {
            return BTreeSet::new();
        }
        let read_before = |file: &PathBuf| {
            let (stamp, theirs) = read.files.get(file).filter(|_| read.agents == *agents)?;
            (Stamp::of(file)? == *stamp).then_some(theirs)
        };
        let shared = self.others(own).into_iter().flat_map(|file| {
            read_before(&file)
                .cloned()
                .unwrap_or_else(|| agents_in(&file, agents))
        });
        shared.collect()
    }

    /// The files that can't be read and whose text names one of `ids`, each by its path, but for those of the sessions `but`.
    pub(crate) fn unread_naming(
        &self,
        ids: &BTreeSet<String>,
        but: &BTreeSet<String>,
    ) -> Vec<PathBuf> {
        let damaged = (self.entries.iter()).filter(|(_, e)| e.state == FileState::Damaged);
        (damaged.filter(|(own, _)| !but.contains(*own)))
            .map(|(own, _)| self.file(own))
            // Nothing tells what one holds that can't be opened.
            .filter(|file| fs::read(file).map_or(true, |text| crate::erase::names(&text, ids)))
            .collect()
    }

    /// Drops the session of `erasure`, deleted for good, from what is known of the files, but not one that began after its deletion.
    /// None of its ids then names another session whose file lists it as an alias: a line of a resume would bring that one back.
    pub(crate) fn forget(&mut self, erasure: &Erasure) {
        let Erasure { ids, at } = erasure;
        for id in ids {
            if !matches!(is_until(&self.file(id), *at), Ok(false)) {
                self.changed |= self.entries.remove(id).is_some();
            }
        }
        let entries = &self.entries;
        (self.aliases).retain(|id, own| {
            entries.contains_key(own) && (!ids.contains(id) || ids.contains(own))
        });
        self.unchecked.retain(|id| entries.contains_key(id));
    }

    /// Erases the session of `erasure`, which `forget` was told, from the folder: its own file, its row in the index, and its ids
    /// where another session's file lists one as an alias. The caller syncs the folder. Returns what failed.
    pub(crate) fn erase(&mut self, erasure: &Erasure) -> Vec<String> {
        let Erasure { ids, at } = erasure;
        if !self.listed {
            return vec!["sessions: the folder can't be listed".into()];
        }
        let mut failed = Vec::new();
        let mut fail = |name: &str, e: io::Error| failed.push(format!("sessions/{name}: {e}"));
        for id in ids {
            let file = self.file(id);
            let erased = match is_until(&file, *at) {
                Ok(true) => fs::remove_file(&file),
                Ok(false) => Ok(()),
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e),
            };
            if let Err(e) = erased {
                fail(&file_name(id), e);
            }
        }
        let lists = |entry: &Entry| {
            let named = &entry.row.summary.ids;
            !ids.contains(&named[0]) && named.iter().any(|id| ids.contains(id))
        };
        let others: Vec<String> = (self.entries.values().filter(|entry| lists(entry)))
            .map(|entry| entry.row.summary.id().to_owned())
            .collect();
        for other in others {
            // One that can't be read stays as it is, and a line of its alias goes to a session of its own (`takes`).
            if self.reads(&other)
                && let Err(e) = without_aliases(&self.file(&other), ids)
            {
                // Its row keeps the alias, by which a later try finds it.
                fail(&file_name(&other), e);
                continue;
            }
            let stamp = Stamp::of(&self.file(&other));
            if let Some(entry) = self.entries.get_mut(&other) {
                let row = &mut entry.row;
                row.summary.ids.retain(|id| !ids.contains(id));
                // With none, the next start reads the file again.
                row.stamp = row.stamp.take().and(stamp);
            }
            self.changed = true;
        }
        if let Err(e) = self.write_index() {
            fail(INDEX, e);
        }
        failed
    }

    /// Writes the index when it differs from what is known, in place of the old one.
    fn write_index(&mut self) -> io::Result<()> {
        if !self.changed {
            return Ok(());
        }
        studio_workbench::write_atomic_with(&self.dir.join(INDEX), |index| {
            for entry in self.entries.values() {
                index.write_all(&whole_json(&entry.row))?;
                index.write_all(b"\n")?;
            }
            Ok(())
        })?;
        self.changed = false;
        Ok(())
    }

    /// Whether the log line of session `id` that starts at `at` is to be applied: not when its file was read through it.
    /// Any other line of a stored session first brings it back to memory, with the card store's facts once the log is read
    /// `live`; a replay's end gives them to every session.
    pub(crate) fn takes(&mut self, app: &App, id: &str, at: &Position, live: bool) -> bool {
        let Some(own) = self.own_id(id).cloned() else {
            return true;
        };
        if self.entries[&own].row.summary.covers(at) {
            // With a damaged file, what the log still has of the session is all there is.
            return !self.reads(&own);
        }
        // An alias can name a session of its own in memory by now, whose line this is then (`own_id`).
        let here = {
            let core = app.core();
            core.in_memory(id)
                .or_else(|| core.in_memory(&own))
                .is_some()
        };
        if !here && self.entries[&own].state != FileState::Damaged {
            // A damaged file is said, and the line is then applied to a session of its own.
            self.bring_back(app, &own, live).ok();
        }
        true
    }

    /// Settles which copy stands of each session that is both in the state `core` just took, read through `read_to`, and in
    /// a file, and drops the other from memory. Returns what of the log is to be read again, if any.
    ///
    /// The one read through the later place stands. But an older build passes over the files: a session it met again has
    /// only its later lines in the state, so the file stands and those lines are read again, while the log has them.
    pub(crate) fn settle(&mut self, app: &App, log: &Path, read_to: &Position) -> Option<Again> {
        let mut again: Option<Again> = None;
        let mut core = app.core();
        // Few are in both: a copy of every summary would leave its memory with the process (#1720).
        let both = self
            .summaries()
            .filter(|summary| (summary.ids.iter()).any(|id| core.in_memory(id).is_some()));
        let both: Vec<Summary> = both.cloned().collect();
        for mut summary in both {
            // One that has a file of its own under an alias of this one is no copy of it.
            let own = summary.id().to_owned();
            summary.ids.retain(|id| self.own_id(id) == Some(&own));
            let copies: BTreeMap<String, u64> = (summary.ids.iter())
                .filter_map(|id| core.in_memory(id))
                .map(|s| (s.agent.id.clone(), s.agent.started_at))
                .collect();
            let later = !before(&summary.through, read_to);
            let same = copies == BTreeMap::from([(summary.id().into(), summary.started_at)]);
            if copies.is_empty() || !later && same || !self.reads(summary.id()) {
                continue;
            }
            let copies: Vec<String> = copies.into_keys().collect();
            if later {
                core.let_go(&copies);
                continue;
            }
            let day = fs::metadata(log.join(&summary.through.file));
            if !day.is_ok_and(|day| summary.through.offset <= day.len()) {
                log::warn!(
                    "session {}: the log no longer has what came after its file, so its later part stands alone",
                    summary.id()
                );
                continue;
            }
            let again = again.get_or_insert_with(|| Again {
                from: read_to.clone(),
                until: read_to.clone(),
                ids: HashSet::new(),
            });
            again.ids.extend(core.let_go(&copies));
            again.ids.extend(summary.ids);
            if before(&summary.through, &again.from) {
                again.from = summary.through;
            }
        }
        drop(core);
        again
    }
}

/// Which of the subagents `agents` each session file has, read with no lock held.
#[derive(Default)]
pub(crate) struct OthersAgents {
    agents: BTreeSet<String>,
    files: HashMap<PathBuf, (Stamp, BTreeSet<String>)>,
}

impl OthersAgents {
    /// What `files` say of `agents`.
    pub(crate) fn read(files: Vec<PathBuf>, agents: BTreeSet<String>) -> Self {
        let files = files.into_iter().filter(|_| !agents.is_empty());
        let read = |file: PathBuf| {
            // Before the read, so a file that is replaced meanwhile is another one.
            let stamp = Stamp::of(&file)?;
            let theirs = agents_in(&file, &agents);
            Some((file, (stamp, theirs)))
        };
        let files = files.filter_map(read).collect();
        OthersAgents { agents, files }
    }
}

/// Those of `agents` that are subagents of the session in `file`.
fn agents_in(file: &Path, agents: &BTreeSet<String>) -> BTreeSet<String> {
    // Most files are ruled out by their text, which is far quicker than reading the session.
    let text = fs::read(file).and_then(|bytes| Ok(unzipped(&bytes)?.1));
    let named = text.is_ok_and(|text| crate::erase::names(&text, agents));
    let Some((_, stored)) = named.then(|| read(file).ok()).flatten() else {
        return BTreeSet::new();
    };
    let theirs = stored.session().agents.iter().map(|a| &a.agent.id);
    theirs.filter(|id| agents.contains(*id)).cloned().collect()
}

/// Gives the core the work of every ended session that has a file.
pub(crate) fn hand_work(app: &App) {
    let files = app.session_files();
    let ended = files.summaries().filter(|summary| summary.ended);
    let work: Vec<StoredWork> = ended
        .map(|summary| StoredWork {
            id: summary.id().into(),
            started_at: summary.started_at,
            work: summary.work.clone(),
        })
        .collect();
    // While the files are held, so that no session deleted for good meanwhile is among them.
    app.core().keep_stored_work(work);
    drop(files);
}

/// Brings the index up to the files on a thread of its own, when it differs: each file it had no fitting row of is read
/// whole first, so that a damaged one is known. The files are locked for one at a time.
pub(crate) fn tend(app: &Arc<App>) {
    let mut files = app.session_files();
    if !files.changed {
        return;
    }
    let unchecked = std::mem::take(&mut files.unchecked);
    drop(files);
    let app = app.clone();
    thread::spawn(move || {
        for own in unchecked {
            if !app.session_files().reads(&own) {
                app.list_changed();
            }
        }
        let written = app.session_files().write_index();
        if let Err(e) = written {
            log::warn!("write the index of the stored sessions: {e}");
        }
    });
}

/// A stretch of the log that a start reads again for some sessions alone.
pub(crate) struct Again {
    pub(crate) from: Position,
    pub(crate) until: Position,
    /// Every id of those sessions.
    pub(crate) ids: HashSet<String>,
}

/// Reads the first line of the session file `path`. One of a newer format is an error, with what of it this build knows.
fn read_summary(path: &Path) -> Result<Summary, (io::Error, Option<Box<Summary>>)> {
    let mut line = Vec::new();
    let read = File::open(path).and_then(|file| BufReader::new(file).read_until(b'\n', &mut line));
    read.map_err(|e| (e, None))?;
    summary(&line).map_err(|e| {
        let known = serde_json::from_slice::<Box<Summary>>(&line).ok();
        (e, known.filter(|known| !known.ids.is_empty()))
    })
}

fn summary(line: &[u8]) -> io::Result<Summary> {
    #[derive(Deserialize)]
    struct Head {
        version: u32,
    }
    let head: Head = serde_json::from_slice(line)?;
    if head.version > VERSION {
        return Err(io::Error::other("a newer plotkeeper wrote it"));
    }
    let summary: Summary = serde_json::from_slice(line)?;
    if summary.ids.is_empty() {
        return Err(io::Error::other("it names no session"));
    }
    Ok(summary)
}

/// Whether the session file `path` is of a session that began up to `at`: by when it was written, when it doesn't say.
fn is_until(path: &Path, at: u64) -> io::Result<bool> {
    let written = studio_hook::written_until(path, at)?;
    Ok(match read_summary(path) {
        Ok(summary) => summary.started_at <= at,
        Err((_, Some(known))) => known.started_at <= at,
        Err((_, None)) => written,
    })
}

/// Writes the session file `path` again without the aliases `ids`, which takes the old one's place once it reads back as the
/// same session.
fn without_aliases(path: &Path, ids: &BTreeSet<String>) -> io::Result<()> {
    let (mut summary, mut stored) = read(path)?;
    summary.ids.retain(|id| !ids.contains(id));
    stored.keep_aliases(&summary.ids);
    let new = zipped(&summary, &stored)?;
    studio_workbench::write_checked(path, &new, |new| {
        parsed(new).is_ok_and(|read| read == (summary, stored))
    })
}

/// Reads the session file `path` whole.
fn read(path: &Path) -> io::Result<(Summary, StoredSession)> {
    parsed(&fs::read(path)?)
}

/// The session file whose bytes are `bytes`.
fn parsed(bytes: &[u8]) -> io::Result<(Summary, StoredSession)> {
    let (line, json) = unzipped(bytes)?;
    Ok((summary(line)?, serde_json::from_slice(&json)?))
}

/// The first line of `bytes`, and the JSON that is gzipped after it.
pub(crate) fn unzipped(bytes: &[u8]) -> io::Result<(&[u8], Vec<u8>)> {
    let end = bytes.iter().position(|b| *b == b'\n');
    let end = end.ok_or(ErrorKind::UnexpectedEof)?;
    let mut json = Vec::new();
    GzDecoder::new(&bytes[end + 1..]).read_to_end(&mut json)?;
    Ok((&bytes[..end], json))
}

/// `line` as a line of JSON, then `rest` as gzipped JSON.
pub(crate) fn zipped(line: &impl Serialize, rest: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut bytes = whole_json(line);
    bytes.push(b'\n');
    let mut gzip = GzEncoder::new(bytes, Compression::default());
    gzip.write_all(&whole_json(rest))?;
    gzip.finish()
}

/// Makes what was renamed into the folder `dir` last through a power cut. Windows has no such call for a folder: NTFS keeps
/// a rename in its journal.
pub(crate) fn sync_folder(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(windows)]
    fs::metadata(dir)?;
    Ok(())
}

/// Each session that moved, by its own id, with whether its file holds each of its turns' file lists.
pub(crate) type Moved = HashMap<String, Vec<bool>>;

/// Moves the sessions that are old at `now` and have nothing pending to their files: each is written, the folder is synced
/// once, and each file is read back and compared before its session leaves memory. `through` is the place in the log `log`
/// the core has read to, and `kept` the turns' files that a start has not given the core yet. A failure leaves the session
/// in memory for the next time, and is said once for all of them.
pub(crate) fn store_old(
    app: &App,
    log: &Path,
    now: u64,
    through: &Position,
    kept: &[KeptTurnFiles],
) -> Moved {
    let mut files = app.session_files();
    let mut moved = Moved::new();
    let ids = app.core().leaving(now.saturating_sub(SILENT_MS));
    if !files.listed || ids.is_empty() {
        return moved;
    }
    let theirs = kept.iter().filter(|line| ids.contains(&line.session_id));
    app.core().restore_turn_files(theirs.cloned());
    let mut failed: Vec<String> = Vec::new();
    let written = write_all(&files, app, log, through, ids, &mut failed);
    for summary in written {
        let own = summary.id().to_owned();
        let read = read(&files.file(&own));
        // Locked for the comparison and the leaving, so nothing the page asks for changes the session between them.
        let mut core = app.core();
        let as_written = match read {
            Err(e) => Err(e),
            Ok((said, stored)) => match core.stored(&own) {
                Some(kept) if said == summary && kept == stored => Ok(stored),
                _ => Err(io::Error::other("its file does not read as the session")),
            },
        };
        match as_written {
            Err(e) => failed.push(format!("{own}: {e}")),
            // Daniel opened it meanwhile.
            Ok(_) if core.selected().is_some_and(|s| s.agent.id == own) => {}
            Ok(stored) => {
                core.let_go(std::slice::from_ref(&own));
                drop(core);
                let lists = stored.session().turns.iter();
                let lists = lists.map(|turn| turn.files.is_some()).collect();
                let stamp = Stamp::of(&files.file(&own));
                files.know(Row { stamp, summary }, FileState::Whole);
                files.changed = true;
                moved.insert(own, lists);
            }
        }
    }
    drop(files);
    if let [first, ..] = &failed[..] {
        log::error!(
            target: SAVE_TARGET,
            "store {} old sessions, which stay in memory; the first is {first}",
            failed.len()
        );
    }
    if !moved.is_empty() {
        app.list_changed();
    }
    moved
}

/// Writes the file of each of the sessions `ids` with nothing pending, and syncs their folder. Returns the summaries of the
/// files that are there for good.
fn write_all(
    files: &SessionFiles,
    app: &App,
    log: &Path,
    through: &Position,
    ids: Vec<String>,
    failed: &mut Vec<String>,
) -> Vec<Summary> {
    let parts = match prepare(files, log, through) {
        Ok(parts) => parts,
        Err(e) => {
            failed.extend(ids.into_iter().map(|id| format!("{id}: {e}")));
            return Vec::new();
        }
    };
    let mut written = Vec::new();
    for id in ids {
        let Some(stored) = app.core().stored(&id) else {
            continue;
        };
        if pending(app, &stored) {
            continue;
        }
        // Its decisions go to the card store with the next line read, when it is gone.
        unsaved(app.cards().keep_decisions(&id, &stored.session().decisions));
        let summary = Summary::of(&stored, through, parts.clone());
        match write(&files.file(&id), &summary, &stored) {
            Ok(()) => written.push(summary),
            Err(e) => failed.push(format!("{id}: {e}")),
        }
    }
    if let Err(e) = sync_folder(&files.dir) {
        failed.extend(written.drain(..).map(|s| format!("{}: {e}", s.id())));
    }
    written
}

/// Makes the folder, and gives the length of each migrated part before `through`.
fn prepare(
    files: &SessionFiles,
    log: &Path,
    through: &Position,
) -> io::Result<BTreeMap<String, u64>> {
    if !files.dir.exists() {
        fs::create_dir(&files.dir)?;
        files.dir.parent().map_or(Ok(()), sync_folder)?;
    }
    let mut parts = BTreeMap::new();
    for part in studio_hook::day_files(log)? {
        let name = part
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let at = Position {
            file: name.into(),
            offset: 0,
        };
        let migrated = studio_hook::day_of(name).is_some_and(|(_, live)| !live);
        if migrated && name != through.file && before(&at, through) {
            parts.insert(at.file, fs::metadata(&part)?.len());
        }
    }
    Ok(parts)
}

/// Writes the session file `file`, in place of one of the same session only: the file of a session that memory has just the
/// later part of (its file was damaged, or a newer plotkeeper's) stays, and so does that part, in memory.
fn write(file: &Path, summary: &Summary, stored: &StoredSession) -> io::Result<()> {
    if file.try_exists()? {
        let old = read_summary(file).map_err(|(e, _)| e)?;
        if (old.id(), old.started_at) != (summary.id(), summary.started_at) {
            return Err(io::Error::other("its older file holds more than memory"));
        }
    }
    studio_workbench::write_atomic(file, &zipped(summary, stored)?)
}

/// Whether something still waits on `stored` or is being written of it: a job of the writer, a turn's summary, or a round of
/// questions. An ask of its agent is the core's to see.
fn pending(app: &App, stored: &StoredSession) -> bool {
    stored.ids().any(|id| {
        app.writing.busy(id)
            || (app.cards().rounds(id).iter())
                .any(|r| matches!(r.status, RoundStatus::Open | RoundStatus::Extracting))
    })
}

#[cfg(test)]
mod tests;

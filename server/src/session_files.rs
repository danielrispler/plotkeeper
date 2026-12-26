//! The sessions that left memory, each in a file of its own, `sessions/<id>.session` beside the event log (spec #1521,
//! "Session files"): one uncompressed JSON line, its [`Summary`], then the whole session, gzipped JSON.
//!
//! A session that ended, or was hidden, and has been silent for a week moves to its file at a start and when the UTC day
//! changes (`store_old`), and leaves memory only once the file was read back equal. Its next line in the log brings it back
//! (`SessionFiles::takes`). The file stays where it is then, so a session can be in both: the copy read through the later
//! place in the log wins, and no line at or before the file's place is applied to it again.

use crate::{App, SAVE_TARGET, unsaved};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::{self, BufRead, BufReader, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};
use studio_core::{KeptTurnFiles, Position, Session, StoredSession, Work, whole_json};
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
        let branch = (session.transcript.branch.as_ref()).or(session.identity.branch.as_ref());
        let roots: BTreeSet<&str> = session.turn_roots().collect();
        Summary {
            version: VERSION,
            ids: stored.ids().cloned().collect(),
            through: through.clone(),
            migrated,
            name: shown_name(session),
            project: session.project.clone(),
            folder: session.cwd.clone(),
            branch: branch.cloned(),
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

/// The page's name of `session` (`sessionName` in `ui/list-model.ts`).
fn shown_name(session: &Session) -> String {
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

/// The stored sessions' files. Whoever moves a session to its file or back holds this for as long, and takes it before the
/// core.
pub struct SessionFiles {
    dir: PathBuf,
    /// Whether the folder could be listed. A start that could not tell what is stored stores nothing.
    listed: bool,
    /// Each file's summary, by its session's own id.
    summaries: HashMap<String, Summary>,
    /// The session's own id by each of its ids.
    own: HashMap<String, String>,
    /// Whether a file read whole when this run last tried, by its session's own id.
    whole: HashMap<String, bool>,
}

impl SessionFiles {
    /// The files in the folder `dir`, each known by its first line. One whose first line can't be read stays as it is.
    pub fn open(dir: PathBuf) -> Self {
        let mut files = SessionFiles {
            dir,
            listed: true,
            summaries: HashMap::new(),
            own: HashMap::new(),
            whole: HashMap::new(),
        };
        let entries = match fs::read_dir(&files.dir) {
            Err(e) if e.kind() == ErrorKind::NotFound => return files,
            Err(e) => {
                log::error!(
                    "list the stored sessions, so none is stored until plotkeeper restarts: {e}"
                );
                files.listed = false;
                return files;
            }
            Ok(entries) => entries,
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            if path.extension().is_none_or(|e| e != "session") {
                continue;
            }
            match read_summary(&path) {
                Ok(summary) => files.know(summary),
                Err(e) => log::warn!("read the stored session {}: {e}", path.display()),
            }
        }
        files
    }

    fn know(&mut self, summary: Summary) {
        let id = summary.id().to_owned();
        for own in &summary.ids {
            self.own.insert(own.clone(), id.clone());
        }
        self.summaries.insert(id, summary);
    }

    /// Whether no session is stored, so no line of the log needs a look.
    pub fn is_empty(&self) -> bool {
        self.summaries.is_empty()
    }

    /// Every stored session's summary, in no order, those of sessions that came back to memory since among them.
    pub fn summaries(&self) -> impl Iterator<Item = &Summary> {
        self.summaries.values()
    }

    /// The summary of the session that has id `id`, any of its ids.
    pub fn find(&self, id: &str) -> Option<&Summary> {
        self.summaries.get(self.own.get(id)?)
    }

    /// The whole session of the file of `id`, any of its ids.
    pub fn load(&self, id: &str) -> io::Result<StoredSession> {
        let own = self.own.get(id).ok_or(ErrorKind::NotFound)?;
        Ok(read(&self.file(own))?.1)
    }

    /// The file of the session whose own id is `id`. An id is an agent's word, so what no file's name may hold is written
    /// as `%` and its bytes in hex.
    fn file(&self, id: &str) -> PathBuf {
        let written = id.bytes().map(|byte| match byte {
            b'-' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => char::from(byte).to_string(),
            _ => format!("%{byte:02x}"),
        });
        let name: String = written.collect();
        self.dir.join(name + ".session")
    }

    /// Whether the file of the session `own` reads whole, read once a run: a damaged one is said, and stands for nothing.
    fn reads(&mut self, own: &str) -> bool {
        if let Some(whole) = self.whole.get(own) {
            return *whole;
        }
        let whole = self.load(own).map_or_else(|e| damaged(own, &e), |_| true);
        self.whole.insert(own.into(), whole);
        whole
    }

    /// Whether the log line of session `id` that starts at `at` is to be applied: not when its file was read through it.
    /// Any other line of a stored session first brings it back to memory, with the card store's facts once the log is read
    /// `live`; a replay's end gives them to every session.
    pub(crate) fn takes(&mut self, app: &App, id: &str, at: &Position, live: bool) -> bool {
        let Some(own) = self.own.get(id).cloned() else {
            return true;
        };
        if self.summaries[&own].covers(at) {
            // With a damaged file, what the log still has of the session is all there is.
            return !self.reads(&own);
        }
        if app.core().session(&own).is_some() || self.whole.get(&own) == Some(&false) {
            return true;
        }
        match self.load(&own) {
            Ok(mut stored) => {
                if live {
                    unsaved(app.cards().restore_session(stored.session_mut()));
                }
                self.whole.insert(own, true);
                app.core().come_back(stored);
            }
            Err(e) => {
                let whole = damaged(&own, &e);
                self.whole.insert(own, whole);
            }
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
        let stored: Vec<Summary> = self.summaries.values().cloned().collect();
        for summary in stored {
            let copies: BTreeMap<String, u64> = (summary.ids.iter())
                .filter_map(|id| core.session(id))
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

/// Says that the file of session `id` can't be read; false, as what `SessionFiles::whole` keeps of it.
fn damaged(id: &str, e: &io::Error) -> bool {
    log::error!("read the stored session {id}: {e}");
    false
}

/// A stretch of the log that a start reads again for some sessions alone.
pub(crate) struct Again {
    pub(crate) from: Position,
    pub(crate) until: Position,
    /// Every id of those sessions.
    pub(crate) ids: HashSet<String>,
}

/// Reads the first line of the session file `path`.
fn read_summary(path: &Path) -> io::Result<Summary> {
    let mut line = Vec::new();
    BufReader::new(File::open(path)?).read_until(b'\n', &mut line)?;
    summary(&line)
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

/// Reads the session file `path` whole.
fn read(path: &Path) -> io::Result<(Summary, StoredSession)> {
    let bytes = fs::read(path)?;
    let end = bytes.iter().position(|b| *b == b'\n');
    let end = end.ok_or(ErrorKind::UnexpectedEof)?;
    let mut json = Vec::new();
    GzDecoder::new(&bytes[end + 1..]).read_to_end(&mut json)?;
    Ok((summary(&bytes[..end])?, serde_json::from_slice(&json)?))
}

/// The bytes of a session file.
fn bytes(summary: &Summary, stored: &StoredSession) -> io::Result<Vec<u8>> {
    let mut bytes = whole_json(summary);
    bytes.push(b'\n');
    let mut gzip = GzEncoder::new(bytes, Compression::default());
    gzip.write_all(&whole_json(stored))?;
    gzip.finish()
}

/// Makes what was renamed into the folder `dir` last through a power cut. Windows has no such call for a folder: NTFS keeps
/// a rename in its journal.
fn sync_folder(dir: &Path) -> io::Result<()> {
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
                files.whole.insert(own.clone(), true);
                files.know(summary);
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
        let old = read_summary(file)?;
        if (old.id(), old.started_at) != (summary.id(), summary.started_at) {
            return Err(io::Error::other("its older file holds more than memory"));
        }
    }
    studio_workbench::write_atomic(file, &bytes(summary, stored)?)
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

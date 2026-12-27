//! Permanent deletion (spec #1521, #1540): one ended session leaves plotkeeper for good.
//!
//! The session first goes to `deleting/<id>.<unix ms>` beside the event log, whole and synced: that is the moment of deletion.
//! Then a [`Erasure`] line goes to the log, the stores forget the session, and it is cut out of every other file. The file in
//! `deleting/` goes last, so a stop anywhere leaves what the next start, or the next change of day, needs to finish.
//!
//! What came up to the deletion is old and goes; what came later is of a session that its agent resumed, and stays. Most
//! places say when an entry is from. The stores don't, so they forget the session before any new line of it is read
//! ([`accepts`]).
//!
//! What keeps each writer from putting the session back:
//! - The session files' lock is held through a deletion, and a move to files, a start's `settle`, the index's thread, a page's
//!   opening of a stored session and the kept turn files' appends all hold it too. It comes before every other lock.
//! - The core passes over the session's lines of up to the deletion from then on (`Studio::erase`), in this run and, from the
//!   file or the log's line, in the next.
//! - The start's save, on its own thread, may hold bytes from before: it cuts them first ([`cut_since`]), under
//!   `App::saved_state`. The saved states on the disk are cut under it too.
//! - A writer's job that runs or waits finds that the store forgot its session (`Mark`), and `TurnWriting::forget` drops what waits.
//!
//! What takes seconds is done with neither the session files' lock nor the core's held, and never on the read loop's thread
//! ([`rest_later`]): the saved states are cut once all other files are done with ([`cut_states`]), and the git refs of its turns go
//! once nothing else is left (#1541, [`delete_refs`]). The file in `deleting/` then holds only their names and trees, by
//! repository. [`RefsWork`] has one thread at a time run git, and what comes of it is written only to a deletion that is still
//! there.

use crate::{
    App, SAVE_TARGET,
    session_files::{OthersAgents, SessionFiles, id_of, sync_folder, unzipped, written, zipped},
    write_to,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, BufRead, BufReader, ErrorKind, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
use studio_core::{
    Erasure, Position, StoredSession, Studio, is_state_without, line_session, project_of,
    state_without,
};
use studio_understanding::{
    SESSION_STORES, TurnRef, TurnRefs, anchors_made, is_there, millis, turn_refs,
};
use studio_workbench::write_checked;

/// The version of the files in `deleting/`. A new field has a default and leaves it.
const VERSION: u32 = 1;

/// The folder of the deletions that are not finished.
const FOLDER: &str = "deleting";

/// The first line of a file in `deleting/`. The copies of the session follow it as gzipped JSON, a list: the session, and the
/// earlier part of it that only its file had, if any. The list is empty once only git refs are left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Deletion {
    version: u32,
    /// The session's own id, then the ones a `/clear` gave it.
    ids: Vec<String>,
    /// Its subagents, but for those that another session has too.
    agents: BTreeSet<String>,
    /// Those of its `ids` that another session has as a subagent, whose summary that session shows.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    agent_elsewhere: BTreeSet<String>,
    /// When it was deleted, in Unix milliseconds.
    at: u64,
    step: Step,
    /// Its project's folder; empty once no ref is looked for from there.
    project: String,
    /// The worktrees its turns ran in, whose git refs are the last to go. Two of one path are of two copies, whose turns of one
    /// number had different trees.
    repos: Vec<Repo>,
}

/// A repository that may still have git refs of the session's turns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Repo {
    repo: String,
    /// Each ref to delete, with the tree it was recorded with; empty until only refs are left ([`shrink`]).
    #[serde(default)]
    refs: BTreeMap<String, String>,
}

/// What the work that a deletion leaves to a thread goes by, in the [`App`].
#[derive(Default)]
pub(crate) struct RefsWork {
    /// Whether the start's replay read every line there is, so that each session its agent resumed is known.
    pub(crate) all_read: AtomicBool,
    /// Held by the one thread that deletes refs. It comes before every other lock, and the read loop never takes it.
    one_at_a_time: Mutex<()>,
    /// Whether the read loop is to start a thread for the saved states and the refs ([`rest_later`]).
    due: AtomicBool,
}

/// How far a deletion came: all up to this is done, and is not done again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    /// The session is in `deleting/`.
    Moved,
    /// Its line is in the event log.
    Logged,
    /// The stores forgot it, so new lines of its ids can be read.
    Stores,
    /// Every other file did too, but the saved states.
    Files,
    /// Only git refs are left.
    Data,
}

impl Deletion {
    fn erasure(&self) -> Erasure {
        Erasure {
            ids: self.ids.iter().cloned().collect(),
            at: self.at,
        }
    }

    /// Whether only git refs are left, and it says which.
    fn waits_for_refs(&self) -> bool {
        self.step == Step::Data && self.repos.iter().all(|repo| !repo.refs.is_empty())
    }

    /// Its session's ids, and those of its subagents that go with it.
    fn all_ids(&self) -> BTreeSet<String> {
        self.ids.iter().chain(&self.agents).cloned().collect()
    }

    fn add_ref(&mut self, repo: &str, (name, tree): TurnRef) {
        let fits = |r: &&mut Repo| r.repo == repo && r.refs.get(&name).is_none_or(|t| *t == tree);
        if let Some(there) = self.repos.iter_mut().find(fits) {
            there.refs.insert(name, tree);
        } else {
            self.repos.push(Repo {
                repo: repo.to_owned(),
                refs: BTreeMap::from([(name, tree)]),
            });
        }
    }
}

/// A deletion that is not finished.
pub struct Unfinished {
    file: PathBuf,
    id: String,
    at: u64,
    /// `None` for a file this build can't read, which stays as it is.
    deletion: Option<Deletion>,
    /// What is still there, in the page's words.
    left: Vec<String>,
}

impl Unfinished {
    fn is(&self, id: &str, at: u64) -> bool {
        self.id == id && self.at == at
    }

    /// Whether the stores still have the session, so that a new line of its ids can't be read yet.
    fn holds_back(&self) -> bool {
        (self.deletion.as_ref()).is_some_and(|deletion| deletion.step < Step::Stores)
    }

    /// Whether the saved states are next.
    fn waits_for_states(&self) -> bool {
        (self.deletion.as_ref()).is_some_and(|deletion| deletion.step == Step::Files)
    }

    /// Whether only git refs are left. Without its file the session of any other could come back, and of one that can't be read
    /// nobody knows.
    fn can_forget(&self) -> bool {
        (self.deletion.as_ref()).is_some_and(|deletion| deletion.step == Step::Data)
    }

    /// What leaves the core and the log's lines. For a file that can't be read, what its name says.
    fn erasure(&self) -> Erasure {
        let of_name = || Erasure {
            ids: BTreeSet::from([self.id.clone()]),
            at: self.at,
        };
        self.deletion
            .as_ref()
            .map_or_else(of_name, Deletion::erasure)
    }
}

/// What the page is told of a deletion that is not finished.
#[derive(Debug, Hash, Serialize)]
pub struct UnfinishedDeletion {
    pub id: String,
    pub at: u64,
    /// What is still there, each in the page's words.
    pub left: Vec<String>,
    /// Whether only git refs are left, so that `forget_deletion` drops it.
    pub can_forget: bool,
}

/// What a deletion of a session would leave, for the page's question before it.
#[derive(Debug, Serialize)]
pub struct EraseFacts {
    /// Whether the retired cards' files hold the session. They stay as they are.
    pub retired_cards: bool,
    /// The names of the files that name the session and that plotkeeper can't read, which stay whole.
    pub unreadable: Vec<String>,
}

/// Deletes the ended session `id`, any of its ids, for good. An error says why nothing was deleted, or what could not be erased
/// yet: the session is gone then, and the next start or change of day tries the rest again. Git refs that are left are no error:
/// `unfinished_deletions` has them.
pub fn erase_session(app: &App, id: &str) -> Result<(), String> {
    let read = read_others(app, id);
    let mut files = app.session_files();
    let open = app.core().selection().is_some();
    let deleted = begin(app, &mut files, id, &read).map(|mut deletion| {
        let failed = finish(app, &mut files, &mut deletion);
        let this = (deletion.id.clone(), deletion.at);
        if !deletion.left.is_empty() {
            files.deletions.push(deletion);
        }
        (failed, this)
    });
    drop(files);
    let selected = crate::selected(app);
    if open && selected.is_null() {
        // The page closes its panel. The read loop sends only what differs from what it sent, and it doesn't know what a page
        // opened since.
        app.events.emit("selected", selected);
    }
    app.list_changed();
    let deleted = deleted.map(|(mut failed, (id, at))| {
        failed.extend(cut_states(app, |deletion| deletion.is(&id, at)));
        delete_refs(app, |deletion| deletion.is(&id, at));
        // Another tab's notice goes with the refs.
        app.list_changed();
        failed
    });
    match &deleted?[..] {
        [] => Ok(()),
        failed => Err(format!(
            "The session is deleted, but some of it could not be erased yet. plotkeeper tries the rest again later: {}",
            failed.join("; ")
        )),
    }
}

/// The deletions that are not finished, oldest first.
pub fn unfinished_deletions(app: &App) -> Vec<UnfinishedDeletion> {
    let files = app.session_files();
    let mut unfinished: Vec<_> = (files.deletions.iter())
        .map(|deletion| UnfinishedDeletion {
            id: deletion.id.clone(),
            at: deletion.at,
            left: deletion.left.clone(),
            can_forget: deletion.can_forget(),
        })
        .collect();
    drop(files);
    unfinished.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    unfinished
}

/// Tries the deletion of `id` at `at` again, when the page asks. An error says what is still left. One that is not there was
/// finished or forgotten meanwhile, which is no error.
pub fn retry_deletion(app: &App, id: &str, at: u64) -> Result<(), String> {
    if !app.replayed.load(Ordering::Acquire) {
        return Err(STILL_READING.into());
    }
    let this = |deletion: &Unfinished| deletion.is(id, at);
    finish_all(app, &mut app.session_files(), this);
    cut_states(app, this).iter().for_each(|e| log_failed(e));
    delete_refs(app, this);
    app.list_changed();
    let files = app.session_files();
    let left = files.deletions.iter().find(|deletion| this(deletion));
    let left = left.map(|deletion| deletion.left.join("; "));
    drop(files);
    left.map_or(Ok(()), |left| {
        Err(format!(
            "Some of the deleted session could not be erased yet: {left}"
        ))
    })
}

/// Drops what is left of the deletion of `id` at `at`, which is git refs alone: they stay in their repositories, which it does not
/// touch. Any other is refused with the reason. One that is not there is no error, as for `retry_deletion`.
pub fn forget_deletion(app: &App, id: &str, at: u64) -> Result<(), String> {
    let mut files = app.session_files();
    let Some(index) = files.deletions.iter().position(|d| d.is(id, at)) else {
        return Ok(());
    };
    let deletion = &files.deletions[index];
    if !deletion.can_forget() {
        return Err(format!(
            "This deletion can't be forgotten, as the session could come back: {}",
            deletion.left.join("; ")
        ));
    }
    there(remove(&deletion.file)).map_err(|e| of_file(app, &deletion.file, e))?;
    files.deletions.remove(index);
    drop(files);
    app.list_changed();
    Ok(())
}

/// What a deletion of session `id`, any of its ids, would leave.
pub fn erase_facts(app: &App, id: &str) -> Result<EraseFacts, String> {
    let mut files = app.session_files();
    let core = app.core();
    let own = files.named(&core, id).ok_or(NO_SESSION)?;
    let its_own: BTreeSet<String> = files.ids_alone(&core, &own).into_iter().collect();
    let here = core.stored(&own);
    drop(core);
    let copy = here.map_or_else(|| files.copy(&own).ok_or(NO_SESSION.into()).flatten(), Ok)?;
    let mut ids = its_own.clone();
    ids.extend(subagents(&copy));
    let data = data(app);
    let retired = ["cards.json", "cards-v1.json", "cards-v2.json"];
    let retired_cards =
        (retired.iter()).any(|name| fs::read(data.join(name)).is_ok_and(|text| names(&text, &ids)));
    let mut unreadable = files.unread_naming(&ids, &its_own);
    drop(files);
    let of_ids = Erasure {
        ids: ids.clone(),
        at: u64::MAX,
    };
    for name in SESSION_STORES {
        // A cache that does not parse opens empty and stays, unlike the other stores (`CardStore::open`).
        let read = fs::read(data.join(name)).unwrap_or_default();
        if names(&read, &ids) && serde_json::from_slice::<serde::de::IgnoredAny>(&read).is_err() {
            unreadable.push(data.join(name));
        }
    }
    for (name, path) in listed(&data).map_err(|e| e.to_string())? {
        let unread = match fs::read(&path) {
            _ if !is_state(&name) && !name.contains(".unreadable-") => false,
            // Nothing tells what it holds.
            Err(_) => true,
            Ok(text) if !names(&text, &ids) => false,
            Ok(text) if is_state(&name) => {
                str::from_utf8(&text).map_or(true, |text| state_without(text, &of_ids).is_err())
            }
            Ok(_) => true,
        };
        if unread {
            unreadable.push(path);
        }
    }
    let named = |path: &PathBuf| shown(&data, path);
    Ok(EraseFacts {
        retired_cards,
        unreadable: unreadable.iter().map(named).collect(),
    })
}

/// The folders that the unfinished deletions in the data folder `data` name, where git refs may be left, and the files there that
/// can't be read. For `plotkeeper uninstall`, which runs beside no plotkeeper; it changes nothing.
pub fn folders_with_refs(data: &Path) -> io::Result<(BTreeSet<String>, Vec<PathBuf>)> {
    let (mut folders, mut unread) = (BTreeSet::new(), Vec::new());
    let entries = there(listed(&data.join(FOLDER)))?.unwrap_or_default();
    for (_, file) in entries
        .into_iter()
        .filter(|(name, _)| !name.starts_with('.'))
    {
        let Ok((deletion, _)) = read(&file) else {
            unread.push(file);
            continue;
        };
        for Repo { repo, .. } in deletion.repos {
            folders.insert(project_of(&repo).to_owned());
            folders.insert(repo);
        }
        folders.insert(deletion.project);
    }
    folders.remove("");
    Ok((folders, unread))
}

/// Takes the deletions an earlier run left in `deleting/` and finishes what can be finished, before the state is taken, a
/// session moves to its file or the index is written. The saved states wait: `leave` drops the sessions from what a start takes.
pub(crate) fn finish_left(app: &App) {
    let mut files = app.session_files();
    let folder = data(app).join(FOLDER);
    let entries = match listed(&folder) {
        Err(e) if e.kind() == ErrorKind::NotFound => return,
        Err(e) => {
            log::error!(target: SAVE_TARGET, "list the unfinished deletions: {e}");
            return;
        }
        Ok(entries) => entries,
    };
    for (name, file) in entries {
        // Only a write of this folder that a crash cut short leaves one, and the lock says that none runs.
        if name.starts_with('.') {
            if let Err(e) = fs::remove_file(&file) {
                log::error!(target: SAVE_TARGET, "delete {}: {e}", file.display());
            }
            continue;
        }
        let Some((id, at)) = name.rsplit_once('.') else {
            continue;
        };
        let Ok(at) = at.parse() else {
            continue;
        };
        let (deletion, left) = match read(&file) {
            Ok((deletion, _)) => (Some(deletion), Vec::new()),
            Err(e) => (None, vec![format!("{FOLDER}/{name} can't be read: {e}")]),
        };
        files.deletions.push(Unfinished {
            id: (deletion.as_ref()).map_or_else(|| id_of(id), |d| d.ids[0].clone()),
            file,
            at,
            deletion,
            left,
        });
    }
    finish_all(app, &mut files, |_| true);
    drop(files);
    rest_is_due(app);
}

/// Tries the unfinished deletions again, as each change of day does.
pub(crate) fn retry(app: &App) {
    finish_all(app, &mut app.session_files(), |_| true);
    rest_is_due(app);
    // A day with no line still tells the page what is left.
    app.list_changed();
}

/// Has the read loop hand the saved states and the refs to a thread at the end of its pass ([`rest_later`]).
fn rest_is_due(app: &App) {
    app.refs.due.store(true, Ordering::Release);
}

/// Cuts the saved states and deletes the refs that are due on a thread of its own. The refs only once the start has read the whole
/// log: before that, nobody knows what a session that was resumed records. A start that could not read it all leaves them to
/// the next.
pub(crate) fn rest_later(app: &Arc<App>) {
    if !app.refs.due.swap(false, Ordering::AcqRel) {
        return;
    }
    let files = app.session_files();
    let waits = |deletion: &Unfinished| {
        let refs =
            |said: &Deletion| said.waits_for_refs() && app.refs.all_read.load(Ordering::Acquire);
        deletion.waits_for_states() || deletion.deletion.as_ref().is_some_and(refs)
    };
    let any = files.deletions.iter().any(waits);
    drop(files);
    if any {
        let app = app.clone();
        thread::spawn(move || {
            cut_states(&app, |_| true)
                .iter()
                .for_each(|e| log_failed(e));
            delete_refs(&app, |_| true);
            app.list_changed();
        });
    }
}

/// Takes the sessions that were deleted for good out of the core, which just took the saved state, and has it pass over their
/// lines: those of the unfinished deletions, and those the log `log` says from `from` on, or anywhere.
pub(crate) fn leave(app: &App, files: &SessionFiles, log: &Path, from: Option<&Position>) {
    let mut erasures: Vec<Erasure> = files.deletions.iter().map(Unfinished::erasure).collect();
    if let Err(e) = each_line(log, from, |line| erasures.extend(Erasure::of_line(line))) {
        log::warn!("read the event log for deletions: {e}");
    }
    let mut core = app.core();
    for erasure in &erasures {
        core.erase(erasure);
    }
    drop(core);
}

/// Whether the log line `line` can be read: not one of a session deleted for good whose entries the stores still have, as no
/// later try could tell the old ones from the new. That deletion is tried again first.
pub(crate) fn accepts(app: &App, line: &str) -> bool {
    let mut files = app.session_files();
    if !files.deletions.iter().any(Unfinished::holds_back) {
        return true;
    }
    let Some(id) = line_session(line) else {
        return true;
    };
    let of_line = |deletion: &Unfinished| deletion.erasure().ids.contains(&id);
    let waits = |deletion: &Unfinished| deletion.holds_back() && of_line(deletion);
    finish_all(app, &mut files, waits);
    rest_is_due(app);
    !files.deletions.iter().any(waits)
}

/// The saved state `state` without the sessions deleted for good since the core made it, when `before` was what the core knew of
/// deletions; `None` when it can't be cut. Called while `App::saved_state` is held.
pub(crate) fn cut_since(
    app: &App,
    before: &BTreeMap<String, u64>,
    state: Vec<u8>,
) -> Option<Vec<u8>> {
    let mut since: BTreeMap<u64, BTreeSet<String>> = BTreeMap::new();
    for (id, at) in app.core().erased() {
        if before.get(id) != Some(at) {
            since.entry(*at).or_default().insert(id.clone());
        }
    }
    let mut state = Some(state);
    for (at, ids) in since {
        let text = String::from_utf8(state?).ok()?;
        let cut = state_without(&text, &Erasure { ids, at }).ok()?;
        state = Some(cut.unwrap_or(text).into_bytes());
    }
    state
}

/// Whether `text` holds one of `ids` as a JSON string, or as the start of a turn's id.
pub(crate) fn names(text: &[u8], ids: &BTreeSet<String>) -> bool {
    let text = String::from_utf8_lossy(text);
    ids.iter().any(|id| {
        let quoted = Value::from(id.as_str()).to_string();
        let start = quoted.trim_end_matches('"');
        let ends = |at: usize| text[at + start.len()..].starts_with(['"', '@']);
        text.match_indices(start).any(|(at, _)| ends(at))
    })
}

const NO_SESSION: &str = "plotkeeper has no such session";

const STILL_READING: &str = "plotkeeper is still reading its event log. Try again in a moment";

/// What the other sessions' files say of the subagents of session `id`, read before its deletion holds the files' lock: that is a
/// second for some thousand files. Nothing for a session that will be refused.
fn read_others(app: &App, id: &str) -> OthersAgents {
    let mut files = app.session_files();
    let core = app.core();
    let Some(own) = (files.named(&core, id)).filter(|own| ended(&core, &files, own).is_ok()) else {
        return OthersAgents::default();
    };
    let here = core.stored(&own);
    let ids = files.ids_alone(&core, &own);
    drop(core);
    let stored = files.copy(&own).and_then(Result::ok);
    let others = files.others(&own);
    drop(files);
    OthersAgents::read(others, as_agents(app, &ids, here.iter().chain(&stored)))
}

/// The ids under which something may be kept of a subagent when the session of `ids` and `copies` is deleted: its subagents', and
/// those of its own with a summary, as another session's subagent has.
fn as_agents<'a>(
    app: &App,
    ids: &[String],
    copies: impl Iterator<Item = &'a StoredSession>,
) -> BTreeSet<String> {
    let cards = app.cards();
    let summed_up = |id: &&String| cards.agent_summary(id).is_some();
    let own = ids.iter().filter(summed_up).cloned();
    own.chain(copies.flat_map(subagents)).collect()
}

/// Moves the session `id` out of memory and into `deleting/`, when `read` is what the other sessions' files said of its subagents
/// before. An error says why nothing changed.
fn begin(
    app: &App,
    files: &mut SessionFiles,
    id: &str,
    read: &OthersAgents,
) -> Result<Unfinished, String> {
    if !app.replayed.load(Ordering::Acquire) {
        return Err(STILL_READING.into());
    }
    let core = app.core();
    let own = files.named(&core, id).ok_or(NO_SESSION)?;
    // Checked again below, under the lock that the deletion holds.
    ended(&core, files, &own)?;
    let here = core.stored(&own);
    let ids = files.ids_alone(&core, &own);
    drop(core);
    let stored = files.copy(&own);
    // An older file that can't be read takes nothing along that memory doesn't have.
    let stored = match stored {
        Some(Err(e)) if here.is_none() => return Err(e),
        stored => stored.and_then(Result::ok),
    };
    let project = |copy: &StoredSession| copy.session().project.clone();
    let project = here.as_ref().or(stored.as_ref()).map(project);
    let project = project.unwrap_or_default();
    let known = as_agents(app, &ids, here.iter().chain(&stored));
    let mut shared = files.shared_agents(&own, &known, read);

    let mut core = app.core();
    ended(&core, files, &own)?;
    let here = core.stored(&own);
    // The file's copy is an earlier state of the session in memory, or a part of it that memory never had.
    let earlier = |stored: &StoredSession| {
        here.as_ref()
            .is_none_or(|here| here.session().agent.started_at != stored.session().agent.started_at)
    };
    let copies: Vec<StoredSession> = (here.iter().cloned())
        .chain(stored.filter(earlier))
        .collect();
    let ids = files.ids_alone(&core, &own);
    let mut agents: BTreeSet<String> = copies.iter().flat_map(subagents).collect();
    shared.extend(agents.iter().chain(&ids).filter_map(|agent| {
        // One can be a session of its own.
        let session = files.named(&core, agent).is_some_and(|s| s != own);
        let mut others = core.with_subagent(agent).filter(|s| s.agent.id != own);
        (session || others.next().is_some()).then(|| agent.clone())
    }));
    agents.retain(|agent| !shared.contains(agent));
    shared.retain(|id| ids.contains(id));
    let last = copies.iter().map(|copy| copy.session().agent.last_event_at);
    let mut at = last.fold(millis(), u64::max);
    let folder = data(app).join(FOLDER);
    let mut file = folder.join(format!("{}.{at}", written(&own)));
    // One of an earlier deletion of the session, which stays.
    while file.exists() {
        at += 1;
        file = folder.join(format!("{}.{at}", written(&own)));
    }
    let roots: BTreeSet<&str> = (copies.iter())
        .flat_map(|copy| copy.session().turn_roots())
        .collect();
    let repo = |root: &str| Repo {
        repo: root.to_owned(),
        refs: BTreeMap::new(),
    };
    let deletion = Deletion {
        version: VERSION,
        ids,
        agents,
        agent_elsewhere: shared,
        at,
        step: Step::Moved,
        project,
        repos: roots.into_iter().map(repo).collect(),
    };
    keep(&file, &deletion, &copies).map_err(|e| {
        // It must not finish what the page was told did not happen.
        fs::remove_file(&file).ok();
        format!("The session was not deleted: {}: {e}", file.display())
    })?;
    core.erase(&deletion.erasure());
    drop(core);
    Ok(Unfinished {
        file,
        id: own,
        at,
        deletion: Some(deletion),
        left: Vec::new(),
    })
}

/// Whether session `own` ended, hidden or not: a running one is refused.
fn ended(core: &Studio, files: &SessionFiles, own: &str) -> Result<(), String> {
    let ended = match core.in_memory(own) {
        Some(session) => session.has_ended(),
        None => files.find(own).is_some_and(|summary| summary.ended),
    };
    (ended.then_some(())).ok_or("Only an ended session can be deleted for good".into())
}

fn subagents(copy: &StoredSession) -> Vec<String> {
    let agents = copy.session().agents.iter();
    agents.map(|a| a.agent.id.clone()).collect()
}

/// Writes the file of a deletion that begins, or that only waits for git refs, and reads it back before it counts.
fn keep(file: &Path, deletion: &Deletion, copies: &[StoredSession]) -> io::Result<()> {
    let folder = file.parent().ok_or(ErrorKind::InvalidInput)?;
    if !folder.exists() {
        fs::create_dir(folder)?;
        folder.parent().map_or(Ok(()), sync_folder)?;
    }
    write_checked(file, &zipped(deletion, &copies)?, |bytes| {
        parsed(bytes).is_ok_and(|(said, read)| said == *deletion && read == copies)
    })?;
    sync_folder(folder)
}

/// The deletion in `file`, and the copies of its session.
fn read(file: &Path) -> io::Result<(Deletion, Vec<StoredSession>)> {
    parsed(&fs::read(file)?)
}

fn parsed(bytes: &[u8]) -> io::Result<(Deletion, Vec<StoredSession>)> {
    #[derive(Deserialize)]
    struct Head {
        version: u32,
    }
    let (line, copies) = unzipped(bytes)?;
    let head: Head = serde_json::from_slice(line)?;
    if head.version > VERSION {
        return Err(io::Error::other("a newer plotkeeper wrote it"));
    }
    let deletion: Deletion = serde_json::from_slice(line)?;
    if deletion.ids.is_empty() {
        return Err(io::Error::other("it names no session"));
    }
    Ok((deletion, serde_json::from_slice(&copies)?))
}

/// Finishes each unfinished deletion that `which` picks, as far as it goes, and keeps those that are not done.
fn finish_all(app: &App, files: &mut SessionFiles, which: impl Fn(&Unfinished) -> bool) {
    let mut deletions = std::mem::take(&mut files.deletions);
    deletions.retain_mut(|deletion| {
        if which(deletion) {
            finish(app, files, deletion)
                .iter()
                .for_each(|e| log_failed(e));
        }
        !deletion.left.is_empty()
    });
    files.deletions = deletions;
}

fn log_failed(failed: &str) {
    log::error!(target: SAVE_TARGET, "finish the deletion of a session: {failed}");
}

/// Does what is left of `deletion` up to the saved states, a step at a time. One that fails is tried again later, and nothing after
/// it is done before. Returns what failed; `deletion.left` is what is still there, and nothing when it is finished and its file is
/// gone.
fn finish(app: &App, files: &mut SessionFiles, deletion: &mut Unfinished) -> Vec<String> {
    let erasure = deletion.erasure();
    let waited = deletion.waits_for_states();
    let Some(said) = &mut deletion.deletion else {
        return Vec::new();
    };
    app.core().erase(&erasure);
    files.forget(&erasure);
    let mut failed = Vec::new();
    while failed.is_empty() {
        let next = match said.step {
            Step::Moved => {
                failed.extend(say(app, &erasure).err());
                Step::Logged
            }
            Step::Logged => {
                failed = forget(app, said);
                Step::Stores
            }
            Step::Stores => {
                failed = erase_data(app, files, &erasure);
                Step::Files
            }
            Step::Files | Step::Data => break,
        };
        if failed.is_empty()
            && let Err(e) = advance(&deletion.file, said, next)
        {
            failed.push(of_file(app, &deletion.file, e));
        }
    }
    if said.step == Step::Data {
        return leave_refs(app, deletion);
    }
    if !failed.is_empty() {
        deletion.left.clone_from(&failed);
    } else if !waited || deletion.left.is_empty() {
        // One that waited already says why, when this run tried.
        deletion.left = vec![IN_THE_STATES.into()];
    }
    failed
}

/// What is left of a deletion until the saved states are cut, in the page's words.
const IN_THE_STATES: &str = "its data in plotkeeper's saved state";

/// Cuts the sessions of the deletions that `which` picks, and whose other files are done with, out of the saved states, and deletes the
/// temporary files a crash left of them. That takes seconds for a state of 100 MB, so its caller holds no lock and is not the
/// read loop. Returns what failed.
fn cut_states(app: &App, which: impl Fn(&Unfinished) -> bool) -> Vec<String> {
    let saved = app.saved_state.lock().unwrap();
    let files = app.session_files();
    let waiting: Vec<(u64, Deletion)> = (files.deletions.iter())
        .filter(|deletion| which(deletion) && deletion.waits_for_states())
        .filter_map(|deletion| Some((deletion.at, deletion.deletion.clone()?)))
        .collect();
    drop(files);
    let failed = waiting
        .iter()
        .flat_map(|(at, said)| cut_states_of(app, *at, said))
        .collect();
    drop(saved);
    failed
}

/// [`cut_states`] for the deletion at `at`, whose file says `said`.
fn cut_states_of(app: &App, at: u64, said: &Deletion) -> Vec<String> {
    let data = data(app);
    let mut failed = Vec::new();
    match listed(&data) {
        Err(e) => failed.push(format!("the data folder: {e}")),
        Ok(entries) => {
            for (name, path) in entries.iter().filter(|(name, _)| is_state(name)) {
                let cut = cut_state(path, &said.erasure());
                failed.extend(cut.err().map(|e| format!("{name}: {e}")));
            }
        }
    }
    let temporary = temporary_naming(&data, &said.all_ids());
    let mut files = app.session_files();
    let swept = temporary.and_then(|temporary| sweep(app, &data, &temporary));
    failed.extend(swept.err().map(|e| format!("a temporary file: {e}")));
    let this = |deletion: &Unfinished| deletion.is(&said.ids[0], at);
    let Some(index) = files.deletions.iter().position(this) else {
        return failed;
    };
    let deletion = &mut files.deletions[index];
    if failed.is_empty()
        && let Some(said) = &mut deletion.deletion
        && let Err(e) = advance(&deletion.file, said, Step::Data)
    {
        failed.push(of_file(app, &deletion.file, e));
    }
    if !failed.is_empty() {
        deletion.left.clone_from(&failed);
        return failed;
    }
    let failed = leave_refs(app, deletion);
    if deletion.left.is_empty() {
        files.deletions.remove(index);
    }
    failed
}

/// Has the file of `deletion`, which came to [`Step::Data`], say which git refs are left, and deletes it when none is. Returns what
/// failed; `deletion.left` is that and the refs, and nothing when it is finished and its file is gone.
fn leave_refs(app: &App, deletion: &mut Unfinished) -> Vec<String> {
    let Some(said) = &mut deletion.deletion else {
        return Vec::new();
    };
    let shrunk = shrink(&deletion.file, said).err();
    let mut failed: Vec<String> = (shrunk.into_iter())
        .map(|e| of_file(app, &deletion.file, e))
        .collect();
    deletion.left.clone_from(&failed);
    deletion.left.extend(refs_left(said, &BTreeMap::new()));
    if deletion.left.is_empty()
        && let Err(e) = remove(&deletion.file)
    {
        failed.push(of_file(app, &deletion.file, e));
        deletion.left.clone_from(&failed);
    }
    failed
}

/// Has the file of `deletion` say which git refs are left, by the turns of the copies, and drops the copies: nothing else of the
/// session stays in it. A worktree that no turn has a tree of has no ref.
fn shrink(file: &Path, deletion: &mut Deletion) -> io::Result<()> {
    let (_, copies) = read(file)?;
    let mut next = Deletion {
        repos: Vec::new(),
        ..deletion.clone()
    };
    for Repo { repo, refs } in &deletion.repos {
        for of in refs.clone() {
            next.add_ref(repo, of);
        }
        for copy in &copies {
            for (_, of) in turn_refs(copy.session()).filter(|(root, _)| root == repo) {
                next.add_ref(repo, of);
            }
        }
    }
    if copies.is_empty() && next == *deletion {
        return Ok(());
    }
    keep(file, &next, &[])?;
    *deletion = next;
    Ok(())
}

/// The git refs that are left of `deletion`, one line a repository, in the page's words, with what `why` says of it.
fn refs_left(deletion: &Deletion, why: &BTreeMap<String, String>) -> Vec<String> {
    let repos: BTreeSet<&String> = deletion.repos.iter().map(|repo| &repo.repo).collect();
    let line = |repo: &String| {
        let why = why.get(repo).map(|why| format!(": {why}"));
        format!(
            "the git refs of its turns in {repo}{}",
            why.unwrap_or_default()
        )
    };
    repos.into_iter().map(line).collect()
}

/// Deletes the git refs of the deletions that `which` picks and that wait for nothing else. It runs git, so its caller holds no
/// lock and is not the read loop.
fn delete_refs(app: &App, which: impl Fn(&Unfinished) -> bool) {
    if !app.refs.all_read.load(Ordering::Acquire) {
        return;
    }
    let one_at_a_time = app.refs.one_at_a_time.lock().unwrap();
    let files = app.session_files();
    let waiting: Vec<(u64, Deletion)> = (files.deletions.iter())
        .filter(|deletion| which(deletion))
        .filter_map(|deletion| Some((deletion.at, deletion.deletion.clone()?)))
        .filter(|(_, said)| said.waits_for_refs())
        .collect();
    drop(files);
    for (at, said) in waiting {
        delete_refs_of(app, at, said);
    }
    drop(one_at_a_time);
}

/// [`delete_refs`] of the deletion at `at`, whose file says `said`.
fn delete_refs_of(app: &App, at: u64, said: Deletion) {
    let own = said.ids[0].clone();
    // The core passed over the session before this, so no turn of it makes one from here on.
    anchors_made(&own);
    let mut next = Deletion {
        repos: Vec::new(),
        project: String::new(),
        ..said.clone()
    };
    /// A repository that answers.
    struct Found {
        repository: TurnRefs,
        refs: BTreeSet<TurnRef>,
        /// Its worktrees that the turns ran in.
        paths: BTreeSet<String>,
    }
    // By each one's identity.
    let mut there: BTreeMap<PathBuf, Found> = BTreeMap::new();
    let mut away = BTreeSet::new();
    let mut why = BTreeMap::new();
    for repo in &said.repos {
        let refs: BTreeSet<TurnRef> = repo.refs.clone().into_iter().collect();
        let path = match place(&repo.repo, &refs, &said.project) {
            Place::There(path, found) => {
                let id = found.repository().to_owned();
                let found = there.entry(id).or_insert_with(|| Found {
                    repository: found,
                    refs: BTreeSet::new(),
                    paths: BTreeSet::new(),
                });
                found.refs.extend(refs.clone());
                found.paths.insert(path.clone());
                path
            }
            Place::Away {
                path,
                said: reason,
                by_project,
            } => {
                away.insert(path.clone());
                why.extend(reason.map(|reason| (path.clone(), reason)));
                if by_project {
                    next.project.clone_from(&said.project);
                }
                path
            }
        };
        for of in refs {
            next.add_ref(&path, of);
        }
    }
    // Where they are is written before they go: once they are gone, nothing else may tell that the repository was the one.
    if next != said && !say_left(app, at, &next, &why) {
        return;
    }
    for found in there.into_values() {
        if let Err(reason) = (found.repository).delete(&found.refs, || recorded(app, &own)) {
            away.extend(found.paths.iter().cloned());
            let said = |path| (path, reason.clone());
            why.extend(found.paths.into_iter().map(said));
        }
    }
    next.repos.retain(|repo| away.contains(&repo.repo));
    say_left(app, at, &next, &why);
}

/// Where a repository was looked for.
enum Place {
    /// It answers, at this checkout.
    There(String, TurnRefs),
    /// It doesn't, or nothing says that the one that answers is it.
    Away {
        /// Its main checkout when that is known, else the worktree.
        path: String,
        said: Option<String>,
        /// Whether it may still be found from the session's project, which can't be reached either.
        by_project: bool,
    },
}

/// Finds the repository that has the refs `refs` of turns in the worktree `root`: from the worktree when it is there, else from its
/// main checkout when its path tells that one ([`project_of`]). Any other worktree that is gone may have been of the session's
/// `project`: it was when that has one of the refs. When it has none, the worktree may as well have been a repository of its own
/// that is away, so the refs count as left.
fn place(root: &str, refs: &BTreeSet<TurnRef>, project: &str) -> Place {
    let look = |path: &str| TurnRefs::at(Path::new(path));
    let away = |path: &str, said, by_project| Place::Away {
        path: path.to_owned(),
        said,
        by_project,
    };
    let own = look(root);
    let main = project_of(root);
    if main != root {
        // A repository of its own can stand in a worktree's place.
        return match (own, look(main)) {
            // One that can't say whether it has them is asked again by the delete, which then says why.
            (Ok(Some(own)), main)
                if !matches!(main, Ok(Some(_))) || own.has_any(refs).unwrap_or(true) =>
            {
                Place::There(root.to_owned(), own)
            }
            (_, Ok(Some(found))) => Place::There(main.to_owned(), found),
            (_, found) => away(main, found.err(), false),
        };
    }
    let said = match own {
        Ok(Some(own)) => return Place::There(root.to_owned(), own),
        own => own.err(),
    };
    if project == root || project.is_empty() {
        return away(root, said, false);
    }
    match look(project) {
        Ok(Some(found)) => match found.has_any(refs) {
            Ok(true) => Place::There(project.to_owned(), found),
            Ok(false) => away(root, said, false),
            Err(e) => away(root, Some(e), true),
        },
        Ok(None) => away(root, said, !is_there(project.into()).unwrap_or(false)),
        Err(e) => away(root, Some(e), true),
    }
}

/// The refs of the turns that the session `own` has now: its agent resumed it.
fn recorded(app: &App, own: &str) -> Result<BTreeSet<TurnRef>, String> {
    let mut files = app.session_files();
    let stored = files.copy(own).transpose()?;
    let core = app.core();
    let sessions = (core.session(own).into_iter()).chain(stored.iter().map(StoredSession::session));
    let refs = sessions.flat_map(turn_refs).map(|(_, of)| of).collect();
    drop(core);
    drop(files);
    Ok(refs)
}

/// Has the file of the deletion at `at` say `next`, or go when no ref is left. Returns whether it does: not when it was forgotten
/// meanwhile, and then no file is made.
fn say_left(app: &App, at: u64, next: &Deletion, why: &BTreeMap<String, String>) -> bool {
    let mut files = app.session_files();
    let this = |deletion: &Unfinished| deletion.is(&next.ids[0], at);
    let Some(index) = files.deletions.iter().position(this) else {
        return false;
    };
    let deletion = &mut files.deletions[index];
    let done = next.repos.is_empty();
    let written = if done {
        there(remove(&deletion.file)).map(drop)
    } else if deletion.deletion.as_ref() == Some(next) {
        Ok(())
    } else {
        keep(&deletion.file, next, &[])
    };
    deletion.left = refs_left(next, why);
    match written {
        Ok(()) if done => drop(files.deletions.remove(index)),
        Ok(()) => deletion.deletion = Some(next.clone()),
        Err(e) => {
            let failed = of_file(app, &deletion.file, e);
            log_failed(&failed);
            deletion.left.push(failed);
            return false;
        }
    }
    drop(files);
    true
}

/// Says in the file of `deletion` that it came to `step`, and only then holds it as done: a later run must not forget the
/// entries of a session that came back meanwhile.
fn advance(file: &Path, deletion: &mut Deletion, step: Step) -> io::Result<()> {
    let bytes = fs::read(file)?;
    let end = bytes.iter().position(|b| *b == b'\n');
    let copies = &bytes[end.ok_or(ErrorKind::UnexpectedEof)?..];
    let next = Deletion {
        step,
        ..deletion.clone()
    };
    let mut new = serde_json::to_vec(&next)?;
    new.extend(copies);
    write_checked(file, &new, |read| read == new)?;
    file.parent().map_or(Ok(()), sync_folder)?;
    *deletion = next;
    Ok(())
}

/// Deletes `file` for good.
fn remove(file: &Path) -> io::Result<()> {
    fs::remove_file(file)?;
    file.parent().map_or(Ok(()), sync_folder)
}

/// Writes the deletion's line to the event log, and syncs it.
fn say(app: &App, erasure: &Erasure) -> Result<(), String> {
    write_to(&app.log, &[erasure.line()])
        .and_then(|log| log.sync())
        .map_err(|e| format!("the event log: {e}"))
}

/// Has the stores and the writer forget the session and its subagents.
fn forget(app: &App, deletion: &Deletion) -> Vec<String> {
    let ids = deletion.all_ids();
    let mut failed = Vec::new();
    let cards = app.cards().forget(&ids, &deletion.agent_elsewhere);
    if let Err(e) = cards {
        failed.push(format!("what was written of it: {e}"));
    }
    let notes = app.notes().forget(&ids);
    if let Err(e) = notes {
        failed.push(format!("its risk notes: {e}"));
    }
    if failed.is_empty() {
        app.writing.forget(&ids);
        let synced = sync_folders(&data(app), &["."]);
        failed.extend(synced.err().map(|e| format!("the data folder: {e}")));
    }
    failed
}

/// Erases the session from every file but the log, the stores, `deleting/` and the saved states, each by when what it holds is
/// from. Returns what failed; each place is tried whatever became of the others.
fn erase_data(app: &App, files: &mut SessionFiles, erasure: &Erasure) -> Vec<String> {
    let Erasure { ids, at } = erasure;
    let data = &data(app);
    let mut failed = files.erase(erasure);
    let mut fail = |what: &str, done: io::Result<()>| {
        failed.extend(done.err().map(|e| format!("{what}: {e}")));
    };
    fail("watching.json", unwatch(app, data, erasure));
    for name in ["offers.jsonl", "turn-files.jsonl"] {
        fail(name, cut_lines(&data.join(name), erasure));
    }
    for id in ids
        .iter()
        .filter(|id| studio_hook::answer::is_file_safe(id))
    {
        let name = format!("usage/{id}.json");
        let usage = data.join(&name);
        let erased = match studio_hook::written_until(&usage, *at) {
            Ok(true) => fs::remove_file(&usage),
            Ok(false) => Ok(()),
            Err(e) => Err(e),
        };
        fail(&name, there(erased).map(drop));
        fail(
            "the hook's records",
            studio_hook::erase_session(data, id, *at),
        );
    }
    let mut folders = vec![
        ".".into(),
        "sessions".into(),
        "usage".into(),
        "turns".into(),
    ];
    for kept in ["asks", "blocked", "passes"] {
        folders.push(kept.into());
        let safe = ids
            .iter()
            .filter(|id| studio_hook::answer::is_file_safe(id));
        folders.extend(safe.map(|id| format!("{kept}/{id}")));
    }
    fail("the data folder", sync_folders(data, &folders));
    failed
}

/// Makes what was renamed into `folders` of the data folder `data`, or deleted there, last through a power cut. A step is done only
/// then: no later try does it again.
fn sync_folders(data: &Path, folders: &[impl AsRef<Path>]) -> io::Result<()> {
    for folder in folders {
        there(sync_folder(&data.join(folder)))?;
    }
    Ok(())
}

/// Stops the watching of the session, and deletes the file that says so to the hook. A session that came back stays watched.
fn unwatch(app: &App, data: &Path, erasure: &Erasure) -> io::Result<()> {
    #[derive(Deserialize)]
    struct Said {
        session_id: Option<String>,
        heartbeat_ms: u64,
    }
    let core = app.core();
    let resumed = erasure.ids.iter().any(|id| core.session(id).is_some());
    drop(core);
    let mut watching = app.watching();
    let forgot = !resumed && watching.forget(&erasure.ids);
    let file = studio_hook::answer::watching_file(data);
    let Some(text) = there(fs::read(&file))? else {
        return Ok(());
    };
    let of_it = serde_json::from_slice::<Said>(&text).is_ok_and(|said| {
        let old = forgot || said.heartbeat_ms <= erasure.at;
        old && said.session_id.is_some_and(|id| erasure.ids.contains(&id))
    });
    if of_it {
        there(fs::remove_file(&file))?;
    }
    drop(watching);
    Ok(())
}

/// Whether `name` is that of the saved state, or of one that a start could not take and set aside.
fn is_state(name: &str) -> bool {
    name == "studio-state.json"
        || name.starts_with("studio-state.format-") && name.ends_with(".json")
}

/// Cuts the session of `erasure` out of the saved state `path`. One that names none of its ids is not parsed, which is most of the
/// time. One that does not read as a state stays whole, and `erase_facts` names it.
fn cut_state(path: &Path, erasure: &Erasure) -> io::Result<()> {
    let Some(bytes) = there(fs::read(path))? else {
        return Ok(());
    };
    if !names(&bytes, &erasure.ids) {
        return Ok(());
    }
    let Ok(state) = str::from_utf8(&bytes) else {
        return Ok(());
    };
    let Ok(Some(without)) = state_without(state, erasure) else {
        return Ok(());
    };
    write_checked(path, without.as_bytes(), |read| {
        str::from_utf8(read).is_ok_and(|read| is_state_without(read, state, erasure))
    })
}

/// Cuts the session's lines of up to its deletion out of `path`, a file of one JSON object a line. One that does not parse and
/// names the session, as a crash cuts one short, goes too.
fn cut_lines(path: &Path, erasure: &Erasure) -> io::Result<()> {
    #[derive(Deserialize)]
    struct Line {
        #[serde(alias = "session")]
        session_id: String,
        at: u64,
    }
    let Some(before) = there(fs::read(path))? else {
        return Ok(());
    };
    let stays = |line: &&[u8]| match serde_json::from_slice::<Line>(line) {
        Ok(line) => !erasure.ids.contains(&line.session_id) || line.at > erasure.at,
        Err(_) => !names(line, &erasure.ids),
    };
    let lines = before.split_inclusive(|b| *b == b'\n').filter(stays);
    let after = lines.collect::<Vec<_>>().concat();
    if after.len() == before.len() {
        return Ok(());
    }
    write_checked(path, &after, |read| read == after)
}

/// The temporary files in the data folder `data` and in `sessions/` that name one of `ids`: a crash left them, or they are being
/// written.
fn temporary_naming(data: &Path, ids: &BTreeSet<String>) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for folder in [data.to_path_buf(), data.join("sessions")] {
        for (name, path) in there(listed(&folder))?.unwrap_or_default() {
            let temporary =
                name.starts_with(".tmp") || name.starts_with('.') && name.ends_with(".tmp");
            if temporary && there(fs::read(&path))?.is_some_and(|text| names(&text, ids)) {
                found.push(path);
            }
        }
    }
    Ok(found)
}

/// Deletes those of `temporary` that are still there. The caller holds the session files' lock and the saved state's, and with the
/// others that write such a file held too none is being written: each is a crash's.
fn sweep(app: &App, data: &Path, temporary: &[PathBuf]) -> io::Result<()> {
    let cards = app.cards();
    let notes = app.notes();
    let watching = app.watching();
    for path in temporary {
        there(fs::remove_file(path))?;
    }
    drop((cards, notes, watching));
    // The saved states were cut there too.
    sync_folders(data, &[".", "sessions"])
}

/// The data folder, which holds the event log.
fn data(app: &App) -> PathBuf {
    app.log.parent().unwrap_or(Path::new("")).to_owned()
}

/// `path` as the page names it: within the data folder `data`.
fn shown(data: &Path, path: &Path) -> String {
    path.strip_prefix(data)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// What failed with the file `file` of the data folder, in the page's words.
fn of_file(app: &App, file: &Path, e: io::Error) -> String {
    format!("{}: {e}", shown(&data(app), file))
}

/// The files in `folder`, by name, in order.
fn listed(folder: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            files.push((entry.file_name().to_string_lossy().into(), entry.path()));
        }
    }
    files.sort();
    Ok(files)
}

/// What `done` gave, or `None` when its file is not there.
fn there<T>(done: io::Result<T>) -> io::Result<Option<T>> {
    match done {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        done => done.map(Some),
    }
}

/// Gives `each` every line of the event log `log`, from `from` on.
fn each_line(log: &Path, from: Option<&Position>, mut each: impl FnMut(&str)) -> io::Result<()> {
    let files = studio_hook::day_files(log)?;
    let name = |file: &Path| file.file_name().map(|n| n.to_string_lossy().into_owned());
    let first = from.and_then(|at| {
        files
            .iter()
            .position(|f| name(f).as_ref() == Some(&at.file))
    });
    for (nth, file) in files.iter().enumerate().skip(first.unwrap_or(0)) {
        let mut file = File::open(file)?;
        if let Some(at) = from.filter(|_| first == Some(nth)) {
            file.seek(SeekFrom::Start(at.offset))?;
        }
        for line in BufReader::new(file).split(b'\n') {
            each(&String::from_utf8_lossy(&line?));
        }
    }
    Ok(())
}

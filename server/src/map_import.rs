//! The map the user's own agent writes becomes their Personal map (spec #1713, decision 5). An agent may not write inside `.git`, so
//! copying its prompt makes a folder at the main checkout's root that Git ignores from within ([`MapDrafts::import_start`]). Each turn's
//! end of the project's sessions, and each read of its map, looks at the file there ([`look`]) and takes it in once it passes the check.
//!
//! Another program writes the file meanwhile, so it is taken in three steps. It is left alone while a session that works on it is in a
//! turn, and until it has [stood](STANDS) unchanged. It is then renamed to a name inside `.git` that no agent knows, and read again: a
//! text that was not the one checked goes back. What an agent writes after that is a new file in the folder, which stays for the next
//! look. A stop at any step leaves that file or the renamed one, and the next look goes on from it.
use crate::{
    App, map,
    map_draft::{Disk, MapDrafts},
    map_drift, map_edits, personal_map,
};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use studio_core::State;
use tempfile::TempPath;

/// The folder at the main checkout's root, and the map in it, as a prompt names them.
const FOLDER: &str = ".plotkeeper";
pub(crate) const FILE: &str = ".plotkeeper/system-map.json";
/// What its `.gitignore` says: Git names nothing in there, this file included, whatever the root's `.gitignore` takes back in.
const IGNORE: &str = "*\n";

/// How long a file must have been left as it is: a program that writes it in pieces can stop where it reads as a map.
const STANDS: Duration = Duration::from_secs(2);

/// What the page says of a map on its way in (`MapState::import`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Import {
    pub state: ImportState,
    /// Why the map was not taken in, one line each; empty while it waits.
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportState {
    /// The agent has not written its map, or not to its end.
    Waiting,
    /// It has, and the map does not pass the check, or could not be saved.
    Problems,
}

/// What one look at the agent's file came to.
enum Looked {
    Nothing,
    Waiting,
    /// It may be taken in once it has [stood](STANDS).
    TooEarly,
    Problems(Vec<String>),
    /// It is the Personal map now, and the page was told.
    Taken,
}

/// One at a time: a start, or a look at what an agent wrote. Taken before a Map draft's lock.
static IMPORTING: Mutex<()> = Mutex::new(());

/// Why the folder is left alone.
enum Foreign {
    /// It is not plotkeeper's.
    NotOurs(String),
    /// Another file is in it.
    Extra(String),
    /// Git tracks what is in it.
    Tracked(String),
}

impl Foreign {
    fn why(self) -> String {
        match self {
            Foreign::NotOurs(why) | Foreign::Extra(why) | Foreign::Tracked(why) => why,
        }
    }
}

/// Where a map on its way in is.
struct At<'a> {
    root: &'a Path,
    folder: PathBuf,
    ignore: PathBuf,
    /// The file the agent writes.
    map: PathBuf,
    /// Where that file is while it is taken in, beside the Personal map.
    claimed: PathBuf,
}

impl<'a> At<'a> {
    fn of(root: &'a Path) -> Result<Self, String> {
        let folder = root.join(FOLDER);
        Ok(At {
            root,
            claimed: personal_map::place(root)?.with_file_name("agents-map.json"),
            ignore: folder.join(".gitignore"),
            map: folder.join(system_map::MAP_FILE),
            folder,
        })
    }

    /// Whether the folder is there; else why it is not one to write in or to take from.
    fn look(&self) -> Result<bool, Foreign> {
        let shown = self.folder.display();
        let not_ours = |why: String| Err(Foreign::NotOurs(why));
        let unread = |e: io::Error| Foreign::NotOurs(format!("{shown} cannot be read: {e}"));
        let found = match fs::symlink_metadata(&self.folder) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            found => found.map_err(unread)?,
        };
        if found.is_symlink() {
            return not_ours(format!(
                "{shown} is a symbolic link: plotkeeper makes a folder of its own there, so remove the link first"
            ));
        }
        if !found.is_dir() {
            return not_ours(format!(
                "{shown} is a file: plotkeeper makes a folder of its own there, so move the file first"
            ));
        }
        let tracked = map::git(self.root, &["ls-files", "--", FOLDER]).map_err(Foreign::NotOurs)?;
        if !tracked.is_empty() {
            return Err(Foreign::Tracked(format!(
                "Git tracks files in {shown}: plotkeeper takes an agent's map only from a folder that Git does not track, so run `git rm -r -q -f --cached {FOLDER}` in {}",
                self.root.display()
            )));
        }
        for entry in fs::read_dir(&self.folder).map_err(unread)? {
            let entry = entry.map_err(unread)?;
            let path = entry.path();
            let ours = path == self.ignore || path == self.map;
            if !ours || !entry.file_type().map_err(unread)?.is_file() {
                return Err(Foreign::Extra(format!(
                    "{} is in the way: plotkeeper uses {shown} for an agent's map alone, so move it out first",
                    path.display()
                )));
            }
        }
        match fs::read_to_string(&self.ignore) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
            // Empty: a start that stopped before it wrote it.
            Ok(text) if text.trim().is_empty() || text.trim() == IGNORE.trim() => Ok(true),
            Ok(_) => not_ours(format!(
                "{} is not the one plotkeeper writes, so the folder is left alone: move it out first",
                self.ignore.display()
            )),
            Err(e) => Err(unread(e)),
        }
    }

    /// Makes the folder, and hides what is in it from Git.
    fn hide(&self) -> Result<(), String> {
        let made = match fs::create_dir(&self.folder) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            made => made,
        };
        let hidden = || fs::read(&self.ignore).is_ok_and(|text| text == IGNORE.as_bytes());
        made.and_then(|()| {
            if hidden() {
                return Ok(());
            }
            fs::write(&self.ignore, IGNORE)
        })
        .map_err(|e| format!("{} could not be written: {e}", self.ignore.display()))
    }

    /// The text of the agent's file; none when there is none, or not one text yet.
    fn text(&self) -> Option<String> {
        fs::read_to_string(&self.map).ok()
    }

    /// Takes the agent's file, whose text was `text`, out of its reach: whether it still had that text. Another one goes back.
    fn claim(&self, text: &str) -> Result<bool, String> {
        match fs::rename(&self.map, &self.claimed) {
            // Windows moves no file that another program has open: it may be writing it.
            Err(_) if cfg!(windows) => return Ok(false),
            moved => {
                moved.map_err(|e| format!("{} could not be moved: {e}", self.map.display()))?;
            }
        }
        let same = fs::read(&self.claimed).map_err(|e| e.to_string())? == text.as_bytes();
        if !same {
            self.put_back()?;
        }
        Ok(same)
    }

    /// The claimed file goes back to where the agent wrote it, unless a newer one is there.
    fn put_back(&self) -> Result<(), String> {
        self.hide()?;
        let claimed = TempPath::try_from_path(&self.claimed).map_err(|e| e.to_string())?;
        place(claimed, &self.map)
    }

    /// Whether the file was written less than [`STANDS`] ago. A date in the future says nothing.
    fn is_fresh(&self) -> bool {
        let written = fs::metadata(&self.map).and_then(|found| found.modified());
        written.is_ok_and(|at| at.elapsed().is_ok_and(|since| since < STANDS))
    }

    /// Removes the folder, unless an agent wrote in it again.
    fn clear(&self) {
        if !matches!(self.look(), Ok(true)) || self.map.exists() {
            return;
        }
        let gone = fs::remove_file(&self.ignore).and_then(|()| fs::remove_dir(&self.folder));
        if let Err(e) = gone {
            log::warn!("map: {} was not removed: {e}", self.folder.display());
            // Written to in between, or held open.
            self.hide().ok();
        }
    }
}

/// `from` becomes the file `to`, never over one that is there: then the newer one stays, and `from` goes.
fn place(from: TempPath, to: &Path) -> Result<(), String> {
    match from.persist_noclobber(to) {
        Err(e) if e.error.kind() != io::ErrorKind::AlreadyExists => {
            let why = format!("{} could not be written: {}", to.display(), e.error);
            // It may be the only copy.
            e.path.keep().ok();
            Err(why)
        }
        _ => Ok(()),
    }
}

/// What the page and the agent are told of a text that would replace the Personal map in `mine`, which changed since the agent's copy.
fn outdated(mine: &Path) -> String {
    format!(
        "Your map changed in plotkeeper after your agent last had it, so this file would lose those changes: read the map as it is now in {}, and bring what changed there into this file",
        mine.display()
    )
}

/// What they are told of an update of a Personal map that is not in its place any more: it was shared, or Start over removed it.
fn moot(at: &At<'_>) -> String {
    format!(
        "The map this file updates is not your Personal map any more, so plotkeeper does not take it in: delete {} to end the wait",
        at.map.display()
    )
}

/// Whether `text` is the copy put out for an update, which no agent has changed.
fn is_copy(main: &str, text: &str) -> bool {
    personal_map::copied(main) == Some(personal_map::text_id(text.as_bytes()))
}

impl MapDrafts {
    /// `map_import_start`: makes the folder the prompt names in the main checkout of `project`, for its agent's map; for an `update`
    /// with a copy of the Personal map in it. What an agent wrote there stays as it is.
    pub fn import_start(&self, project: &str, update: bool) -> Result<(), String> {
        let main = studio_workbench::main_checkout(Path::new(project))?;
        let root = Path::new(&main);
        let at = At::of(root)?;
        {
            let _one = IMPORTING.lock().unwrap_or_else(PoisonError::into_inner);
            at.look().map_err(Foreign::why)?;
            if update {
                self.copy_out(&main, &at)?;
            } else {
                self.start_new(&main, &at)?;
            }
        }
        self.tell(&main);
        Ok(())
    }

    /// Makes the agent's folder for a new map. An update still in it stays one, and an untouched copy goes.
    fn start_new(&self, main: &str, at: &At<'_>) -> Result<(), String> {
        let _checkout = map_edits::lock();
        at.hide()?;
        if at.claimed.exists() {
            at.put_back()?;
        }
        if at.map.exists() {
            let moot = personal_map::held(at.root).is_none() && personal_map::is_updating(main);
            let Some(text) = at.text().filter(|_| moot) else {
                return Ok(());
            };
            if !is_copy(main, &text) {
                return personal_map::keep_refused(main, text.as_bytes());
            }
            if !at.claim(&text)? {
                return Ok(());
            }
            fs::remove_file(&at.claimed).map_err(|e| e.to_string())?;
        }
        personal_map::keep_copied(main, None)
    }

    /// Puts a copy of `main`'s Personal map in the agent's folder, unless a map is there that an agent wrote.
    fn copy_out(&self, main: &str, at: &At<'_>) -> Result<(), String> {
        let _checkout = map_edits::lock();
        let mine = personal_map::held(at.root).ok_or("There is no Personal map to update")?;
        let map = fs::read(&mine).map_err(|e| format!("{} cannot be read: {e}", mine.display()))?;
        at.hide()?;
        if at.claimed.exists() {
            at.put_back()?;
        }
        if at.map.exists() {
            let untouched = at.text().filter(|text| is_copy(main, text));
            let Some(old) = untouched.filter(|text| text.as_bytes() != map) else {
                return Ok(());
            };
            if !at.claim(&old)? {
                return Ok(());
            }
            fs::remove_file(&at.claimed).map_err(|e| e.to_string())?;
        }
        // Before the copy, so it is never taken for an agent's own text.
        personal_map::keep_copied(main, Some(&map))?;
        let folder = mine.parent().unwrap_or(at.root);
        let copied = tempfile::NamedTempFile::new_in(folder)
            .and_then(|mut file| io::Write::write_all(&mut file, &map).map(|()| file))
            .map_err(|e| format!("{} could not be written: {e}", at.map.display()))?;
        place(copied.into_temp_path(), &at.map)
    }

    /// Looks at the map an agent wrote for the main checkout `main`, and takes it in when it passes the check. `working`: whether a session
    /// that works on it is in a turn.
    fn import(&self, main: &str, working: impl FnOnce() -> bool) -> Looked {
        let root = Path::new(main);
        let Ok(at) = At::of(root) else {
            return Looked::Nothing;
        };
        let there = |path: &Path| fs::symlink_metadata(path).is_ok();
        // Nearly every look ends here, and asks nothing of git.
        if !there(&at.folder) && !there(&at.claimed) {
            return Looked::Nothing;
        }
        let _one = IMPORTING.lock().unwrap_or_else(PoisonError::into_inner);
        self.import_at(main, &at, working).unwrap_or_else(|why| {
            log::warn!("map: the map an agent wrote for {main} was not taken in: {why}");
            Looked::Problems(vec![why])
        })
    }

    fn import_at(
        &self,
        main: &str,
        at: &At<'_>,
        working: impl FnOnce() -> bool,
    ) -> Result<Looked, String> {
        let there = match at.look() {
            Ok(there) => there,
            Err(Foreign::Extra(why) | Foreign::Tracked(why)) if at.map.is_file() => {
                return Ok(Looked::Problems(vec![why]));
            }
            Err(_) => return Ok(Looked::Nothing),
        };
        if at.claimed.exists() {
            // plotkeeper stopped while it took this one in.
            at.put_back()?;
        } else if !there {
            return Ok(Looked::Nothing);
        }
        let is_gone = personal_map::held(at.root).is_none();
        if !at.map.exists() && is_gone && personal_map::is_updating(main) {
            // The user deleted the file, as `moot` says.
            at.clear();
            return Ok(Looked::Nothing);
        }
        let Some(text) = at.text() else {
            let started = at.map.exists() || at.ignore.exists();
            return Ok(if started {
                Looked::Waiting
            } else {
                Looked::Nothing
            });
        };
        // An agent that made the folder again hid nothing in it.
        at.hide()?;
        if is_gone && personal_map::is_moot(main, text.as_bytes()) {
            return Ok(Looked::Problems(vec![moot(at)]));
        }
        if is_copy(main, &text) {
            return Ok(Looked::Waiting);
        }
        let half = serde_json::from_str::<serde::de::IgnoredAny>(&text).is_err_and(|e| e.is_eof());
        if half || working() {
            return Ok(Looked::Waiting);
        }
        // What `plotkeeper map check` says with this file as its `--map`.
        let problems = system_map::check_map_text(at.root, &text).problems;
        if !problems.is_empty() {
            return Ok(Looked::Problems(problems));
        }
        if self.has_draft(main) {
            return Ok(Looked::Waiting);
        }
        if at.is_fresh() {
            return Ok(Looked::TooEarly);
        }
        // An earlier version's map is the one this replaces, also when no page has opened the project yet. One that cannot move stays.
        if let Err(why) = personal_map::move_in(at.root, &Disk) {
            log::warn!("map: the map of {main} was not moved into its .git folder: {why}");
        }
        let place = personal_map::make_place(at.root)?;
        if fs::read(&place).is_ok_and(|mine| personal_map::is_refused(main, &mine, text.as_bytes()))
        {
            return Ok(Looked::Problems(vec![outdated(&place)]));
        }
        if !at.claim(&text)? {
            return Ok(Looked::TooEarly);
        }
        if let Err(why) = self.take_claimed(main, at, &text) {
            at.put_back()?;
            return if self.has_draft(main) {
                Ok(Looked::Waiting)
            } else {
                Err(why)
            };
        }
        at.clear();
        self.tell(main);
        Ok(Looked::Taken)
    }

    /// The claimed map, whose text is `text`, becomes the Personal map. The claimed file goes last, so while it is there this is not done.
    fn take_claimed(&self, main: &str, at: &At<'_>, text: &str) -> Result<(), String> {
        let mine = personal_map::held(at.root).and_then(|mine| fs::read(mine).ok());
        let copy = at.claimed.with_file_name("agents-map.copy.json");
        if mine.as_deref() == Some(text.as_bytes()) {
            // plotkeeper stopped once it had saved this one, and the backup has the map before it.
            map_drift::start_new(main, text)?;
            fs::remove_file(&copy).ok();
        } else {
            let taken = fs::copy(&at.claimed, &copy)
                .map_err(|e| format!("{} could not be written: {e}", copy.display()))
                .and_then(|_| {
                    self.take_in(main, &copy, |mine, text| {
                        // Under the checkout's lock, so no edit comes between this and the map's way in.
                        let text = text.as_bytes();
                        match mine {
                            None if personal_map::is_moot(main, text) => Err(moot(at)),
                            Some(mine)
                                if !personal_map::may_replace(main, mine.as_bytes(), text)? =>
                            {
                                Err(outdated(&personal_map::place(at.root)?))
                            }
                            _ => Ok(()),
                        }
                    })
                });
            if taken.is_err() {
                fs::remove_file(&copy).ok();
                return taken;
            }
        }
        {
            let _checkout = map_edits::lock();
            personal_map::replaced_by(main, text.as_bytes())?;
        }
        fs::remove_file(&at.claimed).map_err(|e| e.to_string())
    }
}

/// Looks at the map an agent wrote for the main checkout `main` and takes it in when it can be: what the page says of it.
pub(crate) fn look(app: &Arc<App>, main: &str) -> Option<Import> {
    let import = |state, problems| Some(Import { state, problems });
    match looked(app, main) {
        Looked::Nothing | Looked::Taken => None,
        Looked::Waiting | Looked::TooEarly => import(ImportState::Waiting, Vec::new()),
        Looked::Problems(problems) => import(ImportState::Problems, problems),
    }
}

/// [`look`] with no page asking, at a turn's end: whether the page was told.
pub(crate) fn turn_ended(app: &Arc<App>, main: &str) -> bool {
    match looked(app, main) {
        Looked::Taken => true,
        Looked::Problems(_) => {
            app.drafts.tell(main);
            true
        }
        _ => false,
    }
}

fn looked(app: &Arc<App>, main: &str) -> Looked {
    /// The projects a thread looks at again soon.
    static AGAIN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let again = || AGAIN.lock().unwrap_or_else(PoisonError::into_inner);
    let looked = app.drafts.import(main, || is_worked_on(app, main));
    if matches!(looked, Looked::TooEarly) && again().insert(main.into()) {
        let (app, main) = (app.clone(), main.to_string());
        std::thread::spawn(move || {
            std::thread::sleep(STANDS);
            again().remove(&main);
            turn_ended(&app, &main);
        });
    }
    looked
}

/// Whether a session of the main checkout `main` that named the agent's folder in its turn is still in that turn.
fn is_worked_on(app: &App, main: &str) -> bool {
    let names = |text: &Option<String>| text.as_ref().is_some_and(|text| text.contains(FOLDER));
    let folders: Vec<String> = (app.core().sessions().into_iter())
        .filter(|session| matches!(session.state, State::Running | State::NeedsYou))
        .filter(|session| {
            let turn = session.turns.len().saturating_sub(1);
            let mut calls = session.ledger.turn(turn);
            calls.any(|call| call.files().any(|file| file.contains(FOLDER)) || names(&call.command))
        })
        .map(|session| session.cwd.clone())
        .collect();
    let of_main = |folder: &String| {
        studio_workbench::main_checkout(Path::new(folder)).is_ok_and(|found| found == main)
    };
    folders.iter().any(of_main)
}

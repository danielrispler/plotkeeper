//! A Personal map lives inside the repository's shared Git folder (ADR 0006), where no commit, package or linter meets it and every
//! linked worktree sees it. The copy beside the draft in the data folder is for recovery only.
//!
//! A map saved by an earlier version is the root's `system-map.json`, which two lines in Git's common exclude file keep local, until
//! [`move_in`] moves it here.
use crate::map_draft::CheckoutIo;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// The two lines an earlier version kept a Personal map at the root out of Git's view with.
const ENTRY: &str =
    "# plotkeeper: Personal map (Track with Git removes these two lines)\n/system-map.json\n";

/// Where the map of the checkout at `root` is: the repository's Personal map when there is one, else [`team_file`].
pub fn file(root: &Path) -> PathBuf {
    held(root).unwrap_or_else(|| team_file(root))
}

/// The `system-map.json` a team commits, at the root of the checkout at `root`.
pub(crate) fn team_file(root: &Path) -> PathBuf {
    root.join(system_map::MAP_FILE)
}

/// The place of the Personal map of the repository that holds `folder`, whichever of its worktrees that is.
pub(crate) fn place(folder: &Path) -> Result<PathBuf, String> {
    let shared = studio_workbench::common_dir(folder)?;
    // The page and agents are told this path, and Git names its folder with `/` on Windows too.
    let shared: PathBuf = shared.components().collect();
    Ok(shared.join("plotkeeper").join(system_map::MAP_FILE))
}

/// The file of the repository's Personal map; none when it has none. One reached through a link is none: it is never written.
pub(crate) fn held(folder: &Path) -> Option<PathBuf> {
    let file = place(folder).ok()?;
    let plain = fs::symlink_metadata(&file).is_ok_and(|found| found.is_file());
    (plain && refuse_link(&file).is_ok()).then_some(file)
}

/// The place for a new Personal map of the repository that holds `folder`, refused when it or its folder is a link.
pub(crate) fn free_place(folder: &Path) -> Result<PathBuf, String> {
    let file = place(folder)?;
    refuse_link(&file)?;
    Ok(file)
}

/// [`free_place`] with its folder made.
pub(crate) fn make_place(folder: &Path) -> Result<PathBuf, String> {
    let file = free_place(folder)?;
    let made = file.parent().map_or(Ok(()), fs::create_dir);
    match made {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
            Err(crate::map_draft::write_failed(&file, e))
        }
        _ => Ok(file),
    }
}

fn refuse_link(file: &Path) -> Result<(), String> {
    let linked = [Some(file), file.parent()]
        .into_iter()
        .flatten()
        .find(|path| path.is_symlink());
    linked.map_or(Ok(()), |path| {
        Err(format!(
            "{} is a symbolic link: plotkeeper keeps your map only in a plain file there, so remove the link first",
            path.display()
        ))
    })
}

/// Whether the backup in the data folder is of the map in `file`, one of the checkout at `root`'s: a Personal map's own, and that of a
/// map at the root Git does not track while there is no Personal map.
pub(crate) fn backs_up(root: &Path, file: &Path) -> bool {
    held(root).map_or_else(|| !tracked(root), |mine| mine == file)
}

/// Whose map the Map view shows, for a project with both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Which {
    /// The Personal map.
    #[default]
    Mine,
    /// The one its team shares.
    Team,
}

/// How work begun on the map `read` of the checkout at `root` keeps which map that is: none for one at the root that Git does not track,
/// which can still become the Personal map.
pub(crate) fn mark(root: &Path, read: &crate::map::MapState) -> Option<Which> {
    if read.file.as_deref() == Some(team_file(root).as_path()) && !tracked(root) {
        return None;
    }
    Some(if read.personal {
        Which::Mine
    } else {
        Which::Team
    })
}

/// The map a [`mark`] names now.
pub(crate) fn marked(root: &Path, mark: Option<Which>) -> Which {
    mark.unwrap_or_else(|| {
        if exists(root) {
            Which::Mine
        } else {
            Which::Team
        }
    })
}

/// What there is to ask about a map at the main checkout's root that Git does not track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RootMap {
    /// plotkeeper did not hide it, and the repository has no Personal map.
    Found,
    /// The Personal map has another text.
    Differs,
}

/// What plotkeeper keeps about a project's maps, in `first-map/<project>.shown.json`. Each field may be missing.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Shown {
    which: Which,
    /// The map moved from the root, and the page has not said so yet.
    moved: bool,
    /// The [`text_id`] of each map at the root the user has answered for.
    answered: BTreeSet<String>,
    /// The draft PR that Share with the team pushed and has not finished with, so a press again finds that PR and opens no second one.
    #[serde(skip_serializing_if = "Option::is_none")]
    sharing: Option<Sharing>,
    /// The [`text_id`] of the map that Share with the team wrote at the root: no map to ask about once it is the only one. Beside a
    /// Personal map it is, since the share stopped before that one went.
    #[serde(skip_serializing_if = "Option::is_none")]
    shared: Option<String>,
    /// The [`text_id`] of the copy last put out for the user's own agent to update (`map_import.rs`).
    #[serde(skip_serializing_if = "Option::is_none")]
    copied: Option<String>,
    /// The [`text_id`] of the Personal map as that agent knows it beside the copy: the one its text was refused for, or its own, once
    /// that was taken in.
    #[serde(skip_serializing_if = "Option::is_none")]
    known: Option<String>,
    /// The [`text_id`] of the agent's text that was refused, because the Personal map changed after the copy was made.
    #[serde(skip_serializing_if = "Option::is_none")]
    refused: Option<String>,
    /// The [`text_id`] of the hidden map at the root that Start over left there when it removed the Personal one: that text alone is
    /// neither shown nor moved until the user answers.
    #[serde(skip_serializing_if = "Option::is_none")]
    left: Option<String>,
}

/// A sharing by a draft PR, under way: what it pushed, and the [`text_id`] of the Personal map it was pushed from.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Sharing {
    pub opening: crate::map_draft::Opening,
    pub source: String,
}

fn shown_file(main: &str) -> Option<PathBuf> {
    crate::pr_briefs::project_path("first-map", main).map(|path| path.with_extension("shown.json"))
}

/// Without a file, or with one this build does not read, nothing was chosen.
fn read_shown(file: &Path) -> Shown {
    let Ok(text) = fs::read(file) else {
        return Shown::default();
    };
    serde_json::from_slice(&text).unwrap_or_else(|why| {
        log::warn!("map: {} does not read: {why}", file.display());
        Shown::default()
    })
}

/// The map the user chose for the project whose main checkout is `main`.
pub(crate) fn chosen(main: &str) -> Which {
    shown_file(main).map_or(Which::Mine, |file| read_shown(&file).which)
}

/// Whether the repository that holds `folder` has a Personal map and shows it, also beside a team's: as [`crate::map::read_map`] says,
/// which shows it too when the team's was chosen and is gone, and which shows one that could not move from the root.
pub fn on_screen(folder: &Path) -> bool {
    let is_chosen =
        || studio_workbench::main_checkout(folder).is_ok_and(|main| chosen(&main) == Which::Mine);
    (held(folder).is_some() && is_chosen())
        || (exists(folder) && crate::map::read_map(folder).personal)
}

/// Whether the repository that holds `folder` has a Personal map: in its place, or [`hidden`] at the root still.
pub(crate) fn exists(folder: &Path) -> bool {
    held(folder).is_some()
        || studio_workbench::main_checkout(folder).is_ok_and(|main| hidden(Path::new(&main)))
}

/// Whether a map is at the root of the main checkout `root` that an earlier version hid there, and that has not moved to its [`place`].
pub(crate) fn hidden(root: &Path) -> bool {
    let lines = exclude_path(root).and_then(|path| fs::read(path).map_err(|e| e.to_string()));
    // Nearly every repository ends here, and git is not asked.
    lines.is_ok_and(|lines| !entries(&lines).is_empty())
        && team_file(root).is_file()
        && visibility(root).0
}

/// What a command says when it was pressed for the map that no longer shows.
pub(crate) const SWITCHED: &str =
    "This project shows another map now, so nothing was changed. Look at that map and try again.";

/// Refuses a command that a page sent about the map `which` of `project`, once the project shows the other one: another page changed maps.
pub(crate) fn still_shows(project: &str, which: Which) -> Result<(), String> {
    if on_screen(Path::new(project)) == (which == Which::Mine) {
        return Ok(());
    }
    Err(SWITCHED.into())
}

/// `map_show`: shows `project`'s Personal map or its team's from now on, whenever it has both.
pub fn map_show(project: &str, which: Which) -> Result<(), String> {
    let main = studio_workbench::main_checkout(Path::new(project))?;
    let _guard = crate::map_edits::lock();
    update_shown(&main, |shown| shown.which = which)
}

/// `map_moved_seen`: the page said where `project`'s map moved to.
pub fn map_moved_seen(project: String) -> Result<(), String> {
    let main = studio_workbench::main_checkout(Path::new(&project))?;
    let _guard = crate::map_edits::lock();
    update_shown(&main, |shown| shown.moved = false)
}

/// Changes what is kept about the maps of the project whose main checkout is `main`; the caller holds the lock.
fn update_shown(main: &str, change: impl FnOnce(&mut Shown)) -> Result<(), String> {
    let file = shown_file(main).ok_or("no home folder")?;
    let mut shown = read_shown(&file);
    change(&mut shown);
    let saved = file
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| serde_json::to_vec(&shown).map_err(io::Error::other))
        .and_then(|text| studio_workbench::write_atomic(&file, &text));
    saved.map_err(|e| format!("what you chose about the map could not be saved: {e}"))
}

/// The sharing under way of the project whose main checkout is `main`.
pub(crate) fn sharing(main: &str) -> Option<Sharing> {
    read_shown(&shown_file(main)?).sharing
}

/// Keeps `sharing` as [`sharing`]; the caller holds the lock, as for each write below.
pub(crate) fn keep_sharing(main: &str, sharing: Option<Sharing>) -> Result<(), String> {
    update_shown(main, |shown| shown.sharing = sharing)
}

/// The [`text_id`] of the copy of the Personal map of `main` last put out for the user's own agent.
pub(crate) fn copied(main: &str) -> Option<String> {
    read_shown(&shown_file(main)?).copied
}

/// Keeps `map` as the text of [`copied`]; with none, the agent starts a new map, which replaces whichever is there.
pub(crate) fn keep_copied(main: &str, map: Option<&[u8]>) -> Result<(), String> {
    update_shown(main, |shown| {
        shown.copied = map.map(text_id);
        (shown.known, shown.refused) = (None, None);
    })
}

/// Whether the agent's `text` was refused for the Personal map `mine` and still is.
pub(crate) fn is_refused(main: &str, mine: &[u8], text: &[u8]) -> bool {
    shown_file(main).is_some_and(|file| {
        let shown = read_shown(&file);
        shown.refused == Some(text_id(text)) && shown.copied != Some(text_id(mine))
    })
}

/// Whether the agent works on from a copy of a Personal map of `main`, or from its own text that became that map: not on a new one.
pub(crate) fn is_updating(main: &str) -> bool {
    shown_file(main).is_some_and(|file| {
        let shown = read_shown(&file);
        shown.copied.is_some() || shown.known.is_some()
    })
}

/// Whether the agent's `text`, which finds no Personal map in the place, is an update of the one that was there: never taken in.
pub(crate) fn is_moot(main: &str, text: &[u8]) -> bool {
    let refused = || Some(read_shown(&shown_file(main)?).refused? == text_id(text));
    is_updating(main) || refused() == Some(true)
}

/// The agent starts a new map, while its `text` from before is still in the way: that one stays refused.
pub(crate) fn keep_refused(main: &str, text: &[u8]) -> Result<(), String> {
    update_shown(main, |shown| {
        (shown.copied, shown.known) = (None, None);
        shown.refused = Some(text_id(text));
    })
}

/// Whether the agent's `text` may replace the Personal map `mine` of `main`: not when the agent works on from a copy or from its own
/// last text, and the map changed since. The refusal is remembered, with the map as it is now: another text of the agent's may replace that one.
pub(crate) fn may_replace(main: &str, mine: &[u8], text: &[u8]) -> Result<bool, String> {
    if is_refused(main, mine, text) {
        return Ok(false);
    }
    let shown = read_shown(&shown_file(main).ok_or("no home folder")?);
    let now = Some(text_id(mine));
    let is_new = shown.copied.is_none() && shown.known.is_none();
    let is_known = is_new || now == shown.copied || now == shown.known;
    if !is_known {
        update_shown(main, |shown| {
            (shown.known, shown.refused) = (now, Some(text_id(text)));
        })?;
    }
    Ok(is_known)
}

/// The agent's `text` is the Personal map now, so what it writes next is of that one.
pub(crate) fn replaced_by(main: &str, text: &[u8]) -> Result<(), String> {
    update_shown(main, |shown| {
        (shown.known, shown.refused) = (Some(text_id(text)), None);
    })
}

/// The user, or plotkeeper by writing it, answered for the map `text` at the root of the main checkout `main`.
pub(crate) fn answer(main: &str, text: &[u8]) -> Result<(), String> {
    update_shown(main, |shown| {
        shown.answered.insert(text_id(text));
    })
}

/// Share with the team writes the map `text` to the root of the main checkout `main`, or with none has failed to.
pub(crate) fn keep_shared(main: &str, text: Option<&[u8]>) -> Result<(), String> {
    update_shown(main, |shown| shown.shared = text.map(text_id))
}

/// The map `text` is the Personal map on screen from now on, and no longer one left at the root.
pub(crate) fn show_mine(main: &str, text: &[u8]) -> Result<(), String> {
    update_shown(main, |shown| {
        shown.which = Which::Mine;
        shown.answered.remove(&text_id(text));
        (shown.shared, shown.left) = (None, None);
    })
}

/// plotkeeper is about to write `after` over `path`, a map of the checkout at `root`: one at the root that the user has answered for, or
/// shared, stays so.
pub(crate) fn follow_answer(root: &Path, path: &Path, after: &str) {
    let main = root.display().to_string();
    let Some(file) = shown_file(&main).filter(|_| path == team_file(root)) else {
        return;
    };
    let Ok(before) = fs::read(path).map(|text| text_id(&text)) else {
        return;
    };
    let shown = read_shown(&file);
    let (answered, shared) = (
        shown.answered.contains(&before),
        shown.shared == Some(before),
    );
    let mut followed = Ok(());
    if answered {
        followed = answer(&main, after.as_bytes());
    }
    if shared {
        followed = followed.and(keep_shared(&main, Some(after.as_bytes())));
    }
    if let Err(why) = followed {
        log::warn!("map: {why}");
    }
}

/// How an answer names the `text` of a map at the root.
pub(crate) fn text_id(text: &[u8]) -> String {
    format!("{:016x}", crate::records::fnv1a(text))
}

/// What there is to ask about the map at the root of the main checkout `main`: nothing for one Git tracks, a link, a file that does not
/// read as a map, or a text the user has answered for.
pub(crate) fn root_map(main: &str) -> Option<RootMap> {
    let root = Path::new(main);
    let file = team_file(root);
    let plain = fs::symlink_metadata(&file).is_ok_and(|found| found.is_file());
    let text = plain.then(|| fs::read_to_string(&file).ok()).flatten()?;
    if tracked(root) || crate::map::readable(&text).is_err() {
        return None;
    }
    let shown = read_shown(&shown_file(main)?);
    let id = text_id(text.as_bytes());
    let asked = match held(root) {
        Some(mine) => (fs::read(mine).ok()? != text.as_bytes()).then_some(RootMap::Differs),
        // One that plotkeeper or the user's own rule hides is where it was put to stay, until another map was removed beside it.
        None => (shown.shared.as_ref() != Some(&id)
            && (visibility(root) == (false, None) || left_hidden(root, &text)))
        .then_some(RootMap::Found),
    }?;
    (!shown.answered.contains(&id)).then_some(asked)
}

/// Whether the map `text` at the root of the main checkout `root` is one the two lines still hide there, beside which the user started
/// over from another: no map shows then, and this one waits for the user's answer.
pub(crate) fn left_hidden(root: &Path, text: &str) -> bool {
    let left = shown_file(&root.display().to_string()).and_then(|file| read_shown(&file).left);
    left == Some(text_id(text.as_bytes())) && visibility(root).0
}

/// Start over is about to remove the map `removed` of the main checkout `root`: a hidden one it leaves at the root is known from now on.
pub(crate) fn keep_left(root: &Path, removed: &Path) -> Result<(), String> {
    let (main, old) = (root.display().to_string(), team_file(root));
    let left = (removed != old && hidden(root))
        .then(|| fs::read(&old).ok())
        .flatten()
        .map(|text| text_id(&text));
    if shown_file(&main).is_some_and(|file| read_shown(&file).left == left) {
        return Ok(());
    }
    update_shown(&main, |shown| shown.left = left)
}

/// Whether the map of the repository that holds `folder` moved here from the root and the page has not said so yet.
pub(crate) fn moved(folder: &Path, main: &str) -> bool {
    held(folder).is_some() && shown_file(main).is_some_and(|file| read_shown(&file).moved)
}

/// Moves the map an earlier version hid at the root of `folder`'s main checkout into its [`place`], once. A stop at any step leaves a
/// whole copy, and the next call finishes: the two exclude lines go last, so while they are there a move may be due. A step that fails
/// leaves the map at the root as it was. Another map in the place already, or removed from it by Start over: both stay. With no map at
/// the root the lines go too, so they never hide one that comes later.
pub fn move_in(folder: &Path, checkout: &dyn CheckoutIo) -> Result<(), String> {
    let main = studio_workbench::main_checkout(folder)?;
    let root = Path::new(&main);
    let lines = fs::read(exclude_path(root)?).unwrap_or_default();
    if entries(&lines).is_empty() {
        return Ok(());
    }
    let _guard = crate::map_edits::lock();
    let old = team_file(root);
    let found = match fs::symlink_metadata(&old) {
        // Stopped before the lines went, or the lines of a map that was removed.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return remove_lines(root),
        found => found.map_err(|e| e.to_string())?,
    };
    if !found.is_file() || !visibility(root).0 {
        return Ok(());
    }
    let changed = found.modified().map_err(|e| e.to_string())?;
    let map = fs::read(&old).map_err(|e| e.to_string())?;
    if held(root).is_none() && std::str::from_utf8(&map).is_ok_and(|text| left_hidden(root, text)) {
        return Ok(());
    }
    let new = make_place(root)?;
    match fs::read(&new) {
        Ok(there) if there != map => return Ok(()),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // An older plotkeeper restores this copy, so it has the text as it is now, also after an edit by hand.
            if let (Ok(text), Some(file)) = (
                std::str::from_utf8(&map),
                crate::pr_briefs::project_path("first-map", &main),
            ) {
                backup(&backup_file(&file), text)?;
            }
        }
        Err(e) => return Err(e.to_string()),
    }
    let moving = Moving {
        from: &old,
        held: &map,
        map: &map,
        changed,
        to: &new,
        home: true,
        checkout,
    };
    // Before the removal, so a stop after it still has the page say where the map went.
    moving.run(|| update_shown(&main, |shown| shown.moved = true))?;
    remove_lines(root)
}

/// A map's way from one file to another. A stop at any step leaves a whole copy, and the same call again finishes; a step that fails
/// leaves the map where it was.
pub(crate) struct Moving<'a> {
    /// The file that holds the map now, and its bytes.
    pub from: &'a Path,
    pub held: &'a [u8],
    /// The map's text, and when it was last changed.
    pub map: &'a [u8],
    pub changed: SystemTime,
    /// Where it goes: a file that does not exist, or one that has this text from a call that stopped.
    pub to: &'a Path,
    /// `to` is the Personal map's place, not the root.
    pub home: bool,
    pub checkout: &'a dyn CheckoutIo,
}

impl Moving<'_> {
    /// Copies the map, does `before_removal` once the copy is known to be on the disk whole, and removes the original.
    pub(crate) fn run(
        &self,
        before_removal: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let made = match fs::read(self.to) {
            Ok(there) if there == self.map => false,
            Ok(_) => return Err(format!("{} holds another map", self.to.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                copy(self.map, self.changed, self.to, self.checkout, false)
                    .map_err(|e| crate::map_draft::write_failed(self.to, e))?;
                true
            }
            Err(e) => return Err(e.to_string()),
        };
        let moved = self.replace(before_removal);
        // The original is whole and stays the one that edits go to: a second copy would only grow apart from it. One at the root that
        // was there before is left.
        let kept = || fs::read(self.from).is_ok_and(|kept| kept == self.held);
        if moved.is_err() && (made || self.home) && kept() {
            fs::remove_file(self.to).ok();
        }
        moved
    }

    /// [`Self::run`] over the map in the Personal map's place, whose text is `old`: a failure puts that back.
    pub(crate) fn run_over(
        &self,
        old: &[u8],
        before_removal: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        copy(self.map, self.changed, self.to, self.checkout, true)
            .map_err(|e| crate::map_draft::write_failed(self.to, e))?;
        let moved = self.replace(before_removal);
        if moved.is_err()
            && fs::read(self.from).is_ok_and(|kept| kept == self.held)
            && let Err(e) = studio_workbench::write_atomic(self.to, old)
        {
            log::warn!("map: {} was not put back: {e}", self.to.display());
        }
        moved
    }

    fn replace(&self, before_removal: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        if self.checkout.read(self.to).map_err(|e| e.to_string())? != self.map {
            return Err("The map's copy read back differently. Try again.".into());
        }
        sync_names(self.to, if self.home { 2 } else { 1 }).map_err(|e| e.to_string())?;
        before_removal()?;
        retire(self.from, self.held, self.checkout)
    }
}

/// Removes `file` while it still holds `held`.
pub(crate) fn retire(file: &Path, held: &[u8], checkout: &dyn CheckoutIo) -> Result<(), String> {
    if fs::read(file).map_err(|e| e.to_string())? != held {
        return Err(format!("{} changed meanwhile. Try again.", file.display()));
    }
    match checkout.remove(file) {
        Err(e) if file.exists() => Err(format!("{} could not be removed: {e}", file.display())),
        _ => Ok(()),
    }
}

/// Writes `map`, last changed at `changed`, as the file `to`, which has that date too: a Personal map with no drift record is dated
/// by its file. Never over a file that is there, but when it `replaces` one.
fn copy(
    map: &[u8],
    changed: SystemTime,
    to: &Path,
    checkout: &dyn CheckoutIo,
    replaces: bool,
) -> io::Result<()> {
    let folder = to.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut temp = tempfile::Builder::new()
        .prefix(".system-map.json.")
        .tempfile_in(folder)?;
    checkout.write(temp.as_file_mut(), map)?;
    temp.as_file().set_modified(changed)?;
    checkout.sync(temp.as_file())?;
    if replaces {
        temp.persist(to)?;
    } else {
        temp.persist_noclobber(to)?;
    }
    Ok(())
}

/// Puts on the disk the names in the `levels` folders above `file`, so that a power cut after `file`'s original is removed does not
/// lose both. In the Git folder that is two: plotkeeper made the lower one.
#[cfg(unix)]
fn sync_names(file: &Path, levels: usize) -> io::Result<()> {
    for folder in file.ancestors().skip(1).take(levels) {
        fs::File::open(folder)?.sync_all()?;
    }
    Ok(())
}

/// Windows opens no folder as a file.
#[cfg(windows)]
fn sync_names(_: &Path, _: usize) -> io::Result<()> {
    Ok(())
}

fn exclude_path(root: &Path) -> Result<PathBuf, String> {
    Ok(studio_workbench::common_dir(root)?.join("info/exclude"))
}

/// Each pair's rule line number and byte range, in file order. The rest of
/// the file need not be UTF-8 or even use the same line endings.
fn entries(bytes: &[u8]) -> Vec<(usize, std::ops::Range<usize>)> {
    let Some((marker, rule)) = ENTRY.trim_end().split_once('\n') else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut start = 0;
    let mut previous = None;
    for (i, line) in bytes.split_inclusive(|&b| b == b'\n').enumerate() {
        let end = start + line.len();
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if let Some(begin) = previous
            && line == rule.as_bytes()
        {
            found.push((i + 1, begin..end));
        }
        previous = (line == marker.as_bytes()).then_some(start);
        start = end;
    }
    found
}

/// Whether Git tracks the map at `root`. A checkout or pull of a branch that tracks it overwrites the ignored file, so a tracked map
/// is the team's, never Personal, and never refreshes the backup.
pub(crate) fn tracked(root: &Path) -> bool {
    crate::map::git(
        root,
        &["ls-files", "--error-unmatch", "--", system_map::MAP_FILE],
    )
    .is_ok()
}

/// Whether the map at `root` is Personal, saved by an earlier version: when the rule Git reads for it is one of plotkeeper's pairs; else the rule Git names, if any.
pub(crate) fn visibility(root: &Path) -> (bool, Option<String>) {
    let marked = exclude_path(root)
        .ok()
        .and_then(|path| fs::read(path).ok())
        .map(|bytes| entries(&bytes))
        .unwrap_or_default();
    let source = crate::map::git(root, &["check-ignore", "-v", "--", system_map::MAP_FILE])
        .ok()
        .and_then(|out| out.split_once('\t').map(|(source, _)| source.to_owned()))
        // Verbose mode also prints a matching negation. Such a rule
        // makes the file visible to Git, so it is not an ignore reason.
        .filter(|source| !source.contains(":!"));
    let ours = source.as_ref().is_some_and(|source| {
        marked
            .iter()
            .any(|(line, _)| source.ends_with(&format!("info/exclude:{line}:/system-map.json")))
    });
    (ours && !tracked(root), source.filter(|_| !ours))
}

/// Removes every marked pair from Git's exclude file, so none hides a map at the root; the person's own lines stay as they are.
pub(crate) fn remove_lines(root: &Path) -> Result<(), String> {
    without_lines(root).map(drop)
}

/// [`remove_lines`]; the exclude file and its text before, when it had a pair.
fn without_lines(root: &Path) -> Result<Option<(PathBuf, Vec<u8>)>, String> {
    let path = exclude_path(root)?;
    let before = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let picked = entries(&before);
    if picked.is_empty() {
        return Ok(None);
    }
    check_path(&path).map_err(|e| e.to_string())?;
    let mut bytes = before.clone();
    // Last first, so each earlier range still holds.
    for (_, range) in picked.into_iter().rev() {
        bytes.drain(range);
    }
    studio_workbench::write_atomic(&path, &bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some((path, before)))
}

/// The map at a root, or one about to be written there, with the two lines gone. They come back when this is dropped before
/// [`Revealed::stays`], so that what is refused or fails leaves a hidden map hidden.
pub(crate) struct Revealed(Option<(PathBuf, Vec<u8>)>);

impl Revealed {
    pub(crate) fn stays(mut self) {
        self.0 = None;
    }
}

impl Drop for Revealed {
    fn drop(&mut self) {
        if let Some((path, before)) = self.0.take()
            && let Err(e) = studio_workbench::write_atomic(&path, &before)
        {
            log::warn!("map: {} was not put back: {e}", path.display());
        }
    }
}

/// Takes the two lines away, so they do not hide the map at `root`.
pub(crate) fn unhide(root: &Path) -> Result<Revealed, String> {
    without_lines(root).map(Revealed)
}

/// Lets Git see the map at `root`, refused while a rule of the user's own still ignores it.
pub(crate) fn reveal(root: &Path) -> Result<Revealed, String> {
    let revealed = unhide(root)?;
    match visibility(root).1 {
        Some(rule) => Err(format!(
            "Git ignores system-map.json by {rule}: remove that rule to share the map"
        )),
        None => Ok(revealed),
    }
}

fn check_path(path: &Path) -> io::Result<()> {
    if path.is_symlink() || path.parent().is_some_and(Path::is_symlink) {
        return Err(io::Error::other(
            "the exclude file or its folder is a symbolic link",
        ));
    }
    Ok(())
}

/// The backup beside `beside`, a file of the project in plotkeeper's `first-map` folder (its draft, or the name with no extension).
pub(crate) fn backup_file(beside: &Path) -> PathBuf {
    beside.with_extension("backup.json")
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Backup {
    pub map: String,
    at: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub set_aside: bool,
}

pub(crate) fn read_backup(file: &Path) -> Result<Option<Backup>, String> {
    match fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub(crate) fn backup(file: &Path, map: &str) -> Result<(), String> {
    save_backup(file, map, false)
}

/// [`backup`] of the map Start over removes.
pub(crate) fn set_aside(file: &Path, map: &str) -> Result<(), String> {
    save_backup(file, map, true)
}

/// Where the last map that Start over removed is kept, once the backup in `file` is of another one.
fn set_aside_file(file: &Path) -> PathBuf {
    file.with_extension("").with_extension("set-aside.json")
}

fn save_backup(file: &Path, map: &str, set_aside: bool) -> Result<(), String> {
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let record = Backup {
        map: map.into(),
        at,
        set_aside,
    };
    // The only copy of a map the user removed.
    let removed = read_backup(file).ok().flatten();
    let removed = removed.filter(|copy| copy.set_aside && copy.map != map);
    let write = |file: &Path, record: &Backup| {
        let bytes = serde_json::to_vec(record).map_err(io::Error::other)?;
        studio_workbench::write_atomic(file, &bytes)
    };
    let saved = file
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| removed.map_or(Ok(()), |copy| write(&set_aside_file(file), &copy)))
        .and_then(|()| write(file, &record));
    saved.map_err(|e| {
        log::warn!("saving the map backup {}: {e}", file.display());
        "plotkeeper could not save its backup copy of the map. Check that its data folder is writable and the disk has free space, then try again.".into()
    })
}

/// Keeps `text`, the bytes of the root's `system-map.json` that Write to checkout is about to replace in the main checkout `main`, in the
/// `first-map` folder: a file for each text, so none replaces another. Its path, once it is on the disk whole.
pub(crate) fn keep_replaced(main: &str, text: &[u8]) -> Result<PathBuf, String> {
    let beside = crate::pr_briefs::project_path("first-map", main).ok_or("no home folder")?;
    let id = text_id(text);
    let mut n = 1;
    let (file, saved) = loop {
        let file = beside.with_extension(format!("replaced-{id}-{n}.json"));
        let saved = match fs::read(&file) {
            Ok(there) if there == text => Ok(()),
            // Two texts can share an id: the later one takes the next number.
            Ok(_) => {
                n += 1;
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (file.parent())
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| studio_workbench::write_checked(&file, text, |back| back == text)),
            Err(e) => Err(e),
        };
        break (file, saved);
    };
    saved.and_then(|()| sync_names(&file, 2)).map_err(|e| {
        log::warn!("keeping the replaced map in {}: {e}", file.display());
        "plotkeeper could not keep a copy of the system-map.json in your checkout, so nothing was written there. Check that its data folder is writable and the disk has free space, then try again."
    })?;
    Ok(file)
}

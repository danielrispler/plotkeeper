//! A Personal map lives inside the repository's shared Git folder (ADR 0006), where no commit, package or linter meets it and every
//! linked worktree sees it. The copy beside the draft in the data folder is for recovery only.
//!
//! A map saved by an earlier version is the root's `system-map.json`, which two lines in Git's common exclude file keep local.
use serde::{Deserialize, Serialize};
use std::{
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

/// What the user chose about a project's maps, in `first-map/<project>.shown.json`. Each field may be missing.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Shown {
    which: Which,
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

/// Whether the repository that holds `folder` has a Personal map and shows it, also beside a team's.
pub(crate) fn on_screen(folder: &Path) -> bool {
    held(folder).is_some()
        && studio_workbench::main_checkout(folder).is_ok_and(|main| chosen(&main) == Which::Mine)
}

/// `map_show`: shows `project`'s Personal map or its team's from now on, whenever it has both.
pub fn map_show(project: &str, which: Which) -> Result<(), String> {
    let main = studio_workbench::main_checkout(Path::new(project))?;
    let file = shown_file(&main).ok_or("no home folder")?;
    let _guard = crate::map_edits::lock();
    let mut shown = read_shown(&file);
    shown.which = which;
    let saved = file
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| serde_json::to_vec(&shown).map_err(io::Error::other))
        .and_then(|text| studio_workbench::write_atomic(&file, &text));
    saved.map_err(|e| format!("the choice of map could not be saved: {e}"))
}

fn exclude_path(root: &Path) -> Result<PathBuf, String> {
    Ok(root.join(crate::map::git(
        root,
        &["rev-parse", "--git-path", "info/exclude"],
    )?))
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

/// Removes every marked pair, so none keeps the map ignored; the person's own lines stay as they are.
pub(crate) fn track(root: &Path) -> Result<(), String> {
    let path = exclude_path(root)?;
    check_path(&path).map_err(|e| e.to_string())?;
    let mut bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    let picked = entries(&bytes);
    if !picked.is_empty() {
        // Last first, so each earlier range still holds.
        for (_, range) in picked.into_iter().rev() {
            bytes.drain(range);
        }
        studio_workbench::write_atomic(&path, &bytes)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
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
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    save_backup(
        file,
        &Backup {
            map: map.into(),
            at,
            set_aside: false,
        },
    )
}

pub(crate) fn set_aside(file: &Path) -> Result<(), String> {
    if let Some(mut copy) = read_backup(file)? {
        copy.set_aside = true;
        save_backup(file, &copy)?;
    }
    Ok(())
}

fn save_backup(file: &Path, record: &Backup) -> Result<(), String> {
    let saved = file
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| serde_json::to_vec(record).map_err(io::Error::other))
        .and_then(|bytes| studio_workbench::write_atomic(file, &bytes));
    saved.map_err(|e| {
        log::warn!("saving the map backup {}: {e}", file.display());
        "plotkeeper could not save its backup copy of the map. Check that its data folder is writable and the disk has free space, then try again.".into()
    })
}

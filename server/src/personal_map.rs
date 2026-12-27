//! The checkout owns a Personal map. Git's common exclude file keeps it local.
//! The copy beside the draft is for recovery only.
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use studio_workbench::run::{self, RunError, run_until};

const ENTRY: &str =
    "# plotkeeper: Personal map (Track with Git removes these two lines)\n/system-map.json\n";

/// Where the map of the checkout at `root` is: every reader and writer of the checkout's map asks this.
pub(crate) fn file(root: &Path) -> PathBuf {
    root.join(system_map::MAP_FILE)
}

/// Whether this call added the pair: a write that then does not land takes it back with [`take_back`].
pub(crate) fn exclude(root: &Path) -> Result<bool, String> {
    match run_until(
        run::git(root).args(["check-ignore", "-q", "--", system_map::MAP_FILE]),
        Duration::from_secs(10),
    ) {
        Ok(_) => return Ok(false),
        Err(RunError::Failed(out)) if out.status.code() == Some(1) => {}
        Err(e) => return Err(e.to_string()),
    }
    let path = exclude_path(root)?;
    append(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(true)
}

/// Writes a Personal map with `write`, the exclude pair first. A failure to add the pair is logged and reported as `true`, never
/// refusing the write. A pair this call added goes again when `write` fails.
pub(crate) fn write_personal<T>(
    root: &Path,
    write: impl FnOnce(bool) -> Result<T, String>,
) -> Result<(T, bool), String> {
    let added = exclude(root).map_err(|why| log::warn!("first map: {why}"));
    let exclude_failed = added.is_err();
    match write(exclude_failed) {
        Ok(done) => Ok((done, exclude_failed)),
        Err(why) => {
            if added == Ok(true)
                && let Err(e) = take_back(root)
            {
                log::warn!("first map: the exclude pair was not taken back: {e}");
            }
            Err(why)
        }
    }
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

/// Personal when the rule Git reads for the map is one of plotkeeper's pairs; else the rule Git names, if any.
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
    remove(root, entries)
}

/// Removes the pair [`exclude`] appended: the last one, as an earlier pair may be the user's (negated below it, say).
fn take_back(root: &Path) -> Result<(), String> {
    remove(root, |bytes| entries(bytes).pop().into_iter().collect())
}

fn remove(
    root: &Path,
    pick: impl Fn(&[u8]) -> Vec<(usize, std::ops::Range<usize>)>,
) -> Result<(), String> {
    let path = exclude_path(root)?;
    check_path(&path).map_err(|e| e.to_string())?;
    let mut bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    let picked = pick(&bytes);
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

fn append(path: &Path) -> io::Result<()> {
    check_path(path)?;
    let before = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            Vec::new()
        }
        Err(e) => return Err(e),
    };
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    if !before.is_empty() && !before.ends_with(b"\n") {
        file.write_all(b"\n")?;
    }
    file.write_all(ENTRY.as_bytes())?;
    file.sync_all()
}

/// The backup beside `beside`, a file of the project in plotkeeper's `first-map` folder (its draft, or the name with no extension).
pub(crate) fn backup_file(beside: &Path) -> PathBuf {
    beside.with_extension("backup.json")
}

#[derive(serde::Serialize, serde::Deserialize)]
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

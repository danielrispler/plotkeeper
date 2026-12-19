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

pub(crate) fn exclude(root: &Path) -> Result<(), String> {
    match run_until(
        run::git(root).args(["check-ignore", "-q", "--", system_map::MAP_FILE]),
        Duration::from_secs(10),
    ) {
        Ok(_) => return Ok(()),
        Err(RunError::Failed(out)) if out.status.code() == Some(1) => {}
        Err(e) => return Err(e.to_string()),
    }
    let path = exclude_path(root)?;
    append(&path).map_err(|e| format!("{}: {e}", path.display()))
}

fn exclude_path(root: &Path) -> Result<PathBuf, String> {
    Ok(root.join(crate::map::git(
        root,
        &["rev-parse", "--git-path", "info/exclude"],
    )?))
}

/// The common exclude file still holds plotkeeper's marker immediately before its map rule.
pub(crate) fn is_personal(root: &Path) -> bool {
    let Ok(bytes) = exclude_path(root).and_then(|path| fs::read(path).map_err(|e| e.to_string()))
    else {
        return false;
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines = text.lines();
    lines
        .clone()
        .zip(lines.skip(1))
        .any(|(marker, rule)| ENTRY.lines().eq([marker, rule]))
}

fn append(path: &Path) -> io::Result<()> {
    if path.is_symlink() || path.parent().is_some_and(Path::is_symlink) {
        return Err(io::Error::other(
            "the exclude file or its folder is a symbolic link",
        ));
    }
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

pub(crate) fn backup(file: &Path, map: &str) -> Result<(), String> {
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let record = serde_json::json!({"map":map,"at":at});
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    studio_workbench::write_atomic(file, record.to_string().as_bytes())
        .map_err(|e| format!("The map backup could not be saved: {e}"))
}

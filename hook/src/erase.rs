//! The hook's records of a session that Daniel deletes for good (spec #1521, #1540), which the server erases: its turn's
//! record, its asks, and the blocked commands and passes of an early build.

use crate::{PATIENCE, answer, open_turn_lock, turn_lock};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

/// Erases what the hook keeps of `session` in the data folder `data` from up to `at`, in Unix milliseconds. A record of
/// after `at` stays, as the agent resumed the session. The first failure ends it, and a later call goes on from there.
pub fn erase_session(data: &Path, session: &str, at: u64) -> io::Result<()> {
    // The hook keeps nothing under another id, which could name a file elsewhere.
    if !answer::is_file_safe(session) {
        return Ok(());
    }
    erase_turn(&data.join("turns"), session, at)?;
    // An early build kept the commands auto mode blocked, and the passes Daniel gave them, as asks are kept.
    for kept in ["asks", "blocked", "passes"] {
        erase_folder(&data.join(kept).join(session), at)?;
    }
    Ok(())
}

/// Erases the turn record of `session`, with its lock and what a killed hook left of it, while it holds the lock.
fn erase_turn(turns: &Path, session: &str, at: u64) -> io::Result<()> {
    let record = turns.join(format!("{session}.json"));
    let path = turn_lock(&record);
    if !record.try_exists()? && !path.try_exists()? {
        return Ok(());
    }
    let lock = open_turn_lock(&path)?;
    let deadline = Instant::now() + PATIENCE;
    while let Err(e) = lock.try_lock() {
        if Instant::now() >= deadline {
            return Err(e.into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    let left = format!(".{session}.json.");
    for entry in fs::read_dir(turns)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with(&left) {
            gone(fs::remove_file(entry.path()))?;
        }
    }
    if record.try_exists()? && !until(&record, at)? {
        return Ok(());
    }
    gone(fs::remove_file(&record))?;
    // As the prune does: the session ended, so no hook of it waits for this lock.
    #[cfg(windows)]
    drop(lock);
    gone(fs::remove_file(&path))
}

/// Erases the files of `folder` from up to `at`, and the folder when that leaves it empty.
fn erase_folder(folder: &Path, at: u64) -> io::Result<()> {
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let file = entry?.path();
        // Its hook may take it away meanwhile.
        match until(&file, at) {
            Ok(true) => gone(fs::remove_file(&file))?,
            Ok(false) => {}
            Err(e) => gone(Err(e))?,
        }
    }
    match fs::remove_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
        removed => gone(removed),
    }
}

/// Whether `file` was last written up to `at`.
fn until(file: &Path, at: u64) -> io::Result<bool> {
    let written = fs::metadata(file)?.modified()?;
    let written = written.duration_since(UNIX_EPOCH).unwrap_or_default();
    Ok(written.as_millis() <= u128::from(at))
}

/// `removed`, with a file that was not there as removed.
fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

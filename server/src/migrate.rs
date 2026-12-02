//! The first start of the day-file version moves the log from before the day files, `events.jsonl`, into them, trimmed
//! (spec #1072, "The migration"). It runs before the read loop and the web server, and holds the log's lock only for the
//! rename that sets the old log aside, so no hook waits on it.

use std::{fs, io, io::Write, path::Path};

/// Moves the old log beside the log `log` into its day files, when it is there or a migration stopped midway left it
/// set aside or its parts staged; with none of them, it does nothing. `copies` says whether the hooks' copies match
/// this build, or why not: a copy from before the day files would go on writing the old log, so then it stops before
/// touching the log and returns the line to say. It says on `say`, in one line, that the log moves. `now` is the clock,
/// in Unix milliseconds, whose day takes an old log with no dated line.
///
/// Its steps: under the lock, it renames `events.jsonl` to `events/legacy.jsonl`; with no lock, it splits that into
/// the days' migrated parts in `events/migrating/`, each after the day's part an earlier migration left; it deletes
/// `legacy.jsonl`, then the old state and the archive, and moves the parts in. A start that finds `legacy.jsonl` starts
/// again at the split, which writes the same parts again; one that finds only `events/migrating/` moves the rest of
/// the parts in. An old log a hook still running the old binary wrote again is migrated by the next start, after the
/// parts of this one.
pub fn migrate(
    log: &Path,
    copies: Result<(), String>,
    now: u64,
    say: &mut dyn Write,
) -> Result<(), String> {
    let (old, legacy) = (studio_hook::old_log(log), studio_hook::legacy_file(log));
    let stopped = legacy.exists();
    let placing = !stopped && studio_hook::staging_dir(log).exists();
    if !stopped && !placing && !old.exists() {
        return Ok(());
    }
    copies.map_err(|why| {
        format!(
            "plotkeeper: {why}, so the event log stays in {} and plotkeeper stops: an older hook would go on \
             writing it; put the hook binaries beside plotkeeper and start it again",
            old.display()
        )
    })?;
    // Nowhere to say it is no reason to stop.
    writeln!(
        say,
        "plotkeeper: moving the event log into day files, once; this start takes longer"
    )
    .ok();
    let moved = (|| {
        if !placing {
            if !stopped {
                studio_hook::set_aside(log)?;
            }
            studio_hook::split_legacy(log, now)?;
            fs::remove_file(&legacy)?;
        }
        // Before the parts move in, so no state of the log before them is taken after.
        for file in [
            studio_hook::state_file(log),
            log.with_file_name("events-archive.jsonl"),
        ] {
            match fs::remove_file(file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        studio_hook::place_migrated(log)
    })();
    moved.map_err(|e| format!("plotkeeper: could not move the event log into day files ({e})"))
}

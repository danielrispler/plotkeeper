//! The event log (danielrispler/Falinks#328, module 2): append-only JSON Lines, one file per UTC day (spec #1072), the only
//! source of session state.

pub mod answer;
mod erase;
mod paths;
pub mod rollout;
pub mod secrets;
pub mod sys;

pub use erase::{erase_session, written_until};

use std::{
    env, fs,
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

/// The data folder, the one place that names it: `~/Library/Application Support/plotkeeper/` on macOS, on Linux
/// `$XDG_DATA_HOME/plotkeeper/`, else `~/.local/share/plotkeeper/` (#510, "Folders"), and on Windows
/// `%USERPROFILE%\AppData\Local\plotkeeper\` (#936).
pub fn data_dir(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = home.join("Library/Application Support");
    #[cfg(target_os = "linux")]
    let base = xdg_base(home, "XDG_DATA_HOME", ".local/share");
    #[cfg(windows)]
    let base = home.join("AppData").join("Local");
    base.join(DATA_FOLDER)
}

/// The runs folder, outside the data folder and with no space in its path: `~/Library/Caches/plotkeeper/runs/` on
/// macOS, and on Linux `$XDG_CACHE_HOME/plotkeeper/runs/`, else `~/.cache/plotkeeper/runs/`, so a cache cleaner treats
/// the runs as cache. On Windows, with no cache folder (#936), it is `runs` in the data folder.
pub fn runs_dir(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = home.join("Library/Caches");
    #[cfg(target_os = "linux")]
    let base = xdg_base(home, "XDG_CACHE_HOME", ".cache");
    #[cfg(windows)]
    let base = home.join("AppData").join("Local");
    base.join(DATA_FOLDER).join("runs")
}

/// An XDG base folder: the variable `var` when it holds an absolute path, else `home/fallback`. The XDG Base Directory
/// spec ignores an empty or relative value.
#[cfg(target_os = "linux")]
fn xdg_base(home: &Path, var: &str, fallback: &str) -> PathBuf {
    match env::var_os(var).map(PathBuf::from) {
        Some(dir) if dir.is_absolute() => dir,
        _ => home.join(fallback),
    }
}

const DATA_FOLDER: &str = "plotkeeper";

/// The data folder of the hook binary that runs now: on Linux, the one its copy sits in when it runs from a data folder's
/// `bin/` (`<data>/bin/<name>`, see [`bin_dir`]), so it writes where the `plotkeeper` that copied it reads, whatever
/// `XDG_DATA_HOME` its agent was started with (#510, "Folders"); else [`data_dir`]. On macOS, always [`data_dir`].
pub fn hook_data_dir(home: &Path) -> PathBuf {
    #[cfg(target_os = "linux")]
    if let Some(data) = env::current_exe().ok().as_deref().and_then(copy_data_dir) {
        return data;
    }
    data_dir(home)
}

/// The data folder `exe` is a hook binary's copy in, when its path is `<data>/bin/<name>` with `<data>` named for
/// plotkeeper and `<name>` one of [`HOOK_BINARIES`].
#[cfg(target_os = "linux")]
fn copy_data_dir(exe: &Path) -> Option<PathBuf> {
    let name = exe.file_name()?;
    let bin = exe.parent()?;
    let data = bin.parent()?;
    let copy = HOOK_BINARIES
        .iter()
        .any(|binary| name == std::ffi::OsStr::new(binary))
        && bin.file_name()? == "bin"
        && data.file_name()? == DATA_FOLDER;
    copy.then(|| data.to_path_buf())
}

/// The data folder's `bin/`, where the hooks find their binaries at a path that never moves (#356): copies of
/// [`HOOK_BINARIES`], which each `plotkeeper` start refreshes from the ones beside its own executable.
pub fn bin_dir(home: &Path) -> PathBuf {
    data_dir(home).join("bin")
}

/// The binaries the hooks run, which ship beside `plotkeeper` and are copied into [`bin_dir`], as file names: with
/// `.exe` on Windows, the [`std::env::consts::EXE_SUFFIX`] there, which a const cannot append (#936).
pub const HOOK_BINARIES: [&str; 2] = if cfg!(windows) {
    ["plotkeeper-hook.exe", "plotkeeper-answer.exe"]
} else {
    ["plotkeeper-hook", "plotkeeper-answer"]
};

/// The event log in the studio's data directory: the folder of its day files. The hook writes it; the app reads it.
pub fn event_log(home: &Path) -> PathBuf {
    event_log_in(&data_dir(home))
}

/// The event log in the data folder `data`.
pub fn event_log_in(data: &Path) -> PathBuf {
    data.join(EVENT_LOG)
}

/// The event log's folder in the data folder: one file of lines per UTC day, `YYYY-MM-DD.jsonl`, and for a day before
/// the day files a migrated part, `YYYY-MM-DD.migrated.jsonl`, read before it (spec #1072, "Day files").
pub const EVENT_LOG: &str = "events";

/// The ends of a day's live file's name and of its migrated part's.
const LIVE: &str = ".jsonl";
const MIGRATED: &str = ".migrated.jsonl";

/// A day file's place in the read order, by its name: its UTC day, then its migrated part before its live file. `None`
/// for a name that is no day file's.
pub fn day_of(name: &str) -> Option<(&str, bool)> {
    let (day, live) = match name.strip_suffix(MIGRATED) {
        Some(day) => (day, false),
        None => (name.strip_suffix(LIVE)?, true),
    };
    let dated = day.len() == 10
        && day.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        });
    dated.then_some((day, live))
}

/// The day files of the event log `log`, in read order: day after day, each day's migrated part before its live file.
/// No folder gives none; a file of another name is left out.
pub fn day_files(log: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(log) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut files = Vec::new();
    for entry in entries {
        let name = entry?.file_name();
        if let Some((day, live)) = name.to_str().and_then(day_of) {
            files.push(((day.to_owned(), live), log.join(&name)));
        }
    }
    files.sort();
    Ok(files.into_iter().map(|(_, file)| file).collect())
}

/// The lines of the event log `log`'s day files, in `day_files`' order, for a tool that reads the whole log by path. A
/// file that cannot be read gives no lines; a line that is not UTF-8 is read lossily.
pub fn day_lines(log: &Path) -> io::Result<Vec<String>> {
    let mut lines = Vec::new();
    for file in day_files(log)? {
        let Ok(bytes) = fs::read(&file) else { continue };
        lines.extend(String::from_utf8_lossy(&bytes).lines().map(str::to_owned));
    }
    Ok(lines)
}

/// How long the hook waits for the log's lock before it drops the event (#43, decision 11).
pub const PATIENCE: Duration = Duration::from_secs(5);

/// The drops file beside the log `log`: a line `<Unix ms> <event>` for each event the
/// hook dropped.
pub fn drops_file(log: &Path) -> PathBuf {
    log.with_file_name("drops.txt")
}

/// The event log's lock beside the log `log`, `events.lock`, the one lock of all its day files: every writer of the log
/// holds it while it picks its day and writes, and a prune while it deletes days. Its bytes mean nothing: it is never
/// written, read, truncated, replaced or deleted, and no reader takes it, so the log itself is never locked.
pub fn lock_file(log: &Path) -> PathBuf {
    log.with_file_name("events.lock")
}

/// Appends `event` to the log at `log` as one line, with one write under the log's lock, so hooks
/// that fire together never interleave their lines. Waits up to `patience` for the lock; returns
/// `false`, having written nothing, when it never came.
pub fn append(log: &Path, event: &serde_json::Value, patience: Duration) -> std::io::Result<bool> {
    append_at(log, event, patience, &studio_workbench::clock::now_ms)
}

/// [`append`] with the clock that picks the day, in Unix milliseconds, for a test.
pub fn append_at(
    log: &Path,
    event: &serde_json::Value,
    patience: Duration,
    clock: &dyn Fn() -> u64,
) -> std::io::Result<bool> {
    use std::io::Write;
    let mut line = serde_json::to_vec(event)?;
    line.push(b'\n');
    let Some(mut log) = locked_at(log, patience, clock)? else {
        return Ok(false);
    };
    log.write_all(&line)?;
    Ok(true)
}

/// The log open to append, under the log's lock; dropping it closes the log and lets the lock go.
pub struct Locked {
    log: fs::File,
    _lock: fs::File,
}

impl std::io::Write for Locked {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.log.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.log.flush()
    }
}

impl Locked {
    /// Makes what was written to the log last through a power cut.
    pub fn sync(&self) -> std::io::Result<()> {
        self.log.sync_all()
    }
}

/// The day file of the log `log` to append to, open under the log's lock, which it waits up to `patience` for; `None`
/// when the lock never came. The day is picked once the lock is held, so the order the lock grants is the order of the
/// files: today's by the clock, in UTC, or a later day's whose file is already there, so no line goes into a day once
/// the next day's file exists.
pub fn locked(log: &Path, patience: Duration) -> std::io::Result<Option<Locked>> {
    locked_at(log, patience, &studio_workbench::clock::now_ms)
}

/// [`locked`] with the clock that picks the day, in Unix milliseconds.
fn locked_at(
    log: &Path,
    patience: Duration,
    clock: &dyn Fn() -> u64,
) -> std::io::Result<Option<Locked>> {
    let Some(lock) = hold(log, patience)? else {
        return Ok(None);
    };
    fs::create_dir_all(log)?;
    let today = studio_workbench::clock::utc_date(clock());
    let newest = day_files(log)?
        .last()
        .and_then(|file| Some(day_of(file.file_name()?.to_str()?)?.0.to_owned()));
    let day = newest.filter(|newest| *newest > today).unwrap_or(today);
    let file = log.join(format!("{day}{LIVE}"));
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    Ok(Some(Locked { log, _lock: lock }))
}

/// The lock beside the log `log`, created if missing and locked exclusively, which it waits up to
/// `patience` for; `None` when it never came.
fn hold(log: &Path, patience: Duration) -> std::io::Result<Option<fs::File>> {
    use std::fs::TryLockError;
    let deadline = Instant::now() + patience;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_file(log))?;
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(Some(lock)),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
}

/// Leaves out of hook event `event` what no reader takes (danielrispler/plotkeeper#132, #1074): a
/// response's `originalFile`, the whole file an `Edit` or `Write` changed, a `Read`'s file `content`
/// and an image's `base64`, and a Bash `bashEditDiff`. A command's `stdout` and `stderr` each keep
/// their last 40 lines, and those at most their last 64 KB. The hunks, errors and the rest stay.
/// Of a call on a secret-named file it leaves out the contents, [`secrets::leave_out_contents`]. Returns whether it left
/// anything out.
pub fn lighten(event: &mut serde_json::Value) -> bool {
    use serde_json::Value;
    let mut left_out = secrets::leave_out_contents(event);
    let read = event.get("tool_name").and_then(Value::as_str) == Some("Read");
    let response = event
        .get_mut("tool_response")
        .and_then(Value::as_object_mut);
    let Some(response) = response else {
        return left_out;
    };
    left_out |= response.remove("originalFile").is_some();
    left_out |= response.remove("bashEditDiff").is_some();
    if read && let Some(file) = response.get_mut("file").and_then(Value::as_object_mut) {
        left_out |= file.remove("content").is_some();
        left_out |= file.remove("base64").is_some();
    }
    for stream in ["stdout", "stderr"] {
        if let Some(Value::String(text)) = response.get_mut(stream) {
            let start = tail_start(text);
            if start > 0 {
                text.drain(..start);
                left_out = true;
            }
        }
    }
    left_out
}

/// Lines of a command's output the log keeps, and the most bytes of them.
const KEEP_LINES: usize = 40;
const KEEP_BYTES: usize = 64 * 1024;

/// Where in `text` its kept tail starts: its last `KEEP_LINES` lines, at most its last `KEEP_BYTES`
/// bytes, on a character boundary. 0 when all of it stays.
fn tail_start(text: &str) -> usize {
    let body = text.strip_suffix('\n').unwrap_or(text);
    let mut start = 0;
    let mut rest = body;
    for _ in 0..KEEP_LINES {
        match rest.rfind('\n') {
            Some(i) => rest = &rest[..i],
            None => return cap(text, 0),
        }
        start = rest.len() + 1;
    }
    cap(text, start)
}

fn cap(text: &str, start: usize) -> usize {
    let mut start = start.max(text.len().saturating_sub(KEEP_BYTES));
    while !text.is_char_boundary(start) {
        start += 1;
    }
    start
}

/// How long a day's events stay in the log: a day's files go once the day is more than this before today.
pub const KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// The state a replay of the log made, beside the log `log` (danielrispler/plotkeeper#134).
pub fn state_file(log: &Path) -> PathBuf {
    log.with_file_name("studio-state.json")
}

/// Deletes the files of each day of the log `log`, its live file and its migrated part, once the day is more than
/// [`KEEP`] before `now`'s UTC day, `now` in Unix milliseconds, under the log's lock (spec #1072, "The prune"), and is
/// before the day of `read_to`, the day file the saved state on disk stops in: that state has not read the days from it
/// on (#1522). It moves no line, so the saved state's positions in the days it keeps stay good, and it never deletes the
/// state. Returns the files it deleted.
pub fn prune(log: &Path, now: u64, read_to: &str) -> io::Result<Vec<PathBuf>> {
    let Some((unread, _)) = day_of(read_to) else {
        return Ok(Vec::new());
    };
    let old = studio_workbench::clock::utc_date(now.saturating_sub(KEEP.as_millis() as u64));
    let cutoff = unread.min(old.as_str());
    let _held = hold(log, Duration::from_secs(60))?.ok_or(io::ErrorKind::TimedOut)?;
    let mut deleted = Vec::new();
    for file in day_files(log)? {
        let day = file
            .file_name()
            .and_then(|n| Some(day_of(n.to_str()?)?.0.to_owned()));
        if day.is_some_and(|day| day.as_str() < cutoff) {
            match fs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => deleted.push(file),
            }
        }
    }
    Ok(deleted)
}

/// The log from before the day files beside the log `log`: one file, `events.jsonl`, that the migration moves into the
/// day files (spec #1072, "The migration").
pub fn old_log(log: &Path) -> PathBuf {
    log.with_file_name("events.jsonl")
}

/// The old log once the migration set it aside in the log's folder `log`, where no writer appends to it and no reader
/// takes it, until its lines are in their days' migrated parts.
pub fn legacy_file(log: &Path) -> PathBuf {
    log.join("legacy.jsonl")
}

/// The migration's first step: moves the old log, [`old_log`], to [`legacy_file`] under the log's lock, which it waits
/// up to 60 s for, so a writer that held the lock wrote its line before the move, and every writer after it writes a
/// day file. A rename: it holds the lock for no longer than that.
pub fn set_aside(log: &Path) -> io::Result<()> {
    let _held = hold(log, Duration::from_secs(60))?.ok_or(io::ErrorKind::TimedOut)?;
    fs::create_dir_all(log)?;
    fs::rename(old_log(log), legacy_file(log))
}

/// The folder in the log's folder `log` where the migration's second step writes the migrated parts before they are
/// moved in; no day file's name, so no reader takes it.
pub fn staging_dir(log: &Path) -> PathBuf {
    log.join("migrating")
}

/// The migration's second step, with no lock: writes the lines of [`legacy_file`] into the migrated parts of their UTC
/// days, `YYYY-MM-DD.migrated.jsonl`, by each line's `studio_received_ms`, each line [`lighten`]ed; one
/// that does not parse and names a secret-named file is left out. A line with no time
/// goes with the line before it; those before the first dated line go to its day, or to `now`'s when none is dated.
/// A line dated before the line before it also goes with that line, so the parts keep the old log's order.
///
/// It writes every part in [`staging_dir`], emptied first, so a redone step gives the same parts; a day that already
/// has a migrated part, from an earlier migration of an old log a hook wrote again, gets that part's lines first, then
/// these. Nothing in the log changes until [`place_migrated`] moves the parts in, after the old log is deleted. No
/// writer appends to a migrated part, so live lines stay in the live files.
pub fn split_legacy(log: &Path, now: u64) -> io::Result<()> {
    use std::io::Write;
    let legacy = BufReader::new(fs::File::open(legacy_file(log))?);
    let staging = staging_dir(log);
    match fs::remove_dir_all(&staging) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => fs::create_dir(&staging)?,
    }
    let temp = staging.join(PART);
    let mut out = io::BufWriter::new(fs::File::create(&temp)?);
    let mut day: Option<String> = None;
    for line in legacy.split(b'\n') {
        let mut line = line?;
        let mut event = serde_json::from_slice::<serde_json::Value>(&line).ok();
        let at = (event.as_ref())
            .and_then(|e| e.get("studio_received_ms")?.as_u64())
            .map(studio_workbench::clock::utc_date);
        match (&day, at) {
            (Some(open), Some(at)) if at > *open => {
                staged(out, &temp, log, open)?;
                out = io::BufWriter::new(fs::File::create(&temp)?);
                day = Some(at);
            }
            (None, Some(at)) => day = Some(at),
            _ => {}
        }
        if let Some(event) = event.as_mut() {
            if lighten(event) {
                line = serde_json::to_vec(event)?;
            }
        } else if secrets::unread_names(&String::from_utf8_lossy(&line)) {
            continue;
        }
        line.push(b'\n');
        out.write_all(&line)?;
    }
    let day = day.unwrap_or_else(|| studio_workbench::clock::utc_date(now));
    staged(out, &temp, log, &day)
}

/// The file in [`staging_dir`] a day's lines are written in before they make its migrated part; no day file's name.
const PART: &str = "part.tmp";

/// Makes the lines `out` wrote, at `temp`, day `day`'s migrated part in [`staging_dir`], after the log's migrated part
/// of that day when it has one, once it is on disk.
fn staged(out: io::BufWriter<fs::File>, temp: &Path, log: &Path, day: &str) -> io::Result<()> {
    let file = out.into_inner().map_err(io::IntoInnerError::into_error)?;
    file.sync_all()?;
    drop(file);
    let name = format!("{day}{MIGRATED}");
    let part = staging_dir(log).join(&name);
    match fs::copy(log.join(&name), &part) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => fs::rename(temp, part),
        Err(e) => Err(e),
        Ok(_) => {
            let mut part = fs::OpenOptions::new().append(true).open(part)?;
            io::copy(&mut fs::File::open(temp)?, &mut part)?;
            part.sync_all()?;
            fs::remove_file(temp)
        }
    }
}

/// The migration's last step: moves each migrated part [`split_legacy`] wrote in [`staging_dir`] into the log `log`,
/// over that day's earlier part, which it holds, then deletes the folder. Stopped midway, it is run again: a part it
/// moved is no longer in the folder.
pub fn place_migrated(log: &Path) -> io::Result<()> {
    let staging = staging_dir(log);
    for entry in fs::read_dir(&staging)? {
        let name = entry?.file_name();
        fs::rename(staging.join(&name), log.join(&name))?;
    }
    fs::remove_dir(staging)
}

/// Notes in the drops file beside `log` that the hook dropped `event` at `at`, in Unix milliseconds,
/// with no lock and one small write.
pub fn drop_event(log: &Path, at: u64, event: &str) -> std::io::Result<()> {
    use std::io::Write;
    // The fields are space-separated, so none may hold whitespace.
    let plain = |text: &str| text.split_whitespace().collect::<Vec<_>>().join("_");
    let line = format!("{at} {}\n", plain(event));
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(drops_file(log))?;
    file.write_all(line.as_bytes())
}

/// What the hook knows of a session's latest turn, kept between its runs (danielrispler/Falinks#486): its prompt id, the
/// worktrees it recorded a start tree of, and whether it ended. It follows the core's turn rules
/// (danielrispler/Falinks#434, decisions 3 to 5).
#[derive(Debug, PartialEq)]
pub struct Turn {
    pub prompt_id: Option<String>,
    pub roots: Vec<String>,
    pub ended: bool,
    /// For a harness whose lines land in any order (`take_at`): when the turn's start was sent,
    /// and the end sent last that the hook took.
    pub from: Option<u64>,
    pub until: Option<u64>,
}

impl Default for Turn {
    fn default() -> Self {
        Turn {
            prompt_id: None,
            roots: Vec::new(),
            ended: true,
            from: None,
            until: None,
        }
    }
}

impl Turn {
    /// Takes an event `name` of the session's own agent with `prompt_id`; `idle` when it is Claude
    /// Code's idle notice or the shell's `INTERRUPTED` line. Returns the worktrees whose end tree
    /// to record, those of the turn it ends, and whether it is in a turn whose first touches
    /// record a start tree.
    pub fn take(&mut self, name: &str, prompt_id: Option<&str>, idle: bool) -> (Vec<String>, bool) {
        // The shell's line ends the turn it names, never one that started after it.
        if name == INTERRUPTED && self.prompt_id.as_deref() != prompt_id {
            return (Vec::new(), false);
        }
        let prompt = name == "UserPromptSubmit";
        let starts = !idle
            && prompt_id.is_some()
            && (self.prompt_id.as_deref() != prompt_id || prompt && self.ended);
        let keyed = self.prompt_id.is_some();
        let ends = !self.ended && (name == "Stop" || keyed && (idle || starts));
        let mut ended = Vec::new();
        if ends {
            ended = std::mem::take(&mut self.roots);
            self.ended = true;
        }
        if starts || prompt && self.ended {
            *self = Turn {
                prompt_id: prompt_id.map(Into::into),
                roots: Vec::new(),
                ended: name == "Stop",
                ..*self
            };
        }
        (ended, !self.ended && name != "Stop" && !idle)
    }

    /// As `take`, for an event sent at `sent` (Unix milliseconds) by a harness whose hooks run in
    /// parallel, so that its lines reach the hook in any order (OpenCode's, #717). An event sent
    /// before the turn the hook is in began, or a start sent before the last end the hook took, is
    /// of a turn already past, as is a call or an end sent in the millisecond the turn began: it
    /// returns `None` and leaves the turn as it is. Without `sent` it is `take`.
    pub fn take_at(
        &mut self,
        name: &str,
        prompt_id: Option<&str>,
        idle: bool,
        sent: Option<u64>,
    ) -> Option<(Vec<String>, bool)> {
        let Some(sent) = sent else {
            return Some(self.take(name, prompt_id, idle));
        };
        let start = name == "UserPromptSubmit";
        let before = |at: Option<u64>| at.is_some_and(|at| sent < at);
        // No turn's call or end comes in the millisecond it began: such a line is the last turn's.
        let at_start = self.from.is_some_and(|from| sent == from) && !start;
        if before(self.from) || at_start || start && before(self.until) {
            return None;
        }
        let (prompt, was_ended) = (self.prompt_id.clone(), self.ended);
        let taken = self.take(name, prompt_id, idle);
        if self.prompt_id != prompt || was_ended && !self.ended {
            self.from = Some(sent);
        }
        if name == "Stop" {
            self.until = self.until.max(Some(sent));
        }
        Some(taken)
    }
}

/// The root of the git worktree that holds `folder`, or its nearest existing parent, as `git`
/// spells it; `None` outside a worktree.
pub fn worktree_root(folder: &Path) -> Option<String> {
    let existing = folder.ancestors().find(|p| p.is_dir())?;
    git(existing, &["rev-parse", "--show-toplevel"], None)
        .map(|root| paths::read(&root, false).into_owned())
}

/// Whether the trees this process records still count: the hook gives them up when they run past
/// its budget, and their line is logged without them (#426 review).
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Open,
    Kept,
    Abandoned,
}

static FATE: Mutex<Fate> = Mutex::new(Fate::Open);

/// A poisoned lock is read as it is. That is safe: `Fate` is one `Copy` value set by a single assignment, so a panic
/// while the lock is held cannot leave it half written. The hook is a short-lived process of its own, which the
/// server's panic hook does not cover (spec danielrispler/plotkeeper#548).
fn fate() -> std::sync::MutexGuard<'static, Fate> {
    FATE.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Gives up the trees this process is still recording: its `git` calls are killed, and `trees`
/// keeps no record of them, so the turn's next touch of their worktrees records them again.
/// `false` when `trees` has already kept its record, which then lands in a moment.
pub fn abandon_trees() -> bool {
    let mut fate = fate();
    if *fate == Fate::Kept {
        return false;
    }
    *fate = Fate::Abandoned;
    true
}

/// Whether the trees were given up (`abandon_trees`).
fn abandoned() -> bool {
    *fate() == Fate::Abandoned
}

/// Whether `trees` may keep its record: the trees were not given up, and now never will be.
fn keep_trees() -> bool {
    let mut fate = fate();
    if *fate == Fate::Abandoned {
        return false;
    }
    *fate = Fate::Kept;
    true
}

/// The most untracked files, and bytes of them, that a tree is recorded with: past either, hashing
/// them costs more than a hook may (#141).
pub const MAX_UNTRACKED_FILES: usize = 10_000;
pub const MAX_UNTRACKED_BYTES: u64 = 256 << 20;

/// How long one of the hook's `git` calls may run before it is killed (#141).
const GIT_TIMEOUT: Duration = Duration::from_secs(20);

/// The root of the git worktree that holds `folder`, or its nearest existing parent, and the git
/// tree of its files as they are now, untracked ones included and ignored ones not (danielrispler/Falinks#486). `None`
/// outside a worktree or when `git` fails. It writes the tree through a throwaway index, so the
/// working tree, the real index and `git status` stay as they were. A secret-named file that `HEAD` does not hold as it
/// is has a stand-in there, [`secrets::STAND_IN`]: git never reads its text, so no object of the tree has it.
pub fn record_tree(folder: &Path) -> Option<(String, String)> {
    record_tree_within(folder, MAX_UNTRACKED_FILES, MAX_UNTRACKED_BYTES)
}

/// `record_tree`, which gives up, and says so on stderr, when the worktree holds more than `files`
/// untracked files or `bytes` of them.
pub fn record_tree_within(folder: &Path, files: usize, bytes: u64) -> Option<(String, String)> {
    let root = worktree_root(folder)?;
    let index = git(
        Path::new(&root),
        &["rev-parse", "--git-path", "index"],
        None,
    )?;
    // One per call: Studio records trees from several threads at once.
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let scratch = env::temp_dir().join(format!("plotkeeper-hook-{}-{call}.index", process::id()));
    // A copy of the real index keeps git's stat cache, so only changed files are hashed again.
    // Without the copy, `add` builds the index from scratch, only slower.
    // The copy keeps the index's mtime too, as git's racy-clean check reads it: an entry no older
    // than the index is hashed again. With a fresh mtime, a same-size edit in the second of the last
    // `add` would look clean and drop out of the tree (PR #926; macOS's copy keeps it, Linux's not).
    let real = Path::new(&root).join(index);
    if fs::copy(&real, &scratch).is_ok() {
        let mtime = fs::metadata(&real).and_then(|m| m.modified());
        let copy = fs::File::options().write(true).open(&scratch);
        if let (Ok(mtime), Ok(copy)) = (mtime, copy) {
            // Best effort: without it, `add` only trusts more of the stat cache.
            copy.set_modified(mtime).ok();
        }
    }
    let tree = write_tree(Path::new(&root), &scratch, files, bytes);
    // Best effort: a file already gone is fine.
    fs::remove_file(&scratch).ok();
    // A killed `add` leaves its lock behind.
    // Best effort: a file already gone is fine.
    fs::remove_file(scratch.with_extension("index.lock")).ok();
    Some((root, tree?))
}

/// The tree of the worktree `root`'s files, written through the index `scratch`, a copy of its own, within
/// `record_tree_within`'s caps. `git add -A` leaves out every secret name, so a file made while this runs is not read
/// either. Each such file is then set by its own path: a stand-in for a secret-named one that `HEAD` does not hold as it is,
/// its text for the rest. `None` when any step fails, so that no tree is written.
fn write_tree(root: &Path, scratch: &Path, files: usize, bytes: u64) -> Option<String> {
    // Staged versions go: from here on the index holds of these names what `HEAD` does, and nothing with no commit yet.
    // The first of the two fails when there is one; it is the faster.
    let same = ["diff", "--cached", "--quiet", "--no-ext-diff"];
    if named(root, scratch, &same).is_none() {
        named(root, scratch, &["reset", "-q"])?;
    }
    let untracked = match untracked_within(root, scratch, files, bytes) {
        Ok(named) => named,
        Err(why) => {
            studio_workbench::debug_trace(&format!("untracked_within FAILED {why}"));
            eprintln!("plotkeeper-hook: no tree of {}: {why}", root.display());
            return None;
        }
    };
    let changed = [
        "diff",
        "--raw",
        "--no-abbrev",
        "-z",
        "--no-renames",
        "--no-ext-diff",
    ];
    let changed = named(root, scratch, &changed)?;
    let mut left_out = b":/\0".to_vec();
    for spec in secrets::pathspecs("top,exclude") {
        left_out.extend(format!("{spec}\0").into_bytes());
    }
    let add = ["add", "-A", "--pathspec-from-file=-", "--pathspec-file-nul"];
    git_with(root, &add, Some(scratch), Some(&left_out))?;

    let (mut entries, mut hidden, mut kept) = (Vec::new(), Vec::new(), String::new());
    let mut set = |path: String, in_head: bool| {
        let secret = secrets::secret_named(&path);
        if secret.is_none() || in_head && secret == Some(secrets::Secret::UntilCommitted) {
            kept.extend([path.as_str(), "\0"]);
        } else {
            hidden.push(path);
        }
    };
    // `:mode mode id id status NUL path NUL`; a deleted file's new mode and id are zeros, which take it off the index.
    let mut fields = changed.split('\0').filter(|f| !f.is_empty());
    while let (Some(change), Some(path)) = (fields.next(), fields.next()) {
        match change.split(' ').collect::<Vec<_>>()[..] {
            [_, mode, _, id, "D"] => {
                entries.extend(format!("{mode} {id}\t{path}\0").into_bytes());
            }
            // New to the index too: `git add -N` named it.
            [.., "A"] => set(path.to_owned(), false),
            _ => set(path.to_owned(), true),
        }
    }
    for path in untracked {
        set(path, false);
    }
    if !hidden.is_empty() {
        // One file per stand-in, so that one `git` writes them all.
        let texts = scratch.with_extension("stand-ins");
        fs::create_dir(&texts).ok()?;
        let ids = stand_ins(root, &hidden, &texts);
        // Best effort: a file already gone is fine.
        fs::remove_dir_all(&texts).ok();
        for (id, path) in ids?.iter().zip(&hidden) {
            entries.extend(format!("100644 {id}\t{path}\0").into_bytes());
        }
    }
    if !entries.is_empty() {
        let update = ["update-index", "-z", "--index-info"];
        git_with(root, &update, Some(scratch), Some(&entries))?;
    }
    if !kept.is_empty() {
        // Unlike `add`, it takes a path for that one file, never for the files of a folder now in its place.
        let update = [
            "update-index",
            "--add",
            "--replace",
            "--remove",
            "-z",
            "--stdin",
        ];
        git_with(root, &update, Some(scratch), Some(kept.as_bytes()))?;
    }
    git(root, &["write-tree"], Some(scratch))
}

/// `git`'s output for `args` on the index `scratch`, over the paths with a secret name.
fn named(root: &Path, scratch: &Path, args: &[&str]) -> Option<String> {
    let specs: Vec<String> = secrets::pathspecs("top").collect();
    let args: Vec<&str> = (args.iter().copied())
        .chain(["--"])
        .chain(specs.iter().map(String::as_str))
        .collect();
    git(root, &args, Some(scratch))
}

/// Writes a stand-in for each of `paths` as an object of the repository at `root`, through files in the folder `texts`;
/// their ids, in order.
fn stand_ins(root: &Path, paths: &[String], texts: &Path) -> Option<Vec<String>> {
    let mut files = String::new();
    for (i, path) in paths.iter().enumerate() {
        let meta = fs::symlink_metadata(root.join(path)).ok();
        let size = meta.as_ref().map_or(0, fs::Metadata::len);
        let changed = (meta.and_then(|m| m.modified().ok()))
            .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |at| at.as_nanos());
        let file = texts.join(i.to_string());
        let text = format!("{}\nsize {size}\nchanged {changed}\n", secrets::STAND_IN);
        fs::write(&file, text).ok()?;
        files.push_str(file.to_str()?);
        files.push('\n');
    }
    let hash = ["hash-object", "-w", "--no-filters", "--stdin-paths"];
    let ids = git_with(root, &hash, None, Some(files.as_bytes()))?;
    let ids: Vec<String> = ids.lines().map(Into::into).collect();
    (ids.len() == paths.len()).then_some(ids)
}

/// Those with a secret name among the files under the worktree `root` that the index `scratch` does not hold and git does not
/// ignore, when all of these are at most `files` files and `bytes` bytes. It stops listing them at the first cap they pass,
/// so a huge untracked directory costs no more than the caps.
fn untracked_within(
    root: &Path,
    scratch: &Path,
    files: usize,
    bytes: u64,
) -> Result<Vec<String>, String> {
    let args = ["ls-files", "-z", "--others", "--exclude-standard"];
    let mut child = command(root, &args, Some(scratch))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("git ls-files: {e}"))?;
    let stdout = child.stdout.take().ok_or("git ls-files: no output")?;
    // Read on a thread, so the deadline holds even while git prints nothing.
    let (paths, listed) = mpsc::channel();
    thread::spawn(move || {
        for path in utf8_paths(BufReader::new(stdout)) {
            if paths.send(path).is_err() {
                break;
            }
        }
    });
    let deadline = Instant::now() + GIT_TIMEOUT;
    let (mut count, mut size) = (0, 0);
    let mut named = Vec::new();
    let passed = loop {
        let path = match listed.recv_timeout(Duration::from_millis(20)) {
            Ok(path) => path,
            Err(RecvTimeoutError::Disconnected) => break None,
            Err(RecvTimeoutError::Timeout) if abandoned() => break Some("given up".into()),
            Err(RecvTimeoutError::Timeout) if Instant::now() > deadline => {
                break Some(format!(
                    "listing its untracked files took over {GIT_TIMEOUT:?}"
                ));
            }
            Err(RecvTimeoutError::Timeout) => continue,
        };
        count += 1;
        size += fs::symlink_metadata(root.join(&path)).map_or(0, |m| m.len());
        if count > files {
            break Some(format!("more than {files} untracked files"));
        }
        if size > bytes {
            break Some(format!("more than {bytes} bytes of untracked files"));
        }
        if secrets::name_matches(&path) {
            if path.contains(char::REPLACEMENT_CHARACTER) {
                break Some("a secret-named file's path is not UTF-8".into());
            }
            named.push(path);
        }
    };
    if let Some(why) = passed {
        // The child may have exited already.
        child.kill().ok();
        // Only reaps the child; its exit status is not used.
        child.wait().ok();
        return Err(why);
    }
    let status = child.wait().map_err(|e| format!("git ls-files: {e}"))?;
    status
        .success()
        .then_some(named)
        .ok_or_else(|| "git ls-files failed".into())
}

/// The names in `git ls-files -z` output, as text. A name that is not UTF-8 is skipped, so it counts for nothing and
/// costs nothing: `git` gives a name as bytes, and only Unix can turn those into a path without text. A secret-named one
/// is not skipped, so that its text is not kept unseen: it comes with replacement characters.
fn utf8_paths(listing: impl BufRead) -> impl Iterator<Item = String> {
    listing
        .split(b'\0')
        .map_while(Result::ok)
        .filter_map(|name| match String::from_utf8(name) {
            Ok(name) => Some(name),
            Err(e) => {
                let name = String::from_utf8_lossy(e.as_bytes()).into_owned();
                secrets::secret_named(&name).map(|_| name)
            }
        })
}

/// The hook's `git` in `folder`, with `index` as its index when given. It takes no optional locks,
/// so it never holds up the agent's own `git` commands, and never starts auto maintenance, whose
/// repacks stacked up by the dozen in #141.
fn command(folder: &Path, args: &[&str], index: Option<&Path>) -> Command {
    let quiet = ["-c", "maintenance.auto=false", "-c", "gc.auto=0"];
    let mut command = studio_workbench::run::git_args(folder, &[&quiet, args].concat());
    if let Some(index) = index {
        command.env("GIT_INDEX_FILE", index);
    }
    command
}

/// `git`'s trimmed output in `folder`, with `index` as its index when given, or `None` when it
/// fails or runs past `GIT_TIMEOUT`, when it is killed.
fn git(folder: &Path, args: &[&str], index: Option<&Path>) -> Option<String> {
    git_with(folder, args, index, None)
}

/// [`git`], with `input` on its stdin when given.
fn git_with(
    folder: &Path,
    args: &[&str],
    index: Option<&Path>,
    input: Option<&[u8]>,
) -> Option<String> {
    if abandoned() {
        return None;
    }
    use studio_workbench::run::{RunError, run_until_unless};
    let mut command = command(folder, args, index);
    let t0 = Instant::now();
    let ran = run_until_unless(&mut command, input, GIT_TIMEOUT, &abandoned);
    {
        let how = match &ran {
            Ok(o) => format!("ok out={}b err={:?}", o.stdout.len(), String::from_utf8_lossy(&o.stderr)),
            Err(RunError::Failed(o)) => format!("FAILED {:?} code={:?} out={:?} err={:?}", o.status, o.status.code(), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
            Err(e) => format!("FAILED {e:?}"),
        };
        studio_workbench::debug_trace(&format!("git {:?} {}ms {how}", args.iter().take(5).collect::<Vec<_>>(), t0.elapsed().as_millis()));
    }
    if matches!(ran, Err(RunError::TimedOut(_))) && !abandoned() {
        let args = args.join(" ");
        eprintln!(
            "plotkeeper-hook: git {args} in {} ran over {GIT_TIMEOUT:?}",
            folder.display()
        );
    }
    let out = String::from_utf8(ran.ok()?.stdout).ok()?;
    Some(out.trim_end().to_owned())
}

/// The roots of the worktrees `git worktree list` gives for the repository that holds `folder`, as
/// it spells them; empty outside a repository.
fn listed_worktrees(folder: &Path) -> Vec<String> {
    let Some(existing) = folder.ancestors().find(|p| p.is_dir()) else {
        return Vec::new();
    };
    let list = git(existing, &["worktree", "list", "--porcelain"], None).unwrap_or_default();
    let roots = list
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "));
    roots
        .map(|root| paths::read(root, false).into_owned())
        .collect()
}

/// Whether `root` holds `path`: the path is the root or lies below it, on a path boundary.
fn holds(root: &str, path: &str) -> bool {
    paths::inside(path, root).is_some()
}

/// The absolute paths a Bash command names. A drive-letter cwd identifies Git Bash drive mounts.
pub fn named_paths<'a>(command: &'a str, cwd: &str) -> Vec<std::borrow::Cow<'a, str>> {
    let windows_line = paths::drive(cwd);
    let separators = |c: char| c.is_whitespace() || "\"'`;&|<>()=,{}$*?[]".contains(c);
    let mut paths = Vec::new();
    for mut word in command.split(separators) {
        while !word.is_empty() {
            // A colon separates paths unless it belongs to the drive at the start of this one.
            let after_drive = if paths::drive(word) { 2 } else { 0 };
            let end = word[after_drive..].find(':').map(|i| after_drive + i);
            let token = &word[..end.unwrap_or(word.len())];
            if paths::absolute(token) && token.len() > 1 {
                paths.push(paths::read(token, windows_line));
            }
            let Some(end) = end else { break };
            word = &word[end + 1..];
        }
    }
    paths
}

/// `path` with its nearest existing folder spelled as `git` spells it, and that folder.
fn spelled(path: &Path) -> Option<(String, PathBuf)> {
    let existing = path.ancestors().find(|p| p.is_dir())?;
    let real = existing.canonicalize().ok()?;
    let rest = path.strip_prefix(existing).ok()?;
    let full = real.join(rest);
    Some((
        paths::read(full.to_str()?, false).into_owned(),
        PathBuf::from(paths::read(real.to_str()?, false).as_ref()),
    ))
}

/// The worktree roots the folders and paths a call names touch (danielrispler/plotkeeper#202). A
/// path counts for the deepest listed root that holds it. The lists come from `git worktree list`
/// at the first path of a repository the call names, so a worktree an earlier command made is
/// found. A path in the folder of a worktree that is no longer listed, which `known` remembers
/// from earlier lists or which sits in a `worktrees` folder, gives no root.
struct Named<'a> {
    lists: Vec<Vec<String>>,
    known: &'a mut Vec<String>,
}

impl Named<'_> {
    fn root(&mut self, path: &Path) -> Option<String> {
        let (at, existing) = spelled(path)?;
        // A path whose nearest folder is a `worktrees` folder is a worktree to be made or one removed.
        let below = existing
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| {
                n == "worktrees" || paths::drive(&at) && n.eq_ignore_ascii_case("worktrees")
            })
            && existing != Path::new(&at);
        // A root the hook already knows holds the path, with no worktree made between: no listing.
        let known = self.known.iter().filter(|r| holds(r, &at));
        if let Some(deepest) = known.max_by_key(|r| r.len()).filter(|_| !below) {
            if !Path::new(deepest).join(".git").exists() {
                return None;
            }
            let mut ancestors = existing
                .ancestors()
                .filter_map(Path::to_str)
                .take_while(|p| holds(deepest, p));
            let new_root = |p: &str| {
                !self.known.iter().any(|r| paths::same(r, p)) && Path::new(p).join(".git").exists()
            };
            if !ancestors.any(new_root) {
                return Some(deepest.clone());
            }
        }
        let held = |list: &Vec<String>| list.iter().any(|r| holds(r, &at));
        let index = match self.lists.iter().position(held) {
            Some(index) => index,
            None => {
                let mut list = listed_worktrees(&existing);
                for root in &mut list {
                    if let Some(known) = self.known.iter().find(|r| paths::same(r, root)) {
                        root.clone_from(known);
                    } else {
                        self.known.push(root.clone());
                    }
                }
                self.lists.push(list);
                self.lists.len() - 1
            }
        };
        let list = &self.lists[index];
        let root = list
            .iter()
            .filter(|r| holds(r, &at))
            .max_by_key(|r| r.len())?;
        let gone = |r: &&String| !list.contains(r) && holds(r, &at) && r.len() > root.len();
        let removed = self.known.iter().any(|r| gone(&r));
        (!removed && !below).then(|| root.clone())
    }
}

/// The line the studio's shell appends for a turn Daniel interrupted, which fires no `Stop`: as
/// `studio_core::INTERRUPTED`. The shell runs `trees` on it, so it carries that turn's end trees.
pub const INTERRUPTED: &str = "StudioInterrupted";

/// Adds to `event` the trees of the turn it ends, `studio_turn_end`, and of the worktrees its turn
/// touches first with it, `studio_turn_start`, each by worktree root. Like the core, it takes an
/// event's folder and an `Edit` or `Write` path as what it touches (danielrispler/Falinks#434,
/// decision 9). A worker's event takes trees for the turn that spawned it, the turn the hook is in at
/// its first event (danielrispler/plotkeeper#142): a start at its first touch of a worktree that turn
/// has none of, and an end of each worktree it touched at the later of that turn's end and its own
/// stop. What it knows of the turn and its workers is kept in `turns/` in the data directory `data`,
/// until the session ends or, if its end never comes, for 7 days.
/// Codex's, Cursor's, OpenCode's, Qwen Code's, Cline's, Copilot's and agy's turns are mapped by their lines in Claude
/// Code's names (#426, #717, #857, #859, #860, #861); another agent's line records none, though its payload may be
/// Claude-shaped (#359).
/// For an OpenCode or agy line it returns the lock of the session's record in `turns/`, still held, for the line's
/// append to hold until it is in the log (#744): the hook takes a session's OpenCode or agy lines in any
/// order, and the core must read them in the order the hook took them.
pub fn trees(
    event: &mut serde_json::Map<String, serde_json::Value>,
    data: &Path,
) -> Result<Option<fs::File>, Box<dyn std::error::Error>> {
    let agent = event.get("studio_agent").and_then(|a| a.as_str());
    let mut shaped = match agent {
        None | Some("claude") => return claude_trees(event, data).map(|_| None),
        Some("codex") => codex_shaped(event),
        Some("qwen") => qwen_shaped(event),
        Some("cline") => cline_shaped(event),
        Some("copilot") => copilot_shaped(event),
        Some("cursor") => cursor_shaped(event),
        Some("opencode") => opencode_shaped(event),
        Some("agy") => agy_shaped(event),
        Some(_) => return Ok(None),
    };
    // A line that is no event of a turn takes no trees.
    if shaped.get("hook_event_name").and_then(|n| n.as_str()) == Some("StudioIgnored") {
        return Ok(None);
    }
    let late_lines = matches!(agent, Some("opencode" | "agy"));
    let held = claude_trees(&mut shaped, data)?.filter(|_| late_lines);
    for key in [
        "studio_touched_roots",
        "studio_turn_end",
        "studio_turn_start",
        LATE,
    ] {
        if let Some(value) = shaped.remove(key) {
            event.insert(key.into(), value);
        }
    }
    Ok(held)
}

/// The field `true` on a line whose turn was already past when the hook took it (`Turn::take_at`),
/// so the core takes no turn end from it (#744).
pub const LATE: &str = "studio_late";

type Line = serde_json::Map<String, serde_json::Value>;

/// The first file a patch in `apply_patch`'s grammar names (`*** Update File: <path>`).
// The patch reading copies `patched_file` in core/src/codex.rs, as the hook does not depend on core.
// shortcut: a patch that changes several files is taken as touching its first.
fn patched_file(patch: &str) -> Option<&str> {
    patch.lines().find_map(secrets::patched)
}

/// Makes `shaped` an `Edit` of `file`, a path from the folder `cwd` the call ran in.
fn edit_of(shaped: &mut Line, cwd: &str, file: Option<&str>) {
    let file = file.map(|f| Path::new(cwd).join(f).to_string_lossy().into_owned());
    shaped.insert("tool_name".into(), "Edit".into());
    shaped.insert(
        "tool_input".into(),
        serde_json::json!({ "file_path": file }),
    );
}

/// Codex line `event` in the names `claude_trees` reads: its turn's `turn_id` is the prompt id, an
/// `Interrupt` ends its turn as the studio's `INTERRUPTED` line does, and an `apply_patch` edits the
/// first file its patch names (as `studio_core`'s Codex adapter reads it).
// shortcut: Codex runs its hooks with `"async": true` (plugin-codex/hooks.json), so the `PreToolUse`
// of a call that first touches a worktree other than the session's folder may record its start tree
// after the call changed it, and the turn loses that change.
fn codex_shaped(event: &Line) -> Line {
    use serde_json::Value;
    let mut shaped = event.clone();
    shaped.remove("studio_agent");
    if let Some(turn) = event.get("turn_id") {
        shaped.insert("prompt_id".into(), turn.clone());
    }
    if event.get("hook_event_name").and_then(Value::as_str) == Some("Interrupt") {
        shaped.insert("hook_event_name".into(), INTERRUPTED.into());
    }
    if event.get("tool_name").and_then(Value::as_str) == Some("apply_patch") {
        let patch = event.get("tool_input").and_then(|i| i["command"].as_str());
        let cwd = event.get("cwd").and_then(Value::as_str).unwrap_or_default();
        edit_of(&mut shaped, cwd, patch.and_then(patched_file));
    }
    shaped
}

/// Qwen Code line `event` in the names `claude_trees` reads: its payloads are Claude-shaped, with a
/// `prompt_id` and `cwd` on every event; `write_file` and `edit` edit their `file_path`, and
/// `run_shell_command` is a command.
// The tool names copy `kind` in core/src/qwen.rs, as the hook does not depend on core.
fn qwen_shaped(event: &Line) -> Line {
    use serde_json::Value;
    let mut shaped = event.clone();
    shaped.remove("studio_agent");
    match event.get("tool_name").and_then(Value::as_str) {
        Some("write_file" | "edit") => {
            shaped.insert("tool_name".into(), "Edit".into());
        }
        Some("run_shell_command") => {
            shaped.insert("tool_name".into(), "Bash".into());
        }
        _ => {}
    }
    shaped
}

/// Cline line `event` in the names `claude_trees` reads: a run is a turn, its `run_id` the prompt id, and its
/// plugin's `toolStarted` is a call's start (Cline runs every `beforeTool` of a batch before any of its tools, so
/// that is no start), `afterTool` its end; `editor` and `apply_patch` edit the file they name and `run_commands`
/// runs commands. A subagent's run, one with a `parent_agent_id`, is a worker of the turn, whose end ends it.
// The tool names copy `kind` in core/src/cline.rs, as the hook does not depend on core.
// shortcut: `apply_patch` is taken as editing the first file its patch names, and Cline's relative paths as from the
// run's folder.
// shortcut: no real run of Cline's subagents was recorded, so their mapping is unchecked.
fn cline_shaped(event: &Line) -> Line {
    use serde_json::Value;
    let text = |key: &str| event.get(key).and_then(Value::as_str);
    let mut shaped = event.clone();
    shaped.remove("studio_agent");
    let subagent = text("parent_agent_id").is_some();
    // Every Cline line names its agent, but only a subagent is a worker.
    if !subagent {
        shaped.remove("agent_id");
    }
    if let Some(run) = text("run_id") {
        shaped.insert("prompt_id".into(), run.into());
    }
    let name = match text("hook_event_name").unwrap_or_default() {
        // The subagent's run starts no turn of the session's.
        "beforeRun" if !subagent => "UserPromptSubmit",
        "afterRun" if subagent => "SubagentStop",
        "afterRun" => "Stop",
        "toolStarted" => "PreToolUse",
        "afterTool" => "PostToolUse",
        // `beforeTool` is no call's start; the rest are no turn's events.
        _ => "StudioIgnored",
    };
    shaped.insert("hook_event_name".into(), name.into());
    let input = event.get("tool_input");
    let cwd = text("cwd").unwrap_or_default();
    match text("tool_name") {
        Some("editor") => edit_of(&mut shaped, cwd, input.and_then(|i| i["path"].as_str())),
        Some("apply_patch") => {
            let patch = input.and_then(|i| i["input"].as_str().or(i.as_str()));
            edit_of(&mut shaped, cwd, patch.and_then(patched_file));
        }
        // Its commands are a list, read as one command a line.
        Some("run_commands") => {
            let commands = input.and_then(|i| i["commands"].as_array());
            let lines: Vec<&str> = (commands.into_iter().flatten())
                .filter_map(Value::as_str)
                .collect();
            shaped.insert("tool_name".into(), "Bash".into());
            shaped.insert(
                "tool_input".into(),
                serde_json::json!({ "command": lines.join("\n") }),
            );
        }
        _ => {}
    }
    shaped
}

/// Copilot line `event` in the names `claude_trees` reads, in either casing (CLI: camelCase `sessionId`,
/// `toolName`, `toolArgs` and the event the entry names in `studio_event`; VS Code: snake_case with a PascalCase
/// `hook_event_name`). Copilot sends no turn id, so a turn runs from its prompt to its stop and its prompt id is
/// the prompt's `timestamp`: its other lines carry none, and a call is the turn's by arriving in it. `edit`,
/// `create`, `apply_patch` and VS Code's `insert_edit_into_file` edit the file they name (`path`, `file_path`,
/// `filePath`, or the patch's first), `bash` and `run_in_terminal` run commands.
// The tool names copy `kind` in core/src/copilot.rs, as the hook does not depend on core.
// shortcut: `apply_patch` is taken as editing the first file its patch names, and a relative path as from the
// line's folder.
fn copilot_shaped(event: &Line) -> Line {
    use serde_json::Value;
    let text = |key: &str| event.get(key).and_then(Value::as_str);
    let mut shaped = event.clone();
    shaped.remove("studio_agent");
    if let Some(session) = text("sessionId") {
        shaped.insert("session_id".into(), session.into());
    }
    let name = match text("hook_event_name")
        .or(text("studio_event"))
        .unwrap_or_default()
    {
        "sessionStart" | "SessionStart" => "SessionStart",
        "sessionEnd" | "SessionEnd" => "SessionEnd",
        "userPromptSubmitted" | "UserPromptSubmit" => "UserPromptSubmit",
        "agentStop" | "Stop" => "Stop",
        "preToolUse" | "PreToolUse" => "PreToolUse",
        "postToolUse" | "postToolUseFailure" | "PostToolUse" | "PostToolUseFailure" => {
            "PostToolUse"
        }
        _ => "StudioIgnored",
    };
    shaped.insert("hook_event_name".into(), name.into());
    if name == "UserPromptSubmit" {
        let at = event.get("timestamp");
        if let Some(id) =
            at.and_then(|t| t.as_str().map(Into::into).or_else(|| Some(t.to_string())))
        {
            shaped.insert("prompt_id".into(), id.into());
        }
    }
    // The CLI's arguments are an object, or a JSON string, or a patch's text; VS Code's are `tool_input`.
    let args = event.get("tool_input").or(event.get("toolArgs"));
    let input = match args {
        Some(Value::String(text)) => {
            serde_json::from_str(text).unwrap_or_else(|_| text.clone().into())
        }
        Some(other) => other.clone(),
        None => Value::Null,
    };
    let cwd = text("cwd").unwrap_or_default();
    let tool = text("tool_name").or(text("toolName"));
    match tool {
        Some("edit" | "create" | "apply_patch" | "insert_edit_into_file") => {
            let named = ["path", "file_path", "filePath"]
                .iter()
                .find_map(|k| input[k].as_str());
            let file = named.or(input.as_str().and_then(patched_file));
            edit_of(&mut shaped, cwd, file);
        }
        Some("bash" | "run_in_terminal") => {
            shaped.insert("tool_name".into(), "Bash".into());
            shaped.insert("tool_input".into(), input);
        }
        _ => {}
    }
    shaped
}

/// Cursor line `event` in the names `claude_trees` reads: its `conversation_id` is the session, its
/// `generation_id` the prompt id, an event with no folder works in its first workspace root, and a
/// `Write` or `Delete` edits its file and a `Shell` call runs its command, in the folder it names.
// The tool names copy `tool` in core/src/cursor.rs, as the hook does not depend on core.
fn cursor_shaped(event: &Line) -> Line {
    use serde_json::Value;
    let text = |key: &str| event.get(key).and_then(Value::as_str);
    let mut shaped = event.clone();
    shaped.remove("studio_agent");
    let name = match text("hook_event_name").unwrap_or_default() {
        "sessionStart" => "SessionStart",
        "sessionEnd" => "SessionEnd",
        "beforeSubmitPrompt" => "UserPromptSubmit",
        "stop" => "Stop",
        "postToolUse" | "postToolUseFailure" => "PostToolUse",
        other => other,
    };
    shaped.insert("hook_event_name".into(), name.into());
    if let Some(session) = event.get("conversation_id") {
        shaped.insert("session_id".into(), session.clone());
    }
    if let Some(generation) = text("generation_id").filter(|g| !g.is_empty()) {
        shaped.insert("prompt_id".into(), generation.into());
    }
    let windows_line = event.get("studio_windows") == Some(&Value::Bool(true));
    let roots = event.get("workspace_roots").and_then(Value::as_array);
    let roots: Vec<_> = (roots.into_iter().flatten())
        .filter_map(|root| Some(paths::read(root.as_str()?, windows_line)))
        .collect();
    let root = roots.first().map(AsRef::as_ref);
    // A `Shell` call names the folder it ran in, which may lie outside every root.
    let ran_in = (text("tool_name") == Some("Shell"))
        .then(|| event.get("tool_input")?.get("cwd")?.as_str())
        .flatten();
    let cwd = ran_in.filter(|c| !c.is_empty());
    if let Some(cwd) = cwd.or(text("cwd").filter(|c| !c.is_empty())).or(root) {
        shaped.insert("cwd".into(), paths::read(cwd, windows_line).into());
    }
    // Cursor sends no event before a call, only `postToolUse` after it, so a worktree's first touch
    // would record its start tree after the call changed it: the turn's start takes the trees of
    // every workspace root.
    // shortcut: a worktree outside every root still records its start after its first call, so a file
    // its first call changes is lost. Cursor's events before a call (`preToolUse`,
    // `beforeShellExecution`) are permission hooks, not wired: Cursor blocks the call when one replies
    // with nothing (docs/studio/plugin.md).
    if name == "UserPromptSubmit" {
        let roots: Vec<&str> = roots.iter().map(AsRef::as_ref).collect();
        shaped.insert("studio_turn_roots".into(), roots.into());
    }
    let tool = match text("tool_name") {
        Some("Write" | "Delete") => Some("Edit"),
        Some("Shell") => Some("Bash"),
        _ => None,
    };
    if let Some(tool) = tool {
        shaped.insert("tool_name".into(), tool.into());
    }
    // A `Delete` may name its file by `path`.
    if tool == Some("Edit")
        && let Some(input) = shaped.get_mut("tool_input").and_then(Value::as_object_mut)
        && !input.contains_key("file_path")
        && let Some(path) = input.get("path").cloned()
    {
        input.insert("file_path".into(), path);
    }
    shaped
}

/// OpenCode line `event` in the names `claude_trees` reads: a prompt or a wake-up starts a turn, a
/// call's start and end are its steps, a `write`, `edit` or `patch` edits its `path`, which is relative
/// to the session's folder, and a `shell` call runs its command. A run's end ends the turn, or with a
/// `subagent_session_id` that subagent's run, whose lines are a worker's. The plugin spawns one hook an
/// event, all in parallel, so the lines land in any order: each carries when the plugin sent it
/// (`sent_ms`, else when the hook got it), by which `Turn::take_at` leaves out a line of a turn past.
// The tool names copy `kind` in core/src/opencode.rs, as the hook does not depend on core.
// shortcut: OpenCode does not wait for its hooks, so a call's start may record the start tree of a
// worktree other than the session folder's after the call changed it, as with Codex's async hooks.
fn opencode_shaped(event: &Line) -> Line {
    use serde_json::Value;
    let text = |key: &str| event.get(key).and_then(Value::as_str);
    let mut shaped = event.clone();
    shaped.remove("studio_agent");
    let sent = event.get("sent_ms").or(event.get("studio_received_ms"));
    let sent = sent.and_then(Value::as_u64);
    if let Some(sent) = sent {
        shaped.insert("studio_sent_ms".into(), sent.into());
    }
    let subagent = text("subagent_session_id");
    if let Some(subagent) = subagent {
        shaped.insert("agent_id".into(), subagent.into());
    }
    let name = match text("hook_event_name").unwrap_or_default() {
        "session.prompt" => "UserPromptSubmit",
        "session.execution.started" => {
            // A wake-up has no prompt id, but starts a turn of its own: it gets one by when it was sent.
            let id = format!("wake-up {}", sent.unwrap_or_default());
            shaped.insert("prompt_id".into(), id.into());
            "UserPromptSubmit"
        }
        "session.execution.succeeded"
        | "session.execution.failed"
        | "session.execution.interrupted" => {
            if subagent.is_some() {
                "SubagentStop"
            } else {
                "Stop"
            }
        }
        "tool.execute.before" => "PreToolUse",
        "tool.execute.after" => "PostToolUse",
        other => other,
    };
    shaped.insert("hook_event_name".into(), name.into());
    let input = event.get("tool_input");
    match text("tool_name") {
        Some("write" | "edit" | "patch") => {
            let cwd = text("cwd").unwrap_or_default();
            edit_of(&mut shaped, cwd, input.and_then(|i| i["path"].as_str()));
        }
        Some("shell") => {
            shaped.insert("tool_name".into(), "Bash".into());
        }
        _ => {}
    }
    shaped
}

/// agy line `event` in the names `claude_trees` reads (#861): its `conversationId` is the session. agy
/// has no prompt event and no turn id, so a turn starts at a `PreInvocation` whose `invocationNum` is
/// 0, a wake-up's as a prompt's, and its prompt id is that event's `initialNumSteps`; `Stop` ends it,
/// and the other invocations are no turn's events. agy's wrapper backgrounds each hook, so its lines
/// reach the hook in any order: each is sent at the hook's own start (`studio_received_ms`).
/// `write_file`, `replace_file_content`, `multi_replace_file_content` and `edit_file` edit the file
/// they name, and `run_command` runs its command.
// The tool names and arguments copy `kind` and `tool_of` in core/src/agy.rs, as the hook does not depend on core.
fn agy_shaped(event: &Line) -> Line {
    use serde_json::{Value, json};
    let text = |key: &str| event.get(key).and_then(Value::as_str);
    let mut shaped = event.clone();
    shaped.remove("studio_agent");
    if let Some(conversation) = text("conversationId") {
        shaped.insert("session_id".into(), conversation.into());
    }
    if let Some(at) = event.get("studio_received_ms") {
        shaped.insert("studio_sent_ms".into(), at.clone());
    }
    let first = event.get("invocationNum").and_then(Value::as_u64) == Some(0);
    let name = match text("hookEventName").unwrap_or_default() {
        "SessionStart" => "SessionStart",
        "PreInvocation" if first => {
            let steps = event.get("initialNumSteps").and_then(Value::as_u64);
            shaped.insert(
                "prompt_id".into(),
                steps.unwrap_or_default().to_string().into(),
            );
            "UserPromptSubmit"
        }
        "PreToolUse" => "PreToolUse",
        "PostToolUse" => "PostToolUse",
        "Stop" => "Stop",
        _ => "StudioIgnored",
    };
    shaped.insert("hook_event_name".into(), name.into());
    let call = event.get("toolCall");
    let args = call.and_then(|c| c.get("args"));
    let arg = |keys: &[&str]| keys.iter().find_map(|k| args?.get(*k)?.as_str());
    match call.and_then(|c| c.get("name")).and_then(Value::as_str) {
        Some(
            "write_file" | "replace_file_content" | "multi_replace_file_content" | "edit_file",
        ) => {
            let file = arg(&["Path", "TargetFile", "AbsolutePath"]);
            shaped.insert("tool_name".into(), "Edit".into());
            shaped.insert("tool_input".into(), json!({ "file_path": file }));
        }
        Some("run_command") => {
            shaped.insert("tool_name".into(), "Bash".into());
            shaped.insert(
                "tool_input".into(),
                json!({ "command": arg(&["CommandLine"]) }),
            );
        }
        _ => {}
    }
    shaped
}

/// Returns the lock of the session's record, still held, once it has read the record.
#[allow(
    clippy::too_many_lines,
    reason = "left whole when the lint came in (#555); spec #548 names no split of it"
)]
fn claude_trees(
    event: &mut Line,
    data: &Path,
) -> Result<Option<fs::File>, Box<dyn std::error::Error>> {
    use serde_json::{Map, Value, json};
    let text = |key: &str| event.get(key).and_then(Value::as_str);
    let name = match text("hook_event_name").unwrap_or_default() {
        // An API error or a usage limit ended the turn, which sends no `Stop` (#1672).
        "StopFailure" if text("agent_id").is_none() => "Stop",
        name => name,
    };
    let idle = name == "Notification" && text("notification_type") == Some("idle_prompt")
        || name == INTERRUPTED;
    let outside = matches!(name, "SessionStart" | "SessionEnd" | "Notification");
    let session = text("session_id").unwrap_or_default();
    // The id names a file, so it must be a plain one.
    let plain = answer::is_file_safe(session);
    let turns = data.join("turns");
    let state = turns.join(format!("{session}.json"));
    let lock = turn_lock(&state);
    // A session's record goes with it, its lock staying (#913); a start, which is rare, prunes those whose end never came.
    if name == "SessionEnd" && plain {
        remove_record(&state, true);
    }
    if name == "SessionStart" {
        prune_turns(&turns);
    }
    if outside && !idle || !plain {
        return Ok(None);
    }
    fs::create_dir_all(&turns)?;
    let file = open_turn_lock(&lock)?;
    // Hooks of one session that fire together take turns, so each sees the last one's record.
    file.lock()?;
    let kept = match fs::read_to_string(&state) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        kept => kept?,
    };
    let kept: Value = serde_json::from_str(&kept).unwrap_or_default();
    let strings = |value: &Value| -> Vec<String> {
        let values = value.as_array().into_iter().flatten();
        values
            .filter_map(|v| Some(v.as_str()?.to_owned()))
            .collect()
    };
    let mut turn = Turn {
        prompt_id: kept["prompt_id"].as_str().map(Into::into),
        roots: strings(&kept["roots"]),
        ended: kept["ended"].as_bool().unwrap_or(true),
        from: kept["from"].as_u64(),
        until: kept["until"].as_u64(),
    };
    // Each worker's turn, by its prompt id, and the worktrees it touched.
    let mut workers = kept["workers"].as_object().cloned().unwrap_or_default();

    let tool = text("tool_name");
    let path = event
        .get("tool_input")
        .and_then(|input| input.get("file_path")?.as_str());
    let cwd = text("cwd");
    let windows_line = cwd.is_some_and(paths::drive);
    let path = path
        .filter(|p| paths::absolute(p) && matches!(tool, Some("Edit" | "Write")))
        .map(|p| paths::read(p, windows_line));
    let folder = path.as_deref().and_then(|p| Path::new(p).parent());
    let command = text("tool_name")
        .filter(|t| *t == "Bash")
        .and_then(|_| event.get("tool_input")?.get("command")?.as_str());
    let named = command
        .map(|command| named_paths(command, cwd.unwrap_or_default()))
        .unwrap_or_default();
    // The folders a turn starts in, which Cursor's prompt names (`cursor_shaped`): each gets its
    // start tree, but is no touch of the call.
    let starts = event.get("studio_turn_roots").and_then(Value::as_array);
    let starts: Vec<&str> = starts
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut known = strings(&kept["worktrees"]);
    // The worktrees the call touches, listed once: the folder's, an `Edit` or `Write` path's, and
    // those a Bash command names.
    let touched = |known: &mut Vec<String>| {
        let mut found: Vec<String> = Vec::new();
        let mut names = Named {
            lists: Vec::new(),
            known,
        };
        let roots = cwd
            .and_then(|f| names.root(Path::new(paths::read(f, false).as_ref())))
            .into_iter();
        let roots = roots.chain(folder.and_then(|f| names.root(f)));
        let mut roots: Vec<String> = roots.collect();
        roots.extend(
            named
                .iter()
                .filter_map(|p| names.root(Path::new(p.as_ref()))),
        );
        for root in roots {
            if !found.contains(&root) {
                found.push(root);
            }
        }
        found
    };
    let started = |known: &mut Vec<String>| {
        let mut names = Named {
            lists: Vec::new(),
            known,
        };
        let roots = starts.iter().filter_map(|p| names.root(Path::new(p)));
        roots.collect::<Vec<String>>()
    };
    let now = studio_workbench::clock::now_ms();
    // When the turn began, in Unix milliseconds; a record from before it is kept does not say.
    let mut began = kept["began"].as_u64();
    let mut touches = Vec::new();
    let mut end = Map::new();
    let mut start = Map::new();
    match text("agent_id") {
        None => {
            let (before, was_ended) = (turn.prompt_id.clone(), turn.ended);
            // When the harness sent the line, for one whose lines land in any order (`opencode_shaped`).
            let sent = event.get("studio_sent_ms").and_then(Value::as_u64);
            let was = format!("{turn:?}");
            let took = turn.take_at(name, text("prompt_id"), idle, sent);
            studio_workbench::debug_trace(&format!("take session={session} name={name} sent={sent:?} was={was} took={took:?}"));
            let Some((ended, in_turn)) = took else {
                event.insert(LATE.into(), true.into());
                return Ok(Some(file));
            };
            if turn.prompt_id != before || was_ended && !turn.ended {
                began = Some(now);
            }
            end = ended.iter().filter_map(|root| record(root)).collect();
            studio_workbench::debug_trace(&format!("end trees {end:?}"));
            if in_turn {
                touches = touched(&mut known);
                let mut firsts = touches.clone();
                for root in started(&mut known) {
                    if !firsts.contains(&root) {
                        firsts.push(root);
                    }
                }
                for root in firsts {
                    if !turn.roots.contains(&root)
                        && let Some((root, tree)) = first_tree(&root, began)
                    {
                        turn.roots.push(root.clone());
                        start.insert(root, tree);
                    }
                }
            }
        }
        Some(agent) => {
            let worker = workers.entry(agent).or_insert_with(
                || json!({ "prompt_id": turn.prompt_id, "roots": [], "began": now }),
            );
            let worker_began = worker["began"].as_u64();
            let mut roots = strings(&worker["roots"]);
            // While its turn runs, that turn's end takes the trees of the worktrees it touched.
            let live = !turn.ended && worker["prompt_id"].as_str() == turn.prompt_id.as_deref();
            if name == "SubagentStop" {
                if !live {
                    end = roots.iter().filter_map(|root| record(root)).collect();
                }
            } else {
                touches = touched(&mut known);
                for root in touches.clone() {
                    if roots.contains(&root) {
                        continue;
                    }
                    if live && turn.roots.contains(&root) {
                        roots.push(root);
                    } else if let Some((root, tree)) = first_tree(&root, worker_began) {
                        roots.push(root.clone());
                        if live {
                            turn.roots.push(root.clone());
                        }
                        start.insert(root, tree);
                    }
                }
            }
            worker["roots"] = roots.into();
        }
    }
    // Trees given up are logged with none, so the record must not say they were taken.
    if !keep_trees() {
        return Ok(Some(file));
    }
    let kept = json!({
        "prompt_id": turn.prompt_id, "roots": turn.roots, "ended": turn.ended, "began": began,
        "from": turn.from, "until": turn.until,
        "workers": workers,
        "worktrees": known,
    });
    // Whole, through a temporary file and a rename, so a hook killed mid-write leaves the old record or the new one.
    let wrote = answer::write_private(&state, &kept);
    studio_workbench::debug_trace(&format!("write record {:?}", wrote));
    wrote?;
    // The roots the call touched, which the core reads for the session's own touches.
    if !touches.is_empty() {
        event.insert("studio_touched_roots".into(), touches.into());
    }
    for (key, trees) in [("studio_turn_end", end), ("studio_turn_start", start)] {
        if !trees.is_empty() {
            event.insert(key.into(), trees.into());
        }
    }
    Ok(Some(file))
}

/// The lock beside the turn record `record`, `<session>.lock`, which the hooks of the record's session hold in
/// turn while they read and replace the record. The record itself is never locked, since its write puts a new file
/// in its place. The lock's bytes mean nothing: it is never written or read.
fn turn_lock(record: &Path) -> PathBuf {
    record.with_extension("lock")
}

/// Open the stable lock before waiting to read or replace the record.
fn open_turn_lock(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::File::options();
    options.create(true).truncate(false).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::{
            Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION},
            Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE},
        };

        // Even a waiter that has yet to lock the file must keep the prune from deleting its name.
        options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
        let deadline = Instant::now() + Duration::from_secs(1);
        let mut reported = false;
        loop {
            match options.open(path) {
                Err(e)
                    if matches!(
                        e.raw_os_error().map(i32::cast_unsigned),
                        Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)
                    ) && Instant::now() < deadline =>
                {
                    if !reported {
                        eprintln!(
                            "plotkeeper-hook: waiting to open the turn lock {}",
                            path.display()
                        );
                        reported = true;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                result => return result,
            }
        }
    }
    // Unix only: an unlink does not make an open fail with Windows' delete-pending error.
    #[cfg(unix)]
    options.open(path)
}

fn older_than_a_week(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age > Duration::from_secs(7 * 24 * 3600))
}

/// Deletes the files in `turns` whose record is unchanged for 7 days, each record with its lock. A lock, never
/// written, is judged by its record's mtime, or by its own when it has none.
fn prune_turns(turns: &Path) {
    let Ok(entries) = fs::read_dir(turns) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let record = path.with_extension("json");
        let judged = if path.extension().is_some_and(|e| e == "lock") && record.exists() {
            &record
        } else {
            &path
        };
        if older_than_a_week(judged) {
            if path == record {
                remove_record(&record, false);
            } else if !record.exists() {
                // A lock with no record: best effort, a file already gone is fine. One with its record goes with it.
                fs::remove_file(&path).ok();
            }
        }
    }
}

/// Removes a session's `record` while it holds the record's lock (#913), so a hook that holds it while it puts its
/// record in place finishes first. At the session's end (`end`) it waits for the lock, saying so on stderr, and keeps
/// the lock file: a hook waiting for it would otherwise hold a deleted file while a later hook locks a new one, so two
/// hooks would hold the lock at once. A prune takes the lock only when no hook holds it, and removes it with the record.
/// Best effort: a file already gone is fine.
fn remove_record(record: &Path, end: bool) {
    let lock = turn_lock(record);
    // No `turns` folder: no record and no lock to remove.
    let Ok(file) = open_turn_lock(&lock) else {
        return;
    };
    if file.try_lock().is_err() {
        if !end {
            return;
        }
        eprintln!("plotkeeper-hook: the session's end waits for its record's lock");
        if file.lock().is_err() {
            return;
        }
    }
    // A writer may have refreshed the record between the directory scan and this lock.
    if !end && !older_than_a_week(record) {
        return;
    }
    fs::remove_file(record).ok();
    if !end {
        // On Windows any other hook that already opened the lock keeps this unlink from succeeding.
        #[cfg(windows)]
        drop(file);
        fs::remove_file(&lock).ok();
    }
}

/// Worktree `root`'s tree now, as a JSON pair.
fn record(root: &str) -> Option<(String, serde_json::Value)> {
    record_tree(Path::new(root)).map(|(_, tree)| (root.to_owned(), tree.into()))
}

/// The commit worktree `root` was created at and the Unix second it was created, from the first
/// line of its `HEAD` reflog (danielrispler/plotkeeper#204); `None` when it has no such line.
pub fn creation(root: &Path) -> Option<(String, u64)> {
    let log = git(root, &["rev-parse", "--git-path", "logs/HEAD"], None)?;
    let log = fs::read_to_string(root.join(log)).ok()?;
    let who = log.lines().next()?.split('\t').next()?;
    let mut shas = who.split(' ');
    let commit = shas.nth(1)?.to_owned();
    // `<sha> <sha> <name> <<email>> <seconds> <zone>`
    let mut tail = who.rsplit(' ');
    let at = tail.nth(1)?.parse().ok()?;
    Some((commit, at))
}

/// Worktree `root`'s start tree for a turn or worker that began at `began` (Unix milliseconds):
/// the tree of the commit the worktree was created at when that was in a later second, otherwise
/// its tree now.
fn first_tree(root: &str, began: Option<u64>) -> Option<(String, serde_json::Value)> {
    let made = creation(Path::new(root)).filter(|(_, at)| began.is_some_and(|b| *at > b / 1000));
    let tree = made.and_then(|(commit, _)| {
        git(
            Path::new(root),
            &["rev-parse", &format!("{commit}^{{tree}}")],
            None,
        )
    });
    match tree {
        Some(tree) => Some((root.to_owned(), tree.into())),
        None => record(root),
    }
}

/// The agent's process for the hook that runs now (#330): `wrapper`, the pid a wrapper script passed in
/// `PLOTKEEPER_AGENT_PID` (agy's, which runs the hook from a backgrounded subshell; `0` from the hook's own copy on
/// Windows when it found none), else the hook's
/// first non-shell ancestor, looking past up to three shells that the agent started the hook through.
/// `inspect` gives a process's command and parent pid, `line` its command line. `None` when no agent can be told, as for
/// a hook reparented to init, or for a process that outlives its sessions: one inside an IDE app's bundle
/// (spec #320, "IDE-hosted pids") or Codex's shared daemon (#369); the session then takes the idle
/// path. Cursor's per-window extension host, which renames itself so that no bundle path shows, is
/// recorded: its session ends when its window closes (#369). Qwen Code's hook launcher is looked past (#1261).
pub fn agent_pid(
    wrapper: Option<&str>,
    parent: u32,
    inspect: impl Fn(u32) -> Option<(String, u32)>,
    line: impl Fn(u32) -> Option<String>,
) -> Option<u32> {
    let real = |pid: u32| (pid > 1).then_some(pid);
    let wrapper = wrapper.map(str::trim);
    // agy's Windows copy, whose first hook found no agent: its own parent is that hook, gone by then.
    if wrapper == Some("0") {
        return None;
    }
    if let Some(pid) = wrapper.and_then(|w| w.parse().ok()).and_then(real) {
        return Some(pid);
    }
    let mut pid = real(parent)?;
    for _ in 0..=3 {
        let Some((command, up)) = inspect(pid) else {
            return Some(pid);
        };
        if is_node(&command) && line(pid).is_some_and(|l| qwen_launcher(&l)) {
            pid = real(up)?;
            continue;
        }
        if !is_shell(&command) {
            return (!in_app(&command) && !codex_daemon(&command)).then_some(pid);
        }
        pid = real(up)?;
    }
    None
}

/// Whether `command`, a process's executable path, is Node's.
fn is_node(command: &str) -> bool {
    let name = command.rsplit(['/', '\\']).next().unwrap_or(command);
    name.eq_ignore_ascii_case("node") || name.eq_ignore_ascii_case("node.exe")
}

/// Whether `line`, a Node process's command line, is the launcher Qwen Code runs a hook through when the hook must
/// outlive it, as `StopFailure` (`node --input-type=commonjs --eval <supervisor> ...`, Qwen Code 0.30.6's
/// `survivesParentExit`; the trials of #1261 on Windows and macOS). Its parent is Qwen's own process.
fn qwen_launcher(line: &str) -> bool {
    line.contains(" --input-type=commonjs --eval ")
}

/// The variables `terminal` reads, by the key each goes under: the host app's bundle id, which macOS sets in every
/// process an app starts (`dev.herdr.app` inside Herdr.app, whose `TERM_PROGRAM` is `ghostty`), the terminal's own
/// name, the fallback where there is no app (an SSH session, Linux), and Herdr's id of the terminal (spec #873,
/// "Recording the terminal").
pub const TERMINAL_VARS: [(&str, &str); 3] = [
    ("bundle", "__CFBundleIdentifier"),
    ("program", "TERM_PROGRAM"),
    ("herdr", "HC_TERMINAL_ID"),
];

/// The terminal the session runs in, as the hook records it in `studio_terminal`: each of `TERMINAL_VARS` that `var`
/// gives set and non-empty, and `None` when none is. `pid` is the agent's process as the hook records it
/// (`agent_pid`): where that is dropped, the hook runs in a process that outlives its sessions (an IDE app, Codex's
/// shared daemon), whose environment is no session's terminal, so none is recorded either. It only reads the
/// variables, so it adds no wait.
pub fn terminal(
    pid: Option<u32>,
    var: impl Fn(&str) -> Option<String>,
) -> Option<serde_json::Value> {
    pid?;
    let set = TERMINAL_VARS.iter().filter_map(|(key, name)| {
        let value = var(name).filter(|v| !v.is_empty())?;
        Some(((*key).to_owned(), serde_json::Value::from(value)))
    });
    let found: serde_json::Map<String, serde_json::Value> = set.collect();
    (!found.is_empty()).then_some(found.into())
}

/// Whether `command` is Codex's `app-server` daemon, which runs the hooks of every Codex TUI session
/// and outlives them (#369, Codex 0.172.0), under `$CODEX_HOME/packages/` (`~/.codex` by default);
/// `codex exec` runs its hooks itself.
fn codex_daemon(command: &str) -> bool {
    let path = command.replace('\\', "/").to_ascii_lowercase();
    path.contains("/packages/app-server-daemon/")
        && (path.ends_with("/codex") || path.ends_with("/codex.exe"))
}

/// Whether `command`, a process's executable path, belongs to an IDE, as its processes do; an agent's
/// CLI is a program of its own. On macOS that is a path inside an app bundle. On Linux it is a VS Code
/// or Cursor install: a system package (`/usr/share/code/`, `/usr/share/cursor/`), `/opt`, a snap, the
/// remote server that Remote-SSH and Remote-WSL install in the home (`~/.vscode-server/`,
/// `~/.cursor-server/`), or an AppImage's mount (`/tmp/.mount_<name><random>/`), where the executable
/// is the editor's own.
fn in_app(command: &str) -> bool {
    if command.contains(".app/Contents/") {
        return true;
    }
    let path = command.to_ascii_lowercase();
    if path.as_bytes().get(1) == Some(&b':') {
        let path = path.replace('\\', "/");
        return [
            "/appdata/local/programs/",
            "/program files/",
            "/program files (x86)/",
        ]
        .iter()
        .filter_map(|base| path.split_once(base))
        .any(|(_, installed)| {
            [
                "microsoft vs code/",
                "microsoft vs code insiders/",
                "cursor/",
            ]
            .iter()
            .any(|editor| installed.starts_with(editor))
        });
    }
    const INSTALLS: [&str; 12] = [
        "/.vscode-server/",
        "/.cursor-server/",
        "/usr/share/code/",
        "/usr/share/code-insiders/",
        "/usr/share/cursor/",
        "/opt/visual-studio-code/",
        "/opt/vscode",
        "/opt/cursor/",
        "/snap/code/",
        "/snap/code-insiders/",
        "/snap/cursor/",
        "/usr/lib/code/",
    ];
    if INSTALLS.iter().any(|install| path.contains(install)) {
        return true;
    }
    // An AppImage's mount directory names the image, cut to its first characters.
    let editor = matches!(
        path.rsplit('/').next(),
        Some("code" | "code-insiders" | "cursor")
    );
    editor
        && path.split('/').any(|dir| {
            dir.strip_prefix(".mount_").is_some_and(|name| {
                ["cursor", "vscode", "code"]
                    .iter()
                    .any(|n| name.starts_with(n))
            })
        })
}

fn is_shell(command: &str) -> bool {
    let name = command.rsplit(['/', '\\']).next().unwrap_or(command);
    let name = name.trim_start_matches('-').to_ascii_lowercase();
    matches!(
        name.strip_suffix(".exe").unwrap_or(&name),
        "sh" | "ash" | "bash" | "zsh" | "dash" | "fish" | "pwsh" | "powershell" | "cmd"
    )
}

/// The harness whose own payload `event` is, by a marker field only its payloads carry, when that is
/// another than `agent`, the agent its hook entry names (spec #320, "One event, one record, the right
/// agent"): Cursor's `cursor_version`, as Cursor runs Claude Code's hooks too (#362). Such an event is
/// dropped, as that harness's own entry records it.
/// Returns that harness's display name.
pub fn foreign(
    agent: Option<&str>,
    event: &serde_json::Map<String, serde_json::Value>,
) -> Option<&'static str> {
    let (marked, name) = if event.contains_key("cursor_version") {
        ("cursor", "Cursor")
    } else if copilot_payload(event) {
        ("copilot", "Copilot")
    } else {
        return None;
    };
    agent.is_some_and(|a| a != marked).then_some(name)
}

/// Whether `payload` carries Copilot's marker, for the agent guard above: Copilot reads
/// `.claude/settings.json`, so a payload of Copilot's could reach Claude Code's entry. The marker is
/// `sessionId`, camelCase, on every payload Copilot CLI sent its own plugin in wave 1's trial (#369);
/// no other agent's payload has it. VS Code's agent has no marker here, and needs none: its snake_case
/// payload's keys are Qwen Code's too, ISO `timestamp` included, and in #423's trial it ran only
/// Copilot's own entries: install wires Claude Code's hooks as a plugin, which VS Code did not run,
/// not in the `.claude/settings.json` it reads.
fn copilot_payload(payload: &serde_json::Map<String, serde_json::Value>) -> bool {
    payload.contains_key("sessionId")
}

/// The command and parent pid of process `pid`, from `ps`; `None` when it has gone or `ps` fails.
/// `ps -o comm=` is the executable's full path on macOS, which `in_app` and `codex_daemon` read; on
/// Linux it is the bare name, so the lookup reads `/proc` instead (#702).
#[cfg(target_os = "macos")]
pub fn inspect(pid: u32) -> Option<(String, u32)> {
    let out = Command::new("ps")
        .args(["-o", "ppid=", "-o", "comm=", "-p", &pid.to_string()])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let (parent, command) = text.trim().split_once(char::is_whitespace)?;
    Some((command.trim().to_string(), parent.parse().ok()?))
}

/// The executable's full path (`/proc/<pid>/exe`) and parent pid (`/proc/<pid>/stat`) of process
/// `pid`; `None` when it has gone. When the link cannot be read (a process of another user, say),
/// the name in `stat` stands in, enough to tell a shell, and so it does for busybox, whose one
/// executable is every applet: there the name is the applet's, such as `sh`.
#[cfg(target_os = "linux")]
pub fn inspect(pid: u32) -> Option<(String, u32)> {
    let (name, parent) = parse_stat(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)?;
    let command = match fs::read_link(format!("/proc/{pid}/exe")) {
        Ok(exe) if exe.file_name() == Some(std::ffi::OsStr::new("busybox")) => name,
        // A binary replaced while it runs reads as "<path> (deleted)".
        Ok(exe) => {
            let exe = exe.to_string_lossy();
            exe.strip_suffix(" (deleted)").unwrap_or(&exe).to_owned()
        }
        Err(_) => name,
    };
    Some((command, parent))
}

/// A process in a Windows process snapshot.
#[cfg(windows)]
pub struct WindowsProcess {
    pub pid: u32,
    pub parent: u32,
    /// Its program's file name, such as `Code.exe`.
    pub name: String,
}

/// Every process at the time of the Windows process snapshot; none when it can't be taken.
#[cfg(windows)]
pub fn windows_processes() -> Vec<WindowsProcess> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE,
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    };

    // SAFETY: a process snapshot ignores its pid argument and returns a new handle or INVALID_HANDLE_VALUE.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    // SAFETY: the valid snapshot handle is ours to close.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut processes = Vec::new();
    // SAFETY: the snapshot stays open and entry is writable with the required size.
    let mut found = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while found != 0 {
        let name = entry.szExeFile.split(|&unit| unit == 0).next();
        processes.push(WindowsProcess {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            name: String::from_utf16_lossy(name.unwrap_or_default()),
        });
        // SAFETY: the same snapshot and entry remain valid for the next row.
        found = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    processes
}

/// The parent of `pid` at the time of the Windows process snapshot.
#[cfg(windows)]
pub fn windows_parent_pid(pid: u32) -> Option<u32> {
    (windows_processes().into_iter())
        .find(|process| process.pid == pid)
        .map(|process| process.parent)
}

/// The full Win32 image path and parent pid of a running process.
#[cfg(windows)]
pub fn inspect(pid: u32) -> Option<(String, u32)> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    // SAFETY: OpenProcess takes scalar arguments and returns a new handle or null.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    // SAFETY: the valid process handle is ours to close.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let mut path = vec![0u16; 32768]; // The maximum extended Windows path, including its terminator.
    let mut len = path.len() as u32;
    // SAFETY: the handle stays open and len is the capacity of the writable UTF-16 buffer.
    if unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut len)
    } == 0
    {
        return None;
    }
    Some((
        String::from_utf16_lossy(&path[..len as usize]),
        windows_parent_pid(pid)?,
    ))
}

/// The command line of process `pid`, from `ps`; `None` when it has gone.
#[cfg(target_os = "macos")]
pub fn command_line(pid: u32) -> Option<String> {
    let out = Command::new("ps")
        .args(["-o", "args=", "-p", &pid.to_string()])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!line.is_empty()).then_some(line)
}

/// The command line of process `pid`, its arguments joined by spaces; `None` when it has gone.
#[cfg(target_os = "linux")]
pub fn command_line(pid: u32) -> Option<String> {
    let raw = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    Some(
        String::from_utf8_lossy(&raw)
            .replace('\0', " ")
            .trim_end()
            .to_owned(),
    )
}

/// The command line of a running process, as it was started.
#[cfg(windows)]
pub fn command_line(pid: u32) -> Option<String> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::{
        Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation},
        Win32::{
            Foundation::UNICODE_STRING,
            System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };

    // SAFETY: OpenProcess takes scalar arguments and returns a new handle or null.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    // SAFETY: the valid process handle is ours to close.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let mut len = 0u32;
    // SAFETY: a zero-length query writes only the length it needs into len.
    unsafe {
        NtQueryInformationProcess(
            process.as_raw_handle(),
            ProcessCommandLineInformation,
            std::ptr::null_mut(),
            0,
            &mut len,
        )
    };
    // u64s, so the UNICODE_STRING at its start is aligned.
    let mut buffer = vec![0u64; (len as usize).div_ceil(8).max(2)];
    let capacity = (buffer.len() * 8) as u32;
    // SAFETY: the handle stays open and the buffer is writable for capacity bytes.
    let status = unsafe {
        NtQueryInformationProcess(
            process.as_raw_handle(),
            ProcessCommandLineInformation,
            buffer.as_mut_ptr().cast(),
            capacity,
            &mut len,
        )
    };
    if status < 0 {
        return None;
    }
    // SAFETY: on success the buffer starts with a UNICODE_STRING whose text lies within the same buffer.
    let text = unsafe {
        let line = &*buffer.as_ptr().cast::<UNICODE_STRING>();
        if line.Buffer.is_null() {
            return None;
        }
        std::slice::from_raw_parts(line.Buffer, usize::from(line.Length) / 2)
    };
    Some(String::from_utf16_lossy(text))
}

/// The process name and parent pid of a `/proc/<pid>/stat` line, `pid (name) state ppid ...`. The
/// name may hold spaces and parentheses, so it ends at the line's last `)`.
#[cfg(target_os = "linux")]
fn parse_stat(stat: &str) -> Option<(String, u32)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat.get(open + 1..close)?;
    let parent = stat.get(close + 1..)?.split_whitespace().nth(1)?;
    Some((name.to_owned(), parent.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{INTERRUPTED, Turn, command, utf8_paths};

    /// `git ls-files -z` output is read as UTF-8 names; a name that is not UTF-8 is skipped, not a panic, unless it is
    /// secret-named.
    #[test]
    fn a_listing_gives_its_utf8_names_and_skips_the_others() {
        for (listing, names) in [
            (&b"a.txt\0dir/b c.rs\0"[..], vec!["a.txt", "dir/b c.rs"]),
            (b"caf\xc3\xa9.txt\0", vec!["café.txt"]),
            (b"ok\0bad\xff\xfe\0also ok\0", vec!["ok", "also ok"]),
            (b"bad\xff/.env\0", vec!["bad\u{fffd}/.env"]),
            (b"", vec![]),
        ] {
            assert_eq!(utf8_paths(listing).collect::<Vec<_>>(), names);
        }
    }

    /// A name with spaces and parentheses, as Cursor's renamed hosts have, still ends at the last `)`.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_parent_is_read_after_the_names_last_parenthesis() {
        use super::parse_stat;
        assert_eq!(
            parse_stat("4242 (Helper (Plugin) x) S 77 4242 4242 0 -1"),
            Some(("Helper (Plugin) x".to_owned(), 77))
        );
        assert_eq!(parse_stat("4242 (sh) S 1 4242"), Some(("sh".to_owned(), 1)));
        assert_eq!(parse_stat("garbage"), None);
    }

    /// The hook's view of one session's turns, after `events`, each a name and a prompt id.
    fn after(turn: &mut Turn, name: &str, prompt: &str) -> (Vec<String>, bool) {
        turn.take(name, Some(prompt), false)
    }

    #[test]
    fn a_turn_records_its_starts_until_its_stop_ends_every_worktree_it_touched() {
        let mut turn = Turn::default();
        assert_eq!(after(&mut turn, "UserPromptSubmit", "p1"), (vec![], true));
        turn.roots.push("/w/a".into());
        turn.roots.push("/w/b".into());
        // A prompt queued with the running turn's id keeps the turn.
        assert_eq!(after(&mut turn, "UserPromptSubmit", "p1"), (vec![], true));
        let ended = vec!["/w/a".to_owned(), "/w/b".to_owned()];
        assert_eq!(after(&mut turn, "Stop", "p1"), (ended, false));
        // A late step of the ended turn records nothing.
        assert_eq!(after(&mut turn, "PostToolUse", "p1"), (vec![], false));
        assert_eq!(after(&mut turn, "UserPromptSubmit", "p1"), (vec![], true));
        assert!(turn.roots.is_empty());
    }

    /// Esc fires no `Stop`: the next turn's first event ends it, as the core sees it.
    #[test]
    fn the_next_turn_or_an_idle_notice_ends_a_turn_without_a_stop() {
        let mut turn = Turn::default();
        after(&mut turn, "UserPromptSubmit", "p1");
        turn.roots.push("/w/a".into());
        assert_eq!(
            after(&mut turn, "PreToolUse", "p2"),
            (vec!["/w/a".into()], true)
        );
        turn.roots.push("/w/a".into());
        assert_eq!(
            turn.take("Notification", Some("p2"), true),
            (vec!["/w/a".into()], false)
        );
    }

    /// The shell's line for an interrupted turn ends that turn only, never a later one.
    #[test]
    fn the_shells_interrupted_line_ends_its_own_turn_only() {
        let mut turn = Turn::default();
        after(&mut turn, "UserPromptSubmit", "p1");
        turn.roots.push("/w/a".into());
        assert_eq!(
            turn.take(INTERRUPTED, Some("p1"), true),
            (vec!["/w/a".into()], false)
        );

        after(&mut turn, "UserPromptSubmit", "p2");
        turn.roots.push("/w/a".into());
        assert_eq!(turn.take(INTERRUPTED, Some("p1"), true), (vec![], false));
        assert!(!turn.ended);
        assert_eq!(turn.roots, ["/w/a"]);
    }

    /// OpenCode's hooks run in parallel, so a session's lines reach the hook in any order (#717):
    /// each case takes its events, a name, a prompt id and when the plugin sent it, in the order the
    /// hook got them, and gives what each returned (`None` for an event of a turn already past) and
    /// whether the turn is ended after the last.
    #[test]
    fn a_line_that_lands_after_a_later_ones_turn_began_or_ended_is_left_out() {
        type Taken = Option<(Vec<String>, bool)>;
        type Sent<'a> = (&'a str, Option<&'a str>, u64);
        let ran =
            |ends: &[&str]| -> Taken { Some((ends.iter().map(|r| (*r).into()).collect(), true)) };
        let start = || ran(&[]);
        let ends = |roots: &[&str]| -> Taken {
            Some((roots.iter().map(|r| (*r).into()).collect(), false))
        };
        let cases: [(&str, &[Sent], &[Taken], bool); 6] = [
            (
                "in order",
                &[
                    ("UserPromptSubmit", Some("p1"), 10),
                    ("PreToolUse", None, 20),
                    ("Stop", None, 30),
                ],
                &[start(), start(), ends(&["/w/a"])],
                true,
            ),
            (
                "the stop before its prompt: the late prompt starts no turn",
                &[
                    ("Stop", None, 30),
                    ("UserPromptSubmit", Some("p1"), 10),
                    ("PreToolUse", None, 20),
                ],
                &[ends(&[]), None, ends(&[])],
                true,
            ),
            (
                "the next prompt before the stop: the late stop ends no turn",
                &[
                    ("UserPromptSubmit", Some("p1"), 10),
                    ("UserPromptSubmit", Some("p2"), 40),
                    ("Stop", None, 30),
                ],
                &[start(), ran(&["/w/a"]), None],
                false,
            ),
            (
                "a call of the last turn after the next prompt is not the next turn's",
                &[
                    ("UserPromptSubmit", Some("p1"), 10),
                    ("UserPromptSubmit", Some("p2"), 40),
                    ("PostToolUse", None, 20),
                ],
                &[start(), ran(&["/w/a"]), None],
                false,
            ),
            (
                "a call after its turn's stop is in no turn",
                &[
                    ("UserPromptSubmit", Some("p1"), 10),
                    ("Stop", None, 30),
                    ("PostToolUse", None, 20),
                ],
                &[start(), ends(&["/w/a"]), ends(&[])],
                true,
            ),
            (
                "a stop sent in the millisecond the next turn began is the last turn's",
                &[
                    ("UserPromptSubmit", Some("p1"), 10),
                    ("UserPromptSubmit", Some("wake-up 50"), 50),
                    ("Stop", None, 50),
                    ("PostToolUse", None, 60),
                ],
                &[start(), ran(&["/w/a"]), None, start()],
                false,
            ),
        ];
        for (case, events, expected, ended) in cases {
            let mut turn = Turn::default();
            let mut got = Vec::new();
            for &(name, prompt, sent) in events {
                let taken = turn.take_at(name, prompt, false, Some(sent));
                if taken.as_ref().is_some_and(|(_, in_turn)| *in_turn) && turn.roots.is_empty() {
                    turn.roots.push("/w/a".into());
                }
                got.push(taken);
            }
            assert_eq!(got, expected, "{case}");
            assert_eq!(turn.ended, ended, "{case}");
        }
    }

    #[test]
    fn the_hooks_git_calls_never_start_auto_maintenance() {
        let command = command(Path::new("/"), &["add", "-A"], None);
        let args: Vec<_> = command.get_args().filter_map(|a| a.to_str()).collect();
        let configs = ["-c", "maintenance.auto=false", "-c", "gc.auto=0"];
        assert!(args.windows(4).any(|w| w == configs), "{args:?}");
        assert_eq!(&args[args.len() - 2..], ["add", "-A"]);
    }
}

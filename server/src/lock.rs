//! One plotkeeper per data folder (danielrispler/plotkeeper#325): a lock file the running one holds, and a file beside it with
//! the port and token it serves on, so a second start can open the browser on the first, its version, so a second
//! start of another version can say so (#439), and its pid, so the answer hook waits only while it runs (#892). The holder also keeps the page's token in a `token` file there, across starts
//! (spec #873).

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const LOCK: &str = "plotkeeper.lock";
const RUNNING: &str = studio_hook::answer::RUNNING_FILE;
const TOKEN: &str = "token";

/// The lock of the data folder, held while this value lives.
pub struct Held {
    _lock: File,
    running: PathBuf,
    token: PathBuf,
}

/// Where the one that holds the lock serves.
#[derive(Debug)]
pub struct Running {
    pub port: u16,
    pub token: String,
    /// Its version; `None` in a running file from before #439.
    pub version: Option<String>,
}

impl Running {
    /// What a start of version `mine` says when it finds this one running at another version: that the older one keeps
    /// serving until it is stopped. `None` when the versions match or the running file does not say.
    pub fn version_notice(&self, mine: &str) -> Option<String> {
        let theirs = self.version.as_deref().filter(|v| *v != mine)?;
        Some(format!(
            "plotkeeper {theirs} is still running; stop it (Ctrl+C) and run again to use {mine}"
        ))
    }
}

pub enum Instance {
    /// No other plotkeeper holds the folder.
    First(Held),
    /// Another does, and serves here.
    Second(Running),
}

/// Takes the folder's lock, or finds who holds it.
pub fn acquire(dir: &Path) -> io::Result<Instance> {
    fs::create_dir_all(dir)?;
    let lock = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join(LOCK))?;
    match lock.try_lock() {
        Ok(()) => {
            let running = dir.join(RUNNING);
            // Best effort: a file already gone is fine.
            fs::remove_file(&running).ok();
            Ok(Instance::First(Held {
                _lock: lock,
                running,
                token: dir.join(TOKEN),
            }))
        }
        Err(TryLockError::WouldBlock) => {
            // The first may still be starting: its address is written once it listens, after its wiring step, which
            // may wait on its question (#434).
            for _ in 0..40 {
                if let Some(running) = read_running(&dir.join(RUNNING)) {
                    return Ok(Instance::Second(running));
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(io::Error::other(
                "another plotkeeper holds the data folder but does not say where it serves yet; it may still be starting, or waiting for an answer in its terminal",
            ))
        }
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// The port the running file in `dir` names, `None` with no running file.
pub fn running_port(dir: &Path) -> Option<u16> {
    running(dir).map(|running| running.port)
}

/// Where the plotkeeper of data folder `dir` serves, as its running file says; `None` with no running file.
pub fn running(dir: &Path) -> Option<Running> {
    read_running(&dir.join(RUNNING))
}

fn read_running(file: &Path) -> Option<Running> {
    let value: serde_json::Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    Some(Running {
        port: u16::try_from(value["port"].as_u64()?).ok()?,
        token: value["token"].as_str()?.to_string(),
        version: value["version"].as_str().map(str::to_string),
    })
}

/// Writes `text` to `path` whole, by a temp file and rename, for its owner only: mode 0600, and on Windows the profile's
/// ACL, which the file inherits (#936, "Private files").
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let temp = path.with_extension("tmp");
    let mut options = OpenOptions::new();
    options.create(true).write(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temp)?;
    io::Write::write_all(&mut file, text.as_bytes())?;
    fs::rename(&temp, path)
}

impl Held {
    /// The page's token: the one kept in the data folder's `token` file, so an installed window's cookie still opens the page
    /// after a restart, or, when the file is missing or empty, a new one, written there for its owner only.
    pub fn token(&self) -> io::Result<String> {
        match fs::read_to_string(&self.token) {
            Ok(kept) if !kept.trim().is_empty() => return Ok(kept.trim().to_string()),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let token = crate::web::new_token();
        write_private(&self.token, &token)?;
        Ok(token)
    }

    /// Says where this plotkeeper serves and its version, for a second start, and its pid, which the answer hook waits on
    /// while it lives (#892). The file is for its owner only: it holds the token.
    pub fn publish(&self, port: u16, token: &str) -> io::Result<()> {
        let version = env!("CARGO_PKG_VERSION");
        let pid = std::process::id();
        let text =
            serde_json::json!({ "port": port, "token": token, "version": version, "pid": pid })
                .to_string();
        write_private(&self.running, &text)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // Best effort: a file already gone is fine.
        fs::remove_file(&self.running).ok();
    }
}

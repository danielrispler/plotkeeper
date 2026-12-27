//! What the crates' tests share: `git` run away from the developer's own configuration, the
//! temporary repositories the tests start from, and [`LauncherGuard`], which stops the
//! `plotkeeper-run` launchers a test leaves running, [`fake`], a fake program for tests that need
//! one, and [`mock_api`], a stand-in model API that drives a real `claude`.

pub mod fake;
pub mod mock_api;
pub use fake::{
    Behaviour, Call, Helper, calls, codex_answers, codex_calls, fake, fake_codex, helper_pid,
    running,
};

#[cfg(unix)]
use std::time::{Duration, Instant};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Runs `git` in `dir` as the studio's own identity, away from the developer's git config, and
/// returns its output without the trailing newline. It never starts auto maintenance, which every
/// commit would otherwise start in the background (#823); the hook's `git` turns it off too (#141).
pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Studio",
            "-c",
            "user.email=studio@example.com",
            "-c",
            "maintenance.auto=false",
            "-c",
            "gc.auto=0",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?}: {said}");
    String::from_utf8_lossy(&output.stdout).trim_end().into()
}

/// A repository with one empty commit on `main`, and its real path as `git` spells it.
pub fn repo() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().canonicalize().unwrap().display().to_string();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(
        dir.path(),
        &["commit", "-q", "--allow-empty", "-m", "Start"],
    );
    (dir, main)
}

/// A repository with one empty commit on `main` in a new folder `name` under `base`, and its real path as `git` spells it: for a
/// test that needs the repository under a folder of its own choosing.
pub fn repo_in(base: &Path, name: &str) -> PathBuf {
    let dir = base.join(name);
    fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "Start"]);
    dir.canonicalize().unwrap()
}

/// A new bare repository at `path` whose default branch is `branch`. A push into it starts no auto maintenance: the
/// pusher's `-c` flags never reach its receive-pack, so its own config turns maintenance off (#831).
pub fn bare(path: &Path, branch: &str) {
    let parent = path.parent().unwrap();
    let name = path.file_name().unwrap().to_str().unwrap();
    git(parent, &["init", "-q", "--bare", "-b", branch, name]);
    git(path, &["config", "maintenance.auto", "false"]);
    git(path, &["config", "receive.autogc", "false"]);
}

/// A bare `origin` whose default branch is `trunk`, with the commit `First` pushed to it from the
/// clone `seed`, and a second clone `main` made after that.
pub struct Origin {
    /// Keeps the folders alive.
    pub dir: tempfile::TempDir,
    pub origin: PathBuf,
    pub seed: PathBuf,
    pub main: PathBuf,
    /// The sha of `First`.
    pub first: String,
}

pub fn origin() -> Origin {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let origin = root.join("origin.git");
    let seed = root.join("seed");
    let main = root.join("main");
    bare(&origin, "trunk");
    git(&root, &["clone", "-q", "origin.git", "seed"]);
    git(&seed, &["commit", "-q", "--allow-empty", "-m", "First"]);
    git(&seed, &["push", "-q", "origin", "trunk"]);
    git(&root, &["clone", "-q", "origin.git", "main"]);
    let first = git(&main, &["rev-parse", "HEAD"]);
    Origin {
        dir,
        origin,
        seed,
        main,
        first,
    }
}

/// The folder `path` as a `file://` address, which git reads as a local repository on every platform. A bare Windows path will not do:
/// `canonicalize` gives `\\?\C:\...`, which git reads as `host:path` with the host `\\?\C` ("hostname contains invalid characters").
pub fn file_url(path: &Path) -> String {
    let text = path.display().to_string();
    let text = text
        .strip_prefix(r"\\?\")
        .unwrap_or(&text)
        .replace('\\', "/");
    if text.starts_with('/') {
        format!("file://{text}")
    } else {
        format!("file:///{text}")
    }
}

/// The files under `dir`, in any depth, that hold `text`.
pub fn holding(dir: &Path, text: &str) -> Vec<PathBuf> {
    let (mut found, mut folders) = (Vec::new(), vec![dir.to_path_buf()]);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if let Ok(bytes) = fs::read(&path)
                && bytes
                    .windows(text.len())
                    .any(|each| each == text.as_bytes())
            {
                found.push(path);
            }
        }
    }
    found
}

/// A made-up GitHub token, joined here so that no file of the repository holds a whole one.
pub fn made_up_token() -> String {
    ["ghp", &"a1B2".repeat(9)].join("_")
}

/// Writes the pause every queue of the runs folder `runs` waits on once a runner picks it up.
pub fn pause_runs(runs: &Path) {
    fs::create_dir_all(runs).unwrap();
    fs::write(runs.join("paused.json"), "{}").unwrap();
}

/// Makes each run in `runs` that has not started read as one a build from before the secret check queued: how many.
pub fn queue_before_the_check(runs: &Path) -> usize {
    let mut queued = 0;
    for run in fs::read_dir(runs).unwrap() {
        let run = run.unwrap().path();
        let Ok(text) = fs::read(run.join("run.json")) else {
            continue;
        };
        if run.join("launch.json").exists() {
            continue;
        }
        let mut stored: serde_json::Value = serde_json::from_slice(&text).unwrap();
        stored.as_object_mut().unwrap().remove("checked");
        fs::write(run.join("run.json"), stored.to_string()).unwrap();
        queued += 1;
    }
    queued
}

/// Stops, when dropped, every `plotkeeper-run` launcher a test started under a runs folder, so a test that ends with a
/// run still going leaves no launcher polling for its limit. A panicking test drops it while unwinding.
///
/// A launcher is stopped only when its pid still has the start time its `launch.json` recorded (the identity
/// check plotkeeper's Cancel makes); any other pid, and a run folder without a readable `launch.json`, is left alone.
/// Hold it in a variable that is named, never `_` or `..`, which drop it at once. Declare it after every `Runner` over
/// the folder, and anything that holds one, so it drops once no runner is left to start a queued run as it stops a
/// running one; and before the folder it watches, so it drops while the folder is still there.
pub struct LauncherGuard {
    #[cfg_attr(
        windows,
        allow(
            dead_code,
            reason = "the guard stops nothing on Windows: its tests end their own runs (server/tests/launcher.rs)"
        )
    )]
    runs: PathBuf,
}

impl LauncherGuard {
    pub fn new(runs: impl Into<PathBuf>) -> Self {
        Self { runs: runs.into() }
    }
}

/// Windows: the tests that start a launcher there end their own runs (`server/tests/launcher.rs`), so the guard stops none.
#[cfg(unix)]
impl Drop for LauncherGuard {
    fn drop(&mut self) {
        let Ok(entries) = fs::read_dir(&self.runs) else {
            return;
        };
        let launchers: Vec<i32> = entries
            .flatten()
            .filter_map(|run| confirmed_launcher(&run.path().join("launch.json")))
            .collect();
        // SIGTERM first: the launcher then kills its child's process group, which is not its own, and ends.
        for &pid in &launchers {
            // SAFETY: signals the process group a confirmed launcher leads.
            unsafe { libc::killpg(pid, libc::SIGTERM) };
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while launchers.iter().any(|&pid| alive(pid)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        for &pid in launchers.iter().filter(|&&pid| alive(pid)) {
            // SAFETY: as above; the launcher did not end within the grace.
            unsafe { libc::killpg(pid, libc::SIGKILL) };
        }
    }
}

#[cfg(unix)]
fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// The pid `launch` names, when a process with that pid started at the time `launch` records.
#[cfg(unix)]
fn confirmed_launcher(launch: &Path) -> Option<i32> {
    let launch: serde_json::Value = serde_json::from_str(&fs::read_to_string(launch).ok()?).ok()?;
    let pid = i32::try_from(launch["pid"].as_u64()?)
        .ok()
        .filter(|&p| p > 1)?;
    (launch["start"].as_str()? == start_of(pid)?).then_some(pid)
}

/// When process `pid` started, in the words of `ps -o lstart=`, as plotkeeper's `process_start` (`server/src/runner.rs`)
/// writes it in `launch.json`; none when no such process runs. No program is run: Codex's sandbox refuses `ps`, and a guard
/// that needed it left every launcher running there (#1458).
#[cfg(target_os = "macos")]
fn start_of(pid: i32) -> Option<String> {
    let size = i32::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: an all-zero `proc_bsdinfo` and `tm` are valid values: integers, byte arrays and a null zone name.
    let (mut info, mut tm): (libc::proc_bsdinfo, libc::tm) = unsafe { std::mem::zeroed() };
    // SAFETY: `info` is a `proc_bsdinfo` of `size` bytes that the call writes into and that outlives it.
    let read =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    if read != size {
        return None;
    }
    let at = libc::time_t::try_from(info.pbi_start_tvsec).ok()?;
    // SAFETY: both point to values that outlive the call.
    if unsafe { libc::localtime_r(&raw const at, &raw mut tm) }.is_null() {
        return None;
    }
    let name = |names: &'static str, at: i32| names.split(' ').nth(usize::try_from(at).ok()?);
    Some(format!(
        "{} {} {:>2} {:02}:{:02}:{:02} {}",
        name("Sun Mon Tue Wed Thu Fri Sat", tm.tm_wday)?,
        name("Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec", tm.tm_mon)?,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
        tm.tm_year + 1900
    ))
}

/// When process `pid` started, as `ps` gives it in the C locale; none when no such process runs.
#[cfg(all(unix, not(target_os = "macos")))]
fn start_of(pid: i32) -> Option<String> {
    let out = Command::new("ps")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    let start = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!start.is_empty()).then_some(start)
}

// Unix only: they start `sleep` in a process group, and the guard stops nothing on Windows.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;

    #[test]
    fn a_pid_whose_start_time_differs_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut sleeper = Command::new("sleep")
            .arg("60")
            .process_group(0)
            .spawn()
            .unwrap();
        let run = dir.path().join("a-run");
        fs::create_dir(&run).unwrap();
        fs::write(
            run.join("launch.json"),
            format!(
                r#"{{"pid":{},"start":"Thu Jan  1 00:00:00 1970","at_ms":0}}"#,
                sleeper.id()
            ),
        )
        .unwrap();
        // A run folder with no launch.json beside it, and one with an unreadable one.
        fs::create_dir(dir.path().join("no-launch")).unwrap();
        fs::create_dir(dir.path().join("torn")).unwrap();
        fs::write(dir.path().join("torn/launch.json"), "{").unwrap();
        drop(LauncherGuard::new(dir.path()));
        let still_running = sleeper.try_wait().unwrap().is_none();
        sleeper.kill().unwrap();
        sleeper.wait().unwrap();
        assert!(
            still_running,
            "the guard signalled a pid it could not confirm"
        );
    }

    #[test]
    fn a_launcher_that_still_matches_is_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let mut sleeper = Command::new("sleep")
            .arg("60")
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = sleeper.id();
        let start = start_of(i32::try_from(pid).unwrap()).unwrap();
        let run = dir.path().join("a-run");
        fs::create_dir(&run).unwrap();
        fs::write(
            run.join("launch.json"),
            format!(r#"{{"pid":{pid},"start":"{start}","at_ms":0}}"#),
        )
        .unwrap();
        // The test reaps the sleeper, as init reaps a real launcher, so the guard sees it gone at once.
        let guard = std::thread::spawn({
            let runs = dir.path().to_path_buf();
            move || drop(LauncherGuard::new(runs))
        });
        assert!(
            sleeper.wait().unwrap().code().is_none(),
            "the launcher was not stopped by a signal"
        );
        guard.join().unwrap();
    }
}

//! What the hook's tests share: a scratch `HOME`, the hook binaries run on a payload, and the event log's lock held.
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

/// Clears `XDG_DATA_HOME` and `XDG_CACHE_HOME` in this test's process, once, so on Linux the folders a test resolves
/// itself (`studio_hook::event_log` of its scratch home) are the ones its hook child, which runs without them, writes:
/// under the scratch home, never a real data folder.
fn no_xdg() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: `remove_var` is sound only while no other thread reads or writes the environment. That holds because the
    // tests run under nextest, which runs each test in a process of its own, and a test makes its scratch home or its
    // first hook command, the two callers, before it starts a thread.
    ONCE.call_once(|| unsafe {
        std::env::remove_var("XDG_DATA_HOME");
        std::env::remove_var("XDG_CACHE_HOME");
    });
}

/// An empty scratch `HOME`, named by `label` and this process.
pub(crate) fn scratch(label: &str) -> PathBuf {
    no_xdg();
    let home = std::env::temp_dir().join(format!("studio-{label}-{}", std::process::id()));
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
    fs::create_dir_all(&home).unwrap();
    home
}

/// `cmd` with a trees budget a loaded machine cannot run out of: these tests check what the trees
/// hold; the budget has its own tests below. Under parallel builds two roots' trees took over the
/// real 1.2 s.
pub(crate) fn untimed(mut cmd: Command) -> Command {
    cmd.env("PLOTKEEPER_HOOK_TREES_BUDGET_MS", "30000");
    cmd
}

/// `plotkeeper-hook` with `home` as its `HOME`, no `XDG_DATA_HOME` (so on Linux its data folder is under `home` too)
/// and none of the variables its terminal is read from (`studio_hook::TERMINAL_VARS`), so a test run inside a terminal
/// records none unless it sets them; not yet started. The test is the agent, and its pid comes in `PLOTKEEPER_AGENT_PID`
/// as agy's wrapper passes it, so an agy line is written before the hook exits on Windows too, where the hook would
/// otherwise hand it to a copy of itself (`agy.rs`); a test of the pid walk removes it.
pub(crate) fn hook(home: &Path) -> Command {
    no_xdg();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_plotkeeper-hook"));
    cmd.env("HOME", home)
        .env("USERPROFILE", home)
        .env("PLOTKEEPER_AGENT_PID", std::process::id().to_string())
        .env_remove("XDG_DATA_HOME");
    for (_, name) in studio_hook::TERMINAL_VARS {
        cmd.env_remove(name);
    }
    cmd
}

/// Starts `cmd` with `payload` as its stdin, which it closes, and returns the child.
pub(crate) fn feed(mut cmd: Command, payload: &serde_json::Value) -> Child {
    let mut child = cmd.stdin(Stdio::piped()).spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes())
        .unwrap();
    child
}

/// Holds the event log's lock as another writer would, with the log open to append, until dropped.
pub(crate) fn hold(log: &Path) -> studio_hook::Locked {
    studio_hook::locked(log, std::time::Duration::from_secs(1))
        .unwrap()
        .expect("the log's lock is free")
}

/// The lines of the event log `log`, its day files read in order, parsed.
pub(crate) fn logged(log: &Path) -> Vec<serde_json::Value> {
    logged_text(log)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The text of the event log `log`: its day files in read order, one after the other; empty when it has none.
pub(crate) fn logged_text(log: &Path) -> String {
    let files = studio_hook::day_files(log).unwrap();
    files
        .iter()
        .map(|f| fs::read_to_string(f).unwrap())
        .collect()
}

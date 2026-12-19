// `plotkeeper-hook` records an agy event from any terminal (#323, which reverses #43's decision 9), and
// no event from a process with `PLOTKEEPER_INTERNAL=1`, plotkeeper's own model runs.
use crate::common::{feed, hook, scratch};
use std::process::Stdio;

fn run(payload: serde_json::Value, name: &str) -> (bool, String) {
    let home = scratch(&format!("agy-{name}"));
    let mut cmd = hook(&home);
    cmd.stdout(Stdio::piped());
    let out = feed(cmd, &payload).wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
    let log = studio_hook::event_log(&home);
    (log.exists(), crate::common::logged_text(&log))
}

fn agy() -> serde_json::Value {
    serde_json::json!({ "conversationId": "c-1", "hookEventName": "PreToolUse", "cwd": "/" })
}

#[test]
fn an_agy_event_from_any_terminal_is_logged() {
    let (written, log) = run(agy(), "unset");
    assert!(written);
    assert!(log.contains("c-1"), "{log}");
}

#[test]
fn an_event_from_a_plotkeeper_run_writes_nothing() {
    for (name, payload) in [
        ("agy", agy()),
        (
            "claude",
            serde_json::json!({ "session_id": "s-1", "hook_event_name": "Stop", "cwd": "/" }),
        ),
    ] {
        let home = scratch(&format!("internal-{name}"));
        let mut cmd = hook(&home);
        cmd.env("PLOTKEEPER_INTERNAL", "1").stdout(Stdio::piped());
        let out = feed(cmd, &payload).wait_with_output().unwrap();
        assert!(out.status.success() && out.stdout.is_empty());
        assert!(!studio_hook::event_log(&home).exists(), "{name}");
    }
}

#[test]
fn a_claude_event_from_any_terminal_is_logged() {
    let claude = serde_json::json!({ "session_id": "s-1", "hook_event_name": "Stop", "cwd": "/" });
    let (_, log) = run(claude, "claude");
    assert!(log.contains("s-1"));
}

/// On Windows agy runs each hook through `cmd /s /c` and waits for it (the VM trial, #1253), and its entry starts the
/// hook directly, so the hook does the Unix wrapper's work: it reads the event, finds agy past `cmd`, and returns while
/// a detached copy of itself waits for the log. The log's lock, held here, is that slow step.
// Windows only: elsewhere agy's wrapper detaches the hook (`plugin-agy/hooks.json`).
#[cfg(windows)]
#[test]
fn on_windows_an_agy_hook_returns_at_once_and_its_line_carries_agys_pid() {
    use std::{
        os::windows::process::CommandExt,
        process::Command,
        time::{Duration, Instant},
    };
    let home = scratch("agy-detach");
    let log = studio_hook::event_log(&home);
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    let held = crate::common::hold(&log);
    // This test is agy: it starts the entry as agy does.
    let mut cmd = Command::new("cmd.exe");
    cmd.raw_arg(format!(
        "/s /c \"\"{}\" --agent agy\"",
        env!("CARGO_BIN_EXE_plotkeeper-hook")
    ));
    cmd.env("HOME", &home)
        .env("USERPROFILE", &home)
        .env_remove("PLOTKEEPER_AGENT_PID")
        .env("PLOTKEEPER_HOOK_PATIENCE_MS", "30000")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (_, name) in studio_hook::TERMINAL_VARS {
        cmd.env_remove(name);
    }
    let started = Instant::now();
    let out = feed(cmd, &agy()).wait_with_output().unwrap();
    let took = started.elapsed();
    assert!(out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    assert!(took < Duration::from_secs(5), "agy waited {took:?}");
    assert_eq!(
        crate::common::logged_text(&log),
        "",
        "logged while the lock was held"
    );

    drop(held);
    let deadline = Instant::now() + Duration::from_secs(20);
    let line = loop {
        let text = crate::common::logged_text(&log);
        if let Some(line) = text.lines().next() {
            break serde_json::from_str::<serde_json::Value>(line).unwrap();
        }
        assert!(Instant::now() < deadline, "the line never came");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(line["conversationId"], "c-1");
    assert_eq!(line["studio_agent"], "agy");
    assert_eq!(line["studio_pid"], std::process::id());
}

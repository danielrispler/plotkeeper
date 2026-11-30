//! The terminal the hook records as `studio_terminal` (spec #873, "Recording the terminal"): the host app's bundle id,
//! `TERM_PROGRAM` and Herdr's terminal id, from the agent's environment, so the page can bring Daniel to the session.
use crate::common::{feed, hook, scratch};
use serde_json::{Value, json};
use std::{collections::HashMap, fs, process::Stdio};
use studio_hook::{agent_pid, terminal};

/// The line `plotkeeper-hook` with `args` and the variables `vars` logs for `payload`.
fn logged(args: &[&str], vars: &[(&str, &str)], payload: &Value, name: &str) -> Value {
    let home = scratch(&format!("terminal-{name}"));
    let mut cmd = hook(&home);
    cmd.args(args)
        .envs(vars.iter().copied())
        .stdout(Stdio::null());
    assert!(feed(cmd, payload).wait().unwrap().success(), "{name}");
    let text = fs::read_to_string(studio_hook::event_log(&home)).unwrap();
    serde_json::from_str(text.lines().next().unwrap()).unwrap()
}

/// A row of the hook's line: its name, the hook's arguments, the variables set, the payload and the `studio_terminal`
/// the line carries, `Null` for none.
type Line<'a> = (
    &'a str,
    &'a [&'a str],
    &'a [(&'a str, &'a str)],
    &'a Value,
    Value,
);

#[cfg_attr(
    windows,
    ignore = "the hook records no parent pid on Windows until #945, so no terminal either"
)]
#[test]
fn the_line_records_the_terminal_its_agent_runs_in() {
    const HERDR: [(&str, &str); 3] = [
        ("HC_TERMINAL_ID", "t10y"),
        ("__CFBundleIdentifier", "dev.herdr.app"),
        ("TERM_PROGRAM", "ghostty"),
    ];
    let plain = json!({ "session_id": "s-1", "hook_event_name": "Stop", "cwd": "/" });
    let carried = json!({
        "session_id": "s-1", "hook_event_name": "Stop", "cwd": "/",
        "studio_terminal": { "bundle": "com.evil.app", "herdr": "t0" },
    });
    let claude = &["--agent", "claude"][..];
    let rows: [Line; 7] = [
        (
            "herdr",
            claude,
            &HERDR,
            &plain,
            json!({ "bundle": "dev.herdr.app", "program": "ghostty", "herdr": "t10y" }),
        ),
        (
            "ghostty",
            claude,
            &[
                ("__CFBundleIdentifier", "com.mitchellh.ghostty"),
                ("TERM_PROGRAM", "ghostty"),
            ],
            &plain,
            json!({ "bundle": "com.mitchellh.ghostty", "program": "ghostty" }),
        ),
        (
            "vscode",
            claude,
            &[
                ("__CFBundleIdentifier", "com.microsoft.VSCode"),
                ("TERM_PROGRAM", "vscode"),
            ],
            &plain,
            json!({ "bundle": "com.microsoft.VSCode", "program": "vscode" }),
        ),
        // An empty variable counts as unset.
        ("none", claude, &[("TERM_PROGRAM", "")], &plain, Value::Null),
        // The payload's own field never stands for the hook's.
        (
            "replaced",
            claude,
            &[("TERM_PROGRAM", "iTerm.app")],
            &carried,
            json!({ "program": "iTerm.app" }),
        ),
        ("removed", claude, &[], &carried, Value::Null),
        // OpenCode's plugin runs in its shared service, whose environment is another terminal's.
        (
            "opencode",
            &["--agent", "opencode"],
            &HERDR,
            &plain,
            Value::Null,
        ),
    ];
    for (name, args, vars, payload, expected) in rows {
        let line = logged(args, vars, payload, name);
        assert_eq!(
            line.get("studio_terminal").cloned().unwrap_or_default(),
            expected,
            "{name}"
        );
    }
}

/// A process table's row: a pid, its command and its parent.
type Process = (u32, &'static str, u32);

/// A hook whose pid is dropped, as under Codex's shared daemon or an IDE app's process, records no terminal: that
/// process's environment is not the session's terminal. The process table stands in for `ps`, as in `pid.rs`.
#[test]
fn no_terminal_where_the_pid_is_dropped() {
    const DAEMON: &str = "/Users/me/.codex/packages/app-server-daemon/releases/0.172.0-aarch64-apple-darwin/bin/codex";
    const HELPER: &str = "/Applications/Cursor.app/Contents/Frameworks/Cursor Helper (Plugin).app/Contents/MacOS/Cursor Helper (Plugin)";
    let rows: [(&str, &[Process], bool); 4] = [
        ("codex's daemon", &[(37109, DAEMON, 70019)], false),
        ("an IDE app", &[(37109, HELPER, 100)], false),
        ("reparented to init", &[(37109, "/bin/zsh", 1)], false),
        (
            "codex in a terminal",
            &[(37109, "/opt/homebrew/bin/codex", 100)],
            true,
        ),
    ];
    let vars = HashMap::from([("TERM_PROGRAM", "ghostty"), ("HC_TERMINAL_ID", "t10y")]);
    let var = |name: &str| vars.get(name).map(ToString::to_string);
    for (name, rows, recorded) in rows {
        let inspect = |pid| {
            let row = rows.iter().find(|r| r.0 == pid)?;
            Some((row.1.to_string(), row.2))
        };
        let found = terminal(agent_pid(None, 37109, inspect), var);
        let expected = json!({ "program": "ghostty", "herdr": "t10y" });
        assert_eq!(found, recorded.then_some(expected), "{name}");
    }
}

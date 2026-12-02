//! `plotkeeper statusline` (spec #873, ticket #884): Claude Code's status-line JSON on stdin, one OSC 8 link on stdout, and
//! (spec #1056, ticket #1061) the plan's four numbers saved in the data folder.

mod isolated_home;

use std::{
    io::Write,
    process::{Command, Stdio},
};

/// The file the status line saves the plan's numbers in.
const LIMITS: &str = "plan-limits.json";

/// What `plotkeeper statusline` prints for `stdin`, and the numbers file it leaves, in a home folder whose data folder holds
/// `running` as its running file and `saved` as its numbers file.
fn statusline(running: Option<&str>, saved: Option<&str>, stdin: &str) -> (String, Option<String>) {
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    let data = studio_hook::data_dir(home.path());
    std::fs::create_dir_all(&data).unwrap();
    if let Some(running) = running {
        std::fs::write(data.join("plotkeeper.running.json"), running).unwrap();
    }
    if let Some(saved) = saved {
        std::fs::write(data.join(LIMITS), saved).unwrap();
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .arg("statusline")
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let left = std::fs::read_to_string(data.join(LIMITS)).ok();
    (String::from_utf8(out.stdout).unwrap(), left)
}

fn link(port: u16, session: &str) -> String {
    format!("\x1b]8;;http://127.0.0.1:{port}/#session={session}\x1b\\plotkeeper\x1b]8;;\x1b\\\n")
}

#[test]
fn prints_one_link_to_the_session_and_saves_only_the_plans_four_numbers() {
    let json = r#"{"session_id":"abc-123","model":{"display_name":"Opus"}}"#;
    let running = r#"{"port":51234,"token":"t","version":"1"}"#;
    // Everything a status line gets beside the limits: none of it is saved.
    let limited = r#"{"session_id":"abc-123","cost":{"total_cost_usd":1.25},"context_window":{"used_percentage":8},
        "rate_limits":{"five_hour":{"used_percentage":23.5,"resets_at":1738425600},
        "seven_day":{"used_percentage":41.2,"resets_at":1738857600},
        "spend_limit":{"used_percentage":62.8,"resets_at":1740787200}}}"#;
    let weekly_only = r#"{"session_id":"abc-123","rate_limits":{"seven_day":{"used_percentage":12,"resets_at":1738857600}}}"#;
    let old = r#"{"five_hour":{"used_percentage":1.0,"resets_at":1}}"#;
    let numbers = |text: &Option<String>| {
        text.as_deref()
            .map(|t| serde_json::from_str::<serde_json::Value>(t).unwrap())
    };
    let rows = [
        // The token stays out of the link; with no running file the default port serves. No limits, nothing saved.
        (Some(running), None, json, link(51234, "abc-123"), None),
        (None, None, json, link(47800, "abc-123"), None),
        // The four numbers replace what was saved; the cost, context, spend limit and session id are not saved.
        (
            None,
            Some(old),
            limited,
            link(47800, "abc-123"),
            Some(
                r#"{"five_hour":{"used_percentage":23.5,"resets_at":1738425600},"seven_day":{"used_percentage":41.2,"resets_at":1738857600}}"#,
            ),
        ),
        // A window that is absent is left out.
        (
            None,
            None,
            weekly_only,
            link(47800, "abc-123"),
            Some(r#"{"seven_day":{"used_percentage":12.0,"resets_at":1738857600}}"#),
        ),
        // A call with no `rate_limits`, as a session's before its first answer, leaves the saved numbers as they were.
        (None, Some(old), json, link(47800, "abc-123"), Some(old)),
    ];
    for (running, saved, stdin, want, left) in rows {
        let (printed, file) = statusline(running, saved, stdin);
        assert_eq!(printed, want, "{stdin}");
        assert_eq!(numbers(&file), numbers(&left.map(String::from)), "{stdin}");
    }
}

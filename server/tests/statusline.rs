//! `plotkeeper statusline` (spec #873, ticket #884): Claude Code's status-line JSON on stdin, one OSC 8 link on stdout.

mod isolated_home;

use std::{
    io::Write,
    process::{Command, Stdio},
};

/// What `plotkeeper statusline` prints for `stdin`, in a home folder whose data folder holds `running` as its running file.
fn statusline(running: Option<&str>, stdin: &str) -> String {
    isolated_home::set();
    let home = tempfile::tempdir().unwrap();
    if let Some(running) = running {
        let data = studio_hook::data_dir(home.path());
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("plotkeeper.running.json"), running).unwrap();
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
    String::from_utf8(out.stdout).unwrap()
}

fn link(port: u16, session: &str) -> String {
    format!("\x1b]8;;http://127.0.0.1:{port}/#session={session}\x1b\\plotkeeper\x1b]8;;\x1b\\\n")
}

#[test]
fn prints_one_link_to_the_session_on_the_running_port_or_the_default() {
    let json = r#"{"session_id":"abc-123","model":{"display_name":"Opus"}}"#;
    let running = r#"{"port":51234,"token":"t","version":"1"}"#;
    // The token stays out of the link; with no running file the default port serves.
    for (running, stdin, want) in [
        (Some(running), json, link(51234, "abc-123")),
        (None, json, link(47800, "abc-123")),
    ] {
        assert_eq!(statusline(running, stdin), want);
    }
}

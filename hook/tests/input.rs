//! Inputs accepted by the hook binaries at their process boundary.
use crate::common::{hook, logged, scratch};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// A leading byte-order mark is dropped; `--check` anywhere but first changes nothing.
#[test]
fn a_payload_is_recorded_after_a_byte_order_mark_and_with_check_not_first() {
    for (name, mark, args) in [
        ("input-plain", "", &[][..]),
        ("input-bom", "\u{feff}", &[]),
        ("input-check-last", "", &["--agent", "codex", "--check"]),
    ] {
        records(name, mark, args);
    }
}

fn records(name: &str, mark: &str, args: &[&str]) {
    let home = scratch(name);
    let mut child = hook(&home)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            format!("{mark}{{\"session_id\":\"s-1\",\"hook_event_name\":\"Stop\"}}").as_bytes(),
        )
        .unwrap();
    assert!(child.wait().unwrap().success());

    let lines = logged(&studio_hook::event_log(&home));
    assert_eq!(lines.len(), 1, "{name}");
    assert_eq!(lines[0]["session_id"], "s-1");
    assert_eq!(lines[0]["hook_event_name"], "Stop");
}

#[test]
fn both_binaries_check_without_reading_stdin_or_touching_home() {
    for name in ["hook", "answer"] {
        let home = scratch(&format!("input-check-{name}"));
        let mut command = if name == "hook" {
            hook(&home)
        } else {
            Command::new(env!("CARGO_BIN_EXE_plotkeeper-answer"))
        };
        command
            .arg("--check")
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "{name} waited for stdin");
            thread::sleep(Duration::from_millis(10));
        };
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(status.success(), "{name}: {status}");
        assert!(output.stdout.is_empty(), "{name} printed stdout");
        assert!(output.stderr.is_empty(), "{name} printed stderr");
        assert_eq!(
            fs::read_dir(home).unwrap().count(),
            0,
            "{name} touched home"
        );
    }
}

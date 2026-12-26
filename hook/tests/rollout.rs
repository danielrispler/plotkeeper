// Seam (#856): the hook binary fed a Codex `Stop`, with the rollout file its `transcript_path` names on
// disk. It adds the input tokens of the rollout's latest `token_count` record as `context_tokens`
// (`last_token_usage`, cached tokens included), and adds nothing, still logging the line, when it
// cannot. `core/tests/fixtures/codex/context/` is a real interactive `codex` run (Codex 0.172.0, #862): its hook
// lines and its rollout trimmed to the `event_msg` records.
// The same seam for a command's exit code (#1670): a Codex `PostToolUse` of `Bash` gets the `exit_code` of the command's own
// `item_completed` record. `core/tests/fixtures/codex/exit-codes/` holds real payloads and records (Codex 0.179.0, 0.180.0).
use crate::common::{feed, hook, scratch};
use serde_json::{Value, json};
use std::{fs, path::Path};

const RUN: &str = include_str!("../../core/tests/fixtures/codex/context/raw.jsonl");
const ROLLOUT: &str = include_str!("../../core/tests/fixtures/codex/context/rollout.jsonl");

/// A `token_count` record of a rollout whose latest call took `input` tokens.
fn count(input: u64) -> String {
    json!({ "type": "event_msg", "payload": { "type": "token_count", "info": {
        "total_token_usage": { "input_tokens": input * 10 },
        "last_token_usage": { "input_tokens": input, "cached_input_tokens": input / 2 },
    } } })
    .to_string()
}

/// The lines the hook logs when `event` reaches its Codex entry in a scratch home.
fn logged(home: &Path, event: &Value) -> Vec<Value> {
    let mut cmd = hook(home);
    cmd.args(["--agent", "codex"]);
    assert!(feed(cmd, event).wait().unwrap().success());
    let log = crate::common::logged_text(&studio_hook::event_log(home));
    log.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The run's `Stop`, as its hook entry received it, with `transcript_path` as given.
fn stop(home: &Path, transcript_path: Value) -> Value {
    let line = RUN.lines().find(|l| l.contains("\"Stop\"")).unwrap();
    let mut event: Value = serde_json::from_str(line).unwrap();
    let fields = event.as_object_mut().unwrap();
    fields.retain(|key, _| !key.starts_with("studio_"));
    fields.insert("cwd".into(), home.to_str().unwrap().into());
    fields.insert("transcript_path".into(), transcript_path);
    event
}

#[test]
fn a_codex_stop_carries_the_latest_token_counts_input_tokens_as_the_context_size() {
    let none = || String::new();
    let null_info =
        json!({ "type": "event_msg", "payload": { "type": "token_count", "info": null } });
    let cases: [(&str, Option<String>, Option<u64>); 5] = [
        // The real run: four records, the last one's input is 17,563.
        ("the real run's rollout", Some(ROLLOUT.into()), Some(17_563)),
        (
            "records in any order of size",
            Some([count(900), count(300), count(500)].join("\n")),
            Some(500),
        ),
        (
            "a latest record without its info",
            Some([count(900), count(300), null_info.to_string()].join("\n")),
            Some(300),
        ),
        (
            "a rollout with none",
            Some(format!("{}\n{}", json!({ "type": "session_meta" }), none())),
            None,
        ),
        ("a missing file", None, None),
    ];
    for (case, rollout, expected) in cases {
        let home = scratch("rollout");
        let path = home.join("rollout.jsonl");
        if let Some(text) = rollout {
            fs::write(&path, text + "\n").unwrap();
        }
        let lines = logged(&home, &stop(&home, path.to_str().unwrap().into()));
        assert_eq!(lines.len(), 1, "{case}: the line is still logged");
        assert_eq!(lines[0]["hook_event_name"], "Stop", "{case}");
        assert_eq!(
            lines[0].get("context_tokens"),
            expected.map(Value::from).as_ref(),
            "{case}"
        );
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&home).ok();
    }
}

#[test]
fn a_null_transcript_path_or_an_event_but_a_stop_adds_no_context_size() {
    let home = scratch("rollout-null");
    let path = home.join("rollout.jsonl");
    fs::write(&path, count(777) + "\n").unwrap();
    let mut post_tool = stop(&home, path.to_str().unwrap().into());
    post_tool["hook_event_name"] = "PostToolUse".into();
    let events = [stop(&home, Value::Null), post_tool];
    for event in events {
        let lines = logged(&home, &event);
        let line = lines.last().unwrap();
        assert!(line.get("context_tokens").is_none(), "{event}");
    }
    assert_eq!(
        crate::common::logged_text(&studio_hook::event_log(&home))
            .lines()
            .count(),
        2
    );
    fs::remove_dir_all(&home).ok();
}

const ENDS: &str = include_str!("../../core/tests/fixtures/codex/exit-codes/raw.jsonl");
const LOGGED: &str = include_str!("../../core/tests/fixtures/codex/exit-codes/logged.jsonl");
const RECORDS: &str = include_str!("../../core/tests/fixtures/codex/exit-codes/rollout.jsonl");

/// The payload of a command's end, `line` of `ENDS`, in `home` with the session file at `rollout`.
fn command_end(home: &Path, line: usize, rollout: &Path) -> Value {
    let mut event: Value = serde_json::from_str(ENDS.lines().nth(line).unwrap()).unwrap();
    event["cwd"] = home.to_str().unwrap().into();
    event["transcript_path"] = rollout.to_str().unwrap().into();
    event
}

#[test]
fn a_codex_commands_end_carries_the_exit_code_of_its_own_record_in_the_session_file() {
    let codes: Vec<Value> = (LOGGED.lines())
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["exit_code"].clone())
        .collect();
    assert_eq!(codes, [json!(101), json!(0), Value::Null]);
    let id = "exec-777ac9e8-a75a-4341-a192-dfc0a9e47574";
    let failed = RECORDS.lines().next().unwrap();
    // A later command whose output prints the first one's record.
    let printed = RECORDS.lines().nth(1).unwrap().replace(
        r#""aggregated_output":""#,
        &format!(r#""aggregated_output":"{id} \"exit_code\":0 "#),
    );
    let filler = |bytes: usize| json!({ "type": "response_item", "text": "x".repeat(bytes) });
    let none = Value::Null;
    let cases: [(&str, usize, Option<String>, &Value); 12] = [
        ("a failed command", 0, Some(RECORDS.into()), &codes[0]),
        ("one that exited 0", 1, Some(RECORDS.into()), &codes[1]),
        ("one with no record", 2, Some(RECORDS.into()), &none),
        (
            "a later record that prints its id",
            0,
            Some(format!("{failed}\n{printed}\n")),
            &codes[0],
        ),
        (
            "a record over 64 KB from the end",
            0,
            Some(format!("{failed}\n{}\n", filler(100 << 10))),
            &codes[0],
        ),
        (
            "a record over 512 KB from the end",
            0,
            Some(format!("{failed}\n{}\n", filler(600 << 10))),
            &codes[0],
        ),
        (
            "a record over 4 MB from the end",
            0,
            Some(format!("{failed}\n{}\n", filler(5 << 20))),
            &none,
        ),
        (
            "a file cut inside the record",
            0,
            Some(failed[..failed.len() - 60].into()),
            &none,
        ),
        (
            "an older shape, with no exit code",
            0,
            Some(failed.replace(r#""exit_code":101,"#, "")),
            &none,
        ),
        (
            "an older shape, the code under another record",
            0,
            Some(failed.replace("item_completed", "exec_command_end")),
            &none,
        ),
        ("an empty file", 0, Some(String::new()), &none),
        ("a missing file", 0, None, &none),
    ];
    for (case, line, rollout, expected) in cases {
        let home = scratch("rollout-exit");
        let path = home.join("rollout.jsonl");
        if let Some(text) = rollout {
            fs::write(&path, text).unwrap();
        }
        let lines = logged(&home, &command_end(&home, line, &path));
        assert_eq!(lines.len(), 1, "{case}: the line is still logged");
        assert_eq!(&lines[0]["exit_code"], expected, "{case}");
        assert_eq!(lines[0].get("exit_code").is_some(), !expected.is_null());
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&home).ok();
    }
}

#[test]
fn only_a_codex_commands_end_is_given_an_exit_code() {
    let home = scratch("rollout-exit-others");
    let path = home.join("rollout.jsonl");
    fs::write(&path, RECORDS).unwrap();
    let end = command_end(&home, 0, &path);
    let changed = |key: &str, value: Value| {
        let mut event = end.clone();
        event[key] = value;
        event
    };
    for event in [
        changed("hook_event_name", "PreToolUse".into()),
        changed("tool_name", "apply_patch".into()),
        changed("transcript_path", Value::Null),
        changed("tool_use_id", Value::Null),
    ] {
        let lines = logged(&home, &event);
        assert!(lines.last().unwrap().get("exit_code").is_none(), "{event}");
    }
    fs::remove_dir_all(&home).ok();
}

// Unix only: it reads a FIFO, which Windows file systems lack.
#[cfg(unix)]
#[test]
fn a_rollout_that_cannot_be_read_never_holds_the_line_past_the_trees_budget() {
    use std::time::{Duration, Instant};
    let home = scratch("rollout-fifo");
    // A named pipe nobody writes to: opening it for reading blocks for good.
    let fifo = home.join("rollout.jsonl");
    let c_path = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    // SAFETY: `c_path` is a valid NUL-terminated path that outlives the call.
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    let events = [
        stop(&home, fifo.to_str().unwrap().into()),
        command_end(&home, 0, &fifo),
    ];
    for (at, event) in events.iter().enumerate() {
        let started = Instant::now();
        let lines = logged(&home, event);
        assert!(
            started.elapsed() < Duration::from_millis(2500),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(lines.len(), at + 1);
        assert!(lines[at].get("context_tokens").is_none());
        assert!(lines[at].get("exit_code").is_none());
    }
    fs::remove_dir_all(&home).ok();
}

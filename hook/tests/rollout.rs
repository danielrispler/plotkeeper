// Seam (#856): the hook binary fed a Codex `Stop`, with the rollout file its `transcript_path` names on
// disk. It adds the input tokens of the rollout's latest `token_count` record as `context_tokens`
// (`last_token_usage`, cached tokens included), and adds nothing, still logging the line, when it
// cannot. `core/tests/fixtures/codex/context/` is a real interactive `codex` run (Codex 0.172.0, #862): its hook
// lines and its rollout trimmed to the `event_msg` records.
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
    let log = fs::read_to_string(studio_hook::event_log(home)).unwrap();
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
        fs::read_to_string(studio_hook::event_log(&home))
            .unwrap()
            .lines()
            .count(),
        2
    );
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
    let started = Instant::now();
    let lines = logged(&home, &stop(&home, fifo.to_str().unwrap().into()));
    assert!(
        started.elapsed() < Duration::from_millis(2500),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(lines.len(), 1);
    assert!(lines[0].get("context_tokens").is_none());
    fs::remove_dir_all(&home).ok();
}

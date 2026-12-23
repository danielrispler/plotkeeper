//! Saved state beside a pruned event log (danielrispler/plotkeeper#134, spec #1072): a prune deletes whole day files and
//! moves no line, so it keeps the saved state, whose rows read their details by their positions in the days kept.

use serde_json::{Value, json};
use std::fs;
use studio_core::Studio;
use studio_hook::{prune, state_file};

const DAY: u64 = 24 * 60 * 60 * 1000;
/// 2026-12-02T12:00:00Z.
const NOW: u64 = 1_796_169_600_000 + DAY / 2;
const OLD: &str = "0a1b2c3d-0000-4000-8000-000000000001";
const NEW: &str = "0a1b2c3d-0000-4000-8000-000000000002";

fn line(session: &str, name: &str, ms: u64, extra: Value) -> String {
    let mut line = json!({
        "session_id": session,
        "hook_event_name": name,
        "cwd": "/w/app",
        "prompt_id": "p1",
        "studio_received_ms": ms,
    });
    line.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    format!("{line}\n")
}

fn call(session: &str, id: &str, tool: &str, input: Value, response: Value, ms: u64) -> String {
    let both = json!({ "tool_name": tool, "tool_input": input, "tool_use_id": id });
    let mut end = both.clone();
    end["tool_response"] = response;
    line(session, "PreToolUse", ms, both) + &line(session, "PostToolUse", ms + 500, end)
}

/// The log's two days: the old one, 40 days before `NOW`, and yesterday's.
fn days() -> [(&'static str, String); 2] {
    let old = NOW - 40 * DAY;
    let now = NOW - DAY;
    let old_day = [
        line(OLD, "UserPromptSubmit", old, json!({ "prompt": "old" })),
        call(
            OLD,
            "o1",
            "Read",
            json!({ "file_path": "/w/old.rs" }),
            json!({ "file": { "content": "x" } }),
            old + 1_000,
        ),
        call(
            NEW,
            "n0",
            "Bash",
            json!({ "command": "cargo test" }),
            json!({ "stdout": "an old day's output", "stderr": "" }),
            old + 2_000,
        ),
    ];
    let new_day = [
        line(NEW, "UserPromptSubmit", now, json!({ "prompt": "new" })),
        call(
            NEW,
            "e1",
            "Edit",
            json!({ "file_path": "/w/app/a.rs" }),
            json!({
                "filePath": "/w/app/a.rs",
                "originalFile": "the whole file\n",
                "structuredPatch": [{ "oldStart": 1, "lines": ["-a", "+b"] }],
            }),
            now + 1_000,
        ),
        call(
            NEW,
            "c1",
            "Bash",
            json!({ "command": "cargo test" }),
            json!({ "stdout": "test result: ok. 3 passed", "stderr": "" }),
            now + 3_000,
        ),
        call(
            NEW,
            "q1",
            "AskUserQuestion",
            json!({ "questions": [{ "question": "Which one?", "options": [{ "label": "A" }] }] }),
            json!({ "answers": { "Which one?": "A" } }),
            now + 5_000,
        ),
    ];
    [
        ("2026-10-23.jsonl", old_day.concat()),
        ("2026-12-01.jsonl", new_day.concat()),
    ]
}

/// A studio that read the day files `days` in order, as the read loop does.
fn replayed(days: &[(&str, String)]) -> Studio {
    let mut studio = Studio::default();
    for (file, text) in days {
        studio.next_file(file);
        text.split_inclusive('\n').for_each(|l| studio.replay(l));
    }
    studio
}

/// After a prune, the saved state stays and every row of a kept day reads its details by its position; a row of the
/// deleted day reads none, and no error.
#[test]
fn after_a_prune_the_saved_state_stays_and_each_row_of_a_kept_day_reads_its_details() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events");
    fs::create_dir_all(&path).unwrap();
    for (file, text) in days() {
        fs::write(path.join(file), text).unwrap();
    }
    let studio = replayed(&days());
    fs::write(state_file(&path), studio.save()).unwrap();

    let deleted = prune(&path, NOW, "2026-12-01.jsonl").unwrap();

    assert_eq!(deleted, [path.join("2026-10-23.jsonl")]);
    assert!(state_file(&path).exists(), "the saved state stays");
    assert!(
        studio.session(OLD).is_some(),
        "the state keeps the old day's session"
    );
    let ledger = &studio.session(NEW).expect("the session").ledger;
    assert_eq!(ledger.rows().len(), 4);
    assert_eq!(
        ledger.row(None, "n0").unwrap().details(&path).unwrap(),
        studio_core::Details::default(),
        "a row of the deleted day reads nothing"
    );
    let details = |call: &str| ledger.row(None, call).unwrap().details(&path).unwrap();

    let edit = details("e1").end.unwrap();
    assert_eq!(
        edit["tool_response"]["structuredPatch"][0]["lines"],
        json!(["-a", "+b"])
    );
    let check = details("c1").end.unwrap();
    assert_eq!(
        check["tool_response"]["stdout"],
        "test result: ok. 3 passed"
    );
    let ask = details("q1");
    assert_eq!(
        ask.end.unwrap()["tool_response"]["answers"]["Which one?"],
        "A"
    );
    assert_eq!(ask.start.unwrap()["tool_name"], "AskUserQuestion");
}

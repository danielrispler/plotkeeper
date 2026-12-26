//! What the hook reads from a Codex session's rollout file, from the file's end, as Codex's payloads leave it out:
//!
//! - its context size (#856; spec #853, "Context size"): the input tokens of the latest call, which Codex counts with its
//!   cached tokens included (`last_token_usage.input_tokens` of the latest `token_count` record);
//! - a command's exit code (#1670): the `exit_code` of its `item_completed` record.

use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

/// How much of the file's end is read, tried in turn: a rollout holds a `token_count` after every model call, and a
/// command's record is written just before its hook runs, so both are near the end, and a file whose last 4 MiB hold
/// none is read no further.
const WINDOWS: [u64; 3] = [64 << 10, 512 << 10, 4 << 20];

/// The input tokens of the latest `token_count` record of the rollout file at `path` that has a
/// count (a record's `info` is null before the first model call).
pub fn context_tokens(path: &str) -> Option<u64> {
    latest(path, "\"token_count\"", |payload| {
        (payload["type"] == "token_count").then_some(())?;
        payload["info"]["last_token_usage"]["input_tokens"].as_u64()
    })
}

/// The exit code of the command whose call is `id`, from its record in the rollout file at `path`. `None` when the file
/// has no such record: Codex writes none for a few commands, most of them ones its sandbox refused.
pub fn exit_code(path: &str, id: &str) -> Option<i32> {
    latest(path, id, |payload| {
        let item = &payload["item"];
        let ours = payload["type"] == "item_completed"
            && item["type"] == "CommandExecution"
            && item["id"] == id;
        // A Windows code over `i32::MAX` keeps its bits, as Windows' own APIs give it.
        ours.then(|| item["exit_code"].as_i64())?
            .map(|code| code as i32)
    })
}

/// What `read` takes from the payload of the latest record it takes anything from, of those whose line holds `named`.
fn latest<T>(path: &str, named: &str, read: impl Fn(&Value) -> Option<T>) -> Option<T> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    for window in WINDOWS {
        let start = len.saturating_sub(window);
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut tail = Vec::new();
        file.by_ref().take(window).read_to_end(&mut tail).ok()?;
        let text = String::from_utf8_lossy(&tail);
        // A window that starts inside a line leaves that line out.
        let mut lines = text.lines();
        if start > 0 {
            lines.next();
        }
        let found = lines.rev().filter(|l| l.contains(named)).find_map(|line| {
            let record: Value = serde_json::from_str(line).ok()?;
            read(&record["payload"])
        });
        if found.is_some() || start == 0 {
            return found;
        }
    }
    None
}

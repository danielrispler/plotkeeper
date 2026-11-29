//! A Codex session's context size, read from its rollout file (#856; spec #853, "Context size"): the
//! input tokens of the latest call, which Codex counts with its cached tokens included
//! (`last_token_usage.input_tokens` of the latest `token_count` record).

use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

/// How much of the file's end is read, tried in turn: a rollout holds a `token_count` after every
/// model call, so the latest one is near the end, and a file whose last 4 MiB hold none is read no
/// further.
const WINDOWS: [u64; 3] = [64 << 10, 512 << 10, 4 << 20];

/// The input tokens of the latest `token_count` record of the rollout file at `path` that has a
/// count (a record's `info` is null before the first model call), read from the file's end.
pub fn context_tokens(path: &str) -> Option<u64> {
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
        let found = lines
            .rev()
            .filter(|l| l.contains("\"token_count\""))
            .find_map(count);
        if found.is_some() || start == 0 {
            return found;
        }
    }
    None
}

fn count(line: &str) -> Option<u64> {
    let record: Value = serde_json::from_str(line).ok()?;
    let payload = &record["payload"];
    if payload["type"] != "token_count" {
        return None;
    }
    payload["info"]["last_token_usage"]["input_tokens"].as_u64()
}

//! Measurements from a First map or Law draft CLI result and session transcript (#1245).

use serde_json::Value;
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    path::Path,
};

#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct RunFingerprint {
    pub model: Option<String>,
    pub turns: Option<u64>,
    pub cost_usd: Option<f64>,
    pub duration_ms: Option<u64>,
    pub cache_written: Option<u64>,
    pub cache_read: Option<u64>,
    pub transcript: Option<TranscriptFingerprint>,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct TranscriptFingerprint {
    pub cli_version: Option<String>,
    pub tool_calls: usize,
    pub files_read: Vec<String>,
    pub facts_cache_hit: Option<bool>,
}

/// Parses the CLI's JSON result and optional JSONL transcript without filesystem access.
/// Pass the estimated group facts token count when the run used group facts.
pub fn parse(
    result: &Value,
    transcript: Option<&str>,
    facts_tokens: Option<u64>,
) -> RunFingerprint {
    let usage = &result["usage"];
    // As in the runner, attribute the run to the model that cost the most.
    let model = result["modelUsage"].as_object().and_then(|models| {
        models
            .iter()
            .min_by(|(_, a), (_, b)| {
                let cost = |value: &Value| value["costUSD"].as_f64().unwrap_or_default();
                cost(b).total_cmp(&cost(a))
            })
            .map(|(model, _)| model.clone())
    });
    RunFingerprint {
        model,
        turns: result["num_turns"].as_u64(),
        cost_usd: result["total_cost_usd"].as_f64(),
        duration_ms: result["duration_ms"].as_u64(),
        cache_written: usage["cache_creation_input_tokens"].as_u64(),
        cache_read: usage["cache_read_input_tokens"].as_u64(),
        transcript: transcript.and_then(|text| parse_transcript(text, facts_tokens)),
    }
}

fn parse_transcript(text: &str, facts_tokens: Option<u64>) -> Option<TranscriptFingerprint> {
    let mut cli_version = None;
    let mut first_message_id = None;
    let mut first_cache_read = None;
    let mut tool_ids = HashSet::new();
    let mut tool_calls = 0;
    let mut files_read = BTreeSet::new();
    let mut has_messages = false;

    for entry in text
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
    {
        if cli_version.is_none() {
            cli_version = entry["version"].as_str().map(str::to_owned);
        }
        let kind = entry["type"].as_str();
        has_messages |= matches!(kind, Some("assistant" | "user"));
        let message = &entry["message"];
        if kind != Some("assistant") || message["model"].as_str() == Some("<synthetic>") {
            continue;
        }

        // A request can span several entries with the same message ID.
        if let Some(id) = message["id"].as_str() {
            let first = first_message_id.get_or_insert_with(|| id.to_owned());
            if first == id {
                first_cache_read =
                    first_cache_read.max(message["usage"]["cache_read_input_tokens"].as_u64());
            }
        }

        for block in message["content"].as_array().into_iter().flatten() {
            if block["type"].as_str() != Some("tool_use") {
                continue;
            }
            if block["id"]
                .as_str()
                .is_some_and(|id| !tool_ids.insert(id.to_owned()))
            {
                continue;
            }
            tool_calls += 1;
            if block["name"].as_str() == Some("Read")
                && let Some(path) = block["input"]["file_path"].as_str()
            {
                files_read.insert(path.to_owned());
            }
        }
    }

    (has_messages || cli_version.is_some()).then(|| TranscriptFingerprint {
        cli_version,
        tool_calls,
        files_read: files_read.into_iter().collect(),
        // The trial counts a hit when the first request reads more than half the facts.
        facts_cache_hit: facts_tokens
            .zip(first_cache_read)
            .map(|(facts, read)| read > facts / 2),
    })
}

/// Looks for the result's session under the Claude Code directory's `projects` folder.
pub fn from_cli_projects(
    result: &Value,
    cli_dir: &Path,
    facts_tokens: Option<u64>,
) -> RunFingerprint {
    let transcript = result["session_id"]
        .as_str()
        .and_then(|session| read_transcript(cli_dir, session));
    parse(result, transcript.as_deref(), facts_tokens)
}

fn read_transcript(cli_dir: &Path, session: &str) -> Option<String> {
    // Claude Code uses UUIDs. Validate before using the ID as a filename on any platform.
    if session.len() != 36
        || !session.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    {
        return None;
    }
    let projects = cli_dir.join("projects");
    if !fs::symlink_metadata(&projects).ok()?.is_dir() {
        return None;
    }

    let name = format!("{session}.jsonl");
    fs::read_dir(projects).ok()?.flatten().find_map(|project| {
        if !project.file_type().ok()?.is_dir() {
            return None;
        }
        let path = project.path().join(&name);
        if !fs::symlink_metadata(&path).ok()?.is_file() {
            return None;
        }
        fs::read_to_string(path).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SESSION: &str = "f5035f46-06b7-4e98-a9fb-700000000245";
    const TRANSCRIPT: &str = r#"
{"type":"user","version":"2.1.400","message":{"content":"Draft the map"}}
{"type":"assistant","message":{"id":"msg_1","usage":{"cache_read_input_tokens":100},"content":[{"type":"text","text":"I'll inspect the entry point."}]}}
{"type":"assistant","message":{"id":"msg_1","usage":{"cache_read_input_tokens":501},"content":[{"type":"tool_use","id":"toolu_1","name":"Read","input":{"file_path":"/repo/src/main.rs"}}]}}
{"type":"assistant","message":{"id":"msg_2","usage":{"cache_read_input_tokens":1800},"content":[{"type":"tool_use","id":"toolu_2","name":"Grep","input":{"pattern":"main","path":"/repo/src"}},{"type":"tool_use","id":"toolu_3","name":"Read","input":{"file_path":"/repo/src/main.rs"}}]}}
"#;

    fn result() -> Value {
        json!({
            "type": "result",
            "session_id": SESSION,
            "num_turns": 3,
            "total_cost_usd": 0.42,
            "duration_ms": 4231,
            "duration_api_ms": 3900,
            "usage": {
                "cache_creation_input_tokens": 700,
                "cache_read_input_tokens": 2301
            },
            "modelUsage": {
                "claude-haiku": {"costUSD": 0.02},
                "claude-opus": {"costUSD": 0.40}
            }
        })
    }

    #[test]
    fn result_and_transcript_supply_the_run_fingerprint() {
        for (facts_tokens, facts_cache_hit) in [
            (Some(1000), Some(true)),
            (Some(1002), Some(false)),
            (None, None),
        ] {
            assert_eq!(
                parse(&result(), Some(TRANSCRIPT), facts_tokens),
                RunFingerprint {
                    model: Some("claude-opus".into()),
                    turns: Some(3),
                    cost_usd: Some(0.42),
                    duration_ms: Some(4231),
                    cache_written: Some(700),
                    cache_read: Some(2301),
                    transcript: Some(TranscriptFingerprint {
                        cli_version: Some("2.1.400".into()),
                        tool_calls: 3,
                        files_read: vec!["/repo/src/main.rs".into()],
                        facts_cache_hit,
                    }),
                }
            );
        }
    }

    #[test]
    fn lookup_only_reads_the_matching_transcript_in_projects() {
        use std::fs;

        let cli = tempfile::tempdir().unwrap();
        let project = cli.path().join("projects/-repo");
        fs::create_dir_all(&project).unwrap();
        let transcript = project.join(format!("{SESSION}.jsonl"));
        let outside = cli.path().join(format!("{SESSION}.jsonl"));
        fs::write(&outside, TRANSCRIPT).unwrap();
        fs::write(project.join("other-session.jsonl"), TRANSCRIPT).unwrap();

        let result = result();
        let result_only = parse(&result, None, Some(1000));
        assert_eq!(
            from_cli_projects(&result, cli.path(), Some(1000)),
            result_only
        );

        let mut traversal = result.clone();
        traversal["session_id"] = json!(format!("../../{SESSION}"));
        assert_eq!(
            from_cli_projects(&traversal, cli.path(), Some(1000)),
            result_only
        );

        // Unix only: creating a symlink on Windows can require extra privileges.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, &transcript).unwrap();
            assert_eq!(
                from_cli_projects(&result, cli.path(), Some(1000)),
                result_only
            );
            fs::remove_file(&transcript).unwrap();
        }

        for unreadable in [b"\xff".as_slice(), b"invalid JSON"] {
            fs::write(&transcript, unreadable).unwrap();
            assert_eq!(
                from_cli_projects(&result, cli.path(), Some(1000)),
                result_only
            );
        }

        fs::write(&transcript, TRANSCRIPT).unwrap();
        assert_eq!(
            from_cli_projects(&result, cli.path(), Some(1000)),
            parse(&result, Some(TRANSCRIPT), Some(1000)),
        );
    }
}

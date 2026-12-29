//! The Copilot adapter (#361; spec #320, Harnesses): turns one of Copilot's hook lines, from its CLI
//! or VS Code's agent, into the core's neutral `Event`. Copilot's event names, tool names and fields
//! stay here.
//!
//! Copilot sends each payload in one of two casings, by the casing of the event name its entry is
//! wired to (https://docs.github.com/en/copilot/reference/hooks-configuration, read 2026-11-23):
//! camelCase names (`sessionStart`, `preToolUse`, …) get camelCase payloads (`sessionId`,
//! `toolName`, `toolArgs` as a JSON string) with no event name in them, and PascalCase names
//! (`SessionStart`, `PreToolUse`, …) get snake_case payloads (`hook_event_name`, `session_id`,
//! `tool_input`) with Claude-style tool names. Install wires the camelCase names, and each entry
//! passes its event as `--event`, which the hook stores as `studio_event`. VS Code's agent (1.139.1,
//! #423's trial) runs those same entries but sends snake_case payloads with a PascalCase
//! `hook_event_name`, an ISO `timestamp`, a `tool_use_id` and its own tool names. Copilot CLI's
//! payloads have no tool call id, and neither has a turn id or a model, so a call is known by its
//! tool and arguments, and turns by their prompts and stops.

use crate::event::{Capabilities, Event, Happened, Start, Tool, ToolKind, TranscriptFormat};
use crate::ledger::Bytes;
use crate::transcript::unix_ms;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// The name Copilot's hook entries pass (`--agent copilot`), which its lines carry.
pub(crate) const COPILOT: &str = "copilot";

/// What Copilot reports: its prompts, tool calls and turn ends, and its `notification`s, which say a
/// permission prompt or a question waits on Daniel (#862). Its `permissionRequest` payload is
/// not documented, so install does not wire it; no reply text, model or
/// permission mode reach its hooks, so a turn's reply is read from its transcript (#369), which is
/// read for nothing else. The hook maps its turns, so they have trees (#860).
pub const CAPABILITIES: Capabilities = Capabilities {
    agent: COPILOT,
    asks: true,
    background_tasks: false,
    replies: false,
    permission_mode: false,
    durations: false,
    transcript_version: false,
    program_version: false,
    transcript_model: false,
    context: false,
    turn_trees: true,
    empty_window_starts: false,
    repeats_prompt_ids: false,
    turn_ends_in_file: false,
    transcript_format: TranscriptFormat::Unread,
};

/// The fields of a Copilot hook payload the core reads, in either casing; the rest is ignored.
#[derive(Deserialize)]
struct Raw {
    #[serde(alias = "sessionId")]
    session_id: String,
    /// The event, in a snake_case payload.
    hook_event_name: Option<String>,
    /// The event the hook entry named (`--event`), for a camelCase payload, which has none.
    studio_event: Option<String>,
    #[serde(default)]
    cwd: String,
    #[serde(default, alias = "transcriptPath")]
    transcript_path: String,
    #[serde(default)]
    prompt: String,
    /// The start of a session: `startup`, `resume` or `new`.
    #[serde(default)]
    source: String,
    #[serde(alias = "toolName")]
    tool_name: Option<String>,
    /// An object in snake_case payloads, a JSON string in camelCase ones.
    #[serde(default, alias = "toolArgs")]
    tool_input: Value,
    /// When Copilot sent the event: ms from Copilot CLI, an ISO string from VS Code's agent (#423).
    #[serde(default)]
    timestamp: Value,
    /// A `notification`'s kind: `permission_prompt`, `elicitation_dialog` or `agent_idle`.
    #[serde(default, alias = "notificationType")]
    notification_type: String,
    #[serde(default)]
    studio_received_ms: u64,
    studio_pid: Option<u32>,
    /// The terminal the agent runs in, from the hook (spec #873).
    studio_terminal: Option<crate::Terminal>,
    /// The trees the hook recorded for the turn, as for Claude Code's (#426).
    #[serde(default)]
    studio_turn_start: BTreeMap<String, String>,
    #[serde(default)]
    studio_turn_end: BTreeMap<String, String>,
    studio_touched_roots: Option<Vec<String>>,
}

/// The event of Copilot hook line `line`; an error when it has no Copilot payload's shape.
pub(crate) fn parse(line: &str) -> Result<Event, serde_json::Error> {
    let raw = serde_json::from_str::<Raw>(line)?;
    if raw.hook_event_name.is_none() && raw.studio_event.is_none() {
        return Err(serde::de::Error::custom("a Copilot line names no event"));
    }
    Ok(adapt(raw))
}

/// A call's id: Copilot gives none, so its tool and arguments, which its start and end both carry.
// shortcut: two calls of one tool with the same arguments at once share an id.
fn call_id(name: &str, input: &Value) -> String {
    // FNV-1a, stable across builds, unlike the standard library's hasher.
    let text = format!("{name}\0{input}");
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("copilot-{hash:016x}")
}

/// The tools that read a file: Copilot CLI's, Claude's in a snake_case payload, and VS Code's agent's.
const READS: [&str; 3] = ["view", "Read", "read_file"];

/// What a call of tool `name` is: Copilot CLI's names, Claude's in a snake_case payload, and VS Code's
/// agent's (#423's trial).
pub(crate) fn kind(name: &str) -> ToolKind {
    match name {
        "bash" | "Bash" | "run_in_terminal" => ToolKind::Command,
        "edit" | "create" | "apply_patch" | "Edit" | "Write" | "insert_edit_into_file" => {
            ToolKind::Edit
        }
        _ => ToolKind::Other,
    }
}

fn tool(raw: &Raw) -> Tool {
    let name = raw.tool_name.clone().unwrap_or_default();
    let input = match &raw.tool_input {
        Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| text.clone().into()),
        other => other.clone(),
    };
    let kind = kind(&name);
    // VS Code's agent names the file in `filePath`; Copilot CLI's `apply_patch` takes the patch
    // itself, which names its files.
    let file = || {
        ["path", "file_path", "filePath"]
            .iter()
            .find_map(|k| input[k].as_str().map(String::from))
    };
    let paths = match kind {
        ToolKind::Edit => Some(crate::patch::paths_of(&input))
            .filter(|paths| !paths.is_empty())
            .unwrap_or_else(|| file().into_iter().collect()),
        _ => Vec::new(),
    };
    Tool {
        paths,
        read: READS.contains(&name.as_str()).then(file).flatten(),
        command: (kind == ToolKind::Command)
            .then(|| input["command"].as_str().map(Into::into))
            .flatten(),
        input,
        name,
        kind,
    }
}

fn adapt(raw: Raw) -> Event {
    let name = raw
        .hook_event_name
        .as_deref()
        .or(raw.studio_event.as_deref());
    let mut happened = Vec::new();
    let call = || {
        let tool = tool(&raw);
        let id = call_id(&tool.name, &tool.input);
        (tool, id)
    };
    match name.unwrap_or_default() {
        "sessionStart" | "SessionStart" => {
            happened.push(Happened::SessionStart);
            happened.push(Happened::StartedFrom(match raw.source.as_str() {
                "resume" => Start::Resume,
                _ => Start::Other,
            }));
        }
        "sessionEnd" | "SessionEnd" => happened.push(Happened::SessionEnd),
        "userPromptSubmitted" | "UserPromptSubmit" => happened.push(Happened::TurnStart {
            prompt: raw.prompt.clone(),
            origin: None,
        }),
        "agentStop" | "Stop" => {
            happened.push(Happened::TranscriptReply(raw.timestamp.clone()));
            happened.push(Happened::TurnEnd);
        }
        "preToolUse" | "PreToolUse" => {
            let (tool, id) = call();
            happened.push(Happened::ToolStart { tool, id });
        }
        "postToolUse" | "PostToolUse" => {
            let (tool, id) = call();
            happened.push(Happened::ToolEnd {
                tool,
                id,
                failed: false,
            });
        }
        // Copilot shows a permission prompt or asks a question: it waits on Daniel until its call ends.
        // The notification names no call, and comes right after its call's `preToolUse`, so it is the
        // latest call's: a call Copilot refused earlier sends no `postToolUse`, and must not hold it.
        // `agent_idle`, and any kind not known, is not read: a pause alone is no ask (#862).
        "notification" | "Notification" => match raw.notification_type.as_str() {
            "permission_prompt" => happened.push(Happened::CallNotice {
                id: None,
                on: crate::WaitingOn::Permission,
            }),
            "elicitation_dialog" => happened.push(Happened::CallNotice {
                id: None,
                on: crate::WaitingOn::Question { text: None },
            }),
            _ => {}
        },
        "postToolUseFailure" | "PostToolUseFailure" => {
            let (tool, id) = call();
            happened.push(Happened::ToolEnd {
                tool,
                id,
                failed: true,
            });
        }
        _ => {}
    }
    // Copilot has no turn id: a turn is keyed by its prompt's time, as the hook keys it (#860).
    let prompt_id = match (name.unwrap_or_default(), &raw.timestamp) {
        ("userPromptSubmitted" | "UserPromptSubmit", Value::String(at)) => Some(at.clone()),
        ("userPromptSubmitted" | "UserPromptSubmit", at @ Value::Number(_)) => Some(at.to_string()),
        _ => None,
    };
    Event {
        session_id: raw.session_id,
        agent_id: None,
        agent_type: None,
        cwd: raw.cwd,
        transcript_path: raw.transcript_path,
        prompt_id,
        studio_received_ms: raw.studio_received_ms,
        studio_pid: raw.studio_pid,
        studio_terminal: raw.studio_terminal,
        studio_turn_start: raw.studio_turn_start,
        studio_turn_end: raw.studio_turn_end,
        studio_touched_roots: raw.studio_touched_roots,
        capabilities: CAPABILITIES,
        line: Bytes::default(),
        happened,
    }
}

/// Reads the reply a `Happened::TranscriptReply` of `event` stands for, from the records from `since` on
/// (`Session::reads_since`); empty when there is none, as before the session's first prompt.
pub(crate) fn read_reply(event: &mut Event, since: Option<u64>) {
    for happened in &mut event.happened {
        if let Happened::TranscriptReply(stopped) = happened {
            let found =
                since.and_then(|since| final_response(&event.transcript_path, stopped, since));
            *happened = Happened::Reply(found.unwrap_or_default());
        }
    }
}

/// The reply of the turn whose `agentStop` was sent at `timestamp`, from Copilot's transcript at
/// `path`: the last `assistant.message` with text after the turn's `user.message` and before the
/// stop. Copilot CLI's numeric `timestamp` finds the `hook.start` that logged that `agentStop`'s
/// input; VS Code's ISO one is placed among the records by their own `timestamp`. A transcript read
/// live may not yet hold the stop's record, so with none found it is the last such message. A record from before `since`, or
/// with no time, is passed over (#1537). `None` when the turn has none or the transcript cannot be read.
fn final_response(path: &str, timestamp: &Value, since: u64) -> Option<String> {
    let mut last = None;
    for record in crate::agy::records(path)? {
        let written = record["timestamp"].as_str().and_then(unix_ms);
        if written.is_none_or(|at| at < since) {
            continue;
        }
        // VS Code's agent logs no hook records, and its `timestamp` is ISO in the format of its
        // transcript's own (#423), so a later record is of a later turn.
        if let (Some(stop), Some(at)) = (timestamp.as_str(), record["timestamp"].as_str())
            && at > stop
        {
            return last;
        }
        match record["type"].as_str() {
            Some("user.message") => last = None,
            Some("assistant.message") => {
                if let Some(text) = record["data"]["content"].as_str().map(str::trim)
                    && !text.is_empty()
                {
                    last = Some(text.to_owned());
                }
            }
            Some("hook.start")
                if record["data"]["hookType"] == "agentStop"
                    && timestamp.is_u64()
                    && record["data"]["input"]["timestamp"] == *timestamp =>
            {
                return last;
            }
            _ => {}
        }
    }
    last
}

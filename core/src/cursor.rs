//! The Cursor adapter (#362; spec #320, Harnesses): turns one of Cursor's hook lines, from its IDE or its
//! CLI (`agent`), into the core's neutral `Event`. Cursor's event names, tool names and fields stay here.
//!
//! Cursor's hooks have their own names (https://cursor.com/docs/hooks, read 2026-11-23): every payload
//! has `conversation_id`, the session, `generation_id`, which changes with each user message and is read
//! as the prompt id, `hook_event_name`, `model`, `cursor_version`, `workspace_roots` and
//! `transcript_path`. Install wires only the events that wait on no answer: `preToolUse` and the other
//! permission hooks block the action on an empty reply, so a call is recorded whole at its
//! `postToolUse` or `postToolUseFailure`, which carry its `tool_use_id`.

use crate::event::{Capabilities, Event, Happened, Start, Tool, ToolKind, TranscriptFormat};
use crate::ledger::Bytes;
use crate::paths;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// The name Cursor's hook entries pass (`--agent cursor`), which its lines carry.
pub(crate) const CURSOR: &str = "cursor";

/// What Cursor reports. No permission or question reaches plotkeeper, as its permission hooks are not
/// wired; every event names the model. Its transcript has no reader here, so no version, model or
/// context size comes from it, and no background task ids. The hook maps its turns, so they have
/// trees (#426; spec #320, "Turn trees and pruning per harness").
pub const CAPABILITIES: Capabilities = Capabilities {
    agent: CURSOR,
    asks: false,
    background_tasks: false,
    replies: false,
    permission_mode: false,
    durations: false,
    transcript_version: false,
    program_version: false,
    transcript_model: false,
    context: false,
    turn_trees: true,
    empty_window_starts: true,
    repeats_prompt_ids: false,
    turn_ends_in_file: false,
    transcript_format: TranscriptFormat::Unread,
};

/// The fields of a Cursor hook payload the core reads; the rest of the line is ignored.
#[derive(Deserialize)]
struct Raw {
    conversation_id: String,
    hook_event_name: String,
    generation_id: Option<String>,
    /// A tool event's folder, which the CLI leaves empty on a `Shell`; other events name only the workspace's roots.
    cwd: Option<String>,
    #[serde(default)]
    workspace_roots: Vec<String>,
    transcript_path: Option<String>,
    model: Option<String>,
    #[serde(default)]
    prompt: String,
    /// The reply of `afterAgentResponse`.
    #[serde(default)]
    text: String,
    /// How a `stop` ended its turn: `completed`, `aborted` or `error`.
    #[serde(default)]
    status: String,
    tool_name: Option<String>,
    #[serde(default)]
    tool_input: Value,
    #[serde(default)]
    tool_use_id: String,
    #[serde(default)]
    studio_received_ms: u64,
    studio_pid: Option<u32>,
    /// Whether the hook ran on Windows, where the desktop app writes a root as `/C:/…` (#1155).
    #[serde(default)]
    studio_windows: bool,
    /// The terminal the agent runs in, from the hook (spec #873).
    studio_terminal: Option<crate::Terminal>,
    /// The trees the hook recorded for the turn, as for Claude Code's (#426).
    #[serde(default)]
    studio_turn_start: BTreeMap<String, String>,
    #[serde(default)]
    studio_turn_end: BTreeMap<String, String>,
    studio_touched_roots: Option<Vec<String>>,
}

/// The event of Cursor hook line `line`; an error when it has no Cursor payload's shape.
pub(crate) fn parse(line: &str) -> Result<Event, serde_json::Error> {
    serde_json::from_str::<Raw>(line).map(adapt)
}

/// What a call of tool `name` is.
// hook/src/lib.rs's `cursor_shaped` keeps a copy of the tool names, as the hook does not depend on core.
pub(crate) fn kind(name: &str) -> ToolKind {
    match name {
        "Write" | "Delete" => ToolKind::Edit,
        "Shell" => ToolKind::Command,
        "Task" => ToolKind::Spawn,
        _ if name.starts_with("MCP:") => ToolKind::External,
        _ => ToolKind::Other,
    }
}

fn tool(raw: &Raw) -> Tool {
    let name = raw.tool_name.clone().unwrap_or_default();
    let input = &raw.tool_input;
    let kind = kind(&name);
    let text = |key: &str| input[key].as_str().map(String::from);
    let file = || text("file_path").or_else(|| text("path"));
    Tool {
        paths: (kind == ToolKind::Edit)
            .then(file)
            .flatten()
            .into_iter()
            .collect(),
        read: (name == "Read").then(file).flatten(),
        command: (kind == ToolKind::Command)
            .then(|| text("command"))
            .flatten(),
        input: input.clone(),
        name,
        kind,
    }
}

fn adapt(raw: Raw) -> Event {
    let mut id = raw.tool_use_id.clone();
    // The desktop app gives a file's `Read` the id of the `Write` after it (#1154's trial), and one id is one row.
    if raw.tool_name.as_deref() == Some("Read") && !id.is_empty() {
        id.push_str(":read");
    }
    let mut happened = Vec::new();
    match raw.hook_event_name.as_str() {
        "sessionStart" => {
            happened.push(Happened::SessionStart);
            happened.push(Happened::StartedFrom(Start::Other));
        }
        "sessionEnd" => happened.push(Happened::SessionEnd),
        "beforeSubmitPrompt" => happened.push(Happened::TurnStart {
            prompt: raw.prompt.clone(),
            origin: None,
        }),
        "afterAgentResponse" => happened.push(Happened::Reply(raw.text.clone())),
        "stop" if raw.status == "aborted" => happened.push(Happened::Interrupted),
        "stop" => happened.push(Happened::TurnEnd),
        // The call is recorded at its end: its start, then its end.
        "postToolUse" | "postToolUseFailure" => {
            happened.push(Happened::ToolStart {
                tool: tool(&raw),
                id: id.clone(),
            });
            happened.push(Happened::ToolEnd {
                tool: tool(&raw),
                id: id.clone(),
                failed: raw.hook_event_name == "postToolUseFailure",
            });
        }
        _ => {}
    }
    if let Some(model) = raw.model.clone().filter(|m| !m.is_empty()) {
        happened.push(Happened::Model(model));
    }
    // A `Shell` call names the folder it ran in, which may lie outside every root.
    // hook/src/lib.rs's `cursor_shaped` keeps a copy, as the hook does not depend on core.
    let ran_in = (raw.tool_name.as_deref() == Some("Shell"))
        .then(|| raw.tool_input["cwd"].as_str().map(String::from))
        .flatten();
    let cwd = [ran_in, raw.cwd]
        .into_iter()
        .flatten()
        .find(|cwd| !cwd.is_empty())
        .or_else(|| raw.workspace_roots.first().cloned())
        .unwrap_or_default();
    let cwd = paths::read(&cwd, raw.studio_windows).into_owned();
    Event {
        session_id: raw.conversation_id,
        agent_id: None,
        agent_type: None,
        cwd,
        transcript_path: raw.transcript_path.unwrap_or_default(),
        prompt_id: raw.generation_id.filter(|g| !g.is_empty()),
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

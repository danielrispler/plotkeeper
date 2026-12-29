//! The Claude Code adapter: turns one of its hook lines into the core's neutral `Event`
//! (danielrispler/plotkeeper#43, decisions 2 and 3). Claude's event names, tool names and markup
//! stay here.

use crate::event::{
    Capabilities, Event, Happened, Spawned, Start, Tool, ToolKind, TranscriptFormat, failure_reason,
};
use crate::ledger::Bytes;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// The name Claude Code's hook entries pass (`--agent claude`), which its lines carry.
pub(crate) const CLAUDE: &str = "claude";

/// What Claude Code reports: everything the core reads today.
pub const CAPABILITIES: Capabilities = Capabilities {
    agent: CLAUDE,
    asks: true,
    background_tasks: true,
    replies: true,
    permission_mode: true,
    durations: true,
    transcript_version: true,
    program_version: false,
    transcript_model: true,
    context: true,
    turn_trees: true,
    empty_window_starts: false,
    repeats_prompt_ids: false,
    turn_ends_in_file: false,
    transcript_format: TranscriptFormat::Claude,
};

/// Tools that ask Daniel in any permission mode, before any `PermissionRequest`.
pub(crate) const QUESTION_TOOL: &str = "AskUserQuestion";
pub(crate) const PLAN_TOOL: &str = "ExitPlanMode";

/// The line the shell appends when Daniel renames a session (`crate::RENAME`), deletes one
/// (`crate::DELETE`), brings one back (`crate::UNHIDE`), clears one off the list (`crate::CLEAR`), answers from a card
/// (`crate::STUDIO_ANSWER`), stops waiting for one (`crate::STUDIO_WAIT_ENDED`), or interrupted a turn
/// (`crate::INTERRUPTED`), and the one that says a turn's round holds questions (`crate::ROUND`).
use crate::{
    CLEAR, DELETE, INTERRUPTED, PROMPT_NAME, RENAME, ROUND, STUDIO_ANSWER, STUDIO_WAIT_ENDED,
    TURN_ENDED, UNHIDE,
};

/// The four fields of a tool response the core reads (danielrispler/Falinks#410, decision 20). The rest, file contents
/// included, is skipped without building a JSON tree.
#[derive(Default, Deserialize)]
struct ToolResponse {
    #[serde(rename = "backgroundTaskId")]
    background_task_id: Option<String>,
    /// On the `PostToolUse` of an `Agent` call, or of a forked `Skill` call, the child's id and status.
    #[serde(rename = "agentId")]
    agent_id: Option<String>,
    status: Option<String>,
    #[serde(default)]
    answers: Value,
}

/// A response that is not a JSON object yields none of the four, and keeps its event.
fn tool_response<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ToolResponse, D::Error> {
    let raw = <&serde_json::value::RawValue>::deserialize(d)?;
    Ok(serde_json::from_str(raw.get()).unwrap_or_default())
}

/// The fields of a hook payload the core reads; the rest of the line is ignored.
#[derive(Deserialize)]
struct Raw {
    session_id: String,
    hook_event_name: String,
    /// The subagent that sent the event, or `None` for the session's own agent.
    agent_id: Option<String>,
    agent_type: Option<String>,
    #[serde(default)]
    prompt: String,
    /// On `Stop`, the session's running tasks.
    #[serde(default)]
    background_tasks: Value,
    #[serde(default)]
    cwd: String,
    tool_name: Option<String>,
    #[serde(default)]
    tool_input: Value,
    #[serde(default)]
    tool_use_id: String,
    #[serde(default, deserialize_with = "tool_response")]
    tool_response: ToolResponse,
    /// A failed call's error, which for a command that ran holds its exit code and output. On a `StopFailure`, the kind of
    /// error, such as `rate_limit`; its `last_assistant_message` is then the error as the terminal shows it.
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_details: Value,
    #[serde(default)]
    last_assistant_message: String,
    /// The session's transcript, whose lines carry Claude Code's version.
    #[serde(default)]
    transcript_path: String,
    #[serde(default)]
    notification_type: String,
    /// Claude Code's id of the prompt the event belongs to, absent until the first user input.
    prompt_id: Option<String>,
    /// The start of a session: `startup`, `resume`, `clear` or `compact`.
    #[serde(default)]
    source: String,
    /// The end of a session: `clear`, `logout`, `prompt_input_exit`, `other` and the like.
    #[serde(default)]
    reason: String,
    #[serde(default)]
    studio_received_ms: u64,
    /// The agent the hook entry named (#355); `None` on a line written before entries named one.
    studio_agent: Option<String>,
    /// The session's permission mode, which `SessionStart` leaves out.
    permission_mode: Option<String>,
    /// On a tool's result, how long its call took.
    duration_ms: Option<u64>,
    /// The agent's process, from the hook (#330).
    studio_pid: Option<u32>,
    /// The terminal the agent runs in, from the hook (spec #873).
    studio_terminal: Option<crate::Terminal>,
    /// The trees the hook recorded at a turn's first touch of each worktree, by root (danielrispler/Falinks#486).
    #[serde(default)]
    studio_turn_start: BTreeMap<String, String>,
    /// The trees the hook recorded at the end of the turn this event ends, by root.
    #[serde(default)]
    studio_turn_end: BTreeMap<String, String>,
    /// The worktree roots the hook found the call touched.
    studio_touched_roots: Option<Vec<String>>,
    /// On the studio's own `StudioRename` line, the session's new name; empty for none.
    #[serde(default)]
    studio_name: String,
    /// On the studio's `StudioRound` line, the turn whose reply asks Daniel (`RoundRequest::id`).
    #[serde(default)]
    studio_turn: String,
    /// On the studio's `StudioClear` line, the session's `last_event_at` as the page saw it; `None` on an older line.
    studio_last_event_at: Option<u64>,
    /// On the answer hook's `StudioAnswer` line, Daniel's answer from the card: `answers` for a
    /// question, `decision` for a plan or a permission.
    #[serde(default)]
    studio_answer: Value,
    /// On a `StudioAnswer` line, the event whose call the answer decides.
    #[serde(default)]
    studio_asked_by: String,
}

/// The event of hook line `line`; an error when it is no Claude Code line: it has another shape, or
/// its hook entry named another agent.
pub(crate) fn parse(line: &str) -> Result<Event, serde_json::Error> {
    let raw = serde_json::from_str::<Raw>(line)?;
    match raw.studio_agent.as_deref() {
        None | Some(CLAUDE) => Ok(adapt(raw)),
        Some(other) => Err(serde::de::Error::custom(format!("a line of {other}"))),
    }
}

/// What a call of tool `name` with `input` is.
pub(crate) fn kind(name: &str, input: &Value) -> ToolKind {
    match name {
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => ToolKind::Edit,
        "Bash" => ToolKind::Command,
        "Agent" => ToolKind::Spawn,
        "Skill" => ToolKind::Skill(input["skill"].as_str().map(Into::into)),
        QUESTION_TOOL => ToolKind::Question,
        PLAN_TOOL => ToolKind::Plan,
        _ if name.starts_with("mcp__") => ToolKind::External,
        _ => ToolKind::Other,
    }
}

fn tool(raw: &Raw) -> Tool {
    let name = raw.tool_name.clone().unwrap_or_default();
    let input = &raw.tool_input;
    let kind = kind(&name, input);
    let path = input["file_path"]
        .as_str()
        .or(input["notebook_path"].as_str());
    Tool {
        paths: (path.filter(|_| kind == ToolKind::Edit).map(Into::into))
            .into_iter()
            .collect(),
        read: (name == "Read").then(|| path.map(Into::into)).flatten(),
        command: (kind == ToolKind::Command)
            .then(|| input["command"].as_str().map(Into::into))
            .flatten(),
        input: input.clone(),
        name,
        kind,
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "left whole when the lint came in (#555); spec #548 names no split of it"
)]
fn adapt(raw: Raw) -> Event {
    let id = raw.tool_use_id.clone();
    let mut happened = Vec::new();
    match raw.hook_event_name.as_str() {
        "SessionStart" => {
            happened.push(Happened::SessionStart);
            happened.push(Happened::StartedFrom(match raw.source.as_str() {
                "clear" => Start::Clear,
                "fork" => Start::Fork,
                "resume" => Start::Resume,
                "compact" => Start::Compact,
                _ => Start::Other,
            }));
        }
        "SessionEnd" => {
            happened.push(Happened::SessionEnd);
            if raw.reason == "clear" {
                happened.push(Happened::EndedByClear);
            }
            if matches!(
                raw.reason.as_str(),
                "process_gone" | "studio_close" | "stale"
            ) {
                happened.push(Happened::WrittenByStudio);
            }
            if raw.reason == "stale" {
                happened.push(Happened::EndedStale);
            }
        }
        "UserPromptSubmit" => {
            happened.push(Happened::TurnStart {
                prompt: raw.prompt.clone(),
                origin: None,
            });
            if raw.prompt.starts_with('/') {
                happened.push(Happened::SkillTyped(raw.prompt.trim_end().into()));
            }
            let reported: Vec<(String, String)> = reported(&raw.prompt)
                .map(|(id, status)| (id.into(), status.into()))
                .collect();
            if !reported.is_empty() {
                happened.push(Happened::TasksReported(reported));
            }
        }
        "Stop" => {
            happened.push(Happened::TurnEnd);
            happened.push(Happened::Reply(raw.last_assistant_message.clone()));
        }
        // An API error or a usage limit ended the turn, which sends no `Stop` (#1672). A subagent's own error ends no turn: its
        // `SubagentStop` ends it.
        "StopFailure" if raw.agent_id.is_none() => {
            let details = raw.error_details.as_str().unwrap_or_default();
            happened.push(Happened::TurnEnd);
            happened.push(Happened::Failed(failure_reason(
                [&raw.last_assistant_message, details],
                &raw.error,
            )));
        }
        "SubagentStop" => {
            happened.push(Happened::SubagentEnd);
            happened.push(Happened::Reply(raw.last_assistant_message.clone()));
        }
        "PreToolUse" => happened.push(Happened::ToolStart {
            tool: tool(&raw),
            id: id.clone(),
        }),
        name @ ("PostToolUse" | "PostToolUseFailure") => {
            let failed = name == "PostToolUseFailure";
            let tool = tool(&raw);
            // A skill with forked execution starts a subagent too, and its response names the
            // child as an `Agent` call's does (danielrispler/plotkeeper#223).
            if !failed
                && matches!(tool.kind, ToolKind::Spawn | ToolKind::Skill(_))
                && let Some(child) = raw.tool_response.agent_id.clone()
            {
                let input = &raw.tool_input;
                let name = match &tool.kind {
                    // As Claude Code's own task list names it: the skill's slash command.
                    ToolKind::Skill(skill) => skill.as_ref().map(|skill| {
                        let args = input["args"].as_str().unwrap_or_default();
                        format!("/{skill} {args}").trim_end().into()
                    }),
                    _ => input["description"].as_str().map(Into::into),
                };
                happened.push(Happened::SubagentSpawned(Spawned {
                    child,
                    call: id.clone(),
                    name,
                    prompt: input["prompt"].as_str().unwrap_or_default().into(),
                    agent_type: input["subagent_type"].as_str().map(Into::into),
                    worktree: input["isolation"] == "worktree",
                    finished: raw.tool_response.status.as_deref() == Some("completed"),
                }));
            }
            happened.push(Happened::ToolEnd {
                tool,
                id: id.clone(),
                failed,
            });
            if failed && raw.error.starts_with("Exit code") {
                happened.push(Happened::ExitedNonZero);
                let code = raw.error["Exit code".len()..].trim_start();
                let digits = code.split(|c: char| !c.is_ascii_digit() && c != '-').next();
                if let Some(code) = digits.and_then(|d| d.parse().ok()) {
                    happened.push(Happened::ExitCode(code));
                }
            }
            if failed && raw.error.contains("doesn't want to proceed") {
                happened.push(Happened::Rejected);
            }
            happened.push(Happened::Answers(raw.tool_response.answers.clone()));
        }
        "PermissionRequest" => happened.push(Happened::PermissionAsked { tool: tool(&raw) }),
        "Notification" => happened.push(match raw.notification_type.as_str() {
            "permission_prompt" => Happened::PermissionNotice,
            // The last two end a wait for the usage limit with the turn not gone on (#1672).
            "idle_prompt" | "quota_auto_resume_disabled" | "quota_auto_resume_stale" => {
                Happened::IdlePrompt
            }
            _ => Happened::OtherNotice,
        }),
        "Elicitation" => happened.push(Happened::ElicitationAsked),
        RENAME => happened.push(Happened::Renamed(raw.studio_name.clone())),
        PROMPT_NAME => happened.push(Happened::PromptNamed(raw.studio_name.clone())),
        ROUND => happened.push(Happened::RoundExtracted(raw.studio_turn.clone())),
        DELETE => happened.push(Happened::Deleted),
        UNHIDE => happened.push(Happened::Unhidden),
        CLEAR => happened.push(Happened::TakenOffList(raw.studio_last_event_at)),
        INTERRUPTED => happened.push(Happened::Interrupted),
        TURN_ENDED => {
            happened.push(Happened::EndedInFile);
            happened.push(Happened::TurnEnd);
            if !raw.error.is_empty() {
                happened.push(Happened::Failed(raw.error.clone()));
            }
        }
        "PermissionDenied" if tool(&raw).kind == ToolKind::Command => {
            happened.push(Happened::CommandBlocked {
                tool: tool(&raw),
                id: id.clone(),
                reason: raw.reason.clone(),
            });
        }
        STUDIO_ANSWER if raw.studio_asked_by == "PermissionDenied" => {
            happened.push(Happened::BlockedAnswered {
                tool: tool(&raw),
                id: id.clone(),
                answer: raw.studio_answer.clone(),
            });
        }
        STUDIO_ANSWER => happened.push(Happened::Answered {
            tool: tool(&raw),
            id: id.clone(),
            answer: raw.studio_answer.clone(),
        }),
        STUDIO_WAIT_ENDED => happened.push(Happened::WaitEnded { tool: tool(&raw) }),
        _ => {}
    }
    if matches!(
        raw.hook_event_name.as_str(),
        INTERRUPTED | TURN_ENDED | STUDIO_ANSWER | STUDIO_WAIT_ENDED
    ) {
        happened.push(Happened::WrittenByStudio);
    }
    if let Some(task) = raw.tool_response.background_task_id.clone() {
        happened.push(Happened::BackgroundTask(task));
    }
    if let Some(tasks) = raw.background_tasks.as_array() {
        let ids = tasks.iter().filter_map(|task| task["id"].as_str());
        happened.push(Happened::BackgroundTasks(ids.map(Into::into).collect()));
    }
    if let Some(mode) = raw.permission_mode.clone() {
        happened.push(Happened::PermissionMode(mode));
    }
    if let Some(ms) = raw.duration_ms {
        happened.push(Happened::Took(ms));
    }
    Event {
        session_id: raw.session_id,
        agent_id: raw.agent_id,
        agent_type: raw.agent_type,
        cwd: raw.cwd,
        transcript_path: raw.transcript_path,
        prompt_id: raw.prompt_id,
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

/// How a prompt names task `id`: in the markup of a wake-up, in other markup (drift), or not at all.
pub(crate) enum Names {
    WakeUp,
    Unrecognised,
    No,
}

/// Whether `prompt` names task `id`. A wake-up names a known task id of the session in markup the
/// studio knows: `<agent-message from="…">` or `<task-id>…</task-id>`. A known id in other markup
/// is drift, and one in plain text is Daniel's.
pub(crate) fn names(prompt: &str, id: &str) -> Names {
    if prompt.contains(&format!("<agent-message from=\"{id}\""))
        || prompt.contains(&format!("<task-id>{id}</task-id>"))
    {
        Names::WakeUp
    } else if prompt.contains(&format!("=\"{id}\"")) || prompt.contains(&format!(">{id}</")) {
        Names::Unrecognised
    } else {
        Names::No
    }
}

/// The tasks a wake-up reports on, each with how it ended: its `<task-id>` and its `<status>`
/// (danielrispler/Falinks#370 note).
fn reported(prompt: &str) -> impl Iterator<Item = (&str, &str)> {
    let notices = prompt.split("<task-notification>").skip(1);
    notices.filter_map(|notice| Some((tag(notice, "task-id")?, tag(notice, "status")?)))
}

/// The exit code a wake-up's summary gives task `id`, as in `Background command "…" completed (exit code 0)`,
/// `… failed with exit code 1` or `… completed (exit code 1: No matches found)`; `None` when it gives none.
pub(crate) fn exit_code_of(prompt: &str, id: &str) -> Option<i32> {
    let notice = prompt
        .split("<task-notification>")
        .skip(1)
        .find(|notice| tag(notice, "task-id") == Some(id))?;
    let (_, after) = tag(notice, "summary")?.rsplit_once("exit code ")?;
    let digits = after
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after.len());
    after[..digits].parse().ok()
}

/// The text of the first `<name>` element in `text`.
fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{name}>"))?;
    Some(rest.split_once(&format!("</{name}>"))?.0)
}

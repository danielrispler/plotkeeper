//! The Codex adapter (#359; spec #320, Harnesses): turns one of Codex's hook lines into the core's
//! neutral `Event`. Codex's event names, tool names and fields stay here.
//!
//! Codex's hooks are near Claude Code's shape (https://learn.chatgpt.com/docs/hooks, read 2026-11-23):
//! every payload has `session_id`, `transcript_path`, `cwd`, `hook_event_name` and `model`, and a
//! turn's events its `turn_id`, which is read as the prompt id. Its own events are `Interrupt`, which
//! ends a turn as the server's `StudioInterrupted` does for Claude Code, and the model-request and
//! compaction events, which install does not wire. The events of a subagent's start and end are not wired either, as each
//! new hook is one more for the user to trust.
//!
//! A subagent's calls come under its session's id with its own `agent_id`, `turn_id`, `model` and session file (#1785). The
//! call that starts one gives its task and not its id, so the task is matched to it by what the session's file says
//! (`codex_session.rs`), and until then by there being only one. The parent's `wait_agent` names nobody either: it returns
//! "Wait completed." for a message as for an end (openai/codex `rust-v0.180.0`, `multi_agents_v2/wait.rs`), so an end is what
//! the files say.

use crate::event::{Capabilities, Event, Happened, Start, Tool, ToolKind, TranscriptFormat};
use crate::ledger::Bytes;
use crate::{SUBAGENT_ENDED, SUBAGENT_STARTED, patch};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// The name Codex's hook entries pass (`--agent codex`), which its lines carry.
pub(crate) const CODEX: &str = "codex";

/// Codex's question call, which returns `{"accepted":true}` at once; Codex then sleeps until the answer, which comes
/// as a `UserPromptSubmit` of the same turn whose prompt starts with `ANSWER` (#1435's trial, Codex 0.179.0).
const QUESTION_TOOL: &str = "request_user_input_async";
const ANSWER: &str = "<send_user_message_question_reply>";
const ANSWER_END: &str = "</send_user_message_question_reply>";
/// Codex's other question call, which waits for the answer and returns it (#1463, Codex 0.179.0). Codex picks either.
const BLOCKING_QUESTION_TOOL: &str = "request_user_input";
/// Its call that starts a subagent, as its hooks name it: the tool's namespace, then its name, with nothing between.
const SPAWN_TOOL: &str = "collaborationspawn_agent";

/// What Codex reports. Its `PermissionRequest` waits on Daniel, and every turn's event names the
/// permission mode and the model. Of its session file (a rollout) only the ends of its turns, which subagents started and how they
/// ended, Codex's version and a count of unknown lines are read (`codex_session.rs`, #1783, #1785), so its transcript is `Unread`; its context size comes on a `Stop` line, which the hook adds from the
/// rollout (#856). No call durations and no background task ids. The hook maps
/// its turns, so they have trees (#426; spec #320, "Turn trees and pruning per harness").
pub const CAPABILITIES: Capabilities = Capabilities {
    agent: CODEX,
    asks: true,
    background_tasks: false,
    replies: false,
    permission_mode: true,
    durations: false,
    transcript_version: false,
    program_version: false,
    transcript_model: false,
    context: true,
    turn_trees: true,
    empty_window_starts: false,
    repeats_prompt_ids: false,
    turn_ends_in_file: true,
    transcript_format: TranscriptFormat::Unread,
};

/// The fields of a Codex hook payload the core reads; the rest of the line is ignored.
#[derive(Deserialize)]
struct Raw {
    session_id: String,
    hook_event_name: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    transcript_path: String,
    model: Option<String>,
    permission_mode: Option<String>,
    /// The turn the event belongs to, on a turn's events.
    turn_id: Option<String>,
    /// The subagent that sent the line, whose `turn_id` is its own and not one of its session's.
    agent_id: Option<String>,
    agent_type: Option<String>,
    #[serde(default)]
    prompt: String,
    /// The start of a session: `startup`, `resume`, `clear`, `compact` or `fork`.
    #[serde(default)]
    source: String,
    tool_name: Option<String>,
    #[serde(default)]
    tool_input: Value,
    #[serde(default)]
    tool_response: Value,
    #[serde(default)]
    tool_use_id: String,
    #[serde(default)]
    last_assistant_message: String,
    /// The latest call's input tokens, cached ones included, which the hook reads from the rollout
    /// at a `Stop` (#856).
    context_tokens: Option<u64>,
    /// The exit code of a `PostToolUse`'s command, which the hook reads from the rollout (#1670).
    exit_code: Option<i32>,
    /// The subagent that one of the server's own lines is about, and how it ended.
    #[serde(default)]
    studio_subagent: String,
    #[serde(default)]
    studio_status: String,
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

/// The event of Codex hook line `line`; an error when it has no Codex payload's shape.
pub(crate) fn parse(line: &str) -> Result<Event, serde_json::Error> {
    Ok(adapt(serde_json::from_str::<Raw>(line)?))
}

/// What a call of tool `name` is.
pub(crate) fn kind(name: &str) -> ToolKind {
    match name {
        "apply_patch" => ToolKind::Edit,
        "Bash" => ToolKind::Command,
        SPAWN_TOOL => ToolKind::Spawn,
        _ if name.starts_with("mcp__") => ToolKind::External,
        _ => ToolKind::Other,
    }
}

fn tool(raw: &Raw) -> Tool {
    let name = raw.tool_name.clone().unwrap_or_default();
    let input = &raw.tool_input;
    // `Bash` and `apply_patch` both carry their text in `command`.
    let command = input["command"].as_str();
    let kind = kind(&name);
    Tool {
        paths: if kind == ToolKind::Edit {
            patch::paths_of(input)
        } else {
            Vec::new()
        },
        // Codex has no read tool: it reads through the shell (`shell_reads`).
        read: None,
        command: (kind == ToolKind::Command)
            .then(|| command.map(Into::into))
            .flatten(),
        input: input.clone(),
        name,
        kind,
    }
}

/// The files the programs of a command said were not there, in its `output`: `cat: a.rs: No such file or directory`, or
/// GNU's `head: cannot open 'a.rs' for reading: …` and `sed: can't read a.rs: …`.
fn not_found(output: &str) -> Vec<String> {
    let named = output.lines().filter_map(|line| {
        let line = line.strip_suffix(": No such file or directory")?;
        // The program's name comes before it, but for `less`; a file's unfinished last line may come before that.
        let said = line.rsplit_once(": ").map_or(line, |(_, said)| said);
        let name = said
            .strip_prefix("can't read ")
            .or_else(|| {
                said.strip_prefix("cannot open ")?
                    .strip_suffix(" for reading")
            })
            .unwrap_or(said);
        Some(name.trim_matches(['\'', '‘', '’']).to_owned())
    });
    named.collect()
}

/// The call and the answered questions of an answer's prompt: between its tags, a JSON list of `question`, `answer`
/// and `questionItemId`, the last itself JSON, `[tool, call, index]`. A prompt that does not read so answers none.
fn replies(prompt: &str) -> (Option<String>, Vec<crate::Answered>) {
    let body = prompt
        .trim()
        .trim_start_matches(ANSWER)
        .trim_end_matches(ANSWER_END);
    let items: Vec<Value> = serde_json::from_str(body).unwrap_or_default();
    let item = |i: &Value| serde_json::from_str::<Value>(i["questionItemId"].as_str()?).ok();
    let call = items
        .first()
        .and_then(item)
        .and_then(|id| Some(id[1].as_str()?.to_owned()));
    let replies = items.iter().filter_map(|i| {
        Some(crate::Answered {
            question: i["question"].as_str()?.into(),
            reply: i["answer"].as_str()?.into(),
        })
    });
    (call, replies.collect())
}

/// The answered questions of a `BLOCKING_QUESTION_TOOL` call that asked `questions`: its response is JSON text,
/// `{"answers":{"<question's id>":{"answers":["…"]}}}`. A secret answer is left out, as a summary's writer is sent these.
fn returned(questions: &Value, response: &Value) -> Vec<crate::Answered> {
    let response: Value = (response.as_str())
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    let questions = questions.as_array().into_iter().flatten();
    let replies = questions.filter(|q| q["isSecret"] != true).filter_map(|q| {
        let answers = response["answers"][q["id"].as_str()?]["answers"].as_array()?;
        let answers: Vec<&str> = answers.iter().filter_map(Value::as_str).collect();
        (!answers.is_empty()).then_some(crate::Answered {
            question: q["question"].as_str()?.into(),
            reply: answers.join(", "),
        })
    });
    replies.collect()
}

/// What the command whose end is `line` printed: Codex's response is the output itself.
pub(crate) fn command_output(line: &Value) -> Option<&str> {
    line["tool_response"].as_str()
}

/// The task that a finished call started a subagent on; `None` for another tool's, or for a spawn that was refused.
fn spawned(raw: &Raw) -> Option<Happened> {
    if raw.tool_name.as_deref() != Some(SPAWN_TOOL) {
        return None;
    }
    let response: Value = serde_json::from_str(raw.tool_response.as_str()?).ok()?;
    response["task_name"].as_str()?;
    Some(Happened::TaskSpawned {
        call: raw.tool_use_id.clone(),
        task: raw.tool_input["task_name"].as_str()?.into(),
    })
}

/// Leaves in `happened` what a subagent's line can say: not its session's turns, model or context.
fn of_subagent(happened: &mut Vec<Happened>) {
    happened.retain(|h| {
        !matches!(
            h,
            Happened::SessionStart
                | Happened::StartedFrom(_)
                | Happened::SessionEnd
                | Happened::TurnStart { .. }
                | Happened::Interrupted
                | Happened::Context(_)
                | Happened::Model(_)
                | Happened::PermissionMode(_)
        )
    });
    for h in happened {
        if matches!(h, Happened::TurnEnd) {
            *h = Happened::SubagentEnd;
        }
    }
}

/// Adds to `happened` the question that a call of either question tool asks, and its answers.
fn ask(raw: &Raw, happened: &mut Vec<Happened>) {
    // Either of the question's two events may land first, as the hooks are async.
    if matches!(raw.hook_event_name.as_str(), "PreToolUse" | "PostToolUse")
        && raw.tool_name.as_deref() == Some(QUESTION_TOOL)
    {
        let questions = &raw.tool_input["questions"];
        happened.push(Happened::QuestionAsked(crate::WaitingOn::questions(
            questions, "title",
        )));
    }
    if raw.tool_name.as_deref() == Some(BLOCKING_QUESTION_TOOL) {
        let questions = &raw.tool_input["questions"];
        match raw.hook_event_name.as_str() {
            "PreToolUse" => happened.push(Happened::CallNotice {
                id: Some(raw.tool_use_id.clone()),
                on: crate::WaitingOn::questions(questions, "question"),
            }),
            "PostToolUse" => happened.push(Happened::QuestionReplied {
                call: raw.tool_use_id.clone(),
                replies: returned(questions, &raw.tool_response),
            }),
            _ => {}
        }
    }
}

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
        "SessionEnd" => happened.push(Happened::SessionEnd),
        "UserPromptSubmit" if raw.prompt.starts_with(ANSWER) => {
            let (call, replies) = replies(&raw.prompt);
            let call =
                call.unwrap_or_else(|| format!("{QUESTION_TOOL}@{}", raw.studio_received_ms));
            happened.push(Happened::QuestionReplied { call, replies });
        }
        "UserPromptSubmit" => happened.push(Happened::TurnStart {
            prompt: raw.prompt.clone(),
            origin: None,
        }),
        "Stop" => {
            happened.push(Happened::TurnEnd);
            happened.push(Happened::Reply(raw.last_assistant_message.clone()));
            happened.extend(raw.context_tokens.map(Happened::Context));
        }
        "Interrupt" => happened.push(Happened::Interrupted),
        "PreToolUse" => happened.push(Happened::ToolStart {
            tool: tool(&raw),
            id: id.clone(),
        }),
        // Codex reports a command that exited non-zero here too, and its payload has no exit code.
        "PostToolUse" => {
            let tool = tool(&raw);
            if tool.kind == ToolKind::Command {
                happened.extend(Happened::command_end(tool, id.clone(), raw.exit_code));
                if let Some(output) = raw.tool_response.as_str() {
                    happened.push(Happened::NotFound(not_found(output)));
                }
            } else {
                happened.push(Happened::ToolEnd {
                    tool,
                    id: id.clone(),
                    failed: false,
                });
                happened.extend(spawned(&raw));
            }
        }
        "PermissionRequest" => happened.push(Happened::PermissionAsked { tool: tool(&raw) }),
        SUBAGENT_STARTED => happened.extend([
            Happened::SubagentFound {
                child: raw.studio_subagent.clone(),
                call: id.clone(),
            },
            Happened::WrittenByStudio,
        ]),
        SUBAGENT_ENDED => happened.extend([
            Happened::TasksReported(vec![(
                raw.studio_subagent.clone(),
                raw.studio_status.clone(),
            )]),
            Happened::WrittenByStudio,
        ]),
        _ => {}
    }
    ask(&raw, &mut happened);
    if let Some(model) = raw.model.clone() {
        happened.push(Happened::Model(model));
    }
    if let Some(mode) = raw.permission_mode.clone() {
        happened.push(Happened::PermissionMode(mode));
    }
    if raw.agent_id.is_some() {
        of_subagent(&mut happened);
        happened.push(Happened::OwnThread {
            file: raw.transcript_path.clone(),
            turn: raw.turn_id.clone(),
        });
    }
    Event {
        session_id: raw.session_id,
        prompt_id: raw.turn_id.filter(|_| raw.agent_id.is_none()),
        agent_id: raw.agent_id,
        // The type of one that was given none.
        agent_type: raw.agent_type.filter(|name| name != "default"),
        cwd: raw.cwd,
        transcript_path: raw.transcript_path,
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

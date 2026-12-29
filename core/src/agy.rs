//! The agy adapter: turns the hook lines of Antigravity CLI (`agy`) and its transcript into the
//! core's neutral `Event`s (danielrispler/plotkeeper#43, decisions 2, 3, 6, 7, 10 and 15). agy's
//! event names, tool names, record types and files stay here.
//!
//! Unlike Claude's, the adapter has state: a turn's origin is read from the transcript once, and
//! hooks that arrive out of order are tolerated by remembering which steps ended. A conversation
//! that another started names that one's root in each payload (`rootConversationId`, since 1.5.22),
//! and is a subagent of the root's session (#1786).

use crate::event::{
    Capabilities, Event, Happened, Origin, Spawned, Start, Tool, ToolKind, TranscriptFormat,
    one_line,
};
use crate::ledger::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

/// What agy reports. Its question and permission tools wait on Daniel (#862); it has no background task ids, no last message
/// on a stop, no permission mode and no call durations; its transcript carries no version
/// (`agy --version` does). Its transcript's latest response gives the context size, and the hook
/// maps its turns, so they have trees (#861).
pub const CAPABILITIES: Capabilities = Capabilities {
    agent: "agy",
    asks: true,
    background_tasks: false,
    replies: false,
    permission_mode: false,
    durations: false,
    transcript_version: false,
    program_version: true,
    transcript_model: false,
    context: true,
    turn_trees: true,
    empty_window_starts: false,
    repeats_prompt_ids: true,
    turn_ends_in_file: false,
    transcript_format: TranscriptFormat::Agy,
};

/// The record types of agy's transcript the studio knows (`transcript_full.jsonl`).
const RECORDS: [&str; 4] = [
    "USER_INPUT",
    "PLANNER_RESPONSE",
    "GENERIC",
    "SYSTEM_MESSAGE",
];

/// What the adapter did not recognise, which `weekly` counts (decisions 6 and 15).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriftKind {
    /// A hook event name outside agy's six, or a line with no event name or conversation.
    HookEvent,
    /// A transcript record that does not parse or has a type the studio does not know.
    Record,
    /// A tool event with no tool call or no step index.
    ToolShape,
    /// A turn's origin, decided at its start, that its `Stop` check disagreed with.
    TurnOrigin,
    /// A hook line whose `studio_agent` names an agent plotkeeper has no parser for, or a line its
    /// own agent's parser cannot read (#355).
    Agent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drift {
    pub at: u64,
    pub kind: DriftKind,
}

/// A turn's start: its `initialNumSteps` and where it came from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Turn {
    initial: u64,
    origin: Origin,
}

/// agy's six hook events.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hook {
    SessionStart,
    PreInvocation,
    PostInvocation,
    PreToolUse,
    PostToolUse,
    Stop,
}

impl Hook {
    fn named(name: &str) -> Option<Hook> {
        Some(match name {
            "SessionStart" => Hook::SessionStart,
            "PreInvocation" => Hook::PreInvocation,
            "PostInvocation" => Hook::PostInvocation,
            "PreToolUse" => Hook::PreToolUse,
            "PostToolUse" => Hook::PostToolUse,
            "Stop" => Hook::Stop,
            _ => return None,
        })
    }
}

/// One conversation: a session, or a subagent of its root's session.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Conversation {
    transcript: String,
    cwd: String,
    /// The open turn's start.
    turn: Option<Turn>,
    last_input: String,
    /// The calls (by `stepIdx`) that started and that ended.
    open: BTreeSet<String>,
    done: BTreeSet<String>,
    /// The transcript lines checked for unknown records.
    scanned: usize,
    /// The conversation it works for, as its first line said; `None` for one that works for none, from an agy below 1.5.22,
    /// and in a state saved before the field, so `FORMAT` stays and a worker's row from before stays where it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) root: Option<String>,
}

/// The adapter's state, one per studio.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Adapter {
    pub(crate) conversations: HashMap<String, Conversation>,
    pub drift: Vec<Drift>,
}

impl Adapter {
    /// The events of hook line `line`, or `None` when it is no JSON. `joins` says whether conversation
    /// `.0` is a subagent of session `.1`, its root, or still a session of its own.
    pub(crate) fn events(
        &mut self,
        line: &str,
        joins: impl Fn(&str, &str) -> bool,
    ) -> Option<Vec<Event>> {
        let raw: Value = serde_json::from_str(line).ok()?;
        let at = raw["studio_received_ms"].as_u64().unwrap_or_default();
        let named = (raw["conversationId"].as_str()).zip(raw["hookEventName"].as_str());
        let Some((id, hook)) = named.and_then(|(id, name)| Some((id, Hook::named(name)?))) else {
            // A line of the hook's with neither agent's shape, or an event of agy's the studio
            // does not know: the payload changed.
            self.drift(at, DriftKind::HookEvent);
            return Some(Vec::new());
        };
        let id = id.to_owned();
        let root = raw["rootConversationId"].as_str();
        let conversation = (self.conversations.entry(id.clone())).or_insert_with(|| Conversation {
            root: root
                .filter(|root| !root.is_empty() && *root != id)
                .map(Into::into),
            ..Conversation::default()
        });
        if let Some(text) = raw["transcriptPath"].as_str().filter(|t| !t.is_empty()) {
            conversation.transcript = text.into();
        }
        if let Some(text) = raw["cwd"].as_str().filter(|t| !t.is_empty()) {
            conversation.cwd = text.into();
        }
        let mut event = frame(&self.conversations[&id], id.clone(), at);
        event.studio_pid = raw["studio_pid"]
            .as_u64()
            .and_then(|p| u32::try_from(p).ok());
        event.studio_terminal = serde_json::from_value(raw["studio_terminal"].clone()).ok();
        event.studio_turn_start = strings(&raw["studio_turn_start"]);
        event.studio_turn_end = strings(&raw["studio_turn_end"]);
        event.studio_touched_roots = (raw["studio_touched_roots"].as_array()).map(|roots| {
            let roots = roots.iter().filter_map(Value::as_str);
            roots.map(Into::into).collect()
        });
        // A line of a turn already past when the hook took it, as agy's backgrounded hooks land in
        // any order (#861): it starts no turn and ends none, and its call is the turn before's.
        let late = raw["studio_late"] == true;
        if let Some(model) = raw["modelName"].as_str().filter(|m| !m.is_empty()) {
            event.happened.push(Happened::Model(model.into()));
        }
        match hook {
            Hook::SessionStart => {
                event.happened.push(Happened::SessionStart);
                event.happened.push(Happened::StartedFrom(Start::Other));
                event
                    .happened
                    .extend(branch(&event.cwd).map(Happened::Branch));
            }
            // A late start's turn is already past: it opens none, and the running turn keeps its start.
            Hook::PreInvocation if raw["invocationNum"] == 0 && !late => {
                self.turn_starts(&id, &raw, &mut event);
                // agy has no turn id: the hook keys a turn by its `initialNumSteps` (`agy_shaped`).
                let steps = raw["initialNumSteps"].as_u64().unwrap_or_default();
                event.prompt_id = Some(steps.to_string());
            }
            Hook::PreToolUse | Hook::PostToolUse => {
                self.tool_event(&id, hook, &raw, &mut event);
            }
            Hook::Stop if late => {}
            Hook::Stop => {
                // agy's `Stop` carries no reply, so the turn's final response is read from its
                // transcript, which agy has written by then (#358).
                if let Some(reply) = self.final_response(&id) {
                    event.happened.push(Happened::Reply(reply));
                }
                event.happened.push(Happened::TurnEnd);
                // Nothing it started runs any more, a worker that was stopped and sent no `Stop` included.
                if raw["fullyIdle"] == true {
                    event.happened.push(Happened::BackgroundTasks(Vec::new()));
                }
                if raw["terminationReason"] == "ERROR" {
                    let error = raw["error"].as_str().unwrap_or_default();
                    event.happened.push(Happened::Failed(reason(error)));
                }
                self.check_turn(&id, at);
                self.scan(&id, at);
            }
            _ => {}
        }
        if late {
            event.happened.push(Happened::Late);
        }
        let root = self.conversations[&id].root.as_ref();
        if let Some(root) = root.filter(|root| joins(&id, root)) {
            // One that waits for what it started itself goes on.
            let ends = raw["fullyIdle"] != false || event.failed().is_some();
            as_worker(&mut event, root, ends);
        } else if raw["rootConversationId"].as_str() != Some(&id) {
            // What it started names the same root, or none below 1.5.22, so it is no subagent of this one.
            let spawned = |h: &Happened| matches!(h, Happened::SubagentSpawned(_));
            event.happened.retain(|h| !spawned(h));
        }
        Some(vec![event])
    }

    /// The main event of `line` with the adapter's state left as it is: only the conversation of
    /// the line is copied, so it costs the same however many sessions there are.
    pub(crate) fn peek(&self, line: &str, joins: impl Fn(&str, &str) -> bool) -> Option<Event> {
        let raw: Value = serde_json::from_str(line).ok()?;
        let id = raw["conversationId"].as_str()?;
        let mut scratch = Adapter::default();
        if let Some(conversation) = self.conversations.get(id) {
            scratch
                .conversations
                .insert(id.into(), conversation.clone());
        }
        scratch.events(line, joins)?.pop()
    }

    pub(crate) fn drift(&mut self, at: u64, kind: DriftKind) {
        self.drift.push(Drift { at, kind });
    }

    /// A session's first `PreInvocation` of a turn: where the turn came from, decided once.
    fn turn_starts(&mut self, id: &str, raw: &Value, event: &mut Event) {
        let Some(conversation) = self.conversations.get_mut(id) else {
            return;
        };
        let initial = raw["initialNumSteps"].as_u64().unwrap_or_default();
        let input = raw["lastUserInput"].as_str().unwrap_or_default();
        let origin = turn_origin(&conversation.transcript, initial).unwrap_or(
            if input == conversation.last_input && !input.is_empty() {
                Origin::WakeUp
            } else {
                Origin::Daniel
            },
        );
        conversation.turn = Some(Turn { initial, origin });
        conversation.last_input = input.into();
        event.happened.push(Happened::TurnStart {
            prompt: match origin {
                Origin::Daniel => input.into(),
                Origin::WakeUp => String::new(),
            },
            origin: Some(origin),
        });
        event
            .happened
            .extend(branch(&event.cwd).map(Happened::Branch));
    }

    /// A tool's start or end. The two may arrive in either order: a start that lands after its end
    /// is dropped, and an end with no open step closes nothing.
    fn tool_event(&mut self, id: &str, hook: Hook, raw: &Value, event: &mut Event) {
        let call = &raw["toolCall"];
        let (Some(name), Some(step)) = (call["name"].as_str(), raw["stepIdx"].as_u64()) else {
            self.drift(event.studio_received_ms, DriftKind::ToolShape);
            return;
        };
        let step = step.to_string();
        let tool = tool_of(name, &call["args"]);
        let Some(conversation) = self.conversations.get_mut(id) else {
            return;
        };
        if hook == Hook::PreToolUse {
            if !conversation.done.contains(&step) {
                conversation.open.insert(step.clone());
                event.happened.push(Happened::ToolStart {
                    tool,
                    id: step.clone(),
                });
                // Its question and permission tools wait on Daniel until their own `PostToolUse` (#862).
                let on = match name {
                    "ask_question" => {
                        crate::WaitingOn::questions(&call["args"]["questions"], "question")
                    }
                    "ask_permission" => crate::WaitingOn::Permission,
                    _ => return,
                };
                event
                    .happened
                    .push(Happened::CallNotice { id: Some(step), on });
            }
        } else {
            conversation.open.remove(&step);
            conversation.done.insert(step.clone());
            let failed = raw["error"].as_str().is_some_and(|e| !e.is_empty());
            if tool.kind == ToolKind::Spawn
                && let Some(child) = raw["result"].as_str().and_then(started)
            {
                let text = |key: &str| call["args"][key].as_str().map(str::to_owned);
                event.happened.push(Happened::SubagentSpawned(Spawned {
                    child,
                    call: step.clone(),
                    name: text("Role").filter(|role| !role.is_empty()),
                    prompt: text("Prompt").unwrap_or_default(),
                    agent_type: text("TypeName"),
                    worktree: false,
                    // It reports by a message, which wakes the one that started it.
                    finished: false,
                }));
            }
            let code = raw["result"].as_str().and_then(exit_code);
            // An `error` with no failing code is of a command that was cancelled.
            if tool.kind == ToolKind::Command && (!failed || code.is_some_and(|code| code != 0)) {
                event
                    .happened
                    .extend(Happened::command_end(tool, step, code));
            } else {
                event.happened.push(Happened::ToolEnd {
                    tool,
                    id: step,
                    failed,
                });
            }
        }
    }

    /// The open turn's last `PLANNER_RESPONSE` with text in conversation `id`'s transcript. The turn's
    /// steps start at its `initialNumSteps` and stop before the next turn's: a `USER_INPUT`, or a
    /// wake-up's `SYSTEM_MESSAGE` after a response that called no tool (a message while a tool runs
    /// stays in the turn). A replay reads the final transcript, which
    /// holds later turns too. `None` when no turn is open or it wrote no text.
    fn final_response(&self, id: &str) -> Option<String> {
        let conversation = self.conversations.get(id)?;
        let initial = conversation.turn?.initial;
        // Whether the turn's latest response called a tool, so a system message is no wake-up.
        let mut calling = true;
        let mut last = None;
        for record in records(&conversation.transcript)? {
            let Some(step) = record["step_index"].as_u64().filter(|s| *s >= initial) else {
                continue;
            };
            let later = step > initial;
            match record["type"].as_str() {
                Some("USER_INPUT") if later => break,
                Some("SYSTEM_MESSAGE") if later && !calling => break,
                Some("PLANNER_RESPONSE") => {
                    calling = record["tool_calls"]
                        .as_array()
                        .is_some_and(|calls| !calls.is_empty());
                    if let Some(text) = record["content"].as_str().map(str::trim)
                        && !text.is_empty()
                    {
                        last = Some(text.to_owned());
                    }
                }
                _ => {}
            }
        }
        last
    }

    /// At a turn's `Stop`, the origin read again: a mismatch is drift (decision 6).
    fn check_turn(&mut self, id: &str, at: u64) {
        let Some(conversation) = self.conversations.get_mut(id) else {
            return;
        };
        let Some(turn) = conversation.turn.take() else {
            return;
        };
        let now = turn_origin(&conversation.transcript, turn.initial);
        if now.is_some_and(|now| now != turn.origin) {
            self.drift(at, DriftKind::TurnOrigin);
        }
    }

    /// The transcript's records since the last check, counting those the studio does not know.
    fn scan(&mut self, id: &str, at: u64) {
        let Some(conversation) = self.conversations.get_mut(id) else {
            return;
        };
        let Some(text) = read_jsonl(&conversation.transcript) else {
            return;
        };
        let lines: Vec<&str> = text.lines().collect();
        for line in lines.iter().skip(conversation.scanned) {
            let known = serde_json::from_str::<Value>(line)
                .is_ok_and(|r| r["type"].as_str().is_some_and(|t| RECORDS.contains(&t)));
            if !known {
                self.drift.push(Drift {
                    at,
                    kind: DriftKind::Record,
                });
            }
        }
        conversation.scanned = lines.len();
    }
}

/// Makes `event`, of a conversation that works for `root`, one of the root's session by its subagent. Its turns, model and
/// branch are not the session's, and its turn's end is its own when `ends`.
fn as_worker(event: &mut Event, root: &str, ends: bool) {
    let worker = std::mem::replace(&mut event.session_id, root.into());
    let starts = event.has(|h| matches!(h, Happened::TurnStart { .. }));
    // agy numbers a call by its step in its conversation, so another agent of the session can have the same.
    let own = |call: String| own_call(&worker, &call);
    event.happened = std::mem::take(&mut event.happened)
        .into_iter()
        .filter_map(|happened| {
            Some(match happened {
                Happened::ToolStart { tool, id } => Happened::ToolStart { tool, id: own(id) },
                Happened::ToolEnd { tool, id, failed } => Happened::ToolEnd {
                    tool,
                    id: own(id),
                    failed,
                },
                Happened::CallNotice { id, on } => Happened::CallNotice {
                    id: id.map(own),
                    on,
                },
                Happened::SubagentSpawned(spawned) => Happened::SubagentSpawned(Spawned {
                    call: own(spawned.call),
                    ..spawned
                }),
                Happened::TurnEnd if ends => Happened::SubagentEnd,
                Happened::ExitedNonZero
                | Happened::ExitCode(_)
                | Happened::CodeUnknown
                | Happened::Reply(_)
                | Happened::Failed(_)
                | Happened::Late => happened,
                _ => return None,
            })
        })
        .chain([Happened::WorksForSession { starts }])
        .collect();
    event.agent_id = Some(worker);
    event.prompt_id = None;
}

/// The id in its session of call `call` of worker `worker`.
pub(crate) fn own_call(worker: &str, call: &str) -> String {
    format!("{worker}/{call}")
}

/// The conversation that the `result` of a spawn's call says it started: the `conversationId` of the JSON object in its text.
fn started(result: &str) -> Option<String> {
    let object = &result[result.find('{')?..];
    let mut values = serde_json::Deserializer::from_str(object).into_iter::<Value>();
    let object = values.next()?.ok()?;
    object["conversationId"].as_str().map(Into::into)
}

/// The reason a `Stop`'s `error` gives, once: agy says it twice, as `<what it was doing>: <reason>: <STATUS> (code 429):
/// <reason>` (all six recorded). An error of another shape is given whole.
fn reason(error: &str) -> String {
    let coded = error
        .rsplit_once(" (code ")
        .and_then(|(_, rest)| rest.split_once("): "));
    let said = coded.map(|(_, said)| one_line(said));
    said.filter(|said| !said.is_empty())
        .unwrap_or_else(|| one_line(error))
}

/// What a command's `result` says before the command's own output.
const OUTPUT: &str = "Command output:";

/// The exit code a command's `result` names, `Command exited with code 1.`, on its first line or a few lines down, under a
/// duration or a note that the output was cut. What the command itself printed is not read.
fn exit_code(result: &str) -> Option<i32> {
    let said = result.split(OUTPUT).next()?;
    let (_, code) = said.split_once("exited with code ")?;
    let end = code.find(|c: char| c != '-' && !c.is_ascii_digit());
    // A Windows code over `i32::MAX` keeps its bits, as Windows' own APIs give it.
    let code: i64 = code[..end.unwrap_or(code.len())].parse().ok()?;
    Some(code as i32)
}

/// What the command whose end is `line` printed: all of its `result` when agy marks no output in it, and its `error` when
/// it has no `result`.
pub(crate) fn command_output(line: &Value) -> Option<&str> {
    let Some(result) = line["result"].as_str() else {
        return line["error"].as_str();
    };
    let output = result.split_once(OUTPUT).map(|(_, output)| output);
    Some(output.map_or(result, |output| output.trim_start_matches(['\r', '\n'])))
}

/// The string fields of the object `value`.
fn strings(value: &Value) -> BTreeMap<String, String> {
    value
        .as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.into())))
                .collect()
        })
        .unwrap_or_default()
}

/// The transcript of subagent `child`, beside its parent's transcript `parent`:
/// `brain/<conversation>/.system_generated/logs/transcript_full.jsonl`, as every conversation's.
pub(crate) fn subagent_transcript(parent: &Path, child: &str) -> Option<PathBuf> {
    let brain = parent.ancestors().nth(4)?;
    Some(
        brain
            .join(child)
            .join(".system_generated/logs/transcript_full.jsonl"),
    )
}

/// An event of `session`, from `conversation`'s place and files, with nothing in it yet.
fn frame(conversation: &Conversation, session: String, at: u64) -> Event {
    Event {
        session_id: session,
        agent_id: None,
        agent_type: None,
        cwd: conversation.cwd.clone(),
        transcript_path: conversation.transcript.clone(),
        prompt_id: None,
        studio_received_ms: at,
        studio_pid: None,
        studio_terminal: None,
        studio_turn_start: BTreeMap::new(),
        studio_turn_end: BTreeMap::new(),
        studio_touched_roots: None,
        capabilities: CAPABILITIES,
        line: Bytes::default(),
        happened: Vec::new(),
    }
}

/// A `.jsonl` file's text. Only a `.jsonl` path is opened, so a payload that names a credential
/// file reads nothing (`AGENTS.md`, "Hard rules").
fn read_jsonl(path: &str) -> Option<String> {
    let path = Path::new(path);
    if path.extension()? != "jsonl" {
        return None;
    }
    fs::read_to_string(path).ok()
}

/// The JSON records of JSONL transcript `path`; `None` when it cannot be read.
pub(crate) fn records(path: &str) -> Option<Vec<Value>> {
    let text = read_jsonl(path)?;
    Some(
        text.lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect(),
    )
}

/// Where the turn that starts after `initial` steps came from: Daniel's prompt is a `USER_INPUT` at
/// the step before, and a wake-up has none (decision 6). `None` when the transcript cannot be read.
fn turn_origin(transcript: &str, initial: u64) -> Option<Origin> {
    let records = records(transcript)?;
    let before = initial.checked_sub(1)?;
    let last = records.iter().find(|r| r["step_index"] == before);
    Some(match last {
        Some(r) if r["type"] == "USER_INPUT" => Origin::Daniel,
        _ => Origin::WakeUp,
    })
}

/// What a call of tool `name` is.
pub(crate) fn kind(name: &str) -> ToolKind {
    match name {
        "write_file" | "replace_file_content" | "multi_replace_file_content" | "edit_file" => {
            ToolKind::Edit
        }
        "run_command" => ToolKind::Command,
        "invoke_subagent" => ToolKind::Spawn,
        _ => ToolKind::Other,
    }
}

pub(crate) fn tool_of(name: &str, args: &Value) -> Tool {
    let kind = kind(name);
    let text = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| args[key].as_str())
            .map(str::to_owned)
    };
    let command = (kind == ToolKind::Command)
        .then(|| text(&["CommandLine"]))
        .flatten();
    let file = || text(&["Path", "TargetFile", "AbsolutePath"]);
    let path = (kind == ToolKind::Edit).then(file).flatten();
    let read = (name == "read_file").then(file).flatten();
    // The step's line is agy's own summary of the call, else what the call touches.
    let mut input = Map::new();
    let summary = text(&["toolSummary"]);
    if let Some(command) = &command {
        input.insert("command".into(), command.clone().into());
    }
    match (&summary, &path) {
        (Some(summary), _) => {
            input.insert("description".into(), summary.clone().into());
        }
        (None, Some(path)) => {
            input.insert("file_path".into(), path.clone().into());
        }
        _ => {}
    }
    Tool {
        name: name.into(),
        input: input.into(),
        kind,
        command,
        paths: path.into_iter().collect(),
        read,
    }
}

/// The branch checked out in the git workspace of `cwd`, read from `HEAD`.
fn branch(cwd: &str) -> Option<String> {
    let mut folder = Some(Path::new(cwd));
    while let Some(dir) = folder {
        let git = dir.join(".git");
        let head = if git.is_dir() {
            git.join("HEAD")
        } else if git.is_file() {
            // A linked worktree's `.git` file names its own folder.
            let text = fs::read_to_string(&git).ok()?;
            Path::new(text.strip_prefix("gitdir:")?.trim()).join("HEAD")
        } else {
            folder = dir.parent();
            continue;
        };
        let head = fs::read_to_string(head).ok()?;
        return head.trim().strip_prefix("ref: refs/heads/").map(Into::into);
    }
    None
}

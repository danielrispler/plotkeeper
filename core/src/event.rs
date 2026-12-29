//! The neutral events the session rules react to (danielrispler/plotkeeper#43, decisions 2 and 3).
//! An agent adapter (`claude.rs`) turns one hook line into an `Event`: the context every line
//! shares, and what happened. The rules read these, never an agent's own event or tool names.
//!
//! The shared events are those every agent reports. What only one agent reports is a variant of
//! its own, which only that agent's adapter emits, never an optional field of a shared event.

use crate::ledger::Bytes;
use serde_json::Value;
use std::collections::BTreeMap;

/// One hook line, as the session rules read it.
pub(crate) struct Event {
    pub session_id: String,
    /// The subagent that sent the event, or `None` for the session's own agent.
    pub agent_id: Option<String>,
    pub agent_type: Option<String>,
    pub cwd: String,
    /// The session's transcript.
    pub transcript_path: String,
    /// The agent's id of the turn the event belongs to, absent until the first user input.
    pub prompt_id: Option<String>,
    pub studio_received_ms: u64,
    /// The agent's process, which the hook records as `studio_pid`: its parent, or the pid the
    /// agy wrapper passes. `None` when it could not tell (#330).
    pub studio_pid: Option<u32>,
    /// The terminal the agent runs in, which the hook records as `studio_terminal` where it records the pid (spec
    /// #873); `None` when it recorded none.
    pub studio_terminal: Option<crate::Terminal>,
    /// The trees the hook recorded at a turn's first touch of each worktree, by root.
    pub studio_turn_start: BTreeMap<String, String>,
    /// The trees the hook recorded at the end of the turn this event ends, by root.
    pub studio_turn_end: BTreeMap<String, String>,
    /// The worktree roots the hook found the call touched, or `None` for an event with no list.
    pub studio_touched_roots: Option<Vec<String>>,
    /// What the adapter that read the line reports.
    pub capabilities: Capabilities,
    /// Where the log line it came from is in the event log.
    pub line: Bytes,
    /// What happened, the line's main event first. A line the adapter does not know has none.
    pub happened: Vec<Happened>,
}

/// What a line reports.
pub(crate) enum Happened {
    // Shared by every agent.
    SessionStart,
    SessionEnd,
    /// A turn starts, by Daniel's prompt or a wake-up.
    TurnStart {
        prompt: String,
        /// Where the turn came from, when the adapter can tell from the agent's own record. `None`
        /// leaves it to the prompt's text, as Claude's wake-ups name a task the session knows.
        origin: Option<Origin>,
    },
    /// A turn ends.
    TurnEnd,
    /// The turn the line ends ended on an error: the agent's reason as [`one_line`] gives it, empty when it gave none (#1672).
    Failed(String),
    ToolStart {
        tool: Tool,
        id: String,
    },
    ToolEnd {
        tool: Tool,
        id: String,
        failed: bool,
    },
    /// A subagent was spawned.
    SubagentSpawned(Spawned),
    /// The line is of a turn already past when the hook took it, as OpenCode's lines land in any
    /// order (#744): a call it starts or ends is the previous turn's.
    Late,
    /// The subagent that sent the line ended.
    SubagentEnd,
    /// The subagent that sent the line is a conversation of its own, and names only the session at the top of those that
    /// started it: agy's (#1786). `starts` when the line starts a turn of it.
    WorksForSession {
        starts: bool,
    },
    /// The spawn's response, which names the subagent's task and not the subagent: Codex's (#1785).
    TaskSpawned {
        call: String,
        task: String,
    },
    /// The session file says that call `call` started subagent `child`: Codex's (#1785).
    SubagentFound {
        child: String,
        call: String,
    },
    /// The subagent that sent the line has a session file of its own, at `file`, and turns of its own, this one `turn`:
    /// Codex's (#1785).
    OwnThread {
        file: String,
        turn: Option<String>,
    },
    /// The model the session runs at, as the agent last said.
    Model(String),
    /// How full the session's context is, in tokens, where its agent's hooks say (OpenCode's, #719);
    /// Claude Code's comes from its transcript.
    Context(u64),
    /// The git branch of the session's workspace.
    Branch(String),

    // Claude's, and Codex's where its hooks share Claude's shape (#359).
    /// How a session started.
    StartedFrom(Start),
    /// The session ended by a `/clear`.
    EndedByClear,
    /// The studio ended it for having no pid and no event for a day (#854); its next event revives it.
    EndedStale,
    /// Daniel typed a slash command, by its text: a skill with forked execution starts its
    /// subagent with no call that names it, in a turn of the same prompt id.
    SkillTyped(String),
    PermissionAsked {
        tool: Tool,
    },
    /// Auto mode blocked a Bash command; its hook waits for Daniel's card while the studio shows life.
    CommandBlocked {
        tool: Tool,
        id: String,
        reason: String,
    },
    /// Daniel chose Allow or Decline on a blocked command's card.
    BlockedAnswered {
        tool: Tool,
        id: String,
        answer: Value,
    },
    /// A notice that a permission waits on Daniel.
    PermissionNotice,
    /// A notice that one call waits on Daniel, until that call ends: the call by its id, or with
    /// none the latest call started. No other call's end clears it (#862).
    CallNotice {
        id: Option<String>,
        on: crate::WaitingOn,
    },
    /// A question whose call returns at once, so its end clears nothing: Codex's (#1435). It waits on Daniel until
    /// his answer, his next prompt, an interrupt or the session's end.
    QuestionAsked(crate::WaitingOn),
    /// Daniel answered such a question, or one whose call waited for him (#1463), call `call`: each question's text with
    /// his answer.
    QuestionReplied {
        call: String,
        replies: Vec<crate::Answered>,
    },
    /// A notice that the agent waits for input.
    IdlePrompt,
    /// The files a command said were not there, as it named them: Codex's, whose exit code may not be known (#1588).
    NotFound(Vec<String>),
    /// The shell's line for a turn Daniel interrupted, by its prompt id (`crate::INTERRUPTED`).
    Interrupted,
    /// The turn's end is the one its agent's session file told, by its prompt id (`crate::TURN_ENDED`).
    EndedInFile,
    /// Any other notice.
    OtherNotice,
    /// The server wrote the line itself, in Claude's shape whatever the session's agent: an end by
    /// the process check or a closed terminal, an interrupted turn, or an answer from a card. It
    /// never changes the session's agent (#352).
    WrittenByStudio,
    ElicitationAsked,
    /// What the agent's last message said, on a turn's or a subagent's end.
    Reply(String),
    /// Copilot's final reply is in its transcript, not on its stop, whose `timestamp` this is: `copilot::read_reply` makes it a
    /// `Reply` once the session, and with it the time its records are read from, is known.
    TranscriptReply(serde_json::Value),
    /// The tasks running in the background, by id, when a turn ends.
    BackgroundTasks(Vec<String>),
    /// The id of the background task a tool call started.
    BackgroundTask(String),
    /// The tasks a wake-up reports on, each with how it ended.
    TasksReported(Vec<(String, String)>),
    /// A failed command that ran and exited with a code.
    ExitedNonZero,
    /// The exit code of a failed command, when its agent names one.
    ExitCode(i32),
    /// The command ended, and nothing its agent sent says with what code: Codex's and agy's (#1670).
    CodeUnknown,
    /// A failed call that Daniel rejected.
    Rejected,
    /// A question's answers, as strings by question.
    Answers(Value),
    /// How long a call took, in milliseconds.
    Took(u64),
    PermissionMode(String),

    // The studio's own lines.
    Renamed(String),
    /// A name the studio made from Daniel's first prompt.
    PromptNamed(String),
    /// The reply of a turn, named as `RoundRequest::id` names it, asks Daniel questions plotkeeper extracted (spec #967):
    /// the studio's line, which makes the session need him.
    RoundExtracted(String),
    Deleted,
    /// Daniel took the deleted mark off the session (`crate::UNHIDE`).
    Unhidden,
    /// Daniel cleared the session off the list (`crate::CLEAR`), which is no `/clear`: with the `last_event_at` his page
    /// saw, `None` on an older line.
    TakenOffList(Option<u64>),
    /// Daniel answered from the studio's card.
    Answered {
        tool: Tool,
        id: String,
        answer: Value,
    },
    /// The answer hook stopped waiting for the card on a plan or a question (#892).
    WaitEnded {
        tool: Tool,
    },
}

/// Where a turn came from, where an adapter can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Origin {
    Daniel,
    WakeUp,
}

/// How a session started, where an agent says.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Start {
    Clear,
    Fork,
    Resume,
    Compact,
    Other,
}

/// A tool call: what it is called, its input, and what the rules treat it as.
#[derive(Clone, Default)]
pub(crate) struct Tool {
    pub name: String,
    pub input: Value,
    pub kind: ToolKind,
    /// The command it runs, when its input has one.
    pub command: Option<String>,
    /// The files it edits: more than one for a patch (#1784).
    pub paths: Vec<String>,
    /// The file it reads, when it is its agent's own read tool; a command's is `shell_reads`'.
    pub read: Option<String>,
}

/// What an adapter takes a tool call for (#723), which the page reads to tell an edit from a read (spec #1085).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ToolKind {
    #[default]
    Other,
    Edit,
    Command,
    /// Spawns a subagent.
    Spawn,
    /// Runs a skill, by name.
    Skill(Option<String>),
    /// Asks Daniel a question, in any permission mode.
    Question,
    /// Asks Daniel to approve a plan, in any permission mode.
    Plan,
    /// A tool of an external server.
    External,
}

impl Tool {
    /// Whether it asks Daniel, before any permission request.
    pub(crate) fn asks(&self) -> bool {
        matches!(self.kind, ToolKind::Question | ToolKind::Plan)
    }

    /// Its call by `agent` (`None` for the session's own), as an ask names it.
    pub(crate) fn asked_by<'a>(&'a self, agent: Option<&'a str>) -> crate::AskedCallRef<'a> {
        crate::AskedCallRef {
            tool: &self.name,
            input: &self.input,
            agent,
        }
    }
}

/// A spawn's response: the child it started.
pub(crate) struct Spawned {
    pub child: String,
    /// The spawn call's id.
    pub call: String,
    pub name: Option<String>,
    pub prompt: String,
    pub agent_type: Option<String>,
    /// It works in a worktree of its own.
    pub worktree: bool,
    /// It ran in the foreground and has ended.
    pub finished: bool,
}

/// What an adapter reports, which decides what its sessions' views show (decision 4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Capabilities {
    /// The agent's name, for its mark and display name: `claude`, `agy`, `codex`, `qwen`, `cursor`, `copilot`, `opencode` or `cline`. Nothing in a view hides or
    /// picks by it; the views follow the flags below.
    pub agent: &'static str,
    /// It reports a permission or a question that waits on Daniel, with its text.
    pub asks: bool,
    /// It names the tasks running in the background.
    pub background_tasks: bool,
    /// It reports a subagent's last message.
    pub replies: bool,
    /// It reports a session's permission mode.
    pub permission_mode: bool,
    /// It reports how long a call took.
    pub durations: bool,
    /// Its transcript carries the agent's version.
    pub transcript_version: bool,
    /// Its own `--version` is the one place that has its version. The page is not sent it.
    #[serde(skip_serializing)]
    pub program_version: bool,
    /// Its transcript names the model, which the header's model line shows; else the model is the one
    /// its hooks name on the session.
    pub transcript_model: bool,
    /// It reports how full the session's context is.
    pub context: bool,
    /// It records a git tree of each worktree a turn touches, at its start and end.
    pub turn_trees: bool,
    /// It starts a session from an IDE window with no folder before any prompt (Cursor.app at its
    /// launch, #427); a session with no folder is no row until its first prompt. The server's list
    /// reads it, so the page is not sent it.
    #[serde(skip_serializing)]
    pub empty_window_starts: bool,
    /// It can start a turn with an earlier turn's prompt id: agy's is a count of steps, which `/rewind` takes back, and
    /// Qwen Code's ends in a count of prompts. The page is not sent it.
    #[serde(skip_serializing)]
    pub repeats_prompt_ids: bool,
    /// Its session file says that a turn ended, and on what error, which its hooks can leave out (`codex_session.rs`,
    /// #1783). The page is not sent it.
    #[serde(skip_serializing)]
    pub turn_ends_in_file: bool,
    /// How its transcript's lines read.
    pub transcript_format: TranscriptFormat,
}

impl Capabilities {
    /// The capabilities of the agent called `agent`, each adapter's constant; `None` for a name no adapter has.
    fn named(agent: &str) -> Option<Self> {
        Some(match agent {
            "" => Capabilities::default(),
            "claude" => crate::claude::CAPABILITIES,
            "agy" => crate::agy::CAPABILITIES,
            crate::codex::CODEX => crate::codex::CAPABILITIES,
            crate::cursor::CURSOR => crate::cursor::CAPABILITIES,
            crate::qwen::QWEN => crate::qwen::CAPABILITIES,
            crate::opencode::OPENCODE => crate::opencode::CAPABILITIES,
            crate::copilot::COPILOT => crate::copilot::CAPABILITIES,
            crate::cline::CLINE => crate::cline::CAPABILITIES,
            _ => return None,
        })
    }
}

/// Whether a session of `agent` in folder `cwd` with `turns` turns is the one an empty window starts, which no list shows until
/// its first prompt: Cursor.app's, at its launch (#427). It is asked of a session in memory and of a stored one's summary.
pub fn empty_window(agent: &str, cwd: &str, turns: usize) -> bool {
    cwd.is_empty()
        && turns == 0
        && Capabilities::named(agent).is_some_and(|c| c.empty_window_starts)
}

/// Saved state finds its agent's capabilities by the agent's name.
impl<'de> serde::Deserialize<'de> for Capabilities {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct Named {
            agent: String,
        }
        let Named { agent } = Named::deserialize(deserializer)?;
        Capabilities::named(&agent)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown agent {agent}")))
    }
}

/// The record format of an agent's transcript.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptFormat {
    #[default]
    Claude,
    Agy,
    /// plotkeeper has no reader for the agent's transcript (Codex's, #359): its lines are skipped.
    Unread,
}

/// `text` on one line, its runs of whitespace each one space.
pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first of `said` that holds a word, on one line; else the kind of error, `rate_limit` as "rate limit".
pub(crate) fn failure_reason(said: [&str; 2], kind: &str) -> String {
    let said = said.into_iter().map(one_line).find(|s| !s.is_empty());
    said.unwrap_or_else(|| kind.replace('_', " "))
}

impl Happened {
    /// The end of command `tool`'s call `id`, which exited with `code`: `None` when its agent does not say. For an agent
    /// that reports a failed command's end as it does any other (#1670).
    pub(crate) fn command_end(tool: Tool, id: String, code: Option<i32>) -> Vec<Happened> {
        let failed = code.is_some_and(|code| code != 0);
        let mut happened = vec![Happened::ToolEnd { tool, id, failed }];
        match code {
            Some(0) => {}
            Some(code) => happened.extend([Happened::ExitedNonZero, Happened::ExitCode(code)]),
            None => happened.push(Happened::CodeUnknown),
        }
        happened
    }
}

impl Event {
    pub(crate) fn has(&self, f: impl Fn(&Happened) -> bool) -> bool {
        self.happened.iter().any(f)
    }

    fn find<'a, T>(&'a self, f: impl Fn(&'a Happened) -> Option<T>) -> Option<T> {
        self.happened.iter().find_map(f)
    }

    /// Whether the server wrote the line, so it says nothing of the session's agent.
    pub(crate) fn written_by_studio(&self) -> bool {
        self.has(|h| matches!(h, Happened::WrittenByStudio))
    }

    pub(crate) fn session_starts(&self) -> bool {
        self.has(|h| matches!(h, Happened::SessionStart))
    }

    pub(crate) fn turn_ends(&self) -> bool {
        self.has(|h| matches!(h, Happened::TurnEnd))
    }

    /// Why the turn it ends failed, in the agent's words; `None` when it did not.
    pub(crate) fn failed(&self) -> Option<&str> {
        self.find(|h| match h {
            Happened::Failed(reason) => Some(reason.as_str()),
            _ => None,
        })
    }

    /// The prompt of the turn it starts.
    pub(crate) fn prompt(&self) -> Option<&str> {
        self.find(|h| match h {
            Happened::TurnStart { prompt, .. } => Some(prompt.as_str()),
            _ => None,
        })
    }

    pub(crate) fn started_from(&self) -> Option<Start> {
        self.find(|h| match h {
            Happened::StartedFrom(start) => Some(*start),
            _ => None,
        })
    }

    pub(crate) fn is_start_from(&self, start: Start) -> bool {
        self.session_starts() && self.started_from() == Some(start)
    }

    /// The tool of its call, whatever the call's event.
    pub(crate) fn tool(&self) -> Option<&Tool> {
        self.find(|h| match h {
            Happened::ToolStart { tool, .. }
            | Happened::ToolEnd { tool, .. }
            | Happened::PermissionAsked { tool }
            | Happened::Answered { tool, .. } => Some(tool),
            _ => None,
        })
    }

    /// The id of its call, empty when it names none.
    pub(crate) fn call_id(&self) -> &str {
        self.find(|h| match h {
            Happened::ToolStart { id, .. }
            | Happened::ToolEnd { id, .. }
            | Happened::Answered { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .unwrap_or_default()
    }

    /// Whether it starts a tool call.
    pub(crate) fn tool_starts(&self) -> bool {
        self.has(|h| matches!(h, Happened::ToolStart { .. }))
    }

    /// Whether it ends a tool call, in success or failure.
    pub(crate) fn tool_ends(&self) -> bool {
        self.has(|h| matches!(h, Happened::ToolEnd { .. }))
    }

    /// Whether it ends a call that succeeded.
    pub(crate) fn tool_succeeds(&self) -> bool {
        self.has(|h| matches!(h, Happened::ToolEnd { failed: false, .. }))
    }

    /// Whether it ends a call that failed.
    pub(crate) fn tool_fails(&self) -> bool {
        self.has(|h| matches!(h, Happened::ToolEnd { failed: true, .. }))
    }

    /// Whether the command it ends ran: it succeeded, or failed with an exit code.
    pub(crate) fn ran(&self) -> bool {
        !self.tool_fails() || self.has(|h| matches!(h, Happened::ExitedNonZero))
    }

    /// Whether the command it ends may have failed: its agent did not say.
    pub(crate) fn code_unknown(&self) -> bool {
        self.has(|h| matches!(h, Happened::CodeUnknown))
    }

    pub(crate) fn rejected(&self) -> bool {
        self.has(|h| matches!(h, Happened::Rejected))
    }

    /// A start, an end or a notice: one that never starts a turn or touches a worktree, since in
    /// the day log they carry ids no turn ran under. A call's own start that waits on Daniel is a
    /// call first: it runs under its turn's id (#1463).
    pub(crate) fn outside_turns(&self) -> bool {
        self.has(|h| {
            matches!(
                h,
                Happened::SessionStart
                    | Happened::SessionEnd
                    | Happened::PermissionNotice
                    | Happened::IdlePrompt
                    | Happened::Interrupted
                    | Happened::EndedInFile
                    | Happened::OtherNotice
            ) || matches!(h, Happened::CallNotice { .. }) && !self.tool_starts()
        })
    }

    pub(crate) fn reply(&self) -> &str {
        self.find(|h| match h {
            Happened::Reply(reply) => Some(reply.as_str()),
            _ => None,
        })
        .unwrap_or_default()
    }

    pub(crate) fn background_tasks(&self) -> Option<&[String]> {
        self.find(|h| match h {
            Happened::BackgroundTasks(tasks) => Some(tasks.as_slice()),
            _ => None,
        })
    }

    pub(crate) fn background_task(&self) -> Option<&str> {
        self.find(|h| match h {
            Happened::BackgroundTask(task) => Some(task.as_str()),
            _ => None,
        })
    }

    /// The tasks a wake-up reports on, each with how it ended.
    pub(crate) fn reported(&self) -> &[(String, String)] {
        self.find(|h| match h {
            Happened::TasksReported(tasks) => Some(tasks.as_slice()),
            _ => None,
        })
        .unwrap_or_default()
    }

    pub(crate) fn answers(&self) -> Option<&Value> {
        self.find(|h| match h {
            Happened::Answers(answers) => Some(answers),
            _ => None,
        })
    }

    /// The files the call's command said were not there; `None` for an agent whose adapter does not look for them.
    pub(crate) fn not_found(&self) -> Option<&[String]> {
        self.find(|h| match h {
            Happened::NotFound(names) => Some(names.as_slice()),
            _ => None,
        })
    }

    pub(crate) fn exit_code(&self) -> Option<i32> {
        self.find(|h| match h {
            Happened::ExitCode(code) => Some(*code),
            _ => None,
        })
    }

    pub(crate) fn took(&self) -> Option<u64> {
        self.find(|h| match h {
            Happened::Took(ms) => Some(*ms),
            _ => None,
        })
    }

    pub(crate) fn permission_mode(&self) -> Option<&str> {
        self.find(|h| match h {
            Happened::PermissionMode(mode) => Some(mode.as_str()),
            _ => None,
        })
    }

    pub(crate) fn model(&self) -> Option<&str> {
        self.find(|h| match h {
            Happened::Model(model) => Some(model.as_str()),
            _ => None,
        })
    }

    pub(crate) fn context(&self) -> Option<u64> {
        self.find(|h| match h {
            Happened::Context(tokens) => Some(*tokens),
            _ => None,
        })
    }

    pub(crate) fn branch(&self) -> Option<&str> {
        self.find(|h| match h {
            Happened::Branch(branch) => Some(branch.as_str()),
            _ => None,
        })
    }
}

//! One session, its turns, subagents, blocks and cards.

use crate::paths;
use crate::{
    Asker, Capabilities, CardRequest, Change, Check, CheckStatus, Facts, Ledger, Listed, LiveFacts,
    Outcome, Output, Row, SeenTurns, SummaryRequest, Transcript, TurnFiles, WaitingOn, Work,
    checks, claude,
    event::{self, Event, Happened, Tool, ToolKind},
    output::{Call, step_detail},
    patch,
    studio::Roots,
    transcript,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// Its own agent: the session id, last step, first and latest events, and worktree since.
    #[serde(flatten)]
    pub agent: Agent,
    /// The folder the session works in, from its latest event.
    pub cwd: String,
    /// The last segment of `cwd`, or the whole `cwd` when that segment is empty.
    pub folder_name: String,
    /// Its project folder (spec #659): the root of the first folder it got, set once and never changed by later
    /// events. A saved session without it takes it from its saved `cwd` (`Studio::resume`).
    #[serde(default)]
    pub project: String,
    /// Its agent's process, `studio_pid` of its latest event that has one; `None` when its hook
    /// could not tell, and then it never ends by a dead process (#330).
    #[serde(default)]
    pub pid: Option<u32>,
    /// When a hook first reported the current pid in Unix milliseconds. Zero is an undated line,
    /// and None means there is no observation in memory (for example, after restoring the cache).
    #[serde(skip)]
    pub(crate) pid_first_seen: Option<u64>,
    /// The terminal it runs in, `studio_terminal` of its latest event that has one, so a resumed session in another
    /// terminal moves with it; `None` when its hook recorded none (spec #873).
    #[serde(default)]
    pub terminal: Option<crate::Terminal>,
    /// Daniel's name for it, from the studio's latest rename line in the log (danielrispler/Falinks#469); `None` for its
    /// folder's.
    pub name: Option<String>,
    /// A few words on what it is about, written from Daniel's first prompt and logged as a
    /// `StudioPromptName` line; shown after his name and before the identity's.
    pub prompt_name: Option<String>,
    /// Every tool call of it and its workers (danielrispler/plotkeeper#110).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub ledger: Ledger,
    /// Whether Daniel's first prompt arrived, which asks for the prompt name once.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) name_asked: bool,
    /// His first prompt, a bare slash command, whose name waits for its turn's end.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) name_after: Option<String>,
    /// The prompt id of the turn whose prompt asked for the name: when that turn ends without its
    /// `Stop` and with no call, Daniel cancelled it, and his next prompt asks again.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) naming_turn: Option<String>,
    /// The id `claude --resume` takes: its latest conversation's, which a `/clear` changes while the
    /// row keeps its first id (danielrispler/Falinks#461, decision 18).
    pub resume_id: String,
    /// Claude Code's permission mode, from its latest event that names one (danielrispler/Falinks#541): `default`,
    /// `auto`, `plan` and the like; `None` until one does, as `SessionStart` does not.
    pub permission_mode: Option<String>,
    /// When each `/clear` continued it, oldest first: the "cleared" markers in its history.
    pub cleared: Vec<u64>,
    /// Its latest `SessionEnd` was a `/clear`, so the next `SessionStart` from `clear` in its folder
    /// continues it.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) clearing: bool,
    pub state: State,
    /// Its task has landed. Nothing sets it here: the list's row gets it from `Studio::landed` as it is sent.
    pub landed: bool,
    /// Daniel deleted it: the list leaves it out until it starts again or he unhides it (#1536).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) deleted: bool,
    /// Daniel cleared it off the list (#1523): only History shows it until its next prompt or start.
    #[serde(default)]
    pub off_list: bool,
    /// When its latest prompt or start came, in Unix milliseconds, which a clear sent before the page knew of it does not
    /// undo (#1521). 0 from a state saved before the field, so `FORMAT` stays: a page that opens on such a state has seen
    /// every prompt in it.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) called_at: u64,
    /// The tool calls whose `PreToolUse` landed and whose `PostToolUse` has not.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) running: Vec<Call>,
    /// What blocks it on Daniel, so that it needs you, oldest first (danielrispler/Falinks#434, decision 24).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) blocks: Vec<Block>,
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) turn_ended: bool,
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) ended: bool,
    /// It ended for having no pid and no event for a day, so any event of the agent revives it (#854).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) ended_stale: bool,
    /// Whether a `Stop` of it requested Claude Code's version.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) versioned: bool,
    /// Its subagents at any depth, in the order they were first seen (danielrispler/Falinks#369, decision 5).
    #[serde(serialize_with = "serialize_agents")]
    pub agents: Vec<Subagent>,
    /// The calls that started a subagent and named only its task, whose subagent its session's file has not named yet (#1785).
    /// Empty in a state saved before the field, so `FORMAT` stays.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) spawns: Vec<TaskSpawn>,
    /// The slash command Daniel typed whose forked child is not yet seen, by its prompt id.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) typed_skill: Option<(String, String)>,
    /// Who asks Daniel, for what and since when, while it needs him.
    pub asker: Option<Asker>,
    /// Its prompts, oldest first, each marked with who sent it (danielrispler/Falinks#369, decision 7).
    pub prompts: Vec<Prompt>,
    /// Its turns, oldest first: the rail's feed (danielrispler/Falinks#574). Its checks, subagents and questions name the
    /// turn they started in.
    pub turns: Vec<Turn>,
    /// At your turn, or idle since, with a turn Daniel has not seen (danielrispler/Falinks#556): its row's filled dot and
    /// bold name.
    pub unseen: bool,
    /// How many of its turns Daniel has seen (danielrispler/Falinks#556), which the card store keeps by when the last of them
    /// started (`seen_by`, #1528). The rail's "Where we were" banner counts what happened after them
    /// (danielrispler/plotkeeper#124).
    #[serde(default)]
    pub(crate) seen: usize,
    /// How many it had seen when Daniel selected it: the point "Since you looked" counts from, which the page seeing the
    /// session (`Studio::see_session`, #1019) does not move (danielrispler/plotkeeper#124).
    #[serde(default)]
    pub(crate) seen_at_selection: usize,
    /// What happened after `seen_at_selection`, kept up to date by `update_unseen` for the banner.
    #[serde(default)]
    pub(crate) since_looked: SinceSeen,
    /// The ids of its background tasks, commands included, from their responses and `Stop`'s
    /// `background_tasks`. With its subagents' ids, they are the task ids a wake-up can name.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) tasks: BTreeSet<String>,
    /// The questions its agents asked, oldest first (danielrispler/Falinks#369, decision 21).
    pub questions: Vec<Question>,
    /// Its answered questions, plans and permissions, oldest first: its decision history (danielrispler/Falinks#461,
    /// decision 17). The card store keeps them across restarts and gives them to the pane.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub decisions: Vec<Decision>,
    /// The Bash commands auto mode blocked, in block order (danielrispler/plotkeeper#170).
    #[serde(default)]
    pub blocked_commands: Vec<BlockedCommand>,
    /// Its open plans and questions whose answer hook stopped waiting for the card (#892): the page says "Timed out".
    #[serde(default)]
    pub stopped_waiting: Vec<AskedCall>,
    /// Its blocks on a call that closed lately, newest last, for `ask_state` (#892).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) closed: Vec<Closed>,
    /// The questions answered on the plotkeeper card, by call, whose result has not landed yet.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) carded: BTreeSet<String>,
    /// When its latest turn started and ended (danielrispler/Falinks#461, decision 13).
    pub turn_span: Option<Span>,
    /// Its latest `Stop`, until its next prompt (danielrispler/Falinks#369, decision 19).
    pub stopped: Option<Stopped>,
    /// When its latest turn ended, which took its workers' cards since its last card.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) stopped_at: u64,
    /// The reply its running turn's agent sent in an event of its own before the turn's end, as Cursor's
    /// `afterAgentResponse` does (#362); its turn end takes it when that carries no reply.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) reply: String,
    /// Whether its turn was opened by a wake-up and has had no prompt of Daniel's since.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) woken: bool,
    /// Claude Code's prompt id of its latest turn (danielrispler/Falinks#434, decision 3), `None` until an event of its
    /// own agent carries one.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) turn: Option<String>,
    /// The prompts that arrived during its turn, queued or typed after an interrupt: the next turn's
    /// (danielrispler/Falinks#434, decision 4).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) queued: Vec<Prompt>,
    /// The worktree roots its latest turn touched, each with its base from the first touch (danielrispler/Falinks#434,
    /// decision 9).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) touched: BTreeSet<String>,
    /// The tree the hook recorded at its latest turn's first touch of each worktree, by root (danielrispler/Falinks#486).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) trees: BTreeMap<String, String>,
    /// "worker <name> returned", from its latest wake-up until its own next step or Daniel's next
    /// prompt (danielrispler/Falinks#410, decision 27).
    pub returned: Option<String>,
    /// What its transcript says of its latest turn: the intention, the agent's texts, or why it
    /// cannot be read (danielrispler/Falinks#461, decision 12).
    pub transcript: Transcript,
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) transcript_file: transcript::TranscriptFile,
    /// How far its session file was read, and what it said (#1783). Not saved: a start reads the file again.
    #[serde(skip)]
    pub(crate) session_file: crate::codex_session::SessionFile,
    /// Its first event started it as a resume or a fork, so its transcript is read from its first prompt on
    /// (`Session::reads_since`, #1537). `false` in a state saved before the field, so `FORMAT` stays.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) resumed: bool,
    /// What its agent's adapter reports, which decides what its view shows (decision 4).
    pub capabilities: Capabilities,
    /// The model it runs at, where its agent's hooks say (agy's `modelName`); Claude's is in
    /// `transcript.model`.
    pub model: Option<String>,
    /// Its issue, PR and worktree, which name it unless Daniel renamed it (danielrispler/Falinks#461, decision 19).
    pub identity: Identity,
    /// Its work on its ticket: its kind, its phases and how long its agent worked (danielrispler/Falinks#461, decision
    /// 14).
    pub work: Work,
}

/// What names a session (danielrispler/Falinks#461, decision 19): the issue of its `issue-<n>-…` branch, else the one
/// it claimed with `wayfinder-startup --claim <n>`, else the one its first planning or triage command names (spec
/// #967), the PR the shell finds for its branch, and its worktree's folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Identity {
    pub issue: Option<u64>,
    /// Its folder's branch, from its transcript.
    pub branch: Option<String>,
    pub pr: Option<u64>,
    /// The last segment of its folder's worktree root.
    pub worktree: String,
    /// The derived name: "danielrispler/Falinks#480 · PR danielrispler/Falinks#490 · agent-a1b2", "fix-typo · agent-a1b2" or "main · Falinks".
    pub name: String,
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) claim: Option<u64>,
    /// The issue its first planning or triage command names (spec #967, "The rail (page)").
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) command: Option<u64>,
}

impl Identity {
    pub(crate) fn named(&mut self) {
        let branch = self.branch.as_deref();
        let from_branch = branch
            .and_then(|b| b.strip_prefix("issue-"))
            .and_then(|rest| {
                let digits = rest.split(|c: char| !c.is_ascii_digit()).next()?;
                digits.parse().ok()
            });
        self.issue = from_branch.or(self.claim).or(self.command);
        let shown = branch.filter(|_| from_branch.is_none());
        let parts = [
            self.issue.map(|n| format!("#{n}")),
            shown.map(String::from),
            self.pr.map(|n| format!("PR #{n}")),
            // A task's worktree is often named after its branch.
            Some(self.worktree.clone()).filter(|w| !w.is_empty() && Some(w.as_str()) != shown),
        ];
        self.name = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    }
}

/// The project a folder whose root is `root` belongs to (spec #659): a task's worktree
/// `<main>/.claude/worktrees/<task>` belongs to `<main>`, any other root to itself. The server's start-up registration
/// maps the folder plotkeeper started in through it too (spec #753, "Projects").
pub fn project_of(root: &str) -> &str {
    const MARK: &str = "/.claude/worktrees/";
    match paths::key(root, root).rfind(MARK) {
        Some(at) if at > 0 && root.len() > at + MARK.len() => &root[..at],
        _ => root,
    }
}

/// The worktree folder of the task that `cwd` is in: the path through the folder under
/// `.claude/worktrees/`; `None` outside one, as in a main checkout.
pub(crate) fn task_path(cwd: &str) -> Option<String> {
    const MARK: &str = "/.claude/worktrees/";
    let at = paths::key(cwd, cwd).find(MARK)? + MARK.len();
    let name = cwd[at..].split('/').next().filter(|n| !n.is_empty())?;
    Some(format!("{}{name}", &cwd[..at]))
}

/// The issue a `wayfinder-startup … --claim <n>` command claims.
pub(crate) fn claimed(command: &str) -> Option<u64> {
    if !command.contains("wayfinder-startup") {
        return None;
    }
    let mut words = command.split_whitespace();
    words.find(|w| *w == "--claim")?;
    words.next()?.parse().ok()
}

/// What happened in a worktree since the last card on it: a session's own, or a subagent's that
/// works in a folder of its own (danielrispler/Falinks#369, decisions 10 and 11).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Since {
    /// When that card, or else the first base, was taken.
    pub(crate) at: u64,
    /// The files that other subagents edited or wrote there, relative to its folder, by subagent.
    pub(crate) by: BTreeMap<String, BTreeSet<String>>,
    /// A session's only: its workers' cards since, at any depth.
    pub(crate) cards: Vec<String>,
}

/// 20 minutes, a starting guess (danielrispler/Falinks#369, decision 11 and Further Notes).
pub(crate) const FALLBACK_MS: u64 = 20 * 60 * 1000;

/// A prompt of a session (danielrispler/Falinks#369, decision 7), received at `at`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prompt {
    pub at: u64,
    pub sender: Sender,
    /// The turn it is in, which a wake-up opened (danielrispler/plotkeeper#212); `None` in a log read before.
    #[serde(default)]
    pub turn: Option<usize>,
    /// What it says, which the brief's rewrite reads (danielrispler/Falinks#369, decision 16); the pane never shows it.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub text: String,
}

/// A session's `Stop`, which its row tells about while its turn is over (danielrispler/Falinks#369, decision 19).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stopped {
    /// The id a card on it has (`CardRequest::id`).
    pub card: String,
    /// Whether it requested a card (`Output::Card`). Only a live `Stop` does.
    pub requested: bool,
    /// The first line of the agent's last message.
    pub message: Option<String>,
}

/// A turn of a session, a block in the rail's feed (danielrispler/Falinks#574): from what opened it until it ended.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    /// The prompt id that started it (`Session::past_turn`); `None` for one that started without, and from a state saved
    /// before the field, so `FORMAT` stays: only a line of a turn before that save that lands after it still starts one.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) prompt_id: Option<String>,
    pub started_at: u64,
    pub ended_at: Option<u64>,
    /// The first line of the prompt that opened it, or "worker <name> returned" for a wake-up; empty
    /// until a prompt arrives, as a queued prompt's turn may start on a step.
    pub prompt: String,
    /// Whether `prompt` is a wake-up's (danielrispler/plotkeeper#675), which the rail labels "Woken
    /// by", never as Daniel's. A turn stored before it reads as his.
    #[serde(default)]
    pub wake_up: bool,
    /// The tasks a wake-up's turn took the results of, in order, for an agent that says which
    /// (OpenCode, #779); empty for any other turn.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) results_of: Vec<String>,
    /// The id its `Stop` gives a card or a summary on it (`Stopped::card`); `None` until it stopped.
    pub id: Option<String>,
    /// The first line of its final reply, from its `Stop`.
    pub message: Option<String>,
    /// Why it ended, in its agent's own words on one line, when it ended on an error (#1672): empty when the agent gave no
    /// reason, `None` for any other end and in a state saved before the field, so `FORMAT` stays.
    #[serde(default)]
    pub error: Option<String>,
    /// Its whole final reply, which the rail fetches when its block opens (`Studio::turn_reply`).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub reply: String,
    /// The files its agent and workers changed, `None` until the shell has diffed its trees, and
    /// for an agent that reports no trees (danielrispler/plotkeeper#111).
    pub files: Option<TurnFiles>,
    /// The files of the answer before, while git has failed to give one since.
    #[serde(skip)]
    pub(crate) files_before: Option<TurnFiles>,
    /// The tree the hook recorded of each worktree it touched, at its first touch and at its end,
    /// by root: the start, and the end once it came.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub trees: BTreeMap<String, (String, Option<String>)>,
    /// When the shell was last asked for its files, and whether that was its final ask.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) files_asked: Option<(u64, bool)>,
    /// That ask has no answer yet, so `files` is the one before it.
    #[serde(skip)]
    pub(crate) files_due: bool,
    /// What its live `Stop` in planning or triage held until its files are stored (spec #967, "Extraction"): its round
    /// request, then its summary request. A restart drops them, as it drops a request the shell had not acted on.
    #[serde(skip)]
    pub(crate) held: Vec<Output>,
    /// How its checks ended, its workers' included: each suite's last run (danielrispler/plotkeeper#112).
    #[serde(serialize_with = "serialize_checks")]
    pub checks: Vec<Check>,
    /// The checks the feed lists under it: of its own agent, each one's latest run while it runs or
    /// after it failed, newest first.
    #[serde(default)]
    pub listed: Vec<Listed>,
}

/// Who sent a prompt: Daniel, or Claude Code waking the session when one of its tasks returns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sender {
    Daniel,
    /// A wake-up, with the id of the task it names.
    WakeUp(String),
    /// A known task id in markup the studio does not know: drift, counted as Daniel's.
    Unrecognised(String),
}

impl Turn {
    /// Its final reply came in an event other than its end.
    pub(crate) fn replied(&mut self, reply: &str) {
        self.reply = reply.trim().into();
        let mut lines = self.reply.lines().map(str::trim);
        self.message = lines.find(|l| !l.is_empty()).map(Into::into);
    }

    /// A turn asked for its files for the last time is asked again once new trees `landed`.
    fn ask_again_if_last(&mut self, landed: bool) {
        if landed && self.files_asked.is_some_and(|(_, last)| last) {
            self.files_asked = None;
        }
    }
}

impl Sender {
    /// Whether the prompt counts as Daniel's: anything but a wake-up, drift included.
    pub fn is_daniels(&self) -> bool {
        !matches!(self, Sender::WakeUp(_))
    }
}

/// An `AskUserQuestion` call, which Daniel answers in the terminal (danielrispler/Falinks#369, decision 21).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    /// The call's id, which the answer hook's request names (danielrispler/Falinks#461, decision 16).
    pub(crate) tool_use_id: String,
    /// The subagent that asks, `None` for the session's own agent.
    pub agent: Option<String>,
    /// Its questions and their options, as the tool input gives them.
    pub questions: Value,
    pub answer: Answer,
    /// The turn it was asked in (`Session::turns`).
    pub turn: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// Asked, with no result yet.
    Open,
    /// Daniel's choice for each question, keyed by its text: the `PostToolUse`'s `answers`, kept only
    /// when it is an object of strings (danielrispler/Falinks#434, decision 42).
    Answered(Value),
    /// Its call failed or was interrupted, or its turn or its agent ended first.
    NotAnswered,
}

/// An answered question, plan or permission in its session's decision history (danielrispler/Falinks#461, decision 17).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    /// The call it decided, which keys it in the store.
    pub call: String,
    /// The subagent that asked, `None` for the session's own agent.
    pub agent: Option<String>,
    /// `AskUserQuestion`, `ExitPlanMode`, or the tool a permission was asked for.
    pub tool: String,
    /// What it asked: the call's input, with a question's questions and options or a plan's text.
    pub input: Value,
    /// A question's answers by question text; `"allow"` or `"deny"` for a plan or a permission.
    pub answer: Value,
    /// When it was answered, in Unix milliseconds.
    pub at: u64,
    pub source: Source,
    /// How a plan approved on the card goes on (#892): `auto` for auto mode, `review` for reviewing each edit. `None`
    /// for any other decision, an answer in the terminal and every decision stored before.
    #[serde(default)]
    pub mode: Option<PlanMode>,
    /// What Daniel told Claude to change in a plan he sent back from the card (#892), `None` otherwise.
    #[serde(default)]
    pub message: Option<String>,
}

impl Decision {
    /// The call it decided, as an ask names it.
    pub(crate) fn asked(&self) -> AskedCallRef<'_> {
        AskedCallRef {
            tool: &self.tool,
            input: &self.input,
            agent: self.agent.as_deref(),
        }
    }
}

/// A question the agent asked, with Daniel's reply.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answered {
    pub question: String,
    pub reply: String,
}

/// Each question of `decisions` with Daniel's reply, in the order asked; plans and permissions are left out.
pub fn answered<'a>(decisions: impl IntoIterator<Item = &'a Decision>) -> Vec<Answered> {
    let asked = decisions
        .into_iter()
        .filter(|d| d.tool == crate::claude::QUESTION_TOOL)
        .filter_map(|d| Some((d.input["questions"].as_array()?, d.answer.as_object()?)));
    asked
        .flat_map(|(questions, replies)| {
            questions.iter().filter_map(|asked| {
                let question = asked["question"].as_str()?;
                let reply = replies.get(question)?.as_str()?;
                Some(Answered {
                    question: question.into(),
                    reply: reply.into(),
                })
            })
        })
        .collect()
}

/// A Bash command auto mode blocked, as a card on its session's view (danielrispler/plotkeeper#170).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlockedCommand {
    /// The denied call's `tool_use_id`.
    pub call: String,
    /// The command in full, and the folder it was asked to run in.
    pub command: String,
    pub cwd: String,
    /// The rule that blocked it.
    pub reason: String,
    /// The subagent that asked, `None` for the session's own agent.
    pub agent: Option<String>,
    /// When it was blocked, in Unix milliseconds: its latest block, which a block again renews.
    pub at: u64,
    pub status: BlockedStatus,
    /// The retry's `tool_use_id` once it runs, which `check_output` reads the tail by.
    #[serde(default)]
    pub run: Option<String>,
    /// Its exit code once Finished; `None` when it is unknown, as after a background run.
    #[serde(default)]
    pub exit_code: Option<i32>,
    /// The background task a backgrounded retry started, until its wake-up.
    #[serde(default)]
    pub task: Option<String>,
}

impl BlockedCommand {
    /// Whether `agent`'s call of `tool` in `cwd` is this card's retry: the same command and folder, by
    /// the agent that was blocked or by the session's own agent, which a subagent's card asks to run it.
    pub(crate) fn retried_by(&self, tool: &event::Tool, cwd: &str, agent: Option<&str>) -> bool {
        Some(self.command.as_str()) == tool.command.as_deref()
            && paths::same(&self.cwd, cwd)
            && (agent.is_none() || self.agent.as_deref() == agent)
    }
}

/// Where a blocked command stands. Since the card went (#572) a block only waits until the session moves on; the
/// statuses of Daniel's Allow and its retry come only from a log from before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockedStatus {
    /// Blocked, and Daniel has not chosen.
    Blocked,
    /// Daniel allowed it from the card.
    Allowed,
    /// Its retry runs, from the matching `PreToolUse`.
    Running,
    /// Its retry ended.
    Finished,
    /// Its retry runs in the background, until the wake-up that names its task.
    RunningInBackground,
    /// A new `PermissionDenied` of the same command followed the Allow.
    BlockedAgain,
    /// Its turn ended with no matching call: Daniel's Allow was not used, and "Ask again" retries it.
    AllowedNotRun,
    /// Daniel declined it from the card, which closes it.
    Declined,
    /// The session moved on with no choice made here: Daniel handled it in his agent (#572).
    MovedOn,
}

impl BlockedStatus {
    /// Whether a blocked command in this status waits on Daniel: blocked, also again, until the session moves on.
    pub fn waits(self) -> bool {
        matches!(self, Self::Blocked | Self::BlockedAgain)
    }
}

/// A call that asks Daniel, as the answer hook's ask names it: its tool, its input and the subagent that asks (`None`
/// for the session's own agent).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AskedCall {
    pub tool: String,
    pub input: Value,
    pub agent: Option<String>,
}

/// A call an ask names, borrowed: its tool, its input and the subagent that asks (`None` for the session's own agent).
#[derive(Clone, Copy, Debug)]
pub struct AskedCallRef<'a> {
    pub tool: &'a str,
    pub input: &'a Value,
    pub agent: Option<&'a str>,
}

/// Where an ask's call stands in the core (#892), by `Session::ask_state`: what the server's asks pass and the
/// `answer` command read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AskState {
    /// No block for it yet: its `PreToolUse`, from an async hook, may land after the ask.
    Unseen,
    /// Its block waits on Daniel.
    Open,
    /// Its block waits on Daniel, and the answer hook stopped waiting for the card.
    StoppedWaiting,
    /// Its block closed, answered on the card or in the terminal (which includes the session moving on).
    Closed(Source),
}

/// How many closed blocks a session keeps for `ask_state`: an ask outlives its block by a pass of the read loop.
const CLOSED_KEPT: usize = 16;

impl AskedCall {
    /// It, borrowed.
    pub fn as_ref(&self) -> AskedCallRef<'_> {
        AskedCallRef {
            tool: &self.tool,
            input: &self.input,
            agent: self.agent.as_deref(),
        }
    }
}

impl AskedCallRef<'_> {
    /// Whether it names the same call as `other`: a plan by its text and a question by its questions, so a field one
    /// event carries and another lacks (`planFilePath` at the permission request) can't break the match (#892); any
    /// other call by its whole input; always with its tool and agent.
    pub(crate) fn same(self, other: AskedCallRef<'_>) -> bool {
        self.tool == other.tool
            && self.agent == other.agent
            && asked(self.tool, self.input) == asked(other.tool, other.input)
    }
}

/// The part of `tool`'s input that names its call for `AskedCallRef::same`.
fn asked<'a>(tool: &str, input: &'a Value) -> &'a Value {
    match tool {
        crate::claude::PLAN_TOOL => &input["plan"],
        crate::claude::QUESTION_TOOL => &input["questions"],
        _ => input,
    }
}

/// A block on a call that closed, where, and when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Closed {
    pub(crate) call: AskedCall,
    pub(crate) source: Source,
    /// The closing event's time, in Unix milliseconds.
    #[serde(default)]
    pub(crate) at: u64,
}

/// How a plan approved on the card goes on (#892), as the terminal's first two answers: in auto mode, or asking for
/// each edit (`review`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanMode {
    Auto,
    Review,
}

/// Where Daniel answered: the plotkeeper card, through the answer hook, or the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Card,
    Terminal,
}

/// A subagent of a session (danielrispler/Falinks#369, decisions 5, 6 and 8).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Subagent {
    /// Its `agent_id`, last step, first and latest events, and worktree since.
    #[serde(flatten)]
    pub agent: Agent,
    pub parent: Parent,
    pub kind: Kind,
    /// Its name: its spawn's description, else the first 5 characters of its id. Its type, such as
    /// `Explore`.
    pub name: String,
    pub agent_type: Option<String>,
    /// `running`, then how it ended: its wake-up's `<status>`, such as `completed` or `killed`, or
    /// `completed` when only its `SubagentStop`, its spawn's response or its session's `Stop` says it
    /// ended.
    pub status: Status,
    /// When its end was received, in Unix milliseconds.
    pub ended_at: Option<u64>,
    /// Each time its end was received, which a step of its own after the end does not take back
    /// (danielrispler/plotkeeper#212).
    #[serde(default)]
    pub ends: Vec<u64>,
    /// The first line of its last message, from its `SubagentStop`.
    pub result: Option<String>,
    /// Its whole last message, which its summary reads (danielrispler/Falinks#535); the pane never shows it.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub message: String,
    /// Daniel opened its line after it failed (danielrispler/Falinks#434, decision 39).
    pub opened: bool,
    /// The turn of its session it was first seen in (`Session::turns`).
    pub turn: Option<usize>,
    /// The folder of its first event that has one: its worktree, or its parent's folder.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub folder: Option<String>,
    /// Its folder's worktree root, and the owner key of the cards on its changes there, decided at
    /// its first folder and never again (danielrispler/Falinks#434, decision 11).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) root: String,
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) owner: String,
    /// What its spawn asked it to do, which its brief's rewrite reads; the pane never shows it.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub prompt: String,
    /// Its spawn's call, by `tool_use_id`, and the agent that made it, `None` for the session's own.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    spawn: Option<(String, Option<String>)>,
    /// The prompt id of its first event.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    first_prompt: Option<String>,
    /// Its own session file, and the turn of its own it is in, as its hook lines last said (#1785). Empty for an agent whose
    /// subagents have none, and in a state saved before the fields, so `FORMAT` stays.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) file: String,
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) file_turn: Option<String>,
    /// When the first line of that turn came, which started this run of it.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) file_turn_at: u64,
    /// How far that file was read, and what it said. Not saved: a start reads the file again.
    #[serde(skip)]
    pub(crate) session_file: crate::codex_session::SessionFile,
}

/// A call that started a subagent, known by its task alone (#1785).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct TaskSpawn {
    pub(crate) call: String,
    /// The subagent that made the call, `None` for the session's own agent.
    pub(crate) by: Option<String>,
    pub(crate) task: String,
    /// The turn the call is in.
    pub(crate) turn: Option<usize>,
}

/// The state a session's own agent and each subagent share (danielrispler/Falinks#410, decision 22). Its id is the owner
/// key of its card stream.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub last_step: Option<Step>,
    /// When the hook received its first and its latest event (`studio_received_ms`), in Unix
    /// milliseconds.
    pub started_at: u64,
    pub last_event_at: u64,
    /// When its last step started, and ended at its result or its turn's end (danielrispler/Falinks#461, decision 13).
    pub step_span: Option<Span>,
    /// The last file it changed this turn, or else the last it read; `None` before either, and in a state saved before the
    /// field, so `FORMAT` stays (spec #1556, "What the server says").
    #[serde(default)]
    pub last_touch: Option<Touch>,
    /// The last step's `tool_use_id`, whose result ends it.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    step_call: String,
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) since: Since,
}

/// A file an agent read or changed, which is where the map shows the agent (spec #1556).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Touch {
    /// As recorded, a relative one joined to its call's folder.
    pub path: String,
    /// Whether the agent changed it, this turn. A subagent's turn is its whole run: its session's next prompt is not its own.
    pub changed: bool,
    /// When, in Unix milliseconds.
    pub at: u64,
}

/// When something started and ended, in Unix milliseconds as the hook received them; `end` is `None`
/// while it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub start: u64,
    pub end: Option<u64>,
}

impl Agent {
    pub(crate) fn new(id: &str, at: u64) -> Self {
        Agent {
            id: id.into(),
            started_at: at,
            last_event_at: at,
            ..Agent::default()
        }
    }

    /// Takes `touch` unless what it is on stands: a file it changed this turn outlasts any read, and of two alike the
    /// later stands, so events that land out of order leave it where they would have in order.
    fn touch(&mut self, touch: Touch) {
        let order = |t: &Touch| (t.changed, t.at);
        if self.last_touch.as_ref().map(order) < Some(order(&touch)) {
            self.last_touch = Some(touch);
        }
    }

    /// Its step of call `call` starts at `at`.
    pub(crate) fn step(&mut self, step: Step, call: &str, at: u64) {
        self.last_step = Some(step);
        self.step_call = call.into();
        self.step_span = Some(Span {
            start: at,
            end: None,
        });
    }

    /// Call `call`'s result came at `at`: it ends the step when it is the last step's.
    // shortcut: the hooks are async, so a result that lands before its step's start leaves that step
    // running until the next one or the turn's end; remember ended calls if that shows.
    pub(crate) fn step_done(&mut self, call: &str, at: u64) {
        let span = self.step_span.as_mut().filter(|_| self.step_call == call);
        if let Some(span) = span.filter(|s| s.end.is_none()) {
            span.end = Some(at);
        }
    }
}

impl Subagent {
    /// Ends it at `at`, with its wake-up's `status`, or with none from any other signal. A wake-up's
    /// status overrides the others.
    fn end(&mut self, status: Option<&str>, at: u64) {
        if let Some(status) = status {
            self.status = Status::from(status);
        } else if self.status == Status::Running {
            self.status = Status::Completed;
        }
        if self.ended_at.is_none() {
            self.ends.push(at);
        }
        self.ended_at.get_or_insert(at);
    }

    /// It runs, again when it had ended, if `on`.
    fn runs(&mut self, on: bool) {
        if on {
            self.status = Status::Running;
            self.ended_at = None;
        }
    }

    /// Whether it began the turn it is in after `at`, so an end from then is an earlier turn's that landed late (#1785).
    /// Never for one with no turns of its own.
    fn began_after(&self, at: u64) -> bool {
        at < self.file_turn_at
    }

    /// It ended with a status other than `completed`, such as `killed`.
    pub fn failed(&self) -> bool {
        matches!(self.status, Status::Ended(_))
    }

    /// A subagent that succeeded, or one that failed and Daniel opened, folds into its parent's line
    /// (danielrispler/Falinks#369, story 18), a worker as a helper does (danielrispler/Falinks#535). A failed child stays visible until he
    /// opens it.
    pub fn faded(&self) -> bool {
        self.status == Status::Completed || self.failed() && self.opened
    }
}

/// A subagent's status, serialized as its text: `running`, `completed`, or its wake-up's other
/// `<status>`, such as `killed`.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Running,
    Completed,
    Ended(String),
}

impl From<&str> for Status {
    fn from(text: &str) -> Self {
        match text {
            "running" => Status::Running,
            "completed" => Status::Completed,
            other => Status::Ended(other.into()),
        }
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Status::Running => "running",
            Status::Completed => "completed",
            Status::Ended(text) => text,
        })
    }
}

impl<'de> Deserialize<'de> for Status {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Status::from(String::deserialize(deserializer)?.as_str()))
    }
}

impl Serialize for Status {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Each subagent with its computed `failed` and `faded`, and its prompt's first line, `asked`, which
/// the rail's history shows under its name (danielrispler/Falinks#535).
fn serialize_agents<S: serde::Serializer>(
    agents: &[Subagent],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Wire<'a> {
        #[serde(flatten)]
        agent: &'a Subagent,
        failed: bool,
        faded: bool,
        asked: Option<&'a str>,
    }
    let wire = agents.iter().map(|agent| Wire {
        agent,
        failed: agent.failed(),
        faded: agent.faded(),
        asked: agent.prompt.lines().map(str::trim).find(|l| !l.is_empty()),
    });
    serializer.collect_seq(wire)
}

/// A turn's checks as the page reads them (#1436): of each one's runs only the last, and of that only its call and
/// worker. On the turn and not on `checks::Run`, whose every field stored facts keep. `Studio::save` gets them whole.
fn serialize_checks<S: serde::Serializer>(
    checks: &[Check],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    if !crate::saved::unsaved(&checks) {
        return serializer.collect_seq(checks);
    }
    #[derive(Serialize)]
    struct LastRun<'a> {
        call: &'a str,
        agent: Option<&'a str>,
    }
    #[derive(Serialize)]
    struct Wire<'a> {
        suite: &'a str,
        worktree: &'a str,
        foreign: bool,
        status: CheckStatus,
        retries: u32,
        /// Empty for a check with no run.
        runs: Vec<LastRun<'a>>,
    }
    let wire = checks.iter().map(|check| Wire {
        suite: &check.suite,
        worktree: &check.worktree,
        foreign: check.foreign,
        status: check.status,
        retries: check.retries,
        runs: (check.runs.last().iter())
            .map(|run| LastRun {
                call: &run.call,
                agent: run.agent.as_deref(),
            })
            .collect(),
    });
    serializer.collect_seq(wire)
}

/// Who spawned a subagent: the session's own agent, another subagent, or no known spawn.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Parent {
    Session,
    Agent(String),
    #[default]
    Unattached,
}

/// A worker is spawned with its own worktree, or changes files; any other subagent is a helper
/// (danielrispler/Falinks#369, decision 6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Worker,
    #[default]
    Helper,
}

/// What happened in a session since Daniel looked: its turns after the last he saw, the files they changed and how
/// their checks ended (danielrispler/plotkeeper#124).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SinceSeen {
    pub turns: usize,
    /// Distinct files, by worktree and path.
    pub files: usize,
    pub passed: usize,
    pub failed: usize,
    pub ran: usize,
}

impl Session {
    /// Sets its project (spec #659) from the folder root `root` finds, the first time only: a session that has one keeps
    /// it, so a later folder never moves it. `root` runs only then.
    pub(crate) fn set_project_once(&mut self, root: impl FnOnce() -> String) {
        if self.project.is_empty() {
            self.project = project_of(&root()).into();
        }
    }

    /// The worktrees its turns name, some of them more than once.
    pub fn turn_roots(&self) -> impl Iterator<Item = &str> {
        let trees = self.turns.iter().flat_map(|turn| turn.trees.keys());
        let rows = self.ledger.rows().iter();
        let calls = (rows.filter(|row| row.turn.is_some())).flat_map(|row| &row.roots);
        trees.chain(calls).map(String::as_str)
    }

    /// How many of its turns Daniel has seen.
    pub fn seen(&self) -> usize {
        self.seen
    }

    /// The turns Daniel has seen, for the card store to keep.
    pub(crate) fn seen_turns(&self) -> SeenTurns {
        let last = self.seen.checked_sub(1).and_then(|i| self.turns.get(i));
        SeenTurns {
            count: self.seen,
            last_started_at: last.map(|t| t.started_at),
        }
    }

    /// How many of its turns `facts` say Daniel has seen: those up to the last one he saw, found by when it started, since it
    /// may have fewer turns than when he saw them (#1528). A build from before kept only their count, which is turned into
    /// that time here, once: `facts` keep it from then on.
    fn seen_by(&self, facts: &mut LiveFacts) -> usize {
        let id = &self.agent.id;
        let count = facts.seen.get(id).copied().unwrap_or_default();
        let nth = |count: usize| self.turns.get(count.checked_sub(1)?).map(|t| t.started_at);
        if !facts.seen_at.contains_key(id)
            && let Some(at) = nth(count.min(self.turns.len()))
        {
            facts.seen_at.insert(id.clone(), at);
        }
        match facts.seen_at.get(id) {
            // The count still names that turn, which also tells turns of one time apart.
            Some(at) if nth(count) == Some(*at) => count,
            Some(at) => (self.turns.iter())
                .rposition(|t| t.started_at <= *at)
                .map_or(0, |last| last + 1),
            None => 0,
        }
    }

    /// Applies what the live app learned of it that the event log does not hold: the card store's live-only `facts`, and
    /// those of its `cards`' requests that are this session's (danielrispler/Falinks#434, decisions 37 and 38).
    /// `Studio::restore` calls it for every session after a replay; a session read back from its own file takes it alone.
    pub fn restore(&mut self, facts: &mut LiveFacts, cards: &[CardRequest]) {
        for agent in &mut self.agents {
            if facts.promoted.contains(&agent.agent.id) {
                agent.kind = Kind::Worker;
            }
            agent.opened |= facts.opened.contains(&agent.agent.id);
        }
        let id = self.agent.id.clone();
        self.seen = self.seen_by(facts);
        self.update_unseen();
        let ours: Vec<(&CardRequest, u64)> = cards
            .iter()
            .filter(|r| r.session_id == id)
            .map(|r| (r, card_time(&r.id)))
            .collect();
        // Its own last card, or else its last `Stop`, took the worker cards before it.
        let own = ours.iter().filter(|(r, _)| r.agent.is_none());
        let taken = own.map(|(_, at)| *at).fold(self.stopped_at, u64::max);
        for (request, at) in ours {
            let owner = request.owner();
            // Each owner's fallback counts from its newest card.
            if owner == id || self.subagent(owner).is_some() {
                let since = &mut self.record_mut(owner).since;
                since.at = since.at.max(at);
            }
            let cards = &mut self.agent.since.cards;
            // One that kept its worker cards, or had these facts before, holds it already.
            if request.agent.is_some() && at > taken && !cards.contains(&request.id) {
                cards.push(request.id.clone());
            }
        }
    }

    /// Where its agent's transcript is, as its hooks last said; empty when none said.
    pub fn transcript_path(&self) -> &str {
        &self.transcript_file.path
    }

    /// The time from which its transcript lines are its own (spec #1521, "Resuming"): earlier ones are passed over, so a
    /// session deleted for good that its agent resumes shows only what is new. It is `WRITTEN_BEFORE` before plotkeeper's
    /// first event of it, or, when that is a resume or a fork, before its first prompt, as a fork copies lines; `None` until
    /// that prompt comes.
    pub fn reads_since(&self) -> Option<u64> {
        let first = if self.resumed {
            (self.prompts.iter().chain(&self.queued))
                .map(|p| p.at)
                .min()?
        } else {
            self.agent.started_at
        };
        Some(first.saturating_sub(transcript::WRITTEN_BEFORE))
    }

    /// What its turns after the last one Daniel saw before he selected it did.
    pub fn since(&self) -> SinceSeen {
        self.since_looked
    }

    fn count_since(&self) -> SinceSeen {
        let turns = &self.turns[self.seen_at_selection.min(self.turns.len())..];
        let files: BTreeSet<(&str, &str)> = turns
            .iter()
            .filter_map(|turn| turn.files.as_ref())
            .flat_map(|found| &found.files)
            .map(|file| (file.root.as_str(), file.path.as_str()))
            .collect();
        let count = |status| {
            turns
                .iter()
                .flat_map(|turn| &turn.checks)
                .filter(|check| check.status == status)
                .count()
        };
        SinceSeen {
            turns: turns.len(),
            files: files.len(),
            passed: count(CheckStatus::Passed),
            failed: count(CheckStatus::Failed),
            ran: count(CheckStatus::Ran),
        }
    }

    pub(crate) fn update_unseen(&mut self) {
        // Going idle keeps the mark: only Daniel seeing the session clears it (danielrispler/Falinks#556).
        self.unseen =
            matches!(self.state, State::YourTurn | State::Idle) && self.turns.len() > self.seen;
        self.since_looked = self.count_since();
    }

    /// Its subagent `id`, at any depth.
    pub fn subagent(&self, id: &str) -> Option<&Subagent> {
        self.agents.iter().find(|a| a.agent.id == id)
    }

    /// The name of subagent `id`: its own, or else the first 5 characters of `id` (danielrispler/Falinks#410, decision 26).
    pub fn agent_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.subagent(id).map_or(short(id, 5), |a| &a.name)
    }

    /// Subagent `id`, added in "unattached" when this is the first event that names it.
    fn agent(&mut self, id: &str, at: u64) -> &mut Subagent {
        let index = match self.agents.iter().position(|a| a.agent.id == id) {
            Some(index) => index,
            None => {
                let turn = self.current_turn();
                self.agents.push(Subagent {
                    agent: Agent::new(id, at),
                    name: short(id, 5).into(),
                    status: Status::Running,
                    turn,
                    ..Subagent::default()
                });
                self.agents.len() - 1
            }
        };
        &mut self.agents[index]
    }

    /// Takes in `worker`, until now a session of its own, as its subagent (#1786): its lines came before this session's
    /// first. `own_call` gives a call of it its id here. Its calls until now are of no turn, as none of this session's ran.
    /// It has no questions or decisions to bring: agy's calls make none.
    pub(crate) fn take_in(
        &mut self,
        worker: Session,
        own_call: impl Fn(&str) -> String,
        roots: &Roots,
    ) {
        let id = worker.agent.id.clone();
        let mut rows: Vec<Row> = worker.ledger.into();
        for row in &mut rows {
            row.agent = Some(id.clone());
            row.call = own_call(&row.call);
            row.turn = None;
        }
        let changed = (rows.iter()).any(|r| r.edits() && r.outcome == Some(Outcome::Succeeded));
        rows.extend(Vec::from(std::mem::take(&mut self.ledger)));
        self.ledger = rows.into();
        self.running
            .extend(worker.running.into_iter().map(|c| Call {
                id: c.id.as_deref().map(&own_call),
                agent: Some(id.clone()),
                ..c
            }));
        self.blocks.extend(worker.blocks.into_iter().map(|b| {
            Block {
                agent: Some(id.clone()),
                named: true,
                calls: (b.calls.iter())
                    .map(|(call, _)| (own_call(call), Some(id.clone())))
                    .collect(),
                ..b
            }
        }));

        let root = roots.of(&worker.cwd);
        let shares = paths::same(&roots.of(&self.cwd), &root);
        let owner = if shares { &self.agent.id } else { &id }.clone();
        let agent = self.agent(&id, worker.agent.started_at);
        agent.agent = worker.agent;
        agent.agent.step_call = own_call(&agent.agent.step_call);
        agent.parent = Parent::Session;
        if changed {
            agent.kind = Kind::Worker;
        }
        if let Some(asked) = worker.prompts.into_iter().next() {
            agent.prompt = asked.text;
        }
        if !worker.cwd.is_empty() {
            agent.folder = Some(worker.cwd);
            (agent.root, agent.owner) = (root, owner);
        }
        if let Some(turn) = worker.turns.into_iter().next_back()
            && let Some(at) = turn.ended_at
        {
            agent.end(turn.error.map(|_| "failed"), at);
            agent.result = turn.message;
            agent.message = turn.reply;
        }
        if worker.ended {
            let at = agent.agent.last_event_at;
            agent.end(None, at);
        }
        self.settle_state();
    }

    /// The spawns known by their task alone that no subagent is matched to.
    fn free_tasks(&self) -> Vec<&TaskSpawn> {
        let bound = |call: &str| {
            let mut spawns = self.agents.iter().filter_map(|a| a.spawn.as_ref());
            spawns.any(|(id, _)| id == call)
        };
        self.spawns.iter().filter(|s| !bound(&s.call)).collect()
    }

    /// Makes subagent `id` the one that `spawn` started, and takes the spawn from any other it was matched to.
    pub(crate) fn started_by(&mut self, id: &str, spawn: TaskSpawn, at: u64) {
        for agent in &mut self.agents {
            if agent.agent.id != id && agent.spawn.as_ref().is_some_and(|(c, _)| *c == spawn.call) {
                agent.spawn = None;
                agent.name = short(&agent.agent.id, 5).into();
            }
        }
        let agent = self.agent(id, at);
        agent.name = spawn.task;
        agent.turn = spawn.turn.or(agent.turn);
        agent.parent = spawn.by.clone().map_or(Parent::Session, Parent::Agent);
        agent.spawn = Some((spawn.call, spawn.by));
    }

    /// Ends subagent `id` at `at`, unless it has ended.
    pub(crate) fn end_subagent(&mut self, id: &str, at: u64) {
        self.agent(id, at).end(None, at);
    }

    /// The agent that spawned subagent `a`, when that is another subagent: by its spawn's response,
    /// or else by the spawn call it was matched to.
    fn spawner<'a>(&self, a: &'a Subagent) -> Option<&'a str> {
        match &a.parent {
            Parent::Agent(parent) => Some(parent),
            Parent::Session => None,
            Parent::Unattached => a.spawn.as_ref()?.1.as_deref(),
        }
    }

    /// The running subagents that `event` ends (danielrispler/Falinks#434, decision 18), each with its status, `None`
    /// when the signal tells none, and when it ended.
    pub(crate) fn ends(&self, event: &Event) -> Vec<(String, Option<String>, u64)> {
        let at = event.studio_received_ms;
        let mut ends: Vec<(String, Option<String>, u64)> = Vec::new();
        let mut end = |id: &str, status: Option<&str>, at| {
            ends.push((id.into(), status.map(Into::into), at));
        };
        let spawned_by = |call: &str| {
            let agents = self.agents.iter();
            let call = call.to_string();
            agents.filter(move |a| a.spawn.as_ref().is_some_and(|(id, _)| *id == call))
        };
        for happened in &event.happened {
            match happened {
                Happened::SubagentEnd => {
                    let status = event.failed().map(|_| "failed");
                    event.agent_id.iter().for_each(|id| end(id, status, at));
                }
                // A wake-up names the task it reports on, and how it ended (danielrispler/Falinks#370 note).
                Happened::TasksReported(tasks) => {
                    let late = |id: &str| self.subagent(id).is_some_and(|a| a.began_after(at));
                    let tasks = tasks.iter().filter(|(id, _)| !late(id));
                    tasks.for_each(|(id, s)| end(id, Some(s), at));
                }
                // A foreground spawn's response comes at its end.
                Happened::SubagentSpawned(spawned) if spawned.finished => {
                    end(&spawned.child, None, at);
                }
                Happened::ToolEnd {
                    tool,
                    id,
                    failed: true,
                } if tool.kind == ToolKind::Spawn => {
                    let children = spawned_by(id);
                    children.for_each(|a| end(&a.agent.id, Some("interrupted"), at));
                }
                // The running tasks that a turn's end lists: a child of the session's own agent
                // that it no longer lists has ended, at its last event.
                // shortcut: only the session's own children, since whether it lists their children is
                // unseen; widen it if a recorded log shows it does. An unattached subagent with
                // no spawn call ends too (danielrispler/plotkeeper#67): an id that Claude Code
                // names in one stray event lists in no `Stop`. A step after its end runs it again.
                Happened::TurnEnd if event.agent_id.is_none() => {
                    if let Some(tasks) = event.background_tasks() {
                        let listed = |id: &str| tasks.iter().any(|task| task == id);
                        let children = self.agents.iter().filter(|a| {
                            a.parent == Parent::Session
                                || (a.parent == Parent::Unattached && a.spawn.is_none())
                        });
                        let gone = children.filter(|a| !listed(&a.agent.id));
                        gone.for_each(|a| end(&a.agent.id, None, a.agent.last_event_at));
                    }
                }
                // A `/clear` ends the conversation it leaves, whether or not that one's own end came (#1784).
                Happened::SessionEnd | Happened::StartedFrom(event::Start::Clear) => {
                    self.agents.iter().for_each(|a| end(&a.agent.id, None, at));
                }
                _ => {}
            }
        }
        // A turn that ends without its `Stop` ends the subagents it runs in the foreground: their
        // spawn calls are still open. A background spawn's call closes at its launch.
        if self.ends_turn_early(event) {
            let own = self
                .running
                .iter()
                .filter(|c| c.agent.is_none() && c.kind == ToolKind::Spawn);
            let calls = own.filter_map(|c| c.id.as_deref());
            let children = calls.flat_map(spawned_by);
            children.for_each(|a| end(&a.agent.id, Some("interrupted"), at));
        }
        // An agent that ends other than completed ends its running descendants too, but none that has a session file of its
        // own, which says how that one ended (#1785).
        let mut index = 0;
        while let Some((id, status, at)) = ends.get(index).cloned() {
            index += 1;
            let Some(status) = status.filter(|s| s != "completed") else {
                continue;
            };
            let ends_with_it = |a: &&Subagent| a.file.is_empty() && self.spawner(a) == Some(&id);
            let children = self.agents.iter().filter(ends_with_it);
            let children: Vec<String> = children.map(|a| a.agent.id.clone()).collect();
            for child in children {
                if !ends.iter().any(|(ended, ..)| *ended == child) {
                    ends.push((child, Some(status.clone()), at));
                }
            }
        }
        let running = |id: &str| self.subagent(id).is_some_and(|a| a.ended_at.is_none());
        ends.retain(|(id, ..)| running(id));
        ends
    }

    /// Whether `id` is an internal fork of a subagent (danielrispler/plotkeeper#37): an unknown id
    /// that matches no open spawn call, whose first event is in a worktree that another subagent
    /// owns. Claude Code runs it under an `agent_id` of its own, and it gets no subagent.
    fn is_fork(&self, id: &str, event: &Event, roots: &Roots) -> bool {
        let root = roots.of(&event.cwd);
        let bound = |call: &Option<String>| {
            let mut spawns = self.agents.iter().filter_map(|a| a.spawn.as_ref());
            spawns.any(|(id, _)| Some(id) == call.as_ref())
        };
        let mut open = self.running.iter().filter(|c| c.kind == ToolKind::Spawn);
        self.subagent(id).is_none()
            && !root.is_empty()
            && !open.any(|c| c.agent.as_deref() != Some(id) && !bound(&c.id))
            && self
                .agents
                .iter()
                .any(|a| paths::same(&a.root, &root) && a.owner == a.agent.id)
    }

    /// Updates the subagent tree with one event. A spawn's response names its child (`agentId`),
    /// and every child event names its agent (`agent_id`). `left` when the line is of a conversation that a `/clear` left.
    #[allow(
        clippy::too_many_lines,
        reason = "left whole when the lint came in (#555); spec #548 names no split of it"
    )]
    pub(crate) fn track_agents(
        &mut self,
        event: &Event,
        left: bool,
        worktree_changed: bool,
        roots: &Roots,
    ) {
        let at = event.studio_received_ms;
        for (id, status, at) in self.ends(event) {
            self.agent(&id, at).end(status.as_deref(), at);
        }
        // Such a worker is no fork, and its session's own even when another worker started it.
        let of_session = event.has(|h| matches!(h, Happened::WorksForSession { .. }));
        // Nor is one with a session file of its own (#1785).
        let own_thread = event.has(|h| matches!(h, Happened::OwnThread { .. }));
        if let Some(id) = event
            .agent_id
            .as_ref()
            .filter(|id| of_session || own_thread || !self.is_fork(id, event, roots))
        {
            // A child's first event matches it to the oldest open spawn call with no child yet.
            // shortcut: no event names both a child and its spawn's call until the spawn's response,
            // so two spawns open at once may swap; match by a shared field if a recording shows one.
            if self.subagent(id).is_none() {
                let bound = |call: &Option<String>| {
                    let mut spawns = self.agents.iter().filter_map(|a| a.spawn.as_ref());
                    spawns.any(|(id, _)| Some(id) == call.as_ref())
                };
                let open = self.running.iter().filter(|c| c.kind == ToolKind::Spawn);
                let call = open
                    .filter(|c| c.agent.as_ref() != Some(id))
                    .find(|c| !bound(&c.id));
                let spawn = call.and_then(|c| Some((c.id.clone()?, c.agent.clone())));
                // Of several spawns known by their task alone it can be any, until its session's file says which.
                let (spawn, task) = match (spawn, &self.free_tasks()[..]) {
                    (None, [only]) => (None, Some((*only).clone())),
                    (spawn, []) => (spawn, None),
                    _ => (None, None),
                };
                let agent = self.agent(id, at);
                agent.spawn = spawn;
                agent.first_prompt.clone_from(&event.prompt_id);
                if let Some(task) = task {
                    self.started_by(id, task, at);
                }
            }
            // Its owner, at its first folder: itself in a worktree other than its parent's, else its
            // parent's owner.
            let first = self.subagent(id).is_some_and(|a| a.folder.is_none());
            let root = roots.of(&event.cwd);
            let owner = match self.subagent(id).and_then(|a| self.spawner(a)) {
                Some(parent) => self
                    .subagent(parent)
                    .filter(|p| !p.owner.is_empty() && paths::same(&p.root, &root))
                    .map(|p| p.owner.clone()),
                None => paths::same(&roots.of(&self.cwd), &root).then(|| self.agent.id.clone()),
            };
            let home = self.new_home(id, event, roots);
            let agent = self.agent(id, at);
            agent.agent.last_event_at = agent.agent.last_event_at.max(at);
            if of_session {
                agent.parent = Parent::Session;
            }
            if agent.agent_type.is_none() {
                agent.agent_type.clone_from(&event.agent_type);
            }
            // Its first folder is its first base (`Studio::look`).
            if first && !event.cwd.is_empty() {
                agent.folder = Some(event.cwd.clone());
                agent.agent.since.at = at;
                agent.owner = owner.unwrap_or_else(|| id.clone());
                agent.root = root;
            }
            // The first other worktree it touches is its home from then on (danielrispler/plotkeeper#206).
            if let Some(home) = home {
                agent.folder = Some(home.clone());
                agent.root = home;
                agent.owner = id.clone();
                agent.agent.since.at = at;
            }
            // A changed file promotes a helper at that step: an `Edit` or `Write` that succeeded, or
            // a command that changed its worktree and either succeeded or ran and failed (danielrispler/Falinks#434,
            // decision 21).
            let kind = event.tool().map(|t| &t.kind);
            let changed = kind == Some(&ToolKind::Edit) && event.tool_succeeds()
                || kind == Some(&ToolKind::Command) && worktree_changed && event.ran();
            // Sent before its end and landed after, a line runs it no more.
            let over = left && own_thread;
            // So does one stamped after the end of its own turn, which its session file told (#1785).
            let of_its_turn = event.happened.iter().any(|happened| {
                matches!(happened, Happened::OwnThread { turn, .. } if turn.is_some() && *turn == agent.file_turn)
            });
            let late = over || agent.ended_at.is_some_and(|end| at < end || of_its_turn);
            for happened in &event.happened {
                match happened {
                    // A step after its end means its parent continued it (`SendMessage`).
                    Happened::ToolStart { tool, id } => {
                        let step = Step::new(tool, &event.cwd);
                        agent.agent.step(step, id, at);
                        agent.runs(!late);
                    }
                    Happened::WorksForSession { starts } => agent.runs(*starts && !late),
                    Happened::OwnThread { file, turn } => {
                        agent.file.clone_from(file);
                        // A line of the turn before can land after this one's first.
                        if agent.file_turn != *turn && !agent.began_after(at) {
                            agent.file_turn.clone_from(turn);
                            agent.file_turn_at = at;
                        }
                    }
                    Happened::ToolEnd { id, .. } => {
                        agent.agent.step_done(id, at);
                        if changed {
                            agent.kind = Kind::Worker;
                        }
                    }
                    Happened::SubagentEnd => {
                        let mut lines = event.reply().lines().map(str::trim);
                        agent.result = lines.find(|line| !line.is_empty()).map(Into::into);
                        agent.message = event.reply().into();
                        agent.end(event.failed().map(|_| "failed"), at);
                    }
                    _ => {}
                }
            }
            if over {
                agent.end(None, at);
            }
        }
        if let Some(task) = event.background_task() {
            self.tasks.insert(task.into());
        }
        self.tasks
            .extend(event.background_tasks().into_iter().flatten().cloned());
        for happened in &event.happened {
            match happened {
                Happened::SubagentSpawned(spawned) => {
                    let parent = (event.agent_id.clone().filter(|_| !of_session))
                        .map_or(Parent::Session, Parent::Agent);
                    let call = spawned.call.clone();
                    for agent in &mut self.agents {
                        if agent.spawn.as_ref().is_some_and(|(id, _)| *id == call) {
                            agent.spawn = None;
                        }
                    }
                    // A child no event named before is of the turn that spawned it.
                    let new = self.subagent(&spawned.child).is_none();
                    let past = self.past_turn(event).filter(|_| new);
                    let agent = self.agent(&spawned.child, at);
                    agent.turn = past.or(agent.turn);
                    agent.spawn = Some((call, event.agent_id.clone()));
                    agent.parent = parent;
                    if let Some(name) = &spawned.name {
                        agent.name.clone_from(name);
                    }
                    agent.prompt.clone_from(&spawned.prompt);
                    if agent.agent_type.is_none() {
                        agent.agent_type.clone_from(&spawned.agent_type);
                    }
                    if spawned.worktree {
                        agent.kind = Kind::Worker;
                    }
                    // A foreground spawn's response comes at its end.
                    if spawned.finished {
                        agent.end(None, at);
                    }
                }
                Happened::TaskSpawned { call, task } => {
                    let spawn = TaskSpawn {
                        call: call.clone(),
                        by: event.agent_id.clone(),
                        task: task.clone(),
                        turn: self.call_turn(event),
                    };
                    // One whose first line landed while the call ran was matched to it.
                    let mut agents = self.agents.iter();
                    let child = agents.find(|a| a.spawn.as_ref().is_some_and(|(id, _)| id == call));
                    if let Some(id) = child.map(|a| a.agent.id.clone()) {
                        self.started_by(&id, spawn.clone(), at);
                    }
                    self.spawns.push(spawn);
                }
                // A wake-up's status overrides how another signal ended its task.
                Happened::TasksReported(tasks) => {
                    for (id, status) in tasks {
                        let mut agents = self.agents.iter_mut();
                        let agent = agents.find(|a| a.agent.id == *id && !a.began_after(at));
                        if let Some(agent) = agent {
                            agent.end(Some(status), at);
                        }
                    }
                }
                Happened::SkillTyped(command) => {
                    self.typed_skill = event.prompt_id.clone().zip(Some(command.clone()));
                }
                _ => {}
            }
        }
        // A skill Daniel typed forks its child with no call that names it: its first child of
        // the same prompt id with no spawn call is the fork, whichever of the two the hooks
        // deliver first. A stray id with no type (danielrispler/plotkeeper#67) is none.
        if let Some((prompt, command)) = &self.typed_skill {
            let fork = self.agents.iter_mut().find(|a| {
                a.parent == Parent::Unattached
                    && a.spawn.is_none()
                    && a.first_prompt.as_ref() == Some(prompt)
                    && a.agent_type.as_ref().is_some_and(|t| !t.is_empty())
            });
            if let Some(fork) = fork {
                fork.parent = Parent::Session;
                fork.name.clone_from(command);
                self.typed_skill = None;
            }
        }
        // A subagent that ended asks Daniel nothing, and its calls never resolve.
        let ended = self.agents.iter().filter(|a| a.ended_at.is_some());
        let ended: BTreeSet<String> = ended.map(|a| a.agent.id.clone()).collect();
        let ended = |agent: &Option<String>| agent.as_ref().is_some_and(|a| ended.contains(a));
        self.blocks.retain(|w| !(w.named && ended(&w.agent)));
        self.running.retain(|call| !ended(&call.agent));
        self.resolve(|(_, agent)| ended(agent));
    }

    /// The subagent a wake-up with no markup is taken to be from: the one that ended last since the
    /// turn before the wake-up's started, as its report is what wakes the session, or else the one that sent the
    /// latest event (its `Stop` may land after the wake-up); empty when there is none.
    pub(crate) fn woken_by(&self) -> String {
        let since = (self.turns.iter().nth_back(1)).map_or(0, |turn| turn.started_at);
        let ended = self.agents.iter().filter(|a| a.ended_at >= Some(since));
        let last = (ended.max_by_key(|a| a.ended_at))
            .or_else(|| self.agents.iter().max_by_key(|a| a.agent.last_event_at));
        last.map(|a| a.agent.id.clone()).unwrap_or_default()
    }

    /// Names the latest turn, a wake-up's, after `tasks` too, whose results it took (#779): "worker
    /// A returned", "workers A and B returned", or "background job returned" when it took none of a
    /// subagent's. A turn Daniel prompted keeps its prompt.
    pub(crate) fn wake_up_took(&mut self, tasks: &[String]) {
        let Some(turn) = self.turns.last_mut().filter(|t| t.wake_up) else {
            return;
        };
        for task in tasks {
            if !turn.results_of.contains(task) {
                turn.results_of.push(task.clone());
            }
        }
        let results_of = turn.results_of.clone();
        let names: Vec<&str> = results_of.iter().map(|id| self.agent_name(id)).collect();
        let label = match names.as_slice() {
            [] => "background job returned".into(),
            [name] => format!("worker {name} returned"),
            [first @ .., last] => format!("workers {} and {last} returned", first.join(", ")),
        };
        let turn = self.turns.last_mut().expect("found above");
        turn.prompt.clone_from(&label);
        if self.returned.is_some() {
            self.returned = Some(label);
        }
    }

    /// Who sent `prompt`. A wake-up names a known task id of the session in markup the studio
    /// knows: `<agent-message from="…">` or `<task-id>…</task-id>`. A known id in other markup is
    /// drift, and one in plain text is Daniel's.
    pub(crate) fn sender(&self, prompt: &str) -> Sender {
        let known = self.agents.iter().map(|a| &a.agent.id).chain(&self.tasks);
        let mut unrecognised = None;
        for id in known {
            match claude::names(prompt, id) {
                claude::Names::WakeUp => return Sender::WakeUp(id.clone()),
                claude::Names::Unrecognised => {
                    unrecognised.get_or_insert_with(|| id.clone());
                }
                claude::Names::No => {}
            }
        }
        unrecognised.map_or(Sender::Daniel, Sender::Unrecognised)
    }

    /// Whether a card's Allow covers `agent`'s call of `tool` in `cwd`: its pass lets the call through.
    pub(crate) fn passes(&self, tool: &event::Tool, cwd: &str, agent: Option<&str>) -> bool {
        self.blocked_commands.iter().any(|c| {
            matches!(
                c.status,
                BlockedStatus::Allowed | BlockedStatus::AllowedNotRun | BlockedStatus::Running
            ) && c.retried_by(tool, cwd, agent)
        })
    }

    /// The home that `event` gives subagent `id`, if it is not homed yet (danielrispler/plotkeeper#206): a subagent in
    /// its session's worktree, whose call touches another one, makes the first such worktree its home. An
    /// isolated subagent, and one already homed, have none to take.
    pub(crate) fn new_home(&self, id: &str, event: &Event, roots: &Roots) -> Option<String> {
        let session_root = roots.of(&self.cwd);
        let agent = self.subagent(id).filter(|a| a.folder.is_some());
        let in_session = match agent {
            Some(a) => a.owner == self.agent.id,
            None => paths::same(&roots.of(&event.cwd), &session_root),
        };
        let mut listed = event.studio_touched_roots.iter().flatten();
        let other = listed.find(|r| !r.is_empty() && !paths::same(r, &session_root));
        other.filter(|_| in_session).cloned()
    }

    /// Turn `turn`'s checks against `list`. A call that recorded no worktree is in the session's
    /// folder's, or its worker's own.
    fn checks_of(&self, turn: usize, list: &[String], roots: &Roots) -> Vec<checks::Check> {
        let home = |agent: Option<&str>| match agent.and_then(|id| self.subagent(id)) {
            Some(worker) if !worker.root.is_empty() => worker.root.clone(),
            _ => roots.of(&self.cwd),
        };
        checks::of_turn(&self.ledger, turn, list, &home)
    }

    /// Turn `turn`'s checks and the ones its feed lists, read again from the ledger.
    pub(crate) fn recheck(
        &mut self,
        turn: usize,
        list: &[String],
        roots: &Roots,
        durations: &checks::Durations,
    ) {
        let found = self.checks_of(turn, list, roots);
        let typical = |command: &str| durations.typical(list, command);
        self.turns[turn].listed = checks::listed(&found, &typical);
        self.turns[turn].checks = found;
    }

    /// Whether subagent `id` gets cards of its own: a worker in a worktree of its own.
    pub(crate) fn has_cards(&self, id: &str) -> bool {
        self.subagent(id)
            .is_some_and(|a| a.kind == Kind::Worker && a.owner == id)
    }

    /// Whether worktree `root` is a running worker's with cards of its own, which the session's
    /// cards leave out (danielrispler/Falinks#434, decision 10).
    pub(crate) fn workers_own(&self, root: &str) -> bool {
        let running = self.agents.iter().filter(|a| a.ended_at.is_none());
        running
            .filter(|a| paths::same(&a.root, root))
            .any(|a| self.has_cards(&a.agent.id))
    }

    /// The worktrees its turn touched, but those of running workers with cards.
    pub(crate) fn closing(&self) -> Vec<String> {
        let touched = self.touched.iter().filter(|root| !self.workers_own(root));
        touched.cloned().collect()
    }

    /// Its subagents in its own worktree that ran since its last card and its turn's end: the
    /// between-turn card's tags (danielrispler/Falinks#434, decisions 16 and 17).
    pub(crate) fn between_turns(&self, at: u64) -> Vec<String> {
        let after = self.agent.since.at.max(self.stopped_at);
        let own = self.agents.iter().filter(|a| a.owner == self.agent.id);
        let ran = own.filter(|a| a.agent.last_event_at > after || a.ended_at == Some(at));
        ran.map(|a| a.agent.id.clone()).collect()
    }

    /// The agent record of owner key `key`: subagent `key`'s, or else the session's own.
    pub(crate) fn record(&self, key: &str) -> &Agent {
        self.subagent(key).map_or(&self.agent, |a| &a.agent)
    }

    pub(crate) fn record_mut(&mut self, key: &str) -> &mut Agent {
        match self.agents.iter_mut().find(|a| a.agent.id == key) {
            Some(a) => &mut a.agent,
            None => &mut self.agent,
        }
    }

    /// Whether `path` lies where the page places a file of the session's (`relPath` in `ui/timeline-model.ts`), as a call
    /// in folder `cwd` names it: in the call's repository, its main checkout with the worktrees under it, or in the
    /// session's project or folder. The call's own folder counts too: it may be spelled through a symlink, which the
    /// repository, git's spelling, is not.
    pub(crate) fn places(&self, path: &str, cwd: &str, roots: &Roots) -> bool {
        let repository = roots.of(cwd);
        let homes = [project_of(&repository), cwd, &self.project, &self.cwd];
        let inside = |home: &&str| paths::inside(path, home).is_some_and(|rest| !rest.is_empty());
        // Only a call that names no folder leaves its path relative.
        !paths::absolute(path) || homes.iter().any(|home| !home.is_empty() && inside(home))
    }

    /// Puts an agent on file `path`, which its call or command of turn `turn` read, or `edited`, at `at`: subagent `id`,
    /// or with none the session's own. An id that is no subagent's is an internal fork's, whose files are not its
    /// session's. Of a turn already past, a read says nothing now, and a change, which is not this turn's, gives way to
    /// all this turn touched, however late it lands.
    pub(crate) fn touch(
        &mut self,
        id: Option<&str>,
        turn: Option<usize>,
        (path, edited): (String, bool),
        at: u64,
    ) {
        let now = id.is_some() || turn == self.current_turn();
        let started = self.turns.last().map_or(0, |turn| turn.started_at);
        let agent = match id {
            Some(id) => (self.agents.iter_mut().map(|a| &mut a.agent)).find(|a| a.id == id),
            None => Some(&mut self.agent),
        };
        let Some(agent) = agent else { return };
        let since = agent.last_touch.as_ref().is_some_and(|t| t.at >= started);
        if now || edited && !since {
            let changed = edited && now;
            agent.touch(Touch { path, changed, at });
        }
    }

    /// The card on `owner`'s change since its last card, as `Since` says, which starts the next one
    /// at `at`: `change`, or else its workers' cards.
    pub(crate) fn card(&mut self, owner: &str, change: Option<Change>, at: u64) -> CardRequest {
        // A worker's cards belong to its task, and a session's to Daniel's latest prompt.
        let worker = owner != self.agent.id;
        let prompt = if worker {
            self.subagent(owner).map(|a| a.agent.started_at)
        } else {
            let daniels = self.prompts.iter().rfind(|p| p.sender.is_daniels());
            daniels.map(|p| p.at)
        };
        let record = self.record_mut(owner);
        let since = std::mem::take(&mut record.since);
        record.since.at = at;
        CardRequest {
            session_id: self.agent.id.clone(),
            id: card_id(owner, at),
            base: change.map_or_default(|c| c.base),
            change: None,
            prompt,
            agent: worker.then(|| owner.into()),
            changed_by: since.by,
            workers: since.cards,
            check: None,
            asks: self.needs_you(),
        }
    }

    /// The summary request for the turn that just ended with `reply`, its card id `id`.
    pub(crate) fn summary_request(
        &self,
        id: String,
        reply: &str,
        card: Option<String>,
        wanted: bool,
    ) -> SummaryRequest {
        // shortcut: the transcript may lag the `Stop` by one poll, so the final reply
        // is taken from the `Stop`; read the transcript first if earlier texts go missing.
        let mut turn = self.transcript.clone();
        if !reply.is_empty() && turn.responses.last().map(String::as_str) != Some(reply) {
            turn.responses.push(reply.into());
        }
        turn.ended = true;
        let daniels = self.prompts.iter().rfind(|p| p.sender.is_daniels());
        let woken = self.turns.last().is_some_and(|t| t.wake_up);
        // A session with no recorded turn is still in its first: every answer is that one's.
        let started = self.turns.last().map_or(0, |t| t.started_at);
        SummaryRequest {
            handback: turn.handback.take().filter(|_| woken),
            session_id: self.agent.id.clone(),
            id,
            prompt: daniels.map(|p| p.text.clone()).unwrap_or_default(),
            answers: answered(self.decisions.iter().filter(|d| d.at >= started)),
            intentions: turn.intentions(),
            responses: turn.responses,
            card,
            facts: Facts::default(),
            wanted,
        }
    }

    /// Whether it works in the terminal that `event` comes from, by Herdr's id of it, which alone tells two of one app apart;
    /// where either has none, in its process. One that ended does only by its process, as another may run in its terminal now.
    pub(crate) fn works_at(&self, event: &Event) -> bool {
        let id = |t: &Option<crate::Terminal>| t.as_ref().and_then(|t| t.herdr.clone());
        let terminals = id(&self.terminal).zip(id(&event.studio_terminal));
        let terminal = terminals.map(|(own, its)| own == its);
        let process = self.pid.is_some() && self.pid == event.studio_pid;
        terminal != Some(false) && (process || terminal == Some(true) && !self.ended)
    }

    /// Whether it is in a turn: prompted, and neither stopped nor ended since.
    pub(crate) fn in_turn(&self) -> bool {
        !self.turn_ended && !self.ended
    }

    /// The turn before the latest whose prompt id `event` of the session's own agent carries (#1601): the hooks are async,
    /// so its line can land once the next turn runs. An agent that repeats ids (`Capabilities::repeats_prompt_ids`) starts
    /// a turn with an earlier one's, so its prompt is never such a line.
    pub(crate) fn past_turn(&self, event: &Event) -> Option<usize> {
        let id = event
            .prompt_id
            .as_ref()
            .filter(|_| event.agent_id.is_none());
        let id = id.filter(|id| self.turn.as_ref() != Some(id))?;
        if event.prompt().is_some() && event.capabilities.repeats_prompt_ids {
            return None;
        }
        self.turns
            .iter()
            .rposition(|t| t.prompt_id.as_ref() == Some(id))
    }

    /// Leaves the running turn as it is when `event` is an earlier turn's (`past_turn`): what would end it goes, and so
    /// do what asks Daniel, as an ended turn waits on nobody, and its start trees, as the hook took such a line for a turn
    /// of its own. A permission notice stays: it names no agent, so it may be of a worker that still runs.
    pub(crate) fn spare_running_turn(&self, event: &mut Event) {
        if self.past_turn(event).is_some() {
            event.happened.retain(|h| {
                !matches!(
                    h,
                    Happened::TurnEnd
                        | Happened::IdlePrompt
                        | Happened::Interrupted
                        | Happened::PermissionAsked { .. }
                        | Happened::CallNotice { .. }
                        | Happened::ElicitationAsked
                        | Happened::QuestionAsked(_)
                )
            });
            event.studio_turn_start.clear();
        }
    }

    /// Whether `event` starts a turn by its prompt id (danielrispler/Falinks#434, decision 3): an event of the session's
    /// own agent with a prompt id no turn had, or a prompt with the last turn's id once that turn ended. A
    /// start, an end or a notice never starts one: in the day log they carry ids no turn ran under.
    /// An event with no prompt id starts none; a prompt then opens a wait by the old rule (decision 6).
    pub(crate) fn starts_turn(&self, event: &Event) -> bool {
        let Some(id) = &event.prompt_id else {
            return false;
        };
        event.agent_id.is_none()
            && !event.outside_turns()
            && self.past_turn(event).is_none()
            && (self.turn.as_ref() != Some(id) || event.prompt().is_some() && !self.in_turn())
    }

    /// Whether `event` opens a turn: it starts one by its prompt id, or it is a prompt outside one, but
    /// not an earlier turn's.
    pub(crate) fn opens_turn(&self, event: &Event) -> bool {
        self.starts_turn(event)
            || event.prompt().is_some() && !self.in_turn() && self.past_turn(event).is_none()
    }

    /// Puts it back in a turn, with no stopped line.
    pub(crate) fn reopen_turn(&mut self) {
        self.turn_ended = false;
        self.stopped = None;
        self.transcript.limit_wait = false;
    }

    /// Whether `event` ends its turn, keyed by a prompt id, without a `Stop` (danielrispler/Falinks#434, decision 5): the
    /// next turn starts, Claude Code says the agent waits for input, or the shell's line says Daniel
    /// interrupted this turn. Esc fires no `Stop`.
    pub(crate) fn ends_turn_early(&self, event: &Event) -> bool {
        let interrupted = event.has(|h| matches!(h, Happened::Interrupted))
            && event.prompt_id.is_some()
            && event.prompt_id == self.turn;
        let idle = event.agent_id.is_none()
            && (event.has(|h| matches!(h, Happened::IdlePrompt)) || interrupted);
        let keyed = self.turn.is_some();
        keyed && self.in_turn() && !event.turn_ends() && (idle || self.starts_turn(event))
    }

    /// Takes `prompt` as a prompt of its turn; `opens` when it opened the turn. The turn's first
    /// prompt names it in the feed.
    pub(crate) fn take_prompt(&mut self, prompt: Prompt, opens: bool) {
        self.woken = !prompt.sender.is_daniels() && (self.woken || opens);
        if let Some(turn) = self.current_turn() {
            self.name_turn(turn, &prompt);
        }
        self.prompts.push(prompt);
    }

    /// Names turn `turn` by `prompt`, unless it has a prompt.
    fn name_turn(&mut self, turn: usize, prompt: &Prompt) {
        let line = match &prompt.sender {
            // From the wake-up's own task: a queued one's turn starts after the row's `returned` may be cleared.
            Sender::WakeUp(task_id) => format!("worker {} returned", self.agent_name(task_id)),
            _ => prompt_line(&prompt.text),
        };
        if let Some(turn) = self.turns.get_mut(turn).filter(|t| t.prompt.is_empty()) {
            turn.prompt = line;
            turn.wake_up = matches!(prompt.sender, Sender::WakeUp(_));
        }
    }

    /// The turn of a prompt whose line under earlier turn `past`'s id landed late (#1601): that turn when it has no
    /// prompt, else the next one, as the prompt was queued in it (danielrispler/Falinks#434, decision 4).
    pub(crate) fn late_prompt_turn(&self, past: usize) -> usize {
        past + usize::from(!self.turns[past].prompt.is_empty())
    }

    /// Takes `prompt` as one of turn `turn`, though a later prompt or turn came first.
    pub(crate) fn take_late_prompt(&mut self, turn: usize, prompt: Prompt) {
        self.name_turn(turn, &prompt);
        // Its place is before the later turns' prompts: the last one is the latest.
        let later = self.prompts.iter().position(|p| p.turn > Some(turn));
        self.prompts
            .insert(later.unwrap_or(self.prompts.len()), prompt);
    }

    /// The turn a call of `agent` is in: the latest, or for a subagent's call the one that spawned it.
    pub(crate) fn ledger_turn(&self, agent: Option<&str>) -> Option<usize> {
        let spawned = agent.and_then(|a| self.subagent(a)?.turn);
        spawned.or_else(|| self.current_turn())
    }

    /// The turn whose call `event` starts or ends: the earlier one whose prompt id it carries, else the one `ledger_turn`
    /// names, or the one before it for a line of a turn already past (`Happened::Late`).
    // shortcut: a late line with no prompt id is taken as the turn before's, though a hook delayed past two starts
    // sends one of an older turn; that turn then loses the file to the next one's.
    pub(crate) fn call_turn(&self, event: &Event) -> Option<usize> {
        if let Some(turn) = self.past_turn(event) {
            return Some(turn);
        }
        let turn = self.ledger_turn(event.agent_id.as_deref());
        let late = event.agent_id.is_none() && event.has(|h| matches!(h, Happened::Late));
        turn.map(|turn| if late { turn.saturating_sub(1) } else { turn })
    }

    /// The index of its latest turn, which a check, subagent or question that starts now is in.
    pub(crate) fn current_turn(&self) -> Option<usize> {
        self.turns.len().checked_sub(1)
    }

    /// Ends its turn at `at`, with the change since the turn's base: a card on it, else on its
    /// workers' cards since its last card, or only its brief when a wake-up opened the turn.
    pub(crate) fn end_turn(&mut self, change: Option<Change>, at: u64) -> Option<Output> {
        // A blocked command outlasts the turn it stopped: it waits on Daniel until his next prompt (#572). So do a question
        // with no call to wait on (#1435) and a round through the turn a wake-up opened, which Daniel has not answered
        // (spec #998). A subagent's block stays through `unblock`.
        let kept = |w: &Block| match w.cause {
            Cause::Round => self.woken,
            Cause::Denied | Cause::Question => w.agent.is_none(),
            _ => false,
        };
        let kept: Vec<Block> = self.blocks.iter().filter(|w| kept(w)).cloned().collect();
        self.unblock();
        self.blocks.extend(kept);
        self.close_spans(at);
        if let Some(turn) = self.turns.last_mut().filter(|t| t.ended_at.is_none()) {
            turn.ended_at = Some(at);
        }
        self.turn_ended = true;
        self.stopped_at = at;
        let workers = !self.agent.since.cards.is_empty();
        let id = self.agent.id.clone();
        let output = match change {
            Some(change) => Some(Output::Card(self.card(&id, Some(change), at))),
            None if workers && self.woken => Some(Output::Brief(self.card(&id, None, at))),
            None if workers => Some(Output::Card(self.card(&id, None, at))),
            None => None,
        };
        self.agent.since.by.clear();
        output
    }

    /// Keeps the trees the hook recorded at its latest turn's first touch of each worktree.
    pub(crate) fn keep_start_trees(&mut self, starts: &BTreeMap<String, String>) {
        let Some(turn) = self.turns.last_mut() else {
            return;
        };
        for (root, tree) in starts {
            turn.trees
                .entry(root.clone())
                .or_insert_with(|| (tree.clone(), None));
        }
    }

    /// Keeps the trees the hook recorded at its latest turn's end, for the worktrees it has a start
    /// tree of.
    pub(crate) fn keep_end_trees(&mut self, ends: &BTreeMap<String, String>) {
        let Some(turn) = self.turns.last_mut() else {
            return;
        };
        for (root, tree) in ends {
            if let Some(trees) = turn.trees.get_mut(root) {
                trees.1 = Some(tree.clone());
            }
        }
        turn.ask_again_if_last(!ends.is_empty());
    }

    /// [`Session::keep_end_trees`] for a latest turn that has no end tree yet.
    pub(crate) fn fill_end_trees(&mut self, ends: &BTreeMap<String, String>) {
        let ended = |t: &Turn| t.trees.values().any(|(_, end)| end.is_some());
        if !self.turns.last().is_some_and(ended) {
            self.keep_end_trees(ends);
        }
    }

    /// Keeps the trees the hook recorded on worker `event` in the turn that spawned the worker, as
    /// its calls are (`ledger_turn`), even once that turn ended (danielrispler/plotkeeper#142): a start
    /// at its first touch of a worktree, and an end at its stop, which comes after the turn's own.
    pub(crate) fn keep_worker_trees(&mut self, event: &Event) {
        let Some(turn) = self
            .ledger_turn(event.agent_id.as_deref())
            .and_then(|t| self.turns.get_mut(t))
        else {
            return;
        };
        for (root, tree) in &event.studio_turn_start {
            turn.trees
                .entry(root.clone())
                .or_insert_with(|| (tree.clone(), None));
        }
        // One recorded before the turn's own end, though its line landed after, is not the turn's last.
        let past = turn
            .ended_at
            .is_some_and(|end| event.studio_received_ms < end);
        for (root, tree) in &event.studio_turn_end {
            if let Some(trees) = turn.trees.get_mut(root)
                && !(past && trees.1.is_some())
            {
                trees.1 = Some(tree.clone());
            }
        }
        let landed = !event.studio_turn_start.is_empty() || !event.studio_turn_end.is_empty();
        turn.ask_again_if_last(landed);
    }

    /// The worktree of each running subagent, with the turn that spawned it: its trees there go on
    /// changing after that turn ends (danielrispler/plotkeeper#142).
    pub(crate) fn open_roots(&self) -> BTreeSet<(usize, String)> {
        let running = self.agents.iter().filter(|a| a.ended_at.is_none());
        running
            .filter_map(|a| Some((a.turn?, a.root.clone())))
            .collect()
    }

    /// The span of time its turn `turn`'s trees run in, from its start to its end, or its workers'
    /// last end, as a worker edits on after its turn (danielrispler/plotkeeper#142).
    pub(crate) fn trees_window(&self, turn: usize) -> (u64, u64) {
        let (since, end) = self
            .turns
            .get(turn)
            .map_or((0, None), |t| (t.started_at, t.ended_at));
        let spawned = self.agents.iter().filter(|a| a.turn == Some(turn));
        let ends: Option<Vec<u64>> = spawned.map(|a| a.ended_at).collect();
        // A turn with no end that nothing runs in any more stops at the next turn's start, or at the
        // session's last event once it ended.
        let stale = self
            .turns
            .get(turn + 1)
            .map(|t| t.started_at)
            .or(self.ended.then_some(self.agent.last_event_at));
        // Until now while it or a worker it spawned runs.
        let until = match (end, ends, stale) {
            (Some(end), Some(ends), _) => ends.into_iter().fold(end, u64::max),
            (None, Some(ends), Some(stale)) => ends.into_iter().fold(stale, u64::max),
            _ => u64::MAX,
        };
        (since, until)
    }

    /// Ends its turn's span and its step's at `at`, when they run.
    pub(crate) fn close_spans(&mut self, at: u64) {
        let spans = [&mut self.turn_span, &mut self.agent.step_span];
        for span in spans.into_iter().flatten().filter(|s| s.end.is_none()) {
            span.end = Some(at);
        }
    }

    /// Whether Daniel deleted it, and it has not started again nor been unhidden.
    pub fn is_deleted(&self) -> bool {
        self.deleted
    }

    /// Whether its agent has gone.
    pub fn has_ended(&self) -> bool {
        self.ended
    }

    pub fn needs_you(&self) -> bool {
        !self.blocks.is_empty()
    }

    /// Daniel's first prompt that the agent reads after the turn that ended at `after`: one a turn that started after it
    /// took, or else one queued for the next turn, which starts after every ended turn (spec #998). A prompt queued
    /// during a turn is read when the turn that takes it starts, not when it was typed. A prompt whose text `skip` says
    /// is not one he is looking for (a follow-up that asks for more, #1054) is passed over.
    pub fn daniels_prompt_after(&self, after: u64, skip: impl Fn(&str) -> bool) -> Option<&Prompt> {
        let read_at = |p: &Prompt| {
            let turn = p.turn.and_then(|t| self.turns.get(t));
            p.at.max(turn.map_or(0, |t| t.started_at))
        };
        let his = |p: &&Prompt| p.sender.is_daniels() && !skip(&p.text);
        let taken = (self.prompts.iter()).find(|p| his(p) && read_at(p) > after);
        taken.or_else(|| self.queued.iter().find(his))
    }

    /// Where the call an ask written at `asked_ms` names stands, matched as `Block::asks` matches it (#892). A block
    /// on the same call that closed before the ask is an earlier call's, so the ask's own block is not seen yet.
    pub fn ask_state(&self, call: AskedCallRef<'_>, asked_ms: u64) -> AskState {
        let open = self.blocks.iter().rev().find(|w| w.asks(call));
        if let Some(block) = open {
            return if block.stopped {
                AskState::StoppedWaiting
            } else {
                AskState::Open
            };
        }
        let mut closed = self.closed.iter().rev();
        match closed.find(|c| c.at >= asked_ms && c.call.as_ref().same(call)) {
            Some(closed) => AskState::Closed(closed.source),
            None => AskState::Unseen,
        }
    }

    /// Records the blocks on a call in `before` that are gone now as closed at `at`, on the card when a decision
    /// in `decided` is the card's for it, else in the terminal; and which open ones stopped waiting.
    pub(crate) fn note_closed(&mut self, before: &[Block], decided: usize, at: u64) {
        let gone = before
            .iter()
            .filter(|old| old.cause == Cause::Call && !self.blocks.iter().any(|w| w.same(old)));
        let calls: Vec<AskedCall> = gone.map(Block::call).collect();
        for call in calls {
            let decisions = self.decisions.get(decided..).unwrap_or_default();
            let card = decisions
                .iter()
                .any(|d| d.source == Source::Card && call.as_ref().same(d.asked()));
            let source = if card { Source::Card } else { Source::Terminal };
            self.closed.push(Closed { call, source, at });
        }
        let over = self.closed.len().saturating_sub(CLOSED_KEPT);
        self.closed.drain(..over);
        let stopped = self.blocks.iter().filter(|w| w.stopped);
        self.stopped_waiting = stopped.map(Block::call).collect();
    }

    /// Its workers that failed: they ended with a status other than `completed`, such as `killed`.
    pub(crate) fn failed_workers(&self) -> Vec<String> {
        self.agents
            .iter()
            .filter(|a| a.kind == Kind::Worker && a.failed())
            .map(|a| a.agent.id.clone())
            .collect()
    }

    /// Adds a block by `agent` on the running calls it holds (danielrispler/Falinks#434, decisions 25 and 26), so that
    /// their `PostToolUse` clears it. A named block takes its agent's latest such call. A notice or a
    /// request for input with no agent names none: it takes every such call of the agents still
    /// running. With none, its call's `PreToolUse` may still land (the hooks are async); otherwise
    /// it lasts until its turn ends.
    pub(crate) fn block(
        &mut self,
        cause: Cause,
        on: WaitingOn,
        tool: String,
        input: Value,
        agent: Option<String>,
        at: u64,
    ) {
        let named = agent.is_some() || cause == Cause::Call;
        let mut block = Block {
            cause,
            on,
            tool,
            input,
            agent,
            named,
            calls: Vec::new(),
            at,
            noticed: false,
            denied: None,
            stopped: false,
        };
        let mut calls = self
            .running
            .iter()
            .filter(|c| block.takes(c, self.capabilities.agent));
        let calls: Vec<&Call> = if named {
            calls.next_back().into_iter().collect()
        } else {
            calls.collect()
        };
        let calls = calls
            .into_iter()
            .filter_map(|c| Some((c.id.clone()?, c.agent.clone())));
        block.calls = calls.collect();
        self.blocks.push(block);
    }

    /// Adds a notice by `agent` on one running call alone, so that only its end clears it: call `id`,
    /// or with none the latest started. With no such call, the next call to start takes it (the
    /// hooks are async); otherwise it lasts until its turn ends.
    pub(crate) fn notice_on(
        &mut self,
        id: Option<&str>,
        on: WaitingOn,
        agent: Option<String>,
        at: u64,
    ) {
        let mut block = Block {
            cause: Cause::Notice,
            on,
            tool: String::new(),
            input: Value::Null,
            named: agent.is_some(),
            agent,
            calls: Vec::new(),
            at,
            noticed: false,
            denied: None,
            stopped: false,
        };
        let mut calls = self
            .running
            .iter()
            .filter(|c| block.takes(c, self.capabilities.agent));
        let call = match id {
            Some(id) => calls.find(|c| c.id.as_deref() == Some(id)),
            None => calls.next_back(),
        };
        let call = call.and_then(|c| Some((c.id.clone()?, c.agent.clone())));
        block.calls = call.into_iter().collect();
        self.blocks.push(block);
    }

    /// Opens the block of the round its `StudioRound` line at `at` names (spec #967), in place of an older round's: only
    /// while turn `turn` (`RoundRequest::id`) is its latest and has ended, so a line that lands after Daniel's next prompt
    /// opens none, and while no prompt of his waits queued for the next turn, which answers it (spec #998). Returns whether
    /// it opened one.
    pub(crate) fn ask_round(&mut self, turn: &str, at: u64) -> bool {
        let ended = self.turns.last().and_then(|t| t.ended_at);
        let answered = self.queued.iter().any(|p| p.sender.is_daniels());
        if self.ended || !self.turn_ended || ended != Some(card_time(turn)) || answered {
            return false;
        }
        self.blocks.retain(|b| b.cause != Cause::Round);
        self.blocks.push(Block {
            cause: Cause::Round,
            on: WaitingOn::Other,
            tool: String::new(),
            input: Value::Null,
            agent: None,
            named: false,
            calls: Vec::new(),
            at,
            noticed: false,
            denied: None,
            stopped: false,
        });
        true
    }

    /// Its state from its blocks and its turn, and what follows from it: unseen, whether its estimate waits on Daniel,
    /// and who asks.
    pub(crate) fn settle_state(&mut self) {
        self.state = if self.ended {
            State::Ended
        } else if self.needs_you() {
            State::NeedsYou
        } else if self.turn_ended && !self.transcript.limit_wait {
            State::YourTurn
        } else {
            State::Running
        };
        self.update_unseen();
        self.work.estimate.depends_on_you = self.state == State::NeedsYou;
        self.asker = self.blocks.first().map(|block| Asker {
            agent: block.asker(),
            since: block.at,
            on: block.on.clone(),
        });
    }

    /// Takes the calls that `gone` names off every block; a block whose last call went clears.
    pub(crate) fn resolve(&mut self, gone: impl Fn(&(String, Option<String>)) -> bool) {
        self.blocks.retain_mut(|w| {
            let had = !w.calls.is_empty();
            w.calls.retain(|c| !gone(c));
            !had || !w.calls.is_empty()
        });
    }

    /// Clears the blocks of the session's own agent and those that name no agent (danielrispler/Falinks#328, module 3,
    /// "Needs you": Daniel's `UserPromptSubmit`, not a wake-up; a turn's end; `SessionEnd`). The
    /// turn's calls end with it, so a call that never reported back takes no later block. Subagents run
    /// past their session's turn, so their own blocks stay.
    pub(crate) fn unblock(&mut self) {
        self.blocks.retain(|w| w.named && w.agent.is_some());
        self.running.retain(|c| c.agent.is_some());
    }
}

/// What blocks a session on Daniel, so that it needs you (danielrispler/Falinks#434, decisions 24 to 26): what asks,
/// and the calls it holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Block {
    pub(crate) cause: Cause,
    pub(crate) on: WaitingOn,
    /// The tool it asks for, when its cause is a call.
    pub(crate) tool: String,
    pub(crate) input: Value,
    /// The agent that asks: a subagent, or `None` for the session's own agent or a notice that names
    /// none.
    pub(crate) agent: Option<String>,
    /// Whether the event named its agent. A notice with no agent may be any running agent's.
    named: bool,
    /// The calls it holds, by `tool_use_id`, each with its agent; it clears when the last
    /// resolves.
    pub(crate) calls: Vec<(String, Option<String>)>,
    pub(crate) at: u64,
    /// A permission notice already echoed it, so the next notice is another agent's.
    pub(crate) noticed: bool,
    /// For a blocked command, the denied call, which Daniel's choice names.
    #[serde(default)]
    pub(crate) denied: Option<String>,
    /// The answer hook stopped waiting for the card on it (#892).
    #[serde(default)]
    pub(crate) stopped: bool,
}

/// What a block waits on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Cause {
    /// A tool call that asks, or a permission request for one.
    Call,
    /// A permission notice or a notice on one call (#862).
    Notice,
    /// An external server's request for input.
    Elicitation,
    /// A blocked command, which waits on Daniel until its agent moves on (#572).
    Denied,
    /// Questions in the reply: a turn's reply whose questions plotkeeper extracted as a round (spec #967, "Needs you
    /// for an extracted round"). It waits until Daniel's next prompt, or a newer round replaces it.
    Round,
    /// A question whose call returned at once, Codex's (#1435): it waits through its turn's end, until its answer,
    /// Daniel's next prompt, an interrupt or the session's end.
    Question,
}

impl Block {
    /// Whether it waits on tool call `call`: a permission request on the call it names, of its own
    /// agent; an MCP server's request for input on an MCP tool; a permission notice on any call
    /// but an open spawn, which asks for no permission while its subagent runs.
    pub(crate) fn takes(&self, call: &Call, harness: &str) -> bool {
        let tool = match self.cause {
            Cause::Elicitation => call.kind == ToolKind::External,
            Cause::Notice => call.kind != ToolKind::Spawn,
            Cause::Call => {
                // Codex adds description and sandbox_permissions only to the request (#1430).
                let input_matches = match (harness, self.input["command"].as_str()) {
                    // A patch of a secret-named file is logged as the files it names and how much of it was left out.
                    (crate::codex::CODEX, Some(command)) => {
                        call.input["command"].as_str() == Some(command)
                            && call.input["studio_not_kept"] == self.input["studio_not_kept"]
                    }
                    _ => self.input == call.input,
                };
                self.tool == call.tool && input_matches
            }
            // The denied call never ran, and a round asks in a reply, so no call is theirs.
            Cause::Denied | Cause::Round | Cause::Question => false,
        };
        tool && (!self.named || self.agent == call.agent)
    }

    /// The call it asks for, as an ask names it.
    pub(crate) fn call(&self) -> AskedCall {
        AskedCall {
            tool: self.tool.clone(),
            input: self.input.clone(),
            agent: self.agent.clone(),
        }
    }

    /// Whether it is a block on the call an ask names (`AskedCallRef::same`).
    pub(crate) fn asks(&self, call: AskedCallRef<'_>) -> bool {
        let own = AskedCallRef {
            tool: &self.tool,
            input: &self.input,
            agent: self.agent.as_deref(),
        };
        self.cause == Cause::Call && own.same(call)
    }

    /// Whether it is the same block as `other`, which an event may since have changed.
    fn same(&self, other: &Block) -> bool {
        (self.cause, &self.tool, &self.input, &self.agent, self.at)
            == (
                other.cause,
                &other.tool,
                &other.input,
                &other.agent,
                other.at,
            )
    }

    /// Who it names: its agent, or with no agent named, the agent of its one call. `None` is the
    /// session's own agent, or no name when several agents may ask.
    pub(crate) fn asker(&self) -> Option<String> {
        match &self.calls[..] {
            _ if self.named => self.agent.clone(),
            [(_, agent)] => agent.clone(),
            _ => None,
        }
    }
}

/// A session's state (danielrispler/Falinks#369, decision 4). Each has a named clearer: an event, or the tick for idle.
/// The order is the session list's: needs you first, then the groups the list collapses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Waiting on Daniel (danielrispler/Falinks#328, module 3, "Needs you"), until the step that asks resolves, a prompt
    /// of Daniel's, `Stop` or `SessionEnd`.
    NeedsYou,
    /// In a turn, from a prompt until `Stop` or `SessionEnd`; or its turn ended at the usage limit, and the agent goes on alone
    /// once that resets (`Transcript::limit_wait`, #1672).
    #[default]
    Running,
    /// The turn ended, or the session started and has had no prompt yet, until a prompt.
    YourTurn,
    /// At your turn with no events for `IDLE_AFTER_MS`, until any event.
    Idle,
    /// From `SessionEnd` until the session starts again under its id.
    Ended,
}

/// 2 hours, a starting guess (danielrispler/Falinks#369, decision 4).
pub(crate) const IDLE_AFTER_MS: u64 = 2 * 60 * 60 * 1000;

/// 24 hours with no events ends a session that has no pid to watch (#854).
pub(crate) const STALE_AFTER_MS: u64 = 24 * 60 * 60 * 1000;

/// A tool call the agent made, as the "now" line names it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub tool: String,
    /// What it works on (`step_detail`): a command's `description`, else its first line; for a patch its files (`patch::named`).
    pub detail: Option<String>,
    /// A command's full text, one click away in the session view (danielrispler/Falinks#461, decision 12).
    #[serde(default)]
    pub command: Option<String>,
}

impl Step {
    pub(crate) fn new(tool: &Tool, cwd: &str) -> Step {
        Step {
            tool: tool.name.clone(),
            detail: patch::named(tool, cwd).or_else(|| step_detail(&tool.input, cwd)),
            command: tool.input["command"].as_str().map(Into::into),
        }
    }
}

/// The id of `owner`'s card written at `at`, a worker's or else a session's (`CardRequest::id`).
pub(crate) fn card_id(owner: &str, at: u64) -> String {
    format!("{owner}@{at}")
}

/// When the hook received the event card `id` was written at (`card_id`); 0 for an id of another form.
pub(crate) fn card_time(id: &str) -> u64 {
    let at = id.rsplit_once('@').and_then(|(_, at)| at.parse().ok());
    at.unwrap_or_default()
}

/// The first `n` characters of an id.
pub(crate) fn short(id: &str, n: usize) -> &str {
    id.get(..n).unwrap_or(id)
}

/// A prompt's text with every tag a paste or Herdr wraps it in removed, wherever it sits: `<pasted_content id="N">`
/// and `</pasted_content id="N">` (#824), `<hc from=…>` and `</hc>` (spec #967). The Goal is written from it.
pub fn prompt_text(text: &str) -> String {
    untagged(text).0
}

/// `text` with its paste and Herdr tags removed, and whether it held a paste.
fn untagged(text: &str) -> (String, bool) {
    let mut kept = String::with_capacity(text.len());
    let mut pasted = false;
    let mut rest = text;
    while let Some(at) = rest.find("<") {
        kept.push_str(&rest[..at]);
        let tag = &rest[at..];
        if let Some(len) = pasted_tag_len(tag) {
            pasted = true;
            rest = &tag[len..];
        } else if let Some(len) = hc_tag_len(tag) {
            rest = &tag[len..];
        } else {
            kept.push('<');
            rest = &tag[1..];
        }
    }
    kept.push_str(rest);
    (kept, pasted)
}

/// A prompt's line in the feed: its first non-empty line once its paste and Herdr tags are removed (`prompt_text`),
/// and `Pasted text` for a prompt whose paste holds no text.
fn prompt_line(text: &str) -> String {
    let (kept, pasted) = untagged(text);
    match kept.lines().map(str::trim).find(|l| !l.is_empty()) {
        Some(line) => line.into(),
        None if pasted => "Pasted text".into(),
        None => String::new(),
    }
}

/// The length of the Herdr tag `text` starts with, `<hc from=…>` or `</hc>`, if it starts with one.
fn hc_tag_len(text: &str) -> Option<usize> {
    if text.starts_with("</hc>") {
        return Some("</hc>".len());
    }
    let rest = text.strip_prefix("<hc from=")?;
    let end = rest.find(['>', '<', '\n'])?;
    (rest.as_bytes()[end] == b'>').then(|| text.len() - rest.len() + end + 1)
}

/// The length of the pasted-content tag `text` starts with, opening or closing, if it starts with one.
fn pasted_tag_len(text: &str) -> Option<usize> {
    let after = (text.strip_prefix("<pasted_content id=\""))
        .or_else(|| text.strip_prefix("</pasted_content id=\""))?;
    let digits = after.bytes().take_while(u8::is_ascii_digit).count();
    let close = after[digits..].strip_prefix("\">")?;
    (digits > 0).then(|| text.len() - close.len())
}

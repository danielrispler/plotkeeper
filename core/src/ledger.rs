//! The step ledger (danielrispler/plotkeeper#110): one row for every tool call of an agent session,
//! its workers' calls included. A row keeps what the rail needs to rank and count a turn's work, and
//! where in the event log its two events are (`Bytes`): a day file and the offset in it. It keeps no output and no hunk
//! text: those are read on demand, by one seek and one read of the event's length (`Row::details`), so a read costs the
//! same on a large log as on a small one.

use crate::event::{Event, Tool, ToolKind};
use crate::paths;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

/// Where one event's line is in the event log: its day file, by name in the log's folder, its byte offset from the
/// file's start, and its byte length without the line's newline.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bytes {
    pub file: String,
    pub offset: u64,
    pub len: u64,
}

/// A place in the event log: a day file, by name in the log's folder, and a byte offset in it (spec #1072,
/// "Positions"). A day file never changes once the next day's exists, so a position stays good until its day is deleted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub file: String,
    pub offset: u64,
}

/// How a call ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Succeeded,
    /// It failed; `exit_code` is a command's, when its error names one.
    Failed {
        exit_code: Option<i32>,
    },
    /// Daniel rejected it.
    Rejected,
    /// A command that ended, with no exit code known, so it may have failed (#1670).
    CodeUnknown,
}

/// The file a call that ran in folder `cwd` names as `path`: an edit's when its input names it under no key of its own, as a
/// Codex `apply_patch` does in its patch (#426), and an agent's last touch.
pub(crate) fn file_in(cwd: &str, path: &str) -> String {
    if paths::absolute(path) || cwd.is_empty() {
        return paths::read(path, paths::drive(cwd)).into_owned();
    }
    let separator = if cwd.ends_with('/') { "" } else { "/" };
    let joined = format!("{cwd}{separator}{path}");
    paths::read(&joined, false).into_owned()
}

/// One tool call of a session.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// The call's id (`tool_use_id`), unique among the rows of its agent.
    pub call: String,
    pub tool: String,
    /// What its adapter takes the call for (#723).
    pub kind: ToolKind,
    /// The file it works on, as its input names it.
    pub file: Option<String>,
    /// The other files a patch names (#1784). A state saved before the field has none, so `FORMAT` stays.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub more_files: Vec<String>,
    pub command: Option<String>,
    /// Interpret Git Bash drive mounts in the command using this line's own cwd.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub(crate) windows_line: bool,
    pub pattern: Option<String>,
    /// The turn it is in (`Session::turns`): for a subagent's call, the turn that spawned it.
    pub turn: Option<usize>,
    /// The agent's id of the prompt the call ran under.
    pub prompt_id: Option<String>,
    /// The subagent that made it, `None` for the session's own agent.
    pub agent: Option<String>,
    /// When its start was received, in Unix milliseconds; `None` while only its result has landed.
    pub started_at: Option<u64>,
    /// How long it took: what the agent reports, else from its start to its result.
    pub duration_ms: Option<u64>,
    /// Whether the command that failed ran: one Daniel denied or that was interrupted did not.
    pub ran: bool,
    /// Whether its result is a command's start in the background, which has no result yet.
    pub background: bool,
    /// The background task a command started, and how its notification says it ended.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub task: Option<String>,
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub reported: Option<String>,
    /// When that notification was received.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    reported_at: Option<u64>,
    /// `None` until its result lands.
    pub outcome: Option<Outcome>,
    /// The worktree roots the call touched (danielrispler/plotkeeper#207).
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub roots: Vec<String>,
    /// The log lines it came from: its start, and its result.
    pub start: Option<Bytes>,
    pub end: Option<Bytes>,
    /// When its result was received.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    ended_at: Option<u64>,
    /// What the agent reported as its duration.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    took: Option<u64>,
}

/// The two events of a call, as the hook logged them: the start's line and the result's line, parsed.
/// Everything the hook wrote is there: a command's input, a response's output, an error's text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub start: Option<Value>,
    pub end: Option<Value>,
}

impl Row {
    /// Adds the worktree roots `roots` a call's event touched: a call that removes a worktree lists
    /// it at its start and no longer at its end.
    fn take_roots(&mut self, roots: Vec<String>) {
        for root in roots {
            if !self.roots.iter().any(|r| paths::same(r, &root)) {
                self.roots.push(root);
            }
        }
    }

    /// Reads the two events of this call from the event log's folder `log`: one seek and one read of each line's length
    /// in its day file. An event whose day was deleted, or that names no file, reads as none.
    pub fn details(&self, log: &Path) -> io::Result<Details> {
        let read = |at: &Option<Bytes>| -> io::Result<Option<Value>> {
            let Some(at) = at.as_ref().filter(|at| !at.file.is_empty()) else {
                return Ok(None);
            };
            let mut file = match File::open(log.join(&at.file)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                file => file?,
            };
            file.seek(SeekFrom::Start(at.offset))?;
            let mut line = Vec::new();
            file.take(at.len).read_to_end(&mut line)?;
            Ok(serde_json::from_slice(&line).ok())
        };
        Ok(Details {
            start: read(&self.start)?,
            end: read(&self.end)?,
        })
    }

    /// When it happened: its start, else its result, as the hooks are async.
    pub fn at(&self) -> Option<u64> {
        self.started_at.or(self.ended_at)
    }

    /// When it started: its start, else its result's time less how long it took, as the hooks are async.
    pub(crate) fn began(&self) -> Option<u64> {
        let end = self.ended_at.zip(self.duration_ms);
        self.started_at
            .or(end.map(|(end, took)| end.saturating_sub(took)))
    }

    /// When it ended: its result's time, or for a command in the background its notification's;
    /// `None` while it runs.
    pub(crate) fn finished(&self) -> Option<u64> {
        if self.background {
            self.reported_at
        } else {
            self.ended_at
        }
    }

    /// The files it works on: every one a patch names (#1784).
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.file.iter().chain(&self.more_files).map(String::as_str)
    }

    /// Whether the call changes the file its input names.
    pub(crate) fn edits(&self) -> bool {
        self.kind == ToolKind::Edit
    }

    /// Whether it ended in failure.
    pub fn failed(&self) -> bool {
        matches!(self.outcome, Some(Outcome::Failed { .. }))
    }
}

/// A session's rows, in the order their first event came.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<Row>", into = "Vec<Row>")]
pub struct Ledger {
    rows: Vec<Row>,
    /// The row of each call, by its agent and its id. Agy numbers a call by its step in the
    /// conversation, so two agents' ids can be the same.
    index: HashMap<(Option<String>, String), usize>,
}

impl std::fmt::Debug for Ledger {
    /// Its rows: the index is made from them.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_list().entries(&self.rows).finish()
    }
}

/// A ledger is saved as its rows (`Studio::save`); the index of its calls is made again from them.
impl From<Vec<Row>> for Ledger {
    fn from(rows: Vec<Row>) -> Self {
        let mut index = HashMap::new();
        for (i, row) in rows.iter().enumerate().filter(|(_, r)| !r.call.is_empty()) {
            index.insert((row.agent.clone(), row.call.clone()), i);
        }
        Ledger { rows, index }
    }
}

impl From<Ledger> for Vec<Row> {
    fn from(ledger: Ledger) -> Self {
        ledger.rows
    }
}

impl Ledger {
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The rows of turn `turn`, its workers' included.
    pub fn turn(&self, turn: usize) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(move |r| r.turn == Some(turn))
    }

    /// The rows of calls whose input names file `path`.
    pub fn file<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a Row> {
        self.rows
            .iter()
            .filter(move |r| r.files().any(|f| paths::same(f, path)))
    }

    /// The row of call `call` of `agent`.
    pub fn row(&self, agent: Option<&str>, call: &str) -> Option<&Row> {
        let key = (agent.map(Into::into), call.into());
        self.index.get(&key).map(|&i| &self.rows[i])
    }

    /// The row of the call `event` starts or ends, made when it is the call's first event: a result
    /// can land before its start, as the hooks are async.
    fn of(&mut self, event: &Event, tool: &Tool, turn: Option<usize>) -> &mut Row {
        let call = event.call_id();
        let key = (event.agent_id.clone(), call.to_string());
        // A call with no id cannot be matched to another event, so each event of it is a row.
        let found = Some(call)
            .filter(|c| !c.is_empty())
            .and_then(|_| self.index.get(&key));
        let index = match found {
            Some(&index) => index,
            None => {
                let input = &tool.input;
                let text = |key: &str| input[key].as_str().map(String::from);
                let mut edited = tool.paths.iter().map(|path| file_in(&event.cwd, path));
                // A patch's input can name its first file alone, as the hook leaves it (#1737).
                let one = tool.paths.len() < 2;
                self.rows.push(Row {
                    call: call.into(),
                    tool: tool.name.clone(),
                    kind: tool.kind.clone(),
                    file: ["file_path", "notebook_path", "path"]
                        .iter()
                        .find_map(|k| input[k].as_str().filter(|_| one))
                        .map(|p| paths::read(p, paths::drive(&event.cwd)).into_owned())
                        .or_else(|| edited.next()),
                    more_files: if one { Vec::new() } else { edited.collect() },
                    command: tool.command.clone(),
                    windows_line: paths::drive(&event.cwd),
                    pattern: text("pattern"),
                    turn,
                    prompt_id: event.prompt_id.clone(),
                    agent: event.agent_id.clone(),
                    ..Row::default()
                });
                let index = self.rows.len() - 1;
                if !call.is_empty() {
                    self.index.insert(key, index);
                }
                index
            }
        };
        &mut self.rows[index]
    }

    /// Takes the start of `tool`'s call, which `turn` holds.
    pub(crate) fn start(
        &mut self,
        event: &Event,
        tool: &Tool,
        turn: Option<usize>,
        roots: Vec<String>,
    ) -> Option<usize> {
        let at = event.studio_received_ms;
        let row = self.of(event, tool, turn);
        row.started_at = Some(at);
        row.take_roots(roots);
        row.start = Some(event.line.clone());
        row.settle();
        row.turn
    }

    /// Takes a notification's report, received at `at`, that background task `task` ended as `status`;
    /// the row of its call, when a row has the task and no report ended it before.
    pub(crate) fn report(&mut self, task: &str, status: &str, at: u64) -> Option<&Row> {
        let row = self
            .rows
            .iter_mut()
            .find(|r| r.task.as_deref() == Some(task))
            .filter(|r| r.reported.is_none())?;
        row.reported = Some(status.into());
        row.reported_at = Some(at);
        Some(row)
    }

    /// Every call of subagent `agent` is of turn `turn`.
    pub(crate) fn move_to(&mut self, agent: &str, turn: Option<usize>) {
        let rows = self.rows.iter_mut();
        rows.filter(|r| r.agent.as_deref() == Some(agent))
            .for_each(|r| r.turn = turn);
    }

    /// The call `call` of `agent` was blocked, so it never ran: it has no result to wait for.
    pub(crate) fn block(&mut self, agent: Option<&str>, call: &str) {
        let key = (agent.map(Into::into), call.to_string());
        if let Some(&i) = self.index.get(&key)
            && self.rows[i].outcome.is_none()
        {
            self.rows[i].outcome = Some(Outcome::Rejected);
        }
    }

    /// Takes the result of `tool`'s call.
    pub(crate) fn end(
        &mut self,
        event: &Event,
        tool: &Tool,
        turn: Option<usize>,
        failed: bool,
        roots: Vec<String>,
    ) -> Option<usize> {
        let at = event.studio_received_ms;
        let outcome = match failed {
            false if event.code_unknown() => Outcome::CodeUnknown,
            false => Outcome::Succeeded,
            true if event.rejected() => Outcome::Rejected,
            true => Outcome::Failed {
                exit_code: event.exit_code(),
            },
        };
        let took = event.took();
        let (ran, task) = (event.ran(), event.background_task().map(String::from));
        let row = self.of(event, tool, turn);
        row.ended_at = Some(at);
        row.take_roots(roots);
        row.took = took;
        row.outcome = Some(outcome);
        row.ran = ran;
        row.background = task.is_some();
        row.task = task;
        row.end = Some(event.line.clone());
        row.settle();
        row.turn
    }
}

impl Row {
    /// Its duration, from what the agent reported, else from its start to its result.
    fn settle(&mut self) {
        let span = self.ended_at.zip(self.started_at);
        self.duration_ms = self
            .took
            .or_else(|| span.map(|(end, start)| end.saturating_sub(start)));
    }
}

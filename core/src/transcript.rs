//! The transcript reader (danielrispler/Falinks#461, decision 12): a tolerant reader of a session's transcript at the
//! hook's `transcript_path`, for what the session is doing and why. It reads the lines of its own
//! agent and skips line types it does not know. A line that does not parse, or a user or assistant
//! line without `message.content`, makes the transcript unavailable: the session view falls back to
//! step text only. The Claude Code version notice (danielrispler/Falinks#373) is the early warning of a format change.
//!
//! With `codex_session.rs`, it is the one place the core reads a file, and it opens only a `.jsonl` path, so a payload that
//! names a credential file is never read (`AGENTS.md`, "Hard rules").

use crate::event::TranscriptFormat;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs::File,
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// What the transcript says of the session's latest turn, which the session view shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Transcript {
    /// The intention: the last line of the agent's latest text while the turn runs, its first line
    /// once the turn ended, so a plugin's footer is never the intention. The rail shows it only
    /// while the session runs or needs Daniel.
    pub intention: Option<String>,
    /// The steps (tool calls) the agent made since that text.
    pub steps_ago: usize,
    /// The agent's full texts in the turn, oldest first.
    pub responses: Vec<String>,
    /// The report of the latest subagent hand-back since the turn's prompt, cleared at the turn's end: the body of its
    /// `<agent-message>` (spec #1134, "Reading hand-backs"). Agent text, never Daniel's prompt; the responses do not hold it. Neither
    /// sent nor saved.
    #[serde(skip)]
    pub handback: Option<String>,
    /// Why the transcript cannot be read, `None` while it can.
    pub unavailable: Option<String>,
    /// How full the context is, from the agent's latest message (danielrispler/Falinks#461, decision 19); kept across
    /// turns.
    pub context: Option<Context>,
    /// The git branch of the session's folder, from its latest line; kept across turns.
    pub branch: Option<String>,
    /// The model the session runs at, from the agent's latest message (danielrispler/Falinks#517, decision 8); kept
    /// across turns.
    pub model: Option<String>,
    /// The session's effort, from its latest line that carries one (danielrispler/Falinks#517, decision 8); kept across
    /// turns.
    pub effort: Option<String>,
    /// Whether Claude Code waits for its usage limit to reset and then goes on alone (#1672), by its own notice in the
    /// transcript. `false` in a state saved before the field, so `FORMAT` stays.
    #[serde(default)]
    pub limit_wait: bool,
    /// When a hook event last ended such a wait, in Unix milliseconds. A start reads the transcript after every hook line, so
    /// a notice from before it says nothing any more.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub limit_wait_over: u64,
    /// Whether the read that just ran saw Daniel cancel the wait, which no hook event says (`Studio::follow_transcripts`).
    #[serde(skip)]
    pub limit_cancelled: bool,
    /// Whether the session's turn has ended, which the core sets from its hooks; kept across turns.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    pub ended: bool,
}

/// How full the context is: the input tokens of the agent's latest message (danielrispler/Falinks#461, decision 19).
/// Its window, and with it a share, came from a status line snapshot no session saves since the terminal went;
/// that reading is in `archive/core/` (#416).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Context {
    pub tokens: u64,
}

/// The input tokens of an API call's `usage`: fresh, cache-written and cache-read.
fn input_tokens(usage: &Value) -> u64 {
    [
        "input_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ]
    .iter()
    .map(|k| usage[k].as_u64().unwrap_or(0))
    .sum()
}

impl Transcript {
    /// Takes in a line of agy's `transcript_full.jsonl`: the agent's texts (`PLANNER_RESPONSE`) and
    /// its tool calls, which the session view reads as the intention and the steps since. Any other
    /// record is skipped; the adapter counts the ones it does not know.
    pub(crate) fn read_agy(&mut self, line: &str) -> Result<(), String> {
        self.take_agy(line).map(drop)
    }

    /// [`Transcript::read_agy`], returning whether the line started a turn.
    fn take_agy(&mut self, line: &str) -> Result<bool, String> {
        let line: Value =
            serde_json::from_str(line).map_err(|e| format!("a line does not parse: {e}"))?;
        match line["type"].as_str() {
            Some("USER_INPUT") => {
                self.new_turn();
                return Ok(true);
            }
            Some("PLANNER_RESPONSE") => {
                if let Some(model) = line["model"].as_str() {
                    self.model = Some(model.into());
                }
                // agy's token fields are undocumented (spec #853's Q8): the latest response's input and
                // cache-read tokens are the context size, as Claude Code's measure is.
                if let Some(input) = line["input_tokens"].as_u64() {
                    self.context = Some(Context {
                        tokens: input + line["cache_read_tokens"].as_u64().unwrap_or(0),
                    });
                }
                let text = line["content"].as_str().unwrap_or_default().trim();
                if !text.is_empty() {
                    self.intention = line_of(text, self.ended).map(Into::into);
                    self.steps_ago = 0;
                    self.responses.push(text.into());
                }
                self.steps_ago += line["tool_calls"].as_array().map_or(0, Vec::len);
            }
            _ => {}
        }
        Ok(false)
    }

    /// Takes in transcript line `line`, or says why it cannot.
    pub fn read(&mut self, line: &str) -> Result<(), String> {
        self.take(line).map(drop)
    }

    /// [`Transcript::read`], returning whether the line started a turn.
    fn take(&mut self, line: &str) -> Result<bool, String> {
        let line: Value =
            serde_json::from_str(line).map_err(|e| format!("a line does not parse: {e}"))?;
        let kind = line["type"].as_str().unwrap_or_default();
        if kind == "system"
            && let Some(notice) = line["content"].as_str().and_then(limit_notice)
        {
            let at = line["timestamp"].as_str().and_then(unix_ms);
            let old = at.is_some_and(|at| at <= self.limit_wait_over);
            self.limit_wait = notice == LimitNotice::Reached && !old;
            self.limit_cancelled = notice == LimitNotice::Cancelled;
        }
        // A subagent's hand-back is a meta line, which starts no turn here: its report is kept apart from the responses.
        if kind == "user"
            && line["isMeta"] == true
            && line["isSidechain"] != true
            && let Some(report) = line["message"]["content"].as_str().and_then(handback_of)
        {
            self.handback = Some(report.into());
        }
        // A helper's lines are its own; meta lines (a skill's text, a command's caveat) are no prompt.
        if !matches!(kind, "user" | "assistant")
            || line["isSidechain"] == true
            || line["isMeta"] == true
        {
            return Ok(false);
        }
        if let Some(branch) = line["gitBranch"].as_str().filter(|b| !b.is_empty()) {
            self.branch = Some(branch.into());
        }
        if let Some(effort) = line["effort"].as_str() {
            self.effort = Some(effort.into());
        }
        // An API error's line is `<synthetic>`, no model the session runs at.
        if let Some(model) = line["message"]["model"]
            .as_str()
            .filter(|m| *m != "<synthetic>")
        {
            self.model = Some(model.into());
        }
        let usage = &line["message"]["usage"];
        if kind == "assistant" && usage.is_object() {
            self.context = Some(Context {
                tokens: input_tokens(usage),
            });
        }
        let content = &line["message"]["content"];
        let blocks = match content {
            Value::String(_) if kind == "user" => {
                self.new_turn();
                return Ok(true);
            }
            Value::Array(blocks) => blocks,
            _ => return Err(format!("a {kind} line has no message.content")),
        };
        let mut opened = false;
        for block in blocks {
            match (kind, block["type"].as_str()) {
                ("user", Some("text")) if line["isCompactSummary"] != true => {
                    self.new_turn();
                    opened = true;
                }
                ("assistant", Some("tool_use")) => self.steps_ago += 1,
                ("assistant", Some("text")) => {
                    let text = block["text"].as_str().unwrap_or_default().trim();
                    if text.is_empty() {
                        continue;
                    }
                    self.intention = line_of(text, self.ended).map(Into::into);
                    self.steps_ago = 0;
                    self.responses.push(text.into());
                }
                _ => {}
            }
        }
        Ok(opened)
    }

    /// The turn's intentions, one per response, oldest first: each its last line, but the final
    /// response's first line once the turn ended.
    pub fn intentions(&self) -> Vec<String> {
        let last = self.responses.len().saturating_sub(1);
        let lines = self.responses.iter().enumerate();
        lines
            .filter_map(|(i, text)| line_of(text, self.ended && i == last))
            .map(Into::into)
            .collect()
    }

    /// Notes whether the session's turn has `ended`, which picks the latest response's line. The
    /// summary never replaces it (danielrispler/plotkeeper#116).
    pub(crate) fn end(&mut self, ended: bool) {
        self.ended = ended;
        if let Some(text) = self.responses.last() {
            self.intention = line_of(text, ended).map(Into::into);
        }
    }

    /// A hook event at `at` ended the wait for the usage limit.
    pub(crate) fn end_limit_wait(&mut self, at: u64) {
        self.limit_wait = false;
        self.limit_wait_over = at;
    }

    fn new_turn(&mut self) {
        *self = Transcript {
            context: self.context.take(),
            branch: self.branch.take(),
            model: self.model.take(),
            effort: self.effort.take(),
            ended: self.ended,
            limit_wait_over: self.limit_wait_over,
            ..Transcript::default()
        };
    }
}

/// One turn of a transcript file as the reader cuts it (spec #1134, "The CLI"): when its first line was written, and what the agent
/// wrote in it. A subagent's hand-back starts one too, as Claude Code wakes the session with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cut {
    /// In Unix milliseconds; `None` when its first line has no time.
    pub at: Option<u64>,
    /// The agent's texts, oldest first.
    pub responses: Vec<String>,
    /// The report of the hand-back that started it.
    pub handback: Option<String>,
}

/// The turns of the transcript at `path` in `format`, oldest first, read whole by the reader that follows a session, or why it
/// cannot be read. Only a `.jsonl` path is opened, and a last line with no newline yet waits, as when it is followed. A line
/// from before `since` is passed over, as when it is followed.
pub fn cuts(path: &Path, format: TranscriptFormat, since: u64) -> Result<Vec<Cut>, String> {
    if path.extension().is_none_or(|e| e != "jsonl") {
        return Err("the transcript path is not a .jsonl file".into());
    }
    let mut reader = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let (mut transcript, mut cuts, mut line) =
        (Transcript::default(), Vec::<Cut>::new(), Vec::new());
    while reader
        .read_until(b'\n', &mut line)
        .map_err(|e| e.to_string())?
        > 0
        && line.ends_with(b"\n")
    {
        let text = String::from_utf8_lossy(&line);
        if older(&text, since) {
            line.clear();
            continue;
        }
        let opened = match format {
            TranscriptFormat::Claude => transcript.take(&text)?,
            TranscriptFormat::Agy => transcript.take_agy(&text)?,
            TranscriptFormat::Unread => false,
        };
        let handback = transcript.handback.take();
        if opened || handback.is_some() {
            let line: Value = serde_json::from_str(&text).unwrap_or_default();
            let at = line["timestamp"].as_str().or(line["created_at"].as_str());
            cuts.push(Cut {
                at: at.and_then(unix_ms),
                responses: Vec::new(),
                handback,
            });
        }
        // Texts before the first prompt belong to no turn.
        let responses = transcript.responses.drain(..);
        if let Some(cut) = cuts.last_mut() {
            cut.responses.extend(responses);
        }
        line.clear();
    }
    Ok(cuts)
}

/// How long before its hook a turn's first transcript line may be written. Claude Code writes a prompt's line, and a subagent
/// hand-back's, 5 to 51 ms before the hook that starts the turn is received (about 900 real ones, December 2026); a busy machine
/// runs the hook later.
pub const WRITTEN_BEFORE: u64 = 2_000;

/// Whether transcript line `line` is from before `since`, in Unix milliseconds: such a line is passed over, as plotkeeper did
/// not know the session then (`Session::reads_since`, #1537). Each line is judged by its own time, as lines are not in time
/// order. A message with no time counts as old; a `system` notice with none is no message, and is read. A line that does not
/// parse is the reader's to report.
fn older(line: &str, since: u64) -> bool {
    /// Claude Code writes `timestamp`, agy `created_at`.
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Stamp {
        r#type: Value,
        timestamp: Value,
        created_at: Value,
    }
    let Ok(stamp) = serde_json::from_str::<Stamp>(line) else {
        return false;
    };
    match stamp.timestamp.as_str().or(stamp.created_at.as_str()) {
        Some(time) => unix_ms(time).is_none_or(|at| at < since),
        None => stamp.r#type != "system",
    }
}

/// The Unix milliseconds of a UTC time as the transcripts write it, `2026-11-04T09:00:01.000Z`; `None` for any other text.
pub(crate) fn unix_ms(time: &str) -> Option<u64> {
    let time = time
        .strip_suffix('Z')
        .or_else(|| time.strip_suffix("+00:00"))?;
    let (date, clock) = time.split_once('T')?;
    let mut date = date.split('-').map(str::parse::<i64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let (clock, fraction) = clock.split_once('.').unwrap_or((clock, ""));
    let mut clock = clock.split(':').map(str::parse::<i64>);
    let (hour, minute, second) = (
        clock.next()?.ok()?,
        clock.next()?.ok()?,
        clock.next()?.ok()?,
    );
    let millis: i64 = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
    // Days since 1970-01-01 of a civil date (Howard Hinnant's `days_from_civil`).
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    u64::try_from(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + millis).ok()
}

/// The report inside a hand-back's `<agent-message from="…">`, trimmed; `None` when `text` holds no such element.
fn handback_of(text: &str) -> Option<&str> {
    let (_, opened) = text.split_once("<agent-message from=")?;
    let (_, body) = opened.split_once('>')?;
    let body = body.split_once("</agent-message>").map_or(body, |(b, _)| b);
    Some(body.trim())
}

/// What Claude Code's own notice in the transcript says of its usage limit.
#[derive(Clone, Copy, PartialEq)]
enum LimitNotice {
    /// It waits for the limit to reset, and then goes on alone.
    Reached,
    /// The limit reset; its own prompt follows within a moment.
    Reset,
    /// Daniel cancelled the wait.
    Cancelled,
}

/// The limit notice `text` is, `None` for any other. Its words are 2.1.326's to 2.1.358's: "Usage limit reached · continuing
/// automatically at 10:10pm", later "· set to continue automatically at 12:01pm".
fn limit_notice(text: &str) -> Option<LimitNotice> {
    if text.starts_with("Usage limit reached") && text.contains("automatically at ") {
        Some(LimitNotice::Reached)
    } else if text.starts_with("Usage limit reset") {
        Some(LimitNotice::Reset)
    } else if text.starts_with("Automatic continue cancelled") {
        Some(LimitNotice::Cancelled)
    } else {
        None
    }
}

/// The first or else the last non-empty line of `text`, trimmed.
fn line_of(text: &str, first: bool) -> Option<&str> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    if first {
        lines.next()
    } else {
        lines.next_back()
    }
}

/// Where a session's transcript is, and how far it was read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct TranscriptFile {
    pub(crate) path: String,
    /// The format of its records, which differ between agents.
    pub(crate) format: TranscriptFormat,
    read_to: u64,
}

impl TranscriptFile {
    /// Reads the complete lines added to the transcript since the last read into `transcript`, passing over those from
    /// before `since` (`older`). Returns `transcript.unavailable`'s new reason when it changed to one, for one stderr line.
    pub(crate) fn follow(&mut self, transcript: &mut Transcript, since: u64) -> Option<String> {
        let before = transcript.unavailable.clone();
        // A corrupted transcript stays so; a gone file may come back.
        if before.as_deref().is_some_and(|why| why != GONE) {
            return None;
        }
        match self.read(transcript, since) {
            Ok(()) => transcript.unavailable = None,
            Err(why) => {
                *transcript = Transcript::default();
                transcript.unavailable = Some(why);
                // From the start again, once a gone file comes back.
                self.read_to = 0;
            }
        }
        (transcript.unavailable != before)
            .then(|| transcript.unavailable.clone())
            .flatten()
    }

    fn read(&mut self, transcript: &mut Transcript, since: u64) -> Result<(), String> {
        if self.format == TranscriptFormat::Unread {
            return Ok(());
        }
        let path = Path::new(&self.path);
        if path.extension().is_none_or(|e| e != "jsonl") {
            return Err("the transcript path is not a .jsonl file".into());
        }
        #[allow(
            clippy::map_err_ignore,
            reason = "the read before compares its error with `GONE`, so a file that does not open reads as gone"
        )]
        let mut file = File::open(path).map_err(|_| GONE.to_string())?;
        file.seek(SeekFrom::Start(self.read_to))
            .map_err(|e| e.to_string())?;
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        // A line counts once it ends in a newline, so one Claude Code is still writing waits.
        while reader
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?
            > 0
            && line.ends_with(b"\n")
        {
            self.read_to += line.len() as u64;
            let text = String::from_utf8_lossy(&line);
            match self.format {
                _ if older(&text, since) => {}
                TranscriptFormat::Agy => transcript.read_agy(&text)?,
                TranscriptFormat::Claude => transcript.read(&text)?,
                TranscriptFormat::Unread => {}
            }
            line.clear();
        }
        Ok(())
    }
}

const GONE: &str = "the transcript file is gone";

/// How many characters of a tool result a log entry keeps; the rest is marked as cut.
const RESULT_CAP: usize = 4000;

/// One entry of a subagent's log (danielrispler/plotkeeper#54).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogEntry {
    /// The task the subagent was given.
    Prompt { text: String },
    /// A text block of the subagent's own.
    Reply { text: String },
    /// A tool call: its id, the tool, and the one-line detail the rail's step line shows.
    Call {
        id: String,
        tool: String,
        detail: Option<String>,
    },
    /// The result of call `id`, capped at `RESULT_CAP` characters with `cut` set beyond that.
    Result {
        id: String,
        text: String,
        failed: bool,
        cut: bool,
    },
}

/// The entries of a subagent's log after an offset, and the offset they were read to.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SubagentLog {
    pub entries: Vec<LogEntry>,
    /// The byte offset after the last complete line read: pass it back to read on.
    pub offset: u64,
}

/// Where a subagent's log is and how to read it (`Studio::subagent_log_file`): a plain value copied out of
/// the studio, so the file is read with no lock on it held.
#[derive(Clone, Debug, PartialEq)]
pub struct SubagentLogFile {
    pub(crate) path: PathBuf,
    pub(crate) agent: String,
    pub(crate) format: TranscriptFormat,
    pub(crate) from: u64,
    pub(crate) cwd: String,
    /// Its lines from before this are passed over (`older`).
    pub(crate) since: u64,
}

impl SubagentLogFile {
    /// Reads the complete lines of the log from its byte offset that belong to its subagent (a Claude
    /// line by its `agentId`, never `sessionId`; every line of an agy subagent's own transcript), or
    /// `None` when the file is missing or is no `.jsonl`. A line that does not parse is skipped, and so is one from
    /// before `since` (`older`). Its `cwd` shortens the paths of the calls' details.
    pub fn read(&self) -> Option<SubagentLog> {
        let (path, from, cwd) = (&self.path, self.from, &self.cwd);
        if path.extension().is_none_or(|e| e != "jsonl") {
            return None;
        }
        let mut file = File::open(path).ok()?;
        file.seek(SeekFrom::Start(from)).ok()?;
        let mut reader = BufReader::new(file);
        let (mut entries, mut offset, mut line) = (Vec::new(), from, Vec::new());
        while reader.read_until(b'\n', &mut line).ok()? > 0 && line.ends_with(b"\n") {
            offset += line.len() as u64;
            let text = String::from_utf8_lossy(&line);
            if !older(&text, self.since)
                && let Ok(value) = serde_json::from_str::<Value>(&text)
            {
                match self.format {
                    TranscriptFormat::Claude => {
                        if value["agentId"] == self.agent {
                            log_entries(&value, cwd, &mut entries);
                        }
                    }
                    TranscriptFormat::Agy => agy_log_entries(&value, cwd, &mut entries),
                    TranscriptFormat::Unread => {}
                }
            }
            line.clear();
        }
        Some(SubagentLog { entries, offset })
    }
}

/// The entries of agy transcript record `record`. A message the subagent was sent is a prompt, the
/// model's text a reply and its tool calls calls; any other record of the model's is the result of
/// the call at its step, as call `k` of the response at step `n` runs as step `n + 1 + k`.
fn agy_log_entries(record: &Value, cwd: &str, entries: &mut Vec<LogEntry>) {
    let content = record["content"].as_str().unwrap_or_default();
    let Some(step) = record["step_index"].as_u64() else {
        return;
    };
    match (record["type"].as_str(), record["source"].as_str()) {
        (Some("USER_INPUT"), _) => entries.push(LogEntry::Prompt {
            text: content.trim().into(),
        }),
        (Some("SYSTEM_MESSAGE"), _) => entries.push(LogEntry::Prompt {
            text: agy_message(content).into(),
        }),
        (Some("PLANNER_RESPONSE"), _) => {
            if !content.trim().is_empty() {
                entries.push(LogEntry::Reply {
                    text: content.trim().into(),
                });
            }
            let calls = record["tool_calls"].as_array().into_iter().flatten();
            for (k, call) in (step + 1..).zip(calls) {
                let name = call["name"].as_str().unwrap_or_default();
                let tool = crate::agy::tool_of(name, &call["args"]);
                entries.push(LogEntry::Call {
                    id: k.to_string(),
                    tool: name.into(),
                    detail: crate::output::step_detail(&tool.input, cwd),
                });
            }
        }
        (Some(_), Some("MODEL")) => {
            // Each result opens with its call's times, which the log does not show.
            let text: Vec<&str> = content
                .lines()
                .skip_while(|l| l.starts_with("Created At:") || l.starts_with("Completed At:"))
                .collect();
            let failed = record["status"] == "ERROR";
            entries.push(result(&step.to_string(), text.join("\n").trim(), failed));
        }
        _ => {}
    }
}

/// The text of an agy `SYSTEM_MESSAGE`, which wraps a message as `[Message] … content=<text>` in a
/// `<SYSTEM_MESSAGE>` element; any other message as it is.
fn agy_message(content: &str) -> &str {
    let Some((_, text)) = content.split_once(" content=") else {
        return content.trim();
    };
    let text = text.trim_end();
    text.strip_suffix("</SYSTEM_MESSAGE>")
        .unwrap_or(text)
        .trim()
}

/// The result of call `id`, capped at `RESULT_CAP` characters.
fn result(id: &str, full: &str, failed: bool) -> LogEntry {
    LogEntry::Result {
        id: id.into(),
        text: full.chars().take(RESULT_CAP).collect(),
        failed,
        cut: full.chars().count() > RESULT_CAP,
    }
}

fn log_entries(line: &Value, cwd: &str, entries: &mut Vec<LogEntry>) {
    let kind = line["type"].as_str().unwrap_or_default();
    if !matches!(kind, "user" | "assistant") || line["isMeta"] == true {
        return;
    }
    let content = &line["message"]["content"];
    if let Value::String(text) = content {
        if kind == "user" {
            entries.push(LogEntry::Prompt { text: text.clone() });
        }
        return;
    }
    for block in content.as_array().into_iter().flatten() {
        let text = || {
            block["text"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        match (kind, block["type"].as_str()) {
            ("user", Some("text")) => entries.push(LogEntry::Prompt { text: text() }),
            ("assistant", Some("text")) if !text().is_empty() => {
                entries.push(LogEntry::Reply { text: text() });
            }
            ("assistant", Some("tool_use")) => entries.push(LogEntry::Call {
                id: block["id"].as_str().unwrap_or_default().into(),
                tool: block["name"].as_str().unwrap_or_default().into(),
                detail: crate::output::step_detail(&block["input"], cwd),
            }),
            ("user", Some("tool_result")) => {
                let full = match &block["content"] {
                    Value::String(text) => text.clone(),
                    Value::Array(parts) => parts
                        .iter()
                        .filter_map(|p| p["text"].as_str())
                        .collect::<Vec<_>>()
                        .join("\n"),
                    _ => String::new(),
                };
                entries.push(result(
                    block["tool_use_id"].as_str().unwrap_or_default(),
                    &full,
                    block["is_error"] == true,
                ));
            }
            _ => {}
        }
    }
}

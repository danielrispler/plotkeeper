//! The reader of Codex's session files (#1783; spec #1778): that a turn ended, how, and on what error, which Codex writes in
//! its session file (a rollout) and no hook sends when a turn dies on an error or ends with no `Stop`. It keeps Codex's version
//! and a count of the lines it did not know too. It keeps no other part of a line, and logs none.
//!
//! It opens a file for reading only, and only the one the hook named for a session plotkeeper tracks: a regular `.jsonl` file
//! that lies in Codex's sessions folder with every link followed. It lists no folder. A file that is gone, refused or cut
//! short says nothing, and what the hooks said stands.
//!
//! Each line is `{"timestamp":…,"type":…,"payload":{…}}`, as `codex-rs/protocol/src/protocol.rs` in openai/codex writes it (read
//! December 2026). A file can hold older versions' lines, so their names count as known.

use crate::{
    INTERRUPTED, Session, State, Studio, TURN_ENDED, event::failure_reason,
    session::STALE_AFTER_MS, transcript::unix_ms,
};
use serde::Deserialize;
use serde_json::{Value, json, value::RawValue};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// How long an end with no error waits for its turn's own hook line, in milliseconds: the hooks are async, and one runs for 5 s
/// at most. An end whose turn no prompt started yet waits as long.
const GRACE: u64 = 10_000;

/// The records that are not read, by `type`.
const OTHER_RECORDS: [&str; 11] = [
    "compacted",
    "dynamic_tools_updated",
    "inter_agent_communication",
    "inter_agent_communication_metadata",
    "realtime_item",
    "response_item",
    "retained_context",
    "security_risk_score",
    "token_usage_record",
    "turn_context",
    "world_state",
];

/// The events that are not read, by their payload's `type`.
const OTHER_EVENTS: [&str; 32] = [
    "agent_message",
    "agent_reasoning",
    "agent_reasoning_raw_content",
    "collab_agent_interaction_end",
    "collab_agent_spawn_end",
    "collab_close_end",
    "collab_resume_end",
    "collab_waiting_end",
    "context_compacted",
    "dynamic_tool_call_request",
    "dynamic_tool_call_response",
    "entered_review_mode",
    "error",
    "exec_command_end",
    "exited_review_mode",
    "guardian_assessment",
    "image_generation_end",
    "item_completed",
    "mcp_tool_call_end",
    "patch_apply_end",
    "raw_response_completed",
    "sub_agent_activity",
    "task_started",
    "thread_goal_updated",
    "thread_rolled_back",
    "thread_settings_applied",
    "token_count",
    "turn_started",
    "undo_completed",
    "user_message",
    "view_image_tool_call",
    "web_search_end",
];

/// How far a session's file was read, and what it said.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SessionFile {
    read_to: u64,
    /// Its length at the last read: a file that is no longer has nothing new, though its last line may be half written.
    len: u64,
    version: Option<String>,
    unknown: u64,
    /// Whether the version and the unknown lines went out (`Studio::session_files_said`).
    told: (bool, bool),
    /// The ends not yet taken (`Session::take_ends`).
    ends: Vec<End>,
}

/// What a session's file says of the agent that writes it.
#[derive(Clone, Debug, PartialEq)]
pub struct FileSaid {
    /// Its `Capabilities::agent`.
    pub agent: &'static str,
    /// `None` when the line that has it is older than plotkeeper's first event of the session.
    pub version: Option<String>,
    /// How many of its lines were of no known shape by now.
    pub unknown_lines: u64,
}

/// A turn's end, as the file says it.
#[derive(Clone, Debug, PartialEq)]
struct End {
    turn: String,
    /// In Unix milliseconds.
    at: u64,
    how: How,
}

#[derive(Clone, Debug, PartialEq)]
enum How {
    Done,
    Interrupted,
    /// With Codex's own words, not yet cleared of secrets.
    Failed(String),
}

#[derive(Deserialize)]
struct Record<'a> {
    timestamp: String,
    r#type: String,
    #[serde(borrow)]
    payload: &'a RawValue,
}

impl SessionFile {
    /// Reads the whole lines the file at `path` gained since the last read, passing over those from before `since`. Nothing
    /// changes when the file cannot be read or does not lie in `sessions`.
    fn follow(&mut self, path: &Path, sessions: &Path, since: u64) -> io::Result<()> {
        if path.extension().is_none_or(|e| e != "jsonl") {
            return Ok(());
        }
        // Of the path itself: a link is no file here.
        let found = fs::symlink_metadata(path)?;
        if !found.is_file() || found.len() == self.len {
            return Ok(());
        }
        let real = fs::canonicalize(path)?;
        if !real.starts_with(fs::canonicalize(sessions)?) {
            return Ok(());
        }
        let mut file = File::open(real)?;
        if found.len() < self.read_to {
            *self = SessionFile::default();
        }
        file.seek(SeekFrom::Start(self.read_to))?;
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        // A line counts once it ends in a newline, so one Codex is still writing waits.
        while reader.read_until(b'\n', &mut line)? > 0 && line.ends_with(b"\n") {
            self.read_to += line.len() as u64;
            if self.take(&line, since).is_none() {
                self.unknown += 1;
            }
            line.clear();
        }
        self.len = found.len();
        Ok(())
    }

    /// Takes in one line, or gives `None` when it is of no known shape.
    fn take(&mut self, line: &[u8], since: u64) -> Option<()> {
        let record: Record = serde_json::from_slice(line).ok()?;
        let at = unix_ms(&record.timestamp)?;
        if at < since {
            return Some(());
        }
        let payload = record.payload.get();
        match record.r#type.as_str() {
            "session_meta" => {
                #[derive(Deserialize)]
                struct Meta {
                    cli_version: String,
                }
                let Meta { cli_version } = serde_json::from_str(payload).ok()?;
                // Of the file's first: a fork copies its parent's after its own.
                if self.version.is_none() {
                    self.version = Some(is_version(&cli_version).then_some(cli_version)?);
                }
                Some(())
            }
            "event_msg" => self.take_event(payload, at),
            other => OTHER_RECORDS.contains(&other).then_some(()),
        }
    }

    fn take_event(&mut self, payload: &str, at: u64) -> Option<()> {
        #[derive(Deserialize)]
        struct Kind {
            r#type: String,
        }
        #[derive(Deserialize)]
        struct Ended {
            turn_id: Option<String>,
            error: Option<Said>,
        }
        #[derive(Deserialize)]
        struct Said {
            message: String,
        }
        let Kind { r#type: kind } = serde_json::from_str(payload).ok()?;
        let how = match kind.as_str() {
            "task_complete" | "turn_complete" => How::Done,
            "turn_aborted" => How::Interrupted,
            other => return OTHER_EVENTS.contains(&other).then_some(()),
        };
        let Ended { turn_id, error } = serde_json::from_str(payload).ok()?;
        // An abort of an older version names no turn, so it is known and says nothing.
        if let Some(turn) = turn_id {
            let how = error.map_or(how, |said| How::Failed(said.message));
            self.ends.push(End { turn, at, how });
        }
        Some(())
    }
}

/// Whether `text` can be a version, so that no other text of the file is kept as one.
fn is_version(text: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || ".+-".contains(c);
    text.starts_with(|c: char| c.is_ascii_digit()) && text.len() <= 40 && text.chars().all(allowed)
}

impl Session {
    /// Whether its session file can still say something: a session that ended is read only while no one said how its last turn
    /// ended, for a day, as a `codex exec` that fails exits at once.
    fn follows_file(&self, now: u64) -> bool {
        let open = (self.turns.last()).is_some_and(|t| t.id.is_none() && t.error.is_none());
        let lately = now.saturating_sub(self.agent.last_event_at) < STALE_AFTER_MS;
        self.capabilities.turn_ends_in_file
            && !self.transcript_file.path.is_empty()
            && (self.state != State::Ended || open && lately)
    }

    /// Takes the ends its hooks did not tell by `now`: an error at once, any other end once its hook line had time to come.
    fn take_ends(&mut self, now: u64) -> Vec<End> {
        let mut due = Vec::new();
        for end in std::mem::take(&mut self.session_file.ends) {
            let turn = (self.turns.iter()).rfind(|t| t.prompt_id.as_ref() == Some(&end.turn));
            let running = self.in_turn() && self.turn.as_ref() == Some(&end.turn);
            let waited = now.saturating_sub(end.at) >= GRACE;
            let (tells, waits) = match (turn, &end.how) {
                (None, _) => (false, !waited),
                (Some(turn), How::Failed(_)) => (turn.error.is_none(), false),
                (Some(_), _) => (running && waited, running && !waited),
            };
            if tells {
                due.push(end);
            } else if waits {
                self.session_file.ends.push(end);
            }
        }
        due
    }
}

impl Studio {
    /// Codex's sessions folder, which the shell finds: only a file in it is opened, and none is while no folder is set.
    pub fn set_codex_sessions(&mut self, folder: PathBuf) {
        self.codex_sessions = Some(folder);
    }

    /// Reads what was added to the session files of the agents whose turns can end with no hook
    /// (`Capabilities::turn_ends_in_file`), and returns the event log lines, each once, that end the turns no hook ended by
    /// `now`. An error's words go through `clean` first, which takes their secrets out, or gives `None` when it cannot.
    pub fn follow_session_files(
        &mut self,
        now: u64,
        clean: impl Fn(&str) -> Option<String>,
    ) -> Vec<Value> {
        let Some(sessions) = &self.codex_sessions else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        for session in self.sessions.values_mut().filter(|s| s.follows_file(now)) {
            // A resume or a fork waits for its first prompt, which says from when its lines are its own (#1537).
            let Some(since) = session.reads_since() else {
                continue;
            };
            // A file that cannot be read says nothing: the hooks' word stands.
            let path = Path::new(&session.transcript_file.path);
            session.session_file.follow(path, sessions, since).ok();
            for end in session.take_ends(now) {
                let mut line = json!({
                    "session_id": session.resume_id,
                    "hook_event_name": TURN_ENDED,
                    "prompt_id": end.turn,
                    "studio_received_ms": end.at,
                });
                match end.how {
                    How::Done => {}
                    How::Interrupted => line["hook_event_name"] = INTERRUPTED.into(),
                    How::Failed(said) => {
                        let said = clean(&said).unwrap_or_default();
                        line["error"] = failure_reason([&said, ""], "no details").into();
                    }
                }
                lines.push(line);
            }
        }
        lines
    }

    /// What the files read say of their agents that they did not before: each once its version is known, and once it has lines
    /// of no known shape. A start reads every file again, so it says the same again.
    pub fn session_files_said(&mut self) -> Vec<FileSaid> {
        let mut said = Vec::new();
        for session in self.sessions.values_mut() {
            let file = &mut session.session_file;
            let now = (file.version.is_some(), file.unknown > 0);
            if std::mem::replace(&mut file.told, now) != now {
                said.push(FileSaid {
                    agent: session.capabilities.agent,
                    version: file.version.clone(),
                    unknown_lines: file.unknown,
                });
            }
        }
        said
    }
}

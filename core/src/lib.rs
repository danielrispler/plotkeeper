//! The studio core (danielrispler/Falinks#328, module 3): plain Rust with no I/O but the transcript reader
//! (`transcript.rs`), which reads the sessions' transcripts, and the reader of Codex's session files (`codex_session.rs`).
//! It takes hook events one at a time, in event log order, and keeps the state the app shows. App start replays the whole
//! log through `replay`; live events go through `apply`, which updates state the same way and also returns what the shell
//! must do.

mod agy;
mod ask;
mod checks;
mod claude;
mod cline;
mod codex;
mod codex_session;
mod copilot;
mod cursor;
mod event;
mod ledger;
mod notifications;
mod opencode;
mod output;
mod patch;
pub mod paths;
mod qwen;
mod saved;
mod session;
mod shell_reads;
mod studio;
mod terminal;
mod transcript;
mod turn_files;
mod work;
pub use agy::{CAPABILITIES as AGY_CAPABILITIES, Drift as AgyDrift, DriftKind as AgyDriftKind};
pub use ask::{Anchor, AskFact, AskFacts, AskRecorded, AskSection, TurnPath};
pub use checks::{
    Check, CheckLists, Listed, Output as CheckOutput, Run as CheckRun, Status as CheckStatus,
    output as check_output,
};
pub use claude::CAPABILITIES as CLAUDE_CAPABILITIES;
pub use cline::CAPABILITIES as CLINE_CAPABILITIES;
pub use codex::CAPABILITIES as CODEX_CAPABILITIES;
pub use codex_session::FileSaid;
pub use copilot::CAPABILITIES as COPILOT_CAPABILITIES;
pub use cursor::CAPABILITIES as CURSOR_CAPABILITIES;
pub use event::{Capabilities, ToolKind, TranscriptFormat, empty_window};
pub use ledger::{Bytes, Details, Ledger, Outcome, Position, Row};
pub use notifications::{Due, Notification, Notifications, Sound};
pub use opencode::CAPABILITIES as OPENCODE_CAPABILITIES;
pub use output::{
    Asker, Base, CLEAR, CardRequest, CatchUp, Change, DELETE, ERASE, FactFile, Facts, Fingerprint,
    INTERRUPTED, LiveFacts, NameRequest, Output, PROMPT_NAME, Purpose, RENAME, ROUND, RoundRequest,
    STUDIO_ANSWER, STUDIO_WAIT_ENDED, SUBAGENT_ENDED, SUBAGENT_STARTED, SeenTurns, SummaryRequest,
    TURN_ENDED, UNHIDE, WaitingOn, wants_summary,
};
pub use qwen::CAPABILITIES as QWEN_CAPABILITIES;
pub use saved::whole_json;
pub use session::{
    Agent, Answer, Answered, AskState, AskedCall, AskedCallRef, BlockedCommand, BlockedStatus,
    Decision, Identity, Kind, Parent, PlanMode, Prompt, Question, Sender, Session, SinceSeen,
    Source, Span, State, Status, Step, Stopped, Subagent, Touch, Turn, answered, project_of,
    prompt_text,
};
pub use studio::{
    BranchQuery, Erasure, NotAState, Selection, StoredSession, StoredWork, Studio, TaskFacts,
    TaskQuery, is_state_without, line_session, state_without,
};
pub use terminal::Terminal;
pub use transcript::{
    Context, Cut, LogEntry, SubagentLog, SubagentLogFile, Transcript, WRITTEN_BEFORE, cuts,
};
pub use turn_files::{
    KeptTurnFiles, Numstat, RootDiff, TurnDiff, TurnFile, TurnFiles, TurnFilesSnapshot, TurnTrees,
    compute_turn_files,
};
pub use work::{Estimate, MIN_HISTORY, Phase, PhaseStart, Planning, Work, range};

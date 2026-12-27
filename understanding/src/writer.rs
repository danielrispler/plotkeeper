//! The one card writer contract (#327, spec #319, "The writer"). A call takes a system prompt, a user prompt, an
//! optional JSON schema, a model, an effort and a timeout, and gives text, parsed JSON and usage, or a typed failure.
//! Per writer only four things differ, all here: a command template (`build_command`; Codex's own, `codex_command`, takes the locks
//! it confirmed, `codex_locks`), an output extractor and a failure classifier (`read_reply`) and a model list (`WriterKind::models`). The process handling is shared, in
//! `ClaudeWriter`. An API-key writer takes the contract's HTTP path instead (`http_writer`, spec #320, "The contract gains
//! an HTTP path"); both paths end in `finish`, so a caller cannot tell which one wrote.
use crate::{
    codex_locks::{self, Confirmed},
    outgoing::{CheckFailed, Cleared, Removed, add_up},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fmt,
    path::Path,
    process::{Command, ExitStatus},
    time::Duration,
};

/// Which program writes: `claude` by default, `agy`, `codex`, `copilot` or Cursor's `agent`, chosen by `summaries.writer` in
/// `settings.json`; or an API-key writer, which runs no program: `anthropic`, the Anthropic Messages API called with the key
/// pasted on the page, or `openai`, any OpenAI-compatible chat API (OpenAI, OpenRouter, Groq, a local Ollama) at the base URL
/// set on the page, with its key when it needs one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WriterKind {
    #[default]
    Claude,
    Agy,
    Codex,
    Copilot,
    Cursor,
    Anthropic,
    OpenAI,
}

/// How long a logged-out `agy` waits for a pasted OAuth code before it gives up.
pub const AGY_LOGIN_WAIT: Duration = Duration::from_secs(60);

const CLI_UNAVAILABLE_ON_WINDOWS: &str = "not on native Windows yet";

/// agy's settings for the writer's session only: each action type its permissions know, denied whatever it names. It has to
/// list them all, as this list replaces the user's own `deny` list for the run.
const AGY_SETTINGS: &str = r#"{"permissions":{"deny":["write_file(*)","read_file(*)","command(*)","mcp(*)","read_url(*)","execute_url(*)"]}}"#;

/// The detail of an API-key writer's call that reached no API: no answer, or on `https` no server to trust.
pub(crate) const UNREACHED: &str = "(the API could not be reached)";

pub(crate) const NATIVE_CLAUDE_NEEDED: &str = "Install Claude Code's native build (claude.exe).";

impl WriterKind {
    /// Every writer, in the order the page presets the first found (spec #320, "Writer settings on the page").
    /// An API key comes first: it is found only when one is set.
    pub const ALL: [WriterKind; 7] = [
        WriterKind::Anthropic,
        WriterKind::OpenAI,
        WriterKind::Claude,
        WriterKind::Codex,
        WriterKind::Agy,
        WriterKind::Copilot,
        WriterKind::Cursor,
    ];

    /// Whether the writer takes the contract's HTTP path with an API key, instead of running a program.
    pub fn http(self) -> bool {
        matches!(self, WriterKind::Anthropic | WriterKind::OpenAI)
    }

    /// Why this writer cannot run here. On native Windows Cursor is not ported yet. Claude Code can run there when its
    /// native executable is found, Codex because it has no shell and its read-only mode stops every write there
    /// (`server/tests/e2e_codex.rs`), Copilot because its allow-list naming no tool leaves it none to write with there
    /// (`server/tests/e2e_copilot.rs`, and the VM trial, #1240), agy because its deny rules refused every write asked for
    /// there as elsewhere (#1260), and an API-key writer runs no program.
    pub fn refusal(self, native_windows: bool) -> Option<&'static str> {
        match self {
            Self::Cursor if native_windows => Some(CLI_UNAVAILABLE_ON_WINDOWS),
            _ => None,
        }
    }

    /// The writer's name on the page.
    pub fn name(self) -> &'static str {
        match self {
            WriterKind::Claude => "Claude",
            WriterKind::Agy => "Antigravity",
            WriterKind::Codex => "Codex",
            WriterKind::Copilot => "Copilot",
            WriterKind::Cursor => "Cursor",
            WriterKind::Anthropic => "Anthropic API key",
            WriterKind::OpenAI => "OpenAI-compatible API",
        }
    }

    /// The program's own name, as the page says who writes an explanation.
    pub fn agent(self) -> &'static str {
        match self {
            WriterKind::Claude => "Claude Code",
            _ => self.name(),
        }
    }

    /// Whose service gets the writer's text; the OpenAI-compatible API's while no base URL is set.
    pub fn provider(self) -> &'static str {
        match self {
            WriterKind::Claude | WriterKind::Anthropic => "Anthropic",
            WriterKind::Agy => "Google",
            WriterKind::Codex | WriterKind::OpenAI => "OpenAI",
            WriterKind::Copilot => "GitHub",
            WriterKind::Cursor => "Cursor",
        }
    }

    /// Whether plotkeeper's background runs, such as a Map text review, can start on its program.
    pub fn runs(self) -> bool {
        matches!(self, WriterKind::Claude)
    }

    /// The efforts the writer takes, the default ("") first; none for `agy`, whose effort is part of each model id.
    pub fn efforts(self) -> &'static [&'static str] {
        match self {
            WriterKind::Claude => &["", "low", "medium", "high"],
            WriterKind::Agy => &[],
            WriterKind::Codex | WriterKind::Anthropic | WriterKind::OpenAI => {
                &["", "low", "medium", "high"]
            }
            WriterKind::Copilot | WriterKind::Cursor => &[],
        }
    }

    /// The program's name, as the login shell finds it.
    pub fn program(self) -> &'static str {
        match self {
            WriterKind::Claude => "claude",
            WriterKind::Agy => "agy",
            WriterKind::Codex => "codex",
            WriterKind::Copilot => "copilot",
            WriterKind::Cursor => "agent",
            WriterKind::Anthropic => "anthropic",
            WriterKind::OpenAI => "openai",
        }
    }

    /// The models the writer takes, the ones its settings offer (`agy models`; its effort is part of each id).
    pub fn models(self) -> &'static [&'static str] {
        match self {
            WriterKind::Claude => &["haiku", "sonnet", "opus", "fable"],
            WriterKind::Agy => &[
                "gemini-4-neon-low",
                "gemini-4-neon-medium",
                "gemini-4-neon-high",
                "gemini-4-argon-low",
                "gemini-4-hydrogen-low",
            ],
            // `codex debug models`, the listed ones, the cheapest first.
            WriterKind::Codex => &["gpt-6-luna", "gpt-5.6-luna", "gpt-5.6-terra"],
            // Each one's own `auto` first: in wave 1's trial (#369) Copilot ran no named model on Daniel's plan, and a
            // free Cursor runs only `auto` and Grok. Copilot's others are from its docs; Cursor's from `agent models`.
            WriterKind::Copilot => &["auto", "claude-haiku-4.5", "gpt-6-astra", "gpt-5.3-codex"],
            WriterKind::Cursor => &["auto", "claude-haiku-5-5-low", "gpt-5.6-luna-low"],
            WriterKind::Anthropic => &["claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5"],
            // Suggestions only: the endpoint takes any id it serves, such as a local Ollama's `llama3.2`.
            WriterKind::OpenAI => &["gpt-6-luna", "gpt-5.6-luna", "gpt-5.6-terra"],
        }
    }

    /// The models it may write PR explanations and part catch-ups with, each at its effort, the default first: those that
    /// passed a trial (#1675). A writer with none writes none.
    pub fn brief_models(self) -> &'static [BriefModel] {
        match self {
            WriterKind::Claude => &[
                BriefModel {
                    model: "opus",
                    effort: "low",
                },
                BriefModel {
                    model: "sonnet",
                    effort: "medium",
                },
            ],
            WriterKind::Codex => &[BriefModel {
                model: "gpt-6.2-sol",
                effort: "medium",
            }],
            _ => &[],
        }
    }

    /// What to install when it is not found, where its name alone misleads: on native Windows an npm `claude` does not count.
    pub fn install_words(self, native_windows: bool) -> Option<&'static str> {
        (native_windows && self == WriterKind::Claude).then_some(NATIVE_CLAUDE_NEEDED)
    }

    /// Whether explanations may be written with `model`. `claude` takes any id, as it does for summaries.
    pub fn briefs_with(self, model: &str) -> bool {
        self == WriterKind::Claude || self.brief_models().iter().any(|m| m.model == model)
    }

    /// Whether its explanations' prompt asks for coverage first (`pr_brief::prompt`): what Codex's trial passed with (#1675).
    pub(crate) fn asks_coverage(self) -> bool {
        self == WriterKind::Codex
    }

    /// The model a call asked for `asked`, as this writer takes it. Every program writer but `claude` takes only its own
    /// list, so a model one does not know (the default `haiku` after `summaries.writer` moved to it) is its first one.
    /// `claude` takes any id, a full one included. The API takes any full model id, so an alias such as `haiku` is its
    /// first one.
    pub fn model(self, asked: &str) -> &str {
        match self {
            WriterKind::Claude => asked,
            WriterKind::Anthropic if !asked.starts_with("claude-") => self.models()[0],
            WriterKind::Anthropic => asked,
            // Any id the endpoint serves, but none of Claude's aliases, which no OpenAI-compatible endpoint does.
            WriterKind::OpenAI
                if asked.is_empty() || WriterKind::Claude.models().contains(&asked) =>
            {
                self.models()[0]
            }
            WriterKind::OpenAI => asked,
            _ if !self.models().contains(&asked) && !self.briefs_with(asked) => self.models()[0],
            _ => asked,
        }
    }

    /// Whether the program says why it failed on standard error only, which is then read apart from its reply, to tell
    /// a failure apart: Cursor's `agent` (its output-format docs).
    pub(crate) fn fails_on_stderr(self) -> bool {
        self == WriterKind::Cursor
    }

    /// How long a call may run before it fails and is stopped. `agy`'s covers its login wait and then some.
    pub fn timeout(self) -> Duration {
        match self {
            WriterKind::Claude => Duration::from_secs(5 * 60),
            WriterKind::Agy => Duration::from_secs(3 * 60),
            WriterKind::Codex | WriterKind::Copilot | WriterKind::Cursor => {
                Duration::from_secs(3 * 60)
            }
            WriterKind::Anthropic | WriterKind::OpenAI => Duration::from_secs(2 * 60),
        }
    }

    /// The least a call that is not to be waited for (the risk judge) may be given.
    pub fn floor(self) -> Duration {
        match self {
            WriterKind::Claude
            | WriterKind::Codex
            | WriterKind::Copilot
            | WriterKind::Cursor
            | WriterKind::Anthropic
            | WriterKind::OpenAI => Duration::ZERO,
            WriterKind::Agy => AGY_LOGIN_WAIT + Duration::from_secs(15),
        }
    }

    /// The name of the neutral folder, beside the event log, the writer runs in. An HTTP writer runs in none, and no
    /// folder of its name is made.
    pub fn folder(self) -> &'static str {
        match self {
            WriterKind::Claude => "card-writer",
            WriterKind::Agy => "card-writer-agy",
            WriterKind::Codex => "card-writer-codex",
            WriterKind::Copilot => "card-writer-copilot",
            WriterKind::Cursor => "card-writer-cursor",
            WriterKind::Anthropic => "card-writer-anthropic",
            WriterKind::OpenAI => "card-writer-openai",
        }
    }
}

/// A model explanations may be written with, and the effort of its calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct BriefModel {
    pub model: &'static str,
    pub effort: &'static str,
}

/// A writer as the page's writer section lists it (spec #320, "Writer settings on the page").
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FoundWriter {
    pub kind: WriterKind,
    pub name: &'static str,
    /// Whether the writer is available. No call is made to check its login or its API settings.
    pub found: bool,
    /// Why the writer is refused here, when it is (`WriterKind::refusal`), or on native Windows that `claude.exe` is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    pub models: &'static [&'static str],
    /// The efforts it takes; none where the effort is part of the model id.
    pub efforts: &'static [&'static str],
}

impl FoundWriter {
    /// The row for `kind`, with its refusal taking precedence over programs and API settings.
    pub fn detect(
        kind: WriterKind,
        native_windows: bool,
        available: impl FnOnce() -> bool,
    ) -> Self {
        let mut reason = kind.refusal(native_windows);
        let found = reason.is_none() && available();
        if native_windows && kind == WriterKind::Claude && !found {
            reason = Some(NATIVE_CLAUDE_NEEDED);
        }
        Self {
            kind,
            name: kind.name(),
            found,
            reason,
            models: kind.models(),
            efforts: kind.efforts(),
        }
    }
}

/// Today's writers in the order the page presets the first found (#320): an API key, Claude, Codex, agy, Copilot, then
/// Cursor. An HTTP writer is listed as not found: no program is looked for, and the server says whether its key is set.
pub fn found_writers(shell: &Path) -> Vec<FoundWriter> {
    WriterKind::ALL
        .into_iter()
        .map(|kind| {
            FoundWriter::detect(kind, cfg!(windows), || {
                !kind.http() && crate::find(shell, kind.program()).is_some()
            })
        })
        .collect()
}

/// One call of the contract, in plain text: `clear` makes of it what a writer is sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WriterRequest {
    pub system: Option<String>,
    pub user: String,
    /// A JSON schema the reply's object must fit; a writer that cannot take one is read with `read_object` instead.
    pub schema: Option<Value>,
    pub model: Option<String>,
    /// Empty or `None` leaves the model's default.
    pub effort: Option<String>,
    pub timeout: Duration,
    /// What its texts lost already, those checked before they were cut to size.
    pub removed: Vec<Removed>,
}

impl WriterRequest {
    /// The request with its texts checked, which alone can be sent.
    pub fn clear(&self) -> Result<ClearedRequest, CheckFailed> {
        let system = self.system.as_deref().map(cleared).transpose()?;
        let user = cleared(&self.user)?;
        let mut removed = self.removed.clone();
        for text in system.iter().chain([&user]) {
            add_up(&mut removed, text.removed());
        }
        Ok(ClearedRequest {
            system,
            user,
            schema: self.schema.clone(),
            model: self.model.clone(),
            effort: self.effort.clone(),
            timeout: self.timeout,
            removed,
        })
    }
}

/// `text` checked without its NUL bytes, which a program is not given either: one inside a secret would hide it.
pub(crate) fn cleared(text: &str) -> Result<Cleared, CheckFailed> {
    Cleared::check(&text.replace('\0', ""))
}

/// A [`WriterRequest`] whose texts passed the secret check: what builds a program's command, its standard input or an HTTP
/// body takes nothing else. Only [`WriterRequest::clear`] makes one.
#[derive(Clone, Debug)]
pub struct ClearedRequest {
    system: Option<Cleared>,
    user: Cleared,
    schema: Option<Value>,
    model: Option<String>,
    effort: Option<String>,
    timeout: Duration,
    removed: Vec<Removed>,
}

impl ClearedRequest {
    pub(crate) fn system(&self) -> Option<&str> {
        self.system.as_ref().map(Cleared::text)
    }

    pub(crate) fn user(&self) -> &str {
        self.user.text()
    }

    pub(crate) fn schema(&self) -> Option<&Value> {
        self.schema.as_ref()
    }

    pub(crate) fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    /// The effort, when it gives one.
    pub(crate) fn effort(&self) -> Option<&str> {
        self.effort.as_deref().filter(|e| !e.is_empty())
    }

    pub(crate) fn timeout(&self) -> Duration {
        self.timeout
    }

    /// What its texts lost, those cut to size before it was made included.
    pub fn removed(&self) -> &[Removed] {
        &self.removed
    }
}

/// Tokens a call used, when the writer says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// What a call gave.
#[derive(Clone, Debug, PartialEq)]
pub struct WriterReply {
    pub text: String,
    /// The reply's JSON object, parsed, when the call had a schema.
    pub json: Option<Value>,
    pub usage: Option<Usage>,
    /// What the request lost to the secret check.
    pub removed: Vec<Removed>,
}

/// Why a call gave nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    NotLoggedIn,
    /// A quota or a rate limit.
    Quota,
    Timeout,
    NotInstalled,
    Empty,
    /// The secret check failed, so nothing was sent.
    NotSent,
    /// The program did not confirm that its tools are off, or a reply showed one used (`codex_locks`). The detail is the whole line.
    Locks,
    Other,
}

/// A failed call: its kind, and the head of what the program printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriterError {
    pub kind: FailureKind,
    pub program: &'static str,
    pub detail: String,
}

impl WriterError {
    pub(crate) fn new(kind: FailureKind, program: WriterKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            program: program.program(),
            detail: detail.into(),
        }
    }

    pub(crate) fn not_sent(program: WriterKind, failed: CheckFailed) -> Self {
        Self::new(FailureKind::NotSent, program, failed.to_string())
    }

    pub(crate) fn not_started(program: WriterKind, error: &std::io::Error) -> Self {
        let kind = match error.kind() {
            std::io::ErrorKind::NotFound => FailureKind::NotInstalled,
            _ => FailureKind::Other,
        };
        Self::new(kind, program, format!("({error})"))
    }
}

/// What a writer replied, and what its request lost to the secret check.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    pub text: String,
    pub removed: Vec<Removed>,
}

/// A reply to a request that lost nothing.
impl From<String> for Written {
    fn from(text: String) -> Self {
        Self {
            text,
            removed: Vec::new(),
        }
    }
}

impl From<&str> for Written {
    fn from(text: &str) -> Self {
        text.to_string().into()
    }
}

/// Why a writer's call gave nothing: the secret check failed, so nothing was sent, the program's tools are not surely off, in the
/// words the page shows, or one line for the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    NotSent(CheckFailed),
    Locks(String),
    Failed(String),
}

impl CallError {
    /// Why plotkeeper itself stopped the call, as the page says it; none when the writer failed. Asking again changes nothing.
    pub fn refused(&self) -> Option<String> {
        match self {
            Self::NotSent(failed) => Some(format!("{failed}.")),
            Self::Locks(words) => Some(words.clone()),
            Self::Failed(_) => None,
        }
    }
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NotSent(failed) => failed.fmt(f),
            Self::Locks(line) | Self::Failed(line) => f.write_str(line),
        }
    }
}

impl From<CheckFailed> for CallError {
    fn from(failed: CheckFailed) -> Self {
        Self::NotSent(failed)
    }
}

impl From<String> for CallError {
    fn from(line: String) -> Self {
        Self::Failed(line)
    }
}

impl From<&str> for CallError {
    fn from(line: &str) -> Self {
        Self::Failed(line.into())
    }
}

impl From<WriterError> for CallError {
    fn from(error: WriterError) -> Self {
        match error.kind {
            FailureKind::NotSent => Self::NotSent(CheckFailed),
            FailureKind::Locks => Self::Locks(error.detail),
            _ => Self::Failed(error.to_string()),
        }
    }
}

/// For a caller that only tells its reader the line.
impl From<CallError> for String {
    fn from(error: CallError) -> Self {
        error.to_string()
    }
}

impl WriterError {
    /// The line the page shows: why no summary is written, and what to do about it. PR briefs are written by `claude`
    /// whatever writer is chosen, so the line speaks of summaries only (spec #320, "The writer's failure notice").
    pub fn notice(&self) -> String {
        if self.kind == FailureKind::NotSent {
            return self.detail.clone();
        }
        format!("Summaries are off: {}", self.reason())
    }

    /// Why the call failed and what to do about it, each writer with its own fix: what a Test shows, and the notice's
    /// words after its opening.
    pub fn reason(&self) -> String {
        if matches!(self.kind, FailureKind::NotSent | FailureKind::Locks)
            || self.kind == FailureKind::NotInstalled
                && matches!(
                    self.detail.as_str(),
                    NATIVE_CLAUDE_NEEDED | CLI_UNAVAILABLE_ON_WINDOWS
                )
        {
            return self.detail.clone();
        }
        let program = self.program;
        let todo = match (self.kind, program) {
            (FailureKind::NotLoggedIn, "agy") => {
                "Log in to `agy` in a terminal, then it writes again."
            }
            (FailureKind::NotLoggedIn, "anthropic") => {
                "Add or replace the API key in Settings, under the gear at the top of the page."
            }
            (FailureKind::Other, "anthropic") if self.detail == UNREACHED => {
                "The API could not be reached. Check the connection; it tries again at the next turn."
            }
            (FailureKind::Other, "anthropic") => {
                "The API answered with an error; it tries again at the next turn."
            }
            (FailureKind::NotLoggedIn, "openai") => {
                "Add or replace the API key of the OpenAI-compatible API in Settings, under the gear at the top of the page."
            }
            (FailureKind::Other, "openai") => {
                "Check the base URL and the model in Settings, under the gear at the top of the page, and that the API is running; it tries again at the next turn."
            }
            (FailureKind::NotLoggedIn, "codex") => {
                "Run `codex login` in a terminal, then it writes again."
            }
            (FailureKind::NotLoggedIn, "copilot") => {
                "Run `copilot login` in a terminal, then it writes again."
            }
            (FailureKind::NotLoggedIn, "agent") => {
                "Run `agent login` in a terminal, then it writes again."
            }
            (FailureKind::NotLoggedIn, _) => "Run `claude` in a terminal and log in with /login.",
            (FailureKind::Quota, _) => {
                "Wait for the limit to reset, or pick another model or writer in Settings, under the gear at the top of the page."
            }
            (FailureKind::Timeout, _) => "Check the connection; it tries again at the next turn.",
            (FailureKind::NotInstalled, "agy") => "Install the Antigravity CLI, or fix its path.",
            (FailureKind::NotInstalled, "codex") => "Install the Codex CLI, or fix its path.",
            (FailureKind::NotInstalled, "copilot") => {
                "Install the GitHub Copilot CLI, or fix its path."
            }
            (FailureKind::NotInstalled, "agent") => "Install the Cursor CLI, or fix its path.",
            (FailureKind::NotInstalled, _) => "Install Claude Code, or fix its path.",
            (FailureKind::Empty | FailureKind::NotSent | FailureKind::Locks, _) => {
                "Run it by hand to see why; it tries again at the next turn."
            }
            (FailureKind::Other, _) => {
                "Run it by hand to see why; it tries again at the next turn."
            }
        };
        // What the program printed stays out of the page: it may quote the work.
        let mut head = self.clone();
        head.detail = if head.detail.starts_with('(') && self.kind == FailureKind::NotInstalled {
            head.detail
        } else {
            String::new()
        };
        format!("{head}. {todo}")
    }
}

/// One line for the log. What the program printed comes after the first quote mark, which the log keeps out.
impl fmt::Display for WriterError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let program = self.program;
        if matches!(self.kind, FailureKind::NotSent | FailureKind::Locks) {
            return f.write_str(&self.detail);
        }
        let what = match self.kind {
            FailureKind::NotLoggedIn if program == "anthropic" || program == "openai" => {
                "has no working API key"
            }
            FailureKind::NotLoggedIn => "is not logged in",
            FailureKind::Quota => "hit its quota or rate limit",
            FailureKind::Timeout => "ran past its timeout and was stopped",
            FailureKind::NotInstalled => "did not start",
            FailureKind::Empty => "printed nothing",
            FailureKind::NotSent | FailureKind::Locks | FailureKind::Other => "failed",
        };
        match self.detail.as_str() {
            "" => write!(f, "`{program}` {what}"),
            detail if detail.starts_with('(') => write!(f, "`{program}` {what} {detail}"),
            detail => write!(f, "`{program}` {what}: {detail}"),
        }
    }
}

/// The command that makes `request`, and what goes on its standard input: the program's own template. Both run in
/// `folder`, a neutral empty one, and with `PLOTKEEPER_INTERNAL=1`, so the hook never records the run (#323). Codex's is
/// [`codex_command`].
pub fn build_command(
    kind: WriterKind,
    program: &Path,
    folder: &Path,
    request: &ClearedRequest,
) -> (Command, String) {
    let mut command = Command::new(program);
    let schema = request.schema().map(Value::to_string);
    let effort = request.effort();
    let stdin = match kind {
        WriterKind::Claude => {
            command
                // `--tools` takes several values, so an option must follow it.
                .args(["--tools", "", "--strict-mcp-config", "--safe-mode"])
                // Else Claude Code keeps a transcript of the run, a second copy of the user's prompts (#1526).
                .arg("--no-session-persistence");
            if let Some(model) = request.model() {
                command.args(["--model", model]);
            }
            if let Some(effort) = effort {
                command.args(["--effort", effort]);
            }
            if let Some(system) = request.system() {
                command.args(["--system-prompt", system]);
            }
            if let Some(schema) = &schema {
                command.args(["--output-format", "json", "--json-schema", schema]);
            }
            command
                .arg("-p")
                .env_remove("ANTHROPIC_API_KEY")
                .env_remove("ANTHROPIC_AUTH_TOKEN")
                .env_remove("CLAUDE_CODE_PLUGIN_DIRS")
                .env("FORCE_PROMPT_CACHING_5M", "1");
            request.user().to_string()
        }
        WriterKind::Agy => {
            command.args(["--output-format", "json"]);
            if let Some(schema) = &schema {
                command.args(["--json-schema", schema]);
            }
            if let Some(model) = request.model() {
                command.args(["--model", kind.model(model)]);
            }
            // The effort is part of an `agy` model id, so one that came with another writer's model is dropped.
            let known = request.model().is_none_or(|m| kind.models().contains(&m));
            if let Some(effort) = effort.filter(|_| known) {
                command.args(["--effort", effort]);
            }
            let minutes = request.timeout().as_secs().div_ceil(60).max(1);
            command
                // No flag turns `agy`'s tools off, and `--mode plan` writes a plan instead of the reply: its lockout is the
                // deny rules, which refused every write asked for (#1260). No rule covers its web search or its image
                // generation, whose pictures stay in agy's own folder.
                .args(["--settings", AGY_SETTINGS])
                .args(["--sandbox", "--disable-slash-commands"])
                .args(["--print-timeout", &format!("{minutes}m")]);
            // `agy` has no system prompt flag. With no `-p` it reads the prompt from standard input, which has no length
            // limit: a turn's text can pass what Windows takes as a command line and Linux as one argument.
            lead(request)
        }
        WriterKind::Codex => unreachable!("`codex_command` takes the locks Codex confirmed"),
        WriterKind::Copilot => {
            // An allow-list naming no tool turns Copilot's tools off, and its built-in MCP servers go too: an empty one
            // left every tool on in wave 1's trial (#369), bash and edits only refused for want of an answer. It never
            // stops to ask. `-s` keeps only the reply; `json` prints it as JSON lines. No schema flag: the object is
            // read from the text.
            command.args([
                "-s",
                "--output-format=json",
                "--available-tools=none",
                "--disable-builtin-mcps",
                "--no-ask-user",
            ]);
            if let Some(model) = request.model() {
                command.arg(format!("--model={}", kind.model(model)));
            }
            // Without `-p`, Copilot reads the prompt from standard input, as `prompt_last` gives it on Windows.
            if cfg!(not(windows)) {
                command.arg("-p");
            }
            prompt_last(&mut command, lead(request))
        }
        WriterKind::Cursor => {
            // No flag turns Cursor's tools off: its lockout is ask mode, read-only, in the empty folder, trusted so that
            // no prompt waits. No schema flag: the object is read from its `result`.
            command.args(["-p", "--output-format", "json", "--mode", "ask", "--trust"]);
            if let Some(model) = request.model() {
                command.args(["--model", kind.model(model)]);
            }
            prompt_last(&mut command, lead(request))
        }
        WriterKind::Anthropic | WriterKind::OpenAI => {
            unreachable!("an HTTP writer runs no program")
        }
    };
    neutral(&mut command, folder);
    (command, stdin.replace('\0', ""))
}

/// `command` as every run of a writer's program is: in `folder`, and marked so the hook never records it.
pub(crate) fn neutral<'a>(command: &'a mut Command, folder: &Path) -> &'a mut Command {
    command.env("PLOTKEEPER_INTERNAL", "1").current_dir(folder)
}

/// [`build_command`] for Codex, with the switches it confirmed. They take its tools away; what is left runs in the read-only
/// sandbox, without the user's config (and so without their MCP servers) or their rules, as a command they allow runs outside the
/// sandbox, in the empty folder. `--json` prints events, which hold the reply, its usage and any tool used all the same.
pub fn codex_command(
    program: &Path,
    folder: &Path,
    request: &ClearedRequest,
    locks: &Confirmed,
) -> (Command, String) {
    let mut command = Command::new(program);
    command
        .args(["exec", "--skip-git-repo-check", "-s", "read-only"])
        .args(["--ephemeral", "--ignore-user-config", "--ignore-rules"])
        .arg("--json");
    if let Some(model) = request.model() {
        command.args(["--model", WriterKind::Codex.model(model)]);
    }
    match request.effort() {
        Some(effort) if locks.effort_flag => command.args(["--effort", effort]),
        Some(effort) => command.args(["-c", &format!("model_reasoning_effort=\"{effort}\"")]),
        None => &mut command,
    };
    if let Some(schema) = request.schema() {
        command
            .arg("--output-schema")
            .arg(schema_file(folder, &schema.to_string()));
    }
    // `-`: the prompt on standard input. Codex has no system prompt flag, so the system prompt leads it.
    command.args(&locks.args).arg("-");
    neutral(&mut command, folder);
    (command, lead(request))
}

/// `prompt` as `command`'s last argument, or on Windows the standard input it gives back, which a writer reads when no
/// prompt argument comes. There the program is often a batch file (Cursor's `agent.cmd`, npm's `copilot.cmd`), and std
/// starts none whose argument holds a newline, which `lead`'s prompt always does.
fn prompt_last(command: &mut Command, prompt: String) -> String {
    if cfg!(windows) {
        return prompt;
    }
    command.arg(prompt);
    String::new()
}

/// The prompt as one text, for a writer with no system prompt flag: the system prompt leads it, and NUL bytes, which no
/// argument can hold, are dropped.
fn lead(request: &ClearedRequest) -> String {
    match request.system() {
        Some(system) => format!("{system}\n\n{}", request.user()),
        None => request.user().to_string(),
    }
    .replace('\0', "")
}

/// The file in `folder` that holds `schema`, which `codex` takes only as a file: one per schema, named by its text, so
/// calls at once never write over each other's. Not written (the folder is missing), the run fails and says why.
fn schema_file(folder: &Path, schema: &str) -> std::path::PathBuf {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    schema.hash(&mut hasher);
    let file = folder.join(format!("schema-{:016x}.json", hasher.finish()));
    if std::fs::read_to_string(&file).ok().as_deref() != Some(schema) {
        // Written beside and moved in, so a call reading it never sees half of it.
        let part = folder.join(format!(
            ".schema-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        // Not written, the run fails and says why (the doc above).
        std::fs::write(&part, schema)
            .and_then(|()| std::fs::rename(&part, &file))
            .ok();
    }
    file
}

/// What a run printed, read into the contract: `kind`'s extractor and failure classifier. `schema` says the call
/// had one, so the reply is the program's JSON envelope; `status` is how the program exited.
pub fn read_reply(
    kind: WriterKind,
    schema: bool,
    status: &ExitStatus,
    stdout: &str,
) -> Result<WriterReply, WriterError> {
    let status = *status;
    match kind {
        WriterKind::Codex => return read_codex(schema, status, stdout),
        WriterKind::Copilot => return read_copilot(schema, status, stdout),
        _ => {}
    }
    let head: String = stdout.trim().chars().take(300).collect();
    let fail = |kind_of, detail: &str| Err(WriterError::new(kind_of, kind, detail));
    let envelope = match kind {
        WriterKind::Agy => Some(crate::read_object(stdout).unwrap_or(Value::Null)),
        WriterKind::Claude if schema => Some(crate::read_object(stdout).unwrap_or(Value::Null)),
        // Cursor's one object, as Claude's; none when it failed, which it says on standard error.
        WriterKind::Cursor => Some(crate::read_object(stdout).unwrap_or(Value::Null)),
        WriterKind::Claude | WriterKind::Codex | WriterKind::Copilot => None,
        WriterKind::Anthropic | WriterKind::OpenAI => {
            unreachable!("an HTTP writer's reply is read by `http_writer`")
        }
    };
    if let Some(envelope) = &envelope {
        let (error, reply) = match kind {
            WriterKind::Agy => (
                envelope["status"].as_str() == Some("ERROR"),
                envelope["response"].as_str(),
            ),
            _ => (
                envelope["is_error"].as_bool() == Some(true),
                envelope["result"].as_str(),
            ),
        };
        if error {
            let said = match kind {
                WriterKind::Agy => envelope["error"].as_str(),
                _ => reply,
            };
            let said = said.unwrap_or(&head);
            return fail(classify(kind, status, said), &format!("{said:?}"));
        }
        if !status.success() {
            return fail(
                classify(kind, status, &head),
                &format!("({status}): {head:?}"),
            );
        }
        let json = envelope.get("structured_output").filter(|v| !v.is_null());
        let text = match (json, reply) {
            (Some(json), _) => json.to_string(),
            (None, Some(reply)) => reply.to_string(),
            // A schema call with no object in its envelope: the whole output, read as today's replies are.
            (None, None) => stdout.to_string(),
        };
        return finish(
            kind,
            schema,
            text,
            json.cloned(),
            usage_of(&envelope["usage"]),
        );
    }
    // Claude's plain text: today's reading.
    match (status.success(), head.is_empty()) {
        (false, _) => fail(
            classify(kind, status, &head),
            &format!("({status}): {head:?}"),
        ),
        (true, true) => fail(FailureKind::Empty, ""),
        (true, false) => Ok(WriterReply {
            text: stdout.into(),
            json: None,
            usage: None,
            removed: Vec::new(),
        }),
    }
}

/// `read_reply` of `stdout`, the reply, for a writer that may say why it failed on standard error only
/// (`fails_on_stderr`): a failure its output does not tell apart is classified by what `stderr` said.
pub(crate) fn read_reply_and_stderr(
    kind: WriterKind,
    schema: bool,
    status: ExitStatus,
    stdout: &str,
    stderr: &str,
) -> Result<WriterReply, WriterError> {
    let said: String = stderr.trim().chars().take(300).collect();
    match read_reply(kind, schema, &status, stdout) {
        Err(error) if error.kind == FailureKind::Other && !said.is_empty() => {
            Err(WriterError::new(
                classify(kind, status, &said),
                kind,
                format!("({status}): {said:?}"),
            ))
        }
        reply => reply,
    }
}

/// Whether an event of `codex exec --json` shows a tool. Any item that is no message, thought or warning is one, a kind plotkeeper
/// does not know included. Let pass, each by its exact name: the two calls that list Codex's own resources, and `exec`, whose script
/// does not run with `code_mode_host` off, while a tool it could reach has an item of its own.
fn shows_a_tool(event: &Value) -> bool {
    let item = &event["item"];
    if item.is_null() {
        return false;
    }
    let named = |field: &str| item[field].as_str().unwrap_or_default();
    match named("type") {
        "agent_message" | "reasoning" | "error" => false,
        "tool_call" => named("tool") != "exec",
        "mcp_tool_call" => {
            named("server") != "codex"
                || !["list_mcp_resources", "list_mcp_resource_templates"].contains(&named("tool"))
        }
        _ => true,
    }
}

/// The events in what `codex exec --json` printed, one a line.
fn codex_events(stdout: &str) -> impl Iterator<Item = Value> {
    (stdout.lines()).filter_map(|line| serde_json::from_str(line).ok())
}

/// Whether what Codex printed, a run that was stopped included, shows a tool.
pub(crate) fn codex_used_a_tool(stdout: &[u8]) -> bool {
    codex_events(&String::from_utf8_lossy(stdout)).any(|event| shows_a_tool(&event))
}

/// What of a program's standard error reaches plotkeeper's own. Codex's warnings on plotkeeper's switches are not the user's to act
/// on, and its lines on a tool call it refused quote the model, over several lines; all else is as it was.
pub(crate) fn told_on_stderr(kind: WriterKind, stderr: &[u8]) -> Vec<u8> {
    if kind != WriterKind::Codex {
        return stderr.to_vec();
    }
    enum Dropping {
        Nothing,
        /// The warning's own list of ways out.
        Bullets,
        /// All that follows, up to the next line of Codex's log.
        Quote,
    }
    let logged = |line: &str| {
        line.get(..11).is_some_and(|date| {
            date.ends_with('T') && date[..10].chars().all(|c| c.is_ascii_digit() || c == '-')
        })
    };
    let mut dropping = Dropping::Nothing;
    let mut told = String::new();
    for line in String::from_utf8_lossy(stderr).split_inclusive('\n') {
        let goes_on = match dropping {
            Dropping::Nothing => false,
            Dropping::Bullets => line.starts_with("- "),
            Dropping::Quote => !logged(line),
        };
        if goes_on {
            continue;
        }
        dropping = Dropping::Nothing;
        if line.starts_with("WARNING: This thread is configured to ask a human for approval") {
            dropping = Dropping::Bullets;
        } else if logged(line) && line.contains(" codex_core::tools::router: ") {
            dropping = Dropping::Quote;
        } else if !line.starts_with("Warning: -c/--config for ") {
            told.push_str(line);
        }
    }
    told.into_bytes()
}

/// `read_reply` for `codex exec --json`: one JSON event a line. The reply is the last `agent_message` item, the usage the
/// `turn.completed`'s; a `turn.failed`, or the last `error` event of a run that exited with an error, says why it failed. A tool used
/// comes before all of them.
fn read_codex(schema: bool, status: ExitStatus, stdout: &str) -> Result<WriterReply, WriterError> {
    let kind = WriterKind::Codex;
    let (mut text, mut usage, mut failed, mut error) = (None, None, None, None);
    for event in codex_events(stdout) {
        if shows_a_tool(&event) {
            return Err(codex_locks::used_a_tool());
        }
        match event["type"].as_str() {
            Some("item.completed") if event["item"]["type"] == "agent_message" => {
                text = event["item"]["text"].as_str().map(String::from);
            }
            Some("turn.completed") => usage = Some(event["usage"].clone()),
            Some("turn.failed") => failed = event["error"]["message"].as_str().map(String::from),
            Some("error") => error = event["message"].as_str().map(String::from),
            _ => {}
        }
    }
    let head: String = stdout.trim().chars().take(300).collect();
    let fail = |kind_of, detail: String| Err(WriterError::new(kind_of, kind, detail));
    if let Some(said) = failed.or(error.filter(|_| !status.success())) {
        let said: String = said.chars().take(300).collect();
        return fail(classify(kind, status, &said), format!("{said:?}"));
    }
    if !status.success() {
        return fail(
            classify(kind, status, &head),
            format!("({status}): {head:?}"),
        );
    }
    let usage = usage.as_ref().and_then(usage_of);
    finish(kind, schema, text.unwrap_or_default(), None, usage)
}

/// `read_reply` for `copilot -p --output-format=json`: JSON lines whose records its docs do not describe, so this reading
/// waits on wave 1's trial (spec #320). The reply is the last `assistant.message`'s `data.content`, and a `session.error`'s
/// `data.message` says why it failed; output with no JSON line (`-s` printing the reply alone) is the reply.
fn read_copilot(
    schema: bool,
    status: ExitStatus,
    stdout: &str,
) -> Result<WriterReply, WriterError> {
    let kind = WriterKind::Copilot;
    let records: Vec<Value> = stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|r| r["type"].is_string())
        .collect();
    let last = |of: &str, field: &str| {
        records
            .iter()
            .rev()
            .find(|r| r["type"] == of)
            .and_then(|r| r["data"][field].as_str())
    };
    let head: String = stdout.trim().chars().take(300).collect();
    let fail = |kind_of, detail: String| Err(WriterError::new(kind_of, kind, detail));
    if let Some(said) = last("session.error", "message") {
        let said: String = said.chars().take(300).collect();
        return fail(classify(kind, status, &said), format!("{said:?}"));
    }
    if !status.success() {
        return fail(
            classify(kind, status, &head),
            format!("({status}): {head:?}"),
        );
    }
    let text = if records.is_empty() {
        stdout
    } else {
        last("assistant.message", "content").unwrap_or_default()
    };
    finish(kind, schema, text.into(), None, None)
}

/// The usage a reply's `usage` object gives, when it does: snake_case field names, or Cursor's camelCase.
pub(crate) fn usage_of(usage: &Value) -> Option<Usage> {
    // Cursor's names are in camelCase.
    let field = |snake: &str, camel: &str| usage[snake].as_u64().or(usage[camel].as_u64());
    field("input_tokens", "inputTokens").map(|input_tokens| Usage {
        input_tokens,
        output_tokens: field("output_tokens", "outputTokens").unwrap_or_default(),
    })
}

/// The reply both paths end in: its text, an empty one a failure; and, when the call had a schema, its object, the
/// writer's own (`json`) or else read from the text (the schema check).
pub(crate) fn finish(
    kind: WriterKind,
    schema: bool,
    text: String,
    json: Option<Value>,
    usage: Option<Usage>,
) -> Result<WriterReply, WriterError> {
    if text.trim().is_empty() {
        return Err(WriterError::new(FailureKind::Empty, kind, ""));
    }
    Ok(WriterReply {
        json: json.or_else(|| schema.then(|| crate::read_object(&text).ok()).flatten()),
        usage,
        text,
        removed: Vec::new(),
    })
}

/// Why a failed call failed, from what it printed and how it exited.
fn classify(kind: WriterKind, status: ExitStatus, said: &str) -> FailureKind {
    if let Some(found) = login_or_quota(said) {
        found
    } else if kind == WriterKind::Agy && status.code() == Some(3) {
        // `--print-timeout` was hit.
        FailureKind::Timeout
    } else {
        FailureKind::Other
    }
}

/// Whether what a failed call `said` reports a missing login or a used-up quota or rate limit; the server's background
/// runs read a failed run's words with it too.
pub fn login_or_quota(said: &str) -> Option<FailureKind> {
    let said = said.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| said.contains(w));
    if has(&[
        "not logged in",
        "please run /login",
        "please log in",
        "authentication failed",
        "not authenticated",
        // Codex's, which retries before it fails.
        "401 unauthorized",
    ]) {
        Some(FailureKind::NotLoggedIn)
    } else if has(&[
        "quota",
        "resource_exhausted",
        "resource exhausted",
        "rate limit",
        "rate_limit",
        "usage limit",
        "too many requests",
    ]) {
        Some(FailureKind::Quota)
    } else {
        None
    }
}

#[cfg(test)]
mod stderr_tests {
    use super::{WriterKind, told_on_stderr};

    /// Codex's warnings on plotkeeper's own switches and its lines that quote the model stay off the terminal; its errors do not.
    #[test]
    fn of_codexs_standard_error_only_its_real_errors_are_told() {
        let deprecated =
            "Warning: -c/--config for web_search is deprecated. Use --web-search <MODE>.\n";
        let approval = "WARNING: This thread is configured to ask a human for approval. `codex exec` runs non-interactively and immediately rejects approval requests it receives.\n- To review requests yourself, run this turn from the TUI.\n- To disable approval prompts for this and future turns, pass `--config 'approval_policy=\"never\"'` to `codex exec resume`.\n";
        let patch = "2026-12-27T14:49:19.761158Z ERROR codex_core::tools::router: error=apply_patch verification failed: Failed to find expected lines in /work/a.txt:\nWRONG LINE\nError: of the file\n";
        let socket = "2026-12-27T14:50:25.820775Z ERROR codex_api::endpoint::responses_websocket: failed to connect\n";
        let error = "Error: failed to load bootstrap configuration\n- a list of its own\n";
        for (said, told) in [
            (deprecated.to_string(), String::new()),
            (approval.to_string(), String::new()),
            (format!("{deprecated}{approval}{error}"), error.into()),
            (format!("{patch}{socket}"), socket.into()),
            (format!("{patch}{patch}"), String::new()),
            (error.to_string(), error.into()),
        ] {
            let got = told_on_stderr(WriterKind::Codex, said.as_bytes());
            assert_eq!(String::from_utf8(got).unwrap(), told, "{said}");
            let others = told_on_stderr(WriterKind::Claude, said.as_bytes());
            assert_eq!(others, said.as_bytes(), "another writer's is as it was");
        }
    }
}

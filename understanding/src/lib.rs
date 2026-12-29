//! The understanding layer's I/O, which the core leaves to the shell: the card writer (danielrispler/Falinks#328,
//! module 4), which also writes the briefs (danielrispler/Falinks#369, decision 16), the worktree fingerprint (module 5),
//! the card store with its briefs and its weekly rates (module 6), and the drift in Claude Code
//! (danielrispler/Falinks#369, decisions 7, 9 and 23).
use outgoing::counted;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use studio_core::{CardRequest, RoundRequest, Session, SummaryRequest, Transcript};
use studio_workbench::run::{RunError, run_until_heard, run_until_with_input};

mod brief;
mod codex_locks;
mod drift;
mod fingerprint;
mod grounding;
pub mod http_writer;
mod logic_file;
mod outgoing;
pub mod part_catch_up;
mod part_lines;
pub mod pr_brief;
pub mod pr_brief_check;
pub mod pre_flight;
mod risk;
mod rounds;
mod ruled_out;
mod store;
mod summary;
mod turn_trees;
mod turn_writing;
mod writer;
pub use brief::{
    DesignLine, OpenItem, OpenKind, design_lines, design_sources, open_items, write_design,
};
pub use codex_locks::{CodexLocks, Confirmed};
pub use drift::{AGY_FIXTURE_VERSION, Drift, Versions, drift, dropped_events, transcript_version};
pub use fingerprint::{Fingerprints, fingerprint_changes, live_roots, worktree_root};
pub use outgoing::{CheckFailed, Cleared, Clearing, Fault, Removed, add_up, fail_check_on};
pub use part_lines::{
    PartGroup, PartLine, PartLinesRequest, TurnHunk, TurnPaths, write_part_lines,
};
pub use risk::{RISK_TIMEOUT, Risk, RiskLevel, RiskNote, RiskNotes, RiskRequest, RiskView, judge};
pub use rounds::{
    AnswerSource, FormAnswers, Pick, Round, RoundAnswer, RoundOption, RoundQuestion, RoundStatus,
    answer_by_form, copy_reply, write_round,
};
pub use ruled_out::{MapPart, MapParts, RuledOutNote, RuledOutRequest, SessionNotes, Tag, You};
pub use store::{
    Arm, Brief, CardStore, CheckResult, Guess, Level, Mark, QuizTap, Rating, Reason, Retest, Row,
    SESSION_STORES, SessionCards, StoredCard, StoredSummary, Surface, Tap, millis,
};
pub use studio_workbench::clock::utc_date;
pub use summary::{
    Line, LineKind, PromptFrom, ReplyPrompt, SummarySetup, TurnSummary, write_agent_summary,
    write_name, write_summary,
};
pub use turn_trees::{
    Hunk, MAX_TURN_FILES, SavedDiffs, TurnRef, TurnRefs, add_hunks, anchor, anchor_turn,
    anchors_made, diff_turn, found_files, hunk, hunk_view, is_there, numstat, parse_numstat,
    shared_git_folder, turn_diffs, turn_facts, turn_hunk, turn_refs,
};
pub use turn_writing::{Core, Effects, TurnWriting, Writer};
pub use writer::{
    AGY_LOGIN_WAIT, BriefModel, CallError, ClearedRequest, FailureKind, FoundWriter, Usage,
    WriterError, WriterKind, WriterReply, WriterRequest, Written, build_command, codex_command,
    found_writers, login_or_quota, read_reply,
};

/// Lines `from` to `to`, counted from 1 and both included, of a file in a card's end tree, as a card stored before
/// danielrispler/plotkeeper#348 names them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CodeRange {
    pub path: String,
    pub from: usize,
    pub to: usize,
}

/// A card on a change, as the store keeps the ones written before cards were retired (danielrispler/plotkeeper#348): the
/// frozen samples load it, and none is written now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    /// What the change does and why. Cards stored before danielrispler/Falinks#375 call it `answer`.
    #[serde(alias = "answer")]
    pub explanation: String,
    // The fields below default to empty, so cards stored before they existed still load.
    /// What the change did, in one line: the session's row while its turn is over, and the brief's
    /// rewrite (danielrispler/Falinks#369, decisions 16 and 19).
    #[serde(default)]
    pub summary: String,
    /// The files the change touched.
    #[serde(default)]
    pub paths: Vec<String>,
    /// The change's real code: the lines that matter most, pulled from git by `ranges` when the card was
    /// written (danielrispler/plotkeeper#121). Cards stored before that keep the writer's own copy.
    #[serde(default)]
    pub code: String,
    /// Where the writer said `code` is; `code` is what they hold in the turn's end tree.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<CodeRange>,
    #[serde(default)]
    pub why_it_matters: String,
    #[serde(default)]
    pub not_checked: String,
    /// How the change alters the code's structure, when it does (danielrispler/Falinks#369, decision 12); `None` when the
    /// writer answered `structural: none`.
    #[serde(default)]
    pub architecture: Option<String>,
    /// `None` when the writer's quiz was missing or unusable, and in cards stored before danielrispler/Falinks#375.
    #[serde(default)]
    pub quiz: Option<Quiz>,
}

/// A multiple-choice question as the store kept it, on a card or a turn's summary written before the Quiz was retired
/// (danielrispler/plotkeeper#347). Named apart from an agent's question (`AskUserQuestion`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quiz {
    pub text: String,
    pub options: Vec<Choice>,
    /// The right option, counting from 0.
    pub key: usize,
}

/// One of a quiz's options, with one line on why it is right or wrong.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub text: String,
    pub why: String,
}

/// The writers of the turn: its Goal, Design so far, summaries and names, and Daniel's side questions.
pub trait CardWriter {
    /// The writer's reply with the Goal of a session, or of a worker, from `prompts`, Daniel's or its
    /// spawn's, oldest first (danielrispler/plotkeeper#122), or one line for the log when it gave none.
    /// A writer that writes no goals says so.
    fn goal(&self, _prompts: &[&str]) -> Result<Written, CallError> {
        Err("this writer writes no goals".into())
    }

    /// Chooses which program writes from now on, from the settings (#327). A writer with one program ignores it.
    fn use_writer(&self, _kind: WriterKind) {}

    /// Turns the writer's calls on or off: off, until a writer passes Test, for a user who arrived with none configured
    /// (spec #320, "The Test gate"). A Test runs either way.
    fn summaries_on(&self, _on: bool) {}

    /// Gives API-key writer `kind` its key, read from the OS's key store at start and on each save; `None` once removed.
    fn use_key(&self, _kind: WriterKind, _key: Option<String>) {}

    /// Gives the OpenAI-compatible writer its base URL, from `settings.json`; `None`: OpenAI's own.
    fn use_base_url(&self, _url: Option<String>) {}

    /// The page's Test: one tiny call to writer `kind` at `model` and `effort` (empty: its default), and its typed outcome.
    /// A writer that runs no program passes.
    fn test(&self, _kind: WriterKind, _model: &str, _effort: &str) -> Result<(), WriterError> {
        Ok(())
    }

    /// The writer's reply with "Design so far" of a session from `sources`, each a turn's or a card's
    /// id and a line of it, oldest first (danielrispler/plotkeeper#123), or one line for the log when it gave none.
    /// A writer that writes no design says so.
    fn design(&self, _sources: &[(String, String)]) -> Result<Written, CallError> {
        Err("this writer writes no design".into())
    }

    /// The writer's reply to Daniel's side `question` on `item`, a response, card or intention, read
    /// with `intentions`, those of the item's turn, oldest first (danielrispler/Falinks#461, decision 20), or one line
    /// when it gave none. A writer that answers no questions says so.
    fn ask(
        &self,
        _item: &str,
        _intentions: &[String],
        _question: &str,
    ) -> Result<Written, CallError> {
        Err("this writer answers no questions".into())
    }

    /// The writer's reply with the summary of `request`'s turn, read with `earlier`, the session's
    /// latest summaries, oldest first, at `setup`'s model and effort (danielrispler/Falinks#526), or one line when it
    /// gave none. A writer that writes no summaries says so.
    fn summarize(
        &self,
        _setup: &SummarySetup,
        _request: &SummaryRequest,
        _earlier: &[TurnSummary],
    ) -> Result<Written, CallError> {
        Err("this writer writes no summaries".into())
    }

    /// The writer's reply with the summary of a subagent's purpose and result, from its spawn's
    /// `prompt` and its last `message`, at `setup`'s model and effort (danielrispler/Falinks#535), or one line when it
    /// gave none. A writer that writes no summaries says so.
    fn summarize_agent(
        &self,
        _setup: &SummarySetup,
        _prompt: &str,
        _message: &str,
    ) -> Result<Written, CallError> {
        Err("this writer writes no summaries".into())
    }

    /// The writer's reply with the round of `request`'s turn, the questions its reply asks Daniel, at `setup`'s model
    /// and effort (spec #967, "Extraction"), or one line when it gave none. A writer that writes no summaries says so.
    fn round(&self, _setup: &SummarySetup, _request: &RoundRequest) -> Result<Written, CallError> {
        Err("this writer writes no summaries".into())
    }

    /// The writer's reply with the behaviour line of each part of `request`, what it does differently now, at `setup`'s model and
    /// effort (spec #1019, "Behaviour lines"), or one line when it gave none. A writer that writes no summaries says so.
    fn part_lines(
        &self,
        _setup: &SummarySetup,
        _request: &PartLinesRequest,
    ) -> Result<Written, CallError> {
        Err("this writer writes no summaries".into())
    }

    /// The writer's reply with the ruled-out notes of `request`'s turn, at `setup`'s model and effort (spec #1134), or one line when it
    /// gave none. A writer that writes no summaries says so.
    fn ruled_out(
        &self,
        _setup: &SummarySetup,
        _request: &RuledOutRequest,
    ) -> Result<Written, CallError> {
        Err("this writer writes no summaries".into())
    }

    /// The writer's risk note on a blocked `command` that was asked to run in `folder`
    /// (danielrispler/plotkeeper#298), or one line for the log when it gave none. A writer that
    /// writes no risk notes says so.
    fn risk(&self, _command: &str, _folder: &str) -> Result<Risk, CallError> {
        Err("this writer writes no risk notes".into())
    }

    /// The writer's reply with a session's name, from Daniel's first `prompt` and, when it was a
    /// bare slash command, the turn's final `response`, at `setup`'s model and effort, or one line
    /// when it gave none. A writer that writes no summaries says so.
    fn name(
        &self,
        _setup: &SummarySetup,
        _prompt: &str,
        _response: Option<&str>,
        _folder: &str,
    ) -> Result<Written, CallError> {
        Err("this writer writes no summaries".into())
    }
}

/// The Goal of `request`'s owner, its worker or else `session`, written again when its prompts
/// changed since it was written: one or two lines from Daniel's prompts in the session (a worker's
/// from its spawn), the only part of the brief a model writes (danielrispler/plotkeeper#122). Each
/// problem is one line for `log`. Returns whether the Goal changed.
pub fn write_goal(
    store: &Mutex<CardStore>,
    writer: &(impl CardWriter + ?Sized),
    request: &CardRequest,
    session: &Session,
    since: Mark,
    mut log: impl FnMut(String),
) -> bool {
    let (owner, agent) = (request.owner(), request.agent.as_deref());
    let prompts: Vec<String> = match agent.and_then(|id| session.subagent(id)) {
        Some(worker) => vec![worker.prompt.clone()],
        // Without the tags a paste or Herdr's send wraps them in (spec #967).
        None => {
            let daniels = session.prompts.iter();
            daniels
                .filter(|p| p.sender.is_daniels())
                .map(|p| studio_core::prompt_text(&p.text))
                .collect()
        }
    };
    let prompts: Vec<&str> = prompts.iter().map(String::as_str).collect();
    let written = store.lock().unwrap().brief(owner).map(|b| b.goal_prompts);
    if prompts.is_empty() || written == Some(prompts.len() as u32) {
        return false;
    }
    let reply = (writer.goal(&prompts)).and_then(|reply| Ok(goal_in(&reply.text)?));
    match reply {
        Ok(goal) => {
            let mut store = store.lock().unwrap();
            if store.forgot_since(owner, since) {
                return false;
            }
            let saved = store.set_goal(owner, goal, prompts.len() as u32);
            drop(store);
            match saved {
                Ok(()) => true,
                Err(e) => {
                    log(format!("save the card store: {e}"));
                    false
                }
            }
        }
        Err(line) => {
            log(format!("no goal on {}: {line}", request.id));
            false
        }
    }
}

/// The answer to Daniel's side `question` on `item` (danielrispler/Falinks#461, decision 20), from one call to `writer`
/// with the intentions of `transcript`'s turn, one per response. It stays in the studio: the session
/// never sees it. Why there is none when the call failed or its reply holds no answer.
pub fn ask_about(
    writer: &(impl CardWriter + ?Sized),
    transcript: &Transcript,
    item: &str,
    question: &str,
) -> Result<Written, CallError> {
    let Written { text, removed } = writer.ask(item, &transcript.intentions(), question)?;
    let value: serde_json::Value = read_object(&text).unwrap_or_default();
    match value["answer"].as_str().map(str::trim) {
        Some(answer) if !answer.is_empty() => Ok(Written {
            text: answer.into(),
            removed,
        }),
        _ => Err("the writer's reply holds no answer".into()),
    }
}

/// The writer's input item for a question on `what` (danielrispler/plotkeeper#126): the recorded `facts`, and the
/// `hunk` of a file, as recorded and apart from anything the writer says.
pub fn ask_item(what: &str, facts: &studio_core::AskFacts, hunk: Option<&str>) -> String {
    let mut item = format!("About {what}. What was recorded:\n{}", facts.text());
    if let Some(hunk) = hunk {
        // Writing to a `String` cannot fail.
        write!(item, "\n\nThe hunk:\n{hunk}").ok();
    }
    item
}

/// What "why didn't it touch `name`" gives: what was recorded about it, and the writer's possible reasons, which are
/// guesses and never recorded.
#[derive(Debug, PartialEq, Serialize)]
pub struct WhyNot {
    pub facts: studio_core::AskFacts,
    pub reasons: Option<String>,
    /// What the question lost to the secret check.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<Removed>,
}

/// "Why didn't it touch `name`?" on its recorded `facts`: the writer is asked for possible reasons only when something was
/// recorded about `name`. When the session never read, searched or mentioned it, the facts say so and there is no call.
pub fn why_not(
    writer: &(impl CardWriter + ?Sized),
    transcript: &Transcript,
    name: &str,
    facts: studio_core::AskFacts,
) -> Result<WhyNot, CallError> {
    if facts.sections.is_empty() {
        return Ok(WhyNot {
            facts,
            reasons: None,
            removed: Vec::new(),
        });
    }
    let item = ask_item(&format!("`{name}`"), &facts, None);
    let question = format!(
        "Why didn't the agent change {name}? Give possible reasons, each as a guess from what was recorded."
    );
    let reasons = ask_about(writer, transcript, &item, &question)?;
    Ok(WhyNot {
        facts,
        reasons: Some(reasons.text),
        removed: reasons.removed,
    })
}

/// The JSON object in a writer's reply, perhaps in a code fence or with words around it (from its first `{` to its last
/// `}`), read as a `T`: the one place a reply is read. The error is `None` when the reply holds no object, else why the
/// object does not read as a `T`.
pub(crate) fn read_object<T: serde::de::DeserializeOwned>(
    reply: &str,
) -> Result<T, Option<serde_json::Error>> {
    let object = reply.find('{').zip(reply.rfind('}'));
    let (start, end) = object.filter(|(start, end)| start < end).ok_or(None)?;
    serde_json::from_str(&reply[start..=end]).map_err(Some)
}

/// Asks a writer once more when `retry` says the `first` result cannot stand, and `pick` chooses between the second
/// result and the first. Each writer keeps its own `retry` and `pick`.
pub(crate) fn once_more<T, E>(
    first: Result<T, E>,
    retry: impl FnOnce(&Result<T, E>) -> bool,
    ask: impl FnOnce() -> Result<T, E>,
    pick: impl FnOnce(Result<T, E>, Result<T, E>) -> Result<T, E>,
) -> Result<T, E> {
    if retry(&first) {
        pick(ask(), first)
    } else {
        first
    }
}

/// Why a reply gave no goal, for the log.
const HOLDS_NONE: &str = "the reply holds none";

/// The Goal in a writer's reply, when it holds one that is not empty, or else why not, for the log.
fn goal_in(reply: &str) -> Result<String, String> {
    let value: serde_json::Value = read_object(reply).unwrap_or_default();
    match value["goal"].as_str().map(str::trim) {
        Some(goal) if !goal.is_empty() => Ok(goal.into()),
        _ => Err(HOLDS_NONE.into()),
    }
}

/// Writes a fixed card that shows the change, and a fixed goal, so the app can run without
/// `claude -p`.
pub struct FakeWriter;

impl CardWriter for FakeWriter {
    fn goal(&self, prompts: &[&str]) -> Result<Written, CallError> {
        let goal = format!(
            "A sample goal from the fake writer, which read {} prompts.",
            prompts.len()
        );
        Ok(serde_json::json!({ "goal": goal }).to_string().into())
    }

    fn design(&self, sources: &[(String, String)]) -> Result<Written, CallError> {
        let design: Vec<_> = sources
            .iter()
            .take(1)
            .map(|(id, _)| serde_json::json!({"text": "A sample decision from the fake writer, because it reads nothing.", "cite": id}))
            .collect();
        Ok(serde_json::json!({ "design": design }).to_string().into())
    }

    fn ask(&self, _: &str, intentions: &[String], question: &str) -> Result<Written, CallError> {
        // `PLOTKEEPER_FAKE_ASK=fail` makes it fail, so the error and its retry can be seen.
        if std::env::var("PLOTKEEPER_FAKE_ASK").as_deref() == Ok("fail") {
            return Ok("Shall I read the file?".into());
        }
        let answer = format!(
            "A sample answer from the fake writer, which does not read the session, to `{question}`. It was given {} intentions of the turn.",
            intentions.len()
        );
        Ok(serde_json::json!({ "answer": answer }).to_string().into())
    }

    fn summarize(
        &self,
        _: &SummarySetup,
        request: &SummaryRequest,
        earlier: &[TurnSummary],
    ) -> Result<Written, CallError> {
        let option = |text: &str, why: &str, right: bool| serde_json::json!({ "text": text, "why": why, "right": right });
        let headline = "A sample headline from the fake writer, which does not read the turn.";
        let line = format!(
            "It was given {} responses and {} earlier summaries.",
            request.responses.len(),
            earlier.len()
        );
        Ok(serde_json::json!({
            "headline": headline,
            "lines": [{ "kind": "reported", "text": line }],
            "quiz": {
                "text": "What did the fake writer read?",
                "options": [
                    option("Nothing of the turn.", "Right: it writes a fixed sample.", true),
                    option("The whole transcript.", "No: it reads nothing.", false),
                    option("Only the final reply.", "No: it reads nothing.", false),
                ],
                "key": 0,
            },
        })
        .to_string()
        .into())
    }

    fn round(&self, _: &SummarySetup, request: &RoundRequest) -> Result<Written, CallError> {
        // Each line that ends in a question mark, as a question with no options.
        let lines = request
            .reply
            .lines()
            .map(str::trim)
            .filter(|l| l.ends_with('?'));
        let questions: Vec<_> = lines
            .map(|question| serde_json::json!({"ask": question, "label": null, "options": [], "recommendation": null}))
            .collect();
        Ok(serde_json::json!({ "questions": questions })
            .to_string()
            .into())
    }

    fn part_lines(
        &self,
        _: &SummarySetup,
        request: &PartLinesRequest,
    ) -> Result<Written, CallError> {
        let line = "A sample behaviour line from the fake writer, which does not read the change.";
        let lines: Vec<_> = (request.groups.iter())
            .map(|group| serde_json::json!({ "part": group.part, "line": line }))
            .collect();
        Ok(serde_json::json!({ "lines": lines }).to_string().into())
    }

    fn ruled_out(&self, _: &SummarySetup, _: &RuledOutRequest) -> Result<Written, CallError> {
        Ok(serde_json::json!({ "items": [] }).to_string().into())
    }

    fn summarize_agent(
        &self,
        _: &SummarySetup,
        prompt: &str,
        _: &str,
    ) -> Result<Written, CallError> {
        let summary = format!(
            "A sample subagent summary from the fake writer, which read a {}-byte prompt.",
            prompt.len()
        );
        Ok(serde_json::json!({ "summary": summary }).to_string().into())
    }

    fn name(
        &self,
        _: &SummarySetup,
        _: &str,
        _: Option<&str>,
        _: &str,
    ) -> Result<Written, CallError> {
        Ok(serde_json::json!({ "name": "Sample session name" })
            .to_string()
            .into())
    }

    fn risk(&self, _: &str, _: &str) -> Result<Risk, CallError> {
        Ok(Risk {
            level: RiskLevel::NotSure,
            line: "A sample risk note from the fake writer, which does not read the command."
                .into(),
        })
    }
}

/// Writes the card with `claude -p` on Daniel's subscription, in a neutral folder that holds none of
/// his projects, so it loads no repository's instructions and has nothing to wander into.
pub struct ClaudeWriter {
    /// The `claude` program, from `find_claude`.
    program: PathBuf,
    folder: PathBuf,
    /// The `agy` program and its own neutral folder, for when the settings choose it (#327).
    agy_program: PathBuf,
    agy_folder: PathBuf,
    /// The same for `codex` (#364).
    codex_program: PathBuf,
    codex_folder: PathBuf,
    /// Whether it confirmed that its tools are off, which every call to it asks first (#1779).
    codex_locks: CodexLocks,
    /// And for `copilot` and Cursor's `agent` (#365).
    copilot_program: PathBuf,
    copilot_folder: PathBuf,
    cursor_program: PathBuf,
    cursor_folder: PathBuf,
    /// The program that writes now.
    kind: Mutex<WriterKind>,
    /// How long a call may run before it fails and is stopped (danielrispler/Falinks#434, decision 30); unset, the
    /// program's own (`WriterKind::timeout`).
    timeout: Option<Duration>,
    /// The same for the risk note's judge, which is not to be waited for (danielrispler/plotkeeper#298).
    risk_timeout: Duration,
    /// Told when no call can start and when one works again (danielrispler/plotkeeper#51).
    availability: Availability,
    /// Whether calls run: off until a writer passes Test for a user who arrived with none configured (spec #320).
    on: AtomicBool,
    /// Each API-key writer's key, from the OS's key store through the server (`use_key`); the Anthropic API's base URL; and the
    /// OpenAI-compatible API's, from `settings.json` through the server (`use_base_url`), `None` for OpenAI's own.
    api_keys: Mutex<HashMap<WriterKind, String>>,
    api_url: String,
    openai_url: Mutex<Option<String>>,
    /// The launcher's Windows policy. Tests can construct a writer over injected programs or an HTTP stand-in.
    native_windows: bool,
}

/// What a call is for.
#[derive(Clone, Copy, PartialEq)]
enum For {
    /// The writer that writes now: its failure or success changes the notice, which speaks of summaries.
    Summary,
    /// An explanation or a catch-up.
    Brief,
    /// Settings' Test.
    Test,
}

/// The Test's one tiny call.
const TEST_PROMPT: &str = "Reply with the word ok and nothing else.";

/// The notice now shown, and who hears when it changes.
#[derive(Default)]
struct Availability {
    shown: Mutex<Option<String>>,
    on_change: Option<Box<dyn Fn(Option<String>) + Send + Sync>>,
}

impl Availability {
    /// A call failed: tells its notice, once until it changes or a call works.
    fn failed(&self, error: &WriterError) {
        let notice = error.notice();
        let mut shown = self.shown.lock().unwrap();
        if shown.as_ref() != Some(&notice) {
            *shown = Some(notice.clone());
            drop(shown);
            self.tell(Some(notice));
        }
    }

    /// A call worked: clears the notice, if one was told.
    fn worked(&self) {
        if self.shown.lock().unwrap().take().is_some() {
            self.tell(None);
        }
    }

    fn tell(&self, notice: Option<String>) {
        if let Some(on_change) = &self.on_change {
            on_change(notice);
        }
    }
}

/// The `claude` program, found on PATH on Windows or through login shell `shell` on Unix, or `claude` if missing. An
/// app started from Finder or `open` gets launchd's `PATH`, which lacks Homebrew's folder. Only the
/// path is kept: the shell's environment, which a profile may give the variables the writer removes,
/// never reaches the writer.
pub fn find_claude(shell: &Path) -> PathBuf {
    find_program(shell, "claude")
}

/// `find_claude` for any `program`, such as `agy`.
pub fn find_program(shell: &Path, program: &str) -> PathBuf {
    find(shell, program).unwrap_or_else(|| program.into())
}

/// `program`'s path on native Windows. No shell is started.
#[cfg(windows)]
pub fn find(_shell: &Path, program: &str) -> Option<PathBuf> {
    studio_workbench::windows_path_program(program)
}

/// `program`'s path as login shell `shell`'s `command -v` answers it, or `None` when it finds none.
#[cfg(unix)]
pub fn find(shell: &Path, program: &str) -> Option<PathBuf> {
    let output = Command::new(shell)
        .args(["-lc", &format!("command -v {program}")])
        .output();
    let stdout = output.ok().filter(|o| o.status.success()).map(|o| o.stdout);
    let stdout = stdout.as_deref().map(String::from_utf8_lossy);
    // A profile may print before the answer, which is the last line.
    match stdout.as_deref().and_then(|out| out.lines().last()) {
        Some(path) if path.starts_with('/') => Some(path.into()),
        _ => None,
    }
}

impl ClaudeWriter {
    pub fn new(program: PathBuf, folder: PathBuf) -> Self {
        Self {
            agy_program: WriterKind::Agy.program().into(),
            agy_folder: folder.with_file_name(WriterKind::Agy.folder()),
            codex_program: WriterKind::Codex.program().into(),
            codex_folder: folder.with_file_name(WriterKind::Codex.folder()),
            codex_locks: CodexLocks::default(),
            copilot_program: WriterKind::Copilot.program().into(),
            copilot_folder: folder.with_file_name(WriterKind::Copilot.folder()),
            cursor_program: WriterKind::Cursor.program().into(),
            cursor_folder: folder.with_file_name(WriterKind::Cursor.folder()),
            kind: Mutex::new(WriterKind::Claude),
            program,
            folder,
            timeout: None,
            risk_timeout: RISK_TIMEOUT,
            availability: Availability::default(),
            on: AtomicBool::new(true),
            api_keys: Mutex::new(HashMap::new()),
            api_url: http_writer::ANTHROPIC_URL.into(),
            openai_url: Mutex::new(None),
            native_windows: false,
        }
    }

    /// The writer that calls `on_change` with a notice when no call can start (a missing `claude`),
    /// once, and with `None` when a call works again. A call that starts and fails is no notice.
    pub fn on_availability(
        mut self,
        on_change: impl Fn(Option<String>) + Send + Sync + 'static,
    ) -> Self {
        self.availability.on_change = Some(Box::new(on_change));
        self
    }

    /// The writer with each call stopped after `timeout` instead of 5 minutes.
    pub fn with_timeout(self, timeout: Duration) -> Self {
        Self {
            timeout: Some(timeout),
            ..self
        }
    }

    /// The writer that runs `agy` as `program`, in the neutral folder `folder`.
    pub fn with_agy(self, program: PathBuf, folder: PathBuf) -> Self {
        Self {
            agy_program: program,
            agy_folder: folder,
            ..self
        }
    }

    /// The writer that runs `codex` as `program`, in the neutral folder `folder`.
    pub fn with_codex(self, program: PathBuf, folder: PathBuf) -> Self {
        Self {
            codex_program: program,
            codex_folder: folder,
            ..self
        }
    }

    /// The writer that runs `copilot` as `program`, in the neutral folder `folder`.
    pub fn with_copilot(self, program: PathBuf, folder: PathBuf) -> Self {
        Self {
            copilot_program: program,
            copilot_folder: folder,
            ..self
        }
    }

    /// The writer that runs Cursor's `agent` as `program`, in the neutral folder `folder`.
    pub fn with_cursor(self, program: PathBuf, folder: PathBuf) -> Self {
        Self {
            cursor_program: program,
            cursor_folder: folder,
            ..self
        }
    }

    /// The writer that starts as `kind`; the settings change it later with `use_writer`.
    pub fn with_kind(self, kind: WriterKind) -> Self {
        *self.kind.lock().unwrap() = kind;
        self
    }

    /// Whether lookup found `claude`.
    pub fn claude_found(&self) -> bool {
        self.found(WriterKind::Claude)
    }

    /// Whether lookup found writer `kind`'s program: it keeps the bare name when it finds no path. No HTTP writer has one.
    pub fn found(&self, kind: WriterKind) -> bool {
        !kind.http() && self.program_of(kind).0.is_absolute()
    }

    /// The program that writes now.
    pub fn kind(&self) -> WriterKind {
        *self.kind.lock().unwrap()
    }

    /// How long a call may run now.
    pub fn timeout(&self) -> Duration {
        self.timeout.unwrap_or(self.kind().timeout())
    }

    /// The writer for event log `log`: its neutral folder, `card-writer` beside the log, made here,
    /// and the installed writer programs. An error when the folder cannot be made.
    pub fn beside(log: &Path) -> std::io::Result<Self> {
        let folder = log.with_file_name(WriterKind::Claude.folder());
        let agy_folder = log.with_file_name(WriterKind::Agy.folder());
        let codex_folder = log.with_file_name(WriterKind::Codex.folder());
        let copilot_folder = log.with_file_name(WriterKind::Copilot.folder());
        let cursor_folder = log.with_file_name(WriterKind::Cursor.folder());
        std::fs::create_dir_all(&folder)?;
        std::fs::create_dir_all(&agy_folder)?;
        std::fs::create_dir_all(&codex_folder)?;
        std::fs::create_dir_all(&copilot_folder)?;
        std::fs::create_dir_all(&cursor_folder)?;
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
        let codex = find_program(shell.as_ref(), WriterKind::Codex.program());
        let mut writer =
            Self::new(find_claude(shell.as_ref()), folder).with_codex(codex, codex_folder);
        if cfg!(windows) {
            writer.native_windows = true;
            return Ok(writer);
        }
        let agy = find_program(shell.as_ref(), WriterKind::Agy.program());
        let copilot = find_program(shell.as_ref(), WriterKind::Copilot.program());
        let cursor = find_program(shell.as_ref(), WriterKind::Cursor.program());
        Ok(writer
            .with_agy(agy, agy_folder)
            .with_copilot(copilot, copilot_folder)
            .with_cursor(cursor, cursor_folder))
    }

    /// `goal_request` as the process path runs it with the program that writes now.
    pub fn goal_command(&self, prompts: &[&str]) -> Result<(Command, String), CheckFailed> {
        Ok(self.build(&self.goal_request(prompts)?.clear()?))
    }

    /// The `claude -p` run that writes a session's Goal from Daniel's `prompts`. Past `MAX_CHANGE`,
    /// the oldest prompts are cut first, and the newest is shortened rather than cut.
    pub fn goal_request(&self, prompts: &[&str]) -> Result<WriterRequest, CheckFailed> {
        let mut clearing = Clearing::default();
        let prompts: Vec<String> = (prompts.iter())
            .map(|prompt| clearing.text(prompt))
            .collect::<Result<_, _>>()?;
        let newest = prompts.last();
        let prompts: Vec<String> = prompts
            .iter()
            .map(|prompt| format!("<prompt>\n{prompt}\n</prompt>\n"))
            .collect();
        let mut size = prompts.iter().map(String::len).sum::<usize>();
        let mut cut = 0;
        while size > MAX_CHANGE && cut + 1 < prompts.len() {
            size -= prompts[cut].len();
            cut += 1;
        }
        let note = match cut {
            0 => String::new(),
            cut => format!(" (the {cut} oldest cut)"),
        };
        let mut kept = prompts[cut..].concat();
        // The newest prompt alone over the budget is shortened, not dropped (danielrispler/Falinks#434, decision 33),
        // keeping its start.
        if size > MAX_CHANGE
            && let Some(newest) = newest
        {
            let keep = newest
                .len()
                .saturating_sub(size - MAX_CHANGE)
                .max(MIN_PROMPT);
            let end = newest.floor_char_boundary(keep);
            let over = newest.len() - end;
            kept = match over {
                0 => kept,
                _ => format!(
                    "<prompt>\n{}\n[{over} more bytes cut]\n</prompt>\n",
                    &newest[..end]
                ),
            };
        }
        Ok(WriterRequest {
            removed: clearing.removed(),
            ..self.request(&format!(
                "{GOAL}\nThe developer's prompts, oldest first{note}:\n{kept}"
            ))
        })
    }

    /// `design_request` as the process path runs it with the program that writes now.
    pub fn design_command(
        &self,
        sources: &[(String, String)],
    ) -> Result<(Command, String), CheckFailed> {
        Ok(self.build(&self.design_request(sources).clear()?))
    }

    /// The `claude -p` run that writes a session's "Design so far" from `sources`. Past `MAX_CHANGE`,
    /// the oldest are cut first.
    pub fn design_request(&self, sources: &[(String, String)]) -> WriterRequest {
        let lines: Vec<String> = sources
            .iter()
            .map(|(id, line)| format!("[{id}] {}\n", line.replace('\n', " ")))
            .collect();
        let mut size = lines.iter().map(String::len).sum::<usize>();
        let mut cut = 0;
        while size > MAX_CHANGE && cut + 1 < lines.len() {
            size -= lines[cut].len();
            cut += 1;
        }
        self.request(&format!(
            "{DESIGN}\nThe turns' reasons and the cards' summaries, oldest first:\n{}",
            lines[cut..].concat()
        ))
    }

    /// `ask_request` as the process path runs it with the program that writes now.
    pub fn ask_command(
        &self,
        item: &str,
        intentions: &[String],
        question: &str,
    ) -> Result<(Command, String), CheckFailed> {
        Ok(self.build(&self.ask_request(item, intentions, question)?.clear()?))
    }

    /// The `claude -p` run for Daniel's side `question` on `item`, read with its turn's `intentions`.
    /// The item is cut at `MAX_CHANGE`, as a response may be long.
    pub fn ask_request(
        &self,
        item: &str,
        intentions: &[String],
        question: &str,
    ) -> Result<WriterRequest, CheckFailed> {
        let intentions: String = match intentions {
            [] => "none\n".into(),
            lines => lines.iter().map(|line| format!("- {line}\n")).collect(),
        };
        let mut clearing = Clearing::default();
        let item = clearing.text(item)?;
        let item = &item[..item.floor_char_boundary(MAX_CHANGE)];
        Ok(WriterRequest {
            removed: clearing.removed(),
            ..self.request(&format!(
                "{ASK}\nThe intentions of the turn, oldest first:\n{intentions}\n\
                 <item>\n{item}\n</item>\n\nThe developer's question:\n{question}"
            ))
        })
    }

    /// The `claude -p` run on `prompt`. Without the two variables and without `--bare`, `claude`
    /// uses the subscription login (danielrispler/Falinks#320, "Fact"); the studio never reads that login itself. The
    /// prompt holds untrusted text, a change or Daniel's prompts, so the run has no tools and no MCP
    /// servers, whatever Daniel's settings allow. It also runs without the studio plugin, so its
    /// session sends no hook events, and in safe mode, so none of Daniel's plugins, hooks, skills or
    /// CLAUDE.md reach it (danielrispler/Falinks#517, decision 9). The prompt goes on standard input without its NUL bytes, which
    /// `claude` could not take in an argument either (danielrispler/Falinks#434, decision 31).
    fn request(&self, prompt: &str) -> WriterRequest {
        self.request_with(None, None, prompt)
    }

    /// `request`, with `setup`'s model and effort and the studio's own `system` prompt.
    pub fn request_with(
        &self,
        setup: Option<&SummarySetup>,
        system: Option<&str>,
        prompt: &str,
    ) -> WriterRequest {
        WriterRequest {
            system: system.map(Into::into),
            user: prompt.into(),
            model: setup.map(|s| s.model.clone()),
            effort: setup.map(|s| s.effort.clone()),
            timeout: self.timeout(),
            ..WriterRequest::default()
        }
    }

    /// The command that makes `request` with the program that writes now (`build_command`). An HTTP writer runs none, and
    /// Codex's waits for its locks (`codex_reply`), so for both the command is `claude`'s, which no call of theirs runs.
    pub fn build(&self, request: &ClearedRequest) -> (Command, String) {
        self.build_for(self.kind(), request)
    }

    /// The command that makes `request` with writer `kind`'s program; an HTTP writer's and Codex's is `claude`'s.
    fn build_for(&self, kind: WriterKind, request: &ClearedRequest) -> (Command, String) {
        let kind = if kind.http() || kind == WriterKind::Codex {
            WriterKind::Claude
        } else {
            kind
        };
        let (program, folder) = self.program_of(kind);
        build_command(kind, &program, folder, request)
    }

    /// Writer `kind`'s program and its neutral folder. An HTTP writer has none. On native Windows a program not found at
    /// the start is looked up again, as the settings list it once it is installed, and Rust finds no `codex.cmd` by the
    /// bare name.
    fn program_of(&self, kind: WriterKind) -> (PathBuf, &PathBuf) {
        let (program, folder) = match kind {
            WriterKind::Claude => (&self.program, &self.folder),
            WriterKind::Agy => (&self.agy_program, &self.agy_folder),
            WriterKind::Codex => (&self.codex_program, &self.codex_folder),
            WriterKind::Copilot => (&self.copilot_program, &self.copilot_folder),
            WriterKind::Cursor => (&self.cursor_program, &self.cursor_folder),
            WriterKind::Anthropic | WriterKind::OpenAI => {
                unreachable!("an HTTP writer runs no program")
            }
        };
        let look_up = self.native_windows && !program.is_absolute() && kind.refusal(true).is_none();
        let found = look_up
            .then(|| studio_workbench::windows_path_program(kind.program()))
            .flatten();
        (found.unwrap_or_else(|| program.clone()), folder)
    }

    /// The writer whose HTTP-path calls go to `url`, a test's fake server, instead of `http_writer::ANTHROPIC_URL`.
    pub fn with_api_url(self, url: impl Into<String>) -> Self {
        Self {
            api_url: url.into(),
            ..self
        }
    }

    /// What `claude -p --output-format json` printed for a PR brief's call at `model` on `prompt`: always Claude, whatever
    /// `summaries.writer` says (danielrispler/plotkeeper#334, port decision Q4). One line for the log when the call failed.
    pub(crate) fn brief_stdout(
        &self,
        (model, effort): (&str, &str),
        kind: pr_brief::CallKind,
        facts: Option<&str>,
        prompt: &str,
    ) -> Result<Written, CallError> {
        let timeout = self.timeout.unwrap_or(WriterKind::Claude.timeout());
        let (run, removed) = self.brief_command_as("json", (model, effort), kind, facts, prompt)?;
        log_removed(&removed);
        let text = self.call(timeout, run, false)?.text;
        Ok(Written { text, removed })
    }

    /// `brief_stdout` of a write's first call, telling `heard` the reply's text so far as it comes: the same envelope in the end.
    pub(crate) fn brief_heard(
        &self,
        (model, effort): (&str, &str),
        facts: &str,
        prompt: &str,
        heard: &mut dyn FnMut(&str),
    ) -> Result<Written, CallError> {
        let timeout = self.timeout.unwrap_or(WriterKind::Claude.timeout());
        let mut streamed = pr_brief::Streamed::default();
        let kind = pr_brief::CallKind::Write;
        let (run, removed) =
            self.brief_command_as("stream-json", (model, effort), kind, Some(facts), prompt)?;
        log_removed(&removed);
        let reply = self.call_running(
            WriterKind::Claude,
            timeout,
            run,
            false,
            true,
            |c, input, limit| {
                let mut output = run_until_heard(c, input, limit, &mut |piece| {
                    if streamed.take(piece) {
                        heard(streamed.text());
                    }
                });
                if let Ok(out) | Err(RunError::Failed(out)) = &mut output {
                    let said = String::from_utf8_lossy(&out.stdout);
                    out.stdout = pr_brief::result_line(&said).as_bytes().to_vec();
                }
                output
            },
        )?;
        Ok(Written {
            text: reply.text,
            removed,
        })
    }

    /// `brief_command` of a write's first call, printing its reply as it is written.
    pub fn heard_command(
        &self,
        (model, effort): (&str, &str),
        facts: &str,
        prompt: &str,
    ) -> Result<(Command, String), CheckFailed> {
        let kind = pr_brief::CallKind::Write;
        self.brief_command_as("stream-json", (model, effort), kind, Some(facts), prompt)
            .map(|(run, _)| run)
    }

    /// The `claude -p --output-format json` run of a PR brief's call of kind `kind` at `model` on `prompt`, with `facts` appended to
    /// the system prompt, and its standard input. A write's and a retry's call runs at `effort`; a claim check's and
    /// a plain call's (pre-flight, a law draft) at `claude`'s own, as does every call when `effort` is empty (#450).
    pub fn brief_command(
        &self,
        (model, effort): (&str, &str),
        kind: pr_brief::CallKind,
        facts: Option<&str>,
        prompt: &str,
    ) -> Result<(Command, String), CheckFailed> {
        self.brief_command_as("json", (model, effort), kind, facts, prompt)
            .map(|(run, _)| run)
    }

    /// The run, and what its prompt and its facts lost to the secret check.
    fn brief_command_as(
        &self,
        format: &str,
        (model, effort): (&str, &str),
        kind: pr_brief::CallKind,
        facts: Option<&str>,
        prompt: &str,
    ) -> Result<((Command, String), Vec<Removed>), CheckFailed> {
        let request = WriterRequest {
            user: prompt.into(),
            model: Some(model.into()),
            effort: match kind {
                pr_brief::CallKind::Write => Some(effort.into()),
                pr_brief::CallKind::Check | pr_brief::CallKind::Plain => None,
            },
            timeout: self.timeout.unwrap_or(WriterKind::Claude.timeout()),
            ..WriterRequest::default()
        };
        let request = request.clear()?;
        let facts = facts.map(writer::cleared).transpose()?;
        let mut removed = request.removed().to_vec();
        let (mut command, stdin) =
            build_command(WriterKind::Claude, &self.program, &self.folder, &request);
        command.args(["--output-format", format]);
        if format == "stream-json" {
            // `claude -p` refuses `stream-json` without `--verbose`.
            command.args(["--verbose", "--include-partial-messages"]);
        }
        // Appended, so `claude`'s own system prompt stays and the facts follow it, the same text on every call of a write.
        if let Some(facts) = &facts {
            command.args(["--append-system-prompt", facts.text()]);
            add_up(&mut removed, facts.removed());
        }
        Ok(((command, stdin), removed))
    }

    /// What writer `kind`, not Claude, replied to an explanation's call at `model` and `effort`, with `facts` as its system text.
    /// It tells no notice, which speaks of summaries.
    pub(crate) fn brief_from(
        &self,
        kind: WriterKind,
        model: &str,
        effort: &str,
        facts: Option<&str>,
        prompt: &str,
    ) -> Result<WriterReply, CallError> {
        // A summary would run on the writer's cheapest model instead.
        if !kind.briefs_with(model) {
            let program = kind.program();
            return Err(
                format!("`{program}` writes no explanations with the model {model:?}").into(),
            );
        }
        let request = WriterRequest {
            system: facts.map(Into::into),
            user: prompt.into(),
            model: Some(model.into()),
            effort: Some(effort.into()),
            // Claude's 5 minutes, which the trial gave every writer: an explanation is longer than a summary.
            timeout: self.timeout.unwrap_or(WriterKind::Claude.timeout()),
            ..WriterRequest::default()
        };
        Ok(self.reply(kind, request.clear()?, For::Brief)?)
    }

    /// The contract's one call: `request` made and its reply read, or why not.
    pub fn complete(&self, request: &WriterRequest) -> Result<WriterReply, WriterError> {
        self.complete_checked(request.clear())
    }

    /// `complete` for a request whose check is done. A check that failed is the notice until a call works, and nothing is
    /// sent.
    fn complete_checked(
        &self,
        request: Result<ClearedRequest, CheckFailed>,
    ) -> Result<WriterReply, WriterError> {
        let kind = self.kind();
        self.on_or(kind)?;
        let request = request.map_err(|failed| {
            let error = WriterError::not_sent(kind, failed);
            self.availability.failed(&error);
            error
        })?;
        self.reply(kind, request, For::Summary)
    }

    /// Stops a refused writer before a call can start (`WriterKind::refusal`), and on native Windows Claude without
    /// `claude.exe`.
    fn refuse(&self, kind: WriterKind, tell: bool) -> Result<(), WriterError> {
        let no_claude = self.native_windows && kind == WriterKind::Claude && !self.claude_found();
        let reason = kind
            .refusal(self.native_windows)
            .or_else(|| no_claude.then_some(writer::NATIVE_CLAUDE_NEEDED));
        if let Some(reason) = reason {
            let error = WriterError::new(FailureKind::NotInstalled, kind, reason);
            if tell {
                self.availability.failed(&error);
            }
            return Err(error);
        }
        Ok(())
    }

    /// `request` made by writer `kind`, on its path, and its reply read, or why not. The two paths share the reading of the
    /// reply and its failure kinds (`writer::finish`).
    fn reply(
        &self,
        kind: WriterKind,
        request: ClearedRequest,
        whose: For,
    ) -> Result<WriterReply, WriterError> {
        log_removed(request.removed());
        let tell = whose == For::Summary;
        let reply = if kind.http() {
            self.http_reply(kind, &request, tell)
        } else if kind == WriterKind::Codex {
            self.codex_reply(&request, whose)
        } else {
            let run = self.build_for(kind, &request);
            let schema = request.schema().is_some();
            self.call_as(kind, request.timeout(), run, schema, tell)
        };
        reply.map(|reply| WriterReply {
            removed: request.removed().to_vec(),
            ..reply
        })
    }

    /// What Codex replied to `request`: the one place that starts it with a prompt, after it confirmed its locks. A reply that
    /// shows a tool, or a run stopped after it used one, ends the calls to it.
    fn codex_reply(
        &self,
        request: &ClearedRequest,
        whose: For,
    ) -> Result<WriterReply, WriterError> {
        let kind = WriterKind::Codex;
        let tell = whose == For::Summary;
        let (program, folder) = self.program_of(kind);
        let locks = (self.codex_locks)
            .confirm(&program, folder, whose == For::Test)
            .inspect_err(|error| {
                if tell {
                    self.availability.failed(error);
                }
            })?;
        let run = codex_command(&program, folder, request, &locks);
        let schema = request.schema().is_some();
        let mut heard = Vec::new();
        let reply = self.call_running(
            kind,
            request.timeout(),
            run,
            schema,
            tell,
            |command, input, limit| {
                run_until_heard(command, input, limit, &mut |piece| heard.extend(piece))
            },
        );
        if !writer::codex_used_a_tool(&heard) {
            return reply;
        }
        self.codex_locks.tool_was_used();
        let error = codex_locks::used_a_tool();
        if tell {
            self.availability.failed(&error);
        }
        Err(error)
    }

    fn http_reply(
        &self,
        kind: WriterKind,
        request: &ClearedRequest,
        tell: bool,
    ) -> Result<WriterReply, WriterError> {
        let key = self.api_keys.lock().unwrap().get(&kind).cloned();
        let base = match kind {
            WriterKind::OpenAI => (self.openai_url.lock().unwrap().clone())
                .unwrap_or_else(|| http_writer::OPENAI_URL.into()),
            _ => self.api_url.clone(),
        };
        let timeout = request.timeout();
        let reply = http_writer::complete(kind, &base, key.as_deref(), request);
        match &reply {
            Ok(_) if tell => self.availability.worked(),
            // A call kept short on purpose (the risk judge) timing out is no fault of the writer.
            Err(error)
                if tell && (error.kind != FailureKind::Timeout || timeout >= kind.timeout()) =>
            {
                self.availability.failed(error);
            }
            _ => {}
        }
        reply
    }

    /// What the writer that writes now answered `request`, or why the call gave nothing: the secret check failed, or the call
    /// did not start, exited with an error, printed nothing, or ran past its timeout, which stops a program and every
    /// process it started, all in its own process group (danielrispler/Falinks#434, decision 30).
    fn text(&self, request: Result<WriterRequest, CheckFailed>) -> Result<Written, CallError> {
        let request = request.and_then(|request| request.clear());
        let reply = self.complete_checked(request)?;
        Ok(Written {
            text: reply.text,
            removed: reply.removed,
        })
    }

    /// The writer whose program `command` runs.
    fn built_for(&self, command: &Command) -> WriterKind {
        WriterKind::ALL
            .into_iter()
            .filter(|&kind| kind != WriterKind::Claude && !kind.http())
            .find(|&kind| command.get_program() == self.program_of(kind).0.as_os_str())
            .unwrap_or(WriterKind::Claude)
    }

    /// Nothing, or why no call runs: summaries are off until a writer passes Test. Being off is no failure notice.
    fn on_or(&self, kind: WriterKind) -> Result<(), WriterError> {
        if self.on.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err(WriterError::new(
                FailureKind::Other,
                kind,
                "(summaries are off until a writer passes Test)",
            ))
        }
    }

    /// A run, read into the contract: its reply, or a typed failure.
    fn call(
        &self,
        timeout: Duration,
        run: (Command, String),
        schema: bool,
    ) -> Result<WriterReply, WriterError> {
        // The writer the command was built for, not the one set now: the settings may switch between the two.
        let kind = self.built_for(&run.0);
        self.call_as(kind, timeout, run, schema, true)
    }

    /// `call` for writer `kind`; `tell`: its failure or success changes the notice.
    fn call_as(
        &self,
        kind: WriterKind,
        timeout: Duration,
        run: (Command, String),
        schema: bool,
        tell: bool,
    ) -> Result<WriterReply, WriterError> {
        self.call_running(kind, timeout, run, schema, tell, run_until_with_input)
    }

    /// `call_as`, with the command run by `run`.
    fn call_running(
        &self,
        kind: WriterKind,
        timeout: Duration,
        (mut command, prompt): (Command, String),
        schema: bool,
        tell: bool,
        mut run: impl FnMut(&mut Command, &[u8], Duration) -> Result<Output, RunError>,
    ) -> Result<WriterReply, WriterError> {
        self.refuse(kind, tell)?;
        let tell_failed = |error: &WriterError| {
            if tell {
                self.availability.failed(error);
            }
        };
        let timeout = stop_after(kind, timeout);
        let timed_out = || {
            let error = WriterError::new(
                FailureKind::Timeout,
                kind,
                format!("(ran past {timeout:?})"),
            );
            // A call kept short on purpose (the risk judge) timing out is no fault of the writer.
            if timeout >= kind.timeout() {
                tell_failed(&error);
            }
            error
        };
        let output = match run(&mut command, prompt.as_bytes(), timeout) {
            Ok(output) | Err(RunError::Failed(output)) => output,
            Err(RunError::TimedOut(_)) => return Err(timed_out()),
            Err(RunError::Start(e)) => {
                let error = WriterError::not_started(kind, &e);
                tell_failed(&error);
                return Err(error);
            }
        };
        let (status, out) = (output.status, output.stdout);
        // Only a writer that says why it failed on standard error has that read as part of its reply; another's
        // goes where it went before, to plotkeeper's own.
        let err = if kind.fails_on_stderr() {
            output.stderr
        } else {
            let told = writer::told_on_stderr(kind, &output.stderr);
            std::io::stderr().write_all(&told).ok();
            Vec::new()
        };
        let reply = writer::read_reply_and_stderr(
            kind,
            schema,
            status,
            &String::from_utf8_lossy(&out),
            &String::from_utf8_lossy(&err),
        );
        match &reply {
            Ok(_) if tell => self.availability.worked(),
            Ok(_) => {}
            Err(error) => tell_failed(error),
        }
        reply
    }
}

impl CardWriter for ClaudeWriter {
    fn use_writer(&self, kind: WriterKind) {
        *self.kind.lock().unwrap() = kind;
    }

    fn summaries_on(&self, on: bool) {
        self.on.store(on, Ordering::Release);
    }

    fn use_key(&self, kind: WriterKind, key: Option<String>) {
        let mut keys = self.api_keys.lock().unwrap();
        match key {
            Some(key) => keys.insert(kind, key),
            None => keys.remove(&kind),
        };
    }

    fn use_base_url(&self, url: Option<String>) {
        *self.openai_url.lock().unwrap() = url;
    }

    fn test(&self, kind: WriterKind, model: &str, effort: &str) -> Result<(), WriterError> {
        let request = WriterRequest {
            user: TEST_PROMPT.into(),
            model: (!model.is_empty()).then(|| model.into()),
            effort: Some(effort.into()),
            timeout: self.timeout.unwrap_or(kind.timeout()),
            ..WriterRequest::default()
        };
        let request = (request.clear()).map_err(|failed| WriterError::not_sent(kind, failed))?;
        let used = self.codex_locks.used();
        self.reply(kind, request, For::Test)?;
        if kind == WriterKind::Codex {
            self.codex_locks.passed(used);
        }
        Ok(())
    }

    fn goal(&self, prompts: &[&str]) -> Result<Written, CallError> {
        self.text(self.goal_request(prompts))
    }

    fn design(&self, sources: &[(String, String)]) -> Result<Written, CallError> {
        self.text(Ok(self.design_request(sources)))
    }

    fn ask(&self, item: &str, intentions: &[String], question: &str) -> Result<Written, CallError> {
        // A check that fails is told to the one who asked, not on the notice.
        let request = (self.ask_request(item, intentions, question)?).clear()?;
        let reply = self.complete_checked(Ok(request))?;
        Ok(Written {
            text: reply.text,
            removed: reply.removed,
        })
    }

    fn summarize(
        &self,
        setup: &SummarySetup,
        request: &SummaryRequest,
        earlier: &[TurnSummary],
    ) -> Result<Written, CallError> {
        self.text(self.summary_request(setup, request, earlier))
    }

    fn summarize_agent(
        &self,
        setup: &SummarySetup,
        prompt: &str,
        message: &str,
    ) -> Result<Written, CallError> {
        self.text(self.agent_summary_request(setup, prompt, message))
    }

    fn name(
        &self,
        setup: &SummarySetup,
        prompt: &str,
        response: Option<&str>,
        folder: &str,
    ) -> Result<Written, CallError> {
        self.text(self.name_request(setup, prompt, response, folder))
    }

    fn round(&self, setup: &SummarySetup, request: &RoundRequest) -> Result<Written, CallError> {
        self.round_reply(setup, request)
    }

    fn part_lines(
        &self,
        setup: &SummarySetup,
        request: &PartLinesRequest,
    ) -> Result<Written, CallError> {
        self.text(self.part_lines_request(setup, request))
    }

    fn ruled_out(
        &self,
        setup: &SummarySetup,
        request: &RuledOutRequest,
    ) -> Result<Written, CallError> {
        self.text(self.ruled_out_request(setup, request))
    }

    fn risk(&self, command: &str, folder: &str) -> Result<Risk, CallError> {
        ClaudeWriter::risk(self, command, folder)
    }
}

/// The most of a change the writer gets, and of a brief rewrite's input: 64 KiB. The lines that
/// matter fit, and a huge new file or log costs no more.
const MAX_CHANGE: usize = 64 << 10;

/// The least of the newest prompt a brief rewrite keeps, past `MAX_CHANGE` if it must: 4 KiB.
const MIN_PROMPT: usize = 4 << 10;

/// The explanation language, one paragraph in each of the writer's instructions below. A macro, as
/// `concat!` takes literals and no `const`.
macro_rules! explanation_language {
    () => {
        "Write in English, in plain words a developer new to this code follows. Wrap code, code terms, file paths \
         and commands in backticks."
    };
}
pub(crate) use explanation_language;

/// The writer's instructions for a session's Goal (danielrispler/plotkeeper#122): from Daniel's prompts
/// only, so it names what he wants done and not what the agent did.
const GOAL: &str = concat!(
    r#"You write the Goal of a coding agent's session, which the developer who runs it reads to resume the session: one or two short lines on the outcome he wants, such as "Show what the agent did on the rail from recorded facts", not a restatement of his first prompt and not what the agent did so far. When his later prompts changed the aim, the Goal follows the latest aim.

Answer from the input below: the developer's prompts, oldest first. Use only this input: do not use tools or read files.

"#,
    explanation_language!(),
    r#"

Reply with one JSON object and nothing else: {"goal": string}
"#
);

/// The writer's instructions for a session's "Design so far" (danielrispler/plotkeeper#123): from the turns' reasons
/// and the cards' summaries only, each line citing the id it came from.
const DESIGN: &str = concat!(
    r#"You write "Design so far" of a coding agent's session, which the developer who runs it reads to build his model of the program: at most five lines, each one design decision of this session with its reason, in one line of at most 25 words, such as "Anchor turn trees under a ref, because git gc would otherwise drop old hunks". Each line cites the id, in square brackets in the input, of the one line it comes from. A decision is a choice between ways to build the program, not a task done. Leave out what the input does not give a reason for. When the input holds no design decision, reply with an empty list.

Answer from the input below: each line is `[id] text`. Use only this input: do not use tools or read files.

"#,
    explanation_language!(),
    r#"

Reply with one JSON object and nothing else: {"design": [{"text": string, "cite": string}]}, where cite is an id exactly as in the input, without the brackets.
"#
);

/// The writer's instructions for "ask about this" (danielrispler/Falinks#461, decision 20): a side question on one item
/// of a session, which the session never sees.
const ASK: &str = concat!(
    r#"A developer watches a coding agent work and asks a side question about one item of its session: one of the agent's responses, one of its intentions (the last line of a response, which says what it does next and why, or the first line of a finished turn's final response, which says what it did), or a card that explains a change it made. The agent never sees the question or your answer. Answer so that he understands the agent's work.

Answer from the input below: the intentions of the item's turn, oldest first, the item itself with what the studio recorded about it, and the question. Use only this input: do not use tools or read files. Build the answer on the recorded facts, and call what you infer from them an inference. When the input does not answer the question, say so, and say what would.

"#,
    explanation_language!(),
    r#"

Reply with one JSON object and nothing else: {"answer": string}, the answer in at most three short paragraphs.
"#
);

#[cfg(test)]
mod reply_tests {
    use super::{once_more, read_object};

    /// The object is found in the bare reply and in one with words or a code fence around it; a reply with no `{ … }`
    /// in order says it holds none, and an object that does not read says why.
    #[test]
    fn read_object_finds_the_object_or_says_why_not() {
        // `Err(true)`: the object does not read; `Err(false)`: the reply holds none.
        let cases: [(&str, Result<i64, bool>); 5] = [
            ("{\"n\": 1}", Ok(1)),
            ("Sure:\n```json\n{\"n\": 2}\n```\nDone.", Ok(2)),
            ("} then {", Err(false)),
            ("no object at all", Err(false)),
            ("{\"n\": }", Err(true)),
        ];
        for (reply, want) in cases {
            let got = read_object::<serde_json::Value>(reply)
                .map(|v| v["n"].as_i64().unwrap_or_default())
                .map_err(|e| e.is_some());
            assert_eq!(got, want, "{reply}");
        }
    }

    #[test]
    fn a_first_result_that_can_stand_is_not_asked_again() {
        let mut asked = false;
        let got = once_more(
            Ok::<_, String>(1),
            |_| false,
            || {
                asked = true;
                Ok(2)
            },
            |second, _| second,
        );
        assert_eq!((got, asked), (Ok(1), false));
    }

    #[test]
    fn the_picked_result_stands_after_a_second_ask() {
        let keep_first_when_second_fails = once_more(
            Ok::<_, String>(1),
            |_| true,
            || Err("no".into()),
            Result::or,
        );
        assert_eq!(keep_first_when_second_fails, Ok(1));
        let second_stands = once_more(
            Err::<i32, _>("a".to_string()),
            |_| true,
            || Err("b".into()),
            |second, _| second,
        );
        assert_eq!(second_stands, Err("b".into()));
    }
}

/// The log's one line on what a request lost to the secret check.
pub fn log_removed(removed: &[Removed]) {
    if !removed.is_empty() {
        log::warn!("removed before sending to the writer: {}", counted(removed));
    }
}

/// How long a call of `kind` asked to stop after `asked` runs: never less than the writer's floor, so a logged-out
/// `agy` reports its login failure instead of being killed as a timeout.
fn stop_after(kind: WriterKind, asked: Duration) -> Duration {
    asked.max(kind.floor())
}

#[cfg(test)]
mod call_tests {
    use super::{WriterKind, stop_after};
    use std::time::Duration;

    /// A call is read by the writer its command was built for, even when the settings switch writers in between.
    #[test]
    fn a_call_is_read_by_the_writer_it_was_built_for() {
        use super::{CardWriter, ClaudeWriter};
        use studio_test_support::{Behaviour, fake};
        let dir = tempfile::tempdir().unwrap();
        let copilot = fake(
            dir.path(),
            "copilot",
            &Behaviour {
                stdout: r#"{"type":"assistant.message","data":{"content":"plain words"}}"#.into(),
                ..Default::default()
            },
        );
        let writer = ClaudeWriter::new(dir.path().join("claude"), dir.path().into())
            .with_copilot(copilot, dir.path().into())
            .with_kind(WriterKind::Copilot);

        let run = writer.goal_command(&["a prompt"]).unwrap();
        writer.use_writer(WriterKind::Claude);

        let reply = writer.call(writer.timeout(), run, false).unwrap();
        assert_eq!(reply.text, "plain words");
    }

    /// A writer that cannot run here is refused, Cursor even when it would answer: by Test, and by a call of the writer that
    /// writes now, which says so on the page.
    // @law: writer-has-no-tools
    #[test]
    fn writers_that_cannot_run_here_are_refused() {
        use super::{CardWriter, ClaudeWriter, FailureKind, WriterRequest};
        use std::sync::{Arc, Mutex};
        use studio_test_support::{Behaviour, fake, fake_codex};
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: nextest runs each test in its own process, so no other thread reads the environment. The scratch PATH
        // hides a `claude.exe` the machine has.
        unsafe { std::env::set_var("PATH", dir.path()) };
        let cursor = Behaviour {
            stdout: r#"{"type":"result","is_error":false,"result":"ok"}"#.into(),
            ..Default::default()
        };
        let cursor = fake(dir.path(), "agent", &cursor);
        for (kind, reason) in [
            (
                WriterKind::Claude,
                "Install Claude Code's native build (claude.exe).",
            ),
            (WriterKind::Cursor, "not on native Windows yet"),
        ] {
            let told = Arc::new(Mutex::new(None));
            let heard = told.clone();
            let mut writer = ClaudeWriter::new("claude".into(), dir.path().into())
                .with_cursor(cursor.clone(), dir.path().into())
                .with_kind(kind)
                .on_availability(move |notice| *heard.lock().unwrap() = notice);
            writer.native_windows = true;
            let error = writer.test(kind, "", "").unwrap_err();
            assert_eq!(error.kind, FailureKind::NotInstalled, "{kind:?}");
            assert_eq!(error.reason(), reason, "{kind:?}");
            let call = writer.complete(&WriterRequest::default()).unwrap_err();
            assert_eq!(call.reason(), reason, "{kind:?}");
            assert_eq!(
                told.lock().unwrap().clone(),
                Some(format!("Summaries are off: {reason}")),
                "{kind:?}"
            );
        }
        let mut writer = ClaudeWriter::new("claude".into(), dir.path().into());
        writer.native_windows = true;
        // agy, Codex and Copilot need no `claude.exe`.
        let agy = Behaviour {
            stdout: r#"{"status":"SUCCESS","response":"ok"}"#.into(),
            ..Default::default()
        };
        let agy = fake(dir.path(), "agy", &agy);
        let codex = Behaviour {
            stdout: r#"{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}"#
                .into(),
            ..Default::default()
        };
        let codex = fake_codex(dir.path(), "codex", &codex);
        let copilot = Behaviour {
            stdout: r#"{"type":"assistant.message","data":{"content":"ok"}}"#.into(),
            ..Default::default()
        };
        let copilot = fake(dir.path(), "copilot", &copilot);
        let writer = writer
            .with_agy(agy, dir.path().into())
            .with_codex(codex, dir.path().into())
            .with_copilot(copilot, dir.path().into());
        assert_eq!(writer.test(WriterKind::Agy, "", ""), Ok(()));
        assert_eq!(writer.test(WriterKind::Codex, "", ""), Ok(()));
        assert_eq!(writer.test(WriterKind::Copilot, "", ""), Ok(()));
    }

    /// A CLI installed while plotkeeper runs is listed as found in the settings, so its writer finds it too, with no
    /// restart.
    #[test]
    fn native_windows_finds_a_writer_installed_after_the_start() {
        use super::{CardWriter, ClaudeWriter, FailureKind};
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: nextest runs each test in its own process, so no other thread reads the environment.
        unsafe {
            std::env::set_var("PATH", dir.path());
            std::env::set_var("PATHEXT", ".EXE;.CMD");
        }
        let mut writer = ClaudeWriter::new("claude".into(), dir.path().into())
            .with_codex("codex".into(), dir.path().into());
        writer.native_windows = true;
        // npm's `codex` is a batch file, which Rust does not find by the bare name.
        for (kind, file) in [
            (WriterKind::Codex, "codex.CMD"),
            (WriterKind::Claude, "claude.exe"),
        ] {
            let test = || writer.test(kind, "", "").unwrap_err();
            assert_eq!(test().kind, FailureKind::NotInstalled, "{kind:?} before");

            let installed = dir.path().join(file);
            std::fs::write(&installed, "").unwrap();

            assert_eq!(writer.program_of(kind).0, installed, "{kind:?}");
            // The empty file cannot answer, so the call still fails, but as a program that is there.
            assert_ne!(test().kind, FailureKind::NotInstalled, "{kind:?} after");
        }
    }

    /// The risk judge's 15 seconds are too short for a logged-out `agy`, which waits a minute before it says so.
    #[test]
    fn a_short_call_of_agy_is_given_its_floor_and_claudes_is_kept() {
        let fifteen = Duration::from_secs(15);
        assert_eq!(
            stop_after(WriterKind::Agy, fifteen),
            WriterKind::Agy.floor()
        );
        assert_eq!(stop_after(WriterKind::Claude, fifteen), fifteen);
        let long = Duration::from_secs(180);
        assert_eq!(stop_after(WriterKind::Agy, long), long);
    }
}

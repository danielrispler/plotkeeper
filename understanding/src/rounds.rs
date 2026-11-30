//! Rounds (spec #967, "Extraction" and "Rounds and replies"): the questions a planning or triage turn's reply asks
//! Daniel, extracted by the summaries writer, each quote checked against the reply by code, and kept in the store per
//! session, with how each round was answered.

use crate::grounding::{bare, quoted};
use crate::{CardStore, CardWriter, SummarySetup};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Mutex;
use studio_core::RoundRequest;

/// One turn's questions, as the store keeps them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Round {
    pub session_id: String,
    /// The turn it was extracted from (`RoundRequest::id`).
    pub turn: String,
    #[serde(flatten)]
    pub status: RoundStatus,
    /// In the reply's order. Empty while it is extracting, and when it failed.
    #[serde(default)]
    pub questions: Vec<RoundQuestion>,
    /// Whether "Accept all recommendations" may answer it: no question's text or recommendation failed the check.
    #[serde(default)]
    pub accept_all: bool,
    /// How Daniel answered it, once he did.
    #[serde(default)]
    pub answer: Option<RoundAnswer>,
    /// The reply the page copied for him to paste, which his next prompt is compared with.
    #[serde(default)]
    pub copied: Option<String>,
    /// When it was asked for, in Unix milliseconds.
    pub added_at: u64,
}

/// Where a round stands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RoundStatus {
    /// The writer is reading the reply.
    Extracting,
    /// The writer gave no round; `reason` is one line on why.
    Failed { reason: String },
    /// Its questions wait for Daniel.
    Open,
    /// Daniel answered it (`Round::answer`).
    Answered,
    /// A later prompt or round closed it unanswered, or it asks nothing.
    Closed,
}

/// A question of a round: the agent's own words, quoted from its reply.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoundQuestion {
    /// The agent's own label, such as `Q6`; `None` when it gave none.
    #[serde(default)]
    pub label: Option<String>,
    pub question: String,
    /// The agent's recommended answer, quoted; `None` when it made none.
    #[serde(default)]
    pub recommendation: Option<String>,
    /// The options that passed the check.
    #[serde(default)]
    pub options: Vec<RoundOption>,
    /// Its question or recommendation failed the check, so it is answered in the terminal.
    #[serde(default)]
    pub terminal: bool,
    /// How many of its options failed the check and were dropped.
    #[serde(default)]
    pub dropped: usize,
}

/// An option of a question: a short name and hint the writer wrote, and its full text quoted from the reply.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoundOption {
    pub name: String,
    pub hint: String,
    pub quote: String,
}

/// How a round was answered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoundAnswer {
    pub source: AnswerSource,
    /// One per question, in the round's order.
    #[serde(default)]
    pub picks: Vec<Pick>,
    /// The prompt's text, kept whole when the rules could not read it (`AnswerSource::TerminalRaw`).
    #[serde(default)]
    pub raw: Option<String>,
}

/// Where an answer came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AnswerSource {
    /// The page's form, sent or pasted.
    Form,
    /// A prompt typed in the terminal, read by the rules.
    TerminalRules,
    /// A prompt typed in the terminal that the rules could not read.
    TerminalRaw,
}

/// The answer to one question.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pick {
    /// The option at `option`, counting from 0.
    Option {
        option: usize,
    },
    /// The agent's recommendation.
    Recommended,
    /// Daniel's own words.
    Own {
        text: String,
    },
    Skipped,
}

impl Round {
    /// The round of `request`'s turn while the writer reads it, asked for at `at`.
    pub fn extracting(request: &RoundRequest, at: u64) -> Round {
        Round {
            session_id: request.session_id.clone(),
            turn: request.id.clone(),
            status: RoundStatus::Extracting,
            questions: Vec::new(),
            accept_all: false,
            answer: None,
            copied: None,
            added_at: at,
        }
    }
}

/// The round of `request`'s turn from `writer` at `setup`'s model and effort, its quotes checked against the turn's
/// reply, which `store` keeps in place of `round`, the one that was extracting. A reply with no round in it fails the
/// round with its reason, which also goes to `log`. The store is not locked while the writer runs.
pub fn write_round(
    store: &Mutex<CardStore>,
    writer: &(impl CardWriter + ?Sized),
    setup: &SummarySetup,
    request: &RoundRequest,
    mut round: Round,
    mut log: impl FnMut(String),
) -> Round {
    let read = writer
        .round(setup, request)
        .and_then(|reply| questions(&reply, &request.reply));
    round.status = match read {
        Ok(questions) => {
            round.accept_all = !questions.iter().any(|q| q.terminal);
            let status = if questions.is_empty() {
                RoundStatus::Closed
            } else {
                RoundStatus::Open
            };
            round.questions = questions;
            status
        }
        Err(reason) => {
            log(format!("no round on {}: {reason}", request.id));
            RoundStatus::Failed { reason }
        }
    };
    if let Err(e) = store.lock().unwrap().put_round(round.clone()) {
        log(format!("save the round of {}: {e}", request.id));
    }
    round
}

/// The questions in a writer's `reply`, which must hold one JSON object with a `questions` list, each quote checked
/// against `message`: an option not in it is dropped, and a question or recommendation not in it marks its question
/// answered in the terminal. A question with no text is left out.
fn questions(reply: &str, message: &str) -> Result<Vec<RoundQuestion>, String> {
    let head: String = reply.chars().take(300).collect();
    let value: Value = crate::read_object(reply).map_err(|e| match e {
        Some(e) => format!("the round reply does not parse ({e}): {head:?}"),
        None => format!("the round reply holds no JSON object: {head:?}"),
    })?;
    let list = (value["questions"].as_array())
        .ok_or_else(|| format!("the round reply holds no questions: {head:?}"))?;
    let message = bare(message);
    let text = |value: &Value| {
        let text = value.as_str().map(str::trim).unwrap_or_default();
        (!text.is_empty()).then(|| text.to_owned())
    };
    let questions = list.iter().filter_map(|item| {
        let question = text(&item["question"])?;
        let recommendation = text(&item["recommendation"]);
        let all = item["options"].as_array().into_iter().flatten();
        let (options, failed): (Vec<_>, Vec<_>) = all
            .map(|option| RoundOption {
                name: text(&option["name"]).unwrap_or_default(),
                hint: text(&option["hint"]).unwrap_or_default(),
                quote: text(&option["quote"]).unwrap_or_default(),
            })
            .partition(|option| quoted(&option.quote, &message));
        let terminal = !quoted(&question, &message)
            || recommendation
                .as_deref()
                .is_some_and(|r| !quoted(r, &message));
        Some(RoundQuestion {
            label: text(&item["label"]),
            question,
            recommendation,
            options,
            terminal,
            dropped: failed.len(),
        })
    });
    Ok(questions.collect())
}

//! Rounds (spec #967, "Extraction" and "Rounds and replies"): the questions a planning or triage turn's reply asks
//! Daniel, extracted by the summaries writer, each quote checked against the reply by code, and kept in the store per
//! session, with how each round was answered.

use crate::grounding::{bare, quoted};
use crate::{
    CardStore, CardWriter, ClaudeWriter, MAX_CHANGE, SummarySetup, WriterRequest,
    explanation_language,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{process::Command, sync::Mutex};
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
    let kept = store.lock().unwrap().put_round(round.clone());
    if let Err(e) = kept {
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
        let question = text(&item["ask"])?;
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

impl ClaudeWriter {
    /// `round_request` as the process path runs it with the program that writes now.
    pub fn round_command(&self, setup: &SummarySetup, request: &RoundRequest) -> (Command, String) {
        self.build(&self.round_request(setup, request))
    }

    /// The writer's call for `request`'s round, at `setup`'s model and effort with the studio's own system prompt, on
    /// the turn's reply cut at `MAX_CHANGE`, its reply held to `ROUND_SCHEMA` by a writer that takes one.
    pub fn round_request(&self, setup: &SummarySetup, request: &RoundRequest) -> WriterRequest {
        let reply = &request.reply[..request.reply.floor_char_boundary(MAX_CHANGE)];
        WriterRequest {
            schema: serde_json::from_str(ROUND_SCHEMA).ok(),
            ..self.request_with(
                Some(setup),
                Some(ROUND),
                &format!("The message:\n\n{reply}"),
            )
        }
    }

    /// What the writer that writes now answered `request`'s round, or one line for the log when the call failed: the
    /// object a writer held to the schema gave, else its text.
    pub(crate) fn round_reply(
        &self,
        setup: &SummarySetup,
        request: &RoundRequest,
    ) -> Result<String, String> {
        let reply = self
            .complete(&self.round_request(setup, request))
            .map_err(|e| e.to_string())?;
        Ok(reply.json.map_or(reply.text, |json| json.to_string()))
    }
}

/// The round writer's system prompt (spec #967, "Extraction"), which replaces Claude Code's own: quotes output, tuned
/// on the 44 turn ends of #931, where a recommendation read as a decision lost whole rounds.
const ROUND: &str = concat!(
    r#"You read the last message a coding agent wrote to its user during a planning or triage conversation, and list the questions in it that the agent is now waiting for the user to answer.

Rules:
- A question counts only if the agent asks the user to answer it now. Not: rhetorical questions, questions the agent will ask later, questions it answers itself, or a status report.
- A recommendation is the agent's proposal for an open question (often marked ➡️, "Recommended:" or "I recommend", and often worded as "Yes, (b)"). It is not a decision: the question stays open until the user answers it.
- What the user already settled in earlier messages, which this message only reports back (often under "Settled", "Decided" or "You chose"), is not a question.
- Copy every quote verbatim from the message: the exact characters, including markdown such as ** or backticks. Never paraphrase, shorten or fix wording. If you cannot quote it, leave it empty.
- Write each question's fields in this order. ask: the question's sentence or sentences, quoted. label: the agent's own label for the question exactly as written (such as "Q6" or "1."), or null if it has none. options: each answer option the agent lists for the question, or [] if it lists none. recommendation: the agent's recommended answer, quoted, or null if it gives none.
- Write each option's fields in this order. hint: what picking it means, in your own words, at most 5 words. name: a short name for it in your own words, at most 4 words. quote: the option's text, quoted.
- When the message asks the user nothing, the list is empty.

"#,
    explanation_language!(),
    r#"

Reply with one JSON object and nothing else:
{"questions": [{"ask": string, "label": string | null, "options": [{"hint": string, "name": string, "quote": string}], "recommendation": string | null}]}
"#
);

/// The schema of the round writer's reply, for a writer that takes one: `ROUND`'s object, every field required and none
/// added, as strict structured outputs need. Structured outputs writes an object's properties in the schema's order, and
/// a `serde_json::Value` sorts its keys, so the keys are named to sort in the order `ROUND` asks for them, and written in
/// it: held to another, Haiku closed a question early and wrote the rest of the round inside a string (#973's API run).
const ROUND_SCHEMA: &str = r#"{"type": "object", "additionalProperties": false, "required": ["questions"],
"properties": {"questions": {"type": "array", "items": {"type": "object", "additionalProperties": false,
  "required": ["ask", "label", "options", "recommendation"],
  "properties": {
    "ask": {"type": "string"},
    "label": {"anyOf": [{"type": "string"}, {"type": "null"}]},
    "options": {"type": "array", "items": {"type": "object", "additionalProperties": false,
      "required": ["hint", "name", "quote"],
      "properties": {"hint": {"type": "string"}, "name": {"type": "string"}, "quote": {"type": "string"}}}},
    "recommendation": {"anyOf": [{"type": "string"}, {"type": "null"}]}}}}}}"#;

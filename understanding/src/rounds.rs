//! Rounds (spec #967, "Extraction" and "Rounds and replies"): the questions a planning or triage turn's reply asks
//! Daniel, extracted by the summaries writer, each quote checked against the reply by code, and kept in the store per
//! session, with how each round was answered.

use crate::Mark;
use crate::grounding::{bare, quoted};
use crate::outgoing::{Clearing, as_sent};
use crate::{
    CallError, CardStore, CardWriter, CheckFailed, ClaudeWriter, MAX_CHANGE, SummarySetup,
    WriterRequest, Written, explanation_language,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{process::Command, sync::Mutex};
use studio_core::{RoundRequest, Session, prompt_text};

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
    /// The form's answers that made `copied`, which a prompt equal to it records.
    #[serde(default)]
    pub copied_form: Option<FormAnswers>,
    /// When it was asked for, in Unix milliseconds.
    pub added_at: u64,
    /// A wake-up's turn carried its questions to a newer round, which closed it (spec #998). A closed round, not a status
    /// of its own, so an older build still reads the store.
    #[serde(default)]
    pub joined: bool,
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

/// A question of a round: the agent's own words, quoted from its reply, and the writer's own short text about it (spec
/// #998, "Extraction"), empty in a round stored before it was kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoundQuestion {
    /// The agent's own label, such as `Q6`; `None` when it gave none.
    #[serde(default)]
    pub label: Option<String>,
    pub question: String,
    /// The part of the reply the question builds on, quoted (#1054), at most a few sentences; empty when the question
    /// stands alone, when its quote failed the check, and in a round stored before it was kept.
    #[serde(default)]
    pub context: String,
    /// A short title, at most 6 words.
    #[serde(default)]
    pub title: String,
    /// Its category: product, ux, workflow, technical, docs or scope.
    #[serde(default)]
    pub kind: String,
    /// Its dilemma, in one sentence.
    #[serde(default)]
    pub dilemma: String,
    /// One example, in the reply's terms.
    #[serde(default)]
    pub example: String,
    /// Why the recommended option, at most 12 words.
    #[serde(default)]
    pub why: String,
    /// A wake-up's turn added it to the round it joined (spec #998).
    #[serde(default)]
    pub added: bool,
    /// The agent's recommended answer, quoted; `None` when it made none.
    #[serde(default)]
    pub recommendation: Option<String>,
    /// The option the recommendation names, counting from 0 (`recommended_option`); `None` when it names none, or the
    /// round was stored before this was kept.
    #[serde(default)]
    pub recommended: Option<usize>,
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
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoundOption {
    pub name: String,
    pub hint: String,
    pub quote: String,
    /// What happens in the question's example when it is picked, the writer's words (spec #998); empty in a round stored
    /// before it was kept.
    #[serde(default)]
    pub outcome: String,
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
    /// The round's note, which the reply ends with.
    #[serde(default)]
    pub note: Option<String>,
}

/// What the page's form holds for a round: one pick per question, in the round's order (a missing one is skipped), and a
/// note.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FormAnswers {
    #[serde(default)]
    pub picks: Vec<Pick>,
    #[serde(default)]
    pub note: Option<String>,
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
            copied_form: None,
            added_at: at,
            joined: false,
        }
    }

    /// The reply `form` sends (spec #967, Q11): one line per answered question, its agent's label (`Q6: `) or else its
    /// position (`2. `) first; a picked option by its name, the recommendation by the name of the option it names or
    /// else in the agent's words, Daniel's own text as typed, newlines kept; a skipped question left out; the notes last, under
    /// their own `Notes: ` line, and nothing when empty.
    /// Send and Copy & Jump both send it.
    pub fn reply(&self, form: &FormAnswers) -> Result<String, String> {
        if form.picks.len() > self.questions.len() {
            return Err("The form has more answers than the round has questions".into());
        }
        let mut lines = Vec::new();
        for (at, (question, pick)) in self.questions.iter().zip(&form.picks).enumerate() {
            let answer = match pick {
                Pick::Skipped => continue,
                Pick::Own { text } if text.trim().is_empty() => continue,
                Pick::Own { text } => text.as_str(),
                Pick::Option { option } if question.options.len() <= *option => {
                    return Err(format!("Question {} has no option {option}", at + 1));
                }
                Pick::Recommended | Pick::Option { .. } => {
                    answered(question, pick).unwrap_or(RECOMMENDED)
                }
            };
            lines.push(format!("{}{answer}", key(question, at)));
        }
        lines.extend(
            form.note
                .as_deref()
                .filter(|n| !n.trim().is_empty())
                .map(|n| format!("{NOTES}{n}")),
        );
        Ok(lines.join("\n"))
    }
}

impl Round {
    /// The prompt that asks the agent for its recommendation on question `at` (#1054), which Send and Copy & Jump both
    /// send: it names the question by the agent's label, else its title, else its position, and says nothing else.
    pub fn follow_up(&self, at: usize) -> Result<String, String> {
        let question = self.questions.get(at).ok_or("No such question")?;
        let tagged = question
            .label
            .as_deref()
            .map(label)
            .filter(|l| !l.is_empty());
        let title = Some(question.title.trim()).filter(|t| !t.is_empty());
        let name =
            (tagged.or(title).map(str::to_owned)).unwrap_or_else(|| format!("question {}", at + 1));
        Ok(format!("{FOLLOW_UP}{name}?"))
    }
}

/// What the reply's notes start with.
const NOTES: &str = "Notes: ";

/// What a follow-up that asks for a recommendation starts with.
const FOLLOW_UP: &str = "What do you recommend for ";

/// Whether Daniel's prompt `text` is a follow-up from `Round::follow_up`: it asks for more and is not his answer, so
/// the round stays open (#1054).
fn is_follow_up(text: &str) -> bool {
    let text = normalised(text);
    text.starts_with(FOLLOW_UP) && text.ends_with('?') && !text.contains('\n')
}

/// What `pick`, an option or the recommendation, answers `question` with: an option by its name, the recommendation by
/// the name of the option it names or else in the agent's words; `None` for an option the question has not.
fn answered<'q>(question: &'q RoundQuestion, pick: &Pick) -> Option<&'q str> {
    match pick {
        Pick::Recommended => Some(
            match question.recommended.and_then(|i| question.options.get(i)) {
                Some(option) => &option.name,
                None => (question.recommendation.as_deref()).unwrap_or(RECOMMENDED),
            },
        ),
        Pick::Option { option } => question.options.get(*option).map(|o| o.name.as_str()),
        Pick::Own { .. } | Pick::Skipped => None,
    }
}

impl Round {
    /// Reads Daniel's prompt `text`, the first after it (spec #967, Q6 and Q17): the reply the page copied, once both
    /// are normalised (`normalised`), records the form's answers; else the rules read it, and what they can't read is
    /// kept raw and closes it. A prompt whose text is lost, as a saved state's are, closes it with no answer.
    fn read(&mut self, text: &str) {
        let copied = (self.copied.as_deref()).filter(|c| normalised(c) == normalised(text));
        let answer = match (copied, &self.copied_form) {
            _ if text.trim().is_empty() => None,
            (Some(_), Some(form)) => Some(RoundAnswer {
                source: AnswerSource::Form,
                picks: form.picks.clone(),
                raw: None,
                note: form.note.clone(),
            }),
            _ => Some(self.by_rules(prompt_text(text).trim())),
        };
        let read = answer
            .as_ref()
            .is_some_and(|a| a.source != AnswerSource::TerminalRaw);
        self.status = if read {
            RoundStatus::Answered
        } else {
            RoundStatus::Closed
        };
        self.answer = answer;
    }

    /// Q6's rules on a typed reply, with no model: "yes", "all" or "go with your recommendations" takes every
    /// recommendation; else each line that starts with a question's label (`Q6:`) or position (`2.`) answers it, and the
    /// lines after it, up to the next such line, go on its answer; text before the first is the note. A reply with no
    /// such line is kept raw.
    fn by_rules(&self, typed: &str) -> RoundAnswer {
        let answer = |source, picks, raw, note| RoundAnswer {
            source,
            picks,
            raw,
            note,
        };
        let all = typed.trim_end_matches(['.', '!']).to_lowercase();
        if ALL.contains(&all.as_str()) {
            let picks = vec![Pick::Recommended; self.questions.len()];
            return answer(AnswerSource::TerminalRules, picks, None, None);
        }
        let mut lines: Vec<Option<String>> = vec![None; self.questions.len()];
        let (mut current, mut note) = (None, Vec::new());
        for line in typed.lines() {
            match self.keyed(line) {
                Some((at, rest)) => {
                    lines[at] = Some(rest.to_owned());
                    current = Some(at);
                }
                None => match current.and_then(|at| lines[at].as_mut()) {
                    Some(text) => {
                        text.push('\n');
                        text.push_str(line);
                    }
                    None => note.push(line),
                },
            }
        }
        if current.is_none() {
            return answer(
                AnswerSource::TerminalRaw,
                Vec::new(),
                Some(typed.into()),
                None,
            );
        }
        let picks = (self.questions.iter().zip(lines))
            .map(|(question, line)| line.map_or(Pick::Skipped, |line| pick(question, line.trim())))
            .collect();
        let note = note.join("\n").trim().to_owned();
        let note = (!note.is_empty()).then_some(note);
        answer(AnswerSource::TerminalRules, picks, None, note)
    }

    /// The question `line` answers, by its label or position followed by `:`, `.` or `)`, and the rest of the line.
    fn keyed<'l>(&self, line: &'l str) -> Option<(usize, &'l str)> {
        let line = line.trim_start();
        self.questions
            .iter()
            .enumerate()
            .find_map(|(at, question)| {
                let key = key(question, at);
                let key = key.trim_end().trim_end_matches([':', '.']);
                let head = line.get(..key.len())?;
                let rest = line[key.len()..].strip_prefix([':', '.', ')'])?;
                head.eq_ignore_ascii_case(key)
                    .then(|| (at, rest.trim_start()))
            })
    }
}

/// What a typed reply says to take every recommendation, lower-cased and without its closing `.` or `!`.
const ALL: [&str; 4] = [
    "yes",
    "all",
    "go with your recommendations",
    "go with your recommendation",
];

/// The pick a typed line's `text` makes for `question`: an option by its name, the recommendation by its words, "yes"
/// or "recommended", nothing when empty, else Daniel's own words.
fn pick(question: &RoundQuestion, text: &str) -> Pick {
    if text.is_empty() {
        return Pick::Skipped;
    }
    let option = (question.options.iter()).position(|o| o.name.eq_ignore_ascii_case(text));
    if let Some(option) = option {
        return Pick::Option { option };
    }
    let said = text.trim_end_matches(['.', '!']).to_lowercase();
    let recommended = question.recommendation.as_deref().map(str::trim);
    if recommended == Some(text)
        || said == RECOMMENDED
        || (recommended.is_some() && ["yes", "recommended"].contains(&said.as_str()))
    {
        return Pick::Recommended;
    }
    Pick::Own { text: text.into() }
}

/// A prompt as the copied reply is compared with it: without its paste and Herdr tags, each line without its line end
/// and trailing whitespace, and the whole without its outer whitespace.
fn normalised(text: &str) -> String {
    let text = prompt_text(text);
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim().to_owned()
}

/// When the hook received the `Stop` of round turn `turn` (`RoundRequest::id`, `<session>@<ms>`).
fn turn_time(turn: &str) -> u64 {
    let at = turn.rsplit_once('@').and_then(|(_, at)| at.parse().ok());
    at.unwrap_or_default()
}

/// Reads each open round of `session` in `store` against Daniel's first prompt after its turn, when one has come, one
/// queued for the next turn included. A wake-up is not his answer and leaves the round open (spec #998): the turn it
/// opens joins its questions to it.
pub(crate) fn read_prompts(store: &mut CardStore, session: &Session) -> Result<(), String> {
    let rounds = store.rounds(&session.agent.id).iter();
    let open: Vec<Round> = rounds
        .filter(|r| r.status == RoundStatus::Open)
        .cloned()
        .collect();
    for mut round in open {
        let Some(prompt) = session.daniels_prompt_after(turn_time(&round.turn), is_follow_up)
        else {
            continue;
        };
        round.read(&prompt.text);
        let turn = round.turn.clone();
        (store.put_round(round)).map_err(|e| format!("save the round of {turn}: {e}"))?;
    }
    Ok(())
}

/// The open round of `session` that round `turn`'s turn joins (spec #998): the newest asked before it with no prompt of
/// Daniel's after it, so only wake-ups came since.
pub(crate) fn joining(store: &CardStore, session: &Session, turn: &str) -> Option<Round> {
    let before = turn_time(turn);
    // A follow-up asking for a recommendation counts here: the turn it opens asks anew, so its round replaces the open one
    // (#1054) rather than joining it as a wake-up's does.
    let answered =
        |round: &Round| (session.daniels_prompt_after(turn_time(&round.turn), |_| false)).is_some();
    (store.rounds(&session.agent.id).iter().rev())
        .filter(|r| r.status == RoundStatus::Open && turn_time(&r.turn) < before)
        .find(|r| !answered(r))
        .cloned()
}

/// `older`'s questions, then `newer`'s each in place of the one it repeats by label or text, else after them, marked
/// added (spec #998).
fn joined(older: &Round, newer: Vec<RoundQuestion>) -> Vec<RoundQuestion> {
    let mut questions = older.questions.clone();
    for question in newer {
        match questions.iter_mut().find(|q| repeats(q, &question)) {
            Some(carried) => {
                *carried = RoundQuestion {
                    added: carried.added,
                    ..question
                }
            }
            None => questions.push(RoundQuestion {
                added: true,
                ..question
            }),
        }
    }
    questions
}

/// `form`, copied on `older`, as the joined round's whose `questions` keep `older`'s in their places (spec #998, "Form
/// carry-over", as the page carries its form): an option, or the recommendation, by the name of the option it answered,
/// and the recommendation as itself while it says the same. A pick whose option is gone keeps the words the copied reply
/// sent for it, as Daniel's own, so the prompt he pastes it into records what it says.
fn carried(form: &FormAnswers, older: &Round, questions: &[RoundQuestion]) -> FormAnswers {
    let picks = (form.picks.iter().zip(&older.questions).zip(questions))
        .map(|((pick, was), now)| {
            let Some(words) = answered(was, pick) else {
                return pick.clone();
            };
            match now.options.iter().position(|o| o.name == words) {
                Some(at) if now.recommended == Some(at) => Pick::Recommended,
                Some(option) => Pick::Option { option },
                None if *pick == Pick::Recommended && answered(now, pick) == Some(words) => {
                    Pick::Recommended
                }
                None => Pick::Own { text: words.into() },
            }
        })
        .collect();
    FormAnswers {
        picks,
        note: form.note.clone(),
    }
}

/// Whether `newer` asks `older` again: the same label, or the same text with case and markdown set aside.
fn repeats(older: &RoundQuestion, newer: &RoundQuestion) -> bool {
    let labels = (older.label.as_deref().map(label)).zip(newer.label.as_deref().map(label));
    let text = |q: &RoundQuestion| bare(&q.question).to_lowercase();
    labels.is_some_and(|(a, b)| !a.is_empty() && a.eq_ignore_ascii_case(b))
        || text(older) == text(newer)
}

/// Closes each open round of `newer`'s session asked before it, unanswered: `newer` replaces it.
pub(crate) fn replace_open(store: &mut CardStore, newer: &Round) -> Result<(), String> {
    let older = (store.rounds(&newer.session_id).iter())
        .filter(|r| r.status == RoundStatus::Open && turn_time(&r.turn) < turn_time(&newer.turn));
    let older: Vec<Round> = older.cloned().collect();
    for mut round in older {
        round.status = RoundStatus::Closed;
        let turn = round.turn.clone();
        (store.put_round(round)).map_err(|e| format!("save the round of {turn}: {e}"))?;
    }
    Ok(())
}

/// Round `turn` of session `session` in `store` while it is open, or why not.
fn open_round(store: &CardStore, session: &str, turn: &str) -> Result<Round, String> {
    let round = (store.rounds(session).iter()).find(|r| r.turn == turn);
    match round {
        Some(round) if round.status == RoundStatus::Open => Ok(round.clone()),
        Some(_) => Err("This round is no longer open".into()),
        None => Err("No such round".into()),
    }
}

/// The reply `form` makes for open round `turn` of session `session`, kept in `store` as the one the page copied, so the
/// prompt Daniel pastes it into records the form's answers.
pub fn copy_reply(
    store: &mut CardStore,
    session: &str,
    turn: &str,
    form: &FormAnswers,
) -> Result<String, String> {
    let mut round = open_round(store, session, turn)?;
    let reply = round.reply(form)?;
    round.copied = Some(reply.clone());
    round.copied_form = Some(form.clone());
    store
        .put_round(round)
        .map_err(|e| format!("save the round: {e}"))?;
    Ok(reply)
}

/// Records open round `turn` of session `session` in `store` answered by `form` (source: form), as Send does once
/// `hc send` succeeded. A round the sent prompt already recorded by the form is left as it is.
pub fn answer_by_form(
    store: &mut CardStore,
    session: &str,
    turn: &str,
    form: &FormAnswers,
) -> Result<(), String> {
    let mut round = match open_round(store, session, turn) {
        Ok(round) => round,
        Err(_)
            if store
                .rounds(session)
                .iter()
                .any(|r| r.turn == turn && by_form(r)) =>
        {
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    round.status = RoundStatus::Answered;
    round.answer = Some(RoundAnswer {
        source: AnswerSource::Form,
        picks: form.picks.clone(),
        raw: None,
        note: form.note.clone(),
    });
    store
        .put_round(round)
        .map_err(|e| format!("save the round: {e}"))
}

/// Whether `round` is answered by the page's form.
fn by_form(round: &Round) -> bool {
    round
        .answer
        .as_ref()
        .is_some_and(|a| a.source == AnswerSource::Form)
}

/// How the reply names the recommendation of a question that has none in the agent's words.
const RECOMMENDED: &str = "your recommendation";

/// What a reply's line for `question`, at `at` in its round, starts with: its label and `: `, or else its position and
/// `. `.
fn key(question: &RoundQuestion, at: usize) -> String {
    match question.label.as_deref().map(label) {
        Some(label) => format!("{label}: "),
        None => format!("{}. ", at + 1),
    }
}

/// An agent's label without the `:` or `.` it may end in, as `1.`.
fn label(label: &str) -> &str {
    label.trim().trim_end_matches([':', '.'])
}

/// The round of `request`'s turn from `writer` at `setup`'s model and effort, its quotes checked against the turn's
/// reply, which `store` keeps in place of `round`, the one that was extracting. A reply with no round in it fails the
/// round with its reason, which also goes to `log`. The store is not locked while the writer runs.
///
/// A wake-up's turn joins the open round `joining` (spec #998): its round holds that round's questions and its own new
/// ones, and `joining` is kept closed as joined. With no new question, an empty reply (which asks for no round, so the
/// writer is not called) or a failed writer, it holds that round's questions alone. `joining` is read again once the
/// writer is done, so a Copy on it meanwhile goes with its questions, and a Send or prompt that answered it meanwhile
/// leaves it as it is, unjoined.
#[allow(
    clippy::too_many_arguments,
    reason = "each is a thing of its own, and `since` must reach the write under the store's lock"
)]
pub fn write_round(
    store: &Mutex<CardStore>,
    writer: &(impl CardWriter + ?Sized),
    setup: &SummarySetup,
    request: &RoundRequest,
    mut round: Round,
    joining: Option<&Round>,
    since: Mark,
    mut log: impl FnMut(String),
) -> Option<Round> {
    let read = if request.reply.is_empty() {
        Ok(Vec::new())
    } else {
        (writer.round(setup, request))
            .and_then(|reply| Ok(questions(&reply.text, &as_sent(&request.reply))?))
    };
    let mut store = store.lock().unwrap();
    if store.forgot_since(&request.session_id, since) {
        return None;
    }
    let joining = joining.and_then(|older| {
        (store.rounds(&older.session_id).iter())
            .find(|r| r.turn == older.turn && r.status == RoundStatus::Open)
            .cloned()
    });
    let read = match (read, &joining) {
        (read, None) => read,
        (Ok(questions), Some(older)) => Ok(joined(older, questions)),
        (Err(reason), Some(older)) => {
            log(format!("no round on {}: {reason}", request.id));
            Ok(older.questions.clone())
        }
    };
    if let (Some(older), Ok(questions)) = (&joining, &read) {
        round.copied.clone_from(&older.copied);
        round.copied_form =
            (older.copied_form.as_ref()).map(|form| carried(form, older, questions));
    }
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
            let reason = reason.to_string();
            RoundStatus::Failed { reason }
        }
    };
    let older = joining.map(|older| Round {
        status: RoundStatus::Closed,
        joined: true,
        ..older
    });
    let kept = (older.into_iter().chain([round.clone()])).try_for_each(|r| store.put_round(r));
    drop(store);
    if let Err(e) = kept {
        log(format!("save the round of {}: {e}", request.id));
    }
    Some(round)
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
        let (kept, failed): (Vec<_>, Vec<_>) = all
            .map(|option| RoundOption {
                name: text(&option["name"]).unwrap_or_default(),
                hint: text(&option["hint"]).unwrap_or_default(),
                quote: text(&option["quote"]).unwrap_or_default(),
                outcome: text(&option["outcome"]).unwrap_or_default(),
            })
            .enumerate()
            .partition(|(_, option)| quoted(&option.quote, &message));
        // The writer's `recommends` counts its own list, so it is found among the options that were kept.
        let recommends = (item["recommends"].as_u64())
            .and_then(|at| kept.iter().position(|(i, _)| *i as u64 == at));
        let options: Vec<RoundOption> = kept.into_iter().map(|(_, option)| option).collect();
        let terminal = !quoted(&question, &message)
            || recommendation
                .as_deref()
                .is_some_and(|r| !quoted(r, &message));
        let recommended = recommends
            .or_else(|| (recommendation.as_deref()).and_then(|r| recommended_option(r, &options)));
        Some(RoundQuestion {
            label: text(&item["label"]),
            question,
            context: (text(&item["context"]).filter(|c| quoted(c, &message))).unwrap_or_default(),
            title: text(&item["title"]).unwrap_or_default(),
            kind: text(&item["kind"]).unwrap_or_default(),
            dilemma: text(&item["dilemma"]).unwrap_or_default(),
            example: text(&item["example"]).unwrap_or_default(),
            why: text(&item["why"]).unwrap_or_default(),
            recommendation,
            recommended,
            options,
            terminal,
            dropped: failed.len(),
            ..RoundQuestion::default()
        })
    });
    Ok(questions.collect())
}

/// The option `recommendation` names among `options`, the first that matches: the recommendation holds the option's
/// quote or name, or the quote holds the recommendation, word for word with case and markdown set aside; or it names the
/// option's `(b)` tag.
fn recommended_option(recommendation: &str, options: &[RoundOption]) -> Option<usize> {
    // Lower-cased words between single spaces, padded so a word-bounded `contains` matches whole words.
    let words = |text: &str| {
        let text = text.to_lowercase();
        let words = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty());
        let words: Vec<&str> = words.collect();
        (!words.is_empty()).then(|| format!(" {} ", words.join(" ")))
    };
    let said = words(recommendation)?;
    let lower = recommendation.to_lowercase();
    options.iter().position(|option| {
        let quote = words(&option.quote);
        let holds = quote
            .as_deref()
            .is_some_and(|q| said.contains(q) || q.contains(&said));
        let named = words(&option.name).is_some_and(|name| said.contains(&name));
        let tag = (option
            .quote
            .trim_start()
            .trim_start_matches('(')
            .split_once(')'))
        .map(|(tag, _)| tag)
        .filter(|tag| (1..=2).contains(&tag.len()) && tag.chars().all(char::is_alphanumeric));
        holds
            || named
            || tag.is_some_and(|tag| lower.contains(&format!("({})", tag.to_lowercase())))
    })
}

impl ClaudeWriter {
    /// `round_request` as the process path runs it with the program that writes now.
    pub fn round_command(
        &self,
        setup: &SummarySetup,
        request: &RoundRequest,
    ) -> Result<(Command, String), CheckFailed> {
        Ok(self.build(&self.round_request(setup, request)?.clear()?))
    }

    /// The writer's call for `request`'s round, at `setup`'s model and effort with the studio's own system prompt, on
    /// the turn's reply cut at `MAX_CHANGE`, its reply held to `ROUND_SCHEMA` by a writer that takes one.
    pub fn round_request(
        &self,
        setup: &SummarySetup,
        request: &RoundRequest,
    ) -> Result<WriterRequest, CheckFailed> {
        let mut clearing = Clearing::default();
        let reply = clearing.text(&request.reply)?;
        let reply = &reply[..reply.floor_char_boundary(MAX_CHANGE)];
        Ok(WriterRequest {
            schema: serde_json::from_str(ROUND_SCHEMA).ok(),
            removed: clearing.removed(),
            ..self.request_with(
                Some(setup),
                Some(ROUND),
                &format!("The message:\n\n{reply}"),
            )
        })
    }

    /// What the writer that writes now answered `request`'s round, or one line for the log when the call failed: the
    /// object a writer held to the schema gave, else its text.
    pub(crate) fn round_reply(
        &self,
        setup: &SummarySetup,
        request: &RoundRequest,
    ) -> Result<Written, CallError> {
        let request = self.round_request(setup, request);
        let reply = self.complete_checked(request.and_then(|request| request.clear()))?;
        Ok(Written {
            text: reply.json.map_or(reply.text, |json| json.to_string()),
            removed: reply.removed,
        })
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
- Write each question's fields in this order. ask: the question's sentence or sentences, quoted. context: the part of the message the question builds on, such as the proposal it asks about, quoted, at most three sentences, or "" if the question stands alone. dilemma: the choice the question puts, in one sentence of your own words, at most 20 words. example: one concrete example of the choice, one sentence, in the message's own terms. kind: product, ux, workflow, technical, docs or scope, whichever the question is about. label: the agent's own label for the question exactly as written (such as "Q6" or "1."), or null if it has none. options: each answer option the agent lists for the question, or [] if it lists none. recommendation: the agent's recommended answer, quoted, or null if it gives none. recommends: the position, from 0, in options of the option the agent recommends, or null if it recommends none or you cannot tell. title: a title for the question in your own words, at most 6 words. why: why the agent recommends that option, in your own words, at most 12 words, or "" if it recommends no option.
- Write each option's fields in this order. hint: what picking it means, in your own words, at most 5 words. name: a short name for it in your own words, one to three words, never four (such as "Keep it" or "Apply labels"). outcome: what happens in the question's example when it is picked, one sentence. quote: the option's text, quoted.
- When the message asks the user nothing, the list is empty.

"#,
    explanation_language!(),
    r#"

Reply with one JSON object and nothing else:
{"questions": [{"ask": string, "context": string, "dilemma": string, "example": string, "kind": string, "label": string | null, "options": [{"hint": string, "name": string, "outcome": string, "quote": string}], "recommendation": string | null, "recommends": number | null, "title": string, "why": string}]}
"#
);

/// The schema of the round writer's reply, for a writer that takes one: `ROUND`'s object, every field required and none
/// added, as strict structured outputs need. Structured outputs writes an object's properties in the schema's order, and
/// a `serde_json::Value` sorts its keys, so the keys are named to sort in the order `ROUND` asks for them, and written in
/// it: held to another, Haiku closed a question early and wrote the rest of the round inside a string (#973's API run).
const ROUND_SCHEMA: &str = r#"{"type": "object", "additionalProperties": false, "required": ["questions"],
"properties": {"questions": {"type": "array", "items": {"type": "object", "additionalProperties": false,
  "required": ["ask", "context", "dilemma", "example", "kind", "label", "options", "recommendation", "recommends", "title", "why"],
  "properties": {
    "ask": {"type": "string"},
    "context": {"type": "string"},
    "dilemma": {"type": "string"},
    "example": {"type": "string"},
    "kind": {"type": "string", "enum": ["product", "ux", "workflow", "technical", "docs", "scope"]},
    "label": {"anyOf": [{"type": "string"}, {"type": "null"}]},
    "options": {"type": "array", "items": {"type": "object", "additionalProperties": false,
      "required": ["hint", "name", "outcome", "quote"],
      "properties": {"hint": {"type": "string"}, "name": {"type": "string"}, "outcome": {"type": "string"},
        "quote": {"type": "string"}}}},
    "recommendation": {"anyOf": [{"type": "string"}, {"type": "null"}]},
    "recommends": {"anyOf": [{"type": "integer"}, {"type": "null"}]},
    "title": {"type": "string"},
    "why": {"type": "string"}}}}}}"#;

//! The card store (danielrispler/Falinks#328, module 6): the cards, Daniel's guesses and their records, and each
//! session's brief, on disk in the studio's data directory, so a restart neither loses nor re-asks
//! them.

use crate::risk::RiskView;
use crate::ruled_out::SessionNotes;
use crate::{Card, DesignLine, OpenItem, PartLine, Quiz, Removed, Round, RoundStatus, TurnSummary};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs, io,
    path::{Path, PathBuf},
};
use studio_core::{
    Answered, CardRequest, Decision, LiveFacts, SeenTurns, Session, Step, Stopped, Studio,
    SummaryRequest, answered,
};

/// A card in the store, with the change it explains and its base, and its record: when it was added,
/// when its quiz showed, Daniel's guess, his flag on the key, his rating and the longer explanation he
/// asked for. The card and its request go through serde whole, so fields added to them need no change here.
/// Times are Unix milliseconds; stores from before a time existed load it as `None`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredCard {
    pub request: CardRequest,
    pub card: Card,
    /// When the card reached the store, which places it in a week.
    #[serde(default)]
    pub added_at: Option<u64>,
    /// When the pane first drew its quiz in a visible window; `None` until then.
    #[serde(default)]
    pub shown_at: Option<u64>,
    /// Daniel's tap on the quiz; `None` while the card shows only its quiz.
    #[serde(default)]
    pub guess: Option<Guess>,
    /// Daniel flagged that the writer's key is wrong (danielrispler/Falinks#369, decision 13), from the quiz or from his
    /// rating: one record.
    #[serde(default)]
    pub key_wrong: bool,
    /// The writer's longer explanation, from Daniel's first "explain more" (danielrispler/Falinks#369, decision 15).
    #[serde(default)]
    pub more: Option<String>,
    /// Daniel's rating of the explanation (danielrispler/Falinks#369, decision 15); `None` until he rates it.
    #[serde(default)]
    pub rating: Option<Rating>,
    /// The result of the check whose start requested the card (danielrispler/Falinks#461, decision 15), which settles
    /// its guess; `None` while it runs, and on a card no check requested.
    #[serde(default)]
    pub check_result: Option<CheckResult>,
    /// What Daniel did with the quiz besides the pick (`guess`): a skip and the chips, each with its time
    /// (danielrispler/plotkeeper#120).
    #[serde(default)]
    pub taps: Vec<QuizTap>,
}

/// What a check's result says about the guess on its card: it passed, it failed, or its exit code
/// does not say (`CheckCard::passed`), so the guess is not counted.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckResult {
    Passed,
    Failed,
    NotCounted,
}

/// A turn summary in the store (danielrispler/Falinks#526), with the turn it is on and when it arrived. One stored before #1546 also
/// holds the turn's diff as `hunk`, which is not read, so the file's next write drops it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredSummary {
    pub request: SummaryRequest,
    pub summary: TurnSummary,
    pub added_at: u64,
    /// What Daniel did with the turn's own Quiz, each with its time (danielrispler/plotkeeper#120); a turn with a card has
    /// its taps on the card.
    #[serde(default)]
    pub taps: Vec<QuizTap>,
    /// The self-test's arm (danielrispler/plotkeeper#130), kept only on a turn with a Quiz that was written while the test ran;
    /// `None` is quiz-first.
    #[serde(default)]
    pub arm: Option<Arm>,
    /// What the turn's text lost to the secret check before the writer was sent it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<Removed>,
}

/// A turn's arm in the self-test (danielrispler/plotkeeper#130), retired in danielrispler/plotkeeper#348: the store only reads
/// the ones it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arm {
    QuizFirst,
    BodyOnly,
}

/// Where a confidence tap was made (danielrispler/plotkeeper#242): Home's learning slot, or the rail, which a tap stored before
/// the field existed reads as. The rail's taps are written without it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    #[default]
    Rail,
    Home,
}

impl Surface {
    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's `skip_serializing_if` passes the field by reference"
    )]
    fn is_rail(&self) -> bool {
        *self == Surface::Rail
    }
}

/// What Daniel does with a Quiz (danielrispler/plotkeeper#120): a pick, "Show the rest anyway" (a skip, which reveals as a pick
/// does), and the three chips under the revealed answer. The trial's two (danielrispler/plotkeeper#129): how sure he is
/// before the pick, and an optional line on why after it, which no model reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Tap {
    Pick {
        option: usize,
    },
    Confidence {
        sure: bool,
        #[serde(default, skip_serializing_if = "Surface::is_rail")]
        surface: Surface,
    },
    Why {
        text: String,
    },
    /// A retest's first showing, and the first hunk opened on a turn (danielrispler/plotkeeper#130).
    Shown,
    Hunk,
    Skip,
    Understood,
    ExplainMore,
    KeyWrong,
    /// "Not now" (danielrispler/plotkeeper#240): Daniel set the Quiz aside from Home's learning slot. It is not an answer, and
    /// each tap is kept, one per day it was tapped.
    NotNow,
    /// A tap of a kind this build does not know, such as one a later build wrote: it reads, and counts as nothing, so a later
    /// tap kind never makes this build refuse the store.
    #[serde(other)]
    Unknown,
}

/// A tap and when, in Unix milliseconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuizTap {
    #[serde(flatten)]
    pub tap: Tap,
    pub at: u64,
}

/// A fresh Quiz on the decision of an earlier one, which Home offered a week after it (danielrispler/plotkeeper#129). Retests
/// are retired (danielrispler/plotkeeper#347): none is written or served now, and the store only reads the ones it holds.
/// `quiz` is `None` when the writer's replies broke the rules twice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Retest {
    /// `retest ` and the id of the Quiz it retests, `of`.
    pub id: String,
    pub of: String,
    pub session_id: String,
    pub added_at: u64,
    pub quiz: Option<Quiz>,
    #[serde(default)]
    pub taps: Vec<QuizTap>,
}

/// Daniel's rating of a card's explanation: a level and the reasons he picked. His fifth reason, "the
/// key is wrong", is `StoredCard::key_wrong`, the one record the quiz's flag also sets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rating {
    pub level: Level,
    pub reasons: Vec<Reason>,
}

/// A rating's three levels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Good,
    Fair,
    Poor,
}

/// A rating's short reasons, besides "the key is wrong".
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Unclear,
    Wrong,
    TooShallow,
    TooEasy,
}

/// Daniel's tap on a card's quiz, graded by the writer's key (danielrispler/Falinks#369, decision 13), or on a check's card
/// by the check's result (danielrispler/Falinks#461, decision 15).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Guess {
    /// The option he tapped, counting from 0.
    pub option: usize,
    /// Whether it is the key. On a check's card, whether it called the check's result: `None` until
    /// the result settles it, and for good when the result does not say (`StoredCard::check_result`).
    /// A store from before danielrispler/Falinks#476 holds a plain `true` or `false`, which loads as `Some`.
    pub right: Option<bool>,
    /// When, in Unix milliseconds.
    pub at: u64,
}

/// A session list row before the card store's part of its line, which `CardStore::row` adds: read from the session while
/// the core is locked, so that the store is locked only once the core is free.
pub struct Row {
    /// The session as the page gets it, which leaves its steps out.
    session: Value,
    id: String,
    /// Its latest `Stop`, which the store may have a card or a brief for; `None` while the session needs Daniel.
    stopped: Option<Stopped>,
    /// What the row says when the store and `stopped` have nothing.
    line: String,
}

impl Row {
    /// `session`'s row at `now`, in Unix milliseconds (danielrispler/Falinks#410, decision 27): while it needs Daniel, who
    /// asks and for how long; once its turn is over, the stopped line; after a wake-up with no step since, which worker
    /// returned; else its last step, else "No step yet".
    pub fn of(session: &Session, landed: bool, now: u64) -> Self {
        let step = match &session.agent.last_step {
            Some(Step {
                tool,
                detail: Some(detail),
                ..
            }) => format!("{tool} {detail}"),
            Some(step) => step.tool.clone(),
            None => "No step yet".into(),
        };
        let line = match &session.asker {
            Some(asker) => {
                let minutes = now.saturating_sub(asker.since) / 60_000;
                let waited = if minutes < 60 {
                    format!("{minutes}m")
                } else {
                    format!("{}h", minutes / 60)
                };
                let who = match &asker.agent {
                    None => step,
                    Some(id) => format!("{} asks", session.agent_name(id)),
                };
                format!("{who} · {waited}")
            }
            None => session.returned.clone().unwrap_or(step),
        };
        let mut wire = serde_json::to_value(session).expect("a session serializes");
        wire["landed"] = landed.into();
        Row {
            session: wire,
            id: session.agent.id.clone(),
            stopped: (session.stopped.clone()).filter(|_| session.asker.is_none()),
            line,
        }
    }
}

/// A session's or a worker's brief: its Goal, which a model writes from Daniel's prompts
/// (danielrispler/plotkeeper#122). A brief stored before the slots is prose in `text`, which shows
/// until the first Goal.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Brief {
    pub text: String,
    pub goal: Option<String>,
    /// How many prompts the Goal was written from, so that it is written again when one comes.
    pub goal_prompts: u32,
    /// "Design so far" (danielrispler/plotkeeper#123), and how many sources it was written from, so that it is
    /// written again when one came.
    pub design: Vec<DesignLine>,
    pub design_from: u32,
    /// Unused: kept so that the previous build, whose `Brief` requires it, can still read the file.
    #[serde(default)]
    pub updates: u32,
}

/// One session's brief, its decision history and its blocked commands' risk notes, which the session view shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SessionCards {
    /// A brief stored as prose, which shows while there is no Goal.
    pub brief: Option<String>,
    /// The Brief's slots (danielrispler/plotkeeper#122): the Goal, the answered questions and the
    /// computed Open lines, which the shell fills in (`open_items`).
    pub goal: Option<String>,
    pub answers: Vec<Answered>,
    pub open: Vec<OpenItem>,
    /// "Design so far": at most five decisions, each citing its turn or card.
    pub design: Vec<DesignLine>,
    /// Its decision history, oldest first (danielrispler/Falinks#461, decision 17).
    pub decisions: Vec<Decision>,
    /// What each blocked command's card shows of its risk note (danielrispler/plotkeeper#298), which the shell joins
    /// to the cards when it reads them (`RiskNotes::views`); empty in a worker's own view.
    pub risk_notes: Vec<RiskView>,
    /// The note of each Bash decision in the history, by the decision's call, for the window to compare with its time
    /// (danielrispler/plotkeeper#299); the stored decision holds none.
    pub decision_notes: Vec<RiskView>,
}

/// Now, in Unix milliseconds, as the store's records keep time.
pub use studio_workbench::clock::now_ms as millis;

/// The store's cards, and its briefs by session or worker, kept in memory and written to their files on each
/// change: the briefs to `briefs.json` beside the cards (danielrispler/Falinks#369, decision 17).
// shortcut: rewrites the whole file on each change, which suits a few cards a day; switch to
// appended lines if it grows to thousands of cards.
pub struct CardStore {
    forgotten: Forgotten,
    path: PathBuf,
    cards: Vec<StoredCard>,
    briefs: BTreeMap<String, Brief>,
    /// What the live app learned that the event log does not hold, in `live-facts.json` beside the
    /// cards (danielrispler/Falinks#434, decision 37).
    facts: LiveFacts,
    /// Each session's decision history, by its row's id, in `decisions.json` beside the cards (danielrispler/Falinks#461,
    /// decision 17).
    decisions: BTreeMap<String, Vec<Decision>>,
    /// The turn summaries, oldest first, in `summaries.json` beside the cards (danielrispler/Falinks#526).
    summaries: Vec<StoredSummary>,
    /// The subagent summaries, by subagent id, in `agent-summaries.json` beside the cards (danielrispler/Falinks#535).
    agent_summaries: BTreeMap<String, String>,
    /// The retests, in `retests.json` beside the cards (danielrispler/plotkeeper#129).
    retests: Vec<Retest>,
    /// Each session's rounds, oldest first, by its row's id, in `rounds.json` beside the cards (spec #967).
    rounds: BTreeMap<String, Vec<Round>>,
    /// Each session's behaviour lines, one per part, by its row's id, in `part-lines.json` beside the cards (spec #1019).
    part_lines: BTreeMap<String, Vec<PartLine>>,
    /// Each session's ruled-out notes, with its project and the turns distilled, by its row's id, in `ruled-out.json` beside the cards
    /// (spec #1134).
    ruled_out: BTreeMap<String, SessionNotes>,
    /// The files that did not parse at open, by where they were moved aside (`read`), oldest first.
    moved: Vec<PathBuf>,
    /// Rises on every change, briefs included, so the shell sends the cards only when it moves.
    revision: u64,
}

/// The files that hold entries of a session: `CardStore::forget` empties each of them of it, and `RiskNotes::forget` the risk notes.
pub const SESSION_STORES: [&str; 10] = [
    "agent-summaries.json",
    "briefs.json",
    "decisions.json",
    "live-facts.json",
    "part-lines.json",
    "retests.json",
    "risk-notes.json",
    "rounds.json",
    "ruled-out.json",
    "summaries.json",
];

/// A moment among the forgets of one store: whoever asks for a write takes one first, and what it asked for is dropped
/// for an id forgotten since (spec #1521, "Late results"). A session that comes back under a forgotten id is written as
/// any other. The default is from before every forget.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mark(u64);

/// The ids a store forgot in this run of the app, each with how many forgets came before its latest. In memory only:
/// no job outlives the run.
#[derive(Default)]
pub(crate) struct Forgotten {
    count: u64,
    last: HashMap<String, u64>,
}

impl Forgotten {
    pub(crate) fn mark(&self) -> Mark {
        Mark(self.count)
    }

    pub(crate) fn add(&mut self, ids: &BTreeSet<String>) {
        self.count += 1;
        self.last
            .extend(ids.iter().map(|id| (id.clone(), self.count)));
    }

    pub(crate) fn since(&self, id: &str, mark: Mark) -> bool {
        self.last.get(id).is_some_and(|at| *at > mark.0)
    }
}

/// The JSON file at `path`, or the default when it is missing (#908, "Corrupt store"). One whose parse fails on its syntax or
/// ends early, as a crash or a full disk leaves it, reads as the default and is added to `broken`, for the open to move aside,
/// so the start goes on. One that is JSON but not of this build's types, as a newer plotkeeper may write it, is an error, so
/// it is never overwritten, and so is one that fails to read.
fn read<T: Default + for<'de> Deserialize<'de>>(
    path: &Path,
    broken: &mut Vec<PathBuf>,
) -> io::Result<T> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e),
    };
    match serde_json::from_slice(&bytes) {
        Ok(value) => Ok(value),
        Err(e) if e.is_syntax() || e.is_eof() => {
            broken.push(path.to_path_buf());
            Ok(T::default())
        }
        Err(e) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{}: {e}; a newer plotkeeper may have written it, so it is left as it is",
                path.display()
            ),
        )),
    }
}

/// Renames `path` beside itself to `<name>.unreadable-<unix ms>.json`, never over a file already there, and returns where.
fn move_aside(path: &Path) -> io::Result<PathBuf> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut ms = millis();
    let aside = loop {
        let aside = path.with_file_name(format!("{name}.unreadable-{ms}.json"));
        if !aside.exists() {
            break aside;
        }
        ms += 1;
    };
    fs::rename(path, &aside)?;
    Ok(aside)
}

impl CardStore {
    /// Reads the store at `path`, and the briefs beside it. A missing store is empty, and so is one that did not parse, which is
    /// moved aside (`moved_aside`) once every file has read, so an open that fails moves nothing.
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let mut broken = Vec::new();
        let cards = read(&path, &mut broken)?;
        let beside = |name| path.with_file_name(name);
        let briefs = read(&beside("briefs.json"), &mut broken)?;
        let facts = read(&beside("live-facts.json"), &mut broken)?;
        let decisions = read(&beside("decisions.json"), &mut broken)?;
        let summaries = read(&beside("summaries.json"), &mut broken)?;
        // A cache: a corrupt file costs the summaries again, never the studio's start, and is overwritten, not moved aside.
        let agent_summaries = fs::read(beside("agent-summaries.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let retests = read(&beside("retests.json"), &mut broken)?;
        let mut rounds: BTreeMap<String, Vec<Round>> = read(&beside("rounds.json"), &mut broken)?;
        // No job is left to end a round that was extracting when plotkeeper stopped.
        for round in rounds.values_mut().flatten() {
            if round.status == RoundStatus::Extracting {
                round.status = RoundStatus::Failed {
                    reason: "plotkeeper stopped before the round was read".into(),
                };
            }
        }
        let part_lines = read(&beside("part-lines.json"), &mut broken)?;
        let ruled_out = read(&beside("ruled-out.json"), &mut broken)?;
        let moved = broken
            .iter()
            .map(|path| move_aside(path))
            .collect::<io::Result<_>>()?;
        Ok(CardStore {
            forgotten: Forgotten::default(),
            path,
            moved,
            retests,
            rounds,
            part_lines,
            ruled_out,
            cards,
            briefs,
            facts,
            decisions,
            summaries,
            agent_summaries,
            revision: 0,
        })
    }

    /// Reads the store the app keeps beside the event log `log`, in the studio's data directory. The
    /// store from before cards covered a prompt's whole change (danielrispler/Falinks#369, decision 17) is moved aside to
    /// `cards-v1.json` on first start, and never over one already there.
    pub fn open_beside(log: &Path) -> io::Result<Self> {
        let (old, aside) = (
            log.with_file_name("cards.json"),
            log.with_file_name("cards-v1.json"),
        );
        if old.exists() && !aside.exists() {
            fs::rename(old, aside)?;
        }
        Self::open(log.with_file_name("cards-v2.json"))
    }

    /// The store files that did not parse at open, each moved aside under its new name, oldest first.
    pub fn moved_aside(&self) -> &[PathBuf] {
        &self.moved
    }

    /// A number that every change to the cards or the briefs raises.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Now, among the store's forgets.
    pub fn mark(&self) -> Mark {
        self.forgotten.mark()
    }

    /// Whether `id` was forgotten after `mark` was taken: what was asked for then is not to be written.
    pub fn forgot_since(&self, id: &str, mark: Mark) -> bool {
        self.forgotten.since(id, mark)
    }

    /// A turn's summary now waits for Daniel to open it: the revision rises, so that a window that
    /// asked for it before and got none asks again.
    pub fn waiting_summary(&mut self) {
        self.revision += 1;
    }

    /// The cards, oldest first.
    pub fn cards(&self) -> &[StoredCard] {
        &self.cards
    }

    /// The brief, decisions and risk-note slots of `owner`, a session's id, or a worker's for its own
    /// (danielrispler/Falinks#369, decision 11).
    pub fn session_cards(&self, owner: &str) -> SessionCards {
        let brief = self.brief(owner);
        let goal = brief.and_then(|brief| brief.goal.clone());
        let design = brief.map(|brief| brief.design.clone()).unwrap_or_default();
        let brief = brief
            .map(|brief| brief.text.clone())
            .filter(|text| !text.is_empty());
        // A session's history holds its workers' decisions; a worker's, its own.
        let decisions = self.decisions.iter().flat_map(|(session, kept)| {
            let its = move |d: &&Decision| session == owner || d.agent.as_deref() == Some(owner);
            kept.iter().filter(its)
        });
        let decisions: Vec<Decision> = decisions.cloned().collect();
        SessionCards {
            brief,
            goal,
            answers: answered(&decisions),
            open: Vec::new(),
            design,
            decisions,
            risk_notes: Vec::new(),
            decision_notes: Vec::new(),
        }
    }

    /// `row` as the page gets it: the session's fields, and its `line` (`Row::of`).
    pub fn row(&self, row: Row) -> Value {
        let stopped = row.stopped.and_then(|s| self.stopped_line(&row.id, &s));
        let mut session = row.session;
        session["line"] = stopped.unwrap_or(row.line).into();
        session
    }

    /// What session `id`'s row says while its turn is over, by `stopped` (danielrispler/Falinks#369, decision 19): the
    /// summary of the card on its `Stop`; the first line of the agent's last message until that card arrives; the brief's
    /// latest line when the `Stop` requested no card.
    fn stopped_line(&self, id: &str, stopped: &Stopped) -> Option<String> {
        let card = self
            .cards
            .iter()
            .find(|kept| kept.request.id == stopped.card);
        let summary = card.map(|kept| kept.card.summary.clone());
        let brief = self.brief(id).and_then(|b| b.text.lines().last());
        let pending = stopped.requested.then(|| stopped.message.clone()).flatten();
        let latest = pending.or(brief.map(Into::into));
        summary
            .filter(|s| !s.is_empty())
            .or(latest)
            .or_else(|| stopped.message.clone())
    }

    /// The brief of `owner`, a session's id or a worker's, `None` before its first update.
    pub fn brief(&self, owner: &str) -> Option<&Brief> {
        self.briefs.get(owner)
    }

    /// Sets `owner`'s "Design so far", written from `from` sources, and saves the briefs.
    pub fn set_design(
        &mut self,
        owner: &str,
        design: Vec<DesignLine>,
        from: u32,
    ) -> io::Result<()> {
        let brief = self.briefs.entry(owner.into()).or_default();
        brief.design = design;
        brief.design_from = from;
        self.revision += 1;
        write(&self.path.with_file_name("briefs.json"), &self.briefs)
    }

    /// Sets `owner`'s Goal, written from `prompts` prompts, and saves the briefs.
    pub fn set_goal(&mut self, owner: &str, goal: String, prompts: u32) -> io::Result<()> {
        let brief = self.briefs.entry(owner.into()).or_default();
        brief.goal = Some(goal);
        brief.goal_prompts = prompts;
        self.revision += 1;
        write(&self.path.with_file_name("briefs.json"), &self.briefs)
    }

    /// The retests the store holds, oldest first: none is written now (danielrispler/plotkeeper#347).
    pub fn retests(&self) -> &[Retest] {
        &self.retests
    }

    /// Keeps the decisions of session `session` (`Session::decisions`) not kept yet, by their call,
    /// and saves the history if any was new.
    pub fn keep_decisions(&mut self, session: &str, decisions: &[Decision]) -> io::Result<()> {
        let kept = self.decisions.entry(session.into()).or_default();
        let before = kept.len();
        for decision in decisions {
            if kept.iter().all(|k| k.call != decision.call) {
                kept.push(decision.clone());
            }
        }
        if kept.len() == before {
            return Ok(());
        }
        self.revision += 1;
        write(&self.path.with_file_name("decisions.json"), &self.decisions)
    }

    /// Keeps `summary` of `request`'s turn, whose text lost `removed` to the secret check, and saves the summaries.
    pub fn add_summary(
        &mut self,
        request: SummaryRequest,
        summary: TurnSummary,
        removed: Vec<Removed>,
    ) -> io::Result<()> {
        self.add_summary_at(request, summary, removed, millis())
    }

    /// `add_summary` at `at`, in Unix milliseconds.
    pub fn add_summary_at(
        &mut self,
        request: SummaryRequest,
        summary: TurnSummary,
        removed: Vec<Removed>,
        at: u64,
    ) -> io::Result<()> {
        self.summaries.push(StoredSummary {
            request,
            summary,
            added_at: at,
            taps: Vec::new(),
            arm: None,
            removed,
        });
        self.revision += 1;
        write(&self.path.with_file_name("summaries.json"), &self.summaries)
    }

    /// The turn summaries, oldest first.
    pub fn summaries(&self) -> &[StoredSummary] {
        &self.summaries
    }

    /// The summary of turn `id` (`SummaryRequest::id`), when it was written.
    pub fn turn_summary(&self, id: &str) -> Option<&StoredSummary> {
        self.summaries.iter().find(|kept| kept.request.id == id)
    }

    /// Keeps `summary` of subagent `id`, and saves the subagent summaries.
    pub fn add_agent_summary(&mut self, id: &str, summary: &str) -> io::Result<()> {
        self.agent_summaries.insert(id.into(), summary.into());
        write(
            &self.path.with_file_name("agent-summaries.json"),
            &self.agent_summaries,
        )
    }

    /// The summary of subagent `id`, when it was written.
    pub fn agent_summary(&self, id: &str) -> Option<&str> {
        self.agent_summaries.get(id).map(String::as_str)
    }

    /// Session `session`'s latest `n` summaries, oldest first.
    pub fn latest_summaries(&self, session: &str, n: usize) -> Vec<TurnSummary> {
        let its = self
            .summaries
            .iter()
            .filter(|kept| kept.request.session_id == session);
        let mut latest: Vec<TurnSummary> =
            its.rev().take(n).map(|kept| kept.summary.clone()).collect();
        latest.reverse();
        latest
    }

    /// Session `session`'s rounds, oldest first.
    pub fn rounds(&self, session: &str) -> &[Round] {
        self.rounds.get(session).map_or(&[], Vec::as_slice)
    }

    /// The sessions with a round that is open, which a prompt may answer.
    pub fn sessions_with_open_rounds(&self) -> Vec<String> {
        let open = |rounds: &&Vec<Round>| rounds.iter().any(|r| r.status == RoundStatus::Open);
        (self.rounds.iter())
            .filter(|(_, rounds)| open(rounds))
            .map(|(session, _)| session.clone())
            .collect()
    }

    /// Keeps `round` in place of its turn's, or after its session's others, and saves the rounds.
    pub fn put_round(&mut self, round: Round) -> io::Result<()> {
        let kept = self.rounds.entry(round.session_id.clone()).or_default();
        match kept.iter_mut().find(|k| k.turn == round.turn) {
            Some(same) => *same = round,
            None => kept.push(round),
        }
        self.revision += 1;
        write(&self.path.with_file_name("rounds.json"), &self.rounds)
    }

    /// Session `session`'s behaviour lines, one per part (spec #1019, "Behaviour lines").
    pub fn part_lines(&self, session: &str) -> &[PartLine] {
        self.part_lines.get(session).map_or(&[], Vec::as_slice)
    }

    /// Keeps `lines` of session `session`, each in place of its part's older line, and saves the behaviour lines.
    pub fn put_part_lines(&mut self, session: &str, lines: &[PartLine]) -> io::Result<()> {
        let kept = self.part_lines.entry(session.into()).or_default();
        for line in lines {
            match kept.iter_mut().find(|k| k.part == line.part) {
                Some(same) => *same = line.clone(),
                None => kept.push(line.clone()),
            }
        }
        self.revision += 1;
        write(
            &self.path.with_file_name("part-lines.json"),
            &self.part_lines,
        )
    }

    /// The ruled-out notes of every session, by its row's id (spec #1134).
    pub fn ruled_out(&self) -> &BTreeMap<String, SessionNotes> {
        &self.ruled_out
    }

    /// Applies `change` to session `session`'s ruled-out entry, made for `project` when it has none, and saves the notes; returns
    /// what `change` returns.
    pub fn update_ruled_out<T>(
        &mut self,
        session: &str,
        project: &str,
        change: impl FnOnce(&mut SessionNotes) -> T,
    ) -> io::Result<T> {
        let entry = self
            .ruled_out
            .entry(session.into())
            .or_insert_with(|| SessionNotes {
                project: project.into(),
                ..SessionNotes::default()
            });
        let changed = change(entry);
        self.revision += 1;
        write(&self.path.with_file_name("ruled-out.json"), &self.ruled_out)?;
        Ok(changed)
    }

    /// Dismisses ruled-out note `id` at `at`, or restores it with `None`, and saves the notes. Returns whether a note has that id.
    pub fn dismiss_note(&mut self, id: &str, at: Option<u64>) -> io::Result<bool> {
        let notes = self.ruled_out.values_mut().flat_map(|s| &mut s.notes);
        let Some(note) = notes.into_iter().find(|n| n.id == id) else {
            return Ok(false);
        };
        note.dismissed_at = at;
        self.revision += 1;
        write(&self.path.with_file_name("ruled-out.json"), &self.ruled_out)?;
        Ok(true)
    }

    /// Removes what the store keeps under one of `ids`, a session's and its subagents', from every file but the retired cards
    /// (spec #1521, decision 9), and writes the files that held any. The first write that fails ends it with its error: that
    /// file and those after it still hold the ids, in memory too, so a later call goes on from there. From the call on,
    /// what a job asked for before it writes nothing under the ids (`Mark`).
    ///
    /// Those of `ids` in `agent_elsewhere` are subagents of a session that stays, and keep the summary it shows of them.
    pub fn forget(
        &mut self,
        ids: &BTreeSet<String>,
        agent_elsewhere: &BTreeSet<String>,
    ) -> io::Result<()> {
        // Before the first write, so a failed one still drops the late results.
        self.forgotten.add(ids);
        let beside = |name| self.path.with_file_name(name);
        let revision = &mut self.revision;
        let mut count = |forgot: bool| *revision += u64::from(forgot);
        count(forget_keys(
            &beside("decisions.json"),
            &mut self.decisions,
            ids,
        )?);
        count(forget_items(
            &beside("summaries.json"),
            &mut self.summaries,
            |kept| ids.contains(&kept.request.session_id),
        )?);
        count(forget_items(
            &beside("retests.json"),
            &mut self.retests,
            |kept| ids.contains(&kept.session_id),
        )?);
        count(forget_keys(&beside("briefs.json"), &mut self.briefs, ids)?);
        count(forget_keys(
            &beside("agent-summaries.json"),
            &mut self.agent_summaries,
            &ids.difference(agent_elsewhere).cloned().collect(),
        )?);
        count(forget_keys(&beside("rounds.json"), &mut self.rounds, ids)?);
        count(forget_keys(
            &beside("ruled-out.json"),
            &mut self.ruled_out,
            ids,
        )?);
        count(forget_keys(
            &beside("part-lines.json"),
            &mut self.part_lines,
            ids,
        )?);
        self.forget_facts(ids)
    }

    /// `forget` for the live facts.
    fn forget_facts(&mut self, ids: &BTreeSet<String>) -> io::Result<()> {
        let mut left = self.facts.clone();
        left.promoted.retain(|id| !ids.contains(id));
        left.opened.retain(|id| !ids.contains(id));
        left.seen.retain(|id, _| !ids.contains(id));
        left.seen_at.retain(|id, _| !ids.contains(id));
        if left != self.facts {
            write(&self.path.with_file_name("live-facts.json"), &left)?;
            self.facts = left;
        }
        Ok(())
    }

    /// The live-only facts kept so far.
    pub fn facts(&self) -> &LiveFacts {
        &self.facts
    }

    /// Records that helper `id` became a worker (`Output::Promoted`), and saves the facts.
    pub fn promoted(&mut self, id: &str) -> io::Result<()> {
        if self.facts.promoted.insert(id.into()) {
            return self.save_facts();
        }
        Ok(())
    }

    /// Records that Daniel opened failed line `id` (`Studio::open`), and saves the facts.
    pub fn opened(&mut self, id: &str) -> io::Result<()> {
        if self.facts.opened.insert(id.into()) {
            return self.save_facts();
        }
        Ok(())
    }

    /// Records the turns of session `id` Daniel has seen (`Studio::see_session`,
    /// `Studio::mark_unseen`), and saves the facts.
    pub fn seen(&mut self, id: &str, turns: SeenTurns) -> io::Result<()> {
        let counted = self.facts.seen.insert(id.into(), turns.count);
        let dated = match turns.last_started_at {
            Some(at) => self.facts.seen_at.insert(id.into(), at),
            None => self.facts.seen_at.remove(id),
        };
        if (counted, dated) != (Some(turns.count), turns.last_started_at) {
            return self.save_facts();
        }
        Ok(())
    }

    /// Applies the live-only facts and the cards to `studio` after its replay (danielrispler/Falinks#434, decisions 37
    /// and 38), and saves the facts when it turned an older build's count of turns seen into a time (#1528).
    pub fn restore(&mut self, studio: &mut Studio) -> io::Result<()> {
        let requests: Vec<CardRequest> = self.cards.iter().map(|k| k.request.clone()).collect();
        self.converting(|facts| studio.restore(facts, &requests))
    }

    /// `restore` for `session` alone, one read back from its own file while plotkeeper runs (#1529). Applied again, it
    /// changes nothing.
    pub fn restore_session(&mut self, session: &mut Session) -> io::Result<()> {
        let ours = (self.cards.iter()).filter(|k| k.request.session_id == session.agent.id);
        let requests: Vec<CardRequest> = ours.map(|k| k.request.clone()).collect();
        self.converting(|facts| session.restore(facts, &requests))
    }

    /// Runs `restore` on the facts, and saves them when it gave a session's turns seen a time.
    fn converting(&mut self, restore: impl FnOnce(&mut LiveFacts)) -> io::Result<()> {
        let before = self.facts.seen_at.len();
        restore(&mut self.facts);
        if self.facts.seen_at.len() == before {
            return Ok(());
        }
        self.save_facts()
    }

    fn save_facts(&self) -> io::Result<()> {
        write(&self.path.with_file_name("live-facts.json"), &self.facts)
    }
}

/// Writes `value` as `path` by the workbench's atomic write, so an app that dies mid-write leaves the previous
/// file whole.
fn write(path: &Path, value: &impl Serialize) -> io::Result<()> {
    studio_workbench::write_atomic(path, &serde_json::to_vec(value)?)
}

/// Removes the entries of `kept` under one of `ids`, and writes the rest as `path` when there were any; returns whether there were.
/// `kept` changes only once the file has, so after a write that failed a later call finds the entries again.
pub(crate) fn forget_keys<T: Serialize>(
    path: &Path,
    kept: &mut BTreeMap<String, T>,
    ids: &BTreeSet<String>,
) -> io::Result<bool> {
    let left: BTreeMap<&String, &T> = kept.iter().filter(|(id, _)| !ids.contains(*id)).collect();
    if left.len() == kept.len() {
        return Ok(false);
    }
    write(path, &left)?;
    kept.retain(|id, _| !ids.contains(id));
    Ok(true)
}

/// `forget_keys` for a list, whose items `gone` tells.
fn forget_items<T: Serialize>(
    path: &Path,
    kept: &mut Vec<T>,
    gone: impl Fn(&T) -> bool,
) -> io::Result<bool> {
    let left: Vec<&T> = kept.iter().filter(|item| !gone(item)).collect();
    if left.len() == kept.len() {
        return Ok(false);
    }
    write(path, &left)?;
    kept.retain(|item| !gone(item));
    Ok(true)
}

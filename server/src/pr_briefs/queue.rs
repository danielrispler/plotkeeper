//! The briefs being written: the writer, the claims on each PR and the start's picks.

use super::{BriefInfo, BriefView, Did, JudgedBy, Seen, chapter_titles, store_of};
use crate::prs::Ready;
use crate::settings::{PrConsent, explains_alone, pr_consent, reviews_alone};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    sync::{Arc, Mutex},
};
use studio_understanding::pr_brief_check::Stage;
use studio_understanding::{
    ClaudeWriter, WriterKind,
    pr_brief::{BriefStore, BriefWriter, BriefsBy},
};

/// What opening a brief answers: the brief, or that it is being written (it comes through `map-landed`).
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Opened {
    Brief(Box<BriefView>),
    Writing { writing: bool },
}

pub type SharedWriter = Arc<dyn BriefWriter + Send + Sync>;

/// Where the briefs' writer comes from.
enum Writers {
    /// The programs found at the start, of which `prBriefs.writer` names one.
    Programs(Arc<ClaudeWriter>),
    /// A test's, in the chosen one's place; none for the checks' fake, which writes no brief.
    Given(Option<SharedWriter>),
}

/// The writer and the model of one whole write, taken together so a change of the setting never mixes two.
#[derive(Clone)]
pub struct Chosen {
    pub kind: WriterKind,
    pub writer: SharedWriter,
    pub model: String,
}

impl Chosen {
    /// Itself when a press named it, else what the press needs (`PrBriefs::chosen_as`).
    pub(super) fn named(self, named: WriterKind) -> Result<Self, String> {
        if self.kind == named {
            return Ok(self);
        }
        let (now, was) = (self.kind.agent(), named.agent());
        Err(format!(
            "another press: {now} writes explanations now, not {was}."
        ))
    }
}

/// A program and model that can write explanations, as the page lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BriefWriterRow {
    pub kind: WriterKind,
    /// The program's name, such as "Claude Code".
    pub name: &'static str,
    /// The company that gets the text; for Claude Code normally so.
    pub provider: &'static str,
    pub model: String,
    pub effort: String,
    pub found: bool,
}

/// Who writes PR explanations and part catch-ups (#1774): the one chosen (`by`, none when the settings name none that can), what
/// writing them needs when it is not there, and every choice.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BriefWriters {
    pub by: Option<BriefWriterRow>,
    /// Follows "need" or "needs" in a sentence; none when they can be written.
    pub needs: Option<String>,
    pub choices: Vec<BriefWriterRow>,
    /// Who checks a map's text by itself after an explanation, and so gets code too once a project says yes; none when nothing here can.
    pub reviewer: Option<Reviewer>,
}

/// The program behind Map text reviews, as the page names it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reviewer {
    pub kind: WriterKind,
    pub name: &'static str,
    pub provider: &'static str,
}

impl Reviewer {
    fn of(kind: WriterKind) -> Self {
        Self {
            kind,
            name: kind.agent(),
            provider: kind.provider(),
        }
    }
}

/// Who a write is for: written ahead by a lookup, or asked for by an open of Daniel's (spec #957), which the tray says.
#[derive(Debug, Clone, PartialEq)]
enum Claim {
    /// A lookup that may not write (no `claude`, or a project that is not "on"): nothing is said to be written (#1486).
    Looking,
    Ahead,
    /// Asked for by an open, which holds only while the project is "on".
    Asked,
    /// Asked for by a press on a button that says what is sent and to this writer, which holds whatever the project's answer.
    Pressed(WriterKind),
    Past(Stage),
    /// `refused`: why plotkeeper stopped it, when it did.
    Failed {
        refused: Option<String>,
    },
}

#[derive(Clone, Hash, PartialEq, Eq)]
enum Target {
    Open(u64),
    Past(String),
}

type AccountProbe = (
    std::time::Instant,
    Result<studio_understanding::pr_brief::GhAccounts, String>,
);
type Busy = HashMap<(String, Target), Claim>;

/// The shell's PR briefs: the writer, the "PR briefs" model, and what is being written.
pub struct PrBriefs {
    accounts: Mutex<Option<AccountProbe>>,
    pub(super) gh: std::sync::OnceLock<String>,
    writers: Writers,
    seen: Mutex<HashMap<String, Arc<Mutex<Seen>>>>,
    busy: Arc<Mutex<Busy>>,
    /// Which ready PRs the first lookup after start writes, and which wait to be opened.
    pub(super) startup: Mutex<Startup>,
}

/// At most this many ready PRs get their brief written at start (danielrispler/plotkeeper#334, port decision Q5): the newest head first,
/// among those whose head moved within `briefBackfill.hours`.
pub const START_BRIEFS: usize = 3;

/// What the lookups write at once, given that plotkeeper has just started: the ready PRs found at the first lookup of a project that
/// `gh pr list` answered, and with no brief of their head, are written only when their head moved within the catch-up window, newest
/// head first and no more than `START_BRIEFS`. That cap counts the rewrites of stale briefs too. The others are written (or
/// rewritten) when opened, and are looked at as usual after that. A PR that becomes ready later is written at once.
#[derive(Default)]
pub struct Startup {
    asked: HashSet<String>,
    /// Ready PRs the first lookup left for Daniel to open, per project.
    waiting: HashSet<(String, u64)>,
    /// The projects turned on before `gh pr list` first answered: the PRs that answer finds were open already.
    leaving: HashSet<String>,
}

impl Startup {
    /// `project` was turned on: its PRs that are open are left unwritten at their present heads (`PrBriefs::turned_on`), so none waits
    /// for its opening past its next push.
    fn turned_on(&mut self, project: &str) {
        self.waiting.retain(|(p, _)| p != project);
        if !self.asked.contains(project) {
            self.leaving.insert(project.to_string());
        }
    }

    /// Whether the PRs `gh pr list` has now answered with for `project` are to be left, as `turned_on` could not know them. Once.
    fn leaves(&mut self, project: &str) -> bool {
        let leaves = self.asked.contains(project) && self.leaving.remove(project);
        if leaves {
            self.waiting.retain(|(p, _)| p != project);
        }
        leaves
    }

    /// The numbers of `ready` (of `project`) this lookup may write. `answered`: `gh pr list` has answered for the project, so
    /// `ready` is what is really open. `head_ms` is when a PR's head commit was made, if known; `fresh` whether a brief of the
    /// PR's head is stored and not stale.
    #[allow(
        clippy::too_many_arguments,
        reason = "no type groups these inputs, and one made only for this call would be a new abstraction (#555)"
    )]
    pub fn allowed(
        &mut self,
        project: &str,
        answered: bool,
        ready: &[Ready],
        head_ms: &dyn Fn(&Ready) -> Option<u64>,
        now_ms: u64,
        window_ms: u64,
        fresh: &dyn Fn(&Ready) -> bool,
    ) -> Vec<u64> {
        // A PR that left the ready list and returns became ready while running: it is written at once, not left for opening. One
        // whose brief was written when opened is looked at as usual from then on.
        self.waiting
            .retain(|(p, n)| p != project || ready.iter().any(|r| r.number == *n && !fresh(r)));
        // Until `gh pr list` has answered, what is open is not known: the start waits for the first lookup that answered.
        if !answered && !self.asked.contains(project) {
            return vec![];
        }
        if self.asked.insert(project.to_string()) {
            let since = now_ms.saturating_sub(window_ms);
            let mut moved: Vec<(&Ready, u64)> = ready
                .iter()
                .filter(|r| !fresh(r))
                .filter_map(|r| Some((r, head_ms(r)?)))
                .filter(|(_, at)| *at >= since)
                .collect();
            // The newest head first; of two made together, the newer PR.
            moved.sort_by_key(|(r, at)| std::cmp::Reverse((*at, r.number)));
            let picked: Vec<u64> = moved
                .iter()
                .take(START_BRIEFS)
                .map(|(r, _)| r.number)
                .collect();
            for r in ready {
                if !fresh(r) && !picked.contains(&r.number) {
                    self.waiting.insert((project.to_string(), r.number));
                }
            }
        }
        ready
            .iter()
            .filter(|r| fresh(r) || !self.waiting.contains(&(project.to_string(), r.number)))
            .map(|r| r.number)
            .collect()
    }
}

impl PrBriefs {
    pub fn new(writer: Option<SharedWriter>) -> Self {
        Self::with(Writers::Given(writer))
    }

    /// The briefs `programs` write, by the settings' choice.
    pub fn of(programs: Arc<ClaudeWriter>) -> Self {
        Self::with(Writers::Programs(programs))
    }

    fn with(writers: Writers) -> Self {
        Self {
            writers,
            accounts: Default::default(),
            gh: Default::default(),
            seen: Mutex::default(),
            busy: Arc::default(),
            startup: Mutex::default(),
        }
    }

    pub(super) fn gh_path(&self) -> &str {
        self.gh.get_or_init(|| studio_workbench::gh_path().into())
    }

    /// Hold only the probe's own lock while asking, so concurrent panels share one query.
    pub fn past_story_gh(&self, project: String) -> Result<super::PastGh, String> {
        use std::time::{Duration, Instant};
        use studio_understanding::pr_brief::{CommitOnly, gh_accounts};
        let repo = std::path::Path::new(&project);
        let mut cache = self.accounts.lock().unwrap();
        let (_, status) = match cache.as_ref() {
            Some(hit) if hit.0.elapsed() < Duration::from_secs(60) => hit,
            _ => {
                let result = gh_accounts(repo, self.gh_path());
                cache.insert((Instant::now(), result))
            }
        };
        let account = status.as_ref().map_err(Clone::clone)?.account(repo)?;
        Ok(match account {
            Some(CommitOnly::NoGh) => super::PastGh::Missing,
            Some(_) => super::PastGh::Installed,
            None => super::PastGh::Account,
        })
    }

    /// Whether briefs can be written now.
    pub fn writes(&self) -> bool {
        self.chosen().is_ok()
    }

    /// The chosen writer, which has no tools, and its model, read from the settings now; part catch-ups (#391), pre-flight and
    /// Guard's sentence ask it too. Else what they need, as `BriefWriters::needs` says it: no other writer takes its place.
    pub fn chosen(&self) -> Result<Chosen, String> {
        let choice = crate::settings::brief_choice();
        if let Some(needs) = self.needs(&choice) {
            return Err(needs);
        }
        let writer = match (&self.writers, choice.writer) {
            (Writers::Given(Some(given)), _) => given.clone(),
            (Writers::Programs(programs), Some(kind)) => Arc::new(BriefsBy {
                writer: programs.clone(),
                kind,
                effort: choice.effort,
            }),
            _ => return Err("a writer".into()),
        };
        Ok(Chosen {
            kind: choice.writer.unwrap_or_default(),
            writer,
            model: choice.model,
        })
    }

    /// `chosen` for a press whose words named `named`: another one chosen since, by another tab or by hand, gets nothing until a press
    /// names it.
    pub fn chosen_as(&self, named: WriterKind) -> Result<Chosen, String> {
        self.chosen()?.named(named)
    }

    fn found(&self, kind: WriterKind) -> bool {
        match &self.writers {
            Writers::Programs(programs) => programs.found(kind),
            Writers::Given(given) => given.is_some() && !kind.brief_models().is_empty(),
        }
    }

    fn needs(&self, choice: &crate::settings::BriefChoice) -> Option<String> {
        let Some(kind) = choice.writer else {
            return Some(
                "another `prBriefs.writer` in settings.json, as this one does not write them."
                    .into(),
            );
        };
        let name = kind.agent();
        if !kind.briefs_with(&choice.model) {
            let model = &choice.model;
            return Some(format!(
                "another `prBriefs.model` in settings.json, as {name} does not write them with \"{model}\"."
            ));
        }
        let install = kind
            .install_words(cfg!(windows))
            .unwrap_or("Install it, then restart plotkeeper.");
        (!self.found(kind)).then(|| format!("{name}, which was not found. {install}"))
    }

    /// The chosen writer and every other the page offers, beside the `reviewer` of map text.
    pub fn writers(&self, reviewer: Option<WriterKind>) -> BriefWriters {
        let choice = crate::settings::brief_choice();
        let row = |kind: WriterKind, model: &str, effort: &str| BriefWriterRow {
            kind,
            name: kind.agent(),
            provider: kind.provider(),
            model: model.into(),
            effort: effort.into(),
            found: self.found(kind),
        };
        BriefWriters {
            by: choice
                .writer
                .map(|kind| row(kind, &choice.model, &choice.effort)),
            needs: self.needs(&choice),
            reviewer: reviewer.map(Reviewer::of),
            choices: (WriterKind::ALL.into_iter())
                .flat_map(|kind| kind.brief_models().iter().map(move |m| (kind, m)))
                .map(|(kind, m)| row(kind, m.model, m.effort))
                .collect(),
        }
    }

    /// Gives each ready PR its brief's state, for the tray.
    pub fn annotate(&self, project: &str, ready: &mut [Ready]) {
        let Some(store) = store_of(project) else {
            return;
        };
        let user = crate::map::state_file()
            .ok()
            .map(|file| crate::map::read_user(&file, project));
        self.annotate_with(project, &store, user.as_ref(), ready);
    }

    /// `annotate` with the store and Daniel's state in hand. It never waits on a write: `busy` and `seen` are held only to copy.
    pub(super) fn annotate_with(
        &self,
        project: &str,
        store: &BriefStore,
        user: Option<&crate::map::UserState>,
        ready: &mut [Ready],
    ) {
        let busy = self.busy.lock().unwrap().clone();
        let key = |pr: u64| (project.to_string(), Target::Open(pr));
        let seen = self.seen_of(project);
        let (quiet, failed) = {
            let seen = seen.lock().unwrap();
            (seen.quiet.clone(), seen.failed.clone())
        };
        // Read once, and only when a PR was found quiet.
        let judged_by = std::cell::OnceCell::new();
        let judged_by = || {
            judged_by.get_or_init(|| {
                user.map(|user| JudgedBy::now(project, user))
                    .unwrap_or_default()
            })
        };
        for pr in ready {
            let refused = seen.lock().unwrap().refused(pr.number, &pr.head);
            let latest = store.latest(pr.number);
            let claim = busy.get(&key(pr.number)).cloned();
            let writing = claim.as_ref().is_some_and(|c| *c != Claim::Looking);
            let asked = matches!(claim, Some(Claim::Asked | Claim::Pressed(_)));
            let failed = !writing && failed.get(&pr.number).is_some_and(|f| f.head == pr.head);
            let quiet = !writing
                && !failed
                && (quiet.get(&(pr.number, pr.head.clone()))).is_some_and(|by| by == judged_by());
            if latest.is_none() && !writing && !failed {
                if quiet {
                    pr.brief = Some(BriefInfo {
                        stale: false,
                        writing: false,
                        chapters: vec![],
                        quiet: true,
                        read: false,
                        chapters_read: vec![],
                        asked: false,
                        failed: false,
                        refused: None,
                        note: None,
                        since: None,
                        since_chapters: vec![],
                        short: false,
                    });
                }
                continue;
            }
            let chapters = latest
                .as_ref()
                .map(|b| chapter_titles(&b.brief))
                .unwrap_or_default();
            let story = store.since(pr.number, &pr.head).map(|(_, story)| story);
            pr.brief = Some(BriefInfo {
                stale: latest
                    .as_ref()
                    .is_some_and(|b| b.stale || b.head != pr.head),
                writing,
                chapters,
                // Counted at the stored brief's head, the brief Daniel can see.
                read: latest
                    .as_ref()
                    .zip(user)
                    .is_some_and(|(b, u)| crate::fog::fully_read_at(u, pr.number, &b.head)),
                chapters_read: chapters_read(
                    user,
                    pr.number,
                    latest.as_ref().map(|b| b.head.as_str()),
                ),
                asked,
                // With an older brief stored, nothing can replace it: the page says why and stops asking (#1485).
                quiet,
                failed,
                refused: refused.filter(|_| !writing),
                // An older brief a lookup left as it is, neither rewritten nor marked for it, has no such note (#1486).
                note: (latest.as_ref())
                    .is_none_or(|b| b.stale || b.head == pr.head)
                    .then(|| seen.lock().unwrap().note(pr.number, &pr.head))
                    .flatten(),
                since: story.as_ref().map(|story| story.brief.title.clone()),
                since_chapters: story
                    .as_ref()
                    .filter(|story| story.brief.chapters.len() > 1)
                    .map(|story| chapter_titles(&story.brief))
                    .unwrap_or_default(),
                short: latest.as_ref().is_some_and(|b| b.short),
            });
        }
    }

    /// Claims `pr` of `project` for a lookup, which writes ahead when it `writes`: `None` when the PR is claimed already. The claim ends
    /// when the guard drops, a panic of the write included, so a dead write never leaves the PR busy.
    pub(super) fn claim(&self, project: &str, pr: u64, writes: bool) -> Option<BusyGuard> {
        let claim = if writes { Claim::Ahead } else { Claim::Looking };
        self.claim_target(project, Target::Open(pr), claim)
    }

    pub(super) fn claim_past(&self, project: &str, commit: &str) -> Option<BusyGuard> {
        self.claim_target(
            project,
            Target::Past(commit.into()),
            Claim::Past(Stage::Writing),
        )
    }

    pub(super) fn past_state(&self, project: &str, commit: &str) -> Option<super::PastState> {
        use super::PastState;
        let key = (project.to_owned(), Target::Past(commit.into()));
        match self.busy.lock().unwrap().get(&key) {
            Some(Claim::Past(stage)) => Some(PastState::Writing {
                stage: stage.clone(),
            }),
            Some(Claim::Failed { refused }) => Some(PastState::Failed {
                refused: refused.clone(),
            }),
            _ => None,
        }
    }

    fn claim_target(&self, project: &str, target: Target, claim: Claim) -> Option<BusyGuard> {
        let key = (project.to_string(), target);
        match self.busy.lock().unwrap().entry(key.clone()) {
            Entry::Occupied(mut previous) if matches!(previous.get(), Claim::Failed { .. }) => {
                previous.insert(claim);
            }
            Entry::Occupied(_) => return None,
            Entry::Vacant(free) => {
                free.insert(claim);
            }
        };
        Some(self.guard(key))
    }

    /// Claims `pr` of `project` as being written because Daniel opened it, or pressed for it: as `claim`, and the tray says the write was
    /// asked for. When the PR is claimed already, that claim is marked asked, since Daniel has now asked for it, and the answer is
    /// `None`. A press is never forgotten for a later open.
    pub(super) fn claim_asked(
        &self,
        project: &str,
        pr: u64,
        press: Option<WriterKind>,
    ) -> Option<BusyGuard> {
        let key = (project.to_string(), Target::Open(pr));
        let claim = press.map_or(Claim::Asked, Claim::Pressed);
        match self.busy.lock().unwrap().entry(key.clone()) {
            Entry::Occupied(mut held) => {
                if press.is_some() || !matches!(held.get(), Claim::Pressed(_)) {
                    held.insert(claim);
                }
                return None;
            }
            Entry::Vacant(free) => free.insert(claim),
        };
        Some(self.guard(key))
    }

    /// Whether the write of `pr` that nobody pressed for, by `chosen`, may still ask it: it still starts by itself here, or a press has
    /// named it since.
    pub(super) fn still(&self, project: &str, pr: u64, chosen: Option<&Chosen>) -> bool {
        chosen.is_some_and(|chosen| {
            let key = (project.to_string(), Target::Open(pr));
            explains_alone(project, chosen.kind)
                || self.busy.lock().unwrap().get(&key) == Some(&Claim::Pressed(chosen.kind))
        })
    }

    fn guard(&self, key: (String, Target)) -> BusyGuard {
        BusyGuard {
            busy: self.busy.clone(),
            key: Some(key),
        }
    }

    /// Opening PR `pr` of `project` whose brief must be written (port decision Q5): `write` runs on a thread of its own with the
    /// PR's claim, which it drops when done, so the open returns at once and the tray says "writing" meanwhile; the page gets the
    /// brief through `map-landed`. A PR being written already is left to that write, which Daniel has now asked for (`claim_asked`).
    /// Either way the open is told it is being written, and the tray says the write is asked for until it ends.
    pub(super) fn open_in_background(
        &self,
        project: &str,
        pr: u64,
        press: Option<WriterKind>,
        write: impl FnOnce(BusyGuard) + Send + 'static,
    ) -> Opened {
        if let Some(claim) = self.claim_asked(project, pr, press) {
            std::thread::spawn(move || write(claim));
        }
        Opened::Writing { writing: true }
    }

    /// Saves `project`'s answer with `save`. Turning automatic on writes no PR that is `open` already: each is left as it is at its
    /// present head, for a press or its next push (spec #1485, "Turning automatic on"). `startup` is held across the save and the
    /// marks, so a lookup that reads the new answer (`answer`) finds them.
    pub(super) fn save_answer(
        &self,
        project: &str,
        on: bool,
        open: impl FnOnce() -> Vec<(u64, String)>,
        save: impl FnOnce() -> Result<String, String>,
    ) -> Result<String, String> {
        let mut startup = self.startup.lock().unwrap();
        let turned_on = on && pr_consent(project) != PrConsent::On;
        let text = save()?;
        if turned_on {
            startup.turned_on(project);
            self.leave(project, open());
        }
        drop(startup);
        Ok(text)
    }

    /// Who may write `project`'s briefs by itself as a lookup begins, and whether a Map text review may start after one: never read
    /// between an "on" and its marks (`save_answer`).
    pub(super) fn alone(&self, project: &str) -> (Option<Chosen>, bool) {
        let _saving = self.startup.lock().unwrap();
        let chosen = (self.chosen().ok()).filter(|chosen| explains_alone(project, chosen.kind));
        (chosen, reviews_alone(project))
    }

    /// After `Startup::allowed` told a lookup what it may write: leaves `ready` as it is when the project was turned on before these
    /// PRs were known.
    pub(super) fn leave_first(
        &self,
        startup: &mut Startup,
        project: &str,
        ready: &[(u64, String)],
    ) {
        if startup.leaves(project) && pr_consent(project) == PrConsent::On {
            self.leave(project, ready.to_vec());
        }
    }

    fn leave(&self, project: &str, open: Vec<(u64, String)>) {
        self.seen_of(project).lock().unwrap().unwritten.extend(open);
    }

    pub(super) fn seen_of(&self, project: &str) -> Arc<Mutex<Seen>> {
        self.seen
            .lock()
            .unwrap()
            .entry(project.to_string())
            .or_default()
            .clone()
    }
}

/// The chapters of PR `pr`'s latest stored brief, of head `brief_head`, read to their end at that head (`fog::chapters_read_at`): the
/// tray and the PR panel count them alike. None with no brief stored or no state file.
pub(super) fn chapters_read(
    user: Option<&crate::map::UserState>,
    pr: u64,
    brief_head: Option<&str>,
) -> Vec<usize> {
    brief_head
        .zip(user)
        .map(|(head, u)| crate::fog::chapters_read_at(u, pr, head))
        .unwrap_or_default()
}

/// Ends a lookup's claim on a PR, after the lookup did `did`. An open of Daniel's that came while the lookup held the claim was told the
/// brief is being written (`open_in_background`); when the lookup wrote none (it kept the PR as it was, or only marked its brief stale),
/// `open` makes that open again, told whether it was a press, so it never waits on a write that is not coming: a press is written, and
/// another open only while the project is still "on" (`pr_brief`). A press is made again after a write too, since a lookup of a project
/// that is not "on" can store only the short brief of a PR that loosens a law, which is not its story (`is_story`), and after a failure, once:
/// that write has a claim of its own and never ends here. `landed` tells the
/// page (`map-landed`) when the PR's brief changed or an open was waiting, so the tray stops saying "writing" for a write that ended.
pub(super) fn end_lookup(
    claim: BusyGuard,
    did: Did,
    open: impl FnOnce(Option<WriterKind>),
    landed: impl FnOnce(),
) {
    let held = claim.release();
    let press = match held {
        Some(Claim::Pressed(named)) => Some(named),
        _ => None,
    };
    let asked = press.is_some() || held == Some(Claim::Asked);
    if asked && matches!(did, Did::Kept | Did::Staled)
        || press.is_some() && matches!(did, Did::Wrote | Did::Failed)
    {
        open(press);
    }
    if did != Did::Kept || asked {
        landed();
    }
}

/// A PR claimed as being written; see `PrBriefs::claim`.
pub(super) struct BusyGuard {
    busy: Arc<Mutex<Busy>>,
    /// `None` once released.
    key: Option<(String, Target)>,
}

impl BusyGuard {
    pub(super) fn stage(&self, stage: Stage) {
        if let Some(key) = &self.key {
            self.busy
                .lock()
                .unwrap()
                .insert(key.clone(), Claim::Past(stage));
        }
    }

    /// Replace the claim atomically. A retry can take it immediately.
    pub(super) fn failed(mut self, refused: Option<String>) {
        if let Some(key) = self.key.take() {
            self.busy
                .lock()
                .unwrap()
                .insert(key, Claim::Failed { refused });
        }
    }

    /// Ends the claim, and says whom a press named by then.
    pub(super) fn pressed(self) -> Option<WriterKind> {
        match self.release() {
            Some(Claim::Pressed(named)) => Some(named),
            _ => None,
        }
    }

    /// Ends the claim, and says who it was for at its end.
    fn release(mut self) -> Option<Claim> {
        let key = self.key.take()?;
        self.busy.lock().unwrap().remove(&key)
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            self.busy.lock().unwrap().remove(&key);
        }
    }
}

//! The briefs being written: the writer, the claims on each PR and the start's picks.

use super::{BriefInfo, BriefView, Did, Seen, chapter_titles, store_of};
use crate::prs::Ready;
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    sync::{Arc, Mutex},
};
use studio_understanding::pr_brief::{BriefStore, BriefWriter};
use studio_understanding::pr_brief_check::Stage;

/// What opening a brief answers: the brief, or that it is being written (it comes through `map-landed`).
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Opened {
    Brief(Box<BriefView>),
    Writing { writing: bool },
}

type SharedWriter = Arc<dyn BriefWriter + Send + Sync>;

/// Who a write is for: written ahead by a lookup, or asked for by an open of Daniel's (spec #957), which the tray says.
#[derive(Debug, Clone, PartialEq)]
enum Claim {
    Ahead,
    Asked,
    Past(Stage),
    Failed,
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
    /// `None` when the writer is the fake of the checks, which writes no brief.
    pub(super) writer: Option<SharedWriter>,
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
}

impl Startup {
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
        Self {
            writer,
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

    /// Whether briefs are written: not without the `claude` program, or with the fake writer of the checks.
    pub fn writes(&self) -> bool {
        self.writer.is_some()
    }

    /// The writer, which has no tools; part catch-ups (#391) and pre-flight (`pre_flight.rs`) ask it too.
    pub fn writer(&self) -> Option<SharedWriter> {
        self.writer.clone()
    }

    /// The model of the `prBriefs.model` setting, read from the file now.
    pub fn model(&self) -> String {
        crate::settings::pr_briefs_model()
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
        for pr in ready {
            let latest = store.latest(pr.number);
            let claim = busy.get(&key(pr.number)).cloned();
            let (writing, asked) = (claim.is_some(), claim == Some(Claim::Asked));
            let failed = !writing && failed.get(&pr.number) == Some(&pr.head);
            if latest.is_none() && !writing && !failed {
                if quiet.contains(&(pr.number, pr.head.clone())) {
                    pr.brief = Some(BriefInfo {
                        stale: false,
                        writing: false,
                        chapters: vec![],
                        quiet: true,
                        read: false,
                        chapters_read: vec![],
                        asked: false,
                        failed: false,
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
                quiet: false,
                failed,
                note: seen.lock().unwrap().note(pr.number, &pr.head),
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

    /// Claims `pr` of `project` as being written ahead: `None` when it already is. The claim ends when the guard drops, a panic of the
    /// write included, so a dead write never leaves the PR busy.
    pub(super) fn claim(&self, project: &str, pr: u64) -> Option<BusyGuard> {
        self.claim_target(project, Target::Open(pr), Claim::Ahead)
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
            Some(Claim::Failed) => Some(PastState::Failed),
            _ => None,
        }
    }

    fn claim_target(&self, project: &str, target: Target, claim: Claim) -> Option<BusyGuard> {
        let key = (project.to_string(), target);
        match self.busy.lock().unwrap().entry(key.clone()) {
            Entry::Occupied(mut previous) if *previous.get() == Claim::Failed => {
                previous.insert(claim);
            }
            Entry::Occupied(_) => return None,
            Entry::Vacant(free) => {
                free.insert(claim);
            }
        };
        Some(self.guard(key))
    }

    /// Claims `pr` of `project` as being written because Daniel opened it: as `claim`, and the tray says the write was asked for.
    /// When the PR is being written already, that write is marked asked, since Daniel has now asked for it, and the answer is `None`.
    pub(super) fn claim_asked(&self, project: &str, pr: u64) -> Option<BusyGuard> {
        let key = (project.to_string(), Target::Open(pr));
        match self.busy.lock().unwrap().entry(key.clone()) {
            Entry::Occupied(mut held) => {
                held.insert(Claim::Asked);
                return None;
            }
            Entry::Vacant(free) => free.insert(Claim::Asked),
        };
        Some(self.guard(key))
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
        write: impl FnOnce(BusyGuard) + Send + 'static,
    ) -> Opened {
        if let Some(claim) = self.claim_asked(project, pr) {
            std::thread::spawn(move || write(claim));
        }
        Opened::Writing { writing: true }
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
/// `open` starts that open's own write, so it never waits on a write that is not coming. `landed` tells the page (`map-landed`) when the
/// PR's brief changed or an open was waiting, so the tray stops saying "writing" for a write that ended.
pub(super) fn end_lookup(claim: BusyGuard, did: Did, open: impl FnOnce(), landed: impl FnOnce()) {
    let asked = claim.release();
    if asked && matches!(did, Did::Kept | Did::Staled) {
        open();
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
    pub(super) fn failed(mut self) {
        if let Some(key) = self.key.take() {
            self.busy.lock().unwrap().insert(key, Claim::Failed);
        }
    }

    /// Ends the claim: true when an open of Daniel's asked for the write while it was held.
    pub(super) fn release(mut self) -> bool {
        let key = self.key.take();
        key.and_then(|key| self.busy.lock().unwrap().remove(&key)) == Some(Claim::Asked)
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            self.busy.lock().unwrap().remove(&key);
        }
    }
}

//! Part catch-ups (spec #378, #1180): a fogged part offers one story of everything that landed in it since Daniel last caught up.
//! Pressing Catch up writes it. A part fogged by exactly one PR whose brief lights it opens that chapter instead.

use crate::App;
use crate::fog::{Unread, UnreadCommit};
use crate::personal_map::Which;
use serde::Serialize;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
    sync::{Arc, Mutex},
};
use studio_understanding::CallError;
use studio_understanding::part_catch_up::{
    CatchUpSource, CatchUpStore, Draft, StoredCatchUp, gather_catch_up, gather_catch_up_on,
    write_part_catch_up,
};
use studio_understanding::pr_brief::BriefWriter;
use studio_understanding::pr_brief_check::Stage;

/// What a fogged part's sheet offers.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Offer {
    /// The one PR's brief has a chapter that lights the part: that chapter opens.
    Chapter { pr: u64, chapter: usize },
    /// A part catch-up: `ready` when one is stored for the part's current fog list, `writing` while one is written, `failed` when
    /// the last write for this fog list failed, `not_sent` when the secret check stopped it, so nothing was sent. `stage`: which call of the write runs now (#450). `outline`, when `ready`: what the
    /// sheet's catch-up card shows of it (#636). `older`, while none is stored for the current list: the stored one Daniel can read
    /// meanwhile (#638). `muted`: why a press cannot write it, while none is stored for the current list (#1671).
    CatchUp {
        ready: bool,
        writing: bool,
        failed: bool,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        not_sent: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        stage: Option<Stage>,
        #[serde(skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        older: Option<Older>,
        #[serde(skip_serializing_if = "Option::is_none")]
        muted: Option<&'static str>,
    },
}

/// Why no catch-up can be written without `claude`, which plotkeeper looks for once, at its start.
const NO_CLAUDE: &str =
    "Catch up needs Claude Code, which was not found. Install it, then restart plotkeeper.";

/// A part's stored catch-up written for an earlier fog list whose every entry is still in the part's fog (spec #633, "Opening the
/// older catch-up"): its outline and the fog entries it covers (`fog`, their commits), which reading it to the end clears.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Older {
    pub outline: Outline,
    pub fog: Vec<String>,
}

/// A stored catch-up as its part's catch-up card shows it (spec #633, "The offer carries what the card shows"): its title and, per
/// step of its one chapter, the step's kind and headline. Never its gist, which stays behind Explain-back.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outline {
    pub title: String,
    pub steps: Vec<OutlineStep>,
}

/// One step of an `Outline`: its kind (`k`: Where, Before, Now, ...), headline (`h`) and, on a Must stay true step that names
/// one, the map's law it is about (`law`, spec #1011), named as in the PR brief's steps.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutlineStep {
    pub k: String,
    pub h: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub law: Option<String>,
}

/// `stored`'s outline.
fn outline(stored: &StoredCatchUp) -> Outline {
    let steps = stored.brief.chapters.first().map_or(&[][..], |c| &c.steps);
    Outline {
        title: stored.brief.title.clone(),
        steps: steps
            .iter()
            .map(|step| OutlineStep {
                k: step.k.clone(),
                h: step.h.clone(),
                law: step.law.clone(),
            })
            .collect(),
    }
}

/// What `part`'s fog (`fog`, its unread commits) offers. `lit_of(pr)` is what each chapter of PR `pr`'s stored brief lights, `None` with
/// no brief stored.
pub fn offer(
    repo: &Path,
    fog: &[UnreadCommit],
    part: &str,
    lit_of: &dyn Fn(u64) -> Option<Vec<Vec<String>>>,
) -> Offer {
    let chapter = match fog {
        [one] => crate::fog::subject_pr(repo, &one.commit).and_then(|pr| {
            let lit = lit_of(pr)?;
            let chapter = lit
                .iter()
                .position(|parts| parts.iter().any(|p| p == part))?;
            Some(Offer::Chapter { pr, chapter })
        }),
        _ => None,
    };
    chapter.unwrap_or(Offer::CatchUp {
        ready: false,
        writing: false,
        failed: false,
        not_sent: false,
        stage: None,
        outline: None,
        older: None,
        muted: None,
    })
}

/// Reading `part`'s catch-up to its end: the fog entries it covered (`covered`, its fog list) leave the part, and it is a learning
/// activity on the part, which starts or resets its staleness (#1373; opening it is not). No PR brief is marked read, so each
/// stays to be entered on its own. The part is one of the map `which`, whichever shows by now; none for the one on screen.
pub fn complete(
    file: &Path,
    project: &str,
    which: Option<Which>,
    part: &str,
    covered: &[String],
) -> Result<crate::map::UserState, String> {
    // The activity first: a failed clear after it leaves the mist and its catch-up to read again, never a clear with no activity.
    let activity = crate::staleness::Activity::CatchUp;
    crate::staleness::record(file, project, part, activity, crate::ratify::now())?;
    let commits = covered.iter().cloned().collect();
    crate::fog::clear_commits(file, project, which, &commits, &[part.to_string()].into())
}

/// The catch-up stored for `part` when it covers exactly `fog`, its current fog list; a different list makes it stale.
pub fn fresh(store: &CatchUpStore, part: &str, fog: &[String]) -> Option<StoredCatchUp> {
    store.get(part).filter(|stored| stored.fog == fog)
}

/// The catch-up stored for `part` when it covers an earlier fog list than `fog`, its current one, whose every entry is still in
/// `fog`: Daniel can read it while the new one is written, and reading it clears only what it covers. None that holds an entry
/// cleared since, which would tell him again of a change he caught up on.
pub fn earlier(store: &CatchUpStore, part: &str, fog: &[String]) -> Option<StoredCatchUp> {
    store.get(part).filter(|stored| {
        !stored.fog.is_empty()
            && stored.fog != fog
            && stored.fog.iter().all(|commit| fog.contains(commit))
    })
}

/// What is being written and what failed, per project and part. A write's claim ends when its guard drops, a panic included, and
/// the page hears it either way.
#[derive(Default)]
pub struct CatchUps {
    /// They are of the parts of the user's Personal map, and not of the team's.
    personal: bool,
    busy: Arc<Mutex<Busy>>,
    /// The fog list whose write failed, per project and part: the sheet says so, and a click tries again.
    failed: Arc<Mutex<Failed>>,
    /// What can be read so far of each write, per project and part being written (#1229).
    drafts: Arc<Mutex<Drafts>>,
    /// Told each draft as it grows and how its write ended, so the page shows it.
    on_draft: Option<Tell>,
}

type Drafts = HashMap<(String, String), Draft>;

/// What the page hears of a write's draft.
pub enum Told<'a> {
    /// It grew; `moved`: the write moved on to its next call with it.
    Grew { moved: bool },
    /// Its write ended: the catch-up it stored, or none.
    Ended(Option<&'a StoredCatchUp>),
}

/// Told a project's name, and what came of a write's draft in it.
type Tell = Arc<dyn Fn(&str, &Draft, Told) + Send + Sync>;

/// The fog list whose write failed, by project and part, and whether the secret check stopped it.
type Failed = HashMap<(String, String), (Vec<String>, bool)>;

/// Per project and part being written: the fog list being written, and the one asked for meanwhile, written once that one ends.
type Busy = HashMap<(String, String), (Vec<String>, Option<Vec<String>>)>;

struct Claim {
    busy: Arc<Mutex<Busy>>,
    failed: Arc<Mutex<Failed>>,
    drafts: Arc<Mutex<Drafts>>,
    on_draft: Option<Tell>,
    key: (String, String),
    released: bool,
    /// Runs when the claim drops, so the page hears the writes ended even when one panicked.
    done: Option<Box<dyn FnOnce() + Send>>,
}

impl Claim {
    /// The write ended, having `stored` its catch-up or failed. The fog list asked for meanwhile is now the one being written; with
    /// none, the claim ends.
    fn next(&mut self, stored: Option<&StoredCatchUp>) -> Option<Vec<String>> {
        let mut busy = self.busy.lock().unwrap();
        let queued = busy.get_mut(&self.key).and_then(|(writing, queued)| {
            let next = queued.take()?;
            *writing = next.clone();
            Some(next)
        });
        // The draft goes while the part is still this claim's, so it never wipes a new write's.
        let draft = self.drafts.lock().unwrap().remove(&self.key);
        if queued.is_none() {
            busy.remove(&self.key);
            self.released = true;
        }
        drop(busy);
        self.ended(draft, stored);
        queued
    }

    fn ended(&self, draft: Option<Draft>, stored: Option<&StoredCatchUp>) {
        if let Some((tell, draft)) = self.on_draft.as_ref().zip(draft) {
            tell(&self.key.0, &draft, Told::Ended(stored));
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        // A write panicked: the newest list asked for is marked failed, so the sheet says so and a click tries it again.
        // A released claim no longer owns the part, so it touches neither its draft nor its claim.
        if !self.released {
            let mut busy = self.busy.lock().unwrap();
            let draft = self.drafts.lock().unwrap().remove(&self.key);
            if let Some((writing, queued)) = busy.remove(&self.key) {
                let list = queued.unwrap_or(writing);
                self.failed
                    .lock()
                    .unwrap()
                    .insert(self.key.clone(), (list, false));
            }
            drop(busy);
            self.ended(draft, None);
        }
        if let Some(done) = self.done.take() {
            done();
        }
    }
}

/// The catch-ups of the team's map and those of the Personal one, apart: a part of one can have the id of another of the other.
pub struct BothCatchUps {
    team: CatchUps,
    mine: CatchUps,
}

impl BothCatchUps {
    /// [`CatchUps::emitting`] for each.
    pub fn emitting(events: Arc<crate::Events>) -> Self {
        Self {
            team: CatchUps::emitting(events.clone(), Which::Team),
            mine: CatchUps {
                personal: true,
                ..CatchUps::emitting(events, Which::Mine)
            },
        }
    }

    /// Those of the Personal map's parts, or of the team's.
    pub(crate) fn of(&self, personal: bool) -> &CatchUps {
        if personal { &self.mine } else { &self.team }
    }
}

impl CatchUps {
    /// The catch-ups of the parts of the map `which`, sending the page each draft as it grows and how its write ended.
    fn emitting(events: Arc<crate::Events>, which: Which) -> Self {
        Self::telling(move |project, draft, what| match what {
            Told::Grew { moved } => {
                let grown = json!({ "project": project, "which": which, "draft": draft });
                events.emit("catch-up-draft", grown);
                if moved {
                    events.emit("map-landed", project.into());
                }
            }
            // The end names its write, so no other write of the part is taken for the one read.
            Told::Ended(stored) => {
                let (part, fog) = (&draft.catch_up.part, &draft.catch_up.fog);
                let ended = json!({ "project": project, "which": which, "part": part, "fog": fog, "started": draft.started, "stored": stored });
                events.emit("catch-up-ended", ended);
            }
        })
    }

    /// The catch-ups, telling `on_draft` each draft as it grows and how its write ended.
    pub fn telling(on_draft: impl Fn(&str, &Draft, Told) + Send + Sync + 'static) -> Self {
        Self {
            on_draft: Some(Arc::new(on_draft)),
            ..Self::default()
        }
    }

    /// Claims `part`'s write over `fog`; while another list is being written, `fog` waits its turn after it instead.
    fn claim(&self, project: &str, part: &str, fog: &[String]) -> Option<Claim> {
        let key = (project.to_string(), part.to_string());
        let mut busy = self.busy.lock().unwrap();
        if let Some((writing, queued)) = busy.get_mut(&key) {
            if writing != fog {
                *queued = Some(fog.to_vec());
            }
            return None;
        }
        busy.insert(key.clone(), (fog.to_vec(), None));
        drop(busy);
        Some(Claim {
            busy: self.busy.clone(),
            failed: self.failed.clone(),
            drafts: self.drafts.clone(),
            on_draft: self.on_draft.clone(),
            key,
            released: false,
            done: None,
        })
    }

    fn writing(&self, project: &str, part: &str) -> bool {
        self.busy
            .lock()
            .unwrap()
            .contains_key(&(project.to_string(), part.to_string()))
    }

    fn draft(&self, project: &str, part: &str) -> Option<Draft> {
        self.drafts
            .lock()
            .unwrap()
            .get(&(project.to_string(), part.to_string()))
            .cloned()
    }

    /// Whether the write over `fog` failed: with whether the secret check stopped it.
    fn failed(&self, project: &str, part: &str, fog: &[String]) -> Option<bool> {
        self.failed
            .lock()
            .unwrap()
            .get(&(project.to_string(), part.to_string()))
            .and_then(|(list, not_sent)| (list == fog).then_some(*not_sent))
    }
}

/// A project's catch-ups live beside its PR briefs, in a folder of their own, those of its Personal map (`personal`) in one more.
pub fn store_of(project: &str, personal: bool) -> Option<CatchUpStore> {
    let mut folder = crate::pr_briefs::project_path("pr-briefs-by-project", project)?;
    if personal {
        folder.push("personal");
    }
    CatchUpStore::open(&folder).ok()
}

/// The text of `project`'s Personal map or of its team's, whichever shows; none when that one is gone.
pub(crate) fn map_of(project: &str, personal: bool) -> Option<String> {
    let which = if personal { Which::Mine } else { Which::Team };
    let read = crate::map::read_which(Path::new(project), which);
    read.source.filter(|_| read.personal == personal)
}

/// What `part` of `project`'s Personal map (`personal`) or of its team's has not been caught up on, placed as the map state places it
/// (`fog::unread`, #1372), oldest first; none when it shows no mist.
fn fog_of(file: &Path, project: &str, part: &str, personal: bool) -> Vec<UnreadCommit> {
    let user = crate::map::read_user(file, project);
    let source = map_of(project, personal);
    let unread = crate::fog::unread(&user, source.as_deref().unwrap_or_default());
    oldest_first(Path::new(project), &unread)
        .remove(part)
        .unwrap_or_default()
}

/// Each part's unread commits oldest first, as the default branch holds them: `gather_catch_up` reads the first as the oldest and
/// the last as the newest, and file entries are kept by commit id. Git failing leaves them as placed. Every part is sorted by one
/// order of all of them, as `offers` and `fog_of` both need: on diverged history Git orders the two sides by what it is given, so
/// a part sorted alone could differ from the offer's list and its stored catch-up would never read as current.
fn oldest_first(
    repo: &Path,
    unread: &BTreeMap<String, Unread>,
) -> BTreeMap<String, Vec<UnreadCommit>> {
    let mut fog: BTreeMap<String, Vec<UnreadCommit>> = unread
        .iter()
        .map(|(part, u)| (part.clone(), u.commits.clone()))
        .collect();
    let all: Vec<&str> = (fog.values().flatten().map(|c| c.commit.as_str()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if all.len() < 2 {
        return fog;
    }
    // Commits share their dates often (a rebased stack lands in one second): history orders them, from their common ancestor.
    let rank: HashMap<String, usize> =
        crate::map::git(repo, &[&["merge-base", "--octopus"], &all[..]].concat())
            .and_then(|base| {
                let not = format!("^{base}");
                let args = [
                    &["rev-list", "--topo-order", "--reverse"],
                    &all[..],
                    &[&not],
                ]
                .concat();
                let walk = crate::map::git(repo, &args)?;
                Ok(std::iter::once(base.as_str())
                    .chain(walk.lines())
                    .enumerate()
                    .map(|(at, commit)| (commit.to_string(), at))
                    .collect())
            })
            .unwrap_or_default();
    for commits in fog.values_mut() {
        commits.sort_by_key(|c| rank.get(&c.commit).copied().unwrap_or(usize::MAX));
    }
    fog
}

fn commits(fog: &[UnreadCommit]) -> Vec<String> {
    fog.iter().map(|e| e.commit.clone()).collect()
}

/// What each chapter of PR `pr`'s stored brief in `project` lights, `None` with no brief stored.
fn lit_of(project: &str) -> impl Fn(u64) -> Option<Vec<Vec<String>>> {
    let briefs = crate::pr_briefs::store_of(project);
    move |pr| {
        let brief = briefs.as_ref()?.latest(pr)?;
        Some(crate::pr_briefs::lit_parts(&brief.brief))
    }
}

/// What each part the map shows misted offers on its sheet, over its unread commits (`unread`, the map state's). `writes`: there is
/// a writer.
pub fn offers(
    catch_ups: &CatchUps,
    writes: bool,
    project: &str,
    unread: &BTreeMap<String, Unread>,
) -> BTreeMap<String, Offer> {
    let repo = Path::new(project);
    let store = store_of(project, catch_ups.personal);
    let lit_of = lit_of(project);
    // A brief's chapters are of the team's parts.
    let lit_of = |pr| lit_of(pr).filter(|_| !catch_ups.personal);
    oldest_first(repo, unread)
        .into_iter()
        .map(|(part, fog)| {
            let offered = match offer(repo, &fog, &part, &lit_of) {
                Offer::CatchUp { .. } => {
                    let list = commits(&fog);
                    catch_up_offer(store.as_ref(), catch_ups, writes, project, &part, &list)
                }
                chapter => chapter,
            };
            (part, offered)
        })
        .collect()
}

/// The catch-up offer of `part` over its fog list `list`, from what `store` holds and what `catch_ups` is writing.
fn catch_up_offer(
    store: Option<&CatchUpStore>,
    catch_ups: &CatchUps,
    writes: bool,
    project: &str,
    part: &str,
    list: &[String],
) -> Offer {
    let stored = store.and_then(|s| fresh(s, part, list));
    let older = store.and_then(|s| earlier(s, part, list));
    let failed = catch_ups.failed(project, part, list);
    Offer::CatchUp {
        ready: stored.is_some(),
        writing: catch_ups.writing(project, part),
        failed: failed.is_some(),
        not_sent: failed == Some(true),
        stage: catch_ups.draft(project, part).map(|d| d.stage),
        outline: stored.as_ref().map(outline),
        older: older.map(|o| Older {
            outline: outline(&o),
            fog: o.fog,
        }),
        muted: (!writes && stored.is_none()).then_some(NO_CLAUDE),
    }
}

/// What a click on a part's catch-up answers: the catch-up, or that it is being written, with what can be read of it so far. The
/// rest of the draft comes through `catch-up-draft`, and the catch-up through `map-landed`.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Opened {
    CatchUp(Box<StoredCatchUp>),
    Writing {
        writing: bool,
        /// The fog list it will cover, which tells its drafts from those of a write over an older list that still runs.
        fog: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        draft: Option<Box<Draft>>,
    },
}

type SharedWriter = Arc<dyn BriefWriter + Send + Sync>;

/// Adds to a gathered source what the project knows of its entries beyond git.
type Know = Box<dyn Fn(&mut CatchUpSource) + Send>;

/// What `project` knows of a source's entries: how and why each fogs the part, and its PR's stored brief, which tells of the team's
/// parts and so nothing of one of the Personal map (`personal`).
fn know(file: &Path, project: &str, personal: bool) -> Know {
    let (file, project) = (file.to_path_buf(), project.to_string());
    Box::new(move |source| {
        let fog = fog_of(&file, &project, &source.part, personal);
        let briefs = crate::pr_briefs::store_of(&project).filter(|_| !personal);
        for entry in &mut source.entries {
            if let Some(known) = fog.iter().find(|e| e.commit == entry.commit) {
                entry.thick = known.strength == crate::fog::Strength::Thick;
                entry.why.clone_from(&known.why);
            }
            entry.brief = (briefs.as_ref().zip(entry.pr))
                .and_then(|(briefs, pr)| Some(briefs.latest(pr)?.brief));
        }
    })
}

/// Starts writing `part`'s catch-up over `fog` in the background. While one over another list is being written, `fog` is written
/// once that one ends, so the part is never left with neither a write nor a catch-up for its list. `done` runs when the writes end,
/// written or failed.
#[allow(
    clippy::too_many_arguments,
    reason = "no type groups these inputs, and one made only for this call would be a new abstraction (#555)"
)]
fn start(
    catch_ups: &CatchUps,
    writer: SharedWriter,
    model: String,
    project: &str,
    part: &str,
    fog: Vec<String>,
    know: Know,
    store: CatchUpStore,
    done: impl FnOnce() + Send + 'static,
) {
    let Some(mut claim) = catch_ups.claim(project, part, &fog) else {
        return;
    };
    claim.done = Some(Box::new(done));
    let failed = catch_ups.failed.clone();
    let (drafts, on_draft) = (catch_ups.drafts.clone(), catch_ups.on_draft.clone());
    let personal = catch_ups.personal;
    let (project, part) = (project.to_string(), part.to_string());
    std::thread::spawn(move || {
        let mut fog = fog;
        let key = (project.clone(), part.clone());
        let told = |draft: &Draft| {
            let before = drafts.lock().unwrap().insert(key.clone(), draft.clone());
            if let Some(tell) = &on_draft {
                let moved = before.is_none_or(|b| b.stage != draft.stage);
                tell(&project, draft, Told::Grew { moved });
            }
        };
        loop {
            let repo = Path::new(&project);
            let passed = map_of(&project, personal);
            let gathered = match (&passed, personal) {
                (Some(map), true) => gather_catch_up_on(repo, &part, &fog, map),
                (None, true) => Err("the Personal map is gone".into()),
                // Today's map places a range that ends before the first tracked map.
                (_, false) => gather_catch_up(repo, &part, &fog, passed.as_deref()),
            };
            let written = gathered.map_err(CallError::from).and_then(|mut source| {
                know(&mut source);
                write_part_catch_up(
                    writer.as_ref(),
                    &model,
                    &source,
                    &store,
                    |line| log::warn!("part catch-up of {part}: {line}"),
                    told,
                )
            });
            if let Err(why) = &written {
                log::warn!("write the part catch-up of {part}: {why}");
                let failure = (fog.clone(), why.not_sent());
                failed
                    .lock()
                    .unwrap()
                    .insert((project.clone(), part.clone()), failure);
            }
            match claim.next(written.as_ref().ok()) {
                Some(next) => fog = next,
                None => break,
            }
        }
        // Dropping the claim runs `done`.
        drop(claim);
    });
}

/// What a click on `part`'s catch-up over `fog` answers: the stored one when it covers `fog`, else a write starts (a failed one is
/// tried again) and the answer says it is being written. `older`: "Read the one you have" asks for the stored one even though it
/// covers an earlier list, answered with it only while `earlier` holds, else as any click.
#[allow(
    clippy::too_many_arguments,
    reason = "no type groups these inputs, and one made only for this call would be a new abstraction (#555)"
)]
pub fn ask(
    catch_ups: &CatchUps,
    writer: Option<SharedWriter>,
    model: String,
    project: &str,
    part: &str,
    fog: Vec<String>,
    older: bool,
    know: Know,
    store: CatchUpStore,
    done: impl FnOnce() + Send + 'static,
) -> Result<Opened, String> {
    let stored =
        fresh(&store, part, &fog).or_else(|| older.then(|| earlier(&store, part, &fog)).flatten());
    if let Some(stored) = stored {
        return Ok(Opened::CatchUp(Box::new(stored)));
    }
    let writer = writer.ok_or(NO_CLAUDE)?;
    // A click tries a failed write again.
    catch_ups
        .failed
        .lock()
        .unwrap()
        .remove(&(project.to_string(), part.to_string()));
    start(
        catch_ups,
        writer,
        model,
        project,
        part,
        fog.clone(),
        know,
        store,
        done,
    );
    let draft = catch_ups.draft(project, part);
    Ok(Opened::Writing {
        writing: true,
        draft: draft.filter(|d| d.catch_up.fog == fog).map(Box::new),
        fog,
    })
}

/// Refresh a turn's project through the shared fetch cooldown, reading CI when the fetch ran, then `check` what landed.
pub fn turn_end(
    fetches: &crate::map::Fetches,
    fetch: impl FnOnce() -> Result<(), String>,
    read_ci: impl FnOnce(),
    check: impl FnOnce(),
    project: &str,
    file: &Path,
) -> bool {
    // A map never opened has no fog to refresh, so nothing is fetched for it either.
    if crate::map::read_user(file, project).fog.processed.is_none() {
        return false;
    }
    match fetches.run(project, std::time::Instant::now(), fetch) {
        crate::map::Fetched::Skipped => {}
        fetched => {
            if let crate::map::Fetched::Failed(why) = fetched {
                log::warn!("turn end: fetch of {project} failed: {why}");
            }
            // The map's own fetch now waits out this one's cooldown, so CI is read here, as the map's open would.
            read_ci();
        }
    }
    check();
    true
}

/// A session in `folder` ended its turn: run the free check, refresh the project's fog, and tell the page to redraw it.
pub fn turn_ended(app: &Arc<App>, folder: String) {
    let app = app.clone();
    std::thread::spawn(move || {
        let Ok(project) = studio_workbench::main_checkout(Path::new(&folder)) else {
            return;
        };
        // The free check (#1102): new files show on the map without a press, and no model runs.
        let listed = crate::map::checked_on_turn_end(&app, &project);
        // The map this session may have written: taken in, it tells the page for both.
        if !crate::map_import::turn_ended(&app, &project) && listed {
            app.events.emit("map-landed", serde_json::json!(project));
        }
        let Ok(file) = crate::map::state_file() else {
            return;
        };
        if turn_end(
            &app.fetches,
            || studio_workbench::fetch(Path::new(&project)),
            || crate::ci_laws::refresh_later(&app.ci, &app.events, &project),
            || {
                // Told below, whether or not a check ended here.
                crate::map::check_landed(&app, &project, &file, true);
            },
            &project,
            &file,
        ) {
            app.events.emit("map-landed", serde_json::json!(project));
        }
    });
}

/// A click on `part`'s catch-up: the stored one when it covers the part's current fog list (or, with `older`, an earlier list as
/// `ask` says), else it is written in the background with the PR brief's writer and model, and the answer says so; the page gets
/// it through `map-landed`. `None`: the part is clear.
pub fn part_catch_up(
    app: &Arc<App>,
    project: String,
    part: String,
    older: bool,
) -> Result<Option<Opened>, String> {
    let file = crate::map::state_file()?;
    let personal = crate::personal_map::on_screen(Path::new(&project));
    let fog = commits(&fog_of(&file, &project, &part, personal));
    if fog.is_empty() {
        return Ok(None);
    }
    let store = store_of(&project, personal).ok_or("no data folder")?;
    let events = app.events.clone();
    let landed = project.clone();
    let opened = ask(
        app.catch_ups.of(personal),
        app.briefs.writer(),
        app.briefs.model(),
        &project,
        &part,
        fog,
        older,
        know(&file, &project, personal),
        store,
        move || events.emit("map-landed", serde_json::json!(landed)),
    )?;
    if let Opened::Writing { .. } = &opened {
        // The sheet says it is being written.
        app.events.emit("map-landed", serde_json::json!(project));
    }
    Ok(Some(opened))
}

/// The catch-up of `part`, one of the map `which`, over `fog` was read to its end (its last step seen, its check answered when it holds one): those entries leave
/// the part, and no PR brief is marked read.
pub fn part_catch_up_done(
    app: &App,
    project: String,
    which: Option<Which>,
    part: String,
    fog: Vec<String>,
) -> Result<(), String> {
    complete(&crate::map::state_file()?, &project, which, &part, &fog)?;
    app.events.emit("map-landed", serde_json::json!(project));
    Ok(())
}

#[cfg(test)]
mod tests;

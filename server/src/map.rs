//! The Map view's shell side (spec danielrispler/plotkeeper#306, ticket #309): it reads `system-map.json` from `origin`'s
//! default branch as last fetched, else from the main checkout, else the map waiting on a draft PR (#753), keeps Daniel's own part positions and tiers in the data folder, and guards `git fetch` and the lookup of that PR.
//!
//! Seams for the tickets that build on this one:
//! - `MapState` is the one payload the window draws from. A ticket adds its field there (fog, live agents, broken laws),
//!   fills it in `state`, and adds the same field to `MapState` in `ui/types.ts`.
//! - `UserState` is Daniel's per-project choices (never in the repository); a ticket adds a `#[serde(default)]` field.
//! - `Fetches` guards every `git fetch` of a repository: use `Fetches::run` for any new trigger.

use crate::settings::{pr_consent, reviews_alone};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use studio_workbench::kept::Kept;
use studio_workbench::run::{self, RunError, run_until};

/// The map file's name at the repository's root.
const MAP_FILE: &str = system_map::MAP_FILE;
/// Daniel's per-project map state, in the data folder.
const STATE_FILE: &str = "map-state.json";
/// A repository is fetched at most this often by the Map view.
pub const COOLDOWN: Duration = Duration::from_secs(60);

/// What the window shows of a project's map.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// `source` holds the map file's text.
    Loaded,
    /// The default branch has no `system-map.json`, or the repository has no default branch to read.
    None,
    /// The file is there but does not read; `problem` says why.
    Unreadable,
    /// The project's folder is in no git repository, so it has no map to read or draft.
    NotGit,
}

/// Where a project's map was read from (#753, "Reading the map").
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReadFrom {
    /// `system-map.json` on the default branch.
    DefaultBranch,
    /// A file on this machine: the Personal map in the Git folder (`MapState::personal`), or the one in the main checkout's working
    /// tree, not committed to the default branch.
    Checkout,
    /// The accepted map waiting on its draft PR, in the data folder.
    PendingPr,
}

/// The draft PR a `pending-pr` map waits on.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PendingPr {
    pub number: u64,
    /// The PR was closed without merging, so the map is not in the repository.
    pub closed: bool,
    /// Where Write to `<path>` puts the map once the PR closed: `system-map.json` at the main checkout's root.
    pub path: String,
    /// Why Open a draft PR is muted once the PR closed (`gh` missing or not logged in); none when it is not.
    pub pr_muted: Option<String>,
}

/// The payload of the Map view: everything the window draws for one project. Extend it with a field per feature.
#[derive(Debug, PartialEq, Serialize)]
pub struct MapState {
    pub project: String,
    /// The repository's main checkout, which a prompt for the user's own agent names; empty in no git repository.
    pub main: String,
    pub status: Status,
    /// The text of `system-map.json` as read from `from`; the window parses it.
    pub source: Option<String>,
    /// Where the map was read from; none when no source has one.
    pub from: Option<ReadFrom>,
    /// Where a `checkout` map was read from: the file its edits rewrite.
    #[serde(skip)]
    pub file: Option<PathBuf>,
    /// The user's own map: the one in the repository's Git folder (`personal_map.rs`), or a checkout map that plotkeeper’s marked
    /// exclude entry keeps out of Git, which [`read_checked`] alone tells.
    pub personal: bool,
    /// The map that is there and not shown: the team's beside a Personal map, or the Personal map once the user chose the team's.
    pub other_map: Option<crate::personal_map::Which>,
    /// A map an earlier version saved at the root moved into the Git folder, and the page has not said so yet (`map_moved_seen`).
    pub moved: bool,
    /// What there is to ask about a map at the main checkout's root that Git does not track.
    pub root_map: Option<crate::personal_map::RootMap>,
    /// The map the user's own agent writes, while it is not taken in (`map_import.rs`).
    pub import: Option<crate::map_import::Import>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignored_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<&'static str>,
    /// The draft PR a `pending-pr` map waits on.
    pub pending: Option<PendingPr>,
    /// For a `checkout` map that reads, the problems `system-map check` finds in the working tree; empty for the others.
    pub problems: Vec<String>,
    /// The ref it was read from, such as `origin/main`.
    pub reference: Option<String>,
    /// The commit that ref was at.
    pub commit: Option<String>,
    /// The walked head and hash of the measured map, before pending edits.
    pub history: Option<crate::history::Version>,
    /// A quiet note: the fallback to the local default branch, or why the file does not read.
    pub note: Option<String>,
    /// Daniel's positions and tiers.
    pub user: UserState,
    /// How strongly each part shows fog under Daniel's effective tiers (`fog.rs`); a part not listed is clear.
    pub fog: BTreeMap<String, crate::fog::Strength>,
    /// What each misted part (a part in `fog`) has not been caught up on, placed as its mist is (`fog::unread`, #1372).
    pub unread: BTreeMap<String, crate::fog::Unread>,
    /// The misted part to read first, with why (`fog::next`, #1376); none while nothing is misted.
    pub next: Option<crate::fog::NextToRead>,
    /// CI on the default branch, as last read through `gh` (`ci_laws.rs`); none until a read has finished.
    pub ci: Option<crate::ci_laws::Ci>,
    /// The PRs ready for review (open, not a draft), as last asked (`prs.rs`); the "Ready for review" tray lists them.
    pub ready: Vec<crate::prs::Ready>,
    /// The project's answer to "may its PRs be explained automatically?" (spec #1485, "Consent"), the only reading of that setting the
    /// page has.
    pub pr_consent: crate::settings::PrConsent,
    /// Whether a Map text review may start by itself too (`settings::reviews_alone`).
    pub reviews_alone: bool,
    /// The items the part sheet says are not yet ratified (`ratify.rs`): the map changes that landed after the first run without a
    /// record, and the ones marked so by hand.
    pub ratify: Vec<crate::ratify::Pending>,
    /// The project's background runs, queued, running and ended, and the line that says why the queues are paused
    /// (`runner.rs`).
    pub runs: crate::runner::Runs,
    /// What each fogged part's sheet offers: a part catch-up, or the one PR brief chapter that lights it (`part_catch_ups.rs`).
    pub catch_ups: BTreeMap<String, crate::part_catch_ups::Offer>,
    /// The staleness band (1 to 3) of each Core part Daniel has not engaged with for 3, 6 or 12 weeks (`staleness.rs`); a part not listed
    /// is not stale.
    pub stale: BTreeMap<String, u8>,
    /// What each stale part's sheet says of its band (`staleness::lines`): the band, and when Daniel last engaged with the part or that
    /// he has not since tracking began (#495).
    pub stale_why: BTreeMap<String, String>,
    /// The project's pre-flight (`pre_flight.rs`): the parts a piece of work will likely cross, framed on the map.
    pub pre_flight: Option<studio_understanding::pre_flight::PreFlight>,
    /// The project's micro-worlds and whether a run can build one (`micro_worlds.rs`).
    pub micro_worlds: crate::micro_worlds::WorldsState,
    /// The patches of the project's back a law runs: being proven, rejected, or proven and kept (`back_a_law.rs`).
    pub law_patches: Vec<crate::back_a_law::LawPatch>,
    /// What Back a law, Back this law or Start the run is estimated to cost (`run_cost.rs`).
    pub law_estimate: Option<crate::run_cost::Figure>,
    /// The pending edits drawn over a default-branch map (`map_edits.rs`, ADR 0005); none when it has none.
    pub edits: Option<crate::map_edits::PendingEdits>,
    /// The default branch's own map text while pending edits are drawn in `source`: what fog, history and staleness measure.
    #[serde(skip)]
    pub committed: Option<String>,
    /// The files the free check found that no part of the shown map owns, by folder, each placed by the scan's rule (`free_check`,
    /// spec #1092, "The free check and the chip"); empty before a check, and for a map that cannot be edited.
    pub new_files: Vec<system_map::FolderPlacement>,
    /// Parts whose only code is tests skipped by the shown map's extractors.
    pub skipped_test_parts: Vec<String>,
    /// The parts of the shown map that are drifted (`map_drift.rs`, spec #1092, "Drifted part"), by id in the map's order. Before the
    /// free check, only open flags are known.
    pub drifted: Vec<String>,
    /// First map's doubts about the shown purposes, independent of drift.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub not_verified: BTreeMap<String, String>,
    /// The shown map’s open flags, one row per affected part and item.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drift_flags: Vec<crate::map_drift::DriftFlag>,
    /// The check of what landed (spec #1683), while it runs or after it failed: `fog`, `unread` and `ratify` may lack the newest commits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landed_check: Option<LandedCheck>,
}

impl MapState {
    /// The map text fog, history and staleness measure: the default branch's own while pending edits are drawn in `source`, else
    /// `source`.
    pub fn measured(&self) -> Option<&str> {
        self.committed.as_deref().or(self.source.as_deref())
    }
}

/// Daniel's choices for one project, kept in the data folder: a saved `(x, y)` per part, actor or zone id, a tier per part id
/// that beats the map's own, and the zones he opened with the spots inside them. Every field may be missing in an older file.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserState {
    #[serde(default)]
    pub positions: BTreeMap<String, [f64; 2]>,
    /// Personal widths of resized parts and closed zones, in world pixels.
    #[serde(default)]
    pub widths: BTreeMap<String, f64>,
    /// Their heights (spec #1498). A width with no height was saved by an earlier build; a height with no width is ignored.
    #[serde(default)]
    pub heights: BTreeMap<String, f64>,
    #[serde(default)]
    pub tiers: BTreeMap<String, String>,
    /// What landed on the default branch since Daniel caught up (`fog.rs`).
    #[serde(default)]
    pub fog: crate::fog::FogState,
    /// The map's camera as Daniel last left it (#383); none until he first moves it.
    #[serde(default)]
    pub view: Option<View>,
    /// When Daniel last engaged with each part, and the baseline (`staleness.rs`).
    #[serde(default)]
    pub staleness: crate::staleness::Staleness,
    /// The zones Daniel opened on the Map view (spec #834), by id; a zone not listed is closed.
    #[serde(default)]
    pub open: BTreeSet<String>,
    /// Where each part sits inside its zone's open frame: zone id to part id to a point relative to the frame's corner.
    #[serde(default)]
    pub inside: BTreeMap<String, BTreeMap<String, [f64; 2]>>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    positions: BTreeMap<String, [f64; 2]>,
    inside: BTreeMap<String, BTreeMap<String, [f64; 2]>>,
    /// A null clears the id's saved size, here and in `heights`.
    widths: BTreeMap<String, Option<f64>>,
    heights: BTreeMap<String, Option<f64>>,
    view: Option<View>,
}

fn merge_sizes(saved: &mut BTreeMap<String, f64>, sizes: BTreeMap<String, Option<f64>>) {
    for (id, size) in sizes {
        match size {
            Some(size) => saved.insert(id, size),
            None => saved.remove(&id),
        };
    }
}

/// Validates the complete patch before the single locked read, merge and atomic replacement.
pub fn save_layout(file: &Path, project: &str, layout: Layout) -> Result<UserState, String> {
    if layout
        .positions
        .values()
        .chain(layout.inside.values().flat_map(BTreeMap::values))
        .flatten()
        .any(|n| !n.is_finite())
    {
        return Err("a position must be a number".into());
    }
    if layout
        .widths
        .values()
        .flatten()
        .any(|w| !(200.0..=528.0).contains(w))
    {
        return Err("a plate width must be between 200 and 528".into());
    }
    if layout
        .heights
        .values()
        .flatten()
        .any(|h| !(76.0..=304.0).contains(h))
    {
        return Err("a plate height must be between 76 and 304".into());
    }
    if layout
        .view
        .is_some_and(|v| ![v.scale, v.x, v.y].iter().all(|n| n.is_finite()) || v.scale <= 0.0)
    {
        return Err("a view is a positive scale and a finite x and y".into());
    }
    update_user(file, project, |user| {
        user.positions.extend(layout.positions);
        merge_sizes(&mut user.widths, layout.widths);
        merge_sizes(&mut user.heights, layout.heights);
        user.heights.retain(|id, _| user.widths.contains_key(id));
        for (zone, spots) in layout.inside {
            user.inside.entry(zone).or_default().extend(spots);
        }
        if let Some(view) = layout.view {
            user.view = Some(view);
        }
    })
}

/// Opens zone `zone` of `project` in `file`, or folds it (spec #834): a zone not in the open set is closed.
pub fn set_open(file: &Path, project: &str, zone: &str, open: bool) -> Result<UserState, String> {
    update_user(file, project, |user| {
        if open {
            user.open.insert(zone.to_string());
        } else {
            user.open.remove(zone);
        }
    })
}

/// Saves spots inside zones' open frames for `project` in `file`, zone id to part id to a point relative to the frame's corner,
/// keeping each zone's other parts; a spot that is not a finite number is refused.
pub fn save_inside(
    file: &Path,
    project: &str,
    inside: BTreeMap<String, BTreeMap<String, [f64; 2]>>,
) -> Result<UserState, String> {
    save_layout(
        file,
        project,
        Layout {
            inside,
            ..Layout::default()
        },
    )
}

/// Opens or folds a zone of `project` on the Map view, in the data folder.
pub fn map_set_open(project: String, zone: String, open: bool) -> Result<UserState, String> {
    set_open(&state_file()?, &project, &zone, open)
}

/// Saves spots inside zones of `project` in the data folder.
pub fn map_save_inside(
    project: String,
    inside: BTreeMap<String, BTreeMap<String, [f64; 2]>>,
) -> Result<UserState, String> {
    save_inside(&state_file()?, &project, inside)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CameraMode {
    Following,
    Fitted,
    // Older views were saved only after the user moved the camera.
    #[default]
    Yours,
}

/// The Map view's camera: a world point `p` shows at `p * scale + (x, y)` in the map area (`Camera` in `ui/types.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct View {
    #[serde(default)]
    pub mode: CameraMode,
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}

/// The longest a read of a project's repository may take.
pub(crate) const GIT_READ_LIMIT: Duration = Duration::from_secs(30);

/// What `git args` prints in `dir`, read within [`GIT_READ_LIMIT`]; else what went wrong, for a failed git its own message.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out =
        run_until(&mut run::git_args(dir, args), GIT_READ_LIMIT).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// Why the check of what landed (spec #1683) did not end: nothing it found is kept, and the next check does it all again.
#[derive(Debug)]
pub enum CheckFailed {
    /// Git did not answer a read: its arguments, the commit or ref it was of, and what went wrong.
    Git {
        read: Vec<String>,
        of: String,
        error: RunError,
    },
    /// What the check found could not be saved, with the reason.
    Save(String),
}

impl std::fmt::Display for CheckFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckFailed::Git { read, error, .. } => write!(f, "git {}: {error}", read.join(" ")),
            CheckFailed::Save(why) => write!(f, "not saved: {why}"),
        }
    }
}

/// [`git`] for the check of what landed, which must tell a git that failed from an answer; `of` is the commit or ref the read is of.
pub(crate) fn checked_git(repo: &Path, of: &str, args: &[&str]) -> Result<String, CheckFailed> {
    let out = run_until(&mut run::git_args(repo, args), GIT_READ_LIMIT);
    out.map(|out| String::from_utf8_lossy(&out.stdout).trim_end().to_string())
        .map_err(|error| CheckFailed::Git {
            read: args.iter().map(ToString::to_string).collect(),
            of: of.to_string(),
            error,
        })
}

/// [`checked_git`] for a question git answers "no" by its exit code 1: none then.
pub(crate) fn asked_git(
    repo: &Path,
    of: &str,
    args: &[&str],
) -> Result<Option<String>, CheckFailed> {
    match checked_git(repo, of, args) {
        Ok(said) => Ok(Some(said)),
        Err(CheckFailed::Git {
            error: RunError::Failed(out),
            ..
        }) if out.status.code() == Some(1) => Ok(None),
        Err(why) => Err(why),
    }
}

/// Whether `repo` is a shallow clone, whose history stops at a commit git shows with no parent.
pub(crate) fn is_shallow(repo: &Path) -> bool {
    git(repo, &["rev-parse", "--is-shallow-repository"]).is_ok_and(|said| said == "true")
}

/// The ref the map is read from, and a note when it is not `origin`'s: `origin/HEAD`'s target, else the local `main` or
/// `master`, else none.
pub fn default_ref(repo: &Path) -> Option<(String, Option<String>)> {
    let (reference, note, _) = named_default(repo).ok()??;
    Some((reference, note))
}

/// The default branch's ref, its note, and a local one's commit, which naming it asks for.
type Named = (String, Option<String>, Option<String>);

/// The default branch, none when git says that there is none; asked of git only when [`ref_files`] moved since it last answered.
fn named_default(repo: &Path) -> Result<Option<Named>, CheckFailed> {
    static NAMES: Kept<PathBuf, Vec<String>, Option<Named>> = Kept::new(32);
    let ask = |args: &[&str]| asked_git(repo, args.last().unwrap_or(&""), args);
    NAMES.get(
        &repo.to_path_buf(),
        || ref_files(repo),
        || {
            let head = ask(&["symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD"])?;
            if let Some(head) = head.filter(|head| !head.is_empty()) {
                return Ok(Some((head, None, None)));
            }
            for name in ["main", "master"] {
                let branch = format!("refs/heads/{name}");
                if let Some(commit) = ask(&["rev-parse", "--verify", "-q", &branch])? {
                    let note = format!("origin/HEAD is not set, so this is the local {name}");
                    return Ok(Some((name.to_string(), Some(note), Some(commit))));
                }
            }
            Ok(None)
        },
    )
}

/// The default branch as one read of git found it.
#[derive(Clone)]
pub(crate) struct DefaultBranch {
    /// As [`default_ref`] gives it, with its note.
    reference: String,
    note: Option<String>,
    /// The commit it was at; none when git did not give it.
    pub commit: Option<String>,
}

/// Where a repository's default branch is, as one read of git found it (spec #1683, "Ask once"). A map read, and a check of what
/// landed, reads it once and hands it to all that needs it, so its whole answer is about the same commits. The next read asks git again
/// only when a ref moved ([`ref_files`]).
pub(crate) struct Refs {
    /// The branch the map is read from; none when the repository has none.
    pub default: Option<DefaultBranch>,
    /// The commit of the local branch of the same name, when the default one is `origin`'s and there is one.
    pub local: Option<String>,
    /// The commit fog and This week walk to (#1377): the local default branch's when it holds `origin`'s tip (equal or ahead), so a local
    /// commit counts before its push; `origin`'s when local is behind, has diverged or is missing; the local one's when `origin/HEAD` is
    /// unset. The map's text still comes from `default` (ADR 0005).
    pub walked: Option<String>,
    /// The first question git did not answer. The map takes it for a "no"; the check of what landed fails by it.
    failed: Option<CheckFailed>,
    /// When they were known to be so: git had answered, or the ref files still stood.
    read: Instant,
}

/// What git answered of a repository's refs: [`Refs::default`], [`Refs::local`] and [`Refs::walked`].
type Answered = (Option<DefaultBranch>, Option<String>, Option<String>);

/// The files that say where the branches [`Refs`] is about are, as they are now: a ref's own file by its text, size and time, so one that
/// moved away and back counts too, and the files git writes whole by their size and time. None when they do not say it all, so git must
/// be asked.
fn ref_files(repo: &Path) -> Option<Vec<String>> {
    let common = studio_workbench::common_dir(repo).ok()?;
    let missing = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    let stamp = |name: &str| match std::fs::metadata(common.join(name)) {
        Ok(file) => Some(format!("{} {:?}", file.len(), file.modified().ok()?)),
        Err(e) => missing(&e).then(String::new),
    };
    let text = |name: &str| match std::fs::read_to_string(common.join(name)) {
        Ok(text) => Some(text),
        Err(e) => missing(&e).then(String::new),
    };
    // A clone made whole changes what is an ancestor of what; so does a replaced commit, which nothing here says.
    let shallow = stamp("shallow")?;
    if common.join("refs/replace").exists() || common.join("info/grafts").exists() {
        return None;
    }
    // `reftable` keeps every ref in the tables this list names.
    let tables = text("reftable/tables.list")?;
    if !tables.is_empty() {
        return Some(vec![tables, stamp("reftable/tables.list")?, shallow]);
    }
    let head = text("refs/remotes/origin/HEAD")?;
    let mut said = vec![stamp("refs/remotes/origin/HEAD")?, shallow];
    let mut branches = vec!["refs/heads/main".into(), "refs/heads/master".into()];
    if !head.is_empty() {
        let name = head.trim_end().strip_prefix("ref: refs/remotes/origin/")?;
        branches.extend([
            format!("refs/remotes/origin/{name}"),
            format!("refs/heads/{name}"),
        ]);
    }
    said.push(head);
    for branch in &branches {
        let at = text(branch)?;
        // A ref to another one moves with that one.
        if at.starts_with("ref: ") {
            return None;
        }
        said.extend([at, stamp(branch)?]);
    }
    // Last, as git reads them: a ref packed meanwhile is in one or the other.
    said.push(stamp("packed-refs")?);
    Some(said)
}

impl Refs {
    /// As git has them now; asked of git only when [`ref_files`] moved since it last answered.
    pub(crate) fn read(repo: &Path) -> Self {
        static REFS: Kept<PathBuf, Vec<String>, Answered> = Kept::new(32);
        let ask = || {
            let refs = Self::ask(repo);
            if refs.failed.is_some() {
                return Err(Box::new(refs));
            }
            Ok((refs.default, refs.local, refs.walked))
        };
        match REFS.get(&repo.to_path_buf(), || ref_files(repo), ask) {
            Ok((default, local, walked)) => Self {
                default,
                local,
                walked,
                failed: None,
                read: Instant::now(),
            },
            Err(refs) => *refs,
        }
    }

    fn ask(repo: &Path) -> Self {
        let failed = std::cell::RefCell::new(None);
        let ask = |args: &[&str]| {
            asked_git(repo, args.last().unwrap_or(&""), args).unwrap_or_else(|why| {
                failed.borrow_mut().get_or_insert(why);
                None
            })
        };
        let named = named_default(repo).unwrap_or_else(|why| {
            failed.borrow_mut().get_or_insert(why);
            None
        });
        let default = named.map(|(reference, note, commit)| DefaultBranch {
            commit: commit.or_else(|| ask(&["rev-parse", &reference])),
            reference,
            note,
        });
        let local = (default.as_ref())
            .and_then(|branch| local_of(&branch.reference, branch.note.as_deref()))
            .and_then(|local| ask(&["rev-parse", "--verify", "-q", &local]));
        let origins = default.as_ref().and_then(|branch| branch.commit.clone());
        let walked = match (&origins, &local) {
            (Some(origins), Some(local))
                if origins == local
                    || ask(&["merge-base", "--is-ancestor", origins, local]).is_some() =>
            {
                Some(local.clone())
            }
            _ => origins,
        };
        Self {
            default,
            local,
            walked,
            failed: failed.into_inner(),
            read: Instant::now(),
        }
    }

    /// These refs when git answered every question, else the first it did not.
    pub(crate) fn answered(mut self) -> Result<Self, CheckFailed> {
        self.failed.take().map_or(Ok(self), Err)
    }

    /// Whether git answered every question.
    pub(crate) fn is_answered(&self) -> bool {
        self.failed.is_none()
    }

    /// The commit the default branch was at.
    pub(crate) fn commit(&self) -> Option<&str> {
        self.default.as_ref()?.commit.as_deref()
    }

    /// The commits a check of what landed is about.
    fn tips(&self) -> Tips {
        match (&self.walked, self.commit()) {
            _ if !self.is_answered() => Tips::Unknown,
            (Some(walked), Some(default)) => Tips::At(walked.clone(), default.to_string()),
            _ => Tips::NoBranch,
        }
    }
}

/// Where `head`, an open PR's, left the default branch ([`default_ref`]), else why that cannot be told.
pub(crate) fn branch_base(repo: &Path, head: &str) -> Result<String, String> {
    let (reference, _) = default_ref(repo).ok_or("the repository has no default branch")?;
    let base = asked_git(repo, head, &["merge-base", &reference, head]);
    let base = base.map_err(|why| match why {
        CheckFailed::Git { error, .. } => error.to_string(),
        CheckFailed::Save(why) => why,
    })?;
    base.ok_or_else(|| {
        if is_shallow(repo) {
            format!(
                "This clone is shallow: its history does not reach back to where the PR left {reference}. `git fetch --unshallow` gets the rest."
            )
        } else {
            format!("The PR and {reference} have no commit in common.")
        }
    })
}

/// What a walk compares `commit` with: its `first_parent`, none for a root commit. A shallow clone shows its oldest commit as one too, and
/// git fails on that one's `^`.
pub(crate) fn compared_with(repo: &Path, commit: &str, first_parent: &str) -> Option<String> {
    match first_parent {
        "" if !is_shallow(repo) => None,
        "" => Some(format!("{commit}^")),
        parent => Some(parent.to_string()),
    }
}

/// The local branch of the same name as `reference`, a [`default_ref`] with its `note`, when that is `origin`'s (`origin/main`:
/// `refs/heads/main`, which may not exist).
fn local_of(reference: &str, note: Option<&str>) -> Option<String> {
    if note.is_some() {
        return None;
    }
    let (_, name) = reference.split_once('/')?;
    Some(format!("refs/heads/{name}"))
}

/// [`Refs::walked`], for what needs nothing else of them; an error when git did not say where it is.
pub(crate) fn walked_tip(repo: &Path) -> Result<Option<String>, String> {
    let refs = Refs::read(repo);
    match refs.failed {
        Some(why) if refs.walked.is_none() => Err(why.to_string()),
        _ => Ok(refs.walked),
    }
}

/// Reads the map `repo` shows, with no user state yet: its Personal map (ADR 0006), unless the user chose the team's ([`read_team`]) or
/// there is none.
///
/// A folder in no git repository has no map: `Status::NotGit`. Only the default branch is fetched, by `map_state`; the others are read
/// as they are.
pub fn read_map(repo: &Path) -> MapState {
    read_map_at(repo, &Refs::read(repo))
}

/// [`read_map`] with the default branch as `refs` has it.
pub(crate) fn read_map_at(repo: &Path, refs: &Refs) -> MapState {
    read_from(
        repo,
        || refs.default.clone(),
        pending_file,
        crate::personal_map::chosen,
    )
}

/// The team's map, for what is about a commit, a pull request or CI, from the first source that has one (#753, "Reading the map"):
/// 1. `system-map.json` on the default branch, which wins whenever it is there (spec #306, "Single commit of truth");
/// 2. else the file in the main checkout's working tree, as the user's own agent wrote it;
/// 3. else the accepted map waiting on its draft PR, in the data folder (`pending_file`).
///
/// A repository with none of them has its Personal map read instead. What is drawn or placed on the screen takes `read_map`.
pub(crate) fn read_team(repo: &Path) -> MapState {
    read_team_at(repo, &Refs::read(repo))
}

/// [`read_team`] with the default branch as `refs` has it.
pub(crate) fn read_team_at(repo: &Path, refs: &Refs) -> MapState {
    let team = |_: &str| crate::personal_map::Which::Team;
    read_from(repo, || refs.default.clone(), pending_file, team)
}

/// The map `which` names of `repo`, whatever the user chose; the other one when it has none ([`MapState::personal`] says which it is).
pub(crate) fn read_which(repo: &Path, which: crate::personal_map::Which) -> MapState {
    let refs = Refs::read(repo);
    read_from(repo, || refs.default.clone(), pending_file, |_| which)
}

/// The map of a repository that never committed one, for its PR briefs (#753, "PR briefs while the map is not committed"): the
/// map [`read_team`] reads from the checkout or a pending PR; none when it reads the default branch's, or none.
pub(crate) fn uncommitted_map(repo: &Path) -> Option<String> {
    let read = read_team(repo);
    match read.from {
        Some(ReadFrom::Checkout | ReadFrom::PendingPr) => read.source,
        _ => None,
    }
}

/// The map the Map view shows for `repo` ([`read_checked`]): a default-branch map with its pending edits drawn in `source`. Update map
/// (`map_draft.rs`) reads its scope from it.
pub fn read_shown(repo: &Path) -> MapState {
    read_checked(repo, &Refs::read(repo), pending_file)
}

/// `read_map` as the Map view shows it: for a `checkout` map that reads, also the problems the map check finds with it in the working
/// tree, for the banner over the map. The default branch's map gets none, since CI owns that; nor do the other readers, which need only the map.
/// A default-branch map is drawn with its pending edits (`map_edits::drawn`), its own text kept in `committed`.
fn read_checked(
    repo: &Path,
    refs: &Refs,
    pending: impl FnOnce(&str) -> Option<PathBuf>,
) -> MapState {
    let chosen = crate::personal_map::chosen;
    let mut state = read_from(repo, || refs.default.clone(), pending, chosen);
    crate::map_drift::date_parts(&state);
    state.history = state
        .source
        .as_deref()
        .and_then(|text| crate::history::Version::of(refs, text));
    if state.status == Status::None
        && let Ok(main) = studio_workbench::main_checkout(repo)
        && let Some(file) = crate::pr_briefs::project_path("first-map", &main)
        && let Ok(Some(copy)) =
            crate::personal_map::read_backup(&crate::personal_map::backup_file(&file))
    {
        state.backup = Some(if copy.set_aside {
            "set-aside"
        } else {
            "available"
        });
    }
    if state.from == Some(ReadFrom::DefaultBranch)
        && state.status == Status::Loaded
        && let Ok(main) = studio_workbench::main_checkout(repo)
        && let (Some(commit), Some(committed)) = (&state.commit, &state.source)
        && let Some((map, edits)) = crate::map_edits::drawn(&main, commit, committed)
    {
        if let Some(map) = map {
            state.committed = state.source.replace(map);
        }
        state.edits = Some(edits);
    }
    if state.status == Status::Loaded
        && let Some(file) = &state.file
        && let Ok(main) = studio_workbench::main_checkout(repo)
    {
        let root = Path::new(&main);
        if !state.personal {
            state.ignored_by = crate::personal_map::visibility(root).1;
        }
        // The file as it is, not `source`: the check also says what an older version's map needs.
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string());
        let checked = text.and_then(|text| Ok((checkout_files(root)?, text)));
        state.problems = match checked {
            Ok((files, text)) => system_map::check_text(root, files, &text).problems,
            Err(why) => vec![why],
        };
    }
    if let Ok(main) = studio_workbench::main_checkout(repo) {
        state.moved = crate::personal_map::moved(repo, &main);
        state.root_map = crate::personal_map::root_map(&main);
    }
    if state.status == Status::Loaded
        && let Some(shown) = &state.source
    {
        state.not_verified = crate::map_drift::not_verified(&state.project, shown);
    }
    state
}

/// The files the checks plotkeeper runs on the checkout at `root` list (#1096): the tracked ones plus the untracked ones git does
/// not ignore, so a setup file plotkeeper wrote into `ignored` matches before it is committed and a folder an agent just created
/// shows as unowned. CI's `map check` lists the tracked files only: there they are committed.
pub(crate) fn checkout_files(root: &Path) -> Result<Vec<String>, String> {
    let mut files = system_map::tracked_files(root)?;
    let untracked = run_until(
        run::git(root).args(["ls-files", "-z", "--others", "--exclude-standard"]),
        GIT_READ_LIMIT,
    )
    .map_err(|error| format!("git ls-files failed in {}: {error}", root.display()))?;
    files.extend(
        untracked
            .stdout
            .split(|&b| b == 0)
            .filter(|name| !name.is_empty())
            .map(|name| String::from_utf8_lossy(name).into_owned()),
    );
    files.sort();
    files.dedup();
    Ok(files)
}

/// The accepted map waiting on its draft PR (#753, "Open a draft PR"), as that flow keeps it (`map_draft.rs`): the PR's `number` and
/// `branch`, whether it was `closed` unmerged, the `map`'s text, and, once closed, the Open a draft PR from it that pushed and
/// stopped short.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct PendingFile {
    pub number: u64,
    #[serde(default)]
    pub branch: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    pub map: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<crate::map_draft::Opening>,
}

/// Where the map waiting on a draft PR is kept for the project whose main checkout is `main`: `first-map/<project>.pending.json` in
/// the data folder.
pub fn pending_file(main: &str) -> Option<PathBuf> {
    crate::pr_briefs::project_path("first-map", main)
        .map(|path| path.with_extension("pending.json"))
}

/// The text of the map in `file`; none when there is no such file, else why it cannot be read.
fn text_in(file: &Path) -> Option<Result<String, String>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Some(Ok(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => Some(Err(format!("cannot read it ({error})"))),
    }
}

/// The pending file `file`; none when there is none, or it is not one this build reads, which is logged.
pub(crate) fn read_pending(file: &Path) -> Option<PendingFile> {
    let text = std::fs::read_to_string(file).ok()?;
    match serde_json::from_str::<PendingFile>(&text) {
        Ok(found) => Some(found),
        Err(why) => {
            log::warn!("map: {} does not read: {why}", file.display());
            None
        }
    }
}

/// Where a map was found, its text or why it cannot be read, and for a `checkout` one its file.
type Found = (ReadFrom, Result<String, String>, Option<PathBuf>);

/// The team's map of the main checkout `main`, in [`read_team`]'s order, with the default branch's text in `committed` and the
/// checkout's in `at_root`; and the draft PR it waits on, when that is where it is.
fn team_source(
    main: &str,
    committed: Option<String>,
    at_root: Option<Result<String, String>>,
    pending: impl FnOnce(&str) -> Option<PathBuf>,
) -> (Option<Found>, Option<PendingPr>) {
    if let Some(text) = committed {
        return (Some((ReadFrom::DefaultBranch, Ok(text), None)), None);
    }
    let checkout = crate::personal_map::team_file(Path::new(main));
    if let Some(text) = at_root {
        return (Some((ReadFrom::Checkout, text, Some(checkout))), None);
    }
    let Some(found) = pending(main).as_deref().and_then(read_pending) else {
        return (None, None);
    };
    let waiting = PendingPr {
        number: found.number,
        closed: found.closed,
        path: checkout.display().to_string(),
        pr_muted: None,
    };
    (
        Some((ReadFrom::PendingPr, Ok(found.map), None)),
        Some(waiting),
    )
}

/// The state of the folder `repo` with nothing of its map read yet.
fn unread(repo: &Path) -> MapState {
    MapState {
        project: repo.display().to_string(),
        main: String::new(),
        status: Status::None,
        source: None,
        from: None,
        file: None,
        personal: false,
        other_map: None,
        moved: false,
        root_map: None,
        import: None,
        ignored_by: None,
        backup: None,
        pending: None,
        problems: Vec::new(),
        reference: None,
        commit: None,
        history: None,
        note: None,
        user: UserState::default(),
        fog: BTreeMap::new(),
        unread: BTreeMap::new(),
        next: None,
        ci: None,
        ready: Vec::new(),
        pr_consent: crate::settings::PrConsent::Ask,
        reviews_alone: false,
        ratify: Vec::new(),
        runs: crate::runner::Runs::default(),
        catch_ups: BTreeMap::new(),
        stale: BTreeMap::new(),
        stale_why: BTreeMap::new(),
        pre_flight: None,
        micro_worlds: crate::micro_worlds::WorldsState::default(),
        law_patches: Vec::new(),
        law_estimate: None,
        edits: None,
        committed: None,
        new_files: Vec::new(),
        skipped_test_parts: Vec::new(),
        drifted: Vec::new(),
        not_verified: BTreeMap::new(),
        drift_flags: Vec::new(),
        landed_check: None,
    }
}

/// `read_map` with the default branch given by `default`, asked only in a git repository, and the pending file and the user's choice of
/// each main checkout by `pending` and `chosen`.
fn read_from(
    repo: &Path,
    default: impl FnOnce() -> Option<DefaultBranch>,
    pending: impl FnOnce(&str) -> Option<PathBuf>,
    chosen: impl FnOnce(&str) -> crate::personal_map::Which,
) -> MapState {
    use crate::personal_map::Which;
    let mut state = unread(repo);
    let Ok(main) = studio_workbench::main_checkout(repo) else {
        state.status = Status::NotGit;
        state.note = Some("not a git repository: no map".into());
        return state;
    };
    state.main.clone_from(&main);
    // The default branch's ref and commit stay known whichever source the map comes from: micro-worlds build at that commit.
    let committed = match default() {
        Some(branch) => {
            state.commit = branch.commit;
            state.note = branch.note;
            state.reference = Some(branch.reference);
            // A missing file reads on; so does any other failure of `git show`, since the commit was just found.
            (state.commit.as_ref()).and_then(|commit| crate::history::map_text(repo, commit))
        }
        None => {
            state.note = Some("this repository has no default branch to read".into());
            None
        }
    };
    let root = Path::new(&main);
    // The root before the Git folder: a map on its way from the one to the other (`personal_map::move_in`) is in one of them.
    let at_root = match committed {
        None => text_in(&crate::personal_map::team_file(root)),
        Some(_) => None,
    };
    let mine = crate::personal_map::held(repo)
        .and_then(|file| Some((ReadFrom::Checkout, text_in(&file)?, Some(file))));
    // Beside a Personal map, a map at the root that Git does not track is no team's (`MapState::root_map`). Nor is an older hidden one,
    // once the user started over.
    let at_root = at_root.filter(|text| match (&mine, text) {
        (Some(_), _) => crate::personal_map::tracked(root),
        (None, Ok(text)) => !crate::personal_map::left_hidden(root, text),
        (None, Err(_)) => true,
    });
    let (team, waiting) = team_source(&main, committed, at_root, pending);
    let (from, text, file) = match (mine, team) {
        (Some(mine), None) => {
            state.personal = true;
            mine
        }
        (Some(mine), Some(_)) if chosen(&main) == Which::Mine => {
            (state.personal, state.other_map) = (true, Some(Which::Team));
            mine
        }
        (mine, Some(team)) => {
            // One that an earlier version hid at the root, and that could not move from there.
            state.personal =
                mine.is_none() && team.2.is_some() && crate::personal_map::hidden(root);
            state.other_map = mine.map(|_| Which::Mine);
            state.pending = waiting;
            team
        }
        (None, None) => return state,
    };
    (state.from, state.file) = (Some(from), file);
    // A version 1 map is stored converted, so everything after reads version 2 only.
    match text.and_then(|text| readable(&text)) {
        Ok(text) => {
            state.status = Status::Loaded;
            state.source = Some(text);
        }
        Err(problem) => {
            state.status = Status::Unreadable;
            state.note = Some(format!("{MAP_FILE} does not read: {problem}"));
        }
    }
    state
}

/// The map file's `text` as version 2, when it reads as a map: `convert` and `parse_lenient` accept it, whatever `check` says
/// (#753, "Readable vs unreadable"); else its first problem.
pub(crate) fn readable(text: &str) -> Result<String, String> {
    system_map::convert(text).and_then(|text| system_map::parse_lenient(&text).map(|_| text))
}

/// The outcome of a guarded fetch.
#[derive(Debug, PartialEq)]
pub enum Fetched {
    Done,
    /// Within the cooldown, or one is running.
    Skipped,
    Failed(String),
}

/// The per-repository cooldown and in-flight lock of `git fetch`, so rapid focus changes never spam it.
#[derive(Default)]
pub struct Fetches(Mutex<HashMap<String, Slot>>);

#[derive(Default)]
struct Slot {
    last: Option<Instant>,
    running: bool,
    /// Whether the last fetch that finished passed.
    passed: bool,
}

/// Marks the fetch of its repository as no longer running when dropped.
struct Running<'a>(&'a Fetches, &'a str);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(self.1.to_string())
            .or_default()
            .running = false;
    }
}

impl Fetches {
    /// Runs `fetch` for `repo` unless one is running or the last began within `COOLDOWN` of `now`.
    pub fn run(
        &self,
        repo: &str,
        now: Instant,
        fetch: impl FnOnce() -> Result<(), String>,
    ) -> Fetched {
        self.run_after(repo, now, COOLDOWN, fetch)
    }

    /// Whether the last fetch of `repo` that finished passed, whichever trigger ran it.
    pub fn passed(&self, repo: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(repo)
            .is_some_and(|slot| slot.passed)
    }

    /// As `run`, with its own `cooldown`: zero asks at once unless one is running.
    pub fn run_after(
        &self,
        repo: &str,
        now: Instant,
        cooldown: Duration,
        fetch: impl FnOnce() -> Result<(), String>,
    ) -> Fetched {
        {
            let mut slots = self.0.lock().unwrap();
            let slot = slots.entry(repo.to_string()).or_default();
            let cooling = slot
                .last
                .is_some_and(|at| now.saturating_duration_since(at) < cooldown);
            if slot.running || cooling {
                return Fetched::Skipped;
            }
            slot.running = true;
            slot.last = Some(now);
            drop(slots);
        }
        // The lock is not held while git runs, so a second trigger meets `running`; the guard clears it even if `fetch` panics.
        let _running = Running(self, repo);
        let result = fetch();
        drop(_running);
        if let Some(slot) = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_mut(repo)
        {
            slot.passed = result.is_ok();
        }
        match result {
            Ok(()) => Fetched::Done,
            Err(e) => Fetched::Failed(e),
        }
    }
}

pub(crate) fn state_file() -> Result<PathBuf, String> {
    let home = std::env::home_dir().ok_or("no home folder")?;
    Ok(studio_hook::data_dir(&home).join(STATE_FILE))
}

/// Daniel's state for `project` from `file`; a missing or unreadable file is an empty state.
pub fn read_user(file: &Path, project: &str) -> UserState {
    crate::json_file::read_project(file, project)
}

/// Serialises the writes, so two changes never lose one another.
static WRITING: Mutex<()> = Mutex::new(());

/// Changes `project`'s state in `file` with `change`, keeping the other projects' and any fields this build does not know,
/// written by a temporary file and a rename.
pub fn update_user(
    file: &Path,
    project: &str,
    change: impl FnOnce(&mut UserState),
) -> Result<UserState, String> {
    Ok(crate::json_file::update_json_file(
        file,
        STATE_FILE,
        &WRITING,
        project,
        change,
        |_| {},
    )?)
}

/// Fetches `origin` for `project` through the cooldown, following nothing. A failure is logged quietly and the refs stay as they were.
fn fetch(fetches: &Fetches, project: &str) -> Fetched {
    let result = fetches.run(project, Instant::now(), || {
        studio_workbench::fetch(Path::new(project))
    });
    if let Fetched::Failed(why) = &result {
        log::warn!("map: fetch of {project} failed: {why}");
    }
    result
}

/// The Map view's `fetch` of `project` at `now` through the cooldown, then the lookup of the draft PR an accepted map waits on
/// (`follow`) under a cooldown and in-flight guard of its own, told whether the project's last fetch passed: this one, or one a
/// session's turn end ran (`part_catch_ups::turn_end`), which shares the fetch's cooldown, so turn ends never keep the PR from being
/// followed. A failure is logged quietly and the refs stay as they were.
fn fetch_and_follow(
    fetches: &Fetches,
    project: &str,
    now: Instant,
    fetch: impl FnOnce() -> Result<(), String>,
    follow: impl FnOnce(bool),
) -> Fetched {
    let result = fetches.run(project, now, fetch);
    if let Fetched::Failed(why) = &result {
        log::warn!("map: fetch of {project} failed: {why}");
    }
    // Its slot is the follow's alone: `fetch`, a fetch after a merge, never takes it.
    fetches.run(&format!("{project}\npending PR"), now, || {
        follow(fetches.passed(project));
        Ok(())
    });
    result
}

/// The Map view's fetch on a thread of its own (#1082), so the map answers at once from the refs as last fetched:
/// `fetch_and_follow`, then `then`, told what the fetch did and whether it moved the default branch's commit (`head`, read just
/// before a fetch that runs and after it). Returns the thread.
fn fetch_later(
    fetches: Arc<Fetches>,
    project: String,
    fetch: impl FnOnce() -> Result<(), String> + Send + 'static,
    head: impl Fn() -> Option<String> + Send + 'static,
    follow: impl FnOnce(bool) + Send + 'static,
    then: impl FnOnce(Fetched, bool) + Send + 'static,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut before = None;
        let fetch = || {
            before = Some(head());
            fetch()
        };
        let fetched = fetch_and_follow(&fetches, &project, Instant::now(), fetch, follow);
        let moved = before.is_some_and(|before| before != head());
        then(fetched, moved);
    })
}

/// After the Map view's fetch of `project`, done or skipped: what landed is checked, and a project's first open starts its fog clear at
/// the fetched tip. A fetch that `moved` the default branch, and a check that ended, draw the map again.
fn landed(app: &Arc<crate::App>, project: &str, moved: bool) {
    let Ok(file) = state_file() else { return };
    if read_user(&file, project).fog.processed.is_none()
        && let Err(why) = crate::fog::refresh(Path::new(project), &file, project, true)
    {
        log::warn!("map: the mist of {project} was not started: {why}");
    }
    let checked = check_landed(app, project, &file, false);
    if moved || checked {
        app.events.emit("map-landed", project.into());
    }
}

/// What the map says of the check of what landed (spec #1683); `LandedCheck` in `ui/types.ts`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum LandedCheck {
    Checking,
    /// The words of Why?: what the failure means for the map, what happened, and what to do, with a command to run when there is one.
    Failed {
        means: String,
        why: String,
        fix: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        command: Option<String>,
    },
}

/// The commits a check of what landed is about.
#[derive(PartialEq)]
enum Tips {
    /// Git did not say.
    Unknown,
    /// The repository has no default branch.
    NoBranch,
    /// The walked branch's tip and the default branch's.
    At(String, String),
}

/// The check of what landed, one at a time per project (spec #1683): the walk that files the mist (`fog::refresh`), then the map changes
/// that wait for a decision (`ratify::read_changes`). The map's read starts it behind its answer; the thread after a fetch and the end of
/// an agent's turn run it themselves. The state is kept in memory only.
#[derive(Default)]
pub struct LandedChecks(Mutex<HashMap<String, LandedSlot>>);

#[derive(Default)]
struct LandedSlot {
    running: bool,
    /// A call came while the check ran, so it looks once more whether the tips moved before it ends.
    again: bool,
    /// The last check that ended.
    ended: Option<LandedEnd>,
}

struct LandedEnd {
    /// The tips it was of, and when it began to read them.
    tips: Tips,
    read: Instant,
    /// Why it failed, when it did.
    failed: Option<LandedCheck>,
}

/// What a call to look at a project's check is told: what the map says of it, and the check when it is this call's to run.
type Looked = (Option<LandedCheck>, Option<LandedClaim>);

/// The right to run a project's one check. Dropped before the check ended (its thread panicked, or was never started), it frees the
/// project, which never stays at "checking".
struct LandedClaim {
    checks: Arc<LandedChecks>,
    project: String,
    ended: bool,
}

impl Drop for LandedClaim {
    fn drop(&mut self) {
        if !self.ended
            && let Some(slot) = self.checks.slots().get_mut(&self.project)
        {
            slot.running = false;
            slot.again = false;
        }
    }
}

impl LandedChecks {
    fn slots(&self) -> std::sync::MutexGuard<'_, HashMap<String, LandedSlot>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Looks at `project`'s check, whose branches are at `refs`; `needed`: something landed was not checked. A running one is left to
    /// it. One that ended at these tips is not run again, so the redraw it causes never starts it, unless it failed and `again` asks.
    /// Nor is one that read the branches after `refs` did: these are no newer than what it checked.
    fn look(self: &Arc<Self>, project: &str, refs: &Refs, needed: bool, again: bool) -> Looked {
        let mut slots = self.slots();
        let slot = slots.entry(project.to_string()).or_default();
        if slot.running {
            slot.again = true;
            return (Some(LandedCheck::Checking), None);
        }
        if !needed {
            return (None, None);
        }
        if let Some(end) = &slot.ended
            && (end.read >= refs.read
                || (end.tips == refs.tips() && !(again && end.failed.is_some())))
        {
            return (end.failed.clone(), None);
        }
        slot.running = true;
        drop(slots);
        let claim = LandedClaim {
            checks: self.clone(),
            project: project.to_string(),
            ended: false,
        };
        (Some(LandedCheck::Checking), Some(claim))
    }
}

impl LandedClaim {
    /// Runs `check`, which says why it failed, on the refs `read` gives, and again while their tips moved since it began. No lock is
    /// held while either runs.
    fn run(mut self, read: impl Fn() -> Refs, check: impl Fn(Refs) -> Option<LandedCheck>) {
        let mut last: Option<LandedEnd> = None;
        loop {
            // Read once the project is claimed: refs from before could be older than what the last check processed.
            let began = Instant::now();
            let refs = read();
            let tips = refs.tips();
            let failed = match last {
                Some(end) if end.tips == tips => end.failed,
                _ => check(refs),
            };
            last = Some(LandedEnd {
                tips,
                read: began,
                failed,
            });
            let mut slots = self.checks.slots();
            let slot = slots.entry(self.project.clone()).or_default();
            // Looked at and ended under one lock, so a call after it starts a check of its own.
            if std::mem::take(&mut slot.again) {
                continue;
            }
            slot.running = false;
            slot.ended = last;
            drop(slots);
            self.ended = true;
            return;
        }
    }
}

/// Whether something landed on `tips` that `user`'s mist does not have, or whose map changes are not `known`. Nothing is, before the
/// project's first open started its mist. `user` is read before the tips: a mark read after them may have moved past them.
fn landed_unchecked(user: &UserState, tips: &Tips, known: bool) -> bool {
    let fog = &user.fog;
    let walked = match tips {
        Tips::At(walked, _) => fog.processed.as_ref() == Some(walked),
        Tips::NoBranch => true,
        Tips::Unknown => false,
    };
    fog.processed.is_some() && !(walked && fog.reviews_started && known)
}

/// Checks what landed in `project` on this thread, unless a check of it runs, which then looks once more. `again`: also after a failure
/// at the same tips. Whether a check ended here, so the map must be read again.
pub(crate) fn check_landed(app: &crate::App, project: &str, file: &Path, again: bool) -> bool {
    let user = read_user(file, project);
    if user.fog.processed.is_none() {
        return false;
    }
    let refs = Refs::read(Path::new(project));
    let (_, known) = pending_ratify(app, project, &refs);
    let needed = landed_unchecked(&user, &refs.tips(), known);
    let (_, claim) = app.landed.look(project, &refs, needed, again);
    claim.is_some_and(|claim| {
        run_landed(app, claim, file);
        true
    })
}

/// Runs the claimed check of what landed: the walk, then the map changes.
fn run_landed(app: &crate::App, claim: LandedClaim, file: &Path) {
    let project = claim.project.clone();
    let repo = Path::new(&project);
    let check = |refs: Refs| {
        let walked = refs.answered().and_then(|refs| {
            crate::fog::refresh_to(repo, &refs, file, &project)?;
            Ok(refs)
        });
        let (means, failed) = match walked {
            Err(failed) => {
                let walked = read_user(file, &project).fog.processed;
                let up_to = short(walked.as_deref().unwrap_or_default());
                (
                    format!(
                        "The map works, and its mist is complete up to {up_to}. What landed after that may not show yet."
                    ),
                    failed,
                )
            }
            Ok(refs) => {
                let read = ratify_project(&project)
                    .map_err(CheckFailed::Save)
                    .and_then(|mine| crate::ratify::read_changes(&app.changes, repo, &refs, &mine));
                (
                    "The map works and its mist is up to date. Map changes that wait for your decision may be missing.".into(),
                    read.err()?,
                )
            }
        };
        let (why, fix, command) = failed_words(repo, &failed);
        // All that Why? says, then the whole of what git printed.
        let run = command.as_deref().unwrap_or("nothing to run");
        log::warn!(
            "map: what landed in {project} was not checked. {means} {why} {fix} ({run}) {failed}"
        );
        Some(LandedCheck::Failed {
            means,
            why,
            fix: fix.into(),
            command,
        })
    };
    claim.run(|| Refs::read(repo), check);
}

/// What Why? says of a failed check: what happened, what to do, and the command to run for it.
fn failed_words(repo: &Path, failed: &CheckFailed) -> (String, &'static str, Option<String>) {
    let (read, of, error) = match failed {
        CheckFailed::Git { read, of, error } => (read, of, error),
        CheckFailed::Save(why) => {
            return (
                format!("plotkeeper could not save what it found: {why}"),
                "Check that the disk has room and that plotkeeper may write to its data folder, then try again.",
                None,
            );
        }
    };
    match error {
        RunError::Start(_) => (
            "plotkeeper could not start git.".into(),
            "Run this in a terminal. If it fails, install git or put it on the PATH, then restart plotkeeper.",
            Some("git --version".into()),
        ),
        RunError::TimedOut(limit) => (
            format!("Git did not answer within {} s.", limit.as_secs()),
            "The computer may be busy. Try again when it is calmer.",
            None,
        ),
        RunError::Failed(_) if is_shallow(repo) => (
            format!(
                "This clone is shallow: git lacks the history around {}.",
                short(of)
            ),
            "Run this in the project's folder, then try again.",
            Some("git fetch --unshallow".into()),
        ),
        RunError::Failed(_) => {
            // Git may print how to call it after what went wrong.
            let said = error.to_string();
            let wrong = |line: &&str| line.starts_with("fatal:") || line.starts_with("error:");
            let last = (said.lines().rfind(wrong).or(said.lines().next_back()))
                .unwrap_or_default()
                .trim();
            (
                format!("Git could not read {}: {last}", short(of)),
                "Run this in the project's folder to see the same failure. If git names a missing object, `git fetch --refetch` downloads the history again and brings it back.",
                Some(pasted(read)),
            )
        }
    }
}

/// A commit's short form, as the page shows it; a ref is whole.
fn short(of: &str) -> &str {
    let hash = of.trim_end_matches('^');
    if hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        &hash[..7]
    } else {
        of
    }
}

/// `git` with `args` as a line to paste into a shell. A branch's name is anyone's words, so what is not plain is quoted.
fn pasted(args: &[String]) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_=./:,%@+".contains(c);
    let quoted = args.iter().map(|arg| {
        if !arg.is_empty() && arg.chars().all(plain) {
            arg.clone()
        } else {
            format!("'{}'", arg.replace('\'', r"'\''"))
        }
    });
    std::iter::once("git".to_string())
        .chain(quoted)
        .collect::<Vec<_>>()
        .join(" ")
}

/// `project`'s record of what was ratified, started now when it has none.
fn ratify_project(project: &str) -> Result<crate::ratify::Project, String> {
    let file = crate::ratify::file()?;
    crate::ratify::start(&file, project, crate::ratify::now())
}

/// The items of `project` not yet ratified, of the commits landed at `refs` whose changes are known, and whether all of them are.
fn pending_ratify(
    app: &crate::App,
    project: &str,
    refs: &Refs,
) -> (Vec<crate::ratify::Pending>, bool) {
    match ratify_project(project) {
        Ok(mine) => crate::ratify::pending(&app.changes, Path::new(project), refs, &mine),
        Err(_) => (Vec::new(), false),
    }
}

/// The commit `repo`'s default branch is at, as last fetched.
pub(crate) fn default_commit(repo: &Path) -> Option<String> {
    Refs::read(repo).default?.commit
}

/// Takes the marks of a failed law off `ci`: CI runs the team's laws, so what failed there marks no part of a Personal map.
fn unmark(ci: Option<&mut crate::ci_laws::Ci>) {
    if let Some(ci) = ci {
        ci.parts.clear();
        ci.laws.clear();
    }
}

/// The Map view's payload for `project`. `fetch` asks for `origin` first: when the view opens and when the window gains
/// focus while it is open, never on a timer; the cooldown and the in-flight lock decide whether it runs. The same triggers
/// read CI on the default branch in the background (`ci_laws::refresh_later`), which tells the window when it has an answer.
pub fn map_state(project: String, fetch: bool, app: &Arc<crate::App>) -> Result<MapState, String> {
    let (fetches, cache) = (&app.fetches, &app.ci);
    if fetch {
        crate::prs::ask_later(app, crate::prs::Trigger::MapOpen, Some(&project));
        // The map answers from the refs as last fetched; the fetch runs behind it, and one that moved the default branch draws the
        // map again (`map-landed`, which the page reads with no fetch). The draft PR an accepted map waits on is asked about after
        // the fetch, and a merged one's copy goes only when the project's last fetch passed, so its map is on the default branch;
        // never on a timer (#753, "Following the PR").
        let (following, then) = (app.clone(), app.clone());
        let (folder, followed, told) = (project.clone(), project.clone(), project.clone());
        fetch_later(
            fetches.clone(),
            project.clone(),
            move || studio_workbench::fetch(Path::new(&folder)),
            {
                let project = project.clone();
                move || default_commit(Path::new(&project))
            },
            move |passed| following.drafts.follow(&followed, passed),
            move |fetched, moved| {
                // A fetch inside the cooldown asks nothing again, unless nothing was read yet.
                if fetched != Fetched::Skipped || !then.ci.has(&told) {
                    crate::ci_laws::refresh_later(&then.ci, &then.events, &told);
                }
                landed(&then, &told, moved);
            },
        );
    }
    let repo = Path::new(&project);
    // Before anything of the map is read. A folder in no repository has none to move.
    if let Err(why) = crate::personal_map::move_in(repo, &crate::map_draft::Disk)
        && studio_workbench::main_checkout(repo).is_ok()
    {
        log::warn!("map: the map of {project} was not moved into its .git folder: {why}");
    }
    // The map an agent wrote, before the map is read, which it may become.
    let import = studio_workbench::main_checkout(repo)
        .ok()
        .and_then(|main| crate::map_import::look(app, &main));
    let file = state_file()?;
    // The first map with this build is every part's staleness baseline.
    if let Err(why) = crate::staleness::start(&file, &project, crate::ratify::now()) {
        log::warn!("map: staleness of {project} failed: {why}");
    }
    // Before the refs, for the look at the check of what landed: another thread may move the mark on while the rest is read.
    let before = read_user(&file, &project);
    let refs = Refs::read(repo);
    let mut state = read_checked(repo, &refs, pending_file);
    state.import = import;
    // The free check (#1102): turn ends check a project once its map was read; a focus checks when `HEAD` moved, behind the answer.
    if let Ok(main) = studio_workbench::main_checkout(repo) {
        app.free_checks.opened(&main);
        if fetch {
            check_on_focus(app, &project);
        }
        if let Some(shown) = state
            .source
            .as_deref()
            .filter(|_| state.status == Status::Loaded)
        {
            state.drift_flags = crate::map_drift::open_flags(&main, shown);
        }
        if let Some(files) = app.free_checks.files(&main) {
            apply_free_check(&mut state, Path::new(&main), &files);
            state.drifted = app.free_checks.drifted(repo, &main, &state);
        } else {
            for flag in &state.drift_flags {
                if !state.drifted.contains(&flag.part) {
                    state.drifted.push(flag.part.clone());
                }
            }
        }
    }
    if let Some(pending) = state.pending.as_mut().filter(|pending| pending.closed) {
        pending.pr_muted = app
            .drafts
            .pr_muted(&project, crate::map_draft::Instead::ClosedPr);
    }
    state.user = read_user(&file, &project);
    // Fog, staleness and catch-ups measure the default branch's own map, never pending edits (ADR 0005).
    let measured = state.measured().map(str::to_string);
    if let Some(source) = &measured {
        measure_fog(&mut state, &file, &project, source);
        // The default branch's history says when a part of the team's map came, not one of the Personal map.
        let born = if state.personal {
            BTreeMap::new()
        } else {
            crate::staleness::births(&app.births, repo, refs.commit(), source)
        };
        let now = crate::ratify::now();
        state.stale = crate::staleness::bands(&state.user, source, &born, now);
        state.stale_why = crate::staleness::lines(&state.user, source, &born, now);
    }
    state.ci = cache.get(&project);
    if state.personal {
        unmark(state.ci.as_mut());
    }
    state.ready = app.prs.ready(&project);
    (state.pr_consent, state.reviews_alone) = (pr_consent(&project), reviews_alone(&project));
    app.briefs.annotate(&project, &mut state.ready);
    let known;
    (state.ratify, known) = pending_ratify(app, &project, &refs);
    // The record of runs and the plan, read once for every cost figure the state carries.
    let costs = app.runner.costs();
    state.runs = app.runner.runs_with(&project, &costs);
    let (catch_ups, needs) = (app.catch_ups.of(state.personal), app.briefs.chosen().err());
    state.catch_ups =
        crate::part_catch_ups::offers(catch_ups, needs.as_deref(), &project, &state.unread);
    state.pre_flight = crate::pre_flight::current(&project);
    state.micro_worlds = app.worlds.state(&project, state.commit.as_deref(), &costs);
    state.law_patches = app.laws.patches(&project, &costs);
    state.law_estimate = Some(costs.estimate(crate::runner::Kind::BackLaw, 1));
    state.landed_check = check_behind(app, &project, &file, &before, &refs, known, fetch);
    Ok(state)
}

/// What the answer about `refs` says of the check of what landed; `user` is the user's state as read before them. The check it needs
/// starts on a thread of its own, last of all, so it holds up no answer; the page reads the map again when it ended (`map-landed`).
/// `again`: the page asked with a fetch (Try again, a focus), so a failed one is started again.
fn check_behind(
    app: &Arc<crate::App>,
    project: &str,
    file: &Path,
    user: &UserState,
    refs: &Refs,
    known: bool,
    again: bool,
) -> Option<LandedCheck> {
    // Only the fetch's thread starts a project's mist (`landed`), so a first open starts clear at the fetched tip and says nothing.
    user.fog.processed.as_ref()?;
    let needed = landed_unchecked(user, &refs.tips(), known);
    let (said, claim) = app.landed.look(project, refs, needed, again);
    if let Some(claim) = claim {
        let (app, file) = (app.clone(), file.to_path_buf());
        std::thread::spawn(move || {
            let project = claim.project.clone();
            run_landed(&app, claim, &file);
            app.events.emit("map-landed", project.into());
        });
    }
    said
}

/// Fog on `source`, the map fog measures: each misted part, what it has not caught up on, and Next to read. The first map state whose
/// fog is not empty sets the project's `fog.misted` flag, which nothing clears (#1376).
fn measure_fog(state: &mut MapState, file: &Path, project: &str, source: &str) {
    state.fog = crate::fog::effective(&state.user, source);
    state.unread = crate::fog::unread(&state.user, source);
    state.next = crate::fog::next(&state.unread, source);
    if !state.fog.is_empty() && !state.user.fog.misted {
        match update_user(file, project, |user| user.fog.misted = true) {
            Ok(user) => state.user = user,
            Err(e) => log::warn!("the misted flag of {project} was not saved: {e}"),
        }
    }
}

/// Mark as caught up: clears `commits`, the ones the part's card listed, from `part`'s fog and nothing that landed since. It records no
/// staleness activity: dismissing is not learning (#1372).
pub fn map_know(project: String, part: String, commits: Vec<String>) -> Result<UserState, String> {
    let commits = commits.into_iter().collect();
    crate::fog::clear_commits(&state_file()?, &project, None, &commits, &[part].into())
}

/// The refresher of `part` was seen to its last row (#1381): an activity on the part, which clears its staleness band.
pub fn map_refresher(project: String, part: String) -> Result<UserState, String> {
    crate::staleness::record(
        &state_file()?,
        &project,
        &part,
        crate::staleness::Activity::Refresher,
        crate::ratify::now(),
    )
}

/// One page of commits that touched a part on the ref fog walks.
pub fn map_history(
    project: String,
    part: String,
    cursor: Option<usize>,
) -> Result<crate::history::Page, String> {
    crate::history::part_history(
        Path::new(&project),
        &part,
        cursor,
        &read_user(&state_file()?, &project),
    )
}

/// The map as of `commit`: what one scrub of the history strip asks the shell for. A later ticket that records scrubs hooks here.
pub fn map_at(project: String, commit: String) -> Result<crate::history::At, String> {
    crate::history::at(Path::new(&project), &commit)
}

/// The files and diffs of `commit`, for the drawer.
pub fn map_commit(project: String, commit: String) -> Result<crate::history::Commit, String> {
    crate::history::commit_files(Path::new(&project), &commit)
}

/// What "See the code" of a PR's brief asks for (`PrDiffArgs` in `ui/types.ts`). `parts`: only the files owned by these parts, under the
/// map at `head` (the default branch's when `head` has none); `paths`: only these files (an Also touched group's, #492); all the PR's
/// files when both are absent.
#[derive(Debug, Serialize, Deserialize)]
pub struct PrDiffArgs {
    /// Once merged, compare this commit to its first parent even for a brief of an earlier head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landed: Option<String>,
    pub project: String,
    pub number: u64,
    pub head: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paths: Option<Vec<String>>,
    /// A "Since you read" story's (#497): the head it runs from, so the diff runs from there, not from where the PR left the default
    /// branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

/// "See the code" of a PR's brief: the files its head changed since it left the default branch, with their diffs, for the drawer.
pub fn pr_diff(args: PrDiffArgs) -> Result<crate::history::Commit, String> {
    let PrDiffArgs {
        landed,
        project,
        number,
        head,
        title,
        parts,
        paths,
        base,
    } = args;
    let repo = Path::new(&project);
    let past = landed.as_ref() == Some(&head);
    let (head, base) = if let Some(commit) = landed {
        crate::history::landed(repo, number, &commit)?;
        let parent = crate::history::parent_of(repo, &commit);
        (commit, Some(parent))
    } else {
        crate::prs::have_head(repo, number, &head)?;
        (head, base)
    };
    // A story written at the landing lights today's parts. Earlier briefs still use the head map.
    let map = parts.as_ref().and_then(|_| {
        (!past)
            .then(|| crate::history::map_text(repo, &head))
            .flatten()
            .and_then(|text| system_map::parse_lenient(&text).ok())
            .or_else(|| system_map::parse_lenient(&read_team(repo).source?).ok())
    });
    let keep = |all: Vec<String>| match (parts, paths) {
        (None, None) => all,
        (None, Some(paths)) => all
            .into_iter()
            .filter(|path| paths.contains(path))
            .collect(),
        (Some(parts), paths) => {
            let owned: BTreeSet<String> = map
                .map(|map| system_map::touched_for_map(&map, &all).parts)
                .unwrap_or_default()
                .into_iter()
                .filter(|found| parts.contains(&found.id))
                .flat_map(|found| found.files)
                .collect();
            all.into_iter()
                .filter(|path| owned.contains(path))
                .filter(|path| paths.as_ref().is_none_or(|paths| paths.contains(path)))
                .collect()
        }
    };
    crate::history::pr_files(
        repo,
        &head,
        base.as_deref(),
        &format!("#{number} {title}"),
        keep,
    )
}

/// Why a project header's quiet dot lights (#344, #386): a broken law, a PR brief waiting, in that order. Mist never lights it (#1376).
#[derive(Debug, PartialEq, Serialize)]
pub struct Mark {
    pub project: String,
    pub why: Vec<MarkWhy>,
}

/// One reason a header's dot lights; `MarkWhy` in `ui/types.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MarkWhy {
    Broken,
    Brief,
}

/// The projects among `projects` that show a broken law or a waiting PR brief, with which of the two, for the project
/// header's quiet dot and its hover. Reads local refs and the last CI read only: it asks neither `origin` nor GitHub. A gone folder has
/// no map to read and gets no mark (#381).
pub fn map_marks(
    projects: Vec<String>,
    cache: &crate::ci_laws::CiCache,
    prs: &crate::prs::Prs,
) -> Result<Vec<Mark>, String> {
    Ok(projects
        .into_iter()
        .filter_map(|project| {
            if !Path::new(&project).is_dir() {
                return None;
            }
            let broken = cache.broken(&project);
            let brief = crate::pr_briefs::any_waiting(&project, &prs.ready(&project));
            let why: Vec<MarkWhy> = [(broken, MarkWhy::Broken), (brief, MarkWhy::Brief)]
                .into_iter()
                .filter_map(|(lit, name)| lit.then_some(name))
                .collect();
            (!why.is_empty()).then_some(Mark { project, why })
        })
        .collect())
}

/// "See the proof": the tests that back `law` on the default branch, with the code around their `@law:` tag.
pub fn map_proof(project: String, law: String) -> Vec<crate::ci_laws::Proof> {
    crate::ci_laws::proofs(Path::new(&project), &law)
}

/// Saves the positions of parts or actors, by id; a position that is not a finite number is refused.
pub fn map_save_positions(
    project: String,
    positions: BTreeMap<String, [f64; 2]>,
) -> Result<UserState, String> {
    save_layout(
        &state_file()?,
        &project,
        Layout {
            positions,
            ..Layout::default()
        },
    )
}

/// Saves `project`'s camera in `file`, beside its positions; a camera that is not finite numbers, or has no scale, is refused.
pub fn save_view(file: &Path, project: &str, view: View) -> Result<UserState, String> {
    save_layout(
        file,
        project,
        Layout {
            view: Some(view),
            ..Layout::default()
        },
    )
}

/// Saves the Map view's camera for `project` in the data folder.
pub fn map_save_view(project: String, view: View) -> Result<UserState, String> {
    save_view(&state_file()?, &project, view)
}

/// Sets part `part`'s tier, `null` clearing Daniel's choice so the map's own tier applies again.
pub fn map_set_tier(
    project: String,
    part: String,
    tier: Option<String>,
) -> Result<UserState, String> {
    if tier
        .as_deref()
        .is_some_and(|t| !["core", "interface", "black-box"].contains(&t))
    {
        return Err("a tier is core, interface or black-box".into());
    }
    update_user(&state_file()?, &project, |user| match tier {
        Some(tier) => drop(user.tiers.insert(part, tier)),
        None => drop(user.tiers.remove(&part)),
    })
}

/// The parts each group of paths touches, by the map on `repo`'s default branch: group key to part ids, in the map's order.
/// A group whose paths are all ignored or owned by no part maps to no part; with no readable map every group does.
pub fn place(repo: &Path, groups: &BTreeMap<String, Vec<String>>) -> BTreeMap<String, Vec<String>> {
    place_on(project_map(repo).as_ref(), groups)
}

/// `place` by `map`.
fn place_on(
    map: Option<&system_map::Map>,
    groups: &BTreeMap<String, Vec<String>>,
) -> BTreeMap<String, Vec<String>> {
    groups
        .iter()
        .map(|(key, paths)| {
            let parts = map.map_or_else(Vec::new, |map| {
                let found = system_map::touched_for_map(map, paths);
                found.parts.into_iter().map(|part| part.id).collect()
            });
            (key.clone(), parts)
        })
        .collect()
}

/// `repo`'s map as `read_map` reads it, parsed leniently; none when it has none that parses.
fn project_map(repo: &Path) -> Option<system_map::Map> {
    read_map(repo)
        .source
        .and_then(|text| system_map::parse_lenient(&text).ok())
}

/// What `plan_files` answers: the session's checkout and each path the page sent, in its order.
#[derive(Debug, Serialize)]
pub struct PlanFiles {
    /// The checkout, git's top level of the session's `cwd`.
    pub root: String,
    pub files: Vec<PlanFile>,
}

/// One of a plan's candidate paths (spec #892, "Placing the files").
#[derive(Debug, Serialize)]
pub struct PlanFile {
    /// As the page sent it.
    pub path: String,
    /// Relative to the checkout, as Open in editor and the map take it; none outside the checkout.
    pub relative: Option<String>,
    pub place: PlanPlace,
    /// The part that owns it when `place` is `Part`.
    pub part: Option<String>,
    /// A file is there.
    pub exists: bool,
    /// It is one of the plan's files: inside the checkout, and there or owned by a part, so a new file under a part's
    /// pattern lands on that part. A folder is not.
    pub file: bool,
}

/// How the map places a candidate path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanPlace {
    Part,
    Ignored,
    Unowned,
    /// Outside the session's checkout, so neither looked at nor placed.
    Outside,
}

/// Places a plan's candidate `paths` (spec #892, "Placing the files"): for each, whether it lies inside session
/// `session`'s checkout (`switchboard::within`), whether a file is there, and its part by the project's map, by pattern
/// alone, as `map_place` places a turn's paths. A path starting with `~/` is read from the home folder, which the page
/// does not know.
pub fn plan_files(
    app: &crate::App,
    session: &str,
    paths: Vec<String>,
) -> Result<PlanFiles, String> {
    let cwd = (app.core().session(session))
        .ok_or("No such session")?
        .cwd
        .clone();
    let root = crate::switchboard::checkout_of(Path::new(&cwd))
        .ok_or("That session's folder isn't in a git repository")?;
    let root_text = studio_core::paths::read(&root.to_string_lossy(), false).into_owned();
    let home = std::env::home_dir();
    let inside: Vec<_> = (paths.iter())
        .map(|path| match path.strip_prefix("~/") {
            Some(rest) => crate::switchboard::within(&root, home.as_ref()?.join(rest).to_str()?),
            None => crate::switchboard::within(&root, path),
        })
        .map(|found| {
            let found = found?;
            let relative = plan_relative(&root_text, &found.named)?;
            Some((relative, found.target))
        })
        .collect();
    let named: Vec<String> = inside.iter().flatten().map(|(r, _)| r.clone()).collect();
    let mut places: HashMap<String, (PlanPlace, Option<String>)> = HashMap::new();
    if let Some(map) = project_map(&root) {
        let touched = system_map::touched_for_map(&map, &named);
        for part in touched.parts {
            for file in part.files {
                places.insert(file, (PlanPlace::Part, Some(part.id.clone())));
            }
        }
        for file in touched.ignored {
            places.insert(file, (PlanPlace::Ignored, None));
        }
    }
    let files = (paths.into_iter().zip(inside))
        .map(|(path, inside)| {
            let Some((relative, target)) = inside else {
                return PlanFile {
                    path,
                    relative: None,
                    place: PlanPlace::Outside,
                    part: None,
                    exists: false,
                    file: false,
                };
            };
            let (place, part) =
                (places.get(&relative).cloned()).unwrap_or((PlanPlace::Unowned, None));
            let exists = target.is_file();
            let file = exists || (place == PlanPlace::Part && !target.exists());
            PlanFile {
                path,
                relative: Some(relative),
                place,
                part,
                exists,
                file,
            }
        })
        .collect();
    Ok(PlanFiles {
        root: root_text,
        files,
    })
}

fn plan_relative(root: &str, named: &Path) -> Option<String> {
    let named = studio_core::paths::read(named.to_str()?, false);
    studio_core::paths::inside(&named, root).map(str::to_owned)
}

/// Which parts each live agent's current turn touched (ticket #311): the window sends its changed paths by agent key.
/// `map` is the text of the map it shows, a scan's or a draft's (spec #1556), and an error when it does not parse; without
/// one the project's own map places them, as `place` does.
pub fn map_place(
    project: String,
    groups: BTreeMap<String, Vec<String>>,
    map: Option<String>,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let Some(text) = map else {
        return Ok(place(Path::new(&project), &groups));
    };
    Ok(place_on(Some(&system_map::parse_lenient(&text)?), &groups))
}

/// Whether a lookup of a task is a transition to merged: the task was looked up before and was not merged. A task first seen
/// merged (after a restart) is not a transition, so it starts no fetch.
pub fn became_merged(
    before: Option<studio_core::TaskFacts>,
    after: Option<studio_core::TaskFacts>,
) -> bool {
    before.is_some_and(|b| !b.merged) && after.is_some_and(|a| a.merged)
}

/// `refresh_landed` saw the task in `task_path` become merged: fetch its repository through the cooldown and read CI, on a
/// thread of its own so the caller's loop never waits on the network, then tell the window, which draws the map again if it
/// is open.
pub fn merged(
    fetches: &Arc<Fetches>,
    cache: &Arc<crate::ci_laws::CiCache>,
    events: &Arc<crate::Events>,
    task_path: &str,
) {
    let Ok(project) = studio_workbench::main_checkout(Path::new(task_path)) else {
        return;
    };
    let (fetches, cache, events) = (fetches.clone(), cache.clone(), events.clone());
    std::thread::spawn(move || {
        fetch(&fetches, &project);
        crate::ci_laws::refresh_later(&cache, &events, &project);
        events.emit("map-landed", project.into());
    });
}

/// The free check's state per main checkout (spec #1092, "The free check and the chip"; ticket #1102): the checkout's files as the last
/// check listed them, at which `HEAD`, and whether one is running. A project is in it once its Map view was read since plotkeeper
/// started, and only such a project is checked on a turn end.
#[derive(Default)]
pub struct FreeChecks(Mutex<HashMap<String, Checked>>);

#[derive(Default)]
struct Checked {
    /// The checkout's `HEAD` at the last check, or as claimed by the focus that started one.
    head: Option<String>,
    /// The checkout's files as the last check listed them; none before one.
    files: Option<Vec<String>>,
    running: bool,
    /// A trigger came while the check ran, so it lists again once done.
    again: bool,
    /// What drift read of the default branch, until its tip moves.
    drift: crate::map_drift::Cache,
}

/// Marks the free check of its checkout as no longer running when dropped, for a `list` that panics; a check that ends clears it
/// itself, in the same lock as its last look for a trigger, and forgets this.
struct CheckRunning<'a>(&'a FreeChecks, &'a str);

impl Drop for CheckRunning<'_> {
    fn drop(&mut self) {
        if let Some(slot) = self.0.slots().get_mut(self.1) {
            slot.running = false;
            slot.again = false;
        }
    }
}

impl FreeChecks {
    fn slots(&self) -> std::sync::MutexGuard<'_, HashMap<String, Checked>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// `change` on `main`'s slot, made when missing, under the lock.
    fn with_slot<T>(&self, main: &str, change: impl FnOnce(&mut Checked) -> T) -> T {
        change(self.slots().entry(main.to_string()).or_default())
    }

    /// Lists `main`'s files with `list` (its `HEAD` and its files), unless a check of it is running: that one then lists again once
    /// done, so turn ends in quick succession never run overlapping checks and the files the last one left are the ones kept. Whether
    /// the files listed differ from the last check's; a list that fails keeps the last.
    pub fn run(
        &self,
        main: &str,
        list: impl Fn() -> (Option<String>, Result<Vec<String>, String>),
    ) -> bool {
        let busy = self.with_slot(main, |slot| {
            slot.again |= slot.running;
            std::mem::replace(&mut slot.running, true)
        });
        if busy {
            return false;
        }
        // The lock is not held while git runs, so a second trigger meets `running`; the guard clears it even if `list` panics.
        let guard = CheckRunning(self, main);
        let mut changed = false;
        loop {
            let (head, listed) = list();
            let again = self.with_slot(main, |slot| {
                match listed {
                    Ok(files) => {
                        changed |= slot.files.as_ref() != Some(&files);
                        slot.files = Some(files);
                    }
                    Err(why) => log::warn!("map: the free check of {main} failed: {why}"),
                }
                slot.head = head;
                let again = std::mem::take(&mut slot.again);
                // Cleared under the same lock as the look, so a trigger after it starts a check of its own rather than set `again`
                // for a check that has stopped looking.
                slot.running = again;
                again
            });
            if !again {
                std::mem::forget(guard);
                return changed;
            }
        }
    }

    /// The drifted parts of `state`'s shown map of the checkout `main` of `repo`, by id (`map_drift::drifted`); the default branch's
    /// history is read without the lock, so a turn end's check never waits on it.
    fn drifted(&self, repo: &Path, main: &str, state: &MapState) -> Vec<String> {
        let Some(shown) = state
            .source
            .as_deref()
            .filter(|_| state.status == Status::Loaded)
        else {
            return Vec::new();
        };
        let mut cache = self.with_slot(main, |slot| std::mem::take(&mut slot.drift));
        let (tip, flags) = (state.commit.as_deref(), &state.drift_flags);
        let found = crate::map_drift::drifted_at(repo, main, shown, tip, &mut cache, flags);
        self.with_slot(main, |slot| slot.drift = cache);
        found.into_iter().map(|part| part.id).collect()
    }

    /// The files of `main` as the last check listed them; none before one.
    pub fn files(&self, main: &str) -> Option<Vec<String>> {
        self.slots().get(main).and_then(|slot| slot.files.clone())
    }

    /// `main`'s Map view was read: turn ends check it from now on.
    fn opened(&self, main: &str) {
        self.slots().entry(main.to_string()).or_default();
    }

    /// Whether `main`'s Map view was read since plotkeeper started.
    fn is_open(&self, main: &str) -> bool {
        self.slots().contains_key(main)
    }

    /// Claims a check of `main` at `head`: true when the last check, or claim, saw another `HEAD`.
    fn claim(&self, main: &str, head: Option<String>) -> bool {
        self.with_slot(main, |slot| {
            if slot.files.is_some() && slot.head == head {
                return false;
            }
            slot.head = head;
            true
        })
    }
}

/// The free check of the checkout at `main` through `checks`: its `HEAD` and its files (`checkout_files`, tracked plus untracked, not
/// gitignored). Never a model run: git lists the files, and `map_state` places the ones no part owns. Whether the files changed.
fn free_check(checks: &FreeChecks, main: &str) -> bool {
    let root = Path::new(main);
    checks.run(main, || {
        (git(root, &["rev-parse", "HEAD"]).ok(), checkout_files(root))
    })
}

/// A session in `main` ended its turn: the free check runs when its Map view was read since plotkeeper started, and the page hears
/// `map-landed` when the files changed (`part_catch_ups::turn_ended`, on its thread). Whether they did.
pub(crate) fn checked_on_turn_end(app: &crate::App, main: &str) -> bool {
    app.free_checks.is_open(main) && free_check(&app.free_checks, main)
}

/// The Map view's open or focus of `project`: the free check runs on a thread of its own when the checkout's `HEAD` moved since the
/// last one (a local commit, which the default branch's fetch never sees), and the page hears `map-landed` when the files changed.
/// The thread; none when `HEAD` did not move.
pub fn check_on_focus(app: &Arc<crate::App>, project: &str) -> Option<std::thread::JoinHandle<()>> {
    let main = studio_workbench::main_checkout(Path::new(project)).ok()?;
    let head = git(Path::new(&main), &["rev-parse", "HEAD"]).ok();
    if !app.free_checks.claim(&main, head) {
        return None;
    }
    let app = app.clone();
    Some(std::thread::spawn(move || {
        if free_check(&app.free_checks, &main) {
            app.events.emit("map-landed", main.into());
        }
    }))
}

/// Find parts made only of skipped tests and place unowned files in one ownership pass.
/// The files among `files` that no part of `state`'s shown map owns, by folder, each placed by the scan's rule (`system_map::placements`);
/// none for a map that is not drawn from the default branch or the checkout, the two the map-edit command edits. The ownership rule
/// is the check's own (`touched_for_map` and `check_text` share it), so these are its "tracked, but no part owns it" files. The scan's
/// copies are not asked about: it finds them among tracked files only.
fn apply_free_check(state: &mut MapState, root: &Path, files: &[String]) {
    let editable = matches!(
        state.from,
        Some(ReadFrom::DefaultBranch | ReadFrom::Checkout)
    );
    let Some(source) = state
        .source
        .as_deref()
        .filter(|_| state.status == Status::Loaded)
    else {
        return;
    };
    let (Ok(map), Ok(value)) = (
        system_map::parse_lenient(source),
        serde_json::from_str::<serde_json::Value>(source),
    ) else {
        return;
    };
    let touched = system_map::touched_for_map(&map, files);
    state.skipped_test_parts = map.skipped_test_parts(root, files, &touched);
    if editable {
        state.new_files = system_map::placements(&value, &touched.unowned, &[], files);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod path_tests {
    use super::plan_relative;
    use std::path::Path;

    #[test]
    fn plan_files_names_paths_by_their_map_spelling() {
        for (root, named) in [
            ("/work/repo", "/work/repo/core/sub/a.rs"),
            ("C:/work/repo", r"\\?\C:\work\repo\core\sub\a.rs"),
        ] {
            assert_eq!(
                plan_relative(root, Path::new(named)).as_deref(),
                Some("core/sub/a.rs"),
                "{named}"
            );
        }
    }
}

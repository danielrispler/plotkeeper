//! Drifted parts (spec #1092, "The free check and the chip" and Q27; ticket #1104): the parts of the shown map whose text may no
//! longer hold. Nothing here runs a model.
//!
//! - **A part is drifted** when a file it owns on the shown map changed after its baseline, its paths gained or lost files, or a light edit made or reshaped it
//!   (`map_edits::map_edit` reports which), or while an item on it has an open flag.
//! - **The baseline** is the later of the last first-parent commit of the default branch that changed the part's text (its name,
//!   caption, purpose and held items) in `system-map.json`, and the default-branch commit of the last recorded still-true pass of
//!   the part. A file counts as changed when it differs between the baseline and the default branch's tip: the commit the still-true
//!   check reads (`map_review::still_true_of`), so a change in the checkout drifts nothing until it lands. A part with neither point,
//!   such as one only in a checkout map, drifts only by an edit or a flag.
//! - **A Personal map's baseline** (ADR 0006) is the recorded pass alone: no commit holds its text, and a team's part may have the same
//!   id. Saving a new map records one for each part ([`record_new_map`]); a part read with none gets one by its file's date
//!   ([`date_parts`]).
//! - **Kept** in the data folder, `map-drift/<project>.json`, and for a Personal map `map-drift/<project>.personal.json`: each part's
//!   last pass, with the paths it checked, and whether an edit marked it since; the flags, each with the text a check supported after it; the supports given before a first flag; and the merged
//!   PRs whose review was applied. A pass clears the edit mark; the next edit sets it again, and an Undo or Discard of the edit that set
//!   it takes it back. None of these touches a flag.

use crate::personal_map::Which;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

/// What [`drifted`] read of a project's default branch, kept until its tip moves.
#[derive(Default)]
pub struct Cache {
    /// The default branch's tip the rest was read at.
    tip: String,
    /// Each part of the tip's map with the last first-parent commit that changed its text; none until a team's map asks.
    texts: Option<BTreeMap<String, String>>,
    /// The files changed from each baseline to the tip, without the map's own file; none when git did not answer.
    changed: HashMap<String, Option<Vec<String>>>,
    maps: HashMap<String, Option<system_map::Map>>,
    tree: Vec<String>,
    owned: HashMap<system_map::PartPaths, BTreeSet<String>>,
    pass_is_later: HashMap<(String, String), bool>,
}

/// A project's drift marks as plotkeeper keeps them. A reader ignores a field it does not know.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    parts: BTreeMap<String, Marks>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    flags: Vec<Flag>,
    /// The merged PRs with a review, each with the head whose verdicts were applied; null while none was.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    merged_reviews: BTreeMap<u64, Option<String>>,
    /// A check can support text before the fog discovers its first flag.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    supported_before_flag: BTreeMap<String, (String, CheckTime)>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Flag {
    item: String,
    hash: String,
    why: String,
    summary: Option<String>,
    first_flagged_at: u64,
    #[serde(default)]
    flagged_at: Option<CheckTime>,
    #[serde(default)]
    support_from_merge: bool,
    supported_hash: Option<String>,
    supported_at: Option<u64>,
}

/// Dates order verdicts on the same text. Within one second, local
/// checks take precedence and merges are applied in first-parent order.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
struct CheckTime {
    at: u64,
    local: bool,
}

impl CheckTime {
    fn local(at: u64) -> Self {
        Self { at, local: true }
    }
}

/// An open flag as the shown map places and names it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DriftFlag {
    pub part: String,
    pub item: String,
    pub name: String,
    pub summary: String,
    pub changed: bool,
}

/// Doubt about this exact purpose at First map save. Independent of subsequent drift.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct NotVerified {
    pub purpose: String,
    pub reason: String,
}

/// One part's marks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Marks {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    not_verified: Option<NotVerified>,
    /// The default-branch commit its last still-true pass read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    passed: Option<String>,
    /// The checked map's ownership rules, including pending edits. Older passes use their commit's map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paths: Option<system_map::PartPaths>,
    /// A light edit made or reshaped it since that pass.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    edited: bool,
}

/// Serialises the read, change and write of every project's marks.
static WRITING: Mutex<()> = Mutex::new(());

/// Which map the project that holds `folder` shows, so whose marks are meant.
pub(crate) fn whose(folder: &str) -> Which {
    let folder = Path::new(folder);
    // The team's may be chosen with no team's map there: then the Personal map shows.
    let mine = crate::personal_map::on_screen(folder)
        || (crate::personal_map::held(folder).is_some() && crate::map::read_map(folder).personal);
    if mine { Which::Mine } else { Which::Team }
}

/// Where the marks of the map `which` of the project that holds `folder` are kept: `map-drift/<main>.json` in the data folder, or
/// `<main>.personal.json` for its Personal map, named by its main checkout as git spells it, so any folder of the project, however
/// its path is written (on Windows `\\?\C:\…` or `C:/…`), finds the same file; none outside git or with no home folder.
fn file_of(folder: &str, which: Which) -> Option<PathBuf> {
    let main = studio_workbench::main_checkout(Path::new(folder)).ok()?;
    let extension = match which {
        Which::Mine => "personal.json",
        Which::Team => "json",
    };
    crate::pr_briefs::project_path("map-drift", &main).map(|path| path.with_extension(extension))
}

/// The marks of the map the project that holds `folder` shows.
fn read_shown(folder: &str) -> Stored {
    file_of(folder, whose(folder))
        .map(|file| read(&file))
        .unwrap_or_default()
}

fn read(file: &Path) -> Stored {
    let Ok(text) = fs::read(file) else {
        return Stored::default();
    };
    serde_json::from_slice(&text).unwrap_or_else(|why| {
        log::warn!("map drift: {} does not read: {why}", file.display());
        Stored::default()
    })
}

/// `change` made on the marks of the map the project that holds `folder` shows, and written back.
fn update(folder: &str, change: impl FnOnce(&mut Stored)) -> Result<(), String> {
    update_of(folder, whose(folder), change)
}

/// [`update`] on the marks of its map `which`.
fn update_of(folder: &str, which: Which, change: impl FnOnce(&mut Stored)) -> Result<(), String> {
    let file =
        file_of(folder, which).ok_or_else(|| format!("{folder} has no drift marks to keep"))?;
    let _guard = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut stored = read(&file);
    change(&mut stored);
    let saved = (|| {
        fs::create_dir_all(file.parent().unwrap_or(Path::new("")))?;
        let text = serde_json::to_vec(&stored).map_err(io::Error::other)?;
        studio_workbench::write_atomic(&file, &text)
    })();
    saved.map_err(|e| format!("the drift marks could not be saved: {e}"))
}

/// A new build replaces the previous build's doubts, including after Start over.
pub(crate) fn record_build(
    project: &str,
    reasons: BTreeMap<String, NotVerified>,
) -> Result<(), String> {
    if reasons.is_empty() && file_of(project, whose(project)).is_none_or(|file| !file.exists()) {
        return Ok(());
    }
    update(project, |stored| {
        for marks in stored.parts.values_mut() {
            marks.not_verified = None;
        }
        for (id, mark) in reasons {
            stored.parts.entry(id).or_default().not_verified = Some(mark);
        }
    })
}

pub(crate) fn not_verified(project: &str, shown: &str) -> BTreeMap<String, String> {
    let marks = read_shown(project);
    if !marks.parts.values().any(|m| m.not_verified.is_some()) {
        return BTreeMap::new();
    }
    let Ok(map) = system_map::convert_value(shown) else {
        return BTreeMap::new();
    };
    map["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| {
            let id = part["id"].as_str()?;
            let mark = marks.parts.get(id)?.not_verified.as_ref()?;
            (part["purpose"] == mark.purpose).then(|| (id.to_string(), mark.reason.clone()))
        })
        .collect()
}

/// Keep this text, or a successful edit of the purpose. Leave any real drift alone.
pub(crate) fn keep_text(project: &str, part: &str) -> Result<(), String> {
    update(project, |stored| {
        if let Some(marks) = stored.parts.get_mut(part) {
            marks.not_verified = None;
        }
    })
}

/// Keeps a verdict on the item's text-only hash. Dates are Unix seconds.
pub fn keep_flag(
    project: &str,
    item: &str,
    hash: &str,
    why: &str,
    summary: Option<&str>,
    at: u64,
) -> Result<(), String> {
    let map = held_map(project, item);
    update(project, |stored| {
        stored.place_held(map.as_deref());
        stored.keep_flag(item, hash, why, summary, CheckTime::local(at));
    })
}

/// The shown map, when `item` is a held item, whose id is its place there; none for another item, whose id never moves.
fn held_map(project: &str, item: &str) -> Option<String> {
    let held = item.starts_with("held:");
    held.then(|| crate::map::read_shown(Path::new(project)).source)?
}

impl Stored {
    /// Gives each stored held item the id `map` has it under now: that of the item of its part with the flagged text, else with the
    /// supported text. With neither on the map it keeps its place, as an edited item does.
    // shortcut: an edited item whose place another flagged item took (one was inserted or removed above it in the same step) is hidden
    // behind that item's flag, and one whose place an unflagged item took shows there; two items of a part with the same text can
    // share a flag. Give held items ids of their own in the map if that loses a warning.
    fn place_held(&mut self, map: Option<&str>) {
        let texts = crate::map_review::texts_of(map);
        let place = |item: &str, hash: &str| crate::map_review::present_id(&texts, item, hash);
        // A flag found by its text goes before one left at its place: the first on an item is the item's.
        let (mut found, mut left) = (Vec::new(), Vec::new());
        for mut flag in std::mem::take(&mut self.flags) {
            let supported = flag.supported_hash.as_deref();
            match place(&flag.item, &flag.hash).or_else(|| place(&flag.item, supported?)) {
                Some(id) => {
                    flag.item = id;
                    found.push(flag);
                }
                None => left.push(flag),
            }
        }
        found.append(&mut left);
        self.flags = found;
        for (item, support) in std::mem::take(&mut self.supported_before_flag) {
            match place(&item, &support.0) {
                Some(id) => {
                    self.supported_before_flag.insert(id, support);
                }
                None => {
                    self.supported_before_flag.entry(item).or_insert(support);
                }
            }
        }
    }

    fn keep_flag(
        &mut self,
        item: &str,
        hash: &str,
        why: &str,
        summary: Option<&str>,
        time: CheckTime,
    ) {
        self.supported_before_flag.remove(item);
        let mut flag = Flag {
            item: item.into(),
            hash: hash.into(),
            why: why.into(),
            summary: summary.map(String::from),
            first_flagged_at: time.at,
            flagged_at: Some(time),
            support_from_merge: false,
            supported_hash: None,
            supported_at: None,
        };
        if let Some(old) = self.flags.iter_mut().find(|old| old.item == item) {
            if old.supported_hash.as_deref() != Some(hash) {
                flag.first_flagged_at = old.first_flagged_at;
            }
            *old = flag;
        } else {
            self.flags.push(flag);
        }
    }

    fn support_text(&mut self, item: &str, hash: &str, time: CheckTime) {
        if let Some(flag) = self.flags.iter_mut().find(|flag| flag.item == item) {
            flag.supported_hash = Some(hash.into());
            flag.supported_at = Some(time.at);
            flag.support_from_merge = !time.local;
        } else {
            self.supported_before_flag
                .insert(item.into(), (hash.into(), time));
        }
    }
}

/// Records which text a check supported. The flag stays stored so Undo can reopen it.
pub fn support_text(project: &str, item: &str, hash: &str, at: u64) -> Result<(), String> {
    let map = held_map(project, item);
    update(project, |stored| {
        stored.place_held(map.as_deref());
        stored.support_text(item, hash, CheckTime::local(at));
    })
}

/// Records the still-true check's verdicts on the text it checked, of `project`'s map `which`, whose text was `checked`.
pub(crate) fn record_verdicts(
    project: &str,
    which: Which,
    checked: &str,
    verdicts: &[crate::map_review::Verdict],
) -> Result<(), String> {
    let at = crate::ratify::now();
    update_of(project, which, |stored| {
        stored.place_held(Some(checked));
        for verdict in verdicts {
            stored.apply_verdict(verdict, CheckTime::local(at));
        }
    })
}

impl Stored {
    fn apply_verdict(&mut self, verdict: &crate::map_review::Verdict, time: CheckTime) {
        let item = &verdict.id;
        let hash = verdict.text_hash();
        if verdict.verdict == crate::map_review::VERDICTS[0] {
            self.support_text(item, hash, time);
        } else {
            self.keep_flag(item, hash, &verdict.why, verdict.summary.as_deref(), time);
        }
    }

    fn apply_merge(&mut self, verdict: &crate::map_review::Verdict, landed: Option<&str>) {
        let time = CheckTime {
            at: verdict.reviewed_at.unwrap_or_default(),
            local: false,
        };
        let hash = verdict.text_hash();
        let item = &verdict.id;
        let flag = self.flags.iter().find(|flag| flag.item == *item);
        if flag.is_some_and(|flag| {
            flag.hash == hash
                && flag
                    .flagged_at
                    .unwrap_or_else(|| CheckTime::local(flag.first_flagged_at))
                    > time
        }) {
            return;
        }
        let support = match flag {
            Some(flag) => flag
                .supported_hash
                .as_ref()
                .zip(flag.supported_at)
                .map(|(text, at)| {
                    (
                        text,
                        CheckTime {
                            at,
                            local: !flag.support_from_merge,
                        },
                    )
                }),
            None => self
                .supported_before_flag
                .get(item)
                .map(|(text, checked)| (text, *checked)),
        };
        let newer_support = support.is_some_and(|(text, checked)| text == hash && checked > time);
        let is_flag = verdict.verdict != crate::map_review::VERDICTS[0];
        // A flag on wording the PR gave up says nothing of the text that landed, which a flag is on already.
        if is_flag
            && landed.is_some_and(|text| text != hash && flag.is_some_and(|flag| flag.hash == text))
        {
            return;
        }
        if newer_support && (flag.is_some() || !is_flag) {
            return;
        }
        // Keep a late first flag for Undo. A flag on discarded PR text also stays
        // closed while the default branch holds text a check already supported.
        let preserve = support
            .filter(|(text, _)| {
                is_flag
                    && (newer_support || (text.as_str() != hash && Some(text.as_str()) == landed))
            })
            .map(|(text, checked)| (text.clone(), checked));
        self.apply_verdict(verdict, time);
        if let Some((text, checked)) = preserve {
            self.support_text(item, &text, checked);
        }
    }
}

/// The fog walk passes the merge of PR `pr`, which left the map `landed` on the default branch: its receipt is saved, when the PR has a
/// review in the data folder `data`, then the verdicts of its last reviewed head. The receipt comes first, so a review that answers
/// meanwhile either is read here or finds it ([`late_verdicts`]).
pub(crate) fn record_merge(
    data: &Path,
    project: &str,
    pr: u64,
    landed: Option<&str>,
) -> Result<(), String> {
    if !crate::map_review::review_file(data, project, pr).exists() {
        return Ok(());
    }
    update_of(project, Which::Team, |stored| {
        stored.merged_reviews.entry(pr).or_default();
    })?;
    apply_review(data, project, pr, landed)
}

/// The project's merged PRs with a review, each with the head whose verdicts were applied.
pub(crate) fn merged_reviews(project: &str) -> BTreeMap<u64, Option<String>> {
    file_of(project, Which::Team)
        .map(|file| read(&file).merged_reviews)
        .unwrap_or_default()
}

/// PR `pr`'s review answered: when the walk passed its merge already, its verdicts are applied over the map at the default branch's
/// tip, since the text may have moved on from what the merge landed.
pub(crate) fn late_verdicts(data: &Path, project: &str, pr: u64) -> Result<(), String> {
    if !merged_reviews(project).contains_key(&pr) {
        return Ok(());
    }
    let repo = Path::new(project);
    let (tip, _) = crate::map::default_ref(repo).ok_or("the project has no default branch")?;
    match crate::ratify::map_at(repo, &tip) {
        crate::ratify::MapRead::Unanswered => Err(format!("git did not give the map at {tip}")),
        map => apply_review(data, project, pr, map.text()),
    }
}

/// Applies the verdicts of merged PR `pr`'s last reviewed head over the map `landed`, once per head. They are read under the writing
/// lock, so an older head's never follow a newer one's; nothing read there takes a lock.
// shortcut: a head applied after a partial answer is not applied again when "Run again" fills in the rest after the merge; keep the
// applied verdicts' time beside the head if that loses a flag.
fn apply_review(data: &Path, project: &str, pr: u64, landed: Option<&str>) -> Result<(), String> {
    update_of(project, Which::Team, |stored| {
        let Some((head, verdicts)) = crate::map_review::merged_verdicts(data, project, pr, landed)
        else {
            return;
        };
        let applied = stored.merged_reviews.entry(pr).or_default();
        if applied.as_ref() == Some(&head) {
            return;
        }
        *applied = Some(head);
        stored.place_held(landed);
        for (verdict, landed) in &verdicts {
            stored.apply_merge(verdict, landed.as_deref());
        }
    })
}

/// The open flags of the map `shown` of the project that holds the folder `project`, in the map's order.
pub fn open_flags(project: &str, shown: &str) -> Vec<DriftFlag> {
    let mut stored = read_shown(project);
    if stored.flags.is_empty() {
        return Vec::new();
    }
    stored.place_held(Some(shown));
    let mut by_id = BTreeMap::new();
    for flag in &stored.flags {
        by_id.entry(flag.item.as_str()).or_insert(flag);
    }
    crate::map_review::flag_items(shown, &|id| by_id.contains_key(id))
        .into_iter()
        .filter_map(|(part, found)| {
            let flag = by_id.get(found.item.id.as_str())?;
            let hash = crate::map_review::hash(&found.text);
            (flag.supported_hash.as_ref() != Some(&hash)).then(|| DriftFlag {
                part,
                item: found.item.id,
                name: found.name,
                summary: flag.summary.clone().unwrap_or_else(|| flag.why.clone()),
                changed: hash != flag.hash,
            })
        })
        .collect()
}

/// Records a still-true pass of each of `parts` (`map_review::still_true_passes`) at the default-branch commit `commit` the check
/// read, for the project that holds the folder `project`; it clears an edit's mark.
pub fn record_passes(
    project: &str,
    commit: &str,
    checked: &str,
    parts: &[String],
) -> Result<(), String> {
    record_passes_of(project, whose(project), commit, checked, parts)
}

/// [`record_passes`] on the project's map `which`.
pub(crate) fn record_passes_of(
    project: &str,
    which: Which,
    commit: &str,
    checked: &str,
    parts: &[String],
) -> Result<(), String> {
    if parts.is_empty() {
        return Ok(());
    }
    let map = system_map::parse_lenient(checked)?;
    update_of(project, which, |stored| {
        for part in parts {
            let marks = stored.parts.entry(part.clone()).or_default();
            marks.passed = Some(commit.to_string());
            marks.paths = map.part_paths(part);
            marks.edited = false;
        }
    })
}

/// `map` was just written for `project` as its Personal map: every part's baseline is the default branch's tip, by the pass Update map
/// records. None without a default branch.
pub(crate) fn record_new_map(project: &str, map: &str) -> Result<(), String> {
    let Some(tip) = crate::map::default_commit(Path::new(project)) else {
        return Ok(());
    };
    record_passes(project, &tip, map, &part_ids(map)?)
}

/// `map`, which no one has worked with yet, takes the place of `project`'s Personal map: its marks start anew, as [`record_new_map`]'s.
pub(crate) fn start_new(project: &str, map: &str) -> Result<(), String> {
    update_of(project, Which::Mine, |stored| *stored = Stored::default())?;
    pass_undated(project, map)
}

/// Each part of `map`, `project`'s Personal map, that has no pass gets one at the default branch's tip.
pub(crate) fn pass_undated(project: &str, map: &str) -> Result<(), String> {
    let (Some(tip), Some(file)) = (
        crate::map::default_commit(Path::new(project)),
        file_of(project, Which::Mine),
    ) else {
        return Ok(());
    };
    let kept = read(&file);
    let mut parts = part_ids(map)?;
    parts.retain(|id| {
        kept.parts
            .get(id)
            .is_none_or(|marks| marks.passed.is_none())
    });
    record_passes_of(project, Which::Mine, &tip, map, &parts)
}

/// `project`'s map `from` is about to become its map `to`: its passes, marks and flags go with it. The merged PRs whose review was
/// applied stay the team's.
pub(crate) fn carry(project: &str, from: Which, to: Which) -> Result<(), String> {
    let Some(file) = file_of(project, from) else {
        return Ok(());
    };
    let marks = read(&file);
    update_of(project, to, |stored| {
        let merged_reviews = std::mem::take(&mut stored.merged_reviews);
        *stored = Stored {
            merged_reviews,
            ..marks
        };
    })
}

/// `project` has no map `which` any more: its marks go, but not the merged PRs whose review was applied.
pub(crate) fn forget(project: &str, which: Which) -> Result<(), String> {
    if file_of(project, which).is_none_or(|file| !file.exists()) {
        return Ok(());
    }
    update_of(project, which, |stored| {
        *stored = Stored {
            merged_reviews: std::mem::take(&mut stored.merged_reviews),
            ..Stored::default()
        };
    })
}

/// Reading `state`, the map its project shows: each part of a Personal map in the Git folder with no pass gets one, at the last commit of
/// the default branch before the file's date, which is when its text was last written. That is all that says so of a map that moved there
/// or whose project was renamed. Every part has its baseline from then on, so a later edit of the file moves none.
pub(crate) fn date_parts(state: &crate::map::MapState) {
    let (true, Some(file), Some(map)) = (state.personal, &state.file, &state.source) else {
        return;
    };
    if let Err(why) = date_parts_in(state, file, map) {
        log::warn!("map drift: {} is not dated: {why}", file.display());
    }
}

fn date_parts_in(state: &crate::map::MapState, file: &Path, map: &str) -> Result<(), String> {
    let project = state.project.as_str();
    let marks = file_of(project, Which::Mine).ok_or("there is no data folder")?;
    // An earlier version kept one record a project, which is the Personal map's when the team has none.
    let earlier = (!marks.exists() && state.other_map.is_none())
        .then(|| file_of(project, Which::Team))
        .flatten()
        .filter(|earlier| earlier.exists());
    let kept = read(earlier.as_deref().unwrap_or(&marks));
    let undated = |marks: Option<&Marks>| marks.is_none_or(|marks| marks.passed.is_none());
    let ids = part_ids(map)?;
    let some_undated = ids.iter().any(|id| undated(kept.parts.get(id)));
    let commit = match &state.commit {
        Some(tip) if some_undated => last_before(Path::new(project), tip, file)?,
        _ => None,
    };
    if commit.is_none() && earlier.is_none() {
        return Ok(());
    }
    let parsed = system_map::parse_lenient(map)?;
    update_of(project, Which::Mine, |stored| {
        if earlier.is_some() && !marks.exists() {
            *stored = Stored {
                merged_reviews: BTreeMap::new(),
                ..kept
            };
        }
        let Some(commit) = commit else {
            return;
        };
        for id in ids {
            let marks = stored.parts.entry(id.clone()).or_default();
            if undated(Some(marks)) {
                marks.passed = Some(commit.clone());
                marks.paths = parsed.part_paths(&id);
            }
        }
    })
}

/// The last first-parent commit up to `tip` that is no newer than `file`; none when each is.
fn last_before(repo: &Path, tip: &str, file: &Path) -> Result<Option<String>, String> {
    let written = fs::metadata(file)
        .and_then(|found| found.modified())
        .map_err(|e| e.to_string())?;
    let at = written
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    // `--before` takes a number for a date in words; `--min-age` takes Unix seconds.
    let age = format!("--min-age={at}");
    let found = crate::map::git(repo, &["rev-list", "-1", "--first-parent", &age, tip])?;
    Ok((!found.is_empty()).then_some(found))
}

/// The ids of the parts of `map`, in its order.
fn part_ids(map: &str) -> Result<Vec<String>, String> {
    let map = system_map::convert_value(map)?;
    let ids = (map["parts"].as_array().into_iter().flatten()).filter_map(|p| p["id"].as_str());
    Ok(ids.map(String::from).collect())
}

/// Records a still-true pass of `part` at `commit`, as [`record_passes`] does, for Update map's Keep of a text its reviewer supported:
/// the part's marks before it, which [`put_back`] restores when the kept text is undone or discarded.
pub(crate) fn pass_kept(
    project: &str,
    commit: &str,
    checked: &str,
    part: &str,
    purpose: Option<&str>,
) -> Result<Option<Marks>, String> {
    let map = system_map::parse_lenient(checked)?;
    let mut before = None;
    update(project, |stored| {
        let marks = Marks {
            passed: Some(commit.to_string()),
            paths: map.part_paths(part),
            edited: false,
            not_verified: None,
        };
        if let Some(text) = purpose {
            stored.support_text(
                &format!("part:{part}/purpose"),
                // SetText trims a field before putting it on the map.
                &crate::map_review::hash(text.trim()),
                CheckTime::local(crate::ratify::now()),
            );
        }
        before = stored.parts.insert(part.to_string(), marks);
    })?;
    Ok(before)
}

/// Puts `part`'s pass back as it was before [`pass_kept`], `before`, for the project that holds the folder `project`: the kept text it
/// recorded is gone. An edit mark set since stays.
pub(crate) fn put_back(project: &str, part: &str, before: Option<Marks>) -> Result<(), String> {
    update(project, |stored| {
        let edited = stored.parts.get(part).is_some_and(|marks| marks.edited);
        let mut marks = before.unwrap_or_default();
        marks.edited |= edited;
        if marks == Marks::default() {
            stored.parts.remove(part);
        } else {
            stored.parts.insert(part.to_string(), marks);
        }
    })
}

/// Marks each of `parts`, which a light edit made or reshaped, drifted, for the project that holds the folder `project`: the parts it
/// marked that were not marked before, which an Undo or Discard of that edit takes back ([`unmark_edited`]).
pub(crate) fn mark_edited(project: &str, parts: &[String]) -> Result<Vec<String>, String> {
    if parts.is_empty() {
        return Ok(Vec::new());
    }
    let mut marked = Vec::new();
    update(project, |stored| {
        for part in parts {
            let marks = stored.parts.entry(part.clone()).or_default();
            if !marks.edited {
                marks.edited = true;
                marked.push(part.clone());
            }
        }
    })?;
    Ok(marked)
}

/// Takes back the edit marks of `parts`, whose edit was undone or discarded, for the project that holds the folder `project`; a part
/// whose files changed still drifts by them.
pub(crate) fn unmark_edited(project: &str, parts: &[String]) -> Result<(), String> {
    if parts.is_empty() {
        return Ok(());
    }
    update(project, |stored| {
        for part in parts {
            if let Some(marks) = stored.parts.get_mut(part) {
                marks.edited = false;
                if *marks == Marks::default() {
                    stored.parts.remove(part);
                }
            }
        }
    })
}

/// The drifted parts of the map `shown` of the project that holds the folder `main`, read in `repo`, in the map's order, each with the
/// files changed, gained or lost since its baseline (none for a part an edit alone drifted); `cache` keeps what was read of the default
/// branch until its tip moves.
pub fn drifted(
    repo: &Path,
    main: &str,
    shown: &str,
    cache: &mut Cache,
) -> Vec<system_map::PartFiles> {
    let flags = open_flags(main, shown);
    let tip = crate::map::default_commit(repo);
    drifted_at(repo, main, shown, tip.as_deref(), cache, &flags)
}

/// [`drifted`] with the default branch at `tip` and the map's open `flags`.
pub(crate) fn drifted_at(
    repo: &Path,
    main: &str,
    shown: &str,
    tip: Option<&str>,
    cache: &mut Cache,
    flags: &[DriftFlag],
) -> Vec<system_map::PartFiles> {
    let (Ok(map), Ok(ids)) = (system_map::parse_lenient(shown), part_ids(shown)) else {
        return Vec::new();
    };
    let which = whose(main);
    let marks = file_of(main, which)
        .map(|file| read(&file))
        .unwrap_or_default();
    if let Some(tip) = tip
        && cache.tip != tip
    {
        *cache = Cache {
            tip: tip.to_string(),
            tree: crate::map::git(
                repo,
                &["ls-tree", "-r", "--full-tree", "--name-only", "-z", tip],
            )
            .unwrap_or_default()
            .split_terminator('\0')
            .map(String::from)
            .collect(),
            ..Cache::default()
        };
    }
    if let Some(tip) = tip
        && which == Which::Team
        && cache.texts.is_none()
    {
        cache.texts = Some(text_commits(repo, tip, &marks, &mut cache.maps));
    }
    let mut owned: HashMap<String, Vec<system_map::PartFiles>> = HashMap::new();
    let mut found = Vec::new();
    for id in &ids {
        let mark = marks.parts.get(id);
        let mut files = BTreeSet::new();
        if let Some(base) = tip.and_then(|_| cache.baseline(repo, id, which, mark)) {
            let by_part = owned.entry(base.clone()).or_insert_with(|| {
                let changed = changed_since(repo, cache, &base).unwrap_or_default();
                system_map::touched_for_map(&map, &changed).parts
            });
            if let Some(part) = by_part.iter().find(|p| p.id == *id) {
                files.extend(part.files.iter().cloned());
            }
            let checked = mark
                .filter(|m| m.passed.as_ref() == Some(&base))
                .and_then(|m| m.paths.clone());
            let previous = checked.or_else(|| {
                // The commit's own map is the team's.
                if which == Which::Mine {
                    return None;
                }
                cache
                    .maps
                    .entry(base.clone())
                    .or_insert_with(|| {
                        crate::ratify::map_at(repo, &base)
                            .text()
                            .and_then(|s| system_map::parse_lenient(s).ok())
                    })
                    .as_ref()
                    .and_then(|m| m.part_paths(id))
            });
            if let (Some(previous), Some(now)) = (previous, map.part_paths(id))
                && now != previous
            {
                for rules in [&previous, &now] {
                    cache
                        .owned
                        .entry(rules.clone())
                        .or_insert_with(|| rules.owned(&cache.tree));
                }
                files.extend(
                    cache.owned[&previous]
                        .symmetric_difference(&cache.owned[&now])
                        .cloned(),
                );
            }
        }
        if !files.is_empty()
            || mark.is_some_and(|m| m.edited)
            || flags.iter().any(|flag| flag.part == *id)
        {
            found.push(system_map::PartFiles {
                id: id.to_string(),
                files: files.into_iter().collect(),
            });
        }
    }
    found
}

impl Cache {
    fn baseline(
        &mut self,
        repo: &Path,
        id: &str,
        which: Which,
        mark: Option<&Marks>,
    ) -> Option<String> {
        // The commits hold the team's text, which says nothing of a Personal map's part with the same id.
        let team = self.texts.as_ref().filter(|_| which == Which::Team);
        let text = team.and_then(|texts| texts.get(id));
        let pass = mark.and_then(|m| m.passed.as_ref());
        match (text, pass) {
            (Some(text), Some(pass)) if text != pass => {
                let later = self
                    .pass_is_later
                    .entry((text.clone(), pass.clone()))
                    .or_insert_with(|| {
                        crate::map::git(repo, &["merge-base", "--is-ancestor", text, pass]).is_ok()
                    });
                Some(if *later { pass } else { text }.clone())
            }
            _ => pass.or(text).cloned(),
        }
    }
}

/// The files changed from `base` to `cache`'s tip, but the map's own file, whose text is what drifts; none when git does not answer.
fn changed_since(repo: &Path, cache: &mut Cache, base: &str) -> Option<Vec<String>> {
    let tip = cache.tip.clone();
    cache
        .changed
        .entry(base.to_string())
        .or_insert_with(|| {
            let names = crate::map::git(
                repo,
                &["diff", "--no-renames", "--name-only", "-z", base, &tip],
            )
            .ok()?;
            Some(
                names
                    .split('\0')
                    .filter(|name| !name.is_empty() && *name != system_map::MAP_FILE)
                    .map(String::from)
                    .collect(),
            )
        })
        .clone()
}

/// A part's text in the version 2 map `map`: its name, caption, purpose and held items; none when the map has no such part.
fn text_of(map: &Value, id: &str) -> Option<Value> {
    let part = (map["parts"].as_array()?.iter()).find(|part| part["id"] == id)?;
    Some(Value::Array(
        ["name", "caption", "purpose", "holds"]
            .iter()
            .map(|field| part[field].clone())
            .collect(),
    ))
}

/// Each part of the map at `tip` with the last first-parent commit up to `tip` that changed its text ([`text_of`]): walking back the
/// commits that changed the map file, the first whose parent's map holds other text for the part, or none of it. A parent whose map
/// git cannot read is passed over; empty when `tip` has no map that reads.
fn text_commits(
    repo: &Path,
    tip: &str,
    marks: &Stored,
    maps: &mut HashMap<String, Option<system_map::Map>>,
) -> BTreeMap<String, String> {
    use crate::ratify::MapRead;
    let mut found = BTreeMap::new();
    let mut current = crate::ratify::map_at(repo, tip);
    let Some(source) = current.text() else {
        return found;
    };
    let Ok(now) = system_map::convert_value(source) else {
        return found;
    };
    maps.insert(tip.to_string(), system_map::parse_lenient(source).ok());
    let mut open: BTreeMap<String, Value> = (now["parts"].as_array().into_iter().flatten())
        .filter_map(|part| {
            let id = part["id"].as_str()?;
            Some((id.to_string(), text_of(&now, id)?))
        })
        .collect();
    let Ok(log) = crate::map::git(
        repo,
        &[
            "rev-list",
            "--first-parent",
            tip,
            "--",
            system_map::MAP_FILE,
        ],
    ) else {
        return found;
    };
    // Consecutive entries are the same maps we would read at a commit and its
    // first parent. Keep the younger map when this commit is a text baseline.
    let legacy: BTreeSet<_> = marks
        .parts
        .values()
        .filter(|mark| mark.paths.is_none())
        .filter_map(|mark| mark.passed.as_deref())
        .collect();
    let mut keep = |commit: &str, at: &MapRead| {
        maps.entry(commit.to_string()).or_insert_with(|| {
            at.text()
                .and_then(|source| system_map::parse_lenient(source).ok())
        });
    };
    let commits: Vec<_> = log.lines().collect();
    // `current` is the map of the first; the rest are read as the walk comes to them.
    let mut older = crate::history::map_versions(repo, commits.get(1..).unwrap_or_default());
    for &commit in &commits {
        if legacy.contains(commit) {
            keep(commit, &current);
        }
        if open.is_empty() {
            break;
        }
        let previous = older.next().map_or(MapRead::Absent, |(parent, text)| {
            text.map_or_else(|| crate::ratify::map_at(repo, parent), MapRead::Read)
        });
        let at = std::mem::replace(&mut current, previous);
        let before = match &current {
            MapRead::Read(source) => match system_map::convert_value(source) {
                Ok(map) => map,
                Err(_) => continue,
            },
            MapRead::Absent => Value::Null,
            MapRead::Unanswered => continue,
        };
        let count = open.len();
        open.retain(|id, text| {
            let same = text_of(&before, id).as_ref() == Some(text);
            if !same {
                found.insert(id.clone(), commit.to_string());
            }
            same
        });
        if open.len() < count {
            keep(commit, &at);
        }
    }
    found
}

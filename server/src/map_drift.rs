//! Drifted parts (spec #1092, "The free check and the chip" and Q27; ticket #1104): the parts of the shown map whose text may no
//! longer hold. Nothing here runs a model.
//!
//! - **A part is drifted** when a file it owns on the shown map changed after its baseline, its paths gained or lost files, or a light edit made or reshaped it
//!   (`map_edits::map_edit` reports which), or while an item on it has an open flag.
//! - **The baseline** is the later of the last first-parent commit of the default branch that changed the part's text (its name,
//!   caption, purpose and held items) in `system-map.json`, and the default-branch commit of the last recorded still-true pass of
//!   the part. A file counts as changed when it differs between the baseline and the default branch's tip: the commit the still-true
//!   check reads (`map_review::still_true_of`), so a change in the checkout drifts nothing until it lands. A part with neither point,
//!   such as one only in a checkout map, drifts only by an edit.
//! - **Kept** in the data folder, `map-drift/<project>.json`: each part's last pass and whether an edit marked it since. A pass clears
//!   the mark; the next edit sets it again, and an Undo or Discard of the edit that set it takes it back.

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
    /// Each part of the tip's map with the last first-parent commit that changed its text.
    texts: BTreeMap<String, String>,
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
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    merged_reviews: BTreeSet<u64>,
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

/// One part's marks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Marks {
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

/// Where the marks of the project that holds `folder` are kept: `map-drift/<main>.json` in the data folder, named by its main
/// checkout as git spells it, so any folder of the project, however its path is written (on Windows `\\?\C:\…` or `C:/…`), finds
/// the same file; none outside git or with no home folder.
fn file_of(folder: &str) -> Option<PathBuf> {
    let main = studio_workbench::main_checkout(Path::new(folder)).ok()?;
    crate::pr_briefs::project_path("map-drift", &main).map(|path| path.with_extension("json"))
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

/// `change` made on the marks of `main`, and written back.
fn update(folder: &str, change: impl FnOnce(&mut Stored)) -> Result<(), String> {
    let file = file_of(folder).ok_or_else(|| format!("{folder} has no drift marks to keep"))?;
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

/// Keeps a verdict on the item's text-only hash. Dates are Unix seconds.
pub fn keep_flag(
    project: &str,
    item: &str,
    hash: &str,
    why: &str,
    summary: Option<&str>,
    at: u64,
) -> Result<(), String> {
    update(project, |stored| {
        stored.keep_flag(item, hash, why, summary, CheckTime::local(at));
    })
}

impl Stored {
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
    update(project, |stored| {
        stored.support_text(item, hash, CheckTime::local(at));
    })
}

/// Records the still-true check's verdicts on the text it checked.
pub(crate) fn record_verdicts(
    project: &str,
    verdicts: &[crate::map_review::Verdict],
) -> Result<(), String> {
    let at = crate::ratify::now();
    update(project, |stored| {
        for verdict in verdicts {
            stored.apply_verdict(verdict, CheckTime::local(at));
        }
    })
}

impl Stored {
    fn apply_verdict(&mut self, verdict: &crate::map_review::Verdict, time: CheckTime) {
        let item = &verdict.id;
        // Still-true keys append the changed files' hash.
        let hash = verdict.hash.split('-').next().unwrap_or(&verdict.hash);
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
        let hash = verdict.hash.split('-').next().unwrap_or(&verdict.hash);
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

/// Saves the receipt with its verdicts, before fog advances past the merge.
pub(crate) fn record_merge(
    project: &str,
    pr: u64,
    verdicts: &[(crate::map_review::Verdict, Option<String>)],
) -> Result<(), String> {
    if verdicts.is_empty() {
        return Ok(());
    }
    update(project, |stored| {
        if stored.merged_reviews.insert(pr) {
            for (verdict, landed) in verdicts {
                stored.apply_merge(verdict, landed.as_deref());
            }
        }
    })
}

pub(crate) fn open_flags(project: &str, shown: &str) -> Vec<DriftFlag> {
    let stored = file_of(project).map(|file| read(&file)).unwrap_or_default();
    let by_id: BTreeMap<_, _> = stored
        .flags
        .iter()
        .map(|flag| (flag.item.as_str(), flag))
        .collect();
    if by_id.is_empty() {
        return Vec::new();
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
    if parts.is_empty() {
        return Ok(());
    }
    let map = system_map::parse_lenient(checked)?;
    update(project, |stored| {
        for part in parts {
            stored.parts.insert(
                part.clone(),
                Marks {
                    passed: Some(commit.to_string()),
                    paths: map.part_paths(part),
                    edited: false,
                },
            );
        }
    })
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
                if marks.passed.is_none() {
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
    drifted_with_flags(repo, main, shown, cache, &flags)
}

pub(crate) fn drifted_with_flags(
    repo: &Path,
    main: &str,
    shown: &str,
    cache: &mut Cache,
    flags: &[DriftFlag],
) -> Vec<system_map::PartFiles> {
    let (Ok(map), Ok(value)) = (
        system_map::parse_lenient(shown),
        system_map::convert_value(shown),
    ) else {
        return Vec::new();
    };
    let ids =
        (value["parts"].as_array().into_iter().flatten()).filter_map(|part| part["id"].as_str());
    let marks = file_of(main).map(|file| read(&file)).unwrap_or_default();
    let tip = crate::map::default_ref(repo)
        .and_then(|(reference, _)| crate::map::git(repo, &["rev-parse", &reference]).ok());
    if let Some(tip) = &tip
        && cache.tip != *tip
    {
        *cache = Cache {
            tip: tip.clone(),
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
        cache.texts = text_commits(repo, tip, &marks, &mut cache.maps);
    }
    let mut owned: HashMap<String, Vec<system_map::PartFiles>> = HashMap::new();
    let mut found = Vec::new();
    for id in ids {
        let mark = marks.parts.get(id);
        let mut files = BTreeSet::new();
        if let Some(base) = tip.as_ref().and_then(|_| cache.baseline(repo, id, mark)) {
            let by_part = owned.entry(base.clone()).or_insert_with(|| {
                let changed = changed_since(repo, cache, &base).unwrap_or_default();
                system_map::touched_for_map(&map, &changed).parts
            });
            if let Some(part) = by_part.iter().find(|p| p.id == id) {
                files.extend(part.files.iter().cloned());
            }
            let checked = mark
                .filter(|m| m.passed.as_ref() == Some(&base))
                .and_then(|m| m.paths.clone());
            let previous = checked.or_else(|| {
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
            || flags.iter().any(|flag| flag.part == id)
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
    fn baseline(&mut self, repo: &Path, id: &str, mark: Option<&Marks>) -> Option<String> {
        let text = self.texts.get(id);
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
    let mut commits = log.lines().peekable();
    while let Some(commit) = commits.next() {
        if legacy.contains(commit) {
            keep(commit, &current);
        }
        if open.is_empty() {
            break;
        }
        let previous = commits.peek().map_or(MapRead::Absent, |parent| {
            crate::ratify::map_at(repo, parent)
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

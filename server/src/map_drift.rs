//! Drifted parts (spec #1092, "The free check and the chip" and Q27; ticket #1104): the parts of the shown map whose text may no
//! longer hold. Nothing here runs a model.
//!
//! - **A part is drifted** when a file it owns on the shown map changed after its baseline, or a light edit made or reshaped it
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
}

/// A project's drift marks as plotkeeper keeps them. A reader ignores a field it does not know.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    parts: BTreeMap<String, Marks>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    flags: Vec<Flag>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Flag {
    item: String,
    hash: String,
    why: String,
    summary: Option<String>,
    first_flagged_at: u64,
    supported_hash: Option<String>,
    supported_at: Option<u64>,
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
        stored.keep_flag(item, hash, why, summary, at);
    })
}

impl Stored {
    fn keep_flag(&mut self, item: &str, hash: &str, why: &str, summary: Option<&str>, at: u64) {
        let mut flag = Flag {
            item: item.into(),
            hash: hash.into(),
            why: why.into(),
            summary: summary.map(String::from),
            first_flagged_at: at,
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

    fn support_text(&mut self, item: &str, hash: &str, at: u64) {
        if let Some(flag) = self.flags.iter_mut().find(|flag| flag.item == item) {
            flag.supported_hash = Some(hash.into());
            flag.supported_at = Some(at);
        }
    }
}

/// Records which text a check supported. The flag stays stored so Undo can reopen it.
pub fn support_text(project: &str, item: &str, hash: &str, at: u64) -> Result<(), String> {
    update(project, |stored| stored.support_text(item, hash, at))
}

/// Records the still-true check's verdicts on the text it checked.
pub(crate) fn record_verdicts(
    project: &str,
    verdicts: &[crate::map_review::Verdict],
) -> Result<(), String> {
    let at = crate::ratify::now();
    update(project, |stored| {
        for verdict in verdicts {
            // Still-true verdict keys append a hyphen and a file hash to the text hash.
            let hash = verdict.hash.split('-').next().unwrap_or(&verdict.hash);
            if verdict.verdict != crate::map_review::VERDICTS[0] {
                stored.keep_flag(
                    &verdict.id,
                    hash,
                    &verdict.why,
                    verdict.summary.as_deref(),
                    at,
                );
            } else {
                stored.support_text(&verdict.id, hash, at);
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
pub fn record_passes(project: &str, commit: &str, parts: &[String]) -> Result<(), String> {
    if parts.is_empty() {
        return Ok(());
    }
    update(project, |stored| {
        for part in parts {
            stored.parts.insert(
                part.clone(),
                Marks {
                    passed: Some(commit.to_string()),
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
    part: &str,
    purpose: Option<&str>,
) -> Result<Option<Marks>, String> {
    let mut before = None;
    update(project, |stored| {
        let marks = Marks {
            passed: Some(commit.to_string()),
            edited: false,
        };
        if let Some(text) = purpose {
            stored.support_text(
                &format!("part:{part}/purpose"),
                // SetText trims a field before putting it on the map.
                &crate::map_review::hash(text.trim()),
                crate::ratify::now(),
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
/// files it owns that changed after its baseline (none for a part an edit alone drifted); `cache` keeps what was read of the default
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
            texts: text_commits(repo, tip),
            changed: HashMap::new(),
        };
    }
    // The files each baseline's change gives each part, read once per baseline.
    let mut owned: HashMap<String, Vec<system_map::PartFiles>> = HashMap::new();
    let mut found = Vec::new();
    for id in ids {
        let mark = marks.parts.get(id);
        let baselines = tip.as_ref().map_or_else(Vec::new, |_| {
            [cache.texts.get(id), mark.and_then(|m| m.passed.as_ref())]
                .into_iter()
                .flatten()
                .cloned()
                .collect()
        });
        // Changed after each baseline, so after the later of them.
        let mut files: Option<BTreeSet<String>> = None;
        for base in baselines {
            let Some(changed) = changed_since(repo, cache, &base) else {
                continue;
            };
            let by_part = owned
                .entry(base)
                .or_insert_with(|| system_map::touched_for_map(&map, &changed).parts);
            let mine: BTreeSet<String> = (by_part.iter().find(|p| p.id == id))
                .map(|p| p.files.iter().cloned().collect())
                .unwrap_or_default();
            files = Some(match files {
                Some(before) => before.intersection(&mine).cloned().collect(),
                None => mine,
            });
        }
        let files: Vec<String> = files.unwrap_or_default().into_iter().collect();
        if !files.is_empty()
            || mark.is_some_and(|m| m.edited)
            || flags.iter().any(|flag| flag.part == id)
        {
            found.push(system_map::PartFiles {
                id: id.to_string(),
                files,
            });
        }
    }
    found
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
fn text_commits(repo: &Path, tip: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let Some(now) = crate::ratify::map_at(repo, tip)
        .text()
        .and_then(|text| system_map::convert_value(text).ok())
    else {
        return found;
    };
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
    for commit in log.lines() {
        if open.is_empty() {
            break;
        }
        let parent = format!("{commit}^");
        let before = match crate::ratify::map_at(repo, &parent) {
            crate::ratify::MapRead::Read(text) => match system_map::convert_value(&text) {
                Ok(map) => map,
                Err(_) => continue,
            },
            crate::ratify::MapRead::Absent => Value::Null,
            // The first commit has no parent, so its map is where every part still open came in.
            crate::ratify::MapRead::Unanswered
                if crate::map::git(repo, &["rev-parse", "--verify", "-q", &parent]).is_err() =>
            {
                Value::Null
            }
            crate::ratify::MapRead::Unanswered => continue,
        };
        open.retain(|id, text| {
            let same = text_of(&before, id).as_ref() == Some(text);
            if !same {
                found.insert(id.clone(), commit.to_string());
            }
            same
        });
    }
    found
}

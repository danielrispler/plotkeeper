//! The fog of the Map view (spec danielrispler/plotkeeper#306, ticket #310): what landed on the default branch (`Refs::walked`, #1377) since
//! Daniel last caught up, kept per part as a list of commits, each `thin` or `thick`. Never a count: the window shows only the
//! strongest, and only what Daniel's effective tier lets through.
//!
//! The walk is first-parent, from the commit last processed to the ref's tip. Each commit's changed paths are placed by the
//! union of its map and its parent's, so a file moved between parts touches both. Strength is by what changed, never by how
//! much: thick when a law on the part, a link at it, a flow through it or its `paths` changed, or it was added; thin when
//! files it owns changed or only its `name`, `caption`, `purpose`, `holds` or `zone` did (a version 1 map's `description` read as
//! its `purpose`); nothing for `ignored` or `tier`.
//!
//! A commit whose map or parent's map is missing or does not read (a Personal map's, or a tracked map's from before it was committed),
//! and every commit while the project has a Personal map beside a team's (spec #1713), is filed by its paths instead, a file entry
//! (#1372): always thin, and placed on parts by the map on screen each time fog is read, so a renamed, split, merged or rebuilt map, or
//! a folder placed later, keeps every unread change on the part that owns it now.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::Path,
    rc::Rc,
};

use studio_workbench::run::{self, RunError, run_until_with_input};

use crate::map::{
    CheckFailed, Refs, Status, UserState, asked_git, checked_git, compared_with, git, is_shallow,
    read_map, read_team_at, read_user, readable, update_user,
};
use crate::personal_map::Which;
use crate::ratify::checked_map_at;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Strength {
    Thin,
    Thick,
}

/// One commit that changed a part and that Daniel has not caught up on: the PR it came from, when its subject names one, and why it
/// fogs the part (`Change::why`). An entry filed before #495 has neither.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub commit: String,
    pub strength: Strength,
    #[serde(default)]
    pub pr: Option<u64>,
    #[serde(default)]
    pub why: Vec<String>,
    /// The part's changed lines in the commit, as This week counts them; 0 for an entry filed before #1372.
    #[serde(default)]
    pub lines: u64,
}

/// A commit that holds no readable map, or whose parent holds none, or that was walked while the project had a Personal map, and that
/// Daniel has not caught up on (#1372): the PR its subject names and each of its changed paths with its changed lines. A path leaves when
/// a part that owns it is caught up on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileEntry {
    #[serde(default)]
    pub pr: Option<u64>,
    #[serde(default)]
    pub paths: BTreeMap<String, u64>,
}

/// A project's fog, in `map-state.json`: the commit of the first open, the last commit walked, and each part's entries.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct FogState {
    #[serde(default)]
    pub first: Option<String>,
    #[serde(default)]
    pub processed: Option<String>,
    /// The first walk with merged review support has established its baseline.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reviews_started: bool,
    /// A map state of this project has shown mist (after tier filtering); it never goes back (#1376). Once set, the live map draws
    /// no weekly brackets.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub misted: bool,
    #[serde(default)]
    pub parts: BTreeMap<String, Vec<Entry>>,
    /// The file entries, by commit (#1372).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, FileEntry>,
    /// What Daniel has read of each PR's brief, by PR number (spec #334, ticket #342).
    #[serde(default)]
    pub reads: BTreeMap<u64, PrRead>,
    /// Chapters finished after merge. Only the per-part touches count for staleness.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub past_reads: BTreeMap<String, PrRead>,
}

/// A chapter read to its end: the PR head the brief was written for, and when.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterRead {
    pub head: String,
    pub at: u64,
}

/// How far Daniel has read a PR's brief: the parts each chapter lights, in the brief's order, and the chapters finished.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrRead {
    #[serde(default)]
    pub lit: Vec<Vec<String>>,
    #[serde(default)]
    pub chapters: BTreeMap<usize, ChapterRead>,
}

impl PrRead {
    pub(crate) fn mark(&mut self, chapter: usize, head: &str, lit: Vec<Vec<String>>, at: u64) {
        if self.lit != lit {
            self.chapters.clear();
            self.lit = lit;
        }
        self.chapters.insert(
            chapter,
            ChapterRead {
                head: head.into(),
                at,
            },
        );
    }

    pub(crate) fn chapters_at(&self, head: &str) -> impl Iterator<Item = usize> {
        self.chapters
            .iter()
            .filter(move |(_, read)| read.head == head)
            .map(|(&i, _)| i)
    }

    /// The parts whose every lighting chapter is read; a part no chapter lights is never in it.
    pub fn complete_parts(&self) -> BTreeSet<String> {
        self.complete_when(|i| self.chapters.contains_key(&i))
    }

    fn complete_when(&self, read: impl Fn(usize) -> bool) -> BTreeSet<String> {
        let parts: BTreeSet<&String> = self.lit.iter().flatten().collect();
        parts
            .into_iter()
            .filter(|part| {
                self.lit
                    .iter()
                    .enumerate()
                    .filter(|(_, lit)| lit.contains(part))
                    .all(|(i, _)| read(i))
            })
            .cloned()
            .collect()
    }

    /// Every chapter of the brief is read.
    pub fn fully_read(&self) -> bool {
        !self.lit.is_empty() && (0..self.lit.len()).all(|i| self.chapters.contains_key(&i))
    }

    /// Every chapter is read, each at `head`: a read of an older head does not count once the PR moved on.
    pub fn fully_read_at(&self, head: &str) -> bool {
        self.fully_read() && self.chapters.values().all(|read| read.head == head)
    }

    /// The head `part` was read at: the earliest read of the chapters that light it, so a push after any of them is seen.
    fn read_head(&self, part: &str) -> Option<&str> {
        self.lit
            .iter()
            .enumerate()
            .filter(|(_, lit)| lit.iter().any(|p| p == part))
            .filter_map(|(i, _)| self.chapters.get(&i))
            .min_by_key(|read| read.at)
            .map(|read| read.head.as_str())
    }
}

/// One commit Daniel has not caught up on, placed on a part: a per-part entry, or a file entry with the part's paths in it (`paths`,
/// empty for a per-part entry), and the part's changed lines in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnreadCommit {
    pub commit: String,
    pub strength: Strength,
    pub pr: Option<u64>,
    pub why: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    pub lines: u64,
}

/// What a misted part has not been caught up on: its unread commits and their changed lines in all.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unread {
    pub commits: Vec<UnreadCommit>,
    pub lines: u64,
}

/// The part of `map` that owns each of `paths`; a path no part owns, an ignored one and the map file are left out.
fn owners<'a>(
    map: &system_map::Map,
    paths: impl Iterator<Item = &'a String>,
) -> BTreeMap<String, String> {
    let paths: Vec<String> = paths.cloned().collect();
    system_map::touched_for_map(map, &paths)
        .parts
        .into_iter()
        .flat_map(|part| {
            let id = part.id;
            part.files.into_iter().map(move |file| (file, id.clone()))
        })
        .collect()
}

/// "3 files": the count `Change::why` ends with.
fn files_word(count: usize) -> String {
    format!("{count} file{}", if count == 1 { "" } else { "s" })
}

/// Every unread commit by the part it is on: each part's per-part entries, then the file entries whose paths `source`, the map on
/// screen, places on it.
pub(crate) fn placed(user: &UserState, source: &str) -> BTreeMap<String, Vec<UnreadCommit>> {
    let mut placed: BTreeMap<String, Vec<UnreadCommit>> = user
        .fog
        .parts
        .iter()
        .map(|(part, entries)| {
            let commits = entries.iter().map(|e| UnreadCommit {
                commit: e.commit.clone(),
                strength: e.strength,
                pr: e.pr,
                why: e.why.clone(),
                paths: Vec::new(),
                lines: e.lines,
            });
            (part.clone(), commits.collect())
        })
        .collect();
    let Ok(map) = system_map::parse_lenient(source) else {
        return placed;
    };
    let owner = owners(&map, user.fog.files.values().flat_map(|f| f.paths.keys()));
    for (commit, file) in &user.fog.files {
        let mut by_part: BTreeMap<&String, Vec<String>> = BTreeMap::new();
        for path in file.paths.keys() {
            if let Some(part) = owner.get(path) {
                by_part.entry(part).or_default().push(path.clone());
            }
        }
        for (part, paths) in by_part {
            placed.entry(part.clone()).or_default().push(UnreadCommit {
                commit: commit.clone(),
                strength: Strength::Thin,
                pr: file.pr,
                why: vec![files_word(paths.len())],
                lines: paths.iter().map(|p| file.paths[p]).sum(),
                paths,
            });
        }
    }
    placed
}

/// What each part `effective` shows misted has not been caught up on, placed as the mist is.
pub fn unread(user: &UserState, source: &str) -> BTreeMap<String, Unread> {
    let shown = effective(user, source);
    placed(user, source)
        .into_iter()
        .filter(|(part, _)| shown.contains_key(part))
        .map(|(part, commits)| {
            let lines = commits.iter().map(|c| c.lines).sum();
            (part, Unread { commits, lines })
        })
        .collect()
}

/// The misted part to read first, and why (#1376): the map state sends it, so Start with and the plate never disagree.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NextToRead {
    pub part: String,
    pub why: String,
}

/// Next to read among the misted parts (`unread`, as `unread` places them on `source`): thick first, then the most unread changed
/// lines, then the most distinct dependent parts, then the first part id, as This week's starting part counts and breaks ties. No
/// tier: tiers already decide what can mist.
pub fn next(unread: &BTreeMap<String, Unread>, source: &str) -> Option<NextToRead> {
    let map = system_map::parse_lenient(source).ok()?;
    let dependents: BTreeMap<&str, usize> = map.part_dependents().collect();
    let (part, strength, _, dependents) = unread
        .iter()
        .map(|(part, unread)| {
            // A misted part's strongest unread commit is the strength it shows: an Interface-only part mists only for a thick one.
            let strength = unread.commits.iter().map(|c| c.strength).max();
            let dependents = dependents.get(part.as_str()).copied().unwrap_or(0);
            (part, strength, unread.lines, dependents)
        })
        .max_by_key(|&(part, strength, lines, dependents)| {
            (strength, lines, dependents, std::cmp::Reverse(part))
        })?;
    let why = match (strength, dependents) {
        (Some(Strength::Thick), _) => "a law, link or flow changed here".to_string(),
        (_, 0) => "the most changed since you caught up".to_string(),
        (_, 1) => "the most changed since you caught up, and 1 part depends on it".to_string(),
        (_, n) => format!("the most changed since you caught up, and {n} parts depend on it"),
    };
    Some(NextToRead {
        part: part.clone(),
        why,
    })
}

/// How strongly each part of `source` shows fog under Daniel's effective tiers: black box never, interface only for thick.
/// A part that is no longer in the map shows nothing.
pub fn effective(user: &UserState, source: &str) -> BTreeMap<String, Strength> {
    let Ok(map) = serde_json::from_str::<Value>(source) else {
        return BTreeMap::new();
    };
    let placed = placed(user, source);
    let mut shown = BTreeMap::new();
    for part in map["parts"].as_array().into_iter().flatten() {
        let Some(id) = part["id"].as_str() else {
            continue;
        };
        let tier = user
            .tiers
            .get(id)
            .map(String::as_str)
            .or(part["tier"].as_str())
            .unwrap_or("core");
        let own = placed.get(id).into_iter().flatten();
        let strength = match tier {
            "black-box" => None,
            "interface" => own
                .map(|e| e.strength)
                .filter(|s| *s == Strength::Thick)
                .max(),
            _ => own.map(|e| e.strength).max(),
        };
        if let Some(strength) = strength {
            shown.insert(id.to_string(), strength);
        }
    }
    shown
}

/// The items of `map[key]` as a list, empty when the key is missing.
fn items<'a>(map: &'a Value, key: &str) -> Vec<&'a Value> {
    map[key]
        .as_array()
        .map(|a| a.iter().collect())
        .unwrap_or_default()
}

fn named<'a>(map: &'a Value, key: &str, id: &str) -> Option<&'a Value> {
    items(map, key).into_iter().find(|item| item["id"] == id)
}

/// The words of the links at `part`: each one's id with its kind and reason, whose change is thin for the parts at its ends.
fn link_words(map: &Value, part: &str) -> Vec<(Value, Value, Value)> {
    items(map, "links")
        .into_iter()
        .filter(|l| l["from"] == part || l["to"] == part)
        .map(|l| (l["id"].clone(), l["kind"].clone(), l["reason"].clone()))
        .collect()
}

/// What a map says about `part` that makes a change to it structural: the laws on it, the links at it, the flows through them.
fn structure(map: &Value, part: &str) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
    let pick = |item: &Value, fields: &[&str]| {
        Value::Object(
            fields
                .iter()
                .map(|f| (f.to_string(), item[*f].clone()))
                .collect(),
        )
    };
    let laws = items(map, "laws")
        .into_iter()
        .filter(|l| l["on"] == part)
        .map(|l| pick(l, &["id", "on", "backing", "text"]))
        .collect();
    let touching: Vec<&Value> = items(map, "links")
        .into_iter()
        .filter(|l| l["from"] == part || l["to"] == part)
        .collect();
    let flows = items(map, "flows")
        .into_iter()
        .filter(|f| {
            items(f, "hops")
                .iter()
                .any(|h| touching.iter().any(|l| h["link"] == l["id"]))
        })
        .cloned()
        .collect();
    let links = touching
        .into_iter()
        .map(|l| pick(l, &["id", "from", "to"]))
        .collect();
    (laws, links, flows)
}

/// What a commit did to a part: its strength, and why, in the order the sheet tells it (#495): "added", "paths", each law, link and flow
/// whose say on the part changed (`law <id>`, `link <id>`, `flow <id>`; a link's kind or reason too), each of the part's own words that
/// changed (`name`, `caption`, `purpose`, `holds`, `zone`), and the count of its files changed (`3 files`); and the changed lines of
/// those files.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub strength: Strength,
    pub why: Vec<String>,
    pub lines: u64,
}

/// The ids, each with its kind's word, of the items whose value differs between `old` and `new`, in `new`'s order, then the removed.
fn changed_ids(kind: &str, old: &[Value], new: &[Value]) -> Vec<String> {
    let id = |item: &Value| item["id"].as_str().unwrap_or_default().to_string();
    let mut ids: Vec<String> = Vec::new();
    for item in new.iter().chain(old) {
        let key = id(item);
        let before = old.iter().find(|o| id(o) == key);
        let after = new.iter().find(|n| id(n) == key);
        if before != after && !ids.contains(&key) {
            ids.push(key);
        }
    }
    ids.into_iter().map(|key| format!("{kind} {key}")).collect()
}

/// The strength each live part of `new` gets from a commit that changed `changed` (each path's changed lines in `lines`), against
/// the map `old` of its parent, with why. `None` when a side's map is missing or does not read: nothing can be told apart, so the
/// commit is filed by its paths.
pub fn explain(
    old: Option<&str>,
    new: Option<&str>,
    changed: &[String],
    lines: &BTreeMap<String, u64>,
) -> Option<BTreeMap<String, Change>> {
    let mut found = BTreeMap::new();
    let (old, new) = (old?, new?);
    // Both sides as version 2, so a version 1 map's `description` is compared as its `purpose`.
    let (old_map, new_map) = (
        system_map::parse_lenient(old).ok()?,
        system_map::parse_lenient(new).ok()?,
    );
    let (old, new) = (
        system_map::convert_value(old).ok()?,
        system_map::convert_value(new).ok()?,
    );
    // The union of both maps places the paths, so a file that changed hands touches both parts.
    let mut files: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for map in [&old_map, &new_map] {
        for part in system_map::touched_for_map(map, changed).parts {
            files.entry(part.id).or_default().extend(part.files);
        }
    }
    for part in items(&new, "parts") {
        let Some(id) = part["id"].as_str() else {
            continue;
        };
        let mut why = Vec::new();
        let strength = match named(&old, "parts", id) {
            None => {
                why.push("added".to_string());
                Some(Strength::Thick)
            }
            Some(before) => {
                let (old_laws, old_links, old_flows) = structure(&old, id);
                let (new_laws, new_links, new_flows) = structure(&new, id);
                if before["paths"] != part["paths"] {
                    why.push("paths".to_string());
                }
                why.extend(changed_ids("law", &old_laws, &new_laws));
                let mut links = changed_ids("link", &old_links, &new_links);
                let thick = before["paths"] != part["paths"]
                    || (&old_laws, &old_links, &old_flows) != (&new_laws, &new_links, &new_flows);
                // A link's kind or reason is thin; its id is told once.
                let words = |map: &Value| {
                    link_words(map, id)
                        .into_iter()
                        .map(|(id, kind, reason)| {
                            serde_json::json!({"id": id, "kind": kind, "reason": reason})
                        })
                        .collect::<Vec<_>>()
                };
                for link in changed_ids("link", &words(&old), &words(&new)) {
                    if !links.contains(&link) {
                        links.push(link);
                    }
                }
                why.extend(links);
                why.extend(changed_ids("flow", &old_flows, &new_flows));
                why.extend(
                    ["name", "caption", "purpose", "holds", "zone"]
                        .iter()
                        .filter(|f| before[**f] != part[**f])
                        .map(ToString::to_string),
                );
                if thick {
                    Some(Strength::Thick)
                } else {
                    (!why.is_empty() || files.contains_key(id)).then_some(Strength::Thin)
                }
            }
        };
        if let Some(strength) = strength {
            let own = files.get(id);
            if let Some(files) = own {
                why.push(files_word(files.len()));
            }
            let lines = own
                .into_iter()
                .flatten()
                .map(|f| lines.get(f).copied().unwrap_or(0))
                .sum();
            found.insert(
                id.to_string(),
                Change {
                    strength,
                    why,
                    lines,
                },
            );
        }
    }
    Some(found)
}

/// The map `which` of `project`, or with none the one it shows, as fog measures it (ADR 0005), parsed; none when it has none that reads.
fn measured_map(project: &str, which: Option<Which>) -> Option<system_map::Map> {
    let source = match which {
        Some(which) => crate::part_catch_ups::map_of(project, which == Which::Mine),
        None => read_map(Path::new(project)).source,
    }?;
    system_map::parse_lenient(&source).ok()
}

/// What a walked commit files: per-part entries, or its paths when it or its parent holds no readable map or there is a Personal map.
enum Filed {
    Parts(BTreeMap<String, Change>),
    Files(BTreeMap<String, u64>),
}

type Found = Vec<(String, Option<u64>, Filed)>;

/// A line of the walk's listing, `hash<TAB>parents<TAB>subject`: the commit, its first parent and its subject. `git` trims the end of
/// the output, which can take an empty subject's tab (and a root commit's empty parents) on the last line, so a missing field is empty.
fn split_listed(line: &str) -> (&str, &str, &str) {
    let mut fields = line.splitn(3, '\t');
    let commit = fields.next().unwrap_or_default();
    let parents = fields.next().unwrap_or_default();
    let first_parent = parents.split(' ').next().unwrap_or_default();
    (commit, first_parent, fields.next().unwrap_or_default())
}

/// One call lists the first-parent commits `base..head`, oldest first, each as a line `hash<TAB>parents<TAB>subject`.
fn listed(repo: &Path, base: &str, head: &str) -> Result<String, CheckFailed> {
    let range = format!("{base}..{head}");
    checked_git(
        repo,
        head,
        &[
            "log",
            "--first-parent",
            "--reverse",
            "--format=%H%x09%P%x09%s",
            &range,
        ],
    )
}

/// Where `head` left the walk's last commit `done`, none when the two have no commit in common. A shallow clone cannot say that: the
/// history it lacks may hold one.
///
/// A `done` that was rewritten away and pruned (an amend, or the project cloned again at its path) fails every time, so it counts as
/// none in common once git lists the whole of `head`'s history without it. A `done` that history holds is a lost object: still a failure.
fn merge_base(repo: &Path, done: &str, head: &str) -> Result<Option<String>, CheckFailed> {
    let question = ["merge-base", done, head];
    let rewritten = || {
        checked_git(repo, head, &["rev-list", head])
            .is_ok_and(|history| history.lines().all(|commit| commit != done))
    };
    match asked_git(repo, done, &question) {
        Ok(None) if is_shallow(repo) => checked_git(repo, done, &question).map(Some),
        Err(CheckFailed::Git {
            error: RunError::Failed(_),
            ..
        }) if !is_shallow(repo) && rewritten() => Ok(None),
        base => base,
    }
}

/// The team's map of `project` ([`read_team_at`]), whose parts the briefs light, for the walk; none when it has none that reads. That
/// read takes a git that failed for no map on the default branch, so "none" there is asked again.
fn walked_map(repo: &Path, refs: &Refs, project: &str) -> Result<Option<String>, CheckFailed> {
    let read = read_team_at(Path::new(project), refs);
    if !read.personal && (read.source.is_some() || read.status == Status::Unreadable) {
        return Ok(read.source);
    }
    let committed = match refs.commit() {
        Some(commit) => checked_map_at(repo, commit)?,
        None => None,
    };
    match committed {
        Some(text) => Ok(readable(&text).ok()),
        None if read.status != Status::NotGit => Ok(read.source),
        // Git found no repository, then answered.
        None => Ok(read_team_at(Path::new(project), refs).source),
    }
}

/// Whether the repository has a Personal map, shown or not; a git that does not say where its folder is fails the walk.
fn has_personal(repo: &Path) -> Result<bool, CheckFailed> {
    if crate::personal_map::place(repo).is_err() {
        let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        checked_git(repo, "the Git folder", &args)?;
    }
    Ok(crate::personal_map::exists(repo))
}

/// What a walk read: what each commit files, and the PRs that merged, each with the map it left.
#[derive(Default)]
struct Walked {
    found: Found,
    merged: Vec<(u64, Option<Rc<str>>)>,
}

/// Reads the commits `base..head`; `source` is the team's map ([`walked_map`]). With a Personal map (`mine`) each commit files its
/// paths, whatever map it holds: that one is the team's, whose part ids are not the Personal map's.
fn walk(
    repo: &Path,
    fog: &FogState,
    (base, head): (&str, &str),
    source: &str,
    mine: bool,
) -> Result<Walked, CheckFailed> {
    let mut walked = Walked::default();
    let mut measured = None;
    let commits = listed(repo, base, head)?;
    // The map of the commit walked just before, by commit: the parent's map of the next one when it is that one's first parent.
    let mut before: Option<(String, Option<Rc<str>>)> = None;
    for line in commits.lines() {
        let (commit, first_parent, subject) = split_listed(line);
        let prev = before.take();
        let Some(parent) = compared_with(repo, commit, first_parent) else {
            continue;
        };
        let changed = checked_git(
            repo,
            commit,
            &["diff", "--no-renames", "--name-only", &parent, commit],
        )?;
        let changed: Vec<String> = changed.lines().map(String::from).collect();
        // A count that fails leaves every path at 0 lines: the change still fogs.
        let lines = crate::week::counted_lines(repo, commit).unwrap_or_default();
        let parent_text = match prev.filter(|(walked, _)| walked == first_parent) {
            Some((_, text)) => text,
            None => checked_map_at(repo, &parent)?.map(Rc::from),
        };
        let landed: Option<Rc<str>> = checked_map_at(repo, commit)?.map(Rc::from);
        // Most commits leave the map as it was: one copy of its text stands for them all.
        let landed = if landed == parent_text {
            parent_text.clone()
        } else {
            landed
        };
        let explained = (!mine)
            .then(|| explain(parent_text.as_deref(), landed.as_deref(), &changed, &lines))
            .flatten();
        before = Some((commit.to_string(), landed.clone()));
        let pr = crate::stop_rules::merge_number(subject);
        if fog.reviews_started
            && let Some(pr) = pr
        {
            walked.merged.push((pr, landed.clone()));
        }
        // A PR whose brief was read before it merged files only what changed since.
        let read = pr.and_then(|pr| fog.reads.get(&pr));
        let filed = match explained {
            Some(mut changes) => {
                if let Some(read) = read {
                    let squash = (commit, landed.as_deref());
                    after_reading(repo, squash, &changed, &lines, read, &mut changes);
                }
                Filed::Parts(changes)
            }
            None => {
                // The map file is never a part's, whichever map is on screen.
                let mut paths: BTreeMap<String, u64> = changed
                    .iter()
                    .filter(|path| *path != system_map::MAP_FILE)
                    .map(|path| (path.clone(), lines.get(path).copied().unwrap_or(0)))
                    .collect();
                if let Some(read) = read {
                    // The brief lights the parts of the map its PR landed with, or today's when it has none.
                    let own = landed
                        .as_deref()
                        .and_then(|text| system_map::parse_lenient(text).ok());
                    let map = own.as_ref().or_else(|| {
                        (measured.get_or_insert_with(|| system_map::parse_lenient(source).ok()))
                            .as_ref()
                    });
                    if let Some(map) = map {
                        files_after_reading(repo, commit, read, map, &mut paths);
                    }
                }
                Filed::Files(paths)
            }
        };
        walked.found.push((commit.to_string(), pr, filed));
    }
    Ok(walked)
}

/// Walks the commits that landed on the default branch since the last walk and files their fog; the first walk of a project
/// records the tip as the start when `open` (the view being opened), so every part starts clear, and does nothing otherwise.
///
/// A git that does not answer fails the whole walk: nothing is filed and the mark stays, so the next walk reads the same commits again.
/// A walk another one overtook starts again from the mark that one left, so `Ok` means that what landed is filed.
pub fn refresh(repo: &Path, file: &Path, project: &str, open: bool) -> Result<(), CheckFailed> {
    while !walk_to_tip(repo, None, file, project, open)? {}
    Ok(())
}

/// [`refresh`] for the check of what landed, which read `refs`. A walk another one overtook reads them again: that one may have gone
/// further than they say, and a walk to an older tip would file again what was cleared since.
pub(crate) fn refresh_to(
    repo: &Path,
    refs: &Refs,
    file: &Path,
    project: &str,
) -> Result<(), CheckFailed> {
    if walk_to_tip(repo, Some(refs), file, project, false)? {
        return Ok(());
    }
    refresh(repo, file, project, false)
}

/// One try of [`refresh`], at `refs` when they were read already; false when the mark moved meanwhile, so its walk was dropped.
fn walk_to_tip(
    repo: &Path,
    refs: Option<&Refs>,
    file: &Path,
    project: &str,
    open: bool,
) -> Result<bool, CheckFailed> {
    let fog = read_user(file, project).fog;
    if fog.processed.is_none() && !open {
        return Ok(true);
    }
    let read;
    let refs = if let Some(refs) = refs {
        refs
    } else {
        read = Refs::read(repo).answered()?;
        &read
    };
    let Some(head) = refs.walked.clone() else {
        return Ok(true);
    };
    let Some(done) = fog.processed.clone() else {
        update_user(file, project, |u| {
            if u.fog.processed.is_some() {
                return;
            }
            u.fog.reviews_started = true;
            u.fog.first = Some(head.clone());
            u.fog.processed = Some(head.clone());
        })
        .map_err(CheckFailed::Save)?;
        return Ok(true);
    };
    if done == head && fog.reviews_started {
        return Ok(true);
    }
    // A tip that no longer descends from the last one (a rebase, a reset, the walked branch switching sides) walks from their merge
    // base; what was filed before stays, and `apply` files each commit once. One with no commit in common walks nothing.
    //
    // A project with no map yet files nothing, so a map made later starts clear instead of misting every commit since the first open.
    let mine = has_personal(repo)?;
    let source = walked_map(repo, refs, project)?;
    let base = if mine || source.is_some() {
        merge_base(repo, &done, &head)?
    } else {
        None
    };
    let source = source.as_deref().unwrap_or_default();
    let Walked { found, merged } = match base {
        Some(base) => walk(repo, &fog, (&base, &head), source, mine)?,
        None => Walked::default(),
    };
    let vanished = vanished(repo, refs, &fog);
    // Every commit was read. A merge recorded by a walk whose mist is then not saved is recorded again, which changes nothing.
    let data = file.parent().unwrap_or(Path::new(""));
    for (pr, landed) in merged {
        crate::map_drift::record_merge(data, project, pr, landed.as_deref())
            .map_err(CheckFailed::Save)?;
    }
    let mut filed = false;
    update_user(file, project, |u| {
        if u.fog.reviews_started == fog.reviews_started {
            filed = apply(&mut u.fog, &done, head, found, source);
            u.fog.parts.retain(|_, entries| {
                entries.retain(|e| !vanished.contains(&e.commit));
                !entries.is_empty()
            });
            u.fog.files.retain(|commit, _| !vanished.contains(commit));
        }
    })
    .map_err(CheckFailed::Save)?;
    Ok(filed)
}

/// The commits `fog` holds entries of that neither the local default branch nor `origin`'s reaches any more (#1377): a rebased
/// commit's old copy, one a reset dropped. None when the branches cannot be read.
fn vanished(repo: &Path, refs: &Refs, fog: &FogState) -> HashSet<String> {
    let tips: Vec<&str> = refs
        .commit()
        .into_iter()
        .chain(refs.local.as_deref())
        .collect();
    if tips.is_empty() {
        return HashSet::new();
    }
    let stored: BTreeSet<&String> = fog
        .parts
        .values()
        .flatten()
        .map(|e| &e.commit)
        .chain(fog.files.keys())
        .collect();
    // One read: what the stored commits reach that no tip does, so a stored commit listed is one no tip reaches. A commit gc removed
    // is skipped (`--ignore-missing`) and keeps its entry until Mark as caught up; a failed or slow read keeps every entry, as loss
    // is worse than a duplicate.
    let input: String = (stored.iter().map(|c| c.as_str()))
        .chain(std::iter::once("--not"))
        .chain(tips)
        .map(|line| format!("{line}\n"))
        .collect();
    let Ok(out) = run_until_with_input(
        run::git(repo).args(["rev-list", "--ignore-missing", "--stdin"]),
        input.as_bytes(),
        crate::map::GIT_READ_LIMIT,
    ) else {
        return HashSet::new();
    };
    let unreached: HashSet<&str> = std::str::from_utf8(&out.stdout)
        .unwrap_or_default()
        .lines()
        .collect();
    stored
        .into_iter()
        .filter(|commit| unreached.contains(commit.as_str()))
        .cloned()
        .collect()
}

/// The PR a squash or merge commit came from.
pub(crate) fn subject_pr(repo: &Path, commit: &str) -> Option<u64> {
    let subject = git(repo, &["log", "-1", "--format=%s", commit]).ok()?;
    crate::stop_rules::merge_number(&subject)
}

/// What changed in `squash`'s paths since the head `x` a brief was read at, with the strength that diff earns; `squash` is the commit
/// and its map. `None` when `x` cannot be diffed (not in this repository): the commit's own fog stands then.
fn late_fog(
    repo: &Path,
    x: &str,
    (squash, landed): (&str, Option<&str>),
    squash_paths: &[String],
    lines: &BTreeMap<String, u64>,
) -> Option<BTreeMap<String, Change>> {
    let old = checked_map_at(repo, x).ok()??;
    let since = git(repo, &["diff", "--no-renames", "--name-only", x, squash]).ok()?;
    // Main's changes merged into the branch are in the diff from `x` but not in the squash commit's own: they fog nothing.
    let changed: Vec<String> = since
        .lines()
        .filter(|path| squash_paths.iter().any(|p| p == path))
        .map(String::from)
        .collect();
    // The squash commit's own lines stand for the paths' lines since the read.
    Some(explain(Some(&old), landed, &changed, lines).unwrap_or_default())
}

/// Replaces, for each part whose brief chapters were all read, the squash commit's strength by what changed after the read; `squash` is
/// the commit and its map.
fn after_reading(
    repo: &Path,
    squash: (&str, Option<&str>),
    squash_paths: &[String],
    lines: &BTreeMap<String, u64>,
    read: &PrRead,
    strengths: &mut BTreeMap<String, Change>,
) {
    let mut late: BTreeMap<String, Option<BTreeMap<String, Change>>> = BTreeMap::new();
    for part in read.complete_parts() {
        let Some(head) = read.read_head(&part) else {
            continue;
        };
        let since = late
            .entry(head.to_string())
            .or_insert_with(|| late_fog(repo, head, squash, squash_paths, lines));
        match since.as_ref().map(|s| s.get(&part)) {
            Some(Some(change)) => {
                strengths.insert(part, change.clone());
            }
            Some(None) => {
                strengths.remove(&part);
            }
            None => {}
        }
    }
}

/// Keeps, of the `paths` a squash commit is filed by, each one a part whose brief chapters were all read owns (placed by `map`, the one
/// the brief is of) only when it changed after that read, as `after_reading` does for parts. A head that cannot be diffed keeps them all.
fn files_after_reading(
    repo: &Path,
    squash: &str,
    read: &PrRead,
    map: &system_map::Map,
    paths: &mut BTreeMap<String, u64>,
) {
    let complete = read.complete_parts();
    let owner = owners(map, paths.keys());
    let mut since: BTreeMap<String, Option<BTreeSet<String>>> = BTreeMap::new();
    paths.retain(|path, _| {
        let Some(head) = owner
            .get(path)
            .filter(|part| complete.contains(*part))
            .and_then(|part| read.read_head(part))
        else {
            return true;
        };
        since
            .entry(head.to_string())
            .or_insert_with(|| {
                git(repo, &["diff", "--no-renames", "--name-only", head, squash])
                    .ok()
                    .map(|diff| diff.lines().map(String::from).collect())
            })
            .as_ref()
            .is_none_or(|changed| changed.contains(path))
    });
}

/// Files a finished walk from `done` to `head`, unless the stored walk has moved since (an overlapping refresh filed it first,
/// or "Mark as caught up" cleared in between): then the result is dropped, so nothing is filed twice or brought back. Whether it was filed.
fn apply(fog: &mut FogState, done: &str, head: String, found: Found, source: &str) -> bool {
    if fog.processed.as_deref() != Some(done) {
        return false;
    }
    for (commit, pr, filed) in found {
        // A commit read again, once a Personal map came or went, stays filed as it was.
        let by_part = |e: &Entry| e.commit == commit;
        match filed {
            Filed::Parts(_) if fog.files.contains_key(&commit) => {}
            Filed::Files(_) if fog.parts.values().flatten().any(by_part) => {}
            Filed::Parts(changes) => {
                for (part, change) in changes {
                    let entries = fog.parts.entry(part).or_default();
                    if !entries.iter().any(|e| e.commit == commit) {
                        entries.push(Entry {
                            commit: commit.clone(),
                            strength: change.strength,
                            pr,
                            why: change.why,
                            lines: change.lines,
                        });
                    }
                }
            }
            Filed::Files(paths) if !paths.is_empty() => {
                fog.files
                    .entry(commit.clone())
                    .or_insert(FileEntry { pr, paths });
            }
            Filed::Files(_) => {}
        }
        // A chapter can finish before this walk files its landing. Honour its
        // read marks without crediting learning for the later walk.
        if let Some(pr) = pr
            && let Some(read) = fog.past_reads.get(&commit)
            && let Some(chapter) = read.chapters.values().next()
        {
            let brief = chapter.head.clone();
            clear_finished(fog, source, commit, pr, &brief);
        }
    }
    fog.reviews_started = true;
    fog.processed = Some(head);
    true
}

/// Drops from the file entries of `commits` every path a part of `parts` owns in `map`, the map on screen; an entry left with no path
/// goes.
fn drop_paths(
    fog: &mut FogState,
    map: Option<&system_map::Map>,
    parts: &BTreeSet<String>,
    commits: &HashSet<String>,
) {
    let Some(map) = map else { return };
    let owner = owners(map, fog.files.values().flat_map(|f| f.paths.keys()));
    fog.files.retain(|commit, file| {
        if commits.contains(commit) {
            file.paths
                .retain(|path, _| !owner.get(path).is_some_and(|part| parts.contains(part)));
        }
        !file.paths.is_empty()
    });
}

/// Clears the entries of `commits` from `parts`, and no others, so a change that landed since they were listed keeps its mist: their per-part entries, and the paths they own now in those commits' file entries. The parts are of the map `which`, or of the one on screen.
pub fn clear_commits(
    file: &Path,
    project: &str,
    which: Option<Which>,
    commits: &HashSet<String>,
    parts: &BTreeSet<String>,
) -> Result<UserState, String> {
    let map = measured_map(project, which);
    update_user(file, project, |u| {
        clear_in(&mut u.fog, map.as_ref(), commits, parts);
    })
}

fn clear_in(
    fog: &mut FogState,
    map: Option<&system_map::Map>,
    commits: &HashSet<String>,
    parts: &BTreeSet<String>,
) {
    for part in parts {
        if let Some(entries) = fog.parts.get_mut(part) {
            entries.retain(|e| !commits.contains(&e.commit));
            if entries.is_empty() {
                fog.parts.remove(part);
            }
        }
    }
    drop_paths(fog, map, parts, commits);
}

/// The same chapter marks drive the panel and clearing. A past story has no
/// pre-merge chapters, even if another PR had its number.
pub(crate) fn merged_chapters(
    fog: &FogState,
    pr: u64,
    commit: &str,
    head: &str,
) -> BTreeSet<usize> {
    fog.past_reads
        .get(commit)
        .into_iter()
        .chain(fog.reads.get(&pr).filter(|_| head != commit))
        .flat_map(|read| read.chapters_at(head))
        .collect()
}

/// The caller has read the landing's subject even for entries filed without a PR.
/// Match by that exact commit, since a number can recur in one history.
pub(crate) fn unread_parts(user: &UserState, source: &str, commit: &str) -> BTreeSet<String> {
    unread(user, source)
        .into_iter()
        .filter(|(_, u)| u.commits.iter().any(|c| c.commit == commit))
        .map(|(part, _)| part)
        .collect()
}

pub(crate) fn mark_past(
    user: &mut UserState,
    source: &str,
    commit: String,
    chapter: usize,
    brief: &studio_understanding::pr_brief::StoredBrief,
    lit: Vec<Vec<String>>,
    at: u64,
) {
    let unread = unread_parts(user, source, &commit);
    for part in lit.get(chapter).into_iter().flatten() {
        if unread.contains(part) {
            crate::staleness::touch(user, part, crate::staleness::Activity::Chapter, at);
        }
    }
    let read = user.fog.past_reads.entry(commit.clone()).or_default();
    read.mark(chapter, &brief.head, lit, at);
    clear_finished(&mut user.fog, source, commit, brief.pr, &brief.head);
}

fn clear_finished(fog: &mut FogState, source: &str, commit: String, pr: u64, head: &str) {
    let chapters = merged_chapters(fog, pr, &commit, head);
    let done = fog.past_reads[&commit].complete_when(|i| chapters.contains(&i));
    let map = system_map::parse_lenient(source).ok();
    clear_in(fog, map.as_ref(), &[commit].into(), &done);
}

/// Chapter `chapter` of PR `pr`'s brief, written for `head`, was read to its end; `lit` is the parts each chapter of that brief
/// lights. Returns the parts whose every chapter is now read. A brief that lights its parts differently starts the count over.
pub fn mark_read(
    file: &Path,
    project: &str,
    pr: u64,
    chapter: usize,
    head: &str,
    lit: Vec<Vec<String>>,
    at: u64,
) -> Result<BTreeSet<String>, String> {
    let user = update_user(file, project, |u| {
        // Staleness keeps the time even when a rewrite clears the chapter reads.
        for part in lit.get(chapter).into_iter().flatten() {
            crate::staleness::touch(u, part, crate::staleness::Activity::Chapter, at);
        }
        u.fog
            .reads
            .entry(pr)
            .or_default()
            .mark(chapter, head, lit, at);
    })?;
    Ok(user.fog.reads[&pr].complete_parts())
}

/// The read of PR `pr`'s brief at `from` carries over to `to` (spec #477, part B: a pure rebase, or a push that fogs nothing): every
/// chapter read at `from` is read at `to`, at the time it was read. The parts the chapters light stay as they are; `mark_read` is not
/// used, since a brief lit differently clears every chapter.
pub fn carry_read(file: &Path, project: &str, pr: u64, from: &str, to: &str) -> Result<(), String> {
    update_user(file, project, |u| {
        if let Some(read) = u.fog.reads.get_mut(&pr) {
            for chapter in read.chapters.values_mut().filter(|c| c.head == from) {
                chapter.head = to.to_string();
            }
        }
    })
    .map(|_| ())
}

/// Whether every chapter of PR `pr`'s brief is read.
pub fn fully_read(user: &UserState, pr: u64) -> bool {
    user.fog.reads.get(&pr).is_some_and(PrRead::fully_read)
}

/// Whether every chapter of PR `pr`'s brief is read at `head`.
pub fn fully_read_at(user: &UserState, pr: u64, head: &str) -> bool {
    user.fog
        .reads
        .get(&pr)
        .is_some_and(|read| read.fully_read_at(head))
}

/// The chapters of PR `pr`'s brief read to their end at `head`, in order: a read of another head does not count for the brief of this one.
pub fn chapters_read_at(user: &UserState, pr: u64, head: &str) -> Vec<usize> {
    user.fog
        .reads
        .get(&pr)
        .into_iter()
        .flat_map(|read| read.chapters_at(head))
        .collect()
}

#[cfg(test)]
mod tests;

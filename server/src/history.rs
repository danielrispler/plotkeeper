//! A part's first-parent history on the ref fog walks. Keep only commits and paths:
//! a Personal map edit can change placement even when the branch hasn't moved.
//! One scrub reads the same change against the same maps as the strip.

use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, LazyLock, Mutex},
};
use studio_workbench::{kept::Kept, run};

use crate::map::{GIT_READ_LIMIT, git};

/// The two inputs that can independently change a strip, even with origin still.
#[derive(Debug, PartialEq, Serialize)]
pub struct Version {
    pub head: String,
    pub map_hash: String,
}

impl Version {
    pub(crate) fn of(refs: &crate::map::Refs, source: &str) -> Option<Self> {
        Some(Self {
            head: refs.walked.clone()?,
            map_hash: crate::map_review::hash(source),
        })
    }
}

/// One commit of a part's history. `fogged` marks a commit Daniel has not caught up on (fog), so the strip shows it apart.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub commit: String,
    pub short: String,
    pub label: String,
    pub fogged: bool,
    pub pr: Option<u64>,
    pub placement: Placement,
}

/// The map as of a commit: its text as the window parses it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct At {
    pub pr: Option<u64>,
    pub commit: String,
    pub short: String,
    pub label: String,
    pub source: String,
    pub placement: Placement,
    pub parts: Vec<String>,
    pub removed: usize,
    pub unowned: usize,
}

/// One file of a commit with its diff.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct File {
    pub path: String,
    pub diff: String,
}

/// A commit's files and diffs, and where it is on GitHub when `origin` is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Commit {
    pub commit: String,
    pub short: String,
    pub label: String,
    pub url: Option<String>,
    pub files: Vec<File>,
}

/// A Git subject and body (`%s%n%b`) as the strip shows them.
fn label(message: &str) -> (String, Option<u64>) {
    let (subject, body) = message.split_once('\n').unwrap_or((message, ""));
    match studio_workbench::landed_pr(subject, body) {
        Some((number, title)) => (format!("#{number} {title}"), Some(number)),
        None => (subject.trim().to_string(), None),
    }
}

/// Read a specific landed commit directly. A number from another PR must never
/// be used to join this commit to a brief or its decisions.
pub(crate) fn landed(repo: &Path, number: u64, commit: &str) -> Result<(String, u64), String> {
    let landing = landing(repo, commit)?;
    if landing.number != number {
        return Err(format!("{commit} did not land #{number}"));
    }
    Ok((landing.title, landing.at))
}

pub(crate) struct Landing {
    pub number: u64,
    title: String,
    at: u64,
    pub date: String,
    pub subject: String,
    pub body: String,
}

pub(crate) fn landing(repo: &Path, commit: &str) -> Result<Landing, String> {
    if !matches!(commit.len(), 40 | 64) || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("expected a full landed commit id".into());
    }
    let message = git(
        repo,
        &["show", "-s", "--format=%ct%n%cI%n%s%n%b", commit, "--"],
    )?;
    let mut lines = message.splitn(4, '\n');
    let at = lines
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or("missing commit time")?;
    let date = lines.next().ok_or("missing commit date")?;
    let subject = lines.next().unwrap_or_default();
    let body = lines.next().unwrap_or_default();
    let (number, title) = studio_workbench::landed_pr(subject, body)
        .ok_or_else(|| format!("{commit} did not land a PR"))?;
    Ok(Landing {
        number,
        title: title.into(),
        at,
        date: date.into(),
        subject: subject.into(),
        body: body.into(),
    })
}

/// Only a number-keyed record needs this check. Look for a later use of
/// the number, never for the requested commit itself.
pub(crate) fn newest(repo: &Path, number: u64, commit: &str) -> bool {
    let Ok(Some(tip)) = crate::map::walked_tip(repo) else {
        return false;
    };
    git(
        repo,
        &[
            "log",
            "--first-parent",
            "--format=%s",
            &format!("{commit}..{tip}"),
            "--",
        ],
    )
    .is_ok_and(|later| {
        !later
            .lines()
            .any(|s| crate::stop_rules::merge_number(s) == Some(number))
    })
}

/// `https://github.com/<owner>/<repo>/commit/<sha>` for a GitHub remote url, in either of its spellings.
pub fn github_commit_url(remote: &str, commit: &str) -> Option<String> {
    github_repo(remote).map(|path| format!("https://github.com/{path}/commit/{commit}"))
}

/// `<owner>/<repo>` of a GitHub remote url, in any of its spellings; none for a remote elsewhere.
pub(crate) fn github_repo(remote: &str) -> Option<&str> {
    let path = remote
        .strip_prefix("git@github.com:")
        .or_else(|| remote.strip_prefix("https://github.com/"))
        .or_else(|| remote.strip_prefix("ssh://git@github.com/"))?;
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    (path.split('/').filter(|part| !part.is_empty()).count() == 2).then_some(path)
}

/// The empty tree, which the first commit of a repository is diffed against.
const NOTHING: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

pub(crate) fn parent_of(repo: &Path, commit: &str) -> String {
    let parent = format!("{commit}^");
    git(repo, &["rev-parse", "--verify", "-q", &parent]).unwrap_or_else(|_| NOTHING.to_string())
}

/// The text of the map at `commit`; none when it has none, or git did not give it. A commit never changes, but for `git replace`, so the
/// texts asked for last are kept: many readers of one opening ask for the default branch's.
pub(crate) fn map_text(repo: &Path, commit: &str) -> Option<String> {
    static TEXTS: Kept<(PathBuf, String), (), String> = Kept::new(8);
    let whole = commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit());
    let map = format!("{commit}:{}", system_map::MAP_FILE);
    TEXTS
        .get(
            &(repo.to_path_buf(), commit.to_string()),
            || whole.then_some(()),
            || git(repo, &["show", &map]),
        )
        .ok()
}

/// How many map versions one git reads: a walk that stops early has read few it did not need.
const VERSIONS: usize = 64;

/// Each of `commits` with the text of its map, trimmed at the end as [`git`] does, [`VERSIONS`] read by one git once the walk comes
/// to them. None where that git gave no text, for the caller to ask about that commit alone.
pub(crate) fn map_versions<'a>(
    repo: &Path,
    commits: &[&'a str],
) -> impl Iterator<Item = (&'a str, Option<String>)> {
    commits.chunks(VERSIONS).flat_map(move |commits| {
        let maps: Vec<_> = commits
            .iter()
            .map(|commit| format!("{commit}:{}", system_map::MAP_FILE))
            .collect();
        let texts = run::texts(repo, &maps, GIT_READ_LIMIT);
        let trimmed = |text: Option<String>| text.map(|text| text.trim_end().to_string());
        commits.iter().copied().zip(texts.into_iter().map(trimmed))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    Own,
    Today,
}

struct Change {
    commit: String,
    parent: Option<String>,
    time: u64,
    label: String,
    number: Option<u64>,
    paths: Vec<String>,
}

/// Git terminates both messages and paths with NUL. A second NUL starts a
/// commit, even after an empty commit. Only the first path has a leading LF.
fn batch(repo: &Path, head: &str, limit: usize) -> Result<Vec<Change>, String> {
    let log = git(
        repo,
        &[
            "log",
            "--first-parent",
            "--root",
            "--no-renames",
            "--name-only",
            "-z",
            "--format=%x00%ct %H %P%x1f%s%n%b",
            &format!("-{limit}"),
            head,
            "--",
        ],
    )?;
    if log.is_empty() {
        return Ok(Vec::new());
    }
    log.trim_start_matches('\0')
        .split("\0\0")
        .map(|record| {
            let (header, paths) = record.split_once('\0').unwrap_or((record, ""));
            let (ids, message) = header.split_once('\x1f').ok_or("missing commit message")?;
            let mut ids = ids.split_whitespace();
            let (label, number) = label(message);
            Ok(Change {
                time: ids
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("missing commit time")?,
                commit: ids.next().ok_or("missing commit")?.into(),
                parent: ids.next().map(String::from),
                label,
                number,
                paths: paths
                    .strip_prefix('\n')
                    .unwrap_or(paths)
                    .split_terminator('\0')
                    .map(String::from)
                    .collect(),
            })
        })
        .collect()
}

struct Snapshot {
    source: String,
    map: system_map::Map,
}

impl Snapshot {
    fn read(repo: &Path, commit: &str) -> Option<Self> {
        let source = system_map::convert(&map_text(repo, commit)?).ok()?;
        let map = system_map::parse_lenient(&source).ok()?;
        Some(Self { source, map })
    }
}

struct Effect {
    parts: BTreeSet<String>,
    removed: BTreeSet<String>,
    unowned: usize,
}

impl Change {
    fn parent_map(&self, repo: &Path) -> Option<Snapshot> {
        Snapshot::read(repo, self.parent.as_deref()?)
    }

    fn changes_map(&self) -> bool {
        self.paths.iter().any(|p| p == system_map::MAP_FILE)
    }

    /// With no readable map of its own, a commit is placed on today alone.
    /// Compare ownership only at a change of map, including its birth.
    fn effect(
        &self,
        shown: &system_map::Map,
        previous: Option<&system_map::Map>,
        placement: Placement,
    ) -> Effect {
        let found = system_map::touched_for_map(shown, &self.paths);
        let mut parts: BTreeSet<_> = found.parts.into_iter().map(|p| p.id).collect();
        let mut removed = BTreeSet::new();
        if placement == Placement::Own && self.changes_map() {
            let now: BTreeSet<_> = shown
                .part_dependents()
                .map(|(id, _)| id.to_string())
                .collect();
            let before: BTreeSet<_> = previous
                .into_iter()
                .flat_map(system_map::Map::part_dependents)
                .map(|(id, _)| id.to_string())
                .collect();
            parts.extend(now.difference(&before).cloned());
            removed.extend(before.difference(&now).cloned());
            if let Some(old) = previous {
                parts.extend(
                    system_map::touched_for_map(old, &self.paths)
                        .parts
                        .into_iter()
                        .map(|p| p.id)
                        .filter(|id| now.contains(id)),
                );
            }
        }
        Effect {
            parts,
            removed,
            unowned: found.unowned.len(),
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Page {
    pub history: Option<Version>,
    pub entries: Vec<Entry>,
    pub cursor: Option<usize>,
    pub stop: Stop,
    pub reached: Option<u64>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stop {
    Rows,
    Limit,
    #[default]
    Start,
}

const BATCH: usize = 250;
const MAX_COMMITS: usize = 2000;
const ROWS: usize = 20;

#[derive(Default)]
struct Log {
    changes: Vec<Change>,
    // On a fast forward the gap can span several batches. Join the old
    // prefix only at its exact first-parent boundary, never via a side merge.
    previous: Vec<Change>,
}

fn project_log(repo: &Path) -> Arc<Mutex<Log>> {
    static LOGS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<Log>>>>> = LazyLock::new(Mutex::default);
    LOGS.lock()
        .unwrap()
        .entry(repo.to_owned())
        .or_default()
        .clone()
}

impl Log {
    fn start(&mut self, repo: &Path, head: &str) {
        if let Some(first) = self.changes.first()
            && first.commit != head
        {
            self.previous =
                if git(repo, &["merge-base", "--is-ancestor", &first.commit, head]).is_ok() {
                    std::mem::take(&mut self.changes)
                } else {
                    self.changes.clear();
                    Vec::new()
                };
        }
    }

    fn extend(&mut self, repo: &Path, head: &str) -> Result<(), String> {
        let next = self
            .changes
            .last()
            .and_then(|c| c.parent.as_deref())
            .unwrap_or(head);
        let range = self
            .previous
            .first()
            .map(|old| format!("{}..{next}", old.commit));
        let mut more = batch(repo, range.as_deref().unwrap_or(next), BATCH)?;
        if let Some(old) = self.previous.first() {
            if more.last().and_then(|c| c.parent.as_ref()) == Some(&old.commit) {
                more.append(&mut self.previous);
            } else if more.len() < BATCH {
                // The old head was merged as a side branch. Resume from the
                // first parent alone, without the range's exclusions.
                self.previous.clear();
                if more.is_empty() {
                    more = batch(repo, next, BATCH)?;
                }
            }
        }
        if more.is_empty() {
            return Err("could not read history".into());
        }
        self.changes.extend(more);
        Ok(())
    }
}

/// The cursor counts commits inspected, including commits on other parts.
pub fn part_history(
    repo: &Path,
    part: &str,
    cursor: Option<usize>,
    user: &crate::map::UserState,
) -> Result<Page, String> {
    let state = crate::map::read_map(repo);
    let Some(today) = state.source else {
        return Ok(Page::default());
    };
    let Some(version) = Version::of(&crate::map::Refs::read(repo), &today) else {
        return Ok(Page::default());
    };
    // read_map has already looked up the default tip, including when
    // system-map.json was absent there. Carry each version back to the
    // commit that changed the file, even across a batch boundary.
    let map = Rc::new(system_map::parse_lenient(&today)?);
    // A Personal map places every commit itself: the maps of the commits are the team's, of other parts.
    let read = |commit: &str| {
        if state.personal {
            return None;
        }
        if state.commit.as_deref() == Some(commit) {
            return (state.from == Some(crate::map::ReadFrom::DefaultBranch)).then(|| map.clone());
        }
        system_map::parse_lenient(&map_text(repo, commit)?)
            .ok()
            .map(Rc::new)
    };
    let fogged: HashSet<_> = crate::fog::placed(user, &today)
        .remove(part)
        .into_iter()
        .flatten()
        .map(|e| e.commit)
        .collect();
    let project = project_log(repo);
    let mut log = project.lock().unwrap();
    log.start(repo, &version.head);
    let start = cursor.unwrap_or_default();
    if start > 0
        && log
            .changes
            .get(start - 1)
            .is_none_or(|c| c.parent.is_none())
    {
        return Err("history cursor expired".into());
    }
    let mut entries = Vec::new();
    let mut own = None;
    let mut index = start;
    loop {
        if index == log.changes.len() {
            log.extend(repo, &version.head)?;
        }
        let change = &log.changes[index];
        if index == start {
            own = read(&change.commit);
        }
        let parent = if change.changes_map() {
            change.parent.as_deref().and_then(read)
        } else {
            None
        };
        let (shown, placement) = match &own {
            Some(snapshot) => (snapshot, Placement::Own),
            None => (&map, Placement::Today),
        };
        let effect = change.effect(shown, parent.as_deref(), placement);
        if change.changes_map() {
            own = parent;
        }
        if effect.parts.contains(part) || effect.removed.contains(part) {
            entries.push(Entry {
                short: change.commit.chars().take(7).collect(),
                fogged: fogged.contains(&change.commit),
                commit: change.commit.clone(),
                label: change.label.clone(),
                placement,
                pr: change.number,
            });
        }
        index += 1;
        let stop = if change.parent.is_none() {
            Stop::Start
        } else if entries.len() == ROWS {
            Stop::Rows
        } else if index - start == MAX_COMMITS {
            Stop::Limit
        } else {
            continue;
        };
        let reached = Some(change.time);
        let cursor = change.parent.as_ref().map(|_| index);
        drop(log);
        return Ok(Page {
            history: Some(version),
            entries,
            cursor,
            stop,
            reached,
        });
    }
}

/// When each part id of `wanted` first appeared in `system-map.json` on `repo`'s default branch, up to its commit `tip`: the committer time (unix seconds) of
/// the first first-parent commit whose map lists it. Only `parts[].id` is read, so a map of any version counts, and a commit whose map
/// does not parse is passed over. An id never seen is left out; none when git's history cannot be read.
pub fn part_births(repo: &Path, tip: &str, wanted: &[String]) -> Option<BTreeMap<String, u64>> {
    let mut born = BTreeMap::new();
    let log = git(
        repo,
        &[
            "log",
            "--first-parent",
            "--reverse",
            "--format=%H %ct",
            tip,
            "--",
            system_map::MAP_FILE,
        ],
    )
    .ok()?;
    let (commits, times): (Vec<_>, Vec<_>) =
        log.lines().filter_map(|line| line.split_once(' ')).unzip();
    let mut versions = map_versions(repo, &commits);
    for at in times {
        if wanted.iter().all(|id| born.contains_key(id)) {
            break;
        }
        let Some((commit, text)) = versions.next() else {
            break;
        };
        let (Ok(at), Some(text)) = (at.parse::<u64>(), text.or_else(|| map_text(repo, commit)))
        else {
            continue;
        };
        let Ok(map) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        for id in map["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["id"].as_str())
        {
            if wanted.iter().any(|w| w == id) {
                born.entry(id.to_string()).or_insert(at);
            }
        }
    }
    Some(born)
}

fn subject_of(repo: &Path, commit: &str) -> Result<(String, String), String> {
    let full = git(
        repo,
        &["rev-parse", "--verify", &format!("{commit}^{{commit}}")],
    )?;
    let subject = git(repo, &["show", "-s", "--format=%s%n%b", &full])?;
    Ok((full, label(&subject).0))
}

/// The map and marks for one scrub.
pub fn at(repo: &Path, commit: &str) -> Result<At, String> {
    let full = git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{commit}^{{commit}}"),
        ],
    )?;
    let change = batch(repo, &full, 1)?.pop().ok_or("missing commit")?;
    // As in `part_history`, a commit's own map says nothing of a Personal map's parts.
    let own = (!crate::personal_map::on_screen(repo)).then(|| Snapshot::read(repo, &full));
    let (shown, placement) = if let Some(own) = own.flatten() {
        (own, Placement::Own)
    } else {
        let source = crate::map::read_map(repo).source.ok_or("no readable map")?;
        let map = system_map::parse_lenient(&source)?;
        (Snapshot { source, map }, Placement::Today)
    };
    let parent = if placement == Placement::Own && change.changes_map() {
        change.parent_map(repo)
    } else {
        None
    };
    let effect = change.effect(&shown.map, parent.as_ref().map(|s| &s.map), placement);
    Ok(At {
        pr: change.number,
        short: full.chars().take(7).collect(),
        commit: full,
        label: change.label,
        source: shown.source,
        placement,
        parts: effect.parts.into_iter().collect(),
        removed: effect.removed.len(),
        unowned: effect.unowned,
    })
}

/// The most lines of one file's diff the drawer holds.
const DIFF_LINES: usize = 400;
/// The most files of a commit the drawer lists.
const FILES: usize = 80;

/// The files that differ between `from` and `to`, each with its diff cut to what the drawer holds. `keep` picks among all their paths
/// before the cap of [`FILES`], so a file it keeps is never cut for sorting late.
fn files_between(
    repo: &Path,
    from: &str,
    to: &str,
    keep: impl FnOnce(Vec<String>) -> Vec<String>,
) -> Result<Vec<File>, String> {
    let names = git(repo, &["diff", "--no-renames", "--name-only", from, to])?;
    Ok(keep(names.lines().map(String::from).collect())
        .iter()
        .take(FILES)
        .map(|path| {
            // `app/[id].ts` names one file, and is no pattern.
            let args = [
                "--literal-pathspecs",
                "diff",
                "--no-renames",
                from,
                to,
                "--",
                path,
            ];
            let diff = git(repo, &args).unwrap_or_default();
            let lines: Vec<&str> = diff.lines().collect();
            let diff = if lines.len() > DIFF_LINES {
                format!(
                    "{}\n… {} more lines",
                    lines[..DIFF_LINES].join("\n"),
                    lines.len() - DIFF_LINES
                )
            } else {
                diff
            };
            File {
                path: path.to_string(),
                diff,
            }
        })
        .collect())
}

/// The files `commit` changed against its first parent, each with its diff.
pub fn commit_files(repo: &Path, commit: &str) -> Result<Commit, String> {
    let (full, label) = subject_of(repo, commit)?;
    let parent = parent_of(repo, &full);
    let files = files_between(repo, &parent, &full, |all| all)?;
    let url = git(repo, &["remote", "get-url", "origin"])
        .ok()
        .and_then(|remote| github_commit_url(&remote, &full));
    Ok(Commit {
        short: full.chars().take(7).collect(),
        commit: full,
        label,
        url,
        files,
    })
}

/// What a PR changed: its files against where its head left the default branch, each with its diff, as the brief's writer read them
/// (`git diff base head` from the merge base), or against `since` when given (a "Since you read" story's head, #497). `label` names
/// the PR in the drawer; `keep` picks the files to show, before the cap.
pub fn pr_files(
    repo: &Path,
    head: &str,
    since: Option<&str>,
    label: &str,
    keep: impl FnOnce(Vec<String>) -> Vec<String>,
) -> Result<Commit, String> {
    let full = git(
        repo,
        &["rev-parse", "--verify", &format!("{head}^{{commit}}")],
    )?;
    let base = match since {
        Some(NOTHING) => NOTHING.to_string(),
        Some(since) => git(
            repo,
            &["rev-parse", "--verify", &format!("{since}^{{commit}}")],
        )?,
        None => crate::map::branch_base(repo, &full)?,
    };
    Ok(Commit {
        short: full.chars().take(7).collect(),
        files: files_between(repo, &base, &full, keep)?,
        commit: full,
        label: label.to_string(),
        url: None,
    })
}

#[cfg(test)]
mod tests;

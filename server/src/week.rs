//! This week's activity placed on the supplied map.

use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use studio_core::KeptTurnFiles;
use studio_workbench::run;

use crate::map::{GIT_READ_LIMIT, git, walked_ref};
use crate::stop_rules::merge_number;

#[derive(Debug, Default, Serialize)]
pub struct Week {
    pub parts: BTreeMap<String, PartActivity>,
    pub areas_changed: usize,
    pub commits_co_written: usize,
    pub session_parts_changed: usize,
    pub start: Option<StartingPart>,
}

#[derive(Debug, Default, Serialize)]
pub struct PartActivity {
    pub lines: u64,
    pub commits: Vec<Commit>,
    pub dependents: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Commit {
    pub sha: String,
    pub url: Option<String>,
    pub subject: String,
    /// The committer date in Unix seconds.
    pub at: u64,
    pub lines: u64,
    pub pr: Option<u64>,
    /// A verified agent trailer gives `Some(true)`. Otherwise co-authorship is unknown.
    pub co_wrote: Option<bool>,
    pub files: Vec<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct StartingPart {
    pub part: String,
    pub lines: u64,
    pub dependents: usize,
}

/// How many commits' changed lines one git reads: their ids fit a command line on Windows, SHA-256 ones too.
const COMMITS: usize = 400;

const WEEK_SECONDS: u64 = 7 * 24 * 60 * 60;

// Claude Code: plotkeeper commit 968f60c4b2c7eea93e31bcb0a8a3a56f44504874.
const AGENT_EMAILS: &[&str] = &["noreply@anthropic.com"];

type Changes = Vec<(Commit, FileLines)>;

struct History {
    head: String,
    read_at: u64,
    expires: u64,
    changes: Arc<Changes>,
}

type ProjectHistory = Arc<Mutex<Option<History>>>;

/// Cache the expensive first-parent walk and per-commit stats independently of
/// placement. Scan edits and new draft text can reuse them. Concurrent reads
/// wait only for their own project, never holding the studio lock.
pub(crate) struct Cache {
    kept: PathBuf,
    projects: Mutex<BTreeMap<PathBuf, ProjectHistory>>,
}

impl Cache {
    pub(crate) fn new(log: &Path) -> Self {
        Self {
            kept: crate::read_loop::kept_file(log),
            projects: Mutex::default(),
        }
    }

    pub(crate) fn map_week(&self, project: String, map: String) -> Result<Week, String> {
        let turns = crate::read_loop::read_kept(&self.kept);
        self.activity(
            Path::new(&project),
            &map,
            &turns,
            studio_workbench::clock::now_ms(),
        )
    }

    fn changes(&self, repo: &Path, now: u64) -> Result<Arc<Changes>, String> {
        // The ref fog walks (#1377), so a local commit counts before its push.
        let Some(reference) = walked_ref(repo) else {
            return Ok(Arc::default());
        };
        let project = self
            .projects
            .lock()
            .unwrap()
            .entry(repo.to_owned())
            .or_default()
            .clone();
        let mut cached = project.lock().unwrap();
        let head = git(repo, &["rev-parse", "--verify", &reference])?;
        if let Some(history) = &*cached
            && history.head == head
            && (history.read_at..history.expires).contains(&now)
        {
            return Ok(history.changes.clone());
        }
        let history = git_week(repo, head, now)?;
        let changes = history.changes.clone();
        *cached = Some(history);
        drop(cached);
        Ok(changes)
    }

    /// Reads the default ref's week and places it on the supplied skeleton, draft or live map.
    /// `turns` are recorded turn files. `now_ms` is Unix time in milliseconds.
    fn activity(
        &self,
        repo: &Path,
        map_text: &str,
        turns: &[KeptTurnFiles],
        now_ms: u64,
    ) -> Result<Week, String> {
        let map = system_map::parse_lenient(map_text)?;
        let project = studio_workbench::main_checkout(repo)?;
        let project = studio_core::paths::read(&project, false);
        let repo = Path::new(project.as_ref());
        let mut week = Week {
            parts: map
                .part_dependents()
                .map(|(id, dependents)| {
                    (
                        id.to_owned(),
                        PartActivity {
                            dependents,
                            ..PartActivity::default()
                        },
                    )
                })
                .collect(),
            session_parts_changed: session_parts(&map, &project, turns, now_ms),
            ..Week::default()
        };
        let changes = self.changes(repo, now_ms / 1000)?;
        let origin = git(repo, &["remote", "get-url", "origin"]).ok();
        let owners = counted_owners(repo, &map, changes.iter().map(|(_, files)| files))?;
        for (entry, files) in changes.iter() {
            let mut by_part: BTreeMap<_, (u64, Vec<String>)> = BTreeMap::new();
            for (path, lines) in files {
                if let Some(part) = owners.get(path) {
                    let (total, paths) = by_part.entry(part).or_default();
                    *total += lines;
                    paths.push(path.clone());
                }
            }
            if !by_part.is_empty() && entry.co_wrote == Some(true) {
                week.commits_co_written += 1;
            }
            for (id, (lines, files)) in by_part {
                let part = week.parts.get_mut(id).expect("placement found a map part");
                part.lines += lines;
                part.commits.push(Commit {
                    lines,
                    files,
                    url: origin
                        .as_ref()
                        .and_then(|url| crate::history::github_commit_url(url, &entry.sha)),
                    ..entry.clone()
                });
            }
        }
        week.areas_changed = week.parts.values().filter(|part| part.lines > 0).count();
        // A part with no change and no dependents is no place to start.
        week.start = week
            .parts
            .iter()
            .filter(|(_, part)| part.lines > 0 || part.dependents > 0)
            .max_by_key(|(id, part)| (part.lines, part.dependents, std::cmp::Reverse(*id)))
            .map(|(id, part)| StartingPart {
                part: id.clone(),
                lines: part.lines,
                dependents: part.dependents,
            });
        Ok(week)
    }
}

fn session_parts(
    map: &system_map::Map,
    project: &str,
    turns: &[KeptTurnFiles],
    now_ms: u64,
) -> usize {
    let paths = turns
        .iter()
        .filter(|turn| turn.at <= now_ms && turn.recent(now_ms))
        .flat_map(|turn| &turn.files.files)
        .filter(|file| {
            let root = studio_core::paths::read(&file.root, false);
            studio_core::paths::same(project, studio_core::project_of(&root))
        })
        .map(|file| file.path.clone())
        .collect::<Vec<_>>();
    system_map::touched_for_map(map, &paths).parts.len()
}

/// Each path a commit changed, with its changed lines.
pub(crate) type FileLines = BTreeMap<String, u64>;

/// The part of `map` that owns each path of `changes`, without the paths `.gitattributes` leaves out of This week.
pub(crate) fn counted_owners<'a>(
    repo: &Path,
    map: &system_map::Map,
    changes: impl Iterator<Item = &'a FileLines>,
) -> Result<BTreeMap<String, String>, String> {
    let paths = changes
        .flat_map(|files| files.keys().cloned())
        .collect::<Vec<_>>();
    let mut owners: BTreeMap<_, _> = system_map::touched_for_map(map, &paths)
        .parts
        .into_iter()
        .flat_map(|part| part.files.into_iter().map(move |p| (p, part.id.clone())))
        .collect();
    let excluded = excluded_by_attributes(repo, owners.keys().map(String::as_str))?;
    owners.retain(|path, _| !excluded.contains(path));
    Ok(owners)
}

fn git_week(repo: &Path, head: String, now: u64) -> Result<History, String> {
    let mut expires = u64::MAX;
    // Cut by committer time in Rust, including when dates are out of order.
    // Git reads a small numeric --since (such as 0) as a relative date.
    let log = git(
        repo,
        &[
            "log",
            "-z",
            "--first-parent",
            "--format=%H%x00%ct%x00%s%x00%(trailers:key=Co-Authored-By,valueonly,separator=%x1f)",
            &head,
            "--",
        ],
    )?;
    let since = now.saturating_sub(WEEK_SECONDS);
    let mut commits = Vec::new();
    let fields: Vec<_> = log.split_terminator('\0').collect();
    for &[sha, at, subject, trailers] in fields.as_chunks::<4>().0 {
        let Ok(at) = at.parse::<u64>() else { continue };
        if at > now {
            expires = expires.min(at);
            continue;
        }
        if at < since {
            continue;
        }
        commits.push((sha, at, subject, trailers));
    }
    let shas: Vec<_> = commits.iter().map(|(sha, ..)| *sha).collect();
    let mut changed = BTreeMap::new();
    for shas in shas.chunks(COMMITS) {
        changed.extend(changed_lines_of(repo, shas)?);
    }
    let mut week = Vec::new();
    for (sha, at, subject, trailers) in commits {
        let files = changed.remove(sha).unwrap_or_default();
        if files.is_empty() {
            continue;
        }
        expires = expires.min(at + WEEK_SECONDS + 1);
        let co_wrote = trailers
            .split('\x1f')
            .any(|value| {
                value
                    .trim()
                    .strip_suffix('>')
                    .and_then(|value| value.rsplit_once('<'))
                    .is_some_and(|(_, email)| {
                        AGENT_EMAILS
                            .iter()
                            .any(|known| known.eq_ignore_ascii_case(email))
                    })
            })
            .then_some(true);
        week.push((
            Commit {
                sha: sha.to_owned(),
                url: None,
                subject: subject.to_owned(),
                at,
                pr: merge_number(subject),
                co_wrote,
                lines: 0,
                files: Vec::new(),
            },
            files,
        ));
    }
    Ok(History {
        head,
        read_at: now,
        expires,
        changes: Arc::new(week),
    })
}

/// Each path `sha` changed with its changed lines as This week counts them: whitespace ignored, and lockfiles, vendored folders and
/// paths `.gitattributes` marks generated, vendored or `-diff` left out (they count 0). Fog's file entries count with it (#1372).
pub(crate) fn counted_lines(repo: &Path, sha: &str) -> Result<FileLines, String> {
    let mut lines = changed_lines(repo, sha)?;
    let excluded = excluded_by_attributes(repo, lines.keys().map(String::as_str))?;
    lines.retain(|path, _| !excluded.contains(path));
    Ok(lines)
}

fn changed_lines(repo: &Path, sha: &str) -> Result<FileLines, String> {
    Ok(changed_lines_of(repo, &[sha])?
        .remove(sha)
        .unwrap_or_default())
}

/// [`changed_lines`] of each of `shas`, at least one, in one read of Git.
pub(crate) fn changed_lines_of(
    repo: &Path,
    shas: &[&str],
) -> Result<BTreeMap<String, FileLines>, String> {
    // Each change is measured against its first parent, or the empty tree for the root.
    let mut args = vec![
        "show",
        "--format=%x00%x00%H",
        "--root",
        "--diff-merges=first-parent",
        "--numstat",
        "-z",
        "-w",
        "-M",
        "--no-ext-diff",
        "--no-textconv",
    ];
    args.extend(shas);
    args.push("--");
    // No path is empty, so two NULs in a row only ever start a commit. A line break stands before its files, even with all of them
    // left out by `-w`.
    Ok(git(repo, &args)?
        .split("\0\0")
        .filter_map(|commit| {
            let commit = commit.trim_matches('\0');
            let (sha, stat) = commit.split_once('\0').unwrap_or((commit, ""));
            let files = file_lines(stat.trim_start_matches('\n'));
            (!sha.is_empty()).then(|| (sha.to_owned(), files))
        })
        .collect())
}

fn file_lines(stat: &str) -> FileLines {
    studio_understanding::parse_numstat(stat)
        .into_iter()
        .filter_map(|file| {
            let lines = file.added? + file.removed?;
            let (folders, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
            (lines > 0 && !lockfile(name) && !folders.split('/').any(system_map::is_vendor_folder))
                .then_some((file.path, lines))
        })
        .collect()
}

fn lockfile(name: &str) -> bool {
    matches!(
        name,
        "Cargo.lock"
            | "package-lock.json"
            | "npm-shrinkwrap.json"
            | "yarn.lock"
            | "pnpm-lock.yaml"
            | "bun.lock"
            | "bun.lockb"
            | "deno.lock"
            | "Gemfile.lock"
            | "composer.lock"
            | "Pipfile.lock"
            | "poetry.lock"
            | "uv.lock"
            | "pdm.lock"
            | "pixi.lock"
            | "go.sum"
            | "go.work.sum"
            | "flake.lock"
            | "pubspec.lock"
            | "mix.lock"
            | "packages.lock.json"
            | "Package.resolved"
            | "Podfile.lock"
            | "gradle.lockfile"
            | "renv.lock"
            | ".terraform.lock.hcl"
    )
}

fn excluded_by_attributes<'a>(
    repo: &Path,
    paths: impl Iterator<Item = &'a str>,
) -> Result<BTreeSet<String>, String> {
    let mut input = Vec::new();
    for path in paths {
        input.extend_from_slice(path.as_bytes());
        input.push(0);
    }
    if input.is_empty() {
        return Ok(BTreeSet::new());
    }
    let output = run::run_until_with_input(
        run::git(repo).args([
            "check-attr",
            "-z",
            "--stdin",
            "linguist-generated",
            "linguist-vendored",
            "diff",
        ]),
        &input,
        GIT_READ_LIMIT,
    )
    .map_err(|e| e.to_string())?;
    let output = String::from_utf8_lossy(&output.stdout);
    let fields: Vec<_> = output.split_terminator('\0').collect();
    Ok(fields
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|fields| match fields {
            [path, "diff", "unset"] => Some((*path).to_owned()),
            [path, "linguist-generated" | "linguist-vendored", value]
                if !matches!(*value, "unspecified" | "unset" | "false") =>
            {
                Some((*path).to_owned())
            }
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};
    use studio_core::{TurnFile, TurnFiles};
    use studio_test_support::{git, repo};

    const DAY: u64 = 86_400;
    const OLD: u64 = 1;
    const CUT: u64 = OLD + 1;

    fn commit(repo: &Path, at: u64, message: &str, files: &[(&str, &str)]) -> String {
        for (path, text) in files {
            let path = repo.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        git(repo, &["add", "-A"]);
        // An author date outside the window also checks that activity uses the committer's date.
        let output = Command::new("git")
            .args([
                "-c",
                "user.name=Studio",
                "-c",
                "user.email=studio@example.com",
                "-c",
                "maintenance.auto=false",
                "-c",
                "gc.auto=0",
                "commit",
                "-q",
                "--date",
                "980000000 +0000",
                "-m",
                message,
            ])
            .env("GIT_COMMITTER_DATE", format!("@{at} +0000"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(repo)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        git(repo, &["rev-parse", "HEAD"])
    }

    fn turn(root: &str, at: u64, paths: &[&str]) -> KeptTurnFiles {
        KeptTurnFiles {
            session_id: "session".into(),
            turn: 0,
            at: at * 1000,
            trees: BTreeMap::new(),
            files: TurnFiles {
                files: paths
                    .iter()
                    .map(|path| TurnFile {
                        root: root.into(),
                        path: (*path).into(),
                        from: None,
                        added: Some(1),
                        removed: Some(0),
                        agent: None,
                    })
                    .collect(),
                merged: 0,
            },
        }
    }

    struct Commits {
        old: String,
        squash: String,
        merge: String,
        plain: String,
    }

    fn history(repo: &Path) -> Commits {
        let old = commit(
            repo,
            OLD,
            "Before the cut",
            &[
                ("api/old.rs", "fn old() {}\n"),
                ("api/space.rs", "fn space() {}\n"),
                ("store/old.rs", "fn old() {}\n"),
                ("worker/old.rs", "fn old() {}\n"),
                ("moved.rs", "fn moved() {}\n"),
                (
                    ".gitattributes",
                    "api/generated.rs linguist-generated\napi/copied.rs linguist-vendored=true\napi/binary.rs -diff\napi/code.rs -linguist-generated\n",
                ),
            ],
        );
        let squash = commit(
            repo,
            CUT,
            "Build (#12) (#13)\n\ncO-aUtHoReD-bY: Claude <NOREPLY@ANTHROPIC.COM>\nCO-AUTHORED-BY: Claude <NOREPLY@ANTHROPIC.COM>",
            &[
                ("api/code.rs", "fn code() {}\n"),
                ("store/code.rs", "fn code() {}\n"),
            ],
        );
        git(repo, &["switch", "-c", "merge-topic"]);
        commit(
            repo,
            CUT + 1,
            "Change inside the merged branch",
            &[("api/next.rs", "fn next() {}\n")],
        );
        git(repo, &["switch", "main"]);
        git(repo, &["merge", "--no-ff", "--no-commit", "merge-topic"]);
        let merge = commit(
            repo,
            CUT + 1,
            "Merge pull request #14 from org/branch\n\nCo-Authored-By: Unknown <unknown@example.com>",
            &[],
        );
        let plain = commit(
            repo,
            CUT + 2,
            "Persist\n\nCo-Authored-By: Claude <noreply@anthropic.com>\n\nThat line is part of the body.",
            &[("store/next.rs", "fn next() {}\n")],
        );
        git(repo, &["mv", "moved.rs", "api/moved.rs"]);
        commit(
            repo,
            CUT + 3,
            "Excluded changes",
            &[
                ("api/space.rs", "fn   space() { }\n"),
                ("api/Cargo.lock", "lock\n"),
                ("api/generated.rs", "generated\n"),
                ("api/copied.rs", "vendored\n"),
                ("api/binary.rs", "exclude\n"),
                ("api/vendor/copy.rs", "copy\n"),
                ("api/ignored/file.rs", "ignore\n"),
            ],
        );
        git(repo, &["switch", "-c", "topic"]);
        commit(
            repo,
            CUT + 4,
            "Off the default branch",
            &[("worker/topic.rs", "fn topic() {}\n")],
        );

        Commits {
            old,
            squash,
            merge,
            plain,
        }
    }

    #[test]
    fn week_activity_places_default_branch_changes_and_recorded_turns() {
        let (dir, root) = repo();
        let repo = dir.path();
        let Commits {
            old,
            squash,
            merge,
            plain,
        } = history(repo);
        let mut skeleton = system_map::scan(repo).unwrap().map;
        skeleton["ignored"] = serde_json::json!(["api/ignored/"]);
        skeleton["links"] = serde_json::json!([
            {"id":"api-store","kind":"import","from":"api","to":"store"},
            {"id":"api-store-file","kind":"file","from":"api","to":"store"},
            {"id":"worker-store","kind":"import","from":"worker","to":"store"},
        ]);
        let map = skeleton.to_string();
        skeleton["links"] = serde_json::json!([]);
        let unlinked = skeleton.to_string();
        let turns = [
            turn(
                &root,
                CUT,
                &["api/code.rs", "api/next.rs", "api/ignored/file.rs"],
            ),
            turn(&root, CUT + 1, &["worker/old.rs", "unplaced"]),
            turn(&root, OLD, &["store/code.rs"]),
            turn("/another/project", CUT + 1, &["store/code.rs"]),
        ];

        let cache = Cache::new(repo);
        let depended = Some(("store", 0, 2));
        for (case, now, areas, co_written, sessions, start, api, store) in [
            (
                "week",
                CUT + 7 * DAY,
                2,
                1,
                2,
                Some(("store", 2, 2)),
                vec![&merge, &squash],
                vec![&plain, &squash],
            ),
            ("empty", CUT + 14 * DAY, 0, 0, 0, depended, vec![], vec![]),
            // With no change and no links, no part is a place to start.
            ("unlinked", CUT + 14 * DAY, 0, 0, 0, None, vec![], vec![]),
            (
                "epoch cut",
                CUT + 4,
                3,
                1,
                3,
                Some(("api", 4, 0)),
                vec![&merge, &squash, &old],
                vec![&plain, &squash, &old],
            ),
        ] {
            let map = if case == "unlinked" { &unlinked } else { &map };
            let week = cache.activity(repo, map, &turns, now * 1000).unwrap();
            assert_eq!(
                (
                    week.areas_changed,
                    week.commits_co_written,
                    week.session_parts_changed
                ),
                (areas, co_written, sessions),
                "{case}"
            );
            assert_eq!(
                week.start,
                start.map(|(part, lines, dependents)| StartingPart {
                    part: part.into(),
                    lines,
                    dependents,
                }),
                "{case}"
            );
            for (part, expected) in [("api", api), ("store", store)] {
                let part_activity = &week.parts[part];
                let extra = u64::from(case == "epoch cut" && part == "api");
                assert_eq!(
                    part_activity.lines,
                    expected.len() as u64 + extra,
                    "{case} {part}"
                );
                assert_eq!(
                    part_activity
                        .commits
                        .iter()
                        .map(|c| &c.sha)
                        .collect::<Vec<_>>(),
                    expected,
                    "{case} {part}"
                );
                for commit in &part_activity.commits {
                    assert_commit(commit, part, [&squash, &merge, &plain, &old]);
                }
            }
        }
    }

    #[test]
    fn a_new_root_file_shows_under_root_files_only_in_a_language_it_holds() {
        let (dir, _root) = repo();
        let repo = dir.path();
        commit(
            repo,
            OLD,
            "Start",
            &[
                ("main.go", "package main\n"),
                ("cmd/a.rs", "fn a() {}\n"),
                ("cmd/b.rs", "fn b() {}\n"),
            ],
        );
        let skeleton = system_map::scan(repo).unwrap().map;
        assert_eq!(skeleton["parts"][0]["id"], "root-files");
        let map = skeleton.to_string();
        let added = commit(
            repo,
            CUT,
            "Add",
            &[
                ("extra.go", "package main\n"),
                ("extra.rs", "fn x() {}\n"),
                ("cmd/c.go", "package c\n"),
            ],
        );
        let week = Cache::new(repo)
            .activity(repo, &map, &[], (CUT + 7 * DAY) * 1000)
            .unwrap();
        // extra.go is Root files'; cmd/c.go is its folder's; extra.rs is in no language Root files holds.
        let root = &week.parts["root-files"];
        assert_eq!(
            root.commits.iter().map(|c| &c.sha).collect::<Vec<_>>(),
            [&added]
        );
        assert_eq!(root.commits[0].files, ["extra.go"]);
        assert_eq!(week.parts["cmd"].commits[0].files, ["cmd/c.go"]);
    }

    #[test]
    fn this_week_walks_the_ref_fog_walks() {
        let o = studio_test_support::origin();
        let map = r#"{"version":2,"parts":[{"id":"api","name":"Api","caption":"","purpose":"","holds":[],"tier":"core","paths":["api/"]}],
            "actors":[],"links":[],"ignored":[],"laws":[]}"#;
        let now = 2_000_000_000;
        let shas = |week: &Week| -> Vec<String> {
            week.parts["api"]
                .commits
                .iter()
                .map(|c| c.sha.clone())
                .collect()
        };
        // A local commit counts before its push.
        let local = commit(&o.main, now - DAY, "Local", &[("api/a.rs", "fn a() {}\n")]);
        let week = Cache::new(&o.main)
            .activity(&o.main, map, &[], now * 1000)
            .unwrap();
        assert_eq!(shas(&week), [local]);
        // Behind `origin`, the remote's commit counts.
        git(&o.main, &["reset", "-q", "--hard", "origin/trunk"]);
        let landed = commit(&o.seed, now - DAY, "Landed", &[("api/b.rs", "fn b() {}\n")]);
        git(&o.seed, &["push", "-q", "origin", "trunk"]);
        git(&o.main, &["fetch", "-q"]);
        let week = Cache::new(&o.main)
            .activity(&o.main, map, &[], now * 1000)
            .unwrap();
        assert_eq!(shas(&week), [landed]);
    }

    fn assert_commit(commit: &Commit, part: &str, [squash, merge, plain, old]: [&str; 4]) {
        let (subject, at, pr, co_wrote, file) = if commit.sha == squash {
            ("Build (#12) (#13)", CUT, Some(13), Some(true), "code.rs")
        } else if commit.sha == merge {
            (
                "Merge pull request #14 from org/branch",
                CUT + 1,
                Some(14),
                None,
                "next.rs",
            )
        } else if commit.sha == plain {
            ("Persist", CUT + 2, None, None, "next.rs")
        } else {
            ("Before the cut", OLD, None, None, "old.rs")
        };
        let mut files = vec![format!("{part}/{file}")];
        if commit.sha == old && part == "api" {
            files.push("api/space.rs".into());
        }
        assert_eq!(
            (
                commit.subject.as_str(),
                commit.at,
                commit.pr,
                commit.co_wrote,
                commit.lines
            ),
            (subject, at, pr, co_wrote, files.len() as u64),
            "{part}"
        );
        assert_eq!(commit.files, files, "{part}");
    }
}

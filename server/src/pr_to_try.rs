//! One merged PR to try (spec danielrispler/plotkeeper#1485, ticket #1489): on a map with no story yet, the merged PR the tray offers.
//! It is picked from local Git alone, with no `gh` and no model call.

use crate::{App, map::git, week};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// The PR offered. `parts`: how many parts it changed, counted as This week counts them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrToTry {
    pub number: u64,
    pub title: String,
    pub landed: String,
    pub parts: usize,
}

/// How many of the newest merged PRs are looked at.
const LANDINGS: usize = 50;
/// The fewest changed lines, in files the map's parts own, that make a story worth reading.
const LINES: u64 = 30;

/// The merged PR `project` offers; none without `claude` or a map, or once any PR has a story.
pub fn pr_to_try(app: &App, project: String) -> Result<Option<PrToTry>, String> {
    let repo = Path::new(&project);
    let store = crate::pr_briefs::store_of(&project).ok_or("no data folder")?;
    if !app.briefs.writes() || store.has_story() {
        return Ok(None);
    }
    let Some(today) = crate::map::read_map(repo).source else {
        return Ok(None);
    };
    let map = system_map::parse_lenient(&today)?;
    let landings = landings(repo)?;
    if landings.is_empty() {
        return Ok(None);
    }
    let shas: Vec<_> = landings.iter().map(|l| l.commit.as_str()).collect();
    let lines = week::changed_lines_of(repo, &shas)?;
    let owners = week::counted_owners(repo, &map, lines.values())?;
    let me = git(repo, &["config", "user.name"]).unwrap_or_default();
    let mut found: Vec<_> = landings
        .into_iter()
        .filter_map(|landing| {
            let owned = || {
                let files = lines.get(&landing.commit).into_iter().flatten();
                files.filter_map(|(path, lines)| Some((owners.get(path)?, lines)))
            };
            let parts = owned().map(|(part, _)| part).collect::<BTreeSet<_>>().len();
            let enough = owned().map(|(_, lines)| lines).sum::<u64>() >= LINES;
            enough.then_some((landing, parts))
        })
        .collect();
    // Nearest to 2 to 5 parts first, and in that range the person's own first. The sort is stable, so each rank keeps the newest first.
    found.sort_by_key(|(landing, parts)| {
        let away = 2_usize.saturating_sub(*parts) + parts.saturating_sub(5);
        let mine = !me.is_empty() && landing.author.to_lowercase() == me.to_lowercase();
        (away, away == 0 && !mine)
    });
    for (landing, parts) in found {
        match crate::pr_briefs::landed_reason(&app.briefs, &project, &landing.commit) {
            Ok(None) => {
                return Ok(Some(PrToTry {
                    number: landing.number,
                    title: landing.title,
                    landed: landing.commit,
                    parts,
                }));
            }
            Ok(Some(_)) => {}
            // One landing Git cannot read ends no pick.
            Err(why) => log::warn!("merged PR #{} to try: {why}", landing.number),
        }
    }
    Ok(None)
}

struct Landing {
    commit: String,
    number: u64,
    title: String,
    author: String,
}

/// The newest merged PRs, newest first, on the ref This week walks, without the bots' and the one a shallow clone cuts from its parent.
fn landings(repo: &Path) -> Result<Vec<Landing>, String> {
    let Some(reference) = crate::map::walked_ref(repo) else {
        return Ok(Vec::new());
    };
    let max = format!("--max-count={}", crate::ratify::WALK);
    let format = "--format=%H%x00%P%x00%an%x00%s%x00%b";
    let log = git(
        repo,
        &[
            "log",
            "-z",
            "--first-parent",
            &max,
            format,
            &reference,
            "--",
        ],
    )?;
    let fields: Vec<_> = log.split_terminator('\0').collect();
    let mut found = Vec::new();
    // The second parent of each merge commit, by commit.
    let mut tips = BTreeMap::new();
    for &[commit, parents, author, subject, body] in fields.as_chunks::<5>().0 {
        let Some((number, title)) = studio_workbench::landed_pr(subject, body) else {
            continue;
        };
        if parents.is_empty() && has_parent(repo, commit) != Ok(false) {
            continue;
        }
        if let Some(tip) = parents.split(' ').nth(1) {
            tips.insert(commit, tip);
        }
        found.push(Landing {
            commit: commit.into(),
            number,
            title: title.into(),
            author: author.into(),
        });
        if found.len() == LANDINGS {
            break;
        }
    }
    // A merge commit names whoever merged, so its author is that of the branch's last commit.
    if !tips.is_empty() {
        let mut args = vec!["show", "-s", "--format=%H %an"];
        args.extend(tips.values());
        args.push("--");
        let shown = git(repo, &args)?;
        let authors: BTreeMap<_, _> = shown.lines().filter_map(|l| l.split_once(' ')).collect();
        for landing in &mut found {
            let tip = tips.get(landing.commit.as_str());
            if let Some(author) = tip.and_then(|tip| authors.get(tip)) {
                landing.author = (*author).to_owned();
            }
        }
    }
    found.retain(|landing| !landing.author.ends_with("[bot]"));
    Ok(found)
}

/// Whether `commit` was made on another. A walk shows no parent for the first commit of a shallow clone, as for a root.
fn has_parent(repo: &Path, commit: &str) -> Result<bool, String> {
    let object = git(repo, &["cat-file", "commit", commit])?;
    let mut head = object.lines().take_while(|line| !line.is_empty());
    Ok(head.any(|line| line.starts_with("parent ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pr_briefs::tests::{NoPage, StoryWriter, put, story_app};
    use crate::pr_briefs::{PrBriefs, pr_panel, store_of};
    use serde_json::{Value, json};
    use std::{
        fmt::Write as _,
        io::Write as _,
        process::{Command, Stdio},
        sync::Arc,
    };
    use studio_test_support::{Behaviour, calls, fake, git};
    use studio_understanding::pr_brief::{BriefRecord, StoredBrief};

    /// Parts `p0` to `p12` own the folders of their names, `p0` the map file too, and `box` is a black box. No part owns `old/`.
    fn map() -> String {
        let part = |id: String, tier: &str, paths: Value| json!({ "id": id, "name": id, "caption": "c", "purpose": "p", "holds": [], "tier": tier, "paths": paths });
        let mut parts: Vec<_> = (1..13)
            .map(|n| part(format!("p{n}"), "core", json!([format!("p{n}/")])))
            .collect();
        parts.push(part("p0".into(), "core", json!(["p0/", "system-map.json"])));
        parts.push(part("box".into(), "black-box", json!(["box/"])));
        let map = json!({ "version": 2, "parts": parts, "actors": [], "links": [], "ignored": [], "laws": [], "flows": [] });
        serde_json::to_string_pretty(&map).unwrap()
    }

    /// A repository whose map is only in the checkout, as a first map leaves it, where Git's `user.name` is `Zoë Me`.
    struct Repo {
        dir: tempfile::TempDir,
        project: String,
    }

    impl Repo {
        fn new() -> Self {
            Self::in_repo(studio_test_support::repo())
        }

        fn in_repo((dir, project): (tempfile::TempDir, String)) -> Self {
            let repo = Self { dir, project };
            put(repo.dir.path(), ".git/info/exclude", "/system-map.json\n");
            put(repo.dir.path(), "system-map.json", &map());
            repo.git(&["config", "user.name", "Zoë Me"]);
            repo
        }

        fn git(&self, args: &[&str]) -> String {
            git(self.dir.path(), args)
        }

        /// Commits a file of `lines` new lines in each of `folders`, by `author`; its commit.
        fn commit(&self, message: &str, author: &str, lines: usize, folders: &[&str]) -> String {
            let name = self.git(&["rev-list", "--all", "--count"]);
            for folder in folders {
                let path = if folder.ends_with('/') {
                    format!("{folder}{name}.rs")
                } else {
                    (*folder).to_owned()
                };
                put(
                    self.dir.path(),
                    &path,
                    &format!("line {name}\n").repeat(lines),
                );
            }
            self.commit_all(message, author)
        }

        fn commit_all(&self, message: &str, author: &str) -> String {
            self.git(&["add", "-A"]);
            let author = format!("--author={author} <them@example.com>");
            self.git(&["commit", "-q", "--allow-empty", &author, "-m", message]);
            self.git(&["rev-parse", "HEAD"])
        }

        /// A PR of `author`'s with 40 lines in each of two parts, merged by `merger` with a merge commit.
        fn merge(&self, message: &str, author: &str, merger: &str) -> String {
            self.git(&["switch", "-qc", "topic"]);
            self.commit("Work", "Someone Else", 40, &["p5/"]);
            self.commit("More work", author, 40, &["p6/"]);
            self.git(&["switch", "-q", "main"]);
            self.git(&["merge", "-q", "--no-ff", "--no-commit", "topic"]);
            self.git(&["branch", "-D", "topic"]);
            self.commit_all(message, merger)
        }

        /// `count` empty commits with this subject, in one go.
        fn fill(&self, count: usize, subject: &str) {
            let mut stream = String::new();
            for n in 0..count {
                let from = if n == 0 {
                    "from refs/heads/main^0\n"
                } else {
                    ""
                };
                write!(
                    stream,
                    "commit refs/heads/main\ncommitter Fill <f@example.com> 1700000000 +0000\ndata {}\n{subject}\n{from}\n",
                    subject.len()
                )
                .unwrap();
            }
            self.import(&stream);
            assert_eq!(self.git(&["log", "-1", "--format=%s"]), subject);
        }

        /// A PR with 40 lines in each of two parts, whose author has no name.
        fn nameless(&self, subject: &str) {
            let size = subject.len();
            let text = "line\n".repeat(40);
            let file =
                |path: &str| format!("M 100644 inline {path}\ndata {}\n{text}\n", text.len());
            self.import(&format!(
                "commit refs/heads/main\nauthor <them@example.com> 1700000000 +0000\ncommitter Fill <f@example.com> 1700000000 +0000\ndata {size}\n{subject}\nfrom refs/heads/main^0\n{}{}\n",
                file("p3/a.rs"),
                file("p4/a.rs")
            ));
            self.git(&["reset", "-q", "--hard"]);
            assert_eq!(
                self.git(&["log", "-1", "--format=%an|%s"]),
                format!("|{subject}")
            );
        }

        fn import(&self, stream: &str) {
            let mut import = Command::new("git")
                .args(["fast-import", "--quiet"])
                .current_dir(self.dir.path())
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            let mut input = import.stdin.take().unwrap();
            input.write_all(stream.as_bytes()).unwrap();
            drop(input);
            assert!(import.wait().unwrap().success());
        }

        fn good(&self) {
            self.commit("Good (#1)", "Someone Else", 20, &["p1/", "p2/"]);
        }
    }

    fn pick(app: &Arc<App>, project: &str) -> Value {
        let reply = crate::api::call(app, &NoPage, "pr_to_try", json!({ "project": project }));
        assert!(reply.is_ok(), "{reply:?}");
        reply.unwrap()
    }

    const TWO: [&str; 2] = ["p3/", "p4/"];
    const SWEEP: [&str; 12] = [
        "p1/", "p2/", "p3/", "p4/", "p5/", "p6/", "p7/", "p8/", "p9/", "p10/", "p11/", "p12/",
    ];

    #[test]
    #[allow(clippy::too_many_lines, reason = "a table of cases, one per row")]
    fn a_real_change_is_picked_over_newer_ones_not_worth_a_look() {
        type Case = (&'static str, fn(&Repo), Option<(u64, &'static str, u64)>);
        let good = Some((1, "Good", 2));
        let cases: &[Case] = &[
            (
                "a squash",
                |r| {
                    r.good();
                    r.commit("Work (#2)", "Other", 15, &TWO);
                },
                Some((2, "Work", 2)),
            ),
            (
                "no PR",
                |r| {
                    r.commit("Work", "Zoë Me", 40, &TWO);
                },
                None,
            ),
            (
                "a lockfile bump",
                |r| {
                    r.good();
                    r.commit("Bump (#2)", "Other", 90, &["p3/Cargo.lock", "p4/yarn.lock"]);
                },
                good,
            ),
            (
                "29 lines",
                |r| {
                    r.good();
                    r.commit("Small (#2)", "Other", 29, &["p3/"]);
                },
                good,
            ),
            (
                "29 lines alone",
                |r| {
                    r.commit("Small (#2)", "Other", 29, &["p3/"]);
                },
                None,
            ),
            (
                "30 lines alone",
                |r| {
                    r.commit("Enough (#2)", "Other", 30, &["p3/"]);
                },
                Some((2, "Enough", 1)),
            ),
            (
                "one part",
                |r| {
                    r.good();
                    r.commit("One (#2)", "Zoë Me", 90, &["p3/"]);
                },
                good,
            ),
            (
                "a 12-part sweep",
                |r| {
                    r.good();
                    r.commit("Sweep (#2)", "Zoë Me", 9, &SWEEP);
                },
                good,
            ),
            // None changes 2 to 5 parts: the nearest to that range, not the newest.
            (
                "6 parts before a newer sweep and 7",
                |r| {
                    r.commit("Sweep (#1)", "Zoë Me", 9, &SWEEP);
                    r.commit("Six (#2)", "Other", 9, &SWEEP[..6]);
                    r.commit("Seven (#3)", "Other", 9, &SWEEP[..7]);
                    r.commit("Sweep (#4)", "Zoë Me", 9, &SWEEP);
                },
                Some((2, "Six", 6)),
            ),
            (
                "one part before a newer 7",
                |r| {
                    r.commit("One (#2)", "Other", 90, &["p3/"]);
                    r.commit("Seven (#3)", "Zoë Me", 9, &SWEEP[..7]);
                },
                Some((2, "One", 1)),
            ),
            (
                "one part and 6, as near, the newest",
                |r| {
                    r.commit("Six (#1)", "Zoë Me", 9, &SWEEP[..6]);
                    r.commit("One (#2)", "Other", 90, &["p3/"]);
                },
                Some((2, "One", 1)),
            ),
            (
                "a 12-part sweep alone",
                |r| {
                    r.commit("Sweep (#2)", "Other", 9, &SWEEP);
                },
                Some((2, "Sweep", 12)),
            ),
            (
                "5 parts",
                |r| {
                    r.good();
                    r.commit("Five (#2)", "Other", 9, &SWEEP[..5]);
                },
                Some((2, "Five", 5)),
            ),
            (
                "6 parts",
                |r| {
                    r.good();
                    r.commit("Six (#2)", "Other", 9, &SWEEP[..6]);
                },
                good,
            ),
            (
                "a bot's",
                |r| {
                    r.good();
                    r.commit("Bump (#2)", "renovate[bot]", 40, &TWO);
                },
                good,
            ),
            (
                "moved",
                |r| {
                    r.good();
                    r.commit(
                        "Old (#2)",
                        "Other",
                        40,
                        &["p3/", "p4/", "old/a", "old/b", "old/c"],
                    );
                },
                good,
            ),
            (
                "a black box's",
                |r| {
                    r.good();
                    r.commit("Box (#2)", "Other", 40, &["box/"]);
                },
                good,
            ),
            (
                "a black box's alone",
                |r| {
                    r.commit("Box (#2)", "Other", 40, &["box/"]);
                },
                None,
            ),
            (
                "map-only alone",
                |r| {
                    put(r.dir.path(), ".git/info/exclude", "");
                    r.commit_all("Map (#2)", "Other");
                },
                None,
            ),
            (
                "generated",
                |r| {
                    r.good();
                    put(
                        r.dir.path(),
                        ".gitattributes",
                        "p4/gen.rs linguist-generated\n",
                    );
                    r.commit("Generate (#2)", "Other", 25, &["p3/", "p4/gen.rs"]);
                },
                good,
            ),
            (
                "one Git cannot read",
                |r| {
                    r.good();
                    put(r.dir.path(), ".git/info/exclude", "");
                    put(
                        r.dir.path(),
                        ".gitattributes",
                        "system-map.json diff=broken\n",
                    );
                    // Read only to print the hunks, not to count the lines.
                    r.git(&["config", "diff.broken.xfuncname", "("]);
                    r.commit("Broken (#2)", "Other", 40, &TWO);
                },
                good,
            ),
            (
                "whitespace",
                |r| {
                    r.commit("Start", "Other", 40, &["p3/a", "p4/a"]);
                    r.good();
                    for file in ["p3/a", "p4/a"] {
                        let path = r.dir.path().join(file);
                        let text = std::fs::read_to_string(&path)
                            .unwrap()
                            .replace("line", "  line");
                        std::fs::write(path, text).unwrap();
                    }
                    r.commit_all("Indent (#2)", "Other");
                },
                good,
            ),
            // The branch's last author counts for a merge commit, not whoever merged it.
            (
                "a merge commit",
                |r| {
                    r.good();
                    r.merge(
                        "Merge pull request #2 from o/topic\n\nTeam invites",
                        "Other",
                        "Other",
                    );
                },
                Some((2, "Team invites", 2)),
            ),
            (
                "a bot's, merged by a person",
                |r| {
                    r.good();
                    r.merge(
                        "Merge pull request #2 from o/topic\n\nBump",
                        "a[bot]",
                        "Zoë Me",
                    );
                },
                good,
            ),
            (
                "mine, merged by a bot",
                |r| {
                    r.merge("Mine (#2)", "Zoë Me", "a[bot]");
                    r.good();
                },
                Some((2, "Mine", 2)),
            ),
            (
                "another's, merged by me",
                |r| {
                    r.merge("Theirs (#2)", "Other", "Zoë Me");
                    r.good();
                },
                good,
            ),
            (
                "mine before another's newer",
                |r| {
                    r.commit("Mine (#2)", "zoË mE", 40, &TWO);
                    r.good();
                },
                Some((2, "Mine", 2)),
            ),
            (
                "no user.name",
                |r| {
                    r.git(&["config", "--unset", "user.name"]);
                    r.commit("Mine (#2)", "Zoë Me", 40, &TWO);
                    r.good();
                },
                good,
            ),
            (
                "no user.name, and an author with none",
                |r| {
                    r.git(&["config", "--unset", "user.name"]);
                    r.nameless("Nobody's (#2)");
                    r.good();
                },
                good,
            ),
            (
                "odd names and titles",
                |r| {
                    r.commit(
                        "Add \u{1f}\u{1e}\t\"é\" 日本 (#7) -- 100% (#2)\n\nparent x\n\n(#9)\n",
                        "Zoë\u{1f}\t\u{1e}\"M\" (#5)",
                        40,
                        &["p3/ä b.rs", "p4/日本.rs"],
                    );
                    r.commit("Next (#3)", "Other", 2, &["p1/"]);
                },
                Some((2, "Add \u{1f}\u{1e}\t\"é\" 日本 (#7) -- 100%", 2)),
            ),
            (
                "the root commit",
                |r| {
                    r.git(&["switch", "-q", "--orphan", "fresh"]);
                    r.commit("First (#2)", "Other", 40, &TWO);
                    r.git(&["branch", "-qM", "main"]);
                },
                Some((2, "First", 2)),
            ),
            (
                "49 landings since",
                |r| {
                    r.good();
                    r.fill(49, "Empty (#2)");
                },
                good,
            ),
            (
                "50 landings since",
                |r| {
                    r.good();
                    r.fill(50, "Empty (#2)");
                },
                None,
            ),
            (
                "499 commits since",
                |r| {
                    r.good();
                    r.fill(499, "Empty");
                },
                good,
            ),
            (
                "500 commits since",
                |r| {
                    r.good();
                    r.fill(500, "Empty");
                },
                None,
            ),
        ];
        let app = Arc::new(story_app());
        let check = |(name, setup, want): &Case| {
            let repo = Repo::new();
            setup(&repo);
            let got = pick(&app, &repo.project);
            let want = want.map_or(Value::Null, |(number, title, parts)| {
                json!({ "number": number, "title": title, "parts": parts, "landed": got["landed"] })
            });
            if let (Some(number), Some(landed)) = (got["number"].as_u64(), got["landed"].as_str()) {
                // The button of an offered PR is never muted.
                let panel = pr_panel(&app, repo.project.clone(), number, Some(landed.into()));
                assert_eq!(panel.unwrap().past.unwrap().reason, None, "{name}");
            }
            (got != want).then(|| format!("{name}: {got}, not {want}"))
        };
        let wrong: Vec<_> = std::thread::scope(|scope| {
            let runs: Vec<_> = (cases.chunks(cases.len().div_ceil(8)))
                .map(|some| scope.spawn(|| some.iter().filter_map(check).collect::<Vec<_>>()))
                .collect();
            runs.into_iter()
                .flat_map(|run| run.join().unwrap())
                .collect()
        });
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_shallow_clones_edge_is_not_a_change() {
        let origin = Repo::new();
        origin.commit("Edge (#1)", "Other", 40, &TWO);
        origin.commit("Later (#2)", "Other", 40, &["p1/"]);
        let url = url_of(&origin.project);
        let app = Arc::new(story_app());
        for (depth, want) in [("1", json!(null)), ("2", json!(2)), ("3", json!(1))] {
            let dir = tempfile::tempdir().unwrap();
            git(dir.path(), &["clone", "-q", "--depth", depth, &url, "."]);
            let main = dir.path().canonicalize().unwrap().display().to_string();
            let clone = Repo::in_repo((dir, main));
            assert_eq!(pick(&app, &clone.project)["number"], want, "{depth}");
        }
    }

    fn url_of(path: &str) -> String {
        let path = path.trim_start_matches(r"\\?\").replace('\\', "/");
        format!("file:///{}", path.trim_start_matches('/'))
    }

    #[test]
    fn nothing_is_offered_with_a_story_without_claude_or_a_map() {
        type Setup = fn(&Repo, &str);
        fn store(repo: &Repo, short: bool) {
            let brief = StoredBrief {
                pr: 9,
                head: "open".into(),
                stale: true,
                short,
                ..Default::default()
            };
            store_of(&repo.project).unwrap().put(&brief).unwrap();
        }
        let cases: [(&str, bool, Setup); 6] = [
            ("nothing stored", true, |_, _| {}),
            ("only a record", true, |r, _| {
                let record = BriefRecord {
                    pr: 9,
                    head: "open".into(),
                    ..Default::default()
                };
                store_of(&r.project).unwrap().record(&record).unwrap();
            }),
            ("a short brief", true, |r, _| store(r, true)),
            ("an open PR's story", false, |r, _| store(r, false)),
            ("a merged PR's story", false, |r, landed| {
                let writer = PrBriefs::new(Some(Arc::new(StoryWriter::default())));
                writer
                    .write_past(
                        &r.project,
                        landed,
                        None,
                        &store_of(&r.project).unwrap(),
                        None,
                    )
                    .unwrap();
            }),
            ("no map", false, |r, _| {
                std::fs::remove_file(r.dir.path().join("system-map.json")).unwrap();
            }),
        ];
        let app = Arc::new(story_app());
        for (name, offered, setup) in cases {
            let repo = Repo::new();
            let landed = repo.commit("Work (#2)", "Other", 40, &TWO);
            assert_eq!(pick(&app, &repo.project)["number"], 2, "{name}");
            setup(&repo, &landed);
            assert_eq!(!pick(&app, &repo.project).is_null(), offered, "{name}");
        }
        let repo = Repo::new();
        repo.good();
        let mut app = story_app();
        app.briefs = PrBriefs::new(None);
        assert_eq!(pick(&Arc::new(app), &repo.project), Value::Null);
    }

    #[test]
    fn picking_calls_no_gh_and_no_model() {
        let bin = tempfile::tempdir().unwrap();
        let gh = fake(
            bin.path(),
            "gh",
            &Behaviour {
                record: true,
                ..Default::default()
            },
        );
        let path = std::env::var_os("PATH").unwrap_or_default();
        let folders = [bin.path().to_path_buf()]
            .into_iter()
            .chain(std::env::split_paths(&path));
        // SAFETY: nextest runs each test in its own process, and no other thread has started. `gh` is the fake, by name, since no
        // login shell is there to say where another is.
        unsafe {
            std::env::set_var("PATH", std::env::join_paths(folders).unwrap());
            std::env::set_var("SHELL", bin.path().join("no-shell"));
        }
        let repo = Repo::new();
        let landed = repo.commit("Work (#2)", "Other", 40, &TWO);
        let writer = Arc::new(StoryWriter::default());
        let mut app = story_app();
        app.briefs = PrBriefs::new(Some(writer.clone()));
        let app = Arc::new(app);
        assert_eq!(pick(&app, &repo.project)["landed"], *landed);
        assert!(calls(&gh).is_empty());
        assert!(writer.0.lock().unwrap().is_empty());
        // Both would have been seen.
        let store = store_of(&repo.project).unwrap();
        app.briefs
            .write_past(&repo.project, &landed, None, &store, None)
            .unwrap();
        assert!(!writer.0.lock().unwrap().is_empty());
        crate::api::call(
            &app,
            &NoPage,
            "past_story_gh",
            json!({ "project": repo.project }),
        )
        .ok();
        assert!(!calls(&gh).is_empty());
    }
}

//! Share with the team, Make it Personal again and the answer about a map found at the root (spec #1713, decisions 6 and 7), on a real
//! temporary repository whose `origin` is spelled as a GitHub address, with a fake `gh`.
mod broken_checkout;
mod isolated_home;
use broken_checkout::Broken;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use studio_server::{
    map::{MapState, ReadFrom, read_shown},
    map_draft::{CheckoutIo, Config, MapDrafts, OpenedPr},
    map_setup::{AGENT_LINE, CI_FILE, CI_WORKFLOW, Ticked},
    map_share::RootAnswer,
    personal_map::{RootMap, Which},
    runner::{self, Runner},
};
use studio_test_support::{Behaviour, calls, fake::fake_by_args, git};

const GITHUB: &str = "https://github.com/someone/app.git";
const NOTHING: Ticked = Ticked {
    agent: false,
    ci: false,
};
const BOTH: Ticked = Ticked {
    agent: true,
    ci: true,
};

/// A map whose one part, which owns `app/`, is named `name`. It has a law, a flow and a link that no import shows, which no First map has, and spacing no writer of
/// plotkeeper's gives it.
fn named(name: &str) -> String {
    let map = json!({"version":2,"ignored":[],
        "actors":[{"id":"user","name":"User"}],
        "links":[{"id":"user-app","from":"user","to":"app","kind":"spawn","reason":"Starts it."}],
        "flows":[{"id":"start","name":"Start","hops":[{"link":"user-app","text":"Starts."}]}],
        "laws":[{"id":"app-runs","on":"app","text":"Runs once.","backing":"trust"}],
        "parts":[{"id":"app","name":name,"caption":"App","purpose":"Runs.","paths":["app/"],"tier":"core","holds":[]}]});
    format!("{map}\n\n")
}

/// `text` in the file at `path`, its folder made.
fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

struct Bench {
    main: String,
    data: PathBuf,
    /// The fake `gh`'s folder.
    bin: tempfile::TempDir,
    drafts: Arc<MapDrafts>,
    _repo: tempfile::TempDir,
}

/// A repository with code in `app/` and no map.
fn bench() -> Bench {
    isolated_home::set();
    let o = studio_test_support::origin();
    let main = studio_workbench::main_checkout(&o.main).unwrap();
    write(&o.main.join("app/main.rs"), "fn main() {}\n");
    git(&o.main, &["add", "-A"]);
    git(&o.main, &["commit", "-qm", "code"]);
    git(&o.main, &["push", "-q", "origin", "trunk"]);
    git(&o.main, &["config", "user.name", "Studio"]);
    git(&o.main, &["config", "user.email", "studio@example.com"]);
    let origin = studio_test_support::file_url(&o.origin);
    let reached = format!("url.{origin}.insteadOf");
    git(&o.main, &["config", &reached, GITHUB]);
    git(&o.main, &["remote", "set-url", "origin", GITHUB]);
    let data = studio_hook::data_dir(&std::env::home_dir().unwrap());
    let bin = tempfile::tempdir().unwrap();
    let drafts = drafts(&data, bin.path(), None);
    let b = Bench {
        main,
        data,
        bin,
        drafts,
        _repo: o.dir,
    };
    b.gh(Some(7), None);
    b
}

/// Where the fake `gh` in `bin` is.
fn fake_gh(bin: &Path) -> PathBuf {
    bin.join(if cfg!(windows) { "gh.exe" } else { "gh" })
}

/// The Map drafts as a start of plotkeeper makes them, writing the checkout through `checkout`.
fn drafts(data: &Path, bin: &Path, checkout: Option<Box<dyn CheckoutIo>>) -> Arc<MapDrafts> {
    let runner = Runner::new(runner::Config::beside(&data.join("events")));
    let mut config = Config::in_data(data);
    config.gh = Some(fake_gh(bin));
    match checkout {
        Some(checkout) => MapDrafts::with_checkout(config, &runner, checkout),
        None => MapDrafts::new(config, &runner),
    }
}

impl Bench {
    fn root(&self) -> &Path {
        Path::new(&self.main)
    }

    /// Where the Personal map is.
    fn place(&self) -> PathBuf {
        self.root().join(".git/plotkeeper/system-map.json")
    }

    /// Where the team's is.
    fn team(&self) -> PathBuf {
        self.root().join("system-map.json")
    }

    fn state(&self) -> MapState {
        read_shown(self.root())
    }

    /// The map on screen, where from, and whether it is Personal.
    fn shown(&self) -> (Option<String>, Option<ReadFrom>, bool) {
        let state = self.state();
        (state.source, state.from, state.personal)
    }

    fn status(&self) -> String {
        git(
            self.root(),
            &["status", "--porcelain", "--untracked-files=all"],
        )
    }

    /// What `gh` answers from now on: the PR `opens` for `gh pr create`, which fails with none, and the PR `gh pr list` finds.
    fn gh(&self, opens: Option<u64>, listed: Option<u64>) {
        let url = |n: Option<u64>| {
            n.map(|n| format!("https://github.com/someone/app/pull/{n}"))
                .unwrap_or_default()
        };
        let says = |stdout: String, code| Behaviour {
            stdout,
            code,
            record: true,
            ..Default::default()
        };
        fake_by_args(
            self.bin.path(),
            "gh",
            &says(String::new(), 0),
            &[
                (
                    &["--body-file", "-"],
                    says(url(opens), i32::from(opens.is_none())),
                ),
                (&[".[].url"], says(url(listed), 0)),
            ],
        );
    }

    /// The file of the project's `kind` in the data folder's `first-map`.
    fn kept(&self, kind: &str) -> PathBuf {
        studio_server::map::pending_file(&self.main)
            .unwrap()
            .with_extension("")
            .with_extension(kind)
    }

    fn backup(&self) -> String {
        let text = fs::read(self.kept("backup.json")).unwrap();
        let backup: Value = serde_json::from_slice(&text).unwrap();
        backup["map"].as_str().unwrap().into()
    }
}

#[test]
fn a_share_writes_the_map_and_only_what_was_ticked_once() {
    let agents = format!("{AGENT_LINE}\n");
    // (the ticks, whether `origin` is on GitHub, the files Git sees as new)
    for (ticked, github, files) in [
        (NOTHING, true, vec!["system-map.json"]),
        (
            Ticked {
                agent: true,
                ci: false,
            },
            true,
            vec!["AGENTS.md", "system-map.json"],
        ),
        (
            Ticked {
                agent: false,
                ci: true,
            },
            true,
            vec![CI_FILE, "system-map.json"],
        ),
        (BOTH, true, vec![CI_FILE, "AGENTS.md", "system-map.json"]),
        (BOTH, false, vec!["AGENTS.md", "system-map.json"]),
    ] {
        // A Personal map in its place, then one an agent wrote at the root, which stays where it is.
        for personal in [true, false] {
            let row = format!("{ticked:?}, GitHub {github}, Personal {personal}");
            let b = bench();
            if !github {
                git(b.root(), &["remote", "set-url", "origin", "/elsewhere.git"]);
            }
            let map = named("Mine");
            write(&if personal { b.place() } else { b.team() }, &map);
            let before = b.status();
            let preview = b.drafts.setup(&b.main).unwrap();
            assert_eq!(b.status(), before, "{row}: the preview wrote");
            assert_eq!(preview.map.exists, !personal, "{row}");
            assert_eq!(preview.agent.file, "AGENTS.md", "{row}");
            assert_eq!(preview.ci.is_some(), github, "{row}");

            b.drafts.share(&b.main, ticked).unwrap();
            let new: Vec<String> = files.iter().map(|file| format!("?? {file}")).collect();
            assert_eq!(b.status(), new.join("\n"), "{row}");
            assert_eq!(fs::read_to_string(b.team()).unwrap(), map, "{row}");
            assert!(!b.place().exists(), "{row}");
            let state = b.state();
            assert_eq!(
                (state.source.as_ref(), state.from, state.personal),
                (Some(&map), Some(ReadFrom::Checkout), false),
                "{row}"
            );
            assert_eq!((state.root_map, state.other_map), (None, None), "{row}");
            // Set up your agents later adds what is missing, and nothing twice.
            for _ in 0..2 {
                b.drafts.setup_agents(&b.main, BOTH).unwrap();
                let read = |file: &str| fs::read_to_string(b.root().join(file)).ok();
                assert_eq!(read("AGENTS.md").as_ref(), Some(&agents), "{row}");
                let ci = github.then(|| CI_WORKFLOW.to_string());
                assert_eq!(read(CI_FILE), ci, "{row}");
            }
            // An edit on the page is no other map to ask about, nor is its Undo.
            rename(&b, "Edited");
            assert_eq!(b.state().root_map, None, "{row}");
            studio_server::map_edits::map_edits_undo(b.main.clone()).unwrap();
            assert_eq!(b.state().root_map, None, "{row}");
        }
    }
}

fn rename(b: &Bench, name: &str) {
    let edit = studio_server::map_scan::Edit::Rename {
        part: "app".into(),
        name: name.into(),
    };
    studio_server::map_edits::map_edit(b.main.clone(), edit).unwrap();
}

/// The laws, flows and links of a map's text.
fn beside_parts(text: &str) -> Value {
    let map: Value = serde_json::from_str(text).unwrap();
    json!([map["laws"], map["flows"], map["links"]])
}

impl Bench {
    /// The branches `gh pr create` was asked to open a PR for.
    fn opened(&self) -> Vec<String> {
        calls(&fake_gh(self.bin.path()))
            .into_iter()
            .filter(|call| call.args.starts_with(&["pr".into(), "create".into()]))
            .map(|call| {
                let at = call.args.iter().position(|arg| arg == "--head").unwrap();
                call.args[at + 1].clone()
            })
            .collect()
    }

    /// The branches at `origin` beside its default one.
    fn pushed(&self) -> Vec<String> {
        let origin = self.root().parent().unwrap().join("origin.git");
        let branches = git(&origin, &["branch", "--format=%(refname:short)"]);
        let branches = branches.lines().filter(|branch| *branch != "trunk");
        branches.map(str::to_owned).collect()
    }

    /// `git` at the bare `origin`.
    fn at_origin(&self, args: &[&str]) -> String {
        git(&self.root().parent().unwrap().join("origin.git"), args)
    }

    /// The PR the map waits on closed unmerged, as a lookup of it writes down.
    fn close_pr(&self) {
        let file = self.kept("pending.json");
        let mut pending: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        pending["closed"] = true.into();
        fs::write(file, pending.to_string()).unwrap();
    }
}

#[test]
fn a_draft_pr_holds_the_map_and_what_was_ticked_and_the_checkout_does_not_change() {
    for ticked in [NOTHING, BOTH] {
        let row = format!("{ticked:?}");
        let b = bench();
        let map = named("Mine");
        write(&b.place(), &map);
        assert_eq!(b.drafts.setup(&b.main).unwrap().pr_muted, None, "{row}");

        // `gh` fails first, after the push. The Personal map stays, and the next press opens the PR on the same branch.
        b.gh(None, None);
        b.drafts.share_pr(&b.main, ticked).unwrap_err();
        let mine = (Some(map.clone()), Some(ReadFrom::Checkout), true);
        assert_eq!(b.shown(), mine, "{row}: gh failed");
        assert!(!b.kept("pending.json").exists(), "{row}");
        b.gh(Some(7), None);
        let opened = b.drafts.share_pr(&b.main, ticked).unwrap();
        assert_eq!(opened.number, 7, "{row}");
        let heads = b.opened();
        assert_eq!(b.pushed(), heads[1..], "{row}: one branch");
        assert_eq!(heads[0], heads[1], "{row}");

        let branch = &heads[0];
        let held = b.at_origin(&["diff", "--name-only", "trunk", branch]);
        let text = b.at_origin(&["show", &format!("{branch}:system-map.json")]);
        if ticked == BOTH {
            assert_eq!(held, format!("{CI_FILE}\nAGENTS.md\nsystem-map.json"));
            let map: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(map["ignored"], json!(["AGENTS.md", CI_FILE]), "{row}");
        } else {
            assert_eq!(held, "system-map.json", "{row}");
            assert_eq!(text, map.trim_end(), "{row}");
        }
        assert_eq!(beside_parts(&text), beside_parts(&map), "{row}");

        assert_eq!(b.status(), "", "{row}");
        assert!(!b.place().exists() && !b.team().exists(), "{row}");
        assert_eq!(b.backup(), map, "{row}");
        let state = b.state();
        assert_eq!(state.from, Some(ReadFrom::PendingPr), "{row}");
        assert!(!state.personal, "{row}");
        let again = b.drafts.share_pr(&b.main, ticked).unwrap_err();
        assert_eq!(again, "PR #7 shares a map already, and it is still open");
        let open = b.drafts.unshare(&b.main).unwrap_err();
        assert!(open.contains("PR #7 is still open"), "{row}: {open}");

        // The PR closed: Make it Personal again shows the map it held, and nothing waits on it any more.
        let waiting = state.source.unwrap();
        b.close_pr();
        // Another draft PR from it keeps the laws too.
        b.gh(Some(8), None);
        b.drafts.pending_pr(&b.main).unwrap();
        // The setup files went with the first PR, so the map leaves them off no more.
        let again = b.state().source.unwrap();
        assert_eq!(beside_parts(&again), beside_parts(&map), "{row}");
        let held: Value = serde_json::from_str(&again).unwrap();
        assert_eq!(held["ignored"], json!([]), "{row}");
        assert!(ticked == BOTH || again == waiting, "{row}");
        b.close_pr();
        b.drafts.unshare(&b.main).unwrap();
        assert_eq!(b.shown(), (Some(again), mine.1, true), "{row}");
        assert_eq!(b.state().problems, [""; 0], "{row}");
        assert_eq!(b.status(), "", "{row}");
        assert!(!b.kept("pending.json").exists(), "{row}");
        assert!(b.state().pending.is_none(), "{row}");
    }
}

#[test]
fn a_draft_pr_that_opened_is_found_again_and_a_map_edited_meanwhile_stays() {
    // (what stopped the first press, whether the map changed before the next one)
    for (stopped, edited) in [
        ("before the answer", false),
        ("before the answer", true),
        ("before the map left its place", false),
        ("before the map left its place", true),
    ] {
        let row = format!("{stopped}, edited {edited}");
        let b = bench();
        let map = named("Mine");
        write(&b.place(), &map);
        if stopped == "before the answer" {
            // The PR opened, and `gh`'s answer was lost.
            b.gh(None, Some(7));
            b.drafts.share_pr(&b.main, NOTHING).unwrap_err();
        } else {
            let broken = Broken {
                at: "not removed",
                stops: false,
            };
            let failing = drafts(&b.data, b.bin.path(), Some(Box::new(broken)));
            let why = failing.share_pr(&b.main, NOTHING).unwrap_err();
            assert!(why.contains("PR #7 is open"), "{row}: {why}");
        }
        assert_eq!(b.shown().0.as_ref(), Some(&map), "{row}");
        assert!(b.shown().2, "{row}");
        let text = if edited { named("Edited") } else { map };
        write(&b.place(), &text);
        let shared = b.drafts.share_pr(&b.main, NOTHING);
        assert_eq!(b.opened().len(), 1, "{row}: a second PR was opened");
        let state = b.state();
        assert_eq!(state.source.as_ref(), Some(&text), "{row}");
        if edited {
            assert!(shared.unwrap_err().contains("PR #7"), "{row}");
            assert!(state.personal, "{row}");
        } else {
            let opened = OpenedPr {
                number: 7,
                url: "https://github.com/someone/app/pull/7".into(),
            };
            assert_eq!(shared.unwrap(), opened, "{row}");
            assert_eq!(state.from, Some(ReadFrom::PendingPr), "{row}");
            assert!(!b.place().exists(), "{row}");
        }
    }
}

#[test]
fn make_it_personal_again_puts_the_same_bytes_back_until_a_commit_holds_them() {
    for added in [false, true] {
        let b = bench();
        let mut map = named("Mine");
        write(&b.place(), &map);
        b.drafts.share(&b.main, BOTH).unwrap();
        if added {
            git(b.root(), &["add", "system-map.json"]);
            // Changed since, so the index holds another text.
            map = named("Later");
            write(&b.team(), &map);
        }
        // The project showed its team's map.
        studio_server::personal_map::map_show(&b.main, Which::Team).unwrap();
        b.drafts.unshare(&b.main).unwrap();
        assert_eq!(fs::read_to_string(b.place()).unwrap(), map, "added {added}");
        assert_eq!(
            b.shown(),
            (Some(map.clone()), Some(ReadFrom::Checkout), true)
        );
        // Git sees no map, and the setup files stay.
        let left = format!("?? {CI_FILE}\n?? AGENTS.md");
        assert_eq!(b.status(), left, "added {added}");
        assert_eq!(b.backup(), map);
        // It stays the one on screen once the team has one.
        write(&b.team(), &named("Theirs"));
        git(b.root(), &["add", "system-map.json"]);
        let state = b.state();
        assert_eq!(
            (state.source.as_ref(), state.other_map),
            (Some(&map), Some(Which::Team)),
            "added {added}"
        );
        git(b.root(), &["rm", "-qf", "system-map.json"]);

        b.drafts.share(&b.main, NOTHING).unwrap();
        git(b.root(), &["add", "system-map.json"]);
        git(b.root(), &["commit", "-qm", "map"]);
        for refused in [
            b.drafts.unshare(&b.main),
            b.drafts.share(&b.main, NOTHING),
            b.drafts.root_answer(&b.main, RootAnswer::Take),
        ] {
            let why = refused.unwrap_err();
            assert!(why.contains("your team's"), "{why}");
        }
        assert_eq!(fs::read_to_string(b.team()).unwrap(), map);
        assert!(!b.place().exists());
    }
}

/// A move under test: its name, the map before it, which is on screen, what is done, and whether it ends Personal.
type Move = (&'static str, fn(&Bench), fn(&MapDrafts, &str), bool);

const MOVES: [Move; 4] = [
    (
        "share",
        |b| write(&b.place(), &named("Map")),
        |drafts, main| drafts.share(main, BOTH).unwrap(),
        false,
    ),
    (
        "unshare",
        |b| {
            write(&b.place(), &named("Map"));
            b.drafts.share(&b.main, NOTHING).unwrap();
        },
        |drafts, main| drafts.unshare(main).unwrap(),
        true,
    ),
    (
        "unshare from a closed PR",
        |b| {
            write(&b.place(), &named("Map"));
            b.drafts.share_pr(&b.main, NOTHING).unwrap();
            b.close_pr();
        },
        |drafts, main| drafts.unshare(main).unwrap(),
        true,
    ),
    (
        "take",
        |b| {
            write(&b.place(), &named("Old"));
            write(&b.team(), &named("Map"));
        },
        |drafts, main| drafts.root_answer(main, RootAnswer::Take).unwrap(),
        true,
    ),
];

#[test]
fn a_move_that_stops_or_fails_at_any_step_leaves_a_whole_map_that_shows() {
    for (name, before, go, personal) in MOVES {
        for (at, stops) in [
            ("copied", true),
            ("read back", true),
            ("removed", true),
            ("half copied", false),
            ("in its place", false),
            ("not removed", false),
        ] {
            let row = format!("{name}: {at}, {}", if stops { "stopped" } else { "failed" });
            let b = bench();
            before(&b);
            let (shown, status) = (b.shown(), b.status());
            let broken = drafts(&b.data, b.bin.path(), Some(Box::new(Broken { at, stops })));
            let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                go(&broken, &b.main);
            }));
            assert!(ended.is_err(), "{row}");
            let now = b.shown();
            if stops {
                let map = now.0.as_ref();
                assert!(
                    map == shown.0.as_ref() || map == Some(&named("Map")),
                    "{row}: {now:?}"
                );
            } else {
                assert_eq!((now, b.status()), (shown, status), "{row}");
            }
            // The same press again finishes, unless the stop came after the end.
            if at != "removed" {
                go(&b.drafts, &b.main);
            }
            let end = b.state();
            assert_eq!(end.source, Some(named("Map")), "{row}");
            assert_eq!(end.personal, personal, "{row}");
            assert_eq!((end.root_map, end.other_map), (None, None), "{row}");
            assert_eq!(b.place().exists(), personal, "{row}");
            assert_eq!(b.team().exists(), !personal, "{row}");
            assert!(!b.kept("pending.json").exists(), "{row}");
            if personal {
                let folder = fs::read_dir(b.place().parent().unwrap()).unwrap();
                assert_eq!(folder.count(), 1, "{row}: a copy was left beside the map");
                assert_eq!(b.status(), "", "{row}");
            }
        }
    }
}

/// What is in a share's way, how it comes there, and what the refusal says.
type InTheWay = (&'static str, fn(&Bench), &'static str);

#[test]
fn a_share_stays_off_what_it_cannot_write() {
    let rows: [InTheWay; 4] = [
        (
            "another map",
            |b| write(&b.team(), &named("Theirs")),
            "plotkeeper never writes over it",
        ),
        (
            "a file that is no map",
            |b| write(&b.team(), "{}"),
            "does not read",
        ),
        (
            "the user's own rule",
            |b| write(&b.root().join(".git/info/exclude"), "*.json\n"),
            "info/exclude:1:*.json",
        ),
        (
            "a folder in the workflow's place",
            |b| write(&b.root().join(".github/workflows"), "a file\n"),
            "could not be written",
        ),
    ];
    for (what, put, says) in rows {
        let b = bench();
        let map = named("Mine");
        write(&b.place(), &map);
        put(&b);
        let status = b.status();
        let why = b.drafts.share(&b.main, BOTH).unwrap_err();
        assert!(why.contains(says), "{what}: {why}");
        assert_eq!(b.status(), status, "{what}");
        assert_eq!(fs::read_to_string(b.place()).unwrap(), map, "{what}");
        assert!(b.shown().2, "{what}");
        let refused = b.drafts.setup_agents(&b.main, BOTH).unwrap_err();
        assert!(refused.contains("share the map first"), "{what}: {refused}");
        assert_eq!(b.status(), status, "{what}");
    }
}

#[test]
fn a_map_at_the_root_is_taken_or_left_by_the_users_answer() {
    for had in [true, false] {
        let b = bench();
        let (mine, theirs) = (named("Mine"), named("Theirs"));
        if had {
            write(&b.place(), &mine);
        }
        write(&b.team(), &theirs);
        let asked = Some(if had {
            RootMap::Differs
        } else {
            RootMap::Found
        });
        assert_eq!(b.state().root_map, asked, "had {had}");
        // The file in the checkout would hide the PR's copy.
        let muted = b.drafts.setup(&b.main).unwrap().pr_muted;
        assert_eq!(muted.as_deref(), Some("This repository has a map already"));
        assert!(b.drafts.share_pr(&b.main, NOTHING).is_err());

        b.drafts.root_answer(&b.main, RootAnswer::Leave).unwrap();
        assert_eq!(b.state().root_map, None, "had {had}");
        assert_eq!(fs::read_to_string(b.team()).unwrap(), theirs);
        assert_eq!(
            fs::read_to_string(b.place()).ok(),
            had.then_some(mine.clone())
        );
        let newer = named("Newer");
        write(&b.team(), &newer);
        assert_eq!(b.state().root_map, asked, "had {had}: another text");

        studio_server::personal_map::map_show(&b.main, Which::Team).unwrap();
        b.drafts.root_answer(&b.main, RootAnswer::Take).unwrap();
        let state = b.state();
        assert_eq!(
            (state.source.as_ref(), state.personal),
            (Some(&newer), true)
        );
        assert_eq!((state.root_map, state.other_map), (None, None));
        assert!(!b.team().exists());
        assert_eq!(b.backup(), if had { mine } else { newer });
        // The user's own map is the one that shows, also once the team has one.
        write(&b.team(), &theirs);
        git(b.root(), &["add", "system-map.json"]);
        let state = b.state();
        assert!(state.personal && state.other_map == Some(Which::Team));
    }
}

/// Unix only: Windows makes a link only with a right the test may lack.
#[cfg(unix)]
#[test]
fn a_link_at_the_root_is_neither_taken_nor_left_nor_shared() {
    let b = bench();
    let real = b.root().join("elsewhere.json");
    write(&real, &named("Theirs"));
    std::os::unix::fs::symlink(&real, b.team()).unwrap();
    for refused in [
        b.drafts.root_answer(&b.main, RootAnswer::Take),
        b.drafts.root_answer(&b.main, RootAnswer::Leave),
        b.drafts.share(&b.main, NOTHING),
        b.drafts.unshare(&b.main),
    ] {
        assert!(refused.unwrap_err().contains("symbolic link"));
    }
    assert!(b.team().is_symlink() && !b.place().exists());
}

const LINES: &str =
    "# plotkeeper: Personal map (Track with Git removes these two lines)\n/system-map.json\n";

#[test]
fn a_refused_share_leaves_a_hidden_map_hidden() {
    // (what is in the way, how it comes there, what the refusal says)
    let rows: [InTheWay; 3] = [
        (
            "the user's own rule under plotkeeper's",
            |b| {
                let rules = format!("*.json\n{LINES}");
                write(&b.root().join(".git/info/exclude"), &rules);
            },
            "info/exclude:1:*.json",
        ),
        (
            "a folder in the workflow's place",
            |b| write(&b.root().join(".github/workflows"), "a file\n"),
            "could not be written",
        ),
        (
            "`gh` never opens a PR for a file at the root",
            |_| {},
            "has a map already",
        ),
    ];
    for (what, put, says) in rows {
        let b = bench();
        write(&b.team(), &named("Hidden"));
        write(&b.root().join(".git/info/exclude"), LINES);
        put(&b);
        let exclude = fs::read(b.root().join(".git/info/exclude")).unwrap();
        let status = b.status();
        let refused = if what.starts_with("`gh`") {
            b.drafts.share_pr(&b.main, BOTH).map(drop)
        } else {
            b.drafts.share(&b.main, BOTH)
        };
        let why = refused.unwrap_err();
        assert!(why.contains(says), "{what}: {why}");
        assert_eq!(b.status(), status, "{what}");
        let now = fs::read(b.root().join(".git/info/exclude")).unwrap();
        assert_eq!(now, exclude, "{what}");
        assert!(b.shown().2, "{what}");
    }
    // One that plotkeeper did not hide is still asked about.
    let b = bench();
    write(&b.team(), &named("Found"));
    write(&b.root().join(".github/workflows"), "a file\n");
    b.drafts.share(&b.main, BOTH).unwrap_err();
    assert_eq!(b.state().root_map, Some(RootMap::Found));
    // One that nothing refuses shows it to Git.
    let b = bench();
    write(&b.team(), &named("Hidden"));
    write(&b.root().join(".git/info/exclude"), LINES);
    b.drafts.share(&b.main, NOTHING).unwrap();
    assert_eq!(b.status(), "?? system-map.json");
}

#[test]
fn an_edit_after_a_share_that_stopped_asks_about_the_file_it_left() {
    for answer in [RootAnswer::Take, RootAnswer::Leave] {
        let b = bench();
        write(&b.place(), &named("Mine"));
        let broken = Broken {
            at: "not removed",
            stops: true,
        };
        let stopping = drafts(&b.data, b.bin.path(), Some(Box::new(broken)));
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            stopping.share(&b.main, NOTHING)
        }));
        assert!(ended.is_err());
        assert_eq!(b.state().root_map, None, "the two are the same");
        rename(&b, "Edited");
        assert_eq!(b.state().root_map, Some(RootMap::Differs), "{answer:?}");
        b.drafts.root_answer(&b.main, answer).unwrap();
        let state = b.state();
        assert_eq!((state.root_map, state.personal), (None, true), "{answer:?}");
        let taken = state.source.unwrap() == named("Mine");
        assert_eq!(taken, answer == RootAnswer::Take, "{answer:?}");
    }
}

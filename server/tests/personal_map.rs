//! A Personal map in the repository's Git folder (ADR 0006): its save, which map shows, and what Git sees of it.
//! A restart with the last review already in the draft needs no agent.
mod broken_checkout;
mod common;
mod isolated_home;
use broken_checkout::Broken;
use common::{NoPage, Told, map_named, open_app, write};
use serde_json::{Value, json};
use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use studio_server::{
    App, api,
    map_draft::{CheckoutIo, Config, MapDrafts, Save},
    personal_map::Which,
    runner::{self, Runner},
};
use studio_test_support::git;

/// Where a Personal map is in the repository at `root`.
fn place(root: &Path) -> PathBuf {
    root.join(".git/plotkeeper/system-map.json")
}

/// A map whose one part, which owns `app/`, is named `name`.
fn named(name: &str) -> String {
    map_named(name, &json!({})).to_string()
}

#[test]
fn a_personal_map_shows_until_the_teams_is_chosen_in_every_worktree() {
    let sources = ["default-branch", "checkout", "pending-pr", "nothing"];
    for (personal, team) in [true, false]
        .into_iter()
        .flat_map(|personal| sources.map(|team| (personal, team)))
    {
        isolated_home::set();
        let o = studio_test_support::origin();
        let main = studio_workbench::main_checkout(&o.main).unwrap();
        let linked = o.main.with_file_name("linked");
        // Relative: Git on Windows makes no worktree at a verbatim path, which `o.main` is there.
        let add = ["worktree", "add", "-q", "--detach", "../linked"];
        git(&o.main, &add);
        match team {
            "default-branch" => {
                write(&o.seed.join("system-map.json"), &named(team));
                git(&o.seed, &["add", "system-map.json"]);
                git(&o.seed, &["commit", "-qm", "map"]);
                git(&o.seed, &["push", "-q", "origin", "HEAD"]);
                git(&o.main, &["fetch", "-q", "origin"]);
            }
            // Added, not committed: one Git doesn't track is not the team's beside a Personal map.
            "checkout" => {
                write(&o.main.join("system-map.json"), &named(team));
                git(&o.main, &["add", "system-map.json"]);
            }
            "pending-pr" => write(
                &studio_server::map::pending_file(&main).unwrap(),
                &json!({"number": 12, "branch": "first-map/1", "map": named(team)}).to_string(),
            ),
            _ => {}
        }
        if personal {
            write(&place(&o.main), &named("mine"));
        }
        let data = tempfile::tempdir().unwrap();
        let app = Arc::new(open_app(data.path()));
        // No choice yet, then the team's, then back.
        for chosen in [None, Some("team"), Some("mine")] {
            if let Some(which) = chosen {
                let args = json!({"project": main, "which": which});
                let kept = api::call(&app, &NoPage, "map_show", args);
                assert!(kept.is_ok(), "{which}: {kept:?}");
            }
            // The choice is between two maps: the one there is shows whatever was chosen.
            let mine = personal && (chosen != Some("team") || team == "nothing");
            let name = if mine { "mine" } else { team };
            let from = match (mine, team) {
                (true, _) => json!("checkout"),
                (false, "nothing") => Value::Null,
                (false, team) => json!(team),
            };
            let other = match (personal && team != "nothing", mine) {
                (true, true) => json!("team"),
                (true, false) => json!("mine"),
                (false, _) => Value::Null,
            };
            for folder in [&o.main, &linked] {
                let row = format!(
                    "personal {personal}, {team}, {chosen:?}, {}",
                    folder.display()
                );
                let args = json!({"project": folder.display().to_string(), "fetch": false});
                let state = api::call(&app, &NoPage, "map_state", args).unwrap();
                assert_eq!(state["from"], from, "{row}");
                assert_eq!(state["personal"], mine, "{row}");
                assert_eq!(state["other_map"], other, "{row}");
                let text = (name != "nothing").then(|| named(name));
                assert_eq!(state["source"], json!(text), "{row}");
            }
        }
    }
}

struct Ready {
    _repo: tempfile::TempDir,
    main: String,
    file: PathBuf,
    data: PathBuf,
    runner: Arc<Runner>,
    drafts: Arc<MapDrafts>,
}

fn ready() -> Ready {
    isolated_home::set();
    let (repo, _) = studio_test_support::repo();
    // Match MapDrafts::start and view. On Windows canonicalize() adds a \\?\ prefix Git omits.
    let main = studio_workbench::main_checkout(repo.path()).unwrap();
    let data = studio_hook::data_dir(&std::env::home_dir().unwrap());
    let runner = Runner::new(runner::Config::beside(&data.join("events")));
    let drafts = MapDrafts::new(Config::in_data(&data), &runner);
    let file = studio_server::map::pending_file(&main)
        .unwrap()
        .with_extension("")
        .with_extension("json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let map = json!({"version":2,"actors":[],"links":[],"ignored":[],"laws":[],
        "parts":[{"id":"app","name":"App","caption":"App","purpose":"Runs.","paths":["app/"],"tier":"core","holds":[]}]});
    fs::write(
        &file,
        json!({"project":main,"head":"HEAD","version":1,"skeleton":map.to_string(),
        "groups":[{"parts":["app"],"state":"done"}]})
        .to_string(),
    )
    .unwrap();
    Ready {
        _repo: repo,
        main,
        file,
        data,
        runner,
        drafts,
    }
}

/// A checkout that fails `0`'s step once. `2` is the draft's file, which "cleanup" holds so it can be neither deleted nor rewritten.
struct Fault(&'static str, AtomicBool, PathBuf);

impl Fault {
    fn new(op: &'static str, draft: &Path) -> Box<Fault> {
        Box::new(Fault(op, AtomicBool::new(false), draft.to_path_buf()))
    }

    fn fails(&self, op: &str) -> bool {
        self.0 == op && !self.1.swap(true, Ordering::SeqCst)
    }
}

impl CheckoutIo for Fault {
    fn write(&self, file: &mut fs::File, bytes: &[u8]) -> io::Result<()> {
        if self.fails("write") {
            return Err(io::Error::other("disk full"));
        }
        io::Write::write_all(file, bytes)
    }
    fn sync(&self, file: &fs::File) -> io::Result<()> {
        if self.fails("sync") {
            return Err(io::Error::other("sync failed"));
        }
        file.sync_all()
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        if self.fails("read") {
            return Ok(b"different".to_vec());
        }
        if self.fails("cleanup") {
            // Neither unlink nor marking the draft saved can succeed at this path.
            fs::rename(&self.2, self.2.with_extension("held"))?;
            fs::create_dir(&self.2)?;
        }
        fs::read(path)
    }
}

const ENTRY: &str =
    "# plotkeeper: Personal map (Track with Git removes these two lines)\n/system-map.json\n";

fn exclude_file(root: &Path) -> PathBuf {
    root.join(git(root, &["rev-parse", "--git-path", "info/exclude"]))
}

/// The map `b` saved moved to where an earlier version kept it: at the root, hidden by the two lines in Git's exclude file.
fn saved_by_an_earlier_version(b: &Ready) -> PathBuf {
    let root = Path::new(&b.main);
    let path = root.join("system-map.json");
    fs::rename(place(root), &path).unwrap();
    write(&exclude_file(root), ENTRY);
    path
}

#[test]
fn git_never_names_a_personal_map_and_nothing_git_does_removes_it() {
    for ignored in [None, Some("!*.json\n"), Some("!/system-map.json\n")] {
        let b = ready();
        let root = PathBuf::from(&b.main);
        write(&root.join("app/main.rs"), "fn main() {}\n");
        if let Some(lines) = ignored {
            write(&root.join(".gitignore"), lines);
        }
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-qm", "code"]);
        let exclude = fs::read(exclude_file(&root)).ok();
        // A restart with the build ready saves it.
        b.drafts.pick_up();
        assert_eq!(
            b.drafts.view(&b.main).unwrap().save,
            Some(Save::Saved {
                exclude_failed: false
            })
        );
        assert!(!b.file.exists());
        let saved = fs::read_to_string(place(&root)).unwrap();
        assert_eq!(fs::read(exclude_file(&root)).ok(), exclude);
        let unseen = |after: &str| {
            let state = git(&root, &["status", "--porcelain", "--ignored"]);
            assert!(
                !state.contains("system-map"),
                "{ignored:?}, {after}: {state}"
            );
            let held = git(&root, &["ls-tree", "-r", "--name-only", "HEAD"]);
            assert!(!held.contains("system-map"), "{ignored:?}, {after}: {held}");
        };
        unseen("the save");
        write(&root.join("app/main.rs"), "fn main() { run() }\n");
        for args in [
            &["add", "-A"][..],
            &["add", "-f", "."],
            &["commit", "-qam", "all"],
        ] {
            git(&root, args);
            unseen(args[0]);
        }
        write(&root.join("app/new.rs"), "\n");
        for args in [
            &["stash", "-u", "-q"][..],
            &["clean", "-fdxq"],
            &["gc", "-q", "--prune=now"],
        ] {
            git(&root, args);
            let shown = studio_server::map::read_shown(&root);
            assert_eq!(
                shown.source.as_ref(),
                Some(&saved),
                "{ignored:?}, {}",
                args[0]
            );
            assert!(shown.personal, "{ignored:?}, {}", args[0]);
        }
        let moved = b.data.join("moved");
        fs::rename(&root, &moved).unwrap();
        let shown = studio_server::map::read_shown(&moved);
        assert_eq!(shown.source.as_ref(), Some(&saved), "{ignored:?}");
        assert!(shown.personal);
        // Back, for the temporary folder to delete.
        fs::rename(&moved, &root).unwrap();
    }
}

#[test]
fn a_save_an_earlier_version_left_unverified_ends_at_the_root() {
    let b = ready();
    let root = Path::new(&b.main);
    let map = named("App");
    // Written, then stopped before its backup: the draft holds the bytes, and that the exclude lines are there.
    let mut draft: Value = serde_json::from_slice(&fs::read(&b.file).unwrap()).unwrap();
    draft["published"] = json!([map, false]);
    draft["save"] = json!({"state": "saving"});
    fs::write(&b.file, draft.to_string()).unwrap();
    fs::write(root.join("system-map.json"), &map).unwrap();
    write(&exclude_file(root), ENTRY);
    b.drafts.pick_up();
    let view = b.drafts.view(&b.main).unwrap();
    assert!(matches!(view.save, Some(Save::Saved { .. })), "{view:?}");
    assert!(!b.file.exists());
    assert!(!place(root).exists());
    let shown = studio_server::map::read_shown(root);
    assert_eq!((shown.source, shown.personal), (Some(map), true));
}

#[test]
fn failed_write_sync_read_back_or_backup_keeps_the_build_until_retry() {
    for case in [
        "cleanup",
        "write",
        "sync",
        "read",
        "edited",
        "backup",
        // Unix only: making a link on Windows needs a right the test may not have.
        #[cfg(unix)]
        "linked",
    ] {
        let b = ready();
        let folder = Path::new(&b.main).join(".git/plotkeeper");
        #[cfg(unix)]
        if case == "linked" {
            fs::create_dir(b.data.join("elsewhere")).unwrap();
            std::os::unix::fs::symlink(b.data.join("elsewhere"), &folder).unwrap();
        }
        let backup = b.file.with_extension("backup.json");
        if case == "backup" {
            fs::create_dir(&backup).unwrap();
        }
        let drafts = MapDrafts::with_checkout(
            Config::in_data(&b.data),
            &b.runner,
            Fault::new(if case == "edited" { "read" } else { case }, &b.file),
        );
        drafts.pick_up();
        let root = Path::new(&b.main);
        if case == "cleanup" {
            assert!(backup.is_file());
            assert!(matches!(
                drafts.view(&b.main).map(|v| v.save),
                Some(Some(Save::Saved { .. }))
            ));
            // The draft left on disk marked saved, after a restart: no build in progress, and it goes when seen.
            fs::remove_dir(&b.file).unwrap();
            let mut left: serde_json::Value =
                serde_json::from_slice(&fs::read(b.file.with_extension("held")).unwrap()).unwrap();
            left["save"] = json!({"state": "saved", "exclude_failed": false});
            fs::write(&b.file, left.to_string()).unwrap();
            let restarted = MapDrafts::new(Config::in_data(&b.data), &b.runner);
            let shown = studio_server::map::read_shown(root).source.unwrap();
            restarted.start_over(&b.main, &shown).unwrap();
            assert!(!b.file.exists());
            continue;
        }
        let view = drafts.view(&b.main).unwrap();
        // Plain words and what to do; the technical error goes to the log.
        let linked = format!(
            "{} is a symbolic link: plotkeeper keeps your map only in a plain file there, so remove the link first",
            folder.display()
        );
        let why = match case {
            "linked" => linked.as_str(),
            "read" | "edited" => {
                "The saved map read back differently, so it may not have reached the disk. Try again."
            }
            "backup" => {
                "plotkeeper could not save its backup copy of the map. Check that its data folder is writable and the disk has free space, then try again."
            }
            _ => {
                "Could not write system-map.json. Check the folder permissions and available disk space, then try again."
            }
        };
        assert_eq!(view.save, Some(Save::Failed { why: why.into() }), "{case}");
        assert!(b.file.exists());
        let path = place(root);
        assert_eq!(path.exists(), matches!(case, "read" | "edited" | "backup"));
        if case == "linked" {
            assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
            fs::remove_file(&folder).unwrap();
        }
        if path.exists() {
            assert!(drafts.keep(&b.main, "app").is_err(), "{case}");
        }
        if case == "backup" {
            fs::remove_dir(&backup).unwrap();
        }
        if case == "edited" {
            // Edited before Retry: the file may be the person's now, so the build ends as when a map appears, and it stays.
            let edited = fs::read_to_string(&path).unwrap().replace("Runs.", "Mine.");
            fs::write(&path, &edited).unwrap();
            // A page reads the view on each notice, the Retry's own included: the reply still says so.
            let (main, page) = (b.main.clone(), Arc::downgrade(&drafts));
            drafts.on_change(move |_| drop(page.upgrade().map(|drafts| drafts.view(&main))));
            let ended = drafts.retry_save(&b.main).unwrap();
            assert_eq!(ended.save, Some(Save::Appeared));
            assert_eq!(fs::read_to_string(&path).unwrap(), edited);
            assert!(!b.file.exists());
            continue;
        }
        let saved = drafts.retry_save(&b.main).unwrap();
        assert_eq!(
            saved.save,
            Some(Save::Saved {
                exclude_failed: false
            }),
            "{case}"
        );
        assert_eq!(fs::read_to_string(path).unwrap(), saved.map);
        assert!(!root.join("system-map.json").exists());
        assert!(backup.exists());
        assert!(!b.file.exists());
    }
}

#[test]
fn ms_per_part_uses_the_last_five_finished_builds_across_projects() {
    let b = ready();
    let estimate =
        || serde_json::to_value(b.drafts.view(&b.main).unwrap()).unwrap()["ms_per_part"].clone();
    assert!(estimate().is_null());
    let log = b.data.join("background-runs.jsonl");
    let mut runs = String::new();
    // Each build starts two seconds before its first end. The last reviewer overlaps it. Its start counts as 2.5 parts.
    for (i, (seconds, parts)) in [
        (47, 4),
        (30, 5),
        (10, 5),
        (50, 5),
        (20, 5),
        (40, 5),
        (200, 5),
    ]
    .into_iter()
    .enumerate()
    {
        let start = 1000 + i * 300;
        for (at, duration_ms) in [(start + 2, 2000), (start + seconds, 1500)] {
            let line = json!({"at":at,"kind":"first-map","id":format!("run-{at}"),"project":format!("project-{i}"),
                "subject":format!("build-{i}"),"duration_ms":duration_ms,"units":(duration_ms == 2000).then_some(parts),"model":"opus","cost":0.5,"outcome":"done","update":i==6});
            writeln!(runs, "{line}").unwrap();
        }
        // The pace after each of the first three builds: the median of 47 s over 6.5, 30 s over 7.5 and 10 s over 7.5.
        if let Some(pace) = [7231, 5615, 4000].get(i) {
            fs::write(&log, &runs).unwrap();
            assert_eq!(estimate(), *pace);
        }
    }
    // The newest batch still has an active draft in another project.
    let other = ready();
    let mut draft: serde_json::Value =
        serde_json::from_slice(&fs::read(&other.file).unwrap()).unwrap();
    draft["batch"] = json!("unfinished");
    fs::write(&other.file, draft.to_string()).unwrap();
    let running = json!({"at":3500,"kind":"first-map","id":"writer","project":other.main,
        "subject":"unfinished","units":1,"duration_ms":90000,"outcome":"done"});
    writeln!(runs, "{running}").unwrap();
    for (id, outcomes) in [
        ("stopped", vec!["cancelled", "done"]),
        ("failed", vec!["failed"]),
        // A failed writer leaves its build out, even after a later success.
        ("retry", vec!["failed", "done"]),
    ] {
        for (n, outcome) in outcomes.into_iter().enumerate() {
            let line = json!({"at":3600+n,"kind":"first-map","id":format!("{id}-{n}"),"project":"other",
                "subject":id,"units":(n==0).then_some(1),"model":"opus","cost":10,"duration_ms":500,"outcome":outcome});
            writeln!(runs, "{line}").unwrap();
        }
    }
    fs::write(log, runs).unwrap();
    assert_eq!(estimate(), 4000);
    let scan = studio_server::map_scan::map_scan(&b.runner, &b.drafts, b.main.clone()).unwrap();
    assert_eq!(serde_json::to_value(scan).unwrap()["ms_per_part"], 4000);
}

#[test]
fn the_marked_pairs_alone_are_removed_and_other_ignores_reported() {
    const MARK: &str = "# plotkeeper: Personal map (Track with Git removes these two lines)";
    // (the exclude file; it after Track with Git; whether the map reads as Personal before; the rule Git names after)
    for (before, after, personal, ignored) in [
        (
            format!("mine\r\n{MARK}\r\n/system-map.json\r\nlast"),
            "mine\r\nlast",
            true,
            None,
        ),
        (format!("{MARK}\n/system-map.json"), "", true, None),
        ("mine\n".into(), "mine\n", false, None),
        (
            "*.json\n!system-map.json\n".into(),
            "*.json\n!system-map.json\n",
            false,
            None,
        ),
        (
            "mine\n/system-map.json\n".into(),
            "mine\n/system-map.json\n",
            false,
            Some("info/exclude:2:/system-map.json"),
        ),
        (
            format!("*.json\n{MARK}\n/system-map.json\n"),
            "*.json\n",
            true,
            Some("info/exclude:1:*.json"),
        ),
        // A pair the person negated, then one plotkeeper appended: every pair goes, and their own lines stay as they are.
        (
            format!(
                "mine\n{MARK}\n/system-map.json\n!/system-map.json\n# my note\n{MARK}\n/system-map.json\n"
            ),
            "mine\n!/system-map.json\n# my note\n",
            true,
            None,
        ),
        // A negated pair alone: Git sees the map, so it is not Personal.
        (
            format!("{MARK}\n/system-map.json\n!/system-map.json\n"),
            "!/system-map.json\n",
            false,
            None,
        ),
    ] {
        let b = ready();
        b.drafts.pick_up();
        saved_by_an_earlier_version(&b);
        let root = Path::new(&b.main);
        let path = exclude_file(root);
        // With no map anywhere they hide nothing, but would hide a file that comes later.
        let away = b.data.join("away.json");
        fs::rename(root.join("system-map.json"), &away).unwrap();
        fs::write(&path, &before).unwrap();
        studio_server::personal_map::move_in(root, &*Fault::new("", &b.file)).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), after, "{before}");
        fs::rename(&away, root.join("system-map.json")).unwrap();
        fs::write(&path, &before).unwrap();
        let shown = studio_server::map::read_shown(root);
        // Before, as after: another rule is named only when it, not a pair, is what Git reads.
        assert_eq!(
            (shown.personal, shown.ignored_by.is_some()),
            (personal, !personal && ignored.is_some()),
            "{before}: {:?}",
            shown.ignored_by
        );
        // The pairs go as after a move that stopped before they did: a Personal map in its place and none at the root.
        let (at_root, to) = (root.join("system-map.json"), place(root));
        fs::rename(&at_root, &to).unwrap();
        studio_server::personal_map::move_in(root, &*Fault::new("", &b.file)).unwrap();
        fs::rename(&to, &at_root).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), after, "{before}");
        let shown = studio_server::map::read_shown(root);
        assert!(!shown.personal);
        if let Some(rule) = ignored {
            assert!(
                shown
                    .ignored_by
                    .as_deref()
                    .is_some_and(|source| source.ends_with(rule)),
                "{:?}",
                shown.ignored_by
            );
        } else {
            assert_eq!(shown.ignored_by, None, "{before}");
        }
        assert_eq!(
            studio_server::map_setup::git_state(&b.main)
                .unwrap()
                .changed,
            ignored.is_none()
        );
    }
}

#[test]
fn restore_offers_the_backup_only_without_a_map_and_never_overwrites() {
    for case in ["missing", "appeared", "default", "unwritten"] {
        let b = ready();
        b.drafts.pick_up();
        let root = Path::new(&b.main);
        let fault = if case == "unwritten" { "write" } else { "" };
        let drafts = MapDrafts::with_checkout(
            Config::in_data(&b.data),
            &b.runner,
            Fault::new(fault, &b.file),
        );
        let map = place(root);
        let original = fs::read(&map).unwrap();
        fs::remove_file(&map).unwrap();
        let shown = || serde_json::to_value(studio_server::map::read_shown(root)).unwrap();
        assert_eq!(shown()["backup"], "available");
        let team = root.join("system-map.json");
        match case {
            "missing" => {
                assert_eq!(
                    drafts.restore_map(&b.main).unwrap(),
                    Save::Saved {
                        exclude_failed: false
                    }
                );
                assert_eq!(fs::read(&map).unwrap(), original);
                assert_eq!(shown()["personal"], true);
            }
            "unwritten" => {
                assert!(drafts.restore_map(&b.main).is_err());
                assert_eq!(shown()["backup"], "available");
            }
            _ => {
                fs::write(&team, "mine").unwrap();
                if case == "default" {
                    git(root, &["add", "system-map.json"]);
                    git(root, &["commit", "-qm", "mine"]);
                    fs::remove_file(&team).unwrap();
                }
                assert!(drafts.restore_map(&b.main).is_err());
            }
        }
        assert_eq!(map.exists(), case == "missing", "{case}");
        let kept = (case == "appeared").then(|| b"mine".to_vec());
        assert_eq!(fs::read(&team).ok(), kept, "{case}");
        assert_eq!(shown()["backup"].is_null(), case != "unwritten", "{case}");
    }
}

#[test]
fn start_over_removes_only_the_shown_map_and_sets_its_backup_aside() {
    // (the case, whether Start over takes the map on screen away)
    for (case, done) in [
        ("personal", true),
        ("its backup is of the map before it", true),
        ("saved by an earlier version", true),
        ("the team's checkout map, chosen", true),
        ("the team's committed map", false),
        ("changed", false),
    ] {
        let b = ready();
        b.drafts.pick_up();
        let root = Path::new(&b.main);
        let mine = place(root);
        let scan = b.file.with_extension("scan.json");
        fs::write(&scan, "my choices").unwrap();
        let saved = fs::read_to_string(&mine).unwrap();
        let team = root.join("system-map.json");
        let path = match case {
            "saved by an earlier version" => saved_by_an_earlier_version(&b),
            "the team's checkout map, chosen" => {
                fs::write(&team, named("Team")).unwrap();
                git(root, &["add", "system-map.json"]);
                show(&b, Which::Team);
                team.clone()
            }
            "the team's committed map" => {
                fs::rename(&mine, &team).unwrap();
                git(root, &["add", "system-map.json"]);
                git(root, &["commit", "-qm", "add map"]);
                team.clone()
            }
            _ => mine.clone(),
        };
        if case == "its backup is of the map before it" {
            // As a map taken in over another leaves it.
            let older = json!({"map": named("Older"), "at": 1}).to_string();
            fs::write(b.file.with_extension("backup.json"), older).unwrap();
        }
        let shown = studio_server::map::read_shown(root).source.unwrap();
        if case == "changed" {
            fs::write(&path, shown.replace("Runs.", "Changed.")).unwrap();
        }
        let result = b.drafts.start_over(&b.main, &shown);
        assert_eq!(result.is_ok(), done, "{case}: {result:?}");
        if case == "changed" {
            let why = "Your map changed. Open it again before starting over.";
            assert_eq!(result, Err(why.into()));
        }
        assert_eq!(fs::read_to_string(scan).unwrap(), "my choices");
        assert_eq!(path.exists(), !done, "{case}");
        let state = studio_server::map::read_shown(root);
        if case == "the team's checkout map, chosen" {
            // The user's own map is untouched, and shows as the only one.
            assert_eq!(state.source.as_ref(), Some(&saved));
            fs::remove_file(&mine).unwrap();
            let state = studio_server::map::read_shown(root);
            assert_eq!(state.backup, Some("available"));
        } else if done {
            assert!(b.drafts.view(&b.main).is_none());
            assert_eq!(state.backup, Some("set-aside"), "{case}");
            b.drafts.restore_map(&b.main).unwrap();
            assert_eq!(studio_server::map::read_shown(root).source.unwrap(), shown);
            assert!(!team.exists(), "{case}");
            fs::remove_file(&mine).unwrap();
            assert_eq!(
                studio_server::map::read_shown(root).backup,
                Some("available")
            );
        }
    }
}

fn show(b: &Ready, which: Which) {
    studio_server::personal_map::map_show(&b.main, which).unwrap();
}

fn rename(b: &Ready, name: &str) {
    studio_server::map_edits::map_edit(
        b.main.clone(),
        studio_server::map_scan::Edit::Rename {
            part: "app".into(),
            name: name.into(),
        },
    )
    .unwrap();
}

#[test]
fn an_edit_goes_to_the_map_on_screen_and_only_a_personal_maps_refreshes_its_backup() {
    let b = ready();
    b.drafts.pick_up();
    let root = Path::new(&b.main);
    let (mine, team) = (place(root), root.join("system-map.json"));
    let kept = || {
        let file = fs::read(b.file.with_extension("backup.json")).unwrap();
        let backup: Value = serde_json::from_slice(&file).unwrap();
        backup["map"].as_str().unwrap().to_string()
    };
    let read = |path: &Path| fs::read_to_string(path).unwrap();
    let saved = read(&mine);
    // The team commits its own map on the default branch: an edit still goes to the user's.
    fs::write(&team, named("Theirs")).unwrap();
    git(root, &["add", "system-map.json"]);
    git(root, &["commit", "-qm", "team map"]);
    rename(&b, "Mine");
    assert!(read(&mine).contains("\"Mine\""));
    assert_eq!(kept(), read(&mine));
    studio_server::map_edits::map_edits_undo(b.main.clone()).unwrap();
    assert_eq!((read(&mine), kept()), (saved.clone(), saved.clone()));
    assert_eq!(read(&team), named("Theirs"));
    // On the team's committed map it is a pending edit, which Write to checkout writes at the root.
    show(&b, Which::Team);
    rename(&b, "Ours");
    assert_eq!(read(&team), named("Theirs"));
    studio_server::map_edits::map_edits_write(b.main.clone()).unwrap();
    assert!(read(&team).contains("\"Ours\""));
    let shown = studio_server::map::read_shown(root);
    assert!(shown.edits.is_some_and(|edits| edits.written));
    // On a team's map no commit holds yet, it rewrites the file at the root.
    git(root, &["rm", "-q", "--cached", "system-map.json"]);
    git(root, &["commit", "-qm", "not yet"]);
    // On a branch that does not track it, the map plotkeeper wrote is none to ask about.
    assert_eq!(studio_server::map::read_shown(root).root_map, None);
    git(root, &["add", "system-map.json"]);
    rename(&b, "Drafted");
    assert!(read(&team).contains("\"Drafted\""));
    assert_eq!((read(&mine), kept()), (saved.clone(), saved));
}

#[test]
fn a_tracked_map_is_never_personal_and_never_refreshes_the_backup() {
    let b = ready();
    b.drafts.pick_up();
    let path = saved_by_an_earlier_version(&b);
    let root = Path::new(&b.main);
    assert!(studio_server::map::read_shown(root).personal);
    let backup = b.file.with_extension("backup.json");
    let kept = fs::read(&backup).unwrap();
    // A branch where the team tracks its own map: Git overwrites the ignored file on checkout.
    let team = fs::read_to_string(&path)
        .unwrap()
        .replace("Runs.", "The team's.");
    git(root, &["checkout", "-qb", "team"]);
    fs::write(&path, team).unwrap();
    git(root, &["add", "-f", "system-map.json"]);
    git(root, &["commit", "-qm", "team map"]);
    let shown = studio_server::map::read_shown(root);
    assert_eq!(shown.from, Some(studio_server::map::ReadFrom::Checkout));
    assert!(!shown.personal);
    rename(&b, "Team");
    assert!(fs::read_to_string(&path).unwrap().contains("Team"));
    assert_eq!(fs::read(&backup).unwrap(), kept);
}

fn map_state(app: &Arc<App>, folder: &Path) -> Value {
    let args = json!({"project": folder.display().to_string(), "fetch": false});
    api::call(app, &NoPage, "map_state", args).unwrap()
}

fn modified(path: &Path) -> std::time::SystemTime {
    fs::metadata(path).unwrap().modified().unwrap()
}

/// `map` at the root of `b`, as an earlier version kept it: hidden among the user's own lines, last changed in 2025. The exclude file
/// without plotkeeper's two lines, and when the map changed.
fn hidden_at_the_root(b: &Ready, map: &str) -> (Vec<u8>, std::time::SystemTime) {
    b.drafts.pick_up();
    let root = Path::new(&b.main);
    let path = saved_by_an_earlier_version(b);
    fs::remove_dir(place(root).parent().unwrap()).unwrap();
    fs::write(&path, map).unwrap();
    let at = std::time::UNIX_EPOCH + std::time::Duration::new(1_750_000_000, 123_456_700);
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(at).unwrap();
    let (before, after) = (&b"# mine\r\n*.log\n\xff\n"[..], &b"last"[..]);
    let lines = [before, ENTRY.as_bytes(), after].concat();
    fs::write(exclude_file(root), lines).unwrap();
    ([before, after].concat(), at)
}

#[test]
fn an_earlier_versions_map_moves_whole_whatever_stopped_the_move_before() {
    // (where the first move went wrong, whether plotkeeper stopped there or the step failed)
    for (at, stops) in [
        ("nowhere", false),
        ("half copied", true),
        ("copied", true),
        ("synced", true),
        ("in its place", true),
        ("read back", true),
        ("removed", true),
        ("half copied", false),
        ("synced", false),
        ("in its place", false),
        ("reads back differently", false),
        ("not removed", false),
        ("no backup", false),
    ] {
        let row = format!("{at}, {}", if stops { "stopped" } else { "failed" });
        let b = ready();
        let root = Path::new(&b.main);
        let map = named("Moved");
        let (exclude, changed) = hidden_at_the_root(&b, &map);
        let lines = fs::read(exclude_file(root)).unwrap();
        let (old, new) = (root.join("system-map.json"), place(root));
        // Edited by hand since the last save, so the backup is of an older text.
        let backup = b.file.with_extension("backup.json");
        fs::remove_file(&backup).unwrap();
        if at == "no backup" {
            fs::create_dir(&backup).unwrap();
        }
        if at != "nowhere" {
            let broken = Broken { at, stops };
            let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                studio_server::personal_map::move_in(root, &broken)
            }));
            match ended {
                Ok(moved) => assert!(!stops && moved.is_err(), "{row}: {moved:?}"),
                Err(_) => assert!(stops, "{row}"),
            }
            let whole: Vec<_> = [&old, &new].into_iter().filter(|p| p.exists()).collect();
            assert!(!whole.is_empty(), "{row}: no copy is left");
            for copy in whole {
                assert_eq!(fs::read_to_string(copy).unwrap(), map, "{row}");
                assert_eq!(modified(copy), changed, "{row}");
            }
            if !stops {
                assert!(old.exists() && !new.exists(), "{row}");
                assert_eq!(fs::read(exclude_file(root)).unwrap(), lines, "{row}");
            }
            let shown = serde_json::to_value(studio_server::map::read_shown(root)).unwrap();
            assert_eq!(shown["source"], map, "{row}");
            assert_eq!(shown["personal"], true, "{row}");
            assert_eq!(shown["root_map"], Value::Null, "{row}");
            assert!(stops || shown["moved"] == false, "{row}");
        }
        if at == "no backup" {
            fs::remove_dir(&backup).unwrap();
        }
        let data = tempfile::tempdir().unwrap();
        let app = Arc::new(open_app(data.path()));
        for seen in [false, false, true] {
            if seen {
                api::call(&app, &NoPage, "map_moved_seen", json!({"project": b.main})).unwrap();
            }
            let state = map_state(&app, root);
            assert_eq!(state["source"], map, "{row}");
            assert_eq!(state["personal"], true, "{row}");
            assert_eq!(state["moved"], !seen, "{row}");
            assert_eq!(state["root_map"], Value::Null, "{row}");
            assert_eq!(state["other_map"], Value::Null, "{row}");
        }
        assert_eq!(fs::read_to_string(&new).unwrap(), map, "{row}");
        assert_eq!(modified(&new), changed, "{row}");
        assert!(!old.exists(), "{row}");
        assert_eq!(fs::read(exclude_file(root)).unwrap(), exclude, "{row}");
        let folder = fs::read_dir(new.parent().unwrap()).unwrap();
        assert_eq!(folder.count(), 1, "{row}: a copy was left beside the map");
        // What an older plotkeeper's Restore your map reads: these fields, and a text that is the map as it was.
        let kept: Value = serde_json::from_slice(&fs::read(&backup).unwrap()).unwrap();
        assert_eq!(kept["map"], map, "{row}");
        assert!(
            kept["at"].is_u64() && kept.get("set_aside").is_none(),
            "{row}"
        );
    }
}

#[test]
fn a_map_at_the_root_that_is_not_plotkeepers_to_move_stays_and_is_asked_about() {
    const PAIR_THEN_NEGATED: &str = "# plotkeeper: Personal map (Track with Git removes these two lines)\n/system-map.json\n!/system-map.json\n";
    // (the root's map; the exclude file; the root's .gitignore; the Personal map; `root_map`; `other_map`)
    let rows = [
        ("tracked", ENTRY, "", None, Value::Null, Value::Null),
        // Unix only: making a link on Windows needs a right the test may not have.
        #[cfg(unix)]
        ("a link", ENTRY, "", None, Value::Null, Value::Null),
        ("untracked", "", "*.json\n", None, Value::Null, Value::Null),
        (
            "untracked",
            ENTRY,
            "*.json\n",
            None,
            Value::Null,
            Value::Null,
        ),
        ("untracked", "", "", None, json!("found"), Value::Null),
        (
            "untracked",
            PAIR_THEN_NEGATED,
            "",
            None,
            json!("found"),
            Value::Null,
        ),
        ("half a file", "", "", None, Value::Null, Value::Null),
        (
            "untracked",
            ENTRY,
            "",
            Some("Mine"),
            json!("differs"),
            Value::Null,
        ),
        (
            "untracked",
            "",
            "",
            Some("Mine"),
            json!("differs"),
            Value::Null,
        ),
        ("untracked", "", "", Some("Root"), Value::Null, Value::Null),
        ("tracked", "", "", Some("Mine"), Value::Null, json!("team")),
    ];
    for (at_root, exclude, ignore, mine, asked, other) in rows {
        let row = format!("{at_root}, {exclude:?}, {ignore:?}, {mine:?}");
        let b = ready();
        fs::remove_file(&b.file).unwrap();
        let root = Path::new(&b.main);
        let path = root.join("system-map.json");
        match at_root {
            #[cfg(unix)]
            "a link" => {
                write(&b.data.join("elsewhere.json"), &named("Root"));
                std::os::unix::fs::symlink(b.data.join("elsewhere.json"), &path).unwrap();
            }
            "half a file" => write(&path, "{\"version\": 2, \"par"),
            _ => write(&path, &named("Root")),
        }
        if at_root == "tracked" {
            git(root, &["add", "system-map.json"]);
        }
        write(&exclude_file(root), exclude);
        write(&root.join(".gitignore"), ignore);
        if let Some(mine) = mine {
            write(&place(root), &named(mine));
        }
        let files = || [&path, &place(root), &exclude_file(root)].map(|file| fs::read(file).ok());
        let before = files();
        let data = tempfile::tempdir().unwrap();
        let app = Arc::new(open_app(data.path()));
        for _ in 0..2 {
            let state = map_state(&app, root);
            assert_eq!(state["root_map"], asked, "{row}");
            assert_eq!(state["other_map"], other, "{row}");
            assert_eq!(state["moved"], false, "{row}");
            assert_eq!(files(), before, "{row}");
            assert_eq!(path.is_symlink(), at_root == "a link", "{row}");
        }
    }
}

#[test]
fn a_map_at_the_root_the_user_answered_for_is_asked_about_again_once_it_changes() {
    let b = ready();
    fs::remove_file(&b.file).unwrap();
    let root = Path::new(&b.main);
    let path = root.join("system-map.json");
    let asked = || serde_json::to_value(studio_server::map::read_shown(root)).unwrap();
    let map = r#"{"version":2,"actors":[],"links":[],"ignored":[],"laws":[],"parts":[]}"#;
    write(&path, map);
    assert_eq!(asked()["root_map"], "found");
    let answers = b.file.with_extension("shown.json");
    // FNV-1a of the text, as an answer is kept on the disk.
    write(&answers, r#"{"answered":["3d1084eff13faa17"]}"#);
    assert_eq!(asked()["root_map"], Value::Null);
    write(&path, &named("Edited"));
    assert_eq!(asked()["root_map"], "found");
    write(&path, map);
    assert_eq!(asked()["root_map"], Value::Null);
    // The other choices kept there leave the answer.
    show(&b, Which::Team);
    studio_server::personal_map::map_moved_seen(b.main.clone()).unwrap();
    assert_eq!(asked()["root_map"], Value::Null);
    // The frozen file reads with its answer and that the map moved, and keeps every other field when it is written again.
    let frozen = include_str!("../../understanding/tests/fixtures/stored/map-shown-v1/shown.json");
    write(&answers, frozen);
    assert_eq!(asked()["root_map"], Value::Null);
    write(&place(root), map);
    let mut kept: Value = serde_json::from_str(frozen).unwrap();
    assert_eq!(asked()["moved"], kept["moved"]);
    studio_server::personal_map::map_moved_seen(b.main.clone()).unwrap();
    kept["moved"] = json!(false);
    let now: Value = serde_json::from_slice(&fs::read(&answers).unwrap()).unwrap();
    assert_eq!(now, kept);
}

#[test]
fn reads_that_meet_at_the_move_all_show_the_map() {
    let b = ready();
    let root = Path::new(&b.main).to_path_buf();
    let map = named("Moved");
    let (exclude, _) = hidden_at_the_root(&b, &map);
    write(&root.join("app/main.rs"), "\n");
    let linked = b.data.join("linked");
    let folder = linked.display().to_string();
    git(&root, &["worktree", "add", "-q", "--detach", &folder]);
    let hidden = fs::read(exclude_file(&root)).unwrap();
    let data = tempfile::tempdir().unwrap();
    let app = Arc::new(open_app(data.path()));
    let (old, new) = (root.join("system-map.json"), place(&root));
    // An open from the linked worktree alone moves the main checkout's.
    assert_eq!(map_state(&app, &linked)["moved"], true);
    assert!(new.exists() && !old.exists());
    for _ in 0..10 {
        fs::rename(&new, &old).unwrap();
        fs::write(exclude_file(&root), &hidden).unwrap();
        let start = std::sync::Barrier::new(5);
        std::thread::scope(|threads| {
            for folder in [&root, &linked, &root, &linked] {
                threads.spawn(|| {
                    start.wait();
                    let state = map_state(&app, folder);
                    assert_eq!(state["source"], map);
                    assert_eq!(
                        (&state["personal"], &state["moved"]),
                        (&json!(true), &json!(true))
                    );
                });
            }
            // A read that is no open, such as a session's placement, moves nothing and still finds the map at any moment.
            threads.spawn(|| {
                start.wait();
                for _ in 0..20 {
                    let shown = studio_server::map::read_map(&root);
                    assert_eq!(shown.source.as_ref(), Some(&map));
                }
            });
        });
        assert_eq!(fs::read_to_string(&new).unwrap(), map);
        assert!(!old.exists());
        assert_eq!(fs::read(exclude_file(&root)).unwrap(), exclude);
    }
}

/// The backup that Restore your map reads.
fn kept(b: &Ready) -> String {
    let file = fs::read(b.file.with_extension("backup.json")).unwrap();
    let backup: Value = serde_json::from_slice(&file).unwrap();
    backup["map"].as_str().unwrap().into()
}

/// The map Start over removed, once another backup took its place.
fn set_aside(b: &Ready) -> Option<String> {
    let file = fs::read(b.file.with_extension("set-aside.json")).ok()?;
    let copy: Value = serde_json::from_slice(&file).unwrap();
    Some(copy["map"].as_str().unwrap().into())
}

#[test]
fn start_over_beside_an_older_hidden_map_keeps_both_and_asks() {
    for answered in [false, true] {
        let row = format!("answered before {answered}");
        let b = ready();
        b.drafts.pick_up();
        rename(&b, "Mine");
        let root = Path::new(&b.main);
        let old = root.join("system-map.json");
        write(&old, &named("Old"));
        write(&exclude_file(root), ENTRY);
        // Over the folder that holds the backup, as plotkeeper is.
        let app = Arc::new(open_app(&b.data));
        let answer = |answer: &str| {
            let args = json!({"project": b.main, "answer": answer});
            api::call(&app, &NoPage, "map_root_answer", args).unwrap();
        };
        assert_eq!(map_state(&app, root)["root_map"], "differs", "{row}");
        if answered {
            answer("leave");
        }
        let mine = fs::read_to_string(place(root)).unwrap();
        for _ in 0..2 {
            b.drafts.start_over(&b.main, &mine).unwrap();
            for _ in 0..3 {
                let state = map_state(&app, root);
                assert_eq!(state["source"], Value::Null, "{row}");
                assert_eq!(state["backup"], "set-aside", "{row}");
                assert_eq!(state["moved"], false, "{row}");
                let asked = (!answered).then_some("found");
                assert_eq!(state["root_map"], json!(asked), "{row}");
                assert_eq!(kept(&b), mine, "{row}");
                assert_eq!(fs::read_to_string(&old).unwrap(), named("Old"), "{row}");
                assert_eq!(git(root, &["status", "--porcelain"]), "", "{row}");
            }
            b.drafts.restore_map(&b.main).unwrap();
            assert_eq!(map_state(&app, root)["source"], mine, "{row}");
            assert_eq!(fs::read_to_string(&old).unwrap(), named("Old"), "{row}");
        }
        b.drafts.start_over(&b.main, &mine).unwrap();
        answer("take");
        let state = map_state(&app, root);
        assert_eq!(
            (&state["source"], &state["personal"]),
            (&json!(named("Old")), &json!(true)),
            "{row}"
        );
        assert!(!old.exists(), "{row}");
        assert_eq!(kept(&b), named("Old"), "{row}");
        assert_eq!(set_aside(&b), Some(mine), "{row}");
    }
}

#[test]
fn a_map_start_over_removed_is_kept_when_another_backup_takes_its_place() {
    let b = ready();
    b.drafts.pick_up();
    let root = Path::new(&b.main);
    let new_map = |name: &str| write(&place(root), &named(name));
    let start_over = |name: &str| b.drafts.start_over(&b.main, &named(name)).unwrap();
    new_map("First");
    start_over("First");
    assert_eq!((kept(&b), set_aside(&b)), (named("First"), None));
    // The same text again is no other map.
    b.drafts.restore_map(&b.main).unwrap();
    assert_eq!(set_aside(&b), None);
    start_over("First");
    // A new map, then an edit of it.
    new_map("Second");
    rename(&b, "Third");
    assert_eq!(set_aside(&b), Some(named("First")));
    rename(&b, "Fourth");
    assert_eq!(set_aside(&b), Some(named("First")));
    // The newest one wins, also when Start over follows Start over.
    let fourth = fs::read_to_string(place(root)).unwrap();
    b.drafts.start_over(&b.main, &fourth).unwrap();
    new_map("Fifth");
    start_over("Fifth");
    assert_eq!((kept(&b), set_aside(&b)), (named("Fifth"), Some(fourth)));
}

#[test]
fn a_map_written_at_the_root_after_start_over_is_no_leftover() {
    // Whether the backup says so by 0.13.0, which kept no word of what it left, or by this build, which left another map there.
    for by_this_build in [false, true] {
        let b = ready();
        b.drafts.pick_up();
        let root = Path::new(&b.main);
        let old = root.join("system-map.json");
        write(&place(root), &named("Mine"));
        if by_this_build {
            write(&old, &named("Old"));
            write(&exclude_file(root), ENTRY);
        }
        b.drafts.start_over(&b.main, &named("Mine")).unwrap();
        // By an agent, where the two lines still hide it.
        write(&old, &named("Agent"));
        write(&exclude_file(root), ENTRY);
        let app = Arc::new(open_app(&b.data));
        let state = map_state(&app, root);
        assert_eq!(
            (&state["source"], &state["personal"], &state["moved"]),
            (&json!(named("Agent")), &json!(true), &json!(true)),
            "{by_this_build}"
        );
        assert!(!old.exists(), "{by_this_build}");
        assert_eq!(kept(&b), named("Agent"), "{by_this_build}");
        assert_eq!(set_aside(&b), Some(named("Mine")), "{by_this_build}");
    }
}

#[test]
fn a_hidden_map_that_cannot_move_is_the_personal_one_to_every_command() {
    let b = ready();
    let root = Path::new(&b.main);
    hidden_at_the_root(&b, &named("Hidden"));
    // Its folder cannot be made.
    write(&root.join(".git/plotkeeper"), "");
    let app = Arc::new(open_app(&b.data));
    let state = map_state(&app, root);
    assert_eq!(
        (&state["source"], &state["personal"]),
        (&json!(named("Hidden")), &json!(true))
    );
    assert!(studio_server::personal_map::on_screen(root));
    let edit = |which: &str| {
        let edit = json!({ "kind": "rename", "part": "app", "name": "New" });
        let args = json!({ "project": b.main, "which": which, "edit": edit });
        api::call(&app, &NoPage, "map_edit", args)
    };
    edit("team").unwrap_err();
    edit("mine").unwrap();
    assert!(
        map_state(&app, root)["source"]
            .as_str()
            .unwrap()
            .contains("New")
    );
    // Shared where it is, it keeps what belongs to it.
    let (item, why) = ("part:app/purpose", "It is not so.");
    studio_server::map_drift::keep_flag(&b.main, item, "a text", why, None, 1).unwrap();
    let ticks = json!({ "project": b.main, "agent": false, "ci": false });
    api::call(&app, &NoPage, "map_share", ticks).unwrap();
    let state = map_state(&app, root);
    assert_eq!(state["personal"], false);
    assert_eq!(state["drift_flags"].as_array().map(Vec::len), Some(1));
}

#[test]
fn a_team_map_plotkeeper_writes_to_the_root_is_neither_hidden_nor_moved() {
    for by in ["Write to checkout", "a closed PR's map"] {
        let b = ready();
        fs::remove_file(&b.file).unwrap();
        let root = Path::new(&b.main);
        let team = root.join("system-map.json");
        write(&root.join("app/main.rs"), "fn main() {}\n");
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "code"]);
        git(root, &["checkout", "-qb", "feature"]);
        if by == "Write to checkout" {
            git(root, &["checkout", "-q", "-"]);
            write(&team, &named("Team"));
            git(root, &["add", "system-map.json"]);
            git(root, &["commit", "-qm", "map"]);
            git(root, &["checkout", "-q", "feature"]);
        } else {
            let waits = json!({"number": 7, "branch": "map", "closed": true, "map": named("Team")});
            fs::write(b.file.with_extension("pending.json"), waits.to_string()).unwrap();
        }
        // The lines of a map an earlier version hid here, which is gone.
        write(&exclude_file(root), ENTRY);
        if by == "Write to checkout" {
            rename(&b, "Edited");
            studio_server::map_edits::map_edits_write(b.main.clone()).unwrap();
        } else {
            b.drafts.pending_write(&b.main, None).unwrap();
        }
        let status = || git(root, &["status", "--porcelain"]);
        assert_eq!(status(), "?? system-map.json", "{by}");
        let data = tempfile::tempdir().unwrap();
        let app = Arc::new(open_app(data.path()));
        for _ in 0..2 {
            let state = map_state(&app, root);
            assert_eq!(state["personal"], false, "{by}");
            assert_eq!(state["moved"], false, "{by}");
            assert_eq!(status(), "?? system-map.json", "{by}");
            assert!(!place(root).exists(), "{by}");
        }
    }
}

/// Unix only: Windows has no folder mode that keeps a file from being written.
#[cfg(unix)]
#[test]
fn a_write_to_checkout_that_fails_leaves_a_hidden_map_hidden() {
    use std::os::unix::fs::PermissionsExt;
    let b = ready();
    fs::remove_file(&b.file).unwrap();
    let root = Path::new(&b.main);
    let team = root.join("system-map.json");
    git(root, &["checkout", "-qb", "feature"]);
    git(root, &["checkout", "-q", "-"]);
    write(&team, &named("Team"));
    git(root, &["add", "system-map.json"]);
    git(root, &["commit", "-qm", "map"]);
    git(root, &["checkout", "-q", "feature"]);
    write(&team, &named("Hidden"));
    write(&exclude_file(root), ENTRY);
    rename(&b, "Edited");
    let mode = |mode| fs::set_permissions(root, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let written = studio_server::map_edits::map_edits_write(b.main.clone());
    mode(0o755);
    let why = written.unwrap_err();
    assert!(why.contains("could not be written"), "{why}");
    assert_eq!(fs::read_to_string(&team).unwrap(), named("Hidden"));
    assert_eq!(fs::read_to_string(exclude_file(root)).unwrap(), ENTRY);
    assert_eq!(git(root, &["status", "--porcelain"]), "");
}

/// A checkout where another program writes `1` into the file `0` once the move's copy is read back.
struct WrittenMeanwhile(PathBuf, String);

impl CheckoutIo for WrittenMeanwhile {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let back = fs::read(path)?;
        fs::write(&self.0, &self.1)?;
        Ok(back)
    }
}

#[test]
fn a_map_written_while_it_moves_is_not_removed() {
    let b = ready();
    let root = Path::new(&b.main);
    hidden_at_the_root(&b, &named("Moved"));
    let old = root.join("system-map.json");
    let meanwhile = WrittenMeanwhile(old.clone(), named("Meanwhile"));
    let why = studio_server::personal_map::move_in(root, &meanwhile).unwrap_err();
    assert!(why.contains("changed meanwhile"), "{why}");
    assert_eq!(fs::read_to_string(&old).unwrap(), named("Meanwhile"));
}

/// Unix only: making a link on Windows needs a right the test may not have.
#[cfg(unix)]
#[test]
fn a_map_reached_through_a_linked_folder_is_no_personal_map() {
    let b = ready();
    fs::remove_file(&b.file).unwrap();
    let root = Path::new(&b.main);
    write(&b.data.join("elsewhere/system-map.json"), &named("Theirs"));
    std::os::unix::fs::symlink(b.data.join("elsewhere"), root.join(".git/plotkeeper")).unwrap();
    let state = studio_server::map::read_shown(root);
    assert_eq!((state.source, state.personal), (None, false));
}

/// Every file under `folder`, with what it holds.
fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            let holds = fs::read(&path).unwrap();
            found.push((path, holds));
        }
    }
    found.sort();
    found
}

#[test]
fn a_command_of_a_page_that_shows_the_other_map_is_refused_and_every_page_hears_of_a_switch() {
    let b = ready();
    b.drafts.pick_up();
    let root = Path::new(&b.main);
    fs::write(root.join("system-map.json"), named("Theirs")).unwrap();
    git(root, &["add", "system-map.json"]);
    git(root, &["commit", "-qm", "team map"]);
    let data = tempfile::tempdir().unwrap();
    let app = Arc::new(open_app(data.path()));
    let told = Arc::new(Told::default());
    app.events.set(told.clone());
    let call = |name: &str, args: &Value, which: &str| {
        let mut args = args.clone();
        args["project"] = b.main.clone().into();
        args["which"] = which.into();
        api::call(&app, &NoPage, name, args)
    };
    let edit = json!({ "kind": "rename", "part": "app", "name": "New" });
    for (shown, page) in [("mine", "team"), ("team", "mine")] {
        let before = *told.0.lock().unwrap();
        call("map_show", &json!({}), shown).unwrap();
        assert_eq!(*told.0.lock().unwrap(), before + 1, "{shown}");
        let held = || (files(root), files(data.path()), files(&b.data));
        let before = held();
        for (name, args) in [
            ("map_edit", json!({ "edit": edit })),
            ("map_edits_undo", json!({})),
            ("map_edits_discard", json!({})),
            ("map_edits_write", json!({})),
            ("map_edits_pr", json!({})),
            ("map_keep_text", json!({ "part": "app" })),
            ("map_know", json!({ "part": "app", "commits": ["c"] })),
            ("map_update_start", json!({})),
            ("law_draft_start", json!({ "part": "app" })),
            ("law_draft_keep_all", json!({})),
            ("back_a_law", json!({ "law": "app-l" })),
            ("pre_flight_predict", json!({ "text": "Change the app" })),
            ("part_catch_up", json!({ "part": "app" })),
            (
                "micro_world_explore",
                json!({ "subject": { "kind": "flow", "id": "f" } }),
            ),
        ] {
            let refused = call(name, &args, page);
            assert!(
                matches!(&refused, Err(api::Failure::Failed(why)) if why == "This project shows another map now, so nothing was changed. Look at that map and try again."),
                "{name} on {page}: {refused:?}"
            );
        }
        assert_eq!(held(), before, "{shown}");
    }
    // The page that shows the map on screen is heard.
    call("map_edit", &json!({ "edit": edit }), "team").unwrap();
    call("map_edits_undo", &json!({}), "team").unwrap();
}

#[test]
fn a_first_map_after_start_over_carries_no_flag_of_the_map_before_it() {
    let b = ready();
    let draft = fs::read_to_string(&b.file).unwrap();
    b.drafts.pick_up();
    let root = Path::new(&b.main);
    studio_server::map_drift::keep_flag(
        &b.main,
        "part:app/purpose",
        "a text",
        "It is not so.",
        None,
        1,
    )
    .unwrap();
    let data = tempfile::tempdir().unwrap();
    let app = Arc::new(open_app(data.path()));
    let flags = || map_state(&app, root)["drift_flags"].clone();
    assert_eq!(flags().as_array().map(Vec::len), Some(1));
    let shown = studio_server::map::read_shown(root).source.unwrap();
    b.drafts.start_over(&b.main, &shown).unwrap();
    // The new one's own doubt stays.
    let mut draft: Value = serde_json::from_str(&draft).unwrap();
    draft["groups"][0]["text"] = json!({ "app": { "purpose": "Runs it." } });
    fs::write(&b.file, draft.to_string()).unwrap();
    b.drafts.pick_up();
    assert!(place(root).exists());
    assert_eq!(flags(), Value::Null);
    assert_eq!(
        map_state(&app, root)["not_verified"],
        json!({ "app": "Its check did not finish" })
    );
}

//! A Personal map in the repository's Git folder (ADR 0006): its save, which map shows, and what Git sees of it.
//! A restart with the last review already in the draft needs no agent.
mod isolated_home;
use serde_json::{Value, json};
use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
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
use studio_understanding::{CardStore, Effects, FakeWriter, RiskNotes};

struct NoEffects;

impl Effects for NoEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
}

struct NoPage;

impl api::Page for NoPage {
    fn focus(&self, _: bool) {}
}

/// plotkeeper's state over the event log in `dir`, as a start makes it.
fn open_app(dir: &Path) -> Arc<App> {
    let log = dir.join("events.jsonl");
    let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
    let app = App::open_with(
        &log,
        cards,
        notes,
        Arc::new(FakeWriter),
        Arc::new(NoEffects),
    );
    Arc::new(app.unwrap())
}

/// Where a Personal map is in the repository at `root`.
fn place(root: &Path) -> PathBuf {
    root.join(".git/plotkeeper/system-map.json")
}

/// A map whose one part, which owns `app/`, is named `name`.
fn named(name: &str) -> String {
    json!({"version":2,"actors":[],"links":[],"ignored":[],"laws":[],
        "parts":[{"id":"app","name":name,"caption":"App","purpose":"Runs.","paths":["app/"],"tier":"core","holds":[]}]})
    .to_string()
}

/// `text` in the file at `path`, its folder made.
fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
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
        git(
            &o.main,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                linked.to_str().unwrap(),
            ],
        );
        match team {
            "default-branch" => {
                write(&o.seed.join("system-map.json"), &named(team));
                git(&o.seed, &["add", "system-map.json"]);
                git(&o.seed, &["commit", "-qm", "map"]);
                git(&o.seed, &["push", "-q", "origin", "HEAD"]);
                git(&o.main, &["fetch", "-q", "origin"]);
            }
            "checkout" => write(&o.main.join("system-map.json"), &named(team)),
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
        let app = open_app(data.path());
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
fn track_removes_only_the_marked_pairs_and_reports_other_ignores() {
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
        fs::write(&path, &before).unwrap();
        let shown = studio_server::map::read_shown(root);
        // Before, as after: another rule is named only when it, not a pair, is what Git reads.
        assert_eq!(
            (shown.personal, shown.ignored_by.is_some()),
            (personal, !personal && ignored.is_some()),
            "{before}: {:?}",
            shown.ignored_by
        );
        b.drafts.track_map(&b.main).unwrap();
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
        let shown = studio_server::map::read_shown(root).source.unwrap();
        if case == "changed" {
            fs::write(&path, shown.replace("Runs.", "Changed.")).unwrap();
        }
        let result = b.drafts.start_over(&b.main, &shown);
        assert_eq!(result.is_ok(), done, "{case}: {result:?}");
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

#[test]
fn agent_setup_adds_ci_only_for_a_tracked_map_on_github() {
    // The last: a Personal map on screen beside the team's tracked one, which CI could check but the page does not show.
    for (github, tracked, beside) in [
        (true, false, false),
        (true, true, false),
        (false, true, false),
        (true, true, true),
    ] {
        let b = ready();
        b.drafts.pick_up();
        let root = Path::new(&b.main);
        if github {
            git(
                root,
                &[
                    "remote",
                    "add",
                    "origin",
                    "https://github.com/example/repo.git",
                ],
            );
        }
        if tracked {
            let team = root.join("system-map.json");
            fs::copy(place(root), team).unwrap();
            if !beside {
                fs::remove_file(place(root)).unwrap();
            }
            b.drafts.setup_agents(&b.main).unwrap();
            assert!(!root.join(studio_server::map_setup::CI_FILE).exists());
            git(root, &["add", "system-map.json"]);
        }
        for _ in 0..2 {
            let saved = b.drafts.setup_agents(&b.main).unwrap();
            assert!(saved.agent.present);
            assert_eq!(
                fs::read_to_string(root.join(saved.agent.file)).unwrap(),
                saved.agent.preview
            );
            assert_eq!(
                root.join(studio_server::map_setup::CI_FILE).is_file(),
                github && tracked && !beside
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

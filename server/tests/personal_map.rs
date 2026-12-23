//! A restart with the last review already in the draft needs no agent.
mod isolated_home;
use serde_json::json;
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
    map_draft::{CheckoutIo, Config, MapDrafts, Save},
    runner::{self, Runner},
};
use studio_test_support::git;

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

#[test]
fn restart_saves_ready_once_respecting_existing_ignores_and_reporting_exclude_failure() {
    for (case, before, after) in [
        ("new", "mine", format!("mine\n{ENTRY}")),
        ("ignored", "*.json\n", "*.json\n".into()),
        ("already", ENTRY, ENTRY.into()),
        ("blocked", "", "".into()),
    ] {
        let b = ready();
        let root = Path::new(&b.main);
        let path = root.join(git(root, &["rev-parse", "--git-path", "info/exclude"]));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, before).unwrap();
        if case == "blocked" {
            fs::remove_file(&path).unwrap();
            fs::create_dir(&path).unwrap();
        }
        assert!(b.drafts.view(&b.main).unwrap().ready);
        b.drafts.pick_up();
        assert!(
            root.join("system-map.json").is_file(),
            "{case}: {:?}",
            b.drafts.view(&b.main).unwrap().save
        );
        assert!(!b.file.exists());
        assert_eq!(
            b.drafts.view(&b.main).unwrap().save,
            Some(Save::Saved {
                exclude_failed: case == "blocked"
            })
        );
        // A fresh Map view read has no access to the draft store's saved reply.
        let state = serde_json::to_value(studio_server::map::read_shown(root)).unwrap();
        assert_eq!(state["from"], "checkout", "{case}");
        assert_eq!(
            state["personal"],
            matches!(case, "new" | "already"),
            "{case}"
        );
        if case != "blocked" {
            assert_eq!(fs::read_to_string(path).unwrap(), after);
        }
    }
}

#[test]
fn failed_write_sync_read_back_or_backup_keeps_the_build_until_retry() {
    for case in ["cleanup", "write", "sync", "read", "edited", "backup"] {
        let b = ready();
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
        // A write that did not land takes back the exclude pair it added.
        assert_eq!(
            fs::read_to_string(exclude_file(root))
                .unwrap_or_default()
                .contains(ENTRY),
            matches!(case, "read" | "edited" | "backup"),
            "{case}"
        );
        let view = drafts.view(&b.main).unwrap();
        // Plain words and what to do; the technical error goes to the log.
        let why = match case {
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
        let path = Path::new(&b.main).join("system-map.json");
        assert_eq!(path.exists(), matches!(case, "read" | "edited" | "backup"));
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
        assert!(
            fs::read_to_string(exclude_file(root))
                .unwrap()
                .contains(ENTRY)
        );
        assert_eq!(fs::read_to_string(path).unwrap(), saved.map);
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
        let root = Path::new(&b.main);
        let path = root.join(git(root, &["rev-parse", "--git-path", "info/exclude"]));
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
    for case in [
        "missing",
        "appeared",
        "default",
        "unwritten",
        "negated",
        "unexcluded",
    ] {
        let b = ready();
        b.drafts.pick_up();
        let root = Path::new(&b.main);
        let drafts = MapDrafts::with_checkout(
            Config::in_data(&b.data),
            &b.runner,
            Fault::new(
                if matches!(case, "unwritten" | "negated") {
                    "write"
                } else {
                    ""
                },
                &b.file,
            ),
        );
        let map = root.join("system-map.json");
        let original = fs::read(&map).unwrap();
        b.drafts.track_map(&b.main).unwrap();
        fs::remove_file(&map).unwrap();
        let shown = || serde_json::to_value(studio_server::map::read_shown(root)).unwrap();
        assert_eq!(shown()["backup"], "available");
        if case == "unexcluded" {
            // An exclude entry that cannot be written does not refuse Restore, as it does not refuse the save.
            fs::remove_file(exclude_file(root)).unwrap();
            fs::create_dir(exclude_file(root)).unwrap();
            assert_eq!(
                drafts.restore_map(&b.main).unwrap(),
                Save::Saved {
                    exclude_failed: true
                }
            );
            assert_eq!(fs::read(&map).unwrap(), original);
            assert_eq!(shown()["personal"], false);
        } else if case == "negated" {
            // An earlier pair the user negated below: the take-back removes the pair this Restore appended, not that one.
            let before = format!("{ENTRY}!/system-map.json\n");
            fs::write(exclude_file(root), &before).unwrap();
            assert!(drafts.restore_map(&b.main).is_err());
            assert_eq!(fs::read_to_string(exclude_file(root)).unwrap(), before);
            continue;
        } else if case == "unwritten" {
            assert!(drafts.restore_map(&b.main).is_err());
            assert!(!map.exists());
            // The pair this Restore added goes with the write that did not land.
            assert!(
                !fs::read_to_string(exclude_file(root))
                    .unwrap()
                    .contains(ENTRY)
            );
            assert_eq!(shown()["backup"], "available");
            continue;
        } else if case != "missing" {
            fs::write(&map, "mine").unwrap();
            if case == "default" {
                git(root, &["add", "system-map.json"]);
                git(root, &["commit", "-qm", "mine"]);
                fs::remove_file(&map).unwrap();
            }
            assert!(drafts.restore_map(&b.main).is_err());
            assert_eq!(
                fs::read(&map).ok(),
                (case == "appeared").then(|| b"mine".to_vec())
            );
        } else {
            assert_eq!(
                drafts.restore_map(&b.main).unwrap(),
                Save::Saved {
                    exclude_failed: false
                }
            );
            assert_eq!(fs::read(&map).unwrap(), original);
            assert_eq!(shown()["personal"], true);
        }
        assert!(shown()["backup"].is_null());
    }
}

#[test]
fn start_over_removes_only_the_shown_checkout_and_sets_its_backup_aside() {
    for case in ["checkout", "default", "changed"] {
        let b = ready();
        b.drafts.pick_up();
        let root = Path::new(&b.main);
        let path = root.join("system-map.json");
        let scan = b.file.with_extension("scan.json");
        fs::write(&scan, "my choices").unwrap();
        let shown = studio_server::map::read_shown(root).source.unwrap();
        if case == "default" {
            git(root, &["add", "-f", "system-map.json"]);
            git(root, &["commit", "-qm", "add map"]);
        } else if case == "changed" {
            fs::write(&path, shown.replace("Runs.", "Changed.")).unwrap();
        }
        let result = b.drafts.start_over(&b.main, &shown);
        assert_eq!(result.is_ok(), case == "checkout", "{case}: {result:?}");
        assert_eq!(fs::read_to_string(scan).unwrap(), "my choices");
        if case == "checkout" {
            assert!(!path.exists());
            assert!(b.drafts.view(&b.main).is_none());
            let state = studio_server::map::read_shown(root);
            assert_eq!(state.backup, Some("set-aside"));
            b.drafts.restore_map(&b.main).unwrap();
            assert_eq!(studio_server::map::read_shown(root).source.unwrap(), shown);
            fs::remove_file(&path).unwrap();
            assert_eq!(
                studio_server::map::read_shown(root).backup,
                Some("available")
            );
        } else {
            assert!(path.is_file());
        }
    }
}

#[test]
fn agent_setup_adds_ci_only_for_a_tracked_map_on_github() {
    for (github, tracked) in [(true, false), (true, true), (false, true)] {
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
            b.drafts.track_map(&b.main).unwrap();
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
                github && tracked
            );
        }
    }
}

#[test]
fn a_tracked_map_is_never_personal_and_never_refreshes_the_backup() {
    let b = ready();
    b.drafts.pick_up();
    let root = Path::new(&b.main);
    assert!(studio_server::map::read_shown(root).personal);
    let backup = b.file.with_extension("backup.json");
    let kept = fs::read(&backup).unwrap();
    // A branch where the team tracks its own map: Git overwrites the ignored file on checkout.
    let path = root.join("system-map.json");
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
    studio_server::map_edits::map_edit(
        b.main.clone(),
        studio_server::map_scan::Edit::Rename {
            part: "app".into(),
            name: "Team".into(),
        },
    )
    .unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains("Team"));
    assert_eq!(fs::read(&backup).unwrap(), kept);
}

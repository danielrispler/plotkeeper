use super::*;
use studio_test_support::{git, origin, repo};

const MAP: &str = r#"{"version":2,"parts":[],"actors":[],"links":[],"ignored":[],"laws":[]}"#;

#[test]
fn a_gone_folder_gets_no_header_mark_and_its_map_is_not_read() {
    let data = tempfile::tempdir().unwrap();
    let gone = data.path().join("pokedex").display().to_string();
    let file = data.path().join("ci-last.json");
    std::fs::write(
        &file,
        serde_json::json!({ &gone: { "status": "broken", "parts": ["shell"] } }).to_string(),
    )
    .unwrap();
    let cache = crate::ci_laws::CiCache::load(file);
    assert!(cache.broken(&gone));
    assert_eq!(
        map_marks(vec![gone], &cache, &crate::prs::Prs::default()).unwrap(),
        []
    );
}

fn commit_file(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap();
    git(dir, &["add", name]);
    git(dir, &["commit", "-q", "-m", name]);
}

fn head(dir: &Path) -> String {
    git(dir, &["rev-parse", "HEAD"])
}

struct NoPage;

impl crate::api::Page for NoPage {
    fn focus(&self, _: bool) {}
}

/// An app whose log is in `data`.
fn app(data: &Path) -> Arc<crate::App> {
    use studio_understanding::{CardStore, FakeWriter, RiskNotes};
    let log = data.join("events.jsonl");
    let mut app = crate::App::open_with(
        &log,
        Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap())),
        Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap())),
        Arc::new(FakeWriter),
        Arc::new(crate::ServerEffects::default()),
    )
    .unwrap();
    app.briefs = crate::pr_briefs::PrBriefs::new(None);
    Arc::new(app)
}

/// One case of the read order: what each source holds, and what the Map view is told.
struct ReadCase {
    name: &'static str,
    /// `system-map.json` pushed to `origin`'s default branch.
    default: Option<&'static str>,
    /// `system-map.json` written into the main checkout, uncommitted.
    checkout: Option<&'static str>,
    /// A file committed to the checkout's local branch, never pushed: tracked, so `check` sees it.
    tracked: Option<&'static str>,
    /// The accepted map waiting on draft PR #12, in the data folder.
    pending: Option<&'static str>,
    /// The project's folder is a git repository.
    git: bool,
    status: Status,
    from: Option<ReadFrom>,
    /// A word of the note, when one is wanted.
    note: Option<&'static str>,
    /// A word of the first problem of the banner, or none for no banner.
    problem: Option<&'static str>,
}

/// A case with no source holding a map, in a git repository.
const NOTHING: ReadCase = ReadCase {
    name: "",
    default: None,
    checkout: None,
    tracked: None,
    pending: None,
    git: true,
    status: Status::None,
    from: None,
    note: None,
    problem: None,
};

/// The read order's cases (#753's ticket #757): each source alone, each beside a later one, each unreadable, a checkout map failing
/// `check`, none, and a folder in no git repository.
fn read_cases() -> Vec<ReadCase> {
    use ReadFrom::{Checkout, DefaultBranch, PendingPr};
    let read = |name, from| ReadCase {
        name,
        status: Status::Loaded,
        from: Some(from),
        ..NOTHING
    };
    let unread = |name, from| ReadCase {
        name,
        status: Status::Unreadable,
        from: Some(from),
        note: Some("does not read"),
        ..NOTHING
    };
    vec![
        ReadCase {
            default: Some(MAP),
            ..read("default branch only", DefaultBranch)
        },
        ReadCase {
            checkout: Some(MAP),
            ..read("checkout only", Checkout)
        },
        ReadCase {
            pending: Some(MAP),
            ..read("pending only", PendingPr)
        },
        // The working tree's own copy differs, and the default branch wins: no banner for its problems.
        ReadCase {
            default: Some(MAP),
            checkout: Some("not the map"),
            pending: Some(MAP),
            ..read("default beside a checkout file", DefaultBranch)
        },
        ReadCase {
            checkout: Some(MAP),
            pending: Some("not the map"),
            ..read("checkout beside a pending map", Checkout)
        },
        ReadCase {
            default: Some("{ nope"),
            checkout: Some(MAP),
            ..unread("unreadable default branch file", DefaultBranch)
        },
        ReadCase {
            checkout: Some("{ nope"),
            pending: Some(MAP),
            ..unread("unreadable checkout file", Checkout)
        },
        ReadCase {
            pending: Some("{ nope"),
            ..unread("unreadable pending map", PendingPr)
        },
        // A tracked file no part owns: `check` fails, and the map is drawn with the banner.
        ReadCase {
            checkout: Some(MAP),
            tracked: Some("lib.rs"),
            problem: Some("lib.rs"),
            ..read("readable checkout file failing check", Checkout)
        },
        ReadCase {
            name: "no map anywhere",
            ..NOTHING
        },
        ReadCase {
            name: "a non-git folder",
            checkout: Some(MAP),
            pending: Some(MAP),
            git: false,
            status: Status::NotGit,
            note: Some("not a git repository"),
            ..NOTHING
        },
    ]
}

#[test]
fn the_map_reads_the_default_branch_else_the_checkout_else_a_pending_pr() {
    for c in read_cases() {
        let o = origin();
        let plain = tempfile::tempdir().unwrap();
        let repo = if c.git {
            o.main.clone()
        } else {
            plain.path().to_path_buf()
        };
        if let Some(text) = c.default {
            commit_file(&o.seed, MAP_FILE, text);
            git(&o.seed, &["push", "-q", "origin", "HEAD"]);
            git(&o.main, &["fetch", "-q", "origin"]);
        }
        if let Some(name) = c.tracked {
            commit_file(&repo, name, "fn main() {}");
        }
        if let Some(text) = c.checkout {
            std::fs::write(repo.join(MAP_FILE), text).unwrap();
        }
        let data = tempfile::tempdir().unwrap();
        let pending = data.path().join("pending.json");
        if let Some(text) = c.pending {
            let file = serde_json::json!({ "number": 12, "branch": "first-map/1", "map": text });
            std::fs::write(&pending, file.to_string()).unwrap();
        }
        let state = read_checked(&repo, &Refs::read(&repo), |_| Some(pending.clone()));
        let name = c.name;
        assert_eq!(state.status, c.status, "{name}: status");
        assert_eq!(state.from, c.from, "{name}: from");
        let want = (c.status == Status::Loaded).then(|| MAP.to_string());
        assert_eq!(state.source, want, "{name}: source");
        if let Some(word) = c.note {
            assert!(
                state.note.as_deref().is_some_and(|n| n.contains(word)),
                "{name}: note {:?}",
                state.note
            );
        }
        match c.problem {
            Some(word) => assert!(
                state.problems.first().is_some_and(|p| p.contains(word)),
                "{name}: banner {:?}",
                state.problems
            ),
            None => assert_eq!(state.problems, Vec::<String>::new(), "{name}: banner"),
        }
        let pending = (c.from == Some(ReadFrom::PendingPr)).then(|| PendingPr {
            number: 12,
            closed: false,
            path: Path::new(&studio_workbench::main_checkout(&repo).unwrap())
                .join(MAP_FILE)
                .display()
                .to_string(),
            pr_muted: None,
        });
        assert_eq!(state.pending, pending, "{name}: pending PR");
        if c.git {
            // The default branch's ref and commit stay known whichever source the map came from.
            assert_eq!(
                state.reference.as_deref(),
                Some("origin/trunk"),
                "{name}: reference"
            );
            assert_eq!(
                state.commit,
                Some(git(&o.main, &["rev-parse", "origin/trunk"])),
                "{name}: commit"
            );
        }
    }
}

#[test]
fn a_group_of_paths_is_placed_on_every_part_it_touches() {
    let o = origin();
    let map = r#"{"version":1,"parts":[
        {"id":"core","name":"Core","caption":"","description":"","tier":"core","paths":["core/"]},
        {"id":"window","name":"Window","caption":"","description":"","tier":"core","paths":["ui/"]}],
        "actors":[],"links":[],"ignored":["docs/"],"laws":[]}"#;
    commit_file(&o.seed, MAP_FILE, map);
    git(&o.seed, &["push", "-q", "origin", "HEAD"]);
    git(&o.main, &["fetch", "-q", "origin"]);
    let paths = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
    let groups = BTreeMap::from([
        ("both".to_string(), paths(&["ui/a.ts", "core/b.rs"])),
        ("docs".to_string(), paths(&["docs/x.md"])),
        ("none".to_string(), paths(&[])),
    ]);
    let place = |repo: &Path, map: Option<&str>| {
        let project = repo.display().to_string();
        map_place(project, groups.clone(), map.map(Into::into))
    };
    let placed = place(&o.main, None).unwrap();
    assert_eq!(placed["both"], ["core", "window"]);
    assert!(placed["docs"].is_empty());
    assert!(placed["none"].is_empty());
    // With no map on the branch, nothing is placed.
    let bare = origin();
    assert!(place(&bare.main, None).unwrap()["both"].is_empty());
    // A map text the page sends, a scan's or a draft's, places them instead, whichever map the project has.
    let sent = r#"{"version":1,"parts":[
        {"id":"page","name":"Page","caption":"","description":"","tier":"core","paths":["ui/","docs/"]}],
        "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    for repo in [&o.main, &bare.main] {
        let placed = place(repo, Some(sent)).unwrap();
        assert_eq!(placed["both"], ["page"]);
        assert_eq!(placed["docs"], ["page"]);
        assert!(placed["none"].is_empty());
    }
    // One that does not parse is an error, never the project's own map's answer.
    for broken in ["", "{", r#"{"version":1}"#] {
        assert!(place(&o.main, Some(broken)).is_err(), "{broken:?}");
    }
}

#[test]
fn see_the_code_of_a_step_keeps_its_parts_files_before_the_cap_of_80() {
    let o = origin();
    let map = r#"{"version":1,"parts":[
        {"id":"a","name":"A","caption":"","description":"","tier":"core","paths":["a/"]},
        {"id":"z","name":"Z","caption":"","description":"","tier":"core","paths":["z/"]},
        {"id":"zz","name":"ZZ","caption":"","description":"","tier":"core","paths":["z/own/"]}],
        "actors":[],"links":[],"ignored":["z/docs/"],"laws":[]}"#;
    commit_file(&o.seed, MAP_FILE, map);
    git(&o.seed, &["push", "-q", "origin", "HEAD"]);
    git(&o.main, &["fetch", "-q", "origin"]);
    git(&o.main, &["checkout", "-q", "-b", "work", "origin/trunk"]);
    // 85 files of part a sort before part z's, so the cap of 80 would cut z's away.
    for i in 0..85 {
        let dir = o.main.join("a");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("f{i:02}")), "x\n").unwrap();
    }
    for name in ["z/one", "z/two", "z/own/three", "z/docs/four"] {
        let path = o.main.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x\n").unwrap();
    }
    git(&o.main, &["add", "-A"]);
    git(&o.main, &["commit", "-q", "-m", "work"]);
    let head = git(&o.main, &["rev-parse", "HEAD"]);
    let diff = |parts: Option<&[&str]>| {
        let found = pr_diff(PrDiffArgs {
            landed: None,
            project: o.main.display().to_string(),
            number: 7,
            head: head.clone(),
            title: "Work".into(),
            parts: parts.map(|p| p.iter().map(ToString::to_string).collect()),
            paths: None,
            base: None,
        })
        .unwrap();
        found.files.into_iter().map(|f| f.path).collect::<Vec<_>>()
    };
    // A later part's pattern wins its files, and an ignored file is no part's.
    assert_eq!(diff(Some(&["z"])), ["z/one", "z/two"]);
    assert_eq!(diff(Some(&["zz", "nobody"])), ["z/own/three"]);
    assert!(diff(Some(&[])).is_empty());
    assert_eq!(diff(None).len(), 80);
    // An Also touched group's files (#492), by path, before the cap too; a path the PR did not change is not shown.
    let found = pr_diff(PrDiffArgs {
        landed: None,
        project: o.main.display().to_string(),
        number: 7,
        head: head.clone(),
        title: "Work".into(),
        parts: None,
        paths: Some(vec!["z/docs/four".into(), "z/one".into(), "nowhere".into()]),
        base: None,
    })
    .unwrap();
    let shown: Vec<_> = found.files.into_iter().map(|f| f.path).collect();
    assert_eq!(shown, ["z/docs/four", "z/one"]);
}

#[test]
fn see_the_code_of_a_step_places_files_by_the_map_at_the_prs_head() {
    let o = origin();
    let map = r#"{"version":1,"parts":[
        {"id":"a","name":"A","caption":"","description":"","tier":"core","paths":["a/"]}],
        "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    commit_file(&o.seed, MAP_FILE, map);
    git(&o.seed, &["push", "-q", "origin", "HEAD"]);
    git(&o.main, &["fetch", "-q", "origin"]);
    git(&o.main, &["checkout", "-q", "-b", "work", "origin/trunk"]);
    // The PR adds part n, and moves a/new.rs to it, as its brief's chapters light them.
    let at_head = r#"{"version":1,"parts":[
        {"id":"a","name":"A","caption":"","description":"","tier":"core","paths":["a/"]},
        {"id":"n","name":"N","caption":"","description":"","tier":"core","paths":["n/","a/new.rs"]}],
        "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    for (name, text) in [
        (MAP_FILE, at_head),
        ("n/one", "x\n"),
        ("a/new.rs", "x\n"),
        ("a/old.rs", "x\n"),
    ] {
        let path = o.main.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    git(&o.main, &["add", "-A"]);
    git(&o.main, &["commit", "-q", "-m", "work"]);
    let head = git(&o.main, &["rev-parse", "HEAD"]);
    let diff = |part: &str| {
        pr_diff(PrDiffArgs {
            landed: None,
            project: o.main.display().to_string(),
            number: 7,
            head: head.clone(),
            title: "Work".into(),
            parts: Some(vec![part.into()]),
            paths: None,
            base: None,
        })
        .unwrap()
        .files
        .into_iter()
        .map(|f| f.path)
        .collect::<Vec<_>>()
    };
    assert_eq!(diff("n"), ["a/new.rs", "n/one"]);
    assert_eq!(diff("a"), ["a/old.rs"]);
}

#[test]
fn see_the_code_of_a_step_places_files_by_the_default_branchs_map_when_the_head_has_none() {
    let o = origin();
    let map = r#"{"version":1,"parts":[
        {"id":"a","name":"A","caption":"","description":"","tier":"core","paths":["a/"]}],
        "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    commit_file(&o.seed, MAP_FILE, map);
    git(&o.seed, &["push", "-q", "origin", "HEAD"]);
    git(&o.main, &["fetch", "-q", "origin"]);
    // A PR branched before the map was born: its head has no map.
    git(&o.main, &["checkout", "-q", "-b", "work", "origin/trunk~1"]);
    std::fs::create_dir_all(o.main.join("a")).unwrap();
    commit_file(&o.main, "a/one.rs", "x\n");
    let head = git(&o.main, &["rev-parse", "HEAD"]);
    let found = pr_diff(PrDiffArgs {
        landed: None,
        project: o.main.display().to_string(),
        number: 7,
        head,
        title: "Work".into(),
        parts: Some(vec!["a".into()]),
        paths: None,
        base: None,
    })
    .unwrap();
    let shown: Vec<_> = found.files.into_iter().map(|f| f.path).collect();
    assert_eq!(shown, ["a/one.rs"]);
}

#[test]
fn see_the_code_of_a_since_story_runs_from_the_head_it_was_read_at() {
    let o = origin();
    let map = r#"{"version":1,"parts":[
        {"id":"a","name":"A","caption":"","description":"","tier":"core","paths":["a/"]}],
        "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    commit_file(&o.seed, MAP_FILE, map);
    git(&o.seed, &["push", "-q", "origin", "HEAD"]);
    git(&o.main, &["fetch", "-q", "origin"]);
    git(&o.main, &["checkout", "-q", "-b", "work", "origin/trunk"]);
    std::fs::create_dir_all(o.main.join("a")).unwrap();
    commit_file(&o.main, "a/read.rs", "x\n");
    let read_at = git(&o.main, &["rev-parse", "HEAD"]);
    commit_file(&o.main, "a/new.rs", "x\n");
    let head = git(&o.main, &["rev-parse", "HEAD"]);
    let diff = |base: Option<&str>| {
        pr_diff(PrDiffArgs {
            landed: None,
            project: o.main.display().to_string(),
            number: 7,
            head: head.clone(),
            title: "Work".into(),
            parts: Some(vec!["a".into()]),
            paths: None,
            base: base.map(String::from),
        })
        .unwrap()
        .files
        .into_iter()
        .map(|f| f.path)
        .collect::<Vec<_>>()
    };
    assert_eq!(diff(None), ["a/new.rs", "a/read.rs"]);
    assert_eq!(diff(Some(&read_at)), ["a/new.rs"]);
}

#[test]
fn a_version_1_map_is_stored_and_sent_as_version_2() {
    let (dir, main) = repo();
    let old = r#"{"version":1,"parts":[{"id":"core","name":"Core","caption":"c","description":"Plain Rust.","tier":"core","paths":["core/"]}],"actors":[],"links":[],"ignored":[],"laws":[]}"#;
    commit_file(dir.path(), MAP_FILE, old);
    let state = read_map(Path::new(&main));
    assert_eq!(state.status, Status::Loaded);
    let sent: serde_json::Value = serde_json::from_str(&state.source.unwrap()).unwrap();
    assert_eq!(sent["version"], 2);
    assert_eq!(sent["parts"][0]["purpose"], "Plain Rust.");
    assert_eq!(sent["parts"][0]["holds"], serde_json::json!([]));
}

#[test]
fn an_unset_origin_head_falls_back_to_local_main_with_a_quiet_note() {
    let (dir, main) = repo();
    commit_file(dir.path(), MAP_FILE, MAP);
    let state = read_map(Path::new(&main));
    assert_eq!(state.status, Status::Loaded);
    assert_eq!(state.reference.as_deref(), Some("main"));
    assert!(state.note.is_some_and(|n| n.contains("origin/HEAD")));
}

#[test]
fn local_master_is_read_when_there_is_no_main() {
    let (dir, main) = repo();
    git(dir.path(), &["branch", "-m", "master"]);
    commit_file(dir.path(), MAP_FILE, MAP);
    assert_eq!(default_ref(Path::new(&main)).unwrap().0, "master");
}

#[test]
fn a_map_with_fields_this_build_does_not_know_still_loads() {
    let (dir, main) = repo();
    let newer =
        r#"{"version":1,"future":true,"parts":[],"actors":[],"links":[],"ignored":[],"laws":[]}"#;
    commit_file(dir.path(), MAP_FILE, newer);
    assert_eq!(read_map(Path::new(&main)).status, Status::Loaded);
}

#[test]
fn a_fetch_waits_out_its_cooldown_per_repository() {
    let fetches = Fetches::default();
    let start = Instant::now();
    let mut count = 0;
    let mut go = |repo: &str, at: Instant| {
        fetches.run(repo, at, || {
            count += 1;
            Ok(())
        })
    };
    assert_eq!(go("a", start), Fetched::Done);
    assert_eq!(go("a", start + Duration::from_secs(59)), Fetched::Skipped);
    assert_eq!(go("b", start + Duration::from_secs(59)), Fetched::Done);
    assert_eq!(go("a", start + COOLDOWN), Fetched::Done);
    assert_eq!(count, 3);
}

#[test]
fn a_fetch_in_flight_blocks_another_and_a_failure_is_reported() {
    let fetches = Fetches::default();
    let start = Instant::now();
    let inner = std::cell::Cell::new(None);
    let outer = fetches.run("a", start, || {
        // A second trigger while the first runs, long past any cooldown.
        inner.set(Some(fetches.run(
            "a",
            start + Duration::from_secs(600),
            || Ok(()),
        )));
        Err("offline".into())
    });
    assert_eq!(inner.take(), Some(Fetched::Skipped));
    assert_eq!(outer, Fetched::Failed("offline".into()));
    // A failed fetch still counts toward the cooldown, so a dead network is not hammered.
    assert_eq!(
        fetches.run("a", start + Duration::from_secs(1), || Ok(())),
        Fetched::Skipped
    );
}

#[test]
fn the_map_views_fetch_runs_behind_its_answer_and_tells_whether_it_moved_the_default_branch() {
    // The default branch's commit starts at c1; the fetch moves it to `fetched_to`.
    for (row, fetched_to, moved) in [("moved", "c2", true), ("still", "c1", false)] {
        let (release, held) = std::sync::mpsc::channel::<()>();
        let (told, heard) = std::sync::mpsc::channel();
        let head = Arc::new(Mutex::new("c1"));
        let (fetching, reading) = (head.clone(), head);
        let thread = fetch_later(
            Arc::new(Fetches::default()),
            "a".into(),
            move || {
                held.recv_timeout(Duration::from_secs(5)).ok();
                *fetching.lock().unwrap() = fetched_to;
                Ok(())
            },
            move || Some(reading.lock().unwrap().to_string()),
            |_| {},
            move |fetched, moved| told.send((fetched, moved)).unwrap(),
        );
        // The caller has its answer while the fetch is still held.
        assert!(heard.try_recv().is_err(), "{row}: waited on the fetch");
        release.send(()).unwrap();
        thread.join().unwrap();
        assert_eq!(heard.try_recv().unwrap(), (Fetched::Done, moved), "{row}");
    }
}

#[test]
fn the_pending_pr_is_followed_after_a_fetch_that_passed_whichever_path_fetched() {
    let fetches = Fetches::default();
    let start = Instant::now();
    let followed = std::cell::Cell::new(None);
    let open = |at: Instant, fetch: Result<(), String>| {
        followed.set(None);
        fetch_and_follow(
            &fetches,
            "a",
            at,
            || fetch,
            |passed| followed.set(Some(passed)),
        );
        followed.take()
    };
    // The Map view's own fetch passes, or fails.
    assert_eq!(open(start, Ok(())), Some(true));
    assert_eq!(open(start + COOLDOWN, Err("offline".into())), Some(false));
    // A session's turn end fetched just before the Map opens, so the view's fetch waits out the cooldown: the PR is still followed,
    // told that fetch passed, so a merged PR's copy can go.
    let later = start + COOLDOWN * 2;
    assert_eq!(fetches.run("a", later, || Ok(())), Fetched::Done);
    assert_eq!(open(later + Duration::from_secs(1), Ok(())), Some(true));
    // Within the follow's own cooldown it is not asked again.
    assert_eq!(open(later + Duration::from_secs(2), Ok(())), None);

    // A fetch after a merge (`merged`) follows nothing and leaves the follow's cooldown alone: the Map open right after still asks.
    let fetches = Fetches::default();
    let followed = std::cell::Cell::new(None);
    let now = Instant::now();
    fetch(&fetches, "/no/such/repository");
    fetch_and_follow(
        &fetches,
        "/no/such/repository",
        now,
        || Ok(()),
        |passed| followed.set(Some(passed)),
    );
    assert_eq!(followed.take(), Some(false));
}

#[test]
fn user_state_round_trips_and_keeps_other_projects() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("map-state.json");
    assert_eq!(read_user(&file, "/p"), UserState::default());
    update_user(&file, "/p", |u| {
        u.positions.insert("core".into(), [10.0, 20.5]);
        u.tiers.insert("hook".into(), "black-box".into());
    })
    .unwrap();
    update_user(&file, "/q", |u| {
        u.positions.insert("x".into(), [1.0, 2.0]);
    })
    .unwrap();
    // Older builds stored no width or height map.
    let mut old: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    for field in ["widths", "heights"] {
        let saved = old["projects"]["/p"].as_object_mut().unwrap().remove(field);
        assert!(saved.is_some(), "{field} is stored");
    }
    std::fs::write(&file, serde_json::to_vec(&old).unwrap()).unwrap();
    let previous = read_user(&file, "/p");
    assert!(previous.widths.is_empty());
    assert!(previous.heights.is_empty());
    let other = read_user(&file, "/q");
    // An interrupted replacement leaves its temporary bytes beside the complete layout, under the name `write_atomic`'s
    // temporary file takes (`.tmp` and six random characters, in the same folder), cut off mid-way through a newer layout.
    let abandoned = file.with_file_name(".tmpAb12Cd");
    std::fs::write(&abandoned, br#"{"projects":{"/p":{"positions":{"core":[99"#).unwrap();
    assert_eq!(read_user(&file, "/p"), previous);
    let batch = serde_json::json!({
        "positions": {"core": [-10.0, -20.5]}, "inside": {"zone": {"child": [200.0, 80.0]}},
        "widths": {"child": 350.0, "zone": 280.0, "bare": null}, "heights": {"child": 304.0, "zone": 76.0, "bare": 90.0},
        "view": {"scale": 1.25, "x": -30.0, "y": 20.0}
    });
    for invalid in [
        serde_json::json!({"widths": {"child": 529}}),
        serde_json::json!({"heights": {"child": 304.5}}),
        serde_json::json!({"heights": {"child": 75}}),
        serde_json::json!({"view": {"scale": 0, "x": 0, "y": 0}}),
    ] {
        let mut refused = batch.clone();
        refused
            .as_object_mut()
            .unwrap()
            .extend(invalid.as_object().unwrap().clone());
        assert!(save_layout(&file, "/p", serde_json::from_value(refused).unwrap()).is_err());
        assert_eq!(read_user(&file, "/p"), previous);
    }
    assert!(
        save_layout(&file, "/p", serde_json::from_value(batch).unwrap()).is_ok(),
        "a valid batch must be saved"
    );
    let p = read_user(&file, "/p");
    assert_eq!(p.positions["core"], [-10.0, -20.5]);
    let sizes = |of: [(&str, f64); 2]| BTreeMap::from(of.map(|(id, size)| (id.to_string(), size)));
    assert_eq!(p.widths, sizes([("child", 350.0), ("zone", 280.0)]));
    assert_eq!(
        p.heights,
        sizes([("child", 304.0), ("zone", 76.0)]),
        "a height with no width is not written"
    );
    assert_eq!(p.inside["zone"]["child"], [200.0, 80.0]);
    assert_eq!(p.view.unwrap().scale, 1.25);
    assert_eq!(p.tiers["hook"], "black-box");
    assert_eq!(read_user(&file, "/q"), other);
    assert!(
        abandoned.exists(),
        "a save leaves another write's temporary file alone"
    );
    let reset = serde_json::json!({"widths": {"child": null}, "heights": {"child": null}});
    save_layout(&file, "/p", serde_json::from_value(reset).unwrap()).unwrap();
    let p = read_user(&file, "/p");
    let only_zone = |size| BTreeMap::from([("zone".to_string(), size)]);
    assert_eq!(p.widths, only_zone(280.0), "a null clears one id only");
    assert_eq!(p.heights, only_zone(76.0));
}

// @law: old-stored-files-load
#[test]
fn frozen_map_state_with_plate_heights_loads() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../understanding/tests/fixtures/stored/map-state-v2/map-state.json");
    let user = read_user(&path, "/example");
    assert_eq!(user.widths["alpha"], 320.0);
    assert_eq!(user.heights["alpha"], 148.0);
    // Widened by an earlier build, so it has no height.
    assert_eq!(user.widths["beta"], 410.0);
    assert!(!user.heights.contains_key("beta"));
}

#[test]
fn a_projects_view_is_saved_beside_its_positions_and_read_back_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("map-state.json");
    update_user(&file, "/p", |u| {
        u.positions.insert("core".into(), [10.0, 20.0]);
    })
    .unwrap();
    let view = View {
        mode: CameraMode::Yours,
        scale: 0.75,
        x: -120.5,
        y: 40.0,
    };
    save_view(&file, "/p", view).unwrap();
    // A restart keeps nothing in memory: the view is read back from the file alone.
    let read = read_user(&file, "/p");
    assert_eq!(read.view, Some(view));
    assert_eq!(read.positions["core"], [10.0, 20.0], "positions are kept");
    assert_eq!(
        read_user(&file, "/q").view,
        None,
        "another project has its own view"
    );
    for (mode, expected) in [
        (None, "yours"),
        (Some("following"), "following"),
        (Some("fitted"), "fitted"),
        (Some("yours"), "yours"),
    ] {
        let mut saved = serde_json::json!({"scale": 0.75, "x": -120.5, "y": 40.0});
        if let Some(mode) = mode {
            saved["mode"] = mode.into();
        }
        save_view(&file, "/p", serde_json::from_value(saved).unwrap()).unwrap();
        let restored = serde_json::to_value(read_user(&file, "/p").view.unwrap()).unwrap();
        assert_eq!(restored["mode"], expected);
    }
    let moved = View { scale: 2.0, ..view };
    save_view(&file, "/p", moved).unwrap();
    assert_eq!(read_user(&file, "/p").view, Some(moved));
    let bad = View {
        scale: f64::NAN,
        ..view
    };
    assert!(save_view(&file, "/p", bad).is_err());
    assert!(save_view(&file, "/p", View { scale: 0.0, ..view }).is_err());
    assert_eq!(
        read_user(&file, "/p").view,
        Some(moved),
        "a refused view changes nothing"
    );
}

#[test]
fn a_projects_open_zones_and_the_spots_inside_them_are_saved_beside_its_positions() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("map-state.json");
    update_user(&file, "/p", |u| {
        u.positions.insert("srv".into(), [500.0, 200.0]);
    })
    .unwrap();
    set_open(&file, "/p", "srv", true).unwrap();
    set_open(&file, "/p", "win", true).unwrap();
    set_open(&file, "/p", "win", false).unwrap();
    let spots = |pairs: &[(&str, [f64; 2])]| {
        pairs
            .iter()
            .map(|(id, at)| ((*id).to_string(), *at))
            .collect::<BTreeMap<_, _>>()
    };
    save_inside(
        &file,
        "/p",
        BTreeMap::from([(
            "srv".into(),
            spots(&[("server", [160.0, 86.0]), ("install", [456.0, 86.0])]),
        )]),
    )
    .unwrap();
    // A later save of one part keeps the zone's others.
    save_inside(
        &file,
        "/p",
        BTreeMap::from([("srv".into(), spots(&[("install", [500.0, 120.5])]))]),
    )
    .unwrap();
    let read = read_user(&file, "/p");
    assert_eq!(read.open, BTreeSet::from(["srv".to_string()]));
    assert_eq!(
        read.inside["srv"],
        spots(&[("server", [160.0, 86.0]), ("install", [500.0, 120.5])])
    );
    assert_eq!(read.positions["srv"], [500.0, 200.0], "positions are kept");
    assert!(
        read_user(&file, "/q").open.is_empty(),
        "another project has its own"
    );
    let bad = BTreeMap::from([("srv".into(), spots(&[("server", [f64::NAN, 1.0])]))]);
    assert!(save_inside(&file, "/p", bad).is_err());
    assert_eq!(
        read_user(&file, "/p").inside["srv"]["server"],
        [160.0, 86.0],
        "a refused spot changes nothing"
    );
}

#[test]
fn an_older_or_newer_state_file_is_tolerated() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("map-state.json");
    // No tiers yet, and a field a later build wrote.
    std::fs::write(
        &file,
        r#"{"projects":{"/p":{"positions":{"core":[1,2]},"fog":{"core":[]}}},"version":9}"#,
    )
    .unwrap();
    assert_eq!(read_user(&file, "/p").positions["core"], [1.0, 2.0]);
    assert!(read_user(&file, "/p").tiers.is_empty());
    // A file from before zones opened reads with every zone closed and no spot inside one (spec #834).
    assert!(read_user(&file, "/p").open.is_empty());
    assert!(read_user(&file, "/p").inside.is_empty());
    // A change keeps what it does not know.
    update_user(&file, "/p", |u| {
        u.tiers.insert("core".into(), "interface".into());
    })
    .unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("\"fog\"") && text.contains("\"version\""),
        "{text}"
    );
}

#[test]
fn only_a_lookup_that_turns_a_task_merged_is_a_transition() {
    let facts = |merged| {
        Some(studio_core::TaskFacts {
            merged,
            ..Default::default()
        })
    };
    assert!(became_merged(facts(false), facts(true)));
    // First seen merged (a restart), still merged, or not merged: no fetch.
    assert!(!became_merged(None, facts(true)));
    assert!(!became_merged(facts(true), facts(true)));
    assert!(!became_merged(facts(false), facts(false)));
    assert!(!became_merged(facts(false), None));
}

#[test]
fn a_panicking_fetch_does_not_leave_the_repository_locked() {
    let fetches = Fetches::default();
    let now = Instant::now();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        fetches.run("/p", now, || panic!("git panicked"))
    }));
    assert!(panicked.is_err());
    assert_eq!(fetches.run("/p", now + COOLDOWN, || Ok(())), Fetched::Done);
}

#[test]
fn a_file_that_does_not_parse_is_an_empty_state() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("map-state.json");
    std::fs::write(&file, "{ broken").unwrap();
    assert_eq!(read_user(&file, "/p"), UserState::default());
}

/// One case of the checkout banner's file list (#1096): the map in the checkout, what is tracked, what lies untracked, and the
/// banner's first problem.
struct ListCase {
    name: &'static str,
    ignored: &'static str,
    untracked: &'static [&'static str],
    gitignore: &'static str,
    /// A word of the first problem, or none for no banner.
    problem: Option<&'static str>,
}

#[test]
fn the_checkout_banner_lists_untracked_files_that_are_not_gitignored() {
    let cases = [
        ListCase {
            name: "an untracked new code folder is unowned",
            ignored: "",
            untracked: &["fresh/lib.rs"],
            gitignore: "",
            problem: Some("fresh/lib.rs"),
        },
        ListCase {
            name: "an untracked file named in ignored passes",
            ignored: "setup.txt",
            untracked: &["setup.txt"],
            gitignore: "",
            problem: None,
        },
        ListCase {
            name: "a gitignored file is not listed",
            ignored: ".gitignore",
            untracked: &["scratch/lib.rs"],
            gitignore: "scratch/\n",
            problem: None,
        },
    ];
    for c in cases {
        let o = origin();
        let ignored = if c.ignored.is_empty() {
            String::new()
        } else {
            format!("\"{}\"", c.ignored)
        };
        let map = format!(
            r#"{{"version":2,"parts":[],"actors":[],"links":[],"ignored":[{ignored}],"laws":[]}}"#
        );
        if !c.gitignore.is_empty() {
            commit_file(&o.main, ".gitignore", c.gitignore);
        }
        std::fs::write(o.main.join(MAP_FILE), &map).unwrap();
        for file in c.untracked {
            let path = o.main.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        let state = read_checked(&o.main, &Refs::read(&o.main), |_| None);
        let name = c.name;
        match c.problem {
            Some(word) => assert!(
                state.problems.iter().any(|p| p.contains(word)),
                "{name}: banner {:?}",
                state.problems
            ),
            None => assert_eq!(state.problems, Vec::<String>::new(), "{name}: banner"),
        }
    }
}

#[test]
fn turn_ends_in_quick_succession_never_overlap_their_checks_and_the_last_one_is_listed() {
    let checks = FreeChecks::default();
    let calls = std::cell::RefCell::new(Vec::new());
    let changed = checks.run("a", || {
        calls.borrow_mut().push("first");
        let count = calls.borrow().len();
        if count == 1 {
            // A second turn end while this check lists: it starts none of its own.
            let second = checks.run("a", || {
                calls.borrow_mut().push("second");
                (None, Ok(Vec::new()))
            });
            assert!(!second);
        }
        (
            Some(format!("head {count}")),
            Ok(vec![format!("{count}.ts")]),
        )
    });
    // The running check listed again for it, once, so the files the second turn end left are the ones kept.
    assert_eq!(*calls.borrow(), ["first", "first"]);
    assert!(changed);
    assert_eq!(checks.files("a"), Some(vec!["2.ts".to_string()]));
    // A check that lists the same files again changes nothing.
    assert!(!checks.run("a", || (Some("head 2".into()), Ok(vec!["2.ts".into()]))));
}

#[test]
fn a_turn_end_that_comes_as_a_check_finishes_is_listed_by_that_check_or_its_own() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let checks = FreeChecks::default();
    let version = AtomicUsize::new(0);
    // Each round, a turn end comes the moment the running check's list is back: it lands before, inside or after the check's end.
    for round in 0..2000 {
        let listed = AtomicBool::new(false);
        let list = |done: bool| {
            let files = vec![format!("{}.ts", version.load(Ordering::SeqCst))];
            if done {
                listed.store(true, Ordering::SeqCst);
            }
            (None, Ok(files))
        };
        std::thread::scope(|scope| {
            scope.spawn(|| checks.run("a", || list(true)));
            scope.spawn(|| {
                while !listed.load(Ordering::SeqCst) {
                    std::hint::spin_loop();
                }
                version.fetch_add(1, Ordering::SeqCst);
                checks.run("a", || list(false));
            });
        });
        let now = version.load(Ordering::SeqCst);
        assert_eq!(
            checks.files("a"),
            Some(vec![format!("{now}.ts")]),
            "round {round}: the last turn end was dropped"
        );
    }
}

#[test]
fn mark_as_caught_up_takes_the_mist_off_and_records_no_activity() {
    let home = tempfile::tempdir().unwrap();
    // SAFETY: nextest runs each test in a process of its own, and this test sets these before it starts any thread.
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::set_var("USERPROFILE", home.path());
        std::env::remove_var("XDG_DATA_HOME");
    }
    let (dir, main) = repo();
    let map = r#"{"version":2,"parts":[{"id":"a","name":"A","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["a/"]}],
      "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    std::fs::create_dir(dir.path().join("a")).unwrap();
    commit_file(dir.path(), "system-map.json", map);
    let file = state_file().unwrap();
    crate::fog::refresh(Path::new(&main), &file, &main, true).unwrap();
    commit_file(dir.path(), "a/x", "1");
    crate::fog::refresh(Path::new(&main), &file, &main, false).unwrap();
    assert!(crate::fog::effective(&read_user(&file, &main), map).contains_key("a"));
    // A page from before the card sent its commits gets an error, and nothing is cleared.
    let sent = serde_json::json!({ "project": main, "part": "a" });
    let answer = crate::api::call(&app(home.path()), &NoPage, "map_know", sent);
    assert!(
        matches!(&answer, Err(crate::api::Failure::Bad(why)) if why.contains("commits")),
        "{answer:?}"
    );
    assert!(crate::fog::effective(&read_user(&file, &main), map).contains_key("a"));
    let user = map_know(main.clone(), "a".into(), vec![head(dir.path())]).unwrap();
    assert!(crate::fog::effective(&user, map).is_empty());
    assert!(user.staleness.parts.is_empty(), "{:?}", user.staleness);
}

#[test]
fn the_first_mist_shown_sets_the_misted_flag_for_good_and_names_next_to_read() {
    let home = tempfile::tempdir().unwrap();
    // SAFETY: nextest runs each test in a process of its own, and this test sets these before it starts any thread.
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::set_var("USERPROFILE", home.path());
        std::env::remove_var("XDG_DATA_HOME");
    }
    let (dir, main) = repo();
    let map = r#"{"version":2,"parts":[
        {"id":"a","name":"A","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["a/"]},
        {"id":"b","name":"B","caption":"c","purpose":"p","holds":[],"tier":"interface","paths":["b/"]}],
      "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    std::fs::create_dir(dir.path().join("a")).unwrap();
    std::fs::create_dir(dir.path().join("b")).unwrap();
    commit_file(dir.path(), "system-map.json", map);
    let file = state_file().unwrap();
    let repo = Path::new(&main);
    crate::fog::refresh(repo, &file, &main, true).unwrap();
    let shown = |commit: Option<&str>| {
        if let Some(name) = commit {
            commit_file(dir.path(), name, name);
        }
        crate::fog::refresh(repo, &file, &main, false).unwrap();
        let mut state = read_map(repo);
        state.user = read_user(&file, &main);
        measure_fog(&mut state, &file, &main, map);
        let misted = read_user(&file, &main).fog.misted;
        (
            state.next.map(|next| next.part),
            misted,
            state.user.fog.misted,
        )
    };
    // An Interface-only part mists only for a thick change: the tiers leave no mist, so the flag stays unset.
    assert_eq!(shown(Some("b/x")), (None, false, false));
    // The first mist shown, from fog already filed, sets it in the file and in the state sent.
    assert_eq!(shown(Some("a/x")), (Some("a".into()), true, true));
    // Every part cleared: no mist, and the flag stays.
    let landed = git(dir.path(), &["log", "--format=%H"]);
    let landed: Vec<String> = landed.lines().map(String::from).collect();
    map_know(main.clone(), "a".into(), landed.clone()).unwrap();
    map_know(main.clone(), "b".into(), landed).unwrap();
    assert_eq!(shown(None), (None, true, true));
}

// ---- The check of what landed (spec #1683): behind the map's answer, one at a time per project.

const LANDED: &str = r#"{"version":2,"parts":[
    {"id":"a","name":"A","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["a/"]},
    {"id":"b","name":"B","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["b/"]}],
  "actors":[],"links":[],"ignored":[],"laws":[{"id":"l","on":"a","backing":"trust","text":"First."}]}"#;

/// What the page hears.
#[derive(Default)]
struct Heard(Mutex<Vec<String>>);

impl crate::Sink for Heard {
    fn emit(&self, name: &str, _: serde_json::Value) {
        self.0.lock().unwrap().push(name.into());
    }
    fn focused(&self) -> bool {
        false
    }
    fn replayed(&self) {}
}

/// A repository, an app over it, and a `git` on the PATH that a test can hold or make fail.
struct Landing {
    home: tempfile::TempDir,
    /// The fakes' folder, first on the PATH.
    bin: tempfile::TempDir,
    git: PathBuf,
    dir: PathBuf,
    app: Arc<crate::App>,
    heard: Arc<Heard>,
    _repo: Box<dyn std::any::Any>,
}

impl Landing {
    fn new() -> Landing {
        let (repo, main) = repo();
        Landing::over(PathBuf::from(main), Box::new(repo), true)
    }

    fn over(dir: PathBuf, repo: Box<dyn std::any::Any>, opened: bool) -> Landing {
        use studio_test_support::fake::{Behaviour, fake};
        let (home, bin) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let path = std::env::var_os("PATH").unwrap_or_default();
        let git = std::env::split_paths(&path)
            .map(|folder| folder.join(if cfg!(windows) { "git.exe" } else { "git" }))
            .find(|git| git.is_file())
            .unwrap();
        let says = |name: &str, stdout: String| {
            let behaviour = Behaviour {
                stdout,
                ..Behaviour::default()
            };
            fake(bin.path(), name, &behaviour)
        };
        let gh = says("gh", "[]".into());
        let shell = says("gh-lookup", gh.display().to_string());
        let paths = std::iter::once(bin.path().to_path_buf()).chain(std::env::split_paths(&path));
        // SAFETY: nextest runs each test in a process of its own, and this one starts no thread before this.
        unsafe {
            std::env::set_var("HOME", home.path());
            std::env::set_var("USERPROFILE", home.path());
            std::env::remove_var("XDG_DATA_HOME");
            std::env::set_var("SHELL", shell);
            std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
            // Every commit lands after the project's first run, which is now.
            std::env::set_var("GIT_COMMITTER_DATE", "@4000000000 +0000");
            std::env::set_var("GIT_TRACE", home.path().join("git-trace"));
        }
        let heard = Arc::new(Heard::default());
        let app = app(home.path());
        app.events.set(heard.clone());
        let rig = Landing {
            home,
            bin,
            git,
            dir,
            app,
            heard,
            _repo: repo,
        };
        rig.answering();
        if opened {
            rig.commit(
                "Map",
                &[("system-map.json", LANDED), ("a/x", "1"), ("b/x", "1")],
            );
            assert_eq!(rig.read(false)["landed_check"], serde_json::Value::Null);
            // What the thread after a first open's fetch does, on this one: that thread would still check while the test lands more.
            landed(&rig.app, &rig.project(), false);
            assert_eq!(rig.processed(), Some(head(&rig.dir)));
        }
        rig
    }
    /// The PATH's `git` is the real one but for `responses`, by the end of a call's arguments.
    fn git_with(&self, responses: &[(&[&str], studio_test_support::fake::Behaviour)]) {
        use studio_test_support::fake::{Behaviour, fake_by_args};
        let real = Behaviour {
            real: Some(self.git.clone()),
            ..Behaviour::default()
        };
        fake_by_args(self.bin.path(), "git", &real, responses);
    }
    fn answering(&self) {
        self.git_with(&[]);
    }
    /// Holds the walk at the newest commit, which changed `paths`, until the file it returns is gone.
    fn hold(&self, paths: &str) -> PathBuf {
        let held = self.home.path().join("held");
        std::fs::write(&held, "").unwrap();
        let (parent, commit) = (git(&self.dir, &["rev-parse", "HEAD~1"]), head(&self.dir));
        let behaviour = studio_test_support::fake::Behaviour {
            stdout: paths.into(),
            hold_while: Some(held.clone()),
            ..Default::default()
        };
        self.git_with(&[(&["--name-only", &parent, &commit], behaviour)]);
        held
    }
    fn commit(&self, subject: &str, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = self.dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        git(&self.dir, &["add", "-A"]);
        git(&self.dir, &["commit", "-q", "-m", subject]);
    }
    /// PR `pr` lands: it changes `part`'s file and the law's text.
    fn land(&self, pr: u64, part: &str) {
        let map = LANDED.replace("First.", &format!("Reworded by {pr}."));
        let file = format!("{part}/x");
        self.commit(
            &format!("Title (#{pr})"),
            &[(&file, &pr.to_string()), ("system-map.json", &map)],
        );
    }
    /// Takes the object `name` names out of the repository; calling what it returns puts it back.
    fn lose(&self, name: &str) -> impl FnOnce() + use<> {
        let sha = git(&self.dir, &["rev-parse", name]);
        let object = self
            .dir
            .join(".git/objects")
            .join(&sha[..2])
            .join(&sha[2..]);
        let kept = self.home.path().join(&sha);
        std::fs::rename(&object, &kept).unwrap();
        move || std::fs::rename(kept, object).unwrap()
    }
    fn project(&self) -> String {
        self.dir.display().to_string()
    }
    /// The map's answer as the page gets it.
    fn read(&self, fetch: bool) -> serde_json::Value {
        serde_json::to_value(map_state(self.project(), fetch, &self.app).unwrap()).unwrap()
    }
    /// How often the page was told to read the map again.
    fn told(&self) -> usize {
        let heard = self.heard.0.lock().unwrap();
        heard.iter().filter(|e| *e == "map-landed").count()
    }
    /// The answer once no check runs, reading again each time the page is told to, also while an answer was on its way.
    fn settled(&self) -> serde_json::Value {
        for _ in 0..10 {
            let before = self.told();
            let state = self.read(false);
            if state["landed_check"]["state"] != "checking" {
                // A check that ended meanwhile tells the page just after.
                std::thread::sleep(Duration::from_millis(20));
                if self.told() == before {
                    return state;
                }
                continue;
            }
            self.until("the end of the check", || self.told() > before);
        }
        panic!("the check never settled");
    }
    fn turn_ends(&self) {
        check_landed(&self.app, &self.project(), &state_file().unwrap(), true);
    }
    fn processed(&self) -> Option<String> {
        read_user(&state_file().unwrap(), &self.project())
            .fog
            .processed
    }
    /// How many walks listed what landed.
    fn walks(&self) -> usize {
        let trace = std::fs::read_to_string(self.home.path().join("git-trace")).unwrap();
        let listing = |line: &&str| line.contains("%H%x09%P%x09%s") && line.contains("built-in: ");
        trace.lines().filter(listing).count()
    }
    fn until(&self, what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(60);
        while !done() {
            assert!(Instant::now() < end, "waited a minute for {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn misted(state: &serde_json::Value) -> Vec<&str> {
    state["fog"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

#[test]
fn the_map_answers_before_the_check_of_what_landed_which_every_caller_shares() {
    let rig = Landing::new();
    rig.land(2, "a");
    let held = rig.hold("a/x\nsystem-map.json\n");
    // Two reads that overlap, one with a fetch, and the end of a turn.
    for fetch in [false, false, true] {
        let early = rig.read(fetch);
        assert_eq!(
            early["landed_check"],
            serde_json::json!({ "state": "checking" })
        );
        assert_eq!(early["status"], "loaded");
        assert_eq!(misted(&early), [""; 0], "the mist as last stored");
        assert_eq!(early["ratify"], serde_json::json!([]));
    }
    rig.turn_ends();
    std::fs::remove_file(held).unwrap();
    let late = rig.settled();
    assert_eq!(late["landed_check"], serde_json::Value::Null);
    assert_eq!(misted(&late), ["a"]);
    assert_eq!(
        late["ratify"],
        serde_json::json!([{ "pr": 2, "kind": "law", "id": "l" }])
    );
    assert_eq!(rig.walks(), 1);
}

#[test]
fn a_branch_that_moves_during_the_check_ends_in_the_newest_tips_mist() {
    for asked_meanwhile in [true, false] {
        let rig = Landing::new();
        rig.land(2, "a");
        let held = rig.hold("a/x\nsystem-map.json\n");
        assert_eq!(rig.read(false)["landed_check"]["state"], "checking");
        // The check has read the tip it walks to.
        rig.until("the walk", || rig.walks() == 1);
        rig.land(3, "b");
        if asked_meanwhile {
            assert_eq!(rig.read(false)["landed_check"]["state"], "checking");
        }
        std::fs::remove_file(held).unwrap();
        let late = rig.settled();
        assert_eq!(late["landed_check"], serde_json::Value::Null);
        assert_eq!(
            misted(&late),
            ["a", "b"],
            "asked meanwhile: {asked_meanwhile}"
        );
        assert_eq!(rig.processed(), Some(head(&rig.dir)));
    }
}

#[test]
fn a_walk_that_another_one_overtook_goes_on_from_there_to_the_tip() {
    let rig = Landing::new();
    rig.land(2, "a");
    let between = head(&rig.dir);
    rig.land(3, "b");
    let held = rig.hold("b/x\nsystem-map.json\n");
    let (file, project) = (state_file().unwrap(), rig.project());
    std::thread::scope(|scope| {
        let walk = scope.spawn(|| crate::fog::refresh(&rig.dir, &file, &project, false));
        rig.until("the walk", || rig.walks() == 1);
        // What a walk that read the tip between the two leaves.
        update_user(&file, &project, |user| {
            user.fog.processed = Some(between);
        })
        .unwrap();
        std::fs::remove_file(held).unwrap();
        walk.join().unwrap().unwrap();
    });
    assert_eq!(rig.processed(), Some(head(&rig.dir)));
    // PR 3 changed b's file and a's law.
    assert_eq!(misted(&rig.settled()), ["a", "b"]);
}

#[test]
fn a_last_walked_commit_that_was_rewritten_away_and_pruned_does_not_stop_the_mist() {
    let rig = Landing::new();
    rig.commit("Local", &[("a/x", "2")]);
    assert_eq!(misted(&rig.settled()), ["a"]);
    git(&rig.dir, &["commit", "-q", "--amend", "-m", "Reworded"]);
    git(&rig.dir, &["reflog", "expire", "--expire=now", "--all"]);
    git(&rig.dir, &["gc", "-q", "--prune=now"]);
    // As with no common ancestor: the mark goes to the tip, and what lands after it mists.
    let after = rig.settled();
    assert_eq!(after["landed_check"], serde_json::Value::Null);
    assert_eq!(rig.processed(), Some(head(&rig.dir)));
    rig.commit("Next", &[("b/x", "2")]);
    assert_eq!(misted(&rig.settled()), ["a", "b"]);
}

#[test]
fn a_check_that_another_walk_passed_does_not_go_back_to_the_tip_it_read() {
    let rig = Landing::new();
    rig.land(2, "a");
    let held = rig.hold("a/x\nsystem-map.json\n");
    assert_eq!(rig.read(false)["landed_check"]["state"], "checking");
    rig.until("the walk", || rig.walks() == 1);
    rig.land(3, "b");
    // What a walk to the newer tip leaves, once its mist was marked as caught up.
    update_user(&state_file().unwrap(), &rig.project(), |user| {
        user.fog.processed = Some(head(&rig.dir));
    })
    .unwrap();
    std::fs::remove_file(held).unwrap();
    rig.until("the end of the check", || rig.told() == 1);
    // Before any read, whose own check would put a mark that went back right again.
    assert_eq!(rig.processed(), Some(head(&rig.dir)));
    assert_eq!(misted(&rig.settled()), [""; 0], "it came back");
}

#[test]
fn a_failed_check_starts_again_only_by_a_fetch_a_new_tip_or_the_end_of_a_turn() {
    type Trigger = fn(&Landing, u64) -> serde_json::Value;
    let triggers: [(&str, Trigger); 3] = [
        ("a read with a fetch", |rig, _| {
            assert_eq!(rig.read(true)["landed_check"]["state"], "checking");
            rig.settled()
        }),
        ("a new tip", |rig, pr| {
            rig.land(pr, "b");
            assert_eq!(rig.read(false)["landed_check"]["state"], "checking");
            rig.settled()
        }),
        ("the end of a turn", |rig, _| {
            rig.turn_ends();
            rig.settled()
        }),
    ];
    for (name, trigger) in triggers {
        let rig = Landing::new();
        rig.land(2, "a");
        rig.land(5, "a");
        let restore = rig.lose("main~1:system-map.json");
        assert_eq!(rig.read(false)["landed_check"]["state"], "checking");
        let (walked, lost) = (
            rig.processed().unwrap(),
            git(&rig.dir, &["rev-parse", "main~1"]),
        );
        for walks in 1..=2 {
            // The redraws a failure causes do not start it again.
            for _ in 0..3 {
                let failed = rig.settled();
                let said = &failed["landed_check"];
                assert_eq!(said["state"], "failed", "{name}");
                let up_to = format!("its mist is complete up to {}.", &walked[..7]);
                assert!(said["means"].as_str().unwrap().contains(&up_to), "{said}");
                let of = format!("Git could not read {}: ", &lost[..7]);
                assert!(said["why"].as_str().unwrap().starts_with(&of), "{said}");
                assert_eq!(misted(&failed), [""; 0]);
                assert_eq!(rig.walks(), walks, "{name}: a plain read started a check");
            }
            if walks == 1 {
                assert_eq!(
                    trigger(&rig, 3)["landed_check"]["state"],
                    "failed",
                    "{name}"
                );
            }
        }
        restore();
        let after = trigger(&rig, 4);
        assert_eq!(after["landed_check"], serde_json::Value::Null, "{name}");
        assert_eq!(misted(&after)[0], "a", "{name}");
        assert_eq!(rig.walks(), 3, "{name}");
    }
}

/// The lines logged as a warning or worse.
struct Logged(Mutex<Vec<String>>);

impl log::Log for Logged {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        crate::logged(metadata)
    }
    fn log(&self, record: &log::Record) {
        self.0.lock().unwrap().push(record.args().to_string());
    }
    fn flush(&self) {}
}

#[test]
fn a_git_that_fails_while_map_changes_are_read_fails_the_check() {
    static LOGGED: Logged = Logged(Mutex::new(Vec::new()));
    log::set_logger(&LOGGED).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    for listing_fails in [false, true] {
        let rig = Landing::new();
        rig.land(2, "a");
        rig.land(3, "a");
        // The mist is up to date; the changes of the two are not known.
        let file = state_file().unwrap();
        crate::fog::refresh(&rig.dir, &file, &rig.project(), false).unwrap();
        let restore: Box<dyn FnOnce()> = if listing_fails {
            let failing = studio_test_support::fake::Behaviour {
                code: 128,
                ..Default::default()
            };
            let tip = head(&rig.dir);
            rig.git_with(&[(&["--format=%H%x09%P%x09%ct%x09%s", &tip], failing)]);
            Box::new(|| rig.answering())
        } else {
            Box::new(rig.lose("main~1:system-map.json"))
        };
        assert_eq!(rig.read(false)["landed_check"]["state"], "checking");
        for _ in 0..3 {
            let failed = rig.settled();
            assert_eq!(
                failed["landed_check"]["state"], "failed",
                "listing: {listing_fails}"
            );
            let means = "The map works and its mist is up to date. Map changes that wait for your decision may be missing.";
            assert_eq!(failed["landed_check"]["means"], means);
            assert_eq!(misted(&failed), ["a"]);
        }
        // The log says all that Why? does.
        let said = rig.read(false)["landed_check"].clone();
        let logged = std::mem::take(&mut *LOGGED.0.lock().unwrap()).join("\n");
        for words in ["means", "why", "fix", "command"] {
            let words = said[words].as_str().unwrap();
            assert!(logged.contains(words), "not in the log: {words}: {logged}");
        }
        restore();
        assert_eq!(rig.read(true)["landed_check"]["state"], "checking");
        let after = rig.settled();
        assert_eq!(after["landed_check"], serde_json::Value::Null);
        let prs: Vec<_> = after["ratify"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["pr"].clone())
            .collect();
        assert_eq!(prs, [3, 2]);
    }
}

#[test]
fn a_check_whose_result_cannot_be_saved_fails_until_it_can_be() {
    for changes in [false, true] {
        let rig = Landing::new();
        let file = if changes {
            rig.home.path().join(crate::ratify::CHANGES_FILE)
        } else {
            crate::ratify::file().unwrap()
        };
        // A folder in the file's place makes the write fail on every system.
        if file.exists() {
            std::fs::remove_file(&file).unwrap();
        }
        std::fs::create_dir(&file).unwrap();
        rig.land(2, "a");
        assert_eq!(rig.read(false)["landed_check"]["state"], "checking");
        for _ in 0..3 {
            let failed = rig.settled();
            let said = &failed["landed_check"];
            assert_eq!(said["state"], "failed", "{file:?}");
            let means = "The map works and its mist is up to date. Map changes that wait for your decision may be missing.";
            assert_eq!(said["means"], means);
            let why = said["why"].as_str().unwrap();
            assert!(why.starts_with("plotkeeper could not save what it found: "));
            assert_eq!(misted(&failed), ["a"]);
        }
        assert_eq!(rig.told(), 1, "{file:?}: a plain read started a check");
        std::fs::remove_dir(&file).unwrap();
        assert_eq!(rig.read(true)["landed_check"]["state"], "checking");
        let after = rig.settled();
        assert_eq!(after["landed_check"], serde_json::Value::Null);
        let waits = serde_json::json!([{ "pr": 2, "kind": "law", "id": "l" }]);
        assert_eq!(after["ratify"], waits);
        assert!(file.is_file(), "{file:?}");
    }
}

impl Landing {
    /// A map read held once it read the refs, at the list of what landed, while `meanwhile` runs.
    fn read_while(&self, tip: &str, meanwhile: impl FnOnce()) -> serde_json::Value {
        use studio_test_support::fake::{Behaviour, Helper, helper_pid};
        let held = self.home.path().join("held");
        std::fs::write(&held, "").unwrap();
        let format = "--format=%H%x09%P%x09%ct%x09%s";
        let list = Behaviour {
            stdout: git(&self.dir, &["log", "--first-parent", format, tip]),
            hold_while: Some(held.clone()),
            // Its id says that the read is there.
            helper: Some(Helper {
                program: self.git.clone(),
                holds_output: false,
            }),
            ..Behaviour::default()
        };
        self.git_with(&[(&[format, tip], list)]);
        let fake = self.bin.path().join(self.git.file_name().unwrap());
        let (app, project) = (&self.app, self.project());
        let state = std::thread::scope(|scope| {
            let read = scope.spawn(move || map_state(project, false, app).unwrap());
            self.until("the read's list of what landed", || {
                helper_pid(&fake).is_some()
            });
            // The held one goes on by what it was told; every later git is the real one.
            self.answering();
            meanwhile();
            std::fs::remove_file(&held).unwrap();
            read.join().unwrap()
        });
        serde_json::to_value(state).unwrap()
    }
}

#[test]
fn a_check_that_ends_while_the_map_is_read_is_not_started_again_by_that_read() {
    // Whether a commit landed before the read, and whether git fails on the one that lands during it.
    for (before, fails) in [(false, false), (true, false), (true, true)] {
        let case = format!("landed before: {before}, fails: {fails}");
        let rig = Landing::new();
        if before {
            rig.land(2, "a");
        }
        let state = rig.read_while(&head(&rig.dir), || {
            rig.land(3, "b");
            if fails {
                // Never put back.
                drop(rig.lose("main:system-map.json"));
            }
            rig.turn_ends();
            assert_eq!(rig.walks(), 1, "{case}");
        });
        let said = &state["landed_check"];
        if fails {
            assert_eq!(said["state"], "failed", "{case}");
        } else {
            assert_eq!(*said, serde_json::Value::Null, "{case}");
            assert_eq!(rig.processed(), Some(head(&rig.dir)), "{case}");
        }
        // The next read is of the newer tip, and says the same.
        assert_eq!(rig.read(false)["landed_check"], *said, "{case}");
        // A check of what another one walked lists nothing, but it tells the page.
        assert_eq!(
            (rig.walks(), rig.told()),
            (1, 0),
            "{case}: a check was started"
        );
    }
}

#[test]
fn a_first_open_says_nothing_of_a_check_and_starts_clear_at_the_fetched_tip() {
    // Whether the fetch's thread starts the mist, at the newer tip, for sure while the map is read; else whenever it comes to it.
    for during in [true, false] {
        let o = origin();
        let seed = o.seed.clone();
        let land = |name: &str, text: &str| {
            std::fs::create_dir_all(seed.join("a")).unwrap();
            commit_file(&seed, name, text);
            git(&seed, &["push", "-q", "origin", "trunk"]);
        };
        land("system-map.json", LANDED);
        git(&o.main, &["pull", "-q", "--ff-only"]);
        land("a/x", "2");
        let tip = head(&seed);
        let rig = Landing::over(o.main.clone(), Box::new(o), false);
        let first = if during {
            rig.read_while(&head(&rig.dir), || {
                git(&rig.dir, &["fetch", "-q", "origin"]);
                landed(&rig.app, &rig.project(), true);
            })
        } else {
            rig.read(true)
        };
        let none = serde_json::Value::Null;
        assert_eq!(first["landed_check"], none, "during: {during}");
        rig.until("the fetch", || rig.processed().is_some());
        assert_eq!(rig.processed(), Some(tip), "during: {during}");
        let next = rig.settled();
        assert_eq!(next["landed_check"], none, "during: {during}");
        assert_eq!(misted(&next), [""; 0], "during: {during}");
        assert_eq!(rig.walks(), 0, "during: {during}");
    }
}

/// Which question about the default branch `git`, a line of git's trace, asks: `origin/HEAD`, a branch's tip, or whether the local
/// branch holds `origin`'s; none for a git that asks nothing of a branch by its name.
fn branch_question(git: &str) -> Option<String> {
    let named = ["trunk", "main", "master"]
        .into_iter()
        .find(|name| git.contains(name));
    if git.contains("refs/remotes/origin/HEAD") {
        Some("origin/HEAD".into())
    } else if git.contains("--is-ancestor") {
        Some("holds".into())
    } else {
        let side = if git.contains("origin/") {
            "origin's"
        } else {
            "local"
        };
        named.map(|name| format!("{side} {name}"))
    }
}

impl Landing {
    /// How often each question about the default branch was asked since the trace was last cleared, and clears it.
    fn questions(&self) -> BTreeMap<String, usize> {
        let trace = self.home.path().join("git-trace");
        let mut asked = BTreeMap::new();
        for question in std::fs::read_to_string(&trace)
            .unwrap()
            .lines()
            .filter_map(|line| branch_question(line.split_once("built-in: git ")?.1))
        {
            *asked.entry(question).or_default() += 1;
        }
        std::fs::write(trace, "").unwrap();
        asked
    }
}

/// A case: its name, what it does to the clone, the ref the map is read from, and the commits it and the mist are at, by name.
type BranchCase = (
    &'static str,
    fn(&Path),
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
);

fn branch_cases() -> [BranchCase; 8] {
    fn unset(main: &Path) {
        git(main, &["remote", "set-head", "origin", "-d"]);
    }
    fn local(main: &Path) {
        commit_file(main, "local", "1");
    }
    fn behind(main: &Path) {
        git(main, &["reset", "-q", "--hard", "HEAD~1"]);
    }
    let origins = Some("refs/remotes/origin/trunk");
    [
        ("equal", |_| {}, Some("origin/trunk"), origins, origins),
        (
            "ahead",
            local,
            Some("origin/trunk"),
            origins,
            Some("refs/heads/trunk"),
        ),
        ("behind", behind, Some("origin/trunk"), origins, origins),
        (
            "diverged",
            |main| {
                behind(main);
                local(main);
            },
            Some("origin/trunk"),
            origins,
            origins,
        ),
        (
            "missing",
            |main| {
                git(main, &["checkout", "-q", "--detach"]);
                git(main, &["branch", "-q", "-D", "trunk"]);
            },
            Some("origin/trunk"),
            origins,
            origins,
        ),
        (
            "origin/HEAD unset, a local main",
            |main| {
                unset(main);
                local(main);
                git(main, &["branch", "-q", "-m", "main"]);
            },
            Some("main"),
            Some("refs/heads/main"),
            Some("refs/heads/main"),
        ),
        (
            "origin/HEAD unset, a local master",
            |main| {
                unset(main);
                git(main, &["branch", "-q", "-m", "master"]);
            },
            Some("master"),
            Some("refs/heads/master"),
            Some("refs/heads/master"),
        ),
        ("no default branch", unset, None, None, None),
    ]
}

#[test]
fn map_reads_and_a_check_ask_where_the_default_branch_is_once_until_it_moves() {
    for (name, change, reference, read_at, walked_at) in branch_cases() {
        let o = origin();
        std::fs::create_dir(o.seed.join("a")).unwrap();
        commit_file(&o.seed, "system-map.json", LANDED);
        commit_file(&o.seed, "a/x", "1");
        git(&o.seed, &["push", "-q", "origin", "trunk"]);
        git(&o.main, &["pull", "-q", "--ff-only"]);
        change(&o.main);
        let rig = Landing::over(o.main.clone(), Box::new(o), false);
        landed(&rig.app, &rig.project(), false);
        // The free check has run, so the read works out the drifted parts too.
        check_on_focus(&rig.app, &rig.project())
            .unwrap()
            .join()
            .unwrap();
        rig.questions();
        let state = rig.read(false);
        let asked = rig.questions();
        assert_eq!(asked, BTreeMap::new(), "{name}: nothing moved");
        let at = |branch: Option<&str>| {
            branch.map_or(serde_json::Value::Null, |branch| {
                git(&rig.dir, &["rev-parse", branch]).into()
            })
        };
        assert_eq!(state["reference"], serde_json::json!(reference), "{name}");
        assert_eq!(state["commit"], at(read_at), "{name}: the map's commit");
        assert_eq!(
            state["history"]["head"],
            at(walked_at),
            "{name}: the mist's"
        );
        assert_eq!(state["status"], "loaded", "{name}");
        let from = if reference.is_some() {
            "default-branch"
        } else {
            "checkout"
        };
        assert_eq!(state["from"], from, "{name}");
        let note = match reference {
            Some("origin/trunk") => serde_json::Value::Null,
            Some(local) => format!("origin/HEAD is not set, so this is the local {local}").into(),
            None => "this repository has no default branch to read".into(),
        };
        assert_eq!(state["note"], note, "{name}");
        assert_eq!(state["landed_check"], serde_json::Value::Null, "{name}");

        // A read that starts a check: one set of questions for both.
        if !["equal", "ahead", "origin/HEAD unset, a local main"].contains(&name) {
            continue;
        }
        rig.land(9, "a");
        rig.questions();
        let told = rig.told();
        assert_eq!(
            rig.read(false)["landed_check"]["state"],
            "checking",
            "{name}"
        );
        rig.until("the end of the check", || rig.told() > told);
        let asked = rig.questions();
        assert!(asked.values().all(|times| *times == 1), "{name}: {asked:?}");
        assert_eq!(asked.get("origin/HEAD"), Some(&1), "{name}");
        assert_eq!(rig.processed(), Some(head(&rig.dir)), "{name}");
        assert_eq!(misted(&rig.settled()), ["a"], "{name}");
    }
}

#[test]
fn a_ref_that_moved_in_any_way_shows_at_the_next_read() {
    for tables in [false, true] {
        let o = origin();
        // Git before 2.46 cannot move the refs into tables.
        let migrate = ["refs", "migrate", "--ref-format=reftable"];
        if tables && run_until(run::git(&o.main).args(migrate), GIT_READ_LIMIT).is_err() {
            return;
        }
        refs_follow(&o, if tables { "reftable" } else { "files" });
    }
}

#[test]
fn a_ref_that_moved_away_and_back_is_told_from_one_that_stood() {
    let o = origin();
    let before = ref_files(&o.main);
    let tip = head(&o.main);
    commit_file(&o.main, "one", "1");
    git(&o.main, &["reset", "-q", "--hard", &tip]);
    assert_ne!(ref_files(&o.main), before);
}

fn refs_follow(o: &studio_test_support::Origin, format: &str) {
    let main = o.main.as_path();
    assert!(ref_files(main).is_some(), "{format}: the files say it all");
    let said = |refs: Refs| {
        let branch = refs
            .default
            .clone()
            .map(|b| (b.reference, b.note, b.commit));
        (branch, refs.local.clone(), refs.walked.clone())
    };
    let commit = |name: &str| commit_file(main, name, "1");
    let mut before = said(Refs::read(main));
    let steps: [(&str, bool, &dyn Fn()); 10] = [
        ("a commit", true, &|| commit("one")),
        ("packed", false, &|| {
            git(main, &["pack-refs", "--all"]);
        }),
        ("a commit over a packed ref", true, &|| commit("two")),
        ("a push", true, &|| {
            git(main, &["push", "-q", "origin", "trunk"]);
        }),
        ("a fetch", true, &|| {
            git(&o.seed, &["pull", "-q", "--rebase", "origin", "trunk"]);
            commit_file(&o.seed, "three", "1");
            git(&o.seed, &["push", "-q", "origin", "trunk"]);
            git(main, &["fetch", "-q", "origin"]);
        }),
        ("a reset", true, &|| {
            git(main, &["reset", "-q", "--hard", "HEAD~1"]);
        }),
        ("packed again", false, &|| {
            git(main, &["pack-refs", "--all"]);
        }),
        ("another default branch", true, &|| {
            git(main, &["push", "-q", "origin", "HEAD~1:refs/heads/next"]);
            git(main, &["remote", "set-head", "origin", "next"]);
        }),
        ("a branch of its name", true, &|| {
            git(main, &["branch", "-q", "next"]);
        }),
        ("no default branch", true, &|| {
            git(main, &["remote", "set-head", "origin", "-d"]);
        }),
    ];
    for (step, moves, change) in steps {
        change();
        let now = said(Refs::read(main));
        assert_eq!(now, said(Refs::ask(main)), "{format}, {step}: as git says");
        assert_eq!(now != before, moves, "{format}, {step}: moved");
        before = now;
    }
}

#[test]
fn a_map_read_while_the_branch_moves_is_all_about_the_commit_read_first() {
    let (repo, main) = repo();
    let rig = Landing::over(PathBuf::from(main), Box::new(repo), false);
    let now = crate::ratify::now();
    let weeks_ago = |weeks: u64| now - weeks * crate::staleness::WEEK;
    let git_at = |at: u64, args: &[&str]| {
        let mut git = run::git(&rig.dir);
        git.args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .env("GIT_COMMITTER_DATE", format!("@{at} +0000"));
        let out = run_until(&mut git, GIT_READ_LIMIT).unwrap();
        String::from_utf8(out.stdout)
            .unwrap()
            .trim_end()
            .to_string()
    };
    let commit = |at: u64, files: &[(&str, &str)]| {
        for (name, text) in files {
            std::fs::create_dir_all(rig.dir.join(name).parent().unwrap()).unwrap();
            std::fs::write(rig.dir.join(name), text).unwrap();
        }
        git_at(at, &["add", "-A"]);
        git_at(at, &["commit", "-q", "-m", "Work"]);
        head(&rig.dir)
    };
    // On `first`, part a's file changed since its text, and a is older than the engagement with it.
    commit(weeks_ago(40), &[("system-map.json", LANDED), ("a/x", "1")]);
    let first = commit(weeks_ago(39), &[("a/x", "2")]);
    // On `moved`, a history of one commit, a's text is as new as its file, and a came after the engagement.
    let reworded = LANDED.replace("First.", "Moved.");
    commit(now, &[("system-map.json", &reworded)]);
    let moved = git_at(now, &["commit-tree", "HEAD^{tree}", "-m", "Moved"]);
    git(&rig.dir, &["reset", "-q", "--hard", &first]);
    let (file, project) = (state_file().unwrap(), rig.project());
    update_user(&file, &project, |user| {
        user.staleness.since = Some(weeks_ago(40));
        let read = crate::staleness::Activity::Refresher;
        crate::staleness::touch(user, "a", read, weeks_ago(4));
    })
    .unwrap();
    check_on_focus(&rig.app, &project).unwrap().join().unwrap();

    // The branch moves once git has said where it is.
    let held = rig.home.path().join("held");
    std::fs::write(&held, "").unwrap();
    let answers = studio_test_support::fake::Behaviour {
        stdout: first.clone(),
        hold_while: Some(held.clone()),
        ..Default::default()
    };
    rig.git_with(&[(&["--verify", "-q", "refs/heads/main"], answers)]);
    rig.questions();
    let state = std::thread::scope(|scope| {
        let (app, project) = (&rig.app, project.clone());
        let read = scope.spawn(move || map_state(project, false, app).unwrap());
        let trace = rig.home.path().join("git-trace");
        rig.until("the read", || {
            std::fs::read_to_string(&trace).is_ok_and(|said| said.contains("origin/HEAD"))
        });
        git(&rig.dir, &["update-ref", "refs/heads/main", &moved]);
        std::fs::remove_file(&held).unwrap();
        serde_json::to_value(read.join().unwrap()).unwrap()
    });
    let told = |state: &serde_json::Value| {
        let of = |field: &str| state[field].clone();
        [
            of("commit"),
            of("source"),
            of("drifted"),
            state["history"]["head"].clone(),
        ]
    };
    let about = |commit: &str, map: &str, drifted: &[&str]| {
        [
            commit.into(),
            map.into(),
            serde_json::json!(drifted),
            commit.into(),
        ]
    };
    assert_eq!(told(&state), about(&first, LANDED, &["a"]));
    assert_eq!(state["stale"], serde_json::json!({ "a": 1 }));
    rig.answering();
    assert_eq!(told(&rig.read(false)), about(&moved, &reworded, &[]));
}

/// Refs whose tips are named for the test.
fn refs(walked: &str) -> Refs {
    let default = DefaultBranch {
        reference: "main".into(),
        note: None,
        commit: Some(walked.into()),
    };
    Refs {
        default: Some(default),
        local: None,
        walked: Some(walked.into()),
        failed: None,
        read: Instant::now(),
    }
}

#[test]
fn a_check_whose_thread_panics_or_never_runs_frees_its_project() {
    let checks = Arc::new(LandedChecks::default());
    let looks = |again| checks.look("p", &refs("1"), true, again);
    // Its thread was never started: the next look has the check.
    drop(looks(false));
    let (said, claim) = looks(false);
    assert_eq!(said, Some(LandedCheck::Checking));
    let claim = claim.unwrap();
    let broken = std::thread::spawn(|| claim.run(|| refs("1"), |_| panic!("the check broke")));
    assert!(broken.join().is_err());
    looks(false).1.unwrap().run(|| refs("1"), |_| None);
    assert_eq!(checks.look("p", &refs("1"), false, false).0, None);
    // A check that ended well is not started again at the same tips, whatever a look finds still missing.
    let (said, claim) = looks(false);
    assert!(said.is_none() && claim.is_none());
}

#[test]
fn a_tip_that_moves_just_as_a_check_ends_is_checked() {
    use std::sync::atomic::{AtomicU64, Ordering};
    for round in 0..500 {
        let checks = Arc::new(LandedChecks::default());
        let (tip, checked) = (AtomicU64::new(1), AtomicU64::new(0));
        let now = || refs(&tip.load(Ordering::SeqCst).to_string());
        let check = |_| {
            checked.store(tip.load(Ordering::SeqCst), Ordering::SeqCst);
            None
        };
        let look = || {
            if let (_, Some(claim)) = checks.look("p", &now(), true, false) {
                claim.run(now, check);
            }
        };
        std::thread::scope(|scope| {
            scope.spawn(look);
            scope.spawn(|| {
                while checked.load(Ordering::SeqCst) == 0 {
                    std::hint::spin_loop();
                }
                tip.store(2, Ordering::SeqCst);
                look();
            });
        });
        assert_eq!(
            checked.load(Ordering::SeqCst),
            2,
            "round {round}: the new tip was lost"
        );
    }
}

/// `textconv` prints the text of a file that Git holds encrypted.
#[test]
fn a_checked_diff_runs_no_program_the_user_shows_files_with() {
    let (_repo, main) = repo();
    let dir = Path::new(&main);
    commit_file(dir, ".gitattributes", "*.locked diff=locked\n");
    commit_file(dir, "a.locked", "sealed\n");
    for (setting, value) in [
        ("diff.locked.textconv", "echo opened"),
        ("diff.external", "echo opened"),
    ] {
        git(dir, &["config", setting, value]);
        let changed = checked_git(dir, "HEAD", &["diff", "HEAD^", "HEAD"]).unwrap();
        assert!(changed.contains("+sealed"), "{setting}: {changed}");
        git(dir, &["config", "--unset", setting]);
    }
}

#[test]
fn a_failed_checks_words_name_what_happened_and_what_to_do() {
    let ((_whole, whole), (_shallow, shallow)) = (repo(), repo());
    let (whole, shallow) = (Path::new(&whole), Path::new(&shallow));
    for dir in [whole, shallow] {
        commit_file(dir, "one", "one");
    }
    // What a clone with a depth has: the commits its history stops at.
    std::fs::write(shallow.join(".git/shallow"), head(shallow) + "\n").unwrap();
    let of = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
    let hostile = "x;$(touch it)'";
    let args = |args: &[&str]| -> Vec<String> { args.iter().map(ToString::to_string).collect() };
    let failed = |error: RunError| CheckFailed::Git {
        read: args(&["show", of, hostile]),
        of: of.into(),
        error,
    };
    let exited = |dir: &Path| {
        let said = checked_git(dir, of, &["show", of, hostile]);
        said.expect_err("no such commit")
    };
    let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
    let start = "Run this in a terminal. If it fails, install git or put it on the PATH, then restart plotkeeper.";
    let again = "Run this in the project's folder to see the same failure. If git names a missing object, `git fetch --refetch` downloads the history again and brings it back.";
    let room = "Check that the disk has room and that plotkeeper may write to its data folder, then try again.";
    let said = CheckFailed::Save("No space left on device".into());
    let cases = [
        (
            whole,
            failed(RunError::Start(missing)),
            "plotkeeper could not start git.",
            start,
            Some("git --version"),
        ),
        (
            whole,
            failed(RunError::TimedOut(GIT_READ_LIMIT)),
            "Git did not answer within 30 s.",
            "The computer may be busy. Try again when it is calmer.",
            None,
        ),
        (
            shallow,
            exited(shallow),
            "This clone is shallow: git lacks the history around 1a2b3c4.",
            "Run this in the project's folder, then try again.",
            Some("git fetch --unshallow"),
        ),
        (
            whole,
            exited(whole),
            "Git could not read 1a2b3c4: fatal: bad object 1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d",
            again,
            Some(r"git show 1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d 'x;$(touch it)'\'''"),
        ),
        // `origin/HEAD` names a branch that is gone; git ends its message with how to call it.
        (
            whole,
            checked_git(whole, "origin/main", &["rev-parse", "origin/main"]).unwrap_err(),
            "Git could not read origin/main: fatal: ambiguous argument 'origin/main': unknown revision or path not in the working tree.",
            again,
            Some("git rev-parse origin/main"),
        ),
        (
            whole,
            said,
            "plotkeeper could not save what it found: No space left on device",
            room,
            None,
        ),
    ];
    for (repo, failed, why, fix, command) in cases {
        let words = failed_words(repo, &failed);
        assert_eq!(words, (why.to_string(), fix, command.map(String::from)));
    }
}

#[test]
fn a_personal_map_takes_no_mark_of_the_teams_by_a_part_id_they_share() {
    use crate::personal_map::{Which, map_show};
    use crate::staleness::{Activity, record, start};
    crate::isolated_home::set();
    let (dir, main) = repo();
    let map = r#"{"version":2,"parts":[{"id":"a","name":"A","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["a/"]}],
      "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    commit_file(dir.path(), "system-map.json", map);
    let mine = dir.path().join(".git/plotkeeper/system-map.json");
    std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
    std::fs::write(mine, map).unwrap();
    // The user was on the part before the team's map had one of that id.
    let (file, engaged) = (state_file().unwrap(), crate::ratify::now() - 40_000_000);
    start(&file, &main, engaged).unwrap();
    record(&file, &main, "a", Activity::Refresher, engaged).unwrap();
    let data = tempfile::tempdir().unwrap();
    let app = app(data.path());
    let ci = serde_json::json!({ "status": "broken", "parts": ["a"], "laws": ["l"] });
    app.ci.put(&main, serde_json::from_value(ci).unwrap());
    for (which, failed, stale) in [
        (Which::Mine, vec![], Some(&3)),
        (Which::Team, vec!["a".to_string()], None),
    ] {
        map_show(&main, which).unwrap();
        let state = map_state(main.clone(), false, &app).unwrap();
        assert_eq!(state.ci.unwrap().parts, failed, "{which:?}");
        assert_eq!(state.stale.get("a"), stale, "{which:?}");
    }
}

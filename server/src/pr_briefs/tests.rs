use super::*;
use crate::prs::Ready;
use std::cell::{Cell, RefCell};
use std::{collections::BTreeSet, path::Path, sync::Mutex};
use studio_understanding::pr_brief::{BriefReply, CallUsage, PrMeta};
use studio_understanding::pr_brief::{BriefStore, BriefWriter, PrSource, StoredBrief, past_meta};
use studio_understanding::pr_brief::{ImportSite, LinkEvidence};
use studio_understanding::{CallError, CheckFailed, Fault, WriterKind, fail_check_on};

const MAP: &str = r#"{ "version": 1,
  "parts": [{ "id": "alpha", "name": "Alpha", "caption": "c", "description": "d", "tier": "core", "paths": ["alpha/"] }],
  "actors": [], "links": [], "ignored": [], "laws": [], "flows": [] }"#;

fn source(head: &str) -> PrSource {
    PrSource {
        meta: PrMeta {
            number: 7,
            title: "Make the thing".into(),
            head: head.into(),
            ..PrMeta::default()
        },
        map_text: MAP.into(),
        diff: "diff --git a/alpha/a.rs b/alpha/a.rs\nindex 1..2 100644\n--- a/alpha/a.rs\n+++ b/alpha/a.rs\n@@ -1,1 +1,2 @@\n+one\n".into(),
        ..PrSource::default()
    }
}

/// The map of the stale-base tests: `alpha` is lit; the link `ab` is at it, `bg` is not; `f1` runs through `ab`, `f2` only
/// through `bg`; `law-ab` sits on the link at it.
fn stale_map() -> serde_json::Value {
    serde_json::json!({ "version": 2,
      "parts": [
        { "id": "alpha", "name": "Alpha", "caption": "c", "purpose": "p", "holds": [], "tier": "core", "paths": ["alpha/"] },
        { "id": "beta", "name": "Beta", "caption": "c", "purpose": "p", "holds": [], "tier": "core", "paths": ["beta/"] },
        { "id": "gamma", "name": "Gamma", "caption": "c", "purpose": "p", "holds": [], "tier": "core", "paths": ["gamma/"] }],
      "actors": [],
      "links": [
        { "id": "ab", "from": "alpha", "to": "beta", "kind": "import", "reason": "Alpha calls beta." },
        { "id": "bg", "from": "beta", "to": "gamma", "kind": "import", "reason": "Beta calls gamma." }],
      "ignored": ["tools/"],
      "laws": [
        { "id": "law-a", "on": "alpha", "backing": "trust", "text": "Alpha keeps order." },
        { "id": "law-ab", "on": "ab", "backing": "trust", "text": "The wire agrees." },
        { "id": "law-g", "on": "gamma", "backing": "trust", "text": "Gamma keeps order." }],
      "flows": [
        { "id": "f1", "name": "One", "hops": [{ "link": "ab", "text": "Alpha asks beta." }] },
        { "id": "f2", "name": "Two", "hops": [{ "link": "bg", "text": "Beta asks gamma." }] }] })
}

pub(crate) fn put(dir: &Path, path: &str, text: &str) {
    let file = dir.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

/// A repository whose PR changed `alpha` off the merge base, and whose `main` then wrote `files` and the map `change` made: its
/// folder, and the PR's head.
fn moved_main(
    files: &[&str],
    change: impl FnOnce(&mut serde_json::Value),
) -> (tempfile::TempDir, String) {
    use studio_test_support::{git, repo};
    let (dir, _) = repo();
    let at = dir.path();
    let mut map = stale_map();
    put(at, "system-map.json", &map.to_string());
    for path in [
        "alpha/a.rs",
        "beta/b.rs",
        "beta/package.json",
        "gamma/g.rs",
        "tools/Cargo.toml",
        "Cargo.toml",
        "Cargo.lock",
        "package.json",
        "package-lock.json",
        "rust-toolchain.toml",
        "tsconfig.json",
    ] {
        put(at, path, "one\n");
    }
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "base"]);
    git(at, &["checkout", "-q", "-b", "pr"]);
    put(at, "alpha/a.rs", "the PR\n");
    git(at, &["commit", "-q", "-am", "the PR"]);
    let head = git(at, &["rev-parse", "HEAD"]);
    git(at, &["checkout", "-q", "main"]);
    for path in files {
        put(at, path, "main moved\n");
    }
    change(&mut map);
    put(at, "system-map.json", &map.to_string());
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "--allow-empty", "-m", "main moved"]);
    (dir, head)
}

fn stale_of(files: &[&str], change: impl FnOnce(&mut serde_json::Value)) -> Option<StaleBase> {
    let (dir, head) = moved_main(files, change);
    stale_base(dir.path(), &head, &BTreeSet::from(["alpha".to_string()]))
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

#[test]
fn main_changing_a_file_of_a_lit_part_names_the_file() {
    assert_eq!(
        stale_of(&["alpha/new.rs", "beta/b.rs"], |_| {}),
        Some(StaleBase {
            files: names(&["alpha/new.rs"]),
            ..StaleBase::default()
        })
    );
}

#[test]
fn main_changing_the_map_at_a_lit_part_names_each_law_link_flow_and_paths_that_moved() {
    let law = stale_of(&[], |m| {
        m["laws"][0]["text"] = "Alpha keeps a new order.".into();
    });
    assert_eq!(law.map(|s| s.laws), Some(names(&["law-a"])));
    // A law on a link at the lit part is the brief's reading, not fog's.
    let on_link = stale_of(&[], |m| {
        m["laws"][1]["text"] = "The wire agrees again.".into();
    });
    assert_eq!(on_link.map(|s| s.laws), Some(names(&["law-ab"])));
    let link = stale_of(&[], |m| {
        m["links"][0]["reason"] = "Alpha now asks beta.".into();
    });
    assert_eq!(
        link,
        Some(StaleBase {
            links: names(&["ab"]),
            ..StaleBase::default()
        })
    );
    let flow = stale_of(&[], |m| {
        m["flows"][0]["hops"][0]["text"] = "Alpha tells beta.".into();
    });
    assert_eq!(flow.map(|s| s.flows), Some(names(&["f1"])));
    let paths = stale_of(&[], |m| {
        m["parts"][0]["paths"] = serde_json::json!(["alpha/", "extra/"]);
    });
    assert_eq!(paths.map(|s| s.paths), Some(names(&["alpha"])));
    // A law added on the lit part moved too.
    let added = stale_of(&[], |m| {
        m["laws"].as_array_mut().unwrap().push(
            serde_json::json!({ "id": "law-new", "on": "alpha", "backing": "trust", "text": "New." }),
        );
    });
    assert_eq!(added.map(|s| s.laws), Some(names(&["law-new"])));
}

#[test]
fn main_changing_a_root_build_manifest_names_it() {
    assert_eq!(
        stale_of(
            &[
                "Cargo.toml",
                "package.json",
                "rust-toolchain.toml",
                "tsconfig.json"
            ],
            |_| {}
        ),
        Some(StaleBase {
            files: names(&[
                "Cargo.toml",
                "package.json",
                "rust-toolchain.toml",
                "tsconfig.json"
            ]),
            ..StaleBase::default()
        })
    );
}

#[test]
fn lockfiles_and_manifests_below_the_root_are_no_stale_base() {
    assert_eq!(
        stale_of(
            &[
                "Cargo.lock",
                "package-lock.json",
                "tools/Cargo.toml",
                "beta/package.json"
            ],
            |_| {}
        ),
        None
    );
}

#[test]
fn main_moving_only_elsewhere_is_no_stale_base() {
    let elsewhere = stale_of(&["beta/b.rs", "gamma/g.rs"], |m| {
        m["laws"][2]["text"] = "Gamma keeps a new order.".into();
        m["links"][1]["reason"] = "Beta now asks gamma.".into();
        m["flows"][1]["hops"][0]["text"] = "Beta tells gamma.".into();
        m["parts"][1]["paths"] = serde_json::json!(["beta/", "more/"]);
    });
    assert_eq!(elsewhere, None);
}

#[test]
fn a_merged_prs_brief_gets_no_stale_base_and_an_open_ones_does() {
    let (dir, head) = moved_main(&["alpha/new.rs"], |_| {});
    let data = tempfile::tempdir().unwrap();
    let store = BriefStore::open(data.path()).unwrap();
    let mut stored = StoredBrief {
        pr: 7,
        head,
        ..StoredBrief::default()
    };
    stored.brief.chapters = vec![studio_understanding::pr_brief::Chapter {
        steps: vec![studio_understanding::pr_brief::Step {
            on: vec!["alpha".into()],
            ..Default::default()
        }],
        ..Default::default()
    }];
    let project = dir.path().display().to_string();
    assert_eq!(
        view_of(&project, &store, stored.clone(), false).stale_base,
        None
    );
    assert_eq!(
        view_of(&project, &store, stored, true)
            .stale_base
            .map(|s| s.files),
        Some(names(&["alpha/new.rs"]))
    );
}

struct Fake(Cell<usize>, RefCell<Vec<String>>);
impl Fake {
    fn new() -> Self {
        Fake(Cell::new(0), RefCell::new(vec![]))
    }
}
impl BriefWriter for Fake {
    fn write(&self, model: &str, _prompt: &str) -> Result<BriefReply, CallError> {
        self.0.set(self.0.get() + 1);
        self.1.borrow_mut().push(model.into());
        Ok(BriefReply {
            text: r#"{"title":"Alpha","chapters":[{"behaviour":"story","parts":["alpha"],"title":"Order","steps":[{"k":"Where","h":"Alpha","b":"Alpha is here.","on":["alpha"]}]}]}"#.into(),
            usage: CallUsage::default(),
            removed: vec![],
        })
    }
}

fn lookup(store: &BriefStore, seen: &Mutex<Seen>, fake: &Fake, head: &str) -> Did {
    let with = Writing {
        writer: Some(fake),
        model: "opus",
        store,
        reading: None,
        still: None,
    };
    on_lookup(&with, seen, 7, head, || Ok(source(head)), |_| {})
}

#[test]
fn a_ready_pr_gets_a_stored_brief_once() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    assert_eq!(lookup(&store, &seen, &fake, "aaa"), Did::Wrote);
    let stored = store.get(7, "aaa").expect("the brief is stored");
    assert_eq!(stored.brief.title, "Alpha");
    assert_eq!(fake.1.borrow()[0], "opus");
    // Another lookup of the same head writes nothing.
    assert_eq!(lookup(&store, &seen, &fake, "aaa"), Did::Kept);
    assert_eq!(store.records().len(), 1);
}

#[test]
fn a_new_head_marks_the_brief_stale_and_a_second_lookup_of_it_rewrites() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    lookup(&store, &seen, &fake, "aaa");
    assert_eq!(lookup(&store, &seen, &fake, "bbb"), Did::Staled);
    assert!(store.get(7, "aaa").unwrap().stale);
    assert!(store.get(7, "bbb").is_none(), "not rewritten at once");
    // A burst of pushes: the head moved again, so the count starts over.
    assert_eq!(lookup(&store, &seen, &fake, "ccc"), Did::Staled);
    assert_eq!(store.records().len(), 1);
    // The same head at two lookups in a row: rewritten.
    assert_eq!(lookup(&store, &seen, &fake, "ccc"), Did::Wrote);
    assert!(store.get(7, "ccc").is_some());
    assert_eq!(store.records().len(), 2);
}

#[test]
fn opening_a_stale_brief_rewrites_it_and_a_fresh_one_is_read_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    lookup(&store, &seen, &fake, "aaa");
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    let open = |head: &str| on_open(&with, &seen, 7, head, || Ok(source(head)), |_| {});
    assert_eq!(open("aaa").unwrap().head, "aaa");
    assert_eq!(store.records().len(), 1, "a fresh brief is not rewritten");
    lookup(&store, &seen, &fake, "bbb");
    assert_eq!(open("bbb").unwrap().head, "bbb");
    assert_eq!(store.records().len(), 2);
    assert!(store.get(7, "bbb").is_some());
}

#[test]
fn the_stored_brief_read_returns_a_stale_brief_as_stored_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    assert_eq!(lookup(&store, &seen, &fake, "aaa"), Did::Wrote);
    assert_eq!(lookup(&store, &seen, &fake, "bbb"), Did::Staled);
    // A "Since you read" story at the new head is not the stored brief.
    let story = StoredBrief {
        pr: 7,
        head: "bbb".into(),
        written_at: u64::MAX,
        ..StoredBrief::default()
    };
    store.put_since("aaa", &story).unwrap();
    let calls = fake.0.get();
    let view = stored_view("/p", &store, 7, false, None).expect("the stale brief is read");
    assert_eq!(
        (
            view.brief.head.as_str(),
            view.brief.stale,
            view.brief.brief.title.as_str()
        ),
        ("aaa", true, "Alpha")
    );
    assert_eq!(view.since, None);
    assert_eq!(fake.0.get(), calls, "no write");
    assert!(
        store.get(7, "bbb").is_none(),
        "nothing is written at the new head"
    );
    assert_eq!(
        stored_view("/p", &store, 8, false, None).map(|v| v.brief.pr),
        None,
        "a PR with none"
    );
}

fn quiet_source(map: &str, tiers: &[(&str, &str)], map_diff: &str) -> PrSource {
    let mut source = source("aaa");
    source.map_text = map.into();
    source.map_diff = map_diff.into();
    for (part, tier) in tiers {
        source
            .tier_overrides
            .insert(part.to_string(), tier.to_string());
    }
    source
}

#[test]
fn a_pr_whose_touched_parts_would_not_fog_at_the_tiers_gets_no_brief() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    let black = MAP.replace("\"core\"", "\"black-box\"");
    let interface = MAP.replace("\"core\"", "\"interface\"");
    let cases = [
        // The map's own tier is black box.
        (quiet_source(&black, &[], ""), Did::Quiet),
        // Daniel's tier wins over the map's Core.
        (quiet_source(MAP, &[("alpha", "black-box")], ""), Did::Quiet),
        // An Interface part fogs only when the map's diff names it.
        (quiet_source(&interface, &[], ""), Did::Quiet),
        (
            quiet_source(&interface, &[], "diff --git a/m b/m\n+\"alpha\""),
            Did::Wrote,
        ),
        (quiet_source(MAP, &[], ""), Did::Wrote),
    ];
    for (n, (source, want)) in cases.into_iter().enumerate() {
        let pr = 100 + n as u64;
        let mut source = source;
        source.meta.number = pr;
        let did = on_lookup(&with, &seen, pr, "aaa", || Ok(source), |_| {});
        assert_eq!(did, want, "case {n}");
        assert_eq!(store.latest(pr).is_some(), want == Did::Wrote, "case {n}");
    }
    assert_eq!(
        store.records().len(),
        2,
        "only the two that fog were written"
    );
}

#[test]
fn a_quiet_pr_is_not_gathered_again_at_the_same_head() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    let black = MAP.replace("\"core\"", "\"black-box\"");
    let gathered = Cell::new(0);
    let look = |head: &str| {
        let source = quiet_source(&black, &[], "");
        on_lookup(
            &with,
            &seen,
            7,
            head,
            || {
                gathered.set(gathered.get() + 1);
                Ok(source)
            },
            |_| {},
        )
    };
    assert_eq!(look("aaa"), Did::Quiet);
    assert_eq!(look("aaa"), Did::Kept);
    assert_eq!(gathered.get(), 1);
    assert_eq!(look("bbb"), Did::Quiet);
    assert_eq!(gathered.get(), 2);
}

#[test]
fn opening_a_pr_that_fogs_nothing_tells_the_tray_it_is_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    let black = MAP.replace("\"core\"", "\"black-box\"");
    let opened = on_open(
        &with,
        &seen,
        7,
        "aaa",
        || Ok(quiet_source(&black, &[], "")),
        |_| {},
    );
    assert!(opened.is_err());
    assert!(
        seen.lock().unwrap().quiet_by(7, "aaa").is_some(),
        "the row becomes the quiet one"
    );
}

fn ready(number: u64) -> Ready {
    Ready {
        number,
        title: String::new(),
        head: "aaa".into(),
        branch: String::new(),
        brief: None,
    }
}

#[test]
fn a_brief_is_waiting_for_a_ready_pr_that_has_one_stored() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    on_lookup(&with, &seen, 7, "aaa", || Ok(source("aaa")), |_| {});
    // #8 has none yet; #7 does; the stale one still waits.
    assert_eq!(
        waiting_numbers(&store, &[ready(7), ready(8)], None),
        vec![7]
    );
    store.mark_stale(7, "aaa").unwrap();
    assert_eq!(waiting_numbers(&store, &[ready(7)], None), vec![7]);
    // A PR that is not ready (merged, closed, a draft) is not in the list given, so nothing waits for it.
    assert!(waiting_numbers(&store, &[], None).is_empty());
}

// Unix only: Windows lacks the POSIX directory mode used to make the write fail.
#[cfg(unix)]
#[test]
fn a_stale_mark_that_fails_is_told_and_not_reported_as_staled() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    lookup(&store, &seen, &fake, "aaa");
    // The store's folder takes no writes, so the mark can't be saved.
    let folder = dir.path().join("pr-briefs");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    let told = RefCell::new(vec![]);
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    let did = on_lookup(
        &with,
        &seen,
        7,
        "bbb",
        || Ok(source("bbb")),
        |l| told.borrow_mut().push(l),
    );
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(did, Did::Failed);
    assert!(
        told.borrow()[0].contains("mark the brief stale"),
        "{told:?}"
    );
    assert!(!store.get(7, "aaa").unwrap().stale);
    // The next lookup of the same head rewrites, as after a mark that worked.
    assert_eq!(lookup(&store, &seen, &fake, "bbb"), Did::Wrote);
}

#[test]
fn a_failed_write_is_told_and_stores_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let told = RefCell::new(vec![]);
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    let did = on_lookup(
        &with,
        &seen,
        7,
        "aaa",
        || Err("no git".into()),
        |l| told.borrow_mut().push(l),
    );
    assert_eq!(did, Did::Failed);
    assert!(told.borrow()[0].contains("no git"));
    assert!(store.latest(7).is_none());
}

fn read_at(chapters: usize, head: &str) -> crate::map::UserState {
    let mut user = crate::map::UserState::default();
    let read = user.fog.reads.entry(7).or_default();
    read.lit = (0..chapters).map(|_| vec!["alpha".to_string()]).collect();
    for i in 0..chapters {
        read.chapters.insert(
            i,
            crate::fog::ChapterRead {
                head: head.into(),
                at: 1,
            },
        );
    }
    user
}

#[test]
fn a_brief_read_to_its_end_stops_waiting_until_the_pr_is_pushed_again() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    lookup(&store, &seen, &fake, "aaa");
    // Unread, or read in part: waiting.
    assert_eq!(
        waiting_numbers(&store, &[ready(7)], Some(&crate::map::UserState::default())),
        vec![7]
    );
    let mut half = read_at(2, "aaa");
    half.fog.reads.get_mut(&7).unwrap().chapters.remove(&1);
    assert_eq!(waiting_numbers(&store, &[ready(7)], Some(&half)), vec![7]);
    // Read to the end at the PR's head: nothing waits.
    let done = read_at(2, "aaa");
    assert!(waiting_numbers(&store, &[ready(7)], Some(&done)).is_empty());
    // The PR moved on after the reading: waiting again.
    let mut pushed = ready(7);
    pushed.head = "bbb".into();
    assert_eq!(waiting_numbers(&store, &[pushed], Some(&done)), vec![7]);
}

/// A writer that tells when its write starts and blocks until it is released.
struct Blocking {
    started: Mutex<std::sync::mpsc::Sender<()>>,
    release: Mutex<std::sync::mpsc::Receiver<()>>,
}
impl BriefWriter for Blocking {
    fn write(&self, _model: &str, _prompt: &str) -> Result<BriefReply, CallError> {
        self.started.lock().unwrap().send(()).unwrap();
        // A closed channel (the test is done) releases every write, the claim check's too.
        // A closed channel or a timeout both mean carry on.
        self.release.lock().unwrap().recv().ok();
        Fake::new().write("opus", "")
    }
}

#[test]
fn the_tray_is_annotated_while_a_brief_is_being_written() {
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::time::Duration;
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let briefs = PrBriefs::new(None);
    let seen = briefs.seen_of("/p");
    let (started_tx, started_rx) = channel();
    let (release_tx, release_rx) = channel();
    let blocking = Blocking {
        started: Mutex::new(started_tx),
        release: Mutex::new(release_rx),
    };
    let (done_tx, done_rx) = channel();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let claim = briefs.claim("/p", 7, true).expect("free at first");
            let with = Writing {
                writer: Some(&blocking),
                model: "opus",
                store: &store,
                reading: None,
                still: None,
            };
            on_lookup(&with, &seen, 7, "aaa", || Ok(source("aaa")), |_| {});
            drop(claim);
        });
        started_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        // The write is running: the Map view's read of the tray must not wait for it.
        scope.spawn(|| {
            let mut tray = [ready(7)];
            briefs.annotate_with("/p", &store, None, &mut tray);
            done_tx.send(tray[0].brief.clone()).unwrap();
        });
        let annotated = done_rx.recv_timeout(Duration::from_secs(3));
        drop(release_tx);
        match annotated {
            Ok(brief) => assert!(brief.unwrap().writing, "the row says it is being written"),
            Err(RecvTimeoutError::Timeout) => panic!("annotate waited for the write"),
            Err(e) => panic!("{e}"),
        }
    });
}

#[test]
fn opening_a_pr_to_write_returns_at_once_and_the_pr_stays_claimed_until_the_write_ends() {
    use std::sync::mpsc::channel;
    use std::time::Duration;
    let briefs = PrBriefs::new(None);
    let (release_tx, release_rx) = channel::<()>();
    let (done_tx, done_rx) = channel();
    let (returned_tx, returned_rx) = channel();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let opened = briefs.open_in_background("/p", 7, None, move |claim| {
                // A closed channel or a timeout both mean carry on.
                release_rx.recv_timeout(Duration::from_secs(10)).ok();
                drop(claim);
                done_tx.send(()).unwrap();
            });
            returned_tx.send(opened).unwrap();
        });
        let returned = returned_rx.recv_timeout(Duration::from_secs(3));
        assert!(returned.is_ok(), "the open waited for the write");
        assert!(matches!(
            returned.unwrap(),
            Opened::Writing { writing: true }
        ));
        assert!(
            briefs.claim("/p", 7, true).is_none(),
            "the PR is claimed while written"
        );
        // A second open meanwhile is told it is being written, and starts nothing.
        assert!(matches!(
            briefs.open_in_background("/p", 7, None, |_| panic!("a second write")),
            Opened::Writing { writing: true }
        ));
        release_tx.send(()).unwrap();
        done_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    });
    // The claim ended with the write.
    assert!(briefs.claim("/p", 7, true).is_some());
}

/// An open's write is asked until it ends (it lands or fails, and the claim drops either way); an open while a write ahead runs asks for
/// that write, which it leaves to run (spec #957).
#[test]
fn an_open_marks_its_write_asked_until_it_ends_and_asks_for_a_write_ahead_it_meets() {
    use std::sync::mpsc::channel;
    use std::time::Duration;
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let briefs = PrBriefs::new(None);
    let tray = |pr: u64| {
        let mut tray = [ready_pr(pr, "aaa")];
        briefs.annotate_with("/p", &store, None, &mut tray);
        tray[0].brief.clone().map(|b| (b.writing, b.asked))
    };
    let (release_tx, release_rx) = channel::<()>();
    let (done_tx, done_rx) = channel();
    briefs.open_in_background("/p", 7, None, move |claim| {
        release_rx.recv_timeout(Duration::from_secs(10)).ok();
        drop(claim);
        done_tx.send(()).unwrap();
    });
    assert_eq!(tray(7), Some((true, true)), "written, asked");
    release_tx.send(()).unwrap();
    done_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(tray(7), None, "the write ended: no row info is left");
    // A write ahead, then Daniel opens the PR: the write is his now.
    let ahead = briefs.claim("/p", 8, true).unwrap();
    assert_eq!(tray(8), Some((true, false)));
    briefs.open_in_background("/p", 8, None, |_| panic!("a second write"));
    assert_eq!(tray(8), Some((true, true)));
    drop(ahead);
    assert_eq!(tray(8), None);
    // A lookup that may not write says nothing, until Daniel asks for the write.
    for press in [None, Some(WriterKind::Codex)] {
        let looking = briefs.claim("/p", 9, false).unwrap();
        assert_eq!(tray(9), None);
        briefs.open_in_background("/p", 9, press, |_| panic!("a second write"));
        assert_eq!(tray(9), Some((true, true)), "a press: {press:?}");
        drop(looking);
        assert_eq!(tray(9), None);
    }
}

/// A lookup that holds a PR's claim when Daniel opens it answers the open "writing" (`open_in_background`); when the lookup then writes
/// no brief (it keeps the PR as it was, or only marks its brief stale), the open's own write starts, so the open never waits on a write that
/// is not coming. Every end the page must hear of is told (`map-landed`): a changed brief, and an open that was waiting. A press is made
/// again as a press, whatever open came after it, and after a failure or a write too: the write can be a short brief that is not the PR's story.
#[test]
fn a_lookup_that_writes_nothing_while_an_open_waits_on_it_starts_the_opens_write() {
    // The lookup's outcome, the opens that came while it held the claim (true: a press), then the open made again (true: as a press)
    // and whether the page was told.
    let rows = [
        (Did::Kept, &[][..], None, false),
        (Did::Staled, &[], None, true),
        (Did::Kept, &[false], Some(false), true),
        (Did::Staled, &[false], Some(false), true),
        (Did::Wrote, &[false], None, true),
        (Did::Failed, &[false], None, true),
        (Did::Quiet, &[false], None, true),
        (Did::Carried, &[false], None, true),
        (Did::Kept, &[true], Some(true), true),
        (Did::Kept, &[true, false], Some(true), true),
        (Did::Kept, &[false, true], Some(true), true),
        (Did::Staled, &[true], Some(true), true),
        (Did::Wrote, &[true], Some(true), true),
        (Did::Failed, &[true], Some(true), true),
        (Did::Quiet, &[true], None, true),
        (Did::Carried, &[true], None, true),
    ];
    for (did, opens, again, told) in rows {
        let briefs = PrBriefs::new(None);
        let claim = briefs.claim("/p", 7, true).unwrap();
        for press in opens {
            briefs.open_in_background("/p", 7, press.then_some(WriterKind::Codex), |_| {
                panic!("a second write")
            });
        }
        let (opened, landed) = (Cell::new(None), Cell::new(false));
        end_lookup(
            claim,
            did,
            // The press made again still names the writer it named.
            |press| opened.set(Some(press == Some(WriterKind::Codex))),
            || landed.set(true),
        );
        assert_eq!(
            (opened.get(), landed.get()),
            (again, told),
            "{did:?}, the opens waiting: {opens:?}"
        );
        assert!(
            briefs.claim("/p", 7, true).is_some(),
            "{did:?}: the claim ended"
        );
    }
    // Of two presses that named different writers, the last one's words count.
    let briefs = PrBriefs::new(None);
    let claim = briefs.claim("/p", 7, true).unwrap();
    for named in [WriterKind::Claude, WriterKind::Codex] {
        briefs.open_in_background("/p", 7, Some(named), |_| panic!("a second write"));
    }
    let again = Cell::new(None);
    end_lookup(claim, Did::Kept, |press| again.set(press), || {});
    assert_eq!(again.get(), Some(WriterKind::Codex));
}

#[test]
fn the_tray_says_when_the_write_at_the_head_failed() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let briefs = PrBriefs::new(None);
    let seen = briefs.seen_of("/p");
    let fake = Fake::new();
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    let failed = |pr: u64, head: &str| {
        let mut tray = [ready_pr(pr, head)];
        briefs.annotate_with("/p", &store, None, &mut tray);
        tray[0].brief.clone().map(|b| (b.failed, b.refused))
    };
    on_lookup(&with, &seen, 7, "aaa", || Err("no gh".into()), |_| {});
    let (broken, fine) = (Some((true, None)), Some((false, None)));
    assert_eq!(failed(7, "aaa"), broken, "a PR with no brief");
    assert_eq!(failed(7, "bbb"), None, "another head is not known to fail");
    // A stored brief whose rewrite failed.
    let mut eight = source("aaa");
    eight.meta.number = 8;
    on_lookup(&with, &seen, 8, "aaa", || Ok(eight), |_| {});
    assert!(on_open(&with, &seen, 8, "bbb", || Err("no gh".into()), |_| {}).is_err());
    assert_eq!(failed(8, "bbb"), broken);
    assert_eq!(failed(8, "aaa"), fine);
    // One plotkeeper stopped says why, until it is written.
    let stopping = Stopping(RefCell::new(None));
    let stopped = Writing {
        writer: Some(&stopping),
        ..with
    };
    let mut nine = source("aaa");
    nine.meta.number = 9;
    let locks = "Codex 0.180.0 can't confirm that its tools are off, so nothing was sent.";
    stopping.0.replace(Some(CallError::Locks(locks.into())));
    on_lookup(&stopped, &seen, 9, "aaa", || Ok(nine.clone()), |_| {});
    assert_eq!(failed(9, "aaa"), Some((true, Some(locks.into()))));
    stopping.0.replace(Some(CallError::NotSent(CheckFailed)));
    assert!(on_open(&stopped, &seen, 9, "aaa", || Ok(nine.clone()), |_| {}).is_err());
    assert_eq!(failed(9, "aaa"), Some((true, Some(NOT_SENT.into()))));
    stopping.0.take();
    on_open(&stopped, &seen, 9, "aaa", || Ok(nine), |_| {}).unwrap();
    assert_eq!(failed(9, "aaa"), fine);
}

/// What the page says of a write the secret check stopped.
const NOT_SENT: &str = "Not sent: the secret check failed.";

/// `Fake`, while plotkeeper stops each of its calls for this.
struct Stopping(RefCell<Option<CallError>>);

impl BriefWriter for Stopping {
    fn write(&self, model: &str, prompt: &str) -> Result<BriefReply, CallError> {
        if let Some(why) = self.0.borrow().clone() {
            return Err(why);
        }
        Fake::new().write(model, prompt)
    }
}

/// The write running for a PR as the tray is annotated.
#[derive(Clone, Copy, Debug)]
enum Running {
    Nothing,
    Ahead,
    Asked,
}

/// The tray's brief info of #7 (spec #957): the chapters read and `read` are counted at the stored brief's head, the brief Daniel can
/// see, and a write is marked asked only when an open of Daniel's started it.
#[test]
fn the_tray_counts_chapter_reads_at_the_stored_briefs_head_and_marks_an_asked_write() {
    use Running::{Ahead, Asked, Nothing};
    // Each row: the heads stored, oldest first, the newest stale or not; the PR's head; each chapter read at a head; the write running.
    // Then the chapters read, read, and asked.
    #[allow(clippy::type_complexity, reason = "a table's row")]
    let rows: [(&str, BriefInfo, (&[usize], bool, bool)); 9] = [
        (
            "none read",
            tray_of(&["aaa"], false, "aaa", &[], Nothing),
            (&[], false, false),
        ),
        (
            "one of two read at the stored head",
            tray_of(&["aaa"], false, "aaa", &[(0, "aaa")], Nothing),
            (&[0], false, false),
        ),
        (
            "both read at the stored head",
            tray_of(&["aaa"], false, "aaa", &[(0, "aaa"), (1, "aaa")], Nothing),
            (&[0, 1], true, false),
        ),
        (
            "reads at an older head do not count for a newer brief",
            tray_of(
                &["aaa", "bbb"],
                false,
                "bbb",
                &[(0, "aaa"), (1, "aaa")],
                Nothing,
            ),
            (&[], false, false),
        ),
        (
            "only the read at the newer brief's head counts",
            tray_of(
                &["aaa", "bbb"],
                false,
                "bbb",
                &[(0, "aaa"), (1, "bbb")],
                Nothing,
            ),
            (&[1], false, false),
        ),
        (
            "reads at the stored head count when the PR moved on",
            tray_of(&["aaa"], true, "bbb", &[(0, "aaa"), (1, "aaa")], Nothing),
            (&[0, 1], true, false),
        ),
        (
            "a write ahead is not asked",
            tray_of(&["aaa"], true, "bbb", &[], Ahead),
            (&[], false, false),
        ),
        (
            "a write Daniel opened is asked",
            tray_of(&["aaa"], true, "bbb", &[], Asked),
            (&[], false, true),
        ),
        (
            "an asked write with no brief stored",
            tray_of(&[], false, "aaa", &[], Asked),
            (&[], false, true),
        ),
    ];
    for (case, info, (chapters_read, read, asked)) in rows {
        assert_eq!(
            (info.chapters_read.as_slice(), info.read, info.asked),
            (chapters_read, read, asked),
            "{case}"
        );
    }
}

/// The tray's brief info of #7 at PR head `head`, with a two-chapter brief stored at each of `stored` (oldest first, the newest marked
/// `stale`), each of `reads` a chapter read at a head, and the write `running`.
fn tray_of(
    stored: &[&str],
    stale: bool,
    head: &str,
    reads: &[(usize, &str)],
    running: Running,
) -> BriefInfo {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    for (i, at) in stored.iter().enumerate() {
        let mut brief = StoredBrief {
            pr: 7,
            head: at.to_string(),
            written_at: 1 + i as u64,
            stale: stale && i + 1 == stored.len(),
            ..StoredBrief::default()
        };
        brief.brief.chapters = vec![Default::default(), Default::default()];
        store.put(&brief).unwrap();
    }
    let mut user = crate::map::UserState::default();
    let read = user.fog.reads.entry(7).or_default();
    read.lit = vec![vec!["alpha".into()], vec!["alpha".into()]];
    for (chapter, at) in reads {
        read.chapters.insert(
            *chapter,
            crate::fog::ChapterRead {
                head: at.to_string(),
                at: 1,
            },
        );
    }
    let briefs = PrBriefs::new(None);
    let _claim = match running {
        Running::Nothing => None,
        Running::Ahead => briefs.claim("/p", 7, true),
        Running::Asked => briefs.claim_asked("/p", 7, None),
    };
    let mut tray = [ready_pr(7, head)];
    briefs.annotate_with("/p", &store, Some(&user), &mut tray);
    tray[0].brief.clone().expect("the PR has brief info")
}

#[test]
fn a_failed_write_is_not_retried_at_the_same_head_until_the_brief_is_opened() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    let sourced = Cell::new(0);
    let failing = || {
        sourced.set(sourced.get() + 1);
        Err("no git".to_string())
    };
    assert_eq!(
        on_lookup(&with, &seen, 7, "aaa", failing, |_| {}),
        Did::Failed
    );
    assert_eq!(
        on_lookup(&with, &seen, 7, "aaa", failing, |_| {}),
        Did::Kept
    );
    assert_eq!(sourced.get(), 1, "the second lookup did not try again");
    // A new head is tried.
    assert_eq!(
        on_lookup(&with, &seen, 7, "bbb", failing, |_| {}),
        Did::Failed
    );
    assert_eq!(sourced.get(), 2);
    // Opening the brief is Daniel asking: it tries, and a success is stored.
    assert!(on_open(&with, &seen, 7, "bbb", || Ok(source("bbb")), |_| {}).is_ok());
    assert!(store.get(7, "bbb").is_some());
}

#[test]
fn the_parts_a_chapter_lights_are_its_steps_not_its_declared_parts() {
    let step = |on: &[&str]| studio_understanding::pr_brief::Step {
        on: on.iter().map(ToString::to_string).collect(),
        ..Default::default()
    };
    let chapter = |parts: &[&str], steps: Vec<_>| studio_understanding::pr_brief::Chapter {
        parts: parts.iter().map(ToString::to_string).collect(),
        steps,
        ..Default::default()
    };
    let brief = studio_understanding::pr_brief::Brief {
        chapters: vec![
            // A single story declares "story" and lights real parts through its steps.
            chapter(&["story"], vec![step(&["alpha"]), step(&["beta", "alpha"])]),
            // A chapter lights a part it did not declare.
            chapter(&["beta"], vec![step(&["beta"]), step(&["writer"])]),
        ],
        ..Default::default()
    };
    assert_eq!(
        lit_parts(&brief),
        vec![vec!["alpha", "beta"], vec!["beta", "writer"]]
    );
}

#[test]
fn a_write_that_panics_leaves_the_pr_free_to_write_again() {
    let briefs = PrBriefs::new(None);
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _claim = briefs.claim("/p", 7, true).expect("free at first");
        assert!(
            briefs.claim("/p", 7, true).is_none(),
            "claimed while written"
        );
        panic!("the writer died");
    }));
    assert!(panicked.is_err());
    assert!(
        briefs.claim("/p", 7, true).is_some(),
        "the claim ended with the panic"
    );
}

fn ready_pr(number: u64, head: &str) -> Ready {
    Ready {
        number,
        title: format!("PR {number}"),
        head: head.into(),
        branch: String::new(),
        brief: None,
    }
}

const HOUR: u64 = 3_600_000;
const NOW: u64 = 100 * HOUR;

/// The lookup the first start gives `ready`, with each head `ago` hours old, the window 2 hours.
fn at_start(startup: &mut Startup, ready: &[Ready], ago: &[(&str, u64)]) -> Vec<u64> {
    let head_ms = |pr: &Ready| {
        ago.iter()
            .find(|(h, _)| *h == pr.head)
            .map(|(_, hours)| NOW - hours * HOUR)
    };
    startup.allowed("/p", true, ready, &head_ms, NOW, 2 * HOUR, &|_| false)
}

#[test]
fn at_start_at_most_three_ready_prs_whose_head_moved_within_the_window_are_written_newest_head_first()
 {
    let ready: Vec<Ready> = (1..=6).map(|n| ready_pr(n, &format!("h{n}"))).collect();
    // PR 5's head is the newest, then 2, 4, 1; PR 3 is outside the 2-hour window and PR 6 has no known head time.
    let ago = [("h1", 1), ("h2", 0), ("h3", 5), ("h4", 1), ("h5", 0)];
    let mut startup = Startup::default();
    let mut written = at_start(&mut startup, &ready, &ago);
    written.sort();
    // The two heads made now, then the newer PR of the two made an hour ago; 3 is outside the window, 6 has no head time.
    assert_eq!(written, [2, 4, 5]);
    assert_eq!(START_BRIEFS, 3);
}

#[test]
fn a_pr_left_for_opening_at_start_is_not_written_by_later_lookups_but_one_that_becomes_ready_is() {
    let mut startup = Startup::default();
    let first = [ready_pr(1, "h1"), ready_pr(2, "h2")];
    let ago = [("h1", 0), ("h2", 9), ("h4", 0)];
    assert_eq!(at_start(&mut startup, &first, &ago), [1]);
    // The next lookup finds PR 2 again, with a new head: still left for opening; PR 4 became ready while running.
    let second = [ready_pr(1, "h1"), ready_pr(2, "h2b"), ready_pr(4, "h4")];
    let later = startup.allowed("/p", true, &second, &|_| None, NOW, 2 * HOUR, &|_| false);
    assert_eq!(later, [1, 4]);
    // PR 2 leaves the ready list and comes back: it became ready while running.
    startup.allowed(
        "/p",
        true,
        &[ready_pr(1, "h1")],
        &|_| None,
        NOW,
        2 * HOUR,
        &|_| false,
    );
    let back = startup.allowed("/p", true, &second, &|_| None, NOW, 2 * HOUR, &|_| false);
    assert_eq!(back, [1, 2, 4]);
}

#[test]
fn a_pr_whose_brief_is_not_fresh_counts_toward_the_start_cap_and_projects_start_on_their_own() {
    let mut startup = Startup::default();
    // PR 1's brief is of its head; 2, 3, 4 and 6 have a brief of an older head (or one marked stale); 5 has none.
    let ready: Vec<Ready> = (1..=6).map(|n| ready_pr(n, &format!("h{n}"))).collect();
    let ago = [
        ("h1", 9),
        ("h2", 0),
        ("h3", 1),
        ("h4", 1),
        ("h5", 0),
        ("h6", 9),
    ];
    let head_ms = |pr: &Ready| {
        ago.iter()
            .find(|(h, _)| *h == pr.head)
            .map(|(_, hours)| NOW - hours * HOUR)
    };
    let fresh = |pr: &Ready| pr.number == 1;
    // Rewrites count toward the cap: the newest heads 5 and 2, then 4 (the newer of the two an hour old). 3 and 6 stay stale
    // until opened; 1 is looked at and kept.
    let first = startup.allowed("/p", true, &ready, &head_ms, NOW, 2 * HOUR, &fresh);
    assert_eq!(first, [1, 2, 4, 5]);
    let again = startup.allowed("/p", true, &ready, &head_ms, NOW, 2 * HOUR, &fresh);
    assert_eq!(again, [1, 2, 4, 5]);
    // Another project's first lookup is its own start.
    let other = startup.allowed(
        "/q",
        true,
        &[ready_pr(1, "h1")],
        &|_| Some(NOW),
        NOW,
        2 * HOUR,
        &|_| false,
    );
    assert_eq!(other, [1]);
}

#[test]
fn a_pr_left_for_opening_is_looked_at_as_usual_once_its_brief_was_written() {
    let mut startup = Startup::default();
    let ready = [ready_pr(3, "h3")];
    let old = |_: &Ready| Some(NOW - 9 * HOUR);
    assert!(
        startup
            .allowed("/p", true, &ready, &old, NOW, 2 * HOUR, &|_| false)
            .is_empty()
    );
    // Daniel opened it and its brief was written.
    assert_eq!(
        startup.allowed("/p", true, &ready, &old, NOW, 2 * HOUR, &|_| true),
        [3]
    );
    // A later push: the lookups stale and rewrite it as for any PR.
    let pushed = [ready_pr(3, "h3b")];
    assert_eq!(
        startup.allowed("/p", true, &pushed, &old, NOW, 2 * HOUR, &|_| false),
        [3]
    );
}

#[test]
fn a_brief_of_an_older_head_or_marked_stale_is_not_fresh() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    assert!(!has_fresh_brief(&store, &ready_pr(7, "aaa"), true));
    lookup(&store, &seen, &fake, "aaa");
    assert!(has_fresh_brief(&store, &ready_pr(7, "aaa"), true));
    assert!(!has_fresh_brief(&store, &ready_pr(7, "bbb"), true));
    store.mark_stale(7, "aaa").unwrap();
    assert!(!has_fresh_brief(&store, &ready_pr(7, "aaa"), true));
}

#[test]
fn a_first_lookup_that_gh_did_not_answer_does_not_spend_the_start() {
    let mut startup = Startup::default();
    let ready: Vec<Ready> = (1..=5).map(|n| ready_pr(n, &format!("h{n}"))).collect();
    let old = |_: &Ready| Some(NOW - 9 * HOUR);
    // `gh` did not answer at start: nothing is known to be open, and nothing is written.
    assert!(
        startup
            .allowed("/p", false, &[], &old, NOW, 2 * HOUR, &|_| false)
            .is_empty()
    );
    // The first lookup that answers is the start: every head is old, so all wait to be opened.
    let first = startup.allowed("/p", true, &ready, &old, NOW, 2 * HOUR, &|_| false);
    assert!(first.is_empty(), "the start cap still holds: {first:?}");
}

// ---- Since you read: a new head after a full read (spec #477, part B).

const REPO_MAP: &str = r#"{ "version": 1,
  "parts": [{ "id": "alpha", "name": "Alpha", "caption": "c", "description": "d", "tier": "core", "paths": ["alpha/"] }],
  "actors": [], "links": [], "ignored": ["docs/"], "laws": [], "flows": [] }"#;

/// A repository whose `main` holds the map and alpha's file, and a PR branch `pr` with one commit on alpha.
struct Repo {
    dir: tempfile::TempDir,
    path: String,
}
impl Repo {
    fn new() -> Repo {
        let (dir, path) = studio_test_support::repo();
        let repo = Repo { dir, path };
        repo.commit(&[
            ("system-map.json", REPO_MAP),
            ("alpha/a.rs", "1"),
            ("docs/d.md", "1"),
        ]);
        repo.git(&["checkout", "-q", "-b", "pr"]);
        repo.commit(&[("alpha/a.rs", "2")]);
        repo
    }
    /// As [`Repo::new`], but the repository never committed its map: it is only in the checkout, kept out of git (#753, "PR
    /// briefs while the map is not committed").
    fn uncommitted() -> Repo {
        let (dir, path) = studio_test_support::repo();
        let repo = Repo { dir, path };
        std::fs::write(
            repo.dir.path().join(".git/info/exclude"),
            "system-map.json\n",
        )
        .unwrap();
        std::fs::write(repo.dir.path().join("system-map.json"), REPO_MAP).unwrap();
        repo.commit(&[("alpha/a.rs", "1"), ("docs/d.md", "1")]);
        repo.git(&["checkout", "-q", "-b", "pr"]);
        repo.commit(&[("alpha/a.rs", "2")]);
        repo
    }
    fn git(&self, args: &[&str]) -> String {
        studio_test_support::git(self.dir.path(), args)
    }
    fn commit(&self, files: &[(&str, &str)]) -> String {
        for (name, text) in files {
            let path = self.dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "change"]);
        self.head()
    }
    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }
    /// Main moves on with a commit of its own, and the branch is rebased onto it.
    fn rebase(&self) -> String {
        self.git(&["checkout", "-q", "main"]);
        self.commit(&[("docs/main.md", "main")]);
        self.git(&["checkout", "-q", "pr"]);
        self.git(&["rebase", "-q", "main"]);
        self.head()
    }
    fn push(&self, read: Option<&crate::fog::PrRead>, old: &str, new: &str) -> Push {
        push_of(
            Path::new(&self.path),
            "main",
            read,
            &Default::default(),
            7,
            old,
            new,
        )
        .0
    }
}

/// A read of a brief of `chapters` chapters, each lighting alpha, with chapter `i` read at `heads[i]` (none for "").
fn read_of(chapters: usize, heads: &[&str]) -> crate::fog::PrRead {
    let mut read = crate::fog::PrRead {
        lit: (0..chapters).map(|_| vec!["alpha".to_string()]).collect(),
        ..Default::default()
    };
    for (i, head) in heads.iter().enumerate().filter(|(_, h)| !h.is_empty()) {
        read.chapters.insert(
            i,
            crate::fog::ChapterRead {
                head: head.to_string(),
                at: 1 + i as u64,
            },
        );
    }
    read
}

#[test]
fn a_push_after_a_full_read_that_fogs_nothing_carries_the_read_over() {
    // The map committed, and the map only in the checkout, which places the push as it places the brief.
    for (name, repo) in [
        ("committed", Repo::new()),
        ("in the checkout", Repo::uncommitted()),
    ] {
        let h1 = repo.head();
        let h2 = repo.commit(&[("docs/d.md", "2")]);
        let push = repo.push(Some(&read_of(1, &[&h1])), &h1, &h2);
        assert_eq!(push, Push::Quiet, "{name}");
        assert_eq!(
            push.note().as_deref(),
            Some("New push touched nothing on your map"),
            "{name}"
        );
    }
}

#[test]
fn a_rebase_that_drops_or_changes_a_commit_rewrites_the_brief() {
    let repo = Repo::new();
    repo.commit(&[("alpha/b.rs", "1")]);
    let h1 = repo.head();
    let read = read_of(1, &[&h1]);
    // The branch is rebuilt on a moved main with only its second commit: the counts differ.
    repo.git(&["checkout", "-q", "main"]);
    repo.commit(&[("docs/main.md", "main")]);
    repo.git(&["checkout", "-q", "-B", "pr"]);
    repo.git(&["cherry-pick", &h1]);
    let dropped = repo.head();
    assert_eq!(
        repo.push(Some(&read), &h1, &dropped),
        Push::Rewrite(Some(REBASED.into()))
    );
    // The branch rebuilt with as many commits, one of them a different patch.
    repo.git(&["checkout", "-q", "-B", "pr", "main"]);
    repo.commit(&[("alpha/a.rs", "other")]);
    let changed = repo.commit(&[("alpha/b.rs", "1")]);
    assert_eq!(
        repo.push(Some(&read), &h1, &changed),
        Push::Rewrite(Some(REBASED.into()))
    );
}

#[test]
fn merging_main_into_the_branch_is_judged_by_the_prs_own_commits_not_mains() {
    let repo = Repo::new();
    let h1 = repo.head();
    let read = read_of(1, &[&h1]);
    // Main changes alpha, which would fog, and is merged into the branch: the PR's own commits are as they were.
    repo.git(&["checkout", "-q", "main"]);
    repo.commit(&[("alpha/main.rs", "main")]);
    repo.git(&["checkout", "-q", "pr"]);
    repo.git(&["merge", "-q", "--no-edit", "main"]);
    let merged = repo.head();
    let push = repo.push(Some(&read), &h1, &merged);
    assert_eq!(push, Push::Merged);
    assert_eq!(
        push.note().as_deref(),
        Some("Main merged into the branch, nothing new in the PR")
    );
    // A merge that also edits the PR's own file: its non-merge commits are the same, but the PR's diff is not.
    repo.git(&["reset", "-q", "--hard", &h1]);
    repo.git(&["merge", "-q", "--no-commit", "main"]);
    std::fs::write(repo.dir.path().join("alpha/a.rs"), "edited in the merge").unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "--no-edit"]);
    let edited = repo.head();
    assert_eq!(
        repo.push(Some(&read), &h1, &edited),
        Push::Rewrite(Some(MERGED.into()))
    );
    repo.git(&["reset", "-q", "--hard", &merged]);
    // A commit of the PR's own on top of the merge: the full brief is rewritten, saying why.
    let more = repo.commit(&[("alpha/a.rs", "3")]);
    assert_eq!(
        repo.push(Some(&read), &h1, &more),
        Push::Rewrite(Some(MERGED.into()))
    );
}

#[test]
fn a_push_whose_diff_cannot_be_gathered_rewrites_a_read_brief_with_a_note() {
    let repo = Repo::new();
    let h1 = repo.head();
    // The new head's map does not parse, so what the push fogs cannot be told.
    let h2 = repo.commit(&[("system-map.json", "{ not a map")]);
    assert_eq!(
        repo.push(Some(&read_of(1, &[&h1])), &h1, &h2),
        Push::Rewrite(Some("Rewritten after a new push".into()))
    );
}

#[test]
fn a_missing_old_head_rewrites_the_brief() {
    let repo = Repo::new();
    let gone = "0".repeat(40);
    let h2 = repo.head();
    assert_eq!(
        repo.push(Some(&read_of(1, &[&gone])), &gone, &h2),
        Push::Rewrite(Some(REBASED.into()))
    );
}

#[test]
fn a_partial_read_rewrites_the_brief_and_says_how_much_was_read() {
    let repo = Repo::new();
    let h0 = repo.git(&["rev-parse", "HEAD~1"]);
    let h1 = repo.head();
    let h2 = repo.commit(&[("docs/d.md", "2")]);
    let note = |read: &crate::fog::PrRead| repo.push(Some(read), &h1, &h2);
    let one_of_two = Push::Rewrite(Some(
        "Rewritten after a new push; you had read 1 of 2".into(),
    ));
    assert_eq!(note(&read_of(2, &[&h1, ""])), one_of_two);
    // The lit parts did not change, so an earlier chapter's read stayed at its old head: not fully read at H1.
    assert_eq!(note(&read_of(2, &[&h0, &h1])), one_of_two);
    // Nothing read: the rewrite has no note.
    assert_eq!(note(&read_of(2, &[])), Push::Rewrite(None));
    assert_eq!(repo.push(None, &h1, &h2), Push::Rewrite(None));
}

/// A fake `gh` that says PR 7 is by `author` and that `me` is logged in, fails on an empty login, and records each call.
pub(crate) fn fake_gh(dir: &Path, author: &str, me: &str) -> std::path::PathBuf {
    use studio_test_support::fake::{Behaviour, fake_by_args};

    let login = |name: &str| Behaviour {
        stdout: format!("{name}\n"),
        code: i32::from(name.is_empty()),
        ..Behaviour::default()
    };
    fake_by_args(
        dir,
        "gh",
        &Behaviour {
            code: 1,
            record: true,
            ..Behaviour::default()
        },
        &[
            (
                &[
                    "pr",
                    "view",
                    "7",
                    "--json",
                    "author",
                    "--jq",
                    ".author.login",
                ],
                login(author),
            ),
            (&["api", "user", "--jq", ".login"], login(me)),
        ],
    )
}

/// [`fake_gh`] of a PR by someone other than Daniel, as a [`GitReading`] names it.
fn others_gh(dir: &Path) -> String {
    let gh = fake_gh(dir, "someone", "daniel");
    gh.to_string_lossy().into_owned()
}

/// Daniel's read kept in a state file, as the server's `Reading`.
struct Rig {
    repo: Repo,
    state: tempfile::TempDir,
    store_dir: tempfile::TempDir,
}
impl Rig {
    fn new() -> Rig {
        Rig {
            repo: Repo::new(),
            state: tempfile::tempdir().unwrap(),
            store_dir: tempfile::tempdir().unwrap(),
        }
    }
    fn reading(&self) -> GitReading {
        GitReading {
            project: self.repo.path.clone(),
            file: self.state.path().join("map-state.json"),
            reference: Some("main".into()),
            gh: others_gh(self.state.path()),
        }
    }
    fn user(&self) -> crate::map::UserState {
        crate::map::read_user(&self.reading().file, &self.repo.path)
    }
}

#[test]
fn after_a_carry_over_the_pr_stops_waiting_and_the_next_lookup_keeps_the_copied_brief() {
    let rig = Rig::new();
    let store = BriefStore::open(rig.store_dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let reading = rig.reading();
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: Some(&reading),
        still: None,
    };
    let look = |head: &str| on_lookup(&with, &seen, 7, head, || Ok(source(head)), |_| {});
    let h1 = rig.repo.head();
    assert_eq!(look(&h1), Did::Wrote);
    let calls = fake.0.get();
    let lit = lit_parts(&store.get(7, &h1).unwrap().brief);
    crate::fog::mark_read(&reading.file, &rig.repo.path, 7, 0, &h1, lit.clone(), 1).unwrap();
    let h2 = rig.repo.rebase();
    assert_eq!(look(&h2), Did::Carried);
    let copied = store
        .get(7, &h2)
        .expect("the brief is copied to the new head");
    assert_eq!((copied.head.as_str(), copied.stale), (h2.as_str(), false));
    assert_eq!(store.latest(7).unwrap().head, h2);
    assert_eq!(rig.user().fog.reads[&7].lit, lit, "the lit parts are kept");
    assert!(waiting_numbers(&store, &[ready_pr(7, &h2)], Some(&rig.user())).is_empty());
    assert_eq!(look(&h2), Did::Kept);
    assert_eq!(look(&h2), Did::Kept);
    assert_eq!(fake.0.get(), calls, "the writer was not asked again");
    // The tray says why the read carried over.
    let briefs = PrBriefs::new(None);
    *briefs.seen_of("/p").lock().unwrap() = std::mem::take(&mut *seen.lock().unwrap());
    let mut tray = [ready_pr(7, &h2)];
    briefs.annotate_with("/p", &store, Some(&rig.user()), &mut tray);
    let info = tray[0].brief.clone().unwrap();
    assert_eq!(
        info.note.as_deref(),
        Some("Rebased onto main, nothing new in the PR")
    );
    assert!(info.read && !info.stale);
}

#[test]
fn a_carried_brief_holds_the_link_evidence_and_map_problems_of_the_new_head() {
    let rig = Rig::new();
    let store = BriefStore::open(rig.store_dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let reading = rig.reading();
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: Some(&reading),
        still: None,
    };
    let part = |id: &str| {
        serde_json::json!({ "id": id, "name": id, "caption": "c", "purpose": "p", "holds": [], "tier": "core",
                            "paths": [format!("{id}/")] })
    };
    let mut map = serde_json::json!({
        "version": 2, "extractors": ["typescript-imports"],
        "parts": [part("alpha"), part("beta")], "actors": [],
        "links": [],
        "ignored": ["system-map.json", "docs/"], "laws": [], "flows": []
    });
    rig.repo.git(&["checkout", "-q", "main"]);
    rig.repo.commit(&[
        ("system-map.json", &map.to_string()),
        ("alpha/a.ts", "// old file\n"),
        ("beta/b.ts", "export const b = 1;\n"),
    ]);
    rig.repo.git(&["checkout", "-q", "pr"]);
    rig.repo.git(&["rebase", "-q", "main"]);
    map["links"] = serde_json::json!([{ "id": "alpha-beta", "from": "alpha", "to": "beta", "kind": "import" }]);
    // The PR adds the link and its one import.
    let h1 = rig.repo.commit(&[
        ("system-map.json", &map.to_string()),
        ("alpha/a.ts", "import { b } from \"../beta/b\";\n"),
    ]);
    let at = |head: &str| gathered(&rig.repo.path, source(head).meta, false);
    assert_eq!(
        on_lookup(&with, &seen, 7, &h1, || at(&h1), |_| {}),
        Did::Wrote
    );
    let first = store.get(7, &h1).unwrap();
    assert_eq!(
        first.loosenings.len(),
        1,
        "the PR added a link for a new import in an existing file"
    );
    assert_eq!(first.loosenings[0].owners[0].id, "alpha-beta");
    let lit = lit_parts(&first.brief);
    crate::fog::mark_read(&reading.file, &rig.repo.path, 7, 0, &h1, lit, 1).unwrap();
    // Main gains a second import of beta, and the PR is rebased onto it: the read carries over.
    rig.repo.git(&["checkout", "-q", "main"]);
    rig.repo.commit(&[
        ("alpha/z.ts", "// z\nimport { b } from \"../beta/b\";\n"),
        // A file no part owns: the map check fails at the new head (#641).
        ("stray/s.ts", "export const s = 1;\n"),
    ]);
    rig.repo.git(&["checkout", "-q", "pr"]);
    rig.repo.git(&["rebase", "-q", "main"]);
    let h2 = rig.repo.head();
    assert_eq!(
        on_lookup(&with, &seen, 7, &h2, || at(&h2), |_| {}),
        Did::Carried
    );
    let site = |file: &str, line: u32| ImportSite {
        file: file.into(),
        line: Some(line),
    };
    let carried = store.get(7, &h2).unwrap();
    assert_eq!(
        carried.link_evidence,
        [LinkEvidence {
            link: "alpha-beta".into(),
            sites: vec![site("alpha/a.ts", 1), site("alpha/z.ts", 2)],
        }]
    );
    assert!(
        carried.loosenings.is_empty(),
        "the missing link already breaks the new base"
    );
    assert!(first.map_problems.is_empty());
    assert_eq!(carried.map_problems.len(), 1, "{:?}", carried.map_problems);
    assert!(carried.map_problems[0].contains("stray/s.ts"));
    // Whether the head is Daniel's was asked of the reading's own `gh`, never the real one.
    let calls: Vec<_> = studio_test_support::fake::calls(Path::new(&reading.gh))
        .into_iter()
        .map(|call| call.args)
        .collect();
    assert!(
        calls
            .iter()
            .any(|args| args.starts_with(&["pr".into(), "view".into(), "7".into()])),
        "{calls:?}"
    );
}

#[test]
fn a_push_that_does_not_carry_stales_the_brief_as_before_and_the_tray_says_why() {
    let rig = Rig::new();
    let store = BriefStore::open(rig.store_dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let reading = rig.reading();
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: Some(&reading),
        still: None,
    };
    let h1 = rig.repo.head();
    on_lookup(&with, &seen, 7, &h1, || Ok(source(&h1)), |_| {});
    let h2 = rig.repo.rebase();
    // Never read: the brief is rewritten, with no note.
    assert_eq!(
        on_lookup(&with, &seen, 7, &h2, || Ok(source(&h2)), |_| {}),
        Did::Staled
    );
    let opened = on_open(&with, &seen, 7, &h2, || Ok(source(&h2)), |_| {}).unwrap();
    assert_eq!(opened.head, h2);
    // Read in full at H2, then a push the branch does not descend from.
    let lit = lit_parts(&opened.brief);
    crate::fog::mark_read(&reading.file, &rig.repo.path, 7, 0, &h2, lit, 2).unwrap();
    rig.repo.git(&["checkout", "-q", "-B", "pr", "main"]);
    let h3 = rig.repo.commit(&[("alpha/a.rs", "4")]);
    assert_eq!(
        on_lookup(&with, &seen, 7, &h3, || Ok(source(&h3)), |_| {}),
        Did::Staled
    );
    let briefs = PrBriefs::new(None);
    *briefs.seen_of("/p").lock().unwrap() = std::mem::take(&mut *seen.lock().unwrap());
    let mut tray = [ready_pr(7, &h3)];
    briefs.annotate_with("/p", &store, Some(&rig.user()), &mut tray);
    assert_eq!(
        tray[0].brief.clone().unwrap().note.as_deref(),
        Some(REBASED)
    );
}

#[test]
fn a_read_finished_at_the_old_head_after_a_push_was_judged_still_carries_over() {
    let rig = Rig::new();
    let store = BriefStore::open(rig.store_dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let reading = rig.reading();
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: Some(&reading),
        still: None,
    };
    let h1 = rig.repo.head();
    on_lookup(&with, &seen, 7, &h1, || Ok(source(&h1)), |_| {});
    let lit = vec![vec!["alpha".to_string()], vec!["alpha".to_string()]];
    let read = |chapter| {
        crate::fog::mark_read(
            &reading.file,
            &rig.repo.path,
            7,
            chapter,
            &h1,
            lit.clone(),
            1,
        )
        .unwrap()
    };
    read(0);
    // A push that fogs nothing, seen while one chapter of two is read: the brief would be rewritten.
    let h2 = rig.repo.commit(&[("docs/d.md", "2")]);
    assert_eq!(
        on_lookup(&with, &seen, 7, &h2, || Ok(source(&h2)), |_| {}),
        Did::Staled
    );
    // Daniel finishes the brief at H1 before it is rewritten: the read carries over.
    read(1);
    assert_eq!(
        on_lookup(&with, &seen, 7, &h2, || Ok(source(&h2)), |_| {}),
        Did::Carried
    );
}

// ---- The since story (#497).

#[test]
fn a_push_that_fogs_something_after_a_full_read_writes_a_since_story_apart_and_the_full_brief_as_before()
 {
    let rig = Rig::new();
    let store = BriefStore::open(rig.store_dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let reading = rig.reading();
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: Some(&reading),
        still: None,
    };
    let loosenings = vec![studio_understanding::pr_brief::Loosening {
        problem: "a cleared problem".into(),
        owners: vec![],
    }];
    let look = |head: &str| {
        on_lookup(
            &with,
            &seen,
            7,
            head,
            || {
                Ok(PrSource {
                    loosenings: loosenings.clone(),
                    ..source(head)
                })
            },
            |_| {},
        )
    };
    let h1 = rig.repo.head();
    assert_eq!(look(&h1), Did::Wrote);
    let lit = lit_parts(&store.get(7, &h1).unwrap().brief);
    crate::fog::mark_read(&reading.file, &rig.repo.path, 7, 0, &h1, lit, 1).unwrap();
    let h2 = rig.repo.commit(&[("alpha/a.rs", "3")]);
    assert_eq!(look(&h2), Did::Staled);
    assert_eq!(look(&h2), Did::Wrote);
    let (from, story) = store.since(7, &h2).expect("the since story is stored");
    assert_eq!(
        (from.as_str(), story.head.as_str()),
        (h1.as_str(), h2.as_str())
    );
    assert_eq!(
        store.latest(7).unwrap().head,
        h2,
        "the latest brief is the full one at H2"
    );
    assert_eq!(story.loosenings, loosenings);
    assert_eq!(store.get(7, &h2).unwrap().loosenings, loosenings);
    // The tray opens the story first.
    let briefs = PrBriefs::new(None);
    *briefs.seen_of("/p").lock().unwrap() = std::mem::take(&mut *seen.lock().unwrap());
    let mut tray = [ready_pr(7, &h2)];
    briefs.annotate_with("/p", &store, Some(&rig.user()), &mut tray);
    let info = tray[0].brief.clone().unwrap();
    assert_eq!(info.since.as_deref(), Some("Alpha"));
    assert!(info.since_chapters.is_empty(), "a single story has one row");
    // A story of two chapters has a tray row for each.
    let mut two = story.clone();
    let chapter = two.brief.chapters[0].clone();
    two.brief.chapters = vec![
        studio_understanding::pr_brief::Chapter {
            title: "The read".into(),
            ..chapter.clone()
        },
        studio_understanding::pr_brief::Chapter {
            title: "The fog".into(),
            ..chapter
        },
    ];
    store.put_since(&from, &two).unwrap();
    briefs.annotate_with("/p", &store, Some(&rig.user()), &mut tray);
    assert_eq!(
        tray[0].brief.clone().unwrap().since_chapters,
        ["The read", "The fog"]
    );
}

#[test]
fn opening_the_since_case_writes_the_story_first_and_reading_it_to_the_end_carries_every_chapters_read_over()
 {
    let rig = Rig::new();
    let store = BriefStore::open(rig.store_dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let reading = rig.reading();
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: Some(&reading),
        still: None,
    };
    let h1 = rig.repo.head();
    on_lookup(&with, &seen, 7, &h1, || Ok(source(&h1)), |_| {});
    // A brief of two chapters, both read at H1.
    let lit = vec![vec!["alpha".to_string()], vec!["alpha".to_string()]];
    for chapter in 0..2 {
        crate::fog::mark_read(
            &reading.file,
            &rig.repo.path,
            7,
            chapter,
            &h1,
            lit.clone(),
            1,
        )
        .unwrap();
    }
    let h2 = rig.repo.commit(&[("alpha/a.rs", "3")]);
    assert_eq!(
        on_lookup(&with, &seen, 7, &h2, || Ok(source(&h2)), |_| {}),
        Did::Staled
    );
    let landed = Cell::new(false);
    let story = on_open_since(
        &with,
        &seen,
        7,
        &h2,
        || Ok(source(&h2)),
        || {
            // The story opens before the full brief is written.
            assert!(store.since(7, &h2).is_some() && store.get(7, &h2).is_none());
            landed.set(true);
            true
        },
        |_| {},
    )
    .expect("the since case has a story")
    .unwrap();
    assert!(landed.get(), "the story was told before the full brief");
    assert_eq!(store.since(7, &h2).map(|(from, _)| from), Some(h1.clone()));
    assert_eq!(story.head, h2);
    assert!(
        store.get(7, &h2).is_some_and(|b| !b.stale),
        "the full brief at H2 is written after the story"
    );
    // Opened again, the stored story is read as it is.
    let calls = fake.0.get();
    on_open_since(&with, &seen, 7, &h2, || Ok(source(&h2)), || true, |_| {});
    assert_eq!(fake.0.get(), calls);
    // Not read yet: the PR still waits at H2.
    assert!(!crate::fog::fully_read_at(&rig.user(), 7, &h2));
    since_read(&store, &reading, 7, &h2).unwrap();
    let read = &rig.user().fog.reads[&7];
    assert_eq!(read.lit, lit, "the lit parts are kept");
    assert!(
        read.fully_read_at(&h2),
        "both chapters moved to H2: {read:?}"
    );
    // A head with no story carries nothing.
    assert!(since_read(&store, &reading, 7, &h1).is_err());
}

#[test]
fn the_tray_says_a_since_story_was_not_sent_until_one_is_written_though_the_full_brief_was() {
    let rig = Rig::new();
    let store = BriefStore::open(rig.store_dir.path()).unwrap();
    let briefs = PrBriefs::new(None);
    let seen = briefs.seen_of("/p");
    let writer = Stopping(RefCell::new(None));
    let reading = rig.reading();
    let with = Writing {
        writer: Some(&writer),
        model: "opus",
        store: &store,
        reading: Some(&reading),
        still: None,
    };
    let said = |head: &str| {
        let mut tray = [ready_pr(7, head)];
        briefs.annotate_with("/p", &store, Some(&rig.user()), &mut tray);
        let info = tray[0].brief.clone().unwrap();
        (info.failed, info.refused, info.since.is_some())
    };
    let h1 = rig.repo.head();
    on_open(&with, &seen, 7, &h1, || Ok(source(&h1)), |_| {}).unwrap();
    let lit = lit_parts(&store.get(7, &h1).unwrap().brief);
    crate::fog::mark_read(&reading.file, &rig.repo.path, 7, 0, &h1, lit, 1).unwrap();
    let h2 = rig.repo.commit(&[("alpha/a.rs", "3")]);
    let story = || on_open_since(&with, &seen, 7, &h2, || Ok(source(&h2)), || false, |_| {});
    let not_sent = CallError::NotSent(CheckFailed);
    writer.0.replace(Some(not_sent.clone()));
    assert_eq!(story().unwrap().unwrap_err(), not_sent);
    let why = || Some(NOT_SENT.to_string());
    assert_eq!(said(&h2), (false, why(), false));
    writer.0.take();
    on_open(&with, &seen, 7, &h2, || Ok(source(&h2)), |_| {}).unwrap();
    assert_eq!(
        said(&h2),
        (false, why(), false),
        "the full brief is written"
    );
    story().unwrap().unwrap();
    assert_eq!(said(&h2), (false, None, true));
}

/// A repository whose `main` holds a black-box part alpha, and a PR branch whose head `map` makes the map, with `files`: its folder,
/// and the PR's source as the server gathers it (`gathered`), trusted.
fn map_only_pr(
    map: impl FnOnce(&mut serde_json::Value),
    files: &[(&str, &str)],
) -> (tempfile::TempDir, PrSource) {
    use studio_test_support::{git, repo};
    let (dir, path) = repo();
    let at = dir.path();
    let part = |id: &str| {
        serde_json::json!({ "id": id, "name": id, "caption": "c", "purpose": "p", "holds": [], "tier": "black-box",
                            "paths": [format!("{id}/")] })
    };
    let mut base = serde_json::json!({ "version": 2, "parts": [part("alpha")], "actors": [], "links": [],
        "ignored": ["system-map.json"], "laws": [
            { "id": "alpha-check", "on": "alpha", "backing": "check", "text": "Alpha keeps order." }
        ], "flows": [] });
    put(at, "system-map.json", &base.to_string());
    put(at, "alpha/a.rs", "// @law: alpha-check\n");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "base"]);
    git(at, &["checkout", "-q", "-b", "pr"]);
    map(&mut base);
    put(at, "system-map.json", &base.to_string());
    for (name, text) in files {
        put(at, name, text);
    }
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "the PR"]);
    let meta = PrMeta {
        number: 7,
        title: "Add beta".into(),
        head: git(at, &["rev-parse", "HEAD"]),
        ..PrMeta::default()
    };
    let source = commands::gathered(&path, meta, true).unwrap();
    (dir, source)
}

struct Landing {
    part: &'static str,
    path: String,
    base: String,
    commit: String,
}

/// Land two #7s. Only the newer PR had a brief written while it was open.
fn land_pair(repo: &Path, store: &BriefStore, merge_first: bool) -> Vec<Landing> {
    use studio_test_support::git;
    let mut map = stale_map();
    put(repo, "system-map.json", &map.to_string());
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "Map"]);
    let mut cases = vec![];
    for (index, part) in ["alpha", "beta"].into_iter().enumerate() {
        let base = git(repo, &["rev-parse", "HEAD"]);
        let merge = (index == 0) == merge_first;
        if merge {
            git(repo, &["checkout", "-qb", "topic"]);
        }
        map["parts"][index]["name"] = format!("New {part}").into();
        put(repo, "system-map.json", &map.to_string());
        let path = format!("{part}/work.rs");
        put(repo, &path, part);
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", &format!("{part} (#7)")]);
        let head = git(repo, &["rev-parse", "HEAD"]);
        if merge {
            git(repo, &["checkout", "-q", "main"]);
            git(
                repo,
                &[
                    "merge",
                    "--no-ff",
                    "-qm",
                    "Merge pull request #7 from a/topic",
                    "-m",
                    &format!("{part}\nMore"),
                    "topic",
                ],
            );
        }
        let commit = git(repo, &["rev-parse", "HEAD"]);
        cases.push(Landing {
            part,
            path,
            base,
            commit,
        });
        if index == 1 {
            store
                .put(&StoredBrief {
                    pr: 7,
                    head: if merge { head } else { "before-squash".into() },
                    guard: Some(studio_understanding::pr_brief::Guard {
                        parts: vec![part.into()],
                    }),
                    ..Default::default()
                })
                .unwrap();
        }
    }
    cases
}

/// Put both landings beyond the 500 commits of the number-only fallback.
fn advance_main(repo: &Path) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    use studio_test_support::git;
    let mut import = Command::new("git")
        .current_dir(repo)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = import.stdin.take().unwrap();
    for i in 0..501 {
        writeln!(
            input,
            "commit refs/heads/later\ncommitter S <s@example.com> 1800000000 +0000\ndata 4\nNext"
        )
        .unwrap();
        if i == 0 {
            writeln!(input, "from refs/heads/main").unwrap();
        }
    }
    drop(input);
    assert!(import.wait().unwrap().success());
    git(repo, &["merge", "--ff-only", "later"]);
}

fn check_chapter(file: &Path, project: &str, cases: &[Landing], store: &BriefStore) {
    // Both commits fog beta. Only the newer one belongs to this brief.
    crate::map::update_user(file, project, |user| {
        user.fog.parts.insert(
            "beta".into(),
            cases
                .iter()
                .map(|landing| crate::fog::Entry {
                    commit: landing.commit.clone(),
                    pr: Some(7),
                    strength: crate::fog::Strength::Thin,
                    why: vec![],
                    lines: 1,
                })
                .collect(),
        );
    })
    .unwrap();
    let mut brief = store.latest(7).unwrap();
    brief.brief =
        studio_understanding::pr_brief::parse_reply(&Fake::new().write("opus", "").unwrap().text)
            .unwrap();
    brief.brief.chapters.push(brief.brief.chapters[0].clone());
    brief.brief.chapters[0].steps[0].on.push("beta".into());
    brief.brief.chapters[1].steps[0].on = names(&["beta"]);
    store.put(&brief).unwrap();
    let before = crate::map::update_user(file, project, |u| {
        u.staleness.since = Some(1);
        u.fog
            .reads
            .entry(7)
            .or_default()
            .mark(0, &brief.head, lit_parts(&brief.brief), 1);
    })
    .unwrap();
    let commit = &cases[1].commit;
    finish_chapter(file, project, &brief, 1, Some(commit.clone())).unwrap();
    let user = crate::map::read_user(file, project);
    let panel = panel_of(
        Path::new(project),
        store,
        Some(&user),
        None,
        7,
        Some(commit),
    )
    .unwrap();
    assert_eq!(panel.chapters_read, [0, 1]);
    assert_eq!(
        user.fog.reads, before.fog.reads,
        "a late finish must not change the number's reads"
    );
    assert_eq!(user.fog.parts["beta"].len(), 1);
    assert_eq!(user.fog.parts["beta"][0].commit, cases[0].commit);
    // Rereading chapter 0 once both parts are clear preserves the original learning time,
    // even for an old state with no separate staleness touch.
    finish_chapter(file, project, &brief, 0, Some(commit.clone())).unwrap();
    let reread = crate::map::read_user(file, project);
    assert_eq!(reread.staleness, user.staleness);
    let bands = crate::staleness::bands(&reread, MAP, &Default::default(), 10_000_000);
    assert_eq!(bands["alpha"], 3);

    // A new, open #7 has no landing of its own to clear.
    brief.head = "new-open".into();
    finish_chapter(file, project, &brief, 1, None).unwrap();
    finish_chapter(file, project, &brief, 0, None).unwrap();
    let open = crate::map::read_user(file, project);
    assert_eq!(open.fog.parts, reread.fog.parts);
    assert!(open.staleness.parts.contains_key("alpha"));
    assert!(crate::fog::fully_read_at(&open, 7, "new-open"));
}

/// Two repositories' #7s in one first-parent history, in either order.
#[test]
fn the_landed_commit_distinguishes_two_prs_with_one_number() {
    use studio_test_support::repo;
    for merge_first in [false, true] {
        let (dir, project) = repo();
        let repo = dir.path();
        let data = tempfile::tempdir().unwrap();
        let store = BriefStore::open(data.path()).unwrap();
        let cases = land_pair(repo, &store, merge_first);
        use crate::ratify::{self, ChangesCache, Project};
        let cache = ChangesCache::default();
        let mine = Project::default();
        let refs = crate::map::Refs::read(repo);
        ratify::read_changes(&cache, repo, &refs, &mine).unwrap();
        let (pending, _) = ratify::pending(&cache, repo, &refs, &mine);
        assert_eq!(
            pending
                .iter()
                .map(|row| row.id.as_str())
                .collect::<Vec<_>>(),
            [if merge_first { "beta" } else { "alpha" }]
        );
        let decided: Project = serde_json::from_value(serde_json::json!({
            "records": [{ "pr": 7, "kind": "decision", "id": "d1", "state": "accepted" }]
        }))
        .unwrap();
        // A panel opened before merge may still know only the number.
        let latest = panel_of(repo, &store, None, None, 7, None).unwrap();
        assert_eq!(latest.head, cases[1].commit);
        assert_eq!(latest.title, "beta");
        advance_main(repo);
        check_chapter(
            &data.path().join("map-state.json"),
            &project,
            &cases,
            &store,
        );
        for Landing {
            part,
            path,
            base,
            commit,
        } in cases
        {
            let panel = panel_of(repo, &store, None, None, 7, Some(&commit)).unwrap();
            assert_eq!(panel.head, commit);
            assert_eq!(panel.title, part);
            assert_eq!(
                panel
                    .files
                    .iter()
                    .map(|file| file.path.as_str())
                    .collect::<Vec<_>>(),
                [path.as_str(), "system-map.json"]
            );
            let newest = part == "beta";
            assert_eq!(panel.brief_head.is_some(), newest);
            let brief = stored_view(&project, &store, 7, false, Some(&commit));
            assert_eq!(brief.and_then(|v| v.brief.guard).is_some(), newest);
            let guard = stored_for(repo, &store, 7, false, Some(&commit)).and_then(|b| b.guard);
            assert_eq!(
                guard.map(|g| g.parts),
                newest.then(|| vec!["beta".to_string()])
            );
            let diff = crate::map_diff::of(repo, 7, None, Some(&commit));
            assert_eq!(
                diff.as_ref().map(|d| (&d.base, &d.head)),
                Some((&base, &commit))
            );
            assert_eq!(diff.unwrap().parts.keys().collect::<Vec<_>>(), [part]);
            let code = crate::map::pr_diff(crate::map::PrDiffArgs {
                landed: Some(commit.clone()),
                project: project.clone(),
                number: 7,
                head: store.latest(7).unwrap().head,
                title: part.into(),
                parts: Some(vec![part.into()]),
                paths: None,
                base: None,
            })
            .unwrap();
            assert_eq!(
                code.files.iter().map(|f| &f.path).collect::<Vec<_>>(),
                [&path]
            );
            let rows = ratify::pr_rows(
                &cache,
                &project,
                decided.clone(),
                7,
                None,
                Some((&commit, &data.path().join("map-state.json"))),
                Some(&store),
            )
            .unwrap()
            .unwrap();
            assert_eq!(
                rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
                if newest { vec![part, "d1"] } else { vec![part] },
                "a decision kept by number is the newest landing's alone"
            );
        }
    }
}

/// The PR panel (spec #957) of a PR that adds part beta and 81 files to it and edits alpha's file: open, then squash-merged. Its brief is
/// stored at the head with two chapters, the first read at the head and the second at an older one, and a two-chapter story is stored
/// for the head.
#[test]
fn the_pr_panel_answers_for_an_open_and_a_merged_pr_with_every_file_and_its_lines() {
    use studio_test_support::git;
    let mut files: Vec<(String, &str)> = (0..81)
        .map(|i| (format!("beta/f{i:02}.rs"), "1\n2\n"))
        .collect();
    files.push(("alpha/a.rs".into(), "x\n"));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), *t)).collect();
    let (dir, source) = map_only_pr(
        |m| {
            m["parts"].as_array_mut().unwrap().push(serde_json::json!(
                { "id": "beta", "name": "Beta", "caption": "c", "purpose": "p", "holds": [], "tier": "black-box", "paths": ["beta/"] }
            ));
        },
        &files,
    );
    let (repo, head) = (dir.path(), source.meta.head.clone());
    let data = tempfile::tempdir().unwrap();
    let store = BriefStore::open(data.path()).unwrap();
    let chapter = |title: &str| studio_understanding::pr_brief::Chapter {
        title: title.into(),
        ..Default::default()
    };
    let mut brief = StoredBrief {
        pr: 7,
        head: head.clone(),
        ..StoredBrief::default()
    };
    brief.brief.chapters = vec![chapter("One"), chapter("Two")];
    store.put(&brief).unwrap();
    let mut story = brief.clone();
    story.brief.chapters = vec![chapter("New one"), chapter("New two")];
    store.put_since("old", &story).unwrap();
    let mut user = read_at(2, &head);
    user.fog
        .reads
        .get_mut(&7)
        .unwrap()
        .chapters
        .get_mut(&1)
        .unwrap()
        .head = "old".into();
    let lines = |panel: &PrPanel, path: &str| {
        panel
            .files
            .iter()
            .find(|f| f.path == path)
            .map(|f| (f.added, f.removed))
    };

    let mut ready = ready_pr(7, &head);
    ready.title = "Add beta".into();
    ready.branch = "pr".into();
    let open = panel_of(repo, &store, Some(&user), Some(&ready), 7, None).unwrap();
    assert_eq!(
        (
            open.title.as_str(),
            open.branch.as_deref(),
            open.head.as_str(),
            open.merged
        ),
        ("Add beta", Some("pr"), head.as_str(), false)
    );
    assert_eq!(
        (open.brief_head.as_deref(), open.chapters_read.as_slice()),
        (Some(head.as_str()), [0].as_slice())
    );
    assert_eq!(open.since_chapters, ["New one", "New two"]);
    // The Map changes line, as the short brief says it (`MapCounts::sentence`), sent as it shows.
    let line = |panel: &PrPanel| serde_json::to_value(panel).unwrap()["map_changes"].clone();
    assert_eq!(line(&open), serde_json::json!("1 part added."));
    assert_eq!(
        open.files.len(),
        83,
        "past the drawer's 80: the map, alpha's file and 81 of beta's"
    );
    assert_eq!(lines(&open, "alpha/a.rs"), Some((Some(1), Some(1))));
    assert_eq!(lines(&open, "beta/f80.rs"), Some((Some(2), Some(0))));

    git(repo, &["checkout", "-q", "main"]);
    git(repo, &["merge", "-q", "--squash", "pr"]);
    git(repo, &["commit", "-q", "-m", "Add beta (#7)"]);
    let squash = git(repo, &["rev-parse", "HEAD"]);
    let merged = panel_of(repo, &store, Some(&user), None, 7, None).unwrap();
    assert_eq!(
        (
            merged.title.as_str(),
            merged.branch.as_deref(),
            merged.head.as_str(),
            merged.merged
        ),
        ("Add beta", None, squash.as_str(), true)
    );
    assert_eq!(
        (
            merged.brief_head.as_deref(),
            merged.chapters_read.as_slice()
        ),
        (Some(head.as_str()), [0].as_slice())
    );
    assert!(merged.since_chapters.is_empty());
    assert_eq!(line(&merged), serde_json::json!("1 part added."));
    assert_eq!(merged.files.len(), 83);
    assert_eq!(lines(&merged, "alpha/a.rs"), Some((Some(1), Some(1))));

    // Neither open nor landed.
    assert!(panel_of(repo, &store, Some(&user), None, 9, None).is_err());
}

#[test]
fn a_pr_that_changes_the_map_but_fogs_nothing_stores_a_short_brief_with_no_writer_call() {
    let (_repo, source) = map_only_pr(
        |m| {
            m["parts"].as_array_mut().unwrap().push(serde_json::json!(
                { "id": "beta", "name": "Beta", "caption": "c", "purpose": "p", "holds": [], "tier": "black-box", "paths": ["beta/"] }
            ));
            m["links"] = serde_json::json!([{ "id": "alpha-beta", "from": "alpha", "to": "beta", "kind": "spawn", "reason": "Alpha asks beta." }]);
        },
        // A file no part owns: the map check fails at the head (#641).
        &[("beta/b.rs", "1\n"), ("stray/s.rs", "1\n")],
    );
    let mut loosened = source.clone();
    loosened
        .loosenings
        .push(studio_understanding::pr_brief::Loosening {
            problem: "stray/s.rs is tracked but no part owns it".into(),
            owners: vec![],
        });
    for (source, short) in [(source, true), (loosened, false)] {
        let head = source.meta.head.clone();
        let dir = tempfile::tempdir().unwrap();
        let store = BriefStore::open(dir.path()).unwrap();
        let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
        let with = Writing {
            writer: Some(&fake),
            model: "opus",
            store: &store,
            reading: None,
            still: None,
        };
        assert_eq!(
            on_lookup(
                &with,
                &seen,
                7,
                &head,
                || Ok(source),
                |l| eprintln!("LOG {l}")
            ),
            Did::Wrote
        );
        let stored = store
            .get(7, &head)
            .expect("the short brief is stored at the head");
        assert_eq!(stored.short, short);
        if !short {
            assert!(fake.0.get() > 0, "the writer tells the map-level loosening");
            continue;
        }
        assert_eq!(fake.0.get(), 0, "no writer call, and no claim check");
        assert_eq!(stored.brief.title, "Add beta");
        let steps: Vec<_> = stored
            .brief
            .steps()
            .map(|s| (s.h.as_str(), s.b.as_str()))
            .collect();
        assert_eq!(
            steps,
            [("The map in this PR", "1 part added, 1 link added.")]
        );
        // It lights what the Map diff marks: the new part and the new line's ends. The PR fogs nothing, so reading it clears no fog.
        assert_eq!(lit_parts(&stored.brief), [names(&["alpha", "beta"])]);
        assert!(
            stored.map_problems.iter().any(|p| p.contains("stray/s.rs")),
            "the head's map check is stored with it: {:?}",
            stored.map_problems
        );
        assert!(store.records().is_empty(), "no writer, so no record line");
        // The tray says the map changed.
        let briefs = PrBriefs::new(None);
        let mut tray = [ready_pr(7, &head)];
        briefs.annotate_with("/p", &store, None, &mut tray);
        assert!(tray[0].brief.as_ref().unwrap().short);
    }
}

#[test]
fn without_claude_a_pr_that_changes_the_map_but_fogs_nothing_still_gets_its_short_brief_and_map_check()
 {
    let (_repo, short) = map_only_pr(
        |m| {
            m["parts"].as_array_mut().unwrap().push(serde_json::json!(
                { "id": "beta", "name": "Beta", "caption": "c", "purpose": "p", "holds": [], "tier": "black-box", "paths": ["beta/"] }
            ));
        },
        &[("beta/b.rs", "1\n"), ("stray/s.rs", "1\n")],
    );
    let head = short.meta.head.clone();
    let problem = "law alpha-check has no tagged test";
    let mut owned = short.clone();
    let mut base: serde_json::Value = serde_json::from_str(&short.map_text).unwrap();
    base["laws"] = serde_json::json!([{ "id": "alpha-check", "on": "alpha", "backing": "check", "text": "Alpha keeps order." }]);
    owned
        .loosenings
        .push(studio_understanding::pr_brief::Loosening {
            problem: problem.into(),
            owners: vec![studio_understanding::pr_brief::LooseningOwner {
                kind: "law".into(),
                id: "alpha-check".into(),
            }],
        });
    owned.loosening_base_map = Some(base);
    let mut map_only = short.clone();
    map_only.map_counts = None;
    map_only
        .loosenings
        .push(studio_understanding::pr_brief::Loosening {
            problem: problem.into(),
            owners: vec![],
        });
    for (source, expected_lights) in [
        (short, None),
        (owned, Some(&["alpha"][..])),
        (map_only, Some(&[][..])),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let store = BriefStore::open(dir.path()).unwrap();
        let seen = Mutex::new(Seen::default());
        let with = Writing {
            writer: None,
            model: "opus",
            store: &store,
            reading: None,
            still: None,
        };
        assert_eq!(
            on_lookup(&with, &seen, 7, &head, || Ok(source), |_| {}),
            Did::Wrote,
            "loosening step lights: {expected_lights:?}"
        );
        let stored = store.get(7, &head).expect("the short brief is stored");
        assert!(stored.short);
        assert!(
            stored.map_problems.iter().any(|p| p.contains("stray/s.rs")),
            "{:?}",
            stored.map_problems
        );
        let steps: Vec<_> = stored.brief.steps().collect();
        assert_eq!(steps[0].h, "The map in this PR");
        if let Some(lights) = expected_lights {
            assert_eq!(steps.len(), 2);
            assert_eq!(steps[1].h, "The map change made the check pass");
            assert_eq!(steps[1].list, [problem]);
            assert_eq!(steps[1].on, lights);
        } else {
            assert_eq!(steps.len(), 1);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let seen = Mutex::new(Seen::default());
    let with = Writing {
        writer: None,
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    // A PR that fogs something needs the writer: nothing is stored, no failure is kept for the tray to offer again, and the head
    // is not gathered again.
    let full = source(&head);
    assert_eq!(
        on_lookup(&with, &seen, 8, &head, || Ok(full), |_| {}),
        Did::Kept
    );
    assert!(store.get(8, &head).is_none());
    let again = || -> Result<PrSource, String> { panic!("gathered again") };
    assert_eq!(on_lookup(&with, &seen, 8, &head, again, |_| {}), Did::Kept);
    let briefs = PrBriefs::new(None);
    *briefs.seen_of("/p").lock().unwrap() = std::mem::take(&mut *seen.lock().unwrap());
    let mut tray = [ready_pr(8, &head)];
    briefs.annotate_with("/p", &store, None, &mut tray);
    assert!(
        !tray[0].brief.as_ref().is_some_and(|info| info.failed),
        "{:?}",
        tray[0].brief
    );
}

#[test]
fn without_claude_a_new_head_leaves_a_full_brief_as_it_is_and_gathers_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    assert_eq!(lookup(&store, &seen, &fake, "h1"), Did::Wrote);
    let with = Writing {
        writer: None,
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    let unread = || -> Result<PrSource, String> {
        panic!("a full brief's head is not gathered without a writer")
    };
    assert_eq!(on_lookup(&with, &seen, 7, "h2", unread, |_| {}), Did::Kept);
    assert!(
        !store.get(7, "h1").unwrap().stale,
        "the full brief is not marked stale"
    );
}

#[test]
fn a_pr_that_only_reformats_the_map_and_fogs_nothing_stores_no_brief() {
    let (_repo, source) = map_only_pr(|_| {}, &[("alpha/a.rs", "2\n")]);
    // The same map, laid out anew.
    let pretty = serde_json::to_string_pretty(
        &serde_json::from_str::<serde_json::Value>(&source.map_text).unwrap(),
    )
    .unwrap();
    assert_ne!(pretty, source.map_text);
    let (_repo, source) = map_only_pr(
        |_| {},
        &[("system-map.json", &pretty), ("alpha/a.rs", "2\n")],
    );
    let head = source.meta.head.clone();
    let dir = tempfile::tempdir().unwrap();
    let store = BriefStore::open(dir.path()).unwrap();
    let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
    let with = Writing {
        writer: Some(&fake),
        model: "opus",
        store: &store,
        reading: None,
        still: None,
    };
    assert_eq!(
        on_lookup(&with, &seen, 7, &head, || Ok(source), |_| {}),
        Did::Quiet
    );
    assert!(store.latest(7).is_none());
}

#[test]
#[allow(clippy::too_many_lines, reason = "a table of cases, one per row")]
fn a_short_brief_read_in_full_is_carried_over_a_quiet_push_and_counts_the_new_heads_map() {
    let beta = |m: &mut serde_json::Value| {
        m["parts"].as_array_mut().unwrap().push(serde_json::json!(
            { "id": "beta", "name": "Beta", "caption": "c", "purpose": "p", "holds": [], "tier": "black-box", "paths": ["beta/"] }
        ));
    };
    // (the old head loosens, the new head loosens): a brief with loosenings at either head is never carried as short.
    for (loosened, loosens) in [(false, false), (false, true), (true, false)] {
        let (repo, source) = if loosened {
            // The PR drops law alpha-check and its tag; without `claude` its brief is short with a loosening step.
            let drop_law = |m: &mut serde_json::Value| {
                beta(m);
                m["laws"] = serde_json::json!([]);
            };
            map_only_pr(
                drop_law,
                &[("beta/b.rs", "1\n"), ("alpha/a.rs", "fn a() {}\n")],
            )
        } else {
            map_only_pr(beta, &[("beta/b.rs", "1\n")])
        };
        let state = tempfile::tempdir().unwrap();
        let reading = GitReading {
            project: repo.path().canonicalize().unwrap().display().to_string(),
            file: state.path().join("map-state.json"),
            reference: Some("main".into()),
            gh: others_gh(state.path()),
        };
        let h1 = source.meta.head.clone();
        let dir = tempfile::tempdir().unwrap();
        let store = BriefStore::open(dir.path()).unwrap();
        let (seen, fake) = (Mutex::new(Seen::default()), Fake::new());
        let with = Writing {
            writer: if loosened { None } else { Some(&fake) },
            model: "opus",
            store: &store,
            reading: Some(&reading),
            still: None,
        };
        assert_eq!(
            on_lookup(&with, &seen, 7, &h1, || Ok(source), |_| {}),
            Did::Wrote
        );
        let first = store.get(7, &h1).unwrap();
        assert!(first.short);
        assert_eq!(first.loosenings.is_empty(), !loosened);
        assert_eq!(first.brief.steps().count(), if loosened { 2 } else { 1 });
        let lit = lit_parts(&first.brief);
        crate::fog::mark_read(&reading.file, &reading.project, 7, 0, &h1, lit, 1).unwrap();
        // A quiet push adds a second black-box part.
        let mut map: serde_json::Value = serde_json::from_str(&store_map(repo.path())).unwrap();
        map["parts"].as_array_mut().unwrap().push(serde_json::json!(
        { "id": "gamma", "name": "Gamma", "caption": "c", "purpose": "p", "holds": [], "tier": "black-box", "paths": ["gamma/"] }
    ));
        if loosens {
            map["laws"] = serde_json::json!([]);
            put(repo.path(), "alpha/a.rs", "fn changed() {}\n");
        }
        if loosened {
            // The push restores the law and its tag: the new head loosens nothing.
            map["laws"] = serde_json::json!([
                { "id": "alpha-check", "on": "alpha", "backing": "check", "text": "Alpha keeps order." }
            ]);
            put(repo.path(), "alpha/a.rs", "// @law: alpha-check\n");
        }
        put(repo.path(), "system-map.json", &map.to_string());
        put(repo.path(), "gamma/g.rs", "1\n");
        studio_test_support::git(repo.path(), &["add", "-A"]);
        studio_test_support::git(repo.path(), &["commit", "-q", "-m", "gamma"]);
        let h2 = studio_test_support::git(repo.path(), &["rev-parse", "HEAD"]);
        let unread = || -> Result<PrSource, String> { Err("the carry reads no source".into()) };
        if loosens {
            let next = || {
                commands::gathered(
                    &reading.project,
                    PrMeta {
                        number: 7,
                        head: h2.clone(),
                        ..PrMeta::default()
                    },
                    true,
                )
            };
            assert_eq!(on_lookup(&with, &seen, 7, &h2, unread, |_| {}), Did::Staled);
            assert_eq!(
                seen.lock().unwrap().note(7, &h2).as_deref(),
                Some("Rewritten after a new push"),
                "the read did not carry"
            );
            let user = crate::map::read_user(&reading.file, &reading.project);
            assert!(!crate::fog::fully_read_at(&user, 7, &h2));
            assert_eq!(on_lookup(&with, &seen, 7, &h2, next, |_| {}), Did::Wrote);
            let rewritten = store.get(7, &h2).unwrap();
            assert!(!rewritten.short);
            assert_eq!(rewritten.loosenings.len(), 1);
            assert_eq!(rewritten.loosenings[0].owners[0].id, "alpha-check");
            continue;
        }
        if loosened {
            assert_eq!(on_lookup(&with, &seen, 7, &h2, unread, |_| {}), Did::Staled);
            assert_eq!(
                seen.lock().unwrap().note(7, &h2).as_deref(),
                Some("Rewritten after a new push"),
                "the read did not carry"
            );
            let next = || {
                commands::gathered(
                    &reading.project,
                    PrMeta {
                        number: 7,
                        head: h2.clone(),
                        ..PrMeta::default()
                    },
                    true,
                )
            };
            assert_eq!(on_lookup(&with, &seen, 7, &h2, next, |_| {}), Did::Wrote);
            let rewritten = store.get(7, &h2).unwrap();
            assert!(rewritten.short && rewritten.loosenings.is_empty());
            assert_eq!(
                rewritten
                    .brief
                    .steps()
                    .map(|s| s.b.as_str())
                    .collect::<Vec<_>>(),
                ["2 parts added."],
                "no loosening step survives"
            );
            continue;
        }
        assert_eq!(
            on_lookup(&with, &seen, 7, &h2, unread, |_| {}),
            Did::Carried
        );
        let copy = store
            .get(7, &h2)
            .expect("the short brief is carried to the new head");
        assert!(copy.short);
        assert_eq!(
            copy.brief.steps().map(|s| s.b.as_str()).collect::<Vec<_>>(),
            ["2 parts added."],
            "its sentence counts the new head's Map diff"
        );
        assert_eq!(
            lit_parts(&copy.brief),
            [names(&["beta", "gamma"])],
            "and lights what it marks"
        );
        let user = crate::map::read_user(&reading.file, &reading.project);
        assert!(
            waiting_numbers(&store, &[ready_pr(7, &h2)], Some(&user)).is_empty(),
            "the read carried over"
        );
        assert_eq!(fake.0.get(), 0);
    }
}

/// The map in `repo`'s working tree.
fn store_map(repo: &Path) -> String {
    std::fs::read_to_string(repo.join("system-map.json")).unwrap()
}

#[derive(Default)]
pub(crate) struct StoryWriter(pub Mutex<Vec<String>>);

impl BriefWriter for StoryWriter {
    fn write(&self, model: &str, prompt: &str) -> Result<BriefReply, CallError> {
        self.0.lock().unwrap().push(prompt.to_string());
        let mut reply = Fake::new().write(model, prompt)?;
        let mut story: serde_json::Value = serde_json::from_str(&reply.text).unwrap();
        story["decisions"] = serde_json::json!([{"text":"Keep the order"}]);
        reply.text = story.to_string();
        Ok(reply)
    }
}

#[test]
fn a_past_story_uses_todays_parts_and_the_landings_own_diff() {
    use studio_test_support::{git, repo};
    let (dir, project) = repo();
    let repo = dir.path();
    let data = tempfile::tempdir().unwrap();
    let file = data.path().join("map-state.json");
    let store = BriefStore::open(data.path()).unwrap();
    let pair = land_pair(repo, &store, true);
    git(repo, &["branch", "-d", "topic"]);
    let full = store.latest(7);
    let mut today: serde_json::Value = serde_json::from_str(MAP).unwrap();
    today["parts"][0]["paths"] = serde_json::json!(["alpha/", "beta/"]);
    today["parts"][0]["tier"] = "black-box".into();
    put(repo, "system-map.json", &today.to_string());
    git(repo, &["commit", "-qam", "Today"]);
    advance_main(repo);
    crate::map::update_user(&file, &project, |user| {
        user.tiers.insert("alpha".into(), "core".into());
    })
    .unwrap();
    let writer = std::sync::Arc::new(StoryWriter::default());
    let briefs = PrBriefs::new(Some(writer.clone()));
    for case in &pair {
        writer.0.lock().unwrap().clear();
        let result = briefs.write_past(&project, &case.commit, None, &store, Some(&file));
        assert!(result.is_ok(), "{result:?}");
        let story = result.unwrap();
        assert_eq!(story.head, case.commit);
        assert_eq!(story.shape.required, ["alpha"]);
        let calls = writer.0.lock().unwrap().clone();
        let facts = &calls[0];
        assert!(facts.contains("today's map"));
        assert!(facts.contains(&git(repo, &["show", "-s", "--format=%cI", &case.commit])));
        assert!(facts.contains(&format!("New {}", case.part)));
        assert_eq!(
            serde_json::to_value(store.records().last().unwrap()).unwrap()["kind"],
            "past"
        );
        assert_eq!(store.latest(7), full);
        assert_eq!(
            stored_for(repo, &store, 7, true, Some(&case.commit)),
            Some(story)
        );
        let panel = panel_of(repo, &store, None, None, 7, Some(&case.commit)).unwrap();
        assert_eq!(panel.brief_head.as_ref(), Some(&case.commit));
        let code = crate::map::pr_diff(crate::map::PrDiffArgs {
            landed: Some(case.commit.clone()),
            project: project.clone(),
            number: 7,
            head: case.commit.clone(),
            title: case.part.into(),
            parts: Some(vec!["alpha".into()]),
            paths: None,
            base: None,
        })
        .unwrap();
        assert_eq!(
            code.files.iter().map(|f| &f.path).collect::<Vec<_>>(),
            [&case.path]
        );
    }
    for case in &pair {
        assert_eq!(
            stored_view(&project, &store, 7, false, Some(&case.commit))
                .unwrap()
                .brief
                .head,
            case.commit
        );
    }
}

#[allow(clippy::too_many_lines, reason = "a table of cases, one per row")]
fn gh_cases(
    commit: &str,
) -> Vec<(
    &'static str,
    studio_test_support::fake::Behaviour,
    studio_test_support::fake::Behaviour,
    &'static str,
)> {
    use studio_test_support::fake::Behaviour;
    let ok = |text: &str| Behaviour {
        stdout: text.into(),
        ..Default::default()
    };
    let fail = |text: &str| Behaviour {
        stderr: text.into(),
        code: 1,
        ..Default::default()
    };
    let signed_in = || ok(r#"{"hosts":{"github.com":[{"state":"success"}]}}"#);
    let old_gh = || fail("unknown flag: --no-refresh");
    // As gh 2.108.0 prints it, and its source since 2.0.0.
    let unknown_host = || {
        fail(
            "none of the git remotes configured for this repository point to a known GitHub host. To tell gh about a new GitHub host, please use `gh auth login`\n",
        )
    };
    let linked = |sha: &str, issues: &[u64]| {
        let closing: Vec<_> = issues
            .iter()
            .map(|n| serde_json::json!({"number":n}))
            .collect();
        ok(&serde_json::json!({
            "title":"Remote title", "body":"Remote body", "mergeCommit":{"oid":sha},
            "closingIssuesReferences":closing, "statusCheckRollup":[]
        })
        .to_string())
    };
    let reply = |sha: &str| linked(sha, &[3]);
    vec![
        ("missing", signed_in(), reply(commit), "no_gh"),
        (
            "signed out",
            ok(r#"{"hosts":{}}"#),
            reply(commit),
            "no_account",
        ),
        (
            "signed in elsewhere",
            ok(r#"{"hosts":{"github.com":[],"elsewhere":[{"state":"success"}]}}"#),
            reply(commit),
            "no_account",
        ),
        ("ssh alias", signed_in(), reply(commit), "remote"),
        ("ssh over https", signed_in(), reply(commit), "remote"),
        (
            "no origin",
            signed_in(),
            fail("no git remotes found\n"),
            "no_pr",
        ),
        ("unknown host", signed_in(), unknown_host(), "no_pr"),
        // gh reports only the first unsupported flag in the auth status arguments.
        ("old", old_gh(), reply(commit), "remote"),
        ("old, unknown host", old_gh(), unknown_host(), "no_pr"),
        (
            "old, signed out",
            old_gh(),
            Behaviour {
                code: 4,
                ..fail(
                    "To get started with GitHub CLI, please run:  gh auth login\nAlternatively, populate the GH_TOKEN environment variable with a GitHub API authentication token.\n",
                )
            },
            "no_account",
        ),
        (
            "old, login refused",
            old_gh(),
            fail(
                "HTTP 401: Bad credentials (https://api.github.com/graphql)\nTry authenticating with:  gh auth login\n",
            ),
            "error",
        ),
        (
            "old, offline",
            old_gh(),
            fail("error connecting to api.github.com"),
            "error",
        ),
        (
            "no JSON support",
            fail("unknown flag: --json"),
            reply(commit),
            "remote",
        ),
        (
            "no PR",
            signed_in(),
            fail(
                "GraphQL: Could not resolve to a PullRequest with the number of 7. (repository.pullRequest)",
            ),
            "no_pr",
        ),
        (
            "reused",
            signed_in(),
            reply(&"b".repeat(40)),
            "different_pr",
        ),
        ("matched", signed_in(), reply(commit), "remote"),
        (
            "missing second issue",
            signed_in(),
            linked(commit, &[2, 999_999]),
            "remote without bug label",
        ),
        (
            "missing issue",
            signed_in(),
            linked(commit, &[999_999]),
            "remote without issue",
        ),
        ("issue offline", signed_in(), linked(commit, &[4]), "error"),
        ("labels offline", signed_in(), linked(commit, &[5]), "error"),
        (
            "offline",
            ok(r#"{"hosts":{"github.com":[{"state":"error"}]}}"#),
            reply(commit),
            "error",
        ),
        (
            "network",
            signed_in(),
            fail("error connecting to api.github.com"),
            "error",
        ),
        ("broken auth", fail("auth failed"), reply(commit), "error"),
        ("broken lookup", signed_in(), ok("{}"), "error"),
        ("bad oid", signed_in(), reply(""), "error"),
    ]
}

fn past_gh(
    dir: &Path,
    auth: studio_test_support::fake::Behaviour,
    lookup: &studio_test_support::fake::Behaviour,
) -> std::path::PathBuf {
    use studio_test_support::fake::{Behaviour, fake_by_args};
    let issue = Behaviour {
        stdout: r#"{"title":"Linked issue","body":"Fix the order"}"#.into(),
        ..Default::default()
    };
    let bug = Behaviour {
        stdout: r#"{"labels":[{"name":"bug"}]}"#.into(),
        ..Default::default()
    };
    let missing = Behaviour {
        stderr: "GraphQL: Could not resolve to an issue or pull request with the number of 999999. (repository.issue)\n".into(),
        code: 1,
        ..Default::default()
    };
    let offline = Behaviour {
        stderr: "error connecting to api.github.com".into(),
        code: 1,
        ..Default::default()
    };
    let text = "title,body,createdAt";
    fake_by_args(
        dir,
        "gh",
        lookup,
        &[
            (&["auth", "status", "--no-refresh", "--json", "hosts"], auth),
            (&["issue", "view", "2", "--json", text], issue.clone()),
            (
                &["issue", "view", "2", "--json", "labels"],
                Behaviour {
                    stdout: r#"{"labels":[]}"#.into(),
                    ..Default::default()
                },
            ),
            (&["issue", "view", "3", "--json", text], issue.clone()),
            (&["issue", "view", "3", "--json", "labels"], bug),
            (
                &["issue", "view", "999999", "--json", text],
                missing.clone(),
            ),
            (&["issue", "view", "999999", "--json", "labels"], missing),
            (&["issue", "view", "4", "--json", text], offline.clone()),
            (&["issue", "view", "5", "--json", text], issue),
            (&["issue", "view", "5", "--json", "labels"], offline),
        ],
    )
}

/// Whose text the story of PR 7, landed at `commit`, is given, in the words of `gh_cases`.
fn past_text(repo: &Path, gh: Option<&str>, commit: &str) -> String {
    let (title, body) = ("Local title (#7)", "Local body");
    let local = PrMeta {
        number: 7,
        head: commit.into(),
        title: title.into(),
        body: body.into(),
        ..Default::default()
    };
    let Ok((meta, reason)) = past_meta(repo, gh, local) else {
        return "error".into();
    };
    let given = (&*meta.title, &*meta.body);
    if let Some(reason) = reason {
        assert_eq!(given, (title, body), "{reason:?}");
        let reason = serde_json::to_value(reason).unwrap();
        return reason.as_str().unwrap().into();
    }
    assert_eq!(given, ("Remote title", "Remote body"));
    match (meta.spec.is_some(), meta.bug) {
        (false, _) => "remote without issue",
        (true, true) => "remote",
        (true, false) => "remote without bug label",
    }
    .into()
}

#[test]
fn a_past_story_only_uses_gh_text_for_the_same_landing() {
    use studio_test_support::{git, repo};
    let (dir, project) = repo();
    let repo = dir.path();
    put(repo, "alpha/a.rs", "first");
    git(repo, &["add", "-A"]);
    git(
        repo,
        &["commit", "-qm", "Local title (#7)", "-m", "Local body"],
    );
    let commit = git(repo, &["rev-parse", "HEAD"]);
    put(repo, "system-map.json", MAP);
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "Map"]);
    for (name, auth, lookup, want) in gh_cases(&commit) {
        let origin = match name {
            "ssh alias" => "git@github-work:owner/project.git",
            "ssh over https" => "ssh://git@ssh.github.com:443/owner/project.git",
            "unknown host" | "old, unknown host" => "git@elsewhere:owner/project.git",
            _ => "git@github.com:owner/project.git",
        };
        git(repo, &["config", "remote.origin.url", origin]);
        if name == "no origin" {
            git(repo, &["remote", "remove", "origin"]);
        }
        let data = tempfile::tempdir().unwrap();
        let gh = if name == "missing" {
            data.path().join("missing")
        } else {
            past_gh(data.path(), auth, &lookup)
        };
        let gh = gh.to_str();
        assert_eq!(past_text(repo, gh, &commit), want, "{name}");
        // A story from the commit alone, one from each kind of `gh` text, and an error: the rest differ only in what `gh` said.
        if ![
            "reused",
            "matched",
            "missing second issue",
            "missing issue",
            "offline",
        ]
        .contains(&name)
        {
            continue;
        }
        let store = BriefStore::open(data.path()).unwrap();
        let writer = std::sync::Arc::new(StoryWriter::default());
        let briefs = PrBriefs::new(Some(writer.clone()));
        let result = briefs.write_past(&project, &commit, gh, &store, None);
        let calls = writer.0.lock().unwrap().clone();
        let got = match result {
            Err(_)
                if calls.is_empty()
                    && store.records().is_empty()
                    && stored_for(repo, &store, 7, false, Some(&commit)).is_none() =>
            {
                "error".to_string()
            }
            Err(e) => panic!("{name}: {e}"),
            Ok(b) => {
                assert_eq!(b.shape.required, ["alpha"]);
                let facts = &calls[0];
                assert_eq!(
                    facts.contains("landed commit’s subject and body"),
                    b.partial_facts.commit_only.is_some(),
                    "{name}"
                );
                if let Some(reason) = b.partial_facts.commit_only {
                    assert!(
                        facts.contains("Local title (#7)")
                            && facts.contains("Local body")
                            && !facts.contains("Remote body")
                    );
                    serde_json::to_value(reason)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .into()
                } else {
                    assert!(facts.contains("Remote title") && facts.contains("Remote body"));
                    let story = stored_for(repo, &store, 7, false, Some(&commit)).unwrap();
                    if facts.contains("=== SPEC ===\nnone") {
                        assert!(story.guard.is_none());
                        "remote without issue".into()
                    } else {
                        assert!(facts.contains("Linked issue"));
                        if let Some(guard) = story.guard {
                            assert_eq!(guard.parts, ["alpha"]);
                            "remote".into()
                        } else {
                            "remote without bug label".into()
                        }
                    }
                }
            }
        };
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn a_past_story_claim_blocks_only_the_same_landing() {
    use std::sync::{Arc, mpsc::channel};
    use std::time::Duration;
    let (dir, project) = studio_test_support::repo();
    let data = tempfile::tempdir().unwrap();
    let store = BriefStore::open(data.path()).unwrap();
    let pair = land_pair(dir.path(), &store, false);
    let (started, writing) = channel();
    let (release, wait) = channel();
    let briefs = PrBriefs::new(Some(Arc::new(Blocking {
        started: Mutex::new(started),
        release: Mutex::new(wait),
    })));
    let write = |i: usize| briefs.write_past(&project, &pair[i].commit, None, &store, None);
    let (send, done) = channel();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| write(0));
        let started = writing.recv_timeout(Duration::from_secs(10));
        let other = scope.spawn(|| write(1));
        let again = writing.recv_timeout(Duration::from_secs(10));
        scope.spawn(|| send.send(write(0)).unwrap());
        let duplicate = done.recv_timeout(Duration::from_secs(2));
        drop(release);
        started.unwrap();
        again.unwrap();
        assert!(
            duplicate.is_ok_and(|result| result.is_err()),
            "duplicate ask started another write"
        );
        first.join().unwrap().unwrap();
        other.join().unwrap().unwrap();
    });
    assert_eq!(store.records().len(), 2);
}

// @law: old-stored-files-load
#[test]
fn frozen_map_state_keeps_both_kinds_of_chapter_reads() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../understanding/tests/fixtures/stored/map-state-v1/map-state.json");
    let user = crate::map::read_user(&path, "/example");
    let commit = "cafe4880".repeat(5);
    assert_eq!(user.fog.past_reads[&commit].chapters[&0].at, 1795200000);
    assert_eq!(crate::fog::chapters_read_at(&user, 488, "open"), [0]);
}

#[test]
fn a_merged_chapter_counts_only_on_parts_still_unread_from_its_landing() {
    use crate::{fog, map, staleness};
    for (merge, written_open) in [(false, false), (true, false), (false, true), (true, true)] {
        let (dir, project) = studio_test_support::repo();
        let data = tempfile::tempdir().unwrap();
        let file = data.path().join("map-state.json");
        let store = BriefStore::open(data.path()).unwrap();
        let pair = land_pair(dir.path(), &store, !merge);
        let commit = &pair[1].commit;
        let mut brief = store.latest(7).unwrap();
        if !written_open {
            brief.head = commit.clone();
        }
        brief.brief = studio_understanding::pr_brief::parse_reply(
            &Fake::new().write("opus", "").unwrap().text,
        )
        .unwrap();
        let lit = names(&["alpha", "beta", "gamma"]);
        brief.brief.chapters[0].steps[0].on = lit.clone();
        // An older build walked this merge but didn't recognise the subject.
        let pr = (!merge).then_some(7);
        let entry = |commit: &str, pr| fog::Entry {
            commit: commit.into(),
            pr,
            strength: fog::Strength::Thin,
            why: vec![],
            lines: 1,
        };
        let others = vec![entry(&pair[0].commit, Some(7)), entry("other", Some(8))];
        let before = map::update_user(&file, &project, |u| {
            u.staleness.since = Some(1);
            u.fog.processed = Some(commit.clone());
            u.fog.reviews_started = true;
            u.fog
                .reads
                .entry(8)
                .or_default()
                .mark(0, "old", vec![lit], 1);
            u.fog.parts.insert("alpha".into(), others.clone());
            if written_open {
                for part in ["alpha", "beta"] {
                    u.fog
                        .parts
                        .entry(part.into())
                        .or_default()
                        .push(entry(commit, pr));
                }
            } else {
                u.fog.files.insert(
                    commit.clone(),
                    fog::FileEntry {
                        pr,
                        paths: [
                            ("alpha/a".into(), 1),
                            ("beta/b".into(), 2),
                            ("unowned".into(), 3),
                        ]
                        .into(),
                    },
                );
            }
        })
        .unwrap();
        let source = store_map(dir.path());
        let bands =
            |u: &map::UserState| staleness::bands(u, &source, &Default::default(), 10_000_000);
        assert_eq!(bands(&before).len(), 3);
        finish_chapter(&file, &project, &brief, 0, Some(commit.clone())).unwrap();
        fog::refresh(dir.path(), &file, &project, true).unwrap();
        let after = map::read_user(&file, &project);
        assert_eq!(after.fog.parts, [("alpha".into(), others)].into());
        if !written_open {
            assert_eq!(
                after.fog.files[commit].paths,
                [("unowned".into(), 3)].into()
            );
        }
        assert_eq!(bands(&after), [("gamma".into(), 3)].into());
        for part in ["alpha", "beta"] {
            assert_eq!(
                after.staleness.parts[part].kind,
                staleness::Activity::Chapter
            );
        }
    }
}

#[test]
fn a_past_story_read_survives_restart_without_moving_another_landings_mist_or_bands() {
    let (dir, project) = studio_test_support::repo();
    let data = tempfile::tempdir().unwrap();
    let file = data.path().join("map-state.json");
    let store = BriefStore::open(data.path()).unwrap();
    let pair = land_pair(dir.path(), &store, true);
    let briefs = PrBriefs::new(Some(std::sync::Arc::new(StoryWriter::default())));
    let write = |i: usize| {
        briefs
            .write_past(&project, &pair[i].commit, None, &store, Some(&file))
            .unwrap()
    };
    let first = write(0);
    let second = write(1);
    let before = crate::map::update_user(&file, &project, |u| {
        u.staleness.since = Some(1);
        u.fog.reads = read_at(1, "open").fog.reads;
        u.fog.files.insert(
            second.head.clone(),
            crate::fog::FileEntry {
                pr: Some(7),
                paths: [("alpha/work.rs".into(), 1)].into(),
            },
        );
    })
    .unwrap();
    let bands = |u: &crate::map::UserState| {
        crate::staleness::bands(u, MAP, &Default::default(), 10_000_000)
    };
    assert_eq!(bands(&before)["alpha"], 3);
    let marks = |commit: &str| {
        let store = BriefStore::open(data.path()).unwrap();
        let user = crate::map::read_user(&file, &project);
        panel_of(dir.path(), &store, Some(&user), None, 7, Some(commit))
            .unwrap()
            .chapters_read
    };
    finish_chapter(&file, &project, &first, 0, Some(first.head.clone())).unwrap();
    let after = crate::map::read_user(&file, &project);
    assert_eq!(after.fog.reads, before.fog.reads);
    assert_eq!(after.fog.files, before.fog.files);
    assert_eq!(bands(&after), bands(&before));
    assert_eq!(marks(&first.head), [0]);
    assert!(marks(&second.head).is_empty());
    write(0);
    assert!(marks(&first.head).is_empty());
}

#[test]
fn a_past_story_supplies_landed_decisions_but_no_number_based_offer() {
    use crate::part_catch_ups::{Offer, offer};
    use crate::ratify::{self, ChangesCache, Project};
    let (dir, project) = studio_test_support::repo();
    let setup = tempfile::tempdir().unwrap();
    let pair = land_pair(dir.path(), &BriefStore::open(setup.path()).unwrap(), false);
    let data = tempfile::tempdir().unwrap();
    let store = BriefStore::open(data.path()).unwrap();
    let briefs = PrBriefs::new(Some(std::sync::Arc::new(StoryWriter::default())));
    for case in &pair {
        briefs
            .write_past(&project, &case.commit, None, &store, None)
            .unwrap();
    }
    assert!(store.latest(7).is_none());
    let mut tray = [ready(7)];
    briefs.annotate_with(&project, &store, None, &mut tray);
    assert!(tray[0].brief.is_none());
    let fog = crate::fog::UnreadCommit {
        commit: pair[0].commit.clone(),
        pr: Some(7),
        strength: crate::fog::Strength::Thin,
        lines: 1,
        why: vec![],
        paths: vec![],
    };
    assert!(matches!(
        offer(dir.path(), &[fog], "alpha", &|pr| Some(lit_parts(
            &store.latest(pr)?.brief
        ))),
        Offer::CatchUp { .. }
    ));
    let file = data.path().join("map-state.json");
    let cache = ChangesCache::default();
    let rows = |commit: &str| {
        ratify::pr_rows(
            &cache,
            &project,
            Project::default(),
            7,
            None,
            Some((commit, &file)),
            Some(&store),
        )
        .unwrap()
    };
    let commit = &pair[0].commit;
    crate::map::update_user(&file, &project, |u| {
        u.fog.files.insert(
            commit.clone(),
            crate::fog::FileEntry {
                pr: None,
                paths: [("alpha/work.rs".into(), 1)].into(),
            },
        );
    })
    .unwrap();
    assert!(
        rows(&pair[1].commit).is_none(),
        "only the other #7 is unread"
    );
    let opened = rows(commit).unwrap();
    let story = store.past(7, commit).unwrap();
    finish_chapter(&file, &project, &story, 0, Some(commit.clone())).unwrap();
    assert!(opened.iter().any(|row| row.text == "Keep the order"));
    assert!(
        rows(commit).is_none(),
        "the next opening has nothing to ratify"
    );
}

/// A Personal map of one part, `mine`, which owns every file, in `repo`'s Git folder.
fn personal_map(repo: &Path) {
    let map = r#"{ "version": 2,
      "parts": [{ "id": "mine", "name": "Mine", "caption": "c", "purpose": "p", "holds": [], "tier": "core", "paths": ["alpha/", "beta/", "docs/"] }],
      "actors": [], "links": [], "ignored": [], "laws": [], "flows": [] }"#;
    put(repo, ".git/plotkeeper/system-map.json", map);
    let shown = crate::map::read_map(repo).source;
    assert_eq!(shown.as_deref(), Some(map), "the Personal map is on screen");
}

/// The files the code of `alpha`'s step in PR 7's brief holds.
fn alphas_code(project: &str, head: &str, landed: bool) -> Vec<String> {
    let found = crate::map::pr_diff(crate::map::PrDiffArgs {
        landed: landed.then(|| head.into()),
        project: project.into(),
        number: 7,
        head: head.into(),
        title: "Alpha".into(),
        parts: Some(names(&["alpha"])),
        paths: None,
        base: None,
    });
    let files = found.unwrap().files;
    files.into_iter().map(|file| file.path).collect()
}

#[test]
fn a_personal_map_beside_a_teams_changes_no_answer_about_a_pr() {
    use crate::personal_map::{Which, map_show};
    use crate::ratify::{self, ChangesCache, Project};
    crate::isolated_home::set();
    // The team's map committed: a landed PR's brief, code, Map diff and Ratify.
    let (dir, project) = studio_test_support::repo();
    let repo = dir.path();
    let data = tempfile::tempdir().unwrap();
    let store = BriefStore::open(data.path()).unwrap();
    let commit = land_pair(repo, &store, false)[0].commit.clone();
    let file = data.path().join("map-state.json");
    crate::map::update_user(&file, &project, |u| {
        let paths = [("alpha/work.rs".into(), 1)].into();
        let entry = crate::fog::FileEntry { pr: None, paths };
        u.fog.files.insert(commit.clone(), entry);
    })
    .unwrap();
    let cache = ChangesCache::default();
    let rows = |store: &BriefStore| {
        let landing = Some((commit.as_str(), file.as_path()));
        ratify::pr_rows(
            &cache,
            &project,
            Project::default(),
            7,
            None,
            landing,
            Some(store),
        )
        .unwrap()
    };
    let asked = || {
        let writer = std::sync::Arc::new(StoryWriter::default());
        let briefs = PrBriefs::new(Some(writer.clone()));
        let fresh = tempfile::tempdir().unwrap();
        let store = BriefStore::open(fresh.path()).unwrap();
        let story = briefs.write_past(&project, &commit, None, &store, None);
        assert_eq!(story.unwrap().shape.required, ["alpha"]);
        let prompts = writer.0.lock().unwrap().clone();
        let diff = crate::map_diff::of(repo, 7, None, Some(&commit)).expect("a Map diff");
        let rows = rows(&store).expect("something to ratify");
        (
            prompts,
            alphas_code(&project, &commit, true),
            serde_json::to_value(diff).unwrap(),
            serde_json::to_value(rows).unwrap(),
        )
    };
    let before = asked();
    assert_eq!(before.1, ["alpha/work.rs"]);
    personal_map(repo);
    assert_eq!(asked(), before);
    // Read to its end, the brief leaves nothing to ratify, as without the Personal map.
    let briefs = PrBriefs::new(Some(std::sync::Arc::new(StoryWriter::default())));
    let story = briefs.write_past(&project, &commit, None, &store, None);
    finish_chapter(&file, &project, &story.unwrap(), 0, Some(commit.clone())).unwrap();
    assert!(rows(&store).is_none());

    // Ratify asks while either map shows the landing's mist, so it never says "read" of a landing the map on screen still marks: here
    // a file no part of the team's map owns, which the brief is not about.
    crate::map::update_user(&file, &project, |u| {
        let paths = [("docs/a.md".into(), 1)].into();
        let entry = crate::fog::FileEntry { pr: None, paths };
        u.fog.files.insert(commit.clone(), entry);
    })
    .unwrap();
    for (which, asks) in [(Which::Mine, true), (Which::Team, false)] {
        map_show(&project, which).unwrap();
        let shown = crate::map::read_map(repo).source.unwrap();
        let user = crate::map::read_user(&file, &project);
        let misted = !crate::fog::unread_parts(&user, &shown, &commit).is_empty();
        assert_eq!((misted, rows(&store).is_some()), (asks, asks), "{which:?}");
    }
    map_show(&project, Which::Mine).unwrap();
    crate::fog::clear_commits(
        &file,
        &project,
        None,
        &[commit.clone()].into(),
        &["mine".into()].into(),
    )
    .unwrap();
    assert!(rows(&store).is_none());

    // The team's map in the checkout alone, added and not committed: an open PR's brief and its code.
    let repo = Repo::uncommitted();
    repo.git(&["add", "-f", "system-map.json"]);
    let asked = || {
        let meta = PrMeta {
            number: 7,
            head: repo.head(),
            ..PrMeta::default()
        };
        let source = commands::gathered(&repo.path, meta, true).unwrap();
        (
            source.map_text,
            alphas_code(&repo.path, &repo.head(), false),
        )
    };
    let before = asked();
    assert_eq!(before.1, ["alpha/a.rs"]);
    personal_map(repo.dir.path());
    assert_eq!(asked(), before);
}

#[test]
fn explore_this_reads_the_teams_map_for_a_briefs_figure_and_the_one_on_screen_for_a_flow() {
    use crate::personal_map::{Which, map_show};
    use serde_json::json;
    use studio_understanding::pr_brief::{Chapter, Step};
    let app = story_app();
    let (dir, project) = studio_test_support::repo();
    let store = commands::store_of(&project).unwrap();
    land_pair(dir.path(), &store, false);
    let mut brief = StoredBrief {
        pr: 7,
        head: "h".into(),
        written_at: u64::MAX,
        ..StoredBrief::default()
    };
    brief.brief.chapters = vec![Chapter {
        steps: vec![Step {
            on: names(&["alpha"]),
            ..Step::default()
        }],
        ..Chapter::default()
    }];
    store.put(&brief).unwrap();
    let mine = r#"{ "version": 2,
      "parts": [{ "id": "alpha", "name": "My part", "caption": "c", "purpose": "p", "holds": [], "tier": "core", "paths": ["docs/"] },
        { "id": "other", "name": "My other", "caption": "c", "purpose": "p", "holds": [], "tier": "core", "paths": ["alpha/"] }],
      "actors": [], "links": [{ "id": "l", "from": "alpha", "to": "other", "kind": "import" }], "ignored": [], "laws": [],
      "flows": [{ "id": "mine", "name": "My flow", "hops": [{ "link": "l", "text": "It runs." }] }] }"#;
    put(dir.path(), ".git/plotkeeper/system-map.json", mine);
    let explored = |subject: serde_json::Value| {
        let subject = serde_json::from_value(subject).unwrap();
        crate::micro_worlds::micro_world_explore(&app, project.clone(), subject)
            .map(|found| found.prompt.unwrap())
    };
    for which in [Which::Mine, Which::Team] {
        map_show(&project, which).unwrap();
        let figure = json!({ "kind": "figure", "pr": 7, "chapter": 0, "step": 0 });
        let figure = explored(figure).unwrap_or_else(|why| panic!("{which:?}: {why}"));
        assert!(figure.contains("alpha/"), "{which:?}: {figure}");
        assert!(!figure.contains("My part"), "{which:?}: {figure}");
        let flow = explored(json!({ "kind": "flow", "id": "mine" }));
        assert_eq!(flow.is_ok(), which == Which::Mine, "{which:?}: {flow:?}");
    }
}

// @law: old-stored-files-load
// Uses only the readers and fields available at the merge base so this test can run there too.
#[test]
fn past_story_samples_keep_the_fields_older_builds_read() {
    use studio_understanding::pr_brief::{BriefRecord, StoredBrief};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../understanding/tests/fixtures/stored");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let story: StoredBrief =
        serde_json::from_str(&read("pr-brief-v13/stored-brief-past.json")).unwrap();
    let record: BriefRecord =
        serde_json::from_str(&read("pr-brief-v13/pr-brief-records.jsonl")).unwrap();
    let user = crate::map::read_user(&dir.join("map-state-v1/map-state.json"), "/example");
    assert_eq!(story.pr, 488);
    assert_eq!(story.brief.chapters.len(), 1);
    assert_eq!(story.brief.chapters[0].parts, ["alpha"]);
    assert_eq!(record.head, story.head);
    assert_eq!(record.calls.len(), 2);
    assert_eq!(crate::fog::chapters_read_at(&user, 488, "open"), [0]);
}

pub(crate) fn story_app() -> crate::App {
    use std::sync::Arc;
    use studio_understanding::{CardStore, FakeWriter, RiskNotes};
    struct Silent;
    impl studio_understanding::Effects for Silent {
        fn list(&self) {}
        fn name(&self, _: &str, _: &str) {}
        fn log(&self, _: String) {}
    }
    crate::isolated_home::set();
    let log = studio_hook::data_dir(&std::env::home_dir().unwrap()).join("events.jsonl");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    let mut app = crate::App::open_with(
        &log,
        Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap())),
        Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap())),
        Arc::new(FakeWriter),
        Arc::new(Silent),
    )
    .unwrap();
    app.briefs = PrBriefs::new(Some(Arc::new(StoryWriter::default())));
    app
}

/// Who writes is the settings' choice at the start of each write: a missing program is named, and the installed one never steps in.
#[test]
fn the_chosen_writer_writes_and_a_missing_one_is_named_and_never_replaced() {
    use studio_test_support::{Behaviour, calls, fake, fake_codex};
    use studio_understanding::{ClaudeWriter, pr_brief::CallKind};
    crate::isolated_home::set();
    let [settings, _] = crate::settings::paths().unwrap();
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    // On native Windows only the native build counts.
    let install = |name: &str| match name {
        "Claude Code" if cfg!(windows) => "Install Claude Code's native build (claude.exe).",
        _ => "Install it, then restart plotkeeper.",
    };
    let missing = |name: &str| Some(format!("{name}, which was not found. {}", install(name)));
    let codex = r#""writer": "codex""#;
    // (claude found, codex found, the settings, the model that writes, what writing needs)
    let (low, medium) = ("--effort low", "--effort medium");
    for (claude, has_codex, briefs, model, needs) in [
        (true, false, "", Some("opus"), None),
        (true, true, "", Some("opus"), None),
        (true, true, r#""model": "sonnet""#, Some("sonnet"), None),
        (false, true, "", None, missing("Claude Code")),
        (false, true, codex, Some("gpt-6.2-sol"), None),
        (true, false, codex, None, missing("Codex")),
        (
            true,
            true,
            r#""writer": "codex", "model": "opus""#,
            None,
            Some("another `prBriefs.model` in settings.json, as Codex does not write them with \"opus\".".into()),
        ),
        (
            true,
            true,
            r#""writer": "agy""#,
            None,
            Some("another `prBriefs.writer` in settings.json, as this one does not write them.".into()),
        ),
    ] {
        std::fs::write(&settings, format!(r#"{{ "prBriefs": {{ {briefs} }} }}"#)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let folder = || dir.path().to_path_buf();
        let program = |found: bool, name: &str| {
            let says = Behaviour {
                stdout: concat!(
                    r#"{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}"#,
                    "\n",
                    r#"{"type":"turn.completed","usage":{}}"#
                )
                .into(),
                record: true,
                ..Default::default()
            };
            if found && name == "codex" {
                fake_codex(dir.path(), name, &says)
            } else if found {
                fake(dir.path(), name, &says)
            } else {
                name.into()
            }
        };
        let (claude_program, codex_program) = (program(claude, "claude"), program(has_codex, "codex"));
        let programs = ClaudeWriter::new(claude_program.clone(), folder())
            .with_codex(codex_program.clone(), folder());
        let queue = PrBriefs::of(std::sync::Arc::new(programs));
        let row = format!("{claude} {has_codex} {briefs}");
        let chosen = queue.chosen();
        assert_eq!(chosen.as_ref().ok().map(|c| c.model.as_str()), model, "{row}");
        if let Ok(chosen) = &chosen {
            // The program the settings name is the one that runs, at that choice's effort, and a press that named the other gets nothing.
            let codexs = briefs.contains("codex");
            let (named, other, ran, idle, effort) = if codexs {
                (WriterKind::Codex, WriterKind::Claude, &codex_program, &claude_program, medium)
            } else {
                (WriterKind::Claude, WriterKind::Codex, &claude_program, &codex_program, low)
            };
            chosen
                .writer
                .write_with_facts(&chosen.model, CallKind::Write, "facts", "prompt")
                .unwrap();
            let args = calls(ran).pop().unwrap().args.join(" ");
            assert!(args.contains(effort) && args.contains(&chosen.model), "{row}: {args}");
            assert!(!idle.is_absolute() || calls(idle).is_empty(), "{row}");
            assert_eq!(queue.chosen_as(named).unwrap().kind, named, "{row}");
            let refused = queue.chosen_as(other).err().unwrap();
            let said = format!("another press: {} writes explanations now, not {}.", named.agent(), other.agent());
            assert_eq!(refused, said, "{row}");
        }
        assert_eq!(chosen.err(), needs, "{row}");
        assert_eq!(queue.writes(), needs.is_none(), "{row}");
        let page = queue.writers(None);
        assert_eq!(page.needs, needs, "{row}");
        let listed: Vec<_> = (page.choices.iter())
            .map(|c| (c.kind, c.provider, c.model.as_str(), c.found))
            .collect();
        assert_eq!(
            listed,
            [
                (WriterKind::Claude, "Anthropic", "opus", claude),
                (WriterKind::Claude, "Anthropic", "sonnet", claude),
                (WriterKind::Codex, "OpenAI", "gpt-6.2-sol", has_codex),
            ],
            "{row}"
        );
    }
}

/// The setting's button saves the program and model it shows, and an explanation by one that tells no cost has no price.
#[test]
fn the_page_saves_who_writes_and_codex_has_no_price() {
    crate::isolated_home::set();
    let app = std::sync::Arc::new(story_app());
    let mut text = serde_json::Value::Null;
    for (writer, model, priced) in [
        ("codex", "gpt-6.2-sol", false),
        ("claude", "sonnet", true),
        ("claude", "opus", true),
    ] {
        let [settings, _] = crate::settings::paths().unwrap();
        if text.is_null() {
            std::fs::remove_file(settings).ok();
        }
        let args = serde_json::json!({ "writer": writer, "model": model, "expected": text });
        text = crate::api::call(&app, &NoPage, "set_brief_writer", args).unwrap();
        let choice = crate::settings::brief_choice();
        assert_eq!(serde_json::json!(choice.writer), writer);
        assert_eq!(choice.model, model);
        let (estimate, _) = app.runner.past_story_estimate(&choice);
        assert_eq!(estimate.is_some(), priced, "{writer}");
    }
}

/// The page sends what it played: the story may have been rewritten, or its PR merged, since it opened.
#[test]
#[allow(clippy::too_many_lines, reason = "a table of cases, one per row")]
fn a_finished_chapter_counts_for_the_story_played_and_its_landing() {
    use crate::prs::{Looked, Trigger};
    use serde_json::json;
    use studio_test_support::{git, repo};
    let app = std::sync::Arc::new(story_app());
    let later = studio_understanding::millis() + 3_600_000;
    let open = r#"{"number":7,"isDraft":false,"state":"OPEN","headRefOid":"open"}"#;
    for (name, subject, past, written_at, ready, sent, want) in [
        (
            "merged since",
            "Work (#7)",
            false,
            5,
            false,
            Some(0),
            "landing",
        ),
        (
            "an older page",
            "Work (#7)",
            false,
            5,
            false,
            None,
            "landing",
        ),
        (
            "an older landing",
            "Work (#7)",
            false,
            later,
            false,
            Some(0),
            "number",
        ),
        ("not landed", "Work", false, 5, false, Some(0), "number"),
        ("still open", "Work (#7)", false, 5, true, Some(0), "number"),
        (
            "open, rewritten",
            "Work (#7)",
            false,
            5,
            false,
            Some(1),
            "nothing",
        ),
        ("past", "Work (#7)", true, 0, false, Some(0), "landing"),
        (
            "past, an older page",
            "Work (#7)",
            true,
            0,
            false,
            None,
            "landing",
        ),
        (
            "past, rewritten",
            "Work (#7)",
            true,
            0,
            false,
            Some(1),
            "nothing",
        ),
    ] {
        let (dir, project) = repo();
        put(dir.path(), "system-map.json", MAP);
        put(dir.path(), "alpha/a.rs", "work");
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-qm", subject]);
        let commit = git(dir.path(), &["rev-parse", "HEAD"]);
        let store = store_of(&project).unwrap();
        // Two chapters light alpha, and the first was read while the PR was open.
        let story = if past {
            app.briefs
                .write_past(&project, &commit, None, &store, None)
                .unwrap()
        } else {
            let reply = Fake::new().write("opus", "").unwrap().text;
            let mut brief = studio_understanding::pr_brief::parse_reply(&reply).unwrap();
            brief.chapters.push(brief.chapters[0].clone());
            let brief = StoredBrief {
                pr: 7,
                head: "open".into(),
                written_at,
                brief,
                ..Default::default()
            };
            store.put(&brief).unwrap();
            brief
        };
        let chapter = story.brief.chapters.len() - 1;
        let file = crate::map::state_file().unwrap();
        let before = crate::map::update_user(&file, &project, |u| {
            u.fog
                .reads
                .entry(7)
                .or_default()
                .mark(0, "open", lit_parts(&story.brief), 1);
            let entry = crate::fog::Entry {
                commit: commit.clone(),
                pr: Some(7),
                strength: crate::fog::Strength::Thin,
                why: vec![],
                lines: 1,
            };
            u.fog.parts.insert("alpha".into(), vec![entry]);
        })
        .unwrap();
        if ready {
            let view = |_: &str| Looked::Found(open.into());
            let now = std::time::Instant::now();
            app.prs.ask(
                &project,
                Trigger::TurnEnd,
                now,
                &["pr".into()],
                view,
                || None,
            );
        }
        let mut args =
            json!({"project": project, "number": 7, "chapter": chapter, "head": story.head});
        if past {
            args["landed"] = commit.clone().into();
        }
        if let Some(newer) = sent {
            args["writtenAt"] = (story.written_at - newer).into();
        }
        let reply = crate::api::call(&app, &NoPage, "brief_chapter_done", args);
        assert!(reply.is_ok(), "{name}: {reply:?}");
        let after = crate::map::read_user(&file, &project);
        let got = if after == before {
            "nothing"
        } else if after.fog.reads != before.fog.reads {
            assert_eq!(after.fog.parts, before.fog.parts, "{name}");
            "number"
        } else {
            assert!(after.fog.past_reads.contains_key(&commit), "{name}");
            assert!(after.fog.parts.is_empty(), "{name}: the mist stays");
            "landing"
        };
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn past_story_offer_counts_placed_and_unowned_files_on_todays_map() {
    use serde_json::json;
    use studio_test_support::{git, repo};
    let mut app = story_app();
    for (placed, unowned, ignored, tier, expected) in [
        (1, 14, 0, "black-box", json!("moved")),
        (2, 0, 2, "core", json!(null)),
        (1, 1, 0, "core", json!(null)),
        (1, 1, 2, "core", json!(null)),
        (1, 0, 0, "black-box", json!("untracked")),
        (0, 1, 0, "core", json!("no-part")),
        (0, 0, 2, "core", json!("map-only")),
        (0, 0, 0, "core", json!("map-only")),
        (0, 0, 0, "missing", json!("no-writer")),
    ] {
        let (dir, project) = repo();
        let at = dir.path();
        for (folder, n) in [("alpha", placed), ("old", unowned), ("tools", ignored)] {
            for i in 0..n {
                put(at, &format!("{folder}/{i}.rs"), "work");
            }
        }
        if placed + unowned == 0 {
            put(at, "system-map.json", MAP);
        }
        git(at, &["add", "-A"]);
        git(at, &["commit", "-qm", "Work (#7)"]);
        let commit = git(at, &["rev-parse", "HEAD"]);
        put(at, "system-map.json", &stale_map().to_string());
        git(at, &["add", "-A"]);
        git(at, &["commit", "-qm", "Today"]);
        if tier == "missing" {
            app.briefs = PrBriefs::new(None);
        }
        crate::map::update_user(&crate::map::state_file().unwrap(), &project, |u| {
            u.tiers.insert("alpha".into(), tier.into());
        })
        .unwrap();
        let panel = json!(pr_panel(&app, project.clone(), 7, Some(commit.clone())).unwrap());
        assert_eq!(
            panel["past"]["reason"], expected,
            "{placed}/{unowned}/{ignored} {tier}"
        );
        assert_eq!(panel["past"]["state"], "ready");
        assert!(
            panel["past"]["estimate"]["text"]
                .as_str()
                .unwrap()
                .contains("0.19")
        );
        assert_eq!(panel["past"]["median_ms"], json!(null));
        assert_eq!(panel.get("usage"), None);
        if !expected.is_null() {
            let shared = std::sync::Arc::new(app);
            let reply = crate::api::call(
                &shared,
                &NoPage,
                "write_past_story",
                json!({"project":project,"number":7,"landed":commit}),
            );
            assert!(
                matches!(&reply, Ok(value) if value["reason"] == expected),
                "{reply:?}"
            );
            app = std::sync::Arc::try_unwrap(shared).ok().unwrap();
        }
        assert!(store_of(&project).unwrap().records().is_empty());
    }
}

pub(crate) struct NoPage;
impl crate::api::Page for NoPage {
    fn focus(&self, _: bool) {}
}

#[test]
fn past_story_gh_is_separate_and_caches_every_answer() {
    use std::sync::Arc;
    use studio_test_support::{fake::calls, git, repo};
    let mut app = story_app();
    let (dir, project) = repo();
    put(dir.path(), "alpha/a.rs", "work");
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "Work (#7)"]);
    let commit = git(dir.path(), &["rev-parse", "HEAD"]);
    put(dir.path(), "system-map.json", MAP);
    for (name, auth, mut lookup, _) in gh_cases(&commit) {
        lookup.record = true;
        let want = match name {
            "missing" => "missing",
            "signed out" => "installed",
            "matched" => "account",
            "broken auth" => "error",
            _ => continue,
        };
        let data = tempfile::tempdir().unwrap();
        let gh = if name == "missing" {
            data.path().join("missing")
        } else {
            past_gh(data.path(), auth, &lookup)
        };
        app.briefs = PrBriefs::new(None);
        app.briefs.gh.set(gh.to_str().unwrap().into()).unwrap();
        let shared = Arc::new(app);
        pr_panel(&shared, project.clone(), 7, Some(commit.clone())).unwrap();
        assert!(calls(&gh).is_empty());
        for _ in 0..2 {
            let got = crate::api::call(
                &shared,
                &NoPage,
                "past_story_gh",
                serde_json::json!({"project":project}),
            );
            match got {
                Err(crate::api::Failure::Failed(_)) if want == "error" => (),
                reply => assert!(
                    matches!(&reply,Ok(value) if value==want),
                    "{name}: {reply:?}"
                ),
            }
        }
        assert_eq!(calls(&gh).len(), usize::from(name != "missing"), "{name}");
        app = Arc::try_unwrap(shared).ok().unwrap();
    }
}

struct Changes(std::sync::mpsc::Sender<()>);
impl crate::Sink for Changes {
    fn emit(&self, name: &str, _: serde_json::Value) {
        if name == "map-landed" {
            self.0.send(()).ok();
        }
    }
    fn focused(&self) -> bool {
        true
    }
    fn replayed(&self) {}
}

#[test]
fn past_story_command_reports_progress_failure_retry_and_storage() {
    use serde_json::json;
    use std::{
        sync::{Arc, mpsc::channel},
        time::Duration,
    };
    use studio_test_support::{git, repo};
    let mut app = story_app();
    let (dir, project) = repo();
    let repo = dir.path();
    fail_check_on("a-diff-the-check-stops-on", Fault::Error);
    let [commit, unknown, reused, unsent] = [7, 8, 9, 10].map(|number| {
        let text = ["work", "a-diff-the-check-stops-on"][usize::from(number == 10)];
        put(repo, &format!("alpha/{number}.rs"), text);
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", &format!("Work (#{number})")]);
        git(repo, &["rev-parse", "HEAD"])
    });
    put(repo, "system-map.json", MAP);
    let data = tempfile::tempdir().unwrap();
    let configure = |case| {
        let (_, auth, lookup, _) = gh_cases(&commit)
            .into_iter()
            .find(|row| row.0 == case)
            .unwrap();
        past_gh(data.path(), auth, &lookup)
    };
    let (started, writing) = channel();
    let (release, wait) = channel();
    let (send, changed) = channel();
    app.events.set(Arc::new(Changes(send)));
    app.briefs = PrBriefs::new(Some(Arc::new(Blocking {
        started: Mutex::new(started),
        release: Mutex::new(wait),
    })));
    app.briefs
        .gh
        .set(configure("network").to_str().unwrap().into())
        .unwrap();
    let app = Arc::new(app);
    let press_on = |number: u64, commit: &str| {
        let result = crate::api::call(
            &app,
            &NoPage,
            "write_past_story",
            json!({"project":project,"number":number,"landed":commit}),
        );
        assert!(result.is_ok(), "{result:?}");
        result.unwrap()
    };
    let press = || press_on(7, &commit);
    let panel_at = |number, commit: &str| {
        json!(pr_panel(&app, project.clone(), number, Some(commit.into())).unwrap())
    };
    let panel = || panel_at(7, &commit);
    let until_on = |number, commit: &str, state: &str| {
        for _ in 0..10 {
            changed.recv_timeout(Duration::from_secs(10)).unwrap();
            let reply = panel_at(number, commit);
            if reply["past"]["state"] == state {
                return reply;
            }
        }
        panic!("never saw {state}");
    };
    let until = |state: &str| until_on(7, &commit, state);
    assert_eq!(press()["kind"], "started");
    let failed = until("failed");
    assert!(failed["brief_head"].is_null() && failed["past"]["refused"].is_null());
    configure("signed out");
    assert_eq!(press()["kind"], "started");
    writing.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(panel()["past"]["stage"]["kind"], "writing");
    assert_eq!(press()["kind"], "writing");
    release.send(()).unwrap();
    writing.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(panel()["past"]["stage"]["kind"], "checking");
    drop(release);
    let stored = until("stored");
    assert_eq!(stored["brief_head"], commit);
    assert_eq!(stored["past"]["rewrite_with_gh"], true);
    assert_eq!(store_of(&project).unwrap().records().len(), 1);
    configure("matched");
    assert_eq!(press()["kind"], "started");
    assert_eq!(until("stored")["past"]["rewrite_with_gh"], false);
    assert_eq!(press()["kind"], "stored");
    assert_eq!(store_of(&project).unwrap().records().len(), 2);
    // GitHub has no description to add to these two, whoever is signed in.
    for (number, landed, case, reason) in [
        (8, &unknown, "no origin", "no_pr"),
        (9, &reused, "reused", "different_pr"),
    ] {
        configure(case);
        assert_eq!(press_on(number, landed)["kind"], "started");
        let stored = until_on(number, landed, "stored");
        let story = store_of(&project).unwrap().past(number, landed).unwrap();
        assert_eq!(json!(story.partial_facts.commit_only), reason);
        assert_eq!(stored["past"]["rewrite_with_gh"], false, "{case}");
        assert_eq!(press_on(number, landed)["kind"], "stored", "{case}");
    }
    // The secret check stops one, and that is not said to be a broken writer.
    assert_eq!(press_on(10, &unsent)["kind"], "started");
    assert_eq!(until_on(10, &unsent, "failed")["past"]["refused"], NOT_SENT);
}

/// The map [`OpenPrs`]' `main` holds: a core part, and a law a test tags.
const LAW_MAP: &str = r#"{ "version": 2,
  "parts": [{ "id": "alpha", "name": "Alpha", "caption": "c", "purpose": "p", "holds": [], "tier": "core", "paths": ["alpha/"] }],
  "actors": [], "links": [], "ignored": ["docs/", "system-map.json"], "flows": [],
  "laws": [{ "id": "alpha-check", "on": "alpha", "backing": "check", "text": "Alpha keeps order." }] }"#;

/// An app over a repository with open PRs, each of which changes `alpha`, and a `gh` that answers for them; its writer counts what it is
/// asked (spec #1485, "Consent").
struct OpenPrs {
    app: std::sync::Arc<crate::App>,
    writer: std::sync::Arc<StoryWriter>,
    repo: Repo,
    bin: tempfile::TempDir,
    heads: std::collections::BTreeMap<u64, String>,
    drafts: BTreeSet<u64>,
    /// GitHub's copy of the repository, once a fork's PR needs one.
    origin: Option<tempfile::TempDir>,
}

impl OpenPrs {
    /// With `settings.json` holding `settings` (none: no file), where PROJECT is this project's folder.
    fn new(settings: Option<&str>) -> Self {
        use std::sync::Arc;
        let bin = tempfile::tempdir().unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let folders = [bin.path().to_path_buf()]
            .into_iter()
            .chain(std::env::split_paths(&path));
        let paths = std::env::join_paths(folders).unwrap();
        // SAFETY: nextest runs each test in its own process, and this one's earlier apps, if any, are idle. `gh` is this one's fake,
        // by name, since no login shell is there to say where another is.
        unsafe {
            std::env::set_var("PATH", paths);
            std::env::set_var("SHELL", bin.path().join("no-shell"));
        }
        let writer = Arc::new(StoryWriter::default());
        let repo = Repo::new();
        repo.git(&["checkout", "-q", "main"]);
        repo.commit(&[
            ("system-map.json", LAW_MAP),
            ("alpha/law.rs", "// @law: alpha-check\n"),
        ]);
        let prs = Self {
            app: Self::start(&writer),
            writer,
            repo,
            bin,
            heads: Default::default(),
            drafts: Default::default(),
            origin: None,
        };
        prs.settings(settings);
        prs
    }

    fn start(writer: &std::sync::Arc<StoryWriter>) -> std::sync::Arc<crate::App> {
        let mut app = story_app();
        app.briefs = PrBriefs::new(Some(writer.clone()));
        std::sync::Arc::new(app)
    }

    /// plotkeeper stops and starts again: what is only in memory is gone.
    fn restart(&mut self) {
        self.app = Self::start(&self.writer);
    }

    fn settings(&self, text: Option<&str>) {
        let [file, _] = crate::settings::paths().unwrap();
        std::fs::remove_file(&file).ok();
        if let Some(text) = text {
            std::fs::write(&file, for_project(text, &self.repo.path)).unwrap();
        }
    }

    fn settings_text(&self) -> Option<String> {
        std::fs::read_to_string(&crate::settings::paths().unwrap()[0]).ok()
    }

    /// The answer the person gives: `set_pr_briefs_auto`, as the page sends it, a yes with the programs it names.
    fn answer(&self, on: bool) {
        let who = crate::api::call(&self.app, &NoPage, "brief_writers", serde_json::json!({}));
        let who = who.unwrap();
        let named: BTreeSet<&str> = [&who["by"]["kind"], &who["reviewer"]["kind"]]
            .into_iter()
            .filter_map(|kind| kind.as_str())
            .collect();
        let saved = self.save(
            "set_pr_briefs_auto",
            serde_json::json!({ "on": on, "named": named }),
        );
        assert!(saved.is_ok(), "{saved:?}");
    }

    /// The person picks who writes, as the page sends it.
    fn pick(&self, writer: WriterKind) {
        let model = writer.brief_models()[0].model;
        let args = serde_json::json!({ "writer": writer, "model": model });
        let saved = self.save("set_brief_writer", args);
        assert!(saved.is_ok(), "{saved:?}");
    }

    /// Command `name` with `args`, this project and the settings' newest text.
    fn save(&self, name: &str, mut args: serde_json::Value) -> Result<serde_json::Value, String> {
        args["project"] = self.repo.path.clone().into();
        args["expected"] = serde_json::json!(self.settings_text());
        crate::api::call(&self.app, &NoPage, name, args).map_err(|e| format!("{e:?}"))
    }

    /// The project's answer as the map's state has it.
    fn consent(&self) -> String {
        let state = crate::map::map_state(self.repo.path.clone(), false, &self.app).unwrap();
        let state = serde_json::json!(state);
        state["pr_consent"].as_str().unwrap().to_string()
    }

    /// PR `number`, opened with a change to `alpha`, or pushed to again; its head.
    fn push(&mut self, number: u64) -> String {
        let text = format!("{number} {:?}", self.heads.get(&number));
        self.push_files(number, &[(&format!("alpha/{number}.rs"), &text)])
    }

    /// PR `number`, whose map change makes the check pass: it drops the law with its tag. Its head.
    fn loosen(&mut self, number: u64) -> String {
        let mut map: serde_json::Value = serde_json::from_str(LAW_MAP).unwrap();
        map["laws"] = serde_json::json!([]);
        let map = map.to_string();
        self.push_files(number, &[("system-map.json", &map), ("alpha/law.rs", "\n")])
    }

    fn push_files(&mut self, number: u64, files: &[(&str, &str)]) -> String {
        let branch = format!("pr-{number}");
        if self.heads.contains_key(&number) {
            self.repo.git(&["checkout", "-q", &branch]);
        } else {
            self.repo.git(&["checkout", "-q", "-b", &branch]);
        }
        self.repo.commit(files);
        self.pushed(number)
    }

    /// The folder of GitHub's copy of the repository, cloned at the first ask.
    fn origin(&mut self) -> std::path::PathBuf {
        use studio_test_support::git;
        if self.origin.is_none() {
            let dir = tempfile::tempdir().unwrap();
            // Not `repo.path`: on Windows it is a verbatim path (`canonicalize`), which git cannot clone.
            let from = self.repo.dir.path().to_string_lossy();
            git(dir.path(), &["clone", "-q", &from, "."]);
            let url = dir.path().to_string_lossy().replace('\\', "/");
            self.repo.git(&["remote", "add", "origin", &url]);
            self.origin = Some(dir);
        }
        self.origin.as_ref().unwrap().path().to_path_buf()
    }

    /// PR `number` of a fork, opened or pushed to again with `files`: its commits are only under `origin`'s `refs/pull/`, as GitHub
    /// keeps them. Its head.
    fn fork(&mut self, number: u64, files: &[(&str, &str)]) -> String {
        use studio_test_support::git;
        let origin = &self.origin();
        let from = self.heads.get(&number).map_or("main", String::as_str);
        git(origin, &["checkout", "-q", "--detach", from]);
        for (path, text) in files {
            put(origin, path, text);
        }
        git(origin, &["add", "-A"]);
        git(origin, &["commit", "-q", "-m", "change"]);
        let head = git(origin, &["rev-parse", "HEAD"]);
        let name = format!("refs/pull/{number}/head");
        git(origin, &["update-ref", &name, &head]);
        self.heads.insert(number, head.clone());
        self.gh(true);
        head
    }

    /// PR `number` is squashed onto `main`; its landed commit.
    fn merge(&mut self, number: u64) -> String {
        self.repo
            .git(&["merge", "-q", "--squash", &format!("pr-{number}")]);
        let title = format!("Work (#{number})");
        self.repo.git(&["commit", "-q", "-m", &title]);
        self.heads.remove(&number);
        self.gh(true);
        self.list();
        self.repo.head()
    }

    fn holds(&self, commit: &str) -> bool {
        let commit = format!("{commit}^{{commit}}");
        crate::map::git(Path::new(&self.repo.path), &["cat-file", "-e", &commit]).is_ok()
    }

    /// `main` moves on and PR `number` is rebased onto it, the same patch as before; its head.
    fn rebase(&mut self, number: u64) -> String {
        let text = self.repo.head();
        self.repo.commit(&[("docs/main.md", &text)]);
        self.repo.git(&["checkout", "-q", &format!("pr-{number}")]);
        self.repo.git(&["rebase", "-q", "main"]);
        self.pushed(number)
    }

    fn pushed(&mut self, number: u64) -> String {
        let head = self.repo.head();
        self.repo.git(&["checkout", "-q", "main"]);
        self.heads.insert(number, head.clone());
        self.gh(true);
        head
    }

    /// Whether `gh` holds its answers back.
    fn hold_gh(&self, hold: bool) {
        let file = self.bin.path().join("hold");
        if hold {
            std::fs::write(file, "").unwrap();
        } else {
            std::fs::remove_file(file).unwrap();
        }
    }

    /// How often `gh` was asked about PR `number`.
    fn asked(&self, number: u64) -> usize {
        let gh = self
            .bin
            .path()
            .join(if cfg!(windows) { "gh.exe" } else { "gh" });
        let view = ["pr".to_string(), "view".into(), number.to_string()];
        let calls = studio_test_support::calls(&gh);
        calls.iter().filter(|c| c.args.starts_with(&view)).count()
    }

    /// The person reads the brief stored for PR `number` at `head` to its end.
    fn read(&self, number: u64, head: &str) {
        let args = serde_json::json!({ "project": self.repo.path, "number": number, "chapter": 0, "head": head });
        let done = crate::api::call(&self.app, &NoPage, "brief_chapter_done", args);
        assert!(done.is_ok(), "{done:?}");
    }

    /// What `gh` answers from now on: each PR as it is, or, not `up`, a failure.
    fn gh(&self, up: bool) {
        use studio_test_support::fake::{Behaviour, fake_by_args};
        let fields =
            "title,body,headRefOid,mergedAt,createdAt,statusCheckRollup,closingIssuesReferences";
        let known = self.heads.iter().filter(|_| up);
        let known: Vec<(String, &String)> = known.map(|(n, head)| (n.to_string(), head)).collect();
        let args: Vec<[&str; 5]> = known
            .iter()
            .map(|(number, _)| ["pr", "view", number, "--json", fields])
            .collect();
        let answer = |(number, head): &(String, &String)| Behaviour {
            stdout: serde_json::json!({
                "title": format!("PR {number}"), "body": "", "headRefOid": head,
                "statusCheckRollup": [], "closingIssuesReferences": []
            })
            .to_string(),
            hold_while: Some(self.bin.path().join("hold")),
            ..Default::default()
        };
        let asked: Vec<(&[&str], Behaviour)> = args
            .iter()
            .zip(&known)
            .map(|(args, pr)| (args.as_slice(), answer(pr)))
            .collect();
        let offline = Behaviour {
            stderr: "error connecting to api.github.com".into(),
            code: 1,
            record: true,
            ..Default::default()
        };
        fake_by_args(self.bin.path(), "gh", &offline, &asked);
    }

    /// `gh pr list` answers with every PR.
    fn list(&self) {
        let list: Vec<_> = self
            .heads
            .iter()
            .map(|(number, head)| {
                serde_json::json!({ "number": number, "title": format!("PR {number}"), "state": "OPEN",
                    "isDraft": self.drafts.contains(number),
                    "headRefOid": head, "headRefName": format!("pr-{number}") })
            })
            .collect();
        self.app.prs.ask(
            &self.repo.path,
            crate::prs::Trigger::TurnEnd,
            std::time::Instant::now(),
            &[],
            |_| crate::prs::Looked::Failed,
            || Some(serde_json::json!(list).to_string()),
        );
    }

    /// One lookup, waited for to its end.
    fn look(&self) {
        self.list();
        let (seq, ready) = self.app.prs.ready_seq(&self.repo.path);
        for thread in lookup_later(&self.app, &self.repo.path, ready, seq) {
            thread.join().unwrap();
        }
    }

    /// Opens PR `number`'s brief as the page does, waiting for a write it starts: the reply, null for none.
    fn open(&self, number: u64, press: Option<bool>) -> serde_json::Value {
        let reply = self.ask(number, press);
        self.settle(number);
        reply
    }

    fn ask(&self, number: u64, press: Option<bool>) -> serde_json::Value {
        let args = serde_json::json!({ "project": self.repo.path, "number": number, "full": true, "press": press });
        let reply = crate::api::call(&self.app, &NoPage, "pr_brief", args);
        serde_json::to_value(reply.unwrap_or_else(|e| panic!("{e:?}"))).unwrap()
    }

    /// The person presses "Explain this PR" for PR `number`, whose words name `writer`: the reply.
    fn press(&self, number: u64, writer: WriterKind) -> serde_json::Value {
        let args =
            serde_json::json!({ "number": number, "full": true, "press": true, "writer": writer });
        self.save("pr_brief", args).unwrap()
    }

    /// Waits for a write of PR `number` that runs.
    fn settle(&self, number: u64) {
        let free = || self.app.briefs.claim(&self.repo.path, number, false);
        self.until(|| free().is_some());
    }

    fn until(&self, done: impl Fn() -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !done() {
            assert!(std::time::Instant::now() < end, "never came");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn store(&self) -> BriefStore {
        store_of(&self.repo.path).unwrap()
    }

    fn calls(&self) -> usize {
        self.writer.0.lock().unwrap().len()
    }

    /// The numbers of the PRs whose briefs were written, in order.
    fn written(&self) -> Vec<u64> {
        self.store().records().iter().map(|r| r.pr).collect()
    }

    fn tray(&self, number: u64) -> Option<BriefInfo> {
        let mut ready = self.app.prs.ready(&self.repo.path);
        self.app.briefs.annotate(&self.repo.path, &mut ready);
        ready.into_iter().find(|r| r.number == number)?.brief
    }
}

/// Not asked, and off: the answers under which nothing about a PR of PROJECT starts by itself.
const NOT_ON: [Option<&str>; 2] = [
    None,
    Some(r#"{ "prBriefs": { "auto": true, "projects": { "PROJECT": false } } }"#),
];

#[test]
fn without_an_on_a_pr_goes_to_the_writer_only_when_a_person_presses_for_it() {
    for settings in NOT_ON {
        let mut prs = OpenPrs::new(settings);
        let first = prs.push(1);
        prs.push(2);
        // At a start, and at the same head seen again.
        prs.look();
        prs.look();
        // An open that is no press, as a chapter's or the panel's: there is no brief, and none is written.
        for press in [None, Some(false)] {
            assert!(prs.open(1, press).is_null(), "{settings:?}");
        }
        assert_eq!(prs.calls(), 0, "{settings:?}");
        assert_eq!(prs.tray(1), None, "{settings:?}: nothing is said of it");
        // The panel has what explaining it uses, which a merged PR's offer has in `past`.
        let panel = pr_panel(&prs.app, prs.repo.path.clone(), 1, None).unwrap();
        let panel = serde_json::json!(panel);
        let estimate = panel["usage"]["estimate"]["text"]
            .as_str()
            .unwrap_or("none");
        assert!(estimate.contains("0.19"), "{panel}");
        assert_eq!(
            panel["usage"].get("median_ms"),
            Some(&serde_json::Value::Null)
        );
        assert_eq!(panel.get("past"), None);
        // The press writes this one, once, and saves nothing.
        assert_eq!(prs.open(1, Some(true))["writing"], true, "{settings:?}");
        assert_eq!(prs.written(), [1], "{settings:?}");
        assert_eq!(prs.open(1, Some(true))["brief"]["head"], first);
        assert_eq!(prs.written(), [1], "{settings:?}: it is stored");
        assert_eq!(
            prs.settings_text(),
            settings.map(|text| for_project(text, &prs.repo.path))
        );
        // The next PR, and the next head of this one, seen twice: still nothing by itself, and the older story stays to be read.
        let calls = prs.calls();
        prs.push(3);
        let pushed = prs.push(1);
        prs.look();
        prs.look();
        for number in [2, 3] {
            assert!(prs.open(number, None).is_null(), "{settings:?} {number}");
        }
        assert_eq!(prs.open(1, None)["brief"]["head"], first, "{settings:?}");
        // One whose write failed.
        prs.gh(false);
        assert_eq!(prs.open(1, Some(true))["writing"], true);
        assert!(prs.tray(1).unwrap().failed, "{settings:?}");
        assert_eq!(prs.open(1, None)["brief"]["head"], first, "{settings:?}");
        assert!(
            prs.tray(1).unwrap().failed,
            "{settings:?}: the open left it"
        );
        assert_eq!(prs.calls(), calls, "{settings:?}");
        // The person tries again.
        prs.gh(true);
        prs.open(1, Some(true));
        assert_eq!(prs.open(1, None)["brief"]["head"], pushed, "{settings:?}");
        assert_eq!(prs.written(), [1, 1], "{settings:?}");
    }
}

/// A press while a lookup of a project that is not "on" holds the PR's claim: the lookup stores what needs no writer, and the press then
/// has the story written; an open that is no press gets what is stored, and starts nothing.
#[test]
fn without_an_on_a_press_during_a_lookup_is_written_when_the_lookup_ends_and_an_open_is_not() {
    let mut prs = OpenPrs::new(None);
    let head = prs.push(1);
    // It loosens a law too, so the lookup stores the short brief that stands in for the story when there is no writer.
    let loosened = prs.loosen(2);
    prs.list();
    // The lookup of each is held where it asks `gh`.
    prs.hold_gh(true);
    let (seq, ready) = prs.app.prs.ready_seq(&prs.repo.path);
    let looking = lookup_later(&prs.app, &prs.repo.path, ready, seq);
    for number in [1, 2] {
        prs.until(|| prs.asked(number) > 0);
        assert!(prs.ask(number, None).is_null(), "{number}");
        assert_eq!(prs.tray(number), None, "{number}: only looked at");
    }
    assert_eq!(prs.ask(2, Some(true))["writing"], true);
    let tray = prs.tray(2).unwrap();
    assert_eq!((tray.writing, tray.asked), (true, true));
    // Another open of it is told of the same write, and does not make the press less.
    prs.ask(2, None);
    prs.hold_gh(false);
    for thread in looking {
        thread.join().unwrap();
    }
    prs.settle(2);
    assert_eq!(prs.written(), [2]);
    let story = prs.store().get(2, &loosened).unwrap();
    assert!(!story.short, "the full brief");
    assert!(prs.store().get(1, &head).is_none());
}

/// A lookup of a project that is not "on" still does what needs no writer (spec #1485, "Opening is not asking").
#[test]
fn without_an_on_a_lookup_does_what_needs_no_writer_and_marks_nothing_failed() {
    let mut prs = OpenPrs::new(None);
    let loosened = prs.loosen(2);
    // `gh` fails: nothing failed for the person, who asked for nothing, and the next lookup asks again.
    prs.gh(false);
    prs.look();
    assert_eq!(prs.tray(2), None);
    prs.gh(true);
    prs.look();
    let short = prs.store().get(2, &loosened).expect("the short brief");
    assert!(short.short && !short.loosenings.is_empty());
    assert_eq!(prs.calls(), 0);
    // It opens, and is not the PR's story: a press writes that.
    assert_eq!(prs.open(2, None)["brief"]["short"], true);
    assert_eq!(prs.open(2, Some(true))["writing"], true);
    assert_eq!(prs.open(2, None)["brief"]["head"], loosened);
    assert!(!prs.store().get(2, &loosened).unwrap().short);
    assert_eq!(prs.written(), [2]);
    // A story read to its end is carried over a rebase, with no call; one whose PR changed too stays as it is, to be read.
    let first = prs.push(1);
    prs.list();
    prs.open(1, Some(true));
    prs.read(1, &first);
    let calls = prs.calls();
    let rebased = prs.rebase(1);
    prs.read(2, &loosened);
    prs.rebase(2);
    prs.push(2);
    prs.look();
    prs.look();
    let opened = prs.open(1, None);
    assert_eq!(opened["brief"]["head"], rebased);
    let row = prs.tray(1).unwrap();
    assert!(row.read && !row.stale, "{row:?}");
    let left = prs.tray(2).unwrap();
    assert_eq!(
        (left.stale, left.note),
        (true, None),
        "not rewritten, so no word of it"
    );
    assert!(!prs.store().get(2, &loosened).unwrap().stale);
    assert_eq!(prs.calls(), calls);
    // At a start too, for a PR the start leaves for opening: these three moved last.
    let again = prs.rebase(1);
    for number in 3..=5 {
        prs.push(number);
    }
    prs.restart();
    prs.look();
    assert_eq!(prs.open(1, None)["brief"]["head"], again);
    assert_eq!(prs.calls(), calls);
}

#[test]
fn an_on_starts_nothing_elsewhere_and_leaves_the_prs_already_open_until_their_next_push() {
    // On for another project alone.
    let mut prs = OpenPrs::new(Some(
        r#"{ "prBriefs": { "projects": { "/somewhere/else": true } } }"#,
    ));
    for number in 1..=4 {
        prs.push(number);
    }
    prs.push(5);
    prs.drafts.insert(5);
    // The start looks at three and leaves PR 1 for opening.
    prs.look();
    assert_eq!(prs.calls(), 0);
    // PR 2 has a story, of an older head.
    prs.open(2, Some(true));
    prs.push(2);
    prs.look();
    let calls = prs.calls();
    assert_eq!(prs.consent(), "ask");
    prs.answer(false);
    assert_eq!(prs.consent(), "off");
    prs.answer(true);
    assert_eq!(prs.consent(), "on");
    prs.look();
    prs.look();
    // Ready for review is no push.
    prs.drafts.clear();
    prs.look();
    prs.look();
    assert_eq!(prs.calls(), calls, "{:?}", prs.written());
    assert!(!prs.store().latest(2).unwrap().stale);
    // Each is written once it is pushed to: a first brief at once, an older one when the head is seen twice.
    for number in [1, 2, 3, 5] {
        prs.push(number);
    }
    prs.look();
    prs.look();
    let mut written = prs.written();
    written.sort();
    assert_eq!(written, [1, 2, 2, 3, 5]);
    // Opening writes it, as ever.
    assert_eq!(prs.open(4, None)["writing"], true);
    assert!(prs.written().contains(&4));
}

#[test]
fn an_on_given_before_the_first_list_leaves_what_that_list_finds() {
    let mut prs = OpenPrs::new(None);
    for number in 1..=4 {
        prs.push(number);
    }
    prs.answer(true);
    prs.look();
    prs.look();
    assert_eq!(prs.calls(), 0);
    // A push to one, PR 1 the start would have left for opening, and a PR opened since.
    prs.push(1);
    prs.push(6);
    prs.look();
    let mut written = prs.written();
    written.sort();
    assert_eq!(written, [1, 6]);
    // The same answer again leaves nothing: a project that is on goes on.
    prs.push(7);
    prs.list();
    prs.answer(true);
    prs.look();
    assert!(prs.written().contains(&7), "{:?}", prs.written());
    // Off is read at the next start.
    prs.answer(false);
    prs.push(8);
    prs.look();
    assert!(!prs.written().contains(&8));
}

/// A fork's PR is on GitHub alone until something reads it: each command that reads an open PR's head has it fetched, and leaves the
/// repository's branches and refs as they were.
#[test]
fn a_forks_pr_opens_wherever_its_head_is_read() {
    use serde_json::json;
    let mut map: serde_json::Value = serde_json::from_str(LAW_MAP).unwrap();
    map["parts"][0]["purpose"] = "Folds in order.".into();
    let map = map.to_string();
    let mut prs = OpenPrs::new(None);
    let refs = |prs: &OpenPrs| {
        let git = Path::new(&prs.repo.path).join(".git");
        (
            prs.repo.git(&["for-each-ref"]),
            git.join("FETCH_HEAD").exists(),
        )
    };
    // A clone set up to keep every PR's head as a ref of its own keeps none that is only read here.
    prs.origin();
    let pulls = "+refs/pull/*:refs/remotes/pull/*";
    prs.repo
        .git(&["config", "--add", "remote.origin.fetch", pulls]);
    let before = refs(&prs);
    let cases = [
        ("pr_panel", "/files/1/path", json!("system-map.json")),
        ("pr_map_diff", "/parts/alpha", json!("edited")),
        ("pr_ratify", "/0/id", json!("alpha")),
        ("pr_map_review", "/state", json!("idle")),
        ("pr_diff", "/files/1/path", json!("system-map.json")),
    ];
    for (number, (command, at, want)) in (1..).zip(cases) {
        let file = format!("alpha/{number}.rs");
        let head = prs.fork(number, &[(&file, "1\n"), ("system-map.json", &map)]);
        prs.list();
        assert!(!prs.holds(&head), "{command}");
        let args = json!({ "project": prs.repo.path, "number": number, "head": head, "title": "" });
        let reply = crate::api::call(&prs.app, &NoPage, command, args);
        let reply = reply.unwrap_or_else(|e| panic!("{command}: {e:?}"));
        assert_eq!(reply.pointer(at), Some(&want), "{command}: {reply}");
        assert_eq!(refs(&prs), before, "{command}");
    }
    assert_eq!(prs.calls(), 0);
}

/// The clone's `origin/main` can be older than the `main` a fork's PR starts from: what others merged since is not the PR's.
#[test]
fn a_forks_pr_ahead_of_the_clones_main_shows_its_own_files_alone() {
    use studio_test_support::git;
    type Setup<'a> = &'a dyn Fn(&OpenPrs, &Path);
    let as_cloned: Setup = &|_, _| {};
    let cases: [(&str, bool, Setup, bool); 4] = [
        ("it starts from the newer main", false, as_cloned, true),
        ("it merged the newer main", true, as_cloned, true),
        (
            "the clone fetches one other branch",
            false,
            &|prs, _| {
                let one = "+refs/heads/other:refs/remotes/origin/other";
                prs.repo.git(&["config", "remote.origin.fetch", one]);
            },
            true,
        ),
        (
            "`origin` renamed its main",
            false,
            &|_, origin| drop(git(origin, &["branch", "-m", "main", "trunk"])),
            false,
        ),
    ];
    for (case, merges, setup, own_alone) in cases {
        let mut prs = OpenPrs::new(Some(ON));
        let origin = prs.origin();
        prs.repo.git(&["fetch", "-q", "origin"]);
        prs.repo.git(&["remote", "set-head", "origin", "main"]);
        std::fs::remove_file(Path::new(&prs.repo.path).join(".git").join("FETCH_HEAD")).unwrap();
        if merges {
            prs.fork(1, &[("docs/mine.md", "1\n")]);
        }
        git(&origin, &["checkout", "-q", "main"]);
        put(&origin, "alpha/theirs.rs", "2\n");
        git(&origin, &["add", "-A"]);
        git(&origin, &["commit", "-q", "-m", "theirs"]);
        let main = git(&origin, &["rev-parse", "main"]);
        if merges {
            git(&origin, &["checkout", "-q", "--detach", &prs.heads[&1]]);
            git(&origin, &["merge", "-q", "--no-edit", "main"]);
            let merged = git(&origin, &["rev-parse", "HEAD"]);
            prs.heads.insert(1, merged);
        }
        prs.fork(1, &[("docs/mine.md", "3\n")]);
        setup(&prs, &origin);
        let refs = || {
            let refs = prs.repo.git(&["for-each-ref", "--format=%(refname)"]);
            let git = Path::new(&prs.repo.path).join(".git");
            (refs, git.join("FETCH_HEAD").exists())
        };
        let (before, local) = (refs(), prs.repo.git(&["rev-parse", "main"]));
        prs.list();
        prs.open(1, Some(true));
        let panel = pr_panel(&prs.app, prs.repo.path.clone(), 1, None).unwrap();
        let files: Vec<&str> = panel.files.iter().map(|f| f.path.as_str()).collect();
        assert!(files.contains(&"docs/mine.md"), "{case}: {files:?}");
        assert_eq!(files.len() == 1, own_alone, "{case}: {files:?}");
        assert_eq!(prs.calls() == 0, own_alone, "{case}: a brief of theirs");
        let tracked = prs.repo.git(&["rev-parse", "origin/main"]);
        assert_eq!(tracked == main, own_alone, "{case}");
        assert_eq!(refs(), before, "{case}");
        assert_eq!(prs.repo.git(&["rev-parse", "main"]), local, "{case}");
    }
}

/// An open PR the clone cannot compare with the default branch says why, and leaves the clone as deep as it is.
#[test]
fn an_open_pr_with_no_commit_in_common_with_the_default_branch_says_why() {
    for (shallow, want) in [
        (true, "This clone is shallow"),
        (false, "no commit in common"),
    ] {
        let mut prs = OpenPrs::new(None);
        let origin = prs.origin();
        let edge = prs.repo.git(&["rev-parse", "main"]);
        if shallow {
            let from = prs.repo.git(&["rev-parse", "main~1"]);
            prs.heads.insert(1, from);
            let file = Path::new(&prs.repo.path).join(".git").join("shallow");
            std::fs::write(file, format!("{edge}\n")).unwrap();
        } else {
            studio_test_support::git(&origin, &["checkout", "-q", "--orphan", "alone"]);
            studio_test_support::git(&origin, &["commit", "-q", "-m", "alone"]);
            let alone = studio_test_support::git(&origin, &["rev-parse", "HEAD"]);
            prs.heads.insert(1, alone);
        }
        prs.fork(1, &[("alpha/1.rs", "1\n")]);
        prs.list();
        let why = pr_panel(&prs.app, prs.repo.path.clone(), 1, None).unwrap_err();
        assert!(why.contains(want), "{why}");
        let still = prs.repo.git(&["rev-parse", "--is-shallow-repository"]);
        assert_eq!(still, shallow.to_string());
        assert_eq!(
            prs.repo.git(&["rev-list", "--count", "main"]) == "1",
            shallow
        );
    }
}

/// The story of a fork's PR, and a read of it carried over a push, need no one to have opened its panel first.
#[test]
fn a_forks_pr_is_written_and_its_read_carried_over() {
    let mut prs = OpenPrs::new(None);
    let head = prs.fork(1, &[("alpha/1.rs", "1\n")]);
    prs.list();
    prs.open(1, Some(true));
    assert_eq!(prs.written(), [1]);
    prs.read(1, &head);
    let calls = prs.calls();
    // It touches nothing on the map.
    let pushed = prs.fork(1, &[("docs/1.md", "1\n")]);
    prs.look();
    assert_eq!(prs.open(1, None)["brief"]["head"], pushed);
    assert_eq!(prs.calls(), calls);
    prs.answer(true);
    let second = prs.fork(2, &[("alpha/2.rs", "2\n")]);
    prs.look();
    assert!(prs.store().get(2, &second).is_some(), "written ahead");
}

/// A head that cannot be fetched says why, and is asked for again at the next read.
#[test]
fn a_forks_pr_whose_head_cannot_be_fetched_says_why() {
    let mut prs = OpenPrs::new(None);
    let head = prs.fork(7, &[("alpha/7.rs", "7\n")]);
    prs.list();
    let origin = prs.origin.as_ref().unwrap().path().to_path_buf();
    let url = prs.repo.git(&["remote", "get-url", "origin"]);
    let panel = |prs: &OpenPrs| pr_panel(&prs.app, prs.repo.path.clone(), 7, None);
    let gone = format!("{url}-gone");
    let moved = studio_test_support::git(&origin, &["rev-parse", "main"]);
    let point = |to: &str| {
        studio_test_support::git(&origin, &["update-ref", "refs/pull/7/head", to]);
    };
    type Setup<'a> = &'a dyn Fn(&OpenPrs);
    let cases: [(&str, Setup, &str); 4] = [
        (
            "no origin",
            &|prs| drop(prs.repo.git(&["remote", "remove", "origin"])),
            "has no remote `origin`",
        ),
        (
            "out of reach",
            &|prs| drop(prs.repo.git(&["remote", "add", "origin", &gone])),
            "`git fetch origin refs/pull/7/head` failed: ",
        ),
        (
            "no such PR",
            &|prs| {
                prs.repo.git(&["remote", "set-url", "origin", &url]);
                studio_test_support::git(&origin, &["update-ref", "-d", "refs/pull/7/head"]);
            },
            "`origin` has no refs/pull/7/head",
        ),
        (
            "pushed to since",
            &|_| point(&moved),
            &format!("does not have its commit {}", &head[..7]),
        ),
    ];
    for (case, setup, want) in cases {
        setup(&prs);
        let why = panel(&prs).unwrap_err();
        assert!(
            why.starts_with("The commits of PR #7 are not in this clone") && why.contains(want),
            "{case}: {why}"
        );
    }
    point(&head);
    assert_eq!(panel(&prs).unwrap().head, head);
}

/// Code's short brief of a PR while it was open is no story of it once merged: the picker, the panel and the write agree (spec #1485, "A
/// merged PR to try").
#[test]
fn a_merged_pr_with_a_short_brief_alone_is_offered_and_can_be_told() {
    use serde_json::json;
    let work = "work\n".repeat(40);
    let edited = LAW_MAP.replace("\"purpose\": \"p\"", "\"purpose\": \"q\"");
    type Open<'a> = &'a dyn Fn(&mut OpenPrs) -> String;
    let cases: [(&str, Open, bool); 3] = [
        (
            "it loosens a law",
            &|prs| {
                let head = prs.loosen(1);
                prs.look();
                prs.push_files(1, &[("alpha/1.rs", &work)]);
                prs.look();
                prs.look();
                head
            },
            true,
        ),
        (
            "its first head changed the map alone",
            &|prs| {
                let head = prs.push_files(1, &[("system-map.json", &edited)]);
                prs.look();
                prs.push_files(1, &[("alpha/1.rs", &work)]);
                prs.look();
                head
            },
            true,
        ),
        // There is nothing more to tell of it: its short brief stands, with no button.
        (
            "it changed the map alone",
            &|prs| {
                let head = prs.push_files(1, &[("system-map.json", &edited)]);
                prs.look();
                head
            },
            false,
        ),
    ];
    for (case, open, told) in cases {
        let mut prs = OpenPrs::new(None);
        prs.app.briefs.gh.set("no-gh".into()).unwrap();
        let head = open(&mut prs);
        assert!(prs.store().get(1, &head).unwrap().short, "{case}");
        let landed = prs.merge(1);
        let ask = |command: &str| {
            let args = json!({ "project": prs.repo.path, "number": 1, "landed": landed });
            let reply = crate::api::call(&prs.app, &NoPage, command, args);
            reply.unwrap_or_else(|e| panic!("{case}: {command}: {e:?}"))
        };
        let state = || ask("pr_panel")["past"]["state"].clone();
        // The short brief can still be read.
        assert_eq!(ask("pr_brief_stored")["brief"]["short"], true, "{case}");
        if !told {
            assert!(ask("pr_to_try").is_null(), "{case}");
            assert_eq!(state(), "stored", "{case}");
            continue;
        }
        assert_eq!(ask("pr_to_try")["landed"], landed, "{case}");
        assert_eq!(state(), "ready", "{case}");
        assert_eq!(ask("write_past_story")["kind"], "started", "{case}");
        prs.until(|| state() == "stored");
        assert_eq!(ask("pr_brief_stored")["brief"]["head"], landed, "{case}");
        assert!(ask("pr_to_try").is_null(), "{case}");
    }
}

/// Every press names the writer its words named, and sends nothing when another one writes by then; a page from before there was a choice
/// names none and meant Claude Code.
#[test]
fn a_press_that_named_another_writer_sends_nothing() {
    use serde_json::json;
    let mut prs = OpenPrs::new(None);
    prs.app.briefs.gh.set("no-gh".into()).unwrap();
    prs.push_files(1, &[("alpha/1.rs", &"work\n".repeat(40))]);
    prs.list();
    let call = |prs: &OpenPrs, command: &str, writer: Option<&str>, more: serde_json::Value| {
        let mut args = json!({ "project": prs.repo.path, "number": 1, "writer": writer });
        let more = more.as_object().unwrap().clone();
        args.as_object_mut().unwrap().extend(more);
        crate::api::call(&prs.app, &NoPage, command, args)
    };
    let refused = |prs: &OpenPrs, command: &str, more: serde_json::Value| {
        let told = format!("{:?}", call(prs, command, Some("codex"), more).unwrap_err());
        let why = "another press: Claude Code writes explanations now, not Codex.";
        assert!(told.contains(why), "{command}: {told}");
        assert_eq!(prs.calls(), 0, "{command}");
    };
    refused(&prs, "pr_brief", json!({ "full": true, "press": true }));
    refused(&prs, "pre_flight_predict", json!({ "text": "words" }));
    refused(&prs, "guard_draft", json!({}));
    let landed = prs.merge(1);
    refused(&prs, "write_past_story", json!({ "landed": landed }));
    let written = call(&prs, "write_past_story", None, json!({ "landed": landed }));
    assert_eq!(written.unwrap()["kind"], "started");
}

/// A press on "Explain it again" whose new head changes nothing tracked writes nothing: the tray's info says so, and keeps the older
/// brief's chapters.
#[test]
fn a_press_at_a_head_with_nothing_to_explain_says_so_and_keeps_the_older_brief() {
    for settings in [None, Some(ON)] {
        let mut prs = OpenPrs::new(settings);
        let law = "// @law: alpha-check\n";
        let work = format!("{law}{}", "work\n".repeat(40));
        let told = prs.push_files(1, &[("alpha/law.rs", &work)]);
        prs.list();
        prs.open(1, Some(true));
        let calls = prs.calls();
        assert_eq!(prs.written(), [1], "{settings:?}");
        prs.push_files(1, &[("alpha/law.rs", law), ("other.txt", "x\n")]);
        prs.look();
        let info = prs.tray(1).unwrap();
        assert!(info.stale && !info.quiet, "{settings:?}: {info:?}");
        prs.open(1, Some(true));
        assert_eq!(prs.calls(), calls, "{settings:?}");
        let info = prs.tray(1).unwrap();
        assert!(info.quiet && !info.failed, "{settings:?}: {info:?}");
        assert!(
            info.stale && !info.chapters.is_empty(),
            "{settings:?}: {info:?}"
        );
        assert_eq!(prs.store().latest(1).unwrap().head, told, "{settings:?}");
    }
}

/// "Nothing to explain" holds at the tiers and the map it was judged by, and until a brief is stored.
#[test]
fn a_pr_with_nothing_to_explain_is_judged_again_when_the_tiers_or_the_map_change() {
    type Put<'a> = &'a dyn Fn(&OpenPrs, &str);
    // The tier of `alpha` as each case sets it.
    let by_tier: Put = &|prs, tier| {
        let file = crate::map::state_file().unwrap();
        crate::map::update_user(&file, &prs.repo.path, |user| {
            user.tiers.insert("alpha".into(), tier.into());
        })
        .unwrap();
    };
    let by_map: Put = &|prs, tier| {
        let map = LAW_MAP.replace("core", tier);
        put(prs.repo.dir.path(), "system-map.json", &map);
    };
    for (case, set) in [("tier", by_tier), ("uncommitted map", by_map)] {
        for settings in [None, Some(ON)] {
            let case = format!("{case}, {settings:?}");
            let mut prs = OpenPrs::new(settings);
            if case.starts_with("uncommitted") {
                prs.repo.git(&["rm", "-q", "system-map.json"]);
                prs.repo.git(&["commit", "-q", "-m", "no map"]);
            }
            let head = prs.push(1);
            set(&prs, "black-box");
            prs.list();
            let quiet = || prs.tray(1).is_some_and(|info| info.quiet);
            prs.open(1, Some(true));
            assert!(quiet(), "{case}: {:?}", prs.tray(1));
            prs.look();
            assert!(quiet(), "{case}: the same tiers and map");
            assert_eq!(prs.calls(), 0, "{case}");
            set(&prs, "core");
            assert_eq!(prs.tray(1), None, "{case}: it can be explained");
            if settings == Some(ON) {
                prs.look();
            } else {
                prs.open(1, Some(true));
            }
            assert!(prs.store().get(1, &head).is_some(), "{case}");
            // The brief is there to read, whatever the tier is now.
            set(&prs, "black-box");
            assert!(!quiet(), "{case}: {:?}", prs.tray(1));
        }
    }
}

/// `settings` with PROJECT as `path`, escaped as a JSON text: a Windows path has backslashes.
fn for_project(settings: &str, path: &str) -> String {
    settings.replace("PROJECT", &path.replace('\\', r"\\"))
}

const ON: &str = r#"{ "prBriefs": { "projects": { "PROJECT": true } } }"#;

type First = Mutex<Option<Box<dyn FnOnce() + Send>>>;

/// Writes as `writer` does, after `first`, done once, at the first call.
struct Meanwhile {
    writer: std::sync::Arc<StoryWriter>,
    first: First,
}

impl BriefWriter for Meanwhile {
    fn write(&self, model: &str, prompt: &str) -> Result<BriefReply, CallError> {
        let first = self.first.lock().unwrap().take();
        if let Some(first) = first {
            first();
        }
        self.writer.write(model, prompt)
    }
}

/// An open in a project that is "on" writes the "Since you read" story, then the full brief. Turned off between the two, the second model
/// call is not made, unless a person pressed.
#[test]
fn an_answer_turned_off_during_a_since_story_stops_the_full_brief_an_open_would_write_next() {
    let off = ON.replace("true", "false");
    // Another writer: the yes is still Claude Code's, which no longer writes.
    let codex = ON.replace("{ \"projects", "{ \"writer\": \"codex\", \"projects");
    for (then, press, full) in [
        (ON, false, true),
        (&off, false, false),
        (&off, true, true),
        (&codex, false, false),
        (&codex, true, true),
    ] {
        let case = format!("then {then}, pressed {press}");
        let mut prs = OpenPrs::new(Some(ON));
        let read = prs.push(1);
        prs.look();
        prs.read(1, &read);
        let [file, _] = crate::settings::paths().unwrap();
        let answer = for_project(then, &prs.repo.path);
        let mut app = story_app();
        app.briefs = PrBriefs::new(Some(std::sync::Arc::new(Meanwhile {
            writer: prs.writer.clone(),
            first: Mutex::new(Some(Box::new(move || {
                std::fs::write(file, answer).unwrap();
            }))),
        })));
        prs.app = std::sync::Arc::new(app);
        let head = prs.push(1);
        prs.list();
        let args = serde_json::json!({ "project": prs.repo.path, "number": 1, "press": press });
        let reply = crate::api::call(&prs.app, &NoPage, "pr_brief", args).unwrap();
        assert_eq!(reply["writing"], true, "{case}");
        prs.until(|| prs.store().since(1, &head).is_some());
        let told = prs.calls();
        if full {
            prs.until(|| prs.store().get(1, &head).is_some());
        } else {
            // Time for a write that should not start to take its claim.
            std::thread::sleep(std::time::Duration::from_millis(300));
            prs.settle(1);
            assert_eq!(prs.calls(), told, "{case}");
        }
        assert_eq!(prs.store().get(1, &head).is_some(), full, "{case}");
    }
}

/// What a yes lets start by itself is what the program it names would write (#1781).
#[test]
fn a_new_pr_is_written_ahead_and_at_an_open_only_by_a_writer_the_projects_yes_names() {
    for (writer, yes, writes) in [
        ("claude", "true", true),
        ("codex", "true", false),
        ("codex", r#"["codex"]"#, true),
        ("claude", r#"["codex"]"#, false),
        ("claude", "[]", false),
    ] {
        let case = format!("{writer}, {yes}");
        // The writer is changed by hand, so no answer was taken back.
        let settings = ON.replace("true", yes).replace(
            "{ \"projects",
            &format!("{{ \"writer\": \"{writer}\", \"projects"),
        );
        let mut prs = OpenPrs::new(Some(&settings));
        prs.push(1);
        prs.look();
        prs.look();
        assert_eq!(prs.written().len(), usize::from(writes), "{case}");
        prs.push(2);
        prs.list();
        assert_eq!(prs.open(2, None).is_null(), !writes, "{case}");
        assert_eq!(prs.calls() > 0, writes, "{case}");
        assert_eq!(prs.consent(), if writes { "on" } else { "again" }, "{case}");
    }
}

/// A write that no person pressed for and that has sent nothing yet is dropped when another writer is picked; nothing starts by itself
/// under either until the project says yes again, and what a person pressed for ends on the writer it named.
#[test]
fn an_automatic_write_that_waits_when_another_writer_is_picked_never_starts() {
    use WriterKind::{Claude, Codex};
    // (what starts it, whether it is the "Since you read" story of a push after a full read, a press that meets it before Codex is
    // picked, and one after, each naming who writes then)
    for (start, since, before, after) in [
        ("lookup", false, false, false),
        ("open", false, false, false),
        ("press", false, false, false),
        ("lookup", false, true, false),
        ("open", false, true, false),
        ("lookup", false, false, true),
        ("open", false, false, true),
        ("lookup", true, false, false),
        ("open", true, false, false),
    ] {
        let (press, pressed) = (start == "press", start == "press" || before || after);
        let case = format!("{start}, since {since}, pressed before {before}, after {after}");
        let start = case.as_str();
        let mut prs = OpenPrs::new(Some(ON));
        let mut head = prs.push(1);
        if since {
            prs.look();
            prs.read(1, &head);
            head = prs.push(1);
            // The first lookup of the push only marks the brief stale.
            prs.look();
        }
        prs.list();
        let (asked, told) = (prs.asked(1), prs.calls());
        // The write is held where it asks `gh`, before the writer.
        prs.hold_gh(true);
        let looking = if start.starts_with("lookup") {
            let (seq, ready) = prs.app.prs.ready_seq(&prs.repo.path);
            lookup_later(&prs.app, &prs.repo.path, ready, seq)
        } else {
            let args = serde_json::json!({ "number": 1, "full": !since, "press": press });
            let reply = prs.save("pr_brief", args).unwrap();
            assert_eq!(reply["writing"], true, "{start}");
            vec![]
        };
        prs.until(|| prs.asked(1) > asked);
        if before {
            assert_eq!(prs.press(1, Claude)["writing"], true, "{start}");
        }
        prs.pick(Codex);
        if after {
            assert_eq!(prs.press(1, Codex)["writing"], true, "{start}");
        }
        prs.hold_gh(false);
        for thread in looking {
            thread.join().unwrap();
        }
        let written = || prs.store().get(1, &head).is_some();
        if pressed {
            prs.until(written);
        }
        prs.settle(1);
        let calls = prs.calls();
        assert_eq!(calls > told, pressed, "{start}");
        // The brief's own record says which writer the press ended on.
        let named = if after { Codex } else { Claude };
        let by = prs.store().get(1, &head).map(|brief| brief.model);
        let want = pressed.then(|| named.brief_models()[0].model.to_string());
        assert_eq!(by, want, "{start}");
        assert!(prs.store().since(1, &head).is_none(), "{start}");
        assert!(prs.tray(1).is_none_or(|info| !info.failed), "{start}");
        // Under Codex, and back under Claude Code, a new PR waits, and the project is asked.
        for (number, writer) in [(2, Codex), (3, Claude)] {
            prs.pick(writer);
            prs.push(number);
            prs.look();
            prs.look();
            assert!(prs.open(number, None).is_null(), "{start}, {writer:?}");
            assert_eq!(prs.consent(), "again", "{start}, {writer:?}");
        }
        assert_eq!(prs.calls(), calls, "{start}");
        // Its yes starts it again, from the next PR on.
        prs.answer(true);
        assert_eq!(prs.consent(), "on", "{start}");
        prs.push(4);
        prs.look();
        assert!(prs.written().contains(&4), "{start}: {:?}", prs.written());
        assert!(!prs.written().contains(&3), "{start}: {:?}", prs.written());
    }
}

/// Two tabs: one shows the question as Claude Code's, and Codex was picked in the other. A page from before a yes named anyone meant
/// Claude Code.
#[test]
fn a_yes_drawn_for_one_writer_and_pressed_after_another_was_picked_saves_nothing() {
    use serde_json::json;
    let prs = OpenPrs::new(None);
    let yes = |named: serde_json::Value| {
        prs.save("set_pr_briefs_auto", json!({ "on": true, "named": named }))
    };
    prs.answer(true);
    assert_eq!(prs.consent(), "on");
    prs.pick(WriterKind::Codex);
    let before = prs.settings_text();
    for named in [json!(["claude"]), json!(null)] {
        let why = yes(named.clone()).unwrap_err();
        let want = "it named Claude Code, and now Codex";
        assert!(why.contains(want), "{named}: {why}");
        assert_eq!(prs.settings_text(), before, "{named}");
        assert_eq!(prs.consent(), "again", "{named}");
    }
}

/// An "on" saved while a lookup runs is not the answer that lookup began under: the short brief it stores starts no Map text review, which
/// would first ask `gh` whose PR it is.
#[test]
fn an_on_saved_during_a_lookup_starts_no_review_after_its_brief() {
    let edited = LAW_MAP.replace("\"purpose\": \"p\"", "\"purpose\": \"q\"");
    for (settings, during) in [(Some(ON), false), (None, true)] {
        let mut prs = OpenPrs::new(settings);
        let head = prs.push_files(1, &[("system-map.json", &edited)]);
        prs.list();
        prs.hold_gh(true);
        let (seq, ready) = prs.app.prs.ready_seq(&prs.repo.path);
        let looking = lookup_later(&prs.app, &prs.repo.path, ready, seq);
        prs.until(|| prs.asked(1) > 0);
        if during {
            prs.answer(true);
        }
        prs.hold_gh(false);
        for thread in looking {
            thread.join().unwrap();
        }
        assert!(prs.store().get(1, &head).unwrap().short, "{settings:?}");
        // The write asks for the PR and for its author.
        assert_eq!(prs.asked(1), if during { 2 } else { 3 }, "{settings:?}");
    }
}

/// A short brief that only stands in for a PR's story counts as none at a start of a project that is "on": the start tells the three PRs
/// that moved last, at its first lookup, and leaves the other for opening.
#[test]
fn a_start_with_an_on_tells_the_newest_prs_whose_short_brief_stands_in() {
    let mut prs = OpenPrs::new(None);
    for number in 1..=4 {
        prs.loosen(number);
        prs.push(number);
        prs.look();
    }
    let short = |prs: &OpenPrs| {
        (1..=4)
            .filter(|number| prs.store().latest(*number).is_some_and(|brief| brief.short))
            .collect::<Vec<u64>>()
    };
    assert_eq!(short(&prs), [1, 2, 3, 4]);
    prs.settings(Some(ON));
    prs.restart();
    prs.look();
    assert_eq!(short(&prs), [1]);
    assert_eq!(prs.written().len(), 3);
}

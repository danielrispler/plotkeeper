//! How many gits the Map view's slower reads start (spec danielrispler/plotkeeper#1683, "Batching"; ticket #1686), counted in git's own
//! trace: many map versions, commits and tagged files are read by one git, and the answers hold across the batches' edges.

mod isolated_home;
use serde_json::{Value, json};
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use studio_server::{App, api, history, map_drift};
use studio_test_support::{git, repo};
use studio_understanding::{
    CardStore, Effects, FakeWriter, RiskNotes,
    pr_brief::{PrMeta, gather},
};
use studio_workbench::run;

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

/// Where git writes a line for each git that starts.
struct Trace(PathBuf);

impl Trace {
    /// What `read` gives, and the gits it started, each by its command.
    fn of<T>(&self, read: impl FnOnce() -> T) -> (T, Vec<String>) {
        fs::write(&self.0, "").unwrap();
        let answer = read();
        let gits = fs::read_to_string(&self.0)
            .unwrap()
            .lines()
            .filter_map(|line| line.split_once("trace: built-in: git "))
            .map(|(_, command)| command.to_string())
            .collect();
        (answer, gits)
    }
}

fn batches(gits: &[String]) -> usize {
    gits.iter()
        .filter(|git| git.starts_with("cat-file --batch"))
        .count()
}

/// The map as version `n` of `versions` has it: its tier alone tells one from the next, part `b` has its last text from version
/// `rewritten` on, and `late` comes with the newest.
fn map(n: usize, versions: usize, rewritten: usize) -> String {
    let part = |id: &str, purpose: &str| {
        let tier = ["core", "interface"][n % 2];
        json!({ "id": id, "name": id, "caption": "c", "purpose": purpose, "holds": [], "tier": tier, "paths": [format!("{id}/")] })
    };
    let mut parts = vec![
        part("a", "p"),
        part("b", if n < rewritten { "old" } else { "new" }),
    ];
    if n == versions {
        parts.push(part("late", "p"));
    }
    json!({ "version": 2, "parts": parts, "actors": [], "links": [], "ignored": [], "laws": [{ "id": "kept", "on": "a", "backing": "check", "text": "t" }] })
        .to_string()
}

/// A repository with a commit for each of `versions` map versions, the last at `now` and each a minute after the one before,
/// that also adds `a/<n>.rs` and `b/<n>.rs`. One git writes them all.
fn grown(versions: usize, rewritten: usize, now: u64) -> (tempfile::TempDir, String) {
    let (dir, main) = repo();
    let mut stream = String::new();
    let file = |stream: &mut String, path: &str, text: &str| {
        writeln!(
            stream,
            "M 100644 inline {path}\ndata {}\n{text}",
            text.len()
        )
        .unwrap();
    };
    for n in 1..=versions {
        let at = now - 60 * (versions - n) as u64;
        writeln!(
            stream,
            "commit refs/heads/main\ncommitter Studio <studio@example.com> {at} +0000\ndata 4\nGrow"
        )
        .unwrap();
        if n == 1 {
            stream.push_str("from refs/heads/main^0\n");
        }
        file(&mut stream, "system-map.json", &map(n, versions, rewritten));
        file(&mut stream, &format!("a/{n}.rs"), "fn a() {}\n");
        file(&mut stream, &format!("b/{n}.rs"), "fn b() {}\n");
    }
    run::run_until_with_input(
        run::git(dir.path()).args(["fast-import", "--quiet"]),
        stream.as_bytes(),
        Duration::from_secs(60),
    )
    .unwrap();
    (dir, main)
}

fn app(dir: &Path) -> Arc<App> {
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

/// The parts drifted on the newest map, each with how many files changed since its text was written.
fn drifted(main: &str, shown: &str) -> Vec<(String, usize)> {
    map_drift::drifted(
        Path::new(main),
        main,
        shown,
        &mut map_drift::Cache::default(),
    )
    .into_iter()
    .map(|part| (part.id, part.files.len()))
    .collect()
}

fn week(app: &Arc<App>, main: &str, shown: &str) -> Value {
    let args = json!({ "project": main, "map": shown });
    match api::call(app, &NoPage, "map_week", args) {
        Ok(week) => week,
        Err(why) => panic!("map_week failed: {why:?}"),
    }
}

/// One test, since the trace is set for the whole process.
#[test]
fn more_map_versions_commits_and_tagged_files_start_no_more_gits_than_their_batches() {
    isolated_home::set();
    let data = tempfile::tempdir().unwrap();
    let trace = Trace(data.path().join("trace"));
    // SAFETY: nextest runs each test in a process of its own, no thread has started yet, and this binary holds this one test.
    unsafe { std::env::set_var("GIT_TRACE", &trace.0) };
    let now = studio_workbench::clock::now_ms() / 1000;
    // (versions, the one that wrote b's text last): over 200, both sides of a batch's edge.
    let (few, many) = ((20, 5), (200, 136));

    let app = app(data.path());
    let read = |(versions, rewritten): (usize, usize)| {
        let (_dir, main) = grown(versions, rewritten, now);
        let shown = map(versions, versions, rewritten);
        let wanted = ["a", "late", "nobody"].map(String::from);
        let (born, births) =
            trace.of(|| history::part_births(Path::new(&main), "main", &wanted).unwrap());
        let first = now - 60 * (versions - 1) as u64;
        assert_eq!(
            born,
            [("a".to_string(), first), ("late".to_string(), now)].into()
        );
        let (parts, drift) = trace.of(|| drifted(&main, &shown));
        assert_eq!(
            parts,
            [
                ("a".to_string(), versions - 1),
                ("b".to_string(), versions - rewritten)
            ]
        );
        let (week, weeks) = trace.of(|| week(&app, &main, &shown));
        for part in ["a", "b"] {
            assert_eq!(week["parts"][part]["lines"], json!(versions));
        }
        [births, drift, weeks].map(|gits| gits.len())
    };
    let (few, many) = (read(few), read(many));
    // 200 versions are four batches of 64, 20 are one.
    let most = [few[0] + 3, few[1] + 3, few[2]];
    assert!(
        many.iter().zip(most).all(|(gits, most)| *gits <= most),
        "[births, drift, week] started {many:?} gits over 200, at most {most:?} after {few:?} over 20"
    );

    // All that is asked for is in the first versions each walk reads: the oldest for births, the newest for drift.
    let (_dir, main) = grown(200, 200, now);
    let wanted = ["a", "b"].map(String::from);
    let (_, births) = trace.of(|| history::part_births(Path::new(&main), "main", &wanted));
    let text = map(200, 200, 200).replace(r#""purpose":"p""#, r#""purpose":"rewritten""#);
    fs::write(Path::new(&main).join("system-map.json"), &text).unwrap();
    git(Path::new(&main), &["add", "system-map.json"]);
    git(
        Path::new(&main),
        &["commit", "-qm", "Rewrite", "--", "system-map.json"],
    );
    let (_, drift) = trace.of(|| drifted(&main, &text));
    assert_eq!(
        [batches(&births), batches(&drift)],
        [1, 1],
        "batches read by a walk that stops early: {births:?} {drift:?}"
    );

    let tagged = |files: usize| {
        let (dir, _) = repo();
        fs::write(dir.path().join("system-map.json"), map(1, 1, 1)).unwrap();
        for n in 0..files {
            let text = format!("\n// @law: kept\nfn test_{n}() {{}}\n");
            fs::write(dir.path().join(format!("{n:02}.rs")), text).unwrap();
        }
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-qm", "Tagged"]);
        let (found, gits) =
            trace.of(|| gather(dir.path(), "HEAD^", "HEAD", PrMeta::default(), None).unwrap());
        let tests: Vec<_> = found.tagged.into_iter().map(|tag| tag.test).collect();
        // The whole line: the brief takes the name out of it after the secret check.
        let expected: Vec<_> = (0..files).map(|n| format!("fn test_{n}() {{}}")).collect();
        assert_eq!(tests, expected);
        gits
    };
    let (one, thirty) = (tagged(1), tagged(30));
    assert_eq!(batches(&thirty), 1, "{thirty:?}");
    assert_eq!(thirty.len(), one.len(), "{thirty:?}");
}

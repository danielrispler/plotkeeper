use super::*;
use crate::fog::{Strength, effective, refresh};
use crate::map::{UserState, read_user};
use studio_test_support::{git as run, repo};
use studio_understanding::pr_brief::BriefWriter;

const MAP: &str = r#"{"version":1,
  "parts":[
    {"id":"a","name":"A","caption":"c","description":"d","tier":"core","paths":["a/"]},
    {"id":"b","name":"B","caption":"c","description":"d","tier":"core","paths":["b/"]}],
  "actors":[],"links":[{"id":"a-b","from":"a","to":"b"}],"ignored":[],"laws":[]}"#;

struct Rig {
    dir: tempfile::TempDir,
    main: String,
    state: tempfile::TempDir,
}

impl Rig {
    fn new() -> Rig {
        Rig::with(MAP, &[("a/x", "1"), ("b/x", "1")])
    }
    fn with(map: &str, files: &[(&str, &str)]) -> Rig {
        let (dir, main) = repo();
        let rig = Rig {
            dir,
            main,
            state: tempfile::tempdir().unwrap(),
        };
        let mut all = vec![("system-map.json", map)];
        all.extend_from_slice(files);
        rig.commit("Start the map", &all);
        refresh(Path::new(&rig.main), &rig.file(), &rig.main, true).unwrap();
        rig
    }
    /// A repository whose map is Personal (`map`): it lives in the checkout, kept out of Git, so no commit holds it.
    fn personal(map: &str, files: &[(&str, &str)]) -> Rig {
        let (dir, main) = repo();
        let rig = Rig {
            dir,
            main,
            state: tempfile::tempdir().unwrap(),
        };
        let exclude = rig.dir.path().join(".git/info/exclude");
        std::fs::write(exclude, "system-map.json\n").unwrap();
        std::fs::write(rig.dir.path().join("system-map.json"), map).unwrap();
        rig.commit("Start", files);
        refresh(Path::new(&rig.main), &rig.file(), &rig.main, true).unwrap();
        rig
    }
    fn file(&self) -> std::path::PathBuf {
        self.state.path().join("map-state.json")
    }
    fn commit(&self, subject: &str, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = self.dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        run(self.dir.path(), &["add", "-A"]);
        run(self.dir.path(), &["commit", "-q", "-m", subject]);
    }
    /// The part's unread commits after a walk, as its catch-up covers them.
    fn fog(&self, part: &str) -> Vec<UnreadCommit> {
        refresh(Path::new(&self.main), &self.file(), &self.main, false).unwrap();
        fog_of(&self.file(), &self.main, part, false)
    }
    fn offer(&self, part: &str, lit_of: &dyn Fn(u64) -> Option<Vec<Vec<String>>>) -> Offer {
        offer(Path::new(&self.main), &self.fog(part), part, lit_of)
    }
}

const CATCH_UP: Offer = Offer::CatchUp {
    ready: false,
    writing: false,
    failed: false,
    refused: None,
    stage: None,
    outline: None,
    older: None,
    muted: None,
};
fn lit(chapters: &[&[&str]]) -> Option<Vec<Vec<String>>> {
    Some(
        chapters
            .iter()
            .map(|c| c.iter().map(ToString::to_string).collect())
            .collect(),
    )
}

#[test]
fn a_part_with_two_fog_entries_gets_a_catch_up_even_when_each_pr_has_a_brief() {
    let rig = Rig::new();
    rig.commit("First (#7)", &[("a/x", "2")]);
    rig.commit("Second (#8)", &[("a/x", "3")]);
    assert_eq!(rig.offer("a", &|_| lit(&[&["a"]])), CATCH_UP);
}

#[test]
fn a_direct_push_gets_a_catch_up() {
    let rig = Rig::new();
    rig.commit("fix pushed to main", &[("a/x", "2")]);
    assert_eq!(rig.offer("a", &|_| lit(&[&["a"]])), CATCH_UP);
}

#[test]
fn a_pr_whose_brief_is_missing_or_lights_no_chapter_on_the_part_gets_a_catch_up() {
    let rig = Rig::new();
    rig.commit("Thing (#7)", &[("a/x", "2"), ("b/x", "2")]);
    assert_eq!(rig.offer("a", &|_| None), CATCH_UP);
    assert_eq!(rig.offer("a", &|_| lit(&[&["b"]])), CATCH_UP);
}

#[test]
fn a_part_fogged_by_one_pr_whose_brief_lights_it_opens_that_chapter() {
    let rig = Rig::new();
    rig.commit("Thing (#7)", &[("a/x", "2"), ("b/x", "2")]);
    let asked = std::cell::Cell::new(0);
    let lit_of = |pr: u64| {
        asked.set(pr);
        lit(&[&["b"], &["a", "b"]])
    };
    assert_eq!(
        rig.offer("a", &lit_of),
        Offer::Chapter { pr: 7, chapter: 1 }
    );
    assert_eq!(asked.get(), 7);
    assert_eq!(
        rig.offer("b", &lit_of),
        Offer::Chapter { pr: 7, chapter: 0 }
    );
    // The map shows both parts fogged meanwhile.
    let user = read_user(&rig.file(), &rig.main);
    assert_eq!(effective(&user, MAP).get("a"), Some(&Strength::Thin));
}

#[test]
fn completing_a_catch_up_clears_the_parts_fog_records_its_learning_and_completes_no_brief() {
    let rig = Rig::new();
    rig.commit("Thing (#7)", &[("a/x", "2"), ("b/x", "2")]);
    rig.commit("fix pushed to main", &[("a/x", "3")]);
    let covered: Vec<String> = rig.fog("a").into_iter().map(|e| e.commit).collect();
    assert_eq!(covered.len(), 2);
    let misted = |user: &UserState| effective(user, MAP).into_keys().collect::<Vec<_>>();
    assert_eq!(misted(&read_user(&rig.file(), &rig.main)), ["a", "b"]);

    complete(&rig.file(), &rig.main, None, "a", &covered).unwrap();
    assert!(rig.fog("a").is_empty());
    let user = read_user(&rig.file(), &rig.main);
    // Read to its end, it is a learning activity on its part alone (#1373).
    let learned: Vec<_> = user
        .staleness
        .parts
        .iter()
        .map(|(p, t)| (p.as_str(), t.kind))
        .collect();
    assert_eq!(learned, [("a", crate::staleness::Activity::CatchUp)]);
    assert!(
        !crate::fog::fully_read(&user, 7),
        "the PR's brief is not completed"
    );
    assert!(user.fog.reads.is_empty());
    assert_eq!(misted(&user), ["b"], "b is still misted");

    let b: Vec<String> = rig.fog("b").into_iter().map(|e| e.commit).collect();
    complete(&rig.file(), &rig.main, None, "b", &b).unwrap();
    assert!(misted(&read_user(&rig.file(), &rig.main)).is_empty());
}

#[test]
fn a_stored_catch_up_is_read_as_it_is_only_for_the_fog_list_it_covers() {
    let data = tempfile::tempdir().unwrap();
    let store = CatchUpStore::open(data.path()).unwrap();
    let fog = |c: &[&str]| c.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert!(fresh(&store, "a", &fog(&["c1"])).is_none());
    let stored = StoredCatchUp {
        part: "a".into(),
        fog: fog(&["c1", "c2"]),
        ..StoredCatchUp::default()
    };
    store.put(&stored).unwrap();
    assert_eq!(fresh(&store, "a", &fog(&["c1", "c2"])), Some(stored));
    assert!(
        fresh(&store, "a", &fog(&["c1", "c2", "c3"])).is_none(),
        "a new entry"
    );
    assert!(
        fresh(&store, "a", &fog(&["c2"])).is_none(),
        "part of it cleared"
    );
    assert!(fresh(&store, "b", &fog(&["c1", "c2"])).is_none());
}

#[test]
fn a_ready_offer_carries_the_catch_ups_title_and_step_headlines_and_never_its_gist() {
    use studio_understanding::pr_brief::{Brief, Chapter, Step};
    let data = tempfile::tempdir().unwrap();
    let store = CatchUpStore::open(data.path()).unwrap();
    let fog = vec!["c1".to_string(), "c2".to_string()];
    let step = |k: &str, h: &str| Step {
        k: k.into(),
        h: h.into(),
        b: format!("the body of {k}"),
        ..Step::default()
    };
    store
        .put(&StoredCatchUp {
            part: "a".into(),
            fog: fog.clone(),
            brief: Brief {
                title: "Store writes go atomic".into(),
                chapters: vec![Chapter {
                    title: "the chapter".into(),
                    gist: "THE GIST: writes rename a temp file".into(),
                    steps: vec![
                        step("Where", "The store keeps the state"),
                        step("Before", "Writes went straight in"),
                        step("Now", "Each write renames a temp file"),
                        Step {
                            law: Some("atomic-writes".into()),
                            ..step("Must stay true", "A crash never leaves half a file")
                        },
                    ],
                    ..Chapter::default()
                }],
                ..Brief::default()
            },
            ..StoredCatchUp::default()
        })
        .unwrap();
    let catch_ups = CatchUps::default();
    let offered = catch_up_offer(Some(&store), &catch_ups, None, "p", "a", &fog);
    let Offer::CatchUp { ready, outline, .. } = &offered else {
        panic!("a catch-up: {offered:?}");
    };
    assert!(ready);
    let line = |k: &str, h: &str| OutlineStep {
        k: k.into(),
        h: h.into(),
        law: None,
    };
    assert_eq!(
        outline.as_ref(),
        Some(&Outline {
            title: "Store writes go atomic".into(),
            steps: vec![
                line("Where", "The store keeps the state"),
                line("Before", "Writes went straight in"),
                line("Now", "Each write renames a temp file"),
                OutlineStep {
                    law: Some("atomic-writes".into()),
                    ..line("Must stay true", "A crash never leaves half a file")
                },
            ],
        })
    );
    let wire = serde_json::to_string(&offered).unwrap();
    assert!(!wire.contains("GIST"), "no gist on the wire: {wire}");
    assert!(!wire.contains("the body of"), "no step body: {wire}");
    let steps = &serde_json::to_value(&offered).unwrap()["outline"]["steps"];
    assert_eq!(
        steps[3]["law"], "atomic-writes",
        "a Must stay true step carries its law: {wire}"
    );
    assert!(
        steps[0].get("law").is_none(),
        "a step without a law has no law field: {wire}"
    );

    let stale = catch_up_offer(Some(&store), &catch_ups, None, "p", "a", &fog[..1]);
    assert!(
        matches!(
            stale,
            Offer::CatchUp {
                ready: false,
                outline: None,
                ..
            }
        ),
        "a stale one offers no outline: {stale:?}"
    );
}

/// A stored catch-up of part `a` over `fog`, titled `title`, of one step.
fn put_catch_up(store: &CatchUpStore, fog: &[&str], title: &str) {
    use studio_understanding::pr_brief::{Brief, Chapter, Step};
    store
        .put(&StoredCatchUp {
            part: "a".into(),
            fog: fog.iter().map(ToString::to_string).collect(),
            brief: Brief {
                title: title.into(),
                chapters: vec![Chapter {
                    gist: "THE GIST".into(),
                    steps: vec![Step {
                        k: "Now".into(),
                        h: "Each write renames a temp file".into(),
                        ..Step::default()
                    }],
                    ..Chapter::default()
                }],
                ..Brief::default()
            },
            ..StoredCatchUp::default()
        })
        .unwrap();
}

fn list(c: &[&str]) -> Vec<String> {
    c.iter().map(ToString::to_string).collect()
}

#[test]
fn a_part_whose_stored_catch_up_covers_entries_all_still_fogged_offers_it_as_older_and_one_with_a_cleared_entry_does_not()
 {
    let data = tempfile::tempdir().unwrap();
    let store = CatchUpStore::open(data.path()).unwrap();
    put_catch_up(&store, &["c1", "c2"], "The older story");
    let catch_ups = CatchUps::default();
    let grown = catch_up_offer(
        Some(&store),
        &catch_ups,
        None,
        "p",
        "a",
        &list(&["c1", "c2", "c3"]),
    );
    let Offer::CatchUp {
        ready,
        outline,
        older,
        ..
    } = &grown
    else {
        panic!("a catch-up: {grown:?}");
    };
    assert!(!ready);
    assert_eq!(outline, &None);
    assert_eq!(
        older.as_ref(),
        Some(&Older {
            outline: Outline {
                title: "The older story".into(),
                steps: vec![OutlineStep {
                    k: "Now".into(),
                    h: "Each write renames a temp file".into(),
                    law: None,
                }],
            },
            fog: list(&["c1", "c2"]),
        })
    );
    let wire = serde_json::to_string(&grown).unwrap();
    assert!(!wire.contains("GIST"), "no gist on the wire: {wire}");

    // `c1` was cleared since: the stored one tells of a change Daniel already caught up on.
    let cleared = catch_up_offer(
        Some(&store),
        &catch_ups,
        None,
        "p",
        "a",
        &list(&["c2", "c3"]),
    );
    assert!(
        matches!(cleared, Offer::CatchUp { older: None, .. }),
        "{cleared:?}"
    );
    // A fresh one is ready, not older.
    let fresh = catch_up_offer(
        Some(&store),
        &catch_ups,
        None,
        "p",
        "a",
        &list(&["c1", "c2"]),
    );
    assert!(
        matches!(
            fresh,
            Offer::CatchUp {
                ready: true,
                older: None,
                ..
            }
        ),
        "{fresh:?}"
    );
}

#[test]
fn without_its_writer_a_catch_up_is_muted_with_why_unless_one_is_stored_and_a_stored_one_still_opens()
 {
    let data = tempfile::tempdir().unwrap();
    let store = || CatchUpStore::open(data.path()).unwrap();
    put_catch_up(&store(), &["c1", "c2"], "The story");
    let needs = "Codex, which was not found. Install it, then restart plotkeeper.";
    let why = "Catch up needs Codex, which was not found. Install it, then restart plotkeeper.";
    // (the part's fog, whether there is a writer, the reason its offer gives)
    let cases: [(&[&str], bool, Option<&str>); 5] = [
        (&["c1", "c2"], false, None),
        (&["c1", "c2", "c3"], false, Some(why)),
        (&["c3"], false, Some(why)),
        (&["c1", "c2", "c3"], true, None),
        (&["c3"], true, None),
    ];
    for (fog, writes, want) in cases {
        let catch_ups = CatchUps::default();
        let needs = (!writes).then_some(needs);
        let offered = catch_up_offer(Some(&store()), &catch_ups, needs, "p", "a", &list(fog));
        let Offer::CatchUp { muted, .. } = &offered else {
            panic!("a catch-up: {offered:?}");
        };
        assert_eq!(muted.as_deref(), want, "{fog:?} {writes}");
    }
    // A press with no writer: the stored one opens, an older one when asked for, and any other is refused with the same reason.
    let press = |fog: &[&str], older: bool| {
        ask(
            &CatchUps::default(),
            Err(needs.into()),
            "p",
            "a",
            list(fog),
            older,
            Box::new(|_| {}),
            store(),
            || {},
        )
    };
    for (fog, older) in [(&["c1", "c2"][..], false), (&["c1", "c2", "c3"][..], true)] {
        let opened = press(fog, older);
        assert!(matches!(opened, Ok(Opened::CatchUp(_))), "{opened:?}");
    }
    assert_eq!(press(&["c1", "c2", "c3"], false).unwrap_err(), why);
}

// ---- written when the map shows ----

const FIVE: &str = r#"{"version":1,
  "parts":[
    {"id":"a","name":"A","caption":"c","description":"d","tier":"core","paths":["a/"]},
    {"id":"b","name":"B","caption":"c","description":"d","tier":"core","paths":["b/"]},
    {"id":"c","name":"C","caption":"c","description":"d","tier":"core","paths":["c/"]},
    {"id":"d","name":"D","caption":"c","description":"d","tier":"core","paths":["d/"]},
    {"id":"e","name":"E","caption":"c","description":"d","tier":"core","paths":["e/"]},
    {"id":"f","name":"F","caption":"c","description":"d","tier":"interface","paths":["f/"]}],
  "actors":[],"links":[],"ignored":[],"laws":[]}"#;

/// A fake writer: a catch-up of 3 steps on the part its prompt names, an empty claim check; it counts the catch-ups it wrote
/// per part, and waits while its gate is shut.
#[derive(Default)]
struct Fake {
    wrote: Mutex<Vec<String>>,
    /// What each catch-up was asked for with.
    prompts: Mutex<Vec<String>>,
    gate: (Mutex<bool>, std::sync::Condvar),
    /// Past its gate, the writer panics instead of writing.
    panics: bool,
    /// The claim check finds the first step unsupported, so a retry runs.
    flags: bool,
    /// Read as each call starts: the stage the part's state carries then.
    probe: Option<Arc<Mutex<Drafts>>>,
    seen: Mutex<Vec<Option<Stage>>>,
}

impl Fake {
    fn shut() -> Arc<Fake> {
        let fake = Arc::new(Fake::default());
        *fake.gate.0.lock().unwrap() = true;
        fake
    }
    fn open(&self) {
        *self.gate.0.lock().unwrap() = false;
        self.gate.1.notify_all();
    }
    fn wrote(&self) -> Vec<String> {
        self.wrote.lock().unwrap().clone()
    }
}

impl BriefWriter for Fake {
    fn write(
        &self,
        _model: &str,
        prompt: &str,
    ) -> Result<studio_understanding::pr_brief::BriefReply, studio_understanding::CallError> {
        if let Some(drafts) = &self.probe {
            let stage = (drafts.lock().unwrap().values().next()).map(|d| d.stage.clone());
            self.seen.lock().unwrap().push(stage);
        }
        let text = if prompt.contains("You write a part catch-up") && !prompt.contains("RETRY") {
            let mut shut = self.gate.0.lock().unwrap();
            while *shut {
                shut = self.gate.1.wait(shut).unwrap();
            }
            drop(shut);
            assert!(!self.panics, "the writer broke");
            self.prompts.lock().unwrap().push(prompt.into());
            let part = prompt
                .split("steps about part ")
                .nth(1)
                .and_then(|rest| rest.split(',').next())
                .unwrap_or_default()
                .to_string();
            self.wrote.lock().unwrap().push(part.clone());
            let step = |k: &str| serde_json::json!({ "k": k, "h": "h", "b": "b", "on": [part], "cites": [] });
            serde_json::json!({ "title": "t", "chapters": [ { "behaviour": "story", "parts": [part], "title": "t",
                "steps": [step("Before"), step("Now")] } ], "also": [], "unseen": [], "decisions": [] })
            .to_string()
        } else if self.flags && !prompt.contains("RETRY") {
            r#"{"items":[{"id":"step 1","supported":false,"phrase":"h","why":"the facts say nothing"}]}"#
                .to_string()
        } else {
            r#"{"items":[]}"#.to_string()
        };
        Ok(studio_understanding::pr_brief::BriefReply {
            text,
            usage: Default::default(),
            removed: vec![],
        })
    }
}

struct CatchUpRig {
    rig: Rig,
    data: tempfile::TempDir,
    catch_ups: CatchUps,
    ended: std::sync::mpsc::Sender<()>,
    ends: std::sync::mpsc::Receiver<()>,
    /// How many times a turn's end read CI again.
    ci_reads: std::cell::Cell<usize>,
}

impl CatchUpRig {
    fn new() -> CatchUpRig {
        CatchUpRig::on(|files| Rig::with(FIVE, files))
    }
    fn personal() -> CatchUpRig {
        CatchUpRig::on(|files| Rig::personal(FIVE, files))
    }
    fn on(rig: impl FnOnce(&[(&str, &str)]) -> Rig) -> CatchUpRig {
        let parsed: serde_json::Value = serde_json::from_str(FIVE).unwrap();
        let files: Vec<(String, &str)> = parsed["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (format!("{}/x", p["id"].as_str().unwrap()), "1"))
            .collect();
        let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (n.as_str(), *t)).collect();
        let (ended, ends) = std::sync::mpsc::channel();
        CatchUpRig {
            rig: rig(&files),
            data: tempfile::tempdir().unwrap(),
            catch_ups: CatchUps::default(),
            ended,
            ends,
            ci_reads: std::cell::Cell::new(0),
        }
    }
    fn push(&self, part: &str, text: &str) {
        self.rig
            .commit(&format!("push to {part}"), &[(&format!("{part}/x"), text)]);
    }
    fn store(&self) -> CatchUpStore {
        CatchUpStore::open(self.data.path()).unwrap()
    }
    fn press(&self, part: &str, writer: &Arc<Fake>, older: bool) -> Opened {
        let ended = self.ended.clone();
        ask(
            &self.catch_ups,
            Ok(Chosen {
                kind: WriterKind::Claude,
                writer: writer.clone(),
                model: "opus".into(),
            }),
            &self.rig.main,
            part,
            self.fog(part),
            older,
            Box::new(|_| {}),
            self.store(),
            move || ended.send(()).unwrap(),
        )
        .unwrap()
    }
    fn wait(&self, n: usize) {
        for _ in 0..n {
            self.ends
                .recv_timeout(std::time::Duration::from_secs(30))
                .expect("a write ends");
        }
    }
    fn fog(&self, part: &str) -> Vec<String> {
        commits(&self.rig.fog(part))
    }
}

#[test]
fn pressing_catch_up_writes_once_and_opens_the_current_story_at_once() {
    let rig = CatchUpRig::new();
    rig.push("a", "2");
    rig.thicken("f");
    for part in ["a", "f"] {
        let writer = Fake::shut();
        assert!(matches!(
            rig.press(part, &writer, false),
            Opened::Writing { writing: true, .. }
        ));
        assert!(matches!(
            rig.press(part, &writer, false),
            Opened::Writing { writing: true, .. }
        ));
        writer.open();
        rig.wait(1);
        let Opened::CatchUp(opened) = rig.press(part, &writer, false) else {
            panic!("pressing again opens the stored catch-up");
        };
        assert_eq!(opened.fog, rig.fog(part));
        assert_eq!(writer.wrote(), [part]);
    }
}

#[test]
fn a_misted_part_on_a_personal_map_writes_its_catch_up_over_its_unread_commits_oldest_first() {
    let rig = CatchUpRig::personal();
    rig.push("a", "2");
    rig.push("a", "3");
    let at = |rev: &str| {
        run(rig.rig.dir.path(), &["rev-parse", rev])
            .trim()
            .to_string()
    };
    // Both commits land in one second: their order comes from Git's history, not their dates or ids.
    assert_eq!(rig.fog("a"), [at("HEAD~1"), at("HEAD")]);
    let writer = Arc::new(Fake::default());
    assert!(matches!(
        rig.press("a", &writer, false),
        Opened::Writing { writing: true, .. }
    ));
    rig.wait(1);
    let Opened::CatchUp(opened) = rig.press("a", &writer, false) else {
        panic!("the catch-up was written by the passed map and stored");
    };
    assert_eq!(opened.fog, rig.fog("a"));
    assert_eq!(writer.wrote(), ["a"]);
    // A change that lands while it is read keeps its mist once it is read to its end.
    rig.push("a", "4");
    complete(&rig.rig.file(), &rig.rig.main, None, "a", &opened.fog).unwrap();
    assert_eq!(rig.fog("a"), [at("HEAD")]);
}

#[test]
fn reading_the_older_catch_up_while_the_new_one_is_written_clears_only_what_it_covers() {
    let rig = CatchUpRig::new();
    rig.push("a", "2");
    let writer = Arc::new(Fake::default());
    assert!(matches!(
        rig.press("a", &writer, false),
        Opened::Writing { writing: true, .. }
    ));
    rig.wait(1);
    let first = rig.fog("a");
    // A new change lands in `a`: its stored catch-up covers the earlier list only.
    rig.push("a", "3");
    let grown = rig.fog("a");
    assert_eq!(grown.len(), 2);
    let writer = Fake::shut();
    assert!(matches!(
        rig.press("a", &writer, false),
        Opened::Writing { writing: true, .. }
    ));
    let Opened::CatchUp(opened) = rig.press("a", &writer, true) else {
        panic!("the older catch-up opens");
    };
    assert_eq!(opened.fog, first);

    // Read to its end, it clears what it covers; the newer entry stays fogged.
    complete(&rig.rig.file(), &rig.rig.main, None, "a", &opened.fog).unwrap();
    assert_eq!(rig.fog("a"), grown[1..]);
    // Its first entry is cleared now: asked for again, it is not handed over, and the new one is written as any click.
    assert!(matches!(
        rig.press("a", &writer, true),
        Opened::Writing { writing: true, .. }
    ));
    writer.open();
    rig.wait(1);
}

#[test]
fn a_click_for_a_longer_fog_list_while_the_shorter_one_is_written_gets_its_write_once_that_one_ends()
 {
    let rig = CatchUpRig::new();
    rig.push("a", "2");
    let writer = Fake::shut();
    assert!(matches!(
        rig.press("a", &writer, false),
        Opened::Writing { writing: true, .. }
    ));
    rig.push("a", "3");
    let list = rig.fog("a");
    assert_eq!(list.len(), 2);
    assert!(matches!(
        rig.press("a", &writer, false),
        Opened::Writing { writing: true, .. }
    ));
    writer.open();
    rig.wait(1);
    assert_eq!(writer.wrote(), ["a", "a"]);
    assert_eq!(rig.store().get("a").unwrap().fog, list);
    assert!(!rig.catch_ups.writing(&rig.rig.main, "a"));
}

#[test]
fn the_catch_ups_state_carries_the_stage_as_each_call_starts() {
    let rig = CatchUpRig::new();
    rig.push("a", "2");
    let writer = Arc::new(Fake {
        flags: true,
        probe: Some(rig.catch_ups.drafts.clone()),
        ..Default::default()
    });
    assert!(matches!(
        rig.press("a", &writer, false),
        Opened::Writing { writing: true, .. }
    ));
    rig.wait(1);
    let seen = writer.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 3, "writer, claim check, retry: {seen:?}");
    assert_eq!(seen[0], Some(Stage::Writing));
    assert_eq!(seen[1], Some(Stage::Checking));
    assert!(
        matches!(seen[2], Some(Stage::Fixing { claims }) if claims >= 1),
        "{seen:?}"
    );
    assert_eq!(rig.catch_ups.draft(&rig.rig.main, "a"), None);
}

/// Pressed again while it is written, it opens what can be read so far, and each part of the story is told as it comes.
#[test]
fn a_catch_up_is_read_while_it_is_written_and_its_draft_goes_when_it_ends() {
    let told = Arc::new(Mutex::new(Vec::new()));
    let mut rig = CatchUpRig::new();
    let heard = told.clone();
    // What the page hears: the pages it can read and the call that runs, or what the write stored; each with the fog it covers.
    let drafts = rig.catch_ups.drafts.clone();
    rig.catch_ups.on_draft = Some(Arc::new(move |_, draft, what| {
        let line = match what {
            Told::Grew { moved } => {
                let pages = draft.catch_up.brief.steps().count();
                format!("{pages} {:?} {moved}", draft.stage)
            }
            Told::Ended(stored) => {
                assert!(stored.is_none_or(|s| s.fog == draft.catch_up.fog));
                // A press that hears of the end finds no draft of it left.
                let left = drafts.lock().unwrap().len();
                format!("ended {} {left}", stored.is_some())
            }
        };
        let write = (draft.started, draft.catch_up.fog.clone());
        heard.lock().unwrap().push((line, write));
    }));
    rig.push("a", "2");
    let writer = Fake::shut();
    rig.press("a", &writer, false);
    let first = std::time::Instant::now();
    while told.lock().unwrap().is_empty() {
        assert!(first.elapsed().as_secs() < 30, "the first pages come");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let Opened::Writing {
        draft: Some(draft), ..
    } = rig.press("a", &writer, false)
    else {
        panic!("the draft opens");
    };
    let pages: Vec<&str> = draft.catch_up.brief.steps().map(|s| s.k.as_str()).collect();
    assert_eq!(pages, ["What landed", "Where"]);
    let one = rig.fog("a");
    assert_eq!(draft.catch_up.fog, one);
    // A longer list is asked for meanwhile: the first write ends on its own list before the next one's pages come.
    // What he pressed for is the longer one, so the first's draft is no answer.
    rig.push("a", "3");
    match rig.press("a", &writer, false) {
        Opened::Writing { draft, fog, .. } => assert_eq!((draft, fog), (None, rig.fog("a"))),
        Opened::CatchUp(_) => panic!("nothing is stored yet"),
    }
    writer.open();
    rig.wait(1);
    let told = told.lock().unwrap().clone();
    let one_write = [
        "2 Writing true",
        "4 Writing false",
        "4 Checking true",
        "ended true 0",
    ];
    let lines: Vec<&str> = told
        .iter()
        .map(|(line, _)| line.as_str())
        .filter(|line| !line.contains("Fixing"))
        .collect();
    assert_eq!(lines, [one_write, one_write].concat());
    let ends: Vec<_> = (told.iter().filter(|(line, _)| line == "ended true 0"))
        .map(|(_, write)| &write.1)
        .collect();
    assert_eq!(ends, [&one, &rig.fog("a")]);
    assert_eq!(rig.catch_ups.draft(&rig.rig.main, "a"), None);
}

// A claim that ended keeps its hands off the part: a new write claimed before the old guard drops keeps its draft
// (#443 review).
#[test]
fn an_ended_claim_dropping_late_keeps_the_new_writes_draft() {
    let catch_ups = CatchUps::default();
    let fog = vec!["c1".to_string()];
    let mut old = catch_ups.claim("p", "a", &fog).unwrap();
    assert_eq!(old.next(None), None);
    let _new = catch_ups.claim("p", "a", &fog).unwrap();
    let key = ("p".to_string(), "a".to_string());
    let draft = Draft {
        started: 1,
        stage: Stage::Writing,
        fixing: vec![],
        catch_up: StoredCatchUp::default(),
    };
    catch_ups.drafts.lock().unwrap().insert(key, draft.clone());
    drop(old);
    assert_eq!(catch_ups.draft("p", "a"), Some(draft));
    assert!(catch_ups.writing("p", "a"));
}

#[test]
fn a_write_that_panics_tells_the_page_and_marks_the_newest_fog_list_failed() {
    let mut rig = CatchUpRig::new();
    let ends = Arc::new(Mutex::new(Vec::new()));
    let heard = ends.clone();
    rig.catch_ups = CatchUps::telling(move |_, _, what| {
        if let Told::Ended(stored) = what {
            heard.lock().unwrap().push(stored.is_some());
        }
    });
    rig.push("a", "2");
    let writer = Arc::new(Fake {
        panics: true,
        ..Default::default()
    });
    *writer.gate.0.lock().unwrap() = true;
    assert!(matches!(
        rig.press("a", &writer, false),
        Opened::Writing { writing: true, .. }
    ));
    // A longer list is asked for while the first is written: it waits its turn.
    rig.push("a", "3");
    let list = rig.fog("a");
    assert!(matches!(
        rig.press("a", &writer, false),
        Opened::Writing { writing: true, .. }
    ));
    writer.open();
    // The page hears the write ended, and the sheet offers a retry of the newest list.
    rig.wait(1);
    assert!(!rig.catch_ups.writing(&rig.rig.main, "a"));
    assert_eq!(rig.catch_ups.failed(&rig.rig.main, "a", &list), Some(None));
    assert_eq!(*ends.lock().unwrap(), [false], "the story being read stops");
}

#[test]
fn an_offer_says_its_write_was_not_sent_for_that_fog_list_alone() {
    let rig = CatchUpRig::new();
    let stopped = "a-diff-the-check-stops-on";
    studio_understanding::fail_check_on(stopped, studio_understanding::Fault::Error);
    rig.push("a", stopped);
    let writer = Arc::new(Fake::default());
    let said = |list: &[String]| {
        let store = rig.store();
        let main = &rig.rig.main;
        match catch_up_offer(Some(&store), &rig.catch_ups, None, main, "a", list) {
            Offer::CatchUp {
                ready,
                failed,
                refused,
                ..
            } => (ready, failed, refused),
            chapter => panic!("{chapter:?}"),
        }
    };
    rig.press("a", &writer, false);
    rig.wait(1);
    assert_eq!(
        said(&rig.fog("a")),
        (
            false,
            true,
            Some("Not sent: the secret check failed.".into())
        )
    );
    assert!(writer.wrote().is_empty(), "nothing was sent");
    // The next push takes that text away, so the part's whole diff no longer holds it.
    rig.push("a", "3");
    assert_eq!(said(&rig.fog("a")), (false, false, None), "another list");
}

// ---- written at a turn's end ----

impl CatchUpRig {
    /// Gives `part` a thick change: its paths in the map gain a folder.
    fn thicken(&self, part: &str) {
        let path = self.rig.dir.path().join("system-map.json");
        let map = std::fs::read_to_string(&path).unwrap();
        let from = format!(r#""paths":["{part}/"]"#);
        assert!(map.contains(&from), "{part} has one folder");
        let to = format!(r#""paths":["{part}/","{part}-more/"]"#);
        self.rig.commit(
            &format!("widen {part}"),
            &[("system-map.json", &map.replace(&from, &to))],
        );
    }
    /// A session's turn ended: the fetch runs through `fetches`, counted in `fetched`.
    fn turn(&self, fetches: &crate::map::Fetches, fetched: &std::cell::Cell<usize>) -> bool {
        turn_end(
            fetches,
            || {
                fetched.set(fetched.get() + 1);
                Ok(())
            },
            || self.ci_reads.set(self.ci_reads.get() + 1),
            || {
                let repo = Path::new(&self.rig.main);
                refresh(repo, &self.rig.file(), &self.rig.main, false).unwrap();
            },
            &self.rig.main,
            &self.rig.file(),
        )
    }
}

#[test]
fn a_turns_end_fetches_reads_ci_and_refreshes_fog_without_writing() {
    let rig = CatchUpRig::new();
    rig.push("a", "2");
    rig.thicken("f");
    let fetched = std::cell::Cell::new(0);
    assert!(rig.turn(&crate::map::Fetches::default(), &fetched));
    for part in ["a", "f"] {
        assert!(!rig.catch_ups.writing(&rig.rig.main, part));
        assert!(rig.store().get(part).is_none());
    }
    let user = read_user(&rig.rig.file(), &rig.rig.main);
    let fog = effective(&user, FIVE);
    assert_eq!(fog.get("a"), Some(&Strength::Thin));
    assert_eq!(fog.get("f"), Some(&Strength::Thick));
    assert_eq!(fetched.get(), 1);
    assert_eq!(rig.ci_reads.get(), 1);
}

#[test]
fn a_turns_end_in_a_project_whose_map_was_never_opened_fetches_and_writes_nothing() {
    let rig = CatchUpRig::new();
    // The map was never opened: no fog started.
    std::fs::remove_file(rig.rig.file()).unwrap();
    rig.push("a", "2");
    rig.thicken("f");
    let fetched = std::cell::Cell::new(0);
    assert!(!rig.turn(&crate::map::Fetches::default(), &fetched));
    assert_eq!(fetched.get(), 0);
    let user = read_user(&rig.rig.file(), &rig.rig.main);
    assert_eq!(user.fog.processed, None, "the fog stays unstarted");
    assert_eq!(rig.ci_reads.get(), 0);
}

#[test]
fn many_turn_ends_within_the_cooldown_fetch_once() {
    let rig = CatchUpRig::new();
    let (fetches, fetched) = (crate::map::Fetches::default(), std::cell::Cell::new(0));
    for _ in 0..5 {
        assert!(rig.turn(&fetches, &fetched));
    }
    assert_eq!(fetched.get(), 1);
    // The fetch that ran reads CI again, as the map's open does, since its cooldown now skips the map's own fetch.
    assert_eq!(rig.ci_reads.get(), 1);
}

#[test]
fn showing_the_map_offers_a_catch_up_without_starting_a_write() {
    use studio_test_support::fake::{Behaviour, fake};
    use studio_understanding::{CardStore, FakeWriter, RiskNotes};

    crate::isolated_home::set();
    let rig = Rig::new();
    let gh = fake(
        rig.state.path(),
        "gh",
        &Behaviour {
            stdout: "[]".into(),
            ..Default::default()
        },
    );
    let shell = fake(
        rig.state.path(),
        "gh-lookup",
        &Behaviour {
            stdout: gh.display().to_string(),
            ..Default::default()
        },
    );
    let paths = std::env::join_paths(std::iter::once(rig.state.path().to_path_buf()).chain(
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
    ))
    .unwrap();
    // SAFETY: nextest runs this test in its own process, before App starts any threads.
    unsafe {
        std::env::set_var("SHELL", shell);
        std::env::set_var("PATH", paths);
    }
    let file = crate::map::state_file().unwrap();
    let repo = Path::new(&rig.main);
    refresh(repo, &file, &rig.main, true).unwrap();
    rig.commit("Push to A", &[("a/x", "2")]);
    refresh(repo, &file, &rig.main, false).unwrap();
    let open = |log: &str, briefs| {
        let log = rig.state.path().join(log);
        let mut app = App::open_with(
            &log,
            Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap())),
            Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap())),
            Arc::new(FakeWriter),
            Arc::new(crate::ServerEffects::default()),
        )
        .unwrap();
        app.briefs = crate::pr_briefs::PrBriefs::new(briefs);
        Arc::new(app)
    };
    // With no `claude`, the offer says why it is muted (#1671).
    let state =
        crate::map::map_state(rig.main.clone(), true, &open("no-claude.jsonl", None)).unwrap();
    assert!(
        matches!(
            state.catch_ups.get("a"),
            Some(Offer::CatchUp { muted: Some(_), .. })
        ),
        "{:?}",
        state.catch_ups
    );
    let writer = Fake::shut();
    let app = open("events.jsonl", Some(writer.clone()));
    let state = crate::map::map_state(rig.main.clone(), true, &app).unwrap();
    // Opening it, while it is written, records no activity and clears nothing: only reading it to its end does (#1373).
    // A press whose words named another writer sends nothing.
    let other = part_catch_up(&app, rig.main.clone(), "a".into(), false, WriterKind::Codex);
    assert!(other.unwrap_err().contains("another press"));
    let opened = part_catch_up(
        &app,
        rig.main.clone(),
        "a".into(),
        false,
        WriterKind::Claude,
    )
    .unwrap();
    assert!(matches!(opened, Some(Opened::Writing { .. })), "{opened:?}");
    let user = read_user(&file, &rig.main);
    assert_eq!(user.staleness.parts.get("a"), None);
    assert_eq!(effective(&user, MAP).get("a"), Some(&Strength::Thin));
    writer.open();
    assert!(
        matches!(
            state.catch_ups.get("a"),
            Some(Offer::CatchUp {
                ready: false,
                writing: false,
                muted: None,
                ..
            })
        ),
        "{:?}",
        state.catch_ups
    );
}

#[test]
fn a_catch_up_written_over_a_part_s_unread_commits_on_diverged_history_is_offered_ready() {
    crate::isolated_home::set();
    // Every commit at one fixed time, so each sha, and with it Git's order of the two sides' commits, is the same on every run.
    // SAFETY: nextest runs this test in its own process, and it starts no thread before this.
    unsafe {
        std::env::set_var("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z");
        std::env::set_var("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z");
    }
    let o = studio_test_support::origin();
    let state = tempfile::tempdir().unwrap();
    let file = state.path().join("map-state.json");
    let project = o.main.display().to_string();
    let write = |dir: &Path, files: &[(&str, &str)], push: bool| {
        for (name, text) in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        run(dir, &["add", "-A"]);
        run(dir, &["commit", "-q", "-m", &format!("{files:?}")]);
        if push {
            run(dir, &["push", "-q", "origin", "trunk"]);
        }
    };
    write(
        &o.seed,
        &[("system-map.json", MAP), ("a/x", "1"), ("b/x", "1")],
        true,
    );
    run(&o.main, &["pull", "-q", "--ff-only"]);
    refresh(&o.main, &file, &project, true).unwrap();
    // Local commits to a and b, then the remote's own to both: the fog holds both sides.
    write(&o.main, &[("a/x", "m")], false);
    write(&o.main, &[("b/x", "m")], false);
    refresh(&o.main, &file, &project, false).unwrap();
    write(&o.seed, &[("a/x", "s")], true);
    write(&o.seed, &[("b/x", "s")], true);
    run(&o.main, &["fetch", "-q"]);
    refresh(&o.main, &file, &project, false).unwrap();
    let fog = commits(&fog_of(&file, &project, "a", false));
    assert_eq!(fog.len(), 2, "a holds a commit of each side");
    put_catch_up(
        &store_of(&project, false).unwrap(),
        &fog.iter().map(String::as_str).collect::<Vec<_>>(),
        "The story",
    );
    let unread = crate::fog::unread(&read_user(&file, &project), MAP);
    let offered = offers(&CatchUps::default(), None, &project, &unread);
    assert!(
        matches!(offered.get("a"), Some(Offer::CatchUp { ready: true, .. })),
        "{offered:?}"
    );
}

#[test]
fn a_part_of_the_personal_map_is_caught_up_on_by_that_map_alone() {
    use crate::personal_map::{Which, map_show};
    use studio_understanding::pr_brief::{BriefStore, Chapter, Step, StoredBrief};
    let mut app = crate::pr_briefs::tests::story_app();
    let writer = Arc::new(Fake::default());
    app.briefs = crate::pr_briefs::PrBriefs::new(Some(writer.clone()));
    let app = Arc::new(app);
    let rig = Rig::new();
    let file = crate::map::state_file().unwrap();
    let repo = Path::new(&rig.main);
    refresh(repo, &file, &rig.main, true).unwrap();
    let mine = swapped().replace(r#""description":"d""#, r#""description":"Of my own.""#);
    let place = rig.dir.path().join(".git/plotkeeper/system-map.json");
    std::fs::create_dir_all(place.parent().unwrap()).unwrap();
    std::fs::write(place, &mine).unwrap();
    let changed = MAP.replace(r#""description":"d""#, r#""description":"Of the team.""#);
    rig.commit(
        "Thing (#7)",
        &[("a/x", "2"), ("b/x", "2"), ("system-map.json", &changed)],
    );
    refresh(repo, &file, &rig.main, false).unwrap();
    let commit = run(repo, &["rev-parse", "HEAD"]);
    let offered = |which: Which| {
        map_show(&rig.main, which).unwrap();
        let state = crate::map::map_state(rig.main.clone(), false, &app).unwrap();
        state.catch_ups["a"].clone()
    };
    let ready = |offer: &Offer| matches!(offer, Offer::CatchUp { ready: true, .. });

    // The team's: its stored catch-up of part `a`, then a brief of the PR with a chapter on it.
    let folder = crate::pr_briefs::project_path("pr-briefs-by-project", &rig.main).unwrap();
    put_catch_up(
        &CatchUpStore::open(&folder).unwrap(),
        &[&commit],
        "The team's",
    );
    let team = offered(Which::Team);
    assert!(ready(&team), "{team:?}");
    assert_eq!(offered(Which::Mine), CATCH_UP);
    let mut brief = StoredBrief {
        pr: 7,
        head: commit.clone(),
        ..StoredBrief::default()
    };
    brief.brief.chapters = vec![Chapter {
        steps: vec![Step {
            h: "The team's own story".into(),
            on: vec!["a".into()],
            ..Step::default()
        }],
        ..Chapter::default()
    }];
    BriefStore::open(&folder).unwrap().put(&brief).unwrap();
    let team = offered(Which::Team);
    assert!(matches!(team, Offer::Chapter { pr: 7, .. }), "{team:?}");
    assert_eq!(offered(Which::Mine), CATCH_UP);

    // Written from the Personal map: its part and that part's files, and nothing of the team's map.
    let heard = Arc::new(Heard::default());
    app.events.set(heard.clone());
    part_catch_up(
        &app,
        rig.main.clone(),
        "a".into(),
        false,
        WriterKind::Claude,
    )
    .unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !ready(&offered(Which::Mine)) {
        assert!(std::time::Instant::now() < end, "no catch-up was stored");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let prompts = writer.prompts.lock().unwrap().clone();
    assert_eq!(prompts.len(), 1);
    for (words, held) in [
        ("Of my own.", true),
        ("- b/x +1/-1", true),
        ("- a/x +1/-1", false),
        ("Of the team.", false),
        ("The team's own story", false),
    ] {
        assert_eq!(prompts[0].contains(words), held, "{words}: {}", prompts[0]);
    }
    let stored = CatchUpStore::open(&folder).unwrap().get("a").unwrap();
    assert_eq!(stored.brief.title, "The team's");
    // The page hears whose map each draft and end is of.
    let heard = std::mem::take(&mut *heard.0.lock().unwrap());
    for name in ["catch-up-draft", "catch-up-ended"] {
        let mut of_it = heard.iter().filter(|(heard, _)| heard == name).peekable();
        assert!(of_it.peek().is_some(), "{name}");
        assert!(of_it.all(|(_, said)| said["which"] == "mine"), "{name}");
    }
}

/// What the page was told.
#[derive(Default)]
struct Heard(Mutex<Vec<(String, serde_json::Value)>>);

impl crate::Sink for Heard {
    fn emit(&self, name: &str, said: serde_json::Value) {
        self.0.lock().unwrap().push((name.into(), said));
    }
    fn focused(&self) -> bool {
        false
    }
    fn replayed(&self) {}
}

struct NoPage;

impl crate::api::Page for NoPage {
    fn focus(&self, _: bool) {}
}

/// [`MAP`] with the folders of its two parts swapped, so each id names the other folder's part.
fn swapped() -> String {
    MAP.replace("a/", "c/")
        .replace("b/", "a/")
        .replace("c/", "b/")
}

#[test]
fn a_catch_up_read_to_its_end_clears_the_map_it_was_about_whichever_shows_by_then() {
    use crate::personal_map::{Which, map_show};
    for (about, showing) in [
        (Which::Mine, Which::Team),
        (Which::Team, Which::Mine),
        (Which::Mine, Which::Mine),
    ] {
        let app = Arc::new(crate::pr_briefs::tests::story_app());
        let rig = Rig::new();
        let file = crate::map::state_file().unwrap();
        let repo = Path::new(&rig.main);
        refresh(repo, &file, &rig.main, true).unwrap();
        let place = rig.dir.path().join(".git/plotkeeper/system-map.json");
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::write(place, swapped()).unwrap();
        rig.commit("Thing", &[("a/x", "2"), ("b/x", "2")]);
        refresh(repo, &file, &rig.main, false).unwrap();
        let commit = run(repo, &["rev-parse", "HEAD"]);
        let misted = |which: Which| {
            let user = crate::map::read_user(&file, &rig.main);
            let map = crate::map::read_which(repo, which).source.unwrap();
            let parts = crate::fog::unread(&user, &map).into_keys();
            parts.collect::<Vec<_>>()
        };
        for which in [Which::Mine, Which::Team] {
            assert_eq!(misted(which), ["a", "b"]);
        }
        map_show(&rig.main, showing).unwrap();
        let args = json!({ "project": rig.main, "which": about, "part": "a", "fog": [commit] });
        crate::api::call(&app, &NoPage, "part_catch_up_done", args).unwrap();
        // Part `a` of the one map is part `b` of the other.
        let other = if about == Which::Mine {
            Which::Team
        } else {
            Which::Mine
        };
        assert_eq!(misted(about), ["b"], "{about:?}, {showing:?} shows");
        assert_eq!(misted(other), ["a"], "{about:?}, {showing:?} shows");
    }
}

#[test]
fn a_hidden_map_that_cannot_move_has_the_personal_maps_catch_ups() {
    let app = Arc::new(crate::pr_briefs::tests::story_app());
    let rig = Rig::new();
    let file = crate::map::state_file().unwrap();
    let repo = Path::new(&rig.main);
    // Only the user has a map: at the root, hidden there by an earlier version. Its folder in `.git` cannot be made.
    run(repo, &["rm", "-q", "--cached", "system-map.json"]);
    run(repo, &["commit", "-qm", "no map"]);
    let lines =
        "# plotkeeper: Personal map (Track with Git removes these two lines)\n/system-map.json\n";
    std::fs::create_dir_all(repo.join(".git/info")).unwrap();
    std::fs::write(repo.join(".git/info/exclude"), lines).unwrap();
    std::fs::write(repo.join(".git/plotkeeper"), "").unwrap();
    refresh(repo, &file, &rig.main, true).unwrap();
    std::fs::write(repo.join("a/x"), "2").unwrap();
    run(repo, &["commit", "-qam", "Thing"]);
    refresh(repo, &file, &rig.main, false).unwrap();
    let commit = run(repo, &["rev-parse", "HEAD"]);
    put_catch_up(&store_of(&rig.main, true).unwrap(), &[&commit], "Mine");
    let state = crate::map::map_state(rig.main.clone(), false, &app).unwrap();
    assert!(state.personal);
    let offered = &state.catch_ups["a"];
    assert!(
        matches!(offered, Offer::CatchUp { ready: true, .. }),
        "{offered:?}"
    );
    let opened = part_catch_up(
        &app,
        rig.main.clone(),
        "a".into(),
        false,
        WriterKind::Claude,
    )
    .unwrap();
    assert!(
        matches!(&opened, Some(Opened::CatchUp(stored)) if stored.brief.title == "Mine"),
        "{opened:?}"
    );
}

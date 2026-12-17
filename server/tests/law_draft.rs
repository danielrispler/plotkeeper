// Unix only: the runner launches the harness in a sandbox on Unix.
#![cfg(unix)]

mod isolated_home;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use studio_server::{
    law_draft::LawDrafts,
    runner::{Config, Harness, HarnessCommand, Plan, Runner},
};
use studio_test_support::{Behaviour, LauncherGuard, fake, git, repo};

struct Answers(PathBuf);
impl Harness for Answers {
    fn command(&self, plan: &Plan) -> Result<HarnessCommand, String> {
        let writer = plan.prompt.contains("Your parts:");
        let answer = if writer && self.0.join("more").is_file() {
            json!({"laws":[
                {"target":"part:app","sentence":"Writes once!","files":["app.rs"]},
                {"target":"part:app","sentence":"Locks first.","files":["app.rs"]}
            ]})
        } else if writer {
            json!({"laws":[
                {"target":"part:app","sentence":"Writes once.","files":["app.rs"]},
                {"target":"part:app","sentence":"Reads twice.","files":["app.rs"]},
                {"target":"part:db","sentence":"Skips.","files":["db.rs"]}
            ]})
        } else if plan.prompt.contains("law:db-skips/text") {
            json!({"items":[{"id":"law:db-skips/text","verdict":"supported","why":"It skips the check."}]})
        } else if plan.prompt.contains("Writes once!") {
            json!({"items":[
                {"id":"law:app-writes-once-2/text","verdict":"supported","why":"One write."},
                {"id":"law:app-locks-first/text","verdict":"supported","why":"It locks."}
            ]})
        } else {
            assert!(plan.prompt.contains("app.rs") && plan.prompt.contains("Writes once."));
            json!({"items":[
                {"id":"law:app-writes-once/text","verdict":"overreach","why":"It can retry."},
                {"id":"law:app-reads-twice/text","verdict":"supported","why":"Two reads."}
            ]})
        };
        let role = if writer { "writer" } else { "reviewer" };
        fs::write(plan.folder.join("role"), role).unwrap();
        if writer && plan.prompt.contains("Your parts: `db`") {
            fs::write(plan.folder.join("db-writer"), "").unwrap();
        }
        let denials = if self.0.join("denied").exists() {
            json!([{"tool_name":"Read","tool_input":{"file_path":"unavailable.rs"}}])
        } else {
            json!([])
        };
        let answer = if writer {
            answer.to_string()
        } else {
            fs::read_to_string(self.0.join("review-answer")).unwrap_or_else(|_| answer.to_string())
        };
        let behaviour = Behaviour {
            wait: if writer && self.0.join("slow-writer").exists() { Duration::from_secs(2) } else { Duration::ZERO },
            stdout: json!({"type":"result","subtype":"success","is_error":false,"permission_denials":denials,"result":answer}).to_string(),
            ..Default::default()
        };
        Ok(HarnessCommand {
            program: fake(&self.0, role, &behaviour),
            ..Default::default()
        })
    }
}

struct Bench {
    drafts: Arc<LawDrafts>,
    runner: Arc<Runner>,
    main: String,
    _guard: LauncherGuard,
    dir: tempfile::TempDir,
    _repo: tempfile::TempDir,
}
impl Bench {
    fn new() -> Self {
        isolated_home::set();
        let (repo, main) = repo();
        let part = |id: &str| json!({"id":id,"name":id,"caption":"Runs","purpose":"Runs the app.","holds":[],"paths":[format!("{id}.rs")],"tier":"core"});
        let map = json!({"version":2,"parts":[part("app"),part("db")],"actors":[],"links":[],"laws":[],"ignored":[]});
        fs::write(repo.path().join("system-map.json"), map.to_string()).unwrap();
        for file in ["app.rs", "db.rs"] {
            fs::write(repo.path().join(file), "").unwrap();
        }
        git(repo.path(), &["add", "app.rs", "db.rs"]);
        let dir = tempfile::tempdir().unwrap();
        let runner = Runner::new(Config {
            data: dir.path().join("data"),
            runs: dir.path().join("runs"),
            settings: dir.path().join("settings.json"),
            launcher: env!("CARGO_BIN_EXE_plotkeeper-run").into(),
            harness: Arc::new(Answers(dir.path().into())),
            runs_supported: true,
        });
        // Stop delivery of a result before the Law draft is told, independent of process speed.
        let root = dir.path().to_owned();
        runner.on_end(move |end| {
            let Ok(role) = fs::read_to_string(end.folder.join("role")) else {
                return;
            };
            let hold = root.join(format!("hold-{role}"));
            let until = Instant::now() + Duration::from_secs(45);
            while (hold.exists()
                || (end.folder.join("db-writer").exists() && root.join("hold-db-writer").exists()))
                && Instant::now() < until
            {
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let drafts = LawDrafts::new(dir.path().join("drafts"), &runner);
        Self {
            drafts,
            runner,
            main,
            _guard: LauncherGuard::new(dir.path().join("runs")),
            dir,
            _repo: repo,
        }
    }
    fn commit_map(&self) {
        git(Path::new(&self.main), &["add", "system-map.json"]);
        git(Path::new(&self.main), &["commit", "-qm", "Commit map"]);
    }

    fn pr_flow(&mut self) {
        let root = Path::new(&self.main);
        let origin = self.dir.path().join("origin.git");
        studio_test_support::bare(&origin, "main");
        git(root, &["remote", "add", "origin", origin.to_str().unwrap()]);
        git(root, &["config", "user.name", "Studio"]);
        git(root, &["config", "user.email", "studio@example.com"]);
        let gh = fake(
            self.dir.path(),
            "gh",
            &Behaviour {
                stdout: "https://github.com/someone/app/pull/7".into(),
                record: true,
                ..Default::default()
            },
        );
        let mut config = studio_server::map_draft::Config::in_data(self.dir.path());
        config.gh = Some(gh);
        self.drafts = studio_server::map_draft::MapDrafts::new(config, &self.runner)
            .law_drafts
            .clone();
    }
    fn view(&self) -> Value {
        serde_json::to_value(self.drafts.view(&self.main).unwrap()).unwrap()
    }
    fn wait(&self, predicate: impl Fn(&Value) -> bool) -> Value {
        let until = Instant::now() + Duration::from_secs(40);
        loop {
            let view = self.view();
            if predicate(&view) {
                return view;
            }
            assert!(Instant::now() < until, "fill did not finish: {view}");
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

#[test]
fn a_fill_publishes_the_laws_its_reviewer_checked() {
    let supported =
        json!({"id":"law:app-reads-twice/text","verdict":"supported","why":"Two reads."});
    let no_reason = json!({"id":"law:app-writes-once/text","verdict":"overreach","why":" "});
    for (name, review, state, kept, dropped) in [
        ("full answer after a denial", None, "ready", 2, 1),
        (
            "missing verdict",
            Some(json!({"items":[supported]}).to_string()),
            "ready",
            1,
            2,
        ),
        (
            "flag without a reason",
            Some(json!({"items":[no_reason,supported]}).to_string()),
            "ready",
            1,
            2,
        ),
        (
            "only a flag without a reason",
            Some(json!({"items":[no_reason]}).to_string()),
            "ready",
            0,
            3,
        ),
        (
            "no verdict",
            Some(json!({"items":[]}).to_string()),
            "failed",
            0,
            1,
        ),
        ("unreadable", Some("invalid JSON".into()), "failed", 0, 1),
    ] {
        let b = Bench::new();
        if let Some(review) = review {
            fs::write(b.dir.path().join("review-answer"), review).unwrap();
        } else {
            fs::write(b.dir.path().join("denied"), "").unwrap();
        }
        fs::write(b.dir.path().join("hold-reviewer"), "").unwrap();
        b.drafts.start(&b.main, "app").unwrap();
        let reviewing = b
            .wait(|v| b.dir.path().join("reviewer").exists() || v["fills"][0]["state"] == "failed");
        assert_eq!(reviewing["fills"][0]["state"], "running", "{name}");
        assert_eq!(reviewing["laws"], json!([]));
        fs::remove_file(b.dir.path().join("hold-reviewer")).unwrap();
        let view = b.wait(|v| v["fills"][0]["state"] != "running");
        assert_eq!(view["fills"][0]["state"], state, "{name}");
        assert_eq!(view["laws"].as_array().unwrap().len(), kept, "{name}");
        assert_eq!(view["dropped"], dropped, "{name}");
        if kept == 1 {
            assert_eq!(view["laws"][0]["id"], "app-reads-twice");
        }
        if kept == 2 {
            assert_eq!(view["laws"][0]["flag"], "overreach");
            assert_eq!(view["laws"][0]["why"], "It can retry.");
        }
        if state == "failed" {
            assert!(view["fills"][0]["why"].as_str().unwrap().contains("review"));
            b.wait(|_| b.runner.runs(&b.main).runs.is_empty());
            b.drafts.pick_up();
            assert_eq!(b.view()["fills"], view["fills"]);
        }
    }
}

#[test]
fn a_fill_replaces_its_parts_ended_fill_and_reports_a_cancelled_run() {
    let b = Bench::new();
    b.drafts.start(&b.main, "app").unwrap();
    let ready = b.wait(|v| v["fills"][0]["state"] == "ready");
    fs::write(b.dir.path().join("hold-writer"), "").unwrap();
    b.drafts.start(&b.main, "app").unwrap();
    let again = b.drafts.start(&b.main, "app");
    assert!(again.is_err(), "second fill started on a running part");
    assert!(again.unwrap_err().contains("already running"));
    b.drafts.start(&b.main, "db").unwrap();
    let both = b.view();
    assert_eq!(
        both["fills"].as_array().unwrap().len(),
        2,
        "one fill per part"
    );
    assert_ne!(both["fills"][0]["id"], ready["fills"][0]["id"]);
    assert_eq!(both["fills"][1]["part"], "db");
    let runs = b.runner.runs(&b.main).runs;
    b.runner.cancel(&runs.last().unwrap().id).unwrap();
    fs::remove_file(b.dir.path().join("hold-writer")).unwrap();
    let failed = b.wait(|v| v["fills"][1]["state"] == "failed");
    assert!(
        failed["fills"][1]["why"]
            .as_str()
            .unwrap()
            .contains("cancel")
    );
    assert_eq!(failed["laws"], ready["laws"]);
    b.wait(|v| v["fills"][0]["state"] == "ready");
    fs::write(b.dir.path().join("more"), "").unwrap();
    b.drafts.start(&b.main, "app").unwrap();
    let added = b.wait(|v| v["fills"][0]["state"] != "running");
    assert_eq!(
        added["laws"].as_array().unwrap().len(),
        4,
        "a later fill adds its own laws"
    );
    assert_eq!(added["fills"][1], failed["fills"][1]);
    assert_eq!(added["laws"][2]["id"], "app-writes-once-2");
    b.drafts
        .edit(&b.main, "app-writes-once-2", "Writes atomically.")
        .unwrap();
    let mut moved = Bench::new();
    moved.pr_flow();
    fs::write(moved.dir.path().join("hold-writer"), "").unwrap();
    moved.drafts.start(&moved.main, "app").unwrap();
    git(Path::new(&moved.main), &["add", "system-map.json"]);
    git(Path::new(&moved.main), &["commit", "-qm", "Commit the map"]);
    fs::remove_file(moved.dir.path().join("hold-writer")).unwrap();
    let stopped = moved.wait(|v| v["fills"][0]["state"] != "running");
    assert_eq!(
        stopped["fills"][0]["number"], 7,
        "map moved to default branch: {stopped}"
    );
    assert!(stopped["muted"].is_null());
    assert!(!moved.dir.path().join("reviewer").exists());
    assert_eq!(stopped["laws"], json!([]));
}

#[test]
fn edit_checks_only_the_replacement_sentence_and_decisions_survive_restart() {
    let mut b = Bench::new();
    b.drafts.start(&b.main, "app").unwrap();
    let ready = b.wait(|v| v["fills"][0]["state"] == "ready");
    let id = "app-writes-once";
    assert!(
        b.drafts.edit(&b.main, id, "Reads twice.").is_err(),
        "duplicate edit accepted"
    );
    assert!(b.drafts.edit(&b.main, id, " ").is_err());
    b.drafts.edit(&b.main, id, "Writes once.").unwrap();
    b.drafts.edit(&b.main, id, "Writes atomically.").unwrap();
    b.drafts.drop_law(&b.main, "app-reads-twice").unwrap();
    b.drafts = LawDrafts::new(b.dir.path().join("drafts"), &b.runner);
    let mut law = ready["laws"][0].clone();
    law["sentence"] = json!("Writes atomically.");
    assert_eq!(b.view()["laws"], json!([law]));
}

fn assert_back_a_law_reads_kept_sentence(b: &Bench) {
    // Back a law reads the default branch for every trust law.
    b.commit_map();
    let log = b.dir.path().join("events.jsonl");
    let refusal_runner = Runner::new(Config {
        runs_supported: false,
        ..Config::beside(&log)
    });
    let back = studio_server::back_a_law::LawRuns::new(
        refusal_runner,
        studio_server::back_a_law::Config::beside(&log),
    );
    let studio_server::back_a_law::Started::Refused { prompt, .. } =
        back.start(&b.main, "app-writes-once").unwrap()
    else {
        panic!("a run started")
    };
    assert!(prompt.contains("Writes once."));
}

#[test]
fn keep_writes_to_the_checkout_or_opens_a_pr_on_the_default_branch() {
    for case in [
        "moved to default branch",
        "unchanged",
        "target gone",
        "next fill after target gone",
        "symbolic link",
        "unreadable",
        "check fails",
    ] {
        let mut b = Bench::new();
        if case == "moved to default branch" {
            b.pr_flow();
        }
        b.drafts.start(&b.main, "app").unwrap();
        b.wait(|v| v["fills"][0]["state"] == "ready");
        let path = Path::new(&b.main).join("system-map.json");
        let before = fs::read_to_string(&path).unwrap();
        let saved = b.dir.path().join("original.json");
        match case {
            "moved to default branch" => b.commit_map(),
            "target gone" | "next fill after target gone" => {
                b.drafts.start(&b.main, "db").unwrap();
                b.wait(|view| view["fills"][1]["state"] == "ready");
                let mut map: Value = serde_json::from_str(&before).unwrap();
                map["parts"][0]["id"] = "renamed".into();
                fs::write(&path, map.to_string()).unwrap();
            }
            "symbolic link" => {
                fs::rename(&path, &saved).unwrap();
                std::os::unix::fs::symlink(&saved, &path).unwrap();
            }
            "unreadable" => fs::write(&path, "{").unwrap(),
            "check fails" => fs::write(Path::new(&b.main).join("unowned.rs"), "").unwrap(),
            _ => {}
        }
        let seen = fs::read_to_string(&path).unwrap();
        let id = (case == "unchanged").then_some("app-writes-once");
        let result = b.drafts.keep(&b.main, id);
        let after = fs::read_to_string(&path).unwrap();
        if case == "moved to default branch" {
            assert!(result.is_ok(), "Keep should open a draft PR: {result:?}");
            let opened = serde_json::to_value(result.unwrap()).unwrap();
            assert_eq!(opened["number"], 7);
            assert_eq!(opened["url"], "https://github.com/someone/app/pull/7");
            assert_eq!(b.view()["laws"], json!([]));
            assert_eq!(after, seen);
        } else if case == "unchanged" {
            result.unwrap();
            let map: Value = serde_json::from_str(&after).unwrap();
            assert_eq!(
                map["laws"][0],
                json!({"id":"app-writes-once","on":"app","text":"Writes once.","backing":"trust"}),
                "kept trust law"
            );
            assert_eq!(map["laws"].as_array().unwrap().len(), 1);
            assert_eq!(b.view()["laws"].as_array().unwrap().len(), 1);
            assert_eq!(b.view()["laws"][0]["id"], "app-reads-twice");
            assert_back_a_law_reads_kept_sentence(&b);
        } else if matches!(case, "target gone" | "next fill after target gone") {
            result.unwrap();
            assert_eq!(b.view()["gone"], 2);
            assert_eq!(b.view()["laws"], json!([]));
            let map: Value = serde_json::from_str(&after).unwrap();
            assert_eq!(map["parts"][0]["id"], "renamed");
            assert_eq!(map["laws"][0]["on"], "db");
            assert_eq!(map["laws"].as_array().unwrap().len(), 1);
            if case == "next fill after target gone" {
                fs::write(b.dir.path().join("hold-writer"), "").unwrap();
                b.drafts.start(&b.main, "db").unwrap();
                let next = b.view();
                fs::remove_file(b.dir.path().join("hold-writer")).unwrap();
                b.wait(|v| v["fills"][1]["state"] != "running");
                assert_eq!(
                    (&next["dropped"], &next["gone"]),
                    (&json!(0), &json!(0)),
                    "fresh fill counters"
                );
            }
        } else {
            assert!(result.is_err(), "{case}");
            assert_eq!(seen, after);
            assert_eq!(b.view()["laws"].as_array().unwrap().len(), 2);
            if case == "symbolic link" {
                assert!(path.is_symlink());
                assert_eq!(fs::read_to_string(saved).unwrap(), before);
            }
        }
        assert!(
            b.runner
                .runs(&b.main)
                .runs
                .iter()
                .all(|r| r.kind == studio_server::runner::Kind::LawDraft)
        );
    }
}

#[test]
fn pickup_settles_a_writer_whose_end_the_draft_missed() {
    let b = Bench::new();
    fs::write(b.dir.path().join("hold-writer"), "").unwrap();
    b.drafts.start(&b.main, "app").unwrap();
    let writer = b.view()["fills"][0]["id"].as_str().unwrap().to_owned();
    drop(b.drafts);
    fs::remove_file(b.dir.path().join("hold-writer")).unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while b.runner.outcome(&writer).is_none() {
        assert!(Instant::now() < until, "writer never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
    let drafts = LawDrafts::new(b.dir.path().join("drafts"), &b.runner);
    fs::write(b.dir.path().join("hold-reviewer"), "").unwrap();
    drafts.pick_up();
    let runs = b.runner.runs(&b.main).runs;
    assert_eq!(
        runs.len(),
        1,
        "pickup dismisses the saved writer and starts one reviewer"
    );
    assert_ne!(runs[0].id, writer);
    fs::remove_file(b.dir.path().join("hold-reviewer")).unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while !b.runner.runs(&b.main).runs.is_empty() {
        assert!(Instant::now() < until, "saved reviewer still listed");
        std::thread::sleep(Duration::from_millis(20));
    }
    drafts.pick_up();
    let ready = drafts.view(&b.main).unwrap();
    assert_eq!(ready.laws.len(), 2);
    assert!(matches!(
        ready.fills[0].state,
        studio_server::law_draft::State::Ready
    ));

    // The last writer has disappeared across a restart. Its sibling already saved its answer.
    let mut b = Bench::new();
    b.pr_flow();
    b.drafts.keep(&b.main, None).unwrap();
    let file = fs::read_dir(b.dir.path().join("law-drafts"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut draft: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    draft["fills"] = json!([
        {"view":{"id":"writer-app","part":"app","state":"running"},"map_hash":0,"batch":"both","run":null,
         "proposals":[{"id":"app-writes-once","target":"part:app","sentence":"Writes once.","files":["app.rs"],"flag":null,"why":null}]},
        {"view":{"id":"writer-db","part":"db","state":"running"},"map_hash":0,"batch":"both","run":"writer-db","proposals":[]}
    ]);
    fs::write(file, draft.to_string()).unwrap();
    b.commit_map();
    fake(
        b.dir.path(),
        "gh",
        &Behaviour {
            stdout: "https://github.com/someone/app/pull/7".into(),
            wait: Duration::from_secs(2),
            ..Default::default()
        },
    );
    b.drafts.pick_up();
    let reconciled = b.view();
    assert_eq!(
        reconciled["fills"][1]["state"], "failed",
        "missing run reconciled before serving"
    );
    assert!(
        reconciled["fills"][0]["number"].is_null(),
        "pickup waited for slow gh"
    );
    let view = b.wait(|v| v["fills"][0]["number"] == 7);
    assert_eq!(
        view["fills"][0]["number"], 7,
        "lost last writer should release its sibling’s laws"
    );
    assert_eq!(view["fills"][1]["state"], "failed");
}

#[test]
fn pickup_finishes_the_accept_handoff_on_either_side_of_the_fill_save() {
    for saved in [false, true] {
        let b = Bench::new();
        fs::write(b.dir.path().join("slow-writer"), "").unwrap();
        b.drafts.start(&b.main, "app").unwrap();
        let sheet = b.view()["fills"][0]["id"].clone();
        drop(b.drafts);

        // The checkout was written. Recreate the two disk states at the handoff to the runner.
        let store = b.dir.path().join("drafts");
        let file = fs::read_dir(&store)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let journal = store.join("interrupted.accept");
        let map = fs::read_to_string(Path::new(&b.main).join("system-map.json")).unwrap();
        fs::write(&journal, json!([b.main, map]).to_string()).unwrap();
        if saved {
            let mut draft: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            draft["accepted"] = json!(journal);
            draft["fills"].as_array_mut().unwrap().push(json!({
                "view":{"id":"unqueued", "part":"db", "state":"running"},
                "batch":"interrupted.accept", "map_hash":0, "run":"unqueued", "proposals":[]
            }));
            fs::write(file, draft.to_string()).unwrap();
        }
        let drafts = LawDrafts::new(store, &b.runner);
        drafts.pick_up();
        let fills = serde_json::to_value(drafts.view(&b.main).unwrap().fills).unwrap();
        assert_eq!(
            fills[0]["id"], sheet,
            "the sheet's running fill was replaced"
        );
        assert_eq!(fills[1]["state"], "running", "saved={saved}: {fills}");
        let runs = b.runner.runs(&b.main).runs.len();
        assert_eq!(
            runs, 2,
            "the pending group should join the queue exactly once"
        );
        drafts.pick_up();
        assert_eq!(b.runner.runs(&b.main).runs.len(), runs);
        fs::remove_file(b.dir.path().join("slow-writer")).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while !b.runner.runs(&b.main).runs.is_empty() {
            assert!(Instant::now() < until, "the recovered fill never settled");
            std::thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(drafts.view(&b.main).unwrap().laws.len(), 3);
    }
    for pending_deleted in [false, true] {
        let mut b = Bench::new();
        b.pr_flow();
        b.commit_map();
        let root = Path::new(&b.main);
        let path = root.join("system-map.json");
        let source = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let pending = studio_server::map::pending_file(&b.main).unwrap();
        if !pending_deleted {
            fs::create_dir_all(pending.parent().unwrap()).unwrap();
            fs::write(
                &pending,
                json!({"number":7,"map":source,"branch":"first-map/7"}).to_string(),
            )
            .unwrap();
        }
        let store = b.dir.path().join("law-drafts");
        fs::create_dir_all(&store).unwrap();
        let journal = store.join("merged.accept");
        fs::write(
            &journal,
            json!([b.main, source, [pending, git(root, &["rev-parse", "HEAD"])]]).to_string(),
        )
        .unwrap();
        b.drafts.pick_up();
        if pending_deleted {
            let opened = b.wait(|v| v["fills"][0]["number"] == 7);
            b.drafts.pick_up();
            assert_eq!(b.view()["fills"], opened["fills"]);
        } else {
            assert!(b.view()["fills"].as_array().unwrap().is_empty());
        }
        assert!(!journal.exists());
    }
}

#[test]
fn the_map_source_decides_where_the_fill_arrives() {
    for (case, allowed) in [
        ("default branch", true),
        ("checkout", true),
        ("pending", false),
        ("pending merged", true),
        ("merged before follow", false),
        ("closed", false),
    ] {
        let mut b = Bench::new();
        b.pr_flow();
        let root = Path::new(&b.main);
        let file = root.join("system-map.json");
        let pending = studio_server::map::pending_file(&b.main).unwrap();
        if matches!(
            case,
            "pending" | "pending merged" | "merged before follow" | "closed"
        ) {
            fs::create_dir_all(pending.parent().unwrap()).unwrap();
            fs::write(
                &pending,
                json!({"number":7,"branch":"first-map/7","closed":case=="closed",
                "map":fs::read_to_string(&file).unwrap()})
                .to_string(),
            )
            .unwrap();
        }
        if matches!(
            case,
            "default branch" | "pending merged" | "merged before follow"
        ) {
            git(root, &["add", "system-map.json"]);
            git(root, &["commit", "-qm", "Commit map"]);
            if case == "pending merged" {
                fs::remove_file(&pending).unwrap();
            }
        } else if case != "checkout" {
            fs::remove_file(&file).unwrap();
        }
        assert_eq!(b.view()["muted"].is_null(), allowed, "{case}");
        let start = b.drafts.start(&b.main, "app");
        assert_eq!(start.is_ok(), allowed, "{case}: {start:?}");
        if allowed {
            let view = b.wait(|v| v["fills"][0]["state"] != "running");
            if case == "checkout" {
                assert_eq!(view["laws"].as_array().unwrap().len(), 2);
            } else {
                assert_eq!(view["fills"][0]["number"], 7, "{case}: {view}");
                assert!(view["laws"].as_array().unwrap().is_empty());
            }
        }
    }
}

#[test]
fn a_part_only_in_pending_edits_is_muted_until_its_pr() {
    let b = Bench::new();
    let root = Path::new(&b.main);
    fs::create_dir(root.join("extra")).unwrap();
    fs::write(root.join("extra/code.rs"), "").unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "Map and loose code"]);
    let placed = studio_server::map_edits::map_edit(
        b.main.clone(),
        studio_server::map_scan::Edit::Home {
            files: vec!["extra/code.rs".into()],
            part: None,
        },
    )
    .unwrap();
    let part = &placed.created[0];
    let view = b.view();
    let reason = "Open the pending edits’ PR first.";
    assert_eq!(
        view["muted_parts"][part], reason,
        "part added by a pending edit"
    );
    assert!(view["muted"].is_null() && view["muted_parts"]["app"].is_null());
    assert_eq!(b.drafts.start(&b.main, part).unwrap_err(), reason);
    assert_eq!(b.view()["fills"], json!([]));
}

#[test]
fn groups_of_one_fill_keep_the_route_of_its_first_checked_answer() {
    let mut b = Bench::new();
    b.pr_flow();
    let store = b.dir.path().join("law-drafts");
    fs::create_dir_all(&store).unwrap();
    let root = Path::new(&b.main);
    let path = root.join("system-map.json");
    let mut map: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    map["parts"][1]["zone"] = "data".into();
    map["zones"] =
        json!([{"id":"data","name":"Data","caption":"Storage","purpose":"Stores records."}]);
    let source = map.to_string();
    fs::write(&path, &source).unwrap();
    fs::write(
        store.join("whole.accept"),
        json!([b.main, source]).to_string(),
    )
    .unwrap();
    let hold = b.dir.path().join("hold-db-writer");
    fs::write(&hold, "").unwrap();
    b.drafts.pick_up();
    b.wait(|v| v["laws"].as_array().unwrap().len() == 2);
    git(root, &["add", "system-map.json"]);
    git(root, &["commit", "-qm", "Merge map"]);
    fs::remove_file(hold).unwrap();
    let done = b.wait(|v| {
        v["fills"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["state"] != "running")
    });
    assert_eq!(
        done["laws"].as_array().unwrap().len(),
        3,
        "a fill split between checkout and PR"
    );
}

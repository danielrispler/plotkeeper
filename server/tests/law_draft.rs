// Unix only: the runner launches the harness in a sandbox on Unix.
#![cfg(unix)]

mod broken_checkout;
mod isolated_home;
use broken_checkout::Broken;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use studio_server::{
    law_draft::{LawDrafts, State},
    map_draft::MapDrafts,
    map_setup::Ticked,
    personal_map::{Which, map_show},
    runner::{Config, Harness, HarnessCommand, Plan, Runner},
};
use studio_test_support::{Behaviour, LauncherGuard, calls, fake, fake::fake_by_args, git, repo};

const GITHUB: &str = "https://github.com/someone/app.git";

struct Answers(PathBuf);
impl Harness for Answers {
    fn command(&self, plan: &Plan) -> Result<HarnessCommand, String> {
        if plan.kind == studio_server::runner::Kind::MapReview {
            // The law kept first, or one left when that was dropped.
            let kept = ["app-writes-once", "app-reads-twice", "db-skips"];
            let kept = kept.map(|law| format!("law:{law}/text"));
            assert!(kept.iter().any(|law| plan.prompt.contains(law)));
            assert!(!plan.folder.join(".git").exists());
            fs::write(self.0.join("pr-review"), plan.prompt).unwrap();
            let mut asked = (fs::OpenOptions::new().create(true).append(true))
                .open(self.0.join("pr-reviews"))
                .unwrap();
            asked.write_all(b"asked\n").unwrap();
            let until = Instant::now() + Duration::from_secs(45);
            while self.0.join("hold-review").exists() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
            return Ok(HarnessCommand {
                program: fake(
                    &self.0,
                    "review-pr",
                    &Behaviour {
                        stdout: json!({"result":json!({"items":[
                        {"id":"law:app-writes-once/text","verdict":"supported","why":"One write."},
                        {"id":"law:app-reads-twice/text","verdict":"supported","why":"Two reads."}
                    ]}).to_string()})
                        .to_string(),
                        ..Default::default()
                    },
                ),
                ..Default::default()
            });
        }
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
            // The writer runs until the test removes `slow-writer`, however long the machine takes.
            hold_while: (writer && self.0.join("slow-writer").exists()).then(|| self.0.join("slow-writer")),
            stdout: json!({"type":"result","subtype":"success","is_error":false,"permission_denials":denials,"result":answer}).to_string(),
            ..Default::default()
        };
        Ok(HarnessCommand {
            program: fake(&self.0, role, &behaviour),
            ..Default::default()
        })
    }
}

fn runner(dir: &Path) -> Arc<Runner> {
    Runner::new(Config {
        data: dir.join("data"),
        runs: dir.join("runs"),
        settings: dir.join("settings.json"),
        launcher: env!("CARGO_BIN_EXE_plotkeeper-run").into(),
        harness: Arc::new(Answers(dir.into())),
        runs_supported: true,
        file_tool_runs: false,
    })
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
        let runner = runner(dir.path());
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

    /// Where a Personal map is.
    fn place(&self) -> PathBuf {
        Path::new(&self.main).join(".git/plotkeeper/system-map.json")
    }
    /// The root's map copied into the Personal map's place.
    fn personal(&self) {
        let place = self.place();
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::copy(Path::new(&self.main).join("system-map.json"), place).unwrap();
    }

    fn pr_flow(&mut self) {
        let root = Path::new(&self.main);
        let origin = self.dir.path().join("origin.git");
        studio_test_support::bare(&origin, "main");
        // `origin` is spelled as a GitHub address, which git still reaches at the bare folder.
        let reached = format!("url.{}.insteadOf", origin.display());
        git(root, &["config", &reached, GITHUB]);
        git(root, &["remote", "add", "origin", GITHUB]);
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
        self.drafts = law_drafts(self.dir.path(), gh, &self.runner);
    }
    /// What `gh` answers from now on: `create` for `gh pr create` (it fails with none) and `listed` for `gh pr list`.
    fn gh(&self, create: Option<&str>, listed: &str) {
        let says = |stdout: &str, code| Behaviour {
            stdout: stdout.into(),
            code,
            record: true,
            ..Default::default()
        };
        fake_by_args(
            self.dir.path(),
            "gh",
            &says("", 0),
            &[
                (
                    &["--body-file", "-"],
                    says(create.unwrap_or_default(), i32::from(create.is_none())),
                ),
                (&[".[].url"], says(listed, 0)),
            ],
        );
    }
    /// PR 7's Map text review, as its store keeps it.
    fn kept_review(&self) -> String {
        let store = fs::read_dir(self.dir.path().join("map-reviews")).unwrap();
        let review = store.map(|project| project.unwrap().path().join("7.json"));
        fs::read_to_string(review.last().unwrap()).unwrap()
    }
    /// The bodies of the PRs `gh` was asked to open.
    fn bodies(&self) -> Vec<String> {
        calls(&self.dir.path().join("gh"))
            .into_iter()
            .filter(|call| call.args.starts_with(&["pr".into(), "create".into()]))
            .map(|call| call.stdin)
            .collect()
    }
    /// The one stored Law draft.
    fn stored(&self) -> PathBuf {
        let store = fs::read_dir(self.dir.path().join("law-drafts")).unwrap();
        let files: Vec<_> = store.map(|file| file.unwrap().path()).collect();
        assert_eq!(files.len(), 1, "{files:?}");
        files.into_iter().next().unwrap()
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

/// The Law drafts as a start of plotkeeper makes them over `dir`, with `gh`.
fn law_drafts(dir: &Path, gh: PathBuf, runner: &Arc<Runner>) -> Arc<LawDrafts> {
    let mut config = studio_server::map_draft::Config::in_data(dir);
    config.gh = Some(gh);
    let drafts = studio_server::map_draft::MapDrafts::new(config, runner);
    drafts.law_drafts.clone()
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
            assert_eq!(view["all_failed"], false, "one part's fill is no whole map");
            b.wait(|_| b.runner.runs(&b.main).runs.is_empty());
            b.drafts.pick_up();
            assert_eq!(b.view()["fills"], view["fills"]);
        }
    }
}

#[test]
fn a_fill_replaces_its_parts_ended_fill_and_reports_a_cancelled_run() {
    let b = Bench::new();
    let reviewing = b.dir.path().join("hold-reviewer");
    fs::write(&reviewing, "").unwrap();
    b.drafts.start(&b.main, "app").unwrap();
    b.wait(|v| v["dropped"] == 1);
    fs::write(b.dir.path().join("hold-writer"), "").unwrap();
    b.drafts.start(&b.main, "db").unwrap();
    assert_eq!(
        b.view()["dropped"],
        1,
        "a fill beside a running one keeps its count"
    );
    b.runner
        .cancel(&b.runner.runs(&b.main).runs.last().unwrap().id)
        .unwrap();
    fs::remove_file(reviewing).unwrap();
    b.wait(|v| v["fills"][1]["state"] == "failed");
    let ready = b.wait(|v| v["fills"][0]["state"] == "ready");
    b.drafts.start(&b.main, "app").unwrap();
    assert_eq!(
        b.view()["dropped"],
        1,
        "a fill beside undecided laws keeps their count"
    );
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
        stopped["laws"].as_array().unwrap().len(),
        2,
        "map moved to default branch: {stopped}"
    );
    assert!(stopped["muted"].is_null());
    assert!(!moved.dir.path().join("reviewer").exists());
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
    for refused in [" ", "Writes.\n\nFixes #12"] {
        assert!(b.drafts.edit(&b.main, id, refused).is_err(), "{refused:?}");
    }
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

/// The first law kept is in the map's text `after`, and the second still waits.
fn assert_joined_the_map(b: &Bench, after: &str, personal: bool) {
    let map: Value = serde_json::from_str(after).unwrap();
    let kept = json!({"id":"app-writes-once","on":"app","text":"Writes once.","backing":"trust"});
    assert_eq!(map["laws"], json!([kept]), "kept trust law");
    assert_eq!(ids(&b.view()), ["app-reads-twice"]);
    if personal {
        let git_sees = git(Path::new(&b.main), &["status", "--porcelain"]);
        assert_eq!(git_sees, "A  app.rs\nA  db.rs", "nothing at the root");
        assert_eq!(b.bodies(), [""; 0]);
    } else {
        assert_back_a_law_reads_kept_sentence(b);
    }
}

/// The PR body of both laws kept, the second one edited.
const KEPT_BODY: &str = "These laws are on trust.

- `part:app` — `Writes once.` (`app.rs`)
- `part:app` — `` Asks `@team` once, then fixes #12. `` (`app.rs`)";

#[test]
fn keep_writes_to_the_checkout_or_opens_a_pr_on_the_default_branch() {
    for case in [
        "moved to default branch",
        "unchanged",
        "Personal",
        "target gone",
        "symbolic link",
        "unreadable",
        "check fails",
    ] {
        let mut b = Bench::new();
        if case == "moved to default branch" || case == "Personal" {
            b.pr_flow();
        }
        let mut path = Path::new(&b.main).join("system-map.json");
        if case == "Personal" {
            b.personal();
            fs::remove_file(&path).unwrap();
            path = b.place();
        }
        b.drafts.start(&b.main, "app").unwrap();
        b.wait(|v| v["fills"][0]["state"] == "ready");
        let before = fs::read_to_string(&path).unwrap();
        let saved = b.dir.path().join("original.json");
        match case {
            "moved to default branch" => {
                b.commit_map();
                // The edit is checked against the files of the map's commit, whatever the checkout does since.
                git(Path::new(&b.main), &["rm", "-q", "--cached", "app.rs"]);
                let edited = "Asks `@team` once, then fixes #12.";
                b.drafts.edit(&b.main, "app-reads-twice", edited).unwrap();
            }
            "target gone" => {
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
        let one = case == "unchanged" || case == "Personal";
        let id = one.then_some("app-writes-once");
        let result = b.drafts.keep(&b.main, id);
        let after = fs::read_to_string(&path).unwrap();
        if case == "moved to default branch" {
            assert!(result.is_ok(), "Keep should open a draft PR: {result:?}");
            let opened = serde_json::to_value(result.unwrap()).unwrap();
            assert_eq!(opened["number"], 7);
            assert_eq!(opened["url"], "https://github.com/someone/app/pull/7");
            assert_eq!(b.bodies(), [KEPT_BODY]);
            assert_eq!(b.view()["laws"], json!([]));
            assert_eq!(after, seen);
            // Keep asks for the PR's review itself.
            assert!(b.kept_review().contains("\"asked\":true"));
            assert!(b.kept_review().contains("law:app-writes-once/text"));
        } else if one {
            assert!(result.unwrap().is_none(), "{case}");
            assert_joined_the_map(&b, &after, case == "Personal");
        } else if case == "target gone" {
            result.unwrap();
            assert_eq!(b.view()["gone"], 2);
            assert_eq!(b.view()["laws"], json!([]));
            let map: Value = serde_json::from_str(&after).unwrap();
            assert_eq!(map["parts"][0]["id"], "renamed");
            assert_eq!(map["laws"][0]["on"], "db");
            assert_eq!(map["laws"].as_array().unwrap().len(), 1);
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
        } else {
            assert!(result.is_err(), "{case}");
            assert_eq!(seen, after);
            assert_eq!(b.view()["laws"].as_array().unwrap().len(), 2);
            if case == "symbolic link" {
                assert!(path.is_symlink());
                assert_eq!(fs::read_to_string(saved).unwrap(), before);
            }
        }
        let runs = b.runner.runs(&b.main).runs;
        let reviews = runs
            .iter()
            .any(|r| r.kind != studio_server::runner::Kind::LawDraft);
        assert!(!reviews || case == "moved to default branch", "{case}");
    }
}

#[test]
fn laws_drafted_on_the_default_branch_wait_until_one_press_opens_their_pr() {
    let mut b = Bench::new();
    b.pr_flow();
    b.commit_map();
    b.gh(Some("https://github.com/someone/app/pull/7"), "");
    let gh = b.dir.path().join("gh");
    // `gh auth status` says whether a PR can open at all. Nothing else is asked, and nothing is pushed.
    let untouched = |when: &str| {
        let asked = calls(&gh).into_iter().map(|call| call.args.join(" "));
        let other: Vec<String> = asked.filter(|args| args != "auth status").collect();
        assert_eq!(other, [""; 0], "{when}");
        let origin = b.dir.path().join("origin.git");
        assert_eq!(git(&origin, &["branch", "--list"]), "", "{when}");
    };
    b.drafts.start(&b.main, "app").unwrap();
    let waiting = b.wait(|v| v["fills"][0]["state"] != "running");
    assert_eq!(waiting["fills"][0]["state"], "ready", "{waiting}");
    assert_eq!(ids(&waiting), ["app-writes-once", "app-reads-twice"]);
    untouched("the fill ended");

    // plotkeeper stops and starts between the fill and the press.
    b.drafts = law_drafts(b.dir.path(), gh.clone(), &b.runner);
    b.drafts.pick_up();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(b.view()["laws"], waiting["laws"]);
    untouched("a restart");

    b.gh(None, "");
    b.drafts.keep(&b.main, None).unwrap_err();
    assert_eq!(b.view()["laws"], waiting["laws"], "a failed press");
    b.gh(Some("https://github.com/someone/app/pull/7"), "");
    let opened = b.drafts.keep(&b.main, None).unwrap().unwrap();
    assert_eq!(opened.number, 7);
    let bodies = b.bodies();
    assert_eq!(bodies.len(), 2, "the failed press and the one that worked");
    for sentence in ["Writes once.", "Reads twice."] {
        assert!(bodies[1].contains(sentence), "{}", bodies[1]);
    }
    let done = b.view();
    assert_eq!(done["laws"], json!([]));
    assert_eq!(done["fills"][0]["number"], 7, "the sheet links to the PR");
    assert!(b.kept_review().contains("\"asked\":true"));
    b.wait(|_| {
        let runs = b.runner.runs(&b.main).runs;
        runs.iter().all(|run| run.outcome.is_some())
    });
    let reviews = fs::read_to_string(b.dir.path().join("pr-reviews")).unwrap();
    assert_eq!(reviews, "asked\n", "the PR's review is asked for once");
    assert!(!b.dir.path().join("reviewer").exists());
}

/// The laws of the map in `file`.
fn laws_in(file: &Path) -> Vec<String> {
    let map: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    let laws = map["laws"].as_array().unwrap().iter();
    laws.map(|law| law["text"].as_str().unwrap().to_owned())
        .collect()
}

/// The ids of a view's laws.
fn ids(view: &Value) -> Vec<String> {
    let laws = view["laws"].as_array().unwrap().iter();
    laws.map(|law| law["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_law_stays_with_the_map_it_was_drafted_on() {
    use Which::{Mine, Team};
    // Which map the laws are drafted on, and where the team's is.
    for (on, other, committed) in [
        (Mine, Team, true),
        (Team, Mine, true),
        (Mine, Team, false),
        (Team, Mine, false),
    ] {
        let row = format!("drafted on {on:?}, the team's committed: {committed}");
        let mut b = Bench::new();
        b.pr_flow();
        b.personal();
        if committed {
            b.commit_map();
        } else {
            // Beside a Personal map only a tracked one is the team's.
            git(Path::new(&b.main), &["add", "system-map.json"]);
        }
        let root = Path::new(&b.main).join("system-map.json");
        let (mine, team) = (b.place(), root.clone());
        let show = |which| map_show(&b.main, which).unwrap();
        let hold = b.dir.path().join("hold-writer");
        fs::write(&hold, "").unwrap();
        show(on);
        b.drafts.start(&b.main, "app").unwrap();
        // The user switches while the writer runs. The other map has the same part, with a fill of its own.
        show(other);
        assert_eq!(b.view()["fills"], json!([]), "{row}");
        b.drafts.start(&b.main, "db").unwrap();
        fs::remove_file(&hold).unwrap();
        let there = b.wait(|v| v["fills"][0]["state"] != "running");
        assert_eq!(there["fills"].as_array().unwrap().len(), 1, "{row}");
        assert_eq!(ids(&there), ["db-skips"], "{row}");
        assert_eq!(there["opens_pr"], other == Team && committed, "{row}");
        show(on);
        let here = b.wait(|v| v["fills"][0]["state"] != "running");
        assert_eq!(ids(&here), ["app-writes-once", "app-reads-twice"], "{row}");
        assert_eq!(here["opens_pr"], on == Team && committed, "{row}");

        // Keep all takes the laws of the map on screen alone.
        show(other);
        let opened = b.drafts.keep(&b.main, None).unwrap();
        assert_eq!(opened.is_some(), other == Team && committed, "{row}");
        assert_eq!(b.view()["laws"], json!([]), "{row}");
        // Keep on a page that still shows the law's own map, once the user switched in another tab.
        let kept = b.drafts.keep(&b.main, Some("app-writes-once")).unwrap();
        assert_eq!(kept.is_some(), on == Team && committed, "{row}");
        show(on);
        assert_eq!(ids(&b.view()), ["app-reads-twice"], "{row}");
        b.drafts
            .edit(&b.main, "app-reads-twice", "Reads three times.")
            .unwrap();
        b.drafts.keep(&b.main, None).unwrap();

        let laws = |which: Which| {
            if which == Mine || !committed {
                laws_in(if which == Mine { &mine } else { &team })
            } else {
                let bodies = b.bodies().into_iter();
                bodies
                    .flat_map(|body| {
                        let laws = body.lines().filter(|line| line.starts_with("- "));
                        laws.map(|law| law.split('`').nth(3).unwrap().to_owned())
                            .collect::<Vec<_>>()
                    })
                    .collect()
            }
        };
        assert_eq!(laws(on), ["Writes once.", "Reads three times."], "{row}");
        assert_eq!(laws(other), ["Skips."], "{row}");
        if committed {
            assert_eq!(laws_in(&root), [""; 0], "{row}: the checkout");
        }
    }
}

#[test]
fn laws_go_with_their_map_through_a_share_and_back() {
    let mut b = Bench::new();
    b.pr_flow();
    b.personal();
    let root = Path::new(&b.main).join("system-map.json");
    fs::remove_file(&root).unwrap();
    let config = || {
        let mut config = studio_server::map_draft::Config::in_data(b.dir.path());
        config.gh = Some(b.dir.path().join("gh"));
        config
    };
    let maps = MapDrafts::new(config(), &b.runner);
    b.drafts = maps.law_drafts.clone();
    b.drafts.start(&b.main, "db").unwrap();
    b.wait(|v| v["fills"][0]["state"] == "ready");
    // The map changes places while the writer of another part runs.
    let hold = b.dir.path().join("hold-writer");
    fs::write(&hold, "").unwrap();
    b.drafts.start(&b.main, "app").unwrap();
    let broken = Broken {
        at: "not removed",
        stops: false,
    };
    let failing = MapDrafts::with_checkout(config(), &b.runner, Box::new(broken));
    failing.share(&b.main, Ticked::default()).unwrap_err();
    assert_eq!(ids(&b.view()), ["db-skips"], "a failed share");
    maps.share(&b.main, Ticked::default()).unwrap();
    assert_eq!(ids(&b.view()), ["db-skips"]);
    fs::remove_file(&hold).unwrap();
    b.wait(|v| v["laws"].as_array().unwrap().len() == 3);
    b.drafts.keep(&b.main, Some("db-skips")).unwrap();
    assert_eq!(laws_in(&root), ["Skips."]);
    let shown = studio_server::map::read_shown(Path::new(&b.main));
    assert_eq!(shown.root_map, None, "the Keep wrote it");

    maps.unshare(&b.main).unwrap();
    assert_eq!(ids(&b.view()), ["app-writes-once", "app-reads-twice"]);
    b.drafts.keep(&b.main, None).unwrap();
    let kept = ["Skips.", "Writes once.", "Reads twice."];
    assert_eq!(laws_in(&b.place()), kept);
    assert!(!root.exists());
}

/// A checkout whose move waits, before it removes the original, until the test lets it go on.
struct Halting {
    reached: std::sync::mpsc::Sender<()>,
    go_on: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
}

impl studio_server::map_draft::CheckoutIo for Halting {
    fn remove(&self, path: &Path) -> std::io::Result<()> {
        self.reached.send(()).unwrap();
        self.go_on.lock().unwrap().recv().unwrap();
        fs::remove_file(path)
    }
}

#[test]
fn a_draft_laws_pressed_during_a_share_is_the_shared_maps() {
    let mut b = Bench::new();
    b.pr_flow();
    b.personal();
    fs::remove_file(Path::new(&b.main).join("system-map.json")).unwrap();
    let mut config = studio_server::map_draft::Config::in_data(b.dir.path());
    config.gh = Some(b.dir.path().join("gh"));
    let (reached, at_removal) = std::sync::mpsc::channel();
    let (go_on, wait) = std::sync::mpsc::channel();
    let halting = Halting {
        reached,
        go_on: wait.into(),
    };
    let maps = MapDrafts::with_checkout(config, &b.runner, Box::new(halting));
    b.drafts = maps.law_drafts.clone();
    std::thread::scope(|threads| {
        let shared = threads.spawn(|| maps.share(&b.main, Ticked::default()));
        at_removal.recv().unwrap();
        let started = threads.spawn(|| b.drafts.start(&b.main, "db"));
        // Long enough for the press to read what it reads without waiting.
        std::thread::sleep(Duration::from_millis(500));
        go_on.send(()).unwrap();
        shared.join().unwrap().unwrap();
        started.join().unwrap().unwrap();
    });
    assert_eq!(b.view()["fills"].as_array().unwrap().len(), 1);
    b.wait(|v| ids(v) == ["db-skips"]);
}

#[test]
fn a_switch_of_maps_while_draft_laws_asks_gh_drafts_for_neither() {
    let mut b = Bench::new();
    b.pr_flow();
    b.personal();
    b.commit_map();
    studio_server::personal_map::map_show(&b.main, Which::Team).unwrap();
    let held = b.dir.path().join("held");
    fs::write(&held, "").unwrap();
    let asks = Behaviour {
        record: true,
        hold_while: Some(held.clone()),
        ..Default::default()
    };
    let gh = fake(b.dir.path(), "gh", &asks);
    std::thread::scope(|threads| {
        let started = threads.spawn(|| b.drafts.start(&b.main, "app"));
        let end = Instant::now() + Duration::from_secs(40);
        while calls(&gh).is_empty() {
            assert!(Instant::now() < end, "gh was not asked");
            std::thread::sleep(Duration::from_millis(10));
        }
        studio_server::personal_map::map_show(&b.main, Which::Mine).unwrap();
        fs::remove_file(&held).unwrap();
        let refused = started.join().unwrap();
        assert!(refused.is_err(), "{refused:?}");
    });
    assert_eq!(b.view()["fills"], json!([]));
}

/// Rewrites the stored draft as version 0.13.0 does: without what it doesn't know.
fn rewritten_by_an_older_build(b: &Bench) {
    let file = b.stored();
    let mut draft: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for fill in draft["fills"].as_array_mut().unwrap() {
        fill.as_object_mut().unwrap().remove("map").unwrap();
        for law in fill["proposals"].as_array_mut().unwrap() {
            law.as_object_mut().unwrap().remove("drafted").unwrap();
        }
    }
    for law in draft["laws"].as_array_mut().unwrap() {
        law.as_object_mut().unwrap().remove("drafted").unwrap();
    }
    fs::write(file, draft.to_string()).unwrap();
}

#[test]
fn unmarked_laws_follow_their_map_out_of_the_root() {
    for (older, moved) in [(true, true), (true, false), (false, true), (false, false)] {
        let row = format!("by an older build: {older}, now the Personal map: {moved}");
        let mut b = Bench::new();
        b.pr_flow();
        b.drafts.start(&b.main, "app").unwrap();
        b.wait(|v| v["fills"][0]["state"] == "ready");
        if older {
            rewritten_by_an_older_build(&b);
        }
        // The untracked map at the root moves into its place, or goes to the team. The team has one in the end either way.
        if moved {
            b.personal();
        }
        b.commit_map();
        assert_eq!(
            ids(&b.view()),
            ["app-writes-once", "app-reads-twice"],
            "{row}"
        );
        let opened = b.drafts.keep(&b.main, None).unwrap();
        assert_eq!(opened.is_some(), !moved, "{row}");
        assert_eq!(b.bodies().len(), usize::from(!moved), "{row}");
        if moved {
            assert_eq!(
                laws_in(&b.place()),
                ["Writes once.", "Reads twice."],
                "{row}"
            );
        }
        let root = Path::new(&b.main).join("system-map.json");
        assert_eq!(laws_in(&root), [""; 0], "{row}");
    }
}

#[test]
fn the_frozen_law_draft_reads_with_the_map_of_each_law_and_fill() {
    let mut b = Bench::new();
    b.pr_flow();
    b.personal();
    b.commit_map();
    b.drafts.start(&b.main, "app").unwrap();
    b.wait(|v| v["fills"][0]["state"] == "ready");
    let frozen =
        include_str!("../../understanding/tests/fixtures/stored/law-draft-v1/law-draft.json");
    let mut kept: Value = serde_json::from_str(frozen).unwrap();
    kept["project"] = b.main.clone().into();
    fs::write(b.stored(), kept.to_string()).unwrap();
    for (which, laws, fill) in [
        // A failed delivery's laws are undecided again.
        (
            Which::Team,
            vec!["app-writes-once", "app-reads-twice"],
            json!("ready"),
        ),
        // One with no mark is of the Personal map.
        (
            Which::Mine,
            vec!["db-skips", "db-unmarked"],
            json!("failed"),
        ),
    ] {
        map_show(&b.main, which).unwrap();
        let view = b.view();
        assert_eq!(ids(&view), laws, "{which:?}");
        assert_eq!(view["fills"][0]["state"], fill, "{which:?}: {view}");
    }
    // Written again, it keeps every other field as it was.
    b.drafts.drop_law(&b.main, "db-skips").unwrap();
    kept["laws"].as_array_mut().unwrap().remove(2);
    let now: Value = serde_json::from_slice(&fs::read(b.stored()).unwrap()).unwrap();
    assert_eq!(now, kept);
}

#[test]
fn a_law_of_a_map_that_is_gone_joins_no_other() {
    for on in [Which::Mine, Which::Team] {
        let mut b = Bench::new();
        b.pr_flow();
        b.personal();
        git(Path::new(&b.main), &["add", "system-map.json"]);
        if on == Which::Mine {
            b.commit_map();
        }
        map_show(&b.main, on).unwrap();
        b.drafts.start(&b.main, "app").unwrap();
        b.wait(|v| v["fills"][0]["state"] == "ready");
        let root = Path::new(&b.main).join("system-map.json");
        let (gone, left) = match on {
            Which::Mine => (b.place(), root),
            Which::Team => (root, b.place()),
        };
        fs::remove_file(gone).unwrap();
        assert_eq!(b.view()["laws"], json!([]), "{on:?}");
        assert!(b.drafts.keep(&b.main, None).unwrap().is_none(), "{on:?}");
        let refused = b.drafts.keep(&b.main, Some("app-writes-once")).unwrap_err();
        assert!(
            refused.contains("is not there any more"),
            "{on:?}: {refused}"
        );
        assert_eq!(laws_in(&left), [""; 0], "{on:?}");
        assert_eq!(b.bodies(), [""; 0], "{on:?}");
    }
}

#[test]
fn an_older_builds_running_fill_of_the_default_branch_stays_the_teams() {
    let mut b = Bench::new();
    b.pr_flow();
    b.commit_map();
    let hold = b.dir.path().join("hold-writer");
    fs::write(&hold, "").unwrap();
    b.drafts.start(&b.main, "app").unwrap();
    rewritten_by_an_older_build(&b);
    // Beside it, a group that ended, whose laws that build held back for one PR.
    let file = b.stored();
    let mut draft: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let mut held = draft["fills"][0].clone();
    held["view"] = json!({"id":"writer-db","part":"db","state":"running"});
    held["run"] = Value::Null;
    held["proposals"] = json!([
        {"id":"db-skips","target":"part:db","sentence":"Skips.","files":["db.rs"],"flag":null,"why":null}
    ]);
    draft["fills"].as_array_mut().unwrap().push(held);
    fs::write(file, draft.to_string()).unwrap();
    b.personal();
    fs::remove_file(hold).unwrap();
    map_show(&b.main, Which::Team).unwrap();
    let team = b.wait(|v| v["fills"][0]["state"] != "running");
    assert_eq!(
        ids(&team),
        ["db-skips", "app-writes-once", "app-reads-twice"]
    );
    map_show(&b.main, Which::Mine).unwrap();
    assert_eq!(b.view()["laws"], json!([]));
    assert_eq!(b.view()["fills"], json!([]));
}

#[test]
fn a_failed_keep_leaves_its_laws_undecided_and_a_lost_pr_is_found_not_opened_again() {
    const WRITES: &str = "app-writes-once";
    const PR_7: &str = "https://github.com/someone/app/pull/7";
    /// A case: its name, what `gh pr list` then finds of the failed Keep's PR, what is done to its law meanwhile, what is kept
    /// next, the PR that says so, the laws left undecided and the PRs `gh` was asked for in all.
    type Case = (
        &'static str,
        &'static str,
        fn(&Bench),
        Option<&'static str>,
        u64,
        &'static [&'static str],
        usize,
    );
    let edit = |b: &Bench| {
        b.drafts
            .edit(&b.main, WRITES, "Writes atomically.")
            .unwrap();
    };
    let cases: [Case; 5] = [
        (
            "no PR, kept again",
            "",
            |_| {},
            Some(WRITES),
            8,
            &["app-reads-twice"],
            2,
        ),
        (
            "no PR, dropped and the rest kept",
            "",
            |b| b.drafts.drop_law(&b.main, WRITES).unwrap(),
            None,
            8,
            &[],
            2,
        ),
        (
            "lost PR, kept again",
            PR_7,
            |_| {},
            Some(WRITES),
            7,
            &["app-reads-twice"],
            1,
        ),
        ("lost PR, all kept", PR_7, |_| {}, None, 8, &[], 2),
        (
            "lost PR, its law edited and all kept",
            PR_7,
            edit,
            None,
            8,
            &[WRITES],
            2,
        ),
    ];
    for (name, listed, meanwhile, next, number, left, asked) in cases {
        let mut b = Bench::new();
        b.pr_flow();
        b.drafts.start(&b.main, "app").unwrap();
        b.wait(|v| v["fills"][0]["state"] == "ready");
        b.commit_map();
        b.gh(None, listed);
        assert!(b.drafts.keep(&b.main, Some(WRITES)).is_err(), "{name}");
        assert_eq!(b.view()["laws"].as_array().unwrap().len(), 2, "{name}");
        meanwhile(&b);
        b.gh(Some("https://github.com/someone/app/pull/8"), listed);
        let opened = b.drafts.keep(&b.main, next);
        let opened = opened.unwrap_or_else(|why| panic!("{name}: {why}"));
        assert_eq!(opened.map(|pr| pr.number), Some(number), "{name}");
        let view = b.view();
        let ids: Vec<&str> = view["laws"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|law| law["id"].as_str())
            .collect();
        assert_eq!(ids, left, "{name}");
        assert_eq!(b.bodies().len(), asked, "{name}");
        let origin = b.dir.path().join("origin.git");
        let pushed = git(&origin, &["branch", "--list", "law-draft/*"]);
        let expected = if listed.is_empty() { 1 } else { asked };
        assert_eq!(pushed.lines().count(), expected, "{name}: {pushed}");
    }
}

#[test]
fn a_start_opens_no_pr_for_a_failed_keep_and_one_in_flight_holds_its_laws() {
    let mut b = Bench::new();
    b.pr_flow();
    b.drafts.start(&b.main, "app").unwrap();
    b.wait(|v| v["fills"][0]["state"] == "ready");
    b.commit_map();
    b.gh(None, "");
    b.drafts.keep(&b.main, None).unwrap_err();
    b.gh(Some("https://github.com/someone/app/pull/8"), "");
    b.drafts.pick_up();
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        assert_eq!(b.bodies().len(), 1, "a start opened a failed Keep's PR");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(b.view()["laws"].as_array().unwrap().len(), 2);

    let record = Behaviour {
        record: true,
        ..Default::default()
    };
    let slow = Behaviour {
        stdout: "https://github.com/someone/app/pull/8".into(),
        wait: Duration::from_secs(2),
        ..Default::default()
    };
    fake_by_args(
        b.dir.path(),
        "gh",
        &record,
        &[(&["--body-file", "-"], slow)],
    );
    std::thread::scope(|scope| {
        let keeping = scope.spawn(|| b.drafts.keep(&b.main, None));
        b.wait(|_| b.bodies().len() == 2);
        assert!(
            b.drafts.drop_law(&b.main, "app-writes-once").is_err(),
            "a law on its way into a PR was dropped"
        );
        assert_eq!(
            keeping.join().unwrap().unwrap().map(|pr| pr.number),
            Some(8)
        );
    });
    assert_eq!(b.view()["laws"], json!([]));
}

#[test]
fn a_finished_run_keeps_its_answer_while_the_map_does_not_read() {
    for committed in [false, true] {
        let mut b = Bench::new();
        b.pr_flow();
        let path = Path::new(&b.main).join("system-map.json");
        let map = fs::read_to_string(&path).unwrap();
        if committed {
            b.commit_map();
        }
        let hold = b.dir.path().join("hold-writer");
        fs::write(&hold, "").unwrap();
        b.drafts.start(&b.main, "app").unwrap();
        fs::write(&path, "{").unwrap();
        if committed {
            b.commit_map();
        }
        fs::remove_file(hold).unwrap();
        let ended = b.wait(|v| v["fills"][0]["state"] != "running");
        let laws = ended["laws"].as_array().unwrap().len();
        assert_eq!(laws, 2, "the writer's or reviewer's answer: {ended}");
        if committed {
            // Its PR cannot be made from this map: the laws wait for one that reads.
            assert!(b.drafts.keep(&b.main, None).is_err());
            fs::write(&path, map).unwrap();
            b.commit_map();
            let opened = b.drafts.keep(&b.main, None).unwrap();
            assert_eq!(opened.map(|pr| pr.number), Some(7));
            assert_eq!(b.bodies().len(), 1);
        }
        assert_eq!(b.dir.path().join("reviewer").exists(), !committed);
    }
}

#[test]
fn a_delivery_an_older_build_queued_opens_its_pr_once() {
    let mut b = Bench::new();
    b.pr_flow();
    // Makes the stored file.
    b.drafts.keep(&b.main, None).unwrap();
    b.commit_map();
    let file = b.stored();
    let mut draft: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let law = |id: &str, target: &str, sentence: &str| json!({"id":id,"target":target,"sentence":sentence,"files":["app.rs"],"flag":null,"why":null});
    let head = git(Path::new(&b.main), &["rev-parse", "HEAD"]);
    // What version 0.13.0 leaves when it stops between the end of a fill on the default branch's map and its PR.
    draft["fills"] = json!([
        {"view":{"id":"writer-app","part":"app","state":"running"},"others":[],"batch":"writer-app","commit":head,"pr_route":true,
         "map_hash":0,"run":null,"proposals":[]}
    ]);
    draft["deliveries"] = json!([
        {"id":"writer-app","fills":["writer-app"],"attempted":null,"failed":false,"laws":[
            law("app-writes-once", "part:app", "Writes once."),
            law("app-reads-twice", "part:app", "Reads twice.")
        ]}
    ]);
    fs::write(&file, draft.to_string()).unwrap();
    let slow = Behaviour {
        stdout: "https://github.com/someone/app/pull/7".into(),
        wait: Duration::from_secs(2),
        record: true,
        ..Default::default()
    };
    let gh = fake(b.dir.path(), "gh", &slow);
    b.drafts.pick_up();
    let started = b.view();
    assert_eq!(
        started["fills"][0]["state"], "running",
        "the start waited for the PR: {started}"
    );
    let opened = b.wait(|v| v["fills"][0]["number"] == 7);
    assert_eq!(opened["laws"], json!([]));

    b.drafts = law_drafts(b.dir.path(), gh, &b.runner);
    b.drafts.pick_up();
    assert_eq!(
        b.drafts.keep(&b.main, None).unwrap().map(|pr| pr.number),
        None
    );
    let bodies = b.bodies();
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    assert!(bodies[0].contains("Writes once.") && bodies[0].contains("Reads twice."));
}

#[test]
fn draft_laws_spends_no_run_on_a_committed_map_whose_pr_cannot_open() {
    let gh = |b: &Bench, code| {
        let said = Behaviour {
            code,
            ..Default::default()
        };
        fake(b.dir.path(), "gh", &said);
    };
    /// A case: its name, what keeps a PR from opening, and a word of the reason.
    type Case<'a> = (&'a str, &'a dyn Fn(&Bench), &'a str);
    let cases: [Case; 4] = [
        (
            "no remote",
            &|b| drop(git(Path::new(&b.main), &["remote", "remove", "origin"])),
            "not on GitHub",
        ),
        (
            "not GitHub",
            &|b| {
                let url = ["remote", "set-url", "origin", "https://example.org/a/b.git"];
                git(Path::new(&b.main), &url);
            },
            "not on GitHub",
        ),
        (
            "no gh",
            &|b| fs::remove_file(b.dir.path().join("gh")).unwrap(),
            "was not found",
        ),
        ("logged out", &|b| gh(b, 1), "not logged in"),
    ];
    for (name, wrong, why) in cases {
        let mut b = Bench::new();
        b.pr_flow();
        wrong(&b);
        assert!(b.view()["muted"].is_null(), "{name}: the checkout's map");
        b.commit_map();
        let muted = b.view()["muted"].as_str().unwrap_or_default().to_owned();
        assert!(muted.contains(why), "{name}: {muted:?}");
        assert_eq!(b.drafts.start(&b.main, "app"), Err(muted), "{name}");

        // Nor after a merge: the handoff ends with no fill.
        let store = b.dir.path().join("law-drafts");
        fs::create_dir_all(&store).unwrap();
        let journal = store.join("merged.accept");
        let map = fs::read_to_string(Path::new(&b.main).join("system-map.json")).unwrap();
        let commit = git(Path::new(&b.main), &["rev-parse", "HEAD"]);
        let gone = b.dir.path().join("merged.pending.json");
        let accept = json!({"main":b.main,"source":map,"merged":[gone, commit]});
        fs::write(&journal, accept.to_string()).unwrap();
        b.drafts.pick_up();
        b.wait(|_| !journal.exists());
        assert_eq!(b.view()["fills"], json!([]), "{name}");
        assert!(b.runner.runs(&b.main).runs.is_empty(), "{name}");
    }
}

#[test]
fn a_reviewer_gets_its_writers_facts_through_the_check() {
    let b = Bench::new();
    fs::write(b.dir.path().join("hold-writer"), "").unwrap();
    fs::write(b.dir.path().join("hold-reviewer"), "").unwrap();
    b.drafts.start(&b.main, "app").unwrap();
    let writer = b.view()["fills"][0]["id"].as_str().unwrap().to_owned();
    // As a writer from before the check left them.
    let runs = b.dir.path().join("runs");
    let token = studio_test_support::made_up_token();
    fs::write(
        runs.join(&writer).join("group-facts.txt"),
        format!("app.rs {token}"),
    )
    .unwrap();
    fs::remove_file(b.dir.path().join("hold-writer")).unwrap();
    let started = || {
        let runs = b.runner.runs(&b.main).runs;
        runs.into_iter().map(|run| run.id).find(|id| *id != writer)
    };
    b.wait(|_| started().is_some());
    let reviewer = started().unwrap();
    let facts = fs::read_to_string(runs.join(reviewer).join("group-facts.txt")).unwrap();
    fs::remove_file(b.dir.path().join("hold-reviewer")).unwrap();
    assert_eq!(facts, "app.rs [secret removed]");
    b.wait(|v| v["fills"][0]["state"] == "ready");
}

#[test]
fn a_run_queued_before_the_check_shows_why_it_did_not_start_and_a_new_press_works() {
    let b = Bench::new();
    let runs = b.dir.path().join("runs");
    studio_test_support::pause_runs(&runs);
    b.runner.pick_up();
    b.drafts.start(&b.main, "app").unwrap();
    assert_eq!(studio_test_support::queue_before_the_check(&runs), 1);
    b.runner.pick_up();
    b.drafts.pick_up();
    let fill = &b.view()["fills"][0];
    assert_eq!(fill["state"], "failed");
    assert_eq!(
        fill["why"],
        "Not started: asked for before the update. Press again."
    );
    b.runner.resume();
    b.drafts.start(&b.main, "app").unwrap();
    b.wait(|v| v["fills"][0]["state"] == "ready");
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
    assert!(matches!(ready.fills[0].state, State::Ready));

    // The last writer has disappeared across a restart. Its sibling saved its answer in an older build, which held it back for one PR.
    let mut b = Bench::new();
    b.pr_flow();
    b.drafts.keep(&b.main, None).unwrap();
    let file = b.stored();
    let mut draft: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    draft["fills"] = json!([
        {"view":{"id":"writer-app","part":"app","state":"running"},"map_hash":0,"batch":"both","run":null,
         "proposals":[{"id":"app-writes-once","target":"part:app","sentence":"Writes once.","files":["app.rs"],"flag":null,"why":null}]},
        {"view":{"id":"writer-db","part":"db","state":"running"},"map_hash":0,"batch":"both","run":"writer-db","proposals":[]}
    ]);
    fs::write(file, draft.to_string()).unwrap();
    b.commit_map();
    b.drafts.pick_up();
    let reconciled = b.view();
    assert_eq!(
        reconciled["fills"][1]["state"], "failed",
        "missing run reconciled before serving"
    );
    assert_eq!(reconciled["fills"][0]["state"], "ready");
    assert_eq!(
        reconciled["laws"][0]["id"], "app-writes-once",
        "the sibling’s laws wait for a press: {reconciled}"
    );
    assert_eq!(b.bodies(), [""; 0]);
}

#[test]
fn only_a_failed_write_during_law_draft_pickup_is_a_save_error() {
    use std::{os::unix::fs::PermissionsExt, sync::mpsc};

    struct Page(mpsc::Sender<Value>);
    impl studio_server::Sink for Page {
        fn emit(&self, name: &str, payload: Value) {
            if name == "server-error" {
                self.0.send(payload).unwrap();
            }
        }
        fn focused(&self) -> bool {
            false
        }
        fn replayed(&self) {}
    }
    let (send, errors) = mpsc::channel();
    log::set_logger(&studio_server::LOGGER).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    studio_server::LOGGER.send_errors_to(Arc::new(Page(send)));

    let b = Bench::new();
    let store = b.dir.path().join("drafts");
    fs::create_dir_all(&store).unwrap();
    let journal = store.join("interrupted.accept");
    let map = fs::read_to_string(Path::new(&b.main).join("system-map.json")).unwrap();
    for (contents, save) in [
        ("broken".to_owned(), false),
        (json!({"main": b.main, "source": map}).to_string(), true),
    ] {
        fs::write(&journal, contents).unwrap();
        // Both errors have the same context. The second journal reads, but its draft cannot be saved.
        fs::set_permissions(&store, fs::Permissions::from_mode(0o500)).unwrap();
        // A privileged user can still write here and would start a real fill.
        if save && tempfile::tempfile_in(&store).is_ok() {
            fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
            continue;
        }
        b.drafts.pick_up();
        let event = errors.recv_timeout(Duration::from_secs(10));
        fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
        let event = event.unwrap();
        assert!(
            event["message"]
                .as_str()
                .unwrap()
                .starts_with("accepted map law draft:"),
            "{event}"
        );
        assert_eq!(event["save"], save, "{event}");
    }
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
        let accept = json!({"main":b.main,"source":map});
        fs::write(&journal, accept.to_string()).unwrap();
        if saved {
            let mut draft: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            draft["accepted"] = json!(journal);
            draft["fills"].as_array_mut().unwrap().push(json!({
                "view":{"id":"unqueued", "part":"db", "state":"running"},
                "batch":"interrupted.accept", "map_hash":0, "run":"unqueued", "proposals":[]
            }));
            // A group of the same handoff whose run ended, was recorded and went.
            draft["fills"].as_array_mut().unwrap().push(json!({
                "view":{"id":"recorded", "part":"old", "state":"running"},
                "batch":"interrupted.accept", "map_hash":0, "run":"recorded", "proposals":[]
            }));
            let line = json!({"at":1, "id":"recorded", "kind":"law-draft", "project":b.main, "outcome":"done"});
            fs::create_dir_all(b.dir.path().join("data")).unwrap();
            fs::write(
                b.dir.path().join("data/background-runs.jsonl"),
                format!("{line}\n"),
            )
            .unwrap();
            fs::write(file, draft.to_string()).unwrap();
        }
        let drafts = LawDrafts::new(store, &b.runner);
        drafts.pick_up();
        let until = Instant::now() + Duration::from_secs(20);
        while journal.exists() {
            assert!(Instant::now() < until, "the handoff never ended");
            std::thread::sleep(Duration::from_millis(10));
        }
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
        while saved
            && !matches!(
                drafts.view(&b.main).unwrap().fills[2].state,
                State::Failed { .. }
            )
        {
            assert!(Instant::now() < until, "a lost run still reads as running");
            std::thread::sleep(Duration::from_millis(10));
        }
        drafts.pick_up();
        assert_eq!(b.runner.runs(&b.main).runs.len(), runs);
        fs::remove_file(b.dir.path().join("slow-writer")).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while !b.runner.runs(&b.main).runs.is_empty() {
            assert!(Instant::now() < until, "the recovered fill never settled");
            std::thread::sleep(Duration::from_millis(25));
        }
        let view = serde_json::to_value(drafts.view(&b.main).unwrap()).unwrap();
        assert_eq!(view["laws"].as_array().unwrap().len(), 3);
    }
}

#[test]
fn pickup_starts_a_merged_maps_fill_once_its_pending_file_is_gone() {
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
            json!({"main":b.main,"source":source,"merged":[pending, git(root, &["rev-parse", "HEAD"])]})
                .to_string(),
        )
        .unwrap();
        b.drafts.pick_up();
        if pending_deleted {
            let waiting = b.wait(|v| v["laws"].as_array().unwrap().len() == 3);
            b.drafts.pick_up();
            assert_eq!(b.view()["fills"], waiting["fills"]);
        }
        b.wait(|_| !journal.exists());
        if !pending_deleted {
            assert!(b.view()["fills"].as_array().unwrap().is_empty());
        }
    }
}

// @law: law-pr-review
#[test]
fn the_law_pr_requests_only_its_own_review_whatever_the_answer_on_automatic_briefs() {
    // A case: `prBriefs` in `settings.json`, and whether the project's clone follows one branch. The first two are an "on": the review is
    // asked for all the same, so an "off" before its turn does not drop it.
    type Briefs = fn(&str) -> Value;
    let cases: [(Briefs, bool); 6] = [
        (|_| json!({"auto":true}), false),
        (|main| json!({"auto":false,"projects":{main:true}}), false),
        (|_| json!({"auto":false}), false),
        (|_| json!({"auto":false}), true),
        (|main| json!({"auto":true,"projects":{main:false}}), false),
        // Not asked.
        (|_| json!({"projects":{"/somewhere/else":true}}), false),
    ];
    for (briefs, single_branch) in cases {
        let mut b = Bench::new();
        let briefs = briefs(&b.main);
        b.pr_flow();
        b.commit_map();
        if single_branch {
            git(
                Path::new(&b.main),
                &[
                    "config",
                    "remote.origin.fetch",
                    "+refs/heads/main:refs/remotes/origin/main",
                ],
            );
        }
        let data = studio_hook::data_dir(&std::env::home_dir().unwrap());
        fs::create_dir_all(&data).unwrap();
        fs::write(
            data.join("settings.json"),
            json!({ "prBriefs": briefs }).to_string(),
        )
        .unwrap();
        b.drafts.start(&b.main, "app").unwrap();
        b.wait(|v| v["fills"][0]["state"] == "ready");
        assert!(!b.dir.path().join("map-reviews").exists());
        let hold_pr = b.dir.path().join("hold-pr");
        let hold_review = b.dir.path().join("hold-review");
        fs::write(&hold_pr, "").unwrap();
        fs::write(&hold_review, "").unwrap();
        let opens = Behaviour {
            stdout: "https://github.com/someone/app/pull/7".into(),
            hold_while: Some(hold_pr.clone()),
            ..Default::default()
        };
        fake_by_args(
            b.dir.path(),
            "gh",
            &Behaviour::default(),
            &[(&["--body-file", "-"], opens)],
        );
        let view = std::thread::scope(|scope| {
            let press = scope.spawn(|| b.drafts.keep(&b.main, None));
            let origin = b.dir.path().join("origin.git");
            let pushed = || {
                git(
                    &origin,
                    &["for-each-ref", "--format=%(refname)", "refs/heads"],
                )
            };
            b.wait(|_| !pushed().is_empty());
            // The local bare origin exposes GitHub's pull ref once the branch arrived.
            git(
                &origin,
                &["symbolic-ref", "refs/pull/7/head", pushed().trim()],
            );
            fs::remove_file(hold_pr).unwrap();
            // While the review request is still blocked, the fill already shows its PR.
            b.wait(|_| b.dir.path().join("pr-review").exists());
            let view = b.view();
            fs::remove_file(hold_review).unwrap();
            assert_eq!(press.join().unwrap().unwrap().map(|pr| pr.number), Some(7));
            view
        });
        let prompt = fs::read_to_string(b.dir.path().join("pr-review")).unwrap();
        assert!(prompt.contains("law:app-writes-once/text"), "{prompt}");
        assert_eq!(
            (
                &view["fills"][0]["number"],
                b.kept_review().contains("\"asked\":true"),
                b.dir.path().join("reviewer").exists(),
                data.join("pr-briefs").exists(),
            ),
            (&json!(7), true, false, false),
            "{briefs}, single_branch={single_branch}"
        );
    }
}

#[test]
fn the_map_source_decides_where_the_fill_arrives() {
    // First map's PR file (none, or one that says the PR is open or closed), where a map is, and whether laws may be drafted.
    for (case, pr, map, allowed) in [
        ("default branch", None, "committed", true),
        ("checkout", None, "checkout", true),
        ("pending", Some("open"), "none", false),
        ("pending, then saved", Some("open"), "checkout", false),
        ("merged before follow", Some("open"), "committed", false),
        ("pending merged", Some("followed"), "committed", true),
        ("closed", Some("closed"), "none", false),
        ("closed, then saved", Some("closed"), "checkout", true),
        ("closed, then committed", Some("closed"), "committed", true),
    ] {
        let mut b = Bench::new();
        b.pr_flow();
        let file = Path::new(&b.main).join("system-map.json");
        let pending = studio_server::map::pending_file(&b.main).unwrap();
        if let Some(pr) = pr {
            fs::create_dir_all(pending.parent().unwrap()).unwrap();
            fs::write(
                &pending,
                json!({"number":7,"branch":"first-map/7","closed":pr=="closed",
                "map":fs::read_to_string(&file).unwrap()})
                .to_string(),
            )
            .unwrap();
        }
        match map {
            "committed" => b.commit_map(),
            "none" => fs::remove_file(&file).unwrap(),
            _ => {}
        }
        if pr == Some("followed") {
            fs::remove_file(&pending).unwrap();
        }
        assert_eq!(b.view()["muted"].is_null(), allowed, "{case}");
        let start = b.drafts.start(&b.main, "app");
        assert_eq!(start.is_ok(), allowed, "{case}: {start:?}");
        if allowed {
            let view = b.wait(|v| v["fills"][0]["state"] != "running");
            assert_eq!(view["laws"].as_array().unwrap().len(), 2, "{case}: {view}");
            let opened = b.drafts.keep(&b.main, None).unwrap();
            let number = (map != "checkout").then_some(7);
            assert_eq!(opened.map(|pr| pr.number), number, "{case}");
            assert_eq!(b.view()["laws"], json!([]), "{case}");
        }
    }
}

#[test]
fn a_part_only_in_pending_edits_is_muted_until_its_pr() {
    let mut b = Bench::new();
    b.pr_flow();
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
        json!({"main":b.main,"source":source}).to_string(),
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

#[test]
fn a_group_that_cannot_start_after_a_restart_releases_its_siblings_laws() {
    let mut b = Bench::new();
    b.pr_flow();
    b.drafts.keep(&b.main, None).unwrap();
    b.commit_map();
    let store = b.dir.path().join("law-drafts");
    let file = fs::read_dir(&store)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let root = Path::new(&b.main);
    let source = fs::read_to_string(root.join("system-map.json")).unwrap();
    let journal = store.join("cut.accept");
    let head = git(root, &["rev-parse", "HEAD"]);
    let accept = json!({"main":b.main,"source":source,"merged":[store.join("gone"), head]});
    fs::write(&journal, accept.to_string()).unwrap();
    let mut draft: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    draft["accepted"] = json!(journal);
    draft["fills"] = json!([
        {"view":{"id":"writer-app","part":"app","state":"running"},"map_hash":0,"batch":"cut.accept","run":null,
         "proposals":[{"id":"app-writes-once","target":"part:app","sentence":"Writes once.","files":["app.rs"],"flag":null,"why":null}]},
        {"view":{"id":"unqueued","part":"db","state":"running"},"map_hash":0,"batch":"cut.accept","run":"unqueued","proposals":[]}
    ]);
    fs::write(&file, draft.to_string()).unwrap();
    // A file where the runs' folder goes: no run folder can be made.
    let runs = b.dir.path().join("runs");
    fs::remove_dir_all(&runs).ok();
    fs::write(&runs, "").unwrap();
    b.drafts.pick_up();
    let view = b.wait(|v| v["fills"][0]["state"] != "running");
    assert_eq!(view["laws"].as_array().unwrap().len(), 1, "{view}");
    let view = b.wait(|v| v["fills"][1]["state"] != "running");
    assert_eq!(view["fills"][1]["state"], "failed");

    // The reason of a whole map's failure goes once one of its parts was drafted again.
    let mut draft: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    draft["fills"][0]["view"] =
        json!({"id":"writer-app","part":"app","state":"failed","why":"Stopped"});
    fs::write(&file, draft.to_string()).unwrap();
    assert_eq!(b.view()["all_failed"], true);
    draft["fills"][0]["batch"] = json!("again");
    draft["fills"][0]["view"] = json!({"id":"again","part":"app","state":"ready"});
    fs::write(&file, draft.to_string()).unwrap();
    assert_eq!(b.view()["all_failed"], false);
}

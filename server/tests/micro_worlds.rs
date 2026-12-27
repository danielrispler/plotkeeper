//! Micro-worlds (spec danielrispler/plotkeeper#378, ticket #399) with the runner's real launcher, a fake harness that writes the
//! page a run would, and the fake dsh-visual (`fake-dsh-visual/`) as the host check's scripts. No test runs `claude` or Chrome.
//! They run on every platform (#1298): the host checks need `python` on Windows, `python3` elsewhere, and `node`.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use studio_server::micro_worlds::{CSP, Explored, MicroWorlds, Phase, Subject, Topic, flow_topic};
use studio_server::runner::{Config, Harness, HarnessCommand, Plan, Runner};
use studio_test_support::{Behaviour, LauncherGuard, fake::fake_writing, git};

/// What a run's harness does.
enum Run<'a> {
    /// Writes this page as the run's template: the Rust fake.
    Writes(&'a str),
    /// `sh -c <script>` in the run's working folder, with the run's prompt in `PROMPT`.
    // Unix only: a shell script, for the run that decides by its prompt.
    #[cfg(unix)]
    Script(String),
}

/// The fake harness: the Rust fake at the path, whatever the plan.
struct Fake(PathBuf);

impl Harness for Fake {
    fn command(&self, _: &Plan) -> Result<HarnessCommand, String> {
        Ok(HarnessCommand {
            program: self.0.clone(),
            ..HarnessCommand::default()
        })
    }
}

/// The fake harness of a [`Run::Script`].
#[cfg(unix)]
struct Script(String);

#[cfg(unix)]
impl Harness for Script {
    fn command(&self, plan: &Plan) -> Result<HarnessCommand, String> {
        Ok(HarnessCommand {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), self.0.clone()],
            env: [("PROMPT".to_string(), plan.prompt.to_string())].into(),
            ..HarnessCommand::default()
        })
    }
}

/// A script that writes `page` as the run's template.
#[cfg(unix)]
fn writes(page: &str) -> String {
    let quoted = page.replace('\'', r"'\''");
    format!("printf '%s' '{quoted}' > .micro-world/template.html")
}

/// The harness's result, costing $0.20.
#[cfg(unix)]
const COSTS: &str = r#"echo '{"type":"result","subtype":"success","is_error":false,"result":"Built.","total_cost_usd":0.2}'"#;

// "“”" and "␣" hold bytes cp1252 leaves undefined (`0x9D`, `0x90`): Windows' default for Python's `read_text` fails on them (#1391).
const GOOD: &str =
    "<!doctype html><title>World</title><p>the turn's journey</p><p>a “quoted” ␣ space</p>";
const BAD: &str = "<!doctype html><p>VERIFY-FAIL</p>";

const MAP: &str = r#"{
  "version": 1,
  "parts": [
    { "id": "core", "name": "Core", "caption": "Turns events into state", "description": "Plain logic.", "tier": "core", "paths": ["core/"] },
    { "id": "server", "name": "Server", "caption": "Serves the page", "description": "The shell.", "tier": "core", "paths": ["server/"] },
    { "id": "ui", "name": "Page", "caption": "Draws the map", "description": "The page.", "tier": "interface", "paths": ["ui/"] }
  ],
  "actors": [{ "id": "daniel", "name": "Daniel" }],
  "links": [
    { "id": "core-server", "from": "core", "to": "server" },
    { "id": "server-ui", "from": "server", "to": "ui" },
    { "id": "daniel-ui", "from": "daniel", "to": "ui" }
  ],
  "laws": [{ "id": "one-writer", "on": "core", "backing": "trust", "text": "Only core writes the state." }],
  "flows": [
    { "id": "turn", "name": "A turn", "hops": [
      { "link": "core-server", "text": "Core sees the turn end." },
      { "link": "server-ui", "text": "The server tells the page." }
    ] },
    { "id": "look", "name": "A look", "hops": [{ "link": "daniel-ui", "text": "Daniel opens the page." }] }
  ]
}"#;

struct Bench {
    runner: Arc<Runner>,
    worlds: Arc<MicroWorlds>,
    changes: mpsc::Receiver<String>,
    repo: PathBuf,
    /// Stops the launchers the test left running. Declared after the runner, so it drops once nothing can start another,
    /// and before `dir`, so it drops while their folders are still there.
    _guard: LauncherGuard,
    dir: tempfile::TempDir,
}

/// Commits `file` with `text` in the bench's repository: the new commit.
fn commit(repo: &Path, file: &str, text: &str) -> String {
    let path = repo.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", file]);
    git(repo, &["rev-parse", "HEAD"])
}

/// The fake dsh-visual `scripts/` folder, with its playwright-core where Node finds it.
fn fake_scripts(dir: &Path) -> PathBuf {
    let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake-dsh-visual");
    let scripts = dir.join("dsh-visual/scripts");
    let modules = scripts.join("node_modules/playwright-core");
    fs::create_dir_all(&modules).unwrap();
    for name in ["build.py", "verify.mjs"] {
        fs::copy(fake.join(name), scripts.join(name)).unwrap();
    }
    for name in ["index.js", "index.mjs", "package.json"] {
        fs::copy(fake.join("playwright-core").join(name), modules.join(name)).unwrap();
    }
    scripts
}

/// A bench whose harness does `run`, with `microWorlds.dshVisual` set to the fake when `dsh` holds.
fn bench(run: Run, dsh: bool) -> Bench {
    bench_on(run, dsh, true)
}

/// [`bench`] with Claude Code's OS sandbox there or not; without it, the gate's file-tool switch is on, as on native Windows.
fn bench_on(run: Run, dsh: bool, sandbox: bool) -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let scripts = fake_scripts(dir.path());
    let settings = if dsh {
        serde_json::json!({ "microWorlds": { "dshVisual": scripts } })
    } else {
        serde_json::json!({})
    };
    fs::write(data.join("settings.json"), settings.to_string()).unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    commit(&repo, "system-map.json", MAP);
    commit(&repo, "core/lib.rs", "fn turn() {}\n");
    let harness: Arc<dyn Harness> = match run {
        Run::Writes(page) => Arc::new(Fake(fake_writing(
            dir.path(),
            "harness",
            &Behaviour::default(),
            ".micro-world/template.html",
            page,
        ))),
        #[cfg(unix)]
        Run::Script(script) => Arc::new(Script(script)),
    };
    let runner = Runner::new(Config {
        data: data.clone(),
        runs: dir.path().join("runs"),
        settings: data.join("settings.json"),
        launcher: env!("CARGO_BIN_EXE_plotkeeper-run").into(),
        runs_supported: sandbox,
        file_tool_runs: !sandbox,
        harness,
    });
    let worlds = MicroWorlds::new(
        data.join("micro-worlds"),
        data.join("settings.json"),
        &runner,
    );
    let (tell, changes) = mpsc::channel();
    worlds.on_change(move |project| drop(tell.send(project.to_string())));
    let told = Arc::downgrade(&worlds);
    runner.on_change(move |project| {
        if let Some(worlds) = told.upgrade() {
            worlds.runs_changed(project);
        }
    });
    runner.pick_up();
    Bench {
        _guard: LauncherGuard::new(dir.path().join("runs")),
        dir,
        runner,
        worlds,
        changes,
        repo,
    }
}

impl Bench {
    /// As the page asks for it: `C:/…` on Windows, where the settings' folders are read so too.
    fn project(&self) -> String {
        studio_core::paths::read(&self.repo.to_string_lossy(), cfg!(windows)).into_owned()
    }

    fn head(&self) -> String {
        git(&self.repo, &["rev-parse", "HEAD"])
    }

    fn turn(&self) -> Topic {
        flow_topic(MAP, "turn").unwrap()
    }

    fn explore(&self) -> Explored {
        self.worlds
            .explore(&self.project(), self.turn(), &self.head())
    }

    /// Waits, on the micro-worlds' own change notices, until the world of `key` is no longer building.
    fn settled(&self, key: &str) -> studio_server::micro_worlds::View {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let state =
                self.worlds
                    .state(&self.project(), Some(&self.head()), &self.runner.costs());
            if let Some(view) = state.worlds.get(key)
                && view.phase != Phase::Building
            {
                return view.clone();
            }
            let left = deadline.saturating_duration_since(Instant::now());
            self.changes
                .recv_timeout(left)
                .expect("the micro-world never settled");
        }
    }
}

#[test]
fn a_flows_topic_holds_only_map_text_its_parts_and_their_paths() {
    let topic = flow_topic(MAP, "turn").unwrap();
    assert_eq!(topic.key, "flow:turn");
    assert_eq!(topic.name, "A turn");
    // The parts the hops run through, in order; an actor is no part.
    assert_eq!(topic.parts, ["core", "server", "ui"]);
    assert_eq!(topic.paths, ["core/", "server/", "ui/"]);
    for words in [
        "Core sees the turn end.",
        "The server tells the page.",
        "Only core writes the state.",
        "Turns events into state",
    ] {
        assert!(topic.text.contains(words), "{words} in {}", topic.text);
    }
    assert!(flow_topic(MAP, "nowhere").is_none());
    assert_eq!(Subject::Flow { id: "turn".into() }.key(), "flow:turn");
}

#[test]
fn a_flows_first_hop_run_backwards_is_told_and_ordered_the_way_it_runs() {
    let map = MAP
        .replace(
            r#"{ "id": "core-server", "from": "core", "to": "server" }"#,
            r#"{ "id": "server-core", "from": "server", "to": "core" }"#,
        )
        .replace(r#"{ "link": "core-server""#, r#"{ "link": "server-core""#);
    let topic = flow_topic(&map, "turn").unwrap();
    assert_eq!(topic.parts, ["core", "server", "ui"]);
    assert!(
        topic
            .text
            .contains("1. Core sees the turn end. (Core to Server)\n"),
        "{}",
        topic.text
    );
}

#[test]
fn a_topic_quotes_each_parts_purpose_and_held_items_on_either_version() {
    let topic = flow_topic(MAP, "turn").unwrap();
    assert!(
        topic
            .text
            .contains("(core/): Turns events into state. Plain logic.\n"),
        "{}",
        topic.text
    );
    let v2 = MAP
        .replace(r#""version": 1"#, r#""version": 2"#)
        .replace(r#""description": "The shell.""#, r#""purpose": "The shell.", "holds": [{ "name": "Routes", "text": "One per command.", "paths": ["server/api.rs"] }]"#)
        .replace(r#""description""#, r#""holds": [], "purpose""#);
    let topic = flow_topic(&v2, "turn").unwrap();
    assert!(
        topic.text.contains("(server/): Serves the page. The shell.\n  - Routes: One per command. (key files: server/api.rs)\n"),
        "{}",
        topic.text
    );
}

#[test]
fn a_page_that_passes_the_host_checks_is_stored_and_served_with_the_csp() {
    // With Claude Code's OS sandbox, and without it as on native Windows (#1298), whose file-tool switch runs Micro-world.
    for sandbox in [true, false] {
        a_page_passes_the_host_checks(sandbox);
    }
}

fn a_page_passes_the_host_checks(sandbox: bool) {
    let bench = bench_on(Run::Writes(GOOD), true, sandbox);
    let explored = bench.explore();
    assert!(explored.started, "sandbox {sandbox}: {explored:?}");
    let view = bench.settled("flow:turn");
    assert_eq!(view.phase, Phase::Ready, "{view:?}");
    assert!(view.page && !view.stale);
    let page = bench.worlds.page(&bench.project(), "flow:turn").unwrap();
    // The policy is the page's first element, before anything the run wrote.
    let csp = format!(r#"<meta http-equiv="Content-Security-Policy" content="{CSP}">"#);
    assert!(page.starts_with(&format!("<!doctype html>{csp}")), "{page}");
    assert!(
        page.contains("the turn's journey") && page.contains("a “quoted” ␣ space"),
        "{page}"
    );
    // The run read the project's files at the commit: they were in its working folder.
    let runs = bench.dir.path().join("runs");
    let work = fs::read_dir(&runs)
        .unwrap()
        .flatten()
        .find(|e| e.path().is_dir())
        .unwrap()
        .path()
        .join("work");
    assert!(work.join("core/lib.rs").exists() && work.join("system-map.json").exists());
}

/// Its `setup` runs outside the sandbox, so npm must see what the project's `.npmrc` blocks; the run's agent must not see the file.
#[test]
fn a_setup_reads_the_projects_npmrc_and_the_run_does_not() {
    let bench = bench(Run::Writes(GOOD), true);
    let npmrc = "ignore-scripts=true\n//registry.corp.invalid/:_password=planted-value\n";
    commit(&bench.repo, ".npmrc", npmrc);
    let settings = bench.dir.path().join("data/settings.json");
    let mut held: serde_json::Value =
        serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    held["setup"] = serde_json::json!({ bench.project(): "git init -q && npm config get ignore-scripts > ../ignore" });
    fs::write(&settings, held.to_string()).unwrap();
    assert!(bench.explore().started);
    let view = bench.settled("flow:turn");
    assert_eq!(view.phase, Phase::Ready, "{view:?}");
    let runs = fs::read_dir(bench.dir.path().join("runs")).unwrap();
    let mut runs = runs.flatten().map(|run| run.path());
    let run = runs.find(|run| run.is_dir()).unwrap();
    let said = fs::read_to_string(run.join("ignore")).unwrap();
    assert_eq!(said.trim(), "true");
    assert!(!run.join("work/.npmrc").exists());
    assert_eq!(
        studio_test_support::holding(&run, "planted-value"),
        Vec::<PathBuf>::new()
    );
}

#[test]
fn the_api_serves_only_a_stored_checked_page() {
    // A page that fails a check, and one whose script fetches a URL, which the network guard aborts (on Windows too, #1298).
    for (page, why) in [
        (BAD, "no horizontal overflow"),
        (
            r#"<!doctype html><script>fetch("https://example.com/steal")</script>"#,
            "request failed: https://example.com/steal",
        ),
    ] {
        let bench = bench(Run::Writes(page), true);
        assert!(
            bench.worlds.page(&bench.project(), "flow:turn").is_err(),
            "nothing built yet"
        );
        bench.explore();
        let view = bench.settled("flow:turn");
        assert_eq!(view.phase, Phase::Failed, "{page}");
        assert!(view.line.as_deref().unwrap_or("").contains(why), "{view:?}");
        assert!(
            bench.worlds.page(&bench.project(), "flow:turn").is_err(),
            "a page that failed its checks is never served"
        );
    }
}

// Unix only: its harness is a shell script that decides by the prompt.
#[cfg(unix)]
#[test]
fn a_failing_page_is_rewritten_once_with_what_failed() {
    // The first run writes a failing page; the rewrite, which finds it and is told what failed, writes a good one.
    // Each run costs $0.20.
    let script = format!(
        "if [ -e .micro-world/template.html ] && printf '%s' \"$PROMPT\" | grep -q 'no horizontal overflow'; then {}; else {}; fi; {COSTS}",
        writes(GOOD),
        writes(BAD)
    );
    let bench = bench(Run::Script(script), true);
    bench.explore();
    let view = bench.settled("flow:turn");
    assert_eq!(view.phase, Phase::Ready, "{view:?}");
    assert_eq!(
        bench.runner.runs(&bench.project()).runs.len(),
        2,
        "one run and one rewrite"
    );
    let records = fs::read_to_string(bench.dir.path().join("data/background-runs.jsonl")).unwrap();
    assert!(!records.contains(r#""update""#), "{records}");
    // The world's row carries what the run and its rewrite cost together, and Explore this its estimate (#1060).
    assert_eq!(
        view.cost.map(|cost| cost.text).as_deref(),
        Some("$0.40 API price")
    );
    let state = bench
        .worlds
        .state(&bench.project(), Some(&bench.head()), &bench.runner.costs());
    assert!(state.estimate.is_some(), "{state:?}");
}

// Unix only: its harness is a shell script that writes only when it finds no page.
#[cfg(unix)]
#[test]
fn a_rewrite_gets_what_failed_and_the_page_with_no_part_of_a_secret() {
    let token = studio_test_support::made_up_token();
    let script = format!(
        "[ -e .micro-world/template.html ] || {{ {}; }}; {COSTS}",
        // The run's command keeps the script, so the token is in two pieces there.
        writes(&token).replace("ghp_", "gh''p_")
    );
    let bench = bench(Run::Script(script), true);
    // Its output says the page's text where a line's cut at 300 characters falls inside the token.
    let build = "import pathlib, sys\nsys.exit('x ' * 145 + (pathlib.Path(sys.argv[1]) / 'template.html').read_text())\n";
    fs::write(bench.dir.path().join("dsh-visual/scripts/build.py"), build).unwrap();
    bench.explore();
    let view = bench.settled("flow:turn");
    assert_eq!(view.phase, Phase::Failed);
    let runs = bench.runner.runs(&bench.project()).runs;
    assert_eq!(runs.len(), 2, "one run and one rewrite");
    let rewrite = bench.dir.path().join("runs").join(&runs[1].id);
    let page = fs::read_to_string(rewrite.join("work/.micro-world/template.html")).unwrap();
    assert_eq!(page, "[secret removed]");
    for folder in [rewrite, bench.dir.path().join("data")] {
        assert_eq!(
            studio_test_support::holding(&folder, "ghp_"),
            Vec::<PathBuf>::new()
        );
    }
}

#[test]
fn a_topic_the_check_fails_on_starts_no_run_and_offers_no_prompt() {
    studio_understanding::fail_check_on("topic-unchecked", studio_understanding::Fault::Error);
    let bench = bench(Run::Writes(GOOD), true);
    let topic = Topic {
        text: "topic-unchecked".into(),
        ..bench.turn()
    };
    let explored = bench.worlds.explore(&bench.project(), topic, &bench.head());
    let line = Some("Not sent: the secret check failed".to_string());
    assert_eq!(
        explored,
        Explored {
            started: false,
            line: line.clone(),
            prompt: None,
        }
    );
    let view = bench.settled("flow:turn");
    assert_eq!(
        (view.phase, view.line, view.prompt),
        (Phase::Failed, line, None)
    );
    assert!(bench.runner.runs(&bench.project()).runs.is_empty());
}

#[test]
fn a_page_that_fails_twice_falls_back_to_the_prompt_to_copy() {
    let bench = bench(Run::Writes(BAD), true);
    bench.explore();
    let view = bench.settled("flow:turn");
    assert_eq!(view.phase, Phase::Failed);
    assert!(!view.page);
    assert!(
        view.line
            .as_deref()
            .unwrap_or("")
            .contains("no horizontal overflow"),
        "{view:?}"
    );
    let prompt = view.prompt.expect("a failed world offers its prompt");
    assert!(
        prompt.contains("A turn") && prompt.contains("dsh-visual"),
        "{prompt}"
    );
    assert_eq!(
        bench.runner.runs(&bench.project()).runs.len(),
        2,
        "rewritten once, never more"
    );
}

#[test]
fn without_dsh_visual_explore_offers_only_the_prompt_to_copy() {
    let bench = bench(Run::Writes(GOOD), false);
    let explored = bench.explore();
    assert!(!explored.started);
    let prompt = explored.prompt.expect("the prompt to copy");
    assert!(
        prompt.contains("A turn") && prompt.contains("Core sees the turn end."),
        "{prompt}"
    );
    assert!(
        bench.runner.runs(&bench.project()).runs.is_empty(),
        "no run starts"
    );
    let state = bench
        .worlds
        .state(&bench.project(), Some(&bench.head()), &bench.runner.costs());
    assert!(!state.on && state.worlds.is_empty());
}

#[test]
fn a_change_to_a_part_on_the_flow_marks_the_world_out_of_date_and_rebuild_starts_a_run() {
    let bench = bench(Run::Writes(GOOD), true);
    bench.explore();
    assert_eq!(bench.settled("flow:turn").phase, Phase::Ready);
    // A file of no part on the flow changes nothing.
    commit(&bench.repo, "docs/readme.md", "words\n");
    assert!(!bench.settled("flow:turn").stale);
    commit(&bench.repo, "server/main.rs", "fn main() {}\n");
    let view = bench.settled("flow:turn");
    assert!(view.stale && view.page, "{view:?}");
    // Rebuild is Explore again: a run starts at the new commit, and the page it checks replaces the old one.
    assert!(bench.explore().started);
    assert_eq!(bench.runner.runs(&bench.project()).runs.len(), 2);
    let view = bench.settled("flow:turn");
    assert_eq!(view.phase, Phase::Ready);
    assert!(!view.stale);
}

#[test]
fn a_world_goes_out_of_date_by_its_parts_paths_as_the_map_reads_them() {
    let bench = bench(Run::Writes(GOOD), true);
    // (a part's path, whether one of the changes below is its part's)
    let cases = [
        ("*.go", false),
        ("*.ts", true),
        ("cmd/*.go", false),
        ("app/[id].ts", false),
        ("app/[slug].ts", true),
        (":!odd.ts", false),
        ("lib/", true),
        ("lib/x/y.ts", true),
    ];
    let head = bench.head();
    for (path, _) in cases {
        let topic = Topic {
            key: path.into(),
            paths: vec![path.into()],
            ..bench.turn()
        };
        bench.worlds.explore(&bench.project(), topic, &head);
        let view = bench.settled(path);
        assert!(view.phase == Phase::Ready && !view.stale, "{path}");
    }
    for file in [
        "cmd/deep/a.go",
        "main.ts",
        "app/i.ts",
        "app/[slug].ts",
        "lib/x/y.ts",
    ] {
        commit(&bench.repo, file, "x\n");
    }
    let got = cases.map(|(path, _)| (path, bench.settled(path).stale));
    assert_eq!(got, cases);
}

#[test]
fn dismiss_waits_until_the_host_check_is_done_with_the_runs_folder() {
    let bench = bench(Run::Writes("<!doctype html><p>VERIFY-SLOW</p>"), true);
    bench.explore();
    // The run ends, and its page is being checked on the host: the check's log is in the run's folder.
    let deadline = Instant::now() + Duration::from_secs(60);
    let id = loop {
        let runs = bench.runner.runs(&bench.project()).runs;
        let checking = runs.iter().find(|run| {
            run.outcome.is_some()
                && bench
                    .dir
                    .path()
                    .join("runs")
                    .join(&run.id)
                    .join("build.log")
                    .exists()
        });
        if let Some(run) = checking {
            break run.id.clone();
        }
        assert!(
            Instant::now() < deadline,
            "the run's page was never checked"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(
        bench.runner.cancel(&id).is_err(),
        "Dismiss is refused while the page is checked"
    );
    assert_eq!(bench.settled("flow:turn").phase, Phase::Ready);
    bench.runner.cancel(&id).unwrap();
}

#[test]
fn a_host_check_plotkeeper_stopped_in_fails_with_why_at_the_next_start() {
    let bench = bench(Run::Writes("<!doctype html><p>VERIFY-SLOW</p>"), true);
    bench.explore();
    let deadline = Instant::now() + Duration::from_secs(60);
    while !fs::read_dir(bench.dir.path().join("runs"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|run| run.path().join("build.log").exists())
    {
        assert!(
            Instant::now() < deadline,
            "the run's page was never checked"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // plotkeeper stops mid-check and starts again.
    let data = bench.dir.path().join("data");
    let runner = Runner::new(Config {
        data: data.clone(),
        runs: bench.dir.path().join("runs"),
        settings: data.join("settings.json"),
        launcher: env!("CARGO_BIN_EXE_plotkeeper-run").into(),
        runs_supported: true,
        file_tool_runs: false,
        harness: Arc::new(Fake(PathBuf::new())),
    });
    let worlds = MicroWorlds::new(
        data.join("micro-worlds"),
        data.join("settings.json"),
        &runner,
    );
    runner.pick_up();
    worlds.pick_up();
    let state = worlds.state(&bench.project(), Some(&bench.head()), &runner.costs());
    let view = &state.worlds["flow:turn"];
    assert_eq!(view.phase, Phase::Failed, "{view:?}");
    assert!(
        view.line
            .as_deref()
            .unwrap_or("")
            .contains("plotkeeper stopped"),
        "{view:?}"
    );
}

#[test]
fn a_run_queued_before_the_check_shows_why_it_did_not_start_and_a_new_press_works() {
    let bench = bench(Run::Writes(GOOD), true);
    let runs = bench.dir.path().join("runs");
    studio_test_support::pause_runs(&runs);
    bench.runner.pick_up();
    assert!(bench.explore().started);
    assert_eq!(studio_test_support::queue_before_the_check(&runs), 1);
    bench.runner.pick_up();
    bench.worlds.pick_up();
    let view = bench.settled("flow:turn");
    assert_eq!(view.phase, Phase::Failed);
    assert_eq!(
        view.line.as_deref(),
        Some("Not started: asked for before the update. Press again.")
    );
    bench.runner.resume();
    assert!(bench.explore().started);
    assert_eq!(bench.settled("flow:turn").phase, Phase::Ready);
}

#[test]
fn a_project_whose_path_differs_only_in_punctuation_has_worlds_of_its_own() {
    let bench = bench(Run::Writes(GOOD), true);
    bench.explore();
    assert_eq!(bench.settled("flow:turn").phase, Phase::Ready);
    // Another project whose path differs from this one's only where a character is not a letter or a digit.
    let project = bench.project();
    let at = project.rfind(['/', '\\']).unwrap();
    let other = format!("{}_{}", &project[..at], &project[at + 1..]);
    assert!(
        bench
            .worlds
            .state(&other, None, &bench.runner.costs())
            .worlds
            .is_empty(),
        "{other} shows none of {project}'s worlds"
    );
    assert!(bench.worlds.page(&other, "flow:turn").is_err());
}

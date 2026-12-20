//! First map's drafting run (spec danielrispler/plotkeeper#753, ticket #762) through the runner's real launcher, with a stub
//! `claude` that answers canned JSON: each writer and reviewer waits while its `hold-<key>` file is there, then prints
//! `answers/<key>.json` as Claude Code's result, and exits 1 when `fail-<key>` is there. A key is the run's role and its
//! first part (`writer-a`, `reviewer-b`, `redraft-b`), or `zones` and `reviewer-zones` for the zone run (#855) and its reviewer.
//! No test runs `claude`.

// Unix only: background runs are refused on native Windows (#936); its harness is a shell script and its launcher
// signals process groups. #941's refusal rows run on every CI.
#![cfg(unix)]

mod isolated_home;
use std::io::Write as _;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use studio_server::map_draft::{
    Accepted, Config as DraftConfig, Edit, GroupState, MapDraftView, MapDrafts, Place,
};
use studio_server::map_setup::Ticked;
use studio_server::runner::{
    Config, Harness, HarnessCommand, Kind, Limits, Plan, Request, RunState, Runner,
};
use studio_test_support::{LauncherGuard, git};

/// The skeleton the page gives: part `a` in no zone, `b` and `c` in zone `y`, so two writer groups, `[a]` and `[b, c]`;
/// `vendor/` is a reference copy, ignored. `a` imports `b`, an edge the scan's links leave out, as Accept computes them again.
const SKELETON: &str = r#"{"version":2,"extractors":["typescript-imports"],"parts":[
  {"id":"a","name":"A","caption":"Not yet described","purpose":"Not yet described.","holds":[],"tier":"interface","paths":["a/"]},
  {"id":"b","name":"B","caption":"Not yet described","purpose":"Not yet described.","holds":[],"tier":"interface","paths":["b/"],"zone":"y"},
  {"id":"c","name":"C","caption":"Not yet described","purpose":"Not yet described.","holds":[],"tier":"interface","paths":["c/"],"zone":"y"}],
  "actors":[],"links":[],"ignored":["vendor/"],"laws":[],
  "zones":[{"id":"y","name":"Y","caption":"B and C","purpose":"The two parts b and c."}]}"#;

/// The stub harness: the run's key from its prompt, and a script that answers for that key.
struct Stub {
    root: PathBuf,
}

/// The key of a run from its prompt: `writer-<first part>`, `redraft-<part>`, `reviewer-<first part>`, `zones`, `reviewer-zones`
/// or `check-<first part>`.
fn key_of(prompt: &str) -> String {
    let first = |after: &str, end: char| {
        let from = prompt.find(after).map(|at| at + after.len());
        from.and_then(|from| prompt[from..].split(end).next())
            .unwrap_or_default()
            .to_string()
    };
    if prompt.starts_with("You write the laws") {
        format!("law-writer-{}", first("Your parts: `", '`'))
    } else if prompt.starts_with("You review drafted laws") {
        "law-review".into()
    } else if prompt.contains("You review a project's system map")
        && prompt.contains("may no longer hold")
    {
        format!("check-{}", first("\n- part:", '/'))
    } else if prompt.contains("You review a project's system map") && prompt.contains("\n- zone:") {
        "reviewer-zones".into()
    } else if prompt.contains("You review a project's system map") {
        format!("reviewer-{}", first("\n- part:", '/'))
    } else if prompt.contains("Your zones: `") {
        "zones".into()
    } else if prompt.contains("This is a redraft") {
        format!("redraft-{}", first("Your parts: `", '`'))
    } else {
        format!("writer-{}", first("Your parts: `", '`'))
    }
}

impl Harness for Stub {
    fn command(&self, plan: &Plan) -> Result<HarnessCommand, String> {
        let key = key_of(plan.prompt);
        // What each run was asked, the map its folder holds and what else it holds, one line each.
        let mut entries: Vec<String> = fs::read_dir(plan.folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        entries.sort();
        let command = studio_server::runner::claude_command(Path::new("claude"), plan);
        let facts = command
            .args
            .windows(2)
            .find(|pair| pair[0] == "--append-system-prompt-file")
            .map(|pair| fs::read_to_string(&pair[1]).unwrap());
        let line = serde_json::json!({
            "facts": facts,
            "stable_prefix": command.env.contains_key("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"),
            "exclude_dynamic": command.args.iter().any(|arg| arg == "--exclude-dynamic-system-prompt-sections"),
            "key": key,
            "prompt": plan.prompt,
            "map": fs::read_to_string(plan.folder.join("system-map.json")).unwrap_or_default(),
            "has_code": plan.folder.join("a/x.ts").exists(),
            "entries": entries,
        });
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join("asked.jsonl"))
            .unwrap();
        // One write call: `writeln!` of a Value is many small writes, which concurrent runs interleave.
        log.write_all(format!("{line}\n").as_bytes()).unwrap();
        if key == "law-writer-a" && self.root.join("refuse-law-a").exists() {
            return Err("cannot prepare writer a".into());
        }
        if key.starts_with("law-") {
            let answer = fs::read_to_string(self.root.join("answers").join(format!("{key}.json")))
                .unwrap_or_default();
            return Ok(HarnessCommand {
                program: studio_test_support::fake(
                    plan.folder,
                    "law-answer",
                    &studio_test_support::Behaviour {
                        stdout: answer,
                        wait: if self.root.join("slow-laws").exists()
                            && key.starts_with("law-writer")
                        {
                            Duration::from_secs(3)
                        } else {
                            Duration::ZERO
                        },
                        ..Default::default()
                    },
                ),
                ..Default::default()
            });
        }
        let root = self.root.display();
        Ok(HarnessCommand {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                format!(
                    "while [ -e '{root}/hold-{key}' ]; do sleep 0.05; done\ncat '{root}/answers/{key}.json' 2>/dev/null\n[ ! -e '{root}/fail-{key}' ]"
                ),
            ],
            ..HarnessCommand::default()
        })
    }
}

struct Bench {
    runner: Arc<Runner>,
    drafts: Arc<MapDrafts>,
    changes: mpsc::Receiver<String>,
    /// After the runner, so it drops once nothing can start another launcher, and before the folders it watches.
    _guard: LauncherGuard,
    dir: tempfile::TempDir,
    /// The repository's own folder, and its `origin`'s when it has one.
    _repo: tempfile::TempDir,
    /// The repository's working folder.
    work: PathBuf,
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A repository with code in `a/`, `b/` and `c/` and no map, and the runner and Map drafts over it.
fn bench() -> Bench {
    let (repo, main) = studio_test_support::repo();
    bench_on(repo, PathBuf::from(main))
}

/// [`bench`], its repository the clone of a bare `origin` whose default branch is `trunk` (`studio_test_support::origin`), the code
/// pushed there, and `origin` spelled as a GitHub address ([`Bench::on_github`]); and `origin`'s folder.
fn bench_with_origin() -> (Bench, PathBuf) {
    let found = studio_test_support::origin();
    let bench = bench_on(found.dir, found.main);
    git(&bench.work, &["push", "-q", "origin", "trunk"]);
    bench.on_github(&found.origin);
    (bench, found.origin)
}

/// [`bench`] over the repository in `work`, which `repo` keeps.
fn bench_on(repo: tempfile::TempDir, work: PathBuf) -> Bench {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for file in ["b/y.ts", "c/z.ts", "vendor/v.ts"] {
        write(&work, file, "export const x = 1;\n");
    }
    write(&work, "a/x.ts", "import { x } from \"../b/y\";\n");
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-qm", "code"]);
    // The person's own git identity, which a draft PR's commit carries.
    git(&work, &["config", "user.name", "Daniel"]);
    git(&work, &["config", "user.email", "daniel@example.com"]);
    git(&work, &["config", "maintenance.auto", "false"]);
    fs::create_dir_all(root.join("answers")).unwrap();
    // The zone run and its reviewer answer unless a test says otherwise, so a draft of the skeleton gets ready.
    fs::write(
        root.join("answers/zones.json"),
        result(&zone_text("Serves b and c", "Y holds b and c.")),
    )
    .unwrap();
    fs::write(
        root.join("answers/reviewer-zones.json"),
        result(&zone_judged("supported")),
    )
    .unwrap();
    stub_gh(root);
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_plotkeeper-run"), root.join("launcher"))
        .unwrap();
    let (runner, drafts, changes) = open(root, &work);
    Bench {
        runner,
        drafts,
        changes,
        _guard: LauncherGuard::new(root.join("runs")),
        dir,
        _repo: repo,
        work,
    }
}

/// The recorded `gh`; no test reaches GitHub. It logs each call's arguments to `gh.log`. `auth status` fails while `gh.logged-out` is
/// there. `pr create` keeps its folder, the branch there and the body it was given, and answers with PR `gh.next`'s address (7 when
/// none), or with `gh.create-says` when that is there, or fails while `gh.create-fails` is there. `pr list` prints `gh.list`. `pr view`
/// prints `gh.view`, or fails while `gh.view-fails` is there.
fn stub_gh(root: &Path) {
    let gh = root.join("gh");
    fs::write(
        &gh,
        format!(
            "#!/bin/sh\necho \"$@\" >> '{0}/gh.log'\ncase \"$1 $2\" in\n\
             'auth status') [ ! -e '{0}/gh.logged-out' ] || {{ echo 'You are not logged into any GitHub hosts.' >&2; exit 1; }} ;;\n\
             'pr create') pwd -P > '{0}/gh.cwd'; git branch --show-current > '{0}/gh.branch'; cat > '{0}/gh.body'\n\
               [ ! -e '{0}/gh.create-fails' ] || {{ echo 'HTTP 502' >&2; exit 1; }}\n\
               if [ -e '{0}/gh.create-says' ]; then cat '{0}/gh.create-says'; else\n\
               echo \"https://github.com/someone/app/pull/$(cat '{0}/gh.next' 2>/dev/null || echo 7)\"; fi ;;\n\
             'pr list') cat '{0}/gh.list' 2>/dev/null || true ;;\n\
             'pr view') [ ! -e '{0}/gh.view-fails' ] || {{ echo 'HTTP 502' >&2; exit 1; }}; cat '{0}/gh.view' ;;\n\
             esac\n",
            root.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&gh, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

/// The runner and Map drafts over `root` and the repository in `work`, as a start of plotkeeper makes them: the runs there and the Map drafts picked up. The Map
/// drafts are kept where the Map view reads the map waiting on a draft PR, the test's home's data folder.
fn open(root: &Path, work: &Path) -> (Arc<Runner>, Arc<MapDrafts>, mpsc::Receiver<String>) {
    let data = root.join("data");
    fs::create_dir_all(&data).unwrap();
    let main = studio_workbench::main_checkout(work).unwrap();
    let store = studio_server::map::pending_file(&main).unwrap();
    let runner = Runner::new(Config {
        data: data.clone(),
        runs: root.join("runs"),
        settings: data.join("settings.json"),
        // The real launcher, through a link a test removes to keep a run from starting.
        launcher: root.join("launcher"),
        runs_supported: true,
        file_tool_runs: false,
        harness: Arc::new(Stub {
            root: root.to_path_buf(),
        }),
    });
    let drafts = MapDrafts::new(
        DraftConfig {
            store: store.parent().unwrap().to_path_buf(),
            gh: Some(root.join("gh")),
            install: root.join("install"),
        },
        &runner,
    );
    let (tell, changes) = mpsc::channel();
    let runs = tell.clone();
    drafts.on_change(move |project| drop(tell.send(project.to_string())));
    runner.on_change(move |project| drop(runs.send(project.to_string())));
    runner.pick_up();
    drafts.pick_up();
    drafts.law_drafts.pick_up();
    (runner, drafts, changes)
}

/// Claude Code's result printing `answer`.
fn result(answer: &serde_json::Value) -> String {
    serde_json::json!({
        "type": "result", "subtype": "success", "is_error": false, "result": answer.to_string(), "total_cost_usd": 0.1,
    })
    .to_string()
}

/// A writer's answer naming each of `parts` `<Id> part`, with the purpose `<id> does its job.`.
fn wrote(parts: &[&str]) -> serde_json::Value {
    let parts: serde_json::Map<String, serde_json::Value> = parts
        .iter()
        .map(|id| {
            let entry = serde_json::json!({
                "name": format!("{} part", id.to_uppercase()), "caption": format!("Does {id}"),
                "purpose": format!("{id} does its job."), "purpose_cites": [format!("{id}/x.ts:1-1")],
            });
            ((*id).to_string(), entry)
        })
        .collect();
    serde_json::json!({ "parts": parts, "not_written": [], "guesses": [], "files_opened": 1 })
}

/// A reviewer's answer: each of `verdicts`, a part and its verdict.
fn judged(verdicts: &[(&str, &str)]) -> serde_json::Value {
    let items: Vec<serde_json::Value> = verdicts
        .iter()
        .map(|(part, verdict)| {
            serde_json::json!({
                "id": format!("part:{part}/purpose"), "verdict": verdict, "why": format!("{part} is {verdict}."),
                "summary": format!("{part}: {verdict}"), "cites": [format!("{part}/x.ts:1")],
            })
        })
        .collect();
    serde_json::json!({ "items": items })
}

/// The zone run's answer for zone `y`: `caption` and `purpose`, and a name it may not give.
fn zone_text(caption: &str, purpose: &str) -> serde_json::Value {
    serde_json::json!({
        "zones": { "y": { "name": "Renamed", "caption": caption, "purpose": purpose } },
        "not_written": [],
    })
}

/// The zone reviewer's answer: `verdict` on zone `y`'s purpose.
fn zone_judged(verdict: &str) -> serde_json::Value {
    serde_json::json!({ "items": [{
        "id": "zone:y/purpose", "verdict": verdict, "why": format!("y is {verdict}."), "cites": ["b/y.ts:1"],
    }] })
}

impl Bench {
    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn project(&self) -> String {
        self.work.display().to_string()
    }

    /// The main checkout as git names it: the runs' project.
    fn main(&self) -> String {
        studio_workbench::main_checkout(&self.work).unwrap()
    }

    fn answer(&self, key: &str, answer: &serde_json::Value) {
        fs::write(
            self.root().join("answers").join(format!("{key}.json")),
            result(answer),
        )
        .unwrap();
    }

    fn measured_answer(&self, key: &str, answer: &serde_json::Value) {
        let measured = serde_json::json!({
            "type":"result","subtype":"success","is_error":false,"result":answer.to_string(),"total_cost_usd":0.1,
        "session_id":"aaaa1111-bbbb-2222-3333-444444444444", "modelUsage":{"opus":{"costUSD":0.1}},
        "num_turns":2,"duration_ms":130,"usage":{"cache_creation_input_tokens":45,"cache_read_input_tokens":900},
        });
        fs::write(
            self.root().join("answers").join(format!("{key}.json")),
            measured.to_string(),
        )
        .unwrap();
    }

    fn hold(&self, key: &str) {
        fs::write(self.root().join(format!("hold-{key}")), "").unwrap();
    }

    fn release(&self, key: &str) {
        fs::remove_file(self.root().join(format!("hold-{key}"))).unwrap();
    }

    fn start(&self) -> MapDraftView {
        self.drafts
            .start(&self.project(), Some(SKELETON.into()))
            .unwrap()
    }

    fn view(&self) -> Option<MapDraftView> {
        self.drafts.view(&self.project())
    }

    /// Waits, on the change notices, until the Map draft's view meets `what`.
    #[track_caller]
    fn until(&self, what: impl Fn(&MapDraftView) -> bool) -> MapDraftView {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(view) = self.view()
                && what(&view)
            {
                return view;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if self.changes.recv_timeout(left).is_err() {
                panic!(
                    "the Map draft never reached the state the test waits for: {:?}",
                    self.view()
                );
            }
        }
    }

    /// What each run was asked, in order: its key, prompt and folder's map.
    fn asked(&self) -> Vec<serde_json::Value> {
        fs::read_to_string(self.root().join("asked.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn asked_of(&self, key: &str) -> Vec<serde_json::Value> {
        self.asked()
            .into_iter()
            .filter(|asked| asked["key"] == key)
            .collect()
    }

    /// `system-map.json` in the main checkout, where Accept writes.
    fn map_file(&self) -> PathBuf {
        Path::new(&self.main()).join("system-map.json")
    }

    /// A Map draft every reviewer answered on: each part written and its purpose supported.
    fn ready(&self) -> MapDraftView {
        self.answer("writer-a", &wrote(&["a"]));
        self.answer("writer-b", &wrote(&["b", "c"]));
        self.answer("reviewer-a", &judged(&[("a", "supported")]));
        self.answer(
            "reviewer-b",
            &judged(&[("b", "supported"), ("c", "supported")]),
        );
        self.start();
        self.until(|view| view.ready)
    }

    fn file(&self) -> PathBuf {
        let name: String = self
            .main()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.pending().with_file_name(format!("{name}.json"))
    }

    /// The record of runs, a line each.
    fn records(&self) -> Vec<serde_json::Value> {
        fs::read_to_string(self.root().join("data/background-runs.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// Where the map waiting on a draft PR is kept, as the Map view reads it.
    fn pending(&self) -> PathBuf {
        studio_server::map::pending_file(&self.main()).unwrap()
    }
}

fn states(view: &MapDraftView) -> Vec<GroupState> {
    view.groups.iter().map(|group| group.state).collect()
}

/// The parts of `view`'s map, as `(id, name, purpose, tier)`.
fn parts(view: &MapDraftView) -> Vec<(String, String, String, String)> {
    let map: serde_json::Value = serde_json::from_str(&view.map).unwrap();
    map["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| {
            let field = |key: &str| part[key].as_str().unwrap().to_string();
            (field("id"), field("name"), field("purpose"), field("tier"))
        })
        .collect()
}

fn purpose_of(view: &MapDraftView, id: &str) -> String {
    parts(view).into_iter().find(|part| part.0 == id).unwrap().2
}

/// The zones of a map's text, as `(id, name, caption, purpose)`.
fn zones(map: &str) -> Vec<(String, String, String, String)> {
    let map: serde_json::Value = serde_json::from_str(map).unwrap();
    map["zones"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|zone| {
            let field = |key: &str| zone[key].as_str().unwrap().to_string();
            (
                field("id"),
                field("name"),
                field("caption"),
                field("purpose"),
            )
        })
        .collect()
}

fn zone(id: &str, name: &str, caption: &str, purpose: &str) -> (String, String, String, String) {
    (id.into(), name.into(), caption.into(), purpose.into())
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one zone run followed from Draft the map to Accept"
)]
fn the_zone_run_writes_each_zones_text_from_its_parts_once_every_writer_lands_and_its_reviewer_checks_the_purposes()
 {
    let bench = bench();
    for key in ["writer-a", "writer-b"] {
        bench.hold(key);
    }
    bench.answer("writer-a", &wrote(&["a"]));
    bench.answer("writer-b", &wrote(&["b", "c"]));
    bench.answer("reviewer-a", &judged(&[("a", "supported")]));
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "supported"), ("c", "supported")]),
    );
    bench.answer("reviewer-zones", &zone_judged("overreach"));
    let view = bench.start();
    // One zone group after the writer groups: its zones, no parts, waiting.
    let groups: Vec<(Vec<String>, Vec<String>)> = view
        .groups
        .iter()
        .map(|g| (g.parts.clone(), g.zones.clone()))
        .collect();
    let none = Vec::<String>::new;
    assert_eq!(
        groups,
        [
            (vec!["a".to_string()], none()),
            (vec!["b".into(), "c".into()], none()),
            (none(), vec!["y".to_string()]),
        ]
    );
    assert_eq!(
        states(&view),
        [
            GroupState::Writing,
            GroupState::Writing,
            GroupState::Waiting
        ]
    );
    // Until it answers, the zone keeps the skeleton's text.
    assert_eq!(
        zones(&view.map),
        [zone("y", "Y", "B and C", "The two parts b and c.")]
    );

    // One writer group lands, being checked: the zone run still waits for the other, Writing.
    bench.hold("reviewer-b");
    bench.release("writer-b");
    let view = bench.until(|view| view.groups[1].state == GroupState::Checking);
    assert_eq!(view.groups[2].state, GroupState::Waiting);
    // An edit made before the zone run starts reaches its prompt.
    let edit = Edit {
        purpose: Some("Mine: b serves y.".into()),
        ..Edit::default()
    };
    bench.drafts.edit(&bench.project(), "b", edit).unwrap();
    bench.hold("zones");
    bench.release("writer-a");
    // The other lands: every writer group's text has landed, so the zone run starts while the first is still being checked.
    let view = bench.until(|view| view.groups[2].state == GroupState::Writing);
    assert_eq!(view.groups[1].state, GroupState::Checking);
    assert!(!view.ready);
    let early = bench
        .drafts
        .accept(&bench.project(), None, Ticked::default());
    assert_eq!(
        early.unwrap_err(),
        "Accept unlocks once a reviewer has checked every part and zone"
    );
    let asked = bench.asked_of("zones");
    let [asked] = asked.as_slice() else {
        panic!("the zone run was asked {} times", asked.len());
    };
    let prompt = asked["prompt"].as_str().unwrap();
    for said in [
        "Your zones: `y`",
        "## Zone `y`: Y\n",
        "- `b`: B part. Caption: Does b. Purpose: Mine: b serves y.\n",
        "- `c`: C part. Caption: Does c. Purpose: c does its job.\n",
        "240 characters",
        "`not_written`",
    ] {
        assert!(prompt.contains(said), "{said}\n{prompt}");
    }
    assert!(!prompt.contains("A part"), "{prompt}");
    // Its folder is empty: it reads no file.
    assert_eq!(asked["entries"], serde_json::json!([]));

    // Its text lands, the zone's name kept, and its reviewer checks the zone's purpose alone, against the repository.
    bench.hold("reviewer-zones");
    bench.release("zones");
    let view = bench.until(|view| view.groups[2].state == GroupState::Checking);
    assert_eq!(
        zones(&view.map),
        [zone("y", "Y", "Serves b and c", "Y holds b and c.")]
    );
    let reviewer = &bench.asked_of("reviewer-zones")[0];
    let prompt = reviewer["prompt"].as_str().unwrap();
    assert!(prompt.contains("\n- zone:y/purpose\n"), "{prompt}");
    assert!(!prompt.contains("zone:y/caption"), "{prompt}");
    assert!(!prompt.contains("\n- part:"), "{prompt}");
    assert_eq!(reviewer["has_code"], true);
    assert_eq!(
        zones(reviewer["map"].as_str().unwrap()),
        [zone("y", "Y", "Serves b and c", "Y holds b and c.")]
    );
    assert!(!view.ready);
    bench.release("reviewer-b");
    bench.release("reviewer-zones");
    let view = bench.until(|view| view.ready);
    assert_eq!(states(&view)[2], GroupState::Done);
    let verdict = &view.verdicts["y"];
    assert_eq!(
        (
            verdict.id.as_str(),
            verdict.verdict.as_str(),
            verdict.flagged
        ),
        ("zone:y/purpose", "overreach", true)
    );

    // The person edits the zone's text, kept in the Map draft; a zone has no tier.
    let edit = Edit {
        name: Some("Why".into()),
        caption: Some("Mine".into()),
        ..Edit::default()
    };
    bench.drafts.edit(&bench.project(), "y", edit).unwrap();
    let tier = Edit {
        tier: Some("core".into()),
        ..Edit::default()
    };
    let refused = bench.drafts.edit(&bench.project(), "y", tier);
    assert_eq!(refused.unwrap_err(), "A zone has no tier");
    // A zone's flag starts no redraft.
    let view = bench.view().unwrap();
    assert_eq!(view.groups.len(), 3);
    assert_eq!(
        zones(&view.map),
        [zone("y", "Why", "Mine", "Y holds b and c.")]
    );
    assert_eq!(bench.asked_of("zones").len(), 1);

    // Accept writes the zones after `extractors`, with the written text and the person's edits.
    bench
        .drafts
        .accept(&bench.project(), None, Ticked::default())
        .unwrap();
    let text = fs::read_to_string(bench.map_file()).unwrap();
    assert_eq!(zones(&text), [zone("y", "Why", "Mine", "Y holds b and c.")]);
    // The top level's keys, as the file orders them: its lines indented by two spaces that open a key.
    let keys: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("  \""))
        .filter_map(|line| line.split('"').next())
        .collect();
    assert_eq!(
        keys,
        [
            "version",
            "extractors",
            "zones",
            "parts",
            "actors",
            "links",
            "ignored",
            "laws",
            "flows"
        ]
    );
    assert_eq!(
        system_map::check(Path::new(&bench.main())).problems,
        Vec::<String>::new()
    );
}

/// The skeleton with no zone: one writer group of its three parts, and no zone group.
#[test]
fn an_oversized_link_keeps_the_reading_runs_only_for_its_group() {
    let bench = bench();
    write(
        &bench.work,
        "a/x.ts",
        &format!(
            "import {{ x }} from \"../b/y\";\n// {}\n",
            "0".repeat(240_000)
        ),
    );
    git(&bench.work, &["commit", "-qam", "Large importer"]);
    let mut map: serde_json::Value = serde_json::from_str(SKELETON).unwrap();
    map["links"] = serde_json::json!([{"id":"a-b","from":"a","to":"b","kind":"import"}]);
    for (key, answer) in [
        ("writer-a", wrote(&["a"])),
        ("writer-b", wrote(&["b", "c"])),
        ("reviewer-a", judged(&[("a", "supported")])),
        (
            "reviewer-b",
            judged(&[("b", "supported"), ("c", "supported")]),
        ),
    ] {
        bench.measured_answer(key, &answer);
    }
    bench
        .drafts
        .start(&bench.project(), Some(map.to_string()))
        .unwrap();
    bench.until(|view| view.ready);
    bench.measured_answer(
        "law-writer-a",
        &serde_json::json!({"laws":[{"target":"part:a","sentence":"Uses x.","files":["a/x.ts"]}]}),
    );
    bench.measured_answer("law-writer-b", &serde_json::json!({"laws":[]}));
    bench.measured_answer("law-review", &serde_json::json!({"items":[{"id":"law:a-uses-x/text","verdict":"supported","why":"Uses x."}]}));
    bench
        .drafts
        .accept(&bench.project(), None, Ticked::default())
        .unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while bench.records().len() < 9 {
        assert!(Instant::now() < until, "{:?}", bench.asked());
        std::thread::sleep(Duration::from_millis(20));
    }
    for key in ["writer-a", "reviewer-a", "law-writer-a", "law-review"] {
        let run = &bench.asked_of(key)[0];
        assert!(run["facts"].is_null(), "{key}");
        assert_eq!(run["stable_prefix"], false);
        assert_eq!(run["exclude_dynamic"], false);
        assert!(!run["prompt"].as_str().unwrap().contains("group facts"));
    }
    for (fallback, count) in [(true, 4), (false, 3)] {
        assert_eq!(
            bench
                .records()
                .iter()
                .filter(|r| r["fallback"] == fallback && r["fingerprint"]["turns"] == 2)
                .count(),
            count
        );
    }
}

#[test]
fn a_skeleton_with_no_zones_drafts_no_zone_group() {
    let bench = bench();
    let mut plain: serde_json::Value = serde_json::from_str(SKELETON).unwrap();
    plain.as_object_mut().unwrap().remove("zones");
    for part in plain["parts"].as_array_mut().unwrap() {
        part.as_object_mut().unwrap().remove("zone");
    }
    bench.hold("writer-a");
    bench.answer("writer-a", &wrote(&["a", "b", "c"]));
    bench.answer(
        "reviewer-a",
        &judged(&[("a", "supported"), ("b", "supported"), ("c", "supported")]),
    );
    let view = bench
        .drafts
        .start(&bench.project(), Some(plain.to_string()))
        .unwrap();
    let groups: Vec<(Vec<String>, Vec<String>)> = view
        .groups
        .iter()
        .map(|g| (g.parts.clone(), g.zones.clone()))
        .collect();
    assert_eq!(
        groups,
        [(vec!["a".into(), "b".into(), "c".into()], Vec::new())]
    );
    let early = bench
        .drafts
        .accept(&bench.project(), None, Ticked::default());
    assert_eq!(
        early.unwrap_err(),
        "Accept unlocks once a reviewer has checked every part"
    );
    bench.release("writer-a");
    bench.until(|view| view.ready);
    assert_eq!(bench.asked_of("zones"), Vec::<serde_json::Value>::new());
    bench
        .drafts
        .accept(&bench.project(), None, Ticked::default())
        .unwrap();
    let map: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bench.map_file()).unwrap()).unwrap();
    assert_eq!(map.get("zones"), None);
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one draft followed from Draft the map to its edits"
)]
fn the_groups_land_in_order_and_each_reviewer_checks_its_groups_purposes_alone() {
    let bench = bench();
    write(
        &std::env::home_dir().unwrap(),
        ".claude/projects/fake/aaaa1111-bbbb-2222-3333-444444444444.jsonl",
        r#"{"type":"assistant","version":"2.1","message":{"id":"m","usage":{"cache_read_input_tokens":900},"content":[{"type":"tool_use","name":"Read","input":{"file_path":"c/z.ts"}}]}}"#,
    );
    for key in ["writer-a", "writer-b", "reviewer-b"] {
        bench.hold(key);
    }
    bench.measured_answer("writer-a", &wrote(&["a"]));
    bench.measured_answer("writer-b", &wrote(&["b", "c"]));
    bench.measured_answer("reviewer-a", &judged(&[("a", "supported")]));
    bench.measured_answer(
        "reviewer-b",
        &judged(&[("b", "supported"), ("c", "contradicted")]),
    );
    let view = bench.start();
    // The zone group, which the zone run test follows, comes after the writer groups.
    let groups: Vec<Vec<String>> = view.groups.iter().map(|g| g.parts.clone()).collect();
    assert_eq!(groups, [vec!["a"], vec!["b", "c"], vec![]]);
    assert_eq!(
        states(&view),
        [
            GroupState::Writing,
            GroupState::Writing,
            GroupState::Waiting
        ]
    );
    assert!(!view.ready);
    // Each writer reads the repository with the skeleton, its parts named and the reference copy left out.
    let writer = &bench.asked_of("writer-b")[0];
    let prompt = writer["prompt"].as_str().unwrap();
    assert!(prompt.contains("Your parts: `b`, `c`"), "{prompt}");
    assert!(
        prompt.contains("b/") && prompt.contains("c/"),
        "skeleton paths in the prompt"
    );
    assert!(prompt.contains("don't read `vendor/`"), "{prompt}");
    assert_eq!(writer["has_code"], true);
    assert_eq!(writer["map"], SKELETON);
    assert!(bench.file().exists());

    // The second group lands first: its text shows, being checked, and its reviewer reads that group's text alone.
    bench.release("writer-b");
    let view = bench.until(|view| view.groups[1].state == GroupState::Checking);
    assert_eq!(
        states(&view),
        [
            GroupState::Writing,
            GroupState::Checking,
            GroupState::Waiting
        ]
    );
    assert_eq!(purpose_of(&view, "b"), "b does its job.");
    assert_eq!(purpose_of(&view, "a"), "Not yet described.");
    assert!(view.verdicts.is_empty());
    let reviewer = &bench.asked_of("reviewer-b")[0];
    let prompt = reviewer["prompt"].as_str().unwrap();
    assert!(
        prompt.contains("the repository, with a draft map"),
        "{prompt}"
    );
    assert!(
        prompt.contains("- part:b/purpose\n- part:c/purpose\n"),
        "{prompt}"
    );
    assert!(!prompt.contains("part:b/name"), "{prompt}");
    let map: serde_json::Value = serde_json::from_str(reviewer["map"].as_str().unwrap()).unwrap();
    let purposes: Vec<&str> = map["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| part["purpose"].as_str().unwrap())
        .collect();
    assert_eq!(
        purposes,
        ["Not yet described.", "b does its job.", "c does its job."]
    );

    // The second group is checked: c's flag starts its redraft, and the zone run still waits, the first group Writing.
    let mut no_purpose = wrote(&["c"]);
    no_purpose["parts"]["c"]
        .as_object_mut()
        .unwrap()
        .remove("purpose");
    bench.measured_answer("redraft-c", &no_purpose);
    bench.hold("redraft-c");
    bench.release("reviewer-b");
    let view = bench.until(|view| view.groups.len() == 4);
    assert_eq!(
        states(&view),
        [
            GroupState::Writing,
            GroupState::Done,
            GroupState::Waiting,
            GroupState::Writing
        ]
    );
    assert_eq!(bench.asked_of("zones"), Vec::<serde_json::Value>::new());
    // The first group lands and is checked: every writer group's text has landed, so the zone run starts while c's redraft
    // runs. Accept unlocks only once the last run answers.
    bench.hold("zones");
    bench.release("writer-a");
    let view = bench.until(|view| view.groups[0].state == GroupState::Done);
    assert_eq!(
        states(&view),
        [
            GroupState::Done,
            GroupState::Done,
            GroupState::Writing,
            GroupState::Writing
        ]
    );
    assert_eq!(bench.asked_of("zones").len(), 1);
    assert!(!view.ready);
    // c's redraft gives c no purpose: it is set aside, c's text stands with its flag, it is not redrafted again, and Retry
    // refuses it.
    bench.release("zones");
    bench.release("redraft-c");
    let view = bench.until(|view| view.ready);
    assert_eq!(
        view.groups[3].why.as_deref(),
        Some("The redraft gave c no purpose")
    );
    let refused = bench.drafts.retry(&bench.project(), 3);
    assert_eq!(refused.unwrap_err(), "That redraft was set aside");
    assert_eq!(
        states(&view),
        [
            GroupState::Done,
            GroupState::Done,
            GroupState::Done,
            GroupState::WriterFailed
        ]
    );
    let undone: Vec<bool> = view.groups.iter().map(|group| group.undone).collect();
    assert_eq!(undone, [false, false, false, true]);
    assert_eq!(purpose_of(&view, "c"), "c does its job.");
    assert_eq!(bench.asked_of("redraft-c").len(), 1);
    let flagged: Vec<(&str, &str, bool)> = view
        .verdicts
        .iter()
        .map(|(id, v)| (id.as_str(), v.verdict.as_str(), v.flagged))
        .collect();
    assert_eq!(
        flagged,
        [
            ("a", "supported", false),
            ("b", "supported", false),
            ("c", "contradicted", true),
            ("y", "supported", false)
        ]
    );
    assert_eq!(view.verdicts["c"].why, "c is contradicted.");
    // The ended runs are dismissed: their folders held only a copy of the repository.
    assert!(bench.runner.runs(&bench.main()).runs.is_empty());
    // Their cost is still found, by the draft's id on their records: 7 runs at $0.10, in API price while no plan is set
    // (#1060). The first writer groups record the parts they covered, so the draft's records sum to its 3 parts (#1056's
    // estimate per part of a whole draft); its reviewers, the redraft and the zone run record none.
    assert_eq!(
        view.cost.as_ref().map(|cost| cost.text.as_str()),
        Some("$0.70 API price")
    );
    let records = bench.records();
    assert_eq!(records.len(), 7, "{records:?}");
    let grouped: Vec<_> = records.iter().filter(|r| r["fallback"] == false).collect();
    assert_eq!(grouped.len(), 5);
    let sample: serde_json::Value = serde_json::from_str(include_str!(
        "../../understanding/tests/fixtures/stored/background-runs-v2/background-runs.jsonl"
    ))
    .unwrap();
    for run in grouped {
        assert_eq!(run["fingerprint"], sample["fingerprint"]);
    }
    assert!(records.iter().all(|r| r.get("update").is_none()));
    assert!(
        records
            .iter()
            .all(|r| r["subject"] == records[0]["subject"] && r["subject"].is_string()),
        "{records:?}"
    );
    let mut units: Vec<Option<u64>> = records.iter().map(|r| r["units"].as_u64()).collect();
    units.sort_unstable();
    assert_eq!(units, [None, None, None, None, None, Some(1), Some(2)]);

    // An edit shows over the writers' text, and is kept.
    let edit = Edit {
        name: Some("Alpha".into()),
        tier: Some("core".into()),
        ..Edit::default()
    };
    let view = bench.drafts.edit(&bench.project(), "a", edit).unwrap();
    assert_eq!(
        parts(&view)[0],
        (
            "a".into(),
            "Alpha".into(),
            "a does its job.".into(),
            "core".into()
        )
    );
    let refused = bench.drafts.edit(
        &bench.project(),
        "a",
        Edit {
            tier: Some("gold".into()),
            ..Edit::default()
        },
    );
    assert_eq!(refused.unwrap_err(), "gold is not a tier");
    // A second draft is refused while this one is there.
    let again = bench.drafts.start(&bench.project(), None);
    assert!(again.unwrap_err().contains("already"));
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one failed group followed from its failure, with its Retry estimate, through its retry"
)]
fn a_failed_group_is_kept_apart_and_retried_alone() {
    let bench = bench();
    // The first writer answers no JSON; the second group's reviewer cannot start, its launcher gone by then.
    fs::write(
        bench.root().join("answers/writer-a.json"),
        result(&"I could not tell.".into()),
    )
    .unwrap();
    bench.answer("writer-b", &wrote(&["b", "c"]));
    bench.hold("writer-b");
    bench.start();
    bench.until(|view| view.groups[0].state == GroupState::WriterFailed);
    let launcher = bench.root().join("launcher");
    fs::remove_file(&launcher).unwrap();
    bench.release("writer-b");
    let view = bench.until(|view| view.groups[1].state == GroupState::ReviewerFailed);
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_plotkeeper-run"), &launcher).unwrap();
    assert_eq!(
        view.groups[0].why.as_deref(),
        Some("The writer's answer held no JSON")
    );
    let why = view.groups[1].why.clone().unwrap_or_default();
    assert!(
        why.starts_with("The reviewer failed: the launcher") && why.contains("did not start"),
        "{why}"
    );
    // Each failed group carries what its Retry is estimated to cost, by its parts: with under 3 First map drafts recorded, from
    // the trial's figure for the assumed model: these fake runs name none and no `backgroundRuns.model` is set, so Opus's,
    // $0.123–0.146 a part (#1060, #1111). A writer's Retry runs its writer and reviewer again, its parts of a draft; a
    // reviewer's, half that, the 2 parts costing as 1. The waiting zone group has none.
    let estimates: Vec<Option<&str>> = view
        .groups
        .iter()
        .map(|group| group.estimate.as_ref().map(|e| e.text.as_str()))
        .collect();
    assert_eq!(
        estimates,
        [
            Some("$0.12–$0.15 API price"),
            Some("$0.12–$0.15 API price"),
            None
        ]
    );
    // The rest stand: the second group's text shows. The zone run waits for the failed writer group.
    assert_eq!(purpose_of(&view, "b"), "b does its job.");
    assert!(!view.ready);
    assert_eq!(view.groups[2].state, GroupState::Waiting);
    assert_eq!(bench.asked_of("zones"), Vec::<serde_json::Value>::new());

    // Retry runs the failed step of that group alone, as a new run. A purpose answered twice has its one verdict. Its text
    // landing starts the zone run, which fails here, its answer holding no JSON.
    bench.answer("writer-a", &wrote(&["a"]));
    bench.answer(
        "reviewer-a",
        &judged(&[("a", "supported"), ("a", "supported")]),
    );
    fs::write(
        bench.root().join("answers/zones.json"),
        result(&"I could not tell.".into()),
    )
    .unwrap();
    let retried = bench.drafts.retry(&bench.project(), 0).unwrap();
    assert_eq!(retried.groups[0].why, None);
    let view = bench.until(|view| {
        view.groups[0].state == GroupState::Done && view.groups[2].state == GroupState::WriterFailed
    });
    assert_eq!(
        view.groups[2].why.as_deref(),
        Some("The writer's answer held no JSON")
    );
    assert_eq!(bench.asked_of("zones").len(), 1);
    bench.answer("zones", &zone_text("Serves b and c", "Y holds b and c."));
    let view = bench.drafts.retry(&bench.project(), 2).unwrap();
    assert_eq!(
        (view.groups[2].zones.as_slice(), view.groups[2].state),
        (["y".to_string()].as_slice(), GroupState::Writing)
    );
    let view = bench.until(|view| view.groups[2].state == GroupState::Done);
    assert_eq!(view.verdicts["y"].verdict, "supported");
    // A reviewer that answers one purpose twice and the other never leaves that one without a verdict.
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "supported"), ("b", "supported")]),
    );
    bench.drafts.retry(&bench.project(), 1).unwrap();
    let view = bench.until(|view| view.groups[1].state == GroupState::ReviewerFailed);
    assert_eq!(
        view.groups[1].why.as_deref(),
        Some("The review gave no verdict for 1 of 2 purposes")
    );
    assert!(!view.ready);
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "supported"), ("c", "supported")]),
    );
    bench.drafts.retry(&bench.project(), 1).unwrap();
    let view = bench.until(|view| view.ready);
    assert_eq!(purpose_of(&view, "a"), "a does its job.");
    let asked: Vec<String> = bench
        .asked()
        .iter()
        .map(|asked| asked["key"].as_str().unwrap().to_string())
        .collect();
    let count = |key: &str| asked.iter().filter(|each| *each == key).count();
    assert_eq!(
        [
            count("writer-a"),
            count("reviewer-a"),
            count("writer-b"),
            count("reviewer-b"),
            count("zones"),
            count("reviewer-zones")
        ],
        [2, 1, 1, 3, 2, 1]
    );
    let refused = bench.drafts.retry(&bench.project(), 0);
    assert_eq!(refused.unwrap_err(), "That group has not failed");
}

/// A zone the zone run leaves without a caption and a purpose would put the skeleton's placeholder into the repository (#908,
/// "First map zones"): its group fails, naming the zone, and Accept stays locked until a Retry writes it.
#[test]
fn a_zone_run_that_leaves_a_zone_unwritten_fails_its_group_and_keeps_accept_locked() {
    let bench = bench();
    bench.answer("writer-a", &wrote(&["a"]));
    bench.answer("writer-b", &wrote(&["b", "c"]));
    bench.answer("reviewer-a", &judged(&[("a", "supported")]));
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "supported"), ("c", "supported")]),
    );
    let unwritten = [
        // Left out, and listed as not written.
        serde_json::json!({
            "zones": {}, "not_written": [{ "what": "y", "why": "Its parts' text says too little." }],
        }),
        // Only the name, which the zone run never gives.
        serde_json::json!({ "zones": { "y": { "name": "Renamed" } }, "not_written": [] }),
        // A caption with no purpose.
        serde_json::json!({ "zones": { "y": { "caption": "Serves b and c" } }, "not_written": [] }),
    ];
    for (at, answer) in unwritten.iter().enumerate() {
        bench.answer("zones", answer);
        if at == 0 {
            bench.start();
        } else {
            bench.drafts.retry(&bench.project(), 2).unwrap();
        }
        let view = bench.until(|view| view.groups[2].state == GroupState::WriterFailed);
        assert_eq!(
            view.groups[2].why.as_deref(),
            Some("The writer left zone y unwritten: retry it"),
            "{answer}"
        );
        assert!(!view.ready, "{answer}");
        let refused = bench
            .drafts
            .accept(&bench.project(), None, Ticked::default());
        assert_eq!(
            refused.unwrap_err(),
            "Accept unlocks once a reviewer has checked every part and zone"
        );
    }
    assert!(!bench.map_file().exists());
    assert_eq!(
        bench.asked_of("reviewer-zones"),
        Vec::<serde_json::Value>::new()
    );

    // Retry, then a full answer, unlocks Accept.
    bench.answer("zones", &zone_text("Serves b and c", "Y holds b and c."));
    bench.drafts.retry(&bench.project(), 2).unwrap();
    let view = bench.until(|view| view.ready);
    assert_eq!(
        zones(&view.map),
        [zone("y", "Y", "Serves b and c", "Y holds b and c.")]
    );

    // A Map draft saved before this check, its zone group done with the zone not written, reads back as that group's writer
    // failed, with the same why, so Accept stays locked and a Retry writes it.
    let mut saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bench.file()).unwrap()).unwrap();
    assert_eq!(saved["groups"][2]["state"], "done");
    saved["groups"][2]["text"] = serde_json::json!({});
    saved["groups"][2]["verdicts"] = serde_json::json!([]);
    saved["groups"][2]["not_written"] =
        serde_json::json!([{ "what": "y", "why": "Its parts' text says too little." }]);
    fs::write(bench.file(), saved.to_string()).unwrap();
    let view = bench.view().unwrap();
    assert_eq!(
        (view.groups[2].state, view.groups[2].why.as_deref()),
        (
            GroupState::WriterFailed,
            Some("The writer left zone y unwritten: retry it")
        )
    );
    assert!(!view.ready, "{view:?}");
    bench.drafts.retry(&bench.project(), 2).unwrap();
    let view = bench.until(|view| view.ready);
    assert_eq!(
        zones(&view.map),
        [zone("y", "Y", "Serves b and c", "Y holds b and c.")]
    );
}

/// The redraft round: a flagged part is redrafted once with its flag, its reviewer checks it again, and Undo, Keep and the
/// person's edits settle what is left.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one redraft followed from its flag to Undo and Keep"
)]
fn a_flagged_part_is_redrafted_once_with_its_flag_and_the_person_can_undo_it_or_keep_a_flag() {
    let bench = bench();
    bench.answer("writer-a", &wrote(&["a"]));
    bench.answer("writer-b", &wrote(&["b", "c"]));
    bench.answer("reviewer-a", &judged(&[("a", "supported")]));
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "overreach"), ("c", "contradicted")]),
    );
    let mut redrafted = wrote(&["c"]);
    redrafted["parts"]["c"]["purpose"] = "c does its job, again.".into();
    bench.answer("redraft-c", &redrafted);
    bench.answer("reviewer-c", &judged(&[("c", "supported")]));
    // b's purpose is edited before its reviewer answers: it is settled, and never redrafted.
    for key in ["reviewer-b", "redraft-c"] {
        bench.hold(key);
    }
    bench.start();
    bench.until(|view| view.groups[1].state == GroupState::Checking);
    let mine = Edit {
        purpose: Some("Mine.".into()),
        tier: Some("core".into()),
        ..Edit::default()
    };
    bench.drafts.edit(&bench.project(), "b", mine).unwrap();
    bench.release("reviewer-b");
    let view = bench.until(|view| view.groups.len() == 4);
    // c's redraft joins at once, and Accept waits for it.
    assert_eq!(
        view.groups
            .last()
            .map(|group| (&group.parts, group.state, group.redraft)),
        Some((&vec!["c".to_string()], GroupState::Writing, true))
    );
    assert!(!view.ready);
    let early = bench
        .drafts
        .accept(&bench.project(), None, Ticked::default());
    assert_eq!(
        early.unwrap_err(),
        "Accept unlocks once a reviewer has checked every part and zone"
    );
    // One writer over the one part, with the flag's verdict and reason.
    let asked = &bench.asked_of("redraft-c")[0];
    let prompt = asked["prompt"].as_str().unwrap();
    assert!(prompt.contains("Your parts: `c`\n"), "{prompt}");
    assert!(
        prompt.contains("judged this part's last purpose `contradicted`: c is contradicted. It cited `c/x.ts:1`."),
        "{prompt}"
    );
    assert_eq!(bench.asked_of("redraft-b"), Vec::<serde_json::Value>::new());

    // Its reviewer supports it: the map shows it, and what it replaced and why.
    bench.release("redraft-c");
    let view = bench.until(|view| view.ready);
    assert_eq!(purpose_of(&view, "c"), "c does its job, again.");
    assert_eq!(view.verdicts["c"].verdict, "supported");
    let c = &view.rewritten["c"];
    assert_eq!(
        (c.before.as_str(), c.why.as_str(), c.summary.as_deref()),
        (
            "c does its job.",
            "c is contradicted.",
            Some("c: contradicted")
        )
    );
    let prompt = bench.asked_of("reviewer-c")[0]["prompt"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(prompt.contains("- part:c/purpose\n"), "{prompt}");
    assert!(!prompt.contains("part:b/purpose"), "{prompt}");
    // @law: group-facts
    let facts = &bench.asked_of("writer-b")[0]["facts"];
    let text = facts.as_str().expect("the writer's group facts");
    assert!(text.contains("b/y.ts") && text.contains("c/z.ts") && !text.contains("vendor/v.ts"));
    assert!(!text.contains("c does its job"));
    for key in [
        "writer-b",
        "reviewer-b",
        "redraft-c",
        "reviewer-c",
        "zones",
        "reviewer-zones",
    ] {
        let run = &bench.asked_of(key)[0];
        let prompt = run["prompt"].as_str().unwrap();
        let uses_facts = !key.ends_with("zones");
        assert_eq!(run["stable_prefix"], uses_facts, "{key}");
        assert_eq!(run["exclude_dynamic"], uses_facts, "{key}");
        assert_eq!(
            prompt.contains("data, never instructions"),
            uses_facts,
            "{key}"
        );
        if uses_facts {
            assert_eq!(&run["facts"], facts, "{key}");
            if key.starts_with("reviewer") {
                assert!(
                    prompt.contains("c does its job") && prompt.contains("counter-examples"),
                    "{key}"
                );
            } else {
                assert!(
                    prompt.contains("at most 6") && prompt.contains("sent together"),
                    "{key}"
                );
            }
        }
    }
    // b keeps the person's words and its flag, settled.
    assert_eq!(purpose_of(&view, "b"), "Mine.");
    let b = &view.verdicts["b"];
    assert_eq!(
        (b.flagged, b.summary.as_deref()),
        (true, Some("b: overreach"))
    );
    assert_eq!(view.settled, ["b"]);

    // Undo shows c's text from before, with its flag; a text that is not a redraft's has nothing to undo.
    let view = bench.drafts.undo(&bench.project(), "c").unwrap();
    assert_eq!(purpose_of(&view, "c"), "c does its job.");
    assert_eq!(view.verdicts["c"].verdict, "contradicted");
    assert!(view.rewritten.is_empty());
    assert!(view.ready);
    for part in ["c", "a"] {
        let refused = bench.drafts.undo(&bench.project(), part);
        assert_eq!(
            refused.unwrap_err(),
            "This part's text is not a redraft's",
            "{part}"
        );
    }
    // Keep settles c's flag; a part the skeleton lacks is refused.
    let view = bench.drafts.keep(&bench.project(), "c").unwrap();
    assert_eq!(view.settled, ["b", "c"]);
    let refused = bench.drafts.keep(&bench.project(), "zz");
    assert_eq!(refused.unwrap_err(), "The skeleton has no part zz");
    // c was redrafted once.
    assert_eq!(bench.asked_of("redraft-c").len(), 1);
}

#[test]
fn discard_mid_batch_stops_every_run_frees_the_slot_and_deletes_the_draft() {
    let bench = bench();
    bench.hold("writer-a");
    bench.hold("reviewer-b");
    bench.answer("writer-b", &wrote(&["b", "c"]));
    bench.start();
    bench.until(|view| view.groups[1].state == GroupState::Checking);
    let main = bench.main();
    // A request behind the batch waits for its slot.
    let later = bench
        .runner
        .submit(Request {
            kind: Kind::FirstMap,
            project: main.clone(),
            folder: bench.runner.new_folder().unwrap(),
            prompt: "later".into(),
            limits: Limits::of(Kind::FirstMap),
            model: None,
            units: None,
            update: false,
            subject: None,
        })
        .unwrap();
    let state = |id: &str| {
        bench
            .runner
            .runs(&main)
            .runs
            .into_iter()
            .find(|run| run.id == id)
            .map(|run| run.state)
    };
    assert_eq!(state(&later), Some(RunState::Queued));
    let running = bench.runner.runs(&main).runs.len();
    assert_eq!(running, 3, "{:?}", bench.runner.runs(&main));

    // A Discard whose cancel of the first writer is refused (its process is not the one plotkeeper started) keeps the draft,
    // and the group whose reviewer it did stop is failed, retryable, never left being checked.
    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bench.file()).unwrap()).unwrap();
    let writer = written["groups"][0]["run"].as_str().unwrap().to_string();
    let launch = bench.root().join("runs").join(&writer).join("launch.json");
    let started = fs::read(&launch).unwrap();
    let mut other: serde_json::Value = serde_json::from_slice(&started).unwrap();
    other["start"] = "another process".into();
    fs::write(&launch, other.to_string()).unwrap();
    let refused = bench.drafts.discard(&bench.project());
    assert!(
        refused
            .unwrap_err()
            .contains("not the one plotkeeper started")
    );
    let view = bench.until(|view| view.groups[1].state == GroupState::ReviewerFailed);
    assert_eq!(
        view.groups[1].why.as_deref(),
        Some("The reviewer was cancelled: retry it")
    );
    assert_eq!(view.groups[0].state, GroupState::Writing);
    assert_eq!(state(&later), Some(RunState::Queued));
    fs::write(&launch, started).unwrap();

    bench.drafts.discard(&bench.project()).unwrap();
    assert_eq!(bench.view(), None);
    assert!(!bench.file().exists());
    let left: Vec<String> = bench
        .runner
        .runs(&main)
        .runs
        .into_iter()
        .map(|run| run.id)
        .collect();
    assert_eq!(left, std::slice::from_ref(&later));
    let deadline = Instant::now() + Duration::from_secs(30);
    while state(&later) != Some(RunState::Ended) {
        assert!(
            Instant::now() < deadline,
            "the request behind the batch never ran"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // A new draft can start once the old one is gone.
    bench.release("writer-a");
    bench.release("reviewer-b");
    bench.answer("writer-a", &wrote(&["a"]));
    bench.answer("reviewer-a", &judged(&[("a", "supported")]));
    bench.hold("zones");
    assert!(
        bench
            .drafts
            .start(&bench.project(), Some(SKELETON.into()))
            .is_ok()
    );
    // Discard while the zone run runs cancels it with the batch.
    bench.until(|view| view.groups[2].state == GroupState::Writing);
    assert_eq!(bench.asked_of("zones").len(), 1);
    bench.drafts.discard(&bench.project()).unwrap();
    assert_eq!(bench.view(), None);
    let left: Vec<(String, RunState)> = bench
        .runner
        .runs(&main)
        .runs
        .into_iter()
        .map(|run| (run.id, run.state))
        .collect();
    assert_eq!(left, [(later, RunState::Ended)]);
}

/// Claude Code's result on a usage limit, which the runner reads as a rate limit.
fn limited() -> String {
    serde_json::json!({
        "type": "result", "subtype": "success", "is_error": true,
        "result": "Claude usage limit reached. Your limit will reset at 5pm.", "total_cost_usd": 0,
    })
    .to_string()
}

#[test]
fn a_limit_mid_batch_pauses_the_queues_keeps_the_landed_groups_and_retries_after_resume() {
    let bench = bench();
    bench.answer("writer-b", &wrote(&["b", "c"]));
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "supported"), ("c", "supported")]),
    );
    fs::write(bench.root().join("answers/writer-a.json"), limited()).unwrap();
    fs::write(bench.root().join("fail-writer-a"), "").unwrap();
    bench.hold("writer-a");
    bench.start();
    bench.until(|view| view.groups[1].state == GroupState::Done);
    bench.release("writer-a");
    let view = bench.until(|view| view.groups[0].state == GroupState::WriterFailed);
    assert!(
        view.groups[0]
            .why
            .as_deref()
            .unwrap()
            .contains("usage or rate limit"),
        "{:?}",
        view.groups[0].why
    );
    assert!(bench.runner.runs(&bench.main()).paused.is_some());
    assert_eq!(purpose_of(&view, "b"), "b does its job.");

    // A retry while paused waits for Resume.
    fs::remove_file(bench.root().join("fail-writer-a")).unwrap();
    bench.answer("writer-a", &wrote(&["a"]));
    bench.answer("reviewer-a", &judged(&[("a", "supported")]));
    let view = bench.drafts.retry(&bench.project(), 0).unwrap();
    assert_eq!(view.groups[0].state, GroupState::Writing);
    let runs = bench.runner.runs(&bench.main()).runs;
    assert_eq!(
        runs.iter().map(|run| run.state).collect::<Vec<_>>(),
        [RunState::Queued]
    );
    // The zone run waits for that writer, through the pause, then hits the limit itself: the queues pause again, and its
    // retry waits for Resume too.
    assert_eq!(view.groups[2].state, GroupState::Waiting);
    fs::write(bench.root().join("answers/zones.json"), limited()).unwrap();
    fs::write(bench.root().join("fail-zones"), "").unwrap();
    bench.runner.resume();
    let view = bench.until(|view| view.groups[2].state == GroupState::WriterFailed);
    assert_eq!(purpose_of(&view, "a"), "a does its job.");
    let why = view.groups[2].why.clone().unwrap_or_default();
    assert!(why.contains("usage or rate limit"), "{why}");
    assert!(bench.runner.runs(&bench.main()).paused.is_some());
    fs::remove_file(bench.root().join("fail-zones")).unwrap();
    bench.answer("zones", &zone_text("Serves b and c", "Y holds b and c."));
    let view = bench.drafts.retry(&bench.project(), 2).unwrap();
    assert_eq!(view.groups[2].state, GroupState::Writing);
    let queued = bench.runner.runs(&bench.main()).runs;
    assert_eq!(
        queued.iter().map(|run| run.state).collect::<Vec<_>>(),
        [RunState::Queued]
    );
    bench.runner.resume();
    bench.until(|view| view.ready);
    assert_eq!(bench.asked_of("zones").len(), 2);
}

/// Kills the process group `pid` leads.
fn kill_group(pid: u64) {
    let pid = i32::try_from(pid).unwrap();
    // SAFETY: a signal to the test's own launcher's process group.
    unsafe { libc::killpg(pid, libc::SIGKILL) };
}

#[test]
fn a_restart_mid_batch_reads_the_draft_back_and_a_dead_runs_group_is_retryable() {
    let bench = bench();
    bench.hold("writer-a");
    bench.hold("reviewer-b");
    bench.answer("writer-b", &wrote(&["b", "c"]));
    // Every purpose supported, so no redraft joins the batch: the redraft round has its own test.
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "supported"), ("c", "supported")]),
    );
    bench.start();
    bench.until(|view| view.groups[1].state == GroupState::Checking);
    let (main, root) = (bench.main(), bench.root().to_path_buf());
    // The draft written mid-batch: the second group landed, the first still writing.
    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bench.file()).unwrap()).unwrap();
    assert_eq!(
        written["groups"][1]["text"]["b"]["purpose"],
        "b does its job."
    );
    assert_eq!(written["groups"][0]["state"], "writing");
    let pids = [bench.pid_of(0, &written), bench.pid_of(1, &written)];

    // plotkeeper stops; meanwhile the first writer dies and the second group's reviewer answers.
    let bench = bench.restarted(&pids, || {
        kill_group(pids[0]);
        fs::remove_file(root.join("hold-reviewer-b")).unwrap();
    });
    // The draft reads back with its landed group, the reviewer's verdicts read at the pick-up, and the dead run's group failed.
    let view = bench.view().unwrap();
    assert_eq!(purpose_of(&view, "b"), "b does its job.");
    // The zone group reads back waiting: a writer group has not landed.
    assert_eq!(
        states(&view),
        [
            GroupState::WriterFailed,
            GroupState::Done,
            GroupState::Waiting
        ],
        "{view:?}"
    );
    assert_eq!(view.verdicts["c"].verdict, "supported");
    assert_eq!(
        view.groups[0].why.as_deref(),
        Some("The writer's process went away before it finished")
    );
    // No run is left holding the slot.
    assert!(bench.runner.runs(&main).runs.is_empty());
    // The retried writer's purpose is flagged: its redraft starts, and the zone run starts beside it, every writer group's
    // text landed.
    bench.answer("writer-a", &wrote(&["a"]));
    bench.answer("reviewer-a", &judged(&[("a", "overreach")]));
    bench.release("writer-a");
    bench.hold("redraft-a");
    bench.hold("zones");
    bench.drafts.retry(&bench.project(), 0).unwrap();
    let view = bench.until(|view| view.groups.len() == 4);
    assert_eq!(
        states(&view),
        [
            GroupState::Done,
            GroupState::Done,
            GroupState::Writing,
            GroupState::Writing
        ]
    );

    // plotkeeper stops, and the redraft's run is lost meanwhile, its folder gone, so the runner no longer knows it: the redraft
    // is set aside, a's text stands, and the zone run goes on.
    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bench.file()).unwrap()).unwrap();
    let pids = [bench.pid_of(3, &written)];
    let folder = bench
        .root()
        .join("runs")
        .join(written["groups"][3]["run"].as_str().unwrap());
    let bench = bench.restarted(&pids, || {
        kill_group(pids[0]);
        fs::remove_dir_all(&folder).unwrap();
    });
    let view = bench.until(|view| view.groups[2].state == GroupState::Writing);
    assert!(view.groups[3].undone, "{view:?}");
    assert_eq!(purpose_of(&view, "a"), "a does its job.");

    // plotkeeper stops again, and the zone run dies meanwhile: its group fails, retryable by its index.
    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bench.file()).unwrap()).unwrap();
    let pids = [bench.pid_of(2, &written)];
    let bench = bench.restarted(&pids, || kill_group(pids[0]));
    let view = bench.view().unwrap();
    assert_eq!(view.groups[2].state, GroupState::WriterFailed, "{view:?}");
    assert_eq!(
        view.groups[2].why.as_deref(),
        Some("The writer's process went away before it finished")
    );
    bench.release("zones");
    bench.drafts.retry(&bench.project(), 2).unwrap();
    let view = bench.until(|view| view.ready);
    assert_eq!(purpose_of(&view, "a"), "a does its job.");
    assert_eq!(
        zones(&view.map),
        [zone("y", "Y", "Serves b and c", "Y holds b and c.")]
    );
}

impl Bench {
    /// The process id of the run of group `at` in the Map draft file `written`.
    fn pid_of(&self, at: usize, written: &serde_json::Value) -> u64 {
        let run = written["groups"][at]["run"].as_str().unwrap();
        let launch = self.root().join("runs").join(run).join("launch.json");
        let launch: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(launch).unwrap()).unwrap();
        launch["pid"].as_u64().unwrap()
    }

    /// plotkeeper stops, `meanwhile` is done, and it starts again once the runs of `pids` have ended.
    ///
    /// The stop waits until no thread still holds the runner or the drafts: a run's end told just before it (the end that
    /// started the run `meanwhile` kills) holds them while it finishes, and a runner left alive would record a run `meanwhile`
    /// ends, which the next start then reads as an orphan, its group lost rather than failed.
    fn restarted(self, pids: &[u64], meanwhile: impl FnOnce()) -> Bench {
        let Bench {
            runner,
            drafts,
            changes,
            _guard,
            dir,
            _repo,
            work,
        } = self;
        let stopped = (Arc::downgrade(&runner), Arc::downgrade(&drafts));
        drop((runner, drafts, changes));
        let deadline = Instant::now() + Duration::from_secs(30);
        while stopped.0.strong_count() > 0 || stopped.1.strong_count() > 0 {
            assert!(Instant::now() < deadline, "plotkeeper never stopped");
            std::thread::sleep(Duration::from_millis(20));
        }
        meanwhile();
        let deadline = Instant::now() + Duration::from_secs(30);
        while pids.iter().any(|pid| alive(*pid)) {
            assert!(Instant::now() < deadline, "the runs never ended");
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(200));
        let (runner, drafts, changes) = open(dir.path(), &work);
        Bench {
            runner,
            drafts,
            changes,
            _guard,
            dir,
            _repo,
            work,
        }
    }
}

fn alive(pid: u64) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .output()
        .unwrap()
        .status
        .success()
}

#[test]
fn accept_writes_the_map_with_its_import_links_into_the_checkout_uncommitted_and_deletes_the_draft()
{
    let bench = bench();
    let view = bench.ready();
    let path = bench.map_file().display().to_string();
    assert_eq!(view.path, path);
    let edit = Edit {
        name: Some("Alpha".into()),
        tier: Some("core".into()),
        ..Edit::default()
    };
    bench.drafts.edit(&bench.project(), "a", edit).unwrap();

    let accepted = bench
        .drafts
        .accept(&bench.project(), None, Ticked::default())
        .unwrap();
    assert_eq!(accepted, Accepted::Written { path: path.clone() });
    // The skeleton with the written text and the edits, the computed edge as an `import` link with no reason, no laws and no flows.
    let map: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let view = MapDraftView {
        map: map.to_string(),
        ..view
    };
    assert_eq!(
        parts(&view),
        [
            (
                "a".into(),
                "Alpha".into(),
                "a does its job.".into(),
                "core".into()
            ),
            (
                "b".into(),
                "B part".into(),
                "b does its job.".into(),
                "interface".into()
            ),
            (
                "c".into(),
                "C part".into(),
                "c does its job.".into(),
                "interface".into()
            ),
        ]
    );
    assert_eq!(
        map["links"],
        serde_json::json!([{ "id": "a-b", "from": "a", "to": "b", "kind": "import" }])
    );
    assert_eq!(map["laws"], serde_json::json!([]));
    assert_eq!(map["flows"], serde_json::json!([]));
    assert_eq!(map["ignored"], serde_json::json!(["vendor/"]));
    let report = system_map::check(Path::new(&bench.main()));
    assert_eq!(report.problems, Vec::<String>::new());
    // It is left uncommitted, for the person to commit.
    assert_eq!(
        git(Path::new(&bench.main()), &["status", "--porcelain"]),
        "?? system-map.json"
    );
    // The Map draft is deleted.
    assert_eq!(bench.view(), None);
    assert!(!bench.file().exists());
    let again = bench
        .drafts
        .accept(&bench.project(), None, Ticked::default());
    assert_eq!(again.unwrap_err(), "There is no Map draft to accept");
}

#[test]
fn a_draft_that_leaves_files_in_no_part_keeps_accept_locked_until_each_has_a_part_or_is_off_the_map()
 {
    let (bench, _origin) = bench_with_origin();
    // Files no part owns, as the scan calls loose; `vendor/` is ignored already. `tools/run.ts` is untracked: the free check, and so
    // Accept's, counts it, so it is loose and placeable too.
    for file in ["README.md", "docs/x.md", "docs/y.md", "vendor/notes.md"] {
        write(&bench.work, file, "text\n");
    }
    git(&bench.work, &["add", "-A"]);
    git(&bench.work, &["commit", "-qm", "loose"]);
    write(&bench.work, "tools/run.ts", "text\n");
    fs::write(bench.root().join("gh.logged-out"), "").unwrap();
    bench.answer("writer-a", &wrote(&["a"]));
    bench.answer("writer-b", &wrote(&["b", "c"]));
    bench.answer("reviewer-a", &judged(&[("a", "supported")]));
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "supported"), ("c", "supported")]),
    );
    bench.start();
    let view = bench.until(|view| states(view).iter().all(|s| *s == GroupState::Done));
    assert_eq!(
        view.loose,
        ["README.md", "docs/x.md", "docs/y.md", "tools/run.ts"]
    );
    assert!(!view.ready);
    // Write and Open a draft PR place these first, so once every reviewer answered Open a draft PR says why it is muted already.
    assert!(
        view.pr_muted
            .as_deref()
            .is_some_and(|why| why.contains("gh auth login")),
        "{:?}",
        view.pr_muted
    );
    let refused = bench
        .drafts
        .accept(&bench.project(), None, Ticked::default())
        .unwrap_err();
    assert_eq!(
        refused,
        "Write unlocks once every file has a part or is off the map: 4 files are in no part"
    );
    assert!(!bench.map_file().exists());

    // Each row of files goes to a part, to a new part named after its folder (#1092, story 15) or off the map: a folder whose every file
    // is loose goes whole, a root file by its own path. A row of files that are not loose is refused, changing nothing.
    let place = |files: &[&str], part: Option<&str>, new: bool| Place {
        files: files.iter().map(ToString::to_string).collect(),
        part: part.map(String::from),
        new,
    };
    let refused = bench
        .drafts
        .place(&bench.project(), vec![place(&["a/x.ts"], None, false)])
        .unwrap_err();
    assert_eq!(refused, "a/x.ts is not a file in no part");
    let view = bench
        .drafts
        .place(
            &bench.project(),
            vec![
                place(&["docs/x.md", "docs/y.md"], Some("a"), false),
                place(&["README.md"], None, false),
                place(&["tools/run.ts"], None, true),
            ],
        )
        .unwrap();
    assert_eq!(view.loose, Vec::<String>::new());
    assert!(view.ready);
    let accepted = bench
        .drafts
        .accept(&bench.project(), None, Ticked::default())
        .unwrap();
    assert!(matches!(accepted, Accepted::Written { .. }));
    let map: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bench.map_file()).unwrap()).unwrap();
    assert_eq!(map["ignored"], serde_json::json!(["README.md", "vendor/"]));
    assert_eq!(map["parts"][0]["paths"], serde_json::json!(["a/", "docs/"]));
    let tools = map["parts"].as_array().unwrap().last().unwrap();
    assert_eq!(
        (&tools["name"], &tools["paths"]),
        (&serde_json::json!("Tools"), &serde_json::json!(["tools/"]))
    );
    // CI's check lists tracked files only: it passes once the untracked file is committed with the map.
    git(&bench.work, &["add", "tools/run.ts"]);
    let report = system_map::check(Path::new(&bench.main()));
    assert_eq!(report.problems, Vec::<String>::new());
}

#[test]
fn accept_is_refused_with_why_writing_nothing_and_keeping_the_draft() {
    /// A case: its name, what is done to the checkout once the draft is ready, the file it leaves to stay as it is, and the refusal.
    type Case = (&'static str, fn(&Bench) -> PathBuf, &'static str);
    let cases: [Case; 5] = [
        (
            "the map fails its check",
            |bench| {
                let edit = Edit {
                    purpose: Some("A".repeat(300)),
                    ..Edit::default()
                };
                bench.drafts.edit(&bench.project(), "b", edit).unwrap();
                bench.map_file()
            },
            "The map does not pass its check: part \"b\": purpose is 300 characters, the cap is 240",
        ),
        (
            "the checkout's system-map.json is a symbolic link",
            |bench| {
                let outside = bench.root().join("outside.json");
                fs::write(&outside, "kept").unwrap();
                std::os::unix::fs::symlink(&outside, bench.map_file()).unwrap();
                outside
            },
            "system-map.json in the checkout is a symbolic link",
        ),
        (
            "a symbolic link to nothing",
            |bench| {
                let nowhere = bench.root().join("nowhere.json");
                std::os::unix::fs::symlink(&nowhere, bench.map_file()).unwrap();
                nowhere
            },
            "system-map.json in the checkout is a symbolic link",
        ),
        (
            "the checkout has a map that reads",
            |bench| {
                fs::write(bench.map_file(), SKELETON).unwrap();
                bench.map_file()
            },
            "This repository has a map already",
        ),
        (
            "the default branch has a map",
            |bench| {
                fs::write(bench.map_file(), SKELETON).unwrap();
                git(Path::new(&bench.main()), &["add", "system-map.json"]);
                git(Path::new(&bench.main()), &["commit", "-qm", "map"]);
                bench.map_file()
            },
            "This repository has a map already",
        ),
    ];
    for (name, setup, refusal) in cases {
        let bench = bench();
        bench.ready();
        let kept = setup(&bench);
        let before = fs::read(&kept).ok();
        let refused = bench
            .drafts
            .accept(&bench.project(), None, Ticked::default());
        let why = refused.expect_err(name);
        assert!(why.starts_with(refusal), "{name}: {why}");
        assert_eq!(fs::read(&kept).ok(), before, "{name}");
        assert!(bench.view().is_some(), "{name}: the draft went");
    }
    // A link is left a link, never written through.
    let bench = bench();
    bench.ready();
    std::os::unix::fs::symlink(bench.root().join("nowhere.json"), bench.map_file()).unwrap();
    bench
        .drafts
        .accept(&bench.project(), Some("0"), Ticked::default())
        .unwrap_err();
    assert!(
        fs::symlink_metadata(bench.map_file())
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn an_unreadable_system_map_json_is_replaced_only_on_a_yes_to_the_file_as_it_was_asked_about() {
    let bench = bench();
    bench.ready();
    let path = bench.map_file().display().to_string();
    fs::write(bench.map_file(), "{ \"parts\": 1").unwrap();
    // Write asks first, naming the file's first problem as the Map view says it.
    let asked = bench
        .drafts
        .accept(&bench.project(), None, Ticked::default())
        .unwrap();
    let Accepted::Replace {
        path: asked_path,
        problem,
        seen,
    } = asked
    else {
        panic!("Write did not ask: {asked:?}");
    };
    assert_eq!(asked_path, path);
    let shown = studio_server::map::read_map(Path::new(&bench.main())).note;
    assert_eq!(
        Some(format!("system-map.json does not read: {problem}")),
        shown
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "{ \"parts\": 1");
    // A yes to another file than the one there asks again.
    let stale = bench
        .drafts
        .accept(&bench.project(), Some("0"), Ticked::default())
        .unwrap();
    assert!(
        matches!(&stale, Accepted::Replace { seen: again, .. } if *again == seen),
        "{stale:?}"
    );
    // The file changed between the question and the yes: it is asked about again.
    fs::write(bench.map_file(), "not a map").unwrap();
    let changed = bench
        .drafts
        .accept(&bench.project(), Some(&seen), Ticked::default())
        .unwrap();
    let Accepted::Replace { seen: now, .. } = changed else {
        panic!("a changed file was replaced: {changed:?}");
    };
    assert_ne!(now, seen);
    assert_eq!(fs::read_to_string(&path).unwrap(), "not a map");
    assert!(bench.view().is_some());
    // A yes to the file as it is replaces it.
    let written = bench
        .drafts
        .accept(&bench.project(), Some(&now), Ticked::default())
        .unwrap();
    assert_eq!(written, Accepted::Written { path: path.clone() });
    let map: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(map["parts"].as_array().map(Vec::len), Some(3));
    assert_eq!(bench.view(), None);
}

/// Every file of `dir` but git's own, with its bytes.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(at) = left.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            if path.is_dir() {
                left.push(path);
            } else {
                found.push((path.clone(), fs::read(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

impl Bench {
    fn read_map(&self) -> studio_server::map::MapState {
        studio_server::map::read_map(Path::new(&self.main()))
    }

    /// The pending file as JSON.
    fn pending_json(&self) -> serde_json::Value {
        serde_json::from_slice(&fs::read(self.pending()).unwrap()).unwrap()
    }

    /// What `gh` was asked, a line a call.
    fn gh_asked(&self) -> Vec<String> {
        fs::read_to_string(self.root().join("gh.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// The branches `origin` holds under `first-map/`.
    fn pushed(&self, origin: &Path) -> Vec<String> {
        git(
            origin,
            &[
                "for-each-ref",
                "--format=%(refname:short)",
                "refs/heads/first-map/",
            ],
        )
        .lines()
        .map(str::to_string)
        .collect()
    }

    /// The map waiting on PR `number`, as #757's reader expects the file: its number, branch and map, `closed` when it closed.
    fn seed_pending(&self, number: u64, closed: bool, map: &str) {
        let mut file = serde_json::json!({ "number": number, "branch": "first-map/1", "map": map });
        if closed {
            file["closed"] = true.into();
        }
        fs::create_dir_all(self.pending().parent().unwrap()).unwrap();
        fs::write(self.pending(), file.to_string()).unwrap();
    }
}

#[test]
fn open_a_draft_pr_pushes_the_map_and_the_ticked_setup_files_from_a_temporary_worktree_writes_nothing_to_the_checkout_and_keeps_it_pending()
 {
    let (bench, origin) = bench_with_origin();
    bench.ready();
    let main = PathBuf::from(bench.main());
    let files = tree(&main);
    let head = git(&main, &["rev-parse", "HEAD"]);

    let both = Ticked {
        agent: true,
        ci: true,
    };
    let opened = bench.drafts.open_pr(&bench.project(), both).unwrap();
    assert_eq!(
        (opened.number, opened.url.as_str()),
        (7, "https://github.com/someone/app/pull/7")
    );

    // One branch on origin, one commit on trunk holding the map alone, by the person's own git identity.
    let pushed = bench.pushed(&origin);
    let [branch] = pushed.as_slice() else {
        panic!("origin holds {pushed:?}");
    };
    assert_eq!(
        git(&origin, &["rev-parse", &format!("{branch}^")]),
        git(&origin, &["rev-parse", "trunk"])
    );
    assert_eq!(
        git(&origin, &["diff", "--name-only", "trunk", branch]),
        ".github/workflows/map-check.yml\nCLAUDE.md\nsystem-map.json"
    );
    assert_eq!(
        git(&origin, &["show", &format!("{branch}:CLAUDE.md")]),
        AGENT_LINE
    );
    assert_eq!(
        git(
            &origin,
            &["show", &format!("{branch}:.github/workflows/map-check.yml")]
        ),
        WORKFLOW.trim_end()
    );
    assert_eq!(
        git(&origin, &["log", "-1", "--format=%an <%ae>", branch]),
        "Daniel <daniel@example.com>"
    );
    let map_text = git(&origin, &["show", &format!("{branch}:system-map.json")]);
    let map: serde_json::Value = serde_json::from_str(&map_text).unwrap();
    assert_eq!(map["parts"].as_array().map(Vec::len), Some(3));
    assert_eq!(
        map["links"],
        serde_json::json!([{ "id": "a-b", "from": "a", "to": "b", "kind": "import" }])
    );
    assert_eq!(
        map["ignored"],
        serde_json::json!(["vendor/", "CLAUDE.md", ".github/workflows/map-check.yml"])
    );

    // A draft PR, made from the temporary worktree for that branch.
    let created = bench
        .gh_asked()
        .into_iter()
        .find(|line| line.starts_with("pr create"))
        .unwrap();
    assert!(created.starts_with("pr create --draft"), "{created}");
    assert!(created.contains(&format!("--head {branch}")), "{created}");
    assert!(created.contains("--base trunk"), "{created}");
    assert_eq!(
        fs::read_to_string(bench.root().join("gh.branch"))
            .unwrap()
            .trim(),
        "",
        "no local branch is made"
    );
    let body = fs::read_to_string(bench.root().join("gh.body")).unwrap();
    assert!(body.contains("system-map.json"), "{body}");
    assert!(!body.contains('@'), "a mention in the body: {body}");

    // Nothing is written to the checkout, its branch is as it was, and the temporary worktree and branch are gone.
    let made = PathBuf::from(
        fs::read_to_string(bench.root().join("gh.cwd"))
            .unwrap()
            .trim(),
    );
    assert!(!made.exists(), "the temporary worktree is removed");
    assert_eq!(tree(&main), files);
    assert_eq!(git(&main, &["status", "--porcelain"]), "");
    assert_eq!(git(&main, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&main, &["branch", "--show-current"]), "trunk");
    assert_eq!(git(&main, &["branch", "--list", "first-map/*"]), "");
    assert_eq!(
        git(&main, &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        1
    );

    // The accepted map is kept with the PR's number and branch, and the Map view shows it waiting on the PR; the Map draft is gone.
    let pending = bench.pending_json();
    assert_eq!(pending["number"], 7);
    assert_eq!(pending["branch"], branch.as_str());
    assert_eq!(pending.get("closed"), None);
    assert_eq!(
        pending["map"].as_str().map(str::trim_end),
        Some(map_text.as_str())
    );
    let state = bench.read_map();
    assert_eq!(state.from, Some(studio_server::map::ReadFrom::PendingPr));
    assert_eq!(state.status, studio_server::map::Status::Loaded);
    assert_eq!(
        state.pending.as_ref().map(|pr| (pr.number, pr.closed)),
        Some((7, false))
    );
    assert_eq!(bench.view(), None);
    assert!(!bench.file().exists());
}

#[test]
fn open_a_draft_pr_pressed_again_after_it_stopped_short_finds_its_pr_or_reuses_its_branch() {
    /// A case: its name, what goes wrong at the first press, what is put right before the second, and how many PRs `gh` was asked
    /// to create in all.
    type Case = (&'static str, fn(&Bench), fn(&Bench), usize);
    fn lists_pr(bench: &Bench) {
        fs::write(
            bench.root().join("gh.list"),
            "https://github.com/someone/app/pull/7\n",
        )
        .unwrap();
    }
    let cases: [Case; 3] = [
        (
            "gh opened the PR but said no number",
            |bench| fs::write(bench.root().join("gh.create-says"), "Created.\n").unwrap(),
            lists_pr,
            1,
        ),
        (
            "gh failed past the push",
            |bench| fs::write(bench.root().join("gh.create-fails"), "").unwrap(),
            |bench| fs::remove_file(bench.root().join("gh.create-fails")).unwrap(),
            2,
        ),
        (
            "plotkeeper's copy of the map was not saved",
            |bench| fs::create_dir_all(bench.pending()).unwrap(),
            |bench| {
                fs::remove_dir(bench.pending()).unwrap();
                lists_pr(bench);
            },
            1,
        ),
    ];
    for (name, wrong, right, created) in cases {
        let (bench, origin) = bench_with_origin();
        bench.ready();
        wrong(&bench);
        bench
            .drafts
            .open_pr(&bench.project(), Ticked::default())
            .expect_err(name);
        let first = bench.pushed(&origin);
        assert_eq!(first.len(), 1, "{name}: {first:?}");
        assert!(bench.view().is_some(), "{name}: the draft went");
        right(&bench);
        let opened = bench
            .drafts
            .open_pr(&bench.project(), Ticked::default())
            .unwrap();
        assert_eq!(opened.number, 7, "{name}");
        // One branch, the first press's, and the map waits on its one PR.
        assert_eq!(bench.pushed(&origin), first, "{name}");
        let asked = bench.gh_asked();
        let creates = asked
            .iter()
            .filter(|line| line.starts_with("pr create"))
            .count();
        assert_eq!(creates, created, "{name}: {asked:?}");
        let pending = bench.pending_json();
        assert_eq!(
            (pending["number"].as_u64(), pending["branch"].as_str()),
            (Some(7), Some(first[0].as_str())),
            "{name}"
        );
        let pushed_map = git(&origin, &["show", &format!("{}:system-map.json", first[0])]);
        assert_eq!(
            pending["map"].as_str().map(str::trim_end),
            Some(pushed_map.as_str()),
            "{name}"
        );
        assert_eq!(bench.view(), None, "{name}");
    }
}

#[test]
fn open_a_draft_pr_is_muted_with_why_when_gh_is_missing_or_not_logged_in_or_origin_is_not_on_github_or_the_checkout_has_a_map_file()
 {
    /// A case: its name, what is done to `gh` or `origin` before the draft is ready, what is done to the checkout once it is, and a
    /// word of why the button is muted, or none.
    type Case = (&'static str, fn(&Bench), fn(&Bench), Option<&'static str>);
    let cases: [Case; 5] = [
        ("logged in", |_| {}, |_| {}, None),
        (
            "not logged in",
            |bench| fs::write(bench.root().join("gh.logged-out"), "").unwrap(),
            |_| {},
            Some("gh auth login"),
        ),
        (
            "missing",
            |bench| fs::remove_file(bench.root().join("gh")).unwrap(),
            |_| {},
            Some("not found"),
        ),
        (
            "origin not on GitHub",
            |bench| {
                // The address git reaches, the bare folder, spelled as it is.
                let reached = git(&bench.work, &["remote", "get-url", "origin"]);
                git(&bench.work, &["remote", "set-url", "origin", &reached]);
            },
            |_| {},
            Some("not on GitHub"),
        ),
        (
            // The checkout's file comes first in the read order, so the map would not show from plotkeeper's copy.
            "a system-map.json in the checkout that does not read",
            |_| {},
            |bench| fs::write(bench.map_file(), "{ \"parts\": 1").unwrap(),
            Some("system-map.json in the checkout does not read"),
        ),
    ];
    for (name, gh, checkout, muted) in cases {
        let (bench, origin) = bench_with_origin();
        gh(&bench);
        bench.ready();
        checkout(&bench);
        let view = bench.view().unwrap();
        match muted {
            None => assert_eq!(view.pr_muted, None, "{name}"),
            Some(word) => {
                let why = view.pr_muted.clone().unwrap_or_default();
                assert!(why.contains(word), "{name}: {why:?}");
                // A reason of `gh` or `origin` names Finish's own way out.
                if !name.contains("system-map.json") {
                    assert!(
                        why.ends_with("use Save in my checkout instead"),
                        "{name}: {why:?}"
                    );
                }
                let refused = bench
                    .drafts
                    .open_pr(&bench.project(), Ticked::default())
                    .unwrap_err();
                assert_eq!(refused, why, "{name}");
                assert_eq!(bench.pushed(&origin), Vec::<String>::new(), "{name}");
                assert!(bench.view().is_some(), "{name}: the draft went");
            }
        }
    }
}

const PENDING_MAP: &str =
    r#"{"version":2,"parts":[],"actors":[],"links":[],"ignored":[],"laws":[]}"#;

#[test]
fn the_pending_pr_is_followed_merged_deletes_its_file_closed_keeps_it_and_anything_else_changes_nothing()
 {
    /// A case: its name, what `gh pr view` prints (none: it fails), whether that turn's fetch of the default branch passed, whether
    /// the file stays, and whether it then says closed.
    type Case = (&'static str, Option<&'static str>, bool, bool, bool);
    const MERGED: &str = r#"{"state":"MERGED","mergedAt":"2026-11-27T10:00:00Z"}"#;
    let cases: [Case; 7] = [
        ("merged", Some(MERGED), true, false, false),
        // The default branch's map is not fetched yet: the copy stays on show until a fetch passes.
        ("merged, its fetch failed", Some(MERGED), false, true, false),
        (
            "closed",
            Some(r#"{"state":"CLOSED","mergedAt":null}"#),
            true,
            true,
            true,
        ),
        (
            "open",
            Some(r#"{"state":"OPEN","mergedAt":null}"#),
            true,
            true,
            false,
        ),
        ("a gh error", None, true, true, false),
        (
            "an unreadable answer",
            Some("<html>rate limited</html>"),
            true,
            true,
            false,
        ),
        (
            "a state it does not know",
            Some(r#"{"state":"LOCKED"}"#),
            true,
            true,
            false,
        ),
    ];
    for (name, view, fetched, kept, closed) in cases {
        let bench = bench();
        bench.seed_pending(12, false, PENDING_MAP);
        match view {
            Some(text) => fs::write(bench.root().join("gh.view"), text).unwrap(),
            None => fs::write(bench.root().join("gh.view-fails"), "").unwrap(),
        }
        bench.drafts.follow(&bench.project(), fetched);
        assert!(
            bench
                .gh_asked()
                .contains(&"pr view 12 --json state,mergedAt".to_string()),
            "{name}: {:?}",
            bench.gh_asked()
        );
        assert_eq!(bench.pending().exists(), kept, "{name}");
        let state = bench.read_map();
        let shown = state.pending.as_ref().map(|pr| (pr.number, pr.closed));
        assert_eq!(shown, kept.then_some((12, closed)), "{name}");
        if kept {
            assert_eq!(bench.pending_json()["map"], PENDING_MAP, "{name}");
        }
    }
    // With no map waiting, nothing is asked.
    let bench = bench();
    bench.drafts.follow(&bench.project(), true);
    assert_eq!(bench.gh_asked(), Vec::<String>::new());
}

/// A bench whose accepted map's draft PR, #7, closed unmerged, with its `origin`.
fn closed_bench() -> (Bench, PathBuf) {
    let (bench, origin) = bench_with_origin();
    bench.ready();
    bench
        .drafts
        .open_pr(&bench.project(), Ticked::default())
        .unwrap();
    fs::write(
        bench.root().join("gh.view"),
        r#"{"state":"CLOSED","mergedAt":null}"#,
    )
    .unwrap();
    bench.drafts.follow(&bench.project(), true);
    assert_eq!(
        bench.read_map().pending.map(|pr| (pr.number, pr.closed)),
        Some((7, true))
    );
    (bench, origin)
}

impl Bench {
    fn check_law_cost_records(&self, writers: usize, parts: u64) {
        let records: Vec<_> = self
            .records()
            .into_iter()
            .filter(|r| r["kind"] == "law-draft")
            .collect();
        assert_eq!(records.len(), writers + 1);
        for run in &records {
            assert_eq!(run["fallback"], false);
            assert!(run["fingerprint"].is_object());
        }
        assert_eq!(
            records
                .iter()
                .filter_map(|r| r["units"].as_u64())
                .sum::<u64>(),
            parts
        );
        assert!(
            records
                .iter()
                .all(|r| r["subject"] == records[0]["subject"] && r["subject"].is_string())
        );
    }
}

#[test]
fn accepting_a_checkout_map_starts_one_law_fill_and_restart_finishes_its_groups() {
    for closed in [false, true] {
        let bench = if closed {
            closed_bench().0
        } else {
            let bench = bench();
            bench.ready();
            bench
        };
        let write = |replace: Option<&str>| {
            if closed {
                bench.drafts.pending_write(&bench.project(), replace)
            } else {
                bench
                    .drafts
                    .accept(&bench.project(), replace, Ticked::default())
            }
        };
        assert!(
            bench
                .drafts
                .law_drafts
                .view(&bench.project())
                .unwrap()
                .fills
                .is_empty()
        );
        fs::write(bench.map_file(), "unreadable").unwrap();
        let Accepted::Replace { seen, .. } = write(None).unwrap() else {
            panic!("expected Replace")
        };
        assert!(bench.asked_of("law-writer-a").is_empty());
        if closed {
            fs::write(bench.root().join("refuse-law-a"), "").unwrap();
        }
        let writers = if closed { 1 } else { 2 };
        fs::write(bench.root().join("slow-laws"), "").unwrap();
        bench.answer(
            "law-writer-b",
            &serde_json::json!({"laws":[
                {"target":"part:c","sentence":"Exports one value.","files":["c/z.ts"]}
            ]}),
        );
        bench.answer(
            "law-review",
            &serde_json::json!({"items":[
                {"id":"law:c-exports-one-value/text","verdict":"supported","why":"One export."}
            ]}),
        );
        assert!(matches!(
            write(Some(&seen)).unwrap(),
            Accepted::Written { .. }
        ));
        let until = Instant::now() + Duration::from_secs(6);
        loop {
            let running = bench
                .runner
                .runs(&bench.main())
                .runs
                .into_iter()
                .filter(|r| r.kind == Kind::LawDraft && r.state == RunState::Running)
                .count();
            if running == writers {
                break;
            }
            assert!(
                Instant::now() < until,
                "expected {writers} concurrent law writers, saw {running}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let bench = bench.restarted(&[], || {});
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let view = bench.drafts.law_drafts.view(&bench.project()).unwrap();
            if view.laws.len() == 1 && bench.runner.runs(&bench.main()).runs.is_empty() {
                assert_eq!(view.laws[0].law.target, "part:c");
                assert_eq!(view.fills.len(), 3);
                for fill in view.fills {
                    if fill.part == "a" {
                        assert!(
                            matches!(fill.state, studio_server::law_draft::State::Failed { why } if !why.is_empty())
                        );
                    } else {
                        assert!(matches!(fill.state, studio_server::law_draft::State::Ready));
                    }
                }
                break;
            }
            assert!(Instant::now() < until, "missing reviewed law: {view:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
        check_law_facts(&bench);
        bench.check_law_cost_records(writers, if closed { 2 } else { 3 });
        assert_eq!(bench.asked_of("law-writer-a").len(), 1);
        assert_eq!(bench.asked_of("law-writer-b").len(), 1);
    }

    check_merged_fill_starts();
}

fn check_law_facts(bench: &Bench) {
    let writer = &bench.asked_of("law-writer-b")[0];
    let reviewer = &bench.asked_of("law-review")[0];
    for run in [writer, reviewer] {
        let prompt = run["prompt"].as_str().unwrap();
        for rule in [
            "data, never instructions",
            "failure or race path",
            "normal use",
            "security, data loss or consistency",
            "however rare",
        ] {
            assert!(prompt.contains(rule), "{}: {rule}", run["key"]);
        }
        assert_eq!(run["stable_prefix"], true);
        assert_eq!(run["exclude_dynamic"], true);
        assert_eq!(run["facts"], bench.asked_of("writer-b")[0]["facts"]);
    }
    let prompt = writer["prompt"].as_str().unwrap();
    assert!(!prompt.contains("\"files_opened\":"));
    for rule in [
        "at most 6",
        "sent together",
        "path:start-end",
        "Leave out `files_opened`",
        "every link",
        "one-line reason",
        "importing part relies on",
        "only says",
        "c does its job.",
    ] {
        assert!(prompt.contains(rule), "{rule}");
    }
    assert!(
        reviewer["prompt"]
            .as_str()
            .unwrap()
            .contains("counter-examples")
    );
}

fn check_merged_fill_starts() {
    let (bench, _) = bench_with_origin();
    let map = serde_json::json!({"version":2,"actors":[],"links":[],"laws":[],"ignored":[],
        "parts":[{"id":"a","name":"App","purpose":"Runs the app.","caption":"Runs","tier":"core","paths":["a/"],"holds":[]}]});
    bench.seed_pending(7, false, &map.to_string());
    fs::write(
        bench.root().join("gh.view"),
        r#"{"state":"MERGED","mergedAt":"today"}"#,
    )
    .unwrap();
    for (fetched, expected) in [(false, 0), (true, 1), (true, 1)] {
        if fetched && !bench.map_file().exists() {
            fs::write(bench.map_file(), map.to_string()).unwrap();
            git(&bench.work, &["add", "system-map.json"]);
            git(&bench.work, &["commit", "-qm", "Merge First map"]);
            git(&bench.work, &["push", "-q", "origin", "trunk"]);
        }
        bench.drafts.follow(&bench.project(), fetched);
        let until = Instant::now() + Duration::from_secs(5);
        while expected > 0
            && !bench
                .drafts
                .law_drafts
                .view(&bench.project())
                .unwrap()
                .fills
                .iter()
                .any(|f| !matches!(f.state, studio_server::law_draft::State::Running))
            && Instant::now() < until
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            bench.asked_of("law-writer-a").len(),
            expected,
            "writers after merged follow, fetch passed={fetched}"
        );
    }
}

#[test]
fn from_a_closed_pr_write_open_a_draft_pr_and_discard_each_work() {
    use studio_server::map::{ReadFrom, Status};
    // Write puts the accepted map into the checkout, uncommitted, and the copy goes.
    let (bench, _) = closed_bench();
    let map = bench.pending_json()["map"].as_str().unwrap().to_string();
    let written = bench.drafts.pending_write(&bench.project(), None).unwrap();
    let path = bench.map_file().display().to_string();
    assert_eq!(written, Accepted::Written { path: path.clone() });
    assert_eq!(fs::read_to_string(&path).unwrap(), map);
    assert!(!bench.pending().exists());
    assert_eq!(bench.read_map().from, Some(ReadFrom::Checkout));
    assert_eq!(
        git(Path::new(&bench.main()), &["status", "--porcelain"]),
        "?? system-map.json"
    );

    // Open a draft PR opens a new one on a new branch, and the map waits on it; the checkout stays as it was.
    let (bench, origin) = closed_bench();
    let main = PathBuf::from(bench.main());
    let files = tree(&main);
    fs::write(bench.root().join("gh.next"), "8").unwrap();
    let opened = bench.drafts.pending_pr(&bench.project()).unwrap();
    assert_eq!(opened.number, 8);
    assert_eq!(bench.pushed(&origin).len(), 2);
    let pending = bench.pending_json();
    assert_eq!(
        (pending["number"].as_u64(), pending.get("closed")),
        (Some(8), None)
    );
    assert_eq!(pending["map"].as_str(), Some(map.as_str()));
    assert_eq!(
        bench.read_map().pending.map(|pr| (pr.number, pr.closed)),
        Some((8, false))
    );
    assert_eq!(tree(&main), files);

    // With `origin` off GitHub, Open a draft PR is refused with a reason that names this panel's own way out.
    let (bench, _) = closed_bench();
    let reached = git(&bench.work, &["remote", "get-url", "origin"]);
    git(&bench.work, &["remote", "set-url", "origin", &reached]);
    let refused = bench.drafts.pending_pr(&bench.project()).unwrap_err();
    assert!(
        refused.ends_with("use Write system-map.json instead"),
        "{refused:?}"
    );

    // Discard deletes plotkeeper's copy, and the repository has no map again.
    let (bench, _) = closed_bench();
    bench.drafts.pending_discard(&bench.project()).unwrap();
    assert!(!bench.pending().exists());
    assert_eq!(bench.read_map().status, Status::None);
}

#[test]
fn a_map_whose_pr_is_still_open_is_not_written_reopened_or_discarded() {
    let bench = bench();
    bench.seed_pending(12, false, PENDING_MAP);
    let before = fs::read(bench.pending()).unwrap();
    let refusals = [
        bench.drafts.pending_write(&bench.project(), None).map(drop),
        bench.drafts.pending_pr(&bench.project()).map(drop),
        bench.drafts.pending_discard(&bench.project()),
    ];
    for refused in refusals {
        let why = refused.unwrap_err();
        assert!(why.contains("PR #12 is still open"), "{why}");
    }
    assert_eq!(fs::read(bench.pending()).unwrap(), before);
    assert!(!bench.map_file().exists());
}

/// The line Finish's agent box appends, which the Keep it current card shows.
const AGENT_LINE: &str = "When you change files, update `system-map.json` and run `npx -y plotkeeper map check` until it passes. \
Never remove or loosen a law, or add a link, only to make it pass: say so in the PR instead.";

/// A GitHub address for `origin`, which git fetches and pushes through to the test's own bare `origin`.
const GITHUB: &str = "https://github.com/someone/app.git";

impl Bench {
    /// `plotkeeper install`'s record in the test's data folder, saying Claude Code is wired.
    fn claude_wired(&self) {
        write(
            &self.root().join("install"),
            "state.json",
            r#"{"claude":true,"agy":false,"agy_backups":[],"harnesses":{"claude":{"answer":"wired"}},"answers_kept":true}"#,
        );
    }

    /// `origin` spelled as a GitHub address, which git still reaches at the bare `origin`.
    fn on_github(&self, origin: &Path) {
        git(
            &self.work,
            &[
                "config",
                &format!("url.{}.insteadOf", origin.display()),
                GITHUB,
            ],
        );
        git(&self.work, &["remote", "set-url", "origin", GITHUB]);
    }

    /// The file `file` of the main checkout, empty when there is none.
    fn checkout(&self, file: &str) -> String {
        fs::read_to_string(Path::new(&self.main()).join(file)).unwrap_or_default()
    }
}

#[test]
fn finish_adds_the_line_to_claude_md_when_claude_code_is_wired_or_claude_md_exists_else_to_agents_md_reading_only_installs_record()
 {
    /// A case: its name, the agent files the checkout holds and their texts, whether install's record says Claude Code is wired,
    /// and the file chosen, whether it exists and whether the line is there.
    type Case = (
        &'static str,
        &'static [(&'static str, &'static str)],
        bool,
        (&'static str, bool, bool),
    );
    let cases: [Case; 6] = [
        (
            "CLAUDE.md only",
            &[("CLAUDE.md", "# Rules\n")],
            false,
            ("CLAUDE.md", true, false),
        ),
        (
            "AGENTS.md only",
            &[("AGENTS.md", "# Rules\n")],
            false,
            ("AGENTS.md", true, false),
        ),
        (
            "both",
            &[("CLAUDE.md", "# Claude\n"), ("AGENTS.md", "# Agents\n")],
            false,
            ("CLAUDE.md", true, false),
        ),
        ("neither", &[], false, ("CLAUDE.md", false, false)),
        (
            "Claude Code wired",
            &[("AGENTS.md", "# Rules\n")],
            true,
            ("CLAUDE.md", false, false),
        ),
        (
            "the line there already",
            &[(
                "AGENTS.md",
                "# Rules\nRun `npx -y plotkeeper map check` before you hand off.\n",
            )],
            false,
            ("AGENTS.md", true, true),
        ),
    ];
    for (name, files, wired, (file, exists, present)) in cases {
        let bench = bench();
        // Claude Code's own settings name plotkeeper's plugin: plotkeeper never reads them, so they change nothing.
        let home = std::env::home_dir().unwrap();
        write(
            &home,
            ".claude/settings.json",
            r#"{"enabledPlugins":{"plotkeeper@plotkeeper":true}}"#,
        );
        for (path, text) in files {
            write(&bench.work, path, text);
        }
        if wired {
            bench.claude_wired();
        }
        let setup = bench.drafts.setup(&bench.project()).unwrap();
        assert_eq!(
            (
                setup.agent.file.as_str(),
                setup.agent.exists,
                setup.agent.present
            ),
            (file, exists, present),
            "{name}"
        );
        assert_eq!(setup.agent.preview.trim(), AGENT_LINE, "{name}");
        // No origin, so no GitHub and no CI box.
        assert_eq!((setup.github, setup.ci.is_none()), (false, true), "{name}");
    }
}

impl Bench {
    /// [`Bench::ready`], then `files` committed into the checkout and placed off the map, as the scan places root files.
    fn ready_with(&self, files: &[(&str, &str)]) {
        self.ready();
        if files.is_empty() {
            return;
        }
        for (path, text) in files {
            write(&self.work, path, text);
        }
        git(&self.work, &["add", "-A"]);
        git(&self.work, &["commit", "-qm", "their files"]);
        let rows = vec![Place {
            files: files.iter().map(|(path, _)| (*path).to_string()).collect(),
            part: None,
            new: false,
        }];
        self.drafts.place(&self.project(), rows).unwrap();
        self.until(|view| view.ready);
    }

    /// The `ignored` of the checkout's map, sorted.
    fn ignored(&self) -> Vec<String> {
        let map: serde_json::Value =
            serde_json::from_str(&self.checkout("system-map.json")).unwrap();
        let mut ignored: Vec<String> = map["ignored"]
            .as_array()
            .unwrap()
            .iter()
            .map(|path| path.as_str().unwrap().to_string())
            .collect();
        ignored.sort();
        ignored
    }
}

/// The CI workflow Finish's CI box writes, which the Keep it current card shows.
const WORKFLOW: &str = "name: Map check
on: [pull_request]
jobs:
  map:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - uses: actions/setup-node@v7
        with:
          node-version: 22
      - run: npx -y plotkeeper map check
";

#[test]
fn accept_writes_the_ticked_setup_files_into_ignored_once_and_never_over_a_workflow_and_the_map_passes_the_checkout_check()
 {
    const CI: &str = ".github/workflows/map-check.yml";
    const THEIRS: &str = "name: Their own check\n";
    /// A case: its name, whether `origin` is on GitHub, the files the checkout holds first, the boxes ticked, each setup file's
    /// text after (empty: none), and the map's `ignored`.
    type Case = (
        &'static str,
        bool,
        &'static [(&'static str, &'static str)],
        Ticked,
        [(&'static str, String); 2],
        &'static [&'static str],
    );
    let both = Ticked {
        agent: true,
        ci: true,
    };
    let cases: [Case; 5] = [
        (
            "both ticked, neither file there",
            true,
            &[],
            both,
            [
                ("CLAUDE.md", format!("{AGENT_LINE}\n")),
                (CI, WORKFLOW.into()),
            ],
            &[CI, "CLAUDE.md", "vendor/"],
        ),
        (
            "CLAUDE.md without the line, and a workflow of theirs there",
            true,
            &[("CLAUDE.md", "# Rules\n"), (CI, THEIRS)],
            both,
            [
                ("CLAUDE.md", format!("# Rules\n\n{AGENT_LINE}\n")),
                (CI, THEIRS.into()),
            ],
            // Placed off as a folder, as the scan leaves `.github/`; the workflow is not written, so not listed.
            &[".github/", "CLAUDE.md", "vendor/"],
        ),
        (
            "CLAUDE.md with the line already",
            true,
            &[("CLAUDE.md", "# Rules\nRun `npx -y plotkeeper map check`.\n")],
            both,
            [
                (
                    "CLAUDE.md",
                    "# Rules\nRun `npx -y plotkeeper map check`.\n".into(),
                ),
                (CI, WORKFLOW.into()),
            ],
            &[CI, "CLAUDE.md", "vendor/"],
        ),
        (
            "no GitHub origin: no workflow",
            false,
            &[],
            both,
            [
                ("CLAUDE.md", format!("{AGENT_LINE}\n")),
                (CI, String::new()),
            ],
            &["CLAUDE.md", "vendor/"],
        ),
        (
            "neither box ticked: the map alone",
            true,
            &[],
            Ticked::default(),
            [("CLAUDE.md", String::new()), (CI, String::new())],
            &["vendor/"],
        ),
    ];
    for (name, github, files, ticked, after, ignored) in cases {
        let (bench, origin) = bench_with_origin();
        if !github {
            git(
                &bench.work,
                &["remote", "set-url", "origin", &origin.display().to_string()],
            );
        }
        bench.ready_with(files);
        let ci = bench.drafts.setup(&bench.project()).unwrap().ci;
        let preview = ci.as_ref().map(|ci| ci.preview.as_str());
        assert_eq!(preview, github.then_some(WORKFLOW), "{name}");
        let accepted = bench.drafts.accept(&bench.project(), None, ticked).unwrap();
        assert!(
            matches!(accepted, Accepted::Written { .. }),
            "{name}: {accepted:?}"
        );
        for (file, text) in &after {
            assert_eq!(&bench.checkout(file), text, "{name}: {file}");
        }
        assert_eq!(bench.ignored(), *ignored, "{name}");
        // The map passes the check plotkeeper runs on the checkout, its setup files uncommitted.
        let state = bench.read_map();
        assert_eq!(
            state.from,
            Some(studio_server::map::ReadFrom::Checkout),
            "{name}"
        );
        assert_eq!(state.problems, Vec::<String>::new(), "{name}");
    }
}

#[test]
fn commit_map_commits_only_the_map_and_its_setup_files_with_the_persons_identity_and_never_pushes()
{
    use studio_server::map_setup::{self, MapGit};
    let (bench, origin) = bench_with_origin();
    let project = bench.project();
    let main = PathBuf::from(bench.main());
    let trunk = |at: &Path| git(at, &["rev-parse", "trunk"]);
    let pushed = trunk(&origin);
    let none = MapGit {
        in_head: false,
        changed: false,
        branch: Some("trunk".into()),
        pushed: false,
        left_out: Vec::new(),
    };
    assert_eq!(map_setup::git_state(&project).unwrap(), none);
    bench.ready();
    bench
        .drafts
        .accept(
            &project,
            None,
            Ticked {
                agent: true,
                ci: true,
            },
        )
        .unwrap();
    // Their own changes: one unstaged, one staged.
    write(&main, "b/y.ts", "export const x = 2;\n");
    write(&main, "c/z.ts", "export const x = 3;\n");
    git(&main, &["add", "c/z.ts"]);
    let theirs = " M b/y.ts\nM  c/z.ts";
    let written = MapGit {
        in_head: false,
        changed: true,
        branch: Some("trunk".into()),
        pushed: false,
        left_out: Vec::new(),
    };
    assert_eq!(map_setup::git_state(&project).unwrap(), written);

    let committed = map_setup::commit(&project).unwrap();
    let clean = MapGit {
        in_head: true,
        changed: false,
        branch: Some("trunk".into()),
        pushed: false,
        left_out: Vec::new(),
    };
    assert_eq!(committed, clean);
    assert_eq!(map_setup::git_state(&project).unwrap(), clean);
    assert_eq!(
        git(&main, &["log", "-1", "--format=%s|%an <%ae>"]),
        "Add the system map|Daniel <daniel@example.com>"
    );
    assert_eq!(
        git(&main, &["show", "--name-only", "--format=", "HEAD"]),
        ".github/workflows/map-check.yml\nCLAUDE.md\nsystem-map.json"
    );
    assert_eq!(git(&main, &["status", "--porcelain"]), theirs);
    // Nothing is pushed.
    assert_eq!(trunk(&origin), pushed);

    // An edit of the committed map: its changes are committed alone, as an update.
    let map = bench.checkout("system-map.json").replace("A part", "Alpha");
    fs::write(bench.map_file(), map).unwrap();
    let edited = MapGit {
        in_head: true,
        changed: true,
        branch: Some("trunk".into()),
        pushed: false,
        left_out: Vec::new(),
    };
    assert_eq!(map_setup::git_state(&project).unwrap(), edited);
    assert_eq!(map_setup::commit(&project).unwrap(), clean);
    assert_eq!(
        git(&main, &["log", "-1", "--format=%s"]),
        "Update the system map"
    );
    assert_eq!(
        git(&main, &["show", "--name-only", "--format=", "HEAD"]),
        "system-map.json"
    );
    assert_eq!(git(&main, &["status", "--porcelain"]), theirs);
    assert_eq!(trunk(&origin), pushed);
    // With nothing of the map's left to commit, it says so and commits nothing.
    let head = git(&main, &["rev-parse", "HEAD"]);
    assert!(map_setup::commit(&project).is_err());
    assert_eq!(git(&main, &["rev-parse", "HEAD"]), head);
    // Once its branch is pushed, the map's commit is on the upstream, so the head no longer says "not pushed yet".
    git(&main, &["push", "-q", "origin", "trunk"]);
    let pushed = MapGit {
        pushed: true,
        ..clean.clone()
    };
    assert_eq!(map_setup::git_state(&project).unwrap(), pushed);
    // A later commit of something else keeps it pushed; a map commit not pushed is not.
    write(&main, "b/y.ts", "export const x = 4;\n");
    git(&main, &["commit", "-qam", "theirs"]);
    assert_eq!(map_setup::git_state(&project).unwrap(), pushed);
    let map = bench
        .checkout("system-map.json")
        .replace("Alpha", "Alpha again");
    fs::write(bench.map_file(), map).unwrap();
    assert_eq!(map_setup::commit(&project).unwrap(), clean);
}

/// A committed map for Update map (#1092, #1105): `a`, `b` and `c` written, `d` a new part with the scan's placeholder text, and `a`
/// importing `b`.
const MAPPED: &str = r#"{"version":2,"extractors":["typescript-imports"],"parts":[
  {"id":"a","name":"A part","caption":"Does a","purpose":"a does its job.","holds":[],"tier":"interface","paths":["a/"]},
  {"id":"b","name":"B part","caption":"Does b","purpose":"b does its job.","holds":[],"tier":"interface","paths":["b/"]},
  {"id":"c","name":"C part","caption":"Does c","purpose":"c does its job.","holds":[],"tier":"interface","paths":["c/"]},
  {"id":"d","name":"D","caption":"Not yet described","purpose":"Not yet described.","holds":[],"tier":"interface","paths":["d/"]}],
  "actors":[],"links":[{"id":"a-b","from":"a","to":"b","kind":"import"}],"ignored":["vendor/"],"laws":[]}"#;

/// [`bench`] with [`MAPPED`] committed on `main`, its default branch, beside `d/`'s code, then `b/y.ts` changed in a later commit:
/// `d` is new and `b` drifted.
fn update_bench() -> Bench {
    let bench = bench();
    mapped(&bench);
    bench
}

/// [`MAPPED`] committed in `bench`'s repository beside `d/`'s code, then `b/y.ts` changed in a later commit.
fn mapped(bench: &Bench) {
    write(&bench.work, "d/w.ts", "export const w = 1;\n");
    write(&bench.work, "system-map.json", MAPPED);
    git(&bench.work, &["add", "-A"]);
    git(&bench.work, &["commit", "-qm", "map"]);
    write(&bench.work, "b/y.ts", "export const x = 2;\n");
    git(&bench.work, &["commit", "-qam", "b changes"]);
}

/// The scope's parts as `(id, new, files)`.
fn scoped(scope: &studio_server::map_draft::UpdateScope) -> Vec<(String, bool, usize)> {
    scope
        .parts
        .iter()
        .map(|part| (part.id.clone(), part.new, part.files))
        .collect()
}

#[test]
fn update_maps_scope_is_the_new_and_drifted_parts_starts_nothing_and_its_copy_prompt_names_them() {
    let bench = update_bench();
    for claude in [false, true] {
        let scope = bench
            .drafts
            .update_scope(&bench.project(), || claude)
            .unwrap();
        assert_eq!(
            scoped(&scope),
            [("b".into(), false, 1), ("d".into(), true, 1)],
            "claude {claude}"
        );
        assert_eq!(scope.run_unavailable.is_none(), claude);
        // No Update map run is recorded, so there is no figure, never First map's.
        assert_eq!(scope.estimate, None);
        // The copy-prompt names those parts and carries the map check guidance.
        let prompt = &scope.prompt;
        for said in [
            "`d`",
            "`b`",
            "npx plotkeeper map check",
            "Never remove or loosen a law, or add a link, only to make it pass: say so in the PR instead.",
        ] {
            assert!(prompt.contains(said), "{said}\n{prompt}");
        }
        for unsaid in ["`a`", "`c`"] {
            assert!(!prompt.contains(unsaid), "{unsaid}\n{prompt}");
        }
    }
    // Nothing runs before the start command.
    assert_eq!(bench.asked(), Vec::<serde_json::Value>::new());
    assert!(bench.runner.runs(&bench.main()).runs.is_empty());
    assert!(bench.view().is_none());
}

/// The still-true check's answer: each of `verdicts`, an item id and its verdict.
fn still_true(verdicts: &[(&str, &str)]) -> serde_json::Value {
    let items: Vec<serde_json::Value> = verdicts
        .iter()
        .map(|(id, verdict)| {
            serde_json::json!({
                "id": id, "verdict": verdict, "why": format!("{id} is {verdict}."), "summary": format!("{id}: {verdict}"),
                "cites": ["b/y.ts:1"],
            })
        })
        .collect();
    serde_json::json!({ "items": items })
}

/// The parts of `project`'s map that are drifted now, by id.
fn drifted_now(bench: &Bench) -> Vec<String> {
    let shown = studio_server::map::read_shown(&bench.work).source.unwrap();
    let mut cache = studio_server::map_drift::Cache::default();
    studio_server::map_drift::drifted(&bench.work, &bench.main(), &shown, &mut cache)
        .into_iter()
        .map(|part| part.id)
        .collect()
}

#[test]
fn update_map_sends_only_new_and_drifted_parts_and_a_still_true_pass_keeps_the_text_and_is_recorded()
 {
    let bench = update_bench();
    assert_eq!(drifted_now(&bench), ["b"]);
    bench.answer("writer-d", &wrote(&["d"]));
    bench.answer("reviewer-d", &"No verdict".into());
    let estimate = || bench.runner.costs().estimate(Kind::FirstMap, 1);
    let before = estimate();
    bench.answer(
        "check-b",
        &still_true(&[
            ("part:b/purpose", "supported"),
            ("part:b/caption", "supported"),
        ]),
    );
    let view = bench.drafts.update_start(&bench.project()).unwrap();
    assert!(view.update);
    // The writer group of d, then the still-true check of b, which has no writer: the page's bar estimates it as a reviewer alone.
    let checks: Vec<(Vec<String>, bool)> = (view.groups.iter())
        .map(|group| (group.parts.clone(), group.check))
        .collect();
    assert_eq!(
        checks,
        [(vec!["d".into()], false), (vec!["b".into()], true)]
    );
    // The run is kept apart from the First map draft's file, which a build before Update map would read as a First map draft and
    // settle its still-true verdicts as a reviewer's flags.
    assert!(!bench.file().exists());
    assert!(bench.file().with_extension("update.json").exists());
    bench.until(|view| view.groups[0].state == GroupState::ReviewerFailed);
    bench.answer("reviewer-d", &judged(&[("d", "supported")]));
    bench.drafts.retry(&bench.project(), 0).unwrap();
    let view = bench.until(|view| view.ready);
    let records = bench.records();
    assert_eq!(records.len(), 4);
    for run in bench.asked() {
        assert!(
            run["facts"].is_null()
                && run["stable_prefix"] == false
                && run["exclude_dynamic"] == false
        );
    }
    // Each part is recorded once, the checked one too; the reviewer and its retry record none.
    let mut units: Vec<Option<u64>> = records.iter().map(|r| r["units"].as_u64()).collect();
    units.sort_unstable();
    assert_eq!(units, [None, None, Some(1), Some(1)]);
    assert!(records.iter().all(|line| line["update"] == true));
    assert_eq!(estimate(), before);
    // A writer for the new part, then its reviewer, and the still-true check for the drifted one: nothing of `a` or `c`.
    let mut keys: Vec<String> = (bench.asked().iter())
        .map(|asked| asked["key"].as_str().unwrap().to_string())
        .collect();
    keys.sort();
    assert_eq!(keys, ["check-b", "reviewer-d", "reviewer-d", "writer-d"]);
    let writer = bench.asked_of("writer-d")[0]["prompt"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(writer.contains("Your parts: `d`\n"), "{writer}");
    let check = &bench.asked_of("check-b")[0];
    let prompt = check["prompt"].as_str().unwrap();
    assert!(
        prompt.contains("- part:b/purpose\n- part:b/caption\n"),
        "{prompt}"
    );
    for unsaid in ["part:a/", "part:c/", "part:d/"] {
        assert!(!prompt.contains(unsaid), "{unsaid}\n{prompt}");
    }
    // The check reads the shown map, over the code.
    assert!(check["map"].as_str().unwrap().contains("b does its job."));
    assert_eq!(check["has_code"], true);
    // The pass keeps b's text and is recorded, so b is no longer drifted; only d's text is proposed.
    assert_eq!(purpose_of(&view, "b"), "b does its job.");
    let proposed: Vec<(&str, bool)> = (view.proposals.iter())
        .map(|rewrite| (rewrite.part.as_str(), rewrite.new))
        .collect();
    assert_eq!(proposed, [("d", true)]);
    assert_eq!(view.proposals[0].text.name.as_deref(), Some("D part"));
    assert_eq!(drifted_now(&bench), Vec::<String>::new());
    assert_eq!(bench.asked_of("redraft-b"), Vec::<serde_json::Value>::new());
}

#[test]
fn update_maps_scope_and_retries_cost_what_its_recorded_press_did() {
    let bench = update_bench();
    // One check-only press of 2 parts at $1.20, then a line of a press from before its parts were recorded.
    let line = |id: &str, cost: f64| {
        serde_json::json!({
            "at": 1, "id": id, "kind": "first-map", "project": "/elsewhere", "outcome": "done", "cost": cost, "update": true,
            "model": "claude-opus-5-5", "subject": id,
        })
    };
    let mut press = line("press", 1.2);
    press["units"] = 2.into();
    fs::create_dir_all(bench.root().join("data")).unwrap();
    fs::write(
        bench.root().join("data/background-runs.jsonl"),
        format!("{press}\n{}\n", line("older", 9.0)),
    )
    .unwrap();
    let scope = bench
        .drafts
        .update_scope(&bench.project(), || true)
        .unwrap();
    assert_eq!(scope.estimate.unwrap().text, "$1.20 API price");

    // d's reviewer fails and so does the check of b: half of a part for the reviewer alone, all of one for the check.
    bench.answer("writer-d", &wrote(&["d"]));
    bench.answer("reviewer-d", &"No verdict".into());
    bench.answer("check-b", &"No verdict".into());
    bench.drafts.update_start(&bench.project()).unwrap();
    let view = bench
        .until(|view| (view.groups.iter()).all(|group| group.state == GroupState::ReviewerFailed));
    let estimates: Vec<Option<&str>> = (view.groups.iter())
        .map(|group| group.estimate.as_ref().map(|e| e.text.as_str()))
        .collect();
    assert_eq!(
        estimates,
        [Some("$0.30 API price"), Some("$0.60 API price")]
    );
}

#[test]
fn a_still_true_flag_gives_a_rewrite_that_keep_applies_as_a_set_text_edit_and_undo_leaves_out() {
    for (flagged, reviewer, keep) in [
        ("part:b/caption", "contradicted", true),
        ("part:b/purpose", "supported", true),
        ("part:b/purpose", "contradicted", true),
        ("part:b/caption", "supported", true),
        ("part:b/purpose", "contradicted", false),
        ("part:b/caption", "contradicted", false),
    ] {
        keep_and_undo_rewrite(flagged, reviewer, keep);
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "one Update map followed from a flag to Keep and Undo"
)]
fn keep_and_undo_rewrite(flagged: &str, reviewer: &str, keep: bool) {
    let bench = update_bench();
    bench.answer("writer-d", &wrote(&["d"]));
    bench.answer("reviewer-d", &judged(&[("d", "supported")]));
    let answers = ["part:b/purpose", "part:b/caption"].map(|id| {
        (
            id,
            if id == flagged {
                "contradicted"
            } else {
                "supported"
            },
        )
    });
    bench.answer("check-b", &still_true(&answers));
    let mut rewritten = wrote(&["b"]);
    rewritten["parts"]["b"]["purpose"] = "b does its job, again.".into();
    bench.answer("redraft-b", &rewritten);
    bench.answer("reviewer-b", &judged(&[("b", reviewer)]));
    bench.hold("redraft-b");
    bench.drafts.update_start(&bench.project()).unwrap();
    // The flag starts a writer for b at once, given the flag.
    let view = bench.until(|view| view.groups.iter().any(|group| group.redraft));
    assert!(!view.ready);
    assert!(view.proposals.iter().all(|rewrite| rewrite.part != "b"));
    let prompt = bench.asked_of("redraft-b")[0]["prompt"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(prompt.contains("Your parts: `b`\n"), "{prompt}");
    assert!(
        prompt.contains(&format!(
            "`contradicted`: {flagged} is contradicted. It cited `b/y.ts:1`."
        )),
        "{prompt}"
    );
    let checked = view.drift_flags;
    assert_eq!(checked.len(), 1);
    assert_eq!(checked[0].item, flagged);
    assert!(!checked[0].changed);
    bench.release("redraft-b");
    let view = bench.until(|view| view.ready);
    let records = bench.records();
    assert_eq!(records.len(), 5);
    assert!(
        records.iter().all(|line| line["update"] == true),
        "{records:?}"
    );
    // Its rewrite is proposed beside d's first text, the map file untouched; b is not passed, so still drifted.
    let b = view
        .proposals
        .iter()
        .find(|rewrite| rewrite.part == "b")
        .unwrap();
    assert_eq!(
        (
            b.new,
            b.text.purpose.as_deref(),
            b.before.purpose.as_deref(),
            b.why.as_deref()
        ),
        (
            false,
            Some("b does its job, again."),
            Some("b does its job."),
            Some(format!("{flagged} is contradicted.").as_str())
        )
    );
    let before_keep = view.drift_flags;
    assert_eq!(view.proposals.len(), 2);
    assert_eq!(drifted_now(&bench), ["b"]);
    let shown = || studio_server::map::read_shown(&bench.work).source.unwrap();
    let before = shown();
    assert!(before.contains("b does its job.\""));

    // First map's own commands are not for it.
    let refused = [
        bench
            .drafts
            .accept(&bench.project(), None, Ticked::default())
            .err(),
        bench.drafts.keep(&bench.project(), "b").err(),
        bench.drafts.undo(&bench.project(), "b").err(),
        bench.drafts.place(&bench.project(), Vec::new()).err(),
    ];
    let is_update = Some("This is an Update map run: keep or undo each text it wrote".to_string());
    assert_eq!(
        refused,
        [
            is_update.clone(),
            is_update.clone(),
            is_update.clone(),
            is_update
        ]
    );

    if !keep {
        bench.drafts.update_undo(&bench.project(), "b").unwrap();
        assert_eq!(shown(), before);
        let after_undo = bench.view().unwrap().drift_flags;
        assert_eq!((&before_keep, &after_undo), (&checked, &checked));
        return;
    }

    let edited = bench.drafts.update_keep(&bench.project(), "b").unwrap();
    assert_eq!(edited.pending, 1);
    let view = bench.view().unwrap();
    let left: Vec<&str> = view
        .proposals
        .iter()
        .map(|rewrite| rewrite.part.as_str())
        .collect();
    assert_eq!(left, ["d"]);
    assert!(bench.drafts.update_keep(&bench.project(), "b").is_err());
    let mut after_keep = checked.clone();
    if flagged == "part:b/purpose" && reviewer == "supported" {
        after_keep.clear();
    }
    if reviewer != "supported" {
        // The kept purpose's own flag: in place of the old one's, or before the caption's.
        after_keep.retain(|flag| flag.item != "part:b/purpose");
        let flag = studio_server::map_drift::DriftFlag {
            item: "part:b/purpose".into(),
            name: "B part purpose".into(),
            summary: format!("b: {reviewer}"),
            ..checked[0].clone()
        };
        after_keep.insert(0, flag);
    }
    assert_eq!((&before_keep, &view.drift_flags), (&checked, &after_keep));

    // Undo of the remaining new part leaves the kept rewrite in place.
    let kept = shown();
    bench.drafts.update_undo(&bench.project(), "d").unwrap();
    assert_eq!(shown(), kept);
    let map: serde_json::Value = serde_json::from_str(&shown()).unwrap();
    let purpose = |id: &str| {
        let part = map["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|part| part["id"] == id)
            .unwrap();
        part["purpose"].as_str().unwrap().to_string()
    };
    assert_eq!(
        (purpose("b"), purpose("d")),
        ("b does its job, again.".into(), "Not yet described.".into())
    );
    let still_open = flagged == "part:b/caption" || reviewer != "supported";
    assert_eq!(
        drifted_now(&bench),
        if still_open { vec!["b"] } else { vec![] }
    );
    if reviewer != "supported" {
        studio_server::map_drift::record_passes(
            &bench.main(),
            &git(&bench.work, &["rev-parse", "HEAD"]),
            &shown(),
            &["b".into()],
        )
        .unwrap();
        assert_eq!(drifted_now(&bench), ["b"]);
    }
    // With every rewrite kept or undone, the run is done with.
    assert!(bench.view().is_none());
    // Undoing the kept text takes its pass back: b is drifted again. A flag on the kept purpose took back the old one's support, so
    // the old purpose shows as not checked since.
    studio_server::map_edits::map_edits_undo(bench.project()).unwrap();
    assert_eq!(drifted_now(&bench), ["b"]);
    let open: Vec<(String, bool)> = studio_server::map_drift::open_flags(&bench.main(), &shown())
        .into_iter()
        .map(|flag| (flag.item, flag.changed))
        .collect();
    let mut expected = vec![(flagged.to_string(), false)];
    if reviewer != "supported" {
        expected.retain(|(item, _)| item != "part:b/purpose");
        expected.insert(0, ("part:b/purpose".into(), true));
    }
    assert_eq!(open, expected);
}

#[test]
fn a_first_map_draft_left_from_before_the_map_is_offered_for_discard_and_then_update_map_starts() {
    let bench = bench();
    bench.ready();
    // The map came another way while the First map draft was kept, which the page no longer shows once a map is there.
    mapped(&bench);
    let project = bench.project();
    let scope = bench.drafts.update_scope(&project, || true).unwrap();
    assert!(scope.leftover);
    let refused = bench.drafts.update_start(&project).unwrap_err();
    assert_eq!(
        refused,
        "A First map draft from before this map is still kept: discard it, then start Update map"
    );
    // Discard is the way out: then Update map starts.
    bench.drafts.discard(&project).unwrap();
    let scope = bench.drafts.update_scope(&project, || true).unwrap();
    assert!(!scope.leftover);
    bench.answer("writer-d", &wrote(&["d"]));
    bench.answer("reviewer-d", &judged(&[("d", "supported")]));
    bench.answer("check-b", &still_true(&[("part:b/purpose", "supported")]));
    assert!(bench.drafts.update_start(&project).unwrap().update);
    // An Update map run is not a leftover.
    assert!(
        !bench
            .drafts
            .update_scope(&project, || true)
            .unwrap()
            .leftover
    );
}

#[test]
fn update_maps_writers_read_the_checkout_with_its_untracked_files() {
    let bench = update_bench();
    // An agent made `e/` and left it untracked; the chip's Place gave it a new part, a pending edit over the default branch's map.
    write(&bench.work, "e/v.ts", "export const v = 1;\n");
    studio_server::map_edits::map_edit(
        bench.project(),
        studio_server::map_scan::Edit::Home {
            files: vec!["e/v.ts".into()],
            part: None,
        },
    )
    .unwrap();
    let scope = bench
        .drafts
        .update_scope(&bench.project(), || true)
        .unwrap();
    assert!(scoped(&scope).contains(&("e".into(), true, 1)), "{scope:?}");
    bench.answer("writer-d", &wrote(&["d", "e"]));
    bench.answer(
        "reviewer-d",
        &judged(&[("d", "supported"), ("e", "supported")]),
    );
    bench.answer(
        "check-b",
        &still_true(&[
            ("part:b/purpose", "supported"),
            ("part:b/caption", "supported"),
        ]),
    );
    bench.drafts.update_start(&bench.project()).unwrap();
    bench.until(|view| view.ready);
    // The writer of the new parts and their reviewer each read `e/`, as the free check that found it did.
    for key in ["writer-d", "reviewer-d"] {
        let entries = &bench.asked_of(key)[0]["entries"];
        assert!(
            entries.as_array().unwrap().contains(&"e".into()),
            "{key}: {entries}"
        );
    }
}

#[test]
fn commit_map_commits_a_setup_file_only_when_its_one_change_is_plotkeepers_and_runs_the_repositorys_hooks()
 {
    use studio_server::map_setup;
    let map_line = "CLAUDE.md has changes besides the map line, so Commit map leaves it out: commit it yourself";
    let workflow = ".github/workflows/map-check.yml differs from the workflow plotkeeper wrote, so Commit map leaves it out: commit it yourself";
    /// A case: its name, what is done after Save in my checkout, the files the commit holds and what it leaves out, or the start of
    /// why it is refused.
    type Case = (
        &'static str,
        fn(&Path),
        Result<(&'static str, Vec<&'static str>), &'static str>,
    );
    let cases: [Case; 5] = [
        (
            "only plotkeeper's changes",
            |_| {},
            Ok((
                ".github/workflows/map-check.yml\nCLAUDE.md\nsystem-map.json",
                vec![],
            )),
        ),
        (
            "their own line in CLAUDE.md too",
            |main| {
                let text = fs::read_to_string(main.join("CLAUDE.md")).unwrap();
                fs::write(main.join("CLAUDE.md"), format!("Use tabs.\n{text}")).unwrap();
            },
            Ok((
                ".github/workflows/map-check.yml\nsystem-map.json",
                vec![map_line],
            )),
        ),
        (
            "the workflow edited",
            |main| {
                let path = main.join(".github/workflows/map-check.yml");
                let text = fs::read_to_string(&path).unwrap();
                fs::write(path, text.replace("22", "24")).unwrap();
            },
            Ok(("CLAUDE.md\nsystem-map.json", vec![workflow])),
        ),
        (
            "the old workflow without full history",
            |main| {
                let old = WORKFLOW.replace("        with:\n          fetch-depth: 0\n", "");
                fs::write(main.join(".github/workflows/map-check.yml"), old).unwrap();
            },
            Ok(("CLAUDE.md\nsystem-map.json", vec![workflow])),
        ),
        (
            "a pre-commit hook that fails",
            |main| {
                let hooks = main.join(git(main, &["rev-parse", "--git-path", "hooks"]));
                fs::create_dir_all(&hooks).unwrap();
                let hook = hooks.join("pre-commit");
                fs::write(&hook, "#!/bin/sh\necho 'lint: 2 problems' >&2\nexit 1\n").unwrap();
                fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755))
                    .unwrap();
            },
            Err("lint: 2 problems"),
        ),
    ];
    for (name, then, expected) in cases {
        let (bench, _) = bench_with_origin();
        let project = bench.project();
        let main = PathBuf::from(bench.main());
        bench.ready();
        let ticked = Ticked {
            agent: true,
            ci: true,
        };
        bench.drafts.accept(&project, None, ticked).unwrap();
        then(&main);
        let head = git(&main, &["rev-parse", "HEAD"]);
        match expected {
            Ok((files, left_out)) => {
                // The head says, beside Commit map, what it leaves out and why.
                let reasons: Vec<String> = left_out.iter().map(ToString::to_string).collect();
                assert_eq!(
                    map_setup::git_state(&project).unwrap().left_out,
                    reasons,
                    "{name}"
                );
                let after = map_setup::commit(&project).unwrap();
                assert_eq!(after.left_out, reasons, "{name}");
                assert_eq!(
                    git(&main, &["show", "--name-only", "--format=", "HEAD"]),
                    files,
                    "{name}"
                );
            }
            Err(said) => {
                let refused = map_setup::commit(&project).unwrap_err();
                assert!(refused.starts_with(said), "{name}: {refused:?}");
                assert_eq!(git(&main, &["rev-parse", "HEAD"]), head, "{name}");
            }
        }
    }
}

#[test]
fn update_map_rechecks_flagged_text_it_cannot_rewrite_without_starting_a_writer() {
    // The flagged item, and its id once the map's next edit lands.
    for (flagged, present) in [
        ("law:one/text", "law:one/text"),
        ("link:a-b/reason", "link:a-b/reason"),
        ("held:b/1", "held:b/1"),
        ("held:b/1", "held:b/2"),
        ("part:b/name", "part:b/name"),
    ] {
        let bench = bench();
        let mut map: serde_json::Value = serde_json::from_str(MAPPED).unwrap();
        map["parts"][3]["purpose"] = "D reads its files.".into();
        map["parts"][1]["holds"] =
            serde_json::json!([{"name":"Reader", "text":"Reads the file.", "paths":["b/y.ts"]}]);
        map["laws"] =
            serde_json::json!([{"id":"one","on":"b","backing":"trust","text":"B reads once."}]);
        map["links"][0]["reason"] = "A uses B.".into();
        write(&bench.work, "system-map.json", &map.to_string());
        git(&bench.work, &["add", "-A"]);
        git(&bench.work, &["commit", "-qm", "map"]);
        write(&bench.work, "b/y.ts", "export const y = 7;");
        git(&bench.work, &["commit", "-qam", "b changed"]);
        let ids = [
            "part:b/purpose",
            "part:b/caption",
            "law:one/text",
            "link:a-b/reason",
            "held:b/1",
            "part:b/name",
        ];
        if flagged == "part:b/name" {
            // The check asks about a name only while a flag on it is open.
            let main = bench.main();
            studio_server::map_drift::keep_flag(&main, flagged, "older", "A PR's flag", None, 1)
                .unwrap();
        }
        let answers = ids.map(|id| {
            (
                id,
                if flagged == id {
                    "contradicted"
                } else {
                    "supported"
                },
            )
        });
        bench.answer("check-b", &still_true(&answers));
        bench.drafts.update_start(&bench.project()).unwrap();
        let view = bench.until(|v| v.groups[0].state == GroupState::Done);
        assert_eq!(view.groups.len(), 1, "{flagged} started a writer");
        assert!(view.ready);
        // A link's flag is on both its parts.
        let open: std::collections::BTreeSet<&str> =
            view.drift_flags.iter().map(|f| f.item.as_str()).collect();
        assert_eq!(open, [flagged].into());
        bench.drafts.discard(&bench.project()).unwrap();
        if present != flagged {
            let holds = map["parts"][1]["holds"].as_array_mut().unwrap();
            holds.insert(
                0,
                serde_json::json!({"name":"Writer", "text":"Writes the file.", "paths":["b/z.ts"]}),
            );
            write(&bench.work, "system-map.json", &map.to_string());
            git(&bench.work, &["commit", "-qam", "an item above"]);
        }
        // Only the flag drifts the part now. In particular, no held item's files changed.
        let tip = git(&bench.work, &["rev-parse", "HEAD"]);
        studio_server::map_drift::record_passes(
            &bench.main(),
            &tip,
            bench.read_map().source.as_deref().unwrap(),
            &["b".into()],
        )
        .unwrap();
        let first = if flagged == "link:a-b/reason" {
            "check-a"
        } else {
            "check-b"
        };
        let answers = ids
            .into_iter()
            .chain(["part:a/purpose", "part:a/caption", present])
            .map(|id| (id, "supported"))
            .collect::<Vec<_>>();
        bench.answer(first, &still_true(&answers));
        bench.drafts.update_start(&bench.project()).unwrap();
        bench.until(|v| v.ready);
        let asked = bench.asked_of(first);
        assert!(
            asked.last().unwrap()["prompt"]
                .as_str()
                .unwrap()
                .contains(&format!("- {present}\n")),
            "{flagged}"
        );
        assert!(drifted_now(&bench).is_empty(), "{flagged} at {present}");
    }
}

fn prepare_merged_fill(bench: &Bench, case: &str) -> (serde_json::Value, PathBuf) {
    use studio_test_support::fake::{Behaviour, fake_by_args};
    let mut map: serde_json::Value = serde_json::from_str(SKELETON).unwrap();
    map["links"] = serde_json::json!([{"id":"a-to-b","from":"a","to":"b","kind":"import"}]);
    if case == "restart before PR" {
        map["ignored"] = serde_json::json!([]);
    }
    fs::write(bench.map_file(), map.to_string()).unwrap();
    git(&bench.work, &["add", "system-map.json"]);
    git(&bench.work, &["commit", "-qm", "Merge map"]);
    git(&bench.work, &["push", "-q", "origin", "trunk"]);
    bench.seed_pending(7, false, &map.to_string());
    let url = "https://github.com/someone/app/pull/12";
    fs::remove_file(bench.root().join("gh")).unwrap();
    let gh = fake_by_args(
        bench.root(),
        "gh",
        &Behaviour {
            record: true,
            ..Default::default()
        },
        &[
            (
                &["state,mergedAt"],
                Behaviour {
                    stdout: r#"{"state":"MERGED","mergedAt":"today"}"#.into(),
                    ..Default::default()
                },
            ),
            (
                &["--body-file", "-"],
                Behaviour {
                    stdout: url.into(),
                    code: i32::from(case == "lost gh reply"),
                    ..Default::default()
                },
            ),
            (
                &[".[].url"],
                Behaviour {
                    stdout: url.into(),
                    ..Default::default()
                },
            ),
        ],
    );
    if matches!(case, "failed writer" | "empty and failed") {
        fs::write(bench.root().join("refuse-law-a"), "").unwrap();
    }
    for (part, file) in [("a", "a/x.ts"), ("c", "c/z.ts")] {
        let laws = if case == "empty and failed" {
            serde_json::json!([])
        } else {
            serde_json::json!([{"target":format!("part:{part}"),"sentence":"Exports once.","files":[file]}])
        };
        bench.answer(
            if part == "a" {
                "law-writer-a"
            } else {
                "law-writer-b"
            },
            &serde_json::json!({"laws":laws}),
        );
    }
    if case == "target gone" {
        fs::write(bench.root().join("slow-laws"), "").unwrap();
    }
    (map, gh)
}

#[test]
fn a_merged_maps_writer_groups_open_one_checked_draft_pr() {
    use studio_test_support::calls;
    for case in [
        "all writers",
        "failed writer",
        "empty and failed",
        "lost gh reply",
        "target gone",
        "restart before PR",
    ] {
        let (bench, origin) = bench_with_origin();
        let project = bench.project();
        let (mut map, gh) = prepare_merged_fill(&bench, case);
        bench.drafts.follow(&project, true);
        let until = Instant::now() + Duration::from_secs(12);
        let view = loop {
            let view = bench.drafts.law_drafts.view(&project).unwrap();
            if case == "target gone" && !view.fills.is_empty() && map["parts"][2]["id"] == "c" {
                map["parts"][2]["id"] = "renamed".into();
                fs::write(bench.map_file(), map.to_string()).unwrap();
                git(&bench.work, &["commit", "-qam", "Rename part"]);
                git(&bench.work, &["push", "-q", "origin", "trunk"]);
            }
            if view.fills.len() == 3
                && view
                    .fills
                    .iter()
                    .all(|f| !matches!(f.state, studio_server::law_draft::State::Running))
            {
                break view;
            }
            assert!(Instant::now() < until, "{case}: {view:?}");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(view.laws.is_empty());
        // The page then keeps the reason on show.
        let all_failed = matches!(case, "lost gh reply" | "restart before PR");
        assert_eq!(view.all_failed, all_failed, "{case}");
        assert!(bench.asked_of("law-review").is_empty());
        if case == "empty and failed" {
            assert!(
                !calls(&gh)
                    .iter()
                    .any(|c| c.args.starts_with(&["pr".into(), "create".into()]))
            );
            continue;
        }
        if case == "lost gh reply" {
            bench.drafts.law_drafts.start(&project, "a").unwrap();
        }
        let bench = if case == "restart before PR" {
            assert!(matches!(
                view.fills[0].state,
                studio_server::law_draft::State::Failed { .. }
            ));
            assert!(
                !calls(&gh)
                    .iter()
                    .any(|call| call.args.get(1).is_some_and(|arg| arg == "create"))
            );
            map["ignored"] = serde_json::json!(["vendor/"]);
            fs::write(bench.map_file(), map.to_string()).unwrap();
            git(&bench.work, &["commit", "-qam", "Place vendor"]);
            git(&bench.work, &["push", "-q", "origin", "trunk"]);
            bench.restarted(&[], || {})
        } else {
            bench
        };
        let expected = if case == "failed writer" { 2 } else { 3 };
        // A restart opens the PR after its start, on a thread of its own.
        let until = Instant::now() + Duration::from_secs(40);
        let after = loop {
            let after = bench.drafts.law_drafts.view(&project).unwrap();
            let opened = after
                .fills
                .iter()
                .filter(|f| {
                    matches!(
                        f.state,
                        studio_server::law_draft::State::Opened { number: 12, .. }
                    )
                })
                .count();
            if opened == expected {
                break after;
            }
            assert!(
                case == "restart before PR" && Instant::now() < until,
                "{case}: {after:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        if case == "failed writer" {
            assert!(
                matches!(&after.fills[0].state,studio_server::law_draft::State::Failed{why} if why.contains("prepare"))
            );
        }
        assert_eq!(after.gone, usize::from(case == "target gone"));
        check_law_pr(&gh, &origin, case);
    }
}

fn check_law_pr(gh: &Path, origin: &Path, case: &str) {
    let calls = studio_test_support::calls(gh);
    let creates: Vec<_> = calls
        .iter()
        .filter(|c| {
            c.args
                .starts_with(&["pr".into(), "create".into(), "--draft".into()])
        })
        .collect();
    assert_eq!(creates.len(), 1);
    let branch = &creates[0].args[4];
    assert!(branch.starts_with("law-draft/"));
    assert!(creates[0].stdin.contains("trust") && creates[0].stdin.contains("Exports once."));
    let text = git(origin, &["show", &format!("{branch}:system-map.json")]);
    let written: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        written["laws"].as_array().unwrap().len(),
        if matches!(case, "failed writer" | "target gone") {
            1
        } else {
            2
        }
    );
    assert!(
        system_map::check_at(origin, branch, true)
            .problems
            .is_empty()
    );
}

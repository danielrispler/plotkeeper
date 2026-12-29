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
    Accepted, Config as DraftConfig, Edit, GroupState, MapDraftView, MapDrafts,
};

use studio_server::runner::{
    Config, Harness, HarnessCommand, Kind, Limits, Plan, Request, RunState, Runner,
};
use studio_test_support::{LauncherGuard, git};

/// The skeleton the page gives: part `a` in no zone, `b` and `c` in zone `y`, so two writer groups, `[a]` and `[b, c]`;
/// `vendor/` is a reference copy, ignored. `a` imports `b`, an edge the scan's links leave out, as the save computes them again.
const SKELETON: &str = r#"{"version":2,"extractors":["typescript-imports"],"parts":[
  {"id":"a","name":"A","caption":"Not yet described","purpose":"Not yet described.","holds":[],"tier":"interface","paths":["a/"]},
  {"id":"b","name":"B","caption":"Not yet described","purpose":"Not yet described.","holds":[],"tier":"interface","paths":["b/"],"zone":"y"},
  {"id":"c","name":"C","caption":"Not yet described","purpose":"Not yet described.","holds":[],"tier":"interface","paths":["c/"],"zone":"y"}],
  "actors":[],"links":[],"ignored":["vendor/"],"laws":[],
  "zones":[{"id":"y","name":"Y","caption":"B and C","purpose":"The two parts b and c."}]}"#;

fn cleared(prompt: &str) -> studio_understanding::Cleared {
    studio_understanding::Cleared::check(prompt).unwrap()
}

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
            .start(&self.project(), Some(SKELETON.into()), None)
            .unwrap()
    }

    fn view(&self) -> Option<MapDraftView> {
        self.drafts.view(&self.project())
    }

    fn edit_purpose(&self, id: &str, purpose: &str) -> MapDraftView {
        let edit = Edit {
            purpose: Some(purpose.into()),
            ..Edit::default()
        };
        self.drafts.edit(&self.project(), id, edit).unwrap()
    }

    /// Waits, on the change notices, until the Map draft's view meets `what`.
    #[track_caller]
    fn until(&self, what: impl Fn(&MapDraftView) -> bool) -> MapDraftView {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(view) = self.view()
                && (!view.ready
                    || view.update
                    || matches!(
                        view.save,
                        Some(
                            studio_server::map_draft::Save::Saved { .. }
                                | studio_server::map_draft::Save::Failed { .. }
                                | studio_server::map_draft::Save::Appeared
                        )
                    ))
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

    /// The Personal map in the repository's Git folder, where Ready saves.
    fn map_file(&self) -> PathBuf {
        Path::new(&self.main()).join(".git/plotkeeper/system-map.json")
    }

    /// `system-map.json` in the main checkout, which a team commits.
    fn root_map(&self) -> PathBuf {
        Path::new(&self.main()).join("system-map.json")
    }

    /// A Map draft every reviewer answered on: each part written and its purpose supported.
    fn begin_build(&self) {
        self.answer("writer-a", &wrote(&["a"]));
        self.answer("writer-b", &wrote(&["b", "c"]));
        self.answer("reviewer-a", &judged(&[("a", "supported")]));
        self.answer(
            "reviewer-b",
            &judged(&[("b", "supported"), ("c", "supported")]),
        );
        self.start();
    }

    fn ready(&self) -> MapDraftView {
        self.begin_build();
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
    reason = "one zone run followed from Draft the map to Ready"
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
    // A draft without positions has the pre-layout shape on disk and on the wire.
    let stored: serde_json::Value =
        serde_json::from_slice(&fs::read(bench.file()).unwrap()).unwrap();
    assert!(stored.get("layout").is_none());
    assert!(
        serde_json::to_value(bench.view().unwrap())
            .unwrap()
            .get("layout")
            .is_none()
    );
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
    assert!(!bench.map_file().exists());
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

    // A zone's flag starts no redraft.
    let view = bench.view().unwrap();
    assert_eq!(view.groups.len(), 3);
    assert_eq!(
        zones(&view.map),
        [zone("y", "Why", "Mine", "Y holds b and c.")]
    );
    assert_eq!(bench.asked_of("zones").len(), 1);

    // Ready saves the zones after `extractors`, with the written text and the person's edits.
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
    let shown = studio_server::map::read_shown(Path::new(&bench.main()));
    assert_eq!(shown.problems, Vec::<String>::new());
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
        .start(&bench.project(), Some(map.to_string()), None)
        .unwrap();
    bench.until(|view| view.ready);
    for key in ["writer-a", "reviewer-a"] {
        let run = &bench.asked_of(key)[0];
        assert!(run["facts"].is_null(), "{key}");
        assert_eq!(run["stable_prefix"], false);
        assert_eq!(run["exclude_dynamic"], false);
        assert!(!run["prompt"].as_str().unwrap().contains("group facts"));
    }
    for (fallback, count) in [(true, 2), (false, 2)] {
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
        .start(&bench.project(), Some(plain.to_string()), None)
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
    assert!(!bench.map_file().exists());
    bench.release("writer-a");
    bench.until(|view| view.ready);
    assert_eq!(bench.asked_of("zones"), Vec::<serde_json::Value>::new());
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
    // runs. Ready is reached only once the last run answers.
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
    assert_eq!(refused.unwrap_err(), "There is no Map draft");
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

    // A second draft is refused while this one is there.
    let again = bench.drafts.start(&bench.project(), None, None);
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
    // $0.04–0.25 a part (#1060, #1111). A writer's Retry runs its writer and reviewer again, its parts of a draft; a
    // reviewer's, half that, the 2 parts costing as 1. The waiting zone group has none.
    let estimates: Vec<Option<&str>> = view
        .groups
        .iter()
        .map(|group| group.estimate.as_ref().map(|e| e.text.as_str()))
        .collect();
    assert_eq!(
        estimates,
        [
            Some("$0.04–$0.25 API price"),
            Some("$0.04–$0.25 API price"),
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
    assert_eq!(refused.unwrap_err(), "There is no Map draft");
}

/// A zone the zone run leaves without a caption and a purpose would put the skeleton's placeholder into the repository (#908,
/// "First map zones"): its group fails, naming the zone, and the build waits until a Retry writes it.
#[test]
fn a_zone_run_that_leaves_a_zone_unwritten_fails_its_group_and_holds_ready() {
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
        assert!(!bench.map_file().exists());
    }
    assert!(!bench.map_file().exists());
    assert_eq!(
        bench.asked_of("reviewer-zones"),
        Vec::<serde_json::Value>::new()
    );

    // Keep this draft, its zone written, for the old-format recovery row: the save at Ready deletes it.
    bench.hold("reviewer-zones");
    bench.answer("zones", &zone_text("Serves b and c", "Y holds b and c."));
    bench.drafts.retry(&bench.project(), 2).unwrap();
    bench.until(|view| view.groups[2].state == GroupState::Checking);
    let mut saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bench.file()).unwrap()).unwrap();
    bench.release("reviewer-zones");
    let view = bench.until(|view| view.ready);
    assert_eq!(
        zones(&view.map),
        [zone("y", "Y", "Serves b and c", "Y holds b and c.")]
    );

    // A Map draft saved before this check, its zone group done with the zone not written, reads back as that group's writer
    // failed, with the same why, so the build waits and a Retry writes it.
    saved["groups"][2]["state"] = "done".into();
    fs::remove_file(bench.map_file()).unwrap();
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
    // The first group's writer is late, so the zones start while c's redraft is being checked.
    for key in [
        "writer-a",
        "reviewer-b",
        "redraft-c",
        "reviewer-c",
        "reviewer-zones",
    ] {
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
    // c's redraft joins at once, and Ready waits for it.
    assert_eq!(
        view.groups
            .last()
            .map(|group| (&group.parts, group.state, group.redraft)),
        Some((&vec!["c".to_string()], GroupState::Writing, true))
    );
    assert!(!view.ready);
    assert!(!bench.map_file().exists());
    let held = |view: &MapDraftView| {
        assert_eq!(purpose_of(view, "c"), "c does its job.");
        assert_eq!(view.verdicts["c"].verdict, "contradicted");
        assert!(view.rewritten.is_empty());
    };
    held(&view);
    // One writer over the one part, with the flag's verdict and reason.
    let asked = &bench.asked_of("redraft-c")[0];
    let prompt = asked["prompt"].as_str().unwrap();
    assert!(prompt.contains("Your parts: `c`\n"), "{prompt}");
    assert!(
        prompt.contains("judged this part's last purpose `contradicted`: c is contradicted. It cited `c/x.ts:1`."),
        "{prompt}"
    );
    assert_eq!(bench.asked_of("redraft-b"), Vec::<serde_json::Value>::new());

    // An edit made while the redraft is running survives both its writer and its reviewer.
    bench
        .drafts
        .edit(
            &bench.project(),
            "c",
            Edit {
                name: Some("Mine too".into()),
                ..Edit::default()
            },
        )
        .unwrap();
    // While its reviewer reads the redraft, the map keeps the text from before it, with its flag, but the zones are written from
    // the redraft's.
    bench.release("redraft-c");
    held(&bench.until(|view| view.groups[3].state == GroupState::Checking));
    bench.release("writer-a");
    held(&bench.until(|view| view.groups[2].state == GroupState::Checking));
    let asked = &bench.asked_of("zones")[0];
    let prompt = asked["prompt"].as_str().unwrap();
    assert!(prompt.contains("c does its job, again."), "{prompt}");
    // Its reviewer supports it: the map shows it, and what it replaced and why.
    bench.release("reviewer-c");
    let view = bench.until(|view| {
        view.groups[3].state == GroupState::Done && view.groups[2].state == GroupState::Checking
    });
    assert_eq!(purpose_of(&view, "c"), "c does its job, again.");
    assert_eq!(parts(&view)[2].1, "Mine too");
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
    assert!(!view.ready);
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
    bench.release("reviewer-zones");
    let saved = bench.until(|v| v.ready);
    assert_eq!(purpose_of(&saved, "b"), "Mine.");
    assert_eq!(parts(&saved)[2].1, "Mine too");
    // c was redrafted once.
    assert_eq!(bench.asked_of("redraft-c").len(), 1);
}

/// The token sits in a file of the group, and in each answer where a cut at its limit falls inside it.
#[test]
fn no_run_of_a_build_is_sent_a_secret_or_a_part_of_one() {
    let bench = bench();
    let token = studio_test_support::made_up_token();
    write(
        &bench.work,
        "a/x.ts",
        &format!("export const key = \"{token}\";\n"),
    );
    git(&bench.work, &["commit", "-qam", "key"]);
    let mut text = wrote(&["a"]);
    text["parts"]["a"]["purpose"] = format!("{}{token}", "x ".repeat(190)).into();
    bench.answer("writer-a", &text);
    bench.answer("redraft-a", &wrote(&["a"]));
    let mut flagged = judged(&[("a", "contradicted")]);
    flagged["items"][0]["why"] = format!("{}{token}", "y ".repeat(290)).into();
    bench.answer("reviewer-a", &flagged);
    bench.answer("writer-b", &wrote(&["b", "c"]));
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "supported"), ("c", "supported")]),
    );
    bench.answer(
        "zones",
        &zone_text("Serves b and c", &format!("{}{token}", "z-".repeat(115))),
    );
    bench.start();
    bench.until(|view| view.ready);
    let facts = bench.asked_of("writer-a")[0]["facts"].to_string();
    assert!(facts.contains("[secret removed]"), "{facts}");
    for key in ["redraft-a", "reviewer-zones"] {
        assert_eq!(bench.asked_of(key).len(), 1, "{key}");
    }
    for asked in bench.asked() {
        assert!(!asked.to_string().contains("ghp_"), "{asked}");
    }
    let saved = fs::read_to_string(bench.map_file()).unwrap();
    assert!(!saved.contains("ghp_"), "{saved}");
}

#[test]
fn a_build_the_check_fails_on_says_so() {
    const NOT_SENT: &str = "Not sent: the secret check failed";
    studio_understanding::fail_check_on("build-unchecked", studio_understanding::Fault::Error);
    let bench = bench();
    let skeleton = SKELETON.replace("Not yet described.", "build-unchecked");
    let started = bench.drafts.start(&bench.project(), Some(skeleton), None);
    assert_eq!(started.unwrap_err(), NOT_SENT);
    assert!(bench.runner.runs(&bench.main()).runs.is_empty());

    let mut text = wrote(&["a"]);
    text["guesses"] = serde_json::json!(["build-unchecked"]);
    bench.answer("writer-a", &text);
    bench.answer("writer-b", &wrote(&["b", "c"]));
    let mut verdicts = judged(&[("b", "supported"), ("c", "supported")]);
    verdicts["note"] = "build-unchecked".into();
    bench.answer("reviewer-b", &verdicts);
    bench.start();
    let failed = [GroupState::WriterFailed, GroupState::ReviewerFailed];
    let view = bench.until(|view| (0..2).all(|at| view.groups[at].state == failed[at]));
    for group in &view.groups[..2] {
        assert_eq!(group.why.as_deref(), Some(NOT_SENT));
    }
}

#[test]
fn a_build_queued_before_the_check_shows_why_it_did_not_start_and_retry_works() {
    let mut bench = bench();
    // Another run holds the project's slot, as a First map build passes a pause.
    bench.hold("writer-x");
    let first = bench.runner.submit(Request {
        kind: Kind::FirstMap,
        project: bench.main(),
        folder: bench.runner.new_folder().unwrap(),
        prompt: cleared("Your parts: `x`"),
        limits: Limits::of(Kind::FirstMap),
        model: None,
        units: None,
        update: false,
        subject: None,
    });
    bench.begin_build();
    let runs = bench.root().join("runs");
    assert_eq!(studio_test_support::queue_before_the_check(&runs), 2);
    (bench.runner, bench.drafts, bench.changes) = open(bench.dir.path(), &bench.work);
    let view = bench.view().unwrap();
    for at in [0, 1] {
        let group = &view.groups[at];
        assert_eq!(group.state, GroupState::WriterFailed);
        assert_eq!(
            group.why.as_deref(),
            Some("Not started: asked for before the update. Press again.")
        );
    }
    bench.release("writer-x");
    for at in [0, 1] {
        bench.drafts.retry(&bench.project(), at).unwrap();
    }
    bench.until(|view| view.ready);
    bench.runner.cancel(&first.unwrap()).ok();
}

/// The person's edit wins over a redraft in each state, and a redraft whose check is lost across a restart is set aside.
#[test]
fn an_edit_wins_over_a_redraft_and_one_whose_check_died_leaves_the_text_before_it() {
    let bench = bench();
    bench.answer("writer-a", &wrote(&["a"]));
    bench.answer("writer-b", &wrote(&["b", "c"]));
    bench.answer("reviewer-a", &judged(&[("a", "overreach")]));
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "overreach"), ("c", "contradicted")]),
    );
    let ids = ["a", "b", "c"];
    for id in ids {
        let mut text = wrote(&[id]);
        text["parts"][id]["purpose"] = format!("{id} does its job, again.").into();
        bench.answer(&format!("redraft-{id}"), &text);
        bench.hold(&format!("redraft-{id}"));
    }
    bench.start();
    let redrafts = |view: &MapDraftView, state: GroupState| {
        let of = view.groups.iter().filter(|group| group.redraft);
        of.filter(|group| group.state == state).count()
    };
    bench.until(|view| redrafts(view, GroupState::Writing) == 3);
    let shown = |view: &MapDraftView| ids.map(|id| purpose_of(view, id));
    // Keep would settle a text its redraft then replaces, so it is refused until the redraft's reviewer answers.
    let keep_refused = |state: &str| {
        assert_eq!(
            bench.drafts.keep(&bench.project(), "c").unwrap_err(),
            "This text is being corrected. Edit it, or wait for the correction's check",
            "{state}"
        );
        assert!(
            !bench.view().unwrap().settled.contains(&"c".to_string()),
            "{state}"
        );
    };
    keep_refused("writing");
    // a's is edited while its redraft is being written, b's while it is being checked.
    let view = bench.edit_purpose("a", "Mine.");
    assert_eq!(
        shown(&view),
        ["Mine.", "b does its job.", "c does its job."]
    );
    bench.answer("reviewer-a", &judged(&[("a", "supported")]));
    for id in ids {
        bench.hold(&format!("reviewer-{id}"));
        bench.release(&format!("redraft-{id}"));
    }
    let view = bench.until(|view| redrafts(view, GroupState::Checking) == 3);
    assert_eq!(
        shown(&view),
        ["Mine.", "b does its job.", "c does its job."]
    );
    let view = bench.edit_purpose("b", "Mine too.");
    let held = ["Mine.", "Mine too.", "c does its job."];
    assert_eq!(shown(&view), held);
    keep_refused("checking");

    // plotkeeper stops, and c's reviewer dies meanwhile. The two others are still being checked.
    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bench.file()).unwrap()).unwrap();
    let at = (view.groups.iter())
        .position(|group| group.redraft && group.parts == ["c"])
        .unwrap();
    let pids = [bench.pid_of(at, &written)];
    let bench = bench.restarted(&pids, || kill_group(pids[0]));
    let view = bench.view().unwrap();
    assert!(view.groups[at].undone);
    assert_eq!(shown(&view), held);
    assert_eq!(view.verdicts["c"].verdict, "contradicted");

    // a's redraft is supported and b's flagged again: neither replaces the person's words.
    bench.release("reviewer-a");
    bench.release("reviewer-b");
    let saved = bench.until(|view| view.ready);
    assert_eq!(shown(&saved), held);
    assert!(saved.rewritten.is_empty());
    let live = studio_server::map::read_shown(&bench.work);
    assert_eq!(
        serde_json::to_value(live).unwrap()["not_verified"],
        serde_json::json!({ "c": "c is contradicted." })
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one build followed from its long purposes to Update map's rewrite of them"
)]
fn over_cap_purposes_get_one_redraft_then_fit_before_ready() {
    let bench = bench();
    let long = "é ".repeat(120) + "ab";
    let mut a = wrote(&["a"]);
    a["parts"]["a"]["purpose"] = long.clone().into();
    bench.answer("writer-a", &a);
    bench.answer("reviewer-a", &judged(&[("a", "supported")]));
    a["parts"]["a"]["purpose"] = format!("Reads files. Writes reports! {long}").into();
    bench.answer("redraft-a", &a);

    let mut bc = wrote(&["b", "c"]);
    bc["parts"]["c"]["purpose"] = long.into();
    bench.answer("writer-b", &bc);
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "overreach"), ("c", "contradicted")]),
    );
    let mut b = wrote(&["b"]);
    b["parts"]["b"]["purpose"] = "b does its job, again.".into();
    bench.answer("redraft-b", &b);
    bc["parts"]["c"]["purpose"] = ("word ".repeat(47) + "longer").into();
    bench.answer("redraft-c", &bc);
    bench.answer("reviewer-c", &judged(&[("c", "supported")]));
    bench.answer(
        "zones",
        &zone_text("Two parts", &format!("Holds parts. {}", "x".repeat(240))),
    );
    for key in ["reviewer-a", "redraft-a", "redraft-b"] {
        bench.hold(key);
    }
    bench.start();
    let writing = bench.until(|view| view.groups[0].state == GroupState::Checking);
    // The editor opens on text that fits even while the reviewer has the full purpose.
    assert_eq!(purpose_of(&writing, "a"), "é ".repeat(120).trim());
    bench.release("reviewer-a");
    // Both first reviews are in: the reviewers held now are the redrafts'.
    let redraft = |view: &MapDraftView, id: &str| {
        let group = (view.groups.iter()).find(|group| group.redraft && group.parts == [id]);
        group.map(|group| group.state)
    };
    bench.until(|view| ["a", "b"].iter().all(|id| redraft(view, id).is_some()));
    for id in ["a", "b"] {
        bench.hold(&format!("reviewer-{id}"));
        bench.release(&format!("redraft-{id}"));
        let view = bench.until(|view| redraft(view, id) == Some(GroupState::Checking));
        let (text, flagged) = match id {
            "a" => ("é ".repeat(120).trim().to_string(), false),
            _ => ("b does its job.".to_string(), true),
        };
        assert_eq!(purpose_of(&view, id), text);
        assert_eq!(view.verdicts[id].flagged, flagged, "{id}");
    }
    bench.release("reviewer-a");
    bench.release("reviewer-b");
    let saved = bench.until(|view| view.ready);
    // Flagged again, the redraft shows with its own flag.
    assert_eq!(purpose_of(&saved, "b"), "b does its job, again.");
    assert!(saved.verdicts["b"].flagged);
    for id in ["a", "c"] {
        let asks = bench.asked_of(&format!("redraft-{id}"));
        assert_eq!(asks.len(), 1, "{id}");
        let prompt = asks[0]["prompt"].as_str().unwrap();
        assert!(prompt.contains("242 characters"), "{prompt}");
        if id == "c" {
            assert!(prompt.contains("c is contradicted."), "{prompt}");
        }
    }
    assert_eq!(purpose_of(&saved, "a"), "Reads files. Writes reports!");
    assert_eq!(purpose_of(&saved, "c"), "word ".repeat(47).trim());
    assert!(bench.asked_of("redraft-y").is_empty());
    assert_eq!(zones(&saved.map)[0].3, "Holds parts.");
    let live = studio_server::map::read_shown(&bench.work);
    assert!(live.problems.is_empty(), "{:?}", live.problems);
    assert!(drifted_now(&bench).is_empty());
    assert_eq!(
        serde_json::to_value(live).unwrap()["not_verified"],
        serde_json::json!({
            "a": "Shortened to fit", "b": "b is overreach.", "c": "Shortened to fit"
        })
    );

    let scope = bench
        .drafts
        .update_scope(&bench.project(), || true)
        .unwrap();
    assert_eq!(
        scoped(&scope),
        [
            ("a".into(), false, 1),
            ("b".into(), false, 1),
            ("c".into(), false, 1)
        ]
    );
    assert!(scope.prompt.contains("not verified") && !scope.prompt.contains("drifted"));
    assert!(scope.parts.iter().all(|part| part.not_verified));
    // A rewrite of unverified text can itself be long. The proposal and the kept map agree.
    bench.answer("writer-a", &a);
    a["parts"]["a"]["purpose"] = format!("Imports data. {}", "x".repeat(240)).into();
    bench.answer("redraft-a", &a);
    bench.answer("writer-b", &wrote(&["b", "c"]));
    bench.answer(
        "reviewer-b",
        &judged(&[("b", "supported"), ("c", "supported")]),
    );
    bench.drafts.update_start(&bench.project()).unwrap();
    let update = bench.until(|v| v.update && v.ready);
    assert_eq!(update.proposals.len(), 3);
    assert!(update.proposals.iter().all(|p| !p.new));
    assert_eq!(
        update.proposals[0].text.purpose.as_deref(),
        Some("Imports data.")
    );
    assert_eq!(
        update.proposals[0].summary.as_deref(),
        Some("Shortened to fit")
    );
    bench.drafts.update_keep(&bench.project(), "a").unwrap();
    let live = studio_server::map::read_shown(&bench.work);
    assert!(!live.not_verified.contains_key("a"));
    assert!(live.problems.is_empty(), "{:?}", live.problems);
    assert!(drifted_now(&bench).is_empty());
}

#[test]
fn stop_before_the_first_group_returns_to_the_scan_with_its_choices() {
    use studio_server::map_scan::{Choices, map_scan, map_scan_save};
    let bench = bench();
    let choices = Choices {
        placed: [("vendor/".into(), "off".into())].into(),
        own: vec![],
    };
    map_scan_save(bench.project(), choices.clone()).unwrap();
    bench.hold("writer-a");
    bench.hold("writer-b");
    bench.start();
    let stopped = bench.drafts.stop(&bench.project()).unwrap();
    assert!(stopped.is_none(), "Stop saved an empty build");
    assert!(bench.view().is_none());
    assert!(!bench.file().exists());
    assert!(!bench.map_file().exists());
    assert!(!bench.file().with_extension("backup.json").exists());
    assert_eq!(
        map_scan(&bench.runner, &bench.drafts, bench.project())
            .unwrap()
            .choices,
        choices
    );
}

#[test]
fn stop_mid_batch_frees_the_slot_and_saves_only_written_parts() {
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
            prompt: cleared("later"),
            limits: Limits::of(Kind::FirstMap),
            model: None,
            units: None,
            update: false,
            subject: None,
        })
        .unwrap();
    let runs = || bench.runner.runs(&main).runs;
    let state = || {
        runs()
            .into_iter()
            .find(|run| run.id == later)
            .map(|run| run.state)
    };
    assert_eq!(state(), Some(RunState::Queued));
    assert_eq!(runs().len(), 3, "{:?}", bench.runner.runs(&main));

    // A Stop whose cancel of the first writer is refused (its process is not the one plotkeeper started) keeps the draft,
    // and the group whose reviewer it did stop is failed, retryable, never left being checked.
    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(bench.file()).unwrap()).unwrap();
    let writer = written["groups"][0]["run"].as_str().unwrap().to_string();
    let launch = bench.root().join("runs").join(&writer).join("launch.json");
    let started = fs::read(&launch).unwrap();
    let mut other: serde_json::Value = serde_json::from_slice(&started).unwrap();
    other["start"] = "another process".into();
    fs::write(&launch, other.to_string()).unwrap();
    let refused = bench.drafts.stop(&bench.project());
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
    assert_eq!(state(), Some(RunState::Queued));
    fs::write(&launch, started).unwrap();

    bench.drafts.stop(&bench.project()).unwrap();
    assert!(
        bench.map_file().exists(),
        "Stop lost the landed writer group"
    );
    let saved = bench.view().unwrap();
    assert_eq!(fs::read_to_string(bench.map_file()).unwrap(), saved.map);
    assert_eq!(purpose_of(&saved, "a"), "Not yet described.");
    assert_eq!(purpose_of(&saved, "b"), "b does its job.");
    assert_eq!(purpose_of(&saved, "c"), "c does its job.");
    assert!(saved.verdicts.is_empty());
    assert!(!bench.file().exists());
    let scope = bench
        .drafts
        .update_scope(&bench.project(), || true)
        .unwrap();
    // The unwritten part, and those whose check Stop had ended.
    assert_eq!(
        scoped(&scope),
        [
            ("a".into(), true, 1),
            ("b".into(), false, 1),
            ("c".into(), false, 1)
        ]
    );
    let marked: Vec<bool> = scope.parts.iter().map(|part| part.not_verified).collect();
    assert_eq!(marked, [false, true, true]);
    assert!(!scope.leftover);
    assert_eq!(runs().len(), 1);
    assert!(state().is_some());
    let deadline = Instant::now() + Duration::from_secs(30);
    while state() != Some(RunState::Ended) {
        assert!(
            Instant::now() < deadline,
            "the request behind the batch never ran"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // A new draft can start once the checkout map is removed.
    fs::remove_file(bench.map_file()).unwrap();
    bench.release("writer-a");
    bench.release("reviewer-b");
    bench.hold("zones");
    bench.begin_build();
    // Stop while the zone run runs cancels it with the batch.
    bench.until(|view| view.groups[2].state == GroupState::Writing);
    assert_eq!(bench.asked_of("zones").len(), 1);
    bench.drafts.stop(&bench.project()).unwrap();
    assert_eq!(purpose_of(&bench.view().unwrap(), "a"), "a does its job.");
    assert_eq!(runs().len(), 1);
    assert_eq!(state(), Some(RunState::Ended));
}

/// What Stop finds, and the marks the saved map then has.
struct Stopped {
    /// The parts whose first purpose is over the cap.
    long: &'static [&'static str],
    /// The first reviewers' verdicts on a, b and c.
    verdicts: [&'static str; 3],
    /// The first reviewers held, or made to fail.
    held: &'static [&'static str],
    failed: &'static [&'static str],
    /// The parts whose redraft is being written, and is being checked.
    writing: &'static [&'static str],
    checking: &'static [&'static str],
    /// The parts whose purpose the person edits, and whose text they keep, then.
    edited: &'static [&'static str],
    kept: &'static [&'static str],
    marks: serde_json::Value,
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "a table of what Stop finds, and the one build that reads it"
)]
fn stop_saves_the_text_on_screen_and_marks_what_no_check_supported() {
    const UNFINISHED: &str = "Its check did not finish";
    let ok = "supported";
    let none: &[&str] = &[];
    let rows = [
        // A first check, a redraft being written and one being checked.
        Stopped {
            long: none,
            verdicts: [ok, "overreach", "contradicted"],
            held: &["reviewer-a"],
            failed: none,
            writing: &["b"],
            checking: &["c"],
            edited: none,
            kept: none,
            marks: serde_json::json!({"a": UNFINISHED, "b": "b is overreach.", "c": "c is contradicted."}),
        },
        // A check that had failed, and redrafts being checked under the person's edits.
        Stopped {
            long: none,
            verdicts: [ok, "overreach", "contradicted"],
            held: none,
            failed: &["reviewer-a"],
            writing: none,
            checking: &["b", "c"],
            edited: &["b", "c"],
            kept: none,
            marks: serde_json::json!({"a": UNFINISHED}),
        },
        // An unfinished check is said before the cut; a redraft for length alone leaves the text's own mark; a checked part has none.
        Stopped {
            long: &["a", "b"],
            verdicts: [ok, ok, ok],
            held: &["reviewer-a"],
            failed: none,
            writing: none,
            checking: &["b"],
            edited: none,
            kept: none,
            marks: serde_json::json!({"a": UNFINISHED, "b": "Shortened to fit"}),
        },
        // First checks under the person's edit and Keep.
        Stopped {
            long: none,
            verdicts: [ok, ok, ok],
            held: &["reviewer-b"],
            failed: none,
            writing: none,
            checking: none,
            edited: &["b"],
            kept: &["c"],
            marks: serde_json::Value::Null,
        },
    ];
    for row in rows {
        let bench = bench();
        let long = "word ".repeat(47) + "longer";
        let first = |id: &str| {
            if row.long.contains(&id) {
                long.clone()
            } else {
                format!("{id} does its job.")
            }
        };
        for parts in [&["a"][..], &["b", "c"]] {
            let mut text = wrote(parts);
            for id in parts {
                text["parts"][id]["purpose"] = first(id).into();
            }
            bench.answer(&format!("writer-{}", parts[0]), &text);
        }
        let [a, b, c] = row.verdicts;
        bench.answer("reviewer-a", &judged(&[("a", a)]));
        bench.answer("reviewer-b", &judged(&[("b", b), ("c", c)]));
        for key in row.held {
            bench.hold(key);
        }
        for key in row.failed {
            write(bench.root(), &format!("fail-{key}"), "");
        }
        let redrafted = [row.writing, row.checking].concat();
        for id in &redrafted {
            let mut text = wrote(&[id]);
            text["parts"][id]["purpose"] = format!("{id} does its job, again.").into();
            bench.answer(&format!("redraft-{id}"), &text);
            bench.hold(&format!("redraft-{id}"));
        }
        bench.hold("zones");
        bench.start();
        bench.until(|view| {
            let reviewed = [("reviewer-a", 0), ("reviewer-b", 1)]
                .iter()
                .all(|(key, at)| {
                    view.groups[*at].state
                        == if row.held.contains(key) {
                            GroupState::Checking
                        } else if row.failed.contains(key) {
                            GroupState::ReviewerFailed
                        } else {
                            GroupState::Done
                        }
                });
            reviewed && view.groups.iter().filter(|group| group.redraft).count() == redrafted.len()
        });
        for id in row.checking {
            bench.hold(&format!("reviewer-{id}"));
            bench.release(&format!("redraft-{id}"));
            bench.until(|view| {
                view.groups.iter().any(|group| {
                    group.redraft && group.parts == [*id] && group.state == GroupState::Checking
                })
            });
        }
        for id in row.edited {
            bench.edit_purpose(id, "Mine.");
        }
        for id in row.kept {
            bench.drafts.keep(&bench.project(), id).unwrap();
        }
        let on_screen = parts(&bench.view().unwrap());

        // The save fails after the map is written, so its marks come from the draft that stays.
        let backup = bench.file().with_extension("backup.json");
        fs::create_dir(&backup).unwrap();
        bench.drafts.stop(&bench.project()).unwrap();
        let stopped = fs::read_to_string(bench.file()).unwrap();
        fs::remove_dir(&backup).unwrap();
        let saved = bench.drafts.retry_save(&bench.project()).unwrap();
        assert_eq!(parts(&saved), on_screen);
        for id in ["a", "b", "c"] {
            let text = if row.edited.contains(&id) {
                "Mine.".to_string()
            } else {
                first(id).trim_end_matches(" longer").to_string()
            };
            assert_eq!(purpose_of(&saved, id), text);
        }
        let marks = || {
            serde_json::to_value(studio_server::map::read_shown(&bench.work)).unwrap()["not_verified"]
                .clone()
        };
        assert_eq!(marks(), row.marks);

        // The build before this one left a stopped redraft in place, with no verdict: it is saved as that build showed it, marked.
        if row.writing == ["b"] {
            let mut old: serde_json::Value = serde_json::from_str(&stopped).unwrap();
            old["published"] = serde_json::Value::Null;
            for group in old["groups"].as_array_mut().unwrap() {
                group["undone"] = false.into();
            }
            fs::remove_file(bench.map_file()).unwrap();
            fs::remove_file(&backup).unwrap();
            old["groups"][2]["undone"] = true.into();
            fs::write(bench.file(), old.to_string()).unwrap();
            let saved = bench.drafts.retry_save(&bench.project()).unwrap();
            assert_eq!(purpose_of(&saved, "c"), "c does its job, again.");
            assert_eq!(marks()["c"], UNFINISHED);
        }
    }
}

#[test]
fn stop_racing_a_writer_end_publishes_the_landed_text_once() {
    for block_backup in [false, true] {
        let bench = bench();
        bench.hold("writer-a");
        bench.hold("reviewer-b");
        bench.hold("zones");
        bench.begin_build();
        bench.until(|view| view.groups[1].state == GroupState::Checking);
        let backup = bench.file().with_extension("backup.json");
        if block_backup {
            fs::create_dir(&backup).unwrap();
        }

        // A second page stops at the writer's end, after the draft listener has had its turn.
        let writer = bench.runner.runs(&bench.main()).runs[0].id.clone();
        let (tx, rx) = mpsc::channel();
        let drafts = Arc::downgrade(&bench.drafts);
        bench.runner.on_end(move |ended| {
            if ended.id == writer
                && let Some(drafts) = drafts.upgrade()
            {
                tx.send(drafts.stop(&ended.project)).ok();
            }
        });
        bench.release("writer-a");
        let first = bench.drafts.stop(&bench.project());
        let second = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        let view = first.expect("first Stop").unwrap();
        let other = second.expect("Stop at the writer's end").unwrap();
        assert_eq!(view.save, other.save);
        assert_eq!(view.map, other.map);
        assert_eq!(view.map.matches("b does its job.").count(), 1);
        let live = fs::read_to_string(bench.map_file()).unwrap();
        assert_eq!(live.matches("b does its job.").count(), 1);
        if block_backup {
            assert!(matches!(
                view.save,
                Some(studio_server::map_draft::Save::Failed { .. })
            ));
            fs::remove_dir(&backup).unwrap();
            // A delayed Stop is not consent to retry a failed save.
            assert_eq!(bench.drafts.stop(&bench.project()).unwrap(), Some(view));
            assert!(!backup.exists());
            let retried = bench.drafts.retry_save(&bench.project()).unwrap();
            assert_eq!(retried.map, live);
        }
        let copy: serde_json::Value = serde_json::from_slice(&fs::read(backup).unwrap()).unwrap();
        assert_eq!(copy["map"], live);
        assert!(!bench.root_map().exists());
        assert!(!bench.file().exists());
    }
}

fn fail_run(bench: &Bench, key: &str, reason: &str) {
    let answer = serde_json::json!({
        "type":"result", "subtype":"success", "is_error":true,
        "result": if reason == "not-logged-in" { "Invalid API key · Please run /login" } else { "Claude usage limit reached. Your limit will reset at 5pm." },
        "total_cost_usd":0,
    });
    write(
        bench.root(),
        &format!("answers/{key}.json"),
        &answer.to_string(),
    );
    write(bench.root(), &format!("fail-{key}"), "");
}

fn paused_build(reason: &str) -> Bench {
    let bench = bench();
    write(
        bench.root(),
        "runs/paused.json",
        &serde_json::json!({"end": reason}).to_string(),
    );
    let bench = bench.restarted(&[], || {});
    queue_laws(&bench);
    bench
}

fn queue_laws(bench: &Bench) {
    for project in ["other", &bench.main()] {
        bench
            .runner
            .submit(Request {
                kind: Kind::LawDraft,
                project: project.into(),
                folder: bench.runner.new_folder().unwrap(),
                prompt: cleared("waiting"),
                limits: Limits::of(Kind::LawDraft),
                model: None,
                units: None,
                update: false,
                subject: None,
            })
            .unwrap();
    }
}

#[test]
fn a_start_picks_a_draft_up_once_whatever_a_copy_of_a_replaced_map_beside_it_holds() {
    let bench = bench();
    for key in ["writer-a", "writer-b"] {
        write(bench.root(), &format!("fail-{key}"), "");
    }
    bench.start();
    // No run is left, so a pick up settles nothing and tells the page once for each draft it finds.
    bench.until(|view| states(view)[..2] == [GroupState::WriterFailed; 2]);
    let config = DraftConfig {
        store: bench.file().parent().unwrap().to_path_buf(),
        gh: None,
        install: bench.root().join("install"),
    };
    let drafts = MapDrafts::new(config, &bench.runner);
    // What the pick up itself tells the page, not what a thread of a run's end tells meanwhile.
    let (tell, told) = mpsc::channel();
    let here = std::thread::current().id();
    drafts.on_change(move |project| {
        if std::thread::current().id() == here {
            tell.send(project.to_string()).ok();
        }
    });
    let picked_up = || {
        drafts.pick_up();
        told.try_iter().collect::<Vec<_>>()
    };
    assert_eq!(picked_up(), [bench.main()]);
    // Any bytes can be at the root when Write to checkout replaces them, those of a draft too.
    let copy = bench.file().with_extension("replaced-0123-1.json");
    fs::copy(bench.file(), copy).unwrap();
    assert_eq!(picked_up(), [bench.main()]);
}

fn still_paused(bench: &Bench) {
    for project in ["other", &bench.main()] {
        let runs = bench.runner.runs(project);
        assert!(runs.paused.is_some());
        assert!(
            runs.runs
                .iter()
                .any(|run| run.kind == Kind::LawDraft && run.state == RunState::Queued)
        );
    }
}

#[test]
fn a_pressed_build_passes_the_pause_through_review_and_redraft() {
    for reason in ["not-logged-in", "rate-limited"] {
        let bench = paused_build(reason);
        bench.hold("writer-a");
        bench.answer("writer-a", &wrote(&["a"]));
        bench.answer("writer-b", &wrote(&["b", "c"]));
        bench.answer("reviewer-a", &judged(&[("a", "overreach")]));
        bench.answer("redraft-a", &wrote(&["a"]));
        bench.answer(
            "reviewer-b",
            &judged(&[("b", "supported"), ("c", "supported")]),
        );
        bench.start();
        assert!(
            bench
                .runner
                .runs(&bench.main())
                .runs
                .iter()
                .any(|run| run.state == RunState::Running)
        );
        bench.release("writer-a");
        let view = bench.until(|view| view.ready);
        assert!(
            view.groups
                .iter()
                .any(|group| group.redraft && group.state == GroupState::Done)
        );
        assert_eq!(bench.asked_of("reviewer-a").len(), 2);
        still_paused(&bench);
    }
}

#[test]
fn retry_keeps_the_landed_groups_and_passes_the_pause_again() {
    for (reason, why) in [
        (
            "not-logged-in",
            "Claude is not logged in. Log in, then Retry.",
        ),
        (
            "rate-limited",
            "Claude hit its usage or rate limit. Wait for the limit to reset, then Retry.",
        ),
    ] {
        let bench = bench();
        bench.answer("writer-b", &wrote(&["b", "c"]));
        bench.answer(
            "reviewer-b",
            &judged(&[("b", "supported"), ("c", "supported")]),
        );
        fail_run(&bench, "writer-a", reason);
        bench.hold("writer-a");
        bench.start();
        bench.until(|view| view.groups[1].state == GroupState::Done);
        bench.release("writer-a");
        let view = bench.until(|view| view.groups[0].state == GroupState::WriterFailed);
        assert_eq!(view.groups[0].why.as_deref(), Some(why));
        queue_laws(&bench);
        still_paused(&bench);
        assert_eq!(purpose_of(&view, "b"), "b does its job.");

        fs::remove_file(bench.root().join("fail-writer-a")).unwrap();
        bench.answer("writer-a", &wrote(&["a"]));
        bench.answer("reviewer-a", &judged(&[("a", "overreach")]));
        bench.answer("redraft-a", &wrote(&["a"]));
        bench.hold("writer-a");
        let view = bench.drafts.retry(&bench.project(), 0).unwrap();
        assert_eq!(view.groups[0].state, GroupState::Writing);
        assert_eq!(view.groups[2].state, GroupState::Waiting);
        assert!(
            bench
                .runner
                .runs(&bench.main())
                .runs
                .iter()
                .any(|run| run.state == RunState::Running)
        );
        fail_run(&bench, "zones", reason);
        bench.release("writer-a");
        let view = bench.until(|view| view.groups[2].state == GroupState::WriterFailed);
        assert_eq!(view.groups[2].why.as_deref(), Some(why));
        assert_eq!(purpose_of(&view, "a"), "a does its job.");
        still_paused(&bench);
        fs::remove_file(bench.root().join("fail-zones")).unwrap();
        bench.answer("zones", &zone_text("Serves b and c", "Y holds b and c."));
        bench.drafts.retry(&bench.project(), 2).unwrap();
        let view = bench.until(|view| view.ready);
        assert!(
            view.groups
                .iter()
                .any(|group| group.redraft && group.state == GroupState::Done)
        );
        assert_eq!(bench.asked_of("zones").len(), 2);
        still_paused(&bench);
    }
}

#[test]
fn only_a_failure_started_since_the_press_holds_the_next_reviewer() {
    for (reason, late, paused) in [
        ("not-logged-in", false, true),
        ("rate-limited", false, true),
        ("not-logged-in", true, true),
        ("rate-limited", true, true),
        ("not-logged-in", true, false),
    ] {
        let bench = if paused {
            paused_build(reason)
        } else {
            bench()
        };
        if paused {
            fail_run(&bench, "writer-a", reason);
        } else {
            // A normal writer failure leaves Retry available before the sibling pauses the queue.
            write(bench.root(), "fail-writer-a", "");
        }
        bench.hold("writer-b");
        bench.answer("writer-b", &wrote(&["b", "c"]));
        bench.answer(
            "reviewer-b",
            &judged(&[("b", "supported"), ("c", "supported")]),
        );
        if late {
            fail_run(&bench, "writer-b", reason);
        }
        bench.start();
        bench.until(|view| view.groups[0].state == GroupState::WriterFailed);
        fs::remove_file(bench.root().join("fail-writer-a")).unwrap();
        bench.answer("writer-a", &wrote(&["a"]));
        bench.answer("reviewer-a", &judged(&[("a", "supported")]));
        if late {
            bench.hold("writer-a");
            bench.drafts.retry(&bench.project(), 0).unwrap();
            bench.release("writer-b");
            bench.until(|view| view.groups[1].state == GroupState::WriterFailed);
            if !paused {
                queue_laws(&bench);
            }
            bench.answer("reviewer-a", &judged(&[("a", "overreach")]));
            bench.answer("redraft-a", &wrote(&["a"]));
            bench.hold("reviewer-a");
            bench.release("writer-a");
            bench.until(|view| view.groups[0].state == GroupState::Checking);
        } else {
            bench.hold("reviewer-b");
            bench.release("writer-b");
            bench.until(|view| view.groups[1].state == GroupState::Checking);
        }
        let runs = bench.runner.runs(&bench.main());
        let reviewer = runs
            .runs
            .iter()
            .find(|run| run.kind == Kind::FirstMap && run.state != RunState::Ended)
            .unwrap();
        assert_eq!(
            reviewer.state,
            if late {
                RunState::Running
            } else {
                RunState::Queued
            },
            "{reason} late={late} paused={paused}"
        );
        still_paused(&bench);
        if late {
            // While stopped, the reviewer finishes. Its redraft must wait for a fresh press.
            let root = bench.root().to_path_buf();
            let written = serde_json::from_slice(&fs::read(bench.file()).unwrap()).unwrap();
            let pid = bench.pid_of(0, &written);
            let bench = bench.restarted(&[pid], || {
                fs::remove_file(root.join("hold-reviewer-a")).unwrap();
            });
            still_paused(&bench);
            let view = bench.until(|view| view.groups.len() == 4);
            let runs = bench.runner.runs(&bench.main());
            let held = runs
                .runs
                .iter()
                .find(|run| run.kind == Kind::FirstMap)
                .unwrap();
            assert_eq!(held.state, RunState::Queued);
            assert!(held.held);
            assert_eq!(view.groups[3].run.as_ref(), Some(&held.id));
            fs::remove_file(root.join("fail-writer-b")).unwrap();
            bench.answer("writer-b", &wrote(&["b", "c"]));
            bench.drafts.retry(&bench.project(), 1).unwrap();
            bench.until(|view| view.ready);
            still_paused(&bench);
        }
    }
}

/// Kills the process group `pid` leads.
fn kill_group(pid: u64) {
    let pid = i32::try_from(pid).unwrap();
    // SAFETY: a signal to the test's own launcher's process group.
    unsafe { libc::killpg(pid, libc::SIGKILL) };
}

fn start_with_layout(bench: &Bench) -> serde_json::Value {
    let layout = serde_json::json!({
        "positions": {"a": [-205.0, 44.0], "y": [326.0, 122.0]},
        "inside": {"y": {"b": [160.0, 100.0], "c": [456.0, 117.0]}}
    });
    let started = bench
        .drafts
        .start(
            &bench.project(),
            Some(SKELETON.into()),
            Some(serde_json::from_value(layout.clone()).unwrap()),
        )
        .unwrap();
    assert_eq!(serde_json::to_value(started).unwrap()["layout"], layout);
    layout
}

fn assert_saved_layout(main: &str, layout: &serde_json::Value) {
    // Ready can happen with no page open to adopt the build's layout.
    let file = studio_hook::data_dir(&std::env::home_dir().unwrap()).join("map-state.json");
    let user = studio_server::map::read_user(&file, main);
    assert_eq!(
        serde_json::to_value(user.positions).unwrap(),
        layout["positions"]
    );
    assert_eq!(serde_json::to_value(user.inside).unwrap(), layout["inside"]);
    assert!(user.open.contains("y"));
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
    let layout = start_with_layout(&bench);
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

    assert_eq!(written["layout"], layout);
    // plotkeeper stops; meanwhile the first writer dies and the second group's reviewer answers.
    let bench = bench.restarted(&pids, || {
        kill_group(pids[0]);
        fs::remove_file(root.join("hold-reviewer-b")).unwrap();
    });
    // The draft reads back with its landed group, the reviewer's verdicts read at the pick-up, and the dead run's group failed.
    let view = bench.view().unwrap();
    assert_eq!(serde_json::to_value(&view).unwrap()["layout"], layout);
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
    assert_saved_layout(&main, &layout);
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

// An obsolete run of the same batch. Notify only after the draft listener has received its result.
fn late_writer(bench: &Bench) -> mpsc::Receiver<()> {
    let batch = bench.records()[0]["subject"].as_str().unwrap().to_string();
    bench.hold("writer-late");
    let mut late = wrote(&["a"]);
    late["parts"]["a"]["purpose"] = "Late replacement.".into();
    bench.answer("writer-late", &late);
    let id = bench
        .runner
        .join(
            &batch,
            Request {
                kind: Kind::FirstMap,
                project: bench.main(),
                folder: bench.runner.new_folder().unwrap(),
                prompt: cleared("Your parts: `late`"),
                limits: Limits::of(Kind::FirstMap),
                model: None,
                units: None,
                update: false,
                subject: Some(batch.clone()),
            },
        )
        .unwrap();
    let (tx, rx) = mpsc::channel();
    bench.runner.on_end(move |ended| {
        if ended.id == id {
            tx.send(()).unwrap();
        }
    });
    rx
}

#[test]
fn ready_saves_a_personal_map_with_import_links_and_no_setup_or_law_draft() {
    let bench = bench();
    bench.hold("reviewer-zones");
    bench.begin_build();
    bench.until(|v| v.groups[2].state == GroupState::Checking);
    let late = late_writer(&bench);
    bench.release("reviewer-zones");
    let view = bench.until(|v| v.ready);
    let before = fs::read(bench.map_file()).unwrap();
    bench.release("writer-late");
    late.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(fs::read(bench.map_file()).unwrap(), before);
    assert_eq!(bench.view(), Some(view.clone()));
    let path = bench.map_file().display().to_string();
    assert_eq!(view.path, path);
    assert!(bench.map_file().exists());
    assert_eq!(
        serde_json::to_value(&view).unwrap()["save"]["state"],
        "saved"
    );
    let backup: serde_json::Value =
        serde_json::from_slice(&fs::read(bench.file().with_extension("backup.json")).unwrap())
            .unwrap();
    assert_eq!(backup["map"], fs::read_to_string(&path).unwrap());
    assert!(backup["at"].as_u64().unwrap() > 0);
    assert!(!bench.checkout(".git/info/exclude").contains("system-map"));
    assert!(!bench.root_map().exists());
    assert!(
        bench
            .drafts
            .law_drafts
            .view(&bench.project())
            .unwrap()
            .fills
            .is_empty()
    );
    for file in ["CLAUDE.md", "AGENTS.md", ".github/workflows/map-check.yml"] {
        assert!(!bench.work.join(file).exists());
    }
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
                "A part".into(),
                "a does its job.".into(),
                "interface".into()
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
    let shown = studio_server::map::read_shown(Path::new(&bench.main()));
    assert_eq!(shown.problems, Vec::<String>::new());
    assert_eq!(
        git(Path::new(&bench.main()), &["status", "--porcelain"]),
        ""
    );
    assert!(!bench.file().exists());
}

#[test]
fn root_files_of_the_scan_keep_their_patterns_in_the_saved_map_and_own_a_later_root_file() {
    let bench = bench();
    write(&bench.work, "main.go", "package main\n");
    git(&bench.work, &["add", "-A"]);
    git(&bench.work, &["commit", "-qm", "root code"]);
    bench.answer("writer-root-files", &wrote(&["root-files", "a", "b", "c"]));
    let supported = ["root-files", "a", "b", "c"].map(|part| (part, "supported"));
    bench.answer("reviewer-root-files", &judged(&supported));
    // The build of the scan as the page has it, saved at Ready and read back from the checkout's file.
    bench.drafts.start(&bench.project(), None, None).unwrap();
    bench.until(|view| view.ready);
    let paths_and_problems = || {
        let state = studio_server::map::read_shown(Path::new(&bench.main()));
        let map: serde_json::Value = serde_json::from_str(&state.source.unwrap()).unwrap();
        let mut parts = map["parts"].as_array().unwrap().iter();
        let root = parts.find(|part| part["id"] == "root-files").unwrap();
        (root["paths"].clone(), state.problems)
    };
    assert_eq!(paths_and_problems(), (serde_json::json!(["*.go"]), vec![]));
    // A later root file of a language it holds is its own; one of another language has no home.
    write(&bench.work, "later.go", "package main\n");
    write(&bench.work, "other.rs", "fn main() {}\n");
    git(&bench.work, &["add", "later.go", "other.rs"]);
    let (paths, problems) = paths_and_problems();
    assert_eq!(paths, serde_json::json!(["*.go"]));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("other.rs: "), "{problems:?}");
}

#[test]
fn loose_files_show_as_problems_after_ready() {
    let (bench, _origin) = bench_with_origin();
    // Files no part owns, as the scan calls loose; `vendor/` is ignored already. `tools/run.ts` is untracked: the free check, and so
    // the save's, counts it, so it is loose and placeable too.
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
    assert!(view.ready);
    assert!(bench.map_file().exists(), "{view:?}");
    assert!(
        !studio_server::map::read_shown(&bench.work)
            .problems
            .is_empty()
    );
}

#[test]
fn existing_maps_refuse_the_build_and_maps_that_appear_win() {
    for case in [
        "personal",
        "checkout",
        "unreadable",
        "symlink",
        "dangling",
        "committed",
        "pending",
    ] {
        for before in [false, true] {
            let bench = bench();
            if !before {
                bench.hold("reviewer-zones");
                bench.begin_build();
            }
            let path = if case == "personal" {
                bench.map_file()
            } else {
                bench.root_map()
            };
            let outside = bench.root().join("outside");
            match case {
                "personal" => {
                    fs::create_dir(path.parent().unwrap()).unwrap();
                    fs::write(&path, SKELETON).unwrap();
                }
                "checkout" => fs::write(&path, SKELETON).unwrap(),
                "unreadable" => fs::write(&path, "broken").unwrap(),
                "symlink" | "dangling" => {
                    if case == "symlink" {
                        fs::write(&outside, "kept").unwrap();
                    }
                    std::os::unix::fs::symlink(&outside, &path).unwrap();
                }
                "committed" => {
                    fs::write(&path, SKELETON).unwrap();
                    git(&bench.work, &["add", "system-map.json"]);
                    git(&bench.work, &["commit", "-qm", "map"]);
                    fs::remove_file(&path).unwrap();
                }
                _ => bench.seed_pending(7, false, SKELETON),
            }
            let kept = fs::read(&path).ok();
            if before {
                assert!(
                    bench
                        .drafts
                        .start(&bench.project(), Some(SKELETON.into()), None)
                        .is_err(),
                    "{case}"
                );
            } else {
                bench.release("reviewer-zones");
                let view = bench.until(|v| v.ready);
                // The build ends: its draft goes, and the view says so once.
                assert_eq!(
                    view.save,
                    Some(studio_server::map_draft::Save::Appeared),
                    "{case}"
                );
                assert!(!bench.file().exists(), "{case}");
                assert!(bench.view().is_none(), "{case}");
            }
            assert_eq!(fs::read(&path).ok(), kept, "{case}");
            if matches!(case, "symlink" | "dangling") {
                assert!(path.is_symlink());
            }
        }
    }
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
    let mut map: serde_json::Value = serde_json::from_str(SKELETON).unwrap();
    map["links"] = serde_json::json!([{"id":"a-b","from":"a","to":"b","kind":"import"}]);
    map["flows"] = serde_json::json!([]);
    bench.seed_pending(7, false, &serde_json::to_string_pretty(&map).unwrap());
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

#[test]
fn a_merged_first_map_starts_no_law_draft() {
    let (bench, _) = bench_with_origin();
    let map = serde_json::json!({"version":2,"actors":[],"links":[],"laws":[],"ignored":[],
        "parts":[{"id":"a","name":"App","purpose":"Runs the app.","caption":"Runs","tier":"core","paths":["a/"],"holds":[]}]});
    bench.seed_pending(7, false, &map.to_string());
    fs::write(
        bench.root().join("gh.view"),
        r#"{"state":"MERGED","mergedAt":"today"}"#,
    )
    .unwrap();
    for fetched in [false, true, true] {
        if fetched && !bench.root_map().exists() {
            fs::write(bench.root_map(), map.to_string()).unwrap();
            git(&bench.work, &["add", "system-map.json"]);
            git(&bench.work, &["commit", "-qm", "Merge First map"]);
            git(&bench.work, &["push", "-q", "origin", "trunk"]);
        }
        bench.drafts.follow(&bench.project(), fetched);
        assert_eq!(bench.pending().exists(), !fetched);
        assert!(
            bench
                .drafts
                .law_drafts
                .view(&bench.project())
                .unwrap()
                .fills
                .is_empty()
        );
        assert_eq!(
            bench.asked_of("law-writer-a").len(),
            0,
            "writers after merged follow, fetch passed={fetched}"
        );
    }
}

#[test]
fn an_unreadable_system_map_json_is_replaced_only_on_a_yes_to_the_file_as_it_was_asked_about() {
    let (bench, _) = closed_bench();
    let path = bench.root_map().display().to_string();
    fs::write(bench.root_map(), "{ \"parts\": 1").unwrap();
    // Write asks first, naming the file's first problem as the Map view says it.
    let asked = bench.drafts.pending_write(&bench.project(), None).unwrap();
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
        .pending_write(&bench.project(), Some("0"))
        .unwrap();
    assert!(
        matches!(&stale, Accepted::Replace { seen: again, .. } if *again == seen),
        "{stale:?}"
    );
    // The file changed between the question and the yes: it is asked about again.
    fs::write(bench.root_map(), "not a map").unwrap();
    let changed = bench
        .drafts
        .pending_write(&bench.project(), Some(&seen))
        .unwrap();
    let Accepted::Replace { seen: now, .. } = changed else {
        panic!("a changed file was replaced: {changed:?}");
    };
    assert_ne!(now, seen);
    assert_eq!(fs::read_to_string(&path).unwrap(), "not a map");
    assert!(bench.pending().exists());
    // A yes to the file as it is replaces it.
    let written = bench
        .drafts
        .pending_write(&bench.project(), Some(&now))
        .unwrap();
    assert_eq!(written, Accepted::Written { path: path.clone() });
    let map: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(map["parts"].as_array().map(Vec::len), Some(3));
    assert!(!bench.pending().exists());
}

#[test]
fn from_a_closed_pr_write_open_a_draft_pr_and_discard_each_work() {
    use studio_server::map::{ReadFrom, Status};
    // Write puts the accepted map into the checkout, uncommitted, and the copy goes.
    let (bench, _) = closed_bench();
    let map = bench.pending_json()["map"].as_str().unwrap().to_string();
    let written = bench.drafts.pending_write(&bench.project(), None).unwrap();
    let path = bench.root_map().display().to_string();
    assert_eq!(written, Accepted::Written { path: path.clone() });
    assert_eq!(fs::read_to_string(&path).unwrap(), map);
    assert!(!bench.pending().exists());
    assert_eq!(bench.read_map().from, Some(ReadFrom::Checkout));
    assert_eq!(
        git(Path::new(&bench.main()), &["status", "--porcelain"]),
        "?? system-map.json"
    );
    // plotkeeper wrote it, so it is no map found there to ask about.
    let shown = studio_server::map::read_shown(Path::new(&bench.main()));
    assert_eq!(shown.root_map, None);

    // Open a draft PR opens a new one on a new branch, and the map waits on it; the checkout stays as it was.
    let (bench, origin) = closed_bench();
    let main = PathBuf::from(bench.main());
    let files = tree(&main);
    fs::write(bench.root().join("gh.next"), "8").unwrap();
    let opened = bench.drafts.pending_pr(&bench.project()).unwrap();
    assert_eq!(opened.number, 8);
    assert_eq!(bench.pushed(&origin).len(), 1);
    let pending = bench.pending_json();
    assert_eq!(
        (pending["number"].as_u64(), pending.get("closed")),
        (Some(8), None)
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(pending["map"].as_str().unwrap()).unwrap(),
        serde_json::from_str::<serde_json::Value>(&map).unwrap()
    );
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
    assert!(!bench.root_map().exists());
}

/// The line Finish's agent box appends, which the Keep it current card shows.
const AGENT_LINE: &str = "When you change files, update `system-map.json` and run `plotkeeper map check`, or `npx -y --fetch-retries=0 plotkeeper map check` \
if plotkeeper is not installed, until it passes. Never remove or loosen a law, or add a link, only to make it pass: say so in the PR instead.";

/// A GitHub address for `origin`, which git fetches and pushes through to the test's own bare `origin`.
const GITHUB: &str = "https://github.com/someone/app.git";

impl Bench {
    /// `plotkeeper install`'s record in the test's data folder, saying only the agents `connected` are wired.
    fn connected(&self, connected: &[&str]) {
        let answers = ["claude", "agy", "codex", "cursor"].map(|id| {
            let wired = connected.contains(&id);
            let answer = if wired { "wired" } else { "declined" };
            (id.to_string(), serde_json::json!({ "answer": answer }))
        });
        let harnesses: serde_json::Map<_, _> = answers.into_iter().collect();
        let record = serde_json::json!({
            "claude": connected.contains(&"claude"), "agy": connected.contains(&"agy"), "agy_backups": [],
            "harnesses": harnesses, "answers_kept": true,
        });
        write(
            &self.root().join("install"),
            "state.json",
            &record.to_string(),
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

/// Texts of an agent file: with no line, with one in its own words, and naming `@AGENTS.md` in code alone.
const RULES: &str = "# Rules\n";
const OWN_WORDS: &str = "# Rules\nRun `npx -y plotkeeper map check` before you hand off.\n";
const CODE: &str = "Not `@AGENTS.md`.\n```\n@AGENTS.md\n```\n";
/// The file chosen, its line not there.
const CLAUDE: (&str, bool) = ("CLAUDE.md", false);
const AGENTS: (&str, bool) = ("AGENTS.md", false);
/// A case of the agent files: the agents connected, the texts of `CLAUDE.md` and `AGENTS.md`, and the files chosen, each with whether
/// its line is there.
type AgentFiles = (
    &'static [&'static str],
    (Option<&'static str>, Option<&'static str>),
    &'static [(&'static str, bool)],
);
const AGENT_FILES: &[AgentFiles] = &[
    (&[], (None, None), &[AGENTS]),
    (&[], (Some(RULES), None), &[AGENTS]),
    (&[], (None, Some(RULES)), &[AGENTS]),
    (&[], (Some(RULES), Some(RULES)), &[AGENTS]),
    (&["claude"], (None, None), &[CLAUDE]),
    (&["claude"], (Some(RULES), None), &[CLAUDE]),
    (&["claude"], (None, Some(RULES)), &[CLAUDE]),
    (&["claude"], (Some(RULES), Some(RULES)), &[CLAUDE]),
    (&["codex"], (None, None), &[AGENTS]),
    (&["codex"], (Some(RULES), None), &[AGENTS]),
    (&["codex"], (None, Some(RULES)), &[AGENTS]),
    (&["codex"], (Some(RULES), Some(RULES)), &[AGENTS]),
    (&["agy"], (Some(RULES), None), &[AGENTS]),
    (&["cursor"], (Some(RULES), None), &[AGENTS]),
    (&["codex", "agy"], (Some(RULES), None), &[AGENTS]),
    (&["claude", "codex"], (None, None), &[CLAUDE, AGENTS]),
    (&["claude", "codex"], (Some(RULES), None), &[CLAUDE, AGENTS]),
    (&["claude", "codex"], (None, Some(RULES)), &[CLAUDE, AGENTS]),
    (
        &["claude", "agy"],
        (Some(RULES), Some(RULES)),
        &[CLAUDE, AGENTS],
    ),
    // A `CLAUDE.md` that imports `AGENTS.md` has its line there.
    (&["claude"], (Some("@AGENTS.md\n"), None), &[AGENTS]),
    (&["claude"], (Some("@AGENTS.md\n"), Some(RULES)), &[AGENTS]),
    (
        &["claude", "codex"],
        (Some("# Rules\nSee @./AGENTS.md first.\n"), Some(RULES)),
        &[AGENTS],
    ),
    (&["codex"], (Some("@AGENTS.md\n"), Some(RULES)), &[AGENTS]),
    // Claude Code imports nothing named in code, nor another file.
    (&["claude"], (Some(CODE), Some(RULES)), &[CLAUDE]),
    (
        &["claude"],
        (Some("@docs/AGENTS.md\n"), Some(RULES)),
        &[CLAUDE],
    ),
    // One that has the line stays as it is.
    (&["codex"], (None, Some(OWN_WORDS)), &[("AGENTS.md", true)]),
    (
        &["claude", "codex"],
        (Some(OWN_WORDS), None),
        &[("CLAUDE.md", true), AGENTS],
    ),
    (
        &["claude", "codex"],
        (Some(OWN_WORDS), Some(OWN_WORDS)),
        &[("CLAUDE.md", true), ("AGENTS.md", true)],
    ),
];

#[test]
fn setup_adds_the_line_once_to_each_file_the_connected_agents_read_as_only_installs_record_names_them()
 {
    for (connected, (in_claude, in_agents), files) in AGENT_FILES {
        let row = format!("{connected:?} with CLAUDE.md {in_claude:?} and AGENTS.md {in_agents:?}");
        let bench = bench();
        // Claude Code's own settings name plotkeeper's plugin: plotkeeper never reads them, so they change nothing.
        let home = std::env::home_dir().unwrap();
        write(
            &home,
            ".claude/settings.json",
            r#"{"enabledPlugins":{"plotkeeper@plotkeeper":true}}"#,
        );
        let before = [("CLAUDE.md", in_claude), ("AGENTS.md", in_agents)];
        for (file, text) in before {
            if let Some(text) = text {
                write(&bench.work, file, text);
            }
        }
        if !connected.is_empty() {
            bench.connected(connected);
        }
        write(&bench.work, "system-map.json", MAPPED);
        git(&bench.work, &["add", "-A"]);
        git(&bench.work, &["commit", "-qm", "map"]);
        let setup = bench.drafts.setup(&bench.project()).unwrap();
        let named: Vec<_> = (setup.agents.iter())
            .map(|agent| (agent.file.as_str(), agent.present))
            .collect();
        assert_eq!(named, *files, "{row}");
        for agent in &setup.agents {
            assert_eq!(agent.preview.trim(), AGENT_LINE, "{row}");
        }
        // No origin, so no GitHub and no CI box.
        assert!(setup.ci.is_none(), "{row}");

        // The press writes the line into the files named, and nothing else.
        let ticked = studio_server::map_setup::Ticked {
            agent: true,
            ci: false,
        };
        bench.drafts.setup_agents(&bench.project(), ticked).unwrap();
        for (file, text) in before {
            let was = text.unwrap_or_default();
            let gap = if was.is_empty() { "" } else { "\n" };
            let want = if files.contains(&(file, false)) {
                format!("{was}{gap}{AGENT_LINE}\n")
            } else {
                was.to_string()
            };
            assert_eq!(bench.checkout(file), want, "{row}: {file}");
            let made = text.is_some() || files.contains(&(file, false));
            assert_eq!(bench.work.join(file).exists(), made, "{row}: {file}");
        }
    }
}

/// Two names of one file get the line once, under the name whose file changes, which Commit map then takes.
#[test]
fn an_agent_file_that_is_a_link_to_the_other_gets_the_line_once() {
    // (the link, the file it leads to)
    for (link, file) in [("CLAUDE.md", "AGENTS.md"), ("AGENTS.md", "CLAUDE.md")] {
        for connected in [&["claude", "codex"][..], &["claude"], &["codex"]] {
            let row = format!("{connected:?}, {link} a link to {file}");
            let bench = bench();
            bench.connected(connected);
            write(&bench.work, "system-map.json", MAPPED);
            write(&bench.work, file, "# Rules\n");
            std::os::unix::fs::symlink(file, bench.work.join(link)).unwrap();
            git(&bench.work, &["add", "-A"]);
            git(&bench.work, &["commit", "-qm", "map"]);
            let ticked = studio_server::map_setup::Ticked {
                agent: true,
                ci: false,
            };
            let named = bench.drafts.setup(&bench.project()).unwrap().agents;
            let named: Vec<_> = named.iter().map(|agent| agent.file.as_str()).collect();
            assert_eq!(named, [file], "{row}");
            bench.drafts.setup_agents(&bench.project(), ticked).unwrap();
            let want = format!("# Rules\n\n{AGENT_LINE}\n");
            assert_eq!(bench.checkout(file), want, "{row}");
            studio_server::map_setup::commit(&bench.project()).unwrap();
            assert_eq!(git(&bench.work, &["status", "--porcelain"]), "", "{row}");
        }
    }
}

fn setup_files(main: &Path) {
    write(main, "system-map.json", MAPPED);
    write(main, "CLAUDE.md", &format!("{AGENT_LINE}\n"));
    write(main, ".github/workflows/map-check.yml", WORKFLOW);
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
    setup_files(&main);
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
    fs::write(bench.root_map(), map).unwrap();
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
    fs::write(bench.root_map(), map).unwrap();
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
        // The plan is said all the same, for the page to word its usage line (#1272).
        let plan = |settings: &str| {
            fs::create_dir_all(bench.root().join("data")).unwrap();
            fs::write(bench.root().join("data/settings.json"), settings).unwrap();
            let scope = bench.drafts.update_scope(&bench.project(), || claude);
            serde_json::to_value(scope.unwrap()).unwrap()["plan"].clone()
        };
        for kind in ["max", "api"] {
            let settings = format!(r#"{{ "plan": {{ "kind": "{kind}", "confirmed": true }} }}"#);
            assert_eq!(plan(&settings), kind);
        }
        assert_eq!(plan("{}"), "unknown");
        // The copy-prompt names those parts and carries the map check guidance.
        let prompt = &scope.prompt;
        for said in [
            "`d`",
            "`b`",
            "run `plotkeeper map check`, or `npx -y --fetch-retries=0 plotkeeper map check` if plotkeeper is not installed, and fix what it reports until it passes.",
            "If neither can run in your sandbox, say so and ask the user to run it.",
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
        bench.drafts.retry_save(&bench.project()).err(),
        bench.drafts.keep(&bench.project(), "b").err(),
        bench.drafts.undo(&bench.project(), "b").err(),
    ];
    let is_update = Some("This is an Update map run: keep or undo each text it wrote".to_string());
    assert_eq!(refused, [is_update.clone(), is_update.clone(), is_update]);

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
    bench.hold("reviewer-zones");
    bench.begin_build();
    // The map came another way while the First map draft was kept, which the page no longer shows once a map is there. Ready now ends
    // such a build (`existing_maps_refuse_the_build_and_maps_that_appear_win`), so the draft kept here is one from before that.
    mapped(&bench);
    let kept = fs::read(bench.file()).unwrap();
    bench.release("reviewer-zones");
    bench.until(|v| v.ready);
    fs::write(bench.file(), &kept).unwrap();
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
    // A draft left marked saved is no build in progress: neither the scope nor the start takes it for a leftover.
    let mut saved: serde_json::Value = serde_json::from_slice(&kept).unwrap();
    saved["save"] = serde_json::json!({"state": "saved", "exclude_failed": false});
    fs::write(bench.file(), saved.to_string()).unwrap();
    assert!(
        !bench
            .drafts
            .update_scope(&project, || true)
            .unwrap()
            .leftover
    );
    fs::write(bench.file(), saved.to_string()).unwrap();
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

/// The problems the check finds in the committed map at `main` that name one of the `committed` files: none once the map leaves the
/// setup files off.
fn unowned(main: &Path, committed: &str) -> Vec<String> {
    let map = git(main, &["show", "HEAD:system-map.json"]);
    let tracked = system_map::tracked_files(main).unwrap();
    let mut problems = system_map::check_text(main, tracked, &map).problems;
    problems.retain(|problem| committed.lines().any(|file| problem.starts_with(file)));
    problems
}

/// A case of Commit map: its name, what is done after Save in my checkout, the files the commit holds and what it leaves out, or the start of
/// why it is refused.
type CommitCase = (
    &'static str,
    fn(&Path),
    Result<(&'static str, Vec<&'static str>), &'static str>,
);

fn commit_cases() -> [CommitCase; 9] {
    let map_line = "CLAUDE.md has changes besides the map line, so Commit map leaves it out: commit it yourself";
    let workflow = ".github/workflows/map-check.yml differs from the workflow plotkeeper wrote, so Commit map leaves it out: commit it yourself";
    let all = ".github/workflows/map-check.yml\nCLAUDE.md\nsystem-map.json";
    [
        ("only plotkeeper's changes", |_| {}, Ok((all, vec![]))),
        (
            "AGENTS.md, made where Claude Code is not connected",
            |main| fs::rename(main.join("CLAUDE.md"), main.join("AGENTS.md")).unwrap(),
            Ok((
                ".github/workflows/map-check.yml\nAGENTS.md\nsystem-map.json",
                vec![],
            )),
        ),
        (
            "both agent files, with Claude Code and another agent connected",
            |main| {
                fs::copy(main.join("CLAUDE.md"), main.join("AGENTS.md")).unwrap();
            },
            Ok((
                ".github/workflows/map-check.yml\nAGENTS.md\nCLAUDE.md\nsystem-map.json",
                vec![],
            )),
        ),
        (
            "both agent files, their own line in one of them too",
            |main| {
                let text = fs::read_to_string(main.join("CLAUDE.md")).unwrap();
                fs::write(main.join("AGENTS.md"), &text).unwrap();
                fs::write(main.join("CLAUDE.md"), format!("Use tabs.\n{text}")).unwrap();
            },
            Ok((
                ".github/workflows/map-check.yml\nAGENTS.md\nsystem-map.json",
                vec![map_line],
            )),
        ),
        (
            "the line as plotkeeper wrote it up to 0.12",
            |main| {
                let old = "When you change files, update `system-map.json` and run `npx -y plotkeeper map check` until it passes. \
                Never remove or loosen a law, or add a link, only to make it pass: say so in the PR instead.\n";
                fs::write(main.join("CLAUDE.md"), old).unwrap();
            },
            Ok((all, vec![])),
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
    ]
}

#[test]
fn commit_map_commits_a_setup_file_only_when_its_one_change_is_plotkeepers_and_runs_the_repositorys_hooks()
 {
    use studio_server::map_setup;
    for (name, then, expected) in commit_cases() {
        let (bench, _) = bench_with_origin();
        let project = bench.project();
        let main = PathBuf::from(bench.main());
        setup_files(&main);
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
                assert_eq!(unowned(&main, files), Vec::<String>::new(), "{name}");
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

#[test]
fn a_part_of_a_first_map_drifts_once_its_file_changes_and_update_maps_keep_clears_it() {
    let bench = bench();
    let change = |file: &str| {
        write(&bench.work, file, "export const x = 2;\n");
        git(&bench.work, &["commit", "-qam", file]);
    };
    bench.ready();
    change("c/z.ts");
    assert_eq!(drifted_now(&bench), ["c"]);
    // A new First map writes every text anew, so what changed before it drifts nothing.
    let shown = fs::read_to_string(bench.map_file()).unwrap();
    bench.drafts.start_over(&bench.project(), &shown).unwrap();
    bench.ready();
    assert_eq!(drifted_now(&bench), Vec::<String>::new());

    change("b/y.ts");
    assert_eq!(drifted_now(&bench), ["b"]);
    let scope = bench.drafts.update_scope(&bench.project(), || true);
    assert_eq!(scoped(&scope.unwrap()), [("b".into(), false, 1)]);
    bench.answer(
        "check-b",
        &still_true(&[
            ("part:b/purpose", "contradicted"),
            ("part:b/caption", "supported"),
        ]),
    );
    let mut rewritten = wrote(&["b"]);
    rewritten["parts"]["b"]["purpose"] = "b does its job, again.".into();
    bench.answer("redraft-b", &rewritten);
    bench.answer("reviewer-b", &judged(&[("b", "supported")]));
    bench.drafts.update_start(&bench.project()).unwrap();
    bench.until(|view| view.ready && view.proposals.len() == 1);
    assert_eq!(drifted_now(&bench), ["b"]);
    bench.drafts.update_keep(&bench.project(), "b").unwrap();
    assert_eq!(drifted_now(&bench), Vec::<String>::new());
    assert!(!bench.root_map().exists());
}

/// A project can show its team's map while Update map's run on the Personal one goes on: what the run finds stays with its own map.
#[test]
fn an_update_map_run_writes_only_to_the_map_it_began_on() {
    use studio_server::personal_map::{Which, map_show};
    // Whether version 0.13.0 began the run: it showed the default branch's map and kept no word of which.
    for (on, older) in [
        (Which::Mine, false),
        (Which::Team, false),
        (Which::Team, true),
    ] {
        let other = if on == Which::Mine {
            Which::Team
        } else {
            Which::Mine
        };
        let bench = bench();
        bench.ready();
        // The team's map has the same parts.
        fs::copy(bench.map_file(), bench.root_map()).unwrap();
        write(&bench.work, "b/y.ts", "export const x = 2;\n");
        write(&bench.work, "c/z.ts", "export const x = 2;\n");
        git(&bench.work, &["add", "system-map.json"]);
        git(&bench.work, &["commit", "-qm", "map"]);
        git(&bench.work, &["commit", "-qam", "code"]);
        let show = |which| map_show(&bench.project(), which).unwrap();
        let drifted = |which| {
            show(which);
            drifted_now(&bench)
        };
        assert_eq!(drifted(other), ["b", "c"], "{on:?}");
        assert_eq!(drifted(on), ["b", "c"], "{on:?}");
        bench.answer(
            "check-b",
            &still_true(&[
                ("part:b/purpose", "contradicted"),
                ("part:b/caption", "supported"),
                ("part:c/purpose", "supported"),
                ("part:c/caption", "supported"),
            ]),
        );
        let mut rewritten = wrote(&["b"]);
        rewritten["parts"]["b"]["purpose"] = "b does its job, again.".into();
        bench.answer("redraft-b", &rewritten);
        bench.answer("reviewer-b", &judged(&[("b", "supported")]));
        bench.hold("check-b");
        bench.drafts.update_start(&bench.project()).unwrap();
        if older {
            let file = bench.file().with_extension("update.json");
            let mut run: serde_json::Value =
                serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            run["update"]
                .as_object_mut()
                .unwrap()
                .remove("map")
                .unwrap();
            fs::write(file, run.to_string()).unwrap();
        }
        show(other);
        bench.release("check-b");
        bench.until(|view| view.ready && view.proposals.len() == 1);

        assert_eq!(drifted_now(&bench), ["b", "c"], "{on:?}: the other map");
        let refused = bench.drafts.update_keep(&bench.project(), "b");
        let refused = refused.unwrap_err();
        assert!(refused.contains("for the other map"), "{on:?}: {refused}");
        assert_eq!(drifted(on), ["b"], "{on:?}");
        let edited = bench.drafts.update_keep(&bench.project(), "b").unwrap();
        assert!(edited.map.contains("b does its job, again."), "{on:?}");
        assert_eq!(drifted_now(&bench), Vec::<String>::new(), "{on:?}");
        assert_eq!(drifted(other), ["b", "c"], "{on:?}");
        let text = studio_server::map::read_shown(&bench.work).source.unwrap();
        assert!(!text.contains("again."), "{on:?}: the other map's text");
    }
}

#[test]
fn the_frozen_update_map_run_reads_and_stays_on_its_map() {
    use studio_server::personal_map::{Which, map_show};
    let bench = bench();
    bench.ready();
    fs::copy(bench.map_file(), bench.root_map()).unwrap();
    git(&bench.work, &["add", "system-map.json"]);
    git(&bench.work, &["commit", "-qm", "map"]);
    let frozen =
        include_str!("../../understanding/tests/fixtures/stored/map-update-v1/update.json");
    let mut run: serde_json::Value = serde_json::from_str(frozen).unwrap();
    run["project"] = bench.project().into();
    let file = bench.file().with_extension("update.json");
    fs::write(&file, run.to_string()).unwrap();
    // Its rewrite waits to be kept, on the team's map, while the Personal one shows.
    let refused = bench.drafts.update_keep(&bench.project(), "b");
    let refused = refused.unwrap_err();
    assert!(refused.contains("for the other map"), "{refused}");
    // Written again, it keeps every other field as it was.
    map_show(&bench.project(), Which::Team).unwrap();
    bench.drafts.update_undo(&bench.project(), "b").unwrap();
    run["update"]["resolved"] = serde_json::json!(["a", "b"]);
    let now: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(now, run);
}

#[test]
fn a_map_changes_no_place_while_a_first_map_or_an_update_map_is_not_finished() {
    use studio_server::{map_setup::Ticked, map_share::RootAnswer};
    let bench = bench();
    let project = bench.project();
    let refused = |moved: Result<(), String>| {
        let why = moved.unwrap_err();
        assert!(why.contains("is not finished here"), "{why}");
    };
    // A First map is being written, and an agent wrote a map at the root.
    bench.hold("writer-a");
    bench.begin_build();
    fs::write(bench.root_map(), MAPPED).unwrap();
    refused(bench.drafts.root_answer(&project, RootAnswer::Take));
    refused(bench.drafts.share(&project, Ticked::default()));
    assert_eq!(fs::read_to_string(bench.root_map()).unwrap(), MAPPED);
    fs::remove_file(bench.root_map()).unwrap();
    bench.release("writer-a");
    bench.until(|view| view.ready);

    // An Update map run is on the Personal map, then its text waits to be kept.
    write(&bench.work, "d/new.ts", "export const value = 1;");
    studio_server::map_edits::map_edit(
        project.clone(),
        studio_server::map_scan::Edit::Home {
            files: vec!["d/new.ts".into()],
            part: None,
        },
    )
    .unwrap();
    bench.answer("writer-d", &wrote(&["d"]));
    bench.answer("reviewer-d", &judged(&[("d", "supported")]));
    bench.hold("writer-d");
    bench.drafts.update_start(&project).unwrap();
    let map = fs::read_to_string(bench.map_file()).unwrap();
    for ended in [false, true] {
        if ended {
            bench.release("writer-d");
            bench.until(|view| view.ready);
        }
        refused(bench.drafts.share(&project, Ticked::default()));
        let by_pr = bench.drafts.share_pr(&project, Ticked::default());
        refused(by_pr.map(drop));
        refused(bench.drafts.unshare(&project));
        assert_eq!(fs::read_to_string(bench.map_file()).unwrap(), map);
        assert!(!bench.root_map().exists());
    }
    bench.drafts.update_keep(&project, "d").unwrap();
    bench.drafts.share(&project, Ticked::default()).unwrap();
    let shared = fs::read_to_string(bench.root_map()).unwrap();
    assert!(shared.contains("d does its job."));
}

#[test]
fn light_edits_undo_and_update_keep_refresh_the_checkout_backup() {
    let b = bench();
    b.ready();
    let saved = || fs::read_to_string(b.map_file()).unwrap();
    let check = || {
        let backup: serde_json::Value =
            serde_json::from_slice(&fs::read(b.file().with_extension("backup.json")).unwrap())
                .unwrap();
        assert_eq!(backup["map"], saved());
    };
    write(&b.work, "d/new.ts", "export const value = 1;");
    let place = || {
        studio_server::map_edits::map_edit(
            b.project(),
            studio_server::map_scan::Edit::Home {
                files: vec!["d/new.ts".into()],
                part: None,
            },
        )
        .unwrap()
    };
    place();
    check();
    studio_server::map_edits::map_edits_undo(b.project()).unwrap();
    check();
    place();
    b.answer("writer-d", &wrote(&["d"]));
    b.answer("reviewer-d", &judged(&[("d", "supported")]));
    b.drafts.update_start(&b.project()).unwrap();
    b.until(|v| v.ready);
    b.drafts.update_keep(&b.project(), "d").unwrap();
    assert!(saved().contains("d does its job."));
    check();
    assert!(!b.root_map().exists());
}

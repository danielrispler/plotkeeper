//! The free check (spec danielrispler/plotkeeper#1092, "The free check and the chip"; ticket #1102), through the page's commands and the
//! turn-end hook on a temporary repository: a turn end, or a focus after a local commit, lists the checkout's files, the Map view's payload
//! gives the files no part of the shown map owns, by folder and placed by the scan's rule, and Place's edit takes them onto the map.

mod isolated_home;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
use studio_server::{
    App, Sink,
    api::{self, Failure},
};
use studio_test_support::git;
use studio_understanding::{CardStore, Effects, FakeWriter, RiskNotes};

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

/// The page's events, each project a `map-landed` names sent on.
struct Landed(Mutex<mpsc::Sender<Value>>);

impl Sink for Landed {
    fn emit(&self, name: &str, payload: Value) {
        if name == "map-landed" {
            self.0.lock().unwrap().send(payload).ok();
        }
    }
    fn focused(&self) -> bool {
        false
    }
    fn replayed(&self) {}
}

/// `a/` imports nothing; `README.md` is ignored.
const MAP: &str = r#"{
  "version": 2,
  "extractors": [
    "typescript-imports"
  ],
  "parts": [
    {
      "id": "a",
      "name": "A",
      "caption": "Does a",
      "purpose": "A does its job.",
      "holds": [],
      "tier": "core",
      "paths": [
        "a/"
      ]
    }
  ],
  "actors": [],
  "links": [],
  "ignored": [
    "README.md"
  ],
  "laws": [],
  "flows": []
}
"#;

struct Bench {
    /// After `app`, so the folders outlive it.
    app: Arc<App>,
    landed: mpsc::Receiver<Value>,
    _dir: tempfile::TempDir,
    _repo: tempfile::TempDir,
    main: PathBuf,
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// plotkeeper over a repository whose map is committed on its default branch, the local `main`, with `a/x.ts` and `README.md`.
fn bench() -> Bench {
    isolated_home::set();
    let (repo, main) = studio_test_support::repo();
    let main = PathBuf::from(main);
    write(&main, "a/x.ts", "export const x = 1;\n");
    write(&main, "README.md", "# App\n");
    write(&main, "system-map.json", MAP);
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-qm", "map"]);
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("events.jsonl");
    let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
    let app = App::open_with(
        &log,
        cards,
        notes,
        Arc::new(FakeWriter),
        Arc::new(NoEffects),
    )
    .unwrap();
    let (send, landed) = mpsc::channel();
    app.events.set(Arc::new(Landed(Mutex::new(send))));
    Bench {
        app: Arc::new(app),
        landed,
        _dir: dir,
        _repo: repo,
        main,
    }
}

impl Bench {
    fn project(&self) -> String {
        self.main.display().to_string()
    }

    /// The page's command `name` for this project with `args` beside it: its reply, or its reason.
    fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        let mut args = args;
        args["project"] = self.project().into();
        match api::call(&self.app, &NoPage, name, args) {
            Ok(reply) => Ok(reply),
            Err(Failure::Failed(why)) => Err(why),
            Err(other) => panic!("{name} failed with {other:?}"),
        }
    }

    /// The Map view's payload, read with no fetch, as a `map-landed` reads it.
    fn state(&self) -> Value {
        self.call("map_state", json!({ "fetch": false })).unwrap()
    }

    /// A session in the checkout ended its turn; waits for the `map-landed` its free check sends.
    fn turn_end(&self) {
        studio_server::part_catch_ups::turn_ended(&self.app, self.project());
        let landed = self.landed.recv_timeout(Duration::from_secs(30));
        assert!(landed.is_ok(), "the turn end's check sent no map-landed");
    }

    /// The Map view's open or focus: the free check runs when the checkout's `HEAD` moved since the last one; whether it ran.
    fn focus(&self) -> bool {
        match studio_server::map::check_on_focus(&self.app, &self.project()) {
            Some(check) => {
                check.join().unwrap();
                true
            }
            None => false,
        }
    }
}

/// A folder of new files as the payload places it: (folder, files, place, reason).
fn new_files(state: &Value) -> Vec<(String, Vec<String>, String, String)> {
    let text = |v: &Value| v.as_str().unwrap().to_string();
    state["new_files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let files = row["files"].as_array().unwrap().iter().map(text).collect();
            (
                text(&row["folder"]),
                files,
                text(&row["place"]),
                text(&row["reason"]),
            )
        })
        .collect()
}

fn row(
    folder: &str,
    files: &[&str],
    place: &str,
    reason: &str,
) -> (String, Vec<String>, String, String) {
    (
        folder.into(),
        files.iter().map(ToString::to_string).collect(),
        place.into(),
        reason.into(),
    )
}

#[test]
fn a_turn_end_with_a_new_untracked_folder_gives_its_files_placed_by_the_rule_and_place_takes_them_on_with_no_run()
 {
    let bench = bench();
    // The map is open; nothing was checked yet.
    assert_eq!(new_files(&bench.state()), vec![]);
    write(&bench.main, "plugins/p.ts", "export const p = 1;\n");
    write(&bench.main, "plugins/q.ts", "export const q = 1;\n");
    write(&bench.main, "docs/guide.md", "# Guide\n");
    // A gitignored file is never new.
    write(&bench.main, ".gitignore", "build/\n");
    write(&bench.main, "build/out.js", "x\n");
    bench.turn_end();
    let state = bench.state();
    assert_eq!(
        new_files(&state),
        vec![
            row("", &[".gitignore"], "off", "Config files at the root"),
            row("docs/", &["docs/guide.md"], "off", "No code"),
            row(
                "plugins/",
                &["plugins/p.ts", "plugins/q.ts"],
                "new",
                "Code no part holds, so its own part"
            ),
        ]
    );
    // The check starts no run.
    assert_eq!(state["runs"]["runs"], json!([]));

    // Place's edit for the new part goes through the map-edit command: a pending edit over the committed map, and its folder is new no more.
    bench
        .call(
            "map_edit",
            json!({ "edit": { "kind": "home", "files": ["plugins/p.ts", "plugins/q.ts"], "part": null } }),
        )
        .unwrap();
    let state = bench.state();
    assert_eq!(state["edits"]["count"], 1);
    assert_eq!(
        new_files(&state),
        vec![
            row("", &[".gitignore"], "off", "Config files at the root"),
            row("docs/", &["docs/guide.md"], "off", "No code"),
        ]
    );
    assert_eq!(
        bench.call("map_state", json!({ "fetch": false })).unwrap()["runs"]["runs"],
        json!([])
    );
}

#[test]
fn a_local_commit_is_checked_on_the_next_focus_and_an_unmoved_head_is_not_checked_again() {
    let bench = bench();
    bench.state();
    // The first focus checks: nothing is new.
    assert!(bench.focus());
    assert_eq!(new_files(&bench.state()), vec![]);
    assert!(!bench.focus(), "an unmoved HEAD was checked again");
    write(&bench.main, "server/main.ts", "export const s = 1;\n");
    git(&bench.main, &["add", "-A"]);
    git(&bench.main, &["commit", "-qm", "server"]);
    assert!(bench.focus(), "a local commit was not checked on focus");
    assert_eq!(
        new_files(&bench.state()),
        vec![row(
            "server/",
            &["server/main.ts"],
            "new",
            "Code no part holds, so its own part"
        )]
    );
}

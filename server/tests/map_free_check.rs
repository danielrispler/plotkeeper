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
    map_drift, map_review,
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

/// `a/` and `b/` import nothing; `README.md` is ignored.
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
    },
    {
      "id": "b",
      "name": "B",
      "caption": "Does b",
      "purpose": "B does its job.",
      "holds": [],
      "tier": "interface",
      "paths": [
        "b/"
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

/// plotkeeper over a repository whose map is committed on its default branch, the local `main`, with `a/x.ts`, `b/y.ts` and
/// `README.md`.
fn bench() -> Bench {
    isolated_home::set();
    let (repo, main) = studio_test_support::repo();
    let main = PathBuf::from(main);
    write(&main, "a/x.ts", "export const x = 1;\n");
    write(&main, "b/y.ts", "export const y = 1;\n");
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

    /// `file` written with `text` and committed on `main`, the default branch.
    fn commit(&self, file: &str, text: &str) {
        write(&self.main, file, text);
        git(&self.main, &["add", "-A"]);
        git(&self.main, &["commit", "-qm", file]);
    }

    /// The shown map's drifted parts, as the Map view's payload gives them.
    fn drifted(&self) -> Vec<String> {
        let state = self.state();
        // Nothing here runs a model.
        assert_eq!(state["runs"]["runs"], json!([]));
        serde_json::from_value(state["drifted"].clone()).unwrap()
    }

    /// The shared still-true check over the default branch's commit for the drifted parts of the shown map, with a reviewer that
    /// gives each item `verdict`, and each part's pass recorded: Update map's check (#1092) with no model.
    fn still_true(&self, verdict: &str) {
        let shown = self.state()["source"].as_str().unwrap().to_string();
        let tip = git(&self.main, &["rev-parse", "main"]);
        let project = self.project();
        let parts = map_drift::drifted(
            &self.main,
            &project,
            &shown,
            &mut map_drift::Cache::default(),
        );
        let asked = map_review::still_true_of(&self.main, &tip, &shown, &parts);
        let items: Vec<Value> = (asked.iter().flat_map(|(_, items)| items))
            .map(|item| json!({ "id": item.id, "verdict": verdict, "why": "It does.", "cites": ["a/x.ts:1"] }))
            .collect();
        assert!(!items.is_empty(), "the check asked about nothing");
        let passed = map_review::still_true_passes(&asked, &json!({ "items": items }).to_string());
        map_drift::record_passes(&project, &tip, &passed).unwrap();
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

#[test]
#[allow(clippy::too_many_lines, reason = "one table of drift cases")]
fn a_part_is_drifted_when_its_files_changed_after_its_text_was_written_or_checked_or_a_light_edit_made_it()
 {
    let change = |bench: &Bench, n: u8| bench.commit("a/x.ts", &format!("export const x = {n};\n"));
    let made = |bench: &Bench| {
        write(&bench.main, "plugins/p.ts", "export const p = 1;\n");
        let edited = bench.call(
            "map_edit",
            json!({ "edit": { "kind": "home", "files": ["plugins/p.ts"], "part": null } }),
        );
        assert_eq!(edited.unwrap()["created"], json!(["plugins"]));
    };
    let reshaped = |bench: &Bench| {
        write(&bench.main, "c/z.ts", "export const z = 1;\n");
        let edited = bench.call(
            "map_edit",
            json!({ "edit": { "kind": "home", "files": ["c/z.ts"], "part": "b" } }),
        );
        assert_eq!(edited.unwrap()["reshaped"], json!(["b"]));
    };
    let undo = |bench: &Bench| drop(bench.call("map_edits_undo", json!({})).unwrap());
    // The map taken off the default branch and kept in the checkout only, where its parts drift only by an edit.
    let checkout_only = |bench: &Bench| {
        git(&bench.main, &["rm", "-q", "--cached", "system-map.json"]);
        git(&bench.main, &["commit", "-qm", "map off the branch"]);
    };
    // A case: its name, what happens after the map's commit, and the drifted parts.
    type Case<'a> = (&'a str, &'a dyn Fn(&Bench), &'a [&'a str]);
    let cases: [Case; 17] = [
        ("an untouched map", &|_| {}, &[]),
        (
            "a file changed after the text's commit",
            &|b| change(b, 2),
            &["a"],
        ),
        // The later of the text's commit and a recorded pass is the baseline.
        (
            "a pass recorded after the change",
            &|b| {
                change(b, 2);
                b.still_true("supported");
            },
            &[],
        ),
        (
            "a flag after the change records no pass",
            &|b| {
                change(b, 2);
                b.still_true("contradicted");
            },
            &["a"],
        ),
        (
            "a change after a pass",
            &|b| {
                change(b, 2);
                b.still_true("supported");
                change(b, 3);
            },
            &["a"],
        ),
        (
            "the text rewritten after the change",
            &|b| {
                change(b, 2);
                b.commit(
                    "system-map.json",
                    &MAP.replace("A does its job.", "A does its job, and more."),
                );
            },
            &[],
        ),
        // Only the part's words are its text: its tier moving is no rewrite.
        (
            "another field changed after the change",
            &|b| {
                change(b, 2);
                b.commit(
                    "system-map.json",
                    &MAP.replacen("\"core\"", "\"interface\"", 1),
                );
            },
            &["a"],
        ),
        // The default branch is what the check reads, so a change not on it drifts nothing yet.
        (
            "a change not committed",
            &|b| write(&b.main, "a/x.ts", "export const x = 2;\n"),
            &[],
        ),
        ("a light edit made a part", &|b| made(b), &["plugins"]),
        ("a light edit reshaped a part", &|b| reshaped(b), &["b"]),
        // Undoing or discarding the edit takes back the mark it added, unless another edit or a change still drifts the part.
        (
            "a light edit undone",
            &|b| {
                reshaped(b);
                undo(b);
            },
            &[],
        ),
        (
            "a light edit discarded",
            &|b| {
                made(b);
                reshaped(b);
                b.call("map_edits_discard", json!({})).unwrap();
            },
            &[],
        ),
        (
            "the later of two edits of a part undone",
            &|b| {
                reshaped(b);
                write(&b.main, "d/w.ts", "export const w = 1;\n");
                let edited = b.call(
                    "map_edit",
                    json!({ "edit": { "kind": "home", "files": ["d/w.ts"], "part": "b" } }),
                );
                assert_eq!(edited.unwrap()["reshaped"], json!(["b"]));
                undo(b);
            },
            &["b"],
        ),
        (
            "a light edit undone on a part whose file changed",
            &|b| {
                b.commit("b/y.ts", "export const y = 2;\n");
                reshaped(b);
                undo(b);
            },
            &["b"],
        ),
        (
            "a checkout map's light edit",
            &|b| {
                checkout_only(b);
                reshaped(b);
            },
            &["b"],
        ),
        (
            "a checkout map's light edit undone",
            &|b| {
                checkout_only(b);
                reshaped(b);
                undo(b);
            },
            &[],
        ),
        // The check reads the shown map's text over the default branch's code, so it can pass an edited part.
        (
            "a light edit, then a pass",
            &|b| {
                reshaped(b);
                b.still_true("supported");
            },
            &[],
        ),
    ];
    for (case, then, drifted) in cases {
        let bench = bench();
        // The free check's answer: none before a check.
        assert_eq!(bench.drifted(), Vec::<String>::new(), "{case}");
        assert!(bench.focus(), "{case}");
        then(&bench);
        assert_eq!(bench.drifted(), drifted, "{case}");
    }
}

/// Seeds a pre-flags drift file with the last passing commit.
fn legacy_marks(bench: &Bench, tip: &str) -> PathBuf {
    let name: String = studio_workbench::main_checkout(&bench.main)
        .unwrap()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let file = studio_hook::data_dir(&std::env::home_dir().unwrap())
        .join("map-drift")
        .join(format!("{name}.json"));
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(
        &file,
        serde_json::to_vec(&json!({"parts":{"a":{"passed":tip}}})).unwrap(),
    )
    .unwrap();
    file
}

#[test]
fn an_item_flag_follows_the_text_shown_even_after_a_part_pass() {
    let bench = bench();
    bench.focus();
    let project = bench.project();
    let item = "part:a/purpose";
    // The review keys for “A does its job.” and “A does more.”.
    let original = "16f0a6d5785848d6";
    let edited = "fd45645c5aad9738";
    bench.commit("a/x.ts", "export const x = 2;");
    let tip = git(&bench.main, &["rev-parse", "main"]);
    let file = legacy_marks(&bench, &tip);
    for (step, open, changed) in [
        ("legacy marks", false, false),
        ("flag", true, false),
        ("again", true, false),
        ("part pass", true, false),
        ("caption edit", true, false),
        ("purpose edit", true, true),
        ("other text supported", true, true),
        ("present text supported", false, false),
        ("undo edit", true, false),
        ("keep supported rewrite", false, false),
        ("undo kept text", true, false),
        ("remove item", false, false),
    ] {
        match step {
            "legacy marks" => {}
            "part pass" => map_drift::record_passes(&project, &tip, &["a".into()]).unwrap(),
            "flag" | "again" => map_drift::keep_flag(
                &project,
                item,
                original,
                "The code changed.",
                Some("Code changed"),
                if step == "flag" { 10 } else { 20 },
            )
            .unwrap(),
            "caption edit" | "purpose edit" => {
                let (field, text) = if step == "caption edit" {
                    ("caption", "A changed")
                } else {
                    ("purpose", "A does more.")
                };
                bench
                    .call(
                        "map_edit",
                        json!({"edit":{"kind":"set-text","part":"a",field:text}}),
                    )
                    .unwrap();
            }
            "other text supported" => {
                map_drift::support_text(&project, item, "different", 30).unwrap();
            }
            "present text supported" => {
                map_drift::support_text(&project, item, edited, 40).unwrap();
            }
            "keep supported rewrite" => {
                let edit = serde_json::from_value(
                    json!({"kind":"set-text","part":"a","purpose":"A does something else. "}),
                )
                .unwrap();
                studio_server::map_edits::map_edit_passed(project.clone(), edit, &tip).unwrap();
            }
            "undo edit" | "undo kept text" => {
                bench.call("map_edits_undo", json!({})).unwrap();
            }
            "remove item" => {
                bench.call("map_edits_discard", json!({})).unwrap();
                let mut map: Value = serde_json::from_str(MAP).unwrap();
                map["parts"].as_array_mut().unwrap().remove(0);
                bench.commit("system-map.json", &map.to_string());
            }
            _ => unreachable!(),
        }
        if step == "again" {
            let stored: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            assert_eq!(stored["flags"].as_array().unwrap().len(), 1);
            assert_eq!(stored["flags"][0]["first_flagged_at"], 10);
        }
        let state = bench.state();
        assert_eq!(
            state["drifted"],
            if open { json!(["a"]) } else { json!([]) },
            "{step}"
        );
        if open {
            assert_eq!(
                state["drift_flags"],
                json!([{"part":"a","item":item,"name":"A purpose","summary":"Code changed","changed":changed}]),
                "{step}"
            );
        } else {
            assert!(state["drift_flags"].is_null(), "{step}");
        }
    }
}

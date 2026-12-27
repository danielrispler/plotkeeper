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
        map_drift::record_passes(&project, &tip, &shown, &passed).unwrap();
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

/// A drift case: its name, what happens after the map's commit, and the drifted parts.
type DriftCase<'a> = (&'a str, &'a dyn Fn(&Bench), &'a [&'a str]);

/// Runs each case on a repository of its own. The cases are split over tests, which run at once: each is many git processes, slow on Windows.
fn check_drift(cases: &[DriftCase]) {
    for (n, (case, then, drifted)) in cases.iter().enumerate() {
        let bench = bench();
        // The free check's answer: none before a check, the same on every new bench.
        if n == 0 {
            assert_eq!(bench.drifted(), Vec::<String>::new(), "{case}");
        }
        assert!(bench.focus(), "{case}");
        then(&bench);
        assert_eq!(bench.drifted(), *drifted, "{case}");
    }
}

fn change_a(bench: &Bench, n: u8) {
    bench.commit("a/x.ts", &format!("export const x = {n};\n"));
}

/// A light edit makes the part `plugins`.
fn made(bench: &Bench) {
    write(&bench.main, "plugins/p.ts", "export const p = 1;\n");
    let edited = bench.call(
        "map_edit",
        json!({ "edit": { "kind": "home", "files": ["plugins/p.ts"], "part": null } }),
    );
    assert_eq!(edited.unwrap()["created"], json!(["plugins"]));
}

/// A light edit gives part `b` a new folder.
fn reshaped(bench: &Bench) {
    write(&bench.main, "c/z.ts", "export const z = 1;\n");
    let edited = bench.call(
        "map_edit",
        json!({ "edit": { "kind": "home", "files": ["c/z.ts"], "part": "b" } }),
    );
    assert_eq!(edited.unwrap()["reshaped"], json!(["b"]));
}

fn undo(bench: &Bench) {
    bench.call("map_edits_undo", json!({})).unwrap();
}

/// The map taken off the default branch and kept in the checkout only, where its parts drift only by an edit.
fn checkout_only(bench: &Bench) {
    git(&bench.main, &["rm", "-q", "--cached", "system-map.json"]);
    git(&bench.main, &["commit", "-qm", "map off the branch"]);
}

#[test]
fn a_part_is_drifted_when_a_map_commit_moves_its_files_after_its_text_was_written_or_checked() {
    let moved = MAP.replace(r#""b/""#, r#""b/", "a/x.ts""#);
    check_drift(&[
        (
            "a more specific path moves a file to another part",
            &|b| {
                b.commit("system-map.json", &moved);
            },
            &["a", "b"],
        ),
        (
            "a reworded path owns the same tip files",
            &|b| {
                b.commit("system-map.json", &MAP.replace(r#""a/""#, r#""a/x.ts""#));
            },
            &[],
        ),
        (
            "an older pass uses the map at its commit",
            &|b| {
                // The move is taken back after the pass: only against the map at the pass did a gain a file.
                b.commit("system-map.json", &moved);
                legacy_marks(b, &git(&b.main, &["rev-parse", "HEAD"]));
                b.commit("system-map.json", MAP);
            },
            &["a"],
        ),
        (
            "a text rewrite supersedes a pass from before the move",
            &|b| {
                map_drift::record_passes(
                    &b.project(),
                    &git(&b.main, &["rev-parse", "HEAD"]),
                    MAP,
                    &["a".into()],
                )
                .unwrap();
                b.commit("system-map.json", &moved);
                b.commit(
                    "system-map.json",
                    &moved.replace("A does its job.", "New A."),
                );
            },
            &["b"],
        ),
        (
            "Update map checks both parts of a path-only move",
            &|b| {
                b.commit("system-map.json", &moved);
                let scope = b.call("map_update_scope", json!({})).unwrap();
                assert_eq!(
                    scope["parts"],
                    json!([{"id":"a","new":false,"files":0},{"id":"b","new":false,"files":2}])
                );
                b.still_true("supported");
            },
            &[],
        ),
        (
            "a pass on pending paths stays clear when they land",
            &|b| {
                b.commit("c/z.ts", "export const z = 1;\n");
                reshaped(b);
                let shown = b.state()["source"].as_str().unwrap().to_string();
                b.still_true("supported");
                assert_eq!(b.drifted(), Vec::<String>::new(), "pending paths passed");
                b.commit("system-map.json", &shown);
            },
            &[],
        ),
        (
            "a new part starts at the commit that introduced its text",
            &|b| {
                b.commit(
                    "system-map.json",
                    &moved.replace(r#""id": "b""#, r#""id": "new""#),
                );
            },
            &["a"],
        ),
    ]);
}

#[test]
fn a_part_is_drifted_when_its_files_changed_after_its_text_was_written_or_checked() {
    check_drift(&[
        ("an untouched map", &|_| {}, &[]),
        (
            "a file changed after the text's commit",
            &|b| change_a(b, 2),
            &["a"],
        ),
        // The later of the text's commit and a recorded pass is the baseline.
        (
            "a pass recorded after the change",
            &|b| {
                change_a(b, 2);
                b.still_true("supported");
            },
            &[],
        ),
        (
            "a flag after the change records no pass",
            &|b| {
                change_a(b, 2);
                b.still_true("contradicted");
            },
            &["a"],
        ),
        (
            "a change after a pass",
            &|b| {
                change_a(b, 2);
                b.still_true("supported");
                change_a(b, 3);
            },
            &["a"],
        ),
        (
            "the text rewritten after the change",
            &|b| {
                change_a(b, 2);
                b.commit(
                    "system-map.json",
                    &MAP.replace("A does its job.", "A does its job, and more."),
                );
            },
            &[],
        ),
        // Its text came back with the map, which the commit before it lacked.
        (
            "the map removed and added again after the change",
            &|b| {
                change_a(b, 2);
                checkout_only(b);
                b.commit("system-map.json", MAP);
            },
            &[],
        ),
        // Told apart from no map: such a version says nothing of the text, so the walk goes on to the one before it.
        (
            "a map git cannot read, between two with the same text",
            &|b| {
                change_a(b, 2);
                b.commit("system-map.json", &MAP.replace("A does its job.", "Lost."));
                let lost = git(&b.main, &["rev-parse", "HEAD:system-map.json"]);
                b.commit("system-map.json", MAP);
                let object = b.main.join(".git/objects").join(&lost[..2]);
                fs::remove_file(object.join(&lost[2..])).unwrap();
            },
            &["a"],
        ),
        // Only the part's words are its text: its tier moving is no rewrite.
        (
            "another field changed after the change",
            &|b| {
                change_a(b, 2);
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
    ]);
}

#[test]
fn a_part_is_drifted_when_a_light_edit_made_or_reshaped_it() {
    check_drift(&[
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
    ]);
}

/// `file` written with `text` and committed on `main`, `seconds` from now by the commit's date.
fn commit_in(bench: &Bench, seconds: u64, file: &str, text: &str) {
    write(&bench.main, file, text);
    git(&bench.main, &["add", "-A"]);
    let at = studio_workbench::clock::now_ms() / 1000 + seconds;
    let commit = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Studio",
            "-c",
            "user.email=studio@example.com",
        ])
        .args(["-c", "maintenance.auto=false", "commit", "-qm", file])
        .current_dir(&bench.main)
        .env("GIT_COMMITTER_DATE", format!("@{at} +0000"))
        .status();
    assert!(commit.unwrap().success());
}

/// The Personal map's file in the repository's Git folder.
fn personal_file(bench: &Bench) -> PathBuf {
    bench.main.join(".git/plotkeeper/system-map.json")
}

/// The Personal map's file dated `seconds` from now, or before now when negative.
fn date_personal(bench: &Bench, seconds: i64) {
    let now = std::time::SystemTime::now();
    let by = Duration::from_secs(seconds.unsigned_abs());
    let at = if seconds < 0 { now - by } else { now + by };
    let file = fs::File::options().write(true).open(personal_file(bench));
    file.unwrap().set_modified(at).unwrap();
}

/// The team's map taken off the default branch and kept as a Personal one, as a move from the root leaves it: no record says what
/// its text was checked against.
fn personal_only(bench: &Bench) {
    checkout_only(bench);
    fs::create_dir(bench.main.join(".git/plotkeeper")).unwrap();
    fs::rename(bench.main.join("system-map.json"), personal_file(bench)).unwrap();
}

/// A Personal map with no record, dated between a change of `b` and one of `a`.
fn dated_between(bench: &Bench) {
    personal_only(bench);
    commit_in(bench, 50, "b/y.ts", "export const y = 2;\n");
    commit_in(bench, 150, "a/x.ts", "export const x = 2;\n");
    date_personal(bench, 100);
}

#[test]
fn a_personal_map_with_no_record_drifts_from_its_files_date_at_its_first_read() {
    check_drift(&[
        (
            "a change before the date and one after",
            &dated_between,
            &["a"],
        ),
        (
            "an edit later, which dates the file anew",
            &|b| {
                dated_between(b);
                b.state();
                let named = json!({"kind": "set-text", "part": "a", "name": "Again"});
                b.call("map_edit", json!({ "edit": named })).unwrap();
                date_personal(b, 200);
            },
            &["a"],
        ),
        (
            "a part an edit added",
            &|b| {
                dated_between(b);
                b.state();
                made(b);
            },
            &["a", "plugins"],
        ),
        (
            "a pass from before the map moved, and an edit's mark",
            &|b| {
                dated_between(b);
                let old = legacy_marks(b, &git(&b.main, &["rev-parse", "HEAD"]));
                let text = fs::read(&old).unwrap();
                let mut marks: Value = serde_json::from_slice(&text).unwrap();
                marks["parts"]["b"] = json!({"edited": true});
                fs::write(&old, marks.to_string()).unwrap();
                b.state();
                // An older build still finds its own record as it left it.
                assert_eq!(fs::read_to_string(&old).unwrap(), marks.to_string());
            },
            &["b"],
        ),
        (
            "no commit before the date",
            &|b| {
                dated_between(b);
                date_personal(b, -1_000_000);
            },
            &[],
        ),
        (
            "no default branch",
            &|b| {
                dated_between(b);
                git(&b.main, &["branch", "-m", "work"]);
            },
            &[],
        ),
    ]);
}

#[test]
fn a_personal_maps_parts_drift_from_its_files_date_again_once_its_project_is_renamed() {
    let bench = bench();
    dated_between(&bench);
    assert!(bench.focus());
    assert_eq!(bench.drifted(), ["a"]);
    let (old, new) = (bench.main.clone(), bench._dir.path().join("renamed"));
    fs::rename(&old, &new).unwrap();
    let bench = Bench { main: new, ..bench };
    assert!(bench.focus());
    assert_eq!(bench.drifted(), ["a"]);
    // Back, for the temporary folder to delete.
    fs::rename(&bench.main, &old).unwrap();
}

#[test]
fn a_personal_map_and_the_teams_with_the_same_part_ids_drift_each_by_its_own_record() {
    let bench = bench();
    // The team's text is from before both changes, the user's from between them.
    write(&bench.main, ".git/plotkeeper/system-map.json", MAP);
    commit_in(&bench, 50, "b/y.ts", "export const y = 2;\n");
    commit_in(&bench, 150, "a/x.ts", "export const x = 2;\n");
    date_personal(&bench, 100);
    assert!(bench.focus());
    let drifted = |which: &str| {
        bench.call("map_show", json!({ "which": which })).unwrap();
        bench.drifted()
    };
    assert_eq!(drifted("mine"), ["a"]);
    assert_eq!(drifted("team"), ["a", "b"]);
    bench.still_true("supported");
    assert_eq!(drifted("team"), Vec::<String>::new());
    assert_eq!(drifted("mine"), ["a"]);
    // A flag, an edit's mark and a pass on the user's map stay its own too.
    map_drift::keep_flag(&bench.project(), "part:b/purpose", "old", "Why", None, 1).unwrap();
    assert_eq!(drifted("mine"), ["a", "b"]);
    assert_eq!(drifted("team"), Vec::<String>::new());
    drifted("mine");
    reshaped(&bench);
    assert_eq!(drifted("team"), Vec::<String>::new());
    commit_in(&bench, 200, "a/x.ts", "export const x = 3;\n");
    drifted("mine");
    bench.still_true("supported");
    assert_eq!(drifted("team"), ["a"]);
    // The team's still chosen, but gone: the user's map shows, by its own record, where b's flag is open yet.
    git(&bench.main, &["rm", "-q", "system-map.json"]);
    git(&bench.main, &["commit", "-qm", "no map"]);
    assert_eq!(bench.drifted(), ["b"]);
}

#[test]
fn a_maps_parts_keep_their_baselines_through_a_share_and_back() {
    let bench = bench();
    dated_between(&bench);
    assert!(bench.focus());
    let flags = |bench: &Bench| bench.state()["drift_flags"].clone();
    map_drift::keep_flag(&bench.project(), "part:b/purpose", "old", "Why", None, 1).unwrap();
    let flagged = flags(&bench);
    assert_eq!(flagged.as_array().map(Vec::len), Some(1));
    assert_eq!(bench.drifted(), ["a", "b"]);
    bench
        .call("map_share", json!({ "agent": false, "ci": false }))
        .unwrap();
    assert_eq!(bench.state()["personal"], false);
    assert_eq!(
        (bench.drifted(), flags(&bench)),
        (vec!["a".into(), "b".into()], flagged.clone())
    );
    // A pass on the shared map goes back with it, and so does what drifts after.
    let tip = git(&bench.main, &["rev-parse", "main"]);
    map_drift::record_passes(&bench.project(), &tip, MAP, &["a".into()]).unwrap();
    assert_eq!(bench.drifted(), ["b"]);
    bench.call("map_unshare", json!({})).unwrap();
    assert_eq!(bench.state()["personal"], true);
    assert_eq!(
        (bench.drifted(), flags(&bench)),
        (vec!["b".into()], flagged)
    );
    commit_in(&bench, 200, "a/x.ts", "export const x = 3;\n");
    assert_eq!(bench.drifted(), ["a", "b"]);

    // A map the user takes over it has marks of its own, from when it was taken.
    write(
        &bench.main,
        "system-map.json",
        &MAP.replace("Does a", "Does it"),
    );
    let take = json!({ "answer": "take" });
    bench.call("map_root_answer", take.clone()).unwrap();
    assert_eq!((bench.drifted(), flags(&bench)), (vec![], Value::Null));
    commit_in(&bench, 250, "b/y.ts", "export const y = 3;\n");
    assert_eq!(bench.drifted(), ["b"]);
    // One that was on screen keeps the marks it had there.
    fs::remove_file(personal_file(&bench)).unwrap();
    write(&bench.main, "system-map.json", MAP);
    let tip = git(&bench.main, &["rev-parse", "main~1"]);
    let parts = ["a".into(), "b".into()];
    map_drift::record_passes(&bench.project(), &tip, MAP, &parts).unwrap();
    assert_eq!(bench.drifted(), ["b"]);
    bench.call("map_root_answer", take).unwrap();
    assert_eq!(bench.state()["personal"], true);
    assert_eq!(bench.drifted(), ["b"]);
}

fn marks_file(bench: &Bench) -> PathBuf {
    let name: String = studio_workbench::main_checkout(&bench.main)
        .unwrap()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    studio_hook::data_dir(&std::env::home_dir().unwrap())
        .join("map-drift")
        .join(format!("{name}.json"))
}

/// Seeds a pre-flags drift file with the last passing commit.
fn legacy_marks(bench: &Bench, tip: &str) -> PathBuf {
    let file = marks_file(bench);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(
        &file,
        serde_json::to_vec(&json!({"parts":{"a":{"passed":tip}}})).unwrap(),
    )
    .unwrap();
    file
}

#[test]
fn first_map_marks_survive_reload_without_drift_or_staleness() {
    let bench = bench();
    let file = marks_file(&bench);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(
        &file,
        include_str!("../../understanding/tests/fixtures/stored/map-drift-v2/map-drift.json"),
    )
    .unwrap();
    bench.state();
    assert!(bench.focus());
    let state = bench.state();
    assert_eq!(
        state["not_verified"],
        json!({"a":"Shortened to fit","b":"No evidence for B."})
    );
    assert_eq!(state["drifted"], json!([]));
    assert_eq!(state["stale"], json!({}));
    // A real ownership change can drift a marked part. Undo removes only that drift.
    reshaped(&bench);
    assert_eq!(bench.drifted(), ["b"]);
    undo(&bench);
    assert!(bench.drifted().is_empty());
    assert_eq!(bench.state()["not_verified"], state["not_verified"]);
    bench.call("map_keep_text", json!({"part":"a"})).unwrap();
    assert_eq!(
        bench.state()["not_verified"],
        json!({"b":"No evidence for B."})
    );
    bench
        .call(
            "map_edit",
            json!({"edit":{"kind":"set-text","part":"b","caption":"A different caption"}}),
        )
        .unwrap();
    assert_eq!(bench.state()["not_verified"]["b"], "No evidence for B.");
    bench
        .call(
            "map_edit",
            json!({"edit":{"kind":"set-text","part":"b","purpose":"Reads files."}}),
        )
        .unwrap();
    assert!(bench.state()["not_verified"].is_null());
    assert!(bench.drifted().is_empty());
    undo(&bench);
    assert!(bench.state()["not_verified"].is_null());
}

#[test]
fn the_frozen_drift_file_reads_with_its_passes_its_flags_and_its_receipts() {
    let bench = bench();
    let project = bench.project();
    let fog = studio_hook::data_dir(&std::env::home_dir().unwrap()).join("map-state.json");
    let refresh = || studio_server::fog::refresh(&bench.main, &fog, &project, true).unwrap();
    refresh();
    bench.commit("c/z.ts", "export const z = 1;\n");
    let tip = git(&bench.main, &["rev-parse", "HEAD"]);
    // b's paths landed after its pass, which checked them: only the pass's own paths keep b clear.
    bench.commit("system-map.json", &MAP.replace(r#""b/""#, r#""b/", "c/""#));
    // The frozen file, its commits bound to this temporary repository's and to the reviewed head below.
    let frozen =
        include_str!("../../understanding/tests/fixtures/stored/map-drift-v1/map-drift.json");
    let mut saved: Value = serde_json::from_str(frozen).unwrap();
    for part in ["a", "b"] {
        saved["parts"][part]["passed"] = tip.clone().into();
    }
    saved["merged_reviews"]["7"] = "reviewed".into();
    let file = marks_file(&bench);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, saved.to_string()).unwrap();
    let state = bench.state();
    assert_eq!(state["drifted"], json!(["a"]));
    assert_eq!(
        state["drift_flags"],
        json!([{"part":"a","item":"part:a/purpose","name":"A purpose","summary":"A does less","changed":true}])
    );
    // PR 7's reviewed head was applied already, and the caption's support is newer than PR 8's flag on it.
    merged_review(
        &bench,
        7,
        "part:a/purpose",
        "16f0a6d5785848d6",
        "supported",
        1_797_500_000,
    );
    merged_review(
        &bench,
        8,
        "part:a/caption",
        &text_hash("Does a"),
        "overreach",
        1_797_300_000,
    );
    refresh();
    assert_eq!(bench.state()["drift_flags"], state["drift_flags"]);
    // Written back, the marks and the flag are as they were read.
    let kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(kept["parts"], saved["parts"]);
    assert_eq!(kept["flags"][0], saved["flags"][0]);
    assert_eq!(
        kept["merged_reviews"],
        json!({ "7": "reviewed", "8": "reviewed" })
    );
}

/// A stored verdict for a PR that reviewed `item`. The actual squash can land different text.
fn merged_review(
    bench: &Bench,
    pr: u64,
    item: &str,
    hash: &str,
    verdict: &str,
    at: u64,
) -> PathBuf {
    let project = bench.project();
    let key = project.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    let name = project.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    let data = studio_hook::data_dir(&std::env::home_dir().unwrap());
    let dir = data.join("map-reviews").join(format!("{name}-{key:016x}"));
    fs::create_dir_all(&dir).unwrap();
    let record = json!({"heads":{"reviewed":{"items":[{"id":item,"hash":hash}],"state":"done"}},
        "verdicts":[{"id":item,"hash":hash,"verdict":verdict,"why":"PR check","reviewed_at":at}]});
    let file = dir.join(format!("{pr}.json"));
    fs::write(&file, record.to_string()).unwrap();
    git(
        &bench.main,
        &["commit", "--allow-empty", "-qm", &format!("merge (#{pr})")],
    );
    file
}

fn walk_review_step(bench: &Bench, fog: &Path, step: &str, original: &str, edited: &str) {
    let merges: &[_] = match step {
        "legacy marks" => &[(1, original, "overreach", 1)],
        "corrupt review" => &[(11, original, "overreach", 2)],
        "local support before delayed PR flag" => {
            map_drift::support_text(&bench.project(), "part:a/purpose", original, 5).unwrap();
            &[(2, original, "overreach", 4)]
        }
        "older PR support" => &[(3, original, "supported", 8)],
        "merged support" => &[(7, original, "supported", 50)],
        "older flag after merged support" => &[(12, original, "overreach", 49)],
        "support for text that never landed" => &[(8, edited, "supported", 60)],
        "later flags in the same fetch" => &[
            (9, original, "supported", 70),
            (10, original, "overreach", 71),
        ],
        _ => panic!("unknown step {step}"),
    };
    for &(pr, hash, verdict, at) in merges {
        let file = merged_review(bench, pr, "part:a/purpose", hash, verdict, at);
        if step == "corrupt review" {
            fs::write(file, "{").unwrap();
        }
    }
    let result = studio_server::fog::refresh(&bench.main, fog, &bench.project(), true);
    let cursor = studio_server::map::read_user(fog, &bench.project())
        .fog
        .processed;
    assert_eq!(
        cursor,
        Some(git(&bench.main, &["rev-parse", "main"])),
        "{step}: {result:?}"
    );
    result.unwrap();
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
    let fog = file
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("map-state.json");
    studio_server::map::update_user(&fog, &project, |user| {
        user.fog.processed = Some(tip.clone());
    })
    .unwrap();
    for (step, open, changed) in [
        ("legacy marks", false, false),
        ("corrupt review", false, false),
        ("local support before delayed PR flag", false, false),
        ("flag", true, false),
        ("older PR support", true, false),
        ("again", true, false),
        ("part pass", true, false),
        ("caption edit", true, false),
        ("purpose edit", true, true),
        ("other text supported", true, true),
        ("present text supported", false, false),
        ("undo edit", true, false),
        ("merged support", false, false),
        ("older flag after merged support", false, false),
        ("support for text that never landed", false, false),
        ("later flags in the same fetch", true, false),
        ("keep supported rewrite", false, false),
        ("undo kept text", true, false),
        ("remove item", false, false),
    ] {
        match step {
            "part pass" => map_drift::record_passes(&project, &tip, MAP, &["a".into()]).unwrap(),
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
                studio_server::map_edits::map_edit_passed(project.clone(), edit, &tip, MAP)
                    .unwrap();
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
            _ => walk_review_step(&bench, &fog, step, original, edited),
        }
        if step == "again" {
            let stored: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            assert_eq!(stored["flags"].as_array().unwrap().len(), 1);
            assert_eq!(stored["flags"][0]["first_flagged_at"], 10);
        }
        assert_flag_state(&bench.state(), step, open, changed);
    }
}

fn assert_flag_state(state: &Value, step: &str, open: bool, changed: bool) {
    assert_eq!(
        state["drifted"],
        if open { json!(["a"]) } else { json!([]) },
        "{step}"
    );
    if open {
        assert_eq!(
            state["drift_flags"],
            json!([{"part":"a","item":"part:a/purpose","name":"A purpose","summary":if matches!(step, "later flags in the same fetch" | "undo kept text") {"PR check"} else {"Code changed"},"changed":changed}]),
            "{step}"
        );
    } else {
        assert!(state["drift_flags"].is_null(), "{step}");
    }
}

#[test]
fn a_merged_review_compares_the_text_checked_with_the_text_that_landed() {
    let original = "16f0a6d5785848d6";
    let edited = "fd45645c5aad9738";
    let mut results = Vec::new();
    // The review answered at 3; `accepted` is when Daniel accepted the part's row, at this head or an earlier one.
    for (review, local_verdict, local_at, lands_edit, accepted) in [
        ("supported", "overreach", 5, true, None),
        ("overreach", "supported", 5, true, None),
        ("overreach", "supported", 2, false, None),
        ("overreach", "overreach", 2, false, None),
        ("overreach", "supported", 2, true, Some(2)),
        ("overreach", "supported", 2, true, Some(3)),
    ] {
        let bench = bench();
        let project = bench.project();
        let fog = studio_hook::data_dir(&std::env::home_dir().unwrap()).join("map-state.json");
        let refresh = || studio_server::fog::refresh(&bench.main, &fog, &project, true).unwrap();
        refresh();
        let item = "part:a/purpose";
        map_drift::keep_flag(&project, item, original, "Original warning", None, 1).unwrap();
        if local_verdict == "supported" {
            map_drift::support_text(&project, item, original, local_at).unwrap();
        } else {
            map_drift::keep_flag(
                &project,
                item,
                original,
                "New local warning",
                None,
                local_at,
            )
            .unwrap();
        }
        if lands_edit {
            write(
                &bench.main,
                "system-map.json",
                &MAP.replace("A does its job.", "A does more."),
            );
            git(&bench.main, &["add", "system-map.json"]);
        }
        if let Some(at) = accepted {
            use studio_server::ratify::{Decided, Item, decide};
            let row = Item::new(7, "part", "a");
            let file = fog.with_file_name("ratify.json");
            decide(&file, &project, &row, Decided::Accepted, "", at).unwrap();
        }
        merged_review(&bench, 7, item, edited, review, 3);
        refresh();
        results.push(bench.state()["drift_flags"].clone());
    }
    let flag = |summary: &str, changed: bool| json!([{"part":"a","item":"part:a/purpose","name":"A purpose","summary":summary,"changed":changed}]);
    assert_eq!(
        results,
        [
            Value::Null,
            flag("PR check", false),
            Value::Null,
            // A flag on wording the PR gave up leaves the one on the text that landed.
            flag("New local warning", false),
            // The wording the review flagged was written after the Accept.
            flag("PR check", false),
            flag("Original warning", true),
        ]
    );
}

/// The hash a flag keeps of `text`.
fn text_hash(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

#[test]
#[allow(clippy::too_many_lines, reason = "one table of steps")]
fn a_held_items_flag_follows_its_text_when_items_move() {
    let bench = bench();
    let project = bench.project();
    let fog = studio_hook::data_dir(&std::env::home_dir().unwrap()).join("map-state.json");
    let refresh = || studio_server::fog::refresh(&bench.main, &fog, &project, true).unwrap();
    refresh();
    let holds = |texts: &[&str]| {
        let mut map: Value = serde_json::from_str(MAP).unwrap();
        map["parts"][0]["holds"] = (texts.iter())
            .map(|text| json!({ "name": text, "text": text, "paths": ["a/x.ts"] }))
            .collect();
        map.to_string()
    };
    // A check's or a merged PR's verdict: who gives it, the item, its text and the verdict.
    type Verdict<'a> = Option<(&'a str, &'a str, &'a str, &'a str)>;
    // A step: its name, the part's held items, the verdict given then, and the open flags, each with whether its text changed.
    type Step<'a> = (&'a str, &'a [&'a str], Verdict<'a>, &'a [(&'a str, bool)]);
    let steps: [Step; 12] = [
        (
            "flagged",
            &["X"],
            Some(("check", "held:a/1", "X", "overreach")),
            &[("held:a/1", false)],
        ),
        (
            "an item inserted above",
            &["Z", "X"],
            None,
            &[("held:a/2", false)],
        ),
        (
            "its neighbour supported",
            &["Z", "X"],
            Some(("check", "held:a/1", "Z", "supported")),
            &[("held:a/2", false)],
        ),
        (
            "its neighbour flagged",
            &["Z", "X"],
            Some(("check", "held:a/1", "Z", "overreach")),
            &[("held:a/1", false), ("held:a/2", false)],
        ),
        (
            "its neighbour removed",
            &["X"],
            None,
            &[("held:a/1", false)],
        ),
        (
            "supported at its new id",
            &["Z", "X"],
            Some(("check", "held:a/2", "X", "supported")),
            &[("held:a/1", false)],
        ),
        (
            "its neighbour supported too",
            &["Z", "X"],
            Some(("check", "held:a/1", "Z", "supported")),
            &[],
        ),
        ("both moved", &["W", "X", "Z"], None, &[]),
        (
            "a merged PR flags it at its head's id",
            &["W", "X", "Z"],
            Some(("PR", "held:a/3", "X", "overreach")),
            &[("held:a/2", false)],
        ),
        (
            "edited",
            &["W", "X, again", "Z"],
            None,
            &[("held:a/2", true)],
        ),
        (
            "the edit supported",
            &["W", "X, again", "Z"],
            Some(("check", "held:a/2", "X, again", "supported")),
            &[],
        ),
        (
            "an item inserted above the edit",
            &["V", "W", "X, again", "Z"],
            None,
            &[],
        ),
    ];
    for (n, (step, texts, verdict, open)) in (1..).zip(steps) {
        write(&bench.main, "system-map.json", &holds(texts));
        git(&bench.main, &["commit", "--allow-empty", "-qam", step]);
        if let Some((by, item, text, verdict)) = verdict {
            let hash = text_hash(text);
            match (by, verdict) {
                ("PR", _) => {
                    merged_review(&bench, n, item, &hash, verdict, n);
                    refresh();
                }
                (_, "supported") => map_drift::support_text(&project, item, &hash, n).unwrap(),
                _ => map_drift::keep_flag(&project, item, &hash, "Why", None, n).unwrap(),
            }
        }
        let flags = map_drift::open_flags(&project, &holds(texts));
        let flags: Vec<(&str, bool)> = (flags.iter())
            .map(|flag| (flag.item.as_str(), flag.changed))
            .collect();
        assert_eq!(flags, open, "{step}");
    }
}

#[test]
fn a_merged_prs_flag_is_kept_when_it_is_on_a_parts_text() {
    let mut map: Value = serde_json::from_str(MAP).unwrap();
    map["zones"] = json!([{ "id": "z", "name": "Z", "caption": "Zone", "purpose": "Holds a." }]);
    map["flows"] = json!([{ "id": "start", "name": "Start", "hops": [] }]);
    map["laws"] = json!([
        { "id": "on-a", "on": "a", "backing": "trust", "text": "A is first." },
        { "id": "on-start", "on": "start", "backing": "trust", "text": "It boots." },
    ]);
    // A flagged item, its text, and the name of the flag that drifts part a.
    for (item, text, name) in [
        ("part:a/name", "A", Some("A name")),
        ("law:on-a/text", "A is first.", Some("on-a")),
        ("zone:z/purpose", "Holds a.", None),
        ("law:on-start/text", "It boots.", None),
    ] {
        let bench = bench();
        bench.commit("system-map.json", &map.to_string());
        let fog = studio_hook::data_dir(&std::env::home_dir().unwrap()).join("map-state.json");
        let refresh =
            || studio_server::fog::refresh(&bench.main, &fog, &bench.project(), true).unwrap();
        refresh();
        merged_review(&bench, 7, item, &text_hash(text), "overreach", 3);
        if item == "part:a/name" {
            git(
                &bench.main,
                &[
                    "commit",
                    "--amend",
                    "--allow-empty",
                    "-qm",
                    "Merge pull request #7 from a/topic",
                ],
            );
        }
        refresh();
        let state = bench.state();
        assert_eq!(state["drift_flags"][0]["name"].as_str(), name, "{item}");
        assert_eq!(
            state["drifted"],
            if name.is_some() {
                json!(["a"])
            } else {
                json!([])
            },
            "{item}"
        );
        let stored: Value = serde_json::from_slice(&fs::read(marks_file(&bench)).unwrap()).unwrap();
        assert_eq!(stored["merged_reviews"]["7"], "reviewed");
        assert_eq!(
            stored["flags"].is_array(),
            name.is_some(),
            "{item}: {stored}"
        );
    }
}

#[test]
fn only_parts_whose_code_is_all_skipped_tests_explain_missing_imports() {
    let bench = bench();
    let mut map: Value = serde_json::from_str(MAP).unwrap();
    map["extractors"] = json!([
        "python-imports",
        "rust-modules",
        "typescript-imports",
        "c-includes"
    ]);
    map["parts"][0]["paths"] = json!(["python/"]);
    map["parts"][1]["paths"] = json!(["rust/"]);
    write(&bench.main, "python/tests/example.py", "import app\n");
    write(&bench.main, "python/README.md", "# Tests\n");
    write(&bench.main, "rust/tests/example.rs", "fn example() {}\n");
    bench.commit("system-map.json", &map.to_string());
    assert!(bench.focus());
    assert_eq!(bench.state()["skipped_test_parts"], json!(["a"]));

    // A test folder specific to the C extractor.
    bench.commit("python/unittest/example.cpp", "void example() {}\n");
    assert!(bench.focus());
    assert_eq!(bench.state()["skipped_test_parts"], json!(["a"]));

    // The TypeScript extractor reads this file even though the scan calls it a test.
    bench.commit("python/helper_test.ts", "export const x = 1;\n");
    assert!(bench.focus());
    assert_eq!(bench.state()["skipped_test_parts"], json!([]));

    // Elixir: `*_test.exs` files and a skipped `test` folder are tests; a part of migrations, `.exs` too, is not.
    map["extractors"] = json!(["elixir-references"]);
    map["parts"][0]["paths"] = json!(["elixir/"]);
    map["parts"][1]["paths"] = json!(["migrations/"]);
    write(&bench.main, "elixir/app_test.exs", "App\n");
    write(&bench.main, "elixir/test/support/case.ex", "App\n");
    write(&bench.main, "migrations/1_create.exs", "App\n");
    bench.commit("system-map.json", &map.to_string());
    assert!(bench.focus());
    assert_eq!(bench.state()["skipped_test_parts"], json!(["a"]));

    // Kotlin: a source set named for tests is one, though no folder is named `test`; a flavour's is not.
    map["extractors"] = json!(["kotlin-imports"]);
    map["parts"][0]["paths"] = json!(["ui/src/androidTest/"]);
    map["parts"][1]["paths"] = json!(["ui/src/free/"]);
    let code = "package app\nclass A\n";
    write(&bench.main, "ui/src/androidTest/kotlin/app/A.kt", code);
    write(&bench.main, "ui/src/free/kotlin/app/A.kt", code);
    bench.commit("system-map.json", &map.to_string());
    assert!(bench.focus());
    assert_eq!(bench.state()["skipped_test_parts"], json!(["a"]));
}

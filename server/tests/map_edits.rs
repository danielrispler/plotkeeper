//! Map edits on the shown map (spec danielrispler/plotkeeper#1092, "Pending edits" and "Light edits"; ticket #1099; ADR 0005),
//! through the page's commands on a temporary repository: on a checkout map an edit rewrites the file, and on a default-branch map it
//! is kept as a pending edit drawn over that map.

mod isolated_home;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use studio_server::{
    App,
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

/// The map as Accept writes it: `a` imports `b`, `c` holds the subfolders `one/` and `two/`, and `README.md` is ignored.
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
      "tier": "core",
      "paths": [
        "b/"
      ]
    },
    {
      "id": "c",
      "name": "C",
      "caption": "Does c",
      "purpose": "C does its job.",
      "holds": [],
      "tier": "core",
      "paths": [
        "c/"
      ]
    }
  ],
  "actors": [],
  "links": [
    {
      "id": "a-b",
      "from": "a",
      "to": "b",
      "kind": "import"
    }
  ],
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
    _dir: tempfile::TempDir,
    _repo: tempfile::TempDir,
    main: PathBuf,
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The code of [`MAP`] committed in `main`, with `d/w.ts`, which imports `b`, left untracked.
fn code(main: &Path) {
    write(main, "a/x.ts", "import { y } from \"../b/y\";\n");
    write(main, "b/y.ts", "export const y = 1;\n");
    write(main, "c/one/p.ts", "export const p = 1;\n");
    write(main, "c/two/q.ts", "export const q = 1;\n");
    write(main, "README.md", "# App\n");
    git(main, &["add", "-A"]);
    git(main, &["commit", "-qm", "code"]);
    write(main, "d/w.ts", "import { y } from \"../b/y\";\n");
}

/// plotkeeper over the repository `main`, which `repo` keeps.
fn bench_on(repo: tempfile::TempDir, main: PathBuf) -> Bench {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    Bench {
        app: Arc::new(open_app(dir.path())),
        _dir: dir,
        _repo: repo,
        main,
    }
}

/// plotkeeper's state over the event log in `dir`, as a start makes it.
fn open_app(dir: &Path) -> App {
    let log = dir.join("events.jsonl");
    let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
    App::open_with(
        &log,
        cards,
        notes,
        Arc::new(FakeWriter),
        Arc::new(NoEffects),
    )
    .unwrap()
}

/// A repository whose map is in the checkout only, uncommitted.
fn checkout_bench() -> Bench {
    let (repo, main) = studio_test_support::repo();
    let main = PathBuf::from(main);
    code(&main);
    write(&main, "system-map.json", MAP);
    bench_on(repo, main)
}

#[test]
fn map_week_follows_the_supplied_map_head_and_github_origin() {
    let bench = checkout_bench();
    let week = |map: &str| {
        let result = api::call(
            &bench.app,
            &NoPage,
            "map_week",
            json!({"project": bench.project(), "map": map}),
        );
        assert!(result.is_ok(), "{result:?}");
        result.unwrap()
    };
    git(
        &bench.main,
        &["remote", "add", "origin", "https://example.org/me/app"],
    );
    let first = week(MAP);
    let commit = &first["parts"]["a"]["commits"][0];
    assert_eq!(commit["files"], json!(["a/x.ts"]));
    assert_eq!(commit["url"], Value::Null);
    git(
        &bench.main,
        &["remote", "set-url", "origin", "git@github.com:me/app.git"],
    );
    let moved = week(&MAP.replace("a/", "d/"));
    assert_eq!(moved["areas_changed"], 2);
    assert_eq!(
        moved["parts"]["b"]["commits"][0]["url"],
        format!(
            "https://github.com/me/app/commit/{}",
            commit["sha"].as_str().unwrap()
        )
    );
    git(&bench.main, &["add", "d/w.ts"]);
    git(&bench.main, &["commit", "-qm", "new head"]);
    assert_eq!(week(&MAP.replace("a/", "d/"))["areas_changed"], 3);
}

#[test]
fn scan_choices_survive_a_restart_and_can_be_replaced_without_changing_the_scan() {
    let (repo, main) = studio_test_support::repo();
    let main = PathBuf::from(main);
    code(&main);
    let mut bench = bench_on(repo, main);
    let scan = bench.call("map_scan", json!({})).unwrap();
    let empty = json!({"placed": {}, "own": []});
    assert_eq!(scan["choices"], empty);
    let choices = json!({
        "placed": {"": "a"},
        "own": [{"kind": "merge", "part": "a", "into": "b"}, {"kind": "split", "part": "c"}]
    });
    for saved in [choices, empty.clone()] {
        bench
            .call("map_scan_save", json!({"choices": saved}))
            .unwrap();
        bench.app = Arc::new(open_app(bench._dir.path()));
        let again = bench.call("map_scan", json!({})).unwrap();
        assert_eq!(again["choices"], saved);
        assert_eq!(again["map"], scan["map"]);
        assert!(!bench.main.join("system-map.json").exists());
    }
    // A file that does not read, broken or from a newer plotkeeper, leaves the scan with no choices and is kept as it is.
    let main = studio_workbench::main_checkout(&bench.main).unwrap();
    let file = (studio_server::map::pending_file(&main).unwrap())
        .with_extension("")
        .with_extension("scan.json");
    for kept in ["{broken", r#"{"placed": {}, "own": [{"kind": "someday"}]}"#] {
        fs::write(&file, kept).unwrap();
        let again = bench.call("map_scan", json!({})).unwrap();
        assert_eq!(again["choices"], empty);
        assert_eq!(fs::read_to_string(&file).unwrap(), kept);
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

    fn edit(&self, edit: Value) -> Result<Value, String> {
        self.call("map_edit", json!({ "edit": edit }))
    }

    fn undo(&self) -> Result<Value, String> {
        self.call("map_edits_undo", json!({}))
    }

    /// The checkout's `system-map.json`.
    fn checkout(&self) -> String {
        fs::read_to_string(self.main.join("system-map.json")).unwrap()
    }
}

/// A map's parts as (id, name, caption, paths).
type Parts = Vec<(String, String, String, Vec<String>)>;

fn parts_of(map: &str) -> Parts {
    let map: Value = serde_json::from_str(map).unwrap();
    let text = |v: &Value| v.as_str().unwrap().to_string();
    map["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| {
            let paths = part["paths"].as_array().unwrap().iter().map(text).collect();
            (
                text(&part["id"]),
                text(&part["name"]),
                text(&part["caption"]),
                paths,
            )
        })
        .collect()
}

/// A map's links as (from, to, kind).
fn links_of(map: &str) -> Vec<(String, String, String)> {
    let map: Value = serde_json::from_str(map).unwrap();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    map["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| (text(&link["from"]), text(&link["to"]), text(&link["kind"])))
        .collect()
}

/// How many lines differ between `before` and `after`, when both have as many lines; none when they do not.
fn lines_changed(before: &str, after: &str) -> Option<usize> {
    let (before, after): (Vec<&str>, Vec<&str>) =
        (before.lines().collect(), after.lines().collect());
    (before.len() == after.len()).then(|| before.iter().zip(&after).filter(|(b, a)| b != a).count())
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(ToString::to_string).collect()
}

fn part(
    id: &str,
    name: &str,
    caption: &str,
    paths: &[&str],
) -> (String, String, String, Vec<String>) {
    (id.into(), name.into(), caption.into(), strings(paths))
}

fn import(from: &str, to: &str) -> (String, String, String) {
    (from.into(), to.into(), "import".into())
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "a table test: one row an edit with all it changes"
)]
fn on_a_checkout_map_each_edit_rewrites_the_file_and_undo_restores_it_byte_for_byte() {
    let bench = checkout_bench();
    let saved = MAP
        .replacen(r#""tier": "core""#, r#""tier": "interface""#, 1)
        .replacen(r#""tier": "core""#, r#""tier": "black-box""#, 1);
    write(&bench.main, "system-map.json", &saved);
    let (a, b, c) = (
        part("a", "A", "Does a", &["a/"]),
        part("b", "B", "Does b", &["b/"]),
        part("c", "C", "Does c", &["c/"]),
    );
    /// A row: its name, the edit, the parts and links after it, the parts it made and reshaped, and how many lines of the file it
    /// changed when that is the point.
    type Row = (
        &'static str,
        Value,
        Parts,
        Vec<(String, String, String)>,
        Vec<String>,
        Vec<String>,
        Option<usize>,
    );
    let rows: Vec<Row> = vec![
        (
            "a rename changes one line",
            json!({ "kind": "rename", "part": "a", "name": "Front end" }),
            vec![
                part("a", "Front end", "Does a", &["a/"]),
                b.clone(),
                c.clone(),
            ],
            vec![import("a", "b")],
            vec![],
            vec![],
            Some(1),
        ),
        (
            "set text changes one part's text",
            json!({ "kind": "set-text", "part": "c", "caption": "Holds one and two" }),
            vec![
                a.clone(),
                b.clone(),
                part("c", "C", "Holds one and two", &["c/"]),
            ],
            vec![import("a", "b")],
            vec![],
            vec![],
            Some(1),
        ),
        (
            "a merge reshapes the part merged into and keeps the links it still proves",
            json!({ "kind": "merge", "part": "c", "into": "b" }),
            vec![a.clone(), part("b", "B", "Does b", &["b/", "c/"])],
            vec![import("a", "b")],
            vec![],
            strings(&["b"]),
            None,
        ),
        (
            "a merge of the part a link runs from drops the link, its import now inside one part",
            json!({ "kind": "merge", "part": "a", "into": "b" }),
            vec![part("b", "B", "Does b", &["b/", "a/"]), c.clone()],
            vec![],
            vec![],
            strings(&["b"]),
            None,
        ),
        (
            "a split makes a part of each subfolder",
            json!({ "kind": "split", "part": "c" }),
            vec![
                a.clone(),
                b.clone(),
                part("one", "One", "Not yet described", &["c/one/"]),
                part("two", "Two", "Not yet described", &["c/two/"]),
            ],
            vec![import("a", "b")],
            strings(&["one", "two"]),
            vec![],
            None,
        ),
        (
            "leave off drops the part and its links",
            json!({ "kind": "leave-off", "part": "a" }),
            vec![b.clone(), c.clone()],
            vec![],
            vec![],
            vec![],
            None,
        ),
        (
            "an untracked folder homed makes a new part, and its import a link",
            json!({ "kind": "home", "files": ["d/w.ts"], "part": null }),
            vec![
                a.clone(),
                b.clone(),
                c.clone(),
                part("d", "D", "Not yet described", &["d/"]),
            ],
            vec![import("a", "b"), import("d", "b")],
            strings(&["d"]),
            vec![],
            None,
        ),
    ];
    for (name, edit, parts, links, created, reshaped, changed) in rows {
        let edited = bench.edit(edit).unwrap();
        let file = bench.checkout();
        assert_eq!(edited["from"], "checkout", "{name}");
        assert_eq!(
            edited["map"],
            file.as_str(),
            "{name}: the reply's map is the file"
        );
        assert_eq!(edited["pending"], 0, "{name}");
        assert_eq!(parts_of(&file), parts, "{name}");
        let map: Value = serde_json::from_str(&file).unwrap();
        for part in map["parts"].as_array().unwrap() {
            let id = part["id"].as_str().unwrap();
            let tier = match id {
                "a" => "interface",
                "b" => "black-box",
                _ => "core",
            };
            assert_eq!(part["tier"], tier, "{name}: tier of {id}");
        }
        assert_eq!(links_of(&file), links, "{name}");
        assert_eq!(edited["created"], json!(created), "{name}");
        assert_eq!(edited["reshaped"], json!(reshaped), "{name}");
        if changed.is_some() {
            assert_eq!(lines_changed(&saved, &file), changed, "{name}");
        }
        let undone = bench.undo().unwrap();
        assert_eq!(
            bench.checkout(),
            saved,
            "{name}: undo restores the file byte for byte"
        );
        assert_eq!(undone["map"], saved, "{name}");
    }
    // A map only a newer plotkeeper reads whole keeps its links: with no edges computed here, none can be judged (#1520).
    for (name, newer) in [
        ("version 3", saved.replacen(": 2,", ": 3,", 1)),
        (
            "an unknown field",
            saved.replacen(": 2,", ": 2, \"future\": 1,", 1),
        ),
    ] {
        write(&bench.main, "system-map.json", &newer);
        bench
            .edit(json!({ "kind": "merge", "part": "c", "into": "b" }))
            .unwrap();
        let links = links_of(&bench.checkout());
        assert_eq!(links, [import("a", "b")], "{name}");
        bench.undo().unwrap();
        assert_eq!(bench.checkout(), newer, "{name}");
    }
    write(&bench.main, "system-map.json", &saved);
    // Nothing left to undo; an edit that does not apply writes nothing.
    assert!(bench.undo().is_err());
    let refused = bench.edit(json!({ "kind": "rename", "part": "nothing", "name": "X" }));
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(bench.checkout(), saved);
    // A file changed by hand since the edit is not undone over.
    bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    let by_hand = bench.checkout().replace("Does b", "Does b by hand");
    fs::write(bench.main.join("system-map.json"), &by_hand).unwrap();
    assert!(bench.undo().is_err());
    assert_eq!(bench.checkout(), by_hand);
}

/// A repository whose map is committed on its default branch, the local `main`.
fn default_bench() -> Bench {
    let (repo, main) = studio_test_support::repo();
    let main = PathBuf::from(main);
    code(&main);
    write(&main, "system-map.json", MAP);
    git(&main, &["add", "system-map.json"]);
    git(&main, &["commit", "-qm", "map"]);
    bench_on(repo, main)
}

impl Bench {
    /// The Map view's payload, read with no fetch.
    fn state(&self) -> Value {
        self.call("map_state", json!({ "fetch": false })).unwrap()
    }

    /// The parts of the map the Map view draws.
    fn shown_parts(&self) -> Parts {
        parts_of(self.state()["source"].as_str().unwrap())
    }
}

#[test]
fn on_a_default_branch_map_edits_are_drawn_over_it_and_survive_a_restart_and_undo_pops_them_and_discard_drops_them()
 {
    let bench = default_bench();
    let (a, b, c) = (
        part("a", "A", "Does a", &["a/"]),
        part("b", "B", "Does b", &["b/"]),
        part("c", "C", "Does c", &["c/"]),
    );
    let renamed = vec![
        part("a", "Front end", "Does a", &["a/"]),
        b.clone(),
        c.clone(),
    ];
    let edited = bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    assert_eq!(
        (&edited["from"], &edited["pending"]),
        (&json!("default-branch"), &json!(1))
    );
    // The checkout is not touched: the edit is drawn over the default branch's map.
    assert_eq!(bench.checkout(), MAP);
    let state = bench.state();
    assert_eq!(state["from"], "default-branch");
    assert_eq!(state["source"], edited["map"]);
    assert_eq!(state["edits"]["count"], 1);
    assert_eq!(state["edits"]["notes"], json!([]));
    assert_eq!(bench.shown_parts(), renamed);

    // Set text changes one part's text, over the rename, and a restart keeps both.
    let texted = bench
        .edit(json!({ "kind": "set-text", "part": "c", "purpose": "C holds one and two." }))
        .unwrap();
    assert_eq!(texted["pending"], 2);
    assert_eq!(
        lines_changed(
            edited["map"].as_str().unwrap(),
            texted["map"].as_str().unwrap()
        ),
        Some(1)
    );
    let restarted = tempfile::tempdir().unwrap();
    let again = Bench {
        app: Arc::new(open_app(restarted.path())),
        _dir: restarted,
        _repo: tempfile::tempdir().unwrap(),
        main: bench.main.clone(),
    };
    let state = again.state();
    assert_eq!(state["source"], texted["map"]);
    assert_eq!(state["edits"]["count"], 2);

    // Undo pops the last edit, then the one before; with none left the default branch's map shows as it is.
    let undone = bench.undo().unwrap();
    assert_eq!(undone["pending"], 1);
    assert_eq!(undone["map"], edited["map"]);
    assert_eq!(bench.state()["source"], edited["map"]);
    bench.undo().unwrap();
    let state = bench.state();
    assert_eq!(state["edits"], Value::Null);
    assert_eq!(state["source"], MAP.trim_end());
    assert!(bench.undo().is_err());

    // Discard drops every pending edit.
    bench
        .edit(json!({ "kind": "leave-off", "part": "a" }))
        .unwrap();
    assert_eq!(bench.shown_parts(), vec![b.clone(), c.clone()]);
    bench.call("map_edits_discard", json!({})).unwrap();
    let state = bench.state();
    assert_eq!(state["edits"], Value::Null);
    assert_eq!(bench.shown_parts(), vec![a, b, c]);
}

#[test]
fn a_pending_edit_that_cannot_be_saved_marks_no_part_drifted() {
    let bench = default_bench();
    let main = studio_workbench::main_checkout(&bench.main).unwrap();
    // A folder where the edits file goes: the edit cannot be saved.
    let kept = studio_server::map_edits::edits_file(&main).unwrap();
    fs::create_dir_all(&kept).unwrap();
    let placed = json!({ "kind": "home", "files": ["d/w.ts"], "part": "b" });
    assert!(bench.edit(placed.clone()).is_err());
    let drifted = || {
        let mut cache = studio_server::map_drift::Cache::default();
        (studio_server::map_drift::drifted(&bench.main, &main, MAP, &mut cache).into_iter())
            .map(|part| part.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(drifted(), Vec::<String>::new());
    // Saved, the same edit marks the part it reshaped.
    fs::remove_dir(&kept).unwrap();
    bench.edit(placed).unwrap();
    assert_eq!(drifted(), ["b"]);
}

#[test]
fn a_kept_text_recorded_as_a_pass_takes_the_pass_back_when_it_is_undone_or_discarded() {
    /// A case: its name, its bench, whether an earlier pass is recorded before the code moves (a checkout map's only baseline), and
    /// the command that takes the kept text back.
    type Case = (&'static str, fn() -> Bench, bool, &'static str);
    let cases: [Case; 4] = [
        (
            "pending paths checked before Keep",
            default_bench,
            false,
            "map_edits_undo",
        ),
        (
            "a pending text undone",
            default_bench,
            false,
            "map_edits_undo",
        ),
        (
            "a pending text discarded",
            default_bench,
            false,
            "map_edits_discard",
        ),
        (
            "a checkout text undone",
            checkout_bench,
            true,
            "map_edits_undo",
        ),
    ];
    for (name, bench, earlier, back) in cases {
        let bench = bench();
        let main = studio_workbench::main_checkout(&bench.main).unwrap();
        if earlier {
            let at = git(&bench.main, &["rev-parse", "HEAD"]);
            studio_server::map_drift::record_passes(&main, &at, MAP, &["b".into()]).unwrap();
        }
        write(&bench.main, "b/y.ts", "export const y = 2;\n");
        git(&bench.main, &["commit", "-qam", "b changes"]);
        if name == "pending paths checked before Keep" {
            git(&bench.main, &["add", "d/w.ts"]);
            git(&bench.main, &["commit", "-qm", "new file"]);
            bench
                .edit(json!({"kind":"home","part":"b","files":["d/w.ts"]}))
                .unwrap();
        }
        let drifted = || {
            let state = bench.state();
            let shown = state["source"].as_str().unwrap();
            studio_server::map_drift::drifted(&bench.main, &main, shown, &mut Default::default())
                .into_iter()
                .map(|part| part.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(drifted(), ["b"], "{name}");
        // Update map's Keep of a text its reviewer supported: the set text edit, and a pass at the tip.
        let tip = git(&bench.main, &["rev-parse", "HEAD"]);
        let kept = studio_server::map_scan::Edit::SetText {
            part: "b".into(),
            name: None,
            caption: None,
            purpose: Some("B does its job, again.".into()),
        };
        studio_server::map_edits::map_edit_passed(
            bench.project(),
            kept,
            &tip,
            bench.state()["source"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(drifted(), Vec::<String>::new(), "{name}");
        bench.call(back, json!({})).unwrap();
        assert_eq!(drifted(), ["b"], "{name}");
    }
}

#[test]
fn undo_of_a_plain_edit_equal_to_a_kept_text_leaves_the_kept_texts_pass() {
    let bench = default_bench();
    let main = studio_workbench::main_checkout(&bench.main).unwrap();
    write(&bench.main, "b/y.ts", "export const y = 2;\n");
    git(&bench.main, &["commit", "-qam", "b changes"]);
    let drifted = || {
        let mut cache = studio_server::map_drift::Cache::default();
        (studio_server::map_drift::drifted(&bench.main, &main, MAP, &mut cache).into_iter())
            .map(|part| part.id)
            .collect::<Vec<_>>()
    };
    let tip = git(&bench.main, &["rev-parse", "HEAD"]);
    let text = json!({ "kind": "set-text", "part": "b", "purpose": "B does its job, again." });
    let kept: studio_server::map_scan::Edit = serde_json::from_value(text.clone()).unwrap();
    studio_server::map_edits::map_edit_passed(
        bench.project(),
        kept,
        &tip,
        bench.state()["source"].as_str().unwrap(),
    )
    .unwrap();
    // The same text again, by hand, then its Undo: the Keep's edit stands, and so does its pass.
    bench.edit(text).unwrap();
    bench.undo().unwrap();
    assert_eq!(drifted(), Vec::<String>::new());
    // Undo of the Keep's own edit takes its pass back.
    bench.undo().unwrap();
    assert_eq!(drifted(), ["b"]);
}

#[test]
fn a_kept_text_the_default_branch_comes_to_hold_keeps_its_pass_through_a_later_discard() {
    let bench = checkout_bench();
    let main = studio_workbench::main_checkout(&bench.main).unwrap();
    let drifted = || {
        let shown = bench.state()["source"].as_str().unwrap().to_string();
        let mut cache = studio_server::map_drift::Cache::default();
        (studio_server::map_drift::drifted(&bench.main, &main, &shown, &mut cache).into_iter())
            .map(|part| part.id)
            .collect::<Vec<_>>()
    };
    // A checkout map's edit reshapes b, which marks it; the map is then committed on the default branch.
    bench
        .edit(json!({ "kind": "home", "files": ["d/w.ts"], "part": "b" }))
        .unwrap();
    git(&bench.main, &["add", "-A"]);
    git(&bench.main, &["commit", "-qm", "map"]);
    assert_eq!(drifted(), ["b"]);
    // Update map's Keep of b's text passes it.
    let tip = git(&bench.main, &["rev-parse", "HEAD"]);
    let kept = studio_server::map_scan::Edit::SetText {
        part: "b".into(),
        name: None,
        caption: None,
        purpose: Some("B does its job, again.".into()),
    };
    studio_server::map_edits::map_edit_passed(
        bench.project(),
        kept,
        &tip,
        bench.state()["source"].as_str().unwrap(),
    )
    .unwrap();
    assert_eq!(drifted(), Vec::<String>::new());
    // The default branch comes to hold the kept text; an edit made before the next read finds it there, and its Discard leaves the pass.
    let shown = bench.state()["source"].as_str().unwrap().to_string();
    write(&bench.main, "system-map.json", &shown);
    git(&bench.main, &["commit", "-qam", "b's text"]);
    bench
        .edit(json!({ "kind": "rename", "part": "c", "name": "Cee" }))
        .unwrap();
    bench.call("map_edits_discard", json!({})).unwrap();
    assert_eq!(drifted(), Vec::<String>::new());
}

#[test]
fn a_checkout_edit_is_still_undone_after_commit_map_left_a_setup_file_off_and_did_not_commit() {
    let bench = checkout_bench();
    bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    let line = studio_server::map_setup::AGENT_LINE;
    write(&bench.main, "AGENTS.md", &format!("{line}\n"));
    // Git refuses a commit with no name.
    git(&bench.main, &["config", "user.name", ""]);
    git(&bench.main, &["config", "user.useConfigOnly", "true"]);
    assert!(bench.call("map_git_commit", json!({})).is_err());
    assert!(bench.checkout().contains("\"AGENTS.md\""));
    bench.undo().unwrap();
    assert_eq!(bench.checkout(), MAP);
}

#[test]
fn write_to_checkout_writes_the_edited_map_as_a_one_line_diff_and_keeps_the_edits_drawn_until_the_default_branch_holds_them()
 {
    let bench = default_bench();
    // With nothing pending there is nothing to write.
    assert!(bench.call("map_edits_write", json!({})).is_err());
    let edited = bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    let written = bench.call("map_edits_write", json!({})).unwrap();
    assert_eq!(written["kind"], "written");
    // The same file, whichever spelling: on Windows the reply drops `canonicalize`'s `\\?\` prefix.
    assert_eq!(
        std::path::Path::new(written["path"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        bench.main.join("system-map.json").canonicalize().unwrap()
    );
    assert_eq!(bench.checkout(), edited["map"].as_str().unwrap());
    assert_eq!(
        git(&bench.main, &["diff", "--numstat"]),
        "1\t1\tsystem-map.json"
    );
    // The default branch's map wins the read order, so the edits stay drawn over it, written and not committed: the bar offers
    // Commit map for the written file.
    let bar = |written: bool, committed: bool| json!({ "count": 1, "notes": [], "pr": null, "written": written, "committed": committed, "kept": [] });
    let state = bench.state();
    assert_eq!(state["edits"], bar(true, false));
    assert_eq!(state["source"], edited["map"]);
    // Committed on a branch, they stay drawn until the default branch holds them.
    git(&bench.main, &["checkout", "-q", "-b", "feature"]);
    git(&bench.main, &["config", "user.name", "Daniel"]);
    git(&bench.main, &["config", "user.email", "daniel@example.com"]);
    bench.call("map_git_commit", json!({})).unwrap();
    let state = bench.state();
    assert_eq!(state["edits"], bar(true, true));
    assert_eq!(state["source"], edited["map"]);
    git(&bench.main, &["checkout", "-q", "main"]);
    git(&bench.main, &["merge", "-q", "feature"]);
    let state = bench.state();
    assert_eq!(state["edits"], Value::Null);
    assert_eq!(state["source"], edited["map"].as_str().unwrap().trim_end());

    // Merged beside another change of the map, the default branch's map holds the written edits and more: they go too.
    let bench = default_bench();
    bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    bench.call("map_edits_write", json!({})).unwrap();
    git(&bench.main, &["checkout", "-q", "-b", "feature"]);
    git(&bench.main, &["config", "user.name", "Daniel"]);
    git(&bench.main, &["config", "user.email", "daniel@example.com"]);
    bench.call("map_git_commit", json!({})).unwrap();
    git(&bench.main, &["checkout", "-q", "main"]);
    let theirs = bench.checkout().replace("Does c", "Does c well");
    write(&bench.main, "system-map.json", &theirs);
    git(&bench.main, &["commit", "-qam", "their caption"]);
    git(&bench.main, &["merge", "-q", "--no-edit", "feature"]);
    let state = bench.state();
    assert_eq!(state["edits"], Value::Null);
    assert_eq!(state["source"], bench.checkout().trim_end());
    let main = studio_workbench::main_checkout(&bench.main).unwrap();
    let kept = studio_server::map_edits::edits_file(&main).unwrap();
    assert!(!kept.exists(), "{}", kept.display());

    // Committed with a setup file, which Commit map leaves off the written map, they are still the written edits (#1671).
    let bench = default_bench();
    bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    bench.call("map_edits_write", json!({})).unwrap();
    let line = studio_server::map_setup::AGENT_LINE;
    write(&bench.main, "AGENTS.md", &format!("{line}\n"));
    git(&bench.main, &["checkout", "-q", "-b", "feature"]);
    git(&bench.main, &["config", "user.name", "Daniel"]);
    git(&bench.main, &["config", "user.email", "daniel@example.com"]);
    bench.call("map_git_commit", json!({})).unwrap();
    assert!(bench.checkout().contains("\"AGENTS.md\""));
    assert_eq!(bench.state()["edits"], bar(true, true));
    // Another edit writes the map the edits make over that one; the next commit leaves the file off again.
    bench
        .edit(json!({ "kind": "rename", "part": "c", "name": "Cee" }))
        .unwrap();
    bench.call("map_edits_write", json!({})).unwrap();
    bench.call("map_git_commit", json!({})).unwrap();
    assert!(bench.checkout().contains("\"AGENTS.md\""));
    git(&bench.main, &["checkout", "-q", "main"]);
    git(&bench.main, &["merge", "-q", "feature"]);
    assert_eq!(bench.state()["edits"], Value::Null);

    // Written and then thrown away, the edits are pending again, to write or propose anew.
    let bench = default_bench();
    bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    bench.call("map_edits_write", json!({})).unwrap();
    git(&bench.main, &["checkout", "--", "system-map.json"]);
    assert_eq!(bench.state()["edits"], bar(false, false));
}

/// Where plotkeeper keeps the project's map edits.
fn edits_file(bench: &Bench) -> PathBuf {
    let main = studio_workbench::main_checkout(&bench.main).unwrap();
    studio_server::map_edits::edits_file(&main).unwrap()
}

/// The files plotkeeper keeps for the project in `first-map`, by their names after the project's, with their bytes.
fn kept_files(bench: &Bench) -> BTreeMap<String, Vec<u8>> {
    let edits = edits_file(bench);
    let project = edits.file_name().unwrap().to_str().unwrap();
    let project = project.strip_suffix("edits.json").unwrap();
    fs::read_dir(edits.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter_map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            let name = name.strip_prefix(project)?.to_owned();
            Some((name, fs::read(path).unwrap()))
        })
        .collect()
}

/// The older maps the bar says are kept, each with its bytes, escaped.
fn older_maps(bench: &Bench) -> Vec<String> {
    let state = bench.state();
    let kept = state["edits"]["kept"].as_array().unwrap();
    kept.iter()
        .map(|path| fs::read(path.as_str().unwrap()).unwrap())
        .map(|bytes| bytes.escape_ascii().to_string())
        .collect()
}

#[test]
fn write_to_checkout_keeps_the_map_it_replaces_when_its_text_is_in_no_other_place() {
    let rename = |bench: &Bench, name: &str| {
        let edit = json!({ "kind": "rename", "part": "a", "name": name });
        let edited = bench.edit(edit).unwrap();
        edited["map"].as_str().unwrap().as_bytes().to_vec()
    };
    let other = MAP.replace("Does c", "Does c by hand").into_bytes();
    // (the case, whether Git tracks the file, what is there before the write, whether a copy is kept)
    let rows: [(&str, bool, Option<Vec<u8>>, bool); 12] = [
        ("untracked", false, Some(other.clone()), true),
        ("uncommitted changes", true, Some(other), true),
        (
            "not a readable map",
            true,
            Some(b"{ \xff\r\n".to_vec()),
            true,
        ),
        (
            "only its spacing differs from HEAD",
            true,
            Some(format!("{MAP}\n").into()),
            true,
        ),
        (
            "HEAD but for a byte that is no text",
            true,
            Some("\u{fffd}".into()),
            true,
        ),
        ("equal to HEAD", true, Some(MAP.into()), false),
        (
            "HEAD as Git for Windows checks it out",
            true,
            Some(MAP.replace('\n', "\r\n").into()),
            false,
        ),
        ("what plotkeeper last wrote", true, None, false),
        ("what an earlier version wrote", true, None, false),
        ("what Commit map made of it", true, None, false),
        ("equal to the new text", false, None, false),
        ("no file", false, None, false),
    ];
    for (case, tracked, there, keeps) in rows {
        let bench = default_bench();
        let path = bench.main.join("system-map.json");
        if !tracked {
            // The default branch holds the map; the branch checked out does not.
            git(&bench.main, &["checkout", "-qb", "feature"]);
            git(&bench.main, &["rm", "-q", "system-map.json"]);
            git(&bench.main, &["commit", "-qm", "no map here"]);
        }
        let mut new = rename(&bench, "Front end");
        match case {
            "what plotkeeper last wrote"
            | "what an earlier version wrote"
            | "what Commit map made of it" => {
                bench.call("map_edits_write", json!({})).unwrap();
                assert_eq!(fs::read(&path).unwrap(), new, "{case}");
                if case == "what Commit map made of it" {
                    // It leaves the setup file off the written map; Git then refuses a commit with no name.
                    let line = studio_server::map_setup::AGENT_LINE;
                    write(&bench.main, "AGENTS.md", &format!("{line}\n"));
                    git(&bench.main, &["config", "user.name", ""]);
                    git(&bench.main, &["config", "user.useConfigOnly", "true"]);
                    assert!(bench.call("map_git_commit", json!({})).is_err());
                    assert_ne!(fs::read(&path).unwrap(), new, "{case}");
                }
                if case == "what an earlier version wrote" {
                    // It kept only `written`.
                    let edits = edits_file(&bench);
                    let mut stored: Value =
                        serde_json::from_slice(&fs::read(&edits).unwrap()).unwrap();
                    let pending = stored["pending"].as_object_mut().unwrap();
                    pending.remove("last_written").unwrap();
                    fs::write(&edits, stored.to_string()).unwrap();
                }
                // The next edit leaves the file as plotkeeper wrote it.
                new = rename(&bench, "Front");
            }
            "equal to the new text" => fs::write(&path, &new).unwrap(),
            _ => {
                if case == "HEAD but for a byte that is no text" {
                    git(&bench.main, &["checkout", "-qb", "feature"]);
                    fs::write(&path, b"\xe9").unwrap();
                    git(&bench.main, &["commit", "-qam", "a byte"]);
                }
                if let Some(there) = &there {
                    fs::write(&path, there).unwrap();
                }
            }
        }
        bench.call("map_edits_write", json!({})).unwrap();
        assert_eq!(fs::read(&path).unwrap(), new, "{case}");
        let kept: Vec<String> = (there.iter().filter(|_| keeps))
            .map(|there| there.escape_ascii().to_string())
            .collect();
        assert_eq!(older_maps(&bench), kept, "{case}");
        let copies = kept_files(&bench);
        let copies = copies.keys().filter(|name| name.starts_with("replaced-"));
        assert_eq!(copies.count(), kept.len(), "{case}");
    }
}

#[test]
fn a_second_write_to_checkout_leaves_the_first_copy_and_the_personal_maps_copies_as_they_are() {
    let bench = default_bench();
    let path = bench.main.join("system-map.json");
    let edits = edits_file(&bench);
    let personal = ["backup.json", "set-aside.json"];
    let write = |name: &str, there: &str| {
        bench
            .edit(json!({ "kind": "rename", "part": "a", "name": name }))
            .unwrap();
        fs::write(&path, there).unwrap();
        bench.call("map_edits_write", json!({})).unwrap();
    };
    fs::create_dir_all(edits.parent().unwrap()).unwrap();
    for name in personal {
        fs::write(edits.with_extension("").with_extension(name), name).unwrap();
    }
    write("One", "first");
    write("Two", "second");
    assert_eq!(older_maps(&bench), ["first", "second"]);
    // A text kept already needs no other copy, and the bar names it once.
    write("Three", "first");
    assert_eq!(older_maps(&bench), ["first", "second"]);
    let files = kept_files(&bench);
    for name in personal {
        assert_eq!(files[name], name.as_bytes());
    }
    // A copy that holds other bytes by now is left too: the text goes in a file beside it.
    let state = bench.state();
    let first = state["edits"]["kept"][0].as_str().unwrap();
    fs::write(first, "changed").unwrap();
    write("Four", "first");
    assert_eq!(older_maps(&bench), ["changed", "second", "first"]);
    // The bar names no copy that the user deleted.
    fs::remove_file(first).unwrap();
    assert_eq!(older_maps(&bench), ["second", "first"]);
}

#[test]
fn write_to_checkout_is_refused_when_what_is_there_is_no_file() {
    let bench = default_bench();
    bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    let path = bench.main.join("system-map.json");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let why = bench.call("map_edits_write", json!({})).unwrap_err();
    assert!(why.contains("is not a file"), "{why}");
    assert!(path.is_dir());
    assert_eq!(bench.state()["edits"]["count"], 1);
}

/// Unix only: Windows has no folder mode that keeps a file from being written.
#[cfg(unix)]
#[test]
fn the_older_maps_copy_is_named_before_the_map_is_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let bench = default_bench();
    bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    write(&bench.main, "system-map.json", "by hand");
    let mode = |mode| {
        fs::set_permissions(&bench.main, fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o555);
    let written = bench.call("map_edits_write", json!({}));
    mode(0o755);
    let why = written.unwrap_err();
    assert!(why.contains("could not be written"), "{why}");
    assert_eq!(bench.checkout(), "by hand");
    assert_eq!(older_maps(&bench), ["by hand"]);
    assert_eq!(bench.state()["edits"]["written"], false);
}

/// Unix only: Windows has no folder mode that keeps a file from being written.
#[cfg(unix)]
#[test]
fn write_to_checkout_is_refused_while_the_older_map_cannot_be_kept() {
    use std::os::unix::fs::PermissionsExt;
    let bench = default_bench();
    bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    write(&bench.main, "system-map.json", "by hand");
    let edits = edits_file(&bench);
    let (before, bar) = (kept_files(&bench), bench.state()["edits"].clone());
    let mode = |mode| {
        fs::set_permissions(edits.parent().unwrap(), fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o500);
    let written = bench.call("map_edits_write", json!({}));
    mode(0o700);
    let why = written.unwrap_err();
    assert!(why.contains("could not keep a copy"), "{why}");
    assert_eq!(bench.checkout(), "by hand");
    assert_eq!(kept_files(&bench), before);
    assert_eq!(bench.state()["edits"], bar);
    assert_eq!(bar["count"], 1);
}

#[test]
fn a_moved_default_branch_replays_the_pending_edits_and_drops_one_that_no_longer_applies_with_its_note()
 {
    let bench = default_bench();
    bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    bench
        .edit(json!({ "kind": "set-text", "part": "c", "caption": "Holds one and two" }))
        .unwrap();
    let both = vec![
        part("a", "Front end", "Does a", &["a/"]),
        part("b", "B", "Does b", &["b/"]),
        part("c", "C", "Holds one and two", &["c/"]),
    ];
    // A commit that leaves the map as it was changes nothing.
    write(&bench.main, "README.md", "# App, again\n");
    git(&bench.main, &["commit", "-qam", "readme"]);
    let state = bench.state();
    assert_eq!(
        state["edits"],
        json!({ "count": 2, "notes": [], "pr": null, "written": false, "committed": false, "kept": [] })
    );
    assert_eq!(bench.shown_parts(), both);

    // The default branch's map merges c into b: the rename is made again on it, and the text of c, gone, is dropped with its note.
    let mut moved: Value = serde_json::from_str(MAP).unwrap();
    moved["parts"].as_array_mut().unwrap().remove(2);
    moved["parts"][1]["paths"] = json!(["b/", "c/"]);
    write(
        &bench.main,
        "system-map.json",
        &serde_json::to_string_pretty(&moved).unwrap(),
    );
    git(&bench.main, &["commit", "-qam", "merge c into b"]);
    let state = bench.state();
    assert_eq!(state["edits"]["count"], 1);
    assert_eq!(
        state["edits"]["notes"],
        json!(["The text of c no longer applies: no part c"])
    );
    assert_eq!(
        bench.shown_parts(),
        vec![
            part("a", "Front end", "Does a", &["a/"]),
            part("b", "B", "Does b", &["b/", "c/"]),
        ]
    );
    // A new edit and its Undo go over the new map; the note stays until the edits are discarded.
    bench
        .edit(json!({ "kind": "rename", "part": "b", "name": "Back end" }))
        .unwrap();
    bench.undo().unwrap();
    bench.undo().unwrap();
    let state = bench.state();
    assert_eq!(state["edits"]["count"], 0);
    assert_eq!(state["edits"]["notes"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        bench.shown_parts(),
        vec![
            part("a", "A", "Does a", &["a/"]),
            part("b", "B", "Does b", &["b/", "c/"])
        ]
    );
    bench.call("map_edits_discard", json!({})).unwrap();
    assert_eq!(bench.state()["edits"], Value::Null);

    // Every edit dropped as the default branch's map moved: the bar keeps their notes, with no edit left.
    let bench = default_bench();
    bench
        .edit(json!({ "kind": "set-text", "part": "c", "caption": "Holds one and two" }))
        .unwrap();
    let mut without_c: Value = serde_json::from_str(MAP).unwrap();
    without_c["parts"].as_array_mut().unwrap().remove(2);
    without_c["parts"][1]["paths"] = json!(["b/", "c/"]);
    write(
        &bench.main,
        "system-map.json",
        &serde_json::to_string_pretty(&without_c).unwrap(),
    );
    git(&bench.main, &["commit", "-qam", "merge c into b"]);
    assert_eq!(
        bench.state()["edits"],
        json!({ "count": 0, "notes": ["The text of c no longer applies: no part c"], "pr": null, "written": false, "committed": false, "kept": [] })
    );

    // A default branch whose map came to hold the pending edits another way, beside a change of its own: the edits go.
    let bench = default_bench();
    bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    let by_hand = MAP
        .replace("\"name\": \"A\"", "\"name\": \"Front end\"")
        .replace("Does c", "Does c well");
    write(&bench.main, "system-map.json", &by_hand);
    git(&bench.main, &["commit", "-qam", "renamed by hand"]);
    let state = bench.state();
    assert_eq!(state["edits"], Value::Null);
    assert_eq!(state["source"], by_hand.trim_end());
}

#[test]
fn fog_and_history_read_the_default_branch_while_edits_are_pending() {
    let bench = default_bench();
    // The Map view's first walk starts the fog clear at the default branch's tip; then a commit changes b's code.
    let home = std::env::home_dir().unwrap();
    let state_file = studio_hook::data_dir(&home).join("map-state.json");
    let project = bench.project();
    studio_server::fog::refresh(&bench.main, &state_file, &project, true).unwrap();
    write(&bench.main, "b/y.ts", "export const y = 2;\n");
    git(&bench.main, &["commit", "-qam", "Change b"]);
    // b is left off the shown map, pending; the fog and the history are still the default branch's, where b is.
    bench
        .edit(json!({ "kind": "leave-off", "part": "b" }))
        .unwrap();
    // As the check behind the map's answer walks it (#1685).
    studio_server::fog::refresh(&bench.main, &state_file, &project, false).unwrap();
    let state = bench.state();
    let drawn: Vec<String> = parts_of(state["source"].as_str().unwrap())
        .into_iter()
        .map(|part| part.0)
        .collect();
    assert_eq!(drawn, ["a", "c"], "b is off the drawn map");
    assert!(
        state["fog"].get("b").is_some(),
        "the fog of b: {}",
        state["fog"]
    );
    let history = bench.call("map_history", json!({ "part": "b" })).unwrap();
    assert_eq!(state["history"], history["history"]);
    let labels: Vec<&str> = (history["entries"].as_array().unwrap().iter())
        .filter_map(|entry| entry["label"].as_str())
        .collect();
    assert!(
        labels.iter().any(|label| label.contains("Change b")),
        "{labels:?}"
    );
}

/// `origin`'s address as GitHub spells it, which git reads as the local `origin` (`url.<origin>.insteadOf`).
const GITHUB: &str = "https://github.com/someone/app.git";

/// A recorded `gh` that answers every call with `stdout`; no test reaches GitHub.
fn gh(dir: &Path, stdout: &str) -> PathBuf {
    let behaviour = studio_test_support::Behaviour {
        stdout: stdout.into(),
        record: true,
        ..studio_test_support::Behaviour::default()
    };
    studio_test_support::fake(dir, "gh", &behaviour)
}

/// [`default_bench`] on a clone of a bare `origin` spelled as a GitHub address, its default branch `trunk`, with Map drafts that ask
/// the recorded `gh` in `fakes`, which answers with PR 9's address.
struct PrBench {
    bench: Bench,
    origin: PathBuf,
    fakes: tempfile::TempDir,
    gh_at: PathBuf,
    drafts: Arc<studio_server::map_draft::MapDrafts>,
    _runner: Arc<studio_server::runner::Runner>,
}

fn pr_bench() -> PrBench {
    use studio_server::map_draft::{Config as DraftConfig, MapDrafts};
    let found = studio_test_support::origin();
    let main = found.main.clone();
    code(&main);
    write(&main, "system-map.json", MAP);
    git(&main, &["add", "system-map.json"]);
    git(&main, &["commit", "-qm", "map"]);
    git(&main, &["push", "-q", "origin", "trunk"]);
    // The person's own git identity, which the PR's commit carries, and `origin` as GitHub spells it.
    git(&main, &["config", "user.name", "Daniel"]);
    git(&main, &["config", "user.email", "daniel@example.com"]);
    git(
        &main,
        &[
            "config",
            &format!(
                "url.{}.insteadOf",
                studio_test_support::file_url(&found.origin)
            ),
            GITHUB,
        ],
    );
    git(&main, &["remote", "set-url", "origin", GITHUB]);
    let origin = found.origin.clone();
    let bench = bench_on(found.dir, main);
    let fakes = tempfile::tempdir().unwrap();
    let gh_at = gh(fakes.path(), "https://github.com/someone/app/pull/9\n");
    let store = studio_server::map::pending_file(&bench.project()).unwrap();
    let runner = studio_server::runner::Runner::new(studio_server::runner::Config::beside(
        &fakes.path().join("events.jsonl"),
    ));
    let drafts = MapDrafts::new(
        DraftConfig {
            store: store.parent().unwrap().to_path_buf(),
            gh: Some(gh_at.clone()),
            install: fakes.path().join("install"),
        },
        &runner,
    );
    PrBench {
        bench,
        origin,
        fakes,
        gh_at,
        drafts,
        _runner: runner,
    }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one PR of pending edits followed from opening to merge"
)]
fn open_a_pr_proposes_the_edited_map_on_a_draft_pr_that_is_followed_and_its_merge_clears_the_edits_it_carried()
 {
    let PrBench {
        bench,
        origin,
        fakes,
        gh_at,
        drafts,
        _runner,
    } = pr_bench();
    let open_pr = || studio_server::map_edits::map_edits_pr(&drafts, bench.project());

    // With nothing pending there is nothing to propose.
    assert!(open_pr().is_err());
    let edited = bench
        .edit(json!({ "kind": "rename", "part": "a", "name": "Front end" }))
        .unwrap();
    // With `origin` off GitHub it is refused, with a reason that names the bar's own way out.
    git(
        &bench.main,
        &[
            "remote",
            "set-url",
            "origin",
            &studio_test_support::file_url(&origin),
        ],
    );
    let refused = open_pr().unwrap_err();
    assert!(
        refused.ends_with("use Write to checkout instead"),
        "{refused:?}"
    );
    git(&bench.main, &["remote", "set-url", "origin", GITHUB]);
    let opened = open_pr().unwrap();
    assert_eq!(
        (opened.number, opened.url.as_str()),
        (9, "https://github.com/someone/app/pull/9")
    );
    // One branch on origin, from trunk, whose one change is the rename's line of the map.
    let branches = git(
        &origin,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/map-edits/",
        ],
    );
    let [branch] = branches.lines().collect::<Vec<_>>()[..] else {
        panic!("origin holds {branches:?}");
    };
    assert_eq!(
        git(&origin, &["diff", "--numstat", "trunk", branch]),
        "1\t1\tsystem-map.json"
    );
    assert_eq!(
        git(&origin, &["show", &format!("{branch}:system-map.json")]),
        edited["map"].as_str().unwrap().trim_end()
    );
    let created: Vec<Vec<String>> = (studio_test_support::calls(&gh_at).into_iter())
        .map(|call| call.args)
        .filter(|args| args.starts_with(&["pr".to_string(), "create".to_string()]))
        .collect();
    let [create] = &created[..] else {
        panic!("gh was asked {created:?}");
    };
    assert!(create.contains(&"--draft".to_string()), "{create:?}");
    assert!(
        create.windows(2).any(|w| w == ["--base", "trunk"]),
        "{create:?}"
    );
    assert!(
        create
            .windows(2)
            .any(|w| w == ["--title", "Update the system map"]),
        "{create:?}"
    );
    // The checkout is not touched, and the edits stay drawn, waiting on the PR.
    assert_eq!(bench.checkout(), MAP);
    assert_eq!(git(&bench.main, &["status", "--porcelain"]), "?? d/");
    let state = bench.state();
    assert_eq!(
        state["edits"],
        json!({ "count": 1, "notes": [], "pr": 9, "written": false, "committed": false, "kept": [] })
    );
    assert_eq!(state["source"], edited["map"]);
    assert!(open_pr().is_err(), "a second PR while one is open");

    // The PR is followed: open changes nothing; closed unmerged keeps the edits and offers Open a PR again.
    let follow = |said: &str, fetched: bool| {
        gh(fakes.path(), said);
        drafts.follow(&bench.project(), fetched);
        bench.state()["edits"].clone()
    };
    let (open, closed, merged) = (
        r#"{"state":"OPEN","mergedAt":null}"#,
        r#"{"state":"CLOSED","mergedAt":null}"#,
        r#"{"state":"MERGED","mergedAt":"2026-12-04T10:00:00Z"}"#,
    );
    assert_eq!(
        follow(open, true),
        json!({ "count": 1, "notes": [], "pr": 9, "written": false, "committed": false, "kept": [] })
    );
    assert_eq!(
        follow(closed, true),
        json!({ "count": 1, "notes": [], "pr": null, "written": false, "committed": false, "kept": [] })
    );
    // A placement of a file not committed applies over the checkout but not in the PR's worktree, so PR 10 leaves it out.
    bench
        .edit(json!({ "kind": "home", "files": ["d/w.ts"], "part": null }))
        .unwrap();
    gh(fakes.path(), "https://github.com/someone/app/pull/10\n");
    assert_eq!(open_pr().unwrap().number, 10);
    // An edit made while the PR is open is not on it.
    bench
        .edit(json!({ "kind": "set-text", "part": "c", "caption": "Holds one and two" }))
        .unwrap();
    assert_eq!(
        bench.state()["edits"],
        json!({ "count": 3, "notes": [], "pr": 10, "written": false, "committed": false, "kept": [] })
    );
    // Merged: once the default branch is fetched, its map holds the rename, which goes; the placement it left out and the edit made
    // after it stay pending over that map, with a note.
    assert_eq!(
        follow(merged, false),
        json!({ "count": 3, "notes": [], "pr": 10, "written": false, "committed": false, "kept": [] })
    );
    let branch = git(
        &origin,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/map-edits/",
        ],
    );
    let pushed = branch.lines().last().unwrap().to_string();
    git(&origin, &["update-ref", "refs/heads/trunk", &pushed]);
    git(&bench.main, &["fetch", "-q", "origin"]);
    assert_eq!(
        follow(merged, true),
        json!({ "count": 2, "notes": ["Placing d/w.ts was not on PR #10, so it stays pending"], "pr": null, "written": false, "committed": false, "kept": [] })
    );
    let parts: Vec<(String, String, String)> = (bench.shown_parts().into_iter())
        .map(|(id, name, caption, _)| (id, name, caption))
        .collect();
    let part = |id: &str, name: &str, caption: &str| {
        (id.to_string(), name.to_string(), caption.to_string())
    };
    assert_eq!(
        parts,
        [
            part("a", "Front end", "Does a"),
            part("b", "B", "Does b"),
            part("c", "C", "Holds one and two"),
            part("d", "D", "Not yet described"),
        ]
    );
}

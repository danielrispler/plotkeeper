//! `plan_files` through the page's command (spec #892, "Placing the files"; ticket #898): each of a plan's candidate
//! paths, whether it lies inside the session's checkout, whether it is there, and its part by the project's map. The
//! page sends any path it likes, so `..`, absolute paths elsewhere and symlinks leaving the checkout are refused, and
//! no file is read.

// Unix only: its checkouts hold symlinks, which on Windows need a privilege.
#![cfg(unix)]

mod isolated_home;
use serde_json::{Value, json};
use std::{
    fs,
    sync::{Arc, Mutex},
};
use studio_server::{
    App,
    api::{self, Failure},
};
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

/// The project's map: `core/` and `ui/` are parts, `docs/` is ignored.
const MAP: &str = r#"{"version":1,"parts":[
    {"id":"core","name":"Core","caption":"","description":"","tier":"core","paths":["core/"]},
    {"id":"window","name":"Window","caption":"","description":"","tier":"core","paths":["ui/"]}],
    "actors":[],"links":[],"ignored":["docs/"],"laws":[]}"#;

/// The world, in a folder under the home: a repository at `main` with the map committed, and a worktree `wt` on
/// `feature` holding one file the main checkout lacks. Session `s1` works in the worktree's `core/` folder, `s2` in a folder in no repository. Beside the
/// checkouts lie `outside.rs`, and links in the worktree to it, to the world's folder and to a file that is gone.
struct World {
    _dir: tempfile::TempDir,
    /// What `{main}`, `{wt}`, `{dir}` and `{home-dir}`, the world's folder from the home, stand for.
    names: Vec<(&'static str, String)>,
    app: Arc<App>,
}

fn world() -> World {
    isolated_home::set();
    let home = std::env::home_dir().unwrap().canonicalize().unwrap();
    let dir = tempfile::tempdir_in(&home).unwrap();
    let real = dir.path().canonicalize().unwrap();
    let main = studio_test_support::repo_in(&real, "main");
    for (file, text) in [
        ("system-map.json", MAP),
        ("core/a.rs", "fn a() {}\n"),
        ("core/sub/b.rs", "fn b() {}\n"),
        ("ui/b.ts", "export {};\n"),
        ("docs/x.md", "# X\n"),
        ("README.md", "# Project\n"),
    ] {
        fs::create_dir_all(main.join(file).parent().unwrap()).unwrap();
        fs::write(main.join(file), text).unwrap();
    }
    studio_test_support::git(&main, &["add", "-A"]);
    studio_test_support::git(&main, &["commit", "-q", "-m", "Files"]);
    studio_test_support::git(&main, &["worktree", "add", "-q", "-b", "feature", "../wt"]);
    let wt = real.join("wt");
    fs::write(wt.join("ui/only-here.ts"), "export {};\n").unwrap();
    fs::write(real.join("outside.rs"), "outside\n").unwrap();
    std::os::unix::fs::symlink(real.join("outside.rs"), wt.join("link.rs")).unwrap();
    std::os::unix::fs::symlink(&real, wt.join("core/out")).unwrap();
    std::os::unix::fs::symlink(real.join("gone.rs"), wt.join("core/dangling.rs")).unwrap();
    std::os::unix::fs::symlink(wt.join("ui/b.ts"), wt.join("core/alias.rs")).unwrap();

    let log = real.join("events.jsonl");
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
    let nowhere = real.join("nowhere");
    fs::create_dir_all(&nowhere).unwrap();
    for (session, cwd) in [("s1", wt.join("core")), ("s2", nowhere)] {
        let line = json!({
            "session_id": session, "prompt_id": "p", "cwd": cwd, "hook_event_name": "UserPromptSubmit",
            "prompt": "Plan it", "studio_received_ms": 1_793_261_100_000_u64,
        });
        app.core().replay(&line.to_string());
    }
    let names = vec![
        ("{main}", main.display().to_string()),
        ("{wt}", wt.display().to_string()),
        ("{dir}", real.display().to_string()),
        (
            "{home-dir}",
            real.strip_prefix(&home).unwrap().display().to_string(),
        ),
    ];
    World {
        _dir: dir,
        names,
        app: Arc::new(app),
    }
}

impl World {
    /// `text` with each placeholder filled in.
    fn fill(&self, text: &str) -> String {
        (self.names.iter()).fold(text.to_string(), |text, (name, is)| text.replace(name, is))
    }

    /// What `plan_files` answers for `session` and `paths`: its reply, or its reason.
    fn plan_files(&self, session: &str, paths: &[String]) -> Result<Value, String> {
        let args = json!({ "session": session, "paths": paths });
        match api::call(&self.app, &NoPage, "plan_files", args) {
            Ok(reply) => Ok(reply),
            Err(Failure::Failed(why)) => Err(why),
            Err(other) => panic!("plan_files failed with {other:?}"),
        }
    }
}

/// One candidate path and what `plan_files` says of it: where it lies relative to the checkout, how the map places it
/// (`part`, `ignored`, `unowned`, or `outside` the checkout), its part, whether a file is there, and whether it is a
/// file of the plan.
struct Row {
    name: &'static str,
    path: &'static str,
    relative: Option<&'static str>,
    place: &'static str,
    part: Option<&'static str>,
    exists: bool,
    file: bool,
}

fn row(
    name: &'static str,
    path: &'static str,
    relative: &'static str,
    place: &'static str,
    exists: bool,
    file: bool,
) -> Row {
    let part = match place {
        "core" | "window" => Some(place),
        _ => None,
    };
    Row {
        name,
        path,
        relative: Some(relative),
        place: if part.is_some() { "part" } else { place },
        part,
        exists,
        file,
    }
}

fn outside(name: &'static str, path: &'static str) -> Row {
    Row {
        name,
        path,
        relative: None,
        place: "outside",
        part: None,
        exists: false,
        file: false,
    }
}

fn rows() -> Vec<Row> {
    inside_rows().into_iter().chain(outside_rows()).collect()
}

/// The paths inside the checkout.
fn inside_rows() -> Vec<Row> {
    vec![
        row(
            "an existing file on its part",
            "core/a.rs",
            "core/a.rs",
            "core",
            true,
            true,
        ),
        row(
            "a new file under a part's pattern lands on that part",
            "core/new.rs",
            "core/new.rs",
            "core",
            false,
            true,
        ),
        row(
            "a file only the session's worktree holds exists",
            "ui/only-here.ts",
            "ui/only-here.ts",
            "window",
            true,
            true,
        ),
        row(
            "an absolute path inside the checkout",
            "{wt}/core/a.rs",
            "core/a.rs",
            "core",
            true,
            true,
        ),
        row(
            "a ~/ path inside the checkout, read from the home",
            "~/{home-dir}/wt/core/a.rs",
            "core/a.rs",
            "core",
            true,
            true,
        ),
        row("a leading ./", "./ui/b.ts", "ui/b.ts", "window", true, true),
        row(
            "a link inside the checkout to a file inside it, placed as named",
            "core/alias.rs",
            "core/alias.rs",
            "core",
            true,
            true,
        ),
        row(
            "an existing ignored file",
            "docs/x.md",
            "docs/x.md",
            "ignored",
            true,
            true,
        ),
        row(
            "a new ignored file is not a file",
            "docs/new.md",
            "docs/new.md",
            "ignored",
            false,
            false,
        ),
        row(
            "an existing unowned file",
            "README.md",
            "README.md",
            "unowned",
            true,
            true,
        ),
        row(
            "a new unowned file is not a file",
            "notes/new.txt",
            "notes/new.txt",
            "unowned",
            false,
            false,
        ),
        row(
            "a folder is not a file",
            "core/sub",
            "core/sub",
            "core",
            false,
            false,
        ),
    ]
}

/// The paths that leave the checkout.
fn outside_rows() -> Vec<Row> {
    vec![
        outside("a path leaving through ..", "../outside.rs"),
        outside(
            "a .. is refused though it comes back inside",
            "core/../core/a.rs",
        ),
        outside("an absolute path outside the checkout", "{dir}/outside.rs"),
        outside("a ~/ path outside the checkout", "~/{home-dir}/outside.rs"),
        outside(
            "the main checkout is not the session's checkout",
            "{main}/core/a.rs",
        ),
        outside("a link to a file outside", "link.rs"),
        outside(
            "a new file under a linked folder outside",
            "core/out/new.rs",
        ),
        outside("a link to a file that is gone", "core/dangling.rs"),
    ]
}

#[test]
fn plan_files_places_each_path_inside_the_sessions_checkout_and_refuses_the_rest() {
    let world = world();
    let rows = rows();
    let paths: Vec<String> = rows.iter().map(|row| world.fill(row.path)).collect();
    let reply = world.plan_files("s1", &paths).unwrap();
    assert_eq!(
        reply["root"],
        json!(world.fill("{wt}")),
        "the root is the worktree's top level"
    );
    let files = reply["files"].as_array().unwrap();
    assert_eq!(files.len(), rows.len(), "one answer per path, in order");
    for (row, (got, path)) in rows.iter().zip(files.iter().zip(&paths)) {
        let want = json!({
            "path": path,
            "relative": row.relative,
            "place": row.place,
            "part": row.part,
            "exists": row.exists,
            "file": row.file,
        });
        assert_eq!(got, &want, "{}", row.name);
    }
}

#[test]
fn plan_files_is_refused_for_a_session_with_no_checkout() {
    let world = world();
    let paths = vec!["core/a.rs".to_string()];
    assert_eq!(
        world.plan_files("gone", &paths),
        Err("No such session".into())
    );
    assert_eq!(
        world.plan_files("s2", &paths),
        Err("That session's folder isn't in a git repository".into())
    );
}

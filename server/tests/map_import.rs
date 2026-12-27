//! The map the user's own agent writes becomes their Personal map (spec #1713, decision 5), through the page's commands and a session's
//! turn end, on a real temporary repository.
mod broken_checkout;
mod common;
mod isolated_home;
use broken_checkout::Broken;
use common::{NoPage, Told, map_named, open_app, write};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};
use studio_server::{
    App,
    api::{self, Failure},
    map_draft::{Config, MapDrafts},
};
use studio_test_support::git;

/// A map whose one part, which owns `app/`, is named `name`. It passes the check.
fn named(name: &str) -> String {
    map_named(name, &json!({"ignored": [".gitignore"]})).to_string()
}

struct Bench {
    app: Arc<App>,
    told: Arc<Told>,
    /// The main checkout, as git spells it.
    main: String,
    data: tempfile::TempDir,
    _repo: tempfile::TempDir,
}

/// plotkeeper over a repository with `app/main.rs` and a `.gitignore` that takes every JSON file back in, committed, and no map.
fn bench() -> Bench {
    isolated_home::set();
    let repo = tempfile::tempdir().unwrap();
    studio_test_support::repo_in(repo.path(), "main");
    let main = studio_workbench::main_checkout(&repo.path().join("main")).unwrap();
    let root = Path::new(&main);
    write(&root.join("app/main.rs"), "fn main() {}\n");
    write(&root.join(".gitignore"), "*.log\n!*.json\n");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "code"]);
    let data = tempfile::tempdir().unwrap();
    let (app, told) = open(data.path(), None);
    Bench {
        app,
        told,
        main,
        data,
        _repo: repo,
    }
}

/// plotkeeper as a start over the data folder `data` makes it; `broken`: its writes of a map break there.
fn open(data: &Path, broken: Option<Broken>) -> (Arc<App>, Arc<Told>) {
    let mut app = open_app(data);
    let told = Arc::new(Told::default());
    app.events.set(told.clone());
    if let Some(broken) = broken {
        app.drafts = MapDrafts::with_checkout(Config::in_data(data), &app.runner, Box::new(broken));
    }
    (Arc::new(app), told)
}

/// `path` was last written a minute ago, so nobody is writing it.
fn stands(path: &Path) {
    let file = fs::File::options().write(true).open(path).unwrap();
    let at = SystemTime::now() - Duration::from_secs(60);
    file.set_modified(at).unwrap();
}

impl Bench {
    fn root(&self) -> &Path {
        Path::new(&self.main)
    }
    /// The folder an agent writes in.
    fn folder(&self) -> PathBuf {
        self.root().join(".plotkeeper")
    }
    /// A linked worktree of the repository. By a relative path: Git on Windows makes none at a verbatim one.
    fn linked(&self) -> PathBuf {
        git(
            self.root(),
            &["worktree", "add", "-q", "--detach", "../linked"],
        );
        self.root().with_file_name("linked")
    }
    /// The file it writes.
    fn file(&self) -> PathBuf {
        self.folder().join("system-map.json")
    }
    /// The Personal map's place.
    fn place(&self) -> PathBuf {
        self.root().join(".git/plotkeeper/system-map.json")
    }
    /// The page's command `name` for `folder` with `args` beside it: its reply, or its reason.
    fn call_in(&self, folder: &Path, name: &str, mut args: Value) -> Result<Value, String> {
        args["project"] = folder.display().to_string().into();
        match api::call(&self.app, &NoPage, name, args) {
            Ok(reply) => Ok(reply),
            Err(Failure::Failed(why)) => Err(why),
            Err(other) => Err(format!("{name} failed with {other:?}")),
        }
    }
    fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        self.call_in(self.root(), name, args)
    }
    fn start(&self, update: bool) -> Result<Value, String> {
        self.call("map_import_start", json!({ "update": update }))
    }
    fn state(&self) -> Value {
        self.call("map_state", json!({ "fetch": false })).unwrap()
    }
    fn told(&self) -> usize {
        *self.told.0.lock().unwrap()
    }
    /// The agent wrote `text` a while ago.
    fn agent_writes(&self, text: &str) {
        fs::write(self.file(), text).unwrap();
        stands(&self.file());
    }
}

#[test]
fn git_names_nothing_of_the_folder_an_agent_writes_in() {
    for update in [false, true] {
        let b = bench();
        let mine = named("Mine");
        if update {
            write(&b.place(), &mine);
        }
        b.start(update).unwrap();
        assert_eq!(
            fs::read_to_string(b.file()).ok(),
            update.then_some(mine),
            "update {update}"
        );
        b.agent_writes(&named("Agent"));
        let status = || {
            git(
                b.root(),
                &["status", "--porcelain", "--untracked-files=all"],
            )
        };
        assert_eq!(status(), "", "update {update}");
        write(&b.root().join("app/main.rs"), "fn main() { run() }\n");
        git(b.root(), &["add", "-A"]);
        assert_eq!(status(), "M  app/main.rs", "update {update}");
        write(&b.root().join("app/main.rs"), "fn main() {}\n\n");
        git(b.root(), &["commit", "-qam", "more"]);
        let held = git(b.root(), &["ls-tree", "-r", "--name-only", "HEAD"]);
        assert_eq!(held, ".gitignore\napp/main.rs", "update {update}");
        assert!(b.file().exists(), "update {update}");
    }
}

impl Bench {
    /// A session in `folder` ended its turn.
    fn turn_ends_in(&self, folder: &Path) {
        studio_server::part_catch_ups::turn_ended(&self.app, folder.display().to_string());
    }
    /// Waits until the page was told `times` more than `before`.
    fn hears(&self, before: usize, times: usize) {
        let end = Instant::now() + Duration::from_secs(60);
        while self.told() < before + times {
            assert!(Instant::now() < end, "the page was not told");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    /// The file of the project's `kind` in `first-map` of the data folder.
    fn kept(&self, kind: &str) -> PathBuf {
        let name = studio_server::map::pending_file(&self.main).unwrap();
        let name = name.file_name().unwrap();
        self.data
            .path()
            .join("first-map")
            .join(name)
            .with_extension("")
            .with_extension(kind)
    }
    fn backup(&self) -> String {
        let text = fs::read(self.kept("backup.json")).unwrap();
        let backup: Value = serde_json::from_slice(&text).unwrap();
        backup["map"].as_str().unwrap().into()
    }
    /// The Personal map is `map` and shows, and nothing is left of its way in.
    fn has_taken(&self, map: &str, row: &str) {
        let state = self.state();
        assert_eq!(state["source"], map, "{row}");
        assert_eq!(state["personal"], true, "{row}");
        assert_eq!(state["import"], Value::Null, "{row}");
        assert_eq!(state["problems"], json!([]), "{row}");
        assert_eq!(fs::read_to_string(self.place()).unwrap(), map, "{row}");
        assert!(!self.folder().exists(), "{row}");
        let folder = fs::read_dir(self.place().parent().unwrap()).unwrap();
        assert_eq!(folder.count(), 1, "{row}: a copy was left beside the map");
    }
}

#[test]
fn a_map_that_passes_is_taken_in_at_a_turns_end_or_a_read_and_the_page_hears_it_once() {
    for by in ["a turn's end", "a linked worktree's turn's end", "a read"] {
        for update in [false, true] {
            let row = format!("{by}, update {update}");
            let b = bench();
            let linked = b.linked();
            if update {
                write(&b.place(), &named("Mine"));
            }
            b.start(update).unwrap();
            let waiting = json!({"state": "waiting", "problems": []});
            assert_eq!(b.state()["import"], waiting, "{row}");
            let map = named("Agent");
            b.agent_writes(&map);
            let before = b.told();
            match by {
                "a read" => assert_eq!(b.state()["source"], map, "{row}"),
                "a turn's end" => b.turn_ends_in(b.root()),
                _ => b.turn_ends_in(&linked),
            }
            b.hears(before, 1);
            b.has_taken(&map, &row);
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(b.told(), before + 1, "{row}");
            let older = if update { named("Mine") } else { map };
            assert_eq!(b.backup(), older, "{row}");
        }
    }
}

/// The texts in backticks of `prompt`.
fn quoted(prompt: &str) -> Vec<&str> {
    prompt.split('`').skip(1).step_by(2).collect()
}

#[test]
fn an_updates_prompt_names_a_file_and_a_check_that_hold_in_the_folder_it_names() {
    let b = bench();
    let linked = b.linked();
    write(&b.place(), &named("Mine"));
    let scope = b.call_in(&linked, "map_update_scope", json!({})).unwrap();
    assert!(!b.folder().exists(), "reading the scope wrote");
    let prompt = scope["prompt"].as_str().unwrap();
    assert!(
        !prompt
            .replace(".plotkeeper/system-map.json", "")
            .contains("system-map.json")
    );
    let quoted = quoted(prompt);
    assert!(quoted.contains(&".plotkeeper/system-map.json"), "{prompt}");
    let folder = Path::new(
        quoted
            .iter()
            .find(|text| Path::new(text).is_absolute())
            .unwrap(),
    );
    let checks: Vec<_> = (quoted.iter())
        .filter(|text| text.contains(" map check"))
        .collect();
    assert_eq!(
        checks.len(),
        2,
        "with plotkeeper installed and without: {prompt}"
    );
    b.call_in(&linked, "map_import_start", json!({ "update": true }))
        .unwrap();

    let check = || {
        let words: Vec<_> = checks[0].split(' ').collect();
        assert_eq!(words[0], "plotkeeper");
        assert!(
            checks[1].ends_with(checks[0]) && checks[1].starts_with("npx "),
            "{}",
            checks[1]
        );
        let ran = std::process::Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
            .args(&words[1..])
            .current_dir(folder)
            .output()
            .unwrap();
        (
            ran.status.code(),
            String::from_utf8([ran.stdout, ran.stderr].concat()).unwrap(),
        )
    };
    assert_eq!(check().0, Some(0), "{:?}", check());
    let wrong = named("Mine").replace("app/", "gone/");
    fs::write(folder.join(quoted[0]), &wrong).unwrap();
    stands(&b.file());
    let (code, said) = check();
    assert_eq!(code, Some(1), "{said}");
    // The page says what the agent reads.
    let import = &b.state()["import"];
    assert_eq!(import["state"], "problems");
    for problem in import["problems"].as_array().unwrap() {
        assert!(
            said.contains(problem.as_str().unwrap()),
            "{problem}\n{said}"
        );
    }

    // The team's map is updated where it is.
    write(&b.root().join("system-map.json"), &named("Team"));
    git(b.root(), &["add", "system-map.json"]);
    b.call("map_show", json!({ "which": "team" })).unwrap();
    let scope = b.call("map_update_scope", json!({})).unwrap();
    let prompt = scope["prompt"].as_str().unwrap();
    assert!(prompt.starts_with("Update system-map.json,"), "{prompt}");
    assert!(prompt.contains("`plotkeeper map check`") && !prompt.contains(".plotkeeper"));
}

#[test]
fn a_map_that_does_not_pass_changes_nothing_until_it_is_corrected() {
    let wrong = named("Agent").replace("app/", "gone/");
    let whole = named("Agent");
    let (waiting, problems) = ("waiting", "problems");
    // (what the agent's file holds, what the page says, a word of its first problem)
    let rows = [
        ("", waiting, ""),
        (&whole[..whole.len() / 2], waiting, ""),
        (&wrong, problems, "gone/"),
        ("{\"version\": 2,}", problems, "comma"),
        ("{}", problems, "version"),
    ];
    for (text, says, word) in rows {
        for update in [false, true] {
            let row = format!("{text:.30}, update {update}");
            let b = bench();
            let mine = update.then(|| named("Mine"));
            if let Some(mine) = &mine {
                write(&b.place(), mine);
            }
            b.start(update).unwrap();
            b.agent_writes(text);
            let before = b.told();
            // With no page asking, the page is told of what it can show.
            b.turn_ends_in(b.root());
            if says == problems {
                b.hears(before, 1);
            }
            for _ in 0..2 {
                let state = b.state();
                assert_eq!(state["import"]["state"], says, "{row}");
                let said = state["import"]["problems"].as_array().unwrap();
                assert_eq!(said.is_empty(), says == waiting, "{row}: {said:?}");
                assert!(
                    said.iter().any(|p| p.as_str().unwrap().contains(word)) || word.is_empty(),
                    "{row}: {said:?}"
                );
                assert_eq!(state["source"], json!(mine), "{row}");
                assert_eq!(fs::read_to_string(b.place()).ok(), mine, "{row}");
                assert_eq!(fs::read_to_string(b.file()).unwrap(), text, "{row}");
            }
            b.agent_writes(&whole);
            assert_eq!(b.state()["source"], whole, "{row}");
            b.has_taken(&whole, &row);
        }
    }
}

/// What is in the folder's way, how it comes there, and what the refusal says.
type InTheWay = (&'static str, fn(&Bench), &'static str);

#[test]
fn a_folder_that_is_not_plotkeepers_alone_is_neither_written_nor_removed() {
    let rows: &[InTheWay] = &[
        (
            "a third file",
            |b| write(&b.folder().join("notes.md"), "mine\n"),
            "notes.md is in the way",
        ),
        (
            "a folder of the map's name",
            |b| {
                fs::remove_file(b.file()).unwrap();
                write(&b.file().join("a"), "mine\n");
            },
            "system-map.json is in the way",
        ),
        (
            "tracked",
            |b| {
                git(b.root(), &["add", "-f", ".plotkeeper/system-map.json"]);
            },
            "Git tracks files in",
        ),
        (
            "the user's own .gitignore",
            |b| write(&b.folder().join(".gitignore"), "*.tmp\n"),
            ".gitignore is not the one",
        ),
        (
            "a file",
            |b| {
                fs::remove_dir_all(b.folder()).unwrap();
                write(&b.folder(), "mine\n");
            },
            "is a file",
        ),
        // Unix only: Windows makes a link only with a right the test may lack.
        #[cfg(unix)]
        (
            "a link",
            |b| {
                let real = b.root().with_file_name("elsewhere");
                fs::rename(b.folder(), &real).unwrap();
                std::os::unix::fs::symlink(real, b.folder()).unwrap();
            },
            "is a symbolic link",
        ),
    ];
    for (what, put, says) in rows {
        let b = bench();
        write(&b.place(), &named("Mine"));
        write(&b.folder().join(".gitignore"), "*\n");
        write(&b.file(), &named("Agent"));
        stands(&b.file());
        put(&b);
        let before = files(b.root());
        for update in [false, true] {
            let why = b.start(update).unwrap_err();
            assert!(why.contains(says), "{what}: {why}");
        }
        b.turn_ends_in(b.root());
        let state = b.state();
        assert_eq!(state["source"], named("Mine"), "{what}");
        // The user sees why a map their agent wrote waits; another program's folder is no business of the page.
        let problems = &state["import"]["problems"];
        if ["a third file", "tracked"].contains(what) {
            assert!(
                problems[0].as_str().unwrap().contains(says),
                "{what}: {problems}"
            );
        } else {
            assert_eq!(state["import"], Value::Null, "{what}");
        }
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(files(b.root()), before, "{what}");
        if *what == "tracked" {
            // What the line says to run lets it in.
            let line = problems[0].as_str().unwrap();
            let unstage = quoted(line)[0].strip_prefix("git ").unwrap();
            git(b.root(), &unstage.split(' ').collect::<Vec<_>>());
            assert_eq!(b.state()["source"], named("Agent"), "{what}");
            assert_eq!(git(b.root(), &["status", "--porcelain"]), "", "{what}");
        }
    }
}

#[test]
fn a_map_changed_after_its_copy_was_made_is_not_replaced_until_the_agent_brings_that_in() {
    let named_by_hand = |b: &Bench, name: &str| {
        let edit = json!({ "edit": { "kind": "rename", "part": "app", "name": name } });
        b.call("map_edit", edit).unwrap();
    };
    // What a kept law does: it writes the file, beside the page's edits.
    let law_kept = |b: &Bench| {
        let mut map: Value = serde_json::from_slice(&fs::read(b.place()).unwrap()).unwrap();
        map["laws"] = json!([{"id":"once","on":"app","text":"Runs once.","backing":"trust"}]);
        write(&b.place(), &map.to_string());
    };
    for changed in ["an edit", "a kept law", "an edit after another agent's map"] {
        let b = bench();
        write(&b.place(), &named("Mine"));
        b.start(true).unwrap();
        if changed.contains("after") {
            b.agent_writes(&named("First"));
            assert_eq!(b.state()["source"], named("First"), "{changed}");
            fs::create_dir_all(b.folder()).unwrap();
        }
        if changed == "a kept law" {
            law_kept(&b);
        } else {
            named_by_hand(&b, "By hand");
        }
        let mut live = fs::read_to_string(b.place()).unwrap();
        // The agent's text is of the map before that. Then another one, after the map changed again.
        for round in 1..3 {
            let agents = named(&format!("Agent {round}"));
            b.agent_writes(&agents);
            for by in ["a turn's end", "a read", "a read"] {
                if by == "a read" {
                    let import = &b.state()["import"];
                    assert_eq!(import["state"], "problems", "{changed}, {round}");
                    let problems = import["problems"].as_array().unwrap();
                    let said = problems[0].as_str().unwrap();
                    assert_eq!(problems.len(), 1, "{changed}: {said}");
                    let place: PathBuf = b.place().components().collect();
                    let place = place.display().to_string();
                    // What `canonicalize` puts before a Windows path.
                    let place = place.strip_prefix(r"\\?\").unwrap_or(&place);
                    assert!(said.contains(place), "{changed}: {said}");
                    assert!(said.contains("changed in plotkeeper"), "{changed}: {said}");
                } else {
                    let before = b.told();
                    b.turn_ends_in(b.root());
                    b.hears(before, 1);
                }
                assert_eq!(b.state()["source"], live, "{changed}, {round}");
                assert_eq!(fs::read_to_string(b.place()).unwrap(), live);
                assert_eq!(fs::read_to_string(b.file()).unwrap(), agents);
            }
            if round == 1 {
                named_by_hand(&b, "By hand again");
                live = fs::read_to_string(b.place()).unwrap();
                // The same refused text is no answer to the second change either.
                assert_eq!(b.state()["import"]["state"], "problems", "{changed}");
            }
        }
        let merged = named("By hand again, and the agent's");
        b.agent_writes(&merged);
        assert_eq!(b.state()["source"], merged, "{changed}");
        b.has_taken(&merged, changed);
        assert_eq!(b.backup(), live, "{changed}");
    }
    // The user takes the edit back: the agent's text is of this very map again.
    let b = bench();
    write(&b.place(), &named("Mine"));
    b.start(true).unwrap();
    named_by_hand(&b, "By hand");
    b.agent_writes(&named("Agent"));
    assert_eq!(b.state()["import"]["state"], "problems");
    b.call("map_edits_undo", json!({})).unwrap();
    assert_eq!(b.state()["source"], named("Agent"));
    assert_eq!(b.backup(), named("Mine"));
}

#[test]
fn an_updated_map_is_never_taken_in_once_the_map_it_updates_has_left() {
    // (how the Personal map leaves, whether the agent's text was refused before that)
    for (by, refused) in [
        ("Start over", true),
        ("Start over", false),
        ("a share", true),
        ("a share", false),
    ] {
        let row = format!("{by}, refused before {refused}");
        let b = bench();
        write(&b.place(), &named("Mine"));
        b.start(true).unwrap();
        if refused {
            let edit = json!({ "edit": { "kind": "rename", "part": "app", "name": "By hand" } });
            b.call("map_edit", edit).unwrap();
            b.agent_writes(&named("Agent"));
            assert_eq!(b.state()["import"]["state"], "problems", "{row}");
        }
        let mine = fs::read_to_string(b.place()).unwrap();
        if by == "a share" {
            let ticks = json!({ "agent": false, "ci": false });
            b.call("map_share", ticks).unwrap();
        } else {
            b.call("map_start_over", json!({ "source": mine })).unwrap();
        }
        let left = if refused {
            // The very text that was refused is still there.
            vec![named("Agent"), named("Agent again")]
        } else {
            vec![named("Agent")]
        };
        for text in left {
            b.agent_writes(&text);
            for _ in 0..2 {
                let before = b.told();
                b.turn_ends_in(b.root());
                b.hears(before, 1);
                let import = &b.state()["import"];
                assert_eq!(import["state"], "problems", "{row}");
                let problems = import["problems"].as_array().unwrap();
                let said = problems[0].as_str().unwrap();
                assert_eq!(problems.len(), 1, "{row}: {said}");
                assert!(said.contains("not your Personal map any more"), "{said}");
                assert!(said.contains("delete"), "{row}: {said}");
                assert!(said.contains(&b.file().display().to_string()), "{said}");
                assert!(!b.place().exists(), "{row}");
                assert_eq!(b.backup(), mine, "{row}");
                assert_eq!(fs::read_to_string(b.file()).unwrap(), text, "{row}");
            }
        }
        // A new map is asked for beside it: that text stays out, and the new map comes in.
        b.start(false).unwrap();
        assert_eq!(b.state()["import"]["state"], "problems", "{row}");
        assert!(!b.place().exists(), "{row}");
        b.agent_writes(&named("New"));
        assert_eq!(b.state()["import"], Value::Null, "{row}");
        assert_eq!(
            fs::read_to_string(b.place()).unwrap(),
            named("New"),
            "{row}"
        );
    }
    // Deleting the file ends the wait.
    let b = bench();
    write(&b.place(), &named("Mine"));
    b.start(true).unwrap();
    b.call("map_start_over", json!({ "source": named("Mine") }))
        .unwrap();
    fs::remove_file(b.file()).unwrap();
    assert_eq!(b.state()["import"], Value::Null);
    assert!(!b.folder().exists());
    // A copy no agent has written in does not make the new map an update.
    let b = bench();
    write(&b.place(), &named("Mine"));
    b.start(true).unwrap();
    b.call("map_start_over", json!({ "source": named("Mine") }))
        .unwrap();
    assert_eq!(b.state()["import"]["state"], "problems");
    b.start(false).unwrap();
    assert_eq!(b.state()["import"]["state"], "waiting");
    b.agent_writes(&named("New"));
    assert_eq!(b.state()["source"], named("New"));
}

/// Each file outside Git's own under `root`, through no link, with its text; and the Personal map.
fn files(root: &Path) -> Vec<(PathBuf, Option<String>)> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf(), root.join(".git/plotkeeper")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let (path, kind) = entry.map(|e| (e.path(), e.file_type().unwrap())).unwrap();
            if path.ends_with(".git") {
                continue;
            }
            if kind.is_dir() {
                folders.push(path.clone());
            }
            found.push((path.clone(), fs::read_to_string(&path).ok()));
        }
    }
    found.sort();
    found
}

#[test]
fn a_start_beside_a_waiting_map_overwrites_nothing_an_agent_wrote() {
    let b = bench();
    let (mine, edited) = (named("Mine"), named("Edited"));
    let update = json!({ "edit": { "kind": "rename", "part": "app", "name": "Edited" } });
    write(&b.place(), &mine);
    b.start(true).unwrap();
    assert_eq!(fs::read_to_string(b.file()).unwrap(), mine);
    // The user edits the map meanwhile. The untouched copy is not taken in over that edit, and the next start brings it up to date.
    b.call("map_edit", update).unwrap();
    stands(&b.file());
    let state = b.state();
    let shown = state["source"].as_str().unwrap();
    assert_eq!(state["import"]["state"], "waiting");
    assert_eq!(name_of(shown), name_of(&edited));
    b.start(true).unwrap();
    assert_eq!(fs::read_to_string(b.file()).unwrap(), shown);
    // An agent is at work in it, or left something that does not pass.
    for text in [
        named("Agent"),
        named("Agent").replace("app/", "gone/"),
        "{".into(),
    ] {
        fs::write(b.file(), &text).unwrap();
        for update in [true, false] {
            b.start(update).unwrap();
            assert_eq!(
                fs::read_to_string(b.file()).unwrap(),
                text,
                "update {update}"
            );
        }
    }
    // An update needs a map.
    fs::remove_dir_all(b.folder()).unwrap();
    fs::remove_file(b.place()).unwrap();
    let why = b.start(true).unwrap_err();
    assert_eq!(why, "There is no Personal map to update");
    assert!(!b.folder().exists());
}

/// The name of the one part of a map's text.
fn name_of(map: &str) -> String {
    let map: Value = serde_json::from_str(map).unwrap();
    map["parts"][0]["name"].as_str().unwrap().into()
}

#[test]
fn a_stop_or_a_failure_while_a_map_is_taken_in_costs_neither_map() {
    for (at, stops) in [
        ("half copied", true),
        ("copied", true),
        ("read back", true),
        ("removed", true),
        ("half copied", false),
        ("in its place", false),
        ("not removed", false),
    ] {
        let row = format!("{at}, {}", if stops { "stopped" } else { "failed" });
        let mut b = bench();
        let (mine, map) = (named("Mine"), named("Agent"));
        write(&b.place(), &mine);
        b.start(true).unwrap();
        b.agent_writes(&map);
        // A check doubted the text it replaces.
        b.flags();
        b.app = open(b.data.path(), Some(Broken { at, stops })).0;
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| b.state()));
        assert_eq!(ended.is_err(), stops, "{row}");
        let shown = studio_server::map::read_shown(b.root()).source.unwrap();
        assert!([&mine, &map].contains(&&shown), "{row}: {shown}");
        if let Ok(state) = ended {
            assert_eq!(shown, mine, "{row}");
            assert_eq!(state["import"]["state"], "problems", "{row}");
            assert_eq!(fs::read_to_string(b.file()).unwrap(), map, "{row}");
        }
        (b.app, b.told) = open(b.data.path(), None);
        assert_eq!(b.state()["source"], map, "{row}");
        assert_eq!(b.told(), 1, "{row}");
        b.has_taken(&map, &row);
        assert_eq!(b.backup(), mine, "{row}");
        assert_eq!(b.state()["drifted"], json!([]), "{row}");
        assert_eq!(b.state().get("drift_flags"), None, "{row}");
    }
}

impl Bench {
    /// Puts an open flag on the purpose of the Personal map's one part.
    fn flags(&self) {
        let (item, why) = ("part:app/purpose", "It is not so.");
        studio_server::map_drift::keep_flag(&self.main, item, "a text", why, None, 1).unwrap();
        assert_eq!(self.drifted_now(), json!(["app"]));
    }
    fn drifted_now(&self) -> Value {
        let state = studio_server::map::read_shown(self.root());
        let map = state.source.unwrap();
        let mut cache = studio_server::map_drift::Cache::default();
        let parts = studio_server::map_drift::drifted(self.root(), &self.main, &map, &mut cache);
        json!(parts.into_iter().map(|part| part.id).collect::<Vec<_>>())
    }
}

/// Session `s1`'s hook line `name` in `folder`, with `extra`'s fields.
fn line(name: &str, folder: &Path, extra: Value) -> String {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    let mut line = json!({ "session_id": "s1", "hook_event_name": name, "cwd": folder.display().to_string(),
        "studio_received_ms": u64::try_from(now.as_millis()).unwrap() });
    line.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    line.to_string()
}

#[test]
fn a_map_that_passes_waits_for_its_agents_turn_and_for_a_run_and_is_then_taken_in() {
    let edit =
        json!({ "tool_name": "Edit", "tool_use_id": "t1", "tool_input": { "file_path": "FILE" } });
    let script = json!({ "tool_name": "Bash", "tool_use_id": "t1", "tool_input": { "command": "jq . x > .plotkeeper/system-map.json" } });
    let other = json!({ "tool_name": "Bash", "tool_use_id": "t1", "tool_input": { "command": "npm test" } });
    // (what the session does in its turn; none: a First map draft is there instead), and whether the map waits.
    for (call, waits) in [
        (Some(edit), true),
        (Some(script), true),
        (Some(other), false),
        (None, true),
    ] {
        let row = format!("{call:?}");
        let b = bench();
        let linked = b.linked();
        let mine = named("Mine");
        write(&b.place(), &mine);
        b.start(true).unwrap();
        // The free check has listed the files, so it tells of nothing more.
        b.state();
        let before = b.told();
        b.turn_ends_in(b.root());
        b.hears(before, 1);
        let map = named("Agent");
        b.agent_writes(&map);
        let draft = b.kept("json");
        if let Some(mut call) = call.clone() {
            if call["tool_input"]["file_path"] == "FILE" {
                call["tool_input"]["file_path"] = b.file().display().to_string().into();
            }
            let prompt = json!({ "prompt": "Update it.", "prompt_id": "p1" });
            for line in [
                line("UserPromptSubmit", &linked, prompt),
                line("PreToolUse", &linked, call),
            ] {
                b.app.core().apply(&line);
            }
        } else {
            write(
                &draft,
                &json!({"project": b.main, "head": "HEAD", "version": 1, "skeleton": mine,
                "groups": [{"parts": ["app"], "state": "writer-failed"}]})
                .to_string(),
            );
        }
        let before = b.told();
        for _ in 0..2 {
            // Another session's turn ends, and the page reads the map.
            b.turn_ends_in(b.root());
            let state = b.state();
            if !waits {
                b.has_taken(&map, &row);
                continue;
            }
            assert_eq!(
                state["import"],
                json!({"state": "waiting", "problems": []}),
                "{row}"
            );
            assert_eq!(state["source"], mine, "{row}");
        }
        if !waits {
            continue;
        }
        assert_eq!(
            (b.told(), fs::read_to_string(b.file()).unwrap()),
            (before, map.clone()),
            "{row}"
        );
        if call.is_some() {
            b.app.core().apply(&line("Stop", &linked, json!({})));
        } else {
            fs::remove_file(&draft).unwrap();
        }
        b.turn_ends_in(&linked);
        b.hears(before, 1);
        b.has_taken(&map, &row);
        assert_eq!(b.told(), before + 1, "{row}");
    }
}

#[test]
fn a_file_just_written_is_taken_in_soon_after_with_no_other_trigger() {
    for by in ["a turn's end", "reads"] {
        let b = bench();
        b.start(false).unwrap();
        let (first, map) = (named("First half"), named("Agent"));
        fs::write(b.file(), &first).unwrap();
        let before = b.told();
        if by == "reads" {
            for _ in 0..3 {
                assert_eq!(b.state()["import"]["state"], "waiting");
            }
        } else {
            b.turn_ends_in(b.root());
        }
        // The program goes on writing.
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(fs::read_to_string(b.file()).unwrap(), first, "{by}");
        fs::write(b.file(), &map).unwrap();
        b.hears(before, 1);
        b.has_taken(&map, by);
        assert_eq!((b.told(), b.backup()), (before + 1, map), "{by}");
    }
}

#[test]
fn triggers_that_meet_take_a_map_in_once_and_a_write_that_meets_them_is_not_lost() {
    let b = bench();
    let linked = b.linked();
    let mut last = named("Mine");
    write(&b.place(), &last);
    // The first turn's end after a read lists the checkout's files, and tells the page once.
    b.state();
    let before = b.told();
    b.turn_ends_in(b.root());
    b.hears(before, 1);
    // In every other round the agent writes again while the first text is taken in. Those come last: a turn's end has a thread of its own,
    // and can tell the page of the text that does not pass once the round is over.
    for round in (0..24).step_by(2).chain((1..24).step_by(2)) {
        let row = format!("round {round}");
        b.start(true).unwrap();
        let (map, later) = (
            named(&format!("Agent {round}")),
            named(&format!("Later {round}")),
        );
        let wrong = later.replace("app/", "gone/");
        b.agent_writes(&map);
        let before = b.told();
        let writes = round % 2 == 1;
        let start = std::sync::Barrier::new(5);
        std::thread::scope(|threads| {
            for folder in [b.root(), &linked] {
                threads.spawn(|| {
                    start.wait();
                    b.turn_ends_in(folder);
                });
                threads.spawn(|| {
                    start.wait();
                    let args = json!({ "fetch": false });
                    let state = b.call_in(folder, "map_state", args).unwrap();
                    let shown = state["source"].as_str().unwrap();
                    assert!(
                        [&last, &map, &later].contains(&&shown.to_string()),
                        "{row}: {shown}"
                    );
                });
            }
            threads.spawn(|| {
                start.wait();
                // As an agent's tool does it: a file beside it, renamed over it. One that does not pass comes first.
                for text in [&wrong, &later].into_iter().filter(|_| writes) {
                    std::thread::sleep(Duration::from_millis(round));
                    let whole = b.root().with_file_name("later.json");
                    fs::write(&whole, text).unwrap();
                    stands(&whole);
                    // The folder can go between the two.
                    let wrote = || {
                        fs::create_dir_all(b.folder())?;
                        fs::rename(&whole, b.file())
                    };
                    while wrote().is_err() {}
                }
            });
        });
        let ends = if writes { &later } else { &map };
        let end = Instant::now() + Duration::from_secs(30);
        while b.state()["source"] != *ends || b.folder().exists() {
            assert!(Instant::now() < end, "{row}: {}", b.state());
            let mine = fs::read_to_string(b.place()).unwrap();
            assert_ne!(mine, wrong, "{row}");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_ne!(b.backup(), wrong, "{row}");
        b.has_taken(ends, &row);
        if !writes {
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(b.told(), before + 1, "{row}");
            assert_eq!(b.backup(), last, "{row}");
        }
        assert_eq!(git(b.root(), &["status", "--porcelain"]), "", "{row}");
        last = ends.clone();
    }
}

#[test]
fn an_update_taken_in_leaves_no_doubt_about_the_text_it_replaced() {
    let b = bench();
    write(&b.place(), &named("Mine"));
    b.state();
    write(&b.root().join("app/main.rs"), "fn main() { run() }\n");
    git(b.root(), &["commit", "-qam", "more"]);
    b.flags();
    // First map's doubt too, about the purpose that the new text keeps.
    let shown = studio_server::map::pending_file(&b.main).unwrap();
    let name = shown.file_name().unwrap();
    let marks = shown
        .parent()
        .unwrap()
        .with_file_name("map-drift")
        .join(name);
    let marks = marks.with_extension("").with_extension("personal.json");
    let mut kept: Value = serde_json::from_slice(&fs::read(&marks).unwrap()).unwrap();
    kept["parts"]["app"]["not_verified"] =
        json!({ "purpose": "Runs.", "reason": "Its check did not finish" });
    fs::write(&marks, kept.to_string()).unwrap();
    let state = b.state();
    assert_eq!(
        state["not_verified"],
        json!({ "app": "Its check did not finish" })
    );
    assert_eq!(state["drift_flags"].as_array().unwrap().len(), 1);

    b.start(true).unwrap();
    b.agent_writes(&named("Agent"));
    let state = b.state();
    assert_eq!(state["source"], named("Agent"));
    assert_eq!(
        (state.get("not_verified"), state.get("drift_flags")),
        (None, None)
    );
    assert_eq!(b.drifted_now(), json!([]));
    // From here on its own code drifts it.
    write(&b.root().join("app/main.rs"), "fn main() {}\n");
    git(b.root(), &["commit", "-qam", "back"]);
    assert_eq!(b.drifted_now(), json!(["app"]));
}

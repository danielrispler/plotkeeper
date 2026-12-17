//! The switchboard through the page's commands (spec #873, "The switchboard (server)"; ticket #880): `jump` brings a
//! session's terminal to the front with fixed programs only, and `send_guard` and `send` (spec #967, ticket #975) type a
//! reply into a Herdr.app session behind the guard. `open`, `ps`, Herdr's `herdr-app` and `hc` are Rust fakes from
//! `test-support`, on the switchboard's own `PATH`, so no test starts the real ones.

// Unix only: its fakes are named without `.exe`, and on Windows the switchboard's two commands refuse before
// running anything (#941), which that ticket's rows check.
#![cfg(unix)]

mod isolated_home;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use studio_server::{
    App,
    api::{self, Failure},
    switchboard::{Platform, Switchboard},
};
use studio_test_support::{Behaviour, calls, fake};
use studio_understanding::{
    AnswerSource, CardStore, Effects, FakeWriter, Pick, RiskNotes, Round, RoundOption,
    RoundQuestion, RoundStatus,
};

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

/// What `ps -axo comm` prints with Herdr.app running, among other apps.
const HERDR_RUNNING: &str = "/sbin/launchd\n/Applications/Herdr.app/Contents/MacOS/Herdr\n/Users/me/.local/bin/herdr-core\n";
/// The same with Herdr.app closed: its core may outlive it, which is not the app.
const HERDR_CLOSED: &str = "/sbin/launchd\n/Users/me/.local/bin/herdr-core\n/Applications/Google Chrome.app/Contents/MacOS/Google Chrome\n";

/// Where Herdr's command is, for a row.
#[derive(Clone, Copy)]
enum HerdrAt {
    /// `herdr-app` on `PATH`.
    Path,
    /// Only the app's executable, in `~/Applications/Herdr.app`.
    Bundle,
}

/// One case of `jump`: the session's terminal as the hook recorded it, the platform, what `ps` and Herdr print, and
/// what the jump answers and starts.
struct Row {
    name: &'static str,
    terminal: Value,
    platform: Platform,
    ps: &'static str,
    herdr: Behaviour,
    herdr_at: HerdrAt,
    reply: Result<(), &'static str>,
    focused: Vec<Vec<&'static str>>,
    opened: Vec<Vec<&'static str>>,
}

fn says(stdout: &str, code: i32) -> Behaviour {
    Behaviour {
        stdout: stdout.into(),
        code,
        record: true,
        ..Behaviour::default()
    }
}

const HERDR_TERMINAL: fn() -> Value =
    || json!({ "bundle": "dev.herdr.app", "program": "ghostty", "herdr": "t10y" });

#[allow(
    clippy::too_many_lines,
    reason = "one row per case: the table reads as one"
)]
fn rows() -> Vec<Row> {
    let ok = || says(r#"{"ok": true}"#, 0);
    let row = |name, terminal, reply, focused: Vec<Vec<&'static str>>, opened| Row {
        name,
        terminal,
        platform: Platform::Mac,
        ps: HERDR_RUNNING,
        herdr: ok(),
        herdr_at: HerdrAt::Path,
        reply,
        focused,
        opened,
    };
    let focus = || vec![vec!["do", "agent.focus", "--terminal", "t10y"]];
    vec![
        row(
            "Herdr running: its agent is shown, then Herdr is raised",
            HERDR_TERMINAL(),
            Ok(()),
            focus(),
            vec![vec!["-b", "dev.herdr.app"]],
        ),
        Row {
            herdr_at: HerdrAt::Bundle,
            ..row(
                "Herdr's command from its app bundle when none is on PATH",
                json!({ "program": "ghostty", "herdr": "t10y" }),
                Ok(()),
                focus(),
                vec![vec!["-b", "dev.herdr.app"]],
            )
        },
        Row {
            ps: HERDR_CLOSED,
            ..row(
                "Herdr not running: the jump never launches it",
                HERDR_TERMINAL(),
                Err("Herdr isn't running"),
                vec![],
                vec![],
            )
        },
        Row {
            herdr: says(r#"{"ok": false, "error": "no such terminal"}"#, 1),
            ..row(
                "Herdr answers not ok",
                HERDR_TERMINAL(),
                Err("That terminal has closed"),
                focus(),
                vec![],
            )
        },
        Row {
            herdr: says(r#"{"ok": false}"#, 0),
            ..row(
                "Herdr answers, exiting 0, but not ok",
                HERDR_TERMINAL(),
                Err("That terminal has closed"),
                focus(),
                vec![],
            )
        },
        row(
            "a Ghostty bundle raises Ghostty",
            json!({ "bundle": "com.mitchellh.ghostty", "program": "ghostty" }),
            Ok(()),
            vec![],
            vec![vec!["-b", "com.mitchellh.ghostty"]],
        ),
        row(
            "TERM_PROGRAM only: the app by its name",
            json!({ "program": "iTerm.app" }),
            Ok(()),
            vec![],
            vec![vec!["-a", "iTerm"]],
        ),
        row(
            "no app: VS Code and Cursor both say vscode",
            json!({ "program": "vscode" }),
            Err("plotkeeper doesn't know this session's terminal"),
            vec![],
            vec![],
        ),
        row(
            "no app: an unknown bundle",
            json!({ "bundle": "com.example.Term", "program": "ghostty" }),
            Err("plotkeeper doesn't know this session's terminal"),
            vec![],
            vec![],
        ),
        row(
            "no terminal recorded",
            Value::Null,
            Err("plotkeeper doesn't know this session's terminal"),
            vec![],
            vec![],
        ),
        Row {
            platform: Platform::Linux,
            ..row(
                "the Linux platform has no Jump",
                HERDR_TERMINAL(),
                Err("Jump works on macOS only"),
                vec![],
                vec![],
            )
        },
    ]
}

/// A row's world: the fakes in `bin`, which is the switchboard's whole `PATH`, and an app folder under `home`.
struct World {
    _dir: tempfile::TempDir,
    bin: PathBuf,
    open: PathBuf,
    ps: PathBuf,
    herdr: PathBuf,
    app: Arc<App>,
}

/// Shells on the switchboard's `PATH`, recording, so a start through one is seen.
const SHELLS: [&str; 3] = ["sh", "bash", "zsh"];

fn world(row: &Row) -> World {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    let applications = dir.path().join("home/Applications");
    fs::create_dir_all(&bin).unwrap();
    let open = fake(&bin, "open", &says("", 0));
    let ps = fake(&bin, "ps", &says(row.ps, 0));
    let herdr = match row.herdr_at {
        HerdrAt::Path => fake(&bin, "herdr-app", &row.herdr),
        HerdrAt::Bundle => {
            let at = applications.join("Herdr.app/Contents/MacOS");
            fs::create_dir_all(&at).unwrap();
            fake(&at, "Herdr", &row.herdr)
        }
    };
    for shell in SHELLS {
        fake(&bin, shell, &says("", 0));
    }
    let log = dir.path().join("events.jsonl");
    let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
    let mut app = App::open_with(
        &log,
        cards,
        notes,
        Arc::new(FakeWriter),
        Arc::new(NoEffects),
    )
    .unwrap();
    app.switchboard = Switchboard {
        platform: row.platform,
        path: vec![bin.clone()],
        applications: vec![dir.path().join("Applications"), applications],
        send_deadline: Duration::from_secs(65),
        ..Switchboard::here()
    };
    let mut line = json!({
        "session_id": "s1", "prompt_id": "p", "cwd": "/nowhere", "hook_event_name": "UserPromptSubmit",
        "prompt": "Hello", "studio_received_ms": 1_793_261_100_000_u64,
    });
    if !row.terminal.is_null() {
        line["studio_terminal"] = row.terminal.clone();
    }
    app.core().replay(&line.to_string());
    World {
        _dir: dir,
        bin,
        open,
        ps,
        herdr,
        app: Arc::new(app),
    }
}

/// The arguments of each call `fake` recorded.
fn args(fake: &Path) -> Vec<Vec<String>> {
    calls(fake).into_iter().map(|call| call.args).collect()
}

/// `open`'s calls once `want` of them have arrived, or after a moment when none should: it starts detached, so the
/// reply comes before it records.
fn opened(open: &Path, want: usize) -> Vec<Vec<String>> {
    let end = Instant::now() + Duration::from_secs(10);
    let wait = Instant::now() + Duration::from_millis(200);
    loop {
        let seen = args(open);
        let now = Instant::now();
        if (want > 0 && seen.len() >= want) || (want == 0 && now >= wait) || now >= end {
            return seen;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What `jump` answered: `Ok` or its reason.
fn jump(app: &Arc<App>, session: &str) -> Result<(), String> {
    match api::call(app, &NoPage, "jump", json!({ "session": session })) {
        Ok(Value::Null) => Ok(()),
        Ok(other) => panic!("jump replied {other}"),
        Err(Failure::Failed(why)) => Err(why),
        Err(other) => panic!("jump failed with {other:?}"),
    }
}

#[test]
fn a_jump_shows_the_sessions_terminal_with_herdr_or_open() {
    for row in rows() {
        let world = world(&row);
        let reply = jump(&world.app, "s1");
        assert_eq!(reply, row.reply.map_err(String::from), "{}", row.name);
        assert_eq!(args(&world.herdr), row.focused, "{}: Herdr", row.name);
        assert_eq!(
            opened(&world.open, row.opened.len()),
            row.opened,
            "{}: open",
            row.name
        );
    }
}

#[test]
fn a_jump_for_a_session_it_does_not_know_is_refused() {
    let row = rows().remove(0);
    let world = world(&row);
    assert_eq!(jump(&world.app, "gone"), Err("No such session".into()));
    assert_eq!(args(&world.ps), Vec::<Vec<String>>::new());
}

/// Every program the switchboard starts, in every case of the jump, of Open in editor and of Send's guard and send, is
/// on its list (`open`, `xdg-open`, `ps`, Herdr's command, `hc` and the editors' tools), and none is a shell: the fakes
/// on its `PATH` and in its app bundles record each start. In its source, every program is built in one place, and no
/// shell is named.
// @law: switchboard-runs-fixed-programs
#[test]
fn the_switchboard_starts_only_its_listed_programs_and_never_a_shell() {
    for row in rows() {
        let world = world(&row);
        jump(&world.app, "s1").ok();
        opened(&world.open, row.opened.len());
        for shell in SHELLS {
            assert_eq!(
                args(&world.bin.join(shell)),
                Vec::<Vec<String>>::new(),
                "{}: {shell} was started",
                row.name
            );
        }
        let listed = [&world.open, &world.ps, &world.herdr];
        for entry in fs::read_dir(&world.bin).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none() && !listed.contains(&&path) {
                assert!(
                    calls(&path).is_empty(),
                    "{}: {} was started",
                    row.name,
                    path.display()
                );
            }
        }
    }

    for row in editor_rows() {
        let world = editor_world(&row);
        called(&world.app, "open_in_editor", world.filled(&row.ask)).ok();
        world.started(row.started.len());
        for shell in SHELLS {
            assert_eq!(
                args(&world.bin.join(shell)),
                Vec::<Vec<String>>::new(),
                "{}: {shell} was started",
                row.name
            );
        }
        let editors = ["open", "xdg-open", "ps", "zed", "cursor", "code"];
        for entry in fs::read_dir(&world.bin).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if path.extension().is_none() && !editors.contains(&name) {
                assert!(calls(&path).is_empty(), "{}: {name} was started", row.name);
            }
        }
    }

    for row in send_rows() {
        let world = send_world(&row);
        called(&world.app, "send_guard", json!({ "session": "s1" })).ok();
        called(
            &world.app,
            "send",
            json!({ "session": "s1", "text": "Q1: (b)" }),
        )
        .ok();
        for entry in fs::read_dir(&world.bin).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none() && path != world.hc {
                assert!(
                    calls(&path).is_empty(),
                    "{}: {} was started",
                    row.name,
                    path.display()
                );
            }
        }
    }

    let source = include_str!("../src/switchboard.rs");
    let code = &source[..source.find("#[cfg(test)]").unwrap_or(source.len())];
    assert_eq!(
        code.matches("Command::new(").count(),
        1,
        "every program is built by `command`, from the switchboard's list"
    );
    for shell in ["\"sh\"", "\"bash\"", "\"zsh\"", "/bin/sh", "\"-c\""] {
        assert!(!code.contains(shell), "the switchboard names {shell}");
    }
}

// Open in editor (ticket #882): a file of a saved project's checkout, in the editor `openFilesIn` picks. The project is
// a real repository with a worktree on `feature`, and the editors' tools are fakes on `PATH` or in app bundles under
// the test's own `Applications`.

/// Where a row has an editor.
#[derive(Clone, Copy)]
enum At {
    /// Its tool by name on `PATH`.
    Path(&'static str),
    /// Its tool at this path under `Applications`, the app installed.
    Bundle(&'static str),
    /// Only its app, with no tool in it: this folder under `Applications`.
    App(&'static str),
    /// Linux: its app's desktop file, under `Applications`.
    Desktop(&'static str),
}

const ZED: &str = "Zed.app/Contents/MacOS/cli";
const CURSOR: &str = "Cursor.app/Contents/Resources/app/bin/cursor";
const VSCODE: &str = "Visual Studio Code.app/Contents/Resources/app/bin/code";
const RUSTROVER: &str = "RustRover.app/Contents/MacOS/rustrover";
const GOLAND: &str = "GoLand.app/Contents/MacOS/goland";

/// One case of `open_in_editor`: the platform, what `ps` lists, where editors are, the setting, what the page asks,
/// and what it answers and starts: each started fake by its path in the world, with its arguments. `{main}`, `{wt}`,
/// `{other}`, `{dir}` and `{b}` stand for the main checkout, the worktree, another repository, the world's folder and
/// the worktree's commit.
struct EditorRow {
    name: &'static str,
    platform: Platform,
    ps: &'static str,
    have: Vec<At>,
    setting: &'static str,
    ask: Value,
    reply: Result<&'static str, &'static str>,
    started: Vec<(&'static str, Vec<&'static str>)>,
}

/// `ps -axo comm` with nothing but the system running.
const NOTHING: &str = "/sbin/launchd\n/usr/libexec/logd\n";

const NO_EDITOR: &str = "No editor found: choose one in Settings, Open files in";

#[allow(
    clippy::too_many_lines,
    reason = "one row per case: the table reads as one"
)]
fn editor_rows() -> Vec<EditorRow> {
    let ask = || json!({ "project": "{main}", "path": "src/a.rs", "line": 3 });
    let with = |extra: Value| {
        let mut ask = ask();
        for (k, v) in extra.as_object().unwrap() {
            ask[k] = v.clone();
        }
        ask
    };
    let row = |name, have, reply, started| EditorRow {
        name,
        platform: Platform::Mac,
        ps: NOTHING,
        have,
        setting: "auto",
        ask: ask(),
        reply,
        started,
    };
    let zed = |file| vec![("Applications/Zed.app/Contents/MacOS/cli", vec![file])];
    vec![
        EditorRow {
            ps: "/sbin/launchd\n/Applications/Cursor.app/Contents/MacOS/Cursor\n",
            ..row(
                "auto: the running editor whose tool runs",
                vec![At::Bundle(ZED), At::Bundle(CURSOR)],
                Ok("main"),
                vec![(
                    "Applications/Cursor.app/Contents/Resources/app/bin/cursor",
                    vec!["-g", "{main}/src/a.rs:3"],
                )],
            )
        },
        EditorRow {
            ps: "/sbin/launchd\n/Applications/Zed.app/Contents/MacOS/zed\n",
            ..row(
                "auto skips a running editor with no tool",
                vec![At::App("Zed.app"), At::Bundle(VSCODE)],
                Ok("main"),
                vec![(
                    "Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
                    vec!["-g", "{main}/src/a.rs:3"],
                )],
            )
        },
        row(
            "auto with none running: the first runnable, on PATH",
            vec![At::Bundle(RUSTROVER), At::Path("code")],
            Ok("main"),
            vec![("bin/code", vec!["-g", "{main}/src/a.rs:3"])],
        ),
        row(
            "auto with no tool: the URL scheme of an installed app",
            vec![At::App("Zed.app")],
            Ok("main"),
            vec![("bin/open", vec!["zed://file{main}/src/a.rs:3"])],
        ),
        EditorRow {
            ask: with(json!({ "path": "docs/a b.md", "line": null })),
            ..row(
                "the URL scheme with no line, its path encoded",
                vec![At::App("Visual Studio Code.app")],
                Ok("main"),
                vec![("bin/open", vec!["vscode://file{main}/docs/a%20b.md"])],
            )
        },
        row("no editor: the reason", vec![], Err(NO_EDITOR), vec![]),
        EditorRow {
            setting: "vscode",
            ps: "/Applications/Zed.app/Contents/MacOS/zed\n",
            ..row(
                "a forced setting uses that editor, though another runs",
                vec![At::Bundle(ZED), At::Bundle(VSCODE)],
                Ok("main"),
                vec![(
                    "Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
                    vec!["-g", "{main}/src/a.rs:3"],
                )],
            )
        },
        EditorRow {
            setting: "jetbrains",
            ..row(
                "a forced editor that isn't there: the reason",
                vec![At::Bundle(ZED)],
                Err("JetBrains IDE wasn't found: choose another in Settings, Open files in"),
                vec![],
            )
        },
        row(
            "Zed: the file and its line",
            vec![At::Bundle(ZED)],
            Ok("main"),
            zed("{main}/src/a.rs:3"),
        ),
        EditorRow {
            ask: with(json!({ "line": null })),
            ..row(
                "with no line, the file alone",
                vec![At::Bundle(ZED)],
                Ok("main"),
                zed("{main}/src/a.rs"),
            )
        },
        EditorRow {
            ps: "/Applications/RustRover.app/Contents/MacOS/rustrover\n",
            ..row(
                "JetBrains: the running IDE's launcher, the line before the file",
                vec![At::Bundle(GOLAND), At::Bundle(RUSTROVER)],
                Ok("main"),
                vec![(
                    "Applications/RustRover.app/Contents/MacOS/rustrover",
                    vec!["--line", "3", "{main}/src/a.rs"],
                )],
            )
        },
        EditorRow {
            setting: "jetbrains",
            ..row(
                "JetBrains: every IDE a terminal can be in, DataGrip and DataSpell too",
                vec![At::Bundle("DataSpell.app/Contents/MacOS/dataspell")],
                Ok("main"),
                vec![(
                    "Applications/DataSpell.app/Contents/MacOS/dataspell",
                    vec!["--line", "3", "{main}/src/a.rs"],
                )],
            )
        },
        EditorRow {
            ask: with(json!({ "root": "{wt}" })),
            ..row(
                "a worktree root is accepted",
                vec![At::Bundle(ZED)],
                Ok("worktree"),
                zed("{wt}/src/a.rs:3"),
            )
        },
        EditorRow {
            ask: with(json!({ "root": "{other}" })),
            ..row(
                "a foreign root is refused",
                vec![At::Bundle(ZED)],
                Err("That folder isn't one of the project's checkouts"),
                vec![],
            )
        },
        EditorRow {
            ask: with(json!({ "project": "{other}" })),
            ..row(
                "a project that isn't saved is refused",
                vec![At::Bundle(ZED)],
                Err("That project isn't saved"),
                vec![],
            )
        },
        EditorRow {
            ask: with(json!({ "project": r"c:\PLOTKEEPER-TEST\Gone" })),
            ..row(
                "a saved drive-letter project is recognized even when its folder is gone",
                vec![],
                Err("The project's folder isn't there"),
                vec![],
            )
        },
        EditorRow {
            ask: with(json!({ "head": { "branch": "feature", "commit": "0000000" } })),
            ..row(
                "head by branch: the worktree on it",
                vec![At::Bundle(ZED)],
                Ok("worktree"),
                zed("{wt}/src/a.rs:3"),
            )
        },
        EditorRow {
            ask: with(json!({ "head": { "branch": "not-here", "commit": "{b}" } })),
            ..row(
                "head by commit: the worktree at it",
                vec![At::Bundle(ZED)],
                Ok("worktree"),
                zed("{wt}/src/a.rs:3"),
            )
        },
        EditorRow {
            ask: with(json!({ "head": { "branch": "main", "commit": "0000000" } })),
            ..row(
                "head on the main checkout's branch: the main checkout, at the PR's head",
                vec![At::Bundle(ZED)],
                Ok("head"),
                zed("{main}/src/a.rs:3"),
            )
        },
        EditorRow {
            ask: with(json!({ "head": { "branch": "not-here", "commit": "0000000" } })),
            ..row(
                "head with no worktree: the main checkout, and the reply says so",
                vec![At::Bundle(ZED)],
                Ok("main"),
                zed("{main}/src/a.rs:3"),
            )
        },
        EditorRow {
            ask: with(json!({ "path": "link.rs" })),
            ..row(
                "a path leaving the root through a symlink is refused",
                vec![At::Bundle(ZED)],
                Err("That file is outside its checkout"),
                vec![],
            )
        },
        EditorRow {
            ask: with(json!({ "path": "../outside.rs" })),
            ..row(
                "a path leaving the root through .. is refused",
                vec![At::Bundle(ZED)],
                Err("That file is outside its checkout"),
                vec![],
            )
        },
        EditorRow {
            ask: with(json!({ "path": "src" })),
            ..row(
                "a folder is refused",
                vec![At::Bundle(ZED)],
                Err("That is a folder, not a file"),
                vec![],
            )
        },
        EditorRow {
            ask: with(json!({ "path": "nope.rs" })),
            ..row(
                "a missing file is refused",
                vec![At::Bundle(ZED)],
                Err("That file isn't there"),
                vec![],
            )
        },
        EditorRow {
            platform: Platform::Linux,
            ps: "systemd\ncode\n",
            ..row(
                "Linux: the running editor's tool on PATH",
                vec![At::Path("zed"), At::Path("code")],
                Ok("main"),
                vec![("bin/code", vec!["-g", "{main}/src/a.rs:3"])],
            )
        },
        EditorRow {
            platform: Platform::Linux,
            ..row(
                "Linux: an app bundle's tool doesn't count, the desktop file's URL scheme through xdg-open",
                vec![At::Bundle(ZED), At::Desktop("code.desktop")],
                Ok("main"),
                vec![("bin/xdg-open", vec!["vscode://file{main}/src/a.rs:3"])],
            )
        },
        EditorRow {
            platform: Platform::Linux,
            ..row(
                "Linux: no editor, the reason",
                vec![At::App("Zed.app")],
                Err(NO_EDITOR),
                vec![],
            )
        },
    ]
}

/// An editor row's world: the project's checkouts, the fakes, and the app.
struct EditorWorld {
    _dir: tempfile::TempDir,
    /// The world's folder, as `canonicalize` spells it.
    real: PathBuf,
    bin: PathBuf,
    /// Every fake but `ps`.
    fakes: Vec<PathBuf>,
    /// What the placeholders stand for.
    names: Vec<(&'static str, String)>,
    app: Arc<App>,
}

fn editor_world(row: &EditorRow) -> EditorWorld {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap();
    let main = studio_test_support::repo_in(&real, "main");
    fs::create_dir_all(main.join("src")).unwrap();
    fs::create_dir_all(main.join("docs")).unwrap();
    fs::write(main.join("src/a.rs"), "one\ntwo\nthree\n").unwrap();
    fs::write(main.join("docs/a b.md"), "# A\n").unwrap();
    fs::write(real.join("outside.rs"), "outside\n").unwrap();
    std::os::unix::fs::symlink(real.join("outside.rs"), main.join("link.rs")).unwrap();
    studio_test_support::git(&main, &["add", "-A"]);
    studio_test_support::git(&main, &["commit", "-q", "-m", "Files"]);
    studio_test_support::git(&main, &["worktree", "add", "-q", "-b", "feature", "../wt"]);
    let wt = real.join("wt");
    fs::write(wt.join("src/a.rs"), "one\n2\nthree\n").unwrap();
    studio_test_support::git(&wt, &["commit", "-q", "-am", "Two"]);
    let b = studio_test_support::git(&wt, &["rev-parse", "HEAD"]);
    let other = studio_test_support::repo_in(&real, "other");

    let bin = real.join("bin");
    let applications = real.join("Applications");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&applications).unwrap();
    let mut fakes = vec![
        fake(&bin, "open", &says("", 0)),
        fake(&bin, "xdg-open", &says("", 0)),
    ];
    fake(&bin, "ps", &says(row.ps, 0));
    for shell in SHELLS {
        fakes.push(fake(&bin, shell, &says("", 0)));
    }
    for at in &row.have {
        match *at {
            At::Path(name) => fakes.push(fake(&bin, name, &says("", 0))),
            At::Bundle(path) => {
                let file = applications.join(path);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                let name = file.file_name().unwrap().to_str().unwrap().to_string();
                fakes.push(fake(file.parent().unwrap(), &name, &says("", 0)));
            }
            At::App(folder) => fs::create_dir_all(applications.join(folder)).unwrap(),
            At::Desktop(file) => fs::write(applications.join(file), "[Desktop Entry]\n").unwrap(),
        }
    }

    let log = real.join("events.jsonl");
    let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
    let mut app = App::open_with(
        &log,
        cards,
        notes,
        Arc::new(FakeWriter),
        Arc::new(NoEffects),
    )
    .unwrap();
    let saved = real.join("projects.json");
    fs::write(&saved, r#"["C:/plotkeeper-test/gone"]"#).unwrap();
    app.projects = studio_server::projects::Projects::at(saved);
    app.projects.register(main.to_str().unwrap()).unwrap();
    app.switchboard = Switchboard {
        platform: row.platform,
        path: vec![bin.clone()],
        applications: vec![applications],
        send_deadline: Duration::from_secs(65),
        ..Switchboard::here()
    };
    let app = Arc::new(app);
    set_open_files_in(&app, row.setting).unwrap();
    let names = vec![
        ("{main}", main.display().to_string()),
        ("{wt}", wt.display().to_string()),
        ("{other}", other.display().to_string()),
        ("{dir}", real.display().to_string()),
        ("{b}", b),
    ];
    EditorWorld {
        _dir: dir,
        real,
        bin,
        fakes,
        names,
        app,
    }
}

impl EditorWorld {
    /// `text` with each placeholder filled in.
    fn fill(&self, text: &str) -> String {
        (self.names.iter()).fold(text.to_string(), |text, (name, is)| text.replace(name, is))
    }

    /// `ask` with each string's placeholders filled in.
    fn filled(&self, ask: &Value) -> Value {
        match ask {
            Value::String(s) => Value::String(self.fill(s)),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.filled(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// Each fake's calls, by its path in the world, once `want` calls have arrived in all, and a moment more for one
    /// that should not: the editors start detached, so the reply comes before they record.
    fn started(&self, want: usize) -> Vec<(String, Vec<String>)> {
        let seen = || -> Vec<(String, Vec<String>)> {
            (self.fakes.iter())
                .flat_map(|fake| {
                    let at = fake.strip_prefix(&self.real).unwrap().display().to_string();
                    args(fake).into_iter().map(move |args| (at.clone(), args))
                })
                .collect()
        };
        let end = Instant::now() + Duration::from_secs(10);
        while seen().len() < want && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(200));
        seen()
    }
}

/// What a command answered: its reply or its reason.
fn called(app: &Arc<App>, name: &str, args: Value) -> Result<Value, String> {
    match api::call(app, &NoPage, name, args) {
        Ok(reply) => Ok(reply),
        Err(Failure::Failed(why)) => Err(why),
        Err(other) => panic!("{name} failed with {other:?}"),
    }
}

/// Saves `openFilesIn` as the page would: over the settings text it last read.
fn set_open_files_in(app: &Arc<App>, value: &str) -> Result<Value, String> {
    let read = called(app, "settings_files", Value::Null)?;
    called(
        app,
        "set_open_files_in",
        json!({ "value": value, "expected": read["settings"] }),
    )
}

#[test]
fn open_in_editor_opens_a_checkouts_file_in_the_editor_it_picks() {
    for row in editor_rows() {
        let world = editor_world(&row);
        let reply = called(&world.app, "open_in_editor", world.filled(&row.ask));
        let want: Result<Value, String> = row.reply.map(|r| json!(r)).map_err(String::from);
        assert_eq!(reply, want, "{}", row.name);
        let started: Vec<(String, Vec<String>)> = (row.started.iter())
            .map(|(at, args)| (at.to_string(), args.iter().map(|a| world.fill(a)).collect()))
            .collect();
        assert_eq!(
            world.started(started.len()),
            started,
            "{}: started",
            row.name
        );
    }
}

/// The editor's tool starts detached: the reply comes while the editor still runs.
#[test]
fn an_editors_tool_starts_detached() {
    let row = editor_rows().remove(8);
    let world = editor_world(&row);
    let cli = world.real.join("Applications").join(ZED);
    fake(
        cli.parent().unwrap(),
        "cli",
        &Behaviour {
            wait: Duration::from_secs(30),
            ..says("", 0)
        },
    );
    let asked = Instant::now();
    let reply = called(&world.app, "open_in_editor", world.filled(&row.ask));
    assert_eq!(reply, Ok(json!("main")));
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "the reply waited on the editor"
    );
    assert_eq!(world.started(1).len(), 1);
}

#[test]
fn set_open_files_in_saves_the_setting_the_switchboard_reads_and_refuses_a_stale_read() {
    // Cursor runs, so `auto` would pick it.
    let row = editor_rows().remove(0);
    let world = editor_world(&row);
    let saved = set_open_files_in(&world.app, "zed").unwrap();
    assert!(
        saved.as_str().unwrap().contains(r#""openFilesIn": "zed""#),
        "{saved}"
    );
    let read = called(&world.app, "settings_files", Value::Null).unwrap();
    assert_eq!(read["settings"], saved);
    let reply = called(&world.app, "open_in_editor", world.filled(&row.ask));
    assert_eq!(reply, Ok(json!("main")));
    let zed = "Applications/Zed.app/Contents/MacOS/cli".to_string();
    assert_eq!(
        world.started(1),
        vec![(zed, vec![world.fill("{main}/src/a.rs:3")])]
    );

    let stale = called(
        &world.app,
        "set_open_files_in",
        json!({ "value": "cursor", "expected": "{}" }),
    );
    assert!(
        stale
            .unwrap_err()
            .contains("changed since the page read it")
    );
    let bad = api::call(
        &world.app,
        &NoPage,
        "set_open_files_in",
        json!({ "value": "emacs", "expected": saved }),
    );
    assert!(matches!(bad, Err(Failure::Bad(_))), "{bad:?}");
}

// Send (spec #967, "Delivery (the switchboard)"; ticket #975): a reply typed into a session that runs directly in
// Herdr.app with herdr-core's `hc`, behind the guard. `hc` is a fake on the switchboard's `PATH` that answers every call
// with the row's `hc get --json`, so each row's calls show whether a send was started.

/// The session's Herdr terminal and its agent's pid, as the hook records them, in every Send row that has them.
const HC_TERMINAL: &str = "t12p";
const AGENT_PID: u32 = 54_340;

/// What `hc get <t> --json` prints: the terminal's foreground process, and its status, `null` when hc recognises no
/// agent there.
fn hc_get(foreground: u32, status: Option<(&str, &str)>) -> Behaviour {
    let status = status.map(|(app, state)| json!({ "app": app, "state": state }));
    says(
        &json!({
            "address": HC_TERMINAL,
            "foreground": { "name": "claude", "pid": foreground, "argv": ["claude"] },
            "status": status,
        })
        .to_string(),
        0,
    )
}

/// One case of the guard: the session as the hook recorded it, what `hc` does (none: it isn't installed), whether the
/// guard gets as far as asking `hc`, and its reason to refuse, if any.
struct SendRow {
    name: &'static str,
    terminal: Value,
    pid: Option<u32>,
    hc: Option<Behaviour>,
    asks: bool,
    refused: Option<&'static str>,
}

fn send_rows() -> Vec<SendRow> {
    let direct =
        || json!({ "bundle": "dev.herdr.app", "program": "ghostty", "herdr": HC_TERMINAL });
    let row = |name, hc: Behaviour, refused| SendRow {
        name,
        terminal: direct(),
        pid: Some(AGENT_PID),
        hc: Some(hc),
        asks: true,
        refused,
    };
    let at_rest = || hc_get(AGENT_PID, Some(("claude-code", "done")));
    vec![
        row("a direct session whose turn is done", at_rest(), None),
        row(
            "a direct session that is idle",
            hc_get(AGENT_PID, Some(("claude-code", "idle"))),
            None,
        ),
        row(
            "nested in tmux: the terminal's foreground is tmux, no agent recognised",
            hc_get(78_548, None),
            Some("That terminal's foreground isn't this session's agent"),
        ),
        row(
            "another claude in the terminal's foreground",
            hc_get(67_371, Some(("claude-code", "idle"))),
            Some("That terminal's foreground isn't this session's agent"),
        ),
        row(
            "an app that isn't Claude Code",
            hc_get(AGENT_PID, Some(("codex", "idle"))),
            Some("Herdr doesn't see Claude Code in that terminal"),
        ),
        row(
            "busy",
            hc_get(AGENT_PID, Some(("claude-code", "working"))),
            Some("The agent is busy"),
        ),
        row(
            "blocked on a dialog",
            hc_get(AGENT_PID, Some(("claude-code", "blocked"))),
            Some("The agent is blocked on a dialog"),
        ),
        row(
            "the terminal has gone",
            says(
                r#"{"error":{"kind":"not_found","message":"no terminal \"t12p\""}}"#,
                3,
            ),
            Some("That terminal has closed"),
        ),
        SendRow {
            terminal: json!({ "bundle": "com.mitchellh.ghostty", "program": "ghostty" }),
            asks: false,
            ..row(
                "no Herdr id: another terminal",
                at_rest(),
                Some("This session doesn't run in Herdr.app"),
            )
        },
        SendRow {
            terminal: Value::Null,
            asks: false,
            ..row(
                "no terminal recorded",
                at_rest(),
                Some("This session doesn't run in Herdr.app"),
            )
        },
        SendRow {
            pid: None,
            asks: false,
            ..row(
                "no agent pid recorded",
                at_rest(),
                Some("plotkeeper doesn't know this session's agent process"),
            )
        },
        SendRow {
            hc: None,
            asks: false,
            ..row("hc isn't installed", at_rest(), Some("`hc` wasn't found"))
        },
    ]
}

/// A Send row's world: `hc` and the shells as fakes in `bin`, the switchboard's whole `PATH`, and session `s1` as the
/// row records it.
struct SendWorld {
    _dir: tempfile::TempDir,
    bin: PathBuf,
    hc: PathBuf,
    app: Arc<App>,
}

fn send_world(row: &SendRow) -> SendWorld {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let hc = match &row.hc {
        Some(hc) => fake(&bin, "hc", hc),
        None => bin.join("hc"),
    };
    for shell in SHELLS {
        fake(&bin, shell, &says("", 0));
    }
    let log = dir.path().join("events.jsonl");
    let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
    let mut app = App::open_with(
        &log,
        cards,
        notes,
        Arc::new(FakeWriter),
        Arc::new(NoEffects),
    )
    .unwrap();
    app.switchboard = Switchboard {
        platform: Platform::Mac,
        path: vec![bin.clone()],
        applications: vec![dir.path().join("Applications")],
        send_deadline: Duration::from_secs(65),
        ..Switchboard::here()
    };
    let mut line = json!({
        "session_id": "s1", "prompt_id": "p", "cwd": "/nowhere", "hook_event_name": "UserPromptSubmit",
        "prompt": "Hello", "studio_received_ms": 1_793_261_100_000_u64,
    });
    if !row.terminal.is_null() {
        line["studio_terminal"] = row.terminal.clone();
    }
    if let Some(pid) = row.pid {
        line["studio_pid"] = json!(pid);
    }
    app.core().replay(&line.to_string());
    SendWorld {
        _dir: dir,
        bin,
        hc,
        app: Arc::new(app),
    }
}

/// The guard passes a session that runs directly in Herdr.app with Claude Code at rest in its terminal's foreground,
/// and refuses every other with a one-line reason; it asks `hc` only once the session has a Herdr id and an agent pid.
// @law: switchboard-runs-fixed-programs
#[test]
fn the_send_guard_passes_a_direct_claude_code_session_at_rest_and_refuses_the_rest() {
    for row in send_rows() {
        let world = send_world(&row);
        let verdict = called(&world.app, "send_guard", json!({ "session": "s1" }));
        let want = json!({ "passes": row.refused.is_none(), "reason": row.refused });
        assert_eq!(verdict, Ok(want), "{}", row.name);
        let get = vec![vec!["get".to_string(), HC_TERMINAL.into(), "--json".into()]];
        assert_eq!(
            args(&world.hc),
            if row.asks { get } else { Vec::new() },
            "{}: hc",
            row.name
        );
    }
}

/// A send runs the guard first: past it, `hc send` types the reply into the session's terminal; refused, it answers the
/// guard's reason and starts no `hc send`.
// @law: switchboard-runs-fixed-programs
#[test]
fn a_send_types_the_reply_only_past_the_guard() {
    for row in send_rows() {
        let world = send_world(&row);
        let sent = called(
            &world.app,
            "send",
            json!({ "session": "s1", "text": "Q1: (b)" }),
        );
        let want = match row.refused {
            None => Ok(Value::Null),
            Some(reason) => Err(reason.to_string()),
        };
        assert_eq!(sent, want, "{}", row.name);
        let sends: Vec<Vec<String>> = (args(&world.hc).into_iter())
            .filter(|call| call.first().is_some_and(|c| c == "send"))
            .collect();
        let typed = vec![vec![
            "send".to_string(),
            HC_TERMINAL.into(),
            "--".into(),
            "Q1: (b)".into(),
        ]];
        assert_eq!(
            sends,
            if row.refused.is_none() {
                typed
            } else {
                Vec::new()
            },
            "{}: hc send",
            row.name
        );
    }
}

/// A reply holding double and single quotes, a backslash, newlines and a leading dash reaches `hc` as one argument,
/// byte for byte: no shell reads it.
// @law: switchboard-runs-fixed-programs
#[test]
fn a_reply_reaches_hc_send_as_one_argument_byte_for_byte() {
    let world = send_world(&send_rows().remove(0));
    let text = "-- Q1: \"(b)\", it's C:\\\\work\\n\nQ2: $(rm -rf ~) `x`\r\n\n  last line ";
    let sent = called(&world.app, "send", json!({ "session": "s1", "text": text }));
    assert_eq!(sent, Ok(Value::Null));
    assert_eq!(
        args(&world.hc).pop(),
        Some(vec![
            "send".to_string(),
            HC_TERMINAL.into(),
            "--".into(),
            text.into()
        ])
    );
}

/// An `hc send` that runs past its deadline, as one waiting on a draft Daniel never finishes would, is a failed send.
// @law: switchboard-runs-fixed-programs
#[test]
fn an_hc_send_past_its_deadline_is_a_failed_send() {
    let mut row = send_rows().remove(0);
    row.hc = row.hc.map(|hc| Behaviour {
        wait: Duration::from_millis(1500),
        ..hc
    });
    let mut world = send_world(&row);
    Arc::get_mut(&mut world.app)
        .unwrap()
        .switchboard
        .send_deadline = Duration::from_millis(300);
    let sent = called(
        &world.app,
        "send",
        json!({ "session": "s1", "text": "Q1: (b)" }),
    );
    assert_eq!(
        sent,
        Err("Herdr didn't take the reply: ran past 300ms".to_string())
    );
}

// Round send (spec #967, "Rounds and replies"; ticket #976): the form's reply sent with `send`, and the round recorded.

/// The turn of the round `open_round` keeps.
const ROUND_TURN: &str = "s1@1793261200000";

/// Keeps an open round of session `s1` in `app`'s store: Q6 with two options, then a question with no label.
fn open_round(app: &App) {
    let question = |label: Option<&str>, text: &str, options: &[&str]| RoundQuestion {
        label: label.map(Into::into),
        question: text.into(),
        recommendation: None,
        recommended: None,
        options: (options.iter())
            .map(|name| RoundOption {
                name: (*name).into(),
                hint: String::new(),
                quote: String::new(),
                ..RoundOption::default()
            })
            .collect(),
        terminal: false,
        dropped: 0,
        ..RoundQuestion::default()
    };
    let round = Round {
        session_id: "s1".into(),
        turn: ROUND_TURN.into(),
        status: RoundStatus::Open,
        questions: vec![
            question(Some("Q6"), "Now or later?", &["Now", "Later"]),
            question(None, "Anything else?", &[]),
        ],
        accept_all: true,
        answer: None,
        copied: None,
        copied_form: None,
        added_at: 1_793_261_200_000,
        joined: false,
    };
    app.cards().put_round(round).unwrap();
}

/// The form's answers `round_send` is given: Later, and Daniel's own words with a quote and a newline.
fn sent_form() -> Value {
    json!({ "session": "s1", "turn": ROUND_TURN, "note": null, "picks": [
        { "kind": "option", "option": 1 },
        { "kind": "own", "text": "Keep \"it\",\nas is." },
    ]})
}

/// Send records the round answered by the form the moment `hc send` succeeds; a refused or failed send leaves it open,
/// with nothing copied.
// @law: switchboard-runs-fixed-programs
#[test]
fn a_round_send_records_the_round_answered_by_the_form_only_when_the_send_succeeds() {
    for row in send_rows().into_iter().filter(|r| r.hc.is_some()) {
        let world = send_world(&row);
        open_round(&world.app);

        let sent = called(&world.app, "round_send", sent_form());

        let reply = "Q6: Later\n2. Keep \"it\",\nas is.";
        let sends: Vec<Vec<String>> = (args(&world.hc).into_iter())
            .filter(|call| call.first().is_some_and(|c| c == "send"))
            .collect();
        let round = world.app.cards().rounds("s1")[0].clone();
        match row.refused {
            None => {
                assert_eq!(sent, Ok(Value::Null), "{}", row.name);
                let typed = ["send", HC_TERMINAL, "--", reply]
                    .map(String::from)
                    .to_vec();
                assert_eq!(sends, [typed], "{}", row.name);
                assert_eq!(round.status, RoundStatus::Answered, "{}", row.name);
                let answer = round.answer.expect("an answer");
                assert_eq!(answer.source, AnswerSource::Form, "{}", row.name);
                let own = Pick::Own {
                    text: "Keep \"it\",\nas is.".into(),
                };
                assert_eq!(answer.picks, [Pick::Option { option: 1 }, own]);
            }
            Some(reason) => {
                assert_eq!(sent, Err(reason.to_string()), "{}", row.name);
                assert_eq!(sends, Vec::<Vec<String>>::new(), "{}", row.name);
                assert_eq!(round.status, RoundStatus::Open, "{}", row.name);
                assert_eq!((round.answer, round.copied), (None, None), "{}", row.name);
            }
        }
    }
}

/// A failed send puts back only what the send itself set: a Copy & Jump made while `hc send` waited keeps its reply, so the
/// prompt it is pasted into records the form's answers.
// @law: switchboard-runs-fixed-programs
#[test]
fn a_failed_round_send_keeps_a_copy_made_while_it_waited() {
    let mut row = send_rows().remove(0);
    row.hc = row.hc.map(|hc| Behaviour {
        wait: Duration::from_millis(1500),
        ..hc
    });
    let mut world = send_world(&row);
    Arc::get_mut(&mut world.app)
        .unwrap()
        .switchboard
        .send_deadline = Duration::from_millis(300);
    open_round(&world.app);

    let app = world.app.clone();
    let sending = std::thread::spawn(move || called(&app, "round_send", sent_form()));
    // The send keeps its reply as copied at once, then waits on the guard's `hc get`.
    std::thread::sleep(Duration::from_millis(500));
    let copy = json!({ "session": "s1", "turn": ROUND_TURN, "note": null, "picks": [{ "kind": "option", "option": 0 }] });
    assert_eq!(
        called(&world.app, "round_copied", copy),
        Ok(json!("Q6: Now"))
    );
    let sent = sending.join().unwrap();

    assert_eq!(
        sent,
        Err("Herdr didn't take the reply: ran past 300ms".to_string())
    );
    let round = world.app.cards().rounds("s1")[0].clone();
    assert_eq!(round.status, RoundStatus::Open);
    assert_eq!(round.copied.as_deref(), Some("Q6: Now"));
    let form = round.copied_form.expect("the copy's form");
    assert_eq!(form.picks, [Pick::Option { option: 0 }]);
}

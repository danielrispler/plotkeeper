//! The switchboard through the page's commands (spec #873, "The switchboard (server)"; ticket #880): `jump` brings a
//! session's terminal to the front with fixed programs only. `open`, `ps` and Herdr's `herdr-app` are Rust fakes from
//! `test-support`, on the switchboard's own `PATH`, so no test starts the real ones.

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

/// Every program the switchboard starts, in every case of the jump, is on its list, and none is a shell: the fakes on
/// its `PATH` record each start. In its source, every program is built in one place, and no shell is named.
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

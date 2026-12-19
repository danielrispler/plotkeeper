//! A recorded log through the server with a fake writer (danielrispler/plotkeeper#328): a replay changes no stored summary, and a
//! writer failure reaches the page with what to do. Cards are retired (danielrispler/plotkeeper#348): a start writes none.

mod isolated_home;
use serde_json::json;
use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use studio_server::{App, Follower, Sink};
use studio_test_support::{Behaviour, fake, git};
use studio_understanding::{CardStore, ClaudeWriter, Effects, FakeWriter, RiskNotes};

/// agy wrote outside its folder with the writer's own flags (#1254), so it is refused on every platform.
const AGY_REFUSED: &str = "agy is refused, as it can write files; pick another writer in Settings";

struct NoEffects;

impl Effects for NoEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
}

#[derive(Default)]
struct Heard(Mutex<Vec<(String, serde_json::Value)>>);

impl Sink for Heard {
    fn emit(&self, name: &str, payload: serde_json::Value) {
        self.0.lock().unwrap().push((name.into(), payload));
    }
    fn focused(&self) -> bool {
        false
    }
    fn replayed(&self) {}
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn app_with(log: &Path, writer: studio_understanding::Writer) -> (Arc<App>, Arc<Heard>) {
    isolated_home::set();
    let cards = Arc::new(Mutex::new(CardStore::open_beside(log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(log).unwrap()));
    let app = App::open_with(log, cards, notes, writer, Arc::new(NoEffects)).unwrap();
    let heard = Arc::new(Heard::default());
    app.events.set(heard.clone());
    (Arc::new(app), heard)
}

/// A repository whose one turn, with the trees the hook records, adds two logic files; its log has the turn ending at `ended`.
fn log_with_turn(dir: &Path, ended: u64) -> std::path::PathBuf {
    let repo = dir.join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("lib.rs"), "fn a() {}\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "Start"]);
    let (root, start) = studio_hook::record_tree(&repo).expect("a tree");
    for path in ["a.rs", "b.rs"] {
        fs::write(repo.join(path), "let v0 = 0;\nlet v1 = 1;\nlet v2 = 2;\n").unwrap();
    }
    let (_, end) = studio_hook::record_tree(&repo).expect("a tree");
    let line = |name: &str, at: u64, extra: serde_json::Value| {
        let mut line = json!({"session_id": "s1", "prompt_id": "p1", "hook_event_name": name,
            "cwd": repo, "studio_received_ms": at, "prompt": "Add two files"});
        line.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        line.to_string()
    };
    let text = [
        line(
            "UserPromptSubmit",
            ended - 2,
            json!({"studio_turn_start": {&root: start}}),
        ),
        line("Stop", ended, json!({"studio_turn_end": {&root: end}})),
    ];
    let log = dir.join("events");
    fs::create_dir_all(&log).unwrap();
    let day = studio_workbench::clock::utc_date(ended);
    fs::write(log.join(format!("{day}.jsonl")), text.join("\n") + "\n").unwrap();
    log
}

// @law: replay-never-rewrites
#[test]
fn replaying_a_log_twice_over_a_store_changes_no_summary_and_writes_no_card() {
    let dir = tempfile::tempdir().unwrap();
    let ended = now() - 60_000;
    let log = log_with_turn(dir.path(), ended);
    let id = format!("s1@{ended}");
    // The first start reads the log; the turn has a summary.
    let (app, _) = app_with(&log, Arc::new(FakeWriter));
    Follower::start(&app, &log).pass();
    {
        let mut store = app.cards();
        let request = studio_core::SummaryRequest {
            session_id: "s1".into(),
            id: id.clone(),
            ..Default::default()
        };
        let summary = serde_json::from_value(json!({"summary": "Added two files"})).unwrap();
        store.add_summary_at(request, summary, ended + 10).unwrap();
    }
    drop(app);
    let summaries = || fs::read(dir.path().join("summaries.json")).unwrap();
    let before = summaries();
    assert!(String::from_utf8_lossy(&before).contains("Added two files"));

    for _ in 0..2 {
        let (app, _) = app_with(&log, Arc::new(FakeWriter));
        Follower::start(&app, &log).pass();
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(app.cards().summaries().len(), 1);
        drop(app);
    }

    assert_eq!(summaries(), before);
    assert!(
        !dir.path().join("cards-v2.json").exists(),
        "a start writes no card"
    );
}

#[test]
fn a_writer_that_is_not_logged_in_shows_what_to_do_on_the_page_and_clears_when_it_works() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("events.jsonl");
    let program = fake(
        dir.path(),
        "claude",
        &Behaviour {
            stdout: "Not logged in. Please run /login".into(),
            code: 1,
            ..Default::default()
        },
    );
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let writer = ClaudeWriter::new(program, dir.path().into())
        .on_availability(move |notice| tx.lock().unwrap().send(notice).unwrap());
    let (app, heard) = app_with(&log, Arc::new(writer));
    studio_server::forward_writer_notices(&app, rx);

    assert!(app.writer.goal(&["hello"]).is_err());
    fake(
        dir.path(),
        "claude",
        &Behaviour {
            stdout: "ok".into(),
            ..Default::default()
        },
    );
    assert!(app.writer.goal(&["hello"]).is_ok());

    let wait = || {
        for _ in 0..100 {
            let events = heard.0.lock().unwrap();
            if events.len() >= 2 {
                return events.clone();
            }
            drop(events);
            std::thread::sleep(Duration::from_millis(50));
        }
        heard.0.lock().unwrap().clone()
    };
    let events = wait();
    assert_eq!(events.len(), 2, "{events:?}");
    let shown = events[0].1.as_str().unwrap();
    assert!(
        events[0].0 == "writer-notice"
            && shown.contains("not logged in")
            && shown.contains("/login"),
        "{shown}"
    );
    assert_eq!(
        events[1],
        ("writer-notice".to_string(), serde_json::Value::Null)
    );
}

struct NoPage;

impl studio_server::api::Page for NoPage {
    fn focus(&self, _: bool) {}
}

#[test]
fn a_page_opened_after_the_notice_asks_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("events.jsonl");
    let (tx, rx) = mpsc::channel();
    let (app, heard) = app_with(&log, Arc::new(FakeWriter));
    studio_server::forward_writer_notices(&app, rx);
    let ask = || studio_server::api::call(&app, &NoPage, "writer_notice", serde_json::Value::Null);
    assert_eq!(ask().unwrap(), serde_json::Value::Null);

    tx.send(Some("Summaries are off: `claude` is not logged in.".into()))
        .unwrap();
    while heard.0.lock().unwrap().is_empty() {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        ask().unwrap(),
        json!("Summaries are off: `claude` is not logged in.")
    );

    tx.send(None).unwrap();
    while heard.0.lock().unwrap().len() < 2 {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(ask().unwrap(), serde_json::Value::Null);
}

// Picking and testing the writer on the page (spec #320, "Writer settings on the page" and "The Test gate").

#[test]
fn a_passed_test_saves_the_choice_and_turns_summaries_on_and_a_failed_one_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("events.jsonl");
    let codex = fake(
        dir.path(),
        "codex",
        &Behaviour {
            stdout:
                r#"{"type":"turn.failed","error":{"message":"unexpected status 401 Unauthorized"}}"#
                    .into(),
            code: 1,
            ..Default::default()
        },
    );
    // An agy that would answer: it is refused all the same.
    let agy = fake(
        dir.path(),
        "agy",
        &Behaviour {
            stdout: r#"{"status":"SUCCESS","response":"ok"}"#.into(),
            ..Default::default()
        },
    );
    let writer = ClaudeWriter::new(dir.path().join("no-claude"), dir.path().into())
        .with_codex(codex, dir.path().into())
        .with_agy(agy, dir.path().into());
    let (app, _) = app_with(&log, Arc::new(writer));
    studio_server::set_summaries_on(&app, false);
    let settings = studio_server::settings::paths().unwrap()[0].clone();
    let test = |writer: &str, model: &str| {
        studio_server::api::call(
            &app,
            &NoPage,
            "test_writer",
            json!({ "writer": writer, "model": model, "effort": "", "expected": null }),
        )
        .unwrap()
    };

    let refused = test("agy", "gemini-4-neon-high");
    assert_eq!(
        (&refused["outcome"], &refused["line"]),
        (&json!("not_installed"), &json!(AGY_REFUSED)),
        "{refused}"
    );
    assert_eq!(refused["settings"], serde_json::Value::Null);
    let failed = test("codex", "gpt-6-luna");
    assert_eq!(failed["outcome"], "not_logged_in", "{failed}");
    assert!(
        failed["line"].as_str().unwrap().contains("`codex login`"),
        "{failed}"
    );
    assert_eq!(failed["settings"], serde_json::Value::Null);
    assert!(!settings.exists(), "a failed Test saves nothing");
    let off = studio_server::api::call(&app, &NoPage, "writers", serde_json::Value::Null).unwrap();
    assert_eq!(off["summaries_on"], false, "{off}");

    fake(
        dir.path(),
        "codex",
        &Behaviour {
            stdout: r#"{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}"#
                .into(),
            ..Default::default()
        },
    );
    let passed = test("codex", "gpt-6-luna");
    assert_eq!(passed["outcome"], "passed", "{passed}");
    let saved = passed["settings"].as_str().unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), saved);
    let saved: serde_json::Value = serde_json::from_str(saved).unwrap();
    assert_eq!(
        saved["summaries"],
        json!({ "writer": "codex", "model": "gpt-6-luna" })
    );
    let on = studio_server::api::call(&app, &NoPage, "writers", serde_json::Value::Null).unwrap();
    assert_eq!(on["summaries_on"], true, "{on}");
    assert_eq!(on["writers"][3]["kind"], "codex", "{on}");
    // The next start reads the gate open.
    let data = settings.parent().unwrap();
    fs::remove_file(&settings).unwrap();
    assert!(studio_server::settings::summaries_open(data));
}

/// Spec #1019, ticket #1024: the behaviour lines' request groups the turns' changed paths by part with the map's placement, here a fake
/// one per worktree. A part keeps each path once and the turns that changed it in order; a path in two parts is in both; a path no part
/// owns is in none.
#[test]
fn the_behaviour_lines_request_groups_paths_by_part_with_the_maps_placement() {
    use studio_understanding::TurnPaths;
    let turn = |turn: usize, root: &str, paths: &[&str]| TurnPaths {
        turn,
        root: root.into(),
        paths: paths.iter().map(|p| (*p).to_string()).collect(),
    };
    let changed = [
        turn(2, "/w/main", &["core/a.rs", "ui/x.ts", "notes.md"]),
        turn(2, "/w/tree", &["core/b.rs"]),
        turn(3, "/w/main", &["core/a.rs", "shared/both.rs"]),
    ];
    // The main checkout's map owns `core/` and `ui/`, the worktree's only `core/`; `shared/` belongs to both core and ui.
    let place = |root: &str, paths: &[String]| {
        let owner = |path: &str| -> Vec<String> {
            let parts: &[&str] = match path.split_once('/').map(|(top, _)| top) {
                Some("core") => &["core"],
                Some("ui") if root == "/w/main" => &["ui"],
                Some("shared") => &["core", "ui"],
                _ => &[],
            };
            parts.iter().map(|p| (*p).to_string()).collect()
        };
        paths.iter().map(|p| (p.clone(), owner(p))).collect()
    };
    let groups = studio_server::part_lines::groups(&changed, place);
    let got: Vec<_> = (groups.iter())
        .map(|g| (g.part.as_str(), g.paths.clone(), g.turns.clone()))
        .collect();
    let strings = |paths: &[&str]| paths.iter().map(|p| (*p).to_string()).collect::<Vec<_>>();
    assert_eq!(
        got,
        [
            (
                "core",
                strings(&["core/a.rs", "core/b.rs", "shared/both.rs"]),
                vec![2, 3]
            ),
            ("ui", strings(&["ui/x.ts", "shared/both.rs"]), vec![2, 3]),
        ]
    );
}

#[test]
fn native_windows_lists_claude_exe_and_codex_and_explains_refusals() {
    use studio_understanding::WriterKind::{
        Agy, Anthropic, Claude, Codex, Copilot, Cursor, OpenAI,
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.as_os_str();
    for (files, claude_found) in [
        (
            &[
                "claude.cmd",
                "agy.exe",
                "codex.cmd",
                "copilot.exe",
                "agent.exe",
            ][..],
            false,
        ),
        (
            &[
                "claude.cmd",
                "claude.exe",
                "agy.exe",
                "codex.exe",
                "copilot.exe",
                "agent.exe",
            ],
            true,
        ),
    ] {
        let writers =
            studio_server::writer_choices(true, &[], Some("http://localhost:11434/v1"), |kind| {
                studio_workbench::windows_path_program_in(
                    kind.program(),
                    root,
                    path,
                    Some(".EXE;.CMD"),
                    |file| {
                        files.iter().any(|name| {
                            file.file_name()
                                .unwrap()
                                .eq_ignore_ascii_case(std::ffi::OsStr::new(name))
                        })
                    },
                )
                .is_some()
            });
        for (kind, found, reason) in [
            (
                Claude,
                claude_found,
                (!claude_found).then_some("Install Claude Code's native build (claude.exe)."),
            ),
            (Agy, false, Some(AGY_REFUSED)),
            (Codex, true, None),
            (Copilot, true, None),
            (Cursor, false, Some("not on native Windows yet")),
            // No key is set, and the other has its base URL.
            (Anthropic, false, None),
            (OpenAI, true, None),
        ] {
            let writer = writers.iter().find(|writer| writer.kind == kind).unwrap();
            assert_eq!(
                (writer.found, writer.reason),
                (found, reason),
                "{kind:?} {files:?}"
            );
        }
    }
    // Elsewhere agy is refused too, installed or not.
    let elsewhere = studio_server::writer_choices(false, &[], None, |_| true);
    let agy = elsewhere.iter().find(|writer| writer.kind == Agy).unwrap();
    assert_eq!((agy.found, agy.reason), (false, Some(AGY_REFUSED)));
}

/// The way a start on native Windows with no `claude.exe` goes: Codex and Copilot are found on the PATH, and their Tests
/// pass and save the choice, while agy is refused and every writer not ported yet still says so.
// Windows only: elsewhere a login shell finds the programs, and no writer is refused.
#[cfg(windows)]
#[test]
fn with_no_claude_exe_codexs_and_copilots_tests_pass_and_save_the_choice() {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let reply = r#"{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}"#;
    let cursor = r#"{"type":"result","is_error":false,"result":"ok"}"#;
    let copilot = r#"{"type":"assistant.message","data":{"content":"ok"}}"#;
    for (name, reply) in [
        ("codex", reply),
        ("agy", reply),
        ("copilot", copilot),
        ("agent", cursor),
    ] {
        let behaviour = Behaviour {
            stdout: reply.into(),
            ..Default::default()
        };
        fake(dir.path(), name, &behaviour);
    }
    // SAFETY: nextest runs each test in its own process, and this one has started no thread yet.
    unsafe { std::env::set_var("PATH", dir.path()) };
    let log = dir.path().join("events.jsonl");
    let (app, _) = app_with(&log, Arc::new(ClaudeWriter::beside(&log).unwrap()));
    let settings = studio_server::settings::paths().unwrap()[0].clone();
    // Each Test is of the settings the page last read, as the page's are.
    let test = |writer: &str| {
        let expected = fs::read_to_string(&settings).ok();
        let args = json!({ "writer": writer, "model": "gpt-6-luna", "effort": "low", "expected": expected });
        studio_server::api::call(&app, &NoPage, "test_writer", args).unwrap()
    };

    let lines = ["agy", "cursor"].map(|writer| test(writer)["line"].clone());
    assert_eq!(lines, [AGY_REFUSED, "not on native Windows yet"]);
    for writer in ["copilot", "codex"] {
        let passed = test(writer);
        assert_eq!(passed["outcome"], "passed", "{passed}");
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(
            saved["summaries"],
            json!({ "writer": writer, "model": "gpt-6-luna", "effort": "low" })
        );
    }
}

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
use studio_test_support::{Behaviour, calls, fake, fake_codex, git};
use studio_understanding::{
    CardStore, ClaudeWriter, Effects, FakeWriter, Fault, RiskNotes, fail_check_on,
};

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
    let text = "let v0 = 0;\nlet v1 = 1;\nlet v2 = 2;\n";
    log_with(dir, ended, &[("a.rs", text), ("b.rs", text)], &[])
}

/// `log_with_turn`, whose turn adds `files` and has the events `during` it.
fn log_with(
    dir: &Path,
    ended: u64,
    files: &[(&str, &str)],
    during: &[(&str, serde_json::Value)],
) -> std::path::PathBuf {
    let repo = dir.join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("lib.rs"), "fn a() {}\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "Start"]);
    let (root, start) = studio_hook::record_tree(&repo).expect("a tree");
    for (path, text) in files {
        fs::write(repo.join(path), text).unwrap();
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
    let start = json!({"studio_turn_start": {&root: start}});
    let mut text = vec![line("UserPromptSubmit", ended - 2, start)];
    text.extend((during.iter()).map(|(name, extra)| line(name, ended - 1, extra.clone())));
    text.push(line(
        "Stop",
        ended,
        json!({"studio_turn_end": {&root: end}}),
    ));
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
        store
            .add_summary_at(request, summary, Vec::new(), ended + 10)
            .unwrap();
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
    let codex = fake_codex(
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
    let writer = ClaudeWriter::new(dir.path().join("no-claude"), dir.path().into())
        .with_codex(codex, dir.path().into());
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

    fake_codex(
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
            (Agy, true, None),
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
    // Elsewhere no writer is refused.
    let elsewhere = studio_server::writer_choices(false, &[], None, |_| true);
    assert!(elsewhere.iter().all(|writer| writer.reason.is_none()));
}

/// The way a start on native Windows with no `claude.exe` goes: agy, Codex and Copilot are found on the PATH, and their
/// Tests pass and save the choice, while Cursor, not ported yet, still says so.
// Windows only: elsewhere a login shell finds the programs, and no writer is refused.
#[cfg(windows)]
#[test]
fn with_no_claude_exe_the_other_writers_tests_pass_and_save_the_choice() {
    isolated_home::set();
    let dir = tempfile::tempdir().unwrap();
    let reply = r#"{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}"#;
    let cursor = r#"{"type":"result","is_error":false,"result":"ok"}"#;
    let copilot = r#"{"type":"assistant.message","data":{"content":"ok"}}"#;
    let agy = r#"{"status":"SUCCESS","response":"ok"}"#;
    for (name, reply) in [
        ("codex", reply),
        ("agy", agy),
        ("copilot", copilot),
        ("agent", cursor),
    ] {
        let behaviour = Behaviour {
            stdout: reply.into(),
            ..Default::default()
        };
        if name == "codex" {
            fake_codex(dir.path(), name, &behaviour);
        } else {
            fake(dir.path(), name, &behaviour);
        }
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

    assert_eq!(test("cursor")["line"], "not on native Windows yet");
    for writer in ["agy", "copilot", "codex"] {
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

/// A key of a fixed format that no one holds.
fn planted() -> String {
    format!("ghp_{}", "a1B2c3D4e5".repeat(4))[..40].to_string()
}

/// Keeps what is logged about what was removed.
struct Removals(Mutex<Vec<String>>);

static REMOVALS: Removals = Removals(Mutex::new(Vec::new()));

impl log::Log for Removals {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let line = record.args().to_string();
        if line.starts_with("removed before sending") {
            self.0.lock().unwrap().push(line);
        }
    }
    fn flush(&self) {}
}

/// 0.12.0 logged a search with its text, also one of a secret-named file. An Ask shows and sends the text of a search only when the
/// log still has its line and the hook's rule keeps it.
#[test]
fn an_ask_sends_no_search_text_of_a_secret_named_file_or_of_a_search_the_log_no_longer_has() {
    isolated_home::set();
    let log = studio_hook::event_log(&std::env::home_dir().unwrap());
    let data = log.parent().unwrap();
    fs::create_dir_all(data).unwrap();
    let search = |id: &str, input: serde_json::Value| {
        let call = json!({ "tool_name": "Grep", "tool_use_id": id, "tool_input": input });
        [("PreToolUse", call.clone()), ("PostToolUse", call)]
    };
    let edited = json!({ "tool_name": "Edit", "tool_use_id": "e1",
        "tool_input": { "file_path": data.canonicalize().unwrap().join("repo/a.rs"), "old_string": "a", "new_string": "b" } });
    let during: Vec<_> = search(
        "g1",
        json!({ "pattern": "KEY=planted-one", "glob": ".env*" }),
    )
    .into_iter()
    .chain(search("g2", json!({ "pattern": "KEY=an-ordinary-search" })))
    .chain([("PreToolUse", edited.clone()), ("PostToolUse", edited)])
    .collect();
    let log = log_with(data, now() - 60_000, &[("a.rs", "b\n")], &during);
    let dir = tempfile::tempdir().unwrap();
    let behaviour = Behaviour {
        stdout: r#"{"answer": "It looked first."}"#.into(),
        record: true,
        ..Behaviour::default()
    };
    let claude = fake(dir.path(), "claude", &behaviour);
    let writer = ClaudeWriter::new(claude.clone(), dir.path().into());
    let (app, _) = app_with(&log, Arc::new(writer));
    Follower::start(&app, &log).pass();
    let root = studio_hook::record_tree(&data.join("repo")).unwrap().0;
    let file = json!({ "kind": "file", "turn": 0, "root": root, "path": "a.rs" });
    let asks = [
        ("ask_facts", json!({ "session": "s1", "anchor": file })),
        (
            "ask_anchor",
            json!({ "session": "s1", "anchor": file, "what": "this", "question": "why?" }),
        ),
        (
            "ask_why_not",
            json!({ "session": "s1", "turn": 0, "name": "KEY=" }),
        ),
    ];
    for logged in [true, false] {
        if !logged {
            for day in studio_hook::day_files(&log).unwrap() {
                fs::write(day, "").unwrap();
            }
        }
        for (command, args) in &asks {
            let before = calls(&claude).len();
            let reply = studio_server::api::call(&app, &NoPage, command, args.clone()).unwrap();
            let sent: String = calls(&claude)[before..]
                .iter()
                .map(|c| c.stdin.clone())
                .collect();
            assert_eq!(sent.is_empty(), *command == "ask_facts", "{command}");
            let seen = format!("{reply}{sent}");
            assert!(seen.contains("Grep"), "{command} {logged}: {seen}");
            assert!(!seen.contains("planted-one"), "{command} {logged}: {seen}");
            assert_eq!(
                seen.contains("an-ordinary-search"),
                logged,
                "{command} {logged}: {seen}"
            );
        }
    }
}

/// The page shows 40 lines of a file's hunk and of a check's output, and an Ask sends as much: a private key across that cut has
/// one of its ends cut off, so each is checked before the cut.
#[test]
fn an_ask_checks_a_hunk_and_an_output_before_they_are_cut_and_its_answer_says_what_was_removed() {
    isolated_home::set();
    let log = studio_hook::event_log(&std::env::home_dir().unwrap());
    let data = log.parent().unwrap();
    fs::create_dir_all(data).unwrap();
    let body = "a1B2c3D4e5".repeat(6);
    let (begin, end) = (
        concat!("-----BEGIN ", "PRIVATE KEY-----"),
        concat!("-----END ", "PRIVATE KEY-----"),
    );
    let block = format!("{begin}\n{}{end}\n", format!("{body}\n").repeat(30));
    let filler = |lines: usize| "one more line\n".repeat(lines);
    let key = planted();
    let file = format!("{}{block}{}{key}\n", filler(20), filler(20));
    let output = format!("Exit code 1\n{key}\n{block}{}it broke", filler(20));
    let command = json!({ "tool_name": "Bash", "tool_use_id": "b1", "tool_input": { "command": "npm run check" } });
    let mut failed = command.clone();
    failed["error"] = output.into();
    let marker = "a-word-the-check-stops-on";
    let named = json!({ "tool_name": "Bash", "tool_use_id": "b2", "tool_input": { "command": format!("echo {marker}") } });
    let during = [
        ("PreToolUse", command),
        ("PostToolUseFailure", failed),
        ("PreToolUse", named.clone()),
        ("PostToolUse", named),
    ];
    let ended = now() - 60_000;
    let log = log_with(data, ended, &[("a.rs", &file)], &during);
    let dir = tempfile::tempdir().unwrap();
    let behaviour = Behaviour {
        stdout: r#"{"answer": "It broke."}"#.into(),
        record: true,
        ..Behaviour::default()
    };
    let claude = fake(dir.path(), "claude", &behaviour);
    let writer = ClaudeWriter::new(claude.clone(), dir.path().into());
    let (app, _) = app_with(&log, Arc::new(writer));
    Follower::start(&app, &log).pass();
    let root = studio_hook::record_tree(&data.join("repo")).unwrap().0;

    log::set_logger(&REMOVALS).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    let anchors = [
        (
            json!({ "kind": "file", "turn": 0, "root": root, "path": "a.rs" }),
            "more lines",
        ),
        (
            json!({ "kind": "check", "agent": null, "call": "b1" }),
            "it broke",
        ),
    ];
    for (at, (anchor, after)) in anchors.into_iter().enumerate() {
        let args = json!({ "session": "s1", "anchor": anchor, "what": "this", "question": "why?" });
        let answer = studio_server::api::call(&app, &NoPage, "ask_anchor", args).unwrap();
        assert_eq!(
            answer,
            json!({ "text": "It broke.", "removed": [
                { "kind": "private key", "count": 1 }, { "kind": "GitHub token", "count": 1 }] }),
            "{after}"
        );
        let sent = calls(&claude)[at].stdin.clone();
        assert!(sent.contains(after), "{sent}");
        assert!(!sent.contains(&body) && !sent.contains(&key), "{sent}");
    }

    let line = "removed before sending to the writer: 1 private key, 1 GitHub token";
    assert_eq!(*REMOVALS.0.lock().unwrap(), [line; 2]);

    // The check stops the press that asked, and its error says why.
    fail_check_on(marker, Fault::Error);
    for (command, args) in [
        (
            "ask_anchor",
            json!({ "session": "s1", "anchor": { "kind": "headline", "turn": 0 }, "what": "this", "question": marker }),
        ),
        (
            "ask_why_not",
            json!({ "session": "s1", "turn": 0, "name": marker }),
        ),
    ] {
        let reply = studio_server::api::call(&app, &NoPage, command, args);
        let error = format!("{reply:?}");
        assert!(
            error.contains("Not sent: the secret check failed"),
            "{command}: {error}"
        );
    }
    assert_eq!(calls(&claude).len(), 2);
}

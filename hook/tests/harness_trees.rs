// Seam 1 (#426): the hook binary with a scratch `HOME` and a temporary repository, fed the lines
// wave 1's trial recorded of one Codex turn that fixed `calc.py` (#369;
// `core/tests/fixtures/codex/trial.jsonl`, the trial's folder written `/w/trial`), and those of Qwen
// Code's, Cline's and Copilot's turns. Each harness's turn records the start and end trees of the
// worktree it worked in, as Claude Code's does.
use crate::common::{feed, hold, hook, untimed};
use serde_json::{Value, json};
use std::{fs, path::Path, time::Duration};
use studio_test_support::{
    fake::{Behaviour, calls, fake, fake_by_args},
    git,
};

const CODEX: &str = include_str!("../../core/tests/fixtures/codex/trial.jsonl");
const QWEN: &str = include_str!("../../core/tests/fixtures/qwen/run.jsonl");
const CLINE: &str = include_str!("../../core/tests/fixtures/cline/batch.jsonl");
const COPILOT: &str = include_str!("../../core/tests/fixtures/copilot/trial.jsonl");

/// A VS Code agent turn that edits `hello.txt`, written from #423's trial, not recorded (#860).
const VS_CODE: &str = include_str!("../../core/tests/fixtures/copilot/vscode.jsonl");

const BUGGY: &str = "def add(a, b):\n    return a - b\n\nprint(\"2+3 =\", add(2, 3))\n";
const FIXED: &str = "def add(a, b):\n    return a + b\n\nprint(\"2+3 =\", add(2, 3))\n";

/// Feeds the hook entry of `agent` each of the lines its hooks sent in `recorded`, with their
/// `folder` a fresh repository holding the buggy `files`, each fixed before the call that edits it
/// reports: a line `edited` accepts fixes the files its tool input names. Returns the repository's
/// root and the lines the hook logged.
fn replay(
    agent: &str,
    recorded: &str,
    (folder, files): (&str, &[&str]),
    edited: impl Fn(&Value) -> bool,
) -> (String, Vec<Value>) {
    let base = std::env::temp_dir().join(format!("studio-harness-{agent}-{}", std::process::id()));
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();
    let (home, trial) = (base.join("home"), base.join("trial"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&trial).unwrap();
    // `git` spells a temp dir through its symlinks.
    let trial = trial.canonicalize().unwrap();
    git(&trial, &["init", "-q"]);
    for file in files {
        fs::write(trial.join(file), BUGGY).unwrap();
    }
    git(&trial, &["add", "."]);
    git(&trial, &["commit", "-qm", "init"]);
    let root = studio_core::paths::read(trial.to_str().unwrap(), false).into_owned();
    for line in recorded.lines() {
        let line: Value = serde_json::from_str(&line.replace(folder, &root)).unwrap();
        // The server's own lines never reach the hook.
        if line.get("studio_agent").is_none() {
            continue;
        }
        let mut payload = line.clone();
        let fields = payload.as_object_mut().unwrap();
        fields.retain(|key, _| !key.starts_with("studio_"));
        if edited(&line) {
            let input = line["tool_input"].to_string() + &line["toolArgs"].to_string();
            for file in files.iter().filter(|f| input.contains(**f)) {
                fs::write(trial.join(file), FIXED).unwrap();
            }
        }
        let mut cmd = untimed(hook(&home));
        cmd.args(["--agent", agent]);
        // Copilot's entries each name their event, which its camelCase payloads lack.
        if let Some(event) = line["studio_event"].as_str() {
            cmd.args(["--event", event]);
        }
        assert!(feed(cmd, &payload).wait().unwrap().success());
    }
    let log = crate::common::logged_text(&studio_hook::event_log(&home));
    let logged = log
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    (root, logged)
}

/// Whether `line` is of event `name`: by its `hook_event_name`, or, for Copilot's camelCase payloads,
/// the `studio_event` its entry names.
fn named(line: &Value, name: &str) -> bool {
    line["hook_event_name"] == name || line["studio_event"] == name
}

/// The tree the line named `name` recorded under `key` for `root`.
fn tree(lines: &[Value], name: &str, key: &str, root: &str) -> String {
    let line = lines.iter().find(|l| named(l, name)).unwrap();
    let tree = line[key][root].as_str();
    tree.unwrap_or_else(|| panic!("{name} has no {key} for {root}: {line}"))
        .to_string()
}

/// The files that differ between trees `from` and `to` of repository `root`, which goes with the call.
fn changed(root: &str, from: &str, to: &str) -> String {
    let changed = git(Path::new(root), &["diff", "--name-only", from, to]);
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(Path::new(root).parent().unwrap()).ok();
    changed
}

/// The first turn of `session` in `recorded`: its lines up to the first that `ends`.
fn first_turn(recorded: &str, session: &str, ends: &str) -> String {
    let lines = recorded.lines().filter(|l| l.contains(session));
    let mut turn = Vec::new();
    for line in lines {
        turn.push(line);
        if line.contains(ends) {
            break;
        }
    }
    turn.join("\n")
}

#[test]
fn a_harness_turn_that_edits_a_file_records_its_worktrees_start_and_end_trees() {
    let qwen = first_turn(QWEN, "5c0e1f7a-2b3d-4e8f-9a10-b2c3d4e5f601", "\"Stop\"");
    // Claude Code's turn that an API error ended after its edit (#1672): Qwen Code's recorded lines, which have Claude Code's
    // shape, under its names.
    let failed = qwen
        .replace("\"Stop\"", "\"StopFailure\"")
        .replace("\"tool_name\":\"write_file\"", "\"tool_name\":\"Write\"");
    // Each harness, its lines, their folder and the file its turn edits, the call that edits it, and
    // the names of the lines its start and end trees land on.
    let cases = [
        (
            "codex",
            CODEX,
            ("/w/trial", &["calc.py"][..]),
            ("PostToolUse", "apply_patch"),
            ("UserPromptSubmit", "Stop"),
        ),
        (
            "qwen",
            qwen.as_str(),
            ("/Users/me/work/hello", &["hello.txt"][..]),
            ("PostToolUse", "write_file"),
            ("UserPromptSubmit", "Stop"),
        ),
        (
            "claude",
            failed.as_str(),
            ("/Users/me/work/hello", &["hello.txt"][..]),
            ("PostToolUse", "Write"),
            ("UserPromptSubmit", "StopFailure"),
        ),
        // One batch of two edits: Cline runs both `beforeTool`s before either tool, so the start
        // tree is taken at the first `toolStarted`.
        (
            "cline",
            CLINE,
            ("/Users/me/work/edits", &["a.txt", "b.txt"][..]),
            ("afterTool", "editor"),
            ("beforeRun", "afterRun"),
        ),
        // Copilot CLI's real run (1.0.117): a patch of `a.txt` among a denied and an allowed `bash`
        // call and a `view`; its turn runs from the prompt to the stop.
        (
            "copilot",
            COPILOT,
            ("/Users/me/work/edits", &["a.txt"][..]),
            ("postToolUse", "apply_patch"),
            ("userPromptSubmitted", "agentStop"),
        ),
        (
            "copilot",
            VS_CODE,
            ("/Users/me/work/vscode", &["hello.txt"][..]),
            ("PostToolUse", "insert_edit_into_file"),
            ("UserPromptSubmit", "Stop"),
        ),
    ];
    for (agent, recorded, at, (call, tool), (starts, ends)) in cases {
        let edits = |l: &Value| {
            let names = [&l["tool_name"], &l["toolName"]];
            named(l, call) && names.contains(&&Value::from(tool))
        };
        let (root, lines) = replay(agent, recorded, at, edits);
        let start = tree(&lines, starts, "studio_turn_start", &root);
        let end = tree(&lines, ends, "studio_turn_end", &root);
        assert_eq!(changed(&root, &start, &end), at.1.join("\n"), "{agent}");
    }
}

/// A fresh repository at `base`/`name` with one commit, spelled as `git` spells it.
fn repository(base: &Path, name: &str) -> String {
    let root = base.join(name);
    fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    git(&root, &["init", "-q"]);
    fs::write(root.join("README"), "hi\n").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "init"]);
    studio_core::paths::read(root.to_str().unwrap(), false).into_owned()
}

/// Feeds Cursor's hook entry `payload`, in Cursor's names, with `home` as `HOME`, and returns the line it logged.
fn cursor(home: &Path, payload: Value) -> Value {
    let mut cmd = untimed(hook(home));
    cmd.args(["--agent", "cursor"]);
    assert!(feed(cmd, &payload).wait().unwrap().success());
    let log = crate::common::logged_text(&studio_hook::event_log(home));
    serde_json::from_str(log.lines().last().unwrap()).unwrap()
}

/// Cursor sends no event before a call, only `postToolUse` after it: a turn's start trees are taken
/// at its prompt for every workspace root, so a file written in a root other than the first is
/// still the turn's (#426 review).
#[test]
fn a_cursor_turn_that_writes_in_its_second_workspace_root_lists_the_file() {
    let base = std::env::temp_dir().join(format!("studio-cursor-roots-{}", std::process::id()));
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();
    let home = base.join("home");
    fs::create_dir_all(&home).unwrap();
    let (a, b) = (repository(&base, "a"), repository(&base, "b"));
    let event = |name: &str| {
        serde_json::json!({
            "conversation_id": "c-1", "generation_id": "g-1", "hook_event_name": name,
            "cursor_version": "3.31.15", "workspace_roots": [a, b],
        })
    };
    let prompt = cursor(&home, event("beforeSubmitPrompt"));
    let file = format!("{b}/f.py");
    fs::write(&file, "print(1)\n").unwrap();
    let mut write = event("postToolUse");
    write["tool_name"] = "Write".into();
    write["tool_input"] = serde_json::json!({ "file_path": file });
    let written = cursor(&home, write);
    let stop = cursor(&home, event("stop"));

    let start = prompt["studio_turn_start"][&b]
        .as_str()
        .or(written["studio_turn_start"][&b].as_str())
        .unwrap();
    let end = stop["studio_turn_end"][&b].as_str().unwrap();
    let files = git(Path::new(&b), &["diff", "--name-only", start, end]);
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();
    assert_eq!(files, "f.py");
}

/// Cursor's desktop app spells a Windows folder `/C:/…` (#1154's trial). The line says it is from Windows, its turn has the
/// folder's trees, and the folder stays in the log as Cursor spelled it.
// Windows only: elsewhere `/C:/…` is an ordinary path.
#[cfg(windows)]
#[test]
fn a_cursor_desktop_turn_on_windows_records_its_folders_trees() {
    let base = std::env::temp_dir().join(format!("studio-cursor-drive-{}", std::process::id()));
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();
    let home = base.join("home");
    fs::create_dir_all(&home).unwrap();
    let a = repository(&base, "a");
    let event = |name: &str| {
        serde_json::json!({
            "conversation_id": "c-1", "generation_id": "g-1", "hook_event_name": name,
            "cursor_version": "3.35.4", "workspace_roots": [format!("/{a}")],
        })
    };
    let prompt = cursor(&home, event("beforeSubmitPrompt"));
    fs::write(Path::new(&a).join("f.txt"), "hi\n").unwrap();
    let mut write = event("postToolUse");
    write["tool_name"] = "Write".into();
    write["tool_input"] =
        serde_json::json!({ "file_path": format!("{a}/f.txt").replace('/', "\\") });
    cursor(&home, write);
    let stop = cursor(&home, event("stop"));

    assert_eq!(prompt["studio_windows"], true, "{prompt}");
    assert_eq!(
        prompt["workspace_roots"],
        serde_json::json!([format!("/{a}")])
    );
    let start = &prompt["studio_turn_start"][&a];
    let end = &stop["studio_turn_end"][&a];
    assert!(start.is_string() && end.is_string(), "{prompt} {stop}");
    let trees = [start.as_str().unwrap(), end.as_str().unwrap()];
    let files = git(Path::new(&a), &["diff", "--name-only", trees[0], trees[1]]);
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();
    assert_eq!(files, "f.txt");
}

/// The prompt's start trees of every workspace root are no touch of the roots it did not work in:
/// it touches only its folder's, so another session's change in a root this turn never touched is
/// not fingerprinted as this turn's (#426 review).
#[test]
fn a_cursor_prompt_starts_every_workspace_root_but_touches_only_its_folders() {
    let base = std::env::temp_dir().join(format!("studio-cursor-touch-{}", std::process::id()));
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();
    let home = base.join("home");
    fs::create_dir_all(&home).unwrap();
    let (a, b) = (repository(&base, "a"), repository(&base, "b"));
    let prompt = cursor(
        &home,
        serde_json::json!({
            "conversation_id": "c-1", "generation_id": "g-1", "hook_event_name": "beforeSubmitPrompt",
            "cursor_version": "3.31.15", "workspace_roots": [a, b],
        }),
    );
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();

    assert_eq!(prompt["studio_touched_roots"], serde_json::json!([a]));
    let started = prompt["studio_turn_start"].as_object().unwrap();
    assert!(
        started.contains_key(&a) && started.contains_key(&b),
        "{prompt}"
    );
}

/// A `Shell` call names the folder it ran in, which it touches, though it lies outside every
/// workspace root.
#[test]
fn a_cursor_shell_call_touches_the_folder_it_ran_in() {
    let base = std::env::temp_dir().join(format!("studio-cursor-shell-{}", std::process::id()));
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();
    let home = base.join("home");
    fs::create_dir_all(&home).unwrap();
    let (a, c) = (repository(&base, "a"), repository(&base, "c"));
    let event = |name: &str| {
        serde_json::json!({
            "conversation_id": "c-1", "generation_id": "g-1", "hook_event_name": name,
            "cursor_version": "3.31.15", "workspace_roots": [a], "cwd": "",
        })
    };
    cursor(&home, event("beforeSubmitPrompt"));
    let mut shell = event("postToolUse");
    shell["tool_name"] = "Shell".into();
    shell["tool_input"] = serde_json::json!({ "command": "python3 calc.py", "cwd": c });
    let ran = cursor(&home, shell);
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();

    assert_eq!(ran["studio_touched_roots"], serde_json::json!([c]));
}

/// Codex's, Cursor's, Qwen Code's and Cline's entries give the hook 5 seconds, and one `git` call may take 20:
/// a turn's trees that take too long are left out, and the line is still logged in time.
#[test]
fn a_hook_agents_line_is_logged_in_time_when_git_hangs() {
    for agent in ["cursor", "qwen", "cline", "copilot"] {
        let base = std::env::temp_dir().join(format!("studio-{agent}-hang-{}", std::process::id()));
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&base).ok();
        let (home, bin) = (base.join("home"), base.join("bin"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let a = repository(&base, "a");
        // A `git` that hangs, as on a huge or locked repository.
        fake(
            &bin,
            "git",
            &Behaviour {
                wait: Duration::from_secs(30),
                ..Behaviour::default()
            },
        );
        let payload = if agent == "cursor" {
            serde_json::json!({
                "conversation_id": "c-1", "generation_id": "g-1", "hook_event_name": "beforeSubmitPrompt",
                "cursor_version": "3.31.15", "workspace_roots": [a], "prompt": "hi",
            })
        } else if agent == "cline" {
            serde_json::json!({
                "session_id": "s-1", "run_id": "r-1", "hook_event_name": "beforeRun",
                "cwd": a, "prompt": "hi", "agent_id": "agent_1", "parent_agent_id": null,
            })
        } else if agent == "copilot" {
            serde_json::json!({
                "sessionId": "s-1", "timestamp": 1_795_945_881_036_u64, "cwd": a, "prompt": "hi",
            })
        } else {
            serde_json::json!({
                "session_id": "s-1", "prompt_id": "p-1", "hook_event_name": "UserPromptSubmit",
                "cwd": a, "prompt": "hi",
            })
        };
        let mut cmd = hook(&home);
        cmd.args(["--agent", agent]).env("PATH", &bin);
        if agent == "copilot" {
            cmd.args(["--event", "userPromptSubmitted"]);
        }
        let began = std::time::Instant::now();
        // To a file, not a pipe: a `git` the hook left behind would hold a pipe open.
        cmd.stderr(fs::File::create(base.join("stderr")).unwrap());
        assert!(feed(cmd, &payload).wait().unwrap().success());
        let took = began.elapsed();
        let said = fs::read_to_string(base.join("stderr")).unwrap();
        let log = crate::common::logged_text(&studio_hook::event_log(&home));
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&base).ok();

        // The hook says it gave the trees up. A slow machine can reach the budget before the fake records its call,
        // so the record is no proof that Git hung (#1196).
        assert!(
            said.contains("record the trees: they took over"),
            "{agent}: the trees were not given up: {said}"
        );
        assert!(
            took < std::time::Duration::from_secs(5),
            "{agent} took {took:?}"
        );
        assert_eq!(log.lines().count(), 1, "{agent}: {log}");
    }
}

/// A turn's start trees that finish past the budget, while the line waits for the log's lock, are
/// not kept for a line logged without them: the turn's next touch of the worktree records its start
/// tree, so its end tree has a start to go with (#426 review).
#[test]
fn a_cursor_prompts_late_trees_leave_the_worktrees_start_to_its_next_touch() {
    let base = std::env::temp_dir().join(format!("studio-cursor-late-{}", std::process::id()));
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();
    let (home, bin) = (base.join("home"), base.join("bin"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let a = repository(&base, "a");
    // Git can answer all the preliminary calls, but writing the tree goes past the hook's budget.
    let output = |text: &str| Behaviour {
        stdout: format!("{text}\n"),
        ..Behaviour::default()
    };
    let tree = git(Path::new(&a), &["rev-parse", "HEAD^{tree}"]);
    let last_spec = studio_hook::secrets::pathspecs("top").last().unwrap();
    let slow = fake_by_args(
        &bin,
        "git",
        &Behaviour {
            code: 1,
            record: true,
            ..Behaviour::default()
        },
        &[
            (
                &["worktree", "list", "--porcelain"],
                output(&format!("worktree {a}")),
            ),
            (&["rev-parse", "--show-toplevel"], output(&a)),
            (
                &["ls-files", "-z", "--others", "--exclude-standard"],
                Behaviour::default(),
            ),
            (&["rev-parse", "--git-path", "index"], output(".git/index")),
            // No secret-named file changed.
            (&[last_spec.as_str()], Behaviour::default()),
            (&["--pathspec-file-nul"], Behaviour::default()),
            (
                &["write-tree"],
                Behaviour {
                    wait: Duration::from_secs(4),
                    ..output(&tree)
                },
            ),
        ],
    );
    let event = |name: &str| {
        serde_json::json!({
            "conversation_id": "c-1", "generation_id": "g-1", "hook_event_name": name,
            "cursor_version": "3.31.15", "workspace_roots": [a],
        })
    };
    // Another hook holds the log's lock meanwhile.
    let log = studio_hook::event_log(&home);
    fs::create_dir_all(log.parent().unwrap()).unwrap();
    let held = hold(&log);
    let mut cmd = hook(&home);
    cmd.args(["--agent", "cursor"])
        .env("PATH", &bin)
        .env("PLOTKEEPER_HOOK_TREES_BUDGET_MS", "3000")
        .env("PLOTKEEPER_HOOK_PATIENCE_MS", "5000");
    let mut child = feed(cmd, &event("beforeSubmitPrompt"));
    let began = std::time::Instant::now();
    while !calls(&slow)
        .iter()
        .any(|call| call.args.last().is_some_and(|arg| arg == "write-tree"))
    {
        assert!(
            began.elapsed() < Duration::from_secs(3),
            "Git never reached write-tree"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // The prompt runs out of trees budget while another hook still holds the log.
    std::thread::sleep(Duration::from_millis(3100));
    drop(held);
    assert!(child.wait().unwrap().success());
    let lines = crate::common::logged(&log);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0]["studio_turn_start"].is_null(), "{lines:?}");
    let file = format!("{a}/f.py");
    fs::write(&file, "print(1)\n").unwrap();
    let mut write = event("postToolUse");
    write["tool_name"] = "Write".into();
    write["tool_input"] = serde_json::json!({ "file_path": file });
    let written = cursor(&home, write);
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();

    assert!(written["studio_turn_start"][&a].is_string(), "{written}");
}

/// Agent `agent`'s lines of turn `k` in folder `root`: its start, its call that writes `f{k}.txt`
/// (before and after), and its end.
fn turn(agent: &str, root: &str, k: u64) -> [Value; 4] {
    use serde_json::json;
    let with = |mut line: Value, extra: Value| {
        let fields = line.as_object_mut().unwrap();
        fields.extend(extra.as_object().unwrap().clone());
        line
    };
    if agent == "opencode" {
        let line = |name: &str, sent: u64, extra: Value| {
            let line = json!({
                "session_id": "ses_1", "cwd": root, "hook_event_name": name, "sent_ms": 100 * k + sent,
            });
            with(line, extra)
        };
        let input = json!({ "path": format!("f{k}.txt"), "content": "x" });
        let call = json!({ "tool_name": "write", "tool_use_id": format!("call_{k}"), "tool_input": input });
        let start = match k {
            2 => line("session.execution.started", 10, json!({})),
            _ => line(
                "session.prompt",
                10,
                json!({ "prompt_id": format!("msg_{k}") }),
            ),
        };
        return [
            start,
            line("tool.execute.before", 20, call.clone()),
            line("tool.execute.after", 30, call),
            line("session.execution.succeeded", 40, json!({})),
        ];
    }
    let line = |name: &str, extra: Value| {
        with(
            json!({ "conversationId": "conv-1", "cwd": root, "hookEventName": name }),
            extra,
        )
    };
    let args = json!({ "Path": format!("{root}/f{k}.txt"), "Content": "x" });
    let call = json!({ "name": "write_file", "id": format!("call_{k}"), "args": args });
    let call = json!({ "stepIdx": 10 * k + 2, "toolCall": call, "error": "" });
    [
        line(
            "PreInvocation",
            json!({ "invocationNum": 0, "initialNumSteps": 10 * k + 1 }),
        ),
        line("PreToolUse", call.clone()),
        line("PostToolUse", call),
        line("Stop", json!({})),
    ]
}

/// OpenCode's plugin spawns one hook an event and never waits for it, and agy's wrapper backgrounds
/// each hook, so the hooks of a turn's last calls and its end run at once with the next turn's
/// start, and reach the turns file in any order (#717, #861). Here each such group's hooks are
/// started in the order their events came, then given their payloads last line first, after the
/// turn's edit, while the log's lock is held a moment, so that their appends wait on it together; the
/// third turn is a wake-up, which has no prompt id of OpenCode's, and for agy starts as a prompt does.
/// OpenCode's lines say when they were sent; agy's take the hook's own start, before it reads its
/// payload. The log they wrote, replayed through the core, still has each turn list its own edit
/// (#744): the log holds a session's lines in the order the hook took them, and the core takes no
/// turn end from a line of a turn already past, and puts its call in the turn before.
#[test]
fn turns_whose_hooks_run_at_once_out_of_order_each_list_their_own_edit() {
    use std::io::Write;
    const TURNS: u64 = 4;
    for agent in ["opencode", "agy"] {
        let base =
            std::env::temp_dir().join(format!("studio-{agent}-order-{}", std::process::id()));
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&base).ok();
        let home = base.join("home");
        fs::create_dir_all(&home).unwrap();
        let root = repository(&base, "hello");
        let log = studio_hook::event_log(&home);
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        let run = |lines: Vec<Value>| {
            let held = hold(&log);
            // Started in order, far enough apart that a slow process start (13 ms late on Windows arm64) keeps it: agy's
            // lines are ordered by each hook's own start.
            let mut children: Vec<_> = (lines.iter())
                .map(|payload| {
                    let mut cmd = hook(&home);
                    cmd.args(["--agent", agent])
                        .stdin(std::process::Stdio::piped());
                    let child = cmd.spawn().unwrap();
                    std::thread::sleep(Duration::from_millis(100));
                    (child, payload)
                })
                .collect();
            for (child, payload) in children.iter_mut().rev() {
                let mut stdin = child.stdin.take().unwrap();
                stdin.write_all(payload.to_string().as_bytes()).unwrap();
                drop(stdin);
                std::thread::sleep(Duration::from_millis(30));
            }
            // Long enough for every hook of the group to reach the log's lock, or the turn record's.
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
            for (mut child, _) in children {
                assert!(child.wait().unwrap().success());
            }
        };

        let [start, ..] = turn(agent, &root, 0);
        run(vec![start]);
        for k in 0..TURNS {
            fs::write(Path::new(&root).join(format!("f{k}.txt")), "x\n").unwrap();
            let [_, before, after, end] = turn(agent, &root, k);
            let mut group = vec![before, after, end];
            if k + 1 < TURNS {
                let [next, ..] = turn(agent, &root, k + 1);
                group.push(next);
            }
            run(group);
        }

        let log = crate::common::logged_text(&log);
        let listed = core_listed(&log, &root);
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&base).ok();
        // The hook took a line of a turn already past: the lines were out of order.
        assert!(log.contains(studio_hook::LATE), "{agent}: {log}");
        assert_eq!(
            listed,
            [["f0.txt"], ["f1.txt"], ["f2.txt"], ["f3.txt"]],
            "{agent}: {log}"
        );
    }
}

/// An OpenCode or agy line keeps the lock of its session's record in `turns/` until the line is in the
/// log, so the next line the hook takes of the session waits for it (#744, #861): neither is given
/// the trees budget, which gives the lock up as soon as the trees are taken, as a Codex line does.
/// Here each line's append waits on the log's lock, which the test holds.
#[test]
fn an_opencode_or_agy_lines_session_record_stays_locked_until_the_line_is_in_the_log() {
    use serde_json::json;
    let rows = [
        (
            "opencode",
            "ses_1",
            json!({ "session_id": "ses_1", "hook_event_name": "session.prompt", "prompt_id": "msg_1" }),
            true,
        ),
        (
            "agy",
            "conv-1",
            json!({ "conversationId": "conv-1", "hookEventName": "PreInvocation", "invocationNum": 0, "initialNumSteps": 1 }),
            true,
        ),
        (
            "codex",
            "s-1",
            json!({ "session_id": "s-1", "hook_event_name": "UserPromptSubmit", "turn_id": "t-1" }),
            false,
        ),
    ];
    for (agent, session, mut payload, held) in rows {
        let base = std::env::temp_dir().join(format!("studio-{agent}-held-{}", std::process::id()));
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&base).ok();
        let home = base.join("home");
        fs::create_dir_all(&home).unwrap();
        payload["cwd"] = repository(&base, "a").into();
        let log = studio_hook::event_log(&home);
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        let record = log.with_file_name(format!("turns/{session}.json"));
        let log_lock = hold(&log);
        let mut cmd = untimed(hook(&home));
        cmd.args(["--agent", agent]);
        let mut child = feed(cmd, &payload);
        // The record is written, and the line waits for the log's lock.
        let began = std::time::Instant::now();
        while fs::metadata(&record).map_or(true, |m| m.len() == 0) {
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "{agent}: no record"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let file = fs::File::open(record.with_extension("lock")).unwrap();
        let free = |file: &fs::File| {
            let began = std::time::Instant::now();
            while began.elapsed() < Duration::from_millis(500) {
                if file.try_lock().is_ok() {
                    file.unlock().unwrap();
                    return true;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            false
        };
        let free_while_waiting = free(&file);
        drop(log_lock);
        assert!(child.wait().unwrap().success());
        let free_once_logged = free(&file);
        let logged = crate::common::logged_text(&log);
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&base).ok();
        assert_eq!(free_while_waiting, !held, "{agent}");
        assert!(free_once_logged, "{agent}");
        if held {
            assert_eq!(logged.lines().count(), 1, "{agent}: {logged}");
        }
    }
}

/// The files each turn of the one session in `log` lists once the core has read the log and diffed
/// its turns' trees in repository `root`, as the shell does.
fn core_listed(log: &str, root: &str) -> Vec<Vec<String>> {
    use studio_core::{Numstat, RootDiff, Studio};
    let mut studio = Studio::default();
    let mut now = 0;
    for line in log.lines() {
        let at = serde_json::from_str::<Value>(line).unwrap()["studio_received_ms"].as_u64();
        now = now.max(at.unwrap_or_default());
        studio.apply(line);
    }
    for ask in studio.turn_diffs(now + 20_000, 100) {
        let files = (ask.trees.iter())
            .filter_map(|trees| {
                let diff = ["diff", "--numstat", &trees.start, trees.end.as_ref()?];
                Some(git(Path::new(root), &diff))
            })
            .flat_map(|numstat| {
                let lines: Vec<String> = numstat.lines().map(Into::into).collect();
                lines.into_iter().map(|line| {
                    let path = line.split('\t').nth(2).unwrap_or_default().to_owned();
                    Numstat {
                        path,
                        from: None,
                        added: Some(1),
                        removed: Some(0),
                        not_kept: false,
                    }
                })
            })
            .collect();
        let diff = RootDiff {
            root: root.into(),
            moved: vec![],
            files,
        };
        studio.set_turn_files(&ask, Some(vec![diff]));
    }
    let session = studio.sessions()[0];
    (session.turns.iter())
        .map(|turn| {
            let files = turn.files.iter().flat_map(|f| f.files.iter());
            files.map(|f| f.path.clone()).collect()
        })
        .collect()
}

/// A patch over several worktrees touches each, whichever file it names first, and both of a file it moves (#1784): the turn
/// gets the start tree of every one.
#[test]
fn a_patch_touches_the_worktree_of_every_file_it_names() {
    let base = std::env::temp_dir().join(format!("studio-patch-roots-{}", std::process::id()));
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();
    let home = base.join("home");
    fs::create_dir_all(&home).unwrap();
    let [a, b, c] = ["a", "b", "c"].map(|name| repository(&base, name));
    let patch = format!(
        "*** Begin Patch\n*** Update File: README\n@@\n-hi\n+bye\n*** Add File: {b}/new.txt\n+x\n\
         *** Update File: {b}/README\n*** Move to: {c}/moved\n*** End Patch"
    );
    let rows = [
        (
            "codex",
            json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s-1", "turn_id": "t-1", "prompt": "Go." }),
            json!({ "hook_event_name": "PreToolUse", "session_id": "s-1", "turn_id": "t-1", "tool_name": "apply_patch",
                "tool_use_id": "p-1", "tool_input": { "command": patch } }),
        ),
        (
            "cline",
            json!({ "hook_event_name": "beforeRun", "session_id": "s-2", "run_id": "r-1", "agent_id": "g-1" }),
            json!({ "hook_event_name": "toolStarted", "session_id": "s-2", "run_id": "r-1", "agent_id": "g-1",
                "tool_name": "apply_patch", "tool_use_id": "p-1", "tool_input": { "input": patch } }),
        ),
        (
            "copilot",
            json!({ "sessionId": "s-3", "timestamp": 1, "prompt": "Go." }),
            json!({ "sessionId": "s-3", "timestamp": 2, "toolName": "apply_patch", "toolArgs": patch }),
        ),
    ];
    let mut found = Vec::new();
    for (agent, prompt, call) in rows {
        let events = [("userPromptSubmitted", prompt), ("preToolUse", call)];
        for (event, mut payload) in events {
            payload["cwd"] = a.clone().into();
            let mut cmd = untimed(hook(&home));
            cmd.args(["--agent", agent]);
            if agent == "copilot" {
                cmd.args(["--event", event]);
            }
            assert!(feed(cmd, &payload).wait().unwrap().success());
        }
        let log = crate::common::logged_text(&studio_hook::event_log(&home));
        let line: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
        found.push((agent, line));
    }
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&base).ok();
    for (agent, line) in found {
        assert_eq!(line["studio_touched_roots"], json!([a, b, c]), "{agent}");
        let started = line["studio_turn_start"].as_object().unwrap();
        assert!(
            started.contains_key(&b) && started.contains_key(&c),
            "{agent}: {line}"
        );
    }
}

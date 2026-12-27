//! The one writer contract (#327): each writer's command is built and canned replies and failures are read into the
//! contract. No model runs.

use std::{
    ffi::OsStr,
    path::Path,
    process::{Command, ExitStatus},
    time::Duration,
};
use studio_test_support::{Behaviour, calls, fake, fake_codex};
use studio_understanding::{
    CardWriter, ClaudeWriter, CodexLocks, FailureKind, SummarySetup, Usage, WriterKind,
    WriterRequest, read_reply,
};

/// The command of `request` once cleared.
fn build_command(
    kind: WriterKind,
    program: &Path,
    folder: &Path,
    request: &WriterRequest,
) -> (Command, String) {
    studio_understanding::build_command(kind, program, folder, &request.clear().unwrap())
}

fn exit(code: i32) -> ExitStatus {
    #[cfg(unix)]
    return std::os::unix::process::ExitStatusExt::from_raw(code << 8);
    #[cfg(windows)]
    return std::os::windows::process::ExitStatusExt::from_raw(code.cast_unsigned());
}

fn request() -> WriterRequest {
    WriterRequest {
        system: Some("You write cards.".into()),
        user: "The change.\0".into(),
        schema: Some(serde_json::json!({ "type": "object" })),
        model: Some("m1".into()),
        effort: Some("low".into()),
        timeout: Duration::from_secs(150),
        ..WriterRequest::default()
    }
}

fn args(command: &Command) -> Vec<&str> {
    command.get_args().map(|a| a.to_str().unwrap()).collect()
}

fn env(command: &Command) -> Vec<(&OsStr, Option<&OsStr>)> {
    let mut env: Vec<_> = command.get_envs().collect();
    env.sort();
    env
}

// @law: writer-has-no-tools
#[test]
fn the_claude_command_has_no_tools_a_schema_and_the_internal_mark() {
    let (command, stdin) = build_command(
        WriterKind::Claude,
        Path::new("/bin/claude"),
        Path::new("/w/card-writer"),
        &request(),
    );
    assert_eq!(command.get_program(), "/bin/claude");
    assert_eq!(
        args(&command),
        [
            "--tools",
            "",
            "--strict-mcp-config",
            "--safe-mode",
            "--no-session-persistence",
            "--model",
            "m1",
            "--effort",
            "low",
            "--system-prompt",
            "You write cards.",
            "--output-format",
            "json",
            "--json-schema",
            r#"{"type":"object"}"#,
            "-p"
        ]
    );
    // The prompt goes on standard input, without its NUL bytes.
    assert_eq!(stdin, "The change.");
    assert!(env(&command).contains(&(OsStr::new("PLOTKEEPER_INTERNAL"), Some(OsStr::new("1")))));
    assert_eq!(command.get_current_dir(), Some(Path::new("/w/card-writer")));
}

#[test]
fn agy_writes_with_its_own_model_when_the_setting_names_another_writers() {
    let asked = WriterRequest {
        model: Some("haiku".into()),
        ..request()
    };
    let (command, _) = build_command(
        WriterKind::Agy,
        Path::new("/bin/agy"),
        Path::new("/w/card-writer-agy"),
        &asked,
    );
    let args = args(&command);
    let at = args.iter().position(|a| *a == "--model").unwrap();
    assert_eq!(args[at + 1], "gemini-4-neon-low");
    assert!(!args.contains(&"--effort"));
    // A model it knows is kept, and so is a `claude` model of any id.
    assert_eq!(
        WriterKind::Agy.model("gemini-4-neon-high"),
        "gemini-4-neon-high"
    );
    assert_eq!(WriterKind::Claude.model("claude-x-9"), "claude-x-9");
}

// agy has no flag that turns its tools off, nor a read-only mode that answers plainly (`--mode plan` writes a plan
// instead): its lockout is the deny rules, one for every action type, which refused each write asked for (#1260).
// @law: writer-has-no-tools
#[test]
fn the_agy_command_takes_the_schema_runs_in_its_own_folder_and_is_marked_internal() {
    let (command, stdin) = build_command(
        WriterKind::Agy,
        Path::new("/bin/agy"),
        Path::new("/w/card-writer-agy"),
        &WriterRequest {
            model: Some("gemini-4-neon-medium".into()),
            ..request()
        },
    );
    assert_eq!(command.get_program(), "/bin/agy");
    assert_eq!(
        args(&command),
        [
            "--output-format",
            "json",
            "--json-schema",
            r#"{"type":"object"}"#,
            "--model",
            "gemini-4-neon-medium",
            "--effort",
            "low",
            "--settings",
            r#"{"permissions":{"deny":["write_file(*)","read_file(*)","command(*)","mcp(*)","read_url(*)","execute_url(*)"]}}"#,
            "--sandbox",
            "--disable-slash-commands",
            "--print-timeout",
            "3m",
        ]
    );
    // No system prompt flag: the system prompt leads the prompt. It is on standard input, as Windows takes no command line
    // over 32,767 characters and Linux no argument over 128 KiB.
    assert_eq!(stdin, "You write cards.\n\nThe change.");
    assert_eq!(
        env(&command),
        [(OsStr::new("PLOTKEEPER_INTERNAL"), Some(OsStr::new("1")))]
    );
    assert_eq!(
        command.get_current_dir(),
        Some(Path::new("/w/card-writer-agy"))
    );
}

/// `codex exec` as the writer builds it once the Codex in `folder` confirmed its locks.
fn codex_command(folder: &Path, request: &WriterRequest) -> (Command, String) {
    let codex = fake_codex(folder, "codex", &Behaviour::default());
    let locks = CodexLocks::default()
        .confirm(&codex, folder, false)
        .unwrap();
    let request = request.clear().unwrap();
    studio_understanding::codex_command(Path::new("/bin/codex"), folder, &request, &locks)
}

// No one flag turns Codex's tools off, so each goes by its own switch (#1674), which Codex confirmed first (`codex_locks.rs` has what
// it is asked). What is left runs in the read-only sandbox, without the user's config (and so without their MCP servers) or their
// rules, in an empty folder.
// @law: writer-has-no-tools
#[test]
fn the_codex_command_turns_its_tools_off_takes_the_schema_from_a_file_and_is_marked_internal() {
    let folder = tempfile::tempdir().unwrap();
    let (command, stdin) = codex_command(
        folder.path(),
        &WriterRequest {
            model: Some("gpt-5.6-luna".into()),
            ..request()
        },
    );
    assert_eq!(command.get_program(), "/bin/codex");
    let all = args(&command);
    let schema = all[all.iter().position(|a| *a == "--output-schema").unwrap() + 1];
    let common = "exec --skip-git-repo-check -s read-only --ephemeral --ignore-user-config --ignore-rules --json";
    let off = "--web-search disabled --no-subagents --disable shell_tool --disable hooks --disable view_image --disable apps \
        --disable image_generation --disable goals --disable sleep_tool --disable multi_agent_v2 --disable code_mode_host";
    assert_eq!(
        all.join(" "),
        format!("{common} --model gpt-5.6-luna --effort low --output-schema {schema} {off} -")
    );
    // The schema is a file in the neutral folder, and the prompt comes on standard input (`-`).
    assert!(Path::new(schema).starts_with(folder.path()), "{schema}");
    assert_eq!(
        std::fs::read_to_string(schema).unwrap(),
        r#"{"type":"object"}"#
    );
    // No system prompt flag: the system prompt leads the prompt.
    assert_eq!(stdin, "You write cards.\n\nThe change.");
    assert_eq!(
        env(&command),
        [(OsStr::new("PLOTKEEPER_INTERNAL"), Some(OsStr::new("1")))]
    );
    assert_eq!(command.get_current_dir(), Some(folder.path()));

    // Without a schema there is no schema file; a model it does not list (the default `haiku`) is its first.
    let (command, _) = codex_command(
        folder.path(),
        &WriterRequest {
            schema: None,
            model: Some("haiku".into()),
            effort: Some(String::new()),
            ..request()
        },
    );
    let args = args(&command).join(" ");
    let first = WriterKind::Codex.models()[0];
    assert_eq!(args, format!("{common} --model {first} {off} -"));
}

// Copilot's tools are turned off by an allow-list naming no tool, with its built-in MCP servers off (an empty list left
// them on in wave 1's trial, #369), it never stops to ask, and it runs in an empty folder. On Windows the prompt goes on
// standard input, with no `-p`: `copilot` is npm's `copilot.cmd` there, and std starts no batch file whose argument holds a
// newline.
// @law: writer-has-no-tools
#[test]
fn the_copilot_command_allows_no_tools_takes_the_prompt_as_an_argument_or_on_windows_on_stdin_and_is_marked_internal()
 {
    let (command, stdin) = build_command(
        WriterKind::Copilot,
        Path::new("/bin/copilot"),
        Path::new("/w/card-writer-copilot"),
        &WriterRequest {
            model: Some("gpt-6-astra".into()),
            ..request()
        },
    );
    assert_eq!(command.get_program(), "/bin/copilot");
    // No system prompt flag, and no schema flag: the system prompt leads the prompt.
    let prompt = "You write cards.\n\nThe change.";
    let (last, on_stdin) = if cfg!(windows) {
        (None, prompt)
    } else {
        (Some(["-p", prompt]), "")
    };
    let flags = [
        "-s",
        "--output-format=json",
        "--available-tools=none",
        "--disable-builtin-mcps",
        "--no-ask-user",
        "--model=gpt-6-astra",
    ];
    assert_eq!(
        args(&command),
        flags
            .into_iter()
            .chain(last.into_iter().flatten())
            .collect::<Vec<_>>()
    );
    assert_eq!(stdin, on_stdin);
    assert_eq!(
        env(&command),
        [(OsStr::new("PLOTKEEPER_INTERNAL"), Some(OsStr::new("1")))]
    );
    assert_eq!(
        command.get_current_dir(),
        Some(Path::new("/w/card-writer-copilot"))
    );
    // A model it does not list (the default `haiku`) is its first, and it takes no effort.
    let (command, _) = build_command(
        WriterKind::Copilot,
        Path::new("/bin/copilot"),
        Path::new("/w/card-writer-copilot"),
        &WriterRequest {
            model: Some("haiku".into()),
            ..request()
        },
    );
    let model = format!("--model={}", WriterKind::Copilot.models()[0]);
    // Its first is `auto`, Copilot's own pick: in wave 1's trial (#369) every named model failed on a plan that
    // runs `auto` ("Model \"claude-haiku-4.5\" is not available").
    assert_eq!(model, "--model=auto");
    assert!(
        args(&command).contains(&model.as_str()),
        "{:?}",
        args(&command)
    );
    assert!(WriterKind::Copilot.efforts().is_empty());
}

// Cursor's `agent` cannot turn its tools off: its lockout is ask mode, read-only, in an empty folder it trusts so that
// no prompt waits. On Windows the prompt goes on standard input: `agent` is Cursor's `agent.cmd` there, and std starts no
// batch file whose argument holds a newline.
// @law: writer-has-no-tools
#[test]
fn the_cursor_command_is_in_ask_mode_takes_the_prompt_as_an_argument_or_on_windows_on_stdin_and_is_marked_internal()
 {
    let (command, stdin) = build_command(
        WriterKind::Cursor,
        Path::new("/bin/agent"),
        Path::new("/w/card-writer-cursor"),
        &WriterRequest {
            model: Some("gpt-5.6-luna-low".into()),
            ..request()
        },
    );
    assert_eq!(command.get_program(), "/bin/agent");
    let prompt = "You write cards.\n\nThe change.";
    let (last, on_stdin) = if cfg!(windows) {
        (None, prompt)
    } else {
        (Some(prompt), "")
    };
    let flags = [
        "-p",
        "--output-format",
        "json",
        "--mode",
        "ask",
        "--trust",
        "--model",
        "gpt-5.6-luna-low",
    ];
    assert_eq!(
        args(&command),
        flags.into_iter().chain(last).collect::<Vec<_>>()
    );
    assert_eq!(stdin, on_stdin);
    assert_eq!(
        env(&command),
        [(OsStr::new("PLOTKEEPER_INTERNAL"), Some(OsStr::new("1")))]
    );
    assert_eq!(
        command.get_current_dir(),
        Some(Path::new("/w/card-writer-cursor"))
    );
    let (command, _) = build_command(
        WriterKind::Cursor,
        Path::new("/bin/agent"),
        Path::new("/w/card-writer-cursor"),
        &WriterRequest {
            model: Some("haiku".into()),
            ..request()
        },
    );
    let args = args(&command);
    let at = args.iter().position(|a| *a == "--model").unwrap();
    assert_eq!(args[at + 1], WriterKind::Cursor.models()[0]);
    assert!(WriterKind::Cursor.efforts().is_empty());
    // Ids `agent models` lists (CLI 2026.11.22, wave 1's trial #369): it has no bare `claude-haiku-5-5`, only ids
    // with their effort, and `auto` is the one a free plan runs.
    assert_eq!(
        WriterKind::Cursor.models(),
        ["auto", "claude-haiku-5-5-low", "gpt-5.6-luna-low"]
    );
}

#[test]
fn agys_own_timeout_covers_a_logged_out_agys_wait() {
    let writer =
        ClaudeWriter::new("/bin/claude".into(), "/w/card-writer".into()).with_kind(WriterKind::Agy);
    assert!(writer.timeout() > studio_understanding::AGY_LOGIN_WAIT);
    assert!(WriterKind::Agy.floor() > studio_understanding::AGY_LOGIN_WAIT);
    // Claude keeps its own.
    assert_eq!(WriterKind::Claude.timeout(), Duration::from_secs(300));
}

#[test]
fn the_summary_setting_chooses_the_writer_and_claude_is_the_default() {
    let setup: SummarySetup = serde_json::from_str(r#"{"model":"m","effort":""}"#).unwrap();
    assert_eq!(setup.writer, WriterKind::Claude);
    let setup: SummarySetup =
        serde_json::from_str(r#"{"model":"m","effort":"","writer":"agy"}"#).unwrap();
    assert_eq!(setup.writer, WriterKind::Agy);
    assert_eq!(SummarySetup::default().writer, WriterKind::Claude);
}

#[test]
fn a_writer_set_to_agy_builds_agy_commands_for_every_call_and_back() {
    let dir = Path::new("/w/card-writer");
    let writer = ClaudeWriter::new("/bin/claude".into(), dir.into());
    writer.use_writer(WriterKind::Agy);
    let (command, _) = writer.goal_command(&["a prompt"]).unwrap();
    assert_eq!(command.get_program(), "agy");
    assert_eq!(
        command.get_current_dir(),
        Some(Path::new("/w/card-writer-agy"))
    );
    assert!(args(&command).contains(&"--settings"));
    writer.use_writer(WriterKind::Claude);
    let (command, _) = writer.goal_command(&["a prompt"]).unwrap();
    assert_eq!(command.get_program(), "/bin/claude");
}

fn read(kind: WriterKind, schema: bool, code: i32, out: &str) -> Result<String, FailureKind> {
    read_reply(kind, schema, &exit(code), out)
        .map(|r| r.text)
        .map_err(|e| e.kind)
}

#[test]
fn a_claude_reply_is_its_text_and_with_a_schema_its_structured_output_and_usage() {
    assert_eq!(
        read(WriterKind::Claude, false, 0, "hello\n"),
        Ok("hello\n".into())
    );

    let envelope = r#"{"type":"result","is_error":false,"result":"pong","structured_output":{"answer":"pong"},"usage":{"input_tokens":12,"output_tokens":3}}"#;
    let reply = read_reply(WriterKind::Claude, true, &exit(0), envelope).unwrap();
    assert_eq!(reply.json, Some(serde_json::json!({ "answer": "pong" })));
    assert_eq!(reply.text, r#"{"answer":"pong"}"#);
    let usage = reply.usage.unwrap();
    assert_eq!((usage.input_tokens, usage.output_tokens), (12, 3));
}

#[test]
fn claudes_failures_are_told_apart() {
    let kind = |out: &str, code| read(WriterKind::Claude, false, code, out).unwrap_err();
    assert_eq!(
        kind("Not logged in · Please run /login", 1),
        FailureKind::NotLoggedIn
    );
    assert_eq!(kind("Claude usage limit reached", 1), FailureKind::Quota);
    assert_eq!(kind("API Error: 429 rate limit", 1), FailureKind::Quota);
    assert_eq!(kind("", 0), FailureKind::Empty);
    assert_eq!(kind("   \n", 0), FailureKind::Empty);
    assert_eq!(kind("boom", 3), FailureKind::Other);

    // With a schema the failure is in the envelope, whose subtype stays "success".
    let envelope = r#"{"subtype":"success","is_error":true,"result":"Not logged in · Please run /login","terminal_reason":"api_error"}"#;
    assert_eq!(
        read(WriterKind::Claude, true, 1, envelope),
        Err(FailureKind::NotLoggedIn)
    );
}

#[test]
fn an_agy_reply_is_its_structured_output_with_usage() {
    let out = r#"{"conversation_id":"c","status":"SUCCESS","response":"pong\n{\"answer\":\"pong\"}\n","structured_output":{"answer":"pong"},"usage":{"input_tokens":20,"output_tokens":5,"total_tokens":25}}"#;
    let reply = read_reply(WriterKind::Agy, true, &exit(0), out).unwrap();
    assert_eq!(reply.json, Some(serde_json::json!({ "answer": "pong" })));
    assert_eq!(reply.text, r#"{"answer":"pong"}"#);
    assert_eq!(reply.usage.map(|u| u.output_tokens), Some(5));

    // With no schema its `response` is the text.
    let out = r#"{"status":"SUCCESS","response":"plain words"}"#;
    assert_eq!(
        read(WriterKind::Agy, false, 0, out),
        Ok("plain words".into())
    );
}

#[test]
fn agys_failures_are_told_apart() {
    let kind = |out: &str, code| read(WriterKind::Agy, true, code, out).unwrap_err();
    // Logged out: an OAuth URL, then JSON with an error, which the exit code may not show.
    let logged_out = "Open https://accounts.example/oauth to sign in\n{\"status\":\"ERROR\",\"error\":\"authentication failed or timed out\",\"finished_reason\":\"error\"}";
    assert_eq!(kind(logged_out, 0), FailureKind::NotLoggedIn);
    assert_eq!(kind(logged_out, 1), FailureKind::NotLoggedIn);
    assert_eq!(
        kind(
            r#"{"status":"ERROR","error":"RESOURCE_EXHAUSTED: quota"}"#,
            1
        ),
        FailureKind::Quota
    );
    assert_eq!(kind("429 Too Many Requests", 1), FailureKind::Quota);
    // `--print-timeout` hit.
    assert_eq!(kind("", 3), FailureKind::Timeout);
    assert_eq!(kind("", 0), FailureKind::Empty);
    assert_eq!(
        kind(r#"{"status":"SUCCESS","response":""}"#, 0),
        FailureKind::Empty
    );
    assert_eq!(kind("segfault", 139), FailureKind::Other);
}

// What `codex exec --json` printed, as a real run printed it (codex-cli 0.171.0).
const CODEX_OK: &str = r#"{"type":"thread.started","thread_id":"t"}
{"type":"turn.started"}
{"type":"item.completed","item":{"id":"item_0","type":"agent_message","text":"{\"answer\":\"pong\"}"}}
{"type":"turn.completed","usage":{"input_tokens":14574,"cached_input_tokens":0,"output_tokens":15,"reasoning_output_tokens":0}}
"#;

#[test]
fn a_codex_reply_is_its_last_agent_message_with_usage() {
    let reply = read_reply(WriterKind::Codex, true, &exit(0), CODEX_OK).unwrap();
    assert_eq!(reply.text, r#"{"answer":"pong"}"#);
    assert_eq!(reply.json, Some(serde_json::json!({ "answer": "pong" })));
    let usage = reply.usage.unwrap();
    assert_eq!((usage.input_tokens, usage.output_tokens), (14574, 15));

    // With no schema the message is the text, and a warning item before it is no reply.
    let out = r#"{"type":"item.completed","item":{"id":"item_0","type":"error","message":"Model metadata not found."}}
{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"first"}}
{"type":"item.completed","item":{"id":"item_2","type":"agent_message","text":"plain words"}}
{"type":"turn.completed","usage":{"input_tokens":3,"output_tokens":2}}"#;
    let reply = read_reply(WriterKind::Codex, false, &exit(0), out).unwrap();
    assert_eq!((reply.text.as_str(), reply.json), ("plain words", None));
}

#[test]
fn codexs_failures_are_told_apart() {
    let kind = |out: &str, code| read(WriterKind::Codex, true, code, out).unwrap_err();
    // Logged out: it retries, then the turn fails with a 401.
    let logged_out = r#"{"type":"thread.started","thread_id":"t"}
{"type":"error","message":"Reconnecting... 5/5 (unexpected status 401 Unauthorized: Missing bearer or basic authentication in header)"}
{"type":"turn.failed","error":{"message":"unexpected status 401 Unauthorized: Missing bearer or basic authentication in header"}}"#;
    assert_eq!(kind(logged_out, 1), FailureKind::NotLoggedIn);
    let limit = r#"{"type":"turn.failed","error":{"message":"You've hit your usage limit. Try again later."}}"#;
    assert_eq!(kind(limit, 1), FailureKind::Quota);
    // A failed turn is a failure whatever the exit code says.
    assert_eq!(kind(limit, 0), FailureKind::Quota);
    let unsupported = r#"{"type":"error","message":"The 'x' model is not supported when using Codex with a ChatGPT account."}
{"type":"turn.failed","error":{"message":"The 'x' model is not supported when using Codex with a ChatGPT account."}}"#;
    assert_eq!(kind(unsupported, 1), FailureKind::Other);
    // A bad `CODEX_HOME` prints its error on standard error only.
    assert_eq!(kind("", 1), FailureKind::Other);
    assert_eq!(kind("", 0), FailureKind::Empty);
    let silent = r#"{"type":"turn.started"}
{"type":"turn.completed","usage":{"input_tokens":3,"output_tokens":0}}"#;
    assert_eq!(kind(silent, 0), FailureKind::Empty);
    // A tool used comes before any other failure, and before a reply.
    let used = r#"{"type":"item.completed","item":{"type":"web_search","query":"x"}}"#;
    for end in [limit, CODEX_OK] {
        assert_eq!(kind(&format!("{used}\n{end}"), 0), FailureKind::Locks);
    }
    // What it said reaches the log line, not the page.
    let error = read_reply(WriterKind::Codex, true, &exit(1), limit).unwrap_err();
    assert!(error.to_string().contains("usage limit"), "{error}");
    assert!(
        !error.reason().contains("usage limit"),
        "{}",
        error.reason()
    );
}

// What `copilot -p -s --output-format=json` printed in wave 1's trial (#369), Copilot CLI 1.0.114, cut to the records
// the reading meets: a reasoning `assistant.message` with no content, then the final one. The reply is the last
// `assistant.message`'s content; output with no JSON line at all (`-s` printing the reply alone) is the reply.
const COPILOT_OK: &str = r#"{"type":"session.start","data":{"sessionId":"bb32729f","version":1,"producer":"copilot-agent","copilotVersion":"1.0.114"},"id":"64d5","timestamp":"2026-11-24T09:16:42.896Z","parentId":null}
{"type":"session.model_change","data":{"source":"startup","contextTier":null,"newModel":"auto","reasoningEffort":null},"id":"88e5","timestamp":"2026-11-24T09:16:45.124Z","parentId":"64d5"}
{"type":"assistant.message_delta","data":{"messageId":"1071","deltaContent":"{\""},"id":"a1","timestamp":"2026-11-24T09:16:46.000Z","parentId":"88e5"}
{"type":"assistant.message","data":{"messageId":"0b74","model":"gpt-6-luna","providerId":"copilot","content":"","toolRequests":[]},"id":"a2","timestamp":"2026-11-24T09:16:46.100Z","parentId":"88e5"}
{"type":"assistant.message","data":{"messageId":"1071","model":"mai-code-2-flash","providerId":"copilot","content":"{\"answer\":\"pong\"}","toolRequests":[],"phase":"final_answer"},"id":"a3","timestamp":"2026-11-24T09:16:46.200Z","parentId":"88e5"}
{"type":"assistant.turn_end","data":{"turnId":"0"},"id":"a4","timestamp":"2026-11-24T09:16:46.300Z","parentId":"a3"}
{"type":"assistant.idle","data":{},"id":"a5","timestamp":"2026-11-24T09:16:46.400Z","parentId":"a4"}
{"type":"result","data":null}
"#;

// A model the plan lacks, as wave 1's trial (#369) printed it: a `session.error`, exit 1.
const COPILOT_NO_MODEL: &str = r#"{"type":"session.error","data":{"errorType":"query","message":"Execution failed: Model \"claude-haiku-4.5\" is not available."}}"#;

#[test]
fn a_copilot_reply_is_its_last_assistant_message_and_the_object_is_read_from_its_text() {
    let reply = read_reply(WriterKind::Copilot, true, &exit(0), COPILOT_OK).unwrap();
    assert_eq!(reply.text, r#"{"answer":"pong"}"#);
    // No schema flag: the object is taken from the text, and the caller checks it.
    assert_eq!(reply.json, Some(serde_json::json!({ "answer": "pong" })));
    assert_eq!(reply.usage, None);

    let out = r#"{"type":"assistant.message","data":{"content":"first"}}
{"type":"assistant.message","data":{"content":"Here it is: {\"answer\":\"pong\"}"}}"#;
    let reply = read_reply(WriterKind::Copilot, true, &exit(0), out).unwrap();
    assert_eq!(reply.json, Some(serde_json::json!({ "answer": "pong" })));
    let reply = read_reply(WriterKind::Copilot, false, &exit(0), "plain words\n").unwrap();
    assert_eq!((reply.text.as_str(), reply.json), ("plain words\n", None));
}

#[test]
fn copilots_failures_are_told_apart() {
    let kind = |out: &str, code| read(WriterKind::Copilot, true, code, out).unwrap_err();
    let error =
        |message: &str| format!(r#"{{"type":"session.error","data":{{"message":"{message}"}}}}"#);
    assert_eq!(
        kind(&error("Not authenticated. Run copilot login."), 1),
        FailureKind::NotLoggedIn
    );
    assert_eq!(
        kind(&error("You have exceeded your rate limit."), 1),
        FailureKind::Quota
    );
    // An error record is a failure whatever the exit code says.
    assert_eq!(kind(&error("quota exceeded"), 0), FailureKind::Quota);
    assert_eq!(kind(COPILOT_NO_MODEL, 1), FailureKind::Other);
    assert_eq!(kind("Error: Not logged in", 1), FailureKind::NotLoggedIn);
    // Its docs: non-zero when interrupted or the final response is empty.
    assert_eq!(kind("", 1), FailureKind::Other);
    assert_eq!(kind("", 0), FailureKind::Empty);
    let silent = r#"{"type":"assistant.message","data":{"content":"  "}}
{"type":"session.idle","data":{}}"#;
    assert_eq!(kind(silent, 0), FailureKind::Empty);
    let error = read_reply(
        WriterKind::Copilot,
        true,
        &exit(1),
        &error("rate limit for gpt-x"),
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("rate limit for gpt-x"),
        "{error}"
    );
    assert!(!error.reason().contains("gpt-x"), "{}", error.reason());
}

// `agent -p --output-format json`'s one object, as Cursor's CLI 2026.11.22 printed it in wave 1's trial (#369).
const CURSOR_OK: &str = r#"{"type":"result","subtype":"success","is_error":false,"duration_ms":6560,"duration_api_ms":6560,"result":"{\"answer\":\"pong\"}","session_id":"c8174df9","request_id":"a01f0297","usage":{"inputTokens":8801,"outputTokens":40,"cacheReadTokens":3968,"cacheWriteTokens":0,"reasoningTokens":29}}"#;

#[test]
fn a_cursor_reply_is_its_result_and_the_object_is_read_from_its_text() {
    let reply = read_reply(WriterKind::Cursor, true, &exit(0), CURSOR_OK).unwrap();
    assert_eq!(reply.text, r#"{"answer":"pong"}"#);
    assert_eq!(reply.json, Some(serde_json::json!({ "answer": "pong" })));
    // Its usage is in camelCase.
    assert_eq!(
        reply.usage,
        Some(Usage {
            input_tokens: 8801,
            output_tokens: 40
        })
    );
    let out = r#"{"type":"result","subtype":"success","is_error":false,"result":"plain words"}"#;
    assert_eq!(
        read(WriterKind::Cursor, false, 0, out),
        Ok("plain words".into())
    );
}

#[test]
fn cursors_failures_are_told_apart() {
    // On failure it exits non-zero with a message on standard error and no JSON; the writer classifies that failure by
    // standard error (read here as the output, as `read_reply` takes one text).
    let kind = |out: &str, code| read(WriterKind::Cursor, true, code, out).unwrap_err();
    assert_eq!(
        kind("Error: Not authenticated", 1),
        FailureKind::NotLoggedIn
    );
    assert_eq!(
        kind("Error: You've hit your usage limit", 1),
        FailureKind::Quota
    );
    assert_eq!(
        kind("Error: headless mode is disabled by your team", 1),
        FailureKind::Other
    );
    assert_eq!(kind("", 1), FailureKind::Other);
    assert_eq!(kind("", 0), FailureKind::Empty);
    let empty = r#"{"type":"result","subtype":"success","is_error":false,"result":""}"#;
    assert_eq!(kind(empty, 0), FailureKind::Empty);
    let error =
        r#"{"type":"result","subtype":"error","is_error":true,"result":"Not authenticated"}"#;
    assert_eq!(kind(error, 1), FailureKind::NotLoggedIn);
}

#[test]
fn a_program_that_is_not_installed_and_one_that_hangs_are_typed_failures() {
    let dir = tempfile::tempdir().unwrap();
    let writer = ClaudeWriter::new(dir.path().join("none"), dir.path().into())
        .with_agy(dir.path().join("no-agy"), dir.path().into())
        .with_codex(dir.path().join("no-codex"), dir.path().into())
        .with_copilot(dir.path().join("no-copilot"), dir.path().into())
        .with_cursor(dir.path().join("no-agent"), dir.path().into());
    let request = WriterRequest {
        user: "x".into(),
        timeout: Duration::from_secs(5),
        ..WriterRequest::default()
    };
    // An HTTP writer runs no program: its failures are read in `http_writer.rs`.
    for kind in WriterKind::ALL.into_iter().filter(|kind| !kind.http()) {
        let writer_kind = kind;
        writer.use_writer(writer_kind);
        let error = writer.complete(&request).unwrap_err();
        assert_eq!(error.kind, FailureKind::NotInstalled, "{kind:?}");
        assert_eq!(error.program, kind.program());
        // One line, whose program output stays after the first quote.
        assert_eq!(error.to_string().lines().count(), 1);
    }

    let hang = fake(
        dir.path(),
        "hang",
        &Behaviour {
            wait: Duration::from_secs(20),
            ..Default::default()
        },
    );
    let writer = ClaudeWriter::new(hang, dir.path().into());
    let request = WriterRequest {
        timeout: Duration::from_millis(200),
        ..request
    };
    let error = writer.complete(&request).unwrap_err();
    assert_eq!(error.kind, FailureKind::Timeout);
}

#[test]
fn the_failure_notice_says_summaries_are_off_and_gives_each_writer_its_own_fix() {
    let notice = |kind, program| {
        studio_understanding::WriterError {
            kind,
            program,
            detail: String::new(),
        }
        .notice()
    };
    for kind in [FailureKind::NotLoggedIn, FailureKind::NotInstalled] {
        let agy = notice(kind, "agy");
        assert!(agy.starts_with("Summaries are off: `agy` "), "{agy}");
        assert!(!agy.contains("Claude"), "{agy}");
        let claude = notice(kind, "claude");
        assert!(
            claude.starts_with("Summaries are off: `claude` "),
            "{claude}"
        );
        assert!(
            claude.contains("claude") && !claude.contains("agy"),
            "{claude}"
        );
    }
    assert!(notice(FailureKind::NotLoggedIn, "agy").contains("Log in to `agy`"));
    assert!(notice(FailureKind::NotInstalled, "agy").contains("Antigravity CLI"));
    assert!(notice(FailureKind::NotLoggedIn, "claude").contains("/login"));
    assert!(notice(FailureKind::NotInstalled, "claude").contains("Install Claude Code"));
    for kind in [FailureKind::NotLoggedIn, FailureKind::NotInstalled] {
        let codex = notice(kind, "codex");
        assert!(codex.starts_with("Summaries are off: `codex` "), "{codex}");
        assert!(
            !codex.contains("Claude") && !codex.contains("agy"),
            "{codex}"
        );
    }
    assert!(notice(FailureKind::NotLoggedIn, "codex").contains("`codex login`"));
    assert!(notice(FailureKind::NotInstalled, "codex").contains("Install the Codex CLI"));
    for (program, login, install) in [
        (
            "copilot",
            "`copilot login`",
            "Install the GitHub Copilot CLI",
        ),
        ("agent", "`agent login`", "Install the Cursor CLI"),
    ] {
        for kind in [FailureKind::NotLoggedIn, FailureKind::NotInstalled] {
            let line = notice(kind, program);
            assert!(
                line.starts_with(&format!("Summaries are off: `{program}` ")),
                "{line}"
            );
            assert!(!line.contains("Claude") && !line.contains("agy"), "{line}");
        }
        assert!(notice(FailureKind::NotLoggedIn, program).contains(login));
        assert!(notice(FailureKind::NotInstalled, program).contains(install));
    }
    // The quota fix points at the page's Settings panel, where the writer is picked now (#387), not at a hand-edited file.
    let quota = notice(FailureKind::Quota, "claude");
    assert!(
        !quota.contains("settings.json") && quota.contains("in Settings"),
        "{quota}"
    );
}

/// A login shell that runs the real `command -v` with only the fixture's programs on PATH.
// Unix only: Windows does not use a login shell for writer discovery (#942).
#[cfg(unix)]
fn faked_path(dir: &Path, programs: &[&str]) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for name in programs {
        std::fs::write(bin.join(name), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let shell = dir.join("login-shell");
    std::fs::write(
        &shell,
        format!(
            "#!/bin/sh\nPATH='{}'\nexport PATH\nexec /bin/sh -c \"$2\"\n",
            bin.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
    shell
}

// Unix only: writers are found through a login shell's `command -v`, which Windows never asks (#942).
#[cfg(unix)]
#[test]
fn the_writers_found_are_the_ones_command_v_finds_in_their_order() {
    let dir = tempfile::tempdir().unwrap();
    let found = |programs: &[&str]| {
        let dir = dir.path().join(programs.join("-"));
        let shell = faked_path(&dir, programs);
        studio_understanding::found_writers(&shell)
            .into_iter()
            .map(|w| (w.kind, w.found))
            .collect::<Vec<_>>()
    };
    use WriterKind::{Agy, Anthropic, Claude, Codex, Copilot, Cursor, OpenAI};
    assert_eq!(
        found(&["agy"]),
        [
            (Anthropic, false),
            (OpenAI, false),
            (Claude, false),
            (Codex, false),
            (Agy, true),
            (Copilot, false),
            (Cursor, false)
        ]
    );
    assert_eq!(
        found(&["claude", "agy"]),
        [
            (Anthropic, false),
            (OpenAI, false),
            (Claude, true),
            (Codex, false),
            (Agy, true),
            (Copilot, false),
            (Cursor, false)
        ]
    );
    assert_eq!(
        found(&["codex"]),
        [
            (Anthropic, false),
            (OpenAI, false),
            (Claude, false),
            (Codex, true),
            (Agy, false),
            (Copilot, false),
            (Cursor, false)
        ]
    );
    // Cursor's program is `agent`.
    assert_eq!(
        found(&["copilot", "agent"]),
        [
            (Anthropic, false),
            (OpenAI, false),
            (Claude, false),
            (Codex, false),
            (Agy, false),
            (Copilot, true),
            (Cursor, true)
        ]
    );
    assert_eq!(
        found(&[]),
        [
            (Anthropic, false),
            (OpenAI, false),
            (Claude, false),
            (Codex, false),
            (Agy, false),
            (Copilot, false),
            (Cursor, false)
        ]
    );
    // An API-key writer runs no program, so none named `anthropic` makes it found: the server says whether its key is set.
    assert_eq!(found(&["anthropic"])[0], (Anthropic, false));
    assert_eq!(found(&["openai"])[1], (OpenAI, false));
    // Each writer brings its name, models and efforts for the page.
    let shell = faked_path(&dir.path().join("lists"), &["claude"]);
    let writers = studio_understanding::found_writers(&shell);
    assert_eq!(writers[0].name, "Anthropic API key");
    assert_eq!(writers[0].models, WriterKind::Anthropic.models());
    assert_eq!(writers[1].name, "OpenAI-compatible API");
    assert_eq!(writers[1].efforts, ["", "low", "medium", "high"]);
    assert_eq!(writers[2].name, "Claude");
    assert_eq!(writers[2].models, WriterKind::Claude.models());
    assert!(writers[2].efforts.contains(&"low"));
    assert_eq!(writers[3].name, "Codex");
    assert!(writers[3].models.contains(&"gpt-6-luna"));
    assert_eq!(writers[3].efforts, ["", "low", "medium", "high"]);
    assert_eq!(writers[4].name, "Antigravity");
    assert_eq!(writers[4].reason, None);
    assert!(
        writers[4].efforts.is_empty(),
        "agy's effort is part of its model id"
    );
    assert_eq!((writers[5].name, writers[6].name), ("Copilot", "Cursor"));
    assert!(writers[5].models.contains(&"claude-haiku-4.5"));
    assert!(writers[6].models.contains(&"auto"));
    assert!(writers[5].efforts.is_empty() && writers[6].efforts.is_empty());
}

#[test]
fn a_test_of_codex_passes_or_fails_with_a_typed_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let codex = fake_codex(
        dir.path(),
        "codex",
        &Behaviour {
            stdout: CODEX_OK.into(),
            ..Default::default()
        },
    );
    let writer = ClaudeWriter::new(dir.path().join("no-claude"), dir.path().into())
        .with_codex(codex, dir.path().into());
    assert_eq!(writer.test(WriterKind::Codex, "gpt-6-luna", "low"), Ok(()));
    fake_codex(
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
    let error = writer
        .test(WriterKind::Codex, "gpt-6-luna", "")
        .unwrap_err();
    assert_eq!(error.kind, FailureKind::NotLoggedIn);
    assert!(
        error.reason().contains("`codex login`"),
        "{}",
        error.reason()
    );
}

#[test]
fn a_test_of_copilot_passes_or_fails_with_a_typed_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let copilot = fake(
        dir.path(),
        "copilot",
        &Behaviour {
            stdout: COPILOT_OK.into(),
            ..Default::default()
        },
    );
    let writer = ClaudeWriter::new(dir.path().join("no-claude"), dir.path().into())
        .with_copilot(copilot, dir.path().into());
    assert_eq!(
        writer.test(WriterKind::Copilot, "claude-haiku-4.5", ""),
        Ok(())
    );
    fake(
        dir.path(),
        "copilot",
        &Behaviour {
            stdout: r#"{"type":"session.error","data":{"message":"Not authenticated"}}"#.into(),
            code: 1,
            ..Default::default()
        },
    );
    let error = writer
        .test(WriterKind::Copilot, "claude-haiku-4.5", "")
        .unwrap_err();
    assert_eq!(error.kind, FailureKind::NotLoggedIn);
    assert!(
        error.reason().contains("`copilot login`"),
        "{}",
        error.reason()
    );
}

#[test]
fn a_test_of_cursor_passes_or_fails_with_a_typed_outcome_read_from_standard_error() {
    let dir = tempfile::tempdir().unwrap();
    let agent = fake(
        dir.path(),
        "agent",
        &Behaviour {
            stdout: CURSOR_OK.into(),
            ..Default::default()
        },
    );
    let writer = ClaudeWriter::new(dir.path().join("no-claude"), dir.path().into())
        .with_cursor(agent, dir.path().into());
    assert_eq!(writer.test(WriterKind::Cursor, "auto", ""), Ok(()));
    // Cursor writes its failure on standard error only.
    fake(
        dir.path(),
        "agent",
        &Behaviour {
            stderr: "Error: Not authenticated".into(),
            code: 1,
            ..Default::default()
        },
    );
    let error = writer.test(WriterKind::Cursor, "auto", "").unwrap_err();
    assert_eq!(error.kind, FailureKind::NotLoggedIn);
    assert!(
        error.reason().contains("`agent login`"),
        "{}",
        error.reason()
    );
    fake(
        dir.path(),
        "agent",
        &Behaviour {
            stderr: "Error: You hit your usage limit".into(),
            code: 1,
            ..Default::default()
        },
    );
    let error = writer.test(WriterKind::Cursor, "auto", "").unwrap_err();
    assert_eq!(error.kind, FailureKind::Quota);
}

/// A prompt with newlines, quotes, `%` and `^` reaches the writer whole. On Windows it goes on standard input, through a
/// launcher shaped as the writer's own, which ends in `node.exe`: Cursor's `agent.cmd` starts Windows PowerShell on
/// `cursor-agent.ps1`, and npm's `copilot.cmd` starts `node.exe` on Copilot's loader. Elsewhere it is the last argument.
#[test]
fn a_prompt_with_newlines_quotes_percent_and_caret_reaches_the_writer_whole() {
    let prompt =
        "Line one.\n\nSay \"hi\" and 'bye', 100% ^caret^ & | < > %PATH% !x! é שלום\nlast line";
    let cursor = "@echo off\r\n%SystemRoot%\\System32\\WindowsPowerShell\\v1.0\\powershell.exe -NoProfile \
        -ExecutionPolicy Bypass -File \"%~dp0cursor-agent.ps1\" %*\r\n";
    // npm's cmd-shim, as `npm install --global @github/copilot` writes it.
    let copilot = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\n\
        CALL :find_dp0\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n\
        )\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \
        \"%dp0%\\node_modules\\@github\\copilot\\npm-loader.js\" %*\r\n";
    for (kind, reply, launcher, windows_last) in [
        (WriterKind::Cursor, CURSOR_OK, cursor, "auto"),
        (WriterKind::Copilot, COPILOT_OK, copilot, "--model=auto"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) {
            "node"
        } else {
            kind.program()
        };
        let reply = Behaviour {
            stdout: reply.into(),
            record: true,
            ..Default::default()
        };
        let real = fake(dir.path(), name, &reply);
        let program = if cfg!(windows) {
            let cmd = dir.path().join(format!("{}.cmd", kind.program()));
            std::fs::write(&cmd, launcher).unwrap();
            let script = "& \"$PSScriptRoot\\node.exe\" $args\r\nexit $LASTEXITCODE\r\n";
            std::fs::write(dir.path().join("cursor-agent.ps1"), script).unwrap();
            cmd
        } else {
            real.clone()
        };
        let writer = ClaudeWriter::new(dir.path().join("no-claude"), dir.path().into());
        let writer = match kind {
            WriterKind::Cursor => writer.with_cursor(program, dir.path().into()),
            _ => writer.with_copilot(program, dir.path().into()),
        }
        .with_kind(kind);
        let request = WriterRequest {
            system: None,
            user: prompt.into(),
            schema: None,
            ..request()
        };
        let reply = writer.complete(&request);
        assert!(reply.is_ok(), "{kind:?}: {reply:?}");

        let call = calls(&real).pop().unwrap();
        let (last, stdin) = (call.args.last().map(String::as_str), call.stdin.as_str());
        if cfg!(windows) {
            assert_eq!((last, stdin), (Some(windows_last), prompt), "{kind:?}");
        } else {
            assert_eq!((last, stdin), (Some(prompt), ""), "{kind:?}");
        }
    }
}

#[test]
fn a_cursor_reply_is_read_from_standard_output_whatever_standard_error_says() {
    let dir = tempfile::tempdir().unwrap();
    let reply =
        r#"{"type":"result","subtype":"success","is_error":false,"result":"Ship the writer."}"#;
    let agent = fake(
        dir.path(),
        "agent",
        &Behaviour {
            stdout: reply.into(),
            stderr: "warning: {x} is deprecated\nnote: {y}".into(),
            ..Default::default()
        },
    );
    let writer = ClaudeWriter::new(dir.path().join("no-claude"), dir.path().into())
        .with_cursor(agent, dir.path().into());
    writer.use_writer(WriterKind::Cursor);
    assert_eq!(writer.goal(&["Ship it."]), Ok("Ship the writer.".into()));
}

// Unix only: writers are found through a login shell's `command -v`, which Windows never asks (#942).
#[cfg(unix)]
#[test]
fn a_writer_beside_the_log_knows_whether_the_login_shell_found_claude() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("events.jsonl");
    let without = faked_path(&dir.path().join("without"), &["agy"]);
    let with = faked_path(&dir.path().join("with"), &["claude"]);
    // SAFETY: nextest runs each test in its own process, so no other thread reads the environment.
    unsafe { std::env::set_var("SHELL", &without) };
    assert!(!ClaudeWriter::beside(&log).unwrap().claude_found());
    // SAFETY: as above.
    unsafe { std::env::set_var("SHELL", &with) };
    assert!(ClaudeWriter::beside(&log).unwrap().claude_found());
}

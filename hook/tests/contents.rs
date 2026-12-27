//! What the log and a permission request keep of a call that names a secret-named file: the file, never its text.
use crate::common::{feed, hook, logged_text, scratch, untimed};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
};
use studio_core::{Outcome, Studio};

/// The text each call below plants in every field that can repeat the file's.
const PLANTED: &str = "planted-4711-value";
const ENV: &str = "/work/app/.env.local";
const SESSION: &str = "s-1";

/// A call as its agent reports it, and what the log keeps of it.
struct Call {
    name: &'static str,
    tool: &'static str,
    input: Value,
    /// The fields its end's payload adds.
    end: Value,
    outcome: Outcome,
    /// `input` in the log, but for `studio_not_kept`.
    kept: Value,
    /// `end` in the log.
    end_kept: Value,
    /// The file its row in the session names.
    file: Option<&'static str>,
}

fn call(
    name: &'static str,
    (tool, input, kept): (&'static str, Value, Value),
    (end, end_kept): (Value, Value),
    file: Option<&'static str>,
) -> Call {
    Call {
        name,
        tool,
        input,
        end,
        outcome: Outcome::Succeeded,
        kept,
        end_kept,
        file,
    }
}

fn failed(call: Call) -> Call {
    Call {
        outcome: Outcome::Failed { exit_code: None },
        ..call
    }
}

/// A patch whose second file is `ENV`, which its last hunk moves, and the lines of it the log keeps.
fn patch() -> (String, &'static str) {
    let patch = format!(
        "*** Begin Patch\n*** Update File: /work/app/a.rs\n@@\n-one {PLANTED}\n+two\n*** Update File: {ENV}\n\
         *** Move to: /work/app/.env.old\n@@\n-KEY={PLANTED}\n+KEY=x\n*** End Patch"
    );
    let kept = "*** Update File: /work/app/a.rs\n*** Update File: /work/app/.env.local\n*** Move to: /work/app/.env.old";
    (patch, kept)
}

#[allow(
    clippy::too_many_lines,
    reason = "one table, each agent's own shapes side by side"
)]
fn calls(agent: &str) -> Vec<Call> {
    let text = format!("KEY={PLANTED}\n");
    let (patch, headers) = patch();
    let env = Some(ENV);
    match agent {
        "claude" => vec![
            call(
                "write",
                (
                    "Write",
                    json!({ "file_path": ENV, "content": text }),
                    json!({ "file_path": ENV }),
                ),
                (
                    json!({ "tool_response": { "type": "create", "filePath": ENV, "content": text,
                        "structuredPatch": [{ "oldStart": 1, "lines": [text] }], "originalFile": text,
                        "userModified": false } }),
                    json!({ "tool_response": { "filePath": ENV, "userModified": false } }),
                ),
                env,
            ),
            call(
                "edit",
                (
                    "Edit",
                    json!({ "file_path": ENV, "old_string": text, "new_string": "", "replace_all": true }),
                    json!({ "file_path": ENV, "replace_all": true }),
                ),
                (
                    json!({ "duration_ms": 6, "tool_response": { "filePath": ENV, "oldString": text, "newString": "",
                        "structuredPatch": [{ "oldStart": 1, "lines": [text] }], "replaceAll": true,
                        "gitDiff": { "filename": ".env.local", "additions": 1, "patch": text } } }),
                    json!({ "duration_ms": 6, "tool_response": { "filePath": ENV, "replaceAll": true,
                        "gitDiff": { "filename": ".env.local", "additions": 1 } } }),
                ),
                env,
            ),
            call(
                "several edits",
                (
                    "MultiEdit",
                    json!({ "file_path": ENV, "edits": [
                        { "old_string": text, "new_string": "a", "replace_all": false }] }),
                    json!({ "file_path": ENV }),
                ),
                (json!({ "tool_response": text }), json!({})),
                env,
            ),
            failed(call(
                "failed edit",
                (
                    "Edit",
                    json!({ "file_path": ENV, "old_string": text, "new_string": "b" }),
                    json!({ "file_path": ENV }),
                ),
                (
                    json!({ "error": format!("String to replace not found in file.\nString: {text}"),
                        "is_interrupt": false }),
                    json!({ "error": "contents not kept", "is_interrupt": false }),
                ),
                env,
            )),
            Call {
                outcome: Outcome::Rejected,
                ..call(
                    "write the user refused",
                    (
                        "Write",
                        json!({ "file_path": ENV, "content": text }),
                        json!({ "file_path": ENV }),
                    ),
                    (
                        json!({ "error": format!("The user doesn't want to proceed with this tool use. Not {text}") }),
                        json!({ "error": "The user doesn't want to proceed: contents not kept" }),
                    ),
                    env,
                )
            },
            call(
                "read",
                (
                    "Read",
                    json!({ "file_path": ENV, "offset": 3 }),
                    json!({ "file_path": ENV, "offset": 3 }),
                ),
                (
                    json!({ "tool_response": { "type": "text",
                        "file": { "filePath": ENV, "content": text, "numLines": 1 } } }),
                    json!({ "tool_response": { "file": { "filePath": ENV, "numLines": 1 } } }),
                ),
                env,
            ),
            call(
                "search in the file",
                (
                    "Grep",
                    json!({ "pattern": PLANTED, "path": ENV, "output_mode": "content", "-n": true }),
                    json!({ "path": ENV, "-n": true }),
                ),
                (
                    json!({ "tool_response": { "mode": "content", "filenames": [], "content": text,
                        "numLines": 1 } }),
                    json!({ "tool_response": { "numLines": 1 } }),
                ),
                env,
            ),
            call(
                "search by a filter that names it",
                (
                    "Grep",
                    json!({ "pattern": PLANTED, "path": "/work/app", "glob": ".env*" }),
                    json!({ "path": "/work/app", "glob": ".env*" }),
                ),
                (
                    json!({ "tool_response": { "content": text } }),
                    json!({ "tool_response": {} }),
                ),
                Some("/work/app"),
            ),
            call(
                "relative path of an MCP tool",
                (
                    "mcp__filesystem__write_file",
                    json!({ "path": "app/.ENV.local", "content": text }),
                    json!({ "path": "app/.ENV.local" }),
                ),
                (
                    json!({ "tool_response": [{ "type": "text", "text": text }] }),
                    json!({}),
                ),
                Some("app/.ENV.local"),
            ),
            call(
                "Windows path",
                (
                    "Write",
                    json!({ "file_path": r"C:\w\app\.env.local", "content": text }),
                    json!({ "file_path": r"C:\w\app\.env.local" }),
                ),
                (json!({}), json!({})),
                Some("C:/w/app/.env.local"),
            ),
            call(
                "path from the home folder",
                (
                    "Write",
                    json!({ "file_path": "~/.npmrc", "content": text }),
                    json!({ "file_path": "~/.npmrc" }),
                ),
                (json!({}), json!({})),
                Some("~/.npmrc"),
            ),
            call(
                "file address",
                (
                    "mcp__ide__write",
                    json!({ "uri": "file:///work/app/.env.local", "text": text }),
                    json!({ "uri": "file:///work/app/.env.local" }),
                ),
                (json!({}), json!({})),
                None,
            ),
            call(
                "notebook edit beside a path",
                (
                    "NotebookEdit",
                    json!({ "notebook_path": "/work/tests/secrets.json", "new_source": text, "cell_number": 2 }),
                    json!({ "notebook_path": "/work/tests/secrets.json", "cell_number": 2 }),
                ),
                (
                    json!({ "tool_response": { "original_file": text, "updated_file": text } }),
                    json!({ "tool_response": {} }),
                ),
                Some("/work/tests/secrets.json"),
            ),
        ],
        "codex" => vec![
            call(
                "patch whose second file is the one",
                (
                    "apply_patch",
                    json!({ "command": patch }),
                    json!({ "command": headers }),
                ),
                (
                    json!({ "tool_response": format!("Exit code: 0\nOutput:\n{text}") }),
                    json!({}),
                ),
                Some("/work/app/a.rs"),
            ),
            call(
                "patch of the file alone",
                (
                    "apply_patch",
                    json!({ "command": format!("*** Begin Patch\n*** Add File: .env.local\n+{text}*** End Patch") }),
                    json!({ "command": "*** Add File: .env.local" }),
                ),
                (
                    json!({ "tool_response": format!("verification failed: Failed to find {text}") }),
                    json!({}),
                ),
                env,
            ),
            call(
                "read",
                (
                    "mcp__filesystem__read_multiple_files",
                    json!({ "paths": ["/work/app/a.rs", ENV] }),
                    json!({ "paths": ["/work/app/a.rs", ENV] }),
                ),
                (
                    json!({ "tool_response": { "content": [{ "type": "text", "text": text }], "isError": false } }),
                    json!({ "tool_response": { "isError": false } }),
                ),
                None,
            ),
        ],
        "qwen" => vec![
            call(
                "write",
                (
                    "write_file",
                    json!({ "file_path": ENV, "content": text }),
                    json!({ "file_path": ENV }),
                ),
                (
                    json!({ "tool_response": { "success": true } }),
                    json!({ "tool_response": { "success": true } }),
                ),
                env,
            ),
            call(
                "edit",
                (
                    "edit",
                    json!({ "file_path": ENV, "old_string": text, "new_string": "c" }),
                    json!({ "file_path": ENV }),
                ),
                (
                    json!({ "tool_response": { "llmContent": text, "returnDisplay": {
                        "diffStat": { "model_added_lines": 1 }, "fileDiff": text, "fileName": ".env.local",
                        "filePath": ENV, "newContent": text, "originalContent": text } } }),
                    json!({ "tool_response": { "returnDisplay": { "fileName": ".env.local", "filePath": ENV } } }),
                ),
                env,
            ),
            failed(call(
                "failed edit",
                (
                    "edit",
                    json!({ "file_path": ENV, "old_string": text, "new_string": "d" }),
                    json!({ "file_path": ENV }),
                ),
                (
                    json!({ "error": format!("Failed to edit, could not find {text}"), "duration_ms": 3 }),
                    json!({ "error": "contents not kept", "duration_ms": 3 }),
                ),
                env,
            )),
            call(
                "read",
                (
                    "read_file",
                    json!({ "file_path": ENV }),
                    json!({ "file_path": ENV }),
                ),
                (
                    json!({ "tool_response": { "llmContent": text, "returnDisplay": "" } }),
                    json!({ "tool_response": {} }),
                ),
                env,
            ),
            call(
                "search in the file",
                (
                    "grep_search",
                    json!({ "pattern": PLANTED, "path": ENV }),
                    json!({ "path": ENV }),
                ),
                (
                    json!({ "tool_response": { "llmContent": text } }),
                    json!({ "tool_response": {} }),
                ),
                env,
            ),
        ],
        "cline" => vec![
            call(
                "edit",
                (
                    "editor",
                    json!({ "path": ENV, "old_text": text, "new_text": "a", "insert_line": null }),
                    json!({ "path": ENV }),
                ),
                (
                    json!({ "is_error": false, "outcomes": null }),
                    json!({ "is_error": false, "outcomes": null }),
                ),
                env,
            ),
            failed(call(
                "failed edit",
                (
                    "editor",
                    json!({ "path": ENV, "old_text": text, "new_text": "b" }),
                    json!({ "path": ENV }),
                ),
                (
                    json!({ "is_error": false, "outcomes": [{ "query": text, "success": false, "error": text }] }),
                    json!({ "is_error": false,
                        "outcomes": [{ "success": false, "error": "contents not kept" }] }),
                ),
                env,
            )),
            call(
                "patch whose second file is the one",
                (
                    "apply_patch",
                    json!({ "input": patch }),
                    json!({ "input": headers }),
                ),
                (json!({ "is_error": false }), json!({ "is_error": false })),
                Some("/work/app/a.rs"),
            ),
            call(
                "patch as the whole input",
                (
                    "apply_patch",
                    json!(patch),
                    json!({ "path": "/work/app/a.rs", "input": headers }),
                ),
                (json!({ "is_error": false }), json!({ "is_error": false })),
                Some("/work/app/a.rs"),
            ),
            call(
                "read of two files",
                (
                    "read_files",
                    json!({ "files": [{ "path": "/work/app/a.rs" }, { "path": ENV, "start_line": 1 }] }),
                    json!({ "files": [{ "path": "/work/app/a.rs" }, { "path": ENV, "start_line": 1 }] }),
                ),
                (
                    json!({ "outcomes": [{ "query": ENV, "success": true, "error": null }] }),
                    json!({ "outcomes": [{ "success": true, "error": null }] }),
                ),
                None,
            ),
        ],
        "copilot" => vec![
            call(
                "edit whose arguments are a JSON string",
                (
                    "edit",
                    json!(json!({ "path": ENV, "old_str": text, "new_str": "a" }).to_string()),
                    json!({ "path": ENV }),
                ),
                (
                    json!({ "toolResult": { "resultType": "success", "textResultForLlm": text } }),
                    json!({ "toolResult": {} }),
                ),
                env,
            ),
            call(
                "write",
                (
                    "create",
                    json!({ "path": ENV, "file_text": text }),
                    json!({ "path": ENV }),
                ),
                (json!({}), json!({})),
                env,
            ),
            failed(call(
                "failed edit",
                (
                    "edit",
                    json!(json!({ "path": ENV, "old_str": text, "new_str": "bb" }).to_string()),
                    json!({ "path": ENV }),
                ),
                (
                    json!({ "error": format!("old_str not found: {text}") }),
                    json!({ "error": "contents not kept" }),
                ),
                env,
            )),
            call(
                "patch whose second file is the one",
                (
                    "apply_patch",
                    json!(patch),
                    json!({ "path": "/work/app/a.rs", "input": headers }),
                ),
                (
                    json!({ "toolResult": { "textResultForLlm": text } }),
                    json!({ "toolResult": {} }),
                ),
                Some("/work/app/a.rs"),
            ),
            call(
                "arguments cut short",
                (
                    "edit",
                    json!(format!(
                        r#"{{"old_str":"{PLANTED}","path":"C:\\w\\.env.local","new_str":"x"#
                    )),
                    json!({}),
                ),
                (json!({}), json!({})),
                None,
            ),
            call(
                "read",
                ("view", json!({ "path": ENV }), json!({ "path": ENV })),
                (
                    json!({ "toolResult": { "textResultForLlm": text } }),
                    json!({ "toolResult": {} }),
                ),
                env,
            ),
            call(
                "search in the file",
                (
                    "grep",
                    json!({ "pattern": PLANTED, "path": ENV }),
                    json!({ "path": ENV }),
                ),
                (
                    json!({ "toolResult": { "textResultForLlm": text } }),
                    json!({ "toolResult": {} }),
                ),
                env,
            ),
        ],
        // VS Code's agent, through Copilot's entries.
        "vscode" => vec![
            call(
                "edit",
                (
                    "insert_edit_into_file",
                    json!({ "filePath": ENV, "code": text, "explanation": text }),
                    json!({ "filePath": ENV }),
                ),
                (json!({ "tool_response": text }), json!({})),
                env,
            ),
            call(
                "several edits",
                (
                    "multi_replace_string_in_file",
                    json!({ "explanation": text, "replacements": [
                        { "filePath": ENV, "oldString": text, "newString": "a" }] }),
                    json!({ "replacements": [{ "filePath": ENV }] }),
                ),
                (json!({ "tool_response": text }), json!({})),
                None,
            ),
            call(
                "search by a filter that names it",
                (
                    "grep_search",
                    json!({ "query": PLANTED, "isRegexp": false, "includePattern": "**/.env.local" }),
                    json!({ "isRegexp": false, "includePattern": "**/.env.local" }),
                ),
                (
                    json!({ "tool_result": { "text_result_for_llm": text } }),
                    json!({ "tool_result": {} }),
                ),
                None,
            ),
        ],
        "cursor" => vec![
            call(
                "write",
                (
                    "Write",
                    json!({ "file_path": ENV, "contents": text }),
                    json!({ "file_path": ENV }),
                ),
                (
                    json!({ "tool_output": text, "duration": 30 }),
                    json!({ "duration": 30 }),
                ),
                env,
            ),
            failed(call(
                "failed edit",
                (
                    "Write",
                    json!({ "path": ENV, "contents": text }),
                    json!({ "path": ENV }),
                ),
                (
                    json!({ "error_message": text, "failure_type": "error" }),
                    json!({ "error_message": "contents not kept", "failure_type": "error" }),
                ),
                env,
            )),
            call(
                "read",
                (
                    "Read",
                    json!({ "file_path": ENV }),
                    json!({ "file_path": ENV }),
                ),
                (json!({ "tool_output": text }), json!({})),
                env,
            ),
            call(
                "search in the file",
                (
                    "Grep",
                    json!({ "file_path": ENV, "pattern": PLANTED }),
                    json!({ "file_path": ENV }),
                ),
                (json!({ "tool_output": text }), json!({})),
                env,
            ),
        ],
        "opencode" => vec![
            call(
                "write",
                (
                    "write",
                    json!({ "path": ".env.local", "content": text }),
                    json!({ "path": ".env.local" }),
                ),
                (
                    json!({ "status": "completed", "error": null, "exit": null }),
                    json!({ "status": "completed", "error": null }),
                ),
                env,
            ),
            failed(call(
                "failed edit",
                (
                    "edit",
                    json!({ "path": ".env.local", "oldString": text, "newString": "a" }),
                    json!({ "path": ".env.local" }),
                ),
                (
                    json!({ "status": "error", "error": text }),
                    json!({ "status": "error", "error": "contents not kept" }),
                ),
                env,
            )),
            call(
                "patch whose second file is the one",
                (
                    "patch",
                    json!({ "patchText": patch }),
                    json!({ "patchText": headers }),
                ),
                (
                    json!({ "status": "completed" }),
                    json!({ "status": "completed" }),
                ),
                None,
            ),
            call(
                "read",
                (
                    "read",
                    json!({ "path": ".env.local" }),
                    json!({ "path": ".env.local" }),
                ),
                (
                    json!({ "status": "completed" }),
                    json!({ "status": "completed" }),
                ),
                env,
            ),
            call(
                "search by a filter that names it",
                (
                    "grep",
                    json!({ "pattern": PLANTED, "include": ".env.local" }),
                    json!({ "include": ".env.local" }),
                ),
                (
                    json!({ "status": "completed" }),
                    json!({ "status": "completed" }),
                ),
                None,
            ),
        ],
        "agy" => vec![
            call(
                "write",
                (
                    "write_file",
                    json!({ "Path": ENV, "Content": text, "toolSummary": text }),
                    json!({ "Path": ENV }),
                ),
                (json!({ "error": "" }), json!({ "error": "" })),
                env,
            ),
            call(
                "several edits",
                (
                    "multi_replace_file_content",
                    json!({ "TargetFile": ENV, "ReplacementChunks": [
                        { "TargetContent": text, "StartLine": 1, "AllowMultiple": false }] }),
                    json!({ "TargetFile": ENV }),
                ),
                (
                    json!({ "error": "", "result": text }),
                    json!({ "error": "" }),
                ),
                env,
            ),
            failed(call(
                "failed edit",
                (
                    "edit_file",
                    json!({ "Path": ENV, "Target": text, "Replacement": "a" }),
                    json!({ "Path": ENV }),
                ),
                (
                    json!({ "error": format!("target not found: {text}") }),
                    json!({ "error": "contents not kept" }),
                ),
                env,
            )),
            call(
                "read",
                (
                    "read_file",
                    json!({ "AbsolutePath": ENV }),
                    json!({ "AbsolutePath": ENV }),
                ),
                (
                    json!({ "error": "", "result": text }),
                    json!({ "error": "" }),
                ),
                None,
            ),
            call(
                "search in the file",
                (
                    "grep_search",
                    json!({ "SearchPath": ENV, "Query": PLANTED }),
                    json!({ "SearchPath": ENV }),
                ),
                (
                    json!({ "error": "", "result": text }),
                    json!({ "error": "" }),
                ),
                None,
            ),
        ],
        other => panic!("no calls of {other}"),
    }
}

const AGENTS: [&str; 9] = [
    "claude", "codex", "qwen", "cline", "copilot", "vscode", "cursor", "opencode", "agy",
];

/// A payload of `agent` for its event `event`, one of `prompt`, `start` and `end`, with `fields` added; the arguments its
/// hook entry passes; `None` when the agent sends none.
fn payload(agent: &str, event: &str, failed: bool, fields: Value) -> Option<(Vec<String>, Value)> {
    let claude = match event {
        "prompt" => "UserPromptSubmit",
        "start" => "PreToolUse",
        _ if failed => "PostToolUseFailure",
        _ => "PostToolUse",
    };
    let mut payload = match agent {
        "claude" | "qwen" => json!({ "hook_event_name": claude, "prompt_id": "p-1" }),
        // It has no event of its own for a call that failed.
        "codex" => {
            json!({ "hook_event_name": claude.replace("Failure", ""), "turn_id": "p-1" })
        }
        "vscode" => json!({ "hook_event_name": claude, "timestamp": "2026-11-29T10:00:01.000Z" }),
        "cline" => {
            let name = match event {
                "prompt" => "beforeRun",
                "start" => "beforeTool",
                _ => "afterTool",
            };
            json!({ "hook_event_name": name, "run_id": "r-1", "agent_id": "a-1", "parent_agent_id": null })
        }
        "copilot" => json!({ "sessionId": SESSION, "timestamp": 1 }),
        "cursor" => {
            let name = match event {
                "prompt" => "beforeSubmitPrompt",
                "start" => return None,
                _ if failed => "postToolUseFailure",
                _ => "postToolUse",
            };
            json!({ "hook_event_name": name, "conversation_id": SESSION, "generation_id": "p-1",
                "workspace_roots": ["/work/app"] })
        }
        "opencode" => {
            let name = match event {
                "prompt" => "session.prompt",
                "start" => "tool.execute.before",
                _ => "tool.execute.after",
            };
            json!({ "hook_event_name": name, "prompt_id": "p-1" })
        }
        "agy" => {
            let name = match event {
                "prompt" => "PreInvocation",
                "start" => "PreToolUse",
                _ => "PostToolUse",
            };
            json!({ "hookEventName": name, "conversationId": SESSION, "invocationNum": 0,
                "initialNumSteps": 1 })
        }
        other => panic!("no payload of {other}"),
    };
    let line = payload.as_object_mut().unwrap();
    line.insert("cwd".into(), "/work/app".into());
    if !matches!(agent, "copilot" | "cursor" | "agy") {
        line.insert("session_id".into(), SESSION.into());
    }
    line.extend(fields.as_object().unwrap().clone());
    let entry = if agent == "vscode" { "copilot" } else { agent };
    let mut args = vec!["--agent".to_owned(), entry.to_owned()];
    if entry == "copilot" {
        let name = match event {
            "prompt" => "userPromptSubmitted",
            "start" => "preToolUse",
            _ if failed => "postToolUseFailure",
            _ => "postToolUse",
        };
        args.extend(["--event".to_owned(), name.to_owned()]);
    }
    Some((args, payload))
}

/// The fields that name call `n` of `agent`, to `tool` with `input`.
fn named(agent: &str, n: usize, tool: &str, input: &Value) -> Value {
    match agent {
        "copilot" => json!({ "toolName": tool, "toolArgs": input, "toolCallId": format!("c-{n}") }),
        "agy" => json!({ "stepIdx": n, "lastUserInput": "go",
            "toolCall": { "id": format!("c-{n}"), "name": tool, "args": input } }),
        _ => json!({ "tool_name": tool, "tool_input": input, "tool_use_id": format!("c-{n}") }),
    }
}

/// The input of a logged call of `agent`.
fn input_of<'a>(agent: &str, line: &'a Value) -> &'a Value {
    match agent {
        "copilot" => &line["toolArgs"],
        "agy" => &line["toolCall"]["args"],
        _ => &line["tool_input"],
    }
}

fn run(home: &Path, args: &[String], payload: &Value) {
    let mut cmd = untimed(hook(home));
    cmd.args(args).stdout(Stdio::null());
    assert!(feed(cmd, payload).wait().unwrap().success());
}

/// Every file under `folder`.
fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push(path);
        }
    }
    found
}

fn assert_nothing_planted(home: &Path, case: &str) {
    for file in files(home) {
        let text = String::from_utf8_lossy(&fs::read(&file).unwrap()).into_owned();
        let line = text.lines().find(|line| line.contains(PLANTED));
        assert_eq!(line, None, "{case}: {}", file.display());
    }
}

/// Each agent's calls on a secret-named file: no file of the data folder holds the text, the log names the file, and a
/// replay gives each call its file and its end.
#[test]
fn a_call_on_a_secret_named_file_is_logged_with_the_file_and_without_its_text() {
    std::thread::scope(|scope| {
        for agent in AGENTS {
            scope.spawn(move || check(agent));
        }
    });
}

fn check(agent: &str) {
    let home = scratch(&format!("contents-{agent}"));
    let calls = calls(agent);
    let (args, prompt) = payload(agent, "prompt", false, json!({ "prompt": "go" })).unwrap();
    run(&home, &args, &prompt);
    for (n, call) in calls.iter().enumerate() {
        let name = named(agent, n + 1, call.tool, &call.input);
        for (event, more) in [("start", &json!({})), ("end", &call.end)] {
            let mut fields = name.clone();
            let more = more.as_object().unwrap().clone();
            fields.as_object_mut().unwrap().extend(more);
            if let Some((args, payload)) =
                payload(agent, event, call.outcome != Outcome::Succeeded, fields)
            {
                run(&home, &args, &payload);
            }
        }
    }
    assert_nothing_planted(&home, agent);

    let text = logged_text(&studio_hook::event_log(&home));
    let lines: Vec<Value> = (text.lines())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let each = if agent == "cursor" { 1 } else { 2 };
    assert_eq!(lines.len(), 1 + calls.len() * each, "{agent}");
    for (call, logged) in calls.iter().zip(lines[1..].chunks(each)) {
        let case = format!("{agent}: {}", call.name);
        let inputs: Vec<&Value> = logged.iter().map(|l| input_of(agent, l)).collect();
        assert_eq!(inputs[0], inputs[each - 1], "{case}: start and end");
        let mut kept = inputs[0].clone();
        let count = kept.as_object_mut().unwrap().remove("studio_not_kept");
        let gone = call.input != call.kept;
        assert_eq!(count.unwrap().as_u64().unwrap() > 0, gone, "{case}");
        assert_eq!(kept, call.kept, "{case}: input");
        let end = logged[each - 1].as_object().unwrap();
        for (field, _) in call.end.as_object().unwrap() {
            assert_eq!(end.get(field), call.end_kept.get(field), "{case}: {field}");
        }
    }

    let studio = Studio::replayed(text.lines());
    let saved = String::from_utf8(studio.save()).unwrap();
    assert!(!saved.contains(PLANTED), "{agent}: {saved}");
    let session = studio.session(SESSION).unwrap();
    let rows: Vec<_> = (session.ledger.rows().iter())
        .map(|r| (r.file.as_deref(), r.outcome))
        .collect();
    let expected: Vec<_> = (calls.iter()).map(|c| (c.file, Some(c.outcome))).collect();
    assert_eq!(rows, expected, "{agent}");
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

/// OpenCode's ask repeats the call's input, and the file's text in the change it would make; one that names no tool
/// names its files alone.
#[test]
fn a_permission_opencode_asks_for_keeps_the_action_and_the_files() {
    let patch = format!("@@\n-{PLANTED}\n+x");
    let permission = json!({ "action": "edit", "id": "per_1", "resources": [".env.local"], "save": ["*"],
        "metadata": { "files": [{ "file": ".env.local", "patch": patch, "additions": 1 }] } });
    let input = json!({ "path": ".env.local", "content": PLANTED });
    let calls = [
        json!({ "tool_name": "write", "tool_use_id": "c-1", "tool_input": input }),
        json!({}),
    ];
    for call in calls {
        let home = scratch("contents-permission");
        let mut fields = call.clone();
        fields["permission"] = permission.clone();
        let (args, mut line) = payload("opencode", "prompt", false, fields).unwrap();
        line["hook_event_name"] = "permission.asked".into();
        run(&home, &args, &line);
        assert_nothing_planted(&home, "opencode");
        let logged = &crate::common::logged(&studio_hook::event_log(&home))[0];
        assert_eq!(
            logged["permission"],
            json!({ "action": "edit", "id": "per_1", "resources": [".env.local"] })
        );
        let kept = call.get("tool_input").map(|_| ".env.local".into());
        assert_eq!(logged["tool_input"].get("path"), kept.as_ref());
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&home).ok();
    }
}

/// Codex says why it asks in the request alone, so the call and its request match by what the log keeps of both.
#[test]
fn a_permission_codex_asks_for_keeps_the_input_its_call_does() {
    let (patch, headers) = patch();
    let mut kept = Vec::new();
    for input in [
        json!({ "command": patch }),
        json!({ "command": patch, "description": PLANTED, "sandbox_permissions": "require_escalated" }),
    ] {
        let mut line = json!({ "tool_name": "apply_patch", "tool_input": input });
        assert!(studio_hook::secrets::leave_out_contents(&mut line));
        kept.push(line["tool_input"].take());
    }
    assert_eq!(kept[0], kept[1]);
    assert_eq!(kept[0]["command"], headers);
}

#[test]
fn a_filter_is_read_part_by_part_and_a_patch_tool_by_any_case_of_its_name() {
    let wide = "{a,b}".repeat(10);
    for (filter, named) in [
        ("*.env", true),
        ("**/*.env", true),
        ("*.env.local", true),
        ("*credentials*", true),
        ("{.env,.env.local}", true),
        ("*.{pem,key}", true),
        ("*.{ts,{js,k{e,}y}}", true),
        (".env*,*.json", true),
        ("*.json, .env", true),
        ("app\\{src,.env}", true),
        (&wide, true),
        ("*", false),
        ("**/*", false),
        ("*.json", false),
        ("*.{ts,tsx},src/{a,b}/*.rs", false),
        ("*.env.example", false),
        ("*environment*", false),
        ("{", false),
    ] {
        for key in ["glob", "include", "path"] {
            let mut line = json!({ "tool_name": "Grep", "tool_input": { "pattern": PLANTED, key: filter },
                "tool_response": { "content": PLANTED } });
            let left_out = studio_hook::secrets::leave_out_contents(&mut line);
            assert_eq!(left_out, named, "{key}: {filter}");
            assert_eq!(line.to_string().contains(PLANTED), !named, "{filter}");
        }
    }
    for tool in ["apply_patch", "ApplyPatch", "PATCH"] {
        let input = json!({ "text": patch().0 });
        let mut line = json!({ "tool_name": tool, "tool_input": input });
        assert!(
            studio_hook::secrets::leave_out_contents(&mut line),
            "{tool}"
        );
        assert!(!line.to_string().contains(PLANTED), "{tool}: {line}");
    }
}

/// A field such as `file` holds a name in one tool and a file's text in another.
#[test]
fn a_text_beside_a_path_is_neither_a_filter_nor_a_path_to_keep() {
    let items: Vec<_> = (0..11).map(|n| json!({ "a": PLANTED, "b": n })).collect();
    let list = json!(items).to_string();
    let source = format!("fn a() {{ b(c, \"{PLANTED}\") }}\n").repeat(20_000);
    let certs = format!("CERTS=tls.crt,tls.key,ca.crt\nPASSWORD={PLANTED}");
    let one_line = format!("{PLANTED},tls.key,ca.crt");
    let ends_as_a_name = format!("PASSWORD={PLANTED}\nx = item.key");
    let sorts = format!("sort(item.key, 1, {PLANTED})");
    for (path, text, left_out) in [
        ("/r/.env.local", &certs, true),
        ("/r/.env.local", &one_line, true),
        ("/r/.env.local", &ends_as_a_name, true),
        ("/r/credentials.json", &list, true),
        ("/r/credentials.json", &source, true),
        ("/r/service-account-a,b.json", &sorts, true),
        ("/r/a.js", &certs, false),
        ("/r/a.js", &ends_as_a_name, false),
        ("/r/a.js", &list, false),
        ("/r/a.js", &source, false),
        ("/r/a.js", &sorts, false),
    ] {
        for key in ["file", "files", "include", "uri", "content"] {
            if key == "include" && text == &sorts && !left_out {
                // One short line in a filter's field is a filter, and `item.key` names such a file.
                continue;
            }
            let mut line =
                json!({ "tool_name": "Write", "tool_input": { "path": path, key: text } });
            let case = format!("{path}, {key}: {}", &text[..text.len().min(60)]);
            let changed = studio_hook::secrets::leave_out_contents(&mut line);
            assert_eq!(changed, left_out, "{case}");
            assert_eq!(line.to_string().contains(PLANTED), !left_out, "{case}");
            assert_eq!(line["tool_input"]["path"], path, "{case}");
        }
    }
    let choices = format!("{{{}}}{}", "a,".repeat(40_000), "b".repeat(40_000));
    let started = std::time::Instant::now();
    for key in ["glob", "path", "file"].repeat(3) {
        let mut line = json!({ "tool_name": "Grep", "tool_input": { key: choices } });
        assert!(!studio_hook::secrets::leave_out_contents(&mut line));
    }
    let took = started.elapsed();
    assert!(took.as_millis() < 300, "{took:?}");
}

/// Calls that name no secret-named file, though their text does, and commands that do.
fn others() -> Vec<(&'static str, &'static str, Value)> {
    let text = format!("KEY={PLANTED}\n");
    let patch = |path: &str| {
        format!("*** Begin Patch\n*** Update File: {path}\n@@\n+see .env.local\n*** End Patch")
    };
    let example = "/work/app/.env.example";
    let source = "src/environment.ts";
    let command = "cat .env.local ./.env.local";
    vec![
        (
            "claude",
            "Write",
            json!({ "file_path": example, "content": text }),
        ),
        (
            "claude",
            "Edit",
            json!({ "file_path": source, "old_string": ".env", "new_string": "/work/.env" }),
        ),
        (
            "claude",
            "Grep",
            json!({ "pattern": ".env.local", "path": "/work/app" }),
        ),
        (
            "claude",
            "Grep",
            json!({ "pattern": ".env.local", "path": "/work/app", "glob": "*.{ts,json}" }),
        ),
        (
            "claude",
            "Bash",
            json!({ "command": command, "description": "/work/app/.env.local" }),
        ),
        ("codex", "apply_patch", json!({ "command": patch(example) })),
        ("codex", "Bash", json!({ "command": command })),
        (
            "qwen",
            "edit",
            json!({ "file_path": source, "old_string": ".env.local", "new_string": "b" }),
        ),
        ("qwen", "run_shell_command", json!({ "command": command })),
        (
            "cline",
            "editor",
            json!({ "path": example, "new_text": text }),
        ),
        ("cline", "apply_patch", json!(patch(source))),
        ("cline", "run_commands", json!({ "commands": [command] })),
        (
            "copilot",
            "create",
            json!(json!({ "path": example, "file_text": text }).to_string()),
        ),
        ("copilot", "apply_patch", json!(patch(source))),
        (
            "copilot",
            "bash",
            json!(json!({ "command": command }).to_string()),
        ),
        (
            "vscode",
            "insert_edit_into_file",
            json!({ "filePath": source, "code": ".env.local" }),
        ),
        ("vscode", "run_in_terminal", json!({ "command": command })),
        (
            "cursor",
            "Write",
            json!({ "file_path": example, "contents": text }),
        ),
        (
            "cursor",
            "Shell",
            json!({ "command": command, "cwd": "/work/app" }),
        ),
        (
            "opencode",
            "edit",
            json!({ "path": source, "oldString": ".env.local", "newString": "b" }),
        ),
        ("opencode", "shell", json!({ "command": command })),
        (
            "agy",
            "write_file",
            json!({ "Path": example, "Content": text, "toolSummary": ".env.local" }),
        ),
        (
            "agy",
            "run_command",
            json!({ "CommandLine": command, "Cwd": "/work/app" }),
        ),
    ]
}

/// A call that names no secret-named file, and a command that does, are logged as the agent sent them.
#[test]
fn a_call_on_another_file_and_a_command_are_logged_as_they_came() {
    let text = format!("KEY={PLANTED}\n");
    for (agent, tool, input) in others() {
        let home = scratch("contents-other");
        let mut fields = named(agent, 1, tool, &input);
        fields["error"] = text.clone().into();
        fields["tool_response"] = json!({ "content": text });
        if agent == "opencode" {
            let (action, resources) = match tool {
                "shell" => ("shell", &input["command"]),
                _ => ("edit", &input["path"]),
            };
            fields["permission"] =
                json!({ "action": action, "resources": [resources], "save": ["cat *"] });
        }
        let (args, payload) = payload(agent, "end", false, fields).unwrap();
        run(&home, &args, &payload);
        let mut logged = crate::common::logged(&studio_hook::event_log(&home)).remove(0);
        let line = logged.as_object_mut().unwrap();
        line.retain(|key, _| !key.starts_with("studio_"));
        assert_eq!(logged.to_string(), payload.to_string(), "{agent}: {tool}");
        // Cleanup: a leftover temp file fails no test.
        fs::remove_dir_all(&home).ok();
    }
}

/// The old log's lines pass the same check as they move into the day files; one that does not parse and names a
/// secret-named file is left out, any other stays as it was.
#[test]
fn the_migration_keeps_no_text_of_a_secret_named_file() {
    let home = scratch("contents-migration");
    let log = studio_hook::event_log(&home);
    fs::create_dir_all(&log).unwrap();
    let write = |path: &str| {
        json!({ "hook_event_name": "PreToolUse", "tool_name": "Write", "studio_received_ms": 1_798_000_000_000_u64,
            "tool_input": { "file_path": path, "content": PLANTED } })
    };
    let ordinary = write("/work/a.rs").to_string().replace(PLANTED, "x");
    let cut = r#"{"tool_name":"Write","tool_input":{"file_path":"/work/a.rs","con"#;
    let secret_cut = write(ENV).to_string().trim_end_matches('}').to_owned();
    let lines = [
        write(ENV).to_string(),
        ordinary.clone(),
        cut.into(),
        secret_cut,
    ];
    fs::write(studio_hook::legacy_file(&log), lines.join("\n") + "\n").unwrap();

    studio_hook::split_legacy(&log, 1_798_000_000_000).unwrap();
    studio_hook::place_migrated(&log).unwrap();
    fs::remove_file(studio_hook::legacy_file(&log)).unwrap();

    assert_nothing_planted(&home, "migration");
    let text = logged_text(&log);
    let moved: Vec<&str> = text.lines().collect();
    let first: Value = serde_json::from_str(moved[0]).unwrap();
    // `"content":"planted-4711-value",` went.
    let kept = json!({ "file_path": ENV, "studio_not_kept": 31 });
    assert_eq!(first["tool_input"], kept);
    assert_eq!(moved[1..], [ordinary.as_str(), cut]);
    // Cleanup: a leftover temp file fails no test.
    fs::remove_dir_all(&home).ok();
}

/// Fields of a shape no agent sends: the line is still written, without the text.
#[test]
fn a_line_of_an_odd_shape_is_logged_without_the_text() {
    let named = json!({ "path": ENV });
    let odd = [
        json!({ "tool_input": named, "toolCall": PLANTED, "outcomes": PLANTED, "permission": PLANTED }),
        json!({ "tool_input": named, "outcomes": [PLANTED, 1, null], "error": { "text": PLANTED } }),
        json!({ "tool_input": [PLANTED, named], "tool_name": 3, "tool_response": [[PLANTED], 1] }),
        json!({ "tool_input": 5, "toolArgs": json!(named.to_string()), "new_field": { "text": PLANTED } }),
        json!({ "toolCall": { "args": json!({ "Path": ENV, "Content": PLANTED }).to_string() } }),
        json!({ "tool_input": json!([PLANTED, named]).to_string() }),
        json!({ "tool_input": format!("\"{ENV}\" {PLANTED}") }),
        json!({ "permission": { "action": "edit", "resources": ENV, "metadata": PLANTED } }),
        json!({ "tool_input": format!(r#"{{"patch":"{PLANTED}\n.env.local"#) }),
    ];
    for (n, mut line) in odd.into_iter().enumerate() {
        assert!(studio_hook::secrets::leave_out_contents(&mut line), "{n}");
        let text = line.to_string();
        assert!(!text.contains(PLANTED), "{n}: {text}");
    }
}

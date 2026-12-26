//! Which files are secret-named, so that no saved diff, prompt or run's folder holds their text, and what the event log and
//! a permission request keep of a call that names one ([`leave_out_contents`]).

use serde_json::{Map, Value, json};
use std::borrow::Cow;

/// The first line of a stand-in: what a recorded tree holds in place of a file whose contents are not kept.
pub const STAND_IN: &str = "plotkeeper: contents not kept";

/// The secret-named files, by file name in any case; `*` stands for any text, at most once in a name. Git reads the same
/// patterns ([`pathspecs`]), so the two can't differ.
const NAMES: [&str; 40] = [
    ".env",
    ".env.*",
    ".envrc",
    ".npmrc",
    ".netrc",
    ".pypirc",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "*.jks",
    "*.keystore",
    "*.tfvars",
    "*.kdbx",
    "credentials",
    "credentials.json",
    "credentials.yaml",
    "credentials.yml",
    "credentials.toml",
    "credentials.ini",
    "credentials.csv",
    "credentials.txt",
    "secret.json",
    "secret.yaml",
    "secret.yml",
    "secret.toml",
    "secret.env",
    "secret.txt",
    "secrets.json",
    "secrets.yaml",
    "secrets.yml",
    "secrets.toml",
    "secrets.env",
    "secrets.txt",
    "service-account*.json",
    "service_account*.json",
];

/// Names of [`NAMES`] that hold no secret: what a project shows its developers to copy.
const EXAMPLES: [&str; 4] = [".env.example", ".env.sample", ".env.template", ".env.dist"];

/// Installs and direnv need these two of a repository that tracks them.
const SETUP: [&str; 2] = [".npmrc", ".envrc"];

/// The folders whose secret-named files are test data once a repository tracks them.
const TEST_FOLDERS: [&str; 7] = [
    "test", "tests", "fixture", "fixtures", "testdata", "example", "examples",
];

/// How a secret-named file is told from one that only looks like it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Secret {
    Always,
    /// A file that installs and tests need: once `HEAD` has it, its changes are kept and shown on the page. No request to a
    /// model holds them.
    UntilCommitted,
}

/// Whether the file at `path` has one of [`NAMES`], as [`pathspecs`] match it: a secret-named file, or one of [`EXAMPLES`].
pub fn name_matches(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    let named = |pattern: &&str| match pattern.split_once('*') {
        Some((start, end)) => {
            name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end)
        }
        None => name == *pattern,
    };
    NAMES.iter().any(named)
}

/// Whether the file at `path`, a path with `/`, is secret-named.
pub fn secret_named(path: &str) -> Option<Secret> {
    if !name_matches(path) {
        return None;
    }
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    if EXAMPLES.contains(&name.as_str()) {
        return None;
    }
    Some(if test_data(path) || SETUP.contains(&name.as_str()) {
        Secret::UntilCommitted
    } else {
        Secret::Always
    })
}

/// Whether the secret-named file at `path` is test data, by its folders. A [`SETUP`] file is none, wherever it is.
pub fn test_data(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", &path));
    !SETUP.contains(&name) && folders.split('/').any(|f| TEST_FOLDERS.contains(&f))
}

/// [`NAMES`] as `git` pathspecs, anywhere in the worktree, each with `magic`: `top`, or `top,exclude` to leave them out.
pub fn pathspecs(magic: &str) -> impl Iterator<Item = String> {
    NAMES.iter().map(move |name| {
        // Without `glob` a `*` takes slashes too, so both forms match the same files; `git` compares this one by the
        // name's end alone, which saves a prompt some 30 ms on 15,000 files.
        if name.starts_with('*') {
            format!(":({magic},icase){name}")
        } else {
            format!(":({magic},icase,glob)**/{name}")
        }
    })
}

/// What stands in a line for an error that may repeat a secret-named file's text.
const NOT_KEPT: &str = "contents not kept";

/// The field a call's input gets in place of what is left out of it: how many bytes of its JSON went, or of its text when
/// it is no JSON, by which two waiting calls on one file are told apart.
const COUNT: &str = "studio_not_kept";

/// The fields that hold a file's path, in every agent's spelling: in lower case, without `_`.
const PATHS: [&str; 9] = [
    "path",
    "paths",
    "filepath",
    "filepaths",
    "notebookpath",
    "absolutepath",
    "targetfile",
    "searchpath",
    "relativepath",
];

/// Fields, spelled as [`PATHS`], that name a file in one tool and hold something else in another, so each is read as a
/// file's name only when that name is secret.
const NAMING: [&str; 9] = [
    "file",
    "files",
    "filename",
    "filenames",
    "uri",
    "glob",
    "include",
    "includes",
    "includepattern",
];

/// Those of [`NAMING`] that hold a search's filter, which may name several files.
const FILTERS: [&str; 4] = ["glob", "include", "includes", "includepattern"];

/// The text fields of a line that say which session, turn and call it is of, in every agent's spelling. Any other text of
/// a line whose call names a secret-named file goes, one this list does not know included.
const ENVELOPE: [&str; 34] = [
    "agent_id",
    "agent_type",
    "conversationId",
    "conversation_id",
    "cursor_version",
    "cwd",
    "failure_type",
    "generation_id",
    "hookEventName",
    "hook_event_name",
    "model",
    "modelName",
    "nonce",
    "parent_agent_id",
    "permission_mode",
    "prompt_id",
    "rootConversationId",
    "run_id",
    "sessionId",
    "session_id",
    "spawned_session_id",
    "status",
    "subagent_session_id",
    "timestamp",
    "toolCallId",
    "toolName",
    "tool_call_id",
    "tool_name",
    "tool_use_id",
    "transcriptPath",
    "transcript_path",
    "turn_id",
    "workspacePaths",
    "workspace_roots",
];

/// Leaves out of `line`, a hook event or a permission request, every text its call may repeat from a secret-named file it
/// names, by the name alone. Of the call's input and response stay the paths, numbers and booleans, and of a patch the
/// lines that name its files; the input gets [`COUNT`]. A line whose call names no such file, a command's included, is
/// left as it is. Returns whether it changed `line`.
pub fn leave_out_contents(line: &mut Value) -> bool {
    let Some(fields) = line.as_object_mut() else {
        return false;
    };
    let call = fields.get("toolCall");
    let tool = (fields.get("tool_name").or(fields.get("toolName")))
        .or(call.and_then(|call| call.get("name")))
        .and_then(Value::as_str);
    let patch = tool.is_some_and(|tool| tool.to_ascii_lowercase().contains("patch"));
    let args = call.and_then(|call| call.get("args"));
    let mut inputs = ["tool_input", "toolArgs"]
        .iter()
        .filter_map(|key| fields.get(*key))
        .chain(args);
    let asked = fields.get("permission").is_some_and(permission_names);
    if !asked && !inputs.any(|input| input_names(input, patch)) {
        return false;
    }
    *fields = std::mem::take(fields)
        .into_iter()
        .filter_map(|(key, value)| {
            let value = match key.as_str() {
                "tool_input" | "toolArgs" => input_left(&value, patch),
                "toolCall" => call_left(&value, patch),
                "error" | "error_message" => error_left(&value),
                "outcomes" => outcomes_left(&value),
                "permission" => permission_left(&value),
                key if ENVELOPE.contains(&key) || key.starts_with("studio_") => value,
                key => match &value {
                    Value::Object(fields) => fields_left(fields, false).into(),
                    value => left(value, key, false)?,
                },
            };
            Some((key, value))
        })
        .collect();
    true
}

/// Whether `text`, which does not read as JSON, names a secret-named file.
pub(crate) fn unread_names(text: &str) -> bool {
    let words = text.split(|c: char| !(c.is_alphanumeric() || "._-*".contains(c)));
    // JSON writes a line's end or a tab before a name as `\n`, `\r` or `\t`, whose letter then starts the word.
    let mut names = words.flat_map(|word| [Some(word), word.strip_prefix(['n', 'r', 't'])]);
    names.any(|name| name.is_some_and(is_secret))
}

/// The file that `line` of a patch in `apply_patch`'s grammar names: `*** Update File: <path>` or `*** Move to: <path>`.
pub(crate) fn patched(line: &str) -> Option<&str> {
    let line = line.trim_start().strip_prefix("*** ")?;
    let path = match line.split_once(" File: ") {
        Some((_, path)) => path,
        None => line.strip_prefix("Move to: ")?,
    };
    Some(path.trim())
}

/// Whether `path`, with `/` or a Windows path's `\`, is secret-named, whatever `*` before or after the name.
fn is_secret(path: &str) -> bool {
    let path = path.trim().replace('\\', "/");
    let name = path.rsplit('/').next().unwrap_or(&path).trim_matches('*');
    secret_named(&path).is_some() || secret_named(name).is_some()
}

/// The most bytes of a text that is read as a filter, and the most parts of one.
const MAX_FILTER: usize = 1000;

/// Whether `text` is short enough for a file's name or a filter, and one line, as neither is when it is a file's text.
fn is_short(text: &str) -> bool {
    text.len() <= MAX_FILTER && !text.contains(['\n', '\r'])
}

/// Whether `filter`, a short one, names a secret-named file in one of its parts, which a comma or a `{…,…}` tells apart. A
/// filter with more parts than [`MAX_FILTER`] counts as one that does, unless it has the quotes of a JSON text.
fn filter_names(filter: &str) -> bool {
    if !is_short(filter) {
        return false;
    }
    let mut parts = vec![filter.to_owned()];
    let mut read = 0;
    while let Some(part) = parts.pop() {
        read += 1;
        if read > MAX_FILTER {
            return !filter.contains('"');
        }
        // The innermost braces first, so that the commas left are none of theirs.
        if let Some(close) = part.find('}')
            && let Some(open) = part[..close].rfind('{')
        {
            let (before, after) = (&part[..open], &part[close + 1..]);
            let choices = part[open + 1..close].split(',');
            parts.extend(choices.map(|choice| format!("{before}{choice}{after}")));
        } else if part.split(',').any(is_secret) {
            return true;
        }
    }
    false
}

/// `key` as [`PATHS`], [`NAMING`] and [`FILTERS`] spell it.
fn spelled(key: &str) -> String {
    key.replace('_', "").to_ascii_lowercase()
}

/// Whether field `key` holds `text` as a file's path or name, which is kept. A filter of more than one part is not.
fn is_path(key: &str, text: &str) -> bool {
    let key = spelled(key);
    PATHS.contains(&key.as_str())
        || NAMING.contains(&key.as_str()) && is_short(text) && is_secret(text)
}

/// Whether `text`, in field `key` of a call's input, names a secret-named file: as a path or a name, or as a filter.
fn text_names(key: &str, text: &str) -> bool {
    let filters = PATHS.iter().chain(&FILTERS).any(|k| *k == spelled(key));
    is_path(key, text) && is_secret(text) || filters && filter_names(text)
}

/// A call's input as JSON: some agents send theirs as a string of it (Copilot). A string that is no JSON, such as a
/// patch's text, stays one.
fn read(input: &Value) -> Cow<'_, Value> {
    let parsed = (input.as_str()).and_then(|text| serde_json::from_str::<Value>(text).ok());
    parsed
        .filter(|v| v.is_object() || v.is_array())
        .map_or(Cow::Borrowed(input), Cow::Owned)
}

/// Whether the `input` of a call, one of a tool that takes a patch when `patch`, names a secret-named file.
fn input_names(input: &Value, patch: bool) -> bool {
    match read(input).as_ref() {
        Value::String(text) if text.lines().any(|line| patched(line).is_some()) => {
            text.lines().filter_map(patched).any(is_secret)
        }
        Value::String(text) => unread_names(text),
        input => names(input, "", patch),
    }
}

/// Whether `value`, in field `key` of a call's input, names a secret-named file.
fn names(value: &Value, key: &str, patch: bool) -> bool {
    match value {
        Value::String(text) if patch && text.lines().filter_map(patched).any(is_secret) => true,
        Value::String(text) => text_names(key, text),
        Value::Array(items) => items.iter().any(|item| names(item, key, patch)),
        Value::Object(fields) => fields.iter().any(|(key, value)| names(value, key, patch)),
        _ => false,
    }
}

/// Whether OpenCode's `permission` asks for a secret-named file: its resources are then the files.
fn permission_names(permission: &Value) -> bool {
    asks_for_files(permission) && names(&permission["resources"], "paths", false)
}

fn asks_for_files(permission: &Value) -> bool {
    let action = permission["action"].as_str().unwrap_or_default();
    matches!(action, "read" | "write" | "edit" | "patch")
}

/// What stays of `value`, in field `key`: a number, a boolean, a path, the lines of a patch that name its files, and a
/// list or an object that holds one of the last two.
fn left(value: &Value, key: &str, patch: bool) -> Option<Value> {
    match value {
        Value::Bool(_) | Value::Number(_) => Some(value.clone()),
        Value::String(text) if is_path(key, text) => Some(value.clone()),
        Value::String(text) if patch => {
            Some(file_lines(text).into()).filter(|lines: &Value| *lines != "")
        }
        Value::Array(items) => {
            let items = items.iter().filter_map(|item| left(item, key, patch));
            Some(Value::Array(items.collect())).filter(holds_text)
        }
        Value::Object(fields) => Some(Value::Object(fields_left(fields, patch))).filter(holds_text),
        Value::Null | Value::String(_) => None,
    }
}

fn fields_left(fields: &Map<String, Value>, patch: bool) -> Map<String, Value> {
    let left = |(key, value): (&String, _)| Some((key.clone(), left(value, key, patch)?));
    fields.iter().filter_map(left).collect()
}

fn holds_text(value: &Value) -> bool {
    match value {
        Value::String(_) => true,
        Value::Array(items) => items.iter().any(holds_text),
        Value::Object(fields) => fields.values().any(holds_text),
        _ => false,
    }
}

/// The lines of the patch `text` that name its files.
fn file_lines(text: &str) -> String {
    let lines = text.lines().filter(|line| patched(line).is_some());
    lines.collect::<Vec<_>>().join("\n")
}

/// What stays of a call's input, an object whatever the input was, with [`COUNT`]. A patch that is the whole input stays
/// as its lines that name files, in `input`, and the first of those files, in `path`.
fn input_left(input: &Value, patch: bool) -> Value {
    let mut input = read(input).into_owned();
    if let Value::String(text) = &input {
        let lines = file_lines(text);
        let count = text.len() - lines.len();
        return match lines.lines().find_map(patched) {
            Some(path) => json!({ "path": path, "input": lines, COUNT: count }),
            None => json!({ COUNT: count }),
        };
    }
    // Codex adds these to a call's permission request alone, and the call and its request must count alike.
    if let Some(fields) = input.as_object_mut() {
        fields.remove("description");
        fields.remove("sandbox_permissions");
    }
    let mut kept = input
        .as_object()
        .map_or_else(Map::new, |fields| fields_left(fields, patch));
    let count =
        (input.to_string().len()).saturating_sub(Value::from(kept.clone()).to_string().len());
    kept.insert(COUNT.into(), count.into());
    kept.into()
}

/// agy's call: its name, its id and what stays of its arguments.
fn call_left(call: &Value, patch: bool) -> Value {
    json!({ "id": call["id"], "name": call["name"], "args": input_left(&call["args"], patch) })
}

/// A call's `error`: [`NOT_KEPT`] when it says anything, since an edit's repeats the text it looked for. That the user
/// refused the call, which the core reads from Claude Code's words, stays.
fn error_left(error: &Value) -> Value {
    const REFUSED: &str = "doesn't want to proceed";
    match error.as_str() {
        None if error.is_null() => Value::Null,
        Some("") => "".into(),
        Some(text) if text.contains(REFUSED) => format!("The user {REFUSED}: {NOT_KEPT}").into(),
        _ => NOT_KEPT.into(),
    }
}

/// Cline's outcome of each part of a call: whether it succeeded, and what stays of its error.
fn outcomes_left(outcomes: &Value) -> Value {
    let part = |part: &Value| {
        let success = part["success"].as_bool().unwrap_or(true);
        json!({ "success": success, "error": error_left(&part["error"]) })
    };
    (outcomes.as_array()).map_or(Value::Null, |parts| parts.iter().map(part).collect())
}

/// OpenCode's permission: its id, what it asks to do and, when it is for files, which.
fn permission_left(permission: &Value) -> Value {
    let mut left = json!({ "id": permission["id"], "action": permission["action"] });
    if asks_for_files(permission) {
        left["resources"] = permission["resources"].clone();
    }
    left
}

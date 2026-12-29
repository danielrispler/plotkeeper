//! The files a patch in `apply_patch`'s grammar names (#1784), which Codex, Cline and Copilot CLI send:
//! `*** Add File: <path>`, `*** Delete File: <path>`, and `*** Update File: <path>`, which a `*** Move to: <path>` may follow.
// `patched_files` in hook/src/lib.rs reads the same grammar, as the hook does not depend on core.

use crate::event::{Tool, ToolKind};
use crate::ledger::file_in;
use crate::paths;
use serde_json::Value;

/// A file of a patch, once however often the patch names it, and where the patch moves it.
struct Patched<'a> {
    path: &'a str,
    moved_to: Option<&'a str>,
}

fn patched(patch: &str) -> Vec<Patched<'_>> {
    let mut files: Vec<Patched> = Vec::new();
    // The file an update is on. In its hunks a line that starts with a space is the file's own text, so no header is padded.
    let mut updated = None;
    for line in patch.lines() {
        let line = match updated {
            Some(_) => line,
            None => line.trim_start(),
        };
        let Some(header) = line.strip_prefix("*** ") else {
            continue;
        };
        if let Some(to) = header.strip_prefix("Move to: ") {
            if let Some(at) = updated {
                let file: &mut Patched = &mut files[at];
                file.moved_to = Some(to.trim());
            }
        } else if let Some((verb @ ("Add" | "Delete" | "Update"), path)) =
            header.split_once(" File: ")
        {
            let path = path.trim();
            let known = files.iter().position(|f| f.path == path);
            let at = known.unwrap_or(files.len());
            if known.is_none() {
                files.push(Patched {
                    path,
                    moved_to: None,
                });
            }
            updated = (verb == "Update").then_some(at);
        }
    }
    files
}

/// The patch that `input` holds: in `command` (Codex), in `input` (Cline, and any whole input whose text the hook left out,
/// #1737), or as the whole input (Cline, Copilot).
fn text(input: &Value) -> Option<&str> {
    [&input["command"], &input["input"], input]
        .into_iter()
        .find_map(Value::as_str)
}

/// The path of every file that the patch in `input` names, both of a moved one.
pub(crate) fn paths_of(input: &Value) -> Vec<String> {
    let files = patched(text(input).unwrap_or_default());
    let paths = files.iter().flat_map(|f| [Some(f.path), f.moved_to]);
    paths.flatten().map(String::from).collect()
}

/// The files of a patch in a few words, from the folder `cwd` it ran in: `app.ts`, or `app.ts and 3 more`, a moved file by its
/// new name. `None` for any other call.
pub(crate) fn named(tool: &Tool, cwd: &str) -> Option<String> {
    let files = patched(text(&tool.input).filter(|_| tool.kind == ToolKind::Edit)?);
    let first = files.first()?;
    let path = file_in(cwd, first.moved_to.unwrap_or(first.path));
    let name = paths::inside(&path, cwd).filter(|name| !name.is_empty());
    let name = name.unwrap_or(&path);
    Some(match files.len() - 1 {
        0 => name.into(),
        more => format!("{name} and {more} more"),
    })
}

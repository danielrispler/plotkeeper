//! `plotkeeper statusline` (spec #873, ticket #884): Claude Code runs it as its status line and hands it a JSON object on
//! stdin. It prints one OSC 8 link, labelled "plotkeeper", to the page's view of that session. It makes no network call: the
//! port comes from the running file, else the default.

use std::path::Path;

use crate::{lock, web::DEFAULT_PORT};

/// The link line for the status-line JSON `input`, with the port the data folder `data`'s running file names, else the default.
/// A `session_id` that is missing, or holds anything but letters, digits, `-` and `_`, leaves the link on the page alone, so no
/// control character from the input reaches the terminal.
pub fn line(input: &str, data: &Path) -> String {
    let port = lock::running_port(data).unwrap_or(DEFAULT_PORT);
    let session = serde_json::from_str::<serde_json::Value>(input)
        .ok()
        .and_then(|json| json["session_id"].as_str().map(str::to_string))
        .filter(|id| {
            !id.is_empty()
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        });
    let fragment = session.map_or_else(String::new, |id| format!("#session={id}"));
    format!("\x1b]8;;http://127.0.0.1:{port}/{fragment}\x1b\\plotkeeper\x1b]8;;\x1b\\\n")
}

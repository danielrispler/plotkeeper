//! `plotkeeper statusline` (spec #873, ticket #884): Claude Code runs it as its status line and hands it a JSON object on
//! stdin. It prints one OSC 8 link, labelled "plotkeeper", to the page's view of that session. It makes no network call: the
//! port comes from the running file, else the default.
//!
//! It also saves the plan's four numbers (spec #1056, "The plan"; ticket #1061): the 5-hour and weekly percentages and their
//! reset times, from the JSON's `rate_limits`, in `plan-limits.json` in the data folder, replaced on each call that has them.
//! Nothing else of the JSON is saved: no session id, no cost, no context size. Plan detection (`plan.rs`) reads them.

use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    time::{Duration, SystemTime},
};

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

/// The file in the data folder that holds the plan's four numbers.
pub const LIMITS: &str = "plan-limits.json";

/// One window of the plan's limits, as the status line names it: how much of it is used, in percent, and when it resets, in
/// Unix seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub used_percentage: f64,
    pub resets_at: u64,
}

/// The plan's four numbers: the 5-hour window and the week, each absent when the status line had none.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub five_hour: Option<Window>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seven_day: Option<Window>,
}

/// Saves the plan's four numbers from the status-line JSON `input` in the data folder `data`, written beside the file and
/// renamed over it; a data folder plotkeeper never made is left unmade. A call whose `rate_limits` has neither window leaves the file as it was: Claude Code sends `rate_limits` only to
/// a subscriber, and only after a session's first answer, so its absence is no reading. A failed write is let go: the status
/// line still prints its link.
pub fn save_limits(input: &str, data: &Path) {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(input) else {
        return;
    };
    let window = |name: &str| {
        let window = &json["rate_limits"][name];
        Some(Window {
            used_percentage: window["used_percentage"].as_f64()?,
            resets_at: window["resets_at"].as_u64()?,
        })
    };
    let limits = Limits {
        five_hour: window("five_hour"),
        seven_day: window("seven_day"),
    };
    if limits == Limits::default() {
        return;
    }
    let temp = data.join(format!("{LIMITS}.{}.tmp", std::process::id()));
    let written = std::fs::write(&temp, serde_json::to_string(&limits).unwrap_or_default())
        .and_then(|()| std::fs::rename(&temp, data.join(LIMITS)));
    if written.is_err() {
        std::fs::remove_file(&temp).ok();
    }
}

/// The plan's four numbers saved in `data`, with how long ago they were saved; none when no status line saved any, or the file
/// does not read.
pub fn limits(data: &Path) -> Option<(Limits, Duration)> {
    let file = data.join(LIMITS);
    let age = std::fs::metadata(&file)
        .and_then(|meta| meta.modified())
        .ok()
        .map(|at| SystemTime::now().duration_since(at).unwrap_or_default())?;
    let limits = serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()?;
    Some((limits, age))
}

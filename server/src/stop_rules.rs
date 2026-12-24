//! Always-on stop-rule tracking (spec danielrispler/plotkeeper#306, ticket #314): the window tells the shell what Daniel uses, and the
//! shell appends one line per event to `stop-rules.jsonl` in the data folder (no setting, nothing shown). Nothing counts them in
//! the app: the log is there to be read by hand.
//!
//! A day is a local calendar day the window names (`2026-11-03`); the shell has no clock zone of its own.

use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// The log's file, in the data folder.
const LOG_FILE: &str = "stop-rules.jsonl";

/// What happened. A kind this build does not know reads as `Other`, so an older build tolerates a newer log, and
/// the kinds of the bar's rating and note, removed by #448 (`rating-offered`, `rating-given`, `rating-skipped`, `note-given`), read as
/// `Other` from an older log and are refused when sent. So does `dismissed`, a dismissal of the review retired by #1167.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// The session list had a session on the day.
    Session,
    /// The Map view opened.
    MapOpen,
    /// First map clocks, local to the page that observed both ends.
    MapScanClickable,
    MapFirstWords,
    MapLiveClickable,
    MapFirstInteraction,
    /// An entered action on the map with no event of its own: a part's sheet opened, an agent, a part's count or a row of its list pressed (once a day).
    MapAction,
    /// A part's history strip was scrubbed to a commit.
    Scrub,
    /// "See the proof", a CI log or a commit's files opened in the drawer.
    Proof,
    /// "I know this" cleared a part's fog; tracked apart, with no threshold in project 2.
    Know,
    /// A PR's brief had a row in the tray and the row was seen (once per PR).
    BriefOffered,
    /// A tray row opened the PR's brief on the map.
    BriefOpened,
    /// A chapter of a brief was read to its end.
    ChapterDone,
    /// A brief's check was answered, right or wrong.
    CheckAnswered,
    /// Accept or Overturn was pressed on an item to ratify.
    Ratify,
    /// A step's "not confirmed from the facts" mark was seen.
    UnconfirmedSeen,
    /// A fogged part's sheet offered its part catch-up (#391).
    CatchUpOffered,
    /// A part catch-up was opened from the part's sheet.
    CatchUpOpened,
    /// A part catch-up was read to its end, which cleared the part's fog.
    CatchUpDone,
    /// An explain-back line was given in the bar, on a Core part's story (#397); the line carries it. Kept if at least 3.
    ExplainBackGiven,
    /// The explain-back line was marked got it, partly or missed against the gist; the line carries the mark.
    ExplainBackMarked,
    /// A part's refresher was entered (#392).
    RefresherEntered,
    /// A refresher or a part catch-up was entered from a part with a staleness band (#392); logged beside the entry's own kind.
    StaleEntered,
    /// A pre-flight framed its parts on the map, predicted or picked by hand (#394).
    PreFlightRun,
    /// A micro-world's page was opened in its overlay (#399). Kept if at least 2.
    MicroWorldOpened,
    /// A back a law run was started from a law on trust in a part's sheet (#398). Kept if at least 1.
    BackLawStarted,
    /// A brief's Guard with a law row was seen (#401), once per PR. Guard with a law is judged only after 3 offers.
    GuardOffered,
    /// A run was started from a brief's Guard with a law: backing a law on trust or adding a new one. Kept if at least 1.
    GuardStarted,
    #[serde(other)]
    Other,
}

/// One line of the log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Unix seconds.
    pub at: u64,
    /// The local calendar day, `2026-11-03`.
    pub day: String,
    pub kind: Kind,
    #[serde(default)]
    pub project: Option<String>,
    /// The PR a brief event is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
}

/// Serialises appends, so two events never share a line.
static WRITING: Mutex<()> = Mutex::new(());

pub(crate) fn log_file() -> Result<PathBuf, String> {
    let home = std::env::home_dir().ok_or("no home folder")?;
    Ok(studio_hook::data_dir(&home).join(LOG_FILE))
}

/// Appends `event` to `file`, creating it and its folder.
pub fn append(file: &Path, event: &Event) -> Result<(), String> {
    let _writing = WRITING.lock().unwrap();
    append_held(file, event)
}

/// Appends `line`, any line that reads as an `Event` (one with fields of its own beside them), to `file`.
pub(crate) fn append_line(file: &Path, line: &impl Serialize) -> Result<(), String> {
    let _writing = WRITING.lock().unwrap();
    append_held(file, line)
}

/// `append`, with `WRITING` held by the caller.
fn append_held(file: &Path, event: &impl Serialize) -> Result<(), String> {
    let line = serde_json::to_string(event).map_err(|e| e.to_string())?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // A torn last line (a crash mid-write) must not swallow this event: start a new line.
    let torn = std::fs::read(file).is_ok_and(|bytes| bytes.last().is_some_and(|b| *b != b'\n'));
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .map_err(|e| e.to_string())?;
    if torn {
        writeln!(out).map_err(|e| e.to_string())?;
    }
    writeln!(out, "{line}").map_err(|e| e.to_string())
}

/// Every event of `file`, oldest first. A missing file is no events; a line that does not read (torn, or from a format this build
/// does not know) is skipped and the rest are kept.
pub fn read(file: &Path) -> Vec<Event> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Appends `event` unless the log already holds one of its kind for the same project and PR: a PR's brief is offered once.
pub fn append_once(file: &Path, event: &Event) -> Result<bool, String> {
    let same = |e: &Event| e.kind == event.kind && e.project == event.project && e.pr == event.pr;
    // Held across the read and the append, so two offers at once log one line.
    let _writing = WRITING.lock().unwrap();
    if read(file).iter().any(same) {
        return Ok(false);
    }
    append_held(file, event).map(|()| true)
}

/// The PR a squash (`... (#N)`) or merge (`Merge pull request #N ...`) subject lands.
pub(crate) fn merge_number(subject: &str) -> Option<u64> {
    studio_workbench::landed_pr(subject, "").map(|(number, _)| number)
}

/// Now, in Unix seconds, as the stop rules' log keeps time.
fn now() -> u64 {
    studio_workbench::clock::now_ms() / 1000
}

/// Logs that Daniel used something. A `session` event names no project.
pub fn stop_log(
    kind: Kind,
    project: Option<String>,
    day: String,
    pr: Option<u64>,
    ms: Option<u64>,
) -> Result<(), String> {
    if kind == Kind::Other {
        return Err("not an event the window logs".into());
    }
    let event = Event {
        at: now(),
        day,
        kind,
        project,
        pr,
        ms,
    };
    let file = log_file()?;
    if matches!(kind, Kind::BriefOffered | Kind::GuardOffered) {
        return append_once(&file, &event).map(drop);
    }
    append(&file, &event)
}

#[cfg(test)]
mod tests;

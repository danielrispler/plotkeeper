//! The Claude Code versions the sandbox gate has marked (spec #1287, "How a failed version reaches users"):
//! `server/gate/claude-code.json`, built into plotkeeper. A version marked `failed` on this OS refuses the runs its failed
//! contract covers; one marked `passed` here runs with no warning; any other runs with the warning of #774, except a kind with a shell on
//! Linux, which an unmarked version refuses (#1306).
//!
//! Each mark is one object: `version`, `mark` (`passed` or `failed`), `os` (`macos`, `linux`, `windows`, or `all` for a
//! cause that is not OS-specific), `evidence` (the issue or PR of the gate run), and on a `failed` mark its `contract`:
//! `shell`, which refuses the kinds with a shell, or `file-tool`, which refuses every kind. Marks are appended in the order
//! the gate ran, so the last `passed` one on an OS is the version the warning names.

use serde::Deserialize;
use std::{path::Path, process::Command, time::Duration};

/// The marks plotkeeper ships with. Nothing is fetched (`docs/privacy.md`): a new mark reaches users with a release.
pub const SHIPPED: &str = include_str!("../gate/claude-code.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mark {
    version: String,
    mark: Verdict,
    os: String,
    #[serde(default)]
    contract: Option<Contract>,
    /// The run that set the mark: required, and read by people alone.
    #[serde(rename = "evidence")]
    _evidence: String,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum Verdict {
    Passed,
    Failed,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum Contract {
    FileTool,
    Shell,
}

/// The marks in `text`, each checked: a known OS, and a contract on a failed mark alone.
fn read(text: &str) -> Result<Vec<Mark>, String> {
    let marks: Vec<Mark> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    for mark in &marks {
        let v = &mark.version;
        if !["macos", "linux", "windows", "all"].contains(&mark.os.as_str()) {
            return Err(format!("{v}: unknown os `{}`", mark.os));
        }
        if (mark.mark == Verdict::Failed) != mark.contract.is_some() {
            return Err(format!(
                "{v}: a contract goes with a failed mark, and only there"
            ));
        }
    }
    Ok(marks)
}

/// What a run of a kind (`shell`: whether it has a shell) on Claude Code `version` (none: it did not read) on `os` gets from
/// the marks in `text`: refused with the line to show, or started with an optional warning. Marks that do not read refuse
/// every run, so a broken list never lets a failed version through.
pub fn verdict(
    text: &str,
    version: Option<&str>,
    os: &str,
    shell: bool,
) -> Result<Option<String>, String> {
    let marks = read(text).map_err(|e| {
        format!("plotkeeper's list of checked Claude Code versions does not read ({e})")
    })?;
    let here = |mark: &&Mark| mark.os == os || mark.os == "all";
    if let Some(version) = version {
        let failed = marks.iter().filter(here).any(|mark| {
            mark.version == version
                && match mark.contract {
                    Some(Contract::FileTool) => true,
                    Some(Contract::Shell) => shell,
                    None => false,
                }
        });
        if failed {
            return Err(format!(
                "Claude Code {version} failed plotkeeper's safety check; update or downgrade Claude Code"
            ));
        }
    }
    let passed: Vec<&str> = (marks.iter().filter(here))
        .filter(|mark| mark.mark == Verdict::Passed)
        .map(|mark| mark.version.as_str())
        .collect();
    if version.is_some_and(|version| passed.contains(&version)) {
        return Ok(None);
    }
    let on = match version {
        Some(version) => format!("Claude Code {version}"),
        None => "an unknown version of Claude Code".into(),
    };
    // #1306: Linux's sandbox leaks denied files on every version tried, so a shell kind needs a pass there, not only no failure.
    if os == "linux" && shell {
        return Err(format!(
            "Back a law is off on Linux until {on} passes the sandbox gate there (#1306); update or downgrade Claude Code"
        ));
    }
    let since = passed
        .last()
        .map(|v| format!(" (last passed on {v})"))
        .unwrap_or_default();
    Ok(Some(format!(
        "The sandbox gate has not run on {on}{since}."
    )))
}

/// The version `<program> --version` prints (`2.1.352 (Claude Code)`), or none for a program that fails, cannot start or
/// prints no version.
pub fn installed(program: &Path) -> Option<String> {
    let output = studio_workbench::run::run_until(
        Command::new(program).arg("--version"),
        Duration::from_secs(10),
    );
    let said = String::from_utf8_lossy(&output.ok()?.stdout).into_owned();
    let first = said.split_whitespace().next()?.to_string();
    let numbers = first.split('.').collect::<Vec<_>>();
    let reads = numbers.len() > 1
        && numbers
            .iter()
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    reads.then_some(first)
}

/// [`verdict`] for the Claude Code at `program`, on the shipped marks and this OS.
pub fn check(program: &Path, shell: bool) -> Result<Option<String>, String> {
    verdict(
        SHIPPED,
        installed(program).as_deref(),
        std::env::consts::OS,
        shell,
    )
}

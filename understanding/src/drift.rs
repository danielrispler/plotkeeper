//! Drift in the agents under the studio (danielrispler/Falinks#369, decisions 7, 9 and 23): the versions of those that say
//! theirs, kept beside the event log, so that a change asks Daniel to re-record a fixture; the lines of an agent's session
//! file that plotkeeper does not know, so that a changed format is told (#1787); and the wake-ups the studio does not
//! recognise.

use serde_json::Value;
use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
};
use studio_core::{AgyDriftKind, Sender, Studio};

/// An agent whose versions are kept.
struct Agent {
    /// Its `Capabilities::agent`.
    id: &'static str,
    /// Its name in a line.
    name: &'static str,
    /// The notice that its fixture is to be recorded again, when it is, for a version never seen before, after the one kept
    /// last.
    re_record: fn(version: &str, last: Option<&str>) -> Option<String>,
}

const AGENTS: [Agent; 3] = [
    Agent {
        id: "claude",
        name: "Claude Code",
        // Its first version has nothing to be compared with.
        re_record: |version, last| {
            let last = last?;
            Some(format!(
                "Claude Code changed from {last} to {version}: re-record the subagent fixture \
                 (core/tests/record-subagent-run.sh)"
            ))
        },
    },
    Agent {
        id: "agy",
        name: "Antigravity CLI",
        re_record: |version, _| {
            let fixture = AGY_FIXTURE_VERSION.trim();
            (version != fixture).then(|| {
                format!("agy is {version}, the fixture was recorded with {fixture}: re-record the agy fixture")
            })
        },
    },
    Agent {
        id: "codex",
        name: "Codex",
        // Its fixtures are written by hand; what is not known of its session file is told by itself (`unknown_lines`).
        re_record: |_, _| None,
    },
];

fn agent_of(id: &str) -> Option<&'static Agent> {
    AGENTS.iter().find(|agent| agent.id == id)
}

/// The agy version the recorded fixture was made with (#43, decision 14).
pub const AGY_FIXTURE_VERSION: &str = include_str!("../../core/tests/fixtures/agy/version.txt");

/// The versions of the agents seen, beside the event log: in each agent's `<agent>-versions.txt` a line `<Unix ms>
/// <version>` for each version when first seen, oldest first; and in its `<agent>-unknown-lines.txt` a line `<Unix ms>
/// <version> <count>` for each version whose session file had lines plotkeeper does not know, when that was told, with `-`
/// for a version not known. A build from before a file never reads it.
pub struct Versions {
    log: PathBuf,
}

impl Versions {
    pub fn beside(log: &Path) -> Versions {
        Versions { log: log.into() }
    }

    /// Keeps `version` of `agent`, seen at `at`, when it was never seen before; one seen before, such as another
    /// terminal's older one, is no change (danielrispler/Falinks#434, decision 29). Returns the one-line notice for a new
    /// one whose fixture is to be recorded again (`Agent::re_record`).
    pub fn check(&self, agent: &str, version: &str, at: u64) -> io::Result<Option<String>> {
        let version = version.trim();
        let mut seen = self.seen(agent);
        if version.is_empty() || seen.iter().any(|(_, seen)| *seen == version) {
            return Ok(None);
        }
        let last = seen.pop().map(|(_, version)| version);
        append(&self.versions_file(agent), &format!("{at} {version}"))?;
        Ok(agent_of(agent).and_then(|agent| (agent.re_record)(version, last.as_deref())))
    }

    /// Returns the one-line notice that a session file of `agent` at `version` had `count` lines plotkeeper does not know
    /// by `at`, once for each version, and once for all the files that name none.
    pub fn unknown_lines(
        &self,
        agent: &str,
        version: Option<&str>,
        count: u64,
        at: u64,
    ) -> io::Result<Option<String>> {
        let file = self.unknown_lines_file(agent);
        let told = version.unwrap_or(NOT_KNOWN);
        if count == 0
            || unknown_lines_in(&file)
                .iter()
                .any(|(_, version, _)| version == told)
        {
            return Ok(None);
        }
        append(&file, &format!("{at} {told} {count}"))?;
        let name = agent_of(agent).map_or(agent, |agent| agent.name);
        let of = version
            .map(|version| format!(" {version}"))
            .unwrap_or_default();
        let lines = if count == 1 { "line" } else { "lines" };
        Ok(Some(format!(
            "{name}{of} wrote {count} {lines} in its session file that plotkeeper doesn't know: {name} may have changed the \
             file's format, so plotkeeper can miss how a turn ended; a newer plotkeeper may read it"
        )))
    }

    fn versions_file(&self, agent: &str) -> PathBuf {
        self.log.with_file_name(format!("{agent}-versions.txt"))
    }

    fn unknown_lines_file(&self, agent: &str) -> PathBuf {
        self.log
            .with_file_name(format!("{agent}-unknown-lines.txt"))
    }

    /// Each version of `agent` kept, with when it was first seen; none when the file is missing.
    fn seen(&self, agent: &str) -> Vec<(u64, String)> {
        kept(&self.versions_file(agent))
    }
}

/// The lines of `file`, each split after its time; none when it is missing.
fn kept(file: &Path) -> Vec<(u64, String)> {
    let text = fs::read_to_string(file).unwrap_or_default();
    let lines = text.lines().filter_map(|line| line.split_once(' '));
    lines
        .filter_map(|(at, rest)| Some((at.parse().ok()?, rest.into())))
        .collect()
}

/// Stands for a version not known in an agent's `<agent>-unknown-lines.txt`.
const NOT_KNOWN: &str = "-";

/// Each line of an agent's `<agent>-unknown-lines.txt`: when it was told, the version or [`NOT_KNOWN`], and the count.
fn unknown_lines_in(file: &Path) -> Vec<(u64, String, u64)> {
    let lines = kept(file).into_iter();
    lines
        .filter_map(|(at, rest)| {
            let (version, count) = rest.split_once(' ')?;
            Some((at, version.into(), count.parse().ok()?))
        })
        .collect()
}

fn append(file: &Path, line: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(file)?;
    writeln!(file, "{line}")
}

/// Claude Code's version, on the first line of `transcript` that carries one (`"version":"2.1.309"`). Only a
/// `.jsonl` transcript is opened, so a payload that names a credential file or a CLI's config, such
/// as `~/.claude.json`, reads nothing (`AGENTS.md`, "Hard rules").
pub fn transcript_version(transcript: &Path) -> Option<String> {
    if transcript.extension()? != "jsonl" {
        return None;
    }
    let lines = BufReader::new(File::open(transcript).ok()?).lines();
    lines.map_while(Result::ok).find_map(|line| {
        let line: Value = serde_json::from_str(&line).ok()?;
        line["version"].as_str().map(Into::into)
    })
}

/// A version of an agent that was not seen before.
#[derive(Clone, Debug, PartialEq)]
pub struct VersionChange {
    /// When it was first seen, in Unix milliseconds.
    pub at: u64,
    /// The agent's name in a line.
    pub agent: &'static str,
    pub from: String,
    pub to: String,
}

/// Lines of an agent's session file that plotkeeper does not know.
#[derive(Clone, Debug, PartialEq)]
pub struct UnknownLines {
    /// When they were told, in Unix milliseconds.
    pub at: u64,
    /// The agent's name in a line.
    pub agent: &'static str,
    /// The version that wrote them, if known.
    pub version: Option<String>,
    pub count: u64,
}

/// The signs in the 7 days to a time that an agent changed under the studio.
#[derive(Clone, Debug, PartialEq)]
pub struct Drift {
    /// The prompts that named a known task id in markup the studio does not know.
    pub unrecognised_wake_ups: usize,
    pub version_changes: Vec<VersionChange>,
    pub unknown_lines: Vec<UnknownLines>,
    /// What the agy adapter did not recognise, by kind (#43, decisions 6 and 15).
    pub agy: Vec<(AgyDriftKind, usize)>,
}

/// The drift in the 7 days to `now`, from the replayed event log and the versions kept.
pub fn drift(studio: &Studio, versions: &Versions, now: u64) -> Drift {
    let recent = |at: u64| at + WEEK >= now;
    let prompts = studio.sessions().into_iter().flat_map(|s| &s.prompts);
    let unrecognised = prompts.filter(|p| matches!(p.sender, Sender::Unrecognised(_)));
    let (mut version_changes, mut unknown_lines) = (Vec::new(), Vec::new());
    for agent in &AGENTS {
        let seen = versions.seen(agent.id);
        let changes = seen.windows(2).filter(|pair| recent(pair[1].0));
        version_changes.extend(changes.map(|pair| VersionChange {
            at: pair[1].0,
            agent: agent.name,
            from: pair[0].1.clone(),
            to: pair[1].1.clone(),
        }));
        let told = unknown_lines_in(&versions.unknown_lines_file(agent.id)).into_iter();
        let told = told.filter(|(at, ..)| recent(*at));
        unknown_lines.extend(told.map(|(at, version, count)| UnknownLines {
            at,
            agent: agent.name,
            version: Some(version).filter(|v| v != NOT_KNOWN),
            count,
        }));
    }
    let mut agy: Vec<(AgyDriftKind, usize)> = Vec::new();
    for found in studio.agy_drift().iter().filter(|d| recent(d.at)) {
        match agy.iter_mut().find(|(kind, _)| *kind == found.kind) {
            Some((_, count)) => *count += 1,
            None => agy.push((found.kind, 1)),
        }
    }
    Drift {
        agy,
        unrecognised_wake_ups: unrecognised.filter(|p| recent(p.at)).count(),
        version_changes,
        unknown_lines,
    }
}

/// The events the hook dropped in the 7 days to `now`, from the drops file beside the event log
/// `log` (#43, decision 11); none when the file is missing.
pub fn dropped_events(log: &Path, now: u64) -> usize {
    let text = fs::read_to_string(studio_hook::drops_file(log)).unwrap_or_default();
    let times = text
        .lines()
        .filter_map(|line| line.split(' ').next()?.parse().ok());
    times.filter(|at: &u64| at + WEEK >= now).count()
}

impl fmt::Display for Drift {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "unrecognised wake-ups: {}", self.unrecognised_wake_ups)?;
        for change in &self.version_changes {
            writeln!(
                f,
                "{} changed from {} to {} on {}",
                change.agent,
                change.from,
                change.to,
                studio_workbench::clock::utc_date(change.at)
            )?;
        }
        for lines in &self.unknown_lines {
            writeln!(
                f,
                "unknown {} session file lines, first seen on {} with {}: {}",
                lines.agent,
                studio_workbench::clock::utc_date(lines.at),
                lines.version.as_deref().unwrap_or("a version not known"),
                lines.count
            )?;
        }
        for (kind, count) in &self.agy {
            let what = match kind {
                AgyDriftKind::HookEvent => "unknown agy hook events",
                AgyDriftKind::Record => "unknown agy transcript records",
                AgyDriftKind::ToolShape => "unknown agy tool-call shapes",
                AgyDriftKind::TurnOrigin => "agy turn origins that disagreed at the stop",
                AgyDriftKind::Agent => "hook lines of an agent plotkeeper cannot read",
            };
            writeln!(f, "{what}: {count}")?;
        }
        Ok(())
    }
}

const DAY: u64 = 86_400_000;
/// The window the drift counts over: 7 days.
const WEEK: u64 = 7 * DAY;

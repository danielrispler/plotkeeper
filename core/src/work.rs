//! Phases and the estimate (danielrispler/Falinks#461, decision 14): which phase of its work on a ticket a session is in,
//! from the skills its agent invokes and the commands it runs, and how long its remaining work
//! typically takes, from the sessions of the same kind before it.

use crate::event::{Tool, ToolKind};
use serde::{Deserialize, Serialize};

/// A recognisable stretch of a session's work on a ticket, in the usual order (`docs/studio/CONTEXT.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Orienting,
    Designing,
    Implementing,
    Checking,
    Reviewing,
    OpeningPr,
    WaitingOnCi,
    /// Its PR merged: the work is done.
    Merged,
}

/// When a phase started: at a time, and after how much of the agent's work.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhaseStart {
    pub phase: Phase,
    pub at: u64,
    pub agent_ms: u64,
}

/// An interactive skill a session is in, whose questions to Daniel get a form (spec #967, "Scope and session
/// kinds"): `None` for any other work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Planning {
    Planning,
    Triage,
}

/// A session's work on its ticket: its kind, its phases and how long its agent has worked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Work {
    /// The kind of work: the first prompt's slash command, else the first skill its agent invoked,
    /// without any plugin prefix (`implement`, `wayfinder`); `None` before either.
    pub kind: Option<String>,
    /// Its phases, oldest first; empty before its first prompt.
    pub phases: Vec<PhaseStart>,
    /// How long its agent worked: in its turns, not while it needed Daniel, up to the merge.
    pub agent_ms: u64,
    pub estimate: Estimate,
    /// The planning skill or triage it is in, `None` outside one.
    pub planning: Option<Planning>,
    /// When it last entered `planning`: the files of a turn that started before then leave nothing.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    planning_since: u64,
    /// Whether Daniel typed a planning or triage command yet, whose issue is the session's third source.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    commanded: bool,
    /// Its latest event's time.
    #[serde(skip_serializing_if = "crate::saved::unsaved", default)]
    last_at: Option<u64>,
}

/// How long the agent's remaining work will take, set as each phase starts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Estimate {
    /// The range of the remaining work, in milliseconds of the agent's time; `None` for "no
    /// estimate".
    pub range: Option<(u64, u64)>,
    /// The session waits on Daniel, which the range leaves out.
    pub depends_on_you: bool,
}

impl Work {
    pub fn phase(&self) -> Option<Phase> {
        self.phases.last().map(|p| p.phase)
    }

    /// An event of the session at `at`; the agent worked since the one before if it was `working`.
    pub(crate) fn passes(&mut self, at: u64, working: bool) {
        if let Some(last) = self.last_at
            && working
            && self.phase() != Some(Phase::Merged)
        {
            self.agent_ms += at.saturating_sub(last);
        }
        self.last_at = Some(self.last_at.unwrap_or_default().max(at));
    }

    /// Daniel's or a wake-up's prompt at `at`: a planning or triage command enters, a helper or a built-in command
    /// (`BUILT_IN`) keeps it where it is, and another command leaves. Returns the issue its session's first planning or triage command names,
    /// on that command: the first issue number after its name (`/triage 935`, `/grilling #931`).
    pub(crate) fn prompt(&mut self, prompt: &str, at: u64) -> Option<u64> {
        if self.phases.is_empty() {
            self.kind = slash_command(prompt).map(|c| without_plugin(c).into());
            self.start(Phase::Orienting, at);
        }
        let command =
            (slash_command(prompt).filter(|c| is_name(c))).filter(|c| !BUILT_IN.contains(c))?;
        if !self.skill(command, at) || std::mem::replace(&mut self.commanded, true) {
            return None;
        }
        let number = |word: &str| {
            let word = word.strip_prefix('#').unwrap_or(word);
            word.trim_end_matches(|c: char| c.is_ascii_punctuation())
                .parse()
                .ok()
        };
        prompt.split_whitespace().skip(1).find_map(number)
    }

    /// The session's own agent started a call of `tool` at `at`.
    pub(crate) fn call(&mut self, tool: &Tool, at: u64, list: &[String]) {
        let skill = match &tool.kind {
            ToolKind::Skill(skill) => skill.as_deref(),
            _ => None,
        };
        if let Some(skill) = skill {
            if self.kind.is_none() {
                self.kind = Some(without_plugin(skill).into());
            }
            self.skill(skill, at);
        }
        let Some(current) = self.phase() else {
            return;
        };
        let next = match (&tool.kind, skill) {
            (_, Some(skill)) => skill_phase(without_plugin(skill)),
            (ToolKind::Command, _) => {
                command_phase(tool.command.as_deref().unwrap_or_default(), current, list)
            }
            _ => None,
        };
        if let Some(next) = next.filter(|next| *next > current) {
            self.start(next, at);
        }
    }

    /// Skill or command `name` starts at `at`: a planning or triage one enters it, a helper keeps where it is, any
    /// other leaves (spec #967, "Scope and session kinds"). Returns whether it entered.
    fn skill(&mut self, name: &str, at: u64) -> bool {
        let name = without_plugin(name);
        let enters = if name.starts_with("grill")
            || name.starts_with("brainstorm")
            || name == "speckit-clarify"
        {
            Planning::Planning
        } else if name.starts_with("triage") {
            Planning::Triage
        } else {
            if !["prototype", "research", "domain-modeling", "to-spec"].contains(&name) {
                self.planning = None;
            }
            return false;
        };
        self.planning = Some(enters);
        self.planning_since = at;
        true
    }

    /// The files of its turn that started at `started` were stored: one that is not Markdown leaves planning (spec
    /// #967, Q37). A turn's files hold no gitignored file and none outside its worktrees, as the hook's trees
    /// hold none.
    pub(crate) fn turn_changed<'a>(
        &mut self,
        started: u64,
        paths: impl IntoIterator<Item = &'a str>,
    ) {
        let markdown = |path: &str| {
            let extension = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
            matches!(extension.as_deref(), Some("md" | "markdown"))
        };
        if started >= self.planning_since && paths.into_iter().any(|p| !markdown(p)) {
            self.planning = None;
        }
    }

    fn start(&mut self, phase: Phase, at: u64) {
        let agent_ms = self.agent_ms;
        self.phases.push(PhaseStart {
            phase,
            at,
            agent_ms,
        });
    }
}

/// How many past sessions of a kind an estimate needs (danielrispler/Falinks#461, decision 22).
pub const MIN_HISTORY: usize = 20;

/// The range of the remaining work from the start of `phase`, from how long it took in `past`
/// sessions that reached it or a later phase: the spread of their remaining agent time, from its
/// lower to its upper sixth. `None` when fewer than `min_history` reached it.
pub fn range(past: &[&Work], phase: Phase, min_history: usize) -> Option<(u64, u64)> {
    let mut remaining: Vec<u64> = past
        .iter()
        .filter_map(|work| {
            let start = work.phases.iter().find(|p| p.phase >= phase)?;
            Some(work.agent_ms - start.agent_ms)
        })
        .collect();
    if remaining.len() < min_history.max(1) {
        return None;
    }
    remaining.sort_unstable();
    let last = remaining.len() - 1;
    Some((remaining[last / 6], remaining[(5 * last).div_ceil(6)]))
}

/// Claude Code's built-in commands that tend the session, not its work: typed, they keep planning or triage where it is.
/// Its prompt-based ones that do work (`/review`, `/security-review`, `/init`, `/pr-comments`) are left out, so they
/// leave as a skill does.
const BUILT_IN: [&str; 35] = [
    "add-dir",
    "agents",
    "bug",
    "clear",
    "compact",
    "config",
    "context",
    "cost",
    "doctor",
    "effort",
    "exit",
    "export",
    "help",
    "hooks",
    "ide",
    "insights",
    "login",
    "logout",
    "mcp",
    "memory",
    "model",
    "output-style",
    "permissions",
    "plugin",
    "privacy-settings",
    "release-notes",
    "resume",
    "rewind",
    "status",
    "statusline",
    "terminal-setup",
    "todos",
    "upgrade",
    "usage",
    "vim",
];

/// The slash command a prompt starts with, such as `mattpocock-skills:implement`.
fn slash_command(prompt: &str) -> Option<&str> {
    let command = prompt
        .trim_start()
        .strip_prefix('/')?
        .split_whitespace()
        .next()?;
    Some(command).filter(|c| !c.is_empty())
}

/// Whether a slash command's word is a command's name, `plugin:name`, and not a path such as `/Users/me/a.md`.
fn is_name(command: &str) -> bool {
    (command.chars()).all(|c| c.is_alphanumeric() || "-_:".contains(c))
}

/// A skill's or command's name without its plugin.
fn without_plugin(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn skill_phase(skill: &str) -> Option<Phase> {
    match skill {
        "grilling" | "grill-with-docs" | "domain-modeling" | "to-spec" | "to-tickets"
        | "prototype" | "research" => Some(Phase::Designing),
        "tdd" | "implement" | "implement-spec" | "diagnosing-bugs" => Some(Phase::Implementing),
        "code-review" | "simplify" | "ponytail-review" => Some(Phase::Reviewing),
        "pr" => Some(Phase::OpeningPr),
        _ => None,
    }
}

/// A command's phase. Tests run while implementing; the full checks once there is code to check, so a
/// baseline run before any is part of orienting. A check is an entry of the session's list: the light
/// entries of the default list are tests, any other is a full check.
fn command_phase(command: &str, current: Phase, list: &[String]) -> Option<Phase> {
    let has = |words: &str| command.contains(words);
    if has("gh pr merge") {
        Some(Phase::Merged)
    } else if has("gh pr checks") && has("--watch") {
        Some(Phase::WaitingOnCi)
    } else if has("gh pr create") {
        Some(Phase::OpeningPr)
    } else if let suites = crate::checks::suites(list, command)
        && !suites.is_empty()
    {
        // Any entry besides the light ones makes the chain a full check.
        let tests = |suite: &&str| {
            crate::checks::DEFAULT.contains(suite) && !["ci-checks", "cargo clippy"].contains(suite)
        };
        if suites.iter().all(tests) {
            Some(Phase::Implementing)
        } else {
            (current >= Phase::Implementing).then_some(Phase::Checking)
        }
    } else if has("npm test") {
        Some(Phase::Implementing)
    } else {
        None
    }
}

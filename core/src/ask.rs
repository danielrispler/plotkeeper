//! The facts Ask shows first (danielrispler/plotkeeper#125): what the step ledger and the event log recorded about
//! one thing Daniel asks about, with no model in it. Details come through the ledger's offsets, one seek and
//! one read each; nothing scans the log.

use crate::{
    Studio,
    checks::{exit_code, logged_output, tail},
    ledger::Row,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{convert::Infallible, path::Path};

/// The most steps listed before a first edit, and the most listed for a subagent.
const BEFORE: usize = 8;
const STEPS: usize = 30;

/// A thing Daniel asks about, as the page sends it: untrusted, so each kind is checked against what the studio holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Anchor {
    /// A file a turn changed, in worktree `root`.
    File {
        turn: usize,
        root: String,
        path: String,
        /// Its path before the turn, when the turn renamed it.
        #[serde(default)]
        from: Option<String>,
    },
    /// A check's run, by its call and the worker that made it.
    Check { agent: Option<String>, call: String },
    /// A subagent's line.
    Subagent { agent: String },
    /// A turn's Headline.
    Headline { turn: usize },
    /// A part of the map the session changed (spec #1019, "`[why?]` on a part"): its changed files over turns `from..=to`, `to` the
    /// last turn that changed it. Core has no map, so the shell places the turns' files (`Studio::turn_paths`) and asks with the
    /// part's (`Studio::ask_part`).
    Part {
        part: String,
        from: usize,
        to: usize,
    },
}

/// A file turn `turn` changed, in worktree `root`: what an [`Anchor::Part`] covers, once the shell placed it.
#[derive(Clone, Debug, PartialEq)]
pub struct TurnPath {
    pub turn: usize,
    pub root: String,
    pub path: String,
}

/// One recorded fact: when it happened, in Unix milliseconds, when that is known.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AskFact {
    pub at: Option<u64>,
    pub text: String,
}

/// Facts under a label.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AskSection {
    pub label: String,
    pub facts: Vec<AskFact>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AskFacts {
    pub sections: Vec<AskSection>,
}

impl AskRecorded {
    fn add(&mut self, label: &str, facts: Vec<AskFact>) {
        if !facts.is_empty() {
            self.facts.sections.push(AskSection {
                label: label.into(),
                facts,
            });
        }
    }

    /// The steps `rows`, each in a few words: its tool and what it worked on. The text of a search waits for `read`.
    fn steps(&mut self, label: &str, rows: &[&Row]) {
        let section = self.facts.sections.len();
        let facts = rows.iter().enumerate().map(|(fact, row)| {
            let files = row.files().collect::<Vec<_>>().join(", ");
            let target = match &row.pattern {
                Some(_) if files.is_empty() => {
                    self.searches.push((section, fact, (*row).clone()));
                    "(search text left out)"
                }
                _ if files.is_empty() => row.command.as_deref().unwrap_or_default(),
                _ => &files,
            };
            AskFact {
                at: row.started_at,
                text: format!("{} {target}", row.tool).trim().to_string(),
            }
        });
        let facts = facts.collect();
        self.add(label, facts);
    }

    fn line(&mut self, label: &str, text: impl Into<String>) {
        self.add(
            label,
            vec![AskFact {
                at: None,
                text: text.into(),
            }],
        );
    }
}

impl AskFacts {
    /// The facts as lines of text under their labels, which the writer reads.
    pub fn text(&self) -> String {
        self.sections
            .iter()
            .map(|s| {
                let lines = s.facts.iter().map(|f| f.text.as_str());
                format!("{}:\n{}", s.label, lines.collect::<Vec<_>>().join("\n"))
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// Whether `row` works on `path` of worktree `root`.
fn on_file(row: &Row, root: &str, path: &str) -> bool {
    row.files().any(|f| {
        crate::paths::same(f, path)
            || crate::paths::same(f, &format!("{}/{path}", root.trim_end_matches('/')))
    })
}

impl Studio {
    /// What was recorded in turn `turn` about `name`, a file, a symbol or a phrase (danielrispler/plotkeeper#126): the
    /// steps that changed, read or searched it, the commands that name it, and where Daniel's prompt or the agent's
    /// replies mention it. No sections when the turn never touched it. `None` when the session or turn is not known.
    pub fn ask_named(&self, session: &str, turn: usize, name: &str) -> Option<AskRecorded> {
        let session = self.session(session)?;
        let turn_ = session.turns.get(turn)?;
        let name = name.trim().to_lowercase();
        let has = |text: &str| !name.is_empty() && text.to_lowercase().contains(&name);
        let mut changed = vec![];
        let mut read = vec![];
        let mut searched = vec![];
        let mut named = vec![];
        for row in session.ledger.turn(turn) {
            let on = |text: &Option<String>| text.as_deref().is_some_and(has);
            let on_file = row.files().any(has);
            if row.edits() && on_file {
                changed.push(row);
            } else if row.tool == "Read" && on_file {
                read.push(row);
            } else if matches!(row.tool.as_str(), "Grep" | "Glob") && (on(&row.pattern) || on_file)
            {
                searched.push(row);
            } else if on(&row.command) || on_file || on(&row.pattern) {
                named.push(row);
            }
        }
        let mut facts = AskRecorded::default();
        facts.steps("Changed it", &changed);
        facts.steps("Read it", &read);
        facts.steps("Searched for it", &searched);
        facts.steps("Named in a command", &named);
        if has(&turn_.prompt) {
            facts.line("Named in Daniel's prompt", turn_.prompt.clone());
        }
        // The transcript holds the replies of the newest turn only.
        if turn + 1 == session.turns.len() {
            let replies: Vec<AskFact> = session
                .transcript
                .responses
                .iter()
                .filter(|r| has(r))
                .map(|r| AskFact {
                    at: None,
                    text: r.lines().next().unwrap_or_default().to_string(),
                })
                .collect();
            facts.add("Named in the agent's replies", replies);
        }
        Some(facts)
    }

    /// The files turns `from..=to` of session `session` changed, which the shell places to resolve an [`Anchor::Part`]. `None` when the
    /// session is not known or the turns are not its: `from` after `to`, or `to` past its last turn.
    pub fn turn_paths(&self, session: &str, from: usize, to: usize) -> Option<Vec<TurnPath>> {
        let session = self.session(session)?;
        let turns = session.turns.get(from..=to)?;
        let changed = turns.iter().zip(from..).flat_map(|(turn_, turn)| {
            let files = turn_.files.iter().flat_map(|f| &f.files);
            files.map(move |f| TurnPath {
                turn,
                root: f.root.clone(),
                path: f.path.clone(),
            })
        });
        Some(changed.collect())
    }

    /// The facts of a part's changed files, `files`, which the shell resolved from an [`Anchor::Part`]: the prompts of the turns that
    /// changed them, each file once with those turns, and the steps that edited them. `None` when the session is not known or there are
    /// no files.
    pub fn ask_part(&self, session: &str, files: &[TurnPath]) -> Option<AskRecorded> {
        let session = self.session(session)?;
        if files.is_empty() {
            return None;
        }
        let mut turns: Vec<usize> = files.iter().map(|f| f.turn).collect();
        turns.sort_unstable();
        turns.dedup();
        let mut facts = AskRecorded::default();
        facts.add(
            "Daniel asked",
            (turns.iter())
                .filter_map(|t| session.turns.get(*t))
                .map(|t| AskFact {
                    at: Some(t.started_at),
                    text: t.prompt.clone(),
                })
                .collect(),
        );
        // Each file once, in the order a turn first changed it, with the turns that changed it, as the page numbers them.
        let mut paths: Vec<(&str, Vec<usize>)> = Vec::new();
        let mut sorted: Vec<&TurnPath> = files.iter().collect();
        sorted.sort_by(|a, b| (a.turn, &a.path).cmp(&(b.turn, &b.path)));
        for file in sorted {
            match paths.iter_mut().find(|(p, _)| *p == file.path) {
                Some((_, turns)) => turns.push(file.turn + 1),
                None => paths.push((&file.path, vec![file.turn + 1])),
            }
        }
        facts.add(
            "Files it changed",
            (paths.into_iter())
                .map(|(path, turns)| {
                    let list = turns.iter().map(ToString::to_string).collect::<Vec<_>>();
                    let word = if turns.len() == 1 { "turn" } else { "turns" };
                    AskFact {
                        at: None,
                        text: format!("{path} ({word} {})", list.join(", ")),
                    }
                })
                .collect(),
        );
        let edited: Vec<&Row> = (turns.iter())
            .flat_map(|t| session.ledger.turn(*t).map(move |r| (*t, r)))
            .filter(|(t, r)| {
                r.edits() && (files.iter()).any(|f| f.turn == *t && on_file(r, &f.root, &f.path))
            })
            .take(STEPS)
            .map(|(_, r)| r)
            .collect();
        facts.steps("Steps that edited them", &edited);
        Some(facts)
    }

    /// The recorded facts of `anchor` in session `session`: from its ledger, and from the event log at `log` through the
    /// ledger's offsets, with no search's text. `None` when the session or the thing is not known. It reads the log, so a
    /// caller that holds a lock on the studio takes `ask_recorded` and reads after.
    pub fn ask_facts(&self, session: &str, anchor: &Anchor, log: &Path) -> Option<AskFacts> {
        Some(self.ask_recorded(session, anchor)?.read(log, |_| false))
    }

    /// The facts of `anchor` the ledger holds, and the row whose output the event log holds, with no file read (spec
    /// danielrispler/plotkeeper#548). `None` when the session or the thing is not known.
    #[allow(
        clippy::too_many_lines,
        reason = "left whole when the lint came in (#555); spec #548 names no split of it"
    )]
    pub fn ask_recorded(&self, session: &str, anchor: &Anchor) -> Option<AskRecorded> {
        let session = self.session(session)?;
        let ledger = &session.ledger;
        let who = |agent: &Option<String>| match agent {
            None => "the session's agent".to_string(),
            Some(id) => session
                .agents
                .iter()
                .find(|a| &a.agent.id == id)
                .map_or(id.clone(), |a| a.name.clone()),
        };
        let mut facts = AskRecorded::default();
        match anchor {
            Anchor::File {
                turn, root, path, ..
            } => {
                let turn_ = session.turns.get(*turn)?;
                facts.line("Daniel asked", turn_.prompt.clone());
                let rows: Vec<&Row> = ledger.turn(*turn).collect();
                let edited: Vec<&Row> = rows
                    .iter()
                    .copied()
                    .filter(|r| r.edits() && on_file(r, root, path))
                    .collect();
                facts.add(
                    "Steps that edited it",
                    edited
                        .iter()
                        .map(|r| AskFact {
                            at: r.started_at,
                            text: format!("{} by {}", r.tool, who(&r.agent)),
                        })
                        .collect(),
                );
                if let Some(first) = edited.first() {
                    let at = rows.iter().position(|r| std::ptr::eq(*r, *first))?;
                    let before: Vec<&Row> = (rows[..at].iter().copied())
                        .filter(|r| r.agent == first.agent && !r.edits())
                        .collect();
                    let skip = before.len().saturating_sub(BEFORE);
                    facts.steps("Read or searched before the first edit", &before[skip..]);
                }
            }
            Anchor::Check { agent, call } => {
                let row = ledger.row(agent.as_deref(), call)?;
                facts.line("Command", row.command.clone().unwrap_or_default());
                facts.check = Some(row.clone());
            }
            Anchor::Subagent { agent } => {
                let worker = session.agents.iter().find(|a| &a.agent.id == agent)?;
                facts.line("Its prompt", worker.prompt.clone());
                let rows: Vec<&Row> = ledger
                    .rows()
                    .iter()
                    .filter(|r| r.agent.as_deref() == Some(agent))
                    .collect();
                facts.steps("Its steps", &rows[..rows.len().min(STEPS)]);
                let mut files: Vec<&str> = rows
                    .iter()
                    .filter(|r| r.edits())
                    .flat_map(|r| r.files())
                    .collect();
                files.sort();
                files.dedup();
                facts.add(
                    "Files it changed",
                    files
                        .into_iter()
                        .map(|f| AskFact {
                            at: None,
                            text: f.into(),
                        })
                        .collect(),
                );
            }
            // Core cannot place files in parts: the shell resolves a part to its files and asks `ask_part`.
            Anchor::Part { .. } => return None,
            Anchor::Headline { turn } => {
                let turn_ = session.turns.get(*turn)?;
                facts.line("Daniel asked", turn_.prompt.clone());
                if let Some(files) = &turn_.files {
                    let count = |n: Option<u64>| n.map_or("?".to_string(), |n| n.to_string());
                    facts.add(
                        "Files",
                        files
                            .files
                            .iter()
                            .map(|f| AskFact {
                                at: None,
                                text: format!(
                                    "{} +{} −{}",
                                    f.path,
                                    count(f.added),
                                    count(f.removed)
                                ),
                            })
                            .collect(),
                    );
                }
                facts.add(
                    "Checks",
                    turn_
                        .checks
                        .iter()
                        .map(|c| AskFact {
                            at: None,
                            text: format!("{} {:?}", c.suite, c.status).to_lowercase(),
                        })
                        .collect(),
                );
            }
        }
        Some(facts)
    }
}

/// What the studio holds of an Ask anchor (`Studio::ask_recorded`): a plain value copied out of it, so the event log
/// is read with no lock on the studio held.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AskRecorded {
    facts: AskFacts,
    /// Each step that shows no text of its search yet: its section, its place there and its ledger row.
    searches: Vec<(usize, usize, Row)>,
    /// A check's ledger row: its exit code and output are in the event log.
    check: Option<Row>,
}

impl AskRecorded {
    /// The facts, with a check's exit code and the end of its output read from the event log at `log`; none when the
    /// log holds no end of the check, as when its day was deleted. A search shows its text when the log still holds its
    /// call and `shown` says so of it: a ledger row does not say which files were searched.
    pub fn read(self, log: &Path, shown: impl Fn(Value) -> bool) -> AskFacts {
        let Ok(facts) =
            self.read_with(log, shown, |output| Ok::<_, Infallible>(output.to_string()));
        facts
    }

    /// `read`, with the whole output passed through `clear` before its end is cut.
    pub fn read_with<E>(
        mut self,
        log: &Path,
        shown: impl Fn(Value) -> bool,
        clear: impl FnOnce(&str) -> Result<String, E>,
    ) -> Result<AskFacts, E> {
        for (section, fact, row) in std::mem::take(&mut self.searches) {
            let call = row.details(log).ok().and_then(|d| d.start.or(d.end));
            if let (Some(call), Some(text)) = (call, &row.pattern)
                && shown(call)
            {
                self.facts.sections[section].facts[fact].text = format!("{} {text}", row.tool);
            }
        }
        let Some(row) = self.check.take() else {
            return Ok(self.facts);
        };
        match logged_output(&row, log) {
            Ok(None) => {}
            Ok(Some(output)) => {
                let code =
                    exit_code(&row).map_or("The log does not say".to_string(), |c| c.to_string());
                self.line("Exit code", code);
                self.line("End of the output", tail(&clear(&output)?));
            }
            Err(e) => self.line("Output", format!("It could not be read: {e}")),
        }
        Ok(self.facts)
    }
}

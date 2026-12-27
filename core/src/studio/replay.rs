//! Taking one event log line: live, with its fingerprints' changes, or replayed at start.

use super::*;
use crate::paths;

/// Both live fingerprint lookups and replay see the same path spelling. Tool input stays
/// exactly as logged for the permission hook's whole-input match.
fn read_paths(mut event: Event) -> Event {
    let windows_line = paths::drive(&event.cwd);
    let read = |path: &mut String| {
        let form = paths::read(path, windows_line);
        if form.as_ref() != path {
            *path = form.into_owned();
        }
    };
    read(&mut event.cwd);
    event
        .studio_touched_roots
        .iter_mut()
        .flatten()
        .for_each(read);
    for trees in [&mut event.studio_turn_start, &mut event.studio_turn_end] {
        *trees = std::mem::take(trees)
            .into_iter()
            .map(|(mut root, tree)| {
                read(&mut root);
                (root, tree)
            })
            .collect();
    }
    for happened in &mut event.happened {
        match happened {
            Happened::ToolStart { tool, .. }
            | Happened::ToolEnd { tool, .. }
            | Happened::Answered { tool, .. }
            | Happened::PermissionAsked { tool } => {
                let named = [&mut tool.path, &mut tool.read];
                named.into_iter().flatten().for_each(read);
            }
            _ => {}
        }
    }
    event
}

/// Whether conversation `id` is a subagent of the session of `root`, its root: once that one is in memory, unless `id` has a
/// row of its own (#1786).
fn joins(
    sessions: &HashMap<String, Session>,
    rows: &HashMap<String, String>,
    id: &str,
    root: &str,
) -> bool {
    let root = rows.get(root).map_or(root, String::as_str);
    !sessions.contains_key(id) && sessions.contains_key(root)
}

impl Studio {
    /// Takes one live event log line that the shell took no fingerprint for, and returns what the
    /// shell must do.
    pub fn apply(&mut self, line: &str) -> Vec<Output> {
        self.apply_with_changes(line, BTreeMap::new())
    }

    /// Takes one live event log line, with what the shell's fingerprints before it found: the change
    /// in each worktree `fingerprint_folders` named since its base, by the fingerprint's key, with no
    /// entry when nothing changed or the shell took none. Returns what the shell must do. A line that
    /// is not a hook event is skipped.
    pub fn apply_with_changes(
        &mut self,
        line: &str,
        changes: BTreeMap<String, Change>,
    ) -> Vec<Output> {
        self.take(line, changes, false)
    }

    /// `apply_with_changes`, which on a replayed line keeps the turn it ends for `backfill`.
    pub(super) fn take(
        &mut self,
        line: &str,
        mut changes: BTreeMap<String, Change>,
        replay: bool,
    ) -> Vec<Output> {
        // Before an adapter reads it, as agy's keeps state of its own.
        if self.is_erased(line) || Erasure::of_line(line).is_some() {
            self.pass_over(line);
            return Vec::new();
        }
        let events = self.events(line);
        // A line's newline is not part of it; one the caller left off is counted all the same.
        let len = line.strip_suffix('\n').unwrap_or(line).len() as u64;
        let at = Bytes {
            file: self.log_end.file.clone(),
            offset: self.log_end.offset,
            len,
        };
        self.log_end.offset += len + 1;
        let mut outputs = Vec::new();
        for mut event in events {
            event.line = at.clone();
            let own = event.agent_id.is_none().then(|| event.session_id.clone());
            outputs.extend(self.take_event(event, &mut changes, replay));
            if let Some(id) = own {
                self.join_workers(&id);
            }
        }
        outputs
    }

    /// Makes each session that works for session `root`, whose line came just now, a subagent of it (#1786).
    fn join_workers(&mut self, root: &str) {
        let mut workers: Vec<(u64, String)> = (self.agy.conversations.iter())
            .filter(|(_, conversation)| conversation.root.as_deref() == Some(root))
            .filter_map(|(id, _)| Some((self.sessions.get(id)?.agent.started_at, id.clone())))
            .collect();
        workers.sort();
        for (_, id) in workers {
            if !self.sessions.contains_key(root) {
                return;
            }
            let Some(worker) = self.sessions.remove(&id) else {
                continue;
            };
            if let Some(session) = self.sessions.get_mut(root) {
                session.take_in(worker, |call| agy::own_call(&id, call), &self.roots);
            }
            if self.held.as_ref() == Some(&id) {
                self.held = None;
            }
            if self.selected.as_ref() == Some(&id) {
                self.selected = Some(root.into());
                self.viewed = Some(id.clone());
            }
            self.rows.insert(id, root.into());
        }
    }

    /// The events of one log line, read by the agent its hook entry named (#355): Claude's, agy's,
    /// Codex's, Qwen Code's, or none and drift for an agent plotkeeper cannot read or a line its agent's parser
    /// cannot read. A line that names none is Claude's by its shape, or else agy's.
    pub(super) fn events(&mut self, line: &str) -> Vec<Event> {
        let events = match claude::parse(line) {
            Ok(event) => vec![event],
            Err(_) => match Named::of(line) {
                Named::Agy => {
                    let joins = |id: &str, root: &str| joins(&self.sessions, &self.rows, id, root);
                    self.agy.events(line, joins).unwrap_or_default()
                }
                Named::Parsed(parse, at) => match parse(line) {
                    Ok(event) => vec![event],
                    Err(_) => {
                        self.agy.drift(at, AgyDriftKind::Agent);
                        Vec::new()
                    }
                },
                Named::Other(at) => {
                    self.agy.drift(at, AgyDriftKind::Agent);
                    Vec::new()
                }
            },
        };
        events.into_iter().map(read_paths).collect()
    }

    /// The main event `line` would give, with agy's state left as it is.
    pub(super) fn peek(&self, line: &str) -> Option<Event> {
        match claude::parse(line) {
            Ok(event) => Some(event),
            Err(_) => match Named::of(line) {
                Named::Agy => {
                    let joins = |id: &str, root: &str| joins(&self.sessions, &self.rows, id, root);
                    self.agy.peek(line, joins)
                }
                Named::Parsed(parse, _) => parse(line).ok(),
                Named::Other(_) => None,
            },
        }
        .map(read_paths)
    }

    /// Sets session `id`'s estimate from the start of its phase, from the sessions of its kind that
    /// started before it and have ended (danielrispler/Falinks#461, decision 14), in memory or out of it
    /// (`Studio::keep_stored_work`): a paused session's time may be cut short.
    pub(super) fn estimate(&mut self, id: &str) {
        let Some(session) = self.sessions.get(id) else {
            return;
        };
        let work = &session.work;
        let in_memory = (self.sessions.values())
            .filter(|s| s.ended)
            .map(|s| (s.agent.started_at, &s.work));
        // One that came back is in both, and memory's copy counts.
        let stored = (self.stored_work.iter())
            .filter(|w| {
                let held = self.sessions.get(&w.id);
                held.is_none_or(|s| s.agent.started_at != w.started_at)
            })
            .map(|w| (w.started_at, &w.work));
        let past: Vec<&Work> = in_memory
            .chain(stored)
            .filter(|(started_at, past)| {
                *started_at < session.agent.started_at
                    && work.kind.is_some()
                    && past.kind == work.kind
            })
            .map(|(_, past)| past)
            .collect();
        let range = work.phase().and_then(|p| range(&past, p, MIN_HISTORY));
        if let Some(session) = self.sessions.get_mut(id) {
            session.work.estimate.range = range;
        }
    }

    /// A new studio with `lines` replayed into it, in order.
    pub fn replayed<S: AsRef<str>>(lines: impl IntoIterator<Item = S>) -> Self {
        let mut studio = Self::default();
        lines
            .into_iter()
            .for_each(|line| studio.replay(line.as_ref()));
        studio
    }

    /// The lines given next are the event log's day file `file`'s, by its name, from its start.
    pub fn next_file(&mut self, file: &str) {
        self.log_end = Position {
            file: file.into(),
            offset: 0,
        };
    }

    /// Recovers just the first observation of a cached session's current pid from a line of the saved prefix.
    /// A different pid resets the observation, including when a session went from A to B and back to A.
    pub fn replay_pid(&mut self, line: &str) {
        let Some(event) = self.peek(line) else { return };
        let Some(pid) = event.studio_pid else { return };
        let id = self
            .rows
            .get(&event.session_id)
            .unwrap_or(&event.session_id);
        if let Some(session) = self.sessions.get_mut(id) {
            if session.pid != Some(pid) {
                session.pid_first_seen = None;
            } else if session.pid_first_seen.unwrap_or(0) == 0 {
                session.pid_first_seen = Some(event.studio_received_ms);
            }
        }
    }

    /// Takes one event log line replayed at app start. It updates state exactly like `apply` and
    /// requests nothing, so turns that ended while the app was down get no summaries and no notices
    /// here.
    pub fn replay(&mut self, line: &str) {
        self.take(line, BTreeMap::new(), true);
    }
}

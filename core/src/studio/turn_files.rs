//! The turns whose files the shell diffs, and what it found.

use super::*;
use crate::paths;
use crate::turn_files::{self, KeptTurnFiles, TurnFile};

impl Studio {
    /// Worktrees named by recorded turns, even in deleted sessions and outside the diff window.
    pub fn turn_roots(&self) -> impl Iterator<Item = &str> {
        self.sessions.values().flat_map(Session::turn_roots)
    }

    /// The trees the hook recorded of worktree `root` for turn `turn` of `session`: its start, and its end once the
    /// turn ended (danielrispler/plotkeeper#114) and no worker it spawned runs on there (danielrispler/plotkeeper#142).
    pub fn turn_trees(
        &self,
        session: &str,
        turn: usize,
        root: &str,
    ) -> Option<(String, Option<String>)> {
        let session = self.session(session)?;
        let (start, end) = session.turns.get(turn)?.trees.get(root)?.clone();
        // A late line gives the running turn an end tree before its end (#1601).
        let runs = session.in_turn() && session.current_turn() == Some(turn);
        let open = runs || session.open_roots().contains(&(turn, root.into()));
        Some((start, end.filter(|_| !open)))
    }

    /// The turns whose files the shell should diff now, newest first, at most `limit`
    /// (danielrispler/plotkeeper#111): a running turn each 5 seconds, its end tree taken on demand,
    /// and an ended one of the last 7 days once, from the trees the hook recorded.
    pub fn turn_diffs(&mut self, now: u64, limit: usize) -> Vec<TurnDiff> {
        let mut asks = Vec::new();
        for session in self.sessions.values_mut() {
            if !session.capabilities.turn_trees || session.deleted {
                continue;
            }
            let running = session.open_roots();
            let windows: Vec<(u64, u64)> = (0..session.turns.len())
                .map(|index| session.trees_window(index))
                .collect();
            let (turns, session_ended, last_event) = (
                session.turns.len(),
                session.ended,
                session.agent.last_event_at,
            );
            let planning = session.work.planning.is_some();
            for (index, turn) in session.turns.iter_mut().enumerate() {
                // A turn with no end of an ended session, or before a later turn, is over all
                // the same.
                let stale = turn.ended_at.is_none() && (session_ended || index + 1 < turns);
                let ended = turn.ended_at.is_some() || stale;
                let open = |root: &String| !ended || running.contains(&(index, root.clone()));
                // Final once it ended and no worker it spawned runs on in one of its worktrees.
                let last = ended && !turn.trees.keys().any(open);
                // A turn that never ended (its session was killed) ages from its start.
                let recent = turn.ended_at.unwrap_or(turn.started_at) + turn_files::SINCE_MS >= now;
                let due = match turn.files_asked {
                    None => true,
                    Some((_, true)) => false,
                    // The worktree only changes through the agent's own events, so a turn still open is asked again only
                    // once its session has had one since the last ask: a killed session's turn keeps its last result.
                    Some((at, false)) => {
                        now.saturating_sub(at) >= turn_files::RUNNING_REFRESH_MS
                            && (last || session.agent.last_event_at >= at)
                    }
                };
                // A turn out of the window, or one already asked for the last time (stored, or settled as too large
                // before its `Stop`), is never asked again: what its `Stop` held goes on without its files.
                if !recent || matches!(turn.files_asked, Some((_, true))) {
                    self.released.extend(release(&mut turn.held, planning));
                }
                if !recent || !due || turn.trees.is_empty() {
                    continue;
                }
                let trees: Vec<TurnTrees> = turn
                    .trees
                    .iter()
                    // An ended turn's worktree with no end tree has nothing to compare.
                    .filter(|(root, (_, end))| open(root) || end.is_some())
                    .map(|(root, (start, end))| TurnTrees {
                        root: root.clone(),
                        start: start.clone(),
                        end: end.clone().filter(|_| !open(root)),
                    })
                    .collect();
                if trees.is_empty() {
                    // None of its worktrees has an end tree, which only an ended turn with no worker left lacks: it
                    // is never asked, so what its `Stop` held goes on without its files.
                    turn.files_asked = Some((now, last));
                    self.released.extend(release(&mut turn.held, planning));
                } else {
                    let session_id = session.agent.id.clone();
                    let ask = TurnDiff {
                        session_id,
                        turn: index,
                        ended: last,
                        trees,
                        window: windows[index],
                    };
                    // A stale turn sorts by its start, or the session's last event, never as now.
                    let at = match turn.ended_at {
                        Some(at) => at,
                        None if !stale => now,
                        None if session_ended => last_event,
                        None => turn.started_at,
                    };
                    asks.push((at, ask));
                }
            }
        }
        asks.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        asks.truncate(limit);
        // Only the asks that survive the cut are asked, so the rest are due again in the next pass.
        for (_, ask) in &asks {
            let turn = self
                .sessions
                .get_mut(&ask.session_id)
                .and_then(|s| s.turns.get_mut(ask.turn));
            if let Some(turn) = turn {
                turn.files_asked = Some((now, ask.ended));
                turn.files_due = true;
            }
        }
        asks.into_iter().map(|(_, ask)| ask).collect()
    }

    /// What the `Stop`s of the turns whose files `turn_diffs` gave up on held: each turn's round request while its
    /// session is still in planning or triage, then its summary request. Taken once.
    pub fn released(&mut self) -> Vec<Output> {
        std::mem::take(&mut self.released)
    }

    /// The diff the shell is asked for to write the summary of the turn named `id`
    /// (`SummaryRequest::id`): its trees as they ended. `None` for a turn with no trees. As `final_turn_files`, `turn_files_snapshot`
    /// and `facts_of`, it also finds the session in the viewing slot.
    pub fn summary_ask(&self, id: &str) -> Option<TurnDiff> {
        let session = self
            .known()
            .find(|s| s.turns.iter().any(|t| t.id.as_deref() == Some(id)))?;
        let (index, turn) = session
            .turns
            .iter()
            .enumerate()
            .find(|(_, t)| t.id.as_deref() == Some(id))?;
        let trees: Vec<TurnTrees> = (turn.trees.iter())
            .filter_map(|(root, (start, end))| {
                let end = end.clone()?;
                Some(TurnTrees {
                    root: root.clone(),
                    start: start.clone(),
                    end: Some(end),
                })
            })
            .collect();
        (session.capabilities.turn_trees && !trees.is_empty()).then(|| TurnDiff {
            session_id: session.agent.id.clone(),
            turn: index,
            ended: true,
            trees,
            window: session.trees_window(index),
        })
    }

    /// The files the turn of `ask` keeps, once they are its last: they were found while every session that worked beside it was in
    /// memory. `None` for a turn whose files are still to be asked for, and for one that has none.
    pub fn final_turn_files(&self, ask: &TurnDiff) -> Option<TurnFiles> {
        let turn = self.session(&ask.session_id)?.turns.get(ask.turn)?;
        let last = matches!(turn.files_asked, Some((_, true))) && !turn.files_due;
        turn.files.clone().filter(|_| last)
    }

    /// The facts of the turn `ask` names, from the files `compute_turn_files` found for it.
    pub fn facts_of(&self, ask: &TurnDiff, found: Option<TurnFiles>) -> Facts {
        let Some(session) = self.session(&ask.session_id) else {
            return Facts::default();
        };
        let Some(turn) = session.turns.get(ask.turn) else {
            return Facts::default();
        };
        let found = found.unwrap_or_default();
        Facts {
            files: found
                .files
                .into_iter()
                .map(|file| FactFile {
                    file,
                    hunk: String::new(),
                })
                .collect(),
            checks: checks::ended(&turn.checks),
            external: 0,
        }
    }

    /// Marks the turn of `ask` as asked for the last time, for one whose diff the shell skipped as
    /// too large: it is not asked again until a new tree lands.
    pub fn settle_turn_files(&mut self, ask: &TurnDiff) {
        let turn = self
            .sessions
            .get_mut(&ask.session_id)
            .and_then(|s| s.turns.get_mut(ask.turn));
        if let Some(turn) = turn {
            turn.files_asked = Some((0, true));
        }
    }

    /// Takes what the shell found for `ask`: the numstat of each of its worktrees, `None` when git
    /// could not diff them. The turn's files are every file that differs, but those another
    /// session's or turn's call names (danielrispler/plotkeeper#207). The shell does the three
    /// steps apart, the matching with the core unlocked: `turn_files_snapshot`,
    /// `compute_turn_files`, `store_turn_files`.
    pub fn set_turn_files(&mut self, ask: &TurnDiff, diffs: Option<Vec<RootDiff>>) -> Vec<Output> {
        let found = diffs.map(|diffs| {
            let snapshot = self.turn_files_snapshot(ask, &diffs);
            compute_turn_files(&snapshot, diffs)
        });
        self.store_turn_files(ask, found)
    }

    /// Stores the files `compute_turn_files` found for `ask`, `None` when git could not diff the turn. Returns what the
    /// turn's `Stop` held until then (spec #967, "Extraction"): its round request while the session is still in planning
    /// or triage after them, then its summary request.
    pub fn store_turn_files(&mut self, ask: &TurnDiff, found: Option<TurnFiles>) -> Vec<Output> {
        if let Some(found) = &found {
            self.touch_changed(&ask.session_id, ask.turn, found);
        }
        let Some(session) = self.sessions.get_mut(&ask.session_id) else {
            return Vec::new();
        };
        let mut held = Vec::new();
        if let Some(turn) = session.turns.get_mut(ask.turn) {
            let paths = found.iter().flat_map(|f| &f.files).map(|f| f.path.as_str());
            session.work.turn_changed(turn.started_at, paths);
            turn.files_before = match found {
                Some(_) => None,
                None => turn.files.take().or(turn.files_before.take()),
            };
            turn.files = found;
            turn.files_due = false;
            held = release(&mut turn.held, session.work.planning.is_some());
        }
        session.update_unseen();
        held
    }

    /// The line to keep for `ask` once its files are stored (#1082): only a final answer is, of an ended turn
    /// (`ended`) that has files.
    pub fn kept_turn_files(&self, ask: &TurnDiff) -> Option<KeptTurnFiles> {
        if !ask.ended {
            return None;
        }
        let turn = self.session(&ask.session_id)?.turns.get(ask.turn)?;
        Some(KeptTurnFiles {
            session_id: ask.session_id.clone(),
            turn: ask.turn,
            at: turn.ended_at.unwrap_or(turn.started_at),
            trees: turn.trees.clone(),
            files: turn.files.clone()?,
        })
    }

    /// Gives each turn the files a line kept for it, when its trees are still the line's, and marks its ask final, so
    /// no pass diffs it again; call it after the resume and replay, before the first pass. A later line for a turn wins.
    /// An older plotkeeper that met a stored session again counted its turns from there, so a line whose turn has other trees
    /// is of the turn that has them.
    pub fn restore_turn_files(&mut self, kept: impl IntoIterator<Item = KeptTurnFiles>) {
        let mut last = HashMap::new();
        for line in kept {
            let turns = self.session(&line.session_id).map(|s| &s.turns);
            let has = |turn: &crate::Turn| turn.trees == line.trees;
            let index = turns.and_then(|turns| match turns.get(line.turn) {
                Some(turn) if has(turn) => Some(line.turn),
                _ if line.trees.is_empty() => None,
                _ => turns.iter().position(has),
            });
            if let Some(index) = index {
                last.insert((line.session_id.clone(), index), line);
            }
        }
        for ((session_id, index), line) in last {
            let turn = self.session(&session_id).and_then(|s| s.turns.get(index));
            if turn.is_none_or(|turn| matches!(turn.files_asked, Some((_, true)))) {
                continue;
            }
            self.touch_changed(&session_id, index, &line.files);
            let Some(session) = self.sessions.get_mut(&session_id) else {
                continue;
            };
            let turn = &mut session.turns[index];
            let paths = line.files.files.iter().map(|f| f.path.as_str());
            session.work.turn_changed(turn.started_at, paths);
            turn.files = Some(line.files);
            turn.files_asked = Some((0, true));
            session.update_unseen();
        }
    }

    /// Puts each agent of session `id` on the file a command of its changed in turn `turn`, by the turn's new answer `found`
    /// (spec #1556, "What the server says").
    fn touch_changed(&mut self, id: &str, turn: usize, found: &TurnFiles) {
        let touches = self
            .sessions
            .get(id)
            .map_or_default(|session| self.changed_by_commands(session, turn, found));
        let Some(session) = self.sessions.get_mut(id) else {
            return;
        };
        for (agent, path, at) in touches {
            session.touch(agent.as_deref(), Some(turn), (path, true), at);
        }
    }

    /// The file that a command of each agent last changed, of those that `found` has and the answer before did not, or not
    /// so. A file is as old as the end of the last command of its agent that names it. Of several as old, it is the one
    /// with most changed lines, then the first by path.
    fn changed_by_commands(
        &self,
        session: &Session,
        turn: usize,
        found: &TurnFiles,
    ) -> Vec<(Option<String>, String, u64)> {
        let Some(kept) = session.turns.get(turn) else {
            return Vec::new();
        };
        // When the shell looked: it was asked then, or the turn was over. An answer kept from before a restart, or one new
        // trees overtook, has no ask.
        let asked = kept
            .files_asked
            .map_or(session.agent.last_event_at, |(at, _)| at);
        let until = asked.min(session.trees_window(turn).1);
        // A file names its agent by name. shortcut: of two of one name neither moves; keep the id in `TurnFile` if that shows.
        let named = |name: &str| {
            let own = (session.capabilities.agent == name).then_some(None);
            let spawned = session.agents.iter().filter(|a| a.turn == Some(turn));
            let mut all = spawned
                .filter(|a| a.name == name)
                .map(|a| Some(a.agent.id.clone()))
                .chain(own);
            all.next().filter(|_| all.next().is_none())
        };
        let before = kept.files.as_ref().or(kept.files_before.as_ref());
        let before: HashMap<_, _> = (before.into_iter().flat_map(|f| &f.files))
            .map(|f| ((&f.root, &f.path), f))
            .collect();
        // An agent whose touch is newer than any this answer could give is left out, so that a restart, which takes every
        // kept answer of a week, matches only the last ones.
        let stands = |id: &Option<String>| {
            let agent = match id {
                Some(id) => session.subagent(id).map(|a| &a.agent),
                None => Some(&session.agent),
            };
            let now = id.is_some() || session.current_turn() == Some(turn);
            let touch = agent.and_then(|a| a.last_touch.as_ref());
            touch.is_some_and(|t| (t.changed, t.at) >= (now, until))
        };
        let new = (found.files.iter())
            .filter(|f| before.get(&(&f.root, &f.path)) != Some(f))
            .filter_map(|f| Some((f, f.agent.as_deref().and_then(named)?)))
            .filter(|(_, agent)| !stands(agent));
        let mut by_root: BTreeMap<&str, Vec<(&TurnFile, Option<String>)>> = BTreeMap::new();
        for (file, agent) in new {
            by_root.entry(&file.root).or_default().push((file, agent));
        }
        if by_root.is_empty() {
            return Vec::new();
        }
        let commands: Vec<&Row> = (session.ledger.turn(turn))
            .filter(|r| r.kind == ToolKind::Command && made(r))
            .filter(|r| r.at().is_none_or(|at| at <= until))
            .collect();
        // A file that an edit call names, any agent's or another session's while the turn ran, is that call's: its own
        // event says who changed it and when, and a command that names it may only have read it.
        let edits: Vec<&Row> = (session.ledger.turn(turn))
            .chain(self.other_rows(&session.agent.id, turn, session.trees_window(turn)))
            .filter(|r| r.edits() && made(r))
            .collect();
        let ended = |rows: &[&Row], agent: &Option<String>| {
            let own = rows.iter().filter(|r| r.agent == *agent);
            own.map(|r| {
                // A server left in the background changes nothing more.
                let started = r.at().filter(|_| r.background);
                r.finished().or(started).unwrap_or(until).min(until)
            })
            .max()
        };
        let mut last = BTreeMap::new();
        for (root, new) in by_root {
            let paths = edits.iter().filter_map(|r| r.file.as_deref());
            let edited: HashSet<_> = paths
                .filter_map(|path| Some(paths::key(root, self.roots.inside(root, path)?)))
                .collect();
            let files: Vec<&TurnFile> = new.iter().map(|(file, _)| *file).collect();
            let naming = turn_files::naming_rows(&commands, root, &files);
            for ((file, agent), naming) in new.into_iter().zip(naming) {
                if edited.contains(&paths::key(root, &file.path)) {
                    continue;
                }
                let at = ended(&naming, &agent).or_else(|| ended(&commands, &agent));
                let lines = file.added.unwrap_or(0) + file.removed.unwrap_or(0);
                let path = format!("{}/{}", root.trim_end_matches('/'), file.path);
                let worker = agent.as_deref().and_then(|id| session.subagent(id));
                let folder = worker.map_or(&session.cwd, |worker| &worker.root);
                if !session.places(&path, folder, &self.roots) {
                    continue;
                }
                let this = (Reverse(at.unwrap_or(until)), Reverse(lines), path);
                let first = last.entry(agent).or_insert_with(|| this.clone());
                if this < *first {
                    *first = this;
                }
            }
        }
        last.into_iter()
            .map(|(agent, (Reverse(at), _, path)): (_, (_, Reverse<u64>, _))| (agent, path, at))
            .collect()
    }

    /// The calls made from `since` until `until` that are not of turn `turn` of session `id`: another session's, or another
    /// turn's of its own.
    fn other_rows<'a>(
        &'a self,
        id: &'a str,
        turn: usize,
        (since, until): (u64, u64),
    ) -> impl Iterator<Item = &'a Row> {
        let rows = |s: &'a Session| s.ledger.rows().iter().map(move |r| (s, r));
        self.known()
            .flat_map(rows)
            .filter(move |(s, r)| s.agent.id != id || r.turn != Some(turn))
            .map(|(_, r)| r)
            .filter(move |r| r.at().is_some_and(|at| (since..=until).contains(&at)))
    }

    /// What the matching of the files of `ask` among `diffs` reads: the calls that touched the same
    /// worktrees while its trees ran, which name the files that differ but are not the turn's, and
    /// the turn's own, which name those that are. Another call is any of another session's, and any
    /// of its own session's other turns.
    pub fn turn_files_snapshot(&self, ask: &TurnDiff, diffs: &[RootDiff]) -> TurnFilesSnapshot {
        let (session_id, turn) = (&ask.session_id, ask.turn);
        let Some(session) = self.session(session_id) else {
            return TurnFilesSnapshot::default();
        };
        let others = self.other_rows(session_id, turn, session.trees_window(turn));
        let others: Vec<&Row> = others.filter(|r| made(r)).collect();
        let ours: Vec<&Row> = (session.ledger.turn(turn)).filter(|r| made(r)).collect();
        let name = |agent: &Option<String>| match agent {
            Some(id) => session.agent_name(id).to_string(),
            None => session.capabilities.agent.to_string(),
        };
        let worker = |root: &str| {
            let spawned = session.agents.iter().filter(|a| a.turn == Some(turn));
            let mut own = spawned
                .filter(|a| crate::paths::same(&a.root, root) && session.has_cards(&a.agent.id));
            own.next().map(|a| name(&Some(a.agent.id.clone())))
        };
        TurnFilesSnapshot::of(
            &self.roots,
            diffs.iter().map(|d| d.root.as_str()),
            &others,
            &ours,
            |row| name(&row.agent),
            worker,
        )
    }
}

/// Whether the call `row` could change a file: not one Daniel rejected, nor an edit that failed.
fn made(row: &Row) -> bool {
    let rejected = row.outcome == Some(Outcome::Rejected);
    !rejected && !(row.edits() && row.failed())
}

/// What a turn's `Stop` held, taken: its round request only while its session is in `planning` or triage, then its
/// summary request.
fn release(held: &mut Vec<Output>, planning: bool) -> Vec<Output> {
    let mut held = std::mem::take(held);
    held.retain(|output| planning || !matches!(output, Output::Round(_)));
    held
}

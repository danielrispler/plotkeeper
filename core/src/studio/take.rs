//! `Studio::take_event`: one event into its session. It keeps the row and the marks Daniel made
//! (a rename, a prompt's name, a delete, an unhide, a clear) on the studio, then hands the event to a `Take`, whose
//! handlers each follow one kind of `Happened`, and settles the session's state from what they did.

use super::{Roots, Studio};
use crate::{
    Agent, Answer, BlockedCommand, BlockedStatus, Change, CheckLists, Decision, Fingerprint, Kind,
    NameRequest, Output, PlanMode, Prompt, Purpose, Question, RoundRequest, Sender, Session,
    Source, Span, State, Step, Stopped, Transcript, Turn, WaitingOn,
    checks::{self, matched},
    claude,
    codex_session::SessionFile,
    copilot,
    event::{Event, Happened, Origin, Start, Tool, ToolKind, TranscriptFormat},
    ledger::file_in,
    output::{Call, is_bare_command},
    session::{Block, Cause, STALE_AFTER_MS, card_id, claimed},
    shell_reads, transcript, wants_summary,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// How old a line that plotkeeper wrote can be and still tell the user something.
const FOUND_LATE_MS: u64 = 60_000;

impl Studio {
    /// Whether `event`, whose line names `own_id`, is of the row a worker had until it joined its session (#1786): a name, a
    /// hide or its process's end written of that row is not its session's.
    fn names_joined_worker(&self, own_id: &str, event: &Event) -> bool {
        let session = self.sessions.get(&event.session_id);
        event.session_id != own_id && session.is_some_and(|s| s.subagent(own_id).is_some())
    }

    /// Whether `event` is an end that its session has outlived: the agent's own of conversation `own_id`, which a `/clear` left
    /// before it (Codex sends it about a minute after the `/clear`, #1784), or a stale one the sweep wrote before the session's
    /// last event reached it, as the session spoke less than a day before the line (#854).
    fn ends_no_more(&self, own_id: &str, event: &Event) -> bool {
        let Some(session) = self.sessions.get(&event.session_id) else {
            return false;
        };
        let quiet = (event.studio_received_ms).saturating_sub(session.agent.last_event_at);
        event.happened.iter().any(|h| match h {
            Happened::SessionEnd => !event.written_by_studio() && session.resume_id != own_id,
            Happened::EndedStale => quiet < STALE_AFTER_MS,
            _ => false,
        })
    }

    /// Keeps the session that `event` is of as the row of `own_id`, the id its line names, and of the worker that sent it when
    /// that is a conversation of its own: its lines name it alone.
    fn keep_row(&mut self, own_id: &str, event: &Event) {
        let sends = event.has(|h| matches!(h, Happened::WorksForSession { .. }));
        let worker = event.agent_id.as_deref().filter(|_| sends);
        for id in [Some(own_id), worker].into_iter().flatten() {
            if id != event.session_id {
                self.rows.insert(id.to_owned(), event.session_id.clone());
            }
        }
    }

    /// Takes one event of a log line into its session's row, and returns what the shell must do.
    pub(super) fn take_event(
        &mut self,
        mut event: Event,
        changes: &mut BTreeMap<String, Change>,
        replay: bool,
    ) -> Vec<Output> {
        let own_id = event.session_id.clone();
        event.session_id = self.row(&event);
        if self.names_joined_worker(&own_id, &event) {
            return Vec::new();
        }
        // A line the server wrote is Claude-shaped whatever the session's agent, so it reads as the
        // session's own agent's (#352).
        if event.written_by_studio()
            && let Some(session) = self.sessions.get(&event.session_id)
        {
            event.capabilities = session.capabilities;
        }
        let continues = event.session_id != own_id && !self.rows.contains_key(&own_id);
        self.keep_row(&own_id, &event);
        if let Some(turn) = event.happened.iter().find_map(|h| match h {
            Happened::RoundExtracted(turn) => Some(turn),
            _ => None,
        }) {
            return self.take_round(&event.session_id, turn, event.studio_received_ms, replay);
        }
        if self.take_mark(&event) {
            if replay || !event.has(|h| matches!(h, Happened::Unhidden)) {
                return Vec::new();
            }
            return vec![Output::Unhidden {
                session_id: event.session_id,
            }];
        }
        if self.ends_no_more(&own_id, &event) {
            return Vec::new();
        }
        let known = self.sessions.get(&event.session_id);
        // An end of a session the core does not have, such as one begun before plotkeeper was installed or one deleted
        // for good, makes none (spec #1521, decision 9), nor does what a session file says of its subagents (#1785). A stored
        // session is brought back before its line gets here.
        let of_known = |h: &Happened| match h {
            Happened::SessionEnd | Happened::EndedInFile | Happened::SubagentFound { .. } => true,
            Happened::TasksReported(_) => event.written_by_studio(),
            _ => false,
        };
        if known.is_none() && event.has(of_known) {
            return Vec::new();
        }
        let past = known.and_then(|s| s.past_turn(&event));
        if let Some(session) = known {
            session.spare_running_turn(&mut event);
        }
        let looks = self.looks(&event);
        let touches = self.touches(&event);
        let called = if event.tool().is_some() {
            self.named_roots(&event)
        } else {
            Vec::new()
        };
        let session = self
            .sessions
            .entry(event.session_id.clone())
            .or_insert_with(|| {
                let mut agent = Agent::new(&event.session_id, event.studio_received_ms);
                agent.since.at = event.studio_received_ms;
                Session {
                    agent,
                    resumed: matches!(event.started_from(), Some(Start::Resume | Start::Fork)),
                    ..Session::default()
                }
            });
        copilot::read_reply(&mut event, session.reads_since());
        let command = event.tool().and_then(|t| t.command.as_deref());
        let mut take = Take {
            session,
            event: &event,
            changes,
            roots: &self.roots,
            check_lists: &self.check_lists,
            durations: &mut self.durations,
            replay,
            own: event.agent_id.is_none(),
            past,
            at: event.studio_received_ms,
            id: Some(event.call_id().to_string()).filter(|id| !id.is_empty()),
            called,
            starts: false,
            in_turn: false,
            outputs: Vec::new(),
        };
        take.follow_process();
        let before = take.track(&own_id, continues, command);
        take.bound_turns(before.ends_early, before.opens);
        take.credit_subagent_edit();
        take.take_looks(&looks, before.opens);
        take.follow_retries();
        for happened in &event.happened {
            take.happened(happened);
        }
        let (mut outputs, phase_started) = take.settle(touches, &before);
        self.drop_old_news(&event, &mut outputs);
        if phase_started {
            self.estimate(&event.session_id);
        }
        outputs
    }

    /// Takes the your-turn and the failed subagent out of `outputs` when `event` is an end that a session file told long after it
    /// happened, as one from while plotkeeper was not running is no news (#1783).
    fn drop_old_news(&self, event: &Event, outputs: &mut Vec<Output>) {
        let old = self.now.saturating_sub(event.studio_received_ms) > FOUND_LATE_MS;
        if old && event.written_by_studio() {
            outputs.retain(|o| !matches!(o, Output::YourTurn { .. } | Output::Failed { .. }));
        }
    }

    /// Takes a round's line at `at` (spec #967, "Needs you for an extracted round"): it opens its block on session
    /// `session_id` while the turn it names is the session's latest, which a live line that newly makes the session
    /// need Daniel tells the shell.
    fn take_round(&mut self, session_id: &str, turn: &str, at: u64, replay: bool) -> Vec<Output> {
        let Some(session) = self.sessions.get_mut(session_id) else {
            return Vec::new();
        };
        let before = session.state;
        if !session.ask_round(turn, at) {
            return Vec::new();
        }
        session.settle_state();
        let newly = before != State::NeedsYou && session.state == State::NeedsYou;
        if replay || !newly {
            return Vec::new();
        }
        vec![Output::QuestionsInReply {
            session_id: session_id.into(),
        }]
    }

    /// Takes a rename, a prompt's name, a delete, an unhide or a clear, which each name a known session and are none
    /// of its events. Returns whether the event was one.
    fn take_mark(&mut self, event: &Event) -> bool {
        if let Some(name) = event.happened.iter().find_map(|h| match h {
            Happened::Renamed(name) => Some(name),
            _ => None,
        }) {
            if let Some(session) = self.sessions.get_mut(&event.session_id) {
                session.name = Some(name.clone()).filter(|name| !name.is_empty());
            }
            return true;
        }
        if let Some(name) = event.happened.iter().find_map(|h| match h {
            Happened::PromptNamed(name) => Some(name),
            _ => None,
        }) {
            if let Some(session) = self.sessions.get_mut(&event.session_id) {
                session.prompt_name = Some(name.trim().to_owned()).filter(|n| !n.is_empty());
                session.name_after = None;
            }
            return true;
        }
        // A delete also drops the selection when it was this session.
        if event.has(|h| matches!(h, Happened::Deleted)) {
            if let Some(session) = self.sessions.get_mut(&event.session_id) {
                session.deleted = true;
            }
            if self.selected.as_deref() == Some(&event.session_id) {
                self.selected = None;
                self.viewed = None;
            }
            return true;
        }
        if event.has(|h| matches!(h, Happened::Unhidden)) {
            if let Some(session) = self.sessions.get_mut(&event.session_id) {
                session.deleted = false;
            }
            return true;
        }
        if let Some(seen) = event.happened.iter().find_map(|h| match h {
            Happened::TakenOffList(seen) => Some(*seen),
            _ => None,
        }) {
            // A prompt or start the page had not heard of when it sent the clear began work it must not hide (#1521).
            if let Some(session) = self.sessions.get_mut(&event.session_id)
                && seen.is_none_or(|seen| session.called_at <= seen)
            {
                session.off_list = true;
            }
            return true;
        }
        false
    }
}

/// What `Take::track` found before the event's turn changes: what the event does to its turn, and
/// the session as it was, for the outputs `Take::settle` raises.
struct Before {
    /// The event ends the running turn before it starts a new one.
    ends_early: bool,
    /// The event opens a turn.
    opens: bool,
    phases: usize,
    needs_you: bool,
    state: State,
    /// Its blocks, which the event may close (#892).
    blocks: Vec<Block>,
    /// How many decisions it had.
    decisions: usize,
}

/// One event being taken into its session: the session, the studio's state its handlers read, and
/// the outputs so far.
struct Take<'a> {
    session: &'a mut Session,
    event: &'a Event,
    /// What the shell's fingerprints found, by key; a handler takes the change it cards.
    changes: &'a mut BTreeMap<String, Change>,
    roots: &'a Roots,
    check_lists: &'a CheckLists,
    durations: &'a mut checks::Durations,
    replay: bool,
    /// The event is the session's own agent's, not a subagent's.
    own: bool,
    /// The earlier turn the event is of, when its line landed late (`Session::past_turn`).
    past: Option<usize>,
    at: u64,
    /// The event's call id, if it names one.
    id: Option<String>,
    /// The worktree roots its tool call names.
    called: Vec<String>,
    /// The event starts a turn, with the prompts queued for it.
    starts: bool,
    /// The session was in a turn before the event.
    in_turn: bool,
    outputs: Vec<Output>,
}

impl Take<'_> {
    /// The process facts every event carries: its pid, mode, model, branch, context size and
    /// transcript format.
    fn follow_process(&mut self) {
        let (session, event) = (&mut *self.session, self.event);
        // A deleted session that starts again, by a resume, is back in the list; a late end is not.
        session.deleted &= !event.session_starts();
        // A cleared one is back at its next prompt too, so running work is never invisible (#1523).
        if event.session_starts() || event.prompt().is_some() {
            session.off_list = false;
            session.called_at = session.called_at.max(event.studio_received_ms);
        }
        // An agent that was quiet for a day and speaks again is not gone; one of the studio's own
        // lines or a late end says nothing of it (#854).
        if session.ended_stale
            && !event.written_by_studio()
            && !event.has(|h| matches!(h, Happened::SessionEnd))
        {
            session.ended = false;
            session.ended_stale = false;
        }
        // The hooks are async, so the latest event can land before an earlier one.
        session.agent.last_event_at = session.agent.last_event_at.max(event.studio_received_ms);
        // A subagent's event is the same process as its session's.
        if event.studio_pid.is_some()
            && (event.studio_pid != session.pid || session.pid_first_seen.unwrap_or(0) == 0)
        {
            session.pid = event.studio_pid;
            session.pid_first_seen = Some(event.studio_received_ms);
        }
        if let Some(terminal) = &event.studio_terminal {
            session.terminal = Some(terminal.clone().named());
        }
        if let Some(mode) = event.permission_mode() {
            session.permission_mode = Some(mode.into());
        }
        session.capabilities = event.capabilities;
        if let Some(model) = event.model() {
            session.model = Some(model.into());
        }
        if let Some(branch) = event.branch() {
            session.transcript.branch = Some(branch.into());
        }
        if let Some(tokens) = event.context() {
            session.transcript.context = Some(transcript::Context { tokens });
        }
        session.transcript_file.format = event.capabilities.transcript_format;
    }

    /// Its work, its resume id, its subagents and its folder, before the event's turn changes; and
    /// the workers that failed or were promoted by it.
    fn track(&mut self, own_id: &str, continues: bool, command: Option<&str>) -> Before {
        let (session, event) = (&mut *self.session, self.event);
        // A replay never ticked a quiet session idle, so its stale end must not count the day it was
        // quiet as work (#854). Nor does an agent work while it waits for its usage limit to reset (#1672), once its turn ended:
        // the notice of the wait can be read before the line that ends the turn.
        let waits = session.transcript.limit_wait && !session.in_turn();
        let working = session.state == State::Running
            && !waits
            && !event.has(|h| matches!(h, Happened::EndedStale));
        session.work.passes(event.studio_received_ms, working);
        let phases = session.work.phases.len();
        // The old id of a fork goes on sending late events, but the fork is what `--resume` takes.
        if session.resume_id.is_empty() || event.session_starts() {
            session.resume_id = own_id.to_owned();
        }
        if continues && event.started_from() == Some(Start::Clear) {
            session.cleared.push(event.studio_received_ms);
        }
        let failed_before = session.failed_workers();
        self.in_turn = session.in_turn();
        let ends_early = session.ends_turn_early(event);
        self.starts = session.starts_turn(event);
        let opens = session.opens_turn(event);
        let helpers: Vec<String> = session
            .agents
            .iter()
            .filter(|a| a.kind == Kind::Helper)
            .map(|a| a.agent.id.clone())
            .collect();
        let its_own = |id: &String| self.changes.contains_key(id);
        let changed = event.agent_id.as_ref().is_some_and(its_own);
        let left = session.resume_id != own_id;
        session.track_agents(event, left, changed, self.roots);
        self.follow_folder(own_id, command);
        let session = &*self.session;
        let failed = session.failed_workers().into_iter();
        self.outputs.extend(
            failed
                .filter(|agent| !failed_before.contains(agent))
                .map(|agent| Output::Failed {
                    session_id: event.session_id.clone(),
                    agent,
                }),
        );
        let worker = |id: &String| session.subagent(id).is_some_and(|a| a.kind == Kind::Worker);
        let promoted = helpers.into_iter().filter(worker);
        self.outputs
            .extend(promoted.map(|agent| Output::Promoted { agent }));
        Before {
            ends_early,
            opens,
            phases,
            needs_you: session.needs_you(),
            state: session.state,
            blocks: session.blocks.clone(),
            decisions: session.decisions.len(),
        }
    }

    /// The session's own folder, worktree, claimed issue and transcript. A child's events still
    /// keep its session from going idle, but its folder and steps are its own.
    fn follow_folder(&mut self, own_id: &str, command: Option<&str>) {
        let (session, event) = (&mut *self.session, self.event);
        if self.own && self.past.is_none() && !event.cwd.is_empty() {
            session.cwd.clone_from(&event.cwd);
            let last = event.cwd.rsplit('/').next().unwrap_or_default();
            session.folder_name = if last.is_empty() { &event.cwd } else { last }.into();
            let root = self.roots.of(&event.cwd);
            session.set_project_once(|| root.clone());
            let last = root.rsplit('/').next().unwrap_or_default();
            session.identity.worktree = if last.is_empty() { &root } else { last }.into();
            if let Some(issue) = claimed(command.unwrap_or_default()) {
                session.identity.claim = Some(issue);
            }
            session.identity.named();
        }
        // A resume or `/clear` may move it to another transcript, read from its start.
        if self.own
            && own_id == session.resume_id
            && !event.transcript_path.is_empty()
            && session.transcript_file.path != event.transcript_path
        {
            session.transcript_file = transcript::TranscriptFile::default();
            session
                .transcript_file
                .path
                .clone_from(&event.transcript_path);
            session.transcript_file.format = event.capabilities.transcript_format;
            session.transcript = Transcript::default();
            session.session_file = SessionFile::default();
        }
    }

    /// The turn this event ends, then the one it starts, with the prompts queued for it.
    fn bound_turns(&mut self, ends_early: bool, opens: bool) {
        let (session, event, at) = (&mut *self.session, self.event, self.at);
        if ends_early {
            // A naming turn Daniel cancelled before any call: his next prompt names the session.
            let naming = session.naming_turn.is_some() && session.naming_turn == session.turn;
            let called = |id: &str| {
                (session.ledger.rows().iter()).any(|r| r.prompt_id.as_deref() == Some(id))
            };
            if naming && !session.turn.as_deref().is_some_and(called) {
                session.name_asked = false;
                session.name_after = None;
            }
            session.naming_turn = None;
            let change = self.changes.remove(&session.agent.id);
            self.outputs.extend(session.end_turn(change, at));
            if event.capabilities.turn_trees {
                session.keep_end_trees(&event.studio_turn_end);
            }
        }
        // The hook takes a late line for a turn of its own, which ends the running one: these are the running turn's trees,
        // and the hook has forgotten the worktrees it touched so far, so a later end may not name them again.
        if self.past.is_some() && self.in_turn && event.capabilities.turn_trees {
            session.keep_end_trees(&event.studio_turn_end);
        }
        // The hook saw no end of a turn that its session file ended, so it gives the turn's end trees now (#1783).
        if opens && !ends_early && event.capabilities.turn_ends_in_file {
            session.fill_end_trees(&event.studio_turn_end);
        }
        if self.starts {
            session.turn.clone_from(&event.prompt_id);
            session.reopen_turn();
            session.woken = false;
        }
        if opens {
            session.turns.push(Turn {
                prompt_id: event.prompt_id.clone().filter(|_| self.starts),
                started_at: at,
                ..Turn::default()
            });
        }
        if self.starts {
            // Taken once the turn this event opens is pushed (a start always opens one), so the
            // first names it and marks a wake-up's (danielrispler/plotkeeper#675).
            let queued = std::mem::take(&mut session.queued);
            for (index, mut prompt) in queued.into_iter().enumerate() {
                prompt.turn = session.current_turn();
                session.take_prompt(prompt, index == 0);
            }
        }
        if opens {
            session.turn_span = Some(Span {
                start: at,
                end: None,
            });
            session.touched.clear();
            session.trees.clear();
            // What the last turn changed, this one has not. A change after `at` is this turn's, landed before its prompt.
            if let Some(last) = session.agent.last_touch.as_mut().filter(|t| t.at <= at) {
                last.changed = false;
            }
        }
        if self.own {
            for (root, tree) in &event.studio_turn_start {
                session
                    .trees
                    .entry(root.clone())
                    .or_insert_with(|| tree.clone());
            }
            if event.capabilities.turn_trees {
                session.keep_start_trees(&event.studio_turn_start);
            }
        } else if event.capabilities.turn_trees {
            session.keep_worker_trees(event);
        }
    }

    /// Who changed what (danielrispler/Falinks#369, story 20): a subagent's edit in a worktree
    /// whose cards are another's.
    fn credit_subagent_edit(&mut self) {
        let (session, event) = (&mut *self.session, self.event);
        if let Some(agent) = &event.agent_id
            && event.tool_succeeds()
            && let Some(tool) = event.tool()
        {
            let (owner, root) = session
                .subagent(agent)
                .map_or_default(|a| (a.owner.clone(), a.root.clone()));
            if owner == *agent || root.is_empty() {
                return;
            }
            // Only a path inside the owner's worktree (danielrispler/Falinks#434, decision 15).
            let inside = (tool.paths.iter()).filter_map(|path| self.roots.inside(&root, path));
            for path in inside {
                let by = &mut session.record_mut(&owner).since.by;
                by.entry(agent.clone()).or_default().insert(path.into());
            }
        }
    }

    /// A worker's card at its commit, seen after its Bash step, or at its end, and any worktree's
    /// after 20 minutes: when its worktree changed since its last card (danielrispler/Falinks#369,
    /// decision 11). The session's own look at a prompt is its base, and at `Stop` its card's
    /// change, in `turn_end`.
    fn take_looks(&mut self, looks: &[Fingerprint], opens: bool) {
        let (session, at) = (&mut *self.session, self.at);
        for look in looks {
            let found = match look.purpose {
                Purpose::Base | Purpose::TurnEnd => continue,
                Purpose::Commit => {
                    (self.changes.remove(&look.key)).filter(|c| c.head != c.base.head)
                }
                Purpose::Card | Purpose::Fallback => self.changes.remove(&look.key),
            };
            let Some(found) = found else {
                // A quiet fallback restarts its worktree's 20-minute wait.
                if look.purpose == Purpose::Fallback {
                    session.record_mut(&look.key).since.at = at;
                }
                continue;
            };
            let worker = look.key != session.agent.id;
            // A session's card between turns is tagged with the subagents that ran then (danielrispler/Falinks#434,
            // decisions 16 and 17).
            if !worker && look.purpose == Purpose::Card {
                for agent in session.between_turns(at) {
                    session.agent.since.by.entry(agent).or_default();
                }
            }
            if !worker || session.has_cards(&look.key) {
                let request = session.card(&look.key, Some(found), at);
                if worker {
                    session.agent.since.cards.push(request.id.clone());
                }
                self.outputs.push(Output::Card(request));
            }
        }
        // A base for the turn: what Daniel changed himself before it is no one's.
        if opens
            && looks
                .iter()
                .any(|look| look.purpose == Purpose::Base && look.key == session.agent.id)
        {
            session.agent.since.at = at;
            session.agent.since.by.clear();
        }
    }

    /// A blocked command waits on Daniel until its agent moves on (#572): its next call, a new turn, or
    /// a subagent's end. Its turn's end does not move it on: the agent stopped for Daniel, who handles
    /// the command in his agent. A blocked command's retry, which only a log from before #572 holds,
    /// follows the run: its start, its end, and the wake-up of a background task.
    fn follow_retries(&mut self) {
        let event = self.event;
        let acts = event.has(|h| {
            matches!(
                h,
                Happened::ToolStart { .. } | Happened::TurnStart { .. } | Happened::SubagentEnd
            )
        });
        if acts && self.past.is_none() {
            let agent = &event.agent_id;
            self.session
                .blocks
                .retain(|w| !(w.cause == Cause::Denied && w.agent == *agent));
        }
        for happened in &event.happened {
            match happened {
                Happened::ToolStart { tool, id } if tool.kind == ToolKind::Command => {
                    self.retry_started(tool, id);
                }
                Happened::TurnEnd | Happened::SubagentEnd => {
                    self.approvals_unused(matches!(happened, Happened::SubagentEnd));
                }
                Happened::ToolEnd { id, failed, .. } => self.retry_ended(id, *failed),
                _ => {}
            }
        }
    }

    /// An allowed card's command runs again, by call `id`.
    fn retry_started(&mut self, tool: &Tool, id: &str) {
        let event = self.event;
        let card = self.session.blocked_commands.iter_mut().find(|c| {
            matches!(
                c.status,
                BlockedStatus::Allowed | BlockedStatus::AllowedNotRun
            ) && c.retried_by(tool, &event.cwd, event.agent_id.as_deref())
        });
        if let Some(card) = card {
            card.status = BlockedStatus::Running;
            card.run = Some(id.to_owned());
        }
    }

    /// A turn that ends with no retry leaves the approval unused: the session's own turn covers its
    /// own cards and those of subagents that have ended; a running subagent's card waits for that
    /// subagent's own end (`own_end`), since its worker may still retry by itself.
    fn approvals_unused(&mut self, own_end: bool) {
        let (session, event) = (&mut *self.session, self.event);
        let ended = |agent: &Option<String>| {
            agent
                .as_deref()
                .is_none_or(|id| session.subagent(id).is_none_or(|a| a.ended_at.is_some()))
        };
        let flips: Vec<bool> = session
            .blocked_commands
            .iter()
            .map(|card| {
                if own_end {
                    card.agent.is_some() && card.agent == event.agent_id
                } else {
                    ended(&card.agent)
                }
            })
            .collect();
        for (card, flip) in session.blocked_commands.iter_mut().zip(flips) {
            if flip && card.status == BlockedStatus::Allowed {
                card.status = BlockedStatus::AllowedNotRun;
            }
        }
    }

    /// The retry's end: finished with its exit code, or running on in the background.
    fn retry_ended(&mut self, id: &str, failed: bool) {
        let event = self.event;
        let card = self
            .session
            .blocked_commands
            .iter_mut()
            .find(|c| c.status == BlockedStatus::Running && c.run.as_deref() == Some(id));
        if let Some(card) = card {
            match event.background_task() {
                Some(task) => {
                    card.status = BlockedStatus::RunningInBackground;
                    card.task = Some(task.into());
                }
                None => {
                    card.status = BlockedStatus::Finished;
                    card.exit_code = if failed { event.exit_code() } else { Some(0) };
                }
            }
        }
    }

    /// The dispatcher: hands one thing the event says happened to its handler.
    fn happened(&mut self, happened: &Happened) {
        let event = self.event;
        match happened {
            Happened::CommandBlocked { tool, id, reason } => self.command_blocked(tool, id, reason),
            Happened::BlockedAnswered { tool, id, answer } => {
                self.blocked_answered(tool, id, answer);
            }
            Happened::TurnStart { prompt, origin } => self.turn_start(prompt, origin.as_ref()),
            // A result that joins a running turn names its task on a wake-up's (#779); one the hook
            // took late, or that lands after its turn's end, is of a turn already past.
            Happened::TasksReported(_)
                if self.session.in_turn()
                    && !event.has(|h| matches!(h, Happened::TurnStart { .. } | Happened::Late)) =>
            {
                let tasks = self.reported_tasks();
                self.session.wake_up_took(&tasks);
            }
            // A reply in an event of its own waits for its turn's end (#362). Only the main agent's: a
            // subagent's reply (Claude Code's `SubagentStop`) is never its parent turn's.
            Happened::Reply(reply)
                if event.agent_id.is_none()
                    && !event.has(|h| matches!(h, Happened::TurnEnd | Happened::SubagentEnd)) =>
            {
                self.reply(reply);
            }
            Happened::TurnEnd => self.turn_end(),
            Happened::SessionEnd => self.session_end(),
            Happened::SessionStart => self.session_start(),
            Happened::ToolStart { tool, .. } => self.tool_start(tool),
            // It has no `tool_use_id`, so it names its call by tool and input. With no agent, it is
            // the session's own agent's.
            // A retry's pass from the card allows it at once, so it does not wait on Daniel; its
            // `PreToolUse` may land after it, as the hooks are async.
            Happened::PermissionAsked { tool }
                if !tool.asks()
                    && !self
                        .session
                        .passes(tool, &event.cwd, event.agent_id.as_deref()) =>
            {
                let (name, input) = (tool.name.clone(), tool.input.clone());
                (self.session).block(
                    Cause::Call,
                    WaitingOn::Permission,
                    name,
                    input,
                    event.agent_id.clone(),
                    self.at,
                );
            }
            Happened::PermissionNotice => self.permission_notice(),
            Happened::CallNotice { id, on } => {
                let agent = event.agent_id.clone();
                // The hooks are async: a call's start that lands after its end waits on nobody (#1463).
                let row = self.session.ledger.row(agent.as_deref(), event.call_id());
                if event.tool_starts() && row.is_some_and(|r| r.finished().is_some()) {
                    return;
                }
                (self.session).notice_on(id.as_deref(), on.clone(), agent, self.at);
            }
            Happened::ElicitationAsked => {
                let agent = event.agent_id.clone();
                (self.session).block(
                    Cause::Elicitation,
                    WaitingOn::Other,
                    String::new(),
                    Value::Null,
                    agent,
                    self.at,
                );
            }
            Happened::Answered {
                tool,
                id: call_id,
                answer,
            } if answer.get("decision").is_some() => self.decided_on_card(tool, call_id, answer),
            Happened::Answered {
                tool, id: call_id, ..
            } => self.question_on_card(tool, call_id),
            Happened::WaitEnded { tool } => {
                let agent = event.agent_id.as_deref();
                let blocks = self.session.blocks.iter_mut();
                let waited = blocks.filter(|w| w.asks(tool.asked_by(agent)));
                waited.for_each(|w| w.stopped = true);
            }
            Happened::ToolEnd { tool, failed, .. } => self.tool_end(tool, *failed),
            Happened::QuestionAsked(on) => {
                let session = &mut *self.session;
                // shortcut: a question's second event that lands after its answer asks again; the trial's came 6 ms
                // apart and its answer 15 s later, so key it by its call if a log shows otherwise.
                let open = |b: &Block| b.cause == Cause::Question && b.on == *on;
                if !session.blocks.iter().any(open) {
                    let agent = event.agent_id.clone();
                    session.block(
                        Cause::Question,
                        on.clone(),
                        String::new(),
                        Value::Null,
                        agent,
                        self.at,
                    );
                }
            }
            Happened::QuestionReplied { call, replies } if event.agent_id.is_none() => {
                self.question_replied(call, replies);
            }
            // Claude Code sends none while it waits for the usage limit to reset.
            Happened::IdlePrompt => self.session.transcript.end_limit_wait(self.at),
            Happened::Failed(reason) => self.late_failure(reason),
            Happened::SubagentFound { child, call } => self.subagent_found(child, call),
            Happened::Interrupted if event.agent_id.is_none() => {
                self.session.blocks.retain(|b| b.cause != Cause::Question);
            }
            _ => {}
        }
    }

    /// A failure whose line landed once the next turn runs is its own turn's; `turn_end` keeps any other.
    fn late_failure(&mut self, reason: &str) {
        if let Some(turn) = self.past {
            self.session.turns[turn].error = Some(reason.to_owned());
        }
    }

    /// Call `call` started subagent `child`, whose own lines may have come first: its calls are of the turn of that call then.
    fn subagent_found(&mut self, child: &str, call: &str) {
        let session = &mut *self.session;
        let Some(index) = session.spawns.iter().position(|s| s.call == call) else {
            return;
        };
        let spawn = session.spawns.remove(index);
        let taken = session.subagent(child).and_then(|a| a.turn);
        session.started_by(child, spawn, self.at);
        if session.ended {
            session.end_subagent(child, self.at);
        }
        let turn = session.subagent(child).and_then(|a| a.turn);
        if taken.is_some() && taken != turn {
            session.ledger.move_to(child, turn);
            let list = self.check_lists.of(&session.cwd);
            for turn in [taken, turn].into_iter().flatten() {
                session.recheck(turn, list, self.roots, self.durations);
            }
        }
    }

    /// The hook blocked command call `id`: a card for it, or its own card's again after Allow.
    fn command_blocked(&mut self, tool: &Tool, id: &str, reason: &str) {
        let (session, event, at) = (&mut *self.session, self.event, self.at);
        let command = tool.command.clone().unwrap_or_default();
        // The blocked call never ran, so it is no run of a check.
        session.ledger.block(event.agent_id.as_deref(), id);
        let turn = session.ledger.row(event.agent_id.as_deref(), id);
        let turn = turn
            .and_then(|r| r.turn)
            .filter(|t| *t < session.turns.len());
        if let Some(turn) = turn {
            let list = self.check_lists.of(&session.cwd);
            session.recheck(turn, list, self.roots, self.durations);
        }
        // The same command blocked again after Allow is its card's, not a new one. A running
        // card takes only the block of its own retry: another call's is a card of its own.
        let again = session
            .blocked_commands
            .iter_mut()
            .find(|c| match c.status {
                BlockedStatus::Allowed | BlockedStatus::AllowedNotRun => {
                    c.retried_by(tool, &event.cwd, event.agent_id.as_deref())
                }
                BlockedStatus::Running => c.run.as_deref() == Some(id),
                _ => false,
            });
        // The blocked call never ran: it leaves the running calls and its step.
        session.running.retain(|c| c.id.as_deref() != Some(id));
        match &event.agent_id {
            Some(agent) => {
                let mut agents = session.agents.iter_mut();
                if let Some(a) = agents.find(|a| a.agent.id == *agent) {
                    a.agent.step_done(id, at);
                }
            }
            None => session.agent.step_done(id, at),
        }
        match again {
            Some(card) => {
                card.status = BlockedStatus::BlockedAgain;
                id.clone_into(&mut card.call);
                reason.clone_into(&mut card.reason);
                // A new block: the feed places the card in the turn running now.
                card.at = at;
                card.run = None;
            }
            None => session.blocked_commands.push(BlockedCommand {
                call: id.to_owned(),
                command,
                cwd: event.cwd.clone(),
                reason: reason.to_owned(),
                agent: event.agent_id.clone(),
                at,
                status: BlockedStatus::Blocked,
                run: None,
                exit_code: None,
                task: None,
            }),
        }
        // An earlier turn's was moved on from.
        if self.past.is_some() {
            return;
        }
        let agent = event.agent_id.clone();
        session.block(
            Cause::Denied,
            WaitingOn::Other,
            tool.name.clone(),
            tool.input.clone(),
            agent,
            at,
        );
        session.blocks.last_mut().expect("just pushed").denied = Some(id.to_owned());
    }

    /// Daniel's answer to Codex's question (#1435, #1463), in the terminal: its decision is
    /// recorded as a question's, so its turn's summary and the history read it as one.
    fn question_replied(&mut self, call: &str, replies: &[crate::Answered]) {
        // An answer its own call returned (#1463) closes that call's block alone, as its end does.
        // An earlier turn's answers none the running turn asked.
        if !self.event.tool_ends() {
            let session = &mut *self.session;
            let running = self.past.and(session.current_turn());
            let started = running.map(|turn| session.turns[turn].started_at);
            session.blocks.retain(|b| {
                b.cause != Cause::Question || started.is_some_and(|started| b.at >= started)
            });
        }
        if replies.is_empty() {
            return;
        }
        let questions: Vec<Value> = (replies.iter())
            .map(|r| serde_json::json!({ "question": r.question }))
            .collect();
        let answer: serde_json::Map<String, Value> = (replies.iter())
            .map(|r| (r.question.clone(), r.reply.clone().into()))
            .collect();
        self.session.decisions.push(Decision {
            call: call.to_owned(),
            agent: None,
            tool: claude::QUESTION_TOOL.into(),
            input: serde_json::json!({ "questions": questions }),
            answer: answer.into(),
            at: self.at,
            source: Source::Terminal,
            mode: None,
            message: None,
        });
    }

    /// Daniel's Allow or Decline, in a log from before the card went (#572): the decision enters the
    /// history on the card.
    fn blocked_answered(&mut self, tool: &Tool, id: &str, answer: &Value) {
        let session = &mut *self.session;
        let allowed = answer["decision"] == "allow";
        if let Some(card) = session.blocked_commands.iter_mut().find(|c| c.call == *id) {
            card.status = if allowed {
                BlockedStatus::Allowed
            } else {
                BlockedStatus::Declined
            };
            session.decisions.push(Decision {
                call: id.to_owned(),
                agent: card.agent.clone(),
                tool: tool.name.clone(),
                input: tool.input.clone(),
                answer: answer["decision"].clone(),
                at: self.at,
                source: Source::Card,
                mode: None,
                message: None,
            });
        }
        session.blocks.retain(|w| w.denied.as_deref() != Some(id));
    }

    /// A prompt opens a wait, also after an interrupt, which fires no `Stop`.
    fn turn_start(&mut self, prompt: &str, origin: Option<&Origin>) {
        let reported = self.reported_tasks();
        // An adapter's wake-up that says which tasks it took names them all, the first as its sender
        // (#779).
        // A wake-up the hook took late is of a turn already past, and names none.
        let late = self.event.has(|h| matches!(h, Happened::Late));
        let told = origin == Some(&Origin::WakeUp)
            && self.event.has(|h| matches!(h, Happened::TasksReported(_)))
            && !late;
        let session = &mut *self.session;
        let sender = match origin {
            Some(Origin::Daniel) => Sender::Daniel,
            Some(Origin::WakeUp) if told => {
                Sender::WakeUp(reported.first().cloned().unwrap_or_default())
            }
            Some(Origin::WakeUp) => Sender::WakeUp(session.woken_by()),
            None => session.sender(prompt),
        };
        let wake_up = !sender.is_daniels();
        self.background_retries_reported(prompt);
        // A late prompt is an earlier turn's, or one queued for the latest turn, which goes on as that turn's.
        let past = self.past.map(|past| self.session.late_prompt_turn(past));
        let latest = self.session.current_turn();
        let latest = latest.filter(|t| self.session.turns[*t].prompt.is_empty());
        if let Some(turn) = past.filter(|turn| Some(*turn) != latest) {
            self.checks_reported();
            let (at, text) = (self.at, prompt.to_owned());
            let prompt = Prompt {
                at,
                sender,
                turn: Some(turn),
                text,
            };
            self.session.take_late_prompt(turn, prompt);
            return;
        }
        let session = &mut *self.session;
        if past.is_none() {
            session.reply.clear();
        }
        match &sender {
            // The row says which worker returned until the session's next step; a late wake-up
            // leaves the running turn's.
            Sender::WakeUp(task_id) if !late => {
                let returned = format!("worker {} returned", session.agent_name(task_id));
                session.returned = Some(returned);
            }
            Sender::Unrecognised(task_id) => self.outputs.push(Output::Unrecognised {
                session_id: self.event.session_id.clone(),
                task_id: task_id.clone(),
            }),
            Sender::WakeUp(_) | Sender::Daniel => {}
        }
        if sender.is_daniels() {
            self.ask_name(prompt);
        }
        if !self.replay {
            self.outputs.push(Output::Prompted {
                session_id: self.session.agent.id.clone(),
            });
        }
        self.checks_reported();
        let (session, at) = (&mut *self.session, self.at);
        if let Some(issue) = session.work.prompt(prompt, at) {
            session.identity.command = Some(issue);
            session.identity.named();
        }
        let prompt = Prompt {
            at,
            sender,
            turn: session.current_turn(),
            text: prompt.to_owned(),
        };
        // Daniel's prompt, queued too, answers a round's questions, as its form does (spec #967,
        // Q18), and moves past Codex's question (#1435); a wake-up is not his, so the round stays open through its
        // turn (spec #998).
        // One that lands late answers only what was asked before its turn started.
        if !wake_up {
            let started = past.map(|turn| session.turns[turn].started_at);
            (session.blocks).retain(|b| {
                !matches!(b.cause, Cause::Round | Cause::Question)
                    || started.is_some_and(|started| b.at >= started)
            });
        }
        // A prompt with its running turn's id is the next turn's (danielrispler/Falinks#434, decision 4). One whose turn
        // already started is taken as at that start, so it answers nothing that asked since.
        if past.is_some() {
            session.take_prompt(prompt, true);
        } else if self.event.prompt_id.is_some() && !self.starts && self.in_turn {
            session.queued.push(prompt);
        } else {
            session.take_prompt(prompt, self.starts || !self.in_turn);
            // Daniel's prompt answers what asked him; a wake-up is not his, so it answers nothing.
            if !wake_up {
                session.returned = None;
                session.unblock();
            }
            session.reopen_turn();
            // Named after every task it took; Claude Code's wake-ups keep the name their markup gives.
            if told {
                session.wake_up_took(&reported);
            }
        }
    }

    /// The ids of the tasks the event reports on.
    fn reported_tasks(&self) -> Vec<String> {
        self.event
            .reported()
            .iter()
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// A background retry ends at the notification that names its task, one of perhaps several in
    /// the wake-up.
    fn background_retries_reported(&mut self, prompt: &str) {
        for (task, _) in self.event.reported() {
            for card in &mut self.session.blocked_commands {
                if card.status == BlockedStatus::RunningInBackground
                    && card.task.as_ref() == Some(task)
                {
                    card.status = BlockedStatus::Finished;
                    card.exit_code = claude::exit_code_of(prompt, task);
                }
            }
        }
    }

    /// Daniel's first prompt asks for a name; a bare slash command waits for its turn's end.
    fn ask_name(&mut self, prompt: &str) {
        let session = &mut *self.session;
        if session.name_asked {
            return;
        }
        session.name_asked = true;
        session.naming_turn.clone_from(&self.event.prompt_id);
        if is_bare_command(prompt) {
            session.name_after = Some(prompt.to_owned());
        } else if !self.replay {
            self.outputs.push(Output::Name(NameRequest {
                session_id: session.agent.id.clone(),
                prompt: prompt.to_owned(),
                response: None,
                cwd: session.cwd.clone(),
            }));
        }
    }

    /// A background check ends at the notification that names its task: its turn's checks are
    /// read again with what the notification reports.
    fn checks_reported(&mut self) {
        let (session, at) = (&mut *self.session, self.at);
        for (task, status) in self.event.reported() {
            let (task, status) = (task.as_str(), status.as_str());
            let row = session.ledger.report(task, status, at).cloned();
            let list = self.check_lists.of(&session.cwd);
            if let Some(row) = row {
                let ran = row.began().filter(|_| row.agent.is_none());
                if let (Some(began), "completed") = (ran, status) {
                    let command = row.command.as_deref().unwrap_or_default();
                    let took = at.saturating_sub(began);
                    self.durations.record(list, command, took);
                }
                if let Some(turn) = row.turn.filter(|t| *t < session.turns.len()) {
                    session.recheck(turn, list, self.roots, self.durations);
                }
            }
        }
    }

    /// The main agent's reply in an event of its own. Cursor's can land just after its turn's
    /// `stop` (#369): it is that turn's, unless the turn has one or another has started. The `stop`
    /// asked for no wanted summary, having no reply, so a long reply asks now, with the card it
    /// raised. An earlier turn's is that turn's, unless it has one.
    fn reply(&mut self, reply: &str) {
        let session = &mut *self.session;
        if let Some(turn) = self.past {
            if session.turns[turn].reply.is_empty() {
                session.turns[turn].replied(reply);
            }
            return;
        }
        let ended = session
            .turns
            .last()
            .filter(|t| !session.in_turn() && t.reply.is_empty() && t.id.is_some());
        match (ended.and_then(|t| t.id.clone()), &mut session.stopped) {
            (Some(id), Some(stopped)) if stopped.card == id => {
                let card = stopped.requested.then(|| id.clone());
                let reply = reply.trim();
                if let Some(turn) = session.turns.last_mut() {
                    turn.replied(reply);
                    stopped.message.clone_from(&turn.message);
                }
                if !self.replay && wants_summary(reply, session.needs_you()) {
                    self.outputs.push(Output::Summary(
                        session.summary_request(id, reply, card, true),
                    ));
                }
            }
            _ => reply.clone_into(&mut session.reply),
        }
    }

    /// Whether the event ends the latest turn a second time (#1783): its agent's session file tells an end the hooks told, or
    /// the hook's own line lands after the end the file told, which has no reply.
    fn ends_again(&self) -> bool {
        let (session, event) = (&*self.session, self.event);
        let ended = session.turns.last().filter(|_| !self.in_turn);
        event.has(|h| matches!(h, Happened::EndedInFile)) && !self.in_turn
            || event.capabilities.turn_ends_in_file
                && ended.is_some_and(|t| {
                    t.prompt_id.is_some()
                        && t.prompt_id == event.prompt_id
                        && t.id.is_some()
                        && t.reply.is_empty()
                })
    }

    /// A turn's second end adds what the first did not know, and ends nothing: the file's its error, the hook's its reply and
    /// its end trees.
    fn second_end(&mut self) {
        let (session, event) = (&mut *self.session, self.event);
        if event.has(|h| matches!(h, Happened::EndedInFile)) {
            let turn = (session.turns.last_mut()).filter(|t| t.prompt_id == event.prompt_id);
            if let Some(turn) = turn {
                turn.error = event.failed().map(Into::into);
            }
            return;
        }
        if event.capabilities.turn_trees {
            session.keep_end_trees(&event.studio_turn_end);
        }
        self.reply(event.reply());
    }

    /// The turn's end: its card, its summary, its name, and the version of the agent.
    fn turn_end(&mut self) {
        if self.ends_again() {
            self.second_end();
            return;
        }
        let (session, event, at) = (&mut *self.session, self.event, self.at);
        // A reply that asks in text blocks nothing, so the turn ends on your turn unless a
        // subagent's block outlasts it (danielrispler/Falinks#540).
        let in_turn = session.in_turn();
        let waiting = std::mem::take(&mut session.reply);
        let full = match event.reply() {
            "" => waiting.as_str(),
            own => own,
        };
        let output = session.end_turn(self.changes.remove(&session.agent.id), at);
        if in_turn && event.capabilities.turn_trees {
            session.keep_end_trees(&event.studio_turn_end);
        }
        self.ask_version();
        let session = &mut *self.session;
        let reply = full.trim();
        let wanted = wants_summary(reply, session.needs_you());
        // The turn's card goes first: its summary then finds the card stored.
        let card = match &output {
            Some(Output::Card(card)) => Some(card.id.clone()),
            _ => None,
        };
        self.outputs.extend(output);
        let mut ended = Vec::new();
        // A live turn of a Claude Code session in planning or triage asks for its round, unless it ended on a card of its
        // own: a question or a plan (spec #967, "Extraction"; other agents follow, "Scope"). A wake-up's turn asks all the
        // same, with no reply to read, so the open round its questions join is carried to it (spec #998).
        let claude = session.capabilities.agent == claude::CAPABILITIES.agent;
        if !self.replay && in_turn && claude && session.work.planning.is_some() {
            let own = session.turns.len().checked_sub(1).into_iter();
            let last = own
                .flat_map(|turn| session.ledger.turn(turn))
                .filter(|r| r.agent.is_none())
                .last();
            let card = last.is_some_and(|r| {
                [claude::QUESTION_TOOL, claude::PLAN_TOOL].contains(&r.tool.as_str())
            });
            let asks = !reply.is_empty() && !card;
            if asks || session.turns.last().is_some_and(|t| t.wake_up) {
                ended.push(Output::Round(RoundRequest {
                    session_id: session.agent.id.clone(),
                    id: card_id(&event.session_id, at),
                    reply: if asks { reply.into() } else { String::new() },
                }));
            }
        }
        // A turn that changed code has its summary requested: written when it is wanted, and for its headline when it
        // changed files. A turn whose ruled-out notes may be due asks too, with no card and not wanted (spec #1134): one a
        // subagent's hand-back woke, one that answered a decision, or one of Daniel's in planning after a turn that replied,
        // whose round it may answer.
        let read = session.capabilities.transcript_format != TranscriptFormat::Unread;
        let replied = (session.turns.iter().rev().nth(1)).is_some_and(|t| !t.reply.is_empty());
        let distils = read
            && session.turns.last().is_some_and(|t| {
                (t.wake_up && session.transcript.handback.is_some())
                    || (!t.wake_up && replied && session.work.planning.is_some())
                    || session.decisions.iter().any(|d| d.at >= t.started_at)
            });
        if !self.replay && (wanted || card.is_some() || distils) {
            ended.push(Output::Summary(session.summary_request(
                card_id(&event.session_id, at),
                reply,
                card.clone(),
                wanted,
            )));
        }
        // A hand-back is the turn's it was read in: a later wake-up whose own line is not read yet must not send it again.
        session.transcript.handback = None;
        // A round waits for the turn's files, which may leave planning, and the summary waits behind it.
        let turn = session
            .turns
            .last_mut()
            .filter(|t| in_turn && !t.trees.is_empty());
        match turn {
            Some(turn)
                if session.capabilities.turn_trees
                    && ended.iter().any(|o| matches!(o, Output::Round(_))) =>
            {
                turn.held = ended;
            }
            _ => self.outputs.extend(ended),
        }
        if let Some(prompt) = session.name_after.take()
            && !self.replay
        {
            self.outputs.push(Output::Name(NameRequest {
                session_id: session.agent.id.clone(),
                prompt,
                response: Some(reply.into()),
                cwd: session.cwd.clone(),
            }));
        }
        let mut lines = full.lines().map(str::trim);
        let stopped = Stopped {
            card: card_id(&event.session_id, at),
            requested: card.is_some(),
            message: lines.find(|line| !line.is_empty()).map(Into::into),
        };
        if let Some(turn) = session.turns.last_mut().filter(|_| in_turn) {
            turn.id = Some(stopped.card.clone());
            turn.message.clone_from(&stopped.message);
            turn.reply = full.trim().into();
            turn.error = event.failed().map(Into::into);
        }
        session.stopped = Some(stopped);
    }

    /// The agent's version, asked once: from the transcript where that has it, else from the agent's own `--version` where
    /// only that says it. An agent with neither has none to ask for.
    fn ask_version(&mut self) {
        let (session, event) = (&mut *self.session, self.event);
        let from_transcript =
            event.capabilities.transcript_version && !event.transcript_path.is_empty();
        let from_program = event.capabilities.program_version && !self.replay;
        if session.versioned || !(from_transcript || from_program) {
            return;
        }
        session.versioned = true;
        self.outputs.push(Output::Version {
            agent: event.capabilities.agent,
            transcript: from_transcript.then(|| event.transcript_path.clone()),
        });
    }

    /// The session ended, and its subagents with it.
    fn session_end(&mut self) {
        let (session, at) = (&mut *self.session, self.at);
        session.unblock();
        session.blocks.clear();
        session.running.clear();
        // A session that ended stale may be mid-turn: its turn stays as it was, so the event that
        // revives it finds it running or at your turn (#854).
        let stale = self.event.has(|h| matches!(h, Happened::EndedStale));
        if !stale {
            if session.in_turn() {
                session.close_spans(at);
                if let Some(turn) = session.turns.last_mut().filter(|t| t.ended_at.is_none()) {
                    turn.ended_at = Some(at);
                }
            }
            session.turn_ended = true;
        }
        session.ended = true;
        session.transcript.end_limit_wait(self.at);
        session.ended_stale = stale;
        session.clearing = self.event.has(|h| matches!(h, Happened::EndedByClear));
    }

    /// A resumed session keeps its id; a compaction keeps the turn it happens in.
    fn session_start(&mut self) {
        // The conversation a `/clear` left is over, whether or not its end came (#1784).
        if self.event.started_from() == Some(Start::Clear) && !self.session.ended {
            self.session_end();
        }
        let session = &mut *self.session;
        if self.event.started_from() == Some(Start::Clear) {
            session.spawns.clear();
        }
        session.ended = false;
        session.ended_stale = false;
        session.clearing = false;
        session.transcript.end_limit_wait(self.at);
        session.turn_ended |= self.event.started_from() != Some(Start::Compact);
    }

    /// A tool call starts: its ledger row, its step, a question it asks, and a block that waited
    /// for it.
    fn tool_start(&mut self, tool: &Tool) {
        let (session, event, at) = (&mut *self.session, self.event, self.at);
        let turn = session.call_turn(event);
        let turn = session.ledger.start(event, tool, turn, self.called.clone());
        if let Some(turn) = turn.filter(|_| tool.kind == ToolKind::Command) {
            let list = self.check_lists.of(&session.cwd);
            if tool
                .command
                .as_deref()
                .is_some_and(|c| matched(list, c).is_some())
            {
                session.recheck(turn, list, self.roots, self.durations);
            }
        }
        if self.own && self.past.is_none() {
            session.returned = None;
            let step = Step::new(tool, &event.cwd);
            session.agent.step(step, event.call_id(), at);
            session
                .work
                .call(tool, at, self.check_lists.of(&session.cwd));
        }
        let call = Call {
            id: self.id.clone(),
            tool: tool.name.clone(),
            kind: tool.kind.clone(),
            input: tool.input.clone(),
            agent: event.agent_id.clone(),
        };
        if tool.kind == ToolKind::Question {
            session.questions.push(Question {
                tool_use_id: event.call_id().into(),
                agent: call.agent.clone(),
                questions: call.input["questions"].clone(),
                answer: Answer::Open,
                turn: self.past.or(session.current_turn()),
            });
        }
        // An earlier turn's call neither asks nor is what a permission notice is about.
        if self.past.is_some() {
            return;
        }
        let asks = tool.asks().then(|| match tool.kind {
            ToolKind::Question => WaitingOn::questions(&tool.input["questions"], "question"),
            _ => WaitingOn::Other,
        });
        // The hooks are async, so a block on this call may have landed first.
        // shortcut: a block whose call ended before the block landed stays until the turn
        // ends; remember ended calls if auto-denied calls (danielrispler/Falinks#322) show it.
        if let Some(id) = &call.id {
            let unbound = session.blocks.iter_mut();
            let unbound = unbound
                .filter(|w| w.calls.is_empty() && w.takes(&call, session.capabilities.agent));
            for block in unbound {
                block.calls.push((id.clone(), call.agent.clone()));
                // A permission prompt can be the notice of this question or plan (#1434).
                if block.cause == Cause::Notice
                    && let Some(on) = &asks
                {
                    block.on.clone_from(on);
                }
            }
        }
        session.running.push(call);
        if let Some(on) = asks {
            session.block(
                Cause::Call,
                on,
                tool.name.clone(),
                tool.input.clone(),
                event.agent_id.clone(),
                at,
            );
        }
    }

    /// A permission notice echoes a block, of the agent it names if any, that has not had its
    /// notice yet. A sandboxed command's network request, and a subagent's prompt, fire only the
    /// notice.
    fn permission_notice(&mut self) {
        let session = &mut *self.session;
        let agent = &self.event.agent_id;
        let mut blocks = session.blocks.iter_mut();
        let echoed = |w: &&mut Block| {
            !w.noticed && w.cause != Cause::Notice && (agent.is_none() || w.agent == *agent)
        };
        match blocks.find(echoed) {
            Some(block) => block.noticed = true,
            None => session.block(
                Cause::Notice,
                WaitingOn::Permission,
                String::new(),
                Value::Null,
                agent.clone(),
                self.at,
            ),
        }
    }

    /// Daniel decided a plan or a permission from the plotkeeper card (danielrispler/Falinks#478): it
    /// waits on him no more, though its result comes only when the call ends, or for a denial maybe
    /// never. A question's result carries its answer, so its block waits for it.
    fn decided_on_card(&mut self, tool: &Tool, call_id: &str, answer: &Value) {
        let session = &mut *self.session;
        let agent = self.event.agent_id.as_deref();
        let decided = |w: &Block| w.asks(tool.asked_by(agent));
        if let Some(block) = session.blocks.iter().find(|w| decided(w)) {
            let call = block.calls.first().map(|(call, _)| call.clone());
            session.decisions.push(Decision {
                call: call.unwrap_or(call_id.to_owned()),
                agent: block.agent.clone(),
                tool: tool.name.clone(),
                input: block.input.clone(),
                answer: answer["decision"].clone(),
                at: self.at,
                source: Source::Card,
                // A plan's three answers (#892): approved with its mode, or sent back with Daniel's message.
                mode: PlanMode::deserialize(&answer["mode"]).ok(),
                message: answer["message"].as_str().map(str::to_owned),
            });
        }
        session.blocks.retain(|w| !decided(w));
    }

    /// A question answered on the card: its result, which carries the answer, is the card's. An answer asked at the
    /// permission request names no call (#892), so its call is its open block's, matched by its questions and agent.
    fn question_on_card(&mut self, tool: &Tool, call_id: &str) {
        let session = &mut *self.session;
        let agent = self.event.agent_id.as_deref();
        let mut blocks = session.blocks.iter();
        let block = blocks.find(|w| w.asks(tool.asked_by(agent)));
        let call = block
            .and_then(|w| w.calls.first())
            .map(|(call, _)| call.as_str());
        if let Some(call) = call.or(Some(call_id).filter(|id| !id.is_empty())) {
            session.carded.insert(call.to_owned());
        }
    }

    /// A tool call ends: its ledger row, a decision made in the terminal, its question's answer,
    /// its step and its check's duration.
    fn tool_end(&mut self, tool: &Tool, failed: bool) {
        let (session, event) = (&mut *self.session, self.event);
        let turn = session.call_turn(event);
        // The turn its call began in, which a new prompt since may have left.
        let turn = session
            .ledger
            .end(event, tool, turn, failed, self.called.clone());
        if let Some(turn) = turn.filter(|_| tool.kind == ToolKind::Command) {
            let list = self.check_lists.of(&session.cwd);
            if tool
                .command
                .as_deref()
                .is_some_and(|c| matched(list, c).is_some())
            {
                session.recheck(turn, list, self.roots, self.durations);
            }
        }
        session.running.retain(|c| c.id != self.id);
        if !failed || self.event.ran() && self.event.not_found().is_some() {
            self.touch(tool, turn, failed);
        }
        self.decided_in_terminal(tool);
        self.question_answered(tool, failed);
        // A denied or interrupted call, or a failed Edit or Write, changed nothing: only a
        // command that ran and failed has its exit code in its error.
        let ran = event.ran();
        let session = &mut *self.session;
        if self.own {
            session.agent.step_done(event.call_id(), self.at);
        }
        // A check's time counts toward its typical duration when it ran and is known not to have failed.
        let list = self.check_lists.of(&session.cwd);
        let row = session
            .ledger
            .row(event.agent_id.as_deref(), event.call_id());
        let took = row.and_then(|r| r.began().zip(r.finished()));
        let counted = self.own
            && ran
            && !failed
            && !event.code_unknown()
            && row.is_some_and(|r| !r.background);
        if let (Some((began, ended)), true) = (took, counted) {
            let command = tool.command.as_deref().unwrap_or_default();
            self.durations
                .record(list, command, ended.saturating_sub(began));
        }
    }

    /// A call of turn `turn` that succeeded puts its agent on the file it changed or read (spec #1556, "What the server
    /// says"); a command reads the last file it names to a program that prints one, and one that `failed` still did when that
    /// read surely ran (#1670). A file outside the session's
    /// repository moves nobody on the page, so it touches nothing. Of a patch's files its agent is on the first inside.
    fn touch(&mut self, tool: &Tool, turn: Option<usize>, failed: bool) {
        let (session, event) = (&mut *self.session, self.event);
        let inside = |path: &str| session.places(path, &event.cwd, self.roots);
        let shell_read = || {
            shell_reads::last_read(
                tool.command.as_deref()?,
                &event.cwd,
                event.not_found().unwrap_or_default(),
                failed,
                inside,
            )
        };
        let edited = (tool.paths.iter().map(|path| file_in(&event.cwd, path))).find(|p| inside(p));
        let changes = !tool.paths.is_empty();
        let read = || Some(file_in(&event.cwd, &tool.read.clone().or_else(shell_read)?));
        let path = if changes { edited } else { read() };
        if let Some(path) = path.filter(|path| inside(path)) {
            let file = (path, changes);
            session.touch(event.agent_id.as_deref(), turn, file, self.at);
        }
    }

    /// A plan or a permission that still waited on Daniel was decided in the terminal: allowed if
    /// its call went on, a command that exited non-zero included, denied if Daniel rejected it. Its block resolves either way.
    fn decided_in_terminal(&mut self, tool: &Tool) {
        let (session, event, id) = (&mut *self.session, self.event, &self.id);
        // shortcut: a call that failed for another reason, such as an Edit whose text was
        // not found, records no decision; read its error if that loses real ones.
        let held = session.blocks.iter().find(|w| {
            w.tool == tool.name && w.calls.iter().any(|(call, _)| Some(call) == id.as_ref())
        });
        let answer = match event.ran() {
            true => Some("allow"),
            false if event.rejected() => Some("deny"),
            false => None,
        };
        if let (Some(block), Some(answer), Some(call)) = (held, answer, id)
            && tool.kind != ToolKind::Question
        {
            session.decisions.push(Decision {
                call: call.clone(),
                agent: block.agent.clone(),
                tool: tool.name.clone(),
                input: block.input.clone(),
                answer: answer.into(),
                at: self.at,
                source: Source::Terminal,
                mode: None,
                message: None,
            });
        }
        session.resolve(|(call, _)| Some(call) == id.as_ref());
    }

    /// The answer to the call's question. The hooks are async, so an answer that lands after its
    /// turn's `Stop` still counts.
    fn question_answered(&mut self, tool: &Tool, failed: bool) {
        let (session, event) = (&mut *self.session, self.event);
        let input = &tool.input;
        let mut asked = session.questions.iter_mut();
        if !failed && let Some(question) = asked.find(|q| q.tool_use_id == event.call_id()) {
            // Only an object of strings is kept, so the pane can read it (danielrispler/Falinks#434, decision 42).
            let null = Value::Null;
            let answers = event.answers().unwrap_or(&null);
            let strings = answers
                .as_object()
                .is_some_and(|a| a.values().all(Value::is_string));
            question.answer = if strings {
                Answer::Answered(answers.clone())
            } else {
                Answer::NotAnswered
            };
            if strings {
                let card = session.carded.remove(event.call_id());
                session.decisions.push(Decision {
                    call: event.call_id().into(),
                    agent: question.agent.clone(),
                    tool: tool.name.clone(),
                    input: input.clone(),
                    answer: answers.clone(),
                    at: self.at,
                    source: if card { Source::Card } else { Source::Terminal },
                    mode: None,
                    message: None,
                });
            }
        }
    }

    /// The session's state after the event, and the notices it raises. Returns the outputs and
    /// whether a phase of its work started, which moves its estimate.
    fn settle(self, touches: Vec<String>, before: &Before) -> (Vec<Output>, bool) {
        let (session, event, mut outputs, at) = (self.session, self.event, self.outputs, self.at);
        // The worktrees its turn touched, each with its base from `looks` (danielrispler/Falinks#434, decision 9).
        if session.in_turn() {
            session.touched.extend(touches);
        }
        session.note_closed(&before.blocks, before.decisions, at);
        // An open question whose block cleared with no answer was not answered: its call failed, or
        // its turn or its agent ended first.
        let blocks = &session.blocks;
        // A blocked command whose block cleared was moved on from: Daniel handled it in his agent (#572).
        for card in &mut session.blocked_commands {
            let standing = blocks.iter().any(|w| w.denied.as_ref() == Some(&card.call));
            if card.status.waits() && !standing {
                card.status = BlockedStatus::MovedOn;
            }
        }
        for question in &mut session.questions {
            let mut calls = blocks.iter().flat_map(|w| &w.calls);
            let open = calls.any(|(id, _)| *id == question.tool_use_id);
            if question.answer == Answer::Open && !open {
                question.answer = Answer::NotAnswered;
            }
        }
        session.settle_state();
        let phase_started = session.work.phases.len() != before.phases;
        // A blocked command's own notice stands for its needs-you, so one block shows one notification.
        let only_denied =
            !session.blocks.is_empty() && session.blocks.iter().all(|b| b.cause == Cause::Denied);
        if !self.replay && event.has(|h| matches!(h, Happened::CommandBlocked { .. })) {
            outputs.push(Output::CommandBlocked {
                session_id: event.session_id.clone(),
                agent: event.agent_id.clone(),
            });
        }
        if !before.needs_you && session.state == State::NeedsYou && !only_denied {
            outputs.push(Output::NeedsYou {
                session_id: event.session_id.clone(),
                agent: session.asker.as_ref().and_then(|w| w.agent.clone()),
            });
        }
        // A fresh session also starts at your turn, from its default `Running`, but has nothing to tell.
        let reached = matches!(before.state, State::Running | State::NeedsYou);
        if reached && session.state == State::YourTurn && !event.session_starts() {
            outputs.push(Output::YourTurn {
                session_id: event.session_id.clone(),
            });
        }
        (outputs, phase_started)
    }
}

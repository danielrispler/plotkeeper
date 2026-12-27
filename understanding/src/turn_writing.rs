//! Turn writing (danielrispler/plotkeeper#250): what a turn's end writes, in one place. The shell hands this module the requests the
//! core emits and an [`Effects`] for what only it can do; the writer calls, the store and the order of a
//! session's pieces are behind it. A turn's end writes its summary, the session's Goal and Design so far, and no
//! card: cards are retired (danielrispler/plotkeeper#348).
//!
//! Each session has a queue of its own: its jobs run one at a time, first in first out, so two writes never
//! update one brief at once; sessions write in parallel. [`TurnWriting::stepped`] has no threads, for tests that run the
//! jobs in order themselves.

use crate::{
    CardStore, CardWriter, MapParts, Mark, PartGroup, PartLinesRequest, Round, RoundStatus,
    RuledOutNote, RuledOutRequest, StoredSummary, SummarySetup, TurnPaths, millis,
    part_lines::changed_in,
    rounds::{joining, read_prompts, replace_open},
    ruled_out::distil,
    turn_facts, write_design, write_goal, write_name, write_part_lines, write_round, write_summary,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
use studio_core::{
    CardRequest, NameRequest, RoundRequest, Session, Studio, SummaryRequest, TranscriptFormat,
    prompt_text,
};

/// What only the shell can do, called from the module's jobs with no lock of the core or the store held.
pub trait Effects: Send + Sync {
    /// Has the session list sent: a row's line changed with no line read.
    fn list(&self);
    /// Appends the line that names session `session_id` `name` to the event log.
    fn name(&self, session_id: &str, name: &str);
    /// Logs a problem, as one line, as the understanding layer does everywhere.
    fn log(&self, line: String);
    /// Appends the line that says turn `turn` of session `session_id` has a round of `questions` questions to the
    /// event log (`studio_core::ROUND`). A shell that keeps no log does nothing.
    fn round(&self, _session_id: &str, _turn: &str, _questions: usize) {}
    /// The parts `changed`, each turn's changed paths by worktree, belong to by the map's placement, each with its paths and turns
    /// (spec #1019, "Behaviour lines"): only the shell can place a path. None for a shell with no map.
    fn part_groups(&self, _changed: &[TurnPaths]) -> Vec<PartGroup> {
        Vec::new()
    }
    /// The project and parts of the map that a session in folder `cwd` works on (spec #1134): only the shell can read a map. None
    /// for a shell with no map, or a folder whose project has none.
    fn map_parts(&self, _cwd: &str) -> Option<MapParts> {
        None
    }
}

/// A writer call, run on its session's queue.
type Job = Box<dyn FnOnce() + Send>;

/// The writer, as the shell holds it.
pub type Writer = Arc<dyn CardWriter + Send + Sync>;

/// The core, which the shell and this module lock for one statement at a time.
pub type Core = Arc<Mutex<Studio>>;

enum Queues {
    /// The jobs waiting for each session, which has one thread while it has any: the thread ends when
    /// its session's jobs are done, under the lock that adds a job, so no job is lost to an ending thread.
    Threads(Arc<Mutex<HashMap<String, VecDeque<Job>>>>),
    /// Jobs wait for [`TurnWriting::run_queued`].
    Stepped(Mutex<VecDeque<Job>>),
}

/// An opened turn's summary, and the request it was written from with its mark, when it was written now.
type Opened = (Option<StoredSummary>, Option<(SummaryRequest, Mark)>);

/// Turn writing: see the module's description.
pub struct TurnWriting {
    state: Arc<State>,
    queues: Queues,
}

/// A turn's summary that waits for Daniel to open the turn.
struct Waiting {
    request: SummaryRequest,
    /// He opened it, so it is being written.
    opened: bool,
    /// When its turn's end asked for it: a session forgotten since gets none.
    since: Mark,
}

struct State {
    core: Core,
    store: Arc<Mutex<CardStore>>,
    writer: Writer,
    effects: Arc<dyn Effects>,
    /// The summary writer's setup, from the settings the window sends.
    setup: Mutex<SummarySetup>,
    /// The turns whose summary waits for Daniel to open it while summaries are written on open, by
    /// turn id.
    // shortcut: the waiting turns live in memory, so a restart loses them; keep them in the store if
    // that bites.
    waiting: Mutex<HashMap<String, Waiting>>,
    /// The first turn whose behaviour lines are still to be written of a stored session that Daniel left before its job read it, by
    /// its row: he may have seen the turn since, and its next opening asks from it. In memory as `waiting` is.
    owed: Mutex<HashMap<String, usize>>,
    /// Whether summaries are on, which rounds follow (`TurnWriting::summaries_on`).
    on: AtomicBool,
}

impl TurnWriting {
    /// Turn writing over `core`, `store` and `writer`, with a thread for each session's queue.
    pub fn new(
        core: Core,
        store: Arc<Mutex<CardStore>>,
        writer: Writer,
        effects: Arc<dyn Effects>,
    ) -> TurnWriting {
        let queues = Queues::Threads(Arc::default());
        Self::build(core, store, writer, effects, queues)
    }

    /// Turn writing with no threads: a job waits until [`TurnWriting::run_queued`] runs it, through
    /// the code a queue's thread runs.
    pub fn stepped(
        core: Core,
        store: Arc<Mutex<CardStore>>,
        writer: Writer,
        effects: Arc<dyn Effects>,
    ) -> TurnWriting {
        let queues = Queues::Stepped(Mutex::default());
        Self::build(core, store, writer, effects, queues)
    }

    fn build(
        core: Core,
        store: Arc<Mutex<CardStore>>,
        writer: Writer,
        effects: Arc<dyn Effects>,
        queues: Queues,
    ) -> TurnWriting {
        let state = State {
            core,
            store,
            writer,
            effects,
            setup: Mutex::default(),
            waiting: Mutex::default(),
            owed: Mutex::default(),
            on: AtomicBool::new(true),
        };
        TurnWriting {
            state: Arc::new(state),
            queues,
        }
    }

    /// Runs the queued jobs, oldest first, on this thread; returns how many ran. Only a stepped
    /// module holds jobs for it.
    pub fn run_queued(&self) -> usize {
        let Queues::Stepped(jobs) = &self.queues else {
            return 0;
        };
        let mut ran = 0;
        loop {
            let job = jobs.lock().unwrap().pop_front();
            let Some(job) = job else { return ran };
            job();
            ran += 1;
        }
    }

    /// The Goal and Design so far of `request`'s owner, on its session's queue: all a change's request writes now that
    /// cards are retired (danielrispler/plotkeeper#348). `claude -p` takes seconds, so the caller goes on.
    pub fn brief(&self, request: CardRequest) {
        let state = self.state.clone();
        let id = request.session_id.clone();
        let since = state.mark();
        // The job reads its session when it runs, not now: it may wait behind earlier writer calls.
        let job = move || {
            if let Some(session) = state.present(&request.session_id) {
                state.write_brief(&request, &session, since);
            }
        };
        self.queue(id, Box::new(job));
    }

    /// The summary of `request`'s turn, on its session's queue after the turn's Goal. While summaries are
    /// written on open, the turn waits for Daniel instead ([`TurnWriting::opened`]).
    pub fn summary(&self, request: SummaryRequest) {
        let on_open = self.state.core.lock().unwrap().summaries_on_open();
        let id = request.session_id.clone();
        let state = self.state.clone();
        let since = state.mark();
        let job: Job = if on_open {
            Box::new(move || state.park(request, since))
        } else {
            Box::new(move || state.write_summary(request, since))
        };
        self.queue(id, job);
    }

    /// The round of `request`'s turn (spec #967, "Extraction"), on its session's queue, never parked: kept as extracting
    /// now, so the page can show the reply meanwhile. With summaries off there is none.
    ///
    /// The turn a wake-up opened joins the session's open round instead (spec #998), which the page keeps showing until
    /// the joined round is kept. Its empty reply asks for no round of its own and only carries the open round to it.
    pub fn round(&self, request: RoundRequest) {
        if !self.state.on.load(Ordering::Acquire) {
            return;
        }
        let since = self.state.mark();
        // A hidden session's too: its turn's round is then left out of the store, as the open one stays (#1536).
        let core = self.state.core.lock().unwrap();
        let session = core.session(&request.session_id).cloned();
        drop(core);
        // Deleted for good since its turn ended (#1540).
        let Some(session) = session else {
            return;
        };
        let store = self.state.store.lock().unwrap();
        let joins = joining(&store, &session, &request.id).is_some();
        // A round still read may open before this one's job runs.
        let reading =
            (store.rounds(&request.session_id).iter()).any(|r| r.status == RoundStatus::Extracting);
        drop(store);
        let asks = !request.reply.is_empty();
        if !asks && !joins && !reading {
            return;
        }
        let round = Round::extracting(&request, millis());
        if asks && !joins {
            let mut store = self.state.store.lock().unwrap();
            let kept = (!store.forgot_since(&request.session_id, since))
                .then(|| store.put_round(round.clone()));
            drop(store);
            if let Some(Err(e)) = kept {
                self.state
                    .effects
                    .log(format!("save the round of {}: {e}", request.id));
            }
        }
        let state = self.state.clone();
        let id = request.session_id.clone();
        self.queue(
            id,
            Box::new(move || state.write_round(&request, round, since)),
        );
    }

    /// Daniel's prompt arrived in session `session_id`: its open round is read against it, on its queue, after the
    /// round's own job.
    pub fn prompted(&self, session_id: String) {
        let rounds = self.state.store.lock().unwrap();
        let open = (rounds.rounds(&session_id).iter())
            .any(|r| matches!(r.status, RoundStatus::Open | RoundStatus::Extracting));
        drop(rounds);
        if open {
            let state = self.state.clone();
            let id = session_id.clone();
            self.queue(session_id, Box::new(move || state.read_prompts(&id)));
        }
    }

    /// The event log's replay at start is done (spec #967, "Rounds and replies"): each open round whose session had a
    /// prompt of Daniel's after it, which a replay raises no `Prompted` for, is read against it.
    pub fn replayed(&self) {
        let sessions = self.state.store.lock().unwrap().sessions_with_open_rounds();
        for session in sessions {
            self.state.read_prompts(&session);
        }
    }

    /// Session `session_id` reached Your turn: its behaviour lines ([`TurnWriting::selected`] instead while summaries are written on
    /// open).
    pub fn your_turn(&self, session_id: String) {
        if !self.state.core.lock().unwrap().summaries_on_open() {
            self.part_lines(session_id);
        }
    }

    /// Daniel opened (selected) session `session_id`: its behaviour lines, while summaries are written on open (#1019, D4).
    pub fn selected(&self, session_id: &str) {
        if self.state.core.lock().unwrap().summaries_on_open() {
            self.part_lines(session_id.to_owned());
        }
    }

    /// The behaviour lines of the parts session `session_id`'s new turns changed, those since `seen` after the last turn a stored line
    /// covers, so no turn is sent twice, and those still owed (`State::owed`). One writer call covers them, on its queue, and none when
    /// they changed no part. None for an agent with no turn trees, or with summaries off.
    fn part_lines(&self, session_id: String) {
        if !self.state.on.load(Ordering::Acquire) {
            return;
        }
        // Before the look: a deletion after it drops what is asked for here.
        let since = self.state.mark();
        let session = self.state.present(&session_id);
        let Some(session) = session.filter(|s| s.capabilities.turn_trees) else {
            return;
        };
        let row = session.agent.id.clone();
        let owed = self.state.owed.lock().unwrap().remove(&row);
        let from = owed.map_or(session.seen(), |turn| turn.min(session.seen()));
        let new = session.turns.iter().enumerate().skip(from);
        let turns: Vec<(usize, String)> = new
            .filter_map(|(index, turn)| Some((index, turn.id.clone()?)))
            .collect();
        if turns.is_empty() {
            return;
        }
        let state = self.state.clone();
        self.queue(
            session_id,
            Box::new(move || state.write_part_lines(row, &turns, since)),
        );
    }

    /// Turns summaries on or off, as the writer's calls are (spec #320, "The Test gate"): with them off, a turn gets no
    /// round.
    pub fn summaries_on(&self, on: bool) {
        self.state.on.store(on, Ordering::Release);
    }

    /// The name of the session of `request`, from Daniel's first prompt, on its queue.
    pub fn name(&self, request: NameRequest) {
        let state = self.state.clone();
        let id = request.session_id.clone();
        let since = state.mark();
        self.queue(id, Box::new(move || state.write_name(&request, since)));
    }

    /// Daniel opened turn `id`: its summary, written now when it waits for him, which takes seconds, so
    /// the caller must run off its main thread. `None` when the turn has none. A failed write keeps the
    /// turn waiting and is an error, so the window asks again only at the next opening.
    pub fn opened(&self, id: &str) -> Result<Option<StoredSummary>, String> {
        let (summary, written) = self.state.opened(id)?;
        // Design so far, then the turn's ruled-out notes, are written on the session's queue, after the summary is on its way back.
        if let Some((request, since)) = written {
            let state = self.state.clone();
            let (turn, owner) = (request.id.clone(), request.session_id.clone());
            self.queue(
                owner.clone(),
                Box::new(move || {
                    if state.design(&owner, since) {
                        state.effects.list();
                    }
                    state.ruled_out(&request, true, since);
                }),
            );
            // Only now, so that its session is `busy` all along.
            self.state.waiting.lock().unwrap().remove(&turn);
        }
        Ok(summary)
    }

    /// The summary settings changed: the writer's model and effort, and whether a summary is written
    /// when Daniel opens its turn instead of at the turn's end.
    pub fn settings(&self, setup: SummarySetup, on_open: bool) {
        *self.state.setup.lock().unwrap() = setup;
        self.state
            .core
            .lock()
            .unwrap()
            .set_summaries_on_open(on_open);
    }

    /// Whether turn `request` gets its ruled-out notes distilled now (spec #1134, "When the call runs"), its facts filled in: summaries
    /// are on, its agent's transcript is read, it was not distilled yet, and it gets a summary, answered a round or a decision, or a
    /// subagent's hand-back woke it. With `again`, a turn distilled already counts as not distilled, for a run from scratch.
    pub fn ruled_out_due(&self, request: &mut SummaryRequest, again: bool) -> bool {
        let summarised = self.state.settle(request);
        self.state
            .ruled_out_input(request, summarised, again)
            .is_some()
    }

    /// Distils turn `request`'s ruled-out notes on this thread, when it is due (`ruled_out_due`): one writer call, its items checked
    /// and kept. Returns the notes kept, new or rewritten in place; `None` when the turn was not due or the call failed.
    pub fn distil(&self, mut request: SummaryRequest) -> Option<Vec<RuledOutNote>> {
        let since = self.state.mark();
        let summarised = self.state.settle(&mut request);
        self.state.ruled_out(&request, summarised, since)
    }

    /// The summary writer's setup, for the writes that stay the shell's calls.
    pub fn setup(&self) -> SummarySetup {
        self.state.setup.lock().unwrap().clone()
    }

    /// Whether something of session `id` is still to be written: a job that waits or runs, or a turn's summary that waits
    /// for Daniel to open the turn.
    pub fn busy(&self, id: &str) -> bool {
        let queued = match &self.queues {
            Queues::Threads(queues) => queues.lock().unwrap().contains_key(id),
            Queues::Stepped(jobs) => !jobs.lock().unwrap().is_empty(),
        };
        let waiting = self.state.waiting.lock().unwrap();
        queued || waiting.values().any(|w| w.request.session_id == id)
    }

    /// Drops what is still to be written of the sessions `ids`, which were deleted for good (#1540). Called once the store forgot
    /// them, so that what a running job gives is dropped too (`Mark`).
    pub fn forget(&self, ids: &BTreeSet<String>) {
        let mut waiting = self.state.waiting.lock().unwrap();
        waiting.retain(|_, waits| !ids.contains(&waits.request.session_id));
        drop(waiting);
        let mut owed = self.state.owed.lock().unwrap();
        owed.retain(|row, _| !ids.contains(row));
        drop(owed);
        // A stepped module's jobs name no session; each finds its own gone.
        if let Queues::Threads(queues) = &self.queues {
            let mut queues = queues.lock().unwrap();
            for id in ids {
                // The thread that runs its last job then ends the queue.
                if let Some(jobs) = queues.get_mut(id) {
                    jobs.clear();
                }
            }
        }
    }

    /// How many sessions have a queue, with its thread, now.
    pub fn queues(&self) -> usize {
        match &self.queues {
            Queues::Threads(queues) => queues.lock().unwrap().len(),
            Queues::Stepped(_) => 0,
        }
    }

    /// Adds `job` to session `id`'s queue, which starts when it has none.
    fn queue(&self, id: String, job: Job) {
        match &self.queues {
            Queues::Stepped(jobs) => jobs.lock().unwrap().push_back(job),
            Queues::Threads(queues) => {
                let mut waiting = queues.lock().unwrap();
                if let Some(jobs) = waiting.get_mut(&id) {
                    jobs.push_back(job);
                    return;
                }
                waiting.insert(id.clone(), VecDeque::from([job]));
                drop(waiting);
                let queues = queues.clone();
                thread::spawn(move || {
                    loop {
                        let job = {
                            let mut waiting = queues.lock().unwrap();
                            match waiting.get_mut(&id).and_then(VecDeque::pop_front) {
                                Some(job) => job,
                                None => {
                                    // Removed under the lock that saw it empty, so no job queued meanwhile is lost.
                                    waiting.remove(&id);
                                    drop(waiting);
                                    return;
                                }
                            }
                        };
                        // A job that panics is not caught: plotkeeper's panic hook stops the process (#548).
                        job();
                    }
                });
            }
        }
    }
}

impl State {
    /// Now, among the store's forgets: a job takes it when it is asked for.
    fn mark(&self) -> Mark {
        self.store.lock().unwrap().mark()
    }

    /// Session `id` when it is there and not deleted: a job whose session is gone when it runs ends
    /// without writing. An ended session is not gone.
    fn present(&self, id: &str) -> Option<Session> {
        let session = self.core.lock().unwrap().session(id).cloned();
        session.filter(|s| !s.is_deleted())
    }

    /// Whether session `id` was forgotten after `since`.
    fn forgot(&self, id: &str, since: Mark) -> bool {
        self.store.lock().unwrap().forgot_since(id, since)
    }

    /// A brief job: the Goal, then Design so far.
    fn write_brief(&self, request: &CardRequest, session: &Session, since: Mark) {
        let log = |line| self.effects.log(line);
        let goal = write_goal(&self.store, &*self.writer, request, session, since, log);
        let designed = self.design(&session.agent.id, since);
        // The brief, which a row's line may show, changed.
        if goal || designed {
            self.effects.list();
        }
    }

    /// Writes "Design so far" of session `id` when its sources changed (danielrispler/plotkeeper#123). Returns whether it did.
    fn design(&self, id: &str, since: Mark) -> bool {
        let turns: Vec<String> = match self.present(id) {
            Some(session) => session.turns.iter().filter_map(|t| t.id.clone()).collect(),
            None => return false,
        };
        write_design(&self.store, &*self.writer, id, &turns, since, |l| {
            self.effects.log(l);
        })
    }

    /// Fills in `request`'s facts from its turn's trees. Returns whether the summary is written: one that is wanted for
    /// itself, or, with summaries on, one whose turn changed files, which a row shows as its headline (spec #1019, Q19
    /// and Q36). With summaries off a wanted one is still handed to the writer, whose own switch decides, as before.
    ///
    /// A request with no card that is not wanted came for its ruled-out notes alone, and gets no summary.
    fn settle(&self, request: &mut SummaryRequest) -> bool {
        request.facts = turn_facts(&self.core, &request.id, &mut |w| self.effects.log(w));
        request.wanted
            || (request.card.is_some()
                && self.on.load(Ordering::Acquire)
                && !request.facts.files.is_empty())
    }

    /// What turn `request`'s ruled-out call reads, when it is due (`TurnWriting::ruled_out_due`); `summarised`: the turn gets a
    /// summary.
    fn ruled_out_input(
        &self,
        request: &SummaryRequest,
        summarised: bool,
        again: bool,
    ) -> Option<RuledOutRequest> {
        if !self.on.load(Ordering::Acquire) {
            return None;
        }
        let session = self.present(&request.session_id)?;
        if session.capabilities.transcript_format == TranscriptFormat::Unread {
            return None;
        }
        let index = (session.turns.iter()).position(|t| t.id.as_ref() == Some(&request.id))?;
        let turn = &session.turns[index];
        let row = &session.agent.id;
        let store = self.store.lock().unwrap();
        let entry = store.ruled_out().get(row);
        if !again && entry.is_some_and(|e| e.distilled.contains(&request.id)) {
            return None;
        }
        // The round the turn before asked is answered by this turn's prompt, never by a wake-up.
        let asked = index
            .checked_sub(1)
            .and_then(|i| session.turns[i].id.as_ref());
        let round = (store.rounds(row).iter())
            .find(|r| !turn.wake_up && Some(&r.turn) == asked && r.answer.is_some())
            .cloned();
        let stored = entry.map(|e| e.notes.clone()).unwrap_or_default();
        drop(store);
        let end = turn.ended_at.unwrap_or(u64::MAX);
        let decisions: Vec<_> = (session.decisions.iter())
            .filter(|d| (turn.started_at..=end).contains(&d.at))
            .cloned()
            .collect();
        let handback = request.handback.clone().filter(|_| turn.wake_up);
        if !summarised && round.is_none() && decisions.is_empty() && handback.is_none() {
            return None;
        }
        let map = self.effects.map_parts(&session.cwd)?;
        let changed = changed_parts(request, index, &*self.effects);
        let prompt = Some(prompt_text(&request.prompt)).filter(|p| !turn.wake_up && !p.is_empty());
        Some(RuledOutRequest {
            session_id: row.clone(),
            turn: request.id.clone(),
            at: turn.ended_at.unwrap_or_else(millis),
            project: map.project,
            prompt,
            responses: request.responses.clone(),
            handback,
            round,
            decisions,
            parts: map.parts,
            changed,
            stored,
        })
    }

    /// The ruled-out job of turn `request`, after its summary and Design so far: one writer call when it is due.
    fn ruled_out(
        &self,
        request: &SummaryRequest,
        summarised: bool,
        since: Mark,
    ) -> Option<Vec<RuledOutNote>> {
        let input = self.ruled_out_input(request, summarised, false)?;
        let setup = self.setup.lock().unwrap().clone();
        let notes = distil(&self.store, &*self.writer, &setup, &input, since, |l| {
            self.effects.log(l);
        });
        if notes.as_ref().is_some_and(|n| !n.is_empty()) {
            self.effects.list();
        }
        notes
    }

    /// The behaviour-lines job of session `row`'s `turns`: those after the last turn a stored line covers, read when the job runs, so a
    /// job queued behind another that wrote lines sends none of its turns again; their changed paths placed by the shell, then one writer
    /// call when they changed a part.
    ///
    /// Of a stored session that has left the viewing slot nothing is written, and its turns stay owed.
    fn write_part_lines(&self, row: String, turns: &[(usize, String)], since: Mark) {
        // A session deleted for good is owed nothing.
        if self.forgot(&row, since) {
            return;
        }
        if self.owes(&row, turns, since) || self.present(&row).is_none() {
            return;
        }
        // A turn a stored line covers was sent already: its parts keep their lines until a later turn changes them.
        let covered = (self.store.lock().unwrap().part_lines(&row).iter())
            .map(|line| line.turn + 1)
            .max()
            .unwrap_or(0);
        let turns: Vec<(usize, String)> = (turns.iter())
            .filter(|(index, _)| *index >= covered)
            .cloned()
            .collect();
        if turns.is_empty() {
            return;
        }
        let (changed, hunks) = changed_in(&self.core, &turns, &mut |w| self.effects.log(w));
        // It may have left while its turns were read, so what was read may be a part of them.
        if self.owes(&row, &turns, since) || changed.is_empty() {
            return;
        }
        let groups = self.effects.part_groups(&changed);
        if groups.is_empty() {
            return;
        }
        let placed = |path: &String| groups.iter().any(|g| g.paths.contains(path));
        let hunks = hunks.into_iter().filter(|h| placed(&h.path)).collect();
        let request = PartLinesRequest {
            session_id: row,
            groups,
            hunks,
        };
        let setup = self.setup.lock().unwrap().clone();
        write_part_lines(&self.store, &*self.writer, &setup, &request, since, |l| {
            self.effects.log(l);
        });
    }

    /// Whether the session `row` is not in the core, and then keeps its `turns` as owed, unless it was deleted for good.
    fn owes(&self, row: &str, turns: &[(usize, String)], since: Mark) -> bool {
        let gone = self.core.lock().unwrap().session(row).is_none();
        // Locked from the look on, as in `park`.
        let mut owed = self.owed.lock().unwrap();
        if gone && let Some((first, _)) = turns.first().filter(|_| !self.forgot(row, since)) {
            (owed.entry(row.to_owned()))
                .and_modify(|from| *from = (*from).min(*first))
                .or_insert(*first);
        }
        gone
    }

    /// The summary job of a summary written at the turn's end.
    fn write_summary(&self, mut request: SummaryRequest, since: Mark) {
        if self.present(&request.session_id).is_none() {
            return;
        }
        let setup = self.setup.lock().unwrap().clone();
        let summarised = self.settle(&mut request);
        if summarised {
            let session = request.session_id.clone();
            let asked = request.clone();
            let written = write_summary(&self.store, &*self.writer, &setup, asked, since, |l| {
                self.effects.log(l);
            });
            if written.is_some() {
                self.design(&session, since);
            }
        }
        self.ruled_out(&request, summarised, since);
    }

    /// The summary job of a summary that waits for Daniel to open its turn.
    fn park(&self, mut request: SummaryRequest, since: Mark) {
        if self.present(&request.session_id).is_none() {
            return;
        }
        if self.settle(&mut request) {
            // Locked from the look on: `TurnWriting::forget` comes after the store's, so it finds what is put in here.
            let mut waiting = self.waiting.lock().unwrap();
            if self.forgot(&request.session_id, since) {
                return;
            }
            waiting.insert(
                request.id.clone(),
                Waiting {
                    request,
                    opened: false,
                    since,
                },
            );
            drop(waiting);
            self.store.lock().unwrap().waiting_summary();
        }
    }

    /// The summary of turn `id`, written when it waits, and the request it was written from, whose design and ruled-out notes are
    /// due. It waits on until the caller has queued those.
    fn opened(&self, id: &str) -> Result<Opened, String> {
        if let Some(kept) = self.store.lock().unwrap().turn_summary(id) {
            return Ok((Some(kept.clone()), None));
        }
        let (request, since) = match self.waiting.lock().unwrap().get_mut(id) {
            Some(waiting) if !waiting.opened => {
                waiting.opened = true;
                (waiting.request.clone(), waiting.since)
            }
            _ => return Ok((None, None)),
        };
        let written = (!self.forgot(&request.session_id, since)).then(|| {
            let setup = self.setup.lock().unwrap().clone();
            let asked = request.clone();
            write_summary(&self.store, &*self.writer, &setup, asked, since, |l| {
                self.effects.log(l);
            })
        });
        // Deleted for good, before or while it was written: no summary, and nothing to ask again.
        if self.forgot(&request.session_id, since) {
            self.waiting.lock().unwrap().remove(id);
            return Ok((None, None));
        }
        if written.flatten().is_none() {
            if let Some(waiting) = self.waiting.lock().unwrap().get_mut(id) {
                waiting.opened = false;
            }
            return Err(format!("no summary on {id}"));
        }
        let summary = self.store.lock().unwrap().turn_summary(id).cloned();
        Ok((summary, Some((request, since))))
    }

    /// The round job: the writer's round, checked and kept, joined to the open round when a wake-up opened its turn, and
    /// its line logged when it holds a question.
    fn write_round(&self, request: &RoundRequest, round: Round, since: Mark) {
        // A prompt of Daniel's since the open round answers it first, so only a round that waits through wake-ups joins.
        self.read_prompts(&request.session_id);
        let Some(session) = self.present(&request.session_id) else {
            self.skip_round(round);
            return;
        };
        let joins = joining(&self.store.lock().unwrap(), &session, &request.id);
        if request.reply.is_empty() && joins.is_none() {
            return;
        }
        let setup = self.setup.lock().unwrap().clone();
        let log = |l| self.effects.log(l);
        let written = write_round(
            &self.store,
            &*self.writer,
            &setup,
            request,
            round,
            joins.as_ref(),
            since,
            log,
        );
        let Some(round) = written.filter(|r| r.status == RoundStatus::Open) else {
            return;
        };
        // It replaces the session's open round, and a prompt of Daniel's that came while it was written answers it.
        let replaced = replace_open(&mut self.store.lock().unwrap(), &round);
        if let Err(e) = replaced {
            self.effects.log(e);
        }
        self.read_prompts(&request.session_id);
        let store = self.store.lock().unwrap();
        let open = (store.rounds(&request.session_id).iter())
            .any(|r| r.turn == request.id && r.status == RoundStatus::Open);
        drop(store);
        if open {
            (self.effects).round(&request.session_id, &request.id, round.questions.len());
        }
    }

    /// Ends `round`, whose job was skipped as its session is hidden, as a restart ends one no job reads: an unhide would
    /// show it extracting for good (#1536). One that was to join the open round was never stored, and still is not.
    fn skip_round(&self, mut round: Round) {
        let mut store = self.store.lock().unwrap();
        let stored = (store.rounds(&round.session_id).iter())
            .any(|r| r.turn == round.turn && r.status == RoundStatus::Extracting);
        if !stored {
            return;
        }
        round.status = RoundStatus::Failed {
            reason: "the session was hidden before the round was read".into(),
        };
        let turn = round.turn.clone();
        let kept = store.put_round(round);
        drop(store);
        if let Err(e) = kept {
            self.effects.log(format!("save the round of {turn}: {e}"));
        }
    }

    /// Reads session `id`'s open rounds against Daniel's prompts after them.
    fn read_prompts(&self, id: &str) {
        if let Some(session) = self.present(id)
            && let Err(e) = read_prompts(&mut self.store.lock().unwrap(), &session)
        {
            self.effects.log(e);
        }
    }

    fn write_name(&self, request: &NameRequest, since: Mark) {
        if self.present(&request.session_id).is_none() {
            return;
        }
        let setup = self.setup.lock().unwrap().clone();
        let response = request.response.as_deref();
        let (prompt, folder) = (&request.prompt, &request.cwd);
        let name = write_name(&*self.writer, &setup, prompt, response, folder, |l| {
            self.effects.log(l);
        });
        if let Some(name) = name.filter(|_| !self.forgot(&request.session_id, since)) {
            self.effects.name(&request.session_id, &name);
        }
    }
}

/// The parts turn `request`, at `index` in its session, changed: its files placed by the shell.
fn changed_parts(request: &SummaryRequest, index: usize, effects: &dyn Effects) -> Vec<String> {
    let mut roots: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for fact in &request.facts.files {
        roots
            .entry(&fact.file.root)
            .or_default()
            .push(fact.file.path.clone());
    }
    let changed: Vec<TurnPaths> = (roots.into_iter())
        .map(|(root, paths)| TurnPaths {
            turn: index,
            root: root.into(),
            paths,
        })
        .collect();
    if changed.is_empty() {
        return Vec::new();
    }
    effects
        .part_groups(&changed)
        .into_iter()
        .map(|g| g.part)
        .collect()
}

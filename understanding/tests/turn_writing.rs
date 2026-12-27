//! Turn writing (danielrispler/plotkeeper#250, Testing Decisions), through its interface alone: the requests the core emits go
//! in, and what Daniel would get comes out, in the card store and the callback.
//! Behind the seam: the fake writer, a core rebuilt by hook lines, a real card store in a
//! temporary folder, real temporary git repositories, and a callback that records what it is told.
//! The jobs run in order on the test's thread, through the code a queue's thread runs
//! (`TurnWriting::stepped`); the threaded module has its own tests where the thread is the point.
//! Cards are retired (danielrispler/plotkeeper#348): a turn's end writes its summary, its Goal and Design so far.

use crate::common::{Answer, Scripted};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use studio_core::{
    CardRequest, Kind, NameRequest, Output, RoundRequest, Studio, SummaryRequest,
    compute_turn_files,
};
use studio_test_support::git;
use studio_understanding::{
    AnswerSource, CallError, CardStore, CardWriter, Core, Effects, FakeWriter, Fingerprints,
    FormAnswers, MapPart, MapParts, PartGroup, Pick, Round, RoundAnswer, RoundStatus, Row,
    RuledOutNote, RuledOutRequest, StoredSummary, SummarySetup, Tag, TurnPaths, TurnSummary,
    TurnWriting, Writer, Written, You, answer_by_form, copy_reply, diff_turn, fingerprint_changes,
    found_files, worktree_root,
};

/// What the callback and the writer were told, in order, as short lines.
type Events = Arc<Mutex<Vec<String>>>;

/// The fake writer, telling the test's events what it wrote, and failing its summaries on demand.
struct Recorded {
    events: Events,
    failing: Arc<AtomicBool>,
    summaries: Arc<AtomicUsize>,
    /// Whether a summary has a line of why, which Design so far is written from.
    why: Arc<AtomicBool>,
    /// What the round writer replies; `None`: the fake writer's.
    round: Arc<Mutex<Option<Result<String, String>>>>,
    /// What the page, or another distil of the turn, does while the round or ruled-out writer runs, once.
    meanwhile: Meanwhile,
    during: During,
    /// What the ruled-out writer replies; `None`: the fake writer's.
    ruled_out: Arc<Mutex<Option<String>>>,
    /// The ruled-out calls' requests, in order.
    distilled: Arc<Mutex<Vec<RuledOutRequest>>>,
}

/// A step taken once, while the round or ruled-out writer runs.
type Meanwhile = Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>;

/// A step taken once, while the writer call of the named kind runs.
type During = Arc<Mutex<Option<(&'static str, Box<dyn FnOnce() + Send>)>>>;

impl Recorded {
    fn during(&self, call: &str) {
        let step = self.during.lock().unwrap().take_if(|(at, _)| *at == call);
        if let Some((_, step)) = step {
            step();
        }
    }
}

impl CardWriter for Recorded {
    fn goal(&self, prompts: &[&str]) -> Result<Written, CallError> {
        self.events.lock().unwrap().push("goal written".into());
        self.during("goal");
        FakeWriter.goal(prompts)
    }

    fn design(&self, sources: &[(String, String)]) -> Result<Written, CallError> {
        self.events.lock().unwrap().push("design written".into());
        self.during("design");
        FakeWriter.design(sources)
    }

    fn summarize(
        &self,
        setup: &SummarySetup,
        request: &SummaryRequest,
        earlier: &[TurnSummary],
    ) -> Result<Written, CallError> {
        self.summaries.fetch_add(1, Ordering::SeqCst);
        self.during("summarize");
        if self.failing.load(Ordering::SeqCst) {
            return Err("the writer is away".into());
        }
        self.events.lock().unwrap().push("summary written".into());
        let reply = FakeWriter.summarize(setup, request, earlier)?;
        if !self.why.load(Ordering::SeqCst) {
            return Ok(reply);
        }
        let mut value: Value = serde_json::from_str(&reply.text).unwrap();
        let why = json!({ "kind": "why", "text": "It was done this way, on purpose." });
        value["lines"].as_array_mut().unwrap().push(why);
        Ok(value.to_string().into())
    }

    fn name(
        &self,
        setup: &SummarySetup,
        prompt: &str,
        response: Option<&str>,
        folder: &str,
    ) -> Result<Written, CallError> {
        self.during("name");
        FakeWriter.name(setup, prompt, response, folder)
    }

    fn round(&self, setup: &SummarySetup, request: &RoundRequest) -> Result<Written, CallError> {
        self.events.lock().unwrap().push("round written".into());
        self.during("round");
        let meanwhile = self.meanwhile.lock().unwrap().take();
        if let Some(step) = meanwhile {
            step();
        }
        let scripted = self.round.lock().unwrap().clone();
        match scripted {
            Some(reply) => Ok(reply?.into()),
            None => FakeWriter.round(setup, request),
        }
    }

    fn ruled_out(
        &self,
        setup: &SummarySetup,
        request: &RuledOutRequest,
    ) -> Result<Written, CallError> {
        self.distilled.lock().unwrap().push(request.clone());
        self.during("ruled_out");
        let meanwhile = self.meanwhile.lock().unwrap().take();
        if let Some(step) = meanwhile {
            step();
        }
        let scripted = self.ruled_out.lock().unwrap().clone();
        scripted.map_or_else(
            || FakeWriter.ruled_out(setup, request),
            |reply| Ok(reply.into()),
        )
    }
}

/// The shell's effects, recorded with the number of cards in the store when each was told.
struct Recorder {
    events: Events,
    store: Arc<Mutex<CardStore>>,
    logs: Mutex<Vec<String>>,
}

impl Effects for Recorder {
    fn list(&self) {
        let cards = self.store.lock().unwrap().cards().len();
        self.events
            .lock()
            .unwrap()
            .push(format!("list, {cards} cards"));
    }

    fn name(&self, session_id: &str, name: &str) {
        let line = format!("name of {session_id}: {name}");
        self.events.lock().unwrap().push(line);
    }

    fn log(&self, line: String) {
        self.logs.lock().unwrap().push(line);
    }

    fn round(&self, session_id: &str, turn: &str, questions: usize) {
        let line = format!("round of {session_id} at {turn}: {questions} questions");
        self.events.lock().unwrap().push(line);
    }

    /// Every changed path is on the part `shell`.
    fn part_groups(&self, changed: &[TurnPaths]) -> Vec<PartGroup> {
        let paths = changed.iter().flat_map(|t| t.paths.clone()).collect();
        let turns = changed.iter().map(|t| t.turn).collect();
        vec![PartGroup {
            part: "shell".into(),
            paths,
            turns,
        }]
    }

    /// Every folder's project is `proj`, whose map has the parts `core`, `window` and `shell`.
    fn map_parts(&self, _cwd: &str) -> Option<MapParts> {
        let part = |id: &str| MapPart {
            id: id.into(),
            name: id.to_uppercase(),
            caption: format!("The {id}"),
        };
        Some(MapParts {
            project: "proj".into(),
            parts: vec![part("core"), part("window"), part("shell")],
        })
    }
}

/// The Unix time now, in milliseconds.
fn now_ms() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_millis() as u64)
}

/// A reply long enough that its turn's summary is wanted for itself.
fn long_reply() -> String {
    "word ".repeat(160)
}

/// One day of session `s1` in one repository, written through Turn writing.
struct Day {
    core: Core,
    fingerprints: HashMap<String, Fingerprints>,
    /// The day's folder, a repository when `in_git`.
    repo: PathBuf,
    in_git: bool,
    data: PathBuf,
    at: u64,
    /// The turns so far, which name the prompts.
    turns: usize,
    store: Arc<Mutex<CardStore>>,
    events: Events,
    recorder: Arc<Recorder>,
    failing: Arc<AtomicBool>,
    summaries: Arc<AtomicUsize>,
    why: Arc<AtomicBool>,
    round: Arc<Mutex<Option<Result<String, String>>>>,
    meanwhile: Meanwhile,
    during: During,
    ruled_out: Arc<Mutex<Option<String>>>,
    distilled: Arc<Mutex<Vec<RuledOutRequest>>>,
    /// The session's transcript, which the events name when set.
    transcript: Option<PathBuf>,
    writing: TurnWriting,
    /// The lines taken so far, the event log a restart replays.
    lines: Vec<String>,
    /// The agent whose hook entry wrote the lines, `None` for Claude Code's lines from before entries named one.
    agent: Option<&'static str>,
    /// Whether a turn's `Stop` carries the hook's end trees.
    end_trees: bool,
    _dirs: [tempfile::TempDir; 2],
}

impl Day {
    /// A day on a new repository with one commit and an empty store.
    fn new() -> Day {
        Day::with_writer(|recorded| Arc::new(recorded))
    }

    /// A day as `new` makes it, whose writer is `wrap` around the recording one.
    fn with_writer(wrap: impl FnOnce(Recorded) -> Writer) -> Day {
        let mut day = Day::outside_git_with(wrap);
        day.start_repository();
        day
    }

    /// A day whose folder is no repository, for turns that write no file: git is slow to start on Windows.
    fn outside_git() -> Day {
        Day::outside_git_with(|recorded| Arc::new(recorded))
    }

    /// Makes the day's folder a repository with one commit.
    fn start_repository(&mut self) {
        git(&self.repo, &["init", "-q"]);
        fs::write(self.repo.join("lib.rs"), "fn a() {}\n").unwrap();
        git(&self.repo, &["add", "."]);
        git(&self.repo, &["commit", "-qm", "Start"]);
        self.in_git = true;
    }

    fn outside_git_with(wrap: impl FnOnce(Recorded) -> Writer) -> Day {
        let (code, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let repo = code.path().to_owned();
        let core: Core = Arc::new(Mutex::new(Studio::with_roots(worktree_root)));
        let path = data.path().join("cards.json");
        let store = Arc::new(Mutex::new(CardStore::open(path).unwrap()));
        let events = Events::default();
        let recorder = Arc::new(Recorder {
            events: events.clone(),
            store: store.clone(),
            logs: Mutex::default(),
        });
        let (failing, summaries) = (Arc::new(AtomicBool::new(false)), Arc::default());
        let why = Arc::new(AtomicBool::new(false));
        let round = Arc::<Mutex<_>>::default();
        let meanwhile = Meanwhile::default();
        let during = During::default();
        let (ruled_out, distilled) = (Arc::<Mutex<_>>::default(), Arc::<Mutex<_>>::default());
        let writer = wrap(Recorded {
            ruled_out: Arc::clone(&ruled_out),
            distilled: Arc::clone(&distilled),
            events: events.clone(),
            failing: failing.clone(),
            summaries: Arc::clone(&summaries),
            why: why.clone(),
            round: Arc::clone(&round),
            meanwhile: Arc::clone(&meanwhile),
            during: Arc::clone(&during),
        });
        let writing = TurnWriting::stepped(core.clone(), store.clone(), writer, recorder.clone());
        Day {
            core,
            fingerprints: HashMap::new(),
            data: data.path().to_owned(),
            repo,
            in_git: false,
            at: now_ms(),
            turns: 0,
            store,
            events,
            recorder,
            failing,
            summaries,
            why,
            round,
            meanwhile,
            during,
            ruled_out,
            distilled,
            transcript: None,
            writing,
            lines: Vec::new(),
            agent: None,
            end_trees: true,
            _dirs: [code, data],
        }
    }

    /// Takes event `name`, with `fields` added, and returns what the core asks for.
    fn event(&mut self, name: &str, fields: Value) -> Vec<Output> {
        // The clock follows the real one, which a worktree's creation time is read against.
        self.at = (self.at + 1).max(now_ms());
        let mut event = json!({"session_id": "s1", "hook_event_name": name, "cwd": self.repo,
            "studio_received_ms": self.at});
        event
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        if let Some(path) = &self.transcript {
            event["transcript_path"] = json!(path);
        }
        if let Some(agent) = self.agent {
            event["studio_agent"] = json!(agent);
            // Codex names a turn by its `turn_id`.
            event["turn_id"] = event["prompt_id"].clone();
        }
        let line = event.to_string();
        self.lines.push(line.clone());
        let looks = self.core.lock().unwrap().fingerprint_folders(&line);
        let changes = fingerprint_changes(looks, &mut self.fingerprints);
        self.core.lock().unwrap().apply_with_changes(&line, changes)
    }

    /// Passes `outputs` to Turn writing as the shell does, then runs its jobs in order.
    fn pass(&self, outputs: Vec<Output>) {
        for output in outputs {
            match output {
                Output::Card(request) => self.writing.brief(request),
                Output::Brief(request) => self.writing.brief(request),
                Output::Summary(request) => self.writing.summary(request),
                Output::Name(request) => self.writing.name(request),
                Output::Round(request) => self.writing.round(request),
                Output::Prompted { session_id } => self.writing.prompted(session_id),
                _ => {}
            }
        }
        self.writing.run_queued();
    }

    /// Daniel's prompt `text`, the `files` written and committed, each with its number of lines of
    /// code, and the turn's `Stop` with final reply `reply`; returns what the two asked for.
    fn turn_asking(&mut self, text: &str, files: &[(&str, usize)], reply: &str) -> Vec<Output> {
        self.turns += 1;
        let prompt_id = format!("p{}", self.turns);
        let prompt = json!({ "prompt": text, "prompt_id": prompt_id });
        let mut outputs = self.event("UserPromptSubmit", prompt);
        for (path, lines) in files {
            let code: String = (0..*lines).map(|i| format!("let v{i} = {i};\n")).collect();
            fs::write(self.repo.join(path), code).unwrap();
        }
        git(&self.repo, &["add", "."]);
        git(&self.repo, &["commit", "-qm", text]);
        outputs.extend(self.event(
            "Stop",
            json!({ "last_assistant_message": reply, "prompt_id": prompt_id }),
        ));
        outputs
    }

    /// A turn passed to Turn writing, with its jobs run.
    fn turn(&mut self, text: &str, files: &[(&str, usize)], reply: &str) {
        let outputs = self.turn_asking(text, files, reply);
        self.pass(outputs);
    }

    /// The ids of the cards in the store, oldest first.
    fn card_ids(&self) -> Vec<String> {
        let store = self.store.lock().unwrap();
        store.cards().iter().map(|k| k.request.id.clone()).collect()
    }

    fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }

    fn summary(&self, id: &str) -> Option<StoredSummary> {
        self.store.lock().unwrap().turn_summary(id).cloned()
    }
}

/// The id of the card among `outputs`.
fn card_id(outputs: &[Output]) -> String {
    let mut cards = outputs.iter().filter_map(|o| match o {
        Output::Card(request) => Some(request.id.clone()),
        _ => None,
    });
    cards.next_back().expect("a card request")
}

/// A case of `a_turn_gets_a_summary_when_it_is_wanted_or_it_changed_files`.
struct SummaryCase {
    case: &'static str,
    /// Daniel's prompt.
    prompt: &'static str,
    reply: String,
    /// The files the turn wrote.
    files: &'static [&'static str],
    /// Whether the `Stop` carries the hook's end trees, so the turn's files reach the writer.
    end_trees: bool,
    summaries_off: bool,
    /// Whether the turn gets a summary: one writer call and the store's record.
    written: bool,
    /// Whether the turn's summary is wanted for itself (`SummaryRequest::wanted`).
    wanted: bool,
}

/// Spec #1019 (Q19 and Q36), ticket #1022: every turn that changed files gets a written summary, which the timeline
/// row shows as its headline, and a turn whose reply is long or asks Daniel still gets one (#347), as today. A turn
/// whose files never reached the writer gets none. With summaries off nothing changed from before: a turn that only
/// changed files gets none, and a wanted one is still handed to the writer, whose own switch decides.
#[test]
fn a_turn_gets_a_summary_when_it_is_wanted_or_it_changed_files() {
    let rows = [
        SummaryCase {
            case: "a turn that changed files and was not wanted",
            prompt: "Add a file",
            reply: "Done.".into(),
            files: &["a.rs"],
            end_trees: true,
            summaries_off: false,
            written: true,
            wanted: false,
        },
        SummaryCase {
            case: "a turn whose changed files never reached the writer",
            prompt: "Add a file",
            reply: "Done.".into(),
            files: &["a.rs"],
            end_trees: false,
            summaries_off: false,
            written: false,
            wanted: false,
        },
        SummaryCase {
            case: "a turn the writer is wanted for",
            prompt: "Explain the build",
            reply: long_reply(),
            files: &[],
            end_trees: true,
            summaries_off: false,
            written: true,
            wanted: true,
        },
        SummaryCase {
            case: "summaries off",
            prompt: "Add a file",
            reply: "Done.".into(),
            files: &["a.rs"],
            end_trees: true,
            summaries_off: true,
            written: false,
            wanted: false,
        },
        SummaryCase {
            case: "summaries off, a turn the writer is wanted for",
            prompt: "Explain the build",
            reply: long_reply(),
            files: &["a.rs"],
            end_trees: true,
            summaries_off: true,
            written: true,
            wanted: true,
        },
    ];
    for row in rows {
        let case = row.case;
        let mut day = Day::new();
        day.end_trees = row.end_trees;
        day.writing.summaries_on(!row.summaries_off);
        let outputs = day.turn_with_files(row.prompt, &[], row.files, &row.reply);
        day.pass(outputs);

        assert_eq!(
            day.summaries.load(Ordering::SeqCst),
            usize::from(row.written),
            "{case}: writer calls"
        );
        let kept = day.store.lock().unwrap().summaries().to_vec();
        assert_eq!(kept.len(), usize::from(row.written), "{case}: stored");
        if let Some(summary) = kept.first() {
            assert_eq!(summary.request.wanted, row.wanted, "{case}");
        }
    }
}

// @law: session-pieces-in-order
#[test]
fn jobs_run_in_the_order_they_were_asked_for_on_the_session_queue() {
    let mut day = Day::new();
    // Two turns' requests are queued before any job runs.
    let first = day.turn_asking("One", &[("a.rs", 3), ("b.rs", 3)], &long_reply());
    let second = day.turn_asking("Two", &[("c.rs", 3), ("d.rs", 3)], &long_reply());
    let (a, b) = (card_id(&first), card_id(&second));
    for output in first.into_iter().chain(second) {
        match output {
            Output::Card(request) => day.writing.brief(request),
            Output::Summary(request) => day.writing.summary(request),
            _ => {}
        }
    }
    assert_eq!(
        day.events(),
        Vec::<String>::new(),
        "nothing runs before the test runs it"
    );
    day.writing.run_queued();

    // The Goal reads the prompts when its job runs, so the first job's covers both turns; then the two summaries, in order.
    let written: Vec<_> = (day.events().into_iter())
        .filter(|e| e.ends_with("written"))
        .collect();
    assert_eq!(
        written,
        ["goal written", "summary written", "summary written"]
    );
    assert!(day.summary(&a).is_some() && day.summary(&b).is_some());
}

/// Summaries are written on open, and the turn of a small change waits.
fn on_open(day: &mut Day) -> String {
    day.writing.settings(SummarySetup::default(), true);
    let outputs = day.turn_asking("Add one file", &[("a.rs", 10)], &long_reply());
    let id = card_id(&outputs);
    day.pass(outputs);
    id
}

#[test]
fn a_summary_set_to_write_on_open_waits_and_opening_the_turn_writes_it_once() {
    let mut day = Day::new();
    let id = on_open(&mut day);
    assert_eq!(day.summary(&id), None, "the turn waits");
    day.writing.run_queued();
    assert!(day.writing.busy("s1"), "its session has a summary to come");
    assert_eq!(day.summaries.load(Ordering::SeqCst), 0);
    assert_eq!(
        day.ruled_out_calls(),
        0,
        "its ruled-out notes wait for the summary (spec #1134)"
    );

    let written = day
        .writing
        .opened(&id)
        .unwrap()
        .expect("the opened turn's summary");
    assert_eq!(written.request.id, id);
    assert_eq!(day.summary(&id), Some(written.clone()));
    // The design follows the summary, which was written on open.
    assert!(day.events().contains(&"summary written".to_string()));

    day.writing.run_queued();
    assert_eq!(
        day.ruled_out_calls(),
        1,
        "the ruled-out notes follow the summary"
    );

    // A second opening of the same turn writes nothing.
    assert_eq!(day.writing.opened(&id).unwrap(), Some(written));
    day.writing.run_queued();
    assert_eq!(day.summaries.load(Ordering::SeqCst), 1);
    assert_eq!(day.ruled_out_calls(), 1);
    assert_eq!(day.writing.opened("s1@1"), Ok(None));
    assert!(!day.writing.busy("s1"), "all is written");
}

/// While an opened turn's summary is written its session still has something to come, and a second opening writes nothing.
#[test]
fn a_session_is_busy_while_an_opened_turns_summary_is_written() {
    let mut day = Day::new();
    let id = on_open(&mut day);
    let writing = &day.writing;
    // The writer counts its call, then waits for the events.
    let events = day.events.lock().unwrap();
    std::thread::scope(|threads| {
        let opening = threads.spawn(|| writing.opened(&id));
        while day.summaries.load(Ordering::SeqCst) == 0 {
            std::thread::yield_now();
        }
        let (busy, second) = (writing.busy("s1"), writing.opened(&id));
        drop(events);
        assert!(opening.join().unwrap().unwrap().is_some());
        assert_eq!((busy, second), (true, Ok(None)));
    });
    assert!(writing.busy("s1"), "its ruled-out notes are queued");
    day.writing.run_queued();
    assert!(!day.writing.busy("s1"), "all is written");
    assert_eq!(day.summaries.load(Ordering::SeqCst), 1);
}

#[test]
fn opening_a_turn_returns_its_summary_before_design_so_far_is_written_on_the_queue() {
    let mut day = Day::new();
    day.why.store(true, Ordering::SeqCst);
    let id = on_open(&mut day);
    let written = day.writing.opened(&id).unwrap();
    assert!(written.is_some(), "the summary comes back");
    assert_eq!(day.summary(&id), written);
    assert!(
        !day.events().contains(&"design written".to_string()),
        "the opening writes no design itself"
    );

    assert_eq!(day.writing.run_queued(), 1);
    let events = day.events();
    let at = |what: &str| events.iter().position(|e| e == what).unwrap();
    assert!(at("summary written") < at("design written"));
    assert!(day.store.lock().unwrap().brief("s1").is_some());
}

#[test]
fn two_designs_of_one_session_leave_the_one_written_from_the_later_sources() {
    let mut day = Day::new();
    day.why.store(true, Ordering::SeqCst);
    let id = on_open(&mut day);
    day.writing.opened(&id).unwrap();
    // The design of the opening waits on the queue while the next turn, whose summary is written
    // at its end, comes in behind it.
    day.writing.settings(SummarySetup::default(), false);
    let outputs = day.turn_asking("Add another", &[("b.rs", 10)], &long_reply());
    day.pass(outputs);

    let designed_from = |day: &Day| day.store.lock().unwrap().brief("s1").unwrap().design_from;
    // The summary of each turn is a source, and the last write saw both.
    assert_eq!(designed_from(&day), 2);
    assert_eq!(day.writing.run_queued(), 0);
}

#[test]
fn a_failed_write_on_open_parks_the_turn_again_and_the_next_opening_writes_it() {
    let mut day = Day::new();
    let id = on_open(&mut day);
    day.failing.store(true, Ordering::SeqCst);
    assert_eq!(day.writing.opened(&id), Err(format!("no summary on {id}")));
    assert_eq!(day.summary(&id), None);

    day.failing.store(false, Ordering::SeqCst);
    let written = day.writing.opened(&id).unwrap();
    assert!(written.is_some());
    // The failed write was tried twice (the writers retry once), then the one that worked.
    assert_eq!(day.summaries.load(Ordering::SeqCst), 3);
}

#[test]
fn a_session_is_named_on_its_queue_from_its_first_prompt() {
    let mut day = Day::new();
    let outputs = day.event("UserPromptSubmit", json!({ "prompt": "Fix the build" }));
    assert!(outputs.iter().any(|o| matches!(o, Output::Name(_))));
    day.pass(outputs);

    assert_eq!(day.events(), ["name of s1: Sample session name"]);
}

/// A card request of session `s1` with `change`, and `id`.
fn request(id: &str, change: &str) -> CardRequest {
    CardRequest {
        session_id: "s1".into(),
        id: id.into(),
        change: Some(change.into()),
        ..CardRequest::default()
    }
}

fn diff(paths: &[&str]) -> String {
    let file =
        |p: &&str| format!("diff --git a/{p} b/{p}\n--- a/{p}\n+++ b/{p}\n@@ -1 +1 @@\n-a\n+b\n");
    paths.iter().map(file).collect()
}

/// Runs `call` on another thread and fails unless it returns within a few seconds.
fn returns_in_time<T: Send + 'static>(what: &str, call: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, finished) = mpsc::channel();
    thread::spawn(move || {
        // The receiver may have gone, and then no one waits for this.
        done.send(call()).ok();
    });
    finished
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_else(|_| panic!("{what} did not return"))
}

/// Turn writing over an empty core, which has no such turn and no such session, shared with the thread of a call.
fn on_an_empty_core() -> (Arc<TurnWriting>, tempfile::TempDir) {
    let data = tempfile::tempdir().unwrap();
    let store = Arc::new(Mutex::new(
        CardStore::open(data.path().join("cards.json")).unwrap(),
    ));
    let events = Events::default();
    let recorder = Arc::new(Recorder {
        events: events.clone(),
        store: store.clone(),
        logs: Mutex::default(),
    });
    let writer = Arc::new(Recorded {
        events,
        failing: Arc::default(),
        summaries: Arc::default(),
        why: Arc::default(),
        round: Arc::default(),
        meanwhile: Arc::default(),
        during: During::default(),
        ruled_out: Arc::default(),
        distilled: Arc::default(),
    });
    let core: Core = Arc::new(Mutex::new(Studio::default()));
    let writing = TurnWriting::stepped(core, store, writer, recorder);
    (Arc::new(writing), data)
}

#[test]
fn every_entry_point_returns_within_a_few_seconds_against_a_core_with_no_such_turn() {
    let (writing, _data) = on_an_empty_core();
    let called = |what: &'static str, call: fn(&TurnWriting)| {
        let writing = writing.clone();
        returns_in_time(what, move || call(&writing));
    };
    called("brief", |w| w.brief(request("s1@1", &diff(&["a.rs"]))));
    let summary = SummaryRequest {
        session_id: "s1".into(),
        id: "s1@5".into(),
        wanted: true,
        ..SummaryRequest::default()
    };
    called("settings", |w| w.settings(SummarySetup::default(), false));
    returns_in_time("summary", {
        let (writing, summary) = (writing.clone(), summary.clone());
        move || writing.summary(summary)
    });
    called("name", |w| {
        let request = NameRequest {
            session_id: "s1".into(),
            prompt: "Fix it".into(),
            response: None,
            cwd: String::new(),
        };
        w.name(request);
    });
    called("opened", |w| assert_eq!(w.opened("s1@6"), Ok(None)));
    called("setup", |w| drop(w.setup()));
    // The jobs they queued run too, a brief's read of its session included, and end with nothing written.
    called("the queued jobs", |w| assert_eq!(w.run_queued(), 3));
    // A summary of a session that is not there parks nothing, so opening its turn finds none.
    called("settings, on open", |w| {
        w.settings(SummarySetup::default(), true);
    });
    let parked = SummaryRequest {
        id: "s1@7".into(),
        ..summary
    };
    let opened = returns_in_time("a parked summary", {
        let writing = writing.clone();
        move || {
            writing.summary(parked);
            writing.run_queued();
            writing.opened("s1@7")
        }
    });
    assert_eq!(opened, Ok(None));
}

#[test]
fn the_threaded_module_writes_the_goal_on_its_sessions_queue_and_its_queue_ends() {
    let mut day = Day::new();
    let outputs = day.turn_asking("Add two files", &[("a.rs", 3), ("b.rs", 3)], "Done.");
    let threaded = TurnWriting::new(
        day.core.clone(),
        day.store.clone(),
        Arc::new(Recorded {
            events: day.events.clone(),
            failing: Arc::default(),
            summaries: Arc::default(),
            why: Arc::default(),
            round: Arc::default(),
            meanwhile: Arc::default(),
            during: During::default(),
            ruled_out: Arc::default(),
            distilled: Arc::default(),
        }),
        day.recorder.clone(),
    );
    for output in outputs {
        if let Output::Card(request) = output {
            threaded.brief(request);
        }
    }
    for _ in 0..500 {
        if day.store.lock().unwrap().brief("s1").is_some() && threaded.queues() == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        day.store
            .lock()
            .unwrap()
            .brief("s1")
            .is_some_and(|b| b.goal.is_some())
    );
    assert_eq!(threaded.queues(), 0, "no queue is left behind");
}

#[test]
fn a_turn_opened_in_an_ended_session_gets_its_summary_and_design_and_its_queue_ends() {
    let mut day = Day::new();
    let outputs = day.turn_asking("Add one file", &[("a.rs", 10)], &long_reply());
    let threaded = TurnWriting::new(
        day.core.clone(),
        day.store.clone(),
        Arc::new(Recorded {
            events: day.events.clone(),
            failing: Arc::default(),
            summaries: Arc::default(),
            why: Arc::new(AtomicBool::new(true)),
            round: Arc::default(),
            meanwhile: Arc::default(),
            during: During::default(),
            ruled_out: Arc::default(),
            distilled: Arc::default(),
        }),
        day.recorder.clone(),
    );
    threaded.settings(SummarySetup::default(), true);
    let id = card_id(&outputs);
    for output in outputs {
        match output {
            Output::Card(request) | Output::Brief(request) => threaded.brief(request),
            Output::Summary(request) => threaded.summary(request),
            _ => {}
        }
    }
    let mut summary = None;
    for _ in 0..500 {
        summary = threaded.opened(&id).unwrap();
        if summary.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(summary.is_some(), "the summary is written");
    for _ in 0..500 {
        if day.store.lock().unwrap().brief("s1").is_some() && threaded.queues() == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        day.store.lock().unwrap().brief("s1").is_some(),
        "the design is written"
    );
    assert_eq!(threaded.queues(), 0, "no queue is left behind");
}

/// A writer whose names take a moment, telling `events` when each starts and ends.
fn slow(events: &Events) -> Scripted {
    let events = events.clone();
    Scripted {
        name: Answer::run(move |prompt| {
            events.lock().unwrap().push(format!("start {prompt}"));
            thread::sleep(Duration::from_millis(40));
            events.lock().unwrap().push(format!("end {prompt}"));
            None
        }),
        ..Scripted::fake()
    }
}

#[test]
fn two_jobs_queued_for_an_ended_session_run_one_at_a_time_in_order() {
    let mut day = Day::new();
    day.event("UserPromptSubmit", json!({ "prompt": "Fix the build" }));
    let events = Events::default();
    let threaded = TurnWriting::new(
        day.core.clone(),
        day.store.clone(),
        Arc::new(slow(&events)),
        day.recorder.clone(),
    );
    for prompt in ["one", "two"] {
        threaded.name(NameRequest {
            session_id: "s1".into(),
            prompt: prompt.into(),
            response: None,
            cwd: String::new(),
        });
    }
    assert!(threaded.busy("s1") && !threaded.busy("s2"));
    for _ in 0..1000 {
        if events.lock().unwrap().len() == 4 && threaded.queues() == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    let seen = events.lock().unwrap().clone();
    assert_eq!(seen, ["start one", "end one", "start two", "end two"]);
    assert_eq!(threaded.queues(), 0);
    assert!(!threaded.busy("s1"));
}

// The turns of the stand-in's tests (`prompt_cards.rs`, danielrispler/plotkeeper#261).

/// The fake writer, keeping what each Goal read: its prompts.
#[derive(Clone, Default)]
struct Reading {
    goals: Arc<Mutex<Vec<Vec<String>>>>,
}

struct ReadingWriter {
    recorded: Recorded,
    reading: Reading,
}

impl CardWriter for ReadingWriter {
    fn goal(&self, prompts: &[&str]) -> Result<Written, CallError> {
        let kept = prompts.iter().map(ToString::to_string).collect();
        self.reading.goals.lock().unwrap().push(kept);
        self.recorded.goal(prompts)
    }

    fn design(&self, sources: &[(String, String)]) -> Result<Written, CallError> {
        self.recorded.design(sources)
    }

    fn summarize(
        &self,
        setup: &SummarySetup,
        request: &SummaryRequest,
        earlier: &[TurnSummary],
    ) -> Result<Written, CallError> {
        self.recorded.summarize(setup, request, earlier)
    }

    fn name(
        &self,
        setup: &SummarySetup,
        prompt: &str,
        response: Option<&str>,
        folder: &str,
    ) -> Result<Written, CallError> {
        self.recorded.name(setup, prompt, response, folder)
    }
}

/// A day whose writer keeps what it read.
fn reading_day() -> (Day, Reading) {
    let reading = Reading::default();
    let kept = reading.clone();
    let day = Day::with_writer(move |recorded| Arc::new(ReadingWriter { recorded, reading }));
    (day, kept)
}

const MINUTE: u64 = 60 * 1000;

const WAKE_UP: &str =
    "<task-notification><task-id>a1</task-id><status>completed</status></task-notification>";

/// Writes `paths` in `dir`, three lines each.
fn put(dir: &Path, paths: &[&str]) {
    for path in paths {
        let code = "let v0 = 0;\nlet v1 = 1;\nlet v2 = 2;\n";
        fs::write(dir.join(path), code).unwrap();
    }
}

/// The spawn of subagent `id` with `description`, in a worktree of its own when `isolated`.
fn spawn_child(id: &str, description: &str, isolated: bool) -> Value {
    let isolation = if isolated { "worktree" } else { "" };
    json!({"tool_name": "Agent", "tool_response": {"agentId": id},
        "tool_input": {"description": description, "isolation": isolation, "prompt": "…"}})
}

/// A Bash step's result.
fn bash(command: &str) -> Value {
    json!({"tool_name": "Bash", "tool_input": {"command": command}})
}

impl Day {
    /// Takes event `name`, with `fields` added, and writes what it asks for.
    fn take(&mut self, name: &str, fields: Value) {
        let outputs = self.event(name, fields);
        self.pass(outputs);
    }

    /// Subagent `agent`'s event `name` in folder `cwd`, with `fields` added, written as `take` does.
    fn child(&mut self, agent: &str, cwd: &Path, name: &str, fields: Value) {
        let mut child = json!({ "agent_id": agent, "cwd": cwd });
        child
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        self.take(name, child);
    }

    /// A new worktree of the repository, outside it, on its own branch `name`.
    fn worktree(&self, name: &str) -> PathBuf {
        let tree = self.data.join(name);
        git(
            &self.repo,
            &["worktree", "add", "-qb", name, tree.to_str().unwrap()],
        );
        tree
    }

    /// What the session's row says at `now`.
    fn line_at(&self, now: u64) -> String {
        let row = Row::of(self.core.lock().unwrap().session("s1").unwrap(), false, now);
        let row = self.store.lock().unwrap().row(row);
        row["line"].as_str().unwrap().to_owned()
    }

    fn line(&self) -> String {
        self.line_at(self.at)
    }

    /// The kind of the session's first subagent.
    fn kind(&self) -> Kind {
        self.core.lock().unwrap().session("s1").unwrap().agents[0].kind
    }
}

/// Worker `w1` in a worktree of its own writes `a.rs` and `b.rs` and ends.
fn worker_writes_and_ends(day: &mut Day) {
    day.take("PostToolUse", spawn_child("w1", "Implement #378", true));
    let tree = day.worktree("w1");
    day.child("w1", &tree, "SubagentStart", json!({}));
    put(&tree, &["a.rs", "b.rs"]);
    day.child("w1", &tree, "SubagentStop", json!({}));
}

/// A killed worker has no `SubagentStop`; its end is read from its wake-up, which also opens the session's next turn and
/// takes that turn's base.
#[test]
fn a_killed_workers_goal_is_written_at_the_wake_up_that_reports_it() {
    let (mut day, reading) = reading_day();
    day.take("UserPromptSubmit", json!({ "prompt": "Implement #378" }));
    day.take("PostToolUse", spawn_child("w1", "Implement #378", true));
    let tree = day.worktree("w1");
    day.child("w1", &tree, "SubagentStart", json!({}));
    day.take("Stop", json!({}));
    put(&tree, &["a.rs", "b.rs"]);
    // Daniel's own edit before the wake-up is not the woken turn's.
    put(&day.repo, &["x.rs", "y.rs"]);

    let killed =
        "<task-notification><task-id>w1</task-id><status>killed</status></task-notification>";
    day.take("UserPromptSubmit", json!({ "prompt": killed }));
    day.take("Stop", json!({}));

    // The worker's, from its spawn, and the session's, from Daniel's prompt.
    assert_eq!(reading.goals.lock().unwrap().len(), 2);
}

#[test]
fn a_wake_up_turn_that_changed_nothing_itself_writes_its_goal_from_daniels_prompts() {
    let (mut day, reading) = reading_day();
    day.take("UserPromptSubmit", json!({ "prompt": "Implement #378" }));
    day.take("Stop", json!({}));
    worker_writes_and_ends(&mut day);
    let wake_up =
        "<task-notification><task-id>w1</task-id><status>completed</status></task-notification>";
    day.take("UserPromptSubmit", json!({ "prompt": wake_up }));
    day.take("Stop", json!({ "last_assistant_message": "w1 is done." }));

    // The worker's Goal reads its spawn; the session's, Daniel's prompt and never the wake-up.
    assert_eq!(
        *reading.goals.lock().unwrap(),
        [vec!["…"], vec!["Implement #378"]]
    );
    assert_eq!(day.line(), "w1 is done.");
}

/// The shell fingerprints a helper's Bash step, so a command that changes its worktree makes it a worker live, not only
/// in the core's test.
#[test]
fn a_helper_whose_command_changes_its_worktree_becomes_a_worker() {
    let mut day = Day::new();
    let repo = day.repo.clone();
    day.take("UserPromptSubmit", json!({ "prompt": "Format the code" }));
    day.take("PostToolUse", spawn_child("h1", "Format", false));
    day.child("h1", &repo, "SubagentStart", json!({}));

    day.child("h1", &repo, "PreToolUse", bash("cargo fmt --check"));
    day.child("h1", &repo, "PostToolUse", bash("cargo fmt --check"));
    assert_eq!(day.kind(), Kind::Helper);
    day.child("h1", &repo, "PreToolUse", bash("cargo fmt"));
    fs::write(repo.join("lib.rs"), "fn a() {}\n\n").unwrap();
    day.child("h1", &repo, "PostToolUse", bash("cargo fmt"));

    assert_eq!(day.kind(), Kind::Worker);
}

/// Only a change across the helper's own Bash step counts, not what its parent or Daniel changed in the shared worktree
/// before it.
#[test]
fn a_helper_whose_command_changes_nothing_stays_a_helper_after_others_change_its_worktree() {
    let mut day = Day::new();
    let repo = day.repo.clone();
    day.take("UserPromptSubmit", json!({ "prompt": "Review the change" }));
    day.take("PostToolUse", spawn_child("h1", "Review", false));
    day.child("h1", &repo, "SubagentStart", json!({}));

    fs::write(repo.join("lib.rs"), "fn b() {}\n").unwrap();
    day.child("h1", &repo, "PreToolUse", bash("cargo test"));
    day.child("h1", &repo, "PostToolUse", bash("cargo test"));

    assert_eq!(day.kind(), Kind::Helper);
}

#[test]
fn a_prompt_that_changes_nothing_makes_no_writer_call_and_one_that_commits_gets_its_goal() {
    let mut day = Day::new();

    // Daniel's own edit before the prompt is not the prompt's change.
    put(&day.repo, &["x.rs", "y.rs"]);
    day.take("UserPromptSubmit", json!({}));
    day.take("Stop", json!({}));
    let writes = |day: &Day| day.events().into_iter().filter(|e| e.ends_with("written"));
    assert_eq!(writes(&day).count(), 0);

    day.take("UserPromptSubmit", json!({}));
    put(&day.repo, &["a.rs", "b.rs"]);
    git(&day.repo, &["add", "."]);
    git(&day.repo, &["commit", "-qm", "Add a and b"]);
    day.take("Stop", json!({}));

    assert_eq!(writes(&day).collect::<Vec<_>>(), ["goal written"]);
    assert_eq!(day.card_ids(), Vec::<String>::new());
}

/// A paste's tags and Herdr's (spec #967) are left out of the prompts the Goal reads, as they are of the prompt line.
#[test]
fn the_goal_is_written_again_only_when_a_prompt_of_daniels_came_and_reads_his_prompts_alone_untagged()
 {
    let (mut day, reading) = reading_day();
    day.take("SessionStart", json!({ "source": "startup" }));
    day.take("PostToolUse", spawn_child("a1", "Implement #377", false));
    for (prompt, files) in [
        ("Add a", [("a.rs", 3), ("b.rs", 3)]),
        (
            r#"Add <pasted_content id="7">b</pasted_content id="7">"#,
            [("c.rs", 3), ("d.rs", 3)],
        ),
        (WAKE_UP, [("e.rs", 3), ("f.rs", 3)]),
        (r#"<hc from="t12">Q6: yes</hc>"#, [("g.rs", 3), ("h.rs", 3)]),
    ] {
        day.turn(prompt, &files, "Done.");
    }

    // No call on the wake-up's card, and never one that rewrites the brief from the cards.
    assert_eq!(
        *reading.goals.lock().unwrap(),
        [
            vec!["Add a"],
            vec!["Add a", "Add b"],
            vec!["Add a", "Add b", "Q6: yes"]
        ]
    );
    let core = day.core.lock().unwrap();
    let turns = &core.session("s1").unwrap().turns;
    assert_eq!(turns.last().unwrap().prompt, "Q6: yes");
    drop(core);
    let brief = day.store.lock().unwrap().brief("s1").unwrap().clone();
    assert_eq!((brief.goal_prompts, brief.text.as_str()), (3, ""));
}

#[test]
fn a_stopped_row_shows_the_agents_first_line_and_the_turns_writing_leaves_it_so() {
    let mut day = Day::new();
    day.take("UserPromptSubmit", json!({ "prompt": "Rename a" }));
    put(&day.repo, &["lib.rs", "m.rs"]);
    assert_eq!(day.line(), "No step yet");

    let message = "\nRenamed `a` to `b`.\n\nThe tests pass.";
    let outputs = day.event("Stop", json!({ "last_assistant_message": message }));
    assert_eq!(day.line(), "Renamed `a` to `b`.");

    // No card comes to replace it (danielrispler/plotkeeper#348).
    day.pass(outputs);
    assert_eq!(day.line(), "Renamed `a` to `b`.");

    // A turn that changed nothing: the row shows the agent's first line.
    day.take("UserPromptSubmit", json!({ "prompt": "Anything left?" }));
    day.take("Stop", json!({ "last_assistant_message": "Nothing left." }));
    assert_eq!(day.line(), "Nothing left.");
}

#[test]
fn a_rows_line_is_who_needs_you_then_the_stopped_line_then_who_returned_then_the_last_step() {
    let mut day = Day::new();
    day.take("UserPromptSubmit", json!({ "prompt": "Implement #378" }));
    assert_eq!(day.line(), "No step yet");
    day.take(
        "PreToolUse",
        json!({"tool_name": "Bash", "tool_use_id": "t1",
        "tool_input": {"command": "cargo test"}}),
    );
    assert_eq!(day.line(), "Bash cargo test");

    // The session's own agent asks: its last step and how long it has waited.
    let ask = json!({"tool_name": "AskUserQuestion", "tool_use_id": "t2", "tool_input": {}});
    day.take("PreToolUse", ask.clone());
    let line = day.line_at(day.at + 3 * MINUTE);
    assert!(
        line.starts_with("AskUserQuestion") && line.ends_with(" · 3m"),
        "{line}"
    );
    day.take("PostToolUse", ask);

    // A subagent asks: its name, "asks", and how long it has waited.
    day.take("PostToolUse", spawn_child("w1", "Implement #378", false));
    let ask = json!({"tool_name": "AskUserQuestion", "tool_use_id": "t3", "tool_input": {}});
    let repo = day.repo.clone();
    day.child("w1", &repo, "PreToolUse", ask.clone());
    assert_eq!(day.line_at(day.at + 2 * MINUTE), "Implement #378 asks · 2m");
    day.child("w1", &repo, "PostToolUse", ask);
    day.child("w1", &repo, "SubagentStop", json!({}));

    // A wake-up with no step since: the worker that returned.
    let wake_up =
        "<task-notification><task-id>w1</task-id><status>completed</status></task-notification>";
    day.take("UserPromptSubmit", json!({ "prompt": wake_up }));
    assert_eq!(day.line(), "worker Implement #378 returned");
    day.take(
        "PreToolUse",
        json!({"tool_name": "Bash", "tool_use_id": "t4",
        "tool_input": {"command": "git log"}}),
    );
    assert_eq!(day.line(), "Bash git log");

    // Once the turn is over: the stopped line, until a worker that still runs asks.
    day.take("PostToolUse", spawn_child("w2", "Check #379", false));
    day.take("Stop", json!({ "last_assistant_message": "Done." }));
    assert_eq!(day.line(), "Done.");
    let ask = json!({"tool_name": "AskUserQuestion", "tool_use_id": "t5", "tool_input": {}});
    day.child("w2", &repo, "PreToolUse", ask);
    assert_eq!(day.line_at(day.at + 2 * MINUTE), "Check #379 asks · 2m");
}

#[test]
fn a_prompt_sent_while_a_brief_job_waited_is_in_the_goal_that_job_writes() {
    let (mut day, reading) = reading_day();
    let outputs = day.turn_asking("Add a", &[("a.rs", 3), ("b.rs", 3)], "Done.");
    let card = outputs.into_iter().find_map(|o| match o {
        Output::Card(request) => Some(request),
        _ => None,
    });
    day.writing.brief(card.expect("a card request"));
    // Daniel's next prompt comes while the job waits.
    day.event("UserPromptSubmit", json!({ "prompt": "Add b" }));
    day.writing.run_queued();

    assert_eq!(*reading.goals.lock().unwrap(), [vec!["Add a", "Add b"]]);
}

#[test]
fn a_session_deleted_while_its_brief_waited_gets_nothing_and_the_queue_goes_on_to_the_next_job() {
    let mut day = Day::new();
    let outputs = day.event("UserPromptSubmit", json!({ "prompt": "Add a" }));
    day.pass(outputs);
    let other = day.event(
        "UserPromptSubmit",
        json!({ "session_id": "s2", "prompt": "Add b" }),
    );
    day.pass(other);
    let gone = request("s1@100", &diff(&["a.rs", "b.rs"]));
    let next = CardRequest {
        session_id: "s2".into(),
        ..request("s2@200", &diff(&["a.rs", "b.rs"]))
    };
    day.writing.brief(gone);
    day.writing.brief(next);
    day.event("StudioDelete", json!({}));

    assert_eq!(day.writing.run_queued(), 2);
    assert!(day.store.lock().unwrap().brief("s1").is_none());
    assert!(day.store.lock().unwrap().brief("s2").is_some());
}

#[test]
fn a_session_deleted_while_its_summary_waited_gets_no_summary_or_writer_call() {
    let mut day = Day::new();
    let outputs = day.turn_asking("Add one file", &[("a.rs", 10)], &long_reply());
    let id = card_id(&outputs);
    for output in outputs {
        if let Output::Summary(request) = output {
            day.writing.summary(request);
        }
    }
    day.event("StudioDelete", json!({}));
    day.writing.run_queued();

    assert_eq!(day.summary(&id), None);
    assert_eq!(day.summaries.load(Ordering::SeqCst), 0);
}

#[test]
fn a_session_deleted_while_its_name_waited_is_not_named() {
    let mut day = Day::new();
    let outputs = day.event("UserPromptSubmit", json!({ "prompt": "Fix the build" }));
    for output in outputs {
        if let Output::Name(request) = output {
            day.writing.name(request);
        }
    }
    day.event("StudioDelete", json!({}));
    day.writing.run_queued();

    assert_eq!(day.events(), Vec::<String>::new());
}

// Cards are retired (spec #334, ticket #348): a turn's end asks the writer for its summary, its Goal and Design so far, and for no card.
#[test]
fn a_turns_end_writes_only_its_summary_and_the_briefs_pieces_and_no_card() {
    let mut day = Day::new();
    let outputs = day.turn_asking("Add two files", &[("a.rs", 3), ("b.rs", 3)], &long_reply());
    let id = card_id(&outputs);
    day.pass(outputs);

    assert!(day.summary(&id).is_some(), "the turn's summary is written");
    assert_eq!(day.card_ids(), Vec::<String>::new());
    // The writer was asked for the Goal and the summary, and for nothing else: no card.
    let written: Vec<_> = day
        .events()
        .into_iter()
        .filter(|e| e.ends_with("written"))
        .collect();
    assert_eq!(written, ["goal written", "summary written"]);
}

// Rounds (spec #967, "Extraction"): a planning or triage turn's questions, extracted once its files are stored.

/// A reply that asks Daniel two labelled questions, the second with options and a recommendation.
const ASKING: &str = "The boundary is in.\n\n**Q6 - Where do rounds live?**\nIn the store, per session?\n\n\
**Q7 - Which writer extracts them?**\n- (a) the summaries writer\n- (b) a writer of their own\n\n\
➡️ Recommended: (a), so one switch turns both off.\n\nWhich do you pick?";

/// The writer's round on `ASKING`, every quote taken from it.
fn asking_round() -> String {
    json!({"questions": [
        {"label": "Q6", "ask": "Where do rounds live?", "recommendation": null, "options": []},
        {"label": "Q7", "ask": "Which writer extracts them?",
         "recommendation": "Recommended: (a), so one switch turns both off.",
         "options": [
            {"name": "Summaries writer", "hint": "one switch for both", "quote": "(a) the summaries writer"},
            {"name": "Own writer", "hint": "a second setting", "quote": "(b) a writer of their own"}]}
    ]})
    .to_string()
}

/// A step of the session's own agent: `tool` on `input`, started and done.
fn step(id: &str, tool: &str, input: Value) -> [(&'static str, Value); 2] {
    let call = json!({ "tool_name": tool, "tool_input": input, "tool_use_id": id });
    let mut done = call.clone();
    done["tool_response"] = json!({});
    [("PreToolUse", call), ("PostToolUse", done)]
}

impl Day {
    /// The hook's tree of the repository now, by its root; none outside git, as the hook records there.
    fn trees(&self) -> Value {
        if !self.in_git {
            return json!({});
        }
        let (root, tree) = studio_hook::record_tree(&self.repo).expect("a tree");
        json!({ root: tree })
    }

    /// Daniel's prompt `text` with the hook's trees, the agent's `steps`, `files` written, and the `Stop` with `reply`,
    /// then the read loop's pass over the turn's files; returns what the `Stop` and the files asked for.
    fn turn_with_files(
        &mut self,
        text: &str,
        steps: &[(&str, Value)],
        files: &[&str],
        reply: &str,
    ) -> Vec<Output> {
        self.turns += 1;
        let prompt_id = format!("p{}", self.turns);
        let start = self.trees();
        let prompt = json!({ "prompt": text, "prompt_id": prompt_id, "studio_turn_start": start });
        let mut outputs = self.event("UserPromptSubmit", prompt);
        for (name, fields) in steps {
            let mut fields = fields.clone();
            fields["prompt_id"] = json!(prompt_id);
            outputs.extend(self.event(name, fields));
        }
        put(&self.repo, files);
        let end = if self.end_trees {
            self.trees()
        } else {
            json!({})
        };
        let stop = json!({ "last_assistant_message": reply, "prompt_id": prompt_id,
            "studio_turn_end": end });
        outputs.extend(self.event("Stop", stop));
        outputs.extend(self.files_pass());
        outputs
    }

    /// The read loop's pass over the turns whose files are due: diffed, then stored; returns what the stores asked for.
    fn files_pass(&self) -> Vec<Output> {
        let (asks, mut outputs) = {
            let mut core = self.core.lock().unwrap();
            (core.turn_diffs(now_ms(), 8), core.released())
        };
        for ask in &asks {
            let diffs = diff_turn(&self.core, ask, &mut drop);
            let found = found_files(&self.core, ask, diffs, compute_turn_files);
            outputs.extend(self.core.lock().unwrap().store_turn_files(ask, found));
        }
        outputs
    }

    /// The session's rounds in the store.
    fn rounds(&self) -> Vec<Round> {
        self.store.lock().unwrap().rounds("s1").to_vec()
    }
}

/// Whether `outputs` ask for a round.
fn asks_round(outputs: &[Output]) -> bool {
    outputs.iter().any(|o| matches!(o, Output::Round(_)))
}

/// A case of `a_planning_turn_gets_a_round_stored_and_its_line_logged_and_other_turns_ask_for_none`.
struct Case {
    case: &'static str,
    prompt: &'static str,
    steps: Vec<(&'static str, Value)>,
    files: &'static [&'static str],
    reply: &'static str,
    /// What the writer replies with, `None` for the fake writer's round (each line that ends in a question mark).
    round: Option<String>,
    summaries_off: bool,
    /// The agent whose hook entry wrote the lines (`Day::agent`), and whether the `Stop` carries end trees.
    agent: Option<&'static str>,
    end_trees: bool,
    /// Whether the core asks for a round, and how many questions the stored round has (`None`: none is stored).
    asked: bool,
    questions: Option<usize>,
}

impl Default for Case {
    fn default() -> Self {
        Case {
            case: "",
            prompt: "/grilling #931",
            steps: Vec::new(),
            files: &[],
            reply: ASKING,
            round: Some(asking_round()),
            summaries_off: false,
            agent: None,
            end_trees: true,
            asked: true,
            questions: Some(2),
        }
    }
}

#[test]
fn a_planning_turn_gets_a_round_stored_and_its_line_logged_and_other_turns_ask_for_none() {
    let rows = [
        Case {
            case: "a grilling's turn",
            ..Case::default()
        },
        Case {
            case: "a triage's turn that writes Markdown",
            prompt: "/triage 935",
            files: &["decisions.md"],
            ..Case::default()
        },
        Case {
            case: "a short reply that asks mid-text",
            reply: "Shall I keep the old name?\nI'll wait for you.",
            round: None,
            questions: Some(1),
            ..Case::default()
        },
        Case {
            case: "a session in no planning",
            prompt: "Fix the build",
            asked: false,
            questions: None,
            ..Case::default()
        },
        Case {
            case: "a turn that ended on AskUserQuestion",
            steps: step("q1", "AskUserQuestion", json!({ "questions": [] })).into(),
            asked: false,
            questions: None,
            ..Case::default()
        },
        Case {
            case: "a turn that ended on ExitPlanMode",
            steps: step("x1", "ExitPlanMode", json!({ "plan": "Build it." })).into(),
            asked: false,
            questions: None,
            ..Case::default()
        },
        Case {
            case: "a turn whose files left planning",
            files: &["lib.rs"],
            asked: false,
            questions: None,
            ..Case::default()
        },
        Case {
            case: "summaries off",
            summaries_off: true,
            questions: None,
            ..Case::default()
        },
        Case {
            case: "a Stop with no end tree",
            end_trees: false,
            ..Case::default()
        },
        Case {
            case: "a Codex session's grilling",
            agent: Some("codex"),
            asked: false,
            questions: None,
            ..Case::default()
        },
    ];
    for row in rows {
        let case = row.case;
        let mut day = Day::new();
        *day.round.lock().unwrap() = row.round.map(Ok);
        day.writing.summaries_on(!row.summaries_off);
        (day.agent, day.end_trees) = (row.agent, row.end_trees);
        let outputs = day.turn_with_files(row.prompt, &row.steps, row.files, row.reply);
        assert_eq!(asks_round(&outputs), row.asked, "{case}");
        // A summary the `Stop` held behind its round comes all the same, after it.
        let summary = outputs.iter().position(|o| matches!(o, Output::Summary(_)));
        let round = outputs.iter().position(|o| matches!(o, Output::Round(_)));
        assert_eq!(summary.is_some(), row.reply == ASKING, "{case}");
        assert!(round.zip(summary).is_none_or(|(r, s)| r < s), "{case}");
        day.pass(outputs);

        let rounds = day.rounds();
        let Some(questions) = row.questions else {
            assert_eq!(rounds, [], "{case}");
            assert!(!day.events().contains(&"round written".into()), "{case}");
            continue;
        };
        assert_eq!(rounds.len(), 1, "{case}");
        let stored = &rounds[0];
        assert_eq!(stored.status, RoundStatus::Open, "{case}");
        assert_eq!(stored.questions.len(), questions, "{case}");
        assert!(stored.accept_all, "{case}");
        let line = format!("round of s1 at {}: {questions} questions", stored.turn);
        assert!(day.events().contains(&line), "{case}: {:?}", day.events());
    }
}

/// The writer's round on `ASKING` with its own words (spec #998, "Extraction"): `recommends` is the second question's,
/// whose second option of three is not in the reply, so the check drops it.
fn worded_round(recommends: Value) -> String {
    json!({"questions": [
        {"label": "Q6", "ask": "Where do rounds live?", "recommendation": null, "options": [],
         "title": "Where rounds live", "kind": "technical", "dilemma": "Which store keeps the rounds?",
         "example": "A grilling's round is saved.", "why": "", "recommends": null},
        {"label": "Q7", "ask": "Which writer extracts them?",
         "recommendation": "Recommended: (a), so one switch turns both off.",
         "title": "Which writer extracts", "kind": "workflow", "dilemma": "Who reads the reply?",
         "example": "A turn ends with two questions.", "why": "One switch turns both off.",
         "recommends": recommends,
         "options": [
            {"name": "Summaries writer", "hint": "one switch", "outcome": "Both stop together.",
             "quote": "(a) the summaries writer"},
            {"name": "No writer", "hint": "never extracted", "outcome": "No round.",
             "quote": "(c) no writer at all"},
            {"name": "Own writer", "hint": "a second setting", "outcome": "Each has a switch.",
             "quote": "(b) a writer of their own"}]}
    ]})
    .to_string()
}

#[test]
fn the_writers_own_words_reach_the_stored_round_and_recommends_sets_recommended_with_the_word_match_as_fallback()
 {
    // The reply's recommendation names (a), so the word match gives 0. `recommends` counts the writer's three options,
    // and `recommended` the two kept.
    let rows = [
        (
            "a valid index the word match disagrees with",
            json!(2),
            Some(1),
        ),
        ("a valid index that is the word match", json!(0), Some(0)),
        ("null", json!(null), Some(0)),
        ("an index past the options", json!(3), Some(0)),
        (
            "the index of the option the check dropped",
            json!(1),
            Some(0),
        ),
        ("a negative index", json!(-1), Some(0)),
        ("not a number", json!("b"), Some(0)),
    ];
    for (case, recommends, recommended) in rows {
        let mut day = Day::outside_git();
        *day.round.lock().unwrap() = Some(Ok(worded_round(recommends)));
        let outputs = day.turn_with_files("/grilling #931", &[], &[], ASKING);
        day.pass(outputs);
        let rounds = day.rounds();
        let [first, second] = &rounds[0].questions[..] else {
            panic!("{case}: {:?}", rounds[0].questions);
        };
        assert_eq!(second.recommended, recommended, "{case}");
        assert_eq!(first.recommended, None, "{case}");
        assert_eq!(
            (
                &*second.title,
                &*second.kind,
                &*second.dilemma,
                &*second.example,
                &*second.why
            ),
            (
                "Which writer extracts",
                "workflow",
                "Who reads the reply?",
                "A turn ends with two questions.",
                "One switch turns both off."
            ),
            "{case}"
        );
        assert_eq!(second.options[1].outcome, "Each has a switch.", "{case}");
        assert_eq!(first.title, "Where rounds live", "{case}");
    }
}

/// A restart replays the log and asks for no turn's round, even when the turn's files are stored only after it.
#[test]
fn a_replayed_planning_turn_asks_for_no_round() {
    let mut day = Day::new();
    let start = day.trees();
    day.event(
        "UserPromptSubmit",
        json!({ "prompt": "/grilling", "prompt_id": "p9", "studio_turn_start": start }),
    );
    let end = day.trees();
    day.event(
        "Stop",
        json!({ "last_assistant_message": ASKING, "prompt_id": "p9", "studio_turn_end": end }),
    );

    let mut replayed = Studio::with_roots(worktree_root);
    for line in &day.lines {
        replayed.replay(line);
    }
    day.core = Arc::new(Mutex::new(replayed));

    assert!(!asks_round(&day.files_pass()));
}

/// Spec #967, Q38: the round is written before the turn's summary, and never waits for Daniel with a summary written on
/// open.
#[test]
fn a_rounds_job_runs_before_its_turns_summary_and_while_a_summary_on_open_waits() {
    for on_open in [false, true] {
        let mut day = Day::new();
        *day.round.lock().unwrap() = Some(Ok(asking_round()));
        day.writing.settings(SummarySetup::default(), on_open);
        let reply = format!("{}\n\n{ASKING}", long_reply());
        let outputs = day.turn_with_files("/grilling", &[], &[], &reply);
        day.pass(outputs);

        let written: Vec<_> = (day.events().into_iter())
            .filter(|e| e.ends_with("written"))
            .collect();
        let expected: &[&str] = if on_open {
            &["round written"]
        } else {
            &["round written", "summary written"]
        };
        assert_eq!(written, expected, "on open: {on_open}");
        assert_eq!(day.rounds()[0].status, RoundStatus::Open);
    }
}

/// What a case of the verbatim check asserts of its stored round.
type Check = fn(&Round);

/// The verbatim check's cases: what the writer replies, what holds of the stored round, and whether its line is logged.
#[allow(clippy::too_many_lines, reason = "a table of cases, one per row")]
fn verbatim_cases() -> [(&'static str, String, Check, bool); 9] {
    let q7 = |recommendation: &str, extra: Option<Value>| {
        let mut options = vec![
            json!({"name": "Summaries writer", "hint": "one switch", "quote": "(a) the summaries writer"}),
            json!({"name": "Own writer", "hint": "a second setting", "quote": "(b) a writer of their own"}),
        ];
        options.extend(extra);
        json!({"label": "Q7", "ask": "Which writer extracts them?", "recommendation": recommendation,
            "options": options})
    };
    let q6 = |question: &str| json!({"label": "Q6", "ask": question, "recommendation": null, "options": []});
    let as_written = "Where do rounds live?";
    // Spec #1054: the part of the reply a question builds on.
    let with_context = |context: &str| {
        let mut q6 = q6(as_written);
        q6["context"] = json!(context);
        q6
    };
    let recommended = "Recommended: (a), so one switch turns both off.";
    [
        (
            "a made-up option is dropped alone",
            json!({"questions": [q6(as_written),
                q7(recommended, Some(json!({"name": "No writer", "hint": "none", "quote": "(c) no writer at all"})))]})
            .to_string(),
            |round| {
                let q7 = &round.questions[1];
                assert_eq!((q7.options.len(), q7.dropped, q7.terminal), (2, 1, false));
                assert!(round.accept_all);
            },
            true,
        ),
        (
            "a made-up recommendation marks its question and turns Accept all off",
            json!({"questions": [q6(as_written), q7("Recommended: (b), a writer of their own.", None)]})
                .to_string(),
            |round| {
                let marked: Vec<_> = round.questions.iter().map(|q| q.terminal).collect();
                assert_eq!(marked, [false, true]);
                assert!(!round.accept_all);
            },
            true,
        ),
        (
            "a made-up question marks it and turns Accept all off",
            json!({"questions": [q6("Where should rounds be kept forever?"), q7(recommended, None)]}).to_string(),
            |round| {
                let marked: Vec<_> = round.questions.iter().map(|q| q.terminal).collect();
                assert_eq!(marked, [true, false]);
                assert!(!round.accept_all);
            },
            true,
        ),
        (
            "a quote that differs by bold and a line break passes",
            json!({"questions": [q6("Q6 - Where do rounds live? In the store, per session?"), q7(recommended, None)]})
                .to_string(),
            |round| {
                assert!(round.questions.iter().all(|q| !q.terminal));
                assert!(round.accept_all);
            },
            true,
        ),
        (
            "a quote of the reply's own sentences, from two places, passes",
            json!({"questions": [q6("**Q6 - Where do rounds live?** Which do you pick?"), q7(recommended, None)]})
                .to_string(),
            |round| {
                assert!(round.questions.iter().all(|q| !q.terminal));
                assert!(round.accept_all);
            },
            true,
        ),
        (
            "a context quoted from the reply is kept",
            json!({"questions": [with_context("The boundary is in."), q7(recommended, None)]}).to_string(),
            |round| {
                let kept: Vec<_> = round.questions.iter().map(|q| q.context.as_str()).collect();
                assert_eq!(kept, ["The boundary is in.", ""]);
                assert!(round.questions.iter().all(|q| !q.terminal));
                assert!(round.accept_all);
            },
            true,
        ),
        (
            "a made-up context is dropped and its question stays checked",
            json!({"questions": [with_context("We agreed to ship it on Friday."), q7(recommended, None)]})
                .to_string(),
            |round| {
                assert_eq!(round.questions[0].context, "");
                assert!(round.questions.iter().all(|q| !q.terminal));
                assert!(round.accept_all);
            },
            true,
        ),
        (
            "a reply that is not JSON fails the round with its reason",
            "I found no questions in it.".into(),
            |round| {
                let RoundStatus::Failed { reason } = &round.status else {
                    panic!("{:?}", round.status)
                };
                assert!(reason.contains("holds no JSON object"), "{reason}");
                assert!(!reason.contains('\n'), "one line: {reason}");
                assert_eq!(round.questions, []);
            },
            false,
        ),
        (
            "a round with no question",
            json!({"questions": []}).to_string(),
            |round| {
                assert_eq!(round.status, RoundStatus::Closed);
                assert_eq!(round.questions, []);
            },
            false,
        ),
    ]
}

/// Spec #967, "The verbatim check": each quote is checked against the reply, with markdown and whitespace stripped
/// from both. A reply with no round fails the round with one log line; a round with no question logs no line.
#[test]
fn a_rounds_quotes_are_checked_against_the_reply_and_a_reply_with_no_round_fails_it() {
    for (case, reply, check, logged) in verbatim_cases() {
        let mut day = Day::outside_git();
        *day.round.lock().unwrap() = Some(Ok(reply));
        let outputs = day.turn_with_files("/grilling", &[], &[], ASKING);
        day.pass(outputs);

        let rounds = day.rounds();
        assert_eq!(rounds.len(), 1, "{case}");
        check(&rounds[0]);
        let lines = day
            .events()
            .into_iter()
            .filter(|e| e.starts_with("round of"));
        assert_eq!(lines.count(), usize::from(logged), "{case}");
        let problems = day.recorder.logs.lock().unwrap().clone();
        let failed = matches!(rounds[0].status, RoundStatus::Failed { .. });
        assert_eq!(problems.len(), usize::from(failed), "{case}: {problems:?}");
    }
}

/// Rounds are kept across a restart. One still extracting when plotkeeper stopped reads as failed, since no job will end
/// it.
#[test]
fn rounds_reload_after_a_restart_and_one_left_extracting_reads_as_failed() {
    let mut day = Day::new();
    *day.round.lock().unwrap() = Some(Ok(asking_round()));
    let outputs = day.turn_with_files("/grilling", &[], &[], ASKING);
    day.pass(outputs);
    // The next turn's round is asked for, and plotkeeper stops before its job runs.
    for output in day.turn_with_files("/grilling", &[], &[], ASKING) {
        if let Output::Round(request) = output {
            day.writing.round(request);
        }
    }
    let before = day.rounds();
    assert_eq!(before[1].status, RoundStatus::Extracting);

    let reopened = CardStore::open(day.data.join("cards.json")).unwrap();

    let after = reopened.rounds("s1");
    assert_eq!(after[0], before[0]);
    let RoundStatus::Failed { reason } = &after[1].status else {
        panic!("{:?}", after[1].status)
    };
    assert_eq!(reason, "plotkeeper stopped before the round was read");
    assert_eq!(after[1].turn, before[1].turn);
}

/// A round's job skipped while its session is hidden ends the round it left extracting (#1536), so an unhide never shows
/// one that nothing reads. A round that would have joined the open one was never stored, and the open one stays.
#[test]
fn a_round_skipped_while_its_session_is_hidden_reads_as_failed_once_it_is_unhidden() {
    let failed = RoundStatus::Failed {
        reason: "the session was hidden before the round was read".into(),
    };
    for (case, hidden_in_turn, joins, want) in [
        ("hidden while the job waited", false, false, vec![&failed]),
        ("hidden before the turn ended", true, false, vec![&failed]),
        (
            "a wake-up's round, hidden while its job waited",
            false,
            true,
            vec![&RoundStatus::Open],
        ),
        (
            "a wake-up's round, hidden before its turn ended",
            true,
            true,
            vec![&RoundStatus::Open],
        ),
    ] {
        let mut day = Day::outside_git();
        let mut prompt = "/grilling";
        if joins {
            *day.round.lock().unwrap() = Some(Ok(three_round()));
            let spawn = [("PostToolUse", spawn_child("w1", "Look into it", false))];
            let outputs = day.turn_with_files(prompt, &spawn, &[], THREE);
            day.pass(outputs);
            prompt = "<task-notification><task-id>w1</task-id><status>completed</status></task-notification>";
        }
        *day.round.lock().unwrap() = Some(Ok(asking_round()));
        let hide: &[_] = if hidden_in_turn {
            &[("StudioDelete", json!({}))]
        } else {
            &[]
        };
        let mut asked = false;
        for output in day.turn_with_files(prompt, hide, &[], ASKING) {
            if let Output::Round(request) = output {
                asked = true;
                day.writing.round(request);
            }
        }
        assert!(asked, "{case}");
        if !hidden_in_turn {
            day.event("StudioDelete", json!({}));
        }
        day.writing.run_queued();
        day.event("StudioUnhide", json!({}));
        day.writing.run_queued();

        let rounds = day.rounds();
        let statuses: Vec<_> = rounds.iter().map(|r| &r.status).collect();
        assert_eq!(statuses, want, "{case}");
    }
}

/// A reply of four questions: Q6 with options and a recommendation that names one, Q7 open, Q8, and one with no label and
/// a recommendation that names no option.
const MIXED: &str = "Three things left.\n\n**Q6 - Where do rounds live?**\n- (a) in the store, per session\n\
- (b) in memory only\n\nRecommended: (a).\n\n**Q7 - Which writer extracts them?**\n\n**Q8 - Should a reply be typed or pasted?**\n\n\
Is the note last? I'd say: Yes, last.";

/// The writer's round on `MIXED`.
fn mixed_round() -> String {
    json!({"questions": [
        {"label": "Q6", "ask": "Where do rounds live?", "recommendation": "Recommended: (a).", "options": [
            {"name": "The store", "hint": "kept per session", "quote": "(a) in the store, per session"},
            {"name": "Memory", "hint": "lost at restart", "quote": "(b) in memory only"}]},
        {"label": "Q7", "ask": "Which writer extracts them?", "recommendation": null, "options": []},
        {"label": "Q8", "ask": "Should a reply be typed or pasted?", "recommendation": null, "options": []},
        {"label": null, "ask": "Is the note last?", "recommendation": "Yes, last.", "options": []}
    ]})
    .to_string()
}

impl Day {
    /// A grilling turn that ends on `MIXED`, its round written; returns the stored round.
    fn mixed(&mut self) -> Round {
        self.mixed_after(&[])
    }

    /// `mixed`, its turn taking `steps` first.
    fn mixed_after(&mut self, steps: &[(&str, Value)]) -> Round {
        *self.round.lock().unwrap() = Some(Ok(mixed_round()));
        let outputs = self.turn_with_files("/grilling", steps, &[], MIXED);
        self.pass(outputs);
        self.rounds().pop().expect("a round")
    }
}

/// The form's answers on `MIXED`: an option picked, Daniel's own words with quotes and a newline, a question skipped,
/// the recommendation taken, and a note.
fn mixed_form() -> FormAnswers {
    FormAnswers {
        picks: vec![
            Pick::Option { option: 1 },
            Pick::Own {
                text: "Keep \"rounds.json\", it's 'fine'.\nNo second file.".into(),
            },
            Pick::Skipped,
            Pick::Recommended,
        ],
        note: Some("Thanks.".into()),
    }
}

/// The reply as `mixed_form` sends it.
const MIXED_REPLY: &str = "Q6: Memory\nQ7: Keep \"rounds.json\", it's 'fine'.\nNo second file.\n4. Yes, last.\nNotes: Thanks.";

/// Spec #967, Q11 and Q31: the reply is one line per answered question, by the agent's label or else its position, a
/// picked option by its name, Daniel's own words as typed, the recommendation by the name of the option it names or else
/// in the agent's words, a skipped question left out, and the note last.
#[test]
fn a_mixed_rounds_reply_is_one_labelled_line_per_answered_question_with_the_free_text_as_typed() {
    let mut day = Day::new();
    let round = day.mixed();
    assert_eq!(round.status, RoundStatus::Open);

    assert_eq!(round.reply(&mixed_form()).as_deref(), Ok(MIXED_REPLY));
    let recommended = FormAnswers {
        picks: vec![Pick::Recommended],
        note: None,
    };
    assert_eq!(round.reply(&recommended).as_deref(), Ok("Q6: The store"));
    let notes_only = FormAnswers {
        picks: vec![Pick::Recommended],
        note: Some("  \n".into()),
    };
    assert_eq!(round.reply(&notes_only).as_deref(), Ok("Q6: The store"));
    let all_skipped = FormAnswers::default();
    assert_eq!(round.reply(&all_skipped).as_deref(), Ok(""));
    let no_such_option = FormAnswers {
        picks: vec![Pick::Option { option: 2 }],
        note: None,
    };
    assert!(round.reply(&no_such_option).is_err());
}

impl Day {
    /// A turn opened by `wake_up` that asks `WOKEN`, Daniel's `text` queued during it, and the next turn's first step,
    /// which takes `text`: before the round job of the wake-up's turn runs when `next_first`, else after.
    fn queued_in_wake_up(&mut self, wake_up: &str, text: &str, next_first: bool) {
        *self.round.lock().unwrap() = Some(Ok(woken_round()));
        self.turns += 1;
        let id = format!("p{}", self.turns);
        let start = self.trees();
        let woken = json!({ "prompt": wake_up, "prompt_id": id, "studio_turn_start": start });
        let mut outputs = self.event("UserPromptSubmit", woken);
        let queued = json!({ "prompt": text, "prompt_id": id });
        outputs.extend(self.event("UserPromptSubmit", queued));
        let stop = json!({ "last_assistant_message": WOKEN, "prompt_id": id, "studio_turn_end": self.trees() });
        outputs.extend(self.event("Stop", stop));
        outputs.extend(self.files_pass());
        self.turns += 1;
        let next = json!({ "tool_name": "Read", "tool_input": {}, "tool_use_id": "r1",
            "prompt_id": format!("p{}", self.turns) });
        if next_first {
            outputs.extend(self.event("PreToolUse", next));
            self.pass(outputs);
        } else {
            self.pass(outputs);
            let outputs = self.event("PreToolUse", next);
            self.pass(outputs);
        }
    }

    /// Daniel's prompt `text`, passed to Turn writing.
    fn prompt(&mut self, text: &str) {
        self.turns += 1;
        let prompt = json!({ "prompt": text, "prompt_id": format!("p{}", self.turns) });
        let outputs = self.event("UserPromptSubmit", prompt);
        self.pass(outputs);
    }
}

/// A case of `the_next_prompt_records_how_the_open_round_was_answered`.
struct PromptCase {
    case: &'static str,
    /// Whether the page copied `MIXED_REPLY` first.
    copied: bool,
    /// Whether the round's turn started worker `w1` and `prompt` is queued during the turn its wake-up opened, which asks a
    /// question more: `Some(true)` when the next turn takes it before that turn's round job runs, `Some(false)` after.
    queued: Option<bool>,
    /// Daniel's prompt.
    prompt: String,
    status: RoundStatus,
    source: AnswerSource,
    picks: Vec<Pick>,
    raw: Option<&'static str>,
}

/// The cases of `the_next_prompt_records_how_the_open_round_was_answered`.
fn prompt_cases() -> Vec<PromptCase> {
    let own = |text: &str| Pick::Own { text: text.into() };
    let rules = |case, copied, prompt: &str, picks| PromptCase {
        case,
        copied,
        queued: None,
        prompt: prompt.into(),
        status: RoundStatus::Answered,
        source: AnswerSource::TerminalRules,
        picks,
        raw: None,
    };
    let form = |case, prompt: String| PromptCase {
        prompt,
        source: AnswerSource::Form,
        picks: mixed_form().picks,
        ..rules(case, true, "", Vec::new())
    };
    let skipped = || Pick::Skipped;
    vec![
        form(
            "the copied reply, sent by Herdr with its line ends and outer whitespace",
            format!(
                "<hc from=\"t12\">\n  {}  \n</hc>",
                MIXED_REPLY.replace('\n', "\r\n")
            ),
        ),
        rules(
            "the copied reply, edited",
            true,
            "Q6: The store",
            vec![Pick::Option { option: 0 }, skipped(), skipped(), skipped()],
        ),
        rules(
            "lines by label and position, a line going on, and a recommendation",
            false,
            "Q6: (b)\nq7: Keep it,\nas is.\n4. yes",
            vec![
                own("(b)"),
                own("Keep it,\nas is."),
                skipped(),
                Pick::Recommended,
            ],
        ),
        PromptCase {
            status: RoundStatus::Closed,
            source: AnswerSource::TerminalRaw,
            raw: Some("Let me think about it first."),
            ..rules(
                "free text",
                false,
                "Let me think about it first.",
                Vec::new(),
            )
        },
        // Ticket #1054: a follow-up that asks for a recommendation is not Daniel's answer, so the round stays open and his
        // first prompt after it answers it.
        PromptCase {
            status: RoundStatus::Open,
            ..rules(
                "a follow-up asking for a recommendation, sent by Herdr",
                false,
                "<hc from=\"t12\">What do you recommend for Q7?</hc>",
                Vec::new(),
            )
        },
        // Spec #998: a wake-up is not Daniel's answer. A prompt queued during the wake-up's turn is read by the next turn, so
        // it answers the round, and the questions the wake-up's turn added, whichever comes first: that turn or the
        // wake-up's turn's round job.
        PromptCase {
            queued: Some(false),
            ..rules(
                "go with your recommendations, queued in the wake-up's turn, before the next turn",
                false,
                "Go with your recommendations.",
                vec![Pick::Recommended; 4],
            )
        },
        PromptCase {
            queued: Some(true),
            ..rules(
                "go with your recommendations, queued in the wake-up's turn, after the next turn",
                false,
                "Go with your recommendations.",
                vec![Pick::Recommended; 4],
            )
        },
    ]
}

/// Spec #967, Q6 and Q17: the prompt after a round records how it was answered. The copied reply, once paste and Herdr
/// tags, line ends and outer whitespace are gone, records the form's answers; anything else goes through the rules:
/// "go with your recommendations", lines by label or position, else the raw text, which closes the round.
#[test]
fn the_next_prompt_records_how_the_open_round_was_answered() {
    for row in prompt_cases() {
        let case = row.case;
        let mut day = Day::outside_git();
        let round = if row.queued.is_some() {
            day.mixed_after(&[("PostToolUse", spawn_child("w1", "Look into it", false))])
        } else {
            day.mixed()
        };
        if row.copied {
            let copied = copy_reply(
                &mut day.store.lock().unwrap(),
                "s1",
                &round.turn,
                &mixed_form(),
            );
            assert_eq!(copied.as_deref(), Ok(MIXED_REPLY), "{case}");
        }
        if let Some(next_first) = row.queued {
            let wake_up = "<task-notification><task-id>w1</task-id><status>completed</status></task-notification>";
            day.queued_in_wake_up(wake_up, &row.prompt, next_first);
        } else {
            day.prompt(&row.prompt);
        }

        let rounds = day.rounds();
        let others = rounds.iter().filter(|r| r.turn != round.turn);
        let open: Vec<_> = others.filter(|r| r.status == RoundStatus::Open).collect();
        assert_eq!(open, Vec::<&Round>::new(), "{case}: no other round is open");
        let round = rounds.into_iter().find(|r| r.turn == round.turn).unwrap();
        assert_eq!(round.status, row.status, "{case}");
        let note = (row.source == AnswerSource::Form).then(|| "Thanks.".to_string());
        let answer = RoundAnswer {
            source: row.source,
            picks: row.picks,
            raw: row.raw.map(Into::into),
            note,
        };
        assert_eq!(
            round.answer,
            (row.status != RoundStatus::Open).then_some(answer),
            "{case}"
        );
    }
}

/// Ticket #1054: the prompt that asks for a recommendation names its question by the agent's label, else its title, else its
/// position; a prompt after it still answers the round.
#[test]
fn a_follow_up_names_its_question_and_leaves_the_round_open_for_the_answer() {
    let mut day = Day::new();
    let mut round = day.mixed();
    let ask = |round: &Round, at| round.follow_up(at);
    assert_eq!(
        ask(&round, 1).as_deref(),
        Ok("What do you recommend for Q7?")
    );
    round.questions[1].label = None;
    round.questions[1].title = " Which writer ".into();
    assert_eq!(
        ask(&round, 1).as_deref(),
        Ok("What do you recommend for Which writer?")
    );
    round.questions[1].title.clear();
    assert_eq!(
        ask(&round, 1).as_deref(),
        Ok("What do you recommend for question 2?")
    );
    assert_eq!(ask(&round, 9), Err("No such question".into()));

    let follow_up = day.rounds().pop().unwrap().follow_up(1).unwrap();
    day.prompt(&follow_up);
    assert_eq!(day.rounds().pop().unwrap().status, RoundStatus::Open);
    day.prompt("go with your recommendations");
    let round = day.rounds().pop().unwrap();
    assert_eq!(round.status, RoundStatus::Answered);
    assert_eq!(round.answer.unwrap().picks, vec![Pick::Recommended; 4]);

    // The agent's next turn asks anew: its round replaces the open one, closed unanswered, and does not join it as a
    // wake-up's turn does.
    let mut day = Day::new();
    let open = day.mixed();
    day.prompt(&open.follow_up(1).unwrap());
    let newer = RoundRequest {
        session_id: "s1".into(),
        id: format!("s1@{}", now_ms() + 1000),
        reply: MIXED.into(),
    };
    day.pass(vec![Output::Round(newer)]);
    let rounds = day.rounds();
    let kept: Vec<_> = rounds
        .iter()
        .map(|r| (r.status.clone(), r.joined))
        .collect();
    assert_eq!(
        kept,
        [(RoundStatus::Closed, false), (RoundStatus::Open, false)]
    );
    assert_eq!(rounds[0].answer, None);
}

/// Spec #967, H1: Send records the round by the form the moment `hc send` succeeds, and the sent prompt that follows
/// doesn't record it again. A sent prompt read before the send returns, while its reply is kept as copied, records the
/// form's answers, and the send's own record then leaves them be.
#[test]
fn a_sent_round_is_recorded_once_by_the_form_whichever_comes_first() {
    let sent = format!("<hc from=\"t12\">{MIXED_REPLY}</hc>");
    let expected = RoundAnswer {
        source: AnswerSource::Form,
        picks: mixed_form().picks,
        raw: None,
        note: Some("Thanks.".into()),
    };
    for prompt_first in [false, true] {
        let mut day = Day::outside_git();
        let turn = day.mixed().turn;
        let copied = copy_reply(&mut day.store.lock().unwrap(), "s1", &turn, &mixed_form());
        assert_eq!(copied.as_deref(), Ok(MIXED_REPLY));
        let record =
            |day: &Day| answer_by_form(&mut day.store.lock().unwrap(), "s1", &turn, &mixed_form());
        if prompt_first {
            day.prompt(&sent);
            assert_eq!(record(&day), Ok(()), "prompt first");
        } else {
            assert_eq!(record(&day), Ok(()), "send first");
            day.prompt(&sent);
        }

        let round = day.rounds().pop().unwrap();
        assert_eq!(
            round.status,
            RoundStatus::Answered,
            "prompt first: {prompt_first}"
        );
        assert_eq!(
            round.answer.as_ref(),
            Some(&expected),
            "prompt first: {prompt_first}"
        );
    }
}

/// Spec #967, "Rounds and replies": a prompt typed while plotkeeper was down is replayed at start, which raises no
/// output, so once the replay is done each open round with a later prompt of Daniel's is read against it.
#[test]
fn a_round_whose_answering_prompt_was_replayed_is_read_at_start() {
    let mut day = Day::new();
    let open = day.mixed();
    day.at = (day.at + 1).max(now_ms());
    let line = json!({"session_id": "s1", "hook_event_name": "UserPromptSubmit", "cwd": day.repo,
        "studio_received_ms": day.at, "prompt": "go with your recommendations", "prompt_id": "p9"});
    day.core.lock().unwrap().replay(&line.to_string());
    assert_eq!(day.rounds().pop().unwrap().status, RoundStatus::Open);

    day.writing.replayed();

    let round = day.rounds().pop().unwrap();
    assert_eq!(
        (&round.turn, &round.status),
        (&open.turn, &RoundStatus::Answered)
    );
    let answer = round.answer.unwrap();
    assert_eq!(answer.source, AnswerSource::TerminalRules);
    assert_eq!(answer.picks, vec![Pick::Recommended; 4]);
}

/// Spec #967, Q18: a round is closed by the session's next prompt or by a newer round. A round written after Daniel's
/// next prompt already came is read against it at once, and logs no line; a newer round closes an open one unanswered.
#[test]
fn a_round_written_after_the_next_prompt_is_read_at_once_and_a_newer_round_closes_the_open_one() {
    let mut day = Day::new();
    *day.round.lock().unwrap() = Some(Ok(mixed_round()));
    let first = day.turn_with_files("/grilling", &[], &[], MIXED);
    let second = day.turn_with_files("Q6: Memory", &[], &[], MIXED);
    day.pass(first);
    day.pass(second);

    let [answered, open] = &day.rounds()[..] else {
        panic!("two rounds: {:?}", day.rounds())
    };
    assert_eq!(answered.status, RoundStatus::Answered);
    let picks = &answered.answer.as_ref().unwrap().picks;
    assert_eq!(picks[0], Pick::Option { option: 1 });
    assert_eq!(open.status, RoundStatus::Open);
    let lines: Vec<_> = (day.events().into_iter())
        .filter(|e| e.starts_with("round of"))
        .collect();
    assert_eq!(
        lines,
        [format!("round of s1 at {}: 4 questions", open.turn)]
    );

    let newer = RoundRequest {
        session_id: "s1".into(),
        id: format!("s1@{}", now_ms() + 1000),
        reply: MIXED.into(),
    };
    day.pass(vec![Output::Round(newer)]);

    let rounds = day.rounds();
    let statuses: Vec<_> = rounds.iter().map(|r| r.status.clone()).collect();
    assert_eq!(
        statuses,
        [
            RoundStatus::Answered,
            RoundStatus::Closed,
            RoundStatus::Open
        ]
    );
    assert_eq!(rounds[1].answer, None);
}

// Wake-ups (spec #998): a worker's wake-up leaves the open round open, and the turn it opens joins its questions to it.

/// A grilling reply of three questions, the first with options.
const THREE: &str = "Three things.\n\n**Q1 - Keep the badge?**\n- (a) keep it\n- (b) drop it\n\n\
**Q2 - Who writes the docs?**\n\n**Q3 - Ship it today?**";

/// The writer's round on `THREE`.
fn three_round() -> String {
    json!({"questions": [
        {"label": "Q1", "ask": "Keep the badge?", "recommendation": null, "options": [
            {"name": "Keep", "hint": "seen at a glance", "quote": "(a) keep it"},
            {"name": "Drop", "hint": "a quieter row", "quote": "(b) drop it"}]},
        {"label": "Q2", "ask": "Who writes the docs?", "recommendation": null, "options": []},
        {"label": "Q3", "ask": "Ship it today?", "recommendation": null, "options": []}
    ]})
    .to_string()
}

/// The reply of the turn a wake-up opened, which asks Q2 again in other words and adds Q4.
const WOKEN: &str = "Round 1 (Q1-Q3) is still waiting on your answers.\n\n\
**Q2 - Who writes the docs, you or the agent?**\n\n**Q4 - Which branch?**";

/// The writer's round on `WOKEN`.
fn woken_round() -> String {
    json!({"questions": [
        {"label": "Q2", "ask": "Who writes the docs, you or the agent?", "recommendation": null, "options": []},
        {"label": "Q4", "ask": "Which branch?", "recommendation": null, "options": []}
    ]})
    .to_string()
}

/// A case of `the_turn_a_wake_up_opened_joins_the_open_rounds_questions_on_the_newest_turn`.
struct JoinCase {
    case: &'static str,
    /// The wake-up turn's steps and reply.
    steps: Vec<(&'static str, Value)>,
    reply: &'static str,
    /// What the round writer replies for it.
    round: Result<String, String>,
    /// Each question of the joined round: its label, its text, and whether it was added.
    questions: [(&'static str, &'static str, bool); 4],
    /// Whether the writer is called for the wake-up turn.
    written: bool,
}

/// The joined round's questions when the wake-up's turn adds none.
const CARRIED: [(&str, &str, bool); 3] = [
    ("Q1", "Keep the badge?", false),
    ("Q2", "Who writes the docs?", false),
    ("Q3", "Ship it today?", false),
];

/// The cases of `the_turn_a_wake_up_opened_joins_the_open_rounds_questions_on_the_newest_turn`.
fn join_cases() -> Vec<JoinCase> {
    let carried = |case, steps, reply, round: Result<String, String>, written| JoinCase {
        case,
        steps,
        reply,
        round,
        questions: [CARRIED[0], CARRIED[1], CARRIED[2], ("", "", false)],
        written,
    };
    vec![
        JoinCase {
            case: "a new question and a repeat of an open one",
            steps: Vec::new(),
            reply: WOKEN,
            round: Ok(woken_round()),
            questions: [
                CARRIED[0],
                ("Q2", "Who writes the docs, you or the agent?", false),
                CARRIED[2],
                ("Q4", "Which branch?", true),
            ],
            written: true,
        },
        carried(
            "no question",
            Vec::new(),
            "Noted, nothing new.",
            Ok(json!({"questions": []}).to_string()),
            true,
        ),
        carried(
            "no round asked for: a turn that ended on AskUserQuestion",
            step("q9", "AskUserQuestion", json!({ "questions": [] })).into(),
            WOKEN,
            Ok(woken_round()),
            false,
        ),
        carried(
            "the writer fails",
            Vec::new(),
            WOKEN,
            Err("the writer is away".into()),
            true,
        ),
    ]
}

#[test]
fn the_turn_a_wake_up_opened_joins_the_open_rounds_questions_on_the_newest_turn() {
    for (n, row) in join_cases().into_iter().enumerate() {
        let case = row.case;
        let mut day = Day::outside_git();
        // One case in a repository, where a `Stop` holds its round until the turn's files are stored.
        if n == 0 {
            day.start_repository();
        }
        *day.round.lock().unwrap() = Some(Ok(three_round()));
        let spawn = [("PostToolUse", spawn_child("w1", "Look into it", false))];
        let outputs = day.turn_with_files("/grilling", &spawn, &[], THREE);
        day.pass(outputs);
        let open = day.rounds().pop().expect("a round");
        assert_eq!(open.status, RoundStatus::Open, "{case}");

        *day.round.lock().unwrap() = Some(row.round);
        let wake_up = "<task-notification><task-id>w1</task-id><status>completed</status></task-notification>";
        let outputs = day.turn_with_files(wake_up, &row.steps, &[], row.reply);
        day.pass(outputs);

        let newest = (day.core.lock().unwrap().session("s1").unwrap().turns.last())
            .and_then(|t| t.id.clone())
            .expect("the wake-up's turn ended");
        let [older, joined] = &day.rounds()[..] else {
            panic!("{case}: two rounds: {:?}", day.rounds())
        };
        assert_eq!(older.turn, open.turn, "{case}");
        assert_eq!(
            (&older.status, older.joined),
            (&RoundStatus::Closed, true),
            "{case}"
        );
        assert_eq!(
            (&joined.turn, &joined.status),
            (&newest, &RoundStatus::Open),
            "{case}"
        );
        let questions: Vec<_> = (joined.questions.iter())
            .map(|q| {
                (
                    q.label.as_deref().unwrap_or(""),
                    q.question.as_str(),
                    q.added,
                )
            })
            .collect();
        let expected: Vec<_> = (row.questions.iter()).filter(|q| !q.0.is_empty()).collect();
        assert_eq!(questions.iter().collect::<Vec<_>>(), expected, "{case}");
        let options: Vec<_> = joined.questions[0]
            .options
            .iter()
            .map(|o| &o.name)
            .collect();
        assert_eq!(
            options,
            ["Keep", "Drop"],
            "{case}: a carried question keeps its options"
        );

        let written = (day.events().iter())
            .filter(|e| *e == "round written")
            .count();
        assert_eq!(written, 1 + usize::from(row.written), "{case}");
        let lines: Vec<_> = (day.events().into_iter())
            .filter(|e| e.starts_with("round of"))
            .collect();
        let n = expected.len();
        assert_eq!(
            lines,
            [
                format!("round of s1 at {}: 3 questions", open.turn),
                format!("round of s1 at {newest}: {n} questions")
            ],
            "{case}"
        );
    }
}

/// The form's answers on `THREE`: an option picked, Daniel's own words, a question skipped.
fn three_form() -> FormAnswers {
    FormAnswers {
        picks: vec![
            Pick::Option { option: 1 },
            Pick::Own { text: "You".into() },
            Pick::Skipped,
        ],
        note: None,
    }
}

/// `THREE`'s round with Q1 recommending `recommendation`.
fn three_recommending(recommendation: &str) -> String {
    let mut round: Value = serde_json::from_str(&three_round()).unwrap();
    round["questions"][0]["recommendation"] = json!(recommendation);
    round.to_string()
}

/// The form's answers on `THREE` with Q1 the agent's recommendation.
fn recommended_form() -> FormAnswers {
    FormAnswers {
        picks: vec![
            Pick::Recommended,
            Pick::Own { text: "You".into() },
            Pick::Skipped,
        ],
        note: None,
    }
}

/// A wake-up turn's reply that asks Q1 again with `options` (each `(name, quote)`) and `recommendation`, and the
/// writer's round on it.
fn q1_again(options: &[(&str, &str)], recommendation: Option<&str>) -> (String, String) {
    let lines: Vec<String> = options
        .iter()
        .map(|(_, quote)| format!("- {quote}"))
        .collect();
    let reply = format!(
        "Three things, still waiting.\n\n**Q1 - Keep the badge?**\n{}",
        lines.join("\n")
    );
    let options: Vec<Value> = (options.iter())
        .map(|(name, quote)| json!({"name": name, "hint": "", "quote": quote}))
        .collect();
    let round = json!({"questions": [
        {"label": "Q1", "ask": "Keep the badge?", "recommendation": recommendation, "options": options}
    ]});
    (reply, round.to_string())
}

/// A case of `a_copy_or_send_while_the_wake_up_turns_round_is_written_is_kept`.
struct CopyCase {
    case: &'static str,
    /// The writer's round on `THREE`.
    older: String,
    /// The page's step on the open round while the wake-up turn's round is written.
    step: fn(&mut CardStore, &str) -> Result<(), String>,
    /// The wake-up turn's reply and the writer's round on it.
    woken: (String, String),
    /// The open round's status after the join, and whether it was joined.
    status: RoundStatus,
    joined: bool,
    /// The newest round's labels.
    labels: &'static [&'static str],
    /// The reply the newest round keeps as copied, if any, and its form: its picks on the newest round's questions.
    copied: Option<(&'static str, FormAnswers)>,
}

/// A Copy case whose wake-up turn asks Q1 again: the open round is joined, and the newest round keeps `reply` as copied
/// with Q1's pick `q1`, Q2's own words and Q3 skipped.
fn copied(
    case: &'static str,
    older: String,
    step: fn(&mut CardStore, &str) -> Result<(), String>,
    woken: (String, String),
    reply: &'static str,
    q1: Pick,
) -> CopyCase {
    let picks = vec![q1, Pick::Own { text: "You".into() }, Pick::Skipped];
    CopyCase {
        case,
        older,
        step,
        woken,
        status: RoundStatus::Closed,
        joined: true,
        labels: &["Q1", "Q2", "Q3"],
        copied: Some((reply, FormAnswers { picks, note: None })),
    }
}

/// The cases of `a_copy_or_send_while_the_wake_up_turns_round_is_written_is_kept`.
fn copy_cases() -> Vec<CopyCase> {
    let copy =
        |store: &mut CardStore, turn: &str| copy_reply(store, "s1", turn, &three_form()).map(drop);
    let copy_recommended = |store: &mut CardStore, turn: &str| {
        copy_reply(store, "s1", turn, &recommended_form()).map(drop)
    };
    let send = |store: &mut CardStore, turn: &str| answer_by_form(store, "s1", turn, &three_form());
    let woken = || (WOKEN.to_string(), woken_round());
    let swapped = [("Drop", "(a) drop it"), ("Keep", "(b) keep it")];
    vec![
        CopyCase {
            case: "Copy",
            older: three_round(),
            step: copy,
            woken: woken(),
            status: RoundStatus::Closed,
            joined: true,
            labels: &["Q1", "Q2", "Q3", "Q4"],
            copied: Some(("Q1: Drop\nQ2: You", three_form())),
        },
        CopyCase {
            case: "Send",
            older: three_round(),
            step: send,
            woken: woken(),
            status: RoundStatus::Answered,
            joined: false,
            labels: &["Q2", "Q4"],
            copied: None,
        },
        copied(
            "Copy, Q1 asked again with its options swapped",
            three_round(),
            copy,
            q1_again(&swapped, None),
            "Q1: Drop\nQ2: You",
            Pick::Option { option: 0 },
        ),
        copied(
            "Copy, Q1 asked again without the option picked",
            three_round(),
            copy,
            q1_again(&[("Keep", "(a) keep it")], None),
            "Q1: Drop\nQ2: You",
            Pick::Own {
                text: "Drop".into(),
            },
        ),
        copied(
            "Copy of the recommendation, Q1 asked again still recommending it, its options swapped",
            three_recommending("(b) drop it"),
            copy_recommended,
            q1_again(&swapped, Some("(a) drop it")),
            "Q1: Drop\nQ2: You",
            Pick::Recommended,
        ),
        copied(
            "Copy of the recommendation, Q1 asked again recommending another option",
            three_recommending("(b) drop it"),
            copy_recommended,
            q1_again(&swapped, Some("(b) keep it")),
            "Q1: Drop\nQ2: You",
            Pick::Option { option: 0 },
        ),
        copied(
            "Copy of the recommendation, Q1 asked again recommending nothing",
            three_recommending("(b) drop it"),
            copy_recommended,
            q1_again(&swapped, None),
            "Q1: Drop\nQ2: You",
            Pick::Option { option: 0 },
        ),
        copied(
            "Copy of a recommendation no option names, Q1 asked again saying the same",
            three_recommending("Three things."),
            copy_recommended,
            q1_again(&swapped, Some("Three things.")),
            "Q1: Three things.\nQ2: You",
            Pick::Recommended,
        ),
        copied(
            "Copy of a recommendation no option names, Q1 asked again recommending nothing",
            three_recommending("Three things."),
            copy_recommended,
            q1_again(&swapped, None),
            "Q1: Three things.\nQ2: You",
            Pick::Own {
                text: "Three things.".into(),
            },
        ),
    ]
}

/// Spec #998: what the page does to the open round while the wake-up turn's round is written is kept. A Copy goes with
/// the questions to the joined round, each pick on its question there ("Form carry-over"): an option, or the
/// recommendation, by the name of the option it answered, the recommendation as itself while it still names that option
/// or says the same words; a pick whose option is gone keeps the words the copied reply sent, as Daniel's own. A Send
/// answers the open round, which then is not joined, so the wake-up turn's round holds its own questions alone.
#[test]
fn a_copy_or_send_while_the_wake_up_turns_round_is_written_is_kept() {
    for row in copy_cases() {
        let case = row.case;
        let mut day = Day::outside_git();
        *day.round.lock().unwrap() = Some(Ok(row.older));
        let spawn = [("PostToolUse", spawn_child("w1", "Look into it", false))];
        let outputs = day.turn_with_files("/grilling", &spawn, &[], THREE);
        day.pass(outputs);
        let open = day.rounds().pop().expect("a round").turn;
        let store = day.store.clone();
        let turn = open.clone();
        let step = row.step;
        *day.meanwhile.lock().unwrap() = Some(Box::new(move || {
            step(&mut store.lock().unwrap(), &turn).expect("the page's step");
        }));

        let (reply, round) = row.woken;
        *day.round.lock().unwrap() = Some(Ok(round));
        let wake_up = "<task-notification><task-id>w1</task-id><status>completed</status></task-notification>";
        let outputs = day.turn_with_files(wake_up, &[], &[], &reply);
        day.pass(outputs);

        let [older, newest] = &day.rounds()[..] else {
            panic!("{case}: two rounds: {:?}", day.rounds())
        };
        assert_eq!(older.turn, open, "{case}");
        assert_eq!(
            (&older.status, older.joined),
            (&row.status, row.joined),
            "{case}"
        );
        let by_form = older.answer.as_ref().map(|a| a.source);
        assert_eq!(
            by_form,
            (!row.joined).then_some(AnswerSource::Form),
            "{case}"
        );
        assert_eq!(newest.status, RoundStatus::Open, "{case}");
        let got: Vec<_> = (newest.questions.iter())
            .map(|q| q.label.as_deref().unwrap_or(""))
            .collect();
        assert_eq!(got, row.labels, "{case}");
        let (reply, form) = row.copied.unzip();
        assert_eq!(newest.copied.as_deref(), reply, "{case}");
        assert_eq!(newest.copied_form, form, "{case}");
    }
}

/// A wanted reply that rules a path out, in the agent's words.
fn reasoned() -> String {
    format!(
        "We could add a sequence number from the hook. Separate processes share no counter, so that is out.\n\n{}",
        "word ".repeat(150)
    )
}

/// Daniel's prompt that rules a path out in his own words.
const RULING: &str = "Explain the build. Don't point agy's hooks at studio-hook directly.";

/// An item of the ruled-out writer's reply.
fn item(tag: &str, source: &str, quote: &str, parts: &[&str]) -> Value {
    json!({"text": "Ruled out a path: a reason.", "tag": tag, "quote": quote, "source": source,
        "parts": parts, "replaces": null})
}

impl Day {
    /// The ruled-out writer replies with `items` from now on.
    fn ruling(&self, items: Value) {
        *self.ruled_out.lock().unwrap() = Some(json!({ "items": items }).to_string());
    }

    /// The session's stored ruled-out notes.
    fn notes(&self) -> Vec<RuledOutNote> {
        let store = self.store.lock().unwrap();
        (store.ruled_out().get("s1")).map_or_else(Vec::new, |s| s.notes.clone())
    }

    /// The id of the session's latest turn.
    fn last_turn(&self) -> String {
        let turns = self
            .core
            .lock()
            .unwrap()
            .session("s1")
            .unwrap()
            .turns
            .clone();
        turns.last().and_then(|t| t.id.clone()).unwrap()
    }

    /// How many ruled-out calls were made.
    fn ruled_out_calls(&self) -> usize {
        self.distilled.lock().unwrap().len()
    }
}

/// A case of `a_turns_ruled_out_items_are_stored_only_when_code_checks_pass`.
struct RulingCase {
    case: &'static str,
    item: Value,
    /// The turn the item is of.
    run: fn(&mut Day),
    /// The note stored; `None`: the item is dropped.
    stored: Option<Stored>,
}

/// A stored note as a case gives it: its tag, parts, Daniel's side and the agent's quote.
type Stored = (Tag, Vec<&'static str>, Option<You>, Option<&'static str>);

/// A turn of Daniel's prompt that rules a path out, writing `files`, whose reply rules one out too.
fn ruled(day: &mut Day, files: &[&str]) {
    if !files.is_empty() {
        day.start_repository();
    }
    let outputs = day.turn_with_files(RULING, &[], files, &reasoned());
    day.pass(outputs);
}

/// A turn that answered round Q6 to Q8 of `mixed_round` by the form.
fn answered(day: &mut Day) {
    let round = day.mixed();
    copy_reply(
        &mut day.store.lock().unwrap(),
        "s1",
        &round.turn,
        &mixed_form(),
    )
    .unwrap();
    let outputs = day.turn_with_files(MIXED_REPLY, &[], &[], "Noted.");
    day.pass(outputs);
}

/// The cases of `a_turns_ruled_out_items_are_stored_only_when_code_checks_pass`.
fn ruling_cases() -> Vec<RulingCase> {
    let agent_quote = "Separate processes share no counter, so that is out.";
    let daniels = "Don't point agy's hooks at studio-hook directly.";
    let said = || {
        Some(You::Said {
            said: daniels.into(),
        })
    };
    vec![
        RulingCase {
            case: "the agent's own words",
            item: item("agent", "agent", agent_quote, &["core"]),
            run: |day| ruled(day, &[]),
            stored: Some((Tag::Agent, vec!["core"], None, Some(agent_quote))),
        },
        RulingCase {
            case: "Daniel's prompt",
            item: item("you", "prompt", daniels, &["window"]),
            run: |day| ruled(day, &[]),
            stored: Some((Tag::You, vec!["window"], said(), None)),
        },
        RulingCase {
            case: "a quote that is not in the agent's text",
            item: item(
                "agent",
                "agent",
                "Separate processes share a counter.",
                &["core"],
            ),
            run: |day| ruled(day, &[]),
            stored: None,
        },
        RulingCase {
            case: "Daniel's words quoted as the agent's",
            item: item("agent", "agent", daniels, &["core"]),
            run: |day| ruled(day, &[]),
            stored: None,
        },
        RulingCase {
            case: "the agent's words tagged as Daniel's",
            item: item("you", "agent", agent_quote, &["core"]),
            run: |day| ruled(day, &[]),
            stored: None,
        },
        RulingCase {
            case: "Daniel's prompt tagged as the agent's",
            item: item("agent", "prompt", daniels, &["core"]),
            run: |day| ruled(day, &[]),
            stored: None,
        },
        RulingCase {
            case: "parts all off the map, and no changed part",
            item: item("agent", "agent", agent_quote, &["nowhere"]),
            run: |day| ruled(day, &[]),
            stored: None,
        },
        RulingCase {
            case: "parts all off the map, falling back to the changed part",
            item: item("agent", "agent", agent_quote, &["nowhere"]),
            run: |day| ruled(day, &["a.rs"]),
            stored: Some((Tag::Agent, vec!["shell"], None, Some(agent_quote))),
        },
        RulingCase {
            case: "at most two parts, the writer's first, off-map and repeated ids left out",
            item: item(
                "agent",
                "agent",
                agent_quote,
                &["nowhere", "window", "window", "core", "shell"],
            ),
            run: |day| ruled(day, &["a.rs"]),
            stored: Some((Tag::Agent, vec!["window", "core"], None, Some(agent_quote))),
        },
        RulingCase {
            case: "the words Daniel sent a plan back with",
            item: item("you", "decision", "the turn rules would drift", &["core"]),
            run: plan_sent_back,
            stored: Some((
                Tag::You,
                vec!["core"],
                Some(You::SentBack {
                    sent_back: SENT_BACK.into(),
                }),
                None,
            )),
        },
        RulingCase {
            case: "a quote that is not in the words a plan was sent back with",
            item: item("you", "decision", "Polling is too slow.", &["core"]),
            run: plan_sent_back,
            stored: None,
        },
        RulingCase {
            case: "a quote that is not in the round question its source names",
            item: item("you", "Q6", "Which writer extracts them?", &["core"]),
            run: answered,
            stored: None,
        },
    ]
}

/// Spec #1134, "The call's output and the checks code makes": a turn that passes the gate stores the writer's items as notes with
/// their parts, tag, quote and turn id, and drops an item whose quote is not in the text its source names, whose tag does not
/// match its source, or whose parts are all off the map with no changed part to fall back to.
#[test]
fn a_turns_ruled_out_items_are_stored_only_when_code_checks_pass() {
    for row in ruling_cases() {
        let case = row.case;
        let mut day = Day::outside_git();
        day.ruling(json!([row.item]));
        (row.run)(&mut day);

        assert_eq!(day.ruled_out_calls(), 1, "{case}");
        let notes = day.notes();
        let got: Vec<_> = (notes.iter())
            .map(|n| {
                let parts: Vec<&str> = n.parts.iter().map(String::as_str).collect();
                (n.tag, parts, n.you.clone(), n.agent_quote.as_deref())
            })
            .collect();
        let want: Vec<_> = row.stored.clone().into_iter().collect();
        assert_eq!(got, want, "{case}");
        if let Some(note) = notes.first() {
            assert_eq!(note.turn, day.last_turn(), "{case}");
            assert_eq!(note.session, "s1", "{case}");
            assert!(
                !note.quote.is_empty() && note.text == "Ruled out a path: a reason.",
                "{case}"
            );
        }
        let entry = day.store.lock().unwrap().ruled_out()["s1"].clone();
        assert_eq!(
            (entry.project.as_str(), &entry.distilled),
            ("proj", &vec![day.last_turn()]),
            "{case}"
        );
    }
}

/// Spec #1134, "The CLI": a note's tag word is the part sheet's, by Daniel's side: You said, You picked, You agreed, You sent back,
/// or Agent said.
#[test]
fn a_notes_tag_word_names_daniels_side() {
    let rows = [
        (Tag::You, Some(You::Said { said: "No.".into() }), "You said"),
        (
            Tag::You,
            Some(You::Picked {
                picked: "(b)".into(),
                round: "Q1".into(),
                raw: None,
            }),
            "You picked",
        ),
        (
            Tag::You,
            Some(You::Agreed {
                agreed: "Q2".into(),
                raw: None,
            }),
            "You agreed",
        ),
        (
            Tag::You,
            Some(You::SentBack {
                sent_back: "No.".into(),
            }),
            "You sent back",
        ),
        (Tag::Agent, None, "Agent said"),
    ];
    for (tag, you, word) in rows {
        let note = RuledOutNote {
            id: "s1@1#1".into(),
            session: "s1".into(),
            turn: "s1@1".into(),
            at: 1,
            tag,
            text: "Ruled out a path: a reason.".into(),
            quote: "q".into(),
            source: "prompt".into(),
            you,
            agent_quote: None,
            parts: vec!["core".into()],
            was: None,
            dismissed_at: None,
        };
        assert_eq!(note.who(), word, "{word}");
    }
}

/// Spec #1134, check 3: a round's pick is Daniel's side of its note, from the stored answer, whatever words the writer gives; a
/// skipped question gives no You said note. The round goes with the turn whose prompt answered it.
#[test]
fn a_round_picks_note_takes_daniels_side_from_the_stored_answer() {
    let mut day = Day::new();
    let round = day.mixed();
    copy_reply(
        &mut day.store.lock().unwrap(),
        "s1",
        &round.turn,
        &mixed_form(),
    )
    .unwrap();
    let claimed = json!({"said": "Keep everything in memory, I said so."});
    let mut picked = item("you", "Q6", "(a) in the store, per session", &["core"]);
    picked["you"] = claimed;
    day.ruling(json!([
        picked,
        item("you", "Q7", "Which writer extracts them?", &["core"]),
        item("you", "Q8", "Should a reply be typed or pasted?", &["core"]),
        item("you", "4", "Yes, last.", &["window"]),
    ]));
    let outputs = day.turn_with_files(MIXED_REPLY, &[], &[], "Noted.");
    day.pass(outputs);

    assert_eq!(day.ruled_out_calls(), 1, "the answering turn is distilled");
    let asked = &day.distilled.lock().unwrap()[0];
    assert_eq!(asked.round.as_ref().map(|r| &r.turn), Some(&round.turn));
    let sides: Vec<_> = (day.notes().into_iter())
        .map(|n| (n.source, n.you, n.agent_quote))
        .collect();
    let own = "Keep \"rounds.json\", it's 'fine'.\nNo second file.";
    assert_eq!(
        sides,
        [
            (
                "Q6".to_string(),
                Some(You::Picked {
                    picked: "Memory".into(),
                    round: "Q6".into(),
                    raw: None
                }),
                Some("(a) in the store, per session".to_string())
            ),
            (
                "Q7".into(),
                Some(You::Said { said: own.into() }),
                Some("Which writer extracts them?".into())
            ),
            (
                "4".into(),
                Some(You::Agreed {
                    agreed: "4".into(),
                    raw: None
                }),
                Some("Yes, last.".into())
            ),
        ]
    );
}

/// Spec #1134, checks 5 and 6: `replaces` rewrites the stored note in place (same id, its old text as `was`, a dismissal
/// cleared), an unknown id stores a new note, and a quote the session already has is skipped, a dismissed note's too.
#[test]
fn a_flip_rewrites_its_note_in_place_and_a_repeated_quote_is_skipped() {
    let first = "Separate processes share no counter, so that is out.";
    let second = "A shared file would lock the hooks.";
    let mut day = Day::new();
    day.ruling(json!([
        item("agent", "agent", first, &["core"]),
        item("agent", "agent", second, &["window"]),
    ]));
    let outputs = day.turn_with_files(RULING, &[], &[], &format!("{} {second}", reasoned()));
    day.pass(outputs);
    let [flipped, kept] = <[RuledOutNote; 2]>::try_from(day.notes()).unwrap();
    day.store
        .lock()
        .unwrap()
        .dismiss_note(&flipped.id, Some(5))
        .unwrap();
    day.store
        .lock()
        .unwrap()
        .dismiss_note(&kept.id, Some(6))
        .unwrap();

    let (now, other) = (
        "We use a sequence number after all.",
        "Polling the log is too slow.",
    );
    let mut flip = item("agent", "agent", now, &["core"]);
    flip["text"] = json!("Ruled out going without a sequence number: order is lost.");
    flip["replaces"] = json!(flipped.id);
    let mut unknown = item("agent", "agent", other, &["shell"]);
    unknown["replaces"] = json!("s1@0#9");
    day.ruling(json!([
        item("agent", "agent", second, &["core"]),
        flip,
        unknown
    ]));
    let reply = format!("{now} {other} {second} {}", "word ".repeat(150));
    let outputs = day.turn_with_files("Go on.", &[], &[], &reply);
    day.pass(outputs);

    let notes = day.notes();
    assert_eq!(notes.len(), 3, "{notes:#?}");
    assert_eq!(notes[0].id, flipped.id);
    assert_eq!(
        notes[0].text,
        "Ruled out going without a sequence number: order is lost."
    );
    assert_eq!(notes[0].quote, now);
    assert_eq!(notes[0].was.as_deref(), Some("Ruled out a path: a reason."));
    assert_eq!(notes[0].dismissed_at, None);
    assert_eq!(notes[0].turn, day.last_turn());
    assert_eq!(
        notes[1],
        RuledOutNote {
            dismissed_at: Some(6),
            ..kept
        },
        "the repeated quote left it as it was"
    );
    assert_eq!(
        (notes[2].quote.as_str(), notes[2].was.as_deref()),
        (other, None)
    );
    assert_ne!(notes[2].id, flipped.id);
}

/// A worker's report, handed back to the session that delegated to it.
const REPORT: &str = "[Subagent hand-back] The report follows:\n  Ruled out a shared helper: the two callers differ.";

/// A transcript line as Claude Code writes it: a `kind` line with `content`, meta when `meta`.
fn transcript_line(kind: &str, content: Value, meta: bool) -> String {
    json!({"type": kind, "isSidechain": false, "isMeta": meta, "message": {"role": kind, "content": content},
        // After every event: the day's clock is the real one.
        "timestamp": "2100-01-01T00:00:00.000Z"})
        .to_string()
        + "\n"
}

/// Daniel's prompt, a worker spawned, its hand-back in the transcript and the turn it woke, which replies briefly.
fn woken_by_a_hand_back(day: &mut Day) {
    let path = day.data.join("transcript.jsonl");
    let text = |t: &str| json!([{ "type": "text", "text": t }]);
    let message = format!(
        "Another Claude session sent a message:\n<agent-message from=\"w1\">\n{REPORT}\n</agent-message>"
    );
    let lines = [
        transcript_line("user", json!("Implement #378"), false),
        transcript_line("assistant", text("Spawning a worker."), false),
        transcript_line("user", json!(message), true),
        transcript_line("assistant", text("Read it."), false),
    ];
    fs::write(&path, lines.concat()).unwrap();
    day.transcript = Some(path);
    let mut spawn = spawn_child("w1", "Implement #378", false);
    spawn["prompt_id"] = json!("p1");
    day.take(
        "UserPromptSubmit",
        json!({ "prompt": "Implement #378", "prompt_id": "p1" }),
    );
    day.take("PostToolUse", spawn);
    day.take(
        "Stop",
        json!({ "last_assistant_message": "Spawning a worker.", "prompt_id": "p1" }),
    );
    day.take(
        "UserPromptSubmit",
        json!({ "prompt": message, "prompt_id": "p2" }),
    );
    let read =
        json!({"tool_name": "Read", "tool_input": {}, "tool_use_id": "r1", "prompt_id": "p2"});
    day.take("PreToolUse", read);
    day.core.lock().unwrap().follow_transcripts(|_| {});
    day.take(
        "Stop",
        json!({ "last_assistant_message": "Read it.", "prompt_id": "p2" }),
    );
}

/// A plan Daniel sent back from the card during a turn that replies briefly.
fn plan_sent_back(day: &mut Day) {
    let id = json!("p1");
    let plan = json!({"tool_name": "ExitPlanMode", "tool_input": {"plan": "# Add a second state machine for agy"},
        "prompt_id": id});
    day.take(
        "UserPromptSubmit",
        json!({ "prompt": "Plan the agy support", "prompt_id": id }),
    );
    let mut pre = plan.clone();
    pre["tool_use_id"] = json!("toolu_plan");
    day.take("PreToolUse", pre);
    day.take("PermissionRequest", plan.clone());
    let mut answer = plan;
    answer["studio_asked_by"] = json!("PermissionRequest");
    answer["studio_answer"] = json!({"decision": "deny", "message": SENT_BACK});
    day.take("StudioAnswer", answer);
    day.take(
        "Stop",
        json!({ "last_assistant_message": "Revising.", "prompt_id": id }),
    );
}

/// What Daniel wrote when he sent the plan back.
const SENT_BACK: &str = "No second state machine: the turn rules would drift.";

/// A case of `the_ruled_out_call_runs_only_on_turns_its_gate_passes`.
struct GateCase {
    case: &'static str,
    run: fn(&mut Day),
    /// The call's input, or `None` when no call runs.
    asked: Option<fn(&RuledOutRequest)>,
}

/// Spec #1134, "When the call runs": with summaries on, a turn that gets a summary, a turn a subagent's hand-back woke (its report
/// in the call's input, read as the agent's, with no prompt of Daniel's) and a turn that answered a decision (in the input) make
/// the call; summaries off make none, even for a wanted reply, and so does a short turn that changed nothing, or an agent whose
/// transcript is not read. A turn already distilled is not due again, so a run over its session makes no second call.
#[test]
fn the_ruled_out_call_runs_only_on_turns_its_gate_passes() {
    let rows = [
        GateCase {
            case: "a wanted reply",
            run: explain,
            asked: Some(|asked| assert_eq!(asked.prompt.as_deref(), Some("Explain the build"))),
        },
        GateCase {
            case: "summaries off, a wanted reply",
            run: |day| {
                day.writing.summaries_on(false);
                explain(day);
            },
            asked: None,
        },
        GateCase {
            case: "a short reply that changed nothing",
            run: |day| {
                let outputs = day.turn_with_files("Hi", &[], &[], "Hello.");
                day.pass(outputs);
            },
            asked: None,
        },
        GateCase {
            case: "a Codex session's wanted reply",
            run: |day| {
                day.agent = Some("codex");
                explain(day);
            },
            asked: None,
        },
        GateCase {
            case: "a turn already distilled, distilled again as a run would",
            run: distilled_again,
            asked: Some(|asked| assert_eq!(asked.prompt.as_deref(), Some("Explain the build"))),
        },
        GateCase {
            case: "a turn another run distilled while its call ran",
            run: distilled_meanwhile,
            asked: Some(|asked| assert_eq!(asked.prompt.as_deref(), Some(RULING))),
        },
        GateCase {
            case: "a turn a hand-back woke",
            run: woken_by_a_hand_back,
            asked: Some(|asked| {
                assert_eq!(asked.handback.as_deref(), Some(REPORT));
                assert_eq!(
                    asked.prompt, None,
                    "a wake-up's turn has no prompt of Daniel's"
                );
            }),
        },
        GateCase {
            case: "a turn a hand-back woke, then a wake-up with none, its line not read yet",
            run: woken_twice,
            asked: Some(|asked| assert_eq!(asked.handback.as_deref(), Some(REPORT))),
        },
        GateCase {
            case: "a turn that answered a decision",
            run: plan_sent_back,
            asked: Some(|asked| {
                let messages: Vec<_> = asked
                    .decisions
                    .iter()
                    .map(|d| d.message.as_deref())
                    .collect();
                assert_eq!(messages, [Some(SENT_BACK)]);
            }),
        },
    ];
    for row in rows {
        let case = row.case;
        let mut day = Day::outside_git();
        (row.run)(&mut day);
        let distilled = day.distilled.lock().unwrap().clone();
        assert_eq!(distilled.len(), usize::from(row.asked.is_some()), "{case}");
        if let (Some(check), [asked]) = (row.asked, distilled.as_slice()) {
            check(asked);
        }
    }
}

/// A wanted reply's turn distilled at its end, then due and distilled again as a run would ask: not due, unless from scratch.
fn distilled_again(day: &mut Day) {
    let outputs = day.turn_with_files("Explain the build", &[], &[], &long_reply());
    let request = outputs.iter().find_map(|o| match o {
        Output::Summary(request) => Some(request.clone()),
        _ => None,
    });
    let request = request.expect("a summary request");
    assert!(day.writing.ruled_out_due(&mut request.clone(), false));
    day.pass(outputs);
    assert!(!day.writing.ruled_out_due(&mut request.clone(), false));
    assert!(
        day.writing.ruled_out_due(&mut request.clone(), true),
        "due again from scratch"
    );
    assert_eq!(day.writing.distil(request), None);
}

/// A turn whose ruled-out call ran while another distil of it, a run's, saved: this call's notes are dropped.
fn distilled_meanwhile(day: &mut Day) {
    let quote = "Separate processes share no counter, so that is out.";
    day.ruling(json!([item("agent", "agent", quote, &["core"])]));
    let (core, store) = (day.core.clone(), day.store.clone());
    *day.meanwhile.lock().unwrap() = Some(Box::new(move || {
        let turns = core.lock().unwrap().session("s1").unwrap().turns.clone();
        let id = turns.last().and_then(|t| t.id.clone()).unwrap();
        (store.lock().unwrap())
            .update_ruled_out("s1", "proj", |entry| entry.distilled.push(id))
            .unwrap();
    }));
    let outputs = day.turn_with_files(RULING, &[], &[], &reasoned());
    day.pass(outputs);
    assert_eq!(day.notes(), [], "the second distil's notes are dropped");
}

/// `woken_by_a_hand_back`, then a wake-up with no hand-back whose transcript line is not read by its end.
fn woken_twice(day: &mut Day) {
    woken_by_a_hand_back(day);
    let wake_up =
        "<task-notification><task-id>w1</task-id><status>completed</status></task-notification>";
    day.take(
        "UserPromptSubmit",
        json!({ "prompt": wake_up, "prompt_id": "p3" }),
    );
    day.take(
        "Stop",
        json!({ "last_assistant_message": "Done.", "prompt_id": "p3" }),
    );
}

/// Daniel asks to have the build explained, and the reply is long.
fn explain(day: &mut Day) {
    let outputs = day.turn_with_files("Explain the build", &[], &[], &long_reply());
    day.pass(outputs);
}

/// Forgets session `s1` in `store`, as a deletion for good does.
fn forget(store: &Mutex<CardStore>) {
    let ids = BTreeSet::from(["s1".to_string()]);
    store
        .lock()
        .unwrap()
        .forget(&ids, &BTreeSet::new())
        .unwrap();
}

impl Day {
    /// What the store holds of session `s1`.
    fn held(&self) -> Vec<&'static str> {
        let store = self.store.lock().unwrap();
        let summaries = store.summaries().iter();
        let held = [
            (
                "summary",
                summaries.into_iter().any(|s| s.request.session_id == "s1"),
            ),
            ("brief", store.brief("s1").is_some()),
            ("round", !store.rounds("s1").is_empty()),
            ("ruled-out", store.ruled_out().contains_key("s1")),
        ];
        drop(store);
        (held.into_iter())
            .filter_map(|(what, held)| held.then_some(what))
            .collect()
    }

    /// What the shell was told: a list to send, a name or a round.
    fn notices(&self) -> Vec<String> {
        let told = ["list", "name of", "round of"];
        let events = self.events().into_iter();
        events
            .filter(|e| told.iter().any(|t| e.starts_with(t)))
            .collect()
    }
}

/// A case of `a_result_of_a_session_deleted_for_good_is_dropped`.
struct Late {
    /// The writer call that runs.
    call: &'static str,
    /// A turn of `s1`, one of whose requests is queued.
    queue: fn(&mut Day),
}

/// The one request of `outputs` that `pick` takes, queued on `day`.
fn queued(day: &Day, outputs: Vec<Output>, pick: fn(&Output) -> bool) {
    let output = outputs.into_iter().find(pick).expect("the request");
    match output {
        Output::Card(request) => day.writing.brief(request),
        Output::Summary(request) => day.writing.summary(request),
        Output::Name(request) => day.writing.name(request),
        Output::Round(request) => day.writing.round(request),
        _ => panic!("no job"),
    }
}

fn queue_summary(day: &mut Day) {
    let outputs = day.turn_asking("Add one file", &[("a.rs", 3)], &long_reply());
    queued(day, outputs, |o| matches!(o, Output::Summary(_)));
}

fn late_cases() -> Vec<Late> {
    vec![
        Late {
            call: "summarize",
            queue: queue_summary,
        },
        Late {
            call: "design",
            queue: |day| {
                day.why.store(true, Ordering::SeqCst);
                queue_summary(day);
            },
        },
        Late {
            call: "ruled_out",
            queue: queue_summary,
        },
        Late {
            call: "goal",
            queue: |day| {
                let outputs = day.turn_asking("Add one file", &[("a.rs", 3)], "Done.");
                queued(day, outputs, |o| matches!(o, Output::Card(_)));
            },
        },
        Late {
            call: "name",
            queue: |day| {
                let prompt = json!({ "prompt": "Fix the build" });
                let outputs = day.event("UserPromptSubmit", prompt);
                queued(day, outputs, |o| matches!(o, Output::Name(_)));
            },
        },
        Late {
            call: "round",
            queue: |day| {
                *day.round.lock().unwrap() = Some(Ok(asking_round()));
                let outputs = day.turn_with_files("/grilling #931", &[], &[], ASKING);
                queued(day, outputs, |o| matches!(o, Output::Round(_)));
            },
        },
    ]
}

/// Spec #1521, decision 9, "Late results": a summary, a name, a round, a brief and a ruled-out note that finish after
/// their session was deleted for good write nothing and give no notice. The session is deleted while the writer runs,
/// or while the job still waits, its id already that of a session that came back.
#[test]
fn a_result_of_a_session_deleted_for_good_is_dropped() {
    for case in late_cases() {
        for while_writing in [true, false] {
            let at = format!("{}, while writing: {while_writing}", case.call);
            let mut day = Day::new();
            (case.queue)(&mut day);
            if while_writing {
                let store = day.store.clone();
                let step: Box<dyn FnOnce() + Send> = Box::new(move || forget(&store));
                *day.during.lock().unwrap() = Some((case.call, step));
            } else {
                forget(&day.store);
            }
            day.writing.run_queued();

            assert!(day.during.lock().unwrap().is_none(), "{at}: the writer ran");
            assert_eq!(day.held(), Vec::<&str>::new(), "{at}");
            assert_eq!(day.notices(), Vec::<String>::new(), "{at}");
        }
    }
}

/// A turn that waits for Daniel is written when he opens it. Deleted for good while the writer runs, before he opens it, or before
/// its job has it wait, its opening gives nothing, not an error, and only the first asks the writer.
#[test]
fn a_waiting_summary_of_a_session_deleted_for_good_is_dropped() {
    for (deleted, calls) in [("while writing", 1), ("while it waits", 0), ("queued", 0)] {
        let mut day = Day::new();
        day.writing.settings(SummarySetup::default(), true);
        let outputs = day.turn_asking("Add one file", &[("a.rs", 10)], &long_reply());
        let id = card_id(&outputs);
        queued(&day, outputs, |o| matches!(o, Output::Summary(_)));
        if deleted != "queued" {
            day.writing.run_queued();
        }
        day.events.lock().unwrap().clear();
        let store = day.store.clone();
        if deleted == "while writing" {
            let step: Box<dyn FnOnce() + Send> = Box::new(move || forget(&store));
            *day.during.lock().unwrap() = Some(("summarize", step));
        } else {
            forget(&store);
        }
        let opened = day.writing.opened(&id);
        day.writing.run_queued();

        assert!(matches!(opened, Ok(None)), "{deleted}: {opened:?}");
        assert_eq!(day.summaries.load(Ordering::SeqCst), calls, "{deleted}");
        assert!(!day.writing.busy("s1"), "{deleted}");
        assert_eq!(day.held(), Vec::<&str>::new(), "{deleted}");
        assert_eq!(day.notices(), Vec::<String>::new(), "{deleted}");
    }
}

/// Nothing is to come of a session once it is deleted for good (#1540), so one that comes back under its id can be stored again:
/// not the summary that waited for Daniel, nor the round of a turn whose request was still on its way.
#[test]
fn a_session_deleted_for_good_has_nothing_to_come() {
    let mut day = Day::new();
    on_open(&mut day);
    day.writing.run_queued();
    let outputs = day.turn_with_files("/grilling #931", &[], &[], ASKING);
    assert!(day.writing.busy("s1"));

    let ids = BTreeSet::from(["s1".to_string()]);
    let erasure = studio_core::Erasure {
        ids: ids.clone(),
        at: u64::MAX,
    };
    day.core.lock().unwrap().erase(&erasure);
    forget(&day.store);
    day.writing.forget(&ids);
    queued(&day, outputs, |o| matches!(o, Output::Round(_)));
    assert_eq!(day.held(), Vec::<&str>::new());
    day.writing.run_queued();

    assert!(!day.writing.busy("s1"));
    assert_eq!(day.held(), Vec::<&str>::new());
}

/// Its jobs that wait on its queue go too, and the running one ends the queue.
#[test]
fn the_queue_of_a_session_deleted_for_good_ends_with_its_running_job() {
    let mut day = Day::new();
    day.event("UserPromptSubmit", json!({ "prompt": "Fix the build" }));
    let events = Events::default();
    let writer = Arc::new(slow(&events));
    let threaded = TurnWriting::new(
        day.core.clone(),
        day.store.clone(),
        writer,
        day.recorder.clone(),
    );
    for prompt in ["one", "two"] {
        threaded.name(NameRequest {
            session_id: "s1".into(),
            prompt: prompt.into(),
            response: None,
            cwd: String::new(),
        });
    }
    let wait = |until: &dyn Fn() -> bool| {
        (0..1000).any(|_| {
            thread::sleep(Duration::from_millis(2));
            until()
        })
    };
    assert!(wait(&|| !events.lock().unwrap().is_empty()));
    threaded.forget(&BTreeSet::from(["s1".to_string()]));

    assert!(wait(&|| threaded.queues() == 0));
    assert_eq!(*events.lock().unwrap(), ["start one", "end one"]);
}

/// A session that comes back under its id after it was deleted for good is written as any other.
#[test]
fn a_session_that_came_back_after_its_deletion_is_written_again() {
    let mut day = Day::new();
    forget(&day.store);
    queue_summary(&mut day);
    day.writing.run_queued();

    assert!(day.held().contains(&"summary"), "{:?}", day.held());
}

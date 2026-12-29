//! The app's state, the module list and the re-exports of the functions behind its commands, with no Tauri in them
//! (danielrispler/plotkeeper#321, spec #319 "The server"). The `plotkeeper` server holds one [`App`] and answers each
//! command with the function that carries its name ([`learning`], [`session_view`] and the modules below), over HTTP (`api`).
//!
//! The core state, the card store, the risk notes, the card writer, the turn writing and the notices are the [`App`]'s. The
//! settings are read and written here ([`settings`]), and so are the PR lookups ([`prs`], [`refresh_landed`]) and the PR briefs
//! ([`pr_briefs`]). What reaches the page leaves through [`Events`], which holds the web server's [`Sink`]; the read loop is [`follow`].
//! Workbench-only commands (terminals, projects, worktrees, skills, usage, restart) stay in the shell.

use axum::body::Bytes;
use std::{
    collections::HashMap,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use studio_core::{Notifications, Session, Studio, TaskFacts, TaskQuery};
use studio_understanding::{
    CardStore, ClaudeWriter, Clearing, Core, Effects, FakeWriter, FormAnswers, OpenItem, Removed,
    RiskNotes, RiskView, Round, RoundStatus, Row, SessionCards, StoredSummary, SummarySetup,
    TurnWriting, Writer, WriterKind, add_up, answer_by_form, copy_reply, hunk_view, live_roots,
    log_removed, millis, open_items, turn_hunk, write_agent_summary,
};

pub mod answer;
pub mod api;
pub mod asks;
pub mod back_a_law;
pub mod ci_laws;
pub mod erase;
pub mod fog;
pub mod gate_versions;
pub mod history;
pub mod hook_check;
pub mod hook_copies;
pub mod install;
mod json_file;
pub mod law_answer;
pub mod law_draft;
pub mod learning;
pub mod lock;
pub mod map;
pub mod map_diff;
pub mod map_draft;
pub mod map_drift;
pub mod map_edits;
pub mod map_import;
pub mod map_review;
pub mod map_scan;
pub mod map_setup;
pub mod map_share;
pub mod micro_worlds;
pub mod migrate;
pub mod open_url;
pub mod part_catch_ups;
pub mod part_lines;
pub mod personal_map;
pub mod plan;
pub mod pr_briefs;
pub mod pr_to_try;
pub mod pre_flight;
pub mod projects;
pub mod prs;
pub mod ratify;
mod read_loop;
mod records;
pub mod ruled_out;
mod run_copy;
pub mod run_cost;
pub mod run_fingerprint;
pub mod runner;
pub mod saved_diffs;
pub mod session_files;
pub mod session_view;
pub mod settings;
pub mod staleness;
pub mod statusline;
pub mod stop_rules;
pub(crate) mod story_bar;
pub mod switchboard;
pub mod web;
pub mod week;

pub use erase::{
    erase_facts, erase_session, folders_with_refs, forget_deletion, retry_deletion,
    unfinished_deletions,
};
pub use learning::*;
pub use read_loop::{Follower, Notice, ServerEffects, follow, tell, uptime};
pub use session_files::SessionFiles;
pub use session_view::*;

/// The card store, which the log thread adds to and the pane records guesses in.
pub type Cards = Arc<Mutex<CardStore>>;

/// The risk notes of blocked commands (danielrispler/plotkeeper#298), in a store of their own beside the card store, which the
/// window's card read joins to the decision history. Since the blocked-command card went (#572) nothing asks for new ones.
pub type Notes = Arc<Mutex<RiskNotes>>;

/// The notices not shown yet, which the log thread and the card writer's threads add to.
pub type Notices = Mutex<Notifications>;

/// What the read loop and the state send out, and what they ask of the window or page they serve. The Tauri shell is one
/// implementation (the window's events and focus); the web server is another.
pub trait Sink: Send + Sync {
    /// Sends event `name` with `payload` to the window or the page.
    fn emit(&self, name: &str, payload: serde_json::Value);
    /// Sends event `name` with the array of `rows`, each the JSON text of one item. The web server sends them as they are and never
    /// joins them: the session list is megabytes, and the allocator keeps the memory of each such text after it is freed (#1718).
    fn emit_rows(&self, name: &str, rows: &[Bytes]) {
        let item = |row: &Bytes| -> serde_json::Value {
            serde_json::from_slice(row).expect("a row is JSON")
        };
        let items = rows.iter().map(item);
        self.emit(name, items.collect());
    }
    /// Whether Daniel is looking at the window or page now: the "seen" and notice rules read it through the loop.
    fn focused(&self) -> bool;
    /// The log's replay at start is done, and the first list is sent.
    fn replayed(&self);
}

/// Where what the state announces goes: a [`Sink`], which the shell sets. Nothing is sent until it is set, and an unset sink
/// is never focused.
#[derive(Default)]
pub struct Events(OnceLock<Arc<dyn Sink>>);

impl Events {
    /// Sets where events go; the first call wins.
    pub fn set(&self, sink: Arc<dyn Sink>) {
        // Set once; a later set keeps the first value, which is the same.
        self.0.set(sink).ok();
    }

    /// Sends event `name` with `payload`, or drops it while nothing is set.
    pub fn emit(&self, name: &str, payload: serde_json::Value) {
        if let Some(sink) = self.0.get() {
            sink.emit(name, payload);
        }
    }

    /// [`Events::emit`] for the array of `rows` ([`Sink::emit_rows`]).
    pub fn emit_rows(&self, name: &str, rows: &[Bytes]) {
        if let Some(sink) = self.0.get() {
            sink.emit_rows(name, rows);
        }
    }

    pub fn focused(&self) -> bool {
        self.0.get().is_some_and(|sink| sink.focused())
    }

    pub fn replayed(&self) {
        if let Some(sink) = self.0.get() {
            sink.replayed();
        }
    }
}

/// Everything the process owns that the commands read and change. Its locked state is reached through
/// its accessors (`core`, `cards`, `notes` and the rest); a holder of several takes them in one order,
/// core, then cards, then notes (`core_and_cards`, `core_cards_and_notes`). The notices are the exception:
/// their due check takes the core's lock under theirs, and nothing takes the notices' under the core's. The session files
/// come before all of them.
pub struct App {
    core: Core,
    cards: Cards,
    notes: Notes,
    session_files: Mutex<SessionFiles>,
    /// The event log, beside which the data is.
    log: PathBuf,
    /// Held while a saved state is written: the start's save, on a thread of its own, may still hold a session that is deleted for
    /// good meanwhile, which is cut out of those on the disk (`erase.rs`). It is held for seconds, so it comes before the session
    /// files and the core, and the read loop never takes it.
    saved_state: Mutex<()>,
    /// Whether the start's replay read the log to its end: before that, a session may have gone on in lines not read yet.
    replayed: AtomicBool,
    /// What the work a deletion leaves to a thread goes by (`erase.rs`, #1541).
    refs: erase::RefsWork,
    /// The card writer: `claude -p` or `agy`, as `summaries.writer` says, or the fake when `PLOTKEEPER_CARD_WRITER=fake`, for checks that must not run `claude -p`.
    pub writer: Writer,
    pub writing: TurnWriting,
    notices: Notices,
    pub fetches: Arc<map::Fetches>,
    /// The Map view's free check (`map::FreeChecks`, #1102): the checkout files each project's last check listed.
    pub free_checks: map::FreeChecks,
    /// The check of what landed on each project's default branch (`map::LandedChecks`, spec #1683).
    pub landed: Arc<map::LandedChecks>,
    week: week::Cache,
    pub ci: Arc<ci_laws::CiCache>,
    /// The PRs found for each project's branches (`prs.rs`) and the PR briefs written for the ready ones (`pr_briefs.rs`).
    pub prs: prs::Prs,
    pub briefs: pr_briefs::PrBriefs,
    /// The part catch-ups being written and the ones that failed (`part_catch_ups.rs`).
    pub catch_ups: part_catch_ups::BothCatchUps,
    /// The saved project list (`projects.rs`), beside the log.
    pub projects: projects::Projects,
    /// The deletion of the saved diffs, and the answers to its question (`saved_diffs.rs`), beside the log.
    pub clean_up: saved_diffs::CleanUp,
    watching: Mutex<answer::Watching>,
    pub events: Arc<Events>,
    /// The notice the card writer last raised and not yet cleared, for a page opened after it (danielrispler/plotkeeper#328).
    writer_notice: Mutex<Option<String>>,
    /// The notice naming the store files that did not parse at open and were moved aside, kept for the start's life, so a page
    /// opened after it shows it (#908, "Corrupt store").
    store_notice: Option<String>,
    /// The Windows hook check fills this before the first wiring answer. Ready with no block on other platforms.
    pub hook_block: OnceLock<Option<String>>,
    /// Whether summaries are written: off until a writer passes Test for a user who arrived with none (spec #320).
    pub summaries_on: AtomicBool,
    /// The list changed outside the read loop since it last sent it: a PR was found, the writer changed a row's line, or
    /// Daniel marked a session unseen or the page saw it.
    pub list_changed: AtomicBool,
    /// Where the API-key writers' keys are kept: the OS's store at start (`with_keys`, `settings::os_keys`), memory before; and the writers whose
    /// key is set, all the page learns of them.
    pub keys: Arc<dyn settings::ApiKeys>,
    key_set: Mutex<Vec<WriterKind>>,
    /// The background runs (`runner.rs`): their queues, their processes and their outcomes.
    pub runner: Arc<runner::Runner>,
    /// The micro-worlds (`micro_worlds.rs`): built by background runs, checked on the host and kept per project.
    pub worlds: Arc<micro_worlds::MicroWorlds>,
    /// Back a law (`back_a_law.rs`): its runs' proofs and the patches kept.
    pub laws: Arc<back_a_law::LawRuns>,
    /// The map text reviews (`map_review.rs`): their runs and the verdicts kept per PR.
    pub reviews: Arc<map_review::MapReviews>,
    /// First map's Map drafts (`map_draft.rs`): their writers and reviewers, and what they gave, kept per project.
    pub drafts: Arc<map_draft::MapDrafts>,
    pub law_drafts: Arc<law_draft::LawDrafts>,
    /// Plan detection (`plan.rs`, spec #1056): reads alongside the background runs and on Detect again.
    pub plan: Arc<plan::Detector>,
    /// The map items each landed commit changed (`ratify::changes_of`).
    changes: ratify::ChangesCache,
    /// Each project's part births (`staleness::births`).
    births: staleness::Births,
    /// Where the switchboard finds the programs it starts, and the platform it runs on (`switchboard.rs`).
    pub switchboard: switchboard::Switchboard,
    /// The issue titles asked of `gh` (`pre_flight::issue_title`), for Context mode and the rail's issue link.
    pub issue_titles: pre_flight::IssueTitles,
}

impl App {
    /// The core, locked.
    pub fn core(&self) -> MutexGuard<'_, Studio> {
        self.core.lock().unwrap()
    }

    /// The card store, locked.
    pub fn cards(&self) -> MutexGuard<'_, CardStore> {
        self.cards.lock().unwrap()
    }

    /// The files of the sessions that left memory, locked: before the core, never while it is held.
    pub fn session_files(&self) -> MutexGuard<'_, SessionFiles> {
        self.session_files.lock().unwrap()
    }

    /// The risk notes, locked.
    pub fn notes(&self) -> MutexGuard<'_, RiskNotes> {
        self.notes.lock().unwrap()
    }

    /// The core, then the card store, locked in that order.
    pub fn core_and_cards(&self) -> (MutexGuard<'_, Studio>, MutexGuard<'_, CardStore>) {
        let core = self.core();
        (core, self.cards())
    }

    /// The core, the card store and the risk notes, locked in that order.
    pub fn core_cards_and_notes(
        &self,
    ) -> (
        MutexGuard<'_, Studio>,
        MutexGuard<'_, CardStore>,
        MutexGuard<'_, RiskNotes>,
    ) {
        let (core, cards) = self.core_and_cards();
        (core, cards, self.notes())
    }

    /// The notices not shown yet, locked.
    pub fn notices(&self) -> MutexGuard<'_, Notifications> {
        self.notices.lock().unwrap()
    }

    /// What the page watches of the answer files, locked.
    pub fn watching(&self) -> MutexGuard<'_, answer::Watching> {
        self.watching.lock().unwrap()
    }

    /// The card writer's last notice not yet cleared, locked.
    pub fn writer_notice(&self) -> MutexGuard<'_, Option<String>> {
        self.writer_notice.lock().unwrap()
    }

    /// The notice naming the store files moved aside at open, for a page opened after it (#908, "Corrupt store").
    pub fn store_notice(&self) -> Option<String> {
        self.store_notice.clone()
    }

    /// The writers whose API key is set, locked.
    pub fn key_set(&self) -> MutexGuard<'_, Vec<WriterKind>> {
        self.key_set.lock().unwrap()
    }

    /// The state over the event log `log`: the card store and the risk notes beside it, the worktree roots a launch before
    /// saved and the card writer, whose availability notices go to `writer_notices`. `effects` is what turn writing asks of the
    /// shell.
    pub fn open(
        log: &Path,
        effects: Arc<dyn Effects>,
        writer_notices: mpsc::Sender<Option<String>>,
    ) -> io::Result<App> {
        LazyLock::force(&STARTED);
        // The store sits beside the log, in the studio's data directory.
        let cards: Cards = Arc::new(Mutex::new(CardStore::open_beside(log)?));
        let notes: Notes = Arc::new(Mutex::new(RiskNotes::open_beside(log)?));
        let fake = std::env::var("PLOTKEEPER_CARD_WRITER").as_deref() == Ok("fake");
        let writer: Writer = if fake {
            Arc::new(FakeWriter)
        } else {
            let writer = ClaudeWriter::beside(log)?;
            let writer_notices = Mutex::new(writer_notices);
            Arc::new(writer.on_availability(move |notice| {
                // The receiver may have gone, and then no one waits for this.
                writer_notices.lock().unwrap().send(notice).ok();
            }))
        };
        let app = Self::open_with(log, cards, notes, writer, effects)?;
        // The checks' fake writer keeps its key in memory, so no check reads the OS's key store.
        Ok(if fake {
            app
        } else {
            app.with_keys(settings::os_keys())
        })
    }

    /// The state with the API-key writers' keys kept in `keys`: the writer is given each key set there.
    pub fn with_keys(mut self, keys: Arc<dyn settings::ApiKeys>) -> Self {
        let mut set = Vec::new();
        for kind in WriterKind::ALL.into_iter().filter(|kind| kind.http()) {
            let key = keys.get(kind);
            if key.is_some() {
                set.push(kind);
            }
            self.writer.use_key(kind, key);
        }
        self.key_set = Mutex::new(set);
        self.keys = keys;
        self
    }

    /// The state over `log` with the stores and the writer given, so a test can hold the writer.
    pub fn open_with(
        log: &Path,
        cards: Cards,
        notes: Notes,
        writer: Writer,
        effects: Arc<dyn Effects>,
    ) -> io::Result<App> {
        // The PR briefs' writer is the one `prBriefs.writer` names, whatever `summaries.writer` says, and never the fake of the
        // checks. When its program is missing only a short brief, made by code, is stored, and the page says what briefs need (#634, #1774).
        // The first-run journey's `claude` is itself a fake, which keeps each call in its inbox, so there it stays the writer.
        let journey = std::env::var_os("PLOTKEEPER_JOURNEY_INBOX").is_some();
        let briefs = match std::env::var("PLOTKEEPER_CARD_WRITER").as_deref() {
            Ok("fake") if !journey => None,
            _ => ClaudeWriter::beside(log).ok(),
        }
        .map_or_else(
            || pr_briefs::PrBriefs::new(None),
            |programs| pr_briefs::PrBriefs::of(Arc::new(programs)),
        );
        let mut studio = Studio::with_roots(studio_understanding::worktree_root);
        studio.know_roots(saved_roots(log));
        if let Some(folder) = codex_sessions() {
            studio.set_codex_sessions(folder);
        }
        let core: Core = Arc::new(Mutex::new(studio));
        let writing = TurnWriting::new(core.clone(), cards.clone(), writer.clone(), effects);
        let events: Arc<Events> = Arc::default();
        // A run that starts or ends draws its project's map again, as a brief that lands does.
        let runner = runner::Runner::new(runner::Config::beside(log));
        let data = log.parent().unwrap_or(Path::new(""));
        let worlds = micro_worlds::MicroWorlds::new(
            data.join("micro-worlds"),
            data.join("settings.json"),
            &runner,
        );
        let map_landed = || {
            let told = events.clone();
            move |project: &str| told.emit("map-landed", project.into())
        };
        worlds.on_change(map_landed());
        let drafts = map_draft::MapDrafts::new(map_draft::Config::in_data(data), &runner);
        let reviews = drafts.law_drafts.reviews.clone();
        reviews.on_change(map_landed());
        let told = events.clone();
        // A run that ends may be a micro-world's, which is checked then, or a map text review's, whose answer is read then.
        let building = Arc::downgrade(&worlds);
        let reviewing = Arc::downgrade(&reviews);
        runner.on_change(move |project| {
            told.emit("map-landed", project.into());
            if let Some(worlds) = building.upgrade() {
                worlds.runs_changed(project);
            }
            if let Some(reviews) = reviewing.upgrade() {
                reviews.runs_changed(project);
            }
        });
        drafts.on_change(map_landed());
        let law_drafts = drafts.law_drafts.clone();
        law_drafts.changed.set(map_landed());
        let laws = back_a_law::LawRuns::new(runner.clone(), back_a_law::Config::beside(log));
        laws.on_change(map_landed());
        // A part catch-up is read as it is written (#1229), and a write that moves on to its next call draws its stage on the
        // waiting card (#450).
        let catch_ups = part_catch_ups::BothCatchUps::emitting(events.clone());
        let store_notice = moved_notice(cards.lock().unwrap().moved_aside());
        let projects = projects::Projects::beside(log);
        // A list an earlier build saved holds the folders its sessions started in (#659); a failed write leaves it as it was.
        if let Err(error) = projects.tidy() {
            log::warn!("the saved project list was not tidied: {error}");
        }
        let app = App {
            core,
            cards,
            notes,
            session_files: Mutex::new(SessionFiles::open(data.join("sessions"))),
            log: log.to_owned(),
            saved_state: Mutex::new(()),
            replayed: AtomicBool::new(false),
            refs: erase::RefsWork::default(),
            writer,
            writing,
            notices: Notices::default(),
            fetches: Arc::default(),
            week: week::Cache::new(log),
            free_checks: map::FreeChecks::default(),
            landed: Arc::default(),
            ci: Arc::new(ci_laws::load_cache()),
            prs: prs::Prs::default(),
            briefs,
            catch_ups,
            projects,
            clean_up: saved_diffs::CleanUp::beside(log),
            watching: Mutex::default(),
            events,
            writer_notice: Mutex::new(None),
            store_notice,
            hook_block: OnceLock::from(None),
            summaries_on: AtomicBool::new(true),
            list_changed: AtomicBool::new(false),
            keys: Arc::new(settings::MemoryKeys::default()),
            key_set: Mutex::new(Vec::new()),
            // Made after every other module, so it is told of a run's end last: a run one joins then keeps its pair open.
            plan: plan::Detector::watching(data, &runner),
            runner,
            worlds,
            laws,
            reviews,
            drafts,
            law_drafts,
            changes: ratify::ChangesCache::at(data.join(ratify::CHANGES_FILE)),
            births: staleness::Births::at(data.join(staleness::BIRTHS_FILE)),
            switchboard: switchboard::Switchboard::here(),
            issue_titles: pre_flight::IssueTitles::default(),
        };
        // Before anything reads the state, moves a session to its file or writes the index.
        erase::finish_left(&app);
        Ok(app)
    }

    /// The list changed outside the read loop: it sends it on its next pass.
    pub fn list_changed(&self) {
        self.list_changed.store(true, Ordering::Release);
    }
}

/// The notice line's words for the store files moved aside at open (`CardStore::moved_aside`), logged as a warning, `None` when
/// there are none.
fn moved_notice(moved: &[PathBuf]) -> Option<String> {
    let kept: Vec<String> = moved
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    let notice = match &kept[..] {
        [] => None,
        [one] => Some(format!(
            "plotkeeper could not read a store file and started with it empty. It is kept as {one}: to restore it, stop plotkeeper, mend it and take `.unreadable-<ms>` out of its name."
        )),
        many => Some(format!(
            "plotkeeper could not read {} store files and started with them empty. They are kept as {}: to restore one, stop plotkeeper, mend it and take `.unreadable-<ms>` out of its name.",
            many.len(),
            many.join(", ")
        )),
    };
    notice.inspect(|notice| log::warn!("{notice}"))
}

// What the card writer's code reports, and how it is logged.

/// What of a line from the writers' code may reach the Studio log: the line up to the first quote mark, so a reply's
/// words never do, whether quoted after a colon or inside a parse error (`invalid type: string "<reply>"`).
pub fn scrubbed(line: &str) -> &str {
    line.split('"')
        .next()
        .unwrap_or(line)
        .trim_end_matches([':', ' '])
}

/// Whether a line from the writers' code reports lost data (a save that failed), not a degraded step. Every such line of
/// the `understanding` crate starts `save `; a test reads their sources to keep it so.
pub fn lost_data(line: &str) -> bool {
    line.starts_with("save ")
}

/// What reaches the log: warnings and errors, and nothing of the HTTP client's, whose debug lines quote a request's headers,
/// an API key among them (spec #320, "API-key writers"), whatever level is asked for.
pub fn logged(metadata: &log::Metadata) -> bool {
    metadata.level() <= log::Level::Warn && !metadata.target().starts_with("ureq")
}

/// The target of the lines the page itself logs (`/api/log`).
pub(crate) const PAGE_TARGET: &str = "studio_server::page";

/// The operation that lost data marks its error here, independently of the wording.
pub(crate) const SAVE_TARGET: &str = "studio_server::save";

/// plotkeeper's logger: what is [`logged`] goes to stderr, with its level and target, and an error also to the page as a
/// `server-error` event with its message and whether a save failed. An error logged while no page listens is only on stderr.
pub struct Logger(Events);

/// The one [`Logger`], which `plotkeeper` installs at start.
pub static LOGGER: Logger = Logger(Events(OnceLock::new()));

impl Logger {
    /// Sets the page the errors also go to; the first call wins.
    pub fn send_errors_to(&self, sink: Arc<dyn Sink>) {
        self.0.set(sink);
    }
}

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        logged(metadata)
    }
    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        // Keep the originating module in stderr even when the target marks a failed save.
        let save = record.target() == SAVE_TARGET;
        let target = if save {
            record.module_path().unwrap_or(record.target())
        } else {
            record.target()
        };
        // A stderr that cannot be written (a closed pipe, a gone terminal) loses the line: `eprintln!` would panic, and
        // with `exit_on_panic` that would stop plotkeeper, or abort it when the hook's own line panicked again.
        writeln!(
            io::stderr().lock(),
            "[{}][{}] {}",
            record.level(),
            target,
            record.args()
        )
        .ok();
        // The page shows its own errors when it logs them, so they are not sent back to it.
        if record.level() == log::Level::Error && record.target() != PAGE_TARGET {
            let message = record.args().to_string();
            self.0.emit(
                "server-error",
                serde_json::json!({ "message": message, "save": save }),
            );
        }
    }
    fn flush(&self) {}
}

/// Makes a panic on any thread stop plotkeeper (spec danielrispler/plotkeeper#548): the hook logs the thread, the place
/// and the message as an error, then calls `exit` with a non-zero code. The binary passes `std::process::exit`, so no
/// thread goes on with a poisoned lock or without the read loop; a restart is safe, as the state is rebuilt from the
/// event log. A hook and not `panic = "abort"`, so a test that expects a panic still unwinds.
pub fn exit_on_panic(exit: impl Fn(i32) + Send + Sync + 'static) {
    std::panic::set_hook(Box::new(move |info| {
        let thread = thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let place = info.location().map_or("an unknown place".to_string(), |l| {
            format!("{}:{}:{}", l.file(), l.line(), l.column())
        });
        let message = info.payload_as_str().unwrap_or("no message");
        log::error!("thread '{name}' panicked at {place}: {message}; plotkeeper stops");
        exit(PANIC_EXIT);
    }));
}

/// The exit code of a plotkeeper that panicked, the one Rust's own runtime uses.
const PANIC_EXIT: i32 = 101;

/// Logs a line from the writers' code: an error when it lost data, a warning otherwise.
pub fn report(line: String) {
    let line = scrubbed(&line);
    if lost_data(line) {
        log::error!(target: SAVE_TARGET, "{line}");
    } else {
        log::warn!("{line}");
    }
}

/// Logs a card store change that could not be saved; it stays in memory until the next save.
pub fn unsaved(saved: io::Result<()>) {
    if let Err(e) = saved {
        log::error!(target: SAVE_TARGET, "save the card store: {e}");
    }
}

/// The warning for an oversized turn, which the understanding layer hands its callers, goes to the Studio log.
pub fn warn_log(warning: String) {
    log::warn!("{warning}");
}

/// Sends each notice the card writer raises (or clears, as `None`) to the page as `writer-notice`, on a thread of its own that
/// ends with the sender. The log keeps only that one arrived or cleared: the notice is the writer's own words.
pub fn forward_writer_notices(app: &Arc<App>, notices: mpsc::Receiver<Option<String>>) {
    let app = app.clone();
    thread::spawn(move || {
        for notice in notices {
            log::warn!(
                "card writer notice {}",
                if notice.is_some() { "shown" } else { "cleared" }
            );
            *app.writer_notice() = notice.clone();
            app.events.emit("writer-notice", serde_json::json!(notice));
        }
    });
}

/// What the page asks at start (#527): plotkeeper's package version, for the "Updated to X.Y.Z" toast after an update, and which
/// start of plotkeeper it is (#909), which a tab reads again when its stream reopens, to tell a restart from a drop.
#[derive(serde::Serialize)]
pub struct About {
    pub version: String,
    /// The start's id: when this process started, in Unix ms, so each start has its own.
    pub start: u64,
}

/// When this process started, in Unix ms: set by the first [`App::open`], or the first ask before it.
static STARTED: LazyLock<u64> = LazyLock::new(millis);

pub fn about() -> About {
    About {
        version: env!("CARGO_PKG_VERSION").into(),
        start: *STARTED,
    }
}

/// The current installation record and the hook refusal found by this start.
#[derive(serde::Serialize)]
pub struct Wired {
    pub wired: bool,
    pub blocked: Option<String>,
    pub agents: Vec<install::ConnectedAgent>,
}

pub fn wired(app: &App) -> Wired {
    let blocked = app.hook_block.wait().clone();
    let (wired, agents) = std::env::home_dir()
        .map(|home| install::wiring(&home))
        .unwrap_or_default();
    Wired {
        wired,
        blocked,
        agents,
    }
}

// The event log and what is kept beside it.

/// The worktree roots file beside the event log `log` (danielrispler/plotkeeper#132).
pub fn roots_file(log: &Path) -> PathBuf {
    log.with_file_name("roots.json")
}

/// The worktree root of each folder a launch before looked up, none when there is no file or it
/// does not read.
// shortcut: a root is kept for good, so a folder looked up before its own worktree existed keeps its
// parent's root; check the saved ones with `git` if a session ever shows under the wrong worktree.
pub fn saved_roots(log: &Path) -> HashMap<String, String> {
    let saved = std::fs::read(roots_file(log)).ok();
    let saved: HashMap<String, String> = saved
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    // An entry that maps a removed worktree's folder to another root is dropped, and the file
    // saved without it (danielrispler/plotkeeper#205).
    let live = live_roots(saved.clone());
    if live.len() != saved.len() {
        save_roots(log, &live);
    }
    live
}

/// Takes the state a launch before saved, when its day file of the log `log` is there to its position, and returns
/// the position to read the log on from: `None` when there is no such state, and the log is read in full
/// (danielrispler/plotkeeper#134, spec #1072).
pub fn resume(studio: &Mutex<Studio>, log: &Path) -> Option<studio_core::Position> {
    let saved = std::fs::read(studio_hook::state_file(log)).ok()?;
    let file_len = |file: &str| std::fs::metadata(log.join(file)).ok().map(|m| m.len());
    let mut studio = studio.lock().unwrap();
    let at = studio.resume(&saved, file_len)?;
    #[cfg(windows)]
    if let Some(first) = studio
        // Hidden sessions too: the process check watches them (#1523).
        .live_keys()
        .iter()
        .filter_map(|id| studio.session(id))
        .filter(|s| s.pid.is_some())
        .map(|s| s.agent.started_at)
        .min()
    {
        // Only the timestamp of the current pid needs the cached prefix. Keep the cached sessions,
        // including those whose day files the prune already removed.
        use std::io::{BufRead, BufReader, Read};
        let first_day = studio_workbench::clock::utc_date(first);
        for file in studio_hook::day_files(log).unwrap_or_default() {
            let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let last = name == at.file;
            if !last && name < first_day.as_str() {
                continue;
            }
            let limit = if last { at.offset } else { u64::MAX };
            if let Ok(file) = std::fs::File::open(file) {
                for line in BufReader::new(file.take(limit))
                    .split(b'\n')
                    .map_while(Result::ok)
                {
                    let line = String::from_utf8_lossy(&line);
                    if line.contains("\"studio_pid\"") {
                        studio.replay_pid(&line);
                    }
                }
            }
            if last {
                break;
            }
        }
    }
    drop(studio);
    Some(at)
}

/// Renames the saved state beside the log `log`, when there is one, to `studio-state.format-<n>.<unix ms>.json`, `<n>`
/// from its header or `unknown` and the time `now` or the first after it with no file already there: that file may be the
/// only copy of its sessions (#1522).
pub(crate) fn set_state_aside(log: &Path, now: u64) -> io::Result<()> {
    use std::io::Read;
    let state = studio_hook::state_file(log);
    if !state.try_exists()? {
        return Ok(());
    }
    let mut head = Vec::new();
    // A state that can't be read is kept too, as `unknown`.
    let read = std::fs::File::open(&state).and_then(|file| file.take(64).read_to_end(&mut head));
    let head = String::from_utf8_lossy(&head);
    let format = (head.strip_prefix("studio-state "))
        .and_then(|rest| rest.split_once('\n')?.0.parse::<u32>().ok())
        .filter(|_| read.is_ok())
        .map_or("unknown".to_owned(), |n| n.to_string());
    let mut ms = now;
    let aside = loop {
        let aside = state.with_file_name(format!("studio-state.format-{format}.{ms}.json"));
        if !aside.try_exists()? {
            break aside;
        }
        ms += 1;
    };
    std::fs::rename(&state, &aside)?;
    log::info!("the saved state is kept as {}", aside.display());
    Ok(())
}

/// Keeps the replayed state beside the log, through a new file that takes the old one's place. Returns whether it did.
pub fn save_state(log: &Path, state: &[u8]) -> bool {
    let saved = studio_workbench::write_atomic(&studio_hook::state_file(log), state);
    if let Err(e) = &saved {
        log::error!(target: SAVE_TARGET, "keep the replayed state: {e}");
    }
    saved.is_ok()
}

/// The folder Codex keeps its session files in: `sessions` in `$CODEX_HOME`, `~/.codex` by default. Nothing here looks into it.
fn codex_sessions() -> Option<PathBuf> {
    let set = std::env::var_os("CODEX_HOME").filter(|home| !home.is_empty());
    let home = set.map(PathBuf::from);
    let home = home.or_else(|| Some(std::env::home_dir()?.join(".codex")));
    Some(home?.join("sessions"))
}

/// Keeps `roots` beside the log, through a new file that takes the old one's place.
pub fn save_roots(log: &Path, roots: &HashMap<String, String>) {
    let written = serde_json::to_vec(roots).map_err(io::Error::from);
    let saved = written.and_then(|bytes| studio_workbench::write_atomic(&roots_file(log), &bytes));
    if let Err(e) = saved {
        log::error!(target: SAVE_TARGET, "keep the worktree roots: {e}");
    }
}

/// Appends `lines` to the event log in one write under the lock the hook takes, so they never
/// interleave with a hook's line.
pub fn append(lines: &[serde_json::Value]) -> Result<(), String> {
    let home = std::env::home_dir().ok_or("no home directory")?;
    append_to(&studio_hook::event_log(&home), lines)
}

/// Appends `lines` to the event log `log`, its day file the lock's holder picks, under the log's lock, `events.lock`.
pub fn append_to(log: &Path, lines: &[serde_json::Value]) -> Result<(), String> {
    write_to(log, lines).map(drop).map_err(|e| e.to_string())
}

/// `append_to`, and returns the log, still locked, for a caller that syncs it.
fn write_to(log: &Path, lines: &[serde_json::Value]) -> io::Result<studio_hook::Locked> {
    let locked = studio_hook::locked(log, Duration::from_secs(60))?;
    let mut log = locked.ok_or_else(|| io::Error::other("the event log stayed locked"))?;
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    log.write_all(text.as_bytes())?;
    Ok(log)
}

// The pull requests and the landed tasks, looked up with `gh`.

/// The longest a lookup at GitHub may take.
const GH_LIMIT: Duration = Duration::from_secs(30);

/// The `state` of the pull request or issue that `gh <args>` shows, run in `cwd`: `MERGED`, `CLOSED`
/// and the like; `None` when `gh` fails, is missing or is offline.
fn gh_state(gh: &str, cwd: &str, args: &[&str]) -> Option<String> {
    let mut gh = studio_workbench::run::gh_at(gh, Path::new(cwd));
    gh.args(args).args(["--json", "state", "--jq", ".state"]);
    let output = studio_workbench::run::run_until(&mut gh, GH_LIMIT).ok()?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// What git and GitHub say about `task`, for **Landed**; every fact that cannot be found is false.
fn lookup_task(gh: &str, task: &TaskQuery) -> TaskFacts {
    let safe = studio_workbench::losses(Path::new(&task.path))
        .is_ok_and(|l| l.uncommitted.is_empty() && l.unpushed.is_empty());
    let merged = task.branch.as_deref().is_some_and(|branch| {
        gh_state(gh, &task.path, &["pr", "view", branch]).as_deref() == Some("MERGED")
    });
    let issue_closed = task.issue.is_some_and(|n| {
        gh_state(gh, &task.path, &["issue", "view", &n.to_string()]).as_deref() == Some("CLOSED")
    });
    TaskFacts {
        safe,
        merged,
        issue_closed,
    }
}

/// Looks up each task of the list, or only the one that holds `session`, on its own thread so the
/// read loop never waits on the network. Asked at a turn's end, at an unhide (#1536), at the window's focus and on the
/// palette's refresh, never on a timer.
pub fn refresh_landed(app: &Arc<App>, session: Option<String>) {
    let app = app.clone();
    thread::spawn(move || {
        let tasks = {
            let mut studio = app.core();
            studio.forget_gone_tasks();
            let mut tasks = studio.task_queries();
            if let Some(session) = session {
                let path = studio.task_of(&session);
                tasks.retain(|t| Some(&t.path) == path.as_ref());
            }
            drop(studio);
            tasks
        };
        let gh = studio_workbench::gh_path();
        for task in tasks {
            // A removed worktree has no facts.
            let facts = Path::new(&task.path)
                .exists()
                .then(|| lookup_task(gh, &task));
            let (before, changed) = {
                let mut studio = app.core();
                let before = studio.task_facts_at(&task.path);
                (before, studio.set_task_facts(&task.path, facts))
            };
            if map::became_merged(before, facts) {
                map::merged(&app.fetches, &app.ci, &app.events, &task.path);
            }
            if changed {
                app.list_changed();
            }
        }
    });
}

/// The window gained focus, or Daniel chose the palette's refresh: ask about every task again.
pub fn refresh_landed_tasks(app: &Arc<App>) {
    prs::ask_later(app, prs::Trigger::Focus, None);
    refresh_landed(app, None);
}

// The Map view's commands, over `map` and what it keeps.

/// The Map view's payload for `project`: see [`map::map_state`].
pub fn map_state(app: &Arc<App>, project: String, fetch: bool) -> Result<map::MapState, String> {
    map::map_state(project, fetch, app)
}

/// Start-up registration (spec #753, "Projects"): adds the project of `folder`, the one a `plotkeeper` started in, and sends the
/// open pages the saved list; returns the project, as [`projects::Projects::register`] does. A first start calls it in process, a
/// second through the API with the running server's token. The folder must be absolute: a relative one would be looked up from the
/// server's own.
pub fn register_folder(app: &App, folder: &str) -> Result<Option<String>, String> {
    if !Path::new(folder).is_absolute() {
        return Err(format!("{folder:?} is not an absolute folder"));
    }
    let project = app.projects.register(folder)?;
    let projects = app.projects.list();
    app.events
        .emit("projects", serde_json::to_value(&projects).unwrap());
    Ok(project)
}

/// The project header's quiet dot: see [`map::map_marks`].
/// Rounds (spec #967, "Rounds and replies"): session `session`'s, oldest first, with their statuses and answers, for the
/// planning view and "Decided so far".
pub fn rounds(app: &App, session: &str) -> Vec<Round> {
    app.cards().rounds(session).to_vec()
}

/// The reply the form's answers `form` make for round `turn` of session `session`, which the page holds before any
/// click, so Send and Copy & Jump send the same bytes.
pub fn round_reply(
    app: &App,
    session: &str,
    turn: &str,
    form: &FormAnswers,
) -> Result<String, String> {
    let round = (app.cards().rounds(session).iter())
        .find(|r| r.turn == turn)
        .cloned();
    round.ok_or("No such round")?.reply(form)
}

/// The prompt that asks the agent for its recommendation on question `question` of round `turn` of session `session`
/// (#1054), which the page holds before its click, so Send and Copy & Jump send the same bytes.
pub fn round_follow_up(
    app: &App,
    session: &str,
    turn: &str,
    question: usize,
) -> Result<String, String> {
    let round = (app.cards().rounds(session).iter())
        .find(|r| r.turn == turn)
        .cloned();
    round.ok_or("No such round")?.follow_up(question)
}

/// The page copied the reply `form` makes for open round `turn` of session `session`: kept, so the prompt Daniel pastes
/// it into records the form's answers. Returns the reply.
pub fn round_copied(
    app: &App,
    session: &str,
    turn: &str,
    form: &FormAnswers,
) -> Result<String, String> {
    copy_reply(&mut app.cards(), session, turn, form)
}

/// Sends the reply `form` makes for open round `turn` of session `session` with the switchboard's `send`, and records
/// the round answered by the form once it succeeds; a failed send leaves it open.
///
/// The reply is kept as copied while it is sent, so a sent prompt read before the send returns records the form's
/// answers too; when the send fails, what was copied before is put back, unless a copy made while it waited replaced it.
pub fn round_send(
    app: &App,
    session: String,
    turn: &str,
    form: &FormAnswers,
) -> Result<(), String> {
    let before = (app.cards().rounds(&session).iter())
        .find(|r| r.turn == turn)
        .cloned();
    let reply = copy_reply(&mut app.cards(), &session, turn, form)?;
    match switchboard::send(app, session.clone(), &reply) {
        Ok(()) => answer_by_form(&mut app.cards(), &session, turn, form),
        Err(e) => {
            if let Some(before) = before {
                unsaved(put_back(&mut app.cards(), before, &reply, form));
            }
            Err(e)
        }
    }
}

/// Puts back what round `before` had copied, a failed send's round, while it is still open and still holds what the send
/// copied, `reply` from `form`: a copy made in the meantime stays.
fn put_back(
    cards: &mut CardStore,
    before: Round,
    reply: &str,
    form: &FormAnswers,
) -> io::Result<()> {
    let sent = (cards.rounds(&before.session_id).iter()).find(|r| {
        r.turn == before.turn
            && r.status == RoundStatus::Open
            && r.copied.as_deref() == Some(reply)
            && r.copied_form.as_ref() == Some(form)
    });
    match sent.cloned() {
        Some(mut round) => {
            round.copied = before.copied;
            round.copied_form = before.copied_form;
            cards.put_round(round)
        }
        None => Ok(()),
    }
}

pub fn map_marks(app: &App, projects: Vec<String>) -> Result<Vec<map::Mark>, String> {
    map::map_marks(projects, &app.ci, &app.prs)
}

#[cfg(test)]
#[path = "../tests/isolated_home/mod.rs"]
mod isolated_home;
#[cfg(test)]
mod tests;

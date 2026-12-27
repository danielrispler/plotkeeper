//! The commands and lookups the server answers about briefs, by project.

use super::{
    BriefView, BriefWriters, BusyGuard, ChangedFile, Chosen, Did, ExplainUsage, GitReading, Opened,
    PastOffer, PastReason, PastState, PrPanel, Reading, Writing, chapter_titles, chapters_read,
    end_lookup, is_story, lit_parts, on_lookup, on_open, on_open_since, since_read, since_view,
    view_of,
};
use crate::App;
use crate::prs::Ready;
use crate::runner::Kind;
use crate::settings::{PrConsent, explains_alone, pr_consent};
use serde::Serialize;
use std::{path::Path, sync::Arc};
use studio_understanding::{
    CallError, WriterKind,
    pr_brief::{
        BriefStore, BriefWriter, CommitOnly, PrMeta, PrSource, StoredBrief, fetch_meta, gather,
    },
};

/// The numbers of the ready PRs a brief is waiting for: the brief is stored and Daniel has not read all of it at the PR's current
/// head. A brief read to its end stops counting for the project header's dot and the rail's row (its tray row stays, to read again), and a push
/// after the reading counts it again.
pub fn waiting_numbers(
    store: &BriefStore,
    ready: &[Ready],
    user: Option<&crate::map::UserState>,
) -> Vec<u64> {
    ready
        .iter()
        .filter(|pr| store.latest(pr.number).is_some())
        .filter(|pr| !user.is_some_and(|u| crate::fog::fully_read_at(u, pr.number, &pr.head)))
        .map(|pr| pr.number)
        .collect()
}

/// Daniel's read of `project`'s briefs, as the lookups and opens meet a new head; `None` without a state file.
fn reading_of(project: &str) -> Option<GitReading> {
    Some(GitReading {
        project: project.to_string(),
        file: crate::map::state_file().ok()?,
        reference: crate::map::default_ref(Path::new(project)).map(|(r, _)| r),
        gh: studio_workbench::gh_path().to_string(),
    })
}

fn user_of(project: &str) -> Option<crate::map::UserState> {
    crate::map::state_file()
        .ok()
        .map(|file| crate::map::read_user(&file, project))
}

/// Whether a brief waits for one of `project`'s ready PRs: the project header's quiet dot lights for it.
pub fn any_waiting(project: &str, ready: &[Ready]) -> bool {
    store_of(project)
        .is_some_and(|store| !waiting_numbers(&store, ready, user_of(project).as_ref()).is_empty())
}

/// The ready PRs of `project`, a session's project folder, that a brief waits for, for the rail's row in the session of one of them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Waiting {
    pub project: String,
    pub numbers: Vec<u64>,
}

pub fn briefs_waiting(app: &App, project: String) -> Option<Waiting> {
    let ready = app.prs.ready(&project);
    let user = user_of(&project);
    let numbers = store_of(&project).map(|s| waiting_numbers(&s, &ready, user.as_ref()))?;
    Some(Waiting { project, numbers })
}

/// `project`'s own path under the data folder's `kind` folder: its path with each character but a letter or digit made `_`.
pub(crate) fn project_path(kind: &str, project: &str) -> Option<std::path::PathBuf> {
    let home = std::env::home_dir()?;
    let name: String = project
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    Some(studio_hook::data_dir(&home).join(kind).join(name))
}

/// A project's briefs live in a folder of their own, since PR numbers repeat across repositories.
pub(crate) fn store_of(project: &str) -> Option<BriefStore> {
    BriefStore::open(&project_path("pr-briefs-by-project", project)?).ok()
}

/// When PR head `head` was committed, in Unix milliseconds, when it is in `project`'s repository.
fn head_time_ms(project: &str, head: &str) -> Option<u64> {
    let at = crate::map::git(Path::new(project), &["show", "-s", "--format=%ct", head]).ok()?;
    Some(at.trim().parse::<u64>().ok()? * 1000)
}

/// What the writer reads for PR `number` at its head, gathered with `gh` and `git` in `project`.
fn source_of(project: &str, number: u64) -> Result<PrSource, String> {
    let repo = Path::new(project);
    let meta = fetch_meta(repo, number)?;
    crate::pre_flight::note_closing(project, &meta);
    let trusted = crate::prs::by_own_login(repo, number);
    crate::prs::have_head(repo, number, &meta.head)?;
    let mut source = gathered(project, meta, trusted)?;
    if let Ok(file) = crate::map::state_file() {
        source.tier_overrides = crate::map::read_user(&file, project).tiers;
    }
    source.earlier_decisions = store_of(project)
        .and_then(|s| s.latest(number))
        .map(|b| b.brief.decisions)
        .unwrap_or_default();
    Ok(source)
}

/// What `git` gives of `meta`'s PR in `project`, from its merge base with the default branch to its head: the diff and map facts
/// (`gather`), what the head says of its map (`ratify::head_check`, `trusted` when the PR is by Daniel's own login), and what its Map
/// diff marks (`map_diff::counts`), which a PR that fogs nothing gets a short brief from (#644).
pub(super) fn gathered(project: &str, meta: PrMeta, trusted: bool) -> Result<PrSource, String> {
    let repo = Path::new(project);
    let base = crate::map::branch_base(repo, &meta.head)?;
    let head = meta.head.clone();
    // A repository that never committed a map still gets a brief: the map read from the checkout or a pending PR places it, and
    // the gather gives it no map diff (#753, "PR briefs while the map is not committed").
    let passed = crate::map::uncommitted_map(repo);
    let mut source = gather(repo, &base, &head, meta, passed.as_deref())?;
    check_source(repo, &base, &mut source, trusted);
    Ok(source)
}

fn check_source(repo: &Path, base: &str, source: &mut PrSource, trusted: bool) {
    let head = &source.meta.head;
    // Read from the head when the brief is written, never live in Ratify (#499, #641).
    let check = crate::ratify::head_check(repo, base, head, trusted);
    source.link_evidence = check.link_evidence;
    source.map_problems = check.map_problems;
    source.loosenings = check.loosenings;
    if source.loosenings.iter().any(|l| !l.owners.is_empty()) {
        source.loosening_base_map = crate::ratify::map_at(repo, base)
            .text()
            .and_then(|text| serde_json::from_str(text).ok());
    }
    source.map_counts = crate::map_diff::counts(repo, base, head);
}

/// Whether a brief of `pr`'s head is stored and not stale, and is its story for a lookup that `writes` or not (`is_story`).
pub(super) fn has_fresh_brief(store: &BriefStore, pr: &Ready, writes: bool) -> bool {
    (store.get(pr.number, &pr.head)).is_some_and(|b| !b.stale && is_story(&b, writes))
}

/// Looks at each ready PR of `project` after a lookup of `prs.rs`: the first brief is written at once, a new head stales it. Each
/// PR goes on a thread of its own, since a write takes minutes; the Map view is told (`map-landed`) when a brief changed. At the
/// first lookup after start only the PRs `Startup` picks are written; the rest are written when opened. The threads are returned for a
/// test to wait on.
pub fn lookup_later(
    app: &Arc<App>,
    project: &str,
    ready: Vec<Ready>,
    seq: u64,
) -> Vec<std::thread::JoinHandle<()>> {
    let Some(store) = store_of(project) else {
        return vec![];
    };
    let mut startup = app.briefs.startup.lock().unwrap();
    let on = pr_consent(project) == PrConsent::On;
    let writes = on && app.briefs.writes();
    let allowed = startup.allowed(
        project,
        app.prs.listed(project),
        &ready,
        &|pr| head_time_ms(project, &pr.head),
        studio_understanding::millis(),
        crate::settings::brief_backfill().window_ms,
        &|pr| has_fresh_brief(&store, pr, writes),
    );
    app.briefs
        .leave_first(&mut startup, project, &app.prs.open(project));
    drop(startup);
    // Carrying a read over needs no writer, so a project that is not "on" does it for the PRs the start leaves too.
    let looked_at = |pr: &Ready| {
        allowed.contains(&pr.number)
            || !on && store.latest(pr.number).is_some_and(|brief| !brief.short)
    };
    // A new head cancels the map text review of an older one; `seq`, the lookup's order, keeps a late older lookup from moving it back.
    for pr in &ready {
        app.reviews.head_now(project, pr.number, &pr.head, seq);
    }
    let mut looking = vec![];
    for pr in ready.into_iter().filter(looked_at) {
        let (app, project) = (app.clone(), project.to_string());
        looking.push(std::thread::spawn(move || {
            let briefs = &app.briefs;
            // Without a writer a PR that changes the map but fogs nothing still gets its short brief and its head's map check, and a
            // read is still carried over. So does one of a project that is not "on" (#1486), read now, so a change takes effect with
            // no restart (#1206).
            let (chosen, reviews) = briefs.alone(&project);
            let still = || briefs.still(&project, pr.number, chosen.as_ref());
            let Some(store) = store_of(&project) else {
                return;
            };
            let Some(claim) = briefs.claim(&project, pr.number, chosen.is_some()) else {
                return;
            };
            let seen = briefs.seen_of(&project);
            let reading = reading_of(&project);
            let with = writing(chosen.as_ref(), &store, reading.as_ref(), Some(&still));
            let did = on_lookup(
                &with,
                &seen,
                pr.number,
                &pr.head,
                || {
                    if chosen.is_some() {
                        // A write starts: the tray says so.
                        app.events
                            .emit("map-landed", serde_json::json!(project.clone()));
                    }
                    source_of(&project, pr.number)
                },
                |line| log::warn!("pr brief of #{}: {line}", pr.number),
            );
            end_lookup(
                claim,
                did,
                |press| open_again(&app, &project, pr.number, press),
                || {
                    app.events
                        .emit("map-landed", serde_json::json!(project.clone()));
                },
            );
            // A brief stored at this head may start its map text review; an "on" saved since this lookup began starts none (#1486).
            if reviews && matches!(did, Did::Wrote | Did::Carried) {
                app.reviews.brief_stored(&project, pr.number, &pr.head);
            }
        }));
    }
    looking
}

/// Who checks a map's text by itself here, of the settings' choice: none when its program is not installed or no review can run.
fn reviewer(app: &App) -> Option<WriterKind> {
    let reviews = app.runner.require_sandbox(Kind::MapReview).is_ok() && app.runner.harness_found();
    reviews.then(crate::settings::reviewer).flatten()
}

/// Who writes explanations, and who checks a map's text beside them (`PrBriefs::writers`).
pub fn brief_writers(app: &App) -> BriefWriters {
    app.briefs.writers(reviewer(app))
}

/// What a write of `chosen` works with, or one without a writer.
fn writing<'a>(
    chosen: Option<&'a Chosen>,
    store: &'a BriefStore,
    reading: Option<&'a GitReading>,
    still: Option<&'a dyn Fn() -> bool>,
) -> Writing<'a> {
    Writing {
        writer: chosen.map(|c| c.writer.as_ref() as &dyn BriefWriter),
        model: chosen.map_or("", |c| c.model.as_str()),
        store,
        reading: reading.map(|r| r as &dyn Reading),
        still,
    }
}

/// Opens PR `number` again after a write that did not do what an open or a `press` during it asked for.
fn open_again(app: &Arc<App>, project: &str, number: u64, press: Option<WriterKind>) {
    if let Err(why) = pr_brief(app, project.into(), number, true, press) {
        log::warn!("pr brief of #{number} asked for during another write: {why}");
    }
}

/// Saves `project`'s answer to "may its PRs be explained automatically?" (`settings::save_pr_briefs_auto`), a yes for the providers the
/// page `named`, and tells every page, whose map, tray and panel follow it. Returns the settings' new text.
pub fn set_pr_briefs_auto(
    app: &App,
    project: &str,
    expected: Option<String>,
    on: bool,
    named: &[WriterKind],
) -> Result<String, String> {
    let (yes, reviewer) = (on.then_some(named), reviewer(app));
    let text = app.briefs.save_answer(
        project,
        on,
        || app.prs.open(project),
        || crate::settings::save_pr_briefs_auto(expected, project, yes, reviewer),
    )?;
    app.events.emit("map-landed", serde_json::json!(project));
    Ok(text)
}

/// Opening a PR's brief from the tray: the stored one, or, when it is stale or not written, the write starts in the background and
/// the answer says it is being written. A merged PR's brief is read as stored. An open PR whose head has a "Since you read" story
/// (#497) opens it first, written first in the since case, unless `full` asks for the full brief.
///
/// Only a `press`, on a button whose words say what is sent, writes a brief of a project that is not "on" (spec #1485, "Opening is not
/// asking"): any other open gets the latest stored brief, stale or not, or none, and claims nothing.
pub fn pr_brief(
    app: &Arc<App>,
    project: String,
    number: u64,
    full: bool,
    press: Option<WriterKind>,
) -> Result<Option<Opened>, String> {
    let briefs = &app.briefs;
    let store = store_of(&project).ok_or("no data folder")?;
    let head = app
        .prs
        .ready(&project)
        .into_iter()
        .find(|r| r.number == number)
        .map(|r| r.head);
    let Some(head) = head else {
        return Ok(
            stored_view(&project, &store, number, false, None).map(|v| Opened::Brief(Box::new(v)))
        );
    };
    if !full && let Some((from, story)) = store.since(number, &head) {
        return Ok(Some(Opened::Brief(Box::new(since_view(from, story)))));
    }
    let chosen = briefs.chosen().ok();
    let open = |brief| Opened::Brief(Box::new(view_of(&project, &store, brief, true)));
    if let Some(stored) = store
        .get(number, &head)
        .filter(|b| !b.stale && is_story(b, chosen.is_some()))
    {
        return Ok(Some(open(stored)));
    }
    let asked = press.is_some()
        || match &chosen {
            Some(chosen) => explains_alone(&project, chosen.kind),
            // No model is asked then: the open may still store what needs no writer.
            None => pr_consent(&project) == PrConsent::On,
        };
    if !asked {
        return Ok(store.latest(number).map(open));
    }
    let chosen = for_press(chosen, press)?;
    // Without its writer a full brief cannot be rewritten, so the latest one opens; a short brief, made by code, is written as ever.
    if chosen.is_none()
        && let Some(latest) = store.latest(number).filter(|b| !b.short)
    {
        return Ok(Some(open(latest)));
    }
    let write = {
        let (app, project) = (app.clone(), project.clone());
        move |claim: BusyGuard| {
            let briefs = &app.briefs;
            let seen = briefs.seen_of(&project);
            let reading = reading_of(&project);
            let still = || briefs.still(&project, number, chosen.as_ref());
            let alone = press.is_none().then_some(&still as &dyn Fn() -> bool);
            let with = writing(chosen.as_ref(), &store, reading.as_ref(), alone);
            let log = |line: String| log::warn!("pr brief of #{number}: {line}");
            // In the since case the story is written, and opens; the full brief is written after it, under a claim of its own so
            // the tray stops saying the story is written, still asked for by this open. When the story fails, the full brief is
            // written instead.
            let mut claim = Some(claim);
            let story = (!full)
                .then(|| {
                    on_open_since(
                        &with,
                        &seen,
                        number,
                        &head,
                        || source_of(&project, number),
                        || {
                            let pressed = claim.take().and_then(BusyGuard::pressed);
                            app.events
                                .emit("map-landed", serde_json::json!(project.clone()));
                            // The full brief is a start of its own, so the answer is read again.
                            let press = press.or(pressed);
                            if press.is_some() || still() {
                                claim = briefs.claim_asked(&project, number, press);
                            }
                            claim.is_some()
                        },
                        log,
                    )
                })
                .flatten();
            // A failure is kept in `seen` (the tray row says so) and told to the log.
            if !matches!(story, Some(Ok(_))) {
                on_open(
                    &with,
                    &seen,
                    number,
                    &head,
                    || source_of(&project, number),
                    log,
                )
                .ok();
            }
            let pressed = claim.and_then(BusyGuard::pressed);
            app.events
                .emit("map-landed", serde_json::json!(project.clone()));
            // A press that came while this ran by itself is made again, unless its own writer has just failed.
            let failed = seen.lock().unwrap().has_failed(number, &head);
            let by = chosen.as_ref().map(|chosen| chosen.kind).filter(|_| failed);
            if press.is_none() && pressed.is_some() && pressed != by {
                open_again(&app, &project, number, pressed);
            }
            // A brief stored at this head may start its map text review.
            if store.get(number, &head).is_some() {
                app.reviews.brief_stored(&project, number, &head);
            }
        }
    };
    let opened = briefs.open_in_background(&project, number, press, write);
    // The tray says the brief is being written.
    app.events
        .emit("map-landed", serde_json::json!(project.clone()));
    Ok(Some(opened))
}

/// Read the specified landing's story or the brief written while open, even if stale.
/// The PR panel starts no write here and never gets a "Since you read" story.
pub fn pr_brief_stored(
    app: &App,
    project: String,
    number: u64,
    landed: Option<String>,
) -> Result<Option<BriefView>, String> {
    let store = store_of(&project).ok_or("no data folder")?;
    let open = app.prs.ready(&project).iter().any(|r| r.number == number);
    if let Some(commit) = &landed {
        crate::history::landed(Path::new(&project), number, commit)?;
    }
    Ok(stored_view(
        &project,
        &store,
        number,
        open,
        landed.as_deref(),
    ))
}

/// A landing's own story wins. Only the newest landing may inherit a brief
/// written while open, and only if no still-open PR owns that number.
pub(crate) fn stored_for(
    repo: &Path,
    store: &BriefStore,
    number: u64,
    open: bool,
    landed: Option<&str>,
) -> Option<StoredBrief> {
    if let Some(story) = landed.and_then(|commit| store.past(number, commit)) {
        return Some(story);
    }
    let brief = store.latest(number)?;
    if let Some(commit) = landed
        && (open || !crate::history::newest(repo, number, commit))
    {
        return None;
    }
    Some(brief)
}

/// `pr_brief_stored` with the store in hand; `open` while the PR is ready, which gives the view its stale-base line.
pub(super) fn stored_view(
    project: &str,
    store: &BriefStore,
    number: u64,
    open: bool,
    landed: Option<&str>,
) -> Option<BriefView> {
    let stored = stored_for(Path::new(project), store, number, open, landed)?;
    if landed == Some(stored.head.as_str()) {
        return Some(super::story_view(None, stored));
    }
    Some(view_of(project, store, stored, open && landed.is_none()))
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PastStart {
    Started,
    Stored,
    Writing,
    Refused { reason: PastReason },
}

/// Whether signing in to `gh` could give `story` the PR's description. GitHub has none for a PR it does not know here, or that is
/// another PR.
fn wants_gh(story: &StoredBrief) -> bool {
    matches!(
        story.partial_facts.commit_only,
        Some(CommitOnly::NoGh | CommitOnly::NoAccount)
    )
}

/// `chosen` for a write that `press` may have asked for: refused when the press named another writer.
fn for_press(chosen: Option<Chosen>, press: Option<WriterKind>) -> Result<Option<Chosen>, String> {
    let (Some(chosen), Some(named)) = (chosen.clone(), press) else {
        return Ok(chosen);
    };
    let chosen = chosen.named(named);
    (chosen.map(Some)).map_err(|needs| format!("Explaining a PR needs {needs}"))
}

/// Only an explicit request for a landing may start a past story.
pub fn write_past_story(
    app: &Arc<App>,
    project: String,
    number: u64,
    landed: String,
    named: WriterKind,
) -> Result<PastStart, String> {
    let landed = landed.to_ascii_lowercase();
    let repo = Path::new(&project);
    crate::history::landed(repo, number, &landed)?;
    let store = store_of(&project).ok_or("no data folder")?;
    let state = crate::map::state_file()?;
    if let Some(reason) = landed_reason(&app.briefs, &project, &landed)? {
        return Ok(PastStart::Refused { reason });
    }
    // Before `gh` is asked for the PR's text, which takes seconds in which the choice can change.
    let chosen = (app.briefs.chosen_as(named)).map_err(|needs| format!("Stories need {needs}"))?;
    let Some(claim) = app.briefs.claim_past(&project, &landed) else {
        return Ok(PastStart::Writing);
    };
    // Check under the claim, even if the page saw no story. Another tab may have finished one.
    let open = app.prs.ready(&project).iter().any(|r| r.number == number);
    // A short brief, which code wrote while the PR was open, is no story of it (`BriefStore::has_story`).
    let stored = stored_for(repo, &store, number, open, Some(&landed)).filter(|b| !b.short);
    let rewrite = stored.as_ref().is_some_and(wants_gh);
    if stored.is_some() && !rewrite {
        return Ok(PastStart::Stored);
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let changed = || app.events.emit("map-landed", serde_json::json!(project));
        changed();
        let result = write_claimed(
            &chosen,
            &project,
            &landed,
            Some(app.briefs.gh_path()),
            &store,
            Some(&state),
            PastWrite::Panel {
                rewrite,
                report: &|stage| {
                    claim.stage(stage);
                    changed();
                },
            },
        );
        if let Err(error) = result {
            log::warn!("past PR at {landed}: {error}");
            claim.failed(error.refused());
        } else {
            drop(claim);
        }
        changed();
    });
    Ok(PastStart::Started)
}

/// What the PR panel shows of PR `number` beyond its stored brief (spec #957), open or merged. It writes nothing and starts no writer.
pub fn pr_panel(
    app: &App,
    project: String,
    number: u64,
    landed: Option<String>,
) -> Result<PrPanel, String> {
    let landed = landed.map(|id| id.to_ascii_lowercase());
    let store = store_of(&project).ok_or("no data folder")?;
    let open = app
        .prs
        .ready(&project)
        .into_iter()
        .find(|r| r.number == number);
    if let Some(pr) = open.as_ref().filter(|_| landed.is_none()) {
        crate::prs::have_head(Path::new(&project), number, &pr.head)?;
    }
    let user = user_of(&project).unwrap_or_default();
    let mut panel = panel_of(
        Path::new(&project),
        &store,
        Some(&user),
        open.as_ref(),
        number,
        landed.as_deref(),
    )?;
    let (estimate, median_ms) = app
        .runner
        .past_story_estimate(&crate::settings::brief_choice());
    if panel.merged {
        // Read the claim before the story. A write that finished during the Git
        // reads must leave the panel either writing or stored, never ready again.
        let state = app.briefs.past_state(&project, &panel.head);
        let repo = Path::new(&project);
        let stored = stored_for(repo, &store, number, open.is_some(), Some(&panel.head));
        panel.brief_head = stored.as_ref().map(|brief| brief.head.clone());
        let reason = past_reason(&app.briefs, repo, &user, &panel.head, &panel.files)?;
        // A short brief stands for the story only of a PR that cannot be told.
        let told = (stored.as_ref()).is_some_and(|brief| !brief.short || reason.is_some());
        panel.past = Some(PastOffer {
            reason,
            state: state.unwrap_or(if told {
                PastState::Stored
            } else {
                PastState::Ready
            }),
            rewrite_with_gh: stored.as_ref().is_some_and(wants_gh),
            estimate,
            median_ms,
        });
    } else {
        panel.usage = Some(ExplainUsage {
            estimate,
            median_ms,
        });
    }
    Ok(panel)
}

/// Why the PR landed at `landed` can't be told: what mutes its button and refuses its write.
pub(crate) fn landed_reason(
    briefs: &super::PrBriefs,
    project: &str,
    landed: &str,
) -> Result<Option<PastReason>, String> {
    let repo = Path::new(project);
    let user = crate::map::read_user(&crate::map::state_file()?, project);
    let files = changed_files(repo, &crate::history::parent_of(repo, landed), landed)?;
    past_reason(briefs, repo, &user, landed, &files)
}

fn past_reason(
    briefs: &super::PrBriefs,
    repo: &Path,
    user: &crate::map::UserState,
    head: &str,
    files: &[ChangedFile],
) -> Result<Option<PastReason>, String> {
    if !briefs.writes() {
        return Ok(Some(PastReason::NoWriter));
    }
    let paths: Vec<_> = files.iter().map(|f| f.path.clone()).collect();
    if paths == [system_map::MAP_FILE] {
        return Ok(Some(PastReason::MapOnly));
    }
    let Some(today) = crate::map::read_team(repo).source else {
        return Ok(Some(PastReason::NoPart));
    };
    let map = system_map::parse_lenient(&today)?;
    let found = system_map::touched_for_map(&map, &paths);
    let changes_map = paths.iter().any(|p| p == system_map::MAP_FILE);
    if changes_map && found.parts.is_empty() && found.unowned.is_empty() {
        return Ok(Some(PastReason::MapOnly));
    }
    if found.parts.is_empty() {
        return Ok(Some(PastReason::NoPart));
    }
    if found.unowned.len() > found.parts.iter().map(|p| p.files.len()).sum::<usize>() {
        return Ok(Some(PastReason::Moved));
    }
    let diff = if changes_map {
        crate::map::git(
            repo,
            &[
                "diff",
                &crate::history::parent_of(repo, head),
                head,
                "--",
                system_map::MAP_FILE,
            ],
        )?
    } else {
        String::new()
    };
    let json: serde_json::Value = serde_json::from_str(&today).map_err(|e| e.to_string())?;
    let tracked = json["parts"].as_array().into_iter().flatten().any(|part| {
        let id = part["id"].as_str().unwrap_or_default();
        let tier = user
            .tiers
            .get(id)
            .map(String::as_str)
            .or(part["tier"].as_str())
            .unwrap_or_default();
        found.parts.iter().any(|p| p.id == id)
            && studio_understanding::pr_brief::tracks(tier, id, &diff)
    });
    Ok((!tracked).then_some(PastReason::Untracked))
}

/// `pr_panel` with the store, Daniel's state and the PR while it is ready in hand. A PR not ready is read at its landed commit on the
/// default branch; one that is neither is an error.
pub(super) fn panel_of(
    repo: &Path,
    store: &BriefStore,
    user: Option<&crate::map::UserState>,
    open: Option<&Ready>,
    number: u64,
    landed: Option<&str>,
) -> Result<PrPanel, String> {
    let ready = open.is_some();
    let open = open.filter(|_| landed.is_none());
    let (base, head) = match open {
        Some(pr) => (crate::map::branch_base(repo, &pr.head)?, pr.head.clone()),
        None => crate::map_diff::compared(repo, number, None, landed)
            .ok_or_else(|| format!("#{number} is neither open nor on the default branch"))?,
    };
    let (title, branch) = match open {
        Some(pr) => (pr.title.clone(), Some(pr.branch.clone())),
        None => (crate::history::landed(repo, number, &head)?.0, None),
    };
    let landing = open.is_none().then_some(head.as_str());
    let brief_head = stored_for(repo, store, number, ready, landing).map(|b| b.head);
    let chapters_read = match (open, user, brief_head.as_deref()) {
        (None, Some(user), Some(brief)) => {
            crate::fog::merged_chapters(&user.fog, number, &head, brief)
                .into_iter()
                .collect()
        }
        _ => chapters_read(user, number, brief_head.as_deref()),
    };
    let since_chapters = open
        .and_then(|pr| store.since(number, &pr.head))
        .map(|(_, story)| chapter_titles(&story.brief))
        .unwrap_or_default();
    Ok(PrPanel {
        number,
        title,
        merged: open.is_none(),
        past: None,
        usage: None,
        branch,
        brief_head,
        chapters_read,
        since_chapters,
        map_changes: crate::map_diff::counts(repo, &base, &head).map(|counts| counts.sentence()),
        files: changed_files(repo, &base, &head)?,
        head,
    })
}

/// Every file that differs from `base` to `head`, with its lines added and removed, uncapped.
fn changed_files(repo: &Path, base: &str, head: &str) -> Result<Vec<ChangedFile>, String> {
    let stat = crate::map::git(
        repo,
        &["diff", "--no-renames", "--numstat", "-z", base, head],
    )?;
    // `-z`: each file is `added<TAB>removed<TAB>path<NUL>`, the path as it is, and `-` for the lines of a binary file.
    Ok(stat
        .split('\0')
        .filter_map(|entry| {
            let mut fields = entry.splitn(3, '\t');
            let (added, removed, path) = (fields.next()?, fields.next()?, fields.next()?);
            Some(ChangedFile {
                path: path.to_string(),
                added: added.parse().ok(),
                removed: removed.parse().ok(),
            })
        })
        .collect())
}

/// Guard with a law's new law (#401): the PR briefs' writer, which has no tools, drafts one from PR `number`'s stored brief, on a part
/// it touched, for Daniel to confirm or edit. The PR's text goes only to that writer; the run gets what Daniel confirms.
pub fn guard_draft(
    app: &App,
    project: String,
    number: u64,
    landed: Option<String>,
    named: WriterKind,
) -> Result<crate::back_a_law::NewLaw, String> {
    let chosen =
        (app.briefs.chosen_as(named)).map_err(|needs| format!("Drafting a law needs {needs}"))?;
    let open = app.prs.ready(&project).iter().any(|r| r.number == number);
    let repo = Path::new(&project);
    if let Some(commit) = &landed {
        crate::history::landed(repo, number, commit)?;
    }
    let brief = store_of(&project)
        .and_then(|store| stored_for(repo, &store, number, open, landed.as_deref()))
        .filter(|brief| brief.guard.is_some())
        .ok_or("that brief offers no Guard with a law")?;
    let map_text = crate::map::read_team(Path::new(&project))
        .source
        .ok_or("this project has no map")?;
    crate::back_a_law::draft(chosen.writer.as_ref(), &chosen.model, &map_text, &brief)
}

/// PR `number`'s "Since you read" story at `head` was read to its end (#497): the read carries over to `head` (`since_read`).
pub fn brief_since_done(
    app: &App,
    project: String,
    number: u64,
    head: String,
) -> Result<(), String> {
    let store = store_of(&project).ok_or("no data folder")?;
    let reading = reading_of(&project).ok_or("no state file")?;
    since_read(&store, &reading, number, &head)?;
    app.events.emit("map-landed", serde_json::json!(project));
    Ok(())
}

/// The page saw the last step while focused and the check was answered.
/// A finish after merge marks the chapter for this landing alone, also when the page opened the brief before the merge. `written_at`
/// is the played story's: a finish of one rewritten since counts for nothing.
pub fn brief_chapter_done(
    app: &App,
    project: String,
    number: u64,
    chapter: usize,
    head: String,
    landed: Option<String>,
    written_at: Option<u64>,
) -> Result<(), String> {
    let store = store_of(&project).ok_or("no data folder")?;
    let repo = Path::new(&project);
    let open = app.prs.ready(&project).iter().any(|r| r.number == number);
    let stored = if let Some(commit) = &landed {
        crate::history::landed(repo, number, commit)?;
        stored_for(repo, &store, number, open, Some(commit)).filter(|brief| brief.head == head)
    } else {
        store.get(number, &head)
    }
    .ok_or("that brief is not stored")?;
    if written_at.is_some_and(|at| at != stored.written_at) {
        return Ok(());
    }
    let landed = match landed {
        None if !open => landed_since(repo, number, stored.written_at),
        landed => landed,
    };
    finish_chapter(
        &crate::map::state_file()?,
        &project,
        &stored,
        chapter,
        landed,
    )?;
    app.events.emit("map-landed", serde_json::json!(project));
    Ok(())
}

/// The newest landing of PR `number`, when it is no older than a brief of `written_at`. An older one is another PR's, from before the
/// number was used again: this PR may still be open and only missing from the ready ones.
fn landed_since(repo: &Path, number: u64, written_at: u64) -> Option<String> {
    use crate::ratify::{WALK, first_parents};
    let tip = crate::map::walked_tip(repo).ok()??;
    first_parents(repo, &tip, WALK, crate::stop_rules::merge_number)
        .into_iter()
        .find(|landing| landing.pr == Some(number))
        .filter(|landing| landing.at * 1000 >= written_at)
        .map(|landing| landing.commit)
}

pub(super) fn finish_chapter(
    file: &Path,
    project: &str,
    stored: &StoredBrief,
    chapter: usize,
    landed: Option<String>,
) -> Result<(), String> {
    let lit = lit_parts(&stored.brief);
    let at = studio_workbench::clock::now_ms() / 1000;
    if let Some(commit) = landed {
        let source = crate::map::read_team(Path::new(project))
            .source
            .unwrap_or_default();
        crate::map::update_user(file, project, |user| {
            crate::fog::mark_past(user, &source, commit, chapter, stored, lit, at);
        })?;
        return Ok(());
    }
    // An open PR has no landing to clear.
    crate::fog::mark_read(file, project, stored.pr, chapter, &stored.head, lit, at)?;
    Ok(())
}

enum PastWrite<'a> {
    Trial,
    Panel {
        rewrite: bool,
        report: &'a dyn Fn(studio_understanding::pr_brief_check::Stage),
    },
}

impl super::PrBriefs {
    /// Write on request. The trial has its own store and no state file, so it reads
    /// the project's tier overrides without changing the user's read marks.
    pub fn write_past(
        &self,
        project: &str,
        commit: &str,
        gh: Option<&str>,
        store: &BriefStore,
        state: Option<&Path>,
    ) -> Result<StoredBrief, CallError> {
        let _claim = self
            .claim_past(project, commit)
            .ok_or("this story is already being written")?;
        let chosen = (self.chosen()).map_err(|needs| format!("Stories need {needs}"))?;
        write_claimed(&chosen, project, commit, gh, store, state, PastWrite::Trial)
    }
}

/// The story of landed `commit` written by `chosen`, under a claim the caller holds.
fn write_claimed(
    chosen: &Chosen,
    project: &str,
    commit: &str,
    gh: Option<&str>,
    store: &BriefStore,
    state: Option<&Path>,
    request: PastWrite<'_>,
) -> Result<StoredBrief, CallError> {
    use studio_understanding::pr_brief::{gather_past, past_meta, write_pr_brief_staged};
    let repo = Path::new(project);
    let landing = crate::history::landing(repo, commit)?;
    let base = crate::history::parent_of(repo, commit);
    let today = crate::map::read_team(repo)
        .source
        .ok_or("this project has no map")?;
    let meta = PrMeta {
        number: landing.number,
        head: commit.into(),
        merged_at: landing.date,
        title: landing.subject,
        body: landing.body,
        ..Default::default()
    };
    let (meta, reason) = past_meta(repo, gh, meta)?;
    // Never spend another write on the same commit-only facts.
    if matches!(request, PastWrite::Panel { rewrite: true, .. }) && reason.is_some() {
        return Err("the PR description is still unavailable".into());
    }
    let mut source = gather_past(repo, &base, meta, today, reason)?;
    // The landing may predate the current repository or have no verified author.
    check_source(repo, &base, &mut source, false);
    source.tier_overrides = match state {
        Some(file) => crate::map::read_user(file, project),
        None => user_of(project).unwrap_or_default(),
    }
    .tiers;
    if let Some(old) = store.past(landing.number, commit) {
        source.earlier_decisions = old.brief.decisions;
    }
    let story = write_pr_brief_staged(
        chosen.writer.as_ref(),
        &chosen.model,
        &source,
        store,
        |line| log::warn!("past PR at {commit}: {line}"),
        |stage| {
            if let PastWrite::Panel { report, .. } = request {
                report(stage);
            }
        },
    )?;
    if let Some(file) = state {
        crate::map::update_user(file, project, |u| {
            u.fog.past_reads.remove(commit);
        })?;
    }
    Ok(story)
}

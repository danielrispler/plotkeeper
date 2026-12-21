//! The commands and lookups the server answers about briefs, by project.

use super::{
    BriefView, BusyGuard, ChangedFile, Did, GitReading, Opened, PrPanel, Reading, Writing,
    chapter_titles, chapters_read, end_lookup, lit_parts, on_lookup, on_open, on_open_since,
    since_read, since_view, view_of,
};
use crate::App;
use crate::prs::Ready;
use serde::Serialize;
use std::{path::Path, sync::Arc};
use studio_understanding::pr_brief::{
    BriefStore, BriefWriter, PrMeta, PrSource, StoredBrief, fetch_meta, gather,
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
    let (reference, _) =
        crate::map::default_ref(repo).ok_or("the repository has no default branch")?;
    let base = crate::map::git(repo, &["merge-base", &reference, &meta.head])?;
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

/// Whether a brief of `pr`'s head is stored and not stale.
pub(super) fn has_fresh_brief(store: &BriefStore, pr: &Ready) -> bool {
    store.get(pr.number, &pr.head).is_some_and(|b| !b.stale)
}

/// Looks at each ready PR of `project` after a lookup of `prs.rs`: the first brief is written at once, a new head stales it. Each
/// PR goes on a thread of its own, since a write takes minutes; the Map view is told (`map-landed`) when a brief changed. At the
/// first lookup after start only the PRs `Startup` picks are written; the rest are written when opened.
pub fn lookup_later(app: &Arc<App>, project: &str, ready: Vec<Ready>, seq: u64) {
    let Some(store) = store_of(project) else {
        return;
    };
    let allowed = app.briefs.startup.lock().unwrap().allowed(
        project,
        app.prs.listed(project),
        &ready,
        &|pr| head_time_ms(project, &pr.head),
        studio_understanding::millis(),
        crate::settings::brief_backfill().window_ms,
        &|pr| has_fresh_brief(&store, pr),
    );
    // A new head cancels the map text review of an older one; `seq`, the lookup's order, keeps a late older lookup from moving it back.
    for pr in &ready {
        app.reviews.head_now(project, pr.number, &pr.head, seq);
    }
    for pr in ready.into_iter().filter(|pr| allowed.contains(&pr.number)) {
        let (app, project) = (app.clone(), project.to_string());
        std::thread::spawn(move || {
            let briefs = &app.briefs;
            // Without `claude` a PR that changes the map but fogs nothing still gets its short brief and its head's map check. The
            // setting `prBriefs.auto` off leaves it so, read now, so a change takes effect with no restart (#1206).
            let writer = briefs
                .writer
                .clone()
                .filter(|_| crate::settings::pr_briefs_auto());
            let Some(store) = store_of(&project) else {
                return;
            };
            let Some(claim) = briefs.claim(&project, pr.number) else {
                return;
            };
            let model = briefs.model();
            let seen = briefs.seen_of(&project);
            let reading = reading_of(&project);
            let with = Writing {
                writer: writer.as_deref().map(|w| w as &dyn BriefWriter),
                model: &model,
                store: &store,
                reading: reading.as_ref().map(|r| r as &dyn Reading),
            };
            let did = on_lookup(
                &with,
                &seen,
                pr.number,
                &pr.head,
                || {
                    // A write starts: the tray says so.
                    app.events
                        .emit("map-landed", serde_json::json!(project.clone()));
                    source_of(&project, pr.number)
                },
                |line| log::warn!("pr brief of #{}: {line}", pr.number),
            );
            end_lookup(
                claim,
                did,
                || {
                    pr_brief(&app, project.clone(), pr.number, true).ok();
                },
                || {
                    app.events
                        .emit("map-landed", serde_json::json!(project.clone()));
                },
            );
            // A brief stored at this head may start its map text review.
            if matches!(did, Did::Wrote | Did::Carried) {
                app.reviews.brief_stored(&project, pr.number, &pr.head);
            }
        });
    }
}

/// Opening a PR's brief from the tray: the stored one, or, when it is stale or not written, the write starts in the background and
/// the answer says it is being written. A merged PR's brief is read as stored. An open PR whose head has a "Since you read" story
/// (#497) opens it first, written first in the since case, unless `full` asks for the full brief.
pub fn pr_brief(
    app: &Arc<App>,
    project: String,
    number: u64,
    full: bool,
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
    if let Some(stored) = store.get(number, &head).filter(|b| !b.stale) {
        return Ok(Some(Opened::Brief(Box::new(view_of(
            &project, &store, stored, true,
        )))));
    }
    let writer = briefs.writer.clone();
    // Without `claude` a full brief cannot be rewritten, so the latest one opens; a short brief, made by code, is written as ever.
    if writer.is_none()
        && let Some(latest) = store.latest(number).filter(|b| !b.short)
    {
        return Ok(Some(Opened::Brief(Box::new(view_of(
            &project, &store, latest, true,
        )))));
    }
    let write = {
        let (app, project) = (app.clone(), project.clone());
        move |claim: BusyGuard| {
            let briefs = &app.briefs;
            let model = briefs.model();
            let seen = briefs.seen_of(&project);
            let reading = reading_of(&project);
            let with = Writing {
                writer: writer.as_deref().map(|w| w as &dyn BriefWriter),
                model: &model,
                store: &store,
                reading: reading.as_ref().map(|r| r as &dyn Reading),
            };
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
                            drop(claim.take());
                            app.events
                                .emit("map-landed", serde_json::json!(project.clone()));
                            claim = briefs.claim_asked(&project, number);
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
            drop(claim);
            app.events
                .emit("map-landed", serde_json::json!(project.clone()));
            // A brief stored at this head may start its map text review.
            if store.get(number, &head).is_some() {
                app.reviews.brief_stored(&project, number, &head);
            }
        }
    };
    let opened = briefs.open_in_background(&project, number, write);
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

/// What the PR panel shows of PR `number` beyond its stored brief (spec #957), open or merged. It writes nothing and starts no writer.
pub fn pr_panel(
    app: &App,
    project: String,
    number: u64,
    landed: Option<String>,
) -> Result<PrPanel, String> {
    let store = store_of(&project).ok_or("no data folder")?;
    let open = app
        .prs
        .ready(&project)
        .into_iter()
        .find(|r| r.number == number);
    panel_of(
        Path::new(&project),
        &store,
        user_of(&project).as_ref(),
        open.as_ref(),
        number,
        landed.as_deref(),
    )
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
    let (base, head) =
        crate::map_diff::compared(repo, number, open.map(|pr| pr.head.as_str()), landed)
            .ok_or_else(|| format!("#{number} is neither open nor on the default branch"))?;
    let (title, branch) = match open {
        Some(pr) => (pr.title.clone(), Some(pr.branch.clone())),
        None => (crate::history::landed(repo, number, &head)?.0, None),
    };
    let brief_head = stored_for(repo, store, number, ready, landed).map(|b| b.head);
    let mut chapters_read = if brief_head.as_ref() == Some(&head) && open.is_none() {
        vec![]
    } else {
        chapters_read(user, number, brief_head.as_deref())
    };
    if open.is_none()
        && let Some(read) = user.and_then(|u| u.fog.past_reads.get(&head))
        && let Some(brief) = &brief_head
    {
        chapters_read.extend(read.chapters_at(brief));
        chapters_read.sort_unstable();
        chapters_read.dedup();
    }
    let since_chapters = open
        .and_then(|pr| store.since(number, &pr.head))
        .map(|(_, story)| chapter_titles(&story.brief))
        .unwrap_or_default();
    Ok(PrPanel {
        number,
        title,
        merged: open.is_none(),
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
) -> Result<crate::back_a_law::NewLaw, String> {
    let writer = app
        .briefs
        .writer()
        .ok_or("no writer: plotkeeper found no `claude` to ask")?;
    let open = app.prs.ready(&project).iter().any(|r| r.number == number);
    let repo = Path::new(&project);
    if let Some(commit) = &landed {
        crate::history::landed(repo, number, commit)?;
    }
    let brief = store_of(&project)
        .and_then(|store| stored_for(repo, &store, number, open, landed.as_deref()))
        .filter(|brief| brief.guard.is_some())
        .ok_or("that brief offers no Guard with a law")?;
    let map_text = crate::map::read_map(Path::new(&project))
        .source
        .ok_or("this project has no map")?;
    crate::back_a_law::draft(
        writer.as_ref(),
        &crate::settings::pr_briefs_model(),
        &map_text,
        &brief,
    )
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
/// A finish after merge marks the chapter for this landing alone.
pub fn brief_chapter_done(
    app: &App,
    project: String,
    number: u64,
    chapter: usize,
    head: String,
    landed: Option<String>,
) -> Result<(), String> {
    let store = store_of(&project).ok_or("no data folder")?;
    let stored = if let Some(commit) = &landed {
        let repo = Path::new(&project);
        crate::history::landed(repo, number, commit)?;
        let open = app.prs.ready(&project).iter().any(|r| r.number == number);
        stored_for(repo, &store, number, open, Some(commit)).filter(|brief| brief.head == head)
    } else {
        store.get(number, &head)
    }
    .ok_or("that brief is not stored")?;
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
        crate::map::update_user(file, project, |user| {
            user.fog
                .past_reads
                .entry(commit)
                .or_default()
                .mark(chapter, &stored.head, lit, at);
        })?;
        return Ok(());
    }
    let done = crate::fog::mark_read(file, project, stored.pr, chapter, &stored.head, lit, at)?;
    crate::fog::clear_pr(Path::new(project), file, project, stored.pr, &done)?;
    Ok(())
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
    ) -> Result<StoredBrief, String> {
        use studio_understanding::pr_brief::{gather_past, past_meta};
        let repo = Path::new(project);
        let _claim = self
            .claim_past(project, commit)
            .ok_or("this story is already being written")?;
        let landing = crate::history::landing(repo, commit)?;
        let base = crate::history::parent_of(repo, commit);
        let today = crate::map::read_map(repo)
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
        let with = Writing {
            writer: self.writer.as_deref().map(|w| w as &dyn BriefWriter),
            model: &self.model(),
            store,
            reading: None,
        };
        let story = super::write_brief(&with, &source, |line| {
            log::warn!("past PR at {commit}: {line}");
        })?;
        if let Some(file) = state {
            crate::map::update_user(file, project, |u| {
                u.fog.past_reads.remove(commit);
            })?;
        }
        Ok(story)
    }
}

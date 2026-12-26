//! Ruled-out notes, the page's side (spec #1134, "API"; ticket #1136): a part's notes as the part sheet reads them, and Dismiss and
//! Restore, which the card store keeps in `ruled-out.json`. And the run over a past session that `plotkeeper ruled-out` asks for
//! (ticket #1137): its plan, then the run, so the server stays the only writer of the store.

use crate::App;
use std::{collections::BTreeSet, path::Path, sync::atomic::Ordering};
use studio_core::{Cut, Session, SummaryRequest, TranscriptFormat, paths, wants_summary};
use studio_understanding::RuledOutNote;

/// The notes of project `project`'s sessions on part `part`, live and dismissed, newest first. A session's project is its map's, the
/// main checkout, as the page names a project.
pub fn ruled_out(app: &App, project: &str, part: &str) -> Vec<RuledOutNote> {
    let mut notes: Vec<RuledOutNote> = (app.cards().ruled_out().values())
        .filter(|session| paths::same(&session.project, project))
        .flat_map(|session| &session.notes)
        .filter(|note| note.parts.iter().any(|p| p == part))
        .cloned()
        .collect();
    notes.sort_by_key(|note| std::cmp::Reverse(note.at));
    notes
}

/// Dismisses note `id` now, or restores it with `dismissed` false, on every part it is on.
pub fn ruled_out_dismiss(app: &App, id: &str, dismissed: bool) -> Result<(), String> {
    let at = dismissed.then(studio_understanding::millis);
    let found = app.cards().dismiss_note(id, at);
    match found {
        Ok(true) => Ok(()),
        Ok(false) => Err("No such note".into()),
        Err(e) => Err(format!("save the ruled-out notes: {e}")),
    }
}

/// How long before its hook a turn's first transcript line may be written. Claude Code writes a prompt's line, and a subagent
/// hand-back's, 5 to 51 ms before the hook that starts the turn is received (about 900 real ones, December 2026); a busy machine
/// runs the hook later.
const WRITTEN_BEFORE: u64 = 2_000;

/// How many writer calls a run over session `session`, its id or a unique prefix, makes: one per ended turn that passes the gate
/// of a turn's end and was not distilled, or with `redo` was distilled too, as the run clears them. It changes nothing.
pub fn ruled_out_plan(app: &App, session: &str, redo: bool) -> Result<usize, String> {
    let requests = turn_requests(app, session)?;
    let due = requests
        .into_iter()
        .filter(|r| app.writing.ruled_out_due(&mut r.clone(), redo));
    Ok(due.count())
}

/// Distils session `session`'s ended turns that are due, oldest first, on this thread, as [`ruled_out_plan`] counts them; returns
/// the notes stored. With `redo`, the session's distilled turns and live notes are cleared first.
pub fn ruled_out_run(app: &App, session: &str, redo: bool) -> Result<Vec<RuledOutNote>, String> {
    let requests = turn_requests(app, session)?;
    // A session with no turn to run has nothing distilled to clear.
    if let (true, Some(first)) = (redo, requests.first()) {
        clear(app, &first.session_id)?;
    }
    Ok(requests
        .into_iter()
        .filter_map(|r| app.writing.distil(r))
        .flatten()
        .collect())
}

/// The requests of session `session`'s ended turns, as a turn's end would make them: the session keeps only each turn's final
/// reply, so its transcript is read again and cut into turns, each cut read for the turn that holds its first line's time. A cut
/// in no turn is skipped; two in one turn, as a queued prompt or a hand-back during it makes, are read together.
fn turn_requests(app: &App, session: &str) -> Result<Vec<SummaryRequest>, String> {
    let session = find(app, session)?;
    let row = &session.agent.id;
    let format = session.capabilities.transcript_format;
    if format == TranscriptFormat::Unread {
        let agent = session.capabilities.agent;
        return Err(format!(
            "session {row} is a {agent} session, whose transcript plotkeeper does not read"
        ));
    }
    if !app.summaries_on.load(Ordering::Acquire) {
        return Err(
            "summaries are off, and ruled-out notes are written by the summaries writer: turn them on in the page's settings"
                .into(),
        );
    }
    let path = Path::new(session.transcript_path());
    if !path.is_file() {
        return Err(format!(
            "the transcript file is missing: {:?}",
            path.display().to_string()
        ));
    }
    let cuts = studio_core::cuts(path, format)
        .map_err(|e| format!("the transcript of session {row} does not read: {e}"))?;
    let mut paired: Vec<Option<Cut>> = vec![None; session.turns.len()];
    for cut in cuts {
        // A turn that holds the time wins; else the first whose allowance does, the next to start, so a cut written just before its
        // turn is not read by the turn after when the two are back to back.
        let held = cut.at.and_then(|at| {
            let within = |early: u64| {
                (session.turns.iter()).position(|t| {
                    let start = t.started_at.saturating_sub(early);
                    t.ended_at.is_some_and(|end| (start..=end).contains(&at))
                })
            };
            within(0).or_else(|| within(WRITTEN_BEFORE))
        });
        match held.map(|i| &mut paired[i]) {
            Some(Some(kept)) => {
                kept.responses.extend(cut.responses);
                kept.handback = cut.handback.or(kept.handback.take());
            }
            Some(slot) => *slot = Some(cut),
            None => {}
        }
    }
    let requests = (session.turns.iter().zip(paired)).filter_map(|(turn, cut)| {
        let (id, end, cut) = (turn.id.clone()?, turn.ended_at?, cut?);
        let mut responses = cut.responses;
        // As at the turn's end, the final reply is the `Stop`'s.
        if !turn.reply.is_empty() && responses.last() != Some(&turn.reply) {
            responses.push(turn.reply.clone());
        }
        let daniels = (session.prompts.iter()).rfind(|p| p.sender.is_daniels() && p.at <= end);
        Some(SummaryRequest {
            session_id: row.clone(),
            prompt: daniels.map(|p| p.text.clone()).unwrap_or_default(),
            responses,
            // A turn that changed files gets its summary for its headline, as a card's turn does at its end.
            card: Some(id.clone()),
            id,
            wanted: wants_summary(&turn.reply, false),
            handback: cut.handback,
            ..SummaryRequest::default()
        })
    });
    Ok(requests.collect())
}

/// The session whose id is `id` or starts with it, a stored one brought back to memory, as the writer reads it there; or why
/// there is none: no such id, more than one, a file that can't be read, or one past the prune, which only the card store still
/// names.
fn find(app: &App, id: &str) -> Result<Session, String> {
    let mut files = app.session_files();
    let core = app.core();
    let shown = |own: &str| core.in_memory(own).is_none_or(|s| !s.is_deleted());
    let exact = match core.in_memory(id) {
        Some(session) => Some(session.agent.id.clone()),
        None => files.find(id).filter(|s| !s.hidden).map(|s| s.id().into()),
    };
    let found: BTreeSet<String> = match exact.filter(|own| shown(own)) {
        Some(own) => [own].into(),
        None => {
            let memory = core.sessions().into_iter().map(|s| s.agent.id.as_str());
            let stored = files.beside(&core).filter(|(s, _)| !s.hidden);
            (memory.chain(stored.map(|(s, _)| s.id())))
                .filter(|own| own.starts_with(id))
                .map(String::from)
                .collect()
        }
    };
    drop(core);
    if found.len() > 1 {
        let ids: Vec<String> = found.into_iter().collect();
        return Err(format!(
            "{id} starts the ids of {} sessions: {}; give more of the id",
            ids.len(),
            ids.join(", ")
        ));
    }
    if let Some(own) = found.first()
        && let Some(session) = files.whole_session(app, own)?
    {
        return Ok(session);
    }
    drop(files);
    let cards = app.cards();
    let summarised = cards.summaries().iter().map(|s| &s.request.session_id);
    let kept = (cards.ruled_out().keys().chain(summarised)).any(|s| s.starts_with(id));
    drop(cards);
    if kept {
        return Err(format!(
            "session {id} is past the 30-day prune: plotkeeper no longer keeps its turns"
        ));
    }
    Err(format!("no session's id starts with {id}"))
}

/// Clears session `row`'s distilled turns and live notes, for a run from scratch; a dismissed note stays, so the same note
/// distilled again is skipped and the dismissal holds.
fn clear(app: &App, row: &str) -> Result<(), String> {
    let mut cards = app.cards();
    let Some(project) = cards.ruled_out().get(row).map(|e| e.project.clone()) else {
        return Ok(());
    };
    let cleared = cards.update_ruled_out(row, &project, |entry| {
        entry.distilled.clear();
        entry.notes.retain(|n| n.dismissed_at.is_some());
    });
    drop(cards);
    cleared.map_err(|e| format!("save the ruled-out notes: {e}"))
}

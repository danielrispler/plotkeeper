//! The session view's commands: the list, the selection, the subagent log, the brief and its risk notes (spec #720).

use super::*;

// The session view's commands.

/// The session list as the page gets it, in its order. Each session is read where it is, never copied with its steps
/// (#1533); the core is unlocked before the card store is locked, which ends each row's line.
pub fn sessions(app: &App) -> serde_json::Value {
    let studio = app.core();
    let now = studio.now();
    let rows: Vec<Row> = (studio.sessions().into_iter())
        .map(|session| Row::of(session, studio.landed(session), now))
        .collect();
    drop(studio);
    let cards = app.cards();
    rows.into_iter().map(|row| cards.row(row)).collect()
}

/// The longest first prompt a hidden session sends: more than the page takes a name from.
const NAMING_PROMPT: usize = 200;

/// The hidden sessions as the page's Hidden view gets them (#1536), in its order: what names each, finds it and says where
/// an unhide puts it. Never the whole session: a data folder can hold hundreds, and no other part of the page reads them.
pub fn hidden_sessions(app: &App) -> serde_json::Value {
    let studio = app.core();
    (studio.hidden_sessions().into_iter())
        .map(hidden_session)
        .collect()
}

/// `session` as [`hidden_sessions`] sends it: the page's `HiddenSession`.
pub fn hidden_session(session: &Session) -> serde_json::Value {
    // Its first prompt, only while the page names it by that one's first words (#1560).
    let unnamed = session.name.is_none() && session.prompt_name.is_none();
    let first =
        (session.turns.iter()).find(|turn| unnamed && !turn.prompt.is_empty() && !turn.wake_up);
    let turns = first.map(|turn| {
        let prompt: String = turn.prompt.trim().chars().take(NAMING_PROMPT).collect();
        serde_json::json!({ "prompt": prompt })
    });
    serde_json::json!({
        "id": session.agent.id,
        "agent": session.capabilities.agent,
        "name": session.name,
        "prompt_name": session.prompt_name,
        "identity": session.identity,
        "folder_name": session.folder_name,
        "project": session.project,
        "turns": turns.into_iter().collect::<Vec<_>>(),
        "transcript": { "branch": session.transcript.branch },
        "last_event_at": session.agent.last_event_at,
        "state": session.state,
        "off_list": session.off_list,
    })
}

/// Daniel clicked session `id`'s row, or, with no `id`, went back to the bare map; returns the selection,
/// which no longer names a subagent, and is `null` with none selected. While summaries are written on open, opening a
/// session writes its behaviour lines (#1019, D4), on its queue.
pub fn select(app: &App, id: Option<String>) -> serde_json::Value {
    let mut studio = app.core();
    match &id {
        Some(id) => studio.select(id),
        None => studio.select_none(),
    }
    let shown = selection(&studio);
    drop(studio);
    if let Some(id) = id {
        app.writing.selected(&id);
    }
    shown
}

/// Daniel opened subagent `agent_id`'s line; returns the selection, which names it. The card store
/// keeps the opening of a failed line, so it stays faded after a restart.
pub fn open(app: &App, agent_id: String) -> serde_json::Value {
    let mut studio = app.core();
    if studio.open(&agent_id) {
        unsaved(app.cards().opened(&agent_id));
    }
    let shown = selection(&studio);
    drop(studio);
    shown
}

/// The log of subagent `agent_id` of session `session` from byte `offset`: its entries after it and
/// the offset read to, `null` when there is no log (danielrispler/plotkeeper#54). Not pushed on events: the pane
/// asks when the selection changes, and reads on from the offset it kept.
pub fn subagent_log(
    app: &App,
    session: String,
    agent_id: String,
    offset: u64,
) -> Option<studio_core::SubagentLog> {
    subagent_log_through(
        app,
        session,
        agent_id,
        offset,
        studio_core::SubagentLogFile::read,
    )
}

/// `subagent_log` with the file read by `read`, which runs with no lock on the studio held (spec
/// danielrispler/plotkeeper#548): the lock is held only to copy where the log is. The seam its test reads through.
pub fn subagent_log_through(
    app: &App,
    session: String,
    agent_id: String,
    offset: u64,
    read: impl FnOnce(&studio_core::SubagentLogFile) -> Option<studio_core::SubagentLog>,
) -> Option<studio_core::SubagentLog> {
    let file = {
        let studio = app.core();
        studio.subagent_log_file(&session, &agent_id, offset)?
    };
    read(&file)
}

/// The session Daniel selected and the subagent of it he opened, or `null` before his first click.
pub fn selected(app: &App) -> serde_json::Value {
    selection(&app.core())
}

fn selection(studio: &Studio) -> serde_json::Value {
    serde_json::to_value(studio.selection()).expect("selection serializes")
}

/// The longest a session name may be, counted in Unicode scalar values (spec #1036, root cause 4).
const NAME_LIMIT: usize = 200;

/// The name `rename` stores: trimmed, and refused with a reason past [`NAME_LIMIT`] characters. The server
/// is the cap's one authority, so a client that sends more is refused rather than silently cut.
fn checked_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    let count = name.chars().count();
    if count > NAME_LIMIT {
        return Err(format!(
            "a session name is at most {NAME_LIMIT} characters, and this one is {count}"
        ));
    }
    Ok(name)
}

/// Daniel renamed session `id`: a `StudioRename` line in the event log, which the log thread then
/// applies and a restart replays (danielrispler/Falinks#469). An empty `name` gives the row its folder's again.
pub fn rename(id: String, name: String) -> Result<(), String> {
    let name = checked_name(&name)?;
    append(&[serde_json::json!({
        "session_id": id,
        "hook_event_name": studio_core::RENAME,
        "studio_name": name,
        "studio_received_ms": millis(),
    })])
}

/// Daniel hid session `id` (the page's Hide): a `StudioDelete` line in the event log, which hides its row now and
/// after a restart, and puts it in the Hidden view ([`hidden_sessions`]).
pub fn delete_session(id: String) -> Result<(), String> {
    append(&[serde_json::json!({
        "session_id": id,
        "hook_event_name": studio_core::DELETE,
        "studio_received_ms": millis(),
    })])
}

/// Daniel unhid session `id` (#1536): a `StudioUnhide` line in the event log, which puts it back in the list or in History,
/// by its state, now and after a restart.
pub fn unhide_session(id: String) -> Result<(), String> {
    append(&[serde_json::json!({
        "session_id": id,
        "hook_event_name": studio_core::UNHIDE,
        "studio_received_ms": millis(),
    })])
}

/// Daniel cleared landed session `id` (#1523): a `StudioClear` line in the event log, which takes it off the list and
/// leaves it in History, now and after a restart. `last_event_at` is the session's as the page saw it: the clear does
/// nothing when a prompt or start came after it (#1521).
pub fn clear_session(id: String, last_event_at: u64) -> Result<(), String> {
    append(&[serde_json::json!({
        "session_id": id,
        "hook_event_name": studio_core::CLEAR,
        "studio_last_event_at": last_event_at,
        "studio_received_ms": millis(),
    })])
}

/// How often the follower checks each session's agent process (#330).
pub const PROCESS_CHECK: Duration = Duration::from_secs(30);

/// The `SessionEnd` lines for the sessions whose agent process `alive` no longer lists, reason
/// `process_gone` (#330, spec #319, "Session ending"), and for those with no pid that have had no
/// event for 24 hours at `now`, reason `stale` (#854).
pub fn process_ends(
    studio: &Mutex<Studio>,
    alive: impl Fn(u32, u64) -> bool,
    now: u64,
) -> Vec<serde_json::Value> {
    let (gone, stale) = {
        let studio = studio.lock().unwrap();
        (studio.gone(alive), studio.stale(now))
    };
    let ends = |ids: Vec<String>, reason: &'static str| {
        ids.into_iter().map(move |id| {
            serde_json::json!({
                "session_id": id,
                "hook_event_name": "SessionEnd",
                "reason": reason,
                "studio_received_ms": millis(),
            })
        })
    };
    ends(gone, "process_gone")
        .chain(ends(stale, "stale"))
        .collect()
}

/// Daniel marked session `id` unseen (danielrispler/Falinks#556), from the rail's menu.
pub fn mark_unseen(app: &App, id: String) {
    let marked = app.core().mark_unseen(&id);
    if let Some((id, turns)) = marked {
        unsaved(app.cards().seen(&id, turns));
        app.list_changed();
    }
}

/// The page saw session `id` on an act of Daniel's (#1019, "The read point"): about 5 s on the story while he interacts with it, or an
/// answer he sent. Only the selected session is seen; the list is sent again with its dot gone.
pub fn see_session(app: &App, id: String) {
    let seen = app.core().see_session(&id);
    if let Some((id, turns)) = seen {
        unsaved(app.cards().seen(&id, turns));
        app.list_changed();
    }
}

// The session's brief and its risk notes.

/// The brief, decision history and risk notes of the selected session, or of the worker of it Daniel opened.
pub fn cards(app: &App) -> SessionCards {
    let (studio, cards) = app.core_and_cards();
    let Some(owner) = studio.viewed() else {
        return SessionCards::default();
    };
    let session = studio.session(owner);
    let mut shown = cards.session_cards(owner);
    // The Open slot is the session's: a worker's view has none.
    if let Some(session) = session {
        shown.open = open_items(session, studio.task_facts(owner), &cards);
    }
    drop(cards);
    // Each blocked command's note is joined here, so the core's type holds none.
    join_notes(&studio, &app.notes(), &mut shown);
    drop(studio);
    shown
}

/// The session whose blocked commands the window docks: the selected one, also while Daniel views a worker of it, whose
/// own id is no session's.
pub fn noted_session(studio: &Studio) -> Option<&Session> {
    studio.selected()
}

/// The risk notes the window shows for its session's cards and its decision history, which stay empty with no session.
fn risk_views(studio: &Studio, notes: &RiskNotes) -> (Vec<RiskView>, Vec<RiskView>) {
    noted_session(studio).map_or_default(|s| (notes.views(s), notes.decision_views(s)))
}

/// Joins the cards of the session the window shows to their risk notes, in `shown`.
pub fn join_notes(studio: &Studio, notes: &RiskNotes, shown: &mut SessionCards) {
    (shown.risk_notes, shown.decision_notes) = risk_views(studio, notes);
}

/// What the session's brief was built for.
#[derive(PartialEq)]
pub struct CardsKey {
    viewed: Option<String>,
    revision: u64,
    open: Vec<OpenItem>,
    /// What the window shows of the risk notes: a note arriving or failing changes nothing stored.
    notes: (Vec<RiskView>, Vec<RiskView>),
}

/// The key of the cards the window would be sent now.
pub fn cards_key(studio: &Studio, cards: &CardStore, notes: &RiskNotes) -> CardsKey {
    let viewed = studio.viewed();
    let session = viewed.and_then(|id| studio.session(id));
    // The Open slot moves with the core's state, not only with the store's.
    let open = session.map(|s| open_items(s, studio.task_facts(&s.agent.id), cards));
    CardsKey {
        viewed: viewed.map(String::from),
        revision: cards.revision(),
        open: open.unwrap_or_default(),
        notes: risk_views(studio, notes),
    }
}

/// The key of the cards the window would be sent now, from the state's own locks.
pub fn current_cards_key(app: &App) -> CardsKey {
    let (studio, cards, notes) = app.core_cards_and_notes();
    cards_key(&studio, &cards, &notes)
}

#[cfg(test)]
mod tests;

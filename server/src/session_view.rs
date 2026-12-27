//! The session view's commands: the list, the selection, the subagent log, the brief and its risk notes (spec #720).

use super::*;
use axum::body::Bytes;
use std::{
    cmp::Reverse,
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
};

// The session view's commands.

/// The session list as the page gets it, in its order. Each session is read where it is, never copied with its steps
/// (#1533); the core is unlocked before the card store is locked, which ends each row's line.
pub fn sessions(app: &App) -> serde_json::Value {
    listed(app, |row| row)
}

/// [`sessions`] as the event stream sends it: each row's JSON text on its own. A row that did not change since `sent` is its
/// text there, so the list last sent, one on its way to a slow page and this one share it (#1718).
pub(crate) fn session_rows(app: &App, sent: &[Bytes]) -> Vec<Bytes> {
    let sent: HashSet<Bytes> = sent.iter().cloned().collect();
    let mut text = Vec::new();
    listed(app, |row| {
        text.clear();
        serde_json::to_writer(&mut text, &row).expect("a row serializes");
        let same = sent.get(text.as_slice()).cloned();
        same.unwrap_or_else(|| Bytes::copy_from_slice(&text))
    })
}

/// Each row of the session list through `each`, in the list's order.
fn listed<T, L: FromIterator<T>>(app: &App, mut each: impl FnMut(serde_json::Value) -> T) -> L {
    let studio = app.core();
    let now = studio.now();
    let rows: Vec<Row> = (studio.sessions().into_iter())
        .map(|session| Row::of(session, studio.landed(session), now))
        .collect();
    drop(studio);
    let cards = app.cards();
    rows.into_iter().map(|row| each(cards.row(row))).collect()
}

/// The sessions a view of History holds.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryView {
    /// The ended and the cleared ones.
    Ended,
    /// The hidden ones.
    Hidden,
}

/// One session of History, in memory or in a file of its own (#1530).
#[derive(Clone, Debug, Hash, PartialEq, serde::Serialize)]
pub struct HistoryRow {
    pub id: String,
    /// What the page calls it.
    pub name: String,
    pub project: String,
    /// The folder it worked in last.
    pub folder: String,
    pub branch: Option<String>,
    pub agent: String,
    pub last_event_at: u64,
    /// How many turns it has.
    pub turns: usize,
    pub hidden: bool,
    /// Whether an unhide puts it in History, not in the list.
    pub in_history: bool,
    /// Only an ended session can be deleted for good, and a hidden one need not have ended.
    pub ended: bool,
    /// It can't be opened: its file is damaged or a newer plotkeeper's, or memory has a later part of its session, which the log no
    /// longer joins to it.
    pub unreadable: bool,
}

/// How many sessions each view of History holds: the page's "History · N" and "Hidden · N".
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct HistoryCounts {
    pub history: usize,
    pub hidden: usize,
}

/// One page of a view of History, newest first.
#[derive(Debug, serde::Serialize)]
pub struct SessionHistory {
    pub rows: Vec<HistoryRow>,
    /// Whether rows come after these.
    pub more: bool,
    #[serde(flatten)]
    pub counts: HistoryCounts,
}

/// Where a page of History goes on: after its last row.
#[derive(Debug, serde::Deserialize)]
pub struct HistoryPlace {
    pub last_event_at: u64,
    pub id: String,
    /// Two rows can have one id, and one moment: the file's comes after what memory has of the session (#1531).
    pub unreadable: bool,
}

/// How many rows a page of History has at most.
const HISTORY_PAGE: usize = 100;

/// A session a view of History holds: in memory, or stored, with whether it can't be opened.
enum Kept<'a> {
    Memory(&'a Session),
    Stored(&'a session_files::Summary, bool),
}

/// The sessions of both views, in no order: memory's, then the stored ones memory has none of.
fn kept<'a>(files: &'a SessionFiles, studio: &'a Studio) -> impl Iterator<Item = Kept<'a>> {
    let listed = (studio.sessions().into_iter()).filter(|s| s.has_ended() || s.off_list);
    (listed.chain(studio.hidden_sessions()).map(Kept::Memory)).chain(
        files
            .beside(studio)
            .map(|(s, unreadable)| Kept::Stored(s, unreadable)),
    )
}

impl Kept<'_> {
    fn view(&self) -> HistoryView {
        let hidden = match self {
            Kept::Memory(session) => session.is_deleted(),
            Kept::Stored(summary, _) => summary.hidden,
        };
        if hidden {
            HistoryView::Hidden
        } else {
            HistoryView::Ended
        }
    }

    /// Its own id.
    fn id(&self) -> &str {
        match self {
            Kept::Memory(session) => &session.agent.id,
            Kept::Stored(summary, _) => summary.id(),
        }
    }

    fn row(&self) -> HistoryRow {
        let hidden = self.view() == HistoryView::Hidden;
        match self {
            Kept::Memory(session) => HistoryRow {
                id: session.agent.id.clone(),
                name: session_files::shown_name(session),
                project: session.project.clone(),
                folder: session.cwd.clone(),
                branch: session_files::shown_branch(session).cloned(),
                agent: session.capabilities.agent.into(),
                last_event_at: session.agent.last_event_at,
                turns: session.turns.len(),
                hidden,
                in_history: session.has_ended() || session.off_list,
                ended: session.has_ended(),
                unreadable: false,
            },
            Kept::Stored(summary, unreadable) => HistoryRow {
                id: summary.id().into(),
                name: summary.name.clone(),
                project: summary.project.clone(),
                folder: summary.folder.clone(),
                branch: summary.branch.clone(),
                agent: summary.agent.clone(),
                last_event_at: summary.last_event_at,
                turns: summary.turns,
                hidden,
                in_history: summary.ended || summary.off_list,
                ended: summary.ended,
                unreadable: *unreadable,
            },
        }
    }
}

impl HistoryCounts {
    fn of(files: &SessionFiles, studio: &Studio) -> Self {
        let mut counts = Self::default();
        for session in kept(files, studio) {
            match session.view() {
                HistoryView::Ended => counts.history += 1,
                HistoryView::Hidden => counts.hidden += 1,
            }
        }
        counts
    }
}

/// How many sessions each view of History holds, which the page is sent, and a mark that differs once any row does. A row can
/// change with no count: a hidden session's name or state, a cleared one's last event, a file found damaged (#1531). It also
/// differs once an unfinished deletion does, so the page reads its notice again (#1542).
pub fn history_mark(app: &App) -> (HistoryCounts, u64) {
    let mut deletions = DefaultHasher::new();
    crate::unfinished_deletions(app).hash(&mut deletions);
    let files = app.session_files();
    let studio = app.core();
    let marks = kept(&files, &studio).map(|session| {
        let mut hasher = DefaultHasher::new();
        session.row().hash(&mut hasher);
        hasher.finish()
    });
    // Added up, as the rows come in no order.
    let mark = marks.fold(deletions.finish(), u64::wrapping_add);
    let counts = HistoryCounts::of(&files, &studio);
    drop(studio);
    drop(files);
    (counts, mark)
}

impl HistoryRow {
    /// Its place among the rows, newest first: no two rows have the same.
    fn place(&self) -> (Reverse<u64>, &str, bool) {
        (Reverse(self.last_event_at), &self.id, self.unreadable)
    }

    /// Whether the row's name, its project's name or its branch holds `needle`, which is in lower case.
    fn matches(&self, needle: &str) -> bool {
        let project = self.project.split('/').rfind(|part| !part.is_empty());
        let fields = [
            &self.name,
            project.unwrap_or("~"),
            self.branch.as_deref().unwrap_or_default(),
        ];
        needle.is_empty()
            || fields
                .iter()
                .any(|field| field.to_lowercase().contains(needle))
    }
}

/// The rows of `view` that `query` matches, newest first by their last event, at most [`HISTORY_PAGE`] of them, after the row
/// at `before`, if any. A stored session is not loaded (#1530).
pub fn session_history(
    app: &App,
    query: &str,
    view: HistoryView,
    before: Option<&HistoryPlace>,
) -> SessionHistory {
    let needle = query.trim().to_lowercase();
    let files = app.session_files();
    let studio = app.core();
    let counts = HistoryCounts::of(&files, &studio);
    let mut rows: Vec<HistoryRow> = kept(&files, &studio)
        .filter(|session| session.view() == view)
        .map(|session| session.row())
        .collect();
    drop(studio);
    drop(files);
    let after = before.map(|p| (Reverse(p.last_event_at), p.id.as_str(), p.unreadable));
    rows.retain(|row| after.is_none_or(|after| row.place() > after) && row.matches(&needle));
    rows.sort_by(|a, b| a.place().cmp(&b.place()));
    let more = rows.len() > HISTORY_PAGE;
    rows.truncate(HISTORY_PAGE);
    SessionHistory { rows, more, counts }
}

/// The row of session `id`, any of its ids, in the view that holds it; `None` for one in no view. What memory has of a session
/// goes before its file.
pub fn history_row(app: &App, id: &str) -> Option<HistoryRow> {
    let files = app.session_files();
    let studio = app.core();
    let own = files.named(&studio, id);
    let found = kept(&files, &studio).find(|session| own.as_deref() == Some(session.id()));
    let row = found.map(|session| session.row());
    drop(studio);
    drop(files);
    row
}

/// `read`, which read a stored session's file. A failure can be the first to tell that the file is damaged, and its row in
/// History then says so (#1531).
fn noting<T>(app: &App, read: Result<T, String>) -> Result<T, String> {
    if read.is_err() {
        app.list_changed();
    }
    read
}

/// Daniel clicked session `id`'s row, or, with no `id`, went back to the bare map; returns the selection,
/// which no longer names a subagent, and is `null` with none selected. While summaries are written on open, opening a
/// session writes its behaviour lines (#1019, D4), on its queue.
///
/// A stored session is opened from its file, and its task looked up as a listed one's is. When its file can't be read, that is
/// the error and the selection stays (#1530).
pub fn select(app: &Arc<App>, id: Option<String>) -> Result<serde_json::Value, String> {
    let Some(id) = id else {
        let mut studio = app.core();
        studio.select_none();
        let shown = selection(&studio);
        drop(studio);
        return Ok(shown);
    };
    let shown = match select_known(app, &id) {
        Some(shown) => shown,
        None => noting(app, select_stored(app, &id))?,
    };
    app.writing.selected(&id);
    Ok(shown)
}

/// Selects session `id` when it is in memory or open, and returns the selection. Another page's selection can't come between the
/// two, which would empty the viewing slot.
fn select_known(app: &App, id: &str) -> Option<serde_json::Value> {
    let mut studio = app.core();
    studio.session(id)?;
    studio.select(id);
    let shown = selection(&studio);
    drop(studio);
    Some(shown)
}

/// Opens session `id` from its file and returns the selection. The files are held until it is selected, so the session neither
/// leaves memory nor comes back to it in between; the core only once the file is read.
fn select_stored(app: &Arc<App>, id: &str) -> Result<serde_json::Value, String> {
    let mut files = app.session_files();
    let stored = files.load_to_view(app, id)?;
    let opened = stored.is_some();
    let mut studio = app.core();
    match stored {
        Some(stored) => studio.view_stored(stored),
        None => studio.select(id),
    }
    let shown = selection(&studio);
    drop(studio);
    drop(files);
    if opened {
        refresh_landed(app, Some(id.to_owned()));
    }
    Ok(shown)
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
/// after a restart, and puts it in the Hidden view ([`session_history`]).
pub fn delete_session(app: &App, id: String) -> Result<(), String> {
    noting(app, app.session_files().changeable(app, &id))?;
    append(&[serde_json::json!({
        "session_id": id,
        "hook_event_name": studio_core::DELETE,
        "studio_received_ms": millis(),
    })])
}

/// Daniel unhid session `id` (#1536): a `StudioUnhide` line in the event log, which puts it back in the list or in History,
/// by its state, now and after a restart. The line brings a stored one back to memory, and the next cleanup writes its file
/// again (#1530).
pub fn unhide_session(app: &App, id: String) -> Result<(), String> {
    noting(app, app.session_files().changeable(app, &id))?;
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
    // The core is held until the store has it, so a deletion for good comes before both or after.
    let mut core = app.core();
    if let Some((id, turns)) = core.mark_unseen(&id) {
        unsaved(app.cards().seen(&id, turns));
        drop(core);
        app.list_changed();
    }
}

/// The page saw session `id` on an act of Daniel's (#1019, "The read point"): about 5 s on the story while he interacts with it, or an
/// answer he sent. Only the selected session is seen; the list is sent again with its dot gone.
pub fn see_session(app: &App, id: String) {
    // Held as in `mark_unseen`.
    let mut core = app.core();
    if let Some((id, turns)) = core.see_session(&id) {
        unsaved(app.cards().seen(&id, turns));
        drop(core);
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

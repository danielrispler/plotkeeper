//! A session that leaves memory as a value and comes back as one (spec #1521, "Session files"): what the server writes in
//! the session's own file. The core reads and writes no file.

use super::*;

/// A session out of memory, with what the studio keeps of it beside it, so that it comes back whole. Its JSON
/// is `whole_json`'s.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredSession {
    session: Session,
    /// `Session::pid_first_seen`, which the saved state leaves out.
    #[serde(default)]
    pid_first_seen: Option<u64>,
    /// The ids each `/clear` gave it, and those of its subagents that are agy conversations of their own, beside its own.
    #[serde(default)]
    aliases: Vec<String>,
    /// agy's own state of it, for a session of agy.
    #[serde(default)]
    conversation: Option<agy::Conversation>,
    /// And of each of its subagents, by its id (#1786).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    subagent_conversations: BTreeMap<String, agy::Conversation>,
}

/// What an ended session out of memory tells the estimates of those that work on.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredWork {
    /// Its own id: one that came back is in memory too, and memory's copy counts.
    pub id: String,
    pub started_at: u64,
    pub work: Work,
}

impl StoredSession {
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// For the card store's facts, which it takes before it comes back.
    pub fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Every id its lines name it by: its own first.
    pub fn ids(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.session.agent.id).chain(&self.aliases)
    }

    /// Drops each alias that is not in `ids`: it names another session now.
    pub fn keep_aliases(&mut self, ids: &[String]) {
        self.aliases.retain(|alias| ids.contains(alias));
        (self.subagent_conversations).retain(|alias, _| ids.contains(alias));
    }
}

/// The id of the session a log line is of, as its agent gave it: a `/clear`'s own, not its row's. `None` for a line of no
/// session. It is the id `Studio::events` gives the line's events, read with no transcript.
pub fn line_session(line: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Ids {
        studio_agent: Option<String>,
        session_id: Option<String>,
        /// Copilot's, in a camelCase payload.
        #[serde(rename = "sessionId")]
        copilot: Option<String>,
        /// agy's.
        #[serde(rename = "conversationId")]
        agy: Option<String>,
        /// Cursor's, whose lines may carry a `session_id` too.
        #[serde(rename = "conversation_id")]
        cursor: Option<String>,
    }
    let ids: Ids = serde_json::from_str(line).ok()?;
    let own = (ids.studio_agent.as_deref() == Some(cursor::CURSOR)).then_some(ids.cursor);
    (own.flatten())
        .or(ids.session_id)
        .or(ids.copilot)
        .or(ids.agy)
}

impl Studio {
    /// Session `id`'s row in memory, by any of its ids; `None` for one in its file, also while it is in the viewing slot.
    pub fn in_memory(&self, id: &str) -> Option<&Session> {
        self.sessions
            .get(self.rows.get(id).map_or(id, String::as_str))
    }

    /// The ids that name the session `id`, its own id, in memory: that one, then its aliases
    /// (`StoredSession`). None when it is not there.
    pub fn ids_in_memory(&self, id: &str) -> Vec<String> {
        let mut ids: Vec<String> = (self.rows.iter())
            .filter(|(_, row)| *row == id)
            .map(|(alias, _)| alias.clone())
            .collect();
        ids.sort();
        let own = self.sessions.get(id).map(|s| s.agent.id.clone());
        own.into_iter().chain(ids).collect()
    }

    /// The stored session in the viewing slot, which Daniel has open.
    pub fn in_slot(&self) -> Option<&Session> {
        self.slot.as_ref().map(StoredSession::session)
    }

    /// Opens `stored` in the viewing slot, in place of the one there, and selects it. It is in no list and not in the
    /// saved state, and the next selection drops it. Its aliases are its own alone, as for `come_back`.
    pub fn view_stored(&mut self, stored: StoredSession) {
        let id = stored.session.agent.id.clone();
        self.slot = Some(stored);
        self.select(&id);
    }

    /// Moves the session `id`, its own id, from the viewing slot to memory. Returns whether it was there.
    pub fn slot_comes_back(&mut self, id: &str) -> bool {
        let stored = self.slot.take_if(|s| s.session.agent.id == id);
        let there = stored.is_some();
        if let Some(stored) = stored {
            self.come_back(stored);
        }
        there
    }

    /// The sessions in memory and the one in the viewing slot.
    pub(super) fn known(&self) -> impl Iterator<Item = &Session> {
        self.sessions.values().chain(self.in_slot())
    }

    pub(super) fn known_mut(&mut self) -> impl Iterator<Item = &mut Session> {
        let slot = self.slot.as_mut().map(StoredSession::session_mut);
        self.sessions.values_mut().chain(slot)
    }

    /// `Studio::session`, to change.
    pub(super) fn session_mut(&mut self, id: &str) -> Option<&mut Session> {
        let own = self.session(id)?.agent.id.clone();
        self.known_mut().find(|s| s.agent.id == own)
    }

    /// Keeps the work of every ended session out of memory, in place of what it had, for the estimates.
    pub fn keep_stored_work(&mut self, work: Vec<StoredWork>) {
        self.stored_work = work;
    }

    pub fn stored_work(&self) -> &[StoredWork] {
        &self.stored_work
    }

    /// The sessions that may leave memory, by their own ids: ended or hidden ones whose last event came before `before`,
    /// but the one open on the page, one in a turn and one with something pending. A turn whose files are still to be found
    /// is of the last 7 days, so a caller that asks for older sessions meets none.
    pub fn leaving(&self, before: u64) -> Vec<String> {
        let open = self.selected().map(|s| &s.agent.id);
        let mut ids: Vec<String> = (self.sessions.values())
            .filter(|s| (s.ended || s.deleted) && s.agent.last_event_at < before)
            .filter(|s| !matches!(s.state, State::Running | State::NeedsYou) && !s.needs_you())
            .filter(|s| s.turns.iter().all(|turn| turn.held.is_empty()))
            .map(|s| s.agent.id.clone())
            .filter(|id| Some(id) != open)
            .collect();
        ids.sort();
        ids
    }

    /// Passes over a line of the log that a session's own file already holds.
    pub fn pass_over(&mut self, line: &str) {
        self.log_end.offset += line.strip_suffix('\n').unwrap_or(line).len() as u64 + 1;
    }

    /// The lines given next are the event log's from `at` on.
    pub fn read_from(&mut self, at: Position) {
        self.log_end = at;
    }

    /// Session `id` as a value, `id` its own, with what a restart drops left out: how many turns he had seen when he last
    /// selected it, which the next selection sets, the files a failed `git` left behind, and a hand-back of a turn that is over.
    pub fn stored(&self, id: &str) -> Option<StoredSession> {
        let mut session = self.sessions.get(id)?.clone();
        session.seen_at_selection = 0;
        session.update_unseen();
        for turn in &mut session.turns {
            turn.files_before = None;
            turn.files_due = false;
        }
        session.transcript.handback = None;
        let aliases = self.ids_in_memory(id).split_off(1);
        let mut conversation = self.agy.conversations.get(id).cloned();
        // Once it has a file of its own it stays a session of its own, though its root comes later.
        if let Some(conversation) = &mut conversation {
            conversation.root = None;
        }
        let subagents = aliases.iter().filter_map(|id| {
            let conversation = self.agy.conversations.get(id)?;
            Some((id.clone(), conversation.clone()))
        });
        Some(StoredSession {
            pid_first_seen: session.pid_first_seen.take(),
            subagent_conversations: subagents.collect(),
            session,
            aliases,
            conversation,
        })
    }

    /// Takes the sessions `ids`, each its own id, out of memory with all the studio keeps of them. Returns their ids, their
    /// aliases included.
    pub fn let_go(&mut self, ids: &[String]) -> Vec<String> {
        let mut gone = Vec::new();
        for id in ids {
            self.agy.conversations.remove(id);
            if self.sessions.remove(id).is_some() {
                gone.push(id.clone());
            }
        }
        self.rows.retain(|own, row| {
            let goes = ids.contains(row);
            if goes {
                self.agy.conversations.remove(own);
                gone.push(own.clone());
            }
            !goes
        });
        gone
    }

    /// Puts `stored` back in memory. Each of its aliases names it from then on, so the server first drops those that another
    /// session has as its own, which can be in a file (`SessionFiles::ids_alone`). Its checks stay as they were read:
    /// `set_check_lists`, which the page calls each time it opens, reads them again.
    pub fn come_back(&mut self, stored: StoredSession) {
        let StoredSession {
            mut session,
            pid_first_seen,
            aliases,
            conversation,
            subagent_conversations,
        } = stored;
        session.pid_first_seen = pid_first_seen;
        let id = session.agent.id.clone();
        (self.rows).extend(aliases.into_iter().map(|alias| (alias, id.clone())));
        if let Some(conversation) = conversation {
            self.agy.conversations.insert(id.clone(), conversation);
        }
        self.agy.conversations.extend(subagent_conversations);
        self.sessions.insert(id, session);
    }
}

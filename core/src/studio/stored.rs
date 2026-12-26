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
    /// The ids each `/clear` gave it, beside its own.
    #[serde(default)]
    aliases: Vec<String>,
    /// agy's own state of it, for a session of agy.
    #[serde(default)]
    conversation: Option<agy::Conversation>,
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
    /// selected it, which the next selection sets, and the files a failed `git` left behind.
    pub fn stored(&self, id: &str) -> Option<StoredSession> {
        let mut session = self.sessions.get(id)?.clone();
        session.seen_at_selection = 0;
        session.update_unseen();
        for turn in &mut session.turns {
            turn.files_before = None;
        }
        let aliases = self.rows.iter().filter(|(_, row)| *row == id);
        let mut aliases: Vec<String> = aliases.map(|(own, _)| own.clone()).collect();
        aliases.sort();
        Some(StoredSession {
            pid_first_seen: session.pid_first_seen.take(),
            session,
            aliases,
            conversation: self.agy.conversations.get(id).cloned(),
        })
    }

    /// Takes the sessions `ids`, each its own id, out of memory with all the studio keeps of them. Returns their ids, the
    /// ones a `/clear` gave included.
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
                gone.push(own.clone());
            }
            !goes
        });
        gone
    }

    /// Puts `stored` back in memory. Its checks stay as they were read: `set_check_lists`, which the page calls each time it
    /// opens, reads them again.
    pub fn come_back(&mut self, stored: StoredSession) {
        let StoredSession {
            mut session,
            pid_first_seen,
            aliases,
            conversation,
        } = stored;
        session.pid_first_seen = pid_first_seen;
        let id = session.agent.id.clone();
        for own in aliases {
            self.rows.insert(own, id.clone());
        }
        if let Some(conversation) = conversation {
            self.agy.conversations.insert(id.clone(), conversation);
        }
        self.sessions.insert(id, session);
    }
}

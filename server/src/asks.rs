//! The asks pass (#892, "Ending the wait when the terminal answers" and "No stale ask"): each pass of the read loop
//! looks at every session's asks against the core's blocks and removes an ask once the core saw its call's block open
//! and then close (its `PostToolUse` or `PostToolUseFailure`, a prompt, the turn's or the session's end). The answer
//! hook that waits on it sees its file gone and ends with no output, so Claude Code's own dialog, already answered,
//! stands. An ask left by an interrupted hook goes the same way.
//!
//! An ask whose block is open, or not seen yet, is kept: the `PreToolUse` or `PermissionRequest` line that opens the
//! block comes from an async hook and may land after the ask. So may it for a call asked again, while the block of
//! the earlier identical call has closed; that block closed before the ask was written, so it is not the ask's.

use std::{fs, path::Path};
use studio_core::{AskState, Studio};
use studio_hook::answer;

/// Removes the asks in `data` whose block `studio` saw open and then close.
pub fn pass(data: &Path, studio: &Studio) {
    let Ok(folders) = fs::read_dir(answer::asks_root(data)) else {
        return;
    };
    for folder in folders.flatten() {
        let name = folder.file_name();
        let Some(session_id) = name.to_str().filter(|s| answer::is_file_safe(s)) else {
            continue;
        };
        // A session the core does not know has no block to close.
        let Some(session) = studio.session(session_id) else {
            continue;
        };
        for ask in crate::answer::asks(data, session_id) {
            let Some(nonce) = ask["nonce"].as_str().filter(|n| answer::is_file_safe(n)) else {
                continue;
            };
            let tool = ask["tool_name"].as_str().unwrap_or_default();
            let agent = ask["agent_id"].as_str();
            let asked_ms = ask["asked_ms"].as_u64().unwrap_or(0);
            let state = session.ask_state_since(tool, &ask["tool_input"], agent, asked_ms);
            if matches!(state, AskState::Closed(_)) {
                // Best effort: the hook may have removed it already.
                fs::remove_file(answer::ask_file(data, session_id, nonce)).ok();
            }
        }
    }
}

//! Ruled-out notes, the page's side (spec #1134, "API"; ticket #1136): a part's notes as the part sheet reads them, and Dismiss and
//! Restore, which the card store keeps in `ruled-out.json`.

use crate::App;
use studio_core::paths;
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

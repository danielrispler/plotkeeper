//! Share with the team, Make it Personal again, and the answer about a map found at the root (spec #1713, decisions 6 and 7).
//!
//! Each moves the user's only copy of a map from one place to another, with its drift marks and its laws, as
//! [`personal_map::Moving`] does: a stop at any step leaves a whole copy that shows, the same call again finishes, and a step that
//! fails leaves the map where it was.
//!
//! The locks are taken in this order: the one an agent's map is taken in under (`map_import.rs`), the one of a draft PR that opens
//! (`MapDrafts::opening`, or `LawDrafts`' own), a Map draft's, the laws', the checkout's.
use crate::{
    law_draft::HeldLaws,
    map,
    map_draft::{Instead, MapDrafts, OpenedPr, Proposal, waiting},
    map_drift, map_edits,
    map_setup::{self, Ticked},
    personal_map::{self, Moving, Sharing, Which},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::PoisonError,
    time::SystemTime,
};

/// Why a map stays where it is while a build or an update of it is not finished.
const BUSY: &str =
    "First map or Update map is not finished here: keep, undo or discard what it wrote first";
/// Why a map a commit holds is not shared again, nor made Personal.
const COMMITTED: &str = "A commit holds this map, so it is your team's already";

/// What the user says about a map found at the root (`map_root_answer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RootAnswer {
    /// It becomes the Personal map.
    Take,
    /// It stays there, and the same text is not asked about again.
    Leave,
}

/// A map file as it was read.
struct Found {
    file: PathBuf,
    text: String,
    changed: SystemTime,
}

/// The map in `file`, a plain file that reads as one; none when nothing is there.
fn found_in(file: &Path) -> Result<Option<Found>, String> {
    let shown = file.display();
    let meta = match fs::symlink_metadata(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        found => found.map_err(|e| format!("{shown} cannot be read: {e}"))?,
    };
    if meta.is_symlink() {
        return Err(format!(
            "{shown} is a symbolic link: plotkeeper moves only a plain file, so remove the link first"
        ));
    }
    let read = fs::read_to_string(file).and_then(|text| Ok((text, meta.modified()?)));
    let (text, changed) = read.map_err(|e| format!("{shown} cannot be read: {e}"))?;
    map::readable(&text).map_err(|why| format!("{shown} does not read: {why}"))?;
    Ok(Some(Found {
        file: file.into(),
        text,
        changed,
    }))
}

/// Whether the default branch or the checked-out commit of the checkout at `root` holds a map.
fn committed(root: &Path) -> bool {
    let holds = |at: &str| {
        let map = format!("{at}:{}", system_map::MAP_FILE);
        map::git(root, &["cat-file", "-e", &map]).is_ok()
    };
    holds("HEAD") || map::default_commit(root).is_some_and(|commit| holds(&commit))
}

/// `main`'s map `from` becomes its map `to` by `step`: its marks and its laws go with it, or stay when `step` fails. Meanwhile the laws
/// name no map, which is the Personal one for as long as there is one: so a stop leaves them with the copy that shows.
fn carrying(
    main: &str,
    laws: &HeldLaws<'_>,
    (from, to): (Which, Which),
    step: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    map_drift::carry(main, from, to)?;
    laws.remark(Some(from), None)?;
    let moved = step();
    let on = if moved.is_ok() { to } else { from };
    let kept = laws.remark(None, Some(on)).and_then(|()| {
        if moved.is_ok() {
            map_drift::forget(main, from)
        } else {
            Ok(())
        }
    });
    if let Err(why) = kept {
        log::warn!("map: what belongs to the map of {main} that moved is not all marked so: {why}");
    }
    moved
}

impl MapDrafts {
    /// The map of `main` that is not shared yet: the Personal one, or without one the map found at the root, which Git does not track.
    /// Else why there is none to share. The caller holds the locks.
    fn unshared(&self, main: &str) -> Result<Found, String> {
        let root = Path::new(main);
        if self.has_draft(main) {
            return Err(BUSY.into());
        }
        if committed(root) || personal_map::tracked(root) {
            return Err(COMMITTED.into());
        }
        if let Some(waits) = map::read_pending(&self.pending(main)) {
            let number = waits.number;
            return Err(if waits.closed {
                format!(
                    "The map of PR #{number}, which closed, still waits: write it, open a new PR, make it Personal or discard it first"
                )
            } else {
                format!("PR #{number} shares a map already, and it is still open")
            });
        }
        let at_root = found_in(&personal_map::team_file(root))?;
        let mine = match personal_map::held(root) {
            Some(file) => found_in(&file)?,
            None => None,
        };
        let found = match (mine, at_root) {
            (Some(mine), Some(other)) if mine.text != other.text => {
                return Err(
                    "Another system-map.json is at the root of your checkout, and plotkeeper never writes over it: take it as your map, or remove it"
                        .into(),
                );
            }
            (Some(mine), _) => mine,
            (None, Some(found)) => found,
            (None, None) => return Err("There is no map to share".into()),
        };
        Ok(found)
    }

    /// [`map_show`](personal_map::map_show), which every page hears of.
    pub fn show(&self, project: &str, which: personal_map::Which) -> Result<(), String> {
        personal_map::map_show(project, which)?;
        self.tell(&studio_workbench::main_checkout(Path::new(project))?);
        Ok(())
    }

    /// `map_share`: writes the map and what was `ticked` into the main checkout of `project`, for its user to commit.
    pub fn share(&self, project: &str, ticked: Ticked) -> Result<(), String> {
        let main = studio_workbench::main_checkout(Path::new(project))?;
        let root = Path::new(&main);
        {
            let _draft = self.lock();
            let laws = self.law_drafts.hold(&main);
            let _checkout = map_edits::lock();
            let found = self.unshared(&main)?;
            let planned = map_setup::planned(root, &self.config.install, ticked)?;
            // One that could not move into its place is Personal at the root.
            let hidden = personal_map::hidden(root).then(|| map::read_map(root));
            // The lines an earlier version hid its map with would hide the shared one.
            let revealed = personal_map::reveal(root)?;
            personal_map::keep_shared(&main, Some(found.text.as_bytes()))?;
            let team = personal_map::team_file(root);
            if found.file == team {
                let write = || map_setup::write(root, &planned).map(drop);
                let written = if let Some(read) = hidden {
                    map_drift::date_parts(&read);
                    carrying(&main, &laws, (Which::Mine, Which::Team), write)
                } else {
                    write()
                };
                written.inspect_err(|_| {
                    // Still one to ask about.
                    personal_map::keep_shared(&main, None).ok();
                })?;
            } else {
                self.retiring(&main, &laws, &found, || {
                    let map = found.text.as_bytes();
                    let moving = Moving {
                        from: &found.file,
                        held: map,
                        map,
                        changed: found.changed,
                        to: &team,
                        home: false,
                        checkout: self.checkout.as_ref(),
                    };
                    let mut written = None;
                    let moved = moving.run(|| {
                        written = Some(map_setup::write(root, &planned)?);
                        Ok(())
                    });
                    if moved.is_err()
                        && let Some(written) = written
                    {
                        written.undo();
                    }
                    moved
                })?;
            }
            revealed.stays();
        }
        self.tell(&main);
        Ok(())
    }

    /// The Personal map `found` becomes the backup, and by `step` its team's map takes its place.
    fn retiring(
        &self,
        main: &str,
        laws: &HeldLaws<'_>,
        found: &Found,
        step: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        personal_map::backup(&personal_map::backup_file(&self.file(main)), &found.text)?;
        // A map from an earlier version, or one of a renamed project, has its marks once it is read.
        map_drift::date_parts(&map::read_map(Path::new(main)));
        carrying(main, laws, (Which::Mine, Which::Team), step)?;
        // First map's view of the map it saved names the place it left.
        self.saved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(main);
        Ok(())
    }

    /// `map_share_pr`: opens a draft PR with the map of `project` and what was `ticked`. The map then waits on that PR. The checkout does
    /// not change.
    pub fn share_pr(&self, project: &str, ticked: Ticked) -> Result<OpenedPr, String> {
        let main = studio_workbench::main_checkout(Path::new(project))?;
        let root = Path::new(&main);
        let _one = self.opening.lock().unwrap_or_else(PoisonError::into_inner);
        let (found, earlier) = {
            let _draft = self.lock();
            let laws = self.law_drafts.hold(&main);
            let _checkout = map_edits::lock();
            let earlier = personal_map::sharing(&main);
            if let Some(opened) = self.shared_but_there(&main, &laws, earlier.as_ref())? {
                return Ok(opened);
            }
            (self.unshared(&main)?, earlier)
        };
        if let Some(why) = self.pr_muted(&main, Instead::Share) {
            return Err(why);
        }
        {
            // The lines would keep the map out of the PR's commit too. No map is at the root, so they hide none.
            let _checkout = map_edits::lock();
            personal_map::reveal(root)?.stays();
        }
        let source = personal_map::text_id(found.text.as_bytes());
        let proposal = Proposal::First {
            map: &found.text,
            setup: ticked,
        };
        let earlier = earlier.map(|earlier| earlier.opening);
        let (opened, opening) = self.open_draft(root, proposal, earlier, |opening| {
            let _checkout = map_edits::lock();
            let sharing = Sharing {
                opening: opening.clone(),
                source: source.clone(),
            };
            personal_map::keep_sharing(&main, Some(sharing))
        })?;
        {
            let _draft = self.lock();
            let laws = self.law_drafts.hold(&main);
            let _checkout = map_edits::lock();
            let pushed = personal_map::sharing(&main).map(|sharing| sharing.source);
            self.keep_pending(&main, &waiting(&opened, opening), &opened)?;
            let now = found_in(&found.file)?;
            let same = now.is_some_and(|now| now.text == found.text) && pushed == Some(source);
            if !same || self.has_draft(&main) {
                personal_map::keep_sharing(&main, None)?;
                return Err(format!(
                    "PR #{} is open at {}, with your map as it was before it last changed. Your own map stays as it is.",
                    opened.number, opened.url
                ));
            }
            self.shared_by(&main, &laws, &found, &opened)?;
        }
        self.tell(&main);
        Ok(opened)
    }

    /// The draft PR of the sharing `earlier` that stopped after `main`'s map waited on it: what was left to do is done.
    fn shared_but_there(
        &self,
        main: &str,
        laws: &HeldLaws<'_>,
        earlier: Option<&Sharing>,
    ) -> Result<Option<OpenedPr>, String> {
        let waits = map::read_pending(&self.pending(main)).filter(|waits| !waits.closed);
        let (Some(earlier), Some(waits)) = (earlier, waits) else {
            return Ok(None);
        };
        let Some(mine) = personal_map::held(Path::new(main)) else {
            return Ok(None);
        };
        let found = found_in(&mine)?.filter(|found| {
            personal_map::text_id(found.text.as_bytes()) == earlier.source
                && waits.branch == earlier.opening.branch
                && !self.has_draft(main)
        });
        let Some(found) = found else {
            return Ok(None);
        };
        let repo = map::git(Path::new(main), &["config", "--get", "remote.origin.url"])
            .ok()
            .and_then(|url| crate::history::github_repo(url.trim()).map(str::to_owned))
            .unwrap_or_default();
        let opened = OpenedPr {
            number: waits.number,
            url: format!("https://github.com/{repo}/pull/{}", waits.number),
        };
        self.shared_by(main, laws, &found, &opened)?;
        self.tell(main);
        Ok(Some(opened))
    }

    /// The map waits on the draft PR `opened`: the Personal map `found` leaves its place.
    fn shared_by(
        &self,
        main: &str,
        laws: &HeldLaws<'_>,
        found: &Found,
        opened: &OpenedPr,
    ) -> Result<(), String> {
        let gone = self.retiring(main, laws, found, || {
            personal_map::retire(&found.file, found.text.as_bytes(), self.checkout.as_ref())
        });
        gone.map_err(|why| {
            format!(
                "PR #{} is open at {}, but your own map still shows: {why}. Open the draft PR again to finish.",
                opened.number, opened.url
            )
        })?;
        personal_map::keep_sharing(main, None)
    }

    /// `map_unshare`: Make it Personal again. The shared map of `project`, at the root while no commit holds it, or waiting on a PR that
    /// closed, goes back into the Personal map's place. The agent file and the workflow stay as they are.
    pub fn unshare(&self, project: &str) -> Result<(), String> {
        let main = studio_workbench::main_checkout(Path::new(project))?;
        let root = Path::new(&main);
        {
            let _draft = self.lock();
            let laws = self.law_drafts.hold(&main);
            let _checkout = map_edits::lock();
            if self.has_draft(&main) {
                return Err(BUSY.into());
            }
            if committed(root) {
                return Err(COMMITTED.into());
            }
            let pending = self.pending(&main);
            let waits = pending
                .exists()
                .then(|| self.closed_pending(&main))
                .transpose()?;
            let at_root = found_in(&personal_map::team_file(root))?;
            let (from, held, map, changed) = match (at_root, waits) {
                (Some(found), _) => {
                    let map = found.text;
                    (found.file, map.clone().into_bytes(), map, found.changed)
                }
                (None, Some(waits)) => {
                    let held = fs::read(&pending).map_err(|e| e.to_string())?;
                    let changed = fs::metadata(&pending).and_then(|meta| meta.modified());
                    (
                        pending,
                        held,
                        waits.map,
                        changed.map_err(|e| e.to_string())?,
                    )
                }
                (None, None) => return Err("There is no shared map to make Personal".into()),
            };
            let mine = personal_map::held(root).map(fs::read).transpose();
            if (mine.map_err(|e| e.to_string())?).is_some_and(|mine| mine != map.as_bytes()) {
                return Err("You have a Personal map beside this one, and it stays yours".into());
            }
            let to = personal_map::make_place(root)?;
            personal_map::backup(&personal_map::backup_file(&self.file(&main)), &map)?;
            carrying(&main, &laws, (Which::Team, Which::Mine), || {
                let moving = Moving {
                    from: &from,
                    held: &held,
                    map: map.as_bytes(),
                    changed,
                    to: &to,
                    home: true,
                    checkout: self.checkout.as_ref(),
                };
                moving.run(|| {
                    personal_map::show_mine(&main, map.as_bytes())?;
                    unstage(root)
                })
            })?;
        }
        self.tell(&main);
        Ok(())
    }

    /// `map_root_answer`: what the user says about the map at the root of `project`'s main checkout that Git does not track.
    pub fn root_answer(&self, project: &str, answer: RootAnswer) -> Result<(), String> {
        let main = studio_workbench::main_checkout(Path::new(project))?;
        let file = personal_map::team_file(Path::new(&main));
        match answer {
            RootAnswer::Take => self.take_in(&main, &file, |_, _| Ok(()))?,
            RootAnswer::Leave => {
                let _checkout = map_edits::lock();
                let found = at_root(Path::new(&main), &file)?;
                personal_map::answer(&main, found.text.as_bytes())?;
            }
        }
        self.tell(&main);
        Ok(())
    }

    /// The map in the file `from` becomes the Personal map of the main checkout `main`, and `from` goes. A Personal map it replaces becomes
    /// the backup. `may` allows it first, told the text of the one in the place, if any, and the new one's. Refused for a map Git tracks, a link and a file that does
    /// not read as a map. The caller tells the page.
    pub(crate) fn take_in(
        &self,
        main: &str,
        from: &Path,
        may: impl FnOnce(Option<&str>, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        let root = Path::new(main);
        {
            let _draft = self.lock();
            let laws = self.law_drafts.hold(main);
            let _checkout = map_edits::lock();
            let found = at_root(root, from)?;
            if self.has_draft(main) {
                return Err(BUSY.into());
            }
            let map = found.text.as_bytes();
            let to = personal_map::make_place(root)?;
            let mine = personal_map::held(root).map(fs::read_to_string).transpose();
            let mine = mine.map_err(|e| format!("{} cannot be read: {e}", to.display()))?;
            let replaced = mine.as_ref().filter(|mine| **mine != found.text);
            if replaced.is_some() || mine.is_none() {
                may(replaced.map(String::as_str), &found.text)?;
            }
            // The Personal map it replaces, else its own text: a map with that very text has its backup.
            let backed_up = replaced.unwrap_or(&found.text);
            personal_map::backup(&personal_map::backup_file(&self.file(main)), backed_up)?;
            let moving = Moving {
                from: &found.file,
                held: map,
                map,
                changed: found.changed,
                to: &to,
                home: true,
                checkout: self.checkout.as_ref(),
            };
            let show = || personal_map::show_mine(main, map);
            // Shown as the team's until now, it can have marks and laws of its own.
            let shown = map::read_map(root).file.as_deref() == Some(from);
            let marked = if let Some(old) = replaced {
                moving.run_over(old.as_bytes(), show)?;
                map_drift::start_new(main, &found.text)
            } else if shown {
                carrying(main, &laws, (Which::Team, Which::Mine), || moving.run(show))?;
                map_drift::pass_undated(main, &found.text)
            } else {
                moving.run(show)?;
                match mine {
                    Some(_) => Ok(()),
                    None => map_drift::start_new(main, &found.text),
                }
            };
            if let Err(why) = marked {
                log::warn!("map: the parts of the map {main} took have no baseline: {why}");
            }
            self.saved
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(main);
        }
        Ok(())
    }
}

/// The map in `file`, refused when it is one of the checkout at `root` that Git tracks.
fn at_root(root: &Path, file: &Path) -> Result<Found, String> {
    if file == personal_map::team_file(root) && personal_map::tracked(root) {
        return Err("Git tracks this map, so it is your team's: it stays where it is".into());
    }
    found_in(file)?.ok_or_else(|| format!("There is no map at {}", file.display()))
}

/// Takes a map that no commit holds out of Git's index, where the user may have added it.
fn unstage(root: &Path) -> Result<(), String> {
    if personal_map::tracked(root) {
        map::git(root, &["reset", "-q", "--", system_map::MAP_FILE])?;
    }
    Ok(())
}

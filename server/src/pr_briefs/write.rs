//! Writing a brief: the full one, the "Since you read" story, and when each is written.

use super::{Did, JudgedBy, Push, Reading, Seen, carried, push_at};
use std::sync::Mutex;
use studio_understanding::{
    CallError,
    pr_brief::{
        BriefStore, BriefWriter, PrSource, StoredBrief, build_facts, short_brief, write_pr_brief,
    },
};

/// What writes and keeps the briefs: the writer, the model of the "PR briefs" setting and the store.
pub struct Writing<'a> {
    /// None without the chosen program, and in a lookup of a project that is not "on" (#1486): a short brief, made by code, is still stored, and
    /// a brief that needs the writer is not written.
    pub writer: Option<&'a dyn BriefWriter>,
    pub model: &'a str,
    pub store: &'a BriefStore,
    /// What a new head does to Daniel's read, and carrying it over (spec #477, part B); `None` treats every new head as today.
    pub reading: Option<&'a dyn Reading>,
    /// Asked before each story starts, for a write no person pressed for: whether it may still start by itself. A project turned off or
    /// a writer changed since stops it there (#1781). `None`: a press, which ends on the writer it named.
    pub still: Option<&'a dyn Fn() -> bool>,
}

impl Writing<'_> {
    /// What a PR is judged by now to fog nothing: read before its source, so a change made meanwhile has it judged again.
    fn judged_by(&self) -> JudgedBy {
        self.reading.map(Reading::judged_by).unwrap_or_default()
    }

    /// The writer, unless this write may no longer start by itself: then it goes on as one without a writer.
    fn writer(&self) -> Option<&dyn BriefWriter> {
        self.writer
            .filter(|_| self.still.is_none_or(|still| still()))
    }
}

/// Writes the "Since you read" story of the push from `from` to `full`'s head (#497), stored apart (`BriefStore::since`); its
/// failure is told to `log` and returned, and `seen` keeps why plotkeeper stopped it, when it did.
fn write_since(
    with: &Writing,
    seen: &Mutex<Seen>,
    full: &PrSource,
    from: &str,
    mut log: impl FnMut(String),
) -> Result<StoredBrief, CallError> {
    let written = with
        .reading
        .ok_or_else(|| CallError::from("no read to write a since story from"))
        .and_then(|reading| Ok(reading.since_source(full, from)?))
        .and_then(|source| {
            let writer = with.writer().ok_or("no writer may start it now")?;
            write_brief(with, writer, &source, &mut log)
        });
    if let Err(why) = &written {
        log(format!("write the since story: {why}"));
    }
    let refused = written.as_ref().err().and_then(CallError::refused);
    let mut seen = seen.lock().unwrap();
    if let Some(why) = refused {
        (seen.since_refused).insert(full.meta.number, (full.meta.head.clone(), why));
    } else {
        seen.since_refused.remove(&full.meta.number);
    }
    drop(seen);
    written
}

/// Opening PR `pr` at `head` when the push to it is the since case (#497): its stored "Since you read" story, or one written now
/// from `source`'s PR. A story written now is told to `landed`, so it opens, and when `landed` says to go on the full brief at
/// `head` is written after it, as today (`on_open`). `None`: this head has no story, and the full brief opens (`on_open`), as it
/// does when the story fails.
pub fn on_open_since(
    with: &Writing,
    seen: &Mutex<Seen>,
    pr: u64,
    head: &str,
    source: impl FnOnce() -> Result<PrSource, String>,
    landed: impl FnOnce() -> bool,
    log: impl FnMut(String),
) -> Option<Result<StoredBrief, CallError>> {
    if let Some((_, story)) = with.store.since(pr, head) {
        return Some(Ok(story));
    }
    let Some(Push::Since(from)) = push_at(with, seen, pr, head) else {
        return None;
    };
    let full = match source() {
        Ok(full) => full,
        Err(why) => return Some(Err(why.into())),
    };
    let mut log = log;
    let story = write_since(with, seen, &full, &from, &mut log);
    if story.is_ok() && landed() {
        // A failure is kept in `seen` (the tray row says so) and told to the log; the story still opens.
        on_open(with, seen, pr, head, move || Ok(full), log).ok();
    }
    Some(story)
}

/// The "Since you read" story of PR `pr` at `head` was read to its end (#497): Daniel's read carries over from the head the story runs
/// from to `head`, every chapter's, the parts they light kept (`Reading::carry`).
pub fn since_read(
    store: &BriefStore,
    reading: &dyn Reading,
    pr: u64,
    head: &str,
) -> Result<(), String> {
    let (from, _) = store
        .since(pr, head)
        .ok_or("that since story is not stored")?;
    reading.carry(pr, &from, head)
}

/// The one call into the understanding crate that writes a brief.
fn write_brief(
    with: &Writing,
    writer: &dyn BriefWriter,
    source: &PrSource,
    log: impl FnMut(String),
) -> Result<StoredBrief, CallError> {
    write_pr_brief(writer, with.model, source, with.store, log)
}

/// Whether `brief` is a story of its PR, with a writer that `writes` or none. The short brief of a PR that loosens a law only stands in
/// for the story while no writer tells it (#1144), so with a writer an open or a press still writes one.
pub(super) fn is_story(brief: &StoredBrief, writes: bool) -> bool {
    !(writes && brief.short && !brief.loosenings.is_empty())
}

/// Whether a PR touches no part whose fog would show at Daniel's tiers (the facts' required parts): such a PR gets no brief.
pub(super) fn fogs_nothing(source: &PrSource) -> Result<bool, CallError> {
    Ok(build_facts(source)?.shape.required.is_empty())
}

/// Stores the short brief of a PR that fogs nothing (#644), made by code from its Map diff, with no writer call. `Ok(None)`: its
/// Map diff is empty, so it gets no brief.
fn store_short(with: &Writing, source: &PrSource) -> Result<Option<StoredBrief>, String> {
    let Some(short) = short_brief(source) else {
        return Ok(None);
    };
    with.store
        .put(&short)
        .map_err(|e| format!("keep the short brief of #{}: {e}", short.pr))?;
    Ok(Some(short))
}

/// What a write at a head did.
enum Wrote {
    /// A brief is stored: the writer's, or a short one.
    Brief(Box<StoredBrief>),
    /// The PR would fog nothing and its map did not change: no brief.
    Quiet,
    /// The brief needs the writer, and there is none: nothing is stored, and that is no failure.
    NeedsWriter,
}

/// Builds the source and writes; the failure of either is told to `log` and returned. Every brief of a PR's head is stored here: the
/// writer's, or, for a PR that fogs nothing but changes the map, the short brief, which needs no writer.
fn write_now(
    with: &Writing,
    source: impl FnOnce() -> Result<PrSource, String>,
    mut log: impl FnMut(String),
) -> Result<Wrote, CallError> {
    let written = source().map_err(CallError::from).and_then(|source| {
        let has_loosenings = !source.loosenings.is_empty();
        let writer = with.writer();
        let short = if has_loosenings {
            writer.is_none()
        } else {
            fogs_nothing(&source)?
        };
        if short {
            return Ok(store_short(with, &source)?
                .map_or(Wrote::Quiet, |brief| Wrote::Brief(Box::new(brief))));
        }
        let Some(writer) = writer else {
            return Ok(Wrote::NeedsWriter);
        };
        write_brief(with, writer, &source, &mut log).map(|brief| Wrote::Brief(Box::new(brief)))
    });
    if let Err(why) = &written {
        log(format!("write the PR brief: {why}"));
    }
    written
}

/// One lookup of ready PR `pr` at `head`. `source` builds what the writer reads, and is only called when a write starts. `seen` is
/// locked only around its bookkeeping, never across the write, which takes minutes.
pub fn on_lookup(
    with: &Writing,
    seen: &Mutex<Seen>,
    pr: u64,
    head: &str,
    source: impl FnOnce() -> Result<PrSource, String>,
    log: impl FnMut(String),
) -> Did {
    let (again, skip, quiet) = {
        let mut seen = seen.lock().unwrap();
        let before = seen.heads.insert(pr, head.to_string());
        let skip = seen.has_failed(pr, head) || seen.unwritten.contains(&(pr, head.to_string()));
        let quiet = seen.quiet_by(pr, head);
        drop(seen);
        (before.as_deref() == Some(head), skip, quiet)
    };
    let writes = with.writer.is_some();
    let stored = with.store.get(pr, head);
    if skip
        || stored.is_some_and(|brief| is_story(&brief, writes))
        || quiet.is_some_and(|by| by == with.judged_by())
    {
        return Did::Kept;
    }
    let mut log = log;
    if carried(with, seen, pr, head, &mut log).is_some() {
        return Did::Carried;
    }
    let old = with.store.latest(pr);
    // Without a writer a full brief is left as it is, neither marked stale nor gathered for: only the writer could rewrite it.
    if !writes && old.as_ref().is_some_and(|brief| !brief.short) {
        return Did::Kept;
    }
    if !again && let Some(old) = old.filter(|old| old.head != head) {
        return match with.store.mark_stale(pr, &old.head) {
            Ok(_) => Did::Staled,
            // Not kept in `seen.failed`: the next lookup of this head rewrites, as after a mark that worked.
            Err(e) => {
                log(format!("mark the brief stale: {e}"));
                Did::Failed
            }
        };
    }
    // The first brief of a ready PR is written at once; a stale one when the same head is seen twice. The write takes minutes and
    // holds no lock. In the since case the story is written first, since the tray opens it first (#497).
    let by = with.judged_by();
    let built = source();
    // The since story needs the writer; without one only the brief's own write is tried, which a short brief needs none for.
    if let Ok(full) = &built
        && writes
        && with.store.since(pr, head).is_none()
        && let Some(Push::Since(from)) = push_at(with, seen, pr, head)
    {
        // `write_since` tells `log` its failure; the full brief is written either way.
        write_since(with, seen, full, &from, &mut log).ok();
    }
    match write_now(with, move || built, log) {
        Ok(Wrote::Brief(_)) => {
            seen.lock().unwrap().quiet.remove(&(pr, head.to_string()));
            Did::Wrote
        }
        Ok(Wrote::Quiet) => {
            (seen.lock().unwrap().quiet).insert((pr, head.to_string()), by);
            Did::Quiet
        }
        Ok(Wrote::NeedsWriter) => {
            seen.lock()
                .unwrap()
                .unwritten
                .insert((pr, head.to_string()));
            Did::Kept
        }
        // With no writer nothing was going to be written, so nothing failed: `gh` is asked again at the next lookup.
        Err(_) if !writes => Did::Kept,
        Err(why) => {
            seen.lock().unwrap().brief_failed(pr, head, &why);
            Did::Failed
        }
    }
}

/// Opening a PR's brief: the stored one when it is of the current head and not stale, else it is written now. Opening is Daniel
/// asking, so a write that failed at this head is tried again.
pub fn on_open(
    with: &Writing,
    seen: &Mutex<Seen>,
    pr: u64,
    head: &str,
    source: impl FnOnce() -> Result<PrSource, String>,
    log: impl FnMut(String),
) -> Result<StoredBrief, CallError> {
    match with.store.get(pr, head) {
        Some(stored) if !stored.stale && is_story(&stored, with.writer.is_some()) => Ok(stored),
        _ => {
            let mut log = log;
            if let Some(copy) = carried(with, seen, pr, head, &mut log) {
                return Ok(copy);
            }
            seen.lock().unwrap().failed.remove(&pr);
            let by = with.judged_by();
            let wrote = write_now(with, source, log).inspect_err(|why| {
                seen.lock().unwrap().brief_failed(pr, head, why);
            })?;
            match wrote {
                Wrote::Brief(brief) => {
                    seen.lock().unwrap().quiet.remove(&(pr, head.to_string()));
                    Ok(*brief)
                }
                Wrote::Quiet => {
                    // The tray row becomes the quiet one: gone, or that of an older brief.
                    (seen.lock().unwrap().quiet).insert((pr, head.to_string()), by);
                    Err("Nothing you track changed in this PR, so it has no brief.".into())
                }
                Wrote::NeedsWriter => {
                    seen.lock()
                        .unwrap()
                        .unwritten
                        .insert((pr, head.to_string()));
                    Err("PR briefs need Claude: `claude` was not found.".into())
                }
            }
        }
    }
}

//! What the window shows of a brief: the tray row, the played brief and its lit parts.

use super::{StaleBase, stale_base};
use serde::Serialize;
use std::{collections::BTreeSet, path::Path};
use studio_understanding::pr_brief::{BriefStore, StoredBrief};

/// What the tray row of a ready PR says of its brief.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BriefInfo {
    /// A newer head was pushed; it is rewritten when opened.
    pub stale: bool,
    /// Being written now.
    pub writing: bool,
    /// The chapters' titles, one tray row each; one title for a single story.
    pub chapters: Vec<String>,
    /// Every chapter of the stored brief was read to its end (#342), each at the stored brief's head (spec #957). The project header's dot may ask this to
    /// leave a brief that is done; it does not yet.
    pub read: bool,
    /// The chapters of the stored brief read to their end, by index in the brief's order, counted at the stored brief's head, the brief Daniel can
    /// see (spec #957): a read at an older head does not count, and a read at the stored head still does once the PR's head moved on (stale).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chapters_read: Vec<usize>,
    /// The write running now (`writing`) was asked for by a press, or by an open in a project that is "on" (`pr_brief`), not written ahead by a
    /// lookup (spec #957).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub asked: bool,
    /// The PR touches no part that would fog at Daniel's tiers, so it gets no brief.
    pub quiet: bool,
    /// The last write at this head failed (told to the log); opening it tries again.
    pub failed: bool,
    /// Why plotkeeper stopped the last write at this head, of the brief (`failed` too) or of its "Since you read" story alone, as the
    /// page says it (`CallError::refused`): the secret check, or a writer whose tools are not surely off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
    /// Why the brief at this head is what it is after a push (spec #477, part B): the read carried over, or it was rewritten.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The title of the "Since you read" story stored for this head (#497), which the tray opens first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// The story's chapters' titles when it has more than one: one tray row each, so each chapter can be read to its end.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub since_chapters: Vec<String>,
    /// The stored brief is a short one (#644), made by code from the Map diff: the row says "map changed".
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub short: bool,
}

/// What the PR panel shows of a PR beyond its stored brief (`pr_panel`, spec #957), for an open or a merged PR. Read from git and the store
/// alone: it writes nothing and asks no writer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrPanel {
    pub number: u64,
    pub title: String,
    /// The PR's branch while it is open; none once it merged, since its landed commit names none.
    pub branch: Option<String>,
    /// The commit the PR is read at: its head while open, its landed commit on the default branch once merged.
    pub head: String,
    pub merged: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub past: Option<PastOffer>,
    /// What explaining the PR uses, while it is open; a merged one has it in `past`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<ExplainUsage>,
    /// The head of the latest stored brief, the one Daniel can see, stale or not; none when no brief is stored.
    pub brief_head: Option<String>,
    /// The chapters of that brief read to their end at its head, by index in the brief's order.
    pub chapters_read: Vec<usize>,
    /// The chapters' titles of the "Since you read" story stored for the open PR's head (#497), one per chapter, the story's own title
    /// for a single story; empty when there is none, and always once merged.
    pub since_chapters: Vec<String>,
    /// What the PR's Map diff marks (`map_diff::counts`), in the short brief's words (`MapCounts::sentence`), so the panel's Map changes
    /// line says it as the short brief does; none when the map did not change.
    pub map_changes: Option<String>,
    /// Every file the PR changed, with its lines, uncapped: "See the code"'s drawer keeps its own cap.
    pub files: Vec<ChangedFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PastGh {
    Missing,
    Installed,
    Account,
}

/// What one brief of a PR uses and takes, from the past stories' figures (spec #1485, "The question"): a range, and the median time in
/// milliseconds, none with nothing recorded.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExplainUsage {
    /// None for a writer that tells no cost.
    pub estimate: Option<crate::run_cost::Figure>,
    pub median_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PastOffer {
    pub reason: Option<PastReason>,
    #[serde(flatten)]
    pub state: PastState,
    pub rewrite_with_gh: bool,
    /// None for a writer that tells no cost.
    pub estimate: Option<crate::run_cost::Figure>,
    pub median_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PastReason {
    NoWriter,
    MapOnly,
    NoPart,
    Moved,
    Untracked,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum PastState {
    Ready,
    Stored,
    Failed {
        /// Why plotkeeper stopped the write, as the page says it (`CallError::refused`); none when the writer failed.
        #[serde(skip_serializing_if = "Option::is_none")]
        refused: Option<String>,
    },
    Writing {
        stage: studio_understanding::pr_brief_check::Stage,
    },
}

/// A file a PR changed, with its lines added and removed; none of either for a binary file, which git counts no lines of.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangedFile {
    pub path: String,
    pub added: Option<u64>,
    pub removed: Option<u64>,
}

/// What a lookup of a ready PR did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Did {
    /// The brief of this head is stored already.
    Kept,
    /// A new head: the stored brief is marked stale, to be rewritten on open or at the next lookup of the same head.
    Staled,
    /// A brief was written.
    Wrote,
    /// The write, or the stale mark of a new head, failed (told to `log`).
    Failed,
    /// No part the PR touches would fog at Daniel's tiers, so it gets no brief.
    Quiet,
    /// The new head carried Daniel's read over (a pure rebase or a push that fogs nothing): the brief is copied to it.
    Carried,
}

/// A stored brief as the window plays it.
#[derive(Debug, Clone, Serialize)]
pub struct BriefView {
    pub brief: StoredBrief,
    /// The writer did not see the whole diff (files cut, or some of their hunks).
    pub partial: bool,
    /// The PR matched the project's pre-flight (#394): the parts it expected against the parts the PR touched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<studio_understanding::pre_flight::Expected>,
    /// What the default branch changed since the PR's merge base that bears on the brief (#494); open PRs only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale_base: Option<StaleBase>,
    /// This is a "Since you read" story (#497), of the push from this head to its own; the full brief is one click away.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
}

/// The parts each chapter of `brief` lights: the union of its steps' `on`, which is what the checks validate, not the chapter's
/// own `parts` (a single story names `["story"]`, and a chapter can light a part it did not declare).
pub fn lit_parts(brief: &studio_understanding::pr_brief::Brief) -> Vec<Vec<String>> {
    brief
        .chapters
        .iter()
        .map(|c| {
            let mut lit: Vec<String> = Vec::new();
            for part in c.steps.iter().flat_map(|s| &s.on) {
                if !lit.contains(part) {
                    lit.push(part.clone());
                }
            }
            lit
        })
        .collect()
}

/// The tray rows' titles: one per chapter, or the one story's title.
pub fn chapter_titles(brief: &studio_understanding::pr_brief::Brief) -> Vec<String> {
    let titles: Vec<String> = brief
        .chapters
        .iter()
        .map(|c| {
            if c.title.is_empty() {
                c.behaviour.clone()
            } else {
                c.title.clone()
            }
        })
        .collect();
    if titles.len() > 1 {
        titles
    } else {
        vec![brief.title.clone()]
    }
}

/// A stored brief as the window plays it, with whether the writer saw all of the diff, the line of a matched pre-flight, and, for an
/// `open` PR, what the default branch changed since its merge base that bears on the parts it lights (#494).
pub(super) fn view_of(
    project: &str,
    store: &BriefStore,
    brief: StoredBrief,
    open: bool,
) -> BriefView {
    let partial = store
        .records()
        .iter()
        .rev()
        .find(|r| r.pr == brief.pr && r.head == brief.head)
        .is_some_and(|r| r.budget.files_cut + r.budget.files_partial > 0);
    let expected = crate::pre_flight::expected(project, brief.pr, &brief);
    let stale_base = open
        .then(|| {
            let lit: BTreeSet<String> = lit_parts(&brief.brief).into_iter().flatten().collect();
            stale_base(Path::new(project), &brief.head, &lit)
        })
        .flatten();
    BriefView {
        brief,
        partial,
        expected,
        stale_base,
        since: None,
    }
}

/// A "Since you read" story as the window plays it (#497): its own Partial facts (its `partial` flag from them alone, since its record
/// shares the full brief's head), and the head it runs from. No stale-base line or pre-flight: those are the full brief's.
pub(super) fn since_view(from: String, story: StoredBrief) -> BriefView {
    story_view(Some(from), story)
}

pub(super) fn story_view(since: Option<String>, story: StoredBrief) -> BriefView {
    BriefView {
        partial: story.partial_facts.cut.is_some(),
        brief: story,
        expected: None,
        stale_base: None,
        since,
    }
}

//! Behaviour lines (spec #1019, "Behaviour lines"; ticket #1024): what each part a session changed does differently now, one line per
//! part, written once per Your turn. The shell places the turns' changed paths with the map's placement (`Effects::part_groups`), since
//! this crate cannot; the hunks are rebuilt here from each turn's trees, as the turn writer's are (`turn_facts`), since none is stored.
//! One writer call covers every part the turns since `seen` changed, and the store keeps each line with the last turn it covers, so the
//! page can tell a line a later turn made stale.

use crate::Mark;
use crate::outgoing::Clearing;
use crate::{CardStore, CardWriter, CheckFailed, SummarySetup};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write as _, sync::Mutex};
use studio_core::Studio;

/// The paths one turn changed in one worktree, which the shell places.
#[derive(Clone, Debug, PartialEq)]
pub struct TurnPaths {
    /// The turn's index in `Session::turns`.
    pub turn: usize,
    /// The worktree's root, which the paths are relative to.
    pub root: String,
    pub paths: Vec<String>,
}

/// A part the turns changed, as the shell's placement groups them: its changed paths, and the turns that changed them, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct PartGroup {
    pub part: String,
    pub paths: Vec<String>,
    pub turns: Vec<usize>,
}

/// One file's hunk in one turn, rebuilt from the turn's trees.
#[derive(Clone, Debug, PartialEq)]
pub struct TurnHunk {
    pub turn: usize,
    pub path: String,
    pub hunk: String,
}

/// What the behaviour-line writer reads: the parts the turns since `seen` changed, and their hunks.
#[derive(Clone, Debug, PartialEq)]
pub struct PartLinesRequest {
    pub session_id: String,
    pub groups: Vec<PartGroup>,
    pub hunks: Vec<TurnHunk>,
}

/// A part's behaviour line as stored and sent (`part_lines`): what the part does differently now, and the last turn it covers. A
/// later turn that changed the part makes it stale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartLine {
    pub part: String,
    pub line: String,
    /// The index of the last turn it covers, in `Session::turns`.
    pub turn: usize,
}

/// The writer's instructions for behaviour lines.
const PART_LINES: &str = concat!(
    r#"You write the behaviour lines of a coding agent's session, for the developer who runs it and builds his next idea on what each part of his program does now. For each part in the input, write one line: what that part does differently now, after the session's changes to it. Not what the agent did, and not activity ("Changed the panel", "Edited 4 files"): the behaviour a user or a caller of the part now sees, such as "Shows each touched part with one line of what it now does".

Answer from the input: each part by its id, the turns that changed it, and its hunks. Use only this input: do not use tools or read files. When a part's hunks show no change of behaviour (only tests, docs or renames), say so in its line, such as "Behaves as before; its tests cover the new rows".

"#,
    crate::explanation_language!(),
    r#"

Reply with one JSON object and nothing else:
{"lines": [{"part": string, "line": string}]}
- one entry per part of the input, with part exactly as the input names it;
- line: at most 14 words, present tense, one sentence; never a file name or path, never a number the input does not hold.
"#
);

impl crate::ClaudeWriter {
    /// The writer's run for `request`'s behaviour lines, at `setup`'s model and effort: per part its turns and its hunks, each part's
    /// hunks cut to its share of `MAX_CHANGE`.
    pub fn part_lines_request(
        &self,
        setup: &crate::SummarySetup,
        request: &PartLinesRequest,
    ) -> Result<crate::WriterRequest, CheckFailed> {
        let mut clearing = Clearing::default();
        let input = part_lines_input(request, &mut clearing)?;
        Ok(crate::WriterRequest {
            removed: clearing.removed(),
            ..self.request_with(Some(setup), Some(PART_LINES), &input)
        })
    }
}

/// The writer's input: each part with its turns and its hunks, oldest first, each checked whole, then each part's hunks cut to
/// its share of `MAX_CHANGE`.
fn part_lines_input(
    request: &PartLinesRequest,
    clearing: &mut Clearing,
) -> Result<String, CheckFailed> {
    let share = crate::MAX_CHANGE / request.groups.len().max(1);
    let mut input = String::new();
    for group in &request.groups {
        let turns: Vec<String> = group.turns.iter().map(|t| (t + 1).to_string()).collect();
        let hunks: String = (request.hunks.iter())
            .filter(|h| group.turns.contains(&h.turn) && group.paths.contains(&h.path))
            .map(|h| {
                let hunk = clearing.diff(&h.hunk)?;
                Ok(format!("--- turn {}: {}\n{hunk}\n", h.turn + 1, h.path))
            })
            .collect::<Result<_, _>>()?;
        let hunks = &hunks[..hunks.floor_char_boundary(share)];
        // Writing to a `String` cannot fail.
        writeln!(
            input,
            "<part id=\"{}\" turns=\"{}\">\n{hunks}</part>",
            group.part,
            turns.join(", ")
        )
        .ok();
    }
    Ok(input)
}

/// The lines of `reply`, one per part of `request` that it gives a line that is not empty, each with the last turn that changed the
/// part; a part the reply leaves out, or names twice, keeps the first.
fn lines_in(reply: &str, request: &PartLinesRequest) -> Result<Vec<PartLine>, String> {
    #[derive(Deserialize)]
    struct Reply {
        #[serde(default)]
        lines: Vec<Written>,
    }
    #[derive(Deserialize)]
    struct Written {
        part: String,
        line: String,
    }
    let head: String = reply.chars().take(300).collect();
    let reply: Reply = crate::read_object(reply).map_err(|e| match e {
        Some(e) => format!("the part lines reply does not parse ({e}): {head:?}"),
        None => format!("the part lines reply holds no JSON object: {head:?}"),
    })?;
    let lines: Vec<PartLine> = (request.groups.iter())
        .filter_map(|group| {
            let written = reply.lines.iter().find(|w| w.part == group.part)?;
            let line = written
                .line
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            (!line.is_empty()).then(|| PartLine {
                part: group.part.clone(),
                line,
                turn: group.turns.iter().copied().max().unwrap_or_default(),
            })
        })
        .collect();
    if lines.is_empty() {
        return Err(format!("the part lines reply holds no line: {head:?}"));
    }
    Ok(lines)
}

/// The behaviour lines of `request`'s parts from one call to `writer`, kept in `store` in place of each part's older line. Each problem
/// is one line for `log`. The store is not locked while the writer runs.
pub fn write_part_lines(
    store: &Mutex<CardStore>,
    writer: &(impl CardWriter + ?Sized),
    setup: &SummarySetup,
    request: &PartLinesRequest,
    since: Mark,
    mut log: impl FnMut(String),
) -> Option<Vec<PartLine>> {
    let lines = writer
        .part_lines(setup, request)
        .and_then(|reply| Ok(lines_in(&reply.text, request)?));
    match lines {
        Ok(lines) => {
            let mut store = store.lock().unwrap();
            if store.forgot_since(&request.session_id, since) {
                return None;
            }
            let kept = store.put_part_lines(&request.session_id, &lines);
            drop(store);
            if let Err(e) = kept {
                log(format!(
                    "save the part lines of {}: {e}",
                    request.session_id
                ));
            }
            Some(lines)
        }
        Err(line) => {
            log(format!("no part lines on {}: {line}", request.session_id));
            None
        }
    }
}

/// What the behaviour lines of turns `turns` (each its index and id) read: each turn's changed paths by worktree, and their hunks,
/// rebuilt from the turn's trees. A turn with no trees has none.
pub(crate) fn changed_in(
    core: &Mutex<Studio>,
    turns: &[(usize, String)],
    warn: &mut dyn FnMut(String),
) -> (Vec<TurnPaths>, Vec<TurnHunk>) {
    let (mut changed, mut hunks) = (Vec::new(), Vec::new());
    for (turn, id) in turns {
        let facts = crate::turn_facts(core, id, warn);
        let mut roots: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for fact in facts.files {
            roots
                .entry(fact.file.root)
                .or_default()
                .push(fact.file.path.clone());
            hunks.push(TurnHunk {
                turn: *turn,
                path: fact.file.path,
                hunk: fact.hunk,
            });
        }
        let paths = roots.into_iter().map(|(root, paths)| TurnPaths {
            turn: *turn,
            root,
            paths,
        });
        changed.extend(paths);
    }
    (changed, hunks)
}

//! The part catch-up (spec #378, ticket #391; read while it is written, spec #1229): one story, in the one-part PR brief's shape,
//! of everything that landed in one fogged part since Daniel last caught up. It reuses the PR brief's reply, budget, code checks,
//! claim check and retry; its facts, its instructions and its code-made pages are its own.
//!
//! Public API, in the order a caller meets it:
//! - `gather_catch_up` (`git` only) fills a `CatchUpSource`, plain data, so a test builds one by hand; the caller adds what it
//!   knows of each entry (its fog, its PR's stored brief);
//! - `build_catch_up_facts` turns it into the PR brief's `Facts`: the part's slice of the map and what changed in it, then each fog
//!   entry's title and, by rank, its text, then the part's most telling hunks;
//! - `CatchUpStore` keeps one catch-up per part, with the fog list it covers, and the records;
//! - `write_part_catch_up` does all of it with a `BriefWriter`, telling each `Draft` as it grows.

use crate::outgoing::{Clearing, add_up, pieces};
use crate::pr_brief::{
    Also, BUDGET, Brief, BriefRecord, BriefWriter, BudgetRecord, Chapter, CheckContext, Facts,
    FileDiff, Hop, INSTRUCTIONS, PartialFacts, PrMeta, PrSource, Shape, Step, TaggedTest,
    check_brief, cut_to, facts_block, flow_key, gather, gather_on_map, ids, norm_quote, object_in,
    prompt, prose_flags, section, split_diff, test_name,
};
use crate::pr_brief_check::{
    ClaimFlag, Stage, add_claim_flags, check_claims, labelled, retry_flagged,
};
use crate::turn_trees::NOT_KEPT;
use crate::{CallError, CheckFailed, Removed, log_removed, millis};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The stored catch-up's format version; a reader ignores fields it does not know.
pub const STORED_VERSION: u32 = 1;

/// One fog entry of the part: a commit, with its PR's title and body when it came from one (its landed commit carries them), else
/// its subject.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FogEntry {
    pub commit: String,
    pub pr: Option<u64>,
    pub title: String,
    pub body: String,
    /// Its fog is thick: it changed a law, a link, a flow or the part's paths. Read by the facts only, as the next three; never
    /// stored.
    #[serde(skip)]
    pub thick: bool,
    /// Why it fogs the part, in the fog's words.
    #[serde(skip)]
    pub why: Vec<String>,
    /// Each file it changed, with its lines added and removed.
    #[serde(skip)]
    pub files: Vec<(String, usize)>,
    /// Its PR's stored brief, whose steps about the part stand in for the PR's text.
    #[serde(skip)]
    pub brief: Option<Brief>,
}

/// Everything the facts builder reads, gathered.
#[derive(Clone, Debug, Default)]
pub struct CatchUpSource {
    /// The part's id.
    pub part: String,
    /// The fog list the catch-up covers: the commits of the part's fog entries, oldest first.
    pub fog: Vec<String>,
    pub entries: Vec<FogEntry>,
    /// `system-map.json` at the newest entry.
    pub map_text: String,
    /// `system-map.json` before the oldest entry, as Daniel last saw it; empty when there was none.
    pub map_before: String,
    /// The whole diff over the same range; the facts keep the part's own files.
    pub diff: String,
    /// Every `@law:` tag at the newest entry with its test, `changed` not yet set.
    pub tagged: Vec<TaggedTest>,
}

impl CatchUpSource {
    /// The source with each text checked whole, before the facts cut any of them. The diff is left to `pack`, which reads only
    /// the part's own files.
    fn cleared(&self, clearing: &mut Clearing) -> Result<CatchUpSource, CheckFailed> {
        let mut source = self.clone();
        for text in [&mut source.map_text, &mut source.map_before] {
            *text = clearing.text(text)?;
        }
        for entry in &mut source.entries {
            entry.title = clearing.text(&entry.title)?;
            entry.body = clearing.text(&entry.body)?;
            entry.why = clearing.texts(&entry.why)?;
            // A brief stored by an older version may hold what its facts did.
            for chapter in entry.brief.iter_mut().flat_map(|b| &mut b.chapters) {
                let steps = chapter.steps.iter_mut().flat_map(|s| [&mut s.h, &mut s.b]);
                for text in [&mut chapter.title, &mut chapter.gist]
                    .into_iter()
                    .chain(steps)
                {
                    *text = clearing.text(text)?;
                }
            }
        }
        for tagged in &mut source.tagged {
            tagged.test = test_name(&clearing.text(&tagged.test)?);
        }
        Ok(source)
    }
}

/// The catch-up's own head; the PR brief's step, figure and check rules follow it (from "A step:" on), so a fix to them reaches
/// catch-ups too.
const HEAD: &str = r#"You write a part catch-up: a short, stepped, plain-language story of what changed in ONE part of a system since its owner last caught up on it, for the system's owner. He directs AI agents that write the code; he does not read code. The story exists to keep his mental model of that part accurate: what it does now, how behaviour flows through it, what must stay true, what could break. It is not a changelog and not a file tour. The story plays on a map of the system: each step lights parts and may send a light along links.

You get FACTS, in the system prompt: the part's structure first (its slice of the SYSTEM MAP, what changed in it, and THE PART, with its laws, their tagged tests and the flows through it), then FOG ENTRIES, every PR or commit that landed in the part since he last caught up, oldest first, then a DIFF of the part's most telling code over that whole range. SHAPE says which part; follow it exactly.

SELECTION. Tell ONE story over all the entries, ordered by behaviour, never one step per entry or per commit. Find the part's central changes, the ones the owner would name. Apply the deletion test: "if this change were removed, would the part do something different for the owner?" Keep those; leave out plumbing, renames, test scaffolding, docs and anything that only moves code around. Choose, do not list.

EVIDENCE LADDER. Say only what the facts support, at the strength they support it:
- "a test tagged to law X covers ..." ONLY when THE PART marks one of law X's tagged tests "changed in the fog range", and then the step names that test in "covered_by"; otherwise you may still name the law, as "the map's law X says ...", but never claim a test covers this change;
- "the PR says ..." for anything only an entry's text states;
- otherwise leave it out. Do not hedge, do not guess, do not explain why something was left out.
Never write these words in your own prose: guarantee(s/d), ensure(s/d), cannot, can't, impossible, always works, never fails. Say what is covered, not what is promised.
Never mention in the story what you did not see or what was not sent. Put each gap you noticed in "unseen", one short line each.

FIGURES. A step that tells a state change (something goes from one state to another), an ordered flow (things happen one after another) or a before/after gives it the matching figure from "Figure kinds" below: "states", "sequence" or "compare". The figure shows only what the step's words say, with the facts' own names.

CITES. Every step has "cites": a list of {"from": "ENTRIES" | "MAP" | "DIFF" | "TESTS", "quote": "..."}, where quote is an exact phrase of 3 to 15 words copied from that section of FACTS. Code checks each quote; a step whose quote is not in the facts is marked unconfirmed.

Reply with ONE JSON object and nothing else:

{
  "chapters": [ { "steps": [ step, ... ], "behaviour": "story", "parts": [ "the part's id" ], "title": "at most 6 words", "gist": "required: the story's whole point in ONE plain sentence, at most 30 words, that the owner could say back from memory; it says only what the steps say" } ],
  "title": "a specific behaviour this part now does, the one claim the owner must recognise on the card, at most 9 words; never a generic summary such as \"Changes to the hook\", and never the same claim as the Now step's headline",
  "also": [ { "text": "what is different for the owner now, one plain sentence, at most 18 words", "prs": [ PR numbers ], "quote": "an exact phrase of 3 to 15 words from that entry" } ],
  "unseen": [ "a gap you noticed in the facts" ],
  "decisions": []
}

ORDER. Write the keys in the order above: the steps come first, since the owner reads each one as you finish it.

ALSO CHANGED. "also" lists up to 5 other changes in FOG ENTRIES that the story leaves out and the owner would want to know, most important first, never plumbing. The evidence rules above hold for each.

The one chapter is 2 or 3 steps: Before, Now, and at most one of Must stay true / Could break / Your turn. This overrides the brief's step counts below; "Not in the plan" does not apply, since a catch-up has no spec.

"#;

/// What follows the rules: the step code already wrote, how the entries sit in time, and how long to think. Asked in words, since
/// `claude -p`'s thinking settings did not shorten it (#1229's trials).
const TAIL: &str = r#"
TIME. FOG ENTRIES are numbered in the order they landed. The story's Before is the part as the owner last saw it: before entry 1, as the "before" values of MAP DIFF show it. An entry marked "retold by plotkeeper" is a summary, so never write "the PR says" for its wording. Its "Before this PR" line says which earlier entries changed the same files; use it for the story's Before only when none of those entries brought in what it describes, and otherwise tell the change from what came before them, or leave it out.

THINK BRIEFLY. Choose the central changes in a few short lines of thought, then start the reply at once. Do not draft the steps in your thoughts.
"#;

/// The catch-up's instructions: its head, then the PR brief's rules from "A step:" on, then the `Where` step code wrote and the tail.
fn instructions(where_step: &Step) -> String {
    let rules = INSTRUCTIONS
        .find("A step:")
        .map_or(INSTRUCTIONS, |at| &INSTRUCTIONS[at..]);
    let written = json!({ "k": where_step.k, "h": where_step.h, "b": where_step.b });
    format!(
        "{HEAD}{rules}\nWHERE IS WRITTEN. Code already wrote the story's first step, \"Where\", from the map, and the owner reads \
         it before yours:\n{written}\nDo not write a Where step and do not repeat it.\n{TAIL}"
    )
}

/// The files of `diff` the part owns, by the map's ownership (the union of the newest map and none else: the range's files
/// moved out of the part stay where the newest map puts them).
fn part_files(map: &system_map::Map, part: &str, paths: &[String]) -> Vec<String> {
    system_map::touched_for_map(map, paths)
        .parts
        .into_iter()
        .filter(|p| p.id == part)
        .flat_map(|p| p.files)
        .collect()
}

/// The most of MAP DIFF, in bytes.
const MAP_DIFF: usize = 12 << 10;
/// The longest text of a fog entry, in bytes, in each round: every entry gets a short one by rank before any gets a long one.
const TEXTS: [usize; 2] = [900, 2600];
/// A hunk this long or longer is never sent: it would take the room of several.
const HUNK: usize = 4000;

/// The writer's facts and the pages code writes itself.
struct Packed {
    facts: Facts,
    /// What landed and Where, read while the writer writes.
    opening: Vec<Step>,
    part_name: String,
}

/// Assembles the writer's facts inside the PR brief's `BUDGET`: the part's slice of the map and what changed in it, then the fog
/// entries, then the part's most telling hunks in the room left.
pub fn build_catch_up_facts(source: &CatchUpSource) -> Result<Facts, CallError> {
    let mut clearing = Clearing::default();
    let source = source.cleared(&mut clearing)?;
    pack(&source, clearing).map(|packed| packed.facts)
}

/// `build_catch_up_facts` of a `source` whose texts, its diff aside, `clearing` checked already.
fn pack(source: &CatchUpSource, mut clearing: Clearing) -> Result<Packed, CallError> {
    let map = system_map::parse_lenient(&source.map_text)?;
    // The map comes from git as it was committed, so a version 1 map is read converted.
    let mj = system_map::convert_value(&source.map_text)?;
    let part = source.part.as_str();
    let all = split_diff(&source.diff);
    let paths: Vec<String> = all.iter().map(|f| f.path.clone()).collect();
    let mine = part_files(&map, part, &paths);
    let files = split_diff(&clearing.diff(&own_diff(&source.diff, &all, &mine))?);
    let tagged = tagged_changes(&source.tagged, &all);
    let links = part_links(&mj, part);
    let flows = flows_through(&mj, &links);
    let now = slice(&mj, part);
    // A map before that does not read is as none: everything on the part is new to him.
    let before = system_map::convert_value(&source.map_before).unwrap_or_default();
    let changed = changes((&before, &slice(&before, part)), (&mj, &now));
    let all_parts = ids(&mj, "parts");
    // An order check only when a flow through the part changed.
    let flow_changed = |id: &str| changed.iter().any(|c| c.kind == "flow" && c.id == id);
    let flows_changed: BTreeMap<String, Vec<String>> = (flows.iter())
        .filter_map(|f| Some((f["id"].as_str().filter(|id| flow_changed(id))?, f)))
        .map(|(id, f)| (id.to_string(), flow_key(&mj, f, &all_parts)))
        .collect();
    let laws = law_lines(&mj, part, &links, &tagged);
    let landed = Landed::new(source, &mine);
    let mut map_diff: String = changed.iter().map(|c| format!("{}\n", c.text)).collect();
    if map_diff.is_empty() {
        map_diff = "none".into();
    }
    let mut sections: Vec<(String, String)> = vec![
        (
            "SHAPE (decided by code)".into(),
            format!(
                "part catch-up: a single story (one chapter with part \"story\") of 2 or 3 steps about part {part}, over {} fog entries, ordered by behaviour",
                source.entries.len()
            ),
        ),
        (
            "SYSTEM MAP".into(),
            format!(
                "(this part, its links, laws and flows, and the parts next to it, as they are now)\n{}",
                serde_json::to_string_pretty(&now).unwrap_or_default()
            ),
        ),
        (
            "MAP DIFF OVER THE FOG RANGE".into(),
            format!(
                "(only what concerns this part; \"before\" is the map as he last saw it)\n{}",
                cut_to(&map_diff, MAP_DIFF)
            ),
        ),
        (
            "THE PART".into(),
            part_section(&mj, part, &laws, &flows, &files),
        ),
    ];
    let room = BUDGET.saturating_sub(used(&sections) + 700);
    sections.push((
        "FOG ENTRIES".into(),
        cut_to(&landed.section(part, room), room),
    ));
    let room = BUDGET.saturating_sub(used(&sections) + 500);
    let (diff_text, note, mut budget) = fit_hunks(&files, &ids(&now, "laws"), room);
    sections.push(("DIFF NOT SENT".into(), note));
    sections.push(("DIFF".into(), diff_text.clone()));
    let text: String = sections.iter().map(|(n, t)| section(n, t)).collect();
    let text = clearing.text(&text)?;
    budget.total_bytes = text.len();
    budget.sections = sections
        .iter()
        .map(|(n, t)| (n.clone(), section(n, t).len()))
        .collect();

    let where_step = where_step(&mj, part, &links);
    let opening = vec![landed.page(part, files.len(), &changed), where_step.clone()];
    let required = vec![part.to_string()];
    let context = check_context(
        &mj,
        part,
        flows_changed.clone(),
        tagged,
        (text.clone(), diff_text),
    );
    let facts = Facts {
        text,
        shape: Shape {
            chapters: false,
            required,
            also: vec![],
            overview: false,
            flows_changed: flows_changed.into_keys().collect(),
        },
        budget,
        context,
        instructions: Some(instructions(&where_step)),
        guard: None,
        partial_facts: PartialFacts::default(),
        removed: clearing.removed(),
    };
    Ok(Packed {
        facts,
        opening,
        part_name: part_json(&mj, part)["name"].as_str().unwrap_or(part).into(),
    })
}

/// The files of `diff` that are `mine`, as they stand in it. `all`: its files, in its order.
fn own_diff(diff: &str, all: &[FileDiff], mine: &[String]) -> String {
    (pieces(diff, "\ndiff --git ").into_iter().zip(all))
        .filter(|(_, file)| mine.contains(&file.path))
        .map(|(text, _)| text)
        .collect()
}

/// What the code checks hold the reply to. `facts` and `diff`: what the writer saw of the range, the code apart, since a pick check's
/// test must be in it.
fn check_context(
    map: &Value,
    part: &str,
    flows_changed: BTreeMap<String, Vec<String>>,
    tagged: Vec<TaggedTest>,
    (facts, diff): (String, String),
) -> CheckContext {
    let required = vec![part.to_string()];
    CheckContext {
        facts,
        diff,
        chapters_mode: false,
        required: required.clone(),
        files: vec![],
        overview: false,
        parts: ids(map, "parts"),
        actors: ids(map, "actors"),
        links: ids(map, "links"),
        laws: ids(map, "laws"),
        flows: ids(map, "flows"),
        law_texts: items(map, "laws")
            .filter_map(|l| l["text"].as_str().map(str::to_lowercase))
            .collect(),
        flows_changed,
        tagged,
        spec_same_day: false,
        // Every part catch-up carries a gist (#397), whatever the part's tier; the window offers explain-back on Core parts only.
        core: required,
        any_length: true,
    }
}

/// The items of `map`'s list `key`.
fn items<'a>(map: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    map[key].as_array().into_iter().flatten()
}

fn part_json<'a>(map: &'a Value, part: &str) -> &'a Value {
    items(map, "parts")
        .find(|p| p["id"] == part)
        .unwrap_or(&Value::Null)
}

/// The map as it concerns `part`: the part whole, what is next to it by name and caption, and its links, laws and flows.
fn slice(map: &Value, part: &str) -> Value {
    let links = part_links(map, part);
    let near: BTreeSet<&str> = items(map, "links")
        .filter(|l| links.iter().any(|id| l["id"] == id.as_str()))
        .flat_map(|l| [&l["from"], &l["to"]])
        .filter_map(Value::as_str)
        .filter(|id| *id != part)
        .collect();
    let neighbours: Vec<Value> = items(map, "parts")
        .chain(items(map, "actors"))
        .filter(|p| p["id"].as_str().is_some_and(|id| near.contains(id)))
        .map(|p| json!({ "id": p["id"], "name": p["name"], "caption": p["caption"] }))
        .collect();
    let on_part = |on: &Value| on == part || links.iter().any(|id| on == id.as_str());
    json!({
        "parts": items(map, "parts").filter(|p| p["id"] == part).collect::<Vec<_>>(),
        "neighbours": neighbours,
        "links": items(map, "links").filter(|l| links.iter().any(|id| l["id"] == id.as_str())).collect::<Vec<_>>(),
        "laws": items(map, "laws").filter(|l| on_part(&l["on"])).collect::<Vec<_>>(),
        "flows": flows_through(map, &links),
    })
}

/// One item of the part's slice that differs between two maps, with each changed field before and now.
struct Change {
    kind: &'static str,
    id: String,
    text: String,
}

/// What differs between the part's two slices, each given after its whole map. An item in one slice alone is looked up in the other's
/// whole map: it may be there still and only not touch the part, which is a change of it and no removal.
fn changes(
    (all_before, before): (&Value, &Value),
    (all_now, now): (&Value, &Value),
) -> Vec<Change> {
    let mut out = Vec::new();
    for (list, kind) in [
        ("parts", "part"),
        ("links", "link"),
        ("laws", "law"),
        ("flows", "flow"),
    ] {
        let find = |map, id: &str| items(map, list).find(|x| x["id"] == id);
        for id in &ids(before, list) | &ids(now, list) {
            let text = match (find(all_before, &id), find(all_now, &id)) {
                (Some(was), Some(is)) if was == is => {
                    match (find(before, &id).is_some(), find(now, &id).is_some()) {
                        (true, true) => continue,
                        // A law on a link, or a flow over it, comes and goes with the link.
                        (_, here) => format!(
                            "{kind} {id} {} this part, itself unchanged: {is}",
                            if here {
                                "now concerns"
                            } else {
                                "no longer concerns"
                            }
                        ),
                    }
                }
                (Some(was), Some(is)) => {
                    let keys = |x: &Value| -> BTreeSet<String> {
                        x.as_object()
                            .into_iter()
                            .flat_map(|o| o.keys().cloned())
                            .collect()
                    };
                    let fields: String = (&keys(was) | &keys(is))
                        .iter()
                        .filter(|k| was[k.as_str()] != is[k.as_str()])
                        .map(|k| {
                            format!(
                                "\n  {k}\n    before: {}\n    now: {}",
                                was[k.as_str()],
                                is[k.as_str()]
                            )
                        })
                        .collect();
                    format!("{kind} {id} changed:{fields}")
                }
                (was, is) => format!(
                    "{kind} {id} {}: {}",
                    if is.is_some() { "added" } else { "removed" },
                    is.or(was).unwrap_or(&Value::Null)
                ),
            };
            out.push(Change { kind, id, text });
        }
    }
    out
}

/// The fog entries as the facts and the first page read them.
struct Landed<'a> {
    entries: &'a [FogEntry],
    /// Per entry, the part's files it changed and their lines added and removed.
    files: Vec<BTreeMap<&'a str, usize>>,
    /// The entries' places, the ones that matter most first: thick fog, then the most lines in the part.
    rank: Vec<usize>,
}

impl<'a> Landed<'a> {
    fn new(source: &'a CatchUpSource, mine: &[String]) -> Self {
        let entries = source.entries.as_slice();
        let files: Vec<BTreeMap<&str, usize>> = entries
            .iter()
            .map(|e| {
                (e.files.iter())
                    .filter(|(path, _)| mine.contains(path))
                    .map(|(path, lines)| (path.as_str(), *lines))
                    .collect()
            })
            .collect();
        let mut rank: Vec<usize> = (0..entries.len()).collect();
        rank.sort_by_key(|&i| (!entries[i].thick, Reverse(files[i].values().sum::<usize>())));
        Self {
            entries,
            files,
            rank,
        }
    }

    /// FOG ENTRIES in `room` bytes: every entry's title, oldest first, and the texts that fit, by rank.
    fn section(&self, part: &str, room: usize) -> String {
        let heads: Vec<String> = (0..self.entries.len()).map(|i| self.head(i)).collect();
        // Most of what the titles leave goes to the texts; the rest is the code's.
        let mut left = room.saturating_sub(heads.iter().map(String::len).sum()) / 10 * 7;
        let mut texts = vec![String::new(); self.entries.len()];
        for most in TEXTS {
            for &i in &self.rank {
                let text = short(&self.text(i, part), most);
                let more = text.len().saturating_sub(texts[i].len());
                if more > 0 && more <= left {
                    left -= more;
                    texts[i] = text;
                }
            }
        }
        heads
            .iter()
            .zip(&texts)
            .map(|(head, text)| match text.as_str() {
                "" => format!("{head}\n"),
                text => format!("{head}\n  {}\n", text.replace('\n', "\n  ")),
            })
            .collect()
    }

    fn head(&self, i: usize) -> String {
        let (e, n) = (&self.entries[i], self.entries.len());
        let from = match e.pr {
            Some(pr) => format!("PR #{pr}"),
            None => format!("commit {}, pushed with no PR:", short_commit(&e.commit)),
        };
        let lines: usize = self.files[i].values().sum();
        let why = e.why.join(", ");
        let why = &why[..why.floor_char_boundary(160)];
        let why = if why.is_empty() {
            String::new()
        } else {
            format!("; {why}")
        };
        format!(
            "- {}/{n} {from} {} [{lines} lines here{why}]",
            i + 1,
            e.title
        )
    }

    /// The entry's text: its PR's stored brief on the part, else the PR's or commit's own.
    fn text(&self, i: usize, part: &str) -> String {
        let e = &self.entries[i];
        (e.brief.as_ref())
            .and_then(|brief| retold(brief, part, &self.before(i)))
            .unwrap_or_else(|| own_text(&e.body))
    }

    /// When the entry's own "before" was: a brief tells it from the PR's base, which is often the middle of the fog range.
    fn before(&self, i: usize) -> String {
        let shared = |j: &usize| {
            let count = (self.files[*j].keys())
                .filter(|path| self.files[i].contains_key(*path))
                .count();
            (count > 0).then_some((count, *j))
        };
        let mut prior: Vec<(usize, usize)> = (0..i).filter_map(|j| shared(&j)).collect();
        prior.sort_by(|a, b| b.cmp(a));
        prior.truncate(4);
        prior.sort_by_key(|(_, j)| *j);
        let names: Vec<String> = (prior.iter())
            .map(|(_, j)| match self.entries[*j].pr {
                Some(pr) => format!("#{pr}"),
                None => short_commit(&self.entries[*j].commit).into(),
            })
            .collect();
        let at = format!(
            "Before this PR, at entry {} of {}, ",
            i + 1,
            self.entries.len()
        );
        if names.is_empty() {
            at + "with no earlier entry on the same files, so as he last saw it"
        } else {
            format!(
                "{at}already after {}, which changed the same files",
                names.join(", ")
            )
        }
    }

    /// The story's first page: how much landed, what it did to the part on the map, and the entries that matter most.
    fn page(&self, part: &str, files: usize, changed: &[Change]) -> Step {
        let on_map: Vec<String> = ["link", "law", "flow"]
            .iter()
            .filter_map(|kind| {
                let n = changed.iter().filter(|c| c.kind == *kind).count();
                (n > 0).then(|| counted(n, kind))
            })
            .collect();
        let own = changed.iter().any(|c| c.kind == "part");
        let map = match (on_map.is_empty(), own) {
            (true, false) => String::new(),
            (true, true) => " Its own text on the map changed too.".into(),
            (false, own) => format!(
                " On the map: {}{}.",
                on_map.join(", "),
                if own { " and its own text" } else { "" }
            ),
        };
        Step {
            k: LANDED.into(),
            h: format!("{} landed here", counted(self.entries.len(), "change")),
            b: format!("{} changed in this part.{map}", counted(files, "file")),
            on: vec![part.into()],
            list: (self.rank.iter().take(FEW))
                .map(|&i| {
                    let e = &self.entries[i];
                    let title = plain_title(&e.title);
                    match e.pr {
                        Some(pr) => format!("#{pr} {title}"),
                        None => format!("{title} ({}, no PR)", short_commit(&e.commit)),
                    }
                })
                .collect(),
            ..Step::default()
        }
    }
}

fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// A PR's title as the first page says it: without a commit type (`feat(map): `) and the issues it ends with (` (#12)`).
fn plain_title(title: &str) -> String {
    let mut said = title.trim();
    while let Some((rest, issue)) = said.rsplit_once(" (#")
        && (issue.strip_suffix(')')).is_some_and(|n| n.parse::<u64>().is_ok())
    {
        said = rest;
    }
    let kinds = [
        "feat", "fix", "docs", "test", "chore", "refactor", "perf", "ci", "build", "style",
    ];
    if let Some((kind, rest)) = said.split_once(": ")
        && kinds.contains(&kind.split(['(', '!']).next().unwrap_or(kind))
    {
        said = rest;
    }
    let mut letters = said.chars();
    (letters.next().into_iter().flat_map(char::to_uppercase))
        .chain(letters)
        .collect()
}

fn short_commit(commit: &str) -> &str {
    &commit[..commit.floor_char_boundary(7)]
}

/// `text` in at most `most` bytes, cut at a word.
fn short(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.into();
    }
    let head = &text[..text.floor_char_boundary(most)];
    format!("{} …", head.rsplit_once(' ').map_or(head, |(head, _)| head))
}

/// The steps of a PR's `brief` about `part` that its checks let stand, as an entry's text; none when it has none. `before` stands for
/// the label of its Before.
fn retold(brief: &Brief, part: &str, before: &str) -> Option<String> {
    let mut lines = Vec::new();
    for c in &brief.chapters {
        let steps: Vec<&Step> = (c.steps.iter())
            .filter(|s| s.flags.is_empty() && s.on.iter().any(|on| on == part))
            .collect();
        if steps.is_empty() && !c.parts.iter().any(|p| p == part) {
            continue;
        }
        let gist = if c.gist_flags.is_empty() { &c.gist } else { "" };
        lines.push(format!("{}: {gist}", c.title));
        for s in steps.iter().filter(|s| s.k != WHERE) {
            let k = if s.k == "Before" { before } else { &s.k };
            lines.push(format!("- {k}: {}. {}", s.h, s.b));
        }
    }
    let text = lines.join("\n").replace("<b>", "").replace("</b>", "");
    (!text.is_empty()).then(|| format!("retold by plotkeeper, not in the PR's words: {text}"))
}

/// A PR's or commit's own text without its sections on tests, checks and review, which tell nothing of the part, nor its trailers.
fn own_text(body: &str) -> String {
    let mut keep = true;
    let mut lines = Vec::new();
    for line in body.lines() {
        let line = line.trim_end();
        if line.starts_with('#') {
            keep = !of_the_work(line.trim_start_matches('#').trim());
        }
        let start = line.trim_start().to_lowercase();
        let after = |words: &[&str]| words.iter().find_map(|w| start.strip_prefix(w));
        // "Fixes #12", but not "Fixes the panel closing".
        let ends_issue = after(&["closes", "fixes", "part of"])
            .and_then(|rest| rest.trim_start_matches(':').split_whitespace().next())
            .is_some_and(|word| {
                let number = word.split('#').nth(1).unwrap_or_default();
                number.starts_with(|c: char| c.is_ascii_digit()) || word.starts_with("https://")
            });
        let trailer =
            ends_issue || after(&["co-authored-by", "claude-session", "🤖", "ci:"]).is_some();
        if keep && !trailer && !line.is_empty() {
            lines.push(line);
        }
    }
    lines.join("\n")
}

/// Whether a PR's section titled `title` tells how the work was tested and reviewed, not what changed.
fn of_the_work(title: &str) -> bool {
    let title = title.to_lowercase();
    let first = title
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("");
    matches!(
        first,
        "check"
            | "checks"
            | "test"
            | "tests"
            | "testing"
            | "verification"
            | "validation"
            | "ci"
            | "screenshot"
            | "screenshots"
    ) || title.starts_with("outside review")
        || title.starts_with("how to test")
        || title.starts_with("how it was test")
        || (title.starts_with("removed") && title.contains("test"))
}

/// The Where step, from the map: the part's name and caption, its purpose, and the light along its first links.
fn where_step(map: &Value, part: &str, links: &[String]) -> Step {
    let it = part_json(map, part);
    let name = it["name"].as_str().unwrap_or(part);
    let caption = it["caption"].as_str().unwrap_or_default();
    let mut letters = caption.chars();
    let first = letters.next();
    // "HTTP server" and "GitHub sync" keep their capitals.
    let name_like = (letters.clone())
        .take_while(|c| !c.is_whitespace())
        .any(char::is_uppercase);
    let caption: String = if name_like {
        caption.into()
    } else {
        (first.into_iter().flat_map(char::to_lowercase))
            .chain(letters)
            .collect()
    };
    Step {
        k: WHERE.into(),
        h: if caption.is_empty() {
            name.into()
        } else {
            format!("{name}: {caption}")
        },
        b: it["purpose"].as_str().unwrap_or_default().into(),
        on: vec![part.into()],
        hops: links
            .iter()
            .take(2)
            .map(|l| Hop(l.clone(), false))
            .collect(),
        ..Step::default()
    }
}

/// The pages code writes: first, second and last.
const LANDED: &str = "What landed";
const WHERE: &str = "Where";
const ALSO: &str = "Also changed";

/// The tagged tests, each marked by whether the range changed it (wherever the test lives).
fn tagged_changes(tagged: &[TaggedTest], all: &[FileDiff]) -> Vec<TaggedTest> {
    let mut tagged = tagged.to_vec();
    for t in &mut tagged {
        t.changed = all.iter().any(|fd| {
            fd.path == t.path
                && fd.hunks.iter().any(|h| {
                    (!t.test.is_empty() && h.contains(&t.test))
                        || h.contains(&format!("@law: {}", t.law))
                })
        });
    }
    tagged
}

/// The ids of the links with the part at an end.
fn part_links(mj: &serde_json::Value, part: &str) -> Vec<String> {
    mj["links"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["from"] == part || l["to"] == part)
        .filter_map(|l| l["id"].as_str().map(String::from))
        .collect()
}

/// The flows with a hop along one of `links`.
fn flows_through<'a>(mj: &'a serde_json::Value, links: &[String]) -> Vec<&'a serde_json::Value> {
    let through = |flow: &serde_json::Value| {
        flow["hops"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|h| links.iter().any(|k| h["link"] == k.as_str()))
    };
    mj["flows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| through(f))
        .collect()
}

/// One line per law on the part or one of its links, with its tagged tests.
fn law_lines(
    mj: &serde_json::Value,
    part: &str,
    links: &[String],
    tagged: &[TaggedTest],
) -> Vec<String> {
    mj["laws"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["on"] == part || links.iter().any(|k| l["on"] == k.as_str()))
        .map(|l| {
            let id = l["id"].as_str().unwrap_or("");
            let tests: Vec<String> = tagged
                .iter()
                .filter(|t| t.law == id)
                .map(|t| {
                    format!(
                        "{} in {} ({})",
                        t.test,
                        t.path,
                        if t.changed {
                            "changed in the fog range"
                        } else {
                            "not changed in the fog range"
                        }
                    )
                })
                .collect();
            format!(
                "{} ({}): {} [tagged tests: {}]",
                id,
                l["backing"].as_str().unwrap_or(""),
                l["text"].as_str().unwrap_or(""),
                if tests.is_empty() {
                    "none".into()
                } else {
                    tests.join("; ")
                }
            )
        })
        .collect()
}

/// THE PART: its name and text, its laws, the flows through it, and its files the range changed.
fn part_section(
    mj: &serde_json::Value,
    part: &str,
    laws: &[String],
    flows: &[&serde_json::Value],
    files: &[FileDiff],
) -> String {
    let pj = part_json(mj, part);
    let mut the_part = format!(
        "## {part} ({})\n{}\nlaws:\n  {}\nflows through it: {}\n",
        pj["name"].as_str().unwrap_or(""),
        system_map::part_text(pj),
        if laws.is_empty() {
            "none".into()
        } else {
            laws.join("\n  ")
        },
        if flows.is_empty() {
            "none".into()
        } else {
            flows
                .iter()
                .filter_map(|f| f["id"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
    for f in files {
        // Writing to a `String` cannot fail.
        writeln!(the_part, "- {} +{}/-{}", f.path, f.added, f.removed).ok();
    }
    the_part
}

/// The bytes the sections take in the facts.
fn used(sections: &[(String, String)]) -> usize {
    sections
        .iter()
        .map(|(n, t)| section(n, t).len())
        .sum::<usize>()
}

/// The part's most telling hunks in `room` bytes: the tests tagged with one of `laws`, then the code that explains itself most,
/// then the rest of the code by its size, then the other tests. Returns the diff sent, the note of what was not, and the
/// budget's counts.
fn fit_hunks(
    files: &[FileDiff],
    laws: &BTreeSet<String>,
    mut room: usize,
) -> (String, String, BudgetRecord) {
    let mut hunks = Vec::new();
    for (f, file) in files.iter().enumerate() {
        let test = file.path.contains("test");
        for hunk in &file.hunks {
            let added = hunk.lines().filter_map(|l| l.strip_prefix('+'));
            let (mut lines, mut told) = (0, 0);
            for line in added.map(str::trim_start) {
                lines += 1;
                let comment = ["///", "//!", "/**", "*", "#"];
                let says = comment.iter().any(|c| line.starts_with(c)) && !line.starts_with("#[");
                told += usize::from(says);
            }
            let law = laws
                .iter()
                .any(|law| hunk.contains(&format!("@law: {law}")));
            // The share of its bytes that explains it, in a whole number a sort can read.
            let telling = told * 1_000_000 / (hunk.len() + 200);
            let rank = match (law, test, told > 0) {
                (true, ..) => 0,
                (_, false, true) => 1,
                (_, false, false) => 2,
                (_, true, _) => 3,
            };
            let first = if rank == 2 { lines } else { telling };
            hunks.push(((rank, Reverse(first)), f, hunk));
        }
    }
    hunks.sort_by_key(|(rank, ..)| *rank);
    let mut sent = vec![0; files.len()];
    let mut diff = String::new();
    // A file whose contents are not kept has no hunk, only the line that says so.
    let hidden = (files.iter().flat_map(|f| f.header.lines())).filter(|l| l.starts_with(NOT_KEPT));
    for line in hidden {
        if line.len() < room {
            room -= line.len() + 1;
            diff += line;
            diff += "\n";
        }
    }
    for (_, f, hunk) in &hunks {
        let text = format!("--- {}\n{hunk}", files[*f].path);
        if hunk.len() < HUNK && text.len() <= room {
            room -= text.len();
            diff += &text;
            sent[*f] += 1;
        }
    }
    let count = |of: &dyn Fn(usize, usize) -> bool| {
        (files.iter().zip(&sent))
            .filter(|(f, n)| of(**n, f.hunks.len()))
            .count()
    };
    let budget = BudgetRecord {
        diff_bytes_full: files
            .iter()
            .map(|f| f.header.len() + f.hunks.iter().map(String::len).sum::<usize>())
            .sum(),
        files_sent: count(&|n, all| n == all),
        files_partial: count(&|n, all| n > 0 && n < all),
        files_cut: count(&|n, all| n == 0 && all > 0),
        ..BudgetRecord::default()
    };
    let total: usize = sent.iter().sum();
    let note = if total == hunks.len() {
        "nothing: the whole diff of the part is below".into()
    } else {
        format!(
            "{} of the part's {} hunks; do not guess what they hold. Below are law tests first, then the code that explains itself most",
            hunks.len() - total,
            hunks.len()
        )
    };
    (diff, note, budget)
}

/// The PR brief's code checks, plus the catch-up's own: its one story is 2 or 3 steps. Returns how many items are flagged.
pub fn check_catch_up(brief: &mut Brief, ctx: &CheckContext) -> usize {
    check_brief(brief, ctx);
    for c in &mut brief.chapters {
        let n = c.steps.len();
        if !(2..=3).contains(&n) {
            c.flags.push(format!("part catch-up: {n} steps"));
        }
    }
    brief.flagged()
}

// ---------------------------------------------------------------------------------------------------------------
// Keeping catch-ups.

/// A catch-up as stored: one per part of a project, with the fog list it covers. A reader ignores fields it does not know.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredCatchUp {
    #[serde(default)]
    pub version: u32,
    pub part: String,
    /// The commits of the part's fog entries it covers, oldest first: a fog list that differs makes it stale.
    #[serde(default)]
    pub fog: Vec<String>,
    #[serde(default)]
    pub written_at: u64,
    #[serde(default)]
    pub model: String,
    /// The writer saw only part of the part's diff.
    #[serde(default)]
    pub partial: bool,
    #[serde(default)]
    pub brief: Brief,
    /// Over more than `FEW` fog entries: the full fog list behind the first page's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<Summary>,
    /// What the write's calls lost to the secret check.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<Removed>,
}

/// The most fog entries the first page names; over more, the full list folds under them.
pub const FEW: usize = 5;

/// The full fog list, over more than `FEW` entries: each entry's PR and title, not its body.
fn summary(entries: &[FogEntry]) -> Option<Summary> {
    (entries.len() > FEW).then(|| Summary {
        line: String::new(),
        entries: entries
            .iter()
            .map(|e| FogEntry {
                commit: e.commit.clone(),
                pr: e.pr,
                title: e.title.clone(),
                ..FogEntry::default()
            })
            .collect(),
    })
}

/// The full fog list of a long catch-up, oldest first. `line`: what a catch-up stored before #1229 said of it, empty since.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub line: String,
    #[serde(default)]
    pub entries: Vec<FogEntry>,
}

/// A catch-up while it is written (#1229): what can be read of it so far.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Draft {
    /// When its write started, which tells one write of a fog list from the next.
    pub started: u64,
    /// The call that runs now.
    pub stage: Stage,
    /// The steps the retry rewrites now, by their place in the story.
    pub fixing: Vec<usize>,
    /// The story so far, its steps as first written: the title and the gist come with the stored one.
    pub catch_up: StoredCatchUp,
}

/// The catch-ups and their records in a project's data folder: `part-catch-ups/`, one file per part, and
/// `part-catch-up-records.jsonl`, in the PR brief's record format.
#[derive(Clone)]
pub struct CatchUpStore {
    dir: PathBuf,
}

impl CatchUpStore {
    pub fn open(data: &Path) -> std::io::Result<Self> {
        let dir = data.join("part-catch-ups");
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    fn path(&self, part: &str) -> PathBuf {
        let name: String = part
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.dir.join(format!("{name}.json"))
    }

    /// The catch-up of `part`, whatever fog list it covers.
    pub fn get(&self, part: &str) -> Option<StoredCatchUp> {
        serde_json::from_slice::<StoredCatchUp>(&std::fs::read(self.path(part)).ok()?)
            .ok()
            .filter(|c| c.part == part)
    }

    /// Writes `catch_up`, through a temporary file so a crash leaves the old one.
    pub fn put(&self, catch_up: &StoredCatchUp) -> std::io::Result<()> {
        let path = self.path(&catch_up.part);
        let text = serde_json::to_vec_pretty(catch_up).map_err(std::io::Error::other)?;
        studio_workbench::write_atomic(&path, &text)
    }

    pub fn record(&self, record: &BriefRecord) -> std::io::Result<()> {
        let mut line = serde_json::to_string(record).map_err(std::io::Error::other)?;
        line.push('\n');
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("part-catch-up-records.jsonl"))?
            .write_all(line.as_bytes())
    }

    /// The records written so far, oldest first.
    pub fn records(&self) -> Vec<BriefRecord> {
        std::fs::read_to_string(self.dir.join("part-catch-up-records.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The entry.

/// Writes the catch-up of `source`'s part: code writes its first pages, the writer its story, read as it comes; then one claim
/// check of the whole story and the PR brief's one retry of what failed. `told` hears the draft each time it can be read further
/// and as each call starts; `log` one line per problem that does not stop the write. A claim check that gives nothing twice stops
/// it, so nothing is stored as checked that was not.
pub fn write_part_catch_up(
    writer: &(impl BriefWriter + ?Sized),
    model: &str,
    source: &CatchUpSource,
    store: &CatchUpStore,
    mut log: impl FnMut(String),
    mut told: impl FnMut(&Draft),
) -> Result<StoredCatchUp, CallError> {
    let mut clearing = Clearing::default();
    let source = &source.cleared(&mut clearing)?;
    let Packed {
        facts,
        opening,
        part_name,
    } = pack(source, clearing)?;
    log_removed(&facts.removed);
    let story = |steps: &[Step]| Chapter {
        behaviour: "story".into(),
        parts: vec![source.part.clone()],
        steps: (opening.iter().chain(steps)).cloned().collect(),
        ..Chapter::default()
    };
    let mut draft = first_draft(model, source, &facts, story(&[]));
    told(&draft);
    let asked = Instant::now();
    let mut reply =
        writer.write_heard(model, &facts_block(&facts), &prompt(&facts), &mut |text| {
            let steps = ours(closed_steps(text));
            let shown = &mut draft.catch_up.brief;
            if opening.len() + steps.len() > shown.chapters[0].steps.len() {
                // The code checks put right what they can (an order check's answer), so a step read now is the one stored.
                let mut read = Brief {
                    chapters: vec![Chapter {
                        steps,
                        ..Chapter::default()
                    }],
                    ..Brief::default()
                };
                check_catch_up(&mut read, &facts.context);
                shown.chapters = vec![unflagged(story(&read.chapters[0].steps))];
                told(&draft);
            }
        })?;
    reply.usage.duration_ms = asked.elapsed().as_millis() as u64;
    reply.usage.role = "writer".into();
    let (mut brief, lines) = read_story(&reply.text)?;
    check_catch_up(&mut brief, &facts.context);
    brief.also = also_lines(lines, source, &facts.context);
    let mut record = BriefRecord {
        pr: 0,
        head: source.fog.last().cloned().unwrap_or_default(),
        at: millis(),
        shape: format!("part catch-up of {}", source.part),
        budget: facts.budget.clone(),
        flags: brief.all_flags(),
        calls: vec![reply.usage],
        removed: facts.removed.clone(),
        ..BriefRecord::default()
    };
    add_up(&mut record.removed, &reply.removed);

    // What the code checks flagged shows once the write has ended, with what came of it.
    let first = unflagged(story(&brief.chapters[0].steps));
    if first.steps.len() < draft.catch_up.brief.chapters[0].steps.len() {
        return Err("the writer started over and wrote fewer steps than were read".into());
    }
    draft.catch_up.brief.chapters = vec![first];
    draft.stage = Stage::Checking;
    told(&draft);
    let (claims, also) = check_story(writer, model, &facts, &mut brief, &mut record, &mut log)?;
    draft.fixing = (brief.chapters[0].steps.iter().enumerate())
        .filter(|(_, s)| !s.flags.is_empty())
        .map(|(i, _)| opening.len() + i)
        .collect();
    retry_flagged(
        writer,
        model,
        &facts,
        &facts.context,
        &mut brief,
        claims,
        &mut record,
        &mut log,
        &mut |stage| {
            draft.stage = stage;
            told(&draft);
        },
    )?;

    let chapter = &mut brief.chapters[0];
    chapter.steps.iter_mut().for_each(drawable);
    chapter.steps = story(&chapter.steps).steps;
    chapter
        .steps
        .push(also_page(&source.part, &part_name, also));
    let stored = StoredCatchUp {
        written_at: millis(),
        brief,
        removed: record.removed.clone(),
        ..draft.catch_up
    };
    store
        .put(&stored)
        .map_err(|e| format!("keep the catch-up of {}: {e}", stored.part))?;
    if let Err(e) = store.record(&finished(record, &stored)) {
        log(format!("record the catch-up of {}: {e}", stored.part));
    }
    Ok(stored)
}

/// `chapter` without its steps' flags.
fn unflagged(mut chapter: Chapter) -> Chapter {
    chapter.steps.iter_mut().for_each(|s| s.flags.clear());
    chapter
}

/// The draft as its write starts: `opening`, the pages code wrote.
fn first_draft(model: &str, source: &CatchUpSource, facts: &Facts, opening: Chapter) -> Draft {
    Draft {
        started: millis(),
        stage: Stage::Writing,
        fixing: vec![],
        catch_up: StoredCatchUp {
            version: STORED_VERSION,
            part: source.part.clone(),
            fog: source.fog.clone(),
            written_at: 0,
            model: model.to_string(),
            partial: facts.budget.files_cut + facts.budget.files_partial > 0,
            brief: Brief {
                chapters: vec![opening],
                ..Brief::default()
            },
            summary: summary(&source.entries),
            removed: vec![],
        },
    }
}

/// The one claim check of the whole story, asked once more when it gives nothing: what it found, marked on `brief`, and the `also`
/// lines that hold. One that does not is left out: it is not worth a rewrite he would wait for.
fn check_story(
    writer: &(impl BriefWriter + ?Sized),
    model: &str,
    facts: &Facts,
    brief: &mut Brief,
    record: &mut BriefRecord,
    log: &mut impl FnMut(String),
) -> Result<(Vec<ClaimFlag>, Vec<Also>), CallError> {
    let first = check_claims(writer, model, facts, brief, record);
    let claims = match first {
        Err(CallError::Failed(why)) => {
            log(format!(
                "{}, its claim check asked again: {why}",
                record.shape
            ));
            check_claims(writer, model, facts, brief, record)
        }
        first => first,
    }
    .map_err(|error| match error {
        CallError::Failed(why) => format!("the claim check gave nothing: {why}").into(),
        not_sent @ CallError::NotSent(_) => not_sent,
    })?;
    let none = BTreeSet::new();
    record.claim_flags_before = labelled(&claims, &none);
    add_claim_flags(brief, &claims, &none);
    let mut also = std::mem::take(&mut brief.also);
    also.retain(|a| a.flags.is_empty());
    Ok((claims, also))
}

/// The write's record with what it stored.
fn finished(mut record: BriefRecord, stored: &StoredCatchUp) -> BriefRecord {
    record.at = stored.written_at;
    record.flags_after = stored.brief.all_flags();
    let unconfirmed = |s: &&Step| (s.flags.iter()).any(|f| f == crate::pr_brief_check::UNCONFIRMED);
    record.unconfirmed = stored.brief.steps().filter(unconfirmed).count();
    record
}

// ---------------------------------------------------------------------------------------------------------------
// Reading the story.

/// The steps a reply holds whole so far, of its first chapter: each one is there as soon as its last brace is.
fn closed_steps(text: &str) -> Vec<Step> {
    let Some((_, rest)) = text.split_once("\"steps\"") else {
        return vec![];
    };
    let Some((_, mut rest)) = rest.split_once('[') else {
        return vec![];
    };
    let mut steps = Vec::new();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        let mut read = serde_json::Deserializer::from_str(rest).into_iter::<Step>();
        let Some(Ok(step)) = read.next() else {
            return steps;
        };
        steps.push(step);
        rest = &rest[read.byte_offset()..];
    }
}

/// The writer's steps as they are shown: without a Where, which code wrote, and with nothing the page could not draw.
fn ours(mut steps: Vec<Step>) -> Vec<Step> {
    steps.retain(|s| s.k != WHERE);
    for step in &mut steps {
        step.flags.clear();
        drawable(step);
    }
    steps
}

/// The longest figure label its box holds, in characters: two more than the writer is asked for.
const LABEL: usize = 20;

/// Leaves out a figure with a label its box would not hold: the words already say what it shows.
fn drawable(step: &mut Step) {
    let fits = |label: &String| label.chars().count() <= LABEL;
    if let Some(fig) = &step.fig
        && !(fig.items.iter().all(|i| fits(&i.label))
            && fig.before.iter().chain(&fig.after).all(fits))
    {
        step.fig = None;
    }
}

/// A line of the reply's `also`.
#[derive(Deserialize)]
struct AlsoLine {
    text: String,
    #[serde(default)]
    prs: Vec<u64>,
    #[serde(default)]
    quote: String,
}

/// The reply's story, as one chapter of the writer's steps, and its `also` lines. A line that does not read is left out.
fn read_story(text: &str) -> Result<(Brief, Vec<AlsoLine>), String> {
    let mut reply: Value = object_in(text)?;
    let also = match reply.as_object_mut().and_then(|r| r.remove("also")) {
        Some(Value::Array(lines)) => lines,
        _ => vec![],
    };
    let mut brief: Brief = serde_json::from_value(reply)
        .map_err(|e| format!("the reply's JSON does not read: {e}"))?;
    // A catch-up ratifies nothing, has no overview, and tells one story.
    brief.decisions.clear();
    brief.overview.clear();
    brief.chapters.truncate(1);
    for c in &mut brief.chapters {
        c.steps = ours(std::mem::take(&mut c.steps));
    }
    if brief.steps().next().is_none() {
        return Err("the reply has no steps".into());
    }
    let also = also
        .into_iter()
        .filter_map(|line| serde_json::from_value(line).ok());
    Ok((brief, also.take(5).collect()))
}

/// The `also` lines that pass the code checks, each naming its PRs: its quote is in the facts and its words are allowed.
fn also_lines(lines: Vec<AlsoLine>, source: &CatchUpSource, ctx: &CheckContext) -> Vec<Also> {
    let facts = norm_quote(&ctx.facts);
    lines
        .into_iter()
        .filter(|line| {
            let quote = norm_quote(&line.quote);
            let mut flags = Vec::new();
            prose_flags(&line.text, ctx, &mut flags);
            !line.text.is_empty() && !quote.is_empty() && facts.contains(&quote) && flags.is_empty()
        })
        .map(|line| {
            let prs: Vec<String> = (line.prs.iter())
                .filter(|pr| source.entries.iter().any(|e| e.pr == Some(**pr)))
                .map(|pr| format!("#{pr}"))
                .collect();
            Also {
                line: if prs.is_empty() {
                    line.text
                } else {
                    format!("{} ({})", line.text, prs.join(", "))
                },
                ..Also::default()
            }
        })
        .collect()
}

/// The story's last page. It is there with nothing to list too, so the end of the story never moves.
fn also_page(part: &str, name: &str, also: Vec<Also>) -> Step {
    Step {
        k: ALSO.into(),
        h: format!("Also changed in {name}"),
        b: if also.is_empty() {
            format!("This story may leave changes out. \u{201c}{LANDED}\u{201d} lists them all.")
        } else {
            String::new()
        },
        on: vec![part.into()],
        list: also.into_iter().map(|a| a.line).collect(),
        ..Step::default()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Gathering: git only.

/// The longest a read of the repository may take.
const GIT_LIMIT: Duration = Duration::from_secs(30);

fn git(repo: &Path, args: &[&str], input: &str) -> Result<String, String> {
    use studio_workbench::run::{RunError, git_args, run_until_with_input};
    let ran = run_until_with_input(&mut git_args(repo, args), input.as_bytes(), GIT_LIMIT);
    let out = ran.map_err(|e| match e {
        RunError::Start(e) => format!("git did not run: {e}"),
        RunError::Failed(out) => format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ),
        e => format!("git {args:?} {e}"),
    })?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// What `git` gives for the catch-up of `part` over `fog` (its fog entries' commits, oldest first) in `repo`: the map at the
/// newest and before the oldest, the whole diff between them, the tagged tests, and each entry's text and files. `passed_map` is
/// the map the server measures, which places the catch-up when its newest entry has no map.
pub fn gather_catch_up(
    repo: &Path,
    part: &str,
    fog: &[String],
    passed_map: Option<&str>,
) -> Result<CatchUpSource, String> {
    let (base, newest) = range_of(repo, fog)?;
    let pr = gather(repo, &base, newest, PrMeta::default(), passed_map)?;
    // No map before the oldest entry: everything on the part is new. A passed map placed it: it has no diff, as in a PR brief.
    let map_before = git(
        repo,
        &["show", &format!("{base}:{}", system_map::MAP_FILE)],
        "",
    )
    .ok()
    .or_else(|| {
        passed_map
            .filter(|_| pr.map_note.is_some())
            .map(String::from)
    })
    .unwrap_or_default();
    source_of(repo, part, fog, pr, map_before)
}

/// [`gather_catch_up`] of a part of `map`, a map no commit holds: it places every entry, whatever map the commits have.
pub fn gather_catch_up_on(
    repo: &Path,
    part: &str,
    fog: &[String],
    map: &str,
) -> Result<CatchUpSource, String> {
    let (base, newest) = range_of(repo, fog)?;
    let pr = gather_on_map(repo, &base, newest, map)?;
    source_of(repo, part, fog, pr, map.into())
}

/// What a catch-up over `fog` compares: the oldest entry's parent and the newest entry.
fn range_of<'a>(repo: &Path, fog: &'a [String]) -> Result<(String, &'a str), String> {
    let (Some(oldest), Some(newest)) = (fog.first(), fog.last()) else {
        return Err("the part has no fog".into());
    };
    // A root commit has no parent, so the empty tree stands in.
    let base = git(repo, &["rev-parse", &format!("{oldest}^")], "")
        .or_else(|_| git(repo, &["hash-object", "-t", "tree", "--stdin"], ""))?;
    Ok((base.trim().to_string(), newest))
}

/// The source of the catch-up of `part` over `fog`, whose range `pr` holds.
fn source_of(
    repo: &Path,
    part: &str,
    fog: &[String],
    pr: PrSource,
    map_before: String,
) -> Result<CatchUpSource, String> {
    // One read for every entry: a long fog list took over a second with two reads each. A merge commit is read against its first
    // parent, as the fog walks it.
    let log = git(
        repo,
        &[
            "log",
            "--no-walk=unsorted",
            "--stdin",
            "--first-parent",
            "-m",
            "--no-renames",
            "--numstat",
            "-z",
            "--format=%x01%H%x02%s%x02%b%x03",
        ],
        &(fog.join("\n") + "\n"),
    )?;
    let mut read: BTreeMap<&str, FogEntry> = (log.split('\u{1}').filter_map(read_entry)).collect();
    let entries = fog
        .iter()
        .map(|commit| {
            read.remove(commit.as_str())
                .ok_or_else(|| format!("git log says nothing of {commit}"))
        })
        .collect::<Result<_, _>>()?;
    Ok(CatchUpSource {
        part: part.to_string(),
        fog: fog.to_vec(),
        entries,
        map_text: pr.map_text,
        map_before,
        diff: pr.diff,
        tagged: pr.tagged,
    })
}

/// One record of `gather_catch_up`'s log: the commit, its subject, its body, then its files with their lines.
fn read_entry(record: &str) -> Option<(&str, FogEntry)> {
    let (head, files) = record.split_once('\u{3}')?;
    let mut head = head.splitn(3, '\u{2}');
    let (commit, subject, body) = (head.next()?, head.next()?, head.next()?);
    let (pr, title) = studio_workbench::landed_pr(subject, body)
        .map_or((None, subject), |(number, title)| (Some(number), title));
    let files = files.split('\0').filter_map(|line| {
        let mut line = line.trim_start().splitn(3, '\t');
        let lines = |n: &str| n.parse::<usize>().unwrap_or(0); // A binary file's is "-".
        let changed = lines(line.next()?) + lines(line.next()?);
        Some((line.next()?.to_string(), changed))
    });
    Some((
        commit,
        FogEntry {
            commit: commit.into(),
            pr,
            title: title.trim_end().into(),
            body: body.trim_end().into(),
            files: files.collect(),
            ..FogEntry::default()
        },
    ))
}

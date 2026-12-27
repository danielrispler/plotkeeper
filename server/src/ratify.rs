//! Ratifying (spec danielrispler/plotkeeper#334, ticket #343): Daniel accepts or overturns what a PR changed on the map and what its
//! agent decided. Two kinds of item, both read by code: each map or law change, from the map's diff, keyed by (PR, kind, map id);
//! each decision of the brief's `decisions`, keyed by (PR, decision id). Ratifying never blocks anything: the merged map is in
//! effect at once, and the record only says Daniel has looked.
//!
//! The state is `ratify.json` in the data folder, per project: when the project's first run was (`since`) and a record per decided
//! item. No record means ratified for anything that landed on or before `since`, and "not yet ratified" for anything after. A record
//! of state `pending` marks an item not yet ratified by hand, whenever it landed: that is how Daniel's own file keeps the two laws #295
//! left open, with no logic here naming them. A reader ignores what it does not know, and a missing field has its default, so an
//! older or newer build reads the file.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Mutex,
};
use studio_understanding::pr_brief::{ImportSite, LinkEvidence, Loosening};

mod loosenings;

pub const FILE: &str = "ratify.json";
pub const DECISION: &str = "decision";

/// The map's kinds of item, as `system-map.json` names their lists.
const KINDS: [(&str, &str); 6] = [
    ("parts", "part"),
    ("zones", "zone"),
    ("actors", "actor"),
    ("links", "link"),
    ("laws", "law"),
    ("flows", "flow"),
];

/// What Daniel decided about an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Decided {
    Accepted,
    Overturned,
    /// Not yet ratified, whenever it landed: written by hand.
    Pending,
    /// A state a newer build wrote: read as no record, and written back as it was.
    Unknown(String),
}

impl From<String> for Decided {
    fn from(state: String) -> Self {
        match state.as_str() {
            "accepted" => Decided::Accepted,
            "overturned" => Decided::Overturned,
            "pending" => Decided::Pending,
            _ => Decided::Unknown(state),
        }
    }
}

impl From<Decided> for String {
    fn from(state: Decided) -> Self {
        match state {
            Decided::Accepted => "accepted".into(),
            Decided::Overturned => "overturned".into(),
            Decided::Pending => "pending".into(),
            Decided::Unknown(state) => state,
        }
    }
}

impl Decided {
    fn is_unknown(&self) -> bool {
        matches!(self, Decided::Unknown(_))
    }
}

/// One item of a PR: `kind` is a map kind (`part`, `zone`, `actor`, `link`, `law`, `flow`) or `decision`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub pr: u64,
    pub kind: String,
    pub id: String,
}

impl Item {
    pub fn new(pr: u64, kind: &str, id: &str) -> Item {
        Item {
            pr,
            kind: kind.into(),
            id: id.into(),
        }
    }
    /// The one string an item is known by.
    pub fn key(&self) -> String {
        format!("{}/{}/{}", self.pr, self.kind, self.id)
    }
}

/// A decided item in the file. `text` is what the item said when it was decided, so it can still be shown when a rewritten brief no
/// longer holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub pr: u64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub id: String,
    pub state: Decided,
    /// When, in seconds since 1970.
    #[serde(default)]
    pub at: u64,
    #[serde(default)]
    pub text: String,
    /// Fields a newer build wrote: kept when this build writes the file.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Record {
    fn item(&self) -> Item {
        Item::new(self.pr, &self.kind, &self.id)
    }
}

/// One project's ratifying.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// When the project's first run was; what landed on or before it is ratified without a record. 0 until the first run.
    #[serde(default)]
    pub since: u64,
    #[serde(default)]
    pub records: Vec<Record>,
}

/// Where an item stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Landed before the first run, with no record.
    Ratified,
    Accepted,
    Overturned,
    NotYet,
}

impl Project {
    fn record(&self, item: &Item) -> Option<&Record> {
        self.records
            .iter()
            .rev()
            .find(|r| r.item() == *item && !r.state.is_unknown())
    }

    /// When `item` was accepted; none when its record says otherwise, or it has none.
    pub(crate) fn accepted_at(&self, item: &Item) -> Option<u64> {
        self.record(item)
            .filter(|record| record.state == Decided::Accepted)
            .map(|record| record.at)
    }

    /// `landed` is when the item's PR landed on the default branch, none while it is open.
    pub fn status(&self, item: &Item, landed: Option<u64>) -> Status {
        match self.record(item).map(|r| r.state.clone()) {
            Some(Decided::Accepted) => Status::Accepted,
            Some(Decided::Overturned) => Status::Overturned,
            Some(Decided::Pending) => Status::NotYet,
            _ if landed.is_some_and(|at| at <= self.since) => Status::Ratified,
            _ => Status::NotYet,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The file.

/// The project's state in `file`; a missing or unreadable file, or one of an older format, is an empty state.
pub fn read(file: &Path, project: &str) -> Project {
    crate::json_file::read_project(file, project)
}

/// Serialises the writes, so two changes never lose one another.
static WRITING: Mutex<()> = Mutex::new(());

/// Changes `project`'s state in `file`, keeping the other projects' and any fields this build does not know.
fn update(
    file: &Path,
    project: &str,
    change: impl FnOnce(&mut Project),
) -> Result<Project, String> {
    Ok(crate::json_file::update_json_file(
        file,
        "ratify.json",
        &WRITING,
        project,
        change,
        |whole| whole["version"] = 1.into(),
    )?)
}

/// Records the first run of `project` (once), so everything that landed before it counts as ratified.
pub fn start(file: &Path, project: &str, now: u64) -> Result<Project, String> {
    let known = read(file, project);
    if known.since != 0 {
        return Ok(known);
    }
    update(file, project, |p| {
        if p.since == 0 {
            p.since = now;
        }
    })
}

/// Records Daniel's decision on `item`, replacing an earlier record of it.
pub fn decide(
    file: &Path,
    project: &str,
    item: &Item,
    state: Decided,
    text: &str,
    now: u64,
) -> Result<Project, String> {
    update(file, project, |p| {
        p.records.retain(|r| r.item() != *item);
        p.records.push(Record {
            pr: item.pr,
            kind: item.kind.clone(),
            id: item.id.clone(),
            state,
            at: now,
            text: text.into(),
            extra: BTreeMap::new(),
        });
    })
}

pub fn file() -> Result<PathBuf, String> {
    let home = std::env::home_dir().ok_or("no home folder")?;
    Ok(studio_hook::data_dir(&home).join(FILE))
}

/// Now, in Unix seconds, as ratify, staleness and the map keep time.
pub fn now() -> u64 {
    studio_workbench::clock::now_ms() / 1000
}

// ---------------------------------------------------------------------------------------------------------------
// Reading the map's diff.

/// One map change of a PR.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapItem {
    pub kind: String,
    pub id: String,
    /// `added`, `changed` or `removed`.
    pub change: String,
    /// What the item says, in words.
    pub text: String,
    /// What a changed item said before, in the same words; none for an added or removed one. The Map text review reads it, so
    /// a law whose text stayed is not reviewed again.
    #[serde(skip)]
    pub was: Option<String>,
    /// Old beside new, for a part, a zone or a link.
    pub detail: Option<Detail>,
    /// The id of the mark the item's Ratify row lights on the Map diff (#643): `part:<id>`, `zone:<id>`, `actor:<id>`, `law:<id>`, or for a link
    /// the line it is drawn on, `line:<end>|<end>` in sorted order; none for a flow, which the map does not draw.
    pub mark: Option<String>,
}

/// The import sites behind an added link, and the head they were read at, where each site's snippet is read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Evidence {
    pub head: String,
    pub sites: Vec<ImportSite>,
}

/// Joins the brief's stored link evidence, read at `head`, to the rows of the links it adds; a removed or changed link, and an
/// added one with no evidence stored, keep none. Rows read at an open PR's head `read_at` other than `head` (a push since the
/// brief was written) keep none either, since the new head's imports may differ; a landed PR's rows (`None`) keep the join.
pub fn with_evidence(
    rows: &mut [Row],
    read_at: Option<&str>,
    head: &str,
    evidence: &[LinkEvidence],
) {
    if read_at.is_some_and(|at| at != head) {
        return;
    }
    for row in rows
        .iter_mut()
        .filter(|row| row.kind == "link" && row.change == "added")
    {
        row.evidence = evidence
            .iter()
            .find(|e| e.link == row.id && !e.sites.is_empty())
            .map(|e| Evidence {
                head: head.to_string(),
                sites: e.sites.clone(),
            });
    }
}

/// One text before and after a change: none on the side that has no item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Words {
    pub before: Option<String>,
    pub after: Option<String>,
}

/// What a part, a zone or a link said before and after, for the brief's ratify step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "lowercase")]
pub enum Detail {
    Part(PartDetail),
    Link(LinkDetail),
    Zone(ZoneDetail),
}

/// A part's name, purpose, caption and zone, its held items matched by name, and the patterns its own `paths` gained and lost.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartDetail {
    pub name: Words,
    pub purpose: Words,
    pub caption: Words,
    /// The name of the zone the part is in on each side (#838), empty when it is in none; a zone the map does not list is named by
    /// its id.
    pub zone: Words,
    pub holds: Vec<HeldDetail>,
    pub paths_added: Vec<String>,
    pub paths_removed: Vec<String>,
}

/// A held item, by its name: its text before and after (none before when added, none after when removed) and its `paths` change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeldDetail {
    pub name: String,
    pub text: Words,
    pub paths_added: Vec<String>,
    pub paths_removed: Vec<String>,
}

/// A zone's name, caption and purpose before and after (#838).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneDetail {
    pub name: Words,
    pub caption: Words,
    pub purpose: Words,
}

/// A link's kind and reason before and after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkDetail {
    pub kind: Words,
    pub reason: Words,
    /// `from to to` before and after, only when the link's ends swapped (spec #634, Q6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Words>,
}

fn field<'a>(item: &'a Value, name: &str) -> &'a str {
    item[name].as_str().unwrap_or_default()
}

fn words(kind: &str, item: &Value) -> String {
    match kind {
        "law" => field(item, "text").into(),
        "link" => format!("{} to {}", field(item, "from"), field(item, "to")),
        "flow" => field(item, "name").into(),
        _ => field(item, "name").into(),
    }
}

/// What of an item counts as a change: a part's `tier` is Daniel's to set, never a change of the system. Its `zone` counts (#838).
fn significant(kind: &str, item: &Value) -> Value {
    let mut item = item.clone();
    if kind == "part"
        && let Some(object) = item.as_object_mut()
    {
        object.remove("tier");
    }
    item
}

/// The name of the zone `part` is in on `map`: empty when it is in none, its id when `zones` does not list it (a version 2 map from
/// before zones, whose `zone` is free text).
fn zone_name(map: &Value, part: &Value) -> String {
    let id = field(part, "zone");
    let mut listed = map["zones"].as_array().into_iter().flatten();
    match listed.find(|zone| !id.is_empty() && zone["id"] == id) {
        Some(zone) => field(zone, "name").to_string(),
        None => id.to_string(),
    }
}

/// The zone part `before`, on `old`, and `after`, on `new`, are in, by name. A part still in the same zone names it by its new name on
/// both sides: a rename is the zone's change, not the part's.
fn zone_change(maps: [&Value; 2], before: Option<&Value>, after: Option<&Value>) -> Words {
    let stayed = before
        .zip(after)
        .is_some_and(|(was, now)| was["zone"] == now["zone"]);
    let named_on = |map: &Value, part: Option<&Value>| part.map(|part| zone_name(map, part));
    Words {
        before: if stayed {
            named_on(maps[1], after)
        } else {
            named_on(maps[0], before)
        },
        after: named_on(maps[1], after),
    }
}

/// The text of `name` on each side that has the item.
fn words_of(before: Option<&Value>, after: Option<&Value>, name: &str) -> Words {
    let side = |item: Option<&Value>| item.map(|item| field(item, name).to_string());
    Words {
        before: side(before),
        after: side(after),
    }
}

/// The patterns of `paths` on each side: those only `after` has, then those only `before` has.
fn paths_change(before: Option<&Value>, after: Option<&Value>) -> (Vec<String>, Vec<String>) {
    let list = |item: Option<&Value>| -> Vec<String> {
        item.and_then(|item| item["paths"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|p| Some(p.as_str()?.to_string()))
            .collect()
    };
    let (was, now) = (list(before), list(after));
    let only =
        |of: &[String], not: &[String]| of.iter().filter(|p| !not.contains(p)).cloned().collect();
    (only(&now, &was), only(&was, &now))
}

/// A part's held items on each side, matched by name (a name held twice, by its n-th time): the new side's in its order, then
/// those it removed.
fn holds_change(before: Option<&Value>, after: Option<&Value>) -> Vec<HeldDetail> {
    let list = |part: Option<&Value>| -> Vec<Value> {
        part.and_then(|part| part["holds"].as_array())
            .cloned()
            .unwrap_or_default()
    };
    let (was, now) = (list(before), list(after));
    let find = |among: &[Value], name: &str, n: usize| {
        among
            .iter()
            .filter(|h| field(h, "name") == name)
            .nth(n)
            .cloned()
    };
    // Each name with how many times it came before, on the new side and then on the old.
    let numbered = |items: &[Value]| -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for held in items {
            let name = field(held, "name").to_string();
            let n = out.iter().filter(|(seen, _)| *seen == name).count();
            out.push((name, n));
        }
        out
    };
    let mut names = numbered(&now);
    for key in numbered(&was) {
        if !names.contains(&key) {
            names.push(key);
        }
    }
    names
        .into_iter()
        .map(|(name, n)| {
            let (old, new) = (find(&was, &name, n), find(&now, &name, n));
            let (paths_added, paths_removed) = paths_change(old.as_ref(), new.as_ref());
            HeldDetail {
                text: words_of(old.as_ref(), new.as_ref(), "text"),
                name,
                paths_added,
                paths_removed,
            }
        })
        .collect()
}

/// A link's `from to to` on each side, when its ends swapped; none otherwise.
fn swapped(before: Option<&Value>, after: Option<&Value>) -> Option<Words> {
    let (was, now) = (before?, after?);
    let ends = |link: &Value| {
        (
            field(link, "from").to_string(),
            field(link, "to").to_string(),
        )
    };
    let ((a, b), (c, d)) = (ends(was), ends(now));
    (a != c && a == d && b == c).then(|| Words {
        before: Some(format!("{a} to {b}")),
        after: Some(format!("{c} to {d}")),
    })
}

/// The id of the mark `item` of `kind` lights on the Map diff (`MapItem::mark`).
fn mark_of(kind: &str, item: &Value) -> Option<String> {
    match kind {
        "part" | "zone" | "actor" | "law" => Some(format!("{kind}:{}", field(item, "id"))),
        "link" => crate::map_diff::ends(item).map(|[a, b]| format!("line:{a}|{b}")),
        _ => None,
    }
}

/// Old beside new for a part, a zone or a link, on the maps `old` and `new`; none for another kind.
fn detail(
    kind: &str,
    maps: [&Value; 2],
    before: Option<&Value>,
    after: Option<&Value>,
) -> Option<Detail> {
    let (paths_added, paths_removed) = paths_change(before, after);
    match kind {
        "part" => Some(Detail::Part(PartDetail {
            name: words_of(before, after, "name"),
            purpose: words_of(before, after, "purpose"),
            caption: words_of(before, after, "caption"),
            zone: zone_change(maps, before, after),
            holds: holds_change(before, after),
            paths_added,
            paths_removed,
        })),
        "zone" => Some(Detail::Zone(ZoneDetail {
            name: words_of(before, after, "name"),
            caption: words_of(before, after, "caption"),
            purpose: words_of(before, after, "purpose"),
        })),
        "link" => Some(Detail::Link(LinkDetail {
            kind: words_of(before, after, "kind"),
            reason: words_of(before, after, "reason"),
            direction: swapped(before, after),
        })),
        _ => None,
    }
}

/// The map items a change from `old` to `new` made, read from the two maps by code. A version 1 side is converted first, so its
/// `description` is its purpose. A side that is missing or does not read gives nothing: nothing can be told apart.
pub fn map_items(old: Option<&str>, new: Option<&str>) -> Vec<MapItem> {
    let (Some(old), Some(new)) = (old, new) else {
        return vec![];
    };
    let read = |text: &str| system_map::convert_value(text).ok();
    let (Some(old), Some(new)) = (read(old), read(new)) else {
        return vec![];
    };
    let list = |map: &Value, key: &str| -> BTreeMap<String, Value> {
        map[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| Some((item["id"].as_str()?.to_string(), item.clone())))
            .collect()
    };
    let mut found = vec![];
    for (key, kind) in KINDS {
        let (before, after) = (list(&old, key), list(&new, key));
        for (id, item) in &after {
            let change = match before.get(id) {
                None => "added",
                Some(was) if significant(kind, was) != significant(kind, item) => "changed",
                Some(_) => continue,
            };
            found.push(MapItem {
                kind: kind.into(),
                id: id.clone(),
                change: change.into(),
                text: words(kind, item),
                was: before.get(id).map(|was| words(kind, was)),
                detail: detail(kind, [&old, &new], before.get(id), Some(item)),
                mark: mark_of(kind, item),
            });
        }
        for (id, item) in &before {
            if !after.contains_key(id) {
                found.push(MapItem {
                    kind: kind.into(),
                    id: id.clone(),
                    change: "removed".into(),
                    text: words(kind, item),
                    was: None,
                    detail: detail(kind, [&old, &new], Some(item), None),
                    mark: mark_of(kind, item),
                });
            }
        }
    }
    found
}

// ---------------------------------------------------------------------------------------------------------------
// What the brief offers.

/// One row of the brief's ratify step.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub pr: u64,
    pub kind: String,
    pub id: String,
    pub text: String,
    /// `added`, `changed` or `removed` for a map item; empty for a decision.
    pub change: String,
    pub status: Status,
    /// Old beside new, for a part or a link.
    pub detail: Option<Detail>,
    /// For a link the PR adds, the import sites behind it, stored on its brief when it was written (#499).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Evidence>,
    /// The id of the mark the row lights on the Map diff (`MapItem::mark`); none for a decision or a flow.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
}

/// The items of PR `pr`: its map changes, then its decisions (`(id, text)` from its brief), then the decisions Daniel decided that a
/// rewrite of the brief no longer holds, which keep their record and show the text they had.
pub fn rows(
    project: &Project,
    pr: u64,
    map: &[MapItem],
    decisions: &[(String, String)],
    landed: Option<u64>,
) -> Vec<Row> {
    let row = |kind: &str,
               id: &str,
               text: &str,
               change: &str,
               detail: Option<Detail>,
               mark: Option<String>| {
        let item = Item::new(pr, kind, id);
        Row {
            pr,
            kind: kind.into(),
            id: id.into(),
            text: text.into(),
            change: change.into(),
            status: project.status(&item, landed),
            detail,
            evidence: None,
            mark,
        }
    };
    let mut rows: Vec<Row> = map
        .iter()
        .map(|m| {
            row(
                &m.kind,
                &m.id,
                &m.text,
                &m.change,
                m.detail.clone(),
                m.mark.clone(),
            )
        })
        .collect();
    rows.extend(
        decisions
            .iter()
            .map(|(id, text)| row(DECISION, id, text, "", None, None)),
    );
    for record in &project.records {
        let missing = record.pr == pr
            && record.kind == DECISION
            && !record.state.is_unknown()
            && !decisions.iter().any(|(id, _)| *id == record.id);
        if missing && !rows.iter().any(|r| r.kind == DECISION && r.id == record.id) {
            rows.push(row(DECISION, &record.id, &record.text, "", None, None));
        }
    }
    rows
}

// ---------------------------------------------------------------------------------------------------------------
// The map's changes in git.

use crate::map::{CheckFailed, Refs, checked_git, compared_with, default_ref, git};
use studio_workbench::run::RunError;

/// An item the part sheet says is not yet ratified.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pending {
    pub pr: u64,
    pub kind: String,
    pub id: String,
}

/// `12` for a squash-merge subject `Title (#12)`.
fn pr_of(subject: &str) -> Option<u64> {
    let (_, number) = subject.trim().strip_suffix(')')?.rsplit_once(" (#")?;
    number.parse().ok()
}

pub(crate) struct Landed {
    pub(crate) commit: String,
    /// Its first parent; empty for a root commit, and for the oldest one a shallow clone has.
    first_parent: String,
    pub(crate) at: u64,
    pub(crate) pr: Option<u64>,
}

/// The first-parent commits of `reference`, newest first; none when git does not answer.
pub(crate) fn first_parents(
    repo: &Path,
    reference: &str,
    max: usize,
    number: fn(&str) -> Option<u64>,
) -> Vec<Landed> {
    checked_first_parents(repo, reference, max, number).unwrap_or_default()
}

/// [`first_parents`], telling a git that did not answer.
fn checked_first_parents(
    repo: &Path,
    reference: &str,
    max: usize,
    number: fn(&str) -> Option<u64>,
) -> Result<Vec<Landed>, CheckFailed> {
    let max_count = format!("--max-count={max}");
    let log = checked_git(
        repo,
        reference,
        &[
            "log",
            "--first-parent",
            &max_count,
            "--format=%H%x09%P%x09%ct%x09%s",
            reference,
        ],
    )?;
    Ok(log
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(4, '\t');
            Some(Landed {
                commit: parts.next()?.into(),
                first_parent: parts.next()?.split(' ').next()?.into(),
                at: parts.next()?.parse().ok()?,
                pr: number(parts.next()?),
            })
        })
        .collect())
}

/// What git said of the map at a commit.
pub(crate) enum MapRead {
    /// The map's text.
    Read(String),
    /// Git answered that the commit has no map: its tree does not list the file.
    Absent,
    /// Git did not answer: it did not start, ran past its limit, or failed to show a map the tree lists.
    Unanswered,
}

impl MapRead {
    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            MapRead::Read(text) => Some(text),
            MapRead::Absent | MapRead::Unanswered => None,
        }
    }
}

/// The map at `commit`, for a caller that goes on without a read git did not answer.
pub(crate) fn map_at(repo: &Path, commit: &str) -> MapRead {
    match checked_map_at(repo, commit) {
        Ok(Some(text)) => MapRead::Read(text),
        Ok(None) => MapRead::Absent,
        Err(_) => MapRead::Unanswered,
    }
}

/// The text of the map at `commit`, none when it has no map. A `git show` that exits non-zero is either an answer (the commit has
/// no map) or a failed read (an object out of reach), so the tree is asked which.
pub(crate) fn checked_map_at(repo: &Path, commit: &str) -> Result<Option<String>, CheckFailed> {
    let map = format!("{commit}:{}", system_map::MAP_FILE);
    let failed = match checked_git(repo, commit, &["show", &map]) {
        Ok(text) => return Ok(Some(text)),
        Err(failed) => failed,
    };
    if let CheckFailed::Git {
        error: RunError::Failed(_),
        ..
    } = &failed
    {
        let listed = ["ls-tree", "--name-only", commit, "--", system_map::MAP_FILE];
        if checked_git(repo, commit, &listed)?.is_empty() {
            return Ok(None);
        }
    }
    Err(failed)
}

/// The changes cache's file in the data folder.
pub(crate) const CHANGES_FILE: &str = "ratify-changes.json";

/// The map items each commit changed, by repository and commit (`changes_of`), kept for the server's life on `App` and, for
/// the one `App` holds, on disk in the data folder (`ratify-changes.json`, #1082), so a restart reads no landed commit's map again.
/// A commit's changes never change, so an entry never expires.
#[derive(Default)]
pub(crate) struct ChangesCache {
    /// Where it is kept; `None` keeps it in memory only.
    file: Option<PathBuf>,
    known: Mutex<Changes>,
}

/// What `ratify-changes.json` holds: each repository's commits' items.
#[derive(Default, Serialize, Deserialize)]
struct StoredChanges {
    #[serde(default)]
    repos: BTreeMap<String, BTreeMap<String, Vec<StoredItem>>>,
}

/// An item as kept, with the old text the page is not sent.
#[derive(Serialize, Deserialize)]
struct StoredItem {
    #[serde(flatten)]
    item: MapItem,
    #[serde(default)]
    was: Option<String>,
}

/// The entries, read from the file at the first lookup, and whether a lookup added one since the last save.
#[derive(Default)]
struct Changes {
    loaded: bool,
    entries: HashMap<(String, String), Vec<MapItem>>,
    added: bool,
}

impl ChangesCache {
    /// The cache kept in `file`.
    pub(crate) fn at(file: PathBuf) -> Self {
        ChangesCache {
            file: Some(file),
            known: Mutex::default(),
        }
    }

    fn get(&self, key: &(String, String)) -> Option<Vec<MapItem>> {
        let mut known = self.known.lock().unwrap();
        self.load(&mut known);
        known.entries.get(key).cloned()
    }

    fn insert(&self, key: (String, String), items: Vec<MapItem>) {
        let mut known = self.known.lock().unwrap();
        self.load(&mut known);
        known.entries.insert(key, items);
        known.added = true;
    }

    /// Reads the file once per server life; an unreadable one reads as empty.
    fn load(&self, known: &mut Changes) {
        if known.loaded {
            return;
        }
        known.loaded = true;
        let Some(file) = &self.file else { return };
        let stored: StoredChanges = std::fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        for (repo, commits) in stored.repos {
            for (commit, items) in commits {
                let items = items
                    .into_iter()
                    .map(|stored| MapItem {
                        was: stored.was,
                        ..stored.item
                    })
                    .collect();
                known.entries.insert((repo.clone(), commit), items);
            }
        }
    }

    /// [`ChangesCache::write`], for a caller that goes on without it: a failed write is logged.
    pub(crate) fn save(&self) {
        if let Err(why) = self.write() {
            log::warn!("ratify: keep the landed commits' changes: {why}");
        }
    }

    /// Whether the file has every entry.
    fn is_saved(&self) -> bool {
        self.file.is_none() || !self.known.lock().unwrap().added
    }

    /// Writes the file when a lookup added an entry since the last write that worked, atomically.
    #[allow(
        clippy::significant_drop_tightening,
        reason = "the file is written under the lock, so two saves never write an older set over a newer one"
    )]
    fn write(&self) -> Result<(), String> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let mut known = self.known.lock().unwrap();
        if !known.added {
            return Ok(());
        }
        let mut stored = StoredChanges::default();
        for ((repo, commit), items) in &known.entries {
            let items = items
                .iter()
                .map(|item| StoredItem {
                    item: item.clone(),
                    was: item.was.clone(),
                })
                .collect();
            stored
                .repos
                .entry(repo.clone())
                .or_default()
                .insert(commit.clone(), items);
        }
        crate::json_file::write_json(file, CHANGES_FILE, &stored)?;
        known.added = false;
        Ok(())
    }

    /// Whether `key` is kept, for the tests.
    #[cfg(test)]
    fn has(&self, key: &(String, String)) -> bool {
        self.get(key).is_some()
    }
}

/// The map items `commit` changed, from its map and its parent's. A commit never changes, so the answer is kept once git
/// answered both reads, a map that is absent included; a read git did not answer may work the next time, so it is read again.
fn changes_of(cache: &ChangesCache, repo: &Path, commit: &str) -> Vec<MapItem> {
    changes_of_in(cache, &repo.display().to_string(), commit, |at| {
        map_at(repo, at)
    })
}

/// `changes_of` over `cache`, with `read` reading the map at a commit from git.
fn changes_of_in(
    cache: &ChangesCache,
    repo: &str,
    commit: &str,
    read: impl Fn(&str) -> MapRead,
) -> Vec<MapItem> {
    let key = (repo.to_string(), commit.to_string());
    if let Some(known) = cache.get(&key) {
        return known;
    }
    let old = read(&format!("{commit}^"));
    let new = read(commit);
    let found = map_items(old.text(), new.text());
    if !matches!(old, MapRead::Unanswered) && !matches!(new, MapRead::Unanswered) {
        cache.insert(key, found.clone());
    }
    found
}

/// What the brief of PR `number` offers from the map: when the PR has landed, its landed commit's changes and when it landed;
/// while it is open, the change from where its head left the default branch to its head, landing never.
pub(crate) fn pr_changes(
    cache: &ChangesCache,
    repo: &Path,
    number: u64,
    open_head: Option<&str>,
) -> (Vec<MapItem>, Option<u64>) {
    pr_changes_in(cache, repo, number, open_head, WALK)
}

/// How many first-parent commits of the default branch are read for what landed.
pub(crate) const WALK: usize = 500;

fn pr_changes_in(
    cache: &ChangesCache,
    repo: &Path,
    number: u64,
    open_head: Option<&str>,
    walk: usize,
) -> (Vec<MapItem>, Option<u64>) {
    let Some((reference, _)) = default_ref(repo) else {
        return (vec![], None);
    };
    if let Some(head) = open_head {
        let items = git(repo, &["merge-base", &reference, head])
            .map(|base| map_items(map_at(repo, &base).text(), map_at(repo, head).text()))
            .unwrap_or_default();
        return (items, None);
    }
    let log = first_parents(repo, &reference, walk, crate::stop_rules::merge_number);
    let cut_short = log.len() >= walk;
    match log.into_iter().find(|l| l.pr == Some(number)) {
        Some(l) => {
            let items = changes_of(cache, repo, &l.commit);
            cache.save();
            (items, Some(l.at))
        }
        // Not in a walk that was cut short: it may have landed long ago. Not in the whole log: it has not landed (a draft, a
        // closed one, one no lookup has seen), so its items are not ratified.
        None if cut_short => (vec![], Some(0)),
        None => (vec![], None),
    }
}

/// The commits whose map changes wait for a decision: the PRs that landed on the default branch, up to its commit in `refs`, after the
/// project's first run.
fn waiting(repo: &Path, refs: &Refs, project: &Project) -> Result<Vec<Landed>, CheckFailed> {
    let Some(tip) = refs.commit() else {
        return Ok(vec![]);
    };
    // Keep the sheet's squash-only rule. Reading an old merge must not create pending items. Commit times do not only grow along the
    // first-parent line (a rebase or a backdated commit), so an old one is passed over, not the end of the walk.
    let mut landed = checked_first_parents(repo, tip, WALK, pr_of)?;
    landed.retain(|landed| landed.at > project.since && landed.pr.is_some());
    Ok(landed)
}

/// The items not yet ratified, for the part sheet: those marked so by hand, and the map changes of the PRs that landed on the default
/// branch after the project's first run and have no record. It reads no commit's map: whether every such commit's changes are known
/// and saved comes with it, and [`read_changes`] reads the others.
pub(crate) fn pending(
    cache: &ChangesCache,
    repo: &Path,
    refs: &Refs,
    project: &Project,
) -> (Vec<Pending>, bool) {
    let mut seen = std::collections::HashSet::new();
    let mut found = vec![];
    let mut add = |item: Item| {
        if seen.insert(item.key()) {
            found.push(Pending {
                pr: item.pr,
                kind: item.kind,
                id: item.id,
            });
        }
    };
    for r in &project.records {
        if r.state == Decided::Pending && r.kind != DECISION {
            add(r.item());
        }
    }
    if !refs.is_answered() {
        return (found, false);
    }
    let Ok(waiting) = waiting(repo, refs, project) else {
        return (found, false);
    };
    let mut known = cache.is_saved();
    for landed in waiting {
        let Some(pr) = landed.pr else { continue };
        let Some(changes) = cache.get(&(repo.display().to_string(), landed.commit)) else {
            known = false;
            continue;
        };
        for change in changes {
            let item = Item::new(pr, &change.kind, &change.id);
            if project.status(&item, Some(landed.at)) == Status::NotYet {
                add(item);
            }
        }
    }
    (found, known)
}

/// Reads the map changes [`pending`] does not know yet, up to the first git that does not answer; what was read before it is kept. What
/// cannot be saved fails it too.
pub(crate) fn read_changes(
    cache: &ChangesCache,
    repo: &Path,
    refs: &Refs,
    project: &Project,
) -> Result<(), CheckFailed> {
    let read = waiting(repo, refs, project)?
        .into_iter()
        .try_for_each(|landed| {
            let key = (repo.display().to_string(), landed.commit.clone());
            if cache.get(&key).is_some() {
                return Ok(());
            }
            let old = match compared_with(repo, &landed.commit, &landed.first_parent) {
                Some(parent) => checked_map_at(repo, &parent)?,
                None => None,
            };
            let new = checked_map_at(repo, &landed.commit)?;
            cache.insert(key, map_items(old.as_deref(), new.as_deref()));
            Ok(())
        });
    let saved = cache.write();
    read.and(saved.map_err(CheckFailed::Save))
}

/// What a PR's head says of its map, stored with its brief.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HeadCheck {
    pub link_evidence: Vec<LinkEvidence>,
    pub map_problems: Vec<String>,
    pub loosenings: Vec<Loosening>,
}

/// What `head` says of its map: loosenings attributed to Ratify items, the import sites behind each link it adds to the map at
/// `base` (#499, spec #477 "When it is computed"), and the check's problems, kept for every PR, not only one that adds a link. It
/// reads `head` in commit mode, so an import the PR did not edit counts and the working tree is never read. Only an `import` link has
/// evidence: a run-time link has none, even beside an import edge between the same parts, and neither has a removed link in v1. A
/// head with no map has nothing. An untrusted head (a PR not by Daniel's login) is checked without its toolchain file.
pub fn head_check(repo: &Path, base: &str, head: &str, trusted: bool) -> HeadCheck {
    let (old, new) = (map_at(repo, base), map_at(repo, head));
    let Some(map) = new
        .text()
        .and_then(|text| system_map::convert_value(text).ok())
    else {
        return HeadCheck::default();
    };
    let report = system_map::check_at(repo, head, trusted);
    let links = map["links"].as_array().cloned().unwrap_or_default();
    let items = map_items(old.text(), new.text());
    let loosenings = loosenings::attributed(repo, base, head, trusted, old.text(), &map, &items);
    let link_evidence = items
        .into_iter()
        .filter(|item| item.kind == "link" && item.change == "added")
        .filter_map(|item| {
            let id = item.id;
            let link = links
                .iter()
                .find(|link| field(link, "id") == id && field(link, "kind") == "import")?;
            let edge = report
                .edges
                .iter()
                .find(|e| e.from == field(link, "from") && e.to == field(link, "to"))?;
            let mut sites: Vec<ImportSite> = Vec::new();
            for site in edge.pairs.iter().flat_map(|pair| &pair.sites) {
                let site = ImportSite {
                    file: site.file.clone(),
                    line: site.line,
                };
                if !sites.contains(&site) {
                    sites.push(site);
                }
            }
            Some(LinkEvidence { link: id, sites })
        })
        .collect();
    HeadCheck {
        link_evidence,
        map_problems: report.problems,
        loosenings,
    }
}

/// The lines of an import site's snippet on each side of its line.
const AROUND: usize = 4;

/// An import site's code, read from the commit its evidence was read at (#499): the lines around it, numbered from `first`, and
/// the site's own line to mark, none when the site has no line, which shows the file's first lines.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SiteSnippet {
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub first: u32,
    pub lines: Vec<String>,
}

/// The snippet of `file` at `line` as commit `head` holds it, read with `git cat-file blob <head>:<file>`, not from the PR's diff, so an
/// import the PR did not edit shows too. `head` must be a commit's hex name.
pub fn site_snippet(
    repo: &Path,
    head: &str,
    file: &str,
    line: Option<u32>,
) -> Result<SiteSnippet, String> {
    if head.len() < 7 || !head.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("a site is read at a commit's hex name".into());
    }
    // `cat-file blob`, not `show`: a directory, or an empty `file` (the root), is a tree, which `show` would list.
    let text = git(repo, &["cat-file", "blob", &format!("{head}:{file}")])?;
    let all: Vec<&str> = text.lines().collect();
    let at = line.map_or(1, |n| n as usize);
    let first = at.saturating_sub(AROUND).max(1);
    let end = (at + AROUND).max(first + 2 * AROUND).min(all.len());
    Ok(SiteSnippet {
        file: file.to_string(),
        line,
        first: first as u32,
        lines: all
            .get(first - 1..end)
            .unwrap_or_default()
            .iter()
            .map(ToString::to_string)
            .collect(),
    })
}

/// `site_snippet` of PR head `head` in `project`, for the brief's ratify step.
pub fn ratify_site(
    project: String,
    head: String,
    file: String,
    line: Option<u32>,
) -> Result<SiteSnippet, String> {
    site_snippet(Path::new(&project), &head, &file, line)
}

/// None withholds the entire step for a caught-up past story. An empty list
/// still lets Guard with a law or the head's map check bring the step.
pub fn pr_ratify(
    app: &crate::App,
    project: String,
    number: u64,
    landed: Option<String>,
) -> Result<Option<Vec<Row>>, String> {
    let prs = &app.prs;
    let mine = start(&file()?, &project, now())?;
    let open = prs.open_head(&project, number);
    let store = crate::pr_briefs::store_of(&project);
    let state = crate::map::state_file()?;
    pr_rows(
        &app.changes,
        &project,
        mine,
        number,
        open.as_deref(),
        landed.as_deref().map(|commit| (commit, state.as_path())),
        store.as_ref(),
    )
}

pub(crate) fn pr_rows(
    cache: &ChangesCache,
    project: &str,
    mut mine: Project,
    number: u64,
    open: Option<&str>,
    landing: Option<(&str, &Path)>,
    store: Option<&studio_understanding::pr_brief::BriefStore>,
) -> Result<Option<Vec<Row>>, String> {
    let repo = Path::new(project);
    let stored_for =
        |commit| crate::pr_briefs::stored_for(repo, store?, number, open.is_some(), commit);
    let (map, landed, stored) = if let Some((commit, state)) = landing {
        let (_, at) = crate::history::landed(repo, number, commit)?;
        let stored = stored_for(Some(commit));
        if stored.as_ref().is_some_and(|b| b.head == commit) {
            let user = crate::map::read_user(state, project);
            // On the map the brief's parts are of, as `finish_chapter` clears them, or on the one on screen, which may own files that
            // one does not.
            let unread = [crate::map::read_team, crate::map::read_map]
                .iter()
                .any(|read| {
                    let source = read(repo).source.unwrap_or_default();
                    !crate::fog::unread_parts(&user, &source, commit).is_empty()
                });
            if !unread {
                return Ok(None);
            }
        }
        // Decisions, like briefs, were stored by number. An older PR must
        // neither inherit a decision nor resurrect its row from the record.
        if mine.records.iter().any(|r| r.pr == number)
            && (open.is_some() || !crate::history::newest(repo, number, commit))
        {
            mine.records.clear();
        }
        let items = changes_of(cache, repo, commit);
        cache.save();
        (items, Some(at), stored)
    } else {
        let (items, at) = pr_changes(cache, repo, number, open);
        (items, at, stored_for(None))
    };
    let decisions: Vec<(String, String)> = stored
        .iter()
        .flat_map(|stored| &stored.brief.decisions)
        .filter_map(|d| Some((d.id.clone()?, d.text.clone())))
        .collect();
    let mut found = rows(&mine, number, &map, &decisions, landed);
    if let Some(stored) = &stored {
        with_evidence(&mut found, open, &stored.head, &stored.link_evidence);
    }
    Ok(Some(found))
}

/// The Map diff of PR `number` (`map_diff.rs`, #640), compared as `pr_ratify` compares: none when the PR changed nothing on the map.
pub fn pr_map_diff(
    app: &crate::App,
    project: String,
    number: u64,
    landed: Option<String>,
) -> Result<Option<crate::map_diff::MapDiff>, String> {
    let open = app.prs.open_head(&project, number);
    Ok(crate::map_diff::of(
        Path::new(&project),
        number,
        open.as_deref(),
        landed.as_deref(),
    ))
}

/// Daniel's decision on one item: `accepted` or `overturned`, with what the item said.
pub fn ratify_set(
    project: String,
    pr: u64,
    kind: String,
    id: String,
    state: Decided,
    text: String,
) -> Result<(), String> {
    if !matches!(state, Decided::Accepted | Decided::Overturned) {
        return Err("a decision is accepted or overturned".into());
    }
    decide(
        &file()?,
        &project,
        &Item::new(pr, &kind, &id),
        state,
        &text,
        now(),
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests;

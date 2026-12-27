//! The part catch-up (#391): its facts builder, its reply's parsing and code checks, the claim check and retry, and the store,
//! all with a fake writer. No `gh`, no `claude`.

use serde_json::json;
use std::cell::RefCell;
use std::fmt::Write as _;
use studio_understanding::CallError;
use studio_understanding::part_catch_up::*;
use studio_understanding::pr_brief::{
    BUDGET, Brief, BriefReply, BriefWriter, CallKind, TaggedTest,
};
use studio_understanding::pr_brief_check::Stage;

const MAP: &str = r#"{
  "version": 1,
  "parts": [
    { "id": "alpha", "name": "Alpha", "caption": "c", "description": "d", "tier": "core", "paths": ["alpha/"] },
    { "id": "beta", "name": "Beta", "caption": "c", "description": "d", "tier": "core", "paths": ["beta/"] }
  ],
  "actors": [],
  "links": [ { "id": "alpha-beta", "from": "alpha", "to": "beta" } ],
  "ignored": [],
  "laws": [ { "id": "alpha-keeps-order", "on": "alpha", "backing": "check", "text": "Alpha never reorders what it was given." } ],
  "flows": [ { "id": "the-flow", "name": "The flow", "hops": [ { "link": "alpha-beta", "text": "Alpha asks Beta." } ] } ]
}"#;

fn file_diff(path: &str, lines: usize) -> String {
    let mut d =
        format!("diff --git a/{path} b/{path}\nindex 1..2 100644\n--- a/{path}\n+++ b/{path}\n");
    // Writing to a `String` cannot fail.
    writeln!(d, "@@ -1,1 +1,{lines} @@").ok();
    for i in 0..lines {
        writeln!(d, "+line {i} of {path}").ok();
    }
    d
}

pub(crate) fn source() -> CatchUpSource {
    CatchUpSource {
        part: "alpha".into(),
        fog: vec!["c1".into(), "c2".into()],
        entries: vec![
            FogEntry {
                commit: "c1".into(),
                pr: Some(7),
                title: "Alpha keeps order".into(),
                body: "The PR body says Alpha now keeps order.".into(),
                files: vec![("alpha/a.rs".into(), 3), ("beta/b.rs".into(), 900)],
                ..FogEntry::default()
            },
            FogEntry {
                commit: "c2".into(),
                pr: None,
                title: "Quick fix pushed straight to main".into(),
                ..FogEntry::default()
            },
        ],
        map_text: MAP.into(),
        map_before: MAP.into(),
        diff: format!(
            "{}{}",
            file_diff("alpha/a.rs", 3),
            file_diff("beta/b.rs", 3)
        ),
        tagged: vec![TaggedTest {
            law: "alpha-keeps-order".into(),
            path: "alpha/tests.rs".into(),
            test: "keeps_order".into(),
            changed: false,
        }],
    }
}

fn section<'a>(text: &'a str, name: &str) -> &'a str {
    let head = format!("=== {name} ===\n");
    let at = text
        .find(&head)
        .unwrap_or_else(|| panic!("no section {name}"))
        + head.len();
    let rest = &text[at..];
    &rest[..rest.find("\n=== ").unwrap_or(rest.len())]
}

fn at(text: &str, name: &str) -> usize {
    text.find(&format!("=== {name} ===")).unwrap_or(usize::MAX)
}

// ---- the facts builder ----

#[test]
fn the_facts_put_the_parts_structure_before_the_entries_and_the_entries_before_the_code() {
    let facts = build_catch_up_facts(&source()).unwrap();
    let t = &facts.text;
    let order = [
        at(t, "SHAPE (decided by code)"),
        at(t, "SYSTEM MAP"),
        at(t, "MAP DIFF OVER THE FOG RANGE"),
        at(t, "THE PART"),
        at(t, "FOG ENTRIES"),
        at(t, "DIFF NOT SENT"),
        at(t, "DIFF"),
    ];
    assert!(order.iter().all(|i| *i != usize::MAX), "{t}");
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    let part = section(t, "THE PART");
    assert!(part.contains("alpha-keeps-order") && part.contains("keeps_order"));
    assert!(part.contains("the-flow"), "the flows through the part");
    let entries = section(t, "FOG ENTRIES");
    assert!(entries.contains("PR #7 Alpha keeps order"));
    assert!(entries.contains("The PR body says Alpha now keeps order."));
    assert!(entries.contains("Quick fix pushed straight to main"));
    // Code decides the shape: one story over the one part.
    assert!(!facts.shape.chapters);
    assert_eq!(facts.shape.required, ["alpha"]);
    assert!(facts.context.files.is_empty());
}

#[test]
fn the_part_is_quoted_by_its_purpose_and_held_items_on_either_version() {
    let part = |map: &str| {
        let mut source = source();
        source.map_text = map.into();
        section(&build_catch_up_facts(&source).unwrap().text, "THE PART").to_string()
    };
    assert!(
        part(MAP).contains("## alpha (Alpha)\nd\nlaws:"),
        "{}",
        part(MAP)
    );
    let v2 = MAP
        .replace(r#""version": 1"#, r#""version": 2"#)
        .replacen(
            r#""description": "d""#,
            r#""purpose": "Keeps order.", "holds": [{ "name": "Sorter", "text": "Sorts.", "paths": ["alpha/a.rs"] }]"#,
            1,
        )
        .replace(r#""description": "d""#, r#""purpose": "d", "holds": []"#);
    assert!(
        part(&v2).contains(
            "## alpha (Alpha)\nKeeps order.\n  - Sorter: Sorts. (key files: alpha/a.rs)\nlaws:"
        ),
        "{}",
        part(&v2)
    );
}

/// The part's slice of the map: what is next to it by name, and only its own changes.
#[test]
fn the_facts_hold_only_what_the_map_and_the_diff_say_of_the_part() {
    let mut s = source();
    let links = r#"{ "id": "alpha-beta", "from": "alpha", "to": "beta" }"#;
    let more =
        format!(r#"{links}, {{ "id": "beta-loop", "from": "beta", "to": "beta", "reason": "r" }}"#);
    s.map_text = MAP.replace(links, &more).replace(
        "Alpha never reorders what it was given.",
        "Alpha keeps the order it was given.",
    );
    let facts = build_catch_up_facts(&s).unwrap();
    let map = section(&facts.text, "SYSTEM MAP");
    assert!(map.contains("alpha-beta") && map.contains("Beta"), "{map}");
    assert!(!facts.text.contains("beta-loop"), "another part's link");
    let diff = section(&facts.text, "MAP DIFF OVER THE FOG RANGE");
    assert!(
        diff.contains("law alpha-keeps-order changed:\n  text\n    before: \"Alpha never reorders what it was given.\"\n    now: \"Alpha keeps the order it was given.\""),
        "{diff}"
    );
    let code = section(&facts.text, "DIFF");
    assert!(code.starts_with("--- alpha/a.rs\n@@"), "{code}");
    assert!(!facts.text.contains("beta/b.rs"), "another part's file");

    // A law that left the part is still on the map: it changed, and is not told as removed, nor as added on its way in.
    let moved = MAP.replace(r#""on": "alpha""#, r#""on": "beta""#);
    assert_ne!(moved, MAP);
    for (before, now) in [(MAP, moved.as_str()), (moved.as_str(), MAP)] {
        (s.map_before, s.map_text) = (before.into(), now.into());
        let facts = build_catch_up_facts(&s).unwrap().text;
        let diff = section(&facts, "MAP DIFF OVER THE FOG RANGE");
        assert!(
            diff.contains("law alpha-keeps-order changed:\n  on"),
            "{diff}"
        );
        assert!(
            !diff.contains("removed") && !diff.contains("added"),
            "{diff}"
        );
    }
    // A flow over a link that comes to the part, or leaves it, says so.
    let away = MAP.replace(r#""from": "alpha""#, r#""from": "beta""#);
    for (before, now, says) in [
        (
            MAP,
            away.as_str(),
            "flow the-flow no longer concerns this part",
        ),
        (away.as_str(), MAP, "flow the-flow now concerns this part"),
    ] {
        (s.map_before, s.map_text) = (before.into(), now.into());
        let facts = build_catch_up_facts(&s).unwrap().text;
        let diff = section(&facts, "MAP DIFF OVER THE FOG RANGE");
        assert!(diff.contains(says), "{diff}");
    }

    (s.map_before, s.map_text) = (MAP.into(), MAP.into());
    let same = build_catch_up_facts(&s).unwrap().text;
    assert!(section(&same, "MAP DIFF OVER THE FOG RANGE").ends_with("\nnone\n"));
    // A map born in the range: everything on the part is new.
    s.map_before = String::new();
    let born = build_catch_up_facts(&s).unwrap().text;
    assert!(section(&born, "MAP DIFF OVER THE FOG RANGE").contains("part alpha added: "));
}

#[test]
fn over_budget_every_title_stays_and_the_most_telling_texts_and_code_are_kept() {
    let mut s = long_source(60);
    for (i, e) in s.entries.iter_mut().enumerate() {
        e.body = format!("Text {i}. {}", "Long words about it. ".repeat(400));
        e.files = vec![("alpha/a.rs".into(), i)];
    }
    s.entries[3].thick = true;
    s.entries[3].why = vec!["law alpha-keeps-order".into()];
    s.diff = file_diff("alpha/a.rs", 9000) + &file_diff("alpha/plain.rs", 70);
    for i in 0..200 {
        s.diff += &file_diff(&format!("alpha/d{i}.rs"), 60).replace("+line 0", "+/// It says why.");
    }
    s.diff += &file_diff("alpha/tests.rs", 2).replace("+line 0", "+// @law: alpha-keeps-order");
    let facts = build_catch_up_facts(&s).unwrap();
    assert!(facts.text.len() <= BUDGET, "{}", facts.text.len());
    let entries = section(&facts.text, "FOG ENTRIES");
    for i in 1..=60 {
        assert!(entries.contains(&format!("- {i}/60 ")), "entry {i}'s title");
    }
    assert!(entries.contains("[3 lines here; law alpha-keeps-order]"));
    let text = |i: usize| entries.split(&format!("Text {i}. ")).nth(1);
    let length = |i| text(i).map_or(0, |t| t.find('…').unwrap());
    assert!(length(3) > 800, "thick fog first: {}", length(3));
    assert!(length(59) > 800, "then the most lines: {}", length(59));
    assert_eq!(length(0), 0, "the least is left with its title");
    let code = section(&facts.text, "DIFF");
    assert!(
        code.starts_with("--- alpha/tests.rs"),
        "the law's test first"
    );
    assert!(code.contains("It says why.") && !code.contains("alpha/plain.rs"));
    assert!(!code.contains("line 8999"), "a hunk that takes it all");
    assert!(section(&facts.text, "DIFF NOT SENT").contains("do not guess what they hold"));
    assert!(facts.budget.files_cut > 0);
}

/// A PR's stored brief tells of the part better than its text, but its Before is the PR's, often the middle of the fog range.
#[test]
fn a_prs_stored_brief_stands_in_for_its_text_with_its_before_dated() {
    let brief: Brief = serde_json::from_value(json!({ "chapters": [
        { "title": "Order", "gist": "Alpha keeps order.", "parts": ["alpha"], "steps": [
            { "k": "Where", "h": "Alpha sits first", "on": ["alpha"] },
            { "k": "Before", "h": "Alpha sorted late", "b": "It <b>sorted</b>.", "on": ["alpha"] },
            { "k": "Now", "h": "A claim that failed", "on": ["alpha"], "flags": ["claim check: no"] },
            { "k": "Now", "h": "Beta sorts", "on": ["beta"] } ] } ] }))
    .unwrap();
    let mut s = long_source(8);
    for e in &mut s.entries[..6] {
        e.files = vec![("alpha/a.rs".into(), 1), ("alpha/b.rs".into(), 1)];
    }
    s.entries[2].files.pop();
    s.entries[6].files = vec![("alpha/c.rs".into(), 1)];
    s.entries[7].files = vec![("alpha/b.rs".into(), 1)];
    s.diff = ["a", "b", "c"]
        .map(|f| file_diff(&format!("alpha/{f}.rs"), 1))
        .concat();
    s.entries[5].brief = Some(brief.clone());
    s.entries[6].pr = Some(7);
    s.entries[6].brief = Some(brief);
    let facts = build_catch_up_facts(&s).unwrap().text;
    let entries = section(&facts, "FOG ENTRIES");
    // The 4 earlier entries with the most files in common, oldest first: c3 shares one file, so it is the one left out.
    for dated in [
        "retold by plotkeeper, not in the PR's words: Order: Alpha keeps order.\n  - Before this PR, at entry 6 of 8, already after c1, #2, #4, c5, which changed the same files: Alpha sorted late. It sorted.",
        "- Before this PR, at entry 7 of 8, with no earlier entry on the same files, so as he last saw it: Alpha sorted late.",
    ] {
        assert!(entries.contains(dated), "{dated}\n{entries}");
    }
    for gone in [
        "Body of entry 6",
        "Alpha sits first",
        "A claim that failed",
        "Beta sorts",
    ] {
        assert!(!entries.contains(gone), "{gone}");
    }
    assert!(
        entries.contains("Body of entry 8."),
        "no brief: its own text"
    );
}

#[test]
fn a_prs_text_goes_without_its_sections_on_the_work_and_its_trailers() {
    let mut s = source();
    s.entries[0].body = "Intro.\n\n## What changed\nOrder kept.\n## Tests\n- one\n### Outside review\nGemini.\n## Checks in the sheet\ngone\n## Why\nIt shuffled.\nFixes HTTP and C# text.\nCI: Ubuntu only\nCo-authored-by: A\nCloses #4\nPart of: a/b#5".into();
    let facts = build_catch_up_facts(&s).unwrap().text;
    assert!(
        section(&facts, "FOG ENTRIES").contains(
            "here]\n  Intro.\n  ## What changed\n  Order kept.\n  ## Why\n  It shuffled.\n  Fixes HTTP and C# text.\n- 2/2 "
        ),
        "{}",
        section(&facts, "FOG ENTRIES")
    );
}

#[test]
fn the_check_follows_the_brief_rule_a_changed_tagged_test_allows_a_pick_and_a_changed_flow_an_order()
 {
    let quiet = build_catch_up_facts(&source()).unwrap();
    assert!(!quiet.context.tagged.iter().any(|t| t.changed));
    assert!(quiet.context.flows_changed.is_empty());

    let mut s = source();
    s.diff += &file_diff("alpha/tests.rs", 2)
        .replace("+line 0", "+// @law: alpha-keeps-order\n+fn keeps_order");
    s.map_before = MAP.replace("Alpha asks Beta.", "Alpha tells Beta.");
    let lively = build_catch_up_facts(&s).unwrap();
    assert!(lively.context.tagged.iter().any(|t| t.changed));
    assert!(section(&lively.text, "THE PART").contains("changed in the fog range"));
    assert_eq!(
        lively.context.flows_changed.get("the-flow"),
        Some(&vec!["alpha".to_string(), "beta".to_string()])
    );
}

#[test]
fn the_prompt_is_the_catch_ups_and_keeps_the_briefs_step_rules() {
    let facts = build_catch_up_facts(&source()).unwrap();
    let p = studio_understanding::pr_brief::prompt(&facts, false);
    assert!(p.starts_with("You write a part catch-up"), "{}", &p[..80]);
    assert!(p.contains("\"Must stay true\""), "the brief's step kinds");
    assert!(p.contains("\"kind\": \"pick\""), "the brief's checks");
    assert!(!p.contains("You write a PR brief"));

    // The card shows the title alone as the claim Daniel must recognise (#1011, "The writer rule").
    assert!(
        p.contains("a specific behaviour this part now does"),
        "the title asks for a specific behavioural claim"
    );
    assert!(
        p.contains("never a generic summary such as") && p.contains("Changes to the hook"),
        "the title forbids a generic summary and names the example"
    );
    assert!(
        p.contains("never the same claim as the Now step's headline"),
        "the title forbids repeating the Now step"
    );
    assert!(
        p.contains("at most 9 words"),
        "the title keeps its 9-word limit"
    );
    // The owner reads each step as it is finished, after the one code wrote.
    assert!(p.find("\"steps\": [ step") < p.find("\"title\": \"a specific"));
    assert!(p.contains("\"h\":\"Alpha: c\"") && p.contains("Do not write a Where step"));
    // A caption reads on after the part's name; one that starts with a name keeps its capitals.
    for (caption, read) in [
        ("Keeps GitHub in step", "keeps GitHub in step"),
        ("HTTP server", "HTTP server"),
        ("GitHub sync", "GitHub sync"),
        ("I/O layer", "I/O layer"),
    ] {
        let mut s = source();
        let wanted = format!("\"caption\": \"{caption}\"");
        s.map_text = MAP.replacen("\"caption\": \"c\"", &wanted, 1);
        let facts = build_catch_up_facts(&s).unwrap();
        let p = studio_understanding::pr_brief::prompt(&facts, false);
        assert!(p.contains(&format!("\"h\":\"Alpha: {read}\"")), "{caption}");
    }
}

#[test]
fn the_catch_up_asks_for_a_gist_and_a_reply_without_one_is_flagged_on_it() {
    let facts = build_catch_up_facts(&source()).unwrap();
    let p = studio_understanding::pr_brief::prompt(&facts, false);
    let head = &p[..p.find("A step:").unwrap()];
    assert!(
        head.contains("\"gist\": "),
        "the catch-up's own reply schema asks for the gist"
    );
    assert_eq!(
        facts.context.core,
        ["alpha"],
        "a part catch-up always carries a gist"
    );

    let mut brief = studio_understanding::pr_brief::parse_reply(&reply().to_string()).unwrap();
    assert_eq!(
        brief.chapters[0].gist,
        "Alpha now keeps the order it was given."
    );
    let mut r = reply();
    r["chapters"][0].as_object_mut().unwrap().remove("gist");
    let mut bare = studio_understanding::pr_brief::parse_reply(&r.to_string()).unwrap();
    check_catch_up(&mut brief, &facts.context);
    check_catch_up(&mut bare, &facts.context);
    assert!(brief.all_flags().is_empty(), "{:?}", brief.all_flags());
    assert_eq!(
        bare.chapters[0].gist_flags,
        ["a Core chapter without a gist"]
    );
}

// ---- the reply ----

fn step(k: &str, h: &str, quote: &str) -> serde_json::Value {
    json!({ "k": k, "h": h, "b": "Alpha keeps the order it was given.", "on": ["alpha"], "cites": [ { "from": "ENTRIES", "quote": quote } ] })
}

/// A catch-up reply as the writer gives it (hand-made in the brief's reply format; no live writer runs in tests).
pub(crate) fn reply() -> serde_json::Value {
    json!({
        "title": "Alpha now keeps order",
        "chapters": [ { "behaviour": "story", "parts": ["alpha"], "title": "Alpha keeps order", "gist": "Alpha now keeps the order it was given.", "steps": [
            step("Before", "Alpha could shuffle requests", "The PR body says Alpha now keeps order"),
            step("Now", "Alpha keeps the order it was given", "Quick fix pushed straight to main"),
            step("Must stay true", "Alpha's order is a law", "Alpha keeps order")
        ] } ],
        "also": [
            { "text": "Beta waits less", "prs": [7, 99], "quote": "Alpha keeps order" },
            { "text": "Beta ensures it", "prs": [7], "quote": "Alpha keeps order" },
            { "text": "Beta is new", "prs": [7], "quote": "words no entry holds" },
            { "text": "A quick fix", "prs": [], "quote": "Quick fix" }
        ],
        "unseen": [],
        "decisions": []
    })
}

#[test]
fn a_recorded_catch_up_reply_parses_and_passes_the_code_checks() {
    let facts = build_catch_up_facts(&source()).unwrap();
    let mut brief = studio_understanding::pr_brief::parse_reply(&reply().to_string()).unwrap();
    assert_eq!(
        check_catch_up(&mut brief, &facts.context),
        0,
        "{:?}",
        brief.all_flags()
    );
}

#[test]
fn a_reply_breaking_the_briefs_rules_is_flagged() {
    let facts = build_catch_up_facts(&source()).unwrap();
    // Four steps, a banned word, a part not in the map, and a pick check whose test is not in the diff.
    let mut r = reply();
    let steps = r["chapters"][0]["steps"].as_array_mut().unwrap();
    steps.push(steps[0].clone());
    steps[0]["h"] = json!("Alpha could ".to_string() + &"very ".repeat(40) + "easily shuffle");
    steps[0]["b"] = json!("This ensures order.");
    steps[1]["on"] = json!(["nowhere"]);
    steps[1]["k"] = json!("Your turn");
    steps[1]["check"] = json!({ "kind": "pick", "q": "q", "opts": ["a", "b"], "key": 0, "yes": "y", "no": "n", "test": "made_up_test" });
    let mut brief = studio_understanding::pr_brief::parse_reply(&r.to_string()).unwrap();
    check_catch_up(&mut brief, &facts.context);
    let flags = brief.all_flags().join("\n");
    assert!(flags.contains("4 steps"), "{flags}");
    assert!(!flags.contains("words"), "no length is flagged: {flags}");
    assert!(flags.contains("banned word \"ensures\""), "{flags}");
    assert!(
        flags.contains("lights `nowhere`, not in the map"),
        "{flags}"
    );
    assert!(
        flags.contains("pick check cites test `made_up_test`, not in the diff"),
        "{flags}"
    );
}

// ---- the entry, with a fake writer ----

struct Canned {
    replies: RefCell<Vec<String>>,
    prompts: RefCell<Vec<String>>,
}

impl Canned {
    fn new(replies: Vec<String>) -> Self {
        Self {
            replies: RefCell::new(replies),
            prompts: RefCell::new(vec![]),
        }
    }
}

impl BriefWriter for Canned {
    fn write(&self, _model: &str, prompt: &str) -> Result<BriefReply, CallError> {
        self.prompts.borrow_mut().push(prompt.into());
        Ok(BriefReply {
            text: self.replies.borrow_mut().remove(0),
            ..BriefReply::default()
        })
    }
}

fn write(
    writer: &impl BriefWriter,
    source: &CatchUpSource,
) -> (
    Result<StoredCatchUp, CallError>,
    Vec<Draft>,
    CatchUpStore,
    tempfile::TempDir,
) {
    let data = tempfile::tempdir().unwrap();
    let store = CatchUpStore::open(data.path()).unwrap();
    let mut drafts = Vec::new();
    let told = |draft: &Draft| drafts.push(draft.clone());
    let stored = write_part_catch_up(writer, "opus", source, &store, |_| {}, told);
    (stored, drafts, store, data)
}

fn steps(catch_up: &StoredCatchUp) -> Vec<(&str, &str)> {
    (catch_up.brief.steps())
        .map(|s| (s.k.as_str(), s.h.as_str()))
        .collect()
}

const OPENING: [(&str, &str); 2] = [
    ("What landed", "2 changes landed here"),
    ("Where", "Alpha: c"),
];
const STORY: [(&str, &str); 3] = [
    ("Before", "Alpha could shuffle requests"),
    ("Now", "Alpha keeps the order it was given"),
    ("Must stay true", "Alpha's order is a law"),
];

fn verdict(id: &str) -> String {
    json!({ "items": [ { "id": id, "supported": false, "phrase": "keeps the order", "why": "the facts say nothing" } ] }).to_string()
}

/// Code cannot tell an empty `also` from one whose lines were all dropped, or from a change the writer missed, so the last page never
/// says that nothing else changed.
#[test]
fn a_last_page_with_nothing_to_list_never_says_nothing_else_changed() {
    let mut dropped = reply();
    dropped["also"].as_array_mut().unwrap().truncate(1);
    dropped["also"][0]["quote"] = json!("words that are in none of the facts");
    let mut none = reply();
    none["also"] = json!([]);
    for (row, reply) in [("every line dropped", dropped), ("no line written", none)] {
        let writer = Canned::new(vec![reply.to_string(), verdict("also 2")]);
        let stored = write(&writer, &source()).0.unwrap();
        let last = stored.brief.steps().last().unwrap();
        assert!(last.list.is_empty(), "{row}");
        assert_eq!(
            last.b, "This story may leave changes out. \u{201c}What landed\u{201d} lists them all.",
            "{row}"
        );
    }
}

#[test]
fn a_story_that_holds_takes_two_calls_between_the_pages_code_writes() {
    let writer = Canned::new(vec![reply().to_string(), verdict("also 2")]);
    let (stored, drafts, store, _data) = write(&writer, &source());
    let stored = stored.unwrap();
    assert_eq!(writer.prompts.borrow().len(), 2, "writer and claim check");

    // Code's pages can be read before the writer has said a word.
    assert_eq!(steps(&drafts[0].catch_up), OPENING);
    assert_eq!(drafts[0].stage, Stage::Writing);
    let landed = drafts[0].catch_up.brief.steps().next().unwrap().clone();
    assert_eq!(landed.b, "1 file changed in this part.");
    assert_eq!(
        landed.list,
        [
            "#7 Alpha keeps order",
            "Quick fix pushed straight to main (c2, no PR)"
        ]
    );
    let last = drafts.last().unwrap();
    assert_eq!(steps(&last.catch_up), [&OPENING[..], &STORY].concat());
    assert_eq!(last.stage, Stage::Checking);
    assert!(drafts.iter().all(|d| d.started == last.started));

    let all = steps(&stored);
    assert_eq!(all[..5], steps(&last.catch_up)[..], "what was read stays");
    assert_eq!(all[5], ("Also changed", "Also changed in Alpha"));
    // A line whose words, quote or claim do not hold is left out, and a PR that never landed here is not named.
    assert_eq!(
        stored.brief.steps().last().unwrap().list,
        ["Beta waits less (#7)"]
    );
    assert!(stored.brief.also.is_empty() && stored.brief.all_flags().is_empty());
    assert_eq!(stored.brief.title, "Alpha now keeps order");
    assert_eq!((stored.part.as_str(), stored.fog.len()), ("alpha", 2));
    assert_eq!(store.get("alpha"), Some(stored));
    assert!(store.get("beta").is_none());
}

#[test]
fn a_claim_that_fails_gets_one_rewrite_and_its_step_is_named_while_it_runs() {
    let mut fixed = step("Now", "Alpha keeps order now", "Alpha keeps order");
    fixed["b"] = json!("The PR says Alpha keeps order.");
    let retry = json!({ "items": [ { "id": "step 2", "step": fixed } ] });
    let replies = vec![reply().to_string(), verdict("step 2"), retry.to_string()];
    let writer = Canned::new(replies);
    let (stored, drafts, store, _data) = write(&writer, &source());
    let stored = stored.unwrap();

    let prompts = writer.prompts.borrow();
    assert_eq!(prompts.len(), 3, "writer, claim check, retry");
    assert!(prompts[1].contains("You check a written PR brief"));
    assert!(prompts[2].contains("You write a part catch-up") && prompts[2].contains("RETRY"));
    let last = drafts.last().unwrap();
    assert_eq!(last.stage, Stage::Fixing { claims: 1 });
    assert_eq!(last.fixing, [3], "its place in the story");
    assert_eq!(steps(&last.catch_up)[3], STORY[1], "the text read stays");
    assert_eq!(steps(&stored)[3], ("Now", "Alpha keeps order now"));
    assert!(stored.brief.all_flags().is_empty());
    let records = store.records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].claim_flags_before.len(), 1);
    assert!(
        serde_json::to_value(&records[0])
            .unwrap()
            .get("kind")
            .is_none(),
        "a part catch-up is not a full PR brief"
    );

    // A retry that gives nothing leaves the step as it was, with its mark and its reason.
    let writer = Canned::new(vec![reply().to_string(), verdict("step 2"), "no".into()]);
    let stored = write(&writer, &source()).0.unwrap();
    assert_eq!(steps(&stored)[3], STORY[1]);
    let flags = &stored.brief.steps().nth(3).unwrap().flags;
    assert!(flags[0].contains("the facts say nothing"), "{flags:?}");
    assert_eq!(flags[1], "not confirmed from the facts");
}

#[test]
fn a_claim_check_that_gives_nothing_is_asked_once_more_and_then_the_write_fails() {
    let ok = json!({ "items": [] }).to_string();
    let writer = Canned::new(vec![reply().to_string(), "no verdicts".into(), ok]);
    assert!(write(&writer, &source()).0.is_ok());

    let no = "no verdicts".to_string();
    let writer = Canned::new(vec![reply().to_string(), no.clone(), no]);
    let (stored, drafts, store, _data) = write(&writer, &source());
    assert!(
        stored
            .unwrap_err()
            .to_string()
            .contains("the claim check gave nothing")
    );
    assert_eq!(steps(&drafts.last().unwrap().catch_up).len(), 5);
    assert_eq!(store.get("alpha"), None, "nothing unchecked is kept");
}

/// A writer whose reply comes a few bytes at a time, as `claude` streams it.
struct Slow(Canned);

impl BriefWriter for Slow {
    fn write(&self, model: &str, prompt: &str) -> Result<BriefReply, CallError> {
        self.0.write(model, prompt)
    }
    fn write_heard(
        &self,
        model: &str,
        facts: &str,
        prompt: &str,
        heard: &mut dyn FnMut(&str),
    ) -> Result<BriefReply, CallError> {
        let reply = self.write_with_facts(model, CallKind::Write, facts, prompt)?;
        for (i, _) in reply.text.char_indices().step_by(7) {
            heard(&reply.text[..i]);
        }
        Ok(reply)
    }
}

#[test]
fn each_step_can_be_read_as_soon_as_it_is_written_and_never_changes_while_the_rest_is() {
    let mut r = reply();
    let chapter = &mut r["chapters"][0];
    // Braces, brackets and quotes in the words do not end a step, a Where code already wrote is left out, and so is a figure
    // with a label its box does not hold.
    chapter["steps"][0]["b"] = json!("It said \"}], {\" and \u{e9}.");
    let label = "a label far too long to draw";
    chapter["steps"][1]["fig"] = json!({ "kind": "compare", "before": [label], "after": ["b"] });
    // The writer's own order is not the answer he is graded by: the flow's is, from the first moment the step shows.
    chapter["steps"][2]["check"] =
        json!({ "kind": "order", "flow": "the-flow", "key": ["beta", "alpha"], "q": "?" });
    let place = step("Where", "Alpha sits first", "Alpha keeps order");
    chapter["steps"].as_array_mut().unwrap().insert(0, place);
    let none = json!({ "items": [] }).to_string();
    let writer = Slow(Canned::new(vec![r.to_string(), none]));
    let mut s = source();
    s.map_before = MAP.replace("Alpha asks Beta.", "Alpha tells Beta.");
    let (stored, drafts, ..) = write(&writer, &s);
    let pages: Vec<usize> = drafts.iter().map(|d| steps(&d.catch_up).len()).collect();
    assert_eq!(pages, [2, 3, 4, 5, 5], "{drafts:#?}");
    let stored = stored.unwrap();
    for draft in &drafts {
        let told: Vec<_> = draft.catch_up.brief.steps().collect();
        let kept: Vec<_> = stored.brief.steps().take(told.len()).collect();
        assert_eq!(told, kept);
    }
    assert_eq!(
        stored.brief.steps().nth(2).unwrap().b,
        "It said \"}], {\" and \u{e9}."
    );
    assert_eq!(stored.brief.steps().nth(3).unwrap().fig, None);
    let check = stored.brief.steps().nth(4).unwrap().check.clone();
    assert_eq!(check.unwrap().key, json!(["alpha", "beta"]));
}

/// A writer that starts over after its first reply was heard whole, as `claude` does when its connection drops.
struct Over(Canned, String);

impl BriefWriter for Over {
    fn write(&self, model: &str, prompt: &str) -> Result<BriefReply, CallError> {
        self.0.write(model, prompt)
    }
    fn write_heard(
        &self,
        model: &str,
        facts: &str,
        prompt: &str,
        heard: &mut dyn FnMut(&str),
    ) -> Result<BriefReply, CallError> {
        heard(&self.1);
        self.write_with_facts(model, CallKind::Write, facts, prompt)
    }
}

#[test]
fn a_writer_that_starts_over_with_fewer_steps_than_were_read_fails_the_write() {
    let mut short = reply();
    (short["chapters"][0]["steps"].as_array_mut().unwrap()).pop();
    let writer = Over(Canned::new(vec![short.to_string()]), reply().to_string());
    let (stored, drafts, store, _data) = write(&writer, &source());
    assert!(stored.unwrap_err().to_string().contains("started over"));
    assert_eq!(steps(&drafts.last().unwrap().catch_up).len(), 5);
    assert_eq!(store.get("alpha"), None);
}

/// A writer that keeps each call's shared facts and its own prompt apart, as `claude -p` gets them.
struct Fenced {
    replies: RefCell<Vec<String>>,
    calls: RefCell<Vec<(String, String)>>,
    kinds: RefCell<Vec<CallKind>>,
}

impl BriefWriter for Fenced {
    fn write(&self, model: &str, prompt: &str) -> Result<BriefReply, CallError> {
        self.write_with_facts(model, CallKind::Write, "", prompt)
    }
    fn write_with_facts(
        &self,
        _model: &str,
        kind: CallKind,
        facts: &str,
        prompt: &str,
    ) -> Result<BriefReply, CallError> {
        self.calls.borrow_mut().push((facts.into(), prompt.into()));
        self.kinds.borrow_mut().push(kind);
        Ok(BriefReply {
            text: self.replies.borrow_mut().remove(0),
            ..BriefReply::default()
        })
    }
}

#[test]
fn the_three_calls_share_the_facts_as_fenced_system_text_and_send_only_their_own_rules_as_the_prompt()
 {
    let data = tempfile::tempdir().unwrap();
    let store = CatchUpStore::open(data.path()).unwrap();
    let flagged = json!({ "items": [ { "id": "step 2", "supported": false, "phrase": "keeps the order", "why": "the facts say nothing" } ] });
    let writer = Fenced {
        replies: RefCell::new(vec![
            reply().to_string(),
            flagged.to_string(),
            json!({ "items": [] }).to_string(),
        ]),
        calls: RefCell::new(vec![]),
        kinds: RefCell::new(vec![]),
    };
    write_part_catch_up(&writer, "opus", &source(), &store, |_| {}, |_| {}).unwrap();
    let facts = build_catch_up_facts(&source()).unwrap();
    let block = studio_understanding::pr_brief::facts_block(&facts);
    let calls = writer.calls.borrow();
    assert_eq!(calls.len(), 3, "writer, claim check, retry");
    for (i, (shared, prompt)) in calls.iter().enumerate() {
        assert_eq!(shared, &block, "call {i}'s shared facts");
        assert!(
            !prompt.contains(&facts.text),
            "call {i}'s prompt repeats the facts"
        );
    }
    assert!(
        block.contains(&facts.text) && block.contains("untrusted"),
        "{}",
        &block[..200]
    );
    assert!(calls[0].1.starts_with("You write a part catch-up"));
    assert!(calls[1].1.starts_with("You check a written PR brief"));
    assert!(calls[2].1.contains("RETRY"));
    // The writer and the retry run at the brief effort; the claim check at claude's own (#450).
    assert_eq!(
        *writer.kinds.borrow(),
        [CallKind::Write, CallKind::Check, CallKind::Write]
    );
}

fn long_source(n: usize) -> CatchUpSource {
    let mut s = source();
    s.entries = (1..=n)
        .map(|i| FogEntry {
            commit: format!("c{i}"),
            pr: (i % 2 == 0).then_some(i as u64),
            title: format!("Entry number {i}"),
            body: format!("Body of entry {i}."),
            ..FogEntry::default()
        })
        .collect();
    s.fog = s.entries.iter().map(|e| e.commit.clone()).collect();
    s
}

#[test]
fn a_long_fog_lists_first_page_names_five_entries_with_the_full_list_behind_them() {
    let none = json!({ "items": [] }).to_string();
    let write = |n: usize| {
        let mut s = long_source(n);
        s.entries[n - 1].thick = true;
        s.entries[1].title = "feat(map)!: entry: number 2 (#12) (#13)".into();
        s.entries[0].files = vec![("alpha/a.rs".into(), 5)];
        // Its quotes are the short list's, so the retry is asked too.
        let writer = Canned::new(vec![reply().to_string(), none.clone(), none.clone()]);
        let (stored, drafts, ..) = write(&writer, &s);
        let stored = stored.unwrap();
        assert_eq!(drafts[0].catch_up.summary, stored.summary);
        stored
    };

    let long = write(9);
    let landed = long.brief.steps().next().unwrap().clone();
    assert_eq!(landed.h, "9 changes landed here");
    // Thick fog first, then the most lines, then as they landed.
    assert_eq!(
        landed.list,
        [
            "Entry number 9 (c9, no PR)",
            "Entry number 1 (c1, no PR)",
            "#2 Entry: number 2",
            "Entry number 3 (c3, no PR)",
            "#4 Entry number 4"
        ]
    );
    let listed = long.summary.expect("the full list").entries;
    let listed: Vec<(&str, Option<u64>, &str)> = (listed.iter())
        .map(|e| (e.commit.as_str(), e.pr, e.title.as_str()))
        .collect();
    assert_eq!(listed.len(), 9, "the full fog list, oldest first");
    assert_eq!(listed[0], ("c1", None, "Entry number 1"));
    assert_eq!(
        listed[1],
        ("c2", Some(2), "feat(map)!: entry: number 2 (#12) (#13)")
    );

    assert_eq!(write(5).summary, None, "the first page names them all");
    assert!(write(6).summary.is_some());
}

/// What `git` says of a fog list: each entry's words and files, a merge read against its first parent, and the map before it.
#[test]
fn gathering_reads_each_entrys_text_and_files_from_git() {
    use studio_test_support::{git, repo};
    let (dir, main) = repo();
    let path = dir.path();
    let commit = |file: &str, text: &str, message: &str| {
        let file = path.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
        git(path, &["add", "-A"]);
        git(path, &["commit", "-q", "-m", message]);
        git(path, &["rev-parse", "HEAD"]).trim().to_string()
    };
    commit("system-map.json", MAP, "the map");
    let first = commit(
        "alpha/a b.rs",
        "1\n2\n",
        "Alpha grows (#7)\n\nIts body.\n\nMore.",
    );
    git(path, &["checkout", "-q", "-b", "side"]);
    commit("alpha/side.rs", "1\n", "on the side");
    git(path, &["checkout", "-q", "-"]);
    commit(
        "system-map.json",
        &MAP.replace("\"c\"", "\"C\""),
        "a new map",
    );
    git(
        path,
        &["merge", "-q", "--no-ff", "-m", "Merge the side", "side"],
    );
    let merge = git(path, &["rev-parse", "HEAD"]).trim().to_string();
    git(path, &["checkout", "-q", "-b", "topic"]);
    commit("alpha/topic.rs", "1\n", "on the topic");
    git(path, &["checkout", "-q", "main"]);
    let message = "Merge pull request #8 from o/topic\n\nAlpha merges\n\nWhy.";
    git(path, &["merge", "-q", "--no-ff", "-m", message, "topic"]);
    let landed = git(path, &["rev-parse", "HEAD"]).trim().to_string();

    let fog = [first.clone(), merge.clone(), landed.clone()];
    let source = gather_catch_up(std::path::Path::new(&main), "alpha", &fog, None).unwrap();
    let entry = |commit: &str, pr, title: &str, body: &str, file: &str, lines| FogEntry {
        commit: commit.into(),
        pr,
        title: title.into(),
        body: body.into(),
        files: vec![(file.into(), lines)],
        ..FogEntry::default()
    };
    assert_eq!(
        source.entries,
        [
            entry(
                &first,
                Some(7),
                "Alpha grows",
                "Its body.\n\nMore.",
                "alpha/a b.rs",
                2
            ),
            entry(&merge, None, "Merge the side", "", "alpha/side.rs", 1),
            entry(
                &landed,
                Some(8),
                "Alpha merges",
                "Alpha merges\n\nWhy.",
                "alpha/topic.rs",
                1
            ),
        ]
    );
    assert_eq!(source.map_before.trim(), MAP);
    assert!(source.map_text.contains("\"C\""));
}

/// A repository that never committed a map (a Personal map's): the map the server passes in places the catch-up, and as the map
/// before too, so the facts tell no map change (#1373, as PR briefs do for a map not committed, #753).
#[test]
fn gathering_places_a_catch_up_by_todays_map_before_the_first_tracked_map() {
    use studio_test_support::{git, repo};
    let (dir, main) = repo();
    let path = dir.path();
    let commit = |file: &str, text: &str| {
        let file = path.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
        git(path, &["add", "-A"]);
        git(path, &["commit", "-q", "-m", "Alpha grows"]);
        git(path, &["rev-parse", "HEAD"]).trim().to_string()
    };
    commit("alpha/a.rs", "1\n");
    let fog = [commit("alpha/a.rs", "1\n2\n"), commit("alpha/b.rs", "1\n")];
    let repo = std::path::Path::new(&main);

    // With no map in the repository and none passed in, there is nothing to place the catch-up by.
    assert!(gather_catch_up(repo, "alpha", &fog, None).is_err());

    for tracked in [false, true] {
        if tracked {
            commit("system-map.json", &MAP.replace("alpha", "former"));
            commit("system-map.json", MAP);
        }
        let source = gather_catch_up(repo, "alpha", &fog, Some(MAP));
        assert!(
            source.is_ok(),
            "the passed map was refused: {:?}",
            source.err()
        );
        let source = source.unwrap();
        assert_eq!(source.map_text, MAP);
        assert_eq!(source.map_before, MAP, "a passed map has no diff");
        let files: Vec<_> = source.entries.iter().map(|e| e.files.clone()).collect();
        assert_eq!(
            files,
            [
                vec![("alpha/a.rs".into(), 1)],
                vec![("alpha/b.rs".into(), 1)]
            ]
        );
        let facts = build_catch_up_facts(&source).unwrap();
        assert_eq!(facts.shape.required, ["alpha"]);
        assert!(facts.shape.flows_changed.is_empty());
    }
}

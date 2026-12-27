use super::*;
use studio_test_support::{git as run, repo};

fn classify(
    old: Option<&str>,
    new: Option<&str>,
    changed: &[String],
) -> BTreeMap<String, Strength> {
    explain(old, new, changed, &BTreeMap::new())
        .unwrap_or_default()
        .into_iter()
        .map(|(id, change)| (id, change.strength))
        .collect()
}

const BASE: &str = r#"{"version":1,
  "parts":[
    {"id":"a","name":"A","caption":"c","description":"d","tier":"core","paths":["a/"]},
    {"id":"b","name":"B","caption":"c","description":"d","tier":"core","paths":["b/"]},
    {"id":"c","name":"C","caption":"c","description":"d","tier":"core","paths":["c/"]}],
  "actors":[],"links":[{"id":"a-b","from":"a","to":"b"}],"ignored":["ign/"],
  "laws":[{"id":"l1","on":"a","backing":"trust","text":"t"}]}"#;

struct Rig {
    dir: tempfile::TempDir,
    main: String,
    state: tempfile::TempDir,
}
impl Rig {
    fn new() -> Rig {
        let (dir, main) = repo();
        let rig = Rig {
            dir,
            main,
            state: tempfile::tempdir().unwrap(),
        };
        rig.commit(&[
            ("system-map.json", BASE),
            ("a/x", "1"),
            ("b/x", "1"),
            ("c/x", "1"),
            ("ign/x", "1"),
        ]);
        rig
    }
    fn file(&self) -> std::path::PathBuf {
        self.state.path().join("map-state.json")
    }
    fn commit(&self, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = self.dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        run(self.dir.path(), &["add", "-A"]);
        run(self.dir.path(), &["commit", "-q", "-m", "change"]);
    }
    fn open(&self) {
        refresh(Path::new(&self.main), &self.file(), &self.main, true).unwrap();
    }
    fn fog(&self) -> BTreeMap<String, Strength> {
        refresh(Path::new(&self.main), &self.file(), &self.main, false).unwrap();
        let user = read_user(&self.file(), &self.main);
        effective(
            &user,
            &run(
                self.dir.path(),
                &["show", &format!("main:{}", "system-map.json")],
            ),
        )
    }
    fn raw(&self) -> FogState {
        read_user(&self.file(), &self.main).fog
    }
}

fn strengths(pairs: &[(&str, Strength)]) -> BTreeMap<String, Strength> {
    pairs.iter().map(|(id, s)| (id.to_string(), *s)).collect()
}

#[test]
fn the_first_open_starts_clear_and_later_commits_fog() {
    let rig = Rig::new();
    assert!(rig.fog().is_empty());
    assert_eq!(rig.raw().first, None, "without an open there is no start");
    rig.open();
    assert!(rig.fog().is_empty());
    assert!(rig.raw().first.is_some());
    rig.commit(&[("a/x", "2")]);
    assert_eq!(rig.fog(), strengths(&[("a", Strength::Thin)]));
}

#[test]
fn internal_edits_are_thin_and_never_count() {
    let rig = Rig::new();
    rig.open();
    rig.commit(&[("a/x", "2")]);
    rig.commit(&[("a/x", "3"), ("a/y", "1")]);
    rig.commit(&[("c/x", "2")]);
    assert_eq!(
        rig.fog(),
        strengths(&[("a", Strength::Thin), ("c", Strength::Thin)])
    );
    assert_eq!(rig.raw().parts["a"].len(), 2);
}

#[test]
fn a_thick_change_beats_thin() {
    let rig = Rig::new();
    rig.open();
    rig.commit(&[("a/x", "2")]);
    rig.commit(&[("system-map.json", &BASE.replace("\"t\"", "\"changed\""))]);
    assert_eq!(rig.fog(), strengths(&[("a", Strength::Thick)]));
}

#[test]
fn a_new_link_is_thick_on_both_ends_and_a_new_flow_on_the_parts_it_crosses() {
    let rig = Rig::new();
    rig.open();
    rig.commit(&[(
        "system-map.json",
        &BASE.replace(
            r#""links":[{"id":"a-b","from":"a","to":"b"}]"#,
            r#""links":[{"id":"a-b","from":"a","to":"b"},{"id":"b-c","from":"b","to":"c"}]"#,
        ),
    )]);
    assert_eq!(
        rig.fog(),
        strengths(&[("b", Strength::Thick), ("c", Strength::Thick)])
    );
    let rig = Rig::new();
    rig.open();
    let flow = r#""flows":[{"id":"f","name":"F","hops":[{"link":"a-b","text":"x"}]}],"laws""#;
    rig.commit(&[("system-map.json", &BASE.replace(r#""laws""#, flow))]);
    assert_eq!(
        rig.fog(),
        strengths(&[("a", Strength::Thick), ("b", Strength::Thick)])
    );
}

#[test]
fn moving_a_path_between_parts_touches_both_by_the_union_of_the_maps() {
    let rig = Rig::new();
    rig.open();
    // `a` hands `a/` to `c`, and a file in it changes in the same commit.
    let moved = BASE
        .replace(r#""paths":["a/"]"#, r#""paths":[]"#)
        .replace(r#""paths":["c/"]"#, r#""paths":["c/","a/"]"#);
    rig.commit(&[("system-map.json", &moved), ("a/x", "2")]);
    assert_eq!(
        rig.fog(),
        strengths(&[("a", Strength::Thick), ("c", Strength::Thick)])
    );
}

#[test]
fn a_file_moved_without_changing_the_map_fogs_its_source_and_destination() {
    let rig = Rig::new();
    rig.open();
    run(rig.dir.path(), &["mv", "a/x", "b/moved"]);
    run(rig.dir.path(), &["commit", "-q", "-m", "move"]);
    assert_eq!(
        rig.fog(),
        strengths(&[("a", Strength::Thin), ("b", Strength::Thin)])
    );
}

#[test]
fn a_new_root_file_fogs_root_files_only_in_a_language_it_holds() {
    let map = r#"{"version":2,
      "parts":[
        {"id":"root-files","name":"Root files","caption":"c","purpose":"d","holds":[],"tier":"core","paths":["*.go","*.sh"]},
        {"id":"cmd","name":"Cmd","caption":"c","purpose":"d","holds":[],"tier":"core","paths":["cmd/"]}],
      "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    let changed =
        |files: &[&str]| -> Vec<String> { files.iter().map(ToString::to_string).collect() };
    for (file, want) in [
        ("new.go", strengths(&[("root-files", Strength::Thin)])),
        ("run.sh", strengths(&[("root-files", Strength::Thin)])),
        ("cmd/new.go", strengths(&[("cmd", Strength::Thin)])),
        ("new.rs", strengths(&[])),
    ] {
        assert_eq!(
            classify(Some(map), Some(map), &changed(&[file])),
            want,
            "{file}"
        );
    }
}

#[test]
fn a_part_added_is_thick_and_one_removed_drops_out() {
    let rig = Rig::new();
    rig.open();
    let added = BASE.replace(r#""parts":["#, r#""parts":[{"id":"d","name":"D","caption":"c","description":"d","tier":"core","paths":["d/"]},"#);
    rig.commit(&[("system-map.json", &added), ("d/x", "1")]);
    assert_eq!(rig.fog(), strengths(&[("d", Strength::Thick)]));
    // Removing `c`: its own files go too, and it shows nothing.
    let removed = added.replace(
        r#",
    {"id":"c","name":"C","caption":"c","description":"d","tier":"core","paths":["c/"]}"#,
        "",
    );
    assert_ne!(removed, added);
    run(rig.dir.path(), &["rm", "-q", "-r", "c"]);
    rig.commit(&[("system-map.json", &removed)]);
    assert!(!rig.fog().contains_key("c"));
}

#[test]
fn a_new_caption_description_or_zone_is_thin_and_ignored_and_tier_are_nothing() {
    let rig = Rig::new();
    rig.open();
    rig.commit(&[(
        "system-map.json",
        &BASE.replace(
            r#""id":"c","name":"C","caption":"c""#,
            r#""id":"c","name":"C","caption":"new words""#,
        ),
    )]);
    assert_eq!(rig.fog(), strengths(&[("c", Strength::Thin)]));
    // A part moved into a zone (#838), like its other words.
    let zoned = BASE.replace(r#""paths":["b/"]}"#, r#""paths":["b/"],"zone":"left"}"#);
    let found = explain(Some(BASE), Some(&zoned), &[], &BTreeMap::new()).unwrap();
    let got: Vec<(&str, Strength, &[String])> = found
        .iter()
        .map(|(id, change)| (id.as_str(), change.strength, change.why.as_slice()))
        .collect();
    assert_eq!(got, [("b", Strength::Thin, words(&["zone"]).as_slice())]);
    let rig = Rig::new();
    rig.open();
    let quiet = BASE
        .replace(r#""ignored":["ign/"]"#, r#""ignored":["ign/","other/"]"#)
        .replace(
            r#""id":"c","name":"C","caption":"c","description":"d","tier":"core""#,
            r#""id":"c","name":"C","caption":"c","description":"d","tier":"interface""#,
        );
    rig.commit(&[("system-map.json", &quiet), ("ign/x", "2")]);
    assert!(rig.fog().is_empty(), "{:?}", rig.fog());
}

/// `BASE` as version 2: each `description` a `purpose`, with no held items.
fn base_v2() -> String {
    BASE.replace(r#""version":1,"#, r#""version":2,"#)
        .replace(r#""description":"d""#, r#""purpose":"d","holds":[]"#)
}

#[test]
fn an_edited_description_in_a_version_1_map_is_thin() {
    let edited = BASE.replacen(r#""description":"d""#, r#""description":"new words""#, 1);
    assert_eq!(
        classify(Some(BASE), Some(&edited), &[]),
        strengths(&[("a", Strength::Thin)])
    );
}

#[test]
fn an_edited_purpose_or_held_item_is_thin() {
    let v2 = base_v2();
    let purpose = v2.replacen(r#""purpose":"d""#, r#""purpose":"new words""#, 1);
    assert_eq!(
        classify(Some(&v2), Some(&purpose), &[]),
        strengths(&[("a", Strength::Thin)])
    );
    let held = v2.replacen(
        r#""holds":[]"#,
        r#""holds":[{"name":"Reader","text":"Reads."}]"#,
        1,
    );
    assert_eq!(
        classify(Some(&v2), Some(&held), &[]),
        strengths(&[("a", Strength::Thin)])
    );
    let paths = held.replace(r#""text":"Reads."}"#, r#""text":"Reads.","paths":["a/x"]}"#);
    assert_eq!(
        classify(Some(&held), Some(&paths), &[]),
        strengths(&[("a", Strength::Thin)])
    );
}

#[test]
fn a_link_s_new_kind_or_reason_is_thin_on_both_its_ends() {
    let link = r#"{"id":"a-b","from":"a","to":"b"}"#;
    let v2 = base_v2().replace(link, r#"{"id":"a-b","from":"a","to":"b","kind":"import"}"#);
    let kind = v2.replace(
        r#""kind":"import""#,
        r#""kind":"http","reason":"A asks b over HTTP.""#,
    );
    assert_eq!(
        classify(Some(&v2), Some(&kind), &[]),
        strengths(&[("a", Strength::Thin), ("b", Strength::Thin)])
    );
    let reason = kind.replace("A asks b over HTTP.", "A asks b for its list.");
    assert_eq!(
        classify(Some(&kind), Some(&reason), &[]),
        strengths(&[("a", Strength::Thin), ("b", Strength::Thin)])
    );
    // A version 1 link, with no kind, given one.
    assert_eq!(
        classify(Some(BASE), Some(&v2), &[]),
        strengths(&[("a", Strength::Thin), ("b", Strength::Thin)])
    );
}

#[test]
fn moving_a_map_to_version_2_with_the_same_words_fogs_nothing() {
    assert!(classify(Some(BASE), Some(&base_v2()), &[]).is_empty());
    let reworded = base_v2().replacen(r#""purpose":"d""#, r#""purpose":"Short.""#, 1);
    assert_eq!(
        classify(Some(BASE), Some(&reworded), &[]),
        strengths(&[("a", Strength::Thin)])
    );
}

#[test]
fn a_map_with_fields_this_build_does_not_know_still_walks() {
    let rig = Rig::new();
    rig.open();
    rig.commit(&[
        (
            "system-map.json",
            &BASE.replace(r#""version":1,"#, r#""version":1,"future":{"x":1},"#),
        ),
        ("a/x", "2"),
    ]);
    assert_eq!(rig.fog(), strengths(&[("a", Strength::Thin)]));
}

#[test]
fn daniels_tier_wins_and_black_box_and_interface_filter() {
    let rig = Rig::new();
    rig.open();
    rig.commit(&[("a/x", "2"), ("b/x", "2")]);
    rig.commit(&[("system-map.json", &BASE.replace("\"t\"", "\"changed\""))]);
    assert_eq!(
        rig.fog(),
        strengths(&[("a", Strength::Thick), ("b", Strength::Thin)])
    );
    let source = run(rig.dir.path(), &["show", "main:system-map.json"]);
    let mut user = read_user(&rig.file(), &rig.main);
    // The map says core; Daniel says black box for a, interface for b.
    user.tiers.insert("a".into(), "black-box".into());
    user.tiers.insert("b".into(), "interface".into());
    assert!(effective(&user, &source).is_empty());
    // Interface shows a thick entry.
    user.tiers.insert("a".into(), "interface".into());
    assert_eq!(
        effective(&user, &source),
        strengths(&[("a", Strength::Thick)])
    );
    // Daniel's core over the map's own black box.
    let black = source.replace(
        r#""id":"b","name":"B","caption":"c","description":"d","tier":"core""#,
        r#""id":"b","name":"B","caption":"c","description":"d","tier":"black-box""#,
    );
    user.tiers.clear();
    assert_eq!(
        effective(&user, &black),
        strengths(&[("a", Strength::Thick)])
    );
    user.tiers.insert("b".into(), "core".into());
    assert_eq!(
        effective(&user, &black),
        strengths(&[("a", Strength::Thick), ("b", Strength::Thin)])
    );
}

/// The commits `part`'s card lists (`unread`), as Mark as caught up sends them.
fn card(rig: &Rig, part: &str) -> Vec<String> {
    rig.fog();
    let source = run(rig.dir.path(), &["show", "main:system-map.json"]);
    unread(&read_user(&rig.file(), &rig.main), &source)
        .remove(part)
        .map(|unread| unread.commits.into_iter().map(|c| c.commit).collect())
        .unwrap_or_default()
}

/// Mark as caught up on `part` with the commits its card listed.
fn know(rig: &Rig, part: &str, listed: &[String]) {
    let listed = listed.iter().cloned().collect();
    clear_commits(&rig.file(), &rig.main, None, &listed, &rig.set(&[part])).unwrap();
}

#[test]
fn mark_as_caught_up_clears_the_commits_its_card_listed_and_no_others() {
    // A commit that takes the map away or brings it back is kept by its files, which the map on screen places.
    for by_file in [false, true] {
        let rig = Rig::new();
        rig.open();
        let change = |text: &str| {
            if by_file {
                run(rig.dir.path(), &["rm", "-q", "system-map.json"]);
                rig.commit(&[]);
            }
            rig.commit(&[("system-map.json", BASE), ("a/x", text), ("b/x", text)]);
        };
        change("2");
        let first = card(&rig, "a");
        assert_eq!(first.len(), 1, "by file: {by_file}");
        assert_eq!(
            rig.raw().files.contains_key(&first[0]),
            by_file,
            "how the change is kept"
        );
        know(&rig, "a", &[]);
        assert_eq!(card(&rig, "a"), first, "an empty list clears nothing");

        // Filed after the card was drawn, or by a walk that ended between the answer and the press.
        change("3");
        let both = card(&rig, "a");
        assert_eq!(both.len(), 2);
        let newer: Vec<String> = both
            .iter()
            .filter(|c| !first.contains(c))
            .cloned()
            .collect();
        know(&rig, "a", &first);
        assert_eq!(card(&rig, "a"), newer, "by file: {by_file}");
        assert_eq!(card(&rig, "b"), both, "another part keeps its own");

        // The first tab's old list again: nothing newer goes.
        know(&rig, "a", &first);
        assert_eq!(card(&rig, "a"), newer);

        // Cleared for good: a later walk brings back nothing, and files what is new.
        know(&rig, "a", &both);
        assert!(card(&rig, "a").is_empty());
        change("4");
        let last = card(&rig, "a");
        assert_eq!(last.len(), 1);
        assert!(!both.contains(&last[0]));
    }
}

#[test]
fn a_part_with_no_tier_is_core() {
    let source = r#"{"parts":[{"id":"a","name":"A","paths":[]}]}"#;
    let mut user = UserState::default();
    user.fog.parts.insert(
        "a".into(),
        vec![Entry {
            commit: "x".into(),
            strength: Strength::Thin,
            pr: None,
            why: Vec::new(),
            lines: 0,
        }],
    );
    assert!(effective(&user, source).contains_key("a"));
}

#[test]
fn an_overlapping_walk_files_nothing_twice_and_does_not_undo_a_clear() {
    let walk = |commit: &str| {
        let thin = Change {
            strength: Strength::Thin,
            why: Vec::new(),
            lines: 0,
        };
        vec![(
            commit.to_string(),
            None,
            Filed::Parts(BTreeMap::from([("a".to_string(), thin)])),
        )]
    };
    let mut fog = FogState {
        processed: Some("d".into()),
        ..FogState::default()
    };
    // Two walks from the same start: the first files, the second finds the walk moved and is dropped.
    apply(&mut fog, "d", "h".into(), walk("x"), BASE);
    apply(&mut fog, "d", "h".into(), walk("x"), BASE);
    assert_eq!(fog.parts["a"].len(), 1);
    // A walk that runs during Mark as caught up and ends after it files what is new, and what was cleared does not come back.
    let (listed, part) = (["x".to_string()].into(), ["a".to_string()].into());
    clear_in(&mut fog, None, &listed, &part);
    apply(&mut fog, "d", "h".into(), walk("x"), BASE);
    assert!(!fog.parts.contains_key("a"));
    apply(&mut fog, "h", "i".into(), walk("y"), BASE);
    let left: Vec<&str> = fog.parts["a"].iter().map(|e| e.commit.as_str()).collect();
    assert_eq!(left, ["y"]);
    assert_eq!(fog.processed.as_deref(), Some("i"));
}

/// The PR and the reasons of the last entry filed on `part`.
fn why(rig: &Rig, part: &str) -> (Option<u64>, Vec<String>) {
    rig.fog();
    let entry = rig.raw().parts[part].last().cloned().unwrap();
    (entry.pr, entry.why)
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

#[test]
fn a_fog_entry_keeps_its_pr_and_why_for_each_kind_of_change() {
    let rig = Rig::new();
    rig.open();
    rig.commit(&[("a/x", "2"), ("a/y", "1"), ("b/x", "2")]);
    assert_eq!(why(&rig, "a"), (None, words(&["2 files"])));
    assert_eq!(why(&rig, "b"), (None, words(&["1 file"])));
    // A squash-merge names its PR; a changed law on a.
    rig.branch();
    rig.commit(&[("system-map.json", LAW_CHANGED)]);
    rig.squash();
    assert_eq!(why(&rig, "a"), (Some(7), words(&["law l1"])));
    rig.commit(&[("b/x", "3")]);
    run(
        rig.dir.path(),
        &[
            "commit",
            "--amend",
            "-qm",
            "Merge pull request #8 from a/topic",
        ],
    );
    assert_eq!(why(&rig, "b"), (Some(8), words(&["1 file"])));
    // A new link and a flow across it.
    let linked = LAW_CHANGED
        .replace(
            r#""links":[{"id":"a-b","from":"a","to":"b"}]"#,
            r#""links":[{"id":"a-b","from":"a","to":"b"},{"id":"b-c","from":"b","to":"c"}]"#,
        )
        .replace(
            r#""laws""#,
            r#""flows":[{"id":"f","name":"F","hops":[{"link":"b-c","text":"x"}]}],"laws""#,
        );
    rig.commit(&[("system-map.json", &linked)]);
    assert_eq!(why(&rig, "c"), (None, words(&["link b-c", "flow f"])));
    // Paths, and a part added.
    let moved = linked
        .replace(r#""paths":["c/"]"#, r#""paths":["c/","d/"]"#)
        .replace(r#""parts":["#, r#""parts":[{"id":"e","name":"E","caption":"c","description":"d","tier":"core","paths":["e/"]},"#);
    rig.commit(&[("system-map.json", &moved)]);
    assert_eq!(why(&rig, "c"), (None, words(&["paths"])));
    assert_eq!(why(&rig, "e"), (None, words(&["added"])));
    // Only its words: the field that changed.
    rig.commit(&[(
        "system-map.json",
        &moved.replace(
            r#""name":"B","caption":"c""#,
            r#""name":"B","caption":"new""#,
        ),
    )]);
    assert_eq!(why(&rig, "b"), (None, words(&["caption"])));
}

#[test]
fn an_entry_filed_before_it_kept_why_still_loads() {
    let entry: Entry = serde_json::from_str(r#"{"commit":"abc","strength":"thick"}"#).unwrap();
    assert_eq!((entry.pr, entry.why), (None, Vec::new()));
}

#[test]
fn an_older_state_file_without_fog_reads() {
    let rig = Rig::new();
    std::fs::write(
        rig.file(),
        format!(r#"{{"projects":{{"{}":{{"positions":{{}}}}}}}}"#, rig.main),
    )
    .unwrap();
    assert_eq!(rig.raw(), FogState::default());
}

// ---- Reading a brief clears the fog it would cause (spec #334, ticket #342).

impl Rig {
    fn head(&self) -> String {
        run(self.dir.path(), &["rev-parse", "HEAD"])
    }
    /// Starts a PR branch from main.
    fn branch(&self) {
        run(self.dir.path(), &["checkout", "-q", "-b", "pr"]);
    }
    /// Squash-merges the PR branch into main, as `Title (#7)`.
    fn squash(&self) {
        run(self.dir.path(), &["checkout", "-q", "main"]);
        run(self.dir.path(), &["merge", "--squash", "pr"]);
        run(self.dir.path(), &["commit", "-q", "-m", "Title (#7)"]);
    }
    fn read(&self, chapter: usize, head: &str, lit: &[&[&str]], at: u64) -> BTreeSet<String> {
        let lit = lit
            .iter()
            .map(|c| c.iter().map(ToString::to_string).collect())
            .collect();
        mark_read(&self.file(), &self.main, 7, chapter, head, lit, at).unwrap()
    }
    fn read_merged(&self, chapter: usize, head: &str, lit: &[&[&str]]) -> PrRead {
        let commit = self.head();
        let brief = studio_understanding::pr_brief::StoredBrief {
            pr: 7,
            head: head.into(),
            ..Default::default()
        };
        let lit = lit.iter().map(|parts| words(parts)).collect();
        let user = update_user(&self.file(), &self.main, |u| {
            mark_past(u, BASE, commit.clone(), chapter, &brief, lit, 1);
        })
        .unwrap();
        user.fog.past_reads[&commit].clone()
    }
    /// "I know this" on every part.
    fn clear_all(&self) {
        for part in ["a", "b", "c"] {
            know(self, part, &card(self, part));
        }
    }
    fn set(&self, parts: &[&str]) -> BTreeSet<String> {
        parts.iter().map(ToString::to_string).collect()
    }
}

const LAW_CHANGED: &str = r#"{"version":1,
  "parts":[
    {"id":"a","name":"A","caption":"c","description":"d","tier":"core","paths":["a/"]},
    {"id":"b","name":"B","caption":"c","description":"d","tier":"core","paths":["b/"]},
    {"id":"c","name":"C","caption":"c","description":"d","tier":"core","paths":["c/"]}],
  "actors":[],"links":[{"id":"a-b","from":"a","to":"b"}],"ignored":["ign/"],
  "laws":[{"id":"l1","on":"a","backing":"trust","text":"changed"}]}"#;

#[test]
fn clearing_a_set_of_commits_from_a_set_of_parts_leaves_the_rest() {
    let rig = Rig::new();
    rig.open();
    rig.commit(&[("a/x", "2"), ("b/x", "2"), ("c/x", "2")]);
    let first = rig.head();
    rig.commit(&[("a/x", "3"), ("b/x", "3")]);
    rig.fog();
    let commits: HashSet<String> = [first.clone()].into();
    clear_commits(
        &rig.file(),
        &rig.main,
        None,
        &commits,
        &rig.set(&["a", "c"]),
    )
    .unwrap();
    let raw = rig.raw();
    assert_eq!(raw.parts["a"].len(), 1, "only that commit left a");
    assert_ne!(raw.parts["a"][0].commit, first);
    assert!(!raw.parts.contains_key("c"), "c had only that commit");
    assert_eq!(raw.parts["b"].len(), 2, "b was not in the set");
}

#[test]
fn a_part_lit_by_two_chapters_clears_only_after_both_are_read() {
    let rig = Rig::new();
    rig.open();
    rig.branch();
    rig.commit(&[("a/x", "2"), ("b/x", "2")]);
    let x = rig.head();
    rig.squash();
    assert_eq!(
        rig.fog(),
        strengths(&[("a", Strength::Thin), ("b", Strength::Thin)])
    );
    let lit: &[&[&str]] = &[&["a", "b"], &["a"]];
    let done = rig.read_merged(0, &x, lit).complete_parts();
    assert_eq!(done, rig.set(&["b"]), "a still waits for chapter 1");
    assert_eq!(rig.fog(), strengths(&[("a", Strength::Thin)]));
    let read = rig.read_merged(1, &x, lit);
    let done = read.complete_parts();
    assert_eq!(done, rig.set(&["a", "b"]));
    assert!(rig.fog().is_empty());
    assert!(read.fully_read());
}

#[test]
fn a_part_no_chapter_lights_keeps_its_fog() {
    let rig = Rig::new();
    rig.open();
    rig.branch();
    rig.commit(&[("a/x", "2"), ("c/x", "2")]);
    let x = rig.head();
    rig.squash();
    rig.read_merged(0, &x, &[&["a"]]);
    assert_eq!(rig.fog(), strengths(&[("c", Strength::Thin)]));
}

#[test]
fn reading_before_the_merge_with_no_later_push_files_nothing() {
    for merge in [false, true] {
        let rig = Rig::new();
        rig.open();
        rig.branch();
        rig.commit(&[("a/x", "2"), ("b/x", "2")]);
        let x = rig.head();
        rig.read(0, &x, &[&["a", "b"]], 1);
        assert!(rig.fog().is_empty());
        if merge {
            run(rig.dir.path(), &["checkout", "-q", "main"]);
            run(
                rig.dir.path(),
                &[
                    "merge",
                    "--no-ff",
                    "-qm",
                    "Merge pull request #7 from a/pr",
                    "pr",
                ],
            );
        } else {
            rig.squash();
        }
        assert!(rig.fog().is_empty(), "{:?}", rig.fog());
    }
}

#[test]
fn a_push_after_the_read_fogs_only_the_part_it_touched_thin_or_thick_by_its_diff() {
    let rig = Rig::new();
    rig.open();
    rig.branch();
    rig.commit(&[("a/x", "2"), ("b/x", "2"), ("c/x", "2")]);
    let x = rig.head();
    rig.read(0, &x, &[&["a", "b", "c"]], 1);
    // One push edits b's files; another changes the law on a.
    rig.commit(&[("b/x", "3")]);
    rig.commit(&[("system-map.json", LAW_CHANGED)]);
    rig.squash();
    assert_eq!(
        rig.fog(),
        strengths(&[("a", Strength::Thick), ("b", Strength::Thin)])
    );
}

#[test]
fn main_merged_into_the_branch_after_the_read_fogs_nothing() {
    let rig = Rig::new();
    rig.open();
    rig.branch();
    rig.commit(&[("a/x", "2")]);
    let x = rig.head();
    rig.read(0, &x, &[&["a", "b", "c"]], 1);
    // Main moves on (its own commit fogs c), and the branch merges it in.
    run(rig.dir.path(), &["checkout", "-q", "main"]);
    rig.commit(&[("c/x", "9")]);
    run(rig.dir.path(), &["checkout", "-q", "pr"]);
    run(rig.dir.path(), &["merge", "-q", "-m", "sync", "main"]);
    rig.squash();
    assert_eq!(rig.fog(), strengths(&[("c", Strength::Thin)]));
    assert_eq!(rig.raw().parts["c"].len(), 1, "only main's own commit");
}

#[test]
fn a_brief_whose_head_is_unknown_to_git_leaves_the_fog_as_filed() {
    let rig = Rig::new();
    rig.open();
    rig.branch();
    rig.commit(&[("a/x", "2")]);
    rig.read(0, &"0".repeat(40), &[&["a"]], 1);
    rig.squash();
    assert_eq!(rig.fog(), strengths(&[("a", Strength::Thin)]));
}

#[test]
fn carrying_a_read_over_moves_every_chapter_to_the_new_head_and_keeps_what_they_light() {
    let rig = Rig::new();
    let lit: &[&[&str]] = &[&["a", "b"], &["c"]];
    rig.read(0, "h1", lit, 1);
    rig.read(1, "h1", lit, 2);
    carry_read(&rig.file(), &rig.main, 7, "h1", "h2").unwrap();
    let user = read_user(&rig.file(), &rig.main);
    let read = &user.fog.reads[&7];
    assert!(read.fully_read_at("h2"), "{read:?}");
    assert_eq!(read.lit, vec![vec!["a", "b"], vec!["c"]]);
    assert_eq!(read.chapters[&1].at, 2, "the time of the read is kept");
    assert!(!fully_read_at(&user, 7, "h1"));
}

#[test]
fn fog_at_merge_after_a_rebase_carried_over_runs_from_the_new_head() {
    let rig = Rig::new();
    let lines = |first: &str, last: &str| format!("{first}\n2\n3\n4\n5\n6\n7\n8\n9\n{last}\n");
    rig.commit(&[("a/x", &lines("1", "10"))]);
    rig.open();
    rig.branch();
    rig.commit(&[("a/x", &lines("pr", "10"))]);
    let h1 = rig.head();
    rig.read(0, &h1, &[&["a"]], 1);
    // Main edits the other end of the PR's file, and the branch is rebased onto it: the same patch.
    run(rig.dir.path(), &["checkout", "-q", "main"]);
    rig.commit(&[("a/x", &lines("1", "main"))]);
    rig.fog();
    rig.clear_all();
    run(rig.dir.path(), &["checkout", "-q", "pr"]);
    run(rig.dir.path(), &["rebase", "-q", "main"]);
    let h2 = rig.head();
    carry_read(&rig.file(), &rig.main, 7, &h1, &h2).unwrap();
    rig.squash();
    // From H1, main's own edit of a/x would fog a again; from H2 nothing changed since the read.
    assert!(rig.fog().is_empty(), "{:?}", rig.fog());
}

// ---- Commits that hold no readable map (spec #1371, ticket #1372): file entries, placed by the map on screen when fog is read.

impl Rig {
    /// A repository whose map is Personal: it lives in the checkout, kept out of Git, so no commit holds it.
    fn personal() -> Rig {
        let (dir, main) = repo();
        let rig = Rig {
            dir,
            main,
            state: tempfile::tempdir().unwrap(),
        };
        std::fs::write(
            rig.dir.path().join(".git/info/exclude"),
            "system-map.json\n",
        )
        .unwrap();
        std::fs::write(rig.dir.path().join("system-map.json"), BASE).unwrap();
        rig.commit(&[("a/x", "1"), ("b/x", "1"), ("c/x", "1"), ("ign/x", "1")]);
        rig
    }
    /// The fog `map` shows, as the map on screen, after a walk.
    fn fog_on(&self, map: &str) -> BTreeMap<String, Strength> {
        refresh(Path::new(&self.main), &self.file(), &self.main, false).unwrap();
        effective(&read_user(&self.file(), &self.main), map)
    }
}

#[test]
fn a_commit_with_no_readable_map_is_thin_mist_placed_by_the_map_on_screen() {
    let rig = Rig::personal();
    rig.open();
    rig.commit(&[("a/x", "2"), ("ign/x", "2")]);
    assert_eq!(rig.fog_on(BASE), strengths(&[("a", Strength::Thin)]));
    // A committed map that does not read, then one that does again: both commits are filed by their paths.
    let rig = Rig::new();
    rig.open();
    rig.commit(&[("system-map.json", "{ not a map"), ("a/x", "2")]);
    rig.commit(&[("system-map.json", BASE), ("b/x", "2")]);
    assert_eq!(
        rig.fog(),
        strengths(&[("a", Strength::Thin), ("b", Strength::Thin)])
    );
}

/// `BASE` with part `id`'s paths set to `paths`.
fn owning(map: &str, id: &str, paths: &str) -> String {
    let at = map.find(&format!(r#""id":"{id}""#)).unwrap();
    let start = at + map[at..].find(r#""paths":"#).unwrap();
    let end = start + map[start..].find(']').unwrap() + 1;
    format!("{}\"paths\":{paths}{}", &map[..start], &map[end..])
}

#[test]
fn unread_changes_follow_the_map_on_screen_however_it_changed_since() {
    let rig = Rig::personal();
    rig.open();
    rig.commit(&[("a/x", "2"), ("a/y", "1"), ("b/x", "2")]);
    let d =
        r#"{"id":"d","name":"D","caption":"c","description":"d","tier":"core","paths":["a/y"]},"#;
    let rebuilt = r#"{"version":2,"parts":[{"id":"web","name":"Web","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["a/","b/"]}],
      "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    let cases: [(&str, String, &[&str]); 7] = [
        ("as filed", BASE.into(), &["a", "b"]),
        (
            "a renamed, its id changed",
            BASE.replace(r#""id":"a","name":"A""#, r#""id":"front","name":"A""#),
            &["b", "front"],
        ),
        (
            "a split, a/y to a new part",
            BASE.replace(r#""parts":["#, &format!(r#""parts":[{d}"#))
                .replace(r#""paths":["a/"]"#, r#""paths":["a/x"]"#),
            &["a", "b", "d"],
        ),
        (
            "b merged into a",
            owning(&owning(BASE, "a", r#"["a/","b/"]"#), "b", "[]"),
            &["a"],
        ),
        (
            "b's folder reassigned to c",
            owning(&owning(BASE, "c", r#"["c/","b/"]"#), "b", "[]"),
            &["a", "c"],
        ),
        ("the map rebuilt", rebuilt.into(), &["web"]),
        // No part owns b/ for a while: its change is kept, unseen, until the folder is placed again.
        ("b/ owned by no part", owning(BASE, "b", "[]"), &["a"]),
    ];
    let again: (&str, String, &[&str]) = ("b/ placed again", BASE.into(), &["a", "b"]);
    for (case, map, misted) in cases.iter().chain([&again]) {
        let shown: Vec<String> = rig.fog_on(map).into_keys().collect();
        assert_eq!(shown, words(misted), "{case}");
    }
}

#[test]
fn the_commit_adding_the_map_and_ignored_paths_mist_nothing() {
    let rig = Rig::personal();
    rig.open();
    rig.commit(&[("ign/x", "2")]);
    // Track with Git: the map file is committed.
    run(rig.dir.path(), &["add", "-f", "system-map.json"]);
    run(rig.dir.path(), &["commit", "-q", "-m", "Track the map"]);
    assert!(rig.fog().is_empty(), "{:?}", rig.fog());
    let paths: Vec<String> = rig
        .raw()
        .files
        .into_values()
        .flat_map(|f| f.paths.into_keys())
        .collect();
    assert_eq!(
        paths,
        ["ign/x"],
        "the map file is not kept; an ignored path is"
    );
    // Commits that land while the project has no map at all file nothing: a Personal map made later starts clear, and only what
    // lands after it mists.
    let rig = Rig::personal();
    std::fs::remove_file(rig.dir.path().join("system-map.json")).unwrap();
    rig.open();
    rig.commit(&[("a/x", "2"), ("b/x", "2")]);
    rig.fog_on(BASE);
    std::fs::write(rig.dir.path().join("system-map.json"), BASE).unwrap();
    assert_eq!(rig.fog_on(BASE), BTreeMap::new(), "a new map starts clear");
    rig.commit(&[("a/x", "3")]);
    assert_eq!(rig.fog_on(BASE), strengths(&[("a", Strength::Thin)]));
}

#[test]
fn catching_up_clears_only_the_paths_the_part_owns_in_what_it_covered() {
    // Mark as caught up on a: b keeps its path of the same commit, and a later change to a mists it again.
    let rig = Rig::personal();
    rig.open();
    rig.commit(&[("a/x", "2"), ("b/x", "2")]);
    assert_eq!(rig.fog_on(BASE).len(), 2);
    know(&rig, "a", &[rig.head()]);
    assert_eq!(rig.fog_on(BASE), strengths(&[("b", Strength::Thin)]));
    rig.commit(&[("a/x", "3")]);
    assert_eq!(
        rig.fog_on(BASE),
        strengths(&[("a", Strength::Thin), ("b", Strength::Thin)])
    );
    // A catch-up of a covered its first commit; one that landed after it was written keeps its mist, and b is untouched.
    let rig = Rig::personal();
    rig.open();
    rig.commit(&[("a/x", "2"), ("b/x", "2")]);
    let covered = rig.head();
    rig.commit(&[("a/x", "3")]);
    let later = rig.head();
    rig.fog_on(BASE);
    crate::part_catch_ups::complete(
        &rig.file(),
        &rig.main,
        None,
        "a",
        std::slice::from_ref(&covered),
    )
    .unwrap();
    let unread = unread(&read_user(&rig.file(), &rig.main), BASE);
    let commits = |part: &str| -> Vec<String> {
        unread[part]
            .commits
            .iter()
            .map(|c| c.commit.clone())
            .collect()
    };
    assert_eq!((commits("a"), commits("b")), (vec![later], vec![covered]));
    // A brief chapter of PR 7 that lights a, read to its end after the merge, before the walk or after it: a's paths of that PR go, b's
    // stay. So they do beside a Personal map, whose parts the brief does not light.
    for (beside, walked) in [(false, false), (false, true), (true, false), (true, true)] {
        let rig = if beside { Rig::new() } else { Rig::personal() };
        if beside {
            save_mine(Path::new(&rig.main), MINE);
        }
        rig.open();
        rig.branch();
        rig.commit(&[("a/x", "2"), ("b/x", "2")]);
        let x = rig.head();
        rig.squash();
        if walked {
            assert_eq!(rig.fog_on(BASE).len(), 2);
        }
        rig.read_merged(0, &x, &[&["a"]]);
        rig.commit(&[("ign/x", "2")]);
        let case = format!("beside {beside}, walked {walked}");
        assert_eq!(
            rig.fog_on(BASE),
            strengths(&[("b", Strength::Thin)]),
            "{case}"
        );
        assert_eq!(
            rig.fog_on(MINE),
            strengths(&[("rest", Strength::Thin)]),
            "{case}"
        );
    }
}

#[test]
fn a_brief_read_before_the_merge_files_only_the_paths_changed_after() {
    // The commits hold no map; or they hold the team's, and beside it is a Personal map, whose parts no brief lights. In the last case
    // the next landing hands the parts' files to others, and one walk reads both.
    for (case, beside, later) in [
        ("no map in the commits", false, false),
        ("beside a Personal map", true, false),
        ("beside one, the team's parts change later", true, true),
    ] {
        let rig = if beside { Rig::new() } else { Rig::personal() };
        if beside {
            save_mine(Path::new(&rig.main), MINE);
        }
        rig.open();
        rig.branch();
        rig.commit(&[("a/x", "2"), ("b/x", "2"), ("c/x", "2")]);
        let x = rig.head();
        // Chapters light a and b; c is in no chapter, so it keeps its change whatever was read.
        rig.read(0, &x, &[&["a", "b"]], 1);
        rig.commit(&[("b/x", "3")]);
        rig.squash();
        let squash = rig.head();
        if later {
            let renamed = BASE.replace(r#""id":"a","name":"A""#, r#""id":"front","name":"A""#);
            rig.commit(&[("system-map.json", &renamed)]);
        }
        rig.fog_on(BASE);
        let raw = rig.raw();
        let left: Vec<&String> = raw.files[&squash].paths.keys().collect();
        assert_eq!(left, ["b/x", "c/x"], "{case}");
        assert!(raw.parts.is_empty(), "{case}");
    }
}

#[test]
fn the_unread_commits_of_a_part_are_placed_as_its_mist_with_their_lines() {
    let rig = Rig::new();
    rig.open();
    // A tracked commit, then one whose committed map does not read.
    rig.commit(&[("a/z", "1\n2\n3\n")]);
    let tracked = rig.head();
    rig.commit(&[
        ("system-map.json", "{ not a map"),
        ("a/y", "1\n2\n"),
        ("b/x", "  1  "),
    ]);
    let unreadable = rig.head();
    rig.commit(&[("system-map.json", BASE)]);
    let shown = rig.fog();
    let user = read_user(&rig.file(), &rig.main);
    let source = run(rig.dir.path(), &["show", "main:system-map.json"]);
    let unread = unread(&user, &source);
    assert_eq!(
        unread.keys().collect::<Vec<_>>(),
        shown.keys().collect::<Vec<_>>(),
        "the same parts"
    );
    let row = |c: &UnreadCommit| {
        (
            c.commit.clone(),
            c.pr,
            c.why.clone(),
            c.paths.clone(),
            c.lines,
        )
    };
    assert_eq!(
        unread["a"].commits.iter().map(row).collect::<Vec<_>>(),
        [
            (tracked, None, words(&["1 file"]), vec![], 3),
            (
                unreadable.clone(),
                None,
                words(&["1 file"]),
                words(&["a/y"]),
                2
            ),
        ]
    );
    assert_eq!(unread["a"].lines, 5);
    // A change of whitespace only still mists, at 0 lines.
    assert_eq!(
        unread["b"].commits.iter().map(row).collect::<Vec<_>>(),
        [(unreadable, None, words(&["1 file"]), words(&["b/x"]), 0)]
    );
    // A Black box part shows no mist, so it has no unread commits either.
    let mut user = user;
    user.tiers.insert("a".into(), "black-box".into());
    assert!(!crate::fog::unread(&user, &source).contains_key("a"));
}

#[test]
fn a_state_file_from_before_file_entries_reads_and_survives_the_first_walk() {
    let rig = Rig::personal();
    let start = rig.head();
    std::fs::write(
        rig.file(),
        format!(
            r#"{{"projects":{{{}:{{"positions":{{}},"tiers":{{}},
              "fog":{{"first":"{start}","processed":"{start}","reviews_started":true,
                "parts":{{"c":[{{"commit":"{start}","strength":"thick","pr":3,"why":["law l1"]}}]}},
                "reads":{{"3":{{"lit":[["c"]],"chapters":{{"0":{{"head":"{start}","at":5}}}}}}}}}},
              "staleness":{{"since":1,"parts":{{"c":{{"at":5,"kind":"know"}}}}}}}}}}}}"#,
            // A Windows path's backslashes need JSON escaping.
            serde_json::to_string(&rig.main).unwrap()
        ),
    )
    .unwrap();
    let before = read_user(&rig.file(), &rig.main);
    assert_eq!(before.fog.parts["c"][0].lines, 0);
    assert!(before.fog.files.is_empty());
    rig.commit(&[("a/x", "2")]);
    assert_eq!(
        rig.fog_on(BASE),
        strengths(&[("a", Strength::Thin), ("c", Strength::Thick)])
    );
    let after = read_user(&rig.file(), &rig.main);
    assert_eq!(after.fog.parts, before.fog.parts);
    assert_eq!(after.fog.reads, before.fog.reads);
    assert_eq!(after.staleness, before.staleness);
}

// ---- A Personal map beside a team's (spec #1713, ticket #1747): what lands is filed by its paths, for both maps.

/// A Personal map whose part ids are not `BASE`'s: `app` owns a/, `rest` owns b/ and c/.
const MINE: &str = r#"{"version":2,"parts":[
    {"id":"app","name":"App","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["a/"]},
    {"id":"rest","name":"Rest","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["b/","c/"]}],
  "actors":[],"links":[],"ignored":[],"laws":[]}"#;

/// Saves `map` as the Personal map of the repository at `main`.
fn save_mine(main: &Path, map: &str) {
    let place = main.join(".git/plotkeeper/system-map.json");
    std::fs::create_dir_all(place.parent().unwrap()).unwrap();
    std::fs::write(place, map).unwrap();
}

#[test]
fn beside_a_personal_map_what_lands_mists_the_parts_of_either_map_that_own_it() {
    use crate::personal_map::{Which, map_show};
    crate::isolated_home::set();
    for (which, part, left) in [
        (Which::Mine, "app", [("rest", Strength::Thin)]),
        (Which::Team, "a", [("b", Strength::Thin)]),
    ] {
        let rig = Rig::new();
        let main = Path::new(&rig.main);
        rig.open();
        // Filed by part, before the Personal map came.
        rig.commit(&[("c/x", "2")]);
        assert_eq!(rig.fog(), strengths(&[("c", Strength::Thin)]));
        let before = rig.raw();
        save_mine(main, MINE);
        map_show(&rig.main, which).unwrap();
        // A changed law is thick by part; beside a Personal map the mist is thin, by the files alone.
        rig.commit(&[("a/x", "2"), ("b/x", "2"), ("system-map.json", LAW_CHANGED)]);
        let commit = rig.head();
        assert_eq!(
            rig.fog_on(MINE),
            strengths(&[("app", Strength::Thin), ("rest", Strength::Thin)]),
            "{which:?}"
        );
        assert_eq!(
            rig.fog(),
            strengths(&[
                ("a", Strength::Thin),
                ("b", Strength::Thin),
                ("c", Strength::Thin)
            ]),
            "{which:?}"
        );
        assert_eq!(rig.raw().parts, before.parts, "{which:?}: as it was");
        // The build before this one reads the entry: a file entry with the fields it knows.
        let stored: Value = serde_json::from_slice(&std::fs::read(rig.file()).unwrap()).unwrap();
        assert_eq!(
            stored["projects"][&rig.main]["fog"]["files"][&commit],
            serde_json::json!({"pr": null, "paths": {"a/x": 2, "b/x": 2}}),
            "{which:?}"
        );
        // Caught up on the map on screen, the part stays clear on it when the next commit lands.
        know(&rig, part, &[commit]);
        rig.commit(&[("ign/x", "2")]);
        let shown = match which {
            Which::Mine => rig.fog_on(MINE),
            Which::Team => {
                let mut team = rig.fog();
                team.remove("c");
                team
            }
        };
        assert_eq!(shown, strengths(&left), "{which:?}");
        // Without the Personal map, by part again.
        std::fs::remove_file(main.join(".git/plotkeeper/system-map.json")).unwrap();
        rig.commit(&[("system-map.json", BASE)]);
        assert_eq!(rig.fog()["a"], Strength::Thick, "{which:?}");
    }
}

#[test]
fn a_map_that_does_not_read_costs_the_one_beside_it_no_mist() {
    let broken = "{ not a map";
    for (case, mine, team, on) in [
        ("the team's does not read", MINE, broken, (MINE, "app")),
        ("the Personal one does not read", broken, BASE, (BASE, "a")),
    ] {
        let rig = Rig::new();
        rig.commit(&[("system-map.json", team), ("c/x", "2")]);
        save_mine(Path::new(&rig.main), mine);
        rig.open();
        rig.commit(&[("a/x", "2")]);
        let (map, part) = on;
        assert_eq!(
            rig.fog_on(map),
            strengths(&[(part, Strength::Thin)]),
            "{case}"
        );
    }
}

#[test]
fn a_commit_walked_again_after_a_personal_map_came_or_went_is_filed_once() {
    for came in [true, false] {
        let rig = Remote::new();
        let place = rig.o.main.join(".git/plotkeeper/system-map.json");
        if !came {
            save_mine(&rig.o.main, MINE);
        }
        rig.local(&[("a/x", "2")]);
        assert_eq!(rig.fog(), misted(&[("a", &["a/x=2"])]));
        let before = read_user(&rig.file(), &rig.project()).fog;
        if came {
            save_mine(&rig.o.main, MINE);
        } else {
            std::fs::remove_file(&place).unwrap();
        }
        // The branches part and the merge joins them, so the walk reads the local commit again.
        rig.fetched(&[("b/x", "2")]);
        rig.fog();
        rig.rewrite(&["merge", "-q", "--no-edit", "origin/trunk"], "merge");
        let fog = rig.fog();
        assert_eq!(fog["a"], ["a/x=2"], "came {came}");
        let after = read_user(&rig.file(), &rig.project()).fog;
        assert_eq!(after.parts.get("a"), before.parts.get("a"), "came {came}");
    }
}

// Next to read's map. Dependents: d and e on b; d on c; on a only c, however many links reach it (an actor's, its own and a
// duplicate don't count).
const NEXT_MAP: &str = r#"{"version":2,
      "parts":[
        {"id":"a","name":"A","caption":"c","purpose":"p","holds":[],"tier":"interface","paths":["a/"]},
        {"id":"b","name":"B","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["b/"]},
        {"id":"c","name":"C","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["c/"]},
        {"id":"d","name":"D","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["d/"]},
        {"id":"e","name":"E","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["e/"]}],
      "actors":[{"id":"u","name":"U"}],
      "links":[{"id":"u-a","from":"u","to":"a"},{"id":"a-a","from":"a","to":"a"},{"id":"c-a","from":"c","to":"a"},
        {"id":"c-a2","from":"c","to":"a"},{"id":"d-b","from":"d","to":"b"},{"id":"e-b","from":"e","to":"b"},
        {"id":"d-c","from":"d","to":"c"}],
      "ignored":[],"laws":[]}"#;

#[test]
fn next_to_read_is_thick_first_then_unread_lines_then_dependents_then_part_id() {
    let source = NEXT_MAP;
    let thick = |lines| (Strength::Thick, lines);
    let thin = |lines| (Strength::Thin, lines);
    const THICK: &str = "a law, link or flow changed here";
    const LINES: &str = "the most changed since you caught up";
    // Each case: the per-part entries by part, one file entry's paths with their lines, and Next to read with its reason.
    type Case<'a> = (
        &'a str,
        Vec<(&'a str, Vec<(Strength, u64)>)>,
        Vec<(&'a str, u64)>,
        Option<(&'a str, &'a str)>,
    );
    let cases: Vec<Case> = vec![
        ("nothing misted", vec![], vec![], None),
        (
            "a 3-line thick change beats a 600-line thin one",
            vec![("c", vec![thick(3)]), ("b", vec![thin(600)])],
            vec![],
            Some(("c", THICK)),
        ),
        (
            "15 small commits lose to one large change",
            vec![("c", vec![thin(1); 15])],
            vec![("d/x", 40)],
            Some(("d", LINES)),
        ),
        (
            "equal lines go to more dependents",
            vec![("a", vec![thick(5)]), ("b", vec![thick(5)])],
            vec![],
            Some(("b", THICK)),
        ),
        (
            "the reason names two dependents",
            vec![("b", vec![thin(9)]), ("c", vec![thin(2)])],
            vec![],
            Some((
                "b",
                "the most changed since you caught up, and 2 parts depend on it",
            )),
        ),
        (
            "the reason names one dependent",
            vec![("c", vec![thin(2), thin(1)]), ("d", vec![thin(2)])],
            vec![],
            Some((
                "c",
                "the most changed since you caught up, and 1 part depends on it",
            )),
        ),
        (
            "Interface-only and Core thick tie on lines, not tier",
            vec![("c", vec![thick(5)]), ("a", vec![thick(5)])],
            vec![],
            Some(("a", THICK)),
        ),
        (
            "equal lines and dependents go to the first part id",
            vec![("e", vec![thin(4)]), ("d", vec![thin(4)])],
            vec![],
            Some(("d", LINES)),
        ),
    ];
    for (case, parts, files, want) in cases {
        let mut user = UserState::default();
        for (part, entries) in parts {
            let entries = entries
                .into_iter()
                .enumerate()
                .map(|(i, (strength, lines))| Entry {
                    commit: format!("{part}{i}"),
                    strength,
                    pr: None,
                    why: Vec::new(),
                    lines,
                });
            user.fog.parts.insert(part.into(), entries.collect());
        }
        if !files.is_empty() {
            let paths = files.into_iter().map(|(p, l)| (p.to_string(), l)).collect();
            user.fog
                .files
                .insert("f".into(), FileEntry { pr: None, paths });
        }
        let got = next(&unread(&user, source), source);
        let want = want.map(|(part, why)| NextToRead {
            part: part.into(),
            why: why.into(),
        });
        assert_eq!(got, want, "{case}");
    }
}

// ---- Which branch fog walks (#1377): the local default branch when it holds `origin`'s tip, else `origin`'s.

/// A clone `main` of a bare origin (default branch `trunk`) and a second clone `seed` that lands commits on the remote, both holding
/// `BASE`'s map, with fog opened in `main`.
struct Remote {
    o: studio_test_support::Origin,
    state: tempfile::TempDir,
    /// Each commit the case made, by its sha: what it is called in the case's expectations.
    names: std::cell::RefCell<BTreeMap<String, String>>,
}
impl Remote {
    fn new() -> Remote {
        let o = studio_test_support::origin();
        let rig = Remote {
            o,
            state: tempfile::tempdir().unwrap(),
            names: Default::default(),
        };
        rig.land(&[("system-map.json", BASE), ("a/x", "1"), ("b/x", "1")]);
        rig.main(&["pull", "-q", "--ff-only"]);
        refresh(&rig.o.main, &rig.file(), &rig.project(), true).unwrap();
        rig
    }
    fn project(&self) -> String {
        self.o.main.display().to_string()
    }
    fn file(&self) -> std::path::PathBuf {
        self.state.path().join("map-state.json")
    }
    fn main(&self, args: &[&str]) -> String {
        run(&self.o.main, args)
    }
    /// Commits `files` in `dir`, named by them (`a/x=2`).
    fn write(&self, dir: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        run(dir, &["add", "-A"]);
        run(dir, &["commit", "-q", "-m", "change"]);
        let name: Vec<String> = files.iter().map(|(f, t)| format!("{f}={t}")).collect();
        self.name(dir, &name.join(" "));
    }
    /// Calls the commit `dir` is at `name`.
    fn name(&self, dir: &Path, name: &str) {
        let sha = run(dir, &["rev-parse", "HEAD"]);
        self.names.borrow_mut().insert(sha, name.to_string());
    }
    /// A commit lands on the remote, as a merged PR does.
    fn land(&self, files: &[(&str, &str)]) {
        let seed = &self.o.seed;
        run(seed, &["fetch", "-q"]);
        run(seed, &["reset", "-q", "--hard", "origin/trunk"]);
        self.write(seed, files);
        run(seed, &["push", "-q", "origin", "trunk"]);
    }
    /// A commit lands on the remote, and `main` fetches it.
    fn fetched(&self, files: &[(&str, &str)]) {
        self.land(files);
        self.main(&["fetch", "-q"]);
    }
    /// `main` runs `args`, which rewrite its history, and calls the commit it ends at `name`.
    fn rewrite(&self, args: &[&str], name: &str) {
        self.main(args);
        self.name(&self.o.main, name);
    }
    /// The fog holds a file entry on `path` of a commit gc removed.
    fn gone(&self, path: &str) {
        update_user(&self.file(), &self.project(), |u| {
            let paths = [(path.to_string(), 1)].into();
            let entry = FileEntry { pr: None, paths };
            u.fog.files.insert("0".repeat(40), entry);
        })
        .unwrap();
    }
    /// A local commit on `main`'s default branch.
    fn local(&self, files: &[(&str, &str)]) {
        self.write(&self.o.main, files);
    }
    /// The parts misted, each with its stored commits by name, per-part and file entries alike; one the case did not name is `?`.
    fn fog(&self) -> BTreeMap<String, Vec<String>> {
        refresh(&self.o.main, &self.file(), &self.project(), false).unwrap();
        let user = read_user(&self.file(), &self.project());
        let source = self.main(&["show", "origin/trunk:system-map.json"]);
        let placed = placed(&user, &source);
        let names = self.names.borrow();
        effective(&user, &source)
            .into_keys()
            .map(|part| {
                let mut commits: Vec<String> = placed[&part]
                    .iter()
                    .map(|c| names.get(&c.commit).cloned().unwrap_or("?".into()))
                    .collect();
                commits.sort();
                (part, commits)
            })
            .collect()
    }
}

fn misted(pairs: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    pairs
        .iter()
        .map(|(id, c)| (id.to_string(), words(c)))
        .collect()
}

#[test]
fn fog_walks_local_commits_and_keeps_unread_changes_over_rewritten_history() {
    // Each case: the steps, each a git action then the fog it leaves (misted parts, each with its stored commits by name).
    type Step = (
        fn(&Remote),
        &'static [(&'static str, &'static [&'static str])],
    );
    let cases: &[(&str, &[Step])] = &[
        (
            "a local commit mists before a push and once after it",
            &[
                (|r| r.local(&[("a/x", "2")]), &[("a", &["a/x=2"])]),
                (
                    |r| {
                        r.main(&["push", "-q", "origin", "trunk"]);
                    },
                    &[("a", &["a/x=2"])],
                ),
            ],
        ),
        (
            "pull --rebase over a PR merged on the remote keeps its mist and drops the old copies",
            &[
                (|r| r.local(&[("a/x", "2")]), &[("a", &["a/x=2"])]),
                (|r| r.land(&[("b/x", "2")]), &[("a", &["a/x=2"])]),
                (
                    |r| r.rewrite(&["pull", "-q", "--rebase"], "a/x=2 rebased"),
                    &[("a", &["a/x=2 rebased"]), ("b", &["b/x=2"])],
                ),
            ],
        ),
        (
            "a fetch seen before the rebase keeps both sides, then drops the rebased commit's old copy",
            &[
                (|r| r.local(&[("a/x", "2")]), &[("a", &["a/x=2"])]),
                (
                    |r| r.fetched(&[("b/x", "2")]),
                    &[("a", &["a/x=2"]), ("b", &["b/x=2"])],
                ),
                (
                    |r| r.rewrite(&["rebase", "-q", "origin/trunk"], "a/x=2 rebased"),
                    &[("a", &["a/x=2 rebased"]), ("b", &["b/x=2"])],
                ),
            ],
        ),
        (
            "a reset that drops a local commit drops its mist",
            &[
                (|r| r.local(&[("a/x", "2")]), &[("a", &["a/x=2"])]),
                (
                    |r| {
                        r.main(&["reset", "-q", "--hard", "origin/trunk"]);
                    },
                    &[],
                ),
            ],
        ),
        (
            "divergence keeps unread changes on both sides until a merge reconciles them",
            &[
                (|r| r.local(&[("a/x", "2")]), &[("a", &["a/x=2"])]),
                (
                    |r| r.fetched(&[("b/x", "2")]),
                    &[("a", &["a/x=2"]), ("b", &["b/x=2"])],
                ),
                // The merge commit's own diff repeats the remote's change: a duplicate, never a loss.
                (
                    |r| r.rewrite(&["merge", "-q", "--no-edit", "origin/trunk"], "merge"),
                    &[("a", &["a/x=2"]), ("b", &["b/x=2", "merge"])],
                ),
            ],
        ),
        (
            "an entry of a commit gc removed stays when the tip moves",
            &[(
                |r| {
                    r.gone("a/x");
                    r.fetched(&[("b/x", "2")]);
                },
                &[("a", &["?"]), ("b", &["b/x=2"])],
            )],
        ),
        (
            "a branch behind origin's walks origin's",
            &[(|r| r.fetched(&[("b/x", "2")]), &[("b", &["b/x=2"])])],
        ),
    ];
    for (case, steps) in cases {
        let rig = Remote::new();
        for (i, (step, expected)) in steps.iter().enumerate() {
            step(&rig);
            assert_eq!(rig.fog(), misted(expected), "{case}, step {i}");
        }
    }
}

// ---- One walk lists each commit's subject and reuses the parent's map (spec #1429, ticket #1440).

#[test]
fn one_walk_over_a_map_changed_removed_added_again_and_changed_files_each_commit_by_its_own_maps() {
    let rig = Rig::new();
    rig.open();
    let dir = rig.dir.path();
    let land = |message: &str| {
        run(dir, &["add", "-A"]);
        run(
            dir,
            &["commit", "-q", "--allow-empty-message", "-m", message],
        );
    };
    // Changes the map: a new link b-c, thick on b and c.
    let linked = BASE.replace(
        r#""links":[{"id":"a-b","from":"a","to":"b"}]"#,
        r#""links":[{"id":"a-b","from":"a","to":"b"},{"id":"b-c","from":"b","to":"c"}]"#,
    );
    std::fs::write(dir.join("system-map.json"), &linked).unwrap();
    land("Link b to c (#11)");
    // Removes the map and changes a file b owns.
    std::fs::remove_file(dir.join("system-map.json")).unwrap();
    std::fs::write(dir.join("b/x"), "2").unwrap();
    land("Drop the map");
    // Adds the map again, with other text, and changes a file a owns.
    let again = BASE.replace(r#""caption":"c""#, r#""caption":"d""#);
    std::fs::write(dir.join("system-map.json"), &again).unwrap();
    std::fs::write(dir.join("a/x"), "2").unwrap();
    land("Merge pull request #12 from a/topic");
    // Changes the map once more: a new link a-c, thick on a and c. The subject is empty, and it is the last line `git` prints.
    let relinked = again.replace(
        r#""links":[{"id":"a-b","from":"a","to":"b"}]"#,
        r#""links":[{"id":"a-b","from":"a","to":"b"},{"id":"a-c","from":"a","to":"c"}]"#,
    );
    std::fs::write(dir.join("system-map.json"), &relinked).unwrap();
    land("");

    assert_eq!(
        rig.fog(),
        strengths(&[
            ("a", Strength::Thick),
            ("b", Strength::Thick),
            ("c", Strength::Thick)
        ])
    );
    let fog = rig.raw();
    let entries = |part: &str| -> Vec<(Option<u64>, Strength, Vec<String>)> {
        fog.parts[part]
            .iter()
            .map(|e| (e.pr, e.strength, e.why.clone()))
            .collect()
    };
    assert_eq!(
        entries("a"),
        [(None, Strength::Thick, words(&["link a-c"]))]
    );
    assert_eq!(
        entries("b"),
        [(Some(11), Strength::Thick, words(&["link b-c"]))]
    );
    assert_eq!(
        entries("c"),
        [
            (Some(11), Strength::Thick, words(&["link b-c"])),
            (None, Strength::Thick, words(&["link a-c"])),
        ]
    );
    // The commits with no map before or after file their paths: the one that removed it, and the one that added it again.
    // The entries are keyed by commit hash, so they are put in PR order.
    let mut files: Vec<(Option<u64>, BTreeMap<String, u64>)> = fog
        .files
        .values()
        .map(|f| (f.pr, f.paths.clone()))
        .collect();
    files.sort();
    assert_eq!(
        files,
        [
            (None, BTreeMap::from([("b/x".to_string(), 2)])),
            (Some(12), BTreeMap::from([("a/x".to_string(), 2)]))
        ]
    );
}

// ---- A failed git fails the whole walk (spec #1683): no landed commit loses its mist.

impl Rig {
    /// Takes the object `name` names out of the repository, so git fails to read it; calling what it returns puts it back.
    fn lose(&self, name: &str) -> impl FnOnce() + use<> {
        let sha = run(self.dir.path(), &["rev-parse", name]);
        let (folder, file) = sha.split_at(2);
        let object = self.dir.path().join(".git/objects").join(folder).join(file);
        let kept = self.state.path().join(&sha);
        std::fs::rename(&object, &kept).unwrap();
        move || std::fs::rename(kept, object).unwrap()
    }
    /// Lands `files` as PR `pr`'s squash merge.
    fn land(&self, pr: u64, files: &[(&str, &str)]) {
        self.commit(files);
        let subject = format!("Title (#{pr})");
        run(
            self.dir.path(),
            &["commit", "-q", "--amend", "-m", &subject],
        );
    }
}

#[test]
fn a_git_that_fails_on_one_landed_commit_files_nothing_and_the_next_walk_files_them_all() {
    crate::isolated_home::set();
    // Three PRs land; `lost` is what git cannot read. The second changes the map, so each side of it is a map of its own.
    for (case, lost) in [
        ("the changed files", "main~1^{tree}"),
        ("the merge base", "main~3"),
        ("the map at a landed commit", "main~1:system-map.json"),
        ("the map at its parent", "main~2:system-map.json"),
        ("the map on the default branch", "main:system-map.json"),
    ] {
        let rig = Rig::new();
        rig.open();
        let opened = rig.raw();
        let named = |b: &str| BASE.replace(r#""name":"B""#, &format!(r#""name":"{b}""#));
        rig.land(7, &[("a/x", "2"), ("system-map.json", &named("B1"))]);
        rig.land(8, &[("b/x", "2"), ("system-map.json", &named("B2"))]);
        rig.land(9, &[("c/x", "2"), ("system-map.json", &named("B3"))]);
        // PR 7 has a review, so its merge is recorded, once every commit was read.
        let review = crate::map_review::review_file(rig.state.path(), &rig.main, 7);
        std::fs::create_dir_all(review.parent().unwrap()).unwrap();
        std::fs::write(review, "{}").unwrap();
        let recorded = || crate::map_drift::merged_reviews(&rig.main).into_keys();
        let walk = || refresh(Path::new(&rig.main), &rig.file(), &rig.main, false);

        let restore = rig.lose(lost);
        for _ in 0..2 {
            assert!(
                walk().is_err(),
                "{case}: the walk says it read every commit"
            );
            assert_eq!(rig.raw(), opened, "{case}: mist or the mark");
            assert_eq!(recorded().count(), 0, "{case}: a merge was recorded");
        }
        restore();
        for _ in 0..2 {
            walk().unwrap();
            let filed = rig.raw();
            assert_eq!(filed.processed, Some(rig.head()), "{case}");
            for (part, pr) in [("a", 7), ("c", 9)] {
                let prs: Vec<_> = filed.parts[part].iter().map(|e| e.pr).collect();
                assert_eq!(prs, [Some(pr)], "{case}: {part}");
            }
            let b: Vec<_> = filed.parts["b"].iter().map(|e| e.pr).collect();
            assert_eq!(b, [Some(7), Some(8), Some(9)], "{case}");
            assert_eq!(recorded().collect::<Vec<_>>(), [7], "{case}");
        }
    }
}

#[test]
fn a_shallow_clone_whose_history_stops_after_the_last_walked_commit_fails_the_walk_until_it_has_the_rest()
 {
    let rig = Rig::new();
    rig.open();
    let opened = rig.raw();
    rig.land(7, &[("a/x", "2")]);
    let edge = rig.head();
    rig.land(8, &[("b/x", "2")]);
    let walk = || refresh(Path::new(&rig.main), &rig.file(), &rig.main, false);
    // Git then says "none in common", as it does for two branches that share no commit.
    let shallow = rig.dir.path().join(".git/shallow");
    std::fs::write(&shallow, edge + "\n").unwrap();
    assert!(walk().is_err());
    assert_eq!(rig.raw(), opened);
    std::fs::remove_file(shallow).unwrap();
    walk().unwrap();
    assert_eq!(
        rig.fog(),
        strengths(&[("a", Strength::Thin), ("b", Strength::Thin)])
    );
}

#[test]
fn a_tip_with_no_common_ancestor_walks_nothing_and_moves_the_mark() {
    let rig = Rig::new();
    rig.open();
    run(rig.dir.path(), &["checkout", "-q", "--orphan", "other"]);
    rig.commit(&[("a/x", "2")]);
    run(rig.dir.path(), &["branch", "-q", "-M", "main"]);
    assert_eq!(rig.fog(), strengths(&[]));
    assert_eq!(rig.raw().processed, Some(rig.head()));
}

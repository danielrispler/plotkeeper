//! What the check says about the file itself.

use serde_json::{Value, json};

use crate::common::{FILES, base, has, problems, project, project_text, report, zoned};

fn failing(map: Value) -> Vec<String> {
    let (_dir, root) = project(&map, &FILES);
    problems(&root)
}

#[test]
fn a_valid_map_passes() {
    let (_dir, root) = project(&base(), &FILES);
    assert_eq!(problems(&root), Vec::<String>::new());
}

#[test]
fn a_map_with_flows_extractors_and_zones_passes() {
    let mut map = zoned(base());
    map["extractors"] = json!([]);
    map["flows"] = json!([{ "id": "walk", "name": "Walk",
        "hops": [{ "link": "alpha-beta", "text": "Alpha hands over." }] }]);
    map["laws"][0]["on"] = json!("walk");
    assert_eq!(failing(map), Vec::<String>::new());
}

#[test]
fn a_map_that_groups_parts_badly_fails_naming_the_zone_or_part_and_what_to_change() {
    let zone = |field: &str, value: Value| {
        let mut map = zoned(base());
        map["zones"][0][field] = value;
        map
    };
    let parts_in_pair = |count: usize| {
        let mut map = zoned(base());
        for part in &mut map["parts"].as_array_mut().unwrap()[count..] {
            part.as_object_mut().unwrap().remove("zone");
        }
        map
    };
    let mut misnamed = zoned(base());
    misnamed["parts"][1]["zone"] = json!("pear");
    // Each case with what one problem says and how many there are: beta leaving the zone leaves it one part.
    let cases: Vec<(&str, Value, &[&str], usize)> = vec![
        (
            "a part naming no zone",
            misnamed,
            &["part \"beta\" names zone \"pear\"; add it to zones"],
            2,
        ),
        (
            "a zone of one part",
            parts_in_pair(1),
            &["zone \"pair\" holds 1 part; add a part or remove the zone"],
            1,
        ),
        (
            "a zone of no part",
            parts_in_pair(0),
            &["zone \"pair\" holds 0 parts; add a part or remove the zone"],
            1,
        ),
        (
            "a blank purpose",
            zone("purpose", json!("  ")),
            &["zone \"pair\": purpose is empty"],
            1,
        ),
        (
            "a purpose over the cap",
            zone("purpose", json!("a".repeat(3986))),
            &[
                "zone \"pair\": purpose is 3,986 characters, the cap is 240",
                "docs/studio/behaviour/",
            ],
            1,
        ),
        (
            "a blank name",
            zone("name", json!("")),
            &["zone \"pair\": name is empty"],
            1,
        ),
        (
            "a blank caption",
            zone("caption", json!(" ")),
            &["zone \"pair\": caption is empty"],
            1,
        ),
    ];
    for (case, map, needles, count) in cases {
        let found = failing(map);
        assert!(has(&found, needles), "{case}: {found:?}");
        assert_eq!(found.len(), count, "{case}: {found:?}");
    }
    let mut map = zoned(base());
    map["zones"][0]["purpose"] = json!("é".repeat(240));
    assert_eq!(failing(map), Vec::<String>::new(), "a purpose at the cap");
}

#[test]
fn a_missing_file_fails_and_says_where_to_put_it() {
    let (dir, root) = project(&base(), &FILES);
    std::fs::remove_file(dir.path().join("system-map.json")).unwrap();
    assert!(has(&problems(&root), &["system-map.json", "missing"]));
}

#[test]
fn a_file_that_is_not_json_fails() {
    let (_dir, root) = project_text("parts: []", &FILES);
    assert!(has(&problems(&root), &["system-map.json", "not valid"]));
}

#[test]
fn an_unknown_field_fails_and_names_it() {
    let mut map = base();
    map["parts"][0]["colour"] = json!("red");
    let found = failing(map);
    let causes = "fix the name if it is a typo, or update plotkeeper if a newer one wrote it";
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        has(&found, &["unknown field `colour`", causes]),
        "{found:?}"
    );
}

#[test]
fn a_tier_outside_the_three_fails() {
    let mut map = base();
    map["parts"][0]["tier"] = json!("middling");
    assert!(has(&failing(map), &["middling"]));
}

#[test]
fn an_id_repeated_across_kinds_fails_and_names_it() {
    let mut actor = base();
    actor["actors"][0]["id"] = json!("alpha");
    let mut cases = vec![("an actor and a part", actor, "alpha")];
    // A zone's id clashes with a part's, an actor's, a link's, a law's, a flow's or another zone's.
    for (kind, id) in [
        ("part", "alpha"),
        ("actor", "writer"),
        ("link", "alpha-beta"),
        ("law", "stay-true"),
        ("flow", "walk"),
        ("zone", "pair"),
    ] {
        let mut map = zoned(base());
        map["flows"] = json!([{ "id": "walk", "name": "Walk",
            "hops": [{ "link": "alpha-beta", "text": "Alpha hands over." }] }]);
        let mut second = map["zones"][0].clone();
        second["id"] = json!(id);
        map["zones"].as_array_mut().unwrap().push(second);
        cases.push((kind, map, id));
    }
    for (case, map, id) in cases {
        let found = failing(map);
        assert!(
            has(&found, &[&format!("{id:?}"), "more than once"]),
            "{case}: {found:?}"
        );
    }
}

#[test]
fn an_id_that_is_not_lowercase_words_fails() {
    for bad in ["Alpha", "two_words", "-lead", "trail-", "a--b", ""] {
        let mut map = base();
        map["laws"][0]["id"] = json!(bad);
        assert!(has(&failing(map), &["id", "lowercase words"]), "{bad:?}");
    }
}

#[test]
fn a_link_end_that_is_neither_part_nor_actor_fails() {
    let mut map = base();
    map["links"][0]["to"] = json!("nowhere");
    assert!(has(&failing(map), &["alpha-beta", "nowhere"]));
}

#[test]
fn a_run_time_link_to_an_actor_passes() {
    let mut map = base();
    map["links"][0]["to"] = json!("writer");
    map["links"][0]["kind"] = json!("http");
    map["links"][0]["reason"] = json!("Alpha asks the writer over HTTP.");
    assert_eq!(failing(map), Vec::<String>::new());
}

#[test]
fn a_law_on_something_absent_fails() {
    let mut map = base();
    map["laws"][0]["on"] = json!("ghost");
    assert!(has(&failing(map), &["stay-true", "ghost"]));
}

#[test]
fn a_hop_on_a_link_that_is_absent_fails() {
    let mut map = base();
    map["flows"] = json!([{ "id": "walk", "name": "Walk",
        "hops": [{ "link": "ghost-link", "text": "Nothing." }] }]);
    assert!(has(&failing(map), &["walk", "ghost-link"]));
}

#[test]
fn a_version_other_than_two_fails_and_names_it() {
    let versioned = |version: u32, edit: fn(&mut Value)| {
        let mut map = base();
        map["version"] = json!(version);
        edit(&mut map);
        map
    };
    let newer = "system-map.json: version 3 needs a newer plotkeeper; this one reads version 2. Update plotkeeper and run \
                 the check again; leave the map as it is";
    let cases = [
        ("newer, no new field", versioned(3, |_| {}), newer),
        (
            "newer, a new field on a part",
            versioned(3, |map| map["parts"][0]["behaviours"] = json!([])),
            newer,
        ),
        (
            "newer, a field of another shape",
            versioned(3, |map| map["parts"][0]["purpose"] = json!({ "text": "p" })),
            newer,
        ),
        (
            "newer, an id used twice",
            versioned(3, |map| map["parts"][1]["id"] = json!("alpha")),
            newer,
        ),
        (
            "version 1",
            versioned(1, |_| {}),
            "system-map.json: version 1 is not one this checker reads; it reads version 2, so set \"version\" to 2 and give \
             each part a \"purpose\" and \"holds\" in place of its \"description\"",
        ),
        (
            "version 0",
            versioned(0, |_| {}),
            "system-map.json: version 0 is not one this checker reads; it reads version 2, so set \"version\" to 2",
        ),
    ];
    for (case, map, problem) in cases {
        assert_eq!(failing(map), [problem], "{case}");
    }
}

mod lenient {
    use serde_json::json;
    use system_map::{parse, parse_lenient, touched_for_map};

    use crate::common::{FILES, base, has, problems, project, zoned};

    fn with_extras() -> serde_json::Value {
        let mut map = base();
        map["future"] = json!(true);
        map["parts"][0]["colour"] = json!("red");
        map["actors"][0]["icon"] = json!("x");
        map["links"][0]["weight"] = json!(2);
        map["laws"][0]["severity"] = json!("high");
        map["flows"] = json!([{ "id": "go", "name": "Go", "extra": 1,
            "hops": [{ "link": "alpha-beta", "text": "t", "extra": 1 }] }]);
        let mut map = zoned(map);
        map["zones"][0]["colour"] = json!("blue");
        map
    }

    #[test]
    fn unknown_fields_are_ignored_by_the_lenient_parser_and_refused_by_the_strict() {
        for version in [2, 3] {
            let mut map = with_extras();
            map["version"] = json!(version);
            let text = map.to_string();
            assert!(parse(&text).is_err());
            let map = parse_lenient(&text).expect("lenient parse");
            let got = touched_for_map(&map, &["alpha/a.rs".to_string()]);
            assert_eq!(got.parts[0].id, "alpha", "version {version}");
        }
    }

    #[test]
    fn a_free_text_zone_with_no_zones_list_fails_the_check_and_reads_leniently() {
        // The chery trial's maps: version 2, each part's `zone` a word nothing else names.
        let mut map = base();
        map["parts"][0]["zone"] = json!("left");
        map["parts"][1]["zone"] = json!("right");
        let (_dir, root) = project(&map, &FILES);
        let found = problems(&root);
        for (part, zone) in [("alpha", "left"), ("beta", "right")] {
            let problem = format!("part \"{part}\" names zone \"{zone}\"; add it to zones");
            assert!(has(&found, &[&problem]), "{found:?}");
        }
        let map = parse_lenient(&map.to_string()).expect("lenient parse");
        let got = touched_for_map(&map, &["beta/b.rs".to_string()]);
        assert_eq!(got.parts[0].id, "beta");
    }

    #[test]
    fn the_lenient_parser_fails_clearly_on_bad_json_and_on_a_missing_core_field() {
        let error = parse_lenient("{ nope").unwrap_err();
        assert!(error.contains("not valid JSON"), "{error}");
        let mut map = base();
        map.as_object_mut().unwrap().remove("parts");
        let error = parse_lenient(&map.to_string()).unwrap_err();
        assert!(error.contains("parts"), "{error}");
    }
}

#[test]
fn check_text_reports_what_check_reports_for_the_same_map_on_disk() {
    let mut broken = base();
    broken["links"] = serde_json::json!([{ "id": "alpha-beta", "from": "alpha", "to": "nowhere", "kind": "import" }]);
    for map in [base(), broken] {
        let (_dir, root) = project(&map, &FILES);
        let files: Vec<String> = FILES
            .iter()
            .chain(&["system-map.json"])
            .map(ToString::to_string)
            .collect();
        let on_disk = report(&root);
        let from_text =
            system_map::check_text(std::path::Path::new(&root), files, &map.to_string());
        assert_eq!(
            serde_json::to_value(&from_text).unwrap(),
            serde_json::to_value(&on_disk).unwrap()
        );
    }
}

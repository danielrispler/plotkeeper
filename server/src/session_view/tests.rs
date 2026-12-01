use super::*;

/// `n` characters of Hebrew and emoji, so a count is of characters, not bytes or UTF-16 code units.
fn mixed(n: usize) -> String {
    ["ש", "😀", "ל"].into_iter().cycle().take(n).collect()
}

#[test]
fn a_name_is_trimmed_and_refused_past_200_characters() {
    let longest = mixed(NAME_LIMIT);
    let too_long = mixed(NAME_LIMIT + 1);
    let padded = format!("  \u{85}{longest}\u{85}  ");
    let cases: [(&str, &str, Result<&str, String>); 5] = [
        (
            "200 characters of Hebrew and emoji",
            longest.as_str(),
            Ok(longest.as_str()),
        ),
        (
            "201 characters",
            too_long.as_str(),
            Err("a session name is at most 200 characters, and this one is 201".into()),
        ),
        ("whitespace only", " \t\n ", Ok("")),
        ("surrounding spaces", "  my session  ", Ok("my session")),
        (
            "200 characters with surrounding spaces and next-line characters, trimmed before the count",
            padded.as_str(),
            Ok(longest.as_str()),
        ),
    ];
    for (case, name, expected) in cases {
        assert_eq!(checked_name(name), expected, "{case}");
    }
}

#[test]
fn a_refused_rename_appends_nothing_to_the_event_log() {
    let home = tempfile::tempdir().unwrap();
    // SAFETY: nextest runs each test in a process of its own, and this test starts no thread (server/tests/isolated_home).
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::set_var("USERPROFILE", home.path());
        std::env::remove_var("XDG_DATA_HOME");
        std::env::remove_var("XDG_CACHE_HOME");
    }
    let log = studio_hook::event_log(home.path());
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    std::fs::write(&log, "").unwrap();
    let refused = rename("s1".into(), mixed(NAME_LIMIT + 1)).unwrap_err();
    assert!(refused.contains("200"), "{refused}");
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "",
        "the refused rename appended a line"
    );
}

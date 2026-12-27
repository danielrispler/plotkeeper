use super::*;
use studio_test_support::{git as run, repo};

const MAP: &str = r#"{"version":1,
  "parts":[
    {"id":"a","name":"A","caption":"c","description":"d","tier":"core","paths":["a/"]},
    {"id":"b","name":"B","caption":"c","description":"d","tier":"core","paths":["b/"]}],
  "actors":[],"links":[],"ignored":[],"laws":[]}"#;

struct Rig {
    dir: tempfile::TempDir,
    main: String,
}
impl Rig {
    fn new() -> Rig {
        let (dir, main) = repo();
        Rig { dir, main }
    }
    fn commit(&self, message: &str, files: &[(&str, &str)]) -> String {
        for (name, text) in files {
            let path = self.dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        run(self.dir.path(), &["add", "-A"]);
        run(self.dir.path(), &["commit", "-q", "-m", message]);
        run(self.dir.path(), &["rev-parse", "HEAD"])
    }
    fn history(&self, part: &str) -> Vec<Entry> {
        part_history(Path::new(&self.main), part, None, &Default::default())
            .unwrap()
            .entries
    }
    fn labels(&self, part: &str) -> Vec<String> {
        self.history(part).into_iter().map(|e| e.label).collect()
    }
}

#[test]
fn a_strip_label_and_pr_number_come_from_the_commit_message() {
    for (message, title, number) in [
        (
            "Studio: fog engine (#310)",
            "#310 Studio: fog engine",
            Some(310),
        ),
        ("Fix the thing", "Fix the thing", None),
        ("Revert (#9) of a thing", "Revert (#9) of a thing", None),
        ("#7", "#7", None),
        ("#x thing", "#x thing", None),
        ("Add a thing", "Add a thing", None),
    ] {
        assert_eq!(label(message), (title.to_string(), number));
    }
}

/// Git prints its verdict on a signature before the format, on every command that shows a commit.
#[test]
fn a_signed_landing_reads_the_same_with_signatures_shown() {
    let rig = Rig::new();
    let repo = rig.dir.path();
    let plain = rig.commit(
        "Studio: a thing (#7)",
        &[("system-map.json", MAP), ("a/x", "1")],
    );
    let object = run(repo, &["cat-file", "commit", &plain]);
    let (headers, message) = object.split_once("\n\n").unwrap();
    let file = rig.dir.path().join(".git/signed");
    // Nothing can verify it, so git needs neither gpg nor ssh-keygen here.
    let signature = "gpgsig -----BEGIN SSH SIGNATURE-----\n AAAA\n -----END SSH SIGNATURE-----";
    std::fs::write(&file, format!("{headers}\n{signature}\n\n{message}\n")).unwrap();
    let signed = run(repo, &["hash-object", "-w", "-t", "commit", ".git/signed"]);
    run(repo, &["reset", "-q", "--hard", &signed]);
    run(repo, &["config", "log.showSignature", "true"]);
    assert_eq!(
        landed(repo, 7, &signed).map(|l| l.0),
        Ok("Studio: a thing".into())
    );
    assert_eq!(
        commit_files(repo, &signed).unwrap().label,
        "#7 Studio: a thing"
    );
    assert_eq!(rig.labels("a"), ["#7 Studio: a thing"]);
}

#[test]
fn a_github_remote_gives_the_commit_url_in_either_spelling() {
    let url = Some("https://github.com/o/r/commit/abc".to_string());
    assert_eq!(github_commit_url("git@github.com:o/r.git", "abc"), url);
    assert_eq!(github_commit_url("https://github.com/o/r", "abc"), url);
    assert_eq!(github_commit_url("/tmp/origin.git", "abc"), None);
}

/// A Personal map of the text `map` in `repo`'s Git folder: its file.
fn personal_map(repo: &Path, map: &str) -> std::path::PathBuf {
    let file = repo.join(".git/plotkeeper/system-map.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, map).unwrap();
    file
}

#[test]
fn a_personal_map_beside_a_teams_places_every_commit_on_its_own_parts() {
    use crate::personal_map::{Which, map_show};
    crate::isolated_home::set();
    let rig = Rig::new();
    let repo = rig.dir.path();
    rig.commit("The map", &[("system-map.json", MAP)]);
    let touched = rig.commit("Touch a", &[("a/x", "1")]);
    rig.commit("Touch b", &[("b/x", "1")]);
    let renamed = MAP.replace(r#""name":"A""#, r#""name":"Renamed""#);
    rig.commit(
        "The map and a",
        &[("system-map.json", &renamed), ("a/x", "2")],
    );
    // Each id names the other folder's part.
    let mine = MAP
        .replace("a/", "c/")
        .replace("b/", "a/")
        .replace("c/", "b/");
    let file = personal_map(repo, &mine);
    let is_on_my_parts = |case: &str| {
        assert_eq!(rig.labels("b"), ["The map and a", "Touch a"], "{case}");
        assert_eq!(rig.labels("a"), ["Touch b"], "{case}");
        let effect = serde_json::to_value(at(repo, &touched).unwrap()).unwrap();
        assert_eq!(effect["source"], system_map::convert(&mine).unwrap());
        assert_eq!(effect["parts"], serde_json::json!(["b"]), "{case}");
        assert_eq!(effect["placement"], "today", "{case}");
    };
    is_on_my_parts("no choice made");
    // The team's own map of each commit, chosen or the only one.
    for case in ["chosen", "the only one"] {
        if case == "chosen" {
            map_show(&rig.main, Which::Team).unwrap();
        } else {
            std::fs::remove_file(&file).unwrap();
        }
        let effect = serde_json::to_value(at(repo, &touched).unwrap()).unwrap();
        assert_eq!(effect["parts"], serde_json::json!(["a"]), "{case}");
        assert_eq!(effect["placement"], "own", "{case}");
    }
    personal_map(repo, &mine);
    run(repo, &["rm", "-q", "system-map.json"]);
    run(repo, &["commit", "-q", "-m", "No map"]);
    is_on_my_parts("the team's was chosen and is gone");
}

#[test]
fn history_lists_touches_before_and_after_tracking_newest_first() {
    let rig = Rig::new();
    rig.commit("Before the map", &[("a/old", "1")]);
    let personal = personal_map(rig.dir.path(), MAP);
    assert_eq!(rig.labels("a"), ["Before the map"]);
    std::fs::remove_file(personal).unwrap();
    rig.commit("The map is born (#1)", &[("system-map.json", MAP)]);
    rig.commit("Touch b", &[("b/x", "1")]);
    rig.commit("Touch a (#2)", &[("a/x", "1")]);
    rig.commit("Touch a again", &[("a/x", "2"), ("b/y", "1")]);
    assert_eq!(
        rig.labels("a"),
        [
            "Touch a again",
            "#2 Touch a",
            "#1 The map is born",
            "Before the map"
        ]
    );
    assert_eq!(
        rig.labels("b"),
        ["Touch a again", "Touch b", "#1 The map is born"]
    );
    assert!(rig.labels("nobody").is_empty());
}

#[test]
fn history_follows_first_parents_only() {
    let rig = Rig::new();
    rig.commit("The map", &[("system-map.json", MAP)]);
    run(rig.dir.path(), &["checkout", "-q", "-b", "side"]);
    rig.commit("Side work on a", &[("a/side", "1")]);
    run(rig.dir.path(), &["checkout", "-q", "main"]);
    rig.commit("Main work on b", &[("b/x", "1")]);
    run(
        rig.dir.path(),
        &["merge", "-q", "--no-ff", "-m", "Merge side (#5)", "side"],
    );
    assert_eq!(rig.labels("a"), ["#5 Merge side", "The map"]);
    let sha = rig.commit(
        "Merge pull request #6 from a/b\n\nAdd a file\nMore",
        &[("a/x", "1")],
    );
    assert_eq!(
        rig.labels("a"),
        ["#6 Add a file", "#5 Merge side", "The map"]
    );
    let effect = serde_json::to_value(at(rig.dir.path(), &sha).unwrap()).unwrap();
    assert_eq!(effect["label"], "#6 Add a file");
    assert_eq!(effect["pr"], 6);
}

#[test]
fn a_part_that_moved_paths_is_touched_by_the_union_of_the_maps() {
    let rig = Rig::new();
    rig.commit("The map", &[("system-map.json", MAP)]);
    let moved = MAP
        .replace(r#""paths":["a/"]"#, r#""paths":[]"#)
        .replace(r#""paths":["b/"]"#, r#""paths":["b/","a/"]"#);
    let moved = rig.commit("Hand a/ to b", &[("system-map.json", &moved), ("a/x", "1")]);
    let effect = serde_json::to_value(at(rig.dir.path(), &moved).unwrap()).unwrap();
    assert_eq!(effect["parts"], serde_json::json!(["a", "b"]));
    assert_eq!(effect["placement"], "own");
    assert_eq!(
        serde_json::to_value(&rig.history("a")[0]).unwrap()["placement"],
        "own"
    );
    assert_eq!(rig.labels("a"), ["Hand a/ to b", "The map"]);
    assert_eq!(rig.labels("b"), ["Hand a/ to b", "The map"]);
}

#[test]
fn caught_up_commits_are_told_from_fogged_ones() {
    for tracked in [true, false] {
        let rig = Rig::new();
        let repo = rig.dir.path();
        if tracked {
            rig.commit("The map", &[("system-map.json", MAP)]);
        } else {
            personal_map(repo, MAP);
            rig.commit("Before", &[("a/x", "0")]);
        }
        let data = tempfile::tempdir().unwrap();
        let file = data.path().join("map-state.json");
        crate::fog::refresh(rig.dir.path(), &file, &rig.main, true).unwrap();
        let newer = rig.commit("Touch a", &[("a/x", "1")]);
        crate::fog::refresh(rig.dir.path(), &file, &rig.main, false).unwrap();
        let user = crate::map::read_user(&file, &rig.main);
        let found = part_history(Path::new(&rig.main), "a", None, &user)
            .unwrap()
            .entries;
        assert_eq!(
            found.iter().map(|e| e.fogged).collect::<Vec<_>>(),
            [true, false]
        );
        assert_eq!(found[0].commit, newer);
        assert_eq!(found[0].short, newer[..7]);
    }
}

#[test]
fn a_repository_with_no_map_has_no_history() {
    let rig = Rig::new();
    rig.commit("Work", &[("a/x", "1")]);
    assert!(rig.history("a").is_empty());
}

#[test]
fn a_commit_from_before_the_migration_sends_its_map_as_version_2() {
    let rig = Rig::new();
    let old = rig.commit("The map", &[("system-map.json", MAP)]);
    let then = at(Path::new(&rig.main), &old).unwrap();
    let sent: serde_json::Value = serde_json::from_str(&then.source).unwrap();
    assert_eq!(sent["version"], 2);
    assert_eq!(sent["parts"][0]["purpose"], "d");
    assert!(sent["parts"][0].get("description").is_none());
}

#[test]
fn a_historical_map_with_fields_this_build_does_not_know_loads_and_a_deleted_part_renders() {
    let rig = Rig::new();
    let future = MAP.replace(r#""version":1,"#, r#""version":1,"future":{"x":1},"#);
    let born = rig.commit("The map", &[("system-map.json", &future)]);
    let without = MAP.replace(
        r#",
    {"id":"b","name":"B","caption":"c","description":"d","tier":"core","paths":["b/"]}"#,
        "",
    );
    let dropped = rig.commit("Drop b", &[("system-map.json", &without), ("b/x", "1")]);
    let effect = serde_json::to_value(at(rig.dir.path(), &dropped).unwrap()).unwrap();
    assert_eq!(effect["removed"], 1);
    assert_eq!(
        effect["parts"],
        serde_json::json!([]),
        "a part the map no longer has is removed, not changed"
    );
    assert_eq!(effect["unowned"], 1);
    assert_eq!(rig.labels("b"), ["Drop b", "The map"]);
    let then = at(Path::new(&rig.main), &born).unwrap();
    assert!(
        then.source.contains(r#""id":"b""#),
        "a deleted part is still in its past map"
    );
    assert_eq!(then.label, "The map");
    assert_eq!(then.commit, born);
    let broken = rig.commit("Broken", &[("system-map.json", "not json")]);
    assert!(at(Path::new(&rig.main), &broken).is_err());
    assert!(at(Path::new(&rig.main), "deadbeef").is_err());
}

/// `git args` in `dir` with committer time `at`, its author time long before: the committer time is what counts, as the author
/// time of a rebased or squashed commit stays old.
fn git_at(dir: &Path, at: u64, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Studio",
            "-c",
            "user.email=studio@example.com",
            "-c",
            "maintenance.auto=false",
            "-c",
            "gc.auto=0",
        ])
        .args(args)
        .env("GIT_AUTHOR_DATE", "@1000000000 +0000")
        .env("GIT_COMMITTER_DATE", format!("@{at} +0000"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn a_parts_birth_is_the_commit_time_its_id_first_entered_the_map_of_any_version() {
    let rig = Rig::new();
    let commit_at = |message: &str, files: &[(&str, &str)], at: u64| {
        for (name, text) in files {
            std::fs::write(rig.dir.path().join(name), text).unwrap();
        }
        run(rig.dir.path(), &["add", "-A"]);
        git_at(rig.dir.path(), at, &["commit", "-q", "-m", message]);
    };
    commit_at("Before the map", &[("x", "1")], 100);
    commit_at("The map", &[("system-map.json", MAP)], 200);
    commit_at("Broken", &[("system-map.json", "not json")], 300);
    let without_b = MAP.replace(
        r#",
    {"id":"b","name":"B","caption":"c","description":"d","tier":"core","paths":["b/"]}"#,
        "",
    );
    commit_at("Drop b", &[("system-map.json", &without_b)], 400);
    std::fs::remove_file(rig.dir.path().join("system-map.json")).unwrap();
    commit_at("No map", &[], 420);
    // A map git cannot read is passed over, though it had c first.
    let lost = MAP.replace(r#""id":"b""#, r#""id":"c""#);
    commit_at("Lost", &[("system-map.json", &lost)], 440);
    let blob = run(rig.dir.path(), &["rev-parse", "HEAD:system-map.json"]);
    // A version 2 map, with `purpose` and `holds` in place of `description`, adds c and brings b back.
    let v2 = r#"{"version":2,"parts":[
      {"id":"a","name":"A","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["a/"]},
      {"id":"b","name":"B","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["b/"]},
      {"id":"c","name":"C","caption":"c","purpose":"p","holds":[],"tier":"core","paths":["c/"]}],
      "actors":[],"links":[],"ignored":[],"laws":[]}"#;
    commit_at("Add c", &[("system-map.json", v2)], 500);
    commit_at("Unrelated", &[("x", "2")], 600);
    let object = rig.dir.path().join(".git/objects").join(&blob[..2]);
    std::fs::remove_file(object.join(&blob[2..])).unwrap();
    let wanted = ["a", "b", "c", "nobody"].map(String::from);
    let found = part_births(Path::new(&rig.main), "main", &wanted).unwrap();
    let expected: BTreeMap<String, u64> = [("a", 200), ("b", 200), ("c", 500)]
        .into_iter()
        .map(|(id, at)| (id.to_string(), at))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn a_failed_read_of_births_is_none_not_an_empty_answer() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(part_births(dir.path(), "main", &["a".to_string()]), None);
}

#[test]
fn a_parts_birth_follows_first_parents_only() {
    let rig = Rig::new();
    rig.commit("The map", &[("system-map.json", MAP)]);
    run(rig.dir.path(), &["checkout", "-q", "-b", "side"]);
    let with_c = MAP.replace(
        r#""paths":["b/"]}"#,
        r#""paths":["b/"]},{"id":"c","name":"C","caption":"c","description":"d","tier":"core","paths":["c/"]}"#,
    );
    std::fs::write(rig.dir.path().join("system-map.json"), with_c).unwrap();
    run(rig.dir.path(), &["add", "-A"]);
    git_at(rig.dir.path(), 300, &["commit", "-q", "-m", "Side adds c"]);
    run(rig.dir.path(), &["checkout", "-q", "main"]);
    assert!(
        part_births(Path::new(&rig.main), "main", &["c".to_string()])
            .unwrap()
            .is_empty()
    );
    // The side branch's own commit is older; c entered the default branch with the merge.
    git_at(
        rig.dir.path(),
        900,
        &["merge", "-q", "--no-ff", "-m", "Merge side (#5)", "side"],
    );
    assert_eq!(
        part_births(Path::new(&rig.main), "main", &["c".to_string()])
            .unwrap()
            .get("c"),
        Some(&900)
    );
}

#[test]
fn a_commits_files_come_with_their_diffs_and_a_github_link() {
    let rig = Rig::new();
    run(
        rig.dir.path(),
        &["remote", "add", "origin", "git@github.com:o/r.git"],
    );
    rig.commit("The map", &[("system-map.json", MAP), ("a/x", "one\n")]);
    let second = rig.commit("Edit a (#7)", &[("a/x", "two\n"), ("b/new", "n\n")]);
    let found = commit_files(Path::new(&rig.main), &second).unwrap();
    assert_eq!(found.label, "#7 Edit a");
    assert_eq!(
        found.url,
        Some(format!("https://github.com/o/r/commit/{second}"))
    );
    let paths: Vec<_> = found.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a/x", "b/new"]);
    assert!(found.files[0].diff.contains("-one") && found.files[0].diff.contains("+two"));
    // The first commit of a repository diffs against nothing.
    let root = run(rig.dir.path(), &["rev-list", "--max-parents=0", "HEAD"]);
    assert!(
        commit_files(Path::new(&rig.main), &root)
            .unwrap()
            .files
            .is_empty()
    );
}

#[test]
fn a_file_named_like_a_pattern_comes_with_its_own_diff_alone() {
    let rig = Rig::new();
    rig.commit("One", &[("a/[id].ts", "one\n"), ("a/i.ts", "other one\n")]);
    let second = rig.commit("Two", &[("a/[id].ts", "two\n"), ("a/i.ts", "other two\n")]);
    let found = commit_files(Path::new(&rig.main), &second).unwrap();
    assert_eq!(found.files[0].path, "a/[id].ts");
    assert!(found.files[0].diff.contains("+two"));
    assert!(
        !found.files[0].diff.contains("other"),
        "{}",
        found.files[0].diff
    );
}

#[test]
fn a_prs_files_are_what_its_head_changed_since_it_left_the_default_branch() {
    let rig = Rig::new();
    rig.commit("The map", &[("system-map.json", MAP), ("a/x", "one\n")]);
    run(rig.dir.path(), &["checkout", "-q", "-b", "work"]);
    let head = rig.commit("Edit a", &[("a/x", "two\n"), ("b/new", "n\n")]);
    run(rig.dir.path(), &["checkout", "-q", "main"]);
    // The default branch moved on meanwhile; the PR's diff is its own, not that.
    rig.commit("Elsewhere", &[("c/y", "y\n")]);
    let found = pr_files(Path::new(&rig.main), &head, None, "#7 Edit a", |all| all).unwrap();
    assert_eq!(
        (found.label.as_str(), found.commit.as_str()),
        ("#7 Edit a", head.as_str())
    );
    let paths: Vec<_> = found.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a/x", "b/new"]);
    assert!(found.files[0].diff.contains("-one") && found.files[0].diff.contains("+two"));
    assert!(pr_files(Path::new(&rig.main), "deadbeef", None, "x", |all| all).is_err());
}

#[test]
fn history_tracks_personal_paths_and_local_commits_while_origin_stands_still() {
    let rig = Rig::new();
    let repo = rig.dir.path();
    let tip = rig.commit("First", &[("a/x", "a")]);
    run(repo, &["update-ref", "refs/remotes/origin/main", &tip]);
    run(
        repo,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    let write = |text: &str| drop(personal_map(repo, text));
    let state = || serde_json::to_value(crate::map::read_shown(repo)).unwrap();
    write(MAP);
    let first = state();
    assert_eq!(first["personal"], true);
    assert_eq!(first["history"]["head"], tip);
    assert_eq!(rig.labels("a"), ["First"]);
    write(&MAP.replace("a/", "c/"));
    let edited = state();
    assert_ne!(first["history"]["map_hash"], edited["history"]["map_hash"]);
    assert_eq!(edited["history"]["head"], tip);
    assert!(rig.labels("a").is_empty());
    let local = rig.commit("Local", &[("c/y", "y")]);
    let moved = state();
    assert_eq!(moved["commit"], tip);
    assert_eq!(moved["history"]["head"], local);
    assert_eq!(moved["history"]["map_hash"], edited["history"]["map_hash"]);
    assert_eq!(rig.labels("a"), ["Local"]);
    run(repo, &["commit", "--amend", "-qm", "Replacement"]);
    assert_eq!(rig.labels("a"), ["Replacement"]);
}

#[test]
fn a_commit_without_a_readable_map_shows_its_effect_on_todays_map() {
    let rig = Rig::new();
    let repo = rig.dir.path();
    rig.commit("File", &[("a/deleted", "gone")]);
    run(repo, &["rm", "a/deleted"]);
    let before = rig.commit("Delete", &[("loose", "1"), ("skip", "1")]);
    let broken = rig.commit(
        "Broken",
        &[
            ("system-map.json", "{"),
            ("b/x", "1"),
            ("loose", "2"),
            ("skip", "2"),
        ],
    );
    rig.commit(
        "Today",
        &[(
            "system-map.json",
            &MAP.replace(r#""ignored":[]"#, r#""ignored":["skip"]"#),
        )],
    );
    for (commit, part) in [(before, "a"), (broken, "b")] {
        let found = at(repo, &commit);
        assert!(found.is_ok(), "{found:?}");
        let effect = serde_json::to_value(found.unwrap()).unwrap();
        assert_eq!(effect["source"], crate::map::read_map(repo).source.unwrap());
        assert_eq!(effect["placement"], "today");
        assert_eq!(effect["parts"], serde_json::json!([part]));
        assert_eq!(effect["removed"], 0);
        assert_eq!(effect["unowned"], 1);
        let row = rig
            .history(part)
            .into_iter()
            .find(|row| row.commit == commit)
            .unwrap();
        assert_eq!(serde_json::to_value(row).unwrap()["placement"], "today");
    }
}

#[test]
fn pages_stop_at_twenty_rows_or_two_thousand_commits_and_reach_the_root() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let rig = Rig::new();
    let repo = rig.dir.path();
    rig.commit("The map", &[("system-map.json", MAP)]);
    rig.commit("Older (#7)", &[("a/old", "old")]);
    let mut import = Command::new("git")
        .current_dir(repo)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = import.stdin.take().unwrap();
    for i in 0..2020 {
        let title = if i == 0 {
            "Newer (#7)".to_string()
        } else {
            format!("Next {i}")
        };
        writeln!(
            input,
            "commit refs/heads/later\ncommitter S <s@example.com> {} +0000\ndata {}\n{title}",
            1800000000 + i,
            title.len()
        )
        .unwrap();
        if i == 0 {
            writeln!(
                input,
                "from refs/heads/main\nM 100644 inline b/file\ndata 1\nb"
            )
            .unwrap();
        } else if i >= 2000 {
            writeln!(input, "M 100644 inline a/{i}\ndata 1\na").unwrap();
        }
    }
    drop(input);
    assert!(import.wait().unwrap().success());
    run(repo, &["merge", "--ff-only", "later"]);
    let read = |cursor| part_history(repo, "a", cursor, &Default::default()).unwrap();
    let first = read(None);
    assert_eq!(first.stop, Stop::Rows);
    assert_eq!(first.entries.len(), 20);
    assert_eq!(first.entries[0].label, "Next 2019");
    assert_eq!(first.entries[19].label, "Next 2000");
    assert_eq!(first.reached, Some(1800002000));
    assert_eq!(first.history, crate::map::read_shown(repo).history);
    assert!(first.cursor.is_some());
    let sparse = read(first.cursor);
    assert_eq!(sparse.stop, Stop::Limit);
    assert!(sparse.entries.is_empty());
    assert_eq!(sparse.reached, Some(1800000000));
    assert!(sparse.cursor.is_some());
    let last = read(sparse.cursor);
    assert_eq!(last.stop, Stop::Start);
    assert_eq!(last.cursor, None);
    assert_eq!(last.entries.len(), 2);
    assert_eq!(last.entries[0].label, "#7 Older");
    assert_eq!(serde_json::to_value(&last.entries[0]).unwrap()["pr"], 7);
    assert_eq!(last.entries[1].label, "The map");
    let root = run(repo, &["log", "--max-parents=0", "--format=%ct"]);
    assert_eq!(last.reached, Some(root.parse().unwrap()));
}

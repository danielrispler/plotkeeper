//! The thin wrapper: exit status, one line per problem, and `--json`.

use std::process::{Command, Output};

use serde_json::Value;

use crate::common::{FILES, base, commit, git_repo, project};

/// `check` with `args` run by the binary on the folder at `root`, made a real repository first.
fn run(root: &str, args: &[&str]) -> Output {
    git_repo(root);
    Command::new(env!("CARGO_BIN_EXE_system-map"))
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_EVENT_NAME")
        .env_remove("GITHUB_BASE_REF")
        .env_remove("GITHUB_STEP_SUMMARY")
        .arg("check")
        .args(args)
        .args(["--root", root])
        .output()
        .unwrap()
}

#[test]
fn a_passing_repository_exits_zero() {
    let (_dir, root) = project(&base(), &FILES);
    let out = run(&root, &[]);
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "ok: 2 parts own 2 files (2 ignored); 1 link: 1 import (0 proven, 1 unproven), 0 http, 0 file, 0 spawn; 1 law: 0 check, 1 trust\n"
    );
}

#[test]
fn the_pass_line_counts_in_the_plural_links_by_kind_and_laws_by_backing() {
    let mut map = base();
    map["links"] = serde_json::json!([
        { "id": "alpha-beta", "from": "alpha", "to": "beta", "kind": "import" },
        { "id": "writer-alpha", "from": "writer", "to": "alpha", "kind": "http", "reason": "The writer answers over HTTP." },
        { "id": "alpha-writer", "from": "alpha", "to": "writer", "kind": "spawn", "reason": "Alpha runs the writer." },
        { "id": "beta-writer", "from": "beta", "to": "writer", "kind": "spawn", "reason": "Beta runs it too." },
        { "id": "beta-alpha", "from": "beta", "to": "alpha", "kind": "file", "reason": "Beta writes a file alpha reads." }
    ]);
    map["laws"] = serde_json::json!([
        { "id": "stay-true", "on": "alpha", "backing": "trust", "text": "It stays true." },
        { "id": "held", "on": "beta", "backing": "check", "text": "It is held." }
    ]);
    let (dir, root) = project(
        &map,
        &["alpha/a.rs", "alpha/b.rs", "beta/b.rs", "docs/d.md"],
    );
    crate::common::write(dir.path(), "beta/b.rs", &format!("// @{}: held\n", "law"));
    let out = run(&root, &[]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "ok: 2 parts own 3 files (2 ignored); 5 links: 1 import (0 proven, 1 unproven), 1 http, 1 file, 2 spawn; 2 laws: 1 check, 1 trust\n"
    );
}

#[test]
fn a_failing_repository_exits_non_zero_with_a_line_per_problem() {
    let mut map = base();
    map["ignored"] = serde_json::json!(["docs/", "old/", "system-map.json"]);
    let (_dir, root) = project(&map, &["alpha/a.rs", "beta/b", "docs/d", "stray"]);
    let out = run(&root, &[]);
    assert!(!out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), 2, "{text}");
    let out = run(&root, &["--json"]);
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["counts"]["files"], 2);
    assert_eq!(
        value["counts"]["ignored"], 2,
        "the unowned file is not ignored"
    );
}

#[test]
fn a_pattern_of_many_segments_gets_an_answer_from_the_working_tree_and_from_a_commit() {
    let mut map = base();
    // Ten times the library test's: the binary's main thread has a larger stack than a test's.
    map["parts"][0]["paths"] = serde_json::json!(["alpha/", "**/".repeat(200_000) + "a.rs"]);
    map["parts"][1]["paths"] = serde_json::json!(["beta/", "b/".repeat(200_000)]);
    let (_dir, root) = project(&map, &FILES);
    commit(&root);
    for args in [&[][..], &["--commit", "HEAD"]] {
        let out = run(&root, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {:?}", out.status);
        let text = String::from_utf8(out.stdout).unwrap();
        assert_eq!(text.lines().count(), 1, "{args:?}");
        assert!(
            text.starts_with("part \"beta\" pattern \"b/b/")
                && text.ends_with("matches no tracked file; fix or remove it\n"),
            "{args:?}"
        );
    }
}

#[test]
fn json_prints_data_that_parses() {
    let (_dir, root) = project(&base(), &FILES);
    let out = run(&root, &["--json"]);
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["parts"][0]["id"], "alpha");
    assert_eq!(value["problems"].as_array().unwrap().len(), 0);
    assert_eq!(
        value["counts"],
        serde_json::json!({
            "parts": 2, "files": 2, "ignored": 2,
            "links": { "total": 1, "import": 1, "http": 0, "spawn": 0, "file": 0, "proven": 0, "unproven": 1 },
            "laws": { "check": 0, "trust": 1 }
        })
    );
}

#[test]
fn json_lists_each_law_with_its_backing_and_its_tags_by_file_and_line() {
    let mut map = base();
    map["laws"][0]["backing"] = serde_json::json!("check");
    let (dir, root) = project(&map, &FILES);
    let tag = format!("// @{}: stay-true\n", "law");
    crate::common::write(dir.path(), "alpha/a.rs", &format!("fn a() {{}}\n{tag}"));
    let out = run(&root, &["--json"]);
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["problems"].as_array().unwrap().len(), 0);
    let law = &value["laws"][0];
    assert_eq!(law["id"], "stay-true");
    assert_eq!(law["backing"], "check");
    assert_eq!(law["tags"][0]["file"], "alpha/a.rs");
    assert_eq!(law["tags"][0]["line"], 2);
}

#[test]
fn an_extractor_the_map_does_not_name_is_suggested_on_standard_error_and_the_check_passes() {
    let (_dir, root) = project(&base(), &FILES);
    let out = run(&root, &[]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "ok: 2 parts own 2 files (2 ignored); 1 link: 1 import (0 proven, 1 unproven), 0 http, 0 file, 0 spawn; 1 law: 0 check, 1 trust\n"
    );
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "note: rust-modules could read this repository; add it to extractors\n"
    );
}

#[test]
fn cargo_is_suggested_for_a_root_cargo_toml_the_map_ignores() {
    let mut map = base();
    map["ignored"] = serde_json::json!(["docs/", "system-map.json", "Cargo.toml"]);
    let (_dir, root) = project(&map, &["alpha/a", "beta/b", "docs/d.md", "Cargo.toml"]);
    let out = run(&root, &[]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "note: cargo could read this repository; add it to extractors\n"
    );
}

#[test]
fn a_failing_check_suggests_an_extractor_too() {
    let (_dir, root) = project(&base(), &["alpha/a.rs", "beta/b.rs", "docs/d.md", "stray"]);
    let out = run(&root, &[]);
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "note: rust-modules could read this repository; add it to extractors\n"
    );
}

#[test]
fn a_file_under_an_ignored_folder_suggests_nothing() {
    let (_dir, root) = project(&base(), &["alpha/a", "beta/b", "docs/d.rs"]);
    let out = run(&root, &[]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8(out.stderr).unwrap(), "");
}

#[test]
fn json_lists_the_suggested_extractors() {
    let (_dir, root) = project(&base(), &["alpha/a.rs", "beta/b.ts", "docs/d.md"]);
    let out = run(&root, &["--json"]);
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        value["suggested"],
        serde_json::json!(["rust-modules", "typescript-imports"])
    );
}

#[test]
fn json_leaves_out_unsure_when_no_file_is_unsure() {
    let mut map = base();
    map["extractors"] = serde_json::json!(["rust-modules"]);
    let (_dir, root) = project(&map, &FILES);
    let out = run(&root, &["--json"]);
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(value.get("problems").is_some(), "{value}");
    assert_eq!(value.get("unsure"), None, "{value}");
}

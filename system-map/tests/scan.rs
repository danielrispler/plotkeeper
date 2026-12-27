//! The free scan over small repositories (spec #753, "The free scan"): what it proposes from folders and manifests.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use serde_json::{Value, json};
use studio_test_support::git;

use crate::common::{folder, write};

/// A plain folder holding `files`, each with its text, and their sorted list, which `scan` reads with `git ls-files`.
fn listed(files: &[(&str, &str)]) -> (tempfile::TempDir, String, Vec<String>) {
    let (dir, root) = folder();
    for (file, text) in files {
        write(dir.path(), file, text);
    }
    let list: BTreeSet<String> = files.iter().map(|(file, _)| (*file).to_string()).collect();
    (dir, root, list.into_iter().collect())
}

/// `n` files `<folder>/f<i>.ts`.
fn code(folder: &str, n: usize) -> Vec<(String, &'static str)> {
    (0..n)
        .map(|i| (format!("{folder}/f{i}.ts"), "x\n"))
        .collect()
}

fn paths_of(map: &Value) -> Vec<String> {
    map["parts"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|part| part["paths"].as_array().unwrap())
        .map(|path| path.as_str().unwrap().to_string())
        .collect()
}

fn strings(list: &[String]) -> Vec<&str> {
    list.iter().map(String::as_str).collect()
}

/// What a scan of a repository of `files` found: part paths, loose files and tests, candidates, read and unread languages, extractors and ignored folders.
struct Found {
    parts: Vec<String>,
    ids: Vec<String>,
    loose: Vec<String>,
    tests: Vec<String>,
    candidates: Vec<(String, bool)>,
    read: Vec<String>,
    unread: Vec<String>,
    extractors: Vec<String>,
    ignored: Vec<String>,
}

fn found(files: &[(String, &str)]) -> Found {
    let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (f.as_str(), *t)).collect();
    let (_dir, root, files) = listed(&files);
    let scan = system_map::scan_files(Path::new(&root), &files);
    let strs = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_string())
            .collect()
    };
    Found {
        parts: paths_of(&scan.map),
        ids: scan.map["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|part| part["id"].as_str().unwrap().to_string())
            .collect(),
        loose: scan.loose_files,
        tests: scan.loose_tests,
        candidates: scan
            .ignore_candidates
            .into_iter()
            .map(|c| (c.path, c.ticked))
            .collect(),
        read: scan.read_languages,
        unread: scan.unread_languages,
        extractors: strs(&scan.map["extractors"]),
        ignored: strs(&scan.map["ignored"]),
    }
}

fn files(groups: &[Vec<(String, &'static str)>]) -> Vec<(String, &'static str)> {
    groups.iter().flatten().cloned().collect()
}

/// A case's name, files, part paths and loose files.
type Case = (
    &'static str,
    Vec<(String, &'static str)>,
    Vec<&'static str>,
    Vec<&'static str>,
);

#[test]
fn parts_come_from_the_folders_of_code_split_by_size() {
    // (name, files, parts, loose files)
    let cases: Vec<Case> = vec![
        (
            "src/ is split once: src/a/, and what is left keeps src/'s name with its own file",
            files(&[code("src/a", 2), code("src/b", 2), code("src", 1)]),
            vec!["src/a/", "src/b/", "src/f0.ts"],
            vec![],
        ),
        (
            "two folders are two parts",
            files(&[code("a", 3), code("b", 2)]),
            vec!["a/", "b/"],
            vec![],
        ),
        (
            "files that are not code, hidden ones too, are loose when no part holds them",
            files(&[
                code("src/a", 2),
                code("src/b", 2),
                vec![
                    ("src/a/notes.md".to_string(), "x\n"),
                    ("docs/guide.md".to_string(), "x\n"),
                    (".claude/settings.json".to_string(), "{}\n"),
                    ("README.md".to_string(), "x\n"),
                ],
            ]),
            vec!["src/a/", "src/b/"],
            vec![".claude/settings.json", "README.md", "docs/guide.md"],
        ),
    ];
    for (name, tree, parts, loose) in cases {
        let f = found(&tree);
        assert_eq!(strings(&f.parts), parts, "{name}");
        assert_eq!(strings(&f.loose), loose, "{name}");
    }
}

#[test]
fn a_tracked_workspace_manifest_makes_each_member_a_part() {
    let members = files(&[
        code("crates/one", 1),
        code("crates/two", 1),
        code("extras", 1),
    ]);
    let with = |file: &'static str, text: &'static str, more: &[&str]| {
        let mut all = members.clone();
        all.push((file.to_string(), text));
        let manifest = match file {
            "Cargo.toml" => "Cargo.toml",
            "go.work" => "go.mod",
            _ => "package.json",
        };
        for folder in ["crates/one", "crates/two"].iter().chain(more) {
            all.push((format!("{folder}/{manifest}"), "x\n"));
        }
        for folder in more {
            all.extend(code(folder, 1));
        }
        all
    };
    let all: &[&str] = &["crates/one/", "crates/two/", "extras/"];
    /// A case: its name, the files, and the parts' paths.
    type Case<'a> = (&'a str, Vec<(String, &'a str)>, &'a [&'a str]);
    // A folder the pnpm pattern excludes, or that holds no manifest, is no member: its code is still a part, of the top-level
    // folder's name (`crates`), where a member's is its own (`two`).
    let (not_a_member, member): (&[&str], &[&str]) =
        (&["one", "crates", "extras"], &["one", "two", "extras"]);
    let many_stars = format!("{{\"workspaces\": [\"crates/{}\"]}}", "*".repeat(100_000));
    let cases: Vec<Case> = vec![
        (
            "cargo",
            with("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n", &[]),
            all,
        ),
        (
            "npm",
            with("package.json", "{\"workspaces\": [\"crates/*\"]}", &[]),
            all,
        ),
        (
            "npm packages object",
            with(
                "package.json",
                "{\"workspaces\": {\"packages\": [\"crates/*\"]}}",
                &[],
            ),
            all,
        ),
        (
            "pnpm",
            with(
                "pnpm-workspace.yaml",
                "packages:\n  - 'crates/*'\n  - '!crates/two'\n",
                &[],
            ),
            &["crates/one/", "crates/two/", "extras/"],
        ),
        (
            "go",
            with(
                "go.work",
                "go 1.22\n\nuse (\n\t./crates/one\n\t./crates/two\n)\n",
                &[],
            ),
            all,
        ),
        (
            "a member named in letters past ASCII",
            with(
                "package.json",
                "{\"workspaces\": [\"crates/*\"]}",
                &["crates/café"],
            ),
            &["crates/café/", "crates/one/", "crates/two/", "extras/"],
        ),
        (
            "a pattern with two stars",
            with(
                "package.json",
                "{\"workspaces\": [\"crates/*o*\"]}",
                &["crates/o"],
            ),
            &["crates/o/", "crates/one/", "crates/two/", "extras/"],
        ),
        (
            "a pattern of 100,000 stars",
            with("package.json", many_stars.leak(), &[]),
            all,
        ),
        (
            "a Cargo member without its Cargo.toml is no member",
            {
                let mut t = with("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n", &[]);
                t.retain(|(f, _)| f != "crates/two/Cargo.toml");
                t
            },
            &["crates/one/", "crates/two/", "extras/"],
        ),
        (
            "a go.work member without its go.mod is no member",
            {
                let mut t = with("go.work", "use (\n\t./crates/one\n\t./crates/two\n)\n", &[]);
                t.retain(|(f, _)| f != "crates/two/go.mod");
                t
            },
            &["crates/one/", "crates/two/", "extras/"],
        ),
    ];
    for (name, tree, expected) in cases {
        let f = found(&tree);
        assert_eq!(strings(&f.parts), expected, "{name}");
        // Which rows leave a folder out of the members, by the id its part gets.
        if name.contains("is no member") || name.starts_with("pnpm") {
            assert_eq!(strings(&f.ids), not_a_member, "{name}: ids");
        } else if ["cargo", "go", "a pattern of 100,000 stars"].contains(&name) {
            assert_eq!(strings(&f.ids), member, "{name}: ids");
        }
    }
}

#[test]
fn each_folder_holding_a_go_main_package_is_a_part() {
    let mut tree = vec![
        ("go.mod".to_string(), "module x\n"),
        ("cmd/api/main.go".to_string(), "package main\n"),
        ("cmd/worker/main.go".to_string(), "package main\n"),
        (
            "internal/db/db.go".to_string(),
            "package db // used by cmd\n",
        ),
    ];
    tree.push(("README.md".to_string(), "x\n"));
    let f = found(&tree);
    assert_eq!(strings(&f.parts), ["cmd/api/", "cmd/worker/", "internal/"]);
}

#[test]
fn go_main_files_where_the_go_tool_looks_away_declare_no_boundary() {
    let tree = vec![
        ("go.mod".to_string(), "module x\n"),
        ("cmd/api/main.go".to_string(), "package main\n"),
        ("testdata/a/main.go".to_string(), "package main\n"),
        ("testdata/b/main.go".to_string(), "package main\n"),
        ("_tools/a/main.go".to_string(), "package main\n"),
        ("_tools/b/main.go".to_string(), "package main\n"),
        ("internal/db/db.go".to_string(), "package db\n"),
        ("internal/db/more.go".to_string(), "package db\n"),
    ];
    let f = found(&tree);
    assert_eq!(
        strings(&f.parts),
        ["_tools/", "cmd/api/", "internal/", "testdata/"]
    );
}

#[test]
fn reference_copies_are_listed_ticked_only_when_sure_and_only_a_ticked_one_is_ignored() {
    let manifest = |dir: &str| (format!("{dir}/package.json"), "{}");
    let importer = |dir: &str, name: &str| (format!("{dir}/uses.ts"), name.to_string());
    /// A case: its name, the files, the candidates as listed and ticked, the folders ignored, and folders that are parts and that
    /// are not.
    struct Case<'a> {
        name: &'a str,
        files: Vec<(String, String)>,
        candidates: Vec<(&'a str, bool)>,
        ignored: Vec<&'a str>,
        parts: Vec<&'a str>,
        not_parts: Vec<&'a str>,
    }
    let own = |tree: Vec<(String, &str)>| -> Vec<(String, String)> {
        tree.into_iter().map(|(f, t)| (f, t.to_string())).collect()
    };
    let mut cases: Vec<Case> = vec![Case {
        name: "the names a copy goes by",
        files: own(files(&[
            code("src", 6),
            code("vendor", 1),
            code("third_party", 1),
            code("third-party", 1),
            code("external", 1),
            code("deps", 1),
            code("old-copy", 1),
            code("reference-core", 1),
            code("snapshots", 1),
        ])),
        candidates: vec![
            ("deps/", false),
            ("external/", false),
            ("old-copy/", false),
            ("reference-core/", false),
            ("snapshots/", false),
            ("third-party/", true),
            ("third_party/", true),
            ("vendor/", true),
        ],
        ignored: vec!["third-party/", "third_party/", "vendor/"],
        parts: vec!["external/"],
        not_parts: vec!["vendor/"],
    }];
    // chery-platform-personal's shape, a repository of the 2026-11-27 trial (#753): a top-level copy of another system's code that no
    // manifest builds and nothing imports, asked about unticked, and a part until it is ignored.
    let mut chery = files(&[
        code("relevant-code-from-system/core", 4),
        code("apps/ui", 3),
    ]);
    chery.push(("pnpm-workspace.yaml".into(), "packages:\n  - apps/*\n"));
    chery.push(manifest("apps/ui"));
    cases.push(Case {
        name: "chery-like: no manifest, nothing imports it",
        files: own(chery.clone()),
        candidates: vec![("relevant-code-from-system/", false)],
        ignored: vec![],
        parts: vec!["apps/ui/", "relevant-code-from-system/"],
        not_parts: vec![],
    });
    let mut imported = own(chery.clone());
    imported.push(importer(
        "apps/ui",
        "import x from '../../relevant-code-from-system/core/f0'",
    ));
    cases.push(Case {
        name: "another folder names it",
        files: imported,
        candidates: vec![],
        ignored: vec![],
        parts: vec![],
        not_parts: vec![],
    });
    let mut small = own(files(&[code("misc", 1), code("apps/ui", 9)]));
    small.push(("apps/ui/package.json".into(), "{}".into()));
    cases.push(Case {
        name: "holds under a fifth of the code",
        files: small,
        candidates: vec![],
        ignored: vec![],
        parts: vec![],
        not_parts: vec![],
    });
    // #1356: a root manifest and all the code under src/, which no code outside it is left to name.
    let all_in_src = [
        ("package.json", "{\"name\": \"calc\"}\n"),
        ("src/cli.js", "const { parse } = require('./parser');\n"),
        ("src/lexer.js", "module.exports = { lex() {} };\n"),
        (
            "src/parser.js",
            "const { lex } = require('./lexer');\nmodule.exports = { parse() {} };\n",
        ),
    ];
    cases.push(Case {
        name: "all the code under src/ beside a root package.json",
        files: all_in_src
            .iter()
            .map(|(f, t)| (f.to_string(), t.to_string()))
            .collect(),
        candidates: vec![],
        ignored: vec![],
        parts: vec![],
        not_parts: vec![],
    });
    let mut almost_all = own(files(&[code("src", 9), code("scripts", 1)]));
    almost_all.push(("package.json".into(), "{}".into()));
    cases.push(Case {
        name: "holds over four fifths of the code",
        files: almost_all,
        candidates: vec![],
        ignored: vec![],
        parts: vec![],
        not_parts: vec![],
    });
    cases.push(Case {
        name: "no manifest anywhere lists no folder",
        files: own(files(&[code("a", 4), code("b", 4)])),
        candidates: vec![],
        ignored: vec![],
        parts: vec![],
        not_parts: vec![],
    });
    // A copy below the top level, as the old descent found it: where one folder holds four fifths of the code, its folders are asked
    // about too, and a repository with a declared boundary is asked about its top level only.
    cases.push(Case {
        name: "a nested copy by name: ticked when sure, a part until ignored otherwise",
        files: own(files(&[
            code("src/a", 3),
            code("src/b", 3),
            code("src/vendor", 2),
            code("src/snapshot-copy", 2),
        ])),
        candidates: vec![("src/snapshot-copy/", false), ("src/vendor/", true)],
        ignored: vec!["src/vendor/"],
        parts: vec!["src/snapshot-copy/"],
        not_parts: vec!["src/vendor/"],
    });
    // Over four fifths of the code is in src/, so the walk would step into it.
    let mut declared = own(files(&[
        code("src/a", 8),
        code("src/b", 8),
        code("src/vendor", 2),
        code("apps/web", 4),
    ]));
    declared.push((
        "pnpm-workspace.yaml".into(),
        "packages:\n  - apps/web\n".into(),
    ));
    declared.push(("apps/web/package.json".into(), "{}".into()));
    declared.push(("src/package.json".into(), "{}".into()));
    cases.push(Case {
        name: "a repository with a declared boundary is asked about its top-level copies only",
        files: declared,
        candidates: vec![],
        ignored: vec![],
        parts: vec![],
        not_parts: vec![],
    });
    for case in cases {
        let name = case.name;
        let tree: Vec<(String, &str)> = case
            .files
            .iter()
            .map(|(f, t)| (f.clone(), t.as_str()))
            .collect();
        let f = found(&tree);
        let listed: Vec<(&str, bool)> =
            f.candidates.iter().map(|(p, t)| (p.as_str(), *t)).collect();
        assert_eq!(listed, case.candidates, "{name}");
        assert_eq!(strings(&f.ignored), case.ignored, "{name}");
        for part in case.parts {
            assert!(
                f.parts.iter().any(|p| p == part),
                "{name}: {part} in {:?}",
                f.parts
            );
        }
        for part in case.not_parts {
            assert!(
                !f.parts.iter().any(|p| p == part),
                "{name}: {part} in {:?}",
                f.parts
            );
        }
    }
}

#[test]
fn observability_sdks_shape_keeps_its_files_and_tests_with_the_part_that_is_left() {
    let mut tree: Vec<(String, &str)> = [
        "src/index.ts",
        "src/logger.ts",
        "src/config.type.ts",
        "src/global-registry.ts",
        "src/node-version.ts",
        "src/example/e.ts",
        "src/fastify/f.ts",
        "src/fastify/g.ts",
        "src/__tests__/a.test.ts",
        "src/__tests__/b.test.ts",
        "scripts/check-node.cjs",
    ]
    .iter()
    .map(|f| (f.to_string(), "x\n"))
    .collect();
    tree.push(("package.json".into(), "{}"));
    let f = found(&tree);
    // src/fastify/ is the one subfolder of two code files, so it is split off; src/ keeps its name, its files, its tests and the
    // subfolder of one.
    assert_eq!(
        strings(&f.parts),
        [
            "src/__tests__/",
            "src/config.type.ts",
            "src/example/",
            "src/global-registry.ts",
            "src/index.ts",
            "src/logger.ts",
            "src/node-version.ts",
            "src/fastify/"
        ]
    );
    assert_eq!(
        strings(&f.loose),
        ["package.json", "scripts/check-node.cjs"]
    );
    assert!(f.tests.is_empty());
}

#[test]
fn parts_with_the_same_last_folder_take_their_parents_into_the_id() {
    let mut tree = files(&[code("apps/web", 1), code("packages/web", 1)]);
    tree.push(("apps/web/package.json".into(), "{}\n"));
    tree.push(("packages/web/package.json".into(), "{}\n"));
    tree.push((
        "pnpm-workspace.yaml".into(),
        "packages:\n  - 'apps/*'\n  - 'packages/*'\n",
    ));
    let (_dir, root, files) = listed(
        &tree
            .iter()
            .map(|(f, t)| (f.as_str(), *t))
            .collect::<Vec<_>>(),
    );
    let scan = system_map::scan_files(Path::new(&root), &files);
    let ids: Vec<&str> = scan.map["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["apps-web", "packages-web"]);
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "a table test: each case a repository's files and the languages and extractors found in it"
)]
fn a_language_no_extractor_reads_is_detected_and_named() {
    // (name, files, read languages, unread languages, detected extractors)
    type Case = (
        &'static str,
        Vec<(String, &'static str)>,
        Vec<&'static str>,
        Vec<&'static str>,
        Vec<&'static str>,
    );
    let mut unread = files(&[code("src", 1)]);
    unread.push(("src/Main.swift".into(), "x\n"));
    unread.push(("src/main.go".into(), "package main\n"));
    let mut cases: Vec<Case> = vec![
        (
            "a language no extractor reads",
            unread,
            vec!["Go", "TypeScript"],
            vec!["Swift"],
            vec!["typescript-imports"],
        ),
        (
            "C and every C++ extension the reader reads",
            vec![
                ("src/a.c".to_string(), "int a;\n"),
                ("src/b.cxx".to_string(), "int b;\n"),
                ("src/c.hh".to_string(), "int c;\n"),
            ],
            vec!["C", "C++"],
            vec![],
            vec!["c-includes"],
        ),
    ];
    // Each C++ extension alone, so a missing one shows.
    for ext in [
        "cc", "cpp", "cxx", "c++", "hpp", "hh", "hxx", "h++", "inl", "ipp", "tcc",
    ] {
        cases.push((
            ext,
            vec![(format!("src/a.{ext}"), "int a;\n")],
            vec!["C++"],
            vec![],
            vec!["c-includes"],
        ));
    }
    // Languages recognised since #1406, and a language counted once, read or unread.
    for (name, tree, read, unread, extractors) in [
        (
            "an unread language is named only when a part owns a file of it: scripts/ is off the map",
            vec![
                ("src/a.ts".to_string(), "x\n"),
                ("scripts/a.pl".to_string(), "x\n"),
            ],
            vec!["TypeScript"],
            vec![],
            vec!["typescript-imports"],
        ),
        (
            "an Elixir repository",
            vec![
                ("lib/a.ex".to_string(), "x\n"),
                ("lib/b.exs".to_string(), "x\n"),
            ],
            vec!["Elixir"],
            vec![],
            vec!["elixir-references"],
        ),
        (
            "a Kotlin repository",
            vec![("src/main/kotlin/A.kt".to_string(), "class A\n")],
            vec!["Kotlin"],
            vec![],
            vec!["kotlin-imports"],
        ),
        (
            "a Scala repository",
            vec![("src/A.scala".to_string(), "x\n")],
            vec![],
            vec!["Scala"],
            vec![],
        ),
        (
            ".mts is TypeScript code",
            vec![("src/a.mts".to_string(), "x\n")],
            vec!["TypeScript"],
            vec![],
            vec!["typescript-imports"],
        ),
        (
            ".cts is TypeScript code",
            vec![("src/a.cts".to_string(), "x\n")],
            vec!["TypeScript"],
            vec![],
            vec!["typescript-imports"],
        ),
        (
            "Go with a testdata Go file is read only",
            vec![
                ("go.mod".to_string(), "module m\n"),
                ("a.go".to_string(), "package a\n"),
                ("testdata/x.go".to_string(), "package x\n"),
            ],
            vec!["Go"],
            vec![],
            vec!["go-imports"],
        ),
        (
            "a .csproj with .cs files reads C#",
            vec![
                ("App/App.csproj".to_string(), "<Project/>\n"),
                ("App/A.cs".to_string(), "class A {}\n"),
            ],
            vec!["C#"],
            vec![],
            vec!["dotnet-projects"],
        ),
    ] {
        cases.push((name, tree, read, unread, extractors));
    }
    for (name, tree, read, unread, extractors) in cases {
        let f = found(&tree);
        assert!(!f.parts.is_empty(), "{name}: no part");
        assert_eq!(strings(&f.read), read, "{name}");
        assert_eq!(strings(&f.unread), unread, "{name}");
        assert_eq!(strings(&f.extractors), extractors, "{name}");
    }
}

#[test]
fn the_proposed_map_fails_the_check_only_on_the_loose_files_and_tests() {
    /// A case: its name, the files, and the files the check finds no part for.
    type Case = (&'static str, Vec<(String, &'static str)>, Vec<&'static str>);
    let cases: Vec<Case> = vec![
        (
            "code only: it passes",
            files(&[code("src/a", 2), code("src/b", 2)]),
            vec![],
        ),
        (
            "files that are not code, outside every part",
            files(&[
                code("src/a", 2),
                code("src/b", 2),
                vec![
                    ("docs/guide.md".to_string(), "x\n"),
                    // A name git quotes unless it is asked for raw ones.
                    ("docs/é.md".to_string(), "x\n"),
                    (".changeset/x.md".to_string(), "x\n"),
                    ("tests/data.json".to_string(), "{}\n"),
                ],
            ]),
            vec![
                ".changeset/x.md",
                "docs/guide.md",
                "docs/é.md",
                "tests/data.json",
            ],
        ),
    ];
    for (name, tree, unowned) in cases {
        let tree_of: Vec<(&str, &str)> = tree.iter().map(|(f, t)| (f.as_str(), *t)).collect();
        let (dir, root, _) = listed(&tree_of);
        // The one test here on a real repository: `scan` lists the files its index tracks.
        git(dir.path(), &["init", "-q", "-b", "main"]);
        git(dir.path(), &["add", "-A"]);
        write(dir.path(), "untracked/f.ts", "x\n");
        let scan = system_map::scan(Path::new(&root)).unwrap();
        let names = tree.iter().map(|(f, _)| f.clone()).collect();
        let report = system_map::check_text(Path::new(&root), names, &scan.map.to_string());
        let mut failed: Vec<&str> = report
            .problems
            .iter()
            .map(|p| {
                p.split_once(": tracked, but no part owns it")
                    .map_or(p.as_str(), |(f, _)| f)
            })
            .collect();
        failed.sort_unstable();
        assert_eq!(failed, unowned, "{name}: {:?}", report.problems);
        let mut loose: Vec<&str> = strings(&scan.loose_files);
        loose.extend(strings(&scan.loose_tests));
        loose.sort_unstable();
        assert_eq!(loose, unowned, "{name}: the scan lists them as loose");
        for part in scan.map["parts"].as_array().unwrap() {
            assert_eq!(part["tier"], "core", "{name}: {}", part["id"]);
        }
    }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "a table test: each case a fixture repository and every placement it gets"
)]
fn each_loose_folder_is_placed_by_the_rule_with_its_reason() {
    use system_map::Place::Off;
    /// A placement as (folder, place, reason, files, holds parts, copy).
    type Row = (
        &'static str,
        system_map::Place,
        &'static str,
        Vec<&'static str>,
        bool,
        bool,
    );
    let with = |groups: &[Vec<(String, &'static str)>], more: &[&str]| {
        let mut all = files(groups);
        all.extend(more.iter().map(|f| (f.to_string(), "x\n")));
        all
    };
    /// A case: its name, the files, and the placements.
    type Case = (&'static str, Vec<(String, &'static str)>, Vec<Row>);
    let cases: Vec<Case> = vec![
        (
            "skill-truce's shape: bench/'s leftover beside its declared members goes off by its own files, since bench/ is named like tooling \
             and the members it holds stay parts; plugins/ is a part of the scan's own, so it places nothing; root files, .claude-plugin/, .github/ and docs/ are off",
            with(
                &[
                    code("bench/real-pairs", 5),
                    code("bench/skillclash", 5),
                    vec![
                        (
                            "pnpm-workspace.yaml".to_string(),
                            "packages:\n  - 'bench/*'\n",
                        ),
                        ("bench/real-pairs/package.json".to_string(), "{}\n"),
                        ("bench/skillclash/package.json".to_string(), "{}\n"),
                    ],
                ],
                &[
                    "bench/run.ts",
                    "bench/report.ts",
                    "bench/README.md",
                    "plugins/truce/hooks/h.ts",
                    "plugins/truce/main.ts",
                    "README.md",
                    ".gitignore",
                    ".claude-plugin/plugin.json",
                    ".github/workflows/ci.yml",
                    "docs/guide.md",
                ],
            ),
            vec![
                (
                    "",
                    Off,
                    "Config files at the root",
                    vec![".gitignore", "README.md", "pnpm-workspace.yaml"],
                    true,
                    false,
                ),
                (
                    ".claude-plugin/",
                    Off,
                    "Hidden folder, not the running system",
                    vec![".claude-plugin/plugin.json"],
                    false,
                    false,
                ),
                (
                    ".github/",
                    Off,
                    "Hidden folder, not the running system",
                    vec![".github/workflows/ci.yml"],
                    false,
                    false,
                ),
                (
                    "bench/",
                    Off,
                    "Not part of the system",
                    vec!["bench/README.md", "bench/report.ts", "bench/run.ts"],
                    true,
                    false,
                ),
                ("docs/", Off, "No code", vec!["docs/guide.md"], false, false),
            ],
        ),
        (
            "a hidden folder of code and a tooling folder of code; a file of src/ that is no code stays with the part that is left",
            with(
                &[code("src/a", 4), code("src/b", 4)],
                &["src/notes.md", "scripts/build.ts", ".husky/pre-commit.sh"],
            ),
            vec![
                (
                    ".husky/",
                    Off,
                    "Hidden folder, not the running system",
                    vec![".husky/pre-commit.sh"],
                    false,
                    false,
                ),
                (
                    "scripts/",
                    Off,
                    "Not part of the system",
                    vec!["scripts/build.ts"],
                    false,
                    false,
                ),
            ],
        ),
        (
            "hidden code keeps its reason beside parts, and code only in a hidden subfolder is no code: the subfolder stays with the part that is left",
            with(
                &[code("src/a", 4), code("src/b", 4)],
                &[".claude/hook.ts", "src/y/.claude/h.ts"],
            ),
            vec![(
                ".claude/",
                Off,
                "Hidden folder, not the running system",
                vec![".claude/hook.ts"],
                false,
                false,
            )],
        ),
        (
            "a copy with code is kept and documents alone stay off",
            files(&[
                code("src/a", 4),
                code("src/b", 4),
                code("deps", 1),
                vec![("reference/notes.md".into(), "notes")],
            ]),
            vec![
                (
                    "deps/",
                    system_map::Place::Keep,
                    "May be a copy: leave it out if it is",
                    vec![],
                    true,
                    true,
                ),
                (
                    "reference/",
                    Off,
                    "No code",
                    vec!["reference/notes.md"],
                    false,
                    true,
                ),
            ],
        ),
    ];
    for (name, tree, want) in cases {
        let tree: Vec<(&str, &str)> = tree.iter().map(|(f, t)| (f.as_str(), *t)).collect();
        let (_dir, root, files) = listed(&tree);
        let scan = system_map::scan_files(Path::new(&root), &files);
        let got: Vec<_> = scan
            .placements
            .iter()
            .map(|p| {
                let files: Vec<&str> = strings(&p.files);
                (
                    p.folder.as_str(),
                    p.place,
                    p.reason.as_str(),
                    files,
                    p.holds_parts,
                    p.copy,
                )
            })
            .collect();
        assert_eq!(got, want, "{name}");
    }
}

/// A folder the scan did not recognise: its path, its most common extension and how many files have it.
type Saw = (&'static str, &'static str, usize);

#[test]
fn a_scan_that_proposes_no_part_names_what_it_did_not_recognise() {
    // (name, files, [(folder, extension, count)])
    let cases: Vec<(&str, Vec<&str>, Vec<Saw>)> = vec![
        (
            "in lib/ and at the root, each by its most common extension, the most files first",
            vec![
                "README.md",
                "main.xyz",
                "lib/a.xyz",
                "lib/deep/b.xyz",
                "lib/c.abc",
                "lib/notes.md",
            ],
            vec![("lib/", "xyz", 2), ("", "xyz", 1)],
        ),
        (
            "a tie goes to the first extension, and to the first folder",
            vec!["b/x.xyz", "b/x.abc", "a/x.xyz"],
            vec![("a/", "xyz", 1), ("b/", "abc", 1)],
        ),
        (
            "tests in the unknown language count",
            vec!["test/a_test.xyz"],
            vec![("test/", "xyz", 1)],
        ),
        (
            "a repository with parts leaves it empty",
            vec!["src/a/a.ts", "src/b/b.ts", "lib/a.xyz", "main.xyz"],
            vec![],
        ),
        (
            "text, data, images and lockfiles are not code, whatever their case, nor is a file with no extension",
            vec![
                "README.MD",
                "Cargo.lock",
                "LICENSE",
                "docs/a.txt",
                "docs/a.png",
                "data/a.json",
                "data/a.yaml",
                "data/a.toml",
                "v1.2/Makefile",
            ],
            vec![],
        ),
        (
            "hidden files and copies are left out: no press makes a part of them",
            vec![
                ".tool/a.xyz",
                "lib/.cache/a.xyz",
                "lib/.b.xyz",
                "vendor/a.xyz",
                "deps/a.xyz",
            ],
            vec![],
        ),
    ];
    let mut wrong = Vec::new();
    for (name, list, want) in cases {
        let tree: Vec<(&str, &str)> = list.iter().map(|f| (*f, "x\n")).collect();
        let (_dir, root, files) = listed(&tree);
        let scan = system_map::scan_files(Path::new(&root), &files);
        let got: Vec<(&str, &str, usize)> = scan
            .unrecognised
            .iter()
            .map(|u| (u.folder.as_str(), u.extension.as_str(), u.count))
            .collect();
        if got != want {
            wrong.push(format!("{name}: {got:?}, not {want:?}"));
        }
        assert!(
            want.is_empty() || paths_of(&scan.map).is_empty(),
            "{name}: a part"
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Top-level folders the scan places off by name: their code is no part's unless a declared boundary holds it.
const OFF: &[&str] = &[
    "bench",
    "benchmark",
    "benchmarks",
    "example",
    "examples",
    "demo",
    "demos",
    "fixture",
    "fixtures",
    "sample",
    "samples",
    "doc",
    "docs",
    "script",
    "scripts",
    "tool",
    "tools",
];

/// The scan of `tree`, with the invariants of the part budget checked on it (#1403, "Stage 2"), each path of
/// each part read as the map reads it, by the check run on each part alone:
/// 1. every code file the scan counts, tests included, outside hidden folders, folders placed off by name and ticked copies, is
///    owned by exactly one part, and no file by two;
/// 2. no part owns no code;
/// 3. the same files given to the scan in other orders give the same map;
/// 4. the scan never proposes more than 28 parts, and no part's folder holds another part's path.
///
/// (Each split adding one part and each merge lowering the count are `debug_assert`s of the rule itself.)
fn proposed(name: &str, tree: &[(String, &'static str)]) -> (system_map::Scan, Vec<String>) {
    let mut problems: Vec<String> = Vec::new();
    let tree: Vec<(&str, &str)> = tree.iter().map(|(f, t)| (f.as_str(), *t)).collect();
    let (_dir, root, files) = listed(&tree);
    let scan = system_map::scan_files(Path::new(&root), &files);
    let map = &scan.map;
    let parts = map["parts"].as_array().unwrap();
    let mut owners: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for part in parts {
        let alone = json!({
            "version": 2, "extractors": [], "parts": [part], "actors": [], "links": [],
            "ignored": map["ignored"], "laws": []
        });
        let report = system_map::check_text(Path::new(&root), files.clone(), &alone.to_string());
        for file in &report.parts[0].files {
            owners
                .entry(file.clone())
                .or_default()
                .push(part["id"].as_str().unwrap().to_string());
        }
    }
    let ticked: Vec<&str> = scan
        .ignore_candidates
        .iter()
        .filter(|c| c.ticked)
        .map(|c| c.path.as_str())
        .collect();
    for file in &files {
        let held = owners.get(file).map_or(&[][..], Vec::as_slice);
        if held.len() > 1 {
            problems.push(format!("{name}: {file} is owned by {held:?}"));
        }
        let top = file.split_once('/').map_or("", |(top, _)| top);
        let counted = system_map::is_code(file)
            && !ticked.iter().any(|t| file.starts_with(t))
            && !OFF.contains(&top.to_lowercase().as_str());
        if counted && held.is_empty() {
            problems.push(format!("{name}: {file} is code and no part owns it"));
        }
    }
    for part in parts {
        let id = part["id"].as_str().unwrap();
        if !owners
            .iter()
            .any(|(file, held)| system_map::is_code(file) && held.iter().any(|h| h == id))
        {
            problems.push(format!("{name}: {id} owns no code"));
        }
    }
    // git lists a repository's files sorted, so the scan itself is given the other orders.
    let mut order = files.clone();
    order.reverse();
    for turn in [0, 1, 7, 31] {
        order.rotate_left(turn % files.len());
        if system_map::scan_files(Path::new(&root), &order).map != scan.map {
            problems.push(format!("{name}: the order of the files changes the map"));
            break;
        }
    }
    if parts.len() > 28 {
        problems.push(format!("{name}: {} parts", parts.len()));
    }
    for row in scan
        .placements
        .iter()
        .filter(|r| r.place == system_map::Place::New)
    {
        problems.push(format!("{name}: {} is placed as a new part", row.folder));
    }
    check_placements(name, Path::new(&root), files, &scan, &mut problems);
    let ids: BTreeSet<&str> = parts.iter().map(|p| p["id"].as_str().unwrap()).collect();
    if ids.len() != parts.len() {
        problems.push(format!("{name}: two parts share an id"));
    }
    let all: Vec<(&str, &str)> = parts
        .iter()
        .flat_map(|part| {
            part["paths"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |path| (part["id"].as_str().unwrap(), path.as_str().unwrap()))
        })
        .collect();
    for (id, folder) in all.iter().filter(|(_, path)| path.ends_with('/')) {
        for (other, path) in &all {
            if id != other && path.starts_with(folder) {
                problems.push(format!(
                    "{name}: {path} of {other} is inside {folder} of {id}"
                ));
            }
        }
    }
    (scan, problems)
}

fn check_placements(
    name: &str,
    root: &Path,
    files: Vec<String>,
    scan: &system_map::Scan,
    problems: &mut Vec<String>,
) {
    // Check the complete cut with the scan's off placements applied as on the page.
    let mut placed = scan.map.clone();
    for row in &scan.placements {
        if row.copy {
            let has_code = files
                .iter()
                .any(|f| f.starts_with(&row.folder) && system_map::is_code(f));
            if has_code != (row.place == system_map::Place::Keep) {
                problems.push(format!("{name}: wrong copy placement {row:?}"));
            }
        }
        if row.place == system_map::Place::Off {
            let ignored = placed["ignored"].as_array_mut().unwrap();
            if row.folder.is_empty() || (row.holds_parts && !row.copy) {
                ignored.extend(row.files.iter().map(|f| json!(f)));
            } else {
                ignored.push(json!(row.folder));
            }
        }
    }
    let report = system_map::check_text(root, files, &placed.to_string());
    problems.extend(report.problems.iter().map(|p| format!("{name}: {p}")));
}

/// A part as the scan names it and as it lists its paths.
fn cut(scan: &system_map::Scan) -> Vec<(String, Vec<String>)> {
    scan.map["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| {
            let paths = part["paths"].as_array().unwrap();
            (
                part["name"].as_str().unwrap().to_string(),
                paths
                    .iter()
                    .map(|p| p.as_str().unwrap().to_string())
                    .collect(),
            )
        })
        .collect()
}

/// `n` Go files `<folder>/g<i>.go` of the package `pkg`.
fn go(folder: &str, n: usize, pkg: &str) -> Vec<(String, &'static str)> {
    let text: &'static str = Box::leak(format!("package {pkg}\n").into_boxed_str());
    let at = if folder.is_empty() {
        String::new()
    } else {
        format!("{folder}/")
    };
    (0..n).map(|i| (format!("{at}g{i}.go"), text)).collect()
}

fn named(name: &str, folders: &[&str]) -> (String, Vec<String>) {
    (
        name.to_string(),
        folders.iter().map(ToString::to_string).collect(),
    )
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "a table test: each row a repository shape and the cut the scan proposes for it"
)]
fn the_part_budget_cuts_each_repository_shape() {
    /// A row: its name, its files, and the parts as (name, paths), in order.
    type Row = (
        &'static str,
        Vec<(String, &'static str)>,
        Vec<(String, Vec<String>)>,
    );
    let manifest = |dir: &str| (format!("{dir}/package.json"), "{}\n");
    let main_go = |dir: &str| (format!("{dir}/main.go"), "package main\n");
    let project = |file: &str| (file.to_string(), "<Project/>\n");
    let many = |n: usize,
                f: &dyn Fn(usize) -> Vec<(String, &'static str)>|
     -> Vec<(String, &'static str)> { (0..n).flat_map(f).collect() };
    let mut rows: Vec<Row> = Vec::new();

    rows.push((
        "small project with three unmentioned folders",
        files(&[
            vec![("package.json".into(), "{}")],
            code("api", 2),
            code("client", 2),
            code("server", 2),
        ]),
        vec![
            named("Api", &["api/"]),
            named("Client", &["client/"]),
            named("Server", &["server/"]),
        ],
    ));
    rows.push((
        "a single unmentioned folder stays together",
        files(&[
            vec![manifest("app")],
            code("app", 4),
            code("other/a", 2),
            code("other/b", 2),
        ]),
        vec![named("App", &["app/"]), named("Other", &["other/"])],
    ));
    rows.push((
        "documents alone in reference stay off",
        files(&[code("app", 2), vec![("reference/notes.md".into(), "notes")]]),
        vec![named("App", &["app/"])],
    ));
    let mut ceiling = many(27, &|i| code(&format!("t{i:02}"), 2));
    ceiling.extend(code("deps", 2));
    let mut expected = vec![named("Deps", &["deps/"])];
    expected.extend((0..27).map(|i| named(&format!("T{i:02}"), &[&format!("t{i:02}/")])));
    rows.push(("deps counts at the ceiling", ceiling, expected));

    // chery's shape: Go programs and a big front end declared, library packages beside them, an app's leftover that was one part.
    let mut chery = files(&[
        code("apps/web/src", 2),
        code("apps/web/src/chat", 6),
        code("apps/web/src/graph", 4),
        go("apps/api/internal/db", 2, "db"),
        go("apps/api/internal/auth", 3, "auth"),
        go("apps/jobs/internal/queue", 2, "queue"),
        go("apps/jobs/internal/store", 2, "store"),
    ]);
    chery.extend([
        manifest("apps/web"),
        main_go("apps/api/cmd/server"),
        main_go("apps/jobs/cmd/run"),
        ("go.mod".to_string(), "module x\n"),
        (
            "pnpm-workspace.yaml".to_string(),
            "packages:\n  - 'apps/web'\n",
        ),
    ]);
    rows.push((
        "chery's shape: each program, the packages beside them and the big front end's folders are parts, the remainder keeps the front end's name",
        chery,
        vec![
            named("Server", &["apps/api/cmd/server/"]),
            named("Auth", &["apps/api/internal/auth/"]),
            named("Db", &["apps/api/internal/db/"]),
            named("Run", &["apps/jobs/cmd/run/"]),
            named("Queue", &["apps/jobs/internal/queue/"]),
            named("Store", &["apps/jobs/internal/store/"]),
            named(
                "Web",
                &[
                    "apps/web/package.json",
                    "apps/web/src/f0.ts",
                    "apps/web/src/f1.ts",
                ],
            ),
            named("Chat", &["apps/web/src/chat/"]),
            named("Graph", &["apps/web/src/graph/"]),
        ],
    ));

    // umami's shape: a member would keep a part of its own, where these one-file folders are gathered above the target.
    let mut umami = files(&[code("src/a", 2), code("src/b", 2)]);
    umami.extend(many(15, &|i| code(&format!("d{i:02}"), 1)));
    umami.push(("pnpm-workspace.yaml".into(), "packages:\n  - '**'\n"));
    rows.push((
        "umami's shape: '**' over folders with no package.json makes no member",
        umami,
        vec![
            named(
                "15 small folders",
                &(0..15)
                    .map(|i| format!("d{i:02}/"))
                    .collect::<Vec<_>>()
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
            ),
            named("Src", &["src/"]),
        ],
    ));

    // go-task's shape: the core package at the root, packages under internal/, `package main` fixtures under testdata/.
    let task = files(&[
        // The core package names internal/, as go-task's imports do, so internal/ is not taken for an unbuilt copy.
        go("", 3, "task // internal"),
        go("internal/x", 2, "x"),
        go("internal/y", 2, "y"),
        go("internal/z", 2, "z"),
        vec![
            ("go.mod".to_string(), "module x\n"),
            ("testdata/a/main.go".to_string(), "package main\n"),
            ("testdata/b/main.go".to_string(), "package main\n"),
        ],
    ]);
    rows.push((
        "go-task's shape: root code is the part Root files, internal/ is split by package, testdata/ mains declare no boundary",
        task,
        vec![
            named("Root files", &["*.go"]),
            named("X", &["internal/x/"]),
            named("Y", &["internal/y/"]),
            named("Z", &["internal/z/"]),
            named("Testdata", &["testdata/"]),
        ],
    ));

    // A large declared app beside small undeclared folders that have subfolders of two files: the app splits first, since a
    // declared boundary counts half its size, and the target leaves room for one split.
    let mut big = files(&[
        code("apps/big/src/m", 4),
        code("apps/big/src/n", 4),
        code("apps/big/src/o", 4),
    ]);
    big.push(manifest("apps/big"));
    big.push(("pnpm-workspace.yaml".into(), "packages:\n  - 'apps/big'\n"));
    big.extend(many(13, &|i| {
        [
            code(&format!("s{i:02}/p"), 2),
            code(&format!("s{i:02}/q"), 2),
        ]
        .concat()
    }));
    let mut want = vec![
        named(
            "Big",
            &[
                "apps/big/package.json",
                "apps/big/src/n/",
                "apps/big/src/o/",
            ],
        ),
        named("M", &["apps/big/src/m/"]),
    ];
    want.extend((0..13).map(|i| named(&format!("S{i:02}"), &[&format!("s{i:02}/")])));
    rows.push((
        "a large declared app beside small undeclared folders with subfolders: the app is split, the folders are not",
        big,
        want,
    ));

    // A flat repository: forty one-file folders join one part, 20 more stay.
    let mut flat = many(40, &|i| code(&format!("d{i:02}"), 1));
    flat.extend(many(20, &|i| code(&format!("e{i:02}"), 3)));
    let mut want = vec![named(
        "40 small folders",
        &(0..40)
            .map(|i| format!("d{i:02}/"))
            .collect::<Vec<_>>()
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    )];
    want.extend((0..20).map(|i| named(&format!("E{i:02}"), &[&format!("e{i:02}/")])));
    rows.push((
        "a flat repository: one-file folders are gathered above the target",
        flat,
        want,
    ));

    // Sixty folders of two files or more: the smallest are gathered until the count is 28.
    let sixty = many(60, &|i| code(&format!("d{i:02}"), 2 + i / 20));
    let mut want = vec![named(
        "33 small folders",
        &(0..33)
            .map(|i| format!("d{i:02}/"))
            .collect::<Vec<_>>()
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    )];
    want.extend((33..60).map(|i| named(&format!("D{i:02}"), &[&format!("d{i:02}/")])));
    rows.push((
        "sixty folders: the smallest 33 join one part, so the ceiling holds",
        sixty,
        want,
    ));

    // 45 workspace members under one parent: the two smallest siblings merge into a part named after the parent, then pairs.
    let mut members = many(45, &|i| code(&format!("packages/p{i:02}"), 2));
    members.extend(many(45, &|i| vec![manifest(&format!("packages/p{i:02}"))]));
    members.push((
        "pnpm-workspace.yaml".into(),
        "packages:\n  - 'packages/*'\n",
    ));
    let mut want = vec![named(
        "Packages",
        &(0..18)
            .map(|i| format!("packages/p{i:02}/"))
            .collect::<Vec<_>>()
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    )];
    want.extend((18..45).map(|i| named(&format!("P{i:02}"), &[&format!("packages/p{i:02}/")])));
    rows.push((
        "45 members under one parent merge into a part named after it",
        members,
        want,
    ));

    // 45 members at the root: siblings at the root merge into "N top-level parts".
    let mut crates = many(45, &|i| code(&format!("c{i:02}"), 2));
    crates.extend(many(45, &|i| {
        vec![(
            format!("c{i:02}/Cargo.toml"),
            Box::leak(
                format!(
                    "[package]\nname = \"c{i:02}\"\nversion = \"0.1.0\"\n[lib]\npath = \"f0.ts\"\n"
                )
                .into_boxed_str(),
            ),
        )]
    }));
    crates.push(("Cargo.toml".into(), "[workspace]\nmembers = [\"c*\"]\n"));
    let mut want = vec![named(
        "18 top-level parts",
        &(0..18)
            .map(|i| format!("c{i:02}/"))
            .collect::<Vec<_>>()
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    )];
    want.extend((18..45).map(|i| named(&format!("C{i:02}"), &[&format!("c{i:02}/")])));
    rows.push((
        "45 members at the root merge into top-level parts",
        crates,
        want,
    ));

    // An unticked copy candidate never splits and does not count toward the target: with it counted the target would be met.
    let mut copy = many(13, &|i| code(&format!("t{i:02}"), 2));
    copy.extend(files(&[
        code("big/x", 3),
        code("big/y", 3),
        code("old-copy/x", 3),
        code("old-copy/y", 3),
    ]));
    let mut want: Vec<_> = (0..13)
        .map(|i| named(&format!("T{i:02}"), &[&format!("t{i:02}/")]))
        .collect();
    want.extend([
        named("X", &["big/x/"]),
        named("Y", &["big/y/"]),
        named("Old Copy", &["old-copy/"]),
    ]);
    want.sort_by(|a, b| a.1.cmp(&b.1));
    rows.push((
        "an unticked copy is never split and is not counted toward the target",
        copy,
        want,
    ));

    // A wrapper chain: everything in src/main/java/com/acme/, in two folders.
    let chain = files(&[
        code("src/main/java/com/acme/api", 2),
        code("src/main/java/com/acme/db", 2),
    ]);
    rows.push((
        "a wrapper chain is stepped through to split by its folders",
        chain,
        vec![
            named("Api", &["src/main/java/com/acme/api/"]),
            named("Db", &["src/main/java/com/acme/db/"]),
        ],
    ));
    rows.push((
        "a wrapper chain with one folder of code is one part, named after src/",
        files(&[code("src/main/java/com/acme", 3)]),
        vec![named("Src", &["src/"])],
    ));

    // Small repositories.
    rows.push((
        "one code file at the root",
        vec![("main.go".into(), "package main\n")],
        vec![named("Root files", &["*.go"])],
    ));
    rows.push((
        "root files of two languages, and a nested file of the same extension stays with its folder",
        vec![
            ("a.go".into(), "package a\n"),
            ("a_test.go".into(), "package a\n"),
            ("run.sh".into(), "x\n"),
            ("cmd/b.go".into(), "package b\n"),
        ],
        vec![
            named("Root files", &["*.go", "*.sh"]),
            named("Cmd", &["cmd/"]),
        ],
    ));
    rows.push((
        "one code file in a nested folder",
        vec![("a/b/c.ts".into(), "x\n")],
        vec![named("A", &["a/"])],
    ));
    rows.push((
        "a tests-only repository",
        vec![
            ("tests/a.test.ts".into(), "x\n"),
            ("tests/b.test.ts".into(), "x\n"),
        ],
        vec![named("Tests", &["tests/"])],
    ));
    rows.push((
        "docs/ and examples/ with code beside a library are placed off, as before",
        vec![
            ("lib/a.ts".into(), "x\n"),
            ("lib/b.ts".into(), "x\n"),
            ("docs/x.ts".into(), "x\n"),
            ("examples/e.ts".into(), "x\n"),
        ],
        vec![named("Lib", &["lib/"])],
    ));
    rows.push((
        "all the code in folders named like tooling or examples: they are parts, split by size",
        files(&[
            code("scripts", 1),
            code("scripts/gen", 2),
            code("scripts/lint", 3),
            code("docs", 1),
            vec![("README.md".to_string(), "x\n")],
        ]),
        vec![
            named("Docs", &["docs/"]),
            named("Scripts", &["scripts/f0.ts"]),
            named("Gen", &["scripts/gen/"]),
            named("Lint", &["scripts/lint/"]),
        ],
    ));
    rows.push((
        "scripts stay off beside a kept copy",
        files(&[code("deps", 2), code("scripts", 2)]),
        vec![named("Deps", &["deps/"])],
    ));
    rows.push((
        "and beside an unticked copy that holds a declared program",
        files(&[go("deps/x", 1, "main"), code("scripts", 2)]),
        vec![named("Deps", &["deps/"])],
    ));
    rows.push((
        "tooling folders beside tests only are parts, so the map holds the code the tests are of",
        files(&[code("tests", 2), code("tools", 2)]),
        vec![named("Tests", &["tests/"]), named("Tools", &["tools/"])],
    ));
    rows.push((
        "a kept copy under scripts leaves the rest of scripts off",
        files(&[code("scripts/a", 3), code("scripts/old-copy", 3)]),
        vec![named("Old Copy", &["scripts/old-copy/"])],
    ));
    rows.push((
        "a tooling folder that holds a declared program: the program is a part and the folder's leftover code is off, never a new part",
        files(&[
            go("scripts/gen", 1, "main"),
            go("scripts", 2, "util"),
            go("lib", 2, "lib"),
        ]),
        vec![
            named("Lib", &["lib/"]),
            named("Gen", &["scripts/gen/"]),
        ],
    ));
    rows.push((
        "a workspace member with a manifest and no code, one with only tests: no part without code, no test file lost",
        {
            let mut tree = files(&[code("packages/a", 2), code("lib", 2)]);
            tree.extend([
                manifest("packages/a"),
                manifest("packages/docs"),
                manifest("packages/t"),
                ("packages/docs/readme.md".to_string(), "x\n"),
                ("packages/t/a.test.ts".to_string(), "x\n"),
                (
                    "pnpm-workspace.yaml".to_string(),
                    "packages:\n  - 'packages/*'\n",
                ),
            ]);
            tree
        },
        vec![
            named("Lib", &["lib/"]),
            named("A", &["packages/a/"]),
            named("Packages", &["packages/docs/", "packages/t/"]),
        ],
    ));
    rows.push((
        "folders named like the fixed-name parts keep ids apart",
        {
            let mut tree = go("", 2, "main");
            tree.extend(go("root-files", 3, "x"));
            tree.extend(go("small-folders", 3, "y"));
            tree.extend(many(14, &|i| code(&format!("one{i:02}"), 1)));
            tree
        },
        {
            let mut want = vec![
                named("Root files", &["*.go"]),
                named("Root Files", &["root-files/"]),
                named("Small Folders", &["small-folders/"]),
                named(
                    "14 small folders",
                    &(0..14)
                        .map(|i| format!("one{i:02}/"))
                        .collect::<Vec<_>>()
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>(),
                ),
            ];
            want.sort_by(|a, b| a.1.cmp(&b.1));
            want
        },
    ));
    rows.push((
        "a nested ticked copy is out of play: its code is no part's",
        {
            let mut tree = files(&[code("src/a", 3), code("src/b", 3), code("src/vendor", 2)]);
            tree.push(("package.json".to_string(), "{}\n"));
            tree
        },
        vec![named("A", &["src/a/"]), named("B", &["src/b/"])],
    ));
    rows.push((
        "a nested unticked copy is a part of its own that never splits, and its files are no other part's",
        files(&[
            code("src/a", 3),
            code("src/b", 3),
            code("src/old-copy/x", 2),
            code("src/old-copy/y", 2),
        ]),
        vec![
            named("A", &["src/a/"]),
            named("B", &["src/b/"]),
            named("Old Copy", &["src/old-copy/"]),
        ],
    ));
    rows.push((
        "a copy inside a copy: the outermost is the one part",
        files(&[
            code("src/a", 2),
            code("src/old-copy/x", 4),
            code("src/old-copy/snapshot", 4),
        ]),
        vec![
            named("Src", &["src/a/"]),
            named("Old Copy", &["src/old-copy/"]),
        ],
    ));
    rows.push((
        "a folder named like a copy that holds no code is no part of its own",
        files(&[
            code("src/a", 2),
            code("src/b", 2),
            vec![("src/reference/notes.md".to_string(), "x\n")],
        ]),
        vec![
            named("A", &["src/a/"]),
            named("B", &["src/b/", "src/reference/"]),
        ],
    ));
    rows.push((
        "a copy in a folder placed off by name is kept",
        files(&[code("docs/a", 4), code("docs/old-copy", 4), code("lib", 2)]),
        vec![
            named("Old Copy", &["docs/old-copy/"]),
            named("Lib", &["lib/"]),
        ],
    ));
    rows.push((
        "a hidden folder of code beside a part",
        vec![(".tools/x.ts".into(), "x\n"), ("lib/a.ts".into(), "x\n")],
        vec![named("Lib", &["lib/"])],
    ));
    rows.push((
        "a newly recognised language gives parts",
        vec![("lib/a.ex".into(), "x\n"), ("lib/b.exs".into(), "x\n")],
        vec![named("Lib", &["lib/"])],
    ));
    rows.push((
        ".mts and .cts are code",
        vec![("src/a.mts".into(), "x\n"), ("src/b.cts".into(), "x\n")],
        vec![named("Src", &["src/"])],
    ));
    rows.push((
        "an example folder below the top level is one part, however many folders it holds",
        files(&[
            code("src", 1),
            code("src/lib", 3),
            code("src/example/a", 2),
            code("src/example/b", 2),
        ]),
        vec![
            named("Example", &["src/example/"]),
            named("Src", &["src/f0.ts"]),
            named("Lib", &["src/lib/"]),
        ],
    ));
    rows.push((
        "what is left when only an example folder's code stays is one part too, whatever the name's case",
        files(&[
            code("src/lib", 5),
            code("src/Demos/a", 2),
            code("src/Demos/b", 2),
        ]),
        vec![
            named("Demos", &["src/Demos/"]),
            named("Lib", &["src/lib/"]),
        ],
    ));
    let mut spring = files(&[
        code("src/main/java/com/example/demo/data", 2),
        code("src/main/java/com/example/demo/web", 3),
        code("src/com/sample/a", 2),
        code("src/com/sample/b", 2),
    ]);
    spring.push(("src/test/java/com/example/demo/DemoTest.java".into(), "x\n"));
    rows.push((
        "the names of a package are no example folder: Spring's starter app, and a package with no java/ above it",
        spring,
        vec![
            named("A", &["src/com/sample/a/"]),
            named("B", &["src/com/sample/b/"]),
            named("Data", &["src/main/java/com/example/demo/data/"]),
            named("Web", &["src/main/java/com/example/demo/web/"]),
            named("Test", &["src/test/"]),
        ],
    ));
    rows.push((
        "a Spring repository of several modules: each module's packages are parts, though all sit in com.example.demo",
        many(2, &|i| {
            let module = format!("services/{}", ["orders", "users"][i]);
            files(&[
                code(&format!("{module}/src/main/java/com/example/demo/data"), 2),
                code(&format!("{module}/src/main/java/com/example/demo/web"), 3),
                code(&format!("{module}/src/test/java/com/example/demo"), 1),
            ])
        }),
        vec![
            named("Data", &["services/orders/src/main/java/com/example/demo/data/"]),
            named("Web", &["services/orders/src/main/java/com/example/demo/web/"]),
            named("Test", &["services/orders/src/test/"]),
            named("Data", &["services/users/src/main/java/com/example/demo/data/"]),
            named("Web", &["services/users/src/main/java/com/example/demo/web/"]),
            named("Test", &["services/users/src/test/"]),
        ],
    ));
    // Each row's package folder names one guard of the rule, so dropping any one of them fails here.
    for package in [
        "src/main/java/dev/example",
        "src/main/kotlin/io/demo",
        "src/main/scala/example",
        "src/main/groovy/samples",
        "src/com/sample",
        "src/org/demo",
    ] {
        let [a, b] = ["a", "b"].map(|part| format!("app/{package}/{part}/"));
        rows.push((
            "a package's names are no example folder, whatever the language's source root",
            files(&[
                code(a.trim_end_matches('/'), 2),
                code(b.trim_end_matches('/'), 2),
                code("app/lib", 2),
            ]),
            vec![
                named("Lib", &["app/lib/"]),
                named("A", &[&a]),
                named("B", &[&b]),
            ],
        ));
    }
    rows.push((
        "an example folder beside a language's folder is one, with no src/ above it",
        files(&[
            code("sdks/java/examples/a", 2),
            code("sdks/java/examples/b", 2),
            code("sdks/java/lib", 5),
        ]),
        vec![
            named("Examples", &["sdks/java/examples/"]),
            named("Lib", &["sdks/java/lib/"]),
        ],
    ));
    rows.push((
        "a top-level folder of examples that is all the code there is splits as any other",
        files(&[
            code("examples/a/x", 2),
            code("examples/a/y", 2),
            code("examples/b", 2),
        ]),
        vec![
            named("X", &["examples/a/x/"]),
            named("Y", &["examples/a/y/"]),
            named("B", &["examples/b/"]),
        ],
    ));
    rows.push((
        "a repository whose code all sits in an example folder is still split",
        files(&[code("src/demos/a", 2), code("src/demos/b", 3)]),
        vec![named("A", &["src/demos/a/"]), named("B", &["src/demos/b/"])],
    ));
    rows.push((
        "each .NET project under src/ is a part, however small and whatever its extension's case, and src/ keeps the rest",
        files(&[
            code("src/Api", 1),
            code("src/Bus", 1),
            code("src/Jobs", 1),
            code("src/Old", 1),
            code("src/Shared", 1),
            vec![
                project("src/Api/Api.csproj"),
                project("src/Bus/Bus.fsproj"),
                project("src/Jobs/Jobs.vbproj"),
                project("src/Old/OLD.CSPROJ"),
            ],
        ]),
        vec![
            named("Api", &["src/Api/"]),
            named("Bus", &["src/Bus/"]),
            named("Jobs", &["src/Jobs/"]),
            named("Old", &["src/Old/"]),
            named("Src", &["src/Shared/"]),
        ],
    ));
    rows.push((
        "of .NET projects inside one another the innermost is the part, and the outer ones' own code joins src/; one of tests alone takes nothing",
        files(&[
            code("src/App", 1),
            code("src/App/Plugins", 1),
            code("src/App/Plugins/Mail", 1),
            code("src/Bus", 1),
            code("src/Bus/tests", 1),
            vec![
                project("src/App/App.csproj"),
                project("src/App/Plugins/Plugins.csproj"),
                project("src/App/Plugins/Mail/Mail.csproj"),
                project("src/Bus/Bus.csproj"),
                project("src/Bus/tests/Bus.Tests.csproj"),
            ],
        ]),
        vec![
            named(
                "Src",
                &[
                    "src/App/App.csproj",
                    "src/App/Plugins/Plugins.csproj",
                    "src/App/Plugins/f0.ts",
                    "src/App/f0.ts",
                ],
            ),
            named("Mail", &["src/App/Plugins/Mail/"]),
            named("Bus", &["src/Bus/"]),
        ],
    ));
    rows.push((
        "a .NET project under a top-level folder of samples, whatever the name's case, declares nothing",
        files(&[
            code("lib/Core", 2),
            code("Samples/Shop", 2),
            vec![
                project("lib/Core/Core.csproj"),
                project("Samples/Shop/Shop.csproj"),
            ],
        ]),
        vec![named("Core", &["lib/Core/"])],
    ));
    rows.push((
        "a vendored folder below the top level is still ignored beside .NET projects, a project in it included",
        files(&[
            code("src/Api", 1),
            code("src/Bus", 1),
            code("src/vendor/Json", 1),
            code("src/vendor/Yaml", 1),
            vec![
                project("src/Api/Api.csproj"),
                project("src/Bus/Bus.csproj"),
                project("src/vendor/Json/Json.csproj"),
            ],
        ]),
        vec![
            named("Api", &["src/Api/"]),
            named("Bus", &["src/Bus/"]),
        ],
    ));
    rows.push((
        "a folder of F# and Visual Basic projects that no code outside it names is no suspected copy",
        files(&[
            code("src/Api", 1),
            code("src/Bus", 1),
            code("web", 2),
            vec![
                manifest("web"),
                project("src/Api/Api.fsproj"),
                project("src/Bus/Bus.vbproj"),
            ],
        ]),
        vec![
            named("Api", &["src/Api/"]),
            named("Bus", &["src/Bus/"]),
            named("Web", &["web/"]),
        ],
    ));
    rows.push((
        "an unrecognised extension at the root and in a folder gives no part",
        vec![("main.xyz".into(), "x\n"), ("lib/a.xyz".into(), "x\n")],
        vec![],
    ));
    let mut wrong = Vec::new();
    for (name, tree, want) in rows {
        let (scan, broken) = proposed(name, &tree);
        wrong.extend(broken);
        let got = cut(&scan);
        if got != want {
            wrong.push(format!("{name}:\n  got  {got:?}\n  want {want:?}"));
        }
        if scan.unrecognised.is_empty() != !want.is_empty() {
            wrong.push(format!("{name}: unrecognised {:?}", scan.unrecognised));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_count_in_a_gathered_parts_name_follows_its_folders_while_the_name_is_the_scans() {
    /// The name, the paths before and after, and the new name.
    type Case = (
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
        Option<&'static str>,
    );
    let cases: [Case; 5] = [
        (
            "2 small folders",
            &["a/", "b/x/", "b/f.ts"],
            &["a/"],
            Some("1 small folder"),
        ),
        (
            "1 small folder",
            &["a/"],
            &["a/", "*.go", "b/"],
            Some("2 small folders"),
        ),
        ("2 top-level parts", &["a/", "b/"], &["b/", "a/"], None),
        ("2 small folders", &["a/", "b/"], &["*.go"], None),
        ("9 small folders", &["a/", "b/"], &["a/"], None),
    ];
    for (name, before, after, want) in cases {
        let paths = |list: &'static [&'static str]| list.iter().copied();
        let got = system_map::recounted(name, paths(before), paths(after));
        assert_eq!(got.as_deref(), want, "{name}: {after:?}");
    }
}

#[test]
fn a_nested_copy_counts_toward_the_ceiling_and_the_ceiling_still_holds() {
    // `src/` holds four fifths of the code, so its folders are asked about; 45 small folders beside it pass the ceiling.
    let mut tree = files(&[
        code("src/a", 100),
        code("src/b", 100),
        code("src/old-copy", 60),
    ]);
    tree.extend(
        (0..45)
            .flat_map(|i| code(&format!("t{i:02}"), 2))
            .collect::<Vec<_>>(),
    );
    tree.extend(code("src/c", 100));
    let (scan, problems) = proposed("a nested copy at the ceiling", &tree);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        scan.ignore_candidates
            .iter()
            .any(|c| c.path == "src/old-copy/" && !c.ticked),
        "{:?}",
        scan.ignore_candidates
    );
    let parts = cut(&scan);
    assert!(parts.len() <= 28, "{} parts", parts.len());
    assert!(
        parts
            .iter()
            .any(|(_, paths)| paths.iter().any(|p| p == "src/old-copy/")),
        "{parts:?}"
    );
}

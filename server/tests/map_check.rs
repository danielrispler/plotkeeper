//! `plotkeeper map check` as it runs in a repository, in CI or at the prompt (spec #753, "Keep it current"): what `system-map check`
//! prints, compared with that binary's own output, and exit 0 on a pass, 1 on a fail and 2 on an error.

mod isolated_home;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use studio_test_support::{git, repo};

const MAP: &str = r#"{
  "version": 2,
  "parts": [
    { "id": "alpha", "name": "Alpha", "caption": "First", "purpose": "The first part.", "holds": [], "tier": "core", "paths": ["alpha/"] }
  ],
  "actors": [],
  "links": [],
  "ignored": ["system-map.json"],
  "laws": []
}"#;

/// A repository tracking `alpha/a.rs`, `extra` when given, and the map.
fn project(extra: Option<&str>) -> (tempfile::TempDir, String) {
    let (dir, root) = repo();
    std::fs::create_dir_all(dir.path().join("alpha")).unwrap();
    std::fs::write(dir.path().join("alpha/a.rs"), "x\n").unwrap();
    std::fs::write(dir.path().join("system-map.json"), MAP).unwrap();
    if let Some(extra) = extra {
        std::fs::write(dir.path().join(extra), "x\n").unwrap();
    }
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "Files"]);
    (dir, root)
}

fn plotkeeper(args: &[&str]) -> Output {
    run(env!("CARGO_BIN_EXE_plotkeeper").as_ref(), args, &[])
}

/// `plotkeeper` started in `folder`, for a command that finds the repository from its folder.
fn plotkeeper_in(folder: &Path, args: &[&str]) -> Output {
    run_in(
        Some(folder),
        env!("CARGO_BIN_EXE_plotkeeper").as_ref(),
        args,
        &[],
    )
}

/// `system-map`, the checker's own binary, which a workspace build (`npm run check`'s `cargo nextest run --workspace`) puts beside
/// `plotkeeper`.
fn system_map(args: &[&str]) -> Output {
    system_map_with(args, &[])
}

fn system_map_with(args: &[&str], env: &[(&str, &str)]) -> Output {
    let binary = Path::new(env!("CARGO_BIN_EXE_plotkeeper")).with_file_name("system-map");
    assert!(
        binary.exists(),
        "{} is not built: run this test in a workspace build, `cargo nextest run --workspace`",
        binary.display()
    );
    run(&binary, args, env)
}

fn run(binary: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    run_in(None, binary, args, env)
}

fn run_in(folder: Option<&Path>, binary: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let home = tempfile::tempdir().unwrap();
    let mut command = Command::new(binary);
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    command
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_EVENT_NAME")
        .env_remove("GITHUB_BASE_REF")
        .env_remove("GITHUB_STEP_SUMMARY")
        .envs(env.iter().copied())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("PATH", "/usr/bin:/bin")
        .args(args)
        .output()
        .unwrap()
}

/// A repository tracking `alpha/a.rs`, and no map.
fn repo_with_alpha() -> (tempfile::TempDir, String) {
    let (dir, root) = repo();
    std::fs::create_dir_all(dir.path().join("alpha")).unwrap();
    std::fs::write(dir.path().join("alpha/a.rs"), "x\n").unwrap();
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "Files"]);
    (dir, root)
}

/// [`repo_with_alpha`] with `MAP` in its Git folder: the Personal map (#1743).
fn personal_project() -> (tempfile::TempDir, String) {
    let (dir, root) = repo_with_alpha();
    let folder = dir.path().join(".git/plotkeeper");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("system-map.json"), MAP).unwrap();
    (dir, root)
}

/// [`repo_with_alpha`] with `MAP` at its root, untracked: the map a checkout keeps out of Git.
fn root_project() -> (tempfile::TempDir, String) {
    let (dir, root) = repo_with_alpha();
    fs::write(dir.path().join("system-map.json"), MAP).unwrap();
    (dir, root)
}

#[cfg_attr(
    windows,
    ignore = "it looks for `system-map` without `.exe`, and runs git in a verbatim folder, until #939 and #947"
)]
#[test]
fn map_check_reads_a_personal_map_as_the_same_map_at_the_root_does() {
    let (_root_dir, root_repo) = root_project();
    let (dir, main) = personal_project();
    let at_root = system_map(&["check", "--root", &root_repo]);
    assert_eq!(at_root.status.code(), Some(0), "{at_root:?}");
    let parent = tempfile::tempdir().unwrap();
    let linked = parent.path().join("linked");
    git(
        dir.path(),
        &[
            "worktree",
            "add",
            "-q",
            linked.to_str().unwrap(),
            "-b",
            "linked",
        ],
    );
    let linked = linked.canonicalize().unwrap().display().to_string();
    let cases = [
        (
            "the main checkout",
            plotkeeper(&["map", "check", "--root", &main]),
        ),
        (
            "a linked worktree",
            plotkeeper(&["map", "check", "--root", &linked]),
        ),
        (
            "a linked worktree's folder",
            plotkeeper_in(Path::new(&linked), &["map", "check"]),
        ),
    ];
    for (name, ours) in cases {
        assert_eq!(
            ours.status.code(),
            at_root.status.code(),
            "{name}: {ours:?}"
        );
        assert_eq!(ours.stdout, at_root.stdout, "{name}");
        // Beside what the checker says, it names the file it read.
        let said = String::from_utf8(ours.stderr).unwrap();
        let (read, rest) = said.split_once('\n').unwrap_or_default();
        assert!(
            read.ends_with(".git/plotkeeper/system-map.json"),
            "{name}: {said}"
        );
        assert_eq!(rest.as_bytes(), at_root.stderr, "{name}");
    }
}

#[test]
fn map_check_reads_the_map_the_user_chose() {
    use studio_server::personal_map::{Which, map_show};
    isolated_home::set();
    let gone = MAP.replace("alpha/\"]", "gone/\"]");
    // (the map chosen, where the team's is, whether the Personal map is the one read)
    for (which, team, personal) in [
        (None, "here", true),
        (Some(Which::Mine), "here", true),
        (Some(Which::Team), "here", false),
        (Some(Which::Team), "nowhere", true),
        (Some(Which::Team), "on the default branch alone", true),
    ] {
        let row = format!("{which:?}, a team's map: {team}");
        let team = team != "nowhere";
        let left = row.ends_with("alone");
        let (dir, root) = personal_project();
        if team {
            fs::write(dir.path().join("system-map.json"), MAP).unwrap();
            git(dir.path(), &["add", "system-map.json"]);
            git(dir.path(), &["commit", "-qm", "map"]);
        }
        if left {
            git(dir.path(), &["checkout", "-q", "--detach", "HEAD~1"]);
        }
        if let Some(which) = which {
            map_show(&root, which).unwrap();
        }
        // The one that is not to be read fails the check.
        let mine = dir.path().join(".git/plotkeeper/system-map.json");
        let other = if personal {
            dir.path().join("system-map.json")
        } else {
            mine
        };
        if other.exists() {
            fs::write(other, &gone).unwrap();
        }
        let ran = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
            .args(["map", "check"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert_eq!(ran.status.code(), Some(0), "{row}: {ran:?}");
        let said = String::from_utf8(ran.stderr).unwrap();
        let named = said
            .replace('\\', "/")
            .contains(".git/plotkeeper/system-map.json");
        assert_eq!(named, personal, "{row}: {said}");
    }
}

#[cfg_attr(
    windows,
    ignore = "it looks for `system-map` without `.exe`, and runs git in a verbatim folder, until #939 and #947"
)]
#[test]
fn commit_and_base_never_read_the_personal_map() {
    let (_dir, root) = personal_project();
    for args in [["--commit", "HEAD"], ["--base", "HEAD"]] {
        let args: Vec<&str> = ["check", "--root", &root].into_iter().chain(args).collect();
        let ours = plotkeeper(&[["map"].as_slice(), &args].concat());
        let theirs = system_map(&args);
        assert_eq!(ours.status.code(), theirs.status.code(), "{args:?}");
        assert_eq!(ours.stdout, theirs.stdout, "{args:?}");
        assert_eq!(ours.stderr, theirs.stderr, "{args:?}");
    }
}

#[cfg_attr(
    windows,
    ignore = "it looks for `system-map` without `.exe`, and runs git in a verbatim folder, until #939 and #947"
)]
#[test]
fn map_flag_checks_a_map_file_outside_the_repository_against_its_files() {
    let (_root_dir, root_repo) = root_project();
    let (_dir, root) = repo_with_alpha();
    let outside = tempfile::tempdir().unwrap();
    let map = outside.path().join("map.json");
    fs::write(&map, MAP).unwrap();
    let map = map.to_str().unwrap();
    let at_root = system_map(&["check", "--root", &root_repo]);
    for ours in [
        system_map(&["check", "--root", &root, "--map", map]),
        plotkeeper(&["map", "check", "--root", &root, "--map", map]),
    ] {
        assert_eq!(ours.status.code(), at_root.status.code(), "{ours:?}");
        assert_eq!(ours.stdout, at_root.stdout);
        assert_eq!(ours.stderr, at_root.stderr);
    }
    let missing = outside.path().join("gone.json");
    let missing = missing.to_str().unwrap();
    let out = plotkeeper(&["map", "check", "--root", &root, "--map", missing]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(missing),
        "{out:?}"
    );
}

#[cfg_attr(
    windows,
    ignore = "it looks for `system-map` without `.exe`, and runs git in a verbatim folder, until #939 and #947"
)]
#[test]
fn map_flag_with_commit_or_base_is_an_error() {
    let (_dir, root) = repo_with_alpha();
    for extra in [["--commit", "HEAD"], ["--base", "HEAD"]] {
        let args: Vec<&str> = ["check", "--root", &root, "--map", "map.json"]
            .into_iter()
            .chain(extra)
            .collect();
        for out in [
            plotkeeper(&[["map"].as_slice(), &args].concat()),
            system_map(&args),
        ] {
            assert_eq!(out.status.code(), Some(2), "{extra:?}: {out:?}");
            assert!(out.stdout.is_empty(), "{extra:?}: {out:?}");
            assert!(
                String::from_utf8_lossy(&out.stderr).contains("--map"),
                "{extra:?}: {out:?}"
            );
        }
    }
}

#[cfg_attr(
    windows,
    ignore = "it looks for `system-map` without `.exe`, and runs git in a verbatim folder, until #939 and #947"
)]
#[test]
fn map_check_prints_what_system_map_check_prints_with_its_exit_codes() {
    /// A case: its name, a stray file the map does not own, the arguments after `--root <repo>`, and the exit code.
    type Case = (
        &'static str,
        Option<&'static str>,
        &'static [&'static str],
        i32,
    );
    let cases: [Case; 4] = [
        ("a pass", None, &[], 0),
        ("a fail", Some("stray.txt"), &[], 1),
        ("JSON at a commit", None, &["--json", "--commit", "HEAD"], 0),
        ("an unknown argument", None, &["--bogus"], 2),
    ];
    for (name, extra, args, code) in cases {
        let (_dir, root) = project(extra);
        let args: Vec<&str> = ["check", "--root", &root]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        let ours = plotkeeper(&[["map"].as_slice(), &args].concat());
        let theirs = system_map(&args);
        assert_eq!(ours.status.code(), Some(code), "{name}: {ours:?}");
        assert_eq!(ours.status.code(), theirs.status.code(), "{name}");
        assert_eq!(
            String::from_utf8_lossy(&ours.stdout),
            String::from_utf8_lossy(&theirs.stdout),
            "{name}"
        );
        // An error names the program it came from.
        let said = |out: &Output, prog: &str| {
            String::from_utf8_lossy(&out.stderr).replace(&format!("{prog}: "), "<prog>: ")
        };
        assert_eq!(
            said(&ours, "plotkeeper map"),
            said(&theirs, "system-map"),
            "{name}"
        );
    }
}

#[test]
fn the_other_map_commands_stay_the_checkers() {
    let (_dir, root) = project(None);
    for command in ["touched", "imports", "bogus"] {
        let out = plotkeeper(&["map", command, "--root", &root]);
        assert_eq!(out.status.code(), Some(1), "{command}: {out:?}");
        assert!(
            String::from_utf8(out.stderr)
                .unwrap()
                .contains("unknown command"),
            "{command}"
        );
    }
}

#[cfg_attr(
    windows,
    ignore = "it looks for `system-map` without `.exe`, and runs git in a verbatim folder, until #939 and #947"
)]
#[test]
fn scan_prints_the_free_scan_as_text_or_json_and_exits_zero() {
    let (_dir, root) = project(Some("README.md"));
    let text = plotkeeper(&["map", "scan", "--root", &root]);
    assert_eq!(text.status.code(), Some(0), "{text:?}");
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.starts_with("1 part\n  alpha: alpha/\n"), "{text}");
    let json = plotkeeper(&["map", "scan", "--json", "--root", &root]);
    assert_eq!(json.status.code(), Some(0), "{json:?}");
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["map"]["parts"][0]["paths"][0], "alpha/");
    // The tracked map is never loose: the check ignores it with no entry for it.
    assert_eq!(value["loose_files"], serde_json::json!(["README.md"]));
    // Each loose folder is placed by the rule, with its reason (#1092, "Placement").
    assert_eq!(
        value["placements"],
        serde_json::json!([{
            "folder": "",
            "files": ["README.md"],
            "place": "off",
            "reason": "Config files at the root",
            "holds_parts": true,
            "copy": false,
        }])
    );
    // With parts, nothing is named as not recognised; with none, both outputs name it (#1403, "No part").
    assert_eq!(value["unrecognised"], serde_json::json!([]));
    assert!(!text.contains("not recognised"), "{text}");
    let (dir, root) = studio_test_support::repo();
    std::fs::create_dir(dir.path().join("lib")).unwrap();
    for file in ["lib/a.xyz", "lib/b.xyz", "main.xyz"] {
        std::fs::write(dir.path().join(file), "x\n").unwrap();
    }
    studio_test_support::git(dir.path(), &["add", "-A"]);
    let text = String::from_utf8(plotkeeper(&["map", "scan", "--root", &root]).stdout).unwrap();
    assert!(
        text.ends_with("\nnot recognised: lib/ (2 .xyz), the root (1 .xyz)\n"),
        "{text}"
    );
    let json = plotkeeper(&["map", "scan", "--json", "--root", &root]);
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(
        value["unrecognised"],
        serde_json::json!([
            { "folder": "lib/", "extension": "xyz", "count": 2 },
            { "folder": "", "extension": "xyz", "count": 1 },
        ])
    );
}

/// A tag line for the law `id`, the marker spliced in so that no line of this file is itself a tag line.
fn tag(id: &str) -> String {
    format!("// @{}: {id}\n", "law")
}

fn base_map() -> serde_json::Value {
    let part = |id: &str| serde_json::json!({ "id": id, "name": id, "caption": id, "purpose": "A part.", "holds": [], "tier": "core", "paths": [format!("{id}/")] });
    serde_json::json!({
        "version": 2,
        "extractors": ["typescript-imports"],
        "parts": [part("alpha"), part("beta"), part("gamma")],
        "actors": [],
        "links": [{ "id": "alpha-beta", "from": "alpha", "to": "beta", "kind": "import" }],
        "ignored": ["tests/", "system-map.json"],
        "laws": [{ "id": "stay-true", "on": "alpha", "backing": "check", "text": "It stays true." }]
    })
}

fn edit_map(dir: &Path, edit: impl FnOnce(&mut serde_json::Value)) {
    let file = dir.join("system-map.json");
    let mut map: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    edit(&mut map);
    std::fs::write(file, map.to_string()).unwrap();
}

fn write(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The base commit: `alpha/a.ts` imports `beta/b.ts` through the link, `alpha/x.ts` and `gamma/g.ts` import nothing, and
/// the law `stay-true` is backed by a tagged test.
fn loosening_base() -> (tempfile::TempDir, String) {
    let (dir, root) = repo();
    let d = dir.path();
    write(d, "alpha/a.ts", "import '../beta/b.ts';\n");
    write(d, "alpha/x.ts", "export const x = 1;\n");
    write(d, "beta/b.ts", "export const b = 1;\n");
    write(d, "gamma/g.ts", "export const g = 1;\n");
    write(
        d,
        "tests/law.test.ts",
        &format!("{}test('it', () => {{}});\n", tag("stay-true")),
    );
    write(d, "system-map.json", &base_map().to_string());
    git(d, &["add", "-A"]);
    git(d, &["commit", "-q", "-m", "Base"]);
    (dir, root)
}

/// `law` backed by `trust` with its tag removed, as an edit of the head's files.
fn law_to_trust(d: &Path) {
    edit_map(d, |m| m["laws"][0]["backing"] = "trust".into());
    write(d, "tests/law.test.ts", "test('it', () => {});\n");
}

/// `alpha/x.ts` now imports `gamma/g.ts`, which the map has no link for.
fn x_imports_gamma(d: &Path) {
    write(d, "alpha/x.ts", "import '../gamma/g.ts';\n");
}

/// An undeclared import, and a head map that is JSON but does not parse: a field no map has.
fn unparsed_map(d: &Path) {
    x_imports_gamma(d);
    edit_map(d, |m| m["unknown"] = 1.into());
}

#[cfg_attr(
    windows,
    ignore = "it looks for `system-map` without `.exe`, and runs git in a verbatim folder, until #939 and #947"
)]
// @law: a-loosening-never-changes-the-check-s-exit-code
#[allow(clippy::too_many_lines, reason = "one table of every row")]
#[test]
fn a_map_change_that_clears_a_problem_against_the_base_is_noted_and_never_fails() {
    /// A case: its name, the head's change, whether it is committed, the arguments after `check --root <repo>`, whether it
    /// runs as GitHub Actions with a job summary, and the loosenings it reports.
    type Case = (
        &'static str,
        fn(&Path),
        bool,
        &'static [&'static str],
        bool,
        usize,
    );
    let cases: [Case; 14] = [
        (
            "a law moved to trust with its tag removed",
            law_to_trust,
            true,
            &["--base", "HEAD~1", "--commit", "HEAD"],
            false,
            1,
        ),
        (
            "a law removed with its tag removed",
            |d| {
                edit_map(d, |m| m["laws"] = serde_json::json!([]));
                write(d, "tests/law.test.ts", "test('it', () => {});\n");
            },
            true,
            &["--base", "HEAD~1", "--commit", "HEAD"],
            false,
            1,
        ),
        (
            "a new file in a new folder placed by a paths change",
            |d| {
                write(d, "delta/d.ts", "export const d = 1;\n");
                edit_map(d, |m| {
                    m["parts"][0]["paths"] = serde_json::json!(["alpha/", "delta/"]);
                });
            },
            true,
            &["--base", "HEAD~1", "--commit", "HEAD"],
            false,
            0,
        ),
        (
            "an existing file moved to another part's paths",
            |d| {
                x_imports_gamma(d);
                edit_map(d, |m| {
                    m["parts"][2]["paths"] = serde_json::json!(["gamma/", "alpha/x.ts"]);
                });
            },
            true,
            &["--base", "HEAD~1", "--commit", "HEAD"],
            false,
            1,
        ),
        (
            "a map change that clears nothing",
            |d| edit_map(d, |m| m["parts"][0]["purpose"] = "Another purpose.".into()),
            true,
            &["--base", "HEAD~1", "--commit", "HEAD"],
            false,
            0,
        ),
        (
            "a stale link removed with its import",
            |d| {
                write(d, "alpha/a.ts", "export const a = 1;\n");
                edit_map(d, |m| m["links"] = serde_json::json!([]));
            },
            true,
            &["--base", "HEAD~1", "--commit", "HEAD"],
            false,
            0,
        ),
        (
            "a new checked law with its tagged test",
            |d| {
                edit_map(d, |m| {
                    m["laws"].as_array_mut().unwrap().push(serde_json::json!(
                        { "id": "also-true", "on": "beta", "backing": "check", "text": "It also stays true." }
                    ));
                });
                write(
                    d,
                    "tests/also.test.ts",
                    &format!("{}test('also', () => {{}});\n", tag("also-true")),
                );
            },
            true,
            &["--base", "HEAD~1", "--commit", "HEAD"],
            false,
            0,
        ),
        (
            "a file added to ignored that hides an undeclared dependency",
            |d| {
                x_imports_gamma(d);
                edit_map(d, |m| {
                    m["ignored"]
                        .as_array_mut()
                        .unwrap()
                        .push("alpha/x.ts".into());
                });
            },
            true,
            &["--base", "HEAD~1", "--commit", "HEAD"],
            false,
            1,
        ),
        (
            "a new import in an existing file with a new link",
            |d| {
                x_imports_gamma(d);
                edit_map(d, |m| {
                    m["links"].as_array_mut().unwrap().push(serde_json::json!(
                        { "id": "alpha-gamma", "from": "alpha", "to": "gamma", "kind": "import" }
                    ));
                });
            },
            true,
            &["--base", "HEAD~1", "--commit", "HEAD"],
            false,
            1,
        ),
        (
            "a head map that does not parse",
            unparsed_map,
            true,
            &["--base", "HEAD~1", "--commit", "HEAD"],
            false,
            0,
        ),
        (
            "a working-tree map that does not parse",
            unparsed_map,
            false,
            &["--base", "HEAD"],
            false,
            0,
        ),
        (
            "uncommitted edits in the working tree",
            law_to_trust,
            false,
            &["--base", "HEAD"],
            false,
            1,
        ),
        (
            "a base that is not in the repository",
            law_to_trust,
            true,
            &["--base", "0123456789abcdef0123456789abcdef01234567"],
            false,
            0,
        ),
        (
            "GitHub Actions on a pull request, with a job summary",
            law_to_trust,
            true,
            &["--commit", "HEAD"],
            true,
            1,
        ),
    ];
    for (name, change, committed, args, actions, loosenings) in cases {
        let (dir, root) = loosening_base();
        change(dir.path());
        if committed {
            git(dir.path(), &["add", "-A"]);
            git(dir.path(), &["commit", "-q", "-m", "Head"]);
            // What `actions/checkout` with `fetch-depth: 0` leaves: the PR's target branch as a remote ref.
            git(
                dir.path(),
                &["update-ref", "refs/remotes/origin/main", "HEAD~1"],
            );
        }
        let args: Vec<&str> = ["check", "--root", &root]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        let summary = dir.path().join("summary.md");
        let summary_path = summary.to_str().unwrap();
        let env: Vec<(&str, &str)> = if actions {
            vec![
                ("GITHUB_ACTIONS", "true"),
                ("GITHUB_EVENT_NAME", "pull_request"),
                ("GITHUB_BASE_REF", "main"),
                ("GITHUB_STEP_SUMMARY", summary_path),
            ]
        } else {
            vec![]
        };
        let ours = run(
            env!("CARGO_BIN_EXE_plotkeeper").as_ref(),
            &[["map"].as_slice(), &args].concat(),
            &env,
        );
        let theirs = system_map_with(&args, &env);
        // A loosening never changes the exit code: every row here is a pass, but for a map that does not parse.
        let fails = name.contains("does not parse");
        assert_eq!(
            ours.status.code(),
            Some(i32::from(fails)),
            "{name}: {ours:?}"
        );
        assert_eq!(ours.status.code(), theirs.status.code(), "{name}");
        assert_eq!(ours.stdout, theirs.stdout, "{name}");
        assert_eq!(ours.stderr, theirs.stderr, "{name}");
        let stderr = String::from_utf8_lossy(&ours.stderr);
        let stdout = String::from_utf8_lossy(&ours.stdout);
        assert_eq!(
            stderr.matches("Loosening: ").count(),
            loosenings,
            "{name}: {stderr}"
        );
        assert_eq!(
            stderr.contains("Loosenings not checked: the base commit is not in this clone"),
            name.contains("not in the repository"),
            "{name}: {stderr}"
        );
        assert_eq!(
            stdout.matches("::warning title=Loosening::").count(),
            if actions { loosenings } else { 0 },
            "{name}: {stdout}"
        );
        assert_eq!(summary.exists(), actions, "{name}");
        if actions {
            let summary = std::fs::read_to_string(&summary).unwrap();
            assert!(
                summary.contains("## Loosenings") && summary.contains("stay-true"),
                "{name}: {summary}"
            );
        }
    }
}

#[cfg_attr(
    windows,
    ignore = "it looks for `system-map` without `.exe`, and runs git in a verbatim folder, until #939 and #947"
)]
#[test]
fn json_carries_the_loosenings_and_keeps_standard_output_whole_in_actions() {
    let (dir, root) = loosening_base();
    law_to_trust(dir.path());
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "Head"]);
    let out = system_map_with(
        &[
            "check", "--root", &root, "--json", "--base", "HEAD~1", "--commit", "HEAD",
        ],
        &[("GITHUB_ACTIONS", "true")],
    );
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        value["loosenings"].as_array().map(Vec::len),
        Some(1),
        "{value}"
    );
    assert!(value.get("loosenings_unchecked").is_none());
    let out = system_map(&["check", "--root", &root, "--json", "--base", "dead"]);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(value["loosenings_unchecked"].is_string(), "{value}");
    assert!(value.get("loosenings").is_none());
}

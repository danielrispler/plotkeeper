//! Background run refusals through the same entry points on every platform.

mod isolated_home;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
#[cfg(windows)]
use studio_server::switchboard::{Platform, Switchboard};
use studio_server::{back_a_law, map_draft, map_review, micro_worlds, runner};
use studio_test_support::{Behaviour, calls, fake, git, repo};

const BACK_LAW_LINE: &str = "Back a law needs Claude Code's OS sandbox, which native Windows doesn't have yet. Run plotkeeper inside WSL2 to use it.";

const NOT_IN_GIT_LINE: &str = "Back a law reads the map from the default branch, which has no system-map.json yet: use Share with the team in the map's ⋯ menu, then commit and push the map";

const LINE: &str = "Background runs need Claude Code's OS sandbox, which native Windows does not have. Inside WSL2 they can run as on Linux.";

const MAP: &str = r#"{
    "version": 2,
    "actors": [], "links": [], "ignored": [],
    "parts": [{"id":"app","name":"App","caption":"The app","purpose":"Runs the app.","tier":"core","paths":["src/"],"holds":[]}],
    "laws": [{"id":"one-app","on":"app","backing":"trust","text":"One app runs."}]
}"#;

fn config(root: &Path) -> runner::Config {
    runner::Config {
        runs: root.join("runs"),
        runs_supported: false,
        ..runner::Config::beside(&root.join("events.jsonl"))
    }
}

fn commit_map(repo: &Path, map: &str) -> String {
    fs::write(repo.join("system-map.json"), map).unwrap();
    git(repo, &["add", "system-map.json"]);
    git(repo, &["commit", "-qm", "Map"]);
    git(repo, &["rev-parse", "HEAD"])
}

fn changed_map() -> (tempfile::TempDir, String, String) {
    let (checkout, _) = repo();
    let project = git(checkout.path(), &["rev-parse", "--show-toplevel"]);
    commit_map(checkout.path(), MAP);
    git(checkout.path(), &["checkout", "-qb", "change"]);
    let head = commit_map(
        checkout.path(),
        &MAP.replace("Runs the app.", "Starts one app."),
    );
    (checkout, project, head)
}

fn reviews(
    root: &Path,
    runner: &Arc<runner::Runner>,
    gh: Option<PathBuf>,
) -> Arc<map_review::MapReviews> {
    map_review::MapReviews::new(
        map_review::Config {
            store: root.join("map-reviews"),
            gh,
            ratify: root.join("ratify.json"),
        },
        runner,
    )
}

#[derive(Clone, Copy, Debug)]
enum RunKind {
    BackLaw,
    MicroWorld,
    Review,
    FirstMap,
    UpdateMap,
    LawDraft,
    AcceptedMap,
}

fn check_accepted_map_refusal(root: &Path, runner: &Arc<runner::Runner>) {
    for merged in [false, true] {
        let (_repo, project) = repo();
        let main = studio_workbench::main_checkout(Path::new(&project)).unwrap();
        let mut config = map_draft::Config::in_data(root);
        fs::create_dir_all(&config.store).unwrap();
        let pending = studio_server::map::pending_file(&main).unwrap();
        let pending = config.store.join(pending.file_name().unwrap());
        fs::write(
            &pending,
            serde_json::json!({"number":7,"closed":!merged,"map":MAP}).to_string(),
        )
        .unwrap();
        config.gh = Some(fake(
            root,
            "gh-merged",
            &Behaviour {
                stdout: r#"{"state":"MERGED","mergedAt":"today"}"#.into(),
                ..Default::default()
            },
        ));
        let drafts = map_draft::MapDrafts::new(config, runner);
        if merged {
            commit_map(Path::new(&main), MAP);
            drafts.follow(&project, true);
            assert!(!pending.exists());
        } else {
            assert!(matches!(
                drafts.pending_write(&project, None).unwrap(),
                map_draft::Accepted::Written { .. }
            ));
        }
        assert_eq!(
            fs::read_to_string(Path::new(&main).join("system-map.json")).unwrap(),
            MAP
        );
        assert!(
            !root.join("law-drafts").exists(),
            "native Windows scheduled a fill"
        );
    }
}

// @law: runs-refuse-without-a-sandbox
// On native Windows `config` is plotkeeper's own (the file-tool switch on): Back a law refuses, and the four file-tool
// kinds start (`run_command.rs`, `launcher.rs` and `micro_worlds.rs` cover that), so they are not run here.
#[test]
fn each_kind_refuses_in_its_existing_state_without_creating_a_run() {
    let (_checkout, project, head) = changed_map();
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();

    for kind in [
        RunKind::BackLaw,
        RunKind::MicroWorld,
        RunKind::Review,
        RunKind::FirstMap,
        RunKind::UpdateMap,
        RunKind::LawDraft,
        RunKind::AcceptedMap,
    ] {
        if cfg!(windows) && !matches!(kind, RunKind::BackLaw) {
            continue;
        }
        let runner = runner::Runner::new(config(root));
        match kind {
            RunKind::AcceptedMap => check_accepted_map_refusal(root, &runner),
            RunKind::LawDraft => {
                let drafts = studio_server::law_draft::LawDrafts::new(root.into(), &runner);
                assert_eq!(drafts.start(&project, "app").unwrap_err(), LINE);
            }
            RunKind::BackLaw => {
                let laws = back_a_law::LawRuns::new(
                    runner.clone(),
                    back_a_law::Config::beside(&root.join("events.jsonl")),
                );
                let back_a_law::Started::Refused { line, prompt } =
                    laws.start(&project, "one-app").unwrap()
                else {
                    panic!("Back a law started");
                };
                assert_eq!(line, BACK_LAW_LINE);
                assert!(prompt.contains("One app runs."));
            }
            RunKind::MicroWorld => {
                let worlds = micro_worlds::MicroWorlds::new(
                    root.join("worlds"),
                    root.join("settings.json"),
                    &runner,
                );
                let result = worlds.explore(
                    &project,
                    micro_worlds::Topic {
                        key: "flow:app".into(),
                        name: "App".into(),
                        parts: vec!["app".into()],
                        paths: vec!["src/".into()],
                        text: "Runs the app.".into(),
                    },
                    &head,
                );
                assert!(!result.started);
                assert_eq!(result.line.as_deref(), Some(LINE));
                assert!(result.prompt.unwrap().contains("Runs the app."));
            }
            RunKind::Review => {
                let reviews = reviews(root, &runner, None);
                let view = reviews.request(&project, 7, &head).unwrap();
                assert_eq!(view.state, map_review::ReviewState::Failed);
                assert_eq!(view.line.as_deref(), Some(LINE));
                assert_eq!(reviews.view(&project, 7, &head), Some(view));
            }
            RunKind::FirstMap | RunKind::UpdateMap => {
                let drafts = map_draft::MapDrafts::new(map_draft::Config::in_data(root), &runner);
                let result = if matches!(kind, RunKind::FirstMap) {
                    drafts.start(&project, None, None)
                } else {
                    drafts.update_start(&project)
                };
                assert_eq!(result.unwrap_err(), LINE);
                assert!(drafts.view(&project).is_none());
            }
        }
        assert!(!root.join("runs").exists(), "{kind:?} created a run folder");
    }
}

// #1357: a map only in the checkout (a Personal map, or one not yet committed) has nothing on the default branch for the
// run's clone to read. Native Windows' sandbox refusal comes first, since tracking the map would not let the run start there.
#[test]
fn back_a_law_on_a_map_not_on_the_default_branch_refuses_with_a_line() {
    let (checkout, project) = repo();
    fs::write(checkout.path().join("system-map.json"), MAP).unwrap();
    let scratch = tempfile::tempdir().unwrap();
    for (supported, expected) in [(false, BACK_LAW_LINE), (true, NOT_IN_GIT_LINE)] {
        let runner = runner::Runner::new(runner::Config {
            runs_supported: supported,
            file_tool_runs: false,
            ..config(scratch.path())
        });
        let laws = back_a_law::LawRuns::new(
            runner.clone(),
            back_a_law::Config::beside(&scratch.path().join("events.jsonl")),
        );
        let started = laws.start(&project, "one-app").unwrap();
        let back_a_law::Started::Refused { line, prompt } = started else {
            panic!("Back a law started: {started:?}");
        };
        assert_eq!(line, expected, "supported: {supported}");
        assert!(prompt.contains("One app runs."), "{prompt}");
        assert!(
            !scratch.path().join("runs").exists(),
            "a run folder was made"
        );
    }
}

#[test]
fn update_map_scope_gives_the_reason_the_run_cannot_start() {
    let (checkout, project) = repo();
    commit_map(checkout.path(), MAP);
    let scratch = tempfile::tempdir().unwrap();
    for (supported, found, reason) in [
        (false, false, Some(LINE)),
        (true, false, Some("Claude Code was not found.")),
        (true, true, None),
    ] {
        let runner = runner::Runner::new(runner::Config {
            runs_supported: supported,
            file_tool_runs: false,
            ..config(scratch.path())
        });
        let drafts = map_draft::MapDrafts::new(map_draft::Config::in_data(scratch.path()), &runner);
        let scope = drafts
            .update_scope(&project, || {
                assert!(supported, "an unsupported runner must skip Claude lookup");
                found
            })
            .unwrap();
        let answer = serde_json::to_value(scope).unwrap();
        assert_eq!(
            answer.get("run_unavailable"),
            Some(&serde_json::json!(reason))
        );
    }
}

#[test]
fn an_automatic_review_skips_even_a_pr_by_the_signed_in_author() {
    // The project is "on", so nothing but the missing sandbox stops the review.
    isolated_home::set();
    let data = studio_hook::data_dir(&std::env::home_dir().unwrap());
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("settings.json"),
        r#"{ "prBriefs": { "auto": true } }"#,
    )
    .unwrap();
    let (_checkout, project, head) = changed_map();
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let gh = fake(
        root,
        "gh",
        &Behaviour {
            stdout: "daniel\n".into(),
            record: true,
            ..Behaviour::default()
        },
    );
    let runner = runner::Runner::new(runner::Config {
        file_tool_runs: false,
        ..config(root)
    });
    let reviews = reviews(root, &runner, Some(gh.clone()));

    reviews.brief_stored(&project, 7, &head);

    assert!(calls(&gh).is_empty());
    assert_eq!(
        reviews.view(&project, 7, &head).unwrap().state,
        map_review::ReviewState::Idle
    );
    assert!(!root.join("map-reviews").exists());
    assert!(!root.join("runs").exists());
}

#[test]
fn submitting_directly_still_refuses_and_removes_the_new_folder() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let runner = runner::Runner::new(config(root));
    let folder = root.join("runs/new/work");
    fs::create_dir_all(&folder).unwrap();

    let refusal = runner
        .submit(runner::Request {
            kind: runner::Kind::BackLaw,
            project: "project".into(),
            folder: folder.clone(),
            prompt: studio_understanding::Cleared::check("Back the law").unwrap(),
            limits: runner::Limits::of(runner::Kind::BackLaw),
            model: None,
            units: None,
            update: false,
            subject: None,
        })
        .unwrap_err();

    assert_eq!(refusal.line, BACK_LAW_LINE);
    assert_eq!(refusal.prompt, "Back the law");
    assert!(!folder.parent().unwrap().exists());
}

// Windows only: plotkeeper's own runner runs the file-tool kinds and no other.
#[cfg(windows)]
#[test]
fn native_windows_turns_the_file_tool_switch_on() {
    let config = runner::Config::beside(&std::env::temp_dir().join("events.jsonl"));
    assert!(config.file_tool_runs && !config.runs_supported);
}

// Windows only: verify the binary and platform selection of a native Windows build.
#[cfg(windows)]
#[test]
fn native_windows_selects_its_platform_and_the_launcher_refuses_without_arguments() {
    assert_eq!(Switchboard::here().platform, Platform::Windows);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_plotkeeper-run"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap().trim_end(),
        "usage: plotkeeper-run <run's folder>"
    );
}

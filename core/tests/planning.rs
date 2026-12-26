//! Seam 1 (spec #967, Testing Decisions) for planning and triage (#972): hook events through the core, and the
//! numstat the shell hands back for a turn's files, as `git diff --numstat` gives it. Which files a turn's trees hold
//! (Markdown, gitignored, a Bash edit) is the understanding crate's `turn_trees` test, on real repositories.

use crate::common;
use serde_json::{Value, json};
use studio_core::{Numstat, Output, Planning, RootDiff, Studio};

const SESSION: &str = "3c9e1a7b-5d2f-4e8a-9b6c-0f1d2e3a4b5c";
const ROOT: &str = "/w/repo";
const AT: u64 = 1_800_000_000_000;

/// An event of the session's own agent at `ms`.
fn line(name: &str, ms: u64, extra: Value) -> String {
    common::event(SESSION, name, ROOT, AT + ms, extra)
}

/// What the session did: Daniel's prompt, or its agent's `Skill` call.
#[derive(Clone, Copy)]
enum Did {
    Typed(&'static str),
    Skill(&'static str),
}

/// The lines of `did`, the `n`th thing the session did: a prompt is a turn of its own, with its `Stop`.
fn lines(n: u64, did: Did) -> Vec<String> {
    let (ms, prompt_id) = (n * 10_000, format!("p{n}"));
    match did {
        Did::Typed(prompt) => vec![
            line(
                "UserPromptSubmit",
                ms,
                json!({ "prompt": prompt, "prompt_id": prompt_id }),
            ),
            line("Stop", ms + 5_000, json!({ "prompt_id": prompt_id })),
        ],
        Did::Skill(skill) => vec![line(
            "PreToolUse",
            ms,
            json!({ "tool_name": "Skill", "tool_input": { "skill": skill }, "tool_use_id": format!("s{n}") }),
        )],
    }
}

/// The planning state after each step of a row.
type States = &'static [Option<Planning>];

fn planning(studio: &Studio) -> Option<Planning> {
    studio.session(SESSION).unwrap().work.planning
}

/// The session's planning state after each of `steps`, replayed in order.
fn states(steps: &[Did]) -> Vec<Option<Planning>> {
    let mut studio = Studio::default();
    let mut states = Vec::new();
    for (n, did) in steps.iter().enumerate() {
        for line in lines(n as u64 + 1, *did) {
            studio.replay(&line);
        }
        states.push(planning(&studio));
    }
    states
}

#[test]
fn a_planning_or_triage_command_or_skill_call_enters_and_another_skill_leaves() {
    use Did::{Skill, Typed};
    use Planning::{Planning as P, Triage as T};
    let rows: [(&str, &[Did], States); 15] = [
        ("a typed grilling", &[Typed("/grilling")], &[Some(P)]),
        ("a grill-me", &[Typed("/grill-me now")], &[Some(P)]),
        ("a brainstorming", &[Typed("/brainstorming")], &[Some(P)]),
        (
            "speckit's clarify",
            &[Typed("/speckit-clarify")],
            &[Some(P)],
        ),
        ("a typed triage", &[Typed("/triage")], &[Some(T)]),
        (
            "a plugin's grill-with-docs",
            &[Typed("/mattpocock-skills:grill-with-docs")],
            &[Some(P)],
        ),
        (
            "a Skill call for a triage*",
            &[Skill("triage-issues")],
            &[Some(T)],
        ),
        (
            "a Skill call with a plugin prefix",
            &[Skill("mattpocock-skills:grilling")],
            &[Some(P)],
        ),
        (
            "a prompt that names no command",
            &[Typed("Let's grill this"), Typed("/Users/me/grilling.md")],
            &[None, None],
        ),
        (
            "a typed implement-spec leaves, a new grilling enters again",
            &[
                Typed("/grilling"),
                Typed("/implement-spec 967"),
                Typed("/grilling"),
            ],
            &[Some(P), None, Some(P)],
        ),
        (
            "the helpers keep it",
            &[
                Typed("/triage 935"),
                Typed("/to-spec"),
                Typed("/prototype"),
                Skill("research"),
                Skill("domain-modeling"),
            ],
            &[Some(T); 5],
        ),
        (
            "a helper keeps none as none",
            &[Typed("/prototype")],
            &[None],
        ),
        (
            "a Skill call for tdd leaves",
            &[Typed("/brainstorm"), Skill("tdd")],
            &[Some(P), None],
        ),
        // The real log's prompts held `/doctor`, `/insights` and `/statusline` (4 of 648 slash prompts, 2026-11-30).
        (
            "Claude Code's built-in commands keep it",
            &[
                Typed("/grilling"),
                Typed("/compact"),
                Typed("/model opus"),
                Typed("/doctor"),
                Typed("/statusline add the model"),
                Typed("/insights"),
            ],
            &[Some(P); 6],
        ),
        (
            "a prompt in planning that is no command keeps it",
            &[Typed("/grilling"), Typed("Q6: yes")],
            &[Some(P), Some(P)],
        ),
    ];
    for (case, steps, expected) in rows {
        assert_eq!(states(steps), expected, "{case}");
    }
}

/// A turn of the session's own, the `n`th, that the hook recorded the trees of: Daniel's `prompt`, and its `Stop`.
fn turn(n: u64, prompt: &str) -> [String; 2] {
    let (ms, prompt_id) = (n * 10_000, format!("p{n}"));
    [
        line(
            "UserPromptSubmit",
            ms,
            json!({ "prompt": prompt, "prompt_id": prompt_id, "studio_turn_start": { ROOT: format!("s{n}") } }),
        ),
        line(
            "Stop",
            ms + 5_000,
            json!({ "prompt_id": prompt_id, "studio_turn_end": { ROOT: format!("e{n}") } }),
        ),
    ]
}

/// The numstat of a turn that changed `paths`.
fn changed(paths: &[&str]) -> Vec<RootDiff> {
    let files = (paths.iter())
        .map(|path| Numstat {
            path: (*path).into(),
            from: None,
            added: Some(1),
            removed: Some(0),
            not_kept: false,
        })
        .collect();
    vec![RootDiff {
        root: ROOT.into(),
        files,
        moved: vec![],
    }]
}

/// The session's planning state after a replay of `prompts`, one turn each, and then, oldest turn first, the
/// storing of each turn's files: the paths of each turn's numstat.
fn after_files(prompts: &[&str], files: &[&[&str]]) -> Vec<Option<Planning>> {
    let turns = (prompts.iter().enumerate()).flat_map(|(n, p)| turn(n as u64 + 1, p));
    let mut studio = Studio::replayed(turns);
    let mut asks = studio.turn_diffs(AT + 100_000, 10);
    asks.sort_by_key(|ask| ask.turn);
    assert_eq!(asks.len(), prompts.len(), "every turn is asked");
    let mut states = Vec::new();
    for (ask, paths) in asks.iter().zip(files) {
        studio.set_turn_files(ask, Some(changed(paths)));
        states.push(planning(&studio));
    }
    states
}

/// The paths of each turn's numstat.
type Files = &'static [&'static [&'static str]];

#[test]
fn a_turns_files_leave_planning_when_one_is_not_markdown() {
    use Planning::{Planning as P, Triage as T};
    let rows: [(&str, &[&str], Files, States); 6] = [
        ("a code file", &["/triage 935"], &[&["src/a.rs"]], &[None]),
        (
            "Markdown only",
            &["/grilling"],
            &[&["docs/decisions.md", "README.MD"]],
            &[Some(P)],
        ),
        ("no file", &["/triage"], &[&[]], &[Some(T)]),
        (
            "Markdown and a code file",
            &["/grilling"],
            &[&["docs/decisions.md", "build.rs"]],
            &[None],
        ),
        (
            "a file with no extension",
            &["/grilling"],
            &[&["Makefile"]],
            &[None],
        ),
        // A full replay stores every turn's files again, oldest first here: a turn before the command leaves
        // nothing, the one after it leaves.
        (
            "the turns before and after a command",
            &["Fix the bug", "/grilling", "Go on"],
            &[&["src/a.rs"], &["notes.md"], &["src/b.rs"]],
            &[Some(P), Some(P), None],
        ),
    ];
    for (case, prompts, files, expected) in rows {
        assert_eq!(after_files(prompts, files), expected, "{case}");
    }
}

/// What a live grilling turn's `Stop` held behind its files goes on, round then summary, when the shell gives up on its
/// files (spec #967, "Extraction"): before this hold the summary always came at the `Stop`.
#[test]
fn a_held_round_and_summary_go_on_when_the_turns_files_are_given_up() {
    const DAY: u64 = 24 * 60 * 60 * 1000;
    // Each row: the `Stop`'s end trees, whether the shell settled the running turn first (a diff of too many files),
    // and when the shell next asks.
    let rows = [
        ("a Stop with no end tree", json!({}), false, AT + 100_000),
        (
            "a turn out of the files' window",
            json!({ ROOT: "e1" }),
            false,
            AT + 8 * DAY,
        ),
        (
            "a turn settled as too large before its Stop",
            json!({}),
            true,
            AT + 100_000,
        ),
    ];
    for (case, end, settled, now) in rows {
        let mut studio = Studio::default();
        let prompt = json!({ "prompt": "/grilling", "prompt_id": "p1", "studio_turn_start": { ROOT: "s1" } });
        studio.apply(&line("UserPromptSubmit", 10_000, prompt));
        if settled {
            let running = studio.turn_diffs(AT + 12_000, 10);
            assert_eq!(running.len(), 1, "{case}");
            studio.settle_turn_files(&running[0]);
        }
        let stop = json!({ "prompt_id": "p1", "last_assistant_message": "Later or never?",
            "studio_turn_end": end });
        let held = studio.apply(&line("Stop", 15_000, stop));
        assert!(
            held.iter()
                .all(|o| !matches!(o, Output::Round(_) | Output::Summary(_))),
            "{case}"
        );

        assert_eq!(studio.turn_diffs(now, 10), [], "{case}");
        let released: Vec<_> = (studio.released().into_iter())
            .map(|o| match o {
                Output::Round(_) => "round",
                Output::Summary(_) => "summary",
                _ => "other",
            })
            .collect();
        assert_eq!(released, ["round", "summary"], "{case}");
        assert_eq!(studio.released(), [], "{case}: taken once");
    }
}

/// An ended session stays in memory while its last turn's round and summary wait for the turn's files, which no saved state holds.
#[test]
fn a_session_with_a_held_round_does_not_leave_memory() {
    let mut studio = Studio::default();
    let prompt =
        json!({ "prompt": "/grilling", "prompt_id": "p1", "studio_turn_start": { ROOT: "s1" } });
    studio.apply(&line("UserPromptSubmit", 10_000, prompt));
    let stop = json!({ "prompt_id": "p1", "last_assistant_message": "Later or never?", "studio_turn_end": { ROOT: "e1" } });
    studio.apply(&line("Stop", 15_000, stop));
    studio.apply(&line("SessionEnd", 16_000, json!({ "reason": "other" })));
    assert_eq!(studio.leaving(u64::MAX), [""; 0]);
    let asks = studio.turn_diffs(AT + 100_000, 10);
    studio.set_turn_files(&asks[0], None);
    assert_eq!(studio.leaving(u64::MAX), [SESSION]);
}

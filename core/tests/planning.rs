//! Seam 1 (spec #967, Testing Decisions) for planning and triage (#972): hook events through the core, and the
//! numstat the shell hands back for a turn's files, as `git diff --numstat` gives it. Which files a turn's trees hold
//! (Markdown, gitignored, a Bash edit) is the understanding crate's `turn_trees` test, on real repositories.

use crate::common;
use serde_json::{Value, json};
use studio_core::{Numstat, Planning, RootDiff, Studio};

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
    let rows: [(&str, &[Did], &[Option<Planning>]); 14] = [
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

//! NEVER EDIT A FROZEN SAMPLE in `tests/fixtures/stored/`. Each one is a stored file as some build of Studio wrote it,
//! and today's code must keep loading it: a sample that fails is fixed in the reading code (a `#[serde(default)]`, an
//! `Option`, a tolerant enum). When a stored type changes, add a new sample beside the old ones, and when the saved
//! state's `FORMAT` does, also the code that reads a session of the format before (see the folder's `README.md`).
//!
//! But for the saved state, the files are the ones `CardStore::open` reads at Studio's start, where a parse failure stops the start
//! (`.expect("read the card store")`). The samples are hand-made, never copied from a real data folder.

use std::fs;
use std::path::Path;
use studio_core::CheckStatus as Status;
use studio_core::{Outcome, PlanMode, Source, State, Studio};
use studio_understanding::{AnswerSource, CardStore, Level, Pick, PromptFrom, Reason, RoundStatus};
use studio_understanding::{CheckResult, RiskLevel, RiskNotes, RiskView, Surface, Tag, Tap, You};
use studio_understanding::{Versions, drift};

const FILES: [&str; 7] = [
    "cards-v2.json",
    "briefs.json",
    "live-facts.json",
    "decisions.json",
    "summaries.json",
    "agent-summaries.json",
    "retests.json",
];

/// The store opened from a temporary copy of the frozen sample folder `sample`, so that opening it can write nothing
/// into the repository. The folder is returned to keep it alive.
fn open(sample: &str) -> (tempfile::TempDir, CardStore) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stored")
        .join(sample);
    let data = tempfile::tempdir().unwrap();
    for file in FILES {
        fs::copy(from.join(file), data.path().join(file))
            .unwrap_or_else(|e| panic!("sample `{sample}/{file}`: {e}"));
    }
    let store = CardStore::open(data.path().join("cards-v2.json"))
        .unwrap_or_else(|e| panic!("the `{sample}` sample does not load: {e}"));
    (data, store)
}

// @law: old-stored-files-load
#[test]
fn the_full_samples_of_every_stored_file_load_with_their_values() {
    let (_data, store) = open("full");

    let [card] = store.cards() else {
        panic!("one card")
    };
    assert_eq!(card.request.id, "worker-1@1761743900000");
    assert_eq!(
        card.request.change.as_deref(),
        Some("--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-old\n+new\n")
    );
    assert_eq!(card.card.explanation, "Sample explanation.");
    assert_eq!(card.card.quiz.as_ref().unwrap().options.len(), 2);
    assert_eq!(card.added_at, Some(1_761_743_990_000));
    assert_eq!(card.guess.unwrap().option, 1);
    assert!(card.key_wrong);
    assert_eq!(card.more.as_deref(), Some("A longer explanation."));
    let rating = card.rating.as_ref().unwrap();
    assert_eq!(
        (rating.level, &rating.reasons[..]),
        (Level::Fair, &[Reason::Unclear, Reason::TooEasy][..])
    );
    assert_eq!(card.check_result, Some(CheckResult::Passed));
    assert_eq!(card.taps.len(), 2);
    assert!(matches!(card.taps[0].tap, Tap::Pick { option: 1 }));

    let brief = store.brief("sess-1").unwrap();
    assert_eq!(brief.goal.as_deref(), Some("Sample goal."));
    assert_eq!(brief.design[0].cite, "sess-1@1761743800000");

    assert!(store.facts().promoted.contains("helper-1"));
    assert!(store.facts().opened.contains("line-1"));
    assert_eq!(store.facts().seen["sess-1"], 3);

    let decisions = store.session_cards("sess-1").decisions;
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0].call, "toolu_1");
    assert_eq!(decisions[0].source, Source::Card);

    let [summary] = store.summaries() else {
        panic!("one summary")
    };
    assert_eq!(
        summary.summary.headline.as_deref(),
        Some("Sample headline.")
    );
    let [check] = &summary.request.facts.checks[..] else {
        panic!("one check")
    };
    assert_eq!(check.runs.len(), 2);
    assert_eq!(check.runs[1].statement, "cargo test");
    assert_eq!(check.runs[1].status, Status::Passed);

    assert_eq!(
        store.agent_summary("agent-1"),
        Some("Sample agent summary.")
    );

    let [retest] = store.retests() else {
        panic!("one retest")
    };
    assert_eq!(
        (retest.id.as_str(), retest.of.as_str()),
        ("retest sess-1@1761743900000", "sess-1@1761743900000")
    );
    assert_eq!(retest.quiz.as_ref().unwrap().key, 0);
    assert_eq!(retest.taps.len(), 1);
}

// @law: old-stored-files-load
#[test]
fn the_minimal_samples_of_every_stored_file_load_with_their_values() {
    let (_data, store) = open("minimal");

    let [card] = store.cards() else {
        panic!("one card")
    };
    assert_eq!(card.request.id, "sess-1@1761743900000");
    assert_eq!(card.card.explanation, "Sample explanation.");
    assert_eq!(card.added_at, None);
    assert!(card.card.quiz.is_none());
    let [tap] = &card.taps[..] else {
        panic!("one tap")
    };
    assert_eq!(
        tap.tap,
        Tap::Confidence {
            sure: true,
            surface: Surface::Rail
        }
    );

    assert_eq!(store.brief("sess-1").unwrap().goal, None);
    assert!(store.facts().promoted.is_empty());

    let decisions = store.session_cards("sess-1").decisions;
    assert_eq!(decisions[0].call, "toolu_1");

    let [summary] = store.summaries() else {
        panic!("one summary")
    };
    assert_eq!(summary.summary.summary, "Sample summary.");
    assert!(summary.request.wanted);
    let [check] = &summary.request.facts.checks[..] else {
        panic!("one check")
    };
    assert_eq!(check.runs[0].command, "cargo test");
    assert_eq!(check.runs[0].statement, "");

    assert_eq!(
        store.agent_summary("agent-1"),
        Some("Sample agent summary.")
    );

    let [retest] = store.retests() else {
        panic!("one retest")
    };
    assert_eq!(retest.of, "sess-1@1761743900000");
    assert!(retest.quiz.is_none());
}

/// #892: `decisions.json` as written once a plan's card answer keeps its `mode` or its `message`, which the older samples
/// lack and read as `None`. `full-3/` and `minimal-3/` hold that file alone; the store reads the others as missing.
// @law: old-stored-files-load
#[test]
fn the_samples_of_a_plans_mode_and_message_load_with_their_values() {
    type Want = [(&'static str, Option<PlanMode>, Option<&'static str>); 2];
    let cases: [(&str, Want); 2] = [
        (
            "full-3",
            [
                ("toolu_1", None, Some("Split step one in two.")),
                ("toolu_2", Some(PlanMode::Auto), None),
            ],
        ),
        (
            "minimal-3",
            [
                ("toolu_1", None, Some("Again.")),
                ("toolu_2", Some(PlanMode::Review), None),
            ],
        ),
    ];
    for (sample, want) in cases {
        let from = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/stored")
            .join(sample)
            .join("decisions.json");
        let data = tempfile::tempdir().unwrap();
        fs::copy(&from, data.path().join("decisions.json"))
            .unwrap_or_else(|e| panic!("sample `{sample}/decisions.json`: {e}"));
        let store = CardStore::open(data.path().join("cards-v2.json"))
            .unwrap_or_else(|e| panic!("the `{sample}` sample does not load: {e}"));
        let decisions = store.session_cards("sess-1").decisions;
        let got: Vec<_> = (decisions.iter())
            .map(|d| (d.call.as_str(), d.mode, d.message.as_deref()))
            .collect();
        assert_eq!(got, want, "{sample}");
    }
    // The older samples, from before, read with neither.
    for sample in ["full", "minimal"] {
        let (_data, store) = open(sample);
        for d in store.session_cards("sess-1").decisions {
            assert_eq!((d.mode, d.message), (None, None), "{sample}");
        }
    }
}

/// The risk notes (#298) of the frozen sample folder `sample`, read for session `sess-1` with a card for each of `commands`,
/// which also freezes the hash that keys a note: the command, a NUL and its folder `/work/repo`, hashed with FNV-1a.
fn risk_views(sample: &str, commands: &[&str]) -> Vec<RiskView> {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stored")
        .join(sample)
        .join("risk-notes.json");
    let data = tempfile::tempdir().unwrap();
    fs::copy(&from, data.path().join("risk-notes.json"))
        .unwrap_or_else(|e| panic!("sample `{sample}/risk-notes.json`: {e}"));
    let notes = RiskNotes::open(data.path().join("risk-notes.json"))
        .unwrap_or_else(|e| panic!("the `{sample}` risk notes do not load: {e}"));
    let line = |name: &str, at: u64, extra: serde_json::Value| {
        let mut line = serde_json::json!({
            "session_id": "sess-1", "hook_event_name": name, "cwd": "/work/repo", "studio_received_ms": at,
        });
        line.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        line.to_string()
    };
    let mut lines = vec![
        line(
            "SessionStart",
            1_000,
            serde_json::json!({ "source": "startup" }),
        ),
        line(
            "UserPromptSubmit",
            2_000,
            serde_json::json!({ "prompt": "Go.", "prompt_id": "p-1" }),
        ),
    ];
    for (n, command) in commands.iter().enumerate() {
        lines.push(line(
            "PermissionDenied",
            3_000 + n as u64,
            serde_json::json!({ "tool_name": "Bash", "tool_use_id": format!("toolu_{n}"), "prompt_id": "p-1",
                "tool_input": { "command": command }, "reason": "[Unauthorized Access]", "permission_mode": "auto" }),
        ));
    }
    let studio = studio_core::Studio::replayed(&lines);
    notes.views(studio.session("sess-1").unwrap())
}

#[test]
fn the_full_sample_of_the_risk_notes_loads_with_its_values() {
    let views = risk_views("full-2", &["git push origin feature-x", "rm -rf build"]);

    assert_eq!(
        views,
        [
            RiskView::Arrived {
                call: "toolu_0".into(),
                level: RiskLevel::Medium,
                line: "Pushes the branch issue-298 to origin.".into(),
                at: 1_761_743_950_000
            },
            RiskView::Arrived {
                call: "toolu_1".into(),
                level: RiskLevel::VeryHigh,
                line: "Deletes the build folder and everything in it.".into(),
                at: 1_761_743_960_000
            },
        ]
    );
}

#[test]
fn the_minimal_sample_of_the_risk_notes_loads_with_its_values() {
    let views = risk_views("minimal-2", &["git push origin feature-x"]);

    assert_eq!(
        views,
        [RiskView::Arrived {
            call: "toolu_0".into(),
            level: RiskLevel::None,
            line: "Only reads.".into(),
            at: 1
        }]
    );
}

/// Spec #967: `rounds.json`, each planning or triage turn's round, with every field set, each status and each answer's
/// source. `full-4/` holds that file alone; the store reads the others as missing, and the older samples, which have no
/// `rounds.json`, read with no rounds.
// @law: old-stored-files-load
#[test]
fn the_sample_of_the_rounds_loads_with_its_values() {
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stored/full-4/rounds.json");
    let data = tempfile::tempdir().unwrap();
    fs::copy(&from, data.path().join("rounds.json")).expect("sample `full-4/rounds.json`");
    let store =
        CardStore::open(data.path().join("cards-v2.json")).expect("the `full-4` sample loads");

    let [answered, closed, failed, by_rules, open] = store.rounds("sess-1") else {
        panic!("five rounds")
    };
    assert_eq!(answered.status, RoundStatus::Answered);
    assert_eq!(answered.turn, "sess-1@1761743900000");
    assert_eq!(answered.added_at, 1_761_743_901_000);
    let q6 = &answered.questions[0];
    assert_eq!(q6.label.as_deref(), Some("Q6"));
    assert_eq!(
        q6.recommendation.as_deref(),
        Some("In the store, per session.")
    );
    assert_eq!(q6.options[1].name, "Memory");
    assert_eq!(q6.options[1].hint, "lost at restart");
    assert_eq!(q6.options[1].quote, "(b) in memory only");
    assert_eq!(answered.questions[1].label, None);
    let answer = answered.answer.as_ref().unwrap();
    assert_eq!(answer.source, AnswerSource::Form);
    assert_eq!(
        answer.picks,
        [
            Pick::Option { option: 0 },
            Pick::Own {
                text: "The summaries writer, \"as is\".\nNo second one.".into()
            },
            Pick::Skipped,
            Pick::Recommended,
        ]
    );
    assert!(
        answered
            .copied
            .as_deref()
            .unwrap()
            .starts_with("Q6: The store\n2. ")
    );

    assert_eq!(closed.status, RoundStatus::Closed);
    let q10 = &closed.questions[0];
    assert_eq!(
        (q10.terminal, q10.dropped, closed.accept_all),
        (true, 1, false)
    );
    let raw = closed.answer.as_ref().unwrap();
    assert_eq!(
        (raw.source, raw.raw.as_deref()),
        (
            AnswerSource::TerminalRaw,
            Some("Let me think about it first.")
        )
    );

    let reason = "the round reply holds no JSON object: \"No questions.\"";
    assert_eq!(
        failed.status,
        RoundStatus::Failed {
            reason: reason.into()
        }
    );

    assert_eq!(by_rules.status, RoundStatus::Answered);
    let rules = by_rules.answer.as_ref().unwrap();
    assert_eq!(
        (rules.source, rules.picks.as_slice()),
        (AnswerSource::TerminalRules, [Pick::Recommended].as_slice())
    );

    assert_eq!(open.status, RoundStatus::Open);
    assert_eq!((open.answer.as_ref(), open.copied.as_ref()), (None, None));

    for sample in ["full", "minimal"] {
        assert_eq!(open_sample_rounds(sample), 0, "{sample}");
    }
}

/// Ticket #976: `rounds.json` once a round keeps the form's answers that made its copied reply (`copied_form`) and an
/// answer keeps its note. `full-5/` holds that file alone; `full-4/`, with neither, reads with none.
// @law: old-stored-files-load
#[test]
fn the_sample_of_the_rounds_with_the_copied_form_and_a_note_loads_with_its_values() {
    let stored = |sample: &str| {
        let from = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/stored")
            .join(sample)
            .join("rounds.json");
        let data = tempfile::tempdir().unwrap();
        fs::copy(&from, data.path().join("rounds.json")).expect("the sample's `rounds.json`");
        let store = CardStore::open(data.path().join("cards-v2.json")).expect("the sample loads");
        store.rounds("sess-1").to_vec()
    };

    let [answered, open] = &stored("full-5")[..] else {
        panic!("two rounds")
    };
    let answer = answered.answer.as_ref().unwrap();
    assert_eq!(
        (answer.source, answer.note.as_deref()),
        (AnswerSource::Form, Some("Then go on."))
    );
    let form = answered.copied_form.as_ref().unwrap();
    assert_eq!(form.picks, [Pick::Option { option: 1 }]);
    assert_eq!(form.note.as_deref(), Some("Then go on."));
    assert_eq!(open.status, RoundStatus::Open);
    assert_eq!(open.copied.as_deref(), Some("1. Yes, \"as is\"."));
    let own = Pick::Own {
        text: "Yes, \"as is\".".into(),
    };
    assert_eq!(
        open.copied_form.as_ref().map(|f| &f.picks[..]),
        Some(&[own][..])
    );
    assert_eq!(open.copied_form.as_ref().unwrap().note, None);

    for round in stored("full-4") {
        assert_eq!(round.copied_form, None);
        assert_eq!(round.answer.and_then(|a| a.note), None);
    }
}

/// How many rounds the frozen sample folder `sample` holds for `sess-1`.
fn open_sample_rounds(sample: &str) -> usize {
    let (_data, store) = open(sample);
    store.rounds("sess-1").len()
}

/// Spec #967's final review: `rounds.json` once a question keeps the option its recommendation names (`recommended`), which
/// the reply writes by that option's name. `full-6/` holds that file alone; `full-4/` and `full-5/`, with none, read with
/// none, so their recommendation is written in the agent's words.
// @law: old-stored-files-load
#[test]
fn the_sample_of_the_rounds_with_the_recommended_option_loads_with_its_values() {
    let stored = |sample: &str| {
        let from = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/stored")
            .join(sample)
            .join("rounds.json");
        let data = tempfile::tempdir().unwrap();
        fs::copy(&from, data.path().join("rounds.json")).expect("the sample's `rounds.json`");
        let store = CardStore::open(data.path().join("cards-v2.json")).expect("the sample loads");
        store.rounds("sess-1").to_vec()
    };

    let [answered] = &stored("full-6")[..] else {
        panic!("one round")
    };
    let recommended: Vec<_> = (answered.questions.iter()).map(|q| q.recommended).collect();
    assert_eq!(recommended, [Some(1), None]);
    let form = answered.copied_form.as_ref().unwrap();
    assert_eq!(
        answered.reply(form).as_deref(),
        Ok("Q14: The server\nQ15: Yes, today.")
    );

    for sample in ["full-4", "full-5"] {
        let questions = stored(sample).into_iter().flat_map(|r| r.questions);
        assert!(
            questions.into_iter().all(|q| q.recommended.is_none()),
            "{sample}"
        );
    }
}

/// Spec #998: `rounds.json` once a wake-up's turn joins a round (`joined`, a question's `added`) and a round keeps the
/// writer's own words (a question's `title`, `kind`, `dilemma`, `example` and `why`, an option's `outcome`). `full-7/` holds
/// that file alone: a closed round a wake-up's turn joined and the open round it joined. The older samples, with none of
/// them, read with none.
// @law: old-stored-files-load
#[test]
fn the_sample_of_a_joined_round_with_the_writers_words_loads_with_its_values() {
    let stored = |sample: &str| {
        let from = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/stored")
            .join(sample)
            .join("rounds.json");
        let data = tempfile::tempdir().unwrap();
        fs::copy(&from, data.path().join("rounds.json")).expect("the sample's `rounds.json`");
        let store = CardStore::open(data.path().join("cards-v2.json")).expect("the sample loads");
        store.rounds("sess-1").to_vec()
    };

    let [joined, open] = &stored("full-7")[..] else {
        panic!("two rounds")
    };
    assert_eq!(
        (&joined.status, joined.joined),
        (&RoundStatus::Closed, true)
    );
    assert_eq!((&open.status, open.joined), (&RoundStatus::Open, false));
    let added: Vec<_> = open.questions.iter().map(|q| q.added).collect();
    assert_eq!(added, [false, true]);
    let badge = &open.questions[0];
    let words = [
        &badge.title,
        &badge.kind,
        &badge.dilemma,
        &badge.example,
        &badge.why,
    ];
    assert_eq!(
        words,
        [
            "Keep the badge",
            "ux",
            "The badge helps at a glance but crowds the row.",
            "A row with three subagents running.",
            "It reads at a glance."
        ]
    );
    assert_eq!(badge.options[1].outcome, "The row shows no count.");

    for sample in ["full-4", "full-5", "full-6"] {
        for round in stored(sample) {
            assert!(!round.joined, "{sample}");
            let empty = (round.questions.iter()).all(|q| {
                !q.added
                    && [&q.title, &q.kind, &q.dilemma, &q.example, &q.why]
                        .iter()
                        .all(|w| w.is_empty())
                    && q.options.iter().all(|o| o.outcome.is_empty())
            });
            assert!(empty, "{sample}");
        }
    }
}

/// Ticket #1054: `rounds.json` once a question keeps the part of the reply it builds on (`context`). `full-9/` holds that file
/// alone: an open round whose first question quotes a context and has no recommendation, and whose second has none. The older
/// samples, with no `context`, read with an empty one.
// @law: old-stored-files-load
#[test]
fn the_sample_of_the_rounds_with_a_question_context_loads_with_its_values() {
    let stored = |sample: &str| {
        let from = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/stored")
            .join(sample)
            .join("rounds.json");
        let data = tempfile::tempdir().unwrap();
        fs::copy(&from, data.path().join("rounds.json")).expect("the sample's `rounds.json`");
        let store = CardStore::open(data.path().join("cards-v2.json")).expect("the sample loads");
        store.rounds("sess-1").to_vec()
    };

    let [round] = &stored("full-9")[..] else {
        panic!("one round")
    };
    assert_eq!(round.status, RoundStatus::Open);
    let contexts: Vec<_> = round.questions.iter().map(|q| q.context.as_str()).collect();
    assert_eq!(
        contexts,
        [
            "I propose the follow-up goes out as soon as Daniel presses the button, with no draft step.",
            ""
        ]
    );
    assert_eq!(round.questions[0].recommendation, None);

    for sample in ["full-4", "full-5", "full-6", "full-7"] {
        for round in stored(sample) {
            assert!(
                round.questions.iter().all(|q| q.context.is_empty()),
                "{sample}"
            );
        }
    }
}

/// Spec #1019, ticket #1024: `part-lines.json`, each session's behaviour lines, one per part with the last turn it covers. `full-8/`
/// holds that file alone: two sessions, one with two parts. The older samples, with no `part-lines.json`, read with no lines.
// @law: old-stored-files-load
#[test]
fn the_sample_of_the_behaviour_lines_loads_with_its_values() {
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stored/full-8/part-lines.json");
    let data = tempfile::tempdir().unwrap();
    fs::copy(&from, data.path().join("part-lines.json")).expect("sample `full-8/part-lines.json`");
    let store =
        CardStore::open(data.path().join("cards-v2.json")).expect("the `full-8` sample loads");

    let lines = |session: &str| {
        (store.part_lines(session).iter())
            .map(|l| (l.part.as_str(), l.line.as_str(), l.turn))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        lines("sess-1"),
        [
            (
                "core",
                "Keeps each part's behaviour line with the last turn it covers.",
                4
            ),
            (
                "window",
                "Shows a line a later turn made stale muted, as earlier.",
                2
            ),
        ]
    );
    assert_eq!(
        lines("sess-2"),
        [(
            "shell",
            "Places the turns' changed paths with the map before the writer runs.",
            0
        )]
    );

    for sample in ["full", "minimal"] {
        let (_data, store) = open(sample);
        assert_eq!(store.part_lines("sess-1"), [], "{sample}");
    }
}

/// Spec #1062, ticket #1067: `summaries.json` as written once a turn summary keeps the turn card's lists and reply prompts
/// (`next`, `did`, `prompts`). `full-10/` holds that file alone: a summary with each field filled, an `agent` prompt with its
/// quote and a `suggested` one, and a summary of a turn that asks nothing, with empty lists. The older samples, with none of
/// these fields, read with `None`, which the page tells from an empty list.
// @law: old-stored-files-load
#[test]
fn the_sample_of_the_turn_cards_lists_and_prompts_loads_with_its_values() {
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stored/full-10/summaries.json");
    let data = tempfile::tempdir().unwrap();
    fs::copy(&from, data.path().join("summaries.json")).expect("sample `full-10/summaries.json`");
    let store =
        CardStore::open(data.path().join("cards-v2.json")).expect("the `full-10` sample loads");

    let [filled, empty] = store.summaries() else {
        panic!("two summaries")
    };
    let filled = &filled.summary;
    assert_eq!(
        filled.next.as_deref(),
        Some(
            &[
                "Choose whether to implement the sample ticket".to_string(),
                "Read the sample ticket".to_string()
            ][..]
        )
    );
    assert_eq!(
        filled.did.as_deref(),
        Some(
            &[
                "Filed the sample ticket".to_string(),
                "Agent says: Fixed the sample name".to_string()
            ][..]
        )
    );
    let prompts: Vec<_> = (filled.prompts.iter().flatten())
        .map(|p| (p.text.as_str(), p.from, p.quote.as_str()))
        .collect();
    assert_eq!(
        prompts,
        [
            (
                "Implement it in a worktree",
                PromptFrom::Agent,
                "Shall I implement it in a worktree?"
            ),
            ("Run the sample check first", PromptFrom::Suggested, ""),
        ]
    );
    let empty = &empty.summary;
    assert_eq!(
        (empty.next.as_deref(), empty.prompts.as_deref()),
        (Some(&[][..]), Some(&[][..]))
    );

    for sample in ["full", "minimal"] {
        let (_data, store) = open(sample);
        let [old] = store.summaries() else {
            panic!("{sample}: one summary")
        };
        let old = &old.summary;
        assert_eq!(
            (&old.next, &old.did, &old.prompts),
            (&None, &None, &None),
            "{sample}"
        );
    }
}

/// Spec #1428, ticket #1431: `summaries.json` as written once a summary's request keeps the questions answered in its turn
/// (`answers`). `full-12/` holds that file alone. The older samples, with no `answers`, read with none.
// @law: old-stored-files-load
#[test]
fn the_sample_of_a_requests_answered_questions_loads_with_its_values() {
    let answers = |store: &CardStore| -> Vec<Vec<(String, String)>> {
        (store.summaries().iter())
            .map(|s| {
                (s.request.answers.iter())
                    .map(|a| (a.question.clone(), a.reply.clone()))
                    .collect()
            })
            .collect()
    };
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stored/full-12/summaries.json");
    let data = tempfile::tempdir().unwrap();
    fs::copy(&from, data.path().join("summaries.json")).expect("sample `full-12/summaries.json`");
    let store =
        CardStore::open(data.path().join("cards-v2.json")).expect("the `full-12` sample loads");

    let pair = |question: &str, reply: &str| (question.to_string(), reply.to_string());
    assert_eq!(
        answers(&store),
        [[
            pair("Which sample version?", "5.0"),
            pair("Which sample file?", "My own words")
        ]]
    );

    for sample in ["full", "minimal"] {
        let (_data, store) = open(sample);
        assert_eq!(answers(&store), [[]], "{sample}");
    }
}

/// `summaries.json` as written once a summary keeps what was removed from its request (`removed`). `full-15/` holds that file alone.
/// The older samples, with no `removed`, read with none.
// @law: old-stored-files-load
#[test]
fn the_sample_of_what_a_summarys_request_lost_loads_with_its_counts() {
    let removed = |store: &CardStore| -> Vec<(String, usize)> {
        (store.summaries().iter())
            .flat_map(|s| s.removed.iter().map(|r| (r.kind.clone(), r.count)))
            .collect()
    };
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stored/full-15/summaries.json");
    let data = tempfile::tempdir().unwrap();
    fs::copy(&from, data.path().join("summaries.json")).expect("sample `full-15/summaries.json`");
    let store =
        CardStore::open(data.path().join("cards-v2.json")).expect("the `full-15` sample loads");
    assert_eq!(
        removed(&store),
        [("GitHub token".into(), 2), ("private key".into(), 1)]
    );
    for sample in ["full", "minimal"] {
        let (_data, store) = open(sample);
        assert_eq!(removed(&store), [], "{sample}");
    }
}

/// #1528: `live-facts.json` as written once the turns seen are kept by when the last of them started (`seen_at`), beside
/// their count. The sample in `full-14/` has a session with turns seen, one with none, and one with two. The older
/// samples, with no `seen_at`, read with none, and so keep their count.
// @law: old-stored-files-load
#[test]
fn the_sample_of_when_the_last_turn_seen_started_loads_with_its_values() {
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stored/full-14/live-facts.json");
    let data = tempfile::tempdir().unwrap();
    fs::copy(&from, data.path().join("live-facts.json")).expect("sample `full-14/live-facts.json`");
    let store =
        CardStore::open(data.path().join("cards-v2.json")).expect("the `full-14` sample loads");

    let facts = store.facts();
    assert!(facts.promoted.contains("helper-1") && facts.opened.contains("line-1"));
    let id = |n: u8| format!("sess-{n}");
    assert_eq!(facts.seen, [(id(1), 35), (id(2), 0), (id(3), 2)].into());
    assert_eq!(
        facts.seen_at,
        [(id(1), 1_798_279_248_000), (id(3), 1_798_279_300_000)].into()
    );

    for sample in ["full", "minimal"] {
        let (_data, store) = open(sample);
        assert!(store.facts().seen_at.is_empty(), "{sample}");
    }
}

/// #1546: `summaries.json` as written once a summary is kept without the diff it was written from. `full-13/` holds that file alone,
/// every field set. The same summary from the build before, with its `hunk`, reads the same, and the file's next write leaves the
/// diff out of it and of the new summary, and every other field as it was.
// @law: old-stored-files-load
#[test]
fn a_summary_stored_with_its_diff_loses_only_the_diff_at_the_next_write() {
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stored/full-13/summaries.json");
    let sample: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&from).unwrap()).unwrap();
    let mut before = sample.clone();
    before[0]["hunk"] = "--- a.rs\n@@ -1 +1 @@\n-old code\n+new code\n".into();
    for (shape, stored) in [("full-13", &sample), ("with its diff", &before)] {
        let data = tempfile::tempdir().unwrap();
        let path = data.path().join("summaries.json");
        fs::write(&path, stored.to_string()).unwrap();
        let mut store = CardStore::open(data.path().join("cards-v2.json"))
            .unwrap_or_else(|e| panic!("{shape}: {e}"));

        let [kept] = store.summaries() else {
            panic!("{shape}: one summary")
        };
        assert_eq!(
            kept.summary.summary, "Renamed the sample to a.rs.",
            "{shape}"
        );
        assert_eq!(kept.request.facts.files[0].file.path, "a.rs", "{shape}");
        assert_eq!(kept.taps.len(), 1, "{shape}");

        let (mut request, summary) = (kept.request.clone(), kept.summary.clone());
        request.id = "sess-1@1761744000000".into();
        request.facts.files[0].hunk = "@@ -2 +2 @@\n-old code\n+newer code\n".into();
        store.add_summary(request, summary, Vec::new()).unwrap();

        let text = fs::read_to_string(&path).unwrap();
        let written: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(written.as_array().map(Vec::len), Some(2), "{shape}");
        assert_eq!(written[0], sample[0], "{shape}");
        assert_eq!(written[1].get("hunk"), None, "{shape}");
        assert!(!text.contains("old code"), "{shape}: {text}");
    }
}

/// Spec #1134, ticket #1135: `ruled-out.json`, each session's ruled-out notes with its project and the turns distilled. `full-11/`
/// holds that file alone: an Agent said note dismissed, a You picked note that replaced another, a You agreed, a You said and a You
/// sent back note, and a session with only its project. The older samples, with no `ruled-out.json`, read with no notes.
// @law: old-stored-files-load
#[test]
fn the_sample_of_the_ruled_out_notes_loads_with_its_values() {
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stored/full-11/ruled-out.json");
    let data = tempfile::tempdir().unwrap();
    fs::copy(&from, data.path().join("ruled-out.json")).expect("sample `full-11/ruled-out.json`");
    let store =
        CardStore::open(data.path().join("cards-v2.json")).expect("the `full-11` sample loads");

    let sessions = store.ruled_out();
    let first = &sessions["sess-1"];
    assert_eq!(first.project, "/repo");
    assert_eq!(
        first.distilled,
        ["sess-1@1761743800000", "sess-1@1761743900000"]
    );
    let [dismissed, picked, agreed] = &first.notes[..] else {
        panic!("three notes")
    };
    assert_eq!(
        (
            dismissed.tag,
            &dismissed.parts[..],
            dismissed.dismissed_at,
            &dismissed.you
        ),
        (
            Tag::Agent,
            &["core".to_string(), "hook".into()][..],
            Some(1_761_744_000_000),
            &None
        )
    );
    assert_eq!(
        dismissed.agent_quote.as_deref(),
        Some("Separate processes share no counter.")
    );
    assert_eq!(
        picked.you,
        Some(You::Picked {
            picked: "Shared events".into(),
            round: "Q16".into(),
            raw: Some("Q16: b".into())
        })
    );
    assert_eq!(
        picked.was.as_deref(),
        Some("Ruled out a neutral event enum: too broad.")
    );
    assert_eq!(
        (picked.source.as_str(), picked.at),
        ("Q16", 1_761_743_900_000)
    );
    assert_eq!(
        agreed.you,
        Some(You::Agreed {
            agreed: "Q7".into(),
            raw: None
        })
    );
    let second: Vec<_> = sessions["sess-2"]
        .notes
        .iter()
        .map(|n| n.you.clone())
        .collect();
    assert_eq!(
        second,
        [
            Some(You::Said {
                said: "Don't point agy's hooks at studio-hook.".into()
            }),
            Some(You::SentBack {
                sent_back: "No polling.".into()
            })
        ]
    );
    assert_eq!(
        (
            sessions["sess-3"].notes.len(),
            sessions["sess-3"].distilled.len()
        ),
        (0, 0)
    );

    for sample in ["full", "minimal"] {
        let (_data, store) = open(sample);
        assert!(store.ruled_out().is_empty(), "{sample}");
    }
}

/// The saved state of format 19 gives back every session. Once `FORMAT` moves on, a start refuses this sample, and this
/// test calls the reader of a format 19 session instead.
// @law: old-stored-files-load
#[test]
fn the_saved_state_of_format_19_loads_with_its_sessions() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stored/state-v19/studio-state.json");
    let mut studio = Studio::default();

    let at = studio.resume(&fs::read(sample).unwrap(), |file| {
        (file == "2026-12-01.jsonl").then_some(14_384)
    });

    let at = at.expect("the sample is taken");
    assert_eq!((at.file.as_str(), at.offset), ("2026-12-01.jsonl", 14_384));
    let session = |id: &str| studio.session(id).unwrap_or_else(|| panic!("{id}"));
    let turns = |id: &str| -> Vec<_> {
        let turns = session(id).turns.iter();
        turns
            .map(|t| (t.prompt.clone(), t.ended_at.is_some()))
            .collect()
    };

    let claude = session("sess-1");
    assert_eq!(claude.name.as_deref(), Some("Sample name"));
    assert_eq!(claude.state, State::NeedsYou);
    assert_eq!(
        turns("sess-1"),
        [
            ("Add a counter.".to_owned(), true),
            ("Now document it.".to_owned(), false)
        ]
    );
    assert!(studio.turn_roots().any(|root| root == "/w/app"));
    assert_eq!(claude.ledger.rows().len(), 9);
    assert_eq!(claude.agents[0].agent.id, "worker-1");
    assert_eq!(claude.decisions.len(), 2);
    assert_eq!(claude.blocked_commands.len(), 1);

    let cleared = session("sess-2");
    assert_eq!(turns("sess-2"), [("/triage 7".to_owned(), true)]);
    assert_eq!(cleared.resume_id, "sess-2-cleared");
    assert_eq!(cleared.project, "/w/app");
    assert_eq!(cleared.identity.issue, Some(7));

    assert_eq!(session("sess-3").state, State::NeedsYou);
    assert_eq!(turns("sess-3"), [("Pick a theme.".to_owned(), false)]);
    assert_eq!(session("sess-4").ledger.rows().len(), 1);
    // Hidden, so no list has it, and still there.
    assert_eq!(studio.sessions().len(), 4);
    assert_eq!(turns("sess-5"), [("Old work.".to_owned(), true)]);
}

// @law: old-stored-files-load
#[test]
fn the_saved_state_of_format_19_with_a_command_whose_code_is_not_known_loads() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stored/state-v19-2/studio-state.json");
    let mut studio = Studio::default();

    let at = studio.resume(&fs::read(sample).unwrap(), |file| {
        (file == "2026-12-24.jsonl").then_some(u64::MAX)
    });

    assert!(at.is_some(), "the sample is taken");
    let session = studio.session("sess-6").unwrap();
    let outcomes: Vec<_> = session.ledger.rows().iter().map(|r| r.outcome).collect();
    let failed = Outcome::Failed {
        exit_code: Some(101),
    };
    assert_eq!(
        outcomes,
        [
            Some(failed),
            Some(Outcome::Succeeded),
            Some(Outcome::CodeUnknown)
        ]
    );
    let checks = session.turns[0].checks.iter();
    let shown: Vec<_> = checks.map(|c| (c.suite.as_str(), c.status)).collect();
    assert_eq!(
        shown,
        [
            ("cargo test", Status::Failed),
            ("cargo clippy", Status::Passed),
            ("cargo build", Status::Ran)
        ]
    );
}

// @law: old-stored-files-load
#[test]
fn the_saved_state_of_format_19_with_a_turn_that_ended_on_an_error_loads() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stored/state-v19-3/studio-state.json");
    let saved = fs::read(sample).unwrap();
    let mut studio = Studio::default();

    let at = studio.resume(&saved, |file| {
        (file == "2026-12-26.jsonl").then_some(u64::MAX)
    });

    assert!(at.is_some(), "the sample is taken");
    let shown = |id: &str| {
        let session = studio.session(id).unwrap();
        let error = session.turns[0].error.clone().unwrap();
        (session.state, session.transcript.limit_wait, error)
    };
    let refused = "API Error: 400 The request was refused";
    assert_eq!(
        shown("sess-7"),
        (State::YourTurn, false, refused.to_owned())
    );
    let limit = "You've hit your 5-hour limit · resets 12:01pm (Asia/Jerusalem)";
    assert_eq!(shown("sess-8"), (State::Running, true, limit.to_owned()));
    // When a wait last ended is not shown; it is kept as it was.
    let over = |state: &[u8]| {
        let json = state.splitn(2, |b| *b == b'\n').nth(1).unwrap();
        let state: serde_json::Value = serde_json::from_slice(json).unwrap();
        state["sessions"]["sess-7"]["transcript"]["limit_wait_over"].as_u64()
    };
    assert_eq!(over(&studio.save()), Some(1_798_279_308_900));
    assert_eq!(over(&saved), Some(1_798_279_308_900));
}

// @law: old-stored-files-load
#[test]
fn the_saved_state_of_format_19_with_a_resumed_session_loads() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stored/state-v19-4/studio-state.json");
    let mut studio = Studio::default();

    let at = studio.resume(&fs::read(sample).unwrap(), |file| {
        (file == "2026-12-26.jsonl").then_some(u64::MAX)
    });

    assert!(at.is_some(), "the sample is taken");
    let session = studio.session("sess-9").unwrap();
    // Its transcript is read from its first prompt, a minute after the resume that was its first event.
    assert_eq!(session.reads_since(), Some(1_798_279_370_000 - 2_000));
}

// @law: old-stored-files-load
#[test]
fn the_saved_state_of_format_19_with_a_file_whose_contents_are_not_kept_loads() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stored/state-v19-5/studio-state.json");
    let mut studio = Studio::default();

    let at = studio.resume(&fs::read(sample).unwrap(), |file| {
        (file == "2026-12-26.jsonl").then_some(u64::MAX)
    });

    assert!(at.is_some(), "the sample is taken");
    let session = studio.session("sess-9").unwrap();
    let files = session.turns[0].files.clone().unwrap().files;
    let files: Vec<_> = (files.iter())
        .map(|f| (f.path.as_str(), f.added, f.not_kept))
        .collect();
    assert_eq!(
        files,
        [
            (".env", None, true),
            ("logo.png", None, false),
            ("src/a.rs", Some(3), false),
        ]
    );
    // A file row written before the field.
    let (_data, store) = open("full");
    let row = &store.summaries()[0].request.facts.files[0].file;
    assert!(!row.not_kept, "{row:?}");
}

// @law: old-stored-files-load
#[test]
fn the_saved_state_of_format_19_with_an_agy_worker_loads() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stored/state-v19-6/studio-state.json");
    let mut studio = Studio::default();

    let at = studio.resume(&fs::read(sample).unwrap(), |file| {
        (file == "2026-12-26.jsonl").then_some(u64::MAX)
    });

    assert!(at.is_some(), "the sample is taken");
    assert_eq!(studio.ids_in_memory("sess-10"), ["sess-10", "worker-10"]);
    assert_eq!(
        studio.session("sess-10").unwrap().agents[0].name,
        "Reviewer"
    );
    // The other one's root was not seen yet, and it joins it at its first line.
    assert_eq!(studio.session("worker-11").unwrap().agent.id, "worker-11");
    let line = r#"{"conversationId":"sess-11","rootConversationId":"sess-11","hookEventName":"SessionStart",
        "cwd":"/w/app","studio_agent":"agy","studio_received_ms":1798279320000}"#;
    studio.replay(line);
    assert_eq!(studio.session("worker-11").unwrap().agent.id, "sess-11");
}

// @law: old-stored-files-load
#[test]
fn the_saved_state_of_format_19_with_a_patch_of_several_files_loads() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stored/state-v19-7/studio-state.json");
    let mut studio = Studio::default();

    let at = studio.resume(&fs::read(sample).unwrap(), |file| {
        (file == "2026-12-29.jsonl").then_some(u64::MAX)
    });

    assert!(at.is_some(), "the sample is taken");
    let ledger = &studio.session("thr_7").unwrap().ledger;
    let files = |call: &str| -> Vec<String> {
        let row = ledger.row(None, call).unwrap();
        row.files().map(String::from).collect()
    };
    assert_eq!(
        files("p-1"),
        [
            "/w/app/src/a.ts",
            "/w/app/src/b.ts",
            "/w/app/old.ts",
            "/w/app/new.ts"
        ]
    );
    // A row written before the field, or with none.
    assert!(files("b-1").is_empty());
}

// @law: old-stored-files-load
#[test]
fn the_saved_state_of_format_19_with_a_codex_subagent_loads() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stored/state-v19-8/studio-state.json");
    let mut studio = Studio::default();

    let at = studio.resume(&fs::read(sample).unwrap(), |file| {
        (file == "2026-12-29.jsonl").then_some(u64::MAX)
    });

    assert!(at.is_some(), "the sample is taken");
    // The second spawn waits for its subagent, whose first line comes after the start.
    let line = r#"{"session_id":"thr_8","hook_event_name":"PreToolUse","cwd":"/w/app","turn_id":"t-8b",
        "agent_id":"worker-9","agent_type":"default","tool_name":"Bash","tool_use_id":"w-2",
        "tool_input":{"command":"ls"},"studio_agent":"codex","studio_received_ms":1798542009000}"#;
    studio.replay(line);
    let session = studio.session("thr_8").unwrap();
    let agents: Vec<_> = (session.agents.iter())
        .map(|a| (a.agent.id.as_str(), a.name.as_str(), a.turn))
        .collect();
    assert_eq!(
        agents,
        [
            ("worker-8", "read_docs", Some(0)),
            ("worker-9", "fix_tests", Some(0))
        ]
    );
    assert!(session.ledger.row(Some("worker-8"), "w-1").is_some());
}

/// An end from before the turn that a subagent is in, in the log's lines since: the state says when that turn began.
// @law: old-stored-files-load
#[test]
fn the_saved_state_of_format_19_with_the_start_of_a_subagents_turn_loads() {
    let stored = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stored");
    for (sample, id, worker, ended) in [
        ("state-v19-8", "thr_8", "worker-8", true),
        ("state-v19-9", "thr_9", "worker-9", false),
    ] {
        let state = fs::read(stored.join(sample).join("studio-state.json")).unwrap();
        let mut studio = Studio::default();
        let at = studio.resume(&state, |file| {
            (file == "2026-12-29.jsonl").then_some(u64::MAX)
        });
        assert!(at.is_some(), "{sample} is taken");
        let line = serde_json::json!({ "studio_agent": "codex", "session_id": id, "hook_event_name": "StudioSubagentEnded",
            "studio_subagent": worker, "studio_status": "completed", "studio_received_ms": 1_798_542_002_500_u64 });
        studio.replay(&line.to_string());
        let agent = &studio.session(id).unwrap().agents[0];
        assert_eq!(agent.ended_at.is_some(), ended, "{sample}");
    }
}

/// The agents' versions beside the event log, before Codex's were kept and since: a start on either tells nothing again.
// @law: old-stored-files-load
#[test]
fn the_samples_of_the_agents_versions_load_and_what_they_hold_is_not_told_again() {
    let claude = "Claude Code changed from 2.1.309 to 2.1.310 on 2025-10-27\n";
    let agy = "Antigravity CLI changed from 1.5.9 to 1.6.0 on 2025-10-27\n";
    let codex = "Codex changed from 0.180.0 to 0.181.0 on 2025-10-27\n\
        unknown Codex session file lines, first seen on 2025-10-27 with 0.181.0: 3\n\
        unknown Codex session file lines, first seen on 2025-10-27 with a version not known: 1\n";
    for (sample, codex_kept) in [("versions-v1", ""), ("versions-v2", codex)] {
        let from = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/stored")
            .join(sample);
        let data = tempfile::tempdir().unwrap();
        for file in fs::read_dir(from).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), data.path().join(file.file_name())).unwrap();
        }
        let versions = Versions::beside(&data.path().join("events"));
        let now = 1_761_600_000_000;
        assert_eq!(
            drift(&Studio::default(), &versions, now).to_string(),
            format!("unrecognised wake-ups: 0\n{claude}{agy}{codex_kept}"),
            "{sample}"
        );
        for (agent, version) in [
            ("claude", "2.1.309"),
            ("claude", "2.1.310"),
            ("agy", "1.6.0"),
        ] {
            assert_eq!(
                versions.check(agent, version, now).unwrap(),
                None,
                "{sample}"
            );
        }
        let told = |version| versions.unknown_lines("codex", version, 5, now).unwrap();
        let again = [told(Some("0.181.0")), told(None)].map(|told| told.is_some());
        assert_eq!(again, [codex_kept.is_empty(); 2], "{sample}");
    }
}

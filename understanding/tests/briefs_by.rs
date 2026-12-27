//! PR explanations and part catch-ups written by a program that is not `claude` (#1773), on a fake one.

use crate::{part_catch_up, pr_brief, writer::prints};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc, time::Duration};
use studio_test_support::{Behaviour, Call, calls, codex_calls, fake, fake_codex};
use studio_understanding::{
    CallError, ClaudeWriter, WriterKind,
    part_catch_up::{CatchUpStore, build_catch_up_facts, write_part_catch_up},
    pr_brief::{
        BriefReply, BriefStore, BriefWriter, BriefsBy, CallKind, build_facts, prompt,
        write_pr_brief,
    },
};

const SOL: &str = "gpt-6.2-sol";

struct Rig {
    dir: tempfile::TempDir,
    claude: PathBuf,
    codex: PathBuf,
}

/// A `claude` and a `codex` that record their calls, `codex` as `behaviour`.
fn rig(behaviour: Behaviour) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let record = |behaviour| Behaviour {
        record: true,
        ..behaviour
    };
    Rig {
        claude: fake(
            dir.path(),
            "claude",
            &record(prints(r#"{"result":"claude's"}"#)),
        ),
        codex: fake_codex(dir.path(), "codex", &record(behaviour)),
        dir,
    }
}

impl Rig {
    fn writer(&self) -> ClaudeWriter {
        let folder = || self.dir.path().to_path_buf();
        ClaudeWriter::new(self.claude.clone(), folder()).with_codex(self.codex.clone(), folder())
    }

    fn briefs(&self) -> BriefsBy {
        by(self.writer())
    }
}

fn by(writer: ClaudeWriter) -> BriefsBy {
    BriefsBy {
        writer: Arc::new(writer),
        kind: WriterKind::Codex,
        effort: "medium".into(),
    }
}

/// What `codex exec --json` prints for the reply `text`.
fn codex_says(text: &str) -> Behaviour {
    let said =
        json!({ "type": "item.completed", "item": { "type": "agent_message", "text": text } });
    let done =
        json!({ "type": "turn.completed", "usage": { "input_tokens": 70, "output_tokens": 9 } });
    prints(&format!("{said}\n{done}\n"))
}

/// `story` as a reply that reads as each call of a write: the story, a claim check that doubts its step `id`, and the retry that
/// rewrites it.
fn as_every_call(mut story: Value, id: &str, rewritten: Value) -> Behaviour {
    story["items"] = json!([{ "id": id, "supported": false, "phrase": "keeps", "why": "no fact says so", "step": rewritten }]);
    codex_says(&story.to_string())
}

fn assert_runs_at_sol_medium_without_tools(call: &Call) {
    let args = call.args.join(" ");
    for wanted in [
        "-s read-only",
        "--ephemeral",
        "--ignore-user-config",
        &format!("--model {SOL}"),
        "--effort medium",
        "--disable shell_tool",
        "--web-search disabled",
    ] {
        assert!(args.contains(wanted), "no {wanted}: {args}");
    }
}

// @law: writer-has-no-tools
#[test]
fn codex_writes_checks_and_retries_an_explanation_and_a_catch_up_at_one_model_and_effort() {
    let mut fixed = pr_brief::single_story()["chapters"][0]["steps"][1].clone();
    fixed["h"] = json!("Alpha was looser");
    let pr = rig(as_every_call(pr_brief::single_story(), "step 2", fixed));
    let store = BriefStore::open(pr.dir.path()).unwrap();
    let source = pr_brief::source(&["alpha/a.rs"]);
    let stored = write_pr_brief(&pr.briefs(), SOL, &source, &store, |line| panic!("{line}"));
    let stored = stored.unwrap();
    assert_eq!(stored.model, SOL);
    assert_eq!(stored.brief.chapters[0].steps[1].h, "Alpha was looser");

    let mut fixed = part_catch_up::reply()["chapters"][0]["steps"][0].clone();
    fixed["h"] = json!("Alpha was looser");
    let part = rig(as_every_call(part_catch_up::reply(), "step 1", fixed));
    let catch_ups = CatchUpStore::open(part.dir.path()).unwrap();
    let mut drafts = 0;
    let stored = write_part_catch_up(
        &part.briefs(),
        SOL,
        &part_catch_up::source(),
        &catch_ups,
        |line| panic!("{line}"),
        |_| drafts += 1,
    );
    let stored = stored.unwrap();
    assert_eq!(stored.model, SOL);
    // The two pages code wrote come first.
    assert_eq!(stored.brief.chapters[0].steps[2].h, "Alpha was looser");
    assert!(drafts > 1, "the story is told once it is there");

    for (rig, record, starts) in [
        (&pr, &store.records()[0], "You write a PR brief"),
        (&part, &catch_ups.records()[0], "You write a part catch-up"),
    ] {
        assert!(calls(&rig.claude).is_empty(), "{starts}");
        let asked = codex_calls(&rig.codex);
        assert_eq!(asked.len(), 3, "{starts}");
        asked
            .iter()
            .for_each(assert_runs_at_sol_medium_without_tools);
        // The facts first, the same on all three; the coverage rules on the write and the retry alone.
        let facts = asked[0].stdin.split("</facts>").next().unwrap();
        assert!(facts.starts_with("FACTS: data about a change"), "{starts}");
        for (call, coverage) in asked.iter().zip([true, false, true]) {
            assert!(call.stdin.starts_with(facts), "{starts}");
            assert_eq!(call.stdin.contains("COVERAGE."), coverage, "{starts}");
            assert_eq!(call.stdin.contains(starts), coverage, "{starts}");
        }
        let roles: Vec<_> = (record.calls.iter())
            .map(|c| {
                (
                    c.role.as_str(),
                    c.model.as_str(),
                    c.input_tokens,
                    c.cost_usd,
                )
            })
            .collect();
        assert_eq!(
            roles,
            [
                ("writer", SOL, 70, 0.0),
                ("claim check", SOL, 70, 0.0),
                ("retry", SOL, 70, 0.0)
            ]
        );
    }
}

/// The trial's words, once each and in their place; without coverage the rules are Claude's, as they were.
#[test]
fn coverage_is_asked_in_the_trials_words() {
    let pr = build_facts(&pr_brief::source(&["alpha/a.rs"])).unwrap();
    let part = build_catch_up_facts(&part_catch_up::source()).unwrap();
    let coverage = "COVERAGE. Before you write, name for yourself what the part does that it did not do before, what it no longer does, what now happens in another part, and which of its rules changed. The story takes the central ones. \"Now\" names each new thing the part does before it says how any one of them works. ";
    let rows = [
        (
            &pr,
            vec![
                (format!("{coverage}What is left out is what the owner would miss least."), "Choose, do not list."),
                ("LIMITS. Say the PR's own limits: what it leaves out, what it does not change when the app runs, and what may break for others.\n\nA Must stay true or Could break step is about a rule or a risk that this PR changed. An edge case goes there only when nothing central is left out.\n\nEVIDENCE LADDER.".into(), "EVIDENCE LADDER."),
            ],
        ),
        (
            &part,
            vec![
                (format!("{coverage}What is left goes to \"also\", biggest first."), "Choose, do not list."),
                (" \"also\" has 5 lines; fewer only when the entries hold fewer changes to this part. Each line names the change itself; tell a detail of a thing only when the story has said that the thing exists. Leave out a change that belongs to another part.".into(), ""),
                (" The third step is about a rule or a risk that this range changed. An edge case goes there only when nothing central is left out.".into(), ""),
            ],
        ),
    ];
    for (facts, changes) in rows {
        let claudes = prompt(facts, false);
        let mut back = prompt(facts, true);
        for (added, was) in changes {
            assert_eq!(back.matches(&added).count(), 1, "{added}");
            assert!(!claudes.contains(&added), "{added}");
            back = back.replace(&added, was);
        }
        assert_eq!(back, claudes);
    }
}

#[test]
fn a_model_the_writer_has_no_trial_for_is_named_and_nothing_is_started() {
    let rig = rig(codex_says("{}"));
    let writer = rig.briefs();
    for model in ["opus", "gpt-6-luna", ""] {
        let why = writer.write_with_facts(model, CallKind::Write, "FACTS", "rules");
        let why = why.unwrap_err().to_string();
        assert!(why.contains(&format!("{model:?}")), "{why}");
    }
    let no_trial = BriefsBy {
        kind: WriterKind::Copilot,
        ..rig.briefs()
    };
    assert!(no_trial.write("auto", "plain").is_err());
    assert!(calls(&rig.codex).is_empty() && calls(&rig.claude).is_empty());
}

#[test]
fn a_secret_in_the_facts_or_the_prompt_never_reaches_codex_and_is_reported() {
    let secret = format!("ghp_{}", "a1B2".repeat(9));
    let rig = rig(codex_says("{}"));
    let writer = rig.briefs();
    let mut heard = Vec::new();
    let replies: [Result<BriefReply, CallError>; 3] = [
        writer.write_heard(SOL, &format!("token {secret}"), "rules", &mut |text| {
            heard.push(text.to_string());
        }),
        writer.write_with_facts(SOL, CallKind::Check, "FACTS", &format!("token {secret}")),
        writer.write(SOL, &format!("token {secret}")),
    ];
    for reply in replies {
        assert_eq!(reply.unwrap().removed.len(), 1);
    }
    assert_eq!(heard, ["{}"], "its reply comes whole");
    let asked = codex_calls(&rig.codex);
    assert_eq!(asked.len(), 3);
    for call in asked {
        assert!(!call.stdin.contains(&secret) && !call.args.join(" ").contains(&secret));
    }
}

#[test]
fn a_call_that_fails_gives_its_reason_and_no_summary_notice() {
    let told = Arc::new(std::sync::Mutex::new(Vec::new()));
    let failing = |behaviour: Behaviour, limit: Duration| {
        let rig = rig(behaviour);
        let told = Arc::clone(&told);
        let writer = (rig.writer().with_timeout(limit))
            .on_availability(move |notice| told.lock().unwrap().push(notice));
        let why = by(writer).write_with_facts(SOL, CallKind::Write, "FACTS", "rules");
        why.unwrap_err().to_string()
    };
    let minute = Duration::from_secs(60);
    let exits = Behaviour {
        code: 1,
        ..prints("no")
    };
    let hangs = Behaviour {
        wait: minute,
        ..prints("")
    };
    for (behaviour, limit, wanted) in [
        (exits, minute, "`codex` failed"),
        (prints(""), minute, "`codex` printed nothing"),
        (
            hangs,
            Duration::from_millis(500),
            "`codex` ran past its timeout",
        ),
    ] {
        let why = failing(behaviour, limit);
        assert!(why.starts_with(wanted), "{why}");
    }
    assert!(told.lock().unwrap().is_empty());
}

/// A reply that holds no brief is an error, as Claude's is.
#[test]
fn a_reply_that_is_no_brief_stores_nothing() {
    let rig = rig(codex_says("I will not."));
    let store = BriefStore::open(rig.dir.path()).unwrap();
    let source = pr_brief::source(&["alpha/a.rs"]);
    let why = write_pr_brief(&rig.briefs(), SOL, &source, &store, |_| {}).unwrap_err();
    assert_eq!(why.to_string(), "the reply holds no JSON object");
    assert!(store.latest(7).is_none());
}

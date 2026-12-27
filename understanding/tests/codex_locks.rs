//! Codex gets a prompt only once it has confirmed that its tools are off, and no more after a reply that shows one was used
//! (#1779), on a fake one.

use crate::writer::prints;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use studio_test_support::{
    Behaviour, calls, codex_answers, codex_calls,
    fake::{CodexAnswers, fake_by_args},
};
use studio_understanding::{
    CallError, CardWriter, ClaudeWriter, SummarySetup, WriterKind, WriterRequest,
    pr_brief::{self, BriefWriter, BriefsBy, CallKind},
    pr_brief_check,
};

const OK: &str = r#"{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}"#;
const CANNOT: &str = "can't confirm that its tools are off, so nothing was sent. Update Codex, or pick another program.";
const USED: &str = "Codex used a tool that should be off, so its reply was thrown away. It gets nothing more until Test passes in Settings or plotkeeper restarts.";

const VERSION: &[&str] = &["--version"];
const HELP: &[&str] = &["exec", "--help"];
const FEATURES: &[&str] = &["features", "list"];
/// The questions about the two locks that are no feature, for a Codex that has only their keys.
const WEB_KEY: &[&str] = &[r#"web_search="plotkeeper""#, "features", "list"];
const AGENTS_KEY: &[&str] = &[r#"agents.enabled="plotkeeper""#, "features", "list"];

/// A Codex in `dir` that answers `answers` about its locks, records its calls, and prints `reply` for a prompt.
fn codex(dir: &Path, answers: &CodexAnswers, reply: &str) -> PathBuf {
    let replies = Behaviour {
        record: true,
        ..prints(reply)
    };
    fake_by_args(dir, "codex", &replies, answers)
}

/// The writer that runs `codex`, and the notices it raised.
fn writer(codex: &Path) -> (ClaudeWriter, Arc<Mutex<Vec<Option<String>>>>) {
    let folder = codex.parent().unwrap();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sink = heard.clone();
    let writer = ClaudeWriter::new(folder.join("no-claude"), folder.into())
        .with_codex(codex.into(), folder.into())
        .with_kind(WriterKind::Codex)
        .on_availability(move |notice| sink.lock().unwrap().push(notice));
    (writer, heard)
}

/// [`codex_answers`] with the answer to `asked` changed, or added before the others.
fn answering(asked: &'static [&'static str], change: impl FnOnce(&mut Behaviour)) -> CodexAnswers {
    let mut answers = codex_answers();
    if !answers.iter().any(|(suffix, _)| *suffix == asked) {
        answers.insert(0, (asked, Behaviour::default()));
    }
    let answer = answers.iter_mut().find(|(suffix, _)| *suffix == asked);
    change(&mut answer.unwrap().1);
    answers
}

/// [`codex_answers`] without the options `gone` in its help, whose keys it refuses a wrong value of as 0.177.4 does.
fn with_only_the_keys_of(gone: &[&str]) -> CodexAnswers {
    let mut answers = answering(HELP, |help| {
        for flag in gone {
            help.stdout = help.stdout.replace(flag, "--another");
        }
    });
    let refuses = |said: &str| Behaviour {
        stderr: format!(
            "Error: failed to load bootstrap configuration\n\nCaused by:\n    {said}\n"
        ),
        code: 1,
        ..Behaviour::default()
    };
    let web =
        "unknown variant `plotkeeper`, expected one of `disabled`, `cached`, `indexed`, `live`";
    let agents = r#"invalid type: string "plotkeeper", expected a boolean"#;
    answers.insert(0, (WEB_KEY, refuses(web)));
    answers.insert(0, (AGENTS_KEY, refuses(agents)));
    answers
}

fn request() -> WriterRequest {
    WriterRequest {
        user: "The change.".into(),
        model: Some("gpt-6-luna".into()),
        effort: Some("low".into()),
        timeout: Duration::from_secs(30),
        ..WriterRequest::default()
    }
}

/// Codex is called with the flags its help lists, else with the keys.
// @law: writer-has-no-tools
#[test]
fn codex_is_called_with_the_switches_it_has() {
    let features = |switch: &dyn Fn(&str) -> [String; 2]| {
        [
            "shell_tool",
            "hooks",
            "view_image",
            "apps",
            "image_generation",
            "goals",
            "sleep_tool",
            "multi_agent_v2",
            "code_mode_host",
        ]
        .map(switch)
        .concat()
        .join(" ")
    };
    let flags = features(&|name| ["--disable".into(), name.into()]);
    let keys = features(&|name| ["-c".into(), format!("features.{name}=false")]);
    let (effort, web) = (
        r#"-c model_reasoning_effort="low""#,
        r#"-c web_search="disabled""#,
    );
    for (case, answers, wanted) in [
        (
            "every flag",
            codex_answers(),
            format!("--effort low --web-search disabled --no-subagents {flags} -"),
        ),
        (
            "only --disable",
            with_only_the_keys_of(&["--web-search", "--no-subagents", "--effort"]),
            format!("{effort} {web} -c agents.enabled=false {flags} -"),
        ),
        (
            "only the keys",
            with_only_the_keys_of(&["--web-search", "--no-subagents", "--effort", "--disable"]),
            format!("{effort} {web} -c agents.enabled=false {keys} -"),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let codex = codex(dir.path(), &answers, OK);
        let reply = writer(&codex).0.complete(&request());
        assert_eq!(reply.map(|r| r.text), Ok("ok".into()), "{case}");
        let asked = codex_calls(&codex);
        assert_eq!(asked.len(), 1, "{case}");
        let args = asked[0].args.join(" ");
        let common = "exec --skip-git-repo-check -s read-only --ephemeral --ignore-user-config --ignore-rules --json --model gpt-6-luna";
        assert_eq!(args, format!("{common} {wanted}"), "{case}");
        assert_eq!(asked[0].stdin, "The change.", "{case}");
    }
}

/// A lock that is not confirmed by a line that says so: nothing is sent, by a call or by Test, and both say why in the same words.
// @law: writer-has-no-tools
#[test]
fn a_codex_that_does_not_confirm_every_lock_gets_nothing() {
    let help = |from: &'static str, to: &'static str| {
        answering(HELP, move |help| {
            help.stdout = help.stdout.replace(from, to);
        })
    };
    let features = |from: &str, to: &str| {
        let list = answering(FEATURES, |list| {
            assert!(list.stdout.contains(from), "{from}");
            list.stdout = list.stdout.replace(from, to);
        });
        (format!("{from:?} is {to:?}"), list, "Codex 0.180.0")
    };
    let said = |asked, stdout: &str, code| {
        answering(asked, |answer| {
            answer.stdout = stdout.into();
            answer.code = code;
        })
    };
    let old_agents = || {
        let mut answers = with_only_the_keys_of(&["--no-subagents"]);
        answers[0].1.stderr = "Error loading config.toml: invalid type: string \"plotkeeper\", expected struct AgentRoleToml\nin `agents`\n".into();
        answers
    };
    let row = |case: &str, answers| (case.to_string(), answers, "Codex 0.180.0");
    let mut rows = vec![
        // The key's question is then answered with the feature list, as by a Codex that dropped the key.
        row("no web search switch", help("--web-search", "--another")),
        row("no value that turns web search off", help("disabled, ", "")),
        row("no subagents switch", help("--no-subagents", "--another")),
        row("a subagents key of before 0.145.0", old_agents()),
        row("help that is no help", said(HELP, "Segmentation fault", 0)),
        row("help that fails", said(HELP, "", 1)),
        row("a list that is no list", said(FEATURES, "\u{fffd}{}", 0)),
        row(
            "a list that fails on an unknown feature",
            said(FEATURES, &codex_answers()[2].1.stdout, 1),
        ),
        (
            "no version".into(),
            said(VERSION, "Hello.", 0),
            "This Codex",
        ),
        (
            "a version that fails".into(),
            said(VERSION, "codex-cli 0.180.0", 1),
            "This Codex",
        ),
    ];
    for (name, stage) in [
        ("apps", "stable             "),
        ("code_mode_host", "stable             "),
        ("goals", "stable             "),
        ("hooks", "stable             "),
        ("image_generation", "stable             "),
        ("multi_agent_v2", "under development  "),
        ("shell_tool", "stable             "),
        ("sleep_tool", "stable             "),
        ("view_image", "stable             "),
    ] {
        let line = format!("{name:<18}{stage}false\n");
        rows.push(features(&line, &format!("{name:<18}{stage}true\n")));
        rows.push(features(&line, ""));
        // Codex takes the switch of a feature that it removed, and lists it as off, while its tool may be there for good.
        rows.push(features(
            &line,
            &format!("{name:<18}removed            false\n"),
        ));
    }
    for (case, answers, named) in rows {
        let dir = tempfile::tempdir().unwrap();
        let codex = codex(dir.path(), &answers, OK);
        let (writer, heard) = writer(&codex);
        let words = format!("{named} {CANNOT}");
        let tested = writer.test(WriterKind::Codex, "gpt-6-luna", "");
        assert_eq!(tested.map_err(|e| e.reason()), Err(words.clone()), "{case}");
        let called = writer.complete(&request());
        assert_eq!(
            called.map_err(|e| e.to_string()),
            Err(words.clone()),
            "{case}"
        );
        let notice = Some(format!("Summaries are off: {words}"));
        assert_eq!(*heard.lock().unwrap(), [notice], "{case}");
        for call in calls(&codex) {
            assert_eq!(call.stdin, "", "{case}: {:?}", call.args);
            assert_ne!(call.args.last().unwrap(), "-", "{case}");
        }
    }
}

/// Every way a text can reach Codex: none goes round the check.
// @law: writer-has-no-tools
#[test]
fn no_feature_reaches_a_codex_that_does_not_confirm_its_locks() {
    let dir = tempfile::tempdir().unwrap();
    let still_on = answering(FEATURES, |list| {
        list.stdout = list.stdout.replace(
            "shell_tool        stable             false",
            "shell_tool  stable  true",
        );
    });
    let codex = codex(dir.path(), &still_on, OK);
    let writer = Arc::new(writer(&codex).0);
    let words = format!("Codex 0.180.0 {CANNOT}");
    let setup = SummarySetup {
        model: "gpt-6-luna".into(),
        effort: "low".into(),
        ..SummarySetup::default()
    };
    let briefs = BriefsBy {
        writer: Arc::clone(&writer),
        kind: WriterKind::Codex,
        effort: "medium".into(),
    };
    const SOL: &str = "gpt-6.2-sol";
    let text = |reply: Result<studio_understanding::Written, _>| reply.map(|_| ());
    let brief = |reply: Result<pr_brief::BriefReply, _>| reply.map(|_| ());
    for (feature, outcome) in [
        ("the Goal", text(writer.goal(&["a prompt"]))),
        (
            "Design so far",
            text(writer.design(&[("t1".into(), "A reason.".into())])),
        ),
        ("Ask", text(writer.ask("an item", &[], "why?"))),
        (
            "a subagent's summary",
            text(writer.summarize_agent(&setup, "a prompt", "a message")),
        ),
        (
            "a name",
            text(writer.name(&setup, "a prompt", None, "/work")),
        ),
        (
            "a risk note",
            CardWriter::risk(&*writer, "rm -rf build", "/work").map(|_| ()),
        ),
        (
            "an explanation",
            brief(briefs.write_heard(SOL, "facts", "a prompt", &mut |_| {})),
        ),
        (
            "a claim check",
            brief(briefs.write_with_facts(SOL, CallKind::Check, "facts", "a prompt")),
        ),
        (
            "a pre-flight or Guard's sentence",
            brief(briefs.write(SOL, "a prompt")),
        ),
    ] {
        assert_eq!(
            outcome.map_err(|e| e.to_string()),
            Err(words.clone()),
            "{feature}"
        );
    }
    assert!(codex_calls(&codex).is_empty());
}

/// The answer is kept for one program file and one version: a Codex replaced while plotkeeper runs is asked again.
#[test]
fn a_codex_replaced_while_plotkeeper_runs_is_asked_again() {
    let dir = tempfile::tempdir().unwrap();
    let program = codex(dir.path(), &codex_answers(), OK);
    let (writer, _) = writer(&program);
    let call = || {
        writer
            .complete(&request())
            .map(|r| r.text)
            .map_err(|e| e.to_string())
    };
    let asked = || {
        calls(&program)
            .iter()
            .filter(|call| call.args == HELP)
            .count()
    };
    assert_eq!((call(), call()), (Ok("ok".into()), Ok("ok".into())));
    assert_eq!(asked(), 1, "asked once for one version");

    // Another version, which has the shell on again.
    let mut newer = answering(VERSION, |version| {
        version.stdout = "codex-cli 0.181.0\n".into();
    });
    newer[2].1.stdout = newer[2].1.stdout.replace(
        "shell_tool        stable             false",
        "shell_tool  stable  true",
    );
    codex(dir.path(), &newer, OK);
    assert_eq!(call(), Err(format!("Codex 0.181.0 {CANNOT}")));
    assert_eq!(codex_calls(&program).len(), 2);

    // Back to the first: a failed check is not kept, so no restart is needed.
    codex(dir.path(), &codex_answers(), OK);
    assert_eq!(call(), Ok("ok".into()));
    let before = asked();
    // Another file that names the same version.
    let copy = dir.path().join("copy");
    std::fs::copy(&program, &copy).unwrap();
    let day = Duration::from_secs(24 * 60 * 60);
    let file = std::fs::File::options().write(true).open(&copy).unwrap();
    file.set_modified(std::time::SystemTime::now() - day)
        .unwrap();
    drop(file);
    std::fs::rename(&copy, &program).unwrap();
    assert_eq!(call(), Ok("ok".into()));
    assert_eq!(asked(), before + 1);
}

/// Calls that start together wait for one check and share its answer, a refusal too.
#[test]
fn calls_that_start_together_ask_codex_once() {
    for (confirms, outcome) in [
        (true, Ok("ok".to_string())),
        (false, Err(format!("Codex 0.180.0 {CANNOT}"))),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut answers = answering(HELP, |help| help.wait = Duration::from_millis(800));
        if !confirms {
            answers[2].1.stdout.clear();
        }
        let codex = codex(dir.path(), &answers, OK);
        let writer = writer(&codex).0;
        let start = std::sync::Barrier::new(3);
        std::thread::scope(|scope| {
            let calls = [(); 3].map(|()| {
                scope.spawn(|| {
                    start.wait();
                    writer.complete(&request())
                })
            });
            for call in calls {
                let got = call
                    .join()
                    .unwrap()
                    .map(|r| r.text)
                    .map_err(|e| e.to_string());
                assert_eq!(got, outcome);
            }
        });
        let asked = calls(&codex)
            .iter()
            .filter(|call| call.args == HELP)
            .count();
        assert_eq!(asked, 1, "confirms: {confirms}");
        assert_eq!(codex_calls(&codex).len(), if confirms { 3 } else { 0 });
    }
}

/// The second line: a reply whose stream shows a tool is thrown away, whatever it says, and no more goes to Codex until Test passes.
/// Only the wrapper that runs nothing with the code host off and the two calls that list Codex's own resources are let pass.
// @law: writer-has-no-tools
#[test]
fn a_reply_that_shows_a_tool_is_thrown_away_and_ends_the_calls_until_test_passes() {
    let item = |item: &str| format!(r#"{{"type":"item.completed","item":{{"id":"i",{item}}}}}"#);
    for (used, item) in [
        (
            false,
            item(r#""type":"reasoning","text":"Let me run a command.""#),
        ),
        (
            false,
            item(r#""type":"error","message":"Model metadata not found.""#),
        ),
        (false, item(r#""type":"tool_call","tool":"exec""#)),
        (
            false,
            item(
                r#""type":"mcp_tool_call","server":"codex","tool":"list_mcp_resources","status":"completed""#,
            ),
        ),
        (
            false,
            item(r#""type":"mcp_tool_call","server":"codex","tool":"list_mcp_resource_templates""#),
        ),
        (
            true,
            item(r#""type":"command_execution","command":"ls","status":"completed""#),
        ),
        (true, item(r#""type":"web_search","query":"x""#)),
        (
            true,
            item(r#""type":"file_change","changes":[],"status":"failed""#),
        ),
        (true, item(r#""type":"tool_call","tool":"spawn_agent""#)),
        (true, item(r#""type":"tool_call","tool":"view_image""#)),
        (true, item(r#""type":"tool_call""#)),
        (true, item(r#""type":"sub_agent_activity""#)),
        (
            true,
            item(r#""type":"mcp_tool_call","server":"codex","tool":"read_mcp_resource""#),
        ),
        (
            true,
            item(r#""type":"mcp_tool_call","server":"github","tool":"list_mcp_resources""#),
        ),
        (true, item(r#""type":"something_new""#)),
        (true, item(r#""text":"no type""#)),
        // Only begun, as in a run that was stopped.
        (
            true,
            r#"{"type":"item.started","item":{"type":"command_execution","command":"ls"}}"#.into(),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let shows = format!("{item}\n{OK}\n");
        let program = codex(dir.path(), &codex_answers(), &shows);
        let (writer, heard) = writer(&program);
        let call = || {
            writer
                .complete(&request())
                .map(|r| r.text)
                .map_err(|e| e.to_string())
        };
        let test = || {
            writer
                .test(WriterKind::Codex, "gpt-6-luna", "")
                .map_err(|e| e.reason())
        };
        if !used {
            assert_eq!(
                (call(), call()),
                (Ok("ok".into()), Ok("ok".into())),
                "{item}"
            );
            continue;
        }
        let stopped = || Err(USED.to_string());
        assert_eq!(call(), stopped(), "{item}");
        assert_eq!(
            *heard.lock().unwrap(),
            [Some(format!("Summaries are off: {USED}"))]
        );
        // It would behave now, but only Test may say so, and one that shows a tool again does not.
        assert_eq!(test(), Err(USED.to_string()), "{item}");
        codex(dir.path(), &codex_answers(), OK);
        let sent = codex_calls(&program).len();
        assert_eq!(call(), stopped(), "{item}");
        assert_eq!(codex_calls(&program).len(), sent, "{item}");
        assert_eq!(test(), Ok(()), "{item}");
        assert_eq!(call(), Ok("ok".into()), "{item}");
    }
}

/// A run that used a tool and then ran past its time gave no reply, but the tool still ends the calls.
#[test]
fn a_tool_used_in_a_run_that_was_stopped_ends_the_calls_too() {
    let dir = tempfile::tempdir().unwrap();
    let hangs = Behaviour {
        record: true,
        wait: Duration::from_secs(60),
        ..prints("{\"type\":\"item.started\",\"item\":{\"type\":\"web_search\"}}\n")
    };
    let codex = fake_by_args(dir.path(), "codex", &hangs, &codex_answers());
    let (writer, _) = writer(&codex);
    let short = WriterRequest {
        timeout: Duration::from_secs(3),
        ..request()
    };
    for _ in 0..2 {
        assert_eq!(writer.complete(&short).unwrap_err().to_string(), USED);
    }
    assert_eq!(codex_calls(&codex).len(), 1);
}

/// An explanation whose claim check shows a tool says so and is not stored as if only its check had failed.
#[test]
fn an_explanation_ends_when_its_claim_check_shows_a_tool() {
    let dir = tempfile::tempdir().unwrap();
    let used = r#"{"type":"item.completed","item":{"type":"web_search","query":"x"}}"#;
    let codex = codex(dir.path(), &codex_answers(), &format!("{used}\n{OK}\n"));
    let briefs = BriefsBy {
        writer: Arc::new(writer(&codex).0),
        kind: WriterKind::Codex,
        effort: "medium".into(),
    };
    let facts = pr_brief::build_facts(&crate::pr_brief::source(&["alpha/a.rs"])).unwrap();
    let mut written: pr_brief::Brief = serde_json::from_value(serde_json::json!({
        "title": "A title",
        "chapters": [{ "behaviour": "story", "parts": ["alpha"], "title": "Alpha",
            "steps": [{ "k": "Now", "h": "It keeps order.", "b": "", "on": ["alpha"] }] }]
    }))
    .unwrap();
    let ended = pr_brief_check::claim_check_and_retry(
        &briefs,
        "gpt-6.2-sol",
        &facts,
        &facts.context,
        &mut written,
        &mut pr_brief::BriefRecord::default(),
        &mut |_| {},
        &mut |_| {},
    );
    assert_eq!(ended, Err(CallError::Locks(USED.into())));
}

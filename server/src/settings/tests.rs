use super::{
    BriefChoice, PrConsent, brief_backfill_in, brief_choice_in, edit_text, plain_json,
    pr_consent_in, reviews_alone_in, run_settings_in, save_brief_writer_in, save_explanations_in,
    save_pr_briefs_auto_in, save_writer_in, summaries_notice, summary_writer_in, write_in,
};
use serde_json::json;
use studio_understanding::WriterKind;

#[test]
fn a_runs_settings_are_its_projects_own_and_nothing_is_borrowed() {
    let text = r#"{ // Zed's format
        "backgroundRuns": { "harness": " claude ", "model": "sonnet", },
        "checks": { "/w": ["make"], "/w/app/": ["cargo test", " npm run check ", "", 3] },
        "setup": { "/w/app": " npm ci " },
    }"#;
    for (folder, project) in [("/w/app", "/w/app"), (r"\\?\c:\X\app", "C:/x/app")] {
        let settings = json!({
            "checks": {folder: ["cargo test"]},
            "setup": {folder: "npm ci"},
        });
        let run = run_settings_in(&settings.to_string(), project);
        assert_eq!(run.checks, ["cargo test"], "{folder}");
        assert_eq!(run.setup.as_deref(), Some("npm ci"), "{folder}");
    }
    let app = run_settings_in(text, "/w/app");
    assert_eq!(app.harness, "claude");
    assert_eq!(app.model.as_deref(), Some("sonnet"));
    assert_eq!(app.checks, ["cargo test", "npm run check"]);
    assert_eq!(app.setup.as_deref(), Some("npm ci"));
    // The longest folder that holds the project wins, on a path boundary.
    assert_eq!(run_settings_in(text, "/w/tool").checks, ["make"]);
    assert_eq!(run_settings_in(text, "/w/app2").checks, ["make"]);
    assert_eq!(run_settings_in(text, "/w/app2").setup, None);
    // No entry: no checks, and no default list.
    let none = run_settings_in(text, "/elsewhere");
    assert!(none.checks.is_empty());
    let empty = run_settings_in("{ broken", "/w/app");
    assert_eq!(
        (empty.harness.as_str(), empty.model, empty.checks.len()),
        ("claude", None, 0)
    );
}

#[test]
fn micro_worlds_read_dsh_visuals_folder_with_the_home_folder_for_a_tilde() {
    let home = std::path::Path::new("/Users/d");
    let at = |text: &str| super::micro_worlds_dsh_visual_in(text, home);
    assert_eq!(
        at(r#"{ "microWorlds": { "dshVisual": "~/work/dsh-visual/scripts", }, }"#),
        Some("/Users/d/work/dsh-visual/scripts".into())
    );
    assert_eq!(
        at(r#"{ "microWorlds": { "dshVisual": " /opt/dsh/scripts " } }"#),
        Some("/opt/dsh/scripts".into())
    );
    for unset in [
        r#"{}"#,
        r#"{ "microWorlds": { "dshVisual": "" } }"#,
        r#"{ "microWorlds": { "dshVisual": 3 } }"#,
        "{ broken",
    ] {
        assert_eq!(at(unset), None, "{unset}");
    }
}

#[test]
fn the_plan_is_unknown_until_settings_name_one_and_a_malformed_one_reads_as_unknown() {
    use crate::run_cost::PlanKind;
    let plan = |kind, confirmed| super::Plan { kind, confirmed };
    let rows = [
        // Unset, and a file that does not parse.
        (r#"{}"#, plan(PlanKind::Unknown, false)),
        ("{ broken", plan(PlanKind::Unknown, false)),
        // Each kind, detected (confirmed missing reads as not confirmed) or confirmed.
        (
            r#"{ "plan": { "kind": "pro" } }"#,
            plan(PlanKind::Pro, false),
        ),
        (
            r#"{ "plan": { "kind": "max", "confirmed": false } }"#,
            plan(PlanKind::Max, false),
        ),
        (
            r#"{ "plan": { "kind": "ultra", "confirmed": true }, }"#,
            plan(PlanKind::Ultra, true),
        ),
        (
            r#"{ "plan": { "kind": "api", "confirmed": true } }"#,
            plan(PlanKind::Api, true),
        ),
        (
            r#"{ "plan": { "kind": "unknown", "confirmed": true } }"#,
            plan(PlanKind::Unknown, true),
        ),
        // Malformed: unknown and not confirmed.
        (r#"{ "plan": "max" }"#, plan(PlanKind::Unknown, false)),
        (
            r#"{ "plan": { "kind": "gold", "confirmed": true } }"#,
            plan(PlanKind::Unknown, false),
        ),
        (
            r#"{ "plan": { "confirmed": true } }"#,
            plan(PlanKind::Unknown, false),
        ),
        (
            r#"{ "plan": { "kind": "max", "confirmed": "yes" } }"#,
            plan(PlanKind::Unknown, false),
        ),
    ];
    for (text, want) in rows {
        assert_eq!(super::plan_in(text), want, "{text}");
    }
}

#[test]
fn a_picked_plan_is_confirmed_and_a_detected_one_never_goes_over_a_confirmed_one() {
    use crate::run_cost::PlanKind::{Api, Max, Pro, Ultra, Unknown};
    let plan = |kind, confirmed| super::Plan { kind, confirmed };
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("settings.json");
    let mine = |plan: &str| format!("{{ // mine\n  {plan}\n}}");
    // (the file before, none for no file; Daniel's pick or detection's find; the plan read back; whether the file changed)
    let rows = [
        (None, Ok(Pro), plan(Pro, true), true),
        // Confirm: the detected kind, picked.
        (
            Some(mine(r#""plan": { "kind": "max", "confirmed": false }"#)),
            Ok(Max),
            plan(Max, true),
            true,
        ),
        (
            Some(mine(r#""plan": { "kind": "ultra", "confirmed": true }"#)),
            Ok(Api),
            plan(Api, true),
            true,
        ),
        // Detection writes its find unconfirmed, over nothing or over its own earlier find.
        (None, Err(Max), plan(Max, false), true),
        (
            Some(mine(r#""plan": { "kind": "max", "confirmed": false }"#)),
            Err(Pro),
            plan(Pro, false),
            true,
        ),
        (
            Some(mine(r#""plan": { "kind": "api", "confirmed": false }"#)),
            Err(Unknown),
            plan(Unknown, false),
            true,
        ),
        // Never over a confirmed plan, and nothing when it finds what is there.
        (
            Some(mine(r#""plan": { "kind": "ultra", "confirmed": true }"#)),
            Err(Api),
            plan(Ultra, true),
            false,
        ),
        (
            Some(mine(r#""plan": { "kind": "unknown", "confirmed": true }"#)),
            Err(Max),
            plan(Unknown, true),
            false,
        ),
        (
            Some(mine(r#""explanations": true"#)),
            Err(Unknown),
            plan(Unknown, false),
            false,
        ),
        (
            Some(mine(r#""plan": { "kind": "pro", "confirmed": false }"#)),
            Err(Pro),
            plan(Pro, false),
            false,
        ),
        // A `plan` that does not read is Daniel's to fix: it reads as unknown, and detection leaves it.
        (
            Some(mine(r#""plan": { "kind": "gold", "confirmed": true }"#)),
            Err(Max),
            plan(Unknown, false),
            false,
        ),
        (
            Some(mine(r#""plan": "max""#)),
            Err(Pro),
            plan(Unknown, false),
            false,
        ),
    ];
    for (before, write, want, changed) in rows {
        std::fs::remove_file(&file).ok();
        if let Some(before) = &before {
            std::fs::write(&file, before).unwrap();
        }
        let wrote = match write {
            Ok(pick) => Some(super::write_plan(&file, before.as_deref(), pick, true).unwrap()),
            Err(found) => super::detected_plan_in(&file, found).unwrap(),
        };
        let after = std::fs::read_to_string(&file).unwrap_or_default();
        // The file holds what was returned, and the plan reads back as the build before this one reads it (`plan_in`, #1060).
        assert_eq!(
            super::plan_in(&after),
            want,
            "{before:?} {write:?}: {after}"
        );
        assert_eq!(wrote.is_some(), changed, "{before:?} {write:?}");
        assert_eq!(
            after != before.clone().unwrap_or_default(),
            changed,
            "{before:?} {write:?}"
        );
        if let Some(wrote) = wrote {
            assert_eq!(wrote, after);
            assert_eq!(after.contains("// mine"), before.is_some(), "{after}");
        }
    }
    // A page that read an older text is refused.
    std::fs::write(&file, "{}").unwrap();
    assert!(super::write_plan(&file, Some("{ }"), Pro, true).is_err());
}

#[test]
fn the_explanations_switch_writes_its_one_key_and_keeps_the_rest() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("settings.json");
    std::fs::write(&file, "{ // mine\n  \"checks\": {},\n}").unwrap();
    let before = std::fs::read_to_string(&file).unwrap();
    let off = save_explanations_in(&file, Some(&before), false).unwrap();
    let json: serde_json::Value = serde_json::from_str(&plain_json(&off)).unwrap();
    assert_eq!(json["explanations"], json!(false), "{off}");
    assert!(off.contains("// mine"), "{off}");
    let on = save_explanations_in(&file, Some(&off), true).unwrap();
    let json: serde_json::Value = serde_json::from_str(&plain_json(&on)).unwrap();
    assert_eq!(json["explanations"], json!(true), "{on}");
    // A page that read an older text is refused.
    assert!(save_explanations_in(&file, Some(&before), false).is_err());
}

#[test]
fn a_saved_writer_is_read_back_as_the_same_writer() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("settings.json");
    for kind in WriterKind::ALL {
        let text = save_writer_in(&file, None, kind, "auto", "").unwrap();
        assert_eq!(summary_writer_in(&text), kind, "{text}");
        std::fs::remove_file(&file).unwrap();
    }
}

#[test]
fn a_fresh_home_gets_no_summaries_until_a_writer_passes_test() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("plotkeeper");
    assert!(!super::summaries_open(&data));
    // The start then makes the writer's folder; the next start is still gated.
    std::fs::create_dir_all(data.join("card-writer")).unwrap();
    assert!(!super::summaries_open(&data));
    super::open_summaries(&data).unwrap();
    assert!(super::summaries_open(&data));
}

#[test]
fn a_data_folder_an_earlier_plotkeeper_used_writes_summaries_with_no_test() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("plotkeeper");
    std::fs::create_dir_all(data.join("card-writer")).unwrap();
    std::fs::write(data.join("events.jsonl"), "").unwrap();
    assert!(super::summaries_open(&data));
    assert!(super::summaries_open(&data), "and at every start after");
}

#[test]
fn a_settings_file_that_names_the_writer_writes_summaries_with_no_test() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("plotkeeper");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("settings.json"),
        "{ \"summaries\": { \"writer\": \"agy\", }, }",
    )
    .unwrap();
    assert!(super::summaries_open(&data));
    // A key that names no writer is not that.
    std::fs::write(
        data.join("settings.json"),
        r#"{ "summaries": { "model": "haiku" } }"#,
    )
    .unwrap();
    assert!(!super::summaries_open(&data));
}

fn path(keys: &[&str]) -> Vec<String> {
    keys.iter().map(ToString::to_string).collect()
}

fn parsed(text: &str) -> serde_json::Value {
    serde_json::from_str(&plain_json(text)).unwrap()
}

#[test]
fn the_brief_backfill_is_two_hours_unless_the_settings_say_otherwise() {
    let default = studio_core::CatchUp::default();
    assert_eq!(default.window_ms, 7_200_000);
    assert_eq!(brief_backfill_in(""), default);
    assert_eq!(
        brief_backfill_in("{ \"catchUp\": { \"hours\": \"x\" } }"),
        default
    );
    let set = brief_backfill_in("{ // wider\n \"catchUp\": { \"hours\": 6, }, }");
    assert_eq!(set.window_ms, 21_600_000);
}

#[test]
fn the_brief_backfill_reads_its_new_key_first_and_the_old_catch_up_key_when_it_is_absent() {
    let new = brief_backfill_in(r#"{ "briefBackfill": { "hours": 4 } }"#);
    assert_eq!(new.window_ms, 14_400_000);
    let both =
        brief_backfill_in(r#"{ "briefBackfill": { "hours": 1 }, "catchUp": { "hours": 6 } }"#);
    assert_eq!(both.window_ms, 3_600_000, "the new key wins");
    let old = brief_backfill_in(r#"{ "catchUp": { "hours": 6 } }"#);
    assert_eq!(old.window_ms, 21_600_000, "the old key still works");
}

#[test]
#[allow(clippy::too_many_lines, reason = "a table of cases, one per row")]
fn a_projects_answer_is_its_own_then_the_saved_auto_then_not_asked() {
    use PrConsent::{Ask, Off, On};
    // A case: the file, and the answers of the project /w/app, of its neighbour /w/tool, and of the folder /w/app/ui.
    for (text, app, tool, inside) in [
        // Nothing answered.
        ("", Ask, Ask, Ask),
        (" \n", Ask, Ask, Ask),
        ("{}", Ask, Ask, Ask),
        (r#"{ "prBriefs": { "model": "sonnet" } }"#, Ask, Ask, Ask),
        (r#"{ "prBriefs": { "projects": {} } }"#, Ask, Ask, Ask),
        // A file that cannot be read as settings.
        ("not json", Off, Off, Off),
        ("// only a comment", Off, Off, Off),
        ("[]", Off, Off, Off),
        ("null", Off, Off, Off),
        (r#"{ "prBriefs": { "auto": true"#, Off, Off, Off),
        (r#"{ "prBriefs": 5 }"#, Off, Off, Off),
        (r#"{ "prBriefs": null }"#, Off, Off, Off),
        (r#"{ "prBriefs": [] }"#, Off, Off, Off),
        (
            r#"{ "prBriefs": { "auto": true, "projects": ["/w/app"] } }"#,
            Off,
            Off,
            Off,
        ),
        (
            r#"{ "prBriefs": { "auto": true, "projects": null } }"#,
            Off,
            Off,
            Off,
        ),
        // The project's own value, which no other project and no folder inside it takes.
        (
            r#"{ "prBriefs": { "projects": { "/w/app": true } } }"#,
            On,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app/": true, }, }, } // on"#,
            On,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app": false } } }"#,
            Off,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app": "yes" } } }"#,
            Off,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app": null } } }"#,
            Off,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w": true } } }"#,
            Ask,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "projects": { "": true, "/": true } } }"#,
            Ask,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app": true, "/w/tool": false } } }"#,
            On,
            Off,
            Ask,
        ),
        // `auto`, for the projects with no value of their own.
        (r#"{ "prBriefs": { "auto": true } }"#, On, On, On),
        (r#"{ "prBriefs": { "auto": false } }"#, Off, Off, Off),
        (r#"{ "prBriefs": { "auto": "yes" } }"#, Off, Off, Off),
        (r#"{ "prBriefs": { "auto": null } }"#, Off, Off, Off),
        (
            r#"{ "prBriefs": { "auto": true, "projects": { "/w/app": false } } }"#,
            Off,
            On,
            On,
        ),
        (
            r#"{ "prBriefs": { "auto": false, "projects": { "/w/app": true } } }"#,
            On,
            Off,
            Off,
        ),
        (
            r#"{ "prBriefs": { "auto": 1, "projects": { "/w/app": true } } }"#,
            On,
            Off,
            Off,
        ),
        // Two keys that name one folder: `false` wins, in either order, and the same key twice.
        (
            r#"{ "prBriefs": { "projects": { "/w/app": true, "/w/app/": false } } }"#,
            Off,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app": false, "/w/app/": true } } }"#,
            Off,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app": true, "/w/app/": true } } }"#,
            On,
            Ask,
            Ask,
        ),
        // The very same key twice is no exception.
        (
            r#"{ "prBriefs": { "projects": { "/w/app": false, "/w/app": true } } }"#,
            Off,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app": true, "/w/app": false } } }"#,
            Off,
            Ask,
            Ask,
        ),
        // Any other key twice: the last holds, as every JSON reader takes it.
        (
            r#"{ "prBriefs": { "auto": true, "auto": false } }"#,
            Off,
            Off,
            Off,
        ),
        (
            r#"{ "prBriefs": { "auto": false, "auto": true } }"#,
            On,
            On,
            On,
        ),
        (
            r#"{ "prBriefs": { "auto": true }, "prBriefs": { "auto": false } }"#,
            Off,
            Off,
            Off,
        ),
        (
            r#"{ "prBriefs": { "auto": true }, "prBriefs": {} }"#,
            Ask,
            Ask,
            Ask,
        ),
        (
            r#"{ "prBriefs": { "auto": true }, "prBriefs": 5 }"#,
            Off,
            Off,
            Off,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app": true }, "projects": { "/w/app": false } } }"#,
            Off,
            Ask,
            Ask,
        ),
    ] {
        let answers = ["/w/app", "/w/tool", "/w/app/ui"]
            .map(|project| pr_consent_in(text, project, Some(WriterKind::Claude)));
        assert_eq!(answers, [app, tool, inside], "{text}");
    }
    // A Windows path, as `checks` compares it: either slash, any case, the long prefix.
    let windows = r#"{ "prBriefs": { "projects": { "\\\\?\\c:\\X\\app": true, "D:/w": false } } }"#;
    for (project, answer) in [
        ("C:/x/app", On),
        (r"C:\x\APP", On),
        ("C:/x/app/ui", Ask),
        ("C:/x", Ask),
        ("d:/W", Off),
    ] {
        let read = pr_consent_in(windows, project, Some(WriterKind::Claude));
        assert_eq!(read, answer, "{project}");
    }
}

/// A yes for Claude Code alone.
const CLAUDE: &[WriterKind] = &[WriterKind::Claude];

/// A value of `/w/app` or of `auto`, and what starts by itself under it: explanations by Claude Code and by Codex, then the Map text
/// review, which Claude Code runs, while Claude Code and while Codex writes the explanations.
#[test]
fn a_yes_starts_only_what_the_providers_it_names_would_run() {
    use PrConsent::{Again, Ask, Off, On};
    let own = |value: &str| format!(r#""projects": {{ "/w/app": {value} }}"#);
    let two = |a: &str, b: &str| format!(r#""projects": {{ "/w/app": {a}, "/w/app/": {b} }}"#);
    for (of, claude, codex, review, review_beside_codex) in [
        (r#""projects": {}"#.into(), Ask, Ask, false, false),
        // Yeses from before a yes named anyone.
        (own("true"), On, Again, true, false),
        (r#""auto": true"#.into(), On, Again, true, false),
        (own("false"), Off, Off, false, false),
        (own("[]"), Again, Again, false, false),
        (own(r#"["codex"]"#), Again, On, false, false),
        (own(r#"["claude"]"#), On, Again, true, false),
        (
            own(r#"["codex", "claude", /* both */]"#),
            On,
            On,
            true,
            true,
        ),
        (own(r#"["claude", "claude"]"#), On, Again, true, false),
        (own(r#"["cursor"]"#), Again, Again, false, false),
        // Not understood, so off, whatever else it names.
        (own(r#"["codxe"]"#), Off, Off, false, false),
        (own(r#"["codex", "Claude"]"#), Off, Off, false, false),
        (own(r#"["codex", "claude", 5]"#), Off, Off, false, false),
        (own(r#"[["codex", "claude"]]"#), Off, Off, false, false),
        (own(r#""codex""#), Off, Off, false, false),
        (own(r#"{ "claude": true }"#), Off, Off, false, false),
        (own("null"), Off, Off, false, false),
        (
            r#""auto": ["claude", "codex"]"#.into(),
            Off,
            Off,
            false,
            false,
        ),
        // The project's own list wins over `auto`.
        (
            format!(r#""auto": true, {}"#, own("[]")),
            Again,
            Again,
            false,
            false,
        ),
        // Two keys that name one folder: only what both say yes to.
        (
            two(r#"["codex"]"#, r#"["codex", "claude"]"#),
            Again,
            On,
            false,
            false,
        ),
        (two("true", r#"["codex"]"#), Again, Again, false, false),
        (two(r#"["claude"]"#, "true"), On, Again, true, false),
        (two(r#"["codex"]"#, "false"), Off, Off, false, false),
        (two(r#"["codxe"]"#, r#"["codex"]"#), Off, Off, false, false),
    ] {
        let with = |writer: &str| format!(r#"{{ "prBriefs": {{ "writer": "{writer}", {of} }} }}"#);
        let explains = |writer| pr_consent_in(&with("claude"), "/w/app", Some(writer));
        assert_eq!(
            [WriterKind::Claude, WriterKind::Codex].map(explains),
            [claude, codex],
            "{of}"
        );
        let reviews = |writer| reviews_alone_in(&with(writer), "/w/app");
        assert_eq!(
            ["claude", "codex"].map(reviews),
            [review, review_beside_codex],
            "{of}"
        );
    }
    // Nobody the settings can name writes, or no run can start on the harness they name.
    let yes = own(r#"["claude", "codex"]"#);
    let nobody = format!(r#"{{ "prBriefs": {{ "writer": "copilot", {yes} }} }}"#);
    assert_eq!(pr_consent_in(&nobody, "/w/app", None), Off);
    assert!(!reviews_alone_in(&nobody, "/w/app"));
    for (harness, reviews) in [("claude", true), ("codex", false), ("nope", false)] {
        let text = format!(
            r#"{{ "backgroundRuns": {{ "harness": "{harness}" }}, "prBriefs": {{ {yes} }} }}"#
        );
        assert_eq!(reviews_alone_in(&text, "/w/app"), reviews, "{harness}");
    }
}

/// `pr_consent_in` of plotkeeper 0.12.0, which the release commit of 0.13.0 has unchanged: what an older one makes of a file this one wrote.
fn read_by_0_12_0(text: &str, project: &str) -> PrConsent {
    use super::{CstObject, CstObjectProp, answers_of, named, parsed};
    let object = |of: &CstObject, name: &str| named(of, name).pop().map(|prop| prop.object_value());
    let Some(root) = parsed(text).ok().and_then(|root| root.object_value()) else {
        return PrConsent::Off;
    };
    let briefs = match object(&root, "prBriefs") {
        None => return PrConsent::Ask,
        Some(None) => return PrConsent::Off,
        Some(Some(briefs)) => briefs,
    };
    let mut answers = match object(&briefs, "projects") {
        None => vec![],
        Some(None) => return PrConsent::Off,
        Some(Some(projects)) => answers_of(&projects, project),
    };
    if answers.is_empty() {
        answers.extend(named(&briefs, "auto").pop());
    }
    let yes = |prop: &CstObjectProp| {
        prop.value()
            .and_then(|value| value.as_boolean_lit())
            .is_some_and(|value| value.value())
    };
    match answers.as_slice() {
        [] => PrConsent::Ask,
        answers if answers.iter().all(yes) => PrConsent::On,
        _ => PrConsent::Off,
    }
}

#[test]
fn plotkeeper_0_12_0_reads_a_list_as_off_and_its_own_yes_still_means_claude_code() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let before = r#"{ "prBriefs": { "projects": { "/w/app": true, "/w/tool": true } } }"#;
    std::fs::write(&file, before).unwrap();
    let text = save_pr_briefs_auto_in(&file, Some(before), "/w/app", Some(CLAUDE), None).unwrap();
    assert_eq!(read_by_0_12_0(&text, "/w/app"), PrConsent::Off, "{text}");
    assert_eq!(read_by_0_12_0(&text, "/w/tool"), PrConsent::On, "{text}");
    for list in ["[]", r#"["codex"]"#, r#"["codex", "claude"]"#] {
        let text = format!(r#"{{ "prBriefs": {{ "projects": {{ "/w/app": {list} }} }} }}"#);
        assert_eq!(read_by_0_12_0(&text, "/w/app"), PrConsent::Off, "{list}");
    }
}

#[test]
fn an_answer_is_saved_to_the_key_that_names_the_folder_and_takes_effect() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    // A case: the file, the project, and what is saved for "on" and "off" (the text with ON in place of the value).
    for (text, project, saved) in [
        ("{}", "/w/app", r#"{"prBriefs":{"projects":{"/w/app":ON}}}"#),
        (
            r#"{ "prBriefs": { "auto": false, "projects": { "/w/tool": true } } }"#,
            "/w/app",
            r#"{"prBriefs":{"auto":false,"projects":{"/w/tool":true,"/w/app":ON}}}"#,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app/": "yes", "/w": false } } }"#,
            "/w/app",
            r#"{"prBriefs":{"projects":{"/w/app/":ON,"/w":false}}}"#,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app/": true, "/w/app": false } } }"#,
            "/w/app",
            r#"{"prBriefs":{"projects":{"/w/app/":ON,"/w/app":ON}}}"#,
        ),
        // Every repeat of the folder's key is written, since a `false` left among them would win.
        (
            r#"{ "prBriefs": { "projects": { "/w/app": false, "/w/app/": 1, "/w/app": true, "/w/app": false } } }"#,
            "/w/app",
            r#"{"prBriefs":{"projects":{"/w/app":ON,"/w/app/":ON}}}"#,
        ),
        // Of any other key written twice, the one that is read is the one written.
        (
            r#"{ "prBriefs": { "auto": 1 }, "prBriefs": { "projects": { "/w/app": 1 }, "projects": {} } }"#,
            "/w/app",
            r#"{"prBriefs":{"projects":{"/w/app":ON}}}"#,
        ),
        (
            r#"{ "prBriefs": { "projects": {} }, "prBriefs": { "projects": { "/w/app": 1 } } }"#,
            "/w/app",
            r#"{"prBriefs":{"projects":{"/w/app":ON}}}"#,
        ),
        (
            r#"{ "prBriefs": { "projects": { "/w/app": false } }, "prBriefs": { "auto": false, "auto": true, "projects": { "/w/app": 1 }, "projects": { "/w/app": true, "/w/app": false } } }"#,
            "/w/app",
            r#"{"prBriefs":{"auto":true,"projects":{"/w/app":ON}}}"#,
        ),
        (
            r#"{ "prBriefs": { "projects": { "c:\\X\\app": false } } }"#,
            "C:/x/app",
            r#"{"prBriefs":{"projects":{"c:\\X\\app":ON}}}"#,
        ),
    ] {
        for (yes, answer) in [(Some(CLAUDE), PrConsent::On), (None, PrConsent::Off)] {
            let on = json!(yes.map_or(json!(false), |yes| json!(yes)));
            std::fs::write(&file, text).unwrap();
            let written = save_pr_briefs_auto_in(&file, Some(text), project, yes, None).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
            let saved: serde_json::Value =
                serde_json::from_str(&saved.replace("ON", &on.to_string())).unwrap();
            assert_eq!(parsed(&written), saved, "{text} {on}");
            let read = pr_consent_in(&written, project, Some(WriterKind::Claude));
            assert_eq!(read, answer, "{text} {on}");
        }
    }
    // Refused, the file left as it is: a text the page did not read, and a `projects` that is not an object.
    let broken = r#"{ "prBriefs": { "projects": 5 } }"#;
    std::fs::write(&file, broken).unwrap();
    let save =
        |expected| save_pr_briefs_auto_in(&file, Some(expected), "/w/app", Some(CLAUDE), None);
    let refused = save("{}").unwrap_err();
    assert!(refused.contains("changed since"), "{refused}");
    let refused = save(broken).unwrap_err();
    assert_eq!(refused, "prBriefs.projects is not an object");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), broken);
}

#[test]
fn who_writes_explanations_is_claude_at_opus_and_low_unless_the_settings_name_another() {
    use WriterKind::{Claude, Codex};
    let briefs = |of: &str| format!(r#"{{ "prBriefs": {{ {of} }} }}"#);
    for (text, writer, model, effort) in [
        (String::new(), Some(Claude), "opus", "low"),
        ("not json".into(), Some(Claude), "opus", "low"),
        (briefs(r#""model": """#), Some(Claude), "opus", "low"),
        (briefs(r#""model": 3"#), Some(Claude), "opus", "low"),
        (
            "{ // the briefs\n \"prBriefs\": { \"model\": \"sonnet\", }, }".into(),
            Some(Claude),
            "sonnet",
            "low",
        ),
        (
            "{\n  \"prBriefs\": { \"model\": \"sonnet\", \"effort\": \"medium\" }, // cheaper\n}\n"
                .into(),
            Some(Claude),
            "sonnet",
            "medium",
        ),
        // Claude's own effort: no --effort at all.
        (briefs(r#""effort": "default""#), Some(Claude), "opus", ""),
        (briefs(r#""effort": """#), Some(Claude), "opus", ""),
        (briefs(r#""effort": "turbo""#), Some(Claude), "opus", "low"),
        // The summaries' settings are their own.
        (
            r#"{ "summaries": { "writer": "codex", "model": "haiku", "effort": "high" } }"#.into(),
            Some(Claude),
            "opus",
            "low",
        ),
        (briefs(r#""writer": "claude""#), Some(Claude), "opus", "low"),
        (
            briefs(r#""writer": "codex""#),
            Some(Codex),
            "gpt-6.2-sol",
            "medium",
        ),
        // A model of another writer is kept as it is written, so it is refused by name and never swapped. Codex has one effort.
        (
            briefs(r#""writer": "codex", "model": "opus", "effort": "low""#),
            Some(Codex),
            "opus",
            "medium",
        ),
        // One that writes none, or that nobody knows, is no writer: never Claude in its place.
        (briefs(r#""writer": "copilot""#), None, "opus", "low"),
        (briefs(r#""writer": "Codex""#), None, "opus", "low"),
        (briefs(r#""writer": 3"#), None, "opus", "low"),
    ] {
        let want = BriefChoice {
            writer,
            model: model.into(),
            effort: effort.into(),
        };
        assert_eq!(brief_choice_in(&text), want, "{text}");
    }
}

#[test]
fn a_picked_explanation_writer_is_saved_whole_and_an_unlisted_model_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let before = "{\n  // mine\n  \"prBriefs\": { \"model\": \"haiku\", \"projects\": { \"/w/app\": true } }\n}\n";
    std::fs::write(&file, before).unwrap();
    for (writer, model) in [
        (WriterKind::Codex, "opus"),
        (WriterKind::Codex, "gpt-6-luna"),
        (WriterKind::Claude, "haiku"),
        (WriterKind::Copilot, "auto"),
    ] {
        let refused = save_brief_writer_in(&file, Some(before), writer, model).unwrap_err();
        assert!(refused.contains(model), "{refused}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    }
    let mut text = before.to_string();
    for (writer, model, effort) in [
        (WriterKind::Codex, "gpt-6.2-sol", "medium"),
        (WriterKind::Claude, "sonnet", "medium"),
        (WriterKind::Claude, "opus", "low"),
    ] {
        text = save_brief_writer_in(&file, Some(&text), writer, model).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        let want = BriefChoice {
            writer: Some(writer),
            model: model.into(),
            effort: effort.into(),
        };
        assert_eq!(brief_choice_in(&text), want);
        assert!(text.contains("// mine"), "{text}");
    }
    let stale = save_brief_writer_in(&file, Some(before), WriterKind::Codex, "gpt-6.2-sol");
    assert!(stale.unwrap_err().contains("changed since"));
}

/// A project's yes was for the providers the page named, so one drawn before another was picked saves nothing.
#[test]
fn a_yes_that_names_others_than_would_run_now_saves_nothing_and_says_why() {
    use WriterKind::{Claude, Codex};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let of = |writer: &str| format!(r#"{{ "prBriefs": {{ "writer": "{writer}" }} }}"#);
    // (the settings' writer, who reviews map text here, whom the page named, what is saved or why not)
    #[allow(clippy::type_complexity, reason = "a table's row")]
    let cases: [(
        &str,
        Option<WriterKind>,
        &[WriterKind],
        Result<serde_json::Value, &str>,
    ); 9] = [
        ("claude", Some(Claude), &[Claude], Ok(json!(["claude"]))),
        ("claude", None, &[Claude], Ok(json!(["claude"]))),
        ("codex", None, &[Codex], Ok(json!(["codex"]))),
        (
            "codex",
            Some(Claude),
            &[Codex, Claude],
            Ok(json!(["codex", "claude"])),
        ),
        (
            "codex",
            Some(Claude),
            &[Claude, Codex],
            Ok(json!(["codex", "claude"])),
        ),
        (
            "codex",
            Some(Claude),
            &[Claude],
            Err("it named Claude Code, and now Codex and Claude Code would get the code"),
        ),
        (
            "codex",
            None,
            &[Codex, Claude],
            Err("it named Codex and Claude Code, and now Codex would get the code"),
        ),
        (
            "claude",
            Some(Claude),
            &[],
            Err("it named no program, and now Claude Code would get the code"),
        ),
        (
            "copilot",
            Some(Claude),
            &[Claude],
            Err("no program that can write explanations is picked"),
        ),
    ];
    for (writer, reviewer, named, want) in cases {
        let case = format!("{writer} {reviewer:?} {named:?}");
        let text = of(writer);
        std::fs::write(&file, &text).unwrap();
        // The page that pressed may not have read the newer file either: why is still that others would get the code.
        for expected in [text.as_str(), "{}"] {
            let saved =
                save_pr_briefs_auto_in(&file, Some(expected), "/w/app", Some(named), reviewer);
            match &want {
                Err(why) => assert!(saved.unwrap_err().contains(why), "{case}"),
                Ok(_) if expected == "{}" => assert!(saved.unwrap_err().contains("changed since")),
                Ok(list) => {
                    let saved = parsed(&saved.unwrap());
                    assert_eq!(saved["prBriefs"]["projects"]["/w/app"], *list, "{case}");
                    std::fs::write(&file, &text).unwrap();
                }
            }
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "{case}");
        }
        // A no names nobody.
        assert!(save_pr_briefs_auto_in(&file, Some(&text), "/w/app", None, reviewer).is_ok());
    }
}

/// Picking another provider takes it out of every answer in the write that saves the pick, and leaves every other byte, comments too.
#[test]
fn picking_another_provider_asks_each_project_again_in_the_same_write() {
    use WriterKind::{Claude, Codex};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let model = |writer: WriterKind| writer.brief_models()[0].model;
    let pick = |text: &str, writer: WriterKind| {
        std::fs::write(&file, text).unwrap();
        let written = save_brief_writer_in(&file, Some(text), writer, model(writer)).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
        written
    };
    // (the writer before, the one picked, the answers before, and after); WRITER is the three keys of the pick.
    for (from, to, before, after) in [
        // To Codex: a yes from before is Claude Code's, and stays.
        (
            Claude,
            Codex,
            r#""auto": true, "projects": { "/a": true, "/b": ["claude"], "/c": ["codex", "claude"], "/d": false }"#,
            r#""auto": true, "projects": { "/a": true, "/b": ["claude"], "/c": ["claude"], "/d": false }"#,
        ),
        // Back to Claude Code: every yes that names it goes, `auto` too.
        (
            Codex,
            Claude,
            r#""auto": true, "projects": { "/a": true, "/b": ["claude", "claude"], "/c": ["codex", "claude"], "/d": false }"#,
            r#""projects": { "/a": [], "/b": [], "/c": ["codex"], "/d": false }"#,
        ),
        (
            Codex,
            Claude,
            r#""projects": {}, "auto": true"#,
            r#""projects": {}"#,
        ),
        // An earlier `false`, which nothing read, must not come back as the answer of every project.
        (
            Codex,
            Claude,
            r#""auto": false, "auto": true, "projects": {}"#,
            r#""projects": {}"#,
        ),
        (
            Codex,
            Claude,
            r#""auto": false, "projects": {}"#,
            r#""auto": false, "projects": {}"#,
        ),
        // What is not understood stays off.
        (
            Codex,
            Claude,
            r#""auto": "yes", "projects": { "/a": "yes", "/b": ["claude", "codxe"], "/c": ["claude", 5], "/d": null }"#,
            r#""auto": "yes", "projects": { "/a": "yes", "/b": ["codxe"], "/c": [5], "/d": null }"#,
        ),
        (
            Codex,
            Claude,
            r#""projects": 5, "auto": true"#,
            r#""projects": 5"#,
        ),
        // Another model of the same provider changes no company.
        (
            Claude,
            Claude,
            r#""auto": true, "projects": { "/a": ["claude"] }"#,
            r#""auto": true, "projects": { "/a": ["claude"] }"#,
        ),
        // Comments stay, wherever they stand.
        (
            Codex,
            Claude,
            "// a\n    /* b */ \"auto\": true, // c\n    \"projects\": { // d\n      \"/a\": true, // e\n      \"/b\": [\n        \"claude\", // f\n        /* g */ \"codex\" // h\n      ],\n    }, // i\n  ",
            "// a\n    /* b */ // c\n    \"projects\": { // d\n      \"/a\": [], // e\n      \"/b\": [\n        // f\n        /* g */ \"codex\" // h\n      ],\n    }, // i\n  ",
        ),
        (
            Codex,
            Claude,
            "\n    \"auto\": true,\n    \"projects\": { \"/a\": [\"codex\", \"claude\" /* j */] }\n  ",
            "\n    \"projects\": { \"/a\": [\"codex\" /* j */] }\n  ",
        ),
    ] {
        let whole = |writer: WriterKind, answers: &str| {
            let writer = json!(writer);
            let model = model(serde_json::from_value(writer.clone()).unwrap());
            let effort = if writer == "claude" { "low" } else { "medium" };
            format!(
                "{{ // mine\n  \"prBriefs\": {{ \"writer\": {writer}, \"model\": \"{model}\", \"effort\": \"{effort}\", {answers} }}, // last\n}}\n"
            )
        };
        let text = whole(from, before);
        assert_eq!(pick(&text, to), whole(to, after), "{from:?} to {to:?}");
    }
    // Claude Code, then Codex, then Claude Code: nobody is on until asked.
    let text = r#"{ "prBriefs": { "auto": true, "projects": { "/a": true, "/b": ["claude"], "/no": false } } }"#;
    let text = pick(&pick(text, Codex), Claude);
    use PrConsent::{Again, Ask, Off};
    for (project, answer) in [("/a", Again), ("/b", Again), ("/no", Off), ("/new", Ask)] {
        let read = pr_consent_in(&text, project, Some(Claude));
        assert_eq!(read, answer, "{project}: {text}");
        assert!(!reviews_alone_in(&text, project), "{project}: {text}");
    }
    // A file changed since the page read it takes neither the pick nor the answers.
    let stale = save_brief_writer_in(&file, Some("{}"), Codex, model(Codex));
    assert!(stale.unwrap_err().contains("changed since"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

#[test]
fn the_summary_writer_is_claude_unless_the_settings_say_agy() {
    let agy = "{ // cards on my subscription\n \"summaries\": { \"writer\": \"agy\", }, }";
    assert_eq!(summary_writer_in(agy), WriterKind::Agy);
    assert_eq!(
        summary_writer_in(r#"{ "summaries": { "model": "haiku" } }"#),
        WriterKind::Claude
    );
    assert_eq!(
        summary_writer_in(r#"{ "summaries": { "writer": "nope" } }"#),
        WriterKind::Claude
    );
    assert_eq!(summary_writer_in("not json"), WriterKind::Claude);
    assert_eq!(summary_writer_in(""), WriterKind::Claude);
}

#[test]
fn a_comma_is_trailing_when_only_spaces_and_comments_stand_before_the_end() {
    for (text, value) in [
        ("{ \"a\": 1, // note\n}", json!({ "a": 1 })),
        ("{ \"a\": 1, /* note */ }", json!({ "a": 1 })),
        ("[1, // note\n]", json!([1])),
        ("[1, /* note */]", json!([1])),
        (
            "{ \"a\": 1, // one\n // two\n /* three */ /* four */\n}",
            json!({ "a": 1 }),
        ),
        ("[1, /* one */ // two\n // three\n]", json!([1])),
        // A comma or a bracket in the comment is the comment's.
        ("[1, /* ,] */ // ,}\n]", json!([1])),
        // Another value follows: the comma stays.
        ("[1, // note\n 2]", json!([1, 2])),
        (
            "{ \"a\": 1, /* note */ \"b\": 2 }",
            json!({ "a": 1, "b": 2 }),
        ),
        // In a string they are text.
        (
            r#"["a, // b", "/* c */", ",]", ","]"#,
            json!(["a, // b", "/* c */", ",]", ","]),
        ),
        (r#"{ "a,}": "\", // }" }"#, json!({ "a,}": "\", // }" })),
    ] {
        let read: Result<serde_json::Value, _> = serde_json::from_str(&plain_json(text));
        assert_eq!(read.ok(), Some(value), "{text}");
    }
}

#[test]
fn a_comment_and_a_trailing_comma_beside_the_edited_key_survive_byte_for_byte() {
    let text = "{\n  // The sounds.\n  \"sounds\": true, /* kept */\n  \"zoom\": 1,\n}\n";
    let edited = edit_text(text, &path(&["sounds"]), Some(&json!(false))).unwrap();
    assert_eq!(
        edited,
        "{\n  // The sounds.\n  \"sounds\": false, /* kept */\n  \"zoom\": 1,\n}\n"
    );
}

#[test]
fn a_value_is_replaced_in_place() {
    let text = "{ \"zoom\": 1, \"terminal\": { \"font_size\": 12 } }";
    let edited = edit_text(text, &path(&["terminal", "font_size"]), Some(&json!(15))).unwrap();
    assert_eq!(
        edited,
        "{ \"zoom\": 1, \"terminal\": { \"font_size\": 15 } }"
    );
    let edited = edit_text(text, &path(&["zoom"]), Some(&json!(1.2))).unwrap();
    assert_eq!(
        edited,
        "{ \"zoom\": 1.2, \"terminal\": { \"font_size\": 12 } }"
    );
    let edited = edit_text(
        r#"{ "summaries": { "model": "haiku" } }"#,
        &path(&["summaries", "model"]),
        Some(&json!("opus")),
    )
    .unwrap();
    assert_eq!(edited, r#"{ "summaries": { "model": "opus" } }"#);
}

#[test]
fn a_key_whose_parent_is_missing_is_inserted_with_it() {
    let text = "{\n  // Mine.\n  \"zoom\": 1.2, // kept\n}\n";
    let edited = edit_text(text, &path(&["terminal", "font_size"]), Some(&json!(15))).unwrap();
    assert!(
        edited.starts_with("{\n  // Mine.\n  \"zoom\": 1.2, // kept\n"),
        "{edited}"
    );
    assert_eq!(
        parsed(&edited),
        json!({ "zoom": 1.2, "terminal": { "font_size": 15 } })
    );
    // A key missing from an existing parent is added beside its siblings.
    let edited = edit_text(
        r#"{ "terminal": { "other": 1 } }"#,
        &path(&["terminal", "font_size"]),
        Some(&json!(15)),
    )
    .unwrap();
    assert_eq!(
        parsed(&edited),
        json!({ "terminal": { "other": 1, "font_size": 15 } })
    );
}

#[test]
fn of_two_equal_keys_the_last_is_edited_and_both_are_reset() {
    let text = r#"{ "zoom": 1, "a": { "b": 1 }, "zoom": 2, "a": { "b": 2 } }"#;
    let edited = edit_text(text, &path(&["zoom"]), Some(&json!(3))).unwrap();
    assert_eq!(parsed(&edited)["zoom"], 3, "{edited}");
    let edited = edit_text(text, &path(&["a", "b"]), Some(&json!(3))).unwrap();
    assert_eq!(parsed(&edited)["a"]["b"], 3, "{edited}");
    let edited = edit_text(text, &path(&["zoom"]), None).unwrap();
    assert_eq!(parsed(&edited), json!({ "a": { "b": 2 } }), "{edited}");
}

#[test]
fn reset_removes_the_key_and_leaves_the_rest_of_the_text() {
    let text = "{\n  // Mine.\n  \"zoom\": 1.2,\n  \"sounds\": false, // quiet\n}\n";
    let edited = edit_text(text, &path(&["zoom"]), None).unwrap();
    assert_eq!(edited, "{\n  // Mine.\n  \"sounds\": false, // quiet\n}\n");
    // A key that is not there is already reset: the text comes back as it was.
    assert_eq!(
        edit_text(text, &path(&["terminal", "font_size"]), None).unwrap(),
        text
    );
}

#[test]
fn a_text_that_does_not_parse_is_refused_with_its_reason() {
    for (text, key, reason) in [
        ("{ \"zoom\": ", &["zoom"][..], "could not be parsed"),
        ("{ \"zoom\" 1 }", &["zoom"], "could not be parsed"),
        ("[1, 2]", &["zoom"], "settings.json is not an object"),
        (
            "{ \"terminal\": 5 }",
            &["terminal", "font_size"],
            "terminal is not an object",
        ),
    ] {
        let refused = edit_text(text, &path(key), Some(&json!(1))).unwrap_err();
        assert!(refused.contains(reason), "{text}: {refused}");
    }
}

#[test]
fn an_empty_text_is_the_defaults() {
    for text in ["", "  \n"] {
        let edited = edit_text(text, &path(&["zoom"]), Some(&json!(1.5))).unwrap();
        assert_eq!(parsed(&edited), json!({ "zoom": 1.5 }), "{text:?}");
    }
}

#[test]
fn a_write_saves_the_edited_text_and_returns_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let text = "{\n  // Mine.\n  \"sounds\": true,\n}\n";
    std::fs::write(&file, text).unwrap();
    let written = write_in(&file, Some(text), &path(&["sounds"]), Some(&json!(false))).unwrap();
    let on_disk = "{\n  // Mine.\n  \"sounds\": false,\n}\n";
    assert_eq!(written, on_disk);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), on_disk);
}

#[test]
fn a_file_that_differs_from_the_expected_text_is_refused_and_left_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let saved = "{ \"zoom\": 1.5 } // saved from the editor";
    std::fs::write(&file, saved).unwrap();
    let refused = write_in(
        &file,
        Some("{ \"zoom\": 1 }"),
        &path(&["sounds"]),
        Some(&json!(false)),
    )
    .unwrap_err();
    assert!(refused.contains("changed"), "{refused}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), saved);
    // Nor does a file appear where the page read none.
    let refused = write_in(&file, None, &path(&["sounds"]), Some(&json!(false))).unwrap_err();
    assert!(refused.contains("changed"), "{refused}");
}

#[test]
fn a_file_that_does_not_parse_is_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let broken = "{ \"zoom\": 1,, }";
    std::fs::write(&file, broken).unwrap();
    let refused =
        write_in(&file, Some(broken), &path(&["sounds"]), Some(&json!(false))).unwrap_err();
    assert!(refused.contains("could not be parsed"), "{refused}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), broken);
}

#[test]
fn a_text_that_is_more_than_jsonc_is_refused_and_the_file_left_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    for text in [
        "{\n \"zoom\": 1\n \"sounds\": true\n}",
        "{ zoom: 1 }",
        "{ 'zoom': 1 }",
        "{ \"zoom\": 0x10 }",
        "{ \"zoom\": +1 }",
        "{ \"zoom\": .5 }",
        "{ \"zoom\": NaN }",
    ] {
        std::fs::write(&file, text).unwrap();
        let refused =
            write_in(&file, Some(text), &path(&["sounds"]), Some(&json!(false))).unwrap_err();
        assert!(refused.contains("could not be parsed"), "{text}: {refused}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
}

// Unix only: it tells the renamed file from the old by its inode, which std reads on Unix only.
#[cfg(unix)]
#[test]
fn a_write_replaces_the_file_whole_and_leaves_nothing_beside_it() {
    use std::os::unix::fs::MetadataExt;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    std::fs::write(&file, "{ \"sounds\": true }").unwrap();
    let before = std::fs::metadata(&file).unwrap().ino();
    write_in(
        &file,
        Some("{ \"sounds\": true }"),
        &path(&["sounds"]),
        Some(&json!(false)),
    )
    .unwrap();
    // A new file renamed over the old one, so a crash mid-write never leaves a truncated settings.json.
    assert_ne!(std::fs::metadata(&file).unwrap().ino(), before);
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["settings.json"]);
}

// Unix only: it makes symlinks, which on Windows need a privilege.
#[cfg(unix)]
#[test]
fn a_settings_file_that_is_a_symlink_is_written_through_and_stays_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let dotfiles = dir.path().join("dotfiles");
    std::fs::create_dir(&dotfiles).unwrap();
    let target = dotfiles.join("settings.json");
    std::fs::write(&target, "{ \"sounds\": true }").unwrap();
    let link = dir.path().join("settings.json");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    write_in(
        &link,
        Some("{ \"sounds\": true }"),
        &path(&["sounds"]),
        Some(&json!(false)),
    )
    .unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(std::fs::read_link(&link).unwrap(), target);
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "{ \"sounds\": false }"
    );
    // A relative link, as dotfile managers make, is followed from the link's folder.
    let relative = dir.path().join("keymap.json");
    std::os::unix::fs::symlink("dotfiles/keymap.json", &relative).unwrap();
    std::fs::write(dotfiles.join("keymap.json"), "{}").unwrap();
    write_in(&relative, Some("{}"), &path(&["zoom"]), Some(&json!(1.5))).unwrap();
    assert!(std::fs::symlink_metadata(&relative).unwrap().is_symlink());
    assert_eq!(
        parsed(&std::fs::read_to_string(dotfiles.join("keymap.json")).unwrap()),
        json!({ "zoom": 1.5 })
    );
}

#[test]
fn a_missing_file_is_created_with_the_one_key() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("data").join("settings.json");
    let written = write_in(
        &file,
        None,
        &path(&["terminal", "font_size"]),
        Some(&json!(15)),
    )
    .unwrap();
    assert_eq!(parsed(&written), json!({ "terminal": { "font_size": 15 } }));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
    // Resetting in a missing file creates nothing.
    let none = dir.path().join("none.json");
    write_in(&none, None, &path(&["zoom"]), None).unwrap();
    assert!(!none.exists());
}

/// The OpenAI-compatible writer's base URL (#367): a non-empty string under `summaries`, in Zed's format.
#[test]
fn the_base_url_is_read_from_summaries() {
    use super::base_url_in;
    let read = |text: &str| base_url_in(text);
    assert_eq!(
        read("{ // Ollama\n \"summaries\": { \"base_url\": \"http://localhost:11434/v1\", } }")
            .as_deref(),
        Some("http://localhost:11434/v1")
    );
    for text in [
        "",
        "{}",
        r#"{ "summaries": { "base_url": "" } }"#,
        r#"{ "summaries": { "base_url": 1 } }"#,
        r#"{ "base_url": "http://x" }"#,
    ] {
        assert_eq!(read(text), None, "{text}");
    }
}

/// The Keychain through a stand-in `security` that keeps one entry in a file: the key goes in on standard input, never
/// in the arguments, and only plotkeeper's own entry is named. The stand-in splits its input line as `security -i`
/// does (`split_line` in Apple's `SecurityTool/macOS/security.c`): whitespace between words, a word that starts with
/// `"` or `'` runs to the same quote, and a backslash takes the next character as it is. The real Keychain is never
/// touched.
// Unix only: the Keychain is macOS's, and its stand-in `security` is a `#!/bin/sh` script.
#[cfg(unix)]
#[test]
fn the_key_is_saved_replaced_and_removed_in_plotkeepers_own_keychain_entry() {
    use super::{ApiKeys, Keychain};
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let (store, log) = (dir.path().join("store"), dir.path().join("log"));
    let program = dir.path().join("security");
    let split = dir.path().join("split.pl");
    std::fs::write(
        &split,
        r#"my $line = <STDIN>; chomp $line; my (@words, $word, $quote); my $state = "space";
for my $c (split //, $line) {
  if ($state eq "space") { next if $c =~ /\s/;
if ($c eq '"' || $c eq "'") { ($quote, $word, $state) = ($c, "", "quoted") }
elsif ($c eq "\\") { ($word, $state) = ("", "escaped") } else { ($word, $state) = ($c, "word") } }
  elsif ($state eq "word") { if ($c =~ /\s/) { push @words, $word; $state = "space" }
elsif ($c eq "\\") { $state = "escaped" } else { $word .= $c } }
  elsif ($state eq "escaped") { $word .= $c; $state = "word" }
  elsif ($state eq "quoted") { if ($c eq $quote) { push @words, $word; $state = "space" }
elsif ($c eq "\\") { $state = "quoted-escaped" } else { $word .= $c } }
  else { $word .= $c; $state = "quoted" } }
push @words, $word if $state ne "space"; print "$words[-1]\n";
"#,
    )
    .unwrap();
    std::fs::write(
        &program,
        format!(
            r#"#!/bin/sh
echo "ARGS $*" >> '{log}'
case "$1" in
  -i) /usr/bin/perl '{split}' > '{store}';;
  find-generic-password) [ -f '{store}' ] && cat '{store}' || exit 44;;
  delete-generic-password) [ -f '{store}' ] && rm '{store}' || exit 44;;
esac
"#,
            log = log.display(),
            store = store.display(),
            split = split.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let keys = Keychain::with_program(program);
    use studio_understanding::WriterKind::{Anthropic, OpenAI};

    assert_eq!(keys.get(Anthropic), None);
    keys.set(Anthropic, "sk-ant-first-0001").unwrap();
    assert_eq!(keys.get(Anthropic).as_deref(), Some("sk-ant-first-0001"));
    keys.set(Anthropic, "sk-ant-second-0002").unwrap();
    assert_eq!(keys.get(Anthropic).as_deref(), Some("sk-ant-second-0002"));
    keys.remove(Anthropic).unwrap();
    assert_eq!(keys.get(Anthropic), None);
    keys.remove(Anthropic).unwrap();
    assert!(keys.set(Anthropic, "not a key; rm -rf").is_err());
    // A key with a dot, a quote or a backslash goes in whole.
    for key in [
        "sk-ant-dotted.0004",
        r#"sk-ant-"quoted"-0005"#,
        "sk-ant-'single'-0006",
        r"sk-ant-back\slash-0007",
    ] {
        assert_eq!(keys.set(Anthropic, key), Ok(()), "{key}");
        assert_eq!(keys.get(Anthropic).as_deref(), Some(key));
    }
    keys.remove(Anthropic).unwrap();
    // The OpenAI-compatible API's key, in its own entry (#367).
    keys.set(OpenAI, "sk-proj-third-0003").unwrap();
    assert_eq!(keys.get(OpenAI).as_deref(), Some("sk-proj-third-0003"));
    keys.remove(OpenAI).unwrap();

    let log = std::fs::read_to_string(log).unwrap();
    for line in log.lines() {
        assert!(
            !line.contains("sk-ant") && !line.contains("sk-proj"),
            "a key in the arguments: {line}"
        );
        assert!(
            line == "ARGS -i"
                || line.contains("-s plotkeeper -a anthropic-api-key")
                || line.contains("-s plotkeeper -a openai-api-key"),
            "{line}"
        );
    }
}

/// A `secret-tool` that exits on a missing store without reading its standard input closes the pipe the input is
/// written to; its error is still what it said. An input that fills the pipe makes the write fail every time; a key,
/// at most 512 characters, only when the program wins the race to exit, which is why this calls `run` itself.
// Unix only: the Secret Service is Linux's, and its stand-in `secret-tool` is a `#!/bin/sh` script.
#[cfg(unix)]
#[test]
fn a_secret_tool_that_exits_before_reading_its_input_is_still_heard() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("secret-tool");
    std::fs::write(
        &program,
        "#!/bin/sh\necho 'secret-tool: Cannot autolaunch D-Bus without X11 $DISPLAY' >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    // SAFETY: nextest runs each test in a process of its own, and no thread has started yet.
    unsafe { std::env::set_var("PATH", format!("{}:/usr/bin:/bin", dir.path().display())) };
    let input = "k".repeat(1 << 20);
    let said = super::SecretTool::default().run("store", WriterKind::Anthropic, Some(&input));
    assert_eq!(said.err().as_deref(), Some(super::NO_SECRET_STORE));
}

/// #915: a Keychain that does not answer errors within the deadline, saying so, and a lookup reads as no key.
#[test]
fn a_keychain_that_does_not_answer_errors_within_the_deadline() {
    use super::{ApiKeys, Keychain};
    use std::time::{Duration, Instant};
    use studio_test_support::fake::{Behaviour, fake};
    use studio_understanding::WriterKind::Anthropic;
    let dir = tempfile::tempdir().unwrap();
    let program = fake(
        dir.path(),
        "security",
        &Behaviour {
            wait: Duration::from_secs(5),
            ..Behaviour::default()
        },
    );
    let keys = Keychain::with_program_and_deadline(program, Duration::from_secs(1));
    let started = Instant::now();
    let said = keys.set(Anthropic, "sk-ant-hung-0001").unwrap_err();
    assert_eq!(said, "the Keychain did not answer in 1 s");
    assert_eq!(keys.get(Anthropic), None);
    assert!(
        keys.remove(Anthropic)
            .unwrap_err()
            .contains("did not answer")
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

/// plotkeeper's own entries in the Windows Credential Manager (#1210), by the names `AGENTS.md`'s hard rule gives.
// Windows only: the Credential Manager is Windows' own. No entry is read or written.
#[cfg(windows)]
#[test]
fn the_credential_managers_entries_are_plotkeepers_own() {
    for (kind, name) in [
        (WriterKind::Anthropic, "plotkeeper/anthropic-api-key\0"),
        (WriterKind::OpenAI, "plotkeeper/openai-api-key\0"),
    ] {
        let target = super::CredentialManager::default().target(kind);
        assert_eq!(String::from_utf16(&target).unwrap(), name);
    }
}

#[test]
fn without_claude_code_the_notice_names_the_provider_of_the_writer_in_use() {
    // Keep the data folder under the scratch home even when the user has set XDG_DATA_HOME.
    #[cfg(target_os = "linux")]
    // SAFETY: nextest runs each test in its own process, before any thread or fake starts.
    unsafe {
        std::env::remove_var("XDG_DATA_HOME");
    }
    const UNTESTED: &str = ", once a writer passes its Test in Settings,";
    const PICK: &str = "the provider of the writer you pick";
    // The programs found, the `summaries` of `settings.json`, on native Windows or not, then what the line says.
    for (programs, summaries, windows, when, to) in [
        (
            &["codex"][..],
            json!({}),
            false,
            UNTESTED,
            "OpenAI (writer: Codex)",
        ),
        (
            &["agy"],
            json!({}),
            false,
            UNTESTED,
            "Google (writer: Antigravity)",
        ),
        (
            &["copilot"],
            json!({}),
            false,
            UNTESTED,
            "GitHub (writer: Copilot)",
        ),
        (
            &["agent"],
            json!({}),
            false,
            UNTESTED,
            "Cursor (writer: Cursor)",
        ),
        // Cursor cannot write on native Windows, and Qwen Code has no writer.
        (&["agent"], json!({}), true, UNTESTED, PICK),
        (&["qwen"], json!({}), false, UNTESTED, PICK),
        (
            &["codex", "agy"],
            json!({"writer": "agy"}),
            false,
            "",
            "Google (writer: Antigravity)",
        ),
        (
            &["codex"],
            json!({"writer": "anthropic"}),
            false,
            "",
            "Anthropic (writer: Anthropic API key)",
        ),
        (
            &["codex"],
            json!({"writer": "openai"}),
            false,
            "",
            "OpenAI (writer: OpenAI-compatible API)",
        ),
        (
            &["codex"],
            json!({"writer": "openai", "base_url": "http://localhost:11434/v1"}),
            false,
            "",
            "the address you set (writer: OpenAI-compatible API)",
        ),
        // The Claude writer cannot run without Claude Code.
        (
            &["codex"],
            json!({"writer": "claude"}),
            false,
            UNTESTED,
            "OpenAI (writer: Codex)",
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let (home, tools) = (root.path().join("home"), root.path().join("tools"));
        let data = studio_hook::data_dir(&home);
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir(&tools).unwrap();
        let settings = json!({ "summaries": summaries }).to_string();
        std::fs::write(data.join("settings.json"), settings).unwrap();
        for program in programs {
            studio_test_support::fake::fake(&tools, program, &Default::default());
        }
        assert_eq!(
            summaries_notice(&home, Some(tools.as_os_str()), windows),
            format!(
                "turn summaries{when} send your prompts, your agents' replies and parts of your diffs to {to}"
            ),
            "{programs:?} {summaries}"
        );
    }
}

//! A real Cline session, recorded end to end (spec #1247, "Testing Decisions", 3): the Windows job's guard against a
//! plugin Cline does not load or a hook its plugin cannot start.
//!
//! It runs when `PLOTKEEPER_E2E_CLINE` is set, which the Windows job does after installing Cline from npm, and then
//! fails if `cline` (npm's `cline.cmd` on Windows) is not on the PATH. Without the variable it passes at once, so the
//! other systems skip it.
//!
//! The model is a stand-in chat-completions API served from this test, which Cline reaches as its `openai-compatible`
//! provider (`cline auth`) with no login. `plotkeeper install --yes` runs in a scratch home, then `cline` in a scratch
//! repository: the stand-in asks for one `editor` call that creates the file, then for `submit_and_exit`, which ends
//! the run. plotkeeper never sets `CLINE_PLUGIN_MODE`: the plugin starts without it (the VM trial, #1252).

use std::{
    fs,
    process::{Command, Stdio},
};
use studio_test_support::repo_in;

mod e2e_session;
mod isolated_home;

use e2e_session::{
    chat_answer, install, is_chat, on_path, one_turn, recorded, run_agent, stand_in,
    without_verbatim_prefix,
};

const VARIABLE: &str = "PLOTKEEPER_E2E_CLINE";
const FILE: &str = "hello.txt";
const PROMPT: &str = "Add the file hello.txt with the word \"hello\"";
/// The scratch home's name: a space, and on Windows what PowerShell would expand in double quotes.
const HOME: &str = if cfg!(windows) {
    "the $home `new folder"
} else {
    "the home folder"
};

#[test]
fn a_real_cline_session_is_recorded_with_its_prompt_file_project_and_process() {
    if std::env::var_os(VARIABLE).is_none() {
        eprintln!("skipped: {VARIABLE} is not set");
        return;
    }
    isolated_home::set();
    let name = if cfg!(windows) { "cline.cmd" } else { "cline" };
    let cline =
        on_path(name).unwrap_or_else(|| panic!("{VARIABLE} is set but {name} is not on the PATH"));

    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join(HOME);
    fs::create_dir_all(&home).unwrap();
    let repo = repo_in(scratch.path(), "repo");
    let target = without_verbatim_prefix(&repo).join(FILE);

    let log = studio_hook::event_log(&home);
    let prompted = log.clone();
    let create = serde_json::json!({ "path": target.display().to_string(), "new_text": "hello\n" });
    let submit = serde_json::json!({ "summary": "Created hello.txt as asked.", "verified": true });
    let (base, seen) = stand_in(move |url, body| {
        if !is_chat(url) {
            return None;
        }
        let results = body.matches("\"role\":\"tool\"").count();
        if !body.contains("\"tools\"") || results > 1 {
            return chat_answer(None);
        }
        // The start tree of the turn is taken as the run begins: the file comes after it.
        recorded(&prompted, &["beforeRun"]);
        match results {
            0 => chat_answer(Some(("editor", create.clone()))),
            _ => chat_answer(Some(("submit_and_exit", submit.clone()))),
        }
    });

    let provider = Command::new(&cline)
        .args(["auth", "openai-compatible", "-k", "e2e", "-m", "m", "-b"])
        .arg(format!("{base}/v1"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        provider.status.success(),
        "cline auth: {}{}",
        String::from_utf8_lossy(&provider.stdout),
        String::from_utf8_lossy(&provider.stderr)
    );
    install(&home, &cline, &[], "Cline: cline plugin install");

    let mut run = Command::new(&cline);
    run.args(["-P", "openai-compatible", "-m", "m", "--cwd"])
        .arg(without_verbatim_prefix(&repo))
        .arg(PROMPT)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("CLINE_TRUST_WORKSPACE", "1")
        .env_remove("CLINE_PLUGIN_MODE")
        .env("PLOTKEEPER_HOOK_TREES_BUDGET_MS", "30000")
        .stdin(Stdio::null());
    let (_, status, said) = run_agent(&mut run);
    let events = [
        "beforeRun",
        "afterModel",
        "beforeTool",
        "toolStarted",
        "afterTool",
        "afterRun",
    ];
    let recorded = recorded(&log, &events);
    let names: Vec<_> = recorded
        .iter()
        .map(|l| l["hook_event_name"].as_str())
        .collect();
    let out = format!(
        "cline {said}\nrequests: {:?}\nrecorded: {names:?}\ndrops: {}",
        seen.lock().unwrap(),
        fs::read_to_string(studio_hook::drops_file(&log)).unwrap_or_default()
    );
    assert!(status.success(), "{out}");
    // Cline writes the file with the platform's line ending.
    assert_eq!(
        fs::read_to_string(&target)
            .unwrap_or_default()
            .replace("\r\n", "\n"),
        "hello\n",
        "{out}"
    );
    for name in events {
        let line = recorded.iter().find(|l| l["hook_event_name"] == name);
        let line = line.unwrap_or_else(|| panic!("no {name} in the log: {out}"));
        assert_eq!(line["studio_agent"], "cline", "{name}");
    }
    // One process runs Cline's plugin, and it is not this test, the hook or a shell around Cline.
    let pids: std::collections::BTreeSet<_> = recorded
        .iter()
        .filter(|l| l["studio_agent"] == "cline")
        .map(|l| l["studio_pid"].as_u64())
        .collect();
    assert!(
        pids.len() == 1 && pids.iter().all(|p| p.is_some_and(|p| p > 1)),
        "{pids:?}: {out}"
    );

    let session = one_turn(&log, &repo, FILE);
    let prompts: Vec<_> = session.prompts.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(prompts, [PROMPT], "{out}");
}

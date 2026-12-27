//! The command each kind of run starts on this OS, and which kinds may start (#1287, "Containment model"; #1295). The
//! command is built and read, never run, so these rows run on every OS.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use studio_server::runner::{
    BACK_A_LAW_NEEDS_A_SANDBOX, Config, Harness, HarnessCommand, Kind, Limits, Plan,
    RUNS_NEED_A_SANDBOX, Request, Runner, allowed_tools, claude_command, private_tmp,
    sandbox_settings,
};

/// A run's working folder: a drive path on Windows.
fn folder() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\Users\d\plotkeeper-runs\r1\work")
    } else {
        PathBuf::from("/runs/r1/work")
    }
}

/// The working folder as `--allowedTools` names it: on Windows in the POSIX form Claude Code matches.
const RULE: &str = if cfg!(windows) {
    "//c/Users/d/plotkeeper-runs/r1/work"
} else {
    "//runs/r1/work"
};

fn after<'a>(args: &'a [String], flag: &str) -> &'a str {
    let at = args
        .iter()
        .position(|a| a == flag)
        .unwrap_or_else(|| panic!("no {flag}"));
    &args[at + 1]
}

#[test]
fn each_kind_gets_the_contract_its_tools_need_on_this_os() {
    let checks = vec!["cargo test".to_string()];
    let folder = folder();
    let data = Path::new("/home/d/Library/Application Support/plotkeeper");
    let micro = format!("Edit({RULE}/.micro-world/**)");
    let back = format!("Edit({RULE}/**)");
    // The kind, its tools, its edit rule, whether it has a shell (and so the OS sandbox on every OS), and its minutes.
    let rows: [(Kind, &str, Option<&str>, bool, u64); 5] = [
        (
            Kind::BackLaw,
            "Bash,Read,Edit,Write,Glob,Grep",
            Some(&back),
            true,
            30,
        ),
        // The agent writes only into its output folder in the working folder (#399).
        (
            Kind::MicroWorld,
            "Read,Edit,Write,Glob,Grep",
            Some(&micro),
            false,
            10,
        ),
        // These only read, and answer in their result (#753).
        (Kind::MapReview, "Read,Glob,Grep", None, false, 10),
        (Kind::FirstMap, "Read,Glob,Grep", None, false, 10),
        (Kind::LawDraft, "Read,Glob,Grep", None, false, 10),
    ];
    for (kind, tools, edit, shell, minutes) in rows {
        let plan = Plan {
            kind,
            project: "/p/app",
            folder: &folder,
            prompt: "Do the run",
            model: None,
            checks: &checks,
            data,
            checkouts: &[],
        };
        let command = claude_command(Path::new("claude"), &plan);
        let args = &command.args;
        assert_eq!(after(args, "--tools"), tools, "{kind:?}");
        assert!(!args.iter().any(|a| a == "--add-dir"), "{kind:?}");
        assert_eq!(
            Limits::of(kind).timeout,
            Duration::from_secs(minutes * 60),
            "{kind:?}"
        );

        // The edit rule, and for the shell kind its commands; an empty list is no flag at all.
        let allowed = allowed_tools(kind, &folder, &checks);
        assert_eq!(allowed.first().map(String::as_str), edit, "{kind:?}");
        assert_eq!(allowed.len() > 1, shell, "{kind:?}: {allowed:?}");
        assert_eq!(
            args.iter().any(|a| a == "--allowedTools"),
            edit.is_some(),
            "{kind:?}"
        );

        // The user's hooks are off in every contract. The sandbox block is there wherever an OS sandbox is, and for a
        // shell kind everywhere: on Windows, where there is none, Claude Code then refuses to start (`failIfUnavailable`).
        let settings: serde_json::Value = serde_json::from_str(after(args, "--settings")).unwrap();
        let sandboxed = shell || !cfg!(windows);
        let mut expected = serde_json::json!({ "disableAllHooks": true });
        if sandboxed {
            expected["sandbox"] = sandbox_settings(data, &folder, &[]);
        }
        assert_eq!(settings, expected, "{kind:?}");
        if !sandboxed {
            for tool in ["Bash", "PowerShell", "Monitor", "WebFetch", "WebSearch"] {
                assert!(!tools.split(',').any(|t| t == tool), "{kind:?}: {tool}");
            }
        }

        // The login, never an API key, and the hook records nothing.
        for name in ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"] {
            assert!(command.env_remove.iter().any(|n| n == name), "{name} stays");
        }
        assert_eq!(command.env["PLOTKEEPER_INTERNAL"], "1");

        // The run's own temp folder: `/tmp/pk-…` where the sandbox's 44-byte limit applies, `%TEMP%\pk-…` on Windows.
        let tmp = private_tmp(&folder);
        assert_eq!(command.private_tmp.as_ref(), Some(&tmp), "{kind:?}");
        assert_eq!(
            command.env.get("CLAUDE_CODE_TMPDIR").map(PathBuf::from),
            Some(tmp.clone())
        );
        let base = if cfg!(windows) {
            std::env::temp_dir()
        } else {
            PathBuf::from("/tmp")
        };
        assert_eq!(tmp.parent(), Some(base.as_path()), "{}", tmp.display());

        // The start check: Seatbelt's on macOS, bubblewrap's on Linux, none on Windows.
        #[cfg(target_os = "macos")]
        assert_eq!(
            command.check,
            studio_server::runner::SANDBOX_CHECK.map(String::from)
        );
        // On Linux the shell kind's also makes apply-seccomp's nested namespace, which only a shell command needs (#1329).
        #[cfg(target_os = "linux")]
        {
            assert_eq!(command.check, studio_server::runner::bwrap_check(kind));
            assert_eq!(command.check[2].contains("unshare -r"), shell, "{kind:?}");
        }
        #[cfg(windows)]
        assert!(command.check.is_empty(), "{:?}", command.check);
    }
}

/// A harness whose command is refused, so a run that passes the runner's own checks still never starts.
struct Inspected;

const INSPECTED: &str = "command inspected";

impl Harness for Inspected {
    fn command(&self, _: &Plan) -> Result<HarnessCommand, String> {
        Err(INSPECTED.into())
    }
}

#[test]
fn without_the_os_sandbox_only_the_gates_switch_lets_the_file_tool_kinds_start() {
    let kinds = [
        Kind::BackLaw,
        Kind::MicroWorld,
        Kind::MapReview,
        Kind::FirstMap,
        Kind::LawDraft,
    ];
    // Whether the OS sandbox is there, the gate's switch, and whether the kinds with a shell and the others pass.
    for (sandbox, switch, shell, others) in [
        (true, false, true, true),
        (false, false, false, false),
        (false, true, false, true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        // Back a law needs the project's checks.
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        std::fs::write(
            dir.path().join("data/settings.json"),
            r#"{ "checks": { "/p/app": ["cargo test"] } }"#,
        )
        .unwrap();
        let runner = Runner::new(Config {
            runs: dir.path().join("runs"),
            runs_supported: sandbox,
            file_tool_runs: switch,
            harness: Arc::new(Inspected),
            ..Config::beside(&dir.path().join("data/events.jsonl"))
        });
        for kind in kinds {
            let passes = if kind == Kind::BackLaw { shell } else { others };
            let refused = match runner.new_folder() {
                Err(line) => line,
                Ok(folder) => {
                    runner
                        .submit(Request {
                            kind,
                            project: "/p/app".into(),
                            folder,
                            prompt: studio_understanding::Cleared::check("Do the run").unwrap(),
                            limits: Limits::of(kind),
                            model: None,
                            units: None,
                            update: false,
                            subject: None,
                        })
                        .unwrap_err()
                        .line
                }
            };
            let expected = if passes {
                INSPECTED
            } else {
                // `new_folder` knows no kind: with nothing to run, it refuses with the general line.
                match kind {
                    _ if !sandbox && !switch => RUNS_NEED_A_SANDBOX,
                    Kind::BackLaw => BACK_A_LAW_NEEDS_A_SANDBOX,
                    _ => RUNS_NEED_A_SANDBOX,
                }
            };
            assert_eq!(
                refused, expected,
                "{kind:?}, sandbox {sandbox}, switch {switch}"
            );
        }
    }
}

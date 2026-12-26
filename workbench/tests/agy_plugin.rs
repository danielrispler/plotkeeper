//! #49 (#43, decisions 8 and 9): the studio's agy plugin. agy copies a plugin on install, so the app
//! renders it with `plotkeeper-hook`'s path and installs that copy. The
//! tests use a scratch `HOME` and a fake `agy` (`studio_test_support::fake`) that records its calls.

use std::{
    fs,
    path::{Path, PathBuf},
};
// Unix only: the wrapper's tests run it under `sh` and give it shell-script hooks.
#[cfg(unix)]
use std::{
    os::unix::fs::PermissionsExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use studio_test_support::fake::{Behaviour, calls, fake, fake_by_args};
use studio_workbench::agy_plugin::{NAME, Status, installed, render, rendered, status};

fn shipped() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugin-agy")
}

fn recording() -> Behaviour {
    Behaviour {
        record: true,
        ..Default::default()
    }
}

/// Renders the plugin for `hook` into a folder beside `home`, as `plotkeeper install` does, and returns the folder.
fn rendered_dir(hook: &Path, home: &Path) -> PathBuf {
    let dir = home.with_extension("rendered").join(NAME);
    render(&dir, hook, cfg!(windows)).unwrap();
    dir
}

fn hook() -> PathBuf {
    PathBuf::from("/checkout with space/target/release/plotkeeper-hook")
}

/// agy's copy is what it was given: a copy rendered for this hook is current, one for another hook stale.
#[test]
fn the_copy_in_agys_config_is_current_only_for_this_hook() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    assert_eq!(status(&hook(), &home).unwrap(), Status::Missing);
    for (copy, expected) in [
        (Path::new("/old/plotkeeper-hook"), Status::Stale),
        (&*hook(), Status::Current),
    ] {
        render(&installed(&home, NAME), copy, cfg!(windows)).unwrap();
        assert_eq!(status(&hook(), &home).unwrap(), expected, "{copy:?}");
    }
}

/// Install validates the folder, takes out any copy of the plugin, then installs it, each call with the home in both
/// `HOME` and `USERPROFILE`, which agy reads on Windows.
#[test]
fn install_validates_then_replaces_the_copy_for_the_home() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let agy = fake(tmp.path(), "agy", &recording());
    let dir = rendered_dir(&hook(), &home);
    studio_workbench::agy_plugin::install(&agy, &dir, &home).unwrap();
    let dir = dir.display().to_string();
    let calls = calls(&agy);
    let args: Vec<_> = calls.iter().map(|c| c.args.join(" ")).collect();
    assert_eq!(
        args,
        [
            format!("plugin validate {dir}"),
            format!("plugin uninstall {NAME}"),
            format!("plugin install {dir}"),
        ]
    );
    let home = home.display().to_string();
    for call in calls {
        for name in ["HOME", "USERPROFILE"] {
            assert_eq!(call.env.get(name), Some(&home), "{name}: {:?}", call.args);
        }
    }
}

#[test]
fn a_plugin_that_fails_validation_is_not_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let dir = rendered_dir(&hook(), &home);
    let dir_arg = dir.display().to_string();
    let refused = Behaviour {
        code: 1,
        stdout: "invalid hooks.json".into(),
        ..recording()
    };
    let agy = fake_by_args(
        tmp.path(),
        "agy",
        &recording(),
        &[(&["validate", &dir_arg], refused)],
    );
    let err = studio_workbench::agy_plugin::install(&agy, &dir, &home).unwrap_err();
    assert!(err.contains("validat"), "{err}");
    assert_eq!(calls(&agy).len(), 1, "only the validation ran");
}

/// On Windows each hook starts `plotkeeper-hook.exe` directly, as agy runs it through `cmd /s /c`, which keeps a
/// quoted path whole (the VM trial, #1253); elsewhere the plugin is the shipped one, byte for byte.
#[test]
fn each_platforms_hooks_name_its_hook_and_the_wrapper_stays_as_shipped() {
    let hooks = fs::read_to_string(shipped().join("hooks.json")).unwrap();
    let plugin = fs::read_to_string(shipped().join("plugin.json")).unwrap();
    for (windows, hook, command) in [
        (false, "/Agent Tools/$h`ome/plotkeeper-hook", None),
        (
            true,
            r"C:\Agent Tools\$h`ome\plotkeeper-hook",
            Some(r#""C:\Agent Tools\$h`ome\plotkeeper-hook.exe" --agent agy"#),
        ),
        // `cmd` expands `%OS%` even inside quotes, so each `%` leaves the quotes behind an escaping caret (#1263).
        (
            true,
            r"C:\pct %OS% x\plotkeeper-hook",
            Some(r#""C:\pct "^%"OS"^%" x\plotkeeper-hook.exe" --agent agy"#),
        ),
    ] {
        let [(_, plugin_json), (_, hooks_json)] = rendered(Path::new(hook), windows).unwrap();
        assert_eq!(plugin_json, plugin);
        let Some(command) = command else {
            // What nobody is asked again for.
            assert_eq!(hooks_json, hooks.replace("__PLOTKEEPER_HOOK__", hook));
            continue;
        };
        let mut found: serde_json::Value = serde_json::from_str(&hooks_json).unwrap();
        let mut shipped: serde_json::Value = serde_json::from_str(&hooks).unwrap();
        assert_eq!(blank_commands(&mut found), [command; 6]);
        blank_commands(&mut shipped);
        // Nothing but the commands differs from the shipped file.
        assert_eq!(found, shipped);
    }
}

/// Each hook's `command` in `json`, in order, each replaced with `-`.
fn blank_commands(json: &mut serde_json::Value) -> Vec<String> {
    let mut found = Vec::new();
    match json {
        serde_json::Value::Object(o) => {
            for (key, value) in o.iter_mut() {
                if key == "command" {
                    found.push(value.as_str().unwrap().to_owned());
                    *value = "-".into();
                } else {
                    found.extend(blank_commands(value));
                }
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|v| found.extend(blank_commands(v))),
        _ => {}
    }
    found
}

// The wrapper of #43, decision 9, from the shipped `hooks.json`.
fn commands() -> Vec<String> {
    let text = fs::read_to_string(shipped().join("hooks.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut found = Vec::new();
    fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(o) => {
                if let Some(c) = o.get("command") {
                    out.push(c.as_str().unwrap().to_owned());
                }
                o.values().for_each(|v| walk(v, out));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    walk(&json, &mut found);
    found
}

#[test]
fn every_command_is_the_inline_wrapper_for_all_six_events() {
    let text = fs::read_to_string(shipped().join("hooks.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let events = json["plotkeeper"].as_object().unwrap();
    let mut names: Vec<_> = events.keys().map(String::as_str).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "PostInvocation",
            "PostToolUse",
            "PreInvocation",
            "PreToolUse",
            "SessionStart",
            "Stop"
        ]
    );
    for tool in ["PreToolUse", "PostToolUse"] {
        assert_eq!(events[tool][0]["matcher"], "*");
    }
    let commands = commands();
    assert_eq!(commands.len(), 6);
    for c in commands {
        assert_eq!(
            c,
            r#"p=$(cat); (printf %s "$p" | PLOTKEEPER_AGENT_PID=$PPID "__PLOTKEEPER_HOOK__" --agent agy >/dev/null 2>&1 &) ; exit 0"#
        );
    }
    assert!(text.matches("\"timeout\"").count() == 6);
}

/// Runs the shipped wrapper, with `plotkeeper-hook` at `hook`, under `sh` on `payload`.
// Unix only: the wrapper is a POSIX shell line; Windows runs the hook directly.
#[cfg(unix)]
fn wrapper(hook: &Path, payload: &str) -> (Duration, std::process::Output) {
    let command = commands()[0].replace("__PLOTKEEPER_HOOK__", &hook.display().to_string());
    let start = Instant::now();
    let mut child = Command::new("sh")
        .args(["-c", &command])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (start.elapsed(), out)
}

// Unix only: a shell-script hook for the wrapper.
#[cfg(unix)]
fn script(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("plotkeeper-hook");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

// Unix only: it runs the wrapper under `sh`.
#[cfg(unix)]
#[test]
fn the_wrapper_passes_agys_pid_to_the_hook() {
    // The hook runs from a backgrounded subshell, so its own parent is not agy; the wrapper's parent
    // is, here this test (#330).
    let tmp = tempfile::tempdir().unwrap();
    let seen = tmp.path().join("pid");
    let hook = script(
        tmp.path(),
        &format!("echo \"$PLOTKEEPER_AGENT_PID\" > {}", seen.display()),
    );
    wrapper(&hook, "{}");
    let deadline = Instant::now() + Duration::from_secs(5);
    // The shell makes the file before it writes the line, so wait for the whole line.
    let line = || fs::read_to_string(&seen).unwrap_or_default();
    while !line().ends_with('\n') && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(line().trim(), std::process::id().to_string());
}

// Unix only: it runs the wrapper under `sh`.
#[cfg(unix)]
#[test]
fn the_wrapper_never_blocks_agy() {
    let tmp = tempfile::tempdir().unwrap();
    for (name, hook) in [
        ("missing", tmp.path().join("nope")),
        ("hanging", script(tmp.path(), "sleep 30")),
    ] {
        let (took, out) = wrapper(&hook, "{}");
        assert!(out.status.success(), "{name}");
        assert!(out.stdout.is_empty(), "{name}");
        assert!(took < Duration::from_secs(1), "{name}: {took:?}");
    }
}

// Unix only: it runs the wrapper under `sh`.
#[cfg(unix)]
#[test]
fn the_wrapper_hands_the_payload_on_intact() {
    let tmp = tempfile::tempdir().unwrap();
    let got = tmp.path().join("got");
    let hook = script(tmp.path(), &format!("cat > '{}'", got.display()));
    let payload = r#"{"hookEventName":"Stop","text":"a \"quoted\" line\nwith $vars and 'quotes'"}"#;
    let (_, out) = wrapper(&hook, payload);
    assert!(out.status.success() && out.stdout.is_empty());
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::read_to_string(&got).ok().as_deref() != Some(payload) {
        assert!(Instant::now() < deadline, "payload never arrived");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// agy runs each Windows entry as `cmd /s /c "<command>"` (#1253); the rendered entry starts the hook from a folder
/// whose name holds a space, a quote-breaking `&` and `^`, or `%NAME%` of a set variable (`OS`, always set), which
/// `cmd` would expand inside quotes (#1263).
// Windows only: it runs the entry through `cmd`.
#[cfg(windows)]
#[test]
fn on_windows_cmd_starts_the_hook_from_any_folder_name() {
    use std::os::windows::process::CommandExt;
    let tmp = tempfile::tempdir().unwrap();
    for name in ["sp ace & ^", "pct %OS% x", "two %OS%%PATH% y", "one % z"] {
        let dir = tmp.path().join(name);
        fs::create_dir_all(&dir).unwrap();
        let hook = fake(&dir, "plotkeeper-hook", &recording());
        let [_, (_, hooks_json)] = rendered(&dir.join("plotkeeper-hook"), true).unwrap();
        let mut json: serde_json::Value = serde_json::from_str(&hooks_json).unwrap();
        let command = blank_commands(&mut json).remove(0);
        let out = std::process::Command::new("cmd.exe")
            .raw_arg(format!("/s /c \"{command}\""))
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(out.status.success(), "{name}: {out:?}");
        let calls = calls(&hook);
        assert_eq!(calls.len(), 1, "{name}: {out:?}");
        assert_eq!(calls[0].args, ["--agent", "agy"], "{name}");
    }
}

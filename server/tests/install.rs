//! `plotkeeper install` and `uninstall` (#357; #320, "Install and distribution") on a temporary home, with a fake
//! `claude`, a fake `agy` and a fake `codex` on the PATH. The real ones are never on it, so nothing here touches
//! Daniel's setup.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    sync::{Arc, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};

// Unix only: the terminal of `in_terminal` and the FIFO probes use them.
#[cfg(unix)]
use std::{ffi::OsStr, os::unix::fs::FileTypeExt};
// macOS only: the symlinked .zshrc test checks file modes.
#[cfg(target_os = "macos")]
use std::os::unix::fs::PermissionsExt;
use studio_server::install::{Harness, parse_names};
use studio_test_support::fake::{Behaviour, calls, fake, fake_by_args};
use studio_workbench::clock::now_ms;

/// The data folder, relative to the home, where `plotkeeper` puts it with no `XDG_DATA_HOME`, which no start here has.
#[cfg(target_os = "macos")]
const DATA: &str = "Library/Application Support/plotkeeper";
#[cfg(target_os = "linux")]
const DATA: &str = ".local/share/plotkeeper";
#[cfg(windows)]
const DATA: &str = "AppData/Local/plotkeeper";

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

fn recording() -> Behaviour {
    Behaviour {
        record: true,
        ..Default::default()
    }
}

/// A current Claude Code, optionally failing selected plugin calls.
fn claude(tools: &Path, default: &Behaviour, responses: &[(&[&str], Behaviour)]) {
    let version = (
        ["--version"].as_slice(),
        Behaviour {
            stdout: "2.1.139 (Claude Code)\n".into(),
            ..Default::default()
        },
    );
    let mut responses = responses.to_vec();
    responses.insert(0, version);
    fake_by_args(tools, "claude", default, &responses);
}

/// A scratch machine: `home`, and `tools` holding a copy of `plotkeeper` with fake hook binaries beside it and,
/// when asked, the fake `claude` and `agy`.
struct Machine {
    _root: tempfile::TempDir,
    home: PathBuf,
    tools: PathBuf,
}

impl Machine {
    fn new(claude_code: bool, agy: bool) -> Machine {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join(if cfg!(windows) {
            "scratch $home `folder"
        } else {
            "scratch home"
        });
        let tools = root.path().join("tools");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&tools).unwrap();
        fs::copy(
            env!("CARGO_BIN_EXE_plotkeeper"),
            tools.join(exe("plotkeeper")),
        )
        .unwrap();
        for name in ["plotkeeper-hook", "plotkeeper-answer"] {
            fake(&tools, name, &Behaviour::default());
        }
        if claude_code {
            claude(&tools, &recording(), &[]);
        }
        // Logs its arguments and copies nothing: agy's own copy of a plugin is never read back.
        if agy {
            fake(&tools, "agy", &recording());
        }
        Machine {
            _root: root,
            home,
            tools,
        }
    }

    /// Puts a fake `codex` on the PATH, which logs any call: install edits Codex's hook file itself, so it only asks for its version.
    fn with_codex(self) -> Machine {
        fake(&self.tools, "codex", &recording());
        self
    }

    /// Puts a fake `copilot` on the PATH, which logs its arguments and writes nothing, as plotkeeper may not look at
    /// what the real one writes (#361).
    fn with_copilot(self) -> Machine {
        fake(&self.tools, "copilot", &recording());
        self
    }

    /// Puts a fake `qwen` on the PATH, which logs its arguments and writes nothing, as plotkeeper may not look at what
    /// the real one writes (#379).
    fn with_qwen(self) -> Machine {
        fake(&self.tools, "qwen", &recording());
        self
    }

    /// Puts a fake `opencode` on the PATH, which logs any call: install writes OpenCode's plugin file itself, so it
    /// calls none (#370).
    fn with_opencode(self) -> Machine {
        fake(&self.tools, "opencode", &recording());
        self
    }

    /// Puts a fake `cline` on the PATH, which logs its arguments and writes nothing, as plotkeeper may not look at what
    /// the real one writes (#371).
    fn with_cline(self) -> Machine {
        fake(&self.tools, "cline", &recording());
        self
    }

    fn path(&self) -> OsString {
        std::env::join_paths([self.tools.as_path()]).unwrap()
    }

    fn run(&self, verb: &str) -> Output {
        let out = self.run_any(verb);
        assert!(
            out.status.success(),
            "plotkeeper {verb} failed:\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }

    fn run_args(&self, args: &[&str]) -> Output {
        let out = self.run_with(args);
        assert!(out.status.success(), "plotkeeper {args:?} failed: {out:?}");
        out
    }

    /// Runs `plotkeeper verb`, which may fail.
    fn run_any(&self, verb: &str) -> Output {
        self.run_with(&[verb])
    }

    fn run_with(&self, args: &[&str]) -> Output {
        let verb = args.join(" ");
        let mut child = self
            .command()
            .args(args)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        // A process that opens a FIFO waits for a writer forever: the deadline turns that into a failure.
        let deadline = Instant::now() + Duration::from_secs(30);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() > deadline {
                child.kill().unwrap();
                panic!("plotkeeper {verb} did not finish (did it open a FIFO?)");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        child.wait_with_output().unwrap()
    }

    fn command(&self) -> Command {
        let mut command = Command::new(self.tools.join(exe("plotkeeper")));
        self.configure(&mut command);
        command
    }

    fn configure(&self, command: &mut Command) {
        // Starting outside a git repository keeps a project fragment out of the address (#756).
        command
            .current_dir(&self.home)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env_remove("XDG_DATA_HOME")
            .env("PATH", self.path())
            .env("PLOTKEEPER_NO_BROWSER", "1")
            .env("PLOTKEEPER_CARD_WRITER", "fake")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
    }

    /// A bare `plotkeeper` start in a terminal, given through `/usr/bin/script` (`in_terminal`): each `> ` it
    /// asks at is answered with the next of `answers`, and once it prints its address it is stopped with Ctrl+C. Returns
    /// all it printed, with the terminal's line endings made plain.
    // Unix only: `/usr/bin/script` gives the terminal; Windows has its own `start` below.
    #[cfg(unix)]
    fn start(&self, answers: &[&str]) -> String {
        self.in_terminal(&[], answers)
    }

    /// `plotkeeper install` in a terminal, answered as [`Machine::start`] is.
    // Unix only: `/usr/bin/script` gives the terminal; Windows has its own below.
    #[cfg(unix)]
    fn install_asked(&self, answers: &[&str]) -> String {
        self.in_terminal(&["install"], answers)
    }

    // Unix only: `/usr/bin/script` gives the terminal.
    #[cfg(unix)]
    fn in_terminal(&self, args: &[&str], answers: &[&str]) -> String {
        let plotkeeper = self.tools.join(exe("plotkeeper"));
        let args = args.iter().map(OsStr::new);
        let words: Vec<_> = [plotkeeper.as_os_str()].into_iter().chain(args).collect();
        let mut command = in_terminal(&words);
        self.configure(&mut command);
        let mut child = command.stdin(Stdio::piped()).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let mut answered = 0;
        let text = served(&mut child, |_, text, up| {
            let asked = text.replace('\r', "").matches("\n> ").count();
            while answered < asked.min(answers.len()) {
                writeln!(stdin, "{}", answers[answered]).unwrap();
                answered += 1;
            }
            if up {
                // Ctrl+C, through the terminal.
                // The server may have stopped already.
                stdin.write_all(b"\x03").ok();
            }
        });
        text.replace("\r\n", "\n")
    }

    /// Supply the answer at the startup wiring entry point, then run the server with pipes on Windows.
    #[cfg(windows)]
    fn start(&self, answers: &[&str]) -> String {
        let input = answers
            .iter()
            .map(|answer| format!("{answer}\n"))
            .collect::<String>();
        let mut out = Vec::new();
        studio_server::install::wire_on_start(
            &self.home,
            &self.tools,
            Some(&self.path()),
            "",
            true,
            Some(&mut input.as_bytes()),
            &mut out,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        // The wiring step already ran with a terminal. Keep the agents off PATH for the serve check.
        format!("{text}{}", Self::serve(self.command().env("PATH", "")))
    }

    #[cfg(windows)]
    fn install_asked(&self, answers: &[&str]) -> String {
        let input = answers
            .iter()
            .map(|answer| format!("{answer}\n"))
            .collect::<String>();
        let (mut asked, mut out) = (Vec::new(), Vec::new());
        let done = studio_server::install::install(
            &self.home,
            &self.tools,
            Some(&self.path()),
            "",
            &[],
            Some((&mut input.as_bytes(), &mut asked)),
            &mut out,
        );
        let error = done.err().unwrap_or_default();
        String::from_utf8([asked, out].concat()).unwrap() + &error
    }

    /// Start with no terminal and stop the child after it prints its address.
    fn start_without_terminal(&self) -> String {
        Self::serve(&mut self.command())
    }

    fn serve(command: &mut Command) -> String {
        let mut child = command.stdin(Stdio::null()).spawn().unwrap();
        let text = served(&mut child, |child, _, up| {
            if up {
                // Unix stops as at the terminal. Windows has no equivalent signal for this piped child.
                #[cfg(unix)]
                Command::new("/bin/kill")
                    .args(["-INT", &child.id().to_string()])
                    .status()
                    .ok();
                #[cfg(windows)]
                child.kill().ok();
            }
        });
        assert!(text.contains("plotkeeper: http"), "{text}");
        text
    }

    fn calls(&self, tool: &str) -> Vec<String> {
        calls(&self.tools.join(exe(tool)))
            .into_iter()
            // Some tests count plugin calls specifically; install also asks for some agents' version.
            .filter(|call| call.args != ["--version"])
            .map(|call| call.args.join(" "))
            .collect()
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.home.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn data(&self) -> PathBuf {
        DATA.split('/')
            .fold(self.home.clone(), |path, part| path.join(part))
    }

    fn bin(&self) -> String {
        self.data().join("bin").display().to_string()
    }
}

/// Reads what `child` prints, its stdout and stderr, until it exits, calling `each` with all of it so far and whether
/// the server's address is in it, so `each` can answer and, once the server serves, stop it. A start that does not
/// end within 30 seconds, or whose output something it started still holds then, fails.
fn served(child: &mut Child, mut each: impl FnMut(&mut Child, &str, bool)) -> String {
    let text = Arc::new(Mutex::new(String::new()));
    let readers: Vec<_> = [
        child
            .stdout
            .take()
            .map(|o| Box::new(o) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|e| Box::new(e) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .map(|mut from| {
        let text = text.clone();
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n @ 1..) = from.read(&mut buf) {
                text.lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        })
    })
    .collect();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut stopped = false;
    while child.try_wait().unwrap().is_none() {
        let now = text.lock().unwrap().clone();
        let up = now.contains("plotkeeper: http");
        if !stopped {
            each(child, &now, up);
            stopped = up;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            panic!("the start did not end:\n{now}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // A process the start left running may hold its output open: the same deadline turns that into a failure too.
    while !readers.iter().all(JoinHandle::is_finished) {
        assert!(
            Instant::now() < deadline,
            "the start ended, but something it started still holds its output:\n{}",
            text.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    for reader in readers {
        reader.join().unwrap();
    }
    text.lock().unwrap().clone()
}

/// `command` run in a terminal of its own by `/usr/bin/script`, which logs to `/dev/null`. macOS's BSD `script`
/// takes the command's words after the log file; Linux's util-linux `script` takes one shell line after `-c`, so
/// there each word is single-quoted.
// Unix only: Windows has no `/usr/bin/script`.
#[cfg(unix)]
fn in_terminal(command: &[&OsStr]) -> Command {
    let mut script = Command::new("/usr/bin/script");
    #[cfg(target_os = "macos")]
    script.args(["-q", "/dev/null"]).args(command);
    #[cfg(target_os = "linux")]
    {
        let words: Vec<String> = command
            .iter()
            .map(|word| format!("'{}'", word.to_string_lossy().replace('\'', r"'\''")))
            .collect();
        script.args([
            "-q",
            "-e",
            "-c",
            &format!("exec {}", words.join(" ")),
            "/dev/null",
        ]);
    }
    script
}

/// Every file and link under `dir`, by its path from `dir`, with its bytes (a link's target).
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .iter()
                .map(|part| part.to_str().unwrap())
                .collect::<Vec<_>>()
                .join("/");
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_symlink() {
                let target = fs::read_link(&path).unwrap();
                out.insert(rel, target.display().to_string().into_bytes());
            } else if kind.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// A `~/.codex/hooks.json` the user wrote: a hook of their own, in their own layout.
const CODEX_OWN: &str = "{\n    \"description\": \"mine\",\n    \"hooks\": { \"Stop\": [ { \"hooks\": [ { \"type\": \"command\", \"command\": \"python3 ~/.codex/hooks/stop.py\", \"timeout\": 30 } ] } ] }\n}\n";

// Unix only: only the archived macOS app set up .zshrc.
#[cfg(unix)]
const PLOTKEEPER_LINE: &str = "export CLAUDE_CODE_PLUGIN_DIRS=\"$HOME/Library/Application Support/plotkeeper/checkout/plugin\"";
// Unix only: only the archived macOS app set up .zshrc.
#[cfg(unix)]
const FALINKS_LINE: &str = "export CLAUDE_CODE_PLUGIN_DIRS=\"/Users/me/Library/Application Support/dev.falinks.studio/checkout/plugin:/Users/me/own-plugin\"";

/// The legacy setup: the archived app's `~/.zshrc` line with `line`, its agy plugin `studio`, and the plotkeeper
/// plugin it installed for agy with a checkout's hook.
// Unix only: Windows never had the archived app.
#[cfg(unix)]
fn legacy(machine: &Machine, line: &str) {
    machine.write(
        ".zshrc",
        &format!(
            "alias g=git\n# The studio plugin's hooks, for every claude session (#21).\n{line}\nexport EDITOR=vim\n"
        ),
    );
    machine.write(
        ".gemini/config/plugins/studio/plugin.json",
        r#"{ "name": "studio" }"#,
    );
    machine.write(
        ".gemini/config/plugins/studio/hooks.json",
        r#"{ "studio": { "Stop": [{ "type": "command", "command": "/old/checkout/target/release/studio-hook" }] } }"#,
    );
    machine.write(
        ".gemini/config/plugins/plotkeeper/hooks.json",
        r#"{ "plotkeeper": { "Stop": [{ "type": "command", "command": "/old/checkout/target/release/plotkeeper-hook --agent agy" }] } }"#,
    );
}

/// Puts a home's files in place.
type Setup = fn(&Machine);

#[test]
fn install_then_uninstall_leaves_every_file_byte_identical() {
    let absent = |_: &Machine| {};
    let present = |m: &Machine| {
        m.write(".zshrc", "alias g=git\n");
        m.write(".codex/hooks.json", "{}\n");
        m.write(".claude/settings.json", "{ \"theme\": \"dark\" }\n");
        m.write(".gemini/config/plugins/other/plugin.json", "{}");
        m.write(&format!("{DATA}/events.jsonl"), "{}\n");
    };
    let customised = |m: &Machine| {
        // Unix only: include old agy and .zshrc setup where the legacy tests run.
        #[cfg(unix)]
        legacy(m, FALINKS_LINE);
        m.write(".claude/settings.json", "{ \"enabledPlugins\": {} }\n");
        m.write(".gemini/config/plugins/other/plugin.json", "{}");
        m.write(".codex/hooks.json", CODEX_OWN);
        m.write(
            ".qwen/settings.json",
            "{ \"env\": { \"DASHSCOPE_API_KEY\": \"sk-planted\" } }\n",
        );
        m.write(
            ".cline/data/settings/providers.json",
            "{ \"anthropic\": { \"apiKey\": \"sk-planted\" } }\n",
        );
    };
    let homes: [(&str, Setup); 3] = [
        ("absent", absent),
        ("present", present),
        ("customised", customised),
    ];
    for (name, setup) in homes {
        for (claude, agy) in [(true, true), (false, false)] {
            let machine = Machine::new(claude, agy);
            let machine = if claude {
                machine
                    .with_codex()
                    .with_opencode()
                    .with_copilot()
                    .with_qwen()
                    .with_cline()
            } else {
                machine
            };
            setup(&machine);
            let before = files(&machine.home);
            machine.run("install");
            // With no agent found there is nothing to connect.
            let changed = files(&machine.home) != before;
            assert_eq!(changed, claude, "{name}: whether install changed anything");
            // Agents go and come back one at a time first: a full uninstall still restores everything.
            for args in [
                &["uninstall", "codex", "agy", "opencode", "claude"][..],
                &["install", "codex", "agy"],
                &["uninstall", "agy", "qwen", "copilot", "cline", "cursor"],
                &["install", "agy", "claude", "opencode", "qwen"],
                &["uninstall", "opencode"],
            ] {
                if claude {
                    machine.run_args(args);
                }
            }
            machine.run("uninstall");
            assert_eq!(
                files(&machine.home),
                before,
                "{name}, claude {claude}, agy {agy}"
            );
        }
    }
}

#[test]
fn a_harness_not_found_is_skipped_with_one_line() {
    let machine = Machine::new(false, false);
    let out = machine.run("install");
    let text = String::from_utf8_lossy(&out.stdout);
    for label in [
        "Claude Code",
        "Antigravity CLI",
        "Codex",
        "Copilot",
        "Qwen Code",
        "OpenCode",
        "Cline",
    ] {
        let lines = text
            .lines()
            .filter(|l| l.contains(label) && l.contains("not found"))
            .count();
        assert_eq!(lines, 1, "{label}: {text}");
    }
    // With none found there is nothing to connect.
    assert!(text.contains("Nothing was changed."), "{text}");
    assert!(files(&machine.home).is_empty(), "{text}");
}

/// The commands of a `hooks.json`, with the event each sits under.
fn commands(path: &Path) -> Vec<(String, String)> {
    fn walk(v: &serde_json::Value, event: &str, out: &mut Vec<(String, String)>) {
        match v {
            serde_json::Value::Object(o) => {
                if let Some(c) = o.get("command") {
                    out.push((event.to_owned(), c.as_str().unwrap().to_owned()));
                }
                for (k, v) in o {
                    let event = if k.chars().next().unwrap().is_uppercase() {
                        k
                    } else {
                        event
                    };
                    walk(v, event, out);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, event, out)),
            _ => {}
        }
    }
    let text = fs::read_to_string(path).unwrap();
    let mut out = Vec::new();
    walk(&serde_json::from_str(&text).unwrap(), "", &mut out);
    out
}

/// The `hooks.json` files of every plugin the agents run after install: Claude Code's and agy's rendered in the data
/// folder, which `claude plugin install` and `agy plugin install` take. Backups are not among them.
fn installed_hooks(machine: &Machine) -> Vec<PathBuf> {
    let mut found: Vec<_> = files(&machine.home)
        .into_keys()
        .filter(|p| p.ends_with("hooks.json"))
        .filter(|p| {
            p.starts_with(&format!("{DATA}/plugins/claude/"))
                || p.starts_with(&format!("{DATA}/plugins/agy/"))
                || p == ".codex/hooks.json"
        })
        .map(|p| {
            p.split('/')
                .fold(machine.home.clone(), |path, part| path.join(part))
        })
        .collect();
    found.sort();
    found
}

// Unix only: it checks agy and the archived app’s migration.
#[cfg(unix)]
#[test]
fn with_the_legacy_setup_present_exactly_one_hook_records_each_event() {
    for line in [PLOTKEEPER_LINE, FALINKS_LINE] {
        let machine = Machine::new(true, true);
        legacy(&machine, line);
        machine.run("install");

        // The archived app's `~/.zshrc` cleanup is macOS only (#701).
        if cfg!(target_os = "macos") {
            let zshrc = fs::read_to_string(machine.home.join(".zshrc")).unwrap();
            assert!(!zshrc.contains("checkout/plugin"), "{zshrc}");
            assert!(!zshrc.contains("for every claude session"), "{zshrc}");
            assert!(zshrc.contains("alias g=git\n") && zshrc.contains("export EDITOR=vim\n"));
            if line == FALINKS_LINE {
                // The entries that are not plotkeeper's stay.
                assert!(
                    zshrc.contains("export CLAUDE_CODE_PLUGIN_DIRS=\"/Users/me/own-plugin\""),
                    "{zshrc}"
                );
            }
        }
        let calls = machine.calls("agy");
        assert!(
            calls.contains(&"plugin uninstall studio".to_owned()),
            "{calls:?}"
        );
        assert_eq!(
            machine
                .calls("claude")
                .iter()
                .filter(|c| c.starts_with("plugin install"))
                .count(),
            1
        );

        // Per agent, each event has one command that records.
        for hooks in installed_hooks(&machine) {
            let recording: Vec<_> = commands(&hooks)
                .into_iter()
                .filter(|(_, c)| c.contains("plotkeeper-hook"))
                .map(|(event, _)| event)
                .collect();
            let mut unique = recording.clone();
            unique.sort();
            unique.dedup();
            assert!(!recording.is_empty(), "{}", hooks.display());
            assert_eq!(recording.len(), unique.len(), "{}", hooks.display());
        }
        // One Claude Code plugin and one agy plugin.
        assert_eq!(
            installed_hooks(&machine).len(),
            2,
            "{:?}",
            installed_hooks(&machine)
        );
    }
}

#[test]
fn after_install_every_hook_command_names_the_data_folders_bin() {
    let machine = Machine::new(true, true).with_codex();
    // Unix only: Windows does not migrate agy's archived plugin.
    #[cfg(unix)]
    legacy(&machine, PLOTKEEPER_LINE);
    machine.run("install");
    let hooks = installed_hooks(&machine);
    let claude_hooks = machine
        .data()
        .join("plugins/claude/plotkeeper/hooks/hooks.json");
    assert!(hooks.contains(&claude_hooks), "{hooks:?}");
    assert!(
        hooks.contains(&machine.home.join(".codex").join("hooks.json")),
        "{hooks:?}"
    );
    let agy_hooks = machine.data().join("plugins/agy/plotkeeper/hooks.json");
    assert!(hooks.contains(&agy_hooks), "{hooks:?}");
    for path in hooks {
        for (_, command) in commands(&path) {
            let bin = machine.bin();
            if cfg!(windows) && path == claude_hooks {
                assert!(
                    studio_hook::HOOK_BINARIES
                        .iter()
                        .any(|name| command == format!("{bin}\\{name}")),
                    "{command}"
                );
            } else if cfg!(windows) && path == agy_hooks {
                assert_eq!(
                    command,
                    format!("\"{bin}\\plotkeeper-hook.exe\" --agent agy")
                );
            } else if cfg!(windows) {
                assert_eq!(command, hook_command(&machine, "codex"));
            } else {
                assert!(
                    command.contains(&format!("\"{bin}/plotkeeper-")),
                    "{command}"
                );
            }
            for elsewhere in [
                "target/",
                "checkout",
                "node_modules",
                "CLAUDE_PLUGIN_ROOT",
                "__PLOTKEEPER",
            ] {
                assert!(!command.contains(elsewhere), "{command}");
            }
        }
    }
    for name in studio_hook::HOOK_BINARIES {
        assert!(
            fs::read(machine.data().join("bin").join(name)).unwrap()
                == fs::read(machine.tools.join(name)).unwrap(),
            "the installed copy of {name} differs from its source"
        );
    }
}

// @law: install-never-opens-claude-settings
// Unix only: opening a FIFO is the probe. install_windows.rs checks the law with a named pipe.
#[cfg(unix)]
#[test]
fn claude_code_goes_through_claude_plugin_and_its_settings_file_is_never_opened() {
    let machine = Machine::new(true, false);
    fs::create_dir_all(machine.home.join(".claude")).unwrap();
    // A FIFO: opening it, to read or to write, waits for the other end, so `run` fails on its deadline.
    let settings = machine.home.join(".claude/settings.json");
    assert!(
        Command::new("mkfifo")
            .arg(&settings)
            .status()
            .unwrap()
            .success()
    );

    machine.run("install");
    let marketplace = machine.data().join("plugins").join("claude");
    assert_eq!(
        machine.calls("claude"),
        [
            format!("plugin marketplace add {}", marketplace.display()),
            "plugin install plotkeeper@plotkeeper".to_owned(),
        ]
    );
    machine.run("uninstall");
    assert_eq!(
        machine.calls("claude")[2..],
        [
            "plugin uninstall plotkeeper@plotkeeper".to_owned(),
            "plugin marketplace remove plotkeeper".to_owned(),
        ]
    );
    assert!(
        fs::symlink_metadata(&settings)
            .unwrap()
            .file_type()
            .is_fifo()
    );
}

#[test]
fn a_second_install_keeps_the_first_backups() {
    let machine = Machine::new(true, true).with_codex();
    // Unix only: keep the original agy and .zshrc backups in the round trip.
    #[cfg(unix)]
    legacy(&machine, PLOTKEEPER_LINE);
    machine.write(".codex/hooks.json", CODEX_OWN);
    let before = files(&machine.home);
    machine.run("install");
    machine.run("install");
    let marketplace = format!(
        "plugin marketplace add {}",
        machine.data().join("plugins").join("claude").display()
    );
    let install = "plugin install plotkeeper@plotkeeper";
    let uninstall = "plugin uninstall plotkeeper@plotkeeper";
    let remove = "plugin marketplace remove plotkeeper";
    assert_eq!(
        machine.calls("claude"),
        [
            marketplace.as_str(),
            install,
            uninstall,
            remove,
            &marketplace,
            install
        ]
    );
    machine.run("uninstall");
    assert_eq!(machine.calls("claude")[6..], [uninstall, remove]);
    assert_eq!(files(&machine.home), before);
}

/// Commands of a hook file, each with the event it sits under.
type Commands = Vec<(String, String)>;

/// plotkeeper's commands in `~/.codex/hooks.json`, by event, and every other command.
fn codex_commands(machine: &Machine) -> (Commands, Commands) {
    let path = machine.home.join(".codex/hooks.json");
    assert!(path.is_file(), "{} was never written", path.display());
    let all = commands(&path);
    all.into_iter()
        .partition(|(_, c)| c.contains("plotkeeper-hook"))
}

fn hook_command(machine: &Machine, agent: &str) -> String {
    let bin = machine.bin();
    if cfg!(windows) {
        let quoted_bin = bin.replace('`', "``").replace('$', "`$");
        format!("& \"{quoted_bin}\\plotkeeper-hook.exe\" --agent {agent}")
    } else {
        format!("\"{bin}/plotkeeper-hook\" --agent {agent}")
    }
}

#[test]
fn codex_gets_one_recording_hook_per_event_beside_the_users_own_and_the_trust_step() {
    let machine = Machine::new(false, false).with_codex();
    machine.write(".codex/hooks.json", CODEX_OWN);
    let out = machine.run("install");
    machine.run("install");

    let text = String::from_utf8_lossy(&out.stdout);
    let connecting = text.find("Connecting…\n").unwrap();
    let step = text.find("Codex: ").unwrap();
    assert!(connecting < step, "{text}");
    assert_eq!(groups(&text), ["One step left: Codex"], "{text}");
    assert!(text.contains(TRUST), "{text}");
    let (ours, theirs) = codex_commands(&machine);
    assert_eq!(
        theirs,
        [(
            "Stop".to_owned(),
            "python3 ~/.codex/hooks/stop.py".to_owned()
        )]
    );
    let events: Vec<_> = ours.iter().map(|(e, _)| e.as_str()).collect();
    assert_eq!(
        events,
        [
            "Interrupt",
            "PermissionRequest",
            "PostToolUse",
            "PreToolUse",
            "SessionEnd",
            "SessionStart",
            "Stop",
            "UserPromptSubmit"
        ]
    );
    let command = hook_command(&machine, "codex");
    assert!(ours.iter().all(|(_, c)| *c == command), "{ours:?}");
    // Install edits the file itself: Codex has no command for its hooks.
    assert!(machine.calls("codex").is_empty());
}

#[test]
fn a_codex_hook_file_changed_after_install_loses_only_plotkeepers_hooks_at_uninstall() {
    let machine = Machine::new(false, false).with_codex();
    machine.run("install");
    let path = machine.home.join(".codex/hooks.json");
    let mut file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    file["hooks"]["Stop"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({ "hooks": [{ "type": "command", "command": "say done" }] }));
    fs::write(&path, file.to_string()).unwrap();

    let out = machine.run("uninstall");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Codex"), "{text}");
    let (ours, theirs) = codex_commands(&machine);
    assert!(ours.is_empty(), "{ours:?}");
    assert_eq!(theirs, [("Stop".to_owned(), "say done".to_owned())]);
}

impl Machine {
    /// Puts a fake Cursor CLI, `agent`, on the PATH, which logs any call: install edits Cursor's hook file itself.
    fn with_cursor(self) -> Machine {
        fake(&self.tools, "agent", &recording());
        self
    }
}

/// A `~/.cursor/hooks.json` the user wrote: a hook of their own, in their own layout.
const CURSOR_OWN: &str = "{\n  \"version\": 1,\n  \"hooks\": {\n    \"stop\": [ { \"command\": \"./hooks/audit.sh\" } ]\n  }\n}\n";

/// The commands of `~/.cursor/hooks.json`, each with its event, plotkeeper's and the others apart.
fn cursor_commands(machine: &Machine) -> (Commands, Commands) {
    let path = machine.home.join(".cursor/hooks.json");
    assert!(path.is_file(), "{} was never written", path.display());
    let text = fs::read_to_string(path).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["version"], 1, "{text}");
    let mut all = Vec::new();
    for (event, entries) in file["hooks"].as_object().unwrap() {
        for entry in entries.as_array().unwrap() {
            all.push((event.clone(), entry["command"].as_str().unwrap().to_owned()));
        }
    }
    all.into_iter()
        .partition(|(_, c)| c.contains("plotkeeper-hook"))
}

/// Cursor's user-level hook file absent (with and without `~/.cursor`), present and customised (#362).
#[test]
fn cursor_install_then_uninstall_leaves_its_hook_file_byte_identical() {
    let setups: [(&str, Setup); 4] = [
        ("absent", |_| {}),
        ("no file", |m| {
            fs::create_dir_all(m.home.join(".cursor/projects")).unwrap();
        }),
        ("present", |m| {
            m.write(".cursor/hooks.json", "{ \"version\": 1, \"hooks\": {} }\n");
        }),
        ("customised", |m| m.write(".cursor/hooks.json", CURSOR_OWN)),
    ];
    for (name, setup) in setups {
        let machine = Machine::new(false, false).with_cursor();
        setup(&machine);
        let before = files(&machine.home);
        machine.run("install");
        let (ours, _) = cursor_commands(&machine);
        assert_eq!(ours.len(), 7, "{name}");
        machine.run("uninstall");
        assert_eq!(files(&machine.home), before, "{name}");
    }
}

#[test]
fn cursor_gets_one_recording_hook_per_event_beside_the_users_own() {
    let machine = Machine::new(false, false).with_cursor();
    machine.write(".cursor/hooks.json", CURSOR_OWN);
    let out = machine.run("install");
    machine.run("install");

    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Cursor"), "{text}");
    let (ours, theirs) = cursor_commands(&machine);
    assert_eq!(theirs, [("stop".to_owned(), "./hooks/audit.sh".to_owned())]);
    let events: Vec<_> = ours.iter().map(|(e, _)| e.as_str()).collect();
    assert_eq!(
        events,
        [
            "afterAgentResponse",
            "beforeSubmitPrompt",
            "postToolUse",
            "postToolUseFailure",
            "sessionEnd",
            "sessionStart",
            "stop"
        ]
    );
    let command = hook_command(&machine, "cursor");
    assert!(ours.iter().all(|(_, c)| *c == command), "{ours:?}");
    assert!(machine.calls("agent").is_empty());
    // Never a project's hook file.
    assert!(!machine.home.join(".cursor/.cursor").exists());
}

#[test]
fn a_cursor_hook_file_changed_after_install_loses_only_plotkeepers_hooks_at_uninstall() {
    let machine = Machine::new(false, false).with_cursor();
    machine.run("install");
    let path = machine.home.join(".cursor/hooks.json");
    let mut file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    file["hooks"]["stop"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({ "command": "say done" }));
    fs::write(&path, file.to_string()).unwrap();

    let out = machine.run("uninstall");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Cursor"), "{text}");
    let (ours, theirs) = cursor_commands(&machine);
    assert!(ours.is_empty(), "{ours:?}");
    assert_eq!(theirs, [("stop".to_owned(), "say done".to_owned())]);
}

#[test]
fn cursor_not_found_is_skipped_with_one_line() {
    let machine = Machine::new(false, false);
    let out = machine.run("install");
    let text = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<_> = text.lines().filter(|l| l.contains("Cursor")).collect();
    assert_eq!(lines.len(), 1, "{text}");
    assert!(lines[0].contains("not found"), "{text}");
    assert!(!machine.home.join(".cursor").exists());
}

/// Copilot goes through its own plugin channel (#361; #320, "Install obeys the credentials rule"): install renders
/// `plugin-copilot/` into the data folder and runs `copilot plugin install` on it, uninstall runs `copilot plugin
/// uninstall`, and neither opens a file of Copilot's: each one that can hold its login or settings is a FIFO here.
// Unix only: the probes are FIFOs.
#[cfg(unix)]
#[test]
fn copilot_goes_through_copilot_plugin_and_never_opens_its_files() {
    let machine = Machine::new(false, false).with_copilot();
    let copilot = machine.home.join(".copilot");
    fs::create_dir_all(copilot.join("hooks")).unwrap();
    let files = [
        copilot.join("config.json"),
        copilot.join("settings.json"),
        copilot.join("hooks/own.json"),
    ];
    for file in &files {
        assert!(Command::new("mkfifo").arg(file).status().unwrap().success());
    }

    machine.run("install");
    let plugin = machine.data().join("plugins/copilot/plotkeeper");
    assert_eq!(
        machine.calls("copilot"),
        [format!("plugin install {}", plugin.display())]
    );
    let manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(plugin.join("plugin.json")).unwrap()).unwrap();
    assert_eq!(manifest["name"], "plotkeeper");
    let hooks = commands(&plugin.join("hooks.json"));
    assert_eq!(hooks.len(), 8, "{hooks:?}");
    // `notification` says a permission prompt or a question waits on Daniel (#862).
    assert!(
        hooks
            .iter()
            .any(|(_, c)| c.ends_with("--event notification")),
        "{hooks:?}"
    );
    for (_, command) in hooks {
        let ours = format!(
            "\"{}/plotkeeper-hook\" --agent copilot --event ",
            machine.bin()
        );
        assert!(command.starts_with(&ours), "{command}");
    }

    machine.run("uninstall");
    assert_eq!(
        machine.calls("copilot")[1..],
        ["plugin uninstall plotkeeper".to_owned()]
    );
    assert!(!machine.data().join("plugins").exists());
    for file in &files {
        assert!(fs::symlink_metadata(file).unwrap().file_type().is_fifo());
    }
}

/// A second install whose `qwen extensions install` fails, after it took the first extension out, leaves nothing for
/// uninstall to take out of Qwen Code, so uninstall does not fail on an extension that is gone.
#[test]
fn a_second_qwen_install_that_fails_leaves_uninstall_nothing_to_undo_there() {
    let machine = Machine::new(false, false).with_qwen();
    machine.run("install");
    fake_by_args(
        &machine.tools,
        "qwen",
        &recording(),
        &[(
            &["--consent"],
            Behaviour {
                code: 1,
                ..Default::default()
            },
        )],
    );
    assert!(!machine.run_any("install").status.success());
    let calls = machine.calls("qwen").len();
    machine.run("uninstall");
    assert_eq!(machine.calls("qwen").len(), calls);
}

/// A second install whose `qwen extensions uninstall` fails for another reason than the extension being gone keeps
/// its record, so uninstall still takes the extension out.
#[test]
fn a_second_qwen_install_whose_uninstall_fails_keeps_the_extension_recorded() {
    let machine = Machine::new(false, false).with_qwen();
    machine.run("install");
    fake(
        &machine.tools,
        "qwen",
        &Behaviour {
            code: 1,
            stderr: "Permission denied".into(),
            ..recording()
        },
    );
    assert!(!machine.run_any("install").status.success());
    assert!(!machine.run_any("uninstall").status.success());
    assert_eq!(
        machine.calls("qwen").last().unwrap(),
        "extensions uninstall plotkeeper"
    );
    assert!(
        machine
            .data()
            .join("bin")
            .join(exe("plotkeeper-hook"))
            .exists()
    );
}

#[test]
fn a_second_copilot_install_replaces_its_plugin() {
    let machine = Machine::new(false, false).with_copilot();
    machine.run("install");
    machine.run("install");
    let plugin = machine
        .data()
        .join("plugins")
        .join("copilot")
        .join("plotkeeper");
    let install = format!("plugin install {}", plugin.display());
    assert_eq!(
        machine.calls("copilot"),
        [
            install.clone(),
            "plugin uninstall plotkeeper".to_owned(),
            install
        ]
    );
}

/// Qwen Code goes through its own extension channel (#379): its hooks otherwise live in `~/.qwen/settings.json`,
/// which can hold API keys, so install renders `plugin-qwen/` into the data folder and runs `qwen extensions install`
/// on it, uninstall runs `qwen extensions uninstall`, and neither opens a file of Qwen Code's: each one that can hold
/// its keys or settings is a FIFO here.
// @law: install-never-opens-qwen-settings
// Unix only: the probes are FIFOs, which Windows does not have.
#[cfg(unix)]
#[test]
fn qwen_goes_through_qwen_extensions_and_never_opens_its_files() {
    let machine = Machine::new(false, false).with_qwen();
    let qwen = machine.home.join(".qwen");
    fs::create_dir_all(qwen.join("extensions")).unwrap();
    let files = [
        qwen.join("settings.json"),
        qwen.join(".env"),
        qwen.join("extensions/extension-enablement.json"),
    ];
    for file in &files {
        assert!(Command::new("mkfifo").arg(file).status().unwrap().success());
    }

    machine.run("install");
    let extension = machine.data().join("plugins/qwen/plotkeeper");
    assert_eq!(
        machine.calls("qwen"),
        [format!(
            "extensions install {} --consent",
            extension.display()
        )]
    );
    let manifest = extension.join("qwen-extension.json");
    let parsed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&manifest).unwrap()).unwrap();
    assert_eq!(parsed["name"], "plotkeeper");
    let hooks = commands(&manifest);
    let mut events: Vec<_> = hooks.iter().map(|(e, _)| e.as_str()).collect();
    events.sort();
    assert_eq!(
        events,
        [
            "Notification",
            "PermissionRequest",
            "PostToolUse",
            "PostToolUseFailure",
            "PreToolUse",
            "SessionEnd",
            "SessionStart",
            "Stop",
            "StopFailure",
            "UserPromptSubmit"
        ]
    );
    for (_, command) in hooks {
        assert_eq!(
            command,
            format!("\"{}/plotkeeper-hook\" --agent qwen", machine.bin())
        );
    }

    machine.run("install");
    let install = format!("extensions install {} --consent", extension.display());
    assert_eq!(
        machine.calls("qwen"),
        [
            install.clone(),
            "extensions uninstall plotkeeper".to_owned(),
            install
        ]
    );

    machine.run("uninstall");
    assert_eq!(
        machine.calls("qwen")[3..],
        ["extensions uninstall plotkeeper".to_owned()]
    );
    assert!(!machine.data().join("plugins").exists());
    for file in &files {
        assert!(fs::symlink_metadata(file).unwrap().file_type().is_fifo());
    }
}

/// Cline keeps its API keys in its config folder (#371), so install renders `plugin-cline/` into the data folder and
/// runs `cline plugin install` on it, after `cline plugin uninstall` of an earlier one (Cline refuses to install over
/// one), uninstall runs `cline plugin uninstall`, and neither opens a file of
/// Cline's: its provider settings, which hold its keys, and its global settings are FIFOs here.
// @law: install-never-opens-cline-config
// Unix only: the probes are FIFOs, which Windows does not have.
#[cfg(unix)]
#[test]
fn cline_goes_through_cline_plugin_and_never_opens_its_files() {
    let machine = Machine::new(false, false).with_cline();
    let settings = machine.home.join(".cline/data/settings");
    fs::create_dir_all(&settings).unwrap();
    let files = [
        settings.join("providers.json"),
        settings.join("global-settings.json"),
    ];
    for file in &files {
        assert!(Command::new("mkfifo").arg(file).status().unwrap().success());
    }

    machine.run("install");
    let plugin = machine.data().join("plugins/cline/plotkeeper");
    let (uninstall, install) = (
        "plugin uninstall plotkeeper".to_owned(),
        format!("plugin install {}", plugin.display()),
    );
    assert_eq!(machine.calls("cline"), [uninstall.clone(), install.clone()]);
    let package: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(plugin.join("package.json")).unwrap()).unwrap();
    assert_eq!(package["name"], "plotkeeper");
    assert_eq!(
        package["cline"]["plugins"][0]["paths"][0],
        "./plotkeeper.js"
    );
    let entry = fs::read_to_string(plugin.join("plotkeeper.js")).unwrap();
    assert!(
        entry.contains(&format!(
            "const HOOK = \"{}/plotkeeper-hook\";",
            machine.bin()
        )),
        "{entry}"
    );
    assert!(entry.contains(r#"["--agent", "cline"]"#));

    // A second install replaces the first.
    machine.run("install");
    assert_eq!(
        machine.calls("cline")[2..],
        [uninstall.clone(), install.clone()]
    );

    machine.run("uninstall");
    assert_eq!(machine.calls("cline")[4..], [uninstall]);
    assert!(!machine.data().join("plugins").exists());
    for file in &files {
        assert!(fs::symlink_metadata(file).unwrap().file_type().is_fifo());
    }
}

/// An agent's own words for a plugin it does not have, as when the user took plotkeeper's out with the agent's own
/// command, count as uninstalled: Claude Code 2.1.357's, Copilot CLI 1.0.129's, Qwen Code 0.28.4's and Cline CLI
/// 3.0.76's.
#[test]
fn a_plugin_already_gone_is_uninstalled() {
    const PLUGIN: (&[&str], &str) = (
        &["uninstall", "plotkeeper@plotkeeper"],
        "✘ Failed to uninstall plugin \"plotkeeper@plotkeeper\": Plugin \"plotkeeper@plotkeeper\" not found in installed plugins",
    );
    const MARKETPLACE: (&[&str], &str) = (
        &["marketplace", "remove", "plotkeeper"],
        "✘ Failed to remove marketplace: Marketplace 'plotkeeper' not found",
    );
    for (id, gone) in [
        ("claude", &[PLUGIN, MARKETPLACE][..]),
        ("claude", &[PLUGIN]),
        ("claude", &[MARKETPLACE]),
        (
            "copilot",
            &[(
                &["uninstall", "plotkeeper"],
                "Failed to uninstall plugin: Plugin \"plotkeeper\" is not installed",
            )],
        ),
        (
            "qwen",
            &[(&["uninstall", "plotkeeper"], "Extension not found.")],
        ),
        (
            "cline",
            &[(
                &["uninstall", "plotkeeper"],
                "error: No plugin found matching \"plotkeeper\"",
            )],
        ),
    ] {
        for verb in [&["uninstall", id][..], &["uninstall"]] {
            let machine = Machine::new(true, false)
                .with_copilot()
                .with_qwen()
                .with_cline();
            let before = files(&machine.home);
            let responses: Vec<_> = gone
                .iter()
                .map(|(args, words)| {
                    let fails = Behaviour {
                        code: 1,
                        stderr: (*words).into(),
                        ..Default::default()
                    };
                    (*args, fails)
                })
                .collect();
            match id {
                "claude" => claude(&machine.tools, &recording(), &responses),
                _ => drop(fake_by_args(&machine.tools, id, &recording(), &responses)),
            }
            // Cline's first install asks for an uninstall too.
            machine.run_args(&["install", id]);

            let text = said(&machine.run_args(verb));

            for (args, _) in gone {
                assert!(text.contains(&args.join(" ")), "{verb:?}: {text}");
            }
            machine.run("uninstall");
            assert_eq!(files(&machine.home), before, "{verb:?}");
        }
    }
}

/// OpenCode 2 loads every `.js` file in `~/.config/opencode/plugins/`, and has no command for a local plugin file, so
/// install writes plotkeeper's there itself and uninstall removes it, with the folders install made for it (#370).
/// OpenCode's config and login files, which can hold API keys, are FIFOs here: opening one would hang the test.
// @law: install-never-opens-opencode-config
// Unix only: the probes are FIFOs.
#[cfg(unix)]
#[test]
fn opencode_gets_its_plugin_file_and_its_other_files_are_never_opened() {
    let machine = Machine::new(false, false).with_opencode();
    let config = machine.home.join(".config/opencode");
    machine.write(".config/opencode/plugins/mine.js", "export default {}\n");
    let secrets = [
        config.join("opencode.json"),
        config.join("opencode.jsonc"),
        machine.home.join(".local/share/opencode/auth.json"),
    ];
    fs::create_dir_all(machine.home.join(".local/share/opencode")).unwrap();
    for file in &secrets {
        assert!(Command::new("mkfifo").arg(file).status().unwrap().success());
    }

    for _ in 0..2 {
        machine.run("install");
        let plugin = fs::read_to_string(config.join("plugins/plotkeeper.js")).unwrap();
        let hook = format!("const HOOK = \"{}/plotkeeper-hook\";", machine.bin());
        assert!(plugin.contains(&hook), "{plugin}");
        assert!(plugin.contains(r#"["--agent", "opencode"]"#), "{plugin}");
        assert!(!plugin.contains("__PLOTKEEPER_BIN__"), "{plugin}");
    }
    assert!(machine.calls("opencode").is_empty());

    machine.run("uninstall");
    assert!(!config.join("plugins/plotkeeper.js").exists());
    assert_eq!(
        fs::read_to_string(config.join("plugins/mine.js")).unwrap(),
        "export default {}\n"
    );
    for file in &secrets {
        assert!(fs::symlink_metadata(file).unwrap().file_type().is_fifo());
    }
}

/// On a home with no `~/.config`, uninstall removes the folders install made for OpenCode's plugin, which a list of
/// files cannot show (#370).
#[test]
fn opencode_install_then_uninstall_leaves_no_folder_it_made() {
    let machine = Machine::new(false, false).with_opencode();
    machine.run("install");
    assert!(
        machine
            .home
            .join(".config/opencode/plugins/plotkeeper.js")
            .is_file()
    );
    machine.run("uninstall");
    assert!(!machine.home.join(".config").exists());

    let machine = Machine::new(false, false).with_opencode();
    machine.write(".config/other/file", "x");
    machine.run("install");
    machine.run("uninstall");
    assert!(machine.home.join(".config/other/file").is_file());
    assert!(!machine.home.join(".config/opencode").exists());
}

/// A `plotkeeper.js` of the user's own in OpenCode's plugins folder is backed up at install and put back at uninstall,
/// and one the user wrote over plotkeeper's after install is left as it is (#370).
#[test]
fn opencode_keeps_a_plotkeeper_js_that_is_not_plotkeepers() {
    let machine = Machine::new(false, false).with_opencode();
    let own = "export default { id: \"mine\", setup() {} }\n";
    machine.write(".config/opencode/plugins/plotkeeper.js", own);
    let before = files(&machine.home);
    machine.run("install");
    machine.run("install");
    let plugin = machine.home.join(".config/opencode/plugins/plotkeeper.js");
    assert!(fs::read_to_string(&plugin).unwrap().contains("--agent"));
    machine.run("uninstall");
    assert_eq!(files(&machine.home), before);

    let machine = Machine::new(false, false).with_opencode();
    machine.run("install");
    machine.write(".config/opencode/plugins/plotkeeper.js", own);
    let out = machine.run("uninstall");
    let plugin = machine.home.join(".config/opencode/plugins/plotkeeper.js");
    assert_eq!(fs::read_to_string(&plugin).unwrap(), own);
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("left as it is"),
        "{out:?}"
    );

    // One written over plotkeeper's before a second install is backed up by it, and put back at uninstall.
    let machine = Machine::new(false, false).with_opencode();
    machine.run("install");
    machine.write(".config/opencode/plugins/plotkeeper.js", own);
    machine.run("install");
    machine.run("uninstall");
    let plugin = machine.home.join(".config/opencode/plugins/plotkeeper.js");
    assert_eq!(fs::read_to_string(&plugin).unwrap(), own);
}

/// Adds the user's own hook `command` under `event` to the hook file at `rel`, as an entry of `entry`'s shape.
fn add_own_hook(machine: &Machine, rel: &str, event: &str, entry: serde_json::Value) {
    let path = machine.home.join(rel);
    let mut file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    file["hooks"][event].as_array_mut().unwrap().push(entry);
    fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();
}

/// Between two installs of one template, and after an older template's install.
#[test]
fn a_hook_the_user_added_between_two_installs_stays_at_uninstall() {
    for older_template in [false, true] {
        let machine = Machine::new(false, false).with_codex().with_cursor();
        machine.write(".codex/hooks.json", CODEX_OWN);
        machine.write(".cursor/hooks.json", CURSOR_OWN);
        machine.run("install");
        if older_template {
            as_an_older_template_left_it(&machine, ".codex/hooks.json", "codex", "Notification");
            as_an_older_template_left_it(&machine, ".cursor/hooks.json", "cursor", "afterFileEdit");
        }
        add_own_hook(
            &machine,
            ".codex/hooks.json",
            "Stop",
            serde_json::json!({ "hooks": [{ "type": "command", "command": "say done" }] }),
        );
        add_own_hook(
            &machine,
            ".cursor/hooks.json",
            "stop",
            serde_json::json!({ "command": "say done" }),
        );
        machine.run("install");
        machine.run("uninstall");

        let (ours, theirs) = codex_commands(&machine);
        assert!(ours.is_empty(), "older template {older_template}: {ours:?}");
        assert_eq!(
            theirs,
            [
                (
                    "Stop".to_owned(),
                    "python3 ~/.codex/hooks/stop.py".to_owned()
                ),
                ("Stop".to_owned(), "say done".to_owned())
            ]
        );
        let (ours, theirs) = cursor_commands(&machine);
        assert!(ours.is_empty(), "older template {older_template}: {ours:?}");
        assert_eq!(
            theirs,
            [
                ("stop".to_owned(), "./hooks/audit.sh".to_owned()),
                ("stop".to_owned(), "say done".to_owned())
            ]
        );
    }
}

#[test]
fn uninstall_runs_every_step_and_a_rerun_retries_only_the_failed_one() {
    let machine = Machine::new(true, true).with_codex();
    machine.write(".codex/hooks.json", CODEX_OWN);
    let before = files(&machine.home);
    machine.run("install");
    // agy is gone from the PATH at uninstall.
    let agy = machine.tools.join(exe("agy"));
    let kept = machine.tools.join("agy-kept");
    fs::rename(&agy, &kept).unwrap();

    let out = machine.run_any("uninstall");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("`agy` not found"), "{text}");
    // The steps after agy's ran.
    assert!(
        machine
            .calls("claude")
            .iter()
            .any(|c| c.starts_with("plugin marketplace remove")),
        "{text}"
    );
    assert_eq!(
        fs::read_to_string(machine.home.join(".codex/hooks.json")).unwrap(),
        CODEX_OWN
    );

    fs::rename(&kept, &agy).unwrap();
    let claude_calls = machine.calls("claude").len();
    let out = machine.run("uninstall");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("agy plugin uninstall"), "{text}");
    assert!(!text.contains("Codex"), "{text}");
    assert_eq!(machine.calls("claude").len(), claude_calls, "{text}");
    assert_eq!(files(&machine.home), before);
}

/// A `claude` on the machine's PATH whose plugin calls fail.
fn failing_claude(machine: &Machine) {
    claude(
        &machine.tools,
        &Behaviour {
            code: 1,
            ..recording()
        },
        &[],
    );
}

// #911: install goes on past a harness that fails, as uninstall and a start's rewire do, so the harnesses after it are
// still wired.
#[test]
fn install_runs_every_step_past_a_failed_one() {
    let machine = Machine::new(false, false).with_codex();
    machine.write(".codex/hooks.json", CODEX_OWN);
    // Claude Code comes first, and its plugin calls fail.
    failing_claude(&machine);

    let out = machine.run_any("install");
    let text = said(&out);
    assert!(
        !out.status.success(),
        "a failed step fails the install: {text}"
    );
    let (ours, _) = codex_commands(&machine);
    assert!(
        !ours.is_empty(),
        "Codex, after the failed Claude Code, was never wired: {text}"
    );
    assert!(
        text.contains("could not connect Claude Code; run plotkeeper install claude to retry"),
        "{text}"
    );
    assert_eq!(groups(&text), ["One step left: Codex"], "{text}");
}

// Unix only: checks an agy install with the archived app’s legacy setup.
#[cfg(unix)]
#[test]
fn no_line_of_zshrc_but_the_removed_ones_is_kept_in_the_data_folder() {
    const TOKEN: &str = "export OPENAI_API_KEY=sk-planted-token-0123456789";
    let machine = Machine::new(true, true);
    legacy(&machine, FALINKS_LINE);
    let zshrc = machine.home.join(".zshrc");
    let text = fs::read_to_string(&zshrc).unwrap();
    fs::write(&zshrc, format!("{TOKEN}\n{text}")).unwrap();
    let before = files(&machine.home);
    machine.run("install");
    // The copied Rust fakes embed this test's string literals. Check the other files install leaves.
    for (path, bytes) in files(&machine.data()) {
        if path.starts_with("bin/") {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        for line in [TOKEN, "alias g=git", "export EDITOR=vim"] {
            assert!(!text.contains(line), "{path} holds `{line}`:\n{text}");
        }
    }
    machine.run("uninstall");
    assert_eq!(files(&machine.home), before);
}

/// Off macOS the archived app cannot have left a `~/.zshrc` line: install and uninstall neither read nor rewrite the
/// file, and keep no backup of it (#701).
// Unix only: it checks the archived macOS setup was ignored on Linux.
#[cfg(target_os = "linux")]
#[test]
fn off_macos_install_and_uninstall_leave_zshrc_alone_and_back_nothing_up() {
    let machine = Machine::new(true, true);
    legacy(&machine, FALINKS_LINE);
    let zshrc = machine.home.join(".zshrc");
    let before = fs::read(&zshrc).unwrap();
    machine.run("install");
    assert_eq!(fs::read(&zshrc).unwrap(), before);
    // The copied Rust fakes embed this test's string literals. Check the other files install leaves.
    for (path, bytes) in files(&machine.data()) {
        if path.starts_with("bin/") {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        assert!(!path.contains("zshrc"), "a backup of ~/.zshrc: {path}");
        assert!(
            !text.contains("zshrc_edits\":{"),
            "{path} records zshrc edits:\n{text}"
        );
    }
    machine.run("uninstall");
    assert_eq!(fs::read(&zshrc).unwrap(), before);
}

/// A dotfile manager links `~/.zshrc` to its own copy. Install replaces the copy whole, by a rename, so the link stays
/// a link, and a reader that opened the old file still reads all of it: nothing is ever cut short in place.
// Unix only: the archived app only ran on macOS, and the test checks file modes.
#[cfg(target_os = "macos")]
#[test]
fn a_symlinked_zshrc_stays_a_symlink_and_is_replaced_whole() {
    let machine = Machine::new(true, true);
    legacy(&machine, FALINKS_LINE);
    let link = machine.home.join(".zshrc");
    let real = machine.home.join("dotfiles/zshrc");
    fs::create_dir_all(real.parent().unwrap()).unwrap();
    fs::rename(&link, &real).unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let old = fs::read_to_string(&real).unwrap();
    let mut held = fs::File::open(&real).unwrap();

    machine.run("install");

    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_link(&link).unwrap(), real);
    let new = fs::read_to_string(&real).unwrap();
    assert!(!new.contains("checkout/plugin"), "{new}");
    assert!(new.contains("alias g=git\n") && new.contains("export EDITOR=vim\n"));
    let mode = fs::metadata(&real).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "the file keeps its permissions");
    let mut still = String::new();
    held.read_to_string(&mut still).unwrap();
    assert_eq!(still, old, "the old file was written over in place");
    let left: Vec<_> = fs::read_dir(real.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["zshrc"], "a temp file was left behind");

    machine.run("uninstall");
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&real).unwrap(), old);
}

/// A record written before install kept only the removed lines held the whole old `~/.zshrc` in `backups/zshrc` and
/// the text install wrote in `state.json`'s `zshrc`.
// Unix only: only the archived macOS app set up .zshrc.
#[cfg(target_os = "macos")]
#[test]
fn uninstall_from_a_record_with_a_whole_zshrc_backup_puts_it_back_and_deletes_the_backup() {
    let machine = Machine::new(false, false);
    let old = "alias g=git\nexport CLAUDE_CODE_PLUGIN_DIRS=\"/x/plotkeeper/checkout/plugin\"\n";
    let cleaned = "alias g=git\n";
    machine.write(".zshrc", cleaned);
    let record = machine.data().join("install");
    machine.write(
        &format!("{DATA}/install/state.json"),
        &serde_json::json!({
            "claude": false, "agy": false, "zshrc": cleaned, "agy_backups": [], "codex": null, "cursor": null
        })
        .to_string(),
    );
    machine.write(&format!("{DATA}/install/backups/zshrc"), old);
    machine.run("uninstall");
    assert_eq!(
        fs::read_to_string(machine.home.join(".zshrc")).unwrap(),
        old
    );
    assert!(!record.join("backups/zshrc").exists());
}

/// Codex waits for a hook unless it runs in the background (its hook docs, https://learn.chatgpt.com/docs/hooks, read
/// 2026-11-23): the hook never makes the agent wait (the trusted law `hook-never-makes-agent-wait`).
#[test]
fn every_codex_recording_hook_runs_in_the_background() {
    let machine = Machine::new(false, false).with_codex();
    machine.run("install");
    let text = fs::read_to_string(machine.home.join(".codex/hooks.json")).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let handlers: Vec<_> = file["hooks"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|groups| groups.as_array().unwrap())
        .flat_map(|group| group["hooks"].as_array().unwrap())
        .filter(|h| h["command"].as_str().unwrap().contains("plotkeeper-hook"))
        .collect();
    assert_eq!(handlers.len(), 8, "{text}");
    for handler in handlers {
        assert_eq!(handler["async"], true, "{handler}");
    }
}

#[test]
fn install_with_and_without_yes_says_what_leaves_the_machine_and_links_the_privacy_policy() {
    for args in [&["install"][..], &["install", "--yes"][..]] {
        let machine = Machine::new(true, false);
        let out = machine.run_args(args);
        let text = String::from_utf8_lossy(&out.stdout);
        for line in [
            "to the provider behind Claude Code only when you ask",
            "or turn them on for a project",
            "https://plotkeeper.dev/privacy.html",
        ] {
            assert!(text.contains(line), "{args:?}: {line:?} not in:\n{text}");
        }
    }
}

/// A line of Codex's step.
const TRUST: &str = "Session already open: /fork, then /hooks, and trust the same 8.";

/// The headers of what `text`, all a start or an install printed, says of the agents just connected.
fn groups(text: &str) -> Vec<&str> {
    assert!(!text.contains("Trust all"), "{text}");
    text.lines()
        .filter(|line| line.starts_with("Connected: ") || line.starts_with("One step left: "))
        .collect()
}

/// In the question for one agent and for several, so a test can tell a start that asked.
const ASK: &str = "? = what changes";

/// Ctrl+D at the terminal, which closes it. Windows' `start` types it as one more line not understood, then ends.
const CLOSE: &str = "\x04";

#[test]
fn a_first_start_answered_yes_wires_every_harness_found_and_serves() {
    let machine = Machine::new(true, false).with_codex();
    let text = machine.start(&["y"]);
    assert_eq!(text.matches(ASK).count(), 1, "{text}");
    for line in [
        "  1  Claude Code\n  2  Codex\n",
        "  Not found: Antigravity CLI, ",
        "the record stays on this machine",
        "to the provider behind Claude Code only when you ask",
        "https://plotkeeper.dev/privacy.html",
        "plotkeeper uninstall",
    ] {
        assert!(text.contains(line), "{line:?} not in:\n{text}");
    }
    assert!(text.contains("plotkeeper: http"), "{text}");
    assert!(
        machine
            .calls("claude")
            .contains(&"plugin install plotkeeper@plotkeeper".to_owned()),
        "{:?}",
        machine.calls("claude")
    );
    assert!(!codex_commands(&machine).0.is_empty());

    // Both are answered, so the next start asks nothing and runs no harness CLI.
    let calls = machine.calls("claude").len();
    let text = machine.start(&[]);
    assert!(!text.contains(ASK), "{text}");
    assert!(!text.contains("privacy policy"), "{text}");
    assert!(text.contains("plotkeeper: http"), "{text}");
    assert_eq!(machine.calls("claude").len(), calls);
}

#[test]
fn a_yes_past_a_failed_harness_names_it_wires_the_rest_and_serves() {
    let machine = Machine::new(false, false).with_codex();
    failing_claude(&machine);
    let text = machine.start(&["y"]);
    assert!(
        text.contains("plotkeeper: could not connect Claude Code")
            && text.contains("run plotkeeper install claude to retry"),
        "{text}"
    );
    assert_eq!(groups(&text), ["One step left: Codex"], "{text}");
    assert!(!text.contains("connecting stopped"), "{text}");
    assert!(!codex_commands(&machine).0.is_empty(), "{text}");
    assert!(text.contains("plotkeeper: http"), "{text}");
}

#[test]
fn what_changes_is_said_when_asked_and_not_again_after_a_yes() {
    let machine = Machine::new(true, false).with_codex();
    let text = machine.start(&["?", "y"]);
    assert_eq!(text.matches(ASK).count(), 2, "{text}");
    assert_eq!(text.matches("\n\nConnect them?").count(), 2, "{text}");
    for line in [
        "Claude Code: claude plugin install plotkeeper@plotkeeper",
        "Codex: add plotkeeper's hooks to",
        "Antigravity CLI: `agy` not found, skipped",
        &format!("hook binaries: copied into {}", machine.bin()),
        TRUST,
    ] {
        assert_eq!(text.matches(line).count(), 1, "{line:?} in:\n{text}");
    }
    let asked = text.rfind(ASK).unwrap();
    let connecting = text.find("Connecting…\n").unwrap();
    let connected = text.find("Connected: ").unwrap();
    assert!(asked < connecting && connecting < connected, "{text}");
    assert_eq!(
        groups(&text),
        ["Connected: Claude Code", "One step left: Codex"],
        "{text}"
    );
}

#[test]
fn a_first_start_connects_only_the_agents_picked_serves_and_never_asks_about_the_rest() {
    const NOT_UNDERSTOOD: &str = r#"I didn't understand "all but codex". Type numbers or names from the list, Enter for all, or n for none."#;
    let codex_left = "Not connected: Codex. To connect it later: plotkeeper install codex\n";
    let both_left = "Not connected: Claude Code, Codex. To connect them later: plotkeeper install claude codex\n";
    for (answers, claude, left, not_understood) in [
        (&["n"][..], "declined", both_left, 0),
        (&["1"], "wired", codex_left, 0),
        (&["all but codex", "1"], "wired", codex_left, 1),
        (
            &["all but codex", "all but codex", "n"],
            "declined",
            both_left,
            2,
        ),
    ] {
        let machine = Machine::new(true, false).with_codex();
        let text = machine.start(answers);
        assert_eq!(text.matches(ASK).count(), 1, "{answers:?}: {text}");
        assert_eq!(
            text.matches(NOT_UNDERSTOOD).count(),
            not_understood,
            "{text}"
        );
        assert!(text.contains(left), "{answers:?}: {text}");
        assert!(text.contains("plotkeeper: http"), "{text}");
        let picked = claude == "wired";
        assert_eq!(text.contains("Connecting…"), picked, "{text}");
        assert_eq!(groups(&text).len(), usize::from(picked), "{text}");
        assert_eq!(record(&machine)["harnesses"]["claude"]["answer"], claude);
        assert_eq!(record(&machine)["harnesses"]["codex"]["answer"], "declined");
        let calls = machine.calls("claude");
        assert_eq!(!calls.is_empty(), picked, "{answers:?}: {calls:?}");
        assert!(!machine.home.join(".codex/hooks.json").exists());

        // Answer an unexpected question so a regression fails at the assertion.
        let text = machine.start(&["n"]);
        assert!(!text.contains(ASK), "{answers:?}: {text}");
        assert!(text.contains("plotkeeper: http"), "{text}");
        assert_eq!(machine.calls("claude"), calls, "{answers:?}");
    }
}

#[test]
fn a_harness_found_after_the_first_start_is_asked_about_alone() {
    let machine = Machine::new(true, false);
    machine.start(&["y"]);
    let calls = machine.calls("claude").len();
    let machine = machine.with_codex();

    let text = machine.start(&["y"]);
    assert_eq!(text.matches(ASK).count(), 1, "{text}");
    assert!(text.contains("\n\n  1  Codex\n\nConnect it?"), "{text}");
    assert_eq!(
        machine.calls("claude").len(),
        calls,
        "Claude Code is not wired again"
    );
    assert!(!codex_commands(&machine).0.is_empty());
}

#[test]
fn a_start_with_no_terminal_or_one_closed_before_an_answer_wires_and_stores_nothing() {
    let machine = Machine::new(true, false).with_codex();
    let without = machine.start_without_terminal();
    assert!(!without.contains(ASK), "{without}");
    for text in [
        without,
        machine.start(&[CLOSE]),
        machine.start(&["all but codex", CLOSE]),
    ] {
        assert!(text.contains("plotkeeper install --yes"), "{text}");
        assert!(text.contains("plotkeeper: http"), "{text}");
        assert!(machine.calls("claude").is_empty());
        assert!(!machine.home.join(".codex/hooks.json").exists());
    }

    // No answer was stored, so a start in a terminal asks.
    let text = machine.start(&["n"]);
    assert!(text.contains(ASK), "{text}");
}

#[test]
fn install_yes_wires_without_a_question_and_after_uninstall_a_start_asks_again() {
    let machine = Machine::new(true, false).with_codex();
    let out = machine.run_args(&["install", "--yes"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.contains(ASK), "{text}");
    assert!(
        machine
            .calls("claude")
            .contains(&"plugin install plotkeeper@plotkeeper".to_owned())
    );
    assert!(!machine.start(&[]).contains(ASK));

    machine.run("uninstall");
    let text = machine.start(&["n"]);
    assert!(text.contains(ASK), "{text}");
    assert!(text.contains("  1  Claude Code\n  2  Codex\n"), "{text}");
}

#[test]
fn uninstall_says_what_it_keeps_and_how_to_remove_the_rest() {
    let machine = Machine::new(true, false);
    machine.run("install");
    machine.write(&format!("{DATA}/events.jsonl"), "{}\n");
    let out = machine.run("uninstall");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("your recorded history stays in")
            && text.contains(&machine.data().display().to_string())
            && text.contains("npm uninstall -g plotkeeper"),
        "{text}"
    );

    // With nothing recorded, the data folder goes too, and nothing stays to be said.
    let machine = Machine::new(true, false);
    machine.run("install");
    let out = machine.run("uninstall");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.contains("recorded history"), "{text}");
    assert!(text.contains("npm uninstall -g plotkeeper"), "{text}");
}

/// All a finished `plotkeeper` printed.
fn said(out: &Output) -> String {
    let (stdout, stderr) = (&out.stdout, &out.stderr);
    String::from_utf8_lossy(stdout).into_owned() + &String::from_utf8_lossy(stderr)
}

/// The files outside the data folder, which a start's server writes in.
fn outside(files: BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    files
        .into_iter()
        .filter(|(p, _)| !p.starts_with(&format!("{DATA}/")))
        .collect()
}

#[test]
fn a_declined_harness_is_wired_by_name_alone_and_the_round_trip_stays_byte_identical() {
    let skipped = "Codex: skipped, as you said no; to connect it: plotkeeper install codex";
    let machine = Machine::new(true, false).with_codex();
    machine.write(".codex/hooks.json", CODEX_OWN);
    machine.start(&["n"]);
    let before = files(&machine.home);
    // As a sign that nothing is copied again.
    fs::remove_dir_all(machine.bin()).unwrap();
    for args in [&["install"][..], &["install", "--yes"]] {
        let text = said(&machine.run_args(args));
        assert!(text.contains("Nothing was changed."), "{args:?}: {text}");
        assert!(!text.contains("Connecting…"), "{args:?}: {text}");
        assert!(!Path::new(&machine.bin()).exists(), "{args:?}: {text}");
        assert!(text.contains(skipped), "{args:?}: {text}");
        assert!(text.contains("Claude Code: skipped, "), "{args:?}: {text}");
        assert_eq!(groups(&text), [""; 0], "{args:?}: {text}");
        assert!(codex_commands(&machine).0.is_empty(), "{args:?}: {text}");
        assert!(machine.calls("claude").is_empty(), "{args:?}: {text}");
    }
    let text = said(&machine.run_args(&["install", "codex"]));
    assert_eq!(groups(&text), ["One step left: Codex"], "{text}");
    assert!(!codex_commands(&machine).0.is_empty(), "{text}");
    machine.run("uninstall");
    assert_eq!(outside(files(&machine.home)), outside(before));
    // Uninstall forgot the answers too, so a start asks again.
    assert!(machine.start(&["n"]).contains(ASK));
}

#[test]
fn install_in_a_terminal_marks_each_agent_only_adds_and_keeps_a_decline() {
    const RENEWED: &str = "Renewed: Claude Code\n";
    const CODEX_DECLINED: &str =
        "Codex: skipped, as you said no; to connect it: plotkeeper install codex\n";
    const COPILOT_LEFT: &str =
        "Not connected: Copilot. To connect it later: plotkeeper install copilot\n";
    // Claude Code is connected, Codex declined and Copilot was never asked about: each answer, what it says, and the
    // answers kept for Codex and Copilot.
    for (answers, says, codex, copilot) in [
        (
            &[""][..],
            &[RENEWED, "One step left: Copilot\n", CODEX_DECLINED][..],
            Some("declined"),
            Some("wired"),
        ),
        (
            &["all but codex", "codex"],
            &["One step left: Codex\n", COPILOT_LEFT],
            Some("wired"),
            Some("declined"),
        ),
        (
            &["1 2"],
            &[RENEWED, "One step left: Codex\n", COPILOT_LEFT],
            Some("wired"),
            Some("declined"),
        ),
        (
            &["n"],
            &[CODEX_DECLINED, COPILOT_LEFT],
            Some("declined"),
            Some("declined"),
        ),
        (
            &["all but codex", CLOSE],
            &["no answer, so nothing was changed"],
            Some("declined"),
            None,
        ),
    ] {
        let machine = Machine::new(true, false).with_codex();
        machine.start(&["claude"]);
        let machine = machine.with_copilot();
        let (before, calls) = (record(&machine), machine.calls("claude").len());

        let text = machine.install_asked(answers);

        assert_eq!(text.matches(ASK).count(), 1, "{answers:?}: {text}");
        let list = "\n  1  Claude Code  connected\n  2  Codex        not connected, you said no\n  3  Copilot\n";
        assert!(text.contains(list), "{answers:?}: {text}");
        for line in says {
            assert!(text.contains(line), "{answers:?}: {line:?} not in:\n{text}");
        }
        assert_eq!(
            text.contains("Renewed: "),
            says.contains(&RENEWED),
            "{text}"
        );
        assert_eq!(
            text.contains(CODEX_DECLINED),
            says.contains(&CODEX_DECLINED),
            "{text}"
        );
        let after = record(&machine);
        let answer = |id: &str| after["harnesses"][id]["answer"].as_str();
        assert_eq!(answer("claude"), Some("wired"), "{answers:?}: {text}");
        assert_eq!(answer("codex"), codex, "{answers:?}: {text}");
        assert_eq!(answer("copilot"), copilot, "{answers:?}: {text}");
        let hooks = machine.home.join(".codex/hooks.json");
        assert_eq!(hooks.exists(), codex == Some("wired"), "{answers:?}");
        let renewed = machine.calls("claude").len() > calls;
        assert_eq!(renewed, says.contains(&RENEWED), "{answers:?}: {text}");
        if copilot.is_none() {
            assert_eq!(after, before, "{answers:?}: {text}");
        }
    }

    // With no agent to ask about, there is no question.
    let text = Machine::new(false, false).install_asked(&[]);
    assert!(!text.contains(ASK), "{text}");
    assert!(text.contains("Claude Code: `claude"), "{text}");
}

#[test]
fn install_takes_every_name_of_an_agent_and_connects_only_those_named() {
    use Harness::{Agy, Claude, Codex, Qwen};
    for (args, named) in [
        (&["codex"][..], &[Codex][..]),
        (&["Codex"], &[Codex]),
        (&["codex", "codex"], &[Codex]),
        (&["claude"], &[Claude]),
        (&["claude code"], &[Claude]),
        (&["claude", "code"], &[Claude]),
        (&["Claude", "Code", "codex"], &[Claude, Codex]),
        (&["antigravity", "claude"], &[Claude, Agy]),
        (&["antigravity", "cli"], &[Agy]),
        (&["antigravity cli"], &[Agy]),
        (&["agy", "qwen", "code"], &[Agy, Qwen]),
        (&["qwen"], &[Qwen]),
    ] {
        assert_eq!(parse_names(args).as_deref(), Ok(named), "{args:?}");
    }

    let machine = Machine::new(true, true).with_codex().with_qwen();
    let text = said(&machine.run_args(&["install", "Claude", "Code", "--yes", "codex"]));
    let record = record(&machine);
    let wired: Vec<_> = record["harnesses"].as_object().unwrap().iter().collect();
    assert!(
        wired.iter().all(|(_, r)| r["answer"] == "wired"),
        "{record}"
    );
    let wired: Vec<_> = wired.into_iter().map(|(id, _)| id).collect();
    assert_eq!(wired, ["claude", "codex"], "{text}");
}

#[test]
fn install_by_name_leaves_the_rest_of_the_record_as_it_was() {
    let machine = Machine::new(true, false).with_codex().with_copilot();
    machine.start(&["claude"]);
    let mut before = record(&machine);
    machine.run_args(&["install", "codex"]);
    let mut after = record(&machine);
    assert_eq!(after["harnesses"]["codex"]["answer"], "wired");
    assert_eq!(after["harnesses"]["copilot"]["answer"], "declined");
    for record in [&mut before, &mut after] {
        record["codex"].take();
        record["harnesses"]["codex"].take();
    }
    assert_eq!(after, before);

    // One that fails names the command that retries it, and touches no other answer. It was connected, so only its
    // fingerprint goes, for the next start to renew it.
    failing_claude(&machine);
    let mut before = record(&machine);
    let claude = before["harnesses"]["claude"].as_object_mut().unwrap();
    assert!(claude.remove("fingerprint").is_some());
    let out = machine.run_with(&["install", "claude"]);
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(
        text.contains("could not connect Claude Code; run plotkeeper install claude to retry"),
        "{text}"
    );
    assert_eq!(record(&machine), before);
}

#[test]
fn uninstall_by_name_disconnects_that_agent_alone_and_declines_it() {
    let machine = Machine::new(true, false).with_codex();
    machine.write(".codex/hooks.json", CODEX_OWN);
    let before = files(&machine.home);
    machine.run("install");
    machine.write(&format!("{DATA}/events.jsonl"), "{}\n");
    let (mut connected, calls) = (files(&machine.home), machine.calls("claude"));
    let claude = record(&machine)["harnesses"]["claude"].take();

    let text = said(&machine.run_args(&["uninstall", "Codex"]));

    assert!(
        text.contains("Disconnected: Codex. A session that is open now may still be recorded until it ends. To connect it again: plotkeeper install codex\n"),
        "{text}"
    );
    assert!(!text.contains("removed "), "{text}");
    // Codex's file is the user's again; every other file but the record is as it was.
    connected.insert(".codex/hooks.json".into(), CODEX_OWN.into());
    let state = format!("{DATA}/install/state.json");
    let mut now = files(&machine.home);
    assert_ne!(now.remove(&state), connected.remove(&state));
    assert_eq!(now, connected);
    let answers = serde_json::json!({ "claude": claude, "codex": { "answer": "declined" } });
    assert_eq!(record(&machine)["harnesses"], answers);
    assert_eq!(machine.calls("claude"), calls);

    // Again, it is not connected, which is said and is no error. An agent never asked about stays so.
    let kept = files(&machine.home);
    for (name, says) in [
        ("codex", "Codex: not connected"),
        ("cline", "Cline: not connected"),
    ] {
        let text = said(&machine.run_args(&["uninstall", name]));
        assert!(
            text.contains(says) && !text.contains("Disconnected"),
            "{text}"
        );
        assert_eq!(files(&machine.home), kept, "{text}");
    }

    let text = machine.start(&["y"]);
    assert!(!text.contains(ASK), "{text}");
    assert_eq!(
        fs::read_to_string(machine.home.join(".codex/hooks.json")).unwrap(),
        CODEX_OWN
    );

    machine.run_args(&["install", "codex"]);
    assert!(!codex_commands(&machine).0.is_empty());
    machine.run("uninstall");
    assert_eq!(outside(files(&machine.home)), outside(before));

    // With no record there is nothing to disconnect, and none is made.
    let machine = Machine::new(false, false).with_codex();
    let text = said(&machine.run_args(&["uninstall", "codex"]));
    assert!(text.contains("Codex: not connected"), "{text}");
    assert!(files(&machine.home).is_empty(), "{text}");
}

/// Where install keeps the user's own agy plugin of plotkeeper's name.
fn agy_backup(machine: &Machine) -> PathBuf {
    // A part at a time, as its path is compared with the one agy is given.
    ["install", "backups", "agy", "plotkeeper"]
        .iter()
        .fold(machine.data(), |path, part| path.join(part))
}

#[test]
fn an_uninstall_by_name_that_fails_is_said_and_can_be_run_again() {
    const NO_NETWORK: &str = "no network";
    // Each agent with the step of its own command that fails and its error, which may say that something else is missing.
    for (id, label, words, error) in [
        (
            "claude",
            "Claude Code",
            &["uninstall", "plotkeeper@plotkeeper"][..],
            "Plugin \"other@plotkeeper\" not found in installed plugins",
        ),
        (
            "claude",
            "Claude Code",
            &["marketplace", "remove", "plotkeeper"],
            "Marketplace 'other' not found",
        ),
        (
            "agy",
            "Antigravity CLI",
            &["uninstall", "plotkeeper"],
            NO_NETWORK,
        ),
        // plotkeeper's goes, and the user's own does not come back.
        ("agy", "Antigravity CLI", &["put back"], NO_NETWORK),
        (
            "copilot",
            "Copilot",
            &["uninstall", "plotkeeper"],
            "node@22 is not installed",
        ),
        (
            "qwen",
            "Qwen Code",
            &["uninstall", "plotkeeper"],
            "Extension not found in the registry",
        ),
        ("cline", "Cline", &["uninstall", "plotkeeper"], NO_NETWORK),
        ("codex", "Codex", &[], NO_NETWORK),
    ] {
        let machine = Machine::new(true, true)
            .with_codex()
            .with_copilot()
            .with_qwen()
            .with_cline();
        // Where agy keeps a plugin; the stand-in copies nothing there.
        machine.write(".gemini/config/plugins/plotkeeper/plugin.json", "{}");
        let before = files(&machine.home);
        machine.run("install");
        let others = |machine: &Machine| {
            let mut answers = record(machine)["harnesses"].take();
            answers.as_object_mut().unwrap().remove(id);
            answers
        };
        let answers = others(&machine);
        let hooks = machine.home.join(".codex/hooks.json");
        let ours = fs::read(&hooks).unwrap();
        if id == "codex" {
            fs::write(&hooks, "{").unwrap();
        } else {
            let backup = agy_backup(&machine);
            let words = match words {
                ["put back"] => &["install", backup.to_str().unwrap()],
                words => words,
            };
            let fails = Behaviour {
                code: 1,
                stderr: error.into(),
                ..recording()
            };
            fake_by_args(&machine.tools, id, &recording(), &[(words, fails)]);
        }

        let out = machine.run_with(&["uninstall", id]);

        let text = said(&out);
        assert_eq!(out.status.code(), Some(1), "{id}: {text}");
        assert!(text.contains("  failed: "), "{id}: {text}");
        let retry = format!("could not disconnect {label}; run plotkeeper uninstall {id} to retry");
        assert!(text.contains(&retry), "{id}: {text}");
        assert!(!text.contains("Disconnected"), "{id}: {text}");
        assert_eq!(others(&machine), answers, "{id}: {text}");
        // A start neither connects it again nor asks about it.
        let calls = machine.calls(id);
        set_fingerprint(&machine, id, Some("older"));
        let text = machine.start(&["y"]);
        assert!(!text.contains(ASK) && !text.contains(label), "{id}: {text}");
        assert_eq!(machine.calls(id), calls, "{id}: {text}");

        if id == "codex" {
            fs::write(&hooks, ours).unwrap();
        } else {
            fake(&machine.tools, id, &recording());
        }
        let text = said(&machine.run_args(&["uninstall", id]));
        assert!(
            text.contains(&format!("Disconnected: {label}. ")),
            "{id}: {text}"
        );
        let text = said(&machine.run_args(&["uninstall", id]));
        assert!(
            text.contains(&format!("{label}: not connected")),
            "{id}: {text}"
        );
        machine.run("uninstall");
        assert_eq!(outside(files(&machine.home)), outside(before), "{id}");
    }
}

#[test]
fn after_an_install_that_failed_an_uninstall_by_name_is_not_stuck_on_what_is_not_there() {
    let does = |code| Behaviour {
        code,
        ..recording()
    };
    const CLAUDE_PLUGIN: &[&str] = &["uninstall", "plotkeeper@plotkeeper"];
    const REMOVE: &[&str] = &["remove", "plotkeeper"];
    const PLUGIN: &[&str] = &["uninstall", "plotkeeper"];
    // Whether it was connected before, the calls that work while the install fails, and those that work after it.
    for (id, connected, works, works_after) in [
        ("claude", false, &[][..], &[][..]),
        // The marketplace goes in and the plugin does not, so only the marketplace is there to remove.
        ("claude", false, &[&["plugins/claude"][..]], &[REMOVE]),
        ("claude", true, &[CLAUDE_PLUGIN, REMOVE], &[]),
        // The plugin goes and the marketplace does not.
        ("claude", true, &[CLAUDE_PLUGIN], &[REMOVE]),
        ("agy", false, &[], &[]),
        ("agy", true, &[PLUGIN], &[]),
        ("copilot", false, &[], &[]),
        ("copilot", true, &[PLUGIN], &[]),
        ("qwen", true, &[PLUGIN], &[]),
        ("cline", true, &[PLUGIN], &[]),
    ] {
        let machine = Machine::new(true, true)
            .with_copilot()
            .with_qwen()
            .with_cline();
        let before = files(&machine.home);
        if connected {
            machine.run_args(&["install", id]);
        }
        let marketplace = machine.data().join("plugins").join("claude");
        let marketplace = [marketplace.to_str().unwrap()];
        let only = |works: &[&[&str]]| {
            let works: Vec<_> = works
                .iter()
                .map(|words| match words {
                    ["plugins/claude"] => (&marketplace[..], does(0)),
                    words => (*words, does(0)),
                })
                .collect();
            match id {
                "claude" => claude(&machine.tools, &does(1), &works),
                _ => drop(fake_by_args(&machine.tools, id, &does(1), &works)),
            }
        };
        only(works);
        let out = machine.run_with(&["install", id]);
        assert!(
            !out.status.success(),
            "{id}, connected {connected}: {out:?}"
        );
        only(works_after);
        let text = said(&machine.run_args(&["uninstall", id]));
        assert_eq!(
            text.contains("Disconnected"),
            connected || !works.is_empty() || id == "agy",
            "{id}: {text}"
        );
        machine.run("uninstall");
        assert_eq!(files(&machine.home), before, "{id}, connected {connected}");
    }
}

/// The user's own agy plugin of plotkeeper's name, which install moves aside.
#[test]
fn an_agy_plugin_moved_aside_comes_back_once_and_as_it_was_last() {
    let machine = Machine::new(false, true);
    let own = ".gemini/config/plugins/plotkeeper";
    machine.write(&format!("{own}/plugin.json"), "{}");
    machine.write(&format!("{own}/old.json"), "{}");
    let backup = agy_backup(&machine);
    let put_back = |machine: &Machine| {
        let install = format!("plugin install {}", backup.display());
        machine
            .calls("agy")
            .iter()
            .filter(|c| **c == install)
            .count()
    };
    machine.run_args(&["install", "agy"]);
    let fails = Behaviour {
        code: 1,
        ..recording()
    };
    fake_by_args(
        &machine.tools,
        "agy",
        &recording(),
        &[(&["uninstall", "plotkeeper"], fails)],
    );
    assert!(!machine.run_with(&["uninstall", "agy"]).status.success());
    // plotkeeper's own is still there: the retry would take the user's out in its place.
    assert_eq!(put_back(&machine), 0);
    fake(&machine.tools, "agy", &recording());
    machine.run_args(&["uninstall", "agy"]);
    assert_eq!(put_back(&machine), 1);

    fs::remove_file(machine.home.join(own).join("old.json")).unwrap();
    machine.run_args(&["install", "agy"]);
    let kept: Vec<_> = files(&backup).into_keys().collect();
    assert_eq!(kept, ["plugin.json"]);
}

#[test]
fn a_name_that_is_unknown_or_not_found_changes_nothing_and_is_all_that_is_said() {
    let names = "claude, agy, codex, cursor, copilot, qwen, opencode, cline";
    for (args, unknown) in [
        (&["codx"][..], "codx"),
        (&["code"], "code"),
        (&["claude", "cli"], "cli"),
        (&["claude,codex"], "claude,codex"),
        (&["--force"], "--force"),
        // As a script's unset variable leaves it.
        (&[""], ""),
        (&["codex", ""], ""),
    ] {
        let why = parse_names(args).unwrap_err();
        assert!(
            why.contains(&format!("unknown agent {unknown:?}")) && why.contains(names),
            "{args:?}: {why}"
        );
    }

    for (args, why) in [
        (&["install", "claude", "codx"][..], "unknown agent \"codx\""),
        // `install` takes `--yes` out of its arguments, and nothing else.
        (&["install", "--force"], "unknown agent \"--force\""),
        (&["install", ""], "unknown agent \"\""),
        // `--yes` is install's alone.
        (&["uninstall", "--yes"], "unknown agent \"--yes\""),
        (&["uninstall", "codex", ""], "unknown agent \"\""),
        (
            &["install", "--yes", "claude", "opencode"],
            "OpenCode: `opencode` not found",
        ),
    ] {
        let machine = Machine::new(true, false).with_codex();
        machine.start(&["codex"]);
        let before = files(&machine.home);
        let out = machine.run_with(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
        assert!(out.stdout.is_empty(), "{args:?}: {out:?}");
        let text = said(&out);
        assert_eq!(text.lines().count(), 1, "{args:?}: {text}");
        assert!(
            text.contains(why) && text.contains(names),
            "{args:?}: {text}"
        );
        assert_eq!(files(&machine.home), before, "{args:?}");
        assert!(machine.calls("claude").is_empty(), "{args:?}");
    }
}

// Unix only: it needs a terminal on the second process while the first process holds the lock.
#[cfg(unix)]
#[test]
fn a_second_start_never_asks() {
    let machine = Machine::new(true, false);
    let mut first = machine
        .command()
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let mut lines = std::io::BufReader::new(first.stdout.take().unwrap());
    while !line.starts_with("plotkeeper: http") {
        line.clear();
        assert_ne!(
            std::io::BufRead::read_line(&mut lines, &mut line).unwrap(),
            0,
            "the first start printed no address"
        );
    }

    let text = machine.start(&["y"]);
    // The child may have exited already.
    first.kill().ok();
    // Only reaps the child; its exit status is not used.
    first.wait().ok();
    assert!(text.contains(line.trim()), "{text}");
    assert!(!text.contains(ASK), "{text}");
    assert!(machine.calls("claude").is_empty());
}

/// Leaves `rel`, the hook file whose record is `key` in install's `state.json`, as an install from an older template
/// would have: each of plotkeeper's commands with other args, and one more event plotkeeper no longer hooks, `extra`,
/// with the record saying install wrote that text (#435).
fn as_an_older_template_left_it(machine: &Machine, rel: &str, key: &str, extra: &str) {
    fn older(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(o) => {
                if let Some(serde_json::Value::String(c)) = o.get_mut("command")
                    && c.contains("plotkeeper-hook")
                {
                    c.push_str(" --old");
                }
                o.values_mut().for_each(older);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(older),
            _ => {}
        }
    }
    let path = machine.home.join(rel);
    let mut file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let events = file["hooks"].as_object_mut().unwrap();
    let mut gone = events
        .values()
        .flat_map(|entries| entries.as_array().unwrap())
        .find(|entry| entry.to_string().contains("plotkeeper-hook"))
        .unwrap()
        .clone();
    older(&mut gone);
    for entries in events.values_mut() {
        older(entries);
    }
    events.insert(extra.to_owned(), serde_json::json!([gone]));
    let text = serde_json::to_string_pretty(&file).unwrap() + "\n";
    fs::write(&path, &text).unwrap();
    let state = machine.data().join("install/state.json");
    let mut record: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&state).unwrap()).unwrap();
    record[key]["written"] = serde_json::Value::String(text);
    fs::write(&state, record.to_string()).unwrap();
}

#[test]
fn a_reinstall_after_a_template_change_leaves_only_the_new_entries_beside_the_users_own() {
    let machine = Machine::new(false, false).with_codex().with_cursor();
    machine.write(".codex/hooks.json", CODEX_OWN);
    machine.write(".cursor/hooks.json", CURSOR_OWN);
    machine.run("install");
    let codex_new = codex_commands(&machine);
    let cursor_new = cursor_commands(&machine);
    as_an_older_template_left_it(&machine, ".codex/hooks.json", "codex", "Notification");
    as_an_older_template_left_it(&machine, ".cursor/hooks.json", "cursor", "afterFileEdit");

    machine.run("install");

    assert_eq!(codex_commands(&machine), codex_new);
    assert_eq!(cursor_commands(&machine), cursor_new);
}

#[test]
fn install_then_a_reinstall_after_a_template_change_then_uninstall_leaves_the_hook_files_byte_identical()
 {
    let machine = Machine::new(false, false).with_codex().with_cursor();
    machine.write(".codex/hooks.json", CODEX_OWN);
    machine.write(".cursor/hooks.json", CURSOR_OWN);
    let before = files(&machine.home);
    machine.run("install");
    as_an_older_template_left_it(&machine, ".codex/hooks.json", "codex", "Notification");
    as_an_older_template_left_it(&machine, ".cursor/hooks.json", "cursor", "afterFileEdit");
    machine.run("install");
    machine.run("uninstall");
    assert_eq!(files(&machine.home), before);
}

/// Install's record.
fn record(machine: &Machine) -> serde_json::Value {
    let state = machine.data().join("install/state.json");
    serde_json::from_str(&fs::read_to_string(state).unwrap()).unwrap()
}

/// Sets `field` of install's record of `harness` to `value`, or takes it out with `None`, as a record from another build
/// would have it.
fn set_field(machine: &Machine, harness: &str, field: &str, value: Option<serde_json::Value>) {
    let mut record = record(machine);
    let entry = record["harnesses"][harness].as_object_mut().unwrap();
    match value {
        Some(v) => entry.insert(field.into(), v),
        None => entry.remove(field),
    };
    fs::write(
        machine.data().join("install/state.json"),
        record.to_string(),
    )
    .unwrap();
}

fn set_fingerprint(machine: &Machine, harness: &str, value: Option<&str>) {
    set_field(machine, harness, "fingerprint", value.map(Into::into));
}

/// Since when install's record says `harness` is connected, in Unix ms.
fn connected_at(machine: &Machine, harness: &str) -> Option<u64> {
    record(machine)["harnesses"][harness]["connected_at"].as_u64()
}

#[test]
fn since_when_an_agent_is_connected_is_kept_by_a_rewire_except_codexs() {
    let machine = Machine::new(true, false).with_codex().with_copilot();
    let begun = now_ms();
    machine.start(&["y"]);
    for harness in ["claude", "codex", "copilot"] {
        let at = connected_at(&machine, harness).unwrap();
        assert!((begun..=now_ms()).contains(&at), "{harness}: {at}");
    }

    // Connected again with the same hooks, by the verb: nothing is new, and nothing is said of a next step.
    for harness in ["claude", "codex", "copilot"] {
        set_field(&machine, harness, "connected_at", Some(1000.into()));
    }
    let out = machine.run("install");
    assert_eq!(groups(&String::from_utf8_lossy(&out.stdout)), [""; 0]);
    for harness in ["claude", "codex", "copilot"] {
        assert_eq!(connected_at(&machine, harness), Some(1000), "{harness}");
    }

    // Other hooks: Codex skips its own until they are trusted, so it waits again. Copilot's record is from before.
    for harness in ["claude", "codex", "copilot"] {
        set_fingerprint(&machine, harness, Some("older"));
    }
    set_field(&machine, "copilot", "connected_at", None);
    let begun = now_ms();
    let text = machine.start(&[]);
    assert!(text.contains("renewed Claude Code"), "{text}");
    assert!(text.contains("renewed Copilot"), "{text}");
    assert_eq!(connected_at(&machine, "claude"), Some(1000));
    assert_eq!(connected_at(&machine, "copilot"), None);
    assert!(
        connected_at(&machine, "codex").unwrap() >= begun,
        "Codex waits again"
    );

    // The verb says Codex's step too when it is what brings the changed hooks.
    set_fingerprint(&machine, "codex", Some("older"));
    let out = machine.run("install");
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(groups(&text), ["One step left: Codex"], "{text}");
    assert_eq!(connected_at(&machine, "claude"), Some(1000));
}

#[test]
fn a_start_rewires_only_the_wired_harnesses_whose_rendered_entries_changed() {
    let machine = Machine::new(true, false)
        .with_codex()
        .with_cursor()
        .with_copilot();
    machine.write(".codex/hooks.json", CODEX_OWN);
    machine.write(".cursor/hooks.json", CURSOR_OWN);
    machine.start(&["y"]);
    let codex_new = codex_commands(&machine);
    let cursor_new = cursor_commands(&machine);
    let claude_calls = machine.calls("claude").len();
    // An older build rendered other entries for Codex and Cursor, and wired them.
    as_an_older_template_left_it(&machine, ".codex/hooks.json", "codex", "Notification");
    as_an_older_template_left_it(&machine, ".cursor/hooks.json", "cursor", "afterFileEdit");
    set_fingerprint(&machine, "codex", Some("older"));
    set_fingerprint(&machine, "cursor", Some("older"));
    // Copilot's plugin, as a build before its `notification` entry (#862) rendered it.
    set_fingerprint(&machine, "copilot", Some("older"));
    let copilot_calls = machine.calls("copilot").len();

    let text = machine.start(&[]);

    assert!(!text.contains(ASK), "{text}");
    assert!(text.contains("plotkeeper: renewed Copilot"), "{text}");
    assert!(machine.calls("copilot").len() > copilot_calls);
    assert!(text.contains("plotkeeper: renewed Codex"), "{text}");
    assert!(text.contains("plotkeeper: renewed Cursor"), "{text}");
    assert!(text.contains(TRUST), "{text}");
    assert!(!text.contains("renewed Claude Code"), "{text}");
    assert_eq!(machine.calls("claude").len(), claude_calls);
    assert_eq!(codex_commands(&machine), codex_new);
    assert_eq!(cursor_commands(&machine), cursor_new);

    // Rewired, they hold this build's fingerprints: the next start rewires nothing.
    let text = machine.start(&[]);
    assert!(!text.contains("renewed"), "{text}");
}

const TOOLS: [&str; 6] = ["claude", "agy", "codex", "copilot", "qwen", "cline"];

#[test]
fn a_start_with_nothing_changed_runs_no_harness_cli() {
    let machine = Machine::new(true, true)
        .with_codex()
        .with_cursor()
        .with_copilot()
        .with_qwen()
        .with_cline();
    machine.start(&["y"]);
    let calls: Vec<_> = TOOLS.iter().map(|t| machine.calls(t)).collect();
    assert!(!calls[0].is_empty(), "the first start wired Claude Code");

    let text = machine.start(&[]);

    assert!(!text.contains(ASK), "{text}");
    assert!(!text.contains("renewed"), "{text}");
    assert_eq!(
        TOOLS.iter().map(|t| machine.calls(t)).collect::<Vec<_>>(),
        calls
    );
}

#[test]
fn a_record_without_fingerprints_is_rewired_once_without_asking() {
    let machine = Machine::new(true, false).with_codex();
    machine.start(&["y"]);
    // As a build before #438 left it: answers, no fingerprints and no times.
    for id in ["claude", "codex"] {
        set_fingerprint(&machine, id, None);
        set_field(&machine, id, "connected_at", None);
    }
    let calls = machine.calls("claude").len();

    let text = machine.start(&[]);
    assert!(!text.contains(ASK), "{text}");
    assert!(text.contains("plotkeeper: renewed Claude Code"), "{text}");
    assert!(text.contains("plotkeeper: renewed Codex"), "{text}");
    assert!(machine.calls("claude").len() > calls);
    // Its hooks may be others now.
    assert!(text.contains(TRUST), "{text}");
    assert!(connected_at(&machine, "codex").is_some());

    let calls = machine.calls("claude").len();
    let text = machine.start(&[]);
    assert!(!text.contains("renewed"), "{text}");
    assert_eq!(machine.calls("claude").len(), calls);
}

#[test]
fn a_declined_harness_whose_entries_changed_is_not_rewired() {
    let machine = Machine::new(true, false).with_codex();
    machine.start(&["n"]);
    set_fingerprint(&machine, "claude", Some("older"));
    set_fingerprint(&machine, "codex", Some("older"));

    let text = machine.start(&[]);

    assert!(!text.contains("renewed"), "{text}");
    assert!(machine.calls("claude").is_empty());
    assert!(!machine.home.join(".codex/hooks.json").exists());
}

#[test]
fn install_then_a_rewire_on_start_then_uninstall_leaves_every_file_outside_the_data_folder_byte_identical()
 {
    let machine = Machine::new(true, false).with_codex().with_cursor();
    machine.write(".codex/hooks.json", CODEX_OWN);
    machine.write(".cursor/hooks.json", CURSOR_OWN);
    let before = files(&machine.home);
    machine.run("install");
    as_an_older_template_left_it(&machine, ".codex/hooks.json", "codex", "Notification");
    as_an_older_template_left_it(&machine, ".cursor/hooks.json", "cursor", "afterFileEdit");
    set_fingerprint(&machine, "codex", Some("older"));
    set_fingerprint(&machine, "cursor", Some("older"));
    assert!(machine.start(&[]).contains("renewed Codex"));
    machine.run("uninstall");
    assert_eq!(outside(files(&machine.home)), outside(before));
}

/// Asks the server at `url` (the address a start printed, with its token) whether any harness is wired (#437) and what
/// each connected one needs next (#1549), as the page does.
fn wired(url: &str) -> serde_json::Value {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, query) = rest.split_once("/?token=").unwrap();
    let port = host.split_once(':').unwrap().1;
    let mut stream = std::net::TcpStream::connect(host).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "POST /api/wired HTTP/1.1\r\nHost: {host}\r\nCookie: plotkeeper-{port}={query}\r\nConnection: close\r\nContent-Length: 2\r\n\r\n{{}}"
    )
    .unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    assert!(head.starts_with("HTTP/1.1 200"), "{raw}");
    let reply: serde_json::Value =
        serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {raw}"));
    assert!(reply["blocked"].is_null(), "{raw}");
    assert!(!raw.contains("Trust all"), "{raw}");
    reply
}

#[test]
fn the_server_says_nothing_is_wired_after_a_declined_start_and_wired_after_install() {
    let machine = Machine::new(true, false).with_codex();
    machine.start(&["n"]);
    let mut server = machine
        .command()
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let mut lines = std::io::BufReader::new(server.stdout.take().unwrap());
    while !line.starts_with("plotkeeper: http") {
        line.clear();
        assert_ne!(
            std::io::BufRead::read_line(&mut lines, &mut line).unwrap(),
            0,
            "the start printed no address"
        );
    }
    let url = line.trim().strip_prefix("plotkeeper: ").unwrap().to_owned();
    let before = wired(&url);
    machine.run_args(&["install", "claude", "codex"]);
    let after = wired(&url);
    // Connected before #1549: no time, so the page is not told of it.
    set_field(&machine, "claude", "connected_at", None);
    let without_a_time = wired(&url);
    // The child may have exited already.
    server.kill().ok();
    // Only reaps the child; its exit status is not used.
    server.wait().ok();
    assert_eq!(
        before,
        serde_json::json!({ "wired": false, "blocked": null, "agents": [] }),
        "nothing is wired after a no"
    );
    assert_eq!(
        after["wired"], true,
        "install wired, and the server says so"
    );
    let codex = serde_json::json!({
        "id": "codex",
        "name": "Codex",
        "connected_at": connected_at(&machine, "codex").unwrap(),
        "next": "Codex runs new hooks only after you trust them.\nNew session: when Codex asks, choose \"Review hooks\" and trust the 8 that run plotkeeper-hook.\nSession already open: /fork, then /hooks, and trust the same 8. This keeps the conversation.\nOne at a time: Enter on its event, then t. In the list of events, t trusts every hook, not only these.\nThen send a prompt, and the session shows in plotkeeper.",
        "step": true,
        "tried": true,
    });
    let claude = &after["agents"][0];
    assert_eq!(claude["id"], "claude");
    assert_eq!(claude["name"], "Claude Code");
    assert!(claude["connected_at"].is_u64(), "{claude}");
    assert_eq!(claude["step"], false);
    assert_eq!(after["agents"][1], codex);
    assert_eq!(
        without_a_time,
        serde_json::json!({ "wired": true, "blocked": null, "agents": [codex] })
    );
}

#[test]
fn a_start_after_an_uninstall_that_failed_partway_never_rewires_and_asks_again() {
    let machine = Machine::new(true, false);
    machine.run_args(&["install", "--yes"]);
    // Claude Code's marketplace cannot be removed: the plugin goes, the record keeps the marketplace.
    claude(
        &machine.tools,
        &recording(),
        &[(
            &["marketplace", "remove", "plotkeeper"],
            Behaviour {
                code: 1,
                ..Default::default()
            },
        )],
    );
    assert!(!machine.run_any("uninstall").status.success());
    let calls = machine.calls("claude").len();

    let text = machine.start_without_terminal();

    assert!(!text.contains("renewed"), "{text}");
    assert_eq!(
        machine.calls("claude")[calls..],
        [] as [String; 0],
        "{text}"
    );
    assert!(text.contains("Claude Code not connected"), "{text}");
}

#[test]
fn a_rewire_that_fails_for_one_harness_still_rewires_the_others_and_asks_about_new_ones() {
    let machine = Machine::new(true, false).with_codex();
    machine.write(".codex/hooks.json", CODEX_OWN);
    machine.start(&["y"]);
    let codex_new = codex_commands(&machine);
    as_an_older_template_left_it(&machine, ".codex/hooks.json", "codex", "Notification");
    set_fingerprint(&machine, "claude", Some("older"));
    set_fingerprint(&machine, "codex", Some("older"));
    // Claude Code's plugin cannot be installed now, and Cursor is new.
    claude(
        &machine.tools,
        &recording(),
        &[(
            &["install", "plotkeeper@plotkeeper"],
            Behaviour {
                code: 1,
                stderr: "no network".into(),
                ..Default::default()
            },
        )],
    );
    // Unix only: Windows does not offer Cursor when it finds it.
    #[cfg(unix)]
    let machine = machine.with_cursor();

    let text = machine.start_without_terminal();

    assert!(text.contains("Claude Code"), "{text}");
    assert!(text.contains("no network"), "{text}");
    assert!(
        text.contains("plotkeeper: could not renew Claude Code: ")
            && text.contains("run plotkeeper install claude to retry"),
        "{text}"
    );
    assert!(text.contains("plotkeeper: renewed Codex"), "{text}");
    assert_eq!(codex_commands(&machine), codex_new);
    #[cfg(unix)]
    assert!(text.contains("Cursor not connected"), "{text}");
}

#[test]
fn a_renewal_that_failed_in_install_is_said_and_tried_again_by_each_start_until_it_works() {
    const SAME: Option<&str> = None;
    // The hooks before, and whether the agent then waits for its step again: Codex does only when its hooks changed.
    for (id, label, before, waits) in [
        ("claude", "Claude Code", SAME, false),
        ("claude", "Claude Code", Some("older"), false),
        ("codex", "Codex", SAME, false),
        ("codex", "Codex", Some("older"), true),
    ] {
        let machine = Machine::new(true, false).with_codex();
        machine.run("install");
        set_field(&machine, id, "connected_at", Some(1000.into()));
        if before.is_some() {
            set_fingerprint(&machine, id, before);
        }
        let hooks = machine.home.join(".codex/hooks.json");
        let ours = fs::read(&hooks).unwrap();
        match id {
            "claude" => failing_claude(&machine),
            _ => fs::write(&hooks, "{").unwrap(),
        }
        assert!(!machine.run_any("install").status.success(), "{id}");

        let text = machine.start_without_terminal();
        let failed = format!("could not renew {label}: ");
        assert!(text.contains(&failed), "{text}");
        assert_eq!(connected_at(&machine, id), Some(1000), "{id}, {before:?}");

        claude(&machine.tools, &recording(), &[]);
        fs::write(&hooks, ours).unwrap();
        let text = machine.start_without_terminal();
        assert!(text.contains(&format!("renewed {label}, ")), "{text}");
        assert_eq!(text.contains("trust the 8"), waits, "{before:?}: {text}");
        let kept = connected_at(&machine, id) == Some(1000);
        assert_eq!(kept, !waits, "{id}, {before:?}");
        let text = machine.start_without_terminal();
        assert!(!text.contains("renew"), "{text}");
    }
}

/// Killed while the agent's own command runs, which may have taken the old plugin out already.
#[test]
fn a_renewal_that_was_killed_is_done_by_the_next_start() {
    for (id, label) in [
        ("claude", "Claude Code"),
        ("agy", "Antigravity CLI"),
        ("copilot", "Copilot"),
        ("qwen", "Qwen Code"),
        ("cline", "Cline"),
    ] {
        let machine = Machine::new(true, true)
            .with_copilot()
            .with_qwen()
            .with_cline();
        machine.run_args(&["install", id]);
        let connected = record(&machine);
        let calls = machine.calls(id).len();
        let hold = machine.tools.join("hold");
        fs::write(&hold, "").unwrap();
        let held = Behaviour {
            hold_while: Some(hold.clone()),
            ..recording()
        };
        let behaves = |as_: &Behaviour| match id {
            "claude" => claude(&machine.tools, as_, &[]),
            _ => drop(fake(&machine.tools, id, as_)),
        };
        behaves(&held);
        let mut renewing = machine.command();
        let mut renewing = renewing.args(["install", id]).spawn().unwrap();
        while machine.calls(id).len() == calls {
            assert!(renewing.try_wait().unwrap().is_none(), "{id}");
            std::thread::sleep(Duration::from_millis(10));
        }
        renewing.kill().unwrap();
        renewing.wait().unwrap();
        fs::remove_file(hold).unwrap();
        behaves(&recording());

        let text = machine.start_without_terminal();

        assert!(text.contains(&format!("renewed {label}, ")), "{text}");
        assert!(
            machine.calls(id).last().unwrap().contains("install "),
            "{id}"
        );
        assert_eq!(record(&machine), connected, "{id}");
        let text = machine.start_without_terminal();
        assert!(!text.contains("renew"), "{text}");
    }
}

// Unix only: it redirects stdout within a real terminal using /bin/sh.
#[cfg(unix)]
#[test]
fn with_stdout_sent_to_a_file_the_question_still_reaches_the_terminal_and_stdout_holds_the_address()
{
    let machine = Machine::new(true, false);
    let log = machine.home.join("log");
    // As `plotkeeper > log` in a terminal: stdin and stderr are the terminal, stdout the file.
    let plotkeeper = machine.tools.join(exe("plotkeeper"));
    let mut command = in_terminal(&[
        "/bin/sh".as_ref(),
        "-c".as_ref(),
        r#"exec "$0" > "$1""#.as_ref(),
        plotkeeper.as_os_str(),
        log.as_os_str(),
    ]);
    machine.configure(&mut command);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let (mut answered, mut stopped) = (false, false);
    let text = served(&mut child, |_, text, _| {
        if !answered && text.contains(ASK) {
            writeln!(stdin, "n").unwrap();
            answered = true;
        }
        let logged = fs::read_to_string(&log).unwrap_or_default();
        if !stopped && logged.contains("plotkeeper: http") {
            // The server may have stopped already.
            stdin.write_all(b"\x03").ok();
            stopped = true;
        }
    });
    let logged = fs::read_to_string(&log).unwrap();
    assert!(text.contains(ASK), "{text}");
    assert!(text.contains("Not connected: Claude Code. "), "{text}");
    assert!(logged.starts_with("plotkeeper: http"), "{logged}");
    assert!(!logged.contains("Claude Code"), "{logged}");
}

#[test]
fn a_start_with_no_terminal_says_what_it_did_not_wire_on_stderr_and_prints_only_the_address_on_stdout()
 {
    let machine = Machine::new(true, false);
    let mut child = machine.command().stdin(Stdio::null()).spawn().unwrap();
    let mut first = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(child.stdout.take().unwrap()),
        &mut first,
    )
    .unwrap();
    // The child may have exited already.
    child.kill().ok();
    let mut errors = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut errors)
        .unwrap();
    // Only reaps the child; its exit status is not used.
    child.wait().ok();
    assert!(first.starts_with("plotkeeper: http"), "{first}");
    assert!(errors.contains("Claude Code not connected"), "{errors}");
}

/// Leaves install's record as a build before answers (#434) wrote it: its flags, no answers and no marker.
fn as_before_answers(machine: &Machine) {
    let state = machine.data().join("install/state.json");
    let mut record: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&state).unwrap()).unwrap();
    let record_map = record.as_object_mut().unwrap();
    record_map.remove("harnesses");
    record_map.remove("answers_kept");
    fs::write(&state, record.to_string()).unwrap();
}

#[test]
fn a_harness_wired_before_answers_stays_wired_when_a_start_saves_without_it_on_the_path() {
    let machine = Machine::new(true, false).with_codex();
    machine.run("install");
    as_before_answers(&machine);
    let codex = machine.tools.join(exe("codex"));
    let kept = machine.tools.join(exe("codex-kept"));
    fs::rename(&codex, &kept).unwrap();
    // Claude Code's rewire saves the record while Codex is off the PATH.
    assert!(
        machine
            .start_without_terminal()
            .contains("renewed Claude Code")
    );
    fs::rename(&kept, &codex).unwrap();

    let text = machine.start_without_terminal();

    assert!(!text.contains("not connected"), "{text}");
    assert!(text.contains("plotkeeper: renewed Codex"), "{text}");
}

#[test]
fn a_decline_keeps_a_harness_wired_before_answers_that_is_off_the_path() {
    let machine = Machine::new(false, false).with_codex();
    machine.run("install");
    as_before_answers(&machine);
    let codex = machine.tools.join(exe("codex"));
    let kept = machine.tools.join(exe("codex-kept"));
    fs::rename(&codex, &kept).unwrap();
    claude(&machine.tools, &recording(), &[]);
    assert!(machine.start(&["n"]).contains(ASK));
    fs::rename(&kept, &codex).unwrap();

    let text = machine.start_without_terminal();

    assert!(!text.contains("not connected"), "{text}");
    assert!(text.contains("plotkeeper: renewed Codex"), "{text}");
}

const WAITING: &str =
    "Waiting for another plotkeeper to finish connecting or disconnecting agents…";

/// Starts `verb` on a thread of `scope` and returns once it runs Claude Code's command, which holds it until half a
/// second later. A second verb that does not wait for it is done by then.
fn held<'scope>(
    scope: &'scope std::thread::Scope<'scope, '_>,
    machine: &'scope Machine,
    verb: impl FnOnce() + Send + 'scope,
) {
    let hold = machine.tools.join("hold");
    fs::write(&hold, "").unwrap();
    let held = Behaviour {
        hold_while: Some(hold.clone()),
        ..recording()
    };
    claude(&machine.tools, &held, &[]);
    let calls = machine.calls("claude").len();
    let verb = scope.spawn(verb);
    while machine.calls("claude").len() == calls && !verb.is_finished() {
        std::thread::sleep(Duration::from_millis(10));
    }
    scope.spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        fs::remove_file(hold).unwrap();
    });
}

#[test]
fn a_verb_waits_for_one_that_runs_so_neither_loses_what_the_other_recorded() {
    const START: &[&str] = &[];
    const WIRED: Option<&str> = Some("wired");
    const DECLINED: Option<&str> = Some("declined");
    // What runs before, the two at once, and the answers kept for Claude Code and Codex.
    for (before, first, second, claude, codex) in [
        (
            &[][..],
            &["install", "claude"][..],
            &["install", "codex"][..],
            WIRED,
            WIRED,
        ),
        (
            &["install codex"],
            &["install", "claude"],
            &["uninstall", "codex"],
            WIRED,
            DECLINED,
        ),
        (
            &["install codex"],
            &["install", "claude"],
            &["uninstall"],
            None,
            None,
        ),
        (
            &["install claude"],
            &["uninstall", "claude"],
            &["install", "codex"],
            DECLINED,
            WIRED,
        ),
        (
            &["install claude"],
            START,
            &["install", "codex"],
            WIRED,
            WIRED,
        ),
        // The first forgets that Codex was declined.
        (
            &["install claude codex", "uninstall codex"],
            &["uninstall"],
            &["install", "--yes"],
            WIRED,
            WIRED,
        ),
    ] {
        let machine = Machine::new(true, false).with_codex();
        for command in before {
            machine.run_args(&command.split(' ').collect::<Vec<_>>());
        }
        if first == START {
            // For it to renew.
            set_fingerprint(&machine, "claude", Some("older"));
        }
        let run = |args: &[&str]| match args {
            START => machine.start_without_terminal(),
            args => said(&machine.run_args(args)),
        };

        let text = std::thread::scope(|scope| {
            held(scope, &machine, || drop(run(first)));
            run(second)
        });

        let both = format!("{first:?} with {second:?}");
        assert_eq!(text.matches(WAITING).count(), 1, "{both}: {text}");
        let hooks = machine.home.join(".codex/hooks.json");
        assert_eq!(hooks.exists(), codex == WIRED, "{both}");
        let in_claude = machine
            .calls("claude")
            .last()
            .unwrap()
            .contains(" install ");
        assert_eq!(in_claude, claude == WIRED, "{both}");
        let recorded = machine.data().join("install/state.json").exists();
        assert_eq!(recorded, claude.or(codex).is_some(), "{both}");
        if !recorded {
            continue;
        }
        let record = record(&machine);
        for (id, answer) in [("claude", claude), ("codex", codex)] {
            let kept = &record["harnesses"][id];
            assert_eq!(kept["answer"].as_str(), answer, "{both}: {id}");
            assert_ne!(kept["fingerprint"], "older", "{both}: {id}");
        }
        assert_eq!(record["claude"], claude == WIRED, "{both}");
        assert_eq!(record["codex"].is_object(), codex == WIRED, "{both}");
    }
}

#[test]
fn a_start_serves_while_another_plotkeeper_connects_an_agent_and_the_next_start_renews() {
    let machine = Machine::new(true, false).with_codex().with_copilot();
    machine.run_args(&["install", "codex"]);
    set_fingerprint(&machine, "codex", Some("older"));
    let hold = machine.tools.join("hold");
    fs::write(&hold, "").unwrap();
    let hangs = Behaviour {
        hold_while: Some(hold.clone()),
        ..recording()
    };
    claude(&machine.tools, &hangs, &[]);
    let before = record(&machine);
    let mut connecting = machine.command();
    let mut connecting = connecting.args(["install", "claude"]).spawn().unwrap();
    while machine.calls("claude").is_empty() {
        assert!(connecting.try_wait().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(10));
    }

    let text = machine.start(&[]);

    let skipped = "plotkeeper: another plotkeeper is connecting or disconnecting agents, so this start leaves yours as they are; the next one renews or asks about them\n";
    assert!(text.contains(skipped), "{text}");
    assert!(
        !text.contains(ASK) && !text.contains("not connected"),
        "{text}"
    );
    assert!(connecting.try_wait().unwrap().is_none(), "{text}");
    assert_eq!(record(&machine), before);

    fs::remove_file(hold).unwrap();
    assert!(connecting.wait().unwrap().success());
    let text = machine.start(&["n"]);
    assert!(text.contains("plotkeeper: renewed Codex"), "{text}");
    assert!(text.contains("Not connected: Copilot. "), "{text}");
    assert!(!text.contains("another plotkeeper"), "{text}");
}

/// A terminal whose user types a line once `.1` is done.
struct Meanwhile<F: FnMut()>(&'static str, F);

impl<F: FnMut()> Read for Meanwhile<F> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        (self.1)();
        self.0.as_bytes().read(buf)
    }
}

/// What the first start says when its question gets `line` once `meanwhile` is done.
fn answered_after(machine: &Machine, line: &'static str, meanwhile: impl FnMut()) -> String {
    // SAFETY: nextest runs each test in its own process, and no other thread runs yet.
    unsafe { std::env::remove_var("XDG_DATA_HOME") };
    let mut out = Vec::new();
    let mut terminal = std::io::BufReader::new(Meanwhile(line, meanwhile));
    studio_server::install::wire_on_start(
        &machine.home,
        &machine.tools,
        Some(&machine.path()),
        "",
        cfg!(windows),
        Some(&mut terminal),
        &mut out,
    )
    .unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn leaving_agents_out_keeps_what_another_plotkeeper_recorded_meanwhile() {
    let machine = Machine::new(true, false).with_codex();
    let answer = |id: &str| record(&machine)["harnesses"][id]["answer"].take();

    // Connected while the question stood: all of them, then one.
    let text = answered_after(&machine, "n\n", || drop(machine.run("install")));
    assert!(!text.contains("Not connected"), "{text}");
    assert_eq!(answer("claude"), "wired");
    machine.run("uninstall");
    let text = answered_after(&machine, "n\n", || {
        drop(machine.run_args(&["install", "codex"]));
    });
    let left = "Not connected: Claude Code. To connect it later: plotkeeper install claude\n";
    assert!(text.contains(left), "{text}");
    assert_eq!(answer("codex"), "wired");
    assert_eq!(answer("claude"), "declined");

    // Being connected when the question is answered, which the start waits for.
    for (line, codex) in [("n\n", "declined"), ("codex\n", "wired")] {
        machine.run("uninstall");
        let text = std::thread::scope(|scope| {
            answered_after(&machine, line, || {
                held(scope, &machine, || {
                    drop(machine.run_args(&["install", "claude"]));
                });
            })
        });
        assert_eq!(text.matches(WAITING).count(), 1, "{line}: {text}");
        assert_eq!(answer("claude"), "wired", "{line}");
        assert_eq!(answer("codex"), codex, "{line}");
    }
}

const SAVED_DIFF: &str = "refs/plotkeeper/turns/session/0/tree-end";

/// Give only uninstall the real Git on PATH. Install sees just the scratch machine's tools.
fn uninstall_with_git(machine: &Machine, mut command: Command, answer: &str) -> Output {
    machine.configure(&mut command);
    let mut child = command
        .env("PATH", std::env::var_os("PATH").unwrap())
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(input, "{answer}").unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn uninstall_keeps_saved_diffs_without_a_terminal_even_with_a_piped_yes() {
    use studio_test_support::{git, repo_in};

    let machine = Machine::new(false, false).with_codex();
    machine.run("install");
    let repo = repo_in(&machine.home, "project");
    fs::write(repo.join("file"), "saved change\n").unwrap();
    git(&repo, &["add", "file"]);
    let tree = git(&repo, &["write-tree"]);
    git(&repo, &["update-ref", SAVED_DIFF, &tree]);
    machine.write(
        &format!("{DATA}/projects.json"),
        &serde_json::json!([repo]).to_string(),
    );
    // By name it says nothing of them. Codex's own step runs no command, so the real PATH starts no agent.
    let mut command = machine.command();
    command.args(["uninstall", "codex"]);
    let text = said(&uninstall_with_git(&machine, command, "yes"));
    assert!(text.contains("Disconnected: Codex"), "{text}");
    assert!(!text.contains("saved diffs"), "{text}");
    let mut command = machine.command();
    command.arg("uninstall");
    let out = uninstall_with_git(&machine, command, "yes");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("kept plotkeeper's saved diffs"),
        "{out:?}"
    );
    assert!(!String::from_utf8_lossy(&out.stderr).contains("[y/N]"));
    machine.run("install");
    git(&repo, &["gc", "--prune=now"]);
    assert!(git(&repo, &["diff", "HEAD", SAVED_DIFF]).contains("+saved change"));
}

// Unix only: /usr/bin/script supplies the terminal.
#[cfg(unix)]
fn uninstall_answer(machine: &Machine, answer: &str) -> (bool, String) {
    let command = in_terminal(&[
        machine.tools.join(exe("plotkeeper")).as_os_str(),
        OsStr::new("uninstall"),
    ]);
    let out = uninstall_with_git(machine, command, answer);
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

// Unix only: these answers require a real terminal.
#[cfg(unix)]
#[test]
fn uninstall_asks_once_per_run_until_the_saved_diffs_are_deleted() {
    use studio_test_support::{git, repo_in};

    let machine = Machine::new(false, false);
    machine.run("install");
    let current = repo_in(&machine.home, "current");
    let removed = repo_in(&machine.home, "removed");
    let linked = machine.home.join("linked");
    git(
        &current,
        &["worktree", "add", "-q", linked.to_str().unwrap()],
    );
    machine.write(
        &format!("{DATA}/projects.json"),
        &serde_json::json!({
            "projects": [current, linked], "removed": { (removed.to_str().unwrap()): 10 }
        })
        .to_string(),
    );
    for repo in [&current, &removed] {
        git(repo, &["update-ref", SAVED_DIFF, "HEAD^{tree}"]);
    }
    let question = "Also delete plotkeeper's saved diffs from 2 repositories? Old sessions will lose their diffs. Your Git commits and branches are not touched. [y/N]";
    for (answer, report, remains) in [
        ("n", "kept", true),
        ("", "kept", true),
        ("y", "deleted", false),
    ] {
        let (ok, text) = uninstall_answer(&machine, answer);
        assert!(ok && text.matches(question).count() == 1, "{text}");
        assert!(
            text.contains(&format!("{report} plotkeeper's saved diffs")),
            "{text}"
        );
        for repo in [&current, &removed] {
            assert_eq!(
                !git(repo, &["for-each-ref", SAVED_DIFF]).is_empty(),
                remains,
                "{text}"
            );
            if !remains {
                assert!(text.contains(repo.to_str().unwrap()), "{text}");
            }
        }
    }
    let (ok, text) = uninstall_answer(&machine, "y");
    assert!(ok && !text.contains("[y/N]"), "{text}");
}

// Unix only: /usr/bin/script supplies the terminal.
#[cfg(unix)]
#[test]
fn uninstall_retries_failed_saved_diffs_and_skips_a_missing_folder() {
    use studio_test_support::{git, repo_in};

    let machine = Machine::new(false, false);
    let blocked = repo_in(&machine.home, "blocked");
    let other = repo_in(&machine.home, "other");
    let missing = machine.home.join("gone");
    machine.write(
        &format!("{DATA}/projects.json"),
        &serde_json::json!([blocked, missing, other]).to_string(),
    );
    for repo in [&blocked, &other] {
        git(repo, &["update-ref", SAVED_DIFF, "HEAD^{tree}"]);
    }
    let lock = blocked.join(".git").join(format!("{SAVED_DIFF}.lock"));
    fs::write(&lock, "").unwrap();
    let (ok, text) = uninstall_answer(&machine, "yes");
    assert!(
        !ok && text.contains("1 step(s) failed") && text.contains(blocked.to_str().unwrap()),
        "{text}"
    );
    assert!(text.contains(missing.to_str().unwrap()), "{text}");
    assert!(
        git(&other, &["for-each-ref", SAVED_DIFF]).is_empty(),
        "{text}"
    );
    assert!(
        !git(&blocked, &["for-each-ref", SAVED_DIFF]).is_empty(),
        "{text}"
    );
    fs::remove_file(lock).unwrap();
    let (ok, text) = uninstall_answer(&machine, "yes");
    assert!(
        ok && text.contains("from 1 repository?") && text.contains(missing.to_str().unwrap()),
        "{text}"
    );
    assert!(
        git(&blocked, &["for-each-ref", SAVED_DIFF]).is_empty(),
        "{text}"
    );
}

// Unix only: /usr/bin/script supplies the terminal.
#[cfg(unix)]
#[test]
fn uninstall_finds_saved_diffs_only_named_in_state_a_session_file_a_deletion_and_the_log_tail() {
    use studio_test_support::{git, repo_in};

    let machine = Machine::new(false, false);
    let log = studio_hook::event_log_in(&machine.data());
    fs::create_dir_all(&log).unwrap();
    let saved = repo_in(&machine.home, "saved");
    let tail = repo_in(&machine.home, "tail");
    let stored = repo_in(&machine.home, "stored");
    let prompt = |id: &str, root: &Path| {
        git(root, &["update-ref", SAVED_DIFF, "HEAD^{tree}"]);
        serde_json::json!({
            "session_id":id, "hook_event_name":"UserPromptSubmit", "prompt":"edit", "prompt_id":"p",
            "cwd": machine.home, "studio_received_ms": 1_800_000_000_000_u64,
            "studio_turn_start": { (root.to_str().unwrap()): git(root, &["rev-parse", SAVED_DIFF]) }
        })
        .to_string()
    };
    // Let a real start save the first turn and move an old ended session to its file, then drop their days and
    // append the second turn.
    let now = now_ms();
    let day = |ms| log.join(format!("{}.jsonl", studio_workbench::clock::utc_date(ms)));
    let earlier = day(now - 86_400_000);
    fs::write(&earlier, format!("{}\n", prompt("first", &saved))).unwrap();
    let old = day(now - 8 * 86_400_000);
    let at = |line: String| line.replace("1800000000000", &(now - 8 * 86_400_000).to_string());
    let end = serde_json::json!({
        "session_id":"old", "hook_event_name":"SessionEnd", "reason":"other", "cwd": machine.home,
        "studio_received_ms": now - 8 * 86_400_000
    });
    fs::write(&old, format!("{}\n{end}\n", at(prompt("old", &stored)))).unwrap();
    fs::write(day(now), "{}\n").unwrap();
    let state = studio_hook::state_file(&log);
    let sessions = machine.data().join("sessions");
    let index = sessions.join("index.jsonl");
    let mut child = machine.command().stdin(Stdio::null()).spawn().unwrap();
    let text = served(&mut child, |child, _, up| {
        if up {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !(state.exists() && index.exists()) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            child.kill().ok();
        }
    });
    assert!(state.exists(), "{text}");
    assert!(sessions.join("old.session").exists(), "{text}");
    fs::remove_file(earlier).unwrap();
    fs::remove_file(old).unwrap();
    fs::write(day(now), format!("{{}}\n{}\n", prompt("second", &tail))).unwrap();
    // A deleted session whose refs are left, of a worktree that is gone.
    let deleted = repo_in(&machine.home, "deleted");
    git(&deleted, &["update-ref", SAVED_DIFF, "HEAD^{tree}"]);
    let deleting = machine.data().join("deleting");
    fs::create_dir(&deleting).unwrap();
    let repo = format!("{}/.claude/worktrees/task", deleted.display());
    let said = serde_json::json!({
        "version": 1, "ids": ["gone"], "agents": [], "at": 5, "step": "data", "project": "",
        "repos": [{ "repo": repo, "refs": { SAVED_DIFF: "0" } }]
    });
    let bytes = format!("{said}\n").into_bytes();
    let mut gzip = flate2::write::GzEncoder::new(bytes, flate2::Compression::default());
    std::io::Write::write_all(&mut gzip, b"[]").unwrap();
    fs::write(deleting.join("gone.5"), gzip.finish().unwrap()).unwrap();
    let damaged = sessions.join("damaged.session");
    let unreadable = format!("could not read {}", damaged.display());
    // The stored session's repository is found with the index, without it and with a damaged one.
    for rows in [None, Some(None), Some(Some("{torn"))] {
        match rows {
            Some(Some(text)) => fs::write(&index, text).unwrap(),
            Some(None) => fs::remove_file(&index).unwrap(),
            None => assert!(index.exists()),
        }
        let before = (files(&log), files(&sessions), fs::read(&state).unwrap());
        let (ok, text) = uninstall_answer(&machine, "n");
        assert!(ok && text.contains("from 4 repositories?"), "{text}");
        assert!(!text.contains("could not read"), "{text}");
        assert_eq!(
            (files(&log), files(&sessions), fs::read(&state).unwrap()),
            before
        );
    }
    // A file that can't be read may hide a repository, so it is named.
    fs::write(&damaged, "{torn").unwrap();
    let torn = deleting.join("torn.6");
    fs::write(&torn, "{torn").unwrap();
    let before = (files(&log), files(&sessions), fs::read(&state).unwrap());
    let (ok, text) = uninstall_answer(&machine, "y");
    assert!(
        !ok && text.contains("from 4 repositories?") && text.contains(&unreadable),
        "{text}"
    );
    assert!(
        text.contains(&format!("could not read {}", torn.display())),
        "{text}"
    );
    for repo in [&saved, &tail, &stored, &deleted] {
        assert!(
            git(repo, &["for-each-ref", SAVED_DIFF]).is_empty(),
            "{text}"
        );
    }
    assert_eq!(
        (files(&log), files(&sessions), fs::read(&state).unwrap()),
        before
    );
}

#[test]
fn uninstall_names_each_personal_map_that_stays_once_per_repository_and_deletes_none() {
    use studio_test_support::{git, repo_in};

    let machine = Machine::new(false, false);
    machine.run("install");
    let mapped = repo_in(&machine.home, "mapped");
    let linked = machine.home.join("mapped-linked");
    git(
        &mapped,
        &["worktree", "add", "-q", linked.to_str().unwrap()],
    );
    let plain = repo_in(&machine.home, "plain");
    let map = mapped.join(".git/plotkeeper/system-map.json");
    fs::create_dir_all(map.parent().unwrap()).unwrap();
    fs::write(&map, "{}").unwrap();
    machine.write(
        &format!("{DATA}/projects.json"),
        &serde_json::json!({ "projects": [mapped, linked, plain] }).to_string(),
    );
    let mut command = machine.command();
    command.arg("uninstall");
    let out = uninstall_with_git(&machine, command, "");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{out:?}");
    let native: PathBuf = map.components().collect();
    let native = native.display().to_string();
    // What `canonicalize` puts before a Windows path.
    let native = native.strip_prefix(r"\\?\").unwrap_or(&native);
    let stays = format!("Your map of mapped stays: {native}");
    assert_eq!(text.matches("Your map of").count(), 1, "{text}");
    assert!(text.trim_end().ends_with(&stays), "{text}");
    assert!(!text.contains(plain.to_str().unwrap()), "{text}");
    assert!(map.exists(), "{text}");
}

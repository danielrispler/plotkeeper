// The pid the hook records as `studio_pid` (#330): the agent's process, so the server can end a
// session whose agent is gone. A fake process table stands in for `ps`; no process is signalled.
use crate::common::{feed, hook, scratch};
use std::process::Stdio;
use studio_hook::agent_pid;

/// A table of `(pid, command, parent)`.
fn table(rows: &'static [(u32, &'static str, u32)]) -> impl Fn(u32) -> Option<(String, u32)> {
    move |pid| {
        let row = rows.iter().find(|r| r.0 == pid)?;
        Some((row.1.to_string(), row.2))
    }
}

/// No process's command line is known.
fn no_line(_: u32) -> Option<String> {
    None
}

#[test]
fn the_hook_finds_the_agent_past_up_to_three_shells() {
    const CLAUDE: &str = r"C:\Users\me\.local\bin\claude.exe";
    // Cline's own process on Windows, which runs its plugin and so the hook (#1252, the VM trial).
    const CLINE: &str = r"C:\Users\me\AppData\Roaming\npm\node_modules\cline\node_modules\@cline\cli-windows-arm64\bin\cline.exe";
    let chains: &[(&[&str], Option<u32>)] = &[
        (&["/opt/homebrew/bin/claude"], Some(500)),
        (&["/bin/sh", "claude"], Some(501)),
        (&["sh", "/usr/bin/claude"], Some(501)),
        (&["ash", "/usr/bin/claude"], Some(501)),
        (&[CLAUDE], Some(500)),
        (&[CLINE], Some(500)),
        (
            &[r"C:\Git\bin\bash.exe", r"C:\Git\usr\bin\BASH.EXE", CLAUDE],
            Some(502),
        ),
        (&["/bin/zsh", "/bin/sh", "/usr/bin/claude"], Some(502)),
        (
            &[
                r"C:\bin\PwSh.ExE",
                "C:/bin/PowerShell.exe",
                "cmd.exe",
                CLAUDE,
            ],
            Some(503),
        ),
        (&["sh", "bash", "dash", "zsh", "claude"], None),
    ];
    for &(chain, expected) in chains {
        let inspect = |pid| {
            let command = chain.get((pid - 500u32) as usize)?;
            Some(((*command).to_owned(), pid + 1))
        };
        assert_eq!(
            agent_pid(None, 500, inspect, no_line),
            expected,
            "{chain:?}"
        );
    }
}

#[test]
fn the_wrapper_pid_wins_and_a_bad_one_is_ignored() {
    let t = || table(&[(501, "/bin/sh", 500)]);
    assert_eq!(agent_pid(Some("777"), 501, t(), no_line), Some(777));
    assert_eq!(agent_pid(Some("nope"), 501, t(), no_line), Some(500));
    // `0` is agy's Windows copy saying its first hook found no agent: it has no pid and walks from nothing, since its
    // own parent is that hook, gone by then.
    assert_eq!(agent_pid(Some("0"), 501, t(), no_line), None);
}

#[test]
fn no_pid_when_the_hook_has_no_real_parent() {
    // Reparented to init: its agent is gone, and init is never an agent.
    assert_eq!(agent_pid(None, 1, table(&[]), no_line), None);
    assert_eq!(agent_pid(None, 0, table(&[]), no_line), None);
    // A shell that is a child of init has no agent above it.
    assert_eq!(
        agent_pid(None, 501, table(&[(501, "zsh", 1)]), no_line),
        None
    );
}

/// VS Code runs Copilot's agent in its own processes, so the pid the hook would record is the IDE's,
/// which outlives every session: none is recorded, and the session takes the "idle?" path (#361; #320,
/// "IDE-hosted pids").
#[test]
fn no_pid_when_the_agent_is_vs_code() {
    const HELPER: &str = "/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper (Plugin).app/Contents/MacOS/Code Helper (Plugin)";
    const INSIDERS: &str =
        "/Applications/Visual Studio Code - Insiders.app/Contents/MacOS/Electron";
    for t in [
        || table(&[(600, "/bin/zsh", 700), (700, HELPER, 1)]),
        || table(&[(600, "/bin/zsh", 700), (700, INSIDERS, 1)]),
    ] {
        assert_eq!(agent_pid(None, 600, t(), no_line), None);
        assert_eq!(agent_pid(None, 700, t(), no_line), None);
    }
    // Copilot's CLI in VS Code's terminal is the agent, as in any terminal.
    let t = table(&[(800, "/opt/homebrew/bin/copilot", 700), (700, HELPER, 1)]);
    assert_eq!(agent_pid(None, 800, t, no_line), Some(800));
}

fn recorded(wrapper: Option<&str>, name: &str) -> serde_json::Value {
    let home = scratch(&format!("pid-{name}"));
    let mut cmd = hook(&home);
    cmd.env_remove("PLOTKEEPER_AGENT_PID")
        .stdout(Stdio::piped());
    if let Some(pid) = wrapper {
        cmd.env("PLOTKEEPER_AGENT_PID", pid);
    }
    let payload = serde_json::json!({ "session_id": "s-1", "hook_event_name": "Stop", "cwd": "/" });
    assert!(
        feed(cmd, &payload)
            .wait_with_output()
            .unwrap()
            .status
            .success()
    );
    let log = crate::common::logged_text(&studio_hook::event_log(&home));
    serde_json::from_str(log.lines().next().unwrap()).unwrap()
}

#[test]
fn the_logged_line_carries_the_parent_pid_or_the_wrappers() {
    // The test binary is the hook's parent here, and it is no shell.
    assert_eq!(recorded(None, "parent")["studio_pid"], std::process::id());
    assert_eq!(recorded(Some("4242"), "wrapper")["studio_pid"], 4242);
}

/// A hook run by an IDE app's own process reports a pid that lives on past the session, so none is
/// recorded and the session takes the "idle?" path (#320, "IDE-hosted pids"). Cursor's per-window
/// extension host renames itself (`ps` shows its title, as in wave 1's trial, #369), so it is
/// recorded, and its session ends when its window closes, as Daniel chose in #369.
#[test]
fn an_ide_bundle_gives_no_pid_but_cursors_window_does() {
    const HELPER: &str = "/Applications/Cursor.app/Contents/Frameworks/Cursor Helper (Plugin).app/Contents/MacOS/Cursor Helper (Plugin)";
    let t = table(&[(600, HELPER, 100)]);
    assert_eq!(agent_pid(None, 600, t, no_line), None);
    // Through a shell too.
    let t = table(&[(601, "/bin/zsh", 600), (600, HELPER, 100)]);
    assert_eq!(agent_pid(None, 601, t, no_line), None);
    // What `ps` showed for Cursor's extension host.
    const WINDOW: &str = "Cursor Helper (Plugin): extension-host cursor-ide [1-2]";
    let t = table(&[(31034, WINDOW, 29702)]);
    assert_eq!(agent_pid(None, 31034, t, no_line), Some(31034));
    // Cursor's CLI is a program of its own, whose pid ends with the session.
    let t = table(&[(
        700,
        "/Users/me/.local/share/cursor-agent/versions/2025.11.25/node",
        100,
    )]);
    assert_eq!(agent_pid(None, 700, t, no_line), Some(700));
}

/// Codex's TUI runs its hooks from its shared `app-server` daemon, which serves every session and
/// outlives them (wave 1's trial, #369, Codex 0.172.0), so none is recorded and the session takes the
/// "idle?" path; `codex exec` runs them itself, and its pid ends with the run.
#[test]
fn no_pid_when_the_agent_is_codexs_shared_daemon() {
    const MAC: &str = "/Users/me/.codex/packages/app-server-daemon/releases/0.172.0-aarch64-apple-darwin/bin/codex";
    // Under a `CODEX_HOME` of its own too.
    const ELSEWHERE: &str = "/Users/me/codex-home/packages/app-server-daemon/releases/0.172.0-aarch64-apple-darwin/bin/codex";
    const LINUX: &str = "/home/me/.codex/packages/app-server-daemon/releases/0.172.0-x86_64-unknown-linux-musl/bin/codex";
    const WINDOWS: &str = r"C:\Users\me\.codex\packages\app-server-daemon\releases\0.172.0-x86_64-pc-windows-msvc\bin\codex.exe";
    const EXE: &str = r"C:\Users\me\AppData\Local\Programs\codex\codex.exe";
    // The hook's parent, the process table and the pid recorded.
    type Case = (u32, &'static [(u32, &'static str, u32)], Option<u32>);
    const CASES: &[Case] = &[
        (37109, &[(37109, MAC, 70019), (70019, MAC, 1)], None),
        (601, &[(601, "/bin/zsh", 37109), (37109, MAC, 70019)], None),
        (37110, &[(37110, ELSEWHERE, 70019)], None),
        (9735, &[(9735, "/opt/homebrew/bin/codex", 100)], Some(9735)),
        (37109, &[(37109, LINUX, 70019), (70019, LINUX, 1)], None),
        (
            601,
            &[(601, "/usr/bin/bash", 37109), (37109, LINUX, 70019)],
            None,
        ),
        (37109, &[(37109, WINDOWS, 1)], None),
        (37110, &[(37110, EXE, 1)], Some(37110)),
    ];
    for &(parent, rows, expected) in CASES {
        assert_eq!(
            agent_pid(None, parent, table(rows), no_line),
            expected,
            "{rows:?}"
        );
    }
}

/// Qwen Code runs `StopFailure` through a Node launcher whose parent is Qwen's own process, so the hook looks past it
/// (#1261: the command lines are what the trials on Windows and macOS showed, Qwen Code 0.30.6). Qwen's own process is
/// Node too, and is kept; on Windows a Qwen that has exited is still the launcher's parent, and its pid is recorded.
#[test]
fn qwens_hook_launcher_is_looked_past() {
    const WIN: &str = r"C:\Program Files\nodejs\node.exe";
    const WIN_QWEN: &str = r#""C:\Program Files\nodejs\node.exe" --expose-gc C:\Users\me\AppData\Roaming\npm\node_modules\@qwen-code\qwen-code\cli.js -p "say hi""#;
    const WIN_LAUNCHER: &str =
        r#""C:\Program Files\nodejs\node.exe" --input-type=commonjs --eval "'use strict';""#;
    const MAC: &str = "/Users/me/.nvm/versions/node/v22.23.1/bin/node";
    const MAC_QWEN: &str = "node /Users/me/.nvm/versions/node/v22.23.1/bin/qwen -p say hi";
    const MAC_LAUNCHER: &str =
        "/Users/me/.nvm/versions/node/v22.23.1/bin/node --input-type=commonjs --eval 'use strict';";
    // The hook's parent, the process table, the command lines and the pid recorded.
    type Case = (
        u32,
        &'static [(u32, &'static str, u32)],
        &'static [(u32, &'static str)],
        Option<u32>,
    );
    const CASES: &[Case] = &[
        // Windows: the launcher, then Qwen; Qwen gone, which Windows still names as the launcher's parent.
        (
            9324,
            &[(9324, WIN, 2984), (2984, WIN, 7404)],
            &[(9324, WIN_LAUNCHER), (2984, WIN_QWEN)],
            Some(2984),
        ),
        (
            9324,
            &[(9324, WIN, 2984)],
            &[(9324, WIN_LAUNCHER)],
            Some(2984),
        ),
        // Every other event: Qwen is the hook's parent.
        (2984, &[(2984, WIN, 7404)], &[(2984, WIN_QWEN)], Some(2984)),
        // macOS, through the shell of Qwen's shell form too; a launcher whose Qwen is gone is reparented to init.
        (
            16305,
            &[(16305, MAC, 1826), (1826, MAC, 91466)],
            &[(16305, MAC_LAUNCHER), (1826, MAC_QWEN)],
            Some(1826),
        ),
        (
            601,
            &[
                (601, "/bin/sh", 16305),
                (16305, MAC, 1826),
                (1826, MAC, 91466),
            ],
            &[(16305, MAC_LAUNCHER), (1826, MAC_QWEN)],
            Some(1826),
        ),
        (16305, &[(16305, MAC, 1)], &[(16305, MAC_LAUNCHER)], None),
        // A Node whose command line can't be read is kept.
        (16305, &[(16305, MAC, 1826)], &[], Some(16305)),
    ];
    for &(parent, rows, lines, expected) in CASES {
        let line = |pid| {
            let row = lines.iter().find(|r| r.0 == pid)?;
            Some(row.1.to_owned())
        };
        assert_eq!(
            agent_pid(None, parent, table(rows), line),
            expected,
            "{rows:?}"
        );
    }
}

/// Linux packages, remote servers and AppImages, and Windows user and system installs of VS Code and Cursor.
#[test]
fn no_pid_when_the_agent_is_an_installed_ide() {
    const IDES: &[&str] = &[
        r"C:\Users\me\AppData\Local\Programs\Microsoft VS Code\Code.exe",
        r"D:\PROGRAM FILES\Cursor\resources\app\node.exe",
        "C:/Program Files (x86)/Microsoft VS Code Insiders/Code - Insiders.exe",
        "/home/me/.vscode-server/bin/0123abcd/node",
        "/home/me/.vscode-server/cli/servers/Stable-0123abcd/server/node",
        "/home/me/.cursor-server/bin/0123abcd/node",
        "/home/me/.cursor-server/cli/servers/Stable-0123abcd/server/node",
        "/usr/share/code/code",
        "/usr/share/code-insiders/code-insiders",
        "/usr/share/cursor/cursor",
        "/opt/Cursor/cursor",
        "/opt/cursor/cursor",
        "/opt/visual-studio-code/code",
        "/opt/VSCode-linux-x64/code",
        "/snap/code/178/usr/share/code/code",
        "/snap/cursor/12/usr/share/cursor/cursor",
        "/tmp/.mount_cursorAb12Cd/cursor",
        "/tmp/.mount_VSCodeXy34Zq/code",
    ];
    for &ide in IDES {
        let rows: &'static [(u32, &'static str, u32)] =
            Box::leak(Box::new([(600, "/bin/dash", 700), (700, ide, 1)]));
        assert_eq!(agent_pid(None, 700, table(rows), no_line), None, "{ide}");
        // Through a shell too.
        assert_eq!(agent_pid(None, 600, table(rows), no_line), None, "{ide}");
    }
}

/// An agent's own CLI, and a Codex that is no daemon, keep their pid on Linux, whatever its folder.
#[test]
fn a_terminal_agent_on_linux_keeps_its_own_pid() {
    for exe in [
        "/home/me/.local/share/claude/versions/2.1.0/claude",
        "/usr/lib/node_modules/@openai/codex/vendor/x86_64-unknown-linux-musl/codex/codex",
        "/home/me/.local/share/cursor-agent/versions/2025.11.25/node",
        "/usr/bin/copilot",
        "/tmp/.mount_codexAb12Cd/codex",
        "/usr/share/codec/player",
    ] {
        let rows: &'static [(u32, &'static str, u32)] = Box::leak(Box::new([
            (800, "/usr/bin/bash", 900),
            (900, exe, 100),
            (100, "/usr/share/code/code", 1),
        ]));
        assert_eq!(
            agent_pid(None, 900, table(rows), no_line),
            Some(900),
            "{exe}"
        );
        assert_eq!(
            agent_pid(None, 800, table(rows), no_line),
            Some(900),
            "{exe}"
        );
    }
}

/// The real lookup gives a full executable path and the pid of the process that launched it.
#[cfg(any(target_os = "linux", windows))]
#[test]
fn the_real_lookup_finds_a_childs_executable_and_its_parent() {
    #[cfg(target_os = "linux")]
    let (exe, mut command) = {
        let mut command = std::process::Command::new("/bin/sh");
        command.args(["-c", "read line"]);
        ("/bin/sh", command)
    };
    #[cfg(windows)]
    let (exe, mut command) = (
        env!("CARGO_BIN_EXE_plotkeeper-hook"),
        hook(&scratch("pid-lookup")),
    );
    // Both children wait on stdin, so the executable stays alive throughout the lookup.
    let mut child = command
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let found = studio_hook::inspect(child.id());
    drop(child.stdin.take());
    child.wait().unwrap();
    let found = found.and_then(|(command, parent)| {
        let path = std::path::Path::new(&command);
        path.is_absolute()
            .then(|| (std::fs::canonicalize(path).unwrap(), parent))
    });
    assert_eq!(
        found,
        Some((std::fs::canonicalize(exe).unwrap(), std::process::id()))
    );
}

/// The real lookup gives a child's command line, its arguments after its program.
#[test]
fn the_real_lookup_finds_a_childs_command_line() {
    let mut child = hook(&scratch("pid-line"))
        .args(["--input-type=commonjs", "--eval"])
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // On Linux spawn returns while exec is still setting up the child's arguments, and its command line reads empty
    // until then (17% of 200 runs in Docker): the hook only reads ancestors that are long past exec.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let found = loop {
        let found = studio_hook::command_line(child.id()).unwrap_or_default();
        if !found.is_empty() || std::time::Instant::now() > deadline {
            break found;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    drop(child.stdin.take());
    child.wait().unwrap();
    assert!(found.contains("plotkeeper-hook"), "{found}");
    assert!(found.ends_with("--input-type=commonjs --eval"), "{found}");
}

/// On a busybox system `/bin/sh` is busybox, so a shell's executable reads as `/bin/busybox`: the lookup gives the
/// applet's name from `stat` instead, and the shell is skipped as any other. A copy of `/bin/sh` named `busybox`, run
/// through a link named `sh`, stands in for busybox.
#[cfg(target_os = "linux")]
#[test]
fn the_real_lookup_skips_a_busybox_shell() {
    let dir = scratch("busybox");
    std::fs::copy("/bin/sh", dir.join("busybox")).unwrap();
    std::os::unix::fs::symlink("busybox", dir.join("sh")).unwrap();
    let mut child = std::process::Command::new(dir.join("sh"))
        .args(["-c", "read line"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let found = agent_pid(
        None,
        child.id(),
        studio_hook::inspect,
        studio_hook::command_line,
    );
    let shell = studio_hook::inspect(child.id());
    drop(child.stdin.take());
    child.wait().unwrap();
    assert_eq!(shell.map(|(command, _)| command).as_deref(), Some("sh"));
    assert_eq!(found, Some(std::process::id()));
}

/// The empty DACL denies new handles. The parent keeps the one it received from spawn.
#[cfg(windows)]
fn deny_process_access(child: &std::process::Child) {
    use std::{os::windows::io::AsRawHandle, ptr::null_mut};
    use windows_sys::Win32::Security::{
        ACL, ACL_REVISION,
        Authorization::{SE_KERNEL_OBJECT, SetSecurityInfo},
        DACL_SECURITY_INFORMATION, InitializeAcl,
    };
    let mut acl = ACL::default();
    // SAFETY: the buffer is one writable ACL header.
    let initialized = unsafe { InitializeAcl(&mut acl, size_of::<ACL>() as u32, ACL_REVISION) };
    assert_ne!(initialized, 0);
    // SAFETY: spawn owns the process handle, the ACL lives through the call, and only the DACL is changed.
    let error = unsafe {
        SetSecurityInfo(
            child.as_raw_handle(),
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &acl,
            std::ptr::null(),
        )
    };
    assert_eq!(error, 0, "set the test child's empty DACL");
}

/// Probe with a private thread token so the CI runner's debug privilege cannot bypass the empty DACL.
#[cfg(windows)]
fn probe_without_privileges(pid: u32) -> (u32, bool) {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, GetLastError},
        Security::{
            AdjustTokenPrivileges, ImpersonateSelf, RevertToSelf, SecurityImpersonation,
            TOKEN_ADJUST_PRIVILEGES,
        },
        System::Threading::{GetCurrentThread, OpenProcess, OpenThreadToken, PROCESS_SYNCHRONIZE},
    };

    // SAFETY: only this thread impersonates itself. The writable token handle comes from OpenThreadToken.
    unsafe {
        assert_ne!(ImpersonateSelf(SecurityImpersonation), 0);
        let mut token = null_mut();
        assert_ne!(
            OpenThreadToken(GetCurrentThread(), TOKEN_ADJUST_PRIVILEGES, 1, &mut token),
            0
        );
        let adjusted = AdjustTokenPrivileges(token, 1, null(), 0, null_mut(), null_mut());
        CloseHandle(token);
        assert_ne!(adjusted, 0);

        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        let error = if handle.is_null() {
            GetLastError()
        } else {
            CloseHandle(handle);
            ERROR_SUCCESS
        };
        let alive = studio_hook::sys::pid_alive(pid);
        assert_ne!(RevertToSelf(), 0);
        (error, alive)
    }
}

#[cfg(windows)]
#[test]
fn windows_process_lifetimes() {
    use std::{process::Command, time::Duration};
    use studio_hook::sys::{pid_alive, session_pid_alive};
    use studio_test_support::{Behaviour, fake};
    use studio_workbench::clock::now_ms;

    let dir = scratch("pid-alive");
    let mut exited = Command::new(fake(&dir, "exits", &Behaviour::default()))
        .spawn()
        .unwrap();
    exited.wait().unwrap(); // Keep the handle so this pid cannot be reassigned.
    let waits = Behaviour {
        wait: Duration::from_secs(60),
        ..Behaviour::default()
    };
    let before = now_ms() - 1000;
    let mut child = Command::new(fake(&dir, "waits", &waits)).spawn().unwrap();
    let pid = child.id();
    let live = pid_alive(pid);
    let same_process = session_pid_alive(pid, now_ms());
    let reused = session_pid_alive(pid, before);
    deny_process_access(&child);
    let probe = std::thread::spawn(move || probe_without_privileges(pid)).join();
    let still_live = child.try_wait().unwrap().is_none();
    child.kill().unwrap();
    child.wait().unwrap();
    let (error, inaccessible) = probe.unwrap();
    assert!(still_live, "the child must be running during the probe");
    assert_eq!(
        error,
        windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED,
        "opening the child"
    );
    let cases = [
        ("live", live, true),
        ("exited", pid_alive(exited.id()), false),
        ("access denied", inaccessible, true),
        ("pid zero", pid_alive(0u32), false),
        ("negative pid", pid_alive(-1i64), false),
        ("started by the observation", same_process, true),
        ("started after the observation", reused, false),
    ];
    let wrong: Vec<_> = cases
        .into_iter()
        .filter(|(_, got, want)| got != want)
        .collect();
    assert!(wrong.is_empty(), "wrong process checks: {wrong:?}");
}

//! Native Windows twin of the Unix settings FIFO in install.rs.
#![cfg(windows)]

use std::{
    fs, io,
    os::windows::{
        fs::symlink_file,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr, thread,
};
use studio_server::install::{install, uninstall};
use studio_test_support::fake::{Behaviour, fake};
use windows_sys::Win32::{
    Foundation::{ERROR_NO_DATA, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX},
    System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS},
};

/// Opening the link consumes the only connection, even if the caller ignores the open's result.
/// Close the server end on connection so a caller trying to read to EOF also finishes.
fn one_connection(settings: &Path) -> thread::JoinHandle<()> {
    let name = format!(r"\\.\pipe\plotkeeper-settings-{}", std::process::id());
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    // SAFETY: wide is NUL-terminated and lives through the call. Null selects default security.
    let raw = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            ptr::null(),
        )
    };
    assert_ne!(raw, INVALID_HANDLE_VALUE, "{}", io::Error::last_os_error());
    // SAFETY: CreateNamedPipeW gave us sole ownership of this valid handle.
    let pipe = unsafe { OwnedHandle::from_raw_handle(raw) };
    symlink_file(name, settings).unwrap();
    thread::spawn(move || {
        // SAFETY: pipe stays open through this synchronous call, which takes no OVERLAPPED.
        if unsafe { ConnectNamedPipe(pipe.as_raw_handle(), ptr::null_mut()) } == 0 {
            let error = io::Error::last_os_error();
            // The client can connect, and even close, before this thread starts waiting.
            assert!(
                matches!(
                    error.raw_os_error().and_then(|n| u32::try_from(n).ok()),
                    Some(ERROR_PIPE_CONNECTED | ERROR_NO_DATA)
                ),
                "{error}"
            );
        }
    })
}

// @law: install-never-opens-claude-settings
#[test]
fn claude_code_goes_through_claude_plugin_and_its_settings_file_is_never_opened() {
    let home = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    for name in ["plotkeeper-hook", "plotkeeper-answer"] {
        fake(tools.path(), name, &Behaviour::default());
    }
    fake(
        tools.path(),
        "claude",
        &Behaviour {
            stdout: "2.1.139 (Claude Code)\n".into(),
            ..Default::default()
        },
    );
    fs::create_dir(home.path().join(".claude")).unwrap();
    let settings = home.path().join(".claude/settings.json");
    let listener = one_connection(&settings);

    let path = Some(tools.path().as_os_str());
    let mut out = Vec::new();
    install(home.path(), tools.path(), path, "", &[], None, &mut out).unwrap();
    uninstall(home.path(), path, &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    for verb in ["install", "uninstall"] {
        assert!(
            text.contains(&format!(
                "Claude Code: claude plugin {verb} plotkeeper@plotkeeper"
            )),
            "{text}"
        );
    }
    assert!(settings.is_symlink());
    // The test must still be able to take the first connection through the settings path.
    let probe = fs::File::open(&settings);
    assert!(
        probe.is_ok(),
        "install or uninstall opened Claude settings: {probe:?}"
    );
    drop(probe);
    listener.join().unwrap();
}

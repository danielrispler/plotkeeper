//! The one "is this process alive" check (#548), beside the hook's other libc calls. The hook is the lowest crate
//! that needs it, so the server calls it from here.

/// Whether process `pid` exists: signal 0 only checks, it sends nothing. A process the user may not signal (`EPERM`)
/// exists all the same. Pid 0 and below name process groups, never one process, and a pid past `pid_t` names none.
#[cfg(unix)]
pub fn pid_alive(pid: impl TryInto<libc::pid_t>) -> bool {
    let Ok(pid @ 1..) = pid.try_into() else {
        return false;
    };
    // SAFETY: `kill` takes plain integers and touches no memory; signal 0 delivers no signal.
    unsafe {
        libc::kill(pid, 0) == 0
            || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

/// Whether the process seen by a session is still running. Unix checks its pid.
#[cfg(unix)]
pub fn session_pid_alive(pid: u32, _first_seen_ms: u64) -> bool {
    pid_alive(pid)
}

/// The answer hook also checks the server's heartbeat, so it needs only liveness.
#[cfg(windows)]
pub fn pid_alive(pid: impl TryInto<u32>) -> bool {
    pid.try_into().is_ok_and(|pid| windows_pid_alive(pid, None))
}

/// Whether the same Windows process is running that the hook first saw at `first_seen_ms`.
#[cfg(windows)]
pub fn session_pid_alive(pid: u32, first_seen_ms: u64) -> bool {
    windows_pid_alive(pid, (first_seen_ms != 0).then_some(first_seen_ms))
}

#[cfg(windows)]
fn windows_pid_alive(pid: u32, first_seen_ms: Option<u64>) -> bool {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::{ERROR_ACCESS_DENIED, FILETIME, GetLastError, WAIT_OBJECT_0},
        System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            WaitForSingleObject,
        },
    };
    let mut access = PROCESS_SYNCHRONIZE;
    if first_seen_ms.is_some() {
        access |= PROCESS_QUERY_LIMITED_INFORMATION;
    }
    // SAFETY: the call takes plain values and gives the caller ownership of a non-null handle.
    let handle = unsafe { OpenProcess(access, 0, pid) };
    if handle.is_null() {
        // SAFETY: no intervening system call has changed the thread's last error.
        return unsafe { GetLastError() == ERROR_ACCESS_DENIED };
    }
    // SAFETY: this handle came from the successful open above and has no other owner.
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    // SAFETY: the handle stays open and has SYNCHRONIZE access. An exited process is signalled.
    if unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) } == WAIT_OBJECT_0 {
        return false;
    }
    let Some(first_seen_ms) = first_seen_ms else {
        return true;
    };
    let [mut start, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the same handle has query access and each output points to a separate FILETIME.
    if unsafe {
        GetProcessTimes(
            handle.as_raw_handle(),
            &mut start,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    } == 0
    {
        return true; // An unknown start time is no evidence that the pid was reused.
    }
    // FILETIME counts 100 ns ticks since 1601. Hook timestamps count whole milliseconds since 1970.
    let ticks = u64::from(start.dwHighDateTime) << 32 | u64::from(start.dwLowDateTime);
    let started_ms = (ticks / 10_000).saturating_sub(11_644_473_600_000);
    started_ms <= first_seen_ms
}

#[cfg(test)]
mod tests {
    use super::pid_alive;

    #[test]
    fn this_process_is_alive_and_a_vanished_pid_is_not() {
        assert!(pid_alive(std::process::id()));
        // A child that has exited and been waited for.
        let dir = std::env::temp_dir().join(format!("plotkeeper-pid-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = studio_test_support::fake(&dir, "done", &Default::default());
        let mut child = std::process::Command::new(program).spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        std::fs::remove_dir_all(dir).ok();
        assert!(!pid_alive(pid));
    }

    // Unix only: Windows has no reserved pid for a root-owned init process.
    #[cfg(unix)]
    #[test]
    fn a_process_of_another_user_is_alive() {
        // launchd, or init: root's, so `kill` answers EPERM.
        assert!(pid_alive(1));
    }

    // Unix only: a pid past `pid_t`, which Windows lacks.
    #[cfg(unix)]
    #[test]
    fn pid_zero_a_negative_pid_and_a_pid_past_the_type_are_not_alive() {
        assert!(!pid_alive(0u32));
        assert!(!pid_alive(-1i64));
        assert!(!pid_alive(-i64::from(std::process::id())));
        assert!(!pid_alive(u32::MAX));
        assert!(!pid_alive(i64::MAX));
    }
}

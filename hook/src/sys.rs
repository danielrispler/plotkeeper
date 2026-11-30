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

/// On Windows, until #948 asks the process itself, every pid from 1 counts as alive, so a session ends by its
/// `SessionEnd` (or going stale) and never by its pid.
#[cfg(windows)]
pub fn pid_alive(pid: impl TryInto<u32>) -> bool {
    matches!(pid.try_into(), Ok(1..))
}

#[cfg(test)]
mod tests {
    use super::pid_alive;

    #[cfg(windows)]
    #[test]
    fn on_windows_every_pid_counts_as_alive() {
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "exit"])
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(pid_alive(pid), "a session ends by its SessionEnd only");
        assert!(!pid_alive(0u32));
        assert!(!pid_alive(-1i64));
    }

    // Unix only: it starts `true`, and on Windows a vanished pid still counts as alive (#948).
    #[cfg(unix)]
    #[test]
    fn this_process_is_alive_and_a_vanished_pid_is_not() {
        assert!(pid_alive(std::process::id()));
        // A child that has exited and been waited for.
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(!pid_alive(pid));
    }

    // Unix only: pid 1 is launchd or init, root's.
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

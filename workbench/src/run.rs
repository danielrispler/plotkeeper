//! The one process runner (#548, "One process runner in `studio-workbench`"): every `git` and `gh` the workspace
//! starts is built here, so none waits on a prompt nobody sees. Every wait on a child with a deadline goes through it:
//! [`run_until`] for a command whose output is read whole, [`run_logged`] for one whose output goes to a file (the
//! background runs' launcher and the micro-world checks, #568). Both leave no helper of a stopped command behind. The
//! one exception is a command whose output is read as it comes and cut short: the hook's untracked-file listing
//! (`hook/src/lib.rs`, `untracked_within`) is built here and waited on by its caller.

use std::{
    ffi::OsStr,
    fmt,
    io::{self, Read, Write},
    path::Path,
    process::{ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Output, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// Why a run gave no output to use.
#[derive(Debug)]
pub enum RunError {
    /// The program did not start, or its exit could not be read.
    Start(io::Error),
    /// It ran past this deadline, and it was killed with whatever it started.
    TimedOut(Duration),
    /// It exited non-zero: its status, and what it printed.
    Failed(Output),
}

/// What the command said went wrong: for a non-zero exit its trimmed stderr, or its status when it printed none.
impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunError::Start(error) => write!(f, "did not start: {error}"),
            RunError::TimedOut(deadline) => write!(f, "ran past {deadline:?}"),
            RunError::Failed(output) => match String::from_utf8_lossy(&output.stderr).trim() {
                "" => write!(f, "{}", output.status),
                said => f.write_str(said),
            },
        }
    }
}

impl std::error::Error for RunError {}

/// `git` in `dir`, to add arguments to. It takes no optional locks, so a read never holds `index.lock` against an
/// agent's commit (#27), and it fails where it would ask for a password or a passphrase.
pub fn git(dir: &Path) -> Command {
    let mut command = quiet(Command::new("git"), dir);
    command.arg("--no-optional-locks");
    command
}

/// `gh` in `dir`, to add arguments to: [`crate::gh_path`]'s, which never prompts, nor does the `git` it starts.
pub fn gh(dir: &Path) -> Command {
    gh_at(crate::gh_path(), dir)
}

/// [`gh`] with the `gh` at `program`.
pub fn gh_at(program: impl AsRef<OsStr>, dir: &Path) -> Command {
    quiet(Command::new(program), dir)
}

/// `command` in `dir` with no input and every prompt off. Both variables go to both programs: `gh` starts `git`.
fn quiet(mut command: Command, dir: &Path) -> Command {
    command
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null());
    command
}

/// Runs `command` with no input and returns its output when it exits 0 within `deadline`. It runs in a process group
/// of its own (on Windows a Job Object), and past the deadline the whole group is killed: the command and whatever it
/// started.
pub fn run_until(command: &mut Command, deadline: Duration) -> Result<Output, RunError> {
    run(command, None, deadline, &|| false)
}

/// [`run_until`], with `input` on the command's stdin.
pub fn run_until_with_input(
    command: &mut Command,
    input: &[u8],
    deadline: Duration,
) -> Result<Output, RunError> {
    run(command, Some(input), deadline, &|| false)
}

/// [`run_until`], for a caller that may stop waiting first: once `given_up` is true the group is killed as at the
/// deadline, and the run ends as [`RunError::TimedOut`].
pub fn run_until_unless(
    command: &mut Command,
    deadline: Duration,
    given_up: &dyn Fn() -> bool,
) -> Result<Output, RunError> {
    run(command, None, deadline, given_up)
}

fn run(
    command: &mut Command,
    input: Option<&[u8]>,
    deadline: Duration,
    given_up: &dyn Fn() -> bool,
) -> Result<Output, RunError> {
    let end = Instant::now() + deadline;
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = Tree::start(command, false).map_err(RunError::Start)?;
    let (stdin, stdout, stderr) = child.take_stdio();
    // Threads, so a command that reads no input cannot hold back the deadline, and one that fills one pipe while the
    // other is read cannot stall.
    if let (Some(input), Some(mut stdin)) = (input, stdin) {
        let input = input.to_vec();
        // A command that exits without reading its input closes the pipe: its exit status says what happened.
        thread::spawn(move || stdin.write_all(&input).ok());
    }
    let (send, read) = mpsc::channel();
    let pipes: [(bool, Option<Box<dyn Read + Send>>); 2] = [
        (true, stdout.map(|p| Box::new(p) as _)),
        (false, stderr.map(|p| Box::new(p) as _)),
    ];
    for (is_stdout, pipe) in pipes {
        let send = send.clone();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                // What was read before a failed read is still what the command printed.
                pipe.read_to_end(&mut bytes).ok();
            }
            // The receiver is gone only when the run has already ended.
            send.send((is_stdout, bytes)).ok();
        });
    }
    let status = wait_until(&mut child, end, given_up)
        .map_err(RunError::Start)?
        .ok_or(RunError::TimedOut(deadline))?;
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    // A helper the command left behind may hold the pipes open: it gets what is left of the deadline, and at least a
    // moment for the output of a command that exited right at it. Waited in slices, so a caller that gives up meanwhile
    // is not held to the deadline.
    let end = end.max(Instant::now() + Duration::from_millis(100));
    let mut pipes = 0;
    while pipes < 2 {
        let left = end.saturating_duration_since(Instant::now());
        match read.recv_timeout(left.min(Duration::from_millis(5))) {
            Ok((true, bytes)) => stdout = bytes,
            Ok((false, bytes)) => stderr = bytes,
            Err(_) if Instant::now() < end && !given_up() => continue,
            Err(_) => {
                child.kill();
                return Err(RunError::TimedOut(deadline));
            }
        }
        pipes += 1;
    }
    let output = Output {
        status,
        stdout,
        stderr,
    };
    if output.status.success() {
        Ok(output)
    } else {
        Err(RunError::Failed(output))
    }
}

/// A probe only needs the exit status. Only a failure to start is a refusal.
pub enum Probe {
    /// The probe could not start.
    Refused(io::Error),
    /// The process exited before its deadline.
    Exited(ExitStatus),
    /// The deadline elapsed and the process tree was killed.
    TimedOut,
    /// The process started but its status could not be read.
    WaitFailed(io::Error),
}

/// Runs a probe without a console window or any input or output, killing its tree at the deadline.
pub fn probe(command: &mut Command, deadline: Duration) -> Probe {
    let end = Instant::now() + deadline;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = match Tree::start(command, true) {
        Ok(child) => child,
        Err(e) => return Probe::Refused(e),
    };
    match wait_until(&mut child, end, &|| false) {
        Ok(Some(status)) => Probe::Exited(status),
        Ok(None) => Probe::TimedOut,
        Err(e) => Probe::WaitFailed(e),
    }
}

fn wait_until(
    child: &mut Tree,
    end: Instant,
    given_up: &dyn Fn() -> bool,
) -> io::Result<Option<ExitStatus>> {
    let mut nap = Duration::from_millis(1);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(Some(status)),
            Ok(None) => {}
            Err(error) => {
                child.kill();
                child.wait().ok();
                return Err(error);
            }
        }
        if Instant::now() >= end || given_up() {
            child.kill();
            // Reaped, so it is no zombie; a killed child's wait cannot fail in a way to act on.
            child.wait().ok();
            return Ok(None);
        }
        thread::sleep(nap);
        nap = (nap * 2).min(Duration::from_millis(5));
    }
}

/// `command` set to start in a process group of its own, so killing the group reaches whatever it starts.
#[cfg(unix)]
fn in_own_group(command: &mut Command) -> &mut Command {
    use std::os::unix::process::CommandExt;
    command.process_group(0)
}

/// A started command together with whatever it starts, to be killed as one: on Unix its process group, on Windows its
/// Job Object. Waiting is on the command alone, so a helper it leaves behind after a clean exit keeps running.
#[cfg(unix)]
struct Tree(std::process::Child);

/// A started command together with whatever it starts, to be killed as one: on Unix its process group, on Windows its
/// Job Object. Waiting is on the command alone, so a helper it leaves behind after a clean exit keeps running.
#[cfg(windows)]
struct Tree(Box<dyn process_wrap::std::ChildWrapper>);

#[cfg(unix)]
impl Tree {
    fn start(command: &mut Command, _hidden: bool) -> io::Result<Tree> {
        in_own_group(command).spawn().map(Tree)
    }

    fn take_stdio(&mut self) -> (Option<ChildStdin>, Option<ChildStdout>, Option<ChildStderr>) {
        (
            self.0.stdin.take(),
            self.0.stdout.take(),
            self.0.stderr.take(),
        )
    }

    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.0.try_wait()
    }

    fn wait(&mut self) -> io::Result<ExitStatus> {
        self.0.wait()
    }

    /// Kills the process group: the command and whatever it started.
    fn kill(&mut self) {
        if let Ok(group) = libc::pid_t::try_from(self.0.id()) {
            // SAFETY: `kill` takes no pointers. The group is the one [`in_own_group`] made for this child; its id stays
            // taken while the unreaped child or a process holding its output lives, so this signals no one else.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
    }
}

#[cfg(windows)]
impl Tree {
    /// Starts the command and its descendants in one Job Object. A hidden probe also kills the job on close.
    fn start(command: &mut Command, hidden: bool) -> io::Result<Tree> {
        use process_wrap::std::{CommandWrap, JobObject};
        let mut wrap = CommandWrap::from(std::mem::replace(command, Command::new("")));
        wrap.wrap(JobObject);
        if hidden {
            // JobObject combines its own flags with CreationFlags. A raw Command flag would be overwritten.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            wrap.wrap(process_wrap::std::CreationFlags(CREATE_NO_WINDOW))
                .wrap(process_wrap::std::KillOnDrop);
        }
        let started = wrap.spawn();
        *command = wrap.into_command();
        started.map(Tree)
    }

    fn take_stdio(&mut self) -> (Option<ChildStdin>, Option<ChildStdout>, Option<ChildStderr>) {
        (
            self.0.stdin().take(),
            self.0.stdout().take(),
            self.0.stderr().take(),
        )
    }

    /// The command's own exit: the wrapper's `try_wait` would wait for the whole job.
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.0.inner_mut().try_wait()
    }

    /// The command's own exit: the wrapper's `wait` would wait for the whole job.
    fn wait(&mut self) -> io::Result<ExitStatus> {
        self.0.inner_mut().wait()
    }

    /// Terminates the Job Object: the command and whatever it started.
    fn kill(&mut self) {
        // A job whose processes have all exited has nothing to kill.
        self.0.start_kill().ok();
    }
}

/// Runs `command`, with no input and its output wherever the caller set it (a file), until it exits within `deadline`:
/// its exit status, zero or not. It runs in a process group of its own. Past the deadline, or once `given_up` is true,
/// the whole group is killed and the run ends as [`RunError::TimedOut`]; when it exits, whatever it left running in its
/// group is killed too.
pub fn run_logged(
    command: &mut Command,
    deadline: Duration,
    given_up: &dyn Fn() -> bool,
) -> Result<ExitStatus, RunError> {
    run_logged_telling(command, deadline, given_up, &|_| {})
}

/// [`run_logged`], telling `spawned` the child's process id, which is also its process group's, right after it starts and
/// before it is waited on: for a caller that writes it down, so the group can be killed when the caller itself is killed.
///
/// On Windows it starts nothing and returns [`RunError::Start`]: its only callers, the background runs' launcher and
/// the micro-world checks, are refused there (#936, "Refusals").
#[cfg(windows)]
pub fn run_logged_telling(
    _command: &mut Command,
    _deadline: Duration,
    _given_up: &dyn Fn() -> bool,
    _spawned: &dyn Fn(u32),
) -> Result<ExitStatus, RunError> {
    Err(RunError::Start(io::Error::new(
        io::ErrorKind::Unsupported,
        "logged runs are unsupported on Windows",
    )))
}

/// [`run_logged`], telling `spawned` the child's process id, which is also its process group's, right after it starts and
/// before it is waited on: for a caller that writes it down, so the group can be killed when the caller itself is killed.
#[cfg(unix)]
pub fn run_logged_telling(
    command: &mut Command,
    deadline: Duration,
    given_up: &dyn Fn() -> bool,
    spawned: &dyn Fn(u32),
) -> Result<ExitStatus, RunError> {
    let end = Instant::now() + deadline;
    let mut child = in_own_group(command.stdin(Stdio::null()))
        .spawn()
        .map_err(RunError::Start)?;
    let group =
        libc::pid_t::try_from(child.id()).map_err(|e| RunError::Start(io::Error::other(e)))?;
    // SAFETY: `kill` takes no pointers. The group is the one made for this child above, and it is signalled only while
    // the child is unreaped, so its id names no one else.
    let kill_group = || unsafe { libc::kill(-group, libc::SIGKILL) };
    spawned(child.id());
    let mut nap = Duration::from_millis(1);
    loop {
        // SAFETY: an all-zero `siginfo_t` is a valid value of it: plain integers and a null pointer.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // Asked without reaping, so the group's id stays taken while what the child left behind is killed.
        // SAFETY: `info` is a `siginfo_t` that `waitid` writes into and that outlives the call.
        let asked = unsafe {
            libc::waitid(
                libc::P_PID,
                child.id(),
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        if asked != 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            kill_group();
            child.wait().ok();
            return Err(RunError::Start(error));
        }
        // SAFETY: `waitid` filled `info`, or left it zeroed when the child is still running.
        let exited = unsafe { info.si_pid() } != 0;
        if exited || Instant::now() >= end || given_up() {
            kill_group();
            let status = child.wait().map_err(RunError::Start)?;
            return if exited {
                Ok(status)
            } else {
                Err(RunError::TimedOut(deadline))
            };
        }
        thread::sleep(nap);
        nap = (nap * 2).min(Duration::from_millis(5));
    }
}

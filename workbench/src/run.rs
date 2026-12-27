//! The one process runner (#548, "One process runner in `studio-workbench`"): every `git` and `gh` the workspace
//! starts is built here, so none waits on a prompt nobody sees. Every wait on a child with a deadline goes through it:
//! [`run_until`] for a command whose output is read whole, [`run_logged`] for one whose output goes to a file (the
//! background runs' launcher and the micro-world checks, #568), and [`probe`] for one that starts nothing of its own and
//! is run for its exit status alone. The first two leave no helper of a stopped command behind. The one exception is a
//! command whose output is read as it comes and cut short: the hook's untracked-file listing (`hook/src/lib.rs`,
//! `untracked_within`) is built here and waited on by its caller.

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

/// Git's own values of settings that change the shape of a diff, a log, a search or a status, which plotkeeper parses, keeps
/// and sends. Not all of them: `core.quotePath`, `core.abbrev`, `log.date` and `log.decorate` still follow the user's config,
/// so a caller that reads what they change asks for its form with an argument.
const PLAIN: [&str; 26] = [
    "color.ui=false",
    "color.diff=false",
    "color.grep=false",
    "color.status=false",
    "diff.noprefix=false",
    "diff.mnemonicPrefix=false",
    "diff.srcPrefix=a/",
    "diff.dstPrefix=b/",
    "diff.context=3",
    "diff.interHunkContext=0",
    "diff.orderFile=/dev/null",
    "diff.relative=false",
    "diff.renames=true",
    "diff.submodule=short",
    "diff.suppressBlankEmpty=false",
    "format.pretty=medium",
    "grep.column=false",
    "grep.fullName=false",
    "grep.patternType=default",
    "i18n.logOutputEncoding=UTF-8",
    "log.diffMerges=separate",
    "log.follow=false",
    "log.showRoot=true",
    // It prints lines a `--format` did not ask for.
    "log.showSignature=false",
    "status.branch=false",
    "status.showUntrackedFiles=normal",
];

/// `git` in `dir`, to add arguments to. It takes no optional locks, so a read never holds `index.lock` against an
/// agent's commit (#27), and it fails where it would ask for a password or a passphrase. The settings of
/// [`PLAIN`] are Git's own whatever the user's config says. Arguments that may print a diff go through [`git_args`].
pub fn git(dir: &Path) -> Command {
    let mut command = quiet(Command::new("git"), dir);
    command
        .arg("--no-optional-locks")
        .env_remove("GIT_DIFF_OPTS");
    for setting in PLAIN {
        command.args(["-c", setting]);
    }
    command
}

/// [`git`] with `args`. A `diff`, a `show` or a `log` among them runs no program that the user set to show a file with:
/// `diff.external`, or a driver of `.gitattributes`, whose `textconv` prints the text of a file that Git holds encrypted.
/// No setting turns those off, so the subcommand gets a flag for each.
pub fn git_args(dir: &Path, args: &[&str]) -> Command {
    let mut command = git(dir);
    let mut at = 0;
    while args.get(at).is_some_and(|arg| arg.starts_with('-')) {
        at += if args[at] == "-c" { 2 } else { 1 };
    }
    let Some(subcommand) = args.get(at) else {
        command.args(args);
        return command;
    };
    command.args(&args[..=at]);
    if matches!(*subcommand, "diff" | "show" | "log") {
        command.args(["--no-ext-diff", "--no-textconv"]);
    }
    command.args(&args[at + 1..]);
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
    run(command, None, deadline, &|| false, true, &mut |_| {})
}

/// [`run_until`], with `input` on the command's stdin.
pub fn run_until_with_input(
    command: &mut Command,
    input: &[u8],
    deadline: Duration,
) -> Result<Output, RunError> {
    run_until_heard(command, input, deadline, &mut |_| {})
}

/// [`run_until_with_input`], telling `heard` each piece of the command's stdout as it comes, on the caller's thread. A
/// piece may end inside a line or a character.
pub fn run_until_heard(
    command: &mut Command,
    input: &[u8],
    deadline: Duration,
    heard: &mut dyn FnMut(&[u8]),
) -> Result<Output, RunError> {
    run(command, Some(input), deadline, &|| false, true, heard)
}

/// [`run_until_heard`], for a stdout too large to keep: only `heard` gets it, and the output returned holds none.
pub fn run_until_streamed(
    command: &mut Command,
    input: &[u8],
    deadline: Duration,
    heard: &mut dyn FnMut(&[u8]),
) -> Result<Output, RunError> {
    run(command, Some(input), deadline, &|| false, false, heard)
}

/// The text of each of `objects`, a `<commit>:<path>`, in order, read by one `git cat-file --batch` in `repo` within
/// `deadline`. None for each it did not give: one that is missing or no file, one whose name has a line break, and those
/// left when git stopped. It does not say which, so the caller asks for such a one by itself.
pub fn texts(repo: &Path, objects: &[String], deadline: Duration) -> Vec<Option<String>> {
    // Git reads a name a line, and drops a return before the break.
    let one_line = |object: &&String| !object.contains(['\n', '\r']);
    let input: String = objects
        .iter()
        .filter(one_line)
        .flat_map(|object| [object, "\n"])
        .collect();
    if input.is_empty() {
        return vec![None; objects.len()];
    }
    let mut printed = Vec::new();
    // What git printed before it failed or was stopped still counts.
    run_until_streamed(
        git(repo).args(["cat-file", "--batch"]),
        input.as_bytes(),
        deadline,
        &mut |piece| printed.extend_from_slice(piece),
    )
    .ok();
    let mut left = printed.as_slice();
    objects
        .iter()
        .map(|object| one_line(&object).then(|| next_text(&mut left)).flatten())
        .collect()
}

/// Takes the next answer of `git cat-file --batch` off `left`: `<id> <type> <size>`, the content and a line break, or one
/// line that ends in no size for an object git does not have. The text of a whole file; none for anything else.
fn next_text(left: &mut &[u8]) -> Option<String> {
    let end = left.iter().position(|byte| *byte == b'\n')?;
    let header = String::from_utf8_lossy(&left[..end]);
    *left = &left[end + 1..];
    let mut fields = header.rsplit(' ');
    let size: usize = fields.next()?.parse().ok()?;
    let Some(content) = left.get(..size) else {
        *left = &[];
        return None;
    };
    *left = left.get(size + 1..).unwrap_or_default();
    (fields.next() == Some("blob")).then(|| String::from_utf8_lossy(content).into_owned())
}

/// [`run_until`], with `input` on the command's stdin when given, for a caller that may stop waiting first: once `given_up` is true the group is killed as at the
/// deadline, and the run ends as [`RunError::TimedOut`].
pub fn run_until_unless(
    command: &mut Command,
    input: Option<&[u8]>,
    deadline: Duration,
    given_up: &dyn Fn() -> bool,
) -> Result<Output, RunError> {
    run(command, input, deadline, given_up, true, &mut |_| {})
}

fn run(
    command: &mut Command,
    input: Option<&[u8]>,
    deadline: Duration,
    given_up: &dyn Fn() -> bool,
    keep_stdout: bool,
    heard: &mut dyn FnMut(&[u8]),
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
    let mut child = Tree::start(command).map_err(RunError::Start)?;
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
    for (is_stdout, mut pipe) in pipes {
        let send = send.clone();
        thread::spawn(move || {
            let mut piece = vec![0; 64 << 10];
            while let Some(pipe) = &mut pipe {
                match pipe.read(&mut piece) {
                    Ok(0) => break,
                    Ok(n) if send.send((is_stdout, Some(piece[..n].to_vec()))).is_ok() => {}
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    // The run has already ended, or the read failed: what was read before is still what the command printed.
                    _ => break,
                }
            }
            send.send((is_stdout, None)).ok();
        });
    }
    let (mut stdout, mut stderr, mut open) = (Vec::new(), Vec::new(), 2);
    // Keeps a piece, or says that its pipe ended.
    let mut ended = |(is_stdout, piece): (bool, Option<Vec<u8>>)| {
        let Some(piece) = piece else { return true };
        if is_stdout {
            heard(&piece);
            if keep_stdout {
                stdout.extend(piece);
            }
        } else {
            stderr.extend(piece);
        }
        false
    };
    let mut nap = Duration::from_millis(1);
    let status = loop {
        for piece in read.try_iter() {
            open -= i32::from(ended(piece));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                child.kill();
                return Err(RunError::Start(error));
            }
        }
        if Instant::now() >= end || given_up() {
            child.kill();
            // Reaped, so it is no zombie; a killed child's wait cannot fail in a way to act on.
            child.wait().ok();
            return Err(RunError::TimedOut(deadline));
        }
        thread::sleep(nap);
        nap = (nap * 2).min(Duration::from_millis(5));
    };
    // A helper the command left behind may hold the pipes open: it gets what is left of the deadline, and at least a
    // moment for the output of a command that exited right at it. Waited in slices, so a caller that gives up meanwhile
    // is not held to the deadline.
    let end = end.max(Instant::now() + Duration::from_millis(100));
    while open > 0 {
        let left = end.saturating_duration_since(Instant::now());
        match read.recv_timeout(left.min(Duration::from_millis(5))) {
            Ok(piece) => open -= i32::from(ended(piece)),
            Err(_) if Instant::now() < end && !given_up() => {}
            Err(_) => {
                child.kill();
                return Err(RunError::TimedOut(deadline));
            }
        }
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

/// How a [`probe`] ended. Only a failure to start is a refusal.
pub enum Probe {
    /// The probe could not start.
    Refused(io::Error),
    /// The process exited before its deadline.
    Exited(ExitStatus),
    /// The deadline elapsed and the process was killed.
    TimedOut,
    /// The process started but its status could not be read.
    WaitFailed(io::Error),
}

/// Runs `command`, which starts nothing of its own, for its exit status: with no input, output or console window, and
/// killed at the deadline. It gets no group or Job Object, since killing it alone is enough.
pub fn probe(command: &mut Command, deadline: Duration) -> Probe {
    let end = Instant::now() + deadline;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let started = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match started {
        Ok(child) => child,
        Err(e) => return Probe::Refused(e),
    };
    let failed = loop {
        match child.try_wait() {
            Ok(Some(status)) => return Probe::Exited(status),
            Ok(None) if Instant::now() >= end => break Probe::TimedOut,
            Ok(None) => thread::sleep(Duration::from_millis(5)),
            Err(e) => break Probe::WaitFailed(e),
        }
    };
    // Reaped, so it is no zombie; a killed child's wait cannot fail in a way to act on.
    child.kill().ok();
    child.wait().ok();
    failed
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
struct Tree(std::process::Child, std::os::windows::io::OwnedHandle);

#[cfg(unix)]
impl Tree {
    fn start(command: &mut Command) -> io::Result<Tree> {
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
    /// Starts `command` in a Job Object of its own, which whatever it starts joins too. The job is not killed when
    /// its handle closes, so a helper left behind after a clean exit keeps running, as on Unix.
    fn start(command: &mut Command) -> io::Result<Tree> {
        Tree::spawn(command, false)
    }

    /// [`Tree::start`], with a job that is killed once no process holds it: when this process ends, or the tree is dropped.
    fn start_killed_with_caller(command: &mut Command) -> io::Result<Tree> {
        Tree::spawn(command, true)
    }

    /// The command runs from its first moment and joins its job right after. Started suspended until it has joined, it
    /// would stay suspended for good when this process is killed in between, as an agent that ends kills our hook. The
    /// price is that instant: what the command starts before it has joined is in no job, and a command whose caller is
    /// killed in it runs on alone. A program loads for milliseconds before it can start anything, so this takes a caller
    /// that is held up right there.
    fn spawn(command: &mut Command, kill_on_close: bool) -> io::Result<Tree> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        // Made first, so nothing else stands between the start and the joining.
        let job = job(kill_on_close)?;
        let mut child = command.spawn()?;
        // SAFETY: both handles are open as long as `job` and `child`.
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
            let error = io::Error::last_os_error();
            // Windows refuses a process that has exited, or is about to: that one ran as asked.
            let end = Instant::now() + Duration::from_millis(100);
            while !matches!(child.try_wait(), Ok(Some(_))) {
                if Instant::now() >= end {
                    child.kill().ok();
                    child.wait().ok();
                    return Err(error);
                }
                thread::sleep(Duration::from_millis(1));
            }
        }
        Ok(Tree(child, job))
    }

    /// Waits until the command and every other process of the job have exited, after a [`Tree::kill`].
    fn empty(&mut self) {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation,
            QueryInformationJobObject,
        };
        // The job counts a process out a moment before its files are let go. A killed child's wait cannot fail in a way
        // to act on.
        self.0.wait().ok();
        loop {
            let mut counts = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            // SAFETY: the job's handle is open as long as `self`, and `counts` is the structure this class fills, with its size.
            let read = unsafe {
                QueryInformationJobObject(
                    self.1.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    (&raw mut counts).cast(),
                    size_of_val(&counts) as u32,
                    std::ptr::null_mut(),
                )
            };
            // A killed job's count cannot fail in a way to act on.
            if read == 0 || counts.ActiveProcesses == 0 {
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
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

    /// Terminates the Job Object: the command and whatever it started.
    fn kill(&mut self) {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        // SAFETY: the job's handle is open as long as `self`. A job whose processes have all exited has nothing to kill.
        unsafe { TerminateJobObject(self.1.as_raw_handle(), 1) };
    }
}

/// A new Job Object, killed once its last handle closes or not.
#[cfg(windows)]
fn job(kill_on_close: bool) -> io::Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    // SAFETY: no attributes and no name; the handle is owned here alone once it is checked.
    let job = unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        OwnedHandle::from_raw_handle(job)
    };
    if kill_on_close {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the job's handle is open as long as `job`, and `limits` is the structure this class takes, with its size.
        let set = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(job)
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

/// [`run_logged`], telling `spawned` the child's process id right after it starts and before it is waited on. On Windows
/// the child runs in a Job Object that is killed when this process ends, however it ends, so nothing a run started
/// outlives the caller, but for the instant before the child joins it; past the deadline, at a give-up or at the child's exit, the job is killed and emptied before this
/// returns.
#[cfg(windows)]
pub fn run_logged_telling(
    command: &mut Command,
    deadline: Duration,
    given_up: &dyn Fn() -> bool,
    spawned: &dyn Fn(u32),
) -> Result<ExitStatus, RunError> {
    let end = Instant::now() + deadline;
    let mut child =
        Tree::start_killed_with_caller(command.stdin(Stdio::null())).map_err(RunError::Start)?;
    spawned(child.0.id());
    let mut nap = Duration::from_millis(1);
    loop {
        let exited = match child.try_wait() {
            Ok(exited) => exited,
            Err(error) => {
                child.kill();
                child.empty();
                return Err(RunError::Start(error));
            }
        };
        if exited.is_some() || Instant::now() >= end || given_up() {
            child.kill();
            child.empty();
            return exited.ok_or(RunError::TimedOut(deadline));
        }
        thread::sleep(nap);
        nap = (nap * 2).min(Duration::from_millis(5));
    }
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

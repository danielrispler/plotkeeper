//! Seam 4 (#548, Testing Decisions): the process runner, with real children. A fake `git` on `PATH` records what it was
//! started with; the Rust fake stands in for a command that hangs, fails or leaves a helper behind, on every platform
//! (#940).

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use studio_test_support::{Behaviour, Helper, helper_pid, running};
#[cfg(unix)]
use studio_workbench::run::run_logged_telling;
use studio_workbench::run::{
    RunError, gh_at, git, git_args, run_logged, run_until, run_until_heard, run_until_streamed,
    run_until_unless, run_until_with_input, texts,
};

/// Long enough for a loaded machine to start a fake; far short of [`LONG`].
const SOON: Duration = Duration::from_secs(2);
const AMPLE: Duration = Duration::from_secs(30);
/// Far past every deadline here: a command or helper that waits this long ends in time only when it is killed.
const LONG: Duration = Duration::from_secs(20);

/// A program `name` in `dir` that records its arguments, folder, environment and stdin.
fn fake(dir: &Path, name: &str) -> std::path::PathBuf {
    studio_test_support::fake(
        dir,
        name,
        &studio_test_support::Behaviour {
            record: true,
            ..Default::default()
        },
    )
}

fn only_call(fake: &Path) -> studio_test_support::Call {
    let mut calls = studio_test_support::calls(fake);
    assert_eq!(calls.len(), 1, "{calls:?}");
    calls.remove(0)
}

/// A program `name` in `dir` that acts out `behaviour`.
fn acting(dir: &Path, name: &str, behaviour: &Behaviour) -> PathBuf {
    studio_test_support::fake(dir, name, behaviour)
}

/// A command in `dir` that starts a helper waiting `helper_waits`, which holds the command's output or not, then waits
/// `waits` itself and exits 0.
fn leaving_a_helper(
    dir: &Path,
    holds_output: bool,
    helper_waits: Duration,
    waits: Duration,
) -> PathBuf {
    let helper = acting(
        dir,
        "helper",
        &Behaviour {
            wait: helper_waits,
            ..Default::default()
        },
    );
    acting(
        dir,
        "command",
        &Behaviour {
            wait: waits,
            helper: Some(Helper {
                program: helper,
                holds_output,
            }),
            ..Default::default()
        },
    )
}

/// The id of the helper `command` started, which it writes down right after starting it.
fn helper_of(command: &Path) -> u32 {
    helper_pid(command).expect("the command started no helper")
}

/// Whether process `pid` is gone within two seconds: a killed process is gone once it has exited, or on Unix once its
/// parent reaps it.
fn goes(pid: u32) -> bool {
    (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(10));
        !running(pid)
    })
}

/// This test program again, running only `test`, whose own start sees `folder` in [`CALLER`] and plays the caller there.
#[cfg(windows)]
fn caller(test: &str, folder: &Path) -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(CALLER, folder)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap()
}

#[cfg(windows)]
const CALLER: &str = "PLOTKEEPER_TEST_CALLER";

/// Kills `caller`, which must still be playing its part.
#[cfg(windows)]
fn kill(mut caller: std::process::Child) {
    caller.kill().unwrap();
    assert_eq!(caller.wait().unwrap().code(), Some(1), "it ended by itself");
}

/// As when an agent that ends kills our hook while it starts a `git`. A `git` left suspended would hold the caller's
/// output open for good; one that runs ends by itself.
// Windows only: a Unix child is never suspended.
#[cfg(windows)]
#[test]
fn a_caller_killed_while_it_starts_a_command_leaves_nothing_suspended() {
    use std::io::Read;
    if let Some(folder) = std::env::var_os(CALLER) {
        println!("starting");
        loop {
            run_until(git(Path::new(&folder)).arg("--version"), AMPLE).unwrap();
        }
    }
    let dir = tempfile::tempdir().unwrap();
    // Each kill lands at another moment of a start: started suspended, about one in two left a `git` behind.
    for round in 0..20 {
        let mut caller = caller(
            "run::a_caller_killed_while_it_starts_a_command_leaves_nothing_suspended",
            dir.path(),
        );
        let mut output = caller.stdout.take().unwrap();
        let mut said = Vec::new();
        while !said.ends_with(b"starting") {
            let mut byte = [0];
            output.read_exact(&mut byte).unwrap();
            said.extend(byte);
        }
        std::thread::sleep(Duration::from_millis(round * 3));
        kill(caller);
        let (ended, end) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            output.read_to_end(&mut Vec::new()).ok();
            ended.send(()).ok();
        });
        assert!(
            end.recv_timeout(LONG).is_ok(),
            "round {round}: a git it started still holds its output"
        );
    }
}

// Windows only: on Unix a killed caller's group is killed by whoever finds the run dead (#910).
#[cfg(windows)]
#[test]
fn a_logged_run_dies_with_the_process_that_runs_it() {
    if let Some(folder) = std::env::var_os(CALLER) {
        let command = leaving_a_helper(Path::new(&folder), false, LONG, LONG);
        run_logged(&mut Command::new(command), AMPLE, &|| false).unwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let caller = caller(
        "run::a_logged_run_dies_with_the_process_that_runs_it",
        dir.path(),
    );
    let command = dir
        .path()
        .join("command")
        .with_extension(std::env::consts::EXE_EXTENSION);
    let end = Instant::now() + LONG;
    let helper = loop {
        if let Some(helper) = helper_pid(&command) {
            break helper;
        }
        assert!(Instant::now() < end, "the run started no helper");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(running(helper));
    kill(caller);
    assert!(goes(helper), "the helper {helper} outlived the caller");
}

#[test]
fn a_git_never_prompts_takes_no_optional_locks_and_reads_no_input() {
    let tools = tempfile::tempdir().unwrap();
    let git_fake = fake(tools.path(), "git");
    let dir = tempfile::tempdir().unwrap();
    let path = std::env::join_paths(
        std::iter::once(tools.path().to_path_buf())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();

    run_until(
        git(dir.path())
            .env("PATH", path)
            .args(["status", "--short"]),
        AMPLE,
    )
    .unwrap();

    let call = only_call(&git_fake);
    assert_eq!(call.args[0], "--no-optional-locks");
    assert_eq!(call.args[call.args.len() - 2..], ["status", "--short"]);
    assert_eq!(call.env["GIT_TERMINAL_PROMPT"], "0");
    assert_eq!(call.env["GH_PROMPT_DISABLED"], "1");
    assert_eq!(call.stdin, "");
    let here = dir.path().canonicalize().unwrap();
    assert_eq!(call.cwd, here.display().to_string());
}

/// Each setting here changes what a plain `git` prints for the arguments beside it; the runner's prints the same with it as
/// without.
#[test]
#[allow(clippy::too_many_lines, reason = "a table of settings, one per row")]
fn what_git_prints_does_not_follow_the_users_config() {
    let dir = tempfile::tempdir().unwrap();
    // A folder of the repository, as some settings make names relative to it.
    let folder = dir.path().join("in");
    std::fs::create_dir(&folder).unwrap();
    let make = |args: &[&str]| studio_test_support::git(&folder, args);
    make(&["init", "-q", "-b", "main", ".."]);
    let write = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
    let lines = (0..20).map(|n| format!("{n} same\n\n"));
    let lines = lines.collect::<String>();
    write("../.gitattributes", "*.locked diff=locked\n");
    write("../a.txt", "one\n");
    write("a.locked", "sealed one\n");
    write("b.txt", &lines);
    write("z.txt", "one\n");
    make(&["add", ".."]);
    let submodule_at = |digit: &str| {
        let entry = format!("160000,{},in/sub", digit.repeat(40));
        make(&["update-index", "--add", "--cacheinfo", &entry]);
    };
    submodule_at("1");
    make(&["commit", "-qm", "One é"]);
    make(&["tag", "one"]);
    write("../a.txt", "two\n");
    write("a.locked", "sealed two\n");
    write(
        "b.txt",
        &lines
            .replace("9 same", "9 other")
            .replace("4 same", "4 other"),
    );
    make(&["mv", "z.txt", "moved.txt"]);
    make(&["add", ".."]);
    submodule_at("2");
    make(&["commit", "-qm", "Two é"]);
    make(&["tag", "two"]);
    make(&["checkout", "-qb", "side", "one"]);
    write("side.txt", "one\n");
    make(&["add", "side.txt"]);
    make(&["commit", "-qm", "Side"]);
    make(&["checkout", "-q", "main"]);
    make(&["merge", "-q", "--no-edit", "side"]);
    // A signature that no program can read, which `gpg.program` complains of.
    let signed = make(&["cat-file", "commit", "two"]).replacen(
        "\n\n",
        "\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n none\n -----END PGP SIGNATURE-----\n\n",
        1,
    );
    write("../.git/signed", &signed);
    make(&[
        "tag",
        "signed",
        &make(&["hash-object", "-t", "commit", "-w", "../.git/signed"]),
    ]);
    write("b.txt", "not committed\n");
    write("new.txt", "not added\n");
    let config = dir.path().join(".git/users-config");
    let printed = |plain: bool, args: &[&str]| {
        let mut command = if plain {
            let mut command = Command::new("git");
            command.current_dir(&folder).args(args);
            command
        } else {
            git_args(&folder, args)
        };
        command
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &config);
        // An exit of 1, for a pattern that finds nothing, prints nothing.
        run_until(&mut command, AMPLE).map_or_else(|_| Vec::new(), |out| out.stdout)
    };
    let (mut follow, mut idle) = (Vec::new(), Vec::new());
    let diff: &[&str] = &["diff", "-M", "one", "two"];
    let log: &[&str] = &["log", "-p", "two"];
    let grep: &[&str] = &["grep", "-n", "4 oth", "two"];
    for (setting, args) in [
        ("[color]\nui = always", diff),
        ("[color]\ndiff = always", log),
        ("[color]\ngrep = always", grep),
        ("[color]\nstatus = always", &["status", "--short"]),
        ("[diff]\nexternal = echo", diff),
        ("[diff \"locked\"]\ncommand = echo", diff),
        ("[diff \"locked\"]\ntextconv = echo opened", diff),
        (
            "[diff \"locked\"]\ntextconv = echo opened",
            &["-c", "gc.auto=0", "log", "-p", "two"],
        ),
        (
            "[diff \"locked\"]\ntextconv = echo opened",
            &["--literal-pathspecs", "show", "two"],
        ),
        ("[diff]\nnoprefix = true", diff),
        ("[diff]\nmnemonicPrefix = true", &["diff"]),
        ("[diff]\nsrcPrefix = from/", diff),
        ("[diff]\ndstPrefix = to/", diff),
        ("[diff]\ncontext = 0", diff),
        ("[diff]\ninterHunkContext = 9", diff),
        ("[diff]\norderFile = .git/order", diff),
        ("[diff]\nrenames = false", &["show", "--name-status", "two"]),
        ("[diff]\nsubmodule = log", diff),
        ("[diff]\nsuppressBlankEmpty = true", diff),
        ("[diff]\nrelative = true", diff),
        ("[log]\ndiffMerges = combined", &["log", "-m", "-p", "-1"]),
        ("[log]\nshowRoot = false", log),
        (
            "[gpg]\nprogram = git\n[log]\nshowSignature = true",
            &["log", "-1", "--format=%s", "signed"],
        ),
        (
            "[log]\nfollow = true",
            &["log", "--format=%s", "two", "--", "moved.txt"],
        ),
        ("[format]\npretty = oneline", log),
        (
            "[i18n]\nlogOutputEncoding = latin1",
            &["log", "--format=%s"],
        ),
        ("[grep]\ncolumn = true", grep),
        ("[grep]\nfullName = true", grep),
        ("[status]\nbranch = true", &["status", "--short"]),
        ("[status]\nshowUntrackedFiles = no", &["status", "--short"]),
        (
            "[grep]\npatternType = fixed",
            &["grep", "-n", "4 o.h", "two"],
        ),
    ] {
        std::fs::write(dir.path().join(".git/order"), "in/moved.txt\n").unwrap();
        std::fs::write(&config, "").unwrap();
        let bare = printed(true, args);
        assert!(!bare.is_empty(), "{args:?}");
        let mut same = printed(false, args) == bare;
        std::fs::write(&config, setting).unwrap();
        same &= printed(false, args) == bare;
        if printed(true, args) == bare {
            idle.push(setting);
        }
        if !same {
            follow.push((setting, args));
        }
    }
    assert!(
        idle.is_empty(),
        "these change nothing in a plain git: {idle:#?}"
    );
    assert!(follow.is_empty(), "{follow:#?}");

    std::fs::write(&config, "").unwrap();
    let bare = printed(true, diff);
    // SAFETY: nextest runs each test in its own process, and no other thread runs.
    unsafe { std::env::set_var("GIT_DIFF_OPTS", "--unified=0") };
    assert_ne!(
        printed(true, diff),
        bare,
        "it changes nothing in a plain git"
    );
    assert_eq!(printed(false, diff), bare);
}

#[test]
fn a_gh_never_prompts_and_neither_does_the_git_it_starts() {
    let tools = tempfile::tempdir().unwrap();
    let gh = fake(tools.path(), "gh");
    let dir = tempfile::tempdir().unwrap();

    run_until(gh_at(&gh, dir.path()).args(["pr", "list"]), AMPLE).unwrap();

    let call = only_call(&gh);
    assert_eq!(call.args, ["pr", "list"]);
    assert_eq!(call.env["GH_PROMPT_DISABLED"], "1");
    assert_eq!(call.env["GIT_TERMINAL_PROMPT"], "0");
    assert_eq!(call.stdin, "");
}

#[test]
fn input_reaches_the_commands_stdin() {
    let tools = tempfile::tempdir().unwrap();
    let gh = fake(tools.path(), "gh");

    run_until_with_input(gh_at(&gh, tools.path()).arg("api"), b"the body\n", AMPLE).unwrap();

    assert_eq!(only_call(&gh).stdin, "the body\n");
}

#[test]
fn output_is_heard_while_the_command_still_runs() {
    let dir = tempfile::tempdir().unwrap();
    let wait = Duration::from_secs(1);
    let behaviour = Behaviour {
        stdout: "the first words".into(),
        wait,
        ..Default::default()
    };
    let program = studio_test_support::fake(dir.path(), "slow", &behaviour);
    let (mut heard, mut heard_at) = (Vec::new(), None);

    let output = run_until_heard(&mut Command::new(&program), b"", AMPLE, &mut |piece| {
        heard.extend_from_slice(piece);
        heard_at = Some(Instant::now());
    })
    .unwrap();

    assert!(
        heard_at.unwrap().elapsed() > wait / 2,
        "heard only at the end"
    );
    assert_eq!(heard, b"the first words");
    assert_eq!(output.stdout, heard, "and whole when it ends");

    let mut streamed = Vec::new();
    let output = run_until_streamed(&mut Command::new(&program), b"", AMPLE, &mut |piece| {
        streamed.extend_from_slice(piece);
    })
    .unwrap();
    assert_eq!(
        (streamed, output.stdout),
        (heard, Vec::new()),
        "or only heard"
    );
}

#[test]
fn one_git_gives_the_texts_there_are_and_leaves_out_the_rest() {
    let (dir, _) = studio_test_support::repo();
    let root = dir.path();
    // More than a pipe holds, so the reading and the feeding have to go on together.
    let long = "a line\n".repeat(40_000);
    for (file, text) in [
        ("folder/plain", "one\n\ntwo\n\n"),
        ("a name 7", "spaces\n"),
        ("empty", ""),
        ("long", &long),
        ("lost", "its object goes\n"),
    ] {
        let file = root.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    studio_test_support::git(root, &["add", "-A"]);
    studio_test_support::git(root, &["commit", "-qm", "Files"]);
    let lost = studio_test_support::git(root, &["rev-parse", "HEAD:lost"]);
    std::fs::remove_file(root.join(".git/objects").join(&lost[..2]).join(&lost[2..])).unwrap();
    let cases = [
        ("HEAD:folder/plain", Some("one\n\ntwo\n\n")),
        ("HEAD:missing", None),
        ("HEAD:not here blob 5", None),
        ("HEAD:folder", None),
        ("HEAD:a name 7", Some("spaces\n")),
        ("HEAD:empty\nHEAD:long", None),
        // Git would drop the return and give another file.
        ("HEAD:empty\r", None),
        ("HEAD:lost", None),
        ("HEAD:empty", Some("")),
        ("nowhere:empty", None),
        ("HEAD:long", Some(long.as_str())),
    ];
    let objects = cases.map(|(object, _)| object.to_string());

    let read = texts(root, &objects, AMPLE);

    assert_eq!(read.len(), cases.len());
    for ((object, expected), text) in cases.iter().zip(&read) {
        assert!(text.as_deref() == *expected, "{object:?}");
    }
    let outside = tempfile::tempdir().unwrap();
    assert_eq!(texts(outside.path(), &objects[..2], AMPLE), [None, None]);
}

#[test]
fn a_deadline_kills_the_whole_process_tree() {
    let dir = tempfile::tempdir().unwrap();
    // The helper holds the command's output open, as a credential helper or a filter would.
    let command = leaving_a_helper(dir.path(), true, LONG, LONG);
    let started = Instant::now();

    let ended = run_until(&mut Command::new(&command), SOON);

    assert!(
        matches!(ended, Err(RunError::TimedOut(limit)) if limit == SOON),
        "{ended:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(10));
    let helper = helper_of(&command);
    assert!(goes(helper), "the helper {helper} outlived the deadline");
}

#[test]
fn a_helper_that_outlives_the_command_cannot_hold_the_run_past_its_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let command = leaving_a_helper(dir.path(), true, LONG, Duration::ZERO);
    let started = Instant::now();

    let ended = run_until(&mut Command::new(&command), SOON);

    assert!(matches!(ended, Err(RunError::TimedOut(_))), "{ended:?}");
    assert!(started.elapsed() < Duration::from_secs(10));
    let helper = helper_of(&command);
    assert!(goes(helper), "the helper {helper} outlived the deadline");
}

#[test]
fn a_helper_left_behind_by_a_clean_exit_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    // Long enough to outlive the run and the watch on a loaded machine: a 5 s helper ran out on CI's macOS while
    // the run was still ending. Nothing kills it; it holds no output, so it exits on its own later.
    let command = leaving_a_helper(dir.path(), false, LONG, Duration::ZERO);

    let ended = run_until(&mut Command::new(&command), AMPLE);

    assert!(ended.is_ok(), "{ended:?}");
    let helper = helper_of(&command);
    // Watched as long as a killed one takes to go: until reaped, a killed one still counts as running.
    assert!(
        !goes(helper),
        "the helper {helper} was killed after a clean exit"
    );
}

#[test]
fn a_run_given_up_ends_at_once_as_timed_out() {
    let dir = tempfile::tempdir().unwrap();
    let command = acting(
        dir.path(),
        "command",
        &Behaviour {
            wait: LONG,
            ..Default::default()
        },
    );
    let started = Instant::now();

    let ended = run_until_unless(&mut Command::new(command), None, AMPLE, &|| true);

    assert!(matches!(ended, Err(RunError::TimedOut(_))), "{ended:?}");
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_run_given_up_while_a_helper_holds_its_output_ends_before_its_deadline() {
    let dir = tempfile::tempdir().unwrap();
    // The command exits at once; its helper holds the pipes until it is killed.
    let command = leaving_a_helper(dir.path(), true, LONG, Duration::ZERO);
    let started = Instant::now();
    // Given up only once the helper has started, so a slow start cannot end the run before it.
    let given_up =
        || helper_pid(&command).is_some() && started.elapsed() > Duration::from_millis(300);

    let ended = run_until_unless(&mut Command::new(&command), None, AMPLE, &given_up);

    assert!(matches!(ended, Err(RunError::TimedOut(_))), "{ended:?}");
    assert!(started.elapsed() < Duration::from_secs(10));
    let helper = helper_of(&command);
    assert!(goes(helper), "the helper {helper} outlived the run");
}

#[test]
fn a_program_that_is_not_there_failed_to_start() {
    let ended = run_until(&mut Command::new("/no/such/program"), AMPLE);

    let Err(RunError::Start(error)) = &ended else {
        panic!("{ended:?}");
    };
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    let said = ended.unwrap_err().to_string();
    assert!(said.starts_with("did not start: "), "{said}");
}

#[test]
fn a_run_past_its_deadline_timed_out() {
    let dir = tempfile::tempdir().unwrap();
    let command = acting(
        dir.path(),
        "command",
        &Behaviour {
            wait: LONG,
            ..Default::default()
        },
    );
    let limit = Duration::from_millis(200);

    let ended = run_until(&mut Command::new(command), limit);

    assert!(
        matches!(ended, Err(RunError::TimedOut(l)) if l == limit),
        "{ended:?}"
    );
    assert_eq!(ended.unwrap_err().to_string(), "ran past 200ms");
}

#[test]
fn a_non_zero_exit_failed_with_its_status_and_what_it_printed() {
    let dir = tempfile::tempdir().unwrap();
    let command = acting(
        dir.path(),
        "command",
        &Behaviour {
            stdout: "partial\n".into(),
            stderr: " the reason \n".into(),
            code: 3,
            ..Default::default()
        },
    );

    let ended = run_until(&mut Command::new(command), AMPLE);

    let Err(RunError::Failed(output)) = &ended else {
        panic!("{ended:?}");
    };
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(output.stdout, b"partial\n");
    assert_eq!(output.stderr, b" the reason \n");
    assert_eq!(ended.unwrap_err().to_string(), "the reason");
}

#[test]
fn a_silent_non_zero_exit_says_its_status() {
    let dir = tempfile::tempdir().unwrap();
    let command = acting(
        dir.path(),
        "command",
        &Behaviour {
            code: 3,
            ..Default::default()
        },
    );

    let ended = run_until(&mut Command::new(command), AMPLE);

    // std's own words for the status on each platform.
    let status = if cfg!(windows) {
        "exit code: 3"
    } else {
        "exit status: 3"
    };
    assert_eq!(ended.unwrap_err().to_string(), status);
}

#[test]
fn a_zero_exit_gives_both_streams_however_much_they_hold() {
    let dir = tempfile::tempdir().unwrap();
    // More than a pipe holds on each stream: neither stalls the other.
    let command = acting(
        dir.path(),
        "command",
        &Behaviour {
            stdout: "o".repeat(300_000),
            stderr: "e".repeat(300_000),
            ..Default::default()
        },
    );

    let out = run_until(&mut Command::new(command), AMPLE).unwrap();

    assert_eq!((out.stdout.len(), out.stderr.len()), (300_000, 300_000));
}

/// `program` with both streams in `log`.
fn logged(program: &Path, log: &Path) -> Command {
    let out = std::fs::File::create(log).unwrap();
    let mut command = Command::new(program);
    command.stderr(out.try_clone().unwrap()).stdout(out);
    command
}

#[test]
fn a_logged_run_gives_its_exit_status_and_leaves_its_output_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("out.log");
    let command = acting(
        dir.path(),
        "command",
        &Behaviour {
            stdout: "said\n".into(),
            stderr: "why\n".into(),
            code: 3,
            ..Default::default()
        },
    );

    let status = run_logged(&mut logged(&command, &log), AMPLE, &|| false);

    assert_eq!(status.unwrap().code(), Some(3));
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "said\nwhy\n");
}

#[test]
fn a_logged_run_past_its_deadline_leaves_no_process_behind() {
    let dir = tempfile::tempdir().unwrap();
    let command = leaving_a_helper(dir.path(), false, LONG, LONG);
    let started = Instant::now();

    let ended = run_logged(
        &mut logged(&command, &dir.path().join("log")),
        SOON,
        &|| false,
    );

    assert!(
        matches!(ended, Err(RunError::TimedOut(limit)) if limit == SOON),
        "{ended:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(10));
    let helper = helper_of(&command);
    assert!(goes(helper), "the helper {helper} outlived the deadline");
}

#[test]
fn a_logged_run_given_up_ends_at_once_and_leaves_no_process_behind() {
    let dir = tempfile::tempdir().unwrap();
    let command = leaving_a_helper(dir.path(), false, LONG, LONG);
    let started = Instant::now();
    let given_up =
        || helper_pid(&command).is_some() && started.elapsed() > Duration::from_millis(300);

    let ended = run_logged(
        &mut logged(&command, &dir.path().join("log")),
        AMPLE,
        &given_up,
    );

    assert!(matches!(ended, Err(RunError::TimedOut(_))), "{ended:?}");
    assert!(started.elapsed() < Duration::from_secs(10));
    let helper = helper_of(&command);
    assert!(goes(helper), "the helper {helper} outlived the run");
}

#[test]
fn a_helper_a_logged_run_left_behind_is_killed_when_it_exits() {
    let dir = tempfile::tempdir().unwrap();
    let command = leaving_a_helper(dir.path(), false, LONG, Duration::ZERO);
    let started = Instant::now();

    let status = run_logged(
        &mut logged(&command, &dir.path().join("log")),
        AMPLE,
        &|| false,
    );

    assert!(status.unwrap().success());
    assert!(started.elapsed() < Duration::from_secs(10));
    let helper = helper_of(&command);
    assert!(goes(helper), "the helper {helper} outlived the run");
}

/// A logged run's caller is told the child's id at its start, while it runs as the leader of its own group, so a caller
/// killed before the child ends has left a record of the group to kill (#910).
// Unix only: it reads process groups, which Windows has no counterpart of.
#[cfg(unix)]
#[test]
fn a_logged_run_tells_its_childs_id_while_it_leads_its_own_group() {
    let dir = tempfile::tempdir().unwrap();
    let program = studio_test_support::fake(
        dir.path(),
        "harness",
        &studio_test_support::Behaviour {
            wait: Duration::from_millis(300),
            ..Default::default()
        },
    );
    let told = std::cell::Cell::new(None);

    let status = run_logged_telling(&mut Command::new(&program), AMPLE, &|| false, &|pid| {
        let pid = libc::pid_t::try_from(pid).unwrap();
        // SAFETY: `getpgid` takes a plain integer and touches no memory.
        let group = unsafe { libc::getpgid(pid) };
        let parent = Command::new("ps")
            .args(["-o", "ppid=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        told.set(Some((
            group == pid,
            String::from_utf8_lossy(&parent.stdout).trim().to_string(),
        )));
    });

    assert!(status.unwrap().success());
    assert_eq!(
        told.take(),
        Some((true, std::process::id().to_string())),
        "the caller was not told its child's id while the child led its own group"
    );
}

#[test]
fn a_logged_program_that_is_not_there_failed_to_start() {
    let ended = run_logged(&mut Command::new("/no/such/program"), AMPLE, &|| false);

    assert!(matches!(ended, Err(RunError::Start(_))), "{ended:?}");
}

/// Every `git` and `gh` is built by the runner: outside it, `archive/` and the tests' own helpers, no source file
/// names either program to `Command::new`.
// @law: git-and-gh-go-through-the-runner
#[test]
fn no_git_or_gh_is_built_outside_the_runner() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let listed = Command::new("git")
        .args(["ls-files", "-z", "--", "*.rs"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(listed.status.success());
    let listed = String::from_utf8(listed.stdout).unwrap();
    let ours = listed.split('\0').filter(|file| {
        let helper = file.starts_with("test-support/")
            || file.contains("/tests/")
            || file.ends_with("tests.rs");
        !file.is_empty()
            && !helper
            && !file.starts_with("archive/")
            && *file != "workbench/src/run.rs"
    });
    let built = [
        "Command::new(\"git\")",
        "Command::new(\"gh\")",
        "Command::new(studio_workbench::gh_path())",
        "Command::new(gh_path())",
        "Command::new(crate::gh_path())",
    ];
    let mut found = Vec::new();
    for file in ours {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        // A file's own test module, inline or in its `tests.rs`, is a test helper.
        for (number, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("#[cfg(test)]") {
                break;
            }
            if built.iter().any(|b| line.contains(b)) {
                found.push(format!("{file}:{}", number + 1));
            }
        }
    }
    assert!(found.is_empty(), "built without the runner: {found:#?}");
}

//! What keeps Codex's tools off, and how the installed Codex confirms it before anything is sent (#1779). It has no one switch
//! for all its tools, so each lock below says how it is passed and which line of Codex's own output confirms it. Neither question
//! calls a model. The second line, reading each reply for a tool used all the same, is `writer::read_reply`'s.

use crate::writer::{FailureKind, WriterError, WriterKind, neutral};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime},
};
use studio_workbench::run::{RunError, run_until};

/// The features that give the model a tool, or that a tool hangs on. Each goes by `--disable`, or by its `-c features.` key, and
/// is confirmed by its line in `codex features list`, called with the same switches: `shell_tool  stable  false`.
///
/// `code_mode_host` runs the script of the tool `exec`, through which a model reaches every tool it is not given directly, the patch
/// tool included, which has no switch of its own. `multi_agent_v2` is off by default, and on it outdoes `--no-subagents`.
const FEATURES: [&str; 9] = [
    "shell_tool",
    "hooks",
    "view_image",
    "apps",
    "image_generation",
    "goals",
    "sleep_tool",
    "multi_agent_v2",
    "code_mode_host",
];

/// A lock that is no feature. As a flag it is confirmed by `codex exec --help`, which lists it, with its value among the possible
/// ones. A Codex without the flag has the key, which `--help` does not list: the key is confirmed by Codex refusing [`WRONG`] as its
/// value, in words that say what it takes. One that dropped the key ignores it and refuses nothing.
struct OptionLock {
    flag: &'static str,
    value: Option<&'static str>,
    key: &'static str,
    off: &'static str,
    refusal: &'static str,
}

const OPTIONS: [OptionLock; 2] = [
    OptionLock {
        flag: "--web-search",
        value: Some("disabled"),
        key: "web_search",
        off: "\"disabled\"",
        refusal: "`disabled`",
    },
    OptionLock {
        flag: "--no-subagents",
        value: None,
        key: "agents.enabled",
        off: "false",
        // One before 0.145.0 says "expected struct AgentRoleToml": to it the key names a role.
        refusal: "expected a boolean",
    },
];

/// A value no key takes, which Codex repeats when it refuses it.
const WRONG: &str = "plotkeeper";

/// How long each question may take.
const LIMIT: Duration = Duration::from_secs(10);

/// The switches of a Codex that confirmed its locks. Only [`CodexLocks::confirm`] makes one and `codex_command` takes one, so no
/// prompt has a command to go by before the check.
#[derive(Clone, Debug)]
pub struct Confirmed {
    /// What turns every tool off.
    pub(crate) args: Vec<String>,
    /// Whether the effort goes by `--effort`; its key is deprecated beside it.
    pub(crate) effort_flag: bool,
}

/// The installed program: its real file, past a link such as Homebrew's, when that last changed and its size, and the version it
/// says it is. A shim (npm's `codex.cmd`, a version manager's) stays the same file when what it starts is replaced, so the version is
/// asked at every call.
#[derive(Clone, PartialEq)]
struct Program {
    file: PathBuf,
    written: Option<(SystemTime, u64)>,
    version: String,
}

#[derive(Default)]
struct State {
    confirmed: Option<(Program, Confirmed)>,
    /// What the last check that was not answered from `confirmed` gave, for the calls that waited for it.
    last: Option<Result<Confirmed, WriterError>>,
    /// How many replies showed a tool, and how many of them a passed Test has answered for.
    used: u64,
    forgiven: u64,
}

/// What plotkeeper knows of the installed Codex, kept in memory only.
pub struct CodexLocks {
    limit: Duration,
    /// How many checks have ended.
    checks: AtomicU64,
    state: Mutex<State>,
}

impl Default for CodexLocks {
    fn default() -> Self {
        Self {
            limit: LIMIT,
            checks: AtomicU64::new(0),
            state: Mutex::default(),
        }
    }
}

impl CodexLocks {
    /// The switches for a call to the Codex at `program`, run in `folder`, once it has confirmed each; else why it gets nothing. Calls
    /// that come during a check wait for it and take its answer. A refusal is not kept longer, so an updated Codex needs no restart.
    /// `test`: Settings' Test, which alone may call a Codex whose reply showed a tool.
    pub fn confirm(
        &self,
        program: &Path,
        folder: &Path,
        test: bool,
    ) -> Result<Confirmed, WriterError> {
        let before = self.checks.load(Ordering::Acquire);
        let mut state = self.state.lock().unwrap();
        if !test && state.used > state.forgiven {
            return Err(used_a_tool());
        }
        if self.checks.load(Ordering::Acquire) != before
            && let Some(last) = &state.last
        {
            return last.clone();
        }
        let ask = Ask {
            program,
            folder,
            limit: self.limit,
        };
        let answer = ask.program().and_then(|now| {
            if let Some((was, confirmed)) = &state.confirmed
                && *was == now
            {
                return Ok((now, confirmed.clone(), true));
            }
            let confirmed = ask.locks().ok_or_else(|| cannot(&now.version))?;
            Ok((now, confirmed, false))
        });
        if let Ok((_, confirmed, true)) = answer {
            return Ok(confirmed);
        }
        let answer = answer.map(|(now, confirmed, _)| {
            state.confirmed = Some((now, confirmed.clone()));
            confirmed
        });
        // Counted before the lock is free, so a call that waited for it sees that this check ended meanwhile.
        self.checks.fetch_add(1, Ordering::Release);
        state.last = Some(answer.clone());
        drop(state);
        answer
    }

    /// A reply showed a tool: no more calls, and the next check asks again.
    pub(crate) fn tool_was_used(&self) {
        let mut state = self.state.lock().unwrap();
        state.used += 1;
        state.confirmed = None;
    }

    /// How many replies have shown a tool, for [`CodexLocks::passed`].
    pub(crate) fn used(&self) -> u64 {
        self.state.lock().unwrap().used
    }

    /// A Test that began when `used` replies had shown a tool passed: calls go on, unless another reply has shown one since.
    pub(crate) fn passed(&self, used: u64) {
        let mut state = self.state.lock().unwrap();
        state.forgiven = state.forgiven.max(used);
    }
}

/// Why the Codex of `version` gets nothing. It names the version and quotes nothing Codex printed.
fn cannot(version: &str) -> WriterError {
    locks_failed(format!(
        "Codex {version} can't confirm that its tools are off, so nothing was sent. Update Codex, or pick another program."
    ))
}

/// Why a reply is thrown away, and why the calls after it are not made.
pub(crate) fn used_a_tool() -> WriterError {
    locks_failed(
        "Codex used a tool that should be off, so its reply was thrown away. It gets nothing more until Test passes in Settings or plotkeeper restarts.",
    )
}

fn locks_failed(words: impl Into<String>) -> WriterError {
    WriterError::new(FailureKind::Locks, WriterKind::Codex, words)
}

/// The questions to one Codex, none of which calls a model.
struct Ask<'a> {
    program: &'a Path,
    folder: &'a Path,
    limit: Duration,
}

impl Ask<'_> {
    /// Runs Codex with `args`, as a call runs it but with no input: past the limit it is ended with whatever it started.
    fn run(&self, args: &[String]) -> Result<std::process::Output, RunError> {
        let mut command = Command::new(self.program);
        command.args(args);
        run_until(neutral(&mut command, self.folder), self.limit)
    }

    /// What Codex prints for `args`; none when it fails, is not in time or prints no text.
    fn says(&self, args: &[String]) -> Option<String> {
        String::from_utf8(self.run(args).ok()?.stdout).ok()
    }

    fn program(&self) -> Result<Program, WriterError> {
        let said = match self.run(&["--version".into()]) {
            Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
            Err(RunError::Start(error)) => {
                return Err(WriterError::not_started(WriterKind::Codex, &error));
            }
            Err(_) => String::new(),
        };
        let Some(version) = version_in(&said) else {
            return Err(locks_failed(
                "This Codex can't confirm that its tools are off, so nothing was sent. Update Codex, or pick another program.",
            ));
        };
        let file = self.program.canonicalize();
        let written = (file.as_ref().ok())
            .and_then(|file| file.metadata().ok())
            .and_then(|file| Some((file.modified().ok()?, file.len())));
        Ok(Program {
            file: file.unwrap_or_else(|_| self.program.into()),
            written,
            version: version.into(),
        })
    }

    /// The switches that turn every tool off, when Codex confirms each of them.
    fn locks(&self) -> Option<Confirmed> {
        let help = self.says(&["exec".into(), "--help".into()])?;
        let by_flag = listed(&help, "--disable").is_some();
        let features: Vec<String> = (FEATURES.iter())
            .flat_map(|name| {
                if by_flag {
                    ["--disable".into(), (*name).into()]
                } else {
                    ["-c".into(), format!("features.{name}=false")]
                }
            })
            .collect();
        let list = self.says(&with_list(&features))?;
        if !FEATURES.iter().all(|name| is_off(&list, name)) {
            return None;
        }
        let mut args = Vec::new();
        for lock in &OPTIONS {
            args.extend(self.option(lock, &help)?);
        }
        args.extend(features);
        Some(Confirmed {
            args,
            effort_flag: listed(&help, "--effort").is_some(),
        })
    }

    /// The switch of `lock`, when Codex confirms it.
    fn option(&self, lock: &OptionLock, help: &str) -> Option<Vec<String>> {
        if let Some(about) = listed(help, lock.flag) {
            let takes = |value| {
                about
                    .split([' ', ',', '[', ']', '\n'])
                    .any(|word| word == value)
            };
            return (lock.value.is_none_or(takes))
                .then(|| [Some(lock.flag), lock.value].into_iter().flatten())
                .map(|args| args.map(String::from).collect());
        }
        let key = |value: &str| ["-c".into(), format!("{}={value}", lock.key)];
        let Err(RunError::Failed(refused)) = self.run(&with_list(&key(&format!("\"{WRONG}\""))))
        else {
            return None;
        };
        let said = String::from_utf8_lossy(&refused.stderr);
        (said.contains(WRONG) && said.contains(lock.refusal)).then(|| key(lock.off).into())
    }
}

/// `switches`, then what lists the features. They come before it, as they are Codex's own and not the list's.
fn with_list(switches: &[String]) -> Vec<String> {
    let list = ["features", "list"].map(String::from);
    [switches, &list].concat()
}

/// The version in `codex-cli 0.180.0`.
fn version_in(said: &str) -> Option<&str> {
    let version = said.trim().strip_prefix("codex-cli ")?;
    let plain = |c: char| c.is_ascii_alphanumeric() || ".-+".contains(c);
    (version.starts_with(|c: char| c.is_ascii_digit())
        && version.len() <= 40
        && version.chars().all(plain))
    .then_some(version)
}

/// What `help` says about the option `flag`, from its own line to the next option's; none when it does not list it.
fn listed<'a>(help: &'a str, flag: &str) -> Option<&'a str> {
    let mut at = 0;
    let mut starts = help.split_inclusive('\n').filter_map(|line| {
        let start = at;
        at += line.len();
        line.trim_start().starts_with('-').then_some((start, line))
    });
    let (start, _) =
        starts.find(|(_, line)| line.split([' ', ',', '\n', '\r']).any(|word| word == flag))?;
    let end = starts.next().map_or(help.len(), |(next, _)| next);
    Some(&help[start..end])
}

/// Whether `list` says that the feature `name` is off, on every line it has for it. A feature Codex `removed` does not count: its
/// switch is still taken and its line says `false`, whatever became of the tool.
fn is_off(list: &str, name: &str) -> bool {
    let mut lines = (list.lines())
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .filter(|words| words.first() == Some(&name))
        .peekable();
    lines.peek().is_some()
        && lines.all(|words| words.last() == Some(&"false") && !words.contains(&"removed"))
}

#[cfg(test)]
mod tests {
    use super::{CodexLocks, Duration};
    use crate::FailureKind;
    use std::time::Instant;
    use studio_test_support::{
        Behaviour, Helper, codex_answers, fake, fake::fake_by_args, helper_pid, running,
    };

    /// A question Codex does not answer in time is no confirmation, and nothing it started is left running.
    #[test]
    fn a_codex_that_hangs_gets_nothing_and_is_ended_with_what_it_started() {
        // Under the time limit of the test, and long past the one of the check.
        let wait = Duration::from_secs(40);
        let hangs_at = |asked: &str, named: &str| {
            let dir = tempfile::tempdir().unwrap();
            let sleeper = Behaviour {
                wait,
                ..Behaviour::default()
            };
            let helper = Helper {
                program: fake(dir.path(), "helper", &sleeper),
                holds_output: true,
            };
            let mut answers = codex_answers();
            let answer = answers
                .iter_mut()
                .find(|(end, _)| end.last() == Some(&asked));
            let answer = &mut answer.unwrap().1;
            answer.helper = Some(helper);
            answer.wait = wait;
            let codex = fake_by_args(dir.path(), "codex", &Behaviour::default(), &answers);
            let locks = CodexLocks {
                // Time for the fake to start its helper under load.
                limit: Duration::from_secs(4),
                ..CodexLocks::default()
            };
            let began = Instant::now();
            let refused = locks.confirm(&codex, dir.path(), false).unwrap_err();
            assert!(began.elapsed() < Duration::from_secs(20), "{asked}");
            assert_eq!(refused.kind, FailureKind::Locks, "{asked}");
            assert!(
                refused
                    .detail
                    .starts_with(&format!("{named} can't confirm")),
                "{refused}"
            );
            let helper = helper_pid(&codex).expect("the helper started");
            let until = Instant::now() + Duration::from_secs(5);
            while running(helper) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(!running(helper), "{asked}");
        };
        std::thread::scope(|scope| {
            for (asked, named) in [
                ("--version", "This Codex"),
                ("--help", "Codex 0.180.0"),
                ("list", "Codex 0.180.0"),
            ] {
                scope.spawn(move || hangs_at(asked, named));
            }
        });
        assert_eq!(CodexLocks::default().limit, Duration::from_secs(10));
    }
}

//! The switchboard (spec #873, "The switchboard (server)"; ticket #880): from the page to the session's terminal. A Jump
//! brings the terminal a session runs in to the front: in Herdr.app it first shows that session's agent.
//!
//! It starts only fixed programs, each found by [`Switchboard::find`] and built by [`Switchboard::command`], with
//! arguments it builds, never through a shell (law `switchboard-runs-fixed-programs`). A program that answers (`ps`,
//! Herdr's `agent.focus`) runs through the workbench's runner with a deadline; one that raises an app (`open`) starts
//! detached, so no deadline can kill the app it starts.

use crate::App;
use std::{
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};
use studio_core::Terminal;
use studio_workbench::run::{RunError, run_until};

/// How long a program that answers may take.
const DEADLINE: Duration = Duration::from_secs(5);

/// Herdr.app's bundle id, which `open -b` raises.
const HERDR_BUNDLE: &str = "dev.herdr.app";

/// The platform the switchboard runs on: a parameter, so a test on macOS runs Linux's case too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Linux,
}

/// Where the switchboard finds the programs it starts, and the platform it runs on.
#[derive(Clone, Debug)]
pub struct Switchboard {
    pub platform: Platform,
    /// The folders a program named by name is looked for in, in order: `PATH`'s.
    pub path: Vec<PathBuf>,
    /// The folders apps are installed in: `/Applications`, then `~/Applications`.
    pub applications: Vec<PathBuf>,
}

/// The programs the switchboard starts, and no other.
#[derive(Clone, Copy, Debug)]
enum Program {
    /// macOS's `open`, which raises an app.
    Open,
    /// `ps`, for the process list.
    Ps,
    /// Herdr.app's own executable, whose `do` runs one of the app's commands.
    Herdr,
}

impl Switchboard {
    /// This machine's: its platform, `PATH` and the system's own folders after it, and the two app folders.
    pub fn here() -> Self {
        let mut path: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|path| std::env::split_paths(&path).collect())
            .unwrap_or_default();
        path.extend(["/usr/bin", "/bin"].map(PathBuf::from));
        let mut applications = vec![PathBuf::from("/Applications")];
        if let Some(home) = std::env::var_os("HOME") {
            applications.push(Path::new(&home).join("Applications"));
        }
        Switchboard {
            platform: if cfg!(target_os = "macos") {
                Platform::Mac
            } else {
                Platform::Linux
            },
            path,
            applications,
        }
    }

    /// Where `program` is: by name on `path`, and Herdr's, failing that, in its app bundle.
    fn find(&self, program: Program) -> Option<PathBuf> {
        let named = |name: &str| {
            (self.path.iter())
                .map(|dir| dir.join(name))
                .find(|file| runnable(file))
        };
        match program {
            Program::Open => named("open"),
            Program::Ps => named("ps"),
            Program::Herdr => named("herdr-app").or_else(|| {
                (self.applications.iter())
                    .map(|dir| dir.join("Herdr.app/Contents/MacOS/Herdr"))
                    .find(|file| runnable(file))
            }),
        }
    }

    /// `program`, to add arguments to: the one place the switchboard builds a command.
    fn command(&self, program: Program) -> Result<Command, String> {
        let path = self
            .find(program)
            .ok_or_else(|| format!("{} wasn't found", program.name()))?;
        Ok(Command::new(path))
    }

    /// Starts `program` with `args` and does not wait for it: its own process group, no input or output, reaped by a
    /// thread whenever it exits.
    fn launch(&self, program: Program, args: &[&str]) -> Result<(), String> {
        let mut command = self.command(program)?;
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let mut child = command
            .spawn()
            .map_err(|e| format!("{} did not start: {e}", program.name()))?;
        // Reaped so it leaves no zombie; nothing waits on it.
        thread::spawn(move || child.wait().ok());
        Ok(())
    }

    /// Whether Herdr.app runs: its executable in the process list (`ps -axo comm`, each process's executable path).
    fn herdr_running(&self) -> Result<bool, String> {
        let mut ps = self.command(Program::Ps)?;
        ps.args(["-axo", "comm"]);
        let listed = run_until(&mut ps, DEADLINE)
            .map_err(|e| format!("The process list couldn't be read: {e}"))?;
        Ok(String::from_utf8_lossy(&listed.stdout)
            .lines()
            .any(|line| line.trim_end().ends_with("Herdr.app/Contents/MacOS/Herdr")))
    }

    /// Shows Herdr's terminal `id`, through the app's own `agent.focus`, which answers `{"ok": true}`.
    fn herdr_focus(&self, id: &str) -> Result<(), String> {
        let mut herdr = self.command(Program::Herdr)?;
        herdr.args(["do", "agent.focus", "--terminal", id]);
        let closed = || "That terminal has closed".to_string();
        match run_until(&mut herdr, DEADLINE) {
            Ok(output) => {
                // An answer that doesn't read is not ok either.
                let answer: serde_json::Value =
                    serde_json::from_slice(&output.stdout).unwrap_or_default();
                if answer["ok"] == true {
                    Ok(())
                } else {
                    Err(closed())
                }
            }
            Err(RunError::Failed(_)) => Err(closed()),
            Err(e) => Err(format!("Herdr didn't answer: {e}")),
        }
    }

    /// Brings `terminal` to the front: in Herdr, its agent shown, then Herdr raised, since `agent.focus` alone leaves
    /// the browser in front; another app it knows, raised by its bundle id, else by its name. It refuses a terminal
    /// with no `app`, so it never raises an app it does not know, and never launches Herdr.
    pub fn jump(&self, terminal: Option<&Terminal>) -> Result<(), String> {
        if self.platform != Platform::Mac {
            return Err("Jump works on macOS only".into());
        }
        let Some((terminal, app)) = terminal.and_then(|t| Some((t, t.app.as_deref()?))) else {
            return Err("plotkeeper doesn't know this session's terminal".into());
        };
        let bundle = terminal.bundle.as_deref();
        match (&terminal.herdr, bundle) {
            (Some(id), None | Some(HERDR_BUNDLE)) => {
                if !self.herdr_running()? {
                    return Err("Herdr isn't running".into());
                }
                self.herdr_focus(id)?;
                self.launch(Program::Open, &["-b", HERDR_BUNDLE])
            }
            (_, Some(bundle)) => self.launch(Program::Open, &["-b", bundle]),
            (_, None) => self.launch(Program::Open, &["-a", app]),
        }
    }
}

impl Program {
    /// Its name in a reason.
    fn name(self) -> &'static str {
        match self {
            Program::Open => "`open`",
            Program::Ps => "`ps`",
            Program::Herdr => "Herdr's command",
        }
    }
}

/// Whether `file` is a file this user may run.
fn runnable(file: &Path) -> bool {
    file.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Session `session` asked for its terminal: [`Switchboard::jump`] with the terminal its hook last recorded.
pub fn jump(app: &App, session: String) -> Result<(), String> {
    let terminal = (app.core().session(&session))
        .ok_or("No such session")?
        .terminal
        .clone();
    app.switchboard.jump(terminal.as_ref())
}

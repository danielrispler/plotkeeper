//! The switchboard (spec #873, "The switchboard (server)"): from the page to the session's terminal and to the editor. A
//! Jump (ticket #880) brings the terminal a session runs in to the front: in Herdr.app it first shows that session's
//! agent. Open in editor (ticket #882) opens a file of a saved project's checkout in the editor `openFilesIn` picks.
//! Send (spec #967, ticket #975) types a reply into a session that runs directly in Herdr.app, with herdr-core's `hc`,
//! behind a guard.
//!
//! It starts only fixed programs, each found by [`Switchboard::find`] and built by [`Switchboard::command`], with
//! arguments it builds, never through a shell (law `switchboard-runs-fixed-programs`); its `git` is the runner's. A
//! program that answers (`ps`, Herdr's `agent.focus`, `hc`, `git`) runs through the workbench's runner with a deadline;
//! one that raises an app (`open`, `xdg-open`, an editor's tool) starts detached, so no deadline can kill the app it
//! starts. On Windows an editor is its own `.exe`, or a URL Windows opens (#1209).

use crate::{App, open_url};
use std::{
    ffi::OsStr,
    io,
    path::{Component, Path, PathBuf, Prefix},
    process::{Command, Stdio},
    thread,
    time::Duration,
};
use studio_core::{Terminal, paths};
use studio_workbench::run::{RunError, git, run_until};

/// How long a program that answers may take.
const DEADLINE: Duration = Duration::from_secs(5);

/// How long `hc send` may take: above hc's documented wait of up to 60 s for a person's unfinished draft.
const SEND_DEADLINE: Duration = Duration::from_secs(65);

/// Herdr.app's bundle id, which `open -b` raises.
const HERDR_BUNDLE: &str = "dev.herdr.app";

/// The platform the switchboard runs on, a parameter so every CI can test each platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Linux,
    Windows,
}

/// Where the switchboard finds the programs it starts, and the platform it runs on.
#[derive(Clone, Debug)]
pub struct Switchboard {
    pub platform: Platform,
    /// The folders a program named by name is looked for in, in order: `PATH`'s.
    pub path: Vec<PathBuf>,
    /// The folders apps are installed in: on macOS `/Applications`, then `~/Applications`, which hold app bundles; on
    /// Linux `~/.local/share/applications`, then `/usr/share/applications`, which hold their desktop files; on Windows
    /// this user's `%LOCALAPPDATA%\Programs`, then `%ProgramFiles%` and JetBrains' folder in it, which hold each app's.
    pub applications: Vec<PathBuf>,
    /// How long `hc send` may take: [`SEND_DEADLINE`], shorter in a test.
    pub send_deadline: Duration,
    /// Windows: the file name of each running program, such as `Code.exe`.
    pub running: fn() -> Vec<String>,
    /// Windows: whether a program is registered for a URL scheme.
    pub registered: fn(&str) -> bool,
    /// Windows: opens a URL in the program registered for its scheme.
    pub open_url: fn(&str) -> io::Result<()>,
}

/// The file name of each running program, from the process snapshot.
#[cfg(windows)]
fn running_programs() -> Vec<String> {
    (studio_hook::windows_processes().into_iter())
        .map(|process| process.name)
        .collect()
}

/// None off Windows, where [`Switchboard::processes`] asks `ps`.
#[cfg(unix)]
fn running_programs() -> Vec<String> {
    Vec::new()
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
    /// herdr-core's CLI, which reads a Herdr terminal and types into it.
    Hc,
    /// Linux's `xdg-open`, which opens a URL in the app that takes it.
    XdgOpen,
    /// An editor's command-line tool.
    Editor(&'static Tool),
}

impl Switchboard {
    /// This machine's: its platform, `PATH` and the system's own folders after it, then `~/.local/bin`, where
    /// herdr-core installs `hc`, and the two app folders.
    pub fn here() -> Self {
        let mut path: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|path| std::env::split_paths(&path).collect())
            .unwrap_or_default();
        let platform = if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        if platform != Platform::Windows {
            path.extend(["/usr/bin", "/bin"].map(PathBuf::from));
            path.extend(home.as_ref().map(|h| h.join(".local/bin")));
        }
        let folder = |name| std::env::var_os(name).map(PathBuf::from);
        let applications = match platform {
            Platform::Mac => vec![
                Some(PathBuf::from("/Applications")),
                home.map(|h| h.join("Applications")),
            ],
            Platform::Linux => vec![
                home.map(|h| h.join(".local/share/applications")),
                Some(PathBuf::from("/usr/share/applications")),
            ],
            Platform::Windows => vec![
                folder("LOCALAPPDATA").map(|f| f.join("Programs")),
                folder("ProgramFiles"),
                folder("ProgramFiles").map(|f| f.join("JetBrains")),
            ],
        };
        Switchboard {
            platform,
            path,
            applications: applications.into_iter().flatten().collect(),
            send_deadline: SEND_DEADLINE,
            running: running_programs,
            registered: open_url::registered,
            open_url: open_url::open_url,
        }
    }

    /// Where `program` is: by name on `path`, and Herdr's, failing that, in its app bundle; an editor's tool in its app
    /// bundle first, as `PATH` may lack it (a shell alias is not a file), on Linux on `path` only, and on Windows its own
    /// `.exe` ([`Switchboard::find_exe`]).
    fn find(&self, program: Program) -> Option<PathBuf> {
        let named = |name: &str| {
            (self.path.iter())
                .map(|dir| dir.join(name))
                .find(|file| runnable(file))
        };
        let bundled = |inside: &str| {
            (self.applications.iter())
                .map(|dir| dir.join(inside))
                .find(|file| runnable(file))
        };
        match program {
            Program::Open => named("open"),
            Program::Ps => named("ps"),
            Program::XdgOpen => named("xdg-open"),
            Program::Herdr => {
                named("herdr-app").or_else(|| bundled("Herdr.app/Contents/MacOS/Herdr"))
            }
            // Herdr.app's bundle doesn't ship it: herdr-core installs on its own, into `~/.local/bin`, which `here`
            // puts on `path`.
            Program::Hc => named("hc"),
            Program::Editor(tool) => match self.platform {
                Platform::Mac => bundled(&format!("{}.app/{}", tool.app, tool.bundled))
                    .or_else(|| named(tool.named)),
                Platform::Linux => named(tool.named),
                Platform::Windows => self.find_exe(tool),
            },
        }
    }

    /// Windows: `tool`'s own `.exe`: in its folder in an app folder, else on `path`, as itself or where its `.cmd` tool
    /// leads. A `.cmd` is only read, never started, since Windows runs one through `cmd.exe`. A relative folder on `path`
    /// is left out, as it could lie in a repository.
    // shortcut: no Toolbox 1 folder and no numbered Toolbox script (`idea1.cmd`), when a user of one asks.
    fn find_exe(&self, tool: &Tool) -> Option<PathBuf> {
        let name = tool.exe();
        let installed = (self.applications.iter()).find_map(|dir| match tool.windows {
            Some(exe) => {
                Some(dir.join(exe.split('/').collect::<PathBuf>())).filter(|f| runnable(f))
            }
            None => newest(dir, &name),
        });
        installed.or_else(|| {
            (self.path.iter().filter(|dir| dir.is_absolute())).find_map(|dir| {
                let exe = Some(dir.join(&name)).filter(|file| runnable(file));
                exe.or_else(|| exe_from_cmd(dir, &format!("{}.cmd", tool.named), &name))
            })
        })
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
    fn launch<S: AsRef<OsStr>>(&self, program: Program, args: &[S]) -> Result<(), String> {
        let mut command = self.command(program)?;
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        // Zed's is a console program, which would flash a window.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(
            &mut command,
            windows_sys::Win32::System::Threading::CREATE_NO_WINDOW,
        );
        if self.platform == Platform::Windows {
            // With it, Cursor's and VS Code's `.exe` starts as plain Node.
            command.env_remove("ELECTRON_RUN_AS_NODE");
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("{} did not start: {e}", program.name()))?;
        // Reaped so it leaves no zombie; nothing waits on it.
        thread::spawn(move || child.wait().ok());
        Ok(())
    }

    /// The process list: each process's executable, its path on macOS (`ps -axo comm`), its name on Linux and Windows,
    /// where no program is started for it.
    fn processes(&self) -> Result<Vec<String>, String> {
        let args: &[&str] = match self.platform {
            Platform::Mac => &["-axo", "comm"],
            Platform::Linux => &["-e", "-o", "comm="],
            Platform::Windows => return Ok((self.running)()),
        };
        let mut ps = self.command(Program::Ps)?;
        ps.args(args);
        let listed = run_until(&mut ps, DEADLINE)
            .map_err(|e| format!("The process list couldn't be read: {e}"))?;
        Ok(String::from_utf8_lossy(&listed.stdout)
            .lines()
            .map(|line| line.trim().to_string())
            .collect())
    }

    /// Whether Herdr.app runs: its executable in the process list.
    fn herdr_running(&self) -> Result<bool, String> {
        Ok((self.processes()?.iter()).any(|line| line.ends_with("Herdr.app/Contents/MacOS/Herdr")))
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

    /// The guard on typing into `terminal` (spec #967, Q10): it runs directly in Herdr.app when `hc get` reports its
    /// foreground as the session's agent, `pid`, recognised as Claude Code, at rest (`idle`, or `done` for a turn that
    /// has ended). A session nested in tmux inside a Herdr terminal fails the pid, as its terminal's foreground is tmux.
    /// Its Herdr terminal id, or why it refuses.
    fn guard<'t>(
        &self,
        terminal: Option<&'t Terminal>,
        pid: Option<u32>,
    ) -> Result<&'t str, String> {
        let Some(id) = terminal.and_then(|t| t.herdr.as_deref()) else {
            return Err("This session doesn't run in Herdr.app".into());
        };
        let Some(pid) = pid else {
            return Err("plotkeeper doesn't know this session's agent process".into());
        };
        let mut hc = self.command(Program::Hc)?;
        hc.args(["get", id, "--json"]);
        let got: serde_json::Value = match run_until(&mut hc, DEADLINE) {
            // An answer that doesn't read has no foreground, which refuses.
            Ok(output) => serde_json::from_slice(&output.stdout).unwrap_or_default(),
            Err(RunError::Failed(_)) => return Err("That terminal has closed".into()),
            Err(e) => return Err(format!("Herdr didn't answer: {e}")),
        };
        if got["foreground"]["pid"].as_u64() != Some(pid.into()) {
            return Err("That terminal's foreground isn't this session's agent".into());
        }
        if got["status"]["app"] != "claude-code" {
            return Err("Herdr doesn't see Claude Code in that terminal".into());
        }
        match got["status"]["state"].as_str() {
            Some("idle" | "done") => Ok(id),
            Some("working") => Err("The agent is busy".into()),
            Some("blocked") => Err("The agent is blocked on a dialog".into()),
            Some(state) => Err(format!("The agent is {state}")),
            None => Err("Herdr reports no status for that terminal".into()),
        }
    }

    /// Types `text` into `terminal` with `hc send`, once [`Switchboard::guard`] passes it: one argument after `--`, so
    /// quotes, newlines and a leading dash arrive as written. hc waits for a person's unfinished draft, so it gets
    /// [`Switchboard::send_deadline`].
    fn send(
        &self,
        terminal: Option<&Terminal>,
        pid: Option<u32>,
        text: &str,
    ) -> Result<(), String> {
        let id = self.guard(terminal, pid)?;
        let mut hc = self.command(Program::Hc)?;
        hc.args(["send", id, "--", text]);
        run_until(&mut hc, self.send_deadline)
            .map(|_| ())
            .map_err(|e| format!("Herdr didn't take the reply: {}", hc_said(&e)))
    }
}

/// What `hc` said went wrong: the message of the error it prints as JSON, else the run's own.
fn hc_said(error: &RunError) -> String {
    if let RunError::Failed(output) = error {
        let said: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap_or_default();
        if let Some(message) = said["error"]["message"].as_str() {
            return message.to_string();
        }
    }
    error.to_string()
}

impl Program {
    /// Its name in a reason.
    fn name(self) -> &'static str {
        match self {
            Program::Open => "`open`",
            Program::Ps => "`ps`",
            Program::Herdr => "Herdr's command",
            Program::Hc => "`hc`",
            Program::XdgOpen => "`xdg-open`",
            Program::Editor(tool) => tool.app,
        }
    }
}

/// Whether `file` is a file this user may run.
#[cfg(unix)]
fn runnable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Any file on Windows, which has no mode.
#[cfg(windows)]
fn runnable(file: &Path) -> bool {
    file.is_file()
}

/// Windows: the JetBrains program `exe` in `dir`'s folders, each `<name> <version>\bin`: the highest version's, by the
/// numbers in its folder's name. Toolbox's folders have none.
fn newest(dir: &Path, exe: &str) -> Option<PathBuf> {
    let version = |name: &OsStr| -> Vec<u64> {
        (name.to_string_lossy().split(|c: char| !c.is_ascii_digit()))
            .filter_map(|number| number.parse().ok())
            .collect()
    };
    (dir.read_dir().ok()?.flatten())
        .map(|folder| (version(&folder.file_name()), folder.path()))
        .map(|(version, folder)| (version, folder.join("bin").join(exe)))
        .filter(|(_, file)| runnable(file))
        .max()
        .map(|(_, file)| file)
}

/// Windows: the program `exe` that the tool `cmd` in `dir` is for: in one of the three folders above it, as VS Code's
/// (`bin`) and Cursor's (`resources\app\bin`) are, else the one it names in quotes, as JetBrains Toolbox's does.
fn exe_from_cmd(dir: &Path, cmd: &str, exe: &str) -> Option<PathBuf> {
    let script = std::fs::read(dir.join(cmd)).ok()?;
    let above = (dir.ancestors().skip(1).take(3)).map(|folder| folder.join(exe));
    let script = String::from_utf8_lossy(&script);
    let named = (script.split('"').map(PathBuf::from))
        .filter(|file| file.is_absolute() && file.file_name() == Some(OsStr::new(exe)));
    above.chain(named).find(|file| runnable(file))
}

/// Session `session` asked for its terminal: [`Switchboard::jump`] with the terminal its hook last recorded.
pub fn jump(app: &App, session: String) -> Result<(), String> {
    let terminal = (app.core().session(&session))
        .ok_or("No such session")?
        .terminal
        .clone();
    app.switchboard.jump(terminal.as_ref())
}

/// The guard's verdict on typing a reply into a session's terminal: whether it passes, and why not when it doesn't.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct SendGuard {
    pub passes: bool,
    pub reason: Option<String>,
}

/// Session `session`'s Herdr terminal and agent pid, as its hook last recorded them, read without holding the core.
fn recorded(app: &App, session: &str) -> Result<(Option<Terminal>, Option<u32>), String> {
    (app.core().session(session))
        .map(|s| (s.terminal.clone(), s.pid))
        .ok_or_else(|| "No such session".into())
}

/// Session `session`'s guard status (spec #967, Q10): [`Switchboard::guard`] on what its hook last recorded.
pub fn send_guard(app: &App, session: String) -> Result<SendGuard, String> {
    let (terminal, pid) = recorded(app, &session)?;
    Ok(match app.switchboard.guard(terminal.as_ref(), pid) {
        Ok(_) => SendGuard {
            passes: true,
            reason: None,
        },
        Err(reason) => SendGuard {
            passes: false,
            reason: Some(reason),
        },
    })
}

/// Session `session` is sent `text`: [`Switchboard::send`] on what its hook last recorded. The web server answers each
/// request on a thread of its own, and nothing is held while `hc send` waits, so a send that waits on Daniel's draft
/// holds up no other command.
pub fn send(app: &App, session: String, text: &str) -> Result<(), String> {
    let (terminal, pid) = recorded(app, &session)?;
    app.switchboard.send(terminal.as_ref(), pid, text)
}

/// The `openFilesIn` setting (spec #873, "Settings"): the editor Open in editor uses, or `auto`, which picks one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenFilesIn {
    #[default]
    Auto,
    Zed,
    Cursor,
    Vscode,
    Jetbrains,
}

impl OpenFilesIn {
    /// Its name in a reason.
    fn name(self) -> &'static str {
        match self {
            OpenFilesIn::Auto => "An editor",
            OpenFilesIn::Zed => "Zed",
            OpenFilesIn::Cursor => "Cursor",
            OpenFilesIn::Vscode => "VS Code",
            OpenFilesIn::Jetbrains => "JetBrains IDE",
        }
    }
}

/// How an editor's tool takes a file and its line.
#[derive(Clone, Copy, Debug)]
enum Args {
    /// Zed: `<file>:<line>`.
    Zed,
    /// VS Code and Cursor: `-g <file>:<line>`.
    Code,
    /// A JetBrains IDE: `--line <line> <file>`.
    JetBrains,
}

/// An editor's app and its command-line tool.
#[derive(Debug)]
struct Tool {
    editor: OpenFilesIn,
    /// Its app bundle's name, without `.app`.
    app: &'static str,
    /// Its tool's place in the bundle.
    bundled: &'static str,
    /// Its tool's name on `PATH`.
    named: &'static str,
    /// Its process on Linux, by name.
    process: &'static [&'static str],
    /// Its URL scheme, which opens a file at `<scheme>://file<path>:<line>`; none for a JetBrains IDE, whose launcher an
    /// installed app always has.
    scheme: Option<&'static str>,
    /// Its desktop file on Linux, by which an installed app is known.
    desktop: Option<&'static str>,
    /// Its `.exe` in an app folder on Windows; none for a JetBrains IDE, whose folder has its version ([`newest`]).
    windows: Option<&'static str>,
    args: Args,
}

/// A JetBrains IDE: its app and its launcher, in its bundle and by name alike.
const fn jetbrains(app: &'static str, bundled: &'static str, named: &'static str) -> Tool {
    Tool {
        editor: OpenFilesIn::Jetbrains,
        app,
        bundled,
        named,
        process: &[],
        scheme: None,
        desktop: None,
        windows: None,
        args: Args::JetBrains,
    }
}

/// The editors, in `auto`'s order: Zed, Cursor, VS Code, then the JetBrains IDEs: each IDE `core`'s `terminal.rs` names as
/// a terminal (its `JETBRAINS`), so every IDE a session can run in can open its files, and no other.
static TOOLS: [Tool; 17] = [
    Tool {
        editor: OpenFilesIn::Zed,
        app: "Zed",
        bundled: "Contents/MacOS/cli",
        named: "zed",
        process: &["zed", "zed-editor"],
        scheme: Some("zed"),
        desktop: Some("dev.zed.Zed.desktop"),
        // Its command-line tool: `Zed.exe`, beside `bin`, may read a `%41` in a path as a letter.
        windows: Some("Zed/bin/zed.exe"),
        args: Args::Zed,
    },
    Tool {
        editor: OpenFilesIn::Cursor,
        app: "Cursor",
        bundled: "Contents/Resources/app/bin/cursor",
        named: "cursor",
        process: &["cursor"],
        scheme: Some("cursor"),
        desktop: Some("cursor.desktop"),
        windows: Some("cursor/Cursor.exe"),
        args: Args::Code,
    },
    Tool {
        editor: OpenFilesIn::Vscode,
        app: "Visual Studio Code",
        bundled: "Contents/Resources/app/bin/code",
        named: "code",
        process: &["code"],
        scheme: Some("vscode"),
        desktop: Some("code.desktop"),
        windows: Some("Microsoft VS Code/Code.exe"),
        args: Args::Code,
    },
    jetbrains("IntelliJ IDEA", "Contents/MacOS/idea", "idea"),
    // The same IDE as IntelliJ IDEA (one bundle id), under the app's older name.
    jetbrains("IntelliJ IDEA Ultimate", "Contents/MacOS/idea", "idea"),
    jetbrains("IntelliJ IDEA CE", "Contents/MacOS/idea", "idea"),
    jetbrains("PyCharm", "Contents/MacOS/pycharm", "pycharm"),
    jetbrains("PyCharm CE", "Contents/MacOS/pycharm", "pycharm"),
    jetbrains("WebStorm", "Contents/MacOS/webstorm", "webstorm"),
    jetbrains("GoLand", "Contents/MacOS/goland", "goland"),
    jetbrains("RustRover", "Contents/MacOS/rustrover", "rustrover"),
    jetbrains("CLion", "Contents/MacOS/clion", "clion"),
    jetbrains("PhpStorm", "Contents/MacOS/phpstorm", "phpstorm"),
    jetbrains("Rider", "Contents/MacOS/rider", "rider"),
    jetbrains("RubyMine", "Contents/MacOS/rubymine", "rubymine"),
    jetbrains("DataGrip", "Contents/MacOS/datagrip", "datagrip"),
    jetbrains("DataSpell", "Contents/MacOS/dataspell", "dataspell"),
];

impl Tool {
    /// Windows: its `.exe`'s file name.
    fn exe(&self) -> String {
        match self.windows {
            Some(exe) => exe.rsplit('/').next().unwrap_or(exe).into(),
            None => format!("{}64.exe", self.named),
        }
    }

    /// Whether `processes` has it running: on macOS an executable in its app bundle's `Contents/MacOS`, on Linux a
    /// process by its name (a JetBrains IDE's, its launcher's).
    fn running(&self, platform: Platform, processes: &[String]) -> bool {
        let names: &[&str] = if self.process.is_empty() {
            std::slice::from_ref(&self.named)
        } else {
            self.process
        };
        let folder = format!("/{}.app/Contents/MacOS/", self.app);
        let exe = self.exe();
        processes.iter().any(|line| match platform {
            Platform::Mac => line
                .split_once(&folder)
                .is_some_and(|(_, name)| !name.contains('/')),
            Platform::Linux => names.contains(&line.as_str()),
            // shortcut: by name, so of two installs of one editor the first found opens, when two versions run at once matters.
            Platform::Windows => line.eq_ignore_ascii_case(&exe),
        })
    }

    /// Its tool's arguments for `file` at `line`, the file alone without one.
    fn args(&self, file: &Path, line: Option<u32>) -> Vec<std::ffi::OsString> {
        let at = |line: u32| {
            let mut at = file.as_os_str().to_owned();
            at.push(format!(":{line}"));
            at
        };
        match (self.args, line) {
            (_, None) => vec![file.into()],
            (Args::Zed, Some(line)) => vec![at(line)],
            (Args::Code, Some(line)) => vec!["-g".into(), at(line)],
            (Args::JetBrains, Some(line)) => {
                vec!["--line".into(), line.to_string().into(), file.into()]
            }
        }
    }
}

/// Windows: `file` as an editor takes it, `C:\…` or `\\server\…`, without the `\\?\` that `canonicalize` adds and VS Code
/// refuses.
fn without_verbatim_prefix(file: &Path) -> Result<PathBuf, String> {
    let file = file.to_str().ok_or("That file's name can't be read")?;
    Ok(paths::read(file, true).replace('/', "\\").into())
}

/// `path` as a URL's path: every byte but the unreserved ones and `/` percent-encoded.
fn url_path(path: &Path) -> String {
    use std::fmt::Write as _;
    path.as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(String::new(), |mut url, &byte| {
            if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
                url.push(char::from(byte));
            } else {
                write!(url, "%{byte:02X}").expect("a String takes a write");
            }
            url
        })
}

impl Switchboard {
    /// Whether `tool`'s app is installed: its bundle in an app folder, on Linux its desktop file, on Windows its URL scheme.
    fn installed(&self, tool: &Tool) -> bool {
        let file = match self.platform {
            Platform::Mac => Some(format!("{}.app", tool.app)),
            Platform::Linux => tool.desktop.map(String::from),
            Platform::Windows => return tool.scheme.is_some_and(self.registered),
        };
        file.is_some_and(|file| self.applications.iter().any(|dir| dir.join(&file).exists()))
    }

    /// `file` as an editor's URL has it after `file`; on Windows `/C:/…`, the drive's colon kept, and none for a network
    /// path, which only an editor's own program opens.
    fn url_file(&self, file: &Path) -> Option<String> {
        if self.platform != Platform::Windows {
            return Some(url_path(file));
        }
        let file = file.to_str().filter(|file| paths::drive(file))?;
        let (drive, rest) = file.split_at(2);
        Some(format!(
            "/{drive}{}",
            url_path(Path::new(&rest.replace('\\', "/")))
        ))
    }

    /// Opens `file` at `line` in the editor `setting` names, or `auto`'s: the first that runs and whose tool runs, else
    /// the first whose tool runs, else the URL scheme of the first installed, else the reason. The tool or the URL's
    /// opener starts detached.
    pub fn open_file(
        &self,
        setting: OpenFilesIn,
        file: &Path,
        line: Option<u32>,
    ) -> Result<(), String> {
        let windows = match self.platform {
            Platform::Windows => Some(without_verbatim_prefix(file)?),
            Platform::Mac | Platform::Linux => None,
        };
        let file = windows.as_deref().unwrap_or(file);
        let tools: Vec<&'static Tool> = (TOOLS.iter())
            .filter(|tool| setting == OpenFilesIn::Auto || tool.editor == setting)
            .collect();
        let runnable: Vec<&'static Tool> = (tools.iter().copied())
            .filter(|&tool| self.find(Program::Editor(tool)).is_some())
            .collect();
        // Which runs matters only between two; a process list that doesn't read leaves the first.
        let processes = if runnable.len() > 1 {
            self.processes().unwrap_or_default()
        } else {
            Vec::new()
        };
        let running = (runnable.iter()).find(|tool| tool.running(self.platform, &processes));
        if let Some(&tool) = running.or(runnable.first()) {
            return self.launch(Program::Editor(tool), &tool.args(file, line));
        }
        let scheme = (tools.iter()).find_map(|&tool| tool.scheme.filter(|_| self.installed(tool)));
        if let Some((scheme, file)) = scheme.zip(self.url_file(file)) {
            let line = line.map(|line| format!(":{line}")).unwrap_or_default();
            let url = format!("{scheme}://file{file}{line}");
            let opener = match self.platform {
                Platform::Mac => Program::Open,
                Platform::Linux => Program::XdgOpen,
                Platform::Windows => {
                    return (self.open_url)(&url)
                        .map_err(|e| format!("Windows couldn't open the {scheme} URL: {e}"));
                }
            };
            return self.launch(opener, &[url]);
        }
        Err(match setting {
            OpenFilesIn::Auto => "No editor found: choose one in Settings, Open files in".into(),
            forced => format!(
                "{} wasn't found: choose another in Settings, Open files in",
                forced.name()
            ),
        })
    }
}

/// A PR's head, as a brief sends it: its branch and its commit.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Head {
    pub branch: String,
    pub commit: String,
}

/// One of a repository's checkouts, as `git worktree list --porcelain` lists it.
struct Checkout {
    root: PathBuf,
    commit: String,
    /// Its branch's full name, such as `refs/heads/main`; none when detached.
    branch: Option<String>,
}

/// The checkouts of the repository at `main`, each root as `canonicalize` spells it; one that is gone is left out.
fn checkouts(main: &Path) -> Result<Vec<Checkout>, String> {
    let mut list = git(main);
    list.args(["worktree", "list", "--porcelain"]);
    let listed = run_until(&mut list, DEADLINE)
        .map_err(|e| format!("The project's checkouts couldn't be listed: {e}"))?;
    let text = String::from_utf8_lossy(&listed.stdout);
    Ok(text
        .split("\n\n")
        .filter_map(|entry| {
            let field = |name: &str| entry.lines().find_map(|l| l.strip_prefix(name));
            Some(Checkout {
                root: Path::new(field("worktree ")?).canonicalize().ok()?,
                commit: field("HEAD ").unwrap_or_default().to_string(),
                branch: field("branch ").map(String::from),
            })
        })
        .collect())
}

/// Every folder that holds the files or the history of the project at `project`: its checkouts, and the git folder they share when
/// it lies in none of them. Only the path itself when nothing is there.
pub(crate) fn project_folders(project: &Path) -> Result<Vec<PathBuf>, String> {
    if matches!(project.try_exists(), Ok(false)) {
        return Ok(vec![project.to_path_buf()]);
    }
    let unlisted = |e: String| format!("The project's checkouts couldn't be listed: {e}");
    let shared = run_until(
        git(project).args(["rev-parse", "--git-common-dir"]),
        DEADLINE,
    )
    .map_err(|e| unlisted(e.to_string()))?;
    let shared = String::from_utf8_lossy(&shared.stdout)
        .trim_end()
        .to_owned();
    let mut found: Vec<PathBuf> = checkouts(project)?.into_iter().map(|c| c.root).collect();
    for folder in [project.to_path_buf(), project.join(shared)] {
        found.push(folder.canonicalize().map_err(|e| unlisted(e.to_string()))?);
    }
    // A folder sorts before what lies in it.
    found.sort();
    let mut folders: Vec<PathBuf> = Vec::new();
    for folder in found {
        if !folders.iter().any(|kept| folder.starts_with(kept)) {
            folders.push(folder);
        }
    }
    Ok(folders)
}

/// The checkout `cwd` lies in: git's top level of it, as `canonicalize` spells it; none outside a repository.
pub(crate) fn checkout_of(cwd: &Path) -> Option<PathBuf> {
    let mut top = git(cwd);
    top.args(["rev-parse", "--show-toplevel"]);
    let found = run_until(&mut top, DEADLINE).ok()?;
    Path::new(String::from_utf8_lossy(&found.stdout).trim())
        .canonicalize()
        .ok()
}

/// Where `path` lies in the checkout `root` (as `canonicalize` spells it), whether or not anything is there: the path as
/// named, its folders' links resolved, beside its target, every link resolved. Relative paths start at `root`. None when
/// it leaves the checkout: by any `..`, as an absolute path elsewhere, or through a link, even one that is gone. Only
/// paths are looked at, never a file's contents, and an absolute network or device path not even that: Windows would
/// contact the server it names, which a repository can choose.
pub(crate) fn within(root: &Path, path: &str) -> Option<Inside> {
    let path = Path::new(path);
    if path.components().any(|c| match c {
        Component::ParentDir => true,
        Component::Prefix(prefix) => {
            !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        _ => false,
    }) {
        return None;
    }
    let joined = root.join(
        path.components()
            .filter(|c| *c != Component::CurDir)
            .collect::<PathBuf>(),
    );
    let target = resolved(&joined)?;
    let named = match (joined.parent(), joined.file_name()) {
        (Some(folder), Some(name)) => resolved(folder)?.join(name),
        _ => target.clone(),
    };
    (target.starts_with(root) && named.starts_with(root)).then_some(Inside { named, target })
}

/// A path inside a checkout, as [`within`] found it.
pub(crate) struct Inside {
    /// The path as named, its folders' links resolved.
    pub named: PathBuf,
    /// What it points to, every link resolved.
    pub target: PathBuf,
}

/// `path` with every link resolved, its part that is not there yet kept as named; none when a link on the way is gone or
/// the path can't be looked at.
fn resolved(path: &Path) -> Option<PathBuf> {
    let mut there = path;
    let mut rest = Vec::new();
    let real = loop {
        match there.canonicalize() {
            Ok(real) => break real,
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    && there.symlink_metadata().is_err() =>
            {
                rest.push(there.file_name()?);
                there = there.parent()?;
            }
            Err(_) => return None,
        }
    };
    Some(rest.iter().rev().fold(real, |path, name| path.join(name)))
}

/// Which copy of the file Open in editor opened: a worktree's, the main checkout's, or the main checkout's because it is
/// the one on the PR's head.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Opened {
    Worktree,
    Main,
    Head,
}

/// Open in editor (spec #873, "Open in editor"): `path` in a checkout of the saved project `project`, at `line`, in the
/// editor `openFilesIn` picks. The checkout is `root`, which must be the project's main checkout or one of its
/// worktrees; else the worktree checked out on `head`'s branch or at its commit; else the main checkout. The file must
/// lie inside the checkout, as [`within`] judges it, and be a file. Replies which copy it opened: `Head` when the
/// checkout on `head` is the main checkout itself, so only a fallback to it replies `Main`.
pub fn open_in_editor(
    app: &App,
    project: &str,
    root: Option<String>,
    head: Option<Head>,
    path: &str,
    line: Option<u32>,
) -> Result<Opened, String> {
    let project = paths::read(project, false);
    let saved = app
        .projects
        .list()
        .into_iter()
        .find(|saved| paths::same(&saved.path, &project))
        .ok_or("That project isn't saved")?;
    let main = Path::new(&saved.path)
        .canonicalize()
        .map_err(|_gone| "The project's folder isn't there")?;
    let mut at_head = false;
    let root = match (root, head) {
        (Some(root), _) => {
            let root = Path::new(&root).canonicalize().ok();
            let known = |root: &PathBuf| {
                *root == main
                    || checkouts(&main).is_ok_and(|list| list.iter().any(|c| c.root == *root))
            };
            root.filter(known)
                .ok_or("That folder isn't one of the project's checkouts")?
        }
        (None, Some(head)) => {
            let list = checkouts(&main)?;
            let branch = format!("refs/heads/{}", head.branch);
            let on = list.iter().find(|c| c.branch.as_ref() == Some(&branch));
            let at = || list.iter().find(|c| c.commit == head.commit);
            let found = on.or_else(at).map(|c| c.root.clone());
            at_head = found.is_some();
            found.unwrap_or_else(|| main.clone())
        }
        (None, None) => main.clone(),
    };
    let file = within(&root, path)
        .ok_or("That file is outside its checkout")?
        .target;
    if !file.exists() {
        return Err("That file isn't there".into());
    }
    if !file.is_file() {
        return Err("That is a folder, not a file".into());
    }
    app.switchboard
        .open_file(crate::settings::open_files_in(), &file, line)?;
    Ok(if root != main {
        Opened::Worktree
    } else if at_head {
        Opened::Head
    } else {
        Opened::Main
    })
}

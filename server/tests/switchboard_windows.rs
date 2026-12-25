//! Open in editor on native Windows (spec #1208, "Open in editor"; ticket #1209): which program starts, with which
//! arguments, or which URL opens. The editors are Rust fakes from `test-support`, and the running programs, the
//! registered schemes and the URL opener are the test's own, so the table runs on every platform; what only Windows
//! can show, its paths and a `.cmd` that would run, the Windows runners show.

mod isolated_home;
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use studio_server::{
    App,
    projects::Projects,
    switchboard::{self, Head, OpenFilesIn, Opened, Platform, Switchboard},
};
use studio_test_support::{Behaviour, calls, fake, git};
use studio_understanding::{CardStore, Effects, FakeWriter, RiskNotes};

/// What Windows says in a row, and the URLs it was asked to open. The switchboard asks on the test's own thread.
#[derive(Default)]
struct Host {
    running: Vec<&'static str>,
    schemes: Vec<&'static str>,
    urls: Vec<String>,
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::default();
}

/// A program file in a row's world.
#[derive(Clone, Copy)]
enum File {
    Exe(&'static str),
    /// A `.cmd` that names this program, as JetBrains Toolbox's scripts do, and leaves a file beside it when it is started.
    Cmd(&'static str, &'static str),
}
use File::{Cmd, Exe};

struct Row {
    name: &'static str,
    setting: OpenFilesIn,
    have: Vec<File>,
    /// The folders on `PATH`, after the shells'.
    path: Vec<&'static str>,
    running: Vec<&'static str>,
    schemes: Vec<&'static str>,
    file: &'static str,
    line: Option<u32>,
    reply: Result<(), &'static str>,
    /// Each program started, by its path in the world, with its arguments.
    started: Vec<(&'static str, Vec<&'static str>)>,
    urls: Vec<&'static str>,
}

/// The file as `canonicalize` spells it on Windows, and as an editor must get it.
const FILE: &str = r"\\?\C:\work\src\a.rs";
const AT_3: &str = r"C:\work\src\a.rs:3";

const WEIRD: &str = "\\\\?\\C:\\my work\\a&b 100%41\\שלום.rs";
const NETWORK: &str = r"\\?\UNC\server\share\a.rs";

const ZED: &str = "Local/Programs/Zed/bin/zed.exe";
const CURSOR: &str = "Local/Programs/cursor/Cursor.exe";
const CODE: &str = "Local/Programs/Microsoft VS Code/Code.exe";

const NO_EDITOR: &str = "No editor found: choose one in Settings, Open files in";

/// A row for `FILE` at line 3 under `auto`, with nothing running or registered, that starts `program` with `args`.
fn starts(
    name: &'static str,
    have: Vec<File>,
    program: &'static str,
    args: Vec<&'static str>,
) -> Row {
    Row {
        name,
        setting: OpenFilesIn::Auto,
        have,
        path: vec![],
        running: vec![],
        schemes: vec![],
        file: FILE,
        line: Some(3),
        reply: Ok(()),
        started: vec![(program, args)],
        urls: vec![],
    }
}

/// A JetBrains IDE's arguments for `FILE` at line 3.
fn jetbrains() -> Vec<&'static str> {
    vec!["--line", "3", r"C:\work\src\a.rs"]
}

#[expect(clippy::too_many_lines, reason = "one table, a row per case")]
fn rows() -> Vec<Row> {
    vec![
        starts(
            "Zed in its folder: its console program, which takes the path unread",
            vec![Exe(ZED)],
            ZED,
            vec![AT_3],
        ),
        starts(
            "Cursor in this user's folder",
            vec![Exe(CURSOR)],
            CURSOR,
            vec!["-g", AT_3],
        ),
        starts(
            "Cursor in the machine's folder",
            vec![Exe("Program Files/cursor/Cursor.exe")],
            "Program Files/cursor/Cursor.exe",
            vec!["-g", AT_3],
        ),
        starts(
            "VS Code in both: this user's folder first",
            vec![Exe("Program Files/Microsoft VS Code/Code.exe"), Exe(CODE)],
            CODE,
            vec!["-g", AT_3],
        ),
        starts(
            "VS Code in the machine's folder",
            vec![Exe("Program Files/Microsoft VS Code/Code.exe")],
            "Program Files/Microsoft VS Code/Code.exe",
            vec!["-g", AT_3],
        ),
        starts(
            "JetBrains: the newest version's folder, by number",
            vec![
                Exe("Program Files/JetBrains/IntelliJ IDEA 2026.3/bin/idea64.exe"),
                Exe("Program Files/JetBrains/IntelliJ IDEA 2026.10.1/bin/idea64.exe"),
                Exe("Program Files/JetBrains/IntelliJ IDEA 2026.9.4/bin/idea64.exe"),
            ],
            "Program Files/JetBrains/IntelliJ IDEA 2026.10.1/bin/idea64.exe",
            jetbrains(),
        ),
        starts(
            "JetBrains: Toolbox's folder, which has no version, and a folder named for the maker",
            vec![Exe("Local/Programs/JetBrains Rider/bin/rider64.exe")],
            "Local/Programs/JetBrains Rider/bin/rider64.exe",
            jetbrains(),
        ),
        Row {
            path: vec!["tools", "zed/bin"],
            ..starts(
                "Zed on PATH",
                vec![Exe("zed/bin/zed.exe")],
                "zed/bin/zed.exe",
                vec![AT_3],
            )
        },
        Row {
            path: vec!["apps/Code"],
            ..starts(
                "VS Code's own program on PATH",
                vec![Exe("apps/Code/Code.exe")],
                "apps/Code/Code.exe",
                vec!["-g", AT_3],
            )
        },
        Row {
            path: vec!["apps/cur"],
            ..starts(
                "Cursor's own program on PATH",
                vec![Exe("apps/cur/Cursor.exe")],
                "apps/cur/Cursor.exe",
                vec!["-g", AT_3],
            )
        },
        Row {
            path: vec!["apps/Code"],
            ..starts(
                "VS Code in its folder and on PATH: its folder first",
                vec![Exe("apps/Code/Code.exe"), Exe(CODE)],
                CODE,
                vec!["-g", AT_3],
            )
        },
        Row {
            path: vec!["apps/Code/bin"],
            ..starts(
                "VS Code through its .cmd on PATH, which is never started",
                vec![Exe("apps/Code/Code.exe"), Cmd("apps/Code/bin/code.cmd", "")],
                "apps/Code/Code.exe",
                vec!["-g", AT_3],
            )
        },
        Row {
            path: vec![
                "apps/cur/resources/app/codeBin",
                "apps/cur/resources/app/bin",
            ],
            ..starts(
                "Cursor through its .cmd on PATH; the code.cmd it ships is not VS Code",
                vec![
                    Exe("apps/cur/Cursor.exe"),
                    Cmd("apps/cur/resources/app/bin/cursor.cmd", ""),
                    Cmd("apps/cur/resources/app/codeBin/code.cmd", ""),
                ],
                "apps/cur/Cursor.exe",
                vec!["-g", AT_3],
            )
        },
        Row {
            setting: OpenFilesIn::Vscode,
            path: vec!["apps/cur/resources/app/codeBin"],
            reply: Err("VS Code wasn't found: choose another in Settings, Open files in"),
            started: vec![],
            ..starts(
                "a code.cmd with no VS Code around it",
                vec![Cmd("apps/cur/resources/app/codeBin/code.cmd", "")],
                "",
                vec![],
            )
        },
        Row {
            path: vec!["apps/GoLand/bin"],
            ..starts(
                "JetBrains: an IDE's own program on PATH",
                vec![Exe("apps/GoLand/bin/goland64.exe")],
                "apps/GoLand/bin/goland64.exe",
                jetbrains(),
            )
        },
        Row {
            path: vec!["scripts"],
            ..starts(
                "JetBrains: Toolbox's .cmd on PATH names the program, and is never started",
                vec![
                    Exe("my apps/IDEA/bin/idea64.exe"),
                    Cmd("scripts/idea.cmd", "my apps/IDEA/bin/idea64.exe"),
                ],
                "my apps/IDEA/bin/idea64.exe",
                jetbrains(),
            )
        },
        Row {
            path: vec!["scripts"],
            reply: Err(NO_EDITOR),
            started: vec![],
            ..starts(
                "JetBrains: a .cmd that names another program leads nowhere",
                vec![
                    Exe("apps/other/other.exe"),
                    Cmd("scripts/idea.cmd", "apps/other/other.exe"),
                ],
                "",
                vec![],
            )
        },
        Row {
            running: vec!["explorer.exe", "Cursor.exe"],
            ..starts(
                "auto: the second one runs",
                vec![Exe(ZED), Exe(CURSOR), Exe(CODE)],
                CURSOR,
                vec!["-g", AT_3],
            )
        },
        Row {
            running: vec!["Zed.exe", "Code.exe"],
            ..starts(
                "auto: two run, the first in order, Zed by its window's program",
                vec![Exe(CODE), Exe(ZED)],
                ZED,
                vec![AT_3],
            )
        },
        Row {
            running: vec!["WebStorm.exe", "codex.exe"],
            ..starts(
                "auto: none of them runs, the first in order",
                vec![Exe(CODE), Exe(CURSOR)],
                CURSOR,
                vec!["-g", AT_3],
            )
        },
        Row {
            setting: OpenFilesIn::Cursor,
            schemes: vec!["zed", "vscode"],
            reply: Err("Cursor wasn't found: choose another in Settings, Open files in"),
            started: vec![],
            ..starts("a forced editor missing", vec![Exe(ZED)], "", vec![])
        },
        Row {
            file: WEIRD,
            ..starts(
                "a space, &, % and Hebrew reach the editor unchanged",
                vec![Exe(CODE)],
                CODE,
                vec!["-g", "C:\\my work\\a&b 100%41\\שלום.rs:3"],
            )
        },
        Row {
            file: NETWORK,
            schemes: vec!["vscode"],
            ..starts(
                "a network path in an editor's own program",
                vec![Exe(CODE)],
                CODE,
                vec!["-g", r"\\server\share\a.rs:3"],
            )
        },
        Row {
            file: NETWORK,
            schemes: vec!["vscode"],
            reply: Err(NO_EDITOR),
            started: vec![],
            ..starts("a network path never goes to a URL", vec![], "", vec![])
        },
        Row {
            started: vec![],
            schemes: vec!["vscode"],
            urls: vec!["vscode://file/C:/work/src/a.rs:3"],
            ..starts("a registered scheme alone: its URL", vec![], "", vec![])
        },
        Row {
            line: None,
            started: vec![],
            schemes: vec!["cursor", "vscode"],
            urls: vec!["cursor://file/C:/work/src/a.rs"],
            ..starts(
                "two schemes and no line: the first in order",
                vec![],
                "",
                vec![],
            )
        },
        Row {
            file: WEIRD,
            started: vec![],
            schemes: vec!["zed"],
            urls: vec!["zed://file/C:/my%20work/a%26b%20100%2541/%D7%A9%D7%9C%D7%95%D7%9D.rs:3"],
            ..starts("a space, &, % and Hebrew in a URL", vec![], "", vec![])
        },
        Row {
            reply: Err(NO_EDITOR),
            started: vec![],
            ..starts("no editor", vec![], "", vec![])
        },
        Row {
            line: None,
            ..starts(
                "no line: the file alone",
                vec![Exe(CODE)],
                CODE,
                vec![r"C:\work\src\a.rs"],
            )
        },
    ]
}

/// The shells Windows has, on every row's `PATH`, recording, so a start through one is seen.
const SHELLS: [&str; 5] = ["cmd", "powershell", "pwsh", "sh", "bash"];

struct World {
    _dir: tempfile::TempDir,
    root: PathBuf,
    fakes: Vec<PathBuf>,
    switchboard: Switchboard,
}

/// A recording fake at `file`, an `.exe` on every platform.
fn exe(file: &Path) -> PathBuf {
    let folder = file.parent().unwrap();
    fs::create_dir_all(folder).unwrap();
    let name = if cfg!(windows) {
        file.file_stem()
    } else {
        file.file_name()
    };
    let recording = Behaviour {
        record: true,
        ..Behaviour::default()
    };
    fake(folder, name.unwrap().to_str().unwrap(), &recording)
}

fn world(row: &Row) -> World {
    isolated_home::set();
    HOST.set(Host {
        running: row.running.clone(),
        schemes: row.schemes.clone(),
        urls: vec![],
    });
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let shells = SHELLS.map(|shell| exe(&root.join(format!("shells/{shell}.exe"))));
    let mut fakes = shells.to_vec();
    for file in &row.have {
        match file {
            Exe(at) => fakes.push(exe(&root.join(at))),
            Cmd(at, target) => {
                let file = root.join(at);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                let target = root.join(target.split('/').collect::<PathBuf>());
                let script = format!(
                    "@echo off\r\necho x> \"%~f0.started\"\r\nstart \"\" %waitarg% \"{}\" %args%\r\n",
                    target.display()
                );
                fs::write(file, script).unwrap();
            }
        }
    }
    let path = ["shells"].iter().chain(&row.path);
    let switchboard = Switchboard {
        platform: Platform::Windows,
        path: path.map(|folder| root.join(folder)).collect(),
        applications: ["Local/Programs", "Program Files", "Program Files/JetBrains"]
            .map(|folder| root.join(folder))
            .to_vec(),
        send_deadline: Duration::from_secs(65),
        running: || HOST.with_borrow(|host| host.running.iter().map(|&p| p.into()).collect()),
        registered: |scheme| HOST.with_borrow(|host| host.schemes.contains(&scheme)),
        open_url: |url| {
            HOST.with_borrow_mut(|host| host.urls.push(url.into()));
            Ok(())
        },
    };
    World {
        _dir: dir,
        root,
        fakes,
        switchboard,
    }
}

impl World {
    /// Each fake's calls so far, by its path in the world.
    fn seen(&self) -> Vec<(String, Vec<String>)> {
        (self.fakes.iter())
            .flat_map(|fake| {
                let at = fake.strip_prefix(&self.root).unwrap().display();
                let at = at.to_string().replace('\\', "/");
                calls(fake)
                    .into_iter()
                    .map(move |call| (at.clone(), call.args))
            })
            .collect()
    }

    /// Waits until `want` calls have arrived in all: the editors start detached, so the reply comes before they record.
    fn arrived(&self, want: usize) {
        let end = Instant::now() + Duration::from_secs(10);
        while self.seen().len() < want && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Each fake's calls once `want` have arrived, and a moment more for one that should not.
    fn started(&self, want: usize) -> Vec<(String, Vec<String>)> {
        self.arrived(want);
        std::thread::sleep(MOMENT);
        self.seen()
    }
}

/// How long a program that should not have started gets to record its call.
const MOMENT: Duration = Duration::from_millis(200);

/// Every row's editor is started as its own program: no shell on `PATH` starts, no `.cmd` runs, and neither source names
/// one. The editor gets no `ELECTRON_RUN_AS_NODE`, with which Cursor and VS Code would start as plain Node.
// @law: switchboard-runs-fixed-programs
#[test]
fn windows_opens_the_file_in_the_editors_own_program_or_its_url() {
    isolated_home::set();
    // SAFETY: nextest runs each test in a process of its own, and this one has started no thread yet.
    unsafe { std::env::set_var("ELECTRON_RUN_AS_NODE", "1") };
    let mut opened = Vec::new();
    for row in rows() {
        let world = world(&row);
        let reply = (world.switchboard).open_file(row.setting, Path::new(row.file), row.line);
        assert_eq!(reply, row.reply.map_err(String::from), "{}", row.name);
        let urls = HOST.with_borrow(|host| host.urls.clone());
        assert_eq!(urls, row.urls, "{}: URLs", row.name);
        world.arrived(row.started.len());
        opened.push((row, world));
    }
    // One moment for the rows together.
    std::thread::sleep(MOMENT);
    for (row, world) in opened {
        let started: Vec<(String, Vec<String>)> = (row.started.iter())
            .map(|(at, args)| {
                (
                    at.to_string(),
                    args.iter().map(ToString::to_string).collect(),
                )
            })
            .collect();
        assert_eq!(world.seen(), started, "{}: started", row.name);
        for file in &row.have {
            if let Cmd(at, _) = file {
                let ran = world.root.join(format!("{at}.started")).exists();
                assert!(!ran, "{}: {at} was started", row.name);
            }
        }
        for call in world.fakes.iter().flat_map(|fake| calls(fake)) {
            let node = call.env.contains_key("ELECTRON_RUN_AS_NODE");
            assert!(!node, "{}: started as Node", row.name);
        }
    }
    for source in [
        include_str!("../src/switchboard.rs"),
        include_str!("../src/open_url.rs"),
    ] {
        for shell in SHELLS {
            for named in [format!("\"{shell}\""), format!("\"{shell}.exe\"")] {
                assert!(!source.contains(&named), "the source names {shell}");
            }
        }
    }
}

struct NoEffects;

impl Effects for NoEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
}

fn link(to: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(to, at).unwrap();
}

/// The app with `main` as its one saved project and `world`'s switchboard.
fn app(world: &World, main: &Path) -> App {
    let log = world.root.join("events.jsonl");
    let mut app = App::open_with(
        &log,
        Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap())),
        Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap())),
        Arc::new(FakeWriter),
        Arc::new(NoEffects),
    )
    .unwrap();
    app.projects = Projects::at(world.root.join("projects.json"));
    app.projects.register(main.to_str().unwrap()).unwrap();
    app.switchboard = world.switchboard.clone();
    app
}

/// The page's command opens a file of the project's checkout alone, as on macOS and Linux (`server/tests/switchboard.rs`).
#[test]
fn windows_opens_only_a_file_inside_a_checkout_of_the_project() {
    let world = world(&starts("", vec![Exe(CODE)], CODE, vec![]));
    let main = studio_test_support::repo_in(&world.root, "main");
    let other = studio_test_support::repo_in(&world.root, "other");
    fs::write(main.join("a b.rs"), "one\n").unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "Files"]);
    git(&main, &["worktree", "add", "-q", "-b", "feature", "../wt"]);
    let outside = world.root.join("outside.rs");
    fs::write(&outside, "outside\n").unwrap();
    link(&outside, &main.join("link.rs"));
    let app = app(&world, &main);
    let project = main.to_str().unwrap();
    let ask = |root: Option<&Path>, head: Option<Head>, path: &str| {
        let root = root.map(|root| root.display().to_string());
        switchboard::open_in_editor(&app, project, root, head, path, Some(1))
    };
    let open = |root: Option<&Path>, path: &str| ask(root, None, path);
    const OUTSIDE: &str = "That file is outside its checkout";
    for (root, path, why) in [
        (None, "../outside.rs", OUTSIDE),
        (
            None,
            r"C:\Windows\win.ini",
            if cfg!(windows) {
                OUTSIDE
            } else {
                "That file isn't there"
            },
        ),
        (None, outside.to_str().unwrap(), OUTSIDE),
        (None, "link.rs", OUTSIDE),
        (
            Some(&*other),
            "a b.rs",
            "That folder isn't one of the project's checkouts",
        ),
        (None, "gone.rs", "That file isn't there"),
    ] {
        assert_eq!(open(root, path), Err(why.into()), "{path}");
    }
    assert_eq!(world.started(0), vec![]);

    assert_eq!(open(Some(&main), "a b.rs"), Ok(Opened::Main));
    let started = world.started(1);
    assert_eq!(started.len(), 1);
    let worktree = world.root.join("wt");
    assert_eq!(open(Some(&worktree), "a b.rs"), Ok(Opened::Worktree));
    let feature = Head {
        branch: "feature".into(),
        commit: String::new(),
    };
    assert_eq!(ask(None, Some(feature), "a b.rs"), Ok(Opened::Worktree));
    // Windows only: elsewhere the file has no drive.
    #[cfg(windows)]
    {
        let real = main.canonicalize().unwrap().display().to_string();
        let file = format!(r"{}\a b.rs:1", real.strip_prefix(r"\\?\").unwrap());
        assert_eq!(started[0].1, ["-g".to_string(), file]);
    }
}

// Windows only: what Windows itself answers, which the rows above make up.
#[cfg(windows)]
#[test]
fn windows_tells_which_programs_run_and_which_schemes_are_registered() {
    let here = Switchboard::here();
    let this = std::env::current_exe().unwrap();
    let name = this.file_name().unwrap().to_str().unwrap().to_string();
    let running = (here.running)();
    assert!(running.contains(&name), "{name} in {running:?}");
    assert!((here.registered)("http"));
    assert!(!(here.registered)("plotkeeper-no-such-scheme"));
    let programs = std::env::var_os("ProgramFiles").unwrap();
    assert!(here.applications.contains(&programs.into()));
}

/// A relative folder on `PATH`, such as an empty entry, is the folder plotkeeper was started in, which may be a repository
/// with an `.exe` of its own.
#[test]
fn a_relative_folder_on_path_is_not_searched() {
    let row = Row {
        path: vec!["repo"],
        ..starts("", vec![Exe("repo/Code.exe")], "repo/Code.exe", vec![])
    };
    let mut world = world(&row);
    std::env::set_current_dir(world.root.join("repo")).unwrap();
    world.switchboard.path = vec![PathBuf::new(), PathBuf::from(".")];
    let reply = (world.switchboard).open_file(row.setting, Path::new(row.file), row.line);
    assert_eq!(reply, Err(NO_EDITOR.into()));
    // The temporary folder can't be removed on Windows while it is the current one.
    std::env::set_current_dir(std::env::temp_dir()).unwrap();
}

// Windows only: no other platform has a path that names another machine or a device.
/// A file name from a repository can be a network or a device path. It is refused before Windows opens it, which would
/// contact the server it names: the pipe's one connection is still there to take.
#[cfg(windows)]
#[test]
fn a_path_to_a_server_or_a_device_is_refused_without_being_opened() {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE,
        Storage::FileSystem::PIPE_ACCESS_DUPLEX,
        System::Pipes::{CreateNamedPipeW, PIPE_ACCEPT_REMOTE_CLIENTS},
    };
    let world = world(&starts("", vec![Exe(CODE)], CODE, vec![]));
    let main = studio_test_support::repo_in(&world.root, "main");
    let app = app(&world, &main);
    let mut opened = Vec::new();
    for at in [
        r"\\.\pipe\",
        r"\\?\pipe\",
        r"\\localhost\pipe\",
        "//localhost/pipe/",
    ] {
        let name = format!("plotkeeper-editor-{}", std::process::id());
        let local = format!(r"\\.\pipe\{name}");
        let wide: Vec<u16> = local.encode_utf16().chain([0]).collect();
        // SAFETY: `wide` is NUL-terminated and lives through the call; null selects the default security.
        let pipe = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                // `\\localhost` comes in as a remote client.
                PIPE_ACCEPT_REMOTE_CLIENTS,
                1,
                4096,
                4096,
                0,
                std::ptr::null(),
            )
        };
        assert_ne!(pipe, INVALID_HANDLE_VALUE);
        // SAFETY: the valid handle is ours to close.
        let _pipe = unsafe { OwnedHandle::from_raw_handle(pipe) };
        let path = format!("{at}{name}");
        let reply =
            switchboard::open_in_editor(&app, main.to_str().unwrap(), None, None, &path, None);
        assert_eq!(
            reply,
            Err("That file is outside its checkout".into()),
            "{path}"
        );
        if let Err(e) = fs::File::open(&local) {
            opened.push(format!("{path}: {e}"));
        }
    }
    assert!(opened.is_empty(), "opened: {opened:#?}");
}

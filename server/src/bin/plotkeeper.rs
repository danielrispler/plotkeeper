//! `plotkeeper`: serves the learning layer as a local page and opens the browser on it (danielrispler/plotkeeper#325, spec #319).
//! Started by hand in a terminal. A second one for the same data folder opens the browser on the first and exits; Ctrl+C stops it.
//!
//! `plotkeeper install` wires the agents it finds to plotkeeper's hooks, and `plotkeeper uninstall` reverses it (#357); both
//! take agents' names, for those alone (#1551).
//! A first start asks in the terminal before it wires the agents found with no answer yet, and serves either way (#434).
//!
//! Each start refreshes the hooks' copies of `plotkeeper-hook` and `plotkeeper-answer` in the data folder's `bin/` (#356).
//! The first start of the day-file version then moves the old `events.jsonl` into the day files, and stops instead when
//! the copies do not match this build (spec #1072, "The migration").
//!
//! `plotkeeper statusline` is Claude Code's status line: it prints a link to the page for the session on its stdin (spec #873).
//!
//! `plotkeeper ruled-out <session> [--redo]` distils a past session's ruled-out notes through the running server's API (spec #1134,
//! "The CLI").
//!
//! `plotkeeper --version` prints the version, the npm package's (#368).
//!
//! A start in a git repository adds its project to the saved list and opens the page on its map (spec #753, "Projects"): a first
//! start in process, a second through the running server's API.
//!
//! `PLOTKEEPER_NO_BROWSER=1` leaves the browser closed (the URL is printed either way), for tests.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    io::IsTerminal,
    path::Path,
    process::ExitCode,
    sync::{Arc, mpsc},
    thread,
};
use studio_server::{
    App, ServerEffects, hook_check, hook_copies, install,
    lock::{self, Instance},
    migrate,
    open_url::open_url,
    personal_map,
    saved_diffs::CleanUp,
    session_files::SessionFiles,
    web::{self, Web},
};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}

/// The page's address; with a project, the page opens on its map, which the fragment names, as the token's redirect keeps it.
fn address(port: u16, token: &str, project: Option<&str>) -> String {
    let mut url = format!("http://127.0.0.1:{port}/?token={token}");
    if let Some(project) = project {
        url.push_str("#project=");
        for byte in project.bytes() {
            if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
                url.push(char::from(byte));
            } else {
                // Writing to a `String` cannot fail.
                write!(url, "%{byte:02X}").ok();
            }
        }
    }
    url
}

/// Start-up registration: adds the project of the folder this start is in, when it is in a git repository, by `add`, and returns
/// it. A failure is said, and the page opens anyway on the project shown last.
fn register(add: impl FnOnce(&str) -> Result<Option<String>, String>) -> Option<String> {
    let folder = std::env::current_dir().ok()?.display().to_string();
    studio_understanding::worktree_root(&folder)?;
    match add(&folder) {
        Ok(project) => project,
        Err(e) => {
            eprintln!("plotkeeper: could not add {folder} to the projects ({e})");
            None
        }
    }
}

/// Prints the address and opens the browser on it, unless `PLOTKEEPER_NO_BROWSER` is set.
fn show(url: &str) {
    println!("plotkeeper: {url}");
    if std::env::var_os("PLOTKEEPER_NO_BROWSER").is_some() {
        return;
    }
    if let Err(e) = open_url(url) {
        eprintln!("plotkeeper: could not open the browser ({e}); open the address above");
    }
}

const USAGE: &str = "usage: plotkeeper [install [--yes] [agents] | uninstall [agents] | statusline | map check | map scan | ruled-out <session> [--redo] | --version | --help]

  plotkeeper            serve the page on 127.0.0.1 and open it
  plotkeeper install [--yes] [agents]
                        connect the agents named, or ask which of those on the PATH to connect; with --yes or no
                        terminal it asks nothing and connects each one except one you said no to, which it names
  plotkeeper uninstall [agents]
                        disconnect the agents named and keep the others, or disconnect them all and remove plotkeeper's
                        hooks; your recorded history stays
                        agents: claude, agy, codex, cursor, copilot, qwen, opencode, cline
  plotkeeper statusline Claude Code's status line (its JSON on stdin)
  plotkeeper map check  check the system map of the repository you are in
  plotkeeper map scan   scan the repository for a first system map
  plotkeeper ruled-out <session> [--redo]
                        write the ruled-out notes of a session's ended turns, by its id or a unique prefix, through the
                        running plotkeeper (--redo: from scratch, keeping dismissals)";

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("plotkeeper {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if matches!(std::env::args().nth(1).as_deref(), Some("--help" | "-h")) {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    studio_server::uptime();
    let Some(home) = std::env::home_dir() else {
        eprintln!("plotkeeper: no home folder");
        return ExitCode::FAILURE;
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["install", ref names @ ..] => return done("install", connect(&home, names)),
        ["uninstall", ref names @ ..] => return done("uninstall", disconnect(&home, names)),
        // Claude Code's status line (spec #873): its JSON on stdin, one link to the page on stdout, and the plan's numbers saved.
        ["statusline"] => {
            let mut input = String::new();
            // An unreadable stdin reads as no session: the link still goes to the page.
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).ok();
            let data = studio_hook::data_dir(&home);
            // The plan's four numbers, for plan detection (spec #1056).
            studio_server::statusline::save_limits(&input, &data);
            print!("{}", studio_server::statusline::line(&input, &data));
            return ExitCode::SUCCESS;
        }
        // The checker's own `check`, which `system-map check` also runs, and the free scan; its other commands stay its own.
        ["map", "check" | "scan", ..] => {
            let command = args[1..].to_vec();
            let command = if args[1] == "check" {
                checked_map(command)
            } else {
                command
            };
            return system_map::cli::main("plotkeeper map", command, &["check", "scan"]);
        }
        ["ruled-out", session] => return ruled_out(&home, session, false),
        ["ruled-out", session, "--redo"] => return ruled_out(&home, session, true),
        _ => {
            eprintln!(
                "plotkeeper: unknown command {:?}; run plotkeeper, plotkeeper install [--yes] [agents], plotkeeper uninstall [agents], plotkeeper statusline, plotkeeper map check, plotkeeper map scan, plotkeeper ruled-out <session> [--redo], plotkeeper --version or plotkeeper --help",
                args.join(" ")
            );
            return ExitCode::FAILURE;
        }
    }
    start(&home, cfg!(windows))
}

fn start(home: &std::path::Path, windows: bool) -> ExitCode {
    let log = studio_hook::event_log(home);
    let data = studio_hook::data_dir(home);
    let held = match lock::acquire(&data) {
        Ok(Instance::First(held)) => held,
        Ok(Instance::Second(running)) => {
            if let Some(line) = running.version_notice(env!("CARGO_PKG_VERSION")) {
                eprintln!("{line}");
            }
            // Its folder joins the running one's list, which opens the page on it; a failure is said and the page opens anyway.
            let project =
                register(|folder| web::register_with(running.port, &running.token, folder));
            show(&address(running.port, &running.token, project.as_deref()));
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("plotkeeper: {e}");
            return ExitCode::FAILURE;
        }
    };
    // Before the migration and the read loop, which move the saved state or write one.
    if let Err(e) = CleanUp::beside(&log).mark() {
        eprintln!("plotkeeper: could not note whether an earlier version ran here ({e})");
    }
    // A second start says nothing of this: it only opens the first one's page.
    if std::env::current_dir().is_ok_and(|folder| studio_server::projects::is_temporary(&folder)) {
        eprintln!(
            "plotkeeper: this folder is under a temporary folder, so it can't be a project; clone your repository under your home folder and start plotkeeper there"
        );
    }
    let copies = refresh_hook_copies(home);
    // Before the read loop and the web server, which read only the day files (spec #1072, "The migration").
    let now = studio_workbench::clock::now_ms();
    if let Err(line) = migrate::migrate(&log, copies.clone(), now, &mut std::io::stderr()) {
        eprintln!("{line}");
        return ExitCode::FAILURE;
    }
    if let Err(why) = copies {
        eprintln!("plotkeeper: {why}; the hooks keep the copies they have");
    }
    wire_on_start(home);
    if log::set_logger(&studio_server::LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    // Before the read loop, the web server and every thread they start: a panic on any of them stops plotkeeper.
    studio_server::exit_on_panic(|code| std::process::exit(code));
    match run(&log, held, &studio_hook::bin_dir(home), windows) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("plotkeeper: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `map check`'s arguments with the repository's Personal map as `--map` when that is the one the user sees (#1744), or the only one in the checkout, so the check reads it
/// from any worktree, and says so. `--commit`, `--base` and `--map` keep their own map: commits and a file given.
fn checked_map(mut args: Vec<String>) -> Vec<String> {
    if args
        .iter()
        .any(|a| matches!(a.as_str(), "--commit" | "--base" | "--map"))
    {
        return args;
    }
    let root = args
        .iter()
        .position(|a| a == "--root")
        .and_then(|i| args.get(i + 1))
        .map_or(".", String::as_str);
    let root = Path::new(root);
    // A checkout without the team's map has no other one to check.
    if (personal_map::on_screen(root) || !root.join(system_map::MAP_FILE).exists())
        && let Some(file) = personal_map_of(root)
    {
        eprintln!(
            "plotkeeper map: checked your Personal map, {}",
            file.display()
        );
        args.extend(["--map".into(), file.to_string_lossy().into_owned()]);
    }
    args
}

/// The Personal map of the repository that holds `folder`, when it has one (#1743): `personal_map::file` answers the team's
/// `system-map.json` otherwise.
fn personal_map_of(folder: &Path) -> Option<std::path::PathBuf> {
    let file = personal_map::file(folder);
    (file != folder.join(system_map::MAP_FILE)).then_some(file)
}

/// `plotkeeper ruled-out` (spec #1134, "The CLI"): asks the running plotkeeper for the plan of session `session`'s run, then the run,
/// so the server stays the only writer of the store and the writer's queue; prints the calls, then the notes stored and their count.
/// The API answers once per call, so the notes print when the run ends.
fn ruled_out(home: &std::path::Path, session: &str, redo: bool) -> ExitCode {
    let fail = |why: String| {
        eprintln!("plotkeeper ruled-out: {why}");
        ExitCode::FAILURE
    };
    let Some(running) = lock::running(&studio_hook::data_dir(home)) else {
        return fail(
            "plotkeeper is not running; start it with plotkeeper, then run this again".into(),
        );
    };
    let args = serde_json::json!({ "session": session, "redo": redo });
    // The run takes a writer call per turn, so neither waits on a clock.
    let call = |command: &str| web::call_with(running.port, &running.token, command, &args, None);
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let calls = call("ruled_out_plan")
        .and_then(|n| serde_json::from_value::<usize>(n).map_err(|e| e.to_string()));
    let calls = match calls {
        Ok(calls) => calls,
        Err(why) => return fail(why),
    };
    println!("{calls} call{} to the summaries writer", plural(calls));
    if calls == 0 {
        return ExitCode::SUCCESS;
    }
    let notes = call("ruled_out_run").and_then(|notes| {
        serde_json::from_value::<Vec<studio_understanding::RuledOutNote>>(notes)
            .map_err(|e| e.to_string())
    });
    let notes = match notes {
        Ok(notes) => notes,
        Err(why) => return fail(why),
    };
    for note in &notes {
        let who = note.who();
        println!("{who} · {} · {}", note.parts.join(", "), note.text);
    }
    println!("{} note{} stored", notes.len(), plural(notes.len()));
    ExitCode::SUCCESS
}

/// The folder this executable is in, where the hook binaries ship.
fn beside() -> std::io::Result<std::path::PathBuf> {
    let exe = std::env::current_exe()?.canonicalize()?;
    Ok(exe
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default())
}

/// `plotkeeper install [--yes] [names…]`: it asks which agents to connect when it has a terminal, no name and no `--yes`.
fn connect(home: &Path, args: &[&str]) -> Result<(), String> {
    let mut names = args.to_vec();
    names.retain(|arg| *arg != "--yes");
    let agents = install::parse_names(&names)?;
    let beside = beside().map_err(|e| format!("could not find its own executable ({e})"))?;
    let path = std::env::var_os("PATH");
    let asks = names.len() == args.len() && std::io::stdin().is_terminal();
    let (mut answers, mut question) = (std::io::stdin().lock(), std::io::stderr());
    let terminal = asks.then_some((&mut answers as _, &mut question as _));
    let mut out = std::io::stdout();
    install::install(
        home,
        &beside,
        path.as_deref(),
        &studio_server::settings::summaries_notice(home, path.as_deref(), cfg!(windows)),
        &agents,
        terminal,
        &mut out,
    )
}

/// `plotkeeper uninstall [names…]`: with names, those agents alone, and the saved diffs stay without a question.
fn disconnect(home: &Path, names: &[&str]) -> Result<(), String> {
    let agents = install::parse_names(names)?;
    let path = std::env::var_os("PATH");
    let mut out = std::io::stdout();
    println!("plotkeeper uninstall");
    if !agents.is_empty() {
        return install::uninstall_named(home, path.as_deref(), &agents, &mut out);
    }
    install::uninstall_with(home, path.as_deref(), &mut out, || {
        let mut maps = BTreeMap::new();
        let failed = uninstall_diffs(home, &mut maps);
        // Last, so the maps that stay are what uninstall ends with (#1744).
        for (file, project) in maps {
            println!("Your map of {project} stays: {}", file.display());
        }
        failed
    })
}

/// The exit code of `verb`, with its error said.
fn done(verb: &str, done: Result<(), String>) -> ExitCode {
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("plotkeeper {verb}: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Resume as at startup, then replay only complete lines after the saved position.
/// Uninstall must neither prune the log nor start the live reader (which anchors trees).
fn recorded_turn_roots(log: &Path) -> std::io::Result<BTreeSet<String>> {
    use std::io::{BufRead, BufReader, Seek, SeekFrom};

    let core = std::sync::Mutex::new(studio_core::Studio::default());
    let at = studio_server::resume(&core, log);
    let mut core = core.into_inner().unwrap();
    let days = studio_hook::day_files(log)?;
    let first = at
        .as_ref()
        .and_then(|pos| days.iter().position(|day| day.ends_with(&pos.file)))
        .unwrap_or(0);
    for day in &days[first..] {
        let name = day.file_name().unwrap().to_str().unwrap();
        let mut file = std::fs::File::open(day)?;
        if let Some(pos) = &at
            && pos.file == name
        {
            file.seek(SeekFrom::Start(pos.offset))?;
        } else {
            core.next_file(name);
        }
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line)? > 0 && line.ends_with(b"\n") {
            core.replay(&String::from_utf8_lossy(&line));
            line.clear();
        }
    }
    Ok(core.turn_roots().map(str::to_owned).collect())
}

/// Saved diffs outlive the install record, so look for them on every uninstall.
/// `maps` gets the Personal map of each project plotkeeper knows that has one, keyed by its file, so a repository's worktrees
/// give one line: its project's name is that of the main checkout.
fn uninstall_diffs(home: &Path, maps: &mut BTreeMap<std::path::PathBuf, String>) -> usize {
    let mut failed = 0;
    let log = studio_hook::event_log(home);
    let mut repositories = BTreeMap::new();
    let mut roots = match recorded_turn_roots(&log) {
        Ok(roots) => roots,
        Err(e) => {
            println!("  failed: could not read turns in {}: {e}", log.display());
            failed += 1;
            BTreeSet::new()
        }
    };
    roots.extend(studio_server::projects::recorded_projects(&log));
    // The sessions that left memory and the state. Opening their files writes nothing.
    let stored = SessionFiles::open(studio_hook::data_dir(home).join("sessions"));
    roots.extend(stored.summaries().flat_map(|s| s.roots.iter().cloned()));
    // The deleted sessions whose refs could not be deleted yet are in none of these.
    let deleting = studio_server::folders_with_refs(&studio_hook::data_dir(home));
    let (folders, unread) = deleting.unwrap_or_else(|e| {
        println!("  failed: could not list the unfinished deletions: {e}");
        failed += 1;
        Default::default()
    });
    roots.extend(folders);
    for file in stored.unread().into_iter().chain(unread) {
        println!(
            "  failed: could not read {}: a repository's saved diffs may be missed",
            file.display()
        );
        failed += 1;
    }
    for root in roots {
        let path = Path::new(&root);
        if let Ok(false) = path.try_exists() {
            println!("  skipped {root} (folder no longer exists)");
            continue;
        }
        if let Some(file) = personal_map_of(path) {
            let project = studio_workbench::main_checkout(path)
                .ok()
                .and_then(|main| {
                    Path::new(&main)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                })
                .unwrap_or_else(|| root.clone());
            maps.entry(file).or_insert(project);
        }
        match studio_understanding::SavedDiffs::find(path) {
            Ok(Some(diffs)) => {
                repositories
                    .entry(diffs.repository().to_owned())
                    .or_insert((root, diffs));
            }
            Ok(None) => {}
            Err(e) => {
                println!("  failed: could not check {root} for saved diffs: {e}");
                failed += 1;
            }
        }
    }
    let count = repositories.len();
    if count == 0 {
        return failed;
    }
    let noun = if count == 1 {
        "repository"
    } else {
        "repositories"
    };
    let stdin = std::io::stdin();
    let mut answer = String::new();
    if stdin.is_terminal() {
        eprint!(
            "Also delete plotkeeper's saved diffs from {count} {noun}? Old sessions will lose their diffs. Your Git commits and branches are not touched. [y/N] "
        );
        if stdin.read_line(&mut answer).is_err() {
            answer.clear();
        }
    }
    if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        println!("  kept plotkeeper's saved diffs in {count} {noun}");
        return failed;
    }
    for (root, diffs) in repositories.into_values() {
        match diffs.delete() {
            Ok(()) => println!("  deleted plotkeeper's saved diffs from {root}"),
            Err(e) => {
                println!("  failed: {root}: {e}");
                failed += 1;
            }
        }
    }
    failed
}

/// The first start's wiring step (#434): rewires the wired harnesses whose fingerprint changed (#438), then asks in the
/// terminal, when stdin is one, which of the harnesses found with no answer to connect, and wires those. A failure is
/// said and the server starts anyway.
fn wire_on_start(home: &std::path::Path) {
    let beside = match beside() {
        Ok(beside) => beside,
        Err(e) => {
            eprintln!("plotkeeper: could not find its own executable ({e}); nothing was connected");
            return;
        }
    };
    let stdin = std::io::stdin();
    let mut lock;
    let terminal: Option<&mut dyn std::io::BufRead> = if stdin.is_terminal() {
        lock = stdin.lock();
        Some(&mut lock)
    } else {
        None
    };
    let path = std::env::var_os("PATH");
    if let Err(e) = install::wire_on_start(
        home,
        &beside,
        path.as_deref(),
        &studio_server::settings::summaries_notice(home, path.as_deref(), cfg!(windows)),
        cfg!(windows),
        terminal,
        // What it would change, its question and what it did go to stderr, as plotkeeper's reports do, so stdout's
        // first line stays the page's address and `plotkeeper > log` still shows the question.
        &mut std::io::stderr(),
    ) {
        eprintln!("plotkeeper: connecting stopped: {e}; run plotkeeper install to retry");
    }
}

/// Brings the hooks' copies in the data folder's `bin/` up to the hook binaries beside this executable (#356), so an
/// upgrade reaches the hooks at this start. Returns why they do not match this build when they do not.
fn refresh_hook_copies(home: &std::path::Path) -> Result<(), String> {
    let beside = beside().map_err(|e| format!("could not find its own executable ({e})"))?;
    match hook_copies::refresh(&beside, &studio_hook::bin_dir(home)) {
        Ok(done) => hook_copies::missing(&done, &beside).map_or(Ok(()), Err),
        Err(e) => Err(format!("could not refresh the hooks' copies ({e})")),
    }
}

fn run(
    log: &std::path::Path,
    held: lock::Held,
    bin: &std::path::Path,
    windows: bool,
) -> std::io::Result<()> {
    let (writer_notices, writer_notice_reader) = mpsc::channel::<Option<String>>();
    // The Test gate is read before the writer makes its folder, which the gate's first look reads (spec #320).
    let summaries_on = studio_server::settings::summaries_open(log.parent().unwrap_or(log));
    let effects = Arc::new(ServerEffects::default());
    let mut app = App::open(log, effects.clone(), writer_notices)?;
    if windows {
        app.hook_block.take();
    }
    let app = Arc::new(app);
    effects.attach(&app);
    // The writer settings.json names takes effect at start, with no page open to save it.
    app.writer
        .use_writer(studio_server::settings::summary_writer());
    app.writer
        .use_base_url(studio_server::settings::openai_base_url());
    studio_server::set_summaries_on(&app, summaries_on);
    // The background runs a start before left: the running ones go on, the queued ones take their turn.
    app.runner.pick_up();
    // The micro-worlds whose run ended meanwhile are checked now, and the map text reviews' answers read; a Map draft's group
    // whose run was lost fails, retryable.
    app.worlds.pick_up();
    app.reviews.pick_up();
    app.drafts.pick_up();
    app.law_drafts.pick_up();
    let project = register(|folder| studio_server::register_folder(&app, folder));
    let token = held.token()?;
    let page = Web::start(
        app.clone(),
        embedded::ASSETS,
        token.clone(),
        web::DEFAULT_PORT,
    )?;
    app.events.set(page.sink());
    studio_server::LOGGER.send_errors_to(page.sink());
    held.publish(page.port(), &token)?;

    studio_server::forward_writer_notices(&app, writer_notice_reader);
    let following = app.clone();
    let log = log.to_path_buf();
    thread::spawn(move || studio_server::follow(&following, &log));

    let (stop, stopped) = mpsc::channel();
    ctrlc::set_handler(move || {
        // The receiver may have gone, and then no one waits for this.
        stop.send(()).ok();
    })
    .map_err(std::io::Error::other)?;
    thread::scope(|scope| {
        if windows {
            scope.spawn(|| {
                // Publish the result even if a redirected terminal stops reading.
                let mut report = Vec::new();
                let blocked = hook_check::check(bin, windows, false, &mut report);
                app.hook_block
                    .set(blocked)
                    .expect("one hook check per start");
                std::io::Write::write_all(&mut std::io::stderr(), &report).ok();
            });
        }
        show(&address(page.port(), &token, project.as_deref()));
        // A closed channel or a timeout both mean carry on.
        stopped.recv().ok();
    });
    // The stores write by temp file and rename, so a stop between writes leaves them whole.
    page.stop();
    drop(held);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{BufRead, BufReader},
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    use studio_test_support::fake::{Behaviour, fake};

    /// The first start in this process's home, with a hook's copy that answers after `seconds` and no answer copy.
    fn start_with_a_hook_that_takes(seconds: u64) {
        let home = std::env::var_os("HOME").unwrap();
        let home = std::path::Path::new(&home);
        let bin = studio_hook::bin_dir(home);
        fs::create_dir_all(&bin).unwrap();
        fake(
            &bin,
            "plotkeeper-hook",
            &Behaviour {
                wait: Duration::from_secs(seconds),
                ..Behaviour::default()
            },
        );
        // The absent answer copy must reach the first wired reply even while its peer is being checked.
        assert_eq!(start(home, true), ExitCode::SUCCESS);
    }

    #[test]
    fn the_address_precedes_the_timeout_and_wired_waits_for_the_block() {
        // Run the real first start in a fresh process, with the Windows decision on every host. The variable holds how
        // many seconds the hook's copy takes to answer.
        const CHILD: &str = "PLOTKEEPER_TEST_CHECK_SECONDS";
        if let Ok(seconds) = std::env::var(CHILD) {
            return start_with_a_hook_that_takes(seconds.parse().unwrap());
        }
        for (seconds, hangs) in [("8", true), ("0", false)] {
            let home = tempfile::tempdir().unwrap();
            let log = home.path().join("terminal");
            // The isolated executable has no sibling hooks to refresh over the deliberately missing answer copy.
            let exe = home
                .path()
                .join(format!("start-test{}", std::env::consts::EXE_SUFFIX));
            fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
            let began = Instant::now();
            let mut child = Command::new(exe)
                .args([
                    "--exact",
                    "tests::the_address_precedes_the_timeout_and_wired_waits_for_the_block",
                    "--nocapture",
                ])
                .env(CHILD, seconds)
                .env("HOME", home.path())
                .env("USERPROFILE", home.path())
                .env_remove("XDG_DATA_HOME")
                .env_remove("XDG_CACHE_HOME")
                .env("PLOTKEEPER_CARD_WRITER", "fake")
                .env("PLOTKEEPER_NO_BROWSER", "1")
                .env("PATH", home.path())
                .current_dir(home.path())
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(fs::File::create(&log).unwrap())
                .spawn()
                .unwrap();
            let address = BufReader::new(child.stdout.take().unwrap())
                .lines()
                .map_while(Result::ok)
                .find_map(|line| {
                    line.split_once("plotkeeper: http://127.0.0.1:")
                        .map(|(_, address)| address.to_owned())
                });
            let before = fs::read_to_string(&log).unwrap();
            let reply = address
                .as_deref()
                .and_then(|address| address.split_once("/?token="))
                .map(|(port, token)| {
                    web::call_with(
                        port.parse().unwrap(),
                        token,
                        "wired",
                        &serde_json::json!({}),
                        Some(Duration::from_secs(5)),
                    )
                });
            let waited = began.elapsed();
            // The page can receive the result just before the worker writes its terminal line.
            let until = Instant::now() + Duration::from_secs(2);
            let after = loop {
                let text = fs::read_to_string(&log).unwrap();
                // The answer copy's refusal is said last. Its name alone is not enough: the missing copies' line has it too.
                if text.contains("Windows could not start") || Instant::now() >= until {
                    break text;
                }
                thread::sleep(Duration::from_millis(10));
            };
            child.kill().ok();
            child.wait().unwrap();
            assert!(address.is_some(), "no address: {before}");
            assert!(
                !before.contains("did not answer within 1 second"),
                "start waited: {before}"
            );
            assert!(
                !hangs || waited >= Duration::from_secs(1),
                "wired answered in {waited:?}"
            );
            assert_eq!(
                after.contains("did not answer within 1 second"),
                hangs,
                "the timeout: {after}"
            );
            assert!(
                after.contains("Windows could not start"),
                "missing block: {after}"
            );
            assert!(
                !after.contains(" started"),
                "a healthy copy is said: {after}"
            );
            let reply = reply.unwrap().unwrap();
            assert_eq!(reply["wired"], false);
            assert!(
                reply["blocked"]
                    .as_str()
                    .is_some_and(|s| s.contains("plotkeeper-answer")),
                "{reply}"
            );
        }
    }
}

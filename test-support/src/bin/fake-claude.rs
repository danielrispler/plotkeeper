//! File-controlled Claude Code double for the local first-map browser journey.

// Unix only: First map background runs and launcher cleanup require Unix process groups.
#[cfg(unix)]
fn main() -> std::io::Result<()> {
    use std::{
        env, fs, io,
        path::Path,
        thread,
        time::{Duration, Instant},
    };
    use studio_test_support::{LauncherGuard, fake};

    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [install, path] if install == "--install" => fake::place(Path::new(path)),
        [stop, runs] if stop == "--stop-launchers" => drop(LauncherGuard::new(runs)),
        // Plotkeeper discovers tools with a login shell. Restrict that lookup to this double,
        // since the system's login profile can put an installed Claude back ahead of the fake.
        [login, lookup] if login == "-lc" && lookup == "command -v claude" => {
            println!("{}", env::current_exe()?.display());
        }
        [login, _] if login == "-lc" => std::process::exit(1),
        [version] if version == "--version" => println!("2.1.325 (Claude Code)"),
        _ => {
            let prompt = args
                .windows(2)
                .find(|pair| pair[0] == "-p")
                .map(|pair| &pair[1])
                .ok_or_else(|| io::Error::other("fake claude expected a -p prompt"))?;
            let inbox = env::var("PLOTKEEPER_JOURNEY_INBOX").map_err(io::Error::other)?;
            let id = std::process::id();
            let request = Path::new(&inbox).join(format!("{id}.request"));
            let reply = request.with_extension("reply");
            // Publish the complete prompt, then wait until the harness publishes the complete answer.
            fake::write_whole(&request, prompt);
            let deadline = Instant::now() + Duration::from_secs(90);
            loop {
                match fs::read_to_string(&reply) {
                    Ok(answer) => {
                        println!("{answer}");
                        break;
                    }
                    Err(err)
                        if err.kind() == io::ErrorKind::NotFound && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(25));
                    }
                    Err(err) => {
                        return Err(io::Error::other(format!(
                            "waiting for {}: {err}",
                            reply.display()
                        )));
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn main() {
    eprintln!("The first-map browser journey requires Unix.");
    std::process::exit(1);
}

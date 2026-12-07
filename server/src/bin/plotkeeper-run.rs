//! `plotkeeper-run <run's folder>`: the launcher of one background run (spec danielrispler/plotkeeper#378, ticket #390).
//! plotkeeper starts it, in a process group of its own, and it outlives plotkeeper: it runs the run's setup command and
//! its harness, keeps the run's time limit, and writes the final status (`studio_server::runner::launch`). Not run by hand.

use std::process::ExitCode;

#[cfg(windows)]
fn main() -> ExitCode {
    eprintln!("{}", studio_server::runner::RUNS_NEED_A_SANDBOX);
    ExitCode::FAILURE
}

// Unix only: the launcher runs a harness in its own process group.
#[cfg(unix)]
fn main() -> ExitCode {
    let Some(dir) = std::env::args_os().nth(1) else {
        eprintln!("usage: plotkeeper-run <run's folder>");
        return ExitCode::FAILURE;
    };
    match studio_server::runner::launch(std::path::Path::new(&dir)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("plotkeeper-run: {e}");
            ExitCode::FAILURE
        }
    }
}

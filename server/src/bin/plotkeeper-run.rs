//! `plotkeeper-run <run's folder>`: the launcher of one background run (spec danielrispler/plotkeeper#378, ticket #390;
//! Windows, #1293). plotkeeper starts it detached, and it outlives plotkeeper: it runs the run's setup command and its
//! harness, keeps the run's time limit, and writes the final status (`studio_server::runner::launch`). Not run by hand.

use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(dir) = std::env::args_os().nth(1) else {
        eprintln!("usage: plotkeeper-run <run's folder>");
        return ExitCode::FAILURE;
    };
    match studio_server::runner::launch(std::path::Path::new(&dir)) {
        Ok(()) => {
            // Planted for #1628's trial: the launcher outlives its run.
            std::thread::sleep(std::time::Duration::from_secs(45));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("plotkeeper-run: {e}");
            ExitCode::FAILURE
        }
    }
}

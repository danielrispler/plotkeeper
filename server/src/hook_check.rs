//! The Windows check of the two hook copies, after install or at start (#1157).

use std::{
    io::{self, Write},
    path::Path,
    process::Command,
    thread,
    time::Duration,
};
use studio_workbench::run::{Probe, probe};

/// Checks both copies in `bin` on Windows and returns what to say of those Windows refuses to start. `out` gets a line for
/// each refusal, slow copy and other exit, and with `started_too`, which install gives, for each copy that started.
pub fn check(bin: &Path, windows: bool, started_too: bool, out: &mut dyn Write) -> Option<String> {
    // A unit test's fake copy can take over a second to start on a slow runner (#1196); `server/src/bin/plotkeeper.rs`
    // tests the real limit.
    let limit = Duration::from_secs(if cfg!(test) { 30 } else { 1 });
    check_within(limit, bin, windows, started_too, out)
}

/// [`check`], with `limit`, in whole seconds, as the time each copy has to answer.
pub fn check_within(
    limit: Duration,
    bin: &Path,
    windows: bool,
    started_too: bool,
    out: &mut dyn Write,
) -> Option<String> {
    if !windows {
        return None;
    }
    thread::scope(|scope| {
        let copies = studio_hook::HOOK_BINARIES.map(|name| {
            scope.spawn(move || {
                let path = bin.join(name);
                let result = probe(Command::new(&path).arg("--check"), limit);
                (path, result)
            })
        });
        let mut blocks = Vec::new();
        for copy in copies {
            let (path, result) = copy.join().unwrap();
            let file = path.display();
            let line = match result {
                Probe::Exited(status) if status.success() => {
                    if !started_too {
                        continue;
                    }
                    format!("{file} started")
                }
                Probe::Exited(status) => format!("{file} exited with {status}"),
                Probe::TimedOut => {
                    let seconds = limit.as_secs();
                    let s = if seconds == 1 { "" } else { "s" };
                    format!("{file} did not answer within {seconds} second{s}")
                }
                Probe::WaitFailed(e) => format!("could not read the exit status of {file}: {e}"),
                Probe::Refused(e) => {
                    let line = refusal(&path, &e);
                    blocks.push(line.clone());
                    line
                }
            };
            writeln!(out, "plotkeeper: {line}").ok();
        }
        (!blocks.is_empty()).then(|| blocks.join(" "))
    })
}

fn refusal(path: &Path, error: &io::Error) -> String {
    let mut line = format!("Windows could not start {}: {error}", path.display());
    if error.raw_os_error() == Some(4551) {
        line.push_str(". Smart App Control is the likely cause.");
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_error_4551_names_smart_app_control_as_the_likely_cause() {
        for (code, likely) in [(4551, true), (193, false)] {
            let line = refusal(
                Path::new("plotkeeper-hook.exe"),
                &io::Error::from_raw_os_error(code),
            );
            assert!(
                line.contains("plotkeeper-hook.exe") && line.contains(&code.to_string()),
                "{line}"
            );
            assert_eq!(
                line.contains("Smart App Control is the likely cause"),
                likely,
                "{line}"
            );
        }
    }
}

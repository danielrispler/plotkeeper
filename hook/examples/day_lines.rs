//! Prints the lines of an event log's day files in read order, for the shell scripts that read the log
//! (spec #1072): `sh scripts/check/muzzle.sh day-lines cargo run -q -p studio-hook --example day_lines -- <the events folder>`.

use std::io::Write;

fn main() {
    let log = std::env::args_os().nth(1).expect("the events folder");
    let mut out = std::io::stdout().lock();
    for line in studio_hook::day_lines(log.as_ref()).expect("read the event log") {
        writeln!(out, "{line}").expect("write the line");
    }
}

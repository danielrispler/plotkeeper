//! Time the strip's server calls, including the first cold read (#1417).
//! sh scripts/check/muzzle.sh part-history cargo run --release -p studio-server --example part_history -- PROJECT PART

use std::{path::Path, time::Instant};
use studio_server::map::map_history;

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [project, part] = args.as_slice() else {
        return Err("usage: part_history PROJECT PART".into());
    };
    let project = Path::new(project)
        .canonicalize()
        .map_err(|e| e.to_string())?
        .display()
        .to_string();
    let start = Instant::now();
    let first = map_history(project.clone(), part.clone(), None)?;
    let elapsed = start.elapsed();
    if first.history.is_none() {
        return Err("no readable map and branch".into());
    }
    let mut pages = 1;
    let mut rows = first.entries.len();
    let mut cursor = first.cursor;
    while cursor.is_some() {
        let next = map_history(project.clone(), part.clone(), cursor)?;
        if next.history != first.history {
            return Err("history changed during the run".into());
        }
        rows += next.entries.len();
        pages += 1;
        cursor = next.cursor;
    }
    println!(
        "first page ({}) {elapsed:?}, all {pages} pages ({rows} rows) {:?}",
        first.entries.len(),
        start.elapsed()
    );
    Ok(())
}

//! Hand-run trial of a past PR story (#1415). Writes only into the supplied data folder.
//! sh scripts/check/muzzle.sh trial cargo build -p studio-server --example past_story \
//!   && cargo run -p studio-server --example past_story -- PROJECT LANDED_COMMIT OUTPUT [--no-gh]

use std::{path::Path, sync::Arc};
use studio_server::{pr_briefs::PrBriefs, settings};
use studio_understanding::{ClaudeWriter, pr_brief::BriefStore};

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (args, gh) = match args.last().map(String::as_str) {
        Some("--no-gh") => (&args[..args.len() - 1], None),
        _ => (args.as_slice(), Some(studio_workbench::gh_path())),
    };
    let [project, commit, output] = args else {
        return Err("usage: past_story PROJECT LANDED_COMMIT OUTPUT [--no-gh]".into());
    };
    let project = Path::new(project)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let output = Path::new(output);
    let store = BriefStore::open(output).map_err(|e| e.to_string())?;
    let writer = ClaudeWriter::beside(&output.join("events"))
        .map_err(|e| e.to_string())?
        .with_brief_effort(settings::pr_briefs_effort);
    if !writer.claude_found() {
        return Err("stories need Claude Code".into());
    }
    let briefs = PrBriefs::new(Some(Arc::new(writer)));
    let story = briefs.write_past(&project.to_string_lossy(), commit, gh, &store, None)?;
    println!("#{} {} at {}", story.pr, story.brief.title, story.head);
    Ok(())
}

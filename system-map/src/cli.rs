//! The command line of `system-map`, and of the `check` that `plotkeeper map check` shares with it: the arguments, what
//! a check prints and the exit codes (0 on a pass, 1 on a fail, 2 on an error).

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

/// Runs `commands` of `system-map` for `args`, the command first and then its arguments, and reports an error on standard
/// error as `<prog>: <message>` with exit 2.
pub fn main(prog: &str, args: Vec<String>, commands: &[&str]) -> ExitCode {
    match run(args, commands) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{prog}: {message}");
            ExitCode::from(2)
        }
    }
}

fn run(args: Vec<String>, commands: &[&str]) -> Result<ExitCode, String> {
    let mut args = args.into_iter();
    let command = args.next();
    if !command.as_deref().is_some_and(|c| commands.contains(&c)) {
        return Err(
            "usage: system-map check [--json] [--root <dir>] [--map <file>] [--commit <rev>] [--base <rev>] | system-map touched [--json] [--root <dir>] [path...] | system-map imports [--json] [--root <dir>]"
                .into(),
        );
    }
    let touched = command.as_deref() == Some("touched");
    let mut json = false;
    let mut root = None;
    let mut map = None;
    let mut commit = None;
    let mut base = None;
    let mut paths = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--root" => root = Some(PathBuf::from(args.next().ok_or("--root needs a folder")?)),
            // A map kept outside the checkout (#1744): the checker reads it, where `--commit` and `--base` read commits.
            "--map" if command.as_deref() == Some("check") => {
                map = Some(PathBuf::from(args.next().ok_or("--map needs a file")?));
            }
            "--commit" if command.as_deref() == Some("check") => {
                commit = Some(args.next().ok_or("--commit needs a commit")?);
            }
            "--base" if command.as_deref() == Some("check") => {
                base = Some(args.next().ok_or("--base needs a commit")?);
            }
            other if touched && !other.starts_with("--") => paths.push(other.to_string()),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    let root = match root {
        Some(root) => root,
        None => git_top_level()?,
    };
    if map.is_some() && (commit.is_some() || base.is_some()) {
        return Err(
            "--map cannot be used with --commit or --base: those read a commit's map, not a file"
                .into(),
        );
    }
    if touched {
        return run_touched(&root, paths, json);
    }
    if command.as_deref() == Some("scan") {
        return run_scan(&root, json);
    }
    if command.as_deref() == Some("imports") {
        return run_imports(&root, json);
    }
    let mut report = match (&commit, &map) {
        // The command is run by hand in your own repository, so its commit is trusted.
        (Some(commit), _) => crate::check_at(&root, commit, true),
        (None, Some(file)) => {
            let text = std::fs::read_to_string(file)
                .map_err(|e| format!("{}: cannot read it ({e})", file.display()))?;
            crate::check_map_text(&root, &text)
        }
        (None, None) => crate::check(&root),
    };
    // Loosenings compare commits, so a map given as a file has none.
    let base = match (&map, base) {
        (Some(_), _) => None,
        (None, base) => base
            .map(Ok)
            .or_else(|| actions_base(&root, commit.as_deref())),
    };
    match base {
        Some(Ok(base)) => match crate::loosenings(&root, &base, commit.as_deref(), true) {
            Ok(found) => report.loosenings = found,
            Err(_) => report.loosenings_unchecked = Some(UNCHECKED.into()),
        },
        Some(Err(())) => report.loosenings_unchecked = Some(UNCHECKED.into()),
        None => {}
    }
    print_check(
        &report,
        json,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
    .map_err(|e| e.to_string())?;
    report_in_actions(&report, json).map_err(|e| e.to_string())?;
    Ok(if report.problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// The note for a base that cannot be read.
const UNCHECKED: &str =
    "the base commit is not in this clone (add `fetch-depth: 0` to `actions/checkout`)";

/// The base in GitHub Actions on a `pull_request` event: the merge base of the head and `origin/$GITHUB_BASE_REF`, or
/// `Err` when there is none to find. Nothing outside Actions.
fn actions_base(root: &Path, head: Option<&str>) -> Option<Result<String, ()>> {
    use studio_workbench::run::{git, run_until};
    let on = |name: &str| std::env::var(name).ok();
    if on("GITHUB_ACTIONS").as_deref() != Some("true")
        || on("GITHUB_EVENT_NAME").as_deref() != Some("pull_request")
    {
        return None;
    }
    let target = format!(
        "origin/{}",
        on("GITHUB_BASE_REF").filter(|r| !r.is_empty())?
    );
    let mut merge_base = git(root);
    let found = run_until(
        merge_base.args(["merge-base", head.unwrap_or("HEAD"), &target]),
        GIT_LIMIT,
    );
    Some(match found {
        Ok(output) => Ok(String::from_utf8_lossy(&output.stdout).trim().to_string()),
        Err(_) => Err(()),
    })
}

/// In GitHub Actions: a `::warning` workflow command per loosening on standard output (not with `--json`, which keeps its
/// standard output whole), and a "Loosenings" section in the job summary.
fn report_in_actions(report: &crate::Report, json: bool) -> std::io::Result<()> {
    if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true") || report.loosenings.is_empty() {
        return Ok(());
    }
    if !json {
        for line in &report.loosenings {
            let data = line
                .replace('%', "%25")
                .replace('\r', "%0D")
                .replace('\n', "%0A");
            println!("::warning title=Loosening::{data}");
        }
    }
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let mut summary = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        writeln!(summary, "## Loosenings\n")?;
        for line in &report.loosenings {
            writeln!(summary, "- `{line}`")?;
        }
    }
    Ok(())
}

/// Prints what `check` found: its notes on `err`, so `out` keeps exactly the problems and the pass line, or the JSON, and
/// never a failure.
fn print_check(
    report: &crate::Report,
    json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> std::io::Result<()> {
    for name in &report.suggested {
        writeln!(
            err,
            "note: {name} could read this repository; add it to extractors"
        )?;
    }
    for note in report.unsure_notes().iter().chain(&report.notes) {
        writeln!(err, "note: {note}")?;
    }
    if json {
        writeln!(out, "{}", serde_json::to_string_pretty(report)?)?;
    } else {
        for problem in &report.problems {
            writeln!(out, "{problem}")?;
        }
        if report.problems.is_empty() {
            writeln!(out, "{}", pass_line(&report.counts))?;
        }
    }
    for line in &report.loosenings {
        writeln!(err, "Loosening: {line}")?;
    }
    if let Some(why) = &report.loosenings_unchecked {
        writeln!(err, "Loosenings not checked: {why}.")?;
    }
    Ok(())
}

/// The one line a pass prints, such as `ok: 7 parts own 581 files (212 ignored); 18 links: 9 import (9 proven, 0 unproven),
/// 5 http, 3 file, 1 spawn; 12 laws: 9 check, 3 trust`.
fn pass_line(counts: &crate::Counts) -> String {
    let n =
        |count: usize, noun: &str| format!("{count} {noun}{}", if count == 1 { "" } else { "s" });
    format!(
        "ok: {} own {} ({} ignored); {}: {} import ({} proven, {} unproven), {} http, {} file, {} spawn; {}: {} check, {} trust",
        n(counts.parts, "part"),
        n(counts.files, "file"),
        counts.ignored,
        n(counts.links.total, "link"),
        counts.links.import,
        counts.links.proven,
        counts.links.unproven,
        counts.links.http,
        counts.links.file,
        counts.links.spawn,
        n(counts.laws.check + counts.laws.trust, "law"),
        counts.laws.check,
        counts.laws.trust
    )
}

/// `touched`: paths from the arguments, or one per line on standard input when there are none.
fn run_touched(root: &Path, mut paths: Vec<String>, json: bool) -> Result<ExitCode, String> {
    if paths.is_empty() {
        for line in std::io::stdin().lines() {
            let line = line.map_err(|e| format!("cannot read standard input: {e}"))?;
            if !line.is_empty() {
                paths.push(line);
            }
        }
    }
    let found = match crate::touched(root, &paths) {
        Ok(found) => found,
        Err(problems) => {
            for problem in problems {
                eprintln!("{problem}");
            }
            return Ok(ExitCode::from(2));
        }
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&found).map_err(|e| e.to_string())?
        );
    } else {
        for part in &found.parts {
            println!("part {}: {}", part.id, part.files.join(", "));
        }
        if !found.ignored.is_empty() {
            println!("ignored: {}", found.ignored.join(", "));
        }
        if !found.unowned.is_empty() {
            println!("unowned: {}", found.unowned.join(", "));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `scan`: the free scan of the repository, which exits 0, or 2 when git cannot list the files.
fn run_scan(root: &Path, json: bool) -> Result<ExitCode, String> {
    let found = crate::scan(root)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&found).map_err(|e| e.to_string())?
        );
        return Ok(ExitCode::SUCCESS);
    }
    let parts = found.map["parts"].as_array().map_or(&[][..], Vec::as_slice);
    let n = parts.len();
    println!("{n} part{}", if n == 1 { "" } else { "s" });
    for part in parts {
        println!(
            "  {}: {}",
            part["id"].as_str().unwrap_or(""),
            part["paths"][0].as_str().unwrap_or("")
        );
    }
    if !found.ignore_candidates.is_empty() {
        println!("ignore candidates:");
    }
    for candidate in &found.ignore_candidates {
        println!(
            "  [{}] {}",
            if candidate.ticked { "x" } else { " " },
            candidate.path
        );
    }
    for (title, files) in [
        ("loose files", &found.loose_files),
        ("loose tests", &found.loose_tests),
    ] {
        if !files.is_empty() {
            println!("{title}:");
        }
        for file in files {
            println!("  {file}");
        }
    }
    if !found.unread_languages.is_empty() {
        println!("no reader for: {}", found.unread_languages.join(", "));
    }
    if !found.unrecognised.is_empty() {
        let seen: Vec<String> = found
            .unrecognised
            .iter()
            .map(|each| {
                let folder = if each.folder.is_empty() {
                    "the root"
                } else {
                    &each.folder
                };
                format!("{folder} ({} .{})", each.count, each.extension)
            })
            .collect();
        println!("not recognised: {}", seen.join(", "));
    }
    Ok(ExitCode::SUCCESS)
}

/// `imports`: exits 0 on any counts, and 2 with the problems of a map that does not load.
fn run_imports(root: &Path, json: bool) -> Result<ExitCode, String> {
    let found = match crate::imports(root) {
        Ok(found) => found,
        Err(problems) => {
            for problem in problems {
                eprintln!("{problem}");
            }
            return Ok(ExitCode::from(2));
        }
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&found).map_err(|e| e.to_string())?
        );
        return Ok(ExitCode::SUCCESS);
    }
    for problem in &found.problems {
        println!("note: {problem}");
    }
    println!(
        "{} imports between owned files: {} inside parts, {} across ({:.1}% raw, {:.1}% weighted)",
        found.total.raw,
        found.inside.raw,
        found.across.raw,
        found.across_share.raw,
        found.across_share.weighted
    );
    let rule = format!("degree at least 3 x the mean of {:.2}", found.mean_degree);
    if found.hubs.is_empty() {
        println!("hubs: none ({rule})");
    } else {
        println!("hubs ({rule}):");
    }
    for hub in &found.hubs {
        println!(
            "  {}: degree {}, {} in, {} out",
            hub.label, hub.degree, hub.fan_in, hub.fan_out
        );
    }
    println!("inside:");
    for part in &found.parts {
        println!(
            "  {}: {} (weighted {:.2})",
            part.part, part.count.raw, part.count.weighted
        );
    }
    println!(
        "across:{}",
        if found.between.is_empty() {
            " none"
        } else {
            ""
        }
    );
    for pair in &found.between {
        println!(
            "  {} -> {}: {} (weighted {:.2})",
            pair.from, pair.to, pair.count.raw, pair.count.weighted
        );
    }
    println!(
        "both ways:{}",
        if found.both_ways.is_empty() {
            " none"
        } else {
            ""
        }
    );
    for [a, b] in &found.both_ways {
        println!("  {a} <-> {b}");
    }
    Ok(ExitCode::SUCCESS)
}

/// The longest finding the repository's root may take.
const GIT_LIMIT: Duration = Duration::from_secs(30);

fn git_top_level() -> Result<PathBuf, String> {
    use studio_workbench::run::{RunError, git, run_until};
    let mut git = git(Path::new("."));
    let found = run_until(git.args(["rev-parse", "--show-toplevel"]), GIT_LIMIT);
    let output = found.map_err(|e| match e {
        RunError::Failed(_) => "not inside a git repository; pass --root <dir>".to_string(),
        e => format!("cannot run git: {e}"),
    })?;
    Ok(PathBuf::from(
        String::from_utf8_lossy(&output.stdout).trim_end(),
    ))
}

#[cfg(test)]
mod tests {
    use crate::{PartFiles, Report, Unsure};

    use super::print_check;

    /// A report whose part `p` owns `a.x`, unsure of `example.com/x` with candidates in `p`, `q` and `r`.
    fn unsure_report() -> Report {
        let part = |id: &str, files: &[&str]| PartFiles {
            id: id.into(),
            files: files.iter().map(ToString::to_string).collect(),
        };
        Report {
            parts: vec![
                part("p", &["a.x", "a2.x"]),
                part("q", &["b.x"]),
                part("r", &["c.x"]),
            ],
            problems: vec!["a problem".into()],
            unsure: vec![Unsure {
                file: "a.x".into(),
                name: "example.com/x".into(),
                reason: "declared twice".into(),
                candidates: vec!["a2.x".into(), "b.x".into(), "c.x".into()],
            }],
            ..Report::default()
        }
    }

    /// What `print_check` writes to standard output and to standard error.
    fn printed(report: &Report, json: bool) -> (String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        print_check(report, json, &mut out, &mut err).unwrap();
        (
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn an_unsure_file_is_noted_on_standard_error_and_not_standard_output() {
        let (out, err) = printed(&unsure_report(), false);
        assert_eq!(
            err,
            "note: a.x is unsure of example.com/x; its links to q, r pass as unproven\n"
        );
        assert_eq!(out, "a problem\n");
    }

    #[test]
    fn json_lists_the_unsure_files_with_their_candidates() {
        let (out, err) = printed(&unsure_report(), true);
        let value: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(
            value["unsure"],
            serde_json::json!([{
                "file": "a.x",
                "name": "example.com/x",
                "reason": "declared twice",
                "candidates": ["a2.x", "b.x", "c.x"]
            }])
        );
        assert!(err.contains("note: a.x is unsure of"), "{err}");
    }
}

//! Every fixture file under `fixtures/` has one row in `fixtures/PROVENANCE.md` saying whether it is
//! a real agent run (#888, spec #886), and every row names a file that exists.

use std::collections::BTreeSet;
use std::path::Path;

/// The fixture files under `dir`, as paths relative to `root` with `/` separators, leaving out
/// the two documents (`PROVENANCE.md` and the READMEs).
fn fixture_files(root: &Path, dir: &Path, found: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            fixture_files(root, &path, found);
        } else if !matches!(
            path.file_name().and_then(|n| n.to_str()),
            Some("README.md" | "PROVENANCE.md")
        ) {
            let relative = path.strip_prefix(root).unwrap();
            let parts: Vec<_> = relative.iter().map(|p| p.to_str().unwrap()).collect();
            found.insert(parts.join("/"));
        }
    }
}

/// The rows of the table: the backticked path of each row's first cell and its second cell.
fn rows(document: &str) -> Vec<(String, String)> {
    document
        .lines()
        .filter_map(|line| {
            let mut cells = line.strip_prefix('|')?.split('|').map(str::trim);
            let path = cells.next()?.strip_prefix('`')?.strip_suffix('`')?;
            Some((path.to_owned(), cells.next().unwrap_or("").to_owned()))
        })
        .collect()
}

/// The problems of `files` against `document`: a file with no row, a row naming no file, a path
/// with two rows, a row whose source is none of the three kinds.
fn problems(files: &BTreeSet<String>, document: &str) -> Vec<String> {
    let rows = rows(document);
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    for (path, source) in &rows {
        if !seen.insert(path.as_str()) {
            problems.push(format!("two rows for {path}"));
        }
        if !files.contains(path) {
            problems.push(format!("row for a missing file: {path}"));
        }
        if !["real ", "hand-built: ", "unknown: "]
            .iter()
            .any(|kind| source.starts_with(kind))
        {
            problems.push(format!("row with no source kind: {path}"));
        }
    }
    for file in files {
        if !seen.contains(file.as_str()) {
            problems.push(format!("fixture with no row: {file}"));
        }
    }
    problems
}

#[test]
fn provenance_has_one_row_per_fixture_file_and_no_row_for_a_missing_one() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut files = BTreeSet::new();
    fixture_files(&root, &root, &mut files);
    let document = std::fs::read_to_string(root.join("PROVENANCE.md")).unwrap();
    assert_eq!(problems(&files, &document), Vec::<String>::new());
}

#[test]
fn the_check_names_a_file_with_no_row_a_row_with_no_file_and_a_row_with_no_source() {
    let files = BTreeSet::from(["a.jsonl".to_owned(), "dir/b.jsonl".to_owned()]);
    let document = "| `a.jsonl` | real agy 1.0, 2026-01-01, #1 |\n\
                    | `gone.jsonl` | hand-built: x |\n\
                    | `dir/b.jsonl` | probably real |\n\
                    | `a.jsonl` | unknown: y |\n";
    assert_eq!(
        problems(&files, document),
        [
            "row for a missing file: gone.jsonl",
            "row with no source kind: dir/b.jsonl",
            "two rows for a.jsonl",
        ]
    );
    let only_a = BTreeSet::from(["a.jsonl".to_owned()]);
    assert_eq!(
        problems(&only_a, "| `a.jsonl` | real x |\n| `b/c.jsonl` | real x |"),
        ["row for a missing file: b/c.jsonl"]
    );
    assert_eq!(
        problems(&files, "| `a.jsonl` | real x |"),
        ["fixture with no row: dir/b.jsonl"]
    );
}

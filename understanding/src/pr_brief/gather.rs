//! Gathering: git and gh fill a `PrSource`.

use super::{CommitOnly, PrMeta, PrSource, Spec, TaggedTest, ids};
use crate::turn_trees::NOT_KEPT;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};
use studio_hook::secrets::secret_named;
use studio_workbench::run::{self as runner, RunError, run_until};
/// The longest one `git` read or `gh` lookup of the gathering may take.
const GATHER_LIMIT: Duration = Duration::from_secs(30);

/// What `git` or `gh` (the `program`) prints for `args` in `dir`.
fn run(program: &str, dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut command = if program == "git" {
        runner::git_args(dir, args)
    } else {
        let mut gh = runner::gh_at(program, dir);
        gh.args(args);
        gh
    };
    let out = run_until(&mut command, GATHER_LIMIT).map_err(|e| match e {
        RunError::Start(e) => format!("{program} did not run: {e}"),
        RunError::Failed(out) => format!(
            "{program} {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ),
        e => format!("{program} {args:?} {e}"),
    })?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The line that names the test a `@law:` tag sits above, from `body`'s lines after line `n` (1-based).
fn tagged_test_line(body: &str, n: usize) -> String {
    body.lines()
        .skip(n)
        .find(|l| l.contains("fn ") || l.contains("test("))
        .map(|l| l.trim().to_string())
        .unwrap_or_default()
}

/// The name of the test in `line`, a [`tagged_test_line`] or a name already.
pub(crate) fn test_name(line: &str) -> String {
    if line.starts_with(NOT_KEPT) {
        return line.into();
    }
    let test = line.to_string();
    let quoted = test
        .split(['(', '"', '\''])
        .find(|w| w.trim().len() > 6 && !w.contains("fn ") && !w.contains("test"))
        .map(|w| w.trim().to_string());
    quoted
        .or_else(|| {
            test.split("fn ")
                .nth(1)
                .map(|t| t.split('(').next().unwrap_or("").trim().to_string())
        })
        .unwrap_or(test)
}

/// The map text, its diff and its note for the PR from `base` to `head` in `repo`: the head's map, else the passed map
/// (today's for a catch-up), else the map as of its birth. A passed map has no diff to give the brief a map-diff chapter.
fn map_of(
    repo: &Path,
    base: &str,
    head: &str,
    passed_map: Option<&str>,
) -> Result<(String, String, Option<String>), String> {
    let has_map = run(
        "git",
        repo,
        &[
            "cat-file",
            "-e",
            &format!("{head}:{}", system_map::MAP_FILE),
        ],
    )
    .is_ok();
    if has_map {
        let text = run(
            "git",
            repo,
            &["show", &format!("{head}:{}", system_map::MAP_FILE)],
        )?;
        let diff = run(
            "git",
            repo,
            &["diff", base, head, "--", system_map::MAP_FILE],
        )?;
        return Ok((text, diff, None));
    }
    if let Some(text) = passed_map {
        return Ok((
            text.to_string(),
            String::new(),
            Some("none: the map is not in the repository yet".into()),
        ));
    }
    let birth = run(
        "git",
        repo,
        &[
            "log",
            "--diff-filter=A",
            "--format=%H",
            "-1",
            "--",
            system_map::MAP_FILE,
        ],
    )?;
    let birth = birth.trim();
    if birth.is_empty() {
        return Err("the repository has no system map".into());
    }
    let text = run(
        "git",
        repo,
        &["show", &format!("{birth}:{}", system_map::MAP_FILE)],
    )?;
    let note = format!(
        "none: this PR is older than the map; the map shown is as of its birth ({})",
        &birth[..birth.len().min(9)]
    );
    Ok((text, String::new(), Some(note)))
}

/// The map, both diffs and tagged tests for the comparison. When the head has no map,
/// use the map supplied by the caller (today's for catch-ups), else the first tracked map.
pub fn gather(
    repo: &Path,
    base: &str,
    head: &str,
    meta: PrMeta,
    passed_map: Option<&str>,
) -> Result<PrSource, String> {
    let (map_text, map_diff, map_note) = map_of(repo, base, head, passed_map)?;
    gather_on(repo, base, head, meta, map_text, map_diff, map_note)
}

/// [`gather`] with no PR, on `map` whatever map the commits hold.
pub fn gather_on_map(repo: &Path, base: &str, head: &str, map: &str) -> Result<PrSource, String> {
    let (text, note) = (map.to_string(), "none: the map is in no commit".to_string());
    gather_on(
        repo,
        base,
        head,
        PrMeta::default(),
        text,
        String::new(),
        Some(note),
    )
}

/// The landed diff and its own map changes, placed on today's map even when the commit holds a map.
pub fn gather_past(
    repo: &Path,
    base: &str,
    meta: PrMeta,
    today: String,
    reason: Option<CommitOnly>,
) -> Result<PrSource, String> {
    let head = meta.head.clone();
    let diff = run(
        "git",
        repo,
        &["diff", base, &head, "--", system_map::MAP_FILE],
    )?;
    let mut note = format!(
        "Use today's map to place the changes. This PR landed {}.",
        meta.merged_at
    );
    if reason.is_some() {
        note.push_str(" The PR text is the landed commit’s subject and body. The PR description was unavailable. Make no claims about what it says or omits.");
    }
    let mut source = gather_on(repo, base, &head, meta, today, diff, Some(note))?;
    source.story = super::Story::Past(reason);
    Ok(source)
}

fn gather_on(
    repo: &Path,
    base: &str,
    head: &str,
    meta: PrMeta,
    map_text: String,
    map_diff: String,
    map_note: Option<String>,
) -> Result<PrSource, String> {
    let diff = run("git", repo, &["diff", "-M", base, head])?;
    let laws: BTreeSet<String> = serde_json::from_str::<serde_json::Value>(&map_text)
        .map(|m| ids(&m, "laws"))
        .unwrap_or_default();
    // `git grep` exits 1 when nothing matches.
    let mut grep = runner::git(repo);
    grep.args(["grep", "-n", "--no-recurse-submodules", "@law:", head]);
    let grep = match run_until(&mut grep, GATHER_LIMIT) {
        Ok(out) | Err(RunError::Failed(out)) => out,
        Err(RunError::Start(e)) => return Err(format!("git did not run: {e}")),
        Err(e) => return Err(format!("git grep {e}")),
    };
    let grep = String::from_utf8_lossy(&grep.stdout);
    let mut tags = Vec::new();
    for line in grep.lines() {
        let mut f = line.splitn(4, ':');
        let (_, path, num, text) = (
            f.next(),
            f.next().unwrap_or(""),
            f.next().unwrap_or("0"),
            f.next().unwrap_or(""),
        );
        let Some(at) = text.find("@law:") else {
            continue;
        };
        let Some(law) = text[at + 5..].split_whitespace().next() else {
            continue;
        };
        if !laws.contains(law)
            || path == system_map::MAP_FILE
            || path.ends_with(".md")
            || path.ends_with(".log")
        {
            continue;
        }
        tags.push((law, path, num.parse().unwrap_or(0)));
    }
    // A secret-named file is not read: its row says so.
    let paths: BTreeSet<&str> = (tags.iter().map(|(_, path, _)| *path))
        .filter(|path| secret_named(path).is_none())
        .collect();
    let files: Vec<_> = paths.iter().map(|path| format!("{head}:{path}")).collect();
    let texts = runner::texts(repo, &files, GATHER_LIMIT);
    let mut bodies = BTreeMap::new();
    for ((path, file), text) in paths.into_iter().zip(&files).zip(texts) {
        // One the batch did not give is asked for alone, which says what is wrong with it.
        let body = text.map_or_else(|| run("git", repo, &["show", file]), Ok)?;
        bodies.insert(path, body);
    }
    let tagged = tags
        .into_iter()
        .map(|(law, path, line)| TaggedTest {
            law: law.to_string(),
            path: path.to_string(),
            test: bodies.get(path).map_or_else(
                || format!("{NOT_KEPT}{path}"),
                |body| tagged_test_line(body, line),
            ),
            changed: false,
        })
        .collect();
    Ok(PrSource {
        meta,
        map_text,
        map_diff,
        map_note,
        diff,
        tagged,
        ..PrSource::default()
    })
}

/// Every issue a PR closes, from `gh pr view --json closingIssuesReferences`, lowest first (ticket #394: pre-flight matches through each).
pub fn closing_numbers(v: &serde_json::Value) -> Vec<u64> {
    let mut numbers: Vec<u64> = v["closingIssuesReferences"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["number"].as_u64())
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

/// What `gh` says of PR `number` in `repo`: its text, head, checks and the lowest-numbered issue it closes.
/// Calls `gh` as a normal user, nothing else.
pub fn fetch_meta(repo: &Path, number: u64) -> Result<PrMeta, String> {
    let n = number.to_string();
    let json = |args: &[&str]| -> Result<serde_json::Value, String> {
        serde_json::from_str(&run("gh", repo, args)?)
            .map_err(|e| format!("gh printed no JSON: {e}"))
    };
    let v = json(&[
        "pr",
        "view",
        &n,
        "--json",
        "title,body,headRefOid,mergedAt,createdAt,statusCheckRollup,closingIssuesReferences",
    ])?;
    metadata(
        number,
        &v,
        |i, fields| json(&["issue", "view", &i.to_string(), "--json", fields]).map(Some),
        false,
    )
}

/// Only host names and account states survive the status call.
pub enum GhAccounts {
    Missing,
    Legacy,
    Hosts(std::collections::BTreeMap<String, Vec<String>>),
}

pub fn gh_accounts(repo: &Path, gh: &str) -> Result<GhAccounts, String> {
    #[derive(serde::Deserialize)]
    struct Status {
        hosts: std::collections::BTreeMap<String, Vec<Account>>,
    }
    #[derive(serde::Deserialize)]
    struct Account {
        state: String,
    }
    let mut cmd = runner::gh_at(gh, repo);
    let out = match run_until(
        cmd.args(["auth", "status", "--no-refresh", "--json", "hosts"]),
        GATHER_LIMIT,
    ) {
        Ok(out) => out,
        Err(RunError::Start(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(GhAccounts::Missing);
        }
        Err(RunError::Failed(out))
            if String::from_utf8_lossy(&out.stderr).lines().any(|line| {
                matches!(
                    line.trim(),
                    "unknown flag: --no-refresh" | "unknown flag: --json"
                )
            }) =>
        {
            return Ok(GhAccounts::Legacy);
        }
        Err(_) => return Err("gh auth status failed".into()),
    };
    let status: Status =
        serde_json::from_slice(&out.stdout).map_err(|_invalid| "invalid gh auth status")?;
    Ok(GhAccounts::Hosts(
        status
            .hosts
            .into_iter()
            .map(|(host, accounts)| (host, accounts.into_iter().map(|a| a.state).collect()))
            .collect(),
    ))
}

impl GhAccounts {
    /// An offline account is not a sign-out. Older gh versions need the PR lookup, and so does a host gh does not list while it
    /// has an account on another: gh resolves an SSH alias and GitHub's other SSH host itself.
    pub fn account(&self, repo: &Path) -> Result<Option<CommitOnly>, String> {
        let hosts = match self {
            Self::Missing => return Ok(Some(CommitOnly::NoGh)),
            Self::Legacy => return Ok(None),
            Self::Hosts(hosts) => hosts,
        };
        let origin = run("git", repo, &["remote", "get-url", "origin"]).unwrap_or_default();
        let remote = origin
            .trim()
            .split_once("://")
            .map_or(origin.trim(), |(_, url)| url);
        let host = remote
            .split('/')
            .next()
            .unwrap_or_default()
            .rsplit('@')
            .next()
            .unwrap_or_default()
            .split(':')
            .next()
            .filter(|h| !h.is_empty())
            .unwrap_or("github.com");
        let Some(accounts) = hosts.get(&host.to_ascii_lowercase()) else {
            let signed_in = hosts.values().any(|accounts| !accounts.is_empty());
            return Ok((!signed_in).then_some(CommitOnly::NoAccount));
        };
        if accounts.is_empty() {
            Ok(Some(CommitOnly::NoAccount))
        } else if accounts.iter().any(|a| a == "success") {
            Ok(None)
        } else {
            Err("gh could not verify the account".into())
        }
    }
}

/// Only a matching merge commit lets GitHub supply the text, checks and linked issue.
/// Keep the landing as the head even if the topic branch still exists.
pub fn past_meta(
    repo: &Path,
    gh: Option<&str>,
    local: PrMeta,
) -> Result<(PrMeta, Option<CommitOnly>), String> {
    let Some(gh) = gh else {
        return Ok((local, Some(CommitOnly::NoGh)));
    };
    if let Some(reason) = gh_accounts(repo, gh)?.account(repo)? {
        return Ok((local, Some(reason)));
    }
    let mut cmd = runner::gh_at(gh, repo);
    let args = [
        "pr",
        "view",
        &local.number.to_string(),
        "--json",
        "title,body,mergeCommit,createdAt,statusCheckRollup,closingIssuesReferences",
    ];
    let out = match run_until(cmd.args(args), GATHER_LIMIT) {
        Ok(out) => out,
        Err(RunError::Failed(out)) => {
            let message = String::from_utf8_lossy(&out.stderr);
            if message.contains(&format!(
                "Could not resolve to a PullRequest with the number of {}.",
                local.number
            )) || message.trim_start().starts_with("no pull requests found")
                || message.contains("no git remotes found")
                || message.contains("none of the git remotes configured for this repository point to a known GitHub host")
            {
                return Ok((local, Some(CommitOnly::NoPr)));
            }
            // Only gh's own "gh auth login" page exits so (`gh help exit-codes`); a login GitHub refuses names it too, and exits 1.
            if out.status.code() == Some(4) {
                return Ok((local, Some(CommitOnly::NoAccount)));
            }
            return Err(format!("gh pr view failed: {message}"));
        }
        Err(e) => return Err(format!("gh pr view {e}")),
    };
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("invalid gh pr view response: {e}"))?;
    match v.get("mergeCommit") {
        Some(serde_json::Value::Null) => return Ok((local, Some(CommitOnly::DifferentPr))),
        Some(merge) => {
            let oid = merge["oid"]
                .as_str()
                .filter(|id| {
                    matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())
                })
                .ok_or("gh pr view returned an invalid merge commit")?;
            if oid != local.head {
                return Ok((local, Some(CommitOnly::DifferentPr)));
            }
        }
        _ => return Err("gh pr view omitted the merge commit".into()),
    }
    if !v["title"].is_string() || !v["body"].is_string() {
        return Err("gh pr view omitted the PR text".into());
    }
    let mut meta = metadata(
        local.number,
        &v,
        |i, fields| past_issue(repo, gh, i, fields),
        true,
    )?;
    meta.head = local.head;
    meta.merged_at = local.merged_at;
    Ok((meta, None))
}

/// A historical closing reference may no longer resolve in this repository.
/// Only GitHub's answer for the requested issue means it is absent.
fn past_issue(
    repo: &Path,
    gh: &str,
    number: u64,
    fields: &str,
) -> Result<Option<serde_json::Value>, String> {
    let mut cmd = runner::gh_at(gh, repo);
    let args = ["issue", "view", &number.to_string(), "--json", fields];
    match run_until(cmd.args(args), GATHER_LIMIT) {
        Ok(out) => serde_json::from_slice(&out.stdout)
            .map(Some)
            .map_err(|e| format!("gh printed no JSON: {e}")),
        Err(RunError::Failed(out))
            if String::from_utf8_lossy(&out.stderr).trim()
                == format!(
                    "GraphQL: Could not resolve to an issue or pull request with the number of {number}. (repository.issue)"
                ) =>
        {
            Ok(None)
        }
        Err(e) => Err(format!("gh issue view {number} {e}")),
    }
}

fn metadata(
    number: u64,
    v: &serde_json::Value,
    issue: impl Fn(u64, &str) -> Result<Option<serde_json::Value>, String>,
    strict: bool,
) -> Result<PrMeta, String> {
    let checks = v["statusCheckRollup"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            format!(
                "{} {}",
                c["name"].as_str().unwrap_or(""),
                c["conclusion"].as_str().unwrap_or("")
            )
        })
        .filter(|c| !c.ends_with("SKIPPED"))
        .collect();
    let closing = closing_numbers(v);
    let mut spec = None;
    let mut bug = false;
    for (index, &i) in closing.iter().enumerate() {
        if index == 0 {
            let Some(s) = issue(i, "title,body,createdAt")? else {
                continue;
            };
            spec = Some(Spec {
                number: i,
                title: s["title"].as_str().unwrap_or("").into(),
                created_at: s["createdAt"].as_str().unwrap_or("").into(),
                body: s["body"].as_str().unwrap_or("").into(),
            });
        }
        match issue(i, "labels") {
            Ok(Some(labels)) if labelled_bug(&labels) => {
                bug = true;
                break;
            }
            Err(e) if strict => return Err(e),
            _ => {}
        }
    }
    Ok(PrMeta {
        number,
        title: v["title"].as_str().unwrap_or("").into(),
        body: v["body"].as_str().unwrap_or("").into(),
        head: v["headRefOid"].as_str().unwrap_or("").into(),
        merged_at: v["mergedAt"].as_str().unwrap_or("").into(),
        created_at: v["createdAt"].as_str().unwrap_or("").into(),
        checks,
        spec,
        bug,
        closing,
    })
}

/// Whether `gh issue view --json labels` says the issue is labelled `bug`.
pub fn labelled_bug(issue: &serde_json::Value) -> bool {
    issue["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|label| label["name"].as_str() == Some("bug"))
}

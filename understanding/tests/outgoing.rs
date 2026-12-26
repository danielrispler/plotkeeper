//! What the secret check lets through, and what it does when it cannot finish.
use std::process::Command;
use studio_understanding::{CheckFailed, Cleared, Clearing, Fault, Removed, fail_check_on};

const GONE: &str = "[secret removed]";

fn checked(text: &str) -> (String, Vec<Removed>) {
    let cleared = Cleared::check(text).unwrap();
    (cleared.text().to_owned(), cleared.removed().to_vec())
}

fn removed(kind: &str, count: usize) -> Removed {
    Removed {
        kind: kind.to_owned(),
        count,
    }
}

/// `n` letters and digits that no real key has.
fn body(n: usize) -> String {
    "a1B2c3D4e5".chars().cycle().take(n).collect()
}

fn pem(head: &str, inner: &str) -> String {
    format!("-----{head} {} KEY-----{inner}", "PRIVATE")
}

fn block(label: &str) -> String {
    let lines = format!("\n{}\n{}\n", body(64), body(20));
    pem(&format!("BEGIN{label}"), &lines) + &pem(&format!("END{label}"), "")
}

struct Format {
    kind: &'static str,
    /// What stands before the secret and stays.
    before: String,
    secret: String,
    after: &'static str,
    near_miss: String,
}

fn format(kind: &'static str, secret: String, near_miss: String) -> Format {
    Format {
        kind,
        before: String::new(),
        secret,
        after: "",
        near_miss,
    }
}

fn formats() -> Vec<Format> {
    let key = |prefix: &str, n: usize| format!("{prefix}{}", body(n));
    let jwt = |last: usize| format!("eyJ{}.eyJ{}.{}", body(20), body(20), body(last));
    let url = |password: &str| Format {
        kind: "URL password",
        before: "postgres://admin:".into(),
        secret: password.into(),
        after: "@db.internal",
        near_miss: format!("postgres://admin:{}@db.internal", body(7)),
    };
    vec![
        format(
            "private key",
            block(""),
            block("").replace("PRIVATE", "PUBLIC"),
        ),
        format(
            "private key",
            block(" OPENSSH"),
            format!("const HEAD: &str = \"{}\";", pem("BEGIN", "")),
        ),
        format(
            "AWS key ID",
            format!("AKIA{}", "Q7".repeat(8)),
            format!("AKIA{}", "Q".repeat(15)),
        ),
        format(
            "AWS key ID",
            format!("ASIA{}", "Q7".repeat(8)),
            format!("ASIA{}", "Q".repeat(17)),
        ),
        format("GitHub token", key("ghp_", 36), key("ghp_", 35)),
        format("GitHub token", key("ghs_", 90), key("ghx_", 90)),
        format(
            "GitHub token",
            format!("gho_{0}.{0}_{0}-{0}", body(12)),
            format!("gho_{0}.{0}_{0}", body(11)),
        ),
        format(
            "GitHub token",
            key("github_pat_", 60),
            key("github_pat_", 59),
        ),
        format("Anthropic key", key("sk-ant-", 24), key("sk-ant-", 23)),
        format("OpenAI key", key("sk-proj-", 32), key("sk-", 31)),
        format("Google key", key("AIza", 35), key("AIza", 34)),
        format("Slack token", key("xoxb-", 20), key("xoxb-", 19)),
        format("Stripe key", key("sk_live_", 20), key("sk_test_", 20)),
        format("npm token", key("npm_", 36), key("npm_", 35)),
        format("JSON web token", jwt(20), jwt(19)),
        url(&body(12)),
        url("pa$$w*rd/1/2"),
        Format {
            before: "postgres://john.doe:".into(),
            after: "@db:5432/shop",
            ..url("pa$$w*rd/1/2")
        },
        Format {
            before: "postgres://john.doe:".into(),
            after: "@10.0.0.5:5432/shop",
            ..url("pa$$w*rd/1/2")
        },
        Format {
            before: "redis://:".into(),
            ..url(&body(12))
        },
        // A host that the writer left out.
        Format {
            after: "@...",
            ..url(&body(12))
        },
        Format {
            before: format!("POSTGRES+SSL://{}:", "u".repeat(100)),
            near_miss: format!("postgres://{}:{}@db.internal", "u".repeat(101), body(12)),
            ..url(&body(12))
        },
    ]
}

#[test]
#[allow(clippy::too_many_lines, reason = "a table of places, one per row")]
fn each_fixed_format_is_replaced_and_counted() {
    for Format {
        kind,
        before,
        secret,
        after,
        near_miss,
    } in formats()
    {
        let one = format!("{before}{secret}{after}");
        let gone = format!("{before}{GONE}{after}");
        let json = |text: &str| {
            serde_json::json!({ "text": format!("first\n\t{text}\r\nlast") }).to_string()
        };
        for (place, text, expected, count) in [
            ("plain", one.clone(), gone.clone(), 1),
            ("inside JSON", json(&one), json(&gone), 1),
            (
                "at the start",
                format!("{one} and more"),
                format!("{gone} and more"),
                1,
            ),
            (
                "at the end",
                format!("more and {one}"),
                format!("more and {gone}"),
                1,
            ),
            (
                "two in a line",
                format!("é {one} or {one} é"),
                format!("é {gone} or {gone} é"),
                2,
            ),
            (
                "after a percent escape",
                format!("?next%3D{one}"),
                format!("?next%3D{gone}"),
                1,
            ),
            (
                "after a percent escape escaped again",
                format!("?next%253D{one}"),
                format!("?next%253D{gone}"),
                1,
            ),
            (
                "after a \\u escape",
                format!("next\\u003d{one}"),
                format!("next\\u003d{gone}"),
                1,
            ),
            (
                "after a \\x escape",
                format!("next\\x3d{one}"),
                format!("next\\x3d{gone}"),
                1,
            ),
            (
                "after a colour",
                format!("\u{1b}[1;32m{one}\u{1b}[0m\u{1b}[K{one}"),
                format!("\u{1b}[1;32m{gone}\u{1b}[0m\u{1b}[K{gone}"),
                2,
            ),
            (
                "after a colour in a string",
                format!("\\x1b[1m{one} \\u001b[32m{one} \\033[m{one} \\e[0m{one} \\u{{1b}}[K{one}"),
                format!(
                    "\\x1b[1m{gone} \\u001b[32m{gone} \\033[m{gone} \\e[0m{gone} \\u{{1b}}[K{gone}"
                ),
                5,
            ),
            (
                "before a full stop",
                format!("It is {one}. Or {one}..."),
                format!("It is {gone}. Or {gone}..."),
                2,
            ),
            (
                "after an underscore",
                format!("OLD_{one}"),
                format!("OLD_{gone}"),
                1,
            ),
        ] {
            assert_eq!(
                checked(&text),
                (expected, vec![removed(kind, count)]),
                "{kind}, {place}"
            );
        }
        assert_eq!(
            checked(&near_miss),
            (near_miss.clone(), vec![]),
            "{kind}, near miss"
        );
        for next in formats().iter().filter(|next| next.before.is_empty()) {
            if !before.is_empty() {
                continue;
            }
            let left = checked(&format!("{secret}{}", next.secret)).0;
            assert_eq!(left.replace(GONE, ""), "", "{kind}, then {}", next.kind);
        }
    }
}

#[test]
fn what_only_looks_like_a_secret_stays() {
    let words = "management-of-the-whole-platform-in-one-place";
    let key = |prefix: &str, n: usize| format!("{prefix}{}", body(n));
    for text in [
        format!("task-{words} risk-{words} a/desk-{words} \\task-{words}"),
        format!("next%3Drisk-{words} next\\u003dtask-{words} \u{1b}[1mrisk-{words}"),
        format!("the {} and {}", key("xghp_", 40), key("3npm_", 36)),
        format!("{}x {}", key("npm_", 36), key("AIz_", 40)),
        format!("OLD_AKIA{}", "Q".repeat(17)),
        format!("AKIA{}q", "Q".repeat(15)),
        format!("eyJ{}.{}.{}", body(20), body(20), body(20)),
        "postgres://admin:${DB_PASSWORD}@db.internal/app".into(),
        "postgres://admin:$DB_PASSWORD@db.internal/app".into(),
        "postgres://admin:$(password)@db.internal/app".into(),
        "postgres://admin:<password>@db.internal/app".into(),
        "postgres://admin:{password}@db.internal/app".into(),
        "postgres://admin:********@db.internal/app".into(),
        "http://localhost:5173/node_modules/@scope/name.js".into(),
        "https://example.com:443/packages/@scope.name/dist".into(),
        "docker://ghcr.io:owner/image/name@v1.2".into(),
        "mailto://list:first/second@".into(),
        "docker://ghcr.io:library/alpine@sha256:1234567890abcdef1234567890abcdef".into(),
        "https://esm.sh:react/dom/x@18.2.0/es".into(),
        "[msk-cluster-bootstrap-brokers-tls-endpoint-name]".into(),
        "[1msk-cluster-bootstrap-brokers-tls-endpoint-name]".into(),
    ] {
        assert_eq!(checked(&text), (text.clone(), vec![]));
    }
}

/// A private key's first line alone, as source names it, takes nothing that follows.
#[test]
fn the_first_line_of_a_private_key_alone_stays() {
    let begin = pem("BEGIN", "");
    let rule = "/".repeat(80);
    let hash = "0a1b2c3d4e".repeat(4);
    for text in [
        format!(
            "if text.starts_with(\"{begin}\") {{\n    {rule}\n    {}();\n}}\nfn next() {{}}",
            body(30)
        ),
        format!("[\"{begin}\", \"{}\"]", pem("BEGIN RSA", "")),
        format!(
            "a = \"{begin}\\n\" + key + \"\\n{}\"; // 12",
            pem("END", "")
        ),
        format!("# {begin}\n# {rule}\n# 12: the body follows"),
        format!("if t.contains(\"{begin}\") {{\n    // {hash} says why\n}}"),
        format!("if \"{begin}\" in t:\n    # {hash}"),
    ] {
        assert_eq!(checked(&text), (text.clone(), vec![]));
    }
}

#[test]
fn a_private_key_block_goes_whole_however_the_text_holds_it() {
    let full = body(64);
    let begin = pem("BEGIN RSA", "");
    let end = pem("END RSA", "");
    // The block's lines, each as `write` gives it, with its line's number.
    let lines = |write: &dyn Fn(usize, &str) -> String| {
        let lines = [&*begin, &full, &full, &end];
        (lines.iter().zip(8..).map(|(line, n)| write(n, line))).collect::<String>()
    };
    let json = |text: &str| serde_json::to_string(text).unwrap();
    let headers = "Proc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,0F1E2D\n\n";
    for (name, text, expected) in [
        (
            "removed lines of a diff",
            format!("-{begin}\n-{full}\n-{end}\n+next"),
            format!("-{GONE}\n+next"),
        ),
        (
            "added lines of a diff",
            format!("+{begin}\n+{full}\n+{end}\n next"),
            format!("+{GONE}\n next"),
        ),
        (
            "encrypted, with headers",
            format!("{begin}\n{headers}{full}\n{end} next"),
            format!("{GONE} next"),
        ),
        (
            "strings put together",
            lines(&|_, line| format!("  \"{line}\\n\" +\n")),
            format!("  \"{GONE}\\n\" +\n"),
        ),
        (
            "an array of strings",
            lines(&|_, line| format!("'{line}',\n    ")),
            format!("'{GONE}',\n    "),
        ),
        (
            "JSON in a string",
            json(&json(&lines(&|_, line| format!("{line}\r\n")))),
            json(&json(&format!("{GONE}\r\n"))),
        ),
        (
            "behind #",
            lines(&|_, line| format!("# {line}\n")),
            format!("# {GONE}\n"),
        ),
        (
            "behind //",
            lines(&|_, line| format!("    // {line}\n")),
            format!("    // {GONE}\n"),
        ),
        (
            "behind *",
            lines(&|_, line| format!(" * {line}\n")),
            format!(" * {GONE}\n"),
        ),
        (
            "behind >",
            lines(&|_, line| format!("> {line}\n")),
            format!("> {GONE}\n"),
        ),
        (
            "behind line numbers",
            lines(&|n, line| format!("{n:>4}\t{line}\n")),
            format!("   8\t{GONE}\n"),
        ),
        (
            "behind the line numbers of a search",
            lines(&|n, line| format!("{n}:{line}\n")),
            format!("8:{GONE}\n"),
        ),
        (
            "an array of strings, cut inside the first line",
            format!("['{begin}',\n  '{}", body(20)),
            format!("['{GONE}"),
        ),
        (
            "cut after a full line",
            format!("kept\n{begin}\n{full}\nanything after"),
            format!("kept\n{GONE}"),
        ),
        (
            "cut inside the first line",
            format!("kept\n{begin}\n{}", body(9)),
            format!("kept\n{GONE}"),
        ),
        (
            "cut right after the BEGIN line",
            format!("kept\n{}\n", pem("BEGIN", "")),
            format!("kept\n{GONE}"),
        ),
    ] {
        assert_eq!(
            checked(&text),
            (expected, vec![removed("private key", 1)]),
            "{name}"
        );
    }
}

#[test]
fn every_kind_is_counted_once_in_a_fixed_order() {
    let github = format!("ghp_{}", body(36));
    let npm = format!("npm_{}", body(36));
    let text = format!("{npm}\nhttps://x-access-token:{github}@github.com/a/b\n{github}");
    let (text, kinds) = checked(&text);
    assert_eq!(
        text,
        format!("{GONE}\nhttps://x-access-token:{GONE}@github.com/a/b\n{GONE}")
    );
    assert_eq!(kinds, [removed("GitHub token", 2), removed("npm token", 1)]);
    let json = serde_json::to_string(&kinds).unwrap();
    assert_eq!(
        json,
        r#"[{"kind":"GitHub token","count":2},{"kind":"npm token","count":1}]"#
    );
    assert_eq!(serde_json::from_str::<Vec<Removed>>(&json).unwrap(), kinds);
}

#[test]
fn a_diff_whose_files_cannot_be_told_fails_the_check() {
    let file = |name: &str| format!("diff --git a/{name} b/{name}\n@@ -1 +1 @@\n-one\n+two\n");
    let not_kept = "Contents not kept: .env\n".to_owned();
    let hidden = format!("diff --git a/.env b/.env\n{not_kept}");
    for (name, diff, expected) in [
        ("none", String::new(), Ok(String::new())),
        ("one file", file("a.rs"), Ok(file("a.rs"))),
        (
            "two files",
            file("a.rs") + &file(".env"),
            Ok(file("a.rs") + &hidden),
        ),
        (
            "files Git tracks",
            file(".npmrc") + &file("app/.envrc") + &file("tests/fixtures/server.pem"),
            Ok([".npmrc", "app/.envrc", "tests/fixtures/server.pem"]
                .map(|f| format!("diff --git a/{f} b/{f}\nContents not kept: {f}\n"))
                .concat()),
        ),
        (
            "a file that had such a name",
            file("a.txt").replace("@@ -1 +1", "rename from .npmrc\nrename to a.txt\n@@ -1 +1"),
            Ok("diff --git a/a.txt b/a.txt\nContents not kept: a.txt\n".into()),
        ),
        ("not kept", not_kept.clone(), Ok(not_kept.clone())),
        (
            "coloured",
            format!("\u{1b}[1m{}\u{1b}[m", file(".env")),
            Err(CheckFailed),
        ),
        (
            "the lines alone",
            "@@ -1 +1 @@\n-one\n+two\n".into(),
            Err(CheckFailed),
        ),
        (
            "lines before the first file",
            format!("TOKEN=one\n{}", file("a.rs")),
            Err(CheckFailed),
        ),
        (
            "lines after what is not kept",
            format!("{not_kept}TOKEN=one\n"),
            Err(CheckFailed),
        ),
    ] {
        assert_eq!(Clearing::default().diff(&diff), expected, "{name}");
    }
}

#[test]
fn text_without_a_secret_comes_back_byte_for_byte() {
    for text in [
        "",
        "fn main() {}\r\n\tlet sk = task-runner;\0 é 漢 \u{feff}",
        "https://user@example.com/path and ssh://git@github.com:22/a.git",
        include_str!("../src/outgoing.rs"),
    ] {
        assert_eq!(checked(text), (text.to_owned(), vec![]));
    }
}

#[cfg_attr(debug_assertions, ignore = "the time holds in a release build")]
#[test]
fn a_megabyte_of_source_is_checked_within_50_ms() {
    let source = [include_str!("../src/lib.rs"), include_str!("turn_trees.rs")].concat();
    let text = source.repeat((1 << 20) / source.len() + 1);
    Cleared::check("warm").unwrap();
    let started = std::time::Instant::now();
    let cleared = Cleared::check(&text).unwrap();
    let took = started.elapsed();
    println!("{} bytes in {took:?}", text.len());
    assert_eq!(cleared.text(), text);
    assert!(took.as_millis() < 50, "{took:?}");
}

/// Set for the child that `a_check_that_cannot_finish_says_nothing_of_the_text` runs.
const CHILD: &str = "PLOTKEEPER_TEST_OUTGOING_CHILD";

/// The child's half: what a failure and a panic give, and what the process prints meanwhile.
fn failing_checks() {
    let planted = format!("planted-{}", body(30));
    fail_check_on("make-it-err", Fault::Error);
    fail_check_on("make-it-panic", Fault::Panic);
    for marker in ["make-it-err", "make-it-panic", "from-the-environment"] {
        let failed = Cleared::check(&format!("{planted} {marker}")).unwrap_err();
        assert_eq!(failed, CheckFailed, "{marker}");
        println!("{failed} / {failed:?}");
    }
    assert!(Cleared::check(&planted).is_ok());
    assert!(std::panic::catch_unwind(|| panic!("a panic outside the check")).is_err());
}

#[test]
fn a_check_that_cannot_finish_says_nothing_of_the_text() {
    if std::env::var_os(CHILD).is_some() {
        return failing_checks();
    }
    let ran = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "outgoing::a_check_that_cannot_finish_says_nothing_of_the_text",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env("PLOTKEEPER_FAIL_SECRET_CHECK", "from-the-environment")
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&ran.stdout) + String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{printed}");
    assert!(!printed.contains("planted-"), "{printed}");
    assert_eq!(
        printed
            .matches("Not sent: the secret check failed / CheckFailed")
            .count(),
        3
    );
    assert!(printed.contains("a panic outside the check"), "{printed}");
}

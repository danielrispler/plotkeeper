//! What the secret check lets through, and what it does when it cannot finish.
use std::process::Command;
use studio_understanding::{CheckFailed, Cleared, Fault, Removed, fail_check_on};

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
    ]
}

#[test]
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
    }
}

#[test]
fn a_private_key_block_goes_whole_however_the_text_holds_it() {
    let full = body(64);
    let begin = pem("BEGIN RSA", "");
    let end = pem("END RSA", "");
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
            "cut after a full line",
            format!("kept\n{begin}\n{full}\nanything after"),
            format!("kept\n{GONE}"),
        ),
        (
            "cut inside the first line",
            format!("kept\n{begin}\n{}", body(9)),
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

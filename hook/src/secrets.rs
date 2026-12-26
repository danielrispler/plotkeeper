//! Which files are secret-named, so that no saved diff, prompt or run's folder holds their text.

/// The first line of a stand-in: what a recorded tree holds in place of a file whose contents are not kept.
pub const STAND_IN: &str = "plotkeeper: contents not kept";

/// The secret-named files, by file name in any case; `*` stands for any text, at most once in a name. Git reads the same
/// patterns ([`pathspecs`]), so the two can't differ.
const NAMES: [&str; 40] = [
    ".env",
    ".env.*",
    ".envrc",
    ".npmrc",
    ".netrc",
    ".pypirc",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "*.jks",
    "*.keystore",
    "*.tfvars",
    "*.kdbx",
    "credentials",
    "credentials.json",
    "credentials.yaml",
    "credentials.yml",
    "credentials.toml",
    "credentials.ini",
    "credentials.csv",
    "credentials.txt",
    "secret.json",
    "secret.yaml",
    "secret.yml",
    "secret.toml",
    "secret.env",
    "secret.txt",
    "secrets.json",
    "secrets.yaml",
    "secrets.yml",
    "secrets.toml",
    "secrets.env",
    "secrets.txt",
    "service-account*.json",
    "service_account*.json",
];

/// Names of [`NAMES`] that hold no secret: what a project shows its developers to copy.
const EXAMPLES: [&str; 4] = [".env.example", ".env.sample", ".env.template", ".env.dist"];

/// Installs and direnv need these two of a repository that tracks them.
const SETUP: [&str; 2] = [".npmrc", ".envrc"];

/// The folders whose secret-named files are test data once a repository tracks them.
const TEST_FOLDERS: [&str; 7] = [
    "test", "tests", "fixture", "fixtures", "testdata", "example", "examples",
];

/// How a secret-named file is told from one that only looks like it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Secret {
    Always,
    /// A file that installs and tests need: no secret once `HEAD` has it.
    UntilCommitted,
}

/// Whether the file at `path`, a path with `/`, is secret-named.
pub fn secret_named(path: &str) -> Option<Secret> {
    let path = path.to_ascii_lowercase();
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let named = |pattern: &&str| match pattern.split_once('*') {
        Some((start, end)) => {
            name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end)
        }
        None => name == *pattern,
    };
    if EXAMPLES.contains(&name) || !NAMES.iter().any(|n| named(&n)) {
        return None;
    }
    let test_data = folders.split('/').any(|f| TEST_FOLDERS.contains(&f));
    Some(if test_data || SETUP.contains(&name) {
        Secret::UntilCommitted
    } else {
        Secret::Always
    })
}

/// [`NAMES`] as `git` pathspecs, anywhere in the worktree: every secret-named file, and the few [`secret_named`] lets go.
pub fn pathspecs() -> impl Iterator<Item = String> {
    NAMES
        .iter()
        .map(|name| format!(":(top,icase,glob)**/{name}"))
}

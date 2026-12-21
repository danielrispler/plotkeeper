//! The path aliases of `tsconfig.json` and `jsconfig.json`: what `compilerOptions.paths` and `baseUrl` make of a
//! specifier, by TypeScript's own rules, with what a config inherits through `extends`. A config that cannot be read
//! gives no aliases.

use std::{collections::BTreeMap, rc::Rc};

use jsonc_parser::ast::Value;

use crate::extract::{
    Repo,
    folders::{folder_of, join, parent, prefix},
};

/// How many configs an `extends` chain may hold: far past any real one, and short of a stack overflow.
const DEEPEST: usize = 64;

// shortcut: a pattern's targets past the 64th are not tried, so an untrusted commit's config cannot stall the check;
// raise it when a real config lists more.
const MOST_TARGETS: usize = 64;

/// Each pattern of a `paths`, with its targets.
type Patterns = Vec<(String, Vec<String>)>;

/// The aliases one config declares or inherits.
#[derive(Default)]
struct Config {
    /// `baseUrl`, and the folder of the config that declares it.
    base: Option<(String, String)>,
    /// `paths`, and the folder of the config that declares it.
    paths: Option<(String, Patterns)>,
}

/// The repository's configs, each read once.
pub(super) struct Aliases<'a> {
    repo: &'a Repo<'a>,
    configs: BTreeMap<String, Rc<Config>>,
}

impl<'a> Aliases<'a> {
    pub(super) fn new(repo: &'a Repo<'a>) -> Aliases<'a> {
        Aliases {
            repo,
            configs: BTreeMap::new(),
        }
    }

    /// The paths `spec` may name when `from` imports it, in the order to try them; none for a relative specifier.
    pub(super) fn targets(&mut self, from: &str, spec: &str) -> Vec<String> {
        if matches!(spec.split('/').next(), Some("." | "..")) {
            return Vec::new();
        }
        let Some(file) = self.nearest(from) else {
            return Vec::new();
        };
        let config = self.config(&file, 0);
        // None without a `baseUrl`; none inside when it lies outside the repository.
        let base = config
            .base
            .as_ref()
            .map(|(folder, url)| within(folder, url).map(|base| prefix(&base)));
        if let Some((folder, paths)) = &config.paths
            && let Some((targets, star)) = matching(paths, spec)
        {
            let Some(folder) = base.unwrap_or_else(|| Some(folder.clone())) else {
                return Vec::new();
            };
            return targets
                .iter()
                .take(MOST_TARGETS)
                .filter_map(|target| within(&folder, &target.replacen('*', star, 1)))
                .collect();
        }
        base.flatten()
            .and_then(|base| within(&base, spec))
            .into_iter()
            .collect()
    }

    /// The config of the nearest folder at or above `from` that has one: its `tsconfig.json`, else its `jsconfig.json`.
    fn nearest(&self, from: &str) -> Option<String> {
        std::iter::successors(Some(folder_of(from)), |folder| parent(folder))
            .flat_map(|folder| {
                ["tsconfig.json", "jsconfig.json"].map(|name| format!("{folder}{name}"))
            })
            .find(|file| self.repo.files().contains(file.as_str()))
    }

    /// What `file` declares, over what the configs it extends declare; `depth` is how many configs led to it.
    fn config(&mut self, file: &str, depth: usize) -> Rc<Config> {
        if let Some(config) = self.configs.get(file) {
            return config.clone();
        }
        // Stands in while the configs it extends are read, so a cycle ends.
        self.configs.insert(file.to_string(), Rc::default());
        let text = self.repo.read(file).unwrap_or_default();
        let parsed = jsonc_parser::parse_to_ast(
            // A UTF-8 byte order mark, which some editors write, is not JSON.
            text.trim_start_matches('\u{feff}'),
            &jsonc_parser::CollectOptions::default(),
            &jsonc_parser::ParseOptions::default(),
        );
        let json = parsed.ok().and_then(|parsed| parsed.value);
        let json = json.as_ref().and_then(Value::as_object);
        let folder = folder_of(file);
        let mut config = Config::default();
        let extends = match json.and_then(|json| json.get("extends")) {
            Some(extends) => match &extends.value {
                Value::StringLit(one) => vec![one.value.to_string()],
                list => strings(list),
            },
            None => Vec::new(),
        };
        for spec in extends {
            let Some(parent) = self.extended(folder, &spec).filter(|_| depth < DEEPEST) else {
                continue;
            };
            let parent = self.config(&parent, depth + 1);
            config.base = parent.base.clone().or(config.base);
            config.paths = parent.paths.clone().or(config.paths);
        }
        // An option of its own replaces the inherited one, and `null` clears it.
        let options = json.and_then(|json| json.get_object("compilerOptions"));
        let option = |name: &str| options.and_then(|options| options.get(name));
        if let Some(url) = option("baseUrl") {
            let url = url.value.as_string_lit();
            config.base = url.map(|url| (folder.to_string(), url.value.to_string()));
        }
        if let Some(paths) = option("paths") {
            config.paths = paths.value.as_object().map(|paths| {
                let paths = paths.properties.iter();
                let paths = paths.map(|p| (p.name.as_str().to_string(), strings(&p.value)));
                (folder.to_string(), paths.collect())
            });
        }
        let config = Rc::new(config);
        self.configs.insert(file.to_string(), config.clone());
        config
    }

    /// The tracked config the `extends` entry `spec` names from `folder`: a file, its `.json` written or not, or the
    /// `tsconfig.json` of `.` or `..`; none for a package's.
    fn extended(&self, folder: &str, spec: &str) -> Option<String> {
        if matches!(spec, "." | "..") {
            return self.extended(folder, &format!("{spec}/tsconfig.json"));
        }
        if !spec.starts_with("./") && !spec.starts_with("../") {
            return None;
        }
        let target = join(folder, spec)?;
        [target.clone(), format!("{target}.json")]
            .into_iter()
            .find(|file| self.repo.files().contains(file.as_str()))
    }
}

/// The strings of a JSON list; none for any other value.
fn strings(value: &Value) -> Vec<String> {
    let list = value.as_array().into_iter().flat_map(|list| &list.elements);
    list.filter_map(|v| Some(v.as_string_lit()?.value.to_string()))
        .collect()
}

/// `path`, its separators `/` or `\`, joined to `folder`, or none when it leaves the repository.
fn within(folder: &str, path: &str) -> Option<String> {
    if path.starts_with('/') {
        return None;
    }
    join(folder, &path.replace('\\', "/"))
}

/// The targets of the pattern `spec` matches, with the text its `*` stands for: an exact pattern first, then the one
/// with the longest text before its `*`.
fn matching<'p, 's>(
    paths: &'p [(String, Vec<String>)],
    spec: &'s str,
) -> Option<(&'p [String], &'s str)> {
    if let Some((_, targets)) = paths.iter().find(|(pattern, _)| pattern == spec) {
        return Some((targets, ""));
    }
    paths
        .iter()
        .filter_map(|(pattern, targets)| {
            let (before, after) = pattern.split_once('*')?;
            let star = spec.strip_prefix(before)?.strip_suffix(after)?;
            Some((before.len(), targets.as_slice(), star))
        })
        // The last of equals wins below, and TypeScript takes the first.
        .rev()
        .max_by_key(|(before, ..)| *before)
        .map(|(_, targets, star)| (targets, star))
}

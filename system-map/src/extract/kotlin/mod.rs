//! The `kotlin-imports` extractor: the imports of production Kotlin files, read as text with no `kotlinc` or Gradle run
//! (ADR 0002), paired with the Kotlin and Java files that declare what they name; and the imports of Java files that name
//! Kotlin code, which `java-imports` does not see (#1410).

mod lexer;

use std::collections::{BTreeMap, BTreeSet};

use lexer::{Tok, tokens};

use super::{
    Extractor, Output, Pair, Repo, Unsure, java,
    names::{Lookup, Names},
};

pub(crate) struct KotlinImports;

impl Extractor for KotlinImports {
    fn name(&self) -> &'static str {
        "kotlin-imports"
    }

    fn reads(&self, file: &str) -> bool {
        file.ends_with(".kt")
    }

    /// A file outside production code, judged on its source root (`outside_production`), or one the reader cannot lex.
    fn skips(&self, repo: &Repo, file: &str) -> bool {
        let Some(text) = repo.read(file) else {
            return true;
        };
        Unit::read(&text).is_none_or(|unit| outside_production(file, unit.package.as_deref()))
    }

    /// A skipped file in a folder of tests, or in a source set whose name contains `test` (`androidTest`): other sets
    /// (`free`, `debug`) hold no tests.
    fn skips_test(&self, repo: &Repo, file: &str) -> bool {
        let text = repo.read(file).unwrap_or_default();
        let package = Unit::read(&text).and_then(|unit| unit.package);
        let root = java::source_root(file, package.as_deref());
        let in_test_set = source_sets(&root)
            .iter()
            .any(|set| set.to_ascii_lowercase().contains("test"));
        (crate::is_test(file) || in_test_set) && self.skips(repo, file)
    }

    fn extract(&self, repo: &Repo) -> Output {
        kotlin_imports(repo)
    }

    #[cfg(test)]
    fn fixture(&self) -> super::contract::Fixture {
        use super::contract::{Case, Fixture, MissingConfig};
        // The package and the one class of a source file: `src/main/kotlin/a/A.kt` is `a` and `A`.
        fn names(file: &str) -> (String, String) {
            let path = file
                .trim_start_matches("src/main/kotlin/")
                .trim_start_matches("src/test/kotlin/");
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            (
                folder.replace('/', "."),
                name.trim_end_matches(".kt").to_string(),
            )
        }
        Fixture {
            support: Vec::new(),
            source: |name| format!("src/main/kotlin/{name}/{}.kt", name.to_uppercase()),
            importing: |from, to| {
                let ((from_package, from_class), (to_package, to_class)) = (names(from), names(to));
                format!(
                    "package {from_package}\n\nimport {to_package}.{to_class}\n\nclass {from_class}\n"
                )
            },
            plain: |name| {
                let (package, class) = names(name);
                format!("package {package}\n\nclass {class}\n")
            },
            missing_config: MissingConfig::None,
            malformed_config: None,
            test_file: Some(|name| format!("src/test/kotlin/{name}/{}.kt", name.to_uppercase())),
            skip: vec![(Case::MalformedConfig, "kotlin-imports has no config file")],
        }
    }
}

/// The source sets a source root names: each `<set>` of a `src/<set>/kotlin` or `src/<set>/java` in it.
fn source_sets<'f>(root: &[&'f str]) -> Vec<&'f str> {
    root.windows(3)
        .filter(|w| w[0] == "src" && matches!(w[2], "kotlin" | "java"))
        .map(|w| w[1])
        .collect()
}

/// Whether a file is outside production code: its source root, found as Java's is, names a source set that is neither
/// `main` nor a multiplatform main set (`commonMain`), or names none and holds a folder named `test` or `tests`.
fn outside_production(file: &str, package: Option<&str>) -> bool {
    let root = java::source_root(file, package);
    let sets = source_sets(&root);
    if sets.is_empty() {
        root.iter().any(|&f| f == "test" || f == "tests")
    } else {
        !sets.iter().all(|&s| s == "main" || s.ends_with("Main"))
    }
}

/// One `import` line.
#[derive(Debug)]
struct Import<'t> {
    /// The dotted name's segments, a `.*` and an `as` name left out.
    name: Vec<&'t str>,
    on_demand: bool,
    /// The line of the `import`.
    line: u32,
}

/// One top-level declaration another file can import: a `private` one is not kept.
#[derive(Debug)]
struct Declaration<'t> {
    name: &'t str,
    /// Whether it is a class, interface, object or type alias; else it is a function or a property.
    is_type: bool,
    /// Whether it is an `actual` declaration, one platform's side of an `expect` one.
    is_actual: bool,
}

/// What the reader takes from a Kotlin file.
#[derive(Debug, Default)]
struct Unit<'t> {
    /// The name `@file:JvmName` gives the class its functions and properties are compiled into.
    jvm_name: Option<&'t str>,
    package: Option<String>,
    imports: Vec<Import<'t>>,
    declarations: Vec<Declaration<'t>>,
    /// The names in the code after its imports.
    mentions: BTreeSet<&'t str>,
}

type Tokens<'t> = [(Tok<'t>, u32)];

fn tok<'t>(tokens: &Tokens<'t>, at: usize) -> Option<Tok<'t>> {
    tokens.get(at).map(|(tok, _)| *tok)
}

fn is(tokens: &Tokens, at: usize, punct: char) -> bool {
    tok(tokens, at) == Some(Tok::Punct(punct))
}

impl<'t> Unit<'t> {
    /// The unit of `text`, or none when the reader cannot lex it.
    fn read(text: &'t str) -> Option<Unit<'t>> {
        let tokens = tokens(text)?;
        let mut unit = Unit::default();
        let body = &tokens[unit.read_header(&tokens)..];
        unit.declarations = declarations(body);
        unit.mentions = body
            .iter()
            .filter_map(|(tok, _)| match tok {
                Tok::Name(name) => Some(*name),
                _ => None,
            })
            .collect();
        Some(unit)
    }

    /// Reads the header, `@file:` annotations, an optional `package` line and the `import` lines, and gives the token
    /// after it.
    fn read_header(&mut self, tokens: &Tokens<'t>) -> usize {
        let mut at = 0;
        while is(tokens, at, '@')
            && tok(tokens, at + 1) == Some(Tok::Name("file"))
            && is(tokens, at + 2, ':')
        {
            let end = after_annotation(tokens, at);
            self.jvm_name = self.jvm_name.or_else(|| jvm_name(&tokens[at..end]));
            at = end;
        }
        if tok(tokens, at) == Some(Tok::Keyword("package")) {
            let (name, end, _) = dotted(tokens, at + 1);
            self.package = (!name.is_empty()).then(|| name.join("."));
            at = end;
        }
        loop {
            if is(tokens, at, ';') {
                at += 1;
            } else if tok(tokens, at) == Some(Tok::Name("import")) {
                let (name, mut end, on_demand) = dotted(tokens, at + 1);
                if tok(tokens, end) == Some(Tok::Keyword("as")) {
                    end += 2;
                }
                if !name.is_empty() {
                    self.imports.push(Import {
                        name,
                        on_demand,
                        line: tokens[at].1,
                    });
                }
                at = end;
            } else {
                return at.min(tokens.len());
            }
        }
    }
}

/// The name in the `JvmName("…")` of the annotation `tokens`, if it holds one.
fn jvm_name<'t>(tokens: &Tokens<'t>) -> Option<&'t str> {
    let at = tokens
        .iter()
        .position(|(tok, _)| *tok == Tok::Name("JvmName"))?;
    tokens[at..].iter().find_map(|(tok, _)| match tok {
        Tok::Literal(name) => Some(*name),
        _ => None,
    })
}

/// A dotted name read from `at` with an optional `.*` after it: its segments, the token after it, and whether `.*` ended
/// it.
fn dotted<'t>(tokens: &Tokens<'t>, mut at: usize) -> (Vec<&'t str>, usize, bool) {
    let mut name = Vec::new();
    while let Some(Tok::Name(segment)) = tok(tokens, at) {
        name.push(segment);
        at += 1;
        if !is(tokens, at, '.') {
            break;
        }
        if is(tokens, at + 1, '*') {
            return (name, at + 2, true);
        }
        at += 1;
    }
    (name, at, false)
}

/// The token after the bracket group that opens at `at`.
fn after_group(tokens: &Tokens, mut at: usize) -> usize {
    let mut depth = 0usize;
    while let Some(tok) = tok(tokens, at) {
        at += 1;
        match tok {
            Tok::Punct('(' | '[' | '{') => depth += 1,
            Tok::Punct(')' | ']' | '}') => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 {
            break;
        }
    }
    at
}

/// The token after the type parameters or arguments that open with the `<` at `at`. The `>` of an arrow closes nothing.
/// No type holds a keyword but `in`, so the reading stops at any other: an unclosed `<` is never read past the next
/// declaration.
fn after_angles(tokens: &Tokens, mut at: usize) -> usize {
    let mut depth = 0usize;
    while let Some(tok) = tok(tokens, at) {
        match tok {
            Tok::Punct('(' | '[' | '{') => {
                at = after_group(tokens, at);
                continue;
            }
            Tok::Punct('<') => depth += 1,
            Tok::Punct('>') if !is(tokens, at - 1, '-') => depth -= 1,
            Tok::Keyword(word) if word != "in" => break,
            _ => {}
        }
        at += 1;
        if depth == 0 {
            break;
        }
    }
    at
}

/// The token after the annotation at `at`, a `@`: `@A`, `@a.b.A<T>(…)`, `@file:A` or `@[A B]`.
fn after_annotation(tokens: &Tokens, at: usize) -> usize {
    let mut next = at + 1;
    if is(tokens, next + 1, ':') {
        next += 2;
    }
    if is(tokens, next, '[') {
        return after_group(tokens, next);
    }
    (_, next, _) = dotted(tokens, next);
    if is(tokens, next, '<') {
        next = after_angles(tokens, next);
    }
    if is(tokens, next, '(') {
        next = after_group(tokens, next);
    }
    next
}

/// The words that may stand between `private` or `actual` and the declaration it is on.
const MODIFIERS: &[&str] = &[
    "abstract",
    "actual",
    "annotation",
    "const",
    "data",
    "enum",
    "expect",
    "external",
    "final",
    "infix",
    "inline",
    "internal",
    "lateinit",
    "open",
    "operator",
    "override",
    "private",
    "public",
    "sealed",
    "suspend",
    "tailrec",
    "value",
];

/// The declarations of `tokens` outside every bracket, the `private` ones left out.
fn declarations<'t>(tokens: &Tokens<'t>) -> Vec<Declaration<'t>> {
    let mut found = Vec::new();
    let mut at = 0;
    // The modifiers read since the last token that is none, so the `private` of a `private set` is on no declaration.
    let (mut is_private, mut is_actual) = (false, false);
    while let Some(token) = tok(tokens, at) {
        let declared = match token {
            Tok::Punct('(' | '[' | '{') => {
                at = after_group(tokens, at);
                (is_private, is_actual) = (false, false);
                continue;
            }
            Tok::Punct('@') => {
                at = after_annotation(tokens, at);
                continue;
            }
            Tok::Name(word) if MODIFIERS.contains(&word) => {
                is_private |= word == "private";
                is_actual |= word == "actual";
                at += 1;
                continue;
            }
            // `fun interface X` declares a type.
            Tok::Keyword("fun") if tok(tokens, at + 1) == Some(Tok::Keyword("interface")) => {
                at += 1;
                continue;
            }
            Tok::Keyword("fun" | "val" | "var") => {
                function_or_property(tokens, at + 1).map(|name| (name, false))
            }
            // `X::class` declares nothing.
            Tok::Keyword("class" | "interface" | "object" | "typealias")
                if at == 0 || !is(tokens, at - 1, ':') =>
            {
                match tok(tokens, at + 1) {
                    Some(Tok::Name(name)) => Some((name, true)),
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some((name, is_type)) = declared
            && !is_private
        {
            found.push(Declaration {
                name,
                is_type,
                is_actual,
            });
        }
        (is_private, is_actual) = (false, false);
        at += 1;
    }
    found
}

/// The name of the function or property whose `fun`, `val` or `var` is right before `at`: past its type parameters,
/// the last segment of its receiver and name, `<T> List<T>.second`. None for an anonymous function.
fn function_or_property<'t>(tokens: &Tokens<'t>, mut at: usize) -> Option<&'t str> {
    if is(tokens, at, '<') {
        at = after_angles(tokens, at);
    }
    loop {
        let name = match tok(tokens, at)? {
            Tok::Punct('@') => {
                at = after_annotation(tokens, at);
                None
            }
            Tok::Punct('(') => {
                at = after_group(tokens, at);
                None
            }
            Tok::Name(name) => {
                at += 1;
                if is(tokens, at, '<') {
                    at = after_angles(tokens, at);
                }
                Some(name)
            }
            _ => return None,
        };
        while is(tokens, at, '?') {
            at += 1;
        }
        if is(tokens, at, '.') {
            at += 1;
        } else if name.is_some() {
            return name;
        }
    }
}

/// What the repository's production files declare, by `package.Name`: a file with no package line declares nothing here.
struct Index<'a> {
    /// Every declaration.
    names: Names<&'a str>,
    /// The types alone, which may start a longer name.
    types: Names<&'a str>,
    /// Each package with the names declared in it.
    packages: BTreeMap<&'a str, BTreeSet<&'a str>>,
    /// What Java code can name in Kotlin files: their types, and the classes their functions and properties are
    /// compiled into.
    from_java: Names<&'a str>,
    /// The types Java files declare.
    java_types: BTreeSet<String>,
}

/// What a name stands for: the name, and the files that declare it.
type Found<'i> = (String, Lookup<'i, &'i str>);

impl<'a> Index<'a> {
    fn new(
        units: &'a BTreeMap<&str, Unit>,
        java_units: &'a BTreeMap<&str, java::Unit>,
    ) -> Index<'a> {
        let mut index = Index {
            names: Names::new(),
            types: Names::new(),
            packages: BTreeMap::new(),
            from_java: Names::new(),
            java_types: BTreeSet::new(),
        };
        for (&file, unit) in java_units {
            for name in &unit.types {
                if let Some(package) = &unit.package {
                    index.add(package, name, true, file);
                    index.java_types.insert(format!("{package}.{name}"));
                }
            }
        }
        let mut actual = Vec::new();
        for (&file, unit) in units {
            let Some(package) = &unit.package else {
                continue;
            };
            for declaration in &unit.declarations {
                if declaration.is_actual {
                    actual.push((package, declaration, file));
                } else {
                    index.add_kotlin(package, declaration, file);
                }
            }
            if unit.declarations.iter().any(|d| !d.is_type) {
                let class = unit
                    .jvm_name
                    .map_or_else(|| file_class(file), str::to_string);
                index
                    .from_java
                    .register(&format!("{package}.{class}"), file);
            }
        }
        // An `actual` declaration stands only when no other file declares its name without `actual`: an import means the
        // `expect` one.
        actual.retain(|(package, declaration, file)| {
            match index
                .names
                .lookup(&format!("{package}.{}", declaration.name))
            {
                Lookup::Unknown => true,
                Lookup::One(other) => other == file,
                Lookup::Ambiguous(_) => false,
            }
        });
        for (package, declaration, file) in actual {
            index.add_kotlin(package, declaration, file);
        }
        index
    }

    fn add_kotlin(&mut self, package: &'a str, declaration: &Declaration<'a>, file: &'a str) {
        let name = declaration.name;
        self.add(package, name, declaration.is_type, file);
        if declaration.is_type {
            self.from_java.register(&format!("{package}.{name}"), file);
        }
    }

    fn add(&mut self, package: &'a str, name: &'a str, is_type: bool, file: &'a str) {
        let full = format!("{package}.{name}");
        self.names.register(&full, file);
        if is_type {
            self.types.register(&full, file);
        }
        self.packages.entry(package).or_default().insert(name);
    }

    /// What the import of `name` names: the first prefix that is a type, or the whole name, unless a wildcard follows it.
    fn imported(&self, name: &[&str], on_demand: bool) -> Option<Found<'_>> {
        (2..=name.len()).find_map(|end| {
            let prefix = name[..end].join(".");
            let whole = end == name.len() && !on_demand;
            let names = if whole { &self.names } else { &self.types };
            match names.lookup(&prefix) {
                Lookup::Unknown => None,
                found => Some((prefix, found)),
            }
        })
    }

    /// The Kotlin type or file class a Java import of `name` names. None when a Java file declares the name too: that
    /// import is `java-imports`' to settle.
    fn imported_by_java(&self, name: &[String]) -> Option<Found<'_>> {
        (2..=name.len())
            .map(|end| name[..end].join("."))
            .take_while(|prefix| !self.java_types.contains(prefix))
            .find_map(|prefix| match self.from_java.lookup(&prefix) {
                Lookup::Unknown => None,
                found => Some((prefix, found)),
            })
    }
}

/// The class the functions and properties of `file` are compiled into when no `@file:JvmName` names it: `UtilsKt` for
/// `utils.kt`, with an underscore for each character no Java name takes and before a leading digit.
fn file_class(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    let mut class: String = name
        .strip_suffix(".kt")
        .unwrap_or(name)
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '$' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if class.starts_with(char::is_numeric) {
        class.insert(0, '_');
    } else if let Some(first) = class.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    class + "Kt"
}

/// Each Kotlin file paired with the files that declare what it imports, and each Java file with the Kotlin files that
/// declare what it imports.
fn kotlin_imports(repo: &Repo) -> Output {
    let texts: BTreeMap<&str, String> = repo
        .files()
        .iter()
        .filter(|&&f| KotlinImports.reads(f) && !repo.is_ignored(f))
        .filter_map(|&f| Some((f, repo.read(f)?)))
        .collect();
    let units: BTreeMap<&str, Unit> = texts
        .iter()
        .filter_map(|(&f, text)| Some((f, Unit::read(text)?)))
        .filter(|(f, unit)| !outside_production(f, unit.package.as_deref()))
        .collect();
    let java_units = java::units(repo);
    let index = Index::new(&units, &java_units);
    let mut found = Output::default();
    for (&file, unit) in &units {
        for import in &unit.imports {
            if let Some(of) = index.imported(&import.name, import.on_demand) {
                hit(&mut found, file, import.line, of);
            } else if import.on_demand {
                let package = import.name.join(".");
                if unit.package.as_deref() == Some(&package) {
                    continue;
                }
                // Only the names the code mentions: a package shared by two sample apps is no use of both.
                let names = index.packages.get(package.as_str());
                for name in names.into_iter().flatten() {
                    if unit.mentions.contains(name) {
                        let name = format!("{package}.{name}");
                        let lookup = index.names.lookup(&name);
                        hit(&mut found, file, import.line, (name, lookup));
                    }
                }
            }
        }
    }
    for (&file, unit) in &java_units {
        for import in &unit.imports {
            // `import static a.b.C.x;` names the type before its member. A plain wildcard is not read.
            let name = match (import.is_static, import.on_demand) {
                (true, false) => &import.name[..import.name.len() - 1],
                (false, true) => continue,
                _ => &import.name[..],
            };
            if let Some(of) = index.imported_by_java(name) {
                hit(&mut found, file, import.line, of);
            }
        }
    }
    found
}

/// Adds what the import at `line` of `file` found: a pair, or the file as Unsure when two files declare the name.
fn hit(output: &mut Output, file: &str, line: u32, (name, lookup): Found) {
    match lookup {
        Lookup::One(to) => output.pairs.push(Pair::at(file, to, line)),
        Lookup::Ambiguous(targets) => output.unsure.push(Unsure {
            file: file.to_string(),
            name,
            reason: "declared twice".into(),
            candidates: targets.into_iter().map(ToString::to_string).collect(),
        }),
        Lookup::Unknown => {}
    }
}

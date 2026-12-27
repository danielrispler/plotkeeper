//! `kotlin-imports`: Kotlin repositories in temporary folders, read through `check` and `imports` (#1410).

use serde_json::{Value, json};

use crate::common::{
    assert_unsure_file_listed_and_link_unproven, extractor_map, pairs, repo, report, sites,
};

/// A map naming `kotlin-imports` whose parts are `parts`, each an id with its paths, whose import links are `links`, and
/// which ignores `ignored` besides its own file.
fn map(parts: &[(&str, &[&str])], links: &[(&str, &str)], ignored: &[&str]) -> Value {
    extractor_map("kotlin-imports", parts, links, ignored)
}

/// The importing file of most tests, in part `a`.
const MAIN: &str = "a/src/main/kotlin/app/Main.kt";

/// The importing Java file of most tests, in part `a`.
const JAVA: &str = "a/src/main/java/app/Main.java";

/// What `main`, holding `text`, gives in a repository of `files`, part `b` owning them: each file it pairs with, and
/// each name it is unsure of, as `name?` and the candidates. No other file gives anything.
fn found(main: &str, text: &str, files: &[(&str, &str)]) -> Vec<String> {
    let mut all = vec![(main, text)];
    all.extend(files);
    let (_dir, root) = repo(&map(&[("b", &["**"]), ("a", &["a/"])], &[], &[]), &all);
    let report = report(&root);
    assert_eq!(report.notes, Vec::<String>::new());
    let prefix = format!("{main}>");
    let mut found: Vec<String> = pairs(&report)
        .iter()
        .map(|p| p.strip_prefix(&prefix).unwrap_or(p).to_string())
        .collect();
    for unsure in &report.unsure {
        assert_eq!(
            (unsure.file.as_str(), unsure.reason.as_str()),
            (main, "declared twice")
        );
        found.push(format!("{}? {}", unsure.name, unsure.candidates.join(" ")));
    }
    found
}

/// Each row: what `MAIN` holds, and what it gives (`found`) among `files`.
fn check(files: &[(&str, &str)], rows: &[(&str, &[&str])]) {
    check_from(MAIN, files, rows);
}

/// `check` of the importing file `main`.
fn check_from(main: &str, files: &[(&str, &str)], rows: &[(&str, &[&str])]) {
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|(text, want)| {
            let got = found(main, text, files);
            (got != *want).then(|| format!("{text:?}: want {want:?}, got {got:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn each_import_form_pairs_with_the_file_that_declares_its_name() {
    let files = [
        (
            "lib/C.kt",
            "package a.b\nclass C { companion object { val x = 1 } }\n",
        ),
        ("lib/Color.kt", "package a.b\nenum class Color { RED }\n"),
        ("lib/util.kt", "package a.b\nfun help() = 1\nval size = 1\n"),
        ("lib/in.kt", "package a.`in`\nclass D\n"),
        ("lib/None.kt", "class None\n"),
    ];
    check(
        &files,
        &[
            ("package app\nimport a.b.C\n", &["lib/C.kt"]),
            ("import a.b.C\n", &["lib/C.kt"]),
            (
                "package app;import a.b.C;import a.b.help;\n",
                &["lib/C.kt", "lib/util.kt"],
            ),
            ("import a.b.C as K\nclass X\n", &["lib/C.kt"]),
            (
                "import a.b.C as K\nimport a.b.size\n",
                &["lib/C.kt", "lib/util.kt"],
            ),
            ("import a.b.C.Companion.x\n", &["lib/C.kt"]),
            ("import a.b.Color.RED\n", &["lib/Color.kt"]),
            ("import a.b.Color.*\n", &["lib/Color.kt"]),
            ("import a.b.help\n", &["lib/util.kt"]),
            ("import a.b.size\n", &["lib/util.kt"]),
            ("import a.`in`.D\n", &["lib/in.kt"]),
            ("import a.`b`.C\n", &["lib/C.kt"]),
            (
                "@file:JvmName(\"M\")\n@file:[Suppress(\"a\") OptIn(X::class)]\n\npackage app\n\nimport a.b.C\n",
                &["lib/C.kt"],
            ),
            (
                "// a\n/* b */ package app // c\n/* d */ import a.b.C // e\n",
                &["lib/C.kt"],
            ),
            (
                "\u{feff}package app\r\n\r\nimport a.b.C\r\nimport a.b.help\r\n",
                &["lib/C.kt", "lib/util.kt"],
            ),
            // Names nothing declares: a library's, a longer and a shorter one, and one of a file with no package.
            (
                "import java.util.UUID\nimport a.b.Nope\nimport a.C\nimport a.b\nimport b.C\n",
                &[],
            ),
            ("import None\n", &[]),
            // A function or property is only ever the whole name.
            (
                "import a.b.help.x\nimport a.b.size.C\nimport a.b.help.*\n",
                &[],
            ),
            // An import below the header is none.
            ("class X\nimport a.b.C\n", &[]),
        ],
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "a table test: each declaration form with the names it declares and those it only looks to"
)]
fn each_declaration_form_is_found_by_its_name_and_nothing_else_is() {
    // Each row: a file's text after its package line, the names it declares, and names that look declared.
    let rows: &[(&str, &[&str], &[&str])] = &[
        ("class X", &["X"], &[]),
        ("data class X(val y: Int)", &["X"], &["y"]),
        (
            "class X<T : Any>(val y: T) : Z(1), W by y",
            &["X"],
            &["y", "Z", "W"],
        ),
        (
            "class X { class Y; fun z() = 1; val w = 1 }",
            &["X"],
            &["Y", "z", "w"],
        ),
        (
            "class X private constructor(val y: Int)\nclass Z",
            &["X", "Z"],
            &["y"],
        ),
        ("class X @Inject constructor(val y: Int)", &["X"], &["y"]),
        ("sealed interface X", &["X"], &[]),
        ("fun interface X { fun y() }", &["X"], &["y"]),
        ("object X", &["X"], &[]),
        ("data object X", &["X"], &[]),
        ("enum class X { Y }", &["X"], &["Y"]),
        ("annotation class X", &["X"], &[]),
        ("@JvmInline value class X(val y: Int)", &["X"], &["y"]),
        ("typealias X = Y", &["X"], &["Y"]),
        ("typealias X<T> = (T) -> Unit", &["X"], &["T"]),
        ("val x = object : Y { val z = 1 }", &["x"], &["Y", "z"]),
        ("val x = Y::class\nval z = 1", &["x", "z"], &["Y", "`val`"]),
        (
            "val x = Y::class\ninternal val z = 1",
            &["x", "z"],
            &["Y", "internal"],
        ),
        ("fun x() {}", &["x"], &[]),
        ("fun x(y: Int = 1): Z = y", &["x"], &["y", "Z"]),
        (
            "suspend inline fun <reified T : Any> x() = 1",
            &["x"],
            &["T", "Any"],
        ),
        ("fun <T> List<T>.x() = this[1]", &["x"], &["T", "List"]),
        (
            "fun <T : Comparable<T>> x() = 1",
            &["x"],
            &["T", "Comparable"],
        ),
        ("fun <T : (Y) -> Z> T.x() = 1", &["x"], &["T", "Y", "Z"]),
        (
            "fun Y<in Z, (W) -> V>.x() = 1",
            &["x"],
            &["Y", "Z", "W", "V"],
        ),
        ("fun Y?.x() = 1", &["x"], &["Y"]),
        ("fun Y.Companion.x() = 1", &["x"], &["Y", "Companion"]),
        ("fun (Y.() -> Z).x() = 1", &["x"], &["Y", "Z"]),
        ("fun (() -> Y)?.x() = 1", &["x"], &["Y"]),
        (
            "fun @receiver:Y(1) Z.x() = 1",
            &["x"],
            &["Y", "Z", "receiver"],
        ),
        ("fun @Y (() -> Z).x() = 1", &["x"], &["Y", "Z"]),
        ("fun x(): Y where Z : W = 1", &["x"], &["Y", "Z", "W"]),
        ("val x = fun(y: Int) = y", &["x"], &["y"]),
        ("val x = fun Y.(z: Int) = z", &["x"], &["Y", "z"]),
        ("val x: Y = 1", &["x"], &["Y"]),
        ("const val x = 1", &["x"], &[]),
        ("lateinit var x: Y", &["x"], &["Y"]),
        ("val x by lazy { val y = 1 }", &["x"], &["by", "lazy", "y"]),
        ("val x get() = 1", &["x"], &["get"]),
        ("val Y.x get() = 1", &["x"], &["Y", "get"]),
        (
            "val <T> List<T>.x: T\n    get() = this[1]",
            &["x"],
            &["T", "List", "get"],
        ),
        ("fun x() = when (val y = 1) { else -> y }", &["x"], &["y"]),
        ("val x = listOf[val y]", &["x"], &["y"]),
        ("internal fun x() = 1", &["x"], &[]),
        ("fun `x y`() = 1", &["`x y`"], &["x", "y"]),
        // A `private` declaration is left out, and a `private set` is on none.
        ("private class X", &[], &["X"]),
        ("private fun x() = 1\nfun y() = 1", &["y"], &["x"]),
        ("private fun interface X", &[], &["X"]),
        ("private @Y(1) const val x = 1", &[], &["x"]),
        ("@Y private suspend inline fun x() = 1", &[], &["x"]),
        (
            "var x = 1\n    private set\nfun y() = 1",
            &["x", "y"],
            &["set"],
        ),
        (
            "var x = 1\n    private set\n\nclass Y",
            &["x", "Y"],
            &["set"],
        ),
    ];
    let mut wrong = Vec::new();
    for (text, declared, not) in rows {
        let lib = format!("package a.b\n\n{text}\n");
        let files = [("lib/Lib.kt", lib.as_str())];
        for (names, want) in [(declared, vec!["lib/Lib.kt"]), (not, vec![])] {
            for name in *names {
                let got = found(MAIN, &format!("package app\nimport a.b.{name}\n"), &files);
                if got != want {
                    wrong.push(format!("{text:?}: {name}: want {want:?}, got {got:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_name_that_is_no_type_never_stands_for_the_start_of_a_longer_name() {
    check(
        &[
            ("lib/B.kt", "package a.b\nclass B(val backend: String)\n"),
            ("lib/routing.kt", "package a\nfun routing() = 1\n"),
        ],
        &[
            ("import a.b.backend.X\n", &[]),
            ("import a.routing.X\n", &[]),
            ("import a.routing\n", &["lib/routing.kt"]),
        ],
    );
}

#[test]
fn a_wildcard_pairs_with_the_files_whose_names_the_code_mentions() {
    // Two sample apps share a package, as Ktor's samples do.
    let files = [
        (
            "one/Routing.kt",
            "package com.example.plugins\nfun configureRouting() = 1\n",
        ),
        (
            "one/Http.kt",
            "package com.example.plugins\nfun configureHttp() = 1\n",
        ),
        (
            "two/Routing.kt",
            "package com.example.plugins\nfun configureRouting() = 1\n",
        ),
        (
            "two/Sockets.kt",
            "package com.example.plugins\nfun configureSockets() = 1\nval `is` = 1\n",
        ),
    ];
    check(
        &files,
        &[
            (
                "package com.example\nimport com.example.plugins.*\nfun main() { configureHttp() }\n",
                &["one/Http.kt"],
            ),
            (
                "import com.example.plugins.*\nfun main() { configureHttp(); configureRouting() }\n",
                &[
                    "one/Http.kt",
                    "com.example.plugins.configureRouting? one/Routing.kt two/Routing.kt",
                ],
            ),
            (
                "import com.example.plugins.*\nval s = \"${configureSockets()}\"\n",
                &["two/Sockets.kt"],
            ),
            (
                "import com.example.plugins.*\nval s = `is`\n",
                &["two/Sockets.kt"],
            ),
            // Named only in an import, a comment, a string or as a keyword.
            (
                "import com.example.plugins.*\nimport x.configureHttp\n// configureHttp\nval s = \"configureHttp\" is String\n",
                &[],
            ),
            // The file's own package needs no import.
            (
                "package com.example.plugins\nimport com.example.plugins.*\nval x = configureHttp()\n",
                &[],
            ),
        ],
    );
}

#[test]
fn a_name_two_files_declare_makes_the_importer_unsure() {
    let files = [
        ("one/C.kt", "package a\nclass C\nclass D\n"),
        ("two/C.kt", "package a\nclass C\nfun D() = D(1)\n"),
        (
            "one/f.kt",
            "package a\nfun f() = 1\nfun g() = 1\nfun g(x: Int) = 1\n",
        ),
        (
            "two/f.kt",
            "package a\nfun f(x: Int) = 1\nprivate fun g(x: String) = 1\n",
        ),
    ];
    check(
        &files,
        &[
            ("import a.C\n", &["a.C? one/C.kt two/C.kt"]),
            ("import a.C.x\n", &["a.C? one/C.kt two/C.kt"]),
            // Overloads in two files; those of one file, and a `private` one elsewhere, leave no doubt.
            ("import a.f\n", &["a.f? one/f.kt two/f.kt"]),
            ("import a.g\n", &["one/f.kt"]),
            // A class and the function that makes one share a name; only the class has members.
            ("import a.D\n", &["a.D? one/C.kt two/C.kt"]),
            ("import a.D.x\n", &["one/C.kt"]),
        ],
    );

    let text = "package app\nimport a.C\n";
    let (_dir, root) = repo(
        &map(
            &[("b", &["one/", "two/"]), ("a", &["a/"])],
            &[("a", "b")],
            &[],
        ),
        &[(MAIN, text), files[0], files[1]],
    );
    assert_unsure_file_listed_and_link_unproven(&root, MAIN);
    // An ignored copy leaves no doubt.
    let ignoring = map(
        &[("b", &["one/"]), ("a", &["a/"])],
        &[("a", "b")],
        &["two/"],
    );
    let (_dir, root) = repo(&ignoring, &[(MAIN, text), files[0], files[1]]);
    let report = report(&root);
    assert_eq!(pairs(&report), [format!("{MAIN}>one/C.kt")]);
    assert_eq!(report.problems, Vec::<String>::new());
}

#[test]
fn an_import_of_a_multiplatform_name_pairs_with_the_expect_file() {
    check(
        &[
            (
                "common/P.kt",
                "package a\nexpect fun p(): Int\nexpect class E\n",
            ),
            (
                "jvm/P.kt",
                "package a\nactual fun p() = 1\nactual typealias E = String\nactual fun lone() = 1\n",
            ),
            (
                "js/P.kt",
                "package a\nactual inline fun p() = 1\nactual class E\n",
            ),
            ("ios/two.kt", "package a\nactual fun two() = 1\n"),
            ("mac/two.kt", "package a\nactual fun two() = 1\n"),
        ],
        &[
            ("import a.p\n", &["common/P.kt"]),
            ("import a.E\n", &["common/P.kt"]),
            ("import a.*\nval x = p()\n", &["common/P.kt"]),
            // With no file that declares it otherwise, an `actual` declaration stands.
            ("import a.lone\n", &["jvm/P.kt"]),
            ("import a.two\n", &["a.two? ios/two.kt mac/two.kt"]),
        ],
    );
}

#[test]
fn a_pair_keeps_the_line_of_each_import_that_makes_it() {
    let main = "@file:Suppress(\n  \"a\"\n)\npackage app\n\nimport a.b.C\nimport a.b.D\nimport a.b.*\nval x = C()\n";
    let (_dir, root) = repo(
        &map(&[("b", &["lib/"]), ("a", &["a/"])], &[("a", "b")], &[]),
        &[
            (MAIN, main),
            ("lib/C.kt", "package a.b\nclass C\nclass D\n"),
        ],
    );
    assert_eq!(
        sites(&root, &[]),
        [6, 7, 8].map(|line| format!("{MAIN}>lib/C.kt {MAIN}:{line}"))
    );
    assert_eq!(report(&root).problems, Vec::<String>::new());
}

#[test]
fn a_file_the_reader_cannot_lex_is_skipped_whole() {
    let broken = "package a\nimport app.Main\nclass C\nval s = \"\n";
    let (_dir, root) = repo(
        &map(
            &[("b", &["lib/"]), ("a", &["a/"])],
            &[("a", "b"), ("b", "a")],
            &[],
        ),
        &[
            (MAIN, "package app\nimport a.C\nclass Main\n"),
            ("lib/C.kt", broken),
        ],
    );
    let report = report(&root);
    assert_eq!(pairs(&report), Vec::<String>::new());
    // Its part is not read, so both links pass as unproven.
    assert_eq!(report.problems, Vec::<String>::new());
    assert_eq!(report.counts.links.unproven, 2);
}

#[test]
fn a_kotlin_file_pairs_with_the_java_file_it_imports() {
    check(
        &[
            (
                "lib/src/main/java/a/J.java",
                "package a;\npublic class J { static int x; }\nclass K {}\n",
            ),
            (
                "lib/src/main/java/a/Other.java",
                "package a;\npublic class Other {}\n",
            ),
            (
                "lib/src/main/java/a/Twice.java",
                "package a;\npublic class Twice {}\n",
            ),
            ("lib/src/main/kotlin/a/Twice.kt", "package a\nclass Twice\n"),
            (
                "lib/src/test/java/a/T.java",
                "package a;\npublic class T {}\n",
            ),
            (
                "lib/src/main/java/a/Broken.java",
                "package a;\nclass Broken {}\n/*\n",
            ),
        ],
        &[
            ("import a.J\n", &["lib/src/main/java/a/J.java"]),
            ("import a.J.x\n", &["lib/src/main/java/a/J.java"]),
            ("import a.J.*\n", &["lib/src/main/java/a/J.java"]),
            ("import a.K\n", &["lib/src/main/java/a/J.java"]),
            (
                "import a.*\nval x = Other()\n",
                &["lib/src/main/java/a/Other.java"],
            ),
            (
                "import a.Twice\n",
                &["a.Twice? lib/src/main/java/a/Twice.java lib/src/main/kotlin/a/Twice.kt"],
            ),
            ("import a.T\nimport a.Broken\n", &[]),
        ],
    );
}

#[test]
fn a_java_file_pairs_with_the_kotlin_file_it_imports() {
    let files = [
        (
            "lib/C.kt",
            "package a\nclass C { class D }\nprivate class P\n",
        ),
        ("lib/Utils.kt", "package a\nfun help() = 1\n"),
        ("lib/my-size.kt", "package a\nval size = 1\n"),
        ("lib/2d.kt", "package a\nval flat = 1\n"),
        (
            "lib/Named.kt",
            "@file:Suppress(\"x\")\n@file:JvmName(\"Tools\")\npackage a\nfun tool() = 1\n",
        ),
        (
            "lib/Param.kt",
            "@file:[Y JvmName(name = \"Params\")]\npackage a\nfun param() = 1\n",
        ),
        (
            "lib/Hidden.kt",
            "package a\nprivate fun hidden() = 1\nclass H\n",
        ),
        ("lib/Bare.kt", "fun bare() = 1\n"),
        // Both sides of a multiplatform function name the file class.
        ("common/P.kt", "package a\nexpect fun p(): Int\n"),
        ("jvm/P.kt", "package a\nactual fun p() = 1\n"),
        ("one/Twice.kt", "package a\nfun one() = 1\n"),
        ("two/Twice.kt", "package a\nfun two() = 1\n"),
        // A name a Java file declares too is `java-imports`' to settle.
        ("lib/Both.kt", "package a\nclass Both\n"),
        (
            "lib/src/main/java/a/Both.java",
            "package a;\npublic class Both {}\n",
        ),
    ];
    check_from(
        JAVA,
        &files,
        &[
            ("package app;\nimport a.C;\n", &["lib/C.kt"]),
            ("package app;\nimport a.C.D;\n", &["lib/C.kt"]),
            ("import static a.C.x;\n", &["lib/C.kt"]),
            ("import static a.C.*;\n", &["lib/C.kt"]),
            ("import static a.UtilsKt.help;\n", &["lib/Utils.kt"]),
            ("import static a.UtilsKt.*;\n", &["lib/Utils.kt"]),
            ("import a.UtilsKt;\n", &["lib/Utils.kt"]),
            ("import a.My_sizeKt;\n", &["lib/my-size.kt"]),
            ("import a._2dKt;\n", &["lib/2d.kt"]),
            ("import static a.Tools.tool;\n", &["lib/Named.kt"]),
            ("import a.Params;\n", &["lib/Param.kt"]),
            ("import a.PKt;\n", &["a.PKt? common/P.kt jvm/P.kt"]),
            (
                "import a.TwiceKt;\n",
                &["a.TwiceKt? one/Twice.kt two/Twice.kt"],
            ),
            (
                "import a.NamedKt;\nimport a.HiddenKt;\nimport a.P;\nimport a.CKt;\nimport BareKt;\n",
                &[],
            ),
            // A function is no name to Java, and a plain wildcard is not read, a type's neither.
            (
                "package app;\nimport a.help;\nimport a.*;\nimport a.C.*;\n",
                &[],
            ),
            ("import a.Both;\nimport static a.Both.x;\n", &[]),
        ],
    );
    // A Java file outside production code gives nothing.
    let test = "a/src/test/java/app/MainTest.java";
    check_from(test, &files, &[("package app;\nimport a.C;\n", &[])]);
}

#[test]
fn a_map_naming_both_extractors_proves_the_links_between_java_and_kotlin() {
    let java = "a/src/main/java/a/J.java";
    let kotlin = "b/src/main/kotlin/b/K.kt";
    let files = [
        (java, "package a;\nimport b.K;\npublic class J {}\n"),
        (kotlin, "package b\nimport a.J\nclass K\n"),
    ];
    let mut both = map(
        &[("a", &["a/"]), ("b", &["b/"])],
        &[("a", "b"), ("b", "a")],
        &[],
    );
    both["extractors"] = json!(["java-imports", "kotlin-imports"]);
    let (_dir, root) = repo(&both, &files);
    let report = report(&root);
    assert_eq!(report.problems, Vec::<String>::new());
    assert_eq!(
        (report.counts.links.proven, report.counts.links.unproven),
        (2, 0)
    );
    assert_eq!(
        sites(&root, &[]),
        [
            format!("{java}>{kotlin} {java}:2"),
            format!("{kotlin}>{java} {kotlin}:2")
        ]
    );
}

#[test]
fn only_production_files_are_read() {
    // Each row: a file of package `p.q`, and whether it is production.
    for (file, read) in [
        ("m/src/main/kotlin/p/q/F.kt", true),
        ("m/src/main/java/p/q/F.kt", true),
        ("m/src/commonMain/kotlin/p/q/F.kt", true),
        ("m/src/androidMain/kotlin/F.kt", true),
        ("m/src/test/kotlin/p/q/F.kt", false),
        ("m/src/test/java/p/q/F.kt", false),
        ("m/src/androidTest/kotlin/p/q/F.kt", false),
        ("m/src/commonTest/kotlin/F.kt", false),
        ("m/src/testFixtures/kotlin/p/q/F.kt", false),
        ("m/src/debug/kotlin/p/q/F.kt", false),
        ("m/src/free/java/p/q/F.kt", false),
        ("m/src/commonJvmAndroid/kotlin/p/q/F.kt", false),
        ("src/test/kotlin/F.kt", false),
        // No `src/<set>/kotlin` or `src/<set>/java` shape: the folder leaves out the common root package `p`.
        ("common/src/q/F.kt", true),
        ("common/src/F.kt", true),
        ("common/test/q/F.kt", false),
        ("common/tests/F.kt", false),
        ("F.kt", true),
        // A `test` folder that is a package, or stands under a production set.
        ("m/src/main/kotlin/test/F.kt", true),
        ("test/m/src/main/kotlin/F.kt", true),
    ] {
        let text = "package p.q\nimport app.Main\nclass F\n";
        let main = "package app\nimport p.q.F\nclass Main\n";
        let (_dir, root) = repo(
            &map(&[("b", &["**"]), ("a", &["a/"])], &[], &[]),
            &[(MAIN, main), (file, text)],
        );
        let report = report(&root);
        let want = if read {
            vec![format!("{MAIN}>{file}"), format!("{file}>{MAIN}")]
        } else {
            vec![]
        };
        assert_eq!(pairs(&report), want, "{file}");
    }
    // The package's own folders are no source set: `src.x.java` is a package here.
    let file = "m/src/x/java/F.kt";
    let main = "package app\nimport src.x.java.F\n";
    let found = found(MAIN, main, &[(file, "package src.x.java\nclass F\n")]);
    assert_eq!(found, [file]);
}

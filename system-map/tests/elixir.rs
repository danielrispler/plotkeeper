//! `elixir-references`: Elixir repositories in temporary folders, read through `check` and `imports` (spec #1451,
//! "Testing Decisions").

use serde_json::{Value, json};

use crate::common::{
    assert_unsure_file_listed_and_link_unproven, extractor_map, imports_json, pairs, repo, report,
    sites,
};

/// A map naming `elixir-references` whose parts are `parts`, each an id with its paths, and whose import links are
/// `links`.
fn map(parts: &[(&str, &[&str])], links: &[(&str, &str)]) -> Value {
    extractor_map("elixir-references", parts, links, &[])
}

/// The file pairs of a repository of `files`, its part `a` owning everything under `a/` and `b` the rest.
fn elixir_pairs(files: &[(&str, &str)]) -> Vec<String> {
    let (_dir, root) = repo(&map(&[("b", &["**"]), ("a", &["a/"])], &[]), files);
    pairs(&report(&root))
}

/// The naming file of most tests, in part `a`.
const MAIN: &str = "a/lib/main.ex";

/// The modules the library of part `b` declares, one a file, named for it.
const LIBRARY: &[&str] = &[
    "C",
    "P",
    "Z",
    "A.B",
    "A.C",
    "A.C.D",
    "A",
    "Top.Mid",
    "Top.Mid.Leaf",
    "Outer.Inner.Leaf",
    "One.T",
    "One.T.V",
    "Two.T",
    "Two.T.U",
];

/// The library modules `MAIN`, holding `text`, names, sorted.
fn named(text: &str) -> Vec<String> {
    let library: Vec<(String, String)> = LIBRARY
        .iter()
        .map(|m| (format!("b/lib/{m}.ex"), format!("defmodule {m} do\nend\n")))
        .collect();
    let mut files = vec![(MAIN, text)];
    files.extend(library.iter().map(|(f, t)| (f.as_str(), t.as_str())));
    let prefix = format!("{MAIN}>b/lib/");
    let mut found: Vec<String> = elixir_pairs(&files)
        .iter()
        .map(|p| {
            let to = p.strip_prefix(&prefix).unwrap_or(p);
            to.strip_suffix(".ex").unwrap_or(to).to_string()
        })
        .collect();
    found.sort();
    found
}

/// Each row: what `MAIN` holds, and the modules it names.
fn check(rows: &[(&str, &[&str])]) {
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|(text, want)| {
            let mut want = want.to_vec();
            want.sort();
            let got = named(text);
            (got != want).then(|| format!("{text:?}: want {want:?}, got {got:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_directive_form_names_its_modules() {
    check(&[
        ("alias A.B\n", &["A.B"]),
        ("alias(A.B)\n", &["A.B"]),
        ("alias A.{B, C.D}\n", &["A.B", "A.C.D"]),
        ("alias Elixir.{A, C}\n", &["A", "C"]),
        ("alias(A.{B,\n  C})\n", &["A.B", "A.C"]),
        ("alias A.B, as: Z\nZ.f()\n", &["A.B"]),
        ("import A.B\n", &["A.B"]),
        ("import A.B, only: [f: 1]\n", &["A.B"]),
        ("use A.B\n", &["A.B"]),
        ("use A.B, :view\n", &["A.B"]),
        ("require A.B\n", &["A.B"]),
        ("require A.{B, C}\n", &["A.B", "A.C"]),
        (
            "require Top.Mid, as: Z\nZ.Leaf.f()\n",
            &["Top.Mid", "Top.Mid.Leaf"],
        ),
        ("import Top.Mid\nMid.Leaf.f()\n", &["Top.Mid"]),
        ("require Top.Mid\nMid.Leaf.f()\n", &["Top.Mid"]),
    ]);
}

#[test]
fn every_mention_counts_by_full_name_and_through_an_alias() {
    let forms = [
        "NAME.f()",
        "NAME.f",
        "%NAME{}",
        "@spec f() :: NAME.t()",
        "&NAME.f/1",
        "x = NAME",
        "1..NAME.max()",
        "[...NAME]",
        "scope \"/\", NAME",
        "Elixir.FULL.f()",
    ];
    let mut rows = Vec::new();
    for form in forms {
        let full = form
            .replace("NAME", "Top.Mid.Leaf")
            .replace("FULL", "Top.Mid.Leaf");
        rows.push((full, vec!["Top.Mid.Leaf"]));
        // `Mid.Leaf` is in the library only through the alias; a leading `Elixir.` passes every alias by.
        if !form.starts_with("Elixir") {
            let short = form.replace("NAME", "Mid.Leaf");
            rows.push((
                format!("alias Top.Mid\n{short}"),
                vec!["Top.Mid", "Top.Mid.Leaf"],
            ));
        }
    }
    let rows: Vec<(&str, &[&str])> = rows.iter().map(|(t, w)| (t.as_str(), &w[..])).collect();
    check(&rows);
}

#[test]
fn an_undeclared_name_an_atom_and_a_key_give_nothing() {
    check(&[
        ("A.B.Nope.f()\nC\n", &["C"]),
        ("A.Nope\nC\n", &["C"]),
        ("x.A.B\nC\n", &["C"]),
        ("x = :A\nC\n", &["C"]),
        ("x = [A: 1]\nC\n", &["C"]),
    ]);
}

#[test]
fn an_alias_holds_to_the_end_of_its_block() {
    check(&[
        (
            "alias One.T\ndef f do\n  alias Two.T\n  T.U.f()\nend\nT.V.f()\n",
            &["One.T", "One.T.V", "Two.T", "Two.T.U"],
        ),
        (
            "def f do\n  alias Top.Mid\nend\ndef g do\n  Mid.Leaf.f()\nend\n",
            &["Top.Mid"],
        ),
        ("fn ->\n  alias Top.Mid\nend\nMid.Leaf.f()\n", &["Top.Mid"]),
        // It holds from its line.
        ("Mid.Leaf.f()\nalias Top.Mid\n", &["Top.Mid"]),
        // An argument is expanded through the aliases before it.
        (
            "alias Top.Mid\nalias Mid.Leaf, as: Z\nZ\n",
            &["Top.Mid", "Top.Mid.Leaf"],
        ),
        // A nested module aliases its first segment in the enclosing block.
        (
            "defmodule Outer do\n  defmodule Inner do\n  end\n  Inner.Leaf.f()\nend\n",
            &["Outer.Inner.Leaf"],
        ),
        (
            "defmodule Outer do\n  defmodule Inner.Deep do\n  end\n  Inner.Leaf.f()\nend\n",
            &["Outer.Inner.Leaf"],
        ),
        // `defmodule __MODULE__.Inner` makes none.
        (
            "defmodule Outer do\n  defmodule __MODULE__.Inner do\n  end\n  Inner.Leaf.f()\n  C\nend\n",
            &["C"],
        ),
        // An Erlang module: its `as:` name then names nothing.
        (
            "alias Top.Mid\nalias :maps, as: Mid\nMid.Leaf.f()\n",
            &["Top.Mid"],
        ),
        ("alias :maps, as: C\nC.f()\nA\n", &["A"]),
        ("alias :\"maps\", as: C\nC.f()\nA\n", &["A"]),
        // So does one whose module is not written out; the code in it is read.
        ("alias unquote(A), as: C\nC.f()\n", &["A"]),
        ("alias(unquote(x), as: C)\nC.f()\nA\n", &["A"]),
        ("alias :\"a#{A}\", as: C\nC.f()\n", &["A"]),
        ("alias unquote(x).Foo, as: C\nC.f()\nA\n", &["A"]),
        ("require unquote(x).Foo, as: C\nC.f()\nA\n", &["A"]),
        ("alias A.unquote(x), as: C\nC.f()\n", &["A"]),
        ("require A.unquote(x), as: C\nC.f()\n", &["A"]),
        // `Mid` is no alias of the part that is written.
        ("alias Top.Mid.unquote(x)\nMid.Leaf\n", &["Top.Mid"]),
    ]);
    // `as:` is found past brackets nested 256 deep and no deeper, so nested directives take no quadratic time.
    let deep = |n: usize| {
        format!(
            "alias unquote({}{}), as: C\nA\n",
            "[".repeat(n),
            "]".repeat(n)
        )
    };
    check(&[(&deep(255), &["A"]), (&deep(256), &["A", "C"])]);
}

#[test]
fn as_is_found_among_the_options_in_any_order() {
    let want: &[&str] = &["Top.Mid", "Top.Mid.Leaf"];
    let options = [
        "alias Top.Mid, as: Z, warn: false",
        "alias Top.Mid, warn: false, as: Z",
        "alias Top.Mid, [as: Z, warn: false]",
        "alias Top.Mid, [warn: false, as: Z]",
        "alias(Top.Mid, as: Z)",
        "alias Top.Mid,\n  warn: false,\n  as: Z",
        "alias Top.Mid, only: [a: 1], as: Z",
    ];
    let texts: Vec<String> = options
        .iter()
        .map(|o| format!("{o}\nZ.Leaf.f()\n"))
        .collect();
    let rows: Vec<(&str, &[&str])> = texts.iter().map(|t| (t.as_str(), want)).collect();
    check(&rows);
}

#[test]
fn module_stands_for_the_enclosing_module_and_for_nothing_in_quote_and_defimpl() {
    check(&[
        (
            "defmodule Top do\n  __MODULE__.Mid.f()\n  alias __MODULE__.Mid\n  Mid.Leaf\nend\n",
            &["Top.Mid", "Top.Mid.Leaf"],
        ),
        (
            "defmodule Top do\n  alias __MODULE__.{Mid}\nend\n",
            &["Top.Mid"],
        ),
        (
            "defmodule Top do\n  quote do\n    __MODULE__.Mid.f()\n  end\n  C\nend\n",
            &["C"],
        ),
        (
            "defmodule Top do\n  quote bind_quoted: [a: 1] do\n    __MODULE__.Mid.f()\n  end\n  C\nend\n",
            &["C"],
        ),
        (
            "defmodule Top do\n  quote do\n    x\n  end\n  quote(do: y)\n  if z do\n    __MODULE__.Mid\n  end\nend\n",
            &["Top.Mid"],
        ),
        (
            "defmodule Top do\n  def f(quote) do\n    __MODULE__.Mid\n  end\n  def quote(a) do\n    __MODULE__.Mid.Leaf\n  end\nend\n",
            &["Top.Mid", "Top.Mid.Leaf"],
        ),
        // A variable named `quote` opens nothing.
        (
            "defmodule Top do\n  x = quote\n  y = 1\n  if a == quote[:b] do\n    __MODULE__.Mid\n  end\nend\n",
            &["Top.Mid"],
        ),
        (
            "defmodule Top do\n  x = fn -> quote end\n  if y do\n    __MODULE__.Mid\n  end\nend\n",
            &["Top.Mid"],
        ),
        // The protocol and the types a `defimpl` names are mentions.
        (
            "defmodule Top do\n  defimpl P, for: C do\n    __MODULE__.Mid.f()\n  end\nend\n",
            &["C", "P"],
        ),
        ("defimpl P, for: [C, A.B], do: nil\n", &["A.B", "C", "P"]),
    ]);
    let block = |line: &str| {
        format!("defmodule Top do\n  {line} do\n    __MODULE__.Mid\n  end\n  C\nend\n")
    };
    let mut texts: Vec<(String, &[&str])> = Vec::new();
    for options in [
        "@anno",
        "opts",
        "unquote(opts)",
        "[location: :keep]",
        "location: :keep",
        "(opts)",
    ] {
        texts.push((block(&format!("quote {options}")), &["C"]));
    }
    for operator in [
        "and", "or", "in", "not in", "when", "else", "after", "rescue", "catch",
    ] {
        let line = format!("if a == quote {operator} b");
        texts.push((block(&line), &["C", "Top.Mid"]));
    }
    for word in ["if", "case", "unless"] {
        texts.push((block(&format!("{word} quote")), &["C", "Top.Mid"]));
    }
    let rows: Vec<(&str, &[&str])> = texts.iter().map(|(t, w)| (t.as_str(), *w)).collect();
    check(&rows);
}

#[test]
fn a_key_or_a_member_and_a_one_line_module_open_and_close_no_block() {
    check(&[
        (
            "def f(r) do\n  alias Top.Mid\n  r.end\n  Mid.Leaf\nend\n",
            &["Top.Mid", "Top.Mid.Leaf"],
        ),
        (
            "def f(r) do\n  alias Top.Mid\n  r.do\n  r.fn\n  [end: 1, do: 2, fn: 3]\nend\nMid.Leaf\n",
            &["Top.Mid"],
        ),
        (
            "defmodule Top do\n  defmodule E, do: nil\n  def f do\n    __MODULE__.Mid\n  end\nend\n",
            &["Top.Mid"],
        ),
        (
            "defmodule Top do\n  defmodule(E, do: nil)\n  if x do\n    __MODULE__.Mid\n  end\nend\n",
            &["Top.Mid"],
        ),
    ]);
}

/// `alias`, `quote` and the like that are a variable, or the name of an attribute or a function.
#[test]
fn a_form_word_that_is_a_name_opens_no_form() {
    check(&[
        // Code of a `#{…}` does not run on into what follows it.
        ("x = \"#{alias}#{A.C}\"\nC.f(x)\n", &["A.C", "C"]),
        (
            "defmodule Top do\n  if x == \"#{quote}\" do\n    __MODULE__.Mid.f()\n  end\nend\n",
            &["Top.Mid"],
        ),
        // Without parentheses a directive's module is on its own line.
        ("x = alias\nTop.Mid\nMid.Leaf\n", &["Top.Mid"]),
        (
            "alias(\n  Top.Mid\n)\nMid.Leaf\n",
            &["Top.Mid", "Top.Mid.Leaf"],
        ),
        (
            "x = spec\nalias Top.Mid\nMid.Leaf\n",
            &["Top.Mid", "Top.Mid.Leaf"],
        ),
    ]);
    // The name of an attribute or a function: its arguments are plain mentions.
    let mut texts = Vec::new();
    for before in [
        "@",
        "def ",
        "defp ",
        "defmacro ",
        "defmacrop ",
        "defdelegate ",
        "@spec ",
        "@callback ",
        "@macrocallback ",
        "@type ",
        "@typep ",
        "@opaque ",
        "defguard ",
        "defguardp ",
    ] {
        texts.push(format!("{before}alias(Top.Mid, x)\nMid.Leaf\n"));
    }
    texts.push("def require(Top.Mid, as: Mid)\nMid.Leaf\n".into());
    // One that opened a block would leave the next `do` with no `__MODULE__`.
    for line in [
        "@spec quote(binary) :: binary",
        "@type quote(a) :: a",
        "def quote(a), do: 1",
        "defdelegate quote(x), to: y",
        "def defmodule(a), do: 1",
        "def defprotocol(a), do: 1",
        "def defimpl(a), do: 1",
    ] {
        texts.push(format!(
            "defmodule Top do\n  {line}\n  if z do\n    __MODULE__.Mid\n  end\nend\n"
        ));
    }
    let rows: Vec<(&str, &[&str])> = texts
        .iter()
        .map(|t| (t.as_str(), &["Top.Mid"][..]))
        .collect();
    check(&rows);
}

/// Each row: what `b/lib/lib.ex` declares, the name `MAIN` writes, and whether they pair.
#[test]
fn the_index_holds_what_defmodule_and_defprotocol_declare() {
    // A name of 255 characters, Elixir's limit, and one past it: whole, nested in `M`, and in a group of `M`.
    let top = |name: &str| format!("defmodule {name} do\nend\n");
    let [at, past] = [255, 256].map(|n| "É".repeat(n));
    let [in_at, in_past] = [253, 254].map(|n| "A".repeat(n));
    let nested = |name: &str| format!("defmodule M do\n  {}end\n", top(name));
    let [m_at, m_past] = [&in_at, &in_past].map(|n| format!("M.{n}"));
    let [group_at, group_past] = [&in_at, &in_past].map(|n| format!("alias M.{{{n}}}"));
    let below_past = format!(
        "defmodule M do\n  defmodule {in_past} do\n    {}  end\nend\n",
        top("Elixir.Q")
    );
    let rows = [
        (&*top(&at), &*at, true),
        (&top(&past), &past, false),
        (&nested(&in_at), &m_at, true),
        (&nested(&in_past), &m_past, false),
        (&nested(&in_at), &group_at, true),
        (&nested(&in_past), &group_past, false),
        // A module past the limit is none, so what is nested in it is not declared.
        (&below_past, "Q", false),
        ("defprotocol Q do\nend\n", "Q", true),
        ("defmodule Q, do: nil\n", "Q", true),
        ("defmodule(Q) do\nend\n", "Q", true),
        (
            "defmodule M do\n  defmodule Q do\n  end\nend\n",
            "M.Q",
            true,
        ),
        ("defmodule M do\n  defmodule Q do\n  end\nend\n", "Q", false),
        (
            "defmodule M do\n  defmodule Elixir.Q do\n  end\nend\n",
            "Q",
            true,
        ),
        (
            "defmodule M do\n  defmodule Elixir.Q do\n  end\nend\n",
            "M.Q",
            false,
        ),
        ("alias X.B\ndefmodule B.Q do\nend\n", "X.B.Q", true),
        ("alias X.B\ndefmodule B.Q do\nend\n", "B.Q", false),
        (
            "defmodule M do\n  quote do\n    defmodule Q do\n    end\n  end\nend\n",
            "Q",
            false,
        ),
        (
            "defmodule M do\n  quote do\n    defmodule Q do\n    end\n  end\nend\n",
            "M.Q",
            false,
        ),
        (
            "defmodule unquote(name) do\n  defmodule Q do\n  end\nend\n",
            "Q",
            false,
        ),
        ("defmodule M.unquote(name) do\nend\n", "M", false),
        (
            "defimpl P, for: T do\n  defmodule Q do\n  end\nend\n",
            "Q",
            false,
        ),
        ("defimpl P, for: T do\nend\n", "P", false),
        // One file declaring a name twice counts once.
        ("defmodule Q do\nend\ndefmodule Q do\nend\n", "Q", true),
    ];
    let wrong: Vec<String> = rows
        .iter()
        .filter(|(declares, name, pair)| {
            let found = elixir_pairs(&[(MAIN, name), ("b/lib/lib.ex", declares)]);
            let want: &[String] = &[format!("{MAIN}>b/lib/lib.ex")];
            found != want[..usize::from(*pair)]
        })
        .map(|(declares, name, pair)| format!("{declares:?} {name}: want pair {pair}"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_mention_of_a_module_the_file_declares_gives_nothing() {
    let found = elixir_pairs(&[
        (MAIN, "defmodule Q do\n  Q.f()\n  C\nend\n"),
        ("b/lib/q.ex", "defmodule Q do\nend\n"),
        ("b/lib/c.ex", "defmodule C do\nend\n"),
    ]);
    assert_eq!(found, [format!("{MAIN}>b/lib/c.ex")]);
    // Also when another file declares the name too: it is not Unsure.
    let (_dir, root) = repo(
        &map(&[("b", &["**"])], &[]),
        &[
            (MAIN, "defmodule Q do\n  Q.f()\nend\n"),
            ("b/lib/q.ex", "defmodule Q do\nend\n"),
        ],
    );
    assert_eq!(report(&root).unsure, []);
}

#[test]
fn a_name_declared_twice_is_unsure_with_every_declarer() {
    let parts: &[(&str, &[&str])] = &[("a", &["a/"]), ("b", &["b/"])];
    let (_dir, root) = repo(
        &map(parts, &[("a", "b")]),
        &[
            (MAIN, "Q.f()\n"),
            ("b/lib/one.ex", "defmodule Q do\nend\n"),
            ("b/lib/two.ex", "defmodule Q do\nend\n"),
        ],
    );
    assert_eq!(pairs(&report(&root)), Vec::<String>::new());
    assert_unsure_file_listed_and_link_unproven(&root, MAIN);
    assert_eq!(
        imports_json(&root)["unsure"],
        json!([{
            "file": MAIN,
            "name": "Q",
            "reason": "declared twice",
            "candidates": ["b/lib/one.ex", "b/lib/two.ex"],
        }])
    );
}

#[test]
fn exs_files_test_folders_and_files_it_cannot_lex_are_skipped() {
    // (the naming file, whether it is read)
    let naming = [
        (MAIN, true),
        ("a/lib/app/test/x.ex", true),
        ("a/x_test.ex", true),
        ("a/x.exs", false),
        ("a/test/support/x.ex", false),
        ("a/apps/w/test/support/x.ex", false),
        ("a/x_test.exs", false),
    ];
    for (file, read) in naming {
        let found = elixir_pairs(&[(file, "C\n"), ("b/lib/c.ex", "defmodule C do\nend\n")]);
        assert_eq!(found.len(), usize::from(read), "{file}: {found:?}");
    }
    // A skipped file declares nothing, so it doubles no name.
    let declares = "defmodule C do\nend\n";
    let found = elixir_pairs(&[
        (MAIN, "C\n"),
        ("b/lib/c.ex", declares),
        ("b/test/support/c.ex", declares),
        ("b/priv/c.exs", declares),
        ("b/lib/broken.ex", "defmodule C do\n  \"never closed\n"),
    ]);
    assert_eq!(found, [format!("{MAIN}>b/lib/c.ex")]);
    // (what follows a mention, whether the file is read)
    let nested = |open: &str, close: &str, depth: usize| {
        format!("{}{}", open.repeat(depth), close.repeat(depth))
    };
    let mut rows: Vec<(String, bool)> = ["\"", "'", "\"\"\"\n", "~r/", "~S\"\"\"\n", "\"#{", ":\""]
        .map(|unclosed| (format!("{unclosed}a"), false))
        .to_vec();
    for (open, close) in [
        ("\"#{", "}\""),
        ("fn -> ", "end "),
        ("defmodule A do ", "end "),
    ] {
        for (depth, read) in [(256, true), (257, false), (20_000, false)] {
            rows.push((nested(open, close, depth), read));
        }
    }
    let wrong: Vec<String> = rows
        .iter()
        .filter(|(text, read)| {
            let main = format!("C\n{text}\n");
            let found = elixir_pairs(&[(MAIN, &main), ("b/lib/c.ex", declares)]);
            found.len() != usize::from(*read)
        })
        .map(|(text, read)| {
            let start: String = text.chars().take(20).collect();
            format!("{start:?}, {} bytes: want read {read}", text.len())
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // A part whose only file cannot be lexed is not read, so its link is unproven, not dead.
    for text in ["\"never closed\n", &nested("fn -> ", "end ", 257)] {
        let (_dir, root) = repo(
            &map(&[("a", &["a/"]), ("b", &["b/"])], &[("a", "b")]),
            &[(MAIN, text), ("b/lib/c.ex", declares)],
        );
        let report = report(&root);
        assert_eq!(report.problems, Vec::<String>::new());
        assert_eq!(report.counts.links.unproven, 1);
    }
}

#[test]
fn each_mention_is_a_site_at_the_line_where_its_name_starts() {
    let (_dir, root) = repo(
        &map(&[("a", &["a/"]), ("b", &["b/"])], &[("a", "b")]),
        &[
            (
                MAIN,
                "alias A.{\n  B,\n  C\n}\n\nx = \"\"\"\n  #{B.f()}\n  \"\"\"\nA.\n  B\n",
            ),
            ("b/lib/b.ex", "defmodule A.B do\nend\n"),
            ("b/lib/c.ex", "defmodule A.C do\nend\n"),
        ],
    );
    assert_eq!(
        sites(&root, &[]),
        [
            format!("{MAIN}>b/lib/b.ex {MAIN}:2"),
            format!("{MAIN}>b/lib/b.ex {MAIN}:7"),
            format!("{MAIN}>b/lib/b.ex {MAIN}:9"),
            format!("{MAIN}>b/lib/c.ex {MAIN}:3"),
        ]
    );
}

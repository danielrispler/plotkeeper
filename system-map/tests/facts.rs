use std::path::Path;

use serde_json::{Value, json};
use system_map::facts::{GroupFacts, build};

use crate::common::{base, git_repo, repo};

fn facts(root: &str, map: &Value, part: &str, budget: usize) -> GroupFacts {
    build(
        Path::new(root),
        &system_map::parse(&map.to_string()).unwrap(),
        &[part.to_owned()],
        budget,
    )
    .unwrap()
}

#[test]
fn links_show_both_ends_in_the_importing_group() {
    let mut map = base();
    map["extractors"] = json!(["typescript-imports"]);
    let (_dir, root) = repo(
        &map,
        &[
            (
                "alpha/main.ts",
                "// Keep this comment\nimport { item } from '../beta/item';\nitem();\n",
            ),
            ("beta/item.ts", "export function item() {}\n"),
            ("beta/other.ts", "export const other = 0;\n"),
        ],
    );
    git_repo(&root);
    let alpha = facts(&root, &map, "alpha", 100_000);
    assert!(alpha.text.contains("## Links\n"), "{}", alpha.text);
    assert!(alpha.text.contains("alpha-beta"));
    assert!(alpha.text.contains("alpha/main.ts:2 → beta/item.ts"));
    assert!(alpha.text.contains("1 // Keep this comment"));
    assert!(
        alpha
            .text
            .contains("### beta/item.ts\n1 export function item() {}")
    );
    assert!(!alpha.text.contains("beta/other.ts"));
    assert_eq!(alpha.coverage["alpha-beta"][0].to, "beta/item.ts");

    let beta = facts(&root, &map, "beta", 100_000);
    assert!(beta.coverage.is_empty());
    assert!(!beta.text.contains("alpha/main.ts"));
}

#[test]
fn links_rank_pairs_by_names_then_imported_size_and_share_the_budget() {
    let mut map = base();
    map["extractors"] = json!(["typescript-imports"]);
    map["parts"].as_array_mut().unwrap().push(json!({
        "id": "gamma", "name": "Gamma", "caption": "Third", "purpose": "The third part.",
        "holds": [], "tier": "core", "paths": ["gamma/"]
    }));
    map["links"].as_array_mut().unwrap().push(json!({
        "id": "alpha-gamma", "from": "alpha", "to": "gamma", "kind": "import"
    }));
    let pad = "x".repeat(800);
    let best = format!(
        "import {{ One, Two }} from '../beta/z';\nimport {{ Other }} from '../gamma/other';\nOne + Two + Other;\n// {pad}"
    );
    let tied_big = format!("export const Same = 1;\n// {pad}");
    let tied_small = "export const Same = 1;\n";
    let (_dir, root) = repo(
        &map,
        &[
            ("alpha/main.ts", &best),
            (
                "beta/z.ts",
                "export const One = 1;\nexport const Two = 2;\n",
            ),
            (
                "alpha/a.ts",
                "import { Same } from '../beta/a';\nimport { Other } from '../gamma/alternate';",
            ),
            ("gamma/other.ts", "export const Other = 1;"),
            (
                "gamma/alternate.ts",
                "export const Other = 1;\n// The larger import",
            ),
            ("beta/a.ts", &tied_big),
            (
                "alpha/b.ts",
                "import { Same as alias } from '../beta/b';\nalias;",
            ),
            ("beta/b.ts", tied_small),
            ("alpha/c.ts", "import { Same } from '../beta/c';"),
            ("beta/c.ts", tied_small),
        ],
    );
    git_repo(&root);
    for (budget, beta, gamma) in [
        (
            100_000,
            vec!["beta/z.ts", "beta/b.ts", "beta/c.ts"],
            vec!["gamma/other.ts", "gamma/alternate.ts"],
        ),
        (900, vec!["beta/z.ts"], vec!["gamma/other.ts"]),
    ] {
        let got = facts(&root, &map, "alpha", budget);
        assert!(!got.fallback);
        for (id, expected) in [("alpha-beta", beta), ("alpha-gamma", gamma)] {
            assert_eq!(
                got.coverage[id]
                    .iter()
                    .map(|pair| pair.to.as_str())
                    .collect::<Vec<_>>(),
                expected,
                "{id}, budget {budget}",
            );
            assert!(got.text.contains(id));
        }
        assert!(got.text.contains("alpha/main.ts:2 → gamma/other.ts"));
        assert!(got.text.contains("alpha/main.ts:1 → beta/z.ts"));
    }
}

#[test]
fn facts_exclude_setup_and_keep_a_single_copy_of_each_file() {
    let mut map = base();
    map["extractors"] = json!(["typescript-imports"]);
    map["parts"][0]["paths"] = json!(["**"]);
    map["ignored"] = json!(["ignored/"]);
    let exclusions = [
        "CLAUDE.md",
        ".github/workflows/map-check.yml",
        "alpha/main.test.ts",
        "alpha/tests/fixture.ts",
        "alpha/package-lock.json",
        "alpha/vendor/dependency.ts",
        "alpha/generated.ts",
        "ignored/private.ts",
    ];
    let large = format!("export const Big = 1;\n// {}\n", "x".repeat(8192));
    let mut files = vec![
        (
            "alpha/main.ts",
            "import { Big } from '../beta/large';\nBig;",
        ),
        (
            "alpha/also.ts",
            "import { Big } from '../beta/large';\nBig;",
        ),
        ("beta/large.ts", large.as_str()),
    ];
    files.extend(
        exclusions
            .iter()
            .map(|&path| (path, "export const Excluded = 1;")),
    );
    let (_dir, root) = repo(&map, &files);
    git_repo(&root);
    let got = facts(&root, &map, "alpha", 100_000);
    assert!(
        got.text
            .contains("### beta/large.ts (outline)\n1 export const Big = 1;")
    );
    assert_eq!(got.text.matches("### beta/large.ts").count(), 1);
    assert!(
        got.text
            .contains("These facts show 2 files in full and 1 as outlines.")
    );
    for path in exclusions {
        assert!(!got.text.contains(path), "{path} leaked");
    }
}

#[test]
fn facts_trim_lowest_ranked_full_files_and_fall_back_when_outlines_exceed_budget() {
    let map = base();
    let padding = "x".repeat(1450);
    let quiet = format!("const quiet = 1;\n// {padding}");
    let guarded = format!("const guarded = 1;\n// {padding}\nif (!ok) throw Error();");
    let oversized = "const declarationWithAnOutline = 1;\n".repeat(5000);
    let (_dir, root) = repo(
        &map,
        &[
            ("alpha/a.ts", &quiet),
            ("alpha/z.ts", &guarded),
            ("beta/huge.ts", &oversized),
        ],
    );
    git_repo(&root);
    let alpha = facts(&root, &map, "alpha", 900);
    assert!(alpha.text.contains("### alpha/z.ts\n1 const guarded"));
    assert!(
        alpha
            .text
            .contains("### alpha/a.ts (outline)\n1 const quiet")
    );
    assert!(
        alpha
            .text
            .contains("These facts show 1 files in full and 1 as outlines.")
    );
    assert!(alpha.text.len() <= 2078);
    assert!(!alpha.fallback);

    let beta = facts(&root, &map, "beta", 200);
    assert!(beta.fallback);
    assert!(beta.text.len() <= 461);

    let mut edited = map.clone();
    edited["parts"][0]["name"] = json!("Edited");
    edited["parts"][0]["caption"] = json!("New caption");
    edited["parts"][0]["purpose"] = json!("New purpose.");
    assert_eq!(facts(&root, &edited, "alpha", 900).text, alpha.text);
}

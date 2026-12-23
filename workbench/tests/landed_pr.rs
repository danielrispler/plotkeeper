use studio_workbench::landed_pr;

#[test]
fn a_landed_commit_names_its_pr_and_title() {
    let merge = "Merge pull request #13 from a/b";
    for (subject, body, expected) in [
        (
            "Studio: a thing (#12)\n",
            "More",
            Some((12, "Studio: a thing")),
        ),
        (merge, "A title\nMore", Some((13, "A title"))),
        (merge, "", Some((13, merge))),
        ("A plain commit", "", None),
        ("Mentions (#14) mid-line", "", None),
        (r#"Revert "A change (#9)""#, "", None),
        ("Ends in a word (#x)", "", None),
    ] {
        let actual = landed_pr(subject, body);
        assert_eq!(actual, expected, "{subject}");
    }
}

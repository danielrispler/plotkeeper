use std::path::Path;
use studio_workbench::windows_path_program_in;

#[test]
fn windows_path_uses_directory_and_extension_order_and_requires_native_claude() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let search = format!(r#"first;"{}";last"#, root.join("quoted; bin").display());
    for (name, extensions, files, expected) in [
        (
            "tool",
            ".CMD;.EXE",
            &["first/tool.CMD", "first/tool.EXE"][..],
            Some("first/tool.CMD"),
        ),
        (
            "tool",
            ".EXE;.CMD",
            &["first/tool.CMD", "first/tool.EXE"],
            Some("first/tool.EXE"),
        ),
        (
            "tool",
            ".CMD;.EXE",
            &["first/tool.EXE", "last/tool.CMD"],
            Some("first/tool.EXE"),
        ),
        (
            "tool",
            ".EXE",
            &["quoted; bin/tool.EXE"],
            Some("quoted; bin/tool.EXE"),
        ),
        ("missing", ".EXE", &["first/tool.EXE"], None),
        (
            "claude",
            ".CMD;.EXE",
            &["first/claude.CMD", "last/claude.exe"],
            Some("last/claude.exe"),
        ),
        ("claude", ".CMD", &["first/claude.CMD"], None),
    ] {
        let found = windows_path_program_in(
            name,
            root,
            search.as_ref(),
            Some(extensions),
            |candidate: &Path| files.iter().any(|file| candidate == root.join(file)),
        );
        assert_eq!(
            found,
            expected.map(|file| root.join(file)),
            "{name} {extensions} {files:?}"
        );
    }
}

#[cfg(windows)]
#[test]
fn gh_leaves_executable_resolution_to_windows() {
    assert_eq!(studio_workbench::gh_path(), "gh");
}

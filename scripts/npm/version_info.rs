//! For the build scripts of `hook/` and `server/`: gives each Windows program the product name and the npm package's version, the
//! same in every one, as a code-signing service asks (#1164).

/// Only on a Windows host: the resource compiler comes with its SDK, and `check:windows` only type-checks from macOS.
pub(crate) fn embed() {
    println!("cargo:rerun-if-changed=../npm/package.json");
    if !cfg!(windows) {
        return;
    }
    let package = std::fs::read_to_string("../npm/package.json").unwrap();
    let (_, rest) = package.split_once("\"version\": \"").unwrap();
    let version = rest.split_once('"').unwrap().0;
    let number =
        (version.split('.')).fold(0, |n, part| n << 16 | part.parse::<u64>().unwrap()) << 16;
    winresource::WindowsResource::new()
        .set("ProductName", "plotkeeper")
        .set("FileDescription", "plotkeeper")
        .set(
            "LegalCopyright",
            "Copyright (c) 2026 Daniel Rispler, MIT License",
        )
        .set("ProductVersion", version)
        .set("FileVersion", version)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, number)
        .set_version_info(winresource::VersionInfo::FILEVERSION, number)
        .compile()
        .unwrap();
}

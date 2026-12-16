//! Gives the Windows hook programs their name and version.

#[path = "../scripts/npm/version_info.rs"]
mod version_info;

fn main() {
    version_info::embed();
}

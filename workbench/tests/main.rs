//! The crate's one test binary: each file beside this one is a module of it.

// Unix only: agy is not wired on native Windows, and these tests run the `sh` wrapper its plugin ships.
#[cfg(unix)]
mod agy_plugin;
mod fetch;
mod json_write;
mod path_lookup;
mod run;
// Unix only: `gh` is found through a login shell, which Windows never asks (#942).
#[cfg(unix)]
mod shell_fallback;
mod tasks;

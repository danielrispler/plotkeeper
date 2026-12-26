//! The crate's one test binary: each file beside this one is a module of it.

mod agy_plugin;
mod fetch;
mod json_write;
mod kept;
mod landed_pr;
mod path_lookup;
mod run;
// Unix only: `gh` is found through a login shell, which Windows never asks (#942).
#[cfg(unix)]
mod shell_fallback;
mod tasks;

//! The PR briefs of ready PRs (spec danielrispler/plotkeeper#334, ticket #339) and, on request alone, the stories of merged ones
//! (#1415). When a PR of a project that is "on" becomes ready the server writes its brief and stores it per PR and head; a new head
//! marks it stale, and it is rewritten when opened or once two consecutive lookups see the same head. In any other project a brief is
//! written only when a person presses for it (spec #1485). The lookups are `prs.rs`'s (Landed's triggers,
//! never a timer). A past story is stored per landed commit.
//!
//! Open and past writes share the understanding crate's claim check and retry.
//! Past writes also report each stage to the panel.

mod commands;
mod push;
mod queue;
mod stale;
#[cfg(test)]
pub(crate) mod tests;
mod view;
mod write;

pub use commands::*;
pub use push::*;
pub use queue::*;
pub use stale::*;
pub use view::*;
pub use write::*;

//! PR briefs for open PRs and, on request, past PR stories by landed commit (#1415).
//! The PR briefs of ready PRs (spec danielrispler/plotkeeper#334, ticket #339). When a PR becomes ready the server writes its
//! brief and stores it per PR and head; a new head marks it stale, and it is rewritten when opened or once two consecutive
//! lookups see the same head. The lookups are `prs.rs`'s (Landed's triggers, never a timer).
//!
//! Open and past writes share the understanding crate's claim check and retry.
//! Past writes also report each stage to the panel.

mod commands;
mod push;
mod queue;
mod stale;
#[cfg(test)]
mod tests;
mod view;
mod write;

pub use commands::*;
pub use push::*;
pub use queue::*;
pub use stale::*;
pub use view::*;
pub use write::*;

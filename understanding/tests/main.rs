//! The crate's one test binary: each file beside this one is a module of it.

mod ask;
mod brief;
mod briefs_by;
mod codex_locks;
mod common;
mod contract;
mod decisions;
mod drift;
mod fingerprint;
mod fingerprint_reference;
mod http_writer;
mod outgoing;
mod part_catch_up;
mod part_lines;
mod pr_brief;
mod pre_flight;
#[path = "../../scripts/wire/samples.rs"]
mod samples;
mod saved_state;
mod senders;
mod store;
mod stored_fixtures;
mod turn_trees;
mod turn_writing;
mod wire;
mod writer;

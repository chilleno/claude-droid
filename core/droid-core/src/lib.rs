//! The core of Droid Ears and the droid server: every decision and all state that is not a
//! macOS object. The Swift shell reports what happened and carries out what the core asks.
//! See docs/rebuild/REBUILD-BOUNDARY.md.

pub mod droid;
pub mod ffi;
pub mod remote;

uniffi::setup_scaffolding!();

#[cfg(test)]
mod tests {
    #[test]
    fn version_names_the_core() {
        assert!(super::ffi::core_version().starts_with("droid-core "));
    }
}

// Claude's questions, permissions and notices are a crate of their own (`relay-core`).
// Named here as before, until what uses them names that crate itself (docs/SPLIT-PLAN.md).
pub use relay_core::{asks, hooks, notices, prompts, relay, session, sessions, settings, typing};
// Dictation and the update check likewise (`ears-core`, `update-check`).
pub use ears_core::{cut, history, text};
pub mod ears { pub use ears_core::machine; }
pub use update_check as updates;

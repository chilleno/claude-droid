//! The core of Droid Ears and the droid server: every decision and all state that is not a
//! macOS object. The Swift shell reports what happened and carries out what the core asks.
//! See docs/rebuild/REBUILD-BOUNDARY.md.

pub mod asks;
pub mod cut;
pub mod droid;
pub mod ears;
pub mod ffi;
pub mod history;
pub mod hooks;
pub mod notices;
pub mod prompts;
pub mod session;
pub mod sessions;
pub mod remote;
pub mod relay;
pub mod settings;
pub mod text;
pub mod typing;
pub mod updates;

uniffi::setup_scaffolding!();

#[cfg(test)]
mod tests {
    #[test]
    fn version_names_the_core() {
        assert!(super::ffi::core_version().starts_with("droid-core "));
    }
}

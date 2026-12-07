//! The core of Droid Ears and the droid server: every decision and all state that is not a
//! macOS object. The Swift shell reports what happened and carries out what the core asks.
//! See docs/rebuild/REBUILD-BOUNDARY.md.

pub mod droid;
pub mod ffi;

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
// Likewise the network: pairing (`pair-net`), computer to computer (`relay-net`), phones
// (`phone-link`).
pub mod remote {
    pub use pair_net::{channel, keys, receiver, PORT};
    pub use phone_link::{device, devices};
    pub use relay_net::forwarder;
    pub mod sender { pub use pair_net::caller::*; pub use relay_net::sender::*; }
    pub mod wire { pub use phone_link::wire::*; }
    /// Everyone a paired machine may call for on the Mac that answers.
    pub fn guests() -> Vec<std::sync::Arc<dyn pair_net::receiver::Guest>> {
        vec![std::sync::Arc::new(relay_net::guest::Computers), std::sync::Arc::new(phone_link::devices::Phones)]
    }
}
// Dictation and the update check likewise (`ears-core`, `update-check`).
pub use ears_core::{cut, history, text};
pub mod ears { pub use ears_core::machine; }
pub use update_check as updates;

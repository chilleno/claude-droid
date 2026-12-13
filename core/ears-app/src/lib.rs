//! Droid Ears, the Mac's app, as far as it is Rust: everything it uses, in one library.
//!
//! Each subject is a crate of its own with its own bindings (`relay-kit`, `pair-kit`,
//! `phone-kit`, `ears-kit`, `droid-kit`, `forward-kit`). This crate adds only what belongs
//! to none of them: the places where two subjects are joined (`compose`, and `push`: the
//! Mac's notices as notifications on phones; `home`: the home session, which the ears, the
//! phones and the sessions share; `phone_words`: what a phone hears, made into words as the
//! Mac's own dictation makes them; `voice`: the Mac's voice on the phones, made by the
//! app), and the update check.

mod compose;
mod home;
mod phone_words;
mod push;
mod updates;
mod voice;

pub use compose::*;
pub use home::*;
pub use phone_words::*;
pub use push::*;
pub use updates::*;
pub use voice::*;

/// Name and version of the core, for the log line the app writes at start.
#[uniffi::export]
pub fn core_version() -> String {
    format!("ears-app {}", env!("CARGO_PKG_VERSION"))
}

uniffi::setup_scaffolding!();

// What the crates this app is made of offer to Swift is part of this library.
droid_kit::uniffi_reexport_scaffolding!();
ears_kit::uniffi_reexport_scaffolding!();
forward_kit::uniffi_reexport_scaffolding!();
pair_kit::uniffi_reexport_scaffolding!();
phone_kit::uniffi_reexport_scaffolding!();
relay_kit::uniffi_reexport_scaffolding!();

#[cfg(test)]
mod tests {
    #[test]
    fn version_names_the_app() {
        assert!(super::core_version().starts_with("ears-app "));
    }
}

//! Droid Eyes, the phone app, as far as it is Rust: everything it uses, in one library.
//!
//! A phone is a screen, a voice, ears and eyes for the Mac it is paired with: its side of
//! the connection (`phone-kit`), pairing (`pair-kit`), and Claude's questions in the form
//! it shows them (`relay-kit`). That is all. The droid, Bluetooth and dictation are not in
//! this library; `cargo tree -p eyes-app` names none of them, and a check keeps it so.

/// Name and version of the core, for a log line.
#[uniffi::export]
pub fn core_version() -> String {
    format!("eyes-app {}", env!("CARGO_PKG_VERSION"))
}

uniffi::setup_scaffolding!();

pair_kit::uniffi_reexport_scaffolding!();
phone_kit::uniffi_reexport_scaffolding!();
relay_kit::uniffi_reexport_scaffolding!();

#[cfg(test)]
mod tests {
    #[test]
    fn version_names_the_app() {
        assert!(super::core_version().starts_with("eyes-app "));
    }
}

//! Droid Link, as far as it is Rust: everything it uses, in one library.
//!
//! Droid Link runs on a computer where Claude runs but nobody sits. It hands that
//! computer's questions, permissions and notices to the Mac where the user answers. It is
//! made of three things: Claude's questions as an app sees them (`relay-kit`), pairing
//! (`pair-kit`), and handing on (`forward-kit`).
//!
//! The droid, Bluetooth, dictation and phones are not in this library; `cargo tree -p
//! link-app` names none of them, and a check keeps it so.

/// Name and version of the core, for a log line.
#[uniffi::export]
pub fn core_version() -> String {
    format!("link-app {}", env!("CARGO_PKG_VERSION"))
}

uniffi::setup_scaffolding!();

forward_kit::uniffi_reexport_scaffolding!();
pair_kit::uniffi_reexport_scaffolding!();
relay_kit::uniffi_reexport_scaffolding!();

#[cfg(test)]
mod tests {
    #[test]
    fn version_names_the_app() {
        assert!(super::core_version().starts_with("link-app "));
    }
}

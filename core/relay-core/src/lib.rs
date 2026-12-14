//! Claude's questions, permissions and notices, between Claude Code and an app.
//!
//! Claude Code can run a command when something happens (a hook); it cannot talk to an
//! app. This crate is what such a command and the app share: the question left in a folder
//! and its answer (`asks`), the session it came from (`session`, `sessions`), a notice and
//! the places it goes (`notices`), what a hook decides (`hooks`), and the home session's own terminal (`terminal`).
//!
//! It knows nothing of the droid, of dictation, or of the network: those are other crates,
//! and none of them is needed to use this one.

pub mod asks;
pub mod attention;
pub mod home;
pub mod lenses;
pub mod hooks;
pub mod notices;
pub mod overview;
pub mod owed;
pub mod prompts;
pub mod relay;
pub mod reports;
pub mod reminders;
pub mod session;
pub mod sessions;
pub mod starting;
pub mod settings;
pub mod terminal;
pub mod typing;

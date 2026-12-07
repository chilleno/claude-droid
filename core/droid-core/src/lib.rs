//! The droid: its protocol, the engine that decides what is sent to it, macros and their
//! timeline, its sounds, the service that holds the Bluetooth link and serves the HTTP API,
//! and following a person.
//!
//! Nothing of Claude's questions, of dictation, of phones or of the network between
//! computers. What says where the person to follow is, is handed in (`follow::PersonSource`).

pub mod engine;
pub mod follow;
pub mod macros;
pub mod protocol;
pub mod service;
pub mod sounds;
pub mod timeline;

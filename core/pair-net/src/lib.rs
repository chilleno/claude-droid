//! Two machines on the home network that trust each other: paired once with a six-digit
//! code; after that every connection is encrypted and both ends prove who they are (the
//! Noise protocol). Nothing is accepted from a machine that was not paired, and nothing is
//! sent in the clear.
//!
//! That is all this crate does. What two machines then say to each other — Claude's
//! questions, a phone's pictures — belongs to the crates that use it; no message of theirs
//! is known here.
//!
//! - `keys`: this machine's key, the paired machines, the pairing code.
//! - `frame`: how bytes are put on a connection, and the greeting.
//! - `channel`: the encrypted connection, for pairing and for talking.
//! - `caller`: the side that calls.
//! - `receiver`: the side that listens, and hands each caller to a `Guest`.

pub mod caller;
pub mod channel;
pub mod frame;
pub mod keys;
pub mod receiver;

/// The port a receiver listens on.
pub const PORT: u16 = 8378;

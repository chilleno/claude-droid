//! Questions and notices from other computers on the home network.
//!
//! A Claude Code session on one computer can hand its questions, permissions and notices to
//! Droid Ears on another Mac, where they are shown and answered as if they were local. The
//! two computers are paired once with a six-digit code; after that every connection is
//! encrypted and both ends prove who they are (the Noise protocol). Answering a permission
//! runs commands on the asking computer, so nothing is accepted from a computer that was not
//! paired, and nothing is sent in the clear.
//!
//! - `wire`: the messages, and how they are framed on a connection.
//! - `keys`: this computer's key, the paired computers, the pairing code.
//! - `channel`: the encrypted connection, for pairing and for talking.
//! - `devices`, `device`: phones that are a screen, a speaker, a microphone and a camera for
//!   this Mac: the Mac's side and the phone's.

pub mod channel;
pub mod device;
pub mod devices;
pub mod forwarder;
pub mod keys;
pub mod receiver;
pub mod sender;
pub mod wire;

/// The port Droid Ears listens on for other computers.
pub const PORT: u16 = 8378;

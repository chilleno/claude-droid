//! Claude's questions, permissions, notices and sessions from one computer to another: a
//! computer running Claude hands them to the Mac where the user answers, over the
//! connection of `pair-net`. Answering a permission runs commands on the asking computer,
//! so nothing is taken from a computer that was not paired.
//!
//! - `wire`: what the two computers say.
//! - `sender`: the asking computer's side, one call at a time.
//! - `forwarder`: the asking computer's side as a whole (what Droid Link runs).
//! - `guest`: the answering Mac's side, a `Guest` of the receiver.
//!
//! Nothing of the droid, of dictation, or of phones.

pub mod forwarder;
pub mod guest;
pub mod sender;
pub mod wire;

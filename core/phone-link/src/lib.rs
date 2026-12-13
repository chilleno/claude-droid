//! A phone as a screen, a voice, ears and eyes for a Mac, over the connection of
//! `pair-net`: Claude's questions shown and answered on it, text and speech, one photo when
//! asked, what is said to it after its name, and where the person it watches is.
//!
//! - `wire`: what the Mac and the phone say.
//! - `devices`: the Mac's side, a `Guest` of the receiver.
//! - `device`: the phone's side.
//! - `voice`: the voice answers are read in, made on the Mac when it can be.
//!
//! Nothing of the droid: a phone may say where a person is, and what goes after that
//! person is not known here. Nothing of dictation, nothing of other computers.

pub mod device;
pub mod devices;
pub mod voice;
pub mod wire;

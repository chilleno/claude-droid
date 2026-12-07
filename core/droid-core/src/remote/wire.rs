//! What two computers say to each other, and how a message is put on a connection: a
//! length (four bytes, big-endian) followed by that many bytes. Inside the encrypted
//! channel each message is JSON.

use crate::asks::{Ask, Reply};
use crate::hooks::MacQueued;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

/// The largest frame: the largest message the Noise protocol carries.
pub const MAX_FRAME: usize = 65535;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Message {
    /// First on every connection: which computer this is ("Mac mini").
    Hello { name: String },
    /// After pairing: the receiver took the code and the computer.
    Paired { name: String },
    /// A question or a permission, waiting for an answer.
    Ask { ask: Ask },
    /// The receiver shows it; from now on the asking side waits without a limit.
    Seen { id: String },
    /// What the user decided.
    Reply { id: String, reply: Reply },
    /// The question is over on the asking side (answered in the terminal, or the session
    /// went away): the receiver takes it off the screen.
    Cancel { id: String },
    /// A notice: a sound and/or the small droid at the notch.
    React { entry: MacQueued },
    /// "Still there?" — and the answer to it.
    Ping,
    Pong,
    /// The Claude Code sessions running on this computer, for the receiver's Sessions window.
    Sessions { sessions: Vec<crate::sessions::Session> },
    /// The receiver's answer to `Sessions`: whether its Sessions window is open. While it
    /// is, what was last said in each session follows.
    /// `say`: how many messages for its sessions follow (`Say`); an older receiver has none.
    Watching { on: bool, #[serde(default)] say: u32 },
    /// From the receiver, after `Watching`: a message the user wrote there for one of this
    /// computer's sessions.
    Say { id: String, session: String, text: String },
    /// What became of it: `problem` is empty when the session's channel took it.
    Said { id: String, problem: String },
    /// What was last said in one session.
    SessionLines { id: String, lines: Vec<crate::sessions::Line> },
    /// The receiver will not take this, and why ("switched off", "not paired").
    Refused { reason: String },

    // A device: a phone that is a screen, a speaker, a microphone and a camera for the Mac.
    // It keeps one connection open; after `Hello` it says `Device`, and from then on both
    // sides send as things happen.
    /// From the device: what it is and what it may be used for. First, and on every change.
    Device { state: DeviceState },
    /// To the device: text to show, for `seconds` (0: until something else is shown).
    Show { id: String, title: String, text: String, #[serde(default)] seconds: u32 },
    /// To the device: say this aloud.
    Speak { id: String, text: String },
    /// To the device: take one photo now. `camera`: "back", "wide" or "front".
    Look { id: String, #[serde(default)] camera: String },
    /// To the device: what the Mac understood of what is being said, to show meanwhile.
    Words { id: String, text: String },
    /// From the device: it showed or said it (`problem` empty), or could not, and why.
    Done { id: String, #[serde(default)] problem: String },
    /// From the device: a piece of the photo asked for with `Look` (hex), in order.
    PhotoPart { id: String, index: u32, last: bool, data: String },
    /// From the device: its name was said (`id` is new); the sound after it follows, as
    /// 16 kHz 16-bit mono (hex), until `HeardEnd`.
    Heard { id: String },
    Sound { id: String, data: String },
    HeardEnd { id: String },
    /// From the device on the droid, while following: where the person is. `bearing` in
    /// degrees (0 ahead, positive to the right), `distance` in metres (0: not known),
    /// `sure` from 0 to 1 (0: nobody seen).
    Target { bearing: f32, distance: f32, sure: f32 },
    /// From the device on the droid: where it is since it started (metres), which way it
    /// points (degrees), and how far it leans (degrees from upright).
    Pose { x: f32, y: f32, heading: f32, tilt: f32 },
    /// To the device: start or stop finding the person to follow.
    Follow { on: bool },
    /// To the device: send, or stop sending, what its camera sees while it follows, for the
    /// window on the Mac that shows it. The device's screen says so while it does.
    Watch { on: bool },
    /// From the device, while watched: one small picture (a JPEG, hex) and the box around
    /// the person it follows (x, y, width, height; 0 to 1, from the top left; empty: nobody).
    View { data: String, #[serde(default)] person: Vec<f32> },
    /// To the device: the names it answers to (the same as the Mac's), at the start and
    /// whenever they change.
    Names { names: Vec<String> },
}

/// What a device says of itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeviceState {
    /// "iPhone", "iPad", "Mac" (the pretend phone).
    #[serde(default)]
    pub model: String,
    /// 0 to 1; negative when not known.
    #[serde(default)]
    pub battery: f32,
    #[serde(default)]
    pub charging: bool,
    /// The app is in front and the screen is on: the camera can be used.
    #[serde(default)]
    pub front: bool,
    /// The switches on the device itself: off there wins over anything the Mac asks.
    #[serde(default)]
    pub camera: bool,
    #[serde(default)]
    pub microphone: bool,
    #[serde(default)]
    pub messages: bool,
    /// It is finding a person to follow right now.
    #[serde(default)]
    pub following: bool,
}

/// The largest piece of a photo or of sound in one message: as hex it is twice that, well
/// inside a frame.
pub const PIECE: usize = 24_000;

impl Message {
    pub fn to_bytes(&self) -> Vec<u8> { serde_json::to_vec(self).unwrap_or_default() }
    pub fn from_bytes(bytes: &[u8]) -> io::Result<Message> {
        serde_json::from_slice(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
}

/// Put one frame on the connection.
pub fn write_frame(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > MAX_FRAME { return Err(io::Error::new(io::ErrorKind::InvalidInput, "frame too large")) }
    out.write_all(&(bytes.len() as u32).to_be_bytes())?;
    out.write_all(bytes)?;
    out.flush()
}

/// Take one frame off the connection. A length larger than a frame can be is refused
/// before anything is read into memory.
pub fn read_frame(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut length = [0u8; 4];
    input.read_exact(&mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    if length > MAX_FRAME { return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large")) }
    let mut bytes = vec![0u8; length];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_go_through_and_oversized_ones_are_refused() {
        let mut line = Vec::new();
        write_frame(&mut line, b"hello").unwrap();
        write_frame(&mut line, b"").unwrap();
        let mut reading = &line[..];
        assert_eq!(read_frame(&mut reading).unwrap(), b"hello");
        assert_eq!(read_frame(&mut reading).unwrap(), b"");
        assert!(read_frame(&mut reading).is_err(), "nothing left");
        assert!(write_frame(&mut Vec::new(), &vec![0u8; MAX_FRAME + 1]).is_err());
        // A length that claims too much is refused without trying to read it.
        let lying = (u32::MAX).to_be_bytes();
        assert!(read_frame(&mut &lying[..]).is_err());
        // A frame cut short.
        let mut cut = Vec::new();
        write_frame(&mut cut, b"abcdef").unwrap();
        cut.truncate(7);
        assert!(read_frame(&mut &cut[..]).is_err());
    }

    #[test]
    fn messages_read_back_as_they_were() {
        let all = vec![
            Message::Hello { name: "Mac mini".into() },
            Message::Seen { id: "1-2".into() },
            Message::Reply { id: "1-2".into(), reply: Reply::Allow },
            Message::Reply { id: "3".into(), reply: Reply::Answers([("Which?".to_string(), "A, B".to_string())].into()) },
            Message::Cancel { id: "1-2".into() },
            Message::Ping, Message::Pong,
            Message::Sessions { sessions: vec![crate::sessions::Session { id: "s-1".into(), status: "idle".into(), ..Default::default() }] },
            Message::Watching { on: true, say: 2 },
            Message::Say { id: "17-0".into(), session: "s-1".into(), text: "Run the tests.".into() },
            Message::Said { id: "17-0".into(), problem: String::new() },
            Message::SessionLines { id: "s-1".into(), lines: vec![crate::sessions::Line { user: true, text: "hi".into(), at: String::new() }] },
            Message::Refused { reason: "not paired".into() },
            Message::Device { state: DeviceState { model: "iPhone".into(), battery: 0.8, charging: true, front: true, camera: true, microphone: false, messages: true, following: false } },
            Message::Show { id: "a".into(), title: "Done".into(), text: "The tests pass.".into(), seconds: 20 },
            Message::Speak { id: "b".into(), text: "The tests pass.".into() },
            Message::Look { id: "c".into(), camera: "wide".into() },
            Message::Words { id: "d".into(), text: "run the".into() },
            Message::Done { id: "a".into(), problem: String::new() },
            Message::PhotoPart { id: "c".into(), index: 0, last: true, data: "ffd8".into() },
            Message::Heard { id: "h".into() }, Message::Sound { id: "h".into(), data: "0001".into() }, Message::HeardEnd { id: "h".into() },
            Message::Target { bearing: -12.5, distance: 1.8, sure: 0.9 },
            Message::Pose { x: 1.0, y: -2.0, heading: 90.0, tilt: 3.0 },
            Message::Follow { on: true },
            Message::Names { names: vec!["claudito".into(), "clato".into()] },
            Message::Watch { on: true },
            Message::View { data: "ffd8".into(), person: vec![0.25, 0.1, 0.5, 0.8] },
        ];
        for message in all { assert_eq!(Message::from_bytes(&message.to_bytes()).unwrap(), message) }
        assert!(Message::from_bytes(b"{\"kind\":\"format_disk\"}").is_err());
        assert!(Message::from_bytes(b"not json").is_err());
        // The largest piece, as hex with everything around it, fits a frame with room to spare.
        let piece = Message::PhotoPart { id: "x".repeat(64), index: u32::MAX, last: false, data: "f".repeat(PIECE * 2) };
        assert!(piece.to_bytes().len() < MAX_FRAME - 1024);
    }
}

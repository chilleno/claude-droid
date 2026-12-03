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
}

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
        ];
        for message in all { assert_eq!(Message::from_bytes(&message.to_bytes()).unwrap(), message) }
        assert!(Message::from_bytes(b"{\"kind\":\"format_disk\"}").is_err());
        assert!(Message::from_bytes(b"not json").is_err());
    }
}

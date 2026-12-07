//! How anything is put on a connection: a length (four bytes, big-endian) followed by that
//! many bytes. And the few words two machines say before either knows what the other is
//! for: its name, "paired", "still there?".

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

/// The largest frame: the largest message the Noise protocol carries.
pub const MAX_FRAME: usize = 65535;

/// What is said while pairing and at the start of every conversation. What follows is the
/// business of whoever uses the connection, and is not known here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Greeting {
    /// First on every connection: which machine this is ("Mac mini").
    Hello { name: String },
    /// After pairing: the receiver took the code and the machine.
    Paired { name: String },
    /// The receiver will not take this, and why.
    Refused { reason: String },
    /// "Still there?" — and the answer to it.
    Ping,
    Pong,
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
    fn greetings_read_back_as_they_were_and_keep_their_words_on_the_wire() {
        for greeting in [Greeting::Hello { name: "Mac mini".into() }, Greeting::Paired { name: "Studio".into() },
                         Greeting::Refused { reason: "not paired".into() }, Greeting::Ping, Greeting::Pong] {
            let bytes = serde_json::to_vec(&greeting).unwrap();
            assert_eq!(serde_json::from_slice::<Greeting>(&bytes).unwrap(), greeting);
        }
        // The words older versions already send and expect.
        assert_eq!(serde_json::to_string(&Greeting::Hello { name: "x".into() }).unwrap(), r#"{"kind":"hello","name":"x"}"#);
        assert_eq!(serde_json::to_string(&Greeting::Ping).unwrap(), r#"{"kind":"ping"}"#);
    }
}

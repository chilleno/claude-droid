//! The encrypted connection between two machines (the Noise protocol). What is said over
//! it is not known here: a message is whatever its two ends agreed on.
//!
//! - **Pairing** (`Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s`): both sides learn each other's
//!   key, and the handshake only completes when both used the same pairing code. Someone
//!   listening learns nothing; someone pretending gets one guess at the code.
//! - **Talking** (`Noise_IK_25519_ChaChaPoly_BLAKE2s`): the sender already knows the
//!   receiver's key and proves its own; the receiver accepts only a key it paired with.
//!
//! Every message after the handshake is encrypted and authenticated; one changed or
//! replayed byte ends the connection.

use crate::frame::{read_frame, write_frame, Greeting, MAX_FRAME};
use crate::keys::{code_key, Identity};
use serde::{de::DeserializeOwned, Serialize};
use std::io::{self, Read, Write};

pub const PAIR: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
pub const TALK: &str = "Noise_IK_25519_ChaChaPoly_BLAKE2s";

fn broken(text: impl ToString) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, text.to_string()) }

/// Read opened bytes as a message of some kind.
pub fn read<M: DeserializeOwned>(plain: &[u8]) -> io::Result<M> { serde_json::from_slice(plain).map_err(broken) }

/// An encrypted connection, after the handshake.
pub struct Channel<S> {
    stream: S,
    noise: snow::TransportState,
    /// The other side's public key.
    pub their_key: Vec<u8>,
}

impl<S: Read + Write> Channel<S> {
    /// Send a message of whatever kind the two sides agreed on, as JSON.
    pub fn send<M: Serialize>(&mut self, message: &M) -> io::Result<()> {
        self.send_bytes(&serde_json::to_vec(message).map_err(broken)?)
    }

    pub fn send_bytes(&mut self, plain: &[u8]) -> io::Result<()> {
        if plain.len() > MAX_FRAME - 16 { return Err(io::Error::new(io::ErrorKind::InvalidInput, "message too large")) }
        let mut sealed = vec![0u8; MAX_FRAME];
        let length = self.noise.write_message(plain, &mut sealed).map_err(broken)?;
        write_frame(&mut self.stream, &sealed[..length])
    }

    /// The next message, opened but not yet read as any kind: for whoever must first find
    /// out whose it is.
    pub fn recv_bytes(&mut self) -> io::Result<Vec<u8>> {
        let sealed = read_frame(&mut self.stream)?;
        let mut plain = vec![0u8; MAX_FRAME];
        let length = self.noise.read_message(&sealed, &mut plain).map_err(|_| broken("a message could not be opened"))?;
        plain.truncate(length);
        Ok(plain)
    }

    pub fn recv<M: DeserializeOwned>(&mut self) -> io::Result<M> { read(&self.recv_bytes()?) }

    pub fn stream(&self) -> &S { &self.stream }
}

/// Run a handshake: the messages alternate, starting with the initiator.
fn handshake<S: Read + Write>(mut stream: S, mut state: snow::HandshakeState, initiator: bool) -> io::Result<Channel<S>> {
    let mut buffer = vec![0u8; MAX_FRAME];
    let mut writing = initiator;
    while !state.is_handshake_finished() {
        if writing {
            let length = state.write_message(&[], &mut buffer).map_err(broken)?;
            write_frame(&mut stream, &buffer[..length])?;
        } else {
            let incoming = read_frame(&mut stream)?;
            state.read_message(&incoming, &mut buffer).map_err(|_| broken("the handshake failed"))?;
        }
        writing = !writing;
    }
    let their_key = state.get_remote_static().map(<[u8]>::to_vec).ok_or_else(|| broken("no key from the other side"))?;
    Ok(Channel { stream, noise: state.into_transport_mode().map_err(broken)?, their_key })
}

fn builder(pattern: &str) -> snow::Builder<'static> {
    snow::Builder::new(pattern.parse().expect("a known pattern"))
}

/// Pair from the computer that will send (the user typed the code shown on the receiver).
/// After the handshake the receiver confirms with `Paired`: a wrong code shows up here as a
/// connection that cannot be read.
pub fn pair_as_sender<S: Read + Write>(stream: S, me: &Identity, code: &str, my_name: &str) -> io::Result<(Channel<S>, String)> {
    let key = code_key(code);
    let state = builder(PAIR).local_private_key(&me.private).psk(3, &key).build_initiator().map_err(broken)?;
    let mut channel = handshake(stream, state, true)?;
    channel.send(&Greeting::Hello { name: my_name.to_string() })?;
    match channel.recv::<Greeting>() {
        Ok(Greeting::Paired { name }) => Ok((channel, name)),
        Ok(Greeting::Refused { reason }) => Err(broken(reason)),
        Ok(_) => Err(broken("an unexpected answer")),
        Err(_) => Err(broken("the code was not right, or it is no longer valid")),
    }
}

/// Pair on the receiving computer, which showed the code. Answers the other side's key and name.
pub fn pair_as_receiver<S: Read + Write>(stream: S, me: &Identity, code: &str, my_name: &str) -> io::Result<(Channel<S>, String)> {
    let key = code_key(code);
    let state = builder(PAIR).local_private_key(&me.private).psk(3, &key).build_responder().map_err(broken)?;
    let mut channel = handshake(stream, state, false).map_err(|_| broken("the code was not right"))?;
    let name = match channel.recv::<Greeting>()? { Greeting::Hello { name } => name, _ => return Err(broken("no name")) };
    channel.send(&Greeting::Paired { name: my_name.to_string() })?;
    Ok((channel, name))
}

/// Open a conversation with a paired receiver whose key is known.
pub fn talk_as_sender<S: Read + Write>(stream: S, me: &Identity, their_key: &[u8]) -> io::Result<Channel<S>> {
    let state = builder(TALK).local_private_key(&me.private).remote_public_key(their_key).build_initiator().map_err(broken)?;
    let channel = handshake(stream, state, true)?;
    if channel.their_key != their_key { return Err(broken("the other side is not the paired computer")) }
    Ok(channel)
}

/// Take a conversation on the receiver. `paired` says whether a key belongs to a paired
/// computer; any other is turned away before a single message is read.
pub fn talk_as_receiver<S: Read + Write>(stream: S, me: &Identity, paired: impl Fn(&[u8]) -> bool) -> io::Result<Channel<S>> {
    let state = builder(TALK).local_private_key(&me.private).build_responder().map_err(broken)?;
    // The initiator's key is known after the first message; the handshake is finished by
    // hand so that an unknown key gets no answer at all.
    let mut stream = stream;
    let mut state = state;
    let mut buffer = vec![0u8; MAX_FRAME];
    let first = read_frame(&mut stream)?;
    state.read_message(&first, &mut buffer).map_err(|_| broken("the handshake failed"))?;
    let their_key = state.get_remote_static().map(<[u8]>::to_vec).ok_or_else(|| broken("no key from the other side"))?;
    if !paired(&their_key) { return Err(broken("this computer is not paired")) }
    let length = state.write_message(&[], &mut buffer).map_err(broken)?;
    write_frame(&mut stream, &buffer[..length])?;
    Ok(Channel { stream, noise: state.into_transport_mode().map_err(broken)?, their_key })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::thread;
    use std::time::Duration;

    /// A connected pair of local sockets.
    fn wire() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let near = TcpStream::connect(address).unwrap();
        let (far, _) = listener.accept().unwrap();
        for s in [&near, &far] { s.set_read_timeout(Some(Duration::from_secs(5))).unwrap() }
        (near, far)
    }

    #[test]
    fn pairing_with_the_right_code_tells_each_side_the_others_key_and_name() {
        let (sender_end, receiver_end) = wire();
        let (mac, mini) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let mini2 = mini.clone();
        let receiver = thread::spawn(move || {
            let (channel, name) = pair_as_receiver(receiver_end, &mini2, "482 913", "Mac mini").unwrap();
            (channel.their_key.clone(), name)
        });
        let (channel, name) = pair_as_sender(sender_end, &mac, "482913", "MacBook").unwrap();
        let (seen_key, seen_name) = receiver.join().unwrap();
        assert_eq!((channel.their_key, name.as_str()), (mini.public.clone(), "Mac mini"));
        assert_eq!((seen_key, seen_name.as_str()), (mac.public.clone(), "MacBook"));
    }

    #[test]
    fn pairing_with_a_wrong_code_fails_on_both_sides() {
        let (sender_end, receiver_end) = wire();
        let (mac, mini) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let receiver = thread::spawn(move || pair_as_receiver(receiver_end, &mini, "111111", "Mac mini").is_err());
        let sender = pair_as_sender(sender_end, &mac, "111112", "MacBook");
        assert!(sender.is_err(), "the sender must not think it is paired");
        assert!(receiver.join().unwrap(), "the receiver must not take the computer");
    }

    #[test]
    fn a_paired_computer_talks_and_an_unknown_one_is_turned_away() {
        let (mac, mini, stranger) = (Identity::generate().unwrap(), Identity::generate().unwrap(), Identity::generate().unwrap());
        // Paired: messages go both ways.
        let (sender_end, receiver_end) = wire();
        let (mini2, mac_key) = (mini.clone(), mac.public.clone());
        let receiver = thread::spawn(move || {
            let mut channel = talk_as_receiver(receiver_end, &mini2, |key| key == mac_key.as_slice()).unwrap();
            let got: Greeting = channel.recv().unwrap();
            channel.send(&Greeting::Paired { name: "a1".into() }).unwrap();
            got
        });
        let mut channel = talk_as_sender(sender_end, &mac, &mini.public).unwrap();
        channel.send(&Greeting::Hello { name: "a1".into() }).unwrap();
        assert_eq!(channel.recv::<Greeting>().unwrap(), Greeting::Paired { name: "a1".into() });
        assert_eq!(receiver.join().unwrap(), Greeting::Hello { name: "a1".into() });

        // Not paired: turned away, and the stranger gets nothing.
        let (sender_end, receiver_end) = wire();
        let (mini3, mac_key) = (mini.clone(), mac.public.clone());
        let receiver = thread::spawn(move || talk_as_receiver(receiver_end, &mini3, |key| key == mac_key.as_slice()).is_err());
        assert!(talk_as_sender(sender_end, &stranger, &mini.public).is_err());
        assert!(receiver.join().unwrap());

        // Talking to a computer that is not the one paired with: refused by the sender.
        let (sender_end, receiver_end) = wire();
        let impostor = Identity::generate().unwrap();
        thread::spawn(move || { let _ = talk_as_receiver(receiver_end, &impostor, |_| true); });
        assert!(talk_as_sender(sender_end, &mac, &mini.public).is_err());
    }

    #[test]
    fn a_changed_byte_ends_the_conversation() {
        let (mac, mini) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let mini_key = mini.public.clone();
        // Sender ↔ relay ↔ receiver. The relay passes everything on, but flips one bit of the
        // third frame the sender sends: the first message after the handshake.
        let (sender_end, relay_near) = wire();
        let (relay_far, receiver_end) = wire();
        let (mut from_sender, mut to_sender) = (relay_near.try_clone().unwrap(), relay_near);
        let (mut to_receiver, mut from_receiver) = (relay_far.try_clone().unwrap(), relay_far);
        thread::spawn(move || {
            let mut count = 0;
            while let Ok(mut frame) = read_frame(&mut from_sender) {
                count += 1;
                if count == 2 { let last = frame.len() - 1; frame[last] ^= 1 }
                if write_frame(&mut to_receiver, &frame).is_err() { break }
            }
        });
        thread::spawn(move || {
            while let Ok(frame) = read_frame(&mut from_receiver) { if write_frame(&mut to_sender, &frame).is_err() { break } }
        });
        let mac_key = mac.public.clone();
        let receiver = thread::spawn(move || {
            let mut channel = talk_as_receiver(receiver_end, &mini, |key| key == mac_key.as_slice()).unwrap();
            channel.recv::<Greeting>().is_err()
        });
        let mut channel = talk_as_sender(sender_end, &mac, &mini_key).unwrap();
        channel.send(&Greeting::Ping).unwrap();
        assert!(receiver.join().unwrap(), "the changed message must not be accepted");
    }
}

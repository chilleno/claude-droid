//! The receiving Mac's side for other computers: puts their questions where the app shows
//! local ones (the asks folder), sends the answers back, passes their notices to the app's
//! queue, and keeps what they tell of their sessions.
//!
//! One connection per question, held open until it is answered: when the asking computer
//! goes away (the session ended, the network dropped) the question is taken off the screen.

use crate::wire::Message;
use pair_net::channel::{read, Channel};
use pair_net::keys::hex;
use pair_net::receiver::{Caller, Guest};
use relay_core::asks;
use relay_core::settings::Settings;
use std::io;
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// Computers running Claude that hand their questions, notices and sessions to this Mac.
pub struct Computers;

impl Guest for Computers {
    fn wants(&self, first: &[u8]) -> bool {
        matches!(read::<Message>(first), Ok(Message::Ask { .. } | Message::React { .. } | Message::Sessions { .. }))
    }

    fn serve(&self, first: &[u8], mut channel: Channel<TcpStream>, caller: &Caller) -> io::Result<()> {
        let (home, peer, computer) = (caller.home, caller.peer, caller.name.to_string());
        let receiving = || Settings::new(home.join("config")).get_or("remote_receive", "off") == "on";
        match read::<Message>(first)? {
            Message::Ask { mut ask } => {
                if !peer.asks {
                    return channel.send(&Message::Refused { reason: "questions from this computer are switched off".into() });
                }
                if !receiving() {
                    return channel.send(&Message::Refused { reason: "receiving from other computers is switched off".into() });
                }
                ask.remote = true;
                ask.session.computer = computer;
                ask.at = now();
                wait_for_answer(channel, &home.join("asks"), ask)
            }
            Message::React { mut entry } => {
                if !peer.notices { return Ok(()) }
                // Stamped with this Mac's clock: the two computers' clocks may differ.
                entry.at = now();
                entry.session.computer = computer;
                queue_notice(home, &entry)
            }
            Message::Sessions { sessions } => {
                if !receiving() {
                    return channel.send(&Message::Refused { reason: "receiving from other computers is switched off".into() });
                }
                // Its sessions, for the Sessions window; and, while that window is open, what
                // was last said in each. This is also when the messages the user wrote here for
                // its sessions are handed over; it says what became of each.
                let key = hex(&channel.their_key);
                relay_core::sessions::store_report(home, &key, &computer, sessions, now())?;
                let on = relay_core::sessions::watched(home);
                let waiting = relay_core::sessions::pending_say(home, &key);
                channel.send(&Message::Watching { on, say: waiting.len() as u32 })?;
                for say in &waiting {
                    channel.send(&Message::Say { id: say.id.clone(), session: say.session.clone(), text: say.text.clone() })?;
                }
                while on || !waiting.is_empty() {
                    match channel.recv::<Message>() {
                        Ok(Message::SessionLines { id, lines }) => { let _ = relay_core::sessions::store_lines(home, &key, &id, &lines); }
                        Ok(Message::Said { id, problem }) => relay_core::sessions::say_answered(home, &key, &id, &problem),
                        _ => break,
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

/// Put the question where the app looks, tell the asking computer when it is on the
/// screen, and send back what the user decides. The question goes away when the connection
/// does.
fn wait_for_answer(mut channel: Channel<TcpStream>, dir: &Path, ask: asks::Ask) -> io::Result<()> {
    let id = ask.id.clone();
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || id.is_empty() || id.len() > 64 {
        return channel.send(&Message::Refused { reason: "a bad id".into() });
    }
    asks::post(dir, &ask)?;
    let outcome = (|| -> io::Result<()> {
        let mut told_seen = false;
        loop {
            if !told_seen && asks::seen(dir, &id) {
                channel.send(&Message::Seen { id: id.clone() })?;
                told_seen = true;
            }
            if let Some(reply) = asks::reply(dir, &id) {
                return channel.send(&Message::Reply { id: id.clone(), reply });
            }
            // Anything from the asking computer: "still there?", or "never mind".
            let stream = channel.stream();
            stream.set_read_timeout(Some(Duration::from_millis(100)))?;
            let mut byte = [0u8; 1];
            match stream.peek(&mut byte) {
                Ok(0) => return Ok(()),
                Ok(_) => {
                    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
                    match channel.recv::<Message>()? {
                        Message::Ping => channel.send(&Message::Pong)?,
                        Message::Cancel { .. } => return Ok(()),
                        _ => {}
                    }
                }
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                Err(e) => return Err(e),
            }
        }
    })();
    asks::forget(dir, &id);
    outcome
}

fn queue_notice(home: &Path, entry: &relay_core::hooks::MacQueued) -> io::Result<()> {
    use std::io::Write;
    let file = home.join("mac-sounds.queue");
    let mut queue = std::fs::OpenOptions::new().create(true).append(true).open(file)?;
    writeln!(queue, "{}", relay_core::hooks::mac_queue_line(entry))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pair_net::channel::{pair_as_sender, talk_as_sender};
    use pair_net::frame::{write_frame, Greeting};
    use pair_net::keys::Identity;
    use pair_net::receiver::Receiver;
    use relay_core::asks::{Kind, Reply};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::thread;

    fn home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("relay-net-guest-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn receiver(dir: &Path, me: &Identity) -> Receiver { Receiver::start(dir, me.clone(), "Mac mini", 0, vec![Arc::new(Computers)]).unwrap() }

    fn connect(receiver: &Receiver, mode: &[u8]) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", receiver.address.port())).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write_frame(&mut stream, mode).unwrap();
        stream
    }

    fn sample_ask(id: &str) -> asks::Ask {
        asks::Ask { id: id.into(), kind: Kind::Permission, pid: 1, at: 0.0, place: "shop".into(), session: Default::default(),
                    remote: false, questions: vec![], tool: "Bash".into(), detail: "ls".into(), terminal: String::new(), tty: String::new(), transcript: String::new(), call: String::new() }
    }

    /// Pair a fresh sender with the receiver; answers the sender's identity.
    fn paired(receiver: &Receiver, name: &str) -> Identity {
        let me = Identity::generate().unwrap();
        let code = receiver.open_pairing().unwrap();
        pair_as_sender(connect(receiver, b"pair"), &me, &code, name).unwrap();
        // The receiver saves the peer after answering; give it a moment.
        thread::sleep(Duration::from_millis(100));
        me
    }

    #[test]
    fn a_question_from_a_paired_computer_is_shown_answered_and_taken_away() {
        let dir = home("ask");
        std::fs::write(dir.join("config"), "remote_receive=on\n").unwrap();
        let mini = Identity::generate().unwrap();
        let receiver = receiver(&dir, &mini);
        let mac = paired(&receiver, "MacBook");
        let asks_dir = dir.join("asks");

        let mut channel = talk_as_sender(connect(&receiver, b"talk"), &mac, &mini.public).unwrap();
        channel.send(&Greeting::Hello { name: "MacBook".into() }).unwrap();
        channel.send(&Message::Ask { ask: sample_ask("q1") }).unwrap();
        // The app's part: it finds the ask, marks it seen, answers.
        let app = {
            let asks_dir = asks_dir.clone();
            thread::spawn(move || {
                for _ in 0..50 {
                    if let Some(ask) = asks::pending(&asks_dir).into_iter().find(|a| a.id == "q1") {
                        assert!(ask.remote, "marked as coming from another computer");
                        assert_eq!(ask.session.computer, "MacBook");
                        asks::mark_seen(&asks_dir, "q1");
                        thread::sleep(Duration::from_millis(150));
                        asks::answer(&asks_dir, "q1", &Reply::Allow).unwrap();
                        return true;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                false
            })
        };
        assert_eq!(channel.recv::<Message>().unwrap(), Message::Seen { id: "q1".into() });
        assert_eq!(channel.recv::<Message>().unwrap(), Message::Reply { id: "q1".into(), reply: Reply::Allow });
        assert!(app.join().unwrap());
        thread::sleep(Duration::from_millis(150));
        assert!(!asks::exists(&asks_dir, "q1"), "answered: its files are gone");

        // Another question; the asking computer goes away before an answer: it is taken off.
        let mut channel = talk_as_sender(connect(&receiver, b"talk"), &mac, &mini.public).unwrap();
        channel.send(&Greeting::Hello { name: "MacBook".into() }).unwrap();
        channel.send(&Message::Ask { ask: sample_ask("q2") }).unwrap();
        for _ in 0..40 { if asks::exists(&asks_dir, "q2") { break } thread::sleep(Duration::from_millis(50)) }
        assert!(asks::exists(&asks_dir, "q2"));
        drop(channel);
        for _ in 0..40 { if !asks::exists(&asks_dir, "q2") { break } thread::sleep(Duration::from_millis(50)) }
        assert!(!asks::exists(&asks_dir, "q2"), "the computer let go: the question is gone");

        // Switched off on this Mac: refused, nothing shown.
        std::fs::write(dir.join("config"), "remote_receive=off\n").unwrap();
        let mut channel = talk_as_sender(connect(&receiver, b"talk"), &mac, &mini.public).unwrap();
        channel.send(&Greeting::Hello { name: "MacBook".into() }).unwrap();
        channel.send(&Message::Ask { ask: sample_ask("q3") }).unwrap();
        assert!(matches!(channel.recv::<Message>().unwrap(), Message::Refused { .. }));
        assert!(!asks::exists(&asks_dir, "q3"));
        receiver.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_notice_reaches_the_queue_with_this_macs_clock_and_the_computers_name() {
        let dir = home("notice");
        let mini = Identity::generate().unwrap();
        let receiver = receiver(&dir, &mini);
        let mac = paired(&receiver, "MacBook");
        let mut channel = talk_as_sender(connect(&receiver, b"talk"), &mac, &mini.public).unwrap();
        channel.send(&Greeting::Hello { name: "MacBook".into() }).unwrap();
        let entry = relay_core::hooks::MacQueued { at: 12.0, event: "done".into(), sound: true, notch: true, session: Default::default() };
        channel.send(&Message::React { entry }).unwrap();
        thread::sleep(Duration::from_millis(200));
        let got = relay_core::hooks::mac_queue_read(&std::fs::read_to_string(dir.join("mac-sounds.queue")).unwrap(), now());
        assert_eq!(got.len(), 1, "fresh by this Mac's clock, although the sender said 12.0");
        assert_eq!((got[0].event.as_str(), got[0].session.computer.as_str()), ("done", "MacBook"));
        receiver.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

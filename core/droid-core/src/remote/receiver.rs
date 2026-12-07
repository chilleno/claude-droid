//! The receiving Mac's side: listens for paired computers, puts their questions where the
//! app shows local ones (the asks folder), sends the answers back, and passes their notices
//! to the app's queue.
//!
//! One connection per question, held open until it is answered: when the asking computer
//! goes away (the session ended, the network dropped) the question is taken off the screen.
//! Plain threads, one per connection; only paired computers get past the handshake.

use super::channel::{pair_as_receiver, talk_as_receiver, Channel};
use super::keys::{hex, Identity, Peer, Peers};
use super::wire::{read_frame, Message};
use crate::asks;
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a pairing code can be used, and that it can be used once.
const CODE_LIFETIME: Duration = Duration::from_secs(120);

struct OpenCode { code: String, until: Instant }

struct Shared {
    home: PathBuf,
    me: Identity,
    name: String,
    stop: AtomicBool,
    code: Mutex<Option<OpenCode>>,
    /// The last thing worth telling the user: "Paired with Mac mini", "a wrong code was tried".
    news: Mutex<Vec<String>>,
}

pub struct Receiver {
    shared: Arc<Shared>,
    pub address: SocketAddr,
}

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

impl Receiver {
    /// Start listening on `port` (0: any free one) on every network the Mac is on.
    pub fn start(home: &Path, me: Identity, name: &str, port: u16) -> io::Result<Receiver> {
        let listener = TcpListener::bind(("0.0.0.0", port))?;
        let address = listener.local_addr()?;
        let shared = Arc::new(Shared {
            home: home.to_path_buf(), me, name: name.to_string(), stop: AtomicBool::new(false),
            code: Mutex::new(None), news: Mutex::new(Vec::new()),
        });
        let accepting = shared.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if accepting.stop.load(Ordering::SeqCst) { break }
                let Ok(stream) = stream else { continue };
                let shared = accepting.clone();
                std::thread::spawn(move || { let _ = serve(stream, &shared); });
            }
        });
        Ok(Receiver { shared, address })
    }

    /// Stop taking new connections. Questions on the screen stay until their computer lets go.
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.address.port())), Duration::from_millis(200));
    }

    /// Open pairing: a new code, usable once, for two minutes.
    pub fn open_pairing(&self) -> io::Result<String> {
        let code = super::keys::pairing_code()?;
        *self.shared.code.lock().unwrap() = Some(OpenCode { code: code.clone(), until: Instant::now() + CODE_LIFETIME });
        Ok(code)
    }

    /// The code is no longer wanted (the window was closed).
    pub fn close_pairing(&self) { *self.shared.code.lock().unwrap() = None }

    /// What happened since the last look, for the user.
    pub fn news(&self) -> Vec<String> { std::mem::take(&mut *self.shared.news.lock().unwrap()) }
}

impl Drop for Receiver {
    fn drop(&mut self) { self.stop() }
}

fn tell(shared: &Shared, text: String) { shared.news.lock().unwrap().push(text) }

fn serve(stream: TcpStream, shared: &Shared) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_nodelay(true)?;
    let mut first = stream.try_clone()?;
    match read_frame(&mut first)?.as_slice() {
        b"pair" => pair(stream, shared),
        b"talk" => talk(stream, shared),
        _ => Ok(()),
    }
}

fn pair(stream: TcpStream, shared: &Shared) -> io::Result<()> {
    // The code is used up by the first try, right or wrong: one guess per code.
    let code = shared.code.lock().unwrap().take();
    let Some(code) = code.filter(|c| Instant::now() < c.until) else {
        tell(shared, "A computer tried to pair, but no code was open.".into());
        return Ok(());
    };
    match pair_as_receiver(stream, &shared.me, &code.code, &shared.name) {
        Ok((channel, name)) => {
            let mut peers = Peers::load(&shared.home);
            peers.add(Peer::computer(&name, &channel.their_key));
            peers.save()?;
            tell(shared, format!("Paired with {name}."));
            Ok(())
        }
        Err(error) => {
            tell(shared, "A computer tried to pair with a wrong code. Open a new code to try again.".into());
            Err(error)
        }
    }
}

fn talk(stream: TcpStream, shared: &Shared) -> io::Result<()> {
    let peers = Peers::load(&shared.home);
    let mut channel = talk_as_receiver(stream, &shared.me, |key| peers.by_key(key).is_some())?;
    let peer = peers.by_key(&channel.their_key).cloned().expect("checked in the handshake");
    let computer = match channel.recv()? { Message::Hello { name } => name, _ => return Ok(()) };
    let computer = if computer.trim().is_empty() { peer.name.clone() } else { computer };
    match channel.recv()? {
        Message::Ask { mut ask } => {
            if !peer.asks {
                return channel.send(&Message::Refused { reason: "questions from this computer are switched off".into() });
            }
            if crate::settings::Settings::new(shared.home.join("config")).get_or("remote_receive", "off") != "on" {
                return channel.send(&Message::Refused { reason: "receiving from other computers is switched off".into() });
            }
            ask.remote = true;
            ask.session.computer = computer;
            ask.at = now();
            wait_for_answer(channel, &shared.home.join("asks"), ask)
        }
        Message::React { mut entry } => {
            if !peer.notices { return Ok(()) }
            // Stamped with this Mac's clock: the two computers' clocks may differ.
            entry.at = now();
            entry.session.computer = computer;
            queue_notice(&shared.home, &entry)
        }
        Message::Sessions { sessions } => {
            if crate::settings::Settings::new(shared.home.join("config")).get_or("remote_receive", "off") != "on" {
                return channel.send(&Message::Refused { reason: "receiving from other computers is switched off".into() });
            }
            // Its sessions, for the Sessions window; and, while that window is open, what
            // was last said in each. This is also when the messages the user wrote here for
            // its sessions are handed over; it says what became of each.
            let key = hex(&channel.their_key);
            crate::sessions::store_report(&shared.home, &key, &computer, sessions, now())?;
            let on = crate::sessions::watched(&shared.home);
            let waiting = crate::sessions::pending_say(&shared.home, &key);
            channel.send(&Message::Watching { on, say: waiting.len() as u32 })?;
            for say in &waiting {
                channel.send(&Message::Say { id: say.id.clone(), session: say.session.clone(), text: say.text.clone() })?;
            }
            while on || !waiting.is_empty() {
                match channel.recv() {
                    Ok(Message::SessionLines { id, lines }) => { let _ = crate::sessions::store_lines(&shared.home, &key, &id, &lines); }
                    Ok(Message::Said { id, problem }) => crate::sessions::say_answered(&shared.home, &key, &id, &problem),
                    _ => break,
                }
            }
            Ok(())
        }
        Message::Device { state } => {
            if crate::settings::Settings::new(shared.home.join("config")).get_or("remote_receive", "off") != "on" {
                return channel.send(&Message::Refused { reason: "receiving from other computers is switched off".into() });
            }
            if !peer.device { tell(shared, format!("{computer} is connected as a device.")); }
            super::devices::serve(channel, &shared.home, &peer, &computer, state, &shared.stop)
        }
        Message::Ping => channel.send(&Message::Pong),
        _ => Ok(()),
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
                    match channel.recv()? {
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

fn queue_notice(home: &Path, entry: &crate::hooks::MacQueued) -> io::Result<()> {
    use std::io::Write;
    let file = home.join("mac-sounds.queue");
    let mut queue = std::fs::OpenOptions::new().create(true).append(true).open(file)?;
    writeln!(queue, "{}", crate::hooks::mac_queue_line(entry))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asks::{Kind, Reply};
    use crate::remote::channel::{pair_as_sender, talk_as_sender};
    use crate::remote::wire::write_frame;
    use std::thread;

    fn home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("droid-core-receiver-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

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
    fn a_code_pairs_once_and_then_it_is_used_up() {
        let dir = home("pairing");
        let mini = Identity::generate().unwrap();
        let receiver = Receiver::start(&dir, mini.clone(), "Mac mini", 0).unwrap();
        // No code open: nothing to pair with.
        assert!(pair_as_sender(connect(&receiver, b"pair"), &Identity::generate().unwrap(), "123456", "x").is_err());
        let mac = paired(&receiver, "MacBook");
        let peers = Peers::load(&dir);
        assert_eq!(peers.by_key(&mac.public).map(|p| p.name.as_str()), Some("MacBook"));
        assert!(receiver.news().iter().any(|n| n.contains("Paired with MacBook")));
        // A wrong guess uses the code up too.
        let code = receiver.open_pairing().unwrap();
        let wrong = if code == "000000" { "000001" } else { "000000" };
        assert!(pair_as_sender(connect(&receiver, b"pair"), &Identity::generate().unwrap(), wrong, "x").is_err());
        thread::sleep(Duration::from_millis(100));
        assert!(pair_as_sender(connect(&receiver, b"pair"), &Identity::generate().unwrap(), &code, "x").is_err(), "the right code, but too late");
        assert_eq!(Peers::load(&dir).list.len(), 1);
        receiver.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_question_from_a_paired_computer_is_shown_answered_and_taken_away() {
        let dir = home("ask");
        std::fs::write(dir.join("config"), "remote_receive=on\n").unwrap();
        let mini = Identity::generate().unwrap();
        let receiver = Receiver::start(&dir, mini.clone(), "Mac mini", 0).unwrap();
        let mac = paired(&receiver, "MacBook");
        let asks_dir = dir.join("asks");

        let mut channel = talk_as_sender(connect(&receiver, b"talk"), &mac, &mini.public).unwrap();
        channel.send(&Message::Hello { name: "MacBook".into() }).unwrap();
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
        assert_eq!(channel.recv().unwrap(), Message::Seen { id: "q1".into() });
        assert_eq!(channel.recv().unwrap(), Message::Reply { id: "q1".into(), reply: Reply::Allow });
        assert!(app.join().unwrap());
        thread::sleep(Duration::from_millis(150));
        assert!(!asks::exists(&asks_dir, "q1"), "answered: its files are gone");

        // Another question; the asking computer goes away before an answer: it is taken off.
        let mut channel = talk_as_sender(connect(&receiver, b"talk"), &mac, &mini.public).unwrap();
        channel.send(&Message::Hello { name: "MacBook".into() }).unwrap();
        channel.send(&Message::Ask { ask: sample_ask("q2") }).unwrap();
        for _ in 0..40 { if asks::exists(&asks_dir, "q2") { break } thread::sleep(Duration::from_millis(50)) }
        assert!(asks::exists(&asks_dir, "q2"));
        drop(channel);
        for _ in 0..40 { if !asks::exists(&asks_dir, "q2") { break } thread::sleep(Duration::from_millis(50)) }
        assert!(!asks::exists(&asks_dir, "q2"), "the computer let go: the question is gone");

        // Switched off on this Mac: refused, nothing shown.
        std::fs::write(dir.join("config"), "remote_receive=off\n").unwrap();
        let mut channel = talk_as_sender(connect(&receiver, b"talk"), &mac, &mini.public).unwrap();
        channel.send(&Message::Hello { name: "MacBook".into() }).unwrap();
        channel.send(&Message::Ask { ask: sample_ask("q3") }).unwrap();
        assert!(matches!(channel.recv().unwrap(), Message::Refused { .. }));
        assert!(!asks::exists(&asks_dir, "q3"));
        receiver.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_notice_reaches_the_queue_with_this_macs_clock_and_the_computers_name() {
        let dir = home("notice");
        let mini = Identity::generate().unwrap();
        let receiver = Receiver::start(&dir, mini.clone(), "Mac mini", 0).unwrap();
        let mac = paired(&receiver, "MacBook");
        let mut channel = talk_as_sender(connect(&receiver, b"talk"), &mac, &mini.public).unwrap();
        channel.send(&Message::Hello { name: "MacBook".into() }).unwrap();
        let entry = crate::hooks::MacQueued { at: 12.0, event: "done".into(), sound: true, notch: true, session: Default::default() };
        channel.send(&Message::React { entry }).unwrap();
        thread::sleep(Duration::from_millis(200));
        let got = crate::hooks::mac_queue_read(&std::fs::read_to_string(dir.join("mac-sounds.queue")).unwrap(), now());
        assert_eq!(got.len(), 1, "fresh by this Mac's clock, although the sender said 12.0");
        assert_eq!((got[0].event.as_str(), got[0].session.computer.as_str()), ("done", "MacBook"));
        receiver.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

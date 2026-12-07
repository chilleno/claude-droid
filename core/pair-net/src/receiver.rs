//! The receiving side: listens, pairs with a code, and lets only paired machines past the
//! handshake. What a caller then wants is not known here. Each `Guest` handed in at the
//! start says whether a caller's first words are for it, and takes the conversation.
//! A new kind of caller is a new guest; nothing here changes for it.
//!
//! Plain threads, one per connection.

use crate::channel::{pair_as_receiver, read, talk_as_receiver, Channel};
use crate::frame::{read_frame, Greeting};
use crate::keys::{Identity, Peer, Peers};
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
    guests: Vec<Arc<dyn Guest>>,
}

/// Who is calling, for the guest that takes the call.
pub struct Caller<'a> {
    /// This machine's data folder.
    pub home: &'a Path,
    /// The caller, as it was paired, with what the user allows it.
    pub peer: &'a Peer,
    /// What it calls itself now.
    pub name: &'a str,
    /// Set when the receiver is being switched off: a long conversation ends then.
    pub stop: &'a AtomicBool,
    news: &'a Mutex<Vec<String>>,
}

impl Caller<'_> {
    /// Something worth telling the user.
    pub fn tell(&self, text: String) { self.news.lock().unwrap().push(text) }
}

/// Someone a paired machine may call for: computers that hand on Claude's questions,
/// phones, whatever comes next.
pub trait Guest: Send + Sync + 'static {
    /// Whether what a caller said first, after its name, is for this guest.
    fn wants(&self, first: &[u8]) -> bool;
    /// Take the conversation. `first` is what `wants` saw.
    fn serve(&self, first: &[u8], channel: Channel<TcpStream>, caller: &Caller) -> io::Result<()>;
}

pub struct Receiver {
    shared: Arc<Shared>,
    pub address: SocketAddr,
}

impl Receiver {
    /// Start listening on `port` (0: any free one) on every network the Mac is on, for the
    /// guests given.
    pub fn start(home: &Path, me: Identity, name: &str, port: u16, guests: Vec<Arc<dyn Guest>>) -> io::Result<Receiver> {
        let listener = TcpListener::bind(("0.0.0.0", port))?;
        let address = listener.local_addr()?;
        let shared = Arc::new(Shared {
            home: home.to_path_buf(), me, name: name.to_string(), stop: AtomicBool::new(false),
            code: Mutex::new(None), news: Mutex::new(Vec::new()), guests,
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
    let name = match channel.recv::<Greeting>()? { Greeting::Hello { name } => name, _ => return Ok(()) };
    let name = if name.trim().is_empty() { peer.name.clone() } else { name };
    let first = channel.recv_bytes()?;
    // "Still there?" is answered here, whoever asks.
    if matches!(read::<Greeting>(&first), Ok(Greeting::Ping)) { return channel.send(&Greeting::Pong) }
    let caller = Caller { home: &shared.home, peer: &peer, name: &name, stop: &shared.stop, news: &shared.news };
    match shared.guests.iter().find(|guest| guest.wants(&first)) {
        Some(guest) => guest.serve(&first, channel, &caller),
        // Nobody here is for that: an older or newer machine saying something unknown.
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::pair_as_sender;
    use crate::frame::write_frame;
    use std::thread;

    fn home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pair-net-receiver-{}-{name}", std::process::id()));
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
        let receiver = Receiver::start(&dir, mini.clone(), "Mac mini", 0, vec![]).unwrap();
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
}

//! The asking computer's side, used by the hook program (`r2`): pair with a receiver, hand
//! it a question and wait for the answer, send it a notice.
//!
//! Whatever goes wrong — the receiver asleep, unreachable, switched off, gone mid-question —
//! ends in `Fallback`: the hook then prints nothing, and Claude Code asks in its own window
//! as it always did. Nothing waits long on a receiver that does not answer.

use super::channel::{pair_as_sender, talk_as_sender};
use super::keys::{hex, unhex, Identity, Peer, Peers};
use super::wire::{write_frame, Message};
use crate::asks::{Ask, Reply};
use crate::hooks::MacQueued;
use std::io;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::{Duration, Instant};

/// This computer's name, as the receiver shows it: `remote_name` when it is set, else the
/// name the Mac is given in its settings, else the host name.
pub fn computer_name(chosen: Option<&str>) -> String {
    if let Some(name) = chosen.map(str::trim).filter(|n| !n.is_empty()) { return name.to_string() }
    let ask = |program: &str, args: &[&str]| std::process::Command::new(program).args(args).output().ok()
        .filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|n| !n.is_empty());
    ask("scutil", &["--get", "ComputerName"]).or_else(|| ask("hostname", &["-s"])).unwrap_or_else(|| "a computer".into())
}

/// "mini.local", "mini.local:8378", "192.168.1.20:9000" → host and port.
pub fn split_address(text: &str) -> (String, u16) {
    match text.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => (host.to_string(), port.parse().unwrap_or(super::PORT)),
        _ => (text.to_string(), super::PORT),
    }
}

fn reach(host: &str, port: u16, within: Duration) -> io::Result<TcpStream> {
    let addresses: Vec<SocketAddr> = (host, port).to_socket_addrs()?.collect();
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no address");
    for address in addresses {
        match TcpStream::connect_timeout(&address, within) {
            Ok(stream) => { stream.set_nodelay(true)?; return Ok(stream) }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Pair with the receiver at `address` using the code it shows. The receiver becomes the
/// one this computer sends to (the only one). Answers its name.
pub fn pair(home: &Path, address: &str, code: &str, my_name: &str) -> io::Result<String> {
    let me = Identity::load_or_create(home)?;
    let (host, port) = split_address(address);
    let mut stream = reach(&host, port, Duration::from_secs(3))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    write_frame(&mut stream, b"pair")?;
    let (channel, name) = pair_as_sender(stream, &me, code, my_name)?;
    let mut peers = Peers::load(home);
    for peer in &mut peers.list { peer.receiver = false }
    peers.add(Peer { name: name.clone(), key: hex(&channel.their_key), address: host, port, receiver: true, notices: true, asks: true });
    peers.save()?;
    Ok(name)
}

pub enum Outcome {
    Reply(Reply),
    /// The terminal asks, and why.
    Fallback(String),
}

fn open(home: &Path, peer: &Peer, my_name: &str, within: Duration) -> io::Result<super::channel::Channel<TcpStream>> {
    let me = Identity::load_or_create(home)?;
    let key = unhex(&peer.key).ok_or_else(|| io::Error::other("a broken key"))?;
    let mut stream = reach(&peer.address, if peer.port == 0 { super::PORT } else { peer.port }, within)?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    write_frame(&mut stream, b"talk")?;
    let mut channel = talk_as_sender(stream, &me, &key)?;
    channel.send(&Message::Hello { name: my_name.to_string() })?;
    Ok(channel)
}

/// Hand a question to the receiver and wait for the answer. It must be on the screen within
/// `show_within` (`on_seen` is called then); after that there is no time limit, but the
/// receiver is asked every ten seconds whether it is still there. `still_wanted` is asked
/// every second: when the question is over here (answered in the terminal, the session
/// gone), the receiver is told to take it away.
pub fn ask(home: &Path, peer: &Peer, my_name: &str, ask: &Ask, show_within: Duration,
           mut on_seen: impl FnMut(), still_wanted: impl Fn() -> bool) -> Outcome {
    let began = Instant::now();
    let mut channel = match open(home, peer, my_name, Duration::from_millis(800)) {
        Ok(channel) => channel,
        Err(e) => return Outcome::Fallback(format!("{} could not be reached ({e})", peer.name)),
    };
    if let Err(e) = channel.send(&Message::Ask { ask: ask.clone() }) { return Outcome::Fallback(format!("sending failed ({e})")) }
    let mut seen = false;
    let mut pinged: Option<Instant> = None;
    let mut quiet_since = Instant::now();
    loop {
        if !still_wanted() {
            let _ = channel.send(&Message::Cancel { id: ask.id.clone() });
            return Outcome::Fallback("the question was over on this computer".into());
        }
        let wait = if seen { Duration::from_secs(1) } else { show_within.saturating_sub(began.elapsed()).max(Duration::from_millis(50)) };
        let _ = channel.stream().set_read_timeout(Some(wait));
        match channel.recv() {
            Ok(Message::Seen { .. }) => { seen = true; quiet_since = Instant::now(); on_seen() }
            Ok(Message::Reply { reply, .. }) => return Outcome::Reply(reply),
            Ok(Message::Refused { reason }) => return Outcome::Fallback(format!("{} said: {reason}", peer.name)),
            Ok(Message::Pong) => { pinged = None; quiet_since = Instant::now() }
            Ok(_) => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                if !seen { return Outcome::Fallback(format!("{} did not show it in time", peer.name)) }
                // Asked once already and no answer since: the receiver is gone.
                if pinged.is_some_and(|at| at.elapsed() > Duration::from_secs(9)) {
                    return Outcome::Fallback(format!("{} stopped answering", peer.name));
                }
                if pinged.is_none() && quiet_since.elapsed() >= Duration::from_secs(10) {
                    if channel.send(&Message::Ping).is_err() { return Outcome::Fallback(format!("{} went away", peer.name)) }
                    pinged = Some(Instant::now());
                }
            }
            Err(_) => return Outcome::Fallback(format!("{} went away", peer.name)),
        }
    }
}

/// Is the receiver there and does it still know this computer? Answers within about two seconds.
pub fn ping(home: &Path, peer: &Peer, my_name: &str) -> bool {
    let Ok(mut channel) = open(home, peer, my_name, Duration::from_millis(800)) else { return false };
    let _ = channel.stream().set_read_timeout(Some(Duration::from_secs(1)));
    channel.send(&Message::Ping).is_ok() && matches!(channel.recv(), Ok(Message::Pong))
}

/// Send a notice; give up after about a second.
pub fn notice(home: &Path, peer: &Peer, my_name: &str, entry: &MacQueued) -> io::Result<()> {
    let mut channel = open(home, peer, my_name, Duration::from_millis(600))?;
    channel.send(&Message::React { entry: entry.clone() })
}

/// Tell the receiver which sessions run here. While its Sessions window is open (it says
/// so), what was last said in each follows, asked of `lines` one session at a time. Answers
/// whether the window is open; gives up after about a second on a receiver that is not there
/// (or is too old to know about sessions). Messages the user wrote there for sessions of
/// this computer come back on the same connection: each is given to `say` (session, text),
/// and what `say` answers is told to the receiver.
pub fn report(home: &Path, peer: &Peer, my_name: &str, sessions: &[crate::sessions::Session],
              lines: impl Fn(&crate::sessions::Session) -> Vec<crate::sessions::Line>,
              say: impl Fn(&str, &str) -> Result<(), String>) -> io::Result<bool> {
    let mut channel = open(home, peer, my_name, Duration::from_millis(600))?;
    let told: Vec<_> = sessions.iter().take(crate::sessions::MOST_SESSIONS).map(crate::sessions::for_report).collect();
    channel.send(&Message::Sessions { sessions: told })?;
    let _ = channel.stream().set_read_timeout(Some(Duration::from_secs(2)));
    let (on, coming) = match channel.recv()? { Message::Watching { on, say } => (on, say), _ => (false, 0) };
    for _ in 0..coming.min(crate::sessions::MOST_SAYS as u32) {
        let Message::Say { id, session, text } = channel.recv()? else { break };
        // A message whose answer got lost is handed over again: it is not said twice.
        let known = taken().lock().unwrap().contains(&id);
        let problem = if known { String::new() } else { say(&session, &text).err().unwrap_or_default() };
        if problem.is_empty() && !known {
            let mut taken = taken().lock().unwrap();
            taken.push(id.clone());
            if taken.len() > 64 { taken.remove(0); }
        }
        channel.send(&Message::Said { id, problem })?;
    }
    if on {
        for session in sessions.iter().take(crate::sessions::MOST_SESSIONS) {
            // Well inside one frame, with room for the encryption around it.
            let lines = crate::sessions::fitted(&lines(session), 48_000);
            channel.send(&Message::SessionLines { id: session.id.clone(), lines })?;
        }
    }
    Ok(on)
}

/// The messages this program already handed to a session.
fn taken() -> &'static std::sync::Mutex<Vec<String>> {
    static TAKEN: std::sync::OnceLock<std::sync::Mutex<Vec<String>>> = std::sync::OnceLock::new();
    TAKEN.get_or_init(Default::default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_split_into_host_and_port() {
        assert_eq!(split_address("mini.local"), ("mini.local".to_string(), super::super::PORT));
        assert_eq!(split_address("mini.local:9000"), ("mini.local".to_string(), 9000));
        assert_eq!(split_address("192.168.1.20:8378"), ("192.168.1.20".to_string(), 8378));
        assert_eq!(split_address("fe80::1"), ("fe80::1".to_string(), super::super::PORT), "an IPv6 address alone keeps the default port");
        assert_eq!(computer_name(Some("  Studio ")), "Studio");
        assert!(!computer_name(None).is_empty());
    }
}

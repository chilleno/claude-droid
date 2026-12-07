//! The calling side: pair with a receiver, and open a conversation with the one paired
//! with. What is then said is up to whoever opened it.

use crate::channel::{pair_as_sender, talk_as_sender, Channel};
use crate::frame::{write_frame, Greeting};
use crate::keys::{unhex, Identity, Peer, Peers};
use std::io;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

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
        Some((host, port)) if !host.contains(':') => (host.to_string(), port.parse().unwrap_or(crate::PORT)),
        _ => (text.to_string(), crate::PORT),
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
    peers.add(Peer { address: host, port, receiver: true, ..Peer::computer(&name, &channel.their_key) });
    peers.save()?;
    Ok(name)
}

/// Open a conversation with a paired receiver: the handshake, then this machine's name.
pub fn open(home: &Path, peer: &Peer, my_name: &str, within: Duration) -> io::Result<Channel<TcpStream>> {
    let me = Identity::load_or_create(home)?;
    let key = unhex(&peer.key).ok_or_else(|| io::Error::other("a broken key"))?;
    let mut stream = reach(&peer.address, if peer.port == 0 { crate::PORT } else { peer.port }, within)?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    write_frame(&mut stream, b"talk")?;
    let mut channel = talk_as_sender(stream, &me, &key)?;
    channel.send(&Greeting::Hello { name: my_name.to_string() })?;
    Ok(channel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_split_into_host_and_port() {
        assert_eq!(split_address("mini.local"), ("mini.local".to_string(), crate::PORT));
        assert_eq!(split_address("mini.local:9000"), ("mini.local".to_string(), 9000));
        assert_eq!(split_address("192.168.1.20:8378"), ("192.168.1.20".to_string(), 8378));
        assert_eq!(split_address("fe80::1"), ("fe80::1".to_string(), crate::PORT), "an IPv6 address alone keeps the default port");
        assert_eq!(computer_name(Some("  Studio ")), "Studio");
        assert!(!computer_name(None).is_empty());
    }
}

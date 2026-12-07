//! Who this computer is, and whom it trusts.
//!
//! - `net.key`: this computer's key pair (X25519), made once, readable only by the user.
//! - `peers.json`: the computers paired with this one: their name, their public key, where
//!   they were last reached, and what is taken from them.
//! - The pairing code: six digits, turned into the key that proves both sides saw the same code.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

pub fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 { return None }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect()
}

/// Random bytes from the system.
fn random(count: usize) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = vec![0u8; count];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Write a file that only the user can read, whole or not at all.
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(folder) = path.parent() { std::fs::create_dir_all(folder)? }
    let beside = path.with_extension("new");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&beside)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&beside, path)
}

#[derive(Clone)]
pub struct Identity {
    pub private: Vec<u8>,
    pub public: Vec<u8>,
}

impl Identity {
    pub fn generate() -> io::Result<Identity> {
        let keys = snow::Builder::new(super::channel::TALK.parse().expect("a known pattern"))
            .generate_keypair().map_err(|e| io::Error::other(e.to_string()))?;
        Ok(Identity { private: keys.private, public: keys.public })
    }

    /// This computer's key: read from `net.key` in `folder`, made and kept there the first time.
    pub fn load_or_create(folder: &Path) -> io::Result<Identity> {
        let path = folder.join("net.key");
        if let Ok(text) = std::fs::read_to_string(&path) {
            let mut lines = text.lines();
            if let (Some(private), Some(public)) = (lines.next().and_then(unhex), lines.next().and_then(unhex)) {
                if private.len() == 32 && public.len() == 32 { return Ok(Identity { private, public }) }
            }
        }
        let made = Identity::generate()?;
        write_private(&path, &format!("{}\n{}\n", hex(&made.private), hex(&made.public)))?;
        Ok(made)
    }

    /// A short form of the public key, to compare by eye on both screens: "3fa9-c1e2".
    pub fn fingerprint(&self) -> String { fingerprint(&self.public) }
}

pub fn fingerprint(public: &[u8]) -> String {
    let h = hex(public);
    format!("{}-{}", h.get(0..4).unwrap_or(""), h.get(4..8).unwrap_or(""))
}

/// A pairing code: six digits, each equally likely.
pub fn pairing_code() -> io::Result<String> {
    // Values from 4_294_000_000 upwards are dropped so that no number is more likely.
    loop {
        let bytes = random(4)?;
        let value = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if value < 4_294_000_000 { return Ok(format!("{:06}", value % 1_000_000)) }
    }
}

/// The key a pairing code stands for. Both sides make it from the code they were shown or
/// typed; the pairing only works when they are the same.
pub fn code_key(code: &str) -> [u8; 32] {
    use blake2::{Blake2s256, Digest};
    let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    let mut hash = Blake2s256::new();
    hash.update(b"claude-droid-pair:");
    hash.update(digits.as_bytes());
    hash.finalize().into()
}

fn yes() -> bool { true }

/// A computer paired with this one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Peer {
    /// Its name, as it calls itself ("Mac mini").
    pub name: String,
    /// Its public key, hex.
    pub key: String,
    /// Where it was last reached: a host name or address, and a port. Only kept for a
    /// computer this one sends to.
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub port: u16,
    /// This computer sends its questions and notices there (it is the receiver).
    #[serde(default)]
    pub receiver: bool,
    /// What is taken from it: its notices, its questions and permissions.
    #[serde(default = "yes")]
    pub notices: bool,
    #[serde(default = "yes")]
    pub asks: bool,
    /// It is a device (a phone): a screen, a speaker, a microphone and a camera for this Mac.
    #[serde(default)]
    pub device: bool,
    /// Where a device stands: a room, or "droid" for the one the droid carries.
    #[serde(default)]
    pub place: String,
    /// What a device may be asked for from this Mac: a photo, what is said to it.
    #[serde(default = "yes")]
    pub look: bool,
    #[serde(default = "yes")]
    pub listen: bool,
}

impl Peer {
    /// A computer, with everything taken from it.
    pub fn computer(name: &str, key: &[u8]) -> Peer {
        Peer { name: name.to_string(), key: hex(key), address: String::new(), port: 0, receiver: false,
               notices: true, asks: true, device: false, place: String::new(), look: true, listen: true }
    }
}

pub struct Peers {
    path: PathBuf,
    pub list: Vec<Peer>,
}

impl Peers {
    pub fn load(folder: &Path) -> Peers {
        let path = folder.join("peers.json");
        let list = std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        Peers { path, list }
    }

    pub fn save(&self) -> io::Result<()> {
        write_private(&self.path, &serde_json::to_string_pretty(&self.list).map_err(io::Error::other)?)
    }

    /// The peer with this public key.
    pub fn by_key(&self, key: &[u8]) -> Option<&Peer> {
        let wanted = hex(key);
        self.list.iter().find(|p| p.key == wanted)
    }

    /// Add a computer, or replace the one with the same key (paired again).
    pub fn add(&mut self, peer: Peer) {
        self.list.retain(|p| p.key != peer.key);
        self.list.push(peer);
    }

    /// Forget a computer, by its name or its key's fingerprint. True when one was forgotten.
    pub fn forget(&mut self, which: &str) -> bool {
        let before = self.list.len();
        self.list.retain(|p| p.name != which && unhex(&p.key).map(|k| fingerprint(&k)).as_deref() != Some(which));
        self.list.len() != before
    }

    /// The computer this one sends to, when one is chosen.
    pub fn receiver(&self) -> Option<&Peer> { self.list.iter().find(|p| p.receiver) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("droid-core-keys-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_key_is_made_once_kept_privately_and_read_back() {
        let dir = scratch("identity");
        let first = Identity::load_or_create(&dir).unwrap();
        let again = Identity::load_or_create(&dir).unwrap();
        assert_eq!((first.private.len(), first.public.len()), (32, 32));
        assert_eq!((&first.private, &first.public), (&again.private, &again.public));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("net.key")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_ne!(Identity::generate().unwrap().public, first.public);
        assert_eq!(first.fingerprint().len(), 9);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pairing_codes_are_six_digits_and_their_key_ignores_spacing() {
        for _ in 0..50 {
            let code = pairing_code().unwrap();
            assert!(code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()), "{code}");
        }
        assert_eq!(code_key("123 456"), code_key("123456"));
        assert_eq!(code_key("123-456"), code_key("123456"));
        assert_ne!(code_key("123456"), code_key("123457"));
    }

    #[test]
    fn peers_are_kept_replaced_and_forgotten() {
        let dir = scratch("peers");
        let mut peers = Peers::load(&dir);
        assert!(peers.list.is_empty());
        let key = vec![7u8; 32];
        peers.add(Peer { address: "mini.local".into(), port: 8378, receiver: true, ..Peer::computer("Mac mini", &key) });
        peers.add(Peer { asks: false, ..Peer::computer("Studio", &[9u8; 32]) });
        peers.save().unwrap();
        let read = Peers::load(&dir);
        assert_eq!(read.list.len(), 2);
        assert_eq!(read.by_key(&key).map(|p| p.name.as_str()), Some("Mac mini"));
        assert_eq!(read.receiver().map(|p| p.name.as_str()), Some("Mac mini"));
        // Paired again: replaced, not doubled.
        let mut peers = read;
        peers.add(Peer::computer("Mac mini (new name)", &key));
        assert_eq!(peers.list.len(), 2);
        assert!(peers.forget("Studio"));
        assert!(peers.forget(&fingerprint(&key)));
        assert!(!peers.forget("nobody"));
        assert!(peers.list.is_empty());
        // An old file without the newer fields still reads, with questions and notices on.
        std::fs::write(dir.join("peers.json"), r#"[{"name":"Old","key":"00"}]"#).unwrap();
        let old = Peers::load(&dir);
        assert!(old.list[0].asks && old.list[0].notices && !old.list[0].receiver);
        assert!(!old.list[0].device && old.list[0].look && old.list[0].listen && old.list[0].place.is_empty());
        assert_eq!(unhex("0aff"), Some(vec![10, 255]));
        assert_eq!(unhex("0g"), None);
        assert_eq!(unhex("abc"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

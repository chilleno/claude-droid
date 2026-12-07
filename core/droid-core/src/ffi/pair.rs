//! Other computers on the network: pairing, the paired ones, receiving and forwarding.

use super::relay::remote_home;

// ---- other computers on the network ----

/// A computer paired with this one.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct RemotePeer {
    pub name: String,
    /// A short form of its key, to tell two computers of the same name apart: "3fa9-c1e2".
    pub fingerprint: String,
    /// This computer sends to it (it is the Mac that answers); otherwise it sends here.
    pub receiver: bool,
    /// Where it was reached ("mini.local:8378"); only for a receiver.
    pub address: String,
    /// What is taken from it: notices, questions and permissions.
    pub notices: bool,
    pub asks: bool,
}


/// Pairing's outcome: the other Mac's name, or what went wrong.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct RemotePairing {
    pub ok: bool,
    pub text: String,
}


/// The computers paired with this one.
#[uniffi::export]
pub fn remote_peers() -> Vec<RemotePeer> {
    crate::remote::keys::Peers::load(&remote_home()).list.into_iter().filter(|p| !p.device).map(|p| RemotePeer {
        fingerprint: crate::remote::keys::unhex(&p.key).map(|k| crate::remote::keys::fingerprint(&k)).unwrap_or_default(),
        address: if p.address.is_empty() { String::new() } else { format!("{}:{}", p.address, p.port) },
        name: p.name, receiver: p.receiver, notices: p.notices, asks: p.asks,
    }).collect()
}

/// What is taken from a paired computer.
#[uniffi::export]
pub fn remote_peer_set(fingerprint: String, notices: bool, asks: bool) -> bool {
    let mut peers = crate::remote::keys::Peers::load(&remote_home());
    let mut found = false;
    for p in &mut peers.list {
        if crate::remote::keys::unhex(&p.key).map(|k| crate::remote::keys::fingerprint(&k)).as_deref() == Some(fingerprint.as_str()) {
            p.notices = notices; p.asks = asks; found = true;
        }
    }
    found && peers.save().is_ok()
}

/// Forget a paired computer.
#[uniffi::export]
pub fn remote_forget(fingerprint: String) -> bool {
    let mut peers = crate::remote::keys::Peers::load(&remote_home());
    peers.forget(&fingerprint) && peers.save().is_ok()
}

/// This computer's name for the others: `remote_name`, else the Mac's own name.
#[uniffi::export]
pub fn remote_computer_name() -> String {
    let settings = crate::settings::Settings::new(remote_home().join("config"));
    crate::remote::sender::computer_name(settings.get("remote_name").as_deref())
}

/// This computer's key, short: shown on both screens while pairing.
#[uniffi::export]
pub fn remote_fingerprint() -> String {
    crate::remote::keys::Identity::load_or_create(&remote_home()).map(|i| i.fingerprint()).unwrap_or_default()
}

/// Pair with the Mac at `address` ("mini.local", "192.168.1.20:8378") using the code it shows.
/// Not for the main thread: it waits for the other Mac.
#[uniffi::export]
pub fn remote_pair(address: String, code: String) -> RemotePairing {
    match crate::remote::sender::pair(&remote_home(), &address, &code, &remote_computer_name()) {
        Ok(name) => RemotePairing { ok: true, text: name },
        Err(e) => RemotePairing { ok: false, text: e.to_string() },
    }
}

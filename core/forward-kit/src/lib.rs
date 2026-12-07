//! One computer handing Claude's questions and notices to another: the side that hands on
//! (what Droid Link runs).

use pair_kit::remote_computer_name;
use relay_kit::remote_home;
use std::sync::{Arc, Mutex};

/// What Droid Link shows.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct RemoteStatus {
    pub receiver: Option<String>,
    pub reachable: Option<bool>,
    pub last: String,
}

/// Handing this computer's questions, notices and sessions to the paired Mac.
#[derive(uniffi::Object)]
pub struct Forwarding { forwarder: Mutex<Option<relay_net::forwarder::Forwarder>> }

#[uniffi::export]
impl Forwarding {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> { Arc::new(Self { forwarder: Mutex::new(None) }) }

    pub fn start(&self) {
        let mut forwarder = self.forwarder.lock().unwrap();
        if forwarder.is_none() { *forwarder = Some(relay_net::forwarder::Forwarder::start(&remote_home(), &remote_computer_name())) }
    }
    pub fn stop(&self) { if let Some(f) = self.forwarder.lock().unwrap().take() { f.stop() } }
    pub fn status(&self) -> RemoteStatus {
        let s = self.forwarder.lock().unwrap().as_ref().map(|f| f.status()).unwrap_or_default();
        RemoteStatus { receiver: s.receiver, reachable: s.reachable, last: s.last }
    }
}

uniffi::setup_scaffolding!();

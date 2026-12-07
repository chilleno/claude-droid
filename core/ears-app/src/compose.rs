//! Where the Mac's app is put together: the places where two subjects that know nothing of
//! each other are joined. Each subject states what it needs; here it is handed what the
//! other has.
//!
//! - Answering: the receiver of `pair-net`, with the guests this app has for callers:
//!   computers that hand on Claude's questions, and phones.
//! - Following: the droid asks for "something that says where the person is"; a phone
//!   riding on it is that.

use droid_kit::DroidHost;
use pair_kit::remote_computer_name;
use relay_kit::remote_home;
use std::sync::{Arc, Mutex};

/// Everyone a paired machine may call for on this Mac.
fn guests() -> Vec<Arc<dyn pair_net::receiver::Guest>> {
    vec![Arc::new(relay_net::guest::Computers), Arc::new(phone_link::devices::Phones)]
}

/// Taking what paired machines send: computers and phones.
#[derive(uniffi::Object)]
pub struct Receiving { receiver: Mutex<Option<pair_net::receiver::Receiver>> }

#[uniffi::export]
impl Receiving {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> { Arc::new(Self { receiver: Mutex::new(None) }) }

    /// Start taking what paired machines send. Answers "" or what went wrong.
    pub fn start(&self, port: u16) -> String {
        let mut receiver = self.receiver.lock().unwrap();
        if receiver.is_some() { return String::new() }
        let home = remote_home();
        let me = match pair_net::keys::Identity::load_or_create(&home) { Ok(me) => me, Err(e) => return e.to_string() };
        match pair_net::receiver::Receiver::start(&home, me, &remote_computer_name(), port, guests()) {
            Ok(started) => { *receiver = Some(started); String::new() }
            Err(e) => e.to_string(),
        }
    }
    pub fn stop(&self) { if let Some(r) = self.receiver.lock().unwrap().take() { r.stop() } }
    /// The port it listens on; 0 while not receiving.
    pub fn port(&self) -> u16 { self.receiver.lock().unwrap().as_ref().map_or(0, |r| r.address.port()) }
    /// A new pairing code, usable once for two minutes; "" while not receiving.
    pub fn open_pairing(&self) -> String {
        self.receiver.lock().unwrap().as_ref().and_then(|r| r.open_pairing().ok()).unwrap_or_default()
    }
    pub fn close_pairing(&self) { if let Some(r) = self.receiver.lock().unwrap().as_ref() { r.close_pairing() } }
    /// What happened since the last look ("Paired with Mac mini.").
    pub fn news(&self) -> Vec<String> { self.receiver.lock().unwrap().as_ref().map(|r| r.news()).unwrap_or_default() }
}

/// A phone riding on the droid, as the eyes the droid follows by. The droid's side asks for
/// "something that says where the person is"; the phones' side has phones. Here, where the
/// app is put together, the two are joined; neither knows the other.
struct PhoneOnDroid { home: std::path::PathBuf, key: String }

impl droid_core::follow::PersonSource for PhoneOnDroid {
    fn seen(&self) -> Option<droid_core::follow::Seen> {
        phone_link::devices::target(&self.key, std::time::Duration::from_millis(500))
            .map(|t| droid_core::follow::Seen { bearing: t.bearing, distance: t.distance, sure: t.sure })
    }
    fn tilt(&self) -> Option<f32> { phone_link::devices::pose(&self.key, std::time::Duration::from_secs(1)).map(|p| p.tilt) }
    fn wanted(&self) -> bool { phone_link::devices::follow_wanted(&self.home, &self.key) }
    fn began(&self) { phone_link::devices::follow_began(&self.home, &self.key) }
    fn ended(&self, why: &str) { phone_link::devices::follow_ended(&self.home, &self.key, why) }
}

/// "Follow me": the droid this app holds, going by a phone that rides on it.
#[derive(uniffi::Object)]
pub struct FollowMe {
    host: Arc<DroidHost>,
    /// The phone's key, and the run.
    current: Mutex<Option<(String, droid_core::follow::Following)>>,
}

#[uniffi::export]
impl FollowMe {
    #[uniffi::constructor]
    pub fn new(host: Arc<DroidHost>) -> Arc<Self> { Arc::new(Self { host, current: Mutex::new(None) }) }

    /// Called by the app twice a second: start following with the device it was asked of
    /// (`droidctl device follow`), and clear up when it is over. Answers how it stands:
    /// "", "following", or "ended: why".
    pub fn sync(&self) -> String {
        use droid_core::follow;
        use phone_link::devices;
        let home = remote_home();
        let mut current = self.current.lock().unwrap();
        if current.as_ref().is_some_and(|(key, run)| run.over() || !devices::follow_wanted(&home, key)) {
            if let Some((_, run)) = current.take() { run.stop() }
        }
        if current.is_none() {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            if let Some(device) = devices::list(&home, now).into_iter().find(|d| d.here && devices::follow_wanted(&home, &d.key)) {
                let service = self.host.service();
                match service {
                    Some(service) if service.status().connected => {
                        let speed = relay_core::settings::Settings::new(home.join("config")).get_or("follow_speed", "90").parse().unwrap_or(90);
                        let eyes = Arc::new(PhoneOnDroid { home: home.clone(), key: device.key.clone() });
                        *current = Some((device.key, follow::start(service, eyes, speed)));
                    }
                    _ => {
                        devices::follow_want(&home, &device.key, false);
                        devices::follow_tell(&home, &device.key, "ended: no droid is connected to Droid Ears");
                    }
                }
            }
        }
        current.as_ref().map(|(_, run)| run.state()).unwrap_or_default()
    }
}

//! What the Swift shell may call. Thin: every function here hands straight on to a plain
//! Rust module, which is where the tests are.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Name and version of the core, for the log line the app writes at start.
#[uniffi::export]
pub fn core_version() -> String {
    format!("droid-core {}", env!("CARGO_PKG_VERSION"))
}

// ---- words ----

/// Lower case, no accents, letters and digits only, single spaces.
#[uniffi::export]
pub fn normalize(text: String) -> String { crate::text::normalize(&text) }

/// True when the droid's name is among the first few words.
#[uniffi::export]
pub fn starts_with_name(transcript: String, names: Vec<String>) -> bool {
    crate::text::starts_with_name(&transcript, &names)
}

/// The transcript without the droid's name (and a greeting before it) at the start.
#[uniffi::export]
pub fn without_name(transcript: String, names: Vec<String>) -> String {
    crate::text::without_name(&transcript, &names)
}

/// The user's "wrong => right" replacements.
#[derive(uniffi::Object)]
pub struct Replacements(crate::text::Replacements);

#[uniffi::export]
impl Replacements {
    /// Read the rules from a file; no file, no rules.
    #[uniffi::constructor]
    pub fn load(path: Option<String>) -> Arc<Self> {
        Arc::new(Self(path.map_or_else(crate::text::Replacements::empty, |p| crate::text::Replacements::load(&p))))
    }
    pub fn apply(&self, text: String) -> String { self.0.apply(&text) }
}

// ---- sound ----

/// The quietest moment between two positions of a recording: where to cut it in two.
#[uniffi::export]
pub fn quietest_point(samples: Vec<f32>, from: u64, to: u64) -> u64 {
    crate::cut::quietest_point(&samples, from as usize, to as usize) as u64
}

// ---- settings ----

/// The settings file, `~/.claude-droid/config`.
#[derive(uniffi::Object)]
pub struct SettingsFile(crate::settings::Settings);

#[uniffi::export]
impl SettingsFile {
    #[uniffi::constructor]
    pub fn new(path: String) -> Arc<Self> { Arc::new(Self(crate::settings::Settings::new(path))) }
    pub fn all(&self) -> HashMap<String, String> { self.0.all().into_iter().collect() }
    pub fn get(&self, key: String) -> Option<String> { self.0.get(&key) }
    /// False when the file could not be written.
    pub fn set(&self, key: String, value: String) -> bool { self.0.set(&key, &value).is_ok() }
}

/// A setting that is on or off, for the Settings window.
#[derive(uniffi::Record)]
pub struct SettingSwitch {
    pub key: String,
    pub default_on: bool,
    pub about: String,
}

/// Every on / off setting `droidctl config` knows.
#[uniffi::export]
pub fn setting_switches() -> Vec<SettingSwitch> {
    crate::settings::SWITCHES.iter().map(|s| SettingSwitch { key: s.key.into(), default_on: s.default_on, about: s.about.into() }).collect()
}

/// Every event the droid can react to, in the order `droidctl mute` lists them.
#[uniffi::export]
pub fn reaction_events() -> Vec<String> { crate::hooks::EVENTS.iter().map(|e| e.to_string()).collect() }

// ---- answering Claude from the app ----

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum AskKind { Question, Permission }

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AskChoice {
    pub label: String,
    pub description: String,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AskQuestion {
    pub question: String,
    pub header: String,
    pub options: Vec<AskChoice>,
    /// More than one choice may be picked.
    pub multi: bool,
}

/// Something Claude is waiting for: a question, or a permission.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AskItem {
    pub id: String,
    pub kind: AskKind,
    /// The hook that waits for the answer. When that process is gone, the ask is over.
    pub pid: u32,
    /// Which session asks: the name of its folder.
    pub place: String,
    pub questions: Vec<AskQuestion>,
    /// A permission: the tool, and what it would do.
    pub tool: String,
    pub detail: String,
    /// Which session asks.
    pub session: SessionLabel,
    /// It comes from another computer: it lasts while its file is there.
    pub remote: bool,
}

/// What the user decided.
#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum AskReply {
    /// Not here: let the terminal ask as usual.
    Terminal,
    /// The answer to each question, by the question's text.
    Answers { answers: std::collections::HashMap<String, String> },
    Allow,
    Deny,
}

/// What Claude is waiting for, oldest first. `dir` is the folder the hook and the app share.
#[uniffi::export]
pub fn asks_pending(dir: String) -> Vec<AskItem> {
    crate::asks::pending(std::path::Path::new(&dir)).into_iter().map(ask_item).collect()
}

/// Tell the hook the app has the ask; only then does it wait without a limit.
#[uniffi::export]
pub fn ask_mark_seen(dir: String, id: String) { crate::asks::mark_seen(std::path::Path::new(&dir), &id) }

/// Hand the user's decision to the hook. False when it could not be written.
#[uniffi::export]
pub fn ask_answer(dir: String, id: String, reply: AskReply) -> bool {
    crate::asks::deliver(std::path::Path::new(&dir), &id, &ask_reply(reply)).is_ok()
}

/// True while the ask's file is there (a question from another computer lasts that long).
#[uniffi::export]
pub fn ask_exists(dir: String, id: String) -> bool { crate::asks::exists(std::path::Path::new(&dir), &id) }

/// Asks shown in a terminal too that were answered or cancelled there: removed. Their ids.
#[uniffi::export]
pub fn asks_sweep(dir: String) -> Vec<String> { crate::asks::sweep(std::path::Path::new(&dir)) }

/// The ask is over (its hook is gone): remove its files.
#[uniffi::export]
pub fn ask_forget(dir: String, id: String) { crate::asks::forget(std::path::Path::new(&dir), &id) }

/// True for the apps where Claude is answered anyway: Claude itself, terminals, editors.
#[uniffi::export]
pub fn is_claude_app(bundle: String) -> bool { crate::ears::machine::CLAUDE_APPS.contains(&bundle.as_str()) }

/// Which Claude Code session something comes from.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SessionLabel {
    /// Its title in Claude's sidebar; empty when it has none yet.
    pub title: String,
    /// The folder, in full.
    pub cwd: String,
    /// "shop · feature/login · Opus 5.5 · personal"
    pub line: String,
    pub branch: String,
}

fn label(info: crate::session::SessionInfo) -> SessionLabel {
    SessionLabel { line: info.line(), title: info.title, cwd: info.cwd, branch: info.branch }
}

/// One reaction the hook left for the Mac: its sound and/or the droid at the notch.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MacReactionItem {
    pub event: String,
    pub sound: bool,
    pub notch: bool,
    pub session: SessionLabel,
}

/// Take what the hooks left in the queue file (the file is emptied), the fresh ones only.
#[uniffi::export]
pub fn mac_reactions_take(file: String, now: f64) -> Vec<MacReactionItem> {
    let Ok(text) = std::fs::read_to_string(&file) else { return vec![] };
    let _ = std::fs::remove_file(&file);
    crate::hooks::mac_queue_read(&text, now).into_iter()
        .map(|e| MacReactionItem { event: e.event, sound: e.sound, notch: e.notch, session: label(e.session) }).collect()
}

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

/// What Droid Link shows.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct RemoteStatus {
    pub receiver: Option<String>,
    pub reachable: Option<bool>,
    pub last: String,
}

/// Pairing's outcome: the other Mac's name, or what went wrong.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct RemotePairing {
    pub ok: bool,
    pub text: String,
}

fn remote_home() -> std::path::PathBuf { std::path::PathBuf::from(prepare_data_home()) }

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

/// The network side of an app: Droid Ears receives, Droid Link forwards.
#[derive(uniffi::Object)]
pub struct RemoteNode {
    receiver: Mutex<Option<crate::remote::receiver::Receiver>>,
    forwarder: Mutex<Option<crate::remote::forwarder::Forwarder>>,
}

#[uniffi::export]
impl RemoteNode {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> { Arc::new(Self { receiver: Mutex::new(None), forwarder: Mutex::new(None) }) }

    /// Start taking questions and notices from paired computers. Answers "" or what went wrong.
    pub fn start_receiving(&self, port: u16) -> String {
        let mut receiver = self.receiver.lock().unwrap();
        if receiver.is_some() { return String::new() }
        let home = remote_home();
        let me = match crate::remote::keys::Identity::load_or_create(&home) { Ok(me) => me, Err(e) => return e.to_string() };
        match crate::remote::receiver::Receiver::start(&home, me, &remote_computer_name(), port, crate::remote::guests()) {
            Ok(started) => { *receiver = Some(started); String::new() }
            Err(e) => e.to_string(),
        }
    }
    pub fn stop_receiving(&self) { if let Some(r) = self.receiver.lock().unwrap().take() { r.stop() } }
    /// The port it listens on; 0 while not receiving.
    pub fn port(&self) -> u16 { self.receiver.lock().unwrap().as_ref().map_or(0, |r| r.address.port()) }
    /// A new pairing code, usable once for two minutes; "" while not receiving.
    pub fn open_pairing(&self) -> String {
        self.receiver.lock().unwrap().as_ref().and_then(|r| r.open_pairing().ok()).unwrap_or_default()
    }
    pub fn close_pairing(&self) { if let Some(r) = self.receiver.lock().unwrap().as_ref() { r.close_pairing() } }
    /// What happened since the last look ("Paired with Mac mini.").
    pub fn news(&self) -> Vec<String> { self.receiver.lock().unwrap().as_ref().map(|r| r.news()).unwrap_or_default() }

    /// Start handing this computer's questions and notices to the paired Mac (Droid Link).
    pub fn start_forwarding(&self) {
        let mut forwarder = self.forwarder.lock().unwrap();
        if forwarder.is_none() { *forwarder = Some(crate::remote::forwarder::Forwarder::start(&remote_home(), &remote_computer_name())) }
    }
    pub fn stop_forwarding(&self) { if let Some(f) = self.forwarder.lock().unwrap().take() { f.stop() } }
    pub fn status(&self) -> RemoteStatus {
        let s = self.forwarder.lock().unwrap().as_ref().map(|f| f.status()).unwrap_or_default();
        RemoteStatus { receiver: s.receiver, reachable: s.reachable, last: s.last }
    }
}

// ---- devices: phones that are a screen, a voice, ears and eyes ----

fn ask_item(ask: crate::asks::Ask) -> AskItem {
    AskItem {
        id: ask.id,
        kind: match ask.kind { crate::asks::Kind::Question => AskKind::Question, crate::asks::Kind::Permission => AskKind::Permission },
        pid: ask.pid,
        place: ask.place,
        questions: ask.questions.into_iter().map(|q| AskQuestion {
            question: q.question, header: q.header, multi: q.multi,
            options: q.options.into_iter().map(|o| AskChoice { label: o.label, description: o.description }).collect(),
        }).collect(),
        tool: ask.tool,
        detail: ask.detail,
        session: label(ask.session),
        remote: ask.remote,
    }
}

fn ask_reply(reply: AskReply) -> crate::asks::Reply {
    match reply {
        AskReply::Terminal => crate::asks::Reply::Terminal,
        AskReply::Answers { answers } => crate::asks::Reply::Answers(answers.into_iter().collect()),
        AskReply::Allow => crate::asks::Reply::Allow,
        AskReply::Deny => crate::asks::Reply::Deny,
    }
}

/// What a device says of itself: what it is, and the switches on the device.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceStatus {
    /// "iPhone", "iPad", "Mac".
    pub model: String,
    /// 0 to 1; negative when not known.
    pub battery: f32,
    pub charging: bool,
    /// The app is in front: the camera can be used.
    pub front: bool,
    pub camera: bool,
    pub microphone: bool,
    pub messages: bool,
    pub following: bool,
}

impl From<DeviceStatus> for crate::remote::wire::DeviceState {
    fn from(s: DeviceStatus) -> Self {
        Self { model: s.model, battery: s.battery, charging: s.charging, front: s.front, camera: s.camera, microphone: s.microphone, messages: s.messages, following: s.following }
    }
}

impl From<crate::remote::wire::DeviceState> for DeviceStatus {
    fn from(s: crate::remote::wire::DeviceState) -> Self {
        Self { model: s.model, battery: s.battery, charging: s.charging, front: s.front, camera: s.camera, microphone: s.microphone, messages: s.messages, following: s.following }
    }
}

/// A device paired with this Mac, for the list in Settings.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceItem {
    pub key: String,
    pub fingerprint: String,
    pub name: String,
    /// A room, or "droid".
    pub place: String,
    /// It is connected right now.
    pub here: bool,
    pub status: DeviceStatus,
    /// What this Mac shows on it and asks of it.
    pub asks: bool,
    pub notices: bool,
    pub look: bool,
    pub listen: bool,
}

/// The devices paired with this Mac, those that are there first.
#[uniffi::export]
pub fn devices_list(now: f64) -> Vec<DeviceItem> {
    crate::remote::devices::list(&remote_home(), now).into_iter().map(|d| DeviceItem {
        key: d.key, fingerprint: d.fingerprint, name: d.name, place: d.place, here: d.here, status: d.state.into(),
        asks: d.asks, notices: d.notices, look: d.look, listen: d.listen,
    }).collect()
}

/// Where a device stands and what this Mac shows on it and asks of it.
#[uniffi::export]
pub fn device_set(fingerprint: String, place: String, asks: bool, notices: bool, look: bool, listen: bool) -> bool {
    crate::remote::devices::set(&remote_home(), &fingerprint, |p| {
        p.place = place.trim().to_string(); p.asks = asks; p.notices = notices; p.look = look; p.listen = listen;
    })
}

/// Something said to a device after its name: which device, and the sound as samples
/// (16 kHz, mono, -1 to 1), for the speech model.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceSaid {
    pub key: String,
    pub name: String,
    pub place: String,
    pub id: String,
    pub samples: Vec<f32>,
}

/// What was said to the devices and is whole: taken once.
#[uniffi::export]
pub fn devices_said() -> Vec<DeviceSaid> {
    let home = remote_home();
    let peers = crate::remote::keys::Peers::load(&home);
    crate::remote::devices::take_said(&home).into_iter().map(|said| {
        let peer = peers.list.iter().find(|p| p.key == said.key);
        DeviceSaid {
            name: peer.map(|p| p.name.clone()).unwrap_or_default(), place: peer.map(|p| p.place.clone()).unwrap_or_default(),
            samples: said.sound.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0).collect(),
            key: said.key, id: said.id,
        }
    }).collect()
}

/// Show on a device what the Mac understood, while the user speaks to it.
#[uniffi::export]
pub fn device_words(key: String, id: String, text: String) -> bool {
    crate::remote::devices::send(&remote_home(), &key, &crate::remote::wire::Message::Words { id, text }).is_ok()
}

/// Show text on a device, by its key. No waiting: for the app's own notices.
#[uniffi::export]
pub fn device_show(key: String, title: String, text: String, seconds: u32) -> bool {
    let id = crate::remote::devices::new_id();
    crate::remote::devices::send(&remote_home(), &key, &crate::remote::wire::Message::Show { id, title, text, seconds }).is_ok()
}

/// Have a device say something, by its key. No waiting.
#[uniffi::export]
pub fn device_speak(key: String, text: String) -> bool {
    let id = crate::remote::devices::new_id();
    crate::remote::devices::send(&remote_home(), &key, &crate::remote::wire::Message::Speak { id, text }).is_ok()
}

/// Tell the devices that are there what Claude did (one of the reactions the hooks leave).
/// Answers how many were told.
#[uniffi::export]
pub fn devices_notice(event: String, session: SessionLabel) -> u32 {
    let info = crate::session::SessionInfo { title: session.title, cwd: session.cwd, branch: session.branch, ..Default::default() };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    crate::remote::devices::notify(&remote_home(), &event, &info, now) as u32
}

/// What became of something said to a phone.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceHanded {
    /// The session it went to; empty when it went nowhere.
    pub session: String,
    /// Why it went nowhere; empty when it went.
    pub problem: String,
}

/// Hand what was said to a phone to the session phones talk to. Not for the main thread.
#[uniffi::export]
pub fn device_said(name: String, place: String, text: String) -> DeviceHanded {
    let home = remote_home();
    let asks_dir = home.join("asks");
    let asks = crate::asks::pending(&asks_dir);
    let sessions = crate::sessions::local(&user_home(), &asks_dir, crate::sessions::ps_procs);
    let able: Vec<(String, bool, f64)> = sessions.iter().map(|s| (s.id.clone(), crate::sessions::why_not(s, &asks).is_none(), s.updated)).collect();
    let chosen = crate::settings::Settings::new(home.join("config")).get("device_session");
    let Some(id) = crate::remote::devices::talks_to(&able, chosen.as_deref()).map(str::to_string) else {
        return DeviceHanded { session: String::new(), problem: "No Claude session on the Mac can take a message right now.".into() };
    };
    let title = sessions.iter().find(|s| s.id == id).map(|s| if s.info.title.is_empty() { s.info.folder() } else { s.info.title.clone() }).unwrap_or_default();
    match crate::sessions::send(&sessions, &asks_dir, &id, &crate::remote::devices::said_message(&text, &name, &place)) {
        Ok(()) => DeviceHanded { session: title, problem: String::new() },
        Err(problem) => DeviceHanded { session: String::new(), problem },
    }
}

/// What the Mac wants of the device, or what became of the connection.
#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum DeviceEvent {
    Connected { mac: String },
    Disconnected { why: String },
    Ask { ask: AskItem },
    Cancel { id: String },
    Show { id: String, title: String, text: String, seconds: u32 },
    Speak { id: String, text: String },
    Look { id: String, camera: String },
    Words { id: String, text: String },
    Follow { on: bool },
    Names { names: Vec<String> },
    Watch { on: bool },
}

/// One picture of what a device's camera sees while it follows, for the window on the Mac.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceView {
    /// A small JPEG.
    pub picture: Vec<u8>,
    /// The box around the person followed: x, y, width, height (0 to 1, from the top left);
    /// empty when nobody is seen.
    pub person: Vec<f32>,
}

/// Ask a device to send what its camera sees while it follows (the window is open), or to
/// stop (it was closed).
#[uniffi::export]
pub fn device_watch(key: String, on: bool) { crate::remote::devices::watch(&remote_home(), &key, on) }

/// The last picture of a device's live view, when it is fresh (two seconds).
#[uniffi::export]
pub fn device_view(key: String) -> Option<DeviceView> {
    crate::remote::devices::view(&key, std::time::Duration::from_secs(2)).map(|v| DeviceView { picture: v.picture, person: v.person })
}

/// How following stands for a device: "", "following", or "ended: why".
#[uniffi::export]
pub fn device_follow_state(key: String) -> String { crate::remote::devices::follow_told(&remote_home(), &key) }

/// Ask the droid to follow with this device, or to stop. The app's regular look takes it up.
#[uniffi::export]
pub fn device_follow(key: String, on: bool) {
    let home = remote_home();
    if on { crate::remote::devices::follow_tell(&home, &key, ""); }
    crate::remote::devices::follow_want(&home, &key, on)
}

/// The device's side (the phone app): one connection to the paired Mac, kept open.
#[derive(uniffi::Object)]
pub struct DeviceLink {
    home: std::path::PathBuf,
    link: crate::remote::device::Link,
}

#[uniffi::export]
impl DeviceLink {
    /// `home`: the app's own folder, where its key and its paired Mac are kept.
    #[uniffi::constructor]
    pub fn new(home: String, name: String, status: DeviceStatus) -> Arc<Self> {
        let home = std::path::PathBuf::from(home);
        let _ = std::fs::create_dir_all(&home);
        Arc::new(Self { link: crate::remote::device::Link::start(&home, &name, status.into()), home })
    }

    /// The paired Mac's name; nothing while not paired.
    pub fn mac(&self) -> Option<String> { crate::remote::keys::Peers::load(&self.home).receiver().map(|p| p.name.clone()) }

    /// This device's key, short: shown on both screens.
    pub fn fingerprint(&self) -> String {
        crate::remote::keys::Identity::load_or_create(&self.home).map(|i| i.fingerprint()).unwrap_or_default()
    }

    /// Pair with the Mac at `address` using the code it shows. Not for the main thread.
    pub fn pair(&self, address: String, code: String, name: String) -> RemotePairing {
        match crate::remote::sender::pair(&self.home, &address, &code, &name) {
            Ok(name) => RemotePairing { ok: true, text: name },
            Err(e) => RemotePairing { ok: false, text: e.to_string() },
        }
    }

    /// Forget the paired Mac.
    pub fn unpair(&self) -> bool {
        let mut peers = crate::remote::keys::Peers::load(&self.home);
        peers.list.clear();
        peers.save().is_ok()
    }

    /// A Mac of the paired one's name was seen on the network there: used when the kept
    /// address does not answer, and kept once that Mac proved to be the paired one.
    pub fn seen_at(&self, host: String, port: u16) { self.link.seen_at(&host, port) }

    pub fn there(&self) -> bool { self.link.there() }

    /// What happened since the last look. The app asks a few times a second.
    pub fn events(&self) -> Vec<DeviceEvent> {
        use crate::remote::device::Event;
        self.link.events().into_iter().map(|event| match event {
            Event::Connected { mac } => DeviceEvent::Connected { mac },
            Event::Disconnected { why } => DeviceEvent::Disconnected { why },
            Event::Ask { ask } => DeviceEvent::Ask { ask: ask_item(ask) },
            Event::Cancel { id } => DeviceEvent::Cancel { id },
            Event::Show { id, title, text, seconds } => DeviceEvent::Show { id, title, text, seconds },
            Event::Speak { id, text } => DeviceEvent::Speak { id, text },
            Event::Look { id, camera } => DeviceEvent::Look { id, camera },
            Event::Words { id, text } => DeviceEvent::Words { id, text },
            Event::Follow { on } => DeviceEvent::Follow { on },
            Event::Names { names } => DeviceEvent::Names { names },
            Event::Watch { on } => DeviceEvent::Watch { on },
        }).collect()
    }

    pub fn set_status(&self, status: DeviceStatus) { self.link.set_state(status.into()) }
    pub fn reply(&self, id: String, reply: AskReply) { self.link.reply(&id, ask_reply(reply)) }
    /// It was shown or said (`problem` empty), or could not be.
    pub fn done(&self, id: String, problem: String) { self.link.done(&id, &problem) }
    /// The photo the Mac asked for, as a JPEG.
    pub fn photo(&self, id: String, picture: Vec<u8>) { self.link.photo(&id, &picture) }
    /// The name was said: `id` is new each time; sound follows until `heard_end`.
    pub fn heard(&self, id: String) { self.link.heard(&id) }
    /// Sound after the name: samples at 16 kHz, mono, -1 to 1.
    pub fn sound(&self, id: String, samples: Vec<f32>) {
        let bytes: Vec<u8> = samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        self.link.sound(&id, &bytes)
    }
    pub fn heard_end(&self, id: String) { self.link.heard_end(&id) }
    /// While watched: a small JPEG of what the camera sees, and the box around the person.
    pub fn view(&self, picture: Vec<u8>, person: Vec<f32>) { self.link.view(&picture, &person) }
    pub fn target(&self, bearing: f32, distance: f32, sure: f32) { self.link.target(bearing, distance, sure) }
    pub fn pose(&self, x: f32, y: f32, heading: f32, tilt: f32) { self.link.pose(x, y, heading, tilt) }
    pub fn stop(&self) { self.link.stop() }
}

// ---- the Sessions window ----

/// One running Claude Code session, as the Sessions window lists it.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SessionItem {
    /// Claude Code's id of the session.
    pub id: String,
    /// The computer it runs on, by its key; empty for this one.
    pub computer_key: String,
    /// That computer's name; empty for this one.
    pub computer: String,
    /// Its name in Claude; the folder when it has none.
    pub title: String,
    /// "shop · feature/login · Opus 5.5 · personal"
    pub line: String,
    /// "idle", "busy", …
    pub status: String,
    /// "iterm", "terminal", "app".
    pub place: String,
    /// How a message reaches it: "channel" (handed to the plugin's channel, nothing typed),
    /// "iterm" (typed into its tab), or empty (view only).
    pub via: String,
    /// A message can be sent to it right now.
    pub can_send: bool,
    /// Why not, in a sentence; empty when it can.
    pub note: String,
    /// Where its record is (this computer's sessions only).
    pub transcript: String,
}

/// One thing said in a session.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SessionLine {
    pub from_user: bool,
    pub text: String,
    /// "2026-12-03T10:15:00.000Z", or empty.
    pub at: String,
}

fn session_item(session: crate::sessions::Session, key: &str, asks: &[crate::asks::Ask]) -> SessionItem {
    let note = crate::sessions::why_not(&session, asks).unwrap_or_default();
    let via = if !session.info.computer.is_empty() { if session.channel { "remote" } else { "" } } else if session.channel { "channel" } else if session.place == "iterm" { "iterm" } else { "" };
    let mut shown = session.info.clone();
    shown.computer = String::new();
    SessionItem {
        title: if session.info.title.is_empty() { session.info.folder() } else { session.info.title.clone() },
        line: shown.line(), computer: session.info.computer, computer_key: key.to_string(),
        via: via.to_string(),
        id: session.id, status: session.status, place: session.place, can_send: note.is_empty(), note, transcript: session.transcript,
    }
}

fn user_home() -> std::path::PathBuf { std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()) }

/// The Claude Code sessions running on this Mac, the one heard from last first. Not for the
/// main thread: it asks `ps`.
#[uniffi::export]
pub fn sessions_local() -> Vec<SessionItem> {
    let asks = crate::asks::pending(&remote_home().join("asks"));
    crate::sessions::local(&user_home(), &remote_home().join("asks"), crate::sessions::ps_procs).into_iter().map(|s| session_item(s, "", &asks)).collect()
}

/// The sessions other computers told of through Droid Link, by computer. Calling this says
/// "the Sessions window is open": while it is called every few seconds, those computers also
/// tell what was last said.
#[uniffi::export]
pub fn sessions_remote(now: f64) -> Vec<SessionItem> {
    let home = remote_home();
    crate::sessions::watch(&home);
    crate::sessions::remote(&home, now).into_iter()
        .flat_map(|(key, report)| report.sessions.into_iter().map(move |s| session_item(s, &key, &[]))).collect()
}

/// The last `count` things said in a session, oldest first.
#[uniffi::export]
pub fn session_lines(session: SessionItem, count: u32) -> Vec<SessionLine> {
    let lines = if session.computer_key.is_empty() { crate::sessions::recent(&session.transcript, count as usize) }
                else { crate::sessions::remote_lines(&remote_home(), &session.computer_key, &session.id) };
    let skip = lines.len().saturating_sub(count as usize);
    lines.into_iter().skip(skip).map(|l| SessionLine { from_user: l.user, text: l.text, at: l.at }).collect()
}

/// Send a message to a session of this Mac: through its channel, else typed into its iTerm2 tab with Enter. Answers "" when it was typed,
/// else what stood in the way. Not for the main thread.
#[uniffi::export]
pub fn session_send(id: String, computer_key: String, text: String) -> String {
    if !computer_key.is_empty() {
        // Another computer's: it waits here until that computer next tells of its sessions.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        return crate::sessions::send_remote(&remote_home(), &computer_key, &id, &text, now, 15.0).err().unwrap_or_default();
    }
    let sessions = crate::sessions::local(&user_home(), &remote_home().join("asks"), crate::sessions::ps_procs);
    crate::sessions::send(&sessions, &remote_home().join("asks"), &id, &text).err().unwrap_or_default()
}

// ---- saved prompts ----

/// A message the user sends to sessions again and again, under a name.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SavedPrompt {
    pub name: String,
    pub text: String,
}

fn prompts_file() -> std::path::PathBuf { remote_home().join("prompts.json") }

/// The saved prompts, in the order they were made.
#[uniffi::export]
pub fn prompts_list() -> Vec<SavedPrompt> {
    crate::prompts::list(&prompts_file()).into_iter().map(|p| SavedPrompt { name: p.name, text: p.text }).collect()
}

/// Save a prompt: `was` is "" for a new one, else the name of the one to change. Answers ""
/// when it is saved, else what stood in the way.
#[uniffi::export]
pub fn prompt_save(was: String, name: String, text: String) -> String {
    crate::prompts::save(&prompts_file(), &was, &name, &text).err().unwrap_or_default()
}

/// Delete the prompt with this name. False when there is none or the file could not be written.
#[uniffi::export]
pub fn prompt_remove(name: String) -> bool { crate::prompts::remove(&prompts_file(), &name) }

/// The folder everything is kept in (`$DROID_HOME`, else `~/.claude-droid`), after moving the
/// folder of the project's old name there the first time.
#[uniffi::export]
pub fn prepare_data_home() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    crate::settings::data_home(std::path::Path::new(&home), std::env::var("DROID_HOME").ok().as_deref()).to_string_lossy().into_owned()
}

/// The reactions this Mac can play as a sound when no droid is connected.
#[uniffi::export]
pub fn mac_sound_events() -> Vec<String> { crate::hooks::MAC_EVENTS.iter().map(|e| e.to_string()).collect() }

/// The ones switched on: `setting` is the `mac_events` setting, None when it was never set.
#[uniffi::export]
pub fn mac_events_on(setting: Option<String>) -> Vec<String> { crate::hooks::mac_events(setting.as_deref()) }

/// The `mac_events` setting after one event is switched on or off.
#[uniffi::export]
pub fn mac_events_after(setting: Option<String>, event: String, on: bool) -> String {
    let now = crate::hooks::mac_events(setting.as_deref());
    crate::hooks::mac_events_after(&now, &event, on).unwrap_or(now).join(",")
}

/// The `muted` setting after one event is muted or let through again. An event that does
/// not exist changes nothing.
#[uniffi::export]
pub fn muted_after(muted: String, event: String, mute: bool) -> String {
    let list: Vec<String> = muted.split(',').filter(|e| !e.is_empty()).map(String::from).collect();
    crate::hooks::muted_after(&list, &event, mute).unwrap_or(list).join(",")
}

/// One "wrong => right" rule.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct ReplacementRule {
    pub wrong: String,
    pub right: String,
}

// ---- updates ----

/// What the update feed said.
#[derive(uniffi::Enum)]
pub enum UpdateVerdict {
    /// Nothing newer than what runs.
    Current,
    Newer { version: String, url: String, notes: String },
    /// What came back is not a feed.
    Unreadable,
}

/// Where the update feed is fetched from: the `update_feed` setting, else the address built
/// into the app. Empty: nowhere to ask.
#[uniffi::export]
pub fn update_feed_address(setting: Option<String>, built_in: String) -> String {
    crate::updates::feed_address(setting.as_deref(), &built_in)
}

/// Is it time for an automatic check? `automatic` and `last` are the `updates` and
/// `update_last` settings, `now` seconds since 1970.
#[uniffi::export]
pub fn update_due(automatic: Option<String>, feed: String, last: Option<String>, now: f64) -> bool {
    crate::updates::due(automatic.as_deref(), &feed, last.as_deref(), now)
}

/// What a fetched feed means for the version that runs.
#[uniffi::export]
pub fn update_judge(current: String, feed: String) -> UpdateVerdict {
    match crate::updates::judge(&current, &feed) {
        crate::updates::Verdict::Current => UpdateVerdict::Current,
        crate::updates::Verdict::Unreadable => UpdateVerdict::Unreadable,
        crate::updates::Verdict::Newer(o) => UpdateVerdict::Newer { version: o.version, url: o.url, notes: o.notes },
    }
}

// ---- history ----

/// One transcription.
#[derive(uniffi::Record)]
pub struct Heard {
    /// When, in seconds since 1970.
    pub time: f64,
    pub text: String,
}

/// Every transcription, newest last.
#[derive(uniffi::Object)]
pub struct HistoryFile(Mutex<crate::history::History>);

#[uniffi::export]
impl HistoryFile {
    /// Read the file. Without a path the history is kept in memory only.
    #[uniffi::constructor]
    pub fn open(path: Option<String>) -> Arc<Self> {
        Arc::new(Self(Mutex::new(crate::history::History::open(path.map(Into::into)))))
    }
    pub fn items(&self) -> Vec<Heard> {
        self.0.lock().unwrap().items().iter().map(|h| Heard { time: h.time, text: h.text.clone() }).collect()
    }
    /// Remember one transcription; `time` is seconds since 1970.
    pub fn add(&self, text: String, time: f64) { self.0.lock().unwrap().add(&text, time) }
    /// Forget the newest transcription with this time and text. False when there is none or
    /// the file could not be written.
    pub fn remove(&self, time: f64, text: String) -> bool { self.0.lock().unwrap().remove(time, &text) }
}

// ---- the droid ----

use crate::droid::engine::Bluetooth;
use crate::droid::service::{ask_running_server, listen, Observer, Service, ServiceConfig, Status};

/// Where things stand with the droid, for the menu.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum DroidState {
    /// No droid service is running.
    Off,
    /// The system has not said yet whether this app may use Bluetooth: the permission prompt
    /// is open, or Bluetooth was refused.
    WaitingForBluetooth,
    BluetoothOff,
    /// Bluetooth is on and the droid is not there: it is off, or its remote holds the link.
    Looking,
    Connected,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DroidStatus {
    pub state: DroidState,
    /// True when the service runs inside this app; false when another program serves the port.
    pub here: bool,
    /// Personality the droid reported, -1 when not known.
    pub chip_id: i32,
    /// Name of the macro running now.
    pub macro_name: Option<String>,
}

#[derive(uniffi::Enum, Debug, PartialEq)]
pub enum DroidStart {
    Started,
    /// Another droid server already holds the port (started from a terminal); it is used as it is.
    AlreadyRunning,
    Failed { reason: String },
}

/// Told when the droid's state changes. Called from the service's own thread.
#[uniffi::export(with_foreign)]
pub trait DroidListener: Send + Sync {
    fn droid_changed(&self, status: DroidStatus);
}

fn status_here(status: &Status) -> DroidStatus {
    let state = if status.connected { DroidState::Connected } else {
        match status.bluetooth {
            Bluetooth::On => DroidState::Looking,
            Bluetooth::Off => DroidState::BluetoothOff,
            Bluetooth::Waiting | Bluetooth::Denied => DroidState::WaitingForBluetooth,
        }
    };
    DroidStatus { state, here: true, chip_id: status.chip_id, macro_name: status.macro_name.clone() }
}

/// What another server's /status answer means.
fn status_elsewhere(answer: Option<String>) -> DroidStatus {
    let state = match answer {
        Some(text) if text.contains(r#""connected":true"#) => DroidState::Connected,
        Some(text) if text.contains(r#""bluetooth":"off""#) => DroidState::BluetoothOff,
        Some(text) if text.contains(r#""ok":true"#) => DroidState::Looking,
        _ => DroidState::Off,
    };
    DroidStatus { state, here: false, chip_id: -1, macro_name: None }
}

struct HostObserver {
    log_file: std::path::PathBuf,
    listener: Arc<dyn DroidListener>,
    quit: tokio::sync::mpsc::UnboundedSender<()>,
}
impl Observer for HostObserver {
    fn log(&self, line: &str) {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&self.log_file) {
            let _ = writeln!(file, "{line}");
        }
    }
    fn status_changed(&self, status: &Status) { self.listener.droid_changed(status_here(status)) }
    fn quit_requested(&self) { let _ = self.quit.send(()); }
}

struct Running {
    service: Service,
    listener: Arc<dyn DroidListener>,
}

/// A phone riding on the droid, as the eyes the droid follows by. The droid's side asks for
/// "something that says where the person is"; the phones' side has phones. Here, where the
/// app is put together, the two are joined; neither knows the other.
struct PhoneOnDroid { home: std::path::PathBuf, key: String }

impl crate::droid::follow::PersonSource for PhoneOnDroid {
    fn seen(&self) -> Option<crate::droid::follow::Seen> {
        crate::remote::devices::target(&self.key, std::time::Duration::from_millis(500))
            .map(|t| crate::droid::follow::Seen { bearing: t.bearing, distance: t.distance, sure: t.sure })
    }
    fn tilt(&self) -> Option<f32> { crate::remote::devices::pose(&self.key, std::time::Duration::from_secs(1)).map(|p| p.tilt) }
    fn wanted(&self) -> bool { crate::remote::devices::follow_wanted(&self.home, &self.key) }
    fn began(&self) { crate::remote::devices::follow_began(&self.home, &self.key) }
    fn ended(&self, why: &str) { crate::remote::devices::follow_ended(&self.home, &self.key, why) }
}

/// The droid service inside the app: Bluetooth link, macros, reactions and the HTTP API that
/// the Droid Controls window, `droidctl` and the Claude hooks use.
#[derive(uniffi::Object)]
pub struct DroidHost {
    port: u16,
    runtime: tokio::runtime::Runtime,
    running: Arc<Mutex<Option<Running>>>,
    /// Following a person with the phone on the droid: the device's key, and the run.
    following: Mutex<Option<(String, crate::droid::follow::Following)>>,
}

#[uniffi::export]
impl DroidHost {
    #[uniffi::constructor]
    pub fn new(port: u16) -> Arc<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("droid").enable_all().build()
            .expect("the droid service needs its threads");
        Arc::new(Self { port, runtime, running: Arc::new(Mutex::new(None)), following: Mutex::new(None) })
    }

    /// Start the service. `data_dir` holds macros.json and server.log.
    pub fn start(&self, data_dir: String, listener: Arc<dyn DroidListener>) -> DroidStart {
        let mut running = self.running.lock().unwrap();
        if running.is_some() { return DroidStart::Started }
        let socket = match listen(self.port) {
            Ok(socket) => socket,
            Err(error) => {
                // Taken. By a droid server (started from a terminal)? Then that one is used.
                let other = ask_running_server(self.port, "/status").is_some_and(|a| a.contains(r#""ok":true"#));
                return if other { DroidStart::AlreadyRunning }
                       else { DroidStart::Failed { reason: format!("port {} is taken: {error}", self.port) } };
            }
        };
        let data = std::path::PathBuf::from(data_dir);
        let _ = std::fs::create_dir_all(&data);
        let log_file = data.join("server.log");
        let _ = std::fs::write(&log_file, "");
        let (quit, mut quit_asked) = tokio::sync::mpsc::unbounded_channel();
        let observer = Arc::new(HostObserver { log_file, listener: listener.clone(), quit });
        let config = ServiceConfig { listener: Some(socket), macros_file: data.join("macros.json"), speed: 150, reactions: true };
        let service = Service::start(config, observer, self.runtime.handle());
        *running = Some(Running { service, listener });
        // `/shutdown` over HTTP (droidctl stop) ends the service from inside.
        let slot = self.running.clone();
        self.runtime.spawn(async move {
            if quit_asked.recv().await.is_some() {
                let taken = slot.lock().unwrap().take();
                if let Some(Running { service, listener }) = taken {
                    service.stop().await;
                    listener.droid_changed(status_elsewhere(None));
                }
            }
        });
        DroidStart::Started
    }

    /// Stop the motors, close the link and stop serving. If the service runs elsewhere,
    /// ask that one to stop. Waits until it is done (a second or so): not for the main thread.
    pub fn stop(&self) {
        let taken = self.running.lock().unwrap().take();
        match taken {
            Some(Running { service, listener }) => {
                self.runtime.block_on(service.stop());
                listener.droid_changed(status_elsewhere(None));
            }
            None => { let _ = ask_running_server(self.port, "/shutdown"); }
        }
    }

    /// How things stand. Asks the other server when the service is not ours, which can take
    /// up to a second: not for the main thread.
    pub fn status(&self) -> DroidStatus {
        let here = self.running.lock().unwrap().as_ref().map(|r| r.service.status());
        match here {
            Some(status) => status_here(&status),
            None => status_elsewhere(ask_running_server(self.port, "/status")),
        }
    }

    /// Called by the app twice a second: start following with the device it was asked of
    /// (`droidctl device follow`), and clear up when it is over. Answers how it stands:
    /// "", "following", or "ended: why".
    pub fn follow_sync(&self) -> String {
        use crate::droid::follow;
        use crate::remote::devices;
        let home = remote_home();
        let mut current = self.following.lock().unwrap();
        if current.as_ref().is_some_and(|(key, run)| run.over() || !devices::follow_wanted(&home, key)) {
            if let Some((_, run)) = current.take() { run.stop() }
        }
        if current.is_none() {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            if let Some(device) = devices::list(&home, now).into_iter().find(|d| d.here && devices::follow_wanted(&home, &d.key)) {
                let service = self.running.lock().unwrap().as_ref().map(|r| r.service.clone());
                match service {
                    Some(service) if service.status().connected => {
                        let speed = crate::settings::Settings::new(home.join("config")).get_or("follow_speed", "90").parse().unwrap_or(90);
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

    /// Play the reaction for an event ("listening", "heard", "unheard"), whoever serves.
    pub fn notify(&self, event: String) {
        let service = self.running.lock().unwrap().as_ref().map(|r| r.service.clone());
        match service {
            // Like the HTTP route: only with a droid there to react.
            Some(service) => service.with_engine(move |engine, now| { if engine.connected() { let _ = engine.notify(&event, now); } }),
            None => {
                let port = self.port;
                self.runtime.spawn_blocking(move || { let _ = ask_running_server(port, &format!("/notify?event={event}")); });
            }
        }
    }
}

// ---- the ears ----

use crate::ears::machine::{self, Machine};

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum EarsPhase { Idle, Recording, Finishing }

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum CountdownKind { Silence, Escape, Limit }

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum QuietHow { Mute, Pause, Off }

/// Something the shell must do. Carried out in the order given.
#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum EarsEffect {
    /// Show or update the floating box. `dim`: placeholder text.
    ShowBox { text: String, dim: bool },
    HideBox,
    /// Loudness of the last chunk, for the level bars.
    Level { level: f32 },
    BoxCountdown { remaining: f64, total: f64, kind: CountdownKind },
    ClearCountdown,
    /// Take Esc as a system hot key, or give it back.
    HoldEscape { on: bool },
    /// Run the speech model and answer with `transcribed(job, …)`.
    Transcribe { job: u64, samples: Vec<f32> },
    /// Put `text` from one language into another (two-letter codes) and answer with
    /// `translated(job, …)`: the translation, or nothing when the text is not in `from`.
    Translate { job: u64, text: String, from: String, to: String },
    /// Silence the Mac's sound or pause what plays (`on`), or undo exactly that.
    QuietSound { on: bool, how: QuietHow },
    Copy { text: String },
    /// Put the text on the clipboard and press Cmd-V in the window in front. Never Return.
    Paste { text: String, app: String, known: bool },
    /// "Own" mode: hand the text to the handler and answer with `handler_answered(job, …)`.
    RunHandler { job: u64, text: String },
    /// The setup window asked for this transcription instead of a paste.
    Captured { text: String },
    /// The history has a new entry.
    HistoryChanged,
    /// Watch this push-to-talk key from now on (the setting changed outside the app).
    ApplyKey { name: String },
    /// Use this speech model from now on (the setting changed outside the app).
    ApplyModel { id: String },
    /// A setting changed: the menu shows stale values.
    SettingsChanged,
    Log { line: String },
}

/// How the ears are set up at start. The app fills this from the settings file, the
/// terminal program from its options.
#[derive(uniffi::Record, Clone, Debug)]
pub struct EarsOptions {
    /// The droid's names, the main one first.
    pub names: Vec<String>,
    pub wake: bool,
    /// "hold", "toggle" or "hybrid".
    pub press: String,
    pub pause: f64,
    pub max_length: f64,
    /// "mute", "pause" or "off".
    pub quiet: String,
    pub paste_elsewhere: bool,
    pub own_mode: bool,
    pub print_only: bool,
    /// Name of the push-to-talk key, as the shell understands it.
    pub key: String,
    /// Id of the speech model in use.
    pub model: String,
    /// The settings file: settings changed in the menu are saved there, and changes made to
    /// it from outside are picked up while running. None: neither.
    pub settings_path: Option<String>,
    pub replacements_path: Option<String>,
    pub history_path: Option<String>,
}

/// The settings as they are now, for the menu.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct EarsSettings {
    pub names: Vec<String>,
    pub wake: bool,
    pub pause: f64,
    pub quiet: QuietHow,
    pub paste_elsewhere: bool,
    pub own_mode: bool,
    pub key: String,
    pub model: String,
}

fn quiet_of(text: &str) -> machine::Quiet {
    match text { "pause" | "on" => machine::Quiet::Pause, "off" => machine::Quiet::Off, _ => machine::Quiet::Mute }
}
fn quiet_word(quiet: machine::Quiet) -> &'static str {
    match quiet { machine::Quiet::Mute => "mute", machine::Quiet::Pause => "pause", machine::Quiet::Off => "off" }
}
fn quiet_how(quiet: machine::Quiet) -> QuietHow {
    match quiet { machine::Quiet::Mute => QuietHow::Mute, machine::Quiet::Pause => QuietHow::Pause, machine::Quiet::Off => QuietHow::Off }
}
fn press_of(text: &str) -> machine::Press {
    match text { "hold" => machine::Press::Hold, "toggle" => machine::Press::Toggle, _ => machine::Press::Hybrid }
}
fn names_of(text: &str) -> Vec<String> {
    text.split(',').map(crate::text::normalize).filter(|n| !n.is_empty()).collect()
}

struct EarsState {
    machine: Machine,
    key: String,
    model: String,
    settings: Option<crate::settings::Settings>,
    /// When the settings file was last looked at, and what it looked like then.
    settings_checked: f64,
    settings_stamp: Option<std::time::SystemTime>,
    replacements_path: Option<String>,
}

/// The ears' decisions: the recording machine, with the settings file, the history and the
/// droid's reactions attached. The shell reports events and carries out the effects.
#[derive(uniffi::Object)]
pub struct EarsCore {
    state: Mutex<EarsState>,
    history: Arc<HistoryFile>,
    droid: Option<Arc<DroidHost>>,
}

impl EarsCore {
    /// Turn the machine's effects into the shell's, doing here what needs no shell: the
    /// history and the droid.
    fn out(&self, effects: Vec<machine::Effect>) -> Vec<EarsEffect> {
        use machine::Effect as E;
        let mut out = Vec::with_capacity(effects.len());
        for effect in effects {
            out.push(match effect {
                E::ShowBox { text, dim } => EarsEffect::ShowBox { text, dim },
                E::HideBox => EarsEffect::HideBox,
                E::Level { level } => EarsEffect::Level { level },
                E::BoxCountdown { remaining, total, kind } => EarsEffect::BoxCountdown {
                    remaining, total,
                    kind: match kind {
                        machine::Countdown::Silence => CountdownKind::Silence,
                        machine::Countdown::Escape => CountdownKind::Escape,
                        machine::Countdown::Limit => CountdownKind::Limit,
                    },
                },
                E::ClearCountdown => EarsEffect::ClearCountdown,
                E::HoldEscape { on } => EarsEffect::HoldEscape { on },
                E::Transcribe { job, samples, .. } => EarsEffect::Transcribe { job, samples },
                E::Translate { job, text, from, to } => EarsEffect::Translate { job, text, from, to },
                E::QuietSound { on, how } => EarsEffect::QuietSound { on, how: quiet_how(how) },
                E::Copy { text } => EarsEffect::Copy { text },
                E::Paste { text, app, known } => EarsEffect::Paste { text, app, known },
                E::RunHandler { job, text } => EarsEffect::RunHandler { job, text },
                E::Captured { text } => EarsEffect::Captured { text },
                E::Log { line } => EarsEffect::Log { line },
                E::Remember { text } => {
                    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
                    self.history.add(text, time);
                    EarsEffect::HistoryChanged
                }
                E::React { event } => {
                    if let Some(droid) = &self.droid { droid.notify(event.to_string()) }
                    continue;
                }
            });
        }
        out
    }

    fn save(state: &mut EarsState, key: &str, value: &str) {
        if let Some(settings) = &state.settings {
            let _ = settings.set(key, value);
            state.settings_stamp = std::fs::metadata(settings.path()).and_then(|m| m.modified()).ok();
        }
    }

    /// The settings file changed on disk (`droidctl ears …`): take over what is different.
    fn reload(state: &mut EarsState) -> Vec<EarsEffect> {
        let Some(settings) = &state.settings else { return vec![] };
        let stamp = std::fs::metadata(settings.path()).and_then(|m| m.modified()).ok();
        if stamp == state.settings_stamp { return vec![] }
        state.settings_stamp = stamp;
        let mut changed: Vec<String> = Vec::new();
        let mut effects = Vec::new();
        let config = &mut state.machine.config;

        let names = names_of(&settings.get_or("ears_names", "claudito"));
        if names != config.names { changed.push(format!("names {}", names.join(","))); config.names = names }
        let wake = settings.get_or("ears_wake", "on") != "off";
        if wake != config.wake { changed.push(format!("start by name {}", if wake { "on" } else { "off" })); config.wake = wake }
        let pause = settings.get_or("ears_pause", "2.5").parse::<f64>().unwrap_or(2.5).max(0.8);
        if pause != config.pause { changed.push(format!("pause {pause} s")); config.pause = pause }
        let press = press_of(&settings.get_or("ears_press", "hybrid"));
        if press != config.press { changed.push(format!("press {}", settings.get_or("ears_press", "hybrid"))); config.press = press }
        let paste_elsewhere = settings.get_or("ears_other", "paste") != "off";
        if paste_elsewhere != config.paste_elsewhere { changed.push(format!("other windows {}", if paste_elsewhere { "paste" } else { "off" })); config.paste_elsewhere = paste_elsewhere }
        let translate = machine::Translation::of(&settings.get_or("ears_translate", "off"));
        if translate != config.translate {
            changed.push(format!("translation {}", translate.as_ref().map_or("off".to_string(), machine::Translation::word)));
            config.translate = translate;
        }
        let own_mode = settings.get_or("ears_mode", "session") == "own";
        if own_mode != config.own_mode { changed.push(format!("mode {}", if own_mode { "own" } else { "session" })); config.own_mode = own_mode }
        let quiet = quiet_of(&settings.get_or("ears_media", "mute"));
        // Not while the sound is muted for a recording: it is picked up on the next look.
        if quiet != state.machine.config.quiet {
            if state.machine.set_quiet(quiet) { changed.push(format!("while recording {}", quiet_word(quiet))) } else { state.settings_stamp = None }
        }
        let key = settings.get_or("ears_key", "right_option");
        if key != state.key {
            changed.push(format!("key {key}"));
            state.key = key.clone();
            effects.push(EarsEffect::ApplyKey { name: key });
        }
        let model = settings.get_or("ears_model", "parakeet-v3");
        if model != state.model {
            changed.push(format!("speech model {model}"));
            state.model = model.clone();
            effects.push(EarsEffect::ApplyModel { id: model });
        }
        if !changed.is_empty() {
            effects.push(EarsEffect::Log { line: format!("settings changed outside the app: {}", changed.join(" · ")) });
            effects.push(EarsEffect::SettingsChanged);
        }
        effects
    }
}

#[uniffi::export]
impl EarsCore {
    #[uniffi::constructor]
    pub fn new(options: EarsOptions, droid: Option<Arc<DroidHost>>) -> Arc<Self> {
        let config = machine::Config {
            names: options.names.iter().map(|n| crate::text::normalize(n)).filter(|n| !n.is_empty()).collect(),
            wake: options.wake,
            press: press_of(&options.press),
            pause: options.pause,
            max_length: options.max_length,
            quiet: quiet_of(&options.quiet),
            paste_elsewhere: options.paste_elsewhere,
            own_mode: options.own_mode,
            print_only: options.print_only,
            translate: None,
        };
        let replacements = options.replacements_path.as_deref().map_or_else(crate::text::Replacements::empty, crate::text::Replacements::load);
        let settings = options.settings_path.map(crate::settings::Settings::new);
        // Not among the options a start is given: read where it is kept.
        let mut config = config;
        config.translate = settings.as_ref().and_then(|s| machine::Translation::of(&s.get_or("ears_translate", "off")));
        let settings_stamp = settings.as_ref().and_then(|s| std::fs::metadata(s.path()).and_then(|m| m.modified()).ok());
        Arc::new(Self {
            state: Mutex::new(EarsState { machine: Machine::new(config, replacements), key: options.key, model: options.model,
                                          settings, settings_checked: f64::NEG_INFINITY, settings_stamp,
                                          replacements_path: options.replacements_path.clone() }),
            history: HistoryFile::open(options.history_path),
            droid,
        })
    }

    // ---- what happened ----

    /// One chunk from the microphone: 16 kHz, mono. `now`: seconds on a clock that never jumps.
    pub fn audio(&self, samples: Vec<f32>, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.audio(&samples, now);
        self.out(effects)
    }

    /// Ten times a second, whether sound arrives or not.
    pub fn tick(&self, now: f64) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        let mut extra = Vec::new();
        if now - state.settings_checked >= 1.0 {
            state.settings_checked = now;
            extra = Self::reload(&mut state);
        }
        let effects = state.machine.tick(now);
        drop(state);
        let mut out = self.out(effects);
        out.extend(extra);
        out
    }

    pub fn key_down(&self, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.key_down(now);
        self.out(effects)
    }

    pub fn key_up(&self, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.key_up(now);
        self.out(effects)
    }

    /// Esc was pressed. It only means something while recording.
    pub fn escape(&self, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.escape(now);
        self.out(effects)
    }

    /// A saved prompt was picked in the box: it goes where the words would have gone, and
    /// the recording is thrown away. Only while recording.
    pub fn instead(&self, text: String, front_app: Option<String>, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.instead(&text, front_app.as_deref(), now);
        self.out(effects)
    }

    /// The menu's "Start recording / Stop and paste".
    pub fn toggle(&self, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.toggle(now);
        self.out(effects)
    }

    /// The speech model finished a job. `front_app`: bundle id of the app in front right now.
    pub fn transcribed(&self, job: u64, text: String, front_app: Option<String>, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.transcribed(job, &text, front_app.as_deref(), now);
        self.out(effects)
    }

    /// The translator is done: the translation, or nothing when the words were not in the
    /// language to translate from or it could not be done.
    pub fn translated(&self, job: u64, text: Option<String>, front_app: Option<String>, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.translated(job, text.as_deref(), front_app.as_deref(), now);
        self.out(effects)
    }

    /// "Own" mode: the handler is done; `answer` is what it printed.
    pub fn handler_answered(&self, job: u64, answer: String, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.handler_answered(job, &answer, now);
        self.out(effects)
    }

    // ---- settings changed in the menu ----

    /// A new main name. The other names stay only when the main one did not change.
    pub fn set_name(&self, name: String) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        if !state.machine.set_name(&name) { return vec![] }
        let clean = state.machine.config.names[0].clone();
        Self::save(&mut state, "ears_names", &clean);
        vec![EarsEffect::Log { line: format!("setting: name {clean}") }, EarsEffect::SettingsChanged]
    }

    pub fn set_wake(&self, on: bool) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        state.machine.config.wake = on;
        Self::save(&mut state, "ears_wake", if on { "on" } else { "off" });
        vec![EarsEffect::Log { line: format!("setting: start by name {}", if on { "on" } else { "off" }) }, EarsEffect::SettingsChanged]
    }

    pub fn set_pause(&self, seconds: f64) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        state.machine.config.pause = seconds;
        Self::save(&mut state, "ears_pause", &format!("{seconds}"));
        vec![EarsEffect::Log { line: format!("setting: pause {seconds:?} s") }, EarsEffect::SettingsChanged]
    }

    /// "mute", "pause" or "off". Nothing happens while a recording runs.
    pub fn set_quiet(&self, mode: String) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        if !state.machine.set_quiet(quiet_of(&mode)) { return vec![] }
        Self::save(&mut state, "ears_media", &mode);
        vec![EarsEffect::Log { line: format!("setting: while recording {mode}") }, EarsEffect::SettingsChanged]
    }

    /// The shell watches another key now: remember it.
    pub fn set_key(&self, name: String) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        state.key = name.clone();
        Self::save(&mut state, "ears_key", &name);
        vec![EarsEffect::Log { line: format!("setting: key {name}") }, EarsEffect::SettingsChanged]
    }

    /// Another speech model is loaded and in use: remember it.
    pub fn set_model(&self, id: String, name: String) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        if state.model == id { return vec![] }
        state.model = id.clone();
        Self::save(&mut state, "ears_model", &id);
        vec![EarsEffect::Log { line: format!("setting: speech model {name}") }, EarsEffect::SettingsChanged]
    }

    /// The "wrong => right" rules in the replacements file, in order.
    pub fn replacement_rules(&self) -> Vec<ReplacementRule> {
        let state = self.state.lock().unwrap();
        let text = state.replacements_path.as_deref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        crate::text::replacement_pairs(&text).into_iter().map(|(wrong, right)| ReplacementRule { wrong, right }).collect()
    }

    /// Write these rules to the replacements file (its "#" lines stay) and use them from
    /// the next transcription on. Answers how many rules are in use now; -1 when the file
    /// could not be written — the old rules then stay.
    pub fn save_replacement_rules(&self, rules: Vec<ReplacementRule>) -> i32 {
        let mut state = self.state.lock().unwrap();
        let Some(path) = state.replacements_path.clone() else { return -1 };
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let pairs: Vec<(String, String)> = rules.into_iter().map(|r| (r.wrong, r.right)).collect();
        let text = crate::text::replacements_text(&old, &pairs);
        let temporary = format!("{path}.tmp{}", std::process::id());
        if std::fs::write(&temporary, &text).and_then(|_| std::fs::rename(&temporary, &path)).is_err() {
            let _ = std::fs::remove_file(&temporary);
            return -1;
        }
        state.machine.replacements = crate::text::Replacements::parse(&text);
        state.machine.replacements.len() as i32
    }

    /// Save any other setting (setup_done).
    pub fn save_setting(&self, key: String, value: String) {
        let mut state = self.state.lock().unwrap();
        Self::save(&mut state, &key, &value);
    }

    /// The setup window takes the next transcriptions instead of a paste.
    pub fn set_capture(&self, on: bool) { self.state.lock().unwrap().machine.set_capture(on) }

    /// False while there is no speech model to listen with.
    pub fn set_can_transcribe(&self, on: bool) { self.state.lock().unwrap().machine.set_can_transcribe(on) }

    // ---- how things are ----

    pub fn phase(&self) -> EarsPhase {
        match self.state.lock().unwrap().machine.phase() {
            machine::Phase::Idle => EarsPhase::Idle,
            machine::Phase::Recording => EarsPhase::Recording,
            machine::Phase::Finishing => EarsPhase::Finishing,
        }
    }

    /// The name starts a recording.
    pub fn listening(&self) -> bool { self.state.lock().unwrap().machine.listening() }

    pub fn settings(&self) -> EarsSettings {
        let state = self.state.lock().unwrap();
        let config = &state.machine.config;
        EarsSettings {
            names: config.names.clone(), wake: config.wake, pause: config.pause, quiet: quiet_how(config.quiet),
            paste_elsewhere: config.paste_elsewhere, own_mode: config.own_mode, key: state.key.clone(), model: state.model.clone(),
        }
    }

    pub fn history(&self) -> Arc<HistoryFile> { self.history.clone() }
}

// ---- the droid's controls (the app's Droid window) ----

/// One sound button.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SoundButton {
    pub bank: u8,
    pub track: u8,
    /// The user's name for it, else its number, else "?" for an untested slot.
    pub label: String,
    /// False for the untested slots after the known sounds; they may be silent.
    pub known: bool,
    pub hint: String,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SoundBank {
    pub name: String,
    /// "bank 1 · 4 sounds"
    pub meta: String,
    pub sounds: Vec<SoundButton>,
}

/// Everything the Droid window shows.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DroidPanel {
    pub state: DroidState,
    /// True when the service runs inside this app.
    pub here: bool,
    /// Personality the droid reported; -1: not yet.
    pub chip: i32,
    /// "Dark Blue chip · Scoundrel"; empty while unknown.
    pub personality: String,
    pub left: u8,
    pub right: u8,
    pub head: u8,
    /// -1: not set yet.
    pub volume: i32,
    /// Motor header byte, "00" or "42".
    pub flag: String,
    /// Bank and track of the sound played last.
    pub bank: u8,
    pub track: u8,
    pub moving: bool,
    /// Name of the macro running now.
    pub macro_name: Option<String>,
    pub banks: Vec<SoundBank>,
    /// Saved macros, in the order they were created.
    pub macros: Vec<DroidMacro>,
}

/// A saved macro.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DroidMacro {
    pub name: String,
    /// Its steps as text, in either form of the macro language.
    pub steps: String,
    /// "3.2 s · wheels, head, sound", or what is wrong with the steps.
    pub summary: String,
    /// A reaction to something Claude does (its name starts with "notify-").
    pub reaction: bool,
}

/// A macro's length and what it uses, in a few words; or what is wrong with it.
fn macro_summary(steps: &str) -> String {
    use crate::droid::macros::{parse_steps, MacroAction, TimedAction};
    match parse_steps(steps) {
        Err(error) => format!("⚠ {}", error.0),
        Ok(actions) => {
            let length = actions.iter().map(TimedAction::end).fold(0.0, f64::max) / 1000.0;
            let mut uses = Vec::new();
            if actions.iter().any(|a| matches!(a.action, MacroAction::Move('w' | 's' | 'a' | 'd', ..))) { uses.push("wheels") }
            if actions.iter().any(|a| matches!(a.action, MacroAction::Move('q' | 'e', ..) | MacroAction::Center(_))) { uses.push("head") }
            if actions.iter().any(|a| matches!(a.action, MacroAction::Sound(..))) { uses.push("sound") }
            format!("{length:.1} s · {}", uses.join(", "))
        }
    }
}

fn percent_encode(text: &str) -> String { text.bytes().map(|b| format!("%{b:02X}")).collect() }

impl DroidHost {
    /// Ask the droid service — ours, or the one that holds the port — and read its JSON.
    /// Blocks for a moment (up to a second when the service is not ours).
    fn call(&self, path: &str) -> Option<serde_json::Value> {
        let service = self.running.lock().unwrap().as_ref().map(|r| r.service.clone());
        let body = match service {
            Some(service) => self.runtime.block_on(service.request(path)).map(|response| response.body),
            None => ask_running_server(self.port, path),
        }?;
        serde_json::from_str(&body).ok()
    }

    /// The error a call answered with; empty when it went well.
    fn problem(answer: Option<serde_json::Value>) -> String {
        match answer {
            None => "the droid service is not running".into(),
            Some(value) if value["ok"] == true => String::new(),
            Some(value) => value["error"].as_str().unwrap_or("it did not work").to_string(),
        }
    }
}

#[uniffi::export]
impl DroidHost {
    /// What the Droid window shows right now. Not for the main thread.
    pub fn panel(&self) -> DroidPanel {
        let here = self.running.lock().unwrap().is_some();
        let status = self.call("/status");
        let number = |key: &str, default: i64| status.as_ref().and_then(|s| s[key].as_i64()).unwrap_or(default);
        let state = match &status {
            Some(s) if s["connected"] == true => DroidState::Connected,
            Some(s) if s["bluetooth"] == "off" => {
                // The HTTP API says "off" for everything that is not on; our own service knows more.
                if here { self.status().state } else { DroidState::BluetoothOff }
            }
            Some(s) if s["ok"] == true => DroidState::Looking,
            _ => DroidState::Off,
        };
        let chip = number("chip", -1) as i32;
        let names: std::collections::BTreeMap<String, String> = self.call("/sound/names")
            .and_then(|answer| serde_json::from_value(answer["names"].clone()).ok()).unwrap_or_default();
        let banks = crate::droid::sounds::layout(chip, &names).into_iter().map(|bank| SoundBank {
            name: bank.name.to_string(),
            meta: bank.meta,
            sounds: bank.sounds.into_iter().map(|s| SoundButton { bank: s.bank, track: s.track, label: s.label, known: s.known, hint: s.hint }).collect(),
        }).collect();
        DroidPanel {
            state, here, chip,
            personality: crate::droid::sounds::personality_label(chip, number("affiliation", -1) as i32),
            left: number("left", 150) as u8, right: number("right", 150) as u8, head: number("head", 150) as u8,
            volume: number("volume", -1) as i32,
            flag: status.as_ref().and_then(|s| s["flag"].as_str()).unwrap_or("00").to_string(),
            bank: number("bank", 0) as u8, track: number("track", 0) as u8,
            moving: status.as_ref().is_some_and(|s| s["moving"] == true),
            macro_name: status.as_ref().and_then(|s| s["macro"].as_str()).map(String::from),
            banks,
            macros: self.call("/macros").and_then(|answer| answer["macros"].as_array().cloned()).unwrap_or_default().iter()
                .filter_map(|item| Some((item["name"].as_str()?.to_string(), item["steps"].as_str()?.to_string())))
                .map(|(name, steps)| DroidMacro { summary: macro_summary(&steps), reaction: name.starts_with("notify-"), name, steps })
                .collect(),
        }
    }

    /// Keep moving in a direction (w s a d wheels, q e head) for the next 0.6 s. The window
    /// repeats this while a button or key is held, so the droid stops by itself when the
    /// window stops asking — whatever the reason.
    pub fn drive(&self, direction: String) -> String {
        Self::problem(self.call(&format!("/move?dir={direction}&ms=600")))
    }

    /// Stop all motors and any macro.
    pub fn halt(&self) -> String { Self::problem(self.call("/stop")) }

    /// Turn the head back to the middle.
    pub fn center_head(&self) -> String { Self::problem(self.call("/center")) }

    pub fn play_sound(&self, bank: u8, track: u8) -> String {
        Self::problem(self.call(&format!("/sound?bank={bank}&track={track}")))
    }

    /// Speed 0-255 of the motors given; the others stay as they are.
    pub fn set_speeds(&self, left: Option<u8>, right: Option<u8>, head: Option<u8>) -> String {
        let parts: Vec<String> = [("left", left), ("right", right), ("head", head)].iter()
            .filter_map(|(name, value)| value.map(|v| format!("{name}={v}"))).collect();
        if parts.is_empty() { return String::new() }
        Self::problem(self.call(&format!("/speed?{}", parts.join("&"))))
    }

    /// 0-100.
    pub fn set_volume(&self, level: u8) -> String { Self::problem(self.call(&format!("/volume?v={}", level.min(100)))) }

    /// The motor header byte of the drive commands: "00" (the one that works) or "42".
    pub fn set_motor_flag(&self, flag: String) -> String { Self::problem(self.call(&format!("/flag?v={flag}"))) }

    /// Give a sound a name of your own; an empty name takes it away again.
    pub fn name_sound(&self, chip: i32, bank: u8, track: u8, name: String) -> String {
        Self::problem(self.call(&format!("/sound/name?chip={chip}&bank={bank}&track={track}&name={}", percent_encode(name.trim()))))
    }

    /// What is wrong with these macro steps; empty when they are fine. Needs no droid.
    pub fn check_macro(&self, steps: String) -> String {
        crate::droid::macros::parse_steps(&steps).err().map_or(String::new(), |error| error.0)
    }

    /// Length and lanes of these steps, or what is wrong with them.
    pub fn describe_macro(&self, steps: String) -> String { macro_summary(&steps) }

    /// Run a saved macro.
    pub fn run_macro(&self, name: String) -> String {
        Self::problem(self.call(&format!("/macro/run?name={}", percent_encode(&name))))
    }

    /// Run steps without saving them.
    pub fn try_macro(&self, steps: String) -> String {
        Self::problem(self.call(&format!("/macro/run?steps={}", percent_encode(&steps))))
    }

    /// Save a macro, or replace the one with this name.
    pub fn save_macro(&self, name: String, steps: String) -> String {
        Self::problem(self.call(&format!("/macro/save?name={}&steps={}", percent_encode(&name), percent_encode(&steps))))
    }

    pub fn delete_macro(&self, name: String) -> String {
        Self::problem(self.call(&format!("/macro/delete?name={}", percent_encode(&name))))
    }
}

// ---- the macro timeline editor ----

use crate::droid::timeline::{Kind, Lane, Step, Timeline, Undo};

/// A block on the timeline, ready to draw.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MacroBlock {
    pub id: u32,
    /// fw bk sl sr rt · hl hr hc · snd
    pub kind: String,
    /// 0 wheels, 1 head, 2 sound.
    pub lane: u8,
    pub label: String,
    /// One sign, for a block too narrow for its label.
    pub short: String,
    pub hint: String,
    pub start_ms: f64,
    /// How long it lasts; for a "return", as long as the wheel moves it undoes.
    pub length_ms: f64,
    /// True for a move: its length can be set by dragging its right edge.
    pub resizable: bool,
    /// It breaks a rule: drawn red.
    pub clash: bool,
    /// Speed 0-255; None: the speed slider's.
    pub speed: Option<u8>,
    pub bank: u8,
    /// Sound number, counted from 1.
    pub number: u8,
    /// "return": percent of the way back; None: 100.
    pub percent: Option<f64>,
}

/// Something that can be chosen: its word in macro text, and what to call it.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MacroChoice {
    pub kind: String,
    pub label: String,
}

/// The timeline as it is now.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MacroTimeline {
    pub blocks: Vec<MacroBlock>,
    pub total_ms: f64,
    /// How many seconds of ruler to draw.
    pub seconds: u32,
    /// The macro as text, as it would be saved.
    pub text: String,
    /// Why it cannot be played or saved as it is; empty when it can.
    pub problem: String,
    /// There is a change to take back / to do again.
    pub can_undo: bool,
    pub can_redo: bool,
}

/// The timeline editor: blocks on three lanes, with the editor's rules applied on every
/// change. Each call answers with the timeline as it is afterwards.
#[derive(uniffi::Object)]
pub struct MacroEditor(Mutex<Editing>);

/// The timeline, and what it looked like before each change.
struct Editing {
    timeline: Timeline,
    undo: Undo,
    /// The clock the undo steps are timed by.
    born: std::time::Instant,
}

impl MacroEditor {
    fn view(editing: &Editing) -> MacroTimeline {
        let timeline = &editing.timeline;
        let clashes = timeline.clashes();
        let total = timeline.total();
        MacroTimeline {
            blocks: timeline.blocks.iter().map(|b| MacroBlock {
                id: b.id,
                kind: b.kind.token().to_string(),
                lane: match b.kind.lane() { Lane::Wheels => 0, Lane::Head => 1, Lane::Sound => 2 },
                label: timeline.label(b),
                // A sound is told apart by its number; its lane and colour say it is a sound.
                short: if b.kind == Kind::Sound { format!("{}.{}", b.bank, b.num) } else { b.kind.glyph().to_string() },
                hint: timeline.hint(b),
                start_ms: b.start,
                length_ms: timeline.length(b),
                resizable: b.kind.is_move(),
                clash: clashes.contains(&b.id),
                speed: b.speed,
                bank: b.bank,
                number: b.num,
                percent: b.pct,
            }).collect(),
            total_ms: total,
            seconds: ((total / 1000.0).ceil() as u32 + 3).max(6),
            text: timeline.text(),
            problem: timeline.problem().to_string(),
            can_undo: editing.undo.can_undo(),
            can_redo: editing.undo.can_redo(),
        }
    }
    /// Make a change and remember what was there before, so it can be taken back.
    fn edit<T>(&self, step: Step, change: impl FnOnce(&mut Timeline) -> T) -> (T, MacroTimeline) {
        let mut editing = self.0.lock().unwrap();
        let before = editing.timeline.blocks.clone();
        let answer = change(&mut editing.timeline);
        let now = editing.born.elapsed().as_secs_f64();
        let Editing { timeline, undo, .. } = &mut *editing;
        undo.record(before, &timeline.blocks, step, now);
        (answer, Self::view(&editing))
    }
    fn change(&self, step: Step, change: impl FnOnce(&mut Timeline)) -> MacroTimeline { self.edit(step, change).1 }
}

#[uniffi::export]
impl MacroEditor {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(Editing { timeline: Timeline::new(), undo: Undo::default(), born: std::time::Instant::now() })))
    }

    pub fn timeline(&self) -> MacroTimeline { Self::view(&self.0.lock().unwrap()) }

    /// Start over from a macro's text, in either form.
    pub fn load(&self, text: String) -> MacroTimeline { self.change(Step::Other, |t| t.load(&text)) }
    /// Open another macro for editing: as `load`, and what was there before can no longer
    /// be brought back — under the other macro's name it would be saved over that macro.
    pub fn open(&self, text: String) -> MacroTimeline {
        let mut editing = self.0.lock().unwrap();
        editing.timeline.load(&text);
        editing.undo.reset();
        Self::view(&editing)
    }
    pub fn clear(&self) -> MacroTimeline { self.change(Step::Other, Timeline::clear) }

    /// The id of the new block comes back; it goes after the last one of its lane.
    pub fn add(&self, kind: String) -> u32 {
        let Some(kind) = Kind::from_token(&kind) else { return 0 };
        self.edit(Step::Other, |t| t.add(kind)).0
    }
    /// A copy right after the block; 0 when there is no such block.
    pub fn duplicate(&self, id: u32) -> u32 { self.edit(Step::Other, |t| t.duplicate(id)).0.unwrap_or(0) }
    pub fn delete(&self, id: u32) -> MacroTimeline { self.change(Step::Other, |t| t.delete(id)) }

    /// Dragging: when the block starts, in ms. Snapped to 50 ms, kept within 0 to 120 s.
    pub fn move_to(&self, id: u32, start_ms: f64) -> MacroTimeline { self.change(Step::Move(id), |t| t.move_to(id, start_ms)) }
    /// The arrow keys: earlier (negative) or later by so many snap steps.
    pub fn nudge(&self, id: u32, steps: i32) -> MacroTimeline { self.change(Step::Move(id), |t| t.nudge(id, steps)) }
    /// Dragging the right edge: how long a move lasts, in ms. Snapped, 0.1 to 10 s.
    pub fn resize(&self, id: u32, length_ms: f64) -> MacroTimeline { self.change(Step::Resize(id), |t| t.resize(id, length_ms)) }

    /// Another action on the same lane.
    pub fn set_kind(&self, id: u32, kind: String) -> MacroTimeline {
        self.change(Step::Other, |t| if let Some(kind) = Kind::from_token(&kind) { t.set_kind(id, kind) })
    }
    pub fn set_speed(&self, id: u32, speed: Option<u8>) -> MacroTimeline { self.change(Step::Speed(id), |t| t.set_speed(id, speed)) }
    pub fn set_sound(&self, id: u32, bank: u8, number: u8) -> MacroTimeline { self.change(Step::Sound(id), |t| t.set_sound(id, bank, number)) }
    pub fn set_percent(&self, id: u32, percent: Option<f64>) -> MacroTimeline { self.change(Step::Percent(id), |t| t.set_percent(id, percent)) }

    /// A drag ended: what comes next is a new step to take back.
    pub fn settle(&self) { self.0.lock().unwrap().undo.settle() }
    /// Take the last change back. Nothing happens when there is none.
    pub fn undo(&self) -> MacroTimeline {
        let mut editing = self.0.lock().unwrap();
        let Editing { timeline, undo, .. } = &mut *editing;
        undo.undo(&mut timeline.blocks);
        Self::view(&editing)
    }
    /// Do again what was taken back.
    pub fn redo(&self) -> MacroTimeline {
        let mut editing = self.0.lock().unwrap();
        let Editing { timeline, undo, .. } = &mut *editing;
        undo.redo(&mut timeline.blocks);
        Self::view(&editing)
    }

    /// The actions a block of this kind can be changed into (the ones on its lane).
    pub fn choices(&self, kind: String) -> Vec<MacroChoice> {
        let Some(kind) = Kind::from_token(&kind) else { return vec![] };
        Kind::ALL.into_iter().filter(|k| k.lane() == kind.lane())
            .map(|k| MacroChoice { kind: k.token().to_string(), label: k.words().to_string() }).collect()
    }

    /// The sound banks, by number.
    pub fn banks(&self) -> Vec<String> { crate::droid::sounds::BANK_NAMES.iter().map(|n| n.to_string()).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_macro_is_summed_up_in_a_few_words() {
        assert_eq!(macro_summary("sr:3000:150+snd:1:3,wait:500,hl:800"), "4.3 s · wheels, head, sound");
        assert_eq!(macro_summary("snd:0:0+hl:450,hr:900,hc"), "2.9 s · head, sound");
        assert_eq!(macro_summary("hl:400@0,hc@1000"), "2.5 s · head");
        assert_eq!(macro_summary("fw"), "⚠ fw needs a time between 0.001 and 10 seconds");
    }

    #[test]
    fn everything_in_a_query_is_encoded() {
        assert_eq!(percent_encode("a+b c"), "%61%2B%62%20%63");
        assert_eq!(crate::droid::engine::percent_decode(&percent_encode("café + más, snd:1:3@0")).unwrap(), "café + más, snd:1:3@0");
    }
}

//! Phones that are a screen, a voice, ears and eyes: the Mac's side and the phone's side.

use pair_kit::RemotePairing;
use relay_kit::{ask_item, ask_reply, remote_home, user_home, AskItem, AskReply, SessionLabel};
use std::sync::Arc;

// ---- devices: phones that are a screen, a voice, ears and eyes ----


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

impl From<DeviceStatus> for phone_link::wire::DeviceState {
    fn from(s: DeviceStatus) -> Self {
        // What the app speaks is added by the link itself, on every connection.
        Self { model: s.model, battery: s.battery, charging: s.charging, front: s.front, camera: s.camera, microphone: s.microphone, messages: s.messages, following: s.following, ..Default::default() }
    }
}

impl From<phone_link::wire::DeviceState> for DeviceStatus {
    fn from(s: phone_link::wire::DeviceState) -> Self {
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
    /// Droid Eyes on it is older or newer than this Droid Ears, and which one to update, in
    /// a sentence; empty when they speak alike (or it never connected since it was paired).
    pub version_note: String,
}

/// The devices paired with this Mac, those that are there first.
#[uniffi::export]
pub fn devices_list(now: f64) -> Vec<DeviceItem> {
    phone_link::devices::list(&remote_home(), now).into_iter().map(|d| DeviceItem {
        // Known only once it connected: a phone paired and never seen says nothing yet.
        version_note: if d.state.model.is_empty() { String::new() } else { phone_link::wire::mac_note(d.state.protocol) },
        key: d.key, fingerprint: d.fingerprint, name: d.name, place: d.place, here: d.here, status: d.state.into(),
        asks: d.asks, notices: d.notices, look: d.look, listen: d.listen,
    }).collect()
}

/// Where a device stands and what this Mac shows on it and asks of it.
#[uniffi::export]
pub fn device_set(fingerprint: String, place: String, asks: bool, notices: bool, look: bool, listen: bool) -> bool {
    phone_link::devices::set(&remote_home(), &fingerprint, |p| {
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
    /// Said with the phone's Talk button: the words go back to the phone, to no session.
    pub dictation: bool,
}

/// What was said to the devices and is whole: taken once.
#[uniffi::export]
pub fn devices_said() -> Vec<DeviceSaid> {
    let home = remote_home();
    let peers = pair_net::keys::Peers::load(&home);
    phone_link::devices::take_said(&home).into_iter().map(|said| {
        let peer = peers.list.iter().find(|p| p.key == said.key);
        DeviceSaid {
            name: peer.map(|p| p.name.clone()).unwrap_or_default(), place: peer.map(|p| p.place.clone()).unwrap_or_default(),
            samples: said.sound.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0).collect(),
            key: said.key, id: said.id, dictation: said.dictation,
        }
    }).collect()
}

/// Give a device the words of what was said with its Talk button, or why there are none.
#[uniffi::export]
pub fn device_dictated(key: String, id: String, text: String, problem: String) -> bool {
    phone_link::devices::send(&remote_home(), &key, &phone_link::wire::Message::Dictated { id, text, problem }).is_ok()
}

/// Show on a device what the Mac understood, while the user speaks to it.
#[uniffi::export]
pub fn device_words(key: String, id: String, text: String) -> bool {
    phone_link::devices::send(&remote_home(), &key, &phone_link::wire::Message::Words { id, text }).is_ok()
}

/// Show text on a device, by its key. No waiting: for the app's own notices. `notice`: what
/// it tells of ("info", "error", …): a passing notice over the screen; empty: text to read,
/// shown in place of the home screen.
#[uniffi::export]
pub fn device_show(key: String, title: String, text: String, seconds: u32, notice: String) -> bool {
    let id = phone_link::devices::new_id();
    phone_link::devices::send(&remote_home(), &key, &phone_link::wire::Message::Show { id, title, text, seconds, notice, session: String::new() }).is_ok()
}

/// Have a device say something, by its key. No waiting.
#[uniffi::export]
pub fn device_speak(key: String, text: String) -> bool {
    let id = phone_link::devices::new_id();
    phone_link::devices::send(&remote_home(), &key, &phone_link::wire::Message::Speak { id, text }).is_ok()
}

/// Tell the devices that are there what Claude did (one of the reactions the hooks leave).
/// Answers how many were told.
#[uniffi::export]
pub fn devices_notice(event: String, session: SessionLabel) -> u32 {
    let info = relay_core::session::SessionInfo { title: session.title, cwd: session.cwd, branch: session.branch, ..Default::default() };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    phone_link::devices::notify(&remote_home(), &event, &info, now) as u32
}

/// What became of something said to a phone.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceHanded {
    /// The session it went to; empty when it went nowhere.
    pub session: String,
    /// Why it went nowhere; empty when it went.
    pub problem: String,
    /// Claude was working there: it waits on this Mac and goes once the session is idle.
    pub waits: bool,
}

/// Hand what was said to a phone after its name on: to the home session while it is on,
/// else to the session phones talk to. Not for the main thread.
#[uniffi::export]
pub fn device_said(key: String, name: String, place: String, text: String) -> DeviceHanded {
    match phone_link::devices::hand_said(&remote_home(), &user_home(), &key, &name, &place, &text) {
        Ok(handed) => DeviceHanded { session: handed.session, problem: String::new(), waits: handed.waits },
        Err(problem) => DeviceHanded { session: String::new(), problem, waits: false },
    }
}

/// What the Mac wants of the device, or what became of the connection.
#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum DeviceEvent {
    Connected { mac: String },
    Disconnected { why: String },
    Ask { ask: AskItem },
    Cancel { id: String },
    /// Text to show. `notice` non-empty ("done", "idle", "error", "question", "permission",
    /// "info"): a passing notice, shown over the screen for a moment, about `session` (Claude
    /// Code's id; empty: none known). Empty: text to read, in place of the home screen.
    Show { id: String, title: String, text: String, seconds: u32, notice: String, session: String },
    Speak { id: String, text: String },
    /// A piece of the Mac's voice for what is said (`id`): 16-bit mono samples at `rate`,
    /// little-endian, in order from `index` 0; `last` ends it.
    Voice { id: String, index: u32, last: bool, rate: u32, sound: Vec<u8> },
    Look { id: String, camera: String },
    Words { id: String, text: String },
    Follow { on: bool },
    /// The names the device answers to, and how long a quiet ends what is said after one
    /// (seconds, the Mac's own pause; 0: not told).
    Names { names: Vec<String>, pause: f32 },
    Watch { on: bool },
    /// `home`: the home session's name while the Mac keeps one switched on, also while it is
    /// not running (then none of `sessions` is `home`); empty: off, or an older Mac.
    /// `relays`: the Mac passes on what is written through the home session (`tell_via_home`);
    /// false: an older Mac, and the pick of another session is not offered.
    /// `terminal`: the Mac runs the home session in a terminal of its own, which can be shown
    /// here (`terminal_open`); false: an older Mac, and only its conversation is shown.
    /// `lenses`: the Mac rewrites what is written for the home session with lenses
    /// (`rewrite`); false: an older Mac, and none is offered.
    /// `reminders`: the Mac takes Done and Snooze on the home session's reminders
    /// (`reminder_done`, `reminder_snooze`) and ticked tasks (`task_done`).
    Sessions { sessions: Vec<DeviceSession>, home: String, relays: bool, terminal: bool, lenses: bool, reminders: bool },
    /// The home session's next reminder (its text, and when: seconds since 1970; empty and 0:
    /// none), those that ring now (an alarm is shown as a card that stays until answered), and
    /// the open tasks of its tasks.md. Again whenever any of it changes.
    Reminders { next: String, next_at: f64, ringing: Vec<DeviceReminder>, tasks: Vec<String> },
    /// What came of a `rewrite`: the text after the language lens (empty without one) and
    /// the text to send (`last`); or, in `error`, why nothing came of it.
    Rewritten { id: String, language: String, last: String, error: String },
    /// What the home session's terminal wrote, while it is open here: bytes for the terminal
    /// to show as they are. `reset`: clear the screen first. `running`: its Claude runs.
    /// `cols`, `rows`: the terminal's size on the Mac now.
    Terminal { reset: bool, data: Vec<u8>, running: bool, cols: u16, rows: u16 },
    Told { id: String, session: String, problem: String, waits: bool },
    Dictated { id: String, text: String, problem: String },
    Lines { session: String, lines: Vec<DeviceLine> },
    /// The Mac's recent project folders, for a new session; or none, and why.
    Folders { folders: Vec<DeviceFolder>, problem: String },
    /// What became of starting a new session: its id (empty until Claude runs) and its
    /// folder's name, or why there is none.
    Started { id: String, session: String, title: String, problem: String },
    /// A recording could not be sent whole and was let go, and why: it never reaches the Mac.
    Lost { id: String, why: String },
    /// What the Mac speaks, once per connection, and the banner the phone shows for it: empty
    /// when they speak alike, else which app is older and is to be updated.
    Mac { protocol: u32, app: String, banner: String },
}

/// A reminder of the home session that rings now.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceReminder {
    pub id: String,
    pub text: String,
    /// An alarm: a card that stays, with a sound; else a passing notice.
    pub alarm: bool,
    /// When it rang, seconds since 1970 by the Mac's clock.
    pub rang: f64,
    /// "missed at today 09:00" when it rang late; empty: on time.
    pub missed: String,
}

/// A project folder on the Mac that a new session can be started in.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceFolder {
    /// In full: what is sent back to start one there.
    pub path: String,
    pub name: String,
    /// The Claude Code profile Claude starts with there ("personal"); empty for the default
    /// one. Only shown: the Mac decides it, from its own list.
    pub profile: String,
}

/// One thing said in a session: by the user, or by Claude.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceLine {
    pub user: bool,
    pub text: String,
    /// The lenses that rewrote the user's words ("English · Software engineer"); empty: none.
    pub lenses: String,
}

/// One Claude session on the Mac, as a phone shows it.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceSession {
    pub id: String,
    pub title: String,
    pub line: String,
    /// "idle", "busy", …
    pub status: String,
    /// Why no message can be sent to it right now; empty when one can.
    pub why_not: String,
    /// What is said aloud to this phone goes to this one.
    pub chosen: bool,
    /// A question or a permission of it waits for the user.
    pub waiting: bool,
    /// Seconds since 1970 of its last change, by the Mac's clock; 0: not known.
    pub since: f64,
    /// Its subagents that still run: it is busy while any does.
    pub agents: u32,
    /// The home session: shown first, with a house, under the name the user gave it. The
    /// Talk button goes to it unless another session was picked.
    pub home: bool,
    /// The ids of its questions and permissions that wait, oldest first (none from an older
    /// Mac, which says only `waiting`).
    pub asks: Vec<String>,
    /// Its last report to the home session and the last request it was handed; empty: none
    /// kept (an older Mac tells none).
    #[uniffi(default)]
    pub report: relay_kit::SessionReport,
}

/// One picture of what a device's camera sees, for the window on the Mac.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceView {
    /// A small JPEG.
    pub picture: Vec<u8>,
    /// While it follows, the box around the person: x, y, width, height (0 to 1, from the
    /// top left); empty when nobody is seen or it does not follow.
    pub person: Vec<f32>,
}

/// Ask a device to send what its camera sees (a window that shows it is open), or to stop
/// (it was closed).
#[uniffi::export]
pub fn device_watch(key: String, on: bool) { phone_link::devices::watch(&remote_home(), &key, on) }

/// Whether this Mac still wants a device's camera: no longer after it was stopped on the
/// device itself.
#[uniffi::export]
pub fn device_watched(key: String) -> bool { phone_link::devices::watched(&remote_home(), &key) }

/// The last picture of a device's live view, when it is fresh (two seconds).
#[uniffi::export]
pub fn device_view(key: String) -> Option<DeviceView> {
    phone_link::devices::view(&key, std::time::Duration::from_secs(2)).map(|v| DeviceView { picture: v.picture, person: v.person })
}

/// How following stands for a device: "", "following", or "ended: why".
#[uniffi::export]
pub fn device_follow_state(key: String) -> String { phone_link::devices::follow_told(&remote_home(), &key) }

/// Ask the droid to follow with this device, or to stop. The app's regular look takes it up.
#[uniffi::export]
pub fn device_follow(key: String, on: bool) {
    let home = remote_home();
    if on { phone_link::devices::follow_tell(&home, &key, ""); }
    phone_link::devices::follow_want(&home, &key, on)
}

/// The device's side (the phone app): one connection to the paired Mac, kept open.
#[derive(uniffi::Object)]
pub struct DeviceLink {
    home: std::path::PathBuf,
    link: phone_link::device::Link,
}

#[uniffi::export]
impl DeviceLink {
    /// `home`: the app's own folder, where its key and its paired Mac are kept.
    #[uniffi::constructor]
    pub fn new(home: String, name: String, status: DeviceStatus) -> Arc<Self> {
        let home = std::path::PathBuf::from(home);
        let _ = std::fs::create_dir_all(&home);
        Arc::new(Self { link: phone_link::device::Link::start(&home, &name, status.into()), home })
    }

    /// The paired Mac's name; nothing while not paired.
    pub fn mac(&self) -> Option<String> { pair_net::keys::Peers::load(&self.home).receiver().map(|p| p.name.clone()) }

    /// This device's key, short: shown on both screens.
    pub fn fingerprint(&self) -> String {
        pair_net::keys::Identity::load_or_create(&self.home).map(|i| i.fingerprint()).unwrap_or_default()
    }

    /// Pair with the Mac at `address` using the code it shows. Not for the main thread.
    pub fn pair(&self, address: String, code: String, name: String) -> RemotePairing {
        match pair_net::caller::pair(&self.home, &address, &code, &name) {
            Ok(name) => RemotePairing { ok: true, text: name },
            Err(e) => RemotePairing { ok: false, text: e.to_string() },
        }
    }

    /// Forget the paired Mac.
    pub fn unpair(&self) -> bool {
        let mut peers = pair_net::keys::Peers::load(&self.home);
        peers.list.clear();
        peers.save().is_ok()
    }

    /// A Mac of the paired one's name was seen on the network there: used when the kept
    /// address does not answer, and kept once that Mac proved to be the paired one.
    pub fn seen_at(&self, host: String, port: u16) { self.link.seen_at(&host, port) }

    pub fn there(&self) -> bool { self.link.there() }

    /// What happened since the last look. The app asks a few times a second.
    pub fn events(&self) -> Vec<DeviceEvent> {
        use phone_link::device::Event;
        self.link.events().into_iter().map(|event| match event {
            Event::Connected { mac } => DeviceEvent::Connected { mac },
            Event::Disconnected { why } => DeviceEvent::Disconnected { why },
            Event::Ask { ask } => DeviceEvent::Ask { ask: ask_item(ask) },
            Event::Cancel { id } => DeviceEvent::Cancel { id },
            Event::Show { id, title, text, seconds, notice, session } => DeviceEvent::Show { id, title, text, seconds, notice, session },
            Event::Speak { id, text } => DeviceEvent::Speak { id, text },
            Event::Voice { id, index, last, rate, sound } => DeviceEvent::Voice { id, index, last, rate, sound },
            Event::Look { id, camera } => DeviceEvent::Look { id, camera },
            Event::Words { id, text } => DeviceEvent::Words { id, text },
            Event::Follow { on } => DeviceEvent::Follow { on },
            Event::Names { names, pause } => DeviceEvent::Names { names, pause },
            Event::Lost { id, why } => DeviceEvent::Lost { id, why },
            Event::Watch { on } => DeviceEvent::Watch { on },
            Event::Terminal { reset, data, running, cols, rows } => DeviceEvent::Terminal { reset, data, running, cols, rows },
            Event::Rewritten { id, language, last, error } => DeviceEvent::Rewritten { id, language, last, error },
            Event::Reminders { next, next_at, ringing, tasks } => DeviceEvent::Reminders { next, next_at, tasks, ringing: ringing.into_iter().map(|r| DeviceReminder {
                id: r.id, text: r.text, alarm: r.alarm, rang: r.rang, missed: r.missed }).collect() },
            Event::Sessions { sessions, home, relays, terminal, lenses, reminders } => DeviceEvent::Sessions { home, relays, terminal, lenses, reminders, sessions: sessions.into_iter().map(|s| DeviceSession {
                id: s.id, title: s.title, line: s.line, status: s.status, why_not: s.why_not, chosen: s.chosen, waiting: s.waiting, since: s.since, agents: s.agents, home: s.home, asks: s.asks,
                report: relay_kit::SessionReport { line: s.report, at: s.report_at, state: s.report_state, text: s.report_text, request: s.request } }).collect() },
            Event::Told { id, session, problem, waits } => DeviceEvent::Told { id, session, problem, waits },
            Event::Dictated { id, text, problem } => DeviceEvent::Dictated { id, text, problem },
            Event::Lines { session, lines } => DeviceEvent::Lines { session, lines: lines.into_iter().map(|l| DeviceLine { user: l.user, text: l.text, lenses: l.lenses }).collect() },
            Event::Folders { folders, problem } => DeviceEvent::Folders { folders: folders.into_iter().map(|f| DeviceFolder { profile: f.profile(), path: f.path, name: f.name }).collect(), problem },
            Event::Started { id, session, title, problem } => DeviceEvent::Started { id, session, title, problem },
            Event::Mac { protocol, app } => DeviceEvent::Mac { banner: phone_link::wire::phone_banner(protocol), protocol, app },
        }).collect()
    }

    pub fn set_status(&self, status: DeviceStatus) { self.link.set_state(status.into()) }
    /// Where Apple delivers notifications to this app: Apple's token (hex; empty: none
    /// wanted), and whether the app was built for Apple's development service.
    pub fn push_token(&self, token: String, sandbox: bool) { self.link.push_token(&token, sandbox) }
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
    /// The Talk button was pressed: `sound` follows until `heard_end`; a `Dictated` event
    /// answers with the words.
    pub fn dictate(&self, id: String) { self.link.dictate(&id) }
    /// Text written at the device for one session; a `Told` event answers with the same id.
    pub fn tell(&self, id: String, session: String, text: String) { self.link.tell(&id, &session, &text) }
    /// Text written in the home session's conversation (`home`) for another session
    /// (`target`): the home session gets it, wrapped by the Mac so that it passes it on word
    /// for word. A `Told` event answers with the same id.
    pub fn tell_via_home(&self, id: String, home: String, target: String, text: String) { self.link.tell_via_home(&id, &home, &target, &text) }
    /// As `tell` (`target` empty) or `tell_via_home` (`target`: the session the home session
    /// passes it on to), for text that the lenses `language` and `expert` (ids) rewrote.
    pub fn tell_lensed(&self, id: String, session: String, target: String, text: String, language: String, expert: String) {
        self.link.tell_lensed(&id, &session, &target, &text, &language, &expert)
    }
    /// Have the Mac rewrite `text` with these lenses (ids; "off": that row is off) before it
    /// is sent; a `Rewritten` event answers with the same id.
    pub fn rewrite(&self, id: String, text: String, language: String, expert: String) { self.link.rewrite(&id, &text, &language, &expert) }
    /// The Mac's recent project folders are wanted; a `Folders` event answers.
    pub fn want_folders(&self) { self.link.want_folders() }
    /// Done on a reminder that rings, by its id: it stops ringing on the Mac and every phone.
    pub fn reminder_done(&self, id: String) { self.link.reminder_do(&id, "done", 0) }
    /// Snooze it: it rings again in `minutes` (0: ten).
    pub fn reminder_snooze(&self, id: String, minutes: u32) { self.link.reminder_do(&id, "snooze", minutes) }
    /// An open task of the home session's tasks.md was ticked here, by its text: the Mac marks it done there.
    pub fn task_done(&self, task: String) { self.link.task_done(&task) }
    /// Start a new session in one of those folders (by its path), with `text` first when
    /// there is any; a `Started` event answers with the same id.
    pub fn start_session(&self, id: String, folder: String, text: String) { self.link.start_session(&id, &folder, &text) }
    /// The session whose conversation the device shows now ("": none any more).
    pub fn open(&self, session: String) { self.link.open(&session) }
    /// Show the home session's terminal here, at this size (again whenever it changes).
    pub fn terminal_open(&self, cols: u16, rows: u16) { self.link.terminal_open(cols, rows) }
    /// It is no longer shown here.
    pub fn terminal_close(&self) { self.link.terminal_close() }
    /// Keys typed into it here, as a terminal sends them.
    pub fn terminal_input(&self, data: Vec<u8>) { self.link.terminal_input(&data) }
    /// The session that what is said aloud at the device goes to ("": the Mac chooses).
    pub fn choose(&self, session: String) { self.link.choose(&session) }
    /// Someone at the device stopped the watching.
    pub fn unwatch(&self) { self.link.unwatch() }
    pub fn target(&self, bearing: f32, distance: f32, sure: f32) { self.link.target(bearing, distance, sure) }
    pub fn pose(&self, x: f32, y: f32, heading: f32, tilt: f32) { self.link.pose(x, y, heading, tilt) }
    pub fn stop(&self) { self.link.stop() }
}

/// The phone's banner for a Mac that speaks `protocol` (empty when alike): for the pictures.
#[uniffi::export]
pub fn device_version_banner(protocol: u32) -> String { phone_link::wire::phone_banner(protocol) }

/// What My devices says of a phone that speaks `protocol` (empty when alike): for the pictures.
#[uniffi::export]
pub fn device_version_note(protocol: u32) -> String { phone_link::wire::mac_note(protocol) }

/// What this app speaks with phones and Macs.
#[uniffi::export]
pub fn device_protocol() -> u32 { phone_link::wire::PROTOCOL }

uniffi::setup_scaffolding!();

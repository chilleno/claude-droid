//! The phone's side: a device that is a screen, a speaker, a microphone and a camera for
//! the Mac it was paired with. See `devices` for the Mac's side.
//!
//! It keeps one connection to the Mac open and opens it again whenever it is lost. What the
//! Mac sends becomes events the app takes (`events`); what the app has to say goes out
//! through the methods here. Nothing waits on the network: the app's screen never stalls.

use crate::wire::{DeviceState, Message, APP, PIECE, PROTOCOL};
use pair_net::caller;
use pair_net::keys::Peers;
use relay_core::asks::{Ask, Reply};
use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the Mac wants of the device, or what became of the connection.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The connection is there; the Mac's name.
    Connected { mac: String },
    /// It is gone, and why; it is tried again by itself.
    Disconnected { why: String },
    /// A question or permission to show, and one to take off the screen.
    Ask { ask: Ask },
    Cancel { id: String },
    /// Text to show; `notice` non-empty: a passing notice about `session` (see `Message::Show`).
    Show { id: String, title: String, text: String, seconds: u32, notice: String, session: String },
    Speak { id: String, text: String },
    /// A piece of the Mac's voice for what is said (`id`): 16-bit mono at `rate`, in order
    /// from `index` 0; `last` ends it.
    Voice { id: String, index: u32, last: bool, rate: u32, sound: Vec<u8> },
    Look { id: String, camera: String },
    Words { id: String, text: String },
    Follow { on: bool },
    /// The names the device answers to, and how long a quiet ends what is said after one
    /// (seconds; 0: the Mac did not say).
    Names { names: Vec<String>, pause: f32 },
    /// The Mac wants to see, or no longer wants to see, what the camera sees.
    Watch { on: bool },
    /// The Claude sessions on the Mac that this device may talk to, and the home session's
    /// name while it is switched on there (empty: off, or not told).
    /// `relays`: the Mac passes on what is written through the home session (`tell_via_home`).
    /// `lenses`: it rewrites what is written for the home session with lenses (`rewrite`).
    /// `reminders`: it takes Done and Snooze for the home session's reminders (`reminder_do`)
    /// and ticked tasks (`task_done`).
    Sessions { sessions: Vec<crate::wire::SessionBrief>, home: String, relays: bool, terminal: bool, lenses: bool, reminders: bool },
    /// The home session's next reminder (text and when; empty: none), those that ring now,
    /// and its open tasks (see `Message::Reminders`).
    Reminders { next: String, next_at: f64, ringing: Vec<crate::wire::ReminderBrief>, tasks: Vec<String> },
    /// What came of a `rewrite`: the text after the language lens, the text to send; or why
    /// nothing came of it (`error`).
    Rewritten { id: String, language: String, last: String, error: String },
    /// What the home session's terminal wrote, while it is open here (`Link::terminal_open`).
    Terminal { reset: bool, data: Vec<u8>, running: bool, cols: u16, rows: u16 },
    /// What the Mac understood of what was said with the Talk button, or why nothing.
    Dictated { id: String, text: String, problem: String },
    /// What was last said in the session that is open here.
    Lines { session: String, lines: Vec<relay_core::sessions::Line> },
    /// What became of something written here for a session.
    Told { id: String, session: String, problem: String, waits: bool },
    /// The folders a new session can be started in, or why there are none.
    Folders { folders: Vec<relay_core::starting::Project>, problem: String },
    /// What became of starting a new session: its id and folder's name, or why not.
    Started { id: String, session: String, title: String, problem: String },
    /// A recording could not be sent whole and was let go (the Mac was away too long, or it
    /// was too long to keep while it was away), and why. It never reaches the Mac.
    Lost { id: String, why: String },
    /// What the Mac speaks (`wire::PROTOCOL`) and the version it was built from, once per
    /// connection: 0 and empty for a Mac from before it said so.
    Mac { protocol: u32, app: String },
}

/// A recording (after the name, or with the Talk button) as it is sent: kept until the Mac
/// is known to have all of it, so that a connection lost meanwhile costs nothing. On the next
/// connection it is sent again from its beginning; the Mac starts it afresh then.
struct Recording {
    id: String,
    /// `Heard` or `Dictate`.
    opener: Message,
    sound: Vec<u8>,
    ended: bool,
    /// All of its sound is kept here. False once it grew past what is kept: it is still sent
    /// as it comes, but a lost connection loses it.
    whole: bool,
    /// It ended and was all sent; the answer to this "still there?" proves the Mac has it.
    proof: Option<u64>,
}

#[derive(Default)]
struct Kept { list: Vec<Recording>, lost_at: Option<Instant> }

/// The most sound kept for sending again, all recordings together (about four minutes).
const MOST_KEPT: usize = 8 * 1024 * 1024;
/// Away from the Mac for longer than this, what was kept is let go, and the app is told.
const HOLD_FOR: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 60 });

struct Shared {
    home: PathBuf,
    name: String,
    stop: AtomicBool,
    there: AtomicBool,
    state: Mutex<DeviceState>,
    state_changed: AtomicBool,
    out: Mutex<VecDeque<Message>>,
    events: Mutex<VecDeque<Event>>,
    /// Where a Mac of the paired one's name was seen on the network: tried when the kept
    /// address does not answer. A name proves nothing; the handshake does.
    seen_at: Mutex<Option<(String, u16)>>,
    /// Where Apple delivers notifications to this app (token, development build): told at
    /// every connection, and again when it changes.
    push: Mutex<Option<(String, bool)>>,
    push_changed: AtomicBool,
    /// The recordings being sent; `there` changes only while this is held, so a piece of
    /// sound is either sent as it comes or sent again with the rest, never both or neither.
    kept: Mutex<Kept>,
}

pub struct Link { shared: Arc<Shared> }

/// The most messages kept for sending; more than that and the oldest go (sound, positions).
const MOST_WAITING: usize = 2000;

/// Not heard from the Mac for this long: the phone asks "still there?" itself. The Mac asks
/// only when the phone is silent, and a phone sending a long recording is never silent: on
/// its own, it heard nothing back and gave up on the Mac in the middle of the recording.
const ASK_AFTER: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });
/// Not heard from the Mac for this long, though asked: it is gone.
const GONE_AFTER: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 20 });

fn hex(bytes: &[u8]) -> String { pair_net::keys::hex(bytes) }

impl Link {
    /// Start, and keep trying. `home`: where this device's key and its paired Mac are kept.
    pub fn start(home: &Path, name: &str, state: DeviceState) -> Link {
        let shared = Arc::new(Shared {
            home: home.to_path_buf(), name: name.to_string(), stop: AtomicBool::new(false), there: AtomicBool::new(false),
            state: Mutex::new(state), state_changed: AtomicBool::new(false), out: Mutex::new(VecDeque::new()), events: Mutex::new(VecDeque::new()),
            seen_at: Mutex::new(None), push: Mutex::new(None), push_changed: AtomicBool::new(false), kept: Mutex::new(Kept::default()),
        });
        let running = shared.clone();
        std::thread::spawn(move || run(&running));
        Link { shared }
    }

    pub fn stop(&self) { self.shared.stop.store(true, Ordering::SeqCst) }

    /// A Mac of the paired one's name was seen on the network at this address. It is used
    /// only when the kept address does not answer, and kept only once that Mac proved to
    /// be the paired one.
    pub fn seen_at(&self, host: &str, port: u16) { *self.shared.seen_at.lock().unwrap() = Some((host.to_string(), port)) }

    /// The connection to the Mac is there right now.
    pub fn there(&self) -> bool { self.shared.there.load(Ordering::SeqCst) }

    /// What happened since the last look.
    pub fn events(&self) -> Vec<Event> { self.shared.events.lock().unwrap().drain(..).collect() }

    /// What the device may be used for changed (a switch, the battery, the app in front).
    pub fn set_state(&self, state: DeviceState) {
        let mut kept = self.shared.state.lock().unwrap();
        if *kept != state { *kept = state; self.shared.state_changed.store(true, Ordering::SeqCst); }
    }

    fn send(&self, message: Message) {
        if !self.there() { return }
        queue(&self.shared, message);
    }

    /// Where Apple delivers notifications to this app: Apple's token (hex; empty: none
    /// wanted), and whether the app was built for Apple's development service. The Mac is
    /// told now when connected, and at every connection after.
    pub fn push_token(&self, token: &str, sandbox: bool) {
        let mut kept = self.shared.push.lock().unwrap();
        let new = Some((token.to_string(), sandbox));
        if *kept != new { *kept = new; self.shared.push_changed.store(true, Ordering::SeqCst); }
    }

    /// The user answered a question or permission here.
    pub fn reply(&self, id: &str, reply: Reply) { self.send(Message::Reply { id: id.into(), reply }) }

    /// It was shown or said; or it could not be, and why.
    pub fn done(&self, id: &str, problem: &str) { self.send(Message::Done { id: id.into(), problem: problem.into() }) }

    /// The photo the Mac asked for, as a JPEG.
    pub fn photo(&self, id: &str, picture: &[u8]) {
        let pieces: Vec<&[u8]> = picture.chunks(PIECE).collect();
        let count = pieces.len();
        for (index, piece) in pieces.into_iter().enumerate() {
            self.send(Message::PhotoPart { id: id.into(), index: index as u32, last: index + 1 == count, data: hex(piece) });
        }
    }

    /// The name was said: what follows is for the Mac. `id` is new for each time.
    pub fn heard(&self, id: &str) { self.begin(Message::Heard { id: id.into() }, id) }
    /// Sound after the name: 16 kHz, 16-bit, mono. Kept while it is not known to be on the
    /// Mac (see `Recording`).
    pub fn sound(&self, id: &str, sound: &[u8]) {
        let mut kept = self.shared.kept.lock().unwrap();
        let held: usize = kept.list.iter().map(|r| r.sound.len()).sum();
        if let Some(at) = kept.list.iter().position(|r| r.id == id && r.whole) {
            // Room is made with what ended first: the Mac most likely has it already.
            let mut room = MOST_KEPT.saturating_sub(held);
            while room < sound.len() {
                let Some(old) = kept.list.iter().position(|r| r.ended && r.id != id) else { break };
                room += kept.list.remove(old).sound.len();
            }
            let at = kept.list.iter().position(|r| r.id == id).unwrap_or(at);
            let recording = &mut kept.list[at];
            if room >= sound.len() { recording.sound.extend_from_slice(sound) } else { recording.whole = false; recording.sound = vec![] }
        }
        if self.there() { for piece in sound.chunks(PIECE) { queue(&self.shared, Message::Sound { id: id.into(), data: hex(piece) }) } }
    }
    pub fn heard_end(&self, id: &str) {
        let mut kept = self.shared.kept.lock().unwrap();
        if let Some(recording) = kept.list.iter_mut().find(|r| r.id == id) { recording.ended = true }
        if self.there() { queue(&self.shared, Message::HeardEnd { id: id.into() }) }
    }

    fn begin(&self, opener: Message, id: &str) {
        let mut kept = self.shared.kept.lock().unwrap();
        kept.list.push(Recording { id: id.into(), opener: opener.clone(), sound: vec![], ended: false, whole: true, proof: None });
        if self.there() { queue(&self.shared, opener) }
    }

    /// While watched: one small picture of what the camera sees (a JPEG that fits one
    /// message; a larger one is not sent) and the box around the person followed.
    pub fn view(&self, picture: &[u8], person: &[f32]) {
        if picture.len() <= PIECE { self.send(Message::View { data: hex(picture), person: person.to_vec() }) }
    }

    /// The Talk button was pressed: sound follows (`sound`), until `heard_end`. `id` is new
    /// each time; a `Dictated` answers with the words.
    pub fn dictate(&self, id: &str) { self.begin(Message::Dictate { id: id.into() }, id) }
    /// Text written here for one session of the Mac. `id` is new each time; a `Told` answers.
    pub fn tell(&self, id: &str, session: &str, text: &str) { self.tell_lensed(id, session, "", text, "", "") }
    /// As `tell` (`target` empty) or `tell_via_home` (`target`: the session the home session
    /// `session` passes it on to), for text the lenses `language` and `expert` rewrote: the
    /// Mac notes them after it.
    pub fn tell_lensed(&self, id: &str, session: &str, target: &str, text: &str, language: &str, expert: &str) {
        self.send(Message::Tell { id: id.into(), session: session.into(), text: text.into(), relay: target.into(), language: language.into(), expert: expert.into() })
    }
    /// Have the Mac rewrite `text` with these lenses before it is sent; a `Rewritten` answers
    /// with the same id.
    pub fn rewrite(&self, id: &str, text: &str, language: &str, expert: &str) {
        self.send(Message::Rewrite { id: id.into(), text: text.into(), language: language.into(), expert: expert.into() })
    }
    /// Text written in the home session's conversation (`home`, its id) for another session
    /// (`target`): it goes to the home session, wrapped by the Mac so that it passes it on.
    /// A `Told` answers, as for `tell`.
    pub fn tell_via_home(&self, id: &str, home: &str, target: &str, text: &str) {
        self.tell_lensed(id, home, target, text, "", "")
    }
    /// The folders a new session can be started in are wanted; a `Folders` answers.
    pub fn want_folders(&self) { self.send(Message::WantFolders) }
    /// Start a new session in one of those folders (by its path), with `text` first when
    /// there is any. `id` is new each time; a `Started` answers.
    pub fn start_session(&self, id: &str, folder: &str, text: &str) { self.send(Message::Start { id: id.into(), folder: folder.into(), text: text.into() }) }
    /// Done ("done") or Snooze ("snooze", for `minutes`) on a reminder that rings, by its id.
    pub fn reminder_do(&self, id: &str, action: &str, minutes: u32) { self.send(Message::ReminderDo { id: id.into(), action: action.into(), minutes }) }
    /// An open task of the home session's tasks.md was ticked here, by its text.
    pub fn task_done(&self, task: &str) { self.send(Message::TaskDone { task: task.into() }) }
    /// The session whose conversation is shown here now ("": none any more).
    pub fn open(&self, session: &str) { self.send(Message::Open { session: session.into() }) }
    /// Show the home session's terminal here, at this size (again when it changes).
    pub fn terminal_open(&self, cols: u16, rows: u16) { self.send(Message::TermOpen { cols, rows }) }
    pub fn terminal_close(&self) { self.send(Message::TermClose) }
    /// Keys typed into it here, as a terminal sends them.
    pub fn terminal_input(&self, data: &[u8]) { if !data.is_empty() { self.send(Message::TermInput { data: hex(data) }) } }
    /// The session that what is said aloud here goes to ("": the Mac chooses).
    pub fn choose(&self, session: &str) { self.send(Message::Choose { session: session.into() }) }

    /// Someone here stopped the watching: the Mac is told, and asks no more.
    pub fn unwatch(&self) { self.send(Message::Unwatch) }

    /// While following: where the person is.
    pub fn target(&self, bearing: f32, distance: f32, sure: f32) { self.send(Message::Target { bearing, distance, sure }) }
    /// On the droid: where the device is and how far it leans.
    pub fn pose(&self, x: f32, y: f32, heading: f32, tilt: f32) { self.send(Message::Pose { x, y, heading, tilt }) }
}

impl Drop for Link {
    fn drop(&mut self) { self.stop() }
}

/// Where the paired Mac is now (found again on the network): kept for the next connection.
pub fn set_address(home: &Path, host: &str, port: u16) -> bool {
    let mut peers = Peers::load(home);
    let mut changed = false;
    for p in peers.list.iter_mut().filter(|p| p.receiver) {
        if p.address != host || p.port != port { p.address = host.to_string(); p.port = port; changed = true }
    }
    changed && peers.save().is_ok()
}

fn queue(shared: &Shared, message: Message) {
    let mut out = shared.out.lock().unwrap();
    if out.len() >= MOST_WAITING { out.pop_front(); }
    out.push_back(message);
}

/// The connection is gone: what cannot be sent again is lost now, and the app is told.
fn lost_connection(shared: &Shared) {
    let mut kept = shared.kept.lock().unwrap();
    shared.there.store(false, Ordering::SeqCst);
    shared.out.lock().unwrap().clear();
    if kept.lost_at.is_none() { kept.lost_at = Some(Instant::now()) }
    let (gone, stay): (Vec<Recording>, Vec<Recording>) = std::mem::take(&mut kept.list).into_iter().partition(|r| !r.whole);
    kept.list = stay;
    for recording in gone { tell(shared, Event::Lost { id: recording.id, why: "It was too long to keep while the Mac was away.".into() }) }
}

/// Away from the Mac too long: what was kept is let go.
fn away_too_long(shared: &Shared) {
    let mut kept = shared.kept.lock().unwrap();
    if !kept.lost_at.is_some_and(|at| at.elapsed() > HOLD_FOR) { return }
    for recording in std::mem::take(&mut kept.list) {
        tell(shared, Event::Lost { id: recording.id, why: format!("The Mac was away for over {} seconds.", HOLD_FOR.as_secs()) });
    }
}

/// Connected: the recordings kept are sent again, from their beginnings, before anything new.
fn connected(shared: &Shared) {
    let mut kept = shared.kept.lock().unwrap();
    kept.lost_at = None;
    shared.there.store(true, Ordering::SeqCst);
    for recording in kept.list.iter_mut() {
        recording.proof = None;
        queue(shared, recording.opener.clone());
        for piece in recording.sound.chunks(PIECE) { queue(shared, Message::Sound { id: recording.id.clone(), data: hex(piece) }) }
        if recording.ended { queue(shared, Message::HeardEnd { id: recording.id.clone() }) }
    }
}

/// What the phone says of itself, with what its app speaks: told on every connection.
fn stamped(mut state: DeviceState) -> DeviceState {
    state.protocol = PROTOCOL;
    state.app = APP.to_string();
    // The app built with this link plays the Mac's voice.
    state.plays = true;
    // And shows the home session's reminders.
    state.reminders = true;
    state
}

fn tell(shared: &Shared, event: Event) {
    let mut events = shared.events.lock().unwrap();
    if events.len() >= MOST_WAITING { events.pop_front(); }
    events.push_back(event);
}

fn pause(shared: &Shared, long: Duration) {
    let began = Instant::now();
    while began.elapsed() < long && !shared.stop.load(Ordering::SeqCst) { std::thread::sleep(Duration::from_millis(50)) }
}

fn run(shared: &Shared) {
    let mut last_why = String::new();
    while !shared.stop.load(Ordering::SeqCst) {
        let Some(peer) = Peers::load(&shared.home).receiver().cloned() else { away_too_long(shared); pause(shared, Duration::from_secs(1)); continue };
        let why = match talk(shared, &peer) { Ok(()) => "the Mac closed the connection".to_string(), Err(e) => e.to_string() };
        let was_there = shared.there.load(Ordering::SeqCst);
        lost_connection(shared);
        if was_there || why != last_why { tell(shared, Event::Disconnected { why: why.clone() }); }
        last_why = why;
        away_too_long(shared);
        pause(shared, Duration::from_secs(2));
    }
}

fn talk(shared: &Shared, peer: &pair_net::keys::Peer) -> io::Result<()> {
    let mut channel = match caller::open(&shared.home, peer, &shared.name, Duration::from_secs(2)) {
        Ok(channel) => channel,
        Err(first) => {
            // Not where it was: perhaps where a Mac of its name was seen since. Only the
            // paired Mac gets through the handshake; then that address is the one kept.
            let Some((host, port)) = shared.seen_at.lock().unwrap().clone().filter(|(h, p)| *h != peer.address || *p != peer.port) else { return Err(first) };
            let moved = pair_net::keys::Peer { address: host.clone(), port, ..peer.clone() };
            let Ok(channel) = caller::open(&shared.home, &moved, &shared.name, Duration::from_secs(2)) else { return Err(first) };
            set_address(&shared.home, &host, port);
            channel
        }
    };
    let state = stamped(shared.state.lock().unwrap().clone());
    shared.state_changed.store(false, Ordering::SeqCst);
    channel.send(&Message::Device { state })?;
    connected(shared);
    // Every connection: the Mac may have lost it, or be another install since.
    shared.push_changed.store(true, Ordering::SeqCst);
    tell(shared, Event::Connected { mac: peer.name.clone() });
    let mut heard_from = Instant::now();
    let mut asked = Instant::now();
    // "Still there?" asked and answered on this connection: an answer proves the Mac read
    // everything sent before its question.
    let (mut pings, mut pongs) = (0u64, 0u64);
    // Whether the Mac said what it speaks on this connection: it does so first, or never.
    let mut mac_told = false;
    while !shared.stop.load(Ordering::SeqCst) {
        if shared.state_changed.swap(false, Ordering::SeqCst) {
            let state = stamped(shared.state.lock().unwrap().clone());
            channel.send(&Message::Device { state })?;
        }
        if shared.push_changed.swap(false, Ordering::SeqCst) {
            let push = shared.push.lock().unwrap().clone();
            if let Some((token, sandbox)) = push { channel.send(&Message::PushToken { token, sandbox })?; }
        }
        loop {
            let Some(message) = shared.out.lock().unwrap().pop_front() else { break };
            channel.send(&message)?;
        }
        // A recording that ended is all sent now: asked "still there?", the Mac's answer
        // proves it has it, and it need not be kept any more.
        {
            let mut kept = shared.kept.lock().unwrap();
            let unproven = kept.list.iter().any(|r| r.ended && r.proof.is_none());
            if unproven && shared.out.lock().unwrap().is_empty() {
                channel.send(&Message::Ping)?;
                pings += 1;
                asked = Instant::now();
                for recording in kept.list.iter_mut().filter(|r| r.ended && r.proof.is_none()) { recording.proof = Some(pings) }
            }
        }
        // Silence from the Mac means it is gone; asked "still there?", it answers.
        if heard_from.elapsed() > GONE_AFTER { return Err(io::Error::other("the Mac stopped answering")) }
        if heard_from.elapsed() >= ASK_AFTER && asked.elapsed() >= ASK_AFTER { channel.send(&Message::Ping)?; pings += 1; asked = Instant::now(); }
        let stream = channel.stream();
        stream.set_read_timeout(Some(Duration::from_millis(30)))?;
        let mut byte = [0u8; 1];
        match stream.peek(&mut byte) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e),
        }
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        let bytes = channel.recv_bytes()?;
        heard_from = Instant::now();
        // What this phone cannot read (a message or a field of a newer Mac) is let pass: the
        // connection, and everything else it carries, stays. It used to end the connection,
        // and the phone lost the Mac over and over without saying why.
        let Ok(message) = Message::from_bytes(&bytes) else {
            eprintln!("DEVICE: a message from the Mac could not be read and was let pass ({} bytes)", bytes.len());
            continue
        };
        if !mac_told && !matches!(message, Message::Ping | Message::Pong | Message::Refused { .. }) {
            mac_told = true;
            let (protocol, app) = match &message { Message::Hello { protocol, app } => (*protocol, app.clone()), _ => (0, String::new()) };
            tell(shared, Event::Mac { protocol, app });
        }
        match message {
            Message::Ping => channel.send(&Message::Pong)?,
            Message::Pong => {
                pongs += 1;
                shared.kept.lock().unwrap().list.retain(|r| r.proof.is_none_or(|p| p > pongs));
            }
            Message::Ask { ask } => tell(shared, Event::Ask { ask }),
            Message::Cancel { id } => tell(shared, Event::Cancel { id }),
            Message::Show { id, title, text, seconds, notice, session } => tell(shared, Event::Show { id, title, text, seconds, notice, session }),
            Message::Speak { id, text } => tell(shared, Event::Speak { id, text }),
            // Before a rate was told there was no such message: 24 kHz is what every voice makes.
            Message::Voice { id, index, last, rate, data } => match pair_net::keys::unhex(&data) {
                Some(sound) => tell(shared, Event::Voice { id, index, last, rate: if rate == 0 { 24_000 } else { rate }, sound }),
                None => eprintln!("DEVICE: a piece of the Mac's voice could not be read and was let pass"),
            },
            Message::Look { id, camera } => tell(shared, Event::Look { id, camera }),
            Message::Words { id, text } => tell(shared, Event::Words { id, text }),
            Message::Follow { on } => tell(shared, Event::Follow { on }),
            Message::Names { names, pause } => tell(shared, Event::Names { names, pause }),
            Message::Watch { on } => tell(shared, Event::Watch { on }),
            Message::Sessions { sessions, home, relays, terminal, lenses, reminders } => tell(shared, Event::Sessions { sessions, home, relays, terminal, lenses, reminders }),
            Message::Reminders { next, next_at, ringing, tasks } => tell(shared, Event::Reminders { next, next_at, ringing, tasks }),
            Message::Rewritten { id, language, last, error } => tell(shared, Event::Rewritten { id, language, last, error }),
            Message::TermOutput { reset, data, running, cols, rows } => {
                if let Some(data) = pair_net::keys::unhex(&data) { tell(shared, Event::Terminal { reset, data, running, cols, rows }) }
            }
            Message::Told { id, session, problem, waits } => tell(shared, Event::Told { id, session, problem, waits }),
            Message::Lines { session, lines } => tell(shared, Event::Lines { session, lines }),
            Message::Dictated { id, text, problem } => tell(shared, Event::Dictated { id, text, problem }),
            Message::Folders { folders, problem } => tell(shared, Event::Folders { folders, problem }),
            Message::Started { id, session, title, problem } => tell(shared, Event::Started { id, session, title, problem }),
            Message::Refused { reason } => return Err(io::Error::other(reason)),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{self, Phones};
    use pair_net::keys::Identity;
    use pair_net::receiver::Receiver;
    use relay_core::asks::{self, Kind};

    fn home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phone-link-device-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

    fn wait<T>(what: &str, look: impl Fn() -> Option<T>) -> T {
        let began = Instant::now();
        loop {
            if let Some(found) = look() { return found }
            // Generous: the checks run many tests at once on a busy machine.
            assert!(began.elapsed() < Duration::from_secs(20), "waited too long for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn all_on() -> DeviceState {
        DeviceState { model: "iPhone".into(), battery: 0.9, charging: true, front: true, camera: true, microphone: true, messages: true, following: false, ..Default::default() }
    }

    /// The events of a link, kept as they come.
    struct Taking<'a> { link: &'a Link, seen: std::cell::RefCell<Vec<Event>> }
    impl Taking<'_> {
        fn next<T>(&self, what: &str, pick: impl Fn(&Event) -> Option<T>) -> T {
            wait(what, || {
                self.seen.borrow_mut().extend(self.link.events());
                let at = self.seen.borrow().iter().position(|e| pick(e).is_some())?;
                pick(&self.seen.borrow_mut().remove(at))
            })
        }
    }

    /// A Mac that receives and a phone paired with it, over a real connection on this computer.
    fn paired(name: &str) -> (PathBuf, PathBuf, Receiver) {
        let (mac, phone) = (home(&format!("{name}-mac")), home(&format!("{name}-phone")));
        relay_core::settings::Settings::new(mac.join("config")).set("remote_receive", "on").unwrap();
        let receiver = Receiver::start(&mac, Identity::load_or_create(&mac).unwrap(), "Studio", 0, vec![Arc::new(Phones)]).unwrap();
        let code = receiver.open_pairing().unwrap();
        let address = format!("127.0.0.1:{}", receiver.address.port());
        assert_eq!(caller::pair(&phone, &address, &code, "Kitchen phone").unwrap(), "Studio");
        // The Mac keeps the phone a moment after the phone knows it is paired.
        wait("the phone kept on the Mac", || (!Peers::load(&mac).list.is_empty()).then_some(()));
        std::thread::sleep(Duration::from_millis(50));
        (mac, phone, receiver)
    }

    #[test]
    fn a_phone_shows_what_the_mac_asks_and_its_answer_counts() {
        let (mac, phone, receiver) = paired("asks");
        relay_core::settings::Settings::new(mac.join("config")).set("ears_names", "claudito, clato").unwrap();
        let link = Link::start(&phone, "Kitchen phone", all_on());
        let taking = Taking { link: &link, seen: Default::default() };
        assert_eq!(taking.next("the names it answers to", |e| match e { Event::Names { names, pause } => Some((names.clone(), *pause)), _ => None }), (vec!["claudito".to_string(), "clato".to_string()], 2.5));
        // The pause is the Mac's own: a change is told.
        relay_core::settings::Settings::new(mac.join("config")).set("ears_pause", "4").unwrap();
        assert_eq!(taking.next("the new pause", |e| match e { Event::Names { pause, .. } => Some(*pause), _ => None }), 4.0);
        assert_eq!(taking.next("the connection", |e| match e { Event::Connected { mac } => Some(mac.clone()), _ => None }), "Studio");
        // It is a device now, and it is there.
        let device = wait("the device in the list", || devices::list(&mac, now()).into_iter().find(|d| d.here));
        assert_eq!((device.name.as_str(), device.state.model.as_str(), device.state.camera), ("Kitchen phone", "iPhone", true));
        assert!(devices::set(&mac, &device.fingerprint, |p| p.place = "kitchen".into()));
        assert_eq!(devices::find(&mac, "Kitchen", now()).unwrap().key, device.key, "found by its place, capitals or not");
        assert!(devices::find(&mac, "garage", now()).unwrap_err().contains("Kitchen phone (kitchen)"));

        // A permission waiting on the Mac is shown on the phone; allowed there, it is allowed.
        let dir = mac.join("asks");
        let ask = Ask { id: "q-1".into(), kind: Kind::Permission, pid: std::process::id(), at: now() - 1.0, place: "shop".into(), session: Default::default(),
                        remote: false, questions: vec![], tool: "Bash".into(), detail: "ls".into(), terminal: String::new(), tty: String::new(), transcript: String::new(), call: String::new() };
        asks::post(&dir, &ask).unwrap();
        let shown = taking.next("the question on the phone", |e| match e { Event::Ask { ask } => Some(ask.clone()), _ => None });
        assert_eq!((shown.id.as_str(), shown.tool.as_str(), shown.detail.as_str()), ("q-1", "Bash", "ls"));
        link.reply("q-1", Reply::Allow);
        assert_eq!(wait("the answer on the Mac", || asks::reply(&dir, "q-1")), Reply::Allow);
        // An answer to something that was never shown there is not taken.
        link.reply("q-9", Reply::Allow);
        // Answered: the hook takes it away, and the phone is told to clear it.
        asks::forget(&dir, "q-1");
        assert_eq!(taking.next("the question taken off the phone", |e| match e { Event::Cancel { id } => Some(id.clone()), _ => None }), "q-1");
        assert!(asks::reply(&dir, "q-9").is_none());

        // The switch on the Mac: with questions off for this device, none is shown there.
        assert!(devices::set(&mac, &device.fingerprint, |p| p.asks = false));
        std::thread::sleep(Duration::from_millis(1200));
        asks::post(&dir, &Ask { id: "q-2".into(), ..ask.clone() }).unwrap();
        std::thread::sleep(Duration::from_millis(900));
        assert!(!link.events().iter().any(|e| matches!(e, Event::Ask { .. })));

        // Gone: away within a moment of the connection closing.
        link.stop();
        wait("the device away", || (!devices::list(&mac, now())[0].here).then_some(()));
        assert!(devices::find(&mac, "kitchen", now()).unwrap_err().contains("not there"));
        receiver.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    /// On every connection the phone and the Mac say what they speak: each knows the other's
    /// age, and My devices keeps the phone's.
    #[test]
    fn a_phone_and_the_mac_tell_each_other_what_they_speak() {
        let (mac, phone, receiver) = paired("versions");
        let link = Link::start(&phone, "Kitchen phone", all_on());
        let taking = Taking { link: &link, seen: Default::default() };
        assert_eq!(taking.next("what the Mac speaks", |e| match e { Event::Mac { protocol, app } => Some((*protocol, app.clone())), _ => None }),
                   (PROTOCOL, APP.to_string()));
        let device = wait("the device in the list", || devices::list(&mac, now()).into_iter().find(|d| d.here));
        assert_eq!((device.state.protocol, device.state.app.as_str()), (PROTOCOL, APP));
        link.stop();
        receiver.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    #[test]
    fn a_reminder_rings_on_the_phone_and_done_there_ends_it_everywhere() {
        use relay_core::reminders as r;
        let (mac, phone, receiver) = paired("reminders");
        let folder = mac.join("home-folder");
        relay_core::settings::Settings::new(mac.join("config")).set("home_folder", &folder.to_string_lossy()).unwrap();
        let t = now();
        r::add(&folder, "Stretch", t + 60.0, false, r::Repeat::Never, t, &r::System).unwrap();
        r::add(&folder, "Pills", t + 120.0, true, r::Repeat::Daily, t, &r::System).unwrap();
        std::fs::write(folder.join("tasks.md"), "# Tasks\n- [ ] Book the dentist\n- [x] Pay rent\n").unwrap();
        let link = Link::start(&phone, "Kitchen phone", all_on());
        let taking = Taking { link: &link, seen: Default::default() };
        assert!(taking.next("the Mac saying it takes reminders", |e| match e { Event::Sessions { reminders, .. } => Some(*reminders), _ => None }));
        // Before any rings: the next one, and the open tasks.
        assert_eq!(taking.next("the next reminder", |e| match e { Event::Reminders { next, next_at, ringing, tasks } if ringing.is_empty() => Some((next.clone(), *next_at, tasks.clone())), _ => None }),
                   ("Stretch".to_string(), t + 60.0, vec!["Book the dentist".to_string()]));
        // Both ring (the keeper's look, two minutes on): a notice each, and the alarm among those ringing.
        assert_eq!(r::ring(&folder, t + 121.0, &r::System).len(), 2);
        let mut shown = vec![
            taking.next("a reminder's notice", |e| match e { Event::Show { notice, text, .. } if !notice.is_empty() => Some((notice.clone(), text.clone())), _ => None }),
            taking.next("an alarm's notice", |e| match e { Event::Show { notice, text, .. } if !notice.is_empty() => Some((notice.clone(), text.clone())), _ => None }),
        ];
        shown.sort();
        assert_eq!(shown, [("alarm".to_string(), "Pills".to_string()), ("reminder".to_string(), "Stretch".to_string())]);
        let ringing = taking.next("those ringing", |e| match e { Event::Reminders { ringing, .. } if ringing.len() == 2 => Some(ringing.clone()), _ => None });
        assert!(ringing.iter().any(|one| one.id == "r2" && one.alarm && one.missed.is_empty()));
        // Done on the alarm here: it stops in the file (the notch and the other phones go by it); a daily one stays for tomorrow.
        link.reminder_do("r2", "done", 0);
        wait("the alarm done on the Mac", || (!r::ringing(&folder).iter().any(|one| one.id == "r2")).then_some(()));
        assert!(r::all(&folder).iter().any(|one| one.id == "r2" && one.next().is_some()));
        assert_eq!(taking.next("the alarm gone from those ringing", |e| match e { Event::Reminders { ringing, .. } if ringing.len() == 1 => Some(ringing[0].id.clone()), _ => None }), "r1");
        // Snoozed from here: it rings again in five minutes.
        link.reminder_do("r1", "snooze", 5);
        let snoozed = wait("the reminder snoozed", || r::all(&folder).into_iter().find(|one| one.id == "r1" && !one.ringing()));
        assert!((snoozed.snooze - now() - 300.0).abs() < 30.0);
        // A task ticked here is done in tasks.md.
        link.task_done("Book the dentist");
        wait("the task ticked", || std::fs::read_to_string(folder.join("tasks.md")).ok().filter(|t| t.contains("- [x] Book the dentist")).map(|_| ()));
        taking.next("no open task left", |e| match e { Event::Reminders { tasks, .. } if tasks.is_empty() => Some(()), _ => None });
        link.stop();
        receiver.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    /// A Mac newer than the phone: what it says that the phone cannot read is let pass, and
    /// the connection and everything after it stay.
    #[test]
    fn what_a_newer_mac_says_that_the_phone_cannot_read_does_not_end_the_connection() {
        struct Newer;
        impl pair_net::receiver::Guest for Newer {
            fn wants(&self, _first: &[u8]) -> bool { true }
            fn serve(&self, _first: &[u8], mut channel: pair_net::channel::Channel<std::net::TcpStream>, caller: &pair_net::receiver::Caller) -> io::Result<()> {
                channel.send(&Message::Hello { protocol: PROTOCOL + 1, app: "9.9.9".into() })?;
                channel.send_bytes(br#"{"kind":"from_the_future","what":1}"#)?;
                channel.send_bytes(br#"{"kind":"show","id":"s"}"#)?;
                channel.send(&Message::Show { id: "t".into(), title: "Done".into(), text: "The tests pass.".into(), seconds: 0, notice: String::new(), session: String::new() })?;
                channel.stream().set_read_timeout(Some(Duration::from_millis(100)))?;
                while !caller.stop.load(Ordering::SeqCst) {
                    match channel.recv_bytes() {
                        Ok(bytes) => if matches!(Message::from_bytes(&bytes), Ok(Message::Ping)) { channel.send(&Message::Pong)? },
                        Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                        Err(e) => return Err(e),
                    }
                }
                Ok(())
            }
        }
        let (mac, phone, receiver) = paired("newer-mac");
        receiver.stop();
        let newer = Receiver::start(&mac, Identity::load_or_create(&mac).unwrap(), "Studio", 0, vec![Arc::new(Newer)]).unwrap();
        assert!(set_address(&phone, "127.0.0.1", newer.address.port()));
        let link = Link::start(&phone, "Kitchen phone", all_on());
        let taking = Taking { link: &link, seen: Default::default() };
        assert_eq!(taking.next("what the newer Mac speaks", |e| match e { Event::Mac { protocol, .. } => Some(*protocol), _ => None }), PROTOCOL + 1);
        assert_eq!(taking.next("what came after the unreadable", |e| match e { Event::Show { id, text, .. } => Some((id.clone(), text.clone())), _ => None }),
                   ("t".to_string(), "The tests pass.".to_string()));
        // Past the phone's "still there?" and its answer: still connected, never dropped.
        std::thread::sleep(Duration::from_millis(1800));
        taking.seen.borrow_mut().extend(link.events());
        assert!(!taking.seen.borrow().iter().any(|e| matches!(e, Event::Disconnected { .. })), "dropped: {:?}", taking.seen.borrow());
        assert!(link.there());
        link.stop();
        newer.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    /// A phone newer than the Mac: the same the other way.
    #[test]
    fn what_a_newer_phone_says_that_the_mac_cannot_read_does_not_end_the_connection() {
        let (mac, phone, receiver) = paired("newer-phone");
        let peer = Peers::load(&phone).receiver().cloned().unwrap();
        let mut channel = caller::open(&phone, &peer, "Kitchen phone", Duration::from_secs(2)).unwrap();
        channel.send(&Message::Device { state: DeviceState { protocol: PROTOCOL + 1, app: "9.9.9".into(), ..all_on() } }).unwrap();
        channel.stream().set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        // What the Mac speaks comes first.
        assert_eq!(channel.recv::<Message>().unwrap(), Message::Hello { protocol: PROTOCOL, app: APP.into() });
        channel.send_bytes(br#"{"kind":"from_the_future","what":1}"#).unwrap();
        channel.send_bytes(b"not even json").unwrap();
        channel.send(&Message::Ping).unwrap();
        let mut seen = vec![];
        loop {
            let message = channel.recv::<Message>().expect("the Mac kept the connection");
            if message == Message::Pong { break }
            seen.push(message);
            assert!(seen.len() < 50, "no answer to the ping: {seen:?}");
        }
        // And My devices says this phone is newer than this Mac.
        let device = wait("the device in the list", || devices::list(&mac, now()).into_iter().find(|d| d.here));
        assert_eq!(device.state.protocol, PROTOCOL + 1);
        assert!(crate::wire::mac_note(device.state.protocol).contains("update Droid Ears"));
        drop(channel);
        receiver.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    /// Where Apple delivers notifications to the phone reaches the Mac, is kept in the
    /// phone's folder, follows a change, and is told again over a new connection.
    #[test]
    fn a_phone_tells_the_mac_where_its_notifications_go() {
        let (mac, phone, receiver) = paired("push");
        let link = Link::start(&phone, "Kitchen phone", all_on());
        let token = "ab".repeat(32);
        link.push_token(&token, true);
        let device = wait("the device in the list", || devices::list(&mac, now()).into_iter().find(|d| d.here));
        let kept = wait("the token on the Mac", || devices::push_token(&mac, &device.key));
        assert_eq!(kept, devices::PushToken { token: token.clone(), sandbox: true });
        // A new token (iOS gives one now and then) replaces the old one.
        link.push_token(&"cd".repeat(32), false);
        wait("the new token", || devices::push_token(&mac, &device.key).filter(|t| t.token == "cd".repeat(32) && !t.sandbox));
        // Lost on the Mac, it is there again after the phone connects again.
        link.stop();
        wait("the device away", || (!devices::list(&mac, now())[0].here).then_some(()));
        devices::forget_push_token(&mac, &device.key);
        let again = Link::start(&phone, "Kitchen phone", all_on());
        again.push_token(&"cd".repeat(32), false);
        wait("the token told again", || devices::push_token(&mac, &device.key));
        // Not hex, or empty: nothing kept, the good one forgotten when it is empty.
        assert!(!devices::keep_push_token(&mac, &device.key, &devices::PushToken { token: "../../x".into(), sandbox: false }));
        again.push_token("", false);
        wait("no token wanted", || devices::push_token(&mac, &device.key).is_none().then_some(()));
        again.stop();
        receiver.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    /// The user wanted it so: a question waits until it is answered somewhere, and answered
    /// in one place it is gone from every other. A phone that comes (again) is given every
    /// question that still waits, and none that was answered while it was away.
    #[test]
    fn an_answer_anywhere_takes_the_ask_off_every_phone_and_a_phone_that_comes_gets_all_that_wait() {
        let (mac, phone, receiver) = paired("everywhere");
        let second = home("everywhere-second");
        let code = receiver.open_pairing().unwrap();
        assert_eq!(caller::pair(&second, &format!("127.0.0.1:{}", receiver.address.port()), &code, "Desk phone").unwrap(), "Studio");
        wait("the second phone kept on the Mac", || (Peers::load(&mac).list.len() == 2).then_some(()));
        std::thread::sleep(Duration::from_millis(50));
        let dir = mac.join("asks");
        let ask = |id: &str| Ask { id: id.into(), kind: Kind::Permission, pid: std::process::id(), at: now() - 1.0, place: "shop".into(), session: Default::default(),
                                   remote: false, questions: vec![], tool: "Bash".into(), detail: id.into(), terminal: String::new(), tty: String::new(), transcript: String::new(), call: String::new() };
        // Waiting before either phone is there: each is given both as it connects.
        asks::post(&dir, &ask("p-1")).unwrap();
        asks::post(&dir, &ask("p-2")).unwrap();
        let one = Link::start(&phone, "Kitchen phone", all_on());
        let two = Link::start(&second, "Desk phone", all_on());
        let (a, b) = (Taking { link: &one, seen: Default::default() }, Taking { link: &two, seen: Default::default() });
        for taking in [&a, &b] {
            let mut got: Vec<String> = (0..2).map(|_| taking.next("a waiting ask", |e| match e { Event::Ask { ask } => Some(ask.id.clone()), _ => None })).collect();
            got.sort();
            assert_eq!(got, ["p-1", "p-2"]);
        }
        // Answered on one phone: taken off the other too (and off the one that answered).
        one.reply("p-1", Reply::Allow);
        assert_eq!(wait("the answer on the Mac", || asks::reply(&dir, "p-1")), Reply::Allow);
        for taking in [&b, &a] { assert_eq!(taking.next("p-1 taken off", |e| match e { Event::Cancel { id } => Some(id.clone()), _ => None }), "p-1"); }
        // Answered at the notch or in the Pending window (the reply its hook waits for): gone
        // from both phones at once, before the hook has even tidied up.
        asks::answer(&dir, "p-2", &Reply::Deny).unwrap();
        for taking in [&a, &b] { assert_eq!(taking.next("p-2 taken off", |e| match e { Event::Cancel { id } => Some(id.clone()), _ => None }), "p-2"); }
        // The second phone goes; meanwhile the hooks tidy up and a new question comes.
        two.stop();
        std::thread::sleep(Duration::from_millis(300));
        drop(b);
        drop(two);
        asks::forget(&dir, "p-1");
        asks::forget(&dir, "p-2");
        asks::post(&dir, &ask("p-3")).unwrap();
        assert_eq!(a.next("the new one on the phone that stayed", |e| match e { Event::Ask { ask } => Some(ask.id.clone()), _ => None }), "p-3");
        // Back again: given what still waits, and only that.
        let again = Link::start(&second, "Desk phone", all_on());
        let c = Taking { link: &again, seen: Default::default() };
        c.next("connected again", |e| matches!(e, Event::Connected { .. }).then_some(()));
        assert_eq!(c.next("what still waits", |e| match e { Event::Ask { ask } => Some(ask.id.clone()), _ => None }), "p-3");
        std::thread::sleep(Duration::from_millis(600));
        c.seen.borrow_mut().extend(again.events());
        assert!(!c.seen.borrow().iter().any(|e| matches!(e, Event::Ask { .. })), "nothing answered meanwhile comes back");
        one.stop();
        again.stop();
        receiver.stop();
        for dir in [mac, phone, second] { let _ = std::fs::remove_dir_all(dir); }
    }

    #[test]
    fn a_mac_that_moved_is_found_again_and_a_namesake_is_not_trusted() {
        let (mac, phone, receiver) = paired("moved");
        let (stranger_home, real_port) = (home("moved-stranger"), receiver.address.port());
        relay_core::settings::Settings::new(stranger_home.join("config")).set("remote_receive", "on").unwrap();
        let stranger = Receiver::start(&stranger_home, Identity::load_or_create(&stranger_home).unwrap(), "Studio", 0, vec![Arc::new(Phones)]).unwrap();
        let kept = || { let p = Peers::load(&phone).receiver().cloned().unwrap(); (p.address, p.port) };

        // A Mac of the same name elsewhere, while the paired one is where it was: not even tried.
        let link = Link::start(&phone, "Kitchen phone", all_on());
        link.seen_at("127.0.0.1", stranger.address.port());
        wait("the connection", || link.there().then_some(()));
        assert_eq!(kept(), ("127.0.0.1".to_string(), real_port));
        link.stop();
        wait("the device away", || devices::list(&mac, now()).first().is_some_and(|d| !d.here).then_some(()));

        // The kept address is wrong now (the Mac got another port). The namesake is tried
        // and fails the handshake: the address is not taken over.
        assert!(set_address(&phone, "127.0.0.1", 1));
        let link = Link::start(&phone, "Kitchen phone", all_on());
        link.seen_at("127.0.0.1", stranger.address.port());
        std::thread::sleep(Duration::from_millis(900));
        assert!(!link.there());
        assert_eq!(kept(), ("127.0.0.1".to_string(), 1));
        // Seen where the paired Mac really is: connected, and that address is kept.
        link.seen_at("127.0.0.1", real_port);
        wait("the connection at the new address", || link.there().then_some(()));
        assert_eq!(kept(), ("127.0.0.1".to_string(), real_port));

        link.stop();
        receiver.stop();
        stranger.stop();
        for dir in [mac, phone, stranger_home] { let _ = std::fs::remove_dir_all(dir); }
    }

    #[test]
    fn text_words_and_a_photo_go_to_and_from_the_phone() {
        let (mac, phone, receiver) = paired("show");
        let link = Arc::new(Link::start(&phone, "Desk phone", all_on()));
        wait("the device there", || devices::list(&mac, now()).into_iter().find(|d| d.here));

        // The phone's app, answering as the real one does.
        let picture: Vec<u8> = (0..70_000u32).map(|n| (n % 251) as u8).collect();
        let (app, sent) = (link.clone(), picture.clone());
        let got: Arc<Mutex<Vec<Event>>> = Default::default();
        let kept = got.clone();
        let acting = std::thread::spawn(move || {
            let began = Instant::now();
            while began.elapsed() < Duration::from_secs(8) {
                for event in app.events() {
                    match &event {
                        Event::Show { id, .. } | Event::Speak { id, .. } => app.done(id, ""),
                        Event::Look { id, camera } if camera == "front" => app.done(id, "The front camera is covered."),
                        Event::Look { id, .. } => app.photo(id, &sent),
                        _ => {}
                    }
                    kept.lock().unwrap().push(event);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });

        assert_eq!(devices::show(&mac, "", "Done", "The tests pass.", 20).unwrap(), "Desk phone");
        assert_eq!(devices::say(&mac, "Desk phone", "The tests pass.").unwrap(), "Desk phone");
        // A photo larger than one frame arrives whole.
        let file = devices::look(&mac, "", "wide", Duration::from_secs(5)).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), picture);
        // What the phone could not do comes back in its own words.
        assert_eq!(devices::look(&mac, "", "front", Duration::from_secs(5)).unwrap_err(), "The front camera is covered.");
        let events = got.lock().unwrap().clone();
        assert!(events.iter().any(|e| matches!(e, Event::Show { title, text, seconds: 20, .. } if title == "Done" && text == "The tests pass.")));
        assert!(events.iter().any(|e| matches!(e, Event::Speak { text, .. } if text == "The tests pass.")));

        // The camera switched off on the phone: the Mac does not even ask.
        link.set_state(DeviceState { camera: false, ..all_on() });
        wait("the switch known on the Mac", || (!devices::list(&mac, now())[0].state.camera).then_some(()));
        assert!(devices::look(&mac, "", "wide", Duration::from_secs(3)).unwrap_err().contains("switched off on the device"));
        // Photos switched off on the Mac for this device: the same.
        link.set_state(all_on());
        wait("the switch back", || devices::list(&mac, now())[0].state.camera.then_some(()));
        let fingerprint = devices::list(&mac, now())[0].fingerprint.clone();
        assert!(devices::set(&mac, &fingerprint, |p| p.look = false));
        std::thread::sleep(Duration::from_millis(1200));
        assert!(devices::look(&mac, "", "wide", Duration::from_secs(3)).unwrap_err().contains("switched off on the Mac"));

        // What is said after the name: whole on the Mac once it ended, and taken once.
        let sound: Vec<u8> = (0..50_000u32).map(|n| (n % 13) as u8).collect();
        link.heard("h-1");
        link.sound("h-1", &sound);
        assert!(devices::take_said(&mac).is_empty(), "not before it ended");
        link.heard_end("h-1");
        let said = wait("what was said", || devices::take_said(&mac).pop());
        assert_eq!((said.id.as_str(), said.sound.len()), ("h-1", sound.len()));
        assert_eq!(said.sound, sound);
        assert!(devices::take_said(&mac).is_empty());

        // The live view: pictures are taken only while the Mac asked for them, kept in
        // memory, and gone when it no longer wants them.
        let key = devices::list(&mac, now())[0].key.clone();
        link.view(&[1, 2, 3], &[]);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(devices::view(&key, Duration::from_secs(5)), None, "not asked for: not taken");
        assert!(devices::set(&mac, &fingerprint, |p| p.look = true));
        devices::watch(&mac, &key, true);
        wait("the phone asked for its view", || got.lock().unwrap().iter().any(|e| *e == Event::Watch { on: true }).then_some(()));
        link.view(&[0xff, 0xd8, 7, 7], &[0.25, 0.1, 0.5, 0.8]);
        let seen = wait("the picture on the Mac", || devices::view(&key, Duration::from_secs(5)));
        assert_eq!(seen, devices::View { picture: vec![0xff, 0xd8, 7, 7], person: vec![0.25, 0.1, 0.5, 0.8] });
        link.view(&vec![0u8; PIECE + 1], &[]);
        devices::watch(&mac, &key, false);
        wait("the phone told to stop", || got.lock().unwrap().iter().any(|e| *e == Event::Watch { on: false }).then_some(()));
        assert_eq!(devices::view(&key, Duration::from_secs(5)), None, "no longer wanted: gone from memory");
        // Stopped on the phone itself: the Mac wants it no more, and tells the phone so.
        devices::watch(&mac, &key, true);
        wait("asked again", || (got.lock().unwrap().iter().filter(|e| **e == Event::Watch { on: true }).count() == 2).then_some(()));
        link.unwatch();
        wait("the Mac lets go", || (!devices::watched(&mac, &key)).then_some(()));
        wait("and says so", || (got.lock().unwrap().iter().filter(|e| **e == Event::Watch { on: false }).count() == 2).then_some(()));

        // Following ended on the phone itself: the Mac no longer wants it.
        devices::follow_want(&mac, &devices::list(&mac, now())[0].key, true);
        link.set_state(DeviceState { following: true, ..all_on() });
        wait("following known on the Mac", || devices::list(&mac, now())[0].state.following.then_some(()));
        assert!(devices::follow_wanted(&mac, &devices::list(&mac, now())[0].key));
        link.set_state(all_on());
        wait("following no longer wanted", || (!devices::follow_wanted(&mac, &devices::list(&mac, now())[0].key)).then_some(()));

        // Where the person is, for the one who steers: fresh, then stale.
        link.target(-20.0, 2.5, 0.8);
        link.pose(1.0, 2.0, 90.0, 4.0);
        let key = devices::list(&mac, now())[0].key.clone();
        let target = wait("the target", || devices::target(&key, Duration::from_secs(1)));
        assert_eq!(target, devices::Target { bearing: -20.0, distance: 2.5, sure: 0.8 });
        assert_eq!(wait("the pose", || devices::pose(&key, Duration::from_secs(1))).tilt, 4.0);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(devices::target(&key, Duration::from_millis(200)), None, "an old one is not steered by");

        link.stop();
        acting.join().unwrap();
        receiver.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    /// A long dictation: the phone sends sound without a pause for longer than it waits to
    /// hear from the Mac. It used to give up on the Mac then (the Mac asked "still there?"
    /// only when the phone was silent), dropping the recording halfway.
    #[test]
    fn a_long_dictation_keeps_the_connection_and_arrives_whole() {
        let (mac, phone, receiver) = paired("long");
        let link = Link::start(&phone, "Kitchen phone", all_on());
        let taking = Taking { link: &link, seen: Default::default() };
        taking.next("the connection", |e| matches!(e, Event::Connected { .. }).then_some(()));
        wait("the device there", || devices::list(&mac, now()).into_iter().find(|d| d.here));
        // As the phone sends it: a piece about every 85 ms (16 kHz, 16-bit), for longer
        // than the phone waits to hear from the Mac.
        link.dictate("d-1");
        let piece: Vec<u8> = (0..2730u32).map(|n| (n % 251) as u8).collect();
        let began = Instant::now();
        let mut sent = 0;
        while began.elapsed() < GONE_AFTER + Duration::from_secs(2) {
            link.sound("d-1", &piece);
            sent += piece.len();
            std::thread::sleep(Duration::from_millis(85));
        }
        assert!(link.there(), "still connected after {:?} of talking", began.elapsed());
        link.heard_end("d-1");
        let said = wait("the whole dictation", || devices::take_said(&mac).pop());
        assert_eq!((said.id.as_str(), said.dictation, said.sound.len()), ("d-1", true, sent));
        taking.seen.borrow_mut().extend(link.events());
        assert!(!taking.seen.borrow().iter().any(|e| matches!(e, Event::Disconnected { .. })), "never dropped: {:?}", taking.seen.borrow());

        // Two minutes given at once (as the pretend phone does): whole too.
        link.dictate("d-2");
        let long: Vec<u8> = (0..16_000 * 2 * 120u32).map(|n| (n % 241) as u8).collect();
        link.sound("d-2", &long);
        link.heard_end("d-2");
        let said = wait("two minutes", || devices::take_said(&mac).pop());
        assert_eq!((said.id.as_str(), said.sound.len()), ("d-2", long.len()));
        assert_eq!(said.sound, long);

        link.stop();
        receiver.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    /// The Mac goes away in the middle of a dictation and comes back: what was said
    /// meanwhile is kept on the phone and sent once it is back, and the Mac gets the whole
    /// recording once. Away too long, what was kept is let go and the app is told.
    #[test]
    fn a_recording_outlives_a_short_absence_of_the_mac_and_arrives_once() {
        let (mac, phone, receiver) = paired("away");
        let link = Link::start(&phone, "Kitchen phone", all_on());
        let taking = Taking { link: &link, seen: Default::default() };
        taking.next("the connection", |e| matches!(e, Event::Connected { .. }).then_some(()));
        let first: Vec<u8> = (0..64_000u32).map(|n| (n % 251) as u8).collect();
        let second: Vec<u8> = (0..48_000u32).map(|n| (n % 239) as u8).collect();
        link.dictate("d-1");
        link.sound("d-1", &first);
        // While it is said, the Mac sees all of it so far (for the live words), and takes nothing.
        let so_far = wait("the sound so far on the Mac", || devices::hearing(&mac).into_iter()
            .find(|s| s.id == "d-1" && devices::sound_so_far(&mac, &s.key, "d-1") == first));
        assert!(so_far.dictation);
        assert!(devices::still_hearing(&mac, &so_far.key, "d-1"));
        assert!(devices::take_said(&mac).is_empty());

        // The Mac goes; the rest is said meanwhile, and the recording ends.
        receiver.stop();
        taking.next("the Mac away", |e| matches!(e, Event::Disconnected { .. }).then_some(()));
        link.sound("d-1", &second);
        link.heard_end("d-1");
        // It is back (at another port, found again as the app finds it).
        let receiver = Receiver::start(&mac, Identity::load_or_create(&mac).unwrap(), "Studio", 0, vec![Arc::new(Phones)]).unwrap();
        assert!(set_address(&phone, "127.0.0.1", receiver.address.port()));
        taking.next("connected again", |e| matches!(e, Event::Connected { .. }).then_some(()));
        let said = wait("the whole recording", || devices::take_said(&mac).pop());
        assert_eq!((said.id.as_str(), said.dictation), ("d-1", true));
        assert_eq!(said.sound, [first.clone(), second.clone()].concat(), "whole, in order, nothing twice");
        assert!(!devices::still_hearing(&mac, &said.key, "d-1"));
        // Proven on the Mac: not kept, so not sent again by the next connection; and one the
        // Mac already took is not taken twice, whatever a phone sends.
        wait("let go once the Mac has it", || link.shared.kept.lock().unwrap().list.is_empty().then_some(()));
        receiver.stop();
        taking.next("away again", |e| matches!(e, Event::Disconnected { .. }).then_some(()));
        let receiver = Receiver::start(&mac, Identity::load_or_create(&mac).unwrap(), "Studio", 0, vec![Arc::new(Phones)]).unwrap();
        assert!(set_address(&phone, "127.0.0.1", receiver.address.port()));
        taking.next("connected once more", |e| matches!(e, Event::Connected { .. }).then_some(()));
        link.begin(Message::Dictate { id: "d-1".into() }, "d-1");
        link.sound("d-1", &first);
        link.heard_end("d-1");
        std::thread::sleep(Duration::from_millis(600));
        assert!(devices::take_said(&mac).is_empty(), "taken once only");

        // Away for too long: let go, and said so.
        link.dictate("d-2");
        link.sound("d-2", &first);
        receiver.stop();
        taking.next("away a third time", |e| matches!(e, Event::Disconnected { .. }).then_some(()));
        link.sound("d-2", &second);
        let (id, why) = taking.next("the recording let go", |e| match e { Event::Lost { id, why } => Some((id.clone(), why.clone())), _ => None });
        assert_eq!(id, "d-2");
        assert!(why.contains("away"), "{why}");
        link.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    /// A recording longer than what is kept still goes while connected, but a lost
    /// connection loses it, and the app is told at once.
    #[test]
    fn a_recording_too_long_to_keep_is_said_lost_when_the_connection_goes() {
        let (mac, phone, receiver) = paired("toolong");
        let link = Link::start(&phone, "Kitchen phone", all_on());
        let taking = Taking { link: &link, seen: Default::default() };
        taking.next("the connection", |e| matches!(e, Event::Connected { .. }).then_some(()));
        link.heard("h-1");
        link.sound("h-1", &vec![1u8; MOST_KEPT + 2]);
        assert!(!link.shared.kept.lock().unwrap().list[0].whole);
        receiver.stop();
        let (id, why) = taking.next("lost", |e| match e { Event::Lost { id, why } => Some((id.clone(), why.clone())), _ => None });
        assert_eq!(id, "h-1");
        assert!(why.contains("too long"));
        link.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    #[test]
    fn a_new_session_is_started_only_where_allowed_and_only_in_an_offered_folder() {
        let (mac, phone, receiver) = paired("start");
        let link = Link::start(&phone, "Kitchen phone", all_on());
        let taking = Taking { link: &link, seen: Default::default() };
        let device = wait("the device there", || devices::list(&mac, now()).into_iter().find(|d| d.here));
        let started = |taking: &Taking, id: &str| { let id = id.to_string(); taking.next("the outcome of a start", move |e| match e { Event::Started { id: got, problem, .. } if *got == id => Some(problem.clone()), _ => None }) };

        // Nothing was offered yet: no folder is opened, whatever is sent.
        link.start_session("n-1", "/etc", "");
        assert!(started(&taking, "n-1").contains("not one of the Mac's recent project folders"));
        link.want_folders();
        taking.next("the folders", |e| matches!(e, Event::Folders { .. }).then_some(()));
        link.start_session("n-2", "rm -rf ~", "hello");
        assert!(started(&taking, "n-2").contains("not one of the Mac's recent project folders"));

        // "Listening" off for this device on the Mac: no folders, and no start.
        assert!(devices::set(&mac, &device.fingerprint, |p| p.listen = false));
        std::thread::sleep(Duration::from_millis(1200));
        link.want_folders();
        let (folders, problem) = taking.next("no folders", |e| match e { Event::Folders { folders, problem } => Some((folders.len(), problem.clone())), _ => None });
        assert_eq!(folders, 0);
        assert!(problem.contains("switched off on the Mac"));
        link.start_session("n-3", "/etc", "");
        assert!(started(&taking, "n-3").contains("switched off on the Mac"));

        // Messages off on the phone itself: the same.
        assert!(devices::set(&mac, &device.fingerprint, |p| p.listen = true));
        link.set_state(DeviceState { messages: false, ..all_on() });
        wait("the switch known on the Mac", || (!devices::list(&mac, now())[0].state.messages).then_some(()));
        std::thread::sleep(Duration::from_millis(1200));
        link.start_session("n-4", "/etc", "");
        assert!(started(&taking, "n-4").contains("Messages are switched off on this phone"));

        // A start that finished while the phone was away (its connection lost while Claude
        // was starting): the outcome reaches it on the next connection.
        link.stop();
        wait("the device away", || (!devices::list(&mac, now())[0].here).then_some(()));
        devices::start_finished(&mac, &device.key, Message::Started { id: "n-5".into(), session: "s-5".into(), title: "shop".into(), problem: String::new() });
        let link = Link::start(&phone, "Kitchen phone", all_on());
        let taking = Taking { link: &link, seen: Default::default() };
        assert_eq!(started(&taking, "n-5"), "");

        link.stop();
        receiver.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }

    #[test]
    fn a_phone_that_was_forgotten_gets_nothing() {
        let (mac, phone, receiver) = paired("forgotten");
        let mut peers = Peers::load(&mac);
        peers.list.clear();
        peers.save().unwrap();
        let link = Link::start(&phone, "Stranger", all_on());
        std::thread::sleep(Duration::from_millis(700));
        assert!(!link.there());
        assert!(link.events().iter().all(|e| matches!(e, Event::Disconnected { .. })));
        assert!(devices::list(&mac, now()).is_empty());
        link.stop();
        receiver.stop();
        for dir in [mac, phone] { let _ = std::fs::remove_dir_all(dir); }
    }
}

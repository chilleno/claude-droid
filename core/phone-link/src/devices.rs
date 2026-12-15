//! The Mac's side of a device: a phone that is a screen, a speaker, a microphone and a
//! camera for this Mac. See `device` for the phone's side.
//!
//! A device keeps one connection open. While it is there:
//! - every question and permission waiting on this Mac is shown on it too, and an answer
//!   given there counts as one given at the notch;
//! - what is left for it in its `out` folder is sent: text to show, words to say, "take a
//!   photo". Programs that are not the app (phonectl, which Claude uses) leave things
//!   there; that is why it is a folder and not memory;
//! - what it sends is put in its `in` folder (a photo, "done"), and what is said to it in
//!   `heard`.
//!
//! `devices/KEY/state.json` says what the device last told of itself and when it was last
//! there; a device not heard of for a few seconds is away.

use crate::wire::{DeviceState, Message};
use pair_net::channel::{read, Channel};
use pair_net::keys::{fingerprint, hex, unhex, Peer, Peers};
use pair_net::receiver::{Caller, Guest};
use relay_core::asks;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A device not heard of for this long is away.
const AWAY_AFTER: f64 = 6.0;
/// The largest photo taken, and the most sound kept of one thing said (about five minutes).
const MOST_PHOTO: u64 = 20 * 1024 * 1024;
const MOST_SOUND: u64 = 10 * 1024 * 1024;

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

fn safe(id: &str) -> bool { !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') }

/// Where a device's files are.
pub fn folder(home: &Path, key: &str) -> PathBuf { home.join("devices").join(key) }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    state: DeviceState,
    /// When it was last there, seconds since 1970; 0 once it said goodbye.
    #[serde(default)]
    at: f64,
}

fn keep(home: &Path, key: &str, state: &DeviceState, at: f64) {
    let dir = folder(home, key);
    let _ = std::fs::create_dir_all(&dir);
    let beside = dir.join("state.new");
    if let Ok(text) = serde_json::to_string(&Kept { state: state.clone(), at }) {
        if std::fs::write(&beside, text).is_ok() { let _ = std::fs::rename(&beside, dir.join("state.json")); }
    }
}

/// A device paired with this Mac.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// Its public key, hex: also the name of its folder.
    pub key: String,
    pub fingerprint: String,
    pub name: String,
    /// A room, or "droid".
    pub place: String,
    /// It is connected right now.
    pub here: bool,
    pub state: DeviceState,
    /// What this Mac lets it do and asks of it.
    pub asks: bool,
    pub notices: bool,
    pub look: bool,
    pub listen: bool,
}

/// The devices paired with this Mac, those that are there first.
pub fn list(home: &Path, now: f64) -> Vec<Device> {
    let mut all: Vec<Device> = Peers::load(home).list.into_iter().filter(|p| p.device).map(|p| {
        let kept: Kept = std::fs::read_to_string(folder(home, &p.key).join("state.json")).ok()
            .and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        Device { fingerprint: unhex(&p.key).map(|k| fingerprint(&k)).unwrap_or_default(), here: now - kept.at < AWAY_AFTER,
                 state: kept.state, key: p.key, name: p.name, place: p.place, asks: p.asks, notices: p.notices, look: p.look, listen: p.listen }
    }).collect();
    all.sort_by_key(|d| !d.here);
    all
}

fn same(a: &str, b: &str) -> bool { !a.trim().is_empty() && a.trim().eq_ignore_ascii_case(b.trim()) }

/// The device meant by `which`: its name, its place or its fingerprint; nothing means the
/// only one there is. It must be there. The error is for the one who asked, in words.
pub fn find(home: &Path, which: &str, now: f64) -> Result<Device, String> {
    let all = list(home, now);
    if all.is_empty() { return Err("No device is paired with this Mac.".into()) }
    let names = || all.iter().map(|d| if d.place.is_empty() { d.name.clone() } else { format!("{} ({})", d.name, d.place) }).collect::<Vec<_>>().join(", ");
    let matching: Vec<&Device> = if which.trim().is_empty() { all.iter().collect() }
        else { all.iter().filter(|d| same(&d.name, which) || same(&d.place, which) || d.fingerprint == which.trim()).collect() };
    if matching.is_empty() { return Err(format!("No device is called \"{}\" or stands there. The devices: {}.", which.trim(), names())) }
    let here: Vec<&Device> = matching.iter().copied().filter(|d| d.here).collect();
    match here.len() {
        0 => Err(format!("{} is not there right now (the app is closed, or the phone sleeps).", matching[0].name)),
        1 => Ok(here[0].clone()),
        _ if which.trim().is_empty() => Err(format!("Several devices are there; say which: {}.", names())),
        _ => Ok(here[0].clone()),
    }
}

/// Where a device stands, and what this Mac asks of it. True when it was found and kept.
pub fn set(home: &Path, which: &str, change: impl Fn(&mut Peer)) -> bool {
    let mut peers = Peers::load(home);
    let mut found = false;
    for p in peers.list.iter_mut().filter(|p| p.device) {
        if p.key == which || unhex(&p.key).map(|k| fingerprint(&k)).as_deref() == Some(which) { change(p); found = true }
    }
    found && peers.save().is_ok()
}

/// A new id for something sent to a device.
pub fn new_id() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    format!("{}-{}-{}", (now() * 1000.0) as u64, std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst))
}

fn id_of(message: &Message) -> Option<&str> {
    match message {
        Message::Show { id, .. } | Message::Speak { id, .. } | Message::Look { id, .. } | Message::Words { id, .. } => Some(id),
        _ => None,
    }
}

/// Leave a message for a device; its connection sends it within a moment.
pub fn send(home: &Path, key: &str, message: &Message) -> io::Result<()> {
    let out = folder(home, key).join("out");
    std::fs::create_dir_all(&out)?;
    let name = id_of(message).filter(|id| safe(id)).map(str::to_string).unwrap_or_else(new_id);
    let beside = out.join(format!("{name}.new"));
    std::fs::write(&beside, message.to_bytes())?;
    std::fs::rename(&beside, out.join(format!("{name}.json")))
}

/// What became of something sent: nothing yet, done, or why not.
pub fn outcome(home: &Path, key: &str, id: &str) -> Option<Result<(), String>> {
    let dir = folder(home, key).join("in");
    if let Ok(why) = std::fs::read_to_string(dir.join(format!("{id}.error"))) { return Some(Err(why)) }
    dir.join(format!("{id}.done")).exists().then_some(Ok(()))
}

fn wait_for<T>(within: Duration, look: impl Fn() -> Option<T>) -> Option<T> {
    let began = Instant::now();
    loop {
        if let Some(found) = look() { return Some(found) }
        if began.elapsed() >= within { return None }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn forget_outcome(home: &Path, key: &str, id: &str) {
    for ending in ["done", "error", "part"] { let _ = std::fs::remove_file(folder(home, key).join("in").join(format!("{id}.{ending}"))); }
}

fn sent_and_done(home: &Path, device: &Device, message: Message, id: &str, within: Duration) -> Result<(), String> {
    send(home, &device.key, &message).map_err(|e| format!("It could not be left for {}: {e}", device.name))?;
    let result = wait_for(within, || outcome(home, &device.key, id));
    forget_outcome(home, &device.key, id);
    match result {
        Some(Ok(())) => Ok(()),
        Some(Err(why)) => Err(why),
        None => { let _ = std::fs::remove_file(folder(home, &device.key).join("out").join(format!("{id}.json")));
                  Err(format!("{} did not answer in time.", device.name)) }
    }
}

/// Show text on a device. Answers the device's name.
pub fn show(home: &Path, which: &str, title: &str, text: &str, seconds: u32) -> Result<String, String> {
    let device = find(home, which, now())?;
    let id = new_id();
    sent_and_done(home, &device, Message::Show { id: id.clone(), title: title.into(), text: text.into(), seconds, notice: String::new(), session: String::new() }, &id, Duration::from_secs(5))?;
    Ok(device.name)
}

/// Have a device say something aloud. Answers the device's name once it began to speak.
pub fn say(home: &Path, which: &str, text: &str) -> Result<String, String> {
    let device = find(home, which, now())?;
    let id = new_id();
    // Longer than for showing: the Mac's own voice may first have to be loaded.
    sent_and_done(home, &device, Message::Speak { id: id.clone(), text: text.into() }, &id, Duration::from_secs(15))?;
    Ok(device.name)
}

/// Have a device take one photo. Answers where the picture is: a file the one who asked
/// reads and then removes.
pub fn look(home: &Path, which: &str, camera: &str, within: Duration) -> Result<PathBuf, String> {
    let device = find(home, which, now())?;
    let id = new_id();
    send(home, &device.key, &Message::Look { id: id.clone(), camera: camera.into() }).map_err(|e| format!("It could not be left for {}: {e}", device.name))?;
    let dir = folder(home, &device.key).join("in");
    let picture = dir.join(format!("{id}.jpg"));
    let result = wait_for(within, || if picture.exists() { Some(Ok(())) } else { outcome(home, &device.key, &id) });
    match result {
        Some(Ok(())) if picture.exists() => Ok(picture),
        Some(Err(why)) => { forget_outcome(home, &device.key, &id); Err(why) }
        _ => { forget_outcome(home, &device.key, &id);
               let _ = std::fs::remove_file(folder(home, &device.key).join("out").join(format!("{id}.json")));
               Err(format!("{} did not send a photo in time.", device.name)) }
    }
}

/// Something said to a device after its name, whole: the sound (16 kHz, 16-bit, mono) and
/// which device heard it. Taken once: the files go.
///
/// `dictation`: it was said with the Talk button: the words go back to the device, for the
/// user to read before sending, and to no session.
pub struct Said { pub key: String, pub id: String, pub sound: Vec<u8>, pub dictation: bool }

/// What was said to the devices and is whole, oldest first. The app takes it, understands
/// it and hands the words on.
pub fn take_said(home: &Path) -> Vec<Said> {
    let mut all = vec![];
    for device in Peers::load(home).list.iter().filter(|p| p.device) {
        let dir = folder(home, &device.key).join("heard");
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut ended: Vec<String> = entries.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".end").map(str::to_string)).collect();
        ended.sort();
        for id in ended {
            let sound = std::fs::read(dir.join(format!("{id}.pcm"))).unwrap_or_default();
            let _ = std::fs::remove_file(dir.join(format!("{id}.pcm")));
            let _ = std::fs::remove_file(dir.join(format!("{id}.end")));
            let dictation = std::fs::remove_file(dir.join(format!("{id}.dictate"))).is_ok();
            // A dictation is answered even when nothing was heard: the device waits for it.
            if !sound.is_empty() || dictation { all.push(Said { key: device.key.clone(), id, sound, dictation }) }
        }
    }
    all
}

/// Something being said to a device right now that has not ended: which device, its id,
/// and whether it is a dictation (the Talk button).
#[derive(Clone, Debug, PartialEq)]
pub struct Hearing { pub key: String, pub id: String, pub dictation: bool }

/// What is being said to the devices right now, for the live words. Nothing is taken:
/// `take_said` takes it once it ended.
///
/// A recording whose sound stopped coming without an end (the phone's app was closed, or
/// it never came back) is not being said any more: after `ABANDONED` its files go, and it is
/// left out. A phone that comes back sends it again from its beginning.
pub fn hearing(home: &Path) -> Vec<Hearing> {
    hearing_at(home, std::time::SystemTime::now())
}

/// A recording whose sound has not grown for this long, and that did not end, was given up.
/// A phone sends sound all the time while it records, silence too; only one that filled
/// its file (`MOST_SOUND`, minutes of sound) stops growing while it is said, and is given
/// ten times as long.
pub const ABANDONED: Duration = Duration::from_secs(60);

fn hearing_at(home: &Path, now: std::time::SystemTime) -> Vec<Hearing> {
    let mut all = vec![];
    for device in Peers::load(home).list.iter().filter(|p| p.device) {
        let dir = folder(home, &device.key).join("heard");
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut open: Vec<String> = entries.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".pcm").map(str::to_string)).collect();
        open.sort();
        for id in open.into_iter().filter(|id| !dir.join(format!("{id}.end")).exists()) {
            let sound = dir.join(format!("{id}.pcm"));
            let (quiet, size) = std::fs::metadata(&sound).ok()
                .map(|m| (m.modified().ok().and_then(|at| now.duration_since(at).ok()).unwrap_or_default(), m.len())).unwrap_or_default();
            if quiet >= if size * 10 >= MOST_SOUND * 9 { ABANDONED * 10 } else { ABANDONED } {
                let _ = std::fs::remove_file(&sound);
                let _ = std::fs::remove_file(dir.join(format!("{id}.dictate")));
                eprintln!("DEVICE: a recording from {:.8} that never ended was given up", device.key);
                continue
            }
            all.push(Hearing { key: device.key.clone(), dictation: dir.join(format!("{id}.dictate")).exists(), id });
        }
    }
    all
}

/// All the sound so far of something still being said (16 kHz, 16-bit, mono).
pub fn sound_so_far(home: &Path, key: &str, id: &str) -> Vec<u8> {
    if !safe(id) { return vec![] }
    std::fs::read(folder(home, key).join("heard").join(format!("{id}.pcm"))).unwrap_or_default()
}

/// How much sound there is so far of something still being said, in bytes (0: none).
pub fn sound_size(home: &Path, key: &str, id: &str) -> u64 {
    if !safe(id) { return 0 }
    std::fs::metadata(folder(home, key).join("heard").join(format!("{id}.pcm"))).map_or(0, |m| m.len())
}

/// Still being said: it has not ended, and was not taken.
pub fn still_hearing(home: &Path, key: &str, id: &str) -> bool {
    let dir = folder(home, key).join("heard");
    safe(id) && dir.join(format!("{id}.pcm")).exists() && !dir.join(format!("{id}.end")).exists()
}

/// What a device shows for something Claude did in the session called `name` (its title,
/// or its folder; empty: not known), or nothing when it is not worth the screen. A question
/// or a permission is not announced on a device that shows it anyway.
pub fn notice(event: &str, shows_asks: bool, name: &str) -> Option<String> {
    let name = name.trim();
    let who = if name.is_empty() { "Claude" } else { name };
    Some(match event {
        "done" => format!("{who} finished"),
        "idle" => format!("{who} is waiting for you"),
        "error" if name.is_empty() => "Something went wrong".into(),
        "error" => format!("Something went wrong in {who}"),
        "question" if !shows_asks => format!("{who} has a question"),
        "permission" if !shows_asks => format!("{who} asks for permission"),
        _ => return None,
    })
}

/// Tell every device that is there, and takes notices, what Claude did: a passing notice
/// that names the session, with its folder and branch under it, and its id when it is found
/// here (a tap on the notice opens its conversation). Answers how many were told.
pub fn notify(home: &Path, event: &str, session: &relay_core::session::SessionInfo, now: f64) -> usize {
    let name = if session.title.trim().is_empty() { session.folder() } else { session.title.clone() };
    // Looked for once, and only when some device is told.
    let mut about: Option<String> = None;
    let mut told = 0;
    for device in list(home, now).into_iter().filter(|d| d.here && d.notices && d.state.messages) {
        let Some(title) = notice(event, device.asks, &name) else { continue };
        let session_id = about.get_or_insert_with(|| session_of(home, session)).clone();
        // `seconds`: how long a device older than notices keeps it on its screen.
        let message = Message::Show { id: new_id(), title, text: session.line(), seconds: 60, notice: event.into(), session: session_id };
        if send(home, &device.key, &message).is_ok() { told += 1 }
    }
    told
}

/// Claude Code's id of the session `session` tells of: of this Mac's sessions in its folder
/// (those of its title, when there are any), the one heard from last. Empty when none is.
pub fn session_of(home: &Path, session: &relay_core::session::SessionInfo) -> String {
    if session.cwd.is_empty() { return String::new() }
    let user = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let all = relay_core::sessions::local(&user, &home.join("asks"), relay_core::sessions::ps_procs);
    let here: Vec<_> = all.iter().filter(|s| s.info.cwd == session.cwd && s.info.computer.is_empty()).collect();
    let titled: Vec<_> = here.iter().copied().filter(|s| !session.title.is_empty() && s.info.title == session.title).collect();
    let pick = if titled.is_empty() { here } else { titled };
    pick.into_iter().max_by(|a, b| a.updated.total_cmp(&b.updated)).map(|s| s.id.clone()).unwrap_or_default()
}

// ---- where Apple delivers notifications to a phone ----
//
// A phone whose app is not in front hears nothing over its connection (iOS stops the app),
// so what Claude did reaches it as a notification Apple delivers. The phone tells this Mac
// the address (Apple's token for the app); it is kept in the phone's folder.

/// Where Apple delivers notifications to one phone's app.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PushToken {
    /// Apple's token for the app on that phone, hex.
    pub token: String,
    /// The app was built for Apple's development service, not the production one.
    #[serde(default)]
    pub sandbox: bool,
}

/// Apple's tokens are hex, 32 bytes today; longer ones are allowed for, nothing else is.
pub fn token_fine(token: &str) -> bool { (16..=400).contains(&token.len()) && token.len() % 2 == 0 && token.chars().all(|c| c.is_ascii_hexdigit()) }

fn push_file(home: &Path, key: &str) -> PathBuf { folder(home, key).join("push.json") }

/// The token a phone gave, when it gave one.
pub fn push_token(home: &Path, key: &str) -> Option<PushToken> {
    std::fs::read(push_file(home, key)).ok().and_then(|bytes| serde_json::from_slice::<PushToken>(&bytes).ok()).filter(|t| token_fine(&t.token))
}

/// Keep what a phone said; an empty token means it wants no notifications. True when it
/// changed what was kept.
pub fn keep_push_token(home: &Path, key: &str, token: &PushToken) -> bool {
    let was = push_token(home, key);
    if token.token.is_empty() { forget_push_token(home, key); return was.is_some() }
    if !token_fine(&token.token) || was.as_ref() == Some(token) { return false }
    let file = push_file(home, key);
    let _ = std::fs::create_dir_all(folder(home, key));
    let beside = file.with_extension("new");
    serde_json::to_vec(token).ok().is_some_and(|bytes| std::fs::write(&beside, bytes).is_ok() && std::fs::rename(&beside, &file).is_ok())
}

/// Apple said the token is no longer good (the app was removed, or it never was good).
pub fn forget_push_token(home: &Path, key: &str) { let _ = std::fs::remove_file(push_file(home, key)); }

/// What was said to a device, as the message for the session: the words, and where they
/// came from, so that Claude answers there.
pub fn said_message(text: &str, name: &str, place: &str) -> String { from_phone(text, name, place, "Said aloud to", "not typed") }

/// The same for what was written on the phone for one session.
pub fn written_message(text: &str, name: &str, place: &str) -> String { from_phone(text, name, place, "Written on", "by the user, who is there now") }

fn from_phone(text: &str, name: &str, place: &str, how: &str, note: &str) -> String {
    let wher = if place.trim().is_empty() { format!("the phone \"{name}\"") } else { format!("the phone \"{name}\" ({})", place.trim()) };
    format!("{}\n\n[{how} {wher}, {note}. Your answer is read aloud to them there and shown on its screen: begin with \
             what they need to hear, in a sentence or two. Longer work goes on here as usual.]", text.trim())
}

// ---- the answer goes back to the phone that asked ----
//
// A phone that wrote or spoke to a session is owed that session's answer. This Mac waits
// for the session to finish its turn, reads what Claude said last, and sends it to that
// phone: shown whole, its beginning said aloud. Claude does nothing for it.

// Kept in the phone's folder by relay_core, so that the home session's answer to a report can
// be owed to a phone too (`relay_core::home::report`).
pub use relay_core::owed::{answer_done, awaited, expect_answer, Awaited};

// ---- a message that waits for its session to be idle ----
//
// Typing into a session while Claude works there could answer a dialog it has open, so a
// message for a session that is busy, or waits for an answer, is kept in the phone's folder
// instead and typed in once the session is idle. The phone is never held up meanwhile.

/// A message kept until its session can take it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    pub session: String,
    /// Its Claude Code process: Claude Code may give the session another id meanwhile.
    #[serde(default)]
    pub pid: u32,
    /// What is typed: the words, and where they come from.
    pub message: String,
    /// The words alone, as they were written or said.
    pub text: String,
    pub at: f64,
}

/// A message waits no longer than this; then it is dropped, and the phone told.
pub const WAITS_AT_MOST: f64 = 1800.0;

fn waiting_file(home: &Path, key: &str) -> PathBuf { folder(home, key).join("waiting.json") }

/// What waits for a session to be idle, the oldest first.
pub fn waiting(home: &Path, key: &str) -> Vec<Waiting> {
    std::fs::read(waiting_file(home, key)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn keep_waiting(home: &Path, key: &str, kept: &[Waiting]) {
    let file = waiting_file(home, key);
    if kept.is_empty() { let _ = std::fs::remove_file(file); return }
    let _ = std::fs::create_dir_all(folder(home, key));
    let beside = file.with_extension("new");
    if let Ok(bytes) = serde_json::to_vec(kept) { if std::fs::write(&beside, bytes).is_ok() { let _ = std::fs::rename(&beside, file); } }
}

/// Give a phone's message (`message`; `text`: the words alone) to a session of this Mac:
/// at once when it can take one, else kept until it is idle (also when others wait for it
/// already: they go in order). Ok(true): it waits. Err: it can never go, and why.
pub fn hand_or_keep(home: &Path, key: &str, sessions: &[relay_core::sessions::Session], asks_dir: &Path, id: &str, message: &str, text: &str) -> Result<bool, String> {
    if message.trim().is_empty() { return Err("There is nothing to send.".into()) }
    let Some(session) = sessions.iter().find(|s| s.id == id) else { return Err("That session is no longer running.".into()) };
    if let Some(why) = relay_core::sessions::view_only(session) { return Err(why) }
    let queued = waiting(home, key).iter().any(|w| w.session == id);
    if queued || relay_core::sessions::why_not(session, &asks::pending(asks_dir)).is_some() {
        let mut kept = waiting(home, key);
        kept.push(Waiting { session: id.to_string(), pid: session.pid, message: message.to_string(), text: text.trim().to_string(), at: now() });
        keep_waiting(home, key, &kept);
        return Ok(true);
    }
    relay_core::sessions::send(sessions, asks_dir, id, message)?;
    expect_answer(home, key, id, text);
    Ok(false)
}

/// Type in what waits, for the sessions that can take it now: the oldest message of each,
/// when `settled` says the session could already at the look before. Messages whose session
/// is gone, can never take one, or that waited too long are dropped. Answers what was given
/// or dropped, and how that went; `send` types it in.
pub fn hand_waiting(home: &Path, key: &str, sessions: &[relay_core::sessions::Session], asks: &[asks::Ask], now: f64,
                    settled: impl Fn(&relay_core::sessions::Session) -> bool,
                    send: impl Fn(&relay_core::sessions::Session, &str) -> Result<(), String>) -> Vec<(Waiting, Result<(), String>)> {
    let mut kept = vec![];
    let mut done = vec![];
    let mut served: Vec<u32> = vec![];
    for one in waiting(home, key) {
        // By its id, or by its process when Claude Code gave the session another id.
        let session = sessions.iter().find(|s| s.id == one.session)
            .or_else(|| sessions.iter().find(|s| one.pid != 0 && s.pid == one.pid && s.info.computer.is_empty()));
        let Some(session) = session else { done.push((one, Err("That session is no longer running.".to_string()))); continue };
        if now - one.at > WAITS_AT_MOST { done.push((one, Err("Claude was still working there after half an hour, so it was not sent.".to_string()))); continue }
        if let Some(why) = relay_core::sessions::view_only(session) { done.push((one, Err(why))); continue }
        if served.contains(&session.pid) || relay_core::sessions::why_not(session, asks).is_some() || !settled(session) { kept.push(one); continue }
        served.push(session.pid);
        let outcome = send(session, &one.message);
        if outcome.is_ok() { expect_answer(home, key, &session.id, &one.text) }
        done.push((one, outcome));
    }
    keep_waiting(home, key, &kept);
    done
}

/// Claude's last words after the user's message that begins with `sent`, in what was last
/// said in a session (oldest first). None while that message is not there yet, or nothing
/// was said after it.
pub fn answer_to(lines: &[relay_core::sessions::Line], sent: &str) -> Option<String> {
    // Typed into a terminal the message is one line; through the channel it keeps its own.
    let flat = |text: &str| relay_core::sessions::typed_text(text);
    // The conversation shows the user's own words, without the wrapping: so is it looked for.
    let begins = flat(&relay_core::home::shown_words(sent));
    if begins.is_empty() { return None }
    let asked = lines.iter().rposition(|line| line.user && flat(&line.text).starts_with(&begins))?;
    lines[asked + 1..].iter().rev().find(|line| !line.user).map(|line| line.text.clone())
}

/// The part of an answer that is said aloud: its beginning, about `words` words, ended at a
/// sentence; code is not read, and the signs of Markdown are not spoken.
pub fn spoken_part(answer: &str, words: usize) -> String {
    let mut plain = String::new();
    let mut code = false;
    for line in answer.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") { code = !code; continue }
        if code || trimmed.starts_with('|') { continue }
        let text = trimmed.trim_start_matches(['#', '>', '-', '*', ' ']).replace(['*', '`', '_'], "");
        if !text.is_empty() { plain.push_str(&text); plain.push(' '); }
    }
    let all: Vec<&str> = plain.split_whitespace().collect();
    if all.len() <= words { return all.join(" ") }
    let mut said = all[..words].join(" ");
    // Back to the end of the last whole sentence, when there is one in the second half.
    if let Some(end) = said.rfind(['.', '!', '?', ':']) { if end > said.len() / 2 { said.truncate(end + 1) } }
    said
}

/// The session one phone's user picked there for what is said aloud to it; nothing: the
/// Mac chooses. Kept in the phone's folder on this Mac.
pub fn chosen_session(home: &Path, key: &str) -> Option<String> {
    std::fs::read_to_string(folder(home, key).join("session.chosen")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}
pub fn choose_session(home: &Path, key: &str, session: &str) {
    let file = folder(home, key).join("session.chosen");
    if session.is_empty() || !safe(session) { let _ = std::fs::remove_file(file); } else { let _ = std::fs::write(file, session); }
}

/// The sessions as a phone is shown them: the home session first, under its name, then the
/// one heard from last first. Those of other computers (`info.computer` set) are among them;
/// whether one waits for the user is told by the asks waiting on this Mac, which hold the
/// other computers' too. `home`: the home session's id and name, when it runs.
pub fn briefs(sessions: &[relay_core::sessions::Session], asks: &[asks::Ask], chosen: Option<&str>, home: Option<(&str, &str)>) -> Vec<crate::wire::SessionBrief> {
    let mut sorted: Vec<&relay_core::sessions::Session> = sessions.iter().collect();
    let is_home = |s: &relay_core::sessions::Session| s.info.computer.is_empty() && home.is_some_and(|(id, _)| id == s.id);
    sorted.sort_by(|a, b| is_home(b).cmp(&is_home(a)).then(b.updated.total_cmp(&a.updated)));
    sorted.into_iter().map(|s| {
        // Process numbers of another computer mean nothing here.
        let pid = if s.info.computer.is_empty() { s.pid } else { 0 };
        let title = match home { Some((_, name)) if is_home(s) => name.to_string(), _ if s.info.title.is_empty() => s.info.folder(), _ => s.info.title.clone() };
        crate::wire::SessionBrief {
            id: s.id.clone(),
            title,
            line: s.info.line(),
            status: s.status.clone(),
            // Only what never passes: while Claude works, a message waits on this Mac until it
            // is idle (`hand_or_keep`), and the phone may write and talk all along.
            why_not: relay_core::sessions::view_only(s).unwrap_or_default(),
            chosen: chosen == Some(s.id.as_str()),
            waiting: asks.iter().any(|a| asks::belongs_to(a, &s.id, pid)),
            since: s.updated,
            agents: s.agents,
            home: is_home(s),
            asks: asks.iter().filter(|a| asks::belongs_to(a, &s.id, pid)).map(|a| a.id.clone()).collect(),
            ..Default::default()
        }
    }).collect()
}

/// The whole of a report a phone is sent, at most (its first line is always sent).
pub const REPORT_SENT: usize = 1_500;
/// The list of sessions a phone is sent stays this far inside a frame: whole reports are
/// left out, the oldest first, until it does.
pub const SESSIONS_ROOM: usize = pair_net::frame::MAX_FRAME - 8_192;

/// Each session's last report and request (`relay_core::reports`) on its brief, the whole of
/// the reports only as long as the list stays inside a frame.
pub fn with_reports(mut briefs: Vec<crate::wire::SessionBrief>, kept: &[relay_core::reports::Kept]) -> Vec<crate::wire::SessionBrief> {
    use relay_core::reports;
    for brief in briefs.iter_mut() {
        let Some(kept) = kept.iter().find(|k| k.session == brief.id) else { continue };
        if let Some(report) = kept.last() {
            brief.report = reports::first_line(&report.text, 140);
            brief.report_at = report.at;
            brief.report_state = report.state.clone();
            brief.report_text = report.text.chars().take(REPORT_SENT).collect();
        }
        if let Some(request) = &kept.request { brief.request = reports::first_line(&request.text, 140) }
    }
    let size = |briefs: &[crate::wire::SessionBrief]| serde_json::to_vec(briefs).map_or(0, |b| b.len());
    while size(&briefs) > SESSIONS_ROOM {
        let Some(oldest) = briefs.iter_mut().filter(|b| !b.report_text.is_empty()).min_by(|a, b| a.report_at.total_cmp(&b.report_at)) else { break };
        oldest.report_text.clear();
    }
    briefs
}

/// The home session among this Mac's sessions, when it is switched on and runs: its id and
/// the name it is shown under.
pub fn home_session(home: &Path, sessions: &[relay_core::sessions::Session]) -> Option<(String, String)> {
    let settings = relay_core::settings::Settings::new(home.join("config"));
    let id = relay_core::home::running_id(&settings, home, sessions)?;
    Some((id, relay_core::home::Home::read(&settings, home).label()))
}

/// The home session's name while it is switched on, running or not; empty while it is off.
/// The phones show it apart from the other sessions, also while it is not running.
pub fn home_name(home: &Path) -> String {
    let house = relay_core::home::Home::read(&relay_core::settings::Settings::new(home.join("config")), home);
    if house.on { house.label() } else { String::new() }
}

/// What became of what was said to a phone after its name: the session it went to (its
/// title), and whether it waits there until Claude is idle.
#[derive(Clone, Debug, PartialEq)]
pub struct HandedSaid { pub session: String, pub id: String, pub waits: bool }

/// Hand what was said to a phone after its name (`text`) on: to the home session whenever
/// that is switched on (waiting for it while it starts), never to another; while it is off,
/// to the session phones talk to (`talks_to`, with the one picked on the phone or set for all
/// of them). `home` is the data folder, `user` the user's home folder. Err: why it went nowhere.
pub fn hand_said(home: &Path, user: &Path, key: &str, name: &str, place: &str, text: &str) -> Result<HandedSaid, String> {
    let asks_dir = home.join("asks");
    let sessions = relay_core::sessions::local(user, &asks_dir, relay_core::sessions::ps_procs);
    let settings = relay_core::settings::Settings::new(home.join("config"));
    let house = relay_core::home::Home::read(&settings, home);
    let found = relay_core::home::find(&sessions, &house.folder).map(|s| s.id.clone());
    let title_of = |id: &str| sessions.iter().find(|s| s.id == id).map(|s| if s.info.title.is_empty() { s.info.folder() } else { s.info.title.clone() }).unwrap_or_default();
    let message = said_message(text, name, place);
    let id = match relay_core::home::spoken_to(house.on, found.as_deref()) {
        relay_core::home::Spoken::Home(Some(id)) => id.to_string(),
        relay_core::home::Spoken::Home(None) => {
            // Not running yet (it is being started): it waits on this Mac for it.
            relay_core::home::hand(home, &sessions, &message)?;
            return Ok(HandedSaid { session: house.label(), id: String::new(), waits: true });
        }
        relay_core::home::Spoken::Otherwise => {
            // A session that is working counts: what is said waits there until it is idle.
            let able: Vec<(String, bool, f64)> = sessions.iter().map(|s| (s.id.clone(), relay_core::sessions::view_only(s).is_none(), s.updated)).collect();
            // The session picked on that phone itself, else the one set for all phones.
            let chosen = chosen_session(home, key).or_else(|| settings.get("device_session"));
            talks_to(&able, chosen.as_deref()).map(str::to_string).ok_or_else(|| "No Claude session on the Mac can take a message right now.".to_string())?
        }
    };
    let title = if found.as_deref() == Some(id.as_str()) { house.label() } else { title_of(&id) };
    // The answer is owed to the phone that asked, once it went.
    hand_or_keep(home, key, &sessions, &asks_dir, &id, &message, text).map(|waits| HandedSaid { session: title.clone(), id, waits })
        .map_err(|why| format!("{title}: {why}"))
}

/// The session a phone talks to: the one chosen (`device_session` in the settings) when it
/// can take a message, else the one that can and was last alive. `sessions`: id, whether
/// a message can be sent to it, and when it last gave a sign of life.
pub fn talks_to<'a>(sessions: &'a [(String, bool, f64)], chosen: Option<&str>) -> Option<&'a str> {
    let able = || sessions.iter().filter(|(_, can, _)| *can);
    if let Some((id, _, _)) = able().find(|(id, _, _)| Some(id.as_str()) == chosen) { return Some(id) }
    able().max_by(|a, b| a.2.total_cmp(&b.2)).map(|(id, _, _)| id.as_str())
}

/// Where the person to follow is, as the device on the droid last said.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target { pub bearing: f32, pub distance: f32, pub sure: f32 }

/// Where the device on the droid is, and how far it leans.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose { pub x: f32, pub y: f32, pub heading: f32, pub tilt: f32 }

/// What the device on the droid sees right now, for the window on the Mac: a small JPEG and
/// the box around the person it follows (x, y, width, height; 0 to 1, from the top left).
#[derive(Clone, Debug, PartialEq)]
pub struct View { pub picture: Vec<u8>, pub person: Vec<f32> }

#[derive(Default)]
struct Live { target: Option<(Target, Instant)>, pose: Option<(Pose, Instant)>, view: Option<(View, Instant)> }

fn live() -> &'static Mutex<HashMap<String, Live>> {
    static LIVE: OnceLock<Mutex<HashMap<String, Live>>> = OnceLock::new();
    LIVE.get_or_init(Default::default)
}

/// The last `Target` of a device, when it is no older than `fresh`. Only in the program
/// that holds the connection (the app).
pub fn target(key: &str, fresh: Duration) -> Option<Target> {
    live().lock().unwrap().get(key).and_then(|l| l.target).filter(|(_, at)| at.elapsed() <= fresh).map(|(t, _)| t)
}

/// The last `Pose` of a device, when it is no older than `fresh`.
pub fn pose(key: &str, fresh: Duration) -> Option<Pose> {
    live().lock().unwrap().get(key).and_then(|l| l.pose).filter(|(_, at)| at.elapsed() <= fresh).map(|(p, _)| p)
}

/// Following, as far as a phone is concerned: whether this Mac wants the phone to find
/// the person (`follow.want`), and how that stands, for whoever asked (`follow.state`:
/// "", "following", or "ended: why"). What moves by it is not known here.
pub fn follow_wanted(home: &Path, key: &str) -> bool { folder(home, key).join("follow.want").exists() }
pub fn follow_want(home: &Path, key: &str, on: bool) {
    let file = folder(home, key).join("follow.want");
    if on { let _ = std::fs::write(file, b""); } else { let _ = std::fs::remove_file(file); }
}
pub fn follow_told(home: &Path, key: &str) -> String { std::fs::read_to_string(folder(home, key).join("follow.state")).unwrap_or_default() }
pub fn follow_tell(home: &Path, key: &str, state: &str) { let _ = std::fs::write(folder(home, key).join("follow.state"), state); }

/// The phone begins, or stops, finding the person; stopped, it is shown why.
pub fn follow_began(home: &Path, key: &str) {
    follow_tell(home, key, "following");
    let _ = send(home, key, &Message::Follow { on: true });
}
pub fn follow_ended(home: &Path, key: &str, why: &str) {
    follow_want(home, key, false);
    let _ = send(home, key, &Message::Follow { on: false });
    let _ = send(home, key, &Message::Show { id: new_id(), title: "Stopped following".into(), text: format!("It stopped because {why}."), seconds: 20, notice: "info".into(), session: String::new() });
    follow_tell(home, key, &format!("ended: {why}"));
}

/// The last picture a device sent for the live view, when it is no older than `fresh`.
/// Only in the program that holds the connection (the app); never written to a file.
pub fn view(key: &str, fresh: Duration) -> Option<View> {
    live().lock().unwrap().get(key).and_then(|l| l.view.clone()).filter(|(_, at)| at.elapsed() <= fresh).map(|(v, _)| v)
}

/// Whether the Mac wants to see what a device's camera sees (a window that shows it is
/// open), and saying so. Stopped on the device itself, it is no longer wanted.
pub fn watched(home: &Path, key: &str) -> bool { folder(home, key).join("watch.want").exists() }
pub fn watch(home: &Path, key: &str, on: bool) {
    let file = folder(home, key).join("watch.want");
    if on { let _ = std::fs::write(file, b""); } else { let _ = std::fs::remove_file(file); }
}

fn append(path: &Path, bytes: &[u8], most: u64) -> io::Result<()> {
    use std::io::Write;
    if std::fs::metadata(path).map_or(0, |m| m.len()) + bytes.len() as u64 > most { return Err(io::Error::other("too large")) }
    std::fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(bytes)
}

/// Phones that are a screen, a voice, ears and eyes for this Mac: a `Guest` of the receiver.
pub struct Phones;

impl Guest for Phones {
    fn wants(&self, first: &[u8]) -> bool { matches!(read::<Message>(first), Ok(Message::Device { .. })) }

    fn serve(&self, first: &[u8], mut channel: Channel<TcpStream>, caller: &Caller) -> io::Result<()> {
        let Message::Device { state } = read::<Message>(first)? else { return Ok(()) };
        if relay_core::settings::Settings::new(caller.home.join("config")).get_or("remote_receive", "off") != "on" {
            return channel.send(&Message::Refused { reason: "receiving from other computers is switched off".into() });
        }
        if !caller.peer.device { caller.tell(format!("{} is connected as a device.", caller.name)); }
        serve(channel, caller.home, caller.peer, caller.name, state, caller.stop)
    }
}

/// Hold a device's connection until it goes. `stop`: the receiver is being switched off.
/// `name`: what the device calls itself now (it may have been renamed since it was paired).
pub fn serve(mut channel: Channel<TcpStream>, home: &Path, peer: &Peer, name: &str, first: DeviceState, stop: &AtomicBool) -> io::Result<()> {
    let key = hex(&channel.their_key);
    let mine = folder(home, &key);
    for part in ["out", "in", "heard"] { std::fs::create_dir_all(mine.join(part))?; }
    // What was left while it was away is too old to show now.
    if let Ok(entries) = std::fs::read_dir(mine.join("out")) { for entry in entries.flatten() { let _ = std::fs::remove_file(entry.path()); } }
    if !peer.device || peer.name != name {
        let mut peers = Peers::load(home);
        for p in peers.list.iter_mut().filter(|p| p.key == key) { p.device = true; p.name = name.to_string(); }
        peers.save()?;
    }
    // What this Mac speaks, first, to a device that knows the message; one that does not
    // is told nothing new (it would not read it), and My devices says it is older.
    if first.protocol >= 1 { channel.send(&Message::Hello { protocol: crate::wire::PROTOCOL, app: crate::wire::APP.to_string() })?; }
    let mut state = first;
    keep(home, &key, &state, now());
    let outcome = hold(&mut channel, home, &key, &mut state, stop);
    keep(home, &key, &state, 0.0);
    live().lock().unwrap().remove(&key);
    // The window that watched it has nothing to show: it asks again when the device is back.
    watch(home, &key, false);
    outcome
}

/// What every part of the conversation with a device works with.
struct With<'a> {
    channel: &'a mut Channel<TcpStream>,
    home: &'a Path,
    key: &'a str,
    /// The device's own folder.
    mine: &'a Path,
    /// The switches for this device on this Mac, as last read.
    peer: &'a Peer,
    /// What the device last said of itself.
    state: &'a DeviceState,
    /// What is said aloud there: with the device's own voice, or the Mac's.
    speaker: &'a mut crate::voice::Speaker,
}

impl With<'_> {
    /// Have the device say `text`: in the Mac's voice when it plays it and one can be made,
    /// else with its own.
    fn say(&mut self, id: String, text: String) -> io::Result<()> {
        match self.speaker.say(self.home, self.state.plays, &id, &text) {
            Some(message) => self.channel.send(&message),
            None => Ok(()),
        }
    }
}

/// One subject of the conversation with a device. Each keeps its own state and knows
/// nothing of the others; `hold` gives each its turn and offers each what the device says.
/// A new subject is a new part in the list in `hold`; the others stay as they are.
trait Part {
    /// Its turn, about twenty times a second: send what is due.
    fn turn(&mut self, _with: &mut With) -> io::Result<()> { Ok(()) }
    /// Something the device said. True when it was this part's to take.
    fn take(&mut self, _with: &mut With, _message: &Message) -> io::Result<bool> { Ok(false) }
}

/// The names the device answers to are this Mac's, and so is the pause that ends what is
/// said after one (`ears_pause`, as the Mac's own dictation reads it): told at the start and
/// when either changes.
#[derive(Default)]
struct Names { told: Option<(Vec<String>, f32)>, looked: Option<Instant> }

/// The Mac's pause, as its dictation reads the setting: 2.5 s unless set, never under 0.8 s.
pub fn pause_of(settings: &relay_core::settings::Settings) -> f32 {
    settings.get_or("ears_pause", "2.5").parse::<f64>().unwrap_or(2.5).max(0.8) as f32
}

impl Part for Names {
    fn turn(&mut self, with: &mut With) -> io::Result<()> {
        if self.looked.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) { return Ok(()) }
        self.looked = Some(Instant::now());
        let settings = relay_core::settings::Settings::new(with.home.join("config"));
        let names = settings.get("ears_names")
            .map(|list| list.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect::<Vec<_>>()).filter(|n| !n.is_empty());
        let Some(names) = names else { return Ok(()) };
        let now = Some((names, pause_of(&settings)));
        if now != self.told {
            let (names, pause) = now.clone().unwrap_or_default();
            with.channel.send(&Message::Names { names, pause })?;
            self.told = now;
        }
        Ok(())
    }
}

/// The live view: wanted while its window is open on this Mac and photos are allowed. A
/// picture is kept in memory only, and only while it is wanted.
#[derive(Default)]
struct LiveView { told: bool }

impl Part for LiveView {
    fn turn(&mut self, with: &mut With) -> io::Result<()> {
        let wanted = with.peer.look && watched(with.home, with.key);
        if wanted != self.told {
            with.channel.send(&Message::Watch { on: wanted })?;
            self.told = wanted;
            if !wanted { if let Some(l) = live().lock().unwrap().get_mut(with.key) { l.view = None } }
        }
        Ok(())
    }
    fn take(&mut self, with: &mut With, message: &Message) -> io::Result<bool> {
        if *message == Message::Unwatch { watch(with.home, with.key, false); return Ok(true) }
        let Message::View { data, person } = message else { return Ok(false) };
        if self.told {
            if let Some(picture) = unhex(data).filter(|p| !p.is_empty()) {
                live().lock().unwrap().entry(with.key.to_string()).or_default().view = Some((View { picture, person: person.clone() }, Instant::now()));
            }
        }
        Ok(true)
    }
}

/// Questions and permissions: shown on the device too; gone from this Mac, gone from there.
/// Only what is shown there can be answered there, and once.
#[derive(Default)]
struct Questions { shown: HashSet<String>, answered: HashSet<String>, looked: Option<Instant> }

impl Part for Questions {
    fn turn(&mut self, with: &mut With) -> io::Result<()> {
        // Four times a second: a question waits a moment before it goes anyway (below).
        if self.looked.is_some_and(|at| at.elapsed() < Duration::from_millis(250)) { return Ok(()) }
        self.looked = Some(Instant::now());
        let pending = if with.peer.asks && with.state.messages { asks::pending(&with.home.join("asks")) } else { vec![] };
        let at = now();
        for ask in &pending {
            // A moment's wait: one the terminal takes at once never reaches the phone.
            if self.shown.contains(&ask.id) || at - ask.at < 0.4 { continue }
            with.channel.send(&Message::Ask { ask: ask.clone() })?;
            self.shown.insert(ask.id.clone());
        }
        let gone: Vec<String> = self.shown.iter().filter(|id| !pending.iter().any(|a| &a.id == *id)).cloned().collect();
        for id in gone {
            with.channel.send(&Message::Cancel { id: id.clone() })?;
            self.shown.remove(&id);
            self.answered.remove(&id);
        }
        Ok(())
    }
    fn take(&mut self, with: &mut With, message: &Message) -> io::Result<bool> {
        let Message::Reply { id, reply } = message else { return Ok(false) };
        // It stays "shown" until it is gone from this Mac: then the device is told to clear it.
        if self.shown.contains(id) && with.peer.asks && self.answered.insert(id.clone()) { let _ = asks::deliver(&with.home.join("asks"), id, reply); }
        Ok(true)
    }
}

/// Talking to Claude from the device: it is told which sessions there are, picks the one
/// that what is said aloud goes to, and writes to one. Only while "listening" is allowed
/// for it on this Mac and messages are on there: otherwise it is told of no session, and
/// what it writes is refused.
#[derive(Default)]
struct Talk {
    told: Option<(Vec<crate::wire::SessionBrief>, String)>, looked: Option<Instant>,
    /// The session whose conversation the device shows, what of it was last sent, and when
    /// it was last looked at.
    open: Option<String>, lines: Vec<relay_core::sessions::Line>, read: Option<Instant>,
    /// What became of messages written for another computer's sessions: that computer takes
    /// them only when it next reports, so the answer is waited for beside the connection and
    /// sent from here once it is known.
    due: std::sync::Arc<Mutex<Vec<Message>>>,
    /// When the messages that wait for their session to be idle were last looked at, and
    /// the sessions that could take one then: one is typed only into a session that could
    /// at two looks in a row, so that it does not land in the moment a turn ends.
    handed: Option<Instant>, able_before: Vec<String>,
}

/// As much of a conversation as a phone is sent: the last things said, cut so that all of
/// it fits one message with room to spare (a frame holds 64 kB).
pub fn lines_for_phone(lines: &[relay_core::sessions::Line]) -> Vec<relay_core::sessions::Line> {
    relay_core::sessions::fitted(lines, 48_000)
}

impl Talk {
    /// This Mac's sessions; and those that paired computers last told of, each with that
    /// computer's key (empty for this Mac's).
    fn sessions(with: &With) -> (Vec<relay_core::sessions::Session>, std::path::PathBuf) {
        let asks_dir = with.home.join("asks");
        let user = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default());
        (relay_core::sessions::local(&user, &asks_dir, relay_core::sessions::ps_procs), asks_dir)
    }
    fn others(with: &With) -> Vec<(String, relay_core::sessions::Session)> {
        relay_core::sessions::remote(with.home, now()).into_iter()
            .flat_map(|(key, report)| report.sessions.into_iter().map(move |s| (key.clone(), s))).collect()
    }
    /// The key of the computer a session of another computer runs on; None for this Mac's.
    fn computer_of(with: &With, session: &str) -> Option<String> {
        Talk::others(with).into_iter().find(|(_, s)| s.id == session).map(|(key, _)| key)
    }
}

impl Part for Talk {
    fn turn(&mut self, with: &mut With) -> io::Result<()> {
        // The conversation that is open on the device: looked at every second and a half.
        if let Some(open) = self.open.clone() {
            if !(with.peer.listen && with.state.messages) { self.open = None; self.lines.clear(); }
            else if !self.read.is_some_and(|at| at.elapsed() < Duration::from_millis(1500)) {
                self.read = Some(Instant::now());
                let (sessions, _) = Talk::sessions(with);
                let lines = match sessions.iter().find(|s| s.id == open) {
                    Some(s) => lines_for_phone(&relay_core::sessions::recent(&s.transcript, 30)),
                    // Another computer's: what it last told; while it is open here, that
                    // computer is asked to keep telling.
                    None => Talk::computer_of(with, &open).map(|key| {
                        relay_core::sessions::watch(with.home);
                        lines_for_phone(&relay_core::sessions::remote_lines(with.home, &key, &open))
                    }).unwrap_or_default(),
                };
                if lines != self.lines {
                    with.channel.send(&Message::Lines { session: open, lines: lines.clone() })?;
                    self.lines = lines;
                }
            }
        }
        let due: Vec<Message> = std::mem::take(&mut *self.due.lock().unwrap());
        for message in due { with.channel.send(&message)?; self.looked = None; }
        if !self.handed.is_some_and(|at| at.elapsed() < Duration::from_millis(1500)) {
            self.handed = Some(Instant::now());
            // Listening switched off meanwhile: nothing more goes from this phone.
            if !with.peer.listen || waiting(with.home, with.key).is_empty() { self.able_before.clear() } else {
                let (sessions, asks_dir) = Talk::sessions(with);
                let asks = asks::pending(&asks_dir);
                let before = std::mem::replace(&mut self.able_before,
                    sessions.iter().filter(|s| relay_core::sessions::why_not(s, &asks).is_none()).map(|s| s.id.clone()).collect());
                let handed = hand_waiting(with.home, with.key, &sessions, &asks, now(), |s| before.contains(&s.id),
                                          |s, text| relay_core::sessions::send(std::slice::from_ref(s), &asks_dir, &s.id, text));
                for (kept, outcome) in handed {
                    match outcome {
                        Ok(()) => eprintln!("DEVICE: a message that waited went to session {}", kept.session),
                        Err(why) => {
                            eprintln!("DEVICE: a message that waited did not go: {why}");
                            if with.state.messages { with.channel.send(&Message::Show { id: new_id(), title: "Not sent".into(), text: format!("{why}\n\n{}", kept.text), seconds: 0, notice: String::new(), session: String::new() })?; }
                        }
                    }
                    self.looked = None;
                }
            }
        }
        if self.looked.is_some_and(|at| at.elapsed() < Duration::from_secs(3)) { return Ok(()) }
        self.looked = Some(Instant::now());
        let told = if with.peer.listen && with.state.messages {
            let (mut sessions, asks_dir) = Talk::sessions(with);
            sessions.extend(Talk::others(with).into_iter().map(|(_, s)| s));
            let home = home_session(with.home, &sessions);
            (with_reports(briefs(&sessions, &asks::pending(&asks_dir), chosen_session(with.home, with.key).as_deref(), home.as_ref().map(|(id, name)| (id.as_str(), name.as_str()))),
                          &relay_core::reports::all(with.home)),
             home_name(with.home))
        } else { (vec![], String::new()) };
        if self.told.as_ref() != Some(&told) {
            with.channel.send(&Message::Sessions { sessions: told.0.clone(), home: told.1.clone(), relays: true, terminal: true, lenses: true, reminders: true })?;
            self.told = Some(told);
        }
        Ok(())
    }
    fn take(&mut self, with: &mut With, message: &Message) -> io::Result<bool> {
        match message {
            Message::Choose { session } => {
                if with.peer.listen { choose_session(with.home, with.key, session); self.looked = None; }
            }
            Message::Open { session } => {
                self.open = (with.peer.listen && safe(session)).then(|| session.clone());
                // Sent afresh, also when it is the one that was open before.
                self.lines.clear();
                self.read = None;
                if self.open.is_some() { with.channel.send(&Message::Lines { session: session.clone(), lines: vec![] })?; }
            }
            // Rewritten with lenses before it is sent: in a call of its own to Claude, which takes
            // a few seconds; the connection does not wait for it. Nothing is sent anywhere: the
            // phone shows what came of it, and sends what the user then picks with a `Tell`.
            Message::Rewrite { id, text, language, expert } => {
                if !with.peer.listen {
                    with.channel.send(&Message::Rewritten { id: id.clone(), language: String::new(), last: String::new(),
                                                            error: "Talking to Claude from this phone is switched off on the Mac (My devices › Listening).".into() })?;
                } else {
                    let (home, due, id, text, language, expert) = (with.home.to_path_buf(), self.due.clone(), id.clone(), text.clone(), language.clone(), expert.clone());
                    std::thread::spawn(move || {
                        let began = Instant::now();
                        let outcome = relay_core::lenses::rewrite(&home, &text, &language, &expert);
                        eprintln!("DEVICE: {} rewrote a message in {:.1} s{}", relay_core::lenses::NAME, began.elapsed().as_secs_f64(),
                                  outcome.as_ref().err().map(|e| format!(", or could not: {e}")).unwrap_or_default());
                        due.lock().unwrap().push(match outcome {
                            Ok(done) => Message::Rewritten { id, language: done.language, last: done.last, error: String::new() },
                            Err(error) => Message::Rewritten { id, language: String::new(), last: String::new(), error },
                        });
                    });
                }
            }
            Message::Tell { id, session, text, relay, language, expert } if relay.is_empty() && with.peer.listen && Talk::computer_of(with, session).is_some() => {
                let text = &relay_core::lenses::marked(text, language, expert);
                // Another computer's session: handed over when that computer next reports,
                // which may take a few seconds; the connection does not wait for it.
                let key = Talk::computer_of(with, session).unwrap_or_default();
                let title = Talk::others(with).into_iter().find(|(_, s)| &s.id == session)
                    .map(|(_, s)| if s.info.title.is_empty() { s.info.folder() } else { s.info.title.clone() }).unwrap_or_default();
                let (home, due, id, session) = (with.home.to_path_buf(), self.due.clone(), id.clone(), session.clone());
                let message = written_message(text, &with.peer.name, &with.peer.place);
                std::thread::spawn(move || {
                    let told = match relay_core::sessions::send_remote(&home, &key, &session, &message, now(), 15.0) {
                        Ok(()) => Message::Told { id, session: title, problem: String::new(), waits: false },
                        Err(problem) => Message::Told { id, session: String::new(), problem, waits: false },
                    };
                    due.lock().unwrap().push(told);
                });
            }
            Message::Tell { id, session, text, relay, language, expert } => {
                // Rewritten with lenses on the phone: noted after the words, for the conversations.
                let text = &relay_core::lenses::marked(text, language, expert);
                let outcome = if !with.peer.listen { Err("Talking to Claude from this phone is switched off on the Mac (My devices › Listening).".to_string()) } else {
                    let (sessions, asks_dir) = Talk::sessions(with);
                    // The home session under its name, as the phone shows it.
                    let title = match home_session(with.home, &sessions) {
                        Some((id, name)) if &id == session => Some(name),
                        _ => sessions.iter().find(|s| &s.id == session).map(|s| if s.info.title.is_empty() { s.info.folder() } else { s.info.title.clone() }),
                    };
                    // Written in the home session's conversation for another session: to the
                    // home session, wrapped so that it passes it on as it is.
                    let words = if relay.is_empty() { Ok(text.clone()) } else { relay_text(with, &sessions, session, relay, text) };
                    words.and_then(|words| hand_or_keep(with.home, with.key, &sessions, &asks_dir, session, &written_message(&words, &with.peer.name, &with.peer.place), &words))
                        .map(|waits| (title.unwrap_or_default(), waits))
                };
                let (session, problem, waits) = match outcome { Ok((title, waits)) => (title, String::new(), waits), Err(why) => (String::new(), why, false) };
                with.channel.send(&Message::Told { id: id.clone(), session, problem, waits })?;
                self.looked = None;
                self.handed = None;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// The home session's terminal (`relay_core::terminal`), on a device that has it open: all
/// that is kept of the screen first, then what comes, gathered between two turns (a
/// twentieth of a second) and sent in pieces of `PIECE` at most. Keys typed there go into
/// it; its size counts while it is open (`relay_core::terminal::size_for`). Only while
/// listening is allowed for the device and messages are on there, as for its conversation.
#[derive(Default)]
struct HomeScreen {
    /// The device's view, while it is open: the start it read and where it is.
    open: Option<(u32, u64)>,
    key: String,
}

impl HomeScreen {
    fn close(&mut self) {
        if self.open.take().is_some() { relay_core::terminal::unview(&self.key) }
    }
}

impl Drop for HomeScreen { fn drop(&mut self) { self.close() } }

/// The most pieces of a terminal's output sent at one turn: catching up goes quickly, and
/// the rest of the conversation still has its turn.
const TERMINAL_PIECES: usize = 8;

impl Part for HomeScreen {
    fn turn(&mut self, with: &mut With) -> io::Result<()> {
        let Some((mut generation, mut next)) = self.open else { return Ok(()) };
        if !(with.peer.listen && with.state.messages) { self.close(); return Ok(()) }
        for _ in 0..TERMINAL_PIECES {
            let chunk = relay_core::terminal::read(generation, next, crate::wire::PIECE);
            let fresh = chunk.generation != generation || chunk.next != next || chunk.reset;
            if !fresh { break }
            with.channel.send(&Message::TermOutput { reset: chunk.reset, data: hex(&chunk.data), running: chunk.running, cols: chunk.cols, rows: chunk.rows })?;
            (generation, next) = (chunk.generation, chunk.next);
            if chunk.data.is_empty() { break }
        }
        self.open = Some((generation, next));
        Ok(())
    }
    fn take(&mut self, with: &mut With, message: &Message) -> io::Result<bool> {
        match message {
            Message::TermOpen { cols, rows } => {
                if !(with.peer.listen && with.state.messages) {
                    with.channel.send(&Message::Show { id: new_id(), title: "Not shown".into(),
                        text: "Talking to Claude from this phone is switched off on the Mac (My devices › Listening).".into(), seconds: 8, notice: String::new(), session: String::new() })?;
                    return Ok(true)
                }
                self.key = with.key.to_string();
                relay_core::terminal::view(with.key, *cols, *rows);
                // Opened anew: all of it again. Only a new size: it goes on where it was.
                if self.open.is_none() { self.open = Some((u32::MAX, u64::MAX)) }
            }
            Message::TermClose => self.close(),
            Message::TermInput { data } => {
                if self.open.is_some() && with.peer.listen {
                    if let Some(bytes) = unhex(data).filter(|b| b.len() <= 4096) { relay_core::terminal::write(&bytes); }
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// What was written in the home session's conversation (`home`) for the session `target`
/// (this Mac's or a paired computer's), as the home session is to get it; Err: `home` is not
/// the home session, or `target` is not running.
fn relay_text(with: &With, local: &[relay_core::sessions::Session], home: &str, target: &str, text: &str) -> Result<String, String> {
    let house = home_session(with.home, local).map(|(id, _)| id);
    if house.as_deref() != Some(home) { return Err("Only the home session passes messages on to other sessions.".into()) }
    let mut all = local.to_vec();
    all.extend(Talk::others(with).into_iter().map(|(_, s)| s));
    relay_core::home::relay_for(&all, target, house.as_deref(), text)
}

/// Starting a new session from the device: it is offered this Mac's recent project folders
/// and picks one; a new iTerm2 tab runs Claude there, and the first message, when there is
/// one, goes to it once it is ready. Allowed as writing to a session is: while "listening"
/// is on for the device on this Mac and messages are on there. Only a folder from the list
/// this device was offered is opened, and nothing it sends is ever run.
///
/// What it was offered, the start under way and what that came to are kept per device,
/// not per connection: a phone that lost its connection while Claude was starting (a
/// minute, at worst) and came back is still told the outcome, may not start a second one
/// meanwhile, and a start it asked for twice opens one tab, not two.
#[derive(Default)]
struct NewSessions;

/// One device's starts, kept while this program runs.
#[derive(Default)]
struct Starts {
    /// The folders last offered to the device.
    offered: Vec<relay_core::starting::Project>,
    /// The id of the start under way (one at a time).
    under_way: Option<String>,
    /// Outcomes not yet sent to the device, the oldest first.
    due: Vec<Message>,
    /// The last few outcomes, by id: said again when a start is asked for again.
    told: Vec<(String, Message)>,
}

fn starts() -> &'static Mutex<HashMap<String, Starts>> {
    static STARTS: OnceLock<Mutex<HashMap<String, Starts>>> = OnceLock::new();
    STARTS.get_or_init(Default::default)
}

/// The device's starts, under the lock. By home too: the tests hold several Macs at once.
fn with_starts<T>(home: &Path, key: &str, act: impl FnOnce(&mut Starts) -> T) -> T {
    act(starts().lock().unwrap().entry(format!("{}|{key}", home.display())).or_default())
}

/// The ids of the starts a device asked for, in its folder: kept in a file so that even
/// after Droid Ears started again, a start asked for again does not open another tab.
fn started_ids(home: &Path, key: &str) -> PathBuf { folder(home, key).join("started-ids") }
const MOST_IDS: usize = 200;

fn start_seen(home: &Path, key: &str, id: &str) -> bool {
    std::fs::read_to_string(started_ids(home, key)).unwrap_or_default().lines().any(|l| l == id)
}

fn start_remember(home: &Path, key: &str, id: &str) {
    let file = started_ids(home, key);
    let kept = std::fs::read_to_string(&file).unwrap_or_default();
    let mut ids: Vec<&str> = kept.lines().filter(|l| !l.is_empty()).collect();
    ids.push(id);
    let from = ids.len().saturating_sub(MOST_IDS);
    let _ = std::fs::create_dir_all(folder(home, key));
    let _ = std::fs::write(&file, ids[from..].join("\n") + "\n");
}

/// What a device asked to start, decided: a start to begin (in this folder), or the outcome
/// to send at once, or nothing to send (it was asked for before and is under way).
#[derive(Debug, PartialEq)]
enum StartDecision { Begin(relay_core::starting::Project), Answer(Message), Nothing }

/// Decide a `Start` of one device. `refused`: why it may not start sessions now, if so.
/// A start that begins is remembered (its id, and that it is under way) before anything is
/// opened.
fn decide_start(home: &Path, key: &str, id: &str, folder: &str, refused: Option<String>) -> StartDecision {
    let not = |problem: String| StartDecision::Answer(Message::Started { id: id.to_string(), session: String::new(), title: String::new(), problem });
    if !safe(id) { return not("The phone sent a start without a proper id. Update Droid Eyes.".into()) }
    with_starts(home, key, |starts| {
        if starts.under_way.as_deref() == Some(id) || start_seen(home, key, id) {
            eprintln!("NEW SESSION: ignored repeat of {id}");
            // Asked again: what it came to, when that is known; otherwise it comes when it is.
            return match starts.told.iter().find(|(was, _)| was == id) {
                Some((_, outcome)) if !starts.due.contains(outcome) => StartDecision::Answer(outcome.clone()),
                Some(_) => StartDecision::Nothing,
                // Under way: its outcome comes when it is known.
                None if starts.under_way.as_deref() == Some(id) => StartDecision::Nothing,
                // Asked for before Droid Ears started again (or too long ago): what it came
                // to is not known here any more, and no answer would ever come.
                None => not(LOST_START.into()),
            };
        }
        if let Some(why) = refused { return not(why) }
        if starts.under_way.is_some() { return not("A session is being started already. Wait for it to be ready.".into()) }
        match relay_core::starting::pick(&starts.offered, folder) {
            Err(problem) => not(problem),
            Ok(project) => {
                let project = project.clone();
                start_remember(home, key, id);
                starts.under_way = Some(id.to_string());
                StartDecision::Begin(project)
            }
        }
    })
}

/// Said of a start this program no longer knows the outcome of.
const LOST_START: &str = "Droid Ears on the Mac started again while this session was starting, so what came of it is not known. Look at the sessions list, or at iTerm2 on the Mac, before you try again.";

/// Run a start that began (`start`: the waiting, for a thread of its own) and see that its
/// outcome is kept for the device whatever happens, a panic included: a start left under
/// way would refuse every later one.
fn run_start(home: &Path, key: &str, id: String, title: String, device: &str, start: impl FnOnce() -> Result<String, String>) {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(start))
        .unwrap_or_else(|_| Err("Something went wrong on the Mac while Claude was starting. Look at iTerm2 on the Mac, then try again.".into()));
    let (session, problem) = match outcome { Ok(session) => (session, String::new()), Err(why) => (String::new(), why) };
    if problem.is_empty() { eprintln!("NEW SESSION: done for {device} ({id})") } else { eprintln!("NEW SESSION: failed: {problem}") }
    start_finished(home, key, Message::Started { id, session, title, problem });
}

/// A start came to this: it is no longer under way, and the outcome waits for the device.
pub(crate) fn start_finished(home: &Path, key: &str, outcome: Message) {
    with_starts(home, key, |starts| {
        starts.under_way = None;
        starts.due.push(outcome.clone());
        if let Message::Started { id, .. } = &outcome { starts.told.push((id.clone(), outcome.clone())); }
        let from = starts.told.len().saturating_sub(20);
        starts.told.drain(..from);
    });
}

/// Set in the checks: no terminal is opened. The folder (and the first message, and the
/// line that would have been typed, after tabs) is written to this file instead, and the
/// start counts as done; with FILE.fail there, it fails with the words in it; with
/// FILE.silent there, the folders are never sent.
pub const PRETEND_OPEN: &str = relay_core::starting::PRETEND_OPEN;

impl NewSessions {
    fn refused(with: &With) -> Option<String> {
        if !with.peer.listen { return Some("Starting sessions from this phone is switched off on the Mac (My devices › Listening).".into()) }
        if !with.state.messages { return Some("Messages are switched off on this phone.".into()) }
        None
    }
}

/// Start Claude in a new iTerm2 tab in the folder, wait until it is ready (a minute at
/// most), and give it the first message, as written on the device. Answers the new
/// session's id, or why it failed (`relay_core::starting::start_session`). Takes its time:
/// for a thread of its own. Each step goes to the log (ears.log).
fn start_session(home: &Path, key: &str, project: &relay_core::starting::Project, first: &str, name: &str, place: &str) -> Result<String, String> {
    let asks_dir = home.join("asks");
    relay_core::starting::start_session(home, project, "", first, |sessions, id| {
        relay_core::sessions::send(sessions, &asks_dir, id, &written_message(first, name, place))?;
        expect_answer(home, key, id, first);
        Ok(())
    })
}

impl Part for NewSessions {
    fn turn(&mut self, with: &mut With) -> io::Result<()> {
        // The oldest outcome not sent yet; taken off only once it went (a connection that
        // fails leaves it for the next one).
        let Some(message) = with_starts(with.home, with.key, |s| s.due.first().cloned()) else { return Ok(()) };
        with.channel.send(&message)?;
        with_starts(with.home, with.key, |s| if s.due.first() == Some(&message) { s.due.remove(0); });
        Ok(())
    }
    fn take(&mut self, with: &mut With, message: &Message) -> io::Result<bool> {
        match message {
            Message::WantFolders => {
                // In the checks, a Mac that never answers (as an older or stuck one would).
                if std::env::var(PRETEND_OPEN).is_ok_and(|file| Path::new(&format!("{file}.silent")).exists()) { return Ok(true) }
                let problem = NewSessions::refused(with);
                let offered = if problem.is_some() { vec![] } else {
                    let (sessions, _) = Talk::sessions(with);
                    relay_core::starting::recent(&PathBuf::from(std::env::var("HOME").unwrap_or_default()), &sessions)
                };
                with_starts(with.home, with.key, |s| s.offered = offered.clone());
                let problem = problem.unwrap_or_else(|| if offered.is_empty() { "No recent project folder that Claude Code trusts was found on the Mac.".into() } else { String::new() });
                with.channel.send(&Message::Folders { folders: offered, problem })?;
            }
            Message::Start { id, folder, text } => {
                let device = with.peer.name.clone();
                eprintln!("NEW SESSION: {device} asked for {folder} ({id})");
                match decide_start(with.home, with.key, id, folder, NewSessions::refused(with)) {
                    StartDecision::Nothing => {}
                    StartDecision::Answer(answer) => {
                        if let Message::Started { problem, .. } = &answer { if !problem.is_empty() { eprintln!("NEW SESSION: failed: {problem}"); } }
                        with.channel.send(&answer)?;
                    }
                    StartDecision::Begin(project) => {
                        let (home, key) = (with.home.to_path_buf(), with.key.to_string());
                        let (id, text, name, place) = (id.clone(), text.clone(), with.peer.name.clone(), with.peer.place.clone());
                        let (home2, key2, id2, title2) = (home.clone(), key.clone(), id.clone(), project.name.clone());
                        let began = std::thread::Builder::new().name("new-session".into()).spawn(move || {
                            let title = project.name.clone();
                            run_start(&home, &key, id, title, &device, || start_session(&home, &key, &project, &text, &name, &place));
                        });
                        if let Err(e) = began {
                            run_start(&home2, &key2, id2, title2, "", || Err(format!("The Mac could not begin starting Claude ({e}). Try again.")));
                        }
                    }
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// The last answer in what was last said in a session: Claude's last words, when nothing
/// the user said came after them.
pub fn last_answer(lines: &[relay_core::sessions::Line]) -> Option<String> {
    lines.last().filter(|line| !line.user).map(|line| line.text.clone())
}

/// What a phone hears: the answer it is owed (see `expect_answer`), sent when the session
/// it asked has finished its turn, given up after half an hour or when the session is gone;
/// and every answer of the session marked on it (the mic in its list), wherever the question
/// was asked — at the Mac, in the Claude app, anywhere. Only answers that come while the
/// phone listens: the one already there when it was marked is not read.
#[derive(Default)]
struct Answers {
    looked: Option<Instant>, seen: Option<String>,
    /// The marked session, and the last answer of it that was read or already there.
    marked: Option<(String, Option<String>)>,
}

impl Answers {
    fn send(with: &mut With, session: &relay_core::sessions::Session, answer: &str) -> io::Result<()> {
        // A phone that stopped listening meanwhile is left in peace.
        if !with.state.messages { return Ok(()) }
        let title = if session.info.title.is_empty() { session.info.folder() } else { session.info.title.clone() };
        with.channel.send(&Message::Show { id: new_id(), title, text: answer.to_string(), seconds: 0, notice: String::new(), session: String::new() })?;
        let said = spoken_part(answer, 60);
        if !said.is_empty() { with.say(new_id(), said)?; }
        Ok(())
    }

    /// The marked session: a new answer once its turn is over and the answer stood still
    /// for a look. Answers whether one was sent.
    fn marked(&mut self, with: &mut With, sessions: &[relay_core::sessions::Session]) -> io::Result<bool> {
        let chosen = if with.peer.listen && with.state.messages { chosen_session(with.home, with.key) } else { None };
        let Some(chosen) = chosen else { self.marked = None; return Ok(false) };
        let Some(session) = sessions.iter().find(|s| s.id == chosen) else { return Ok(false) };
        let answer = last_answer(&relay_core::sessions::recent(&session.transcript, 4));
        match &self.marked {
            // Newly marked, or listening again: what is there now is not news.
            Some((id, _)) if *id == chosen => {}
            _ => { self.marked = Some((chosen, answer)); self.seen = None; return Ok(false) }
        }
        let read = self.marked.as_ref().and_then(|(_, read)| read.clone());
        let Some(answer) = answer.filter(|a| Some(a) != read.as_ref() && session.status == "idle") else { return Ok(false) };
        if self.seen.as_ref() != Some(&answer) { self.seen = Some(answer); return Ok(false) }
        self.seen = None;
        if let Some((_, read)) = self.marked.as_mut() { *read = Some(answer.clone()) }
        Answers::send(with, session, &answer)?;
        Ok(true)
    }
}

impl Part for Answers {
    fn turn(&mut self, with: &mut With) -> io::Result<()> {
        if self.looked.is_some_and(|at| at.elapsed() < Duration::from_secs(2)) { return Ok(()) }
        self.looked = Some(Instant::now());
        let (sessions, _) = Talk::sessions(with);
        let Some(wanted) = awaited(with.home, with.key) else { self.marked(with, &sessions)?; return Ok(()) };
        // What the phone asked the marked session itself: the marked reading would say it
        // twice.
        if self.marked.as_ref().is_some_and(|(id, _)| *id == wanted.session) { self.marked = None }
        let Some(session) = sessions.iter().find(|s| s.id == wanted.session) else { answer_done(with.home, with.key); return Ok(()) };
        if now() - wanted.at > 1800.0 { answer_done(with.home, with.key); return Ok(()) }
        // Its turn is over when it is idle and what it said last stayed the same for a look.
        let answer = if session.status == "idle" { answer_to(&relay_core::sessions::recent(&session.transcript, 12), &wanted.text) } else { None };
        let Some(answer) = answer else { self.seen = None; return Ok(()) };
        if self.seen.as_ref() != Some(&answer) { self.seen = Some(answer); return Ok(()) }
        self.seen = None;
        answer_done(with.home, with.key);
        let session = session.clone();
        Answers::send(with, &session, &answer)
    }
}

/// What other programs left for the device in its `out` folder: sent, or refused in words.
struct Outbox;

impl Part for Outbox {
    fn turn(&mut self, with: &mut With) -> io::Result<()> {
        let mut waiting: Vec<PathBuf> = std::fs::read_dir(with.mine.join("out")).map(|entries| entries.flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json")).collect()).unwrap_or_default();
        waiting.sort();
        for path in waiting {
            let message = std::fs::read(&path).ok().and_then(|bytes| Message::from_bytes(&bytes).ok());
            let _ = std::fs::remove_file(&path);
            let Some(message) = message else { continue };
            let refused = match &message {
                Message::Look { .. } if !with.peer.look => Some("Photos from this device are switched off on the Mac."),
                Message::Look { .. } if !with.state.camera => Some("The camera is switched off on the device."),
                Message::Look { .. } if !with.state.front => Some("The device's app is not in front: its camera cannot be used."),
                Message::Show { .. } | Message::Speak { .. } if !with.state.messages => Some("Messages are switched off on the device."),
                Message::Show { .. } | Message::Speak { .. } | Message::Look { .. } | Message::Words { .. } | Message::Follow { .. } | Message::Dictated { .. } => None,
                _ => Some("Not something a device is sent."),
            };
            match (refused, id_of(&message).map(str::to_string), message) {
                (Some(why), Some(id), _) => { let _ = std::fs::write(with.mine.join("in").join(format!("{id}.error")), why); }
                (Some(_), None, _) => {}
                (None, _, Message::Speak { id, text }) => with.say(id, text)?,
                (None, _, message) => with.channel.send(&message)?,
            }
        }
        Ok(())
    }
}

/// What became of something sent: done, or why not; and a photo, put together from its pieces.
#[derive(Default)]
struct Results { photo_next: HashMap<String, u32> }

impl Part for Results {
    fn take(&mut self, with: &mut With, message: &Message) -> io::Result<bool> {
        let into = with.mine.join("in");
        match message {
            Message::Done { id, problem } => {
                if safe(id) {
                    let ending = if problem.is_empty() { "done" } else { "error" };
                    let _ = std::fs::write(into.join(format!("{id}.{ending}")), problem);
                }
            }
            Message::PhotoPart { id, index, last, data } => {
                if !safe(id) || !with.peer.look { return Ok(true) }
                let part = into.join(format!("{id}.part"));
                let expected = self.photo_next.get(id).copied().unwrap_or(0);
                let kept = match unhex(data) { Some(bytes) if *index == expected => append(&part, &bytes, MOST_PHOTO).is_ok(), _ => false };
                if !kept {
                    self.photo_next.remove(id);
                    let _ = std::fs::remove_file(&part);
                    let _ = std::fs::write(into.join(format!("{id}.error")), "The photo did not arrive whole.");
                } else if *last {
                    self.photo_next.remove(id);
                    let _ = std::fs::rename(&part, into.join(format!("{id}.jpg")));
                } else { self.photo_next.insert(id.clone(), expected + 1); }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// What is said to the device after its name: kept until it ended, for the speech model.
///
/// After a lost connection the phone sends a recording again from its beginning (`Heard` or
/// `Dictate` once more, then all its sound): the beginning starts the file afresh. One that
/// already ended here is not taken a second time.
#[derive(Default)]
struct Heard { hearing: HashSet<String> }

/// The recordings that ended, by device: the last few ids, in memory.
fn ended() -> &'static Mutex<HashMap<String, std::collections::VecDeque<String>>> {
    static ENDED: OnceLock<Mutex<HashMap<String, std::collections::VecDeque<String>>>> = OnceLock::new();
    ENDED.get_or_init(Default::default)
}
const MOST_ENDED: usize = 100;
fn has_ended(key: &str, id: &str) -> bool { ended().lock().unwrap().get(key).is_some_and(|ids| ids.iter().any(|i| i == id)) }

impl Part for Heard {
    fn take(&mut self, with: &mut With, message: &Message) -> io::Result<bool> {
        let into = with.mine.join("heard");
        match message {
            Message::Heard { id } => {
                if safe(id) && with.peer.listen && !has_ended(with.key, id) {
                    let _ = std::fs::write(into.join(format!("{id}.pcm")), b"");
                    self.hearing.insert(id.clone());
                }
            }
            Message::Dictate { id } => {
                if !safe(id) || has_ended(with.key, id) { return Ok(true) }
                if !with.peer.listen {
                    with.channel.send(&Message::Dictated { id: id.clone(), text: String::new(),
                        problem: "Talking to Claude from this phone is switched off on the Mac (My devices › Listening).".into() })?;
                    return Ok(true);
                }
                let _ = std::fs::write(into.join(format!("{id}.pcm")), b"");
                let _ = std::fs::write(into.join(format!("{id}.dictate")), b"");
                self.hearing.insert(id.clone());
            }
            Message::Sound { id, data } => {
                if self.hearing.contains(id) { if let Some(bytes) = unhex(data) { let _ = append(&into.join(format!("{id}.pcm")), &bytes, MOST_SOUND); } }
            }
            Message::HeardEnd { id } => {
                if self.hearing.remove(id) {
                    let mut ended = ended().lock().unwrap();
                    let ids = ended.entry(with.key.to_string()).or_default();
                    if ids.len() >= MOST_ENDED { ids.pop_front(); }
                    ids.push_back(id.clone());
                    let _ = std::fs::write(into.join(format!("{id}.end")), b"");
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// Where Apple delivers notifications to the device: kept in its folder.
struct Push;

impl Part for Push {
    fn take(&mut self, with: &mut With, message: &Message) -> io::Result<bool> {
        let Message::PushToken { token, sandbox } = message else { return Ok(false) };
        let token = PushToken { token: token.trim().to_ascii_lowercase(), sandbox: *sandbox };
        if keep_push_token(with.home, with.key, &token) {
            eprintln!("PUSH: {} {}", with.peer.name, if token.token.is_empty() { "wants no notifications" } else if token.sandbox { "gave its address (development)" } else { "gave its address" });
        }
        Ok(true)
    }
}

/// The home session's reminders (`relay_core::reminders`) on the device: one that rings is
/// shown as it rings, as a passing notice ("reminder", or "alarm", which a phone that knows
/// reminders shows as a card that stays); to such a phone also the next one, those ringing
/// and the open tasks, whenever they change; and Done, Snooze and a ticked task taken from it,
/// into the same file the Mac's notch and `claude-relay` change, so every place shows the
/// same. Only while notices are on for the device on this Mac and messages are on there.
#[derive(Default)]
struct Reminding {
    told: Option<Message>,
    looked: Option<Instant>,
    /// The rings shown on this connection: id, and when it rang.
    shown: Vec<(String, u64)>,
}

/// A reminder (not an alarm) that rang longer ago than this when the device connects is not
/// shown to it any more: it was for that moment.
const RANG_SHOWN_FOR: f64 = 120.0;

impl Part for Reminding {
    fn turn(&mut self, with: &mut With) -> io::Result<()> {
        use relay_core::reminders as r;
        if self.looked.is_some_and(|at| at.elapsed() < Duration::from_millis(1000)) { return Ok(()) }
        self.looked = Some(Instant::now());
        if !(with.peer.notices && with.state.messages) { self.told = None; return Ok(()) }
        let folder = r::folder(with.home);
        let all = r::all(&folder);
        let at = now();
        let ringing: Vec<&r::Reminder> = all.iter().filter(|one| one.ringing()).collect();
        // Tapped, it opens the home session (looked for only when one rings).
        let mut home: Option<String> = None;
        for one in &ringing {
            let key = (one.id.clone(), one.rang as u64);
            if self.shown.contains(&key) { continue }
            self.shown.push(key);
            if !one.alarm && at - one.rang > RANG_SHOWN_FOR { continue }
            let session = home.get_or_insert_with(|| {
                let user = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default());
                let sessions = relay_core::sessions::local(&user, &with.home.join("asks"), relay_core::sessions::ps_procs);
                home_session(with.home, &sessions).map(|(id, _)| id).unwrap_or_default()
            }).clone();
            let (title, notice) = if one.alarm { ("Alarm", "alarm") } else { ("Reminder", "reminder") };
            // An older phone keeps a reminder on its screen for a minute, an alarm until something else comes.
            with.channel.send(&Message::Show { id: format!("reminder-{}-{}", one.id, one.rang as u64), title: title.into(), text: one.ring_text(&r::System),
                                               seconds: if one.alarm { 0 } else { 60 }, notice: notice.into(), session })?;
            eprintln!("DEVICE: {} {} shown on {}", notice, one.id, with.peer.name);
        }
        self.shown.retain(|(id, rang)| ringing.iter().any(|one| &one.id == id && one.rang as u64 == *rang));
        if with.state.reminders {
            let next = r::next_up(&all);
            let told = Message::Reminders {
                next: next.map(|one| one.text.clone()).unwrap_or_default(),
                next_at: next.and_then(r::Reminder::next).unwrap_or(0.0),
                ringing: ringing.iter().map(|one| crate::wire::ReminderBrief {
                    id: one.id.clone(), text: one.text.clone(), alarm: one.alarm, rang: one.rang,
                    missed: if one.missed() { format!("missed at {}", r::when_words(one.due, one.rang, &r::System)) } else { String::new() },
                }).collect(),
                tasks: r::open_tasks(&folder, 50),
            };
            if self.told.as_ref() != Some(&told) {
                with.channel.send(&told)?;
                self.told = Some(told);
            }
        }
        Ok(())
    }
    fn take(&mut self, with: &mut With, message: &Message) -> io::Result<bool> {
        use relay_core::reminders as r;
        let folder = r::folder(with.home);
        match message {
            Message::ReminderDo { id, action, minutes } => {
                let outcome = if !with.peer.notices { Err("notices are switched off for this phone".to_string()) } else {
                    match action.as_str() {
                        "done" => r::done(&folder, id).map(|_| ()),
                        "snooze" => r::snooze(&folder, id, if *minutes == 0 { r::SNOOZE } else { *minutes as f64 * 60.0 }, now()).map(|_| ()),
                        other => Err(format!("\"{other}\" is not known")),
                    }
                };
                match outcome {
                    Ok(()) => eprintln!("DEVICE: reminder {id}: {action} on {}", with.peer.name),
                    Err(why) => eprintln!("DEVICE: reminder {id}: {action} on {} did nothing: {why}", with.peer.name),
                }
            }
            Message::TaskDone { task } => {
                let ticked = with.peer.notices && r::tick_task(&folder, task).unwrap_or(false);
                eprintln!("DEVICE: a task {} on {}", if ticked { "was ticked" } else { "to tick was not found" }, with.peer.name);
            }
            _ => return Ok(false),
        }
        // What changed is told at once.
        self.looked = None;
        Ok(true)
    }
}

/// Where the person is and where the device is, as it says: the last of each, in memory.
struct Position;

impl Part for Position {
    fn take(&mut self, with: &mut With, message: &Message) -> io::Result<bool> {
        match *message {
            Message::Target { bearing, distance, sure } => {
                live().lock().unwrap().entry(with.key.to_string()).or_default().target = Some((Target { bearing, distance, sure }, Instant::now()));
            }
            Message::Pose { x, y, heading, tilt } => {
                live().lock().unwrap().entry(with.key.to_string()).or_default().pose = Some((Pose { x, y, heading, tilt }, Instant::now()));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// The connection itself: who the device is to this Mac, whether it is still there, what
/// it says of itself. Everything else it carries is a `Part`.
fn hold(channel: &mut Channel<TcpStream>, home: &Path, key: &str, state: &mut DeviceState, stop: &AtomicBool) -> io::Result<()> {
    let mine = folder(home, key);
    let mut parts: Vec<Box<dyn Part>> = vec![
        Box::new(Names::default()), Box::new(LiveView::default()), Box::new(Questions::default()), Box::new(Talk::default()), Box::new(HomeScreen::default()), Box::new(NewSessions::default()), Box::new(Answers::default()), Box::new(Outbox),
        Box::new(Results::default()), Box::new(Heard::default()), Box::new(Position), Box::new(Push), Box::new(Reminding::default()),
    ];
    let mut touched = Instant::now();
    let mut pinged: Option<Instant> = None;
    let mut last_ping = Instant::now();
    let mut peer_read = Instant::now() - Duration::from_secs(60);
    let mut peer = Peer::computer("", &[]);
    let mut speaker = crate::voice::Speaker::default();
    while !stop.load(Ordering::SeqCst) {
        // The switches for this device, as the user last set them; forgotten: goodbye.
        if peer_read.elapsed() >= Duration::from_secs(1) {
            peer_read = Instant::now();
            match Peers::load(home).list.into_iter().find(|p| p.key == key) { Some(p) => peer = p, None => return Ok(()) }
        }
        {
            let mut with = With { channel: &mut *channel, home, key, mine: &mine, peer: &peer, state: &*state, speaker: &mut speaker };
            for part in parts.iter_mut() { part.turn(&mut with)?; }
        }
        // The Mac's voice, as it is made.
        for made in speaker.ready() { channel.send(&made)?; }
        if touched.elapsed() >= Duration::from_secs(2) { touched = Instant::now(); keep(home, key, state, now()); }
        // Still there?
        if pinged.is_some_and(|at| at.elapsed() > Duration::from_secs(8)) { return Ok(()) }
        // Asked every few seconds, also while the device talks without a pause (a long
        // recording): the device gives up on a Mac it has not heard from.
        if pinged.is_none() && last_ping.elapsed() >= Duration::from_secs(5) {
            channel.send(&Message::Ping)?;
            pinged = Some(Instant::now()); last_ping = Instant::now();
        }
        // What it says.
        let stream = channel.stream();
        stream.set_read_timeout(Some(Duration::from_millis(50)))?;
        let mut byte = [0u8; 1];
        match stream.peek(&mut byte) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e),
        }
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        let bytes = channel.recv_bytes()?;
        pinged = None;
        // What this Mac cannot read (a message or a field of a newer phone) is let pass: the
        // connection, and every question and session state it carries, stays.
        let Ok(message) = Message::from_bytes(&bytes) else {
            eprintln!("DEVICE: a message from {key:.8} could not be read and was let pass ({} bytes)", bytes.len());
            continue
        };
        match message {
            Message::Device { state: new } => {
                // Following switched off on the phone itself (a touch, "stop", its camera
                // switch): this Mac no longer wants it either.
                if state.following && !new.following { follow_want(home, key, false); }
                *state = new; touched = Instant::now(); keep(home, key, state, now());
            }
            Message::Ping => channel.send(&Message::Pong)?,
            Message::Pong => {}
            other => {
                let mut with = With { channel: &mut *channel, home, key, mine: &mine, peer: &peer, state: &*state, speaker: &mut speaker };
                for part in parts.iter_mut() { if part.take(&mut with, &other)? { break } }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording that stopped coming without an end (the phone's app closed meanwhile) is
    /// not heard for ever: the live words would read it again and again.
    #[test]
    fn a_recording_that_never_ended_is_given_up_once_no_sound_came_for_a_while() {
        let home = std::env::temp_dir().join(format!("phone-link-abandoned-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let mut peers = Peers::load(&home);
        peers.add(Peer { device: true, ..Peer::computer("Kitchen phone", &[0xab, 0x12]) });
        peers.save().unwrap();
        let heard = folder(&home, "ab12").join("heard");
        std::fs::create_dir_all(&heard).unwrap();
        std::fs::write(heard.join("d-1.pcm"), vec![0u8; 3200]).unwrap();
        std::fs::write(heard.join("d-1.dictate"), b"").unwrap();
        std::fs::write(heard.join("h-2.pcm"), vec![0u8; 3200]).unwrap();
        let now = std::time::SystemTime::now();
        let ids = |list: Vec<Hearing>| list.into_iter().map(|h| h.id).collect::<Vec<_>>();
        assert_eq!(ids(hearing_at(&home, now + Duration::from_secs(20))), ["d-1", "h-2"], "still coming a moment ago");
        assert!(still_hearing(&home, "ab12", "d-1"));
        // A minute without sound and without an end: given up, its files gone.
        assert!(hearing_at(&home, now + ABANDONED + Duration::from_secs(1)).is_empty());
        assert!(!heard.join("d-1.pcm").exists() && !heard.join("d-1.dictate").exists() && !heard.join("h-2.pcm").exists());
        assert!(!still_hearing(&home, "ab12", "d-1"));
        // One that ended is the app's to take, however old.
        std::fs::write(heard.join("h-3.pcm"), vec![1u8; 3200]).unwrap();
        std::fs::write(heard.join("h-3.end"), b"").unwrap();
        assert!(hearing_at(&home, now + ABANDONED * 2).is_empty());
        assert_eq!(take_said(&home).len(), 1);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The real case: Claude Code at its first prompt in the new tab, with no record of its
    /// own in `sessions/`, only the hooks' mark of its start.
    #[test]
    fn a_brand_new_session_at_its_prompt_is_ready_once_it_stayed_idle() {
        use relay_core::sessions::{local, mark_started, Proc, Started};
        let home = std::env::temp_dir().join(format!("phone-link-ready-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".claude/sessions")).unwrap();
        let asks = home.join("asks");
        let procs = |_: &[u32]| HashMap::from([(31, Proc { tty: "/dev/ttys001".into(), args: "/Users/me/.nvm/versions/node/v24/bin/claude".into(),
                                                           term_program: Some("iTerm.app".into()), lc_terminal: Some("iTerm2".into()), child: false })]);
        let mut ready = relay_core::starting::Readiness::default();
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        // Claude runs on the tab, but has not started yet as far as anyone knows.
        assert_eq!(ready.look(&local(&home, &asks, procs), "/dev/ttys001", at(0)), None);
        let id = "7706b3b0-3f16-4f6b-963c-12c364d903f9";
        let mark = |status: &str| mark_started(&asks, 31, &Started { id: id.into(), cwd: "/work".into(), status: status.into(), ..Default::default() }).unwrap();
        mark("idle");
        assert_eq!(ready.look(&local(&home, &asks, procs), "/dev/ttys001", at(500)), None, "idle only just now");
        assert_eq!(ready.look(&local(&home, &asks, procs), "/dev/ttys999", at(3500)), None, "another tab's device");
        assert_eq!(ready.look(&local(&home, &asks, procs), "/dev/ttys001", at(3600)), None, "seen anew after it was not seen");
        assert_eq!(ready.look(&local(&home, &asks, procs), "/dev/ttys001", at(6100)), Some(id.to_string()));
        // Busy in between starts the wait again.
        let mut ready = relay_core::starting::Readiness::default();
        assert_eq!(ready.look(&local(&home, &asks, procs), "/dev/ttys001", at(0)), None);
        mark("busy");
        assert_eq!(ready.look(&local(&home, &asks, procs), "/dev/ttys001", at(3000)), None);
        mark("idle");
        assert_eq!(ready.look(&local(&home, &asks, procs), "/dev/ttys001", at(4000)), None);
        assert_eq!(ready.look(&local(&home, &asks, procs), "/dev/ttys001", at(6500)), Some(id.to_string()));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A session whose Claude Code keeps no record (started with another session's
    /// environment) shows the phone why, not an empty chat, and takes no message.
    #[test]
    fn the_phone_is_told_why_a_session_without_a_record_stays_empty() {
        use relay_core::sessions::{local, mark_started, Proc, Started, UNRECORDED};
        let home = std::env::temp_dir().join(format!("phone-link-unrecorded-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".claude/sessions")).unwrap();
        let asks = home.join("asks");
        let procs = |_: &[u32]| HashMap::from([(31, Proc { tty: "/dev/ttys002".into(), args: "/Users/me/.nvm/versions/node/v24/bin/claude".into(),
                                                           term_program: Some("iTerm.app".into()), lc_terminal: None, child: true })]);
        mark_started(&asks, 31, &Started { id: "f1a17213-7452".into(), cwd: "/work".into(), status: "idle".into(),
                                           transcript: home.join(".claude/projects/-work/f1a17213-7452.jsonl").to_string_lossy().into_owned(), at: 1.0 }).unwrap();
        let sessions = local(&home, &asks, procs);
        let brief = &briefs(&sessions, &[], None, None)[0];
        assert_eq!(brief.why_not, UNRECORDED);
        assert_eq!(hand_or_keep(&home, "k", &sessions, &asks, "f1a17213-7452", "hello", "hello"), Err(UNRECORDED.to_string()));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// What was seen from a phone: a session started from it went busy with the first
    /// message, and the phone could neither write nor talk to it until it was idle again.
    /// Now the phone may write all along; the message waits on the Mac, follows the session
    /// when Claude Code gives it another id, and is typed in once the session stays idle.
    #[test]
    fn a_message_for_a_working_session_waits_and_goes_once_it_is_idle() {
        use relay_core::sessions::{local, mark_started, Proc, Started};
        let home = std::env::temp_dir().join(format!("phone-link-waiting-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let config = home.join(".claude");
        std::fs::create_dir_all(config.join("sessions")).unwrap();
        let asks = home.join("asks");
        let key = "abc";
        let procs = |_: &[u32]| HashMap::from([(31, Proc { tty: "/dev/ttys001".into(), args: "/Users/me/.nvm/versions/node/v24/bin/claude".into(),
                                                           term_program: Some("iTerm.app".into()), lc_terminal: Some("iTerm2".into()), child: false })]);
        let (first, second) = ("7706b3b0-3f16-4f6b-963c-12c364d903f9", "8817c4c1-4a27-4c7d-a74d-23d475e014a0");
        let mark = |status: &str| mark_started(&asks, 31, &Started { id: first.into(), cwd: "/work/shop".into(), status: status.into(),
            transcript: config.join(format!("projects/-work-shop/{first}.jsonl")).to_string_lossy().into_owned(), ..Default::default() }).unwrap();
        mark("busy");
        let sessions = local(&home, &asks, procs);
        // The phone is shown a session it can write to, though Claude works there.
        let shown = briefs(&sessions, &[], None, None);
        assert_eq!((shown[0].status.as_str(), shown[0].why_not.as_str()), ("busy", ""));
        assert!(relay_core::sessions::why_not(&sessions[0], &[]).is_some(), "nothing is typed into it now");

        assert_eq!(hand_or_keep(&home, key, &sessions, &asks, first, "Also run the tests.\n\n[Written on the phone]", "Also run the tests."), Ok(true));
        assert_eq!(hand_or_keep(&home, key, &sessions, &asks, first, "And push.", "And push."), Ok(true));
        assert_eq!(hand_or_keep(&home, key, &sessions, &asks, "gone-1", "Hello", "Hello"), Err("That session is no longer running.".into()));
        assert_eq!(waiting(&home, key).len(), 2);

        let typed = std::cell::RefCell::new(vec![]);
        let send = |s: &relay_core::sessions::Session, text: &str| { typed.borrow_mut().push((s.id.clone(), text.to_string())); Ok(()) };
        // Still busy: nothing goes.
        assert!(hand_waiting(&home, key, &local(&home, &asks, procs), &[], now(), |_| true, send).is_empty());
        // Its turn ended, and Claude Code now keeps a record of it, under another id.
        std::fs::write(config.join("sessions/31.json"), serde_json::json!({"pid": 31, "sessionId": second, "cwd": "/work/shop",
            "entrypoint": "cli", "status": "idle", "startedAt": 2_000_000}).to_string()).unwrap();
        let sessions = local(&home, &asks, procs);
        assert_eq!(sessions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), [second]);
        assert!(hand_waiting(&home, key, &sessions, &[], now(), |_| false, send).is_empty(), "idle only since this look");
        let done = hand_waiting(&home, key, &sessions, &[], now(), |_| true, send);
        assert_eq!(done.len(), 1, "one at a time: the next waits for the next idle moment");
        assert_eq!(typed.borrow().as_slice(), [(second.to_string(), "Also run the tests.\n\n[Written on the phone]".to_string())]);
        assert_eq!(awaited(&home, key).map(|a| (a.session, a.text)), Some((second.to_string(), "Also run the tests.".to_string())), "its answer is owed to the phone");
        // A question waits there: the next one waits too.
        let ask = asks::Ask { id: "typed-31-1".into(), kind: asks::Kind::Question, pid: 31, at: 0.0, place: String::new(), questions: vec![], session: Default::default(),
                              remote: false, tool: String::new(), detail: String::new(), terminal: "iterm".into(), tty: "/dev/ttys001".into(), transcript: String::new(), call: String::new() };
        assert!(hand_waiting(&home, key, &sessions, std::slice::from_ref(&ask), now(), |_| true, send).is_empty());
        assert_eq!(hand_waiting(&home, key, &sessions, &[], now(), |_| true, send).len(), 1);
        assert!(waiting(&home, key).is_empty());

        // One that waited half an hour, or whose session ended, is dropped, with why.
        mark("busy");
        std::fs::remove_file(config.join("sessions/31.json")).unwrap();
        assert_eq!(hand_or_keep(&home, key, &local(&home, &asks, procs), &asks, first, "Late", "Late"), Ok(true));
        let done = hand_waiting(&home, key, &local(&home, &asks, procs), &[], now() + WAITS_AT_MOST + 1.0, |_| true, send);
        assert!(done[0].1.as_ref().unwrap_err().contains("half an hour"));
        assert_eq!(hand_or_keep(&home, key, &local(&home, &asks, procs), &asks, first, "Gone", "Gone"), Ok(true));
        assert_eq!(hand_waiting(&home, key, &[], &[], now(), |_| true, send)[0].1, Err("That session is no longer running.".into()));
        assert_eq!(typed.borrow().len(), 2);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_start_asked_for_twice_opens_one_tab_and_its_outcome_waits_for_the_device() {
        let home = std::env::temp_dir().join(format!("phone-link-starts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("shop")).unwrap();
        let shop = relay_core::starting::Project { path: home.join("shop").to_string_lossy().into_owned(), name: "shop".into(), ..Default::default() };
        let key = "abc";
        with_starts(&home, key, |s| s.offered = vec![shop.clone()]);
        let problem = |d: StartDecision| match d { StartDecision::Answer(Message::Started { problem, .. }) => problem, other => panic!("{other:?}") };

        assert_eq!(decide_start(&home, key, "n-1", &shop.path, None), StartDecision::Begin(shop.clone()));
        // The same start again (a phone that sent it twice, or after a new connection): nothing.
        assert_eq!(decide_start(&home, key, "n-1", &shop.path, None), StartDecision::Nothing);
        // Another while it is under way: refused in words, whatever connection it comes on.
        assert!(problem(decide_start(&home, key, "n-2", &shop.path, None)).contains("being started already"));

        // It finished: the outcome waits for the device (for the next connection, if this
        // one is gone), and is not said twice while it waits.
        let outcome = Message::Started { id: "n-1".into(), session: "s-9".into(), title: "shop".into(), problem: String::new() };
        start_finished(&home, key, outcome.clone());
        assert_eq!(with_starts(&home, key, |s| s.due.clone()), vec![outcome.clone()]);
        assert_eq!(decide_start(&home, key, "n-1", &shop.path, None), StartDecision::Nothing);
        with_starts(&home, key, |s| s.due.clear());
        // Sent already, and asked again: said again, still nothing opened.
        assert_eq!(decide_start(&home, key, "n-1", &shop.path, None), StartDecision::Answer(outcome));

        // Droid Ears started again: what was asked for is still known, from the device's
        // folder, so no second tab opens; what it came to is not, and that is said, rather
        // than leaving the phone waiting for an answer that never comes.
        starts().lock().unwrap().clear();
        with_starts(&home, key, |s| s.offered = vec![shop.clone()]);
        assert_eq!(problem(decide_start(&home, key, "n-1", &shop.path, None)), LOST_START);
        // A refused start is not remembered: allowed again, it begins.
        assert!(problem(decide_start(&home, key, "n-3", &shop.path, Some("off".into()))).contains("off"));
        assert_eq!(decide_start(&home, key, "n-3", &shop.path, None), StartDecision::Begin(shop.clone()));
        // An id that is not one is refused, and never written down.
        assert!(problem(decide_start(&home, "other", "a\nb", &shop.path, None)).contains("proper id"));
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_profile_a_folder_starts_with_is_the_macs_never_the_phones() {
        let home = std::env::temp_dir().join(format!("phone-link-profile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("asesorar")).unwrap();
        let path = home.join("asesorar").to_string_lossy().into_owned();
        let offered = relay_core::starting::Project { path: path.clone(), name: "asesorar".into(), config: "/Users/you/.claude-personal".into() };
        with_starts(&home, "k", |s| s.offered = vec![offered.clone()]);
        // What the phone sends is a path; anything else in it is not read.
        let sent: Message = serde_json::from_str(&format!(r#"{{"kind":"start","id":"n-1","folder":"{path}","text":"","config":"/Users/you/.claude-evil"}}"#)).unwrap();
        let Message::Start { id, folder, .. } = sent else { panic!("{sent:?}") };
        match decide_start(&home, "k", &id, &folder, None) {
            StartDecision::Begin(project) => assert_eq!(project.config, "/Users/you/.claude-personal"),
            other => panic!("{other:?}"),
        }
        // A folder list from a phone is not one the Mac takes.
        let mut with_config = serde_json::to_value(&offered).unwrap();
        assert_eq!(with_config["config"], "/Users/you/.claude-personal", "it travels to the phone, to be shown there");
        with_config.as_object_mut().unwrap().remove("config");
        let older: relay_core::starting::Project = serde_json::from_value(with_config).unwrap();
        assert_eq!(older.config, "", "a list without it (an older Mac) reads as the default profile");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_start_is_never_left_under_way() {
        let home = std::env::temp_dir().join(format!("phone-link-under-way-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("shop")).unwrap();
        let shop = relay_core::starting::Project { path: home.join("shop").to_string_lossy().into_owned(), name: "shop".into(), ..Default::default() };
        with_starts(&home, "k", |s| s.offered = vec![shop.clone()]);
        let outcome_of = |id: &str| with_starts(&home, "k", |s| s.due.iter().find_map(|m| match m { Message::Started { id: got, problem, .. } if got == id => Some(problem.clone()), _ => None }));
        let mut n = 0;
        let mut begin = || { n += 1; let id = format!("n-{n}"); assert_eq!(decide_start(&home, "k", &id, &shop.path, None), StartDecision::Begin(shop.clone())); id };
        // It failed: said, and the next one may begin.
        let id = begin();
        run_start(&home, "k", id.clone(), "shop".into(), "phone", || Err(relay_core::starting::trust_problem(&shop)));
        assert!(outcome_of(&id).unwrap().contains("Claude is asking whether to trust shop in the new iTerm2 tab on the Mac. Answer it there once"));
        assert_eq!(with_starts(&home, "k", |s| s.under_way.clone()), None);
        // It went wrong in a way nobody thought of (a panic): said too, and not under way.
        let id = begin();
        run_start(&home, "k", id.clone(), "shop".into(), "phone", || panic!("made up"));
        assert!(outcome_of(&id).unwrap().contains("Something went wrong on the Mac"));
        assert_eq!(with_starts(&home, "k", |s| s.under_way.clone()), None);
        let id = begin();
        run_start(&home, "k", id.clone(), "shop".into(), "phone", || Ok("s-1".into()));
        assert_eq!(outcome_of(&id).as_deref(), Some(""));
        assert_eq!(with_starts(&home, "k", |s| s.under_way.clone()), None);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_notice_is_worth_the_screen_or_it_is_not() {
        assert_eq!(notice("done", true, "").as_deref(), Some("Claude finished"));
        assert_eq!(notice("idle", false, " ").as_deref(), Some("Claude is waiting for you"));
        // The question itself is on the screen of a device that shows questions.
        assert_eq!(notice("question", true, "shop"), None);
        assert_eq!(notice("permission", true, "shop"), None);
        assert_eq!(notice("question", false, "").as_deref(), Some("Claude has a question"));
        for quiet in ["working", "hello", "prompt", "agent-start", ""] { assert_eq!(notice(quiet, false, "shop"), None) }
    }

    #[test]
    fn a_notice_names_the_session_it_is_about() {
        assert_eq!(notice("done", true, "Fix the login").as_deref(), Some("Fix the login finished"));
        assert_eq!(notice("idle", true, "shop").as_deref(), Some("shop is waiting for you"));
        assert_eq!(notice("error", true, "shop").as_deref(), Some("Something went wrong in shop"));
        assert_eq!(notice("error", true, "").as_deref(), Some("Something went wrong"));
        assert_eq!(notice("question", false, "shop").as_deref(), Some("shop has a question"));
        assert_eq!(notice("permission", false, "shop").as_deref(), Some("shop asks for permission"));
    }

    #[test]
    fn what_is_said_to_a_phone_tells_claude_where_to_answer() {
        let message = said_message("  run the tests again ", "Kitchen phone", "kitchen");
        assert!(message.starts_with("run the tests again\n\n[Said aloud to the phone \"Kitchen phone\" (kitchen)"));
        assert!(message.contains("Your answer is read aloud to them there"));
        assert!(said_message("hi", "Desk", " ").contains("the phone \"Desk\", not typed"));
        let written = written_message("run them", "Kitchen phone", "kitchen");
        assert!(written.starts_with("run them\n\n[Written on the phone \"Kitchen phone\" (kitchen), by the user"));
        assert!(!written.contains("phonectl"), "Claude needs no command to answer there");
        // A long conversation still fits one message to the phone.
        let long: Vec<relay_core::sessions::Line> = (0..30).map(|i| relay_core::sessions::Line { user: i % 2 == 0, text: "word ".repeat(4000), at: String::new(), lenses: String::new() }).collect();
        let sent = Message::Lines { session: "s".into(), lines: lines_for_phone(&long) };
        assert!(sent.to_bytes().len() < pair_net::frame::MAX_FRAME - 1024);
        assert_eq!(lines_for_phone(&long).len(), 30);
    }

    #[test]
    fn the_answer_to_what_a_phone_asked_is_found_and_its_beginning_said() {
        use relay_core::sessions::Line;
        let line = |user: bool, text: &str| Line { user, text: text.into(), at: String::new(), lenses: String::new() };
        let asked = written_message("run the tests", "Kitchen phone", "kitchen");
        // Nothing said after it yet; then Claude speaks twice, and the last counts.
        let mut lines = vec![line(true, "something earlier"), line(false, "Earlier answer."), line(true, &asked)];
        assert_eq!(answer_to(&lines, "run the tests"), None);
        lines.push(line(false, "Running them."));
        lines.push(line(false, "All 42 pass."));
        assert_eq!(answer_to(&lines, "run the tests").as_deref(), Some("All 42 pass."));
        // Typed into a terminal the message became one line: still found.
        lines[2].text = relay_core::sessions::typed_text(&asked);
        assert_eq!(answer_to(&lines, "run the tests").as_deref(), Some("All 42 pass."));
        // Asked again: only what came after the last time counts.
        lines.push(line(true, &asked));
        assert_eq!(answer_to(&lines, "run the tests"), None);
        assert_eq!(answer_to(&lines, "something never asked"), None);
        assert_eq!(answer_to(&lines, "  "), None);
        // A long message typed into a terminal is recorded partly as pasted: still found.
        let long = written_message(&format!("run the tests {}", "and the lint ".repeat(80)), "Kitchen phone", "kitchen");
        let typed = relay_core::sessions::typed_text(&long);
        let (first, rest) = typed.split_at(1000);
        let record = [
            serde_json::json!({"type": "user", "message": {"role": "user", "content": format!("\n\n<pasted_content id=\"9f\">\n{first}\n</pasted_content id=\"9f\">\n\n{rest}")}}),
            serde_json::json!({"type": "assistant", "message": {"model": "claude-opus-5-5", "content": [{"type": "text", "text": "Both pass."}]}}),
        ].map(|e| e.to_string()).join("\n");
        assert_eq!(answer_to(&relay_core::sessions::recent_in(&record, 12), &long).as_deref(), Some("Both pass."));

        // Said aloud: no code, no signs, the beginning only, ended at a sentence.
        let answer = "## Done\n\nThe **login** works now. I changed `onLogin`.\n\n```swift\nlet x = 1\n```\n\n| a | b |\n\n- Nothing is committed.";
        assert_eq!(spoken_part(answer, 60), "Done The login works now. I changed onLogin. Nothing is committed.");
        let long = "One two three four five six. Seven eight nine ten eleven twelve thirteen.";
        assert_eq!(spoken_part(long, 8), "One two three four five six.");
        assert_eq!(spoken_part("```\ncode only\n```", 60), "");

        // The marked session: its last answer, unless the user spoke after it.
        assert_eq!(last_answer(&[line(true, "hi"), line(false, "Hello.")]).as_deref(), Some("Hello."));
        assert_eq!(last_answer(&[line(false, "Hello."), line(true, "and now?")]), None);
        assert_eq!(last_answer(&[]), None);
    }

    #[test]
    fn a_phone_talks_to_the_chosen_session_or_the_liveliest() {
        let sessions = vec![("a".to_string(), true, 10.0), ("b".to_string(), false, 99.0), ("c".to_string(), true, 50.0)];
        assert_eq!(talks_to(&sessions, Some("a")), Some("a"), "the chosen one, though another was alive later");
        assert_eq!(talks_to(&sessions, Some("b")), Some("c"), "the chosen one cannot take a message");
        assert_eq!(talks_to(&sessions, Some("gone")), Some("c"));
        assert_eq!(talks_to(&sessions, None), Some("c"));
        assert_eq!(talks_to(&sessions[1..2], None), None, "none can take a message");
        assert_eq!(talks_to(&[], Some("a")), None);
    }

    #[test]
    fn a_phone_is_told_which_sessions_work_which_wait_for_the_user_and_since_when() {
        use relay_core::sessions::Session;
        use relay_core::session::SessionInfo;
        let session = |id: &str, pid: u32, status: &str, updated: f64, computer: &str| Session {
            id: id.into(), pid, status: status.into(), updated, place: "iterm".into(), tty: "/dev/ttys001".into(),
            info: SessionInfo { cwd: format!("/Users/me/{id}"), computer: computer.into(), ..Default::default() }, ..Default::default() };
        let sessions = vec![session("busy-1", 10, "busy", 50.0, ""), session("idle-2", 20, "idle", 40.0, ""),
                            session("asks-3", 30, "busy", 30.0, ""), session("typed-4", 40, "busy", 20.0, ""),
                            session("far-5", 50, "idle", 60.0, "Mac mini")];
        let ask = |id: &str, transcript: &str, remote: bool| asks::Ask { id: id.into(), kind: asks::Kind::Permission, pid: 1, at: 0.0, place: String::new(),
            questions: vec![], session: Default::default(), remote, tool: "Bash".into(), detail: "ls".into(), terminal: String::new(), tty: String::new(),
            transcript: transcript.into(), call: String::new() };
        let waiting = vec![ask("a-1", "/Users/me/.claude/projects/-x/asks-3.jsonl", false),
                           // Shown in a terminal too: known by its Claude Code process.
                           ask("typed-40-9", "", false),
                           // Another computer's, by its session's record over there.
                           ask("r-1", "/Users/you/.claude/projects/-y/far-5.jsonl", true),
                           // Process 20 of another computer is not this Mac's session 20.
                           ask("typed-20-1", "", true)];
        let told = briefs(&sessions, &waiting, None, None);
        let of = |id: &str| told.iter().find(|b| b.id == id).unwrap().clone();
        assert_eq!(told.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["far-5", "busy-1", "idle-2", "asks-3", "typed-4"], "the one heard from last first");
        assert!(!of("busy-1").waiting && of("busy-1").status == "busy");
        assert!(!of("idle-2").waiting && of("idle-2").status == "idle" && of("idle-2").since == 40.0);
        assert!(of("asks-3").waiting && of("typed-4").waiting && of("far-5").waiting);
        assert_eq!(of("far-5").line, "Mac mini · far-5", "another computer's says which");
        // Which of them each one waits on, for the phone's Attention screen to answer there.
        assert_eq!((of("asks-3").asks, of("typed-4").asks, of("far-5").asks, of("idle-2").asks),
                   (vec!["a-1".to_string()], vec!["typed-40-9".to_string()], vec!["r-1".to_string()], vec![]));
        // Its subagents that run are counted for the phone; a phone's older Mac sends none.
        let with_agents = vec![Session { agents: 2, ..session("agents-6", 60, "busy", 70.0, "") }];
        assert_eq!(briefs(&with_agents, &[], None, None)[0].agents, 2);
        let old: crate::wire::SessionBrief = serde_json::from_str(r#"{"id":"s","title":"t"}"#).unwrap();
        assert_eq!((old.agents, old.home, old.asks.len()), (0, false, 0));
        // The home session comes first, under its name and marked; only this Mac's can be it.
        let told = briefs(&sessions, &[], None, Some(("idle-2", "Jarvis")));
        assert_eq!(told.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["idle-2", "far-5", "busy-1", "asks-3", "typed-4"]);
        assert_eq!((told[0].title.as_str(), told[0].home), ("Jarvis", true));
        assert!(told[1..].iter().all(|b| !b.home));
        assert!(!briefs(&sessions, &[], None, Some(("far-5", "Jarvis")))[0].home, "another computer's session is never the home session");
    }

    #[test]
    fn each_session_carries_its_last_report_and_request_and_the_list_stays_inside_a_frame() {
        use relay_core::reports::{Kept, Said};
        let brief = |id: &str| crate::wire::SessionBrief { id: id.into(), title: id.into(), ..Default::default() };
        let kept = vec![
            Kept { session: "a".into(), request: Some(Said { at: 5.0, state: String::new(), text: "Fix the login redirect\nand test it".into() }),
                   reports: vec![Said { at: 8.0, state: "done".into(), text: "old".into() }, Said { at: 9.0, state: "blocked".into(), text: "**Report:** Needs the staging password\nState: blocked".into() }],
                   ..Default::default() },
            Kept { session: "gone".into(), reports: vec![Said { at: 1.0, state: String::new(), text: "x".into() }], ..Default::default() },
        ];
        let told = with_reports(vec![brief("a"), brief("b")], &kept);
        assert_eq!((told[0].report.as_str(), told[0].report_at, told[0].report_state.as_str()), ("Needs the staging password", 9.0, "blocked"));
        assert_eq!(told[0].report_text, "**Report:** Needs the staging password\nState: blocked");
        assert_eq!(told[0].request, "Fix the login redirect");
        assert_eq!(told[1], brief("b"), "nothing kept: nothing added");
        // Many sessions with long reports: the whole reports go, the oldest first, never the first lines.
        let many: Vec<Kept> = (0..60).map(|i| Kept { session: format!("s{i}"), reports: vec![Said { at: i as f64, state: String::new(), text: format!("Line {i}\n{}", "é".repeat(3000)) }], ..Default::default() }).collect();
        let told = with_reports((0..60).map(|i| brief(&format!("s{i}"))).collect(), &many);
        let message = crate::wire::Message::Sessions { sessions: told.clone(), home: String::new(), relays: true, terminal: true, lenses: true, reminders: true };
        assert!(message.to_bytes().len() < pair_net::frame::MAX_FRAME - 1024);
        assert!(told.iter().all(|b| b.report.starts_with("Line ")));
        assert!(told[0].report_text.is_empty() && !told[59].report_text.is_empty(), "the newest keep theirs");
        assert!(told[59].report_text.chars().count() <= REPORT_SENT);
    }

    #[test]
    fn the_phone_is_told_the_home_session_apart_while_it_is_on_running_or_not() {
        let data = std::env::temp_dir().join(format!("phone-home-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let settings = relay_core::settings::Settings::new(data.join("config"));
        let folder = data.join("assistant");
        let in_folder = |id: &str, cwd: &std::path::Path, computer: &str| {
            let mut s = relay_core::sessions::Session { id: id.into(), status: "idle".into(), updated: 1.0, ..Default::default() };
            s.info.cwd = cwd.to_string_lossy().into_owned(); s.info.computer = computer.into();
            s
        };
        let sessions = vec![in_folder("shop", &data.join("shop"), ""), in_folder("h", &folder, ""), in_folder("far", &folder, "Mac mini")];
        // Off: no name, and no session of the list is the home session.
        assert_eq!(home_name(&data), "");
        assert_eq!(home_session(&data, &sessions), None);
        // On, with no name given: "Home"; its folder's session on this Mac is it.
        settings.set(relay_core::home::SWITCH, "on").unwrap();
        settings.set(relay_core::home::FOLDER_KEY, &folder.to_string_lossy()).unwrap();
        assert_eq!(home_name(&data), "Home");
        assert_eq!(home_session(&data, &sessions), Some(("h".to_string(), "Home".to_string())));
        settings.set(relay_core::home::NAME_KEY, "Jarvis").unwrap();
        let (id, name) = home_session(&data, &sessions).unwrap();
        let told = briefs(&sessions, &[], None, Some((&id, &name)));
        assert_eq!(told.iter().filter(|b| b.home).map(|b| (b.id.as_str(), b.title.as_str())).collect::<Vec<_>>(), [("h", "Jarvis")],
                   "only this Mac's session in its folder is marked, under its name");
        // On but not running (none in its folder): still named, so the phone shows it apart.
        assert_eq!(home_session(&data, &sessions[..1]), None);
        assert_eq!(home_name(&data), "Jarvis");
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn what_is_said_after_the_name_goes_to_the_home_session_while_it_is_on() {
        let data = std::env::temp_dir().join(format!("phone-said-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let user = data.join("user");
        let settings = relay_core::settings::Settings::new(data.join("config"));
        // Off, and no session runs: nowhere to go, as before.
        assert!(hand_said(&data, &user, "k", "Kitchen", "", "run the tests").unwrap_err().contains("No Claude session"));
        // On, but not running yet (it is being started): it waits on this Mac for it,
        // under its name; never to another session.
        settings.set(relay_core::home::SWITCH, "on").unwrap();
        settings.set(relay_core::home::NAME_KEY, "Jarvis").unwrap();
        assert_eq!(hand_said(&data, &user, "k", "Kitchen", "", "run the tests"), Ok(HandedSaid { session: "Jarvis".into(), id: String::new(), waits: true }));
        let kept = std::fs::read_to_string(data.join("home-waiting.json")).unwrap();
        assert!(kept.contains("run the tests") && kept.contains("Said aloud to the phone"), "{kept}");
        let _ = std::fs::remove_dir_all(data);
    }
}

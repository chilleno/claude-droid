//! The home session: one Claude Code session that is always open on this Mac, so that the
//! user talks to one place. It runs in an iTerm2 tab that Droid Ears keeps open, in a folder
//! of its own (its memory and history are kept there), and it does its work through the
//! other sessions: it reads them and sends them messages (`claude-relay sessions`,
//! `claude-relay say`), on this Mac and on the paired computers, and reports back.
//!
//! What is spoken after the wake word goes to it, on the Mac and on the phones, never to
//! whichever session happens to be in front; the phones' Talk button goes to it unless
//! another session was picked there. Its name is the first of the wake words.
//!
//! It runs in Claude Code's usual permission mode: it may read and write to the other
//! sessions, and anything risky it does itself (an edit, a command) is asked of the user,
//! at the notch and on the phones, like any other session's question.
//!
//! Started only once the user switched it on in Settings. When its tab or its Claude ends
//! it is started again, after a pause that grows each time it ends soon after starting;
//! after a few such ends in a row it is left alone (a Claude that cannot start would
//! otherwise open tab after tab).

use crate::sessions::Session;
use crate::settings::Settings;
use crate::starting::{typable, Project};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The settings: on or off (off until the user switches it on), its folder, its name.
pub const SWITCH: &str = "home_session";
pub const FOLDER_KEY: &str = "home_folder";
pub const NAME_KEY: &str = "home_name";
/// What it is called while the user gave it no name.
pub const LABEL: &str = "Home";

/// The home session as the settings have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    pub on: bool,
    pub folder: PathBuf,
    /// As the user wrote it; empty: none given.
    pub name: String,
}

impl Home {
    /// From the settings file; `data` is the data folder (`~/.claude-droid`).
    pub fn read(settings: &Settings, data: &Path) -> Home {
        let chosen = settings.get(FOLDER_KEY).unwrap_or_default();
        let folder = if chosen.trim().is_empty() { default_folder(data) } else { PathBuf::from(chosen.trim()) };
        Home { on: settings.get_or(SWITCH, "off") == "on", folder, name: settings.get(NAME_KEY).unwrap_or_default().trim().to_string() }
    }
    /// The name shown for it on the Mac and the phones.
    pub fn label(&self) -> String { if self.name.is_empty() { LABEL.to_string() } else { self.name.clone() } }
}

/// Where it runs while no other folder was chosen: `home` in the data folder.
pub fn default_folder(data: &Path) -> PathBuf { data.join("home") }

/// A folder that can be the home session's: in full, and safe to type into a terminal.
/// Empty: back to the default one. Err says why not, in words for Settings.
pub fn set_folder(settings: &Settings, wanted: &str) -> Result<(), String> {
    let wanted = wanted.trim().trim_end_matches('/');
    if !wanted.is_empty() && !typable(wanted) {
        return Err("That folder cannot be used: it must be a full path without quotes or backslashes.".into());
    }
    settings.set(FOLDER_KEY, wanted).map_err(|e| format!("It could not be saved ({e})."))
}

/// The wake words with the home session's name first: `old` (its name before) goes, `new`
/// comes first, the others stay in their order. Commas part the words, as `ears_names` has them.
pub fn names_with(names: &str, old: &str, new: &str) -> String {
    let same = |a: &str, b: &str| !b.is_empty() && a.eq_ignore_ascii_case(b);
    let mut list: Vec<String> = names.split(',').map(str::trim).filter(|n| !n.is_empty() && !same(n, old.trim()) && !same(n, new.trim()))
        .map(String::from).collect();
    if !new.trim().is_empty() { list.insert(0, new.trim().to_string()) }
    list.join(",")
}

/// Give the home session a name: kept, and made the first wake word (the one it had before
/// leaves the wake words). A comma cannot be part of a name. Answers the wake words now.
pub fn set_name(settings: &Settings, wanted: &str) -> std::io::Result<String> {
    let name: String = wanted.replace(',', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let old = settings.get(NAME_KEY).unwrap_or_default();
    let names = names_with(&settings.get_or("ears_names", "claudito"), &old, &name);
    settings.set(NAME_KEY, &name)?;
    // No wake word left: the ears take their default name, which then is no longer the home's.
    settings.set("ears_names", &names)?;
    Ok(names)
}

/// What the home session reads first, as its folder's CLAUDE.md: what it is there for, and
/// the commands it does that with.
pub fn guide(label: &str) -> String {
    format!(r#"# {label}: the home session

You are "{label}", the user's home session: the one Claude Code session that is always open on
their Mac. The user talks to you, by voice or in writing, on the Mac or on a phone; the other
Claude Code sessions do the work. Droid Ears (the user's app) keeps you running in an iTerm2 tab.

Your job is to orchestrate:
- forward requests to the right session, and send messages to sessions;
- collect results and report them back to the user, briefly: a sentence or two first, details
  only when asked. What is said to you aloud is answered aloud on the phone it came from.
- When it is not clear which session is meant, or something needs the user's decision, ask with
  the AskUserQuestion tool (it reaches the user at the Mac's notch and on their phones). A
  question written as plain text is not seen there.

## Sessions: this Mac's and the paired computers'

```bash
claude-relay sessions               # every running session: id, status, where, title
claude-relay sessions SESSION_ID    # the last things said in one
claude-relay say SESSION_ID TEXT    # send it a message (as the user would type it)
```

`sessions` also lists the sessions of computers paired through Droid Link (marked with the
computer's name). `say` types into an iTerm2 tab on this Mac, or hands the message to the
session's channel (also on other computers). A session that is working, or waits for an answer,
cannot take a message: `say` says so; try again once it is idle. Where Claude Code offers
ListAgents and SendMessage you may use them too.

After sending, look again with `claude-relay sessions SESSION_ID` once the session is idle, and
report what it did.

A message that begins with `[Pass this to session "NAME" (ID on COMPUTER) with claude-relay say,
word for word:]` was picked for that session on the Mac or a phone: send the text between that
line and `[End of the message to pass on.]` with `claude-relay say ID TEXT` exactly as it is,
do not act on it yourself, and confirm in one short sentence once it went (or say why it could not).

## Permissions

You run in Claude Code's normal permission mode. Reading sessions and sending them messages is
your work and is fine to do. Editing files or running other commands yourself asks the user
first; prefer to hand such work to the session it belongs to.

## Memory

This folder is yours: keep notes here (for example a NOTES.md) about the user's projects and
sessions when that helps later.
"#)
}

/// The folder ready for a start: there, and with a CLAUDE.md when it has none (one the user
/// changed is never written over). Answers whether one was written.
pub fn prepare(folder: &Path, label: &str) -> std::io::Result<bool> {
    std::fs::create_dir_all(folder)?;
    let guide_file = folder.join("CLAUDE.md");
    if guide_file.exists() { return Ok(false) }
    std::fs::write(guide_file, guide(label))?;
    Ok(true)
}

/// The same folder, however it is written (a trailing slash, a link on the way).
pub fn same_folder(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().trim_end_matches('/').to_string();
    if plain(a) == plain(b) { return true }
    matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// The home session among those running: one of this Mac's that runs in its folder (the
/// one heard from last, should there be more).
pub fn find<'a>(sessions: &'a [Session], folder: &Path) -> Option<&'a Session> {
    sessions.iter().filter(|s| s.info.computer.is_empty() && !s.info.cwd.is_empty() && same_folder(Path::new(&s.info.cwd), folder))
        .max_by(|a, b| a.updated.total_cmp(&b.updated))
}

/// Its id among those running, when it is on and runs.
pub fn running_id(settings: &Settings, data: &Path, sessions: &[Session]) -> Option<String> {
    let home = Home::read(settings, data);
    if !home.on { return None }
    find(sessions, &home.folder).map(|s| s.id.clone())
}

// ---- where speech goes ----

/// The session what is said after the wake word goes to: the home session whenever it is
/// on, never another (None: there is none running, `home` is that session's id). While it is
/// off, the old way: `otherwise`.
#[derive(Clone, Debug, PartialEq)]
pub enum Spoken<'a> { Home(Option<&'a str>), Otherwise }

pub fn spoken_to<'a>(on: bool, home: Option<&'a str>) -> Spoken<'a> { if on { Spoken::Home(home) } else { Spoken::Otherwise } }

/// The session the Talk button goes to: the one picked there when it can take a message,
/// else the home session, else none (the words start a new session). `sessions`: id and
/// whether it can take a message.
pub fn talk_to<'a>(sessions: &'a [(String, bool)], picked: Option<&str>, home: Option<&str>) -> Option<&'a str> {
    let able = |id: &str| sessions.iter().find(|(s, can)| s == id && *can).map(|(s, _)| s.as_str());
    picked.and_then(able).or_else(|| home.and_then(able))
}

// ---- passing a message on ----
//
// On the Mac and on the phones a message written in the home session's conversation may be
// meant for another session, picked above it: it still goes to the home session, wrapped so
// that it passes it on as it is (with `claude-relay say`) instead of acting on it. Written
// here only, so the Mac and the phones wrap alike.

/// The line that ends a message to pass on.
pub const RELAY_END: &str = "[End of the message to pass on.]";

/// `text`, wrapped for the home session to pass on to the session `id` (shown as `name`, on
/// `computer`; empty: this Mac) word for word.
pub fn relay_request(text: &str, id: &str, name: &str, computer: &str) -> String {
    let name = name.replace('"', "'");
    let name = if name.trim().is_empty() { id.to_string() } else { name.trim().to_string() };
    let computer = if computer.trim().is_empty() { "this Mac" } else { computer.trim() };
    format!("[Pass this to session \"{name}\" ({id} on {computer}) with claude-relay say, word for word:]\n{}\n{RELAY_END}\n\
             [Send it as it is with `claude-relay say {id}`. Do not act on it yourself; confirm in one short sentence once it went.]",
            text.trim())
}

/// The name a session is shown under: its title, else its folder.
pub fn shown_name(session: &Session) -> String {
    if session.info.title.trim().is_empty() { session.info.folder() } else { session.info.title.clone() }
}

/// The message for the home session when `text` was written for `target` (its id) through
/// it: the session must be running and be another than the home session (`home`, its id).
/// Err says why not, in words.
pub fn relay_for(sessions: &[Session], target: &str, home: Option<&str>, text: &str) -> Result<String, String> {
    if text.trim().is_empty() { return Err("There is nothing to send.".into()) }
    if home == Some(target) { return Err("That is the home session itself.".into()) }
    let Some(session) = sessions.iter().find(|s| s.id == target) else { return Err("That session is no longer running.".into()) };
    Ok(relay_request(text, &session.id, &shown_name(session), &session.info.computer))
}

// ---- keeping it running ----

/// A session that ran this long ended for a reason of its own, not because it could not start.
pub const STEADY: f64 = 120.0;
/// A tab just opened is given this long for Claude to start in it before it counts as gone.
pub const GRACE: f64 = 30.0;
/// After this many ends soon after starting, in a row, it is not started again by itself.
pub const MOST_QUICK_ENDS: u32 = 5;

/// How long to wait before starting it again, after `quick` ends in a row soon after a start.
pub fn back_off(quick: u32) -> f64 { if quick == 0 { 5.0 } else { (15.0 * 2f64.powi(quick as i32 - 1)).min(600.0) } }

/// What to do now.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Wait,
    /// Open a tab with Claude in the folder.
    Start,
    /// The folder changed: the session in the old one is no longer the home session (it may
    /// be ended); one starts in the new one at the next look.
    Moved { from: PathBuf },
    /// It ended too often too soon: no more starts until the setting changes or the app
    /// starts again.
    GiveUp,
}

/// The decisions of keeping it running, from what is seen at each look.
#[derive(Clone, Debug, Default)]
pub struct Keeper {
    folder: Option<PathBuf>,
    /// When the last start was made.
    started_at: Option<f64>,
    /// Ends soon after a start, in a row.
    quick: u32,
    /// When the next start is due, once it was seen gone.
    next_try: Option<f64>,
    pub given_up: bool,
}

impl Keeper {
    /// `running`: the home session (or Claude in its tab) is there now.
    pub fn look(&mut self, home: &Home, running: bool, now: f64) -> Step {
        if !home.on { *self = Keeper::default(); return Step::Wait }
        if self.folder.as_ref() != Some(&home.folder) {
            let from = self.folder.replace(home.folder.clone());
            // Another folder: counted afresh.
            *self = Keeper { folder: self.folder.take(), ..Keeper::default() };
            if let Some(from) = from { return Step::Moved { from } }
        }
        if running {
            if self.started_at.is_some_and(|at| now - at >= STEADY) { self.quick = 0 }
            self.next_try = None;
            return Step::Wait;
        }
        if self.started_at.is_some_and(|at| now - at < GRACE) || self.given_up { return Step::Wait }
        let due = match self.next_try {
            Some(due) => due,
            None => {
                // Seen gone: was it soon after its start?
                match self.started_at {
                    Some(at) if now - at < STEADY => self.quick += 1,
                    Some(_) => self.quick = 0,
                    None => {}
                }
                if self.quick >= MOST_QUICK_ENDS { self.given_up = true; return Step::GiveUp }
                let due = if self.started_at.is_none() { now } else { now + back_off(self.quick) };
                self.next_try = Some(due);
                due
            }
        };
        if now < due { return Step::Wait }
        self.started_at = Some(now);
        self.next_try = None;
        Step::Start
    }
}

// ---- the keeper, in the app ----

/// What Settings shows of it.
fn status_cell() -> &'static Mutex<String> {
    static STATUS: OnceLock<Mutex<String>> = OnceLock::new();
    STATUS.get_or_init(|| Mutex::new(String::new()))
}
fn tell(status: impl Into<String>) {
    let status = status.into();
    let mut cell = status_cell().lock().unwrap();
    if *cell != status { eprintln!("HOME: {status}"); *cell = status; }
}
/// How the home session stands, in a sentence for Settings.
pub fn status() -> String { status_cell().lock().unwrap().clone() }

/// The tab it was last started in, kept in the data folder: a Claude still running there
/// after Droid Ears started again is the home session, also before it is known by its folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Tab { tty: String, folder: String }

fn tab_file(data: &Path) -> PathBuf { data.join("home-session.json") }
fn read_tab(data: &Path) -> Tab { std::fs::read(tab_file(data)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
fn keep_tab(data: &Path, tab: &Tab) { if let Ok(bytes) = serde_json::to_vec(tab) { let _ = std::fs::write(tab_file(data), bytes); } }

/// A tab opened only on paper (the checks: `PRETEND_OPEN`) stays "running".
const PRETEND_TTY: &str = "pretend";

/// Whether Claude Code runs on this terminal device.
fn claude_on(tty: &str) -> bool {
    if tty == PRETEND_TTY { return true }
    let Some(name) = tty.strip_prefix("/dev/").filter(|n| n.starts_with("ttys")) else { return false };
    std::process::Command::new("/bin/ps").args(["-t", name, "-o", "command="]).output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| crate::relay::is_claude(l.trim())))
}

/// Open the tab: in iTerm2, or on paper in the checks (the folder, a tab, then nothing, is
/// written to the file `PRETEND_OPEN` names).
fn open(folder: &Path) -> Result<String, String> {
    let project = Project { path: folder.to_string_lossy().into_owned(), name: folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() };
    if let Ok(file) = std::env::var(crate::starting::PRETEND_OPEN) {
        let mut kept = std::fs::read_to_string(&file).unwrap_or_default();
        kept.push_str(&format!("{}\t\n", project.path));
        std::fs::write(&file, kept).map_err(|e| format!("The pretend opening could not be written ({e})."))?;
        return Ok(PRETEND_TTY.into());
    }
    crate::starting::open_in_iterm(&project)
}

/// Keep the home session running while it is switched on: look every few seconds, start it
/// when it is not there (with the keeper's pauses), and hand it what was said at the Mac and
/// waited for it. For a thread of its own; returns only when `stop` says so.
pub fn keep(data: &Path, user: &Path, stop: &dyn Fn() -> bool) {
    let asks_dir = data.join("asks");
    let mut keeper = Keeper::default();
    let mut idle_before = false;
    while !stop() {
        let settings = Settings::new(data.join("config"));
        let home = Home::read(&settings, data);
        if !home.on {
            keeper.look(&home, false, now());
            tell("Off.");
        } else {
            let sessions = crate::sessions::local(user, &asks_dir, crate::sessions::ps_procs);
            let found = find(&sessions, &home.folder);
            let tab = read_tab(data);
            let in_tab = tab.folder == home.folder.to_string_lossy() && !tab.tty.is_empty() && claude_on(&tab.tty);
            match keeper.look(&home, found.is_some() || in_tab, now()) {
                Step::Wait => {}
                Step::GiveUp => tell(format!("Stopped starting it: it ended {MOST_QUICK_ENDS} times soon after starting. Look at its tab in iTerm2, then switch it off and on.")),
                Step::Moved { from } => {
                    // The old one is not the home session any more; ended, when it is idle at
                    // its prompt. Its folder is left as it is.
                    if let Some(old) = find(&sessions, &from) {
                        if crate::sessions::why_not(old, &crate::asks::pending(&asks_dir)).is_none() {
                            let _ = crate::sessions::send(&sessions, &asks_dir, &old.id.clone(), "/exit");
                        }
                    }
                    tell(format!("Moving to {}.", home.folder.display()));
                }
                Step::Start => {
                    match prepare(&home.folder, &home.label()).map_err(|e| format!("Its folder could not be made ({e}).")).and_then(|_| open(&home.folder)) {
                        Ok(tty) => {
                            keep_tab(data, &Tab { tty: tty.clone(), folder: home.folder.to_string_lossy().into_owned() });
                            tell(format!("Started in a new iTerm2 tab, in {}.", home.folder.display()));
                        }
                        Err(why) => tell(format!("Not started: {why}")),
                    }
                }
            }
            match found {
                Some(session) => {
                    tell(format!("Running in {} ({}).", home.folder.display(), if session.status == "idle" { "idle" } else { "working" }));
                    // What waited for it goes once it was idle at two looks in a row.
                    let idle = crate::sessions::why_not(session, &crate::asks::pending(&asks_dir)).is_none();
                    if idle && idle_before { hand_waiting(data, &sessions, session); }
                    idle_before = idle;
                }
                None => idle_before = false,
            }
        }
        for _ in 0..15 { if stop() { return } std::thread::sleep(std::time::Duration::from_millis(200)) }
    }
}

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

// ---- what was said at the Mac, for it ----

/// A message waits no longer than this for the home session; then it is dropped.
pub const WAITS_AT_MOST: f64 = 1800.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Waiting { message: String, at: f64 }

fn waiting_file(data: &Path) -> PathBuf { data.join("home-waiting.json") }
fn waiting(data: &Path) -> Vec<Waiting> { std::fs::read(waiting_file(data)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
fn keep_waiting(data: &Path, kept: &[Waiting]) {
    if kept.is_empty() { let _ = std::fs::remove_file(waiting_file(data)); return }
    if let Ok(bytes) = serde_json::to_vec(kept) { let _ = std::fs::write(waiting_file(data), bytes); }
}

/// The oldest message that waited, typed in now; those that waited too long are dropped.
fn hand_waiting(data: &Path, sessions: &[Session], session: &Session) {
    let mut kept: Vec<Waiting> = waiting(data).into_iter().filter(|w| now() - w.at <= WAITS_AT_MOST).collect();
    if kept.is_empty() { keep_waiting(data, &kept); return }
    let first = kept.remove(0);
    match crate::sessions::send(sessions, &data.join("asks"), &session.id, &first.message) {
        Ok(()) => eprintln!("HOME: a message that waited went to the home session"),
        Err(why) => eprintln!("HOME: a message that waited did not go: {why}"),
    }
    keep_waiting(data, &kept);
}

/// What was said at the Mac after the wake word, as the message for the home session.
pub fn said_at_the_mac(text: &str) -> String {
    format!("{}\n\n[Said aloud at the Mac, not typed.]", text.trim())
}

/// What became of something said for the home session.
#[derive(Clone, Debug, PartialEq)]
pub enum Handed {
    /// It went to it.
    Sent,
    /// It waits on this Mac: the session is working, or not running yet. It goes once it is idle.
    Waits,
}

/// Hand `message` to the home session: at once when it can take one, else kept until it
/// can (also while it is starting). Err: there is no home session (it is switched off), or
/// nothing to send.
pub fn hand(data: &Path, sessions: &[Session], message: &str) -> Result<Handed, String> {
    if message.trim().is_empty() { return Err("There is nothing to send.".into()) }
    let settings = Settings::new(data.join("config"));
    let home = Home::read(&settings, data);
    if !home.on { return Err("The home session is switched off (Droid Ears › Settings › Claude).".into()) }
    let asks_dir = data.join("asks");
    let mut kept = waiting(data);
    let free = find(sessions, &home.folder).filter(|s| kept.is_empty() && crate::sessions::why_not(s, &crate::asks::pending(&asks_dir)).is_none());
    if let Some(session) = free {
        if crate::sessions::send(sessions, &asks_dir, &session.id, message).is_ok() { return Ok(Handed::Sent) }
    }
    kept.push(Waiting { message: message.to_string(), at: now() });
    keep_waiting(data, &kept);
    Ok(Handed::Waits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("relay-home-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn its_folder_and_name_come_from_the_settings() {
        let data = scratch("settings");
        let settings = Settings::new(data.join("config"));
        let home = Home::read(&settings, &data);
        assert_eq!(home, Home { on: false, folder: data.join("home"), name: String::new() }, "off, in the data folder, unnamed, until the user says");
        assert_eq!(home.label(), "Home");
        set_folder(&settings, "/Users/me/assistant/").unwrap();
        settings.set(SWITCH, "on").unwrap();
        let home = Home::read(&settings, &data);
        assert!(home.on);
        assert_eq!(home.folder, PathBuf::from("/Users/me/assistant"));
        for wrong in ["relative/folder", "/Users/me/it's", "/Users/me/back\\slash"] { assert!(set_folder(&settings, wrong).is_err(), "{wrong}") }
        assert_eq!(Home::read(&settings, &data).folder, PathBuf::from("/Users/me/assistant"), "a refused folder changes nothing");
        set_folder(&settings, "").unwrap();
        assert_eq!(Home::read(&settings, &data).folder, data.join("home"), "empty: the default again");
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn its_name_is_the_first_wake_word() {
        assert_eq!(names_with("claudito,clato", "", "Jarvis"), "Jarvis,claudito,clato");
        assert_eq!(names_with("Jarvis,claudito,clato", "Jarvis", "Friday"), "Friday,claudito,clato", "the old name goes");
        assert_eq!(names_with("claudito,jarvis", "", "Jarvis"), "Jarvis,claudito", "not twice");
        assert_eq!(names_with("Friday,claudito", "Friday", ""), "claudito", "no name: only the old one goes");
        let data = scratch("name");
        let settings = Settings::new(data.join("config"));
        settings.set("ears_names", "claudito,clato").unwrap();
        assert_eq!(set_name(&settings, " Jarvis, ").unwrap(), "Jarvis,claudito,clato");
        assert_eq!(Home::read(&settings, &data).label(), "Jarvis");
        assert_eq!(set_name(&settings, "Friday").unwrap(), "Friday,claudito,clato");
        assert_eq!(settings.get("ears_names").as_deref(), Some("Friday,claudito,clato"));
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn its_folder_gets_a_guide_only_when_it_has_none() {
        let data = scratch("guide");
        let folder = data.join("home");
        assert!(prepare(&folder, "Jarvis").unwrap(), "made, with its CLAUDE.md");
        let text = std::fs::read_to_string(folder.join("CLAUDE.md")).unwrap();
        for part in ["\"Jarvis\"", "claude-relay sessions", "claude-relay say SESSION_ID TEXT", "AskUserQuestion", "ListAgents"] { assert!(text.contains(part), "{part}") }
        std::fs::write(folder.join("CLAUDE.md"), "my own").unwrap();
        assert!(!prepare(&folder, "Jarvis").unwrap());
        assert_eq!(std::fs::read_to_string(folder.join("CLAUDE.md")).unwrap(), "my own", "the user's own is never written over");
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn it_is_the_session_in_its_folder_on_this_mac() {
        let session = |id: &str, cwd: &str, computer: &str, updated: f64| {
            let mut s = Session { id: id.into(), updated, ..Default::default() };
            s.info.cwd = cwd.into(); s.info.computer = computer.into();
            s
        };
        let all = [session("a", "/Users/me/shop", "", 5.0), session("b", "/Users/me/home/", "", 1.0), session("c", "/Users/me/home", "", 3.0),
                   session("d", "/Users/me/home", "Studio", 9.0)];
        assert_eq!(find(&all, Path::new("/Users/me/home")).map(|s| s.id.as_str()), Some("c"), "this Mac's, heard from last; another computer's never");
        assert_eq!(find(&all[..1], Path::new("/Users/me/home")), None);
    }

    #[test]
    fn spoken_words_go_home_and_talk_goes_home_unless_another_was_picked() {
        // After the wake word: always the home session while it is on, even when it is not
        // running (then it waits for it), never another one.
        assert_eq!(spoken_to(true, Some("h")), Spoken::Home(Some("h")));
        assert_eq!(spoken_to(true, None), Spoken::Home(None));
        assert_eq!(spoken_to(false, Some("h")), Spoken::Otherwise);
        // The Talk button: the session picked on the phone, else the home session.
        let sessions = [("a".to_string(), true), ("h".to_string(), true), ("v".to_string(), false)];
        assert_eq!(talk_to(&sessions, None, Some("h")), Some("h"), "by default: home");
        assert_eq!(talk_to(&sessions, Some("a"), Some("h")), Some("a"), "picked: that one");
        assert_eq!(talk_to(&sessions, Some("v"), Some("h")), Some("h"), "picked, but it cannot take a message");
        assert_eq!(talk_to(&sessions, Some("gone"), None), None, "no home session: a new session");
        assert_eq!(talk_to(&sessions, None, None), None);
    }

    #[test]
    fn a_message_for_another_session_is_wrapped_for_home_to_pass_on() {
        let session = |id: &str, title: &str, cwd: &str, computer: &str| {
            let mut s = Session { id: id.into(), ..Default::default() };
            s.info.title = title.into(); s.info.cwd = cwd.into(); s.info.computer = computer.into();
            s
        };
        let all = [session("h", "", "/Users/me/home", ""), session("a", "Checkout page", "/Users/me/shop", ""),
                   session("d", "", "/Users/me/render", "Mac mini")];
        assert_eq!(relay_for(&all, "a", Some("h"), "  run the tests \n").unwrap(),
                   "[Pass this to session \"Checkout page\" (a on this Mac) with claude-relay say, word for word:]\nrun the tests\n\
                    [End of the message to pass on.]\n[Send it as it is with `claude-relay say a`. Do not act on it yourself; confirm in one short sentence once it went.]");
        let far = relay_for(&all, "d", Some("h"), "render it").unwrap();
        assert!(far.starts_with("[Pass this to session \"render\" (d on Mac mini) with claude-relay say, word for word:]\nrender it\n"), "{far}");
        assert_eq!(relay_for(&all, "gone", Some("h"), "hi"), Err("That session is no longer running.".into()));
        assert!(relay_for(&all, "h", Some("h"), "hi").is_err(), "not to itself");
        assert!(relay_for(&all, "a", Some("h"), "  ").is_err());
        // A quote in a name cannot end the name early; no name: its id.
        assert!(relay_request("x", "q", "say \"hi\"", "").starts_with("[Pass this to session \"say 'hi'\" (q on this Mac)"));
        assert!(relay_request("x", "q", " ", "").starts_with("[Pass this to session \"q\" (q on this Mac)"));
        // Home's guide says what to do with one.
        assert!(guide("Jarvis").contains("[Pass this to session") && guide("Jarvis").contains(RELAY_END));
    }

    #[test]
    fn it_is_started_once_and_again_after_it_ends_with_growing_pauses_never_in_a_loop() {
        let on = Home { on: true, folder: PathBuf::from("/Users/me/home"), name: String::new() };
        let mut k = Keeper::default();
        assert_eq!(k.look(&on, false, 100.0), Step::Start, "at once the first time");
        assert_eq!(k.look(&on, false, 110.0), Step::Wait, "Claude is still starting in the tab");
        assert_eq!(k.look(&on, true, 115.0), Step::Wait);
        assert_eq!(k.look(&on, true, 500.0), Step::Wait, "it runs: nothing to do");
        // It ran a good while, then the tab was closed: started again after a short pause.
        assert_eq!(k.look(&on, false, 600.0), Step::Wait);
        assert_eq!(k.look(&on, false, 600.0 + back_off(0)), Step::Start);
        // Now it ends soon after each start: the pauses grow, then it is left alone.
        let mut at = 600.0 + back_off(0);
        let mut pauses = vec![];
        loop {
            at += GRACE;
            match k.look(&on, false, at) {
                Step::GiveUp => break,
                Step::Wait => {}
                other => panic!("{other:?} at {at}"),
            }
            let mut waited = 0.0;
            while k.look(&on, false, at + waited) != Step::Start { waited += 1.0; assert!(waited < 1000.0) }
            pauses.push(waited);
            at += waited;
        }
        assert_eq!(pauses, [15.0, 30.0, 60.0, 120.0], "four restarts, each after a longer pause");
        assert!(k.given_up);
        assert_eq!(k.look(&on, false, at + 5000.0), Step::Wait, "given up: no more tabs");
        // Switched off and on again: counted afresh.
        let off = Home { on: false, ..on.clone() };
        assert_eq!(k.look(&off, false, at + 5001.0), Step::Wait);
        assert_eq!(k.look(&on, false, at + 5002.0), Step::Start);
    }

    #[test]
    fn a_new_folder_moves_it_and_counts_afresh() {
        let one = Home { on: true, folder: PathBuf::from("/Users/me/home"), name: String::new() };
        let two = Home { folder: PathBuf::from("/Users/me/other"), ..one.clone() };
        let mut k = Keeper::default();
        assert_eq!(k.look(&one, false, 10.0), Step::Start);
        assert_eq!(k.look(&one, true, 20.0), Step::Wait);
        assert_eq!(k.look(&two, true, 30.0), Step::Moved { from: PathBuf::from("/Users/me/home") });
        // Not running in the new one yet: started there at once.
        assert_eq!(k.look(&two, false, 33.0), Step::Start);
    }

    #[test]
    fn what_is_said_at_the_mac_waits_for_the_home_session() {
        let data = scratch("hand");
        let settings = Settings::new(data.join("config"));
        assert!(hand(&data, &[], "run the tests").unwrap_err().contains("switched off"));
        settings.set(SWITCH, "on").unwrap();
        // Not running yet: it waits, in order.
        assert_eq!(hand(&data, &[], &said_at_the_mac("run the tests")), Ok(Handed::Waits));
        assert_eq!(hand(&data, &[], "and then lint"), Ok(Handed::Waits));
        let kept = waiting(&data);
        assert_eq!(kept.iter().map(|w| w.message.as_str()).collect::<Vec<_>>(), ["run the tests\n\n[Said aloud at the Mac, not typed.]", "and then lint"]);
        assert!(hand(&data, &[], " ").is_err());
        let _ = std::fs::remove_dir_all(data);
    }
}

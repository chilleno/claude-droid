//! Claude's questions, permissions and notices; the settings file; the Sessions window; saved prompts.

use std::collections::HashMap;
use std::sync::Arc;

// ---- settings ----

/// The settings file, `~/.claude-droid/config`.
#[derive(uniffi::Object)]
pub struct SettingsFile(relay_core::settings::Settings);

#[uniffi::export]
impl SettingsFile {
    #[uniffi::constructor]
    pub fn new(path: String) -> Arc<Self> { Arc::new(Self(relay_core::settings::Settings::new(path))) }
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
    relay_core::settings::SWITCHES.iter().map(|s| SettingSwitch { key: s.key.into(), default_on: s.default_on, about: s.about.into() }).collect()
}

/// Every event the droid can react to, in the order `droidctl mute` lists them.
#[uniffi::export]
pub fn reaction_events() -> Vec<String> { relay_core::hooks::EVENTS.iter().map(|e| e.to_string()).collect() }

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
    relay_core::asks::pending(std::path::Path::new(&dir)).into_iter().map(ask_item).collect()
}

/// Tell the hook the app has the ask; only then does it wait without a limit.
#[uniffi::export]
pub fn ask_mark_seen(dir: String, id: String) { relay_core::asks::mark_seen(std::path::Path::new(&dir), &id) }

/// Hand the user's decision to the hook. False when it could not be written.
#[uniffi::export]
pub fn ask_answer(dir: String, id: String, reply: AskReply) -> bool {
    relay_core::asks::deliver(std::path::Path::new(&dir), &id, &ask_reply(reply)).is_ok()
}

/// True while the ask's file is there (a question from another computer lasts that long).
#[uniffi::export]
pub fn ask_exists(dir: String, id: String) -> bool { relay_core::asks::exists(std::path::Path::new(&dir), &id) }

/// Asks shown in a terminal too that were answered or cancelled there: removed. Their ids.
#[uniffi::export]
pub fn asks_sweep(dir: String) -> Vec<String> { relay_core::asks::sweep(std::path::Path::new(&dir)) }

/// Where a new ask goes (see `relay_core::asks::place_of`).
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum AskPlace { Notch, Phones, Window }

/// Where a new ask goes: at the notch, on the phones only, or back to Claude's window.
#[uniffi::export]
pub fn ask_place(id: String, remote: bool, mode: String, claude_in_front: bool, phone_takes: bool) -> AskPlace {
    match relay_core::asks::place_of(&id, remote, &mode, claude_in_front, phone_takes) {
        relay_core::asks::Place::Notch => AskPlace::Notch,
        relay_core::asks::Place::Phones => AskPlace::Phones,
        relay_core::asks::Place::Window => AskPlace::Window,
    }
}

/// The ask is over (its hook is gone): remove its files.
#[uniffi::export]
pub fn ask_forget(dir: String, id: String) { relay_core::asks::forget(std::path::Path::new(&dir), &id) }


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

pub fn label(info: relay_core::session::SessionInfo) -> SessionLabel {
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
    relay_core::hooks::mac_queue_read(&text, now).into_iter()
        .map(|e| MacReactionItem { event: e.event, sound: e.sound, notch: e.notch, session: label(e.session) }).collect()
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
    /// Its subagents that still run: it is busy while any does.
    pub agents: u32,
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
    /// The home session Droid Ears keeps open (this Mac's only): listed first, with a house,
    /// under the name the user gave it.
    pub home: bool,
}

/// One thing said in a session.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SessionLine {
    pub from_user: bool,
    pub text: String,
    /// "2026-12-03T10:15:00.000Z", or empty.
    pub at: String,
}

pub fn session_item(session: relay_core::sessions::Session, key: &str, asks: &[relay_core::asks::Ask]) -> SessionItem {
    let note = relay_core::sessions::why_not(&session, asks).unwrap_or_default();
    let via = if !session.info.computer.is_empty() { if session.channel { "remote" } else { "" } } else if session.channel { "channel" } else if session.place == "iterm" { "iterm" } else { "" };
    let mut shown = session.info.clone();
    shown.computer = String::new();
    SessionItem {
        title: if session.info.title.is_empty() { session.info.folder() } else { session.info.title.clone() },
        line: shown.line(), computer: session.info.computer, computer_key: key.to_string(),
        via: via.to_string(),
        id: session.id, status: session.status, agents: session.agents, place: session.place, can_send: note.is_empty(), note, transcript: session.transcript,
        home: false,
    }
}

pub fn user_home() -> std::path::PathBuf { std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()) }

/// The Claude Code sessions running on this Mac, the one heard from last first. Not for the
/// main thread: it asks `ps`.
#[uniffi::export]
pub fn sessions_local() -> Vec<SessionItem> {
    let home = remote_home();
    let asks = relay_core::asks::pending(&home.join("asks"));
    let sessions = relay_core::sessions::local(&user_home(), &home.join("asks"), relay_core::sessions::ps_procs);
    let settings = relay_core::settings::Settings::new(home.join("config"));
    let home_id = relay_core::home::running_id(&settings, &home, &sessions);
    let label = relay_core::home::Home::read(&settings, &home).label();
    let mut items: Vec<SessionItem> = sessions.into_iter().map(|s| {
        let is_home = home_id.as_deref() == Some(s.id.as_str());
        let mut item = session_item(s, "", &asks);
        if is_home { item.home = true; item.title = label.clone(); }
        item
    }).collect();
    // The home session first; the others keep their order.
    items.sort_by_key(|item| !item.home);
    items
}

/// The sessions other computers told of through Droid Link, by computer. Calling this says
/// "the Sessions window is open": while it is called every few seconds, those computers also
/// tell what was last said.
#[uniffi::export]
pub fn sessions_remote(now: f64) -> Vec<SessionItem> {
    let home = remote_home();
    relay_core::sessions::watch(&home);
    relay_core::sessions::remote(&home, now).into_iter()
        .flat_map(|(key, report)| report.sessions.into_iter().map(move |s| session_item(s, &key, &[]))).collect()
}

/// The last `count` things said in a session, oldest first.
#[uniffi::export]
pub fn session_lines(session: SessionItem, count: u32) -> Vec<SessionLine> {
    let lines = if session.computer_key.is_empty() { relay_core::sessions::recent(&session.transcript, count as usize) }
                else { relay_core::sessions::remote_lines(&remote_home(), &session.computer_key, &session.id) };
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
        return relay_core::sessions::send_remote(&remote_home(), &computer_key, &id, &text, now, 15.0).err().unwrap_or_default();
    }
    let sessions = relay_core::sessions::local(&user_home(), &remote_home().join("asks"), relay_core::sessions::ps_procs);
    relay_core::sessions::send(&sessions, &remote_home().join("asks"), &id, &text).err().unwrap_or_default()
}

// ---- saved prompts ----

/// A message the user sends to sessions again and again, under a name.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SavedPrompt {
    pub name: String,
    pub text: String,
}

pub fn prompts_file() -> std::path::PathBuf { remote_home().join("prompts.json") }

/// The saved prompts, in the order they were made.
#[uniffi::export]
pub fn prompts_list() -> Vec<SavedPrompt> {
    relay_core::prompts::list(&prompts_file()).into_iter().map(|p| SavedPrompt { name: p.name, text: p.text }).collect()
}

/// Save a prompt: `was` is "" for a new one, else the name of the one to change. Answers ""
/// when it is saved, else what stood in the way.
#[uniffi::export]
pub fn prompt_save(was: String, name: String, text: String) -> String {
    relay_core::prompts::save(&prompts_file(), &was, &name, &text).err().unwrap_or_default()
}

/// Delete the prompt with this name. False when there is none or the file could not be written.
#[uniffi::export]
pub fn prompt_remove(name: String) -> bool { relay_core::prompts::remove(&prompts_file(), &name) }

/// The folder everything is kept in (`$DROID_HOME`, else `~/.claude-droid`), after moving the
/// folder of the project's old name there the first time.
#[uniffi::export]
pub fn prepare_data_home() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    relay_core::settings::data_home(std::path::Path::new(&home), std::env::var("DROID_HOME").ok().as_deref()).to_string_lossy().into_owned()
}

/// The reactions this Mac can play as a sound when no droid is connected.
#[uniffi::export]
pub fn mac_sound_events() -> Vec<String> { relay_core::hooks::MAC_EVENTS.iter().map(|e| e.to_string()).collect() }

/// The ones switched on: `setting` is the `mac_events` setting, None when it was never set.
#[uniffi::export]
pub fn mac_events_on(setting: Option<String>) -> Vec<String> { relay_core::hooks::mac_events(setting.as_deref()) }

/// The `mac_events` setting after one event is switched on or off.
#[uniffi::export]
pub fn mac_events_after(setting: Option<String>, event: String, on: bool) -> String {
    let now = relay_core::hooks::mac_events(setting.as_deref());
    relay_core::hooks::mac_events_after(&now, &event, on).unwrap_or(now).join(",")
}

/// The `muted` setting after one event is muted or let through again. An event that does
/// not exist changes nothing.
#[uniffi::export]
pub fn muted_after(muted: String, event: String, mute: bool) -> String {
    let list: Vec<String> = muted.split(',').filter(|e| !e.is_empty()).map(String::from).collect();
    relay_core::hooks::muted_after(&list, &event, mute).unwrap_or(list).join(",")
}

/// A question, and an answer, between the core's form and the shell's.
pub fn ask_item(ask: relay_core::asks::Ask) -> AskItem {
    AskItem {
        id: ask.id,
        kind: match ask.kind { relay_core::asks::Kind::Question => AskKind::Question, relay_core::asks::Kind::Permission => AskKind::Permission },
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

pub fn ask_reply(reply: AskReply) -> relay_core::asks::Reply {
    match reply {
        AskReply::Terminal => relay_core::asks::Reply::Terminal,
        AskReply::Answers { answers } => relay_core::asks::Reply::Answers(answers.into_iter().collect()),
        AskReply::Allow => relay_core::asks::Reply::Allow,
        AskReply::Deny => relay_core::asks::Reply::Deny,
    }
}

/// The folder everything is kept in.
pub fn remote_home() -> std::path::PathBuf { std::path::PathBuf::from(prepare_data_home()) }

uniffi::setup_scaffolding!();

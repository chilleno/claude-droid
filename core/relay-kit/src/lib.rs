//! Claude's questions, permissions and notices; the settings file; the Sessions window and
//! the Attention screen; saved prompts.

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
    /// "iterm", "droid" (the home session's own terminal in Droid Ears), "terminal", "app".
    pub place: String,
    /// How a message reaches it: "channel" (handed to the plugin's channel, nothing typed),
    /// "iterm" (typed into its tab), "droid" (typed into Droid Ears' own terminal), "remote"
    /// (another computer's, handed to its channel there), "remote-typed" (another computer's,
    /// typed into its iTerm2 tab there), or empty (view only).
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
    /// Seconds since 1970 of its last sign of life; 0: not known.
    pub since: f64,
    /// The ids of its questions and permissions that wait, oldest first.
    pub asks: Vec<String>,
    /// Its last report to the home session, and the last request it was handed
    /// (`SessionReport`); empty when none is kept.
    #[uniffi(default)]
    pub report: SessionReport,
}

/// What a session last reported to the home session, and the request it was last handed
/// (`relay_core::reports`), as the Attention screens show it.
#[derive(uniffi::Record, Clone, Debug, Default, PartialEq)]
pub struct SessionReport {
    /// Its first line; empty: no report is kept.
    #[uniffi(default)]
    pub line: String,
    /// When it came, seconds since 1970; 0: none.
    #[uniffi(default)]
    pub at: f64,
    /// "done", "blocked", "needs a decision", "working"; empty: it does not say.
    #[uniffi(default)]
    pub state: String,
    /// The whole of it.
    #[uniffi(default)]
    pub text: String,
    /// The last request the home session handed the session, in one short line.
    #[uniffi(default)]
    pub request: String,
}

/// What is kept of the session `id` (from `relay_core::reports::all`), as it is shown.
pub fn session_report(kept: &[relay_core::reports::Kept], id: &str) -> SessionReport {
    use relay_core::reports;
    let Some(kept) = kept.iter().find(|k| k.session == id) else { return SessionReport::default() };
    let mut shown = SessionReport { request: kept.request.as_ref().map(|r| reports::first_line(&r.text, 140)).unwrap_or_default(), ..Default::default() };
    if let Some(report) = kept.last() {
        shown.line = reports::first_line(&report.text, 140);
        shown.at = report.at;
        shown.state = report.state.clone();
        shown.text = report.text.clone();
    }
    shown
}

/// One thing said in a session.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SessionLine {
    pub from_user: bool,
    pub text: String,
    /// "2026-12-03T10:15:00.000Z", or empty.
    pub at: String,
    /// The lenses that rewrote the user's words ("English · Software engineer"); empty: none.
    pub lenses: String,
}

pub fn session_item(session: relay_core::sessions::Session, key: &str, asks: &[relay_core::asks::Ask]) -> SessionItem {
    let note = if key.is_empty() { relay_core::sessions::why_not(&session, asks).unwrap_or_default() } else { relay_core::sessions::why_not(&session, &[]).unwrap_or_default() };
    // Process numbers of another computer mean nothing here.
    let pid = if key.is_empty() && session.info.computer.is_empty() { session.pid } else { 0 };
    let waiting: Vec<String> = asks.iter().filter(|a| relay_core::asks::belongs_to(a, &session.id, pid)).map(|a| a.id.clone()).collect();
    let via = if !session.info.computer.is_empty() { if session.channel { "remote" } else if session.takes { "remote-typed" } else { "" } } else if session.channel { "channel" } else if session.place == "iterm" { "iterm" }
        else if session.place == relay_core::terminal::PLACE { "droid" } else { "" };
    let mut shown = session.info.clone();
    shown.computer = String::new();
    SessionItem {
        title: if session.info.title.is_empty() { session.info.folder() } else { session.info.title.clone() },
        line: shown.line(), computer: session.info.computer, computer_key: key.to_string(),
        via: via.to_string(),
        since: session.updated, asks: waiting,
        id: session.id, status: session.status, agents: session.agents, place: session.place, can_send: note.is_empty(), note, transcript: session.transcript,
        home: false, report: SessionReport::default(),
    }
}

/// Take the names a Claude Code session (or the terminal it runs in) left in this program's
/// environment out of it, so that nothing it starts — iTerm2 above all, and with it every
/// tab opened by hand — takes itself for a part of that session. Answers the names taken
/// out. The very first thing the app does, before it has other threads.
#[uniffi::export]
pub fn scrub_session_environment() -> Vec<String> { relay_core::starting::scrub_own_environment() }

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
    let kept = relay_core::reports::all(&home);
    let mut items: Vec<SessionItem> = sessions.into_iter().map(|s| {
        let is_home = home_id.as_deref() == Some(s.id.as_str());
        let mut item = session_item(s, "", &asks);
        item.report = session_report(&kept, &item.id);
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
    // Their questions wait in this Mac's asks folder too: which session each is of is known
    // by the session's record.
    let asks = relay_core::asks::pending(&home.join("asks"));
    let kept = relay_core::reports::all(&home);
    relay_core::sessions::remote(&home, now).into_iter()
        .flat_map(|(key, report)| { let asks = asks.clone(); report.sessions.into_iter().map(move |s| session_item(s, &key, &asks)) })
        .map(|mut item| { item.report = session_report(&kept, &item.id); item }).collect()
}

// ---- the Attention screen ----

/// Where a session stands: one of three, always.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttentionState {
    /// A question, approval or permission of it waits.
    NeedsYou,
    /// Claude works there, or a subagent of it still runs.
    Working,
    /// Finished: nothing runs, nothing waits.
    Done,
}

impl From<relay_core::attention::State> for AttentionState {
    fn from(s: relay_core::attention::State) -> Self {
        match s { relay_core::attention::State::NeedsYou => Self::NeedsYou, relay_core::attention::State::Working => Self::Working, relay_core::attention::State::Done => Self::Done }
    }
}

impl From<AttentionState> for relay_core::attention::State {
    fn from(s: AttentionState) -> Self {
        match s { AttentionState::NeedsYou => Self::NeedsYou, AttentionState::Working => Self::Working, AttentionState::Done => Self::Done }
    }
}

/// One session as each app holds it, for the Attention screen.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AttentionSession {
    pub id: String,
    /// The computer it runs on, by its key; empty for the Mac that lists it.
    pub computer_key: String,
    pub title: String,
    pub line: String,
    pub status: String,
    pub agents: u32,
    /// Seconds since 1970 of its last change; 0: not known.
    pub since: f64,
    pub home: bool,
    /// Something of it waits, as far as is known.
    pub waiting: bool,
    /// The ids of its asks that wait, oldest first.
    pub asks: Vec<String>,
    /// Its last report and request; empty: none known (an older Mac tells a phone none).
    #[uniffi(default)]
    pub report: SessionReport,
}

/// One row of the Attention screen: a session, or a question no listed session owns.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AttentionRow {
    /// "COMPUTER/ID" of its session; "ask/ID" for a question of no listed session.
    pub key: String,
    /// The session's id; empty for a question of no listed session.
    pub session: String,
    pub computer_key: String,
    pub title: String,
    pub line: String,
    pub state: AttentionState,
    /// "Needs you", "Working · 2 agents", "Done · 4 min ago".
    pub words: String,
    /// What waits, in one line ("Bash: make deploy", the question); empty when nothing does
    /// or it is not known here.
    pub what: String,
    /// The ask a tap opens; empty: a tap opens the session's conversation.
    pub ask: String,
    pub home: bool,
    /// Its last report and request, as they came.
    #[uniffi(default)]
    pub report: SessionReport,
    /// The line under the row: "Report 12 min ago · blocked: Needs the staging password";
    /// empty: no report is kept.
    #[uniffi(default)]
    pub report_words: String,
}

/// Every session in its state, needs you first, then working, then done; the home session
/// first in its group. `asks`: the questions and permissions this app holds, oldest first;
/// one that no session claims is a row of its own, so that nothing waits unseen.
#[uniffi::export]
pub fn attention_rows(sessions: Vec<AttentionSession>, asks: Vec<AskItem>, now: f64) -> Vec<AttentionRow> {
    use relay_core::attention::{self, Entry};
    let order_of: Vec<String> = asks.iter().map(|a| a.id.clone()).collect();
    let claimed: std::collections::HashSet<&str> = sessions.iter().flat_map(|s| s.asks.iter().map(String::as_str)).collect();
    let what_of = |item: &AskItem| attention::summary(item.kind == AskKind::Question, item.questions.first().map(|q| q.question.as_str()), &item.tool, &item.detail);
    let mut rows: Vec<(Entry, AttentionRow)> = sessions.iter().map(|s| {
        let entry = Entry { id: s.id.clone(), status: s.status.clone(), agents: s.agents, since: s.since, home: s.home, waiting: s.waiting, asks: s.asks.clone() };
        let state = entry.state();
        // The oldest of its asks this app holds; the others are said as a count.
        let held: Vec<&AskItem> = s.asks.iter().filter_map(|id| asks.iter().find(|a| &a.id == id)).collect();
        let what = match held.as_slice() {
            [] => String::new(),
            [one] => what_of(one),
            [first, more @ ..] => format!("{} · {} more", what_of(first), more.len()),
        };
        let row = AttentionRow {
            key: format!("{}/{}", s.computer_key, s.id), session: s.id.clone(), computer_key: s.computer_key.clone(),
            title: s.title.clone(), line: s.line.clone(), state: state.into(),
            words: attention::words(state, s.agents, s.since, now), what,
            ask: held.first().map(|a| a.id.clone()).unwrap_or_default(), home: s.home,
            report_words: words_of_report(&s.report, now), report: s.report.clone(),
        };
        (entry, row)
    }).collect();
    for item in asks.iter().filter(|a| !claimed.contains(a.id.as_str())) {
        let entry = Entry { id: item.id.clone(), waiting: true, asks: vec![item.id.clone()], ..Default::default() };
        let title = if !item.session.title.is_empty() { item.session.title.clone() } else if !item.place.is_empty() { item.place.clone() } else { "A session".into() };
        rows.push((entry, AttentionRow {
            key: format!("ask/{}", item.id), session: String::new(), computer_key: String::new(), title, line: item.session.line.clone(),
            state: AttentionState::NeedsYou, words: attention::heading(attention::State::NeedsYou).into(), what: what_of(item), ask: item.id.clone(), home: false,
            report: SessionReport::default(), report_words: String::new(),
        }));
    }
    let entries: Vec<Entry> = rows.iter().map(|(e, _)| e.clone()).collect();
    attention::order(&entries, &order_of).into_iter().map(|i| rows[i].1.clone()).collect()
}

/// The line a row shows of a session's last report: "Report 12 min ago · blocked: Needs the
/// staging password"; empty when none is kept.
#[uniffi::export]
pub fn report_words(report: SessionReport, now: f64) -> String { words_of_report(&report, now) }

fn words_of_report(report: &SessionReport, now: f64) -> String {
    if report.line.is_empty() && report.at <= 0.0 { return String::new() }
    let when = relay_core::attention::ago(report.at, now).map(|ago| format!(" {ago}")).unwrap_or_default();
    let state = if report.state.is_empty() { String::new() } else { format!(" · {}", report.state) };
    format!("Report{when}{state}: {}", report.line)
}

/// How many rows need the user: what the menu and the phone's home screen count.
#[uniffi::export]
pub fn attention_needs_count(rows: Vec<AttentionRow>) -> u32 { rows.iter().filter(|r| r.state == AttentionState::NeedsYou).count() as u32 }

/// The state of a session from what each app knows of it.
#[uniffi::export]
pub fn attention_state(status: String, waiting: bool, agents: u32) -> AttentionState { relay_core::attention::state(&status, waiting, agents).into() }

/// What a session's row says of its state: "Working · 2 agents", "Done · 4 min ago".
#[uniffi::export]
pub fn attention_words(state: AttentionState, agents: u32, since: f64, now: f64) -> String { relay_core::attention::words(state.into(), agents, since, now) }

/// The heading of a group: "Needs you", "Working", "Done".
#[uniffi::export]
pub fn attention_heading(state: AttentionState) -> String { relay_core::attention::heading(state.into()).to_string() }

/// What an ask waits for, in one line: its question, or "Bash: make deploy".
#[uniffi::export]
pub fn attention_what(ask: AskItem) -> String {
    relay_core::attention::summary(ask.kind == AskKind::Question, ask.questions.first().map(|q| q.question.as_str()), &ask.tool, &ask.detail)
}

/// The last `count` things said in a session, oldest first.
#[uniffi::export]
pub fn session_lines(session: SessionItem, count: u32) -> Vec<SessionLine> {
    let lines = if session.computer_key.is_empty() { relay_core::sessions::recent(&session.transcript, count as usize) }
                else { relay_core::sessions::remote_lines(&remote_home(), &session.computer_key, &session.id) };
    let skip = lines.len().saturating_sub(count as usize);
    lines.into_iter().skip(skip).map(|l| SessionLine { from_user: l.user, text: l.text, at: l.at, lenses: l.lenses }).collect()
}

// ---- lenses: what is written for the home session, rewritten before it is sent ----

/// One lens, as the apps list it.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LensItem {
    /// Kept and sent between the phone and the Mac.
    pub id: String,
    pub label: String,
}

/// Every lens, as the apps offer them: the feature's name, "off", and each row's choices.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LensCatalog {
    /// What the feature is called ("Lenses").
    pub name: String,
    /// The id of "Off" in either row.
    pub off: String,
    pub languages: Vec<LensItem>,
    pub experts: Vec<LensItem>,
}

#[uniffi::export]
pub fn lens_catalog() -> LensCatalog {
    let items = |all: &[relay_core::lenses::Lens]| all.iter().map(|l| LensItem { id: l.id.into(), label: l.label.into() }).collect();
    LensCatalog { name: relay_core::lenses::NAME.into(), off: relay_core::lenses::OFF.into(),
                  languages: items(&relay_core::lenses::LANGUAGES), experts: items(&relay_core::lenses::EXPERTS) }
}

/// The lenses that are on, as a tag ("English · Software engineer"); empty when none is.
#[uniffi::export]
pub fn lens_tag(language: String, expert: String) -> String { relay_core::lenses::tag(&language, &expert) }

/// `text` with the note of the lenses that rewrote it after it, as it goes to a session.
#[uniffi::export]
pub fn lens_marked(text: String, language: String, expert: String) -> String { relay_core::lenses::marked(&text, &language, &expert) }

/// What came of rewriting with lenses: the text after the language lens (empty without one)
/// and the text to send; or why nothing came of it (`error`), and how long it took.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LensRewritten {
    pub language: String,
    pub last: String,
    pub error: String,
    pub seconds: f64,
}

/// Rewrite `text` with these lenses, on this Mac (a short call to Claude of its own). Not for
/// the main thread: it takes a few seconds, a minute at most.
#[uniffi::export]
pub fn lens_rewrite(text: String, language: String, expert: String) -> LensRewritten {
    let began = std::time::Instant::now();
    let outcome = relay_core::lenses::rewrite(&remote_home(), &text, &language, &expert);
    let seconds = began.elapsed().as_secs_f64();
    eprintln!("LENSES: rewrote a message in {seconds:.1} s{}", outcome.as_ref().err().map(|e| format!(", or could not: {e}")).unwrap_or_default());
    match outcome {
        Ok(done) => LensRewritten { language: done.language, last: done.last, error: String::new(), seconds },
        Err(error) => LensRewritten { language: String::new(), last: String::new(), error, seconds },
    }
}

/// The lenses chosen on this Mac, and whether their result is shown before it is sent.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LensChoice {
    pub language: String,
    pub expert: String,
    pub check: bool,
}

#[uniffi::export]
pub fn lens_choice() -> LensChoice {
    let settings = relay_core::settings::Settings::new(remote_home().join("config"));
    let known = |id: String, ok: fn(&str) -> bool| if ok(&id) { id } else { relay_core::lenses::OFF.to_string() };
    LensChoice {
        language: known(settings.get_or(relay_core::lenses::LANGUAGE_KEY, relay_core::lenses::OFF), |id| relay_core::lenses::language(id).is_some()),
        expert: known(settings.get_or(relay_core::lenses::EXPERT_KEY, relay_core::lenses::OFF), |id| relay_core::lenses::expert(id).is_some()),
        check: settings.get_or(relay_core::lenses::CHECK_KEY, "on") != "off",
    }
}

/// Keep the lenses chosen on this Mac until they are changed. False: they could not be kept.
#[uniffi::export]
pub fn lens_choose(choice: LensChoice) -> bool {
    let settings = relay_core::settings::Settings::new(remote_home().join("config"));
    settings.set(relay_core::lenses::LANGUAGE_KEY, &choice.language).is_ok()
        && settings.set(relay_core::lenses::EXPERT_KEY, &choice.expert).is_ok()
        && settings.set(relay_core::lenses::CHECK_KEY, if choice.check { "on" } else { "off" }).is_ok()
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

/// Send a message written in the home session's conversation for another session (`target`,
/// on the computer `target_key`; empty: this Mac): the home session (`home`, its id) gets it,
/// wrapped so that it passes it on word for word (`relay_core::home::relay_request`).
/// Answers "" when it went, else what stood in the way. Not for the main thread.
#[uniffi::export]
pub fn session_send_via_home(home: String, target: String, target_key: String, text: String) -> String {
    let data = remote_home();
    let local = relay_core::sessions::local(&user_home(), &data.join("asks"), relay_core::sessions::ps_procs);
    let settings = relay_core::settings::Settings::new(data.join("config"));
    let house = relay_core::home::running_id(&settings, &data, &local);
    if house.as_deref() != Some(home.as_str()) { return "The home session is not running.".into() }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let mut all: Vec<relay_core::sessions::Session> = if target_key.is_empty() { local.clone() } else { vec![] };
    all.extend(relay_core::sessions::remote(&data, now).into_iter().filter(|(key, _)| *key == target_key).flat_map(|(_, report)| report.sessions));
    match relay_core::home::relay_for(&all, &target, house.as_deref(), &text) {
        Ok(message) => relay_core::sessions::send(&local, &data.join("asks"), &home, &message).err().unwrap_or_default(),
        Err(why) => why,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, status: &str, agents: u32, since: f64, asks: &[&str]) -> AttentionSession {
        AttentionSession { id: id.into(), computer_key: String::new(), title: id.into(), line: String::new(), status: status.into(), agents, since,
                           home: false, waiting: false, asks: asks.iter().map(|a| a.to_string()).collect(), report: SessionReport::default() }
    }

    fn ask(id: &str, kind: AskKind, question: &str, tool: &str, detail: &str, title: &str) -> AskItem {
        AskItem { id: id.into(), kind, pid: 1, place: "render".into(),
                  questions: if question.is_empty() { vec![] } else { vec![AskQuestion { question: question.into(), header: String::new(), options: vec![], multi: false }] },
                  tool: tool.into(), detail: detail.into(), session: SessionLabel { title: title.into(), cwd: String::new(), line: String::new(), branch: String::new() }, remote: true }
    }

    #[test]
    fn the_attention_screen_groups_every_session_and_shows_what_waits() {
        let mut home = session("home", "idle", 0, 10.0, &[]);
        home.home = true;
        // An older Mac told the phone only that it waits, not on what.
        let mut told_waiting = session("old-mac", "busy", 0, 20.0, &[]);
        told_waiting.waiting = true;
        let sessions = vec![
            session("done", "idle", 0, 1000.0 - 240.0, &[]),
            session("agents", "idle", 2, 900.0, &[]),
            session("asks", "busy", 0, 50.0, &["q-1", "q-3"]),
            home, told_waiting,
            session("odd", "compacting", 0, 0.0, &[]),
        ];
        let asks = vec![ask("q-1", AskKind::Question, "Ship it?", "", "", "asks"), ask("q-2", AskKind::Permission, "", "Bash", "make deploy", "Render farm"),
                        ask("q-3", AskKind::Permission, "", "Edit", "farm.py", "asks")];
        let rows = attention_rows(sessions, asks, 1000.0);
        let seen: Vec<(&str, AttentionState, &str, &str, &str)> = rows.iter().map(|r| (r.key.as_str(), r.state, r.words.as_str(), r.what.as_str(), r.ask.as_str())).collect();
        assert_eq!(seen, vec![
            ("/asks", AttentionState::NeedsYou, "Needs you", "Ship it? · 1 more", "q-1"),
            // A question no listed session owns is not lost: it is a row of its own.
            ("ask/q-2", AttentionState::NeedsYou, "Needs you", "Bash: make deploy", "q-2"),
            ("/old-mac", AttentionState::NeedsYou, "Needs you", "", ""),
            ("/agents", AttentionState::Working, "Working · 2 agents", "", ""),
            ("/home", AttentionState::Done, "Done · 16 min ago", "", ""),
            ("/done", AttentionState::Done, "Done · 4 min ago", "", ""),
            ("/odd", AttentionState::Done, "Done", "", ""),
        ]);
        assert_eq!(rows[1].title, "Render farm");
        assert!(rows.iter().all(|r| r.report_words.is_empty()), "no report kept: no line");
        assert_eq!(attention_needs_count(rows), 3);
    }

    #[test]
    fn a_row_says_its_last_report_in_one_line_with_its_age_and_state() {
        use relay_core::reports::{Kept, Said};
        let kept = vec![Kept { session: "shop".into(), request: Some(Said { at: 100.0, state: String::new(), text: "Fix the login redirect".into() }),
                               reports: vec![Said { at: 280.0, state: "blocked".into(), text: "**Report:** Needs the staging password\nState: blocked".into() }], ..Default::default() }];
        let report = session_report(&kept, "shop");
        assert_eq!((report.line.as_str(), report.state.as_str(), report.request.as_str()), ("Needs the staging password", "blocked", "Fix the login redirect"));
        assert!(report.text.starts_with("**Report:**"));
        assert_eq!(session_report(&kept, "other"), SessionReport::default());
        let mut shop = session("shop", "idle", 0, 900.0, &[]);
        shop.report = report.clone();
        let rows = attention_rows(vec![shop], vec![], 1000.0);
        assert_eq!(rows[0].report_words, "Report 12 min ago · blocked: Needs the staging password");
        assert_eq!(rows[0].report, report);
        // A report that does not say its state, and one whose time is not known.
        assert_eq!(report_words(SessionReport { line: "Tests pass".into(), at: 995.0, ..Default::default() }, 1000.0), "Report just now: Tests pass");
        assert_eq!(report_words(SessionReport { line: "Tests pass".into(), ..Default::default() }, 1000.0), "Report: Tests pass");
        assert_eq!(report_words(SessionReport { request: "Fix it".into(), ..Default::default() }, 1000.0), "");
    }
}

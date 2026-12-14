//! The home session, for the app: kept running while it is switched on (`relay_core::home`),
//! what Settings shows and changes of it, and what is said at the Mac after the wake word,
//! which goes to it.

use phone_kit::DeviceHanded;
use relay_kit::{remote_home, user_home};

/// Start keeping the home session running: a thread that looks every few seconds and does
/// nothing while the setting is off. Once per app; asking again changes nothing.
#[uniffi::export]
pub fn home_keep() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        // A reminder that rang is also a notification on the phones whose app is not in
        // front, when notifications are set up; Apple is asked beside the keeper.
        relay_core::reminders::on_ring(|data, one| {
            let (data, one) = (data.to_path_buf(), one.clone());
            std::thread::spawn(move || {
                let sessions = relay_core::sessions::local(&user_home(), &data.join("asks"), relay_core::sessions::ps_procs);
                let home_id = phone_link::devices::home_session(&data, &sessions).map(|(id, _)| id).unwrap_or_default();
                let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
                let event = if one.alarm { "alarm" } else { "reminder" };
                for line in phone_push::reminder(&data, event, &one.ring_text(&relay_core::reminders::System), &home_id, at) { eprintln!("{line}") }
            });
        });
        std::thread::spawn(|| relay_core::home::keep(&remote_home(), &user_home(), &|| false));
    });
}

/// What Settings shows of the home session.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct HomeSettings {
    pub on: bool,
    /// As the user gave it; empty: none.
    pub name: String,
    /// What it is shown as: its name, or "Home".
    pub label: String,
    pub folder: String,
    /// How it stands now, in a sentence.
    pub status: String,
}

#[uniffi::export]
pub fn home_settings() -> HomeSettings {
    let data = remote_home();
    let home = relay_core::home::Home::read(&relay_core::settings::Settings::new(data.join("config")), &data);
    HomeSettings { on: home.on, label: home.label(), name: home.name, folder: home.folder.to_string_lossy().into_owned(), status: relay_core::home::status() }
}

/// Name it; the name becomes the first wake word. Answers the wake words now ("" when it
/// could not be saved).
#[uniffi::export]
pub fn home_set_name(name: String) -> String {
    relay_core::home::set_name(&relay_core::settings::Settings::new(remote_home().join("config")), &name).unwrap_or_default()
}

/// Move it to another folder ("": the default one). The session in the old folder is ended
/// when it is idle; the folder itself is left as it is. Answers "" or why not.
#[uniffi::export]
pub fn home_set_folder(folder: String) -> String {
    relay_core::home::set_folder(&relay_core::settings::Settings::new(remote_home().join("config")), &folder).err().unwrap_or_default()
}

/// Start it fresh: its Claude ends now and starts again in a new conversation (the one
/// before is not taken up again; its record stays). Answers "" or why not.
#[uniffi::export]
pub fn home_start_fresh() -> String {
    relay_core::home::start_fresh(&remote_home()).err().unwrap_or_default()
}

/// What was said at the Mac after the wake word: for the home session, at once when it can
/// take it, else once it can. Not for the main thread.
#[uniffi::export]
pub fn home_said(text: String) -> DeviceHanded {
    let data = remote_home();
    let sessions = relay_core::sessions::local(&user_home(), &data.join("asks"), relay_core::sessions::ps_procs);
    let label = relay_core::home::Home::read(&relay_core::settings::Settings::new(data.join("config")), &data).label();
    match relay_core::home::hand(&data, &sessions, &relay_core::home::said_at_the_mac(&text)) {
        Ok(handed) => DeviceHanded { session: label, problem: String::new(), waits: handed == relay_core::home::Handed::Waits },
        Err(problem) => DeviceHanded { session: String::new(), problem, waits: false },
    }
}

// ---- its terminal, in the Sessions window ----

/// What the home session's terminal wrote since the view last read (see `home_terminal_read`).
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct HomeTerminalChunk {
    pub data: Vec<u8>,
    /// Where to read from next time, with `generation`.
    pub next: u64,
    pub generation: u32,
    /// The view starts over: its screen is cleared before `data` is shown.
    pub reset: bool,
    /// Its Claude runs now.
    pub running: bool,
    /// The terminal's size now: the fewest columns and rows of the views open (this one and
    /// the phones'). The view shows the terminal at this size, whatever room it has.
    pub cols: u16,
    pub rows: u16,
}

/// What the home session's terminal wrote from `next` of the start `generation` on (a
/// generation of another start: all that is kept, with `reset`), at most `most` bytes.
#[uniffi::export]
pub fn home_terminal_read(generation: u32, next: u64, most: u32) -> HomeTerminalChunk {
    let chunk = relay_core::terminal::read(generation, next, most as usize);
    HomeTerminalChunk { data: chunk.data, next: chunk.next, generation: chunk.generation, reset: chunk.reset, running: chunk.running, cols: chunk.cols, rows: chunk.rows }
}

/// Keys typed in the Mac's view, as the terminal sends them. False: it does not run.
#[uniffi::export]
pub fn home_terminal_write(data: Vec<u8>) -> bool { relay_core::terminal::write(&data) }

/// The Mac's view is open, with room for this size (again whenever it changes).
#[uniffi::export]
pub fn home_terminal_view(cols: u16, rows: u16) { relay_core::terminal::view(relay_core::terminal::MAC, cols, rows) }

/// The Mac's view closed: the terminal takes the phones' size, when one looks.
#[uniffi::export]
pub fn home_terminal_unview() { relay_core::terminal::unview(relay_core::terminal::MAC) }

// ---- its reminders, at the notch ----

/// A reminder or alarm of the home session that rings now (`relay_core::reminders`).
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct RingingReminder {
    pub id: String,
    pub text: String,
    /// An alarm: shown until Done or Snooze, with a sound now and again; a reminder passes.
    pub alarm: bool,
    /// When it rang, seconds since 1970.
    pub rang: f64,
    /// "missed at today 09:00" when it rang late (the Mac slept, the app was closed); empty: on time.
    pub missed: String,
}

/// Those ringing now, the newest first. Reads one small file: fine a few times a second.
#[uniffi::export]
pub fn reminders_ringing() -> Vec<RingingReminder> {
    use relay_core::reminders as r;
    r::ringing(&r::folder(&remote_home())).into_iter().map(|one| RingingReminder {
        missed: if one.missed() { format!("missed at {}", r::when_words(one.due, one.rang, &r::System)) } else { String::new() },
        id: one.id, text: one.text, alarm: one.alarm, rang: one.rang,
    }).collect()
}

/// Done on one that rings: it stops, here and on the phones. Answers "" or why not.
#[uniffi::export]
pub fn reminder_done(id: String) -> String {
    use relay_core::reminders as r;
    r::done(&r::folder(&remote_home()), &id).err().unwrap_or_default()
}

/// Snooze it for `minutes` (0: ten): it rings again then. Answers "" or why not.
#[uniffi::export]
pub fn reminder_snooze(id: String, minutes: u32) -> String {
    use relay_core::reminders as r;
    let seconds = if minutes == 0 { r::SNOOZE } else { minutes as f64 * 60.0 };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    r::snooze(&r::folder(&remote_home()), &id, seconds, now).err().unwrap_or_default()
}

/// The next reminder, in a line for Settings ("Stretch · today 17:30"); empty: none is set.
#[uniffi::export]
pub fn reminders_next() -> String {
    use relay_core::reminders as r;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let all = r::all(&r::folder(&remote_home()));
    r::next_up(&all).and_then(|one| one.next().map(|at| format!("{} · {}", one.text, r::when_words(at, now, &r::System)))).unwrap_or_default()
}

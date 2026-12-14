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

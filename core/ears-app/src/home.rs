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

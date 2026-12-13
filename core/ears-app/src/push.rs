//! Notifications on the phones, for the app: the Mac's notices joined to Apple's push
//! service (`phone-push`), and what Settings shows and changes of it.

use relay_kit::{remote_home, SessionLabel};

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// What Settings shows of the notifications on phones.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct PushSettings {
    /// The name of the key file chosen; empty while there is none.
    pub key_name: String,
    pub key_id: String,
    pub team_id: String,
    /// "auto", "sandbox" or "production".
    pub environment: String,
    /// What became of the last notification, or why none can go.
    pub status: String,
    /// When that was, seconds since 1970; 0: never.
    pub status_at: f64,
}

#[uniffi::export]
pub fn push_settings() -> PushSettings {
    let home = remote_home();
    let config = phone_push::Config::read(&home);
    let status = phone_push::status(&home);
    PushSettings { key_name: phone_push::key_name(&home).unwrap_or_default(), key_id: config.key_id, team_id: config.team_id,
                   environment: config.environment, status: status.text, status_at: status.at }
}

/// Take the .p8 key the user chose. Answers "" or what is wrong with it.
#[uniffi::export]
pub fn push_import_key(path: String) -> String {
    match phone_push::import_key(&remote_home(), std::path::Path::new(&path)) { Ok(()) => String::new(), Err(why) => why }
}

/// "Send a test notification". Answers what became of it. Not for the main thread.
#[uniffi::export]
pub fn push_test() -> String {
    let (said, lines) = phone_push::test(&remote_home(), now());
    for line in lines { eprintln!("{line}") }
    said
}

/// One of the Mac's notices: the phones that are not showing it themselves get a
/// notification. Returns at once; Apple is asked meanwhile.
#[uniffi::export]
pub fn devices_push(event: String, session: SessionLabel) {
    if phone_push::headline(&event).is_none() { return }
    let info = relay_core::session::SessionInfo { title: session.title, cwd: session.cwd, branch: session.branch, ..Default::default() };
    std::thread::spawn(move || {
        for line in phone_push::notice(&remote_home(), &event, &info, now()) { eprintln!("{line}") }
    });
}

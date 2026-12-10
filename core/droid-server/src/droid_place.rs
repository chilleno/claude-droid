//! The droid as one place a notice goes: through the droid server on this computer.

use droid_core::service::ask_running_server;
use relay_core::hooks::reached_a_droid;
use relay_core::notices::{Notice, NoticePlace};
use relay_core::session::SessionInfo;

pub fn port() -> u16 { std::env::var("DROID_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8377) }

/// Whether a droid server answers on this computer.
pub fn server_up() -> bool { ask_running_server(port(), "/status").is_some_and(|a| a.contains(r#""ok":true"#)) }

/// A droid, through the droid server on this computer: one place a notice goes.
pub struct DroidPlace {
    pub port: u16,
    /// What the server answered to the last event.
    pub answer: std::cell::RefCell<Option<String>>,
}

impl NoticePlace for DroidPlace {
    fn tell(&self, notice: &Notice, _: &SessionInfo, _: &dyn Fn() -> bool) {
        match notice {
            Notice::Event(event) => *self.answer.borrow_mut() = ask_running_server(self.port, &format!("/notify?event={event}")),
            Notice::Working { ttl, force } => {
                ask_running_server(self.port, &format!("/working?on=1&ttl={ttl}{}", if *force { "&force=1" } else { "" }));
            }
        }
    }
    fn heard(&self, notice: &Notice) -> bool {
        match notice {
            Notice::Event(_) => reached_a_droid(self.answer.borrow().as_deref()),
            // The answer to "working" does not say whether a droid is there; the status does.
            Notice::Working { .. } => reached_a_droid(ask_running_server(self.port, "/status").as_deref()),
        }
    }
}


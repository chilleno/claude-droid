//! An answer owed to a phone: a phone that wrote or spoke to a session waits for that
//! session's answer, which the Mac sends there once the session's turn is over (shown
//! whole, its beginning said aloud). Kept here, in the phone's folder on this Mac
//! (`devices/KEY` of the data folder), so that what is not the phones' link can also owe one:
//! the home session's answer to a report from a session the phone had asked for something.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn file(data: &Path, key: &str) -> PathBuf { data.join("devices").join(key).join("answer.want") }

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// What a phone waits for: the answer of `session` to what begins with `text`, asked at `at`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Awaited { pub session: String, pub text: String, pub at: f64 }

/// A phone asked a session something: its answer is owed there. One at a time per phone;
/// a new question replaces the one before.
pub fn expect_answer(data: &Path, key: &str, session: &str, text: &str) {
    let awaited = Awaited { session: session.into(), text: text.trim().chars().take(80).collect(), at: now() };
    if let Ok(bytes) = serde_json::to_vec(&awaited) { let _ = std::fs::write(file(data, key), bytes); }
}

pub fn awaited(data: &Path, key: &str) -> Option<Awaited> {
    std::fs::read(file(data, key)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

pub fn answer_done(data: &Path, key: &str) { let _ = std::fs::remove_file(file(data, key)); }

/// The phones (their keys) that wait for an answer of `session` now.
pub fn waiting_for(data: &Path, session: &str) -> Vec<String> {
    let mut keys: Vec<String> = std::fs::read_dir(data.join("devices")).into_iter().flatten().flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|key| awaited(data, key).is_some_and(|a| a.session == session))
        .collect();
    keys.sort();
    keys
}

//! The asking computer's side, used by the hook program: hand a receiver a question and
//! wait for the answer, send it a notice, tell it of the sessions here.
//!
//! Whatever goes wrong — the receiver asleep, unreachable, switched off, gone mid-question —
//! ends in `Fallback`: the hook then prints nothing, and Claude Code asks in its own window
//! as it always did. Nothing waits long on a receiver that does not answer.

use crate::wire::Message;
use pair_net::caller::open;
use pair_net::keys::Peer;
use relay_core::asks::{Ask, Reply};
use relay_core::hooks::MacQueued;
use relay_core::sessions;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

pub enum Outcome {
    Reply(Reply),
    /// The terminal asks, and why.
    Fallback(String),
}

/// Hand a question to the receiver and wait for the answer. It must be on the screen within
/// `show_within` (`on_seen` is called then); after that there is no time limit, but the
/// receiver is asked every ten seconds whether it is still there. `still_wanted` is asked
/// every second: when the question is over here (answered in the terminal, the session
/// gone), the receiver is told to take it away.
pub fn ask(home: &Path, peer: &Peer, my_name: &str, ask: &Ask, show_within: Duration,
           mut on_seen: impl FnMut(), still_wanted: impl Fn() -> bool) -> Outcome {
    let began = Instant::now();
    let mut channel = match open(home, peer, my_name, Duration::from_millis(800)) {
        Ok(channel) => channel,
        Err(e) => return Outcome::Fallback(format!("{} could not be reached ({e})", peer.name)),
    };
    if let Err(e) = channel.send(&Message::Ask { ask: ask.clone() }) { return Outcome::Fallback(format!("sending failed ({e})")) }
    let mut seen = false;
    let mut pinged: Option<Instant> = None;
    let mut quiet_since = Instant::now();
    loop {
        if !still_wanted() {
            let _ = channel.send(&Message::Cancel { id: ask.id.clone() });
            return Outcome::Fallback("the question was over on this computer".into());
        }
        let wait = if seen { Duration::from_secs(1) } else { show_within.saturating_sub(began.elapsed()).max(Duration::from_millis(50)) };
        let _ = channel.stream().set_read_timeout(Some(wait));
        match channel.recv::<Message>() {
            Ok(Message::Seen { .. }) => { seen = true; quiet_since = Instant::now(); on_seen() }
            Ok(Message::Reply { reply, .. }) => return Outcome::Reply(reply),
            Ok(Message::Refused { reason }) => return Outcome::Fallback(format!("{} said: {reason}", peer.name)),
            Ok(Message::Pong) => { pinged = None; quiet_since = Instant::now() }
            Ok(_) => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                if !seen { return Outcome::Fallback(format!("{} did not show it in time", peer.name)) }
                // Asked once already and no answer since: the receiver is gone.
                if pinged.is_some_and(|at| at.elapsed() > Duration::from_secs(9)) {
                    return Outcome::Fallback(format!("{} stopped answering", peer.name));
                }
                if pinged.is_none() && quiet_since.elapsed() >= Duration::from_secs(10) {
                    if channel.send(&Message::Ping).is_err() { return Outcome::Fallback(format!("{} went away", peer.name)) }
                    pinged = Some(Instant::now());
                }
            }
            Err(_) => return Outcome::Fallback(format!("{} went away", peer.name)),
        }
    }
}

/// Is the receiver there and does it still know this computer? Answers within about two seconds.
pub fn ping(home: &Path, peer: &Peer, my_name: &str) -> bool {
    let Ok(mut channel) = open(home, peer, my_name, Duration::from_millis(800)) else { return false };
    let _ = channel.stream().set_read_timeout(Some(Duration::from_secs(1)));
    channel.send(&Message::Ping).is_ok() && matches!(channel.recv::<Message>(), Ok(Message::Pong))
}

/// Send a notice; give up after about a second.
pub fn notice(home: &Path, peer: &Peer, my_name: &str, entry: &MacQueued) -> io::Result<()> {
    let mut channel = open(home, peer, my_name, Duration::from_millis(600))?;
    channel.send(&Message::React { entry: entry.clone() })
}

/// Tell the receiver which sessions run here. While its Sessions window is open (it says
/// so), what was last said in each follows, asked of `lines` one session at a time. Answers
/// whether the window is open; gives up after about a second on a receiver that is not there
/// (or is too old to know about sessions). Messages the user wrote there for sessions of
/// this computer come back on the same connection: each is given to `say` (session, text),
/// and what `say` answers is told to the receiver.
pub fn report(home: &Path, peer: &Peer, my_name: &str, sessions: &[sessions::Session],
              lines: impl Fn(&sessions::Session) -> Vec<sessions::Line>,
              say: impl Fn(&str, &str) -> Result<(), String>) -> io::Result<bool> {
    let mut channel = open(home, peer, my_name, Duration::from_millis(600))?;
    let told: Vec<_> = sessions.iter().take(sessions::MOST_SESSIONS).map(sessions::for_report).collect();
    channel.send(&Message::Sessions { sessions: told })?;
    let _ = channel.stream().set_read_timeout(Some(Duration::from_secs(2)));
    let (on, coming) = match channel.recv::<Message>()? { Message::Watching { on, say } => (on, say), _ => (false, 0) };
    for _ in 0..coming.min(sessions::MOST_SAYS as u32) {
        let Message::Say { id, session, text } = channel.recv::<Message>()? else { break };
        // A message whose answer got lost is handed over again: it is not said twice.
        let known = taken().lock().unwrap().contains(&id);
        let problem = if known { String::new() } else { say(&session, &text).err().unwrap_or_default() };
        if problem.is_empty() && !known {
            let mut taken = taken().lock().unwrap();
            taken.push(id.clone());
            if taken.len() > 64 { taken.remove(0); }
        }
        channel.send(&Message::Said { id, problem })?;
    }
    if on {
        for session in sessions.iter().take(sessions::MOST_SESSIONS) {
            // Well inside one frame, with room for the encryption around it.
            let lines = sessions::fitted(&lines(session), 48_000);
            channel.send(&Message::SessionLines { id: session.id.clone(), lines })?;
        }
    }
    Ok(on)
}

/// The messages this program already handed to a session.
fn taken() -> &'static std::sync::Mutex<Vec<String>> {
    static TAKEN: std::sync::OnceLock<std::sync::Mutex<Vec<String>>> = std::sync::OnceLock::new();
    TAKEN.get_or_init(Default::default)
}


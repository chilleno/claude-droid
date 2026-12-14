//! Droid Link's work on a computer running Claude: take what the hooks leave for "the app
//! on this computer" — questions in the asks folder, notices in the queue — hand it to the
//! paired Mac, and put the answers back where the hooks wait for them.
//!
//! It also tells the paired Mac which Claude Code sessions run here, for that Mac's Sessions
//! window: every twenty seconds, and — with what was last said in each — every four seconds
//! while that window is open. Only told; nothing is taken back.
//!
//! The hooks do not know whether Droid Ears or Droid Link took their question: the folder
//! and the files are the same. Whatever goes wrong on the way, the question is answered
//! "terminal" here, and Claude Code asks in its own window as always.

use crate::sender;
use pair_net::keys::Peers;
use relay_core::asks::{self, Reply};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What Droid Link shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// The Mac it sends to; none while not paired.
    pub receiver: Option<String>,
    /// Whether that Mac answered the last time it was asked; none before the first try.
    pub reachable: Option<bool>,
    /// The last thing that happened, in words.
    pub last: String,
}

pub struct Forwarder {
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
}

/// One line in `asks.log`, as the hooks write it: why a question left the other Mac.
fn note(home: &Path, line: &str) {
    use std::io::Write;
    if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(home.join("asks.log")) {
        let _ = writeln!(log, "{} {line}", now() as u64);
    }
}

fn alive(pid: u32) -> bool {
    #[cfg(unix)]
    { pid > 1 && unsafe { libc_kill(pid as i32, 0) } == 0 }
    #[cfg(not(unix))]
    { let _ = pid; true }
}

#[cfg(unix)]
extern "C" { #[link_name = "kill"] fn libc_kill(pid: i32, signal: i32) -> i32; }

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// Where the sessions running on this computer come from.
pub type Sessions = Arc<dyn Fn() -> Vec<relay_core::sessions::Session> + Send + Sync>;

impl Forwarder {
    /// Start forwarding. `name`: this computer's name for the receiver.
    pub fn start(home: &Path, name: &str) -> Forwarder {
        let user_home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
        Self::start_with(home, name, { let asks = home.join("asks"); Arc::new(move || relay_core::sessions::local(&user_home, &asks, relay_core::sessions::ps_procs)) })
    }

    /// The same, with the sessions to tell of given.
    pub fn start_with(home: &Path, name: &str, sessions: Sessions) -> Forwarder {
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(Status::default()));
        let (home, name) = (home.to_path_buf(), name.to_string());
        let (stopping, telling) = (stop.clone(), status.clone());
        std::thread::spawn(move || run(home, name, stopping, telling, sessions));
        Forwarder { stop, status }
    }

    pub fn stop(&self) { self.stop.store(true, Ordering::SeqCst) }
    pub fn status(&self) -> Status { self.status.lock().unwrap().clone() }
}

impl Drop for Forwarder {
    fn drop(&mut self) { self.stop() }
}

fn say(status: &Mutex<Status>, text: String) { status.lock().unwrap().last = text }

fn run(home: PathBuf, name: String, stop: Arc<AtomicBool>, status: Arc<Mutex<Status>>, sessions: Sessions) {
    // When the sessions are told next; a report under way is not started twice.
    let next_report = Arc::new(Mutex::new(Instant::now()));
    let reporting = Arc::new(AtomicBool::new(false));
    let dir = home.join("asks");
    let queue = home.join("mac-sounds.queue");
    let mut taken: HashSet<String> = HashSet::new();
    let mut last_ping = Instant::now() - Duration::from_secs(3600);
    let mut turn = 0u32;
    while !stop.load(Ordering::SeqCst) {
        let receiver = Peers::load(&home).receiver().cloned();
        status.lock().unwrap().receiver = receiver.as_ref().map(|p| p.name.clone());
        if let Some(peer) = receiver {
            // Is it there? Every half minute, so that the menu can say so.
            if last_ping.elapsed() > Duration::from_secs(30) {
                last_ping = Instant::now();
                let (home, name, peer, status) = (home.clone(), name.clone(), peer.clone(), status.clone());
                std::thread::spawn(move || {
                    let up = sender::ping(&home, &peer, &name);
                    status.lock().unwrap().reachable = Some(up);
                });
            }
            // The sessions running here: often while the Mac's Sessions window is open.
            if Instant::now() >= *next_report.lock().unwrap() && !reporting.swap(true, Ordering::SeqCst) {
                let (home, name, peer, sessions) = (home.clone(), name.clone(), peer.clone(), sessions.clone());
                let (next_report, reporting) = (next_report.clone(), reporting.clone());
                std::thread::spawn(move || {
                    let running = sessions();
                    let asks = home.join("asks");
                    let watched = sender::report(&home, &peer, &name, &running, |s| relay_core::sessions::recent(&s.transcript, 5),
                                                 |id, text| {
                        // The user of this computer can switch that off (Droid Link's window).
                        if relay_core::settings::Settings::new(home.join("config")).get_or("link_messages", "on") != "on" {
                            return Err(format!("Messages from the Mac are switched off in Droid Link on {name}."));
                        }
                        relay_core::sessions::deliver(&running, &asks, id, text)
                    }).unwrap_or(false);
                    *next_report.lock().unwrap() = Instant::now() + Duration::from_secs(if watched { 4 } else { 20 });
                    reporting.store(false, Ordering::SeqCst);
                });
            }
            // Questions: each on its own connection, held until it is answered.
            for ask in asks::pending(&dir) {
                if taken.contains(&ask.id) || asks::seen(&dir, &ask.id) { continue }
                taken.insert(ask.id.clone());
                let (dir, home, name, peer, status) = (dir.clone(), home.clone(), name.clone(), peer.clone(), status.clone());
                std::thread::spawn(move || {
                    let id = ask.id.clone();
                    let what = if ask.kind == asks::Kind::Permission { format!("permission for {}", ask.tool) } else { "question".into() };
                    say(&status, format!("Sent a {what} to {}", peer.name));
                    let outcome = sender::ask(&home, &peer, &name, &ask, Duration::from_millis(1800),
                                              || asks::mark_seen(&dir, &id),
                                              || asks::exists(&dir, &id) && alive(ask.pid));
                    match outcome {
                        sender::Outcome::Reply(reply) => {
                            let _ = asks::deliver(&dir, &id, &reply);
                            status.lock().unwrap().reachable = Some(true);
                            say(&status, format!("{} answered the {what}", peer.name));
                        }
                        sender::Outcome::Fallback(reason) => {
                            note(&home, &format!("{what}: taken from {} ({reason})", peer.name));
                            // The hook then lets the terminal ask, at once.
                            if asks::exists(&dir, &id) { let _ = asks::deliver(&dir, &id, &Reply::Terminal); }
                            say(&status, format!("The {what} went to the terminal: {reason}"));
                        }
                    }
                });
            }
            // Notices: passed on as they come; one that cannot be delivered is dropped.
            if let Ok(text) = std::fs::read_to_string(&queue) {
                let _ = std::fs::remove_file(&queue);
                for entry in relay_core::hooks::mac_queue_read(&text, now()) {
                    let (home, name, peer) = (home.clone(), name.clone(), peer.clone());
                    std::thread::spawn(move || { let _ = sender::notice(&home, &peer, &name, &entry); });
                }
            }
        } else {
            // Not paired: questions are left to the terminal at once, notices dropped.
            for ask in asks::pending(&dir) {
                if taken.insert(ask.id.clone()) { let _ = asks::deliver(&dir, &ask.id, &Reply::Terminal); }
            }
            let _ = std::fs::remove_file(&queue);
        }
        // Asks shown in the terminal too: answered or cancelled there, they go (a cancel runs
        // no hook). Then the Mac that shows them is told, as for any ask that went.
        turn += 1;
        if turn % 5 == 0 { for id in asks::sweep(&dir) { note(&home, &format!("question: settled in the terminal, taken from the Mac ({id})")) } }
        if taken.len() > 500 { taken.clear() }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use relay_core::asks::{Ask, Kind};
    use pair_net::keys::Identity;
    use crate::guest::Computers;
    use pair_net::receiver::Receiver;
    use std::thread::sleep;

    fn home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("relay-net-forwarder-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn question(id: &str) -> Ask {
        Ask { id: id.into(), kind: Kind::Permission, pid: std::process::id(), at: now(), place: "shop".into(), session: Default::default(),
              remote: false, questions: vec![], tool: "Bash".into(), detail: "ls".into(), terminal: String::new(), tty: String::new(), transcript: String::new(), call: String::new() }
    }

    fn wait_until(what: impl Fn() -> bool, seconds: f64) -> bool {
        let until = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < until { if what() { return true } sleep(Duration::from_millis(50)) }
        false
    }

    #[test]
    fn a_question_left_by_a_hook_is_answered_on_the_other_mac() {
        // The Mac that answers (full Droid Ears), and the computer running Claude (Droid Link).
        let (mac, link) = (home("mac"), home("link"));
        std::fs::write(mac.join("config"), "remote_receive=on\n").unwrap();
        let receiver = Receiver::start(&mac, Identity::load_or_create(&mac).unwrap(), "MacBook", 0, vec![Arc::new(Computers)]).unwrap();
        let code = receiver.open_pairing().unwrap();
        let paired_with = pair_net::caller::pair(&link, &format!("127.0.0.1:{}", receiver.address.port()), &code, "Mac mini").unwrap();
        assert_eq!(paired_with, "MacBook");
        // A session runs on the computer with Droid Link.
        let record = link.join("record.jsonl");
        std::fs::write(&record, "{\"type\":\"assistant\",\"message\":{\"model\":\"claude-opus-5-5\",\"content\":[{\"type\":\"text\",\"text\":\"All green.\"}]}}\n").unwrap();
        let running = relay_core::sessions::Session { id: "s-1".into(), pid: 7, status: "idle".into(), place: "iterm".into(), tty: "/dev/ttys001".into(),
            channel: true, transcript: record.to_string_lossy().into_owned(), info: relay_core::session::SessionInfo { title: "Checkout".into(), ..Default::default() }, updated: 1.0, agents: 0, unrecorded: false, takes: false };
        // The Mac's Sessions window is open.
        relay_core::sessions::watch(&mac);
        // Two more: one at work in an iTerm2 tab, one in the Claude app.
        let working = relay_core::sessions::Session { id: "s-2".into(), status: "busy".into(), channel: false, ..running.clone() };
        let in_app = relay_core::sessions::Session { id: "s-3".into(), place: "app".into(), tty: String::new(), channel: false, ..running.clone() };
        let forwarder = Forwarder::start_with(&link, "Mac mini", Arc::new(move || vec![running.clone(), working.clone(), in_app.clone()]));
        let (mac_asks, link_asks) = (mac.join("asks"), link.join("asks"));

        // The Mac learns of the session and of what was last said in it; not where its files are.
        assert!(wait_until(|| !relay_core::sessions::remote(&mac, now()).is_empty(), 3.0), "the sessions reached the Mac");
        let (key, report) = relay_core::sessions::remote(&mac, now()).remove(0);
        assert_eq!((report.computer.as_str(), report.sessions.len()), ("Mac mini", 3));
        // Which of them take a message there: by the channel, typed into the tab; not the app's.
        assert_eq!(report.sessions.iter().map(|s| (s.id.as_str(), s.takes)).collect::<Vec<_>>(), [("s-1", true), ("s-2", true), ("s-3", false)]);
        assert!(relay_core::sessions::view_only(&report.sessions[1]).is_none() && relay_core::sessions::view_only(&report.sessions[2]).unwrap().contains("Claude app"));
        // While it works there, nothing is handed over: it would be typed.
        assert!(relay_core::sessions::send_remote(&mac, &key, "s-2", "hi", now(), 3.0).unwrap_err().contains("working"));
        assert!(relay_core::sessions::send_remote(&mac, &key, "s-3", "hi", now(), 3.0).unwrap_err().contains("Claude app"));
        assert!(relay_core::sessions::pending_say(&mac, &key).is_empty());
        assert_eq!((report.sessions[0].info.title.as_str(), report.sessions[0].info.computer.as_str(), report.sessions[0].transcript.as_str()), ("Checkout", "Mac mini", ""));
        assert!(wait_until(|| relay_core::sessions::remote_lines(&mac, &key, "s-1").iter().any(|l| l.text == "All green."), 3.0), "and what was said");

        // The user writes a message on the Mac for that session: it is handed over when the
        // computer next tells of its sessions, and that session's channel takes it there.
        let channel_of_7 = { let asks = link.join("asks"); std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(8);
            while Instant::now() < until {
                let got = relay_core::sessions::take_messages(&asks, 7);
                if !got.is_empty() { return got }
                sleep(Duration::from_millis(50));
            }
            vec![]
        }) };
        assert_eq!(relay_core::sessions::send_remote(&mac, &key, "s-1", " Run the tests. ", now(), 10.0), Ok(()));
        assert_eq!(channel_of_7.join().unwrap(), vec!["Run the tests.".to_string()]);
        assert!(relay_core::sessions::pending_say(&mac, &key).is_empty(), "nothing is left to hand over twice");
        // Switched off in Droid Link: refused there with the reason, and no channel gets it.
        std::fs::write(link.join("config"), "link_messages=off\n").unwrap();
        let refused = relay_core::sessions::send_remote(&mac, &key, "s-1", "Deploy.", now(), 10.0).unwrap_err();
        assert!(refused.contains("switched off in Droid Link on Mac mini"), "{refused}");
        assert!(relay_core::sessions::take_messages(&link.join("asks"), 7).is_empty());
        std::fs::remove_file(link.join("config")).unwrap();
        // A session that is not there says so, and nothing waits to be delivered later.
        assert!(relay_core::sessions::send_remote(&mac, &key, "gone", "hi", now(), 3.0).unwrap_err().contains("no longer running"));

        // A hook on the computer running Claude leaves a permission, as it does for Droid Ears.
        asks::post(&link_asks, &question("p1")).unwrap();
        // On the Mac: it appears, marked with the computer's name; the user denies it.
        assert!(wait_until(|| asks::pending(&mac_asks).iter().any(|a| a.id == "p1"), 3.0), "it reached the Mac");
        let shown = asks::pending(&mac_asks).into_iter().find(|a| a.id == "p1").unwrap();
        assert!(shown.remote);
        assert_eq!(shown.session.computer, "Mac mini");
        asks::mark_seen(&mac_asks, "p1");
        // Back on the computer running Claude: marked seen within the hook's two seconds.
        assert!(wait_until(|| asks::seen(&link_asks, "p1"), 2.0), "the hook learns it is shown");
        asks::answer(&mac_asks, "p1", &Reply::Deny).unwrap();
        assert!(wait_until(|| asks::reply(&link_asks, "p1") == Some(Reply::Deny), 3.0), "the answer reached the hook");
        assert_eq!(forwarder.status().receiver.as_deref(), Some("MacBook"));

        // The hook goes away before the Mac answers (answered in the terminal): the Mac takes it off.
        asks::post(&link_asks, &question("p2")).unwrap();
        assert!(wait_until(|| asks::exists(&mac_asks, "p2"), 3.0));
        asks::mark_seen(&mac_asks, "p2");
        assert!(wait_until(|| asks::seen(&link_asks, "p2"), 2.0));
        asks::forget(&link_asks, "p2");
        assert!(wait_until(|| !asks::exists(&mac_asks, "p2"), 4.0), "taken off the Mac's screen");

        // A notice from a hook reaches the Mac's queue.
        let entry = relay_core::hooks::MacQueued { at: now(), event: "done".into(), sound: true, notch: true, session: Default::default() };
        std::fs::write(link.join("mac-sounds.queue"), relay_core::hooks::mac_queue_line(&entry) + "\n").unwrap();
        assert!(wait_until(|| std::fs::read_to_string(mac.join("mac-sounds.queue")).is_ok_and(|t| t.contains("Mac mini")), 3.0));

        // The Mac stops listening: a new question goes to the terminal at once, not after a wait.
        receiver.stop();
        drop(receiver);
        sleep(Duration::from_millis(300));
        let began = Instant::now();
        asks::post(&link_asks, &question("p3")).unwrap();
        assert!(wait_until(|| asks::reply(&link_asks, "p3") == Some(Reply::Terminal), 4.0));
        assert!(began.elapsed() < Duration::from_secs(3), "it did not keep the hook waiting");
        forwarder.stop();
        let _ = std::fs::remove_dir_all(&mac);
        let _ = std::fs::remove_dir_all(&link);
    }

    #[test]
    fn without_a_paired_mac_every_question_goes_to_the_terminal() {
        let link = home("alone");
        let forwarder = Forwarder::start_with(&link, "Mac mini", Arc::new(Vec::new));
        asks::post(&link.join("asks"), &question("q1")).unwrap();
        assert!(wait_until(|| asks::reply(&link.join("asks"), "q1") == Some(Reply::Terminal), 2.0));
        assert_eq!(forwarder.status().receiver, None);
        forwarder.stop();
        let _ = std::fs::remove_dir_all(&link);
    }
}

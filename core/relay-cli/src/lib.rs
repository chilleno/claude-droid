//! What Claude Code's hooks run, as a library: a question or a permission handed to the
//! app on this computer and its answer brought back, a notice told to the places it goes,
//! this plugin's channel, pairing with the Mac that answers, the settings.
//!
//! Nothing here knows the droid. A program that has one hands it in as one more place a
//! notice goes (`Droid`); a program that has none hands in nothing, and then no droid
//! server is ever asked for, whatever the settings say.

pub mod channel;

use relay_core::hooks::{decide, mac_queue_line, muted_after, Action, Hook, MacQueued, MacReaction, MacSounds, Switches, EVENTS};
use relay_core::notices::{tell_all, Notice, NoticePlace};
use relay_core::session::SessionInfo;
use relay_core::settings::Settings;
use std::io::Read;
use std::path::PathBuf;

pub fn home() -> PathBuf {
    relay_core::settings::data_home(std::path::Path::new(&std::env::var("HOME").unwrap_or_default()),
                                    std::env::var("DROID_HOME").ok().as_deref())
}
pub fn settings() -> Settings { Settings::new(home().join("config")) }

/// A droid, as far as this library needs one: a place a notice goes, and whether its
/// server answers. Handed in by the program that has a droid.
pub struct Droid<'a> {
    pub place: &'a dyn NoticePlace,
    pub server_up: &'a dyn Fn() -> bool,
    /// This run is the droid's own hook: it tells the droid and nobody else. The app on
    /// this computer is told by the relay's hook, which runs beside it.
    pub alone: bool,
}

/// Which session a hook belongs to: from what Claude Code gave the hook, and the session's
/// own record. Empty when there was no input (run by hand).
fn session_of(input: Option<&serde_json::Value>) -> SessionInfo {
    let home_folder = std::env::var("HOME").unwrap_or_default();
    input.map(|input| relay_core::session::from_hook(input, std::env::var("CLAUDE_CONFIG_DIR").ok().as_deref(), &home_folder))
        .unwrap_or_default()
}

/// Hand a reaction to Droid Ears: it plays a sound of its own on this Mac (when no droid
/// took the reaction) and lets a small droid look out of the top of the screen, saying which
/// session it is. One line per reaction in a file the app looks at (`mac_queue_line`); the
/// app ignores lines that are no longer fresh, so nothing happens late. A file that has
/// grown big has no app reading it and is started afresh.
fn tell_the_mac(event: &str, what: MacReaction, session: &SessionInfo) {
    if !what.sound && !what.notch { return }
    use std::io::Write;
    let file = home().join("mac-sounds.queue");
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > 64 * 1024) { let _ = std::fs::remove_file(&file); }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let entry = MacQueued { at, event: event.to_string(), sound: what.sound, notch: what.notch, session: session.clone() };
    // Droid Ears plays it; Droid Link hands it on. Neither running: nobody to tell.
    if !app_runs() { return }
    if let Ok(mut queue) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let _ = writeln!(queue, "{}", mac_queue_line(&entry));
    }
}

/// The app on this computer (Droid Ears, or Droid Link, which hands it on): another place.
/// It plays the Mac's own sound only when nobody before it was heard.
struct AppPlace { mac: MacSounds }

impl NoticePlace for AppPlace {
    fn tell(&self, notice: &Notice, session: &SessionInfo, heard_before: &dyn Fn() -> bool) {
        match notice {
            Notice::Event(event) => {
                // Asked only when the answer matters: with the Mac's sounds off, or this
                // event not chosen, whether a droid was heard changes nothing.
                let wanted = self.mac.reaction(event, false);
                let what = if wanted.sound { self.mac.reaction(event, heard_before()) } else { wanted };
                tell_the_mac(event, what, session);
            }
            Notice::Working { .. } => {
                if self.mac.wants("working") && !heard_before() { tell_the_mac("working", self.mac.reaction("working", false), session); }
            }
        }
    }
}

/// Send what was decided to every place a notice goes. Prints START when a server should
/// be started (the caller does it).
fn send(actions: Vec<Action>, session: &SessionInfo, droid: Option<&Droid>) {
    let app = AppPlace { mac: MacSounds::read(&settings()) };
    // The droid is a place only where there is one, and the user said so.
    let mut places: Vec<&dyn NoticePlace> = vec![];
    if let Some(droid) = droid.filter(|_| Switches::read(&settings()).droid) { places.push(droid.place) }
    if !droid.is_some_and(|d| d.alone) { places.push(&app); }
    let places = places.as_slice();
    for action in actions {
        match action {
            Action::Notify(event) => tell_all(places, &Notice::Event(event), session),
            Action::Working { ttl, force } => tell_all(places, &Notice::Working { ttl, force }, session),
            // Only a program that has a droid is told to start its server.
            Action::StartServer => if droid.is_some() { println!("START") },
        }
    }
}

/// True for a command handled here. `args[0]` is the command. `droid`: the droid of the
/// program that calls, when it has one.
pub fn run(args: &[String], droid: Option<&Droid>) -> bool {
    let argument = |index: usize| args.get(index).map(String::as_str).unwrap_or("");
    let mut switches = Switches::read(&settings());
    // A program without a droid has none, whatever the settings file says.
    if droid.is_none() { switches.droid = false }
    match argument(0) {
        // claude-relay / droid-server hook EVENT   (Claude Code's JSON on standard input, when there is one)
        // claude-relay hook guide   (SessionStart, not async): what every session is told
        "hook" if argument(1) == "guide" => println!("{}", guide()),
        "hook" => {
            let name = argument(1);
            let mut text = String::new();
            let piped = unsafe { libc::isatty(libc::STDIN_FILENO) } != 1;
            if piped { let _ = std::io::stdin().read_to_string(&mut text); }
            let input: Option<serde_json::Value> = piped.then(|| serde_json::from_str(&text).unwrap_or(serde_json::Value::Null));
            // Only a session start needs to know whether a server answers, and only where
            // there is a droid.
            let server_up = name == "session-start" && switches.droid && droid.is_some_and(|d| (d.server_up)());
            let hook = Hook {
                name, input: input.as_ref(),
                voice_run: std::env::var("DROID_VOICE").is_ok_and(|v| !v.is_empty()),
                server_up, blocked: home().join("bluetooth-blocked").exists(),
            };
            // Only what reaches the Mac needs to know the session; reading it costs a little.
            let actions = decide(&hook, &switches);
            let session = if actions.iter().any(|a| matches!(a, Action::Notify(_))) { session_of(input.as_ref()) } else { SessionInfo::default() };
            send(actions, &session, droid);
            // Clearing questions the terminal settled, and keeping the mark of the session,
            // are the relay's work, not the droid's.
            if !droid.is_some_and(|d| d.alone) {
                note_session(name, input.as_ref());
                note_agents(name, input.as_ref());
                settle_relayed(name, input.as_ref());
            }
        }
        // claude-relay / droid-server event NAME          play a reaction, unless reactions are off or it is muted
        "event" => send(switches.event(argument(1)), &SessionInfo::default(), droid),
        // claude-relay / droid-server working TTL [force] keep the working animation going
        "working" => send(switches.keep_working(argument(1).parse().unwrap_or(45), argument(2) == "force"), &SessionInfo::default(), droid),
        // claude-relay / droid-server reply TEXT          the yes / no / done reaction for a finished reply
        "reply" => send(switches.reply(argument(1)), &SessionInfo::default(), droid),
        "mute" | "unmute" => {
            let Some(list) = muted_after(&switches.muted, argument(1), argument(0) == "mute") else {
                println!("usage: droidctl {} EVENT    (events: {})", argument(0), EVENTS.join(" "));
                std::process::exit(64);
            };
            let _ = settings().set("muted", &list.join(","));
            println!("muted events: {}", if list.is_empty() { "none".to_string() } else { list.join(",") });
        }
        // claude-relay request question|permission   (Claude Code's JSON on standard input; the answer for
        // Claude Code on standard output, or nothing: then the terminal asks as usual)
        "ask" => ask(argument(1)),
        // claude-relay channel   this plugin's Claude Code channel (an MCP server on standard input/output)
        "channel" => channel::run(),
        "remote" => remote(&args[1..]),
        // claude-relay sessions [ID]   the Claude Code sessions running here; with an id, what was last said
        "sessions" => sessions(argument(1)),
        "say" => say(argument(1), &args.get(2..).unwrap_or(&[]).join(" ")),
        // claude-relay request ID TEXT | request-report ID [TEXT]   (TEXT also on standard input) a request from the
        // home session: worked on in a subagent, then reported; or a report asked for
        "request" => ask_session(argument(1), &text_of(&args[2.min(args.len())..]), false),
        "request-report" => ask_session(argument(1), &text_of(&args[2.min(args.len())..]), true),
        // claude-relay report TEXT   (TEXT also on standard input) a session's report for the home session
        "report" => report(&text_of(&args[1.min(args.len())..])),
        // claude-relay status [--all] [--json]   every session in its state, what it is on, its last report,
        // what waits; the home session's open tasks and next reminder. Only reads.
        "status" => status(&args[1..]),
        // claude-relay projects [WORDS]   the trusted project folders a session may be started in
        "projects" => projects(&args[1..]),
        // claude-relay start PROJECT [--name TITLE] [TEXT]   (TEXT also on standard input) a new session there,
        // opened by Droid Ears; TEXT goes to it as a request from the home session
        "start" => start(&args[1..]),
        // claude-relay remind WHEN TEXT [--alarm] [--repeat daily|weekdays|weekly] | reminders | forget ID | snooze ID [10m]
        // the home session's reminders and alarms (reminders.json in its folder; Droid Ears rings them)
        "remind" => remind(&args[1..]),
        "reminders" => reminders(),
        "forget" => forget(argument(1)),
        "snooze" => snooze(argument(1), &args.get(2..).unwrap_or(&[]).join(" ")),
        "config" => config(&args[1..]),
        _ => return false,
    }
    true
}

/// What every session is told when it starts (and again after a compaction): questions
/// reach the user at the notch and on their phones only through the AskUserQuestion tool. A
/// question written as text does not, and the session then waits for an answer nobody saw.
pub const GUIDE: &str = "The user often answers Claude Code away from this window: at their Mac's notch or on a phone (Droid Ears). \
Only questions asked with the AskUserQuestion tool reach them there; a question written as plain text, or left in a summary, is not seen \
and the session waits for nothing. So whenever you need the user to decide, approve or choose something before you can go on \
(including a go-ahead to commit, push, delete or run something), ask it with AskUserQuestion, with the choices as options, \
and keep any question in your text to ones that need no answer.";

pub fn guide() -> String {
    serde_json::json!({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": GUIDE}}).to_string()
}

/// The status a hook gives the session: at its prompt when it starts or a turn ended, busy
/// once a prompt went in. Empty: the session ends. None: this hook says nothing of it.
pub fn status_after(hook: &str) -> Option<&'static str> {
    match hook {
        "session-start" | "done" => Some("idle"),
        "prompt" => Some("busy"),
        "session-end" => Some(""),
        _ => None,
    }
}

/// After a hook: the session's mark, by which the app finds a session Claude Code keeps no
/// record of yet (a new one in a terminal, before its first prompt). Each of these hooks
/// writes all of it again, so a mark lost is back at the next prompt.
fn note_session(name: &str, input: Option<&serde_json::Value>) {
    use relay_core::sessions;
    let Some(status) = status_after(name) else { return };
    let Some((claude, _)) = relay_core::relay::claude_above(std::process::id(), relay_core::relay::ps_lookup) else { return };
    let dir = home().join("asks");
    if status.is_empty() { sessions::forget_started(&dir, claude); return }
    let text = |key: &str| input.and_then(|i| i.get(key)).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let id = text("session_id");
    if id.is_empty() { return }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let _ = sessions::mark_started(&dir, claude, &sessions::Started { id, cwd: text("cwd"), transcript: text("transcript_path"), status: status.into(), at });
}

/// After a hook: the subagents the session runs, counted up as one starts and down as one
/// stops, by the id Claude Code gives it; none any more as the session starts or ends.
fn note_agents(name: &str, input: Option<&serde_json::Value>) {
    use relay_core::sessions;
    if !matches!(name, "agent-start" | "agent-done" | "session-start" | "session-end") { return }
    let Some((claude, _)) = relay_core::relay::claude_above(std::process::id(), relay_core::relay::ps_lookup) else { return };
    let dir = home().join("asks");
    let agent = input.and_then(|i| i.get("agent_id")).and_then(|v| v.as_str()).unwrap_or("");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    match name {
        "agent-start" => sessions::agent_started(&dir, claude, agent, now),
        "agent-done" => sessions::agent_done(&dir, claude, agent, now),
        _ => sessions::forget_agents(&dir, claude),
    }
}

/// After a hook: an ask shown in the terminal too (relayed or typed) that the terminal
/// settled goes from the notch. The tool ran or failed: that call's (a question: the
/// question); a new prompt or the end of a turn: all of the session's.
fn settle_relayed(name: &str, input: Option<&serde_json::Value>) {
    use relay_core::relay;
    let dir = home().join("asks");
    if !matches!(name, "tool-end" | "error" | "prompt" | "done" | "session-end") || !relay::anything_shown_twice(&dir) { return }
    let Some((claude, _)) = relay::claude_above(std::process::id(), relay::ps_lookup) else { return };
    let (tool, detail) = match (name, input) {
        ("tool-end" | "error", Some(input)) => {
            let tool = input.get("tool_name").and_then(|t| t.as_str()).unwrap_or("").to_string();
            if tool.is_empty() { (String::new(), String::new()) } else {
                let detail = relay_core::asks::permission_detail(&tool, input.get("tool_input").unwrap_or(&serde_json::Value::Null), 600);
                (tool, detail)
            }
        }
        _ => (String::new(), String::new()),
    };
    for id in relay::settled(&dir, claude, &tool, &detail) {
        note_ask(if tool == "AskUserQuestion" { "question" } else { "permission" }, &format!("settled in the terminal, taken from the notch ({id})"));
    }
}

/// `claude-relay sessions [ID]`: the sessions of this Mac and of the paired computers (as
/// they last told), and what was last said in one. Only looks; `say` sends.
fn sessions(id: &str) {
    use relay_core::sessions;
    let user_home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let asks_dir = home().join("asks");
    let running = sessions::local(&user_home, &asks_dir, sessions::ps_procs);
    let others = sessions::remote(&home(), now());
    let home_id = relay_core::home::running_id(&settings(), &home(), &running);
    let title = |s: &sessions::Session| if s.info.title.is_empty() { s.info.folder() } else { s.info.title.clone() };
    if id.is_empty() {
        if running.is_empty() && others.iter().all(|(_, r)| r.sessions.is_empty()) { println!("no Claude Code session is running") }
        let asks = relay_core::asks::pending(&asks_dir);
        for s in &running {
            let home = if home_id.as_deref() == Some(s.id.as_str()) {
                format!("  (the home session \"{}\")", relay_core::home::Home::read(&settings(), &home()).label())
            } else { String::new() };
            println!("{}  {}  {}  {}  [{}]{home}\n    {}", s.id, s.status, s.place, title(s), s.info.line(),
                     sessions::why_not(s, &asks).map(|why| if sessions::view_only(s).is_some() { format!("{why}{}", by_send_message(s)) } else { why }).unwrap_or_else(|| format!("a message can be sent: claude-relay say {} TEXT ({})", s.id, if s.channel { "through the channel" } else if s.place == relay_core::terminal::PLACE { "typed into its terminal in Droid Ears" } else { "typed into iTerm2" })));
        }
        for (_, report) in &others {
            for s in &report.sessions {
                println!("{}  {}  on {}  {}  [{}]\n    {}", s.id, s.status, report.computer, title(s), s.info.line(),
                         sessions::why_not(s, &[]).unwrap_or_else(|| format!("a message can be sent: claude-relay say {} TEXT ({} on {})", s.id, if s.channel { "through its channel" } else { "typed into its iTerm2 tab" }, report.computer)));
            }
        }
        return;
    }
    let lines = if let Some(session) = running.iter().find(|s| s.id == id) { sessions::recent(&session.transcript, 5) }
    else if let Some((key, report)) = others.iter().find(|(_, r)| r.sessions.iter().any(|s| s.id == id)) {
        // Another computer tells what was last said while it is asked to: from now on.
        sessions::watch(&home());
        let lines = sessions::remote_lines(&home(), key, id);
        if lines.is_empty() { println!("nothing told yet by {}: look again in a few seconds", report.computer) }
        lines
    } else { println!("no running session with that id (claude-relay sessions)"); std::process::exit(1) };
    for line in lines {
        println!("--- {} {}\n{}", if line.user { "you" } else { "claude" }, line.at, line.text);
    }
}

/// For a session of this Mac that `claude-relay` could not give a message to: the way that
/// still reaches it from a Claude Code session (the home session's), Claude Code's own
/// SendMessage. Empty for sessions of other computers, which SendMessage does not reach.
pub fn by_send_message(session: &relay_core::sessions::Session) -> String {
    if !session.info.computer.is_empty() || session.unrecorded { return String::new() }
    format!(" From a Claude Code session, send it with SendMessage instead, to {} (or the name ListAgents shows for it).", session.id)
}

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// How a message reaches a session: on this Mac, or through the paired computer with this key.
#[derive(Debug, PartialEq)]
pub enum Route { Here, Computer(String) }

/// Where the session with this id runs: this Mac's first, then those other computers told of.
pub fn route(running: &[relay_core::sessions::Session], others: &[(String, relay_core::sessions::Report)], id: &str) -> Option<Route> {
    if running.iter().any(|s| s.id == id) { return Some(Route::Here) }
    others.iter().find(|(_, r)| r.sessions.iter().any(|s| s.id == id)).map(|(key, _)| Route::Computer(key.clone()))
}

/// `claude-relay say ID TEXT`: send a message to a session, as the Sessions window does: on
/// this Mac typed into its iTerm2 tab or handed to its channel, on another computer handed
/// to its channel when that computer next tells of its sessions.
fn say(id: &str, text: &str) {
    use relay_core::sessions;
    if id.is_empty() || text.trim().is_empty() { println!("usage: claude-relay say SESSION_ID TEXT"); std::process::exit(64) }
    let user_home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let asks_dir = home().join("asks");
    let running = sessions::local(&user_home, &asks_dir, sessions::ps_procs);
    let others = sessions::remote(&home(), now());
    let outcome = match route(&running, &others, id) {
        None => Err("No running session has that id (claude-relay sessions).".to_string()),
        Some(Route::Here) => sessions::send(&running, &asks_dir, id, text).map(|()| "this Mac".to_string()),
        Some(Route::Computer(key)) => {
            // Asked to tell often while this waits, so that it goes within seconds.
            sessions::watch(&home());
            let computer = others.iter().find(|(k, _)| *k == key).map(|(_, r)| r.computer.clone()).unwrap_or_default();
            sessions::send_remote(&home(), &key, id, text, now(), 20.0).map(|()| computer)
        }
    };
    match outcome {
        Ok(place) => println!("SENT: to {id} on {place}. Look with `claude-relay sessions {id}` once it is idle."),
        Err(why) => {
            let instead = running.iter().find(|s| s.id == id).map(by_send_message).unwrap_or_default();
            println!("NOT_SENT: {why}{instead}");
            std::process::exit(1)
        }
    }
}

/// The words of a command: its arguments, else what comes on standard input (a heredoc keeps
/// quotes and long text intact).
fn text_of(args: &[String]) -> String {
    if !args.is_empty() { return args.join(" ") }
    let mut text = String::new();
    if unsafe { libc::isatty(libc::STDIN_FILENO) } != 1 { let _ = std::io::stdin().read_to_string(&mut text); }
    text
}

/// `claude-relay request ID TEXT` (the home session hands a session work: it runs it in a subagent and
/// reports) and `claude-relay request-report ID [TEXT]` (it asks a session where it stands). Wrapped here
/// (`relay_core::home::work_request`, `report_request`); a session of this Mac that is busy gets it
/// once it is idle.
fn ask_session(id: &str, text: &str, for_report: bool) {
    use relay_core::{home as house, sessions};
    if id.is_empty() || (!for_report && text.trim().is_empty()) {
        println!("usage: claude-relay request SESSION_ID TEXT | claude-relay request-report SESSION_ID [TEXT]   (TEXT also on standard input)");
        std::process::exit(64)
    }
    let user_home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let asks_dir = home().join("asks");
    let running = sessions::local(&user_home, &asks_dir, sessions::ps_procs);
    let others = sessions::remote(&home(), now());
    let not_sent = |why: &str| -> ! { println!("NOT_SENT: {why}"); std::process::exit(1) };
    let Some(home_id) = house::running_id(&settings(), &home(), &running) else {
        not_sent("No home session runs here, and a report goes to it. Send a plain message with `claude-relay say`.")
    };
    if id == home_id { not_sent("That is the home session itself.") }
    let label = house::Home::read(&settings(), &home()).label();
    let wrap = |remote: bool| if for_report { house::report_request(text, &home_id, &label, remote) } else { house::work_request(text, &home_id, &label, remote) };
    let outcome = match route(&running, &others, id) {
        None => Err("No running session has that id (claude-relay sessions).".to_string()),
        Some(Route::Here) => house::send_or_keep(&home(), &running, id, &wrap(false)).map(|handed| (handed, "this Mac".to_string())),
        Some(Route::Computer(key)) => {
            sessions::watch(&home());
            let computer = others.iter().find(|(k, _)| *k == key).map(|(_, r)| r.computer.clone()).unwrap_or_default();
            sessions::send_remote(&home(), &key, id, &wrap(true), now(), 20.0).map(|()| (house::Handed::Sent, computer))
        }
    };
    match outcome {
        Ok((handed, place)) => {
            house::note_asked(&home(), id, &home_id, now());
            keep_asked_of(&running, &others, id, text, for_report);
            let report = if place == "this Mac" { "Its report comes to you as a message." } else { "It ends its turn with its report: read it with `claude-relay sessions` once it is idle." };
            match handed {
                house::Handed::Sent => println!("SENT: to {id} on {place}. {report}"),
                house::Handed::Waits => println!("WAITS: {id} is busy; it gets this once it is idle (within half an hour, while Droid Ears runs). {report}"),
            }
        }
        Err(why) => match running.iter().find(|s| s.id == id).filter(|s| !by_send_message(s).is_empty()) {
            // Claude Code's own SendMessage still reaches it: the same request, for that.
            Some(_) => {
                println!("NOT_SENT: {why}\nSEND_WITH_SENDMESSAGE: send it with Claude Code's SendMessage instead, to {id} (or the name ListAgents shows for it), \
                          as the text between the two lines below, word for word. Then confirm it went; its report comes to you as a message.\n\
                          ----- text for SendMessage -----\n{}\n----- end of the text -----", wrap(false));
                std::process::exit(1)
            }
            None => not_sent(&why),
        },
    }
}

/// A request (or the ask for a report) went to the session `id`: kept for the overview
/// (`claude-relay status`), with what is known of the session.
fn keep_asked_of(running: &[relay_core::sessions::Session], others: &[(String, relay_core::sessions::Report)], id: &str, text: &str, for_report: bool) {
    use relay_core::reports;
    let session = running.iter().chain(others.iter().flat_map(|(_, r)| r.sessions.iter())).find(|s| s.id == id);
    let who = session.map(reports::Who::of).unwrap_or_else(|| reports::Who { id: id.to_string(), ..Default::default() });
    let live: Vec<String> = running.iter().chain(others.iter().flat_map(|(_, r)| r.sessions.iter())).map(|s| s.id.clone()).collect();
    let kept = if for_report { reports::keep_asked(&home(), &who, now(), &live) } else { reports::keep_request(&home(), &who, text, now(), &live) };
    if let Err(e) = kept { eprintln!("the request could not be kept ({e})") }
}

/// `claude-relay status [--all] [--json]`: the status of everything (`relay_core::overview`).
/// Only reads: nothing is sent, written or pruned.
fn status(args: &[String]) {
    use relay_core::{overview, reminders as r};
    let (mut all, mut json) = (false, false);
    for arg in args {
        match arg.as_str() {
            "--all" | "-a" => all = true,
            "--json" => json = true,
            _ => { println!("usage: claude-relay status [--all] [--json]"); std::process::exit(64) }
        }
    }
    let user_home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let asks_dir = home().join("asks");
    let now = now();
    let running = relay_core::sessions::local(&user_home, &asks_dir, relay_core::sessions::ps_procs);
    let others = relay_core::sessions::remote(&home(), now);
    let asks = relay_core::asks::pending(&asks_dir);
    let kept = relay_core::reports::all(&home());
    let settings = settings();
    let house = relay_core::home::Home::read(&settings, &home());
    let home_id = relay_core::home::running_id(&settings, &home(), &running);
    let (tasks, next_reminder, ringing) = if house.on {
        let list = r::all(&house.folder);
        let next = r::next_up(&list).and_then(|one| one.next().map(|at| overview::Next {
            id: one.id.clone(), text: one.text.clone(), at, when: format!("{} ({})", r::when_words(at, now, &r::System), r::how_soon(at, now)) }));
        let ringing = list.iter().filter(|one| one.ringing()).map(|one| format!("{} \"{}\"", one.id, one.text)).collect();
        (r::open_tasks(&house.folder, 1000), next, ringing)
    } else { (vec![], None, vec![]) };
    let label = if house.on { house.label() } else { String::new() };
    let found = overview::assemble(overview::Parts {
        local: &running, remote: &others, asks: &asks, kept: &kept, home_id: home_id.as_deref(), home_label: &label,
        tasks, next_reminder, ringing, now, all,
    });
    if json { println!("{}", serde_json::to_string_pretty(&found).unwrap_or_default()) } else { print!("{}", overview::text(&found, all)) }
}

/// `claude-relay report TEXT`: the report of the session this runs in, for the home session: at
/// once, or once the home session is idle.
fn report(text: &str) {
    use relay_core::{home as house, sessions};
    if text.trim().is_empty() { println!("usage: claude-relay report TEXT   (TEXT also on standard input)"); std::process::exit(64) }
    let user_home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let running = sessions::local(&user_home, &home().join("asks"), sessions::ps_procs);
    let claude = relay_core::relay::claude_above(std::process::id(), relay_core::relay::ps_lookup).map(|(pid, _)| pid);
    let me = claude.and_then(|pid| running.iter().find(|s| s.pid == pid));
    match house::report(&home(), &running, me, text) {
        Ok(house::Handed::Sent) => println!("SENT: the report went to the home session."),
        Ok(house::Handed::Waits) => println!("WAITS: the home session is busy or starting; it gets the report once it is idle."),
        Err(why) => { println!("NOT_SENT: {why} End your turn with the report instead: the home session reads it there."); std::process::exit(1) }
    }
}

/// When a folder was last worked in, in a few words (`at` as `starting::recent_used` says it).
pub fn used_words(at: f64, now: f64) -> String {
    if at == f64::MAX { return "running now".into() }
    if at <= 0.0 { return "never".into() }
    let ago = (now - at).max(0.0);
    if ago < 3600.0 { format!("{} min ago", (ago / 60.0) as u64) }
    else if ago < 48.0 * 3600.0 { format!("{} h ago", (ago / 3600.0) as u64) }
    else { format!("{} days ago", (ago / 86400.0) as u64) }
}

/// One folder, as `projects` lists it: name, path, profile, last used, between tabs.
pub fn project_line(project: &relay_core::starting::Project, at: f64, now: f64) -> String {
    let profile = project.profile();
    format!("{}\t{}\t{}\t{}", project.name, project.path, if profile.is_empty() { "default" } else { &profile }, used_words(at, now))
}

/// The folders a session may be started in, from this computer's records.
fn home_projects() -> Vec<(relay_core::starting::Project, f64)> {
    relay_core::starting::home_projects(&PathBuf::from(std::env::var("HOME").unwrap_or_default()), &home())
}

/// `claude-relay projects [WORDS]`: the trusted project folders a session may be started in,
/// the most recently used first; with words, those whose names have them all.
fn projects(words: &[String]) {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let all = home_projects();
    let found: Vec<_> = all.iter().filter(|(p, _)| relay_core::starting::named_by(p, &words)).collect();
    if found.is_empty() {
        if all.is_empty() { println!("NONE: no project folder that Claude Code trusts was found here.") }
        else { println!("NONE: no trusted project folder's name has \"{}\" in it (claude-relay projects lists them all).", words.join(" ")) }
        std::process::exit(1)
    }
    for (project, at) in found { println!("{}", project_line(project, *at, now())) }
}

/// What `start` was given: the project, a title, a computer, and the words after them.
#[derive(Debug, Default, PartialEq)]
pub struct StartArgs { pub project: String, pub title: String, pub on: String, pub text: Vec<String> }

/// Read `start`'s arguments: `--name TITLE` and `--on COMPUTER` before the text, the first
/// other word the project, the rest the text (`--` ends the options). None: one is missing.
pub fn start_args(args: &[String]) -> Option<StartArgs> {
    let mut found = StartArgs::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--name" | "-n" => { found.title = args.get(i + 1)?.clone(); i += 2 }
            "--on" => { found.on = args.get(i + 1)?.clone(); i += 2 }
            "--" => { i += 1; if found.project.is_empty() { found.project = args.get(i)?.clone(); i += 1 } found.text = args[i..].to_vec(); break }
            _ if found.project.is_empty() => { found.project = args[i].clone(); i += 1 }
            _ => { found.text = args[i..].to_vec(); break }
        }
    }
    (!found.project.trim().is_empty()).then_some(found)
}

/// `claude-relay start PROJECT [--name TITLE] [TEXT]`: a new Claude Code session in one of the
/// trusted project folders (`projects`), in a new iTerm2 tab that Droid Ears opens. With
/// TEXT, it gets it as a request from the home session, once it is ready: it works on it in
/// a subagent and reports to the home session. Only a folder of the list, never another.
fn start(args: &[String]) {
    use relay_core::{home as house, sessions, starting};
    let Some(asked) = start_args(args) else {
        println!("usage: claude-relay start PROJECT [--name TITLE] [TEXT]   (PROJECT: a name or path from claude-relay projects; TEXT also on standard input)");
        std::process::exit(64)
    };
    let not_started = |why: &str| -> ! { println!("NOT_STARTED: {why}"); std::process::exit(1) };
    if !asked.on.trim().is_empty() {
        not_started("A session can only be started on this Mac for now: Droid Link on the other computers cannot open one. Ask on that computer, or start it here.")
    }
    let user_home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let running = sessions::local(&user_home, &home().join("asks"), sessions::ps_procs);
    let offered: Vec<(starting::Project, f64)> = home_projects();
    let projects: Vec<starting::Project> = offered.iter().map(|(p, _)| p.clone()).collect();
    let project = match starting::named(&projects, &asked.project) {
        starting::Named::One(project) => project.clone(),
        starting::Named::Several(several) => {
            println!("AMBIGUOUS: \"{}\" names several project folders; nothing was started. Start one by its path:", asked.project);
            for project in several {
                let at = offered.iter().find(|(p, _)| p.path == project.path).map_or(0.0, |(_, at)| *at);
                println!("{}", project_line(project, at, now()));
            }
            std::process::exit(1)
        }
        starting::Named::None => not_started(&format!("No trusted project folder is named \"{}\" (claude-relay projects lists them). \
                                                       A session is only started in a folder of that list.", asked.project)),
    };
    let text = text_of(&asked.text);
    let mut home_id = String::new();
    let message = if text.trim().is_empty() { String::new() } else {
        let Some(id) = house::running_id(&settings(), &home(), &running) else {
            not_started("No home session runs here, and the request's report goes to it. Start it without TEXT, then send it a message with `claude-relay say`.")
        };
        home_id = id;
        house::work_request(&text, &home_id, &house::Home::read(&settings(), &home()).label(), false)
    };
    let ask = starting::StartAsk { path: project.path.clone(), title: asked.title.clone(), message };
    match starting::ask_to_start(&home(), &ask) {
        Err(why) => not_started(&why),
        Ok(answer) if !answer.problem.is_empty() => not_started(&answer.problem),
        Ok(answer) => {
            if !home_id.is_empty() && !answer.session.is_empty() {
                house::note_asked(&home(), &answer.session, &home_id, now());
                let who = relay_core::reports::Who { id: answer.session.clone(), title: answer.title.clone(), folder: project.path.clone(), computer: String::new() };
                let mut live: Vec<String> = running.iter().map(|s| s.id.clone()).collect();
                live.push(answer.session.clone());
                if let Err(e) = relay_core::reports::keep_request(&home(), &who, &text, now(), &live) { eprintln!("the request could not be kept ({e})") }
            }
            println!("STARTED {} {}", if answer.session.is_empty() { "-" } else { &answer.session }, answer.title);
        }
    }
}

/// `claude-relay remote …`: pair with a Mac, list, forget, choose; and a receiver without the app.
fn remote(args: &[String]) {
    use pair_net::{caller, keys};
    let argument = |index: usize| args.get(index).map(String::as_str).unwrap_or("");
    let usage = || {
        println!("usage: remote pair HOST[:PORT] CODE | list | use NAME | forget NAME | whoami | forward");
        std::process::exit(64);
    };
    let home = home();
    match argument(0) {
        "pair" => {
            if args.len() < 3 { usage() }
            let me = caller::computer_name(settings().get("remote_name").as_deref());
            match caller::pair(&home, argument(1), &args[2..].join(""), &me) {
                Ok(name) => println!("PAIRED: while Droid Link runs here (or `droidctl remote forward`), this computer's questions and notices go to {name}."),
                Err(e) => { println!("NOT_PAIRED: {e}"); std::process::exit(1) }
            }
        }
        "list" => {
            let peers = keys::Peers::load(&home);
            if peers.list.is_empty() { println!("no paired computers") }
            for p in &peers.list {
                let key = keys::unhex(&p.key).map(|k| keys::fingerprint(&k)).unwrap_or_default();
                println!("{}  {key}  {}{}", p.name,
                         if p.receiver { format!("receives from this computer ({}:{})", p.address, p.port) } else { "sends to this computer".into() },
                         if p.receiver { String::new() } else { format!(" · notices {} · questions {}", if p.notices { "on" } else { "off" }, if p.asks { "on" } else { "off" }) });
            }
        }
        "use" | "forget" => {
            if args.len() < 2 { usage() }
            let mut peers = keys::Peers::load(&home);
            let which = argument(1);
            let found = if argument(0) == "forget" { peers.forget(which) } else {
                let known = peers.list.iter().any(|p| p.name == which && !p.address.is_empty());
                if known { for p in &mut peers.list { p.receiver = p.name == which } }
                known
            };
            if !found { println!("no computer called {which} (droidctl remote list)"); std::process::exit(1) }
            let _ = peers.save();
            println!("{}", if argument(0) == "forget" { format!("forgot {which}") } else { format!("sending to {which}") });
        }
        "whoami" => {
            let me = keys::Identity::load_or_create(&home).map(|i| i.fingerprint()).unwrap_or_default();
            println!("{}  {me}", caller::computer_name(settings().get("remote_name").as_deref()));
        }
        // Droid Link without the app: forwards this computer's questions and notices to the
        // paired Mac until stopped. Writes link.pid, so that the hooks hand over to it.
        "forward" => {
            use relay_net::forwarder::Forwarder;
            let name = caller::computer_name(settings().get("remote_name").as_deref());
            let _ = std::fs::write(home.join("link.pid"), std::process::id().to_string());
            let forwarder = Forwarder::start(&home, &name);
            let mut said = String::new();
            loop {
                std::thread::sleep(std::time::Duration::from_millis(500));
                let status = forwarder.status();
                if status.last != said { println!("{}", status.last); said = status.last }
            }
        }
        _ => usage(),
    }
}

/// True while Droid Ears or Droid Link runs: its pid file names a process that is there.
pub fn app_runs() -> bool {
    ["ears.pid", "link.pid"].iter().any(|file| std::fs::read_to_string(home().join(file)).ok()
        .and_then(|text| text.trim().parse::<i32>().ok())
        .is_some_and(|pid| pid > 1 && unsafe { libc::kill(pid, 0) } == 0))
}

/// One line per ask in `asks.log`: when, what, and how it ended. When a question did not
/// show up where it was expected, this says why. The file is started afresh when it grows.
pub fn note_ask(kind: &str, outcome: &str) {
    use std::io::Write;
    let file = home().join("asks.log");
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > 64 * 1024) { let _ = std::fs::remove_file(&file); }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let _ = writeln!(log, "{now} {kind}: {outcome}");
    }
}

/// Hand a question or a permission to Droid Ears and wait for what the user decides there.
/// Every way out that is not an answer prints nothing, and Claude Code then asks in the
/// terminal as it always did: the switch is off, the app is not running or does not take
/// it, the user is at the terminal anyway, or the user sends it there.
fn ask(kind: &str) {
    use relay_core::asks::{self, Kind};
    use relay_core::relay;
    let name = kind;
    let kind = match kind { "question" => Kind::Question, "permission" => Kind::Permission, _ => return };
    // on: while another app is in front (the app decides); always: every time; off: never.
    if settings().get_or("mac_ask", "on") == "off" { return note_ask(name, "switched off in Settings") }
    // A Claude the ears started themselves has nobody at a window to ask.
    if std::env::var("DROID_VOICE").is_ok_and(|v| !v.is_empty()) { return }
    let mut text = String::new();
    if unsafe { libc::isatty(libc::STDIN_FILENO) } == 1 || std::io::stdin().read_to_string(&mut text).is_err() { return }
    let Ok(input) = serde_json::from_str::<serde_json::Value>(&text) else { return note_ask(name, "what Claude Code sent could not be read") };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let pid = std::process::id();
    let id = format!("{}-{pid}", (now * 1000.0) as u64);
    let Some(mut item) = asks::from_hook(kind, &input, &id, pid, now) else {
        return note_ask(name, &format!("nothing to show for the tool {}", input.get("tool_name").and_then(|t| t.as_str()).unwrap_or("?")));
    };
    item.session = session_of(Some(&input));
    let dir = home().join("asks");
    if let Some((claude, args)) = relay::claude_above(std::process::id(), relay::ps_lookup) {
        // The Claude desktop app (and any program that drives Claude Code itself): nothing
        // can be typed there, so the hook holds the ask and the answer given at the notch or
        // on a phone comes back through it, as it did before 0.12. The app's window shows the
        // question once the hook lets go: answered, or handed over after the set time.
        let app = relay::driven_by_an_app(std::env::var("TERM_PROGRAM").ok().as_deref(), &args);
        // A session started with this plugin's channel shows the permission in the terminal
        // and hands it to the channel at the same time: the hook only leaves what it knows.
        if kind == Kind::Permission && relay::channel_wanted(&args) && relay::channel_of(&dir, claude).is_some() {
            relay::leave_hint(&dir, claude, &relay::Hint { tool: item.tool.clone(), detail: item.detail.clone(),
                place: item.place.clone(), session: item.session.clone(), at: now });
            return note_ask(name, "shown in the terminal and at the notch (channel)");
        }
        // A session in a terminal that answers can be typed into: the hook does not hold the
        // ask. The terminal shows it at once and the notch too; an answer at the notch is
        // typed into this session's terminal. Several-choice questions cannot be typed.
        let terminal = relay_core::typing::terminal(std::env::var("TERM_PROGRAM").ok().as_deref(), std::env::var("LC_TERMINAL").ok().as_deref());
        let typeable = item.questions.iter().all(|q| !q.multi);
        if let (Some(terminal), Some(tty), true, false) = (terminal, relay_core::typing::tty_of(claude), typeable, app) {
            if !app_runs() { return note_ask(name, "neither Droid Ears nor Droid Link is running") }
            item.id = format!("typed-{claude}-{}", (now * 1000.0) as u64);
            item.pid = claude;
            item.terminal = terminal.to_string();
            item.tty = tty;
            if asks::post(&dir, &item).is_err() { return note_ask(name, "could not be written for the app") }
            return note_ask(name, "shown in the terminal and at the notch (a notch answer is typed in)");
        }
    }
    // Droid Ears, or Droid Link (which hands it on to a Mac on the network), takes it.
    if !app_runs() { return note_ask(name, "neither Droid Ears nor Droid Link is running") }
    if asks::post(&dir, &item).is_err() { return note_ask(name, "could not be written for the app") }
    let pause = std::time::Duration::from_millis(100);
    // The app looks ten times a second. One that has not taken the ask within two seconds
    // is too old to know about asks, or stuck: do not keep Claude waiting for it.
    let mut waited = 0;
    while !asks::seen(&dir, &id) && asks::reply(&dir, &id).is_none() {
        if waited >= 20 { asks::forget(&dir, &id); return note_ask(name, "Droid Ears did not take it within two seconds") }
        std::thread::sleep(pause);
        waited += 1;
    }
    // From here on it stays until the user answers it somewhere (the notch, a phone, the
    // Pending window), sends it to the window, or the app goes away. Only when someone set a
    // hand-over time does it go to the terminal after that long with nothing done.
    let handover = asks::handover_after(settings().get("ask_handover").as_deref());
    let posted = std::time::SystemTime::now();
    let mut turns = 0u32;
    let reply = loop {
        if let Some(reply) = asks::reply(&dir, &id) { break reply }
        if let Some(seconds) = handover {
            // The app touches the ask's "seen" mark while the user works on it.
            let touched = asks::touched(&dir, &id).map_or(posted, |t| t.max(posted));
            if touched.elapsed().is_ok_and(|e| e.as_secs() >= seconds) {
                asks::forget(&dir, &id);
                return note_ask(name, &format!("handed to the terminal after {seconds} s at the notch"));
            }
        }
        turns += 1;
        if turns % 20 == 0 && !app_runs() { asks::forget(&dir, &id); return note_ask(name, "Droid Ears went away while it waited") }
        std::thread::sleep(pause);
    };
    asks::forget(&dir, &id);
    note_ask(name, match &reply {
        asks::Reply::Terminal => "left to the terminal",
        asks::Reply::Answers(_) => "answered in Droid Ears",
        asks::Reply::Allow => "allowed in Droid Ears",
        asks::Reply::Deny => "denied in Droid Ears",
    });
    if let Some(out) = asks::hook_output(kind, &input, &reply) { println!("{out}") }
}

// ---- the home session's reminders ----

const REMIND_USAGE: &str = "usage: claude-relay remind WHEN TEXT [--alarm] [--repeat daily|weekdays|weekly]   (WHEN: \"in 20m\", \"in 2h\", \"at 17:30\", \"tomorrow 9:00\", \"monday 9am\", \"2026-12-24 18:00\"; TEXT also on standard input)";

/// What `remind` was given: when (seconds since 1970), the text, an alarm or not, how often.
#[derive(Debug, PartialEq)]
pub struct Remind { pub at: f64, pub text: String, pub alarm: bool, pub repeat: relay_core::reminders::Repeat }

/// `remind`'s words: `--alarm` and `--repeat R` anywhere; WHEN first, as one quoted word or as
/// the longest run of words that reads as a time (`in 20 minutes stretch`: "in 20 minutes");
/// the rest is the text (or `stdin`, when there is none). Err says why not.
pub fn remind_args(args: &[String], stdin: &dyn Fn() -> String, now: f64, clock: &dyn relay_core::reminders::Clock) -> Result<Remind, String> {
    use relay_core::reminders::{read_when, Repeat};
    let (mut alarm, mut repeat, mut words, mut rest_is_text) = (false, Repeat::Never, vec![], false);
    let mut list = args.iter();
    while let Some(arg) = list.next() {
        if rest_is_text { words.push(arg.clone()); continue }
        match arg.as_str() {
            "--alarm" => alarm = true,
            "--repeat" | "-r" => {
                let word = list.next().ok_or("--repeat needs daily, weekdays or weekly.")?;
                repeat = Repeat::read(word).ok_or_else(|| format!("--repeat {word}: say daily, weekdays or weekly."))?;
            }
            "--daily" | "--weekdays" | "--weekly" => repeat = Repeat::read(&arg[2..]).unwrap_or_default(),
            "--" => rest_is_text = true,
            _ => words.push(arg.clone()),
        }
    }
    let Some(first) = words.first() else { return Err(REMIND_USAGE.into()) };
    let (at, taken) = if first.trim().contains(' ') {
        (read_when(first, now, clock)?, 1)
    } else {
        // The longest run that reads as a time, leaving the text after it.
        let most = words.len().min(6);
        let (mut found, mut why) = (None, None);
        for n in 1..=most {
            match read_when(&words[..n].join(" "), now, clock) {
                Ok(at) => found = Some((at, n)),
                // Of the runs that do not read, the longest that came near ("has passed today").
                Err(e) if !e.starts_with("Cannot read when") => why = Some(e),
                Err(_) => {}
            }
        }
        match found {
            Some(found) => found,
            None => return Err(why.unwrap_or_else(|| read_when(&words[..words.len().min(3)].join(" "), now, clock).err().unwrap_or_else(|| REMIND_USAGE.into()))),
        }
    };
    let text = words[taken..].join(" ");
    let text = if text.trim().is_empty() { stdin() } else { text };
    if text.trim().is_empty() { return Err(format!("Say what to remind of. {REMIND_USAGE}")) }
    Ok(Remind { at, text: text.trim().to_string(), alarm, repeat })
}

fn clock_now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// `claude-relay remind WHEN TEXT [--alarm] [--repeat R]`: set a reminder (or an alarm) in the home
/// session's folder; Droid Ears rings it at its time, on the Mac and the phones.
fn remind(args: &[String]) {
    use relay_core::reminders::{self as r, System};
    let now = clock_now();
    let stdin = || text_of(&[]);
    let wanted = match remind_args(args, &stdin, now, &System) {
        Ok(wanted) => wanted,
        Err(why) => { println!("NOT_SET: {why}"); std::process::exit(if why.starts_with("usage") { 64 } else { 1 }) }
    };
    match r::add(&r::folder(&home()), &wanted.text, wanted.at, wanted.alarm, wanted.repeat, now, &System) {
        Ok(set) => {
            let kind = set.kind();
            let kind = if kind.is_empty() { String::new() } else { format!(" ({kind})") };
            println!("SET {}{kind}: \"{}\" {} ({}).", set.id, set.text, r::when_words(set.at, now, &System), r::how_soon(set.at, now));
            if !app_runs() { println!("NOTE: Droid Ears is not running: it rings once it is (marked missed if its time has passed by then)."); }
        }
        Err(why) => { println!("NOT_SET: {why}"); std::process::exit(1) }
    }
}

/// `claude-relay reminders`: those set, the next first: id, when, kind, text (tab-separated).
fn reminders() {
    use relay_core::reminders::{self as r, System};
    let now = clock_now();
    let mut list = r::all(&r::folder(&home()));
    if list.is_empty() { println!("No reminders are set."); return }
    // Those ringing first, then by when they ring.
    list.sort_by(|a, b| (!a.ringing(), a.next().unwrap_or(f64::MAX)).partial_cmp(&(!b.ringing(), b.next().unwrap_or(f64::MAX))).unwrap_or(std::cmp::Ordering::Equal));
    for one in &list { println!("{}", r::line(one, now, &System)) }
}

/// `claude-relay forget ID`: take a reminder away.
fn forget(id: &str) {
    use relay_core::reminders as r;
    if id.trim().is_empty() { println!("usage: claude-relay forget ID   (the ids: claude-relay reminders)"); std::process::exit(64) }
    match r::forget(&r::folder(&home()), id) {
        Ok(gone) => println!("FORGOTTEN {}: \"{}\"", gone.id, gone.text),
        Err(why) => { println!("NOT_FOUND: {why}"); std::process::exit(1) }
    }
}

/// `claude-relay snooze ID [10m]`: ring again that much later (10 minutes when not said).
fn snooze(id: &str, how_long: &str) {
    use relay_core::reminders::{self as r, System};
    if id.trim().is_empty() { println!("usage: claude-relay snooze ID [10m]   (the ids: claude-relay reminders)"); std::process::exit(64) }
    let how_long = how_long.trim().trim_start_matches("for ").trim_start_matches("in ");
    let seconds = if how_long.is_empty() { Some(r::SNOOZE) } else { r::read_duration(how_long) };
    let Some(seconds) = seconds else { println!("NOT_SNOOZED: cannot read \"{how_long}\": say 10m, 1h or 30s."); std::process::exit(64) };
    let now = clock_now();
    match r::snooze(&r::folder(&home()), id, seconds, now) {
        Ok(one) => println!("SNOOZED {}: \"{}\" rings again {} ({}).", one.id, one.text, r::when_words(one.snooze, now, &System), r::how_soon(one.snooze, now)),
        Err(why) => { println!("NOT_SNOOZED: {why}"); std::process::exit(1) }
    }
}

fn config(args: &[String]) {
    let settings = settings();
    let argument = |index: usize| args.get(index).map(String::as_str).unwrap_or("");
    if args.is_empty() {
        let value = |key: &str, default: &str| settings.get_or(key, default);
        let on_off = |key: &str| {
            let switch = relay_core::settings::SWITCHES.iter().find(|s| s.key == key).expect("a known switch");
            println!("{key}={}   ({})", value(key, if switch.default_on { "on" } else { "off" }), switch.about);
        };
        for key in ["notifications", "autostart", "yesno", "working"] { on_off(key) }
        on_off("mac_sounds");
        on_off("mac_notch");
        on_off("mac_ask");
        println!("ask_handover={}   (seconds a question waits before Claude's own window asks; never, the default: until it is answered somewhere)", settings.get_or("ask_handover", "never"));
        println!();
        on_off("remote_receive");
        println!("remote_name={}   (this computer's name for the others; none: the Mac's own name)", settings.get_or("remote_name", "none"));
        println!("mac_events={}   (which ones; chosen in Droid Ears > Settings > Droid)", relay_core::hooks::mac_events(settings.get("mac_events").as_deref()).join(","));
        println!("ears_mode={}   (session: what you say is typed into the Claude window in front; own: a separate Claude answers)", value("ears_mode", "session"));
        println!();
        on_off("home_session");
        on_off("home_resume");
        on_off("reminders_sound");
        on_off("reminders_tell_home");
        let home_now = relay_core::home::Home::read(&settings, &home());
        println!("home_name={}   (shown on the Mac and the phones, and the first wake word)", home_now.label());
        println!("home_folder={}   (where it runs and keeps its memory)", home_now.folder.display());
        println!();
        for key in ["voice_banner", "voice_speak"] { on_off(key) }
        println!("muted={}   (single reactions switched off: droidctl mute EVENT / unmute EVENT)", value("muted", "none"));
        println!();
        on_off("updates");
        println!("update_feed={}   (the address it asks; none: the one built into the app, if any)", value("update_feed", "none"));
        return;
    }
    let key = argument(0);
    if key == "update_feed" {
        // An address, or "none" to go back to the one built into the app.
        let wanted = argument(1);
        if wanted == "none" {
            let _ = settings.set(key, "");
        } else if update_check::feed_address(Some(wanted), "").is_empty() {
            println!("usage: droidctl config update_feed https://ADDRESS | none");
            std::process::exit(64);
        } else {
            let _ = settings.set(key, wanted);
        }
        println!("{key}={wanted}");
        return;
    }
    if key == relay_core::home::NAME_KEY {
        // The name is also the first wake word.
        match relay_core::home::set_name(&settings, &args[1..].join(" ")) {
            Ok(names) => println!("{key}={}   (wake words: {names})", args[1..].join(" ").trim()),
            Err(e) => { println!("NOT_SAVED: {e}"); std::process::exit(1) }
        }
        return;
    }
    if key == relay_core::home::FOLDER_KEY {
        match relay_core::home::set_folder(&settings, &args[1..].join(" ")) {
            Ok(()) => println!("{key}={}", relay_core::home::Home::read(&settings, &home()).folder.display()),
            Err(why) => { println!("NOT_SAVED: {why}"); std::process::exit(64) }
        }
        return;
    }
    if key == "remote_name" {
        let wanted = args[1..].join(" ");
        let _ = settings.set(key, if wanted == "none" { "" } else { wanted.trim() });
        println!("{key}={wanted}");
        return;
    }
    if key == "mac_ask" && argument(1) == "always" {
        // Besides on and off: also while Claude's own window is in front.
        let _ = settings.set(key, "always");
        println!("{key}=always");
        return;
    }
    if key == "ask_handover" {
        let wanted = argument(1);
        if wanted != "never" && !wanted.parse::<u64>().is_ok_and(|s| s > 0) {
            println!("usage: droidctl config ask_handover SECONDS|never");
            std::process::exit(64);
        }
        let _ = settings.set(key, wanted);
        println!("{key}={wanted}");
        return;
    }
    if key == "ears_mode" {
        if !["session", "own"].contains(&argument(1)) {
            println!("usage: droidctl config ears_mode session|own");
            std::process::exit(64);
        }
    } else if !relay_core::settings::SWITCHES.iter().any(|s| s.key == key) {
        println!("usage: droidctl config [notifications|autostart|yesno|working|mac_sounds|mac_notch|mac_ask|remote_receive|voice_banner|voice_speak|home_session|home_resume|reminders_sound|reminders_tell_home|updates on|off] | ears_mode session|own | home_name NAME | home_folder PATH | update_feed https://ADDRESS|none");
        std::process::exit(64);
    } else if !["on", "off"].contains(&argument(1)) {
        println!("usage: droidctl config {key} on|off");
        std::process::exit(64);
    }
    let _ = settings.set(key, argument(1));
    // Asking for autostart again clears the note that starting from here does not work.
    if key == "autostart" && argument(1) == "on" { let _ = std::fs::remove_file(home().join("bluetooth-blocked")); }
    println!("{key}={}", argument(1));
}

#[cfg(test)]
mod tests {
    use super::{project_line, remind_args, route, start_args, status_after, used_words, Remind, Route, StartArgs};
    use relay_core::reminders::{Clock, Fixed, Repeat};

    #[test]
    fn remind_reads_when_then_the_text_and_its_options_anywhere() {
        let zone = Fixed(3600);
        let now = zone.time(2026, 12, 14, 10, 0, 0);
        let args = |line: &str| line.split(' ').map(String::from).collect::<Vec<_>>();
        let none = || String::new();
        let read = |list: Vec<String>| remind_args(&list, &none, now, &zone);
        let want = |at: f64, text: &str, alarm: bool, repeat: Repeat| Ok(Remind { at, text: text.into(), alarm, repeat });
        assert_eq!(read(args("in 20m stretch")), want(now + 1200.0, "stretch", false, Repeat::Never));
        assert_eq!(read(args("in 20 minutes stretch your legs")), want(now + 1200.0, "stretch your legs", false, Repeat::Never), "the longest run that reads");
        assert_eq!(read(vec!["in 2h".into(), "call the bank".into()]), want(now + 7200.0, "call the bank", false, Repeat::Never), "WHEN quoted");
        assert_eq!(read(args("at 17:30 leave --alarm")), want(zone.time(2026, 12, 14, 17, 30, 0), "leave", true, Repeat::Never));
        assert_eq!(read(args("--alarm --repeat weekdays tomorrow 9:00 stand-up")), want(zone.time(2026, 12, 15, 9, 0, 0), "stand-up", true, Repeat::Weekdays));
        assert_eq!(read(args("at 5 pm call mum")), want(zone.time(2026, 12, 14, 17, 0, 0), "call mum", false, Repeat::Never));
        assert_eq!(read(args("in 1s -- --alarm is the text")), want(now + 1.0, "--alarm is the text", false, Repeat::Never));
        // The text on standard input when none follows.
        let piped = || "  from the pipe \n".to_string();
        assert_eq!(remind_args(&args("in 5m"), &piped, now, &zone), want(now + 300.0, "from the pipe", false, Repeat::Never));
        // Refused, and why.
        assert!(read(args("in 5m")).unwrap_err().starts_with("Say what to remind of"));
        assert!(read(vec![]).unwrap_err().starts_with("usage"));
        assert!(read(args("today 9:00 standup")).unwrap_err().contains("has passed today"));
        assert!(read(args("whenever you like stretch")).unwrap_err().contains("Cannot read when"));
        assert!(read(args("in 5m stretch --repeat hourly")).unwrap_err().contains("daily, weekdays or weekly"));
        assert!(read(args("in 5m stretch --repeat")).is_err());
    }
    use relay_core::sessions::{Report, Session};

    #[test]
    fn say_goes_to_this_mac_or_through_the_computer_the_session_runs_on() {
        let session = |id: &str| Session { id: id.into(), ..Default::default() };
        let here = [session("a")];
        let others = vec![("k1".to_string(), Report { computer: "Studio".into(), at: 0.0, sessions: vec![session("b")] }),
                          ("k2".to_string(), Report { computer: "Mini".into(), at: 0.0, sessions: vec![session("c"), session("a")] })];
        assert_eq!(route(&here, &others, "a"), Some(Route::Here), "this Mac's first");
        assert_eq!(route(&here, &others, "b"), Some(Route::Computer("k1".into())));
        assert_eq!(route(&here, &others, "c"), Some(Route::Computer("k2".into())));
        assert_eq!(route(&here, &others, "gone"), None);
    }

    #[test]
    fn a_session_is_idle_at_its_start_and_after_each_turn() {
        assert_eq!(["session-start", "prompt", "tool-start", "done", "session-end"].map(status_after),
                   [Some("idle"), Some("busy"), None, Some("idle"), Some("")]);
    }

    #[test]
    fn start_reads_the_project_its_options_and_then_the_text() {
        let args = |line: &str| line.split(' ').map(String::from).collect::<Vec<_>>();
        let found = |project: &str, title: &str, on: &str, text: &str| Some(StartArgs {
            project: project.into(), title: title.into(), on: on.into(),
            text: if text.is_empty() { vec![] } else { text.split(' ').map(String::from).collect() } });
        assert_eq!(start_args(&args("shop run the tests")), found("shop", "", "", "run the tests"));
        assert_eq!(start_args(&args("shop")), found("shop", "", "", ""));
        assert_eq!(start_args(&args("--name Tests shop run them")), found("shop", "Tests", "", "run them"));
        assert_eq!(start_args(&args("shop --name Tests run them")), found("shop", "Tests", "", "run them"));
        assert_eq!(start_args(&args("shop -n Tests --on Studio")), found("shop", "Tests", "Studio", ""));
        assert_eq!(start_args(&args("shop run --name in the text")), found("shop", "", "", "run --name in the text"), "after the text begins, words are the text");
        assert_eq!(start_args(&args("shop -- --name is text")), found("shop", "", "", "--name is text"));
        assert_eq!(start_args(&args("-- /w/shop")), found("/w/shop", "", "", ""));
        assert_eq!(start_args(&[]), None);
        assert_eq!(start_args(&args("--name")), None, "an option without its value");
        assert_eq!(start_args(&args("--name Tests")), None, "no project");
    }

    #[test]
    fn a_project_is_listed_in_one_line_with_when_it_was_used() {
        let now = 1_000_000.0;
        assert_eq!([f64::MAX, 0.0, now - 120.0, now - 3.0 * 3600.0, now - 5.0 * 86400.0].map(|at| used_words(at, now)),
                   ["running now", "never", "2 min ago", "3 h ago", "5 days ago"]);
        let shop = relay_core::starting::Project { path: "/w/shop".into(), name: "shop".into(), config: String::new() };
        assert_eq!(project_line(&shop, f64::MAX, now), "shop\t/w/shop\tdefault\trunning now");
        let lab = relay_core::starting::Project { path: "/w/lab".into(), name: "lab".into(), config: "/w/.claude-work".into() };
        assert_eq!(project_line(&lab, 0.0, now), "lab\t/w/lab\twork\tnever");
    }
}

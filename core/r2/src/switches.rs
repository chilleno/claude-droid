//! The commands that need no droid: Claude's hooks, single reactions, mute and config.
//! They read the settings file and talk to whichever droid server answers on the port.

use droid_core::service::ask_running_server;
use relay_core::hooks::{decide, mac_queue_line, muted_after, reached_a_droid, Action, Hook, MacQueued, MacReaction, MacSounds, Switches, EVENTS};
use relay_core::notices::{tell_all, Notice, NoticePlace};
use relay_core::session::SessionInfo;
use relay_core::settings::Settings;
use std::io::Read;
use std::path::PathBuf;

pub(crate) fn home() -> PathBuf {
    relay_core::settings::data_home(std::path::Path::new(&std::env::var("HOME").unwrap_or_default()),
                                    std::env::var("DROID_HOME").ok().as_deref())
}
fn port() -> u16 { std::env::var("DROID_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8377) }
pub(crate) fn settings() -> Settings { Settings::new(home().join("config")) }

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

/// A droid, through the droid server on this computer: one place a notice goes.
struct DroidPlace {
    port: u16,
    /// What the server answered to the last event.
    answer: std::cell::RefCell<Option<String>>,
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
fn send(actions: Vec<Action>, session: &SessionInfo) {
    let droid = DroidPlace { port: port(), answer: Default::default() };
    let app = AppPlace { mac: MacSounds::read(&settings()) };
    // The droid is a place only where the user said there is one.
    let with_droid: [&dyn NoticePlace; 2] = [&droid, &app];
    let without: [&dyn NoticePlace; 1] = [&app];
    let places: &[&dyn NoticePlace] = if Switches::read(&settings()).droid { &with_droid } else { &without };
    for action in actions {
        match action {
            Action::Notify(event) => tell_all(places, &Notice::Event(event), session),
            Action::Working { ttl, force } => tell_all(places, &Notice::Working { ttl, force }, session),
            Action::StartServer => println!("START"),
        }
    }
}

/// True for a command handled here. `args[0]` is the command.
pub fn run(args: &[String]) -> bool {
    let argument = |index: usize| args.get(index).map(String::as_str).unwrap_or("");
    let switches = Switches::read(&settings());
    match argument(0) {
        // r2 hook EVENT   (Claude Code's JSON on standard input, when there is one)
        "hook" => {
            let name = argument(1);
            let mut text = String::new();
            let piped = unsafe { libc::isatty(libc::STDIN_FILENO) } != 1;
            if piped { let _ = std::io::stdin().read_to_string(&mut text); }
            let input: Option<serde_json::Value> = piped.then(|| serde_json::from_str(&text).unwrap_or(serde_json::Value::Null));
            // Only a session start needs to know whether a server answers, and only where
            // there is a droid.
            let server_up = name == "session-start" && switches.droid && ask_running_server(port(), "/status").is_some_and(|a| a.contains(r#""ok":true"#));
            let hook = Hook {
                name, input: input.as_ref(),
                voice_run: std::env::var("DROID_VOICE").is_ok_and(|v| !v.is_empty()),
                server_up, blocked: home().join("bluetooth-blocked").exists(),
            };
            // Only what reaches the Mac needs to know the session; reading it costs a little.
            let actions = decide(&hook, &switches);
            let session = if actions.iter().any(|a| matches!(a, Action::Notify(_))) { session_of(input.as_ref()) } else { SessionInfo::default() };
            send(actions, &session);
            settle_relayed(name, input.as_ref());
        }
        // r2 event NAME          play a reaction, unless reactions are off or it is muted
        "event" => send(switches.event(argument(1)), &SessionInfo::default()),
        // r2 working TTL [force] keep the working animation going
        "working" => send(switches.keep_working(argument(1).parse().unwrap_or(45), argument(2) == "force"), &SessionInfo::default()),
        // r2 reply TEXT          the yes / no / done reaction for a finished reply
        "reply" => send(switches.reply(argument(1)), &SessionInfo::default()),
        "mute" | "unmute" => {
            let Some(list) = muted_after(&switches.muted, argument(1), argument(0) == "mute") else {
                println!("usage: droidctl {} EVENT    (events: {})", argument(0), EVENTS.join(" "));
                std::process::exit(64);
            };
            let _ = settings().set("muted", &list.join(","));
            println!("muted events: {}", if list.is_empty() { "none".to_string() } else { list.join(",") });
        }
        // r2 ask question|permission   (Claude Code's JSON on standard input; the answer for
        // Claude Code on standard output, or nothing: then the terminal asks as usual)
        "ask" => ask(argument(1)),
        // r2 channel   this plugin's Claude Code channel (an MCP server on standard input/output)
        "channel" => crate::channel::run(),
        "remote" => remote(&args[1..]),
        // r2 device …   the phones that are a screen, a voice, ears and eyes for this Mac
        "device" => device(&args[1..]),
        // r2 sessions [ID]   the Claude Code sessions running here; with an id, what was last said
        "sessions" => sessions(argument(1)),
        "config" => config(&args[1..]),
        _ => return false,
    }
    true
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

/// `r2 sessions [ID]`: what the app's Sessions window lists, and reads of one session.
/// Only looks; a message is sent from the window.
fn sessions(id: &str) {
    use relay_core::sessions;
    let user_home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let running = sessions::local(&user_home, &home().join("asks"), sessions::ps_procs);
    if id.is_empty() {
        if running.is_empty() { println!("no Claude Code session is running") }
        let asks = relay_core::asks::pending(&home().join("asks"));
        for s in &running {
            let title = if s.info.title.is_empty() { s.info.folder() } else { s.info.title.clone() };
            println!("{}  {}  {}  {}  [{}]\n    {}", s.id, s.status, s.place, title, s.info.line(),
                     sessions::why_not(s, &asks).unwrap_or_else(|| format!("a message can be sent from Droid Ears > Claude sessions ({})", if s.channel { "through the channel" } else { "typed into iTerm2" })));
        }
        return;
    }
    let Some(session) = running.iter().find(|s| s.id == id) else { println!("no running session with that id (droidctl sessions)"); std::process::exit(1) };
    for line in sessions::recent(&session.transcript, 5) {
        println!("--- {} {}\n{}", if line.user { "you" } else { "claude" }, line.at, line.text);
    }
}

/// `r2 device …`: the devices paired with this Mac, and what Claude does with one: show
/// text on it, have it speak, take a photo with it. WHICH is a device's name, its place
/// ("kitchen", "droid") or its fingerprint; "-" or nothing means the only one that is there.
/// Droid Ears holds the connections: what is asked here is left for it.
fn device(args: &[String]) {
    use phone_link::devices;
    let argument = |index: usize| args.get(index).map(String::as_str).unwrap_or("");
    let which = |index: usize| match argument(index) { "-" => "", other => other };
    let usage = || {
        println!("usage: droidctl device list\n       droidctl device show WHICH TEXT [--title TITLE] [--seconds N]\n       droidctl device say WHICH TEXT\n       droidctl device look WHICH [back|wide|front]\n       droidctl device place WHICH PLACE\n       droidctl device follow WHICH [stop]");
        std::process::exit(64);
    };
    let home = home();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let failed = |why: String| -> ! { println!("NOT_DONE: {why}"); std::process::exit(1) };
    match argument(0) {
        "list" => {
            let all = devices::list(&home, now);
            if all.is_empty() { println!("no devices (pair one from the Droid Eyes app on a phone)") }
            for d in all {
                let able = [("camera", d.state.camera && d.look), ("microphone", d.state.microphone && d.listen), ("messages", d.state.messages)]
                    .iter().filter(|(_, on)| *on).map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
                println!("{}  {}  place: {}  {}{}", d.name, d.fingerprint, if d.place.is_empty() { "-" } else { &d.place },
                         if d.here { "there" } else { "away" },
                         if d.here { format!("  ({}{})", if able.is_empty() { "nothing switched on".into() } else { able },
                                             if d.state.front { "" } else { "; the app is not in front" }) } else { String::new() });
            }
        }
        "show" => {
            if args.len() < 3 { usage() }
            let (mut title, mut seconds, mut words) = (String::new(), 0u32, vec![]);
            let mut rest = args[2..].iter();
            while let Some(word) = rest.next() {
                match word.as_str() {
                    "--title" => title = rest.next().cloned().unwrap_or_default(),
                    "--seconds" => seconds = rest.next().and_then(|n| n.parse().ok()).unwrap_or(0),
                    _ => words.push(word.clone()),
                }
            }
            match devices::show(&home, which(1), &title, &words.join(" "), seconds) {
                Ok(name) => println!("SHOWN: on {name}."),
                Err(why) => failed(why),
            }
        }
        "say" => {
            if args.len() < 3 { usage() }
            match devices::say(&home, which(1), &args[2..].join(" ")) {
                Ok(name) => println!("SAID: {name} is saying it."),
                Err(why) => failed(why),
            }
        }
        "look" => {
            let camera = match argument(2) { "" => "back", "back" | "wide" | "front" => argument(2), _ => { usage(); "" } };
            match devices::look(&home, which(1), camera, std::time::Duration::from_secs(15)) {
                // The picture is for the one who asked: read it, then remove it.
                Ok(file) => println!("PHOTO: {}\nRead that file to see it, then delete it: photos are not kept.", file.display()),
                Err(why) => failed(why),
            }
        }
        // The droid follows the person its phone sees. Droid Ears does the steering; here it
        // is only asked for, and what came of it is told.
        "follow" => {
            let stop = matches!(argument(2), "stop" | "off");
            let device = match devices::find(&home, which(1), now) { Ok(device) => device, Err(why) => failed(why) };
            let wait = |done: &dyn Fn(&str) -> bool| {
                for _ in 0..50 {
                    let state = devices::follow_told(&home, &device.key);
                    if done(&state) { return state }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                String::new()
            };
            if stop {
                devices::follow_want(&home, &device.key, false);
                let state = wait(&|s| !s.starts_with("following"));
                println!("STOPPED: {}", if state.is_empty() { "it was not following".into() } else { state });
                return;
            }
            if !device.state.camera { failed("The camera is switched off on the device.".into()) }
            if !device.state.front { failed("The device's app is not in front: its camera cannot be used.".into()) }
            if !device.look { failed("Photos from this device are switched off on the Mac, and following needs its camera.".into()) }
            devices::follow_tell(&home, &device.key, "");
            devices::follow_want(&home, &device.key, true);
            match wait(&|s| !s.is_empty()).as_str() {
                "following" => println!("FOLLOWING: the droid follows the person {} sees. It stops by itself when it loses them, tips, or hears nothing from the phone; `droidctl device follow {} stop` stops it.", device.name, if which(1).is_empty() { "-" } else { which(1) }),
                "" => { devices::follow_want(&home, &device.key, false); failed("Droid Ears did not take it up (is it running, with the droid connected to it?).".into()) }
                ended => failed(format!("It did not start: {}.", ended.trim_start_matches("ended: "))),
            }
        }
        "place" => {
            if args.len() < 3 { usage() }
            let place = args[2..].join(" ");
            let Some(found) = devices::list(&home, now).into_iter().find(|d| d.name.eq_ignore_ascii_case(argument(1)) || d.fingerprint == argument(1)
                                                                              || (!d.place.is_empty() && d.place.eq_ignore_ascii_case(argument(1)))) else {
                failed(format!("no device is called \"{}\"", argument(1)))
            };
            if devices::set(&home, &found.key, |p| p.place = place.trim().to_string()) { println!("{} now stands: {}", found.name, place.trim()) }
            else { failed("it could not be kept".into()) }
        }
        _ => usage(),
    }
}

/// `r2 remote …`: pair with a Mac, list, forget, choose; and a receiver without the app.
fn remote(args: &[String]) {
    use pair_net::{caller, keys, receiver::Receiver};
    let argument = |index: usize| args.get(index).map(String::as_str).unwrap_or("");
    let usage = || {
        println!("usage: droidctl remote pair HOST[:PORT] CODE | list | use NAME | forget NAME | whoami | forward");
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
        // A receiver without the app, for tests: prints its port and a pairing code, then
        // serves until stopped. Questions land in the asks folder as with the app.
        "receive" => {
            let port = argument(1).parse().unwrap_or(pair_net::PORT);
            let me = keys::Identity::load_or_create(&home).expect("a key");
            let name = caller::computer_name(settings().get("remote_name").as_deref());
            let receiver = Receiver::start(&home, me, &name, port, vec![std::sync::Arc::new(relay_net::guest::Computers) as std::sync::Arc<dyn pair_net::receiver::Guest>, std::sync::Arc::new(phone_link::devices::Phones)]).expect("listening");
            println!("PORT {}", receiver.address.port());
            println!("CODE {}", receiver.open_pairing().expect("a code"));
            loop {
                std::thread::sleep(std::time::Duration::from_millis(200));
                for line in receiver.news() { println!("NEWS {line}") }
            }
        }
        _ => usage(),
    }
}

/// True while Droid Ears or Droid Link runs: its pid file names a process that is there.
pub(crate) fn app_runs() -> bool {
    ["ears.pid", "link.pid"].iter().any(|file| std::fs::read_to_string(home().join(file)).ok()
        .and_then(|text| text.trim().parse::<i32>().ok())
        .is_some_and(|pid| pid > 1 && unsafe { libc::kill(pid, 0) } == 0))
}

/// One line per ask in `asks.log`: when, what, and how it ended. When a question did not
/// show up where it was expected, this says why. The file is started afresh when it grows.
pub(crate) fn note_ask(kind: &str, outcome: &str) {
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
        // The Claude desktop app (and any program that drives Claude Code itself) shows the
        // question in its own window; nothing can be typed there, and holding it would leave
        // that window empty. It is shown there at once; the notch only announces it.
        if relay::driven_by_an_app(std::env::var("TERM_PROGRAM").ok().as_deref(), &args) {
            return note_ask(name, "left to the Claude app (it shows it at once)");
        }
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
        if let (Some(terminal), Some(tty), true) = (terminal, relay_core::typing::tty_of(claude), typeable) {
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
    // From here on it stays until the user answers it, sends it to the terminal, the app
    // goes away, or — when a hand-over time is set — that long went by with nothing done at
    // the notch: then the terminal asks.
    let handover = settings().get_or("ask_handover", "60").parse::<u64>().ok().filter(|s| *s > 0);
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
        println!("ask_handover={}   (seconds a question waits at the notch before the terminal asks; never: no limit)", settings.get_or("ask_handover", "60"));
        println!();
        on_off("remote_receive");
        println!("remote_name={}   (this computer's name for the others; none: the Mac's own name)", settings.get_or("remote_name", "none"));
        println!("mac_events={}   (which ones; chosen in Droid Ears > Settings > Droid)", relay_core::hooks::mac_events(settings.get("mac_events").as_deref()).join(","));
        println!("ears_mode={}   (session: what you say is typed into the Claude window in front; own: a separate Claude answers)", value("ears_mode", "session"));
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
        println!("usage: droidctl config [notifications|autostart|yesno|working|mac_sounds|mac_notch|mac_ask|remote_receive|voice_banner|voice_speak|updates on|off] | ears_mode session|own | update_feed https://ADDRESS|none");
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

//! The commands that need no droid: Claude's hooks, single reactions, mute and config.
//! They read the settings file and talk to whichever droid server answers on the port.

use droid_core::droid::service::ask_running_server;
use droid_core::hooks::{decide, mac_queue_line, muted_after, reached_a_droid, Action, Hook, MacQueued, MacReaction, MacSounds, Switches, EVENTS};
use droid_core::session::SessionInfo;
use droid_core::settings::Settings;
use std::io::Read;
use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::var("DROID_HOME").ok().filter(|v| !v.is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".droid-depot"))
}
fn port() -> u16 { std::env::var("DROID_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8377) }
fn settings() -> Settings { Settings::new(home().join("config")) }

/// Which session a hook belongs to: from what Claude Code gave the hook, and the session's
/// own record. Empty when there was no input (run by hand).
fn session_of(input: Option<&serde_json::Value>) -> SessionInfo {
    let home_folder = std::env::var("HOME").unwrap_or_default();
    input.map(|input| droid_core::session::from_hook(input, std::env::var("CLAUDE_CONFIG_DIR").ok().as_deref(), &home_folder))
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
    if let Ok(mut queue) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let _ = writeln!(queue, "{}", mac_queue_line(&entry));
    }
}

/// Send what was decided. Prints START when a server should be started (the caller does it).
/// A reaction that reaches no droid goes to the Mac instead, when the Mac plays that one.
fn send(actions: Vec<Action>, session: &SessionInfo) {
    let mac = MacSounds::read(&settings());
    for action in actions {
        match action {
            Action::Notify(event) => {
                let answer = ask_running_server(port(), &format!("/notify?event={event}"));
                tell_the_mac(&event, mac.reaction(&event, reached_a_droid(answer.as_deref())), session);
            }
            Action::Working { ttl, force } => {
                ask_running_server(port(), &format!("/working?on=1&ttl={ttl}{}", if force { "&force=1" } else { "" }));
                // The answer to "working" does not say whether a droid is there; the status does.
                if mac.wants("working") && !reached_a_droid(ask_running_server(port(), "/status").as_deref()) {
                    tell_the_mac("working", mac.reaction("working", false), session);
                }
            }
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
            // Only a session start needs to know whether a server answers.
            let server_up = name == "session-start" && ask_running_server(port(), "/status").is_some_and(|a| a.contains(r#""ok":true"#));
            let hook = Hook {
                name, input: input.as_ref(),
                voice_run: std::env::var("DROID_VOICE").is_ok_and(|v| !v.is_empty()),
                server_up, blocked: home().join("bluetooth-blocked").exists(),
            };
            // Only what reaches the Mac needs to know the session; reading it costs a little.
            let actions = decide(&hook, &switches);
            let session = if actions.iter().any(|a| matches!(a, Action::Notify(_))) { session_of(input.as_ref()) } else { SessionInfo::default() };
            send(actions, &session);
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
        "config" => config(&args[1..]),
        _ => return false,
    }
    true
}

/// True while Droid Ears runs: its pid file names a process that is there.
fn app_runs() -> bool {
    std::fs::read_to_string(home().join("ears.pid")).ok()
        .and_then(|text| text.trim().parse::<i32>().ok())
        .is_some_and(|pid| pid > 1 && unsafe { libc::kill(pid, 0) } == 0)
}

/// One line per ask in `asks.log`: when, what, and how it ended. When a question did not
/// show up where it was expected, this says why. The file is started afresh when it grows.
fn note_ask(kind: &str, outcome: &str) {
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
    use droid_core::asks::{self, Kind};
    let name = kind;
    let kind = match kind { "question" => Kind::Question, "permission" => Kind::Permission, _ => return };
    // on: while another app is in front (the app decides); always: every time; off: never.
    if settings().get_or("mac_ask", "on") == "off" { return note_ask(name, "switched off in Settings") }
    // A Claude the ears started themselves has nobody at a window to ask.
    if std::env::var("DROID_VOICE").is_ok_and(|v| !v.is_empty()) { return }
    let mut text = String::new();
    if unsafe { libc::isatty(libc::STDIN_FILENO) } == 1 || std::io::stdin().read_to_string(&mut text).is_err() { return }
    let Ok(input) = serde_json::from_str::<serde_json::Value>(&text) else { return note_ask(name, "what Claude Code sent could not be read") };
    if !app_runs() { return note_ask(name, "Droid Ears is not running") }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let pid = std::process::id();
    let id = format!("{}-{pid}", (now * 1000.0) as u64);
    let Some(mut item) = asks::from_hook(kind, &input, &id, pid, now) else {
        return note_ask(name, &format!("nothing to show for the tool {}", input.get("tool_name").and_then(|t| t.as_str()).unwrap_or("?")));
    };
    item.session = session_of(Some(&input));
    let dir = home().join("asks");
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
    // From here on there is no limit: the question stays until the user answers it, sends
    // it to the terminal, or the app goes away.
    let mut turns = 0u32;
    let reply = loop {
        if let Some(reply) = asks::reply(&dir, &id) { break reply }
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
            let switch = droid_core::settings::SWITCHES.iter().find(|s| s.key == key).expect("a known switch");
            println!("{key}={}   ({})", value(key, if switch.default_on { "on" } else { "off" }), switch.about);
        };
        for key in ["notifications", "autostart", "yesno", "working"] { on_off(key) }
        on_off("mac_sounds");
        on_off("mac_notch");
        on_off("mac_ask");
        println!("mac_events={}   (which ones; chosen in Droid Ears > Settings > Droid)", droid_core::hooks::mac_events(settings.get("mac_events").as_deref()).join(","));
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
        } else if droid_core::updates::feed_address(Some(wanted), "").is_empty() {
            println!("usage: droidctl config update_feed https://ADDRESS | none");
            std::process::exit(64);
        } else {
            let _ = settings.set(key, wanted);
        }
        println!("{key}={wanted}");
        return;
    }
    if key == "mac_ask" && argument(1) == "always" {
        // Besides on and off: also while Claude's own window is in front.
        let _ = settings.set(key, "always");
        println!("{key}=always");
        return;
    }
    if key == "ears_mode" {
        if !["session", "own"].contains(&argument(1)) {
            println!("usage: droidctl config ears_mode session|own");
            std::process::exit(64);
        }
    } else if !droid_core::settings::SWITCHES.iter().any(|s| s.key == key) {
        println!("usage: droidctl config [notifications|autostart|yesno|working|mac_sounds|mac_notch|mac_ask|voice_banner|voice_speak|updates on|off] | ears_mode session|own | update_feed https://ADDRESS|none");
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

//! The commands that need no droid: Claude's hooks, single reactions, mute and config.
//! They read the settings file and talk to whichever droid server answers on the port.

use droid_core::droid::service::ask_running_server;
use droid_core::hooks::{decide, muted_after, Action, Hook, Switches, EVENTS};
use droid_core::settings::Settings;
use std::io::Read;
use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::var("DROID_HOME").ok().filter(|v| !v.is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".droid-depot"))
}
fn port() -> u16 { std::env::var("DROID_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8377) }
fn settings() -> Settings { Settings::new(home().join("config")) }

/// Send what was decided. Prints START when a server should be started (the caller does it).
fn send(actions: Vec<Action>) {
    for action in actions {
        match action {
            Action::Notify(event) => { ask_running_server(port(), &format!("/notify?event={event}")); }
            Action::Working { ttl, force } => {
                ask_running_server(port(), &format!("/working?on=1&ttl={ttl}{}", if force { "&force=1" } else { "" }));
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
            send(decide(&hook, &switches));
        }
        // r2 event NAME          play a reaction, unless reactions are off or it is muted
        "event" => send(switches.event(argument(1))),
        // r2 working TTL [force] keep the working animation going
        "working" => send(switches.keep_working(argument(1).parse().unwrap_or(45), argument(2) == "force")),
        // r2 reply TEXT          the yes / no / done reaction for a finished reply
        "reply" => send(switches.reply(argument(1))),
        "mute" | "unmute" => {
            let Some(list) = muted_after(&switches.muted, argument(1), argument(0) == "mute") else {
                println!("usage: droidctl {} EVENT    (events: {})", argument(0), EVENTS.join(" "));
                std::process::exit(64);
            };
            let _ = settings().set("muted", &list.join(","));
            println!("muted events: {}", if list.is_empty() { "none".to_string() } else { list.join(",") });
        }
        "config" => config(&args[1..]),
        _ => return false,
    }
    true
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
    if key == "ears_mode" {
        if !["session", "own"].contains(&argument(1)) {
            println!("usage: droidctl config ears_mode session|own");
            std::process::exit(64);
        }
    } else if !droid_core::settings::SWITCHES.iter().any(|s| s.key == key) {
        println!("usage: droidctl config [notifications|autostart|yesno|working|voice_banner|voice_speak|updates on|off] | ears_mode session|own | update_feed https://ADDRESS|none");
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

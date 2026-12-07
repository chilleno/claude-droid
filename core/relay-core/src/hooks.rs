//! What the droid does when something happens in Claude Code: which hook event plays which
//! reaction, the yes / no reading of a finished reply, and the switches that turn reactions
//! off. No network here — [`decide`] says what to send, the caller sends it.

use crate::settings::Settings;
use serde_json::Value;

/// Every reaction that can be muted one by one.
pub const EVENTS: &[&str] = &[
    "done", "yes", "no", "permission", "question", "idle", "hello", "goodbye", "connect", "prompt", "error",
    "agent-start", "agent-done", "compact", "working", "listening", "heard", "unheard",
];

/// The reactions the Mac itself can play as a sound when no droid is there to do it. The
/// three that belong to dictation are left out — a beep while the microphone is open would
/// be recorded — and so is "connect", which is about the droid.
pub const MAC_EVENTS: &[&str] = &[
    "done", "yes", "no", "permission", "question", "idle", "hello", "goodbye", "prompt", "error",
    "agent-start", "agent-done", "compact", "working",
];

/// What the Mac plays unless told otherwise: Claude has finished, or is waiting for you.
/// What happens while Claude works is fun from a droid and noise from a laptop.
pub const MAC_DEFAULT: &[&str] = &["done", "yes", "no", "permission", "question", "idle"];

/// What this Mac does itself for a reaction: a sound when no droid took it, and a small
/// droid that looks out of the top of the screen (the notch, where there is one).
pub struct MacSounds {
    /// `mac_sounds`: the sound.
    pub on: bool,
    /// `mac_notch`: the droid at the top of the screen.
    pub notch: bool,
    pub events: Vec<String>,
}

/// What the Mac does for one reaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MacReaction {
    pub sound: bool,
    pub notch: bool,
}

impl MacSounds {
    /// `mac_sounds` on|off (on unless set), `mac_events` a list; never set: the default list.
    /// A list that was set and is empty means "none".
    pub fn read(settings: &Settings) -> Self {
        Self {
            on: settings.get_or("mac_sounds", "on") == "on",
            notch: settings.get_or("mac_notch", "on") == "on",
            events: mac_events(settings.get("mac_events").as_deref()),
        }
    }
    pub fn wants(&self, event: &str) -> bool { self.on && self.events.iter().any(|e| e == event) }

    /// What to do on the Mac for a reaction that did or did not reach a droid. The sound is
    /// only for when no droid made one. The droid at the top of the screen shows either way:
    /// it is seen, not heard. "working" comes many times a minute and never shows there.
    pub fn reaction(&self, event: &str, reached_droid: bool) -> MacReaction {
        let chosen = self.events.iter().any(|e| e == event);
        MacReaction { sound: self.on && chosen && !reached_droid, notch: self.notch && chosen && event != "working" }
    }
}

/// The events in a `mac_events` setting; never set: the default list. What the Mac has no
/// sound for is dropped.
pub fn mac_events(setting: Option<&str>) -> Vec<String> {
    match setting {
        Some(list) => list.split(',').filter(|e| MAC_EVENTS.contains(e)).map(String::from).collect(),
        None => MAC_DEFAULT.iter().map(|e| e.to_string()).collect(),
    }
}

/// The `mac_events` list after one event is switched on or off, in the order of
/// [`MAC_EVENTS`]. None for an event the Mac has no sound for.
pub fn mac_events_after(events: &[String], event: &str, on: bool) -> Option<Vec<String>> {
    if !MAC_EVENTS.contains(&event) { return None }
    Some(MAC_EVENTS.iter().filter(|e| if **e == event { on } else { events.iter().any(|have| have == *e) })
        .map(|e| e.to_string()).collect())
}

/// One reaction for Droid Ears to do on the Mac, as a line of the queue file the hook writes
/// and the app reads: when, which reaction, the sound and/or the droid at the notch, and
/// which session it came from.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MacQueued {
    pub at: f64,
    pub event: String,
    pub sound: bool,
    pub notch: bool,
    #[serde(default)]
    pub session: crate::session::SessionInfo,
}

/// The queue line for one reaction.
pub fn mac_queue_line(entry: &MacQueued) -> String { serde_json::to_string(entry).unwrap_or_default() }

/// What is in a queue file and still fresh (less than five seconds old: nothing happens
/// late). Lines that cannot be read, or name an event that is not a word, are left out.
pub fn mac_queue_read(text: &str, now: f64) -> Vec<MacQueued> {
    text.lines().filter_map(|line| serde_json::from_str::<MacQueued>(line).ok())
        .filter(|entry| (now - entry.at).abs() < 5.0 && !entry.event.is_empty()
                && entry.event.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
        .collect()
}

/// True when an answer of the droid server means a droid took the reaction: there was an
/// answer, and it does not say that no droid is connected.
pub fn reached_a_droid(answer: Option<&str>) -> bool {
    answer.is_some_and(|text| !text.contains(r#""connected":false"#))
}

/// Something to ask of the droid server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Play the reaction for this event: `/notify?event=…`
    Notify(String),
    /// Claude is busy for about this many seconds: `/working?on=1&ttl=…`; `force` starts it
    /// even right after a turn ended.
    Working { ttl: u32, force: bool },
    /// No server is running and one may be started.
    StartServer,
}

/// yes / no / done for a reply, by the first word(s) of its first line.
pub fn classify(reply: &str) -> &'static str {
    let line = reply.split('\n').next().unwrap_or("").to_lowercase();
    // drop markdown and punctuation in front of the first word
    let text = line.trim_start_matches(|c: char| !c.is_alphabetic());
    if ["not possible", "cannot", "can't", "can not", "no se puede"].iter().any(|start| text.starts_with(start)) {
        return "no";
    }
    let first: String = text.chars().take_while(|c| c.is_alphabetic()).collect();
    match first.as_str() {
        "yes" | "yep" | "yeah" | "sí" | "correct" | "exactly" | "affirmative" | "claro" | "correcto" => "yes",
        "no" | "nope" | "negative" | "incorrect" | "incorrecto" => "no",
        _ => "done",
    }
}

/// The switches, read from the settings file.
pub struct Switches {
    /// The user said this computer has a droid. Off (as it is until they say so), nothing
    /// here asks for a droid server and nothing is sent to one.
    pub droid: bool,
    pub notifications: bool,
    pub working: bool,
    pub yesno: bool,
    pub autostart: bool,
    pub muted: Vec<String>,
}

impl Switches {
    pub fn read(settings: &Settings) -> Self {
        let on = |key: &str| settings.get_or(key, "on") == "on";
        Self {
            droid: settings.get_or("droid", "off") == "on",
            notifications: on("notifications"),
            working: on("working"),
            yesno: on("yesno"),
            autostart: on("autostart"),
            muted: settings.get_or("muted", "").split(',').filter(|e| !e.is_empty()).map(String::from).collect(),
        }
    }
    pub fn is_muted(&self, event: &str) -> bool { self.muted.iter().any(|e| e == event) }

    /// The reaction for an event — unless reactions are off or this one is muted.
    pub fn event(&self, event: &str) -> Vec<Action> {
        if self.notifications && !self.is_muted(event) { vec![Action::Notify(event.to_string())] } else { vec![] }
    }

    /// Keep the working animation going for `ttl` more seconds — unless it is switched off.
    pub fn keep_working(&self, ttl: u32, force: bool) -> Vec<Action> {
        if self.notifications && self.working && !self.is_muted("working") { vec![Action::Working { ttl, force }] } else { vec![] }
    }

    /// The reaction for a finished reply: yes, no or done by its first words, when that
    /// reading is on and the result is not muted.
    pub fn reply(&self, text: &str) -> Vec<Action> {
        let mut event = classify(text);
        if self.is_muted(event) { event = "done" }
        self.event(event)
    }
}

/// What a hook call knows.
pub struct Hook<'a> {
    /// session-start, session-end, prompt, tool-start, tool-end, working, question, error,
    /// agent-start, agent-done, compact, done, notification, attention
    pub name: &'a str,
    /// The JSON Claude Code passes on standard input; `None` when there was none (run by hand).
    pub input: Option<&'a Value>,
    /// This Claude run was started by the ears ("own" mode): it reports back by itself, so
    /// its hooks only keep the working animation going.
    pub voice_run: bool,
    /// A droid server answers.
    pub server_up: bool,
    /// Starting a server from here is known not to work (no Bluetooth permission).
    pub blocked: bool,
}

fn field<'a>(input: Option<&'a Value>, key: &str) -> Option<&'a Value> { input.and_then(|v| v.get(key)) }

/// What to do for one hook call. A turn the user interrupts sends no "finished" event, so the
/// working animation is only ever renewed for a short while and must run out by itself.
pub fn decide(hook: &Hook, switches: &Switches) -> Vec<Action> {
    if hook.voice_run {
        return match hook.name {
            "tool-start" => switches.keep_working(90, false),
            "tool-end" | "working" => switches.keep_working(45, false),
            _ => vec![],
        };
    }
    match hook.name {
        "session-start" => {
            if hook.server_up { switches.event("hello") }
            // A droid server is started only where the user said there is a droid.
            else if switches.droid && switches.autostart && !hook.blocked { vec![Action::StartServer] }
            else { vec![] }
        }
        "session-end" => switches.event("goodbye"),
        "prompt" => {
            let mut actions = switches.event("prompt");
            actions.extend(switches.keep_working(45, true));
            actions
        }
        "tool-start" => switches.keep_working(90, false), // a tool may run for a while
        "tool-end" | "working" => switches.keep_working(45, false),
        "question" => switches.event("question"),
        "error" => {
            // A tool call failed, or the turn died on an API error. Not when the user interrupted.
            let interrupted = matches!(field(hook.input, "is_interrupt"), Some(Value::Bool(true)))
                || field(hook.input, "is_interrupt").and_then(Value::as_str) == Some("true");
            if interrupted { vec![] } else { switches.event("error") }
        }
        "agent-start" | "agent-done" | "compact" => switches.event(hook.name),
        "done" => match (switches.yesno, field(hook.input, "last_assistant_message").and_then(Value::as_str)) {
            (true, Some(reply)) => switches.reply(reply),
            // Reading is on but the message is missing: nothing to read, so it is a plain "done".
            (true, None) if hook.input.is_some() => switches.reply(""),
            _ => switches.event("done"),
        },
        "notification" => match field(hook.input, "notification_type").and_then(Value::as_str) {
            // What kind of "Claude needs you" is it?
            Some("permission_prompt") => switches.event("permission"),
            Some("idle_prompt") => switches.event("idle"),
            Some("elicitation_dialog" | "agent_needs_input") => switches.event("question"),
            _ => vec![],
        },
        "attention" => switches.event("attention"),
        _ => vec![],
    }
}

/// `mute EVENT` / `unmute EVENT`: the new list, or None for an event that does not exist.
pub fn muted_after(muted: &[String], event: &str, mute: bool) -> Option<Vec<String>> {
    if !EVENTS.contains(&event) { return None }
    let mut list: Vec<String> = muted.iter().filter(|e| *e != event).cloned().collect();
    if mute { list.push(event.to_string()) }
    Some(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// With a droid, as these tests were written; `no_droid` is the other case.
    fn switches(notifications: bool, working: bool, yesno: bool, autostart: bool, muted: &[&str]) -> Switches {
        Switches { droid: true, notifications, working, yesno, autostart, muted: muted.iter().map(|s| s.to_string()).collect() }
    }
    fn no_droid() -> Switches { Switches { droid: false, ..all_on() } }
    fn all_on() -> Switches { switches(true, true, true, true, &[]) }
    fn hook<'a>(name: &'a str, input: Option<&'a Value>) -> Hook<'a> {
        Hook { name, input, voice_run: false, server_up: true, blocked: false }
    }
    fn notify(event: &str) -> Vec<Action> { vec![Action::Notify(event.into())] }

    #[test]
    fn the_mac_plays_finished_and_needs_you_unless_told_otherwise() {
        let dir = std::env::temp_dir().join(format!("droid-core-mac-sounds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config");
        let _ = std::fs::remove_file(&file);
        let settings = Settings::new(file);
        // Nothing set: on, with the default list.
        let mac = MacSounds::read(&settings);
        for event in ["done", "yes", "no", "permission", "question", "idle"] { assert!(mac.wants(event), "{event}") }
        for event in ["working", "prompt", "agent-start", "compact", "error", "listening", "nonsense"] { assert!(!mac.wants(event), "{event}") }
        // A list that was set is taken as it is; what the Mac has no sound for is dropped.
        settings.set("mac_events", "error,listening,working,made-up").unwrap();
        let mac = MacSounds::read(&settings);
        assert_eq!(mac.events, vec!["error", "working"]);
        assert!(mac.wants("working") && !mac.wants("done"));
        // Set and empty: none at all.
        settings.set("mac_events", "").unwrap();
        assert!(!MacSounds::read(&settings).wants("done"));
        // The switch for all of them.
        settings.set("mac_events", "done,working").unwrap();
        // With a droid: no sound from the Mac, but the droid at the top of the screen shows.
        let mac = MacSounds::read(&settings);
        assert_eq!(mac.reaction("done", true), MacReaction { sound: false, notch: true });
        assert_eq!(mac.reaction("done", false), MacReaction { sound: true, notch: true });
        assert_eq!(mac.reaction("working", false), MacReaction { sound: true, notch: false });
        assert_eq!(mac.reaction("error", false), MacReaction { sound: false, notch: false });
        settings.set("mac_sounds", "off").unwrap();
        assert!(!MacSounds::read(&settings).wants("done"));
        assert_eq!(MacSounds::read(&settings).reaction("done", false), MacReaction { sound: false, notch: true });
        settings.set("mac_notch", "off").unwrap();
        assert_eq!(MacSounds::read(&settings).reaction("done", false), MacReaction { sound: false, notch: false });
    }

    #[test]
    fn switching_one_mac_sound_keeps_the_others_and_their_order() {
        let have: Vec<String> = ["question", "done"].iter().map(|e| e.to_string()).collect();
        assert_eq!(mac_events_after(&have, "error", true).unwrap(), vec!["done", "question", "error"]);
        assert_eq!(mac_events_after(&have, "done", false).unwrap(), vec!["question"]);
        assert_eq!(mac_events_after(&have, "done", true).unwrap(), vec!["done", "question"]);
        assert_eq!(mac_events_after(&have, "listening", true), None);
        assert_eq!(mac_events_after(&have, "nonsense", true), None);
    }

    #[test]
    fn the_queue_carries_the_session_and_keeps_only_fresh_lines() {
        let session = crate::session::SessionInfo { title: "Checkout".into(), cwd: "/a/shop".into(), branch: "main".into(), model: "Opus 5.5".into(), profile: String::new(), computer: String::new() };
        let fresh = MacQueued { at: 100.0, event: "question".into(), sound: true, notch: true, session: session.clone() };
        let old = MacQueued { at: 10.0, event: "done".into(), sound: true, notch: false, session: Default::default() };
        let odd = MacQueued { at: 100.0, event: "rm -rf".into(), sound: true, notch: true, session: Default::default() };
        let text = [mac_queue_line(&old), "100.000 done sound notch".into(), mac_queue_line(&fresh), mac_queue_line(&odd), String::new()].join("\n");
        assert_eq!(mac_queue_read(&text, 101.0), vec![fresh]);
        assert!(mac_queue_read("", 1.0).is_empty());
    }

    #[test]
    fn a_reaction_reached_a_droid_only_when_one_is_connected() {
        assert!(reached_a_droid(Some(r#"{"ok":true,"event":"done"}"#)));
        assert!(reached_a_droid(Some(r#"{"ok":true,"skipped":"cooldown"}"#)));
        assert!(!reached_a_droid(Some(r#"{"connected":false,"error":"droid not connected: turn it on, with its remote off","ok":false}"#)));
        assert!(!reached_a_droid(None));
    }

    /// tests/data/reply-classes.json holds what droidctl's Bash classifier answered (0.8.7).
    #[test]
    fn classify_matches_the_bash_one() {
        let cases: Value = serde_json::from_str(include_str!("../tests/data/reply-classes.json")).unwrap();
        let cases = cases.as_array().unwrap();
        assert!(cases.len() > 50);
        for case in cases {
            assert_eq!(classify(case["reply"].as_str().unwrap()), case["class"].as_str().unwrap(), "reply {:?}", case["reply"]);
        }
    }

    #[test]
    fn every_hook_event_plays_its_reaction() {
        let s = all_on();
        assert_eq!(decide(&hook("session-start", None), &s), notify("hello"));
        assert_eq!(decide(&hook("session-end", None), &s), notify("goodbye"));
        assert_eq!(decide(&hook("prompt", None), &s), vec![Action::Notify("prompt".into()), Action::Working { ttl: 45, force: true }]);
        assert_eq!(decide(&hook("tool-start", None), &s), vec![Action::Working { ttl: 90, force: false }]);
        assert_eq!(decide(&hook("tool-end", None), &s), vec![Action::Working { ttl: 45, force: false }]);
        assert_eq!(decide(&hook("working", None), &s), vec![Action::Working { ttl: 45, force: false }]);
        for same in ["question", "agent-start", "agent-done", "compact", "attention", "error"] {
            assert_eq!(decide(&hook(same, None), &s), notify(same), "{same}");
        }
        assert_eq!(decide(&hook("made-up", None), &s), vec![]);
    }

    #[test]
    fn a_finished_reply_is_read_for_yes_and_no() {
        let s = all_on();
        let yes = json!({"last_assistant_message": "Yes, it works.\nMore text."});
        let no = json!({"last_assistant_message": "No — it fails."});
        let plain = json!({"last_assistant_message": "I updated the file."});
        assert_eq!(decide(&hook("done", Some(&yes)), &s), notify("yes"));
        assert_eq!(decide(&hook("done", Some(&no)), &s), notify("no"));
        assert_eq!(decide(&hook("done", Some(&plain)), &s), notify("done"));
        assert_eq!(decide(&hook("done", Some(&json!({}))), &s), notify("done"));
        assert_eq!(decide(&hook("done", None), &s), notify("done"), "run by hand: no reply to read");
        // Reading switched off, or the result muted: a plain "done".
        assert_eq!(decide(&hook("done", Some(&yes)), &switches(true, true, false, true, &[])), notify("done"));
        assert_eq!(decide(&hook("done", Some(&yes)), &switches(true, true, true, true, &["yes"])), notify("done"));
        assert_eq!(decide(&hook("done", Some(&plain)), &switches(true, true, true, true, &["done"])), vec![]);
    }

    #[test]
    fn needs_you_notifications_by_kind() {
        let s = all_on();
        for (kind, event) in [("permission_prompt", "permission"), ("idle_prompt", "idle"), ("elicitation_dialog", "question"), ("agent_needs_input", "question")] {
            assert_eq!(decide(&hook("notification", Some(&json!({"notification_type": kind}))), &s), notify(event));
        }
        assert_eq!(decide(&hook("notification", Some(&json!({"notification_type": "other"}))), &s), vec![]);
        assert_eq!(decide(&hook("notification", None), &s), vec![]);
    }

    #[test]
    fn an_interrupt_by_the_user_is_not_an_error() {
        let s = all_on();
        assert_eq!(decide(&hook("error", Some(&json!({"is_interrupt": true}))), &s), vec![]);
        assert_eq!(decide(&hook("error", Some(&json!({"is_interrupt": "true"}))), &s), vec![]);
        assert_eq!(decide(&hook("error", Some(&json!({"is_interrupt": false}))), &s), notify("error"));
        assert_eq!(decide(&hook("error", Some(&json!({}))), &s), notify("error"));
    }

    #[test]
    fn the_switches_turn_things_off() {
        let off = switches(false, true, true, true, &[]);
        for name in ["session-end", "prompt", "tool-start", "done", "error", "question"] {
            assert_eq!(decide(&hook(name, None), &off), vec![], "{name} with notifications off");
        }
        let no_working = switches(true, false, true, true, &[]);
        assert_eq!(decide(&hook("prompt", None), &no_working), notify("prompt"));
        assert_eq!(decide(&hook("tool-start", None), &no_working), vec![]);
        let muted = switches(true, true, true, true, &["prompt", "working"]);
        assert_eq!(decide(&hook("prompt", None), &muted), vec![]);
        assert_eq!(decide(&hook("tool-end", None), &muted), vec![]);
        assert_eq!(decide(&hook("error", None), &muted), notify("error"));
    }

    #[test]
    fn a_session_start_without_a_server_starts_one_when_allowed() {
        let down = |blocked| Hook { name: "session-start", input: None, voice_run: false, server_up: false, blocked };
        assert_eq!(decide(&down(false), &all_on()), vec![Action::StartServer]);
        assert_eq!(decide(&down(true), &all_on()), vec![]);
        assert_eq!(decide(&down(false), &switches(true, true, true, false, &[])), vec![]);
        // Starting does not depend on the reactions being on.
        assert_eq!(decide(&down(false), &switches(false, true, true, true, &[])), vec![Action::StartServer]);
    }

    #[test]
    fn where_nobody_said_there_is_a_droid_no_server_is_ever_asked_for() {
        // Every hook there is, with everything else switched on, a server running or not.
        let names = ["session-start", "session-end", "prompt", "tool-start", "tool-end", "working", "question", "error",
                     "agent-start", "agent-done", "compact", "done", "notification", "attention"];
        for name in names {
            for server_up in [false, true] {
                let hook = Hook { name, input: None, voice_run: false, server_up, blocked: false };
                assert!(!decide(&hook, &no_droid()).contains(&Action::StartServer), "{name}, server up: {server_up}");
            }
        }
        // What Claude does is still told: the app shows it and makes its own sound.
        assert_eq!(decide(&hook("done", None), &no_droid()), vec![Action::Notify("done".into())]);
    }

    #[test]
    fn a_run_started_by_the_ears_only_keeps_the_animation_going() {
        let voice = |name| Hook { name, input: None, voice_run: true, server_up: true, blocked: false };
        assert_eq!(decide(&voice("tool-start"), &all_on()), vec![Action::Working { ttl: 90, force: false }]);
        assert_eq!(decide(&voice("tool-end"), &all_on()), vec![Action::Working { ttl: 45, force: false }]);
        for name in ["done", "prompt", "session-start", "error", "notification"] {
            assert_eq!(decide(&voice(name), &all_on()), vec![], "{name}");
        }
    }

    #[test]
    fn muting_and_unmuting() {
        let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(muted_after(&[], "prompt", true), Some(list(&["prompt"])));
        assert_eq!(muted_after(&list(&["prompt", "working"]), "prompt", true), Some(list(&["working", "prompt"])));
        assert_eq!(muted_after(&list(&["prompt", "working"]), "prompt", false), Some(list(&["working"])));
        assert_eq!(muted_after(&list(&["working"]), "prompt", false), Some(list(&["working"])));
        assert_eq!(muted_after(&[], "not-an-event", true), None);
    }

    #[test]
    fn switches_come_from_the_settings_file() {
        let dir = std::env::temp_dir().join(format!("droid-core-hooks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let settings = Settings::new(dir.join("config"));
        let s = Switches::read(&settings);
        assert!(s.notifications && s.working && s.yesno && s.autostart && s.muted.is_empty(), "the reactions are on by default");
        assert!(!s.droid, "but there is no droid until the user says so");
        std::fs::write(dir.join("config"), "droid=on\n").unwrap();
        assert!(Switches::read(&settings).droid);
        std::fs::write(dir.join("config"), "notifications=off\nyesno=off\nmuted=prompt,working\nworking=\n").unwrap();
        let s = Switches::read(&settings);
        assert!(!s.notifications && !s.yesno && s.autostart);
        assert!(s.working, "an empty value means the default");
        assert_eq!(s.muted, vec!["prompt", "working"]);
    }
}

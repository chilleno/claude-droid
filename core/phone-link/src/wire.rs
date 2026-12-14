//! What a Mac and a phone say to each other. The phone is a screen, a speaker, a microphone
//! and a camera for the Mac; it keeps one connection open, says `Device` first, and from
//! then on both sides send as things happen. Inside the encrypted connection each message
//! is JSON.

use relay_core::asks::{Ask, Reply};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Message {
    /// To the device: a question or a permission of Claude's to show, and one to take off
    /// the screen. From the device: what the user decided there.
    Ask { ask: Ask },
    Cancel { id: String },
    Reply { id: String, reply: Reply },
    /// "Still there?" — and the answer to it.
    Ping,
    Pong,
    /// The Mac will not take this, and why.
    Refused { reason: String },

    /// From the device: what it is and what it may be used for. First, and on every change.
    Device { state: DeviceState },
    /// To the device: text to show, for `seconds` (0: until something else is shown).
    /// `notice`: what it tells of ("done", "idle", "error", "question", "permission",
    /// "info"): a passing notice, shown for a moment over the screen and not in its place;
    /// empty: text to read, shown in place of the home screen. `session`: Claude Code's id
    /// of the session it is about, when known (a tap on the notice opens it). A device
    /// older than these fields shows a notice as text to read.
    Show { id: String, title: String, text: String, #[serde(default)] seconds: u32,
           #[serde(default, skip_serializing_if = "String::is_empty")] notice: String,
           #[serde(default, skip_serializing_if = "String::is_empty")] session: String },
    /// To the device: say this aloud, with its own voice.
    Speak { id: String, text: String },
    /// To a device that plays the Mac's voice (`DeviceState::plays`): `Speak`'s words as
    /// sound made on the Mac, one piece after another from `index` 0: 16-bit mono at `rate`
    /// (hex). `last`: nothing more of it comes (it may be empty). When the Mac cannot make
    /// it, a `Speak` with the words not yet sent follows instead, for the device's own voice.
    Voice { id: String, index: u32, last: bool, #[serde(default)] rate: u32, data: String },
    /// To the device: take one photo now. `camera`: "back", "wide" or "front".
    Look { id: String, #[serde(default)] camera: String },
    /// To the device: what the Mac understood of what is being said, to show meanwhile.
    Words { id: String, text: String },
    /// From the device: it showed or said it (`problem` empty), or could not, and why.
    Done { id: String, #[serde(default)] problem: String },
    /// From the device: a piece of the photo asked for with `Look` (hex), in order.
    PhotoPart { id: String, index: u32, last: bool, data: String },
    /// From the device: its name was said (`id` is new); the sound after it follows, as
    /// 16 kHz 16-bit mono (hex), until `HeardEnd`.
    Heard { id: String },
    Sound { id: String, data: String },
    HeardEnd { id: String },
    /// From the device: its Talk button was pressed (`id` is new). Sound follows as after
    /// `Heard`, until `HeardEnd`; the words are wanted back, to be read there before they
    /// are sent anywhere.
    Dictate { id: String },
    /// To the device: what the Mac understood of a `Dictate`, or why it understood nothing.
    Dictated { id: String, #[serde(default)] text: String, #[serde(default)] problem: String },
    /// From the device on the droid, while following: where the person is. `bearing` in
    /// degrees (0 ahead, positive to the right), `distance` in metres (0: not known),
    /// `sure` from 0 to 1 (0: nobody seen).
    Target { bearing: f32, distance: f32, sure: f32 },
    /// From the device on the droid: where it is since it started (metres), which way it
    /// points (degrees), and how far it leans (degrees from upright).
    Pose { x: f32, y: f32, heading: f32, tilt: f32 },
    /// To the device: start or stop finding the person to follow.
    Follow { on: bool },
    /// To the device: send, or stop sending, what its camera sees, for the window on the Mac
    /// that shows it. The device's screen says so while it does. Pictures only ever go this
    /// way, from a device to the Mac it paired with: there is no message that carries one to
    /// a device.
    Watch { on: bool },
    /// From the device, while watched: one small picture (a JPEG, hex) and, while it
    /// follows, the box around the person (x, y, width, height; 0 to 1, from the top left;
    /// empty: nobody).
    View { data: String, #[serde(default)] person: Vec<f32> },
    /// From the device: someone there stopped the watching. The Mac no longer wants it.
    Unwatch,
    /// To the device: the Claude sessions on the Mac it may talk to, at the start and
    /// whenever they change. Empty when talking from this device is switched off.
    /// `home`: the home session's name while it is switched on on the Mac, also while it is
    /// not running (then no session of the list is `home`); empty while it is off, while
    /// talking from this device is off, or from an older Mac (which marks it only in the list).
    /// `relays`: this Mac passes a `Tell` with `relay` on (false: an older one, which would
    /// hand the words to the home session as they are; the phone offers no pick then).
    /// `terminal`: this Mac runs the home session in a terminal of its own, which the phone
    /// can show (`TermOpen`); false: an older Mac, and the phone shows its conversation only.
    /// `lenses`: this Mac rewrites what is written for the home session with lenses
    /// (`Rewrite`, `relay_core::lenses`); false: an older one, and the phone offers none.
    /// `reminders`: this Mac rings the home session's reminders and takes `ReminderDo` and
    /// `TaskDone`; false: an older one, and the phone offers neither.
    Sessions { sessions: Vec<SessionBrief>, #[serde(default)] home: String, #[serde(default)] relays: bool,
               #[serde(default, skip_serializing_if = "std::ops::Not::not")] terminal: bool,
               #[serde(default, skip_serializing_if = "std::ops::Not::not")] lenses: bool,
               #[serde(default, skip_serializing_if = "std::ops::Not::not")] reminders: bool },
    /// To a device that said it knows reminders (`DeviceState::reminders`), at the start and
    /// whenever it changes: the home session's next reminder (its text and when, seconds
    /// since 1970; empty: none), those ringing now (an alarm among them is shown as a card
    /// that stays until it is answered, here or anywhere), and the open tasks of its
    /// tasks.md. A reminder that rings also comes as a `Show` with the notice "reminder" or
    /// "alarm", which an older phone shows as a passing notice.
    Reminders { #[serde(default)] next: String, #[serde(default)] next_at: f64, #[serde(default)] ringing: Vec<ReminderBrief>,
                #[serde(default)] tasks: Vec<String> },
    /// From the device: Done ("done") or Snooze ("snooze", for `minutes`; 0: ten) on a
    /// reminder that rings, by its id. Only to a Mac that said `reminders`.
    ReminderDo { id: String, action: String, #[serde(default)] minutes: u32 },
    /// From the device: an open task of the home session's tasks.md ticked there, by its text.
    TaskDone { task: String },
    /// From the device: text written there for one session (`id` is new each time).
    /// `relay`: written in the home session's conversation (`session`) for another session,
    /// by its id: the Mac wraps it so that the home session passes it on
    /// (`relay_core::home::relay_request`); empty: for `session` itself.
    /// `language`, `expert`: the lenses that rewrote `text` (their ids; empty: none), which
    /// the Mac notes after it (`relay_core::lenses::marked`) for the conversations to show.
    Tell { id: String, session: String, text: String, #[serde(default)] relay: String,
           #[serde(default, skip_serializing_if = "String::is_empty")] language: String,
           #[serde(default, skip_serializing_if = "String::is_empty")] expert: String },
    /// From the device: rewrite `text` with these lenses (ids; "off" or empty: that row is
    /// off) before it is sent (`id` is new each time). Only to a Mac that said `lenses`.
    Rewrite { id: String, text: String, #[serde(default)] language: String, #[serde(default)] expert: String },
    /// To the device: what came of a `Rewrite`: the text after the language lens (empty
    /// without one) and the text to send; or, in `error`, why nothing came of it (the
    /// device still has the words, and offers to send them as they were).
    Rewritten { id: String, #[serde(default)] language: String, #[serde(default, rename = "final")] last: String,
                #[serde(default)] error: String },
    /// To the device: what became of a `Tell`: the session it went to, or why it did not.
    /// `waits`: Claude was working there, so it waits on the Mac and goes once it is idle.
    Told { id: String, #[serde(default)] session: String, #[serde(default)] problem: String, #[serde(default)] waits: bool },
    /// From the device: the session whose conversation it shows now ("": none any more).
    Open { session: String },
    /// To the device, while a session is open there: what was last said in it, oldest
    /// first, whenever it changes.
    Lines { session: String, lines: Vec<relay_core::sessions::Line> },
    /// From the device: the session that what is said aloud goes to ("": the Mac chooses).
    Choose { session: String },
    /// To the device: the names it answers to (the same as the Mac's), at the start and
    /// whenever they change; and how long a quiet ends what is said after the name, in
    /// seconds (the Mac's own pause; 0: not told, an older Mac).
    Names { names: Vec<String>, #[serde(default)] pause: f32 },
    /// From the device: the folders a new session can be started in are wanted.
    WantFolders,
    /// To the device: the Mac's recent project folders, newest first; or none, and why.
    Folders { folders: Vec<relay_core::starting::Project>, #[serde(default)] problem: String },
    /// From the device: start a new session in this folder (one of `Folders`, by its path;
    /// nothing else is opened), and give it `text` first when there is any (`id` is new
    /// each time).
    Start { id: String, folder: String, #[serde(default)] text: String },
    /// To the device: what became of a `Start`: the new session (its id, once Claude runs,
    /// and its folder's name), or why there is none.
    Started { id: String, #[serde(default)] session: String, #[serde(default)] title: String, #[serde(default)] problem: String },
    /// From the device: where Apple delivers notifications to its app (the token Apple gave
    /// it, hex), and whether the app was built for Apple's development service (`sandbox`).
    /// Sent at every connection and whenever it changes; an empty token: it wants none. The
    /// Mac uses it to tell the phone what Claude did while the app is not in front.
    PushToken { token: String, #[serde(default)] sandbox: bool },
    /// From the device: show it the home session's terminal, at this size (sent again when
    /// the size changes). The Mac answers with all of the screen it kept (`TermOutput` with
    /// `reset`), then what comes, while the device has it open.
    TermOpen { cols: u16, rows: u16 },
    /// From the device: the terminal is no longer shown there.
    TermClose,
    /// From the device: keys typed into the terminal there, as a terminal sends them (hex).
    TermInput { data: String },
    /// To the device, while it has the terminal open: what the terminal wrote (hex), in
    /// order, at most `PIECE` bytes at a time and gathered a twentieth of a second at most.
    /// `reset`: clear the screen first (the first one, and after the home session started
    /// anew). `running`: its Claude runs. `cols` and `rows`: the terminal's size now.
    TermOutput { #[serde(default)] reset: bool, data: String, #[serde(default)] running: bool,
                 #[serde(default)] cols: u16, #[serde(default)] rows: u16 },
    /// To the device, first on every connection, when the device said it knows this message
    /// (its `DeviceState::protocol` is 1 or more): what the Mac speaks. A device that gets
    /// anything else first talks to a Mac older than this message.
    Hello { protocol: u32, #[serde(default)] app: String },
}

/// What this side speaks. Raised whenever a message or a field is added whose absence makes
/// the other side miss something (a question, a session's state), so that a phone and a Mac
/// of different ages can say which one is to be updated instead of silently missing it.
/// 0: a side from before this number was exchanged.
pub const PROTOCOL: u32 = 1;

/// The version of the core this side was built from: shown beside a mismatch.
pub const APP: &str = env!("CARGO_PKG_VERSION");

/// How a phone and the Mac it talks to stand to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mismatch { Same, PhoneOlder, MacOlder }

pub fn mismatch(phone: u32, mac: u32) -> Mismatch {
    match phone.cmp(&mac) {
        std::cmp::Ordering::Less => Mismatch::PhoneOlder,
        std::cmp::Ordering::Greater => Mismatch::MacOlder,
        std::cmp::Ordering::Equal => Mismatch::Same,
    }
}

/// The phone's banner for a Mac that speaks `mac`; empty when they speak alike.
pub fn phone_banner(mac: u32) -> String {
    match mismatch(PROTOCOL, mac) {
        Mismatch::Same => String::new(),
        Mismatch::PhoneOlder => "Droid Eyes is older than Droid Ears on the Mac — update it. Until then some questions and session states may not show here.".into(),
        Mismatch::MacOlder => "Droid Ears on the Mac is older than Droid Eyes — update Droid Ears. Until then some questions and session states may not show here.".into(),
    }
}

/// What My devices on the Mac says of a phone that speaks `phone`; empty when alike.
pub fn mac_note(phone: u32) -> String {
    match mismatch(phone, PROTOCOL) {
        Mismatch::Same => String::new(),
        Mismatch::PhoneOlder => "Droid Eyes on this phone is older than Droid Ears — update it. Until then it may miss questions and session states.".into(),
        Mismatch::MacOlder => "Droid Eyes on this phone is newer than Droid Ears — update Droid Ears. Until then it may miss questions and session states.".into(),
    }
}

impl Message {
    pub fn to_bytes(&self) -> Vec<u8> { serde_json::to_vec(self).unwrap_or_default() }
    pub fn from_bytes(bytes: &[u8]) -> std::io::Result<Message> {
        serde_json::from_slice(bytes).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

/// One Claude session, as much as a phone needs to pick it and write to it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionBrief {
    pub id: String,
    /// Its title, or its folder when it has none.
    pub title: String,
    /// Folder, branch, model: one line.
    #[serde(default)]
    pub line: String,
    /// "idle", "busy", or whatever else Claude Code says.
    #[serde(default)]
    pub status: String,
    /// Why no message can be sent to it right now; empty when one can.
    #[serde(default)]
    pub why_not: String,
    /// What is said aloud to this device goes to this one.
    #[serde(default)]
    pub chosen: bool,
    /// A question or a permission of it waits for the user.
    #[serde(default)]
    pub waiting: bool,
    /// Seconds since 1970 of its last change (a turn began or ended), by the Mac's clock:
    /// how long it has been idle, on the phone. 0: not known.
    #[serde(default)]
    pub since: f64,
    /// Its subagents that still run: it is busy while any does.
    #[serde(default)]
    pub agents: u32,
    /// The home session: what is said after the wake word goes to it, and the Talk button
    /// too unless another was picked. Its title is the name the user gave it.
    #[serde(default)]
    pub home: bool,
    /// The ids of its questions and permissions that wait, oldest first: the phone shows and
    /// answers them from its Attention screen. An older Mac sends none (only `waiting`).
    #[serde(default)]
    pub asks: Vec<String>,
    /// Its last report to the home session (`relay_core::reports`): its first line, when it
    /// came (seconds since 1970, by the Mac's clock), the state it says ("done", "blocked",
    /// "needs a decision", "working"; empty: it does not say) and the whole of it, shown when
    /// the row is opened (left out when the message would grow too large). Empty: none kept;
    /// an older Mac sends none, and an older phone reads past them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub report: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub report_at: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub report_state: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub report_text: String,
    /// The last request the home session handed it, in one short line: what it is on.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub request: String,
}

fn is_zero(v: &f64) -> bool { *v == 0.0 }

/// A reminder of the home session that rings now, as a phone shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReminderBrief {
    pub id: String,
    pub text: String,
    /// An alarm: a card that stays, with a sound; else a passing banner.
    #[serde(default)]
    pub alarm: bool,
    /// When it rang, seconds since 1970 by the Mac's clock.
    #[serde(default)]
    pub rang: f64,
    /// "missed at today 09:00" when it rang late; empty: on time.
    #[serde(default)]
    pub missed: String,
}

/// What a device says of itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeviceState {
    /// "iPhone", "iPad", "Mac" (the pretend phone).
    #[serde(default)]
    pub model: String,
    /// 0 to 1; negative when not known.
    #[serde(default)]
    pub battery: f32,
    #[serde(default)]
    pub charging: bool,
    /// The app is in front and the screen is on: the camera can be used.
    #[serde(default)]
    pub front: bool,
    /// The switches on the device itself: off there wins over anything the Mac asks.
    #[serde(default)]
    pub camera: bool,
    #[serde(default)]
    pub microphone: bool,
    #[serde(default)]
    pub messages: bool,
    /// It is finding a person to follow right now.
    #[serde(default)]
    pub following: bool,
    /// What the device's app speaks (`PROTOCOL`), and the version of the core it was built
    /// from. 0 and empty: an app from before they were told.
    #[serde(default)]
    pub protocol: u32,
    #[serde(default)]
    pub app: String,
    /// It plays the voice the Mac makes (`Voice`). False: a phone from before that, which
    /// is sent `Speak` and says it with its own voice.
    #[serde(default)]
    pub plays: bool,
    /// It shows the home session's reminders (`Reminders`) and answers them (`ReminderDo`).
    /// False: a phone from before that, which is sent the `Show` of a reminder only.
    #[serde(default)]
    pub reminders: bool,
}

/// The largest piece of a photo or of sound in one message: as hex it is twice that, well
/// inside a frame.
pub const PIECE: usize = 24_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_and_a_mac_of_different_ages_say_which_one_to_update() {
        assert_eq!(mismatch(PROTOCOL, PROTOCOL), Mismatch::Same);
        assert_eq!(phone_banner(PROTOCOL), "");
        assert_eq!(mac_note(PROTOCOL), "");
        // An app from before the number was told: 0.
        assert_eq!(mismatch(0, PROTOCOL), Mismatch::PhoneOlder);
        assert!(mac_note(0).starts_with("Droid Eyes on this phone is older than Droid Ears — update it"));
        assert!(phone_banner(0).starts_with("Droid Ears on the Mac is older than Droid Eyes"));
        assert_eq!(mismatch(PROTOCOL + 1, PROTOCOL), Mismatch::MacOlder);
        assert!(phone_banner(PROTOCOL + 1).starts_with("Droid Eyes is older than Droid Ears on the Mac — update it"));
        assert!(mac_note(PROTOCOL + 1).contains("newer than Droid Ears — update Droid Ears"));
    }

    #[test]
    fn messages_read_back_as_they_were() {
        let all = vec![
            Message::Reply { id: "1-2".into(), reply: Reply::Allow },
            Message::Cancel { id: "1-2".into() },
            Message::Ping, Message::Pong,
            Message::Refused { reason: "switched off".into() },
            Message::Device { state: DeviceState { model: "iPhone".into(), battery: 0.8, charging: true, front: true, camera: true, microphone: false, messages: true, following: false, protocol: PROTOCOL, app: APP.into(), plays: true, reminders: true } },
            Message::Show { id: "a".into(), title: "Done".into(), text: "The tests pass.".into(), seconds: 20, notice: String::new(), session: String::new() },
            Message::Show { id: "a2".into(), title: "shop finished".into(), text: "shop · main".into(), seconds: 60, notice: "done".into(), session: "s1".into() },
            Message::Speak { id: "b".into(), text: "The tests pass.".into() },
            Message::Voice { id: "b".into(), index: 2, last: true, rate: 24_000, data: "0100ff7f".into() },
            Message::Look { id: "c".into(), camera: "wide".into() },
            Message::Words { id: "d".into(), text: "run the".into() },
            Message::Done { id: "a".into(), problem: String::new() },
            Message::PhotoPart { id: "c".into(), index: 0, last: true, data: "ffd8".into() },
            Message::Heard { id: "h".into() }, Message::Sound { id: "h".into(), data: "0001".into() }, Message::HeardEnd { id: "h".into() },
            Message::Target { bearing: -12.5, distance: 1.8, sure: 0.9 },
            Message::Pose { x: 1.0, y: -2.0, heading: 90.0, tilt: 3.0 },
            Message::Follow { on: true },
            Message::Names { names: vec!["claudito".into(), "clato".into()], pause: 3.5 },
            Message::Watch { on: true },
            Message::View { data: "ffd8".into(), person: vec![0.25, 0.1, 0.5, 0.8] },
            Message::Unwatch,
            Message::Dictate { id: "d".into() },
            Message::Dictated { id: "d".into(), text: "run the tests".into(), problem: String::new() },
            Message::Sessions { sessions: vec![SessionBrief { id: "s1".into(), title: "Fix the login".into(), line: "shop · main".into(), status: "idle".into(), why_not: String::new(), chosen: true, waiting: true, since: 1765000000.5, agents: 2, home: true, asks: vec!["q-1".into()],
                report: "Fixed the redirect".into(), report_at: 1765000100.0, report_state: "done".into(), report_text: "Fixed the redirect\nState: done".into(), request: "Fix the login".into() }], home: "Jarvis".into(), relays: true, terminal: true, lenses: true, reminders: true },
            Message::Reminders { next: "Stretch".into(), next_at: 1765000000.0, ringing: vec![ReminderBrief { id: "r2".into(), text: "Pills".into(), alarm: true, rang: 1765000001.0, missed: "missed at today 09:00".into() }], tasks: vec!["Call the bank".into()] },
            Message::ReminderDo { id: "r2".into(), action: "snooze".into(), minutes: 10 },
            Message::TaskDone { task: "Call the bank".into() },
            Message::TermOpen { cols: 48, rows: 30 }, Message::TermClose, Message::TermInput { data: "1b5b41".into() },
            Message::TermOutput { reset: true, data: "1b5b324a".into(), running: true, cols: 48, rows: 30 },
            Message::Tell { id: "t".into(), session: "s1".into(), text: "run the tests".into(), relay: "s2".into(), language: String::new(), expert: String::new() },
            Message::Tell { id: "t2".into(), session: "s1".into(), text: "Run the tests.".into(), relay: String::new(), language: "en".into(), expert: "software".into() },
            Message::Rewrite { id: "r".into(), text: "quiero que arregles el login".into(), language: "en".into(), expert: "off".into() },
            Message::Rewritten { id: "r".into(), language: "I want you to fix the login.".into(), last: "Fix the login.".into(), error: String::new() },
            Message::Rewritten { id: "r2".into(), language: String::new(), last: String::new(), error: "it took longer than 60 s".into() },
            Message::Told { id: "t".into(), session: "Fix the login".into(), problem: String::new(), waits: true },
            Message::Choose { session: "s1".into() },
            Message::Open { session: "s1".into() },
            Message::Lines { session: "s1".into(), lines: vec![relay_core::sessions::Line { user: true, text: "run the tests".into(), at: String::new(), lenses: String::new() }] },
            Message::WantFolders,
            Message::Folders { folders: vec![relay_core::starting::Project { path: "/Users/me/shop".into(), name: "shop".into(), config: "/Users/me/.claude-work".into() }], problem: String::new() },
            Message::Start { id: "n".into(), folder: "/Users/me/shop".into(), text: "run the tests".into() },
            Message::Started { id: "n".into(), session: "s2".into(), title: "shop".into(), problem: String::new() },
            Message::PushToken { token: "ab".repeat(32), sandbox: true },
            Message::Hello { protocol: PROTOCOL, app: APP.into() },
        ];
        for message in all { assert_eq!(Message::from_bytes(&message.to_bytes()).unwrap(), message) }
        assert!(Message::from_bytes(b"{\"kind\":\"format_disk\"}").is_err());
        assert!(Message::from_bytes(b"not json").is_err());
        // A phone that does not say which service it was built for: the production one.
        assert_eq!(Message::from_bytes(b"{\"kind\":\"push_token\",\"token\":\"ab\"}").unwrap(), Message::PushToken { token: "ab".into(), sandbox: false });
        // An older Mac does not name the home session beside the list.
        assert_eq!(Message::from_bytes(b"{\"kind\":\"sessions\",\"sessions\":[]}").unwrap(), Message::Sessions { sessions: vec![], home: String::new(), relays: false, terminal: false, lenses: false, reminders: false });
        // And a Mac without the home session's terminal says nothing of it: an older phone reads it as before.
        assert!(!String::from_utf8(Message::Sessions { sessions: vec![], home: String::new(), relays: true, terminal: false, lenses: false, reminders: false }.to_bytes()).unwrap().contains("terminal"));
        // Nor of lenses: and an older phone lets the field pass when it is there.
        assert!(!String::from_utf8(Message::Sessions { sessions: vec![], home: String::new(), relays: true, terminal: true, lenses: false, reminders: false }.to_bytes()).unwrap().contains("lenses"));
        // Nor of reminders, and a reminder's message from a phone or Mac of before reads as the defaults.
        assert!(!String::from_utf8(Message::Sessions { sessions: vec![], home: String::new(), relays: true, terminal: true, lenses: true, reminders: false }.to_bytes()).unwrap().contains("reminders"));
        // A session's last report and request: from an older Mac none, and none sent when there are none.
        let old: SessionBrief = serde_json::from_str("{\"id\":\"s1\",\"title\":\"shop\"}").unwrap();
        assert_eq!((old.report.as_str(), old.report_at, old.request.as_str()), ("", 0.0, ""));
        let bare = serde_json::to_string(&SessionBrief { id: "s1".into(), ..Default::default() }).unwrap();
        assert!(!bare.contains("report") && !bare.contains("request"), "{bare}");
        assert_eq!(Message::from_bytes(b"{\"kind\":\"reminders\"}").unwrap(), Message::Reminders { next: String::new(), next_at: 0.0, ringing: vec![], tasks: vec![] });
        assert_eq!(Message::from_bytes(b"{\"kind\":\"reminder_do\",\"id\":\"r1\",\"action\":\"done\"}").unwrap(), Message::ReminderDo { id: "r1".into(), action: "done".into(), minutes: 0 });
        assert!(!Message::from_bytes(b"{\"kind\":\"device\",\"state\":{\"model\":\"iPhone\"}}").map(|m| matches!(m, Message::Device { state } if state.reminders)).unwrap(), "a phone of before knows none");
        // A phone without lenses sends a Tell as before, and a Mac reads one without them.
        assert_eq!(String::from_utf8(Message::Tell { id: "t".into(), session: "s".into(), text: "hi".into(), relay: String::new(), language: String::new(), expert: String::new() }.to_bytes()).unwrap(),
                   "{\"kind\":\"tell\",\"id\":\"t\",\"session\":\"s\",\"text\":\"hi\",\"relay\":\"\"}");
        // The text to send is "final" between the two sides.
        assert!(String::from_utf8(Message::Rewritten { id: "r".into(), language: String::new(), last: "x".into(), error: String::new() }.to_bytes()).unwrap().contains("\"final\":\"x\""));
        assert_eq!(Message::from_bytes(b"{\"kind\":\"rewrite\",\"id\":\"r\",\"text\":\"hi\"}").unwrap(),
                   Message::Rewrite { id: "r".into(), text: "hi".into(), language: String::new(), expert: String::new() });
        // An older phone writes for the session itself only.
        assert_eq!(Message::from_bytes(b"{\"kind\":\"tell\",\"id\":\"t\",\"session\":\"s1\",\"text\":\"hi\"}").unwrap(),
                   Message::Tell { id: "t".into(), session: "s1".into(), text: "hi".into(), relay: String::new(), language: String::new(), expert: String::new() });
        // An older Mac sends no notice: its text is shown in place, as before.
        assert_eq!(Message::from_bytes(b"{\"kind\":\"show\",\"id\":\"s\",\"title\":\"Claude finished\",\"text\":\"shop\",\"seconds\":60}").unwrap(),
                   Message::Show { id: "s".into(), title: "Claude finished".into(), text: "shop".into(), seconds: 60, notice: String::new(), session: String::new() });
        // And text to read is sent as before, without the notice's fields.
        assert!(!String::from_utf8(Message::Show { id: "s".into(), title: "Done".into(), text: String::new(), seconds: 0, notice: String::new(), session: String::new() }.to_bytes()).unwrap().contains("notice"));
        // An older Mac does not say how long the pause is.
        assert_eq!(Message::from_bytes(b"{\"kind\":\"names\",\"names\":[\"claudito\"]}").unwrap(), Message::Names { names: vec!["claudito".into()], pause: 0.0 });
        // What computers say to each other is not a phone's message.
        assert!(Message::from_bytes(b"{\"kind\":\"watching\",\"on\":true}").is_err());
        // A phone from before versions were told says none: it speaks 0.
        let old: Message = Message::from_bytes(b"{\"kind\":\"device\",\"state\":{\"model\":\"iPhone\"}}").unwrap();
        assert!(matches!(old, Message::Device { state } if state.protocol == 0 && state.app.is_empty() && !state.plays));
        // A Mac that does not say the rate of its voice: the usual one is taken (see `voice`).
        assert_eq!(Message::from_bytes(b"{\"kind\":\"voice\",\"id\":\"v\",\"index\":0,\"last\":false,\"data\":\"\"}").unwrap(),
                   Message::Voice { id: "v".into(), index: 0, last: false, rate: 0, data: String::new() });
        // The largest piece of voice fits a frame as a photo's does.
        let voice = Message::Voice { id: "x".repeat(64), index: u32::MAX, last: false, rate: 24_000, data: "f".repeat(PIECE * 2) };
        assert!(voice.to_bytes().len() < pair_net::frame::MAX_FRAME - 1024);
        // A field a newer side adds one day is let pass, not refused.
        assert_eq!(Message::from_bytes(b"{\"kind\":\"cancel\",\"id\":\"q\",\"later\":1}").unwrap(), Message::Cancel { id: "q".into() });
        // The largest piece, as hex with everything around it, fits a frame with room to spare.
        let piece = Message::PhotoPart { id: "x".repeat(64), index: u32::MAX, last: false, data: "f".repeat(PIECE * 2) };
        assert!(piece.to_bytes().len() < pair_net::frame::MAX_FRAME - 1024);
    }
}

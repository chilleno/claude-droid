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
    Show { id: String, title: String, text: String, #[serde(default)] seconds: u32 },
    /// To the device: say this aloud.
    Speak { id: String, text: String },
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
    Sessions { sessions: Vec<SessionBrief> },
    /// From the device: text written there for one session (`id` is new each time).
    Tell { id: String, session: String, text: String },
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
}

/// The largest piece of a photo or of sound in one message: as hex it is twice that, well
/// inside a frame.
pub const PIECE: usize = 24_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_read_back_as_they_were() {
        let all = vec![
            Message::Reply { id: "1-2".into(), reply: Reply::Allow },
            Message::Cancel { id: "1-2".into() },
            Message::Ping, Message::Pong,
            Message::Refused { reason: "switched off".into() },
            Message::Device { state: DeviceState { model: "iPhone".into(), battery: 0.8, charging: true, front: true, camera: true, microphone: false, messages: true, following: false } },
            Message::Show { id: "a".into(), title: "Done".into(), text: "The tests pass.".into(), seconds: 20 },
            Message::Speak { id: "b".into(), text: "The tests pass.".into() },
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
            Message::Sessions { sessions: vec![SessionBrief { id: "s1".into(), title: "Fix the login".into(), line: "shop · main".into(), status: "idle".into(), why_not: String::new(), chosen: true, waiting: true, since: 1765000000.5, agents: 2, home: true }] },
            Message::Tell { id: "t".into(), session: "s1".into(), text: "run the tests".into() },
            Message::Told { id: "t".into(), session: "Fix the login".into(), problem: String::new(), waits: true },
            Message::Choose { session: "s1".into() },
            Message::Open { session: "s1".into() },
            Message::Lines { session: "s1".into(), lines: vec![relay_core::sessions::Line { user: true, text: "run the tests".into(), at: String::new() }] },
            Message::WantFolders,
            Message::Folders { folders: vec![relay_core::starting::Project { path: "/Users/me/shop".into(), name: "shop".into() }], problem: String::new() },
            Message::Start { id: "n".into(), folder: "/Users/me/shop".into(), text: "run the tests".into() },
            Message::Started { id: "n".into(), session: "s2".into(), title: "shop".into(), problem: String::new() },
            Message::PushToken { token: "ab".repeat(32), sandbox: true },
        ];
        for message in all { assert_eq!(Message::from_bytes(&message.to_bytes()).unwrap(), message) }
        assert!(Message::from_bytes(b"{\"kind\":\"format_disk\"}").is_err());
        assert!(Message::from_bytes(b"not json").is_err());
        // A phone that does not say which service it was built for: the production one.
        assert_eq!(Message::from_bytes(b"{\"kind\":\"push_token\",\"token\":\"ab\"}").unwrap(), Message::PushToken { token: "ab".into(), sandbox: false });
        // An older Mac does not say how long the pause is.
        assert_eq!(Message::from_bytes(b"{\"kind\":\"names\",\"names\":[\"claudito\"]}").unwrap(), Message::Names { names: vec!["claudito".into()], pause: 0.0 });
        // What computers say to each other is not a phone's message.
        assert!(Message::from_bytes(b"{\"kind\":\"watching\",\"on\":true}").is_err());
        // The largest piece, as hex with everything around it, fits a frame with room to spare.
        let piece = Message::PhotoPart { id: "x".repeat(64), index: u32::MAX, last: false, data: "f".repeat(PIECE * 2) };
        assert!(piece.to_bytes().len() < pair_net::frame::MAX_FRAME - 1024);
    }
}

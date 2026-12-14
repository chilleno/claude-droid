//! What two computers say to each other about Claude: one hands the other its questions,
//! permissions and notices, and tells of its sessions. Inside the encrypted connection each
//! message is JSON.

use relay_core::asks::{Ask, Reply};
use relay_core::hooks::MacQueued;
use relay_core::sessions::{Line, Session};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Message {
    /// A question or a permission, waiting for an answer.
    Ask { ask: Ask },
    /// The receiver shows it; from now on the asking side waits without a limit.
    Seen { id: String },
    /// What the user decided.
    Reply { id: String, reply: Reply },
    /// The question is over on the asking side (answered in the terminal, or the session
    /// went away): the receiver takes it off the screen.
    Cancel { id: String },
    /// A notice: a sound and/or the small droid at the notch.
    React { entry: MacQueued },
    /// "Still there?" — and the answer to it.
    Ping,
    Pong,
    /// The Claude Code sessions running on this computer, for the receiver's Sessions window.
    Sessions { sessions: Vec<Session> },
    /// The receiver's answer to `Sessions`: whether its Sessions window is open. While it
    /// is, what was last said in each session follows.
    /// `say`: how many messages for its sessions follow (`Say`); an older receiver has none.
    Watching { on: bool, #[serde(default)] say: u32 },
    /// From the receiver, after `Watching`: a message the user wrote there for one of this
    /// computer's sessions.
    Say { id: String, session: String, text: String },
    /// What became of it: `problem` is empty when the session's channel took it.
    Said { id: String, problem: String },
    /// What was last said in one session.
    SessionLines { id: String, lines: Vec<Line> },
    /// The receiver will not take this, and why ("switched off", "not paired").
    Refused { reason: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_read_back_as_they_were() {
        let all = vec![
            Message::Seen { id: "1-2".into() },
            Message::Reply { id: "1-2".into(), reply: Reply::Allow },
            Message::Reply { id: "3".into(), reply: Reply::Answers([("Which?".to_string(), "A, B".to_string())].into()) },
            Message::Cancel { id: "1-2".into() },
            Message::Ping, Message::Pong,
            Message::Sessions { sessions: vec![Session { id: "s-1".into(), status: "idle".into(), ..Default::default() }] },
            Message::Watching { on: true, say: 2 },
            Message::Say { id: "17-0".into(), session: "s-1".into(), text: "Run the tests.".into() },
            Message::Said { id: "17-0".into(), problem: String::new() },
            Message::SessionLines { id: "s-1".into(), lines: vec![Line { user: true, text: "hi".into(), at: String::new(), lenses: String::new() }] },
            Message::Refused { reason: "not paired".into() },
        ];
        for message in all { assert_eq!(serde_json::from_slice::<Message>(&serde_json::to_vec(&message).unwrap()).unwrap(), message) }
        assert!(serde_json::from_slice::<Message>(b"{\"kind\":\"format_disk\"}").is_err());
        assert!(serde_json::from_slice::<Message>(b"not json").is_err());
        // What a phone says is not a computer's message.
        assert!(serde_json::from_slice::<Message>(b"{\"kind\":\"look\",\"id\":\"a\"}").is_err());
    }
}

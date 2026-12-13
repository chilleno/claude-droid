//! Dictation. The decisions are here: when a recording starts and ends (`machine`), the
//! words and the name they may begin with (`text`), where a long recording is cut (`cut`),
//! and what was said before (`history`). The microphone, the keys, the speech model and the
//! pasting belong to the app.
//!
//! It knows nothing of the droid, of Claude's questions, or of the network.

pub mod cut;
pub mod history;
pub mod live;
pub mod machine;
pub mod text;

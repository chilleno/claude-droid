//! The voice phones read answers in, for the app: the phones' side (`phone-link::voice`)
//! joined to what makes the voice on this Mac, which the app itself is (Kokoro through its
//! speech library, or a service the user gave a key for).

use phone_link::voice::{self, Made, Maker, Wanted};
use relay_kit::remote_home;
use std::sync::Arc;

/// A sentence made into sound, or why not: 16-bit mono, little-endian, at `rate`.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MadeVoice {
    pub sound: Vec<u8>,
    pub rate: u32,
    /// Empty when it was made.
    pub problem: String,
}

/// What the app gives to make the Mac's voice. Asked on a thread of the core's own, one
/// sentence at a time; it may take a moment, and answers when the sound is there.
#[uniffi::export(with_foreign)]
pub trait VoiceMaker: Send + Sync {
    /// `source`: "kokoro", "elevenlabs" or "openai". `language`: "en" or "es".
    fn make(&self, source: String, language: String, voice: String, text: String) -> MadeVoice;
}

struct Given(Arc<dyn VoiceMaker>);

impl Maker for Given {
    fn make(&self, wanted: &Wanted) -> Result<Made, String> {
        let made = self.0.make(wanted.source.word().into(), wanted.language.clone(), wanted.voice.clone(), wanted.text.clone());
        if made.problem.is_empty() { Ok(Made { sound: made.sound, rate: made.rate }) } else { Err(made.problem) }
    }
}

/// From now on phones that can play it hear the voice made by `maker`.
#[uniffi::export]
pub fn voice_maker_set(maker: Arc<dyn VoiceMaker>) { voice::set_maker(Some(Arc::new(Given(maker)))) }

/// How a text would be said now: from which source, in which language, with which voice.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct VoicePlan {
    /// "phone", "kokoro", "elevenlabs" or "openai".
    pub source: String,
    pub language: String,
    pub voice: String,
    /// The text cut into the sentences that are made one at a time.
    pub sentences: Vec<String>,
}

#[uniffi::export]
pub fn voice_plan(text: String) -> VoicePlan {
    let plan = voice::plan(&remote_home(), &text);
    VoicePlan { source: plan.source.word().into(), language: plan.language, voice: plan.voice, sentences: voice::sentences(&text) }
}

/// The voice a source uses for a language ("en", "es") until the user picks another.
#[uniffi::export]
pub fn voice_standard(source: String, language: String) -> String {
    voice::Source::named(&source).standard_voice(&language).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    impl VoiceMaker for Echo {
        fn make(&self, source: String, language: String, voice: String, text: String) -> MadeVoice {
            if text.contains("fail") { return MadeVoice { sound: vec![], rate: 0, problem: format!("{source} could not") } }
            MadeVoice { sound: format!("{language}/{voice}").into_bytes(), rate: 24_000, problem: String::new() }
        }
    }

    #[test]
    fn the_apps_maker_answers_sound_or_why_not() {
        let given = Given(Arc::new(Echo));
        let wanted = |text: &str| Wanted { source: voice::Source::Kokoro, language: "es".into(), voice: "ef_dora".into(), text: text.into() };
        assert_eq!(given.make(&wanted("Hola.")), Ok(Made { sound: b"es/ef_dora".to_vec(), rate: 24_000 }));
        assert_eq!(given.make(&wanted("fail")), Err("kokoro could not".to_string()));
        assert_eq!(voice_standard("kokoro".into(), "es".into()), "ef_dora");
        assert_eq!(voice_standard("".into(), "en".into()), "af_heart");
    }
}

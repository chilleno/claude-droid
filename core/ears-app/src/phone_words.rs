//! What a phone hears, made into words as this Mac's own dictation makes them: the same
//! speech model (the app runs it), the same live words while it is said (`ears_core::live`,
//! by the rules of the Mac's preview box), the same word fixes and the same translation. The
//! phones' subject (`phone-link`) and dictation's (`ears-core`) are joined here.

use ears_core::live::LivePreview;
use ears_core::machine::{final_words, translated_words, Translation};
use ears_core::text::{without_name, Replacements};
use relay_kit::remote_home;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// A transcription wanted for the live words of something a phone is hearing: answer it
/// with `device_preview_heard`.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DevicePreview {
    pub key: String,
    pub id: String,
    pub pass: u64,
    pub settled: bool,
    /// 16 kHz, mono, -1 to 1.
    pub samples: Vec<f32>,
}

/// The live words of each recording in progress, by device and id; and whether it is a
/// dictation (the Talk button) rather than what was said after the name.
fn previews() -> &'static Mutex<HashMap<(String, String), (LivePreview, bool)>> {
    static LIVE: OnceLock<Mutex<HashMap<(String, String), (LivePreview, bool)>>> = OnceLock::new();
    LIVE.get_or_init(Default::default)
}

fn samples(sound: &[u8]) -> Vec<f32> { sound.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0).collect() }

/// What to transcribe now for the live words of what the phones are hearing; `now` in
/// seconds on a clock that never jumps. A recording that ended is forgotten here.
#[uniffi::export]
pub fn device_previews_due(now: f64) -> Vec<DevicePreview> {
    let home = remote_home();
    let hearing = phone_link::devices::hearing(&home);
    let mut live = previews().lock().unwrap();
    live.retain(|(key, id), _| hearing.iter().any(|h| h.key == *key && h.id == *id));
    let mut wanted = vec![];
    for h in hearing {
        let (preview, _) = live.entry((h.key.clone(), h.id.clone())).or_insert_with(|| (LivePreview::new(), h.dictation));
        // The file is read only when a pass is due, and only when more sound came.
        if !preview.wants_samples(now, (phone_link::devices::sound_size(&home, &h.key, &h.id) / 2) as usize) { continue }
        let sound = samples(&phone_link::devices::sound_so_far(&home, &h.key, &h.id));
        for job in preview.due(&sound, now) {
            wanted.push(DevicePreview { key: h.key.clone(), id: h.id.clone(), pass: job.pass, settled: job.settled, samples: job.samples });
        }
    }
    wanted
}

/// The speech model's words for one `DevicePreview`. Once its pass is whole, and while the
/// phone still sends, the words so far are shown on the phone (after the name, without it,
/// as in the Mac's box). Answers what was sent there; "" when nothing was.
#[uniffi::export]
pub fn device_preview_heard(key: String, id: String, pass: u64, settled: bool, text: String, names: Vec<String>) -> String {
    let home = remote_home();
    let shown = {
        let mut live = previews().lock().unwrap();
        let Some((preview, dictation)) = live.get_mut(&(key.clone(), id.clone())) else { return String::new() };
        let Some(whole) = preview.heard(pass, settled, &text) else { return String::new() };
        if *dictation { whole } else { without_name(&whole, &names) }
    };
    // It ended meanwhile: the last words are on their way, and these would come after them.
    if shown.is_empty() || !phone_link::devices::still_hearing(&home, &key, &id) { return String::new() }
    match phone_link::devices::send(&home, &key, &phone_link::wire::Message::Words { id, text: shown.clone() }) { Ok(()) => shown, Err(_) => String::new() }
}

/// What a phone heard, as this Mac's dictation makes its words: for the translator first
/// when this Mac translates (`from` and `to`; empty: it does not), then `device_translated`.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DeviceWords {
    pub text: String,
    pub from: String,
    pub to: String,
}

fn replacements() -> Replacements { Replacements::load(&remote_home().join("replacements.txt").to_string_lossy()) }

/// The words of a whole recording of a phone, by the Mac's own rules: the name off when it
/// was said after the name (`after_name`), the word fixes, and the translation the Mac's own
/// dictation makes (`ears_translate`), for both, as on the Mac.
#[uniffi::export]
pub fn device_final_words(transcript: String, after_name: bool, names: Vec<String>) -> DeviceWords {
    let text = final_words(&transcript, after_name, &names, &replacements()).trim().to_string();
    let settings = relay_core::settings::Settings::new(remote_home().join("config"));
    match Translation::of(&settings.get_or("ears_translate", "off")) {
        Some(t) if !text.is_empty() => DeviceWords { text, from: t.from, to: t.to },
        _ => DeviceWords { text, from: String::new(), to: String::new() },
    }
}

/// What the translator gave for `said` (`None`: not in the language to translate from, or it
/// could not be done), as the Mac's own dictation takes it.
#[uniffi::export]
pub fn device_translated(said: String, translation: Option<String>) -> String {
    translated_words(&said, translation.as_deref(), &replacements()).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The only test here that sets the data folder: the rest of this crate's tests use none.
    #[test]
    fn a_phone_s_words_follow_the_mac_s_rules_and_its_live_words_come_while_it_sends() {
        let data = std::env::temp_dir().join(format!("ears-app-phone-words-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        std::env::set_var("DROID_HOME", &data);
        std::fs::write(data.join("replacements.txt"), "clod => Claude\n").unwrap();
        let names = vec!["claudito".to_string()];

        // Not translating: the name off after the name only, and the word fixes, as on the Mac.
        let said = device_final_words("Claudito, hola clod".into(), true, names.clone());
        assert_eq!(said, DeviceWords { text: "hola Claude".into(), from: String::new(), to: String::new() });
        assert_eq!(device_final_words("Claudito, hola clod".into(), false, names.clone()).text, "Claudito, hola Claude");
        // Translating on the Mac: a phone's words too, after the name and with Talk alike.
        std::fs::write(data.join("config"), "ears_translate=es-en\n").unwrap();
        for after_name in [true, false] {
            let words = device_final_words("Claudito, hola clod".into(), after_name, names.clone());
            assert_eq!((words.from.as_str(), words.to.as_str()), ("es", "en"));
        }
        assert_eq!(device_final_words("".into(), false, names.clone()).from, "", "nothing to translate");
        assert_eq!(device_translated("hola Claude".into(), Some("hello clod".into())), "hello Claude");
        assert_eq!(device_translated("hola Claude".into(), None), "hola Claude");

        // A phone that is heard right now (what its connection leaves on the Mac).
        let key = "ab12";
        let mut peers = pair_net::keys::Peers::load(&data);
        peers.add(pair_net::keys::Peer { device: true, ..pair_net::keys::Peer::computer("Kitchen phone", &[0xab, 0x12]) });
        peers.save().unwrap();
        let heard = phone_link::devices::folder(&data, key).join("heard");
        std::fs::create_dir_all(&heard).unwrap();
        std::fs::write(heard.join("h-1.pcm"), vec![0u8; 16_000 * 2]).unwrap();
        let jobs = device_previews_due(100.0);
        assert_eq!(jobs.len(), 1);
        assert_eq!((jobs[0].id.as_str(), jobs[0].samples.len(), jobs[0].settled), ("h-1", 16_000, false));
        assert!(device_previews_due(100.2).is_empty(), "one pass at a time");
        // After the name: shown without it, as in the Mac's box, and left for the phone.
        assert_eq!(device_preview_heard(key.into(), "h-1".into(), jobs[0].pass, false, "Claudito run the".into(), names.clone()), "run the");
        let out = std::fs::read_dir(phone_link::devices::folder(&data, key).join("out")).unwrap().flatten().next().unwrap().path();
        assert_eq!(phone_link::wire::Message::from_bytes(&std::fs::read(&out).unwrap()).unwrap(),
                   phone_link::wire::Message::Words { id: "h-1".into(), text: "run the".into() });
        // No more sound came: nothing is read again.
        assert!(device_previews_due(101.0).is_empty(), "the same sound, the same words");
        // More came; then it ended meanwhile: a late pass is not shown, and the recording is
        // forgotten here.
        std::fs::write(heard.join("h-1.pcm"), vec![0u8; 16_000 * 3]).unwrap();
        let next = device_previews_due(101.0);
        assert_eq!(next.len(), 1);
        std::fs::write(heard.join("h-1.end"), b"").unwrap();
        assert_eq!(device_preview_heard(key.into(), "h-1".into(), next[0].pass, false, "run the tests".into(), names.clone()), "");
        assert!(device_previews_due(102.0).is_empty());
        assert!(previews().lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&data);
    }
}

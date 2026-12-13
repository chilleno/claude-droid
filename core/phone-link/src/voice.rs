//! The voice a phone reads answers in. A phone's own voice is the system's, and sounds it;
//! a better one is made on the Mac and sent to the phone as sound (`wire::Message::Voice`).
//! The phone's own voice stays for whenever the Mac's cannot be had: a phone from before
//! this, the user's choice, or a voice that failed.
//!
//! The Mac's voice is made by whoever the app gives as the `Maker` (Kokoro on the Mac, or a
//! service the user chose and gave a key for). What is said is cut into sentences and each
//! goes as soon as it is made, so that the phone begins with the first sentence while the
//! next is still being made.

use crate::wire::{Message, PIECE};
use relay_core::settings::Settings;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};

/// Where the Mac's voice comes from (`voice_source` in the config).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The phone's own voice: nothing is made on the Mac.
    Phone,
    /// Kokoro, on this Mac: free, and nothing leaves the Mac. The default.
    Kokoro,
    /// The user's own ElevenLabs account, with their key.
    ElevenLabs,
    /// The user's own OpenAI account, with their key.
    OpenAi,
}

impl Source {
    pub fn named(word: &str) -> Source {
        match word.trim() {
            "phone" => Source::Phone,
            "elevenlabs" => Source::ElevenLabs,
            "openai" => Source::OpenAi,
            _ => Source::Kokoro,
        }
    }
    pub fn word(self) -> &'static str {
        match self { Source::Phone => "phone", Source::Kokoro => "kokoro", Source::ElevenLabs => "elevenlabs", Source::OpenAi => "openai" }
    }
    /// The voice used for a language until the user picks another.
    pub fn standard_voice(self, language: &str) -> &'static str {
        let spanish = language == "es";
        match self {
            Source::Phone => "",
            // Kokoro's best-rated English voice, and the Spanish one it was trained with most.
            Source::Kokoro => if spanish { "ef_dora" } else { "af_heart" },
            // "Sarah", one of ElevenLabs' own voices: its multilingual models speak Spanish with it.
            Source::ElevenLabs => "EXAVITQu4vr4xnSDxMaL",
            Source::OpenAi => "marin",
        }
    }
}

/// The source chosen in the config.
pub fn source(settings: &Settings) -> Source { Source::named(&settings.get_or("voice_source", "kokoro")) }

/// The voice for a language from a source: the user's pick (`voice_<source>_<language>`),
/// else the standard one.
pub fn voice(settings: &Settings, source: Source, language: &str) -> String {
    settings.get(&format!("voice_{}_{language}", source.word())).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
        .unwrap_or_else(|| source.standard_voice(language).to_string())
}

/// The language to read a text in: "es" or "en". Spanish when it has Spanish's own letters
/// and signs, or more of its little words than of English's; English otherwise.
pub fn language_of(text: &str) -> &'static str {
    if text.chars().any(|c| "¿¡ñÑáéíóúÁÉÍÓÚ".contains(c)) { return "es" }
    const ES: &[&str] = &["el", "la", "los", "las", "que", "y", "en", "un", "una", "es", "por", "para", "con", "se", "su", "al", "lo", "como", "pero", "del", "esto", "este", "esta", "hay", "muy", "ya", "sin", "son", "todo", "hecho", "listo", "pruebas"];
    const EN: &[&str] = &["the", "and", "of", "to", "is", "it", "that", "for", "you", "with", "on", "this", "are", "be", "was", "have", "i", "in", "an", "done", "all", "now", "tests", "pass"];
    let (mut es, mut en) = (0, 0);
    for word in text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
        let word = word.to_lowercase();
        if ES.contains(&word.as_str()) { es += 1 }
        if EN.contains(&word.as_str()) { en += 1 }
    }
    if es > en { "es" } else { "en" }
}

/// Words that end in a dot without ending a sentence.
const SHORTENED: &[&str] = &["e.g", "i.e", "etc", "vs", "mr", "mrs", "ms", "dr", "sr", "sra", "srta", "st", "no", "p.ej", "approx"];
/// The first sentence is kept short, so that speech begins soon; the others may be longer.
const FIRST_MOST: usize = 140;
const MOST: usize = 240;
/// A sentence shorter than this ("OK.", "Sí.") goes with the next one.
const LEAST: usize = 12;

/// What is said, cut into the pieces made one at a time: its sentences, a very short one
/// joined to the next, a very long one cut at a comma (or between words).
pub fn sentences(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut found: Vec<String> = Vec::new();
    let mut start = 0;
    for i in 0..chars.len() {
        let c = chars[i];
        let ends = match c {
            '\n' => true,
            '.' | '!' | '?' | '…' | ';' => {
                let next_blank = chars.get(i + 1).is_none_or(|n| n.is_whitespace() || *n == '"' || *n == ')' || *n == '»');
                let word: String = chars[start..i].iter().collect::<String>().split_whitespace().last().unwrap_or("").to_lowercase();
                next_blank && !(c == '.' && SHORTENED.contains(&word.trim_start_matches(['(', '"', '«']).trim_end_matches('.')))
            }
            _ => false,
        };
        if ends {
            let piece: String = chars[start..=i].iter().collect();
            if !piece.trim().is_empty() { found.push(piece.trim().to_string()) }
            start = i + 1;
        }
    }
    let rest: String = chars[start.min(chars.len())..].iter().collect();
    if !rest.trim().is_empty() { found.push(rest.trim().to_string()) }
    // Short ones go with the next.
    let mut joined: Vec<String> = Vec::new();
    let mut carried = String::new();
    for piece in found {
        let piece = if carried.is_empty() { piece } else { format!("{carried} {piece}") };
        if piece.chars().count() < LEAST { carried = piece } else { carried.clear(); joined.push(piece) }
    }
    if !carried.is_empty() {
        match joined.last_mut() { Some(last) => { last.push(' '); last.push_str(&carried) } None => joined.push(carried) }
    }
    // Long ones are cut.
    let mut cut = Vec::new();
    for piece in joined {
        let mut piece = piece;
        loop {
            let most = if cut.is_empty() { FIRST_MOST } else { MOST };
            if piece.chars().count() <= most { cut.push(piece); break }
            let head: String = piece.chars().take(most).collect();
            // At a comma or dash past the first third; else at the last space; else anywhere.
            let at = head.rfind([',', ';', ':', '—']).filter(|&at| at > head.len() / 3).map(|at| at + head[at..].chars().next().map_or(1, char::len_utf8))
                .or_else(|| head.rfind(' ').filter(|&at| at > 0))
                .unwrap_or(head.len());
            let (first, second) = piece.split_at(at);
            let (first, second) = (first.trim().to_string(), second.trim().to_string());
            cut.push(first);
            if second.is_empty() { break }
            piece = second;
        }
    }
    cut
}

/// One sentence to be made into sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted { pub source: Source, pub language: String, pub voice: String, pub text: String }

/// A sentence made into sound: 16-bit mono, little-endian, at `rate` per second.
#[derive(Clone, Debug, PartialEq)]
pub struct Made { pub sound: Vec<u8>, pub rate: u32 }

/// What makes the Mac's voice: the app gives one (`set_maker`). It may take a moment; it is
/// asked on a thread of its own, never on the connection's.
pub trait Maker: Send + Sync {
    fn make(&self, wanted: &Wanted) -> Result<Made, String>;
}

fn given() -> &'static Mutex<Option<Arc<dyn Maker>>> {
    static GIVEN: OnceLock<Mutex<Option<Arc<dyn Maker>>>> = OnceLock::new();
    GIVEN.get_or_init(Default::default)
}

/// The app's maker of the Mac's voice; none: phones speak with their own.
pub fn set_maker(maker: Option<Arc<dyn Maker>>) { *given().lock().unwrap() = maker }

/// The maker in use. DROID_FAKE_VOICE (for the checks, which make no real voice) names a
/// file: while it says "tone" each sentence is a short tone, while it says "fail" every one
/// fails; otherwise there is no maker.
pub fn maker() -> Option<Arc<dyn Maker>> { maker_from(std::env::var_os("DROID_FAKE_VOICE")) }

fn maker_from(fake: Option<std::ffi::OsString>) -> Option<Arc<dyn Maker>> {
    if let Some(file) = fake {
        return match std::fs::read_to_string(PathBuf::from(file)).unwrap_or_default().trim() {
            "tone" => Some(Arc::new(Fake { fails: false })),
            "fail" => Some(Arc::new(Fake { fails: true })),
            _ => None,
        };
    }
    given().lock().unwrap().clone()
}

/// The checks' voice: a fifth of a second of a tone for each sentence, or a failure.
pub struct Fake { pub fails: bool }

impl Maker for Fake {
    fn make(&self, _wanted: &Wanted) -> Result<Made, String> {
        if self.fails { return Err("the pretend voice fails, as asked".into()) }
        Ok(Made { sound: tone(0.2, 24_000), rate: 24_000 })
    }
}

/// `seconds` of a quiet 440 Hz tone, 16-bit mono at `rate`.
pub fn tone(seconds: f32, rate: u32) -> Vec<u8> {
    let count = (seconds * rate as f32) as usize;
    (0..count).flat_map(|i| (((i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.2 * i16::MAX as f32) as i16).to_le_bytes()).collect()
}

/// How something is said on a phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// `Speak`: the phone's own voice.
    Phone,
    /// `Voice`: made on the Mac.
    Mac,
}

/// The Mac makes the voice when a source on the Mac was chosen, something here can make it,
/// and the phone can play it; otherwise the phone speaks with its own.
pub fn way(source: Source, plays: bool, maker: bool) -> Way {
    if source == Source::Phone || !plays || !maker { Way::Phone } else { Way::Mac }
}

/// How an utterance is to be made: from where, in which language, with which voice.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan { pub source: Source, pub language: String, pub voice: String }

/// The plan for a text, from the config in `home`.
pub fn plan(home: &Path, text: &str) -> Plan {
    let settings = Settings::new(home.join("config"));
    let source = source(&settings);
    let language = language_of(text).to_string();
    Plan { voice: voice(&settings, source, &language), source, language }
}

/// Make an utterance and hand what goes to the phone to `out`, one message as soon as it is
/// ready: every sentence in pieces of sound, the last one marked. When a sentence cannot be
/// made, the words not yet sent go as `Speak` for the phone's own voice (with the id
/// "ID-rest" once some of it was sent as sound, which ended first).
pub fn utter(id: &str, text: &str, plan: &Plan, maker: &dyn Maker, out: &Sender<Message>) {
    let all = sentences(text);
    let mut index = 0u32;
    for (n, sentence) in all.iter().enumerate() {
        let wanted = Wanted { source: plan.source, language: plan.language.clone(), voice: plan.voice.clone(), text: sentence.clone() };
        let made = maker.make(&wanted).and_then(|made| if made.sound.is_empty() { Err("it made no sound".into()) } else { Ok(made) });
        match made {
            Ok(made) => {
                let pieces: Vec<&[u8]> = made.sound.chunks(PIECE).collect();
                let count = pieces.len();
                for (p, piece) in pieces.into_iter().enumerate() {
                    let last = n + 1 == all.len() && p + 1 == count;
                    if out.send(Message::Voice { id: id.into(), index, last, rate: made.rate, data: pair_net::keys::hex(piece) }).is_err() { return }
                    index += 1;
                }
            }
            Err(why) => {
                eprintln!("VOICE: the {} voice failed ({why}); the phone says the rest with its own", plan.source.word());
                let rest = all[n..].join(" ");
                if index == 0 { let _ = out.send(Message::Speak { id: id.into(), text: rest }); return }
                let _ = out.send(Message::Voice { id: id.into(), index, last: true, rate: 0, data: String::new() });
                let _ = out.send(Message::Speak { id: format!("{id}-rest"), text: rest });
                return
            }
        }
    }
    // Nothing to say at all: the phone is told it is over.
    if all.is_empty() { let _ = out.send(Message::Voice { id: id.into(), index: 0, last: true, rate: 0, data: String::new() }); }
}

/// The Mac's side of a phone's voice, one for each connection: what is to be said goes
/// either straight to the phone as `Speak`, or to a thread of its own that makes it one
/// utterance after another; what that makes is sent from the connection's turn.
pub struct Speaker {
    jobs: Option<Sender<(String, String, Plan, Arc<dyn Maker>)>>,
    made: Option<Receiver<Message>>,
}

impl Default for Speaker { fn default() -> Self { Speaker { jobs: None, made: None } } }

impl Speaker {
    /// Say `text` on a phone that `plays` the Mac's voice or not. Answers the message to
    /// send now, if any (the phone's own voice); otherwise it is being made.
    pub fn say(&mut self, home: &Path, plays: bool, id: &str, text: &str) -> Option<Message> {
        self.say_with(maker(), &plan(home, text), plays, id, text)
    }

    pub fn say_with(&mut self, maker: Option<Arc<dyn Maker>>, plan: &Plan, plays: bool, id: &str, text: &str) -> Option<Message> {
        let maker = match (way(plan.source, plays, maker.is_some()), maker) {
            (Way::Mac, Some(maker)) => maker,
            _ => return Some(Message::Speak { id: id.into(), text: text.into() }),
        };
        if self.jobs.is_none() {
            let (jobs, waiting) = channel::<(String, String, Plan, Arc<dyn Maker>)>();
            let (made, taken) = channel();
            std::thread::spawn(move || {
                for (id, text, plan, maker) in waiting { utter(&id, &text, &plan, maker.as_ref(), &made) }
            });
            self.jobs = Some(jobs);
            self.made = Some(taken);
        }
        let job = (id.to_string(), text.to_string(), plan.clone(), maker);
        if let Some(jobs) = &self.jobs { if jobs.send(job).is_err() { self.jobs = None; return Some(Message::Speak { id: id.into(), text: text.into() }) } }
        None
    }

    /// What was made since the last look, in order.
    pub fn ready(&mut self) -> Vec<Message> {
        self.made.as_ref().map(|made| made.try_iter().collect()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_said_is_cut_into_sentences_that_can_be_made_one_by_one() {
        assert_eq!(sentences("The tests pass. Nothing is left to do!"), vec!["The tests pass.", "Nothing is left to do!"]);
        // Spanish, with its opening signs; a number with a dot is no end.
        assert_eq!(sentences("¿Lo subo ahora? La versión 3.5 ya está lista."), vec!["¿Lo subo ahora?", "La versión 3.5 ya está lista."]);
        // Words shortened with a dot, and a very short sentence, go on with the next.
        assert_eq!(sentences("Use a tool, e.g. the linter. OK. Then run it."), vec!["Use a tool, e.g. the linter.", "OK. Then run it."]);
        // Lines are sentences too; empty ones are nothing.
        assert_eq!(sentences("First line here\n\nSecond line here"), vec!["First line here", "Second line here"]);
        assert!(sentences("  \n ").is_empty());
        assert_eq!(sentences("Done"), vec!["Done"]);
        // A long one is cut at a comma, and nothing is lost.
        let long = format!("{}, {}.", "word ".repeat(25).trim(), "more ".repeat(30).trim());
        let cut = sentences(&long);
        assert!(cut.len() >= 2 && cut[0].ends_with(','), "{cut:?}");
        assert!(cut[0].chars().count() <= FIRST_MOST && cut.iter().all(|s| s.chars().count() <= MOST));
        assert_eq!(cut.join(" ").split_whitespace().collect::<Vec<_>>(), long.split_whitespace().collect::<Vec<_>>());
        // Without any comma or space it is still cut, on a character's edge.
        let solid = "ñ".repeat(500);
        assert_eq!(sentences(&solid).concat(), solid);
    }

    #[test]
    fn the_language_is_told_by_the_words() {
        assert_eq!(language_of("The tests pass. Nothing is left to do."), "en");
        assert_eq!(language_of("Las pruebas pasan. No queda nada por hacer."), "es");
        assert_eq!(language_of("¿Seguro?"), "es");
        assert_eq!(language_of("Listo, todo hecho en el servidor"), "es");
        assert_eq!(language_of("OK"), "en");
    }

    #[test]
    fn the_voice_comes_from_the_source_chosen_or_from_the_phone() {
        let home = std::env::temp_dir().join(format!("voice-plan-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        // Nothing chosen: Kokoro, with its standard voice for each language.
        assert_eq!(plan(&home, "The tests pass."), Plan { source: Source::Kokoro, language: "en".into(), voice: "af_heart".into() });
        assert_eq!(plan(&home, "Las pruebas pasan.").voice, "ef_dora");
        std::fs::write(home.join("config"), "voice_source=elevenlabs\nvoice_elevenlabs_es=abc123\n").unwrap();
        assert_eq!(plan(&home, "Las pruebas pasan."), Plan { source: Source::ElevenLabs, language: "es".into(), voice: "abc123".into() });
        assert_eq!(plan(&home, "The tests pass.").voice, "EXAVITQu4vr4xnSDxMaL");
        std::fs::write(home.join("config"), "voice_source=phone\n").unwrap();
        assert_eq!(plan(&home, "Hi there.").source, Source::Phone);
        let _ = std::fs::remove_dir_all(&home);

        // The phone's own voice whenever the Mac's cannot be had.
        assert_eq!(way(Source::Kokoro, true, true), Way::Mac);
        assert_eq!(way(Source::OpenAi, true, true), Way::Mac);
        assert_eq!(way(Source::Kokoro, false, true), Way::Phone, "a phone from before plays nothing");
        assert_eq!(way(Source::Kokoro, true, false), Way::Phone, "nothing here makes a voice");
        assert_eq!(way(Source::Phone, true, true), Way::Phone, "the user chose the phone's");
        for word in ["phone", "kokoro", "elevenlabs", "openai"] { assert_eq!(Source::named(word).word(), word) }
        assert_eq!(Source::named("something new"), Source::Kokoro);
    }

    /// A maker that fails at the sentences asked for, and says what it was asked.
    struct Failing { at: Vec<usize>, asked: Mutex<Vec<Wanted>> }
    impl Maker for Failing {
        fn make(&self, wanted: &Wanted) -> Result<Made, String> {
            let mut asked = self.asked.lock().unwrap();
            asked.push(wanted.clone());
            if self.at.contains(&(asked.len() - 1)) { return Err("no".into()) }
            // A long sentence makes more sound than one piece holds.
            let seconds = if wanted.text.starts_with("Long") { 0.7 } else { 0.1 };
            Ok(Made { sound: tone(seconds, 24_000), rate: 24_000 })
        }
    }

    fn all(text: &str, fail_at: Vec<usize>) -> (Vec<Message>, Vec<Wanted>) {
        let maker = Failing { at: fail_at, asked: Mutex::default() };
        let (out, sent) = channel();
        let plan = Plan { source: Source::Kokoro, language: "en".into(), voice: "af_heart".into() };
        utter("u1", text, &plan, &maker, &out);
        drop(out);
        (sent.iter().collect(), maker.asked.into_inner().unwrap())
    }

    #[test]
    fn an_utterance_goes_as_sound_in_order_and_its_last_piece_says_so() {
        let (sent, asked) = all("First one is here. Long second one comes now. Third one ends it.", vec![]);
        assert_eq!(asked.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), vec!["First one is here.", "Long second one comes now.", "Third one ends it."]);
        assert!(asked.iter().all(|w| w.voice == "af_heart" && w.language == "en"));
        let pieces: Vec<(u32, bool, usize)> = sent.iter().map(|m| match m {
            Message::Voice { id, index, last, rate, data } => { assert_eq!((id.as_str(), *rate), ("u1", 24_000)); (*index, *last, data.len() / 2) }
            other => panic!("not sound: {other:?}"),
        }).collect();
        // 0.1 s, then 0.7 s in two pieces (no piece over PIECE), then 0.1 s.
        assert_eq!(pieces.iter().map(|p| p.0).collect::<Vec<_>>(), vec![0, 1, 2, 3]);
        assert_eq!(pieces.iter().map(|p| p.1).collect::<Vec<_>>(), vec![false, false, false, true]);
        assert!(pieces.iter().all(|p| p.2 <= PIECE && p.2 % 2 == 0));
        assert_eq!(pieces.iter().map(|p| p.2).sum::<usize>(), (0.9 * 24_000.0) as usize * 2);
    }

    #[test]
    fn a_voice_that_fails_leaves_the_rest_to_the_phones_own() {
        // At once: all of it, as Speak, under its own id.
        let (sent, _) = all("First one is here. Second one is here.", vec![0]);
        assert_eq!(sent, vec![Message::Speak { id: "u1".into(), text: "First one is here. Second one is here.".into() }]);
        // Half way: the sound ends, and the rest follows as Speak.
        let (sent, asked) = all("First one is here. Second one is here. Third one is here.", vec![1]);
        assert_eq!(asked.len(), 2, "nothing is asked after a failure");
        assert!(matches!(&sent[0], Message::Voice { index: 0, last: false, .. }));
        assert_eq!(sent[1], Message::Voice { id: "u1".into(), index: 1, last: true, rate: 0, data: String::new() });
        assert_eq!(sent[2], Message::Speak { id: "u1-rest".into(), text: "Second one is here. Third one is here.".into() });
        assert_eq!(sent.len(), 3);
    }

    #[test]
    fn a_speaker_sends_speak_to_an_old_phone_and_makes_sound_for_a_new_one() {
        let plan = Plan { source: Source::Kokoro, language: "en".into(), voice: "af_heart".into() };
        let tone: Arc<dyn Maker> = Arc::new(Fake { fails: false });
        let mut speaker = Speaker::default();
        assert_eq!(speaker.say_with(Some(tone.clone()), &plan, false, "a", "Hi there, all."), Some(Message::Speak { id: "a".into(), text: "Hi there, all.".into() }));
        assert_eq!(speaker.say_with(None, &plan, true, "b", "Hi there, all."), Some(Message::Speak { id: "b".into(), text: "Hi there, all.".into() }));
        // Two utterances: made one after the other, never mixed.
        assert_eq!(speaker.say_with(Some(tone.clone()), &plan, true, "c", "One sentence here. Two sentences here."), None);
        assert_eq!(speaker.say_with(Some(tone), &plan, true, "d", "Another one here."), None);
        let mut got = Vec::new();
        let began = std::time::Instant::now();
        while got.len() < 3 && began.elapsed() < std::time::Duration::from_secs(5) { got.extend(speaker.ready()); std::thread::sleep(std::time::Duration::from_millis(10)) }
        let order: Vec<(String, u32, bool)> = got.iter().map(|m| match m { Message::Voice { id, index, last, .. } => (id.clone(), *index, *last), other => panic!("{other:?}") }).collect();
        assert_eq!(order, vec![("c".into(), 0, false), ("c".into(), 1, true), ("d".into(), 0, true)]);
    }

    #[test]
    fn the_checks_pretend_voice_is_named_in_a_file() {
        let file = std::env::temp_dir().join(format!("voice-fake-{}", std::process::id()));
        let maker = || maker_from(Some(file.clone().into()));
        assert!(maker().is_none(), "no file: no maker");
        std::fs::write(&file, "tone\n").unwrap();
        let wanted = Wanted { source: Source::Kokoro, language: "en".into(), voice: String::new(), text: "Hi.".into() };
        let made = maker().unwrap().make(&wanted).unwrap();
        assert_eq!((made.rate, made.sound.len()), (24_000, 9_600));
        std::fs::write(&file, "fail").unwrap();
        assert!(maker().unwrap().make(&wanted).is_err());
        std::fs::write(&file, "something else").unwrap();
        assert!(maker().is_none());
        let _ = std::fs::remove_file(&file);
    }
}

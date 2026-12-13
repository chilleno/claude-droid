//! Dictation: words, where a recording is cut, the history, and the recording machine.

use std::sync::{Arc, Mutex};

// ---- words ----

/// Lower case, no accents, letters and digits only, single spaces.
#[uniffi::export]
pub fn normalize(text: String) -> String { ears_core::text::normalize(&text) }

/// True when the droid's name is among the first few words.
#[uniffi::export]
pub fn starts_with_name(transcript: String, names: Vec<String>) -> bool {
    ears_core::text::starts_with_name(&transcript, &names)
}

/// The transcript without the droid's name (and a greeting before it) at the start.
#[uniffi::export]
pub fn without_name(transcript: String, names: Vec<String>) -> String {
    ears_core::text::without_name(&transcript, &names)
}

/// The user's "wrong => right" replacements.
#[derive(uniffi::Object)]
pub struct Replacements(ears_core::text::Replacements);

#[uniffi::export]
impl Replacements {
    /// Read the rules from a file; no file, no rules.
    #[uniffi::constructor]
    pub fn load(path: Option<String>) -> Arc<Self> {
        Arc::new(Self(path.map_or_else(ears_core::text::Replacements::empty, |p| ears_core::text::Replacements::load(&p))))
    }
    pub fn apply(&self, text: String) -> String { self.0.apply(&text) }
}

// ---- sound ----

/// The quietest moment between two positions of a recording: where to cut it in two.
#[uniffi::export]
pub fn quietest_point(samples: Vec<f32>, from: u64, to: u64) -> u64 {
    ears_core::cut::quietest_point(&samples, from as usize, to as usize) as u64
}

// ---- history ----

/// One transcription.
#[derive(uniffi::Record)]
pub struct Heard {
    /// When, in seconds since 1970.
    pub time: f64,
    pub text: String,
}

/// Every transcription, newest last.
#[derive(uniffi::Object)]
pub struct HistoryFile(Mutex<ears_core::history::History>);

#[uniffi::export]
impl HistoryFile {
    /// Read the file. Without a path the history is kept in memory only.
    #[uniffi::constructor]
    pub fn open(path: Option<String>) -> Arc<Self> {
        Arc::new(Self(Mutex::new(ears_core::history::History::open(path.map(Into::into)))))
    }
    pub fn items(&self) -> Vec<Heard> {
        self.0.lock().unwrap().items().iter().map(|h| Heard { time: h.time, text: h.text.clone() }).collect()
    }
    /// Remember one transcription; `time` is seconds since 1970.
    pub fn add(&self, text: String, time: f64) { self.0.lock().unwrap().add(&text, time) }
    /// Forget the newest transcription with this time and text. False when there is none or
    /// the file could not be written.
    pub fn remove(&self, time: f64, text: String) -> bool { self.0.lock().unwrap().remove(time, &text) }
    /// Keep at most `most` (0: all), the newest: the oldest go now and as new ones come.
    /// True when any went.
    pub fn keep(&self, most: u32) -> bool { self.0.lock().unwrap().keep(most as usize) }
}

// ---- the ears ----

use ears_core::machine::{self, Machine};

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum EarsPhase { Idle, Recording, Finishing }

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum CountdownKind { Silence, Escape, Limit }

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum QuietHow { Mute, Pause, Off }

/// Something the shell must do. Carried out in the order given.
#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum EarsEffect {
    /// Show or update the floating box. `dim`: placeholder text.
    ShowBox { text: String, dim: bool },
    HideBox,
    /// Loudness of the last chunk, for the level bars.
    Level { level: f32 },
    BoxCountdown { remaining: f64, total: f64, kind: CountdownKind },
    ClearCountdown,
    /// Take Esc as a system hot key, or give it back.
    HoldEscape { on: bool },
    /// Run the speech model and answer with `transcribed(job, …)`.
    Transcribe { job: u64, samples: Vec<f32> },
    /// Put `text` from one language into another (two-letter codes) and answer with
    /// `translated(job, …)`: the translation, or nothing when the text is not in `from`.
    Translate { job: u64, text: String, from: String, to: String },
    /// Silence the Mac's sound or pause what plays (`on`), or undo exactly that.
    QuietSound { on: bool, how: QuietHow },
    Copy { text: String },
    /// Put the text on the clipboard and press Cmd-V in the window in front. Never Return.
    Paste { text: String, app: String, known: bool },
    /// "Own" mode: hand the text to the handler and answer with `handler_answered(job, …)`.
    RunHandler { job: u64, text: String },
    /// Said after the wake word while the home session is on: send it there (`home_said`).
    ToHome { text: String },
    /// The setup window asked for this transcription instead of a paste.
    Captured { text: String },
    /// The history has a new entry.
    HistoryChanged,
    /// Watch this push-to-talk key from now on (the setting changed outside the app).
    ApplyKey { name: String },
    /// Use this speech model from now on (the setting changed outside the app).
    ApplyModel { id: String },
    /// A setting changed: the menu shows stale values.
    SettingsChanged,
    Log { line: String },
    /// Something happened that whoever reacts may react to: "listening", "heard",
    /// "unheard". The ears do not know who that is (a droid, or nobody).
    React { event: String },
}

/// How the ears are set up at start. The app fills this from the settings file, the
/// terminal program from its options.
#[derive(uniffi::Record, Clone, Debug)]
pub struct EarsOptions {
    /// The droid's names, the main one first.
    pub names: Vec<String>,
    pub wake: bool,
    /// "hold", "toggle" or "hybrid".
    pub press: String,
    pub pause: f64,
    pub max_length: f64,
    /// "mute", "pause" or "off".
    pub quiet: String,
    pub paste_elsewhere: bool,
    pub own_mode: bool,
    pub print_only: bool,
    /// Name of the push-to-talk key, as the shell understands it.
    pub key: String,
    /// Id of the speech model in use.
    pub model: String,
    /// The settings file: settings changed in the menu are saved there, and changes made to
    /// it from outside are picked up while running. None: neither.
    pub settings_path: Option<String>,
    pub replacements_path: Option<String>,
    pub history_path: Option<String>,
}

/// The settings as they are now, for the menu.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct EarsSettings {
    pub names: Vec<String>,
    pub wake: bool,
    pub pause: f64,
    pub quiet: QuietHow,
    pub paste_elsewhere: bool,
    pub own_mode: bool,
    pub key: String,
    pub model: String,
}

pub fn quiet_of(text: &str) -> machine::Quiet {
    match text { "pause" | "on" => machine::Quiet::Pause, "off" => machine::Quiet::Off, _ => machine::Quiet::Mute }
}
pub fn quiet_word(quiet: machine::Quiet) -> &'static str {
    match quiet { machine::Quiet::Mute => "mute", machine::Quiet::Pause => "pause", machine::Quiet::Off => "off" }
}
pub fn quiet_how(quiet: machine::Quiet) -> QuietHow {
    match quiet { machine::Quiet::Mute => QuietHow::Mute, machine::Quiet::Pause => QuietHow::Pause, machine::Quiet::Off => QuietHow::Off }
}
pub fn press_of(text: &str) -> machine::Press {
    match text { "hold" => machine::Press::Hold, "toggle" => machine::Press::Toggle, _ => machine::Press::Hybrid }
}
pub fn names_of(text: &str) -> Vec<String> {
    text.split(',').map(ears_core::text::normalize).filter(|n| !n.is_empty()).collect()
}

struct EarsState {
    machine: Machine,
    key: String,
    model: String,
    settings: Option<relay_core::settings::Settings>,
    /// When the settings file was last looked at, and what it looked like then.
    settings_checked: f64,
    settings_stamp: Option<std::time::SystemTime>,
    replacements_path: Option<String>,
    /// How many transcriptions the history keeps (0: all), as last read.
    history_keep: usize,
}

/// The ears' decisions: the recording machine, with the settings file and the history
/// attached. The shell reports events and carries out the effects.
#[derive(uniffi::Object)]
pub struct EarsCore {
    state: Mutex<EarsState>,
    history: Arc<HistoryFile>,
}

impl EarsCore {
    /// Turn the machine's effects into the shell's, doing here what needs no shell: the
    /// history.
    fn out(&self, effects: Vec<machine::Effect>) -> Vec<EarsEffect> {
        use machine::Effect as E;
        let mut out = Vec::with_capacity(effects.len());
        for effect in effects {
            out.push(match effect {
                E::ShowBox { text, dim } => EarsEffect::ShowBox { text, dim },
                E::HideBox => EarsEffect::HideBox,
                E::Level { level } => EarsEffect::Level { level },
                E::BoxCountdown { remaining, total, kind } => EarsEffect::BoxCountdown {
                    remaining, total,
                    kind: match kind {
                        machine::Countdown::Silence => CountdownKind::Silence,
                        machine::Countdown::Escape => CountdownKind::Escape,
                        machine::Countdown::Limit => CountdownKind::Limit,
                    },
                },
                E::ClearCountdown => EarsEffect::ClearCountdown,
                E::HoldEscape { on } => EarsEffect::HoldEscape { on },
                E::Transcribe { job, samples, .. } => EarsEffect::Transcribe { job, samples },
                E::Translate { job, text, from, to } => EarsEffect::Translate { job, text, from, to },
                E::QuietSound { on, how } => EarsEffect::QuietSound { on, how: quiet_how(how) },
                E::Copy { text } => EarsEffect::Copy { text },
                E::Paste { text, app, known } => EarsEffect::Paste { text, app, known },
                E::RunHandler { job, text } => EarsEffect::RunHandler { job, text },
                E::ToHome { text } => EarsEffect::ToHome { text },
                E::Captured { text } => EarsEffect::Captured { text },
                E::Log { line } => EarsEffect::Log { line },
                E::Remember { text } => {
                    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
                    self.history.add(text, time);
                    EarsEffect::HistoryChanged
                }
                E::React { event } => EarsEffect::React { event: event.to_string() },
            });
        }
        out
    }

    fn save(state: &mut EarsState, key: &str, value: &str) {
        if let Some(settings) = &state.settings {
            let _ = settings.set(key, value);
            state.settings_stamp = std::fs::metadata(settings.path()).and_then(|m| m.modified()).ok();
        }
    }

    /// The settings file changed on disk (`earsctl …`): take over what is different.
    fn reload(state: &mut EarsState) -> Vec<EarsEffect> {
        let Some(settings) = &state.settings else { return vec![] };
        let stamp = std::fs::metadata(settings.path()).and_then(|m| m.modified()).ok();
        if stamp == state.settings_stamp { return vec![] }
        state.settings_stamp = stamp;
        let mut changed: Vec<String> = Vec::new();
        let mut effects = Vec::new();
        let config = &mut state.machine.config;

        let names = names_of(&settings.get_or("ears_names", "claudito"));
        if names != config.names { changed.push(format!("names {}", names.join(","))); config.names = names }
        let wake = settings.get_or("ears_wake", "on") != "off";
        if wake != config.wake { changed.push(format!("start by name {}", if wake { "on" } else { "off" })); config.wake = wake }
        let pause = settings.get_or("ears_pause", "2.5").parse::<f64>().unwrap_or(2.5).max(0.8);
        if pause != config.pause { changed.push(format!("pause {pause} s")); config.pause = pause }
        let press = press_of(&settings.get_or("ears_press", "hybrid"));
        if press != config.press { changed.push(format!("press {}", settings.get_or("ears_press", "hybrid"))); config.press = press }
        let paste_elsewhere = settings.get_or("ears_other", "paste") != "off";
        if paste_elsewhere != config.paste_elsewhere { changed.push(format!("other windows {}", if paste_elsewhere { "paste" } else { "off" })); config.paste_elsewhere = paste_elsewhere }
        let translate = machine::Translation::of(&settings.get_or("ears_translate", "off"));
        if translate != config.translate {
            changed.push(format!("translation {}", translate.as_ref().map_or("off".to_string(), machine::Translation::word)));
            config.translate = translate;
        }
        let to_home = settings.get_or(relay_core::home::SWITCH, "off") == "on";
        if to_home != config.to_home { changed.push(format!("wake word to the home session {}", if to_home { "on" } else { "off" })); config.to_home = to_home }
        let own_mode = settings.get_or("ears_mode", "session") == "own";
        if own_mode != config.own_mode { changed.push(format!("mode {}", if own_mode { "own" } else { "session" })); config.own_mode = own_mode }
        let quiet = quiet_of(&settings.get_or("ears_media", "mute"));
        // Not while the sound is muted for a recording: it is picked up on the next look.
        if quiet != state.machine.config.quiet {
            if state.machine.set_quiet(quiet) { changed.push(format!("while recording {}", quiet_word(quiet))) } else { state.settings_stamp = None }
        }
        let key = settings.get_or("ears_key", "right_option");
        if key != state.key {
            changed.push(format!("key {key}"));
            state.key = key.clone();
            effects.push(EarsEffect::ApplyKey { name: key });
        }
        let keep = ears_core::history::keep_of(&settings.get_or("history_keep", "0"));
        if keep != state.history_keep { changed.push(format!("history keeps {}", if keep == 0 { "all".to_string() } else { keep.to_string() })); state.history_keep = keep }
        let model = settings.get_or("ears_model", "parakeet-v3");
        if model != state.model {
            changed.push(format!("speech model {model}"));
            state.model = model.clone();
            effects.push(EarsEffect::ApplyModel { id: model });
        }
        if !changed.is_empty() {
            effects.push(EarsEffect::Log { line: format!("settings changed outside the app: {}", changed.join(" · ")) });
            effects.push(EarsEffect::SettingsChanged);
        }
        effects
    }
}

#[uniffi::export]
impl EarsCore {
    #[uniffi::constructor]
    pub fn new(options: EarsOptions) -> Arc<Self> {
        let config = machine::Config {
            names: options.names.iter().map(|n| ears_core::text::normalize(n)).filter(|n| !n.is_empty()).collect(),
            wake: options.wake,
            press: press_of(&options.press),
            pause: options.pause,
            max_length: options.max_length,
            quiet: quiet_of(&options.quiet),
            paste_elsewhere: options.paste_elsewhere,
            own_mode: options.own_mode,
            print_only: options.print_only,
            translate: None,
            to_home: false,
        };
        let replacements = options.replacements_path.as_deref().map_or_else(ears_core::text::Replacements::empty, ears_core::text::Replacements::load);
        let settings = options.settings_path.map(relay_core::settings::Settings::new);
        // Not among the options a start is given: read where it is kept.
        let mut config = config;
        config.translate = settings.as_ref().and_then(|s| machine::Translation::of(&s.get_or("ears_translate", "off")));
        config.to_home = settings.as_ref().is_some_and(|s| s.get_or(relay_core::home::SWITCH, "off") == "on");
        let settings_stamp = settings.as_ref().and_then(|s| std::fs::metadata(s.path()).and_then(|m| m.modified()).ok());
        let history_keep = settings.as_ref().map_or(0, |s| ears_core::history::keep_of(&s.get_or("history_keep", "0")));
        let history = HistoryFile::open(options.history_path);
        history.keep(history_keep as u32);
        Arc::new(Self {
            state: Mutex::new(EarsState { machine: Machine::new(config, replacements), key: options.key, model: options.model,
                                          settings, settings_checked: f64::NEG_INFINITY, settings_stamp,
                                          replacements_path: options.replacements_path.clone(), history_keep }),
            history,
        })
    }

    // ---- what happened ----

    /// One chunk from the microphone: 16 kHz, mono. `now`: seconds on a clock that never jumps.
    pub fn audio(&self, samples: Vec<f32>, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.audio(&samples, now);
        self.out(effects)
    }

    /// Ten times a second, whether sound arrives or not.
    pub fn tick(&self, now: f64) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        let mut extra = Vec::new();
        if now - state.settings_checked >= 1.0 {
            state.settings_checked = now;
            extra = Self::reload(&mut state);
            if self.history.keep(state.history_keep as u32) { extra.push(EarsEffect::HistoryChanged) }
        }
        let effects = state.machine.tick(now);
        drop(state);
        let mut out = self.out(effects);
        out.extend(extra);
        out
    }

    pub fn key_down(&self, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.key_down(now);
        self.out(effects)
    }

    pub fn key_up(&self, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.key_up(now);
        self.out(effects)
    }

    /// Esc was pressed. It only means something while recording.
    pub fn escape(&self, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.escape(now);
        self.out(effects)
    }

    /// A saved prompt was picked in the box: it goes where the words would have gone, and
    /// the recording is thrown away. Only while recording.
    pub fn instead(&self, text: String, front_app: Option<String>, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.instead(&text, front_app.as_deref(), now);
        self.out(effects)
    }

    /// The menu's "Start recording / Stop and paste".
    pub fn toggle(&self, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.toggle(now);
        self.out(effects)
    }

    /// The speech model finished a job. `front_app`: bundle id of the app in front right now.
    pub fn transcribed(&self, job: u64, text: String, front_app: Option<String>, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.transcribed(job, &text, front_app.as_deref(), now);
        self.out(effects)
    }

    /// The translator is done: the translation, or nothing when the words were not in the
    /// language to translate from or it could not be done.
    pub fn translated(&self, job: u64, text: Option<String>, front_app: Option<String>, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.translated(job, text.as_deref(), front_app.as_deref(), now);
        self.out(effects)
    }

    /// "Own" mode: the handler is done; `answer` is what it printed.
    pub fn handler_answered(&self, job: u64, answer: String, now: f64) -> Vec<EarsEffect> {
        let effects = self.state.lock().unwrap().machine.handler_answered(job, &answer, now);
        self.out(effects)
    }

    // ---- settings changed in the menu ----

    /// A new main name. The other names stay only when the main one did not change.
    pub fn set_name(&self, name: String) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        if !state.machine.set_name(&name) { return vec![] }
        let clean = state.machine.config.names[0].clone();
        Self::save(&mut state, "ears_names", &clean);
        vec![EarsEffect::Log { line: format!("setting: name {clean}") }, EarsEffect::SettingsChanged]
    }

    pub fn set_wake(&self, on: bool) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        state.machine.config.wake = on;
        Self::save(&mut state, "ears_wake", if on { "on" } else { "off" });
        vec![EarsEffect::Log { line: format!("setting: start by name {}", if on { "on" } else { "off" }) }, EarsEffect::SettingsChanged]
    }

    pub fn set_pause(&self, seconds: f64) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        state.machine.config.pause = seconds;
        Self::save(&mut state, "ears_pause", &format!("{seconds}"));
        vec![EarsEffect::Log { line: format!("setting: pause {seconds:?} s") }, EarsEffect::SettingsChanged]
    }

    /// "mute", "pause" or "off". Nothing happens while a recording runs.
    pub fn set_quiet(&self, mode: String) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        if !state.machine.set_quiet(quiet_of(&mode)) { return vec![] }
        Self::save(&mut state, "ears_media", &mode);
        vec![EarsEffect::Log { line: format!("setting: while recording {mode}") }, EarsEffect::SettingsChanged]
    }

    /// The shell watches another key now: remember it.
    pub fn set_key(&self, name: String) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        state.key = name.clone();
        Self::save(&mut state, "ears_key", &name);
        vec![EarsEffect::Log { line: format!("setting: key {name}") }, EarsEffect::SettingsChanged]
    }

    /// Another speech model is loaded and in use: remember it.
    pub fn set_model(&self, id: String, name: String) -> Vec<EarsEffect> {
        let mut state = self.state.lock().unwrap();
        if state.model == id { return vec![] }
        state.model = id.clone();
        Self::save(&mut state, "ears_model", &id);
        vec![EarsEffect::Log { line: format!("setting: speech model {name}") }, EarsEffect::SettingsChanged]
    }

    /// The "wrong => right" rules in the replacements file, in order.
    pub fn replacement_rules(&self) -> Vec<ReplacementRule> {
        let state = self.state.lock().unwrap();
        let text = state.replacements_path.as_deref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        ears_core::text::replacement_pairs(&text).into_iter().map(|(wrong, right)| ReplacementRule { wrong, right }).collect()
    }

    /// Write these rules to the replacements file (its "#" lines stay) and use them from
    /// the next transcription on. Answers how many rules are in use now; -1 when the file
    /// could not be written — the old rules then stay.
    pub fn save_replacement_rules(&self, rules: Vec<ReplacementRule>) -> i32 {
        let mut state = self.state.lock().unwrap();
        let Some(path) = state.replacements_path.clone() else { return -1 };
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let pairs: Vec<(String, String)> = rules.into_iter().map(|r| (r.wrong, r.right)).collect();
        let text = ears_core::text::replacements_text(&old, &pairs);
        let temporary = format!("{path}.tmp{}", std::process::id());
        if std::fs::write(&temporary, &text).and_then(|_| std::fs::rename(&temporary, &path)).is_err() {
            let _ = std::fs::remove_file(&temporary);
            return -1;
        }
        state.machine.replacements = ears_core::text::Replacements::parse(&text);
        state.machine.replacements.len() as i32
    }

    /// Save any other setting (setup_done).
    pub fn save_setting(&self, key: String, value: String) {
        let mut state = self.state.lock().unwrap();
        Self::save(&mut state, &key, &value);
    }

    /// The setup window takes the next transcriptions instead of a paste.
    pub fn set_capture(&self, on: bool) { self.state.lock().unwrap().machine.set_capture(on) }

    /// False while there is no speech model to listen with.
    pub fn set_can_transcribe(&self, on: bool) { self.state.lock().unwrap().machine.set_can_transcribe(on) }

    // ---- how things are ----

    pub fn phase(&self) -> EarsPhase {
        match self.state.lock().unwrap().machine.phase() {
            machine::Phase::Idle => EarsPhase::Idle,
            machine::Phase::Recording => EarsPhase::Recording,
            machine::Phase::Finishing => EarsPhase::Finishing,
        }
    }

    /// The name starts a recording.
    pub fn listening(&self) -> bool { self.state.lock().unwrap().machine.listening() }

    pub fn settings(&self) -> EarsSettings {
        let state = self.state.lock().unwrap();
        let config = &state.machine.config;
        EarsSettings {
            names: config.names.clone(), wake: config.wake, pause: config.pause, quiet: quiet_how(config.quiet),
            paste_elsewhere: config.paste_elsewhere, own_mode: config.own_mode, key: state.key.clone(), model: state.model.clone(),
        }
    }

    pub fn history(&self) -> Arc<HistoryFile> { self.history.clone() }
}

/// One "wrong => right" rule.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct ReplacementRule {
    pub wrong: String,
    pub right: String,
}

/// True for the apps where Claude is answered anyway: Claude itself, terminals, editors.
#[uniffi::export]
pub fn is_claude_app(bundle: String) -> bool { ears_core::machine::CLAUDE_APPS.contains(&bundle.as_str()) }

uniffi::setup_scaffolding!();

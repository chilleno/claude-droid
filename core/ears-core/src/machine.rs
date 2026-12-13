//! The ears as a state machine: what happened goes in, what to do comes out.
//!
//! No microphone, no keyboard, no clock and no speech model in here. The shell reports each
//! chunk of sound, each key, each finished transcription, and the time (`now`, seconds on a
//! clock that never jumps); every call returns the list of [`Effect`]s the shell must carry
//! out, in order. That makes every behaviour here testable by feeding events and comparing
//! effects — see `tests/ears_machine.rs`.

use crate::cut::quietest_point;
use crate::text::{normalize, starts_with_name, without_name, Replacements};
use std::collections::HashMap;

pub const SAMPLE_RATE: usize = 16000;
/// "Long ago": a moment every `now` is after.
const NEVER: f64 = f64::NEG_INFINITY;
/// A first Esc asks; a second one within this many seconds cancels.
const ESCAPE_WINDOW: f64 = 3.0;
/// Shorter than this (0.3 s) was a slip of the key, not speech.
const SLIP: usize = 4800;
/// The live preview is redone this often while recording. A phone's live words too (`live`).
pub const PREVIEW_EVERY: f64 = 0.8;
/// No live preview before this much sound (0.5 s).
pub const PREVIEW_FROM: usize = 8000;
/// How much sound is kept while idle, to catch the name and what follows it (6 s).
const RECENT: usize = 96000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase { Idle, Recording, Finishing }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source { Key, Voice }

/// How the push-to-talk key works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Speak while the key is down.
    Hold,
    /// Press to start, press to stop.
    Toggle,
    /// A long press is hold, a short tap is toggle.
    Hybrid,
}

/// What to do with sound from the Mac while recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quiet { Mute, Pause, Off }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Countdown {
    /// A recording started by voice ends when this runs out; speaking again resets it.
    Silence,
    /// Esc was pressed once: a second press before this runs out cancels.
    Escape,
    /// The longest recording is about to be reached.
    Limit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind { NameCheck, Preview, Final }

/// Something the shell must do.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Show or update the floating box. `dim`: placeholder text ("Listening…").
    ShowBox { text: String, dim: bool },
    HideBox,
    /// Loudness of the last chunk, for the level bars (box and setup window).
    Level { level: f32 },
    BoxCountdown { remaining: f64, total: f64, kind: Countdown },
    ClearCountdown,
    /// Take Esc for ourselves (while recording), or give it back.
    HoldEscape { on: bool },
    /// Put this text into another language and answer with `translated(job, …)`: the
    /// translation, or nothing when the text is not in `from` or it could not be done.
    Translate { job: u64, text: String, from: String, to: String },
    /// Run the speech model on these samples and answer with `transcribed(job, …)`.
    Transcribe { job: u64, kind: JobKind, samples: Vec<f32> },
    /// Recording started / is over: silence the Mac's sound or pause what plays, or undo that.
    QuietSound { on: bool, how: Quiet },
    Copy { text: String },
    /// Put the text on the clipboard and press Cmd-V in the window in front. Never Return.
    /// `app` is that window's app (bundle id); `known` says it is Claude, a terminal or an editor.
    Paste { text: String, app: String, known: bool },
    /// "Own" mode: hand the text to the handler and answer with `handler_answered(job, …)`.
    RunHandler { job: u64, text: String },
    /// What was said after the wake word, for the home session (it is on): sent there,
    /// never pasted into the window in front.
    ToHome { text: String },
    /// The setup window asked for the next transcription instead of a paste.
    Captured { text: String },
    /// Keep this transcription in the history.
    Remember { text: String },
    /// Let the droid react: "listening", "heard", "unheard".
    React { event: &'static str },
    Log { line: String },
}

/// The settings the machine works by. All of them can change while it runs.
#[derive(Clone, Debug)]
pub struct Config {
    /// The droid's names, normalized; the first is the main one. Empty: key only.
    pub names: Vec<String>,
    /// False: the name does not start a recording.
    pub wake: bool,
    pub press: Press,
    /// A recording started by voice ends after this much silence, in seconds.
    pub pause: f64,
    /// The longest single recording, in seconds. It is sent when this is reached.
    pub max_length: f64,
    pub quiet: Quiet,
    /// False: do not paste into a window that is not Claude or a terminal.
    pub paste_elsewhere: bool,
    /// "Own" mode: the text goes to the handler (a separate Claude) instead of being pasted.
    pub own_mode: bool,
    /// Only show and log the text (the terminal's `--print-only`).
    pub print_only: bool,
    /// What was said in one language is put into another before it is pasted.
    pub translate: Option<Translation>,
    /// The home session is on: what is said after the wake word goes to it.
    pub to_home: bool,
}

/// From which language into which, as two-letter codes: "es" into "en".
#[derive(Clone, Debug, PartialEq)]
pub struct Translation {
    pub from: String,
    pub to: String,
}

impl Translation {
    /// The `ears_translate` setting: "es-en", "en-es", …; anything else (and "off") is none.
    pub fn of(setting: &str) -> Option<Translation> {
        let (from, to) = setting.split_once('-')?;
        let fine = |code: &str| code.len() == 2 && code.chars().all(|c| c.is_ascii_lowercase());
        (fine(from) && fine(to) && from != to).then(|| Translation { from: from.to_string(), to: to.to_string() })
    }
    pub fn word(&self) -> String { format!("{}-{}", self.from, self.to) }
}

impl Default for Config {
    fn default() -> Self {
        Self { names: vec![], wake: true, press: Press::Hybrid, pause: 2.5, max_length: 1200.0, quiet: Quiet::Mute,
               paste_elsewhere: true, own_mode: false, print_only: false, translate: None, to_home: false }
    }
}

/// Apps where dictating to Claude is the normal thing: Claude itself, terminals, editors.
pub const CLAUDE_APPS: &[&str] = &[
    "com.anthropic.claudefordesktop", "com.apple.Terminal", "com.googlecode.iterm2", "dev.warp.Warp-Stable",
    "com.mitchellh.ghostty", "net.kovidgoyal.kitty", "org.alacritty", "com.github.wez.wezterm",
    "com.microsoft.VSCode", "com.todesktop.230313mzl4w4u92", "dev.zed.Zed",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Job {
    NameCheck,
    /// The part of a long recording that is transcribed once and then kept.
    PreviewSettled { recording: u64 },
    PreviewTail { recording: u64 },
    Final { recording: u64 },
    Handler { recording: u64 },
    /// The words are with the translator.
    Translate { recording: u64 },
}


/// A preview pass in flight: one or two transcriptions whose results belong together.
struct Preview {
    recording: u64,
    /// Frozen text before this pass.
    before: String,
    /// Samples that become frozen when this pass succeeds (0: nothing new freezes).
    advance: usize,
    settled: Option<String>,
    text: Option<String>,
}

pub struct Machine {
    pub config: Config,
    pub replacements: Replacements,
    phase: Phase,
    source: Source,
    /// The recording in progress.
    audio: Vec<f32>,
    /// Changes with every recording; late results are dropped.
    recording: u64,
    pressed_at: f64,
    /// Toggle: recording continues after the key came up.
    latched: bool,
    /// First Esc pressed: a second one before this cancels.
    escape_armed_until: f64,
    countdown_shown: bool,

    // while idle: the last seconds of sound, and where the current burst of speech began
    recent: Vec<f32>,
    noise_floor: f64,
    loud_chunks: u32,
    quiet_for: f64,
    /// Samples since speech started; 0 = no burst.
    burst_samples: usize,
    burst_checked: bool,
    checking: bool,
    // voice-started recordings end by themselves
    heard_speech: bool,
    retried: bool,

    // live preview
    preview: Option<Preview>,
    frozen_text: String,
    frozen_samples: usize,
    frozen_recording: u64,
    next_preview_at: f64,

    jobs: HashMap<u64, Job>,
    next_job: u64,
    /// The box stays up until this moment, then the machine is idle again.
    idle_at: Option<f64>,
    /// "Own" mode: the text the handler is working on, for the paste it may ask for.
    handed_over: String,
    /// What was said, while its translation is being made.
    said: String,
    /// The setup window takes the next transcription instead of a paste.
    capture: bool,
    /// False while there is no speech model to listen with (setup, model not downloaded).
    can_transcribe: bool,
}

impl Machine {
    pub fn new(config: Config, replacements: Replacements) -> Self {
        Self {
            config, replacements,
            phase: Phase::Idle, source: Source::Key, audio: Vec::new(), recording: 0, pressed_at: NEVER, latched: false,
            escape_armed_until: NEVER, countdown_shown: false,
            recent: Vec::new(), noise_floor: 0.004, loud_chunks: 0, quiet_for: 0.0, burst_samples: 0, burst_checked: false, checking: false,
            heard_speech: false, retried: false,
            preview: None, frozen_text: String::new(), frozen_samples: 0, frozen_recording: 0, next_preview_at: NEVER,
            jobs: HashMap::new(), next_job: 0, idle_at: None, handed_over: String::new(), said: String::new(), capture: false, can_transcribe: true,
        }
    }

    pub fn phase(&self) -> Phase { self.phase }
    pub fn source(&self) -> Source { self.source }
    /// The name starts a recording.
    pub fn listening(&self) -> bool { self.config.wake && !self.config.names.is_empty() }
    pub fn set_capture(&mut self, on: bool) { self.capture = on }
    pub fn set_can_transcribe(&mut self, on: bool) { self.can_transcribe = on }

    /// A new main name. The other names stay only when the main one did not change.
    /// False when nothing changed.
    pub fn set_name(&mut self, name: &str) -> bool {
        let clean = normalize(name);
        if clean.is_empty() || self.config.names.first() == Some(&clean) { return false }
        self.config.names = vec![clean];
        true
    }

    /// What to do with the Mac's sound while recording. False (and no change) while a
    /// recording is running: the sound is muted for it right now.
    pub fn set_quiet(&mut self, quiet: Quiet) -> bool {
        if self.phase != Phase::Idle { return false }
        self.config.quiet = quiet;
        true
    }

    fn job(&mut self, job: Job) -> u64 {
        self.next_job += 1;
        self.jobs.insert(self.next_job, job);
        self.next_job
    }

    fn log(effects: &mut Vec<Effect>, line: impl Into<String>) { effects.push(Effect::Log { line: line.into() }) }

    /// Esc belongs to us only while recording; the rest of the time it is the apps' own.
    fn set_phase(&mut self, phase: Phase, effects: &mut Vec<Effect>) {
        if (phase == Phase::Recording) != (self.phase == Phase::Recording) {
            effects.push(Effect::HoldEscape { on: phase == Phase::Recording });
        }
        self.phase = phase;
    }

    fn clear_countdown(&mut self, effects: &mut Vec<Effect>) {
        if self.countdown_shown { effects.push(Effect::ClearCountdown) }
        self.countdown_shown = false;
    }

    fn quiet_off(&self, effects: &mut Vec<Effect>) {
        effects.push(Effect::QuietSound { on: false, how: self.config.quiet });
    }

    // ---- sound ----

    /// One chunk from the microphone, 16 kHz mono.
    pub fn audio(&mut self, samples: &[f32], _now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        if samples.is_empty() { return effects }
        let seconds = samples.len() as f64 / SAMPLE_RATE as f64;
        let level = ((samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()) as f64;
        let loud = level > (self.noise_floor * 3.0).max(0.012);
        effects.push(Effect::Level { level: level as f32 });

        match self.phase {
            Phase::Recording => {
                self.audio.extend_from_slice(samples);
                if loud { self.heard_speech = true; self.quiet_for = 0.0 } else { self.quiet_for += seconds }
                let length = self.audio.len() as f64 / SAMPLE_RATE as f64;
                if length > self.config.max_length {
                    Self::log(&mut effects, format!("    (recording limit reached: {} s)", self.config.max_length as i64));
                    self.finish(&mut effects);
                    return effects;
                }
                // A recording started by voice ends when the speaker goes quiet.
                if self.source == Source::Voice
                    && ((self.heard_speech && self.quiet_for >= self.config.pause && length >= 1.2) || (!self.heard_speech && length >= 7.0)) {
                    self.finish(&mut effects);
                }
            }
            Phase::Idle => {
                self.recent.extend_from_slice(samples);
                if self.recent.len() > RECENT { self.recent.drain(..self.recent.len() - RECENT); }
                if !loud { self.noise_floor = self.noise_floor * 0.98 + level.min(0.05) * 0.02 }
                if !self.listening() {
                    self.loud_chunks = 0;
                    self.burst_samples = 0;
                    return effects;
                }
                // Voice start: when someone begins to speak, look at the first moment for the name.
                if loud { self.loud_chunks += 1; self.quiet_for = 0.0 } else { self.loud_chunks = 0; self.quiet_for += seconds }
                if self.burst_samples == 0 {
                    if self.loud_chunks >= 2 { self.burst_samples = samples.len() * 2 + 4800; self.burst_checked = false }
                } else {
                    self.burst_samples += samples.len();
                    if self.quiet_for >= 0.8 { self.burst_samples = 0; return effects } // the burst is over
                    if !self.burst_checked && !self.checking && self.burst_samples >= 24000 { self.check_for_name(&mut effects) }
                }
            }
            Phase::Finishing => {}
        }
        effects
    }

    /// Ten times a second, whether sound arrives or not: countdowns, the live preview, and
    /// the moment the box goes away after a transcription was shown.
    pub fn tick(&mut self, now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.idle_at.is_some_and(|at| now >= at) {
            self.idle_at = None;
            effects.push(Effect::HideBox);
            self.set_phase(Phase::Idle, &mut effects);
        }
        if self.phase == Phase::Recording {
            let length = self.audio.len() as f64 / SAMPLE_RATE as f64;
            let escape_left = self.escape_armed_until - now;
            let (pause, max) = (self.config.pause, self.config.max_length);
            let countdown = if escape_left > 0.0 {
                Some((escape_left, ESCAPE_WINDOW, Countdown::Escape))
            } else if self.source == Source::Voice && self.heard_speech && self.quiet_for >= 0.6 {
                // Count the silence down in the box once it is noticeable, so a pause to think can be rescued.
                Some((pause - self.quiet_for, pause - 0.6, Countdown::Silence))
            } else if max - length <= 30.0 {
                // The longest recording is about to be reached: say so instead of cutting blind.
                Some((max - length, 30.0, Countdown::Limit))
            } else {
                None
            };
            match countdown {
                Some((remaining, total, kind)) => {
                    effects.push(Effect::BoxCountdown { remaining: remaining.max(0.0), total, kind });
                    self.countdown_shown = true;
                }
                None => self.clear_countdown(&mut effects),
            }
        }
        if now >= self.next_preview_at {
            self.next_preview_at = now + PREVIEW_EVERY;
            self.update_preview(&mut effects);
        }
        effects
    }

    // ---- voice start ----

    /// Does the speech that just began start with the droid's name?
    fn check_for_name(&mut self, effects: &mut Vec<Effect>) {
        self.burst_checked = true;
        if !self.can_transcribe { return } // nothing to listen with yet
        self.checking = true;
        let snippet = self.recent[self.recent.len() - self.recent.len().min(self.burst_samples)..].to_vec();
        let job = self.job(Job::NameCheck);
        effects.push(Effect::Transcribe { job, kind: JobKind::NameCheck, samples: snippet });
    }

    // ---- key ----

    pub fn key_down(&mut self, now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        match self.phase {
            Phase::Idle => {
                self.pressed_at = now;
                self.latched = false;
                self.begin(Source::Key, Vec::new(), &mut effects);
            }
            // a second press ends a toggled recording, and one started by voice
            Phase::Recording => if self.latched || self.source == Source::Voice { self.finish(&mut effects) },
            Phase::Finishing => {}
        }
        effects
    }

    pub fn key_up(&mut self, now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.phase != Phase::Recording || self.source != Source::Key || self.latched { return effects }
        let held = now - self.pressed_at;
        match self.config.press {
            Press::Hold => self.finish(&mut effects),
            Press::Toggle => self.latched = true,
            Press::Hybrid => if held >= 0.45 { self.finish(&mut effects) } else { self.latched = true },
        }
        effects
    }

    /// The menu's button: start a recording that runs until it is pressed again (or the key is).
    pub fn toggle(&mut self, now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        match self.phase {
            Phase::Idle => {
                self.pressed_at = now;
                self.begin(Source::Key, Vec::new(), &mut effects);
                self.latched = true;
            }
            Phase::Recording => self.finish(&mut effects),
            Phase::Finishing => {}
        }
        effects
    }

    /// Esc while recording: the first press asks, a second within 3 s cancels.
    pub fn escape(&mut self, now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.phase != Phase::Recording { return effects }
        if now < self.escape_armed_until {
            self.cancel(&mut effects);
        } else {
            Self::log(&mut effects, "    Esc: press again within 3 s to cancel");
            self.escape_armed_until = now + ESCAPE_WINDOW;
            effects.push(Effect::BoxCountdown { remaining: ESCAPE_WINDOW, total: ESCAPE_WINDOW, kind: Countdown::Escape });
            self.countdown_shown = true;
        }
        effects
    }

    /// A saved prompt was picked in the box while recording: the recording ends, what was
    /// said is thrown away, and the prompt goes where the words would have gone — to
    /// whoever captures them, else pasted into the window in front. It was not said, so it
    /// is not in the history; it is on the clipboard. Return is never pressed.
    pub fn instead(&mut self, text: &str, front_app: Option<&str>, _now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        let text = text.trim();
        if self.phase != Phase::Recording || text.is_empty() { return effects }
        self.escape_armed_until = NEVER;
        self.recording += 1;
        self.audio.clear();
        self.recent.clear();
        self.preview = None;
        self.clear_countdown(&mut effects);
        Self::log(&mut effects, "    (a saved prompt instead of the words)");
        effects.push(Effect::Copy { text: text.to_string() });
        self.quiet_off(&mut effects);
        if self.capture { effects.push(Effect::Captured { text: text.to_string() }) } else { self.paste_in_front(text, front_app, &mut effects) }
        effects.push(Effect::HideBox);
        self.set_phase(Phase::Idle, &mut effects);
        effects
    }

    fn cancel(&mut self, effects: &mut Vec<Effect>) {
        self.escape_armed_until = NEVER;
        self.recording += 1;
        self.audio.clear();
        self.recent.clear();
        self.clear_countdown(effects);
        effects.push(Effect::HideBox);
        self.set_phase(Phase::Idle, effects);
        effects.push(Effect::React { event: "unheard" });
        self.quiet_off(effects);
        Self::log(effects, "    (cancelled)");
    }

    // ---- recording ----

    fn begin(&mut self, from: Source, spoken: Vec<f32>, effects: &mut Vec<Effect>) {
        self.escape_armed_until = NEVER;
        self.recording += 1;
        self.source = from;
        self.heard_speech = !spoken.is_empty();
        self.audio = spoken;
        self.quiet_for = 0.0;
        self.burst_samples = 0;
        self.idle_at = None;
        effects.push(Effect::ShowBox { text: "Listening…".into(), dim: true });
        self.set_phase(Phase::Recording, effects);
        effects.push(Effect::React { event: "listening" });
        effects.push(Effect::QuietSound { on: true, how: self.config.quiet });
    }

    fn finish(&mut self, effects: &mut Vec<Effect>) {
        if self.phase != Phase::Recording { return }
        self.set_phase(Phase::Finishing, effects);
        self.clear_countdown(effects);
        let samples = std::mem::take(&mut self.audio);
        if samples.len() < SLIP {
            // a slip of the key
            effects.push(Effect::HideBox);
            self.set_phase(Phase::Idle, effects);
            self.quiet_off(effects);
            return;
        }
        let job = self.job(Job::Final { recording: self.recording });
        effects.push(Effect::Transcribe { job, kind: JobKind::Final, samples });
    }

    /// While recording, show what has been understood so far.
    fn update_preview(&mut self, effects: &mut Vec<Effect>) {
        if self.phase != Phase::Recording || self.preview.is_some() || self.audio.len() < PREVIEW_FROM { return }
        if self.frozen_recording != self.recording || self.frozen_samples > self.audio.len() {
            self.frozen_recording = self.recording;
            self.frozen_samples = 0;
            self.frozen_text.clear();
        }
        // The whole text is shown, however long. To keep each pass quick, speech older than
        // about half a minute is transcribed once and kept ("frozen"); only the rest is redone.
        let tail = &self.audio[self.frozen_samples..];
        let mut preview = Preview { recording: self.recording, before: self.frozen_text.clone(), advance: 0, settled: None, text: None };
        let recording = self.recording;
        if let Some(advance) = preview_split(tail) {
            preview.advance = advance;
            let (settled, rest) = (tail[..advance].to_vec(), tail[advance..].to_vec());
            let first = self.job(Job::PreviewSettled { recording });
            let second = self.job(Job::PreviewTail { recording });
            effects.push(Effect::Transcribe { job: first, kind: JobKind::Preview, samples: settled });
            effects.push(Effect::Transcribe { job: second, kind: JobKind::Preview, samples: rest });
        } else {
            preview.settled = Some(String::new());
            let samples = tail.to_vec();
            let job = self.job(Job::PreviewTail { recording });
            effects.push(Effect::Transcribe { job, kind: JobKind::Preview, samples });
        }
        self.preview = Some(preview);
    }

    /// The speech model finished a job. `front_app`: the app in front right now (its bundle
    /// id), needed for a final text; `None` when unknown.
    pub fn transcribed(&mut self, job: u64, text: &str, front_app: Option<&str>, now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        let Some(job) = self.jobs.remove(&job) else { return effects };
        match job {
            Job::NameCheck => {
                self.checking = false;
                if self.phase != Phase::Idle || self.burst_samples == 0 || !starts_with_name(text, &self.config.names) { return effects }
                Self::log(&mut effects, format!(">>> NAME HEARD (\"{text}\")"));
                // Keep everything said since the burst began: the instruction may follow at once.
                let spoken = self.recent[self.recent.len() - self.recent.len().min(self.burst_samples)..].to_vec();
                self.retried = false;
                self.begin(Source::Voice, spoken, &mut effects);
            }
            Job::PreviewSettled { recording } | Job::PreviewTail { recording } => {
                // A late answer for an earlier recording must not end up in this one's preview.
                if self.preview.as_ref().is_none_or(|p| p.recording != recording) { return effects }
                let Some(mut preview) = self.preview.take() else { return effects };
                if matches!(job, Job::PreviewSettled { .. }) { preview.settled = Some(text.to_string()) } else { preview.text = Some(text.to_string()) }
                let (Some(settled), Some(tail)) = (preview.settled.clone(), preview.text.clone()) else {
                    self.preview = Some(preview); // the other half is still to come
                    return effects;
                };
                if self.phase != Phase::Recording || self.recording != preview.recording { return effects }
                if preview.advance > 0 {
                    self.frozen_text = join(&preview.before, &settled);
                    self.frozen_samples += preview.advance;
                }
                let whole = join(&self.frozen_text, &tail);
                let shown = if self.source == Source::Voice { without_name(&whole, &self.config.names) } else { whole };
                if !shown.is_empty() { effects.push(Effect::ShowBox { text: shown, dim: false }) }
            }
            Job::Final { recording } => {
                let text = final_words(text, self.source == Source::Voice, &self.config.names, &self.replacements);
                match self.config.translate.clone() {
                    // The name is off and the misheard words are put right first: both would
                    // confuse a translator. What comes back goes on from `translated`.
                    Some(translation) if !text.is_empty() && self.recording == recording => {
                        let job = self.job(Job::Translate { recording });
                        effects.push(Effect::ShowBox { text: text.clone(), dim: false });
                        effects.push(Effect::Translate { job, text: text.clone(), from: translation.from, to: translation.to });
                        self.said = text;
                    }
                    _ => self.finished(&text, recording, front_app, now, &mut effects),
                }
            }
            Job::Handler { .. } | Job::Translate { .. } => {}
        }
        effects
    }

    /// The translator is done. `text`: the translation; `None` when the words were not in
    /// the language to translate from, or it could not be done — then they go on as said.
    pub fn translated(&mut self, job: u64, text: Option<&str>, front_app: Option<&str>, now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        let Some(Job::Translate { recording }) = self.jobs.remove(&job) else { return effects };
        let said = std::mem::take(&mut self.said);
        if text.is_some_and(|t| !t.trim().is_empty()) { Self::log(&mut effects, format!(">>> SAID: {said}")) }
        let text = translated_words(&said, text, &self.replacements);
        self.finished(&text, recording, front_app, now, &mut effects);
        effects
    }

    fn finished(&mut self, text: &str, recording: u64, front_app: Option<&str>, now: f64, effects: &mut Vec<Effect>) {
        if self.recording != recording { return }
        self.preview = None;
        if text.is_empty() {
            if self.source == Source::Voice && !self.retried {
                // Only the name was said: keep listening for the instruction itself.
                self.retried = true;
                Self::log(effects, "    (only the name — listening for the instruction)");
                self.recording += 1;
                self.audio.clear();
                self.heard_speech = false;
                self.quiet_for = 0.0;
                effects.push(Effect::ShowBox { text: "Listening…".into(), dim: true });
                self.set_phase(Phase::Recording, effects);
                return;
            }
            Self::log(effects, "    (nothing understood)");
            effects.push(Effect::React { event: "unheard" });
            effects.push(Effect::HideBox);
            self.set_phase(Phase::Idle, effects);
            self.quiet_off(effects);
            return;
        }
        Self::log(effects, format!(">>> HEARD: {text}"));
        effects.push(Effect::ShowBox { text: text.to_string(), dim: false });
        // Keep it: in the history, and on the clipboard in case it lands in the wrong window.
        effects.push(Effect::Remember { text: text.to_string() });
        effects.push(Effect::Copy { text: text.to_string() });
        effects.push(Effect::React { event: "heard" });
        self.quiet_off(effects);
        self.recent.clear();
        if self.config.print_only {
            self.idle_at = Some(now + 1.2);
        } else if self.capture {
            // the setup window shows it instead
            effects.push(Effect::Captured { text: text.to_string() });
            self.idle_at = Some(now + 0.8);
        } else if self.source == Source::Voice && self.config.to_home {
            // Started by the wake word: for the home session, whatever window is in front.
            effects.push(Effect::ToHome { text: text.to_string() });
            effects.push(Effect::HideBox);
            self.set_phase(Phase::Idle, effects);
        } else if self.config.own_mode {
            let job = self.job(Job::Handler { recording });
            self.handed_over = text.to_string();
            effects.push(Effect::RunHandler { job, text: text.to_string() });
        } else {
            self.paste_in_front(text, front_app, effects);
            effects.push(Effect::HideBox);
            self.set_phase(Phase::Idle, effects);
        }
    }

    /// Paste the words into the window in front — unless it is some other app and the user
    /// switched that off. Return is never pressed: sending is the user's.
    fn paste_in_front(&self, text: &str, front_app: Option<&str>, effects: &mut Vec<Effect>) {
        let app = front_app.unwrap_or("unknown");
        let known = CLAUDE_APPS.contains(&app);
        if !known && !self.config.paste_elsewhere {
            Self::log(effects, format!("    not pasted: the window in front ({app}) is not Claude or a terminal — the text is on the clipboard"));
            return;
        }
        effects.push(Effect::Paste { text: text.to_string(), app: app.to_string(), known });
    }

    /// "Own" mode: the handler (a separate Claude) is done with the text.
    pub fn handler_answered(&mut self, job: u64, answer: &str, _now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        let Some(Job::Handler { recording }) = self.jobs.remove(&job) else { return effects };
        if self.recording != recording { return effects }
        if answer.contains("PASTE_HERE") {
            // The handler found a Claude window in front and leaves the pasting to us.
            let place = answer.replace("PASTE_HERE", "").trim().to_string();
            effects.push(Effect::Paste { text: std::mem::take(&mut self.handed_over), app: place, known: true });
        } else if !answer.trim().is_empty() {
            Self::log(&mut effects, format!("    {}", answer.trim()));
        }
        effects.push(Effect::HideBox);
        self.set_phase(Phase::Idle, &mut effects);
        effects
    }
}

/// The words of a whole recording as they are used: the name taken off when the name began
/// it (`by_voice`), then the user's replacements, which put right what the speech model keeps
/// getting wrong. Before any translation: both would confuse a translator. What a phone heard
/// is made into words by this too, the same way.
pub fn final_words(transcript: &str, by_voice: bool, names: &[String], replacements: &Replacements) -> String {
    let spoken = if by_voice { without_name(transcript, names) } else { transcript.to_string() };
    replacements.apply(&spoken)
}

/// What the translator gave back (`None` or nothing: the words were not in the language to
/// translate from, or it could not be done), with the replacements once more: they also put
/// right what a translator keeps getting wrong. Without a translation, the words as said.
pub fn translated_words(said: &str, translation: Option<&str>, replacements: &Replacements) -> String {
    match translation.map(str::trim).filter(|t| !t.is_empty()) {
        Some(translation) => replacements.apply(translation),
        None => said.to_string(),
    }
}

/// Where a live preview freezes the older part of a long recording: past half a minute of
/// sound not yet frozen, the quietest moment between 16 and 26 seconds in; before that, none.
/// Each pass stays quick however long the recording gets.
pub fn preview_split(tail: &[f32]) -> Option<usize> {
    (tail.len() > SAMPLE_RATE * 30).then(|| quietest_point(tail, SAMPLE_RATE * 16, SAMPLE_RATE * 26))
}

pub(crate) fn join(a: &str, b: &str) -> String {
    [a, b].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ")
}

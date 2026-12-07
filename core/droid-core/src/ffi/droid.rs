//! The droid: the service that holds it, the Droid window's controls, the macro timeline, and following.

use std::sync::{Arc, Mutex};

// ---- the droid ----

use crate::droid::engine::Bluetooth;
use crate::droid::service::{ask_running_server, listen, Observer, Service, ServiceConfig, Status};

/// Where things stand with the droid, for the menu.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum DroidState {
    /// No droid service is running.
    Off,
    /// The system has not said yet whether this app may use Bluetooth: the permission prompt
    /// is open, or Bluetooth was refused.
    WaitingForBluetooth,
    BluetoothOff,
    /// Bluetooth is on and the droid is not there: it is off, or its remote holds the link.
    Looking,
    Connected,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DroidStatus {
    pub state: DroidState,
    /// True when the service runs inside this app; false when another program serves the port.
    pub here: bool,
    /// Personality the droid reported, -1 when not known.
    pub chip_id: i32,
    /// Name of the macro running now.
    pub macro_name: Option<String>,
}

#[derive(uniffi::Enum, Debug, PartialEq)]
pub enum DroidStart {
    Started,
    /// Another droid server already holds the port (started from a terminal); it is used as it is.
    AlreadyRunning,
    Failed { reason: String },
}

/// Told when the droid's state changes. Called from the service's own thread.
#[uniffi::export(with_foreign)]
pub trait DroidListener: Send + Sync {
    fn droid_changed(&self, status: DroidStatus);
}

pub(crate) fn status_here(status: &Status) -> DroidStatus {
    let state = if status.connected { DroidState::Connected } else {
        match status.bluetooth {
            Bluetooth::On => DroidState::Looking,
            Bluetooth::Off => DroidState::BluetoothOff,
            Bluetooth::Waiting | Bluetooth::Denied => DroidState::WaitingForBluetooth,
        }
    };
    DroidStatus { state, here: true, chip_id: status.chip_id, macro_name: status.macro_name.clone() }
}

/// What another server's /status answer means.
pub(crate) fn status_elsewhere(answer: Option<String>) -> DroidStatus {
    let state = match answer {
        Some(text) if text.contains(r#""connected":true"#) => DroidState::Connected,
        Some(text) if text.contains(r#""bluetooth":"off""#) => DroidState::BluetoothOff,
        Some(text) if text.contains(r#""ok":true"#) => DroidState::Looking,
        _ => DroidState::Off,
    };
    DroidStatus { state, here: false, chip_id: -1, macro_name: None }
}

struct HostObserver {
    log_file: std::path::PathBuf,
    listener: Arc<dyn DroidListener>,
    quit: tokio::sync::mpsc::UnboundedSender<()>,
}
impl Observer for HostObserver {
    fn log(&self, line: &str) {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&self.log_file) {
            let _ = writeln!(file, "{line}");
        }
    }
    fn status_changed(&self, status: &Status) { self.listener.droid_changed(status_here(status)) }
    fn quit_requested(&self) { let _ = self.quit.send(()); }
}

struct Running {
    service: Service,
    listener: Arc<dyn DroidListener>,
}


/// The droid service inside the app: Bluetooth link, macros, reactions and the HTTP API that
/// the Droid Controls window, `droidctl` and the Claude hooks use.
#[derive(uniffi::Object)]
pub struct DroidHost {
    port: u16,
    runtime: tokio::runtime::Runtime,
    running: Arc<Mutex<Option<Running>>>,
}

impl DroidHost {
    /// The running service, for what is built on the droid from outside this file.
    pub(crate) fn service(&self) -> Option<Service> { self.running.lock().unwrap().as_ref().map(|r| r.service.clone()) }
}

#[uniffi::export]
impl DroidHost {
    #[uniffi::constructor]
    pub fn new(port: u16) -> Arc<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("droid").enable_all().build()
            .expect("the droid service needs its threads");
        Arc::new(Self { port, runtime, running: Arc::new(Mutex::new(None)) })
    }

    /// Start the service. `data_dir` holds macros.json and server.log.
    pub fn start(&self, data_dir: String, listener: Arc<dyn DroidListener>) -> DroidStart {
        let mut running = self.running.lock().unwrap();
        if running.is_some() { return DroidStart::Started }
        let socket = match listen(self.port) {
            Ok(socket) => socket,
            Err(error) => {
                // Taken. By a droid server (started from a terminal)? Then that one is used.
                let other = ask_running_server(self.port, "/status").is_some_and(|a| a.contains(r#""ok":true"#));
                return if other { DroidStart::AlreadyRunning }
                       else { DroidStart::Failed { reason: format!("port {} is taken: {error}", self.port) } };
            }
        };
        let data = std::path::PathBuf::from(data_dir);
        let _ = std::fs::create_dir_all(&data);
        let log_file = data.join("server.log");
        let _ = std::fs::write(&log_file, "");
        let (quit, mut quit_asked) = tokio::sync::mpsc::unbounded_channel();
        let observer = Arc::new(HostObserver { log_file, listener: listener.clone(), quit });
        let config = ServiceConfig { listener: Some(socket), macros_file: data.join("macros.json"), speed: 150, reactions: true };
        let service = Service::start(config, observer, self.runtime.handle());
        *running = Some(Running { service, listener });
        // `/shutdown` over HTTP (droidctl stop) ends the service from inside.
        let slot = self.running.clone();
        self.runtime.spawn(async move {
            if quit_asked.recv().await.is_some() {
                let taken = slot.lock().unwrap().take();
                if let Some(Running { service, listener }) = taken {
                    service.stop().await;
                    listener.droid_changed(status_elsewhere(None));
                }
            }
        });
        DroidStart::Started
    }

    /// Stop the motors, close the link and stop serving. If the service runs elsewhere,
    /// ask that one to stop. Waits until it is done (a second or so): not for the main thread.
    pub fn stop(&self) {
        let taken = self.running.lock().unwrap().take();
        match taken {
            Some(Running { service, listener }) => {
                self.runtime.block_on(service.stop());
                listener.droid_changed(status_elsewhere(None));
            }
            None => { let _ = ask_running_server(self.port, "/shutdown"); }
        }
    }

    /// How things stand. Asks the other server when the service is not ours, which can take
    /// up to a second: not for the main thread.
    pub fn status(&self) -> DroidStatus {
        let here = self.running.lock().unwrap().as_ref().map(|r| r.service.status());
        match here {
            Some(status) => status_here(&status),
            None => status_elsewhere(ask_running_server(self.port, "/status")),
        }
    }


    /// Play the reaction for an event ("listening", "heard", "unheard"), whoever serves.
    pub fn notify(&self, event: String) {
        let service = self.running.lock().unwrap().as_ref().map(|r| r.service.clone());
        match service {
            // Like the HTTP route: only with a droid there to react.
            Some(service) => service.with_engine(move |engine, now| { if engine.connected() { let _ = engine.notify(&event, now); } }),
            None => {
                let port = self.port;
                self.runtime.spawn_blocking(move || { let _ = ask_running_server(port, &format!("/notify?event={event}")); });
            }
        }
    }
}

// ---- the droid's controls (the app's Droid window) ----

/// One sound button.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SoundButton {
    pub bank: u8,
    pub track: u8,
    /// The user's name for it, else its number, else "?" for an untested slot.
    pub label: String,
    /// False for the untested slots after the known sounds; they may be silent.
    pub known: bool,
    pub hint: String,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct SoundBank {
    pub name: String,
    /// "bank 1 · 4 sounds"
    pub meta: String,
    pub sounds: Vec<SoundButton>,
}

/// Everything the Droid window shows.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DroidPanel {
    pub state: DroidState,
    /// True when the service runs inside this app.
    pub here: bool,
    /// Personality the droid reported; -1: not yet.
    pub chip: i32,
    /// "Dark Blue chip · Scoundrel"; empty while unknown.
    pub personality: String,
    pub left: u8,
    pub right: u8,
    pub head: u8,
    /// -1: not set yet.
    pub volume: i32,
    /// Motor header byte, "00" or "42".
    pub flag: String,
    /// Bank and track of the sound played last.
    pub bank: u8,
    pub track: u8,
    pub moving: bool,
    /// Name of the macro running now.
    pub macro_name: Option<String>,
    pub banks: Vec<SoundBank>,
    /// Saved macros, in the order they were created.
    pub macros: Vec<DroidMacro>,
}

/// A saved macro.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DroidMacro {
    pub name: String,
    /// Its steps as text, in either form of the macro language.
    pub steps: String,
    /// "3.2 s · wheels, head, sound", or what is wrong with the steps.
    pub summary: String,
    /// A reaction to something Claude does (its name starts with "notify-").
    pub reaction: bool,
}

/// A macro's length and what it uses, in a few words; or what is wrong with it.
pub(crate) fn macro_summary(steps: &str) -> String {
    use crate::droid::macros::{parse_steps, MacroAction, TimedAction};
    match parse_steps(steps) {
        Err(error) => format!("⚠ {}", error.0),
        Ok(actions) => {
            let length = actions.iter().map(TimedAction::end).fold(0.0, f64::max) / 1000.0;
            let mut uses = Vec::new();
            if actions.iter().any(|a| matches!(a.action, MacroAction::Move('w' | 's' | 'a' | 'd', ..))) { uses.push("wheels") }
            if actions.iter().any(|a| matches!(a.action, MacroAction::Move('q' | 'e', ..) | MacroAction::Center(_))) { uses.push("head") }
            if actions.iter().any(|a| matches!(a.action, MacroAction::Sound(..))) { uses.push("sound") }
            format!("{length:.1} s · {}", uses.join(", "))
        }
    }
}

pub(crate) fn percent_encode(text: &str) -> String { text.bytes().map(|b| format!("%{b:02X}")).collect() }

impl DroidHost {
    /// Ask the droid service — ours, or the one that holds the port — and read its JSON.
    /// Blocks for a moment (up to a second when the service is not ours).
    fn call(&self, path: &str) -> Option<serde_json::Value> {
        let service = self.running.lock().unwrap().as_ref().map(|r| r.service.clone());
        let body = match service {
            Some(service) => self.runtime.block_on(service.request(path)).map(|response| response.body),
            None => ask_running_server(self.port, path),
        }?;
        serde_json::from_str(&body).ok()
    }

    /// The error a call answered with; empty when it went well.
    fn problem(answer: Option<serde_json::Value>) -> String {
        match answer {
            None => "the droid service is not running".into(),
            Some(value) if value["ok"] == true => String::new(),
            Some(value) => value["error"].as_str().unwrap_or("it did not work").to_string(),
        }
    }
}

#[uniffi::export]
impl DroidHost {
    /// What the Droid window shows right now. Not for the main thread.
    pub fn panel(&self) -> DroidPanel {
        let here = self.running.lock().unwrap().is_some();
        let status = self.call("/status");
        let number = |key: &str, default: i64| status.as_ref().and_then(|s| s[key].as_i64()).unwrap_or(default);
        let state = match &status {
            Some(s) if s["connected"] == true => DroidState::Connected,
            Some(s) if s["bluetooth"] == "off" => {
                // The HTTP API says "off" for everything that is not on; our own service knows more.
                if here { self.status().state } else { DroidState::BluetoothOff }
            }
            Some(s) if s["ok"] == true => DroidState::Looking,
            _ => DroidState::Off,
        };
        let chip = number("chip", -1) as i32;
        let names: std::collections::BTreeMap<String, String> = self.call("/sound/names")
            .and_then(|answer| serde_json::from_value(answer["names"].clone()).ok()).unwrap_or_default();
        let banks = crate::droid::sounds::layout(chip, &names).into_iter().map(|bank| SoundBank {
            name: bank.name.to_string(),
            meta: bank.meta,
            sounds: bank.sounds.into_iter().map(|s| SoundButton { bank: s.bank, track: s.track, label: s.label, known: s.known, hint: s.hint }).collect(),
        }).collect();
        DroidPanel {
            state, here, chip,
            personality: crate::droid::sounds::personality_label(chip, number("affiliation", -1) as i32),
            left: number("left", 150) as u8, right: number("right", 150) as u8, head: number("head", 150) as u8,
            volume: number("volume", -1) as i32,
            flag: status.as_ref().and_then(|s| s["flag"].as_str()).unwrap_or("00").to_string(),
            bank: number("bank", 0) as u8, track: number("track", 0) as u8,
            moving: status.as_ref().is_some_and(|s| s["moving"] == true),
            macro_name: status.as_ref().and_then(|s| s["macro"].as_str()).map(String::from),
            banks,
            macros: self.call("/macros").and_then(|answer| answer["macros"].as_array().cloned()).unwrap_or_default().iter()
                .filter_map(|item| Some((item["name"].as_str()?.to_string(), item["steps"].as_str()?.to_string())))
                .map(|(name, steps)| DroidMacro { summary: macro_summary(&steps), reaction: name.starts_with("notify-"), name, steps })
                .collect(),
        }
    }

    /// Keep moving in a direction (w s a d wheels, q e head) for the next 0.6 s. The window
    /// repeats this while a button or key is held, so the droid stops by itself when the
    /// window stops asking — whatever the reason.
    pub fn drive(&self, direction: String) -> String {
        Self::problem(self.call(&format!("/move?dir={direction}&ms=600")))
    }

    /// Stop all motors and any macro.
    pub fn halt(&self) -> String { Self::problem(self.call("/stop")) }

    /// Turn the head back to the middle.
    pub fn center_head(&self) -> String { Self::problem(self.call("/center")) }

    pub fn play_sound(&self, bank: u8, track: u8) -> String {
        Self::problem(self.call(&format!("/sound?bank={bank}&track={track}")))
    }

    /// Speed 0-255 of the motors given; the others stay as they are.
    pub fn set_speeds(&self, left: Option<u8>, right: Option<u8>, head: Option<u8>) -> String {
        let parts: Vec<String> = [("left", left), ("right", right), ("head", head)].iter()
            .filter_map(|(name, value)| value.map(|v| format!("{name}={v}"))).collect();
        if parts.is_empty() { return String::new() }
        Self::problem(self.call(&format!("/speed?{}", parts.join("&"))))
    }

    /// 0-100.
    pub fn set_volume(&self, level: u8) -> String { Self::problem(self.call(&format!("/volume?v={}", level.min(100)))) }

    /// The motor header byte of the drive commands: "00" (the one that works) or "42".
    pub fn set_motor_flag(&self, flag: String) -> String { Self::problem(self.call(&format!("/flag?v={flag}"))) }

    /// Give a sound a name of your own; an empty name takes it away again.
    pub fn name_sound(&self, chip: i32, bank: u8, track: u8, name: String) -> String {
        Self::problem(self.call(&format!("/sound/name?chip={chip}&bank={bank}&track={track}&name={}", percent_encode(name.trim()))))
    }

    /// What is wrong with these macro steps; empty when they are fine. Needs no droid.
    pub fn check_macro(&self, steps: String) -> String {
        crate::droid::macros::parse_steps(&steps).err().map_or(String::new(), |error| error.0)
    }

    /// Length and lanes of these steps, or what is wrong with them.
    pub fn describe_macro(&self, steps: String) -> String { macro_summary(&steps) }

    /// Run a saved macro.
    pub fn run_macro(&self, name: String) -> String {
        Self::problem(self.call(&format!("/macro/run?name={}", percent_encode(&name))))
    }

    /// Run steps without saving them.
    pub fn try_macro(&self, steps: String) -> String {
        Self::problem(self.call(&format!("/macro/run?steps={}", percent_encode(&steps))))
    }

    /// Save a macro, or replace the one with this name.
    pub fn save_macro(&self, name: String, steps: String) -> String {
        Self::problem(self.call(&format!("/macro/save?name={}&steps={}", percent_encode(&name), percent_encode(&steps))))
    }

    pub fn delete_macro(&self, name: String) -> String {
        Self::problem(self.call(&format!("/macro/delete?name={}", percent_encode(&name))))
    }
}

// ---- the macro timeline editor ----

use crate::droid::timeline::{Kind, Lane, Step, Timeline, Undo};

/// A block on the timeline, ready to draw.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MacroBlock {
    pub id: u32,
    /// fw bk sl sr rt · hl hr hc · snd
    pub kind: String,
    /// 0 wheels, 1 head, 2 sound.
    pub lane: u8,
    pub label: String,
    /// One sign, for a block too narrow for its label.
    pub short: String,
    pub hint: String,
    pub start_ms: f64,
    /// How long it lasts; for a "return", as long as the wheel moves it undoes.
    pub length_ms: f64,
    /// True for a move: its length can be set by dragging its right edge.
    pub resizable: bool,
    /// It breaks a rule: drawn red.
    pub clash: bool,
    /// Speed 0-255; None: the speed slider's.
    pub speed: Option<u8>,
    pub bank: u8,
    /// Sound number, counted from 1.
    pub number: u8,
    /// "return": percent of the way back; None: 100.
    pub percent: Option<f64>,
}

/// Something that can be chosen: its word in macro text, and what to call it.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MacroChoice {
    pub kind: String,
    pub label: String,
}

/// The timeline as it is now.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MacroTimeline {
    pub blocks: Vec<MacroBlock>,
    pub total_ms: f64,
    /// How many seconds of ruler to draw.
    pub seconds: u32,
    /// The macro as text, as it would be saved.
    pub text: String,
    /// Why it cannot be played or saved as it is; empty when it can.
    pub problem: String,
    /// There is a change to take back / to do again.
    pub can_undo: bool,
    pub can_redo: bool,
}

/// The timeline editor: blocks on three lanes, with the editor's rules applied on every
/// change. Each call answers with the timeline as it is afterwards.
#[derive(uniffi::Object)]
pub struct MacroEditor(Mutex<Editing>);

/// The timeline, and what it looked like before each change.
struct Editing {
    timeline: Timeline,
    undo: Undo,
    /// The clock the undo steps are timed by.
    born: std::time::Instant,
}

impl MacroEditor {
    fn view(editing: &Editing) -> MacroTimeline {
        let timeline = &editing.timeline;
        let clashes = timeline.clashes();
        let total = timeline.total();
        MacroTimeline {
            blocks: timeline.blocks.iter().map(|b| MacroBlock {
                id: b.id,
                kind: b.kind.token().to_string(),
                lane: match b.kind.lane() { Lane::Wheels => 0, Lane::Head => 1, Lane::Sound => 2 },
                label: timeline.label(b),
                // A sound is told apart by its number; its lane and colour say it is a sound.
                short: if b.kind == Kind::Sound { format!("{}.{}", b.bank, b.num) } else { b.kind.glyph().to_string() },
                hint: timeline.hint(b),
                start_ms: b.start,
                length_ms: timeline.length(b),
                resizable: b.kind.is_move(),
                clash: clashes.contains(&b.id),
                speed: b.speed,
                bank: b.bank,
                number: b.num,
                percent: b.pct,
            }).collect(),
            total_ms: total,
            seconds: ((total / 1000.0).ceil() as u32 + 3).max(6),
            text: timeline.text(),
            problem: timeline.problem().to_string(),
            can_undo: editing.undo.can_undo(),
            can_redo: editing.undo.can_redo(),
        }
    }
    /// Make a change and remember what was there before, so it can be taken back.
    fn edit<T>(&self, step: Step, change: impl FnOnce(&mut Timeline) -> T) -> (T, MacroTimeline) {
        let mut editing = self.0.lock().unwrap();
        let before = editing.timeline.blocks.clone();
        let answer = change(&mut editing.timeline);
        let now = editing.born.elapsed().as_secs_f64();
        let Editing { timeline, undo, .. } = &mut *editing;
        undo.record(before, &timeline.blocks, step, now);
        (answer, Self::view(&editing))
    }
    fn change(&self, step: Step, change: impl FnOnce(&mut Timeline)) -> MacroTimeline { self.edit(step, change).1 }
}

#[uniffi::export]
impl MacroEditor {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(Editing { timeline: Timeline::new(), undo: Undo::default(), born: std::time::Instant::now() })))
    }

    pub fn timeline(&self) -> MacroTimeline { Self::view(&self.0.lock().unwrap()) }

    /// Start over from a macro's text, in either form.
    pub fn load(&self, text: String) -> MacroTimeline { self.change(Step::Other, |t| t.load(&text)) }
    /// Open another macro for editing: as `load`, and what was there before can no longer
    /// be brought back — under the other macro's name it would be saved over that macro.
    pub fn open(&self, text: String) -> MacroTimeline {
        let mut editing = self.0.lock().unwrap();
        editing.timeline.load(&text);
        editing.undo.reset();
        Self::view(&editing)
    }
    pub fn clear(&self) -> MacroTimeline { self.change(Step::Other, Timeline::clear) }

    /// The id of the new block comes back; it goes after the last one of its lane.
    pub fn add(&self, kind: String) -> u32 {
        let Some(kind) = Kind::from_token(&kind) else { return 0 };
        self.edit(Step::Other, |t| t.add(kind)).0
    }
    /// A copy right after the block; 0 when there is no such block.
    pub fn duplicate(&self, id: u32) -> u32 { self.edit(Step::Other, |t| t.duplicate(id)).0.unwrap_or(0) }
    pub fn delete(&self, id: u32) -> MacroTimeline { self.change(Step::Other, |t| t.delete(id)) }

    /// Dragging: when the block starts, in ms. Snapped to 50 ms, kept within 0 to 120 s.
    pub fn move_to(&self, id: u32, start_ms: f64) -> MacroTimeline { self.change(Step::Move(id), |t| t.move_to(id, start_ms)) }
    /// The arrow keys: earlier (negative) or later by so many snap steps.
    pub fn nudge(&self, id: u32, steps: i32) -> MacroTimeline { self.change(Step::Move(id), |t| t.nudge(id, steps)) }
    /// Dragging the right edge: how long a move lasts, in ms. Snapped, 0.1 to 10 s.
    pub fn resize(&self, id: u32, length_ms: f64) -> MacroTimeline { self.change(Step::Resize(id), |t| t.resize(id, length_ms)) }

    /// Another action on the same lane.
    pub fn set_kind(&self, id: u32, kind: String) -> MacroTimeline {
        self.change(Step::Other, |t| if let Some(kind) = Kind::from_token(&kind) { t.set_kind(id, kind) })
    }
    pub fn set_speed(&self, id: u32, speed: Option<u8>) -> MacroTimeline { self.change(Step::Speed(id), |t| t.set_speed(id, speed)) }
    pub fn set_sound(&self, id: u32, bank: u8, number: u8) -> MacroTimeline { self.change(Step::Sound(id), |t| t.set_sound(id, bank, number)) }
    pub fn set_percent(&self, id: u32, percent: Option<f64>) -> MacroTimeline { self.change(Step::Percent(id), |t| t.set_percent(id, percent)) }

    /// A drag ended: what comes next is a new step to take back.
    pub fn settle(&self) { self.0.lock().unwrap().undo.settle() }
    /// Take the last change back. Nothing happens when there is none.
    pub fn undo(&self) -> MacroTimeline {
        let mut editing = self.0.lock().unwrap();
        let Editing { timeline, undo, .. } = &mut *editing;
        undo.undo(&mut timeline.blocks);
        Self::view(&editing)
    }
    /// Do again what was taken back.
    pub fn redo(&self) -> MacroTimeline {
        let mut editing = self.0.lock().unwrap();
        let Editing { timeline, undo, .. } = &mut *editing;
        undo.redo(&mut timeline.blocks);
        Self::view(&editing)
    }

    /// The actions a block of this kind can be changed into (the ones on its lane).
    pub fn choices(&self, kind: String) -> Vec<MacroChoice> {
        let Some(kind) = Kind::from_token(&kind) else { return vec![] };
        Kind::ALL.into_iter().filter(|k| k.lane() == kind.lane())
            .map(|k| MacroChoice { kind: k.token().to_string(), label: k.words().to_string() }).collect()
    }

    /// The sound banks, by number.
    pub fn banks(&self) -> Vec<String> { crate::droid::sounds::BANK_NAMES.iter().map(|n| n.to_string()).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_macro_is_summed_up_in_a_few_words() {
        assert_eq!(macro_summary("sr:3000:150+snd:1:3,wait:500,hl:800"), "4.3 s · wheels, head, sound");
        assert_eq!(macro_summary("snd:0:0+hl:450,hr:900,hc"), "2.9 s · head, sound");
        assert_eq!(macro_summary("hl:400@0,hc@1000"), "2.5 s · head");
        assert_eq!(macro_summary("fw"), "⚠ fw needs a time between 0.001 and 10 seconds");
    }

    #[test]
    fn everything_in_a_query_is_encoded() {
        assert_eq!(percent_encode("a+b c"), "%61%2B%62%20%63");
        assert_eq!(crate::droid::engine::percent_decode(&percent_encode("café + más, snd:1:3@0")).unwrap(), "café + más, snd:1:3@0");
    }
}

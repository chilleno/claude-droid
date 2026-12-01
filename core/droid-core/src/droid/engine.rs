//! The droid server's state and decisions, with no Bluetooth and no network in it.
//!
//! Everything that happens comes in as a call carrying the time (`now`, in seconds on a
//! clock that never jumps); everything the engine wants done comes out through
//! [`Engine::take_outputs`]: bytes to write to the droid and lines for the log. The
//! service around it (see `service.rs`) owns the real clock, the Bluetooth link and the
//! HTTP socket. Tests drive it with a made-up clock and read the bytes it would send.

use super::macros::{self, MacroAction, TimedAction};
use super::protocol::{self, Motor, Spin};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;

/// "Long ago": a moment every `now` is after.
const NEVER: f64 = f64::NEG_INFINITY;
/// In keyboard control the motors stop this long after the last keypress (covers the
/// key-repeat start delay).
const HOLD_TIMEOUT: f64 = 0.7;

/// Something the engine wants done.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// Write these bytes to the droid's command characteristic.
    Write(Vec<u8>),
    /// A line for the log.
    Log(String),
}

/// What macOS says about Bluetooth for this program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bluetooth {
    /// Not known yet: no answer from the system, or the permission prompt is still open.
    Waiting,
    On,
    Off,
    /// The user refused Bluetooth for this program.
    Denied,
}

/// An HTTP answer: status line, content type, body.
#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    pub status: &'static str,
    pub content_type: &'static str,
    pub body: String,
}

const JSON: &str = "application/json";
fn ok(body: String) -> Response { Response { status: "200 OK", content_type: JSON, body } }
fn bad(error: &str) -> Response {
    Response { status: "400 Bad Request", content_type: JSON, body: json!({"ok": false, "error": error}).to_string() }
}

#[derive(Clone, Debug)]
enum MacroDo {
    Start(char, Option<u8>),
    Stop(Vec<Motor>),
    Sound(u8, u8),
    Center(Option<u8>),
}

#[derive(Clone, Debug)]
enum Task {
    /// A write that had to wait (the track number, a moment after the bank was selected).
    Write(&'static str, Vec<u8>),
    Handshake { link: u64, number: u8 },
    Connected { link: u64 },
    ConnectReaction { link: u64 },
    Macro { run: u64, what: MacroDo },
    MacroDone { run: u64 },
}

#[derive(Clone, Debug)]
struct Timed {
    at: f64,
    /// At the same instant: stops (0) before starts (1) before "macro done" (2).
    order: u8,
    seq: u64,
    task: Task,
}

/// Where the engine keeps its files, and how it starts.
pub struct Config {
    /// macros.json
    pub macros_file: PathBuf,
    /// panel.html, read from disk on every load so edits need no restart.
    pub panel_file: PathBuf,
    /// Starting speed of all three motors.
    pub speed: u8,
}

pub struct Engine {
    macros_file: PathBuf,
    panel_file: PathBuf,
    /// Speed per motor: left, right, head.
    speeds: [u8; 3],
    motor_flag: u8,
    /// Counts the changes a control window shows that the status does not carry: speeds,
    /// macros, sound names, the last sound, the motor header.
    shown_changes: u64,
    /// Saved macros, in the order they were created.
    macros: Vec<(String, String)>,
    /// Names the user gave to sounds, by personality (see `sounds::name_key`).
    sound_names: BTreeMap<String, String>,
    /// Name of the macro running now; `macro_run` changes whenever a run starts or is cancelled.
    macro_name: Option<String>,
    macro_run: u64,
    /// True while the running macro is a "working" animation, which anything else may interrupt.
    macro_ambient: bool,
    /// Working mode: until this moment the droid plays a working animation every few seconds.
    working_until: f64,
    next_working_at: f64,
    last_notified: HashMap<String, f64>,
    /// Just after Claude stopped, late "still working" calls from its last tool are ignored.
    working_blocked_until: f64,
    /// Recent messages from the droid, each with a running number so callers can spot new ones.
    notify_log: VecDeque<(u64, String)>,
    notify_count: u64,
    /// Personality the droid reported: 1 or 2 = no chip (built-in voice), otherwise the id of
    /// the chip plugged in. -1 = not reported yet.
    chip_id: i32,
    /// 1 Scoundrel, 5 Resistance, 9 First Order; -1 = not reported yet.
    affiliation_id: i32,
    sound_bank: u8,
    sound_track: u8,
    /// -1 = not set by us yet.
    volume: i32,
    motion: Option<char>,
    /// Motors are stopped once this moment passes.
    move_until: f64,
    /// True once the handshake with the droid is done.
    connected: bool,
    /// True while there is a link to write to (it exists a moment before `connected`).
    linked: bool,
    link: u64,
    droid_id: String,
    bluetooth: Bluetooth,
    next_heartbeat: f64,
    schedule: Vec<Timed>,
    seq: u64,
    out: Vec<Out>,
    random: fastrand::Rng,
    /// Serve mode: set the volume and play the connect reaction on every connect.
    reactions: bool,
    /// Someone asked over HTTP for the service to stop.
    shutdown: bool,
}

impl Engine {
    pub fn new(config: Config) -> Self {
        Self {
            macros_file: config.macros_file,
            panel_file: config.panel_file,
            speeds: [config.speed; 3],
            motor_flag: 0x00,
            shown_changes: 0,
            macros: Vec::new(),
            sound_names: BTreeMap::new(),
            macro_name: None,
            macro_run: 0,
            macro_ambient: false,
            working_until: NEVER,
            next_working_at: NEVER,
            last_notified: HashMap::new(),
            working_blocked_until: NEVER,
            notify_log: VecDeque::new(),
            notify_count: 0,
            chip_id: -1,
            affiliation_id: -1,
            sound_bank: 0,
            sound_track: 0,
            volume: -1,
            motion: None,
            move_until: NEVER,
            connected: false,
            linked: false,
            link: 0,
            droid_id: String::new(),
            bluetooth: Bluetooth::Waiting,
            next_heartbeat: f64::INFINITY,
            schedule: Vec::new(),
            seq: 0,
            out: Vec::new(),
            random: fastrand::Rng::new(),
            reactions: true,
            shutdown: false,
        }
    }

    /// True once, after `/shutdown` was asked for: the service around the engine stops itself.
    pub fn take_shutdown(&mut self) -> bool { std::mem::take(&mut self.shutdown) }

    /// Make the "random" choices repeatable (tests).
    pub fn seed(&mut self, seed: u64) { self.random = fastrand::Rng::with_seed(seed) }

    /// What has piled up to be done since the last call, oldest first.
    pub fn take_outputs(&mut self) -> Vec<Out> { std::mem::take(&mut self.out) }

    // ---- read-only state, for the status call and the app's menu ----

    pub fn connected(&self) -> bool { self.connected }
    pub fn linked(&self) -> bool { self.linked }
    pub fn bluetooth(&self) -> Bluetooth { self.bluetooth }
    pub fn droid_id(&self) -> &str { &self.droid_id }
    pub fn chip_id(&self) -> i32 { self.chip_id }
    pub fn affiliation_id(&self) -> i32 { self.affiliation_id }
    pub fn volume(&self) -> i32 { self.volume }
    pub fn shown_changes(&self) -> u64 { self.shown_changes }
    pub fn macro_name(&self) -> Option<&str> { self.macro_name.as_deref() }
    pub fn moving(&self) -> bool { self.motion.is_some() || self.macro_name.is_some() }
    pub fn speeds(&self) -> [u8; 3] { self.speeds }
    pub fn macros(&self) -> &[(String, String)] { &self.macros }
    pub fn sound_names(&self) -> &BTreeMap<String, String> { &self.sound_names }
    pub fn sound(&self) -> (u8, u8) { (self.sound_bank, self.sound_track) }
    pub fn working(&self, now: f64) -> bool { now < self.working_until }

    fn log(&mut self, line: impl Into<String>) { self.out.push(Out::Log(line.into())) }

    /// A line for the log from outside the engine (the Bluetooth link's progress).
    pub fn note(&mut self, line: impl Into<String>) { self.log(line) }

    /// Off for the one-shot command line modes: a connect then only does the handshake.
    pub fn set_reactions(&mut self, on: bool) { self.reactions = on }

    /// Send a command — only while there is a droid to send it to.
    fn write(&mut self, label: &str, bytes: Vec<u8>) {
        if !self.linked { return }
        self.log(format!("write {label}: {}", protocol::hex(&bytes)));
        self.out.push(Out::Write(bytes));
    }

    fn later(&mut self, at: f64, order: u8, task: Task) {
        self.seq += 1;
        self.schedule.push(Timed { at, order, seq: self.seq, task });
    }

    // ---- the link ----

    pub fn set_bluetooth(&mut self, state: Bluetooth) {
        if state == self.bluetooth { return }
        self.bluetooth = state;
        match state {
            Bluetooth::On => self.log("bluetooth on, waiting for a droid (on, remote off)..."),
            Bluetooth::Off => self.log("ERROR: Bluetooth is off."),
            Bluetooth::Denied => self.log("ERROR: Bluetooth permission denied for this program."),
            Bluetooth::Waiting => self.log("waiting for Bluetooth permission..."),
        }
    }

    /// The droid is connected and its command characteristic was found: do the handshake.
    pub fn link_up(&mut self, id: &str, now: f64) {
        self.link += 1;
        self.linked = true;
        self.droid_id = id.to_string();
        self.next_heartbeat = now + 10.0;
        let link = self.link;
        self.later(now + 0.5, 1, Task::Handshake { link, number: 1 });
        self.later(now + 1.1, 1, Task::Handshake { link, number: 2 });
        self.later(now + 1.7, 1, Task::Connected { link });
    }

    /// The droid went away (switched off, out of range, or connecting failed): forget it.
    pub fn link_down(&mut self) {
        if self.connected { self.log(">>> DROID GONE — waiting for it to come back") }
        self.link += 1;
        self.linked = false;
        self.connected = false;
        self.droid_id.clear();
        self.motion = None;
        self.macro_name = None;
        self.macro_ambient = false;
        self.macro_run += 1;
        self.chip_id = -1;
        self.affiliation_id = -1;
        self.volume = -1;
        self.next_heartbeat = f64::INFINITY;
        self.schedule.clear();
    }

    /// A message from the droid.
    pub fn received(&mut self, message: &[u8]) {
        let text = protocol::hex(message);
        self.log(format!("notify {text}"));
        self.notify_count += 1;
        if let Some((chip, affiliation)) = protocol::personality(message) {
            if self.chip_id != chip || self.affiliation_id != affiliation {
                self.chip_id = chip;
                self.affiliation_id = affiliation;
                self.log(format!(">>> PERSONALITY id {chip}, affiliation {affiliation}"));
            }
        }
        self.notify_log.push_back((self.notify_count, text));
        if self.notify_log.len() > 100 { self.notify_log.pop_front(); }
    }

    // ---- time ----

    /// When `tick` next has something to do, if ever. The service sleeps until then.
    pub fn next_deadline(&self, now: f64) -> Option<f64> {
        let mut next = self.schedule.iter().map(|t| t.at).fold(f64::INFINITY, f64::min);
        if self.motion.is_some() { next = next.min(self.move_until) }
        if self.linked { next = next.min(self.next_heartbeat) }
        // The next working animation — only when one could start: while something moves, the
        // end of that movement is already a deadline, and asking to be woken "now" would spin.
        if self.connected && now < self.working_until && self.motion.is_none() && self.macro_name.is_none() {
            next = next.min(self.next_working_at.max(now));
        }
        next.is_finite().then_some(next)
    }

    /// Do everything whose time has come.
    pub fn tick(&mut self, now: f64) {
        loop {
            // Tasks may add tasks that are due at once, so look again after every one.
            let due = self.schedule.iter().enumerate()
                .filter(|(_, t)| t.at <= now + 0.001)
                .min_by(|(_, a), (_, b)| a.at.total_cmp(&b.at).then(a.order.cmp(&b.order)).then(a.seq.cmp(&b.seq)))
                .map(|(index, _)| index);
            let Some(index) = due else { break };
            let timed = self.schedule.remove(index);
            self.run(timed.task, now);
        }
        // Dead-man switch: stop when the time asked for is over.
        if self.motion.is_some() && now >= self.move_until { self.stop_motors() }
        // Keep the link alive while idle.
        if self.linked && now >= self.next_heartbeat {
            self.out.push(Out::Write(protocol::heartbeat()));
            self.next_heartbeat = now + 10.0;
        }
        self.play_working_animation_if_due(now);
    }

    fn run(&mut self, task: Task, now: f64) {
        match task {
            Task::Write(label, bytes) => self.write(label, bytes),
            Task::Handshake { link, number } => {
                if link == self.link { self.write(&format!("handshake {number}"), protocol::HANDSHAKE.to_vec()) }
            }
            Task::Connected { link } => {
                if link != self.link { return }
                self.connected = true;
                self.log("\n>>> DROID CONNECTED\n");
                if self.reactions {
                    self.set_volume(macros::DEFAULT_VOLUME, 100);
                    // Boot-up reaction, once the volume command has gone out.
                    self.later(now + 0.8, 1, Task::ConnectReaction { link });
                }
            }
            Task::ConnectReaction { link } => {
                if link == self.link && self.connected { let _ = self.notify("connect", now); }
            }
            Task::Macro { run, what } => {
                if run != self.macro_run { return }
                match what {
                    MacroDo::Start(key, speed) => {
                        for (motor, spin, label) in protocol::spins(key) { self.spin(motor, spin, label, speed) }
                    }
                    MacroDo::Stop(motors) => self.stop(&motors),
                    MacroDo::Sound(bank, track) => {
                        self.sound_bank = bank;
                        self.sound_track = track;
                        self.play_sound(now);
                    }
                    MacroDo::Center(speed) => self.center_head(speed),
                }
            }
            Task::MacroDone { run } => {
                if run != self.macro_run { return }
                self.log(format!(">>> MACRO {} done", self.macro_name.clone().unwrap_or_default()));
                self.macro_name = None;
                self.macro_ambient = false;
            }
        }
    }

    // ---- sound, motors, head ----

    /// Audio volume. Documented range is 0-100; `limit` 255 allows experimental values above it.
    pub fn set_volume(&mut self, level: i32, limit: i32) {
        self.volume = level.clamp(0, limit);
        self.log(format!(">>> VOLUME {}", self.volume));
        self.write(&format!("set volume {}", self.volume), protocol::audio(protocol::AUDIO_VOLUME, self.volume as u8));
    }

    pub fn set_sound(&mut self, bank: u8, track: u8) {
        self.sound_bank = bank;
        self.sound_track = track;
    }

    /// Select the bank now and play the track a moment later (the droid needs the gap).
    pub fn play_sound(&mut self, now: f64) {
        self.log(format!(">>> SOUND bank {} track {}", self.sound_bank, self.sound_track));
        self.write(&format!("select sound bank {}", self.sound_bank), protocol::audio(protocol::AUDIO_BANK, self.sound_bank));
        let track = self.sound_track;
        self.later(now + 0.15, 1, Task::Write("play track", protocol::audio(protocol::AUDIO_PLAY, track)));
    }

    fn spin(&mut self, motor: Motor, spin: Spin, label: &str, speed: Option<u8>) {
        let speed = speed.unwrap_or(self.speeds[motor as usize]);
        self.write(label, protocol::motor(motor, spin, speed, self.motor_flag));
    }

    /// Move in the direction of a drive key for some seconds, then stop.
    pub fn move_for(&mut self, key: char, seconds: f64, now: f64) {
        self.move_until = now + seconds;
        if self.motion != Some(key) { self.move_key(key) }
    }

    /// Start moving in the direction of a drive key; `move_until` says for how long.
    pub fn move_key(&mut self, key: char) {
        if self.macro_name.is_some() { self.stop_motors() } // manual control takes over from a macro
        if let Some(previous) = self.motion {
            if protocol::is_head(previous) != protocol::is_head(key) { self.stop_motors() }
        }
        self.motion = Some(key);
        for (motor, spin, label) in protocol::spins(key) { self.spin(motor, spin, label, None) }
    }

    pub fn center_head(&mut self, speed: Option<u8>) {
        self.log(">>> CENTER HEAD");
        let speed = speed.unwrap_or(self.speeds[Motor::Head as usize]);
        self.write("center head", protocol::center_head(speed));
    }

    fn stop(&mut self, motors: &[Motor]) {
        for &motor in motors {
            let name = match motor { Motor::Left => "left", Motor::Right => "right", Motor::Head => "head" };
            self.write(&format!("stop {name}"), protocol::motor(motor, Spin::Forward, 0, self.motor_flag));
        }
    }

    /// Stop everything: all three motors, and any macro that is running.
    pub fn stop_motors(&mut self) {
        self.motion = None;
        if let Some(name) = self.macro_name.take() { self.log(format!(">>> MACRO {name} stopped")) }
        self.macro_ambient = false;
        self.macro_run += 1;
        self.stop(&[Motor::Left, Motor::Right, Motor::Head]);
    }

    pub fn set_speed_all(&mut self, speed: u8) { self.speeds = [speed; 3] }
    pub fn set_speed(&mut self, motor: Motor, speed: u8) { self.speeds[motor as usize] = speed }
    pub fn set_motor_flag(&mut self, flag: u8) { self.motor_flag = flag }
    pub fn motor_flag(&self) -> u8 { self.motor_flag }

    /// `"speed":L,"left":L,"right":R,"head":H` — "speed" stays for older callers.
    fn speeds_json(&self) -> String {
        format!(r#""speed":{0},"left":{0},"right":{1},"head":{2}"#, self.speeds[0], self.speeds[1], self.speeds[2])
    }

    /// Apply speed parameters (all / speed = every motor; left, right, head = one motor).
    /// True when any speed changed.
    fn apply_speeds(&mut self, query: &HashMap<String, String>) -> bool {
        let before = self.speeds;
        if let Some(all) = query.get("all").or_else(|| query.get("speed")).and_then(|v| v.parse::<u8>().ok()) {
            self.speeds = [all; 3];
        }
        for (index, name) in ["left", "right", "head"].iter().enumerate() {
            if let Some(value) = query.get(*name).and_then(|v| v.parse::<u8>().ok()) { self.speeds[index] = value }
        }
        if self.speeds != before {
            self.log(format!(">>> SPEED left {} right {} head {}", self.speeds[0], self.speeds[1], self.speeds[2]));
        }
        self.speeds != before
    }

    // ---- macros ----

    /// Read macros.json. On the very first run, start with the notification macros, so they
    /// show up in the panel and can be edited like any other macro.
    pub fn load_macros(&mut self) {
        if !self.macros_file.exists() {
            let mut defaults: Vec<(&str, &str)> = macros::DEFAULT_NOTIFY_MACROS.to_vec();
            defaults.sort_by_key(|(event, _)| *event);
            self.macros = defaults.into_iter().map(|(event, steps)| (format!("notify-{event}"), steps.to_string())).collect();
            self.save_macros();
            return;
        }
        let Ok(text) = std::fs::read_to_string(&self.macros_file) else { return };
        // The whole file must be a list of objects with string values, as it always was written.
        let Ok(list) = serde_json::from_str::<Vec<HashMap<String, String>>>(&text) else { return };
        self.macros = list.into_iter().filter_map(|mut item| Some((item.remove("name")?, item.remove("steps")?))).collect();
        let file = self.macros_file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.log(format!("loaded {} macro(s) from {file}", self.macros.len()));
    }

    /// sound-names.json, next to macros.json.
    fn sound_names_file(&self) -> PathBuf { self.macros_file.with_file_name("sound-names.json") }

    /// Read the names given to sounds. No file: no names yet.
    pub fn load_sound_names(&mut self) {
        if let Ok(text) = std::fs::read_to_string(self.sound_names_file()) {
            if let Ok(names) = serde_json::from_str::<BTreeMap<String, String>>(&text) { self.sound_names = names }
        }
    }

    fn save_sound_names(&mut self) {
        let file = self.sound_names_file();
        let result = serde_json::to_string_pretty(&self.sound_names).map_err(|e| e.to_string()).and_then(|text| {
            let temporary = file.with_extension(format!("tmp{}", std::process::id()));
            std::fs::write(&temporary, text).and_then(|_| std::fs::rename(&temporary, &file)).map_err(|e| e.to_string())
        });
        if let Err(error) = result { self.log(format!("ERROR: cannot save sound names: {error}")) }
    }

    fn save_macros(&mut self) {
        let list: Vec<_> = self.macros.iter().map(|(name, steps)| json!({"name": name, "steps": steps})).collect();
        let result = serde_json::to_string_pretty(&list).map_err(|e| e.to_string()).and_then(|text| {
            let temporary = self.macros_file.with_extension(format!("tmp{}", std::process::id()));
            std::fs::write(&temporary, text).and_then(|_| std::fs::rename(&temporary, &self.macros_file)).map_err(|e| e.to_string())
        });
        if let Err(error) = result { self.log(format!("ERROR: cannot save macros: {error}")) }
    }

    /// Play a macro from the start. Whatever was moving or playing stops first.
    pub fn run_macro(&mut self, name: &str, actions: &[TimedAction], ambient: bool, now: f64) {
        self.stop_motors(); // also cancels a macro that is already running
        self.macro_run += 1;
        self.macro_name = Some(name.to_string());
        self.macro_ambient = ambient;
        self.log(format!(">>> MACRO {name}"));
        let run = self.macro_run;
        // Each action becomes things to do at given times: start it, and for a move, stop
        // its motors when it is over.
        for item in actions {
            let at = now + item.start / 1000.0;
            match item.action {
                MacroAction::Move(key, ms, speed) => {
                    let motors = protocol::spins(key).into_iter().map(|(motor, _, _)| motor).collect();
                    self.later(at, 1, Task::Macro { run, what: MacroDo::Start(key, speed) });
                    self.later(now + (item.start + ms) / 1000.0, 0, Task::Macro { run, what: MacroDo::Stop(motors) });
                }
                MacroAction::Sound(bank, track) => self.later(at, 1, Task::Macro { run, what: MacroDo::Sound(bank, track) }),
                MacroAction::Center(speed) => self.later(at, 1, Task::Macro { run, what: MacroDo::Center(speed) }),
                MacroAction::Wait(_) => {}
            }
        }
        let finish = actions.iter().map(TimedAction::end).fold(0.0, f64::max);
        self.later(now + finish / 1000.0, 2, Task::MacroDone { run });
    }

    /// Play the reaction for an event: the saved macro notify-<event>, else (for the "needs
    /// you" events) the saved notify-attention, else the built-in one.
    /// Ok: the JSON answer. Err: what was wrong.
    pub fn notify(&mut self, event: &str, now: f64) -> Result<serde_json::Value, String> {
        if !macros::MID_WORK_EVENTS.contains(&event) {
            // Claude stopped working
            self.working_until = NEVER;
            self.working_blocked_until = now + 5.0;
        }
        // A notification never interrupts driving or a macro the user started.
        // (A working animation does not count: a notification replaces it.)
        if self.motion.is_some() || (self.macro_name.is_some() && !self.macro_ambient) {
            return Ok(json!({"ok": true, "skipped": "busy"}));
        }
        if self.last_notified.get(event).is_some_and(|last| now - last < macros::NOTIFY_COOLDOWN) {
            return Ok(json!({"ok": true, "skipped": "cooldown"}));
        }
        let saved = |name: &str| self.macros.iter().find(|(n, _)| n == name).cloned();
        let own = format!("notify-{event}");
        let mut choice = saved(&own);
        if choice.is_none() && macros::ATTENTION_EVENTS.contains(&event) { choice = saved("notify-attention") }
        if choice.is_none() { choice = macros::default_notify_macro(event).map(|steps| (own.clone(), steps.to_string())) }
        let Some((name, steps)) = choice else { return Err(format!("no macro called notify-{event}")) };
        let actions = macros::parse_steps(&steps).map_err(|e| e.0)?;
        self.run_macro(&name, &actions, false, now);
        self.last_notified.insert(event.to_string(), now);
        Ok(json!({"ok": true, "running": name}))
    }

    /// Working mode: when nothing else is going on, play one of the working animations, then
    /// wait a few seconds before the next. Saved macros named notify-working… win over the
    /// built-in ones; one is picked at random each time.
    fn play_working_animation_if_due(&mut self, now: f64) {
        if !(self.connected && now < self.working_until && now >= self.next_working_at
             && self.motion.is_none() && self.macro_name.is_none()) { return }
        let saved: Vec<(String, String)> = self.macros.iter().filter(|(name, _)| name.starts_with("notify-working")).cloned().collect();
        let (name, steps) = if saved.is_empty() {
            let pick = self.random.usize(..macros::DEFAULT_WORKING_MACROS.len());
            ("notify-working".to_string(), macros::DEFAULT_WORKING_MACROS[pick].to_string())
        } else {
            saved[self.random.usize(..saved.len())].clone()
        };
        let Ok(actions) = macros::parse_steps(&steps) else {
            self.next_working_at = now + 30.0;
            return;
        };
        let length = actions.iter().map(TimedAction::end).fold(0.0, f64::max) / 1000.0;
        self.next_working_at = now + length + 5.0 + self.random.f64() * 5.0;
        self.run_macro(&name, &actions, true, now);
    }

    // ---- keyboard control (drive mode, and the terminal that runs `serve`) ----

    /// One key. True when the key means "quit".
    pub fn key(&mut self, raw: char, now: f64) -> bool {
        let key = raw.to_ascii_lowercase();
        match key {
            'w' | 's' | 'a' | 'd' | 'q' | 'e' => {
                self.move_until = now + HOLD_TIMEOUT;
                if self.motion != Some(key) { self.move_key(key) }
            }
            ' ' => self.stop_motors(),
            'c' => {
                if self.macro_name.is_some() || self.motion.is_some() { self.stop_motors() }
                self.center_head(None);
            }
            'b' => self.play_sound(now),
            'n' => {
                self.sound_track = if self.sound_track == 98 { 0 } else { self.sound_track + 1 };
                self.play_sound(now);
            }
            'p' => {
                self.sound_track = self.sound_track.saturating_sub(1);
                self.play_sound(now);
            }
            '-' => self.set_volume((if self.volume < 0 { 50 } else { self.volume }) - 10, 100),
            '=' | '+' => self.set_volume((if self.volume < 0 { 50 } else { self.volume }) + 10, 100),
            ']' | '[' => {
                // Banks 0-11 (the droid's 12 sound groups); track restarts at 0 in a new bank.
                self.sound_bank = if key == ']' { (self.sound_bank + 1) % 12 } else { (self.sound_bank + 11) % 12 };
                self.sound_track = 0;
                self.play_sound(now);
            }
            'm' => {
                self.stop_motors();
                self.motor_flag = if self.motor_flag == 0x00 { 0x42 } else { 0x00 };
                self.log(format!("motor header byte now 0x{:02x}", self.motor_flag));
            }
            '1'..='9' => {
                self.speeds = [(key as u8 - b'0') * 28; 3];
                self.log(format!("speed {} on all motors", self.speeds[0]));
                if let Some(current) = self.motion { self.move_key(current) }
            }
            'x' => return true,
            _ => {}
        }
        false
    }

    /// Raw bytes from a terminal in raw mode: arrow keys arrive as ESC [ A/B/C/D.
    pub fn keys(&mut self, bytes: &[u8], now: f64) -> bool {
        let mut quit = false;
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == 0x1b && i + 2 < bytes.len() && bytes[i + 1] == 0x5b {
                let arrow = match bytes[i + 2] { 0x41 => Some('w'), 0x42 => Some('s'), 0x43 => Some('d'), 0x44 => Some('a'), _ => None };
                if let Some(key) = arrow { quit |= self.key(key, now) }
                i += 3;
            } else {
                quit |= self.key(bytes[i] as char, now);
                i += 1;
            }
        }
        quit
    }

    // ---- HTTP ----

    /// Answer one request, given as the text that arrived on the socket.
    pub fn respond(&mut self, request: &str, now: f64) -> Response {
        let first_line = request.split("\r\n").next().unwrap_or("");
        let parts: Vec<&str> = first_line.split(' ').filter(|p| !p.is_empty()).collect();
        if parts.len() < 2 || parts[0] != "GET" {
            return Response { status: "400 Bad Request", content_type: JSON, body: r#"{"ok":false,"error":"bad request"}"#.into() };
        }
        if from_another_site(request) {
            return Response {
                status: "403 Forbidden", content_type: JSON,
                body: r#"{"ok":false,"error":"this request came from another site"}"#.into(),
            };
        }
        let (raw_path, raw_query) = match parts[1].split_once('?') { Some((p, q)) => (p, q), None => (parts[1], "") };
        let raw_query = raw_query.split('#').next().unwrap_or("");
        let path = percent_decode(raw_path).unwrap_or_default();
        let mut query: HashMap<String, String> = HashMap::new();
        // Form-style decoding: "+" is a space, "%2B" a plus (curl --data-urlencode sends both).
        for item in raw_query.split('&').filter(|i| !i.is_empty()) {
            let (name, value) = item.split_once('=').unwrap_or((item, ""));
            query.insert(name.to_string(), percent_decode(&value.replace('+', "%20")).unwrap_or_default());
        }
        let get = |name: &str| query.get(name).map(String::as_str);

        const NEEDS_DROID: [&str; 7] = ["/sound", "/volume", "/move", "/center", "/raw", "/macro/run", "/notify"];
        if NEEDS_DROID.contains(&path.as_str()) && !self.connected {
            return Response {
                status: "503 Service Unavailable",
                content_type: JSON,
                body: json!({"ok": false, "connected": false, "error": "droid not connected: turn it on, with its remote off"}).to_string(),
            };
        }

        // What a control window shows beyond the status. A request that went well counts as a
        // change, so that the window can be told instead of asking every two seconds.
        const SHOWN: [&str; 6] = ["/sound", "/sound/name", "/speed", "/macro/save", "/macro/delete", "/flag"];
        let response = match path.as_str() {
            "/" => match std::fs::read_to_string(&self.panel_file) {
                // Read from disk on every load, so panel edits need no rebuild or restart.
                Ok(page) => Response { status: "200 OK", content_type: "text/html; charset=utf-8", body: page },
                Err(_) => Response {
                    status: "500 Internal Server Error",
                    content_type: "text/plain; charset=utf-8",
                    body: "panel.html is missing.".into(),
                },
            },
            "/status" => ok(format!(
                r#"{{"ok":true,"droid":"{}",{},"flag":"{:02x}","bank":{},"track":{},"volume":{},"moving":{},"macro":{},"chip":{},"affiliation":{},"connected":{},"bluetooth":"{}","working":{}}}"#,
                self.droid_id, self.speeds_json(), self.motor_flag, self.sound_bank, self.sound_track, self.volume,
                self.moving(),
                self.macro_name.as_ref().map_or("null".to_string(), |name| json!(name).to_string()),
                self.chip_id, self.affiliation_id, self.connected,
                if self.bluetooth == Bluetooth::On { "on" } else { "off" },
                now < self.working_until,
            )),
            "/sound" => {
                match (get("bank").and_then(|v| v.parse::<u8>().ok()), get("track").and_then(|v| v.parse::<u8>().ok())) {
                    (Some(bank), Some(track)) if bank < 12 && track < 99 => {
                        self.sound_bank = bank;
                        self.sound_track = track;
                        self.play_sound(now);
                        ok(format!(r#"{{"ok":true,"bank":{bank},"track":{track}}}"#))
                    }
                    _ => bad("need bank 0-11 and track 0-98"),
                }
            }
            // New with the Rust server: the names given to sounds are kept here, so every
            // control surface — web panel, app window — shows the same ones.
            "/sound/names" => ok(json!({"ok": true, "names": self.sound_names}).to_string()),
            "/sound/name" => {
                let chip = get("chip").and_then(|v| v.parse::<i32>().ok()).filter(|chip| (0..=255).contains(chip));
                let bank = get("bank").and_then(|v| v.parse::<u8>().ok()).filter(|bank| *bank < 12);
                let track = get("track").and_then(|v| v.parse::<u8>().ok()).filter(|track| *track < 99);
                let (Some(chip), Some(bank), Some(track)) = (chip, bank, track) else { return bad("need chip, bank 0-11 and track 0-98") };
                let name = get("name").unwrap_or("").trim().to_string();
                if name.chars().count() > 40 { return bad("a name has 40 characters at most") }
                let key = super::sounds::name_key(chip, bank, track);
                if name.is_empty() {
                    // Clearing a name also clears one from before names were kept per personality.
                    self.sound_names.remove(&key);
                    if chip == 13 { self.sound_names.remove(&format!("{bank}:{track}")); }
                } else {
                    self.sound_names.insert(key, name.clone());
                }
                self.save_sound_names();
                ok(json!({"ok": true, "name": name}).to_string())
            }
            "/volume" => {
                // 0-100 is the documented range; 101-255 is accepted for experiments.
                match get("v").and_then(|v| v.parse::<i32>().ok()) {
                    Some(level) if (0..=255).contains(&level) => {
                        self.set_volume(level, 255);
                        ok(format!(r#"{{"ok":true,"volume":{}}}"#, self.volume))
                    }
                    _ => bad("need v 0-255 (documented range 0-100)"),
                }
            }
            "/move" => {
                let key = get("dir").filter(|d| d.chars().count() == 1 && "wsadqe".contains(*d)).and_then(|d| d.chars().next());
                let ms = get("ms").unwrap_or("500").parse::<f64>().ok().filter(|ms| *ms > 0.0);
                let (Some(key), Some(ms)) = (key, ms) else { return bad("need dir w|s|a|d|q|e and ms") };
                let mut changed = self.motion != Some(key);
                if self.apply_speeds(&query) { changed = true }
                self.move_until = now + ms.min(3000.0) / 1000.0;
                if changed { self.move_key(key) }
                ok(format!(r#"{{"ok":true,"dir":"{key}",{}}}"#, self.speeds_json()))
            }
            "/speed" => {
                let names = ["all", "speed", "left", "right", "head"];
                if !names.iter().any(|n| query.contains_key(*n))
                    || !names.iter().all(|n| query.get(*n).is_none_or(|v| v.parse::<u8>().is_ok())) {
                    return bad("need left, right, head or all, each 0-255");
                }
                if self.apply_speeds(&query) {
                    if let Some(current) = self.motion { self.move_key(current) }
                }
                ok(format!(r#"{{"ok":true,{}}}"#, self.speeds_json()))
            }
            "/macros" => {
                let list: Vec<_> = self.macros.iter().map(|(name, steps)| json!({"name": name, "steps": steps})).collect();
                ok(json!({"ok": true, "macros": list, "running": self.macro_name}).to_string())
            }
            "/macro/save" => {
                let name = get("name").unwrap_or("").trim_matches(|c: char| c.is_whitespace() && c != '\n' && c != '\r').to_string();
                let steps = get("steps").unwrap_or("").to_string();
                if name.is_empty() || name.chars().count() > 40 { return bad("need a name of 1-40 characters") }
                if let Err(error) = macros::parse_steps(&steps) { return bad(&error.0) }
                match self.macros.iter_mut().find(|(n, _)| *n == name) {
                    Some(entry) => entry.1 = steps.clone(),
                    None => self.macros.push((name.clone(), steps.clone())),
                }
                self.save_macros();
                ok(json!({"ok": true, "name": name, "steps": steps}).to_string())
            }
            "/macro/delete" => {
                let Some(index) = get("name").and_then(|name| self.macros.iter().position(|(n, _)| n == name)) else {
                    return bad("no macro with that name");
                };
                self.macros.remove(index);
                self.save_macros();
                ok(r#"{"ok":true}"#.into())
            }
            "/macro/run" => {
                let (name, steps) = if let Some(text) = get("steps") {
                    ("(test)".to_string(), text.to_string())
                } else if let Some(saved) = get("name").and_then(|name| self.macros.iter().find(|(n, _)| n == name)) {
                    saved.clone()
                } else {
                    return bad("no macro with that name");
                };
                match macros::parse_steps(&steps) {
                    Ok(actions) => self.run_macro(&name, &actions, false, now),
                    Err(error) => return bad(&error.0),
                }
                ok(json!({"ok": true, "running": name}).to_string())
            }
            "/raw" => {
                let text: String = get("hex").unwrap_or("").chars().filter(|c| !c.is_whitespace()).collect();
                if text.is_empty() || text.len() % 2 != 0 || text.len() > 40 || !text.chars().all(|c| c.is_ascii_hexdigit()) {
                    return bad("need hex=BYTES, 1-20 bytes");
                }
                let bytes: Vec<u8> = (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect();
                self.write("raw", bytes);
                ok(json!({"ok": true, "sent": text, "after": self.notify_count}).to_string())
            }
            "/notifies" => {
                let list: Vec<_> = self.notify_log.iter().map(|(n, hex)| json!({"n": n, "hex": hex})).collect();
                ok(json!({"ok": true, "notifies": list}).to_string())
            }
            "/working" => {
                // on=1: Claude is busy; play a working animation every few seconds for the next
                // ttl seconds (callers repeat the call to keep it going). on=0: stop that.
                if get("on") == Some("0") {
                    self.working_until = NEVER;
                    if self.macro_ambient { self.stop_motors() }
                } else if get("force") != Some("1") && now < self.working_blocked_until {
                    // A tool hook that arrives after the turn already ended: Claude is not working.
                    return ok(json!({"ok": true, "working": false, "skipped": "just stopped"}).to_string());
                } else {
                    let ttl = get("ttl").and_then(|v| v.parse::<f64>().ok()).unwrap_or(180.0).max(5.0).min(900.0);
                    if now >= self.working_until { self.next_working_at = now + 1.5 }
                    self.working_until = now + ttl;
                }
                ok(json!({"ok": true, "working": now < self.working_until}).to_string())
            }
            "/notify" => {
                let event = get("event").unwrap_or("");
                if event.is_empty() || event.chars().count() > 30 || !event.chars().all(|c| c.is_alphabetic() || c.is_numeric() || c == '-') {
                    return bad("need event=NAME (letters, digits, -)");
                }
                match self.notify(&event.to_string(), now) {
                    Ok(answer) => ok(answer.to_string()),
                    Err(error) => bad(&error),
                }
            }
            "/center" => {
                let mut speed = None;
                if let Some(text) = get("speed") {
                    let Ok(value) = text.parse::<u8>() else { return bad("speed must be 0-255") };
                    speed = Some(value);
                }
                if self.macro_name.is_some() || self.motion.is_some() { self.stop_motors() }
                self.center_head(speed);
                ok(r#"{"ok":true}"#.into())
            }
            "/stop" => {
                self.stop_motors();
                ok(r#"{"ok":true}"#.into())
            }
            // New with the Rust server: stop the service itself (motors first), wherever it
            // runs — in the app or as a program of its own. `droidctl stop` uses it.
            "/shutdown" => {
                self.stop_motors();
                self.shutdown = true;
                ok(r#"{"ok":true,"stopping":true}"#.into())
            }
            "/flag" => match get("v").and_then(|v| u8::from_str_radix(v, 16).ok()) {
                Some(value) if value == 0x00 || value == 0x42 => {
                    self.stop_motors();
                    self.motor_flag = value;
                    ok(format!(r#"{{"ok":true,"flag":"{value:02x}"}}"#))
                }
                _ => bad("need v=00 or v=42"),
            },
            _ => Response { status: "404 Not Found", content_type: JSON, body: r#"{"ok":false,"error":"not found"}"#.into() },
        };
        if SHOWN.contains(&path.as_str()) && response.status == "200 OK" { self.shown_changes += 1 }
        response
    }
}

/// True for a request a web page from somewhere else made the browser send. The service
/// listens on this Mac only, but a browser on this Mac will send it whatever a page asks
/// for — and every command here is a plain GET. Three signs, each enough:
/// - `Host` names something other than this Mac (a foreign name pointed at 127.0.0.1);
/// - `Origin` is there and is not this very server;
/// - the browser says the request is not from the server's own page (`Sec-Fetch-Site`).
/// Programs that are not browsers (curl, droidctl, the hooks) send none of these and pass.
pub fn from_another_site(request: &str) -> bool {
    let header = |name: &str| request.split("\r\n").skip(1).take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_ascii_lowercase());
    let host = header("host");
    if let Some(host) = &host {
        let name = if let Some(rest) = host.strip_prefix('[') { rest.split(']').next().unwrap_or("") }
                   else { host.rsplit_once(':').map_or(host.as_str(), |(name, port)| if port.chars().all(|c| c.is_ascii_digit()) { name } else { host.as_str() }) };
        if !["127.0.0.1", "localhost", "::1"].contains(&name) { return true }
    }
    if let Some(origin) = header("origin") {
        if host.as_ref().is_none_or(|host| origin != format!("http://{host}")) { return true }
    }
    if let Some(site) = header("sec-fetch-site") {
        if site != "same-origin" && site != "none" { return true }
    }
    false
}

/// Undo %XX encoding. None when the text is not valid: a stray %, or bytes that are not UTF-8.
pub fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let pair = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(pair, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

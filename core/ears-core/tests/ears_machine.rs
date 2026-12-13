//! The recording machine, driven by events: every behaviour of the ears that does not need a
//! microphone or a keyboard. The R-numbers are the checks in docs/rebuild/REBUILD-ORDER.md.
use ears_core::machine::*;
use ears_core::text::Replacements;

const CHUNK: usize = 2048; // what the microphone tap delivers: 0.128 s

struct Sim {
    m: Machine,
    now: f64,
    /// Everything the machine asked for since the last `take`.
    seen: Vec<Effect>,
}

impl Sim {
    fn new(config: Config) -> Self { Self::with(config, Replacements::empty()) }
    fn with(config: Config, replacements: Replacements) -> Self {
        Self { m: Machine::new(config, replacements), now: 1000.0, seen: Vec::new() }
    }
    fn voice() -> Self { Self::new(Config { names: vec!["claudito".into(), "clato".into()], pause: 2.5, ..Config::default() }) }
    fn key() -> Self { Self::new(Config::default()) }

    fn add(&mut self, effects: Vec<Effect>) { self.seen.extend(effects) }
    /// Sound for `seconds`, with the clock and the ticks running as in the app.
    fn sound(&mut self, seconds: f64, amplitude: f32) {
        let chunks = (seconds * SAMPLE_RATE as f64 / CHUNK as f64).round() as usize;
        for i in 0..chunks {
            // not a constant, so that it has a level; not random, so that tests repeat
            let chunk: Vec<f32> = (0..CHUNK).map(|n| if (n + i) % 2 == 0 { amplitude } else { -amplitude }).collect();
            self.now += CHUNK as f64 / SAMPLE_RATE as f64;
            let effects = self.m.audio(&chunk, self.now);
            self.add(effects);
            let effects = self.m.tick(self.now);
            self.add(effects);
        }
    }
    fn speak(&mut self, seconds: f64) { self.sound(seconds, 0.2) }
    fn quiet(&mut self, seconds: f64) { self.sound(seconds, 0.001) }
    /// Time passes with no sound at all (the microphone stalled).
    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 10.0).round() as usize {
            self.now += 0.1;
            let effects = self.m.tick(self.now);
            self.add(effects);
        }
    }
    fn key_down(&mut self) { let e = self.m.key_down(self.now); self.add(e) }
    fn key_up(&mut self) { let e = self.m.key_up(self.now); self.add(e) }
    fn escape(&mut self) { let e = self.m.escape(self.now); self.add(e) }
    fn toggle(&mut self) { let e = self.m.toggle(self.now); self.add(e) }
    fn answer(&mut self, job: u64, text: &str, app: Option<&str>) { let e = self.m.transcribed(job, text, app, self.now); self.add(e) }

    /// What was asked for, without the level reports that come with every chunk.
    fn take(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.seen).into_iter().filter(|e| !matches!(e, Effect::Level { .. })).collect()
    }
    fn jobs(effects: &[Effect], kind: JobKind) -> Vec<(u64, usize)> {
        effects.iter().filter_map(|e| match e {
            Effect::Transcribe { job, kind: k, samples } if *k == kind => Some((*job, samples.len())),
            _ => None,
        }).collect()
    }
    /// The one final transcription asked for.
    fn final_job(effects: &[Effect]) -> u64 {
        let jobs = Self::jobs(effects, JobKind::Final);
        assert_eq!(jobs.len(), 1, "expected one final transcription in {effects:?}");
        jobs[0].0
    }
    /// Record with the key held for `seconds` and let go; returns the final job.
    fn dictate(&mut self, seconds: f64) -> u64 {
        self.key_down();
        self.speak(seconds);
        self.key_up();
        Self::final_job(&self.take())
    }
}

fn log(text: &str) -> Effect { Effect::Log { line: text.into() } }
fn has(effects: &[Effect], wanted: &Effect) -> bool { effects.contains(wanted) }
fn logs(effects: &[Effect]) -> Vec<String> {
    effects.iter().filter_map(|e| if let Effect::Log { line } = e { Some(line.clone()) } else { None }).collect()
}
fn pastes(effects: &[Effect]) -> Vec<&Effect> { effects.iter().filter(|e| matches!(e, Effect::Paste { .. })).collect() }

// ---- the key ----

#[test]
fn pressing_the_key_starts_a_recording() {
    let mut s = Sim::key();
    s.key_down();
    assert_eq!(s.take(), vec![
        Effect::ShowBox { text: "Listening…".into(), dim: true },
        Effect::HoldEscape { on: true },
        Effect::React { event: "listening" },
        Effect::QuietSound { on: true, how: Quiet::Mute },
    ]);
    assert_eq!(s.m.phase(), Phase::Recording);
}

#[test]
fn r7_hold_and_release_pastes() {
    let mut s = Sim::key();
    let job = s.dictate(2.0);
    assert_eq!(s.m.phase(), Phase::Finishing);
    s.answer(job, "open the file", Some("com.anthropic.claudefordesktop"));
    assert_eq!(s.take(), vec![
        log(">>> HEARD: open the file"),
        Effect::ShowBox { text: "open the file".into(), dim: false },
        Effect::Remember { text: "open the file".into() },
        Effect::Copy { text: "open the file".into() },
        Effect::React { event: "heard" },
        Effect::QuietSound { on: false, how: Quiet::Mute },
        Effect::Paste { text: "open the file".into(), app: "com.anthropic.claudefordesktop".into(), known: true },
        Effect::HideBox,
    ]);
    assert_eq!(s.m.phase(), Phase::Idle);
}

#[test]
fn r7_a_tap_starts_and_a_second_tap_pastes() {
    let mut s = Sim::key();
    s.key_down();
    s.speak(0.2);
    s.key_up(); // let go before 0.45 s: it stays on
    assert!(Sim::jobs(&s.take(), JobKind::Final).is_empty());
    assert_eq!(s.m.phase(), Phase::Recording);
    s.speak(3.0);
    s.key_down();
    let effects = s.take();
    let job = Sim::final_job(&effects);
    assert!(has(&effects, &Effect::HoldEscape { on: false }), "Esc is given back as soon as the recording ends");
    s.key_up(); // the release of the second tap does nothing
    assert!(s.take().is_empty());
    s.answer(job, "hola", Some("com.apple.Terminal"));
    assert_eq!(pastes(&s.take()).len(), 1);
}

#[test]
fn hold_mode_ends_on_release_and_toggle_mode_only_on_the_second_press() {
    let mut hold = Sim::new(Config { press: Press::Hold, ..Config::default() });
    hold.key_down();
    hold.speak(0.4);
    hold.key_up();
    assert_eq!(Sim::jobs(&hold.take(), JobKind::Final).len(), 1, "hold: even a short press ends on release");

    let mut toggle = Sim::new(Config { press: Press::Toggle, ..Config::default() });
    toggle.key_down();
    toggle.speak(2.0);
    toggle.key_up();
    assert!(Sim::jobs(&toggle.take(), JobKind::Final).is_empty(), "toggle: a long press does not end on release");
    toggle.key_down();
    assert_eq!(Sim::jobs(&toggle.take(), JobKind::Final).len(), 1);
}

#[test]
fn r6_a_slip_of_the_key_transcribes_nothing() {
    let mut s = Sim::new(Config { press: Press::Hold, ..Config::default() });
    s.key_down();
    s.take();
    s.speak(0.2);
    s.key_up();
    assert_eq!(s.take(), vec![Effect::HoldEscape { on: false }, Effect::HideBox, Effect::QuietSound { on: false, how: Quiet::Mute }]);
    assert_eq!(s.m.phase(), Phase::Idle);
}

#[test]
fn the_menu_button_starts_and_stops() {
    let mut s = Sim::key();
    s.toggle();
    assert_eq!(s.m.phase(), Phase::Recording);
    s.speak(1.0);
    s.key_up(); // no key was down: nothing
    assert_eq!(s.m.phase(), Phase::Recording);
    s.toggle();
    assert_eq!(Sim::jobs(&s.take(), JobKind::Final).len(), 1);
    s.toggle(); // while finishing: nothing
    assert!(s.take().is_empty());
}

#[test]
fn the_key_does_nothing_while_a_transcription_is_being_finished() {
    let mut s = Sim::key();
    let job = s.dictate(1.0);
    s.key_down();
    s.key_up();
    s.escape();
    assert!(s.take().is_empty());
    s.answer(job, "x", None);
    assert_eq!(s.m.phase(), Phase::Idle);
}

// ---- a saved prompt instead of the words ----

#[test]
fn a_prompt_picked_while_recording_is_pasted_and_the_words_are_dropped() {
    let mut s = Sim::key();
    s.key_down();
    s.speak(1.0);
    s.take();
    let e = s.m.instead("  Run the tests.\n", Some("com.apple.Terminal"), s.now);
    assert_eq!(e, vec![
        log("    (a saved prompt instead of the words)"),
        Effect::Copy { text: "Run the tests.".into() },
        Effect::QuietSound { on: false, how: Quiet::Mute },
        Effect::Paste { text: "Run the tests.".into(), app: "com.apple.Terminal".into(), known: true },
        Effect::HideBox,
        Effect::HoldEscape { on: false },
    ]);
    assert_eq!(s.m.phase(), Phase::Idle);
    // Nothing of the recording is transcribed or remembered, and the key works again.
    s.speak(1.0);
    let after = s.take();
    assert!(Sim::jobs(&after, JobKind::Final).is_empty());
    assert!(!after.iter().any(|e| matches!(e, Effect::Remember { .. } | Effect::Paste { .. })));
    s.key_up();
    s.key_down();
    assert_eq!(s.m.phase(), Phase::Recording);
}

#[test]
fn a_prompt_goes_to_whoever_captures_and_only_while_recording() {
    let mut s = Sim::key();
    assert!(s.m.instead("Run the tests.", Some("com.apple.Terminal"), s.now).is_empty());
    s.m.set_capture(true);
    s.toggle();
    s.speak(0.5);
    s.take();
    assert!(s.m.instead("  ", None, s.now).is_empty());
    let e = s.m.instead("Run the tests.", None, s.now);
    assert!(has(&e, &Effect::Captured { text: "Run the tests.".into() }) && pastes(&e).is_empty());
    assert_eq!(s.m.phase(), Phase::Idle);
}

// ---- Esc ----

#[test]
fn r1_esc_twice_cancels() {
    let mut s = Sim::key();
    s.key_down();
    s.speak(1.0);
    s.take();
    s.escape();
    assert_eq!(s.take(), vec![
        log("    Esc: press again within 3 s to cancel"),
        Effect::BoxCountdown { remaining: 3.0, total: 3.0, kind: Countdown::Escape },
    ]);
    s.speak(0.8);
    s.take();
    s.escape();
    assert_eq!(s.take(), vec![
        Effect::ClearCountdown,
        Effect::HideBox,
        Effect::HoldEscape { on: false },
        Effect::React { event: "unheard" },
        Effect::QuietSound { on: false, how: Quiet::Mute },
        log("    (cancelled)"),
    ]);
    assert_eq!(s.m.phase(), Phase::Idle);
    // Nothing of the cancelled recording is ever transcribed, and the key works again.
    s.speak(1.0);
    assert!(Sim::jobs(&s.take(), JobKind::Final).is_empty());
    s.key_down();
    assert_eq!(s.m.phase(), Phase::Recording);
}

#[test]
fn r2_esc_is_not_ours_when_nothing_is_recorded() {
    let mut s = Sim::key();
    s.escape();
    assert!(s.take().is_empty(), "idle: Esc belongs to the app in front");
    s.speak(1.0);
    assert!(!s.take().iter().any(|e| matches!(e, Effect::HoldEscape { on: true })));
    let job = s.dictate(1.0);
    s.escape();
    assert!(s.take().is_empty(), "finishing: Esc is already given back");
    s.answer(job, "x", None);
    s.escape();
    assert!(logs(&s.take()).iter().all(|l| !l.contains("Esc")));
}

#[test]
fn r4_one_esc_and_then_nothing_the_recording_goes_on() {
    let mut s = Sim::key();
    s.key_down();
    s.speak(1.0);
    s.escape();
    s.take();
    s.speak(3.2);
    let effects = s.take();
    assert!(effects.contains(&Effect::ClearCountdown), "the Esc countdown ends by itself");
    assert_eq!(s.m.phase(), Phase::Recording);
    // A later Esc asks again; it does not cancel.
    s.escape();
    assert_eq!(logs(&s.take()), vec!["    Esc: press again within 3 s to cancel"]);
    assert_eq!(s.m.phase(), Phase::Recording);
}

#[test]
fn r11_the_esc_countdown_runs_even_when_the_microphone_delivers_nothing() {
    let mut s = Sim::key();
    s.key_down();
    s.speak(1.0);
    s.escape();
    s.take();
    s.wait(1.0);
    let shown: Vec<f64> = s.take().iter().filter_map(|e| match e {
        Effect::BoxCountdown { remaining, kind: Countdown::Escape, .. } => Some(*remaining), _ => None }).collect();
    assert_eq!(shown.len(), 10, "one update per tick");
    assert!(shown.windows(2).all(|w| w[1] < w[0]), "it counts down: {shown:?}");
    assert!((shown[9] - 2.0).abs() < 0.01);
    s.wait(2.5);
    assert!(s.take().contains(&Effect::ClearCountdown));
    assert_eq!(s.m.phase(), Phase::Recording);
}

// ---- pasting ----

#[test]
fn r5_nothing_the_machine_can_ask_for_presses_return() {
    // The only effect that presses a key is Paste, and the shell's side of it is Cmd-V
    // (bin/check looks at that side). There is no effect that sends a message.
    let mut s = Sim::key();
    let job = s.dictate(1.0);
    s.answer(job, "send this now", Some("com.anthropic.claudefordesktop"));
    let effects = s.take();
    for effect in &effects {
        assert!(matches!(effect, Effect::Log { .. } | Effect::ShowBox { .. } | Effect::Remember { .. } | Effect::Copy { .. }
            | Effect::React { .. } | Effect::QuietSound { .. } | Effect::Paste { .. } | Effect::HideBox), "unexpected {effect:?}");
    }
}

#[test]
fn r8_r9_another_app_in_front_follows_the_setting_and_the_text_is_kept_either_way() {
    let mut s = Sim::key();
    let job = s.dictate(1.0);
    s.answer(job, "hola", Some("com.hnc.Discord"));
    let effects = s.take();
    assert_eq!(pastes(&effects), vec![&Effect::Paste { text: "hola".into(), app: "com.hnc.Discord".into(), known: false }]);

    let mut off = Sim::new(Config { paste_elsewhere: false, ..Config::default() });
    let job = off.dictate(1.0);
    off.answer(job, "hola", Some("com.hnc.Discord"));
    let effects = off.take();
    assert!(pastes(&effects).is_empty());
    assert!(has(&effects, &Effect::Copy { text: "hola".into() }), "still on the clipboard");
    assert!(has(&effects, &Effect::Remember { text: "hola".into() }), "still in the history");
    assert!(logs(&effects).contains(&"    not pasted: the window in front (com.hnc.Discord) is not Claude or a terminal — the text is on the clipboard".to_string()));
    assert_eq!(off.m.phase(), Phase::Idle);
    // A terminal is fine even with that setting, and an unknown app in front is "unknown".
    let job = off.dictate(1.0);
    off.answer(job, "ls", Some("com.googlecode.iterm2"));
    assert_eq!(pastes(&off.take()).len(), 1);
    let job = off.dictate(1.0);
    off.answer(job, "ls", None);
    assert!(logs(&off.take()).iter().any(|l| l.contains("(unknown)")));
}

#[test]
fn the_users_replacements_are_applied_to_the_final_text() {
    let mut s = Sim::with(Config::default(), Replacements::parse("cloud code => Claude Code\n"));
    let job = s.dictate(1.0);
    s.answer(job, "open Cloud Code please", Some("com.apple.Terminal"));
    assert!(has(&s.take(), &Effect::Copy { text: "open Claude Code please".into() }));
}

#[test]
fn nothing_understood_pastes_nothing() {
    let mut s = Sim::key();
    let job = s.dictate(1.0);
    s.answer(job, "", Some("com.apple.Terminal"));
    assert_eq!(s.take(), vec![
        log("    (nothing understood)"),
        Effect::React { event: "unheard" },
        Effect::HideBox,
        Effect::QuietSound { on: false, how: Quiet::Mute },
    ]);
    assert_eq!(s.m.phase(), Phase::Idle);
}

#[test]
fn r12_own_mode_hands_the_text_to_the_handler() {
    let mut s = Sim::new(Config { own_mode: true, ..Config::default() });
    let job = s.dictate(1.0);
    s.answer(job, "what time is it", Some("com.apple.Safari"));
    let effects = s.take();
    assert!(pastes(&effects).is_empty());
    let handler = effects.iter().find_map(|e| if let Effect::RunHandler { job, text } = e { Some((*job, text.clone())) } else { None }).unwrap();
    assert_eq!(handler.1, "what time is it");
    assert_eq!(s.m.phase(), Phase::Finishing, "the box stays while the other Claude works");
    let e = s.m.handler_answered(handler.0, "ANSWERED: it is noon\n", s.now);
    assert_eq!(e, vec![log("    ANSWERED: it is noon"), Effect::HideBox]);
    assert_eq!(s.m.phase(), Phase::Idle);
    // The handler may find a Claude window in front and leave the pasting to the app.
    let job = s.dictate(1.0);
    s.answer(job, "second", None);
    let handler = s.take().iter().find_map(|e| if let Effect::RunHandler { job, .. } = e { Some(*job) } else { None }).unwrap();
    let e = s.m.handler_answered(handler, "PASTE_HERE com.apple.Terminal\n", s.now);
    assert_eq!(e, vec![Effect::Paste { text: "second".into(), app: "com.apple.Terminal".into(), known: true }, Effect::HideBox]);
}

#[test]
fn print_only_and_the_setup_window_show_the_text_without_pasting() {
    let mut s = Sim::new(Config { print_only: true, ..Config::default() });
    let job = s.dictate(1.0);
    s.answer(job, "hello", Some("com.apple.Terminal"));
    assert!(pastes(&s.take()).is_empty());
    assert_eq!(s.m.phase(), Phase::Finishing);
    s.wait(1.0);
    assert!(s.take().is_empty(), "the box stays for 1.2 s");
    s.wait(0.3);
    assert_eq!(s.take(), vec![Effect::HideBox]);
    assert_eq!(s.m.phase(), Phase::Idle);

    let mut setup = Sim::key();
    setup.m.set_capture(true);
    let job = setup.dictate(1.0);
    setup.answer(job, "hello", Some("local.claude-droid.ears"));
    let effects = setup.take();
    assert!(has(&effects, &Effect::Captured { text: "hello".into() }) && pastes(&effects).is_empty());
    setup.wait(0.9);
    assert_eq!(setup.m.phase(), Phase::Idle);
}

// ---- starting by voice ----

/// Say something that turns out to start with the name; returns after the recording began.
fn say_the_name(s: &mut Sim, heard: &str) {
    s.quiet(1.0);
    s.take();
    s.speak(1.6);
    let effects = s.take();
    let checks = Sim::jobs(&effects, JobKind::NameCheck);
    assert_eq!(checks.len(), 1, "one look at the start of the speech: {effects:?}");
    s.answer(checks[0].0, heard, None);
}

#[test]
fn saying_the_name_starts_a_recording_that_ends_after_a_silence() {
    let mut s = Sim::voice();
    say_the_name(&mut s, "Claudito abre el");
    assert_eq!(s.take(), vec![
        log(">>> NAME HEARD (\"Claudito abre el\")"),
        Effect::ShowBox { text: "Listening…".into(), dim: true },
        Effect::HoldEscape { on: true },
        Effect::React { event: "listening" },
        Effect::QuietSound { on: true, how: Quiet::Mute },
    ]);
    assert_eq!((s.m.phase(), s.m.source()), (Phase::Recording, Source::Voice));
    s.speak(2.0);
    s.take();
    // Silence: a countdown from 0.6 s on, and the end after the pause (2.5 s).
    s.quiet(1.0);
    let silence: Vec<f64> = s.take().iter().filter_map(|e| match e {
        Effect::BoxCountdown { remaining, total, kind: Countdown::Silence } => { assert!((*total - 1.9).abs() < 1e-9); Some(*remaining) } _ => None }).collect();
    assert!(!silence.is_empty() && silence.windows(2).all(|w| w[1] < w[0]), "{silence:?}");
    s.speak(0.3); // speaking again rescues it
    assert!(s.take().contains(&Effect::ClearCountdown));
    s.quiet(2.4);
    assert!(Sim::jobs(&s.seen, JobKind::Final).is_empty(), "not yet");
    s.quiet(0.3);
    let effects = s.take();
    let jobs = Sim::jobs(&effects, JobKind::Final);
    assert_eq!(jobs.len(), 1);
    // The recording holds what was said from the name on: nothing of the instruction is lost.
    assert!(jobs[0].1 > SAMPLE_RATE * 6, "{} samples", jobs[0].1);
    s.answer(jobs[0].0, "Claudito, abre el archivo de pruebas", Some("com.anthropic.claudefordesktop"));
    assert!(has(&s.take(), &Effect::Copy { text: "abre el archivo de pruebas".into() }), "the name is not part of the text");
}

#[test]
fn with_the_home_session_on_the_wake_word_sends_to_it_and_the_key_still_pastes() {
    let mut s = Sim::new(Config { names: vec!["claudito".into()], to_home: true, ..Config::default() });
    say_the_name(&mut s, "Claudito run");
    s.speak(1.5);
    s.quiet(3.0);
    let job = Sim::final_job(&s.take());
    s.answer(job, "Claudito, run the tests in the shop", Some("com.apple.Safari"));
    let effects = s.take();
    assert!(has(&effects, &Effect::ToHome { text: "run the tests in the shop".into() }), "{effects:?}");
    assert!(pastes(&effects).is_empty(), "never into the window in front");
    assert_eq!(s.m.phase(), Phase::Idle);
    // The key is dictation, as before: pasted where the user is typing.
    let job = s.dictate(1.0);
    s.answer(job, "open the file", Some("com.googlecode.iterm2"));
    let effects = s.take();
    assert_eq!(pastes(&effects).len(), 1);
    assert!(!effects.iter().any(|e| matches!(e, Effect::ToHome { .. })));
}

#[test]
fn speech_that_does_not_start_with_the_name_starts_nothing() {
    let mut s = Sim::voice();
    say_the_name(&mut s, "so anyway the meeting");
    assert!(s.take().is_empty());
    assert_eq!(s.m.phase(), Phase::Idle);
    // The same burst is not looked at twice…
    s.speak(3.0);
    assert!(Sim::jobs(&s.take(), JobKind::NameCheck).is_empty());
    // …but after a pause, the next thing said is.
    s.quiet(1.0);
    s.speak(1.6);
    assert_eq!(Sim::jobs(&s.take(), JobKind::NameCheck).len(), 1);
}

#[test]
fn the_name_is_not_listened_for_when_that_is_switched_off() {
    for config in [Config { wake: false, names: vec!["claudito".into()], ..Config::default() }, Config { names: vec![], ..Config::default() }] {
        let mut s = Sim::new(config);
        s.quiet(1.0);
        s.speak(3.0);
        assert!(Sim::jobs(&s.take(), JobKind::NameCheck).is_empty());
    }
    // And not while there is no speech model to listen with (setup, before the download).
    let mut s = Sim::voice();
    s.m.set_can_transcribe(false);
    s.quiet(1.0);
    s.speak(3.0);
    assert!(Sim::jobs(&s.take(), JobKind::NameCheck).is_empty());
}

#[test]
fn a_late_name_answer_does_not_start_a_recording_over_one_that_runs() {
    let mut s = Sim::voice();
    s.quiet(1.0);
    s.speak(1.6);
    let check = Sim::jobs(&s.take(), JobKind::NameCheck)[0].0;
    s.key_down(); // the user was quicker with the key
    s.take();
    s.answer(check, "Claudito hola", None);
    assert!(s.take().is_empty());
    assert_eq!(s.m.source(), Source::Key);
}

#[test]
fn r10_the_name_alone_waits_once_for_the_instruction() {
    let mut s = Sim::voice();
    say_the_name(&mut s, "Claudito");
    s.take();
    s.quiet(2.6);
    let job = Sim::final_job(&s.take());
    s.answer(job, "Claudito.", None); // nothing left once the name is taken away
    assert_eq!(s.take(), vec![
        log("    (only the name — listening for the instruction)"),
        Effect::ShowBox { text: "Listening…".into(), dim: true },
        Effect::HoldEscape { on: true },
    ]);
    assert_eq!(s.m.phase(), Phase::Recording);
    // Nothing is said: after 7 s it gives up, and this time for good.
    s.quiet(6.8);
    assert!(Sim::jobs(&s.seen, JobKind::Final).is_empty());
    s.quiet(0.4);
    let job = Sim::final_job(&s.take());
    s.answer(job, "", None);
    let effects = s.take();
    assert!(logs(&effects).contains(&"    (nothing understood)".to_string()));
    assert!(has(&effects, &Effect::React { event: "unheard" }));
    assert_eq!(s.m.phase(), Phase::Idle);
}

#[test]
fn the_key_ends_a_recording_started_by_voice() {
    let mut s = Sim::voice();
    say_the_name(&mut s, "Claudito escribe");
    s.speak(1.0);
    s.take();
    s.key_down();
    assert_eq!(Sim::jobs(&s.take(), JobKind::Final).len(), 1);
}

// ---- limits ----

#[test]
fn the_longest_recording_is_announced_and_then_sent() {
    let mut s = Sim::new(Config { max_length: 40.0, press: Press::Toggle, ..Config::default() });
    s.key_down();
    s.key_up();
    s.speak(5.0);
    assert!(!s.take().iter().any(|e| matches!(e, Effect::BoxCountdown { kind: Countdown::Limit, .. })), "more than 30 s left: no warning");
    s.speak(10.0);
    let limit: Vec<f64> = s.take().iter().filter_map(|e| match e {
        Effect::BoxCountdown { remaining, total, kind: Countdown::Limit } => { assert_eq!(*total, 30.0); Some(*remaining) } _ => None }).collect();
    assert!(limit.first().is_some_and(|r| *r <= 30.0) && limit.last().is_some_and(|r| (*r - 25.0).abs() < 0.2), "{limit:?}");
    s.speak(25.5);
    let effects = s.take();
    assert!(logs(&effects).contains(&"    (recording limit reached: 40 s)".to_string()));
    assert_eq!(Sim::jobs(&effects, JobKind::Final).len(), 1);
}

// ---- live preview ----

#[test]
fn the_words_are_shown_while_speaking() {
    let mut s = Sim::key();
    s.key_down();
    s.take();
    s.speak(0.4);
    assert!(Sim::jobs(&s.take(), JobKind::Preview).is_empty(), "too little sound to look at yet");
    s.speak(1.0);
    let previews = Sim::jobs(&s.take(), JobKind::Preview);
    assert_eq!(previews.len(), 1, "one pass at a time");
    s.speak(2.0);
    assert!(Sim::jobs(&s.take(), JobKind::Preview).is_empty(), "no second pass while the first is out");
    s.answer(previews[0].0, "open the", None);
    assert_eq!(s.take(), vec![Effect::ShowBox { text: "open the".into(), dim: false }]);
    s.speak(1.0);
    let next = Sim::jobs(&s.take(), JobKind::Preview);
    assert_eq!(next.len(), 1);
    assert!(next[0].1 > previews[0].1, "the next pass has all the sound so far");
    // An answer that comes after the recording ended is dropped.
    s.key_up();
    s.take();
    s.answer(next[0].0, "open the file", None);
    assert!(s.take().is_empty());
}

#[test]
fn a_long_recording_freezes_its_older_part() {
    let mut s = Sim::new(Config { press: Press::Toggle, ..Config::default() });
    s.key_down();
    s.key_up();
    s.speak(1.0);
    let first = Sim::jobs(&s.take(), JobKind::Preview)[0].0;
    s.speak(31.0);
    s.take();
    s.answer(first, "one", None);
    s.take();
    s.speak(1.0);
    // More than 30 s since the frozen part: this pass comes in two halves.
    let halves = Sim::jobs(&s.take(), JobKind::Preview);
    assert_eq!(halves.len(), 2);
    let total = halves[0].1 + halves[1].1;
    assert!(halves[0].1 >= SAMPLE_RATE * 16 && halves[0].1 <= SAMPLE_RATE * 26, "cut between 16 and 26 s: {}", halves[0].1);
    s.answer(halves[1].0, "the newer words", None);
    assert!(s.take().is_empty(), "nothing is shown until both halves are back");
    s.answer(halves[0].0, "the older words", None);
    assert_eq!(s.take(), vec![Effect::ShowBox { text: "the older words the newer words".into(), dim: false }]);
    // From now on only the part after the cut is redone.
    s.speak(1.0);
    let next = Sim::jobs(&s.take(), JobKind::Preview);
    assert_eq!(next.len(), 1);
    assert!(next[0].1 < total - halves[0].1 + SAMPLE_RATE * 3, "{} samples", next[0].1);
    s.answer(next[0].0, "the newer words and more", None);
    assert_eq!(s.take(), vec![Effect::ShowBox { text: "the older words the newer words and more".into(), dim: false }]);
}

#[test]
fn a_preview_answer_for_an_earlier_recording_never_lands_in_the_next_one() {
    let mut s = Sim::key();
    s.key_down();
    s.speak(1.5);
    let old = Sim::jobs(&s.take(), JobKind::Preview)[0].0;
    s.key_up();
    let job = Sim::final_job(&s.take());
    s.answer(job, "first", Some("com.apple.Terminal"));
    s.key_down();
    s.speak(1.5);
    let new = Sim::jobs(&s.take(), JobKind::Preview);
    assert_eq!(new.len(), 1, "the new recording gets its own pass");
    s.answer(old, "words of the first recording", None);
    assert!(s.take().is_empty());
    s.answer(new[0].0, "second", None);
    assert_eq!(s.take(), vec![Effect::ShowBox { text: "second".into(), dim: false }]);
}

#[test]
fn the_preview_of_a_voice_recording_leaves_the_name_out() {
    let mut s = Sim::voice();
    say_the_name(&mut s, "Claudito abre");
    s.speak(1.0);
    let preview = Sim::jobs(&s.take(), JobKind::Preview)[0].0;
    s.answer(preview, "Claudito, abre el archivo", None);
    assert_eq!(s.take(), vec![Effect::ShowBox { text: "abre el archivo".into(), dim: false }]);
}

// ---- settings ----

#[test]
fn settings_that_change_while_running() {
    let mut s = Sim::voice();
    assert!(!s.m.set_name("Claudito"), "the same name changes nothing");
    assert!(!s.m.set_name("  "));
    assert!(s.m.set_name("Erre Dos!"));
    assert_eq!(s.m.config.names, vec!["erre dos"], "the other names go with the old main name");
    assert!(s.m.set_quiet(Quiet::Pause));
    s.key_down();
    assert!(s.take().contains(&Effect::QuietSound { on: true, how: Quiet::Pause }));
    assert!(!s.m.set_quiet(Quiet::Off), "not while the sound is paused for a recording");
    s.escape();
    s.escape();
    assert!(s.take().contains(&Effect::QuietSound { on: false, how: Quiet::Pause }), "undone the way it was done");
}

#[test]
fn what_was_said_is_translated_before_it_is_pasted() {
    let translate = Some(Translation { from: "es".into(), to: "en".into() });
    let mut s = Sim::with(Config { names: vec!["claudito".into()], translate: translate.clone(), ..Config::default() },
                          Replacements::parse("clod => Claude\npush the changes => push"));
    let job = s.dictate(1.0);
    s.answer(job, "hola clod, sube los cambios", Some("com.apple.Terminal"));
    let effects = s.take();
    // The misheard word is put right first; the translator gets that, and nothing is pasted yet.
    let asked: Vec<&Effect> = effects.iter().filter(|e| matches!(e, Effect::Translate { .. })).collect();
    let Effect::Translate { job: translating, text, from, to } = asked[0] else { panic!("no translation asked for in {effects:?}") };
    assert_eq!((text.as_str(), from.as_str(), to.as_str()), ("hola Claude, sube los cambios", "es", "en"));
    assert!(has(&effects, &Effect::ShowBox { text: "hola Claude, sube los cambios".into(), dim: false }), "the box shows what was said meanwhile");
    assert!(pastes(&effects).is_empty() && !effects.iter().any(|e| matches!(e, Effect::Remember { .. })));
    assert_ne!(s.m.phase(), Phase::Idle);
    // The translation comes back: replacements once more, then history, clipboard and paste.
    let e = s.m.translated(*translating, Some("hello Claude, push the changes"), Some("com.apple.Terminal"), s.now);
    s.add(e);
    let effects = s.take();
    assert_eq!(pastes(&effects), vec![&Effect::Paste { text: "hello Claude, push".into(), app: "com.apple.Terminal".into(), known: true }]);
    assert!(has(&effects, &Effect::Remember { text: "hello Claude, push".into() }));
    assert!(logs(&effects).contains(&">>> SAID: hola Claude, sube los cambios".to_string()));
    assert_eq!(s.m.phase(), Phase::Idle);
    // The same answer twice does nothing more.
    assert!(s.m.translated(*translating, Some("again"), None, s.now).is_empty());

    // Not in the language to translate from (the shell answers with nothing): pasted as said.
    let job = s.dictate(1.0);
    s.answer(job, "push the changes", Some("com.apple.Terminal"));
    let effects = s.take();
    let Some(Effect::Translate { job: translating, .. }) = effects.iter().find(|e| matches!(e, Effect::Translate { .. })) else { panic!() };
    let e = s.m.translated(*translating, None, Some("com.apple.Terminal"), s.now);
    s.add(e);
    assert_eq!(pastes(&s.take()), vec![&Effect::Paste { text: "push".into(), app: "com.apple.Terminal".into(), known: true }]);

    // Nothing understood: no translator is asked.
    let job = s.dictate(1.0);
    s.answer(job, "", Some("com.apple.Terminal"));
    assert!(!s.take().iter().any(|e| matches!(e, Effect::Translate { .. })));

    // Switched off: straight to the paste, as before.
    let mut off = Sim::key();
    let job = off.dictate(1.0);
    off.answer(job, "hola", Some("com.apple.Terminal"));
    let effects = off.take();
    assert!(!effects.iter().any(|e| matches!(e, Effect::Translate { .. })));
    assert_eq!(pastes(&effects).len(), 1);
}

/// A phone's words are made by the same two steps as this Mac's own dictation: what the
/// machine pastes is what `final_words` and `translated_words` give for the same transcript.
#[test]
fn a_phone_s_words_are_made_as_the_mac_s_own() {
    let rules = "clod => Claude\npush the changes => push";
    let translate = Some(Translation { from: "es".into(), to: "en".into() });
    let mut s = Sim::with(Config { names: vec!["claudito".into()], translate, ..Config::default() }, Replacements::parse(rules));
    let job = s.dictate(1.0);
    s.answer(job, "hola clod, sube los cambios", Some("com.apple.Terminal"));
    let effects = s.take();
    let Some(Effect::Translate { job: translating, text, .. }) = effects.iter().find(|e| matches!(e, Effect::Translate { .. })) else { panic!() };
    let names = vec!["claudito".to_string()];
    let replacements = Replacements::parse(rules);
    assert_eq!(*text, final_words("hola clod, sube los cambios", false, &names, &replacements));
    let e = s.m.translated(*translating, Some("hello clod, push the changes"), Some("com.apple.Terminal"), s.now);
    let pasted = e.iter().find_map(|e| match e { Effect::Paste { text, .. } => Some(text.clone()), _ => None }).unwrap();
    assert_eq!(pasted, translated_words(text, Some("hello clod, push the changes"), &replacements));
    assert_eq!(translated_words("hola", None, &replacements), "hola");
    assert_eq!(translated_words("hola", Some("  "), &replacements), "hola");
    // After the name (the wake word): the name is taken off first, on the Mac and for a phone.
    assert_eq!(final_words("Claudito, push the changes", true, &names, &replacements), "push");
    assert_eq!(final_words("Claudito, push the changes", false, &names, &replacements), "Claudito, push");
}

#[test]
fn the_translation_setting_is_two_languages_or_nothing() {
    assert_eq!(Translation::of("es-en"), Some(Translation { from: "es".into(), to: "en".into() }));
    assert_eq!(Translation::of("en-es").map(|t| t.word()), Some("en-es".to_string()));
    for none in ["off", "", "es", "es-es", "ES-en", "spanish-english", "es-en-fr", "e1-en"] { assert_eq!(Translation::of(none), None, "{none}") }
}


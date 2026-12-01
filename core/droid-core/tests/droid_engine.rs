//! The droid engine, driven with a made-up clock and no Bluetooth: what it writes to the
//! droid and when, and what it answers over HTTP.
use droid_core::droid::engine::*;
use std::path::PathBuf;

struct Bench {
    engine: Engine,
    now: f64,
    dir: PathBuf,
    /// Every write, with the time it was sent, since the last `drain`.
    writes: Vec<(f64, String)>,
    logs: Vec<String>,
}

fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }

impl Bench {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("droid-core-engine-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("panel.html"), "<html>panel</html>").unwrap();
        let mut engine = Engine::new(Config { macros_file: dir.join("macros.json"), panel_file: dir.join("panel.html"), speed: 150 });
        engine.seed(7);
        engine.load_macros();
        Self { engine, now: 100.0, dir, writes: Vec::new(), logs: Vec::new() }
    }
    fn collect(&mut self) {
        for out in self.engine.take_outputs() {
            match out {
                Out::Write(bytes) => self.writes.push((((self.now - 100.0) * 1000.0).round() / 1000.0, hex(&bytes))),
                Out::Log(line) => self.logs.push(line),
            }
        }
    }
    /// Let time pass, waking the engine exactly when it asks to be woken.
    fn run_for(&mut self, seconds: f64) {
        let end = self.now + seconds;
        self.collect();
        let mut wakes = 0;
        while let Some(next) = self.engine.next_deadline(self.now).filter(|next| *next <= end) {
            self.now = self.now.max(next);
            self.engine.tick(self.now);
            self.collect();
            wakes += 1;
            assert!(wakes < 100_000, "the engine keeps asking to be woken at {next} and makes no progress");
        }
        self.now = end;
        self.engine.tick(self.now);
        self.collect();
    }
    fn get(&mut self, path: &str) -> Response {
        let response = self.engine.respond(&format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8377\r\n\r\n"), self.now);
        self.collect();
        response
    }
    fn body(&mut self, path: &str) -> String { self.get(path).body }
    fn drain(&mut self) -> Vec<(f64, String)> { std::mem::take(&mut self.writes) }
    /// A droid that is connected and has finished its boot-up reaction.
    fn connected(name: &str) -> Self {
        let mut bench = Self::new(name);
        bench.engine.set_bluetooth(Bluetooth::On);
        bench.engine.link_up("DROID-ID", bench.now);
        bench.run_for(10.0);
        // Jump to a round number, so the times in `writes` read as 100.0, 100.5, …
        bench.now = 200.0;
        bench.engine.tick(bench.now); // the heartbeat that came due meanwhile
        bench.collect();
        bench.drain();
        bench
    }
}

const STOP_LEFT: &str = "290005460000012c0000";
const STOP_RIGHT: &str = "290005460100012c0000";
const STOP_HEAD: &str = "290005460200012c0000";
const HEAD_LEFT_150: &str = "290005460296012c0000";
const HEAD_RIGHT_150: &str = "290005468296012c0000";

#[test]
fn without_a_droid_the_commands_say_so_and_the_rest_still_answers() {
    let mut b = Bench::new("nodroid");
    for path in ["/sound?bank=1&track=2", "/volume?v=50", "/move?dir=w", "/center", "/raw?hex=00", "/macro/run?name=x", "/notify?event=done"] {
        let r = b.get(path);
        assert_eq!(r.status, "503 Service Unavailable", "{path}");
        assert_eq!(r.body, r#"{"connected":false,"error":"droid not connected: turn it on, with its remote off","ok":false}"#);
    }
    assert_eq!(b.body("/status"),
        r#"{"ok":true,"droid":"","speed":150,"left":150,"right":150,"head":150,"flag":"00","bank":0,"track":0,"volume":-1,"moving":false,"macro":null,"chip":-1,"affiliation":-1,"connected":false,"bluetooth":"off","working":false}"#);
    assert_eq!(b.get("/nothing").status, "404 Not Found");
    assert_eq!(b.get("/").body, "<html>panel</html>");
    assert_eq!(b.engine.respond("POST /status HTTP/1.1\r\n\r\n", 0.0).status, "400 Bad Request");
    assert_eq!(b.engine.respond("", 0.0).body, r#"{"ok":false,"error":"bad request"}"#);
    assert!(b.drain().is_empty(), "nothing may be written with no droid");
}

#[test]
fn connecting_does_the_handshake_sets_the_volume_and_plays_the_connect_reaction() {
    let mut b = Bench::new("connect");
    b.engine.set_bluetooth(Bluetooth::On);
    b.engine.link_up("ABC", b.now);
    b.run_for(1.6);
    assert_eq!(b.drain(), vec![(0.5, "222001".to_string()), (1.1, "222001".to_string())]);
    assert!(!b.engine.connected());
    b.run_for(0.2);
    assert!(b.engine.connected());
    assert_eq!(b.drain(), vec![(1.7, "27420f4444000e64".to_string())]); // volume 100
    // The droid's answer to the handshake.
    b.engine.received(&[0x2f, 0x32, 0x81, 0x45, 0x4b, 0x82, 0x0d, 0x44]);
    assert_eq!((b.engine.chip_id(), b.engine.affiliation_id()), (13, 1));
    // 0.8 s later the built-in notify-connect: snd:7:0+hl:500,hr:1000,hc
    b.run_for(5.0);
    assert_eq!(b.drain(), vec![
        (2.5, STOP_LEFT.into()), (2.5, STOP_RIGHT.into()), (2.5, STOP_HEAD.into()),   // run_macro stops first
        (2.5, "27420f4444001f07".into()),      // bank 7
        (2.5, HEAD_LEFT_150.into()),
        (2.65, "27420f4444001800".into()),     // track 0, 0.15 s after the bank
        (3.0, STOP_HEAD.into()),               // hl:500 over
        (3.0, HEAD_RIGHT_150.into()),
        (4.0, STOP_HEAD.into()),               // hr:1000 over
        (4.0, "27420f4444019600".into()),      // centre
    ]);
    assert!(b.logs.iter().any(|l| l == ">>> MACRO notify-connect done"));
    assert_eq!(b.engine.macro_name(), None);
    assert!(b.body("/status").contains(r#""droid":"ABC""#));
    assert!(b.body("/status").contains(r#""chip":13,"affiliation":1,"connected":true,"bluetooth":"on""#));
}

#[test]
fn a_move_stops_by_itself_and_never_runs_longer_than_three_seconds() {
    let mut b = Bench::connected("move");
    assert_eq!(b.body("/move?dir=w&ms=500"), r#"{"ok":true,"dir":"w","speed":150,"left":150,"right":150,"head":150}"#);
    b.run_for(2.0);
    assert_eq!(b.drain(), vec![
        (100.0, "290005460096012c0000".into()), (100.0, "290005460196012c0000".into()),
        (100.5, STOP_LEFT.into()), (100.5, STOP_RIGHT.into()), (100.5, STOP_HEAD.into()),
    ]);
    b.get("/move?dir=q&ms=60000&head=200");
    b.run_for(10.0);
    let writes = b.drain();
    assert_eq!(writes[0].1, "2900054602c8012c0000");          // head left at 200
    assert_eq!(writes[1].0, 105.0, "stopped 3 s after it started, not 60: {writes:?}");
    assert_eq!(b.get("/move?dir=z").status, "400 Bad Request");
    assert_eq!(b.get("/move?dir=w&ms=0").status, "400 Bad Request");
}

#[test]
fn repeating_a_move_keeps_it_going_without_sending_it_again() {
    let mut b = Bench::connected("repeat");
    b.get("/move?dir=w&ms=300");
    b.run_for(0.2);
    b.get("/move?dir=w&ms=300");
    b.run_for(0.2);
    assert_eq!(b.drain().len(), 2, "still only the first two motor commands");
    b.run_for(1.0);
    assert_eq!(b.drain().iter().map(|w| w.0).collect::<Vec<_>>(), vec![100.5, 100.5, 100.5]);
}

#[test]
fn wheels_and_head_are_stopped_before_switching_between_them() {
    let mut b = Bench::connected("switch");
    b.get("/move?dir=w&ms=3000");
    b.drain();
    b.get("/move?dir=q&ms=300");
    let writes: Vec<String> = b.drain().into_iter().map(|w| w.1).collect();
    assert_eq!(writes, vec![STOP_LEFT, STOP_RIGHT, STOP_HEAD, HEAD_LEFT_150]);
}

#[test]
fn a_macro_plays_its_steps_on_time_and_stop_cancels_it() {
    let mut b = Bench::connected("macro");
    assert_eq!(b.body("/macro/run?steps=hl:400%2Bsnd:1:3,wait:200,hr:300:99"), r#"{"ok":true,"running":"(test)"}"#);
    assert!(b.body("/status").contains(r#""moving":true,"macro":"(test)""#));
    b.run_for(5.0);
    assert_eq!(b.drain(), vec![
        (100.0, STOP_LEFT.into()), (100.0, STOP_RIGHT.into()), (100.0, STOP_HEAD.into()),
        (100.0, HEAD_LEFT_150.into()),
        (100.0, "27420f4444001f01".into()),
        (100.15, "27420f4444001803".into()),
        (100.4, STOP_HEAD.into()),
        (100.6, "290005468263012c0000".into()),   // head right at speed 99
        (100.9, STOP_HEAD.into()),
    ]);
    assert!(b.body("/status").contains(r#""moving":false,"macro":null"#));

    b.get("/macro/run?steps=hl:2000,hr:2000");
    b.run_for(0.5);
    b.drain();
    assert_eq!(b.body("/stop"), r#"{"ok":true}"#);
    b.run_for(10.0);
    let writes: Vec<String> = b.drain().into_iter().map(|w| w.1).filter(|w| w != "23000e40").collect();
    assert_eq!(writes, vec![STOP_LEFT, STOP_RIGHT, STOP_HEAD], "nothing of the cancelled macro may still run");
    assert_eq!(b.get("/macro/run?steps=xx:1").body, r#"{"error":"unknown action xx","ok":false}"#);
    assert_eq!(b.get("/macro/run?name=missing").body, r#"{"error":"no macro with that name","ok":false}"#);
}

#[test]
fn macros_are_saved_listed_replaced_and_deleted() {
    let mut b = Bench::new("save");
    // First run: the built-in reactions are written out as ordinary macros.
    let first: serde_json::Value = serde_json::from_str(&b.body("/macros")).unwrap();
    assert_eq!(first["macros"].as_array().unwrap().len(), 18);
    assert_eq!(first["macros"][0]["name"], "notify-agent-done");
    assert_eq!(first["running"], serde_json::Value::Null);
    // "+" in a query is a space, so a macro's "+" must be sent as %2B (the panel does).
    assert_eq!(b.body("/macro/save?name=dance&steps=sr:1000+snd:1:3,hl:400"), r#"{"error":"sr needs a time between 0.001 and 10 seconds","ok":false}"#);
    assert_eq!(b.body("/macro/save?name=%20dance%20&steps=sr:1000%2Bsnd:1:3,hl:400"), r#"{"name":"dance","ok":true,"steps":"sr:1000+snd:1:3,hl:400"}"#);
    assert_eq!(b.get("/macro/save?name=&steps=fw:100").body, r#"{"error":"need a name of 1-40 characters","ok":false}"#);
    assert_eq!(b.get(&format!("/macro/save?name={}&steps=fw:100", "x".repeat(41))).status, "400 Bad Request");
    assert_eq!(b.get("/macro/save?name=bad&steps=fw").body, r#"{"error":"fw needs a time between 0.001 and 10 seconds","ok":false}"#);
    // A second engine reads what the first one saved.
    let mut again = Engine::new(Config { macros_file: b.dir.join("macros.json"), panel_file: b.dir.join("panel.html"), speed: 150 });
    again.load_macros();
    assert_eq!(again.macros().len(), 19);
    assert_eq!(again.macros().last().unwrap(), &("dance".to_string(), "sr:1000+snd:1:3,hl:400".to_string()));
    assert_eq!(b.body("/macro/delete?name=dance"), r#"{"ok":true}"#);
    assert_eq!(b.get("/macro/delete?name=dance").status, "400 Bad Request");
    assert_eq!(b.get("/macro/delete").status, "400 Bad Request");
}

#[test]
fn a_reaction_plays_once_then_cools_down_and_never_interrupts_the_user() {
    let mut b = Bench::connected("notify");
    assert_eq!(b.body("/notify?event=done"), r#"{"ok":true,"running":"notify-done"}"#);
    b.run_for(4.0);
    assert!(!b.drain().is_empty());
    assert_eq!(b.body("/notify?event=done"), r#"{"ok":true,"skipped":"cooldown"}"#);
    b.run_for(3.0);
    assert_eq!(b.body("/notify?event=done"), r#"{"ok":true,"running":"notify-done"}"#);
    b.run_for(5.0);
    // While the user drives, or runs a macro of their own, a reaction is skipped.
    b.get("/move?dir=q&ms=3000");
    assert_eq!(b.body("/notify?event=yes"), r#"{"ok":true,"skipped":"busy"}"#);
    b.run_for(4.0);
    b.get("/macro/run?steps=hl:3000");
    assert_eq!(b.body("/notify?event=no"), r#"{"ok":true,"skipped":"busy"}"#);
    b.run_for(4.0);
    assert_eq!(b.get("/notify?event=made-up").body, r#"{"error":"no macro called notify-made-up","ok":false}"#);
    assert_eq!(b.get("/notify?event=bad%20name").status, "400 Bad Request");
    assert_eq!(b.get("/notify").status, "400 Bad Request");
}

#[test]
fn needs_you_events_use_the_users_attention_macro_when_they_have_none_of_their_own() {
    let mut b = Bench::connected("attention");
    for event in ["permission", "question", "idle"] { b.get(&format!("/macro/delete?name=notify-{event}")); }
    b.get("/macro/save?name=notify-attention&steps=hl:400");
    assert_eq!(b.body("/notify?event=permission"), r#"{"ok":true,"running":"notify-attention"}"#);
    b.run_for(2.0);
    // An event that is not a "needs you" one falls back to the built-in reaction instead.
    b.get("/macro/delete?name=notify-done");
    assert_eq!(b.body("/notify?event=done"), r#"{"ok":true,"running":"notify-done"}"#);
}

#[test]
fn working_mode_plays_animations_until_it_runs_out_or_a_final_event_ends_it() {
    let mut b = Bench::connected("working");
    assert_eq!(b.body("/working?on=1&ttl=60"), r#"{"ok":true,"working":true}"#);
    b.run_for(1.4);
    assert!(b.drain().is_empty(), "the first animation waits 1.5 s");
    b.run_for(0.2);
    assert!(!b.drain().is_empty());
    assert!(b.engine.macro_name().unwrap().starts_with("notify-working"));
    b.run_for(30.0);
    assert!(b.drain().len() > 6, "more animations follow, a few seconds apart");
    // A reaction replaces a running animation, and "done" ends working mode.
    b.get("/working?on=1&ttl=900");
    b.run_for(40.0);
    assert_eq!(b.body("/notify?event=done"), r#"{"ok":true,"running":"notify-done"}"#);
    assert!(b.body("/status").ends_with(r#""working":false}"#));
    // A late tool hook right after the turn ended does not start it again…
    assert_eq!(b.body("/working?on=1&ttl=45"), r#"{"ok":true,"skipped":"just stopped","working":false}"#);
    // …but a new prompt does.
    assert_eq!(b.body("/working?on=1&ttl=45&force=1"), r#"{"ok":true,"working":true}"#);
    assert_eq!(b.body("/working?on=0"), r#"{"ok":true,"working":false}"#);
    b.run_for(10.0);
    b.drain();
    b.run_for(60.0);
    assert!(b.drain().iter().all(|w| w.1 == "23000e40"), "only heartbeats once working mode is off");
    // The ttl is kept between 5 and 900 seconds.
    b.get("/working?on=1&ttl=1&force=1");
    b.run_for(4.0);
    assert!(b.body("/status").ends_with(r#""working":true}"#));
    b.run_for(2.0);
    assert!(b.body("/status").ends_with(r#""working":false}"#));
}

#[test]
fn mid_work_events_leave_working_mode_on() {
    let mut b = Bench::connected("midwork");
    b.get("/working?on=1&ttl=120");
    for event in ["prompt", "error", "agent-start", "agent-done", "compact", "hello", "heard", "listening"] {
        b.get(&format!("/notify?event={event}"));
        b.run_for(7.0);
        assert!(b.body("/status").ends_with(r#""working":true}"#), "{event} must not end working mode");
    }
    b.get("/notify?event=unheard");
    assert!(b.body("/status").ends_with(r#""working":false}"#));
}

#[test]
fn sound_volume_speed_flag_center_and_raw() {
    let mut b = Bench::connected("misc");
    assert_eq!(b.body("/sound?bank=3&track=7"), r#"{"ok":true,"bank":3,"track":7}"#);
    b.run_for(0.2);
    assert_eq!(b.drain(), vec![(100.0, "27420f4444001f03".into()), (100.15, "27420f4444001807".into())]);
    assert_eq!(b.get("/sound?bank=12&track=0").body, r#"{"error":"need bank 0-11 and track 0-98","ok":false}"#);
    assert_eq!(b.get("/sound?bank=0&track=99").status, "400 Bad Request");
    assert_eq!(b.body("/volume?v=60"), r#"{"ok":true,"volume":60}"#);
    assert_eq!(b.body("/volume?v=200"), r#"{"ok":true,"volume":200}"#);
    assert_eq!(b.get("/volume?v=256").status, "400 Bad Request");
    assert_eq!(b.drain().into_iter().map(|w| w.1).collect::<Vec<_>>(), vec!["27420f4444000e3c", "27420f4444000ec8"]);
    assert_eq!(b.body("/speed?all=90"), r#"{"ok":true,"speed":90,"left":90,"right":90,"head":90}"#);
    assert_eq!(b.body("/speed?left=10&head=30"), r#"{"ok":true,"speed":10,"left":10,"right":90,"head":30}"#);
    assert_eq!(b.get("/speed").status, "400 Bad Request");
    assert_eq!(b.get("/speed?left=300").status, "400 Bad Request");
    assert_eq!(b.body("/center"), r#"{"ok":true}"#);
    assert_eq!(b.body("/center?speed=200"), r#"{"ok":true}"#);
    assert_eq!(b.get("/center?speed=x").status, "400 Bad Request");
    assert_eq!(b.drain().into_iter().map(|w| w.1).collect::<Vec<_>>(), vec!["27420f4444011e00", "27420f444401c800"]);
    assert_eq!(b.body("/flag?v=42"), r#"{"ok":true,"flag":"42"}"#);
    b.drain();
    b.get("/move?dir=q&ms=100");
    assert_eq!(b.drain()[0].1, "2942054602 1e012c0000".replace(' ', ""), "the motor header byte follows the flag");
    assert_eq!(b.get("/flag?v=41").status, "400 Bad Request");
    b.run_for(1.0);
    b.drain();
    assert_eq!(b.body("/raw?hex=22%2020%2001"), r#"{"after":0,"ok":true,"sent":"222001"}"#);
    assert_eq!(b.drain()[0].1, "222001");
    for wrong in ["/raw", "/raw?hex=2", "/raw?hex=zz", &format!("/raw?hex={}", "00".repeat(21))] {
        assert_eq!(b.get(wrong).status, "400 Bad Request", "{wrong}");
    }
    b.engine.received(&[0x25, 0xb2, 0x80]);
    assert_eq!(b.body("/notifies"), r#"{"notifies":[{"hex":"25b280","n":1}],"ok":true}"#);
}

#[test]
fn the_droid_going_away_forgets_everything_about_it() {
    let mut b = Bench::connected("gone");
    b.get("/macro/run?steps=hl:3000,hr:3000");
    b.run_for(1.0);
    b.drain();
    b.engine.link_down();
    b.run_for(20.0);
    assert!(b.drain().is_empty(), "nothing may be written to a droid that is gone");
    assert!(b.logs.iter().any(|l| l.contains("DROID GONE")));
    assert!(b.body("/status").contains(r#""droid":"","#));
    assert!(b.body("/status").contains(r#""volume":-1,"moving":false,"macro":null,"chip":-1,"affiliation":-1,"connected":false"#));
    assert_eq!(b.get("/sound?bank=0&track=0").status, "503 Service Unavailable");
    // It comes back: handshake and volume again.
    b.engine.link_up("DROID-ID", b.now);
    b.run_for(2.0);
    assert_eq!(b.drain().into_iter().map(|w| w.1).collect::<Vec<_>>(), vec!["222001", "222001", "27420f4444000e64"]);
}

#[test]
fn the_link_is_kept_alive_every_ten_seconds() {
    let mut b = Bench::connected("heartbeat");
    b.run_for(35.0);
    let beats: Vec<_> = b.drain().into_iter().filter(|w| w.1 == "23000e40").collect();
    assert_eq!(beats.len(), 3);
}

#[test]
fn keyboard_control() {
    let mut b = Bench::connected("keys");
    assert!(!b.engine.key('w', b.now));
    b.run_for(0.5);
    b.engine.key('W', b.now); // key repeat: keeps going, sends nothing new
    b.run_for(0.5);
    assert_eq!(b.drain().len(), 2);
    b.run_for(1.0);
    assert_eq!(b.drain().iter().map(|w| w.0).collect::<Vec<_>>(), vec![101.2, 101.2, 101.2], "stops 0.7 s after the last key");
    b.engine.keys(&[0x1b, 0x5b, 0x41], b.now); // arrow up
    b.collect();
    assert_eq!(b.drain()[0].1, "290005460096012c0000");
    b.engine.key(' ', b.now);
    b.collect();
    b.drain();
    b.engine.key('5', b.now);
    assert_eq!(b.engine.speeds(), [140, 140, 140]);
    b.engine.key(']', b.now);
    b.engine.key('n', b.now);
    b.run_for(0.5);
    let sounds: Vec<String> = b.drain().into_iter().map(|w| w.1).collect();
    // The connect reaction left bank 7 selected; "]" moves on to 8.
    assert_eq!(sounds, vec!["27420f4444001f08", "27420f4444001f08", "27420f4444001800", "27420f4444001801"]);
    b.engine.key('-', b.now);
    assert_eq!(b.engine.volume(), 90);
    assert!(b.engine.key('x', b.now));
}

#[test]
fn query_values_are_decoded_like_a_web_form() {
    let mut b = Bench::new("query");
    b.get("/macro/save?name=caf%C3%A9+au+lait&steps=hl:400");
    assert_eq!(b.engine.macros().last().unwrap().0, "café au lait");
    // A broken %-sequence gives an empty value, as before.
    assert_eq!(b.get("/macro/save?name=%zz&steps=hl:400").status, "400 Bad Request");
    // The path is decoded too.
    assert_eq!(b.get("/macro%2Fdelete?name=caf%C3%A9%20au%20lait").status, "200 OK");
}

#[test]
fn sounds_can_be_named_and_the_names_are_kept() {
    let mut b = Bench::new("names");
    assert_eq!(b.body("/sound/names"), r#"{"names":{},"ok":true}"#);
    assert_eq!(b.body("/sound/name?chip=13&bank=1&track=3&name=%20happy%20beep%20"), r#"{"name":"happy beep","ok":true}"#);
    b.get("/sound/name?chip=3&bank=0&track=0&name=hola");
    assert_eq!(b.body("/sound/names"), r#"{"names":{"13/1:3":"happy beep","3/0:0":"hola"},"ok":true}"#);
    // No droid is needed for naming, and a second engine reads what the first one saved.
    let mut again = Engine::new(Config { macros_file: b.dir.join("macros.json"), panel_file: b.dir.join("panel.html"), speed: 150 });
    again.load_sound_names();
    assert_eq!(again.sound_names().len(), 2);
    assert_eq!(again.sound_names()["13/1:3"], "happy beep");
    // An empty name takes it away again.
    b.get("/sound/name?chip=3&bank=0&track=0&name=");
    assert_eq!(b.body("/sound/names"), r#"{"names":{"13/1:3":"happy beep"},"ok":true}"#);
    for wrong in ["/sound/name", "/sound/name?chip=13&bank=12&track=0&name=x", "/sound/name?chip=13&bank=0&track=99&name=x",
                  "/sound/name?chip=x&bank=0&track=0&name=x", &format!("/sound/name?chip=1&bank=0&track=0&name={}", "n".repeat(41))] {
        assert_eq!(b.get(wrong).status, "400 Bad Request", "{wrong}");
    }
}

#[test]
fn what_a_window_shows_counts_as_changed_only_when_it_did() {
    let mut b = Bench::connected("shown");
    let start = b.engine.shown_changes();
    // Asking changes nothing.
    for path in ["/status", "/macros", "/sound/names", "/notifies"] { b.get(path); }
    assert_eq!(b.engine.shown_changes(), start);
    // A request that fails changes nothing.
    b.get("/flag?v=99");
    b.get("/macro/delete?name=there-is-no-such-macro");
    assert_eq!(b.engine.shown_changes(), start);
    // Each of these shows in the window.
    let mut seen = start;
    for path in ["/speed?left=120", "/sound?bank=0&track=1", "/macro/save?name=shown-test&steps=hc",
                 "/macro/delete?name=shown-test", "/flag?v=00"] {
        assert_eq!(b.get(path).status, "200 OK", "{path}");
        assert!(b.engine.shown_changes() > seen, "{path} should count as a change");
        seen = b.engine.shown_changes();
    }
    // Moving and stopping are told by the status itself (moving, macro), not counted here.
    b.get("/move?dir=w");
    b.get("/stop");
    assert_eq!(b.engine.shown_changes(), seen);
}

#[test]
fn a_web_page_from_elsewhere_cannot_command_the_droid() {
    let mut b = Bench::connected("elsewhere");
    b.drain();
    fn ask(b: &mut Bench, headers: &str) -> &'static str {
        let response = b.engine.respond(&format!("GET /move?dir=w&ms=300 HTTP/1.1\r\n{headers}\r\n"), b.now);
        b.collect();
        response.status
    }
    // Programs that are not browsers: no such headers, or this Mac as the host.
    for fine in ["", "Host: 127.0.0.1:8377\r\n", "Host: 127.0.0.1\r\n", "host: LOCALHOST:8377\r\n", "Host: [::1]:8377\r\n",
                 // The server's own page asking, and an address typed into the browser.
                 "Host: 127.0.0.1:8377\r\nSec-Fetch-Site: same-origin\r\n",
                 "Host: 127.0.0.1:8377\r\nOrigin: http://127.0.0.1:8377\r\nSec-Fetch-Site: same-origin\r\n",
                 "Host: localhost:8377\r\nSec-Fetch-Site: none\r\n"] {
        assert_eq!(ask(&mut b, fine), "200 OK", "{fine:?}");
    }
    b.get("/stop");
    b.drain();
    for foreign in [
        // A picture or link on some page.
        "Host: 127.0.0.1:8377\r\nSec-Fetch-Site: cross-site\r\n",
        // A page served from another port of this Mac.
        "Host: 127.0.0.1:8377\r\nOrigin: http://127.0.0.1:3000\r\nSec-Fetch-Site: same-site\r\n",
        "Host: 127.0.0.1:8377\r\nSec-Fetch-Site: same-site\r\n",
        "Host: 127.0.0.1:8377\r\nOrigin: https://example.com\r\n",
        "Host: 127.0.0.1:8377\r\nOrigin: null\r\n",
        "Origin: http://127.0.0.1:8377\r\n",
        // A foreign name made to point at this Mac.
        "Host: evil.example:8377\r\n",
        "Host: 127.0.0.1.evil.example\r\n",
    ] {
        assert_eq!(ask(&mut b, foreign), "403 Forbidden", "{foreign:?}");
    }
    assert!(b.drain().is_empty(), "nothing was sent to the droid for the refused requests");
    // Reading is refused too: a page elsewhere has no business knowing the droid's state.
    assert_eq!(b.engine.respond("GET /status HTTP/1.1\r\nHost: 127.0.0.1:8377\r\nSec-Fetch-Site: cross-site\r\n\r\n", 0.0).status, "403 Forbidden");
}


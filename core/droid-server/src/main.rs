// r2 — talk to a Disney Droid Depot droid over Bluetooth LE.
//
//   r2 serve [port]            serve the HTTP API on 127.0.0.1 (default 8377). Keeps
//                              running: connects when the droid shows up, reconnects after
//                              it was off, sets volume 100 on every connect.
//                              R2_DATA_DIR = folder for macros.json (default: the folder of
//                              this program).
//   r2 scan [seconds]          list every Bluetooth LE device around, droids flagged
//   r2 connect [bank] [track]  connect, play one built-in sound, disconnect
//   r2 drive [speed]           connect and drive from the keyboard (speed 0-255, default 150)
//   r2 hook EVENT              what `droidctl hook` runs for every Claude Code hook: decides the
//                              reaction from the event, the JSON on standard input and the
//                              settings, and asks the droid server for it
//   r2 event NAME | working TTL [force] | reply TEXT     single reactions, by the same rules
//   r2 mute EVENT | unmute EVENT | config [KEY VALUE]    the switches in ~/.claude-droid/config
//   r2 do <step>...            connect, run scripted steps in order, stop, disconnect
//        fw:MS bk:MS sl:MS sr:MS   wheels: forward / backward / spin left / spin right
//        hl:MS hr:MS               head left / right
//        beep:BANK:TRACK           play a built-in sound
//        wait:MS                   pause
//        speed:N                   speed 0-255 of all motors for later steps
//        left:N right:N head:N     speed 0-255 of one motor for later steps
//        flag:00|42                motor command header byte for later steps
//
// The HTTP routes, the macro language and the reactions are described in docs/REFERENCE.md;
// the code is in core/droid-core/src/droid/.
//
// Turn the droid ON and its remote OFF before connecting (the droid accepts one link).
// Must run from a terminal that has macOS Bluetooth permission.

mod device;
mod droid_place;

use droid_core::protocol::Motor;
use droid_core::service::{listen, scan, Observer, Service, ServiceConfig, Status};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

static QUIT: AtomicBool = AtomicBool::new(false);

struct Printer;
impl Observer for Printer {
    fn log(&self, line: &str) { println!("{line}") }
    fn status_changed(&self, _: &Status) {}
    fn quit_requested(&self) { QUIT.store(true, Ordering::SeqCst) }
}

// ---- terminal ----

static mut ORIGINAL_TERMIOS: Option<libc::termios> = None;

extern "C" fn restore_terminal() {
    unsafe {
        #[allow(static_mut_refs)]
        if let Some(original) = ORIGINAL_TERMIOS.as_ref() { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, original); }
    }
}

fn is_terminal() -> bool { unsafe { libc::isatty(libc::STDIN_FILENO) == 1 } }

/// Single keypresses, no echo. The terminal is put back on every way out.
fn raw_mode() {
    unsafe {
        let mut settings: libc::termios = std::mem::zeroed();
        libc::tcgetattr(libc::STDIN_FILENO, &mut settings);
        ORIGINAL_TERMIOS = Some(settings);
        settings.c_lflag &= !(libc::ICANON | libc::ECHO);
        libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &settings);
        libc::atexit(restore_terminal);
    }
}

/// Pass every key typed to the service.
fn keyboard(service: Service) {
    std::thread::spawn(move || {
        let mut buffer = [0u8; 16];
        loop {
            match std::io::stdin().read(&mut buffer) {
                Ok(n) if n > 0 => service.keys(buffer[..n].to_vec()),
                _ => break,
            }
        }
    });
}

// ---- helpers ----

/// A file in the same folder as this program (macros.json).
fn sibling(name: &str) -> PathBuf {
    let program = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()).unwrap_or_else(|| PathBuf::from("."));
    program.parent().map(|dir| dir.join(name)).unwrap_or_else(|| PathBuf::from(name))
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var(name).ok().filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn config(listener: Option<std::net::TcpListener>, speed: u8, reactions: bool) -> ServiceConfig {
    ServiceConfig {
        listener,
        macros_file: env_path("R2_DATA_DIR").map(|dir| dir.join("macros.json")).unwrap_or_else(|| sibling("macros.json")),
        speed,
        reactions,
    }
}

/// Wait until the droid is connected. False when it did not show up in time.
async fn connected(service: &Service, seconds: u64) -> bool {
    for _ in 0..seconds * 10 {
        if service.status().connected { return true }
        if QUIT.load(Ordering::SeqCst) { return false }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

async fn timed_out(service: &Service, seconds: u64) -> ! {
    let found = !service.status().droid_id.is_empty();
    println!("ERROR: timed out after {seconds}s{}", if found { "" } else { " — no connectable DROID found (droid on? remote off?)" });
    service.stop().await;
    std::process::exit(1)
}

/// Ctrl-C, a kill, or the "x" key.
async fn until_quit() {
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()).expect("signal");
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal");
    loop {
        tokio::select! {
            _ = interrupt.recv() => return,
            _ = terminate.recv() => return,
            _ = tokio::time::sleep(Duration::from_millis(100)) => if QUIT.load(Ordering::SeqCst) { return },
        }
    }
}

const SERVE_KEYS: &str = "
KEYS IN THIS TERMINAL (hold to move, release to stop)
  w a s d / arrows   drive        q e      head left / right
  space              stop         1-9      speed
  b                  play sound   n / p    next / previous track
  ] [                next / previous sound bank
  - =                volume down / up    c   center head
  x or Ctrl-C        quit (this also turns the HTTP API off)
";

fn drive_keys(speed: u8) -> String {
    format!("
DRIVE MODE — hold a key to move, release to stop (auto-stop 0.7s after last key)
  w / up     forward        q   head left
  s / down   backward       e   head right
  a / left   spin left
  d / right  spin right     1-9 speed, all motors (now {speed})
  space      stop now       m   toggle motor header byte (now 0x00)
  x          quit           Ctrl-C also stops motors and quits

SOUNDS (bank 0-11, track 0-98; empty slots stay silent)
  b          play current   n / p   next / previous track and play
  ]  [       next / previous bank (track back to 0) and play
")
}

/// One scripted step. Err: the step was not understood.
async fn step(service: &Service, text: &str) -> Result<(), ()> {
    let parts: Vec<&str> = text.split(':').filter(|p| !p.is_empty()).collect();
    let verb = *parts.first().ok_or(())?;
    let argument = parts.get(1).copied().unwrap_or("");
    let pause = |ms: f64| tokio::time::sleep(Duration::from_secs_f64(ms.max(0.0) / 1000.0));
    let key = match verb { "fw" => Some('w'), "bk" => Some('s'), "sl" => Some('a'), "sr" => Some('d'), "hl" => Some('q'), "hr" => Some('e'), _ => None };
    if let (Some(key), Ok(ms)) = (key, argument.parse::<f64>()) {
        service.with_engine(move |engine, now| engine.move_for(key, ms / 1000.0, now));
        pause(ms + 400.0).await;
    } else if let ("beep", 3, Ok(bank), Ok(track)) = (verb, parts.len(), argument.parse::<u8>(), parts.get(2).unwrap_or(&"").parse::<u8>()) {
        service.with_engine(move |engine, now| { engine.set_sound(bank, track); engine.play_sound(now) });
        pause(1800.0).await;
    } else if let ("wait", Ok(ms)) = (verb, argument.parse::<f64>()) {
        pause(ms).await;
    } else if let ("speed", Ok(value)) = (verb, argument.parse::<u8>()) {
        service.with_engine(move |engine, _| engine.set_speed_all(value));
    } else if let (Some(motor), Ok(value)) = (match verb { "left" => Some(Motor::Left), "right" => Some(Motor::Right), "head" => Some(Motor::Head), _ => None }, argument.parse::<u8>()) {
        service.with_engine(move |engine, _| engine.set_speed(motor, value));
    } else if let ("flag", Ok(value)) = (verb, u8::from_str_radix(argument, 16)) {
        service.with_engine(move |engine, _| engine.set_motor_flag(value));
    } else {
        return Err(());
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let verb = args.first().map(String::as_str).unwrap_or("");
    if verb == "version" {
        println!("r2 {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // What belongs to the Mac that answers: its phones, and a receiver for the checks.
    if verb == "device" { return device::device(&args[1..]) }
    if verb == "remote" && args.get(1).map(String::as_str) == Some("receive") {
        return device::receive(args.get(2).and_then(|p| p.parse().ok()).unwrap_or(pair_net::PORT));
    }
    // The droid's part of Claude's hooks: its reactions, mute and config. This program tells
    // the droid and nobody else; the app is told by the relay's own hook (claude-relay).
    let place = droid_place::DroidPlace { port: droid_place::port(), answer: Default::default() };
    let droid = relay_cli::Droid { place: &place, server_up: &droid_place::server_up, alone: true };
    // What is the relay's is not answered here.
    if ["ask", "channel", "remote", "sessions"].contains(&verb) {
        println!("That is claude-relay's: claude-relay {}", args.join(" "));
        std::process::exit(64);
    }
    if relay_cli::run(&args, Some(&droid)) { return }
    if !["scan", "connect", "drive", "do", "serve"].contains(&verb) {
        println!("usage: r2 scan [seconds] | r2 connect [bank] [track] | r2 drive [speed 0-255] | r2 serve [port] | r2 do <step>...");
        std::process::exit(64);
    }
    let number = |index: usize| args.get(index).and_then(|a| a.parse::<f64>().ok());
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("runtime");
    let handle = runtime.handle().clone();
    let observer: Arc<dyn Observer> = Arc::new(Printer);

    runtime.block_on(async {
        match verb {
            "scan" => {
                println!("bluetooth on, scanning...");
                let result = scan(number(1).unwrap_or(15.0), |seen| {
                    println!("{}{} name={} rssi={} mfg={}", if seen.is_droid { "DROID>> " } else { "        " }, seen.id, seen.name,
                             seen.rssi.map_or("?".to_string(), |r| r.to_string()), seen.manufacturer);
                }).await;
                match result {
                    Ok(count) => println!("done: {count} devices seen"),
                    Err(error) => { println!("ERROR: {error}"); std::process::exit(2) }
                }
            }
            "serve" => {
                let port = args.get(1).and_then(|a| a.parse::<u16>().ok()).unwrap_or(8377);
                let Ok(listener) = listen(port) else {
                    println!("ERROR: cannot open port {port}");
                    std::process::exit(1);
                };
                let service = Service::start(config(Some(listener), 150, true), observer.clone(), &handle);
                // Keyboard control works here too, so the terminal and the HTTP API behave the same.
                if is_terminal() {
                    raw_mode();
                    println!("{SERVE_KEYS}");
                    keyboard(service.clone());
                }
                until_quit().await;
                service.stop().await;
            }
            "drive" => {
                if !is_terminal() { println!("ERROR: drive mode needs an interactive terminal"); std::process::exit(64) }
                let speed = args.get(1).and_then(|a| a.parse::<u8>().ok()).unwrap_or(150);
                let service = Service::start(config(None, speed, false), observer.clone(), &handle);
                if !connected(&service, 20).await { timed_out(&service, 20).await }
                raw_mode();
                println!("{}", drive_keys(speed));
                keyboard(service.clone());
                until_quit().await;
                service.stop().await;
            }
            "connect" => {
                let bank = args.get(1).and_then(|a| a.parse::<u8>().ok()).unwrap_or(0);
                let track = args.get(2).and_then(|a| a.parse::<u8>().ok()).unwrap_or(2);
                let service = Service::start(config(None, 150, false), observer.clone(), &handle);
                if !connected(&service, 30).await { timed_out(&service, 30).await }
                service.with_engine(move |engine, now| { engine.set_sound(bank, track); engine.play_sound(now) });
                println!("all commands sent. waiting 4s for sound, then disconnecting.");
                tokio::time::sleep(Duration::from_secs(4)).await;
                service.stop().await;
            }
            _ => {
                let service = Service::start(config(None, 150, false), observer.clone(), &handle);
                if !connected(&service, 20).await { timed_out(&service, 20).await }
                for text in &args[1..] {
                    if QUIT.load(Ordering::SeqCst) { break }
                    println!("--- step {text}");
                    if step(&service, text).await.is_err() {
                        println!("ERROR: bad step '{text}' — stopping");
                        break;
                    }
                }
                println!("script done.");
                service.stop().await;
            }
        }
    });
    restore_terminal();
    std::process::exit(0);
}

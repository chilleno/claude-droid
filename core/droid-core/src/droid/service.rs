//! The droid service: the engine with a real clock, a real Bluetooth link and a real HTTP
//! socket around it.
//!
//! One task owns the [`Engine`] and is the only thing that touches it. Everything else —
//! the Bluetooth link, each HTTP connection, the keyboard, the caller — talks to that task
//! through one channel, so the engine never needs a lock and sees one thing at a time.

use super::engine::{Bluetooth, Config, Engine, Out, Response};
use super::protocol;
use btleplug::api::{Central, CentralEvent, CentralState, CharPropFlags, Manager as _, Peripheral as _, ScanFilter, WriteType};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::StreamExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{sleep, timeout};

/// How the service is set up.
pub struct ServiceConfig {
    /// The socket of the HTTP API, already bound to the loopback address (see [`listen`]).
    /// `None`: no HTTP (keyboard-only modes).
    pub listener: Option<std::net::TcpListener>,
    pub macros_file: PathBuf,
    pub panel_file: PathBuf,
    pub speed: u8,
    /// Serve mode: on every connect set the volume and play the connect reaction, and run
    /// the working animations. Off for the one-shot command line modes.
    pub reactions: bool,
}

/// A snapshot of the service, for the app's menu and for `droid_status`.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub bluetooth: Bluetooth,
    /// True once the handshake with the droid is done.
    pub connected: bool,
    pub droid_id: String,
    pub chip_id: i32,
    pub affiliation_id: i32,
    pub volume: i32,
    pub macro_name: Option<String>,
    pub moving: bool,
    /// True when the HTTP API is being served.
    pub serving: bool,
    /// Goes up when something else a control window shows has changed: speeds, macros,
    /// sound names, the last sound, the motor header.
    pub shown_changes: u64,
}

type EngineCall = Box<dyn FnOnce(&mut Engine, f64) + Send>;

enum Message {
    Http(String, oneshot::Sender<Response>),
    LinkUp(String),
    LinkDown,
    Received(Vec<u8>),
    Bluetooth(Bluetooth),
    Keys(Vec<u8>),
    Call(EngineCall),
    Stop(oneshot::Sender<()>),
}

/// A running droid service. Dropping it does not stop it; call [`Service::stop`].
#[derive(Clone)]
pub struct Service {
    messages: mpsc::UnboundedSender<Message>,
    status: Arc<Mutex<Status>>,
}

/// Called with every log line, and with the status whenever it changes.
pub trait Observer: Send + Sync + 'static {
    fn log(&self, line: &str);
    fn status_changed(&self, _status: &Status) {}
    /// A key pressed in the terminal asked to quit.
    fn quit_requested(&self) {}
}

impl Service {
    /// Start the service on the given tokio runtime.
    pub fn start(config: ServiceConfig, observer: Arc<dyn Observer>, runtime: &tokio::runtime::Handle) -> Service {
        let (messages, inbox) = mpsc::unbounded_channel();
        let status = Arc::new(Mutex::new(Status {
            bluetooth: Bluetooth::Waiting, connected: false, droid_id: String::new(), chip_id: -1, affiliation_id: -1,
            volume: -1, macro_name: None, moving: false, serving: config.listener.is_some(), shown_changes: 0,
        }));
        let service = Service { messages: messages.clone(), status: status.clone() };
        runtime.spawn(run(config, inbox, messages, status, observer));
        service
    }

    pub fn status(&self) -> Status { self.status.lock().unwrap().clone() }

    /// Run something on the engine, in its own task. `now` is the engine's clock.
    pub fn with_engine(&self, call: impl FnOnce(&mut Engine, f64) + Send + 'static) {
        let _ = self.messages.send(Message::Call(Box::new(call)));
    }

    /// Bytes typed in a terminal in raw mode.
    pub fn keys(&self, bytes: Vec<u8>) { let _ = self.messages.send(Message::Keys(bytes)); }

    /// Answer a request as the HTTP API would, without the socket.
    pub async fn request(&self, path: &str) -> Option<Response> {
        let (answer, wait) = oneshot::channel();
        self.messages.send(Message::Http(format!("GET {path} HTTP/1.1\r\n\r\n"), answer)).ok()?;
        wait.await.ok()
    }

    /// Stop the motors, close the link, stop serving. Returns when that is done.
    pub async fn stop(&self) {
        let (done, wait) = oneshot::channel();
        if self.messages.send(Message::Stop(done)).is_ok() { let _ = wait.await; }
    }
}

async fn run(config: ServiceConfig, mut inbox: mpsc::UnboundedReceiver<Message>, messages: mpsc::UnboundedSender<Message>,
             status: Arc<Mutex<Status>>, observer: Arc<dyn Observer>) {
    let started = Instant::now();
    let clock = move || started.elapsed().as_secs_f64();
    let mut engine = Engine::new(Config { macros_file: config.macros_file, panel_file: config.panel_file, speed: config.speed });
    engine.set_reactions(config.reactions);
    if config.reactions {
        engine.load_macros();
        engine.load_sound_names();
    }

    let (writes, write_inbox) = mpsc::unbounded_channel::<Vec<u8>>();
    let (unlink, unlink_inbox) = mpsc::unbounded_channel::<()>();
    let link = tokio::spawn(bluetooth(messages.clone(), write_inbox, unlink_inbox));

    let mut serving = false;
    let mut listener_task = None;
    if let Some(listener) = config.listener {
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        match listener.set_nonblocking(true).and_then(|_| tokio::net::TcpListener::from_std(listener)) {
            Ok(listener) => {
                observer.log(&format!("\nCONTROL PANEL: http://127.0.0.1:{port}/\n"));
                serving = true;
                listener_task = Some(tokio::spawn(serve(listener, messages.clone())));
            }
            Err(error) => observer.log(&format!("ERROR: cannot serve on port {port}: {error}")),
        }
    }

    let mut last_status: Option<Status> = None;
    let mut stopped: Option<oneshot::Sender<()>> = None;
    loop {
        // Hand on what the engine wants done, and tell the observer what changed.
        for out in engine.take_outputs() {
            match out {
                Out::Log(line) => observer.log(&line),
                Out::Write(bytes) => { let _ = writes.send(bytes); }
            }
        }
        let now_status = Status {
            bluetooth: engine.bluetooth(), connected: engine.connected(), droid_id: engine.droid_id().to_string(),
            chip_id: engine.chip_id(), affiliation_id: engine.affiliation_id(), volume: engine.volume(),
            macro_name: engine.macro_name().map(String::from), moving: engine.moving(), serving,
            shown_changes: engine.shown_changes(),
        };
        if last_status.as_ref() != Some(&now_status) {
            *status.lock().unwrap() = now_status.clone();
            observer.status_changed(&now_status);
            last_status = Some(now_status);
        }
        if stopped.is_some() { break }

        let now = clock();
        // Sleep until the engine has something to do, or something arrives. Never longer than
        // a second, so a clock hiccup cannot leave a motor running.
        let wait = engine.next_deadline(now).map_or(1.0, |at| (at - now).clamp(0.0, 1.0));
        let message = tokio::select! {
            message = inbox.recv() => message,
            _ = sleep(Duration::from_secs_f64(wait)) => None,
        };
        let now = clock();
        match message {
            Some(Message::Http(request, answer)) => {
                let _ = answer.send(engine.respond(&request, now));
                if engine.take_shutdown() { observer.quit_requested() }
            }
            Some(Message::LinkUp(id)) => engine.link_up(&id, now),
            Some(Message::LinkDown) => engine.link_down(),
            Some(Message::Received(bytes)) => engine.received(&bytes),
            Some(Message::Bluetooth(state)) => engine.set_bluetooth(state),
            Some(Message::Keys(bytes)) => { if engine.keys(&bytes, now) { observer.quit_requested() } }
            Some(Message::Call(call)) => call(&mut engine, now),
            Some(Message::Stop(done)) => {
                observer.log("stopping motors and disconnecting...");
                engine.stop_motors();
                stopped = Some(done);
            }
            None => {}
        }
        engine.tick(now);
    }

    // Give the stop commands half a second to reach the droid, then let go of it.
    if let Some(task) = listener_task { task.abort() }
    sleep(Duration::from_millis(500)).await;
    let _ = unlink.send(());
    let _ = timeout(Duration::from_secs(2), link).await;
    if let Some(done) = stopped { let _ = done.send(()); }
}

// ---- HTTP ----

/// Open the HTTP port on the loopback address. Fails when something else holds it.
pub fn listen(port: u16) -> std::io::Result<std::net::TcpListener> {
    std::net::TcpListener::bind(("127.0.0.1", port))
}

/// What a droid server already running on this port says about itself, if one answers.
pub fn ask_running_server(port: u16, path: &str) -> Option<String> {
    use std::io::{Read, Write};
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = std::net::TcpStream::connect_timeout(&address, Duration::from_millis(500)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").as_bytes()).ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    answer.split_once("\r\n\r\n").map(|(_, body)| body.to_string())
}

async fn serve(listener: tokio::net::TcpListener, messages: mpsc::UnboundedSender<Message>) {
    loop {
        let Ok((mut socket, _)) = listener.accept().await else { continue };
        let messages = messages.clone();
        tokio::spawn(async move {
            let mut buffer = vec![0u8; 8192];
            let Ok(Ok(length)) = timeout(Duration::from_secs(5), socket.read(&mut buffer)).await else { return };
            if length == 0 { return }
            let request = String::from_utf8_lossy(&buffer[..length]).into_owned();
            let (answer, wait) = oneshot::channel();
            if messages.send(Message::Http(request, answer)).is_err() { return }
            let Ok(response) = wait.await else { return };
            let head = format!(
                "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                response.status, response.content_type, response.body.len());
            let _ = socket.write_all(head.as_bytes()).await;
            let _ = socket.write_all(response.body.as_bytes()).await;
            let _ = socket.shutdown().await;
        });
    }
}

// ---- Bluetooth ----

/// Find the droid, connect, pass writes on to it and its messages back; when it goes away,
/// say so and look for it again. Runs until `unlink` fires.
async fn bluetooth(messages: mpsc::UnboundedSender<Message>, mut writes: mpsc::UnboundedReceiver<Vec<u8>>,
                   mut unlink: mpsc::UnboundedReceiver<()>) {
    let send = |message: Message| { let _ = messages.send(message); };
    // While the permission prompt is open (or Bluetooth was refused) the system gives no
    // adapter, or one whose state is unknown. That is "waiting", not an error: say so and
    // keep asking.
    let adapter: Adapter = loop {
        let found = async { Manager::new().await.ok()?.adapters().await.ok()?.into_iter().next() };
        tokio::select! {
            adapter = found => if let Some(adapter) = adapter { break adapter },
            _ = unlink.recv() => return,
        }
        send(Message::Bluetooth(Bluetooth::Waiting));
        tokio::select! { _ = sleep(Duration::from_secs(2)) => {}, _ = unlink.recv() => return }
    };
    let Ok(mut events) = adapter.events().await else { return };

    'again: loop {
        // Wait for Bluetooth to be on.
        loop {
            match adapter.adapter_state().await {
                Ok(CentralState::PoweredOn) => { send(Message::Bluetooth(Bluetooth::On)); break }
                Ok(CentralState::PoweredOff) => send(Message::Bluetooth(Bluetooth::Off)),
                _ => send(Message::Bluetooth(Bluetooth::Waiting)),
            }
            tokio::select! { _ = sleep(Duration::from_secs(2)) => {}, _ = unlink.recv() => return }
        }

        // Look for a droid.
        let _ = adapter.start_scan(ScanFilter::default()).await;
        let droid: Peripheral = 'search: loop {
            for peripheral in adapter.peripherals().await.unwrap_or_default() {
                if let Ok(Some(properties)) = peripheral.properties().await {
                    if properties.local_name.as_deref() == Some(protocol::DROID_NAME) { break 'search peripheral }
                }
            }
            tokio::select! { _ = sleep(Duration::from_millis(500)) => {}, _ = unlink.recv() => { let _ = adapter.stop_scan().await; return } }
            if !matches!(adapter.adapter_state().await, Ok(CentralState::PoweredOn)) {
                let _ = adapter.stop_scan().await;
                continue 'again; // Bluetooth went off while looking
            }
        };
        let _ = adapter.stop_scan().await;
        let id = droid.id().to_string();
        let _ = messages.send(Message::Call(Box::new({
            let id = id.clone();
            move |engine: &mut Engine, _| engine.note(format!("connecting to {id}..."))
        })));

        // Connect; give up on an attempt that hangs.
        let ready = timeout(Duration::from_secs(12), async {
            droid.connect().await.ok()?;
            droid.discover_services().await.ok()?;
            let characteristics = droid.characteristics();
            let command = characteristics.iter().find(|c| c.uuid == protocol::COMMAND)?.clone();
            if let Some(notify) = characteristics.iter().find(|c| c.uuid == protocol::NOTIFY) {
                droid.subscribe(notify).await.ok()?;
            }
            Some(command)
        }).await;
        let Ok(Some(command)) = ready else {
            let _ = droid.disconnect().await;
            let _ = messages.send(Message::Call(Box::new(|engine: &mut Engine, _| engine.note("connection attempt failed, retrying"))));
            tokio::select! { _ = sleep(Duration::from_secs(2)) => {}, _ = unlink.recv() => return }
            continue;
        };
        let kind = if command.properties.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE) { WriteType::WithoutResponse } else { WriteType::WithResponse };
        let Ok(mut notifications) = droid.notifications().await else { let _ = droid.disconnect().await; continue };
        // Anything written while there was no droid is not for this one.
        while writes.try_recv().is_ok() {}
        send(Message::LinkUp(id));

        // The link is up: pass things both ways until it breaks.
        let mut check = tokio::time::interval(Duration::from_secs(2));
        loop {
            tokio::select! {
                bytes = writes.recv() => match bytes {
                    Some(bytes) => { let _ = droid.write(&command, &bytes, kind).await; }
                    None => return,
                },
                message = notifications.next() => match message {
                    Some(message) => send(Message::Received(message.value)),
                    None => break,
                },
                event = events.next() => {
                    if let Some(CentralEvent::DeviceDisconnected(gone)) = event { if gone == droid.id() { break } }
                }
                // Belt and braces: ask the link itself now and then.
                _ = check.tick() => if !droid.is_connected().await.unwrap_or(false) { break },
                _ = unlink.recv() => { let _ = droid.disconnect().await; return }
            }
        }
        send(Message::LinkDown);
        let _ = droid.disconnect().await;
    }
}

// ---- one-off: list what is around ----

/// One device seen while scanning.
pub struct Seen {
    pub id: String,
    pub name: String,
    pub rssi: Option<i16>,
    pub manufacturer: String,
    pub is_droid: bool,
}

/// Scan for `seconds` and call `found` for every device, once per name it shows.
pub async fn scan(seconds: f64, mut found: impl FnMut(&Seen)) -> Result<usize, String> {
    let manager = Manager::new().await.map_err(|e| e.to_string())?;
    let adapter = manager.adapters().await.map_err(|e| e.to_string())?.into_iter().next().ok_or("no Bluetooth adapter")?;
    adapter.start_scan(ScanFilter::default()).await.map_err(|e| e.to_string())?;
    let mut seen: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let end = Instant::now() + Duration::from_secs_f64(seconds);
    while Instant::now() < end {
        for peripheral in adapter.peripherals().await.unwrap_or_default() {
            let Ok(Some(properties)) = peripheral.properties().await else { continue };
            let name = properties.local_name.clone().unwrap_or_else(|| "-".into());
            let mut makers: Vec<_> = properties.manufacturer_data.iter().collect();
            makers.sort();
            let manufacturer = makers.iter().map(|(id, data)| format!("{:02x}{:02x}{}", **id & 0xff, **id >> 8, protocol::hex(data))).collect::<Vec<_>>().join(",");
            let key = format!("{name}|{manufacturer}");
            let id = peripheral.id().to_string();
            if seen.get(&id) != Some(&key) {
                seen.insert(id.clone(), key);
                let is_droid = name == protocol::DROID_NAME || properties.manufacturer_data.contains_key(&protocol::DISNEY_MANUFACTURER);
                found(&Seen { id, name, rssi: properties.rssi, manufacturer: if manufacturer.is_empty() { "-".into() } else { manufacturer }, is_droid });
            }
        }
        sleep(Duration::from_millis(500)).await;
    }
    let _ = adapter.stop_scan().await;
    Ok(seen.len())
}

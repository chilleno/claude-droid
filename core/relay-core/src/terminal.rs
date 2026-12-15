//! The home session's own terminal. Droid Ears runs the home session's Claude Code itself,
//! in a pseudo-terminal it owns (`start`), instead of in an iTerm2 tab: the process lives as
//! long as the app does, whether a window shows it or not, and the keeper (`home::keep`)
//! starts it again when it ends.
//!
//! What it writes is kept, the last `KEPT` bytes of it as they came (`Ring`), so that a view
//! opened later (the Sessions window, a phone) plays it back and shows the screen as it is.
//! Views read from an offset (`read`) and write keys (`write`). Each view says its size
//! (`view`); the terminal has one size: the fewest columns and rows of the views open, so
//! that each of them shows all of it (a larger one leaves room to the right and below);
//! while none is open it keeps the size it had (`size_for`).
//!
//! Other programs (a hook answering a question from the notch, `claude-relay say` and
//! `report`) type into it through a socket in the data folder that the app listens on
//! (`serve`, `send_keys`): a key at a time, a moment apart, as into iTerm2, and only into
//! the terminal device they name, so that nothing meant for a session that ended lands in
//! the one started after it.
//!
//! Its Claude Code is told apart from others by `TERM_PROGRAM` (`TERM_PROGRAM_NAME`): its
//! sessions are at `PLACE`, and typed into here.

use crate::typing::Key;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// What its Claude Code finds in `TERM_PROGRAM`: how the hooks and `ps` know it.
pub const TERM_PROGRAM_NAME: &str = "DroidEars";
/// Where a session in it runs (`sessions::Session::place`).
pub const PLACE: &str = "droid";
/// Set in the checks: the program to run instead of Claude Code (a pretend one).
pub const PROGRAM_OVERRIDE: &str = "DROID_HOME_PROGRAM";
/// How much of what it wrote is kept to play back.
pub const KEPT: usize = 512 * 1024;
/// The size before any view said one.
pub const FIRST_SIZE: (u16, u16) = (120, 40);
/// The view of the Mac's Sessions window.
pub const MAC: &str = "mac";

/// The socket other programs type through, in the data folder.
pub fn socket(data: &Path) -> PathBuf { data.join("home-terminal.sock") }

/// Which process runs in it, on which terminal device: kept in the data folder, so that
/// other programs know that session for the home session's own (`sessions::local`), also
/// where `ps` does not tell a process's environment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Noted { pub pid: u32, pub tty: String }

fn noted_file(data: &Path) -> PathBuf { data.join("home-terminal.json") }

/// Keep which process runs in it now (None: none).
pub fn note(data: &Path, running: Option<Noted>) {
    match running.and_then(|n| serde_json::to_vec(&n).ok()) {
        Some(bytes) => { let _ = std::fs::write(noted_file(data), bytes); }
        None => { let _ = std::fs::remove_file(noted_file(data)); }
    }
}

/// The process kept as running in it, if any.
pub fn noted(data: &Path) -> Option<Noted> {
    std::fs::read(noted_file(data)).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(|n: &Noted| n.pid != 0 && !n.tty.is_empty())
}

// ---- what it wrote ----

/// The last bytes written, counted from the first one ever (an offset stays valid as the
/// oldest go).
#[derive(Debug)]
pub struct Ring { start: u64, bytes: VecDeque<u8>, most: usize }

fn continues(byte: u8) -> bool { byte & 0xC0 == 0x80 }

impl Ring {
    pub fn new(most: usize) -> Ring { Ring { start: 0, bytes: VecDeque::new(), most } }
    /// The offset after the last byte.
    pub fn end(&self) -> u64 { self.start + self.bytes.len() as u64 }
    pub fn start(&self) -> u64 { self.start }
    pub fn push(&mut self, data: &[u8]) {
        self.bytes.extend(data);
        if self.bytes.len() <= self.most { return }
        // An eighth more than needed goes, then on to a line's start (within 4 kB) and never
        // into the middle of a character: played back, the first line is a whole one.
        let mut drop = self.bytes.len() - self.most + self.most / 8;
        let line = self.bytes.iter().skip(drop).take(4096).position(|b| *b == b'\n');
        if let Some(at) = line { drop += at + 1 }
        while drop < self.bytes.len() && continues(self.bytes[drop]) { drop += 1 }
        self.bytes.drain(..drop);
        self.start += drop as u64;
    }
    /// Begin anew after `start` (a new process): offsets go on from where they were.
    pub fn restart(&mut self) { self.start = self.end(); self.bytes.clear(); }
    /// What came from `at` on, at most `most` bytes and never ending inside a character;
    /// and whether `at` was not kept (or never was): then what is answered begins at the
    /// oldest byte kept, and the view starts over.
    pub fn since(&self, at: u64, most: usize) -> (Vec<u8>, u64, bool) {
        let reset = at < self.start || at > self.end();
        let from = if reset { self.start } else { at };
        let skip = (from - self.start) as usize;
        let left = self.bytes.len() - skip;
        let mut take = left.min(most.max(1));
        while take > 0 && take < left && continues(self.bytes[skip + take]) { take -= 1 }
        // Less room than one character: that character whole.
        if take == 0 && left > 0 { take = 1; while take < left && continues(self.bytes[skip + take]) { take += 1 } }
        let data: Vec<u8> = self.bytes.iter().skip(skip).take(take).copied().collect();
        (data, from + take as u64, reset)
    }
}

// ---- the process and its views ----

/// One view and its size.
#[derive(Clone, Debug, PartialEq)]
pub struct Viewer { pub name: String, pub cols: u16, pub rows: u16, pub at: Instant }

/// The size the terminal takes: the fewest columns and rows of the views open (only the
/// Mac's: the Mac's; only a phone's: the phone's); None: no view is open (it stays as it is).
pub fn size_for(viewers: &[Viewer]) -> Option<(u16, u16)> {
    let cols = viewers.iter().map(|v| v.cols).min()?;
    let rows = viewers.iter().map(|v| v.rows).min()?;
    Some((cols.clamp(20, 500), rows.clamp(5, 300)))
}

struct Hub {
    ring: Ring,
    /// One more at every start: a view that read another start's output starts over.
    generation: u32,
    child: Option<std::process::Child>,
    master: Option<Arc<std::fs::File>>,
    tty: String,
    folder: PathBuf,
    size: (u16, u16),
    viewers: Vec<Viewer>,
    started: Option<Instant>,
    /// When its process was seen gone (None: it runs, or none was started).
    ended: Option<Instant>,
}

fn hub() -> &'static Mutex<Hub> {
    static HUB: OnceLock<Mutex<Hub>> = OnceLock::new();
    HUB.get_or_init(|| Mutex::new(Hub { ring: Ring::new(KEPT), generation: 0, child: None, master: None, tty: String::new(),
                                        folder: PathBuf::new(), size: FIRST_SIZE, viewers: vec![], started: None, ended: None }))
}

/// Whether its process runs now.
pub fn running() -> bool {
    let mut hub = hub().lock().unwrap();
    let runs = hub.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)));
    if !runs && hub.started.is_some() && hub.ended.is_none() { hub.ended = Some(Instant::now()) }
    runs
}

/// The process of now, for the way out (`end_at_exit`): read without a lock.
static CHILD: AtomicI32 = AtomicI32::new(0);

/// Whether its process runs now, started in `folder`.
pub fn runs_in(folder: &Path) -> bool {
    running() && crate::home::same_folder(&hub().lock().unwrap().folder.clone(), folder)
}

/// Its terminal device while it runs ("/dev/ttys012").
pub fn tty() -> Option<String> {
    let running = running();
    let hub = hub().lock().unwrap();
    (running && !hub.tty.is_empty()).then(|| hub.tty.clone())
}

/// Its process, while it runs.
pub fn pid() -> Option<u32> {
    let running = running();
    let hub = hub().lock().unwrap();
    hub.child.as_ref().filter(|_| running).map(|c| c.id())
}

/// What it wrote since `at`, as one view reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chunk {
    pub data: Vec<u8>,
    /// Where to read from next time.
    pub next: u64,
    /// The view starts over: clear the screen, then show `data`.
    pub reset: bool,
    pub generation: u32,
    pub running: bool,
    pub cols: u16,
    pub rows: u16,
}

/// Read from `at` of the start `generation` (another start than the one now: from the
/// beginning of what is kept, with `reset`).
pub fn read(generation: u32, at: u64, most: usize) -> Chunk {
    let running = running();
    let hub = hub().lock().unwrap();
    let (data, next, reset) = hub.ring.since(if generation == hub.generation { at } else { u64::MAX }, most);
    Chunk { data, next, reset, generation: hub.generation, running, cols: hub.size.0, rows: hub.size.1 }
}

/// Write what a view typed (keys as the terminal sends them).
pub fn write(bytes: &[u8]) -> bool {
    if bytes.is_empty() { return true }
    let master = hub().lock().unwrap().master.clone();
    master.is_some_and(|m| (&*m).write_all(bytes).is_ok())
}

/// A view is open, at this size (asked again whenever its size changes).
pub fn view(name: &str, cols: u16, rows: u16) {
    let mut hub = hub().lock().unwrap();
    hub.viewers.retain(|v| v.name != name);
    hub.viewers.push(Viewer { name: name.to_string(), cols, rows, at: Instant::now() });
    resize(&mut hub);
}

/// A view closed.
pub fn unview(name: &str) {
    let mut hub = hub().lock().unwrap();
    hub.viewers.retain(|v| v.name != name);
    resize(&mut hub);
}

fn resize(hub: &mut Hub) {
    let Some(size) = size_for(&hub.viewers) else { return };
    if size == hub.size { return }
    hub.size = size;
    if let Some(master) = &hub.master { set_size(master, size) }
}

#[cfg(unix)]
fn set_size(master: &std::fs::File, (cols, rows): (u16, u16)) {
    use std::os::fd::AsRawFd;
    let ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
    // Its foreground programs are told (SIGWINCH) and draw anew.
    unsafe { libc::ioctl(master.as_raw_fd(), libc::TIOCSWINSZ, &ws) };
}

/// The keys a person would press, written into its terminal when it runs on `tty`: one
/// write each, a moment apart (Claude Code takes text that comes at once as pasted, and
/// Enter after it as part of it). False: it does not run there.
pub fn type_keys(tty: &str, keys: &[Key]) -> bool {
    let master = {
        let hub = hub().lock().unwrap();
        if hub.tty != tty || tty.is_empty() { return false }
        hub.master.clone()
    };
    let Some(master) = master else { return false };
    if !running() { return false }
    for (n, key) in keys.iter().enumerate() {
        if n > 0 { std::thread::sleep(Duration::from_millis(250)) }
        let bytes: Vec<u8> = match key { Key::Text(text) => text.as_bytes().to_vec(), Key::Escape => vec![0x1b], Key::Enter => vec![b'\r'] };
        if (&*master).write_all(&bytes).is_err() { return false }
    }
    true
}

/// Start `program` in a new terminal, in `folder`, with exactly `env`. Its output is kept
/// from now on (what the one before wrote goes). Answers its terminal device.
#[cfg(target_os = "macos")]
pub fn start(program: &str, args: &[String], folder: &Path, env: &[(String, String)]) -> Result<String, String> {
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    if running() { return Err("It already runs.".into()) }
    let size = hub().lock().unwrap().size;
    let (mut master, mut slave) = (-1, -1);
    let mut name = [0 as libc::c_char; 1024];
    let mut ws = libc::winsize { ws_row: size.1, ws_col: size.0, ws_xpixel: 0, ws_ypixel: 0 };
    if unsafe { libc::openpty(&mut master, &mut slave, name.as_mut_ptr(), std::ptr::null_mut(), &mut ws) } != 0 {
        return Err(format!("No terminal could be made ({}).", std::io::Error::last_os_error()));
    }
    let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
    let tty = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }.to_string_lossy().into_owned();
    // Neither end goes to other programs this app starts; the child gets the slave as its
    // standard input and output only.
    for fd in [&master, &slave] {
        use std::os::fd::AsRawFd;
        unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    let io = |fd: &OwnedFd| fd.try_clone().map(std::process::Stdio::from).map_err(|e| format!("The terminal could not be passed on ({e})."));
    let mut command = std::process::Command::new(program);
    command.args(args).current_dir(folder).env_clear().envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(io(&slave)?).stdout(io(&slave)?).stderr(io(&slave)?);
    // A session of its own, with this terminal as its controlling one: Ctrl-C, the size,
    // and the end of the terminal reach it as in any terminal.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 { return Err(std::io::Error::last_os_error()) }
            if libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 { return Err(std::io::Error::last_os_error()) }
            Ok(())
        });
    }
    let child = command.spawn().map_err(|e| format!("{program} could not be started ({e})."))?;
    let pid = child.id();
    drop(slave);
    let master = Arc::new(std::fs::File::from(master));
    let mut reading = master.try_clone().map_err(|e| format!("The terminal could not be read ({e})."))?;
    let generation = {
        let mut hub = hub().lock().unwrap();
        hub.ring.restart();
        hub.generation = hub.generation.wrapping_add(1);
        hub.child = Some(child);
        hub.master = Some(master);
        hub.tty = tty.clone();
        hub.folder = folder.to_path_buf();
        hub.started = Some(Instant::now());
        hub.ended = None;
        hub.generation
    };
    CHILD.store(pid as i32, Ordering::SeqCst);
    std::thread::spawn(move || {
        let mut buffer = vec![0u8; 16 * 1024];
        loop {
            match reading.read(&mut buffer) {
                Ok(0) => { ended(generation); break }
                Ok(n) => {
                    let mut hub = hub().lock().unwrap();
                    if hub.generation != generation { break }
                    hub.ring.push(&buffer[..n]);
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                // EIO: every program on the terminal is gone.
                Err(_) => { ended(generation); break }
            }
        }
    });
    Ok(tty)
}

/// The terminal of the start `generation` was let go by every program on it: its process ended.
#[cfg(target_os = "macos")]
fn ended(generation: u32) {
    let mut hub = hub().lock().unwrap();
    if hub.generation == generation && hub.ended.is_none() { hub.ended = Some(Instant::now()) }
}

#[cfg(not(target_os = "macos"))]
pub fn start(_program: &str, _args: &[String], _folder: &Path, _env: &[(String, String)]) -> Result<String, String> {
    Err("Only a Mac runs the home session.".into())
}

/// End it, as closing a terminal window does (SIGHUP to its whole session), and after a few
/// seconds for good. What it wrote stays to be read.
pub fn stop() {
    let (child, master) = {
        let mut hub = hub().lock().unwrap();
        hub.tty.clear();
        (hub.child.take(), hub.master.take())
    };
    CHILD.store(0, Ordering::SeqCst);
    let Some(mut child) = child else { return };
    let pid = child.id() as i32;
    #[cfg(unix)]
    unsafe { libc::kill(-pid, libc::SIGHUP); libc::kill(pid, libc::SIGHUP); }
    drop(master);
    std::thread::spawn(move || {
        for _ in 0..30 {
            if !matches!(child.try_wait(), Ok(None)) { return }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = child.kill();
        let _ = child.wait();
    });
}

/// How long ago it was started.
pub fn since_start() -> Option<Duration> { hub().lock().unwrap().started.map(|s| s.elapsed()) }

/// How long the last process ran, once it ended (None: it runs, or none was started).
pub fn lasted() -> Option<Duration> {
    let hub = hub().lock().unwrap();
    hub.started.zip(hub.ended).map(|(s, e)| e.saturating_duration_since(s))
}

/// The last words it wrote (at most `most` bytes of the start of now), as text.
pub fn last_words(most: usize) -> String {
    let hub = hub().lock().unwrap();
    let from = hub.ring.end().saturating_sub(most as u64).max(hub.ring.start());
    String::from_utf8_lossy(&hub.ring.since(from, most).0).into_owned()
}

/// When this app's process ends (the menu's Quit, an update, `earsctl stop`), its Claude is
/// ended as closing a terminal window ends it (SIGHUP), and given up to `END_WAIT` to write
/// what it keeps and go, so that its conversation can be taken up again at the next start.
/// Once per app; asking again changes nothing.
pub fn end_at_exit() {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    if REGISTERED.set(()).is_err() { return }
    #[cfg(unix)]
    unsafe { libc::atexit(end_now); }
}

/// How long the app waits on its way out for its Claude to end.
pub const END_WAIT: Duration = Duration::from_millis(2500);

/// Run on the app's way out, maybe from a signal handler: no lock, no allocation.
#[cfg(unix)]
extern "C" fn end_now() {
    let pid = CHILD.swap(0, Ordering::SeqCst);
    if pid <= 0 { return }
    unsafe {
        libc::kill(-pid, libc::SIGHUP);
        libc::kill(pid, libc::SIGHUP);
        let steps = END_WAIT.as_millis() as u32 / 50;
        for _ in 0..steps {
            let mut status = 0;
            let done = libc::waitpid(pid, &mut status, libc::WNOHANG);
            if done == pid || (done == -1 && libc::kill(pid, 0) != 0) { return }
            libc::usleep(50_000);
        }
    }
}

// ---- its environment ----

/// What Droid Ears' own environment may hold that is not for the home session: another
/// terminal's names (Droid Ears started from one), and Claude Code's names of a session
/// (`starting::INHERITED`, `starting::from_a_session`).
fn not_passed(name: &str) -> bool {
    crate::starting::INHERITED.contains(&name)
        // A profile the user chose stays: the home session is started with it.
        || (crate::starting::from_a_session(name) && name != "CLAUDE_CONFIG_DIR")
        || ["TERM", "TERM_PROGRAM", "TERM_PROGRAM_VERSION", "TERM_SESSION_ID", "LC_TERMINAL", "LC_TERMINAL_VERSION", "COLORTERM",
            "COLORFGBG", "TMUX", "TMUX_PANE", "STY", "WINDOWID", "COLUMNS", "LINES", "PWD", "OLDPWD", "SHLVL", "_"].contains(&name)
        || name.starts_with("ITERM_") || name.starts_with("KITTY_") || name.starts_with("VSCODE_") || name.starts_with("GHOSTTY_")
}

/// The environment of the home session's Claude Code, from the app's own (`own`): without
/// the names of another terminal or Claude Code session, as a terminal of its own with 256
/// and true colours, in UTF-8, and with a PATH that finds Claude Code and what it needs
/// (`path`: the user's login shell's PATH, when known; the program's folder first).
pub fn environment(own: impl IntoIterator<Item = (String, String)>, program: &str, path: Option<&str>) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = own.into_iter().filter(|(k, _)| !not_passed(k)).collect();
    let set = |env: &mut Vec<(String, String)>, key: &str, value: String| {
        env.retain(|(k, _)| k != key);
        env.push((key.to_string(), value));
    };
    set(&mut env, "TERM", "xterm-256color".into());
    set(&mut env, "COLORTERM", "truecolor".into());
    set(&mut env, "TERM_PROGRAM", TERM_PROGRAM_NAME.into());
    let utf8 = |k: &str| env.iter().any(|(key, v)| key == k && v.to_ascii_uppercase().replace('-', "").contains("UTF8"));
    if !utf8("LC_ALL") && !utf8("LC_CTYPE") && !utf8("LANG") {
        env.retain(|(k, _)| k != "LC_ALL" && k != "LC_CTYPE");
        set(&mut env, "LANG", "en_US.UTF-8".into());
    }
    let mut parts: Vec<String> = vec![];
    if let Some(dir) = Path::new(program).parent().filter(|d| program.starts_with('/') && !d.as_os_str().is_empty()) {
        parts.push(dir.to_string_lossy().into_owned());
    }
    let base = path.map(String::from).or_else(|| env.iter().find(|(k, _)| k == "PATH").map(|(_, v)| v.clone()))
        .unwrap_or_else(|| "/usr/bin:/bin:/usr/sbin:/sbin".into());
    for part in base.split(':').chain(["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"]) {
        if !part.is_empty() && !parts.iter().any(|p| p == part) { parts.push(part.to_string()) }
    }
    set(&mut env, "PATH", parts.join(":"));
    env.sort();
    env
}

/// The PATH the user's login shell sets up (nvm and the like), or None.
pub fn login_path() -> Option<String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let out = std::process::Command::new(shell).args(["-lic", "printf '\\n%s\\n' \"$PATH\""]).stdin(std::process::Stdio::null()).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| l.starts_with('/') && l.contains(':')).last().map(String::from)
}

// ---- typing from other programs ----

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Typed { tty: String, keys: Vec<Key> }

/// Listen on the socket in `data` for keys other programs type (once per data folder; asking
/// again changes nothing). Only this user can reach it: it is made readable by its owner only.
pub fn serve(data: &Path) {
    static SERVING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    {
        let mut serving = SERVING.lock().unwrap_or_else(|e| e.into_inner());
        if serving.iter().any(|d| d == data) { return }
        serving.push(data.to_path_buf());
    }
    let path = socket(data);
    let _ = std::fs::remove_file(&path);
    let listener = match std::os::unix::net::UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => { eprintln!("HOME: its terminal cannot be typed into from other programs: {} ({e})", path.display()); return }
    };
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)); }
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut line = String::new();
                let mut reader = std::io::BufReader::new(&stream);
                if reader.read_line(&mut line).is_err() { return }
                let answer = match serde_json::from_str::<Typed>(&line) {
                    Ok(typed) if typed.keys.len() <= 64 => if type_keys(&typed.tty, &typed.keys) { "ok\n" } else { "notfound\n" },
                    _ => "bad\n",
                };
                let _ = (&stream).write_all(answer.as_bytes());
            });
        }
    });
}

/// Type `keys` into the home session's terminal on `tty`, through the app that runs it
/// (whose data folder is `data`). False: the app is not there, or the terminal is not.
pub fn send_keys(data: &Path, tty: &str, keys: &[Key]) -> bool {
    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(socket(data)) else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5 + keys.len() as u64)));
    let Ok(mut line) = serde_json::to_string(&Typed { tty: tty.to_string(), keys: keys.to_vec() }) else { return false };
    line.push('\n');
    if stream.write_all(line.as_bytes()).is_err() { return false }
    let mut answer = String::new();
    let _ = std::io::BufReader::new(stream).read_line(&mut answer);
    answer.trim() == "ok"
}

/// The checks that start a program in the one terminal take turns.
#[cfg(test)]
pub(crate) fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_it_wrote_is_kept_and_read_from_any_offset() {
        let mut ring = Ring::new(64);
        ring.push(b"hello ");
        ring.push(b"world\n");
        assert_eq!(ring.since(0, 100), (b"hello world\n".to_vec(), 12, false));
        assert_eq!(ring.since(6, 3), (b"wor".to_vec(), 9, false));
        assert_eq!(ring.since(12, 100), (vec![], 12, false), "nothing new");
        assert_eq!(ring.since(99, 100).2, true, "an offset never written: from the start");
        // Past its size the oldest go, to a line's start: played back it begins whole.
        for n in 0..20 { ring.push(format!("line {n:02}\n").as_bytes()) }
        assert!(ring.end() - ring.start() <= 64);
        let (data, next, reset) = ring.since(0, 1000);
        assert!(reset && next == ring.end());
        assert!(data.starts_with(b"line ") && data.ends_with(b"line 19\n"), "{}", String::from_utf8_lossy(&data));
        // Never cut inside a character.
        let mut ring = Ring::new(1000);
        ring.push("añb€c".as_bytes());
        let (first, next, _) = ring.since(0, 2);
        assert_eq!(first, b"a");
        let (second, _, _) = ring.since(next, 3);
        assert_eq!(String::from_utf8(second).unwrap(), "ñb");
        // A new start: offsets go on, the old output goes.
        ring.restart();
        assert_eq!(ring.since(0, 10), (vec![], ring.end(), true));
    }

    #[test]
    fn its_size_fits_every_view_that_is_open() {
        let at = Instant::now();
        let v = |name: &str, cols, rows, ago: u64| Viewer { name: name.into(), cols, rows, at: at - Duration::from_secs(ago) };
        assert_eq!(size_for(&[]), None, "nobody looks: it stays as it is");
        assert_eq!(size_for(&[v(MAC, 140, 42, 10)]), Some((140, 42)), "the Mac's alone");
        assert_eq!(size_for(&[v("phone-b", 48, 30, 1)]), Some((48, 30)), "a phone's alone");
        assert_eq!(size_for(&[v(MAC, 140, 42, 10), v("phone-b", 48, 50, 1)]), Some((48, 42)), "both: what fits both");
        assert_eq!(size_for(&[v("phone", 2, 1, 0)]), Some((20, 5)), "never too small to draw in");
    }

    #[test]
    fn its_environment_is_a_terminal_of_its_own() {
        let own = [("HOME", "/Users/me"), ("PATH", "/usr/bin:/bin"), ("TERM_PROGRAM", "iTerm.app"), ("ITERM_SESSION_ID", "w0t0"),
                   ("CLAUDECODE", "1"), ("CLAUDE_CODE_CHILD_SESSION", "1"), ("CLAUDE_CONFIG_DIR", "/Users/me/.claude-work"), ("LANG", "C")]
            .map(|(k, v)| (k.to_string(), v.to_string()));
        let env = environment(own.clone(), "/Users/me/.nvm/versions/node/v24/bin/claude", Some("/Users/me/bin:/usr/bin:/bin"));
        let get = |k: &str| env.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
        assert_eq!(get("TERM"), Some("xterm-256color"));
        assert_eq!(get("COLORTERM"), Some("truecolor"));
        assert_eq!(get("TERM_PROGRAM"), Some(TERM_PROGRAM_NAME));
        assert_eq!(get("LANG"), Some("en_US.UTF-8"));
        assert_eq!(get("HOME"), Some("/Users/me"));
        assert_eq!(get("CLAUDE_CONFIG_DIR"), Some("/Users/me/.claude-work"), "the user's own settings stay");
        for gone in ["ITERM_SESSION_ID", "CLAUDECODE", "CLAUDE_CODE_CHILD_SESSION"] { assert_eq!(get(gone), None, "{gone}") }
        let path = get("PATH").unwrap();
        assert!(path.starts_with("/Users/me/.nvm/versions/node/v24/bin:/Users/me/bin:/usr/bin:/bin:"), "{path}");
        assert_eq!(path.split(':').filter(|p| *p == "/usr/bin").count(), 1);
        // A UTF-8 locale the user set stays.
        let mut own = own.to_vec();
        own.push(("LC_ALL".into(), "es_CL.UTF-8".into()));
        let env = environment(own, "claude", None);
        assert!(env.iter().any(|(k, v)| k == "LC_ALL" && v == "es_CL.UTF-8") && env.iter().any(|(k, v)| k == "LANG" && v == "C"));
    }

    /// A pretend program in its terminal: what it writes is read back, keys typed through
    /// the socket reach it, the size goes to it, and it ends when stopped.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_program_runs_in_it_and_is_typed_into() {
        let _turn = one_at_a_time();
        let data = std::env::temp_dir().join(format!("relay-term-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let script = "printf 'ready %s\\n' \"$TERM_PROGRAM\"; stty -echo; while IFS= read -r line; do printf 'got:%s size:%s\\n' \"$line\" \"$(stty size)\"; done";
        let env = environment(std::env::vars(), "/bin/sh", None);
        let tty = start("/bin/sh", &["-c".into(), script.into()], &data, &env).unwrap();
        assert!(tty.starts_with("/dev/ttys"), "{tty}");
        assert!(running() && self::tty().as_deref() == Some(tty.as_str()));
        let wait_for = |wanted: &str| -> String {
            for _ in 0..100 {
                let chunk = read(0, 0, KEPT);
                let text = String::from_utf8_lossy(&chunk.data).into_owned();
                if text.contains(wanted) { return text }
                std::thread::sleep(Duration::from_millis(50));
            }
            panic!("never wrote {wanted:?}: {:?}", String::from_utf8_lossy(&read(0, 0, KEPT).data))
        };
        wait_for("ready DroidEars");
        view(MAC, 100, 30);
        serve(&data);
        assert!(send_keys(&data, &tty, &[Key::Text("hello there".into()), Key::Enter]));
        wait_for("got:hello there size:30 100");
        assert!(!send_keys(&data, "/dev/ttys999", &[Key::Enter]), "not into another terminal");
        assert!(write(b"from a view\r"));
        wait_for("got:from a view");
        // A view that read up to the end gets only what is new; one of another start, all.
        let now = read(0, 0, KEPT);
        assert!(read(now.generation, now.next, KEPT).data.is_empty());
        assert!(read(now.generation.wrapping_add(7), now.next, KEPT).reset);
        unview(MAC);
        stop();
        for _ in 0..50 { if !running() { break } std::thread::sleep(Duration::from_millis(50)) }
        assert!(!running() && self::tty().is_none());
        assert!(lasted().is_some(), "how long it ran is known once it ended");
        assert!(!send_keys(&data, &tty, &[Key::Enter]), "it ended");
        let _ = std::fs::remove_dir_all(data);
    }
}

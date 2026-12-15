//! A new Claude Code session, started from a phone: in a new iTerm2 tab, in one of the
//! project folders this Mac worked in lately.
//!
//! The phone never names a command. It is offered the recent project folders (`recent`),
//! sends back the path of one, and only a path from what it was offered is opened
//! (`pick`). What is typed into the new tab is made here, from that path alone: `cd` into
//! it and `claude`. A first message, when there is one, is not typed into the shell at all:
//! it waits until Claude runs in the tab and goes to Claude like any message from a phone.
//!
//! The folders are the ones Claude Code was told to trust (`projects` of `.claude.json`, in
//! the home folder and in every profile's folder, with the trust question answered): any
//! other would open on Claude's "Do you trust the files in this folder?", which nobody at
//! the Mac is there to answer. The folders sessions run in now come first, when trusted;
//! the others most recently used first, by the newest conversation record kept for each.
//!
//! Trust is kept per profile: a folder trusted only in `~/.claude-personal` asks again when
//! Claude starts with the default profile. So each folder offered carries the profile that
//! trusts it (`Project::config`), and Claude is started there with that profile
//! (`CLAUDE_CONFIG_DIR`). It is decided here, on the Mac, and only ever taken from the list
//! the Mac offered: the phone sends back a path, nothing else.

use crate::sessions::Session;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// The most folders a phone is offered: enough to find the usual ones, few enough to read.
pub const MOST: usize = 12;

/// One project folder a session can be started in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// In full: what the phone sends back.
    pub path: String,
    /// Its last part, as people name it.
    #[serde(default)]
    pub name: String,
    /// The Claude Code profile that trusts it: its config folder ("/Users/you/.claude-personal"),
    /// or empty for the default one (`~/.claude.json`). Claude is started with it.
    #[serde(default)]
    pub config: String,
}

impl Project {
    /// The profile's name, as people say it ("personal"); empty for the default one.
    pub fn profile(&self) -> String { crate::session::profile_name(Some(&self.config), "") }
}

/// Claude Code's config folders in this home: `.claude` and every `.claude-NAME`, by name.
fn configs(home: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(home).into_iter().flatten().flatten()
        .filter(|e| { let n = e.file_name().to_string_lossy().into_owned(); n == ".claude" || n.starts_with(".claude-") })
        .map(|e| e.path()).filter(|p| p.is_dir()).collect();
    found.sort();
    found
}

/// The folders one `.claude.json` trusts: those whose trust question was answered yes
/// (`hasTrustDialogAccepted`). Only the folder itself counts, as written there.
fn trusted_in(file: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(file) else { return vec![] };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else { return vec![] };
    let Some(projects) = value["projects"].as_object() else { return vec![] };
    projects.iter().filter(|(_, p)| p["hasTrustDialogAccepted"].as_bool() == Some(true)).map(|(path, _)| path.trim_end_matches('/').to_string()).collect()
}

/// The folders Claude Code trusts, each with the profile that trusts it (its config folder;
/// "" for the default, `~/.claude.json`): the default when it does, since Claude starts
/// with it unless told otherwise; else the profile it was last worked in, of those that
/// trust it (the first by name when none has a record of it). A profile whose folder
/// cannot be typed safely is not used.
fn trusted(home: &Path) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = trusted_in(&home.join(".claude.json")).into_iter().map(|p| (p, String::new())).collect();
    let mut chosen: Vec<(String, PathBuf, f64)> = vec![];
    for config in configs(home) {
        if !typable(&config.to_string_lossy()) { continue }
        for path in trusted_in(&config.join(".claude.json")) {
            if found.iter().any(|(p, _)| *p == path) { continue }
            let at = last_used(std::slice::from_ref(&config), &path);
            match chosen.iter_mut().find(|(p, _, _)| *p == path) {
                Some(was) => if at > was.2 { *was = (path, config.clone(), at) },
                None => chosen.push((path, config.clone(), at)),
            }
        }
    }
    found.extend(chosen.into_iter().map(|(path, config, _)| (path, config.to_string_lossy().into_owned())));
    found
}

fn seconds(time: std::io::Result<std::time::SystemTime>) -> f64 {
    time.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64())
}

/// When a folder was last worked in: the newest conversation record Claude Code keeps for
/// it, in any profile. 0 when there is none.
fn last_used(configs: &[PathBuf], path: &str) -> f64 {
    let slug: String = path.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let mut newest: f64 = 0.0;
    for config in configs {
        let dir = config.join("projects").join(&slug);
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if entry.path().extension().is_some_and(|e| e == "jsonl") { newest = newest.max(seconds(entry.metadata().and_then(|m| m.modified()))) }
        }
    }
    newest
}

/// A path that can be typed into a shell inside single quotes, the same in every shell:
/// in full, and without a quote, a backslash or a control character. Any other is left out
/// of the list rather than typed with care.
pub fn typable(path: &str) -> bool {
    path.starts_with('/') && !path.chars().any(|c| c == '\'' || c == '\\' || c.is_control())
}

/// The project folders a new session can be started in: those of the sessions running now
/// first, then the others by when they were last worked in. Only folders Claude Code
/// trusts, that exist and can be typed safely; at most `MOST`.
pub fn recent(home: &Path, running: &[Session]) -> Vec<Project> {
    recent_used(home, running, MOST).into_iter().map(|(project, _)| project).collect()
}

/// The same list, at most `most` long, each folder with when it was last worked in
/// (`f64::MAX`: a session runs there now; 0: never, as far as the records go).
pub fn recent_used(home: &Path, running: &[Session], most: usize) -> Vec<(Project, f64)> {
    let configs = configs(home);
    let trusted = trusted(home);
    let mut found: Vec<(String, f64)> = vec![];
    let mut add = |path: &str, at: f64| {
        let path = path.trim_end_matches('/');
        if path.is_empty() || !typable(path) || !trusted.iter().any(|(t, _)| t == path) { return }
        match found.iter_mut().find(|(p, _)| p == path) {
            Some((_, was)) => *was = was.max(at),
            None => found.push((path.to_string(), at)),
        }
    };
    // A running session's folder counts as used now (its updates may be a moment old).
    for session in running.iter().filter(|s| s.info.computer.is_empty()) { add(&session.info.cwd, f64::MAX) }
    for (path, _) in trusted.clone() { let at = last_used(&configs, &path); add(&path, at) }
    found.retain(|(path, _)| Path::new(path).is_dir());
    // The newest first; the same time, by name, so the list does not jump about.
    found.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    found.into_iter().take(most).map(|(path, at)| {
        let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
        let config = trusted.iter().find(|(t, _)| *t == path).map(|(_, c)| c.clone()).unwrap_or_default();
        (Project { path, name, config }, at)
    }).collect()
}

/// The folder the phone asked for, when it is one it was offered and it is still there.
/// Err says, in words for the phone, why not.
pub fn pick<'a>(offered: &'a [Project], wanted: &str) -> Result<&'a Project, String> {
    let Some(project) = offered.iter().find(|p| p.path == wanted) else {
        return Err("That folder is not one of the Mac's recent project folders. Open the list again.".into());
    };
    if !Path::new(&project.path).is_dir() { return Err(format!("The folder {} no longer exists on the Mac.", project.name)) }
    Ok(project)
}

/// Set in the checks: no terminal is opened. What would have been opened is written to the
/// file it names instead (the folder, a tab, the first message), and the start counts as done.
pub const PRETEND_OPEN: &str = "DROID_PRETEND_OPEN";

/// What is typed into the new tab: into the folder, and Claude Code.
pub fn shell_line(project: &Project) -> String { shell_line_with(project, "claude", &[]) }

/// What Claude Code puts in the environment of the programs it runs, naming its own session.
/// A Claude Code that finds them takes itself for a part of that session: it keeps no record
/// of its own conversation (so a phone sees none of it) and may call itself the Claude app.
/// They reach a new tab when iTerm2, or Droid Ears that started it, was itself started from
/// inside a Claude Code session; a session started from a phone must be a session of its own.
pub const INHERITED: [&str; 14] = [
    "CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_HOST_SESSION_ID", "CLAUDE_CODE_MESSAGING_SOCKET", "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED", "CLAUDE_CODE_EAGER_FLUSH", "CLAUDE_CODE_EXECPATH", "CLAUDE_PID",
    "CLAUDE_AGENT_SDK_VERSION", "CLAUDE_CODE_SDK_HAS_HOST_AUTH_REFRESH",
];

/// The beginnings of the names a Claude Code session, or the terminal it runs in, puts in
/// the environment of the programs it runs: CLAUDECODE, CLAUDE_CODE_*, CLAUDE_AGENT_SDK_*,
/// CLAUDE_PID, CLAUDE_CONFIG_DIR and the rest of Claude's own; iTerm2's and other terminals'.
/// A program started from inside a session (Droid Ears restarted during development, an
/// iTerm2 that Droid Ears then starts) gets all of them, and hands them on to everything it
/// starts: every tab opened by hand in that iTerm2 then took itself for a part of that
/// session. `bin/lib.sh` keeps the same list (SESSION_PREFIXES, SESSION_NAMES) for the
/// scripts; a test holds the two together.
pub const SESSION_PREFIXES: [&str; 4] = ["CLAUDE", "ITERM_", "TERM_PROGRAM", "LC_TERMINAL"];

/// The other names a Claude Code session sets for the programs it runs (seen on this Mac in
/// the environment of a Droid Ears restarted from a session), and a terminal's.
pub const SESSION_NAMES: [&str; 19] = [
    "AI_AGENT", "ANTHROPIC_BASE_URL", "API_TIMEOUT_MS", "BUN_CONFIG_CONNECT_ATTEMPT_DELAY_MS", "BUN_ENABLE_CRASH_REPORTING",
    "COREPACK_ENABLE_AUTO_PIN", "DISABLE_AUTOUPDATER", "DISABLE_MICROCOMPACT", "GIT_EDITOR", "MCP_CONNECTION_NONBLOCKING",
    "MCP_SERVER_CONNECTION_BATCH_SIZE", "MallocNanoZone", "NODE_USE_SYSTEM_CA", "NoDefaultCurrentDirectoryInExePath",
    "PYTHONDONTWRITEBYTECODE", "USE_LOCAL_OAUTH", "USE_STAGING_OAUTH", "TERM_SESSION_ID", "COLORTERM",
];

/// Whether `name` is one a Claude Code session or its terminal set (`SESSION_PREFIXES`,
/// `SESSION_NAMES`): not for a program that is not part of that session.
pub fn from_a_session(name: &str) -> bool {
    SESSION_PREFIXES.iter().any(|p| name.starts_with(p)) || SESSION_NAMES.contains(&name)
}

/// Those of this program's environment that came from a Claude Code session, sorted.
pub fn session_variables() -> Vec<String> {
    let mut names: Vec<String> = std::env::vars_os().filter_map(|(k, _)| k.into_string().ok()).filter(|k| from_a_session(k)).collect();
    names.sort();
    names
}

/// Leave the names of a Claude Code session out of what `command` starts: an app it starts
/// (osascript talking to an iTerm2 that is not running starts it) takes them over.
pub fn without_session(command: &mut std::process::Command) -> &mut std::process::Command {
    for name in session_variables() { command.env_remove(name); }
    command
}

/// Take the names of a Claude Code session out of this program's own environment, so that
/// nothing it starts (iTerm2 above all) gets them. Answers the names taken out. Only at the
/// very start of a program, before it has other threads: changing the environment is not
/// safe while another thread reads it.
pub fn scrub_own_environment() -> Vec<String> {
    let names = session_variables();
    for name in &names { std::env::remove_var(name); }
    names
}

/// The line with the Claude program named in full when it is known: a new tab's shell may
/// not have it on its PATH yet (nvm and the like set that up as the shell starts).
/// `inherited`: those of `INHERITED` the tab's shell has, left out for Claude (`env -u`,
/// which every shell runs alike). A folder trusted in a profile other than the default is
/// started with that profile (`env CLAUDE_CONFIG_DIR=...`), or Claude would ask whether to
/// trust it.
pub fn shell_line_with(project: &Project, program: &str, inherited: &[String]) -> String {
    shell_line_titled(project, program, inherited, "")
}

/// The line, with the session named `title` (Claude Code's `--name`) when there is one. The
/// title is typed inside single quotes too: what could not be is left out of it first
/// (`typable_title`).
pub fn shell_line_titled(project: &Project, program: &str, inherited: &[String], title: &str) -> String {
    let program = if program == "claude" || !typable(program) { "claude".to_string() } else { format!("'{program}'") };
    let unset: String = inherited.iter().filter(|name| INHERITED.contains(&name.as_str())).map(|name| format!("-u {name} ")).collect();
    let config = if project.config.is_empty() || !typable(&project.config) { String::new() } else { format!("CLAUDE_CONFIG_DIR='{}' ", project.config) };
    let title = typable_title(title);
    let named = if title.is_empty() { String::new() } else { format!(" --name '{title}'") };
    if unset.is_empty() && config.is_empty() { format!("cd '{}' && {program}{named}", project.path) } else { format!("cd '{}' && env {unset}{config}{program}{named}", project.path) }
}

/// The most characters of a title given to a new session.
pub const MOST_TITLE: usize = 80;

/// A title as it can be typed inside single quotes: without quotes, backslashes and control
/// characters, its spaces squeezed, at most `MOST_TITLE` characters.
pub fn typable_title(title: &str) -> String {
    let kept: String = title.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| *c != '\'' && *c != '\\').collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MOST_TITLE).collect::<String>().trim().to_string()
}

/// Which of `INHERITED` a new tab's shell would have: those iTerm2 itself runs with (its
/// tabs get its environment), and this program's own (an iTerm2 this program starts
/// gets them too, should leaving them out of osascript's not be enough).
pub fn inherited_by_tabs() -> Vec<String> {
    let mut found: Vec<String> = INHERITED.iter().filter(|name| std::env::var_os(name).is_some()).map(|n| n.to_string()).collect();
    let pids = std::process::Command::new("/usr/bin/pgrep").args(["-x", "iTerm2"]).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().map(String::from).collect::<Vec<_>>()).unwrap_or_default();
    for pid in pids {
        let environment = std::process::Command::new("/bin/ps").args(["eww", "-o", "command=", "-p", &pid]).output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        for name in INHERITED {
            if environment.contains(&format!(" {name}=")) && !found.iter().any(|f| f == name) { found.push(name.to_string()) }
        }
    }
    found
}

/// Run `command` to its end, but for `limit` at most: what it wrote, or None when it could
/// not start or took longer. One that takes longer is stopped, with whatever it started (it
/// runs in a process group of its own); output still held open by something it left behind
/// is not waited for.
pub fn output_within(mut command: std::process::Command, limit: Duration) -> Option<std::process::Output> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0).spawn().ok()?;
    let read = |pipe: Option<Box<dyn std::io::Read + Send>>| {
        let (sender, taken) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = vec![];
            if let Some(mut p) = pipe { let _ = p.read_to_end(&mut bytes); }
            let _ = sender.send(bytes);
        });
        taken
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>));
    let err = read(child.stderr.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>));
    let began = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if began.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                // The whole group: a login shell's own children too.
                unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL); }
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let take = |taken: std::sync::mpsc::Receiver<Vec<u8>>| taken.recv_timeout(Duration::from_millis(500)).unwrap_or_default();
    Some(std::process::Output { status, stdout: take(out), stderr: take(err) })
}

/// How long the login shell may take to say where `claude` is: a shell that waits for
/// something (a prompt, a slow plugin manager) must not hold a start up.
pub const SHELL_WAIT: Duration = Duration::from_secs(5);
/// How long iTerm2 may take to open a tab: past this, it is waiting for something nobody
/// at the Mac answers (macOS asking whether Droid Ears may control it, mostly).
pub const ITERM_WAIT: Duration = Duration::from_secs(15);

/// Where `claude` is as this login shell finds it, with its nvm and PATH set up; None when
/// it does not say within `limit`, or names no program.
pub fn found_by_shell(shell: &str, limit: Duration) -> Option<String> {
    let mut command = std::process::Command::new(shell);
    command.args(["-lic", "command -v claude"]);
    let out = output_within(command, limit)?;
    String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| l.starts_with('/')).last().map(String::from)
        .filter(|p| Path::new(p).is_file())
}

/// Where the `claude` program is: the one chosen in the settings, else what the user's
/// login shell finds (with its nvm and PATH set up), else just "claude".
pub fn claude_program() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let data = crate::settings::data_home(Path::new(&home), std::env::var("DROID_HOME").ok().as_deref());
    let chosen = crate::settings::Settings::new(data.join("config")).get("claude_program").unwrap_or_default();
    if !chosen.is_empty() && Path::new(&chosen).is_file() { return chosen }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    found_by_shell(&shell, SHELL_WAIT).unwrap_or_else(|| "claude".into())
}

/// Whether this profile (its config folder; "" for the default, `~/.claude`) has this
/// plugin switched on: its hooks say when a new session is ready. None when its settings
/// cannot be read.
pub fn relay_plugin_on(home: &Path, config: &str) -> Option<bool> {
    let dir = if config.is_empty() { home.join(".claude") } else { PathBuf::from(config) };
    let text = std::fs::read_to_string(dir.join("settings.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(value["enabledPlugins"].as_object().is_some_and(|all| all.iter().any(|(id, on)| id.starts_with("claude-relay@") && on.as_bool() == Some(true))))
}

/// Whether what a terminal shows is Claude Code asking whether to trust the folder: a
/// question nobody at the Mac answers when the session was started from a phone. Read
/// without the line breaks and spaces, as a narrow tab may break a line anywhere.
pub fn asks_for_trust(screen: &str) -> bool {
    let squeezed: String = screen.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
    ["Do you trust the files in this folder?", "Is this a project you created or one you trust?", "Yes, I trust this folder", "Yes, proceed"]
        .iter().any(|words| { let words: String = words.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect(); squeezed.contains(&words) })
        && squeezed.contains("trust")
}

/// A terminal device as iTerm2 names it: "/dev/ttys007", and nothing else.
fn proper_tty(tty: &str) -> bool {
    tty.strip_prefix("/dev/ttys").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// The AppleScript that says what the iTerm2 tab on this terminal device shows; "" when
/// there is none. Only read: nothing is typed or changed.
pub fn tab_text_script(tty: &str) -> String {
    [
        "tell application id \"com.googlecode.iterm2\"",
        "  repeat with w in windows",
        "    repeat with t in tabs of w",
        "      repeat with s in sessions of t",
        &format!("        if tty of s is {} then return contents of s", quoted(tty)),
        "      end repeat",
        "    end repeat",
        "  end repeat",
        "end tell",
        "return \"\"",
    ].join("\n")
}

/// What the iTerm2 tab on this terminal device shows now (a few seconds at most); None
/// when it cannot be read.
pub fn tab_text(tty: &str) -> Option<String> {
    if !proper_tty(tty) { return None }
    let mut osascript = std::process::Command::new("/usr/bin/osascript");
    without_session(&mut osascript).args(["-e", &tab_text_script(tty)]);
    let out = output_within(osascript, Duration::from_secs(5))?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Whether Claude Code runs on this terminal device.
pub fn claude_on_tty(tty: &str) -> bool {
    if !proper_tty(tty) { return false }
    let device = tty.trim_start_matches("/dev/");
    let mut ps = std::process::Command::new("/bin/ps");
    ps.args(["-t", device, "-o", "args="]);
    output_within(ps, Duration::from_secs(5))
        .is_some_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| crate::relay::is_claude(l.trim())))
}

fn quoted(text: &str) -> String { format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")) }

/// The AppleScript that opens a new iTerm2 tab (a window when there is none), types `line`
/// there, and says the tab's terminal device ("/dev/ttys007"): how the session is found
/// once Claude runs in it.
pub fn iterm_script(line: &str) -> String {
    [
        "tell application id \"com.googlecode.iterm2\"",
        "  if (count of windows) is 0 then",
        "    set w to (create window with default profile)",
        "    set t to current tab of w",
        "  else",
        "    set w to current window",
        "    if w is missing value then set w to window 1",
        "    tell w to set t to (create tab with default profile)",
        "  end if",
        "  set s to current session of t",
        // The tab's shell takes a moment to start; typed earlier, the line can get lost.
        "  delay 0.6",
        &format!("  tell s to write text {}", quoted(line)),
        "  return tty of s",
        "end tell",
    ].join("\n")
}

/// Whether iTerm2 is on this Mac. Asked of Spotlight by its bundle id, and where apps
/// usually are: asking iTerm2 itself would put up a "where is it?" dialog when it is not.
pub fn iterm_installed() -> bool {
    let user = std::env::var("HOME").unwrap_or_default();
    if Path::new("/Applications/iTerm.app").is_dir() || Path::new(&user).join("Applications/iTerm.app").is_dir() { return true }
    std::process::Command::new("/usr/bin/mdfind").arg("kMDItemCFBundleIdentifier == 'com.googlecode.iterm2'").output()
        .is_ok_and(|o| !String::from_utf8_lossy(&o.stdout).trim().is_empty())
}

/// Open a new iTerm2 tab with Claude Code in the folder. Answers the tab's terminal device.
/// Not for the main thread.
pub fn open_in_iterm(project: &Project) -> Result<String, String> { open_in_iterm_titled(project, "") }

/// The same, with the session named `title` (none when empty).
pub fn open_in_iterm_titled(project: &Project, title: &str) -> Result<String, String> {
    if !iterm_installed() { return Err("iTerm2 is not installed on the Mac. A new session can only be started in iTerm2.".into()) }
    if !typable(&project.path) { return Err("That folder's name cannot be typed safely into a terminal.".into()) }
    let line = shell_line_titled(project, &claude_program(), &inherited_by_tabs(), title);
    ask_iterm("/usr/bin/osascript", &iterm_script(&line), ITERM_WAIT)
}

/// Run the script with `osascript` (a program of that kind), `limit` at most. Answers the
/// terminal device it says.
pub fn ask_iterm(osascript: &str, script: &str, limit: Duration) -> Result<String, String> {
    // An iTerm2 that osascript starts would take these from it, and give them to every tab.
    let mut command = std::process::Command::new(osascript);
    for name in INHERITED { command.env_remove(name); }
    without_session(&mut command).args(["-e", script]);
    let Some(out) = output_within(command, limit) else {
        eprintln!("new session: iTerm2 did not answer within {} s", limit.as_secs());
        return Err("iTerm2 did not answer; allow Droid Ears in System Settings › Privacy & Security › Automation.".into());
    };
    let tty = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || !proper_tty(&tty) {
        // What osascript said goes to the log: "not allowed" and a script iTerm2 does not
        // understand both end here, and only its words tell them apart.
        eprintln!("new session: iTerm2 did not open a tab: {}", String::from_utf8_lossy(&out.stderr).trim());
        return Err("iTerm2 did not open a tab: it refused, or Droid Ears may not control it (System Settings › Privacy & Security › Automation).".into());
    }
    Ok(tty)
}

// ---- waiting for the new session, and its first message ----

/// How long a new session must sit idle at its prompt before it counts as ready: it is said
/// to be idle as it starts (by the hook of its start, or by Claude Code), a moment before
/// its prompt takes keys; typed earlier, the first message would land in its start-up.
pub const SETTLED: Duration = Duration::from_millis(2500);
/// How long a new tab may show no sign of a session before what it shows is read: Claude
/// asking whether to trust the folder there is then said at once, not after a minute.
pub const LOOK_AT_THE_TAB_AFTER: Duration = Duration::from_secs(8);
/// How long Claude has to be ready in a new tab.
pub const READY_WITHIN: Duration = Duration::from_secs(60);

/// Waiting for the session in a new tab to be ready: Claude Code runs on the tab's terminal
/// device, in iTerm2, and has been idle there, the same session all along, for `SETTLED`.
/// A brand-new session is found by the hooks' mark until Claude Code keeps a record of it
/// (`crate::sessions`).
#[derive(Default)]
pub struct Readiness { idle_since: Option<(String, Instant)> }

impl Readiness {
    /// Look at the sessions running now. Answers the session's id once it is ready.
    pub fn look(&mut self, sessions: &[Session], tty: &str, now: Instant) -> Option<String> {
        let found = sessions.iter().find(|s| s.tty == tty && s.place == "iterm");
        match (found, &self.idle_since) {
            (Some(s), Some((id, since))) if s.status == "idle" && s.id == *id => {
                if now.duration_since(*since) >= SETTLED { return Some(id.clone()) }
            }
            (Some(s), _) if s.status == "idle" => self.idle_since = Some((s.id.clone(), now)),
            _ => self.idle_since = None,
        }
        None
    }
}

/// What is said when Claude, in a new tab, asks whether to trust the folder.
pub fn trust_problem(project: &Project) -> String {
    format!("Claude is asking whether to trust {} in the new iTerm2 tab on the Mac. Answer it there once; next time it starts directly.", project.name)
}

/// A new tab, as the wait for its session sees it: the sessions running now, whether the
/// tab shows Claude's trust question, the time, a pause. The real one is `ItermTab`; the
/// checks hand in one of their own.
pub trait Tab {
    fn sessions(&mut self) -> Vec<Session>;
    fn asks_for_trust(&mut self) -> bool;
    fn now(&self) -> Instant;
    fn pause(&mut self, length: Duration);
    /// Said after "Claude was not ready there within a minute": what may be the cause.
    fn not_ready_note(&self) -> String { String::new() }
}

/// Wait until the session in the tab on `tty` is ready (a minute at most), then hand it the
/// first message, when there is one, with `deliver` (the sessions of now, its id). Answers
/// the new session's id, or why it failed. Each step goes to the log.
pub fn wait_and_hand(project: &Project, tty: &str, tab: &mut dyn Tab, first: &str,
                     deliver: &mut dyn FnMut(&[Session], &str) -> Result<(), String>) -> Result<String, String> {
    let began = tab.now();
    let mut ready = Readiness::default();
    let mut looked: Option<Instant> = None;
    loop {
        let sessions = tab.sessions();
        let now = tab.now();
        if let Some(id) = ready.look(&sessions, tty, now) {
            eprintln!("NEW SESSION: ready: session {id} on {tty}");
            if first.trim().is_empty() { return Ok(id) }
            deliver(&sessions, &id).map_err(|why| format!("Claude started in {}, but the first message did not go: {why}", project.name))?;
            eprintln!("NEW SESSION: first message sent to {id}");
            return Ok(id);
        }
        // No session seen on the tab yet, while Claude runs there: it may be asking whether
        // to trust the folder, which nobody at the Mac answers. Its screen is read (only
        // read), every few seconds.
        let seen = sessions.iter().any(|s| s.tty == tty && s.status == "idle");
        if !seen && now.duration_since(began) >= LOOK_AT_THE_TAB_AFTER && looked.is_none_or(|at| now.duration_since(at) >= Duration::from_secs(4)) {
            looked = Some(now);
            if tab.asks_for_trust() {
                eprintln!("NEW SESSION: Claude asks to trust {} on {tty}", project.path);
                return Err(trust_problem(project));
            }
        }
        if now.duration_since(began) > READY_WITHIN {
            return Err(format!("iTerm2 opened a tab in {}, but Claude was not ready there within a minute. Look at that tab on the Mac: Claude may be asking something there.{}",
                               project.name, tab.not_ready_note()));
        }
        tab.pause(Duration::from_millis(500));
    }
}

/// A real iTerm2 tab on this Mac.
struct ItermTab<'a> { tty: String, user: PathBuf, asks_dir: PathBuf, project: &'a Project }

impl Tab for ItermTab<'_> {
    fn sessions(&mut self) -> Vec<Session> { crate::sessions::local(&self.user, &self.asks_dir, crate::sessions::ps_procs) }
    fn asks_for_trust(&mut self) -> bool { claude_on_tty(&self.tty) && tab_text(&self.tty).is_some_and(|text| asks_for_trust(&text)) }
    fn now(&self) -> Instant { Instant::now() }
    fn pause(&mut self, length: Duration) { std::thread::sleep(length) }
    fn not_ready_note(&self) -> String {
        if relay_plugin_on(&self.user, &self.project.config) != Some(false) { return String::new() }
        let profile = self.project.profile();
        if profile.is_empty() {
            " The claude-relay plugin is not on in Claude Code, so the Mac may not see Claude there: connect it in Droid Ears' Settings.".to_string()
        } else {
            format!(" Claude runs there with the {profile} profile, which does not have the claude-relay plugin on, so the Mac may not see it: connect it in Droid Ears' Settings.")
        }
    }
}

/// Start Claude in a new iTerm2 tab in the folder (named `title`, when there is one), wait
/// until it is ready (a minute at most), and give it the first message with `deliver`.
/// Answers the new session's id, or why it failed. `data`: the app's data folder. Takes its
/// time: for a thread of its own. Each step goes to the log (ears.log).
///
/// In the checks (`PRETEND_OPEN`) no tab is opened: the folder, the first message and the
/// line that would have been typed, after tabs, are written to that file, and the start
/// counts as done (with no session id); with FILE.fail there, it fails with the words in it.
pub fn start_session(data: &Path, project: &Project, title: &str, first: &str,
                     mut deliver: impl FnMut(&[Session], &str) -> Result<(), String>) -> Result<String, String> {
    if let Ok(file) = std::env::var(PRETEND_OPEN) {
        if let Ok(why) = std::fs::read_to_string(format!("{file}.fail")) { return Err(why.trim().to_string()) }
        let line = format!("{}\t{}\t{}\n", project.path, crate::sessions::typed_text(first), shell_line_titled(project, "claude", &[], title));
        let mut kept = std::fs::read_to_string(&file).unwrap_or_default();
        kept.push_str(&line);
        std::fs::write(&file, kept).map_err(|e| format!("The pretend opening could not be written ({e})."))?;
        eprintln!("NEW SESSION: pretended to open a tab in {}", project.path);
        return Ok(String::new());
    }
    let tty = open_in_iterm_titled(project, title)?;
    let profile = project.profile();
    eprintln!("NEW SESSION: opened tab {tty} in {}{}", project.path, if profile.is_empty() { String::new() } else { format!(" (profile {profile})") });
    let mut tab = ItermTab { tty: tty.clone(), user: PathBuf::from(std::env::var("HOME").unwrap_or_default()), asks_dir: data.join("asks"), project };
    wait_and_hand(project, &tty, &mut tab, first, &mut deliver)
}

// ---- starts asked for by other programs: the home session's `claude-relay start` ----
//
// Only Droid Ears may open an iTerm2 tab (macOS lets the app that was allowed control iTerm2,
// not every program), so `claude-relay start` asks the app through a socket in the data
// folder, readable by its owner only (`serve_starts`, `ask_to_start`). The app decides the
// folder again from its own list (`home_projects`): a folder that is not in it is refused,
// whatever the asking program sent. One start at a time.

/// The socket starts are asked for through, in the data folder.
pub fn start_socket(data: &Path) -> PathBuf { data.join("home-start.sock") }

/// The most folders the home session may start in: the same trusted folders a phone is
/// offered, in the same order, further down the list (it finds them by name, not by
/// scrolling).
pub const HOME_MOST: usize = 40;

/// How long `ask_to_start` waits for the app: iTerm2 opening the tab, then Claude getting ready.
pub const START_WAIT: Duration = Duration::from_secs(ITERM_WAIT.as_secs() + READY_WITHIN.as_secs() + 30);

/// What another program asks the app to start: the folder in full, a title for the session
/// (empty: none), and the first message for it (empty: none).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StartAsk {
    pub path: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub message: String,
}

/// What came of it: the new session's id (empty when it is not known, as in the checks) and
/// title, or why it did not start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StartAnswer {
    #[serde(default)]
    pub session: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub problem: String,
}

/// The folders the home session may start in, with when each was last worked in: not its
/// own folder, where it runs itself.
pub fn home_projects(user: &Path, data: &Path) -> Vec<(Project, f64)> {
    let running = crate::sessions::local(user, &data.join("asks"), crate::sessions::ps_procs);
    let own = crate::home::Home::read(&crate::settings::Settings::new(data.join("config")), data).folder;
    without_folder(recent_used(user, &running, HOME_MOST + 1), &own).into_iter().take(HOME_MOST).collect()
}

/// The list without the folder `own` (the home session's).
pub fn without_folder(list: Vec<(Project, f64)>, own: &Path) -> Vec<(Project, f64)> {
    list.into_iter().filter(|(p, _)| !crate::home::same_folder(Path::new(&p.path), own)).collect()
}

/// A name as it is compared: lower case, letters and digits only ("My_Shop" is "myshop").
fn squeezed(text: &str) -> String { text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

/// Whether the folder's name has every one of the words in it (as `squeezed`). No words:
/// every folder.
pub fn named_by(project: &Project, words: &[&str]) -> bool {
    let name = squeezed(&project.name);
    words.iter().map(|w| squeezed(w)).filter(|w| !w.is_empty()).all(|w| name.contains(&w))
}

/// Which folder of the list `wanted` names.
#[derive(Debug, PartialEq)]
pub enum Named<'a> { One(&'a Project), Several(Vec<&'a Project>), None }

/// The folder `wanted` names, from the list: a path, exactly (only one in the list); else a
/// folder of exactly that name (case and punctuation aside); else the folders whose names
/// have all its words in them. Several of the same exact name, or several that have the
/// words: `Several`, for the user to choose from.
pub fn named<'a>(offered: &'a [Project], wanted: &str) -> Named<'a> {
    let wanted = wanted.trim();
    let of = |found: Vec<&'a Project>| match found.len() { 0 => Named::None, 1 => Named::One(found[0]), _ => Named::Several(found) };
    if wanted.starts_with('/') {
        let path = wanted.trim_end_matches('/');
        return of(offered.iter().filter(|p| p.path == path).collect());
    }
    if squeezed(wanted).is_empty() { return Named::None }
    let exact: Vec<&Project> = offered.iter().filter(|p| squeezed(&p.name) == squeezed(wanted)).collect();
    if !exact.is_empty() { return of(exact) }
    let words: Vec<&str> = wanted.split_whitespace().collect();
    of(offered.iter().filter(|p| named_by(p, &words)).collect())
}

/// Said of a folder that is not in the list.
pub const NOT_OFFERED: &str = "That folder is not one of the trusted project folders a session may be started in here (claude-relay projects lists them).";

/// Decide and run one start asked for: only a folder of `offered`, still there; only while
/// no other is `under_way`. `start` opens it (the folder, the title, the first message) and
/// answers the new session's id. Whatever happens, a panic included, the start is no longer
/// under way afterwards.
pub fn answer_ask(ask: &StartAsk, offered: &[Project], under_way: &std::sync::atomic::AtomicBool,
                  start: impl FnOnce(&Project, &str, &str) -> Result<String, String>) -> StartAnswer {
    use std::sync::atomic::Ordering;
    let not = |problem: String| StartAnswer { problem, ..Default::default() };
    let Some(project) = offered.iter().find(|p| p.path == ask.path.trim_end_matches('/')) else { return not(NOT_OFFERED.into()) };
    if let Err(problem) = pick(offered, &project.path) { return not(problem) }
    if under_way.swap(true, Ordering::SeqCst) { return not("A session is being started already. Wait for it to be ready, then ask again.".into()) }
    let title = typable_title(&ask.title);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| start(project, &title, &ask.message)))
        .unwrap_or_else(|_| Err("Something went wrong on the Mac while Claude was starting. Look at iTerm2 on the Mac, then try again.".into()));
    under_way.store(false, Ordering::SeqCst);
    let shown = if title.is_empty() { project.name.clone() } else { title };
    match outcome {
        Ok(session) => StartAnswer { session, title: shown, problem: String::new() },
        Err(problem) => StartAnswer { title: shown, problem, ..Default::default() },
    }
}

/// Listen on the socket in `data` for starts other programs ask for (once per data folder;
/// asking again changes nothing). For the app that may open iTerm2 tabs; `user`: the home
/// folder, whose trusted folders are the ones offered. Only this user can reach it.
pub fn serve_starts(data: &Path, user: &Path) {
    static UNDER_WAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let (folder, user) = (data.to_path_buf(), user.to_path_buf());
    serve_starts_with(data, move |ask| {
        eprintln!("NEW SESSION: asked for {} by another program", ask.path);
        let offered: Vec<Project> = home_projects(&user, &folder).into_iter().map(|(p, _)| p).collect();
        let asks_dir = folder.join("asks");
        let answer = answer_ask(&ask, &offered, &UNDER_WAY, |project, title, message| {
            start_session(&folder, project, title, message, |sessions, id| crate::sessions::send(sessions, &asks_dir, id, message))
        });
        if answer.problem.is_empty() { eprintln!("NEW SESSION: done ({})", answer.session) } else { eprintln!("NEW SESSION: failed: {}", answer.problem) }
        answer
    });
}

/// The socket's side of `serve_starts`: each ask, read from a connection of its own, is
/// answered with what `answer` says.
pub fn serve_starts_with(data: &Path, answer: impl Fn(StartAsk) -> StartAnswer + Send + Sync + 'static) {
    static SERVING: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    {
        let mut serving = SERVING.lock().unwrap_or_else(|e| e.into_inner());
        if serving.iter().any(|d| d == data) { return }
        serving.push(data.to_path_buf());
    }
    let path = start_socket(data);
    let _ = std::fs::remove_file(&path);
    let listener = match std::os::unix::net::UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => { eprintln!("NEW SESSION: other programs cannot ask for starts: {} ({e})", path.display()); return }
    };
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)); }
    let answer = std::sync::Arc::new(answer);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let answer = answer.clone();
            let _ = std::thread::Builder::new().name("home-start".into()).spawn(move || {
                use std::io::{BufRead, Write};
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut line = String::new();
                if std::io::BufReader::new(&stream).read_line(&mut line).is_err() { return }
                let said = match serde_json::from_str::<StartAsk>(&line) {
                    Ok(ask) => answer(ask),
                    Err(_) => StartAnswer { problem: "The start was not asked for properly. Update claude-relay.".into(), ..Default::default() },
                };
                let mut out = serde_json::to_string(&said).unwrap_or_default();
                out.push('\n');
                let _ = (&stream).write_all(out.as_bytes());
            });
        }
    });
}

/// Ask the app whose data folder is `data` to start a session (`serve_starts`), and wait
/// for what came of it (`START_WAIT` at most). Err: the app could not be asked, or did not say.
pub fn ask_to_start(data: &Path, ask: &StartAsk) -> Result<StartAnswer, String> {
    ask_to_start_within(data, ask, START_WAIT)
}

pub fn ask_to_start_within(data: &Path, ask: &StartAsk, limit: Duration) -> Result<StartAnswer, String> {
    use std::io::{BufRead, Write};
    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(start_socket(data)) else {
        return Err("Droid Ears is not running on this Mac (or is older than this command), and it is the one that opens the new iTerm2 tab.".into());
    };
    let _ = stream.set_read_timeout(Some(limit));
    let mut line = serde_json::to_string(ask).map_err(|e| e.to_string())?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|e| format!("Droid Ears could not be asked ({e})."))?;
    let mut answer = String::new();
    let _ = std::io::BufReader::new(stream).read_line(&mut answer);
    serde_json::from_str(&answer).map_err(|_| format!("Droid Ears did not say how the start went within {} s. Look at iTerm2 and `claude-relay sessions`.", limit.as_secs()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    /// A Claude Code session's names, and a terminal's, are told from the user's own; the
    /// scripts in bin/ keep the same list (lib.sh), and every name that was typed `env -u`
    /// into a tab is one of them.
    #[test]
    fn a_sessions_names_are_known_and_the_scripts_keep_the_same_list() {
        for name in ["CLAUDECODE", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_USER_EMAIL", "CLAUDE_PID",
                     "CLAUDE_EFFORT", "CLAUDE_AGENT_SDK_VERSION", "CLAUDE_CONFIG_DIR", "GIT_EDITOR", "AI_AGENT", "ANTHROPIC_BASE_URL",
                     "TERM_PROGRAM", "TERM_PROGRAM_VERSION", "ITERM_SESSION_ID", "LC_TERMINAL", "TERM_SESSION_ID"] {
            assert!(from_a_session(name), "{name}");
        }
        for name in ["HOME", "PATH", "USER", "LANG", "TMPDIR", "SSH_AUTH_SOCK", "SHELL", "TERM", "DROID_HOME", "DROID_PORT", "XPC_SERVICE_NAME"] {
            assert!(!from_a_session(name), "{name}");
        }
        for name in INHERITED { assert!(from_a_session(name), "{name}") }
        let lib = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bin/lib.sh")).unwrap();
        let line = |key: &str| lib.lines().find_map(|l| l.strip_prefix(&format!("{key}=\"")).and_then(|r| r.strip_suffix('"')).map(String::from));
        assert_eq!(line("SESSION_PREFIXES").as_deref(), Some(SESSION_PREFIXES.join(" ").as_str()), "bin/lib.sh SESSION_PREFIXES");
        assert_eq!(line("SESSION_NAMES").as_deref(), Some(SESSION_NAMES.join(" ").as_str()), "bin/lib.sh SESSION_NAMES");
    }

    /// osascript is started without a session's names: an iTerm2 it starts takes them over.
    #[test]
    fn osascript_gets_no_session_names() {
        let mut command = std::process::Command::new("/usr/bin/true");
        command.env("CLAUDE_CODE_CHILD_SESSION_TEST_ONLY", "1");
        without_session(&mut command);
        // Only names this process has are taken out; what the command was given stays.
        assert!(command.get_envs().any(|(k, _)| k == "CLAUDE_CODE_CHILD_SESSION_TEST_ONLY"));
        for name in session_variables() {
            assert!(command.get_envs().any(|(k, v)| k == name.as_str() && v.is_none()), "{name} is left out");
        }
    }

    fn home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("relay-starting-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn worked_in(config: &Path, path: &Path, ago: u64) {
        let slug: String = path.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let dir = config.join("projects").join(slug);
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join("one.jsonl")).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(ago)).unwrap();
    }

    #[test]
    fn the_recent_folders_are_the_existing_ones_newest_first() {
        let home = home("recent");
        let p = |name: &str| home.join(name);
        for name in ["old", "new", "profile", "running", "quote'd", "untrusted", "asked", "running-untrusted"] { std::fs::create_dir_all(p(name)).unwrap() }
        let trust = |paths: &[PathBuf], trusted: Option<bool>| paths.iter().map(|p| (p.to_string_lossy().into_owned(), match trusted {
            Some(yes) => serde_json::json!({ "hasTrustDialogAccepted": yes }),
            None => serde_json::json!({}),
        })).collect::<serde_json::Map<_, _>>();
        let projects = |paths: &[PathBuf]| serde_json::json!({ "projects": trust(paths, Some(true)) }).to_string();
        // Trusted, and not: never answered (no key), or answered no.
        let mut home_list = trust(&[p("old"), p("new"), p("gone"), p("quote'd"), p("running")], Some(true));
        home_list.extend(trust(&[p("untrusted"), p("running-untrusted")], None));
        home_list.extend(trust(&[p("asked")], Some(false)));
        std::fs::write(home.join(".claude.json"), serde_json::json!({ "projects": home_list }).to_string()).unwrap();
        // A profile keeps its own list.
        std::fs::create_dir_all(home.join(".claude-work")).unwrap();
        std::fs::write(home.join(".claude-work/.claude.json"), projects(&[p("profile"), p("new")])).unwrap();
        worked_in(&home.join(".claude"), &p("untrusted"), 10);
        worked_in(&home.join(".claude"), &p("asked"), 10);
        worked_in(&home.join(".claude"), &p("old"), 3000);
        worked_in(&home.join(".claude"), &p("new"), 100);
        worked_in(&home.join(".claude-work"), &p("profile"), 1000);
        let mut running = Session::default();
        running.info.cwd = p("running").to_string_lossy().into_owned();
        let mut not_trusted = Session::default();
        not_trusted.info.cwd = p("running-untrusted").to_string_lossy().into_owned();
        let mut elsewhere = Session::default();
        elsewhere.info.cwd = "/Users/you/on-another-mac".into();
        elsewhere.info.computer = "Studio".into();

        let list = recent(&home, &[running, not_trusted, elsewhere]);
        let names: Vec<&str> = list.iter().map(|f| f.name.as_str()).collect();
        // Running first, then by the newest record; gone, unsafe to type, not trusted by
        // Claude Code (it would ask first, with nobody there), and another computer's
        // folders are not offered.
        assert_eq!(names, ["running", "new", "profile", "old"]);
        assert_eq!(list[1].path, p("new").to_string_lossy());
        // Each with the profile that trusts it: "new" is trusted by the default one too.
        let configs: Vec<&str> = list.iter().map(|f| f.config.as_str()).collect();
        let work = home.join(".claude-work").to_string_lossy().into_owned();
        assert_eq!(configs, ["", "", work.as_str(), ""]);
        assert_eq!((list[2].profile(), list[1].profile()), ("work".to_string(), String::new()));

        // At most a dozen.
        let many: Vec<PathBuf> = (0..20).map(|n| p(&format!("many-{n:02}"))).collect();
        for dir in &many { std::fs::create_dir_all(dir).unwrap() }
        std::fs::write(home.join(".claude.json"), projects(&many)).unwrap();
        assert_eq!(recent(&home, &[]).len(), MOST);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_folder_is_started_with_the_profile_that_trusts_it() {
        let home = home("profiles");
        let p = |name: &str| home.join(name);
        for name in ["both", "personal-only", "tie", "everywhere"] { std::fs::create_dir_all(p(name)).unwrap() }
        let trusting = |file: PathBuf, names: &[&str]| {
            let all: serde_json::Map<_, _> = names.iter().map(|n| (p(n).to_string_lossy().into_owned(), serde_json::json!({ "hasTrustDialogAccepted": true }))).collect();
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, serde_json::json!({ "projects": all }).to_string()).unwrap();
        };
        trusting(home.join(".claude.json"), &["everywhere"]);
        trusting(home.join(".claude-personal/.claude.json"), &["both", "personal-only", "tie", "everywhere"]);
        trusting(home.join(".claude-work/.claude.json"), &["both", "tie", "everywhere"]);
        // "both" was last worked in with the work profile; "everywhere" too, but the default
        // profile trusts it, and Claude starts with that one unless told otherwise.
        worked_in(&home.join(".claude-personal"), &p("both"), 5000);
        worked_in(&home.join(".claude-work"), &p("both"), 50);
        worked_in(&home.join(".claude-work"), &p("everywhere"), 50);
        let list = recent(&home, &[]);
        let config_of = |name: &str| list.iter().find(|f| f.name == name).map(|f| f.profile()).unwrap();
        assert_eq!(config_of("everywhere"), "", "the default profile is preferred");
        assert_eq!(config_of("both"), "work", "of several, the one it was last used in");
        assert_eq!(config_of("personal-only"), "personal");
        assert_eq!(config_of("tie"), "personal", "with no record anywhere: the first by name");
        let personal = list.iter().find(|f| f.name == "personal-only").unwrap();
        assert_eq!(personal.config, home.join(".claude-personal").to_string_lossy());
        assert_eq!(shell_line(personal), format!("cd '{}' && env CLAUDE_CONFIG_DIR='{}' claude", personal.path, personal.config));
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn only_an_offered_folder_that_is_still_there_is_opened() {
        let home = home("pick");
        std::fs::create_dir_all(home.join("shop")).unwrap();
        std::fs::create_dir_all(home.join("gone")).unwrap();
        let offered = vec![
            Project { path: home.join("shop").to_string_lossy().into_owned(), name: "shop".into(), ..Default::default() },
            Project { path: home.join("gone").to_string_lossy().into_owned(), name: "gone".into(), ..Default::default() },
        ];
        assert_eq!(pick(&offered, &offered[0].path).unwrap().name, "shop");
        // Anything else the phone might send is refused, whatever it is.
        for wanted in ["/etc", "", "rm -rf ~", &format!("{}/../shop", offered[0].path), "shop"] {
            assert!(pick(&offered, wanted).unwrap_err().contains("not one of the Mac's recent project folders"), "{wanted}");
        }
        std::fs::remove_dir(home.join("gone")).unwrap();
        assert_eq!(pick(&offered, &offered[1].path).unwrap_err(), "The folder gone no longer exists on the Mac.");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn what_is_typed_is_made_here_and_quoted() {
        assert!(typable("/Users/me/work/my shop (2)"));
        for unsafe_path in ["relative/path", "/a/it's", "/a/back\\slash", "/a/new\nline", "/a/\u{1b}[0m"] { assert!(!typable(unsafe_path), "{unsafe_path:?}") }
        let project = Project { path: "/Users/me/work/my \"shop\"".into(), name: "my \"shop\"".into(), ..Default::default() };
        assert_eq!(shell_line(&project), "cd '/Users/me/work/my \"shop\"' && claude");
        let script = iterm_script(&shell_line(&project));
        assert!(script.contains(r#"tell s to write text "cd '/Users/me/work/my \"shop\"' && claude""#));
        assert!(script.contains("create tab with default profile"));
        assert!(script.contains("return tty of s"));
        // Started from inside a Claude Code session, iTerm2 hands that session's names to
        // its tabs: Claude there must not take them, or it keeps no conversation of its own.
        let inherited = ["CLAUDECODE".to_string(), "CLAUDE_CODE_SESSION_ID".into(), "PATH".into(), "CLAUDE_CONFIG_DIR".into()];
        assert_eq!(shell_line_with(&project, "/Users/me/.nvm/bin/claude", &inherited),
                   "cd '/Users/me/work/my \"shop\"' && env -u CLAUDECODE -u CLAUDE_CODE_SESSION_ID '/Users/me/.nvm/bin/claude'",
                   "only Claude Code's own names go; the user's settings stay");
        assert_eq!(shell_line_with(&project, "claude", &[]), shell_line(&project));
        // A profile's folder: Claude is started with that profile, through the same `env`.
        let mut profiled = Project { path: "/Users/you/asesorar".into(), name: "asesorar".into(), config: "/Users/you/.claude-personal".into() };
        assert_eq!(profiled.profile(), "personal");
        assert_eq!(shell_line_with(&profiled, "/Users/you/.local/bin/claude", &[]),
                   "cd '/Users/you/asesorar' && env CLAUDE_CONFIG_DIR='/Users/you/.claude-personal' '/Users/you/.local/bin/claude'");
        assert_eq!(shell_line_with(&profiled, "claude", &inherited),
                   "cd '/Users/you/asesorar' && env -u CLAUDECODE -u CLAUDE_CODE_SESSION_ID CLAUDE_CONFIG_DIR='/Users/you/.claude-personal' claude");
        // A profile folder that cannot be typed safely is never typed.
        profiled.config = "/Users/you/.claude-it's".into();
        assert_eq!(shell_line(&profiled), "cd '/Users/you/asesorar' && claude");
    }

    #[test]
    fn claudes_trust_question_is_recognised_on_the_screen() {
        let asked = "\n Accessing workspace:\n\n /Users/you/asesorar\n\n Quick safety check: Is this a project you created or one you trust? (Like your own code, a well-known open source project, or work from your team). If not, take a moment to review what's in this folder first.\n\n ❯ 1. Yes, I trust this folder\n   2. No, exit\n";
        assert!(asks_for_trust(asked));
        // The older wording, and a narrow tab that broke the line in the middle of a word.
        assert!(asks_for_trust("│ Do you trust the files in this folder?\n│ /Users/you/asesorar\n│ ❯ 1. Yes, proceed\n"));
        assert!(asks_for_trust("Do you trust the fi\nles in this folder?"));
        for not in ["", "Last login: Mon Dec 14 on ttys007\n% cd '/Users/you/shop' && claude\n", "✻ Welcome to Claude Code!\n> Try \"how does trust work\"\n"] {
            assert!(!asks_for_trust(not), "{not:?}");
        }
        let script = tab_text_script("/dev/ttys007");
        assert!(script.contains(r#"if tty of s is "/dev/ttys007" then return contents of s"#));
        assert!(!script.contains("write text") && !script.contains("create"), "only read");
        assert!(tab_text("/dev/ttys007; do shell script").is_none() && !claude_on_tty("ttys7"));
    }

    fn fake(name: &str, body: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let dir = home(name);
        let file = dir.join("program");
        std::fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        file.to_string_lossy().into_owned()
    }

    #[test]
    fn a_shell_or_an_iterm2_that_does_not_answer_is_given_up_on() {
        // A login shell that hangs (a prompt, a slow plugin manager): "claude" is used.
        let hanging = fake("shell-hangs", "sleep 30 & sleep 30");
        let began = Instant::now();
        assert_eq!(found_by_shell(&hanging, Duration::from_millis(400)), None);
        assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
        // One that answers: the program it names, when it is there.
        let answering = fake("shell-answers", "echo 'nvm: using node 22'; echo \"$0\"");
        assert_eq!(found_by_shell(&answering, Duration::from_secs(5)).as_deref(), Some(answering.as_str()));
        // An iTerm2 that never answers (macOS asking whether Droid Ears may control it).
        let silent = fake("osascript-hangs", "sleep 30");
        let began = Instant::now();
        let why = ask_iterm(&silent, "anything", Duration::from_millis(400)).unwrap_err();
        assert!(why.contains("iTerm2 did not answer") && why.contains("Automation"), "{why}");
        assert!(began.elapsed() < Duration::from_secs(3));
        let refusing = fake("osascript-refuses", "echo 'Not authorised to send Apple events to iTerm2. (-1743)' >&2; exit 1");
        assert!(ask_iterm(&refusing, "anything", Duration::from_secs(5)).unwrap_err().contains("did not open a tab"));
        let opening = fake("osascript-opens", "echo /dev/ttys007");
        assert_eq!(ask_iterm(&opening, "anything", Duration::from_secs(5)).unwrap(), "/dev/ttys007");
        for dir in ["shell-hangs", "shell-answers", "osascript-hangs", "osascript-refuses", "osascript-opens"] { let _ = std::fs::remove_dir_all(home(dir)); }
    }

    #[test]
    fn whether_a_profile_has_the_plugin_is_read_from_its_settings() {
        let home = home("plugin");
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        std::fs::create_dir_all(home.join(".claude-even")).unwrap();
        std::fs::write(home.join(".claude/settings.json"), r#"{"enabledPlugins":{"claude-relay@claude-relay":true}}"#).unwrap();
        std::fs::write(home.join(".claude-even/settings.json"), r#"{"enabledPlugins":{"claude-relay@claude-relay":false,"other@x":true}}"#).unwrap();
        assert_eq!(relay_plugin_on(&home, ""), Some(true));
        assert_eq!(relay_plugin_on(&home, &home.join(".claude-even").to_string_lossy()), Some(false));
        assert_eq!(relay_plugin_on(&home, &home.join(".claude-none").to_string_lossy()), None);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_home_session_lists_the_folders_with_when_each_was_used_and_finds_one_by_name() {
        let home = home("home-list");
        for name in ["shop", "shop-admin", "my_blog", "untrusted"] { std::fs::create_dir_all(home.join(name)).unwrap() }
        let path = |name: &str| home.join(name).to_string_lossy().into_owned();
        let trusted = serde_json::json!({ "projects": {
            path("shop"): { "hasTrustDialogAccepted": true }, path("shop-admin"): { "hasTrustDialogAccepted": true },
            path("my_blog"): { "hasTrustDialogAccepted": true }, path("untrusted"): {} } });
        std::fs::write(home.join(".claude.json"), trusted.to_string()).unwrap();
        worked_in(&home.join(".claude"), &home.join("shop-admin"), 60);
        worked_in(&home.join(".claude"), &home.join("shop"), 7200);
        let running = vec![Session { id: "s1".into(), info: crate::session::SessionInfo { cwd: path("my_blog"), ..Default::default() }, ..Default::default() }];
        let list = recent_used(&home, &running, HOME_MOST);
        let names: Vec<&str> = list.iter().map(|(p, _)| p.name.as_str()).collect();
        assert_eq!(names, ["my_blog", "shop-admin", "shop"], "running first, then the newest; never an untrusted folder");
        assert_eq!(list[0].1, f64::MAX, "running now");
        assert!(list[1].1 > list[2].1 && list[2].1 > 0.0);
        assert_eq!(recent_used(&home, &running, 2).len(), 2, "at most so many");
        let without = without_folder(recent_used(&home, &running, HOME_MOST), &home.join("my_blog"));
        assert_eq!(without.iter().map(|(p, _)| p.name.as_str()).collect::<Vec<_>>(), ["shop-admin", "shop"], "never the home session's own folder");
        assert_eq!(recent(&home, &running).iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), names, "the phone's list is the same");
        // Found by words of the name, case and punctuation aside.
        let projects: Vec<Project> = list.into_iter().map(|(p, _)| p).collect();
        let by = |words: &[&str]| projects.iter().filter(|p| named_by(p, words)).map(|p| p.name.as_str()).collect::<Vec<_>>();
        assert_eq!(by(&[]), ["my_blog", "shop-admin", "shop"]);
        assert_eq!(by(&["SHOP"]), ["shop-admin", "shop"]);
        assert_eq!(by(&["shop", "admin"]), ["shop-admin"]);
        assert_eq!(by(&["myblog"]), ["my_blog"]);
        assert!(by(&["nothing"]).is_empty());
        // Named: an exact name wins over one that only has the word in it; a path only exactly.
        assert_eq!(named(&projects, "shop"), Named::One(&projects[2]));
        assert_eq!(named(&projects, "Shop Admin"), Named::One(&projects[1]));
        assert_eq!(named(&projects, "admin"), Named::One(&projects[1]));
        assert_eq!(named(&projects, "blog"), Named::One(&projects[0]));
        assert_eq!(named(&projects, &format!("{}/", path("shop"))), Named::One(&projects[2]));
        assert_eq!(named(&projects, "sho"), Named::Several(vec![&projects[1], &projects[2]]), "several fit: the user chooses");
        for nothing in ["untrusted", "", "  ", "/etc", &path("untrusted"), "/w/../shop", "zzz"] {
            assert_eq!(named(&projects, nothing), Named::None, "{nothing:?}")
        }
        // Two folders of the same name in different places: both, for the user to choose.
        let twins = vec![Project { path: "/a/shop".into(), name: "shop".into(), ..Default::default() }, Project { path: "/b/shop".into(), name: "shop".into(), ..Default::default() }];
        assert_eq!(named(&twins, "shop"), Named::Several(vec![&twins[0], &twins[1]]));
        assert_eq!(named(&twins, "/b/shop"), Named::One(&twins[1]));
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_title_is_typed_safely_with_the_session() {
        let project = Project { path: "/Users/me/shop".into(), name: "shop".into(), ..Default::default() };
        assert_eq!(shell_line_titled(&project, "claude", &[], "Fix the login"), "cd '/Users/me/shop' && claude --name 'Fix the login'");
        assert_eq!(shell_line_titled(&project, "claude", &[], ""), shell_line(&project), "no title: as before");
        assert_eq!(typable_title("it's a \\ test\n\u{1b}[0m  now"), "its a test [0m now");
        assert_eq!(typable_title("'\\'"), "");
        assert_eq!(typable_title(&"x".repeat(200)).len(), MOST_TITLE);
        let profiled = Project { config: "/Users/me/.claude-work".into(), ..project };
        assert_eq!(shell_line_titled(&profiled, "claude", &["CLAUDECODE".into()], "a'b"),
                   "cd '/Users/me/shop' && env -u CLAUDECODE CLAUDE_CONFIG_DIR='/Users/me/.claude-work' claude --name 'ab'");
    }

    #[test]
    fn only_a_listed_folder_is_started_and_one_at_a_time() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let home = home("answer");
        std::fs::create_dir_all(home.join("shop")).unwrap();
        let shop = Project { path: home.join("shop").to_string_lossy().into_owned(), name: "shop".into(), ..Default::default() };
        let offered = vec![shop.clone(), Project { path: home.join("gone").to_string_lossy().into_owned(), name: "gone".into(), ..Default::default() }];
        let under_way = AtomicBool::new(false);
        let never = |_: &Project, _: &str, _: &str| -> Result<String, String> { panic!("must not start") };
        for path in ["/etc", "", "shop", &format!("{}/../shop", shop.path), &home.join("untrusted").to_string_lossy()] {
            let ask = StartAsk { path: path.to_string(), ..Default::default() };
            assert_eq!(answer_ask(&ask, &offered, &under_way, never).problem, NOT_OFFERED, "{path}");
        }
        let ask = |path: &str, title: &str| StartAsk { path: path.into(), title: title.into(), message: "the request".into() };
        assert_eq!(answer_ask(&ask(&offered[1].path, ""), &offered, &under_way, never).problem, "The folder gone no longer exists on the Mac.");
        // A listed folder: started, with the title made typable and the message as it came.
        let answer = answer_ask(&ask(&format!("{}/", shop.path), "Fix 'it'"), &offered, &under_way, |project, title, message| {
            assert_eq!((project, title, message), (&shop, "Fix it", "the request"));
            Ok("sess-new".into())
        });
        assert_eq!(answer, StartAnswer { session: "sess-new".into(), title: "Fix it".into(), problem: String::new() });
        assert_eq!(answer_ask(&ask(&shop.path, ""), &offered, &under_way, |_, _, _| Ok("s".into())).title, "shop", "no title: the folder's name");
        // While one is under way, another is refused; after one failed or panicked, the next may go.
        under_way.store(true, Ordering::SeqCst);
        assert!(answer_ask(&ask(&shop.path, ""), &offered, &under_way, never).problem.contains("being started already"));
        under_way.store(false, Ordering::SeqCst);
        assert_eq!(answer_ask(&ask(&shop.path, ""), &offered, &under_way, |_, _, _| Err("iTerm2 did not answer".into())).problem, "iTerm2 did not answer");
        assert!(answer_ask(&ask(&shop.path, ""), &offered, &under_way, |_, _, _| panic!("boom")).problem.contains("Something went wrong"));
        assert!(!under_way.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(home);
    }

    /// A pretend tab: the sessions it shows at each moment (by the time passed), a clock
    /// that moves only when it pauses, and whether it shows the trust question.
    struct FakeTab { at: Instant, began: Instant, shown: Box<dyn Fn(Duration) -> Vec<Session>>, trust: bool, looked: u32 }

    impl Tab for FakeTab {
        fn sessions(&mut self) -> Vec<Session> { (self.shown)(self.at - self.began) }
        fn asks_for_trust(&mut self) -> bool { self.looked += 1; self.trust }
        fn now(&self) -> Instant { self.at }
        fn pause(&mut self, length: Duration) { self.at += length }
        fn not_ready_note(&self) -> String { " (note)".into() }
    }

    fn fake_tab(trust: bool, shown: impl Fn(Duration) -> Vec<Session> + 'static) -> FakeTab {
        let now = Instant::now();
        FakeTab { at: now, began: now, shown: Box::new(shown), trust, looked: 0 }
    }

    fn on_tab(id: &str, status: &str) -> Session {
        Session { id: id.into(), status: status.into(), place: "iterm".into(), tty: "/dev/ttys004".into(), ..Default::default() }
    }

    #[test]
    fn the_request_goes_once_the_new_session_is_ready_and_only_then() {
        let project = Project { path: "/w/shop".into(), name: "shop".into(), ..Default::default() };
        // Nothing for 3 s, busy starting up until 5 s, then idle at its prompt.
        let shown = |t: Duration| if t < Duration::from_secs(3) { vec![] } else if t < Duration::from_secs(5) { vec![on_tab("new-1", "busy")] } else { vec![on_tab("new-1", "idle")] };
        let mut tab = fake_tab(false, shown);
        let mut handed: Vec<(String, Duration)> = vec![];
        let began = tab.began;
        let clock = std::rc::Rc::new(std::cell::Cell::new(began));
        let seen = clock.clone();
        let mut deliver = |sessions: &[Session], id: &str| -> Result<(), String> {
            assert!(sessions.iter().any(|s| s.id == id && s.status == "idle"), "handed only to an idle session");
            handed.push((id.to_string(), seen.get() - began));
            Ok(())
        };
        // The clock the deliverer reads follows the tab's.
        struct Following<'a> { tab: &'a mut FakeTab, clock: std::rc::Rc<std::cell::Cell<Instant>> }
        impl Tab for Following<'_> {
            fn sessions(&mut self) -> Vec<Session> { self.clock.set(self.tab.at); self.tab.sessions() }
            fn asks_for_trust(&mut self) -> bool { self.tab.asks_for_trust() }
            fn now(&self) -> Instant { self.tab.now() }
            fn pause(&mut self, length: Duration) { self.tab.pause(length) }
        }
        let id = wait_and_hand(&project, "/dev/ttys004", &mut Following { tab: &mut tab, clock }, "do X", &mut deliver).unwrap();
        assert_eq!(id, "new-1");
        assert_eq!(handed.len(), 1, "once");
        assert!(handed[0].1 >= Duration::from_secs(5) + SETTLED, "after it stayed idle: {:?}", handed[0].1);
        assert!(handed[0].1 < Duration::from_secs(9), "and not much later: {:?}", handed[0].1);
        assert_eq!(tab.looked, 0, "a tab with a session on it is not read for the trust question");
        // No first message: ready is all.
        let mut tab = fake_tab(false, |_| vec![on_tab("new-2", "idle")]);
        assert_eq!(wait_and_hand(&project, "/dev/ttys004", &mut tab, " ", &mut |_, _| panic!("nothing to hand")).unwrap(), "new-2");
        // The message could not go: said, with the folder.
        let mut tab = fake_tab(false, |_| vec![on_tab("new-3", "idle")]);
        assert_eq!(wait_and_hand(&project, "/dev/ttys004", &mut tab, "do X", &mut |_, _| Err("It is busy.".into())).unwrap_err(),
                   "Claude started in shop, but the first message did not go: It is busy.");
        // Another tab's session is not this one's.
        let mut tab = fake_tab(false, |_| vec![Session { tty: "/dev/ttys009".into(), ..on_tab("other", "idle") }]);
        let err = wait_and_hand(&project, "/dev/ttys004", &mut tab, "do X", &mut |_, _| panic!("not to another tab")).unwrap_err();
        assert!(err.starts_with("iTerm2 opened a tab in shop, but Claude was not ready there within a minute") && err.ends_with(" (note)"), "{err}");
        assert!(tab.at - tab.began > READY_WITHIN && tab.at - tab.began < READY_WITHIN + Duration::from_secs(2));
        // Claude asking whether to trust the folder: said soon, not after a minute.
        let mut tab = fake_tab(true, |_| vec![]);
        assert_eq!(wait_and_hand(&project, "/dev/ttys004", &mut tab, "do X", &mut |_, _| panic!("no session")).unwrap_err(), trust_problem(&project));
        assert!(tab.at - tab.began >= LOOK_AT_THE_TAB_AFTER && tab.at - tab.began < LOOK_AT_THE_TAB_AFTER + Duration::from_secs(1));
    }

    #[test]
    fn another_program_asks_the_app_to_start_through_its_socket() {
        let data = home("socket");
        let asks = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let kept = asks.clone();
        serve_starts_with(&data, move |ask: StartAsk| {
            kept.lock().unwrap().push(ask.clone());
            if ask.path == "/w/shop" { StartAnswer { session: "sess-9".into(), title: ask.title, problem: String::new() } }
            else { StartAnswer { problem: NOT_OFFERED.into(), ..Default::default() } }
        });
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(start_socket(&data)).unwrap().permissions().mode() & 0o777, 0o600, "only its owner reaches it");
        let ask = StartAsk { path: "/w/shop".into(), title: "Tests".into(), message: "[Request from the home session]\nrun \"the\" tests\nnow".into() };
        assert_eq!(ask_to_start(&data, &ask).unwrap(), StartAnswer { session: "sess-9".into(), title: "Tests".into(), problem: String::new() });
        assert_eq!(asks.lock().unwrap()[0], ask, "the message arrives whole, its lines and quotes too");
        assert_eq!(ask_to_start(&data, &StartAsk { path: "/etc".into(), ..Default::default() }).unwrap().problem, NOT_OFFERED);
        // Something else on the socket is answered in words, not taken for a start.
        {
            use std::io::{BufRead, Write};
            let mut stream = std::os::unix::net::UnixStream::connect(start_socket(&data)).unwrap();
            stream.write_all(b"rm -rf /\n").unwrap();
            let mut line = String::new();
            std::io::BufReader::new(stream).read_line(&mut line).unwrap();
            assert!(line.contains("not asked for properly"), "{line}");
        }
        assert_eq!(asks.lock().unwrap().len(), 2);
        // No app listening: said, not waited for.
        let elsewhere = home("socket-none");
        assert!(ask_to_start(&elsewhere, &ask).unwrap_err().contains("Droid Ears is not running"));
        let _ = std::fs::remove_dir_all(data);
        let _ = std::fs::remove_dir_all(elsewhere);
    }
}

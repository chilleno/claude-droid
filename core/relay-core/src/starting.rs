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
    found.into_iter().take(MOST).map(|(path, _)| {
        let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
        let config = trusted.iter().find(|(t, _)| *t == path).map(|(_, c)| c.clone()).unwrap_or_default();
        Project { path, name, config }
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

/// The line with the Claude program named in full when it is known: a new tab's shell may
/// not have it on its PATH yet (nvm and the like set that up as the shell starts).
/// `inherited`: those of `INHERITED` the tab's shell has, left out for Claude (`env -u`,
/// which every shell runs alike). A folder trusted in a profile other than the default is
/// started with that profile (`env CLAUDE_CONFIG_DIR=...`), or Claude would ask whether to
/// trust it.
pub fn shell_line_with(project: &Project, program: &str, inherited: &[String]) -> String {
    let program = if program == "claude" || !typable(program) { "claude".to_string() } else { format!("'{program}'") };
    let unset: String = inherited.iter().filter(|name| INHERITED.contains(&name.as_str())).map(|name| format!("-u {name} ")).collect();
    let config = if project.config.is_empty() || !typable(&project.config) { String::new() } else { format!("CLAUDE_CONFIG_DIR='{}' ", project.config) };
    if unset.is_empty() && config.is_empty() { format!("cd '{}' && {program}", project.path) } else { format!("cd '{}' && env {unset}{config}{program}", project.path) }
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
    osascript.args(["-e", &tab_text_script(tty)]);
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
pub fn open_in_iterm(project: &Project) -> Result<String, String> {
    if !iterm_installed() { return Err("iTerm2 is not installed on the Mac. A new session can only be started in iTerm2.".into()) }
    if !typable(&project.path) { return Err("That folder's name cannot be typed safely into a terminal.".into()) }
    let line = shell_line_with(project, &claude_program(), &inherited_by_tabs());
    ask_iterm("/usr/bin/osascript", &iterm_script(&line), ITERM_WAIT)
}

/// Run the script with `osascript` (a program of that kind), `limit` at most. Answers the
/// terminal device it says.
pub fn ask_iterm(osascript: &str, script: &str, limit: Duration) -> Result<String, String> {
    // An iTerm2 that osascript starts would take these from it, and give them to every tab.
    let mut command = std::process::Command::new(osascript);
    for name in INHERITED { command.env_remove(name); }
    command.args(["-e", script]);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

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
}

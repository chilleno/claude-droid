//! The Claude Code sessions that run right now, for the app's Sessions window: which ones
//! there are, what was last said in each, and a message typed into one.
//!
//! Claude Code keeps a small record of every running session in its config folder
//! (`sessions/PID.json`: the session's id, folder, name and whether it is idle or busy); the
//! conversation itself is the session's record in `projects/`. Both are only read. A message
//! can be typed into a session only where an answer at the notch can be: an iTerm2 tab,
//! found by its terminal device. A session with this plugin's channel takes a message there
//! instead, with nothing typed — also on another computer, where that is the only way.
//! Everything else — another terminal, the Claude app — can be looked at, not written to.
//!
//! Claude Code does not always keep that record: a session started in a terminal may run
//! for a long while (at least until its first prompt) with no `sessions/PID.json` at all. So
//! this plugin's hooks keep a mark of their own for every session they hear start (`started/`
//! of the asks folder, by the Claude Code process: its id, folder, record and whether it is
//! idle or busy); a session Claude Code keeps no record of is found by that mark.
//!
//! Sessions of other computers arrive through Droid Link (`remote`), as reports kept in
//! `sessions-remote/` of the data folder; a report that is not renewed goes stale.

use crate::asks::Ask;
use crate::session::{model_name, profile_name, SessionInfo};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// One running session.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// Claude Code's own id of the session.
    pub id: String,
    #[serde(default)]
    pub pid: u32,
    #[serde(default)]
    pub info: SessionInfo,
    /// "idle", "busy", or whatever else Claude Code says.
    #[serde(default)]
    pub status: String,
    /// Where it runs: "iterm" (can be typed into), "terminal" (another terminal), "app"
    /// (the Claude app, or a program driving Claude Code).
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub tty: String,
    /// The session's record. Not sent to other computers.
    #[serde(default)]
    pub transcript: String,
    /// Seconds since 1970 of its last sign of life.
    #[serde(default)]
    pub updated: f64,
    /// It was started with this plugin's channel and the channel runs: a message can be
    /// handed to it there, with nothing typed.
    #[serde(default)]
    pub channel: bool,
    /// Its subagents that still run (as the hooks counted them). While any runs the session
    /// is busy, even when its own turn is over.
    #[serde(default)]
    pub agents: u32,
    /// Its Claude Code keeps no record of the conversation (it was started with another
    /// session's environment): nothing said in it can ever be read here.
    #[serde(default)]
    pub unrecorded: bool,
    /// Of another computer's session: that computer's Droid Link says a message from the
    /// paired Mac can be given to it there (through its channel, or typed into its iTerm2
    /// tab, as on that Mac itself). Droid Links before this was told leave it false.
    #[serde(default)]
    pub takes: bool,
}

/// One thing said in a session.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    /// Said by the user; otherwise by Claude.
    pub user: bool,
    pub text: String,
    /// When, as the record has it ("2026-12-03T10:15:00.000Z"); may be empty.
    #[serde(default)]
    pub at: String,
    /// The lenses that rewrote the user's words before they were sent ("English · Software
    /// engineer", `lenses::tag_of`); empty: none did (and always for Claude's).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lenses: String,
}

/// What `ps` knows of a process.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proc {
    /// "/dev/ttys003", or empty.
    pub tty: String,
    pub args: String,
    pub term_program: Option<String>,
    pub lc_terminal: Option<String>,
    /// Its environment says it is part of another Claude Code session
    /// (`CLAUDE_CODE_CHILD_SESSION`): such a Claude Code keeps no record of its conversation.
    pub child: bool,
}

/// Whether a Claude Code run with this value of `CLAUDE_CODE_CHILD_SESSION` takes itself for
/// a part of another session (and so keeps no record of its own).
pub fn child_session(value: Option<&str>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"))
}

fn variable(environment: &str, name: &str) -> Option<String> {
    let start = environment.find(&format!(" {name}="))? + name.len() + 2;
    Some(environment[start..].split(' ').next().unwrap_or("").to_string())
}

/// The processes with these pids, from `ps` (two calls for all of them). One that is gone
/// is not in the answer.
///
/// What `ps` said is kept for a few seconds (`PS_FRESH`) and shared by everyone in this
/// program that asks: the app lists the sessions for its windows, its home session and each
/// phone every few seconds, and each list would otherwise run `ps` twice. A process asked of
/// for the first time is always looked up at once.
pub fn ps_procs(pids: &[u32]) -> HashMap<u32, Proc> {
    static KNOWN: std::sync::OnceLock<std::sync::Mutex<ProcCache>> = std::sync::OnceLock::new();
    let mut known = KNOWN.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    // A process that ended since is not taken as running for the rest of `PS_FRESH`: a
    // session's mark that outlived it would otherwise stand for a session a few seconds more.
    known.forget_ended(|pid| unsafe { libc::kill(pid as i32, 0) == 0 || *libc::__error() == libc::EPERM });
    known.get(pids, std::time::Instant::now(), PS_FRESH, ps_lookup)
}

/// How long what `ps` said of a process is taken as still true.
pub const PS_FRESH: std::time::Duration = std::time::Duration::from_secs(5);

/// A process younger than this (seconds) may not run its own program yet (it was just forked,
/// and still shows its parent's arguments): what `ps` says of it is not kept.
pub const PS_SETTLED: f64 = 2.0;

/// What `ps` said of processes, and when: each pid is looked up again once it is older than
/// `fresh`. A process `ps` did not list is kept as gone for as long; one that started only a
/// moment ago (`PS_SETTLED`) is not kept at all.
#[derive(Default)]
pub struct ProcCache { known: HashMap<u32, (std::time::Instant, Option<Proc>)> }

impl ProcCache {
    /// Forget the processes known to run that no longer do (`runs` says whether one does).
    pub fn forget_ended(&mut self, runs: impl Fn(u32) -> bool) {
        self.known.retain(|pid, (_, process)| process.is_none() || runs(*pid));
    }

    /// The processes among `pids` that run, by `fetch` for those not known freshly: each with
    /// how long it has run, in seconds (`None` from it: `ps` could not be run, and nothing is
    /// learnt).
    pub fn get(&mut self, pids: &[u32], now: std::time::Instant, fresh: std::time::Duration,
               fetch: impl FnOnce(&[u32]) -> Option<HashMap<u32, (Proc, f64)>>) -> HashMap<u32, Proc> {
        self.known.retain(|_, (at, _)| now.saturating_duration_since(*at) < fresh);
        let mut stale: Vec<u32> = pids.iter().copied().filter(|pid| !self.known.contains_key(pid)).collect();
        stale.sort_unstable();
        stale.dedup();
        let mut young = HashMap::new();
        if !stale.is_empty() {
            let found = match fetch(&stale) { Some(found) => found, None => return HashMap::new() };
            for pid in &stale {
                match found.get(pid) {
                    Some((process, ran)) if *ran < PS_SETTLED => { young.insert(*pid, process.clone()); }
                    other => { self.known.insert(*pid, (now, other.map(|(process, _)| process.clone()))); }
                }
            }
        }
        pids.iter().filter_map(|pid| young.get(pid).cloned().or_else(|| self.known.get(pid).and_then(|(_, p)| p.clone())).map(|p| (*pid, p))).collect()
    }
}

/// `ps_procs`, asked of `ps` now; `None` when `ps` could not be run.
pub fn ps_procs_now(pids: &[u32]) -> Option<HashMap<u32, Proc>> {
    ps_lookup(pids).map(|found| found.into_iter().map(|(pid, (process, _))| (pid, process)).collect())
}

/// `ps`'s elapsed time ("[[DD-]HH:]MM:SS") in seconds.
fn elapsed_seconds(text: &str) -> Option<f64> {
    let (days, clock) = match text.split_once('-') { Some((d, rest)) => (d.parse::<f64>().ok()?, rest), None => (0.0, text) };
    let mut seconds = 0.0;
    for part in clock.split(':') { seconds = seconds * 60.0 + part.parse::<f64>().ok()?; }
    Some(days * 86_400.0 + seconds)
}

/// Each running process among `pids`, with how long it has run (seconds).
fn ps_lookup(pids: &[u32]) -> Option<HashMap<u32, (Proc, f64)>> {
    let mut found = HashMap::new();
    if pids.is_empty() { return Some(found) }
    let list = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let mut ran = true;
    let mut ps = |args: &[&str]| match std::process::Command::new("/bin/ps").args(args).args(["-p", &list]).output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(_) => { ran = false; String::new() }
    };
    let split = |line: &str| -> Option<(u32, String)> {
        let line = line.trim_start();
        let (pid, rest) = line.split_once(' ')?;
        Some((pid.parse().ok()?, rest.trim_start().to_string()))
    };
    for line in ps(&["-o", "pid=,etime=,tty=,args="]).lines() {
        let Some((pid, rest)) = split(line) else { continue };
        let (ran, rest) = rest.split_once(' ').unwrap_or((&rest, ""));
        let rest = rest.trim_start();
        let (tty, args) = rest.split_once(' ').unwrap_or((rest, ""));
        let tty = if tty.starts_with("ttys") && tty[4..].chars().all(|c| c.is_ascii_digit()) { format!("/dev/{tty}") } else { String::new() };
        found.insert(pid, (Proc { tty, args: args.trim().to_string(), ..Default::default() }, elapsed_seconds(ran).unwrap_or(0.0)));
    }
    // With its environment: what the terminal put there says which terminal it is.
    for line in ps(&["eww", "-o", "pid=,command="]).lines() {
        let Some((pid, rest)) = split(line) else { continue };
        if let Some((process, _)) = found.get_mut(&pid) {
            process.term_program = variable(&rest, "TERM_PROGRAM");
            process.lc_terminal = variable(&rest, "LC_TERMINAL");
            process.child = child_session(variable(&rest, "CLAUDE_CODE_CHILD_SESSION").as_deref());
        }
    }
    ran.then_some(found)
}

/// Claude Code's config folders in this home: `.claude`, and every `.claude-NAME` (a
/// profile) that keeps sessions.
pub fn config_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(home).into_iter().flatten().flatten()
        .filter(|entry| { let name = entry.file_name().to_string_lossy().into_owned(); name == ".claude" || name.starts_with(".claude-") })
        .map(|entry| entry.path())
        .filter(|path| path.join("sessions").is_dir())
        .collect();
    dirs.sort();
    dirs
}

fn tail(path: &str, bytes: u64) -> String {
    let Ok(mut file) = std::fs::File::open(path) else { return String::new() };
    let length = file.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = file.seek(SeekFrom::Start(length.saturating_sub(bytes)));
    let mut raw = Vec::new();
    let _ = file.read_to_end(&mut raw);
    String::from_utf8_lossy(&raw).into_owned()
}

/// The session's record: in the folder named after where it was started, else wherever a
/// record of that id is.
pub(crate) fn transcript_of(config: &Path, cwd: &str, id: &str) -> String {
    let projects = config.join("projects");
    let slug: String = cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let file = format!("{id}.jsonl");
    let direct = projects.join(slug).join(&file);
    if direct.is_file() { return direct.to_string_lossy().into_owned() }
    std::fs::read_dir(&projects).into_iter().flatten().flatten()
        .map(|entry| entry.path().join(&file)).find(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The newest model and branch the end of a record names.
/// `model_and_branch` of the end of a record, read again only when the record changed (its
/// size or time): the sessions are listed every few seconds, by several parts of the app,
/// and a quiet session's record stays as it was.
fn model_and_branch_of(transcript: &str) -> (String, String) {
    type Known = HashMap<String, (u64, Option<std::time::SystemTime>, (String, String))>;
    static KNOWN: std::sync::OnceLock<std::sync::Mutex<Known>> = std::sync::OnceLock::new();
    let stamp = std::fs::metadata(transcript).map(|m| (m.len(), m.modified().ok())).unwrap_or_default();
    let known = KNOWN.get_or_init(Default::default);
    if let Some((len, at, made)) = known.lock().unwrap_or_else(|e| e.into_inner()).get(transcript) {
        if (*len, *at) == stamp { return made.clone() }
    }
    let made = model_and_branch(&tail(transcript, 64 * 1024));
    let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
    // Records of sessions long gone are not kept for ever.
    if known.len() > 500 { known.clear() }
    known.insert(transcript.to_string(), (stamp.0, stamp.1, made.clone()));
    made
}

fn model_and_branch(text: &str) -> (String, String) {
    let (mut model, mut branch) = (String::new(), String::new());
    for line in text.lines().rev() {
        if !model.is_empty() && !branch.is_empty() { break }
        // Only the lines that can say either are read as JSON.
        if !line.contains("\"gitBranch\"") && !line.contains("\"model\"") { continue }
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        if model.is_empty() && entry["type"] == "assistant" {
            if let Some(id) = entry["message"]["model"].as_str().filter(|m| !m.is_empty() && !m.starts_with('<')) { model = model_name(id) }
        }
        if branch.is_empty() {
            if let Some(b) = entry["gitBranch"].as_str().filter(|b| !b.is_empty() && *b != "HEAD") { branch = b.to_string() }
        }
    }
    (model, branch)
}

pub(crate) fn safe(id: &str) -> bool { !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') }

// ---- the hooks' own mark of a session ----

/// What the hooks know of a session: left when it starts, its status changed as prompts
/// begin and turns end, removed when it ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Started {
    pub id: String,
    #[serde(default)]
    pub cwd: String,
    /// The session's record, as Claude Code named it to the hook (it may not exist yet).
    #[serde(default)]
    pub transcript: String,
    /// "idle" (at its prompt) or "busy" (a prompt went in, the turn has not ended).
    #[serde(default)]
    pub status: String,
    /// Seconds since 1970 of the last change.
    #[serde(default)]
    pub at: f64,
}

fn started_dir(asks_dir: &Path) -> PathBuf { asks_dir.join("started") }
fn started_file(asks_dir: &Path, claude: u32) -> PathBuf { started_dir(asks_dir).join(format!("{claude}.json")) }

/// A hook: the session of the Claude Code process `claude` is this, now.
pub fn mark_started(asks_dir: &Path, claude: u32, started: &Started) -> std::io::Result<()> {
    std::fs::create_dir_all(started_dir(asks_dir))?;
    write_whole(&started_file(asks_dir, claude), &serde_json::to_string(started).unwrap_or_default())
}

/// The mark of the session of `claude`, when there is one.
pub fn started_of(asks_dir: &Path, claude: u32) -> Option<Started> {
    serde_json::from_str(&std::fs::read_to_string(started_file(asks_dir, claude)).ok()?).ok()
}

/// A hook, as a session ends: its mark goes.
pub fn forget_started(asks_dir: &Path, claude: u32) { let _ = std::fs::remove_file(started_file(asks_dir, claude)); }

// ---- the subagents a session runs ----
//
// A session whose own turn is over may still have subagents at work; it is not finished
// until they are. The hooks of a subagent's start and stop keep one file per running
// subagent in `agents/CLAUDE/` of the asks folder, named by the subagent's id: a file each
// rather than one count, because the hooks of agents started together run at once, and a
// count read and written back by two of them at the same time would lose one. The hooks
// run in the background, so a quick subagent's stop may come before its start: the stop
// then leaves `ID.done`, and the start that finds it counts nothing.

/// A subagent heard of longer ago than this is taken to be gone: a stop that never came
/// (Claude Code killed, a hook that failed) must not keep a session working for ever.
pub const AGENTS_FORGOTTEN_AFTER: f64 = 6.0 * 3600.0;

fn agents_dir(asks_dir: &Path, claude: u32) -> PathBuf { asks_dir.join("agents").join(claude.to_string()) }

/// The file of a subagent: its id when it is safe as a name. Without one, a name of its own
/// that the stop takes back by its prefix.
fn agent_name(agent: &str) -> Option<String> { safe(agent).then(|| agent.to_string()) }

/// A hook: a subagent of the session of `claude` started.
pub fn agent_started(asks_dir: &Path, claude: u32, agent: &str, now: f64) {
    let dir = agents_dir(asks_dir, claude);
    let _ = std::fs::create_dir_all(&dir);
    let name = match agent_name(agent) {
        Some(name) => {
            // Its stop came first: it has already ended.
            if std::fs::remove_file(dir.join(format!("{name}.done"))).is_ok() { return }
            name
        }
        None => {
            static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            format!("unnamed-{}-{}-{}", (now * 1000.0) as u64, std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst))
        }
    };
    let _ = std::fs::write(dir.join(name), now.to_string());
    let _ = std::fs::write(dir.join("changed"), now.to_string());
}

/// A hook: a subagent of the session of `claude` stopped. Never counts below none.
pub fn agent_done(asks_dir: &Path, claude: u32, agent: &str, now: f64) {
    let dir = agents_dir(asks_dir, claude);
    match agent_name(agent) {
        Some(name) => {
            if std::fs::remove_file(dir.join(&name)).is_err() {
                // Not started yet (its start's hook is late): it must not count when it comes.
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(dir.join(format!("{name}.done")), now.to_string());
            }
        }
        None => {
            // No id to pair by: one of those started without an id, the oldest.
            let mut unnamed: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path())
                .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("unnamed-"))).collect();
            unnamed.sort();
            if let Some(oldest) = unnamed.first() { let _ = std::fs::remove_file(oldest); }
        }
    }
    if dir.is_dir() { let _ = std::fs::write(dir.join("changed"), now.to_string()); }
}

/// A hook, as a session starts or ends: none of its subagents runs.
pub fn forget_agents(asks_dir: &Path, claude: u32) { let _ = std::fs::remove_dir_all(agents_dir(asks_dir, claude)); }

/// How many subagents of the session of `claude` run, and when one last started or stopped
/// (0: never). Those heard of too long ago are not counted, and their files go.
pub fn agents_of(asks_dir: &Path, claude: u32, now: f64) -> (u32, f64) {
    let dir = agents_dir(asks_dir, claude);
    let (mut count, mut changed) = (0, 0.0_f64);
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let at: f64 = std::fs::read_to_string(entry.path()).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0.0);
        if name == "changed" { changed = changed.max(at); continue }
        if now - at > AGENTS_FORGOTTEN_AFTER { let _ = std::fs::remove_file(entry.path()); continue }
        if !name.ends_with(".done") { count += 1 }
    }
    (count, changed)
}

/// The subagent files of Claude Code processes that are gone go.
fn tidy_agents(asks_dir: &Path) {
    for entry in std::fs::read_dir(asks_dir.join("agents")).into_iter().flatten().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        if !crate::relay::alive(pid) { let _ = std::fs::remove_dir_all(entry.path()); }
    }
}

/// The session as its subagents leave it: busy while any runs, even when its own turn is
/// over; its last sign of life is when one last started or stopped, if that is later.
fn with_agents(mut session: Session, asks_dir: &Path, now: f64) -> Session {
    let (count, changed) = agents_of(asks_dir, session.pid, now);
    session.agents = count;
    // Only a session at its prompt is made busy: one that waits for an answer says so.
    if count > 0 && (session.status == "idle" || session.status.is_empty()) { session.status = "busy".into() }
    session.updated = session.updated.max(changed);
    session
}

/// Every mark, by the pid of its Claude Code process.
fn all_started(asks_dir: &Path) -> Vec<(u32, Started)> {
    let mut found = vec![];
    for entry in std::fs::read_dir(started_dir(asks_dir)).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(pid) = name.strip_suffix(".json").and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
        if let Ok(started) = serde_json::from_str::<Started>(&text) { found.push((pid, started)) }
    }
    found
}

/// Where a session runs, from its process: "app", "iterm", "droid" (the home session's own
/// terminal in Droid Ears) or "terminal".
fn place_of(process: &Proc, entrypoint: Option<&str>) -> &'static str {
    let by_an_app = entrypoint.is_some_and(|e| e != "cli") || crate::relay::driven_by_an_app(process.term_program.as_deref(), &process.args);
    let reached = crate::typing::terminal(process.term_program.as_deref(), process.lc_terminal.as_deref());
    if by_an_app { "app" } else if process.tty.is_empty() { "terminal" } else { reached.unwrap_or("terminal") }
}

/// Every Claude Code session running on this computer, the one heard from last first.
/// `procs` answers what runs under the given pids (`ps_procs`).
/// `asks_dir`: where the channels of this computer leave their marks.
pub fn local(home: &Path, asks_dir: &Path, procs: impl Fn(&[u32]) -> HashMap<u32, Proc>) -> Vec<Session> {
    let home_text = home.to_string_lossy().into_owned();
    let mut records: Vec<(PathBuf, Value)> = vec![];
    for config in config_dirs(home) {
        for entry in std::fs::read_dir(config.join("sessions")).into_iter().flatten().flatten() {
            if entry.path().extension().is_none_or(|e| e != "json") { continue }
            let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
            if let Ok(record) = serde_json::from_str::<Value>(&text) { records.push((config.clone(), record)) }
        }
    }
    let marks = all_started(asks_dir);
    // The home session's own terminal in Droid Ears: its process, on its device.
    let own = asks_dir.parent().and_then(crate::terminal::noted);
    let place_here = |pid: u32, process: &Proc, entrypoint: Option<&str>| -> &'static str {
        if own.as_ref().is_some_and(|o| o.pid == pid && o.tty == process.tty) { crate::terminal::PLACE } else { place_of(process, entrypoint) }
    };
    let mut pids: Vec<u32> = records.iter().filter_map(|(_, r)| r["pid"].as_u64().map(|p| p as u32)).collect();
    pids.extend(marks.iter().map(|(pid, _)| *pid).filter(|pid| !pids.contains(pid)).collect::<Vec<_>>());
    let running = procs(&pids);
    let mut sessions = vec![];
    for (config, record) in records {
        let (Some(pid), Some(id)) = (record["pid"].as_u64().map(|p| p as u32), record["sessionId"].as_str()) else { continue };
        // The record of a session that ended without tidying up stays; its pid may by now
        // be another program's.
        let Some(process) = running.get(&pid).filter(|p| crate::relay::is_claude(&p.args)) else { continue };
        if !safe(id) || sessions.iter().any(|s: &Session| s.id == id) { continue }
        let cwd = record["cwd"].as_str().unwrap_or("").to_string();
        let place = place_here(pid, process, record["entrypoint"].as_str());
        let transcript = transcript_of(&config, &cwd, id);
        let unrecorded = process.child && transcript.is_empty();
        // A record Claude Code has not yet given a status to: the hooks may know it.
        let status = record["status"].as_str().filter(|s| !s.is_empty()).map(String::from)
            .or_else(|| marks.iter().find(|(p, m)| *p == pid && m.id == id).map(|(_, m)| m.status.clone()))
            .unwrap_or_default();
        let (model, branch) = if transcript.is_empty() { Default::default() } else { model_and_branch_of(&transcript) };
        sessions.push(Session {
            id: id.to_string(), pid,
            info: SessionInfo { title: record["name"].as_str().unwrap_or("").to_string(), cwd, branch, model,
                                profile: profile_name(Some(&config.to_string_lossy()), &home_text), computer: String::new() },
            status,
            place: place.to_string(), tty: process.tty.clone(), transcript,
            updated: record["updatedAt"].as_f64().or(record["startedAt"].as_f64()).unwrap_or(0.0) / 1000.0,
            channel: crate::relay::channel_wanted(&process.args) && crate::relay::channel_of(asks_dir, pid).is_some(),
            agents: 0,
            unrecorded,
            takes: false,
        });
    }
    // Sessions Claude Code keeps no record of (yet), found by the hooks' marks. A mark whose
    // process is gone, or is no Claude Code any more, is of a session that ended untidily.
    for (pid, mark) in marks {
        let Some(process) = running.get(&pid).filter(|p| crate::relay::is_claude(&p.args)) else {
            // Only when it is sure: `ps` that failed knows of no process at all.
            if !crate::relay::alive(pid) || running.contains_key(&pid) { forget_started(asks_dir, pid) }
            continue
        };
        if !safe(&mark.id) || sessions.iter().any(|s| s.pid == pid || s.id == mark.id) { continue }
        let transcript = if Path::new(&mark.transcript).is_file() { mark.transcript.clone() } else { String::new() };
        let unrecorded = process.child && transcript.is_empty();
        // The record lies in CONFIG/projects/FOLDER/ID.jsonl: the profile is CONFIG's.
        let config = Path::new(&mark.transcript).ancestors().nth(3).map(|c| c.to_string_lossy().into_owned()).filter(|c| !c.is_empty());
        let (model, branch) = if transcript.is_empty() { Default::default() } else { model_and_branch_of(&transcript) };
        sessions.push(Session {
            id: mark.id.clone(), pid,
            info: SessionInfo { title: String::new(), cwd: mark.cwd.clone(), branch, model,
                                profile: profile_name(config.as_deref(), &home_text), computer: String::new() },
            status: mark.status.clone(),
            place: place_here(pid, process, None).to_string(), tty: process.tty.clone(), transcript,
            updated: mark.at,
            channel: crate::relay::channel_wanted(&process.args) && crate::relay::channel_of(asks_dir, pid).is_some(),
            agents: 0,
            unrecorded,
            takes: false,
        });
    }
    tidy_agents(asks_dir);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let mut sessions: Vec<Session> = sessions.into_iter().map(|s| with_agents(s, asks_dir, now)).collect();
    sessions.sort_by(|a, b| b.updated.total_cmp(&a.updated));
    sessions
}

/// What the user typed, or what Claude said, in one entry of a record; None for everything
/// else (tool calls and their results, thinking, what Claude Code notes for itself).
fn said(entry: &Value) -> Option<Line> {
    // What was typed while Claude was working is kept until its turn ends, and is recorded
    // then as a queued command, not as the user's entry: it is the user's turn all the same.
    if entry["type"] == "attachment" && entry["attachment"]["type"] == "queued_command" && entry["isSidechain"] != true {
        let text = entry["attachment"]["prompt"].as_str()?.trim();
        if text.starts_with('/') { return None }
        let text = typed_in(text)?;
        return Some(Line { user: true, text: crate::home::shown_words(&text), at: entry["timestamp"].as_str().unwrap_or("").to_string(), lenses: crate::lenses::tag_of(&text) });
    }
    let user = match entry["type"].as_str()? { "user" => true, "assistant" => false, _ => return None };
    // What came through a channel (a message from the Sessions window) is the user's too,
    // although Claude Code files it with its own notes.
    let by_channel = user && entry["origin"]["kind"] == "channel";
    if (entry["isMeta"] == true && !by_channel) || entry["isSidechain"] == true { return None }
    let message = &entry["message"];
    if !user && message["model"].as_str().is_some_and(|m| m.starts_with('<')) { return None }
    let text = match &message["content"] {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => {
            if blocks.iter().any(|b| b["type"] == "tool_result") { return None }
            // Claude Code may put its own notes (a reminder, an opened file) in tags before the
            // user's words: those blocks go, the words stay.
            blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str())
                .filter(|t| !(user && blocks.len() > 1 && typed_in(t).is_none())).collect::<Vec<_>>().join("\n\n")
        }
        _ => return None,
    };
    let mut text = text.trim();
    if by_channel {
        // Without the tag Claude Code puts around it.
        text = text.strip_prefix("<channel").and_then(|t| t.split_once('>')).map_or(text, |(_, inside)| inside);
        text = text.strip_suffix("</channel>").unwrap_or(text).trim();
    }
    if text.is_empty() || (user && text.starts_with("[Request interrupted")) { return None }
    if !user { return Some(Line { user, text: text.to_string(), at: entry["timestamp"].as_str().unwrap_or("").to_string(), lenses: String::new() }) }
    // What the user typed or pasted, as they gave it; Claude Code's own notes go.
    let text = typed_in(text)?;
    // The user's own words, without what the Mac and the home session wrap them in.
    let lenses = crate::lenses::tag_of(&text);
    Some(Line { user, text: crate::home::shown_words(&text), at: entry["timestamp"].as_str().unwrap_or("").to_string(), lenses })
}

/// The user's input in what Claude Code recorded of it: a paste without the tags around it,
/// a command as it was typed ("/name args", "! command"). None for what starts with another
/// tag: Claude Code's own (a reminder, a command's output, a task's notification).
fn typed_in(text: &str) -> Option<String> {
    let text = unpasted(text);
    let text = text.trim();
    let inside = |tag: &str| text.split_once(&format!("<{tag}>")).and_then(|(_, rest)| rest.split_once(&format!("</{tag}>"))).map(|(words, _)| words.trim());
    if text.starts_with("<command-name>") || text.starts_with("<command-message>") {
        // A slash command; one Claude ran itself (a skill) is not the user's: it has no args.
        let name = inside("command-name")?;
        if text.contains("<skill-format>") { return None }
        let name = if name.starts_with('/') { name.to_string() } else { format!("/{name}") };
        return Some(format!("{name} {}", inside("command-args").unwrap_or("")).trim().to_string());
    }
    if text.starts_with("<bash-input>") { return inside("bash-input").filter(|c| !c.is_empty()).map(|c| format!("! {c}")) }
    if text.is_empty() || text.starts_with('<') { return None }
    Some(text.to_string())
}

/// The text without the tags Claude Code puts around what came at once (a paste, or the
/// first part of a long message typed into its terminal, the rest following as typed):
/// "\n\n<pasted_content id=\"X\">\nWORDS\n</pasted_content id=\"X\">\n\n". The words stay where
/// they were; what was typed before them stays apart from them, what follows goes on.
fn unpasted(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("<pasted_content") {
        let Some(open) = rest[at..].find('>').map(|end| at + end + 1) else { break };
        let Some(close) = rest[open..].find("</pasted_content").map(|c| open + c) else { break };
        let Some(after) = rest[close..].find('>').map(|end| close + end + 1) else { break };
        let before = rest[..at].trim_end();
        // Typed before it: apart from it. Right after another (one long message): it goes on.
        if !before.trim().is_empty() { out.push_str(before); out.push_str("\n\n") }
        let words = &rest[open..close];
        let words = words.strip_prefix('\n').unwrap_or(words);
        out.push_str(words.strip_suffix('\n').unwrap_or(words));
        let tail = &rest[after..];
        rest = tail.strip_prefix("\n\n").or_else(|| tail.strip_prefix('\n')).unwrap_or(tail);
    }
    out.push_str(rest);
    out
}

/// The last `count` things said, oldest first, from the text of a record's end.
pub fn recent_in(text: &str, count: usize) -> Vec<Line> {
    let mut lines = vec![];
    for line in text.lines().rev() {
        if lines.len() >= count { break }
        if !line.contains("\"type\":\"user\"") && !line.contains("\"type\":\"assistant\"") && !line.contains("\"queued_command\"") { continue }
        if let Some(line) = serde_json::from_str::<Value>(line).ok().as_ref().and_then(said) { lines.push(line) }
    }
    lines.reverse();
    lines
}

/// The last `count` things said in the session whose record is at `transcript`. Only the
/// end of the record is read; further back when tool calls fill it.
pub fn recent(transcript: &str, count: usize) -> Vec<Line> {
    if transcript.is_empty() || count == 0 { return vec![] }
    let size = std::fs::metadata(transcript).map_or(0, |m| m.len());
    let mut lines = vec![];
    for bytes in [256 * 1024, 2 * 1024 * 1024, 16 * 1024 * 1024] {
        lines = recent_in(&tail(transcript, bytes), count);
        if lines.len() >= count || bytes >= size { break }
    }
    lines
}

/// Why a session that keeps no record of its conversation shows none.
pub const UNRECORDED: &str = "This session keeps no record of its conversation, so nothing of it can be shown here: \
it was started with the environment of another Claude Code session (CLAUDE_CODE_CHILD_SESSION, \
which iTerm2 passes on when it was itself opened from inside one). End it and start a new session; \
if new ones do the same, quit iTerm2 and open it again from the Dock.";

/// Why no message can ever be given to this session from here (it can only be looked at);
/// None when one can, now or once the session is idle.
pub fn view_only(session: &Session) -> Option<String> {
    // Nothing it says can be read, so nothing it answers would reach whoever wrote to it.
    if session.unrecorded {
        return Some(UNRECORDED.into());
    }
    if !session.info.computer.is_empty() {
        // The other computer's Droid Link gives it a message there, as that computer would:
        // through its channel, else typed into its iTerm2 tab.
        if session.channel || session.takes { return None }
        let computer = &session.info.computer;
        return Some(match session.place.as_str() {
            // It could take one there; the Droid Link there does not say it gives one.
            "iterm" | crate::terminal::PLACE => format!("On {computer}, in a terminal tab: its Droid Link is too old to type a message into it. Update Droid Link on {computer}."),
            "app" => format!("On {computer}, in the Claude app: {APP_NOTE}"),
            _ => format!("On {computer}, in a terminal other than iTerm2, without this plugin's channel switched on. View only."),
        });
    }
    // Through the channel nothing is typed: it can take a message whatever the session does.
    if session.channel { return None }
    match session.place.as_str() {
        "iterm" | crate::terminal::PLACE if !session.tty.is_empty() => None,
        "app" => Some(format!("Runs in the Claude app: {APP_NOTE}")),
        _ => Some("Runs in a terminal other than iTerm2, without this plugin's channel switched on (start it with --channels). View only.".into()),
    }
}

/// Why a session of the Claude app takes nothing from Droid Ears, and what does reach it.
/// The app starts Claude Code without `--channels`: this plugin's channel runs there, but
/// Claude Code drops what it hands over ("not in --channels list for this session").
pub const APP_NOTE: &str = "the app starts it without channels, so Claude Code ignores what this plugin's channel hands it, \
and nothing can be typed there. The home session can still reach it: pick it in Home's To menu (Home sends it with \
Claude Code's SendMessage).";

/// Why nothing can be typed into this session right now; None when it can. `asks`: what
/// waits at the notch.
pub fn why_not(session: &Session, asks: &[Ask]) -> Option<String> {
    if let Some(why) = view_only(session) { return Some(why) }
    if session.channel { return None }
    if !session.info.computer.is_empty() {
        // Typed there: only while it is idle, as here.
        if session.status != "idle" { return Some("Claude is working there. A message can be sent when it is idle.".into()) }
        return None;
    }
    let prefixes = [format!("typed-{}-", session.pid), format!("relay-{}-", session.pid)];
    if asks.iter().any(|ask| prefixes.iter().any(|p| ask.id.starts_with(p))) {
        return Some("It waits for your answer to a question or a permission. Answer that first.".into());
    }
    // Anything but idle may have a dialog open, where Enter would be an answer.
    if session.status != "idle" {
        return Some("Claude is working there. A message can be sent when it is idle.".into());
    }
    None
}

/// The text as it is typed: one line, nothing a terminal would take as a key.
pub fn typed_text(text: &str) -> String {
    let flat: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    flat.split(' ').filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

// ---- a message through the channel ----
//
// The app leaves the message in `say/` of the asks folder, named after the Claude Code
// process; that session's channel (`claude-relay channel`) takes it and hands it to Claude Code as a
// channel message. Files, like the asks: only this user's own programs take part.

fn say_dir(asks_dir: &Path) -> PathBuf { asks_dir.join("say") }

/// The app: a message for the session of the Claude Code process `claude`. Answers the file.
pub fn leave_message(asks_dir: &Path, claude: u32, text: &str, now: f64) -> std::io::Result<PathBuf> {
    let dir = say_dir(asks_dir);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{claude}-{}.say", (now * 1000.0) as u64));
    write_whole(&path, text)?;
    Ok(path)
}

/// The channel of `claude`: the messages left for it, oldest first; their files go.
pub fn take_messages(asks_dir: &Path, claude: u32) -> Vec<String> {
    let prefix = format!("{claude}-");
    let mut files: Vec<PathBuf> = std::fs::read_dir(say_dir(asks_dir)).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "say") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix)))
        .collect();
    files.sort();
    files.into_iter().filter_map(|path| {
        let text = std::fs::read_to_string(&path).ok();
        let _ = std::fs::remove_file(&path);
        text.filter(|t| !t.trim().is_empty())
    }).collect()
}

/// Send `text` to the session. Through its channel when it has one (nothing is typed; the
/// channel must take it within three seconds); else typed into its iTerm2 tab, with Enter:
/// then it must be idle and wait for no answer. The session is looked up afresh. Not for the
/// main thread (it takes a moment). Err says what stood in the way.
pub fn send(sessions: &[Session], asks_dir: &Path, id: &str, text: &str) -> Result<(), String> {
    if text.trim().is_empty() { return Err("There is nothing to send.".into()) }
    let Some(session) = sessions.iter().find(|s| s.id == id) else { return Err("That session is no longer running.".into()) };
    if let Some(reason) = why_not(session, &crate::asks::pending(asks_dir)) { return Err(reason) }
    if session.channel { return through_channel(asks_dir, session, text) }
    let text = typed_text(text);
    let keys = [crate::typing::Key::Text(text), crate::typing::Key::Enter];
    let data = asks_dir.parent().unwrap_or(asks_dir);
    if session.place == crate::terminal::PLACE {
        return if crate::typing::send(data, crate::terminal::PLACE, &session.tty, &keys) { Ok(()) }
            else { Err("Droid Ears did not take it: the home session's terminal is not running there (is Droid Ears running?).".into()) };
    }
    if crate::typing::send(data, "iterm", &session.tty, &keys) { Ok(()) }
    else { Err("iTerm2 did not take it: the session's tab was not found, or iTerm2 refused (System Settings › Privacy › Automation).".into()) }
}

/// Leave `text` for the session's channel and wait until the channel took it (three
/// seconds at most).
fn through_channel(asks_dir: &Path, session: &Session, text: &str) -> Result<(), String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let file = leave_message(asks_dir, session.pid, text.trim(), now).map_err(|e| format!("It could not be written for the channel ({e})."))?;
    for _ in 0..30 {
        if !file.exists() { return Ok(()) }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = std::fs::remove_file(&file);
    Err("The session's channel did not take it. Start the session anew to get the current channel.".into())
}

/// A message that came from the paired Mac for a session of this computer: given to it as
/// a message from this computer's own Sessions window would be — through its channel, else
/// typed into its iTerm2 tab (only while it is idle and waits for no answer). Err says what
/// stood in the way.
pub fn deliver(sessions: &[Session], asks_dir: &Path, id: &str, text: &str) -> Result<(), String> {
    if text.trim().is_empty() { return Err("There is nothing to send.".into()) }
    if !sessions.iter().any(|s| s.id == id) { return Err("That session is no longer running there.".into()) }
    send(sessions, asks_dir, id, text)
}

// ---- sessions of other computers ----

/// What a paired computer last said about its sessions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub computer: String,
    /// When it came, by this Mac's clock.
    pub at: f64,
    pub sessions: Vec<Session>,
}

/// A report older than this is of a computer that stopped reporting.
pub const STALE_AFTER: f64 = 75.0;
/// The most sessions taken from one computer, and the most that is said of one.
pub const MOST_SESSIONS: usize = 60;
const MOST_LINES: usize = 12;

fn remote_dir(home: &Path) -> PathBuf { home.join("sessions-remote") }

fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let beside = path.with_extension("new");
    std::fs::write(&beside, text)?;
    std::fs::rename(&beside, path)
}

/// What is told to another computer about a session: not where its files are.
/// Whether it takes a message from the paired Mac is said (`takes`), from what is known here.
pub fn for_report(session: &Session) -> Session {
    let takes = session.info.computer.is_empty() && view_only(session).is_none();
    Session { tty: String::new(), transcript: String::new(), takes, ..session.clone() }
}

/// Keep a computer's report. `key`: its key in hex, which names its files. Sessions with an
/// id that could leave the folder are left out; lines of sessions it no longer has go.
pub fn store_report(home: &Path, key: &str, computer: &str, sessions: Vec<Session>, now: f64) -> std::io::Result<()> {
    if !safe(key) { return Err(std::io::Error::other("bad key")) }
    let dir = remote_dir(home);
    std::fs::create_dir_all(&dir)?;
    let sessions: Vec<Session> = sessions.into_iter().filter(|s| safe(&s.id)).take(MOST_SESSIONS).map(|mut s| {
        s.info.computer = computer.to_string();
        s.tty.clear();
        s.transcript.clear();
        s
    }).collect();
    let prefix = format!("{key}.");
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(id) = name.strip_prefix(&prefix).and_then(|n| n.strip_suffix(".lines.json")) else { continue };
        if !sessions.iter().any(|s| s.id == id) { let _ = std::fs::remove_file(entry.path()); }
    }
    let report = Report { computer: computer.to_string(), at: now, sessions };
    write_whole(&dir.join(format!("{key}.json")), &serde_json::to_string(&report).map_err(std::io::Error::other)?)
}

/// Keep what was last said in one of a computer's sessions.
pub fn store_lines(home: &Path, key: &str, id: &str, lines: &[Line]) -> std::io::Result<()> {
    if !safe(key) || !safe(id) { return Err(std::io::Error::other("bad id")) }
    let lines = &lines[lines.len().saturating_sub(MOST_LINES)..];
    write_whole(&remote_dir(home).join(format!("{key}.{id}.lines.json")), &serde_json::to_string(lines).map_err(std::io::Error::other)?)
}

/// The fresh reports: each computer's key and what it said. Stale ones are removed.
pub fn remote(home: &Path, now: f64) -> Vec<(String, Report)> {
    let dir = remote_dir(home);
    let mut reports = vec![];
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(key) = name.strip_suffix(".json").filter(|k| safe(k)) else { continue };
        let Some(report) = std::fs::read_to_string(entry.path()).ok().and_then(|t| serde_json::from_str::<Report>(&t).ok()) else { continue };
        if now - report.at > STALE_AFTER {
            let _ = std::fs::remove_file(entry.path());
            for id in report.sessions.iter().map(|s| &s.id) { let _ = std::fs::remove_file(dir.join(format!("{key}.{id}.lines.json"))); }
            continue;
        }
        reports.push((key.to_string(), report));
    }
    reports.sort_by(|a, b| a.1.computer.cmp(&b.1.computer));
    reports
}

/// What was last said in a session of another computer, as far as it was told.
pub fn remote_lines(home: &Path, key: &str, id: &str) -> Vec<Line> {
    if !safe(key) || !safe(id) { return vec![] }
    std::fs::read_to_string(remote_dir(home).join(format!("{key}.{id}.lines.json"))).ok()
        .and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

// ---- a message for a session of another computer ----
//
// The other computer (Droid Link) is the one that opens connections, so a message waits
// here until it next tells of its sessions — every four seconds while the Sessions window
// is open. It is handed over then, and the other computer says what became of it.

/// A message that waits for another computer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Say {
    pub id: String,
    /// The session it is for, by Claude Code's id.
    pub session: String,
    pub text: String,
}

/// The most that is handed over in one go, and the longest message (it must fit one frame).
pub const MOST_SAYS: usize = 8;
pub const LONGEST_SAY: usize = 40_000;

fn outbox(home: &Path) -> PathBuf { remote_dir(home).join("say") }

/// Leave a message for a session of the computer with this key. Answers its id.
pub fn queue_say(home: &Path, key: &str, session: &str, text: &str, now: f64) -> std::io::Result<String> {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if !safe(key) || !safe(session) { return Err(std::io::Error::other("bad id")) }
    let dir = outbox(home);
    std::fs::create_dir_all(&dir)?;
    let id = format!("{}-{}", (now * 1000.0) as u64, COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
    let say = Say { id: id.clone(), session: session.to_string(), text: text.to_string() };
    write_whole(&dir.join(format!("{key}.{id}.json")), &serde_json::to_string(&say).map_err(std::io::Error::other)?)?;
    Ok(id)
}

/// The messages that wait for the computer with this key, oldest first. They stay until
/// it says what became of them (`say_answered`) or the sender gives up (`drop_say`).
pub fn pending_say(home: &Path, key: &str) -> Vec<Say> {
    if !safe(key) { return vec![] }
    let prefix = format!("{key}.");
    let mut files: Vec<PathBuf> = std::fs::read_dir(outbox(home)).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix)))
        .collect();
    files.sort();
    files.into_iter().filter_map(|p| std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok())).take(MOST_SAYS).collect()
}

/// The other computer said what became of a message: "" when its session took it, else
/// why not. Only a message that still waits is answered.
pub fn say_answered(home: &Path, key: &str, id: &str, problem: &str) {
    if !safe(key) || !safe(id) { return }
    let waiting = outbox(home).join(format!("{key}.{id}.json"));
    if !waiting.exists() { return }
    let _ = write_whole(&outbox(home).join(format!("{key}.{id}.done")), problem);
    let _ = std::fs::remove_file(waiting);
}

/// What became of a message, once: None while nothing is known yet.
pub fn say_outcome(home: &Path, key: &str, id: &str) -> Option<String> {
    let done = outbox(home).join(format!("{key}.{id}.done"));
    let problem = std::fs::read_to_string(&done).ok()?;
    let _ = std::fs::remove_file(done);
    Some(problem)
}

/// Give up on a message: it is not handed over any more.
pub fn drop_say(home: &Path, key: &str, id: &str) {
    for end in ["json", "done"] { let _ = std::fs::remove_file(outbox(home).join(format!("{key}.{id}.{end}"))); }
}

/// Send `text` to a session of another computer and wait, `wait` seconds at most, for that
/// computer to say what became of it. Not for the main thread. Err says what stood in the
/// way; after it the message is not delivered later.
pub fn send_remote(home: &Path, key: &str, id: &str, text: &str, now: f64, wait: f64) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() { return Err("There is nothing to send.".into()) }
    if text.len() > LONGEST_SAY { return Err("The message is too long to send to another computer.".into()) }
    let Some((_, report)) = remote(home, now).into_iter().find(|(k, _)| k == key) else { return Err("That computer no longer tells of its sessions.".into()) };
    let Some(session) = report.sessions.iter().find(|s| s.id == id) else { return Err("That session is no longer running.".into()) };
    if let Some(reason) = why_not(session, &[]) { return Err(reason) }
    let say = queue_say(home, key, id, text, now).map_err(|e| format!("It could not be written ({e})."))?;
    let until = std::time::Instant::now() + std::time::Duration::from_secs_f64(wait);
    while std::time::Instant::now() < until {
        match say_outcome(home, key, &say) {
            Some(problem) if problem.is_empty() => return Ok(()),
            Some(problem) => return Err(problem),
            None => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
    drop_say(home, key, &say);
    Err(format!("{} did not say it took it. It needs a Droid Link newer than 0.13, running.", report.computer))
}

/// The app: "the Sessions window is open". While it says so, the other computers also tell
/// what was last said in their sessions.
pub fn watch(home: &Path) { let _ = std::fs::write(home.join("sessions-watched"), ""); }

/// Did the app say so within the last ten seconds?
pub fn watched(home: &Path) -> bool {
    std::fs::metadata(home.join("sessions-watched")).and_then(|m| m.modified()).ok()
        .and_then(|at| at.elapsed().ok()).is_some_and(|ago| ago.as_secs() < 10)
}

/// The lines cut so that they fit one message between computers: each no longer than
/// `most` bytes (the end is kept, where the answer is), halved until all of it fits.
pub fn fitted(lines: &[Line], limit: usize) -> Vec<Line> {
    let mut most = 8000;
    loop {
        let cut: Vec<Line> = lines.iter().map(|line| {
            if line.text.len() <= most { return line.clone() }
            let mut start = line.text.len() - most;
            while !line.text.is_char_boundary(start) { start += 1 }
            Line { text: format!("…{}", &line.text[start..]), ..line.clone() }
        }).collect();
        if most <= 200 || serde_json::to_string(&cut).map_or(0, |t| t.len()) <= limit { return cut }
        most /= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asks::Kind;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("droid-core-sessions-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn record() -> String {
        [
            r#"{"type":"user","gitBranch":"main","timestamp":"2026-12-03T10:00:00.000Z","message":{"role":"user","content":"Is the page up?"}}"#,
            r#"{"type":"assistant","gitBranch":"main","message":{"model":"claude-opus-5-5","content":[{"type":"thinking","thinking":"hm"}]}}"#,
            r#"{"type":"assistant","gitBranch":"main","message":{"model":"claude-opus-5-5","content":[{"type":"text","text":"Let me look."},{"type":"tool_use","id":"toolu_1","name":"Bash","input":{}}]}}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"200"}]}}"#,
            r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"Caveat: local commands"}}"#,
            r#"{"type":"user","message":{"role":"user","content":"<command-name>/model</command-name>"}}"#,
            r#"{"type":"assistant","isSidechain":true,"message":{"model":"claude-haiku-4-5","content":[{"type":"text","text":"a helper's words"}]}}"#,
            r#"{"type":"assistant","message":{"model":"<synthetic>","content":[{"type":"text","text":"No response requested."}]}}"#,
            r#"not json"#,
            r#"{"type":"assistant","gitBranch":"feature/login","timestamp":"2026-12-03T10:00:09.000Z","message":{"model":"claude-opus-5-5","content":[{"type":"text","text":"Yes, it answers 200."}]}}"#,
            r#"{"type":"user","gitBranch":"feature/login","message":{"role":"user","content":[{"type":"text","text":"Good. Ship it."}]}}"#,
        ].join("\n")
    }

    #[test]
    fn a_message_that_came_through_the_channel_is_the_users() {
        let entry = r#"{"type":"user","isMeta":true,"origin":{"kind":"channel","server":"plugin:claude-droid:notch"},"message":{"role":"user","content":"<channel source=\"plugin:claude-droid:notch\" from=\"droid-ears-sessions-window\">\nAlso check the phone layout.\n</channel>"}}"#;
        assert_eq!(recent_in(entry, 5), vec![Line { user: true, text: "Also check the phone layout.".into(), at: String::new(), lenses: String::new() }]);
    }

    #[test]
    fn words_the_lenses_rewrote_show_without_their_note_and_with_a_tag() {
        let entry = r#"{"type":"user","message":{"role":"user","content":"Fix the login redirect. [Lenses: English · Software engineer (rewritten by Droid Ears before sending)] [Written on the phone \"Kitchen\", by the user, who is there now. Your answer is read aloud.]"}}"#;
        assert_eq!(recent_in(entry, 5), vec![Line { user: true, text: "Fix the login redirect.".into(), at: String::new(), lenses: "English · Software engineer".into() }]);
        // Passed on by the home session: the same.
        let passed = crate::home::relay_request(&crate::lenses::marked("Run the tests.", "es", "off"), "s2", "shop", "");
        assert_eq!(crate::home::shown_words(&passed), "→ shop: Run the tests.");
        assert_eq!(crate::lenses::tag_of(&passed), "Spanish");
    }

    #[test]
    fn the_users_turns_show_with_their_own_words_only() {
        let user = |text: &str| serde_json::json!({"type": "user", "message": {"role": "user", "content": text}}).to_string();
        let home = crate::home::relay_request("run the tests", "a-1", "shop", "");
        let phone = "check the deploy\n\n[Written on the phone \"Kitchen phone\" (kitchen), by the user, who is there now. Your answer is read aloud to them there.]";
        let record = [
            // Written on a phone, typed into a terminal: one line, the note after the words.
            user(&typed_text(phone)),
            // Through a channel, as it was written.
            user(phone),
            // Said at the Mac after the wake word.
            user(&crate::home::said_at_the_mac("what is running?")),
            // Picked for another session in the home session's conversation.
            user(&typed_text(&format!("{home}\n\n[Written on the phone \"Kitchen phone\", by the user, who is there now.]"))),
            user(&crate::home::report_message("All 42 pass.", "a-1", "shop", "")),
            user(&crate::home::work_request("deploy it", "h-1", "Jarvis", false)),
            user(&typed_text(&crate::home::report_request("", "h-1", "Jarvis", false))),
            // Claude Code's own note before the words, in a block of its own.
            serde_json::json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": "<system-reminder>x</system-reminder>"}, {"type": "text", "text": "and the docs"}]}}).to_string(),
            // Typed while Claude was working: recorded as a queued command when its turn ended.
            serde_json::json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": "also the README", "commandMode": "prompt"}, "timestamp": "2026-12-03T10:00:00.000Z"}).to_string(),
            r#"{"type":"queue-operation","operation":"enqueue","content":"also the README"}"#.to_string(),
            serde_json::json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": "<task-notification>x</task-notification>"}}).to_string(),
        ].join("\n");
        let shown: Vec<(bool, String)> = recent_in(&record, 20).into_iter().map(|l| (l.user, l.text)).collect();
        let want = ["check the deploy", "check the deploy", "what is running?", "→ shop: run the tests", "Report from shop",
                    "Request from Jarvis: deploy it", "Jarvis asks for a report: Where does your work stand?", "and the docs", "also the README"];
        assert_eq!(shown, want.iter().map(|w| (true, w.to_string())).collect::<Vec<_>>());
        // Words of the user's own with brackets in them stay as they are.
        assert_eq!(crate::home::shown_words("[draft] fix the [login] page"), "[draft] fix the [login] page");
    }

    #[test]
    fn what_came_at_once_into_the_terminal_shows_as_the_users_words() {
        let user = |content: serde_json::Value| serde_json::json!({"type": "user", "message": {"role": "user", "content": content}}).to_string();
        // Typed into the home session's terminal, a long message: Claude Code takes its first
        // part as pasted and the rest as typed (here split in the middle of a word).
        let passed = typed_text(&format!("{}\n\n[Written on the phone \"Kitchen\", by the user, who is there now.]",
            crate::home::relay_request(&crate::lenses::marked("Run the whole test suite.", "es", "off"), "s2", "shop", "")));
        let (first, rest) = passed.split_at(passed.find("whole").unwrap() + 2);
        let split = format!("\n\n<pasted_content id=\"5a1f\">\n{first}\n</pasted_content id=\"5a1f\">\n\n{rest}");
        let whole = format!("\n\n<pasted_content id=\"77b0\">\n{passed}\n</pasted_content id=\"77b0\">\n");
        let record = [
            user(split.clone().into()),
            user(whole.into()),
            // In a block, after Claude Code's own note.
            user(serde_json::json!([{"type": "text", "text": "<system-reminder>x</system-reminder>"},
                                    {"type": "text", "text": "<pasted_content id=\"c1\">\nline one\nline two\n</pasted_content id=\"c1\">"}])),
            // Typed, then pasted, then typed.
            user("look at this:\n\n<pasted_content id=\"d2\">\nerror: no such file\n</pasted_content id=\"d2\">\n\n and fix it".into()),
            // A slash command, its args pasted; one with none; a shell command; a skill Claude ran.
            user("<command-message>film</command-message>\n<command-name>/film</command-name>\n<command-args>voice: calm \n\n<pasted_content id=\"e3\">\nNine short videos.\n</pasted_content id=\"e3\">\n</command-args>".into()),
            user("<command-name>/model</command-name>\n            <command-message>model</command-message>\n            <command-args></command-args>".into()),
            user("<bash-input>git status</bash-input><bash-stdout>clean</bash-stdout><bash-stderr></bash-stderr>".into()),
            user("<command-message>review</command-message>\n<command-name>review</command-name>\n<skill-format>true</skill-format>".into()),
            // Claude Code's own, as before: not shown.
            user("<local-command-stdout>Set model to Opus</local-command-stdout>".into()),
            user("<task-notification>\n<task-id>b1</task-id>\n</task-notification>".into()),
            // Only written about, not a paste: as it is.
            user("it shows `<pasted_content id=…>` in the chat".into()),
        ].join("\n");
        let lines = recent_in(&record, 20);
        let shown: Vec<(bool, &str)> = lines.iter().map(|l| (l.user, l.text.as_str())).collect();
        assert_eq!(shown, vec![
            (true, "→ shop: Run the whole test suite."), (true, "→ shop: Run the whole test suite."),
            (true, "line one\nline two"), (true, "look at this:\n\nerror: no such file and fix it"),
            (true, "/film voice: calm\n\nNine short videos."), (true, "/model"), (true, "! git status"),
            (true, "it shows `<pasted_content id=…>` in the chat"),
        ]);
        // The lenses that rewrote it still show as a tag.
        assert_eq!(lines[0].lenses, "Spanish");
        assert_eq!(lines[1].lenses, "Spanish");
        // As it would be queued while Claude works: the same.
        let queued = serde_json::json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": split}}).to_string();
        assert_eq!(recent_in(&queued, 5).iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec!["→ shop: Run the whole test suite."]);
    }

    #[test]
    fn only_what_was_said_is_shown_newest_last() {
        let lines = recent_in(&record(), 5);
        let shown: Vec<(bool, &str)> = lines.iter().map(|l| (l.user, l.text.as_str())).collect();
        assert_eq!(shown, vec![(true, "Is the page up?"), (false, "Let me look."), (true, "/model"), (false, "Yes, it answers 200."), (true, "Good. Ship it.")]);
        assert_eq!(lines[0].at, "2026-12-03T10:00:00.000Z");
        assert_eq!(recent_in(&record(), 2).iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec!["Yes, it answers 200.", "Good. Ship it."]);
        assert_eq!(recent_in(&record(), 4)[0].text, "Let me look.");
        assert_eq!(model_and_branch(&record()), ("Opus 5.5".into(), "feature/login".into()));
        // From the file, read again only once it changed.
        let path = std::env::temp_dir().join(format!("relay-core-model-branch-{}.jsonl", std::process::id()));
        std::fs::write(&path, record()).unwrap();
        let file = path.to_string_lossy().into_owned();
        assert_eq!(model_and_branch_of(&file), ("Opus 5.5".into(), "feature/login".into()));
        assert_eq!(model_and_branch_of(&file), ("Opus 5.5".into(), "feature/login".into()));
        let mut grown = record();
        grown.push_str("\n{\"type\":\"user\",\"gitBranch\":\"release\"}\n");
        std::fs::write(&path, grown).unwrap();
        assert_eq!(model_and_branch_of(&file).1, "release", "a record that grew is read again");
        let _ = std::fs::remove_file(&path);
        assert!(recent("", 5).is_empty() && recent("/nowhere/at/all.jsonl", 5).is_empty());
    }

    /// A home with one profile and three session records: in iTerm2, in the Claude app, and
    /// one whose process is gone.
    fn home_with_sessions(name: &str) -> (PathBuf, impl Fn(&[u32]) -> HashMap<u32, Proc>) {
        let home = folder(name);
        let config = home.join(".claude-work");
        std::fs::create_dir_all(config.join("sessions")).unwrap();
        std::fs::create_dir_all(config.join("projects/-work-shop")).unwrap();
        std::fs::create_dir_all(home.join(".claude-empty")).unwrap();
        std::fs::write(config.join("projects/-work-shop/aaaa-1.jsonl"), record()).unwrap();
        let write = |pid: u32, id: &str, entry: &str, status: &str, updated: u64| std::fs::write(config.join(format!("sessions/{pid}.json")),
            serde_json::json!({"pid": pid, "sessionId": id, "cwd": "/work/shop", "name": format!("Session {pid}"), "entrypoint": entry,
                               "status": status, "updatedAt": updated}).to_string()).unwrap();
        write(11, "aaaa-1", "cli", "idle", 3000);
        write(12, "bbbb-2", "claude-desktop", "busy", 9000);
        write(13, "cccc-3", "cli", "idle", 5000);
        write(14, "dddd-4", "cli", "idle", 1000);
        std::fs::write(config.join("sessions/11.abc.key"), "secret").unwrap();
        let procs = |_: &[u32]| HashMap::from([
            (11, Proc { tty: "/dev/ttys004".into(), args: "claude --resume".into(), term_program: Some("iTerm.app".into()), lc_terminal: None, child: false }),
            (12, Proc { tty: String::new(), args: "/x/claude --output-format stream-json".into(), term_program: None, lc_terminal: None, child: false }),
            // 13 is gone; 14's pid now belongs to another program.
            (14, Proc { tty: "/dev/ttys009".into(), args: "/bin/zsh".into(), term_program: None, lc_terminal: None, child: false }),
            (15, Proc { tty: "/dev/ttys010".into(), args: "claude".into(), term_program: Some("Apple_Terminal".into()), lc_terminal: None, child: false }),
        ]);
        (home, procs)
    }

    #[test]
    fn a_claude_app_session_runs_the_channel_but_takes_nothing_through_it() {
        // As found: the app starts Claude Code without --channels; this plugin's channel runs
        // under it all the same (and says it carries messages), but Claude Code drops them.
        let (home, _) = home_with_sessions("app-channel");
        let asks = home.join("asks");
        crate::relay::mark_channel(&asks, 12, std::process::id());
        let app_args = "/Users/me/Library/Application Support/Claude/claude-code/claude --output-format stream-json --verbose --input-format stream-json --resume=bbbb-2";
        let procs = |flags: &'static str| move |_: &[u32]| HashMap::from([
            (12, Proc { tty: String::new(), args: format!("{app_args}{flags}"), term_program: Some("claude-desktop".into()), lc_terminal: None, child: false })]);
        let sessions = local(&home, &asks, procs(""));
        let app = sessions.iter().find(|s| s.id == "bbbb-2").unwrap();
        assert_eq!((app.place.as_str(), app.channel), ("app", false), "its channel runs, but is not switched on");
        let why = view_only(app).unwrap();
        assert!(why.contains("without channels") && why.contains("SendMessage") && !why.contains("without this plugin's channel"), "{why}");
        assert!(send(&sessions, &asks, "bbbb-2", "hello").unwrap_err().contains("without channels"));
        assert!(!asks.join("say").exists(), "nothing was left for a channel that would drop it");
        // Started with the channel switched on, the same session takes a message through it.
        let sessions = local(&home, &asks, procs(" --channels plugin:claude-relay@claude-droid"));
        assert!(sessions[0].channel && view_only(&sessions[0]).is_none());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_home_sessions_own_terminal_is_typed_into() {
        let process = Proc { tty: "/dev/ttys020".into(), args: "/x/claude".into(), term_program: Some("DroidEars".into()), lc_terminal: None, child: false };
        assert_eq!(place_of(&process, Some("cli")), "droid");
        assert_eq!(place_of(&Proc { tty: String::new(), ..process.clone() }, Some("cli")), "terminal", "no terminal device: nothing to type into");
        let session = Session { place: "droid".into(), tty: "/dev/ttys020".into(), status: "idle".into(), ..Default::default() };
        assert_eq!(why_not(&session, &[]), None);
        // Without the app that runs it, nothing is typed, and it says so.
        let asks = folder("droid-send").join("asks");
        let session = Session { id: "h".into(), ..session };
        assert!(send(&[session], &asks, "h", "hi").unwrap_err().contains("Droid Ears did not take it"));
        // Found by the process Droid Ears noted, also where `ps` tells no environment; a
        // Claude on another device with that number is not it.
        let data = asks.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(asks.join("started")).unwrap();
        std::fs::write(asks.join("started/77.json"), r#"{"id":"home-1","cwd":"/Users/me/home","status":"idle","at":1}"#).unwrap();
        crate::terminal::note(&data, Some(crate::terminal::Noted { pid: 77, tty: "/dev/ttys020".into() }));
        let plain = |tty: &str| { let tty = tty.to_string(); move |_: &[u32]| HashMap::from([(77, Proc { tty: tty.clone(), args: "/x/claude".into(), ..Default::default() })]) };
        let found = local(&data, &asks, plain("/dev/ttys020"));
        assert_eq!(found.iter().map(|s| (s.id.as_str(), s.place.as_str())).collect::<Vec<_>>(), [("home-1", "droid")]);
        assert_eq!(local(&data, &asks, plain("/dev/ttys021"))[0].place, "terminal");
        crate::terminal::note(&data, None);
        assert_eq!(local(&data, &asks, plain("/dev/ttys020"))[0].place, "terminal");
    }

    #[test]
    fn running_sessions_are_found_with_where_they_run() {
        let (home, procs) = home_with_sessions("local");
        std::fs::write(home.join(".claude-work/sessions/15.json"),
            r#"{"pid":15,"sessionId":"eeee-5","cwd":"/work/site","entrypoint":"cli","status":"idle","startedAt":2000}"#).unwrap();
        let sessions = local(&home, &home.join("asks"), procs);
        assert_eq!(sessions.iter().map(|s| (s.pid, s.place.as_str())).collect::<Vec<_>>(), vec![(12, "app"), (11, "iterm"), (15, "terminal")],
                   "the one heard from last first; gone ones left out");
        let iterm = &sessions[1];
        assert_eq!((iterm.info.title.as_str(), iterm.info.profile.as_str(), iterm.tty.as_str()), ("Session 11", "work", "/dev/ttys004"));
        assert_eq!((iterm.info.model.as_str(), iterm.info.branch.as_str()), ("Opus 5.5", "feature/login"));
        assert!(iterm.transcript.ends_with("aaaa-1.jsonl"));
        assert_eq!(recent(&iterm.transcript, 1)[0].text, "Good. Ship it.");
        assert_eq!(sessions[0].transcript, "", "no record yet is no record");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// What was seen on a real Mac: Claude Code 2.1 started in a new iTerm2 tab, at its first
    /// prompt, with a key file in `sessions/` but no `PID.json`, for many minutes.
    #[test]
    fn a_brand_new_session_without_a_record_is_found_by_its_hooks_mark() {
        let home = folder("brand-new");
        let config = home.join(".claude");
        std::fs::create_dir_all(config.join("sessions")).unwrap();
        std::fs::write(config.join("sessions/31.0a1b.key"), "secret").unwrap();
        let asks = home.join("asks");
        let procs = |_: &[u32]| HashMap::from([
            (31, Proc { tty: "/dev/ttys001".into(), args: "/Users/me/.nvm/versions/node/v24/bin/claude".into(),
                        term_program: Some("iTerm.app".into()), lc_terminal: Some("iTerm2".into()), child: false }),
            (32, Proc { tty: "/dev/ttys001".into(), args: "/Applications/Droid Ears.app/Contents/Resources/plugin-relay/bin/claude-relay channel".into(),
                        term_program: Some("iTerm.app".into()), lc_terminal: None, child: false }),
        ]);
        assert!(local(&home, &asks, procs).is_empty(), "no record, no mark: nothing to find it by");

        let id = "7706b3b0-3f16-4f6b-963c-12c364d903f9";
        let transcript = config.join(format!("projects/-work-shop/{id}.jsonl")).to_string_lossy().into_owned();
        mark_started(&asks, 31, &Started { id: id.into(), cwd: "/work/shop".into(), transcript: transcript.clone(), status: "idle".into(), at: 1000.0 }).unwrap();
        let sessions = local(&home, &asks, procs);
        assert_eq!(sessions.len(), 1);
        let new = &sessions[0];
        assert_eq!((new.id.as_str(), new.pid, new.place.as_str(), new.tty.as_str(), new.status.as_str()), (id, 31, "iterm", "/dev/ttys001", "idle"));
        assert_eq!((new.info.cwd.as_str(), new.info.profile.as_str(), new.transcript.as_str(), new.updated), ("/work/shop", "", "", 1000.0),
                   "no conversation yet: no record to read");
        assert_eq!(why_not(new, &[]), None, "at its first prompt it takes a message");

        // Its first prompt went in: busy until the turn ends. Then the record is there.
        mark_started(&asks, 31, &Started { status: "busy".into(), ..started_of(&asks, 31).unwrap() }).unwrap();
        assert!(why_not(&local(&home, &asks, procs)[0], &[]).unwrap().contains("working"));
        std::fs::create_dir_all(config.join("projects/-work-shop")).unwrap();
        std::fs::write(&transcript, record()).unwrap();
        let read = &local(&home, &asks, procs)[0];
        assert_eq!((read.transcript.as_str(), read.info.model.as_str()), (transcript.as_str(), "Opus 5.5"));

        // Once Claude Code keeps a record, the record counts; where it says no status yet,
        // the mark's is taken.
        std::fs::write(config.join("sessions/31.json"), serde_json::json!({"pid": 31, "sessionId": id, "cwd": "/work/shop", "name": "Shop",
            "entrypoint": "cli", "startedAt": 2_000_000}).to_string()).unwrap();
        let sessions = local(&home, &asks, procs);
        assert_eq!(sessions.len(), 1, "one session, not two");
        assert_eq!((sessions[0].info.title.as_str(), sessions[0].status.as_str()), ("Shop", "busy"));

        // A mark of a process that is gone goes.
        mark_started(&asks, 4_000_001, &Started { id: "gone-1".into(), status: "idle".into(), ..Default::default() }).unwrap();
        assert!(local(&home, &asks, procs).iter().all(|s| s.id != "gone-1"));
        assert_eq!(started_of(&asks, 4_000_001), None);
        forget_started(&asks, 31);
        assert_eq!(started_of(&asks, 31), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// What was seen on a real Mac: a session started from a phone in an iTerm2 that had been
    /// opened from inside a Claude Code session. Its tab passed on CLAUDE_CODE_CHILD_SESSION,
    /// so Claude Code wrote no record at all (the hooks named one that never came), and the
    /// phone showed "Nothing said yet, or still loading…" for good. It must say why instead,
    /// and a message is not typed into a session whose answer could never be read.
    #[test]
    fn a_session_that_keeps_no_record_says_so_instead_of_staying_empty() {
        assert!(child_session(Some("1")) && child_session(Some("true")));
        assert!(!child_session(None) && !child_session(Some("")) && !child_session(Some("0")) && !child_session(Some("false")));

        let home = folder("unrecorded");
        let config = home.join(".claude");
        std::fs::create_dir_all(config.join("sessions")).unwrap();
        let asks = home.join("asks");
        let id = "f1a17213-7452-45c2-ba08-f2a1bddbddf9";
        let transcript = config.join(format!("projects/-work/{id}.jsonl")).to_string_lossy().into_owned();
        mark_started(&asks, 31, &Started { id: id.into(), cwd: "/work/shop".into(), transcript: transcript.clone(), status: "idle".into(), at: 1000.0 }).unwrap();
        let iterm = |child: bool| move |_: &[u32]| HashMap::from([(31, Proc { tty: "/dev/ttys002".into(), args: "/Users/me/.nvm/versions/node/v24/bin/claude".into(),
                                                                       term_program: Some("iTerm.app".into()), lc_terminal: None, child })]);
        let session = &local(&home, &asks, iterm(true))[0];
        assert!(session.unrecorded, "a part of another session, with no record: unrecorded");
        assert_eq!(view_only(session).as_deref(), Some(UNRECORDED));
        assert_eq!(why_not(session, &[]).as_deref(), Some(UNRECORDED));

        // The same session in a clean environment is only new: no record yet, and it takes a message.
        let session = &local(&home, &asks, iterm(false))[0];
        assert!(!session.unrecorded);
        assert_eq!(view_only(session), None);

        // A record that is there after all is read, whatever the environment says.
        std::fs::create_dir_all(config.join("projects/-work")).unwrap();
        std::fs::write(&transcript, record()).unwrap();
        let session = &local(&home, &asks, iterm(true))[0];
        assert!(!session.unrecorded);
        assert_eq!(recent(&session.transcript, 1)[0].text, "Good. Ship it.");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A session started from a phone: found by the hooks' mark, then (its first prompt in)
    /// by Claude Code's record, which may name it by another id. What is said in it can be
    /// read all along, busy or not, and it is never view only.
    #[test]
    fn a_new_sessions_conversation_is_read_while_it_works_also_under_a_new_id() {
        let home = folder("new-id");
        let config = home.join(".claude");
        std::fs::create_dir_all(config.join("sessions")).unwrap();
        std::fs::create_dir_all(config.join("projects/-work-shop")).unwrap();
        let asks = home.join("asks");
        let procs = |_: &[u32]| HashMap::from([(31, Proc { tty: "/dev/ttys001".into(), args: "/Users/me/.nvm/versions/node/v24/bin/claude".into(),
                                                           term_program: Some("iTerm.app".into()), lc_terminal: Some("iTerm2".into()), child: false })]);
        let (first, second) = ("7706b3b0-3f16-4f6b-963c-12c364d903f9", "8817c4c1-4a27-4c7d-a74d-23d475e014a0");
        let record_of = |id: &str| config.join(format!("projects/-work-shop/{id}.jsonl"));
        mark_started(&asks, 31, &Started { id: first.into(), cwd: "/work/shop".into(), transcript: record_of(first).to_string_lossy().into_owned(),
                                           status: "busy".into(), at: 1000.0 }).unwrap();
        std::fs::write(record_of(first), r#"{"type":"user","message":{"role":"user","content":"Look at the logs."}}"#).unwrap();
        let busy = &local(&home, &asks, procs)[0];
        assert_eq!(recent(&busy.transcript, 5).iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Look at the logs."], "read while it works");
        assert_eq!(view_only(busy), None, "busy is not view only");
        assert!(why_not(busy, &[]).unwrap().contains("working"), "but nothing is typed into it now");

        std::fs::write(record_of(second), record()).unwrap();
        std::fs::write(config.join("sessions/31.json"), serde_json::json!({"pid": 31, "sessionId": second, "cwd": "/work/shop",
            "entrypoint": "cli", "status": "busy", "startedAt": 2_000_000}).to_string()).unwrap();
        let sessions = local(&home, &asks, procs);
        assert_eq!(sessions.iter().map(|s| (s.id.as_str(), s.place.as_str())).collect::<Vec<_>>(), [(second, "iterm")], "one session, by its new id");
        assert_eq!(recent(&sessions[0].transcript, 1)[0].text, "Good. Ship it.");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn only_an_idle_session_in_iterm_that_waits_for_nothing_takes_a_message() {
        let (home, procs) = home_with_sessions("send");
        let sessions = local(&home, &home.join("asks"), procs);
        let (app, iterm) = (&sessions[0], &sessions[1]);
        assert!(!app.channel && !iterm.channel, "neither was started with the channel");
        assert_eq!(why_not(iterm, &[]), None);
        assert!(why_not(app, &[]).unwrap().contains("Claude app"));
        let terminal = Session { place: "terminal".into(), ..iterm.clone() };
        assert!(why_not(&terminal, &[]).unwrap().contains("iTerm2"));
        let busy = Session { status: "busy".into(), ..iterm.clone() };
        assert!(why_not(&busy, &[]).unwrap().contains("working"));
        let unknown = Session { status: String::new(), ..iterm.clone() };
        assert!(why_not(&unknown, &[]).is_some(), "not known to be idle is not idle");
        let away = Session { info: SessionInfo { computer: "Mac mini".into(), ..Default::default() }, ..iterm.clone() };
        // In a tab there, told by a Droid Link that does not say it takes a message (too old).
        assert!(why_not(&away, &[]).unwrap().contains("Update Droid Link on Mac mini"), "{:?}", why_not(&away, &[]));
        // Its Droid Link says it takes one: typed there, only while it is idle.
        let away_typed = Session { takes: true, ..away.clone() };
        assert_eq!(why_not(&away_typed, &[]), None);
        assert!(why_not(&Session { status: "busy".into(), ..away_typed.clone() }, &[]).unwrap().contains("working"));
        assert_eq!(view_only(&Session { status: "busy".into(), ..away_typed.clone() }), None, "it can, once idle");
        // In the Claude app there: view only, and says why.
        let away_app = Session { place: "app".into(), ..away.clone() };
        assert!(why_not(&away_app, &[]).unwrap().starts_with("On Mac mini, in the Claude app"));
        // With a channel there it takes a message, whatever it is doing; nothing is typed.
        let away_channel = Session { channel: true, status: "busy".into(), ..away.clone() };
        assert_eq!(why_not(&away_channel, &[]), None);
        let ask = Ask { id: "typed-11-5".into(), kind: Kind::Permission, pid: 11, at: 0.0, place: String::new(), questions: vec![], session: Default::default(),
                        remote: false, tool: "Bash".into(), detail: "ls".into(), terminal: "iterm".into(), tty: "/dev/ttys004".into(), transcript: String::new(), call: String::new() };
        assert!(why_not(iterm, std::slice::from_ref(&ask)).unwrap().contains("answer"));
        let other = Ask { id: "typed-110-5".into(), ..ask };
        assert_eq!(why_not(iterm, &[other]), None, "another session's question does not stand in the way");
        // Started with the channel, and the channel runs: a message goes there, busy or not,
        // wherever the session runs. Its channel takes it.
        let with_channel = Session { channel: true, status: "busy".into(), ..app.clone() };
        assert_eq!(why_not(&with_channel, &[]), None);
        let asks = home.join("asks");
        let taking = { let asks = asks.clone(); std::thread::spawn(move || {
            for _ in 0..40 {
                let got = take_messages(&asks, 12);
                if !got.is_empty() { return got }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            vec![]
        }) };
        assert_eq!(send(std::slice::from_ref(&with_channel), &asks, "bbbb-2", " two\nlines "), Ok(()));
        assert_eq!(taking.join().unwrap(), vec!["two\nlines".to_string()]);
        leave_message(&asks, 120, "for another session", 1.0).unwrap();
        assert!(take_messages(&asks, 12).is_empty(), "a channel takes only its own session's");
        // Nothing is typed for what cannot be sent.
        assert_eq!(send(&sessions, &asks, "aaaa-1", " \n "), Err("There is nothing to send.".into()));
        assert!(send(&sessions, &asks, "zzzz-9", "hello").unwrap_err().contains("no longer running"));
        assert!(send(&sessions, &asks, "bbbb-2", "hello").unwrap_err().contains("Claude app"));
        assert_eq!(typed_text("  two\nlines\tand \u{1b}[A a key \r\n"), "two lines and [A a key");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn another_computers_report_is_kept_until_it_goes_stale() {
        let home = folder("remote");
        let session = |id: &str| Session { id: id.into(), pid: 7, tty: "/dev/ttys001".into(), transcript: "/work/record.jsonl".into(),
                                           status: "idle".into(), place: "iterm".into(), ..Default::default() };
        store_report(&home, "ab12", "Mac mini", vec![session("s-1"), session("s-2"), session("../x")], 100.0).unwrap();
        let line = Line { user: false, text: "Done.".into(), at: String::new(), lenses: String::new() };
        store_lines(&home, "ab12", "s-1", std::slice::from_ref(&line)).unwrap();
        store_lines(&home, "ab12", "s-2", std::slice::from_ref(&line)).unwrap();
        assert!(store_lines(&home, "ab12", "../x", &[]).is_err() && store_report(&home, "../k", "x", vec![], 0.0).is_err());
        let reports = remote(&home, 110.0);
        assert_eq!(reports.len(), 1);
        let (key, report) = &reports[0];
        assert_eq!((key.as_str(), report.computer.as_str(), report.sessions.len()), ("ab12", "Mac mini", 2));
        assert_eq!((report.sessions[0].info.computer.as_str(), report.sessions[0].tty.as_str(), report.sessions[0].transcript.as_str()), ("Mac mini", "", ""));
        // Told by a Droid Link that does not say whether it takes a message: an older one.
        assert!(why_not(&report.sessions[0], &[]).unwrap().contains("Update Droid Link on Mac mini"));
        // What a computer tells of its sessions says which take a message there.
        assert!(for_report(&session("s-1")).takes && !for_report(&Session { place: "app".into(), ..session("s-1") }).takes);
        assert!(!for_report(&Session { info: SessionInfo { computer: "Mac mini".into(), ..Default::default() }, ..session("s-1") }).takes,
                "only of its own sessions");
        assert_eq!(remote_lines(&home, "ab12", "s-1"), vec![line]);
        assert!(remote_lines(&home, "ab12", "../x").is_empty());
        // A session that ended there: its lines go with the next report.
        store_report(&home, "ab12", "Mac mini", vec![session("s-1")], 120.0).unwrap();
        assert!(remote_lines(&home, "ab12", "s-2").is_empty() && !remote_lines(&home, "ab12", "s-1").is_empty());
        // The computer stopped reporting.
        assert!(remote(&home, 120.0 + STALE_AFTER + 1.0).is_empty());
        assert!(remote_lines(&home, "ab12", "s-1").is_empty());
        assert!(!watched(&home));
        watch(&home);
        assert!(watched(&home));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn long_answers_are_cut_to_fit_one_message() {
        let lines = vec![Line { user: false, text: "é".repeat(30_000), at: String::new(), lenses: String::new() }, Line { user: true, text: "short".into(), at: String::new(), lenses: String::new() }];
        let cut = fitted(&lines, 60_000);
        assert!(serde_json::to_string(&cut).unwrap().len() <= 60_000);
        assert!(cut[0].text.starts_with('…') && cut[0].text.ends_with('é'));
        assert_eq!(cut[1].text, "short");
        assert_eq!(fitted(&lines[1..], 60_000), lines[1..].to_vec());
    }

    #[test]
    fn the_environment_names_the_terminal() {
        let environment = "claude --resume TERM_PROGRAM=iTerm.app LC_TERMINAL=iTerm2 HOME=/x";
        assert_eq!(variable(environment, "TERM_PROGRAM").as_deref(), Some("iTerm.app"));
        assert_eq!(variable(environment, "LC_TERMINAL").as_deref(), Some("iTerm2"));
        assert_eq!(variable(environment, "TERM"), None);
        assert!(ps_procs(&[]).is_empty());
        let me = ps_procs(&[std::process::id()]);
        assert!(me.get(&std::process::id()).is_some_and(|p| !p.args.is_empty()), "ps is asked about a running process");
    }

    #[test]
    fn what_ps_said_is_shared_for_a_few_seconds_and_a_new_process_is_looked_up_at_once() {
        use std::cell::RefCell;
        use std::time::{Duration, Instant};
        let asked: RefCell<Vec<Vec<u32>>> = RefCell::new(vec![]);
        // 5 started a moment ago; 3 is not running.
        let ps = |pids: &[u32]| -> Option<HashMap<u32, (Proc, f64)>> {
            asked.borrow_mut().push(pids.to_vec());
            Some(pids.iter().filter(|p| **p != 3).map(|p| (*p, (Proc { args: format!("claude {p}"), ..Default::default() }, if *p == 5 { 0.1 } else { 60.0 }))).collect())
        };
        let mut cache = ProcCache::default();
        let start = Instant::now();
        let fresh = Duration::from_secs(5);
        let first = cache.get(&[1, 2, 3], start, fresh, ps);
        assert_eq!(first.len(), 2, "3 is not running");
        // Asked again soon, by anyone: no new `ps`, the same answer, gone ones included.
        assert_eq!(cache.get(&[2, 1, 3], start + Duration::from_secs(2), fresh, ps), first);
        assert_eq!(asked.borrow().len(), 1);
        // A process not seen before is looked up at once, alone.
        assert_eq!(cache.get(&[1, 4], start + Duration::from_secs(3), fresh, ps).len(), 2);
        assert_eq!(asked.borrow().last().unwrap(), &vec![4]);
        // Once it is old, it is asked again.
        cache.get(&[1, 2, 3], start + Duration::from_secs(6), fresh, ps);
        assert_eq!(asked.borrow().last().unwrap(), &vec![1, 2, 3]);
        // One that only just started may still show its parent's arguments: asked again each time.
        assert_eq!(cache.get(&[5], start + Duration::from_secs(6), fresh, ps).len(), 1);
        cache.get(&[5], start + Duration::from_secs(6), fresh, ps);
        assert_eq!(asked.borrow().iter().filter(|a| a.contains(&5)).count(), 2);
        // One that ended since is not taken as running for the rest of the time.
        assert!(cache.get(&[2], start + Duration::from_secs(7), fresh, ps).contains_key(&2));
        cache.forget_ended(|pid| pid != 2);
        let now_gone = |_: &[u32]| -> Option<HashMap<u32, (Proc, f64)>> { Some(HashMap::new()) };
        assert!(cache.get(&[2], start + Duration::from_secs(7), fresh, now_gone).is_empty(), "asked again, and gone");
        assert!(cache.get(&[1], start + Duration::from_secs(7), fresh, now_gone).contains_key(&1), "the others are still known");
        assert_eq!((elapsed_seconds("00:07"), elapsed_seconds("01:02:03"), elapsed_seconds("2-00:00:01")), (Some(7.0), Some(3723.0), Some(172_801.0)));
        // `ps` could not be run: nothing is known, and nothing is kept.
        let mut failing = ProcCache::default();
        assert!(failing.get(&[1], start, fresh, |_| None).is_empty());
        assert_eq!(failing.get(&[1], start, fresh, ps).len(), 1, "asked again at once");
        assert_eq!(ps_procs_now(&[]), Some(HashMap::new()));
    }

    #[test]
    fn a_message_for_another_computer_waits_until_it_is_answered_or_given_up() {
        let home = std::env::temp_dir().join(format!("droid-core-say-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let one = queue_say(&home, "ab12", "s-1", "first", 100.0).unwrap();
        let two = queue_say(&home, "ab12", "s-2", "second", 100.0).unwrap();
        queue_say(&home, "cd34", "s-9", "for another computer", 100.0).unwrap();
        assert!(queue_say(&home, "../x", "s-1", "no", 100.0).is_err());
        assert_eq!(pending_say(&home, "ab12").iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["first", "second"]);
        // Its reports are still read with the outbox beside them.
        store_report(&home, "ab12", "Mac mini", vec![], 100.0).unwrap();
        assert_eq!(remote(&home, 101.0).len(), 1);
        assert_eq!(say_outcome(&home, "ab12", &one), None);
        say_answered(&home, "ab12", &one, "");
        say_answered(&home, "ab12", &two, "That session is no longer running there.");
        assert_eq!(say_outcome(&home, "ab12", &one).as_deref(), Some(""));
        assert_eq!(say_outcome(&home, "ab12", &one), None, "told once");
        assert!(say_outcome(&home, "ab12", &two).unwrap().contains("no longer"));
        assert!(pending_say(&home, "ab12").is_empty());
        // Given up: not handed over later, and a late answer for it is not kept.
        let three = queue_say(&home, "ab12", "s-1", "third", 100.0).unwrap();
        drop_say(&home, "ab12", &three);
        say_answered(&home, "ab12", &three, "");
        assert!(pending_say(&home, "ab12").is_empty() && say_outcome(&home, "ab12", &three).is_none());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn another_computer_that_never_answers_is_given_up_on() {
        let home = std::env::temp_dir().join(format!("droid-core-say-old-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
        let there = Session { id: "s-1".into(), channel: true, ..Default::default() };
        let plain = Session { id: "s-2".into(), ..Default::default() };
        store_report(&home, "ab12", "Mac mini", vec![there, plain], now).unwrap();
        assert!(send_remote(&home, "ab12", "s-2", "hi", now, 0.3).unwrap_err().contains("View only"));
        assert!(send_remote(&home, "zz99", "s-1", "hi", now, 0.3).unwrap_err().contains("no longer tells"));
        assert!(send_remote(&home, "ab12", "s-1", &"x".repeat(LONGEST_SAY + 1), now, 0.3).unwrap_err().contains("too long"));
        let problem = send_remote(&home, "ab12", "s-1", "hi", now, 0.3).unwrap_err();
        assert!(problem.contains("Mac mini did not say it took it"), "{problem}");
        assert!(pending_say(&home, "ab12").is_empty(), "it is not delivered later");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_message_from_the_paired_mac_is_given_as_this_computer_would() {
        let asks = std::env::temp_dir().join(format!("droid-core-deliver-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&asks);
        // Typed into its tab as here: only while it is idle and waits for no answer.
        let busy = Session { id: "s-1".into(), pid: 4_000_001, place: "iterm".into(), tty: "/dev/ttys999".into(), status: "busy".into(), ..Default::default() };
        assert!(deliver(std::slice::from_ref(&busy), &asks, "s-1", "hi").unwrap_err().contains("working"));
        let ask = Ask { id: "typed-4000001-5".into(), kind: Kind::Permission, pid: 4_000_001, at: 0.0, place: String::new(), questions: vec![], session: Default::default(),
                        remote: false, tool: "Bash".into(), detail: "ls".into(), terminal: "iterm".into(), tty: "/dev/ttys999".into(), transcript: String::new(), call: String::new() };
        crate::asks::post(&asks, &ask).unwrap();
        let idle = Session { status: "idle".into(), ..busy.clone() };
        assert!(deliver(std::slice::from_ref(&idle), &asks, "s-1", "hi").unwrap_err().contains("answer"));
        // The Claude app there: refused, with why.
        let app = Session { id: "s-2".into(), place: "app".into(), status: "idle".into(), ..Default::default() };
        assert!(deliver(&[app], &asks, "s-2", "hi").unwrap_err().contains("Claude app"));
        assert!(deliver(&[busy], &asks, "s-0", "hi").unwrap_err().contains("no longer running"));
        assert!(!asks.join("say").exists(), "nothing was left for a channel");
        let _ = std::fs::remove_dir_all(&asks);
    }

    #[test]
    fn subagents_are_counted_up_and_down_and_never_below_none() {
        let asks = folder("agents-count");
        assert_eq!(agents_of(&asks, 7, 100.0), (0, 0.0));
        agent_started(&asks, 7, "a1", 100.0);
        agent_started(&asks, 7, "a2", 101.0);
        assert_eq!(agents_of(&asks, 7, 102.0), (2, 101.0));
        agent_done(&asks, 7, "a1", 103.0);
        assert_eq!(agents_of(&asks, 7, 104.0), (1, 103.0));
        agent_done(&asks, 7, "a2", 105.0);
        agent_done(&asks, 7, "a2", 106.0);
        agent_done(&asks, 7, "never-started", 106.0);
        assert_eq!(agents_of(&asks, 7, 107.0).0, 0, "a stop too many counts nothing");
        // The stop's hook ran before the start's: it never counts.
        agent_started(&asks, 7, "never-started", 108.0);
        assert_eq!(agents_of(&asks, 7, 109.0).0, 0);
        // Without ids: paired oldest first, still never below none.
        agent_started(&asks, 7, "", 110.0);
        agent_started(&asks, 7, "", 111.0);
        assert_eq!(agents_of(&asks, 7, 112.0).0, 2);
        for _ in 0..3 { agent_done(&asks, 7, "", 113.0) }
        assert_eq!(agents_of(&asks, 7, 114.0).0, 0);
        // A session of another process is apart; a session's start or end forgets them.
        agent_started(&asks, 8, "b1", 120.0);
        agent_started(&asks, 7, "a3", 120.0);
        forget_agents(&asks, 7);
        assert_eq!((agents_of(&asks, 7, 121.0).0, agents_of(&asks, 8, 121.0).0), (0, 1));
        // A stop that never came does not keep it working for ever.
        assert_eq!(agents_of(&asks, 8, 120.0 + AGENTS_FORGOTTEN_AFTER + 1.0).0, 0);
        assert_eq!(agents_of(&asks, 8, 121.0).0, 0, "and its file is gone");
        let _ = std::fs::remove_dir_all(&asks);
    }

    #[test]
    fn a_session_with_subagents_running_works_after_its_turn_and_not_once_its_process_is_gone() {
        let home = folder("agents-session");
        std::fs::create_dir_all(home.join(".claude/sessions")).unwrap();
        let asks = home.join("asks");
        let me = std::process::id();
        let procs = move |_: &[u32]| HashMap::from([(me, Proc { tty: "/dev/ttys001".into(), args: "claude".into(),
                                                               term_program: Some("iTerm.app".into()), lc_terminal: Some("iTerm2".into()), child: false })]);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
        // Its turn is over (the Stop hook said idle), but a subagent still runs.
        mark_started(&asks, me, &Started { id: "s-1".into(), cwd: "/work/shop".into(), status: "idle".into(), at: now - 60.0, ..Default::default() }).unwrap();
        agent_started(&asks, me, "agent-1", now - 30.0);
        let shown = &local(&home, &asks, procs)[0];
        assert_eq!((shown.status.as_str(), shown.agents), ("busy", 1));
        assert!(why_not(shown, &[]).unwrap().contains("working"));
        // The same through Claude Code's own record, which says idle.
        std::fs::write(home.join(".claude/sessions/1.json"), serde_json::json!({"pid": me, "sessionId": "s-1", "cwd": "/work/shop",
            "entrypoint": "cli", "status": "idle", "updatedAt": (now - 60.0) * 1000.0}).to_string()).unwrap();
        let shown = local(&home, &asks, procs);
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0].status.as_str(), shown[0].agents), ("busy", 1));
        // A report to another computer carries the count; an old one without it reads as none.
        let told: Session = serde_json::from_str(&serde_json::to_string(&for_report(&shown[0])).unwrap()).unwrap();
        assert_eq!(told.agents, 1);
        let old: Session = serde_json::from_str(r#"{"id":"s-1","status":"idle"}"#).unwrap();
        assert_eq!(old.agents, 0);
        // The last one stopped: finished, and finished since then.
        agent_done(&asks, me, "agent-1", now - 5.0);
        let shown = &local(&home, &asks, procs)[0];
        assert_eq!((shown.status.as_str(), shown.agents, shown.updated), ("idle", 0, now - 5.0));
        // The count of a process that is gone goes with it.
        agent_started(&asks, 4_000_001, "agent-2", now);
        local(&home, &asks, procs);
        assert!(!asks.join("agents/4000001").exists());
        let _ = std::fs::remove_dir_all(&home);
    }
}

//! What each session last reported to the home session, and what the home session last asked
//! of it, kept in the data folder (`reports/SESSION_ID.json`) so that one overview
//! (`claude-relay status`, the Attention screens) can say where every session stands without
//! asking any of them.
//!
//! A report is kept when `claude-relay report` hands it on (one sent with Claude Code's
//! SendMessage, or left as the last words of a turn on another computer, never passes here).
//! A request is kept when `claude-relay request` (or `start`) hands it on. The last `KEPT`
//! reports of a session are kept; the file of a session that is gone goes `GONE_KEPT` after
//! it was last written.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The folder in the data folder.
pub const FOLDER: &str = "reports";
/// The reports kept of one session, the newest last.
pub const KEPT: usize = 5;
/// The file of a session that no longer runs goes this long after it was last written.
pub const GONE_KEPT: f64 = 7.0 * 86_400.0;
/// A report kept is cut to this many characters (a report is a few lines).
pub const MOST_TEXT: usize = 8_000;

/// One report, or one request.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Said {
    /// Seconds since 1970.
    pub at: f64,
    /// Of a report: "done", "blocked", "needs a decision" or "working", as far as its text
    /// says (`state_of`); empty: it does not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
    pub text: String,
}

/// What is kept of one session.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub session: String,
    #[serde(default)]
    pub title: String,
    /// Its folder, in full.
    #[serde(default)]
    pub folder: String,
    /// The computer it runs on; empty: this Mac.
    #[serde(default)]
    pub computer: String,
    /// The last request the home session handed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<Said>,
    /// When the home session last asked it for a report; 0: never.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub asked: f64,
    /// Its last reports, the newest last.
    #[serde(default)]
    pub reports: Vec<Said>,
}

fn is_zero(v: &f64) -> bool { *v == 0.0 }

impl Kept {
    /// Its newest report.
    pub fn last(&self) -> Option<&Said> { self.reports.last() }
    /// When anything of it was last written.
    pub fn touched(&self) -> f64 {
        self.reports.iter().map(|r| r.at).chain(self.request.iter().map(|r| r.at)).chain([self.asked]).fold(0.0, f64::max)
    }
}

/// The session a report or a request is of, as it is kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who { pub id: String, pub title: String, pub folder: String, pub computer: String }

impl Who {
    pub fn of(session: &crate::sessions::Session) -> Who {
        Who { id: session.id.clone(), title: session.info.title.clone(), folder: session.info.cwd.clone(), computer: session.info.computer.clone() }
    }
}

pub fn folder(data: &Path) -> PathBuf { data.join(FOLDER) }

fn file(data: &Path, id: &str) -> Option<PathBuf> {
    crate::sessions::safe(id).then(|| folder(data).join(format!("{id}.json")))
}

/// Held while a file is read and written: the folder itself is locked.
struct Held(Option<std::fs::File>);
impl Drop for Held {
    fn drop(&mut self) {
        use std::os::unix::io::AsRawFd;
        if let Some(f) = &self.0 { unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_UN) }; }
    }
}
fn hold(dir: &Path) -> Held {
    use std::os::unix::io::AsRawFd;
    let file = std::fs::File::open(dir).ok();
    if let Some(f) = &file { unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) }; }
    Held(file)
}

/// What is kept of one session; None: nothing (or its file cannot be read).
pub fn load(data: &Path, id: &str) -> Option<Kept> {
    serde_json::from_slice(&std::fs::read(file(data, id)?).ok()?).ok()
}

/// What is kept of every session, the one written last first. Nothing is changed.
pub fn all(data: &Path) -> Vec<Kept> {
    let mut list: Vec<Kept> = std::fs::read_dir(folder(data)).into_iter().flatten().flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let id = name.strip_suffix(".json").filter(|id| crate::sessions::safe(id))?;
            load(data, id).filter(|k| k.session == id)
        }).collect();
    list.sort_by(|a, b| b.touched().total_cmp(&a.touched()));
    list
}

/// Read, change and write one session's file (made when there is none), held against the
/// others meanwhile; then the files of sessions gone long ago go (`live`: the ids that run).
fn change(data: &Path, who: &Who, now: f64, live: &[String], f: impl FnOnce(&mut Kept)) -> std::io::Result<()> {
    let Some(path) = file(data, &who.id) else { return Err(std::io::Error::other("not a session id")) };
    let dir = folder(data);
    std::fs::create_dir_all(&dir)?;
    let _held = hold(&dir);
    let mut kept = load(data, &who.id).unwrap_or_else(|| Kept { session: who.id.clone(), ..Default::default() });
    // What is known of it now wins over what was known before; nothing known keeps that.
    for (mine, now_known) in [(&mut kept.title, &who.title), (&mut kept.folder, &who.folder), (&mut kept.computer, &who.computer)] {
        if !now_known.is_empty() { *mine = now_known.clone() }
    }
    f(&mut kept);
    let beside = dir.join(format!("{}.json.new{}", who.id, std::process::id()));
    std::fs::write(&beside, serde_json::to_vec_pretty(&kept).map_err(std::io::Error::other)?)?;
    std::fs::rename(&beside, &path)?;
    prune_held(data, live, now);
    Ok(())
}

/// Keep a report of `who`: the last `KEPT` stay.
pub fn keep_report(data: &Path, who: &Who, text: &str, now: f64, live: &[String]) -> std::io::Result<()> {
    let text: String = text.trim().chars().take(MOST_TEXT).collect();
    if text.is_empty() { return Ok(()) }
    change(data, who, now, live, |kept| {
        kept.reports.push(Said { at: now, state: state_of(&text).to_string(), text });
        let extra = kept.reports.len().saturating_sub(KEPT);
        kept.reports.drain(..extra);
    })
}

/// Keep the request the home session handed `who`: what it is on now.
pub fn keep_request(data: &Path, who: &Who, text: &str, now: f64, live: &[String]) -> std::io::Result<()> {
    let text: String = text.trim().chars().take(MOST_TEXT).collect();
    if text.is_empty() { return Ok(()) }
    change(data, who, now, live, |kept| kept.request = Some(Said { at: now, state: String::new(), text }))
}

/// Keep that the home session asked `who` for a report.
pub fn keep_asked(data: &Path, who: &Who, now: f64, live: &[String]) -> std::io::Result<()> {
    change(data, who, now, live, |kept| kept.asked = now)
}

/// The files of sessions that no longer run (not in `live`) and were last written more than
/// `GONE_KEPT` ago go, and so do files that cannot be read and are as old, and what a write
/// cut short left beside them.
pub fn prune(data: &Path, live: &[String], now: f64) {
    let dir = folder(data);
    if !dir.is_dir() { return }
    let _held = hold(&dir);
    prune_held(data, live, now)
}

fn prune_held(data: &Path, live: &[String], now: f64) {
    for entry in std::fs::read_dir(folder(data)).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let modified = entry.metadata().ok().and_then(|m| m.modified().ok())
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64());
        let gone = match name.strip_suffix(".json").filter(|id| crate::sessions::safe(id)) {
            Some(id) if live.iter().any(|l| l == id) => false,
            Some(id) => load(data, id).map_or(modified, |k| k.touched()) < now - GONE_KEPT,
            None => name.contains(".json.new") && modified < now - 3600.0,
        };
        if gone { let _ = std::fs::remove_file(entry.path()); }
    }
}

/// What state a report says its session is in: "needs a decision", "blocked", "working" or
/// "done"; empty when it does not say. A line that names the state ("State: blocked",
/// "**Status** — done") decides; else a few words that cannot mean anything else.
pub fn state_of(text: &str) -> &'static str {
    let lower = text.to_lowercase();
    let pick = |words: &str| -> &'static str {
        let has = |w: &str| words.contains(w);
        if has("needs a decision") || has("needs decision") || has("decision needed") || has("needs your decision") || has("waiting for a decision")
            || has("needs a choice") || has("awaiting decision") { "needs a decision" }
        else if has("blocked") || has("stuck") { "blocked" }
        else if has("in progress") || has("working") || has("ongoing") || has("not done yet") || has("partly done") { "working" }
        else if has("done") || has("complete") || has("finished") || has("merged") || has("shipped") { "done" }
        else { "" }
    };
    for line in lower.lines() {
        let line = line.trim().trim_start_matches(['-', '*', '#', ' ', '>']).replace(['*', '_', '`'], "");
        for key in ["state", "status"] {
            let Some(rest) = line.strip_prefix(key) else { continue };
            let rest = rest.trim_start();
            let Some(rest) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('—')).or_else(|| rest.strip_prefix('-')).or_else(|| rest.strip_prefix('=')) else { continue };
            let said = pick(rest);
            if !said.is_empty() { return said }
        }
    }
    // Without a line that says it: only words that say it whatever stands around them.
    if ["needs a decision", "needs your decision", "decision needed", "waiting for your decision"].iter().any(|w| lower.contains(w)) { return "needs a decision" }
    if ["is blocked", "i'm blocked", "i am blocked", "blocked on", "blocked by"].iter().any(|w| lower.contains(w)) { return "blocked" }
    ""
}

/// The first line that says something, without the marks of Markdown and without a label
/// that only says what it is ("Report:", "Summary:"), cut to `most` characters.
pub fn first_line(text: &str, most: usize) -> String {
    let line = text.lines()
        .map(|l| l.trim().trim_start_matches(['#', '>', '-', '*', ' ']).replace(['*', '`'], "").trim().to_string())
        .find(|l| !l.is_empty() && !l.starts_with("[") && !l.chars().all(|c| !c.is_alphanumeric()))
        .unwrap_or_default();
    let lower = line.to_lowercase();
    let line = ["report:", "summary:", "status report:", "report for home:"].iter()
        .find(|label| lower.starts_with(*label)).map(|label| line[label.len()..].trim().to_string())
        .filter(|rest| !rest.is_empty()).unwrap_or(line);
    short(&line, most)
}

/// One line, at most `most` characters, "…" where it was cut.
pub fn short(text: &str, most: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= most { return flat }
    let mut cut: String = flat.chars().take(most.saturating_sub(1)).collect();
    // At the end of a word, when one ends in the second half.
    if let Some(space) = cut.rfind(' ') { if space > cut.len() / 2 { cut.truncate(space) } }
    format!("{}…", cut.trim_end_matches([' ', ',', ';', ':', '.']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("reports-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn who(id: &str) -> Who { Who { id: id.into(), title: "Fix the login".into(), folder: "/Users/me/work/shop".into(), computer: String::new() } }

    #[test]
    fn the_last_five_reports_of_a_session_are_kept_with_its_request() {
        let data = scratch("keep");
        let live = vec!["s-1".to_string()];
        keep_request(&data, &who("s-1"), "  Fix the redirect after login  ", 100.0, &live).unwrap();
        for n in 1..=7 { keep_report(&data, &who("s-1"), &format!("Report {n}\nState: done"), 100.0 + n as f64, &live).unwrap() }
        let kept = load(&data, "s-1").unwrap();
        assert_eq!(kept.reports.len(), KEPT);
        assert_eq!(kept.reports.first().unwrap().text, "Report 3\nState: done");
        assert_eq!(kept.last().unwrap().text, "Report 7\nState: done");
        assert_eq!(kept.last().unwrap().state, "done");
        assert_eq!(kept.request.as_ref().unwrap().text, "Fix the redirect after login");
        assert_eq!((kept.title.as_str(), kept.folder.as_str(), kept.touched()), ("Fix the login", "/Users/me/work/shop", 107.0));
        // Asked for a report: kept beside them; a title not known now keeps the one before.
        keep_asked(&data, &Who { title: String::new(), ..who("s-1") }, 200.0, &live).unwrap();
        let kept = load(&data, "s-1").unwrap();
        assert_eq!((kept.asked, kept.title.as_str(), kept.reports.len()), (200.0, "Fix the login", KEPT));
        // Empty text keeps nothing; an id that could leave the folder is refused.
        keep_report(&data, &who("s-2"), "  ", 1.0, &live).unwrap();
        assert!(load(&data, "s-2").is_none());
        assert!(keep_report(&data, &who("../x"), "hi", 1.0, &live).is_err());
        assert_eq!(all(&data).len(), 1);
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn sessions_gone_more_than_a_week_go_and_running_ones_stay() {
        let data = scratch("prune");
        let day = 86_400.0;
        let now = 100.0 * day;
        keep_report(&data, &who("old-gone"), "old", now - 8.0 * day, &[]).unwrap();
        keep_report(&data, &who("old-live"), "old but running", now - 30.0 * day, &[]).unwrap();
        keep_report(&data, &who("recent"), "recent", now - 2.0 * day, &["old-live".to_string()]).unwrap();
        std::fs::write(folder(&data).join("notes.txt"), "not ours").unwrap();
        prune(&data, &["old-live".to_string()], now);
        let ids: Vec<String> = all(&data).into_iter().map(|k| k.session).collect();
        assert_eq!(ids, ["recent", "old-live"], "the newest first");
        assert!(folder(&data).join("notes.txt").exists(), "what is not a session's file stays");
        // A write prunes too.
        keep_report(&data, &who("new"), "new", now + 6.0 * day, &[]).unwrap();
        let ids: Vec<String> = all(&data).into_iter().map(|k| k.session).collect();
        assert_eq!(ids, ["new"]);
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn the_state_is_read_from_what_the_report_says() {
        assert_eq!(state_of("Asked: fix login\nDone: changed the redirect\nState: done\nNext: deploy"), "done");
        assert_eq!(state_of("- **State:** blocked — needs the staging password"), "blocked");
        assert_eq!(state_of("Status — needs a decision: ship now or wait?"), "needs a decision");
        assert_eq!(state_of("STATE: in progress (2 of 5 files)"), "working");
        assert_eq!(state_of("state = finished"), "done");
        // No line that says it: only words that cannot mean anything else.
        assert_eq!(state_of("I changed the redirect. The deploy is blocked on the staging password."), "blocked");
        assert_eq!(state_of("Two ways to go; this needs your decision."), "needs a decision");
        assert_eq!(state_of("What was done: the redirect. Next step: deploy."), "", "\"done\" alone in a sentence says nothing");
        assert_eq!(state_of(""), "");
        // A state line that says nothing known: on to the words.
        assert_eq!(state_of("State: fine\nIt is blocked by CI."), "blocked");
    }

    #[test]
    fn the_first_line_says_something_in_one_short_line() {
        assert_eq!(first_line("\n## Report:\n", 80), "Report:");
        assert_eq!(first_line("**Report:** Fixed the login redirect\nState: done", 80), "Fixed the login redirect");
        assert_eq!(first_line("---\n- Asked: fix the login", 80), "Asked: fix the login");
        assert_eq!(first_line("", 80), "");
        let long = "word ".repeat(40);
        let cut = first_line(&long, 30);
        assert!(cut.ends_with('…') && cut.chars().count() <= 30, "{cut}");
        assert_eq!(short("  a\n  b   c ", 10), "a b c");
        assert_eq!(short("éééééééééé", 5), "éééé…", "cut on characters, never inside one");
    }
}

//! Which Claude Code session something comes from, so that a question or a notice at the top
//! of the screen can say it without looking at the session: its title (the name it has in
//! Claude's sidebar), the folder, the branch, the model and the profile it was started with.
//! All of it is read from what the hook is given and from the session's own record
//! (`transcript_path`), never asked of the network.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionInfo {
    /// The session's title, as Claude names it in the sidebar; empty when it has none yet.
    #[serde(default)]
    pub title: String,
    /// The folder the session works in, in full.
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub branch: String,
    /// As people say it: "Opus 5.5".
    #[serde(default)]
    pub model: String,
    /// The profile, when it is not the default one: "personal" for `~/.claude-personal`.
    #[serde(default)]
    pub profile: String,
    /// The computer the session runs on, when it is not this one ("Mac mini").
    #[serde(default)]
    pub computer: String,
}

impl SessionInfo {
    /// The last part of the folder: "/Users/me/work/shop" → "shop".
    pub fn folder(&self) -> String {
        Path::new(&self.cwd).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// One short line that tells sessions apart: "shop · feature/login · Opus 5.5 · personal",
    /// with the computer first when it is another one. The title is not in it: it is shown
    /// on a line of its own.
    pub fn line(&self) -> String {
        [self.computer.clone(), self.folder(), self.branch.clone(), self.model.clone(), self.profile.clone()]
            .into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

/// "claude-opus-5-5" → "Opus 5.5", "claude-sonnet-4-5-20250929" → "Sonnet 4.5",
/// "claude-fable-5-2[1m]" → "Fable 5.2". Anything else is shown as it is.
pub fn model_name(id: &str) -> String {
    let base = id.split('[').next().unwrap_or(id).trim();
    let Some(rest) = base.strip_prefix("claude-") else { return base.to_string() };
    let mut parts: Vec<&str> = rest.split('-').collect();
    // A date at the end is not part of the name.
    if parts.last().is_some_and(|p| p.len() == 8 && p.chars().all(|c| c.is_ascii_digit())) { parts.pop(); }
    let Some((family, numbers)) = parts.split_first() else { return base.to_string() };
    if numbers.is_empty() || !numbers.iter().all(|n| n.chars().all(|c| c.is_ascii_digit())) { return base.to_string() }
    let mut name = family.chars();
    let family = name.next().map(|c| c.to_uppercase().collect::<String>() + name.as_str()).unwrap_or_default();
    format!("{family} {}", numbers.join("."))
}

/// The profile a session was started with, from its `CLAUDE_CONFIG_DIR`: empty for the
/// default `~/.claude`, else the folder's name without its ".claude-" ("personal").
pub fn profile_name(config_dir: Option<&str>, home: &str) -> String {
    let Some(dir) = config_dir.map(|d| d.trim_end_matches('/')).filter(|d| !d.is_empty()) else { return String::new() };
    if dir == format!("{home}/.claude") { return String::new() }
    let name = Path::new(dir).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    name.strip_prefix(".claude-").or_else(|| name.strip_prefix(".")).unwrap_or(&name).to_string()
}

/// What the end of a session's record says: its latest title, model and branch. Only the
/// last part of the file is read: a long session's record is large, and only the newest
/// lines count.
pub fn from_transcript(text: &str) -> (String, String, String) {
    let (mut title, mut model, mut branch) = (String::new(), String::new(), String::new());
    for line in text.lines().rev() {
        if !title.is_empty() && !model.is_empty() && !branch.is_empty() { break }
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        if title.is_empty() && entry["type"] == "custom-title" {
            title = entry["customTitle"].as_str().unwrap_or("").to_string();
        }
        if model.is_empty() && entry["type"] == "assistant" {
            if let Some(id) = entry["message"]["model"].as_str().filter(|m| !m.is_empty() && !m.starts_with('<')) { model = model_name(id) }
        }
        if branch.is_empty() {
            if let Some(b) = entry["gitBranch"].as_str().filter(|b| !b.is_empty() && *b != "HEAD") { branch = b.to_string() }
        }
    }
    (title, model, branch)
}

fn tail(path: &str, bytes: u64) -> String {
    let Ok(mut file) = std::fs::File::open(path) else { return String::new() };
    let length = file.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = file.seek(SeekFrom::Start(length.saturating_sub(bytes)));
    let mut raw = Vec::new();
    let _ = file.read_to_end(&mut raw);
    String::from_utf8_lossy(&raw).into_owned()
}

/// The branch the folder is on, asked of git itself: for a record that does not name one
/// (a detached checkout says "HEAD"). Empty when it is not a git folder.
fn git_branch(cwd: &str) -> String {
    if cwd.is_empty() { return String::new() }
    std::process::Command::new("git").args(["-C", cwd, "symbolic-ref", "--short", "-q", "HEAD"])
        .stderr(std::process::Stdio::null()).output().ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Everything the hook can say about its session.
pub fn from_hook(input: &Value, config_dir: Option<&str>, home: &str) -> SessionInfo {
    let cwd = input["cwd"].as_str().unwrap_or("").to_string();
    // The newest part first; further back only when it does not name the title and model
    // (a picture or a long tool output can fill the end of the record on its own).
    let (title, model, mut branch) = input["transcript_path"].as_str().map(|path| {
        let mut found = from_transcript(&tail(path, 256 * 1024));
        if found.0.is_empty() || found.1.is_empty() {
            let further = from_transcript(&tail(path, 8 * 1024 * 1024));
            if found.0.is_empty() { found.0 = further.0 }
            if found.1.is_empty() { found.1 = further.1 }
            if found.2.is_empty() { found.2 = further.2 }
        }
        found
    }).unwrap_or_default();
    if branch.is_empty() { branch = git_branch(&cwd) }
    SessionInfo { title, cwd, branch, model, profile: profile_name(config_dir, home), computer: String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_names_are_said_the_way_people_say_them() {
        assert_eq!(model_name("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(model_name("claude-sonnet-4-5-20250929"), "Sonnet 4.5");
        assert_eq!(model_name("claude-fable-5-2[1m]"), "Fable 5.2");
        assert_eq!(model_name("claude-haiku-4-5"), "Haiku 4.5");
        assert_eq!(model_name("claude-3-5-sonnet-20241022"), "claude-3-5-sonnet-20241022", "an older pattern is left as it is");
        assert_eq!(model_name("gpt-x"), "gpt-x");
        assert_eq!(model_name(""), "");
    }

    #[test]
    fn the_profile_is_named_only_when_it_is_not_the_default() {
        assert_eq!(profile_name(None, "/Users/me"), "");
        assert_eq!(profile_name(Some("/Users/me/.claude"), "/Users/me"), "");
        assert_eq!(profile_name(Some("/Users/me/.claude/"), "/Users/me"), "");
        assert_eq!(profile_name(Some("/Users/me/.claude-personal"), "/Users/me"), "personal");
        assert_eq!(profile_name(Some("/Users/me/work/.claudecfg"), "/Users/me"), "claudecfg");
        assert_eq!(profile_name(Some("/opt/team-claude"), "/Users/me"), "team-claude");
    }

    #[test]
    fn the_newest_title_model_and_branch_are_read_from_the_record() {
        let record = [
            r#"{"type":"custom-title","customTitle":"Old name","sessionId":"x"}"#,
            r#"{"type":"assistant","gitBranch":"main","message":{"model":"claude-sonnet-4-5"}}"#,
            r#"not json"#,
            r#"{"type":"user","gitBranch":"feature/login","message":{"role":"user"}}"#,
            r#"{"type":"assistant","gitBranch":"feature/login","message":{"model":"claude-opus-5-5"}}"#,
            r#"{"type":"custom-title","customTitle":"Checkout page","sessionId":"x"}"#,
            r#"{"type":"assistant","gitBranch":"HEAD","message":{"model":"<synthetic>"}}"#,
        ].join("\n");
        assert_eq!(from_transcript(&record), ("Checkout page".into(), "Opus 5.5".into(), "feature/login".into()));
        assert_eq!(from_transcript(""), (String::new(), String::new(), String::new()));
    }

    #[test]
    fn a_hook_without_a_record_still_names_its_folder() {
        let info = from_hook(&serde_json::json!({"cwd": "/nowhere/at/all/shop"}), Some("/Users/me/.claude-work"), "/Users/me");
        assert_eq!((info.folder().as_str(), info.profile.as_str(), info.title.as_str()), ("shop", "work", ""));
        assert_eq!(info.line(), "shop · work");
        let full = SessionInfo { title: "t".into(), cwd: "/a/shop".into(), branch: "main".into(), model: "Opus 5.5".into(), profile: String::new(), computer: String::new() };
        assert_eq!(full.line(), "shop · main · Opus 5.5");
        let remote = SessionInfo { computer: "Mac mini".into(), ..full };
        assert_eq!(remote.line(), "Mac mini · shop · main · Opus 5.5");
    }
}

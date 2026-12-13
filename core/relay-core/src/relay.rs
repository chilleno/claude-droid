//! Permissions in two places at once. A Claude Code session started with this plugin's
//! channel (`--dangerously-load-development-channels plugin:claude-relay@claude-relay`)
//! shows its own permission dialog in the terminal and hands the same request to the
//! channel, `claude-relay channel`; the channel puts it at the notch like any other ask. Whichever is
//! answered first counts: an answer at the notch goes back through the channel, and Claude
//! Code closes its dialog; an answer in the terminal is not told to the channel, so the hooks
//! that follow it (the tool ran, failed, a new prompt, the turn ended) take the ask away.
//!
//! Everything lives in the asks folder, in `relay/`: `CLAUDE.pid` holds the pid of the
//! channel of the Claude Code process CLAUDE, `CLAUDE.hint.json` what the permission hook
//! knew about the request (the channel's own request carries no session).

use crate::asks::{self, Ask};
use crate::session::SessionInfo;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What the permission hook knows that the channel's request does not.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hint {
    pub tool: String,
    pub detail: String,
    pub place: String,
    pub session: SessionInfo,
    pub at: f64,
}

fn folder(dir: &Path) -> PathBuf { dir.join("relay") }

/// Is this command line a Claude Code started with this plugin's channel?
pub fn channel_wanted(args: &str) -> bool {
    let flag = args.contains("--dangerously-load-development-channels") || args.contains("--channels");
    // The relay's plugin carries the channel; before 0.15 the one plugin under the droid's
    // name did, and a session started then still runs with that.
    flag && (args.contains("plugin:claude-relay@") || args.contains("plugin:claude-droid@"))
}

/// Is this command line Claude Code itself? The program is `claude` (the native one, also
/// inside the desktop app), or node running Claude Code's script.
pub fn is_claude(args: &str) -> bool {
    // The program's path may hold spaces ("Application Support"): look for a path ending in
    // "/claude" followed by the end or a space, rather than splitting at the first space.
    let program_is_claude = args == "claude" || args.starts_with("claude ")
        || args.match_indices("/claude").any(|(at, _)| matches!(args[at + 7..].chars().next(), None | Some(' ')));
    program_is_claude || args.contains("@anthropic-ai/claude-code")
}

/// Is this Claude Code driven by an app rather than a person at a terminal: the Claude
/// desktop app, or a program speaking to it in JSON?
pub fn driven_by_an_app(term_program: Option<&str>, args: &str) -> bool {
    term_program == Some("claude-desktop") || args.contains("--output-format stream-json") || args.contains("--input-format stream-json")
}

/// The pid and command line of the closest Claude Code above `pid`, given a way to look up
/// a process's parent and command line.
pub fn claude_above(pid: u32, lookup: impl Fn(u32) -> Option<(u32, String)>) -> Option<(u32, String)> {
    let mut current = pid;
    for _ in 0..12 {
        let (parent, _) = lookup(current)?;
        if parent <= 1 { return None }
        let (_, args) = lookup(parent)?;
        if is_claude(&args) { return Some((parent, args)) }
        current = parent;
    }
    None
}

/// A process's parent and command line, from `ps`.
pub fn ps_lookup(pid: u32) -> Option<(u32, String)> {
    let out = std::process::Command::new("/bin/ps").args(["-o", "ppid=,args=", "-p", &pid.to_string()]).output().ok()?;
    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let (parent, args) = line.split_once(' ').unwrap_or((&line, ""));
    Some((parent.trim().parse().ok()?, args.trim().to_string()))
}

extern "C" { #[link_name = "kill"] fn libc_kill(pid: i32, signal: i32) -> i32; }
pub(crate) fn alive(pid: u32) -> bool { pid > 1 && unsafe { libc_kill(pid as i32, 0) } == 0 }

/// The channel: "I relay for this Claude Code".
pub fn mark_channel(dir: &Path, claude: u32, pid: u32) {
    let _ = std::fs::create_dir_all(folder(dir));
    let _ = std::fs::write(folder(dir).join(format!("{claude}.pid")), pid.to_string());
}
pub fn unmark_channel(dir: &Path, claude: u32) {
    let _ = std::fs::remove_file(folder(dir).join(format!("{claude}.pid")));
    let _ = std::fs::remove_file(folder(dir).join(format!("{claude}.hint.json")));
}

/// The pid of the running channel of this Claude Code, if it has one.
pub fn channel_of(dir: &Path, claude: u32) -> Option<u32> {
    let pid = std::fs::read_to_string(folder(dir).join(format!("{claude}.pid"))).ok()?.trim().parse().ok()?;
    alive(pid).then_some(pid)
}

/// True when some channel runs. Marks of channels that ended without tidying up (killed
/// rather than told to stop) are removed on the way.
pub fn any_channel(dir: &Path) -> bool {
    let mut any = false;
    for entry in std::fs::read_dir(folder(dir)).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(claude) = name.strip_suffix(".pid").and_then(|n| n.parse::<u32>().ok()) else { continue };
        if channel_of(dir, claude).is_some() { any = true } else { unmark_channel(dir, claude) }
    }
    any
}

/// True when anything may be shown in a terminal and at the notch at once (a channel runs,
/// or a typed ask waits): the hooks look further only then.
pub fn anything_shown_twice(dir: &Path) -> bool {
    any_channel(dir) || std::fs::read_dir(dir).into_iter().flatten().flatten()
        .any(|entry| { let name = entry.file_name().to_string_lossy().into_owned(); name.starts_with("typed-") && name.ends_with(".ask.json") })
}

/// The permission hook: what it knows, for the channel.
pub fn leave_hint(dir: &Path, claude: u32, hint: &Hint) {
    let _ = std::fs::create_dir_all(folder(dir));
    if let Ok(text) = serde_json::to_string(hint) {
        let path = folder(dir).join(format!("{claude}.hint.json"));
        let beside = path.with_extension("new");
        if std::fs::write(&beside, text).is_ok() { let _ = std::fs::rename(&beside, &path); }
    }
}

/// The channel: the hook's hint for this tool, when it is fresh (taken once).
pub fn take_hint(dir: &Path, claude: u32, tool: &str, now: f64) -> Option<Hint> {
    let path = folder(dir).join(format!("{claude}.hint.json"));
    let hint: Hint = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
    if hint.tool != tool || now - hint.at > 30.0 { return None }
    let _ = std::fs::remove_file(&path);
    Some(hint)
}

/// The id of a relayed ask: the Claude Code process and Claude Code's own request id.
pub fn ask_id(claude: u32, request: &str) -> Option<String> {
    let ok = request.len() == 5 && request.chars().all(|c| c.is_ascii_lowercase());
    ok.then(|| format!("relay-{claude}-{request}"))
}

/// What a relayed request would do, from its `input_preview` (the tool's arguments as JSON).
pub fn detail_from_preview(tool: &str, preview: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(preview) {
        Ok(input) => asks::permission_detail(tool, &input, 600),
        Err(_) => preview.chars().take(600).collect(),
    }
}

/// A hook saw the session go on: the asks shown in the terminal too (relayed by the channel,
/// or typed) that it settles go. After a tool ran or failed (`tool` and `detail` given): the
/// permission for that very call, or, for AskUserQuestion, the question; after a new prompt
/// or the end of a turn (`tool` empty): every such ask of this Claude Code.
pub fn settled(dir: &Path, claude: u32, tool: &str, detail: &str) -> Vec<String> {
    let prefixes = [format!("relay-{claude}-"), format!("typed-{claude}-")];
    let mut gone = vec![];
    for ask in asks::pending(dir).into_iter().filter(|ask: &Ask| prefixes.iter().any(|p| ask.id.starts_with(p))) {
        let question = ask.kind == crate::asks::Kind::Question && tool == "AskUserQuestion";
        let permission = ask.kind == crate::asks::Kind::Permission && ask.tool == tool && (ask.detail == detail || detail.is_empty());
        if tool.is_empty() || question || permission {
            asks::forget(dir, &ask.id);
            gone.push(ask.id);
        }
    }
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asks::Kind;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("relay-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_a_claude_started_with_this_channel_relays() {
        assert!(channel_wanted("claude --dangerously-load-development-channels plugin:claude-droid@claude-droid"));
        assert!(channel_wanted("/opt/bin/claude --channels plugin:claude-droid@claude-droid --model opus"));
        assert!(!channel_wanted("claude --dangerously-load-development-channels plugin:telegram@other"));
        assert!(!channel_wanted("claude plugin:claude-droid@claude-droid"));
        assert!(channel_wanted("claude --dangerously-load-development-channels plugin:claude-relay@claude-relay"));
        assert!(!channel_wanted("claude --channels plugin:something-else@claude-relay"));
        assert!(is_claude("/opt/tools/bin/claude --resume"));
        assert!(is_claude("node /usr/lib/node_modules/@anthropic-ai/claude-code/cli.js"));
        assert!(is_claude("/Applications/Some App/Support/claude-code/2.1.330/x/claude.app/Contents/MacOS/claude --output-format stream-json"));
        assert!(!is_claude("/bin/zsh -c droidctl"));
        assert!(!is_claude("/usr/bin/python3 /tmp/claude-501/test.py"));
        assert!(!is_claude("/opt/plugins/x/bin/droidctl channel"));
        assert!(driven_by_an_app(Some("claude-desktop"), "claude"));
        assert!(driven_by_an_app(None, "/x/claude --output-format stream-json --verbose"));
        assert!(!driven_by_an_app(Some("iTerm.app"), "claude --dangerously-skip-permissions"));
    }

    #[test]
    fn the_closest_claude_above_is_found() {
        let table = |pid: u32| match pid {
            40 => Some((30, "/bin/sh -c droidctl".to_string())),
            30 => Some((20, "claude --channels plugin:claude-droid@claude-droid".to_string())),
            20 => Some((1, "/bin/zsh".to_string())),
            _ => None,
        };
        assert_eq!(claude_above(40, table).map(|c| c.0), Some(30));
        assert_eq!(claude_above(20, table), None);
    }

    #[test]
    fn ids_take_only_claude_codes_own_request_ids() {
        assert_eq!(ask_id(77, "kdmqp").as_deref(), Some("relay-77-kdmqp"));
        assert_eq!(ask_id(77, "../x"), None);
        assert_eq!(ask_id(77, "ABCDE"), None);
    }

    #[test]
    fn a_hint_is_taken_once_and_only_for_its_tool() {
        let d = dir("hint");
        leave_hint(&d, 9, &Hint { tool: "Bash".into(), detail: "ls".into(), at: 100.0, ..Default::default() });
        assert_eq!(take_hint(&d, 9, "Edit", 101.0), None);
        assert_eq!(take_hint(&d, 9, "Bash", 200.0), None, "too old");
        assert_eq!(take_hint(&d, 9, "Bash", 101.0).map(|h| h.detail), Some("ls".into()));
        assert_eq!(take_hint(&d, 9, "Bash", 101.0), None, "taken");
    }

    #[test]
    fn the_detail_comes_from_the_preview() {
        assert_eq!(detail_from_preview("Bash", r#"{"command":"ls -la"}"#), "ls -la");
        assert_eq!(detail_from_preview("Bash", "not json"), "not json");
    }

    #[test]
    fn hooks_take_away_what_the_terminal_settled() {
        let d = dir("settled");
        let ask = |id: &str, tool: &str, detail: &str| Ask { id: id.into(), kind: Kind::Permission, pid: 1, at: 0.0, place: String::new(),
            questions: vec![], session: Default::default(), remote: false, tool: tool.into(), detail: detail.into(), terminal: String::new(), tty: String::new(), transcript: String::new(), call: String::new() };
        for a in [ask("relay-5-aaaaa", "Bash", "ls"), ask("relay-5-bbbbb", "Edit", "/a"), ask("relay-6-ccccc", "Bash", "ls"), ask("other-1", "Bash", "ls")] {
            asks::post(&d, &a).unwrap();
        }
        assert_eq!(settled(&d, 5, "Bash", "ls"), vec!["relay-5-aaaaa"]);
        assert!(asks::exists(&d, "relay-5-bbbbb") && asks::exists(&d, "relay-6-ccccc") && asks::exists(&d, "other-1"));
        assert_eq!(settled(&d, 5, "", ""), vec!["relay-5-bbbbb"]);
        assert!(asks::exists(&d, "relay-6-ccccc") && asks::exists(&d, "other-1"));
        let mut q = ask("typed-7-1", "", "");
        q.kind = Kind::Question;
        asks::post(&d, &q).unwrap();
        asks::post(&d, &ask("typed-7-2", "Bash", "pwd")).unwrap();
        assert_eq!(settled(&d, 7, "Read", "/x"), Vec::<String>::new(), "another tool settles neither");
        assert_eq!(settled(&d, 7, "AskUserQuestion", ""), vec!["typed-7-1"]);
        assert_eq!(settled(&d, 7, "Bash", "pwd"), vec!["typed-7-2"]);
    }

    #[test]
    fn a_channel_counts_while_it_runs() {
        let d = dir("mark");
        assert!(!any_channel(&d));
        mark_channel(&d, 3, std::process::id());
        assert!(any_channel(&d));
        assert_eq!(channel_of(&d, 3), Some(std::process::id()));
        unmark_channel(&d, 3);
        assert_eq!(channel_of(&d, 3), None);
        mark_channel(&d, 4, 999_999);
        assert!(!any_channel(&d), "a channel that is gone does not count");
        assert!(!d.join("relay/4.pid").exists(), "and its mark is removed");
    }
}

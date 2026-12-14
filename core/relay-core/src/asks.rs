//! Answering Claude from Droid Ears. When Claude asks a question or wants a permission, the
//! plugin's hook can hand it to the app, which shows it at the top of the screen; what the
//! user picks there goes back to Claude through the hook's own answer. No key is pressed and
//! nothing is typed into a terminal.
//!
//! The two programs meet in a folder: the hook writes `ID.ask.json`, the app marks it with
//! `ID.seen` and later writes `ID.reply.json`, the hook reads that and tidies up. Files, not
//! the network: only this user's own programs can take part.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One choice of a question.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    #[serde(default)]
    pub description: String,
}

/// One question, as Claude's AskUserQuestion tool carries it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub question: String,
    #[serde(default)]
    pub header: String,
    #[serde(default)]
    pub options: Vec<Choice>,
    /// More than one choice may be picked.
    #[serde(default)]
    pub multi: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Question, Permission }

/// Something Claude is waiting for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    pub id: String,
    pub kind: Kind,
    /// The hook's process: when it is gone, nobody waits for an answer any more.
    pub pid: u32,
    /// Seconds since 1970.
    pub at: f64,
    /// Which session asks: the name of its folder.
    pub place: String,
    /// A question: what is asked.
    #[serde(default)]
    pub questions: Vec<Question>,
    /// Which session asks: title, folder, branch, model, profile.
    #[serde(default)]
    pub session: crate::session::SessionInfo,
    /// It comes from another computer: it lasts as long as that computer's connection (its
    /// file is removed when the connection ends), not as long as a process here.
    #[serde(default)]
    pub remote: bool,
    /// A permission: the tool, and what it would do, in a few lines.
    #[serde(default)]
    pub tool: String,
    #[serde(default)]
    pub detail: String,
    /// Shown in the terminal too: the terminal ("iterm") and its device, into which an answer
    /// given at the notch is typed. Empty: the hook holds the ask and waits for the answer.
    #[serde(default)]
    pub terminal: String,
    #[serde(default)]
    pub tty: String,
    /// The session's record and the tool call's id: when the record holds the call's result,
    /// it was answered (or cancelled) in the terminal, and the ask is over.
    #[serde(default)]
    pub transcript: String,
    #[serde(default)]
    pub call: String,
}

/// What the user decided.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reply {
    /// Not here: show it in the terminal as usual.
    Terminal,
    /// The answer to each question, by the question's text. Several choices of one question
    /// are joined with ", ".
    Answers(BTreeMap<String, String>),
    Allow,
    Deny,
}

fn text(value: &Value, key: &str) -> String { value.get(key).and_then(Value::as_str).unwrap_or("").to_string() }

/// The folder's last part: "/Users/me/work/shop" → "shop".
fn place(input: &Value) -> String {
    let cwd = text(input, "cwd");
    Path::new(&cwd).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// What a tool call would do, short enough to read at a glance: the command for a shell
/// call, the file for an edit, else the input as it is. Never more than `limit` characters.
pub fn permission_detail(tool: &str, input: &Value, limit: usize) -> String {
    let field = |key: &str| input.get(key).and_then(Value::as_str).map(str::to_string);
    let whole = match tool {
        "Bash" => field("command"),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "Read" => field("file_path").or_else(|| field("notebook_path")),
        "WebFetch" => field("url"),
        "WebSearch" => field("query"),
        _ => None,
    }.unwrap_or_else(|| if input.is_null() { String::new() } else { input.to_string() });
    let mut out: String = whole.chars().take(limit).collect();
    if whole.chars().count() > limit { out.push('…') }
    out
}

/// The ask for a hook's input, or None when there is nothing to show: a question without
/// questions, or a "permission" for the tools that are questions themselves.
pub fn from_hook(kind: Kind, input: &Value, id: &str, pid: u32, now: f64) -> Option<Ask> {
    let tool = text(input, "tool_name");
    let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
    let mut ask = Ask { id: id.to_string(), kind, pid, at: now, place: place(input), session: Default::default(), remote: false,
                        questions: vec![], tool: String::new(), detail: String::new(), terminal: String::new(), tty: String::new(),
                        transcript: text(input, "transcript_path"), call: text(input, "tool_use_id") };
    match kind {
        Kind::Question => {
            if tool != "AskUserQuestion" { return None }
            for item in tool_input.get("questions").and_then(Value::as_array).into_iter().flatten() {
                let question = text(item, "question");
                if question.is_empty() { continue }
                ask.questions.push(Question {
                    question,
                    header: text(item, "header"),
                    options: item.get("options").and_then(Value::as_array).into_iter().flatten()
                        .map(|option| Choice { label: text(option, "label"), description: text(option, "description") })
                        .filter(|choice| !choice.label.is_empty()).collect(),
                    multi: item.get("multiSelect").and_then(Value::as_bool).unwrap_or(false),
                });
            }
            if ask.questions.is_empty() { return None }
        }
        Kind::Permission => {
            // These two are dialogs of their own; a question is taken by the question hook.
            if tool.is_empty() || tool == "AskUserQuestion" || tool == "ExitPlanMode" { return None }
            ask.detail = permission_detail(&tool, &tool_input, 600);
            ask.tool = tool;
        }
    }
    Some(ask)
}

/// What the hook prints for Claude Code. None: print nothing, and the usual dialog comes.
pub fn hook_output(kind: Kind, input: &Value, reply: &Reply) -> Option<String> {
    match (kind, reply) {
        (Kind::Question, Reply::Answers(answers)) if !answers.is_empty() => {
            // The whole input goes back, with the answers added: what is handed back replaces it.
            let mut updated = input.get("tool_input").cloned().unwrap_or_else(|| json!({}));
            updated.as_object_mut()?.insert("answers".into(), json!(answers));
            Some(json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "allow", "updatedInput": updated}}).to_string())
        }
        (Kind::Permission, Reply::Allow) => Some(json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow"}}}).to_string()),
        (Kind::Permission, Reply::Deny) => Some(json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest",
            "decision": {"behavior": "deny", "message": "Denied by the user, from Droid Ears."}}}).to_string()),
        _ => None,
    }
}

// ---- the folder ----

fn safe(id: &str) -> bool { !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') }
fn file(dir: &Path, id: &str, kind: &str) -> PathBuf { dir.join(format!("{id}.{kind}")) }

/// Written beside the file and moved over it, so that nobody reads half of it.
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let beside = path.with_extension("new");
    std::fs::write(&beside, text)?;
    std::fs::rename(&beside, path)
}

/// The hook: put the ask where the app finds it.
pub fn post(dir: &Path, ask: &Ask) -> std::io::Result<()> {
    if !safe(&ask.id) { return Err(std::io::Error::other("bad id")) }
    std::fs::create_dir_all(dir)?;
    write_whole(&file(dir, &ask.id, "ask.json"), &serde_json::to_string(ask).map_err(std::io::Error::other)?)
}

/// The app: every ask that has no reply yet, oldest first.
pub fn pending(dir: &Path) -> Vec<Ask> {
    let mut asks: Vec<Ask> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".ask.json"))
        .filter_map(|entry| serde_json::from_str::<Ask>(&std::fs::read_to_string(entry.path()).ok()?).ok())
        .filter(|ask| safe(&ask.id) && !file(dir, &ask.id, "reply.json").exists())
        .collect();
    asks.sort_by(|a, b| a.at.total_cmp(&b.at));
    asks
}

/// The app: "I have it". The hook waits without a limit only for an app that said so.
pub fn mark_seen(dir: &Path, id: &str) {
    if safe(id) { let _ = std::fs::write(file(dir, id, "seen"), ""); }
}
pub fn seen(dir: &Path, id: &str) -> bool { file(dir, id, "seen").exists() }
/// When the app last marked it seen (it marks it again while the user works on it).
pub fn touched(dir: &Path, id: &str) -> Option<std::time::SystemTime> {
    std::fs::metadata(file(dir, id, "seen")).ok()?.modified().ok()
}

/// The app: what the user decided.
pub fn answer(dir: &Path, id: &str, reply: &Reply) -> std::io::Result<()> {
    if !safe(id) { return Err(std::io::Error::other("bad id")) }
    write_whole(&file(dir, id, "reply.json"), &serde_json::to_string(reply).map_err(std::io::Error::other)?)
}

/// One ask, as it was posted.
pub fn load(dir: &Path, id: &str) -> Option<Ask> {
    if !safe(id) { return None }
    serde_json::from_str(&std::fs::read_to_string(file(dir, id, "ask.json")).ok()?).ok()
}

/// Did the session's record get this ask's tool call's result — answered or cancelled in
/// the terminal? Read from the end of the record, where a fresh result is.
pub fn over_in_record(ask: &Ask) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    if ask.call.is_empty() || ask.transcript.is_empty() { return false }
    let Ok(mut file) = std::fs::File::open(&ask.transcript) else { return false };
    let size = file.metadata().map_or(0, |m| m.len());
    let _ = file.seek(SeekFrom::Start(size.saturating_sub(512 * 1024)));
    let mut tail = Vec::new();
    let _ = file.read_to_end(&mut tail);
    // Only the result itself counts: a line of the user's turn that carries this call's
    // tool_result. Other lines can name the call too (hook progress, attachments), and taking
    // one of those for the result withdrew questions nobody had answered.
    let needle = format!("\"tool_use_id\":\"{}\"", ask.call);
    String::from_utf8_lossy(&tail).lines().any(|line| {
        line.contains(&needle) && line.contains("\"type\":\"tool_result\"") && line.contains("\"type\":\"user\"")
    })
}

/// The asks shown in a terminal too that the terminal settled — answered or cancelled
/// there — go. (A cancel runs no hook, so the record is looked at.) Returns their ids.
pub fn sweep(dir: &Path) -> Vec<String> {
    let mut gone = vec![];
    for ask in pending(dir).into_iter().filter(|ask| !ask.terminal.is_empty() && !ask.remote) {
        if over_in_record(&ask) { forget(dir, &ask.id); gone.push(ask.id) }
    }
    gone
}

/// The app (or Droid Link): what the user decided goes where it is waited for. An ask held
/// by its hook gets the reply file; one shown in the terminal too gets the answer typed into
/// that terminal (in the background), and is over. One from another computer always gets the
/// reply file: it goes back there, and is typed there.
pub fn deliver(dir: &Path, id: &str, reply: &Reply) -> std::io::Result<()> {
    let Some(ask) = load(dir, id).filter(|ask| !ask.terminal.is_empty() && !ask.remote) else { return answer(dir, id, reply) };
    forget(dir, id);
    // Settled in the terminal meanwhile: typing now would land in the prompt line.
    if over_in_record(&ask) { return Ok(()) }
    if let Some(keys) = crate::typing::keys(&ask, reply) {
        let data = dir.parent().map(Path::to_path_buf).unwrap_or_default();
        std::thread::spawn(move || { crate::typing::send(&data, &ask.terminal, &ask.tty, &keys); });
    }
    Ok(())
}

/// The hook: the reply, once there is one.
pub fn reply(dir: &Path, id: &str) -> Option<Reply> {
    serde_json::from_str(&std::fs::read_to_string(file(dir, id, "reply.json")).ok()?).ok()
}

/// How long a held ask waits for an answer before it goes back to its session's own window,
/// from the `ask_handover` setting. None, the default: it waits until it is answered
/// somewhere (the notch, a phone, the Pending window, the terminal) — the user asked that
/// nothing goes away by itself. Only a number of seconds that someone set gives a limit.
pub fn handover_after(setting: Option<&str>) -> Option<u64> {
    setting.map(str::trim).and_then(|s| s.parse::<u64>().ok()).filter(|s| *s > 0)
}

/// Where the app puts a new ask.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// At the notch, and on the phones that show questions.
    Notch,
    /// On the phones only: the terminal shows it already.
    Phones,
    /// Back to Claude's own window: nowhere else.
    Window,
}

/// Where a new ask goes. `mode`: the `mac_ask` setting; `claude_in_front`: Claude's window,
/// a terminal or an editor is in front on this Mac; `phone_takes`: a phone that shows
/// questions is connected and listening.
///
/// Someone at the Mac in Claude's window answers there, so an ask used to go back to the
/// window at once. But the phone is used away from the Mac, whose front window then says
/// nothing of where the user is (a session started from the phone brings iTerm2 to the
/// front by itself): every question after the first went to the window and never reached
/// the phone. With a phone there, one shown in the terminal too stays for the phone, and
/// one held by its hook stays at the notch as well, where it can be sent to the window.
pub fn place_of(id: &str, remote: bool, mode: &str, claude_in_front: bool, phone_takes: bool) -> Place {
    if remote || mode == "always" || (mode != "off" && !claude_in_front) { return Place::Notch }
    if mode == "off" || !phone_takes { return Place::Window }
    if id.starts_with("typed-") || id.starts_with("relay-") { Place::Phones } else { Place::Notch }
}

/// The Claude Code session an ask belongs to, by Claude Code's own id: the name of the
/// session's record (`…/ID.jsonl`). Empty when the hook was not told the record.
pub fn session_id(ask: &Ask) -> String {
    let path = Path::new(&ask.transcript);
    if path.extension().is_none_or(|e| e != "jsonl") { return String::new() }
    path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Does this ask wait in the session with this id (and, on this computer, this process)?
/// By the session's record; an ask shown in a terminal too also by its Claude Code process.
pub fn belongs_to(ask: &Ask, session: &str, pid: u32) -> bool {
    if !session.is_empty() && session_id(ask) == session { return true }
    !ask.remote && pid > 0 && [format!("typed-{pid}-"), format!("relay-{pid}-")].iter().any(|p| ask.id.starts_with(p))
}

/// True while the ask is there at all (its file not yet removed).
pub fn exists(dir: &Path, id: &str) -> bool { safe(id) && file(dir, id, "ask.json").exists() }

/// Either side: this ask is over; its files go.
pub fn forget(dir: &Path, id: &str) {
    if !safe(id) { return }
    for kind in ["ask.json", "seen", "reply.json", "new"] { let _ = std::fs::remove_file(file(dir, id, kind)); }
}

#[cfg(test)]
mod sweep_tests {
    use super::*;

    #[test]
    fn a_call_with_a_result_in_the_record_is_over() {
        let dir = std::env::temp_dir().join(format!("sweep-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let record = dir.join("session.jsonl");
        std::fs::write(&record, "{\"type\":\"assistant\",\"content\":[{\"type\":\"tool_use\",\"id\":\"toolu_A\"}]}\n").unwrap();
        let mut ask = from_hook(Kind::Question, &json!({"tool_name": "AskUserQuestion", "transcript_path": record.to_string_lossy(),
            "tool_use_id": "toolu_A", "tool_input": {"questions": [{"question": "Q?", "options": [{"label": "a"}]}]}}), "typed-1-1", 1, 0.0).unwrap();
        ask.terminal = "iterm".into();
        post(&dir, &ask).unwrap();
        assert!(sweep(&dir).is_empty(), "asked, not answered");
        // Lines that only name the call (a hook's progress, an attachment) are no answer.
        std::fs::write(&record, format!("{}{}", std::fs::read_to_string(&record).unwrap(),
            "{\"type\":\"progress\",\"data\":{\"type\":\"hook_progress\"},\"tool_use_id\":\"toolu_A\"}\n")).unwrap();
        assert!(sweep(&dir).is_empty(), "still not answered");
        std::fs::write(&record, format!("{}{}", std::fs::read_to_string(&record).unwrap(),
            "{\"type\":\"user\",\"content\":[{\"type\":\"tool_result\",\"tool_use_id\":\"toolu_A\",\"content\":\"rejected\"}]}\n")).unwrap();
        assert_eq!(sweep(&dir), vec!["typed-1-1"]);
        assert!(!exists(&dir, "typed-1-1"));
        // Nothing is typed for an ask the terminal settled.
        post(&dir, &ask).unwrap();
        deliver(&dir, "typed-1-1", &Reply::Answers([("Q?".to_string(), "a".to_string())].into())).unwrap();
        assert!(!exists(&dir, "typed-1-1"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question_input() -> Value {
        json!({"hook_event_name": "PreToolUse", "tool_name": "AskUserQuestion", "cwd": "/Users/me/work/shop",
               "tool_input": {"questions": [
                   {"question": "Which framework?", "header": "Framework", "multiSelect": false,
                    "options": [{"label": "React", "description": "Component library"}, {"label": "Vue", "description": "Progressive"}]},
                   {"question": "Which checks?", "header": "Checks", "multiSelect": true,
                    "options": [{"label": "Lint"}, {"label": "Tests"}]}]}})
    }

    #[test]
    fn a_question_is_read_from_the_hooks_input() {
        let ask = from_hook(Kind::Question, &question_input(), "a1", 42, 100.0).unwrap();
        assert_eq!((ask.place.as_str(), ask.questions.len()), ("shop", 2));
        assert_eq!(ask.questions[0].options[1], Choice { label: "Vue".into(), description: "Progressive".into() });
        assert!(ask.questions[1].multi && !ask.questions[0].multi);
        assert_eq!(ask.questions[1].options[0].description, "");
        // Not a question, or nothing in it: nothing to show.
        assert_eq!(from_hook(Kind::Question, &json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}), "a", 1, 0.0), None);
        assert_eq!(from_hook(Kind::Question, &json!({"tool_name": "AskUserQuestion", "tool_input": {"questions": []}}), "a", 1, 0.0), None);
        assert_eq!(from_hook(Kind::Question, &json!({}), "a", 1, 0.0), None);
    }

    #[test]
    fn a_permission_says_what_would_be_done() {
        let ask = from_hook(Kind::Permission, &json!({"tool_name": "Bash", "cwd": "/tmp/x", "tool_input": {"command": "rm -rf build", "description": "clean"}}), "p1", 7, 1.0).unwrap();
        assert_eq!((ask.tool.as_str(), ask.detail.as_str(), ask.place.as_str()), ("Bash", "rm -rf build", "x"));
        assert_eq!(permission_detail("Edit", &json!({"file_path": "/a/b.rs", "old_string": "x"}), 600), "/a/b.rs");
        assert_eq!(permission_detail("WebFetch", &json!({"url": "https://example.org"}), 600), "https://example.org");
        assert_eq!(permission_detail("Other", &json!({"a": 1}), 600), r#"{"a":1}"#);
        assert_eq!(permission_detail("Bash", &json!({"command": "é".repeat(700)}), 600).chars().count(), 601);
        // The dialogs that are questions themselves are not permissions to show.
        for tool in ["AskUserQuestion", "ExitPlanMode", ""] {
            assert_eq!(from_hook(Kind::Permission, &json!({"tool_name": tool, "tool_input": {}}), "p", 1, 0.0), None, "{tool}");
        }
    }

    #[test]
    fn the_answers_go_back_inside_the_whole_input() {
        let input = question_input();
        let answers: BTreeMap<String, String> = [("Which framework?".to_string(), "Vue".to_string()), ("Which checks?".to_string(), "Lint, Tests".to_string())].into();
        let printed: Value = serde_json::from_str(&hook_output(Kind::Question, &input, &Reply::Answers(answers)).unwrap()).unwrap();
        let out = &printed["hookSpecificOutput"];
        assert_eq!((out["hookEventName"].as_str(), out["permissionDecision"].as_str()), (Some("PreToolUse"), Some("allow")));
        assert_eq!(out["updatedInput"]["questions"], input["tool_input"]["questions"], "the questions are handed back unchanged");
        assert_eq!(out["updatedInput"]["answers"], json!({"Which framework?": "Vue", "Which checks?": "Lint, Tests"}));
        // Nothing decided here: nothing printed, the terminal asks.
        assert_eq!(hook_output(Kind::Question, &input, &Reply::Terminal), None);
        assert_eq!(hook_output(Kind::Question, &input, &Reply::Answers(BTreeMap::new())), None);
        assert_eq!(hook_output(Kind::Question, &input, &Reply::Allow), None);
    }

    #[test]
    fn allow_and_deny_are_said_the_way_claude_code_reads_them() {
        let input = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}});
        let allow: Value = serde_json::from_str(&hook_output(Kind::Permission, &input, &Reply::Allow).unwrap()).unwrap();
        assert_eq!(allow, json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow"}}}));
        let deny: Value = serde_json::from_str(&hook_output(Kind::Permission, &input, &Reply::Deny).unwrap()).unwrap();
        assert_eq!(deny["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert!(deny["hookSpecificOutput"]["decision"]["message"].as_str().is_some_and(|m| !m.is_empty()));
        assert_eq!(hook_output(Kind::Permission, &input, &Reply::Terminal), None);
        assert_eq!(hook_output(Kind::Permission, &input, &Reply::Answers([("a".to_string(), "b".to_string())].into())), None);
    }

    #[test]
    fn nothing_goes_back_to_the_window_by_time_unless_a_time_was_set() {
        // Not set, or set to never: a held ask waits until it is answered somewhere.
        assert_eq!(handover_after(None), None);
        assert_eq!(handover_after(Some("")), None);
        assert_eq!(handover_after(Some("never")), None);
        assert_eq!(handover_after(Some("0")), None);
        assert_eq!(handover_after(Some("soon")), None);
        // Those who set a number keep it.
        assert_eq!(handover_after(Some("60")), Some(60));
        assert_eq!(handover_after(Some(" 300 ")), Some(300));
    }

    #[test]
    fn with_a_phone_there_no_ask_goes_back_to_the_window_by_itself() {
        // Nobody at a phone: Claude's window in front answers there, as before.
        assert_eq!(place_of("1-2", false, "on", true, false), Place::Window);
        assert_eq!(place_of("typed-7-1", false, "on", true, false), Place::Window);
        assert_eq!(place_of("1-2", false, "on", false, false), Place::Notch);
        // A phone that shows questions is there: the question waits for it.
        assert_eq!(place_of("typed-7-1", false, "on", true, true), Place::Phones, "the terminal shows it already");
        assert_eq!(place_of("relay-7-abcde", false, "on", true, true), Place::Phones);
        assert_eq!(place_of("1-2", false, "on", true, true), Place::Notch, "held by its hook: the notch can send it to the window");
        assert_eq!(place_of("1-2", false, "on", false, true), Place::Notch);
        // The settings and another computer's asks are as they were.
        assert_eq!(place_of("1-2", false, "always", true, false), Place::Notch);
        assert_eq!(place_of("1-2", false, "off", false, true), Place::Window);
        assert_eq!(place_of("1-2", true, "on", true, false), Place::Notch);
    }

    #[test]
    fn an_ask_knows_its_session() {
        let mut ask = from_hook(Kind::Question, &json!({"tool_name": "AskUserQuestion", "transcript_path": "/Users/me/.claude/projects/-shop/5f2a-77.jsonl",
            "tool_input": {"questions": [{"question": "Q?", "options": [{"label": "a"}]}]}}), "a1", 1, 0.0).unwrap();
        assert_eq!(session_id(&ask), "5f2a-77");
        assert!(belongs_to(&ask, "5f2a-77", 0) && !belongs_to(&ask, "other", 0) && !belongs_to(&ask, "", 0));
        // Shown in a terminal too: also by its Claude Code process.
        ask.transcript.clear();
        ask.id = "typed-4242-17".into();
        assert_eq!(session_id(&ask), "");
        assert!(belongs_to(&ask, "s", 4242) && !belongs_to(&ask, "s", 42));
        // Another computer's process numbers mean nothing here.
        ask.remote = true;
        assert!(!belongs_to(&ask, "s", 4242));
    }

    #[test]
    fn the_folder_holds_a_queue_and_forgets_what_is_over() {
        let dir = std::env::temp_dir().join(format!("droid-core-asks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(pending(&dir).is_empty(), "no folder yet is no asks");
        let second = from_hook(Kind::Permission, &json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}), "b2", 2, 20.0).unwrap();
        let first = from_hook(Kind::Question, &question_input(), "a1", 1, 10.0).unwrap();
        post(&dir, &second).unwrap();
        post(&dir, &first).unwrap();
        std::fs::write(dir.join("junk.ask.json"), "not json").unwrap();
        assert_eq!(pending(&dir), vec![first.clone(), second.clone()], "oldest first, junk left out");
        assert!(!seen(&dir, "a1"));
        mark_seen(&dir, "a1");
        assert!(seen(&dir, "a1"));
        assert_eq!(reply(&dir, "a1"), None);
        answer(&dir, "a1", &Reply::Answers([("Which framework?".to_string(), "React".to_string())].into())).unwrap();
        assert_eq!(reply(&dir, "a1"), Some(Reply::Answers([("Which framework?".to_string(), "React".to_string())].into())));
        assert_eq!(pending(&dir), vec![second], "an answered ask is no longer waiting");
        answer(&dir, "b2", &Reply::Terminal).unwrap();
        assert_eq!(reply(&dir, "b2"), Some(Reply::Terminal));
        forget(&dir, "a1");
        forget(&dir, "b2");
        assert!(std::fs::read_dir(&dir).unwrap().flatten().all(|e| e.file_name() == "junk.ask.json"));
        // An id that could leave the folder is refused.
        assert!(answer(&dir, "../x", &Reply::Allow).is_err());
        let mut bad = first;
        bad.id = "../../etc".into();
        assert!(post(&dir, &bad).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

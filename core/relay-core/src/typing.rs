//! Answers typed into the terminal. A question or permission of a Claude Code session that
//! runs in a terminal this knows how to reach (iTerm2) is not held by the hook: the terminal
//! shows it at once, and the notch shows it too. Answered in the terminal, the hooks that
//! follow take it from the notch; answered at the notch, the answer is typed into that very
//! session — found by its terminal device, never by which window is in front — the keys a
//! person would press there: the option's number, Esc to refuse.

use crate::asks::{Ask, Kind, Reply};

/// One key, or a run of text, for the terminal.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Key { Text(String), Escape, Enter }

/// The terminal the hook runs in, from what the terminal puts into the environment. Only
/// the ones that can be reached by device: iTerm2, and the home session's own terminal in
/// Droid Ears ("droid", `crate::terminal`).
pub fn terminal(term_program: Option<&str>, lc_terminal: Option<&str>) -> Option<&'static str> {
    if term_program == Some(crate::terminal::TERM_PROGRAM_NAME) { return Some(crate::terminal::PLACE) }
    (term_program == Some("iTerm.app") || lc_terminal == Some("iTerm2")).then_some("iterm")
}

/// The terminal device of a process: "/dev/ttys003". None for one without a terminal.
pub fn tty_of(pid: u32) -> Option<String> {
    let out = std::process::Command::new("/bin/ps").args(["-o", "tty=", "-p", &pid.to_string()]).output().ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (name.starts_with("ttys") && name[4..].chars().all(|c| c.is_ascii_digit())).then(|| format!("/dev/{name}"))
}

/// The keys that give `reply` to `ask`, or None when it cannot be typed. A question: for
/// each one the number of the chosen option (Claude Code's picker takes it at once); an
/// answer that is none of the options goes into the picker's own text row, the one after
/// the options; several questions end on the picker's Submit, with Enter. A permission:
/// 1 allows once, Esc refuses.
pub fn keys(ask: &Ask, reply: &Reply) -> Option<Vec<Key>> {
    match (ask.kind, reply) {
        (Kind::Permission, Reply::Allow) => Some(vec![Key::Text("1".into())]),
        (Kind::Permission, Reply::Deny) => Some(vec![Key::Escape]),
        (Kind::Question, Reply::Answers(answers)) => {
            let mut keys = vec![];
            for question in &ask.questions {
                if question.multi { return None }
                let answer = answers.get(&question.question)?;
                match question.options.iter().position(|o| &o.label == answer) {
                    Some(at) if at < 9 => keys.push(Key::Text((at + 1).to_string())),
                    Some(_) => return None,
                    None => {
                        if question.options.len() >= 9 || answer.trim().is_empty() { return None }
                        keys.push(Key::Text((question.options.len() + 1).to_string()));
                        keys.push(Key::Text(answer.replace(['\n', '\r'], " ")));
                        keys.push(Key::Enter);
                    }
                }
            }
            if ask.questions.len() > 1 { keys.push(Key::Enter) }
            Some(keys)
        }
        _ => None,
    }
}

fn quoted(text: &str) -> String { format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")) }

/// The AppleScript that writes one key into the iTerm2 session on `tty`, without a newline
/// and without bringing anything to the front. It says "ok", or "notfound".
pub fn iterm_script(tty: &str, key: &Key) -> String {
    let what = match key {
        Key::Text(text) => format!("write text {} newline NO", quoted(text)),
        Key::Escape => "write text (character id 27) newline NO".into(),
        Key::Enter => "write text return newline NO".into(),
    };
    [
        "tell application id \"com.googlecode.iterm2\"",
        "  repeat with w in windows",
        "    repeat with t in tabs of w",
        "      repeat with s in sessions of t",
        &format!("        if tty of s is {} then", quoted(tty)),
        &format!("          tell s to {what}"),
        "          return \"ok\"",
        "        end if",
        "      end repeat",
        "    end repeat",
        "  end repeat",
        "  return \"notfound\"",
        "end tell",
    ].join("\n")
}

/// Type the keys, one write each (Claude Code drops what comes after the first key of one
/// write), a moment apart. False when the session was not found or the terminal refused.
/// `data`: the data folder, where the app that runs the home session's terminal listens.
pub fn send(data: &std::path::Path, terminal: &str, tty: &str, keys: &[Key]) -> bool {
    if terminal == crate::terminal::PLACE { return crate::terminal::send_keys(data, tty, keys) }
    if terminal != "iterm" { return false }
    for (n, key) in keys.iter().enumerate() {
        if n > 0 { std::thread::sleep(std::time::Duration::from_millis(250)) }
        // An iTerm2 that is not running is started by this: without a Claude session's names.
        let out = crate::starting::without_session(&mut std::process::Command::new("/usr/bin/osascript")).args(["-e", &iterm_script(tty, key)]).output();
        if !out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "ok") { return false }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asks::{Choice, Question};
    use std::collections::BTreeMap;

    fn question(text: &str, labels: &[&str], multi: bool) -> Question {
        Question { question: text.into(), header: String::new(), multi,
                   options: labels.iter().map(|l| Choice { label: l.to_string(), description: String::new() }).collect() }
    }
    fn ask(kind: Kind, questions: Vec<Question>) -> Ask {
        Ask { id: "t".into(), kind, pid: 1, at: 0.0, place: String::new(), questions, session: Default::default(),
              remote: false, tool: String::new(), detail: String::new(), terminal: "iterm".into(), tty: "/dev/ttys001".into(), transcript: String::new(), call: String::new() }
    }
    fn answers(pairs: &[(&str, &str)]) -> Reply {
        Reply::Answers(pairs.iter().map(|(q, a)| (q.to_string(), a.to_string())).collect::<BTreeMap<_, _>>())
    }

    #[test]
    fn only_iterm_is_reached() {
        assert_eq!(terminal(Some("iTerm.app"), None), Some("iterm"));
        assert_eq!(terminal(None, Some("iTerm2")), Some("iterm"));
        assert_eq!(terminal(Some("Apple_Terminal"), None), None);
        assert_eq!(terminal(None, None), None);
        assert_eq!(terminal(Some("DroidEars"), Some("iTerm2")), Some("droid"), "the home session's own terminal");
    }

    #[test]
    fn an_option_is_its_number() {
        let a = ask(Kind::Question, vec![question("Which?", &["Vue", "React"], false)]);
        assert_eq!(keys(&a, &answers(&[("Which?", "React")])), Some(vec![Key::Text("2".into())]));
    }

    #[test]
    fn own_words_go_into_the_text_row() {
        let a = ask(Kind::Question, vec![question("Which?", &["Vue", "React"], false)]);
        assert_eq!(keys(&a, &answers(&[("Which?", "Svelte, please")])),
                   Some(vec![Key::Text("3".into()), Key::Text("Svelte, please".into()), Key::Enter]));
    }

    #[test]
    fn several_questions_end_on_submit() {
        let a = ask(Kind::Question, vec![question("A?", &["x", "y"], false), question("B?", &["p", "q"], false)]);
        assert_eq!(keys(&a, &answers(&[("A?", "y"), ("B?", "p")])),
                   Some(vec![Key::Text("2".into()), Key::Text("1".into()), Key::Enter]));
    }

    #[test]
    fn what_cannot_be_typed_is_not() {
        let multi = ask(Kind::Question, vec![question("Which?", &["a", "b"], true)]);
        assert_eq!(keys(&multi, &answers(&[("Which?", "a")])), None);
        let one = ask(Kind::Question, vec![question("Which?", &["a"], false)]);
        assert_eq!(keys(&one, &answers(&[])), None, "no answer for the question");
        assert_eq!(keys(&one, &Reply::Terminal), None);
        let permission = ask(Kind::Permission, vec![]);
        assert_eq!(keys(&permission, &Reply::Allow), Some(vec![Key::Text("1".into())]));
        assert_eq!(keys(&permission, &Reply::Deny), Some(vec![Key::Escape]));
    }

    #[test]
    fn the_script_finds_the_session_by_its_device_and_quotes_text() {
        let script = iterm_script("/dev/ttys004", &Key::Text("say \"hi\" \\ there".into()));
        assert!(script.contains("if tty of s is \"/dev/ttys004\" then"));
        assert!(script.contains(r#"write text "say \"hi\" \\ there" newline NO"#));
        assert!(iterm_script("/dev/ttys004", &Key::Escape).contains("character id 27"));
    }
}

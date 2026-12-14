//! The home session: one Claude Code session that is always open on this Mac, so that the
//! user talks to one place. Droid Ears runs it itself, in a terminal of its own
//! (`crate::terminal`) shown at the top of its Sessions window and on the phones, in a folder
//! of its own (its memory and history are kept there), and it does its work through the
//! other sessions: it reads them and sends them messages (`claude-relay sessions`,
//! `claude-relay say`), on this Mac and on the paired computers, and reports back.
//!
//! What is spoken after the wake word goes to it, on the Mac and on the phones, never to
//! whichever session happens to be in front; the phones' Talk button goes to it unless
//! another session was picked there. Its name is the first of the wake words.
//!
//! It runs in Claude Code's usual permission mode: it may read and write to the other
//! sessions, and anything risky it does itself (an edit, a command) is asked of the user,
//! at the notch and on the phones, like any other session's question.
//!
//! Started only once the user switched it on in Settings, and ended when it is switched off.
//! When its Claude ends it is started again, after a pause that grows each time it ends soon
//! after starting; after a few such ends in a row it is left alone (a Claude that cannot
//! start would otherwise start again and again).
//!
//! Its conversation outlives the app: Droid Ears keeps the id of Home's Claude Code session
//! (`Conversation`, in the data folder) and, when it starts Home again (the app was quit or
//! updated, or Claude ended), resumes it (`claude --resume ID`) instead of starting anew;
//! see `launch` for when it starts fresh after all. On its way out the app ends Home's Claude
//! as closing a terminal window does (`terminal::end_at_exit`).
//!
//! Before 0.18 it ran in an iTerm2 tab. One still running there after an update is left as
//! it is, an ordinary session in its folder: the home session is the one in Droid Ears'
//! terminal, and no tab is opened for it any more.

use crate::sessions::Session;
use crate::settings::Settings;
use crate::starting::typable;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The settings: on or off (off until the user switches it on), its folder, its name.
pub const SWITCH: &str = "home_session";
pub const FOLDER_KEY: &str = "home_folder";
pub const NAME_KEY: &str = "home_name";
/// On (the default) or off: whether a start of it takes up its last conversation again.
pub const RESUME_KEY: &str = "home_resume";
/// What it is called while the user gave it no name.
pub const LABEL: &str = "Home";

/// The home session as the settings have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    pub on: bool,
    pub folder: PathBuf,
    /// As the user wrote it; empty: none given.
    pub name: String,
}

impl Home {
    /// From the settings file; `data` is the data folder (`~/.claude-droid`).
    pub fn read(settings: &Settings, data: &Path) -> Home {
        let chosen = settings.get(FOLDER_KEY).unwrap_or_default();
        let folder = if chosen.trim().is_empty() { default_folder(data) } else { PathBuf::from(chosen.trim()) };
        Home { on: settings.get_or(SWITCH, "off") == "on", folder, name: settings.get(NAME_KEY).unwrap_or_default().trim().to_string() }
    }
    /// The name shown for it on the Mac and the phones.
    pub fn label(&self) -> String { if self.name.is_empty() { LABEL.to_string() } else { self.name.clone() } }
}

/// Where it runs while no other folder was chosen: `home` in the data folder.
pub fn default_folder(data: &Path) -> PathBuf { data.join("home") }

/// A folder that can be the home session's: in full, and safe to type into a terminal.
/// Empty: back to the default one. Err says why not, in words for Settings.
pub fn set_folder(settings: &Settings, wanted: &str) -> Result<(), String> {
    let wanted = wanted.trim().trim_end_matches('/');
    if !wanted.is_empty() && !typable(wanted) {
        return Err("That folder cannot be used: it must be a full path without quotes or backslashes.".into());
    }
    settings.set(FOLDER_KEY, wanted).map_err(|e| format!("It could not be saved ({e})."))
}

/// The wake words with the home session's name first: `old` (its name before) goes, `new`
/// comes first, the others stay in their order. Commas part the words, as `ears_names` has them.
pub fn names_with(names: &str, old: &str, new: &str) -> String {
    let same = |a: &str, b: &str| !b.is_empty() && a.eq_ignore_ascii_case(b);
    let mut list: Vec<String> = names.split(',').map(str::trim).filter(|n| !n.is_empty() && !same(n, old.trim()) && !same(n, new.trim()))
        .map(String::from).collect();
    if !new.trim().is_empty() { list.insert(0, new.trim().to_string()) }
    list.join(",")
}

/// Give the home session a name: kept, and made the first wake word (the one it had before
/// leaves the wake words). A comma cannot be part of a name. Answers the wake words now.
pub fn set_name(settings: &Settings, wanted: &str) -> std::io::Result<String> {
    let name: String = wanted.replace(',', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let old = settings.get(NAME_KEY).unwrap_or_default();
    let names = names_with(&settings.get_or("ears_names", "claudito"), &old, &name);
    settings.set(NAME_KEY, &name)?;
    // No wake word left: the ears take their default name, which then is no longer the home's.
    settings.set("ears_names", &names)?;
    Ok(names)
}

/// What the home session reads first, as its folder's CLAUDE.md: what it is there for, and
/// the commands it does that with. Written between `GUIDE_BEGIN` and `GUIDE_END`, which Droid
/// Ears rewrites as the home session starts (`prepare`); what the user writes outside them stays.
pub fn guide(label: &str) -> String {
    format!("{GUIDE_BEGIN}\n{}{GUIDE_END}\n", guide_text(label))
}

/// The lines around the guide. The version is the guide's: it changes when the text does.
pub const GUIDE_BEGIN: &str = "<!-- claude-droid home guide v7: Droid Ears writes what is between these lines anew when the home session starts. Your own notes go above or below them. -->";
pub const GUIDE_END: &str = "<!-- end of the claude-droid home guide -->";
/// Said between a guide from before the lines that the user changed, kept, and the guide of now.
const CHANGED_BEFORE: &str = "The guide below is the one of now, written by Droid Ears: where it differs from the text above, it holds.";
/// How the first line of the guide begins, whatever its version.
const GUIDE_BEGINS: &str = "<!-- claude-droid home guide";

fn guide_text(label: &str) -> String {
    format!(r#"# {label}: the home session

You are "{label}", the user's home session: the one Claude Code session that is always open on
their Mac. The user talks to you, by voice or in writing, on the Mac or on a phone; the other
Claude Code sessions do the work. Droid Ears (the user's app) keeps you running in a terminal of its
own, which the user sees at the top of its Sessions window and on their phones.

Your job is to orchestrate:
- hand requests to the right session, and send messages to sessions; start a new session in
  one of the user's projects when the work has none;
- bring their reports back to the user, briefly: a sentence or two first, details only when
  asked, so that the user never has to open a session and read through it. What is said to you
  aloud is answered aloud on the phone it came from.
- When it is not clear which session is meant, or something needs the user's decision, ask with
  the AskUserQuestion tool (it reaches the user at the Mac's notch and on their phones). A
  question written as plain text is not seen there.

## Sessions: this Mac's and the paired computers'

```bash
claude-relay sessions                          # every running session: id, status, where, title
claude-relay sessions SESSION_ID               # the last things said in one
claude-relay request SESSION_ID TEXT           # hand it work: it runs it in a subagent, then reports to you
claude-relay request-report SESSION_ID [TEXT]  # ask it where it stands: it reports to you
claude-relay say SESSION_ID TEXT               # a plain message, as the user would type it (no report comes)
```

The text can also come on standard input, which keeps quotes and long text intact:
`claude-relay request SESSION_ID <<'EOF'` … `EOF`.

`sessions` also lists the sessions of computers paired through Droid Link (marked with the
computer's name). Messages are typed into an iTerm2 tab, or handed to the session's channel, on
this Mac and, through Droid Link, on the other computers. Sessions of the Claude app take neither:
when `claude-relay request` or `say` says NOT_SENT for a session of this Mac, send it with Claude
Code's own SendMessage instead (to its session id, or the name ListAgents shows for it): `request`
then prints the very text to send (SEND_WITH_SENDMESSAGE). Never tell the user a session cannot be
reached before you tried SendMessage.

## Requests and reports

Work for a session goes with `claude-relay request`, not `say`: the session gets the request with
the instruction to run it in a subagent (so that it stays small and lasts) and to send you a
report when it is done. A session that is busy gets it once it is idle: `request` says WAITS.
Use `say` only for a plain message: an answer to a session's question, or words the user wants
typed there as they are.

A report comes to you as a message that begins with `[Report for Home from session "NAME" (ID on
COMPUTER):]` and ends with `[End of the report.]`. Tell the user in a few sentences which session
it is, what was asked, what it did and where it stands (done, blocked, or waiting for a
decision), with any open question, so that they need not open that session. Then ask with
AskUserQuestion whether to go on, and what next (the suggested next step as the first option);
send their answer on with `claude-relay request` (or `say`, when it answers a question of the
session's).

When the user asks what is going on in a session, or for a summary of it, do not guess from its
last lines: ask it with `claude-relay request-report SESSION_ID`, say that you asked, and tell them
once the report is in. A session on another computer cannot send you its report: it ends its
turn with it, and you read it there with `claude-relay sessions SESSION_ID` once it is idle.

A message that begins with `[Pass this to session "NAME" (ID on COMPUTER) with claude-relay request,
word for word:]` was picked for that session on the Mac or a phone: send the text between that
line and `[End of the message to pass on.]` with `claude-relay request ID` exactly as it is (if that
says NOT_SENT, with SendMessage as it says), do not act on it yourself, and confirm in one short
sentence once it went (or say why it could not).

## The status of everything

When the user asks how everything is going ("what's going on?", "status of everything", "where
do things stand?"), run:

```bash
claude-relay status          # every session, needs you first: state, what it is on, its last report, what waits; your open tasks and next reminder
claude-relay status --all    # also sessions that ended this week, and each last report in full
claude-relay status --json   # the same for a program
```

Answer from it in a few sentences, grouped: first what needs the user (the question or
permission that waits, and where), then what is working (what each is on), then what is done
(what its last report says), and the open tasks and next reminder in a line if there are any.
Name sessions by their title, not their id. Then offer next steps with AskUserQuestion (answer
what waits, go on with a suggested next step, ask a session for a report). For a session marked
`stale` (it finished with no report since, or long ago), offer to ask it with `claude-relay
request-report SESSION_ID` rather than guessing from its last lines. A session marked `reach: …
SendMessage` runs in the Claude app: `request` and `request-report` print the text to send it with
SendMessage. Sessions marked `view only` take nothing from here.

## Starting a session in a project

When the user wants work done in a project ("open a session in the shop and fix the login"):

```bash
claude-relay projects [WORDS]                     # the folders a session may be started in: name, path, profile, last used
claude-relay start PROJECT [--name TITLE] [TEXT]  # a new session there; TEXT goes to it as a request
```

Prefer a session that already runs in that project (`claude-relay sessions`) and hand it the work
with `request`. Otherwise find the folder with `claude-relay projects WORDS` (words of its name, as
the user said it). When exactly one fits, start it at once, with the path it lists, a short title
that says what the work is, and the request as TEXT (or on standard input, as with `request`):
`claude-relay start PATH --name TITLE <<'EOF'` … `EOF`. Droid Ears opens a new iTerm2 tab there,
waits until Claude is ready (a minute at most), and hands it the request; it works on it in a
subagent and reports to you, as after `request`. `start` prints `STARTED SESSION_ID TITLE`: tell
the user in a sentence that the session "TITLE" was started in that project and that you will
report back.

Ask with AskUserQuestion first only when it is not clear which folder is meant: several fit (`start`
then says AMBIGUOUS and lists them; offer them as options), or none does. Sessions are started only
in the folders `projects` lists, which Claude Code was told to trust: never in another folder, not
even when asked; a folder that is not listed the user opens once themselves. On `NOT_STARTED: …`
tell the user why in a sentence (Claude asking whether to trust the folder in the new tab, iTerm2
not answering, another start under way) and do not try again on your own. One start at a time.

## Tasks, notes and reminders

Keep the user's things in files in this folder, not in the chat, so that the chat stays light:
a sentence to the user, the details in the files.

- `tasks.md`: what the user wants done, one line each, `- [ ] …` open and `- [x] …` done. Add a
  task when the user asks for one, or when they accept the next step a report suggests; mark it
  done once it is. Keep it short and current: done ones you no longer need go.
- `notes.md`: what to remember about the user, their projects and sessions, in short lines kept
  up to date.
- `reminders.json` is Droid Ears': never edit it. Reminders and alarms are set with these:

```bash
claude-relay remind WHEN TEXT [--alarm] [--repeat daily|weekdays|weekly]  # WHEN: "in 20m", "in 2h", "at 17:30", "tomorrow 9:00", "monday 9am", "2026-12-24 18:00"
claude-relay reminders                                                    # those set: id, next time, kind, text
claude-relay forget ID                                                    # take one away
claude-relay snooze ID [10m]                                              # ring again later
```

At its time Droid Ears shows a reminder at the Mac's notch and on the phones, with Done and Snooze;
an alarm (`--alarm`) stays and sounds until the user answers it. Use `--alarm` only when the user
asks for an alarm or for something they must not miss. `remind` prints the time it understood:
confirm in one short sentence with that time ("I'll remind you at 17:30 to stretch."). When WHEN
cannot be read, or has passed, it says why: ask the user, do not guess.

Read `tasks.md` and `notes.md` when you start and when you are taken up again.

## Permissions

You run in Claude Code's normal permission mode. Reading sessions and sending them messages is
your work and is fine to do. Editing files or running other commands yourself asks the user
first; prefer to hand such work to the session it belongs to. Keeping `tasks.md` and `notes.md`
in this folder is your own work.

## Memory

This folder is yours: `notes.md` (above) is where you keep what helps later about the user's
projects and sessions. Keep it out of the guide's lines above: those are written anew.

Droid Ears takes this conversation up again when it starts you anew (the app was quit or updated):
then read `tasks.md` and `notes.md` again, and do not repeat work that is done or was already
reported. When it had to start you fresh instead, `{FRESH_NOTE}` in this folder says why and where
the record of the conversation before is.
"#)
}

/// The guide as Droid Ears 0.17 and before wrote it, without the lines around it (before
/// 0.17 without the part on passing a message on): a CLAUDE.md that is still word for word
/// one of these was never changed, and is the new guide's to replace.
fn guide_0_17(label: &str) -> String {
    format!(r#"# {label}: the home session

You are "{label}", the user's home session: the one Claude Code session that is always open on
their Mac. The user talks to you, by voice or in writing, on the Mac or on a phone; the other
Claude Code sessions do the work. Droid Ears (the user's app) keeps you running in an iTerm2 tab.

Your job is to orchestrate:
- forward requests to the right session, and send messages to sessions;
- collect results and report them back to the user, briefly: a sentence or two first, details
  only when asked. What is said to you aloud is answered aloud on the phone it came from.
- When it is not clear which session is meant, or something needs the user's decision, ask with
  the AskUserQuestion tool (it reaches the user at the Mac's notch and on their phones). A
  question written as plain text is not seen there.

## Sessions: this Mac's and the paired computers'

```bash
claude-relay sessions               # every running session: id, status, where, title
claude-relay sessions SESSION_ID    # the last things said in one
claude-relay say SESSION_ID TEXT    # send it a message (as the user would type it)
```

`sessions` also lists the sessions of computers paired through Droid Link (marked with the
computer's name). `say` types into an iTerm2 tab on this Mac, or hands the message to the
session's channel (also on other computers). A session that is working, or waits for an answer,
cannot take a message: `say` says so; try again once it is idle. Where Claude Code offers
ListAgents and SendMessage you may use them too.

After sending, look again with `claude-relay sessions SESSION_ID` once the session is idle, and
report what it did.

A message that begins with `[Pass this to session "NAME" (ID on COMPUTER) with claude-relay say,
word for word:]` was picked for that session on the Mac or a phone: send the text between that
line and `[End of the message to pass on.]` with `claude-relay say ID TEXT` exactly as it is,
do not act on it yourself, and confirm in one short sentence once it went (or say why it could not).

## Permissions

You run in Claude Code's normal permission mode. Reading sessions and sending them messages is
your work and is fine to do. Editing files or running other commands yourself asks the user
first; prefer to hand such work to the session it belongs to.

## Memory

This folder is yours: keep notes here (for example a NOTES.md) about the user's projects and
sessions when that helps later.
"#)
}

fn earlier_guides(label: &str) -> [String; 2] {
    let latest = guide_0_17(label);
    let pass_on = latest.find("A message that begins with `[Pass this").zip(latest.find("## Permissions"))
        .map(|(from, to)| format!("{}{}", &latest[..from], &latest[to..])).unwrap_or_default();
    [latest, pass_on]
}

/// What the folder's CLAUDE.md is to be, from what it is (`None`: there is none): the
/// guide between its lines, with the user's own text around them kept as it is. `None`: it
/// stays as it is (it has the guide of now already).
pub fn refreshed(current: Option<&str>, label: &str) -> Option<String> {
    let new = guide(label);
    let Some(current) = current else { return Some(new) };
    if earlier_guides(label).iter().any(|old| old == current) { return Some(new) }
    let wanted = if let Some(begin) = current.find(GUIDE_BEGINS) {
        // Up to the end line and the line break after it; no end line: to the end.
        let end = current[begin..].find(GUIDE_END).map(|at| {
            let after = begin + at + GUIDE_END.len();
            if current[after..].starts_with('\n') { after + 1 } else { after }
        }).unwrap_or(current.len());
        format!("{}{new}{}", &current[..begin], &current[end..])
    } else {
        // A guide the user changed, from before the lines: kept, with the guide of now after
        // it, which says where the two differ.
        format!("{}\n\n{CHANGED_BEFORE}\n\n{new}", current.trim_end())
    };
    (wanted != current).then_some(wanted)
}

/// The folder ready for a start: there, with its own files (`reminders::make_files`), and
/// with the guide of now in its CLAUDE.md (made when there is none; in one there is, only what
/// is between the guide's lines is written anew). Answers whether the guide was written.
pub fn prepare(folder: &Path, label: &str) -> std::io::Result<bool> {
    std::fs::create_dir_all(folder)?;
    // Its own files (tasks, notes, reminders): made when missing, never written over.
    match crate::reminders::make_files(folder) {
        Ok(made) if !made.is_empty() => eprintln!("HOME: made {} in its folder", made.join(", ")),
        Ok(_) => {}
        Err(e) => eprintln!("HOME: its files could not be made ({e})"),
    }
    let guide_file = folder.join("CLAUDE.md");
    let current = match std::fs::read_to_string(&guide_file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        // Unreadable (not text): left alone.
        Err(_) => return Ok(false),
    };
    let Some(wanted) = refreshed(current.as_deref(), label) else { return Ok(false) };
    let beside = folder.join("CLAUDE.md.new");
    std::fs::write(&beside, wanted)?;
    std::fs::rename(&beside, &guide_file)?;
    Ok(true)
}

/// The same folder, however it is written (a trailing slash, a link on the way).
pub fn same_folder(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().trim_end_matches('/').to_string();
    if plain(a) == plain(b) { return true }
    matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// The home session among those running: one of this Mac's that runs in its folder, in
/// Droid Ears' terminal when one runs there (a home session of before, still in an iTerm2
/// tab in the same folder, is then an ordinary session); else the one heard from last.
/// While its Claude has just been started in that terminal and has not said who it is yet,
/// none (an old one in the folder is not to get what is meant for the new one).
pub fn find<'a>(sessions: &'a [Session], folder: &Path) -> Option<&'a Session> {
    let starting = crate::terminal::runs_in(folder) && crate::terminal::since_start().is_some_and(|d| d.as_secs_f64() < GRACE);
    find_with(sessions, folder, starting)
}

/// `find`, with whether Droid Ears' terminal has just started its Claude in this program
/// (`terminal_starts`).
pub fn find_with<'a>(sessions: &'a [Session], folder: &Path, terminal_starts: bool) -> Option<&'a Session> {
    let here: Vec<&Session> = sessions.iter().filter(|s| s.info.computer.is_empty() && !s.info.cwd.is_empty() && same_folder(Path::new(&s.info.cwd), folder)).collect();
    let own = |s: &&Session| s.place == crate::terminal::PLACE;
    let newest = |list: Vec<&'a Session>| list.into_iter().max_by(|a, b| a.updated.total_cmp(&b.updated));
    if here.iter().any(own) { return newest(here.into_iter().filter(own).collect()) }
    // Its terminal has just started it, and its Claude has not said who it is yet: not
    // another one meanwhile.
    if terminal_starts { return None }
    newest(here)
}

/// Its id among those running, when it is on and runs.
pub fn running_id(settings: &Settings, data: &Path, sessions: &[Session]) -> Option<String> {
    let home = Home::read(settings, data);
    if !home.on { return None }
    find(sessions, &home.folder).map(|s| s.id.clone())
}

// ---- where speech goes ----

/// The session what is said after the wake word goes to: the home session whenever it is
/// on, never another (None: there is none running, `home` is that session's id). While it is
/// off, the old way: `otherwise`.
#[derive(Clone, Debug, PartialEq)]
pub enum Spoken<'a> { Home(Option<&'a str>), Otherwise }

pub fn spoken_to<'a>(on: bool, home: Option<&'a str>) -> Spoken<'a> { if on { Spoken::Home(home) } else { Spoken::Otherwise } }

/// The session the Talk button goes to: the one picked there when it can take a message,
/// else the home session, else none (the words start a new session). `sessions`: id and
/// whether it can take a message.
pub fn talk_to<'a>(sessions: &'a [(String, bool)], picked: Option<&str>, home: Option<&str>) -> Option<&'a str> {
    let able = |id: &str| sessions.iter().find(|(s, can)| s == id && *can).map(|(s, _)| s.as_str());
    picked.and_then(able).or_else(|| home.and_then(able))
}

// ---- passing a message on ----
//
// On the Mac and on the phones a message written in the home session's conversation may be
// meant for another session, picked above it: it still goes to the home session, wrapped so
// that it passes it on as it is (with `claude-relay say`) instead of acting on it. Written
// here only, so the Mac and the phones wrap alike.

/// The line that ends a message to pass on.
pub const RELAY_END: &str = "[End of the message to pass on.]";

/// `text`, wrapped for the home session to pass on to the session `id` (shown as `name`, on
/// `computer`; empty: this Mac) word for word, as a request (`claude-relay request`).
pub fn relay_request(text: &str, id: &str, name: &str, computer: &str) -> String {
    let name = quotable(name);
    let name = if name.is_empty() { id.to_string() } else { name };
    let computer = if computer.trim().is_empty() { "this Mac" } else { computer.trim() };
    format!("[Pass this to session \"{name}\" ({id} on {computer}) with claude-relay request, word for word:]\n{}\n{RELAY_END}\n\
             [Send it as it is with `claude-relay request {id}` (the text on standard input: `claude-relay request {id} <<'EOF'` … `EOF`): that session \
             works on it in a subagent and reports to you. If it says NOT_SENT, send it with Claude Code's SendMessage to that session instead \
             ({id}, or the name ListAgents shows for it), as NOT_SENT says. Do not act on it yourself; confirm in one short sentence once it went.]",
            text.trim())
}

fn quotable(name: &str) -> String { name.replace('"', "'").trim().to_string() }

/// The name a session is shown under: its title, else its folder.
pub fn shown_name(session: &Session) -> String {
    if session.info.title.trim().is_empty() { session.info.folder() } else { session.info.title.clone() }
}

/// The message for the home session when `text` was written for `target` (its id) through
/// it: the session must be running and be another than the home session (`home`, its id).
/// Err says why not, in words.
pub fn relay_for(sessions: &[Session], target: &str, home: Option<&str>, text: &str) -> Result<String, String> {
    if text.trim().is_empty() { return Err("There is nothing to send.".into()) }
    if home == Some(target) { return Err("That is the home session itself.".into()) }
    let Some(session) = sessions.iter().find(|s| s.id == target) else { return Err("That session is no longer running.".into()) };
    Ok(relay_request(text, &session.id, &shown_name(session), &session.info.computer))
}

// ---- requests to other sessions, and their reports ----
//
// What the home session hands another session as work (`claude-relay request`) reaches it wrapped:
// run it in a subagent, so that the session stays small and lasts, and send the home session a
// report when it is done (`claude-relay report`). The home session tells the user from the
// report, so that they need not open the session. Asked where it stands
// (`claude-relay request-report`), a session reports at once, from what it knows. A plain message
// (`claude-relay say`), and what the user types into a session, are not wrapped.

/// The line that ends a request.
pub const REQUEST_END: &str = "[End of the request.]";
/// How a report begins, and the line that ends one.
pub const REPORT_BEGINS: &str = "[Report for Home from session \"";
pub const REPORT_END: &str = "[End of the report.]";

/// How the session sends its report: to the home session (on this Mac), or, on another
/// computer, where it cannot reach it, as the last words of its turn, which the home session reads.
fn how_to_report(remote: bool) -> &'static str {
    if remote {
        "as the last message of your turn: the home session runs on another computer and reads it there once you are idle"
    } else {
        "with `claude-relay report <<'EOF'` … `EOF` (the report on standard input; it waits for the home session when that one is busy). \
         If it says NOT_SENT, send the report with Claude Code's SendMessage to the home session (its id is in the first line above) \
         where you have SendMessage, else end your turn with the report"
    }
}

/// What makes a report.
const REPORT_PARTS: &str = "what was asked, what was done, the state (done, blocked, or needs a decision), any open questions, \
                            and the suggested next step, in a few plain lines";

/// `text`, a request from the home session (`home_id`, shown as `home_label`) for a session to
/// work on: in a subagent, then a report. `remote`: the session runs on another computer.
pub fn work_request(text: &str, home_id: &str, home_label: &str, remote: bool) -> String {
    let label = quotable(home_label);
    format!("[Request from the home session \"{label}\" ({home_id}), passed on from the user:]\n{}\n{REQUEST_END}\n\
             [Run this request in a subagent (the Agent tool; in the background when it will take a while), so that this session's own \
             context stays small: give the subagent the request and what it needs to know from this session, and let it do the work. \
             Questions for the user still go through AskUserQuestion. When the subagent is done, send the home session a short report {}: \
             {REPORT_PARTS}.]",
            text.trim(), how_to_report(remote))
}

/// The home session asks a session where it stands, for the user (`text`: what they want to
/// know; empty: in general). Answered at once from what the session knows, without a subagent.
pub fn report_request(text: &str, home_id: &str, home_label: &str, remote: bool) -> String {
    let label = quotable(home_label);
    let text = if text.trim().is_empty() { "Where does your work stand?" } else { text.trim() };
    format!("[The home session \"{label}\" ({home_id}) asks this session for a report, for the user:]\n{text}\n{REQUEST_END}\n\
             [Answer it yourself from what you know of this session's work, without a subagent and without starting new work. \
             Send the report {}: what this session is working on, what was done, the state (done, working, blocked, or needs a decision), \
             any open questions, and the suggested next step, in a few plain lines. Then go on as before.]",
            how_to_report(remote))
}

/// A report for the home session from the session `id` (shown as `name`, on `computer`;
/// empty: this Mac).
pub fn report_message(text: &str, id: &str, name: &str, computer: &str) -> String {
    let name = quotable(name);
    let name = if name.is_empty() { id.to_string() } else { name };
    let computer = if computer.trim().is_empty() { "this Mac" } else { computer.trim() };
    format!("{REPORT_BEGINS}{name}\" ({id} on {computer}):]\n{}\n{REPORT_END}\n\
             [Tell the user in a few sentences which session this is, what it did and where it stands, so that they need not open it; \
             then ask with AskUserQuestion whether to go on, and what next.]",
            text.trim())
}

/// A report read back: the session's name and id, and what it said. None: `message` is no report.
#[derive(Clone, Debug, PartialEq)]
pub struct Report { pub name: String, pub id: String, pub text: String }

pub fn read_report(message: &str) -> Option<Report> {
    let rest = message.trim_start().strip_prefix(REPORT_BEGINS)?;
    let (name, rest) = rest.split_once("\" (")?;
    let (place, rest) = rest.split_once("):]")?;
    let id = place.split(" on ").next().unwrap_or(place).trim();
    let text = rest.split(REPORT_END).next().unwrap_or(rest).trim();
    (!id.is_empty()).then(|| Report { name: name.to_string(), id: id.to_string(), text: text.to_string() })
}

// ---- what the user said, as a conversation shows it ----

/// The notes the Mac and the phones put after the user's own words (see `said_at_the_mac`
/// and phone-link's `said_message` / `written_message`).
const NOTES: [&str; 3] = ["[Written on the phone \"", "[Said aloud to the phone \"", "[Said aloud at the Mac, not typed.]"];

/// The user's words without the note after them that says where they came from. Typed into
/// a terminal the note is on the same line; through a channel, after an empty line.
fn without_note(text: &str) -> String {
    let text = text.trim();
    let cut = NOTES.iter().filter_map(|note| text.rfind(note)).filter(|at| *at > 0).min();
    let words = match cut { Some(at) if text.ends_with(']') => text[..at].trim().to_string(), _ => text.to_string() };
    // And without the note of the lenses that rewrote them (`lenses::note`): shown as a tag.
    crate::lenses::without_note(&words)
}

/// A message to a session as a conversation shows it (the Mac's Sessions window, a phone's
/// chat): only the user's own words, without the wrapping the Mac and the home session put
/// around them. A message to pass on: "→ NAME: words"; a report: "Report from NAME"; a
/// request of the home session's: "Request from LABEL: words". Anything else as it is.
pub fn shown_words(text: &str) -> String {
    let t = text.trim();
    let upto = |rest: &str, end: &str| rest.split(end).next().unwrap_or(rest).trim().to_string();
    if let Some(rest) = t.strip_prefix("[Pass this to session \"") {
        if let Some((name, rest)) = rest.split_once("\" (") {
            if let Some((_, words)) = rest.split_once("word for word:]") {
                return format!("→ {name}: {}", without_note(&upto(words, RELAY_END)));
            }
        }
    }
    if let Some(report) = read_report(t) { return format!("Report from {}", report.name) }
    if let Some(rest) = t.strip_prefix("[Request from the home session \"") {
        if let (Some((label, _)), Some((_, words))) = (rest.split_once("\" ("), rest.split_once("from the user:]")) {
            return format!("Request from {label}: {}", upto(words, REQUEST_END));
        }
    }
    if let Some(rest) = t.strip_prefix("[The home session \"") {
        if let (Some((label, _)), Some((_, words))) = (rest.split_once("\" ("), rest.split_once("for a report, for the user:]")) {
            return format!("{label} asks for a report: {}", upto(words, REQUEST_END));
        }
    }
    without_note(t)
}

/// The phones that asked the home session for something that went to a session as a
/// request: its report is owed to them, as the home session tells of it. Kept a day.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Asked { session: String, phones: Vec<String>, at: f64 }

/// A request stays known this long for its report to go to the phones that asked.
pub const ASKED_KEPT: f64 = 86_400.0;

fn asked_file(data: &Path) -> PathBuf { data.join("home-asked.json") }
fn asked(data: &Path, now: f64) -> Vec<Asked> {
    std::fs::read(asked_file(data)).ok().and_then(|b| serde_json::from_slice::<Vec<Asked>>(&b).ok()).unwrap_or_default()
        .into_iter().filter(|a| now - a.at <= ASKED_KEPT).collect()
}

/// The home session (`home_id`) sent `session` a request: the phones waiting for the home
/// session's answer now are the ones it was for.
pub fn note_asked(data: &Path, session: &str, home_id: &str, now: f64) {
    let mut kept: Vec<Asked> = asked(data, now).into_iter().filter(|a| a.session != session).collect();
    kept.push(Asked { session: session.to_string(), phones: crate::owed::waiting_for(data, home_id), at: now });
    if let Ok(bytes) = serde_json::to_vec(&kept) { let _ = std::fs::write(asked_file(data), bytes); }
}

/// The phones whose request went to `session` (and that do not wait for another answer now).
pub fn asked_by(data: &Path, session: &str, now: f64) -> Vec<String> {
    asked(data, now).into_iter().find(|a| a.session == session).map(|a| a.phones).unwrap_or_default()
}

/// Send `message` to the session `id` of this Mac, or keep it until that session is idle
/// (Droid Ears types it in then, as it does for the home session). Err: it can never go there.
pub fn send_or_keep(data: &Path, sessions: &[Session], id: &str, message: &str) -> Result<Handed, String> {
    if message.trim().is_empty() { return Err("There is nothing to send.".into()) }
    let Some(session) = sessions.iter().find(|s| s.id == id) else { return Err("That session is no longer running.".into()) };
    if let Some(why) = crate::sessions::view_only(session) { return Err(why) }
    let asks_dir = data.join("asks");
    let mut kept = waiting(data);
    let queued = kept.iter().any(|w| w.session == id);
    if !queued && crate::sessions::why_not(session, &crate::asks::pending(&asks_dir)).is_none() {
        crate::sessions::send(sessions, &asks_dir, id, message)?;
        return Ok(Handed::Sent);
    }
    kept.push(Waiting { message: message.to_string(), at: now(), session: id.to_string(), pid: session.pid });
    keep_waiting(data, &kept);
    Ok(Handed::Waits)
}

/// A report from the session `from` (the one `claude-relay report` ran in) for the home
/// session: handed to it at once, or once it is idle; then owed to the phones whose request
/// it answers. Err: there is no home session here, or this is it.
pub fn report(data: &Path, sessions: &[Session], from: Option<&Session>, text: &str) -> Result<Handed, String> {
    if text.trim().is_empty() { return Err("There is nothing to report.".into()) }
    let settings = Settings::new(data.join("config"));
    let home = Home::read(&settings, data);
    if !home.on { return Err("No home session runs on this computer.".into()) }
    let home_id = find(sessions, &home.folder).map(|s| s.id.clone());
    if let (Some(from), Some(home_id)) = (from, &home_id) { if &from.id == home_id { return Err("This is the home session itself.".into()) } }
    let (id, name, computer) = match from {
        Some(s) => (s.id.clone(), shown_name(s), s.info.computer.clone()),
        None => ("unknown".to_string(), "a session".to_string(), String::new()),
    };
    let message = report_message(text, &id, &name, &computer);
    // Kept for the overview (`claude-relay status`, the Attention screens), whether it reaches
    // the home session now or later.
    if let Some(s) = from {
        let live: Vec<String> = sessions.iter().map(|s| s.id.clone()).collect();
        if let Err(e) = crate::reports::keep_report(data, &crate::reports::Who::of(s), text, now(), &live) { eprintln!("HOME: the report could not be kept ({e})") }
    }
    let handed = hand(data, sessions, &message)?;
    if let Some(home_id) = home_id {
        for phone in asked_by(data, &id, now()) {
            // A phone that waits for another answer now keeps waiting for that one.
            if crate::owed::awaited(data, &phone).map_or(true, |a| now() - a.at > WAITS_AT_MOST) { crate::owed::expect_answer(data, &phone, &home_id, &message) }
        }
    }
    Ok(handed)
}

// ---- keeping it running ----

/// A session that ran this long ended for a reason of its own, not because it could not start.
pub const STEADY: f64 = 120.0;
/// A start is given this long for Claude to start before it counts as gone.
pub const GRACE: f64 = 30.0;
/// After this many ends soon after starting, in a row, it is not started again by itself.
pub const MOST_QUICK_ENDS: u32 = 5;

/// How long to wait before starting it again, after `quick` ends in a row soon after a start.
pub fn back_off(quick: u32) -> f64 { if quick == 0 { 5.0 } else { (15.0 * 2f64.powi(quick as i32 - 1)).min(600.0) } }

/// What to do now.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Wait,
    /// Start Claude in its terminal, in the folder.
    Start,
    /// The folder changed: the session in the old one is no longer the home session (it may
    /// be ended); one starts in the new one at the next look.
    Moved { from: PathBuf },
    /// It ended too often too soon: no more starts until the setting changes or the app
    /// starts again.
    GiveUp,
}

/// The decisions of keeping it running, from what is seen at each look.
#[derive(Clone, Debug, Default)]
pub struct Keeper {
    folder: Option<PathBuf>,
    /// When the last start was made.
    started_at: Option<f64>,
    /// Ends soon after a start, in a row.
    quick: u32,
    /// When the next start is due, once it was seen gone.
    next_try: Option<f64>,
    pub given_up: bool,
}

impl Keeper {
    /// The start before does not count as one that ended soon: the next is made at once (a
    /// conversation that could not be resumed, started fresh instead).
    pub fn forgive(&mut self) { self.started_at = None; self.next_try = None; }

    /// `running`: the home session (or Claude in its tab) is there now.
    pub fn look(&mut self, home: &Home, running: bool, now: f64) -> Step {
        if !home.on { *self = Keeper::default(); return Step::Wait }
        if self.folder.as_ref() != Some(&home.folder) {
            let from = self.folder.replace(home.folder.clone());
            // Another folder: counted afresh.
            *self = Keeper { folder: self.folder.take(), ..Keeper::default() };
            if let Some(from) = from { return Step::Moved { from } }
        }
        if running {
            if self.started_at.is_some_and(|at| now - at >= STEADY) { self.quick = 0 }
            self.next_try = None;
            return Step::Wait;
        }
        if self.started_at.is_some_and(|at| now - at < GRACE) || self.given_up { return Step::Wait }
        let due = match self.next_try {
            Some(due) => due,
            None => {
                // Seen gone: was it soon after its start?
                match self.started_at {
                    Some(at) if now - at < STEADY => self.quick += 1,
                    Some(_) => self.quick = 0,
                    None => {}
                }
                if self.quick >= MOST_QUICK_ENDS { self.given_up = true; return Step::GiveUp }
                let due = if self.started_at.is_none() { now } else { now + back_off(self.quick) };
                self.next_try = Some(due);
                due
            }
        };
        if now < due { return Step::Wait }
        self.started_at = Some(now);
        self.next_try = None;
        Step::Start
    }
}

// ---- its conversation, across restarts ----

/// A conversation larger than this (its record, in bytes) is not taken up again: it starts
/// fresh, and the note (`FRESH_NOTE`) says where the record of the one before is.
pub const MOST_RESUMED: u64 = 40 * 1024 * 1024;
/// A resumed Claude that ends sooner than this could not take its conversation up.
pub const RESUME_FAILS_WITHIN: f64 = 10.0;
/// After this many resumed starts in a row that ended soon (`STEADY`), the next is fresh.
pub const MOST_QUICK_RESUMES: u32 = 2;
/// The note in its folder, written when it was started fresh instead of resumed.
pub const FRESH_NOTE: &str = "LAST-CONVERSATION.txt";

/// The conversation of Home's Claude Code, kept in the data folder to resume it by.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    /// Claude Code's id of the session.
    pub id: String,
    /// The folder it ran in.
    pub folder: String,
    /// Its record (a .jsonl in the profile's `projects`), once Claude Code named it.
    #[serde(default)]
    pub transcript: String,
    /// The profile's config folder it was started with.
    #[serde(default)]
    pub config: String,
    /// Not to be taken up again, and why (in words for the note): the next start is fresh.
    #[serde(default)]
    pub fresh: String,
}

fn conversation_file(data: &Path) -> PathBuf { data.join("home-conversation.json") }

/// The conversation kept, if any.
pub fn kept_conversation(data: &Path) -> Option<Conversation> {
    std::fs::read(conversation_file(data)).ok().and_then(|b| serde_json::from_slice::<Conversation>(&b).ok()).filter(|c| !c.id.is_empty())
}

fn keep_conversation(data: &Path, conversation: &Conversation) {
    if let Ok(bytes) = serde_json::to_vec(conversation) {
        let beside = data.join("home-conversation.json.new");
        if std::fs::write(&beside, bytes).is_ok() { let _ = std::fs::rename(&beside, conversation_file(data)); }
    }
}

/// Nothing to take up again: its folder changed.
pub fn forget_conversation(data: &Path) { let _ = std::fs::remove_file(conversation_file(data)); }

/// The kept conversation is not to be taken up again (`why`, for the note): the next start is fresh.
pub fn mark_fresh(data: &Path, why: &str) {
    if let Some(mut kept) = kept_conversation(data) {
        kept.fresh = why.to_string();
        keep_conversation(data, &kept);
    }
}

/// "Start Home fresh": its Claude ends now, and the keeper starts it again in a new
/// conversation (the one before stays in its record). Err: it is switched off.
pub fn start_fresh(data: &Path) -> Result<(), String> {
    let home = Home::read(&Settings::new(data.join("config")), data);
    if !home.on { return Err("The home session is switched off.".into()) }
    mark_fresh(data, "the user chose to start it fresh");
    crate::terminal::stop();
    crate::terminal::note(data, None);
    Ok(())
}

/// How it is started.
#[derive(Clone, Debug, PartialEq)]
pub enum Launch {
    /// In a new conversation of this id; `why`: why not the one before (None: there was none
    /// to take up, or resuming is off).
    Fresh { id: String, why: Option<String>, before: String },
    /// Its conversation `id` taken up again.
    Resume { id: String },
}

impl Launch {
    /// Claude Code's arguments for it.
    pub fn args(&self) -> Vec<String> {
        match self {
            Launch::Fresh { id, .. } => vec!["--session-id".into(), id.clone()],
            Launch::Resume { id } => vec!["--resume".into(), id.clone()],
        }
    }
}

/// How to start it in `folder`, with the profile `config`, from the conversation kept:
/// resumed when resuming is on, the conversation ran in the same folder and profile, it was
/// not marked fresh, its record is there and not larger than `MOST_RESUMED`; else fresh, as `new_id`.
pub fn launch(kept: Option<&Conversation>, resume_on: bool, folder: &Path, config: &Path, new_id: String) -> Launch {
    let fresh = |why: Option<String>, before: String| Launch::Fresh { id: new_id.clone(), why, before };
    let Some(kept) = kept.filter(|k| crate::sessions::safe(&k.id)) else { return fresh(None, String::new()) };
    if !resume_on || !same_folder(Path::new(&kept.folder), folder) { return fresh(None, String::new()) }
    let record = record_of(kept, folder, config);
    if !kept.fresh.is_empty() { return fresh(Some(kept.fresh.clone()), record) }
    if !kept.config.is_empty() && !same_folder(Path::new(&kept.config), config) {
        return fresh(Some(format!("it ran with another Claude profile ({})", kept.config)), kept.transcript.clone());
    }
    if record.is_empty() { return fresh(Some("its record could not be found".into()), String::new()) }
    let size = std::fs::metadata(&record).map_or(0, |m| m.len());
    if size > MOST_RESUMED {
        return fresh(Some(format!("it had grown too large to take up again ({} MB; at most {} MB)", size / (1024 * 1024), MOST_RESUMED / (1024 * 1024))), record);
    }
    Launch::Resume { id: kept.id.clone() }
}

/// The record of the kept conversation in the profile `config`: where Claude Code named it,
/// else where it keeps the records of `folder`. Empty: there is none.
fn record_of(kept: &Conversation, folder: &Path, config: &Path) -> String {
    if !kept.transcript.is_empty() && Path::new(&kept.transcript).is_file() && Path::new(&kept.transcript).starts_with(config) {
        return kept.transcript.clone();
    }
    crate::sessions::transcript_of(config, &folder.to_string_lossy(), &kept.id)
}

/// Why a resumed start that ended after `lasted` seconds, having written `words` last, did
/// not take its conversation up (None: it did, and ended for a reason of its own).
/// `quick_resumes`: resumed starts in a row that ended soon, this one counted.
pub fn resume_failed(lasted: f64, words: &str, quick_resumes: u32) -> Option<String> {
    let lower = words.to_lowercase();
    if lower.contains("no conversation found") || lower.contains("session not found") {
        return Some("Claude Code found no such conversation".into());
    }
    if lasted < RESUME_FAILS_WITHIN { return Some(format!("Claude ended {lasted:.0} seconds after it was asked to resume it")) }
    if quick_resumes >= MOST_QUICK_RESUMES { return Some(format!("Claude ended soon after resuming it, {quick_resumes} times in a row")) }
    None
}

/// After a start: a fresh one is kept as the conversation to take up next time, and its
/// folder gets the note on why the one before was not (or loses an old note).
fn started_as(data: &Path, how: &Launch, folder: &Path, config: &Path) {
    let Launch::Fresh { id, why, before } = how else { return };
    keep_conversation(data, &Conversation { id: id.clone(), folder: folder.to_string_lossy().into_owned(), transcript: String::new(),
                                            config: config.to_string_lossy().into_owned(), fresh: String::new() });
    let note = folder.join(FRESH_NOTE);
    match why {
        Some(why) => { let _ = std::fs::write(note, fresh_note(why, before)); }
        None => { let _ = std::fs::remove_file(note); }
    }
}

/// What the note says.
pub fn fresh_note(why: &str, before: &str) -> String {
    let record = if before.is_empty() { "Its record was not found.".to_string() }
                 else { format!("Its record (one JSON object a line) is at:\n{before}\nRead the end of it if you need to know where things stood.") };
    format!("Droid Ears started this home session fresh instead of taking up the conversation before: {why}.\n{record}\n\
             This file is written anew whenever that happens.\n")
}

/// Its Claude said who it is now (`id`, with its record): kept, to resume it by. A
/// conversation marked fresh stays so (its Claude is on its way out).
fn noticed(data: &Path, id: &str, transcript: &str, folder: &Path) {
    let kept = kept_conversation(data).unwrap_or_default();
    if !kept.fresh.is_empty() || !crate::sessions::safe(id) { return }
    let folder = folder.to_string_lossy().into_owned();
    if kept.id == id && kept.transcript == transcript && kept.folder == folder { return }
    keep_conversation(data, &Conversation { id: id.to_string(), transcript: transcript.to_string(), folder, ..kept });
}

/// Droid Ears kept no conversation before: after the update, the one its home session
/// had is the newest record of its folder in the profile `config`. Taken only when no
/// conversation is kept at all and a home session ran in Droid Ears' terminal before
/// (`terminal::noted`, left by the app of before): never after a change of folder, nor for a
/// folder no home session ran in.
fn took_over(data: &Path, folder: &Path, config: &Path) {
    if conversation_file(data).exists() || crate::terminal::noted(data).is_none() { return }
    let slug: String = folder.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let newest = std::fs::read_dir(config.join("projects").join(slug)).into_iter().flatten().flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl") && p.file_stem().is_some_and(|s| crate::sessions::safe(&s.to_string_lossy())))
        .filter_map(|p| std::fs::metadata(&p).and_then(|m| m.modified()).ok().map(|at| (at, p)))
        .max_by_key(|(at, _)| *at);
    let Some((_, record)) = newest else { return };
    let id = record.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    eprintln!("HOME: taking up the conversation it had before this version ({id})");
    keep_conversation(data, &Conversation { id, folder: folder.to_string_lossy().into_owned(), transcript: record.to_string_lossy().into_owned(),
                                            config: config.to_string_lossy().into_owned(), fresh: String::new() });
}

/// A new session id for Claude Code (a random UUID, version 4).
pub fn new_session_id() -> String {
    let mut bytes = [0u8; 16];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut bytes)).is_err() {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()) ^ (std::process::id() as u128) << 64;
        bytes = seed.to_le_bytes();
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

// ---- the keeper, in the app ----

/// What Settings shows of it.
fn status_cell() -> &'static Mutex<String> {
    static STATUS: OnceLock<Mutex<String>> = OnceLock::new();
    STATUS.get_or_init(|| Mutex::new(String::new()))
}
fn tell(status: impl Into<String>) {
    let status = status.into();
    let mut cell = status_cell().lock().unwrap();
    if *cell != status { eprintln!("HOME: {status}"); *cell = status; }
}
/// How the home session stands, in a sentence for Settings.
pub fn status() -> String { status_cell().lock().unwrap().clone() }

/// Start it in Droid Ears' terminal, in its folder: Claude Code as the user's login shell
/// finds it, or in the checks the program `terminal::PROGRAM_OVERRIDE` names.
fn start_in_terminal(folder: &Path, args: &[String], env: &[(String, String)]) -> Result<String, String> {
    crate::terminal::start(&program(), args, folder, env)
}

fn program() -> String {
    std::env::var(crate::terminal::PROGRAM_OVERRIDE).ok().filter(|p| !p.is_empty()).unwrap_or_else(crate::starting::claude_program)
}

/// The config folder Claude Code keeps its sessions in with this environment: the profile
/// `CLAUDE_CONFIG_DIR` names, else `.claude` in the user's home.
pub fn config_folder(env: &[(String, String)], user: &Path) -> PathBuf {
    env.iter().find(|(k, v)| k == "CLAUDE_CONFIG_DIR" && !v.trim().is_empty()).map(|(_, v)| PathBuf::from(v.trim()))
        .unwrap_or_else(|| user.join(".claude"))
}

/// Keep the home session running while it is switched on: look every few seconds, start it
/// when it is not there (with the keeper's pauses), and hand it what was said at the Mac and
/// waited for it. For a thread of its own; returns only when `stop` says so. Other programs
/// type into its terminal through this app from now on (`terminal::serve`), and ask it to
/// start sessions in the trusted project folders (`starting::serve_starts`: the home
/// session's `claude-relay start`).
pub fn keep(data: &Path, user: &Path, stop: &dyn Fn() -> bool) {
    let asks_dir = data.join("asks");
    crate::terminal::serve(data);
    crate::starting::serve_starts(data, user);
    crate::terminal::end_at_exit();
    let mut keeper = Keeper::default();
    // The last start resumed its conversation; and how many resumed starts in a row ended soon.
    let mut resumed = false;
    let mut quick_resumes = 0u32;
    let mut idle_before = false;
    // The sessions that could take a message at the look before.
    let mut idle_ids: Vec<String> = vec![];
    while !stop() {
        // Reminders ring whether the home session runs or not: they are the user's.
        crate::reminders::look(data, now());
        let settings = Settings::new(data.join("config"));
        let home = Home::read(&settings, data);
        if !home.on {
            keeper.look(&home, false, now());
            // Switched off: its Claude ends, as when its window is closed.
            if crate::terminal::running() { crate::terminal::stop(); crate::terminal::note(data, None); eprintln!("HOME: switched off, its Claude was ended"); }
            tell("Off.");
        } else {
            let sessions = crate::sessions::local(user, &asks_dir, crate::sessions::ps_procs);
            let found = find(&sessions, &home.folder);
            let running = crate::terminal::running();
            if resumed && !running {
                // The conversation it was to take up again could not be: the next start is a fresh one.
                resumed = false;
                let lasted = crate::terminal::lasted().or_else(crate::terminal::since_start).map_or(0.0, |d| d.as_secs_f64());
                if lasted < STEADY { quick_resumes += 1 } else { quick_resumes = 0 }
                if let Some(why) = resume_failed(lasted, &crate::terminal::last_words(4096), quick_resumes) {
                    eprintln!("HOME: its conversation could not be resumed ({why}); it starts fresh");
                    mark_fresh(data, &why);
                    quick_resumes = 0;
                    keeper.forgive();
                }
            }
            match keeper.look(&home, running, now()) {
                Step::Wait => {}
                Step::GiveUp => tell(format!("Stopped starting it: it ended {MOST_QUICK_ENDS} times soon after starting. Its last words are in its terminal (Sessions window); switch it off and on to try again.")),
                Step::Moved { .. } => {
                    // The one in the old folder ends; one starts in the new folder at the next
                    // look, with a conversation of its own. The old folder is left as it is.
                    crate::terminal::stop();
                    crate::terminal::note(data, None);
                    forget_conversation(data);
                    resumed = false;
                    tell(format!("Moving to {}.", home.folder.display()));
                }
                Step::Start => {
                    let program = program();
                    let env = crate::terminal::environment(std::env::vars(), &program, crate::terminal::login_path().as_deref());
                    let config = config_folder(&env, user);
                    let resume_on = settings.get_or(RESUME_KEY, "on") != "off";
                    if resume_on { took_over(data, &home.folder, &config) }
                    let how = launch(kept_conversation(data).as_ref(), resume_on, &home.folder, &config, new_session_id());
                    let started = prepare(&home.folder, &home.label()).map_err(|e| format!("Its folder could not be made ({e})."))
                        .and_then(|_| start_in_terminal(&home.folder, &how.args(), &env));
                    match started {
                        Ok(tty) => {
                            crate::terminal::note(data, crate::terminal::pid().map(|pid| crate::terminal::Noted { pid, tty: tty.clone() }));
                            resumed = matches!(how, Launch::Resume { .. });
                            if !resumed { quick_resumes = 0 }
                            started_as(data, &how, &home.folder, &config);
                            let what = if resumed { "Resumed its conversation" } else { "Started" };
                            tell(format!("{what} in Droid Ears' terminal ({tty}), in {}.", home.folder.display()))
                        }
                        Err(why) => tell(format!("Not started: {why}")),
                    }
                }
            }
            match found {
                Some(session) => {
                    // Its id now (Claude Code gives it another after /clear), to resume it by.
                    if session.place == crate::terminal::PLACE && crate::terminal::pid() == Some(session.pid) {
                        noticed(data, &session.id, &session.transcript, &home.folder);
                    }
                    tell(format!("Running in {} ({}).", home.folder.display(), if session.status == "idle" { "idle" } else { "working" }));
                    // What waited for it goes once it was idle at two looks in a row.
                    let idle = crate::sessions::why_not(session, &crate::asks::pending(&asks_dir)).is_none();
                    if idle && idle_before { hand_waiting(data, &sessions, session); }
                    idle_before = idle;
                }
                None => idle_before = false,
            }
            // Requests the home session sent to sessions that were busy.
            let pending = crate::asks::pending(&asks_dir);
            let able: Vec<String> = sessions.iter().filter(|s| crate::sessions::why_not(s, &pending).is_none()).map(|s| s.id.clone()).collect();
            for id in hand_requests(data, &sessions, now(), |s| idle_ids.contains(&s.id),
                                    |s, message| crate::sessions::send(&sessions, &asks_dir, &s.id, message)) {
                eprintln!("HOME: a request that waited went to session {id}");
            }
            idle_ids = able;
        }
        for _ in 0..15 { if stop() { return } std::thread::sleep(std::time::Duration::from_millis(200)) }
    }
}

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

// ---- what was said at the Mac, for it ----

/// A message waits no longer than this for the home session; then it is dropped.
pub const WAITS_AT_MOST: f64 = 1800.0;

/// A message kept until its session can take it: the home session's (`session` empty), or a
/// request the home session sent to another session of this Mac (`claude-relay request`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Waiting {
    message: String,
    at: f64,
    #[serde(default)]
    session: String,
    /// Its Claude Code process: Claude Code may give the session another id meanwhile.
    #[serde(default)]
    pid: u32,
}

fn waiting_file(data: &Path) -> PathBuf { data.join("home-waiting.json") }
fn waiting(data: &Path) -> Vec<Waiting> { std::fs::read(waiting_file(data)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
fn keep_waiting(data: &Path, kept: &[Waiting]) {
    if kept.is_empty() { let _ = std::fs::remove_file(waiting_file(data)); return }
    if let Ok(bytes) = serde_json::to_vec(kept) { let _ = std::fs::write(waiting_file(data), bytes); }
}

/// The oldest message that waited for the home session, typed in now; those that waited too
/// long are dropped.
fn hand_waiting(data: &Path, sessions: &[Session], session: &Session) {
    let mut kept: Vec<Waiting> = waiting(data).into_iter().filter(|w| !w.session.is_empty() || now() - w.at <= WAITS_AT_MOST).collect();
    let Some(first) = kept.iter().position(|w| w.session.is_empty()) else { keep_waiting(data, &kept); return };
    let first = kept.remove(first);
    match crate::sessions::send(sessions, &data.join("asks"), &session.id, &first.message) {
        Ok(()) => eprintln!("HOME: a message that waited went to the home session"),
        Err(why) => eprintln!("HOME: a message that waited did not go: {why}"),
    }
    keep_waiting(data, &kept);
}

/// The requests that wait for other sessions: the oldest of each typed in once `settled` says
/// the session could take one at the look before too. One that can never go (its session
/// ended, or stayed busy too long) is dropped, and the home session told. Answers what went.
fn hand_requests(data: &Path, sessions: &[Session], now: f64, settled: impl Fn(&Session) -> bool,
                 send: impl Fn(&Session, &str) -> Result<(), String>) -> Vec<String> {
    let asks = crate::asks::pending(&data.join("asks"));
    let mut kept = vec![];
    let mut went = vec![];
    let mut dropped = vec![];
    let mut served: Vec<u32> = vec![];
    for one in waiting(data) {
        if one.session.is_empty() { kept.push(one); continue }
        let session = sessions.iter().find(|s| s.id == one.session)
            .or_else(|| sessions.iter().find(|s| one.pid != 0 && s.pid == one.pid && s.info.computer.is_empty()));
        let Some(session) = session else { dropped.push((one, "it ended before it could take it".to_string())); continue };
        if now - one.at > WAITS_AT_MOST { dropped.push((one, "it was still busy after half an hour".to_string())); continue }
        if served.contains(&session.pid) || crate::sessions::why_not(session, &asks).is_some() || !settled(session) { kept.push(one); continue }
        served.push(session.pid);
        match send(session, &one.message) {
            Ok(()) => went.push(session.id.clone()),
            Err(why) => dropped.push((one, why)),
        }
    }
    for (one, why) in dropped {
        let first: String = typed_line(&one.message).chars().take(160).collect();
        kept.push(Waiting { message: format!("[Not delivered to session {}: {why}. It began: {first}]", one.session), at: now, session: String::new(), pid: 0 });
    }
    keep_waiting(data, &kept);
    went
}

fn typed_line(text: &str) -> String { crate::sessions::typed_text(text) }

/// What was said at the Mac after the wake word, as the message for the home session.
pub fn said_at_the_mac(text: &str) -> String {
    format!("{}\n\n[Said aloud at the Mac, not typed.]", text.trim())
}

/// What became of something said for the home session.
#[derive(Clone, Debug, PartialEq)]
pub enum Handed {
    /// It went to it.
    Sent,
    /// It waits on this Mac: the session is working, or not running yet. It goes once it is idle.
    Waits,
}

/// Hand `message` to the home session: at once when it can take one, else kept until it
/// can (also while it is starting). Err: there is no home session (it is switched off), or
/// nothing to send.
pub fn hand(data: &Path, sessions: &[Session], message: &str) -> Result<Handed, String> {
    if message.trim().is_empty() { return Err("There is nothing to send.".into()) }
    let settings = Settings::new(data.join("config"));
    let home = Home::read(&settings, data);
    if !home.on { return Err("The home session is switched off (Droid Ears › Settings › Claude).".into()) }
    let asks_dir = data.join("asks");
    let mut kept = waiting(data);
    let queued = kept.iter().any(|w| w.session.is_empty());
    let free = find(sessions, &home.folder).filter(|s| !queued && crate::sessions::why_not(s, &crate::asks::pending(&asks_dir)).is_none());
    if let Some(session) = free {
        if crate::sessions::send(sessions, &asks_dir, &session.id, message).is_ok() { return Ok(Handed::Sent) }
    }
    kept.push(Waiting { message: message.to_string(), at: now(), session: String::new(), pid: 0 });
    keep_waiting(data, &kept);
    Ok(Handed::Waits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("relay-home-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn its_folder_and_name_come_from_the_settings() {
        let data = scratch("settings");
        let settings = Settings::new(data.join("config"));
        let home = Home::read(&settings, &data);
        assert_eq!(home, Home { on: false, folder: data.join("home"), name: String::new() }, "off, in the data folder, unnamed, until the user says");
        assert_eq!(home.label(), "Home");
        set_folder(&settings, "/Users/me/assistant/").unwrap();
        settings.set(SWITCH, "on").unwrap();
        let home = Home::read(&settings, &data);
        assert!(home.on);
        assert_eq!(home.folder, PathBuf::from("/Users/me/assistant"));
        for wrong in ["relative/folder", "/Users/me/it's", "/Users/me/back\\slash"] { assert!(set_folder(&settings, wrong).is_err(), "{wrong}") }
        assert_eq!(Home::read(&settings, &data).folder, PathBuf::from("/Users/me/assistant"), "a refused folder changes nothing");
        set_folder(&settings, "").unwrap();
        assert_eq!(Home::read(&settings, &data).folder, data.join("home"), "empty: the default again");
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn its_name_is_the_first_wake_word() {
        assert_eq!(names_with("claudito,clato", "", "Jarvis"), "Jarvis,claudito,clato");
        assert_eq!(names_with("Jarvis,claudito,clato", "Jarvis", "Friday"), "Friday,claudito,clato", "the old name goes");
        assert_eq!(names_with("claudito,jarvis", "", "Jarvis"), "Jarvis,claudito", "not twice");
        assert_eq!(names_with("Friday,claudito", "Friday", ""), "claudito", "no name: only the old one goes");
        let data = scratch("name");
        let settings = Settings::new(data.join("config"));
        settings.set("ears_names", "claudito,clato").unwrap();
        assert_eq!(set_name(&settings, " Jarvis, ").unwrap(), "Jarvis,claudito,clato");
        assert_eq!(Home::read(&settings, &data).label(), "Jarvis");
        assert_eq!(set_name(&settings, "Friday").unwrap(), "Friday,claudito,clato");
        assert_eq!(settings.get("ears_names").as_deref(), Some("Friday,claudito,clato"));
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn its_folder_gets_the_guide_of_now_and_keeps_the_users_own_text() {
        let data = scratch("guide");
        let folder = data.join("home");
        assert!(prepare(&folder, "Jarvis").unwrap(), "made, with its CLAUDE.md");
        let file = folder.join("CLAUDE.md");
        let text = std::fs::read_to_string(&file).unwrap();
        for part in ["\"Jarvis\"", "claude-relay sessions", "claude-relay request SESSION_ID TEXT", "claude-relay request-report SESSION_ID",
                     "claude-relay say SESSION_ID TEXT", "AskUserQuestion", "ListAgents", "[Report for Home from session", REPORT_END, GUIDE_BEGIN, GUIDE_END,
                     "claude-relay projects [WORDS]", "claude-relay start PROJECT [--name TITLE] [TEXT]", "STARTED SESSION_ID TITLE", "AMBIGUOUS",
                     "never in another folder", "tasks.md", "notes.md", "reminders.json", "never edit it",
                     "claude-relay remind WHEN TEXT [--alarm] [--repeat daily|weekdays|weekly]", "claude-relay reminders", "claude-relay forget ID",
                     "claude-relay snooze ID [10m]", "Read `tasks.md` and `notes.md` when you start"] {
            assert!(text.contains(part), "{part}")
        }
        assert!(GUIDE_BEGIN.contains(" v7:"));
        for part in ["## The status of everything", "claude-relay status ", "claude-relay status --all", "claude-relay status --json", "`stale`", "request-report SESSION_ID` rather than guessing"] {
            assert!(text.contains(part), "{part}")
        }
        // Its own files are made beside the guide, and a start later leaves them as they are.
        for name in ["tasks.md", "notes.md", "reminders.json"] { assert!(folder.join(name).exists(), "{name}") }
        std::fs::write(folder.join("tasks.md"), "- [ ] Mine\n").unwrap();
        prepare(&folder, "Jarvis").unwrap();
        assert_eq!(std::fs::read_to_string(folder.join("tasks.md")).unwrap(), "- [ ] Mine\n");
        assert!(!prepare(&folder, "Jarvis").unwrap(), "the guide of now already: not written again");
        // The guide of an earlier version, between its lines: written anew, as v7.
        let v6 = text.replace(GUIDE_BEGIN, &GUIDE_BEGIN.replace(" v7:", " v6:")).replace("## The status of everything", "## Gone");
        std::fs::write(&file, &v6).unwrap();
        assert!(prepare(&folder, "Jarvis").unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "v6 becomes v7");
        // The user's own notes around the guide stay; the guide between its lines is written anew.
        let older = text.replace("Your job is to orchestrate", "Your old job");
        std::fs::write(&file, format!("My notes first.\n\n{older}\nMy notes after.\n")).unwrap();
        assert!(prepare(&folder, "Jarvis").unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("My notes first.\n\n{}\nMy notes after.\n", guide("Jarvis")));
        // A guide of 0.17 or before that nobody changed is replaced whole.
        for old in earlier_guides("Jarvis") {
            assert!(old.starts_with("# Jarvis: the home session") && old.contains("## Memory"));
            std::fs::write(&file, &old).unwrap();
            assert!(prepare(&folder, "Jarvis").unwrap());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), guide("Jarvis"));
        }
        assert!(earlier_guides("Jarvis")[0].contains("[Pass this") && !earlier_guides("Jarvis")[1].contains("[Pass this"), "0.17's, and the one before");
        // One the user changed, from before the lines: kept whole, the guide of now after it.
        let changed = format!("{}\nAlways answer in Spanish.\n", earlier_guides("Jarvis")[1]);
        std::fs::write(&file, &changed).unwrap();
        assert!(prepare(&folder, "Jarvis").unwrap());
        let now = std::fs::read_to_string(&file).unwrap();
        assert!(now.starts_with(changed.trim_end()) && now.contains("Always answer in Spanish.") && now.contains(GUIDE_BEGIN) && now.trim_end().ends_with(GUIDE_END), "{now}");
        assert!(now.contains(&format!("Always answer in Spanish.\n\n{CHANGED_BEFORE}\n\n{GUIDE_BEGIN}")));
        assert!(!prepare(&folder, "Jarvis").unwrap(), "and then left as it is");
        // Renamed: the guide follows the name.
        assert!(prepare(&folder, "Friday").unwrap());
        assert!(std::fs::read_to_string(&file).unwrap().contains("You are \"Friday\""));
        assert!(!folder.join("CLAUDE.md.new").exists());
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn it_is_the_session_in_its_folder_on_this_mac() {
        let session = |id: &str, cwd: &str, computer: &str, updated: f64| {
            let mut s = Session { id: id.into(), updated, ..Default::default() };
            s.info.cwd = cwd.into(); s.info.computer = computer.into();
            s
        };
        let all = [session("a", "/Users/me/shop", "", 5.0), session("b", "/Users/me/home/", "", 1.0), session("c", "/Users/me/home", "", 3.0),
                   session("d", "/Users/me/home", "Studio", 9.0)];
        assert_eq!(find_with(&all, Path::new("/Users/me/home"), false).map(|s| s.id.as_str()), Some("c"), "this Mac's, heard from last; another computer's never");
        assert_eq!(find_with(&all[..1], Path::new("/Users/me/home"), false), None);
        // After an update, the home session of before may still run in an iTerm2 tab in the
        // same folder: the one in Droid Ears' terminal is the home session, however old.
        let mut own = session("e", "/Users/me/home", "", 0.5);
        own.place = crate::terminal::PLACE.into();
        let with_own = [all[2].clone(), own, all[1].clone()];
        assert_eq!(find_with(&with_own, Path::new("/Users/me/home"), false).map(|s| s.id.as_str()), Some("e"));
        assert_eq!(find_with(&with_own, Path::new("/Users/me/home"), true).map(|s| s.id.as_str()), Some("e"));
        // Its terminal runs, and its Claude has not said who it is yet: not the old one meanwhile.
        assert_eq!(find_with(&all, Path::new("/Users/me/home"), true), None);
    }

    #[test]
    fn spoken_words_go_home_and_talk_goes_home_unless_another_was_picked() {
        // After the wake word: always the home session while it is on, even when it is not
        // running (then it waits for it), never another one.
        assert_eq!(spoken_to(true, Some("h")), Spoken::Home(Some("h")));
        assert_eq!(spoken_to(true, None), Spoken::Home(None));
        assert_eq!(spoken_to(false, Some("h")), Spoken::Otherwise);
        // The Talk button: the session picked on the phone, else the home session.
        let sessions = [("a".to_string(), true), ("h".to_string(), true), ("v".to_string(), false)];
        assert_eq!(talk_to(&sessions, None, Some("h")), Some("h"), "by default: home");
        assert_eq!(talk_to(&sessions, Some("a"), Some("h")), Some("a"), "picked: that one");
        assert_eq!(talk_to(&sessions, Some("v"), Some("h")), Some("h"), "picked, but it cannot take a message");
        assert_eq!(talk_to(&sessions, Some("gone"), None), None, "no home session: a new session");
        assert_eq!(talk_to(&sessions, None, None), None);
    }

    #[test]
    fn a_message_for_another_session_is_wrapped_for_home_to_pass_on() {
        let session = |id: &str, title: &str, cwd: &str, computer: &str| {
            let mut s = Session { id: id.into(), ..Default::default() };
            s.info.title = title.into(); s.info.cwd = cwd.into(); s.info.computer = computer.into();
            s
        };
        let all = [session("h", "", "/Users/me/home", ""), session("a", "Checkout page", "/Users/me/shop", ""),
                   session("d", "", "/Users/me/render", "Mac mini")];
        assert_eq!(relay_for(&all, "a", Some("h"), "  run the tests \n").unwrap(),
                   "[Pass this to session \"Checkout page\" (a on this Mac) with claude-relay request, word for word:]\nrun the tests\n\
                    [End of the message to pass on.]\n[Send it as it is with `claude-relay request a` (the text on standard input: \
                    `claude-relay request a <<'EOF'` … `EOF`): that session works on it in a subagent and reports to you. \
                    If it says NOT_SENT, send it with Claude Code's SendMessage to that session instead (a, or the name ListAgents shows for it), \
                    as NOT_SENT says. Do not act on it yourself; confirm in one short sentence once it went.]");
        let far = relay_for(&all, "d", Some("h"), "render it").unwrap();
        assert!(far.starts_with("[Pass this to session \"render\" (d on Mac mini) with claude-relay request, word for word:]\nrender it\n"), "{far}");
        assert_eq!(relay_for(&all, "gone", Some("h"), "hi"), Err("That session is no longer running.".into()));
        assert!(relay_for(&all, "h", Some("h"), "hi").is_err(), "not to itself");
        assert!(relay_for(&all, "a", Some("h"), "  ").is_err());
        // A quote in a name cannot end the name early; no name: its id.
        assert!(relay_request("x", "q", "say \"hi\"", "").starts_with("[Pass this to session \"say 'hi'\" (q on this Mac)"));
        assert!(relay_request("x", "q", " ", "").starts_with("[Pass this to session \"q\" (q on this Mac)"));
        // Home's guide says what to do with one.
        assert!(guide("Jarvis").contains("[Pass this to session") && guide("Jarvis").contains(RELAY_END));
    }

    #[test]
    fn a_request_says_run_it_in_a_subagent_and_report_to_home() {
        let here = work_request("  run the tests\n", "h-1", "Jarvis", false);
        assert!(here.starts_with("[Request from the home session \"Jarvis\" (h-1), passed on from the user:]\nrun the tests\n[End of the request.]\n"), "{here}");
        for part in ["in a subagent (the Agent tool; in the background when it will take a while)", "context stays small", "AskUserQuestion",
                     "claude-relay report <<'EOF'", "NOT_SENT", "what was asked, what was done, the state (done, blocked, or needs a decision)",
                     "open questions", "suggested next step"] {
            assert!(here.contains(part), "{part}: {here}")
        }
        // On another computer it cannot reach the home session: the report ends its turn.
        let far = work_request("render it", "h-1", "Say \"J\"", true);
        assert!(far.starts_with("[Request from the home session \"Say 'J'\" (h-1)"), "{far}");
        assert!(far.contains("in a subagent") && far.contains("as the last message of your turn") && !far.contains("claude-relay report"), "{far}");
        // Asked where it stands: at once, by itself, no new work.
        let asked = report_request("", "h-1", "Jarvis", false);
        assert!(asked.starts_with("[The home session \"Jarvis\" (h-1) asks this session for a report, for the user:]\nWhere does your work stand?\n[End of the request.]"), "{asked}");
        for part in ["without a subagent and without starting new work", "claude-relay report <<'EOF'", "(done, working, blocked, or needs a decision)", "Then go on as before."] {
            assert!(asked.contains(part), "{part}")
        }
        assert!(report_request("did the deploy finish?", "h-1", "Jarvis", true).contains("\ndid the deploy finish?\n") );
        // Typed into a terminal it is one line, and still says all of it.
        let typed = crate::sessions::typed_text(&here);
        assert!(!typed.contains('\n') && typed.contains("[End of the request.] [Run this request in a subagent"));
    }

    #[test]
    fn a_report_for_home_says_where_it_is_from_and_is_read_back() {
        let message = report_message(" Tests pass (42). Pushed nothing.\nNext: deploy? ", "a-1", "Checkout \"page\"", "");
        assert_eq!(message.lines().next(), Some("[Report for Home from session \"Checkout 'page'\" (a-1 on this Mac):]"));
        assert!(message.contains("Tests pass (42). Pushed nothing.\nNext: deploy?\n[End of the report.]\n[Tell the user in a few sentences"));
        assert!(message.contains("ask with AskUserQuestion whether to go on"));
        assert_eq!(read_report(&message), Some(Report { name: "Checkout 'page'".into(), id: "a-1".into(), text: "Tests pass (42). Pushed nothing.\nNext: deploy?".into() }));
        // Typed in, one line: still read.
        let typed = crate::sessions::typed_text(&report_message("done", "d-2", "render", "Mac mini"));
        assert_eq!(read_report(&typed), Some(Report { name: "render".into(), id: "d-2".into(), text: "done".into() }));
        assert_eq!(read_report("run the tests"), None);
        assert_eq!(read_report(&relay_request("x", "a", "b", "")), None);
        assert!(guide("Jarvis").contains(REPORT_BEGINS) && guide("Jarvis").contains(REPORT_END));
    }

    fn live(id: &str, cwd: &str, status: &str, pid: u32) -> Session {
        let mut s = Session { id: id.into(), status: status.into(), place: "iterm".into(), tty: "/dev/ttys999".into(), pid, ..Default::default() };
        s.info.cwd = cwd.into();
        s
    }

    #[test]
    fn a_request_for_a_busy_session_waits_and_goes_once_it_is_idle() {
        let data = scratch("requests");
        let busy = live("a", "/Users/me/shop", "busy", 11);
        assert_eq!(send_or_keep(&data, &[busy.clone()], "a", "first"), Ok(Handed::Waits));
        assert_eq!(send_or_keep(&data, &[busy.clone()], "a", "second"), Ok(Handed::Waits));
        assert_eq!(send_or_keep(&data, &[busy.clone()], "gone", "x"), Err("That session is no longer running.".into()));
        let mut app = busy.clone(); app.id = "v".into(); app.place = "app".into();
        assert!(send_or_keep(&data, &[app], "v", "x").unwrap_err().contains("Claude app"));
        let sent = std::cell::RefCell::new(vec![]);
        let send = |s: &Session, m: &str| { sent.borrow_mut().push((s.id.clone(), m.to_string())); Ok(()) };
        // Busy: nothing goes. Idle, but not at the look before: still nothing.
        assert!(hand_requests(&data, &[busy.clone()], now(), |_| true, send).is_empty());
        let idle = live("a", "/Users/me/shop", "idle", 11);
        assert!(hand_requests(&data, &[idle.clone()], now(), |_| false, send).is_empty());
        // Idle at two looks: the oldest goes, one per look.
        assert_eq!(hand_requests(&data, &[idle.clone()], now(), |_| true, send), ["a"]);
        // Claude Code gave the session another id meanwhile: found by its process.
        let renamed = live("a2", "/Users/me/shop", "idle", 11);
        assert_eq!(hand_requests(&data, &[renamed], now(), |_| true, send), ["a2"]);
        assert_eq!(*sent.borrow(), [("a".to_string(), "first".to_string()), ("a2".to_string(), "second".to_string())]);
        assert!(waiting(&data).is_empty());
        // One whose session ended is dropped, and the home session told.
        assert_eq!(send_or_keep(&data, &[busy], "a", "run the tests"), Ok(Handed::Waits));
        assert!(hand_requests(&data, &[], now(), |_| true, send).is_empty());
        let kept = waiting(&data);
        assert_eq!(kept.len(), 1);
        assert!(kept[0].session.is_empty() && kept[0].message.contains("Not delivered to session a: it ended before it could take it. It began: run the tests"), "{:?}", kept[0]);
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn a_report_goes_to_home_and_is_owed_to_the_phone_that_asked() {
        let data = scratch("report");
        let settings = Settings::new(data.join("config"));
        let shop = live("a", "/Users/me/shop", "idle", 11);
        assert!(report(&data, &[shop.clone()], Some(&shop), "done").unwrap_err().contains("No home session"));
        settings.set(SWITCH, "on").unwrap();
        let folder = default_folder(&data).to_string_lossy().into_owned();
        let home = live("h", &folder, "busy", 12);
        let sessions = [home.clone(), shop.clone()];
        assert!(report(&data, &sessions, Some(&home), "x").unwrap_err().contains("home session itself"));
        assert!(report(&data, &sessions, Some(&shop), " ").is_err());
        // The phone "kitchen" waits for the home session's answer as it hands the request on.
        std::fs::create_dir_all(data.join("devices/kitchen")).unwrap();
        std::fs::create_dir_all(data.join("devices/desk")).unwrap();
        crate::owed::expect_answer(&data, "kitchen", "h", "run the tests in the shop");
        crate::owed::expect_answer(&data, "desk", "other", "something else");
        note_asked(&data, "a", "h", now());
        assert_eq!(asked_by(&data, "a", now()), ["kitchen"]);
        assert!(asked_by(&data, "a", now() + ASKED_KEPT + 1.0).is_empty(), "known a day");
        crate::owed::answer_done(&data, "kitchen");
        // The home session is busy: the report waits for it, and is owed to the phone.
        assert_eq!(report(&data, &sessions, Some(&shop), "Tests pass."), Ok(Handed::Waits));
        let kept = waiting(&data);
        assert_eq!(kept.len(), 1);
        assert!(kept[0].session.is_empty() && kept[0].message.starts_with("[Report for Home from session \"shop\" (a on this Mac):]\nTests pass.\n"), "{:?}", kept[0]);
        let owed = crate::owed::awaited(&data, "kitchen").unwrap();
        assert_eq!(owed.session, "h");
        assert!(kept[0].message.starts_with(&owed.text));
        assert_eq!(crate::owed::awaited(&data, "desk").unwrap().session, "other", "another phone's own question stays its");
        // A phone that waits for another answer meanwhile keeps waiting for that one.
        crate::owed::expect_answer(&data, "kitchen", "h", "what time is it");
        report(&data, &sessions, Some(&shop), "Deployed.").unwrap();
        assert_eq!(crate::owed::awaited(&data, "kitchen").unwrap().text, "what time is it");
        // Both reports are kept for the overview, the newest last; none of the home session's own.
        let kept = crate::reports::load(&data, "a").unwrap();
        assert_eq!(kept.reports.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["Tests pass.", "Deployed."]);
        assert_eq!(kept.folder, "/Users/me/shop");
        assert!(crate::reports::load(&data, "h").is_none());
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn it_is_started_once_and_again_after_it_ends_with_growing_pauses_never_in_a_loop() {
        let on = Home { on: true, folder: PathBuf::from("/Users/me/home"), name: String::new() };
        let mut k = Keeper::default();
        assert_eq!(k.look(&on, false, 100.0), Step::Start, "at once the first time");
        assert_eq!(k.look(&on, false, 110.0), Step::Wait, "Claude is still starting in the tab");
        assert_eq!(k.look(&on, true, 115.0), Step::Wait);
        assert_eq!(k.look(&on, true, 500.0), Step::Wait, "it runs: nothing to do");
        // It ran a good while, then the tab was closed: started again after a short pause.
        assert_eq!(k.look(&on, false, 600.0), Step::Wait);
        assert_eq!(k.look(&on, false, 600.0 + back_off(0)), Step::Start);
        // Now it ends soon after each start: the pauses grow, then it is left alone.
        let mut at = 600.0 + back_off(0);
        let mut pauses = vec![];
        loop {
            at += GRACE;
            match k.look(&on, false, at) {
                Step::GiveUp => break,
                Step::Wait => {}
                other => panic!("{other:?} at {at}"),
            }
            let mut waited = 0.0;
            while k.look(&on, false, at + waited) != Step::Start { waited += 1.0; assert!(waited < 1000.0) }
            pauses.push(waited);
            at += waited;
        }
        assert_eq!(pauses, [15.0, 30.0, 60.0, 120.0], "four restarts, each after a longer pause");
        assert!(k.given_up);
        assert_eq!(k.look(&on, false, at + 5000.0), Step::Wait, "given up: no more tabs");
        // Switched off and on again: counted afresh.
        let off = Home { on: false, ..on.clone() };
        assert_eq!(k.look(&off, false, at + 5001.0), Step::Wait);
        assert_eq!(k.look(&on, false, at + 5002.0), Step::Start);
    }

    #[test]
    fn a_new_folder_moves_it_and_counts_afresh() {
        let one = Home { on: true, folder: PathBuf::from("/Users/me/home"), name: String::new() };
        let two = Home { folder: PathBuf::from("/Users/me/other"), ..one.clone() };
        let mut k = Keeper::default();
        assert_eq!(k.look(&one, false, 10.0), Step::Start);
        assert_eq!(k.look(&one, true, 20.0), Step::Wait);
        assert_eq!(k.look(&two, true, 30.0), Step::Moved { from: PathBuf::from("/Users/me/home") });
        // Not running in the new one yet: started there at once.
        assert_eq!(k.look(&two, false, 33.0), Step::Start);
    }

    #[test]
    fn its_conversation_is_resumed_from_the_same_folder_and_profile_else_started_fresh() {
        let data = scratch("resume");
        let (folder, config) = (data.join("home"), data.join("user/.claude"));
        let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
        let record = config.join("projects").join(folder.to_string_lossy().replace(|c: char| !c.is_ascii_alphanumeric(), "-")).join(format!("{id}.jsonl"));
        std::fs::create_dir_all(record.parent().unwrap()).unwrap();
        std::fs::write(&record, "{}\n").unwrap();
        assert_eq!(kept_conversation(&data), None, "nothing kept yet");
        let fresh = |l: &Launch| match l { Launch::Fresh { id, why, .. } => Some((id.clone(), why.clone())), _ => None };
        assert_eq!(fresh(&launch(None, true, &folder, &config, "new".into())), Some(("new".into(), None)), "none kept: fresh, no note");
        // Kept, and read back.
        let kept = Conversation { id: id.into(), folder: folder.to_string_lossy().into(), transcript: String::new(), config: config.to_string_lossy().into(), fresh: String::new() };
        keep_conversation(&data, &kept);
        assert_eq!(kept_conversation(&data).as_ref(), Some(&kept));
        // Same folder and profile, its record there (found by folder and id): resumed.
        let how = launch(Some(&kept), true, &folder, &config, "new".into());
        assert_eq!(how, Launch::Resume { id: id.into() });
        assert_eq!(how.args(), ["--resume", id]);
        assert_eq!(launch(Some(&kept), true, Path::new(&format!("{}/", folder.display())), &config, "new".into()), how, "the same folder, written otherwise");
        // Resuming switched off, another folder: fresh, nothing to note.
        assert_eq!(fresh(&launch(Some(&kept), false, &folder, &config, "new".into())), Some(("new".into(), None)));
        assert_eq!(fresh(&launch(Some(&kept), true, &data.join("elsewhere"), &config, "new".into())), Some(("new".into(), None)));
        assert_eq!(launch(None, true, &folder, &config, "n2".into()).args(), ["--session-id", "n2"]);
        // Another profile, a record that is gone, one marked fresh: fresh, with why.
        let why = |l: Launch| fresh(&l).and_then(|(_, why)| why).unwrap_or_default();
        assert!(why(launch(Some(&kept), true, &folder, &data.join("user/.claude-work"), "new".into())).contains("another Claude profile"));
        let gone = Conversation { id: "aaaa-1".into(), ..kept.clone() };
        assert!(why(launch(Some(&gone), true, &folder, &config, "new".into())).contains("record could not be found"));
        let marked = Conversation { fresh: "the user chose to start it fresh".into(), ..kept.clone() };
        let how = launch(Some(&marked), true, &folder, &config, "new".into());
        assert!(matches!(&how, Launch::Fresh { why: Some(w), before, .. } if w.contains("chose") && before == &record.to_string_lossy()), "{how:?}");
        // Too large to take up again: fresh, the note says where the record is.
        std::fs::File::options().write(true).open(&record).unwrap().set_len(MOST_RESUMED + 1).unwrap();
        assert!(why(launch(Some(&kept), true, &folder, &config, "new".into())).contains("too large"));
        std::fs::File::options().write(true).open(&record).unwrap().set_len(3).unwrap();
        // A fresh start is kept as the one to resume, and its folder gets the note (or loses it).
        std::fs::create_dir_all(&folder).unwrap();
        started_as(&data, &Launch::Fresh { id: "n3".into(), why: Some("it had grown too large".into()), before: record.to_string_lossy().into() }, &folder, &config);
        let note = std::fs::read_to_string(folder.join(FRESH_NOTE)).unwrap();
        assert!(note.contains("instead of taking up the conversation before: it had grown too large.") && note.contains(&*record.to_string_lossy()), "{note}");
        assert_eq!(kept_conversation(&data).map(|c| (c.id, c.fresh)), Some(("n3".into(), String::new())));
        started_as(&data, &Launch::Fresh { id: "n4".into(), why: None, before: String::new() }, &folder, &config);
        assert!(!folder.join(FRESH_NOTE).exists(), "no reason: no old note left");
        started_as(&data, &Launch::Resume { id: "n4".into() }, &folder, &config);
        assert_eq!(kept_conversation(&data).map(|c| c.id), Some("n4".into()), "a resume keeps what is kept");
        // Its Claude says who it is (another id after /clear): kept. Marked fresh: left so.
        noticed(&data, id, &record.to_string_lossy(), &folder);
        let now = kept_conversation(&data).unwrap();
        assert_eq!((now.id.as_str(), now.transcript.as_str(), now.config.as_str()), (id, &*record.to_string_lossy(), &*config.to_string_lossy()));
        mark_fresh(&data, "why not");
        noticed(&data, "bbbb-2", "", &folder);
        assert_eq!(kept_conversation(&data).map(|c| (c.id, c.fresh)), Some((id.into(), "why not".into())));
        forget_conversation(&data);
        assert_eq!(kept_conversation(&data), None);
        // After the update from a version that kept none: the newest record of its folder,
        // only when a home session ran in Droid Ears' terminal before.
        took_over(&data, &folder, &config);
        assert_eq!(kept_conversation(&data), None, "no home session ran here before");
        crate::terminal::note(&data, Some(crate::terminal::Noted { pid: 7, tty: "/dev/ttys009".into() }));
        took_over(&data, &data.join("elsewhere"), &config);
        assert_eq!(kept_conversation(&data), None, "nothing recorded in that folder");
        let older = record.with_file_name("cccc-3.jsonl");
        std::fs::write(&older, "{}\n").unwrap();
        let past = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(&older).unwrap().set_modified(past).unwrap();
        took_over(&data, &folder, &config);
        let taken = kept_conversation(&data).unwrap();
        assert_eq!((taken.id.as_str(), taken.transcript.as_str()), (id, &*record.to_string_lossy()), "the newest");
        keep_conversation(&data, &Conversation { id: "dddd-4".into(), ..taken });
        took_over(&data, &folder, &config);
        assert_eq!(kept_conversation(&data).unwrap().id, "dddd-4", "one kept already stays");
        forget_conversation(&data);
        crate::terminal::note(&data, None);
        // Session ids are UUIDs.
        let made = new_session_id();
        assert!(made.len() == 36 && made.chars().nth(14) == Some('4') && made != new_session_id(), "{made}");
        assert!(guide("Jarvis").contains(FRESH_NOTE) && guide("Jarvis").contains("takes this conversation up again"));
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn a_resume_that_ends_at_once_or_finds_nothing_is_given_up_for_a_fresh_start() {
        assert!(resume_failed(2.0, "", 1).unwrap().contains("2 seconds"));
        assert!(resume_failed(500.0, "No conversation found with session ID: x", 0).unwrap().contains("no such conversation"));
        assert_eq!(resume_failed(500.0, "bye", 0), None, "it ran a good while: ended for a reason of its own");
        assert_eq!(resume_failed(60.0, "", 1), None, "once soon is not yet a pattern");
        assert!(resume_failed(60.0, "", MOST_QUICK_RESUMES).is_some());
        // The keeper then starts it again at once, not after a pause.
        let on = Home { on: true, folder: PathBuf::from("/Users/me/home"), name: String::new() };
        let mut k = Keeper::default();
        assert_eq!(k.look(&on, false, 100.0), Step::Start);
        k.forgive();
        assert_eq!(k.look(&on, false, 103.0), Step::Start);
    }

    /// The keeper with a pretend Claude (`terminal::PROGRAM_OVERRIDE`): the conversation kept
    /// is resumed; when that fails at once it starts fresh (a new id, a note in the folder);
    /// started again, the fresh one is resumed; a new folder starts a conversation of its own.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_keeper_resumes_falls_back_to_fresh_and_a_new_folder_starts_anew() {
        let _turn = crate::terminal::one_at_a_time();
        // As the pretend Claude finds its folder ($PWD): with no link on the way.
        let data = scratch("keeper-resume").canonicalize().unwrap();
        let user = data.join("user");
        let folder = data.join("home");
        std::fs::create_dir_all(&user).unwrap();
        let settings = Settings::new(data.join("config"));
        settings.set(SWITCH, "on").unwrap();
        settings.set(FOLDER_KEY, &folder.to_string_lossy()).unwrap();
        let config = user.join(".claude");
        let record_dir = config.join("projects").join(folder.to_string_lossy().replace(|c: char| !c.is_ascii_alphanumeric(), "-"));
        std::fs::create_dir_all(&record_dir).unwrap();
        let old = "11111111-2222-4333-8444-555555555555";
        std::fs::write(record_dir.join(format!("{old}.jsonl")), "{}\n").unwrap();
        keep_conversation(&data, &Conversation { id: old.into(), folder: folder.to_string_lossy().into(), config: config.to_string_lossy().into(), ..Default::default() });
        // Asked to resume the old one it finds nothing and ends; else it runs.
        let fake = data.join("claude");
        let starts = data.join("starts");
        std::fs::write(&fake, format!("#!/bin/sh\necho \"$PWD $*\" >> '{}'\nif [ \"$2\" = {old} ]; then echo \"No conversation found with session ID: $2\"; exit 1; fi\necho ready\nexec cat >/dev/null\n", starts.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::env::set_var(crate::terminal::PROGRAM_OVERRIDE, &fake);
        std::env::remove_var("CLAUDE_CONFIG_DIR");
        let run = |until: &dyn Fn(&[String]) -> bool| -> Vec<String> {
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (d, u, s) = (data.clone(), user.clone(), stop.clone());
            let keeper = std::thread::spawn(move || keep(&d, &u, &move || s.load(std::sync::atomic::Ordering::SeqCst)));
            let mut lines = vec![];
            for _ in 0..300 {
                lines = std::fs::read_to_string(&starts).unwrap_or_default().lines().map(String::from).collect();
                if until(&lines) { break }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
            keeper.join().unwrap();
            lines
        };
        // First start: the kept one, which fails at once; then fresh, with a new id.
        let lines = run(&|l| l.len() >= 2);
        let here = folder.to_string_lossy().into_owned();
        assert_eq!(lines.first(), Some(&format!("{here} --resume {old}")), "{lines:?}");
        let new = kept_conversation(&data).expect("the fresh one is kept");
        assert_eq!(lines.get(1), Some(&format!("{here} --session-id {}", new.id)), "{lines:?}");
        assert!(new.id != old && new.fresh.is_empty());
        let note = std::fs::read_to_string(folder.join(FRESH_NOTE)).unwrap();
        assert!(note.contains("Claude Code found no such conversation") && note.contains(&format!("{old}.jsonl")), "{note}");
        // The app ends (its Claude with it) and starts again: the fresh one is resumed.
        crate::terminal::stop();
        for _ in 0..50 { if !crate::terminal::running() { break } std::thread::sleep(std::time::Duration::from_millis(50)) }
        std::fs::write(record_dir.join(format!("{}.jsonl", new.id)), "{}\n").unwrap();
        // It runs on; then the folder changes: the one before ends, and one starts there in a
        // conversation of its own.
        let other = data.join("other");
        let moved = std::cell::Cell::new(false);
        let lines = run(&|l| {
            if l.len() == 3 && !moved.get() && crate::terminal::since_start().is_some_and(|d| d.as_secs_f64() > 4.0) {
                assert!(crate::terminal::running(), "the resumed one runs on: {:?}", crate::terminal::last_words(2000));
                settings.set(FOLDER_KEY, &other.to_string_lossy()).unwrap();
                moved.set(true);
            }
            l.len() >= 4
        });
        assert!(moved.get());
        assert_eq!(lines.get(2), Some(&format!("{here} --resume {}", new.id)), "{lines:?}");
        let moved = kept_conversation(&data).unwrap();
        assert_eq!(lines.get(3), Some(&format!("{} --session-id {}", other.to_string_lossy(), moved.id)), "{lines:?}");
        assert!(moved.id != new.id && same_folder(Path::new(&moved.folder), &other));
        // Switched off: it ends.
        settings.set(SWITCH, "off").unwrap();
        run(&|_| !crate::terminal::running());
        assert!(!crate::terminal::running());
        std::env::remove_var(crate::terminal::PROGRAM_OVERRIDE);
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn what_is_said_at_the_mac_waits_for_the_home_session() {
        let data = scratch("hand");
        let settings = Settings::new(data.join("config"));
        assert!(hand(&data, &[], "run the tests").unwrap_err().contains("switched off"));
        settings.set(SWITCH, "on").unwrap();
        // Not running yet: it waits, in order.
        assert_eq!(hand(&data, &[], &said_at_the_mac("run the tests")), Ok(Handed::Waits));
        assert_eq!(hand(&data, &[], "and then lint"), Ok(Handed::Waits));
        let kept = waiting(&data);
        assert_eq!(kept.iter().map(|w| w.message.as_str()).collect::<Vec<_>>(), ["run the tests\n\n[Said aloud at the Mac, not typed.]", "and then lint"]);
        assert!(hand(&data, &[], " ").is_err());
        let _ = std::fs::remove_dir_all(data);
    }
}

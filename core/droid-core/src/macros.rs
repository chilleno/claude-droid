//! The macro language: short sequences of moves, head turns, sounds and pauses.
//!
//! Step form — actions joined by `,` run one after another, joined by `+` run together:
//!   `sr:3000:150+snd:1:3,wait:500,hl:800`
//! Timeline form (what the panel's editor saves) — `ACTION@START_MS`, any order, no wait:
//!   `sr:2000:150@0,snd:1:3@0,hl:400@500,hc@1000`

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MacroAction {
    /// Drive key (w s a d wheels, q e head), milliseconds, speed (None = that motor's current speed).
    Move(char, f64, Option<u8>),
    /// Bank, track.
    Sound(u8, u8),
    Wait(f64),
    /// Speed (None = the head's current speed).
    Center(Option<u8>),
}

impl MacroAction {
    /// How long the macro waits on this action, in ms. A sound only reserves the time the
    /// droid needs to take the command; it keeps playing while later steps run.
    pub fn duration(&self) -> f64 {
        match self {
            MacroAction::Move(_, ms, _) | MacroAction::Wait(ms) => *ms,
            MacroAction::Sound(..) => 300.0,
            MacroAction::Center(_) => 1500.0, // the droid does not report when it is centered
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MacroError(pub String);

fn err<T>(message: impl Into<String>) -> Result<T, MacroError> { Err(MacroError(message.into())) }

/// One action with its start time in ms from the start of the macro. This is what the
/// macro runner plays; both text forms end up as a list of these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedAction {
    pub start: f64,
    pub action: MacroAction,
}
impl TimedAction {
    pub fn end(&self) -> f64 { self.start + self.action.duration() }
}

/// Volume set on every connect (the droid's maximum).
pub const DEFAULT_VOLUME: i32 = 100;

/// Macros run by /notify when no saved macro is called notify-<event>. Head only, no wheels:
/// a notification must never drive the droid off a table. (Head moves are 400 ms or longer:
/// at speed 150 a shorter one barely leaves the middle.)
pub const DEFAULT_NOTIFY_MACROS: &[(&str, &str)] = &[
    ("done", "snd:0:0+hl:450,hr:900,hc"),
    ("attention", "snd:2:0+hr:400,hl:800,hr:400,hc"),
    ("yes", "snd:1:0+hr:400,hl:400,hr:400,hc"),
    ("no", "snd:4:0+hl:450,hr:900,hl:450,hc"),
    // the three kinds of "Claude needs you"
    ("permission", "snd:6:0+hr:400,hl:800,hr:400,hc"),
    ("question", "snd:2:0+hl:450,wait:200,hr:900,hc"),
    ("idle", "snd:4:0+hr:600,wait:400,hc"),
    // session and link
    ("connect", "snd:7:0+hl:500,hr:1000,hc"),
    ("hello", "snd:1:0+hl:450,hr:900,hc"),
    ("goodbye", "snd:5:0+hr:400,wait:300,hc"),
    // while Claude works
    ("prompt", "snd:0:1+hr:400,hc"),
    ("error", "snd:6:1+hl:300:255,hr:600:255,hl:600:255,hr:300:255,hc"),
    ("agent-start", "snd:2:1+hr:450,hc"),
    ("agent-done", "snd:2:2+hl:450,hc"),
    ("compact", "snd:5:1+hl:900,wait:500,hr:900,hc"),
    // voice (the ears): the name was heard — turn the head and hold it, without a sound, so
    // the droid's own beep does not end up in the recording; then the instruction was
    // understood / was not
    ("listening", "hl:450"),
    ("heard", "snd:2:1+hc"),
    ("unheard", "snd:4:0+hc"),
];

pub fn default_notify_macro(event: &str) -> Option<&'static str> {
    DEFAULT_NOTIFY_MACROS.iter().find(|(name, _)| *name == event).map(|(_, steps)| *steps)
}

/// Events that mean "Claude needs the user": without a macro of their own they use the
/// user's notify-attention macro, if one is saved.
pub const ATTENTION_EVENTS: &[&str] = &["permission", "question", "idle"];

/// Events that happen in the middle of Claude's work; they leave working mode on.
pub const MID_WORK_EVENTS: &[&str] =
    &["prompt", "error", "agent-start", "agent-done", "compact", "hello", "connect", "listening", "heard"];

/// The same event is not played again within this many seconds (errors and sub-agents can
/// come in bursts).
pub const NOTIFY_COOLDOWN: f64 = 6.0;

/// Little "busy" animations played now and then while Claude is working, when no saved macro
/// has a name starting with notify-working. Head and sound only.
pub const DEFAULT_WORKING_MACROS: &[&str] = &[
    "hl:450,wait:400,hr:900,wait:400,hc",
    "snd:0:1+hr:450,wait:300,hc",
    "snd:0:2+hl:400,hr:800,hc",
    "hr:500,snd:0:0,wait:600,hc",
];

fn move_key(verb: &str) -> Option<char> {
    Some(match verb { "fw" => 'w', "bk" => 's', "sl" => 'a', "sr" => 'd', "hl" => 'q', "hr" => 'e', _ => return None })
}
fn opposite(key: char) -> char {
    match key { 'w' => 's', 's' => 'w', 'a' => 'd', _ => 'a' }
}
fn inline_space(c: char) -> bool { c.is_whitespace() && c != '\n' && c != '\r' }
fn pieces<'a>(text: &'a str, separator: char) -> impl Iterator<Item = &'a str> {
    text.split(separator).filter(|p| !p.is_empty())
}
fn number(text: &str) -> Option<f64> { text.parse().ok() }
fn byte(text: &str) -> Option<u8> { text.parse().ok() }

type Travelled = Vec<(char, f64, Option<u8>)>;

/// "rt" and "rt:PERCENT": how much of the way back to drive.
fn return_percent(parts: &[&str]) -> Result<f64, MacroError> {
    match (parts.len(), parts.get(1).and_then(|p| number(p))) {
        (2, Some(value)) if (50.0..=200.0).contains(&value) => Ok(value),
        (1, _) => Ok(100.0),
        _ => err("rt takes an optional percentage from 50 to 200"),
    }
}

/// Parse the step form into groups. Groups run one after another; the actions in a group
/// start together and the group lasts as long as its longest action.
pub fn parse_macro(text: &str) -> Result<Vec<Vec<MacroAction>>, MacroError> {
    let mut groups: Vec<Vec<MacroAction>> = Vec::new();
    // Wheel moves made so far and not yet undone, for the "rt" (return) action.
    let mut travelled: Travelled = Vec::new();
    for group_text in pieces(text, ',') {
        let mut group = Vec::new();
        let (mut wheels, mut heads, mut sounds) = (0, 0, 0);
        let mut wheel_move = None;
        let mut return_moves: Vec<MacroAction> = Vec::new(); // the rest of a return, run after this group
        for token in pieces(group_text, '+') {
            let parts: Vec<&str> = pieces(token.trim_matches(inline_space), ':').collect();
            let Some(&verb) = parts.first() else { return err("empty action") };
            if let Some(key) = move_key(verb) {
                let ms = match (parts.len(), parts.get(1).and_then(|p| number(p))) {
                    (2 | 3, Some(ms)) if ms > 0.0 && ms <= 10000.0 => ms,
                    _ => return err(format!("{verb} needs a time between 0.001 and 10 seconds")),
                };
                let mut speed = None;
                if parts.len() == 3 {
                    let Some(value) = byte(parts[2]) else { return err(format!("{verb} speed must be 0-255")) };
                    speed = Some(value);
                }
                if key == 'q' || key == 'e' { heads += 1 } else { wheels += 1; wheel_move = Some((key, ms, speed)) }
                group.push(MacroAction::Move(key, ms, speed));
            } else if verb == "rt" {
                // Return: replay the wheel moves so far backwards, each in the opposite
                // direction for the same time. The droid has no wheel sensors, so this is
                // approximate; an optional percentage stretches or shortens the way back.
                let percent = return_percent(&parts)?;
                if travelled.is_empty() { return err("rt needs a wheel move before it") }
                let mut back = travelled.drain(..).rev().map(|(key, ms, speed)| MacroAction::Move(opposite(key), ms * percent / 100.0, speed));
                wheels += 1;
                group.push(back.next().unwrap());
                return_moves = back.collect();
            } else if verb == "hc" {
                let speed = match (parts.len(), parts.get(1).and_then(|p| byte(p))) {
                    (2, Some(value)) => Some(value),
                    (1, _) => None,
                    _ => return err("center head speed must be 0-255"),
                };
                heads += 1;
                group.push(MacroAction::Center(speed));
            } else if verb == "snd" || verb == "beep" {
                match (parts.len(), parts.get(1).and_then(|p| byte(p)), parts.get(2).and_then(|p| byte(p))) {
                    (3, Some(bank), Some(track)) if bank < 12 && track < 99 => {
                        sounds += 1;
                        group.push(MacroAction::Sound(bank, track));
                    }
                    _ => return err("sound needs bank 0-11 and sound number 1-99"),
                }
            } else if verb == "wait" {
                match (parts.len(), parts.get(1).and_then(|p| number(p))) {
                    (2, Some(ms)) if ms > 0.0 && ms <= 60000.0 => group.push(MacroAction::Wait(ms)),
                    _ => return err("wait needs a time up to 60 seconds"),
                }
            } else {
                return err(format!("unknown action {verb}"));
            }
        }
        if wheels > 1 || heads > 1 || sounds > 1 {
            return err("at the same time: one wheel move, one head move and one sound at most");
        }
        if group.is_empty() { return err("empty step") }
        groups.push(group);
        groups.extend(return_moves.into_iter().map(|action| vec![action]));
        if let Some(wheel) = wheel_move { travelled.push(wheel) }
    }
    if groups.is_empty() { return err("macro has no steps") }
    Ok(groups)
}

/// Step form turned into start times: every group starts when the one before it is over.
pub fn timeline(groups: &[Vec<MacroAction>]) -> Vec<TimedAction> {
    let mut out = Vec::new();
    let mut clock = 0.0;
    for group in groups {
        for action in group {
            if matches!(action, MacroAction::Wait(_)) { continue } // a wait is just time passing
            out.push(TimedAction { start: clock, action: *action });
        }
        clock += group.iter().map(MacroAction::duration).fold(0.0, f64::max);
    }
    out
}

/// Timeline form. `rt@T` drives the wheel moves that started before T backwards, one after
/// another from T.
pub fn parse_timeline(text: &str) -> Result<Vec<TimedAction>, MacroError> {
    let mut entries: Vec<(f64, Vec<&str>)> = Vec::new();
    for token in pieces(text, ',') {
        let piece = token.trim_matches(inline_space);
        let found = piece.rfind('@').and_then(|at| number(&piece[at + 1..]).map(|start| (at, start)));
        match found {
            Some((at, start)) if (0.0..=120000.0).contains(&start) => entries.push((start, pieces(&piece[..at], ':').collect())),
            _ => return err(format!("{piece}: each action needs @START in ms (0-120000)")),
        }
    }
    entries.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<TimedAction> = Vec::new();
    let mut travelled: Travelled = Vec::new();
    for (start, parts) in entries {
        let Some(&verb) = parts.first() else { return err("empty action") };
        if verb == "rt" {
            let percent = return_percent(&parts)?;
            if travelled.is_empty() { return err("rt needs a wheel move that starts before it") }
            let mut clock = start;
            for (key, ms, speed) in travelled.drain(..).rev() {
                let back = MacroAction::Move(opposite(key), ms * percent / 100.0, speed);
                out.push(TimedAction { start: clock, action: back });
                clock += back.duration();
            }
            continue;
        }
        if verb == "wait" { return err("a timeline needs no wait: leave a gap") }
        // Reuse the step parser for the single action.
        let Some(action) = parse_macro(&parts.join(":"))?.first().and_then(|g| g.first().copied()) else {
            return err("empty action");
        };
        if let MacroAction::Move(key, ms, speed) = action {
            if key != 'q' && key != 'e' { travelled.push((key, ms, speed)) }
        }
        out.push(TimedAction { start, action });
    }
    if out.is_empty() { return err("macro has no steps") }

    // Nothing may overlap on the wheels or on the head; sounds need a short gap.
    let check = |name: &str, gap: f64, pick: &dyn Fn(&MacroAction) -> bool| -> Result<(), MacroError> {
        let mut lane: Vec<&TimedAction> = out.iter().filter(|t| pick(&t.action)).collect();
        lane.sort_by(|a, b| a.start.total_cmp(&b.start));
        for pair in lane.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if b.start < a.start + (if gap > 0.0 { gap } else { a.action.duration() }) - 0.5 {
                return err(format!("{name} at {} ms", b.start as i64));
            }
        }
        Ok(())
    };
    check("wheel moves overlap", 0.0, &|a| matches!(a, MacroAction::Move(key, ..) if *key != 'q' && *key != 'e'))?;
    check("head moves overlap", 0.0, &|a| matches!(a, MacroAction::Move('q' | 'e', ..) | MacroAction::Center(_)))?;
    check("sounds need 300 ms between them: too close", 300.0, &|a| matches!(a, MacroAction::Sound(..)))?;
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(out)
}

/// Parse macro text in either form (a timeline contains "@").
pub fn parse_steps(text: &str) -> Result<Vec<TimedAction>, MacroError> {
    if text.contains('@') { parse_timeline(text) } else { Ok(timeline(&parse_macro(text)?)) }
}

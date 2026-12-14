//! The home session's own things, kept in files in its folder so that its chat stays light:
//! `tasks.md` (what the user wants done), `notes.md` (what to remember), both written by the
//! home session itself, and `reminders.json`, which belongs to Droid Ears: the home session
//! sets reminders and alarms with `claude-relay remind` and the commands beside it, never by
//! editing the file.
//!
//! Droid Ears' keeper (`home::keep`) looks every few seconds and rings what is due (`ring`):
//! at the Mac's notch, on the phones (a banner, or for an alarm a card that stays), and as a
//! notification through Apple when that is set up (`on_ring`). A reminder that rang waits for
//! Done or Snooze, from the Mac or a phone, and both change this file, so every place shows
//! the same. One that could not ring at its time (the Mac asleep, the app closed) rings once
//! at the next look, marked "missed at …"; one that repeats then goes on from the next time.
//!
//! Times are seconds since 1970; what the user says ("at 17:30", "tomorrow 9:00") is read in
//! this Mac's time zone (`Clock`).

use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE: &str = "reminders.json";
pub const TASKS: &str = "tasks.md";
pub const NOTES: &str = "notes.md";
/// The settings: a sound when one rings on the Mac (on), and a line to the home session
/// when one rang (off: the home session's chat stays light).
pub const SOUND_KEY: &str = "reminders_sound";
pub const TELL_HOME_KEY: &str = "reminders_tell_home";
/// Rang this much after its time: it was missed (the Mac slept, or the app was closed).
pub const LATE: f64 = 90.0;
/// A reminder (not an alarm) that nobody answered stops ringing after this long; an alarm
/// rings until Done or Snooze.
pub const RINGS_FOR: f64 = 3600.0;
/// Snooze, when no time is given.
pub const SNOOZE: f64 = 600.0;
/// The farthest ahead a reminder may be set.
const MOST_AHEAD: f64 = 3.0 * 366.0 * 86_400.0;

// ---- local time ----

/// A moment as the clock on the wall shows it. `weekday`: 0 Sunday … 6 Saturday.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local { pub year: i32, pub month: u32, pub day: u32, pub hour: u32, pub minute: u32, pub second: u32, pub weekday: u32 }

/// Between seconds since 1970 and the wall clock: this Mac's time zone (`System`), or a fixed
/// one in the tests.
pub trait Clock {
    fn local(&self, at: f64) -> Local;
    /// The moment of this wall-clock time; a day or month past its end goes on into the next.
    fn time(&self, year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> f64;
}

/// This Mac's time zone, as the C library knows it.
pub struct System;

impl Clock for System {
    fn local(&self, at: f64) -> Local {
        let t = at.floor() as libc::time_t;
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe { libc::localtime_r(&t, &mut tm) };
        Local { year: tm.tm_year + 1900, month: (tm.tm_mon + 1) as u32, day: tm.tm_mday as u32, hour: tm.tm_hour as u32,
                minute: tm.tm_min as u32, second: tm.tm_sec as u32, weekday: tm.tm_wday as u32 }
    }
    fn time(&self, year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> f64 {
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        tm.tm_year = year - 1900; tm.tm_mon = month as i32 - 1; tm.tm_mday = day as i32;
        tm.tm_hour = hour as i32; tm.tm_min = minute as i32; tm.tm_sec = second as i32;
        // Whether summer time holds that day is for the library to know.
        tm.tm_isdst = -1;
        unsafe { libc::mktime(&mut tm) as f64 }
    }
}

/// Days since 1970-01-01 of a date of the Gregorian calendar (any month or day past its end
/// goes on into the next).
pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let (mut y, mut m) = (year as i64, month as i64);
    // Months past twelve are years.
    y += (m - 1).div_euclid(12); m = (m - 1).rem_euclid(12) + 1;
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468 + day as i64 - 1
}

/// The date of a day since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + if month <= 2 { 1 } else { 0 }) as i32;
    (year, month, day)
}

/// A time zone a fixed number of seconds from UTC: for the tests, and for times written with
/// their own offset ("…Z", "…+01:00").
pub struct Fixed(pub i64);

impl Clock for Fixed {
    fn local(&self, at: f64) -> Local {
        let secs = at.floor() as i64 + self.0;
        let days = secs.div_euclid(86_400);
        let rest = secs.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        Local { year, month, day, hour: (rest / 3600) as u32, minute: (rest % 3600 / 60) as u32, second: (rest % 60) as u32,
                weekday: (days + 4).rem_euclid(7) as u32 }
    }
    fn time(&self, year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> f64 {
        (days_from_civil(year, month, day) * 86_400 + hour as i64 * 3600 + minute as i64 * 60 + second as i64 - self.0) as f64
    }
}

// ---- reading when ----

/// How often it rings again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat { #[default] Never, Daily, Weekdays, Weekly }

impl Repeat {
    pub fn read(word: &str) -> Option<Repeat> {
        Some(match word.trim().to_lowercase().as_str() {
            "" | "never" | "no" | "none" | "once" => Repeat::Never,
            "daily" | "day" | "every day" | "everyday" => Repeat::Daily,
            "weekdays" | "weekday" | "workdays" => Repeat::Weekdays,
            "weekly" | "week" | "every week" => Repeat::Weekly,
            _ => return None,
        })
    }
    pub fn never(&self) -> bool { *self == Repeat::Never }
    pub fn word(&self) -> &'static str {
        match self { Repeat::Never => "", Repeat::Daily => "daily", Repeat::Weekdays => "weekdays", Repeat::Weekly => "weekly" }
    }
}

/// What to say when a time cannot be read.
pub const WHEN_HELP: &str = "Say when as: in 20m, in 2h, at 17:30, tomorrow 9:00, monday 9am, or 2026-12-24 18:00.";

/// A length of time: "20m", "2h", "1h30m", "1 hour 30 minutes", "90 sec", "an hour".
pub fn read_duration(text: &str) -> Option<f64> {
    let text = text.trim().to_lowercase();
    if text.is_empty() { return None }
    let mut total = 0.0;
    let mut parts = 0;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let skip = |i: &mut usize| { while *i < chars.len() && (chars[*i].is_whitespace() || chars[*i] == ',') { *i += 1 } };
    let word = |i: &mut usize| -> String { let from = *i; while *i < chars.len() && chars[*i].is_alphabetic() { *i += 1 } chars[from..*i].iter().collect() };
    loop {
        skip(&mut i);
        if i >= chars.len() { break }
        // "and" between two parts.
        let at = i;
        if word(&mut i) == "and" && parts > 0 { continue }
        i = at;
        let number: f64 = if chars[i].is_ascii_digit() || chars[i] == '.' {
            let from = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') { i += 1 }
            chars[from..i].iter().collect::<String>().parse().ok()?
        } else {
            match word(&mut i).as_str() { "a" | "an" | "one" => 1.0, "half" => 0.5, _ => return None }
        };
        skip(&mut i);
        let mut unit = word(&mut i);
        // "half an hour".
        if number == 0.5 && (unit == "an" || unit == "a") { skip(&mut i); unit = word(&mut i) }
        let seconds = match unit.as_str() {
            "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
            "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
            "d" | "day" | "days" => 86_400.0,
            "w" | "week" | "weeks" => 7.0 * 86_400.0,
            // A bare number: minutes.
            "" if parts == 0 && i >= chars.len() => 60.0,
            _ => return None,
        };
        if !number.is_finite() || number < 0.0 { return None }
        total += number * seconds;
        parts += 1;
    }
    (parts > 0 && total > 0.0).then_some(total)
}

/// A time of day: "17:30", "9", "9:05", "9am", "9 pm", "9:30pm", "noon", "midnight".
fn read_clock(text: &str) -> Option<(u32, u32)> {
    let t = text.trim().replace(' ', "").replace('.', ":");
    match t.as_str() { "noon" | "midday" => return Some((12, 0)), "midnight" => return Some((0, 0)), _ => {} }
    let (digits, half) = if let Some(d) = t.strip_suffix("am") { (d, Some(false)) } else if let Some(d) = t.strip_suffix("pm") { (d, Some(true)) }
                         else if let Some(d) = t.strip_suffix('h') { (d, None) } else { (t.as_str(), None) };
    let (h, m) = match digits.split_once(':') {
        Some((h, m)) => (h, m),
        None if digits.len() == 4 && half.is_none() => (&digits[..2], &digits[2..]),
        None => (digits, "0"),
    };
    if h.is_empty() || h.len() > 2 || m.is_empty() || m.len() > 2 || !h.chars().chain(m.chars()).all(|c| c.is_ascii_digit()) { return None }
    let (mut hour, minute): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    if minute > 59 { return None }
    match half {
        Some(pm) => { if !(1..=12).contains(&hour) { return None } hour = hour % 12 + if pm { 12 } else { 0 } }
        None => if hour > 23 { return None },
    }
    Some((hour, minute))
}

const WEEKDAYS: [&str; 7] = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];

fn read_weekday(word: &str) -> Option<u32> {
    if word.len() < 3 { return None }
    WEEKDAYS.iter().position(|d| d.starts_with(word) || (word.len() > 3 && word.trim_end_matches('s') == *d)).map(|i| i as u32)
}

/// "2026-12-24 18:00", "2026-12-24T18:00:00", with "Z" or "+01:00" after it, or none (this
/// Mac's time zone).
fn read_iso(text: &str, clock: &dyn Clock) -> Option<f64> {
    let text = text.trim();
    let (date, rest) = text.split_at(text.find(['t', 'T', ' ']).unwrap_or(text.len()));
    let mut d = date.split('-');
    let (year, month, day): (i32, u32, u32) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
    if d.next().is_some() || !(1..=12).contains(&month) || day == 0 || day > 31 || year < 1970 { return None }
    let rest = rest.trim_start_matches(['t', 'T', ' ']);
    if rest.is_empty() { return None }
    // The offset written after it, when there is one.
    let (clock_part, offset): (&str, Option<i64>) = if let Some(c) = rest.strip_suffix(['z', 'Z']) { (c, Some(0)) }
        else if let Some(at) = rest.rfind(['+', '-']) {
            let (c, o) = rest.split_at(at);
            let sign = if o.starts_with('-') { -1 } else { 1 };
            let o = o[1..].replace(':', "");
            if o.len() != 4 || !o.chars().all(|c| c.is_ascii_digit()) { return None }
            (c, Some(sign * (o[..2].parse::<i64>().ok()? * 3600 + o[2..].parse::<i64>().ok()? * 60)))
        } else { (rest, None) };
    let mut c = clock_part.split(':');
    let hour: u32 = c.next()?.parse().ok()?;
    let minute: u32 = c.next()?.parse().ok()?;
    let second: u32 = match c.next() { Some(s) => s.split('.').next()?.parse().ok()?, None => 0 };
    if c.next().is_some() || hour > 23 || minute > 59 || second > 60 { return None }
    // A date that does not exist (February 30th) is not taken.
    if civil_from_days(days_from_civil(year, month, day)) != (year, month, day) { return None }
    Some(match offset { Some(o) => Fixed(o).time(year, month, day, hour, minute, second), None => clock.time(year, month, day, hour, minute, second) })
}

/// When, as the user said it, from `now`. Err says why not, in words.
pub fn read_when(text: &str, now: f64, clock: &dyn Clock) -> Result<f64, String> {
    let said = text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let said = said.trim_end_matches('.').trim().to_string();
    if said.is_empty() { return Err(format!("When is missing. {WHEN_HELP}")) }
    let unread = || format!("Cannot read when: \"{}\". {WHEN_HELP}", text.trim());
    let at = if let Some(rest) = said.strip_prefix("in ") {
        now + read_duration(rest).ok_or_else(unread)?
    } else if said.chars().take(4).all(|c| c.is_ascii_digit()) && said.chars().nth(4) == Some('-') {
        read_iso(&said, clock).ok_or_else(unread)?
    } else {
        let words: Vec<&str> = said.split(' ').collect();
        let (day, rest): (Option<&str>, &[&str]) = match words.first() {
            Some(&w) if w == "today" || w == "tomorrow" || w == "tonight" => (Some(w), &words[1..]),
            Some(&"next") if words.len() > 1 && read_weekday(words[1]).is_some() => (Some(words[1]), &words[2..]),
            Some(&w) if read_weekday(w).is_some() => (Some(w), &words[1..]),
            _ => (None, &words[..]),
        };
        let rest = if rest.first() == Some(&"at") { &rest[1..] } else { rest };
        if rest.is_empty() {
            return Err(if day.is_some() { format!("Say at what time too, as: {} 9:00.", day.unwrap_or("tomorrow")) } else { unread() })
        }
        let (hour, minute) = read_clock(&rest.join(" ")).ok_or_else(unread)?;
        let today = clock.local(now);
        let on = |plus: i64| clock.time(today.year, today.month, today.day + plus as u32, hour, minute, 0);
        match day {
            None => if on(0) > now { on(0) } else { on(1) },
            Some("today") | Some("tonight") => {
                let at = on(0);
                if at <= now { return Err(format!("{:02}:{:02} has passed today. Say tomorrow {:02}:{:02}, or another time.", hour, minute, hour, minute)) }
                at
            }
            Some("tomorrow") => on(1),
            Some(name) => {
                let wanted = read_weekday(name).unwrap_or(0) as i64;
                let mut plus = (wanted - today.weekday as i64).rem_euclid(7);
                if plus == 0 && on(0) <= now { plus = 7 }
                on(plus)
            }
        }
    };
    if at <= now { return Err(format!("That time has passed ({}). {WHEN_HELP}", when_words(at, now, clock))) }
    if at - now > MOST_AHEAD { return Err("That is more than three years ahead.".into()) }
    Ok(at)
}

/// The next time after `after` that a reminder due at `at` rings again: the same time on the
/// wall clock, the next day (a weekday), or a week on. None: it does not repeat.
pub fn following(at: f64, after: f64, repeat: Repeat, clock: &dyn Clock) -> Option<f64> {
    if repeat.never() { return None }
    let l = clock.local(at);
    let step = if repeat == Repeat::Weekly { 7 } else { 1 };
    // Straight to near `after` when it is far behind (missed for months), then a day at a time.
    let mut days = (((after - at) / 86_400.0).floor() as i64 - 1).max(0) / step * step;
    for _ in 0..4000 {
        days += step;
        let t = clock.time(l.year, l.month, l.day + days as u32, l.hour, l.minute, l.second);
        if t > after && (repeat != Repeat::Weekdays || (1..=5).contains(&clock.local(t).weekday)) { return Some(t) }
    }
    None
}

/// A reminder that repeats on weekdays, set for a Saturday or Sunday: the Monday after.
fn first_ring(at: f64, repeat: Repeat, clock: &dyn Clock) -> f64 {
    if repeat == Repeat::Weekdays && !(1..=5).contains(&clock.local(at).weekday) { following(at, at, repeat, clock).unwrap_or(at) } else { at }
}

/// "17:30" today, "tomorrow 09:00", "Mon 21 Dec 09:00"; another year with its year.
pub fn when_words(at: f64, now: f64, clock: &dyn Clock) -> String {
    let l = clock.local(at);
    let n = clock.local(now);
    let days = days_from_civil(l.year, l.month, l.day) - days_from_civil(n.year, n.month, n.day);
    let hm = format!("{:02}:{:02}", l.hour, l.minute);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let name = WEEKDAYS[l.weekday as usize % 7];
    let day = format!("{}{} {}", name[..1].to_uppercase(), &name[1..3], l.day);
    match days {
        0 => format!("today {hm}"),
        1 => format!("tomorrow {hm}"),
        -1 => format!("yesterday {hm}"),
        _ if l.year == n.year => format!("{day} {} {hm}", MONTHS[(l.month - 1) as usize]),
        _ => format!("{day} {} {} {hm}", MONTHS[(l.month - 1) as usize], l.year),
    }
}

/// "in 20 min", "in 2 h 5 min", "in 3 days"; for one in the past "now".
pub fn how_soon(at: f64, now: f64) -> String {
    let left = (at - now).max(0.0);
    if left < 60.0 { return if left < 1.0 { "now".into() } else { format!("in {} s", left.round() as u64) } }
    let minutes = (left / 60.0).round() as u64;
    if minutes < 60 { return format!("in {minutes} min") }
    if minutes < 48 * 60 {
        let (h, m) = (minutes / 60, minutes % 60);
        return if m == 0 { format!("in {h} h") } else { format!("in {h} h {m} min") }
    }
    format!("in {} days", (left / 86_400.0).round() as u64)
}

// ---- the reminders ----

fn is_zero(v: &f64) -> bool { *v == 0.0 }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reminder {
    /// "r1", "r2"…: short, to be typed.
    pub id: String,
    pub text: String,
    /// Rings until Done or Snooze, louder; a reminder passes.
    #[serde(default)]
    pub alarm: bool,
    #[serde(default, skip_serializing_if = "Repeat::never")]
    pub repeat: Repeat,
    /// When it rings next by itself; 0: never again (it rang, and does not repeat).
    #[serde(default)]
    pub at: f64,
    /// Snoozed: when it rings again; 0: not snoozed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub snooze: f64,
    /// It rang then and waits for Done or Snooze; 0: it is not ringing.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rang: f64,
    /// When that ring was due (later than that by more than `LATE`: it was missed).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub due: f64,
    #[serde(default)]
    pub created: f64,
}

impl Reminder {
    /// When it rings next: snoozed, or by itself, whichever comes first. None: never again.
    pub fn next(&self) -> Option<f64> {
        [self.at, self.snooze].into_iter().filter(|t| *t > 0.0).reduce(f64::min)
    }
    pub fn ringing(&self) -> bool { self.rang > 0.0 }
    /// It rang late: the Mac slept, or the app was not running at its time.
    pub fn missed(&self) -> bool { self.ringing() && self.due > 0.0 && self.rang - self.due > LATE }
    /// What it says when it rings: its text, and when it was due if it was missed.
    pub fn ring_text(&self, clock: &dyn Clock) -> String {
        if self.missed() { format!("{} (missed at {})", self.text, when_words(self.due, self.rang, clock)) } else { self.text.clone() }
    }
    /// What kind it is: "alarm, daily", "weekdays", "".
    pub fn kind(&self) -> String { [if self.alarm { "alarm" } else { "" }, self.repeat.word()].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(", ") }
}

/// What `reminders.json` holds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Store {
    /// The number of the next id.
    #[serde(default)]
    pub next: u32,
    #[serde(default)]
    pub reminders: Vec<Reminder>,
}

/// Where the home session's things are kept: its folder, as the settings have it.
pub fn folder(data: &Path) -> PathBuf { crate::home::Home::read(&Settings::new(data.join("config")), data).folder }

pub fn file(folder: &Path) -> PathBuf { folder.join(FILE) }

/// Held while the file is read and written: the folder itself is locked (no lock file of its
/// own), by the app's keeper, the phones' connections and `claude-relay` alike.
struct Held(Option<std::fs::File>);
impl Drop for Held {
    fn drop(&mut self) {
        use std::os::unix::io::AsRawFd;
        if let Some(f) = &self.0 { unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_UN) }; }
    }
}
fn hold(folder: &Path) -> Held {
    use std::os::unix::io::AsRawFd;
    let file = std::fs::File::open(folder).ok();
    if let Some(f) = &file { unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) }; }
    Held(file)
}

/// What the file holds. One that cannot be read (written over by hand, cut short) is put
/// aside beside it as `reminders.json.broken-SECONDS`, never thrown away, and its reminders
/// begin anew: answered with a note that says so.
pub fn load(folder: &Path) -> (Store, Option<String>) {
    let path = file(folder);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => return (Store::default(), None),
    };
    if bytes.iter().all(|b| b.is_ascii_whitespace()) { return (Store::default(), None) }
    match serde_json::from_slice::<Store>(&bytes) {
        Ok(store) => (store, None),
        Err(e) => {
            let aside = folder.join(format!("{FILE}.broken-{}", now() as u64));
            let _ = std::fs::rename(&path, &aside);
            let note = format!("{FILE} could not be read ({e}); it was put aside as {} and the reminders begin anew.", aside.file_name().unwrap_or_default().to_string_lossy());
            eprintln!("REMINDERS: {note}");
            (Store::default(), Some(note))
        }
    }
}

/// Written whole beside it, then moved in place: a reader never finds half of it.
fn save(folder: &Path, store: &Store) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(store).map_err(std::io::Error::other)?;
    let beside = folder.join(format!("{FILE}.new{}", std::process::id()));
    std::fs::write(&beside, bytes)?;
    std::fs::rename(&beside, file(folder))
}

/// Read, change and write the file, held against the others meanwhile; written only when
/// something changed.
pub fn change<T>(folder: &Path, f: impl FnOnce(&mut Store) -> T) -> std::io::Result<T> {
    std::fs::create_dir_all(folder)?;
    let _held = hold(folder);
    let (mut store, broken) = load(folder);
    let before = store.clone();
    let out = f(&mut store);
    if store != before || broken.is_some() { save(folder, &store)? }
    Ok(out)
}

/// The reminders set, as the file has them (nothing is changed).
pub fn all(folder: &Path) -> Vec<Reminder> {
    let _held = hold(folder);
    load(folder).0.reminders
}

/// Set one. Err says why not.
pub fn add(folder: &Path, text: &str, at: f64, alarm: bool, repeat: Repeat, now: f64, clock: &dyn Clock) -> Result<Reminder, String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() { return Err("Say what to remind of.".into()) }
    if text.chars().count() > 500 { return Err("That is too long for a reminder: keep it to a sentence, and the details in tasks.md or notes.md.".into()) }
    if at <= now { return Err(format!("That time has passed ({}).", when_words(at, now, clock))) }
    let at = first_ring(at, repeat, clock);
    change(folder, |store| {
        store.next = store.next.max(1);
        let id = loop {
            let id = format!("r{}", store.next);
            store.next += 1;
            if !store.reminders.iter().any(|r| r.id == id) { break id }
        };
        let reminder = Reminder { id, text, alarm, repeat, at, created: now, ..Default::default() };
        store.reminders.push(reminder.clone());
        reminder
    }).map_err(|e| format!("It could not be saved ({e})."))
}

fn same_id(a: &str, b: &str) -> bool { a.trim().eq_ignore_ascii_case(b.trim()) || format!("r{}", b.trim()) == a }

/// Take one away. Answers it.
pub fn forget(folder: &Path, id: &str) -> Result<Reminder, String> {
    change(folder, |store| {
        let at = store.reminders.iter().position(|r| same_id(&r.id, id)).ok_or_else(|| format!("There is no reminder {id}: `claude-relay reminders` lists them."))?;
        Ok(store.reminders.remove(at))
    }).map_err(|e| format!("It could not be saved ({e})."))?
}

/// Done: it stops ringing; one that does not ring again is taken away. Answers whether
/// anything changed (Done twice, from two places, changes nothing the second time).
pub fn done(folder: &Path, id: &str) -> Result<bool, String> {
    change(folder, |store| {
        let Some(at) = store.reminders.iter().position(|r| same_id(&r.id, id)) else { return false };
        let r = &mut store.reminders[at];
        if !r.ringing() { return false }
        r.rang = 0.0; r.due = 0.0;
        if r.next().is_none() { store.reminders.remove(at); }
        true
    }).map_err(|e| format!("It could not be saved ({e})."))
}

/// Ring again `seconds` from now: one that rings stops for now; one that does not ring yet
/// and does not repeat is moved; one that repeats rings once more besides. Answers it.
pub fn snooze(folder: &Path, id: &str, seconds: f64, now: f64) -> Result<Reminder, String> {
    if !(seconds >= 1.0) || seconds > MOST_AHEAD { return Err("Snooze for a time such as 10m or 1h.".into()) }
    change(folder, |store| {
        let r = store.reminders.iter_mut().find(|r| same_id(&r.id, id)).ok_or_else(|| format!("There is no reminder {id}: `claude-relay reminders` lists them."))?;
        if !r.ringing() && r.repeat.never() { r.at = 0.0 }
        r.rang = 0.0; r.due = 0.0;
        r.snooze = now + seconds;
        Ok(r.clone())
    }).map_err(|e| format!("It could not be saved ({e})."))?
}

/// What is due rings now: marked ringing (and missed, when late), and set for its next time
/// when it repeats. A reminder (not an alarm) that rang an hour ago and was not answered stops
/// ringing. Answers those that rang now.
pub fn ring(folder: &Path, now: f64, clock: &dyn Clock) -> Vec<Reminder> {
    if !file(folder).exists() { return vec![] }
    change(folder, |store| {
        let mut rang = vec![];
        store.reminders.retain_mut(|r| {
            if let Some(due) = r.next().filter(|t| *t <= now) {
                if r.snooze > 0.0 && r.snooze <= now { r.snooze = 0.0 }
                if r.at > 0.0 && r.at <= now { r.at = following(r.at, now, r.repeat, clock).unwrap_or(0.0) }
                r.rang = now; r.due = due;
                rang.push(r.clone());
                return true
            }
            if r.ringing() && !r.alarm && now - r.rang > RINGS_FOR {
                r.rang = 0.0; r.due = 0.0;
                return r.next().is_some()
            }
            true
        });
        rang
    }).unwrap_or_default()
}

/// Those that ring now, the newest first.
pub fn ringing(folder: &Path) -> Vec<Reminder> {
    let mut list: Vec<Reminder> = all(folder).into_iter().filter(Reminder::ringing).collect();
    list.sort_by(|a, b| b.rang.total_cmp(&a.rang));
    list
}

/// The one that rings next, of those not ringing now.
pub fn next_up(list: &[Reminder]) -> Option<&Reminder> {
    list.iter().filter(|r| r.next().is_some()).min_by(|a, b| a.next().unwrap_or(f64::MAX).total_cmp(&b.next().unwrap_or(f64::MAX)))
}

/// One line of `claude-relay reminders`: id, when, kind, text.
pub fn line(r: &Reminder, now: f64, clock: &dyn Clock) -> String {
    let when = match (r.ringing(), r.next()) {
        (true, next) => {
            let late = if r.missed() { format!(", missed at {}", when_words(r.due, now, clock)) } else { String::new() };
            let again = next.map(|n| format!("; next {}", when_words(n, now, clock))).unwrap_or_default();
            format!("RINGING since {}{late}{again}", when_words(r.rang, now, clock))
        }
        (false, Some(next)) => format!("{} ({})", when_words(next, now, clock), how_soon(next, now)),
        (false, None) => "done".into(),
    };
    let kind = r.kind();
    format!("{}\t{when}\t{}\t{}", r.id, if kind.is_empty() { "reminder".into() } else { kind }, r.text)
}

// ---- the home session's files ----

const TASKS_START: &str = "# Tasks\n\nWhat the user wants done, one line each: `- [ ] …` open, `- [x] …` done. Kept by the home session.\n\n";
const NOTES_START: &str = "# Notes\n\nThings to remember about the user, their projects and sessions. Kept by the home session.\n\n";

/// Its files in its folder, made when they are missing and never written over. Answers the
/// names of those made now.
pub fn make_files(folder: &Path) -> std::io::Result<Vec<&'static str>> {
    std::fs::create_dir_all(folder)?;
    let mut made = vec![];
    for (name, start) in [(TASKS, TASKS_START), (NOTES, NOTES_START), (FILE, "{\n  \"next\": 1,\n  \"reminders\": []\n}\n")] {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(folder.join(name)) {
            Ok(mut f) => { std::io::Write::write_all(&mut f, start.as_bytes())?; made.push(name) }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(made)
}

/// The text of an open task line ("- [ ] Call the bank" → "Call the bank").
fn open_task(line: &str) -> Option<&str> {
    let l = line.trim_start();
    let rest = l.strip_prefix("- [ ]").or_else(|| l.strip_prefix("* [ ]"))?;
    let text = rest.trim();
    (!text.is_empty()).then_some(text)
}

/// The open tasks in tasks.md, in their order (at most `most`, each cut to 200 characters).
pub fn open_tasks(folder: &Path, most: usize) -> Vec<String> {
    let text = std::fs::read_to_string(folder.join(TASKS)).unwrap_or_default();
    text.lines().filter_map(open_task).take(most).map(|t| t.chars().take(200).collect()).collect()
}

/// Tick the first open task that reads `task`: `- [ ]` becomes `- [x]`, everything else in
/// the file stays as it is. Answers whether one was found.
pub fn tick_task(folder: &Path, task: &str) -> std::io::Result<bool> {
    let path = folder.join(TASKS);
    let _held = hold(folder);
    let text = match std::fs::read_to_string(&path) { Ok(t) => t, Err(_) => return Ok(false) };
    let wanted = task.trim();
    let mut found = false;
    let lines: Vec<String> = text.split_inclusive('\n').map(|line| {
        if !found && open_task(line).is_some_and(|t| t.chars().take(200).collect::<String>() == wanted || t == wanted) {
            found = true;
            line.replacen("[ ]", "[x]", 1)
        } else { line.to_string() }
    }).collect();
    if !found { return Ok(false) }
    let beside = folder.join(format!("{TASKS}.new{}", std::process::id()));
    std::fs::write(&beside, lines.concat())?;
    std::fs::rename(&beside, &path)?;
    Ok(true)
}

// ---- ringing, in the app ----

type RingHook = Box<dyn Fn(&Path, &Reminder) + Send + Sync>;
fn hook() -> &'static std::sync::Mutex<Option<RingHook>> {
    static HOOK: std::sync::OnceLock<std::sync::Mutex<Option<RingHook>>> = std::sync::OnceLock::new();
    HOOK.get_or_init(|| std::sync::Mutex::new(None))
}

/// What else is done when one rings (the app sends notifications through Apple with it).
/// `data` is the data folder. Once is enough; a second one takes the place of the first.
pub fn on_ring(f: impl Fn(&Path, &Reminder) + Send + Sync + 'static) { *hook().lock().unwrap() = Some(Box::new(f)) }

/// The line the home session gets when one rang, if the user wants it told.
pub fn told_home(r: &Reminder, clock: &dyn Clock) -> String {
    let late = if r.missed() { format!(", missed at {}", when_words(r.due, r.rang, clock)) } else { String::new() };
    format!("[{} {} rang: \"{}\" ({}{late}). The user was shown it on the Mac and the phones; nothing needs an answer unless it is about work you follow.]",
            if r.alarm { "Alarm" } else { "Reminder" }, r.id, r.text, when_words(r.rang, r.rang, clock))
}

/// The keeper's look: ring what is due, and do what the app wants done then. `data` is the
/// data folder. Answers those that rang.
pub fn look(data: &Path, now: f64) -> Vec<Reminder> {
    let folder = folder(data);
    let rang = ring(&folder, now, &System);
    if rang.is_empty() { return rang }
    let settings = Settings::new(data.join("config"));
    let tell = settings.get_or(TELL_HOME_KEY, "off") == "on";
    let sessions = if tell { crate::sessions::local(&std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()), &data.join("asks"), crate::sessions::ps_procs) } else { vec![] };
    for r in &rang {
        eprintln!("REMINDERS: {} {} rang{}", if r.alarm { "alarm" } else { "reminder" }, r.id, if r.missed() { " (missed)" } else { "" });
        if let Some(f) = hook().lock().unwrap().as_ref() { f(data, r) }
        if tell { if let Err(why) = crate::home::hand(data, &sessions, &told_home(r, &System)) { eprintln!("REMINDERS: the home session was not told: {why}") } }
    }
    rang
}

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("relay-reminders-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Madrid in winter: an hour ahead of UTC.
    const ZONE: Fixed = Fixed(3600);
    /// Monday 14 December 2026, 10:00 there.
    fn monday_10() -> f64 { ZONE.time(2026, 12, 14, 10, 0, 0) }
    fn at(day: u32, hour: u32, minute: u32) -> f64 { ZONE.time(2026, 12, day, hour, minute, 0) }

    #[test]
    fn the_calendar_sums_are_right() {
        for days in [-800_000i64, -1, 0, 1, 59, 60, 365, 10_957, 20_801, 2_932_896] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days, "{y}-{m}-{d}");
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(days_from_civil(2024, 2, 30), days_from_civil(2024, 3, 1), "a day past the month's end goes on");
        assert_eq!(days_from_civil(2026, 12, 32), days_from_civil(2027, 1, 1));
        assert_eq!(days_from_civil(2026, 13, 1), days_from_civil(2027, 1, 1), "a month past the year's end too");
        let l = ZONE.local(monday_10());
        assert_eq!((l.year, l.month, l.day, l.hour, l.minute, l.weekday), (2026, 12, 14, 10, 0, 1), "a Monday");
        // This Mac's own clock goes there and back.
        let t = 1_800_000_000.0;
        let l = System.local(t);
        assert_eq!(System.time(l.year, l.month, l.day, l.hour, l.minute, l.second), t);
    }

    #[test]
    fn a_length_of_time_is_read_as_it_is_said() {
        for (said, secs) in [("20m", 1200.0), ("20 m", 1200.0), ("20 min", 1200.0), ("2h", 7200.0), ("1h30m", 5400.0), ("1h 30m", 5400.0),
                             ("1 hour and 30 minutes", 5400.0), ("90 seconds", 90.0), ("1s", 1.0), ("an hour", 3600.0), ("a minute", 60.0),
                             ("half an hour", 1800.0), ("1.5h", 5400.0), ("2 days", 172_800.0), ("1 week", 604_800.0), ("15", 900.0), ("10M", 600.0)] {
            assert_eq!(read_duration(said), Some(secs), "{said}");
        }
        for wrong in ["", "soon", "20 parsecs", "h", "-5m", "0m", "5 5", "m20"] { assert_eq!(read_duration(wrong), None, "{wrong}") }
    }

    #[test]
    fn when_is_read_in_the_macs_time_zone() {
        let now = monday_10();
        let read = |said: &str| read_when(said, now, &ZONE);
        assert_eq!(read("in 20m"), Ok(now + 1200.0));
        assert_eq!(read("In 2h"), Ok(now + 7200.0));
        assert_eq!(read("in 1s"), Ok(now + 1.0));
        assert_eq!(read("at 17:30"), Ok(at(14, 17, 30)));
        assert_eq!(read("17:30"), Ok(at(14, 17, 30)));
        assert_eq!(read("at 5pm"), Ok(at(14, 17, 0)));
        assert_eq!(read("at 5:15 pm"), Ok(at(14, 17, 15)));
        assert_eq!(read("at 12am"), Ok(at(15, 0, 0)), "midnight, the coming one");
        assert_eq!(read("at noon"), Ok(at(14, 12, 0)));
        assert_eq!(read("at 9:00"), Ok(at(15, 9, 0)), "passed today: the next one, tomorrow");
        assert_eq!(read("at 10:00"), Ok(at(15, 10, 0)), "this very minute has passed too");
        assert_eq!(read("tomorrow 9:00"), Ok(at(15, 9, 0)));
        assert_eq!(read("tomorrow at 9am"), Ok(at(15, 9, 0)));
        assert_eq!(read("today 18:00"), Ok(at(14, 18, 0)));
        assert!(read("today 9:00").unwrap_err().contains("has passed today"), "said today, and passed: refused, not moved");
        assert_eq!(read("wednesday 9am"), Ok(at(16, 9, 0)));
        assert_eq!(read("fri 18:00"), Ok(at(18, 18, 0)));
        assert_eq!(read("monday 11:00"), Ok(at(14, 11, 0)), "today is Monday, and 11:00 is ahead");
        assert_eq!(read("monday 9:00"), Ok(at(21, 9, 0)), "passed: a week on");
        assert_eq!(read("next monday 9:00"), Ok(at(21, 9, 0)));
        assert_eq!(read("2026-12-24 18:00"), Ok(at(24, 18, 0)));
        assert_eq!(read("2026-12-24T18:00:30"), Ok(at(24, 18, 0) + 30.0));
        assert_eq!(read("2026-12-24T17:00Z"), Ok(at(24, 18, 0)), "its own offset: UTC");
        assert_eq!(read("2026-12-24T19:00+02:00"), Ok(at(24, 18, 0)));
        assert_eq!(read("2026-12-31 23:59"), Ok(at(31, 23, 59)));
        // Over the year's end.
        let late = ZONE.time(2026, 12, 31, 23, 0, 0);
        assert_eq!(read_when("tomorrow 8:00", late, &ZONE), Ok(ZONE.time(2027, 1, 1, 8, 0, 0)));
        assert_eq!(read_when("in 2h", late, &ZONE), Ok(late + 7200.0));
        // Refused, and why.
        for past in ["2026-12-13 18:00", "2025-01-01T00:00"] { assert!(read(past).unwrap_err().contains("has passed"), "{past}") }
        for wrong in ["", "soonish", "at 25:00", "at 13pm", "at 9:75", "2026-02-30 10:00", "2026-12-24", "in", "in forever", "tomorrow", "2026-13-01 10:00"] {
            let why = read(wrong).unwrap_err();
            assert!(why.contains("in 20m") || why.contains("what time"), "{wrong}: {why}");
        }
        assert!(read("in 4000 days").unwrap_err().contains("three years"));
    }

    #[test]
    fn a_repeat_rings_at_the_same_time_on_the_wall_clock() {
        let start = at(14, 9, 0);
        assert_eq!(following(start, start, Repeat::Daily, &ZONE), Some(at(15, 9, 0)));
        assert_eq!(following(start, start, Repeat::Weekly, &ZONE), Some(at(21, 9, 0)));
        assert_eq!(following(start, start, Repeat::Never, &ZONE), None);
        // Friday's: Monday next.
        assert_eq!(following(at(18, 9, 0), at(18, 9, 0), Repeat::Weekdays, &ZONE), Some(at(21, 9, 0)));
        // Missed for long: the first one after now, never one in the past.
        assert_eq!(following(start, at(30, 12, 0), Repeat::Daily, &ZONE), Some(at(31, 9, 0)));
        assert_eq!(following(start, ZONE.time(2027, 3, 1, 8, 0, 0), Repeat::Weekly, &ZONE), Some(ZONE.time(2027, 3, 1, 9, 0, 0)));
        // A weekday reminder set for a Saturday starts on Monday.
        assert_eq!(first_ring(at(19, 9, 0), Repeat::Weekdays, &ZONE), at(21, 9, 0));
        assert_eq!(first_ring(at(19, 9, 0), Repeat::Daily, &ZONE), at(19, 9, 0));
        assert_eq!(Repeat::read("every day"), Some(Repeat::Daily));
        assert_eq!(Repeat::read("Weekdays"), Some(Repeat::Weekdays));
        assert_eq!(Repeat::read("hourly"), None);
    }

    #[test]
    fn times_are_said_short() {
        let now = monday_10();
        assert_eq!(when_words(at(14, 17, 30), now, &ZONE), "today 17:30");
        assert_eq!(when_words(at(15, 9, 0), now, &ZONE), "tomorrow 09:00");
        assert_eq!(when_words(at(13, 9, 0), now, &ZONE), "yesterday 09:00");
        assert_eq!(when_words(at(21, 9, 5), now, &ZONE), "Mon 21 Dec 09:05");
        assert_eq!(when_words(ZONE.time(2027, 1, 4, 9, 0, 0), now, &ZONE), "Mon 4 Jan 2027 09:00");
        assert_eq!([0.5, 30.0, 1200.0, 3600.0, 7500.0, 5.0 * 86_400.0].map(|s| how_soon(now + s, now)),
                   ["now", "in 30 s", "in 20 min", "in 1 h", "in 2 h 5 min", "in 5 days"]);
    }

    #[test]
    fn reminders_are_kept_written_whole_and_a_broken_file_is_put_aside() {
        let folder = scratch("store");
        let now = monday_10();
        let first = add(&folder, "  Stretch\n your legs ", now + 120.0, false, Repeat::Never, now, &ZONE).unwrap();
        assert_eq!((first.id.as_str(), first.text.as_str(), first.at), ("r1", "Stretch your legs", now + 120.0));
        let second = add(&folder, "Stand-up", at(19, 9, 30), true, Repeat::Weekdays, now, &ZONE).unwrap();
        assert_eq!((second.id.as_str(), second.at, second.kind().as_str()), ("r2", at(21, 9, 30), "alarm, weekdays"), "set for Saturday: Monday");
        assert!(add(&folder, " ", now + 60.0, false, Repeat::Never, now, &ZONE).is_err());
        assert!(add(&folder, "Late", now - 1.0, false, Repeat::Never, now, &ZONE).unwrap_err().contains("has passed"));
        assert_eq!(all(&folder).len(), 2);
        // Written whole: nothing is left beside it.
        let names: Vec<String> = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec![FILE.to_string()]);
        // Forgotten: the id is not used again.
        assert_eq!(forget(&folder, "R1").unwrap().text, "Stretch your legs", "ids in any case");
        assert!(forget(&folder, "r1").unwrap_err().contains("no reminder r1"));
        assert_eq!(add(&folder, "Tea", now + 60.0, false, Repeat::Never, now, &ZONE).unwrap().id, "r3");
        assert_eq!(forget(&folder, "3").unwrap().id, "r3", "a number alone is its id");
        // Cut short or written over by hand: put aside, never lost, and begun anew.
        std::fs::write(file(&folder), "{\"next\": 4, \"reminders\": [{\"id\": ").unwrap();
        let (store, note) = load(&folder);
        assert_eq!(store, Store::default());
        assert!(note.unwrap().contains("put aside"));
        let aside: Vec<String> = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(".broken-")).collect();
        assert_eq!(aside.len(), 1);
        assert!(std::fs::read_to_string(folder.join(&aside[0])).unwrap().starts_with("{\"next\": 4"));
        assert_eq!(add(&folder, "Again", now + 60.0, false, Repeat::Never, now, &ZONE).unwrap().id, "r1");
        // An empty file is no reminders, not a broken one; a file of an older or newer kind keeps what it can.
        std::fs::write(file(&folder), "").unwrap();
        assert_eq!(load(&folder), (Store::default(), None));
        std::fs::write(file(&folder), "{\"reminders\":[{\"id\":\"r9\",\"text\":\"Old\",\"at\":5,\"colour\":\"red\"}]}").unwrap();
        assert_eq!(load(&folder).0.reminders[0].text, "Old");
        // Nothing to ring in a folder without the file: none is made.
        let empty = scratch("store-none");
        assert!(ring(&empty, now, &ZONE).is_empty());
        assert!(!file(&empty).exists());
        let _ = std::fs::remove_dir_all(folder);
        let _ = std::fs::remove_dir_all(empty);
    }

    #[test]
    fn what_is_due_rings_once_and_waits_for_done_or_snooze() {
        let folder = scratch("ring");
        let now = monday_10();
        add(&folder, "Stretch", now + 60.0, false, Repeat::Never, now, &ZONE).unwrap();
        add(&folder, "Stand-up", at(14, 10, 30), true, Repeat::Daily, now, &ZONE).unwrap();
        assert!(ring(&folder, now + 30.0, &ZONE).is_empty(), "not yet");
        let rang = ring(&folder, now + 62.0, &ZONE);
        assert_eq!(rang.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r1"]);
        assert!(!rang[0].missed(), "two seconds late is on time");
        assert!(ring(&folder, now + 65.0, &ZONE).is_empty(), "once");
        assert_eq!(ringing(&folder).len(), 1);
        assert_eq!(next_up(&all(&folder)).unwrap().id, "r2");
        // Done: a reminder that does not repeat goes; twice changes nothing.
        assert_eq!(done(&folder, "r1"), Ok(true));
        assert_eq!(done(&folder, "r1"), Ok(false));
        assert_eq!(all(&folder).len(), 1);
        // The daily alarm rings, and is set for tomorrow at once.
        let rang = ring(&folder, at(14, 10, 30) + 1.0, &ZONE);
        assert_eq!((rang[0].id.as_str(), rang[0].at, rang[0].due), ("r2", at(15, 10, 30), at(14, 10, 30)));
        // Snoozed: it stops ringing and rings again then; its days go on as before.
        let snoozed = snooze(&folder, "r2", SNOOZE, at(14, 10, 31)).unwrap();
        assert_eq!((snoozed.ringing(), snoozed.snooze, snoozed.next()), (false, at(14, 10, 41), Some(at(14, 10, 41))));
        assert!(ring(&folder, at(14, 10, 40), &ZONE).is_empty());
        let rang = ring(&folder, at(14, 10, 41), &ZONE);
        assert_eq!((rang.len(), rang[0].snooze, rang[0].at), (1, 0.0, at(15, 10, 30)));
        // An alarm rings until it is answered; Done leaves the one that repeats for tomorrow.
        assert!(ring(&folder, at(14, 13, 0), &ZONE).is_empty());
        assert_eq!(ringing(&folder).len(), 1, "an alarm still rings hours later");
        assert_eq!(done(&folder, "r2"), Ok(true));
        assert_eq!(all(&folder)[0].next(), Some(at(15, 10, 30)));
        // A reminder that nobody answered stops after an hour.
        add(&folder, "Water the plants", at(14, 14, 0), false, Repeat::Never, at(14, 13, 0), &ZONE).unwrap();
        assert_eq!(ring(&folder, at(14, 14, 0), &ZONE).len(), 1);
        assert!(ring(&folder, at(14, 14, 30), &ZONE).is_empty());
        assert_eq!(ringing(&folder).len(), 1);
        ring(&folder, at(14, 15, 1), &ZONE);
        assert!(ringing(&folder).is_empty() && !all(&folder).iter().any(|r| r.text == "Water the plants"), "gone after an hour");
        // Snoozed before it rang: moved, not rung twice.
        let tea = add(&folder, "Tea", at(14, 16, 0), false, Repeat::Never, at(14, 15, 0), &ZONE).unwrap();
        snooze(&folder, &tea.id, 3600.0, at(14, 15, 30)).unwrap();
        assert!(ring(&folder, at(14, 16, 0), &ZONE).is_empty());
        assert_eq!(ring(&folder, at(14, 16, 30), &ZONE).len(), 1);
        assert!(snooze(&folder, "r99", 60.0, now).unwrap_err().contains("no reminder"));
        assert!(snooze(&folder, &tea.id, 0.0, now).is_err());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_reminder_missed_while_the_mac_slept_rings_once_marked_missed() {
        let folder = scratch("missed");
        let now = monday_10();
        add(&folder, "Call the bank", at(14, 11, 0), false, Repeat::Never, now, &ZONE).unwrap();
        add(&folder, "Pills", at(14, 10, 30), true, Repeat::Daily, now, &ZONE).unwrap();
        // The Mac wakes three days later.
        let wake = at(17, 12, 0);
        let rang = ring(&folder, wake, &ZONE);
        assert_eq!(rang.len(), 2, "each once, not once for every day missed");
        let pills = rang.iter().find(|r| r.id == "r2").unwrap();
        assert!(pills.missed());
        assert_eq!(pills.due, at(14, 10, 30));
        assert_eq!(pills.at, at(18, 10, 30), "and on from tomorrow");
        assert_eq!(pills.ring_text(&ZONE), "Pills (missed at Mon 14 Dec 10:30)");
        let bank = rang.iter().find(|r| r.id == "r1").unwrap();
        assert_eq!(bank.ring_text(&ZONE), "Call the bank (missed at Mon 14 Dec 11:00)");
        assert!(ring(&folder, wake + 5.0, &ZONE).is_empty());
        let lines: Vec<String> = all(&folder).iter().map(|r| line(r, wake, &ZONE)).collect();
        assert!(lines[1].starts_with("r2\tRINGING since today 12:00, missed at Mon 14 Dec 10:30; next tomorrow 10:30\talarm, daily\tPills"), "{}", lines[1]);
        assert!(told_home(pills, &ZONE).starts_with("[Alarm r2 rang: \"Pills\" (today 12:00, missed at Mon 14 Dec 10:30)."));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn its_files_are_made_when_missing_and_never_written_over() {
        let folder = scratch("files").join("home");
        assert_eq!(make_files(&folder).unwrap(), vec![TASKS, NOTES, FILE]);
        assert!(std::fs::read_to_string(folder.join(TASKS)).unwrap().starts_with("# Tasks"));
        assert_eq!(load(&folder), (Store { next: 1, reminders: vec![] }, None), "an empty reminders file that reads");
        std::fs::write(folder.join(TASKS), "My own list\n- [ ] Call the bank\n  * [ ] Book the dentist\n- [x] Pay rent\n- [ ]\n").unwrap();
        std::fs::write(folder.join(NOTES), "Mine.").unwrap();
        assert!(make_files(&folder).unwrap().is_empty(), "there already: left as they are");
        assert_eq!(std::fs::read_to_string(folder.join(NOTES)).unwrap(), "Mine.");
        assert_eq!(open_tasks(&folder, 10), ["Call the bank", "Book the dentist"]);
        assert_eq!(open_tasks(&folder, 1), ["Call the bank"]);
        assert!(tick_task(&folder, "Book the dentist").unwrap());
        assert!(!tick_task(&folder, "Book the dentist").unwrap(), "ticked once");
        assert!(!tick_task(&folder, "Walk the dog").unwrap());
        assert_eq!(std::fs::read_to_string(folder.join(TASKS)).unwrap(), "My own list\n- [ ] Call the bank\n  * [x] Book the dentist\n- [x] Pay rent\n- [ ]\n");
        let _ = std::fs::remove_dir_all(folder.parent().unwrap());
    }

    #[test]
    fn the_file_is_held_while_two_change_it_at_once() {
        let folder = scratch("held");
        let now = monday_10();
        let threads: Vec<_> = (0..8).map(|i| {
            let folder = folder.clone();
            std::thread::spawn(move || { add(&folder, &format!("One {i}"), now + 60.0, false, Repeat::Never, now, &ZONE).unwrap(); })
        }).collect();
        for t in threads { t.join().unwrap() }
        let mut ids: Vec<String> = all(&folder).into_iter().map(|r| r.id).collect();
        ids.sort();
        assert_eq!(ids.len(), 8, "none lost");
        ids.dedup();
        assert_eq!(ids.len(), 8, "none twice");
        let _ = std::fs::remove_dir_all(folder);
    }
}

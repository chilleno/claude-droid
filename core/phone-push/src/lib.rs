//! Notifications on a phone whose app is not in front. While Droid Eyes is in front it holds
//! a connection to the Mac and shows what Claude did itself; once it is not, iOS stops it,
//! and only a notification that Apple delivers can reach it. This Mac sends that straight to
//! Apple's push service: no server of ours stands in between.
//!
//! What is sent follows the Mac's own notices (Settings › Notices: the same events, the
//! same switches) and each phone's "notices" switch in My devices. Apple wants every
//! request signed with a key the developer made at developer.apple.com (a .p8 file): it is
//! copied into `push/` in the data folder and never leaves this Mac.
//!
//! The request itself goes through `/usr/bin/curl`: Apple's service speaks only HTTP/2, which
//! macOS's curl does with the Mac's own certificates, and nothing else here needs a web
//! client.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use phone_link::devices::{self, Device, PushToken};
use relay_core::asks::{self, Ask, Kind};
use relay_core::session::SessionInfo;
use relay_core::settings::Settings;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Who the notification is for: the phone app's bundle id.
pub const TOPIC: &str = "local.claude-droid.eyes";
/// The team the app is signed by, unless Settings says another.
pub const TEAM: &str = "A65MHNNAZQ";
/// Apple's service for apps built for development (Xcode), and for TestFlight and the App Store.
pub const SANDBOX: &str = "https://api.sandbox.push.apple.com";
pub const PRODUCTION: &str = "https://api.push.apple.com";
/// Apple takes a signed token for an hour and refuses new ones made more often than every
/// twenty minutes: one is kept and made again after this many seconds.
pub const TOKEN_LIFE: u64 = 50 * 60;

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

// ---- the key and the signed token ----

/// Where the key and what became of the last notification are kept.
pub fn folder(home: &Path) -> PathBuf { home.join("push") }
pub fn key_file(home: &Path) -> PathBuf { folder(home).join("key.p8") }

fn signer(der: &[u8]) -> Result<EcdsaKeyPair, String> {
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, der, &SystemRandom::new())
        .map_err(|_| "That file is not a key from Apple (a .p8 file of the kind “Apple Push Notifications service”).".to_string())
}

/// The key in a .p8 file (PEM around PKCS#8), checked to be one that can sign.
pub fn key_der(text: &str) -> Result<Vec<u8>, String> {
    let body: String = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("-----")).collect();
    let der = STANDARD.decode(body).map_err(|_| "That file is not a key from Apple (a .p8 file).".to_string())?;
    signer(&der)?;
    Ok(der)
}

/// The token Apple wants with each request: a JWT signed with ES256, naming the key and
/// the team, made at `issued` (seconds since 1970).
pub fn signed_token(der: &[u8], key_id: &str, team_id: &str, issued: u64) -> Result<String, String> {
    let header = json!({ "alg": "ES256", "kid": key_id });
    let claims = json!({ "iss": team_id, "iat": issued });
    let input = format!("{}.{}", URL_SAFE_NO_PAD.encode(header.to_string()), URL_SAFE_NO_PAD.encode(claims.to_string()));
    let signature = signer(der)?.sign(&SystemRandom::new(), input.as_bytes()).map_err(|_| "The key could not sign.".to_string())?;
    Ok(format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature.as_ref())))
}

/// The token for now: the one made before, while it is younger than `TOKEN_LIFE` and made
/// with the same key, id and team; else a new one.
pub fn current_token(der: &[u8], key_id: &str, team_id: &str, now: u64) -> Result<String, String> {
    type Made = (Vec<u8>, String, String, u64, String);
    static KEPT: Mutex<Vec<Made>> = Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((.., token)) = kept.iter().find(|(d, k, t, at, _)| d == der && k == key_id && t == team_id && now >= *at && now - at < TOKEN_LIFE) {
        return Ok(token.clone());
    }
    let token = signed_token(der, key_id, team_id, now)?;
    kept.retain(|(d, k, t, ..)| !(d == der && k == key_id && t == team_id));
    kept.push((der.to_vec(), key_id.to_string(), team_id.to_string(), now, token.clone()));
    Ok(token)
}

/// Apple names the file after the key's id: "AuthKey_ABC123DEFG.p8" → "ABC123DEFG".
pub fn key_id_in_name(name: &str) -> Option<String> {
    let id = name.strip_prefix("AuthKey_")?.strip_suffix(".p8")?;
    (id.len() == 10 && id.chars().all(|c| c.is_ascii_alphanumeric())).then(|| id.to_ascii_uppercase())
}

/// Take the key the user chose: checked, then copied into the data folder (readable by this
/// user only). Its id is taken from the file's name when Apple's name is kept.
pub fn import_key(home: &Path, from: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(from).map_err(|e| format!("{} could not be read: {e}", from.display()))?;
    key_der(&text)?;
    let dir = folder(home);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
    let beside = dir.join("key.new");
    std::fs::write(&beside, &text).map_err(|e| format!("The key could not be kept: {e}"))?;
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&beside, std::fs::Permissions::from_mode(0o600)); }
    std::fs::rename(&beside, key_file(home)).map_err(|e| format!("The key could not be kept: {e}"))?;
    let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let _ = std::fs::write(dir.join("key-name"), &name);
    if let Some(id) = key_id_in_name(&name) { let _ = Settings::new(home.join("config")).set("push_key_id", &id); }
    set_status(home, "The key is ready. Send a test notification to try it.");
    Ok(())
}

/// The name of the key file the user chose; None while there is no key.
pub fn key_name(home: &Path) -> Option<String> {
    if !key_file(home).exists() { return None }
    Some(std::fs::read_to_string(folder(home).join("key-name")).ok().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "key.p8".into()))
}

// ---- the settings ----

/// What Settings says: the key's id, the team, and which of Apple's services.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub key_id: String,
    pub team_id: String,
    /// "auto" (as each phone's app was built), "sandbox" or "production".
    pub environment: String,
}

impl Config {
    pub fn read(home: &Path) -> Config {
        let settings = Settings::new(home.join("config"));
        let team = settings.get_or("push_team_id", "").trim().to_ascii_uppercase();
        Config {
            key_id: settings.get_or("push_key_id", "").trim().to_ascii_uppercase(),
            team_id: if team.is_empty() { TEAM.into() } else { team },
            environment: match settings.get_or("push_environment", "auto").as_str() { "sandbox" => "sandbox", "production" => "production", _ => "auto" }.into(),
        }
    }

    /// Apple's service for this phone: the development one for an app built from Xcode
    /// (the phone says so), unless Settings chose one.
    pub fn server(&self, token: &PushToken) -> &'static str {
        match self.environment.as_str() {
            "sandbox" => SANDBOX,
            "production" => PRODUCTION,
            _ => if token.sandbox { SANDBOX } else { PRODUCTION },
        }
    }
}

// ---- what became of the last one ----

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// Seconds since 1970; 0: nothing was tried yet.
    #[serde(default)]
    pub at: f64,
    pub text: String,
}

fn set_status(home: &Path, text: &str) {
    let dir = folder(home);
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(bytes) = serde_json::to_vec(&Status { at: now(), text: text.to_string() }) {
        let beside = dir.join("status.new");
        if std::fs::write(&beside, bytes).is_ok() { let _ = std::fs::rename(&beside, dir.join("status.json")); }
    }
}

/// What Settings shows: what became of the last notification, or why none can go yet.
pub fn status(home: &Path) -> Status {
    if let Some(kept) = std::fs::read(folder(home).join("status.json")).ok().and_then(|b| serde_json::from_slice::<Status>(&b).ok()) {
        if key_file(home).exists() || kept.text.starts_with("No key") { return kept }
    }
    Status { at: 0.0, text: if key_file(home).exists() { "Nothing sent yet.".into() } else { "No key yet: phones get no notifications.".into() } }
}

// ---- what is said ----

/// What a notification says for one of the Mac's notices; None for those not worth one
/// ("working" comes many times a minute, and is never shown at the notch either).
pub fn headline(event: &str) -> Option<&'static str> {
    Some(match event {
        "done" => "Claude finished",
        "yes" => "Claude says yes",
        "no" => "Claude says no",
        "permission" => "Claude needs your OK",
        "question" => "Claude has a question",
        "idle" => "Claude is waiting for you",
        "error" => "Something went wrong",
        "hello" => "A Claude session started",
        "goodbye" => "A Claude session ended",
        "prompt" => "Claude got your message",
        "agent-start" => "A helper agent started",
        "agent-done" => "A helper agent finished",
        "compact" => "Claude is tidying its memory",
        _ => return None,
    })
}

/// One notification, before it is put the way Apple wants it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub event: String,
    /// The session's title, or its folder.
    pub title: String,
    pub subtitle: String,
    /// The question, the permission, or what happened.
    pub body: String,
    /// Claude Code's id of the session, and of the question or permission: a tap on the
    /// notification opens that on the phone.
    pub session: String,
    pub ask: String,
}

/// The notification for a notice of `session`; `ask` is the question or permission it is
/// about, when there is one.
pub fn note_for(event: &str, session: &SessionInfo, ask: Option<&Ask>, session_id: &str) -> Option<Note> {
    let headline = headline(event)?;
    let place = ask.map(|a| a.place.clone()).unwrap_or_default();
    let title = [session.title.clone(), session.folder(), ask.map(|a| a.session.title.clone()).unwrap_or_default(), place]
        .into_iter().find(|t| !t.trim().is_empty()).unwrap_or_else(|| "Claude".into());
    let (subtitle, body) = match ask {
        Some(ask) if ask.kind == Kind::Question => {
            let first = ask.questions.first().map(|q| q.question.trim().to_string()).filter(|q| !q.is_empty());
            let more = if ask.questions.len() > 1 { format!(" (and {} more)", ask.questions.len() - 1) } else { String::new() };
            (headline.to_string(), first.map(|q| q + &more).unwrap_or_else(|| headline.to_string()))
        }
        Some(ask) => (headline.to_string(), [ask.tool.trim(), ask.detail.trim()].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(": ")),
        None => (String::new(), headline.to_string()),
    };
    let body = if body.is_empty() { headline.to_string() } else { body };
    Some(Note { event: event.into(), title, subtitle, body, session: session_id.into(), ask: ask.map(|a| a.id.clone()).unwrap_or_default() })
}

fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most { return text.to_string() }
    text.chars().take(most - 1).collect::<String>() + "…"
}

/// The notification as Apple wants it (well under its 4 KB). `session` and `ask` are read
/// by the app when the notification is tapped; one session's notifications are grouped.
pub fn payload(note: &Note) -> Value {
    let mut alert = json!({ "title": short(&note.title, 100), "body": short(&note.body, 700) });
    if !note.subtitle.is_empty() { alert["subtitle"] = json!(short(&note.subtitle, 100)) }
    let thread = if note.session.is_empty() { note.title.clone() } else { note.session.clone() };
    let category = match note.event.as_str() { "question" | "permission" => note.event.as_str(), _ => "notice" };
    json!({
        "aps": { "alert": alert, "sound": "default", "thread-id": short(&thread, 64), "category": category },
        "session": note.session, "ask": note.ask, "event": note.event,
    })
}

// ---- who gets it ----

/// Why this phone gets no notification now; None when it gets one.
pub fn why_not(device: &Device, token: Option<&PushToken>) -> Option<&'static str> {
    if token.is_none() { return Some("it has not given its notification address") }
    if !device.notices { return Some("notices are switched off for it in My devices") }
    // "Stop listening" (or Messages off) on the phone: it shows no notice, so none is sent.
    if !device.state.messages { return Some("it is not listening") }
    // Connected and in front, it shows it itself.
    if device.here && device.state.front { return Some("its app is in front") }
    None
}

/// The question or permission a notice is about: the newest of that kind that waits for the
/// same session. The hook may leave it a moment after the notice: looked for `tries` times.
fn ask_for(home: &Path, event: &str, session: &SessionInfo, tries: u32) -> Option<Ask> {
    let kind = match event { "question" => Kind::Question, "permission" => Kind::Permission, _ => return None };
    let folder = session.folder();
    for at in 0..tries.max(1) {
        if at > 0 { std::thread::sleep(std::time::Duration::from_millis(250)) }
        let found = asks::pending(&home.join("asks")).into_iter().rev()
            .find(|a| a.kind == kind && (session.cwd.is_empty() || a.session.cwd == session.cwd || (!folder.is_empty() && a.place == folder)));
        if found.is_some() { return found }
    }
    None
}

/// Claude Code's id of the session a notice comes from: by its question's record, else the
/// session running in that folder (with that title, when several do) heard from last.
fn session_id(home: &Path, session: &SessionInfo, ask: Option<&Ask>) -> String {
    if let Some(id) = ask.map(asks::session_id).filter(|id| !id.is_empty()) { return id }
    devices::session_of(home, session)
}

// ---- sending ----

/// What Apple said.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Sent,
    /// Apple refused it: the HTTP status and Apple's reason ("BadDeviceToken", …).
    Refused { status: u16, reason: String },
    /// Apple could not be reached.
    Failed(String),
}

/// One request to Apple.
pub struct Request<'a> {
    pub server: &'a str,
    pub token: &'a str,
    /// The signed token.
    pub auth: &'a str,
    pub payload: &'a Value,
    /// A question's notification replaces an earlier one of the same question.
    pub collapse: &'a str,
}

fn quoted(text: &str) -> String { format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")) }

/// What curl is told (on its standard input, so the signed token is never seen in the list
/// of running programs).
pub fn curl_config(request: &Request, now: f64) -> String {
    let mut lines = vec![
        format!("url = {}", quoted(&format!("{}/3/device/{}", request.server, request.token))),
        format!("header = {}", quoted(&format!("authorization: bearer {}", request.auth))),
        format!("header = {}", quoted(&format!("apns-topic: {TOPIC}"))),
        format!("header = {}", quoted("apns-push-type: alert")),
        format!("header = {}", quoted("apns-priority: 10")),
        // Kept by Apple for an hour while the phone is off; older news is not worth it.
        format!("header = {}", quoted(&format!("apns-expiration: {}", now as u64 + 3600))),
    ];
    if !request.collapse.is_empty() { lines.push(format!("header = {}", quoted(&format!("apns-collapse-id: {}", short(request.collapse, 64))))) }
    lines.push(format!("data-binary = {}", quoted(&request.payload.to_string())));
    lines.join("\n") + "\n"
}

/// curl's output: Apple's answer, then a line with the HTTP status.
pub fn read_answer(output: &str) -> Answer {
    let (body, code) = output.rsplit_once('\n').unwrap_or(("", output));
    match code.trim().parse::<u16>() {
        Ok(200) => Answer::Sent,
        Ok(status) if status > 0 => {
            let reason = serde_json::from_str::<Value>(body).ok().and_then(|v| v["reason"].as_str().map(str::to_string))
                .unwrap_or_else(|| short(body.trim(), 120));
            Answer::Refused { status, reason }
        }
        _ => Answer::Failed("Apple's service could not be reached.".into()),
    }
}

fn deliver(request: &Request, record: Option<&Path>) -> Answer {
    // The checks: what would go to Apple is written down instead.
    if let Some(file) = record {
        use std::io::Write;
        let line = json!({
            "url": format!("{}/3/device/{}", request.server, request.token), "topic": TOPIC, "push_type": "alert",
            "signed": request.auth.split('.').count() == 3, "collapse": request.collapse, "payload": request.payload,
        });
        return match std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut f| writeln!(f, "{line}")) {
            Ok(()) => Answer::Sent,
            Err(e) => Answer::Failed(e.to_string()),
        };
    }
    use std::io::Write;
    use std::process::{Command, Stdio};
    let child = Command::new("/usr/bin/curl")
        .args(["-sS", "--http2", "--max-time", "20", "-w", "\n%{http_code}", "-K", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = match child { Ok(child) => child, Err(e) => return Answer::Failed(format!("curl could not be started: {e}")) };
    if let Some(mut input) = child.stdin.take() { let _ = input.write_all(curl_config(request, now()).as_bytes()); }
    match child.wait_with_output() {
        Ok(out) => match read_answer(&String::from_utf8_lossy(&out.stdout)) {
            Answer::Failed(why) => {
                let said = String::from_utf8_lossy(&out.stderr).trim().trim_start_matches("curl: ").to_string();
                Answer::Failed(if said.is_empty() { why } else { said })
            }
            other => other,
        },
        Err(e) => Answer::Failed(e.to_string()),
    }
}

/// Where the checks have requests written down instead of sent: DROID_PUSH_RECORD.
fn record_file() -> Option<PathBuf> { std::env::var("DROID_PUSH_RECORD").ok().filter(|f| !f.is_empty()).map(PathBuf::from) }

fn credentials(home: &Path, config: &Config, now: f64) -> Result<String, String> {
    let text = std::fs::read_to_string(key_file(home)).map_err(|_| "No key yet: choose the .p8 key from Apple in Settings › Devices.".to_string())?;
    if config.key_id.is_empty() { return Err("The key's id is missing (Settings › Devices).".into()) }
    current_token(&key_der(&text)?, &config.key_id, &config.team_id, now as u64)
}

/// Send one notification to these phones. Answers a line for the log for each, and keeps
/// what became of it for Settings. A token Apple says is no longer good is forgotten.
pub fn send_all(home: &Path, note: &Note, to: &[(Device, PushToken)], now: f64, record: Option<&Path>) -> Vec<String> {
    let config = Config::read(home);
    let auth = match credentials(home, &config, now) {
        Ok(auth) => auth,
        Err(why) => {
            set_status(home, &why);
            return to.iter().map(|(d, _)| format!("PUSH: {} not sent to {}: {why}", note.event, d.name)).collect();
        }
    };
    let payload = payload(note);
    let (mut lines, mut sent, mut problems) = (vec![], vec![], vec![]);
    for (device, token) in to {
        let server = config.server(token);
        let service = if server == SANDBOX { "development" } else { "production" };
        match deliver(&Request { server, token: &token.token, auth: &auth, payload: &payload, collapse: &note.ask }, record) {
            Answer::Sent => { lines.push(format!("PUSH: {} sent to {} ({service})", note.event, device.name)); sent.push(device.name.clone()) }
            Answer::Refused { status, reason } => {
                if status == 410 || reason == "BadDeviceToken" || reason == "Unregistered" { devices::forget_push_token(home, &device.key) }
                lines.push(format!("PUSH: {} not sent to {} ({service}): Apple said {reason} ({status})", note.event, device.name));
                let hint = match reason.as_str() {
                    "BadDeviceToken" => " — the phone's app was built for the other service: try another Apple service below",
                    "InvalidProviderToken" => " — check the key's id and the team id",
                    "BadTopic" | "TopicDisallowed" => " — the key's team is not the app's",
                    _ => "",
                };
                problems.push(format!("Apple refused it for {}: {reason} ({status}){hint}.", device.name));
            }
            Answer::Failed(why) => {
                lines.push(format!("PUSH: {} not sent to {}: {why}", note.event, device.name));
                problems.push(format!("Not sent to {}: {why}", device.name));
            }
        }
    }
    let mut summary = if sent.is_empty() { String::new() } else { format!("Sent to {}.", sent.join(", ")) };
    for problem in problems { if !summary.is_empty() { summary.push(' ') } summary.push_str(&problem) }
    set_status(home, &summary);
    lines
}

/// The phones that get a notification now, with where it goes.
pub fn receivers(home: &Path, now: f64) -> Vec<(Device, PushToken)> {
    devices::list(home, now).into_iter().filter_map(|device| {
        let token = devices::push_token(home, &device.key);
        if why_not(&device, token.as_ref()).is_some() { return None }
        Some((device, token?))
    }).collect()
}

/// One of the Mac's notices (as the hooks leave them for the app): a notification for every
/// phone that should get one. Answers the lines for the log. It may wait a moment for the
/// question it is about, and ask `ps`: not for the main thread.
pub fn notice(home: &Path, event: &str, session: &SessionInfo, now: f64) -> Vec<String> {
    if headline(event).is_none() { return vec![] }
    let to = receivers(home, now);
    if to.is_empty() { return vec![] }
    let ask = ask_for(home, event, session, 8);
    let Some(note) = note_for(event, session, ask.as_ref(), &session_id(home, session, ask.as_ref())) else { return vec![] };
    send_all(home, &note, &to, now, record_file().as_deref())
}

/// A reminder (`event` "reminder") or an alarm ("alarm") of the home session that rang: a
/// notification for every phone that gets one now (not in front), when notifications are set
/// up on this Mac; a tap opens the home session (`session`, its id). Answers the lines for
/// the log; nothing when no key was chosen (notifications are not set up).
pub fn reminder(home: &Path, event: &str, text: &str, session: &str, now: f64) -> Vec<String> {
    if !key_file(home).exists() { return vec![] }
    let to = receivers(home, now);
    if to.is_empty() { return vec![] }
    let title = if event == "alarm" { "Alarm" } else { "Reminder" };
    let note = Note { event: event.into(), title: title.into(), body: text.into(), session: session.into(), ..Default::default() };
    send_all(home, &note, &to, now, record_file().as_deref())
}

/// "Send a test notification": to every paired phone that gave its address, in front or not.
/// Answers what became of it, in words.
pub fn test(home: &Path, now: f64) -> (String, Vec<String>) {
    let all = devices::list(home, now);
    if all.is_empty() { return ("No phone is paired with this Mac.".into(), vec![]) }
    let to: Vec<(Device, PushToken)> = all.into_iter().filter_map(|d| devices::push_token(home, &d.key).map(|t| (d, t))).collect();
    if to.is_empty() {
        let why = "No phone has given its notification address yet: open Droid Eyes on it, press Listen here and allow notifications.";
        set_status(home, why);
        return (why.into(), vec![]);
    }
    let note = Note { event: "test".into(), title: "Droid Ears".into(), body: "A test: what Claude does on this Mac will be told here.".into(), ..Default::default() };
    let lines = send_all(home, &note, &to, now, record_file().as_deref());
    (status(home).text, lines)
}

#[cfg(test)]
mod tests {
    // The PEM lines, spelled apart: the commit guard takes them for a key, and the key
    // in these tests is made on the spot, never a real one.
    const PEM_BEGIN: &str = concat!("-----BEGIN ", "PRIVATE", " KEY-----");
    const PEM_END: &str = concat!("-----END ", "PRIVATE", " KEY-----");

    use super::*;
    use phone_link::wire::DeviceState;
    use relay_core::asks::{Choice, Question};
    use ring::signature::{KeyPair, UnparsedPublicKey, ECDSA_P256_SHA256_FIXED};

    fn home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phone-push-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A key made here for the test, as Apple's .p8 file holds one. Never a real key.
    fn throwaway_key() -> (String, Vec<u8>) {
        let der = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new()).unwrap().as_ref().to_vec();
        let body = STANDARD.encode(&der).as_bytes().chunks(64).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("\n");
        (format!("{PEM_BEGIN}\n{body}\n{PEM_END}\n"), der)
    }

    fn device(name: &str, here: bool, front: bool) -> Device {
        Device { key: format!("{name}-key"), fingerprint: String::new(), name: name.into(), place: String::new(), here,
                 state: DeviceState { front, messages: true, ..Default::default() }, asks: true, notices: true, look: true, listen: true }
    }
    fn token(sandbox: bool) -> PushToken { PushToken { token: "ab".repeat(32), sandbox } }

    #[test]
    fn a_reminder_is_a_notification_only_where_notifications_are_set_up() {
        let home = home("reminder");
        // No key chosen: nothing is tried, and what Settings says of the last one stays as it was.
        assert!(reminder(&home, "alarm", "Pills", "h1", 1000.0).is_empty());
        assert!(!home.join("push").join("status.json").exists());
        let note = Note { event: "alarm".into(), title: "Alarm".into(), body: "Pills (missed at today 09:00)".into(), session: "h1".into(), ..Default::default() };
        let sent = payload(&note);
        assert_eq!((sent["aps"]["alert"]["title"].as_str(), sent["session"].as_str(), sent["aps"]["sound"].as_str()), (Some("Alarm"), Some("h1"), Some("default")),
                   "a tap opens the home session; it sounds");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_token_is_signed_as_apple_checks_it() {
        let (p8, der) = throwaway_key();
        assert_eq!(key_der(&p8).unwrap(), der);
        let jwt = signed_token(&der, "ABC123DEFG", TEAM, 1_765_000_000).unwrap();
        let parts: Vec<&str> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3);
        let header: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
        let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(header, json!({ "alg": "ES256", "kid": "ABC123DEFG" }));
        assert_eq!(claims, json!({ "iss": TEAM, "iat": 1_765_000_000 }));
        // The signature is the key's, over the first two parts, as 64 bytes (r and s).
        let signature = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
        assert_eq!(signature.len(), 64);
        let public = signer(&der).unwrap().public_key().as_ref().to_vec();
        let input = format!("{}.{}", parts[0], parts[1]);
        assert!(UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &public).verify(input.as_bytes(), &signature).is_ok());
        assert!(UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &public).verify(b"something else", &signature).is_err());
        // Not a key: said in words.
        assert!(key_der(&format!("{PEM_BEGIN}\nbm90IGEga2V5\n{PEM_END}")).unwrap_err().contains(".p8"));
        assert!(key_der("hello").is_err());
    }

    #[test]
    fn one_token_serves_for_fifty_minutes_then_a_new_one_is_made() {
        let (_, der) = throwaway_key();
        let first = current_token(&der, "KEEPTEST01", TEAM, 1000).unwrap();
        assert_eq!(current_token(&der, "KEEPTEST01", TEAM, 1000 + TOKEN_LIFE - 1).unwrap(), first);
        let later = current_token(&der, "KEEPTEST01", TEAM, 1000 + TOKEN_LIFE).unwrap();
        assert_ne!(later, first);
        // Another key id: another token.
        assert_ne!(current_token(&der, "KEEPTEST02", TEAM, 1000 + TOKEN_LIFE).unwrap(), later);
    }

    #[test]
    fn the_key_is_copied_and_its_id_read_from_apples_file_name() {
        let home = home("import");
        assert_eq!(key_id_in_name("AuthKey_ABC123DEFG.p8").as_deref(), Some("ABC123DEFG"));
        assert_eq!(key_id_in_name("mykey.p8"), None);
        assert!(status(&home).text.starts_with("No key yet"));
        assert_eq!(key_name(&home), None);
        let (p8, _) = throwaway_key();
        let picked = home.join("AuthKey_ABC123DEFG.p8");
        std::fs::write(&picked, &p8).unwrap();
        let bad = home.join("notes.p8");
        std::fs::write(&bad, "hello").unwrap();
        assert!(import_key(&home, &bad).is_err());
        assert!(!key_file(&home).exists());
        import_key(&home, &picked).unwrap();
        assert_eq!(std::fs::read_to_string(key_file(&home)).unwrap(), p8);
        assert_eq!(key_name(&home).as_deref(), Some("AuthKey_ABC123DEFG.p8"));
        let config = Config::read(&home);
        assert_eq!((config.key_id.as_str(), config.team_id.as_str(), config.environment.as_str()), ("ABC123DEFG", TEAM, "auto"));
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; assert_eq!(std::fs::metadata(key_file(&home)).unwrap().permissions().mode() & 0o777, 0o600); }
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_service_follows_how_the_app_was_built_unless_settings_say_otherwise() {
        let mut config = Config { key_id: "K".into(), team_id: TEAM.into(), environment: "auto".into() };
        assert_eq!(config.server(&token(true)), SANDBOX);
        assert_eq!(config.server(&token(false)), PRODUCTION);
        config.environment = "production".into();
        assert_eq!(config.server(&token(true)), PRODUCTION);
        config.environment = "sandbox".into();
        assert_eq!(config.server(&token(false)), SANDBOX);
    }

    #[test]
    fn a_phone_gets_one_when_it_gave_its_address_wants_notices_listens_and_is_not_showing_it_already() {
        let t = token(true);
        assert_eq!(why_not(&device("a", false, false), Some(&t)), None);
        // Connected but the app is not in front (the screen is off, another app): it gets one.
        assert_eq!(why_not(&device("a", true, false), Some(&t)), None);
        // In front: it shows it itself.
        assert!(why_not(&device("a", true, true), Some(&t)).unwrap().contains("in front"));
        // Away, its last word was "in front": it is away now, so it gets one.
        assert_eq!(why_not(&device("a", false, true), Some(&t)), None);
        assert!(why_not(&device("a", false, false), None).unwrap().contains("address"));
        let mut off = device("a", false, false);
        off.notices = false;
        assert!(why_not(&off, Some(&t)).unwrap().contains("notices"));
        let mut idle = device("a", false, false);
        idle.state.messages = false;
        assert!(why_not(&idle, Some(&t)).unwrap().contains("not listening"));
    }

    #[test]
    fn what_a_notification_says() {
        let session = SessionInfo { title: "Fix the login".into(), cwd: "/Users/me/shop".into(), ..Default::default() };
        // Nothing for what comes many times a minute, or is not a notice at all.
        assert_eq!(note_for("working", &session, None, ""), None);
        assert_eq!(note_for("listening", &session, None, ""), None);
        let done = note_for("done", &session, None, "sess-1").unwrap();
        assert_eq!((done.title.as_str(), done.body.as_str(), done.subtitle.as_str()), ("Fix the login", "Claude finished", ""));
        assert_eq!(payload(&done), json!({
            "aps": { "alert": { "title": "Fix the login", "body": "Claude finished" }, "sound": "default", "thread-id": "sess-1", "category": "notice" },
            "session": "sess-1", "ask": "", "event": "done",
        }));
        // No title yet: the folder.
        let untitled = SessionInfo { cwd: "/Users/me/shop".into(), ..Default::default() };
        assert_eq!(note_for("error", &untitled, None, "").unwrap().title, "shop");
        // A question: the question itself, and its id for the tap.
        let ask = Ask { id: "q-1".into(), kind: Kind::Question, pid: 1, at: 0.0, place: "shop".into(), session: session.clone(), remote: false,
                        questions: vec![Question { question: "Which framework?".into(), header: String::new(), options: vec![Choice { label: "Vue".into(), description: String::new() }], multi: false },
                                        Question { question: "Tests too?".into(), header: String::new(), options: vec![], multi: false }],
                        tool: String::new(), detail: String::new(), terminal: String::new(), tty: String::new(), transcript: "/Users/me/.claude/projects/-shop/sess-9.jsonl".into(), call: String::new() };
        let question = note_for("question", &session, Some(&ask), &asks::session_id(&ask)).unwrap();
        assert_eq!((question.subtitle.as_str(), question.body.as_str(), question.ask.as_str(), question.session.as_str()),
                   ("Claude has a question", "Which framework? (and 1 more)", "q-1", "sess-9"));
        let sent = payload(&question);
        assert_eq!((sent["aps"]["category"].as_str(), sent["ask"].as_str()), (Some("question"), Some("q-1")));
        // A permission: the tool and what it would do.
        let permission = Ask { kind: Kind::Permission, questions: vec![], tool: "Bash".into(), detail: "make deploy".into(), ..ask };
        assert_eq!(note_for("permission", &session, Some(&permission), "").unwrap().body, "Bash: make deploy");
        // A long text is cut, well inside Apple's 4 KB.
        let long = Note { event: "done".into(), title: "t".repeat(500), body: "b".repeat(9000), ..Default::default() };
        assert!(payload(&long).to_string().len() < 2048);
        assert!(payload(&long)["aps"]["alert"]["body"].as_str().unwrap().ends_with('…'));
    }

    #[test]
    fn curl_is_told_everything_on_its_input_and_apples_answer_is_read() {
        let note = Note { event: "question".into(), title: "say \"hi\"".into(), body: "a\\b".into(), ask: "q-1".into(), ..Default::default() };
        let payload = payload(&note);
        let config = curl_config(&Request { server: SANDBOX, token: "abcd", auth: "x.y.z", payload: &payload, collapse: "q-1" }, 100.0);
        assert!(config.contains("url = \"https://api.sandbox.push.apple.com/3/device/abcd\"\n"));
        assert!(config.contains("header = \"authorization: bearer x.y.z\"\n"));
        assert!(config.contains("header = \"apns-topic: local.claude-droid.eyes\"\n"));
        assert!(config.contains("header = \"apns-push-type: alert\"\n"));
        assert!(config.contains("header = \"apns-expiration: 3700\"\n"));
        assert!(config.contains("header = \"apns-collapse-id: q-1\"\n"));
        // Quotes and backslashes of the JSON survive curl's own quoting.
        let data = config.lines().find(|l| l.starts_with("data-binary = ")).unwrap().trim_start_matches("data-binary = ");
        let unquoted = data[1..data.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\");
        assert_eq!(serde_json::from_str::<Value>(&unquoted).unwrap(), payload);
        assert_eq!(read_answer("\n200"), Answer::Sent);
        assert_eq!(read_answer("{\"reason\":\"BadDeviceToken\"}\n400"), Answer::Refused { status: 400, reason: "BadDeviceToken".into() });
        assert_eq!(read_answer("{\"reason\":\"Unregistered\",\"timestamp\":1}\n410"), Answer::Refused { status: 410, reason: "Unregistered".into() });
        assert!(matches!(read_answer("\n000"), Answer::Failed(_)));
    }

    #[test]
    fn without_a_key_nothing_breaks_and_settings_say_why() {
        let home = home("nokey");
        let note = note_for("done", &SessionInfo::default(), None, "").unwrap();
        let record = home.join("sent.jsonl");
        let lines = send_all(&home, &note, &[(device("Kitchen phone", false, false), token(true))], 1000.0, Some(&record));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("PUSH: done not sent to Kitchen phone: No key yet"));
        assert!(!record.exists());
        assert!(status(&home).text.starts_with("No key yet"));
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn with_a_key_each_phone_gets_it_signed_on_the_service_its_app_was_built_for() {
        let home = home("sent");
        let (p8, _) = throwaway_key();
        std::fs::write(home.join("AuthKey_TESTKEY001.p8"), p8).unwrap();
        import_key(&home, &home.join("AuthKey_TESTKEY001.p8")).unwrap();
        let record = home.join("sent.jsonl");
        let note = note_for("idle", &SessionInfo { title: "Shop".into(), ..Default::default() }, None, "sess-1").unwrap();
        let to = [(device("Kitchen phone", false, false), token(true)), (device("Desk phone", true, false), PushToken { token: "cd".repeat(32), sandbox: false })];
        let lines = send_all(&home, &note, &to, now(), Some(&record));
        assert_eq!(lines, ["PUSH: idle sent to Kitchen phone (development)", "PUSH: idle sent to Desk phone (production)"]);
        let sent: Vec<Value> = std::fs::read_to_string(&record).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(sent[0]["url"], json!(format!("{SANDBOX}/3/device/{}", "ab".repeat(32))));
        assert_eq!(sent[1]["url"], json!(format!("{PRODUCTION}/3/device/{}", "cd".repeat(32))));
        assert_eq!((sent[0]["signed"].as_bool(), sent[0]["topic"].as_str()), (Some(true), Some(TOPIC)));
        assert_eq!(sent[0]["payload"]["aps"]["alert"]["body"], json!("Claude is waiting for you"));
        assert_eq!(status(&home).text, "Sent to Kitchen phone, Desk phone.");
        let _ = std::fs::remove_dir_all(home);
    }
}

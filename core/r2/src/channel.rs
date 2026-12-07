//! `r2 channel`: this plugin's Claude Code channel, an MCP server on standard input and
//! output that only relays permission requests. Claude Code (started with the channel)
//! shows its own dialog in the terminal and sends the same request here; it goes to Droid
//! Ears (or Droid Link) as an ask, and an answer there goes back as the channel's verdict.
//! Whichever is answered first counts. See `relay_core::relay`.
//!
//! It also carries messages into the session: what the user sends from Droid Ears' Sessions
//! window is left for this session's channel (`relay_core::sessions`), and handed to Claude
//! Code as a channel message. Nothing is typed.

use crate::switches::{app_runs, home, note_ask, settings};
use relay_core::asks::{self, Ask, Kind, Reply};
use relay_core::relay;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Protocol revisions this server speaks; anything else is answered with the newest of them.
const REVISIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

fn send(out: &Mutex<std::io::Stdout>, message: &Value) {
    let mut out = out.lock().unwrap();
    let _ = writeln!(out, "{message}");
    let _ = out.flush();
}

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// One relayed ask: Claude Code's request id, and since when it waits for the app.
struct Open { request: String, since: Instant }

pub fn run() {
    let dir = home().join("asks");
    let me = std::process::id();
    let claude = relay::claude_above(me, relay::ps_lookup).map(|c| c.0);
    if let Some(claude) = claude { relay::mark_channel(&dir, claude, me) }
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let open: Arc<Mutex<HashMap<String, Open>>> = Arc::new(Mutex::new(HashMap::new()));

    // The answers: looked for ten times a second.
    {
        let (dir, out, open) = (dir.clone(), out.clone(), open.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(100));
            // Messages from the Sessions window, for this session.
            if let Some(claude) = claude {
                for text in relay_core::sessions::take_messages(&dir, claude) {
                    send(&out, &json!({"jsonrpc": "2.0", "method": "notifications/claude/channel",
                                       "params": {"content": text, "meta": {"from": "droid-ears-sessions-window"}}}));
                }
            }
            let mut open = open.lock().unwrap();
            open.retain(|id, item| {
                if let Some(reply) = asks::reply(&dir, id) {
                    asks::forget(&dir, id);
                    let behavior = match reply { Reply::Allow => "allow", Reply::Deny => "deny", _ => "" };
                    if !behavior.is_empty() {
                        send(&out, &json!({"jsonrpc": "2.0", "method": "notifications/claude/channel/permission",
                                           "params": {"request_id": item.request, "behavior": behavior}}));
                    }
                    note_ask("permission", match behavior { "allow" => "allowed in Droid Ears (relayed)",
                                                            "deny" => "denied in Droid Ears (relayed)", _ => "left to the terminal (relayed)" });
                    return false;
                }
                // Taken away: answered in the terminal (a hook saw it), or the app went.
                if !asks::exists(&dir, id) { return false }
                // An app that has not taken it within two seconds will not.
                if !asks::seen(&dir, id) && item.since.elapsed() > Duration::from_secs(2) {
                    asks::forget(&dir, id);
                    note_ask("permission", "Droid Ears did not take the relayed one within two seconds");
                    return false;
                }
                true
            });
        });
    }

    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        let method = message.get("method").and_then(Value::as_str).unwrap_or("");
        let id = message.get("id").cloned();
        let answer = |result: Value| if let Some(id) = &id { send(&out, &json!({"jsonrpc": "2.0", "id": id, "result": result})) };
        match method {
            "initialize" => {
                let asked = message.pointer("/params/protocolVersion").and_then(Value::as_str).unwrap_or("");
                let revision = REVISIONS.iter().find(|r| **r == asked).unwrap_or(&REVISIONS[0]);
                answer(json!({
                    "protocolVersion": revision,
                    "capabilities": {"experimental": {"claude/channel": {}, "claude/channel/permission": {}}, "tools": {}},
                    "serverInfo": {"name": "claude-droid", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": "Droid Ears channel. It shows permission prompts at the user's notch too, and it carries messages the user wrote or dictated in the Sessions window of Droid Ears, their own app on their own computer: such a message arrives as <channel source=\"claude-droid\" ...> and is the user's next message to this session. Answer it in the session as usual; there is no reply tool.",
                }));
            }
            "tools/list" => answer(json!({"tools": []})),
            "ping" => answer(json!({})),
            "notifications/claude/channel/permission_request" => {
                let params = message.get("params").cloned().unwrap_or(Value::Null);
                let text = |key: &str| params.get(key).and_then(Value::as_str).unwrap_or("").to_string();
                let (request, tool) = (text("request_id"), text("tool_name"));
                let Some(claude) = claude else { continue };
                let Some(ask_id) = relay::ask_id(claude, &request) else { continue };
                if settings().get_or("mac_ask", "on") == "off" || !app_runs() { continue }
                // The permission hook runs about the same time: wait a moment for what it knows.
                let mut hint = None;
                for _ in 0..8 {
                    hint = relay::take_hint(&dir, claude, &tool, now());
                    if hint.is_some() { break }
                    std::thread::sleep(Duration::from_millis(50));
                }
                let hint = hint.unwrap_or_default();
                let detail = if hint.detail.is_empty() { relay::detail_from_preview(&tool, &text("input_preview")) } else { hint.detail };
                let ask = Ask { id: ask_id.clone(), kind: Kind::Permission, pid: me, at: now(), place: hint.place,
                                questions: vec![], session: hint.session, remote: false, tool, detail, terminal: String::new(), tty: String::new(), transcript: String::new(), call: String::new() };
                if asks::post(&dir, &ask).is_ok() {
                    open.lock().unwrap().insert(ask_id, Open { request, since: Instant::now() });
                }
            }
            _ => if id.is_some() && !method.is_empty() {
                send(&out, &json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "method not found"}}));
            },
        }
    }
    // Claude Code went: nothing waits for these any more.
    for id in open.lock().unwrap().keys() { asks::forget(&dir, id) }
    if let Some(claude) = claude { relay::unmark_channel(&dir, claude) }
}

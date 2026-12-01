//! Protocol bytes and macro parsing must match what the Swift server (src/r2.swift, 0.8.5)
//! produced. tests/data/droid-vectors.json was written by running its functions.
use droid_core::droid::macros::*;
use droid_core::droid::protocol::*;
use serde_json::{json, Value};

fn vectors() -> Value { serde_json::from_str(include_str!("data/droid-vectors.json")).unwrap() }

#[test]
fn frames_match_swift() {
    let v = vectors();
    let want = |what: &str| -> String {
        v["frames"].as_array().unwrap().iter().find(|f| f["what"] == what)
            .unwrap_or_else(|| panic!("no vector {what}"))["hex"].as_str().unwrap().to_string()
    };
    assert_eq!(hex(&heartbeat()), want("frame 0x0e empty"));
    assert_eq!(hex(&frame(0x0f, &[1, 2, 3], None)), want("frame 0x0f flag default"));
    assert_eq!(hex(&frame(0x05, &[9], Some(0x42))), want("frame 0x05 flag 0x42"));
    for (c, value) in [(0x0e, 100), (0x0e, 0), (0x1f, 0), (0x1f, 11), (0x18, 0), (0x18, 98), (0x0e, 255)] {
        assert_eq!(hex(&audio(c, value)), want(&format!("audio {c} {value}")));
    }
    for speed in [0, 150, 255] { assert_eq!(hex(&center_head(speed)), want(&format!("center {speed}"))) }
    for m in [Motor::Left, Motor::Right, Motor::Head] {
        for spin in [Spin::Forward, Spin::Backward] {
            for (speed, flag) in [(0u8, 0x00u8), (150, 0x00), (255, 0x42)] {
                assert_eq!(hex(&motor(m, spin, speed, flag)), want(&format!("motor {} {} {speed} {flag}", m as u8, spin as u8)));
            }
        }
    }
}

/// The bytes the real droid accepted on 2026-11-28 (tests/data/droid/spike-c-2026-11-28.log).
#[test]
fn frames_match_what_the_real_droid_took() {
    assert_eq!(hex(&HANDSHAKE), "222001");
    assert_eq!(hex(&audio(AUDIO_VOLUME, 20)), "27420f4444000e14");
    assert_eq!(hex(&audio(AUDIO_BANK, 0)), "27420f4444001f00");
    assert_eq!(hex(&audio(AUDIO_PLAY, 1)), "27420f4444001801");
    assert_eq!(hex(&motor(Motor::Head, Spin::Forward, 150, 0)), "290005460296012c0000");
    assert_eq!(hex(&motor(Motor::Head, Spin::Forward, 0, 0)), "290005460200012c0000");
    assert_eq!(hex(&motor(Motor::Head, Spin::Backward, 150, 0)), "290005468296012c0000");
    assert_eq!(hex(&center_head(150)), "27420f4444019600");
    let answer = [0x2f, 0x32, 0x81, 0x45, 0x4b, 0x82, 0x0d, 0x44, 0x01, 0x11, 0x11, 0x01, 0x10, 0x3f, 0x1e, 0x00];
    assert_eq!(personality(&answer), Some((13, 1)));
    assert_eq!(personality(&[0x25, 0xb2, 0x80, 0x45, 0x41, 0x02]), None);
}

fn describe(a: &MacroAction) -> Value {
    match a {
        MacroAction::Move(key, ms, speed) => json!({"kind": "move", "key": key.to_string(), "ms": ms, "speed": speed}),
        MacroAction::Sound(bank, track) => json!({"kind": "sound", "bank": bank, "track": track}),
        MacroAction::Wait(ms) => json!({"kind": "wait", "ms": ms}),
        MacroAction::Center(speed) => json!({"kind": "center", "speed": speed}),
    }
}

/// Swift's sort leaves actions with the same start time in no promised order, so both
/// sides are compared in one fixed order.
fn ordered(mut list: Vec<Value>) -> Vec<Value> {
    list.sort_by(|a, b| a["start"].as_f64().unwrap().total_cmp(&b["start"].as_f64().unwrap())
        .then_with(|| a["action"].to_string().cmp(&b["action"].to_string())));
    list
}
fn floats(v: Value) -> Value {
    // 1000 and 1000.0 are the same number to both sides.
    match v {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.into_iter().map(floats).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, floats(v))).collect()),
        other => other,
    }
}

#[test]
fn macros_match_swift() {
    let v = vectors();
    let cases = v["macros"].as_array().unwrap();
    assert!(cases.len() > 90);
    for case in cases {
        let text = case["in"].as_str().unwrap();
        match parse_steps(text) {
            Ok(actions) => {
                assert!(case["ok"].as_bool().unwrap(), "{text:?} parsed, Swift said: {}", case["error"]);
                let got: Vec<Value> = actions.iter().map(|t| json!({"start": t.start, "end": t.end(), "action": describe(&t.action)})).collect();
                let want = case["actions"].as_array().unwrap().clone();
                assert_eq!(floats(json!(ordered(got))), floats(json!(ordered(want))), "macro {text:?}");
            }
            Err(MacroError(message)) => {
                assert!(!case["ok"].as_bool().unwrap(), "{text:?} failed with {message:?}, Swift parsed it");
                assert_eq!(message, case["error"].as_str().unwrap(), "macro {text:?}");
            }
        }
    }
}

#[test]
fn built_in_macros_match_swift_and_never_use_the_wheels() {
    let v = vectors();
    let swift = v["default_notify"].as_object().unwrap();
    assert_eq!(swift.len(), DEFAULT_NOTIFY_MACROS.len());
    for (event, steps) in DEFAULT_NOTIFY_MACROS {
        assert_eq!(swift[*event].as_str().unwrap(), *steps, "notify-{event}");
    }
    let working: Vec<&str> = v["default_working"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
    assert_eq!(working, DEFAULT_WORKING_MACROS);
    // D5: a reaction must never drive the droid off a table.
    for steps in DEFAULT_NOTIFY_MACROS.iter().map(|(_, s)| *s).chain(DEFAULT_WORKING_MACROS.iter().copied()) {
        for timed in parse_steps(steps).unwrap() {
            assert!(!matches!(timed.action, MacroAction::Move('w' | 's' | 'a' | 'd', ..)), "{steps} drives the wheels");
        }
    }
}

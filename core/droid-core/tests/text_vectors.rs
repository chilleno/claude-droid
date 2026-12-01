//! The Rust helpers must answer exactly what the Swift ones answered before the move.
//! tests/data/text-vectors.json was written by running the Swift functions of version 0.8.4.
use droid_core::cut::quietest_point;
use droid_core::text::{edit_distance, name_length, normalize, starts_with_name, without_name, Replacements};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("data/text-vectors.json")).unwrap()
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
}

#[test]
fn normalize_matches_swift() {
    for case in vectors()["normalize"].as_array().unwrap() {
        assert_eq!(normalize(case["in"].as_str().unwrap()), case["out"].as_str().unwrap(), "input {:?}", case["in"]);
    }
}

#[test]
fn edit_distance_matches_swift() {
    for case in vectors()["edit_distance"].as_array().unwrap() {
        let (a, b) = (case["a"].as_str().unwrap(), case["b"].as_str().unwrap());
        assert_eq!(edit_distance(a, b) as u64, case["out"].as_u64().unwrap(), "{a:?} {b:?}");
    }
}

#[test]
fn name_length_matches_swift() {
    for case in vectors()["name_length"].as_array().unwrap() {
        let got = name_length(&strings(&case["words"]), &strings(&case["names"]), case["known"].as_bool().unwrap());
        assert_eq!(got as u64, case["out"].as_u64().unwrap(), "{case}");
    }
}

#[test]
fn starts_with_name_matches_swift() {
    for case in vectors()["starts_with_name"].as_array().unwrap() {
        let got = starts_with_name(case["in"].as_str().unwrap(), &strings(&case["names"]));
        assert_eq!(got, case["out"].as_bool().unwrap(), "{case}");
    }
}

#[test]
fn without_name_matches_swift() {
    for case in vectors()["without_name"].as_array().unwrap() {
        let got = without_name(case["in"].as_str().unwrap(), &strings(&case["names"]));
        assert_eq!(got, case["out"].as_str().unwrap(), "{case}");
    }
}

#[test]
fn replacements_match_swift() {
    let v = vectors();
    let rules = Replacements::parse(v["replacements_file"].as_str().unwrap());
    assert_eq!(rules.len(), 8);
    for case in v["replacements"].as_array().unwrap() {
        assert_eq!(rules.apply(case["in"].as_str().unwrap()), case["out"].as_str().unwrap(), "input {:?}", case["in"]);
    }
}

/// The same made-up signal the Swift generator used.
fn signal(n: usize, quiet: &[(usize, usize)], seed: u64) -> Vec<f32> {
    let mut state = seed;
    let mut s = vec![0f32; n];
    for value in s.iter_mut() {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *value = (((state >> 33) % 2000) as f32 / 1000.0 - 1.0) * 0.3;
    }
    for &(a, b) in quiet {
        for value in s.iter_mut().take(b.min(n)).skip(a) { *value *= 0.01 }
    }
    s
}

#[test]
fn quietest_point_matches_swift() {
    for case in vectors()["quietest_point"].as_array().unwrap() {
        let quiet: Vec<(usize, usize)> = case["quiet"].as_array().unwrap().iter()
            .map(|p| (p[0].as_u64().unwrap() as usize, p[1].as_u64().unwrap() as usize)).collect();
        let s = signal(case["n"].as_u64().unwrap() as usize, &quiet, case["seed"].as_u64().unwrap());
        let got = quietest_point(&s, case["from"].as_u64().unwrap() as usize, case["to"].as_u64().unwrap() as usize);
        assert_eq!(got as u64, case["out"].as_u64().unwrap(), "{case}");
    }
}

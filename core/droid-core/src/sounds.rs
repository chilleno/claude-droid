//! Which sounds a droid has. The droid reports its personality when it connects (1 or 2 = no
//! chip, the built-in voice; anything else = the chip plugged in), and each personality has
//! its own number of sounds per bank. (Bank meanings and counts: pyDroidDepot's hardware
//! table; personality names: Droid Toolbox.)

use std::collections::BTreeMap;

pub const BANK_NAMES: [&str; 12] = [
    "General use", "Droid Depot", "Resistance", "Unknown", "Droid detector", "Dok-Ondar's",
    "First Order", "Activation", "Motor sound", "Empty", "Blaster", "Thruster",
];

/// Sounds per bank when the personality is unknown or lists none.
pub const DEFAULT_COUNTS: [u8; 12] = [4, 4, 4, 1, 1, 4, 5, 1, 1, 0, 2, 2];

/// Untested slots shown after the known sounds of each bank; they may be silent.
pub const EXTRA: u8 = 2;

/// Name of a personality and its sounds per bank (None: not listed anywhere).
pub fn personality(chip: i32) -> Option<(&'static str, Option<[u8; 12]>)> {
    Some(match chip {
        1 => ("No chip · built-in R-series voice", Some([4, 4, 3, 1, 1, 4, 5, 1, 1, 0, 2, 2])),
        2 => ("No chip · built-in BB-series voice", Some([5, 3, 3, 1, 1, 5, 5, 1, 0, 0, 0, 0])),
        3 => ("Blue chip", Some([5, 5, 5, 1, 1, 5, 3, 1, 1, 0, 2, 2])),
        4 => ("Gray chip", Some([4, 5, 5, 1, 1, 3, 5, 1, 1, 0, 2, 2])),
        5 => ("Red chip", Some([5, 5, 5, 1, 1, 3, 3, 1, 1, 0, 2, 2])),
        6 => ("Orange chip", Some([5, 5, 5, 1, 1, 3, 3, 1, 1, 0, 2, 2])),
        7 => ("Purple chip", Some([4, 4, 5, 1, 1, 4, 5, 1, 1, 0, 2, 2])),
        8 => ("Black chip", Some([3, 6, 5, 1, 1, 5, 3, 1, 1, 0, 2, 2])),
        9 => ("CB-23", Some([5, 5, 5, 1, 1, 5, 5, 1, 1, 0, 2, 2])),
        10 => ("Yellow chip", Some([4, 5, 5, 1, 1, 5, 5, 1, 1, 0, 2, 2])),
        11 => ("C1-series", Some([6, 13, 5, 1, 1, 6, 6, 1, 1, 0, 2, 2])),
        12 => ("D-O", None),
        13 => ("Dark Blue chip", Some([4, 4, 4, 1, 1, 4, 5, 1, 1, 0, 2, 2])),
        14 => ("BD unit", None),
        15 => ("A-LT unit", None),
        16 => ("Drum kit", None),
        _ => return None,
    })
}

pub fn affiliation(id: i32) -> Option<&'static str> {
    Some(match id { 1 => "Scoundrel", 5 => "Resistance", 9 => "First Order", _ => return None })
}

/// "Dark Blue chip · Scoundrel"; empty while the droid has not reported yet.
pub fn personality_label(chip: i32, affiliation_id: i32) -> String {
    if chip < 0 { return String::new() }
    let name = personality(chip).map_or_else(|| format!("Unknown chip (ID {chip})"), |(name, _)| name.to_string());
    match affiliation(affiliation_id) { Some(side) => format!("{name} · {side}"), None => name }
}

/// The key a sound's name is kept under: names belong to a personality.
pub fn name_key(chip: i32, bank: u8, track: u8) -> String { format!("{chip}/{bank}:{track}") }

/// The name the user gave a sound. Names saved before they were kept per personality
/// ("1:3") were all given with the Dark Blue chip in, so they count for personality 13.
pub fn sound_name<'a>(names: &'a BTreeMap<String, String>, chip: i32, bank: u8, track: u8) -> Option<&'a str> {
    names.get(&name_key(chip, bank, track)).map(String::as_str)
        .or_else(|| if chip == 13 { names.get(&format!("{bank}:{track}")).map(String::as_str) } else { None })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub bank: u8,
    pub track: u8,
    /// The user's name for it, else its number ("3"), else "?" for an untested slot.
    pub label: String,
    /// False for the extra slots after the known sounds.
    pub known: bool,
    /// "Droid Depot 4 (bank 1, track 3)"
    pub hint: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bank {
    pub name: &'static str,
    /// "bank 1 · 4 sounds"
    pub meta: String,
    pub sounds: Vec<Sound>,
}

/// Every bank with its buttons, for a personality.
pub fn layout(chip: i32, names: &BTreeMap<String, String>) -> Vec<Bank> {
    let counts = personality(chip).and_then(|(_, counts)| counts).unwrap_or(DEFAULT_COUNTS);
    BANK_NAMES.iter().enumerate().map(|(bank, name)| {
        let (bank, known) = (bank as u8, counts[bank]);
        Bank {
            name,
            meta: format!("bank {bank} · {known} {}", if known == 1 { "sound" } else { "sounds" }),
            sounds: (0..known + EXTRA).map(|track| Sound {
                bank, track,
                label: sound_name(names, chip, bank, track).map(String::from)
                    .unwrap_or_else(|| if track < known { (track + 1).to_string() } else { "?".into() }),
                known: track < known,
                hint: format!("{name} {} (bank {bank}, track {track}){}", track + 1,
                              if track < known { "" } else { " — untested slot, may be silent" }),
            }).collect(),
        }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_personality_has_its_own_sounds() {
        let none = BTreeMap::new();
        let dark_blue = layout(13, &none);
        assert_eq!(dark_blue.len(), 12);
        assert_eq!(dark_blue[1].name, "Droid Depot");
        assert_eq!(dark_blue[1].meta, "bank 1 · 4 sounds");
        assert_eq!(dark_blue[1].sounds.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), vec!["1", "2", "3", "4", "?", "?"]);
        assert_eq!(dark_blue[1].sounds[3].hint, "Droid Depot 4 (bank 1, track 3)");
        assert_eq!(dark_blue[1].sounds[4].hint, "Droid Depot 5 (bank 1, track 4) — untested slot, may be silent");
        assert!(!dark_blue[1].sounds[4].known);
        assert_eq!(dark_blue[3].meta, "bank 3 · 1 sound");
        assert_eq!(dark_blue[9].sounds.len(), 2, "an empty bank still shows its two untested slots");
        assert_eq!(layout(11, &none)[1].sounds.len(), 15, "C1-series: 13 Droid Depot sounds");
        // A personality nobody listed, or one not reported yet, gets the usual counts.
        assert_eq!(layout(12, &none), layout(99, &none));
        assert_eq!(layout(-1, &none)[0].sounds.len(), 6);
    }

    #[test]
    fn names_belong_to_a_personality() {
        let mut names = BTreeMap::new();
        names.insert("13/1:3".to_string(), "happy".to_string());
        names.insert("3/1:3".to_string(), "sad".to_string());
        names.insert("0:0".to_string(), "old style".to_string());
        assert_eq!(layout(13, &names)[1].sounds[3].label, "happy");
        assert_eq!(layout(3, &names)[1].sounds[3].label, "sad");
        assert_eq!(layout(5, &names)[1].sounds[3].label, "4");
        // Names from before they were kept per personality count for the Dark Blue chip only.
        assert_eq!(layout(13, &names)[0].sounds[0].label, "old style");
        assert_eq!(layout(3, &names)[0].sounds[0].label, "1");
    }

    #[test]
    fn personality_in_words() {
        assert_eq!(personality_label(13, 1), "Dark Blue chip · Scoundrel");
        assert_eq!(personality_label(1, 0), "No chip · built-in R-series voice");
        assert_eq!(personality_label(42, 9), "Unknown chip (ID 42) · First Order");
        assert_eq!(personality_label(-1, -1), "");
    }
}

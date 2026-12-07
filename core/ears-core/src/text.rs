//! Words: finding the droid's name at the start of what was said, and the user's own
//! "wrong => right" replacements.

use regex::{Regex, RegexBuilder};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// Lower case, no accents, letters and digits only, single spaces: "Hey, R2!" -> "hey r2".
pub fn normalize(text: &str) -> String {
    let plain: String = text.nfd().filter(|c| !is_combining_mark(*c)).collect();
    let folded = caseless::default_case_fold_str(&plain);
    let kept: String = folded.chars().map(|c| if c.is_alphabetic() || c.is_numeric() { c } else { ' ' }).collect();
    kept.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Number of single-character edits between two words.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let (x, y): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if x.is_empty() { return y.len() }
    if y.is_empty() { return x.len() }
    let mut row: Vec<usize> = (0..=y.len()).collect();
    for i in 1..=x.len() {
        let mut previous = row[0];
        row[0] = i;
        for j in 1..=y.len() {
            let keep = row[j];
            row[j] = (row[j] + 1).min(row[j - 1] + 1).min(previous + usize::from(x[i - 1] != y[j - 1]));
            previous = keep;
        }
    }
    row[y.len()]
}

/// How many leading words of normalized `words` are the droid's name: an alias (one or more
/// words), or one word that is nearly the main name ("claudita", "clauditos"). 0 = no name.
/// `known`: the recording was started by the name, so it is certainly there — the longer
/// transcript just spelled it differently ("Gladito", "Clavito"). Then the match is looser.
pub fn name_length(words: &[String], names: &[String], known: bool) -> usize {
    for count in (1..=words.len().min(4)).rev() {
        if names.contains(&words[..count].join(" ")) { return count }
    }
    let (Some(main), Some(first)) = (names.first(), words.first()) else { return 0 };
    let main_len = main.chars().count();
    let same_start = first.chars().next() == main.chars().next();
    if main_len >= 6 && edit_distance(first, main) <= 2 && same_start { return 1 }
    if known && main_len >= 6 && first.chars().count() >= 5 {
        let distance = edit_distance(first, main);
        if distance <= 2 || (distance <= 3 && same_start) { return 1 }
    }
    0
}

/// True when the name is among the first few words of a transcript.
pub fn starts_with_name(transcript: &str, names: &[String]) -> bool {
    let normalized = normalize(transcript);
    let mut words: Vec<String> = normalized.split(' ').filter(|w| !w.is_empty()).map(String::from).collect();
    for _ in 0..3 {
        // allow "hey", "oye", "ok" before the name
        if name_length(&words, names, false) > 0 { return true }
        if words.is_empty() { return false }
        words.remove(0);
    }
    false
}

/// The transcript without the droid's name (and a greeting before it) at the start.
pub fn without_name(transcript: &str, names: &[String]) -> String {
    let mut words: Vec<String> = transcript.split(' ').filter(|w| !w.is_empty()).map(String::from).collect();
    let mut removed = true;
    let mut first_pass = true;
    while removed && !words.is_empty() {
        removed = false;
        for skip in 0..=2.min(words.len() - 1) {
            let rest: Vec<String> = words[skip..].iter().map(|w| normalize(w)).filter(|w| !w.is_empty()).collect();
            let count = name_length(&rest, names, first_pass);
            if count > 0 {
                // drop the greeting, then as many original words as cover the name
                let (mut dropped, mut covered) = (skip, 0);
                while dropped < words.len() && covered < count {
                    let word = normalize(&words[dropped]);
                    if !word.is_empty() { covered += word.split(' ').count() }
                    dropped += 1;
                }
                words.drain(..dropped);
                removed = true;
                break;
            }
        }
        first_pass = false;
    }
    words.join(" ").trim_matches(|c| " ,.;:!?¡¿-".contains(c)).to_string()
}

/// The rules in a replacements text, in order, as (wrong, right). Lines without exactly one
/// "=>", with nothing before it, or that start with "#" are not rules.
pub fn replacement_pairs(text: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for line in text.split('\n').filter(|l| !l.is_empty()) {
        let parts: Vec<&str> = line.split("=>").collect();
        if parts.len() != 2 { continue }
        let wrong = parts[0].trim_matches(inline_space);
        if wrong.is_empty() || wrong.starts_with('#') { continue }
        pairs.push((wrong.to_string(), parts[1].trim_matches(inline_space).to_string()));
    }
    pairs
}

/// The replacements file for these rules. The "#" lines of the text it replaces stay, at the
/// top. A rule with nothing to look for, or that could not be read back as the same rule
/// (a "=>" or a line break inside it, a "#" in front), is left out.
pub fn replacements_text(old: &str, pairs: &[(String, String)]) -> String {
    let mut lines: Vec<String> = old.split('\n').filter(|l| l.trim_start().starts_with('#')).map(String::from).collect();
    for (wrong, right) in pairs {
        let line = format!("{} => {}", wrong.trim_matches(inline_space), right.trim_matches(inline_space));
        if replacement_pairs(&line).len() == 1 && !line.contains(['\n', '\r', '\u{2028}', '\u{2029}']) { lines.push(line) }
    }
    if lines.is_empty() { String::new() } else { lines.join("\n") + "\n" }
}

/// The user's "wrong => right" lines: whole-word, case-insensitive replacements.
pub struct Replacements {
    rules: Vec<(Regex, String)>,
}

fn inline_space(c: char) -> bool { c.is_whitespace() && c != '\n' && c != '\r' && c != '\u{2028}' && c != '\u{2029}' }
fn word_char(c: char) -> bool { c.is_alphabetic() || c.is_numeric() }

impl Replacements {
    pub fn empty() -> Self { Self { rules: Vec::new() } }

    /// One rule per line; see `replacement_pairs` for which lines count.
    pub fn parse(text: &str) -> Self {
        let mut rules = Vec::new();
        for (wrong, right) in replacement_pairs(text) {
            let Ok(regex) = RegexBuilder::new(&regex::escape(&wrong)).case_insensitive(true).build() else { continue };
            rules.push((regex, right));
        }
        Self { rules }
    }

    pub fn load(path: &str) -> Self {
        std::fs::read_to_string(path).map(|t| Self::parse(&t)).unwrap_or_else(|_| Self::empty())
    }

    pub fn len(&self) -> usize { self.rules.len() }
    pub fn is_empty(&self) -> bool { self.rules.is_empty() }

    pub fn apply(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (regex, right) in &self.rules {
            out = replace_whole_words(&out, regex, right);
        }
        out
    }
}

/// Replace every match that has no letter or digit right before or after it.
fn replace_whole_words(text: &str, regex: &Regex, right: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0; // text before this is already in `out`
    let mut from = 0; // where the next search starts
    while from <= text.len() {
        let Some(found) = regex.find_at(text, from) else { break };
        let before = text[..found.start()].chars().next_back();
        let after = text[found.end()..].chars().next();
        if found.end() > found.start() && !before.is_some_and(word_char) && !after.is_some_and(word_char) {
            out.push_str(&text[copied..found.start()]);
            out.push_str(right);
            copied = found.end();
            from = found.end();
        } else {
            // not a whole word: look again one character further on
            from = found.start() + text[found.start()..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out.push_str(&text[copied..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_rules_as_pairs_and_back() {
        let text = "# my words\nclod => Claude\n  no arrow here\n=> nothing before\na => b => c\nr two =>  R2  \n#x => y\ngone =>\n";
        let pairs = replacement_pairs(text);
        assert_eq!(pairs, vec![("clod".into(), "Claude".into()), ("r two".into(), "R2".into()), ("gone".into(), "".into())]);
        // Saving keeps the comments and writes the rules in one form.
        let saved = replacements_text(text, &pairs);
        assert_eq!(saved, "# my words\n#x => y\nclod => Claude\nr two => R2\ngone => \n");
        assert_eq!(replacement_pairs(&saved), pairs);
        assert_eq!(Replacements::parse(&saved).len(), 3);
    }

    #[test]
    fn a_rule_that_would_not_read_back_is_left_out() {
        let pairs = vec![
            ("".to_string(), "x".to_string()), ("  ".to_string(), "x".to_string()), ("#a".to_string(), "b".to_string()),
            ("a => b".to_string(), "c".to_string()), ("a".to_string(), "b => c".to_string()), ("a\nb".to_string(), "c".to_string()),
            ("ok".to_string(), "fine".to_string()),
        ];
        assert_eq!(replacements_text("", &pairs), "ok => fine\n");
        assert_eq!(replacements_text("# kept\nold => rule\n", &[]), "# kept\n");
        assert_eq!(replacements_text("old => rule\n", &[]), "");
    }

}

//! Everything that was ever transcribed, newest last, in a file with one JSON object per
//! line: `{"t": seconds since 1970, "text": "..."}`.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    /// When, in seconds since 1970.
    #[serde(rename = "t")]
    pub time: f64,
    pub text: String,
}

pub struct History {
    file: Option<PathBuf>,
    items: Vec<Heard>,
    /// How many are kept: the oldest go once there are more. 0 keeps everything.
    most: usize,
}

/// How many transcriptions to keep, from the setting `history_keep`: a number, or nothing,
/// "0" or "all" for everything.
pub fn keep_of(text: &str) -> usize { text.trim().parse().unwrap_or(0) }

impl History {
    /// Read the file; lines that are not a transcription are skipped. `None` keeps the
    /// history in memory only.
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut items = Vec::new();
        if let Some(text) = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
            for line in text.split('\n').filter(|l| !l.is_empty()) {
                if let Ok(entry) = serde_json::from_str::<Heard>(line) { items.push(entry) }
            }
        }
        Self { file: path, items, most: 0 }
    }

    pub fn items(&self) -> &[Heard] { &self.items }

    /// Remember one transcription and add its line to the file.
    pub fn add(&mut self, text: &str, time: f64) {
        let entry = Heard { time, text: text.to_string() };
        if let Some(path) = &self.file {
            if let (Ok(line), Ok(mut file)) = (
                serde_json::to_string(&entry),
                std::fs::OpenOptions::new().create(true).append(true).open(path),
            ) {
                let _ = file.write_all((line + "\n").as_bytes());
            }
        }
        self.items.push(entry);
        self.trim();
    }

    /// Keep at most `most` transcriptions (0: all), the newest; the oldest go now and
    /// whenever one more is added. Answers whether any went.
    pub fn keep(&mut self, most: usize) -> bool {
        self.most = most;
        self.trim()
    }

    /// The oldest go until no more than `most` are left. In the file their lines go and
    /// every other line stays; written beside it and moved over it, never half-written.
    fn trim(&mut self) -> bool {
        if self.most == 0 || self.items.len() <= self.most { return false }
        let extra = self.items.len() - self.most;
        if let Some(path) = &self.file {
            let Ok(old) = std::fs::read_to_string(path) else { return false };
            let mut gone = 0;
            let kept: Vec<&str> = old.split('\n').filter(|l| !l.is_empty()).filter(|line| {
                if gone < extra && serde_json::from_str::<Heard>(line).is_ok() { gone += 1; return false }
                true
            }).collect();
            let mut new = kept.join("\n");
            if !new.is_empty() { new.push('\n') }
            let beside = path.with_extension("jsonl.new");
            if std::fs::write(&beside, new).and_then(|_| std::fs::rename(&beside, path)).is_err() {
                let _ = std::fs::remove_file(&beside);
                return false;
            }
        }
        self.items.drain(..extra);
        true
    }

    /// Forget one transcription: the newest one with this time and text. In the file only
    /// its line goes; every other line stays as it is, also lines this program cannot read
    /// and lines another program added meanwhile. False when there is no such entry, or
    /// the file could not be written (then nothing is forgotten).
    pub fn remove(&mut self, time: f64, text: &str) -> bool {
        let Some(place) = self.items.iter().rposition(|h| h.time == time && h.text == text) else { return false };
        if let Some(path) = &self.file {
            let Ok(old) = std::fs::read_to_string(path) else { return false };
            let mut lines: Vec<&str> = old.split('\n').filter(|l| !l.is_empty()).collect();
            let hit = lines.iter().rposition(|line| {
                serde_json::from_str::<Heard>(line).is_ok_and(|h| h.time == time && h.text == text)
            });
            if let Some(hit) = hit {
                lines.remove(hit);
                let mut new = lines.join("\n");
                if !new.is_empty() { new.push('\n') }
                // Written beside the file and moved over it: never a half-written history.
                let beside = path.with_extension("jsonl.new");
                if std::fs::write(&beside, new).and_then(|_| std::fs::rename(&beside, path)).is_err() {
                    let _ = std::fs::remove_file(&beside);
                    return false;
                }
            }
        }
        self.items.remove(place);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("droid-core-history-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("voice-history.jsonl")
    }

    #[test]
    fn reads_the_lines_the_swift_app_wrote() {
        let path = scratch("read");
        // Key order and number form as Foundation writes them, plus a broken line.
        std::fs::write(&path, concat!(
            "{\"text\":\"hola, ¿qué tal?\",\"t\":1795452215.769123}\n",
            "not json\n",
            "{\"t\":1795452300,\"text\":\"say \\\"hi\\\"\\nnew line\"}\n",
            "{\"t\":\"wrong type\",\"text\":\"skipped\"}\n",
        )).unwrap();
        let h = History::open(Some(path));
        assert_eq!(h.items().len(), 2);
        assert_eq!(h.items()[0], Heard { time: 1795452215.769123, text: "hola, ¿qué tal?".into() });
        assert_eq!(h.items()[1].text, "say \"hi\"\nnew line");
    }

    #[test]
    fn add_appends_one_line_and_survives_reopening() {
        let path = scratch("add");
        let mut h = History::open(Some(path.clone()));
        h.add("first", 100.5);
        h.add("segundo: ñ", 200.0);
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 2);
        let again = History::open(Some(path));
        assert_eq!(again.items(), h.items());
        assert_eq!(again.items()[1].text, "segundo: ñ");
    }

    #[test]
    fn only_the_newest_are_kept_when_a_most_is_set() {
        let path = scratch("keep");
        let mut h = History::open(Some(path.clone()));
        for i in 0..5 { h.add(&format!("t{i}"), i as f64) }
        assert!(h.keep(3), "two went at once");
        assert_eq!(h.items().iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["t2", "t3", "t4"]);
        h.add("t5", 5.0);
        assert_eq!(h.items().iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["t3", "t4", "t5"], "the 4th pushes the oldest out");
        let again = History::open(Some(path.clone()));
        assert_eq!(again.items(), h.items(), "the file says the same");
        // 0 keeps everything; a line it cannot read is not counted and not lost.
        std::fs::write(&path, format!("{}not json\n", std::fs::read_to_string(&path).unwrap())).unwrap();
        let mut h = History::open(Some(path.clone()));
        assert!(!h.keep(0));
        h.add("t6", 6.0);
        assert_eq!(h.items().len(), 4);
        assert!(h.keep(1));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json\n{\"t\":6.0,\"text\":\"t6\"}\n");
        assert_eq!(keep_of("20"), 20);
        assert_eq!(keep_of("all"), 0);
        assert_eq!(keep_of(""), 0);
    }

    #[test]
    fn remove_takes_one_line_and_leaves_the_rest_alone() {
        let path = scratch("remove");
        std::fs::write(&path, concat!(
            "{\"t\":1,\"text\":\"same\"}\n",
            "not json\n",
            "{\"text\":\"keep, ñ\",\"t\":2.5}\n",
            "{\"t\":1,\"text\":\"same\"}\n",
        )).unwrap();
        let mut h = History::open(Some(path.clone()));
        // A line another program added after this one read the file.
        std::fs::OpenOptions::new().append(true).open(&path).unwrap()
            .write_all(b"{\"t\":9,\"text\":\"added elsewhere\"}\n").unwrap();
        assert!(h.remove(1.0, "same"));
        // The newer of the two equal entries went; the rest is byte for byte as it was.
        assert_eq!(std::fs::read_to_string(&path).unwrap(), concat!(
            "{\"t\":1,\"text\":\"same\"}\n",
            "not json\n",
            "{\"text\":\"keep, ñ\",\"t\":2.5}\n",
            "{\"t\":9,\"text\":\"added elsewhere\"}\n",
        ));
        assert_eq!(h.items().len(), 2);
        assert_eq!(h.items()[1].text, "keep, ñ");
        assert!(!h.remove(1.0, "other text"));
        assert!(!h.remove(7.0, "same"));
        assert!(h.remove(1.0, "same") && h.remove(2.5, "keep, ñ"));
        assert!(h.items().is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json\n{\"t\":9,\"text\":\"added elsewhere\"}\n");
        assert!(!path.with_extension("jsonl.new").exists());
    }

    #[test]
    fn remove_fails_and_forgets_nothing_when_the_file_is_gone() {
        let path = scratch("remove-gone");
        let mut h = History::open(Some(path.clone()));
        h.add("x", 1.0);
        std::fs::remove_file(&path).unwrap();
        assert!(!h.remove(1.0, "x"));
        assert_eq!(h.items().len(), 1);
    }

    #[test]
    fn without_a_file_it_only_remembers() {
        let mut h = History::open(None);
        h.add("x", 1.0);
        assert_eq!(h.items().len(), 1);
        assert!(h.remove(1.0, "x"));
        assert!(h.items().is_empty());
    }
}

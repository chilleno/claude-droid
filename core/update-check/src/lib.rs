//! The update check: is there a newer Droid Ears to download?
//!
//! The app asks one small text file — the feed — at an address that is a setting. The feed is
//! `key=value` lines, like the settings file:
//!
//! ```text
//! version=0.9.5
//! url=https://example.org/Droid-Ears-0.9.5.dmg
//! notes=One line on what is new.
//! ```
//!
//! Nothing is downloaded or installed here: a newer version is only pointed at. The shell
//! fetches the feed and shows the answer; what it means is decided here.

/// How long between two automatic checks.
pub const INTERVAL: f64 = 24.0 * 3600.0;
/// A feed longer than this is not read.
pub const MAX_FEED: usize = 16 * 1024;

/// A version on offer.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub version: String,
    /// Where to download it. Always `https://`.
    pub url: String,
    /// One line on what is new; may be empty.
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// The feed offers nothing newer than what runs.
    Current,
    Newer(Offer),
    /// The feed is not a feed: no version, or no usable download address.
    Unreadable,
}

/// The numbers of a version: "0.9.4" → [0, 9, 4]. None when it is not numbers and dots.
fn numbers(version: &str) -> Option<Vec<u64>> {
    let version = version.trim();
    if version.is_empty() || version.len() > 40 { return None }
    version.split('.').map(|part| {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) { return None }
        part.parse().ok()
    }).collect()
}

/// True when `offered` is a later version than `current`. "1.0" and "1.0.0" are the same.
pub fn newer(current: &str, offered: &str) -> bool {
    let (Some(mut a), Some(mut b)) = (numbers(current), numbers(offered)) else { return false };
    let length = a.len().max(b.len());
    a.resize(length, 0);
    b.resize(length, 0);
    b > a
}

/// The address the feed is fetched from: the setting, else the one built into the app.
/// Only `https://` is asked over the network; `file://` serves a feed on this Mac.
/// Empty: there is nowhere to ask.
pub fn feed_address(setting: Option<&str>, built_in: &str) -> String {
    let wanted = setting.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(built_in.trim());
    let fine = (wanted.starts_with("https://") || wanted.starts_with("file:///"))
        && !wanted.chars().any(|c| c.is_whitespace() || c.is_control());
    if fine { wanted.to_string() } else { String::new() }
}

/// Read a feed.
pub fn read_feed(text: &str) -> Option<Offer> {
    if text.len() > MAX_FEED { return None }
    let (mut version, mut url, mut notes) = (String::new(), String::new(), String::new());
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        match key.trim() {
            "version" => version = value.to_string(),
            "url" => url = value.to_string(),
            "notes" => notes = value.chars().filter(|c| !c.is_control()).take(300).collect(),
            _ => {}
        }
    }
    numbers(&version)?;
    // The address is opened in the browser: nothing but a plain https one will do.
    if !url.starts_with("https://") || url.len() > 2000 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    Some(Offer { version, url, notes })
}

/// What a fetched feed means for the version that runs.
pub fn judge(current: &str, feed: &str) -> Verdict {
    match read_feed(feed) {
        None => Verdict::Unreadable,
        Some(offer) if newer(current, &offer.version) => Verdict::Newer(offer),
        Some(_) => Verdict::Current,
    }
}

/// Is it time for an automatic check? `automatic` is the `updates` setting (anything but
/// "off" is on), `last` the `update_last` setting: when the last check was, seconds since 1970.
pub fn due(automatic: Option<&str>, feed: &str, last: Option<&str>, now: f64) -> bool {
    if automatic.map(str::trim) == Some("off") || feed.is_empty() { return false }
    match last.and_then(|l| l.trim().parse::<f64>().ok()) {
        // A time in the future (a clock that was wrong) does not hold the check back for ever.
        Some(last) if last <= now => now - last >= INTERVAL,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert!(newer("0.9.4", "0.9.5"));
        assert!(newer("0.9.4", "0.10.0"));
        assert!(newer("0.9.9", "0.9.10"));
        assert!(newer("0.9.4", "1"));
        assert!(!newer("0.9.4", "0.9.4"));
        assert!(!newer("0.9.4", "0.9.3"));
        assert!(!newer("1.0", "1.0.0"));
        assert!(!newer("1.0.0", "1.0"));
    }

    #[test]
    fn a_version_that_is_not_numbers_is_never_newer() {
        for odd in ["", "latest", "1.0-beta", "1..2", ".1", "1.", "v2", "9 9", "-1"] {
            assert!(!newer("0.9.4", odd), "{odd}");
            assert!(!newer(odd, "9.9.9"), "{odd}");
        }
    }

    #[test]
    fn a_feed_is_read() {
        let offer = read_feed("version=0.9.5\nurl=https://example.org/a.dmg?x=1\nnotes=Launch at login.\nfuture=kept\n").unwrap();
        assert_eq!(offer, Offer { version: "0.9.5".into(), url: "https://example.org/a.dmg?x=1".into(), notes: "Launch at login.".into() });
        assert_eq!(read_feed(" version = 1.2 \r\n url = https://e.org/x \r\n").unwrap().version, "1.2");
        assert_eq!(read_feed("version=1.2\nurl=https://e.org/x").unwrap().notes, "");
    }

    #[test]
    fn a_feed_without_a_version_or_a_plain_https_address_is_not_a_feed() {
        for bad in [
            "", "<html>not found</html>", "version=1.2\n", "url=https://e.org/x\n",
            "version=1.2\nurl=http://e.org/x\n", "version=1.2\nurl=file:///tmp/x\n",
            "version=1.2\nurl=javascript:alert(1)\n", "version=1.2\nurl=https://e.org/a b\n",
            "version=new\nurl=https://e.org/x\n",
        ] {
            assert_eq!(read_feed(bad), None, "{bad}");
            assert_eq!(judge("0.9.4", bad), Verdict::Unreadable);
        }
        let long = format!("version=1.2\nurl=https://e.org/x\nnotes={}\n", "a".repeat(MAX_FEED));
        assert_eq!(read_feed(&long), None);
    }

    #[test]
    fn the_verdict() {
        let feed = |v: &str| format!("version={v}\nurl=https://e.org/x\n");
        assert!(matches!(judge("0.9.4", &feed("0.9.5")), Verdict::Newer(o) if o.version == "0.9.5"));
        assert_eq!(judge("0.9.4", &feed("0.9.4")), Verdict::Current);
        assert_eq!(judge("0.9.4", &feed("0.9.3")), Verdict::Current);
    }

    #[test]
    fn where_to_ask() {
        assert_eq!(feed_address(None, ""), "");
        assert_eq!(feed_address(None, "https://e.org/latest.txt"), "https://e.org/latest.txt");
        assert_eq!(feed_address(Some(""), "https://e.org/latest.txt"), "https://e.org/latest.txt");
        assert_eq!(feed_address(Some("https://mine.org/f"), "https://e.org/latest.txt"), "https://mine.org/f");
        assert_eq!(feed_address(Some("file:///tmp/feed.txt"), ""), "file:///tmp/feed.txt");
        // A setting that is no address does not fall back to something else behind the user's back.
        assert_eq!(feed_address(Some("http://mine.org/f"), "https://e.org/latest.txt"), "");
        assert_eq!(feed_address(Some("none"), "https://e.org/latest.txt"), "");
        assert_eq!(feed_address(Some("https://e.org/a b"), ""), "");
    }

    #[test]
    fn when_a_check_is_due() {
        let feed = "https://e.org/latest.txt";
        assert!(due(None, feed, None, 1000.0));
        assert!(due(Some("on"), feed, None, 1000.0));
        assert!(!due(Some("off"), feed, None, 1000.0));
        assert!(!due(None, "", None, 1000.0));
        let day = INTERVAL;
        assert!(!due(None, feed, Some("1000"), 1000.0 + day - 1.0));
        assert!(due(None, feed, Some("1000"), 1000.0 + day));
        assert!(due(None, feed, Some("nonsense"), 1000.0));
        assert!(due(None, feed, Some("999999"), 1000.0), "a last check in the future");
    }
}

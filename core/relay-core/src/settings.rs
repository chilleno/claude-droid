//! The settings file, `~/.claude-droid/config`: one `key=value` per line. `droidctl` (Bash)
//! reads and writes the same file, so the format stays exactly this simple.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// A setting that is on or off.
pub struct Switch {
    pub key: &'static str,
    pub default_on: bool,
    /// What it does, in a few words.
    pub about: &'static str,
}

/// Every on / off setting of the droid's side and the update check. `droidctl config` and the
/// app's Settings window both go by this list, so neither knows a switch the other does not.
pub const SWITCHES: &[Switch] = &[
    // Off until the user says so: with it off nothing of the droid starts or is asked for.
    Switch { key: "droid", default_on: false, about: "this Mac has a Droid Depot droid: its server may start, and the droid reacts to Claude" },
    Switch { key: "notifications", default_on: true, about: "droid reacts when Claude finishes or needs you" },
    Switch { key: "autostart", default_on: true, about: "server starts when a Claude session starts" },
    Switch { key: "yesno", default_on: true, about: "a reply that starts with yes / no runs notify-yes / notify-no" },
    Switch { key: "working", default_on: true, about: "droid looks around and beeps while Claude is working" },
    Switch { key: "mac_sounds", default_on: true, about: "with no droid connected, this Mac plays a sound for the reactions chosen in Settings" },
    Switch { key: "mac_notch", default_on: true, about: "a small droid looks out of the top of the screen for the reactions chosen in Settings" },
    Switch { key: "mac_ask", default_on: true, about: "Claude's questions and permissions can be answered at the top of the screen while another app is in front" },
    Switch { key: "remote_receive", default_on: false, about: "this Mac takes questions and notices from paired computers on the network" },
    Switch { key: "voice_banner", default_on: true, about: "Claude's answer to a spoken instruction as a Mac notification" },
    Switch { key: "voice_speak", default_on: false, about: "the Mac reads Claude's answer aloud" },
    // Off until the user says so: with it on, installing or starting the app opens a tab.
    Switch { key: "home_session", default_on: false, about: "Droid Ears keeps one home Claude session running in its own terminal; what is said after the wake word goes to it" },
    Switch { key: "home_resume", default_on: true, about: "the home session keeps its conversation across restarts of Droid Ears (resumed, not started anew)" },
    Switch { key: "reminders_sound", default_on: true, about: "a reminder or an alarm of the home session's rings with a sound on this Mac" },
    // Off until the user says so: the home session's chat stays light.
    Switch { key: "reminders_tell_home", default_on: false, about: "the home session is told when one of its reminders rang" },
    Switch { key: "updates", default_on: true, about: "Droid Ears looks once a day for a newer version" },
];

/// The folder everything is kept in: `$DROID_HOME` when it is set, else `~/.claude-droid`.
/// Before the project was renamed it was `~/.droid-depot`: a folder by that name is moved to
/// the new one the first time anything asks, and a link is left in its place, so that a
/// session or a program still using the old path keeps working. When the move cannot be
/// made, the old folder is used as it is.
pub fn data_home(home: &std::path::Path, chosen: Option<&str>) -> std::path::PathBuf {
    if let Some(chosen) = chosen.filter(|c| !c.is_empty()) { return std::path::PathBuf::from(chosen) }
    let new = home.join(".claude-droid");
    let old = home.join(".droid-depot");
    let old_is_folder = std::fs::symlink_metadata(&old).is_ok_and(|m| m.is_dir());
    if old_is_folder && !new.exists() {
        if std::fs::rename(&old, &new).is_err() { return old }
        #[cfg(unix)]
        let _ = std::os::unix::fs::symlink(&new, &old);
    }
    new
}

pub struct Settings {
    path: PathBuf,
}

impl Settings {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self { path: path.as_ref().to_path_buf() }
    }

    pub fn path(&self) -> &Path { &self.path }

    fn lines(&self) -> Vec<String> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_default();
        text.split('\n').filter(|l| !l.is_empty()).map(String::from).collect()
    }

    /// Every setting in the file. A key that appears twice keeps its last value. The value
    /// is everything after the first `=`.
    pub fn all(&self) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        for line in self.lines() {
            if let Some((key, value)) = line.split_once('=') {
                map.insert(key.to_string(), value.to_string());
            }
        }
        map
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.all().remove(key)
    }

    /// The value, or `default` when the key is missing or empty.
    pub fn get_or(&self, key: &str, default: &str) -> String {
        self.get(key).filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string())
    }

    /// Set one key: its old line goes, the new one is added at the end, every other line —
    /// known or not — stays as it is. Written to a temporary file first, then moved in place.
    pub fn set(&self, key: &str, value: &str) -> std::io::Result<()> {
        let prefix = format!("{key}=");
        let mut lines: Vec<String> = self.lines().into_iter().filter(|l| !l.starts_with(&prefix)).collect();
        lines.push(format!("{key}={value}"));
        if let Some(dir) = self.path.parent() { std::fs::create_dir_all(dir)? }
        let temporary = self.path.with_extension(format!("tmp{}", std::process::id()));
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all((lines.join("\n") + "\n").as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temporary, &self.path)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_old_data_folder_is_moved_once_and_linked() {
        let home = std::env::temp_dir().join(format!("droid-core-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".droid-depot")).unwrap();
        std::fs::write(home.join(".droid-depot/config"), "ears_key=f19\n").unwrap();
        // Chosen by the environment: nothing is moved.
        assert_eq!(data_home(&home, Some("/elsewhere")), std::path::PathBuf::from("/elsewhere"));
        assert!(home.join(".droid-depot").is_dir() && !home.join(".claude-droid").exists());
        // The first look moves it and leaves a link; the settings are where they were.
        let new = data_home(&home, None);
        assert_eq!(new, home.join(".claude-droid"));
        assert_eq!(std::fs::read_to_string(new.join("config")).unwrap(), "ears_key=f19\n");
        assert!(std::fs::symlink_metadata(home.join(".droid-depot")).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(home.join(".droid-depot/config")).unwrap(), "ears_key=f19\n", "the old path still leads there");
        // Later looks change nothing.
        assert_eq!(data_home(&home, None), home.join(".claude-droid"));
        assert_eq!(data_home(&home, Some("")), home.join(".claude-droid"));
        // Neither folder there yet: the new name.
        let fresh = home.join("fresh");
        std::fs::create_dir_all(&fresh).unwrap();
        assert_eq!(data_home(&fresh, None), fresh.join(".claude-droid"));
        let _ = std::fs::remove_dir_all(&home);
    }

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("droid-core-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("config")
    }

    #[test]
    fn reads_what_droidctl_writes() {
        let path = scratch("read");
        std::fs::write(&path, "notifications=on\nears_names=claudito,clato\nears_pause=3.5\nurl=a=b=c\nempty=\n").unwrap();
        let s = Settings::new(&path);
        assert_eq!(s.get("ears_names").as_deref(), Some("claudito,clato"));
        assert_eq!(s.get("url").as_deref(), Some("a=b=c"));
        assert_eq!(s.get("missing"), None);
        assert_eq!(s.get_or("missing", "x"), "x");
        assert_eq!(s.get_or("empty", "x"), "x");
        assert_eq!(s.get_or("ears_pause", "2.5"), "3.5");
    }

    #[test]
    fn setting_one_key_leaves_every_other_line_alone() {
        let path = scratch("set");
        std::fs::write(&path, "a=1\nsomething unknown\nears_key=right_option\nfuture_key=kept\n").unwrap();
        let s = Settings::new(&path);
        s.set("ears_key", "right_command").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a=1\nsomething unknown\nfuture_key=kept\nears_key=right_command\n");
        s.set("new", "v").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a=1\nsomething unknown\nfuture_key=kept\nears_key=right_command\nnew=v\n");
    }

    #[test]
    fn a_key_that_is_a_prefix_of_another_is_not_confused() {
        let path = scratch("prefix");
        std::fs::write(&path, "ears_mode=own\nears_model=parakeet-v3\n").unwrap();
        let s = Settings::new(&path);
        s.set("ears_mode", "session").unwrap();
        assert_eq!(s.get("ears_model").as_deref(), Some("parakeet-v3"));
        assert_eq!(s.get("ears_mode").as_deref(), Some("session"));
    }

    #[test]
    fn a_missing_file_is_empty_and_is_created_on_first_set() {
        let path = scratch("missing").with_file_name("sub").join("config");
        let s = Settings::new(&path);
        assert!(s.all().is_empty());
        s.set("setup_done", "1").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "setup_done=1\n");
    }

    #[test]
    fn a_repeated_key_keeps_its_last_value_and_set_removes_the_repeats() {
        let path = scratch("repeat");
        std::fs::write(&path, "k=1\nk=2\n").unwrap();
        let s = Settings::new(&path);
        assert_eq!(s.get("k").as_deref(), Some("2"));
        s.set("k", "3").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "k=3\n");
    }
}

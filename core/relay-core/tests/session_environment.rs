//! A program started from inside a Claude Code session takes that session's names out of its
//! own environment, and what it starts then has none of them. A test program of its own: the
//! environment is changed, which no other test may be reading at the same time.

use relay_core::starting::{from_a_session, scrub_own_environment};

#[test]
fn what_a_scrubbed_program_starts_has_no_session_names() {
    let dirty = [("CLAUDECODE", "1"), ("CLAUDE_CODE_CHILD_SESSION", "1"), ("CLAUDE_CODE_SESSION_ID", "abc"),
                 ("CLAUDE_CONFIG_DIR", "/Users/you/.claude-personal"), ("GIT_EDITOR", "true"), ("TERM_PROGRAM", "iTerm.app"),
                 ("ITERM_SESSION_ID", "w0t0p0"), ("DROID_HOME", "/Users/you/.claude-droid")];
    for (k, v) in dirty { std::env::set_var(k, v); }
    let removed = scrub_own_environment();
    for name in ["CLAUDECODE", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CONFIG_DIR", "GIT_EDITOR", "TERM_PROGRAM", "ITERM_SESSION_ID"] {
        assert!(removed.iter().any(|r| r == name), "{name} is said to be removed: {removed:?}");
        assert!(std::env::var_os(name).is_none(), "{name} is gone");
    }
    assert!(removed.iter().all(|name| from_a_session(name)), "only a session's names: {removed:?}");
    assert_eq!(std::env::var("DROID_HOME").as_deref(), Ok("/Users/you/.claude-droid"), "the rest stays");
    // What it starts: an app osascript starts would get the same.
    let out = std::process::Command::new("/usr/bin/env").output().unwrap();
    let names: Vec<String> = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split('=').next()).map(String::from).collect();
    assert!(!names.iter().any(|n| from_a_session(n)), "a child has none of them: {names:?}");
    assert!(names.iter().any(|n| n == "DROID_HOME") && names.iter().any(|n| n == "PATH"));
    assert!(scrub_own_environment().is_empty(), "a second time, nothing is left to take out");
}

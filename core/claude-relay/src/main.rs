//! `claude-relay`: the command Claude Code's hooks run.
//!
//! Claude Code cannot talk to an app; it can run a command when something happens. This is
//! that command, and that is all it is: it hands a question, a permission or a notice to
//! the app on this computer (Droid Link, or Droid Ears), brings the answer back, serves the
//! plugin's channel, and pairs this computer with the Mac that answers.
//!
//! There is no droid in this program: no Bluetooth, no server, nothing that drives one.
//! `cargo tree -p claude-relay` names neither `droid-core` nor `btleplug`.
//!
//!   claude-relay hook EVENT          a hook of Claude Code's (its JSON on standard input)
//!   claude-relay ask question|permission
//!   claude-relay channel             the plugin's channel (an MCP server)
//!   claude-relay remote pair HOST[:PORT] CODE | list | use NAME | forget NAME | whoami | forward
//!   claude-relay sessions [ID]       this Mac's sessions and the paired computers'
//!   claude-relay say ID TEXT         send one of them a message
//!   claude-relay status [--all] [--json]   every session's state, request, last report; Home's tasks and next reminder
//!   claude-relay projects [WORDS]    the trusted project folders a session may be started in
//!   claude-relay start PROJECT [--name TITLE] [TEXT]   a new session there (Droid Ears opens it)
//!   claude-relay remind WHEN TEXT [--alarm] [--repeat daily|weekdays|weekly]   a reminder of the home session's (Droid Ears rings it)
//!   claude-relay reminders | forget ID | snooze ID [10m]
//!   claude-relay config [KEY on|off]
//!   claude-relay version

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("version") {
        println!("claude-relay {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // No droid is handed in: this program has none.
    if relay_cli::run(&args, None) { return }
    println!("usage: claude-relay hook EVENT | ask question|permission | channel | remote … | sessions [ID] | say ID TEXT | status [--all] [--json] | projects [WORDS] | start PROJECT [--name TITLE] [TEXT] | remind WHEN TEXT [--alarm] [--repeat daily|weekdays|weekly] | reminders | forget ID | snooze ID [10m] | config [KEY on|off] | version");
    std::process::exit(64);
}

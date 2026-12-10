//! `claude-phones`: the command behind `phonectl`, on the Mac that runs Droid Ears.
//!
//! The phones are paired with that Mac and Droid Ears holds their connections; this program
//! only leaves what Claude asks for (show, say, look, place, follow) where the app takes it
//! up. It ships in the relay's plugin inside Droid Ears, never in Droid Link: computers that
//! only hand their questions on have no phones.
//!
//!   claude-phones device list | show | say | look | place | follow …
//!   claude-phones remote receive [PORT]   a receiver without the app, for the checks
//!   claude-phones version

mod device;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let argument = |index: usize| args.get(index).map(String::as_str).unwrap_or("");
    match argument(0) {
        "version" => println!("claude-phones {}", env!("CARGO_PKG_VERSION")),
        "device" => device::device(&args[1..]),
        "remote" if argument(1) == "receive" => device::receive(args.get(2).and_then(|p| p.parse().ok()).unwrap_or(pair_net::PORT)),
        _ => {
            println!("usage: claude-phones device list|show|say|look|place|follow … | remote receive [PORT] | version");
            std::process::exit(64);
        }
    }
}

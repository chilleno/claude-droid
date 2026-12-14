//! `claude-relay device …` (phonectl) and a receiver without the app: what belongs to the Mac that answers
//! (Droid Ears), not to every computer that runs Claude.

use relay_cli::{home, settings};

/// `claude-relay device …`: the devices paired with this Mac, and what Claude does with one: show
/// text on it, have it speak, take a photo with it. WHICH is a device's name, its place
/// ("kitchen", "droid") or its fingerprint; "-" or nothing means the only one that is there.
/// Droid Ears holds the connections: what is asked here is left for it.
pub fn device(args: &[String]) {
    use phone_link::devices;
    let argument = |index: usize| args.get(index).map(String::as_str).unwrap_or("");
    let which = |index: usize| match argument(index) { "-" => "", other => other };
    let usage = || {
        println!("usage: phonectl list\n       phonectl show WHICH TEXT [--title TITLE] [--seconds N]\n       phonectl say WHICH TEXT\n       phonectl look WHICH [front|back|wide]\n       phonectl place WHICH PLACE\n       phonectl follow WHICH [stop]");
        std::process::exit(64);
    };
    let home = home();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let failed = |why: String| -> ! { println!("NOT_DONE: {why}"); std::process::exit(1) };
    match argument(0) {
        "list" => {
            let all = devices::list(&home, now);
            if all.is_empty() { println!("no devices (pair one from the Droid Eyes app on a phone)") }
            for d in all {
                let able = [("camera", d.state.camera && d.look), ("microphone", d.state.microphone && d.listen), ("messages", d.state.messages)]
                    .iter().filter(|(_, on)| *on).map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
                println!("{}  {}  place: {}  {}{}", d.name, d.fingerprint, if d.place.is_empty() { "-" } else { &d.place },
                         if d.here { "there" } else { "away" },
                         if d.here { format!("  ({}{})", if able.is_empty() { "nothing switched on".into() } else { able },
                                             if d.state.front { "" } else { "; the app is not in front" }) } else { String::new() });
                // Of different ages, the phone may miss questions and session states: said.
                let note = phone_link::wire::mac_note(d.state.protocol);
                if !d.state.model.is_empty() && !note.is_empty() { println!("  {note}") }
            }
        }
        "show" => {
            if args.len() < 3 { usage() }
            let (mut title, mut seconds, mut words) = (String::new(), 0u32, vec![]);
            let mut rest = args[2..].iter();
            while let Some(word) = rest.next() {
                match word.as_str() {
                    "--title" => title = rest.next().cloned().unwrap_or_default(),
                    "--seconds" => seconds = rest.next().and_then(|n| n.parse().ok()).unwrap_or(0),
                    _ => words.push(word.clone()),
                }
            }
            match devices::show(&home, which(1), &title, &words.join(" "), seconds) {
                Ok(name) => println!("SHOWN: on {name}."),
                Err(why) => failed(why),
            }
        }
        "say" => {
            if args.len() < 3 { usage() }
            match devices::say(&home, which(1), &args[2..].join(" ")) {
                Ok(name) => println!("SAID: {name} is saying it."),
                Err(why) => failed(why),
            }
        }
        "look" => {
            let camera = match argument(2) { "" => "front", "back" | "wide" | "front" => argument(2), _ => { usage(); "" } };
            match devices::look(&home, which(1), camera, std::time::Duration::from_secs(15)) {
                // The picture is for the one who asked: read it, then remove it.
                Ok(file) => println!("PHOTO: {}\nRead that file to see it, then delete it: photos are not kept.", file.display()),
                Err(why) => failed(why),
            }
        }
        // The droid follows the person its phone sees. Droid Ears does the steering; here it
        // is only asked for, and what came of it is told.
        "follow" => {
            let stop = matches!(argument(2), "stop" | "off");
            let device = match devices::find(&home, which(1), now) { Ok(device) => device, Err(why) => failed(why) };
            let wait = |done: &dyn Fn(&str) -> bool| {
                for _ in 0..50 {
                    let state = devices::follow_told(&home, &device.key);
                    if done(&state) { return state }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                String::new()
            };
            if stop {
                devices::follow_want(&home, &device.key, false);
                let state = wait(&|s| !s.starts_with("following"));
                println!("STOPPED: {}", if state.is_empty() { "it was not following".into() } else { state });
                return;
            }
            if !device.state.camera { failed("The camera is switched off on the device.".into()) }
            if !device.state.front { failed("The device's app is not in front: its camera cannot be used.".into()) }
            if !device.look { failed("Photos from this device are switched off on the Mac, and following needs its camera.".into()) }
            devices::follow_tell(&home, &device.key, "");
            devices::follow_want(&home, &device.key, true);
            match wait(&|s| !s.is_empty()).as_str() {
                "following" => println!("FOLLOWING: the droid follows the person {} sees. It stops by itself when it loses them, tips, or hears nothing from the phone; `phonectl follow {} stop` stops it.", device.name, if which(1).is_empty() { "-" } else { which(1) }),
                "" => { devices::follow_want(&home, &device.key, false); failed("Droid Ears did not take it up (is it running, with the droid connected to it?).".into()) }
                ended => failed(format!("It did not start: {}.", ended.trim_start_matches("ended: "))),
            }
        }
        "place" => {
            if args.len() < 3 { usage() }
            let place = args[2..].join(" ");
            let Some(found) = devices::list(&home, now).into_iter().find(|d| d.name.eq_ignore_ascii_case(argument(1)) || d.fingerprint == argument(1)
                                                                              || (!d.place.is_empty() && d.place.eq_ignore_ascii_case(argument(1)))) else {
                failed(format!("no device is called \"{}\"", argument(1)))
            };
            if devices::set(&home, &found.key, |p| p.place = place.trim().to_string()) { println!("{} now stands: {}", found.name, place.trim()) }
            else { failed("it could not be kept".into()) }
        }
        // What Droid Ears does with what was said to a phone after its name, once it is
        // understood, without the app (the checks): handed to the home session while that
        // is on, else to the session phones talk to.
        "heard" => {
            if args.len() < 3 { usage() }
            let device = match devices::find(&home, which(1), now) { Ok(device) => device, Err(why) => failed(why) };
            let user = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default());
            match devices::hand_said(&home, &user, &device.key, &device.name, &device.place, &args[2..].join(" ")) {
                Ok(handed) => println!("HANDED: to {} {}{}", handed.session, handed.id, if handed.waits { " (it waits until Claude is idle there)" } else { "" }),
                Err(why) => failed(why),
            }
        }
        // What Droid Ears does for one of the Mac's notices, without the app (the checks):
        // the phones that are there and in front show it as a passing notice, the others
        // get a notification through Apple. `notice EVENT [--cwd FOLDER] TITLE…`: the
        // session's folder, to find its id. `push-test` is Settings' "Send a test
        // notification".
        "notice" => {
            if args.len() < 2 { usage() }
            let (mut cwd, mut words) = (String::new(), vec![]);
            let mut rest = args[2..].iter();
            while let Some(word) = rest.next() {
                if word == "--cwd" { cwd = rest.next().cloned().unwrap_or_default() } else { words.push(word.clone()) }
            }
            let session = relay_core::session::SessionInfo { title: words.join(" "), cwd, ..Default::default() };
            let told = devices::notify(&home, argument(1), &session, now);
            if told > 0 { println!("NOTICE: shown on {told} device{}", if told == 1 { "" } else { "s" }) }
            let lines = phone_push::notice(&home, argument(1), &session, now);
            if lines.is_empty() { println!("PUSH: nothing to send") }
            for line in lines { println!("{line}") }
        }
        "push-test" => {
            let (said, lines) = phone_push::test(&home, now);
            for line in lines { println!("{line}") }
            println!("{said}");
        }
        _ => usage(),
    }
}

/// A receiver without the app, for tests: prints its port and a pairing code, then serves
/// until stopped. Questions land in the asks folder as with the app.
pub fn receive(port: u16) {
    use pair_net::{caller, keys, receiver::Receiver};
    let home = home();
    let me = keys::Identity::load_or_create(&home).expect("a key");
    let name = caller::computer_name(settings().get("remote_name").as_deref());
    let guests: Vec<std::sync::Arc<dyn pair_net::receiver::Guest>> = vec![std::sync::Arc::new(relay_net::guest::Computers), std::sync::Arc::new(phone_link::devices::Phones)];
    let receiver = Receiver::start(&home, me, &name, port, guests).expect("listening");
    // The home session is kept running here as in the app, when it is switched on (in the
    // checks no tab is opened: DROID_PRETEND_OPEN).
    let (data, user) = (home.clone(), std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()));
    std::thread::spawn(move || relay_core::home::keep(&data, &user, &|| false));
    println!("PORT {}", receiver.address.port());
    println!("CODE {}", receiver.open_pairing().expect("a code"));
    loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        for line in receiver.news() { println!("NEWS {line}") }
    }
}

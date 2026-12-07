//! "Follow me." The phone on the droid finds the person and says where they are, ten times
//! a second, as numbers (see `remote::devices`); this decides what the droid does with
//! them, and stops it whenever it is not sure.
//!
//! The droid drives like a tank and one thing at a time: it turns on the spot until the
//! person is ahead, then drives until it is near. Every order lasts a fraction of a second
//! and is given again while it still holds, so a droid that hears nothing more stops by
//! itself.
//!
//! `Follower` is the deciding, with no droid and no clock of its own; `Following` runs it
//! against the droid service.

use super::protocol::Motor;
use super::service::Service;
use crate::remote::devices;
use crate::remote::wire::Message;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Where the person is, as the phone says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// Degrees; 0 ahead, positive to the right.
    pub bearing: f32,
    /// Metres; 0 when not known (the person is not whole in the picture).
    pub distance: f32,
    /// 0 to 1; 0 when nobody is seen.
    pub sure: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    /// It starts turning when the person is further off to a side than this (degrees), and
    /// turns until they are within `aimed`: two numbers, so that it does not shake.
    pub off_aim: f32,
    pub aimed: f32,
    /// It drives when the person is further than `far` (metres) and until they are within
    /// `near`. Never closer.
    pub far: f32,
    pub near: f32,
    /// Below this the phone is not sure it sees a person: the droid stays.
    pub sure: f32,
    /// Leaning this much further (degrees) than it did when following began, it has tipped:
    /// the end. Measured against the start, since a phone on a mount leans as it stands.
    pub tilt: f32,
    /// Seconds without the person in sight until it gives up.
    pub give_up: f64,
    /// Seconds without a word from the phone until it gives up.
    pub silent: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { off_aim: 15.0, aimed: 6.0, far: 1.6, near: 1.2, sure: 0.35, tilt: 25.0, give_up: 10.0, silent: 3.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move { Stay, Forward, Left, Right }

impl Move {
    /// The drive key that does it.
    pub fn key(self) -> Option<char> {
        match self { Move::Stay => None, Move::Forward => Some('w'), Move::Left => Some('a'), Move::Right => Some('d') }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Go(Move),
    /// Following is over, and why (for the user, after "It stopped following: ").
    Ended(&'static str),
}

pub struct Follower {
    rules: Rules,
    turning: Option<Move>,
    driving: bool,
    /// When the person was last in sight, and when the phone last said anything.
    seen_at: f64,
    heard_at: f64,
    /// How far the phone leaned when it first said: that is upright, for this run.
    stood: Option<f32>,
}

impl Follower {
    pub fn new(rules: Rules, now: f64) -> Follower { Follower { rules, turning: None, driving: false, seen_at: now, heard_at: now, stood: None } }

    /// What to do now. `seen`: the phone's last word, when it is fresh. `tilt`: how far the
    /// droid leans, when the phone says.
    pub fn step(&mut self, seen: Option<Seen>, tilt: Option<f32>, now: f64) -> Step {
        let r = self.rules;
        if let Some(tilt) = tilt {
            let stood = *self.stood.get_or_insert(tilt);
            if (tilt - stood).abs() > r.tilt { return Step::Ended("it tipped over") }
        }
        let Some(seen) = seen else {
            // Nothing fresh from the phone: it does not move on old news.
            self.turning = None; self.driving = false;
            return if now - self.heard_at > r.silent { Step::Ended("the phone on the droid went quiet") } else { Step::Go(Move::Stay) };
        };
        self.heard_at = now;
        if seen.sure < r.sure {
            self.turning = None; self.driving = false;
            return if now - self.seen_at > r.give_up { Step::Ended("it lost sight of you") } else { Step::Go(Move::Stay) };
        }
        self.seen_at = now;
        // First face the person.
        let side = if seen.bearing < 0.0 { Move::Left } else { Move::Right };
        let off = seen.bearing.abs();
        let turn = match self.turning { Some(_) => off > r.aimed, None => off > r.off_aim };
        if turn {
            self.turning = Some(side);
            self.driving = false;
            return Step::Go(side);
        }
        self.turning = None;
        // Then close the distance, when it is known. Not known: stay, never drive blind.
        if seen.distance <= 0.0 { self.driving = false; return Step::Go(Move::Stay) }
        self.driving = if self.driving { seen.distance > r.near } else { seen.distance > r.far };
        Step::Go(if self.driving { Move::Forward } else { Move::Stay })
    }
}

/// Following, running against the droid. Dropping it stops it.
pub struct Following {
    stop: Arc<AtomicBool>,
    /// "following", or "ended: why".
    state: Arc<Mutex<String>>,
}

impl Following {
    pub fn state(&self) -> String { self.state.lock().unwrap().clone() }
    pub fn over(&self) -> bool { self.state().starts_with("ended") }
    pub fn stop(&self) { self.stop.store(true, Ordering::SeqCst) }
}

impl Drop for Following {
    fn drop(&mut self) { self.stop() }
}

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// What a device's folder says about following: wanted, and how it stands.
pub fn wanted(home: &Path, key: &str) -> bool { devices::folder(home, key).join("follow.want").exists() }
pub fn want(home: &Path, key: &str, on: bool) {
    let file = devices::folder(home, key).join("follow.want");
    if on { let _ = std::fs::write(file, b""); } else { let _ = std::fs::remove_file(file); }
}
pub fn told(home: &Path, key: &str) -> String { std::fs::read_to_string(devices::folder(home, key).join("follow.state")).unwrap_or_default() }
pub fn tell(home: &Path, key: &str, state: &str) { let _ = std::fs::write(devices::folder(home, key).join("follow.state"), state); }

/// Start following with the device `key` (the phone on the droid), at `speed` (0 to 255).
pub fn start(service: Service, home: PathBuf, key: String, speed: u8) -> Following {
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new("following".to_string()));
    let (stopping, telling) = (stop.clone(), state.clone());
    std::thread::spawn(move || {
        tell(&home, &key, "following");
        let _ = devices::send(&home, &key, &Message::Follow { on: true });
        // Slowly, and the speed it had is given back afterwards.
        let before: Arc<Mutex<Option<[u8; 3]>>> = Arc::new(Mutex::new(None));
        let keep = before.clone();
        service.with_engine(move |engine, _| {
            *keep.lock().unwrap() = Some(engine.speeds());
            engine.set_speed(Motor::Left, speed);
            engine.set_speed(Motor::Right, speed);
            engine.note(">>> FOLLOW started");
        });
        let mut follower = Follower::new(Rules::default(), now());
        let why = loop {
            if stopping.load(Ordering::SeqCst) || !wanted(&home, &key) { break "it was told to" }
            if !service.status().connected { break "no droid is connected" }
            let seen = devices::target(&key, Duration::from_millis(500)).map(|t| Seen { bearing: t.bearing, distance: t.distance, sure: t.sure });
            let tilt = devices::pose(&key, Duration::from_secs(1)).map(|p| p.tilt);
            match follower.step(seen, tilt, now()) {
                Step::Ended(why) => break why,
                Step::Go(go) => service.with_engine(move |engine, at| match go.key() {
                    // Each order ends by itself after a moment: silence stops the droid.
                    Some(key) => engine.move_for(key, 0.4, at),
                    None => if engine.moving() { engine.stop_motors() },
                }),
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        service.with_engine(move |engine, _| {
            engine.stop_motors();
            if let Some(speeds) = before.lock().unwrap().take() {
                engine.set_speed(Motor::Left, speeds[Motor::Left as usize]);
                engine.set_speed(Motor::Right, speeds[Motor::Right as usize]);
            }
            engine.note(format!(">>> FOLLOW ended: {why}"));
        });
        want(&home, &key, false);
        let _ = devices::send(&home, &key, &Message::Follow { on: false });
        let _ = devices::send(&home, &key, &Message::Show { id: devices::new_id(), title: "Stopped following".into(), text: format!("It stopped because {why}."), seconds: 20 });
        tell(&home, &key, &format!("ended: {why}"));
        *telling.lock().unwrap() = format!("ended: {why}");
    });
    Following { stop, state }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(bearing: f32, distance: f32) -> Option<Seen> { Some(Seen { bearing, distance, sure: 0.9 }) }
    fn fresh() -> Follower { Follower::new(Rules::default(), 0.0) }

    #[test]
    fn it_turns_to_the_person_and_then_drives_up_to_them() {
        let mut f = fresh();
        // Off to the right: turn right until nearly ahead, not only until inside the wider mark.
        assert_eq!(f.step(seen(40.0, 3.0), None, 0.1), Step::Go(Move::Right));
        assert_eq!(f.step(seen(12.0, 3.0), None, 0.2), Step::Go(Move::Right), "still turning: not shaking at the edge");
        assert_eq!(f.step(seen(4.0, 3.0), None, 0.3), Step::Go(Move::Forward));
        // A little off while driving does not start a turn.
        assert_eq!(f.step(seen(-10.0, 2.5), None, 0.4), Step::Go(Move::Forward));
        assert_eq!(f.step(seen(-20.0, 2.5), None, 0.5), Step::Go(Move::Left));
        assert_eq!(f.step(seen(-3.0, 2.5), None, 0.6), Step::Go(Move::Forward));
        // It drives until it is near, and then waits until the person is far again.
        assert_eq!(f.step(seen(0.0, 1.4), None, 0.7), Step::Go(Move::Forward));
        assert_eq!(f.step(seen(0.0, 1.1), None, 0.8), Step::Go(Move::Stay));
        assert_eq!(f.step(seen(0.0, 1.4), None, 0.9), Step::Go(Move::Stay), "not creeping after every small step");
        assert_eq!(f.step(seen(0.0, 1.7), None, 1.0), Step::Go(Move::Forward));
        assert_eq!((Move::Forward.key(), Move::Left.key(), Move::Right.key(), Move::Stay.key()), (Some('w'), Some('a'), Some('d'), None));
    }

    #[test]
    fn it_never_drives_blind() {
        let mut f = fresh();
        // Ahead, but how far is not known (the person is cut off in the picture): stay.
        assert_eq!(f.step(seen(0.0, 0.0), None, 0.1), Step::Go(Move::Stay));
        // It may still turn to face them.
        assert_eq!(f.step(seen(-30.0, 0.0), None, 0.2), Step::Go(Move::Left));
        // Driving, and then the distance is lost: stop.
        assert_eq!(f.step(seen(0.0, 3.0), None, 0.3), Step::Go(Move::Forward));
        assert_eq!(f.step(seen(0.0, 0.0), None, 0.4), Step::Go(Move::Stay));
        // Not sure it is a person: stay, whatever the numbers say.
        assert_eq!(f.step(Some(Seen { bearing: 50.0, distance: 4.0, sure: 0.2 }), None, 0.5), Step::Go(Move::Stay));
    }

    #[test]
    fn it_stops_for_good_when_it_tips_loses_the_person_or_hears_nothing() {
        // Tipped: at once, before anything else.
        let mut f = fresh();
        assert_eq!(f.step(seen(0.0, 3.0), Some(10.0), 0.1), Step::Go(Move::Forward));
        assert_eq!(f.step(seen(0.0, 3.0), Some(40.0), 0.2), Step::Ended("it tipped over"));
        // A phone that leans back on its mount is not a fallen droid: what counts is how
        // much more it leans than when following began.
        let mut f = fresh();
        assert_eq!(f.step(seen(0.0, 3.0), Some(35.0), 0.1), Step::Go(Move::Forward));
        assert_eq!(f.step(seen(0.0, 3.0), Some(45.0), 0.2), Step::Go(Move::Forward));
        assert_eq!(f.step(seen(0.0, 3.0), Some(70.0), 0.3), Step::Ended("it tipped over"));
        // Out of sight: it waits where it is, then gives up.
        let mut f = fresh();
        let nobody = Some(Seen { bearing: 0.0, distance: 0.0, sure: 0.0 });
        assert_eq!(f.step(seen(0.0, 3.0), None, 1.0), Step::Go(Move::Forward));
        assert_eq!(f.step(nobody, None, 1.1), Step::Go(Move::Stay));
        assert_eq!(f.step(nobody, None, 10.9), Step::Go(Move::Stay));
        assert_eq!(f.step(nobody, None, 11.2), Step::Ended("it lost sight of you"));
        // Back in sight in time: it goes on.
        let mut f = fresh();
        assert_eq!(f.step(nobody, None, 5.0), Step::Go(Move::Stay));
        assert_eq!(f.step(seen(0.0, 3.0), None, 6.0), Step::Go(Move::Forward));
        assert_eq!(f.step(nobody, None, 15.0), Step::Go(Move::Stay), "counted from when they were last seen");
        // No word from the phone: stay at once, the end after a few seconds.
        let mut f = fresh();
        assert_eq!(f.step(seen(0.0, 3.0), None, 1.0), Step::Go(Move::Forward));
        assert_eq!(f.step(None, None, 1.1), Step::Go(Move::Stay));
        assert_eq!(f.step(None, None, 4.2), Step::Ended("the phone on the droid went quiet"));
    }
}

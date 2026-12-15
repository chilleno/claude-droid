//! Live words for a recording made elsewhere (a phone's), by the rules of this Mac's own
//! preview box (`machine`): from half a second of sound on, redone every `PREVIEW_EVERY`
//! seconds while no pass is in flight, the whole text shown however long, and past half a
//! minute the older part transcribed once and kept ("frozen") so each pass stays quick.
//!
//! The sound is not kept here: each look is given all of it so far. It may start over (a
//! phone sends a recording again from its beginning after a lost connection): what was
//! frozen of the earlier sound is then forgotten.

use crate::machine::{join, preview_split, PREVIEW_EVERY, PREVIEW_FROM};

/// A pass whose answer never came is given up after this long (seconds), and a new one made.
const GIVE_UP: f64 = 30.0;

/// Transcribe these samples and answer with `heard(pass, settled, …)`.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewJob {
    pub pass: u64,
    /// The older part that is frozen once this pass is answered; otherwise the newest part.
    pub settled: bool,
    pub samples: Vec<f32>,
}

#[derive(Default)]
pub struct LivePreview {
    frozen_text: String,
    frozen_samples: usize,
    passes: u64,
    /// The pass in flight: its number, when it began, frozen text before it, samples it
    /// freezes, and its two halves as they come.
    flight: Option<(u64, f64, String, usize, Option<String>, Option<String>)>,
    next_at: f64,
    /// How much sound the last pass read: no new pass while no more came (a phone whose
    /// sound stalls would otherwise be read again every moment, to the same words).
    read: usize,
}

impl LivePreview {
    pub fn new() -> Self { Self { next_at: f64::NEG_INFINITY, ..Self::default() } }

    /// A new pass could be made at `now`: the sound is worth reading for `due`.
    pub fn wants(&self, now: f64) -> bool {
        now >= self.next_at && self.flight.as_ref().is_none_or(|f| now - f.1 > GIVE_UP)
    }

    /// As `wants`, knowing how many samples there are now: none while no more came since
    /// the last pass (the sound need not be read to know that).
    pub fn wants_samples(&self, now: f64, samples: usize) -> bool {
        self.wants(now) && samples >= PREVIEW_FROM && samples != self.read
    }

    /// The sound so far, at `now` (seconds): what to transcribe for a new pass, or nothing yet.
    pub fn due(&mut self, sound: &[f32], now: f64) -> Vec<PreviewJob> {
        if self.flight.as_ref().is_some_and(|f| now - f.1 > GIVE_UP) { self.flight = None }
        if self.flight.is_some() || now < self.next_at || sound.len() < PREVIEW_FROM || sound.len() == self.read { return vec![] }
        self.next_at = now + PREVIEW_EVERY;
        self.read = sound.len();
        if self.frozen_samples > sound.len() { self.frozen_samples = 0; self.frozen_text.clear() }
        let tail = &sound[self.frozen_samples..];
        self.passes += 1;
        let pass = self.passes;
        match preview_split(tail) {
            Some(advance) => {
                self.flight = Some((pass, now, self.frozen_text.clone(), advance, None, None));
                vec![PreviewJob { pass, settled: true, samples: tail[..advance].to_vec() },
                     PreviewJob { pass, settled: false, samples: tail[advance..].to_vec() }]
            }
            None => {
                self.flight = Some((pass, now, self.frozen_text.clone(), 0, Some(String::new()), None));
                vec![PreviewJob { pass, settled: false, samples: tail.to_vec() }]
            }
        }
    }

    /// The speech model answered one part of a pass. The whole text so far once both parts
    /// of that pass are in; nothing while one is missing, or for a pass that was given up.
    pub fn heard(&mut self, pass: u64, settled: bool, text: &str) -> Option<String> {
        let flight = self.flight.as_mut().filter(|f| f.0 == pass)?;
        if settled { flight.4 = Some(text.to_string()) } else { flight.5 = Some(text.to_string()) }
        let (Some(older), Some(newest)) = (flight.4.clone(), flight.5.clone()) else { return None };
        let (_, _, before, advance, _, _) = self.flight.take()?;
        if advance > 0 {
            self.frozen_text = join(&before, &older);
            self.frozen_samples += advance;
        }
        Some(join(&self.frozen_text, &newest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::SAMPLE_RATE;

    fn sound(seconds: f64) -> Vec<f32> { (0..(seconds * SAMPLE_RATE as f64) as usize).map(|n| if n % 2 == 0 { 0.1 } else { -0.1 }).collect() }

    #[test]
    fn words_come_every_moment_from_half_a_second_on_one_pass_at_a_time() {
        let mut live = LivePreview::new();
        assert!(live.due(&sound(0.4), 0.0).is_empty(), "not before half a second");
        let jobs = live.due(&sound(1.0), 0.1);
        assert_eq!(jobs.len(), 1);
        assert_eq!((jobs[0].settled, jobs[0].samples.len()), (false, SAMPLE_RATE));
        assert!(!live.wants(1.0) && live.due(&sound(2.0), 1.0).is_empty(), "not while one is in flight");
        assert_eq!(live.heard(jobs[0].pass, false, "run the"), Some("run the".into()));
        assert!(!live.wants(0.5) && live.due(&sound(2.0), 0.5).is_empty(), "not sooner than the Mac's own box");
        assert!(live.wants(0.95));
        let next = live.due(&sound(2.0), 0.95);
        assert_eq!(next[0].samples.len(), 2 * SAMPLE_RATE, "all of it again");
        assert_eq!(live.heard(next[0].pass, false, "run the tests"), Some("run the tests".into()));
        // A late answer of an old pass changes nothing.
        assert_eq!(live.heard(jobs[0].pass, false, "run"), None);
    }

    #[test]
    fn sound_that_stopped_growing_is_not_read_again() {
        let mut live = LivePreview::new();
        let jobs = live.due(&sound(2.0), 0.0);
        assert_eq!(live.heard(jobs[0].pass, false, "run the tests"), Some("run the tests".into()));
        // No more sound came: the words would be the same, so no pass is made, however long.
        for moment in [1.0, 2.0, 10.0, 100.0] {
            assert!(!live.wants_samples(moment, sound(2.0).len()) && live.due(&sound(2.0), moment).is_empty())
        }
        assert!(live.wants_samples(100.0, sound(2.5).len()));
        // More came: read at once.
        assert_eq!(live.due(&sound(2.5), 100.0).len(), 1);
    }

    #[test]
    fn a_long_recording_freezes_its_older_part_and_shows_all_of_it() {
        let mut live = LivePreview::new();
        let jobs = live.due(&sound(31.0), 0.0);
        assert_eq!(jobs.len(), 2);
        let advance = jobs[0].samples.len();
        assert!(jobs[0].settled && (16 * SAMPLE_RATE..=26 * SAMPLE_RATE).contains(&advance));
        assert_eq!(jobs[1].samples.len(), 31 * SAMPLE_RATE - advance);
        assert_eq!(live.heard(jobs[1].pass, false, "and the rest"), None, "half a pass is not shown");
        assert_eq!(live.heard(jobs[0].pass, true, "the first part"), Some("the first part and the rest".into()));
        // The frozen part is not done again.
        let next = live.due(&sound(33.0), 1.0);
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].samples.len(), 33 * SAMPLE_RATE - advance);
        assert_eq!(live.heard(next[0].pass, false, "and the rest of it"), Some("the first part and the rest of it".into()));
    }

    #[test]
    fn sound_that_starts_over_forgets_what_was_frozen_and_a_lost_pass_is_given_up() {
        let mut live = LivePreview::new();
        let jobs = live.due(&sound(31.0), 0.0);
        live.heard(jobs[0].pass, true, "old");
        live.heard(jobs[1].pass, false, "words");
        // Sent again from its beginning: shorter than what was frozen.
        let again = live.due(&sound(3.0), 1.0);
        assert_eq!(again[0].samples.len(), 3 * SAMPLE_RATE);
        assert_eq!(live.heard(again[0].pass, false, "new words"), Some("new words".into()));
        // A pass that is never answered does not stop the words for good.
        let stuck = live.due(&sound(4.0), 2.0);
        assert_eq!(stuck.len(), 1);
        assert!(live.due(&sound(5.0), 10.0).is_empty());
        let after = live.due(&sound(5.0), 2.0 + GIVE_UP + 1.0);
        assert_eq!(after.len(), 1);
        assert_eq!(live.heard(stuck[0].pass, false, "late"), None);
    }
}

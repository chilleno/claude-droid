//! Where to cut a long recording in two.

/// The quietest moment (0.2 s window) of `samples` between two positions: a good place to
/// cut speech in two without splitting a word.
pub fn quietest_point(samples: &[f32], from: usize, to: usize) -> usize {
    const WINDOW: usize = 3200;
    let mut best = from;
    let mut best_energy = f32::MAX;
    let mut start = from;
    while start + WINDOW <= to.min(samples.len()) {
        let energy: f32 = samples[start..start + WINDOW].iter().map(|s| s * s).sum();
        if energy < best_energy {
            best_energy = energy;
            best = start + WINDOW / 2;
        }
        start += 800;
    }
    best
}

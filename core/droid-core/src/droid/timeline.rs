//! The timeline editor's model: a macro as blocks on three lanes (wheels, head, sound).
//!
//! The rules of the editor live here — where a new block goes, snapping, what clashes, how
//! long a "return" lasts, and the text a timeline is saved as — so every editor that draws
//! it behaves the same. The drawing itself is the shell's.

use super::sounds::BANK_NAMES;

/// Starts and lengths snap to this many ms.
pub const SNAP: f64 = 50.0;
const CENTER_MS: f64 = 1500.0;
const SOUND_MS: f64 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane { Wheels, Head, Sound }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Forward, Backward, SpinLeft, SpinRight, Return, HeadLeft, HeadRight, Center, Sound }

impl Kind {
    pub const ALL: [Kind; 9] = [Kind::Forward, Kind::Backward, Kind::SpinLeft, Kind::SpinRight, Kind::Return,
                                Kind::HeadLeft, Kind::HeadRight, Kind::Center, Kind::Sound];
    /// The word used in macro text.
    pub fn token(self) -> &'static str {
        match self {
            Kind::Forward => "fw", Kind::Backward => "bk", Kind::SpinLeft => "sl", Kind::SpinRight => "sr", Kind::Return => "rt",
            Kind::HeadLeft => "hl", Kind::HeadRight => "hr", Kind::Center => "hc", Kind::Sound => "snd",
        }
    }
    pub fn from_token(token: &str) -> Option<Kind> {
        let token = if token == "beep" { "snd" } else { token };
        Kind::ALL.into_iter().find(|kind| kind.token() == token)
    }
    pub fn lane(self) -> Lane {
        match self {
            Kind::Forward | Kind::Backward | Kind::SpinLeft | Kind::SpinRight | Kind::Return => Lane::Wheels,
            Kind::HeadLeft | Kind::HeadRight | Kind::Center => Lane::Head,
            Kind::Sound => Lane::Sound,
        }
    }
    /// Short label on the block.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Forward => "forward", Kind::Backward => "backward", Kind::SpinLeft => "spin ◀", Kind::SpinRight => "spin ▶",
            Kind::Return => "return", Kind::HeadLeft => "head ◀", Kind::HeadRight => "head ▶", Kind::Center => "center",
            Kind::Sound => "sound",
        }
    }
    /// One sign, for a block too narrow for its label.
    pub fn glyph(self) -> &'static str {
        match self {
            Kind::Forward => "▲", Kind::Backward => "▼", Kind::SpinLeft | Kind::HeadLeft => "◀",
            Kind::SpinRight | Kind::HeadRight => "▶", Kind::Return => "↩", Kind::Center => "◎", Kind::Sound => "♪",
        }
    }
    /// In words, for the inspector and hints.
    pub fn words(self) -> &'static str {
        match self {
            Kind::Forward => "forward", Kind::Backward => "backward", Kind::SpinLeft => "spin left", Kind::SpinRight => "spin right",
            Kind::Return => "return to start", Kind::HeadLeft => "head left", Kind::HeadRight => "head right",
            Kind::Center => "center head", Kind::Sound => "sound",
        }
    }
    /// A move has a length the user sets; the others last what they last.
    pub fn is_move(self) -> bool {
        matches!(self, Kind::Forward | Kind::Backward | Kind::SpinLeft | Kind::SpinRight | Kind::HeadLeft | Kind::HeadRight)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub id: u32,
    pub kind: Kind,
    /// ms from the start of the macro.
    pub start: f64,
    /// Length in ms (moves only).
    pub dur: f64,
    /// Speed 0-255; None = that motor's speed slider.
    pub speed: Option<u8>,
    pub bank: u8,
    /// Sound number, 1-based as people count them.
    pub num: u8,
    /// "return": percent of the way back; None = 100.
    pub pct: Option<f64>,
}

#[derive(Default)]
pub struct Timeline {
    pub blocks: Vec<Block>,
    next_id: u32,
}

pub fn snap(ms: f64) -> f64 { ((ms / SNAP).round() * SNAP).max(0.0) }

/// What kind of change was made, to tell one gesture from the next: dragging a block sends
/// many small moves, and all of them are one step to take back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step { Move(u32), Resize(u32), Speed(u32), Percent(u32), Sound(u32), Other }

/// Changes of the same kind to the same block join into one step while they come closer
/// together than this.
const SAME_GESTURE_S: f64 = 1.0;
/// How many steps can be taken back.
const UNDO_STEPS: usize = 100;

/// What the timeline looked like before each change, so that a change can be taken back
/// and done again.
#[derive(Default)]
pub struct Undo {
    past: Vec<Vec<Block>>,
    future: Vec<Vec<Block>>,
    last: Option<(Step, f64)>,
}

impl Undo {
    /// Note a change that was just made: the blocks before it and after it, and when
    /// (seconds on any steady clock). A change that changed nothing is not a step.
    pub fn record(&mut self, before: Vec<Block>, after: &[Block], step: Step, now: f64) {
        if before == after { return }
        let joins = step != Step::Other && self.last.is_some_and(|(s, at)| s == step && now - at <= SAME_GESTURE_S);
        if !joins {
            self.past.push(before);
            if self.past.len() > UNDO_STEPS { self.past.remove(0); }
        }
        self.future.clear();
        self.last = Some((step, now));
    }
    /// Start afresh: nothing to take back, nothing to do again.
    pub fn reset(&mut self) { *self = Self::default() }
    /// The gesture is over (the mouse button came up): the next change is a new step.
    pub fn settle(&mut self) { self.last = None }
    pub fn can_undo(&self) -> bool { !self.past.is_empty() }
    pub fn can_redo(&self) -> bool { !self.future.is_empty() }
    /// Take the last step back. False when there is none.
    pub fn undo(&mut self, blocks: &mut Vec<Block>) -> bool {
        let Some(before) = self.past.pop() else { return false };
        self.future.push(std::mem::replace(blocks, before));
        self.last = None;
        true
    }
    /// Do again what was taken back. False when there is nothing.
    pub fn redo(&mut self, blocks: &mut Vec<Block>) -> bool {
        let Some(after) = self.future.pop() else { return false };
        self.past.push(std::mem::replace(blocks, after));
        self.last = None;
        true
    }
}

impl Timeline {
    pub fn new() -> Self { Self { blocks: Vec::new(), next_id: 1 } }

    fn fresh(&mut self, kind: Kind, start: f64) -> Block {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        Block { id, kind, start, dur: if kind.lane() == Lane::Head { 500.0 } else { 1000.0 }, speed: None, bank: 0, num: 1, pct: None }
    }

    pub fn get(&self, id: u32) -> Option<&Block> { self.blocks.iter().find(|b| b.id == id) }
    fn get_mut(&mut self, id: u32) -> Option<&mut Block> { self.blocks.iter_mut().find(|b| b.id == id) }

    /// How long a block lasts. "return" lasts as long as the wheel moves it undoes.
    pub fn length(&self, block: &Block) -> f64 {
        match block.kind {
            Kind::Sound => SOUND_MS,
            Kind::Center => CENTER_MS,
            Kind::Return => {
                let mut before: Vec<&Block> = self.blocks.iter().filter(|o| o.kind.lane() == Lane::Wheels && o.start < block.start).collect();
                before.sort_by(|a, b| a.start.total_cmp(&b.start));
                let mut total = 0.0;
                for other in before { if other.kind == Kind::Return { total = 0.0 } else { total += other.dur } }
                total * block.pct.filter(|p| *p != 0.0).unwrap_or(100.0) / 100.0
            }
            _ => block.dur,
        }
    }
    pub fn end(&self, block: &Block) -> f64 { block.start + self.length(block) }
    pub fn total(&self) -> f64 { self.blocks.iter().map(|b| self.end(b)).fold(0.0, f64::max) }

    // ---- text ----

    fn token(block: &Block) -> String {
        match block.kind {
            Kind::Sound => format!("snd:{}:{}", block.bank, block.num.saturating_sub(1)),
            Kind::Center => block.speed.map_or("hc".to_string(), |s| format!("hc:{s}")),
            Kind::Return => match block.pct { Some(p) if p != 100.0 => format!("rt:{p}"), _ => "rt".to_string() },
            kind => format!("{}:{}{}", kind.token(), block.dur.round(), block.speed.map_or(String::new(), |s| format!(":{s}"))),
        }
    }

    /// The timeline as macro text: `ACTION@START_MS` joined by commas, earliest first.
    pub fn text(&self) -> String {
        let mut sorted: Vec<&Block> = self.blocks.iter().collect();
        sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
        sorted.iter().map(|b| format!("{}@{}", Self::token(b), b.start.round())).collect::<Vec<_>>().join(",")
    }

    fn block_from(&mut self, token: &str, start: f64) -> Option<Block> {
        let parts: Vec<&str> = token.trim().split(':').collect();
        let number = |index: usize| parts.get(index).and_then(|p| p.trim().parse::<f64>().ok());
        let mut block = self.fresh(Kind::from_token(parts[0].trim())?, start);
        match block.kind {
            Kind::Sound => {
                block.bank = number(1).unwrap_or(0.0).clamp(0.0, 11.0) as u8;
                block.num = (number(2).unwrap_or(0.0).clamp(0.0, 98.0) as u8) + 1;
            }
            Kind::Center => block.speed = number(1).map(|s| s.clamp(0.0, 255.0) as u8),
            Kind::Return => block.pct = number(1),
            _ => {
                block.dur = number(1).filter(|d| *d > 0.0).unwrap_or(1000.0);
                block.speed = number(2).map(|s| s.clamp(0.0, 255.0) as u8);
            }
        }
        Some(block)
    }

    /// Replace the blocks by those of a macro text, in either form: the timeline form, or
    /// the step form ("," then, "+" together), which is turned into start times. Lenient:
    /// what it does not understand is left out.
    pub fn load(&mut self, text: &str) {
        self.blocks.clear();
        if text.contains('@') {
            for token in text.split(',') {
                let Some(at) = token.rfind('@') else { continue };
                let start = token[at + 1..].trim().parse::<f64>().unwrap_or(0.0).max(0.0);
                if let Some(block) = self.block_from(&token[..at], start) { self.blocks.push(block) }
            }
        } else {
            let mut clock = 0.0;
            for group in text.split(',') {
                let mut longest: f64 = 0.0;
                let mut made = Vec::new();
                for token in group.split('+') {
                    let parts: Vec<&str> = token.trim().split(':').collect();
                    if parts[0] == "wait" {
                        longest = longest.max(parts.get(1).and_then(|p| p.parse::<f64>().ok()).unwrap_or(0.0));
                        continue;
                    }
                    if let Some(block) = self.block_from(token, clock) {
                        made.push(block.id);
                        self.blocks.push(block);
                    }
                }
                for id in made { if let Some(block) = self.get(id) { longest = longest.max(self.length(block)) } }
                clock += longest;
            }
        }
    }

    pub fn clear(&mut self) { self.blocks.clear() }

    // ---- rules ----

    /// Blocks that break a rule: overlap on the same lane (for sounds: closer than 0.3 s),
    /// or a "return" with nothing to undo.
    pub fn clashes(&self) -> Vec<u32> {
        let mut bad = Vec::new();
        for lane in [Lane::Wheels, Lane::Head, Lane::Sound] {
            let mut row: Vec<&Block> = self.blocks.iter().filter(|b| b.kind.lane() == lane).collect();
            row.sort_by(|a, b| a.start.total_cmp(&b.start));
            for pair in row.windows(2) {
                if pair[1].start < self.end(pair[0]) - 0.5 { bad.push(pair[0].id); bad.push(pair[1].id) }
            }
        }
        for block in &self.blocks {
            if block.kind == Kind::Return && self.length(block) == 0.0 { bad.push(block.id) }
        }
        bad.sort();
        bad.dedup();
        bad
    }

    /// Why this cannot be played or saved as it is; empty when it can.
    pub fn problem(&self) -> &'static str {
        if self.blocks.is_empty() { "add a block first" }
        else if !self.clashes().is_empty() { "red blocks overlap or have nothing to undo — move them first" }
        else { "" }
    }

    // ---- editing ----

    /// A new block goes after the last block of its lane. Returns its id.
    pub fn add(&mut self, kind: Kind) -> u32 {
        let row: Vec<&Block> = self.blocks.iter().filter(|b| b.kind.lane() == kind.lane()).collect();
        let mut start = snap(row.iter().map(|b| self.end(b)).fold(0.0, f64::max));
        if kind == Kind::Sound && !row.is_empty() { start = snap(row.iter().map(|b| b.start).fold(0.0, f64::max) + 500.0) }
        let block = self.fresh(kind, start);
        let id = block.id;
        self.blocks.push(block);
        id
    }

    /// A copy right after the block. Returns the copy's id.
    pub fn duplicate(&mut self, id: u32) -> Option<u32> {
        let original = self.get(id)?.clone();
        let start = snap(self.end(&original));
        let mut twin = self.fresh(original.kind, start);
        twin.dur = original.dur; twin.speed = original.speed; twin.bank = original.bank; twin.num = original.num; twin.pct = original.pct;
        let new = twin.id;
        self.blocks.push(twin);
        Some(new)
    }

    pub fn delete(&mut self, id: u32) { self.blocks.retain(|b| b.id != id) }

    /// When the block starts (0 to 120 s), snapped.
    pub fn move_to(&mut self, id: u32, start: f64) {
        if let Some(block) = self.get_mut(id) { block.start = snap(start).min(120000.0) }
    }

    /// The arrow keys: earlier or later by so many snap steps, never before 0.
    pub fn nudge(&mut self, id: u32, steps: i32) {
        if let Some(start) = self.get(id).map(|b| b.start) { self.move_to(id, (start + steps as f64 * SNAP).max(0.0)) }
    }

    /// How long a move lasts (0.1 to 10 s), snapped. Other blocks have no length to set.
    pub fn resize(&mut self, id: u32, dur: f64) {
        if let Some(block) = self.get_mut(id) { if block.kind.is_move() { block.dur = snap(dur).clamp(100.0, 10000.0) } }
    }

    /// Another action on the same lane (forward → spin left, head left → center, …).
    pub fn set_kind(&mut self, id: u32, kind: Kind) {
        if let Some(block) = self.get_mut(id) { if block.kind.lane() == kind.lane() { block.kind = kind } }
    }

    pub fn set_speed(&mut self, id: u32, speed: Option<u8>) {
        if let Some(block) = self.get_mut(id) { block.speed = speed }
    }

    pub fn set_sound(&mut self, id: u32, bank: u8, num: u8) {
        if let Some(block) = self.get_mut(id) { block.bank = bank.min(11); block.num = num.clamp(1, 99) }
    }

    /// "return": 50 to 200 percent of the way back; None = all of it.
    pub fn set_percent(&mut self, id: u32, pct: Option<f64>) {
        if let Some(block) = self.get_mut(id) { block.pct = pct.map(|p| p.clamp(50.0, 200.0)) }
    }

    // ---- words ----

    /// What the block shows.
    pub fn label(&self, block: &Block) -> String {
        if block.kind == Kind::Sound { format!("♪ {}.{}", block.bank, block.num) } else { block.kind.label().to_string() }
    }

    fn seconds(ms: f64) -> String {
        let text = format!("{:.2}", ms / 1000.0);
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }

    /// "sound Droid Depot 4 — starts 0.5s" / "spin right — starts 0s, lasts 2s"
    pub fn hint(&self, block: &Block) -> String {
        let what = if block.kind == Kind::Sound {
            format!("sound {} {}", BANK_NAMES.get(block.bank as usize).copied().unwrap_or("?"), block.num)
        } else { block.kind.words().to_string() };
        let lasts = if block.kind == Kind::Sound { String::new() } else { format!(", lasts {}s", Self::seconds(self.length(block))) };
        format!("{what} — starts {}s{lasts}", Self::seconds(block.start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::droid::macros::parse_steps;

    fn loaded(text: &str) -> Timeline { let mut t = Timeline::new(); t.load(text); t }
    fn starts(t: &Timeline) -> Vec<(&'static str, f64, f64)> {
        t.blocks.iter().map(|b| (b.kind.token(), b.start, t.length(b))).collect()
    }

    #[test]
    fn nudging_moves_by_snap_steps_and_stops_at_zero() {
        let mut t = loaded("hl:500@100");
        let id = t.blocks[0].id;
        t.nudge(id, 1);
        assert_eq!(t.blocks[0].start, 150.0);
        t.nudge(id, 5);
        assert_eq!(t.blocks[0].start, 400.0);
        t.nudge(id, -20);
        assert_eq!(t.blocks[0].start, 0.0);
        t.nudge(999, 1);
        assert_eq!(t.blocks.len(), 1);
    }

    #[test]
    fn a_drag_is_one_step_to_take_back() {
        let mut t = loaded("hl:500@0,snd:0:0@0");
        let (head, sound) = (t.blocks[0].id, t.blocks[1].id);
        let mut undo = Undo::default();
        let mut change = |t: &mut Timeline, undo: &mut Undo, step: Step, now: f64, f: &dyn Fn(&mut Timeline)| {
            let before = t.blocks.clone();
            f(t);
            undo.record(before, &t.blocks, step, now);
        };
        assert!(!undo.can_undo());
        // A drag: many moves of the same block, close together.
        for (i, to) in [100.0, 200.0, 300.0].into_iter().enumerate() {
            change(&mut t, &mut undo, Step::Move(head), i as f64 * 0.02, &|t| t.move_to(head, to));
        }
        undo.settle();
        // A second drag of the same block right away is its own step.
        change(&mut t, &mut undo, Step::Move(head), 0.1, &|t| t.move_to(head, 600.0));
        // Another block within the second is its own step too.
        change(&mut t, &mut undo, Step::Move(sound), 0.2, &|t| t.move_to(sound, 50.0));
        // A change that changes nothing is no step.
        change(&mut t, &mut undo, Step::Other, 0.3, &|t| t.set_speed(999, Some(1)));
        // Deleting.
        change(&mut t, &mut undo, Step::Other, 0.4, &|t| t.delete(head));
        assert_eq!(t.blocks.len(), 1);

        assert!(undo.undo(&mut t.blocks));
        assert_eq!((t.blocks.len(), t.blocks[0].id, t.blocks[0].start), (2, head, 600.0), "the block is back, with its id");
        assert!(undo.undo(&mut t.blocks));
        assert_eq!(t.blocks[1].start, 0.0);
        assert!(undo.undo(&mut t.blocks));
        assert_eq!(t.blocks[0].start, 300.0);
        assert!(undo.undo(&mut t.blocks));
        assert_eq!(t.blocks[0].start, 0.0, "the whole first drag in one step");
        assert!(!undo.undo(&mut t.blocks));
        assert!(undo.can_redo());
        assert!(undo.redo(&mut t.blocks));
        assert_eq!(t.blocks[0].start, 300.0);
        // A new change ends "do again".
        change(&mut t, &mut undo, Step::Other, 9.0, &|t| t.resize(head, 900.0));
        assert!(!undo.can_redo());
        // Slow changes of the same kind are separate steps.
        change(&mut t, &mut undo, Step::Speed(head), 20.0, &|t| t.set_speed(head, Some(10)));
        change(&mut t, &mut undo, Step::Speed(head), 22.0, &|t| t.set_speed(head, Some(20)));
        assert!(undo.undo(&mut t.blocks));
        assert_eq!(t.blocks[0].speed, Some(10));
        // Starting afresh forgets both directions.
        undo.undo(&mut t.blocks);
        assert!(undo.can_undo() && undo.can_redo());
        undo.reset();
        assert!(!undo.can_undo() && !undo.can_redo());
        // A block added after an undo never gets an id that was used before.
        let new = t.add(Kind::Sound);
        assert!(new > sound && new > head);
    }

    #[test]
    fn the_step_form_becomes_blocks_with_start_times() {
        let t = loaded("sr:3000:150+snd:1:3,wait:500,hl:800");
        assert_eq!(starts(&t), vec![("sr", 0.0, 3000.0), ("snd", 0.0, 300.0), ("hl", 3500.0, 800.0)]);
        assert_eq!(t.blocks[0].speed, Some(150));
        assert_eq!((t.blocks[1].bank, t.blocks[1].num), (1, 4), "track 3 is sound number 4");
        assert_eq!(t.text(), "sr:3000:150@0,snd:1:4@0,hl:800@3500".replace("snd:1:4", "snd:1:3"));
        // A built-in reaction.
        let t = loaded("snd:0:0+hl:450,hr:900,hc");
        assert_eq!(starts(&t), vec![("snd", 0.0, 300.0), ("hl", 0.0, 450.0), ("hr", 450.0, 900.0), ("hc", 1350.0, 1500.0)]);
        assert_eq!(t.total(), 2850.0);
    }

    #[test]
    fn the_timeline_form_loads_and_saves_as_itself() {
        let text = "sr:2000:150@0,snd:1:3@0,hl:400@500,hc@1000";
        let t = loaded(text);
        assert_eq!(t.text(), text);
        assert_eq!(loaded("hc:200@1000,rt:150@4000,fw:1000@0").text(), "fw:1000@0,hc:200@1000,rt:150@4000");
        assert_eq!(loaded("beep:2:5@0").text(), "snd:2:5@0");
    }

    /// What the editor saves must be a macro the droid server accepts, with the same timing.
    #[test]
    fn what_it_saves_is_a_valid_macro_with_the_same_times() {
        for text in ["sr:3000:150+snd:1:3,wait:500,hl:800", "fw:1000,sl:500,rt", "snd:6:1+hl:300:255,hr:600:255,hl:600:255,hr:300:255,hc",
                     "fw:1000@0,rt:150@1500", "hl:450"] {
            let t = loaded(text);
            assert_eq!(t.problem(), "", "{text}");
            let saved = parse_steps(&t.text()).unwrap_or_else(|e| panic!("{text} saved as {} which is refused: {}", t.text(), e.0));
            let original = parse_steps(text).unwrap();
            let ends = |actions: &[crate::droid::macros::TimedAction]| actions.iter().map(|a| a.end()).fold(0.0, f64::max);
            assert_eq!(ends(&saved), ends(&original), "{text} → {}", t.text());
            assert_eq!(saved.len(), original.len(), "{text} → {}", t.text());
        }
    }

    #[test]
    fn a_return_lasts_as_long_as_the_wheel_moves_before_it() {
        let mut t = loaded("fw:1000@0,sl:500@1000,rt@2000");
        let back = t.blocks[2].clone();
        assert_eq!(t.length(&back), 1500.0);
        t.set_percent(back.id, Some(150.0));
        assert_eq!(t.length(&t.blocks[2].clone()), 2250.0);
        assert_eq!(t.text(), "fw:1000@0,sl:500@1000,rt:150@2000");
        t.set_percent(back.id, Some(500.0));
        assert_eq!(t.blocks[2].pct, Some(200.0), "kept between 50 and 200");
        // A second return only undoes what came after the first.
        let t = loaded("fw:1000@0,rt@1000,bk:400@2000,rt@2400");
        assert_eq!(t.length(&t.blocks[3]), 400.0);
        // With nothing before it there is nothing to undo: that is a clash.
        let t = loaded("rt@0,fw:1000@500");
        assert_eq!(t.clashes(), vec![t.blocks[0].id]);
        assert_eq!(t.problem(), "red blocks overlap or have nothing to undo — move them first");
    }

    #[test]
    fn blocks_on_the_same_lane_may_not_overlap() {
        let mut t = loaded("fw:1000@0,bk:1000@500,hl:400@0,snd:1:1@0");
        assert_eq!(t.clashes(), vec![t.blocks[0].id, t.blocks[1].id], "wheels overlap; head and sound are other lanes");
        t.move_to(t.blocks[1].id, 1000.0);
        assert!(t.clashes().is_empty(), "end to end is fine");
        let t = loaded("snd:1:1@0,snd:1:2@250");
        assert_eq!(t.clashes().len(), 2, "sounds need 0.3 s between them");
        assert!(loaded("snd:1:1@0,snd:1:2@300").clashes().is_empty());
        assert_eq!(loaded("hl:400@0,hc@200").clashes().len(), 2, "center is a head move too");
        assert_eq!(Timeline::new().problem(), "add a block first");
    }

    #[test]
    fn a_new_block_goes_after_the_last_one_of_its_lane() {
        let mut t = Timeline::new();
        let first = t.add(Kind::Forward);
        assert_eq!((t.get(first).unwrap().start, t.get(first).unwrap().dur), (0.0, 1000.0));
        let second = t.add(Kind::SpinLeft);
        assert_eq!(t.get(second).unwrap().start, 1000.0);
        let head = t.add(Kind::HeadLeft);
        assert_eq!((t.get(head).unwrap().start, t.get(head).unwrap().dur), (0.0, 500.0), "its own lane starts at 0; head moves are 0.5 s");
        let sound = t.add(Kind::Sound);
        let again = t.add(Kind::Sound);
        assert_eq!((t.get(sound).unwrap().start, t.get(again).unwrap().start), (0.0, 500.0), "sounds go half a second apart");
        let back = t.add(Kind::Return);
        assert_eq!(t.get(back).unwrap().start, 2000.0);
        assert!(t.clashes().is_empty());
        assert_eq!(t.text(), "fw:1000@0,hl:500@0,snd:0:0@0,snd:0:0@500,sl:1000@1000,rt@2000");
    }

    #[test]
    fn dragging_snaps_and_stays_in_bounds() {
        let mut t = loaded("fw:1000@0,hc@0,snd:1:1@0");
        let (fw, hc) = (t.blocks[0].id, t.blocks[1].id);
        t.move_to(fw, 1234.0);
        assert_eq!(t.get(fw).unwrap().start, 1250.0);
        t.move_to(fw, -400.0);
        assert_eq!(t.get(fw).unwrap().start, 0.0);
        t.move_to(fw, 999_999.0);
        assert_eq!(t.get(fw).unwrap().start, 120_000.0);
        t.resize(fw, 30.0);
        assert_eq!(t.get(fw).unwrap().dur, 100.0);
        t.resize(fw, 99_999.0);
        assert_eq!(t.get(fw).unwrap().dur, 10_000.0);
        t.resize(fw, 1777.0);
        assert_eq!(t.get(fw).unwrap().dur, 1800.0);
        t.resize(hc, 5000.0);
        assert_eq!(t.length(&t.get(hc).unwrap().clone()), 1500.0, "centering has no length to set");
    }

    #[test]
    fn changing_duplicating_and_deleting_a_block() {
        let mut t = loaded("fw:1000:200@0,hl:400@0,snd:1:3@0");
        let (fw, hl, snd) = (t.blocks[0].id, t.blocks[1].id, t.blocks[2].id);
        t.set_kind(fw, Kind::SpinRight);
        t.set_kind(fw, Kind::HeadLeft); // another lane: refused
        assert_eq!(t.get(fw).unwrap().kind, Kind::SpinRight);
        t.set_kind(hl, Kind::Center);
        t.set_speed(hl, Some(90));
        t.set_speed(fw, None);
        t.set_sound(snd, 40, 0);
        assert_eq!((t.get(snd).unwrap().bank, t.get(snd).unwrap().num), (11, 1));
        assert_eq!(t.text(), "sr:1000@0,hc:90@0,snd:11:0@0");
        let twin = t.duplicate(fw).unwrap();
        assert_eq!(t.get(twin).unwrap().start, 1000.0);
        assert_eq!(t.get(twin).unwrap().kind, Kind::SpinRight);
        assert_ne!(twin, fw);
        t.delete(fw);
        assert_eq!(t.text(), "hc:90@0,snd:11:0@0,sr:1000@1000");
        t.clear();
        assert!(t.blocks.is_empty());
    }

    #[test]
    fn blocks_say_what_they_are() {
        let t = loaded("sr:2000@0,snd:1:3@500,hc@2000");
        assert_eq!(t.label(&t.blocks[0]), "spin ▶");
        assert_eq!(t.label(&t.blocks[1]), "♪ 1.4");
        assert_eq!(t.hint(&t.blocks[0]), "spin right — starts 0s, lasts 2s");
        assert_eq!(t.hint(&t.blocks[1]), "sound Droid Depot 4 — starts 0.5s");
        assert_eq!(t.hint(&t.blocks[2]), "center head — starts 2s, lasts 1.5s");
    }

    #[test]
    fn nonsense_is_left_out_not_fatal() {
        assert_eq!(loaded("xx:100@0,fw:abc@100,@5,fw:500").text(), "fw:1000@100");
        assert_eq!(loaded("").blocks.len(), 0);
        assert_eq!(loaded("fw,hl").text(), "fw:1000@0,hl:1000@1000");
    }
}

//! Which sessions need the user, which work, which are done: the Attention screen of the
//! phone and of the Mac, and the words both use for a session's state.
//!
//! Every session is always in exactly one of three states, so that none is ever shown
//! without one: a question or permission of it waits (needs you), Claude or one of its
//! subagents works there (working), or neither (done). A status Claude Code may add one day
//! falls into one of these too, never into a fourth.

use crate::asks::{Ask, Kind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum State {
    /// A question, an approval or a permission waits for an answer.
    NeedsYou,
    /// Claude works there, or a subagent of it still runs.
    Working,
    /// Finished: nothing runs and nothing waits.
    Done,
}

/// The state of a session: `waiting` when an ask of it is pending, `agents` its subagents
/// that still run, `status` what Claude Code says ("idle", "busy", …).
pub fn state(status: &str, waiting: bool, agents: u32) -> State {
    if waiting { return State::NeedsYou }
    // Its own turn may be over while a subagent still runs: it is not done then.
    if agents > 0 || status == "busy" { return State::Working }
    State::Done
}

/// The name of a group, as both screens head it.
pub fn heading(state: State) -> &'static str {
    match state { State::NeedsYou => "Needs you", State::Working => "Working", State::Done => "Done" }
}

/// What a row says of its state: "Needs you", "Working · 2 agents", "Done · 4 min ago".
/// `since`: seconds since 1970 of its last change (0: not known); `now` the same clock.
pub fn words(state: State, agents: u32, since: f64, now: f64) -> String {
    match state {
        State::NeedsYou => heading(state).to_string(),
        State::Working if agents > 0 => format!("Working · {agents} agent{}", if agents == 1 { "" } else { "s" }),
        State::Working => heading(state).to_string(),
        State::Done => match ago(since, now) { Some(ago) => format!("Done · {ago}"), None => heading(state).to_string() },
    }
}

/// "just now", "4 min ago", "2 h ago", "3 d ago"; None when the time is not known.
pub fn ago(since: f64, now: f64) -> Option<String> {
    if since <= 0.0 { return None }
    let seconds = (now - since).max(0.0) as u64;
    Some(match seconds {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{} min ago", seconds / 60),
        3600..=86_399 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86_400),
    })
}

/// What an ask waits for, in one line: the question, or the tool and what it would do
/// ("Bash: make deploy").
pub fn what(ask: &Ask) -> String {
    summary(ask.kind == Kind::Question, ask.questions.first().map(|q| q.question.as_str()), &ask.tool, &ask.detail)
}

/// The same from its parts, for an ask in the form the apps hold it.
pub fn summary(question: bool, first: Option<&str>, tool: &str, detail: &str) -> String {
    if question {
        return first.map(|q| q.trim().to_string()).filter(|q| !q.is_empty()).unwrap_or_else(|| "A question".to_string())
    }
    let detail = detail.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    match (tool.trim(), detail) {
        ("", "") => "A permission".to_string(),
        (tool, "") => format!("Allow {tool}?"),
        ("", detail) => detail.to_string(),
        (tool, detail) => format!("{tool}: {detail}"),
    }
}

/// One session as the Attention screen needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: String,
    pub status: String,
    pub agents: u32,
    /// Seconds since 1970 of its last change; 0: not known.
    pub since: f64,
    pub home: bool,
    /// A question or permission of it waits (also when the ids are not known: an older Mac
    /// told a phone only that much).
    pub waiting: bool,
    /// The ids of its asks that wait, oldest first.
    pub asks: Vec<String>,
}

impl Entry {
    pub fn state(&self) -> State { state(&self.status, self.waiting || !self.asks.is_empty(), self.agents) }
}

/// The order of the screen: needs you, then working, then done. Within a group the home
/// session first; then, where something waits, the one that has waited longest (by its
/// oldest ask's place in `asks`, which is oldest first); else the one changed last. The
/// answer is the entries' indexes in that order, each once.
pub fn order(entries: &[Entry], asks: &[String]) -> Vec<usize> {
    let waited = |e: &Entry| e.asks.iter().filter_map(|id| asks.iter().position(|a| a == id)).min().unwrap_or(usize::MAX);
    let mut indexes: Vec<usize> = (0..entries.len()).collect();
    indexes.sort_by(|&a, &b| {
        let (x, y) = (&entries[a], &entries[b]);
        x.state().cmp(&y.state())
            .then(y.home.cmp(&x.home))
            .then(waited(x).cmp(&waited(y)))
            .then(y.since.total_cmp(&x.since))
            .then(a.cmp(&b))
    });
    indexes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, status: &str, agents: u32, since: f64, asks: &[&str]) -> Entry {
        Entry { id: id.into(), status: status.into(), agents, since, home: false, waiting: false, asks: asks.iter().map(|a| a.to_string()).collect() }
    }

    #[test]
    fn a_session_needs_you_works_or_is_done() {
        assert_eq!(state("idle", true, 0), State::NeedsYou);
        // Waiting wins over working: the user is the one who can move it on.
        assert_eq!(state("busy", true, 3), State::NeedsYou);
        assert_eq!(state("busy", false, 0), State::Working);
        // Its own turn is over, a subagent of it still runs.
        assert_eq!(state("idle", false, 2), State::Working);
        assert_eq!(state("idle", false, 0), State::Done);
    }

    #[test]
    fn every_session_gets_one_of_the_three_states_whatever_its_status() {
        // What Claude Code says now, what it said before a record existed, and what it may
        // say one day: each falls into one of the three groups, never none.
        for status in ["idle", "busy", "", "waiting", "starting", "compacting", "something new"] {
            for waiting in [false, true] {
                for agents in [0, 1, 4] {
                    let s = state(status, waiting, agents);
                    assert!([State::NeedsYou, State::Working, State::Done].contains(&s));
                    assert!(!words(s, agents, 0.0, 0.0).is_empty(), "{status} {waiting} {agents} has no words");
                }
            }
        }
        let all: Vec<Entry> = ["idle", "busy", "", "weird"].iter().enumerate().map(|(i, s)| entry(&format!("s{i}"), s, 0, 0.0, &[])).collect();
        let mut seen = order(&all, &[]);
        seen.sort();
        assert_eq!(seen, vec![0, 1, 2, 3], "each session is listed once");
    }

    #[test]
    fn the_words_say_the_state_with_its_agents_or_how_long_ago() {
        assert_eq!(words(State::NeedsYou, 0, 100.0, 400.0), "Needs you");
        assert_eq!(words(State::Working, 0, 100.0, 400.0), "Working");
        assert_eq!(words(State::Working, 1, 0.0, 400.0), "Working · 1 agent");
        assert_eq!(words(State::Working, 2, 0.0, 400.0), "Working · 2 agents");
        assert_eq!(words(State::Done, 0, 1000.0, 1240.0), "Done · 4 min ago");
        assert_eq!(words(State::Done, 0, 1000.0, 1010.0), "Done · just now");
        assert_eq!(words(State::Done, 0, 1000.0, 1000.0 + 7200.0), "Done · 2 h ago");
        // Not known when: the state alone.
        assert_eq!(words(State::Done, 0, 0.0, 1240.0), "Done");
    }

    #[test]
    fn needs_you_first_then_working_then_done_with_the_home_session_first_in_its_group() {
        let mut all = vec![
            entry("done-old", "idle", 0, 100.0, &[]),
            entry("working", "busy", 0, 300.0, &[]),
            entry("asks-later", "busy", 0, 50.0, &["q-2"]),
            entry("done-new", "idle", 0, 200.0, &[]),
            entry("agents", "idle", 2, 10.0, &[]),
            entry("asks-first", "idle", 0, 400.0, &["q-1"]),
            entry("home", "idle", 0, 5.0, &[]),
        ];
        all[6].home = true;
        let ids: Vec<&str> = order(&all, &["q-1".into(), "q-2".into()]).into_iter().map(|i| all[i].id.as_str()).collect();
        assert_eq!(ids, ["asks-first", "asks-later", "working", "agents", "home", "done-new", "done-old"]);
    }

    #[test]
    fn what_waits_is_said_in_one_line() {
        let ask = |json: serde_json::Value| -> Ask { serde_json::from_value(json).unwrap() };
        let base = serde_json::json!({"id": "a", "kind": "permission", "pid": 1, "at": 0.0, "place": "shop", "tool": "Bash", "detail": "make deploy\n\nPuts it live."});
        assert_eq!(what(&ask(base.clone())), "Bash: make deploy");
        let mut bare = base.clone();
        bare["detail"] = "".into();
        assert_eq!(what(&ask(bare)), "Allow Bash?");
        let mut question = base;
        question["kind"] = "question".into();
        assert_eq!(what(&ask(question.clone())), "A question");
        question["questions"] = serde_json::json!([{"question": "Ship it?"}]);
        assert_eq!(what(&ask(question)), "Ship it?");
    }
}

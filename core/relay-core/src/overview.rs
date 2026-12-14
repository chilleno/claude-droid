//! The status of everything, in one answer: every session of this Mac and of the paired
//! computers in its state (needs you, working, done), what it is on (the last request the
//! home session handed it), its last report, what waits for the user there; and the home
//! session's own open tasks and next reminder. `claude-relay status` prints it, for the home
//! session to sum up when the user asks how everything is going.
//!
//! Nothing here changes anything: it only reads.

use crate::asks::Ask;
use crate::attention;
use crate::reports::{self, Kept, Said};
use crate::sessions::{Report, Session};
use serde::Serialize;

/// A report, a request: when, the state it says, its first line (and all of it, for `--all`).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Told {
    pub at: f64,
    /// "12 min ago".
    pub ago: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub state: String,
    pub line: String,
    pub text: String,
}

impl Told {
    fn of(said: &Said, now: f64, most: usize) -> Told {
        Told { at: said.at, ago: attention::ago(said.at, now).unwrap_or_default(), state: said.state.clone(),
               line: reports::first_line(&said.text, most), text: said.text.clone() }
    }
}

/// One session.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Row {
    pub id: String,
    pub title: String,
    /// Its folder's name; `folder` in full.
    pub project: String,
    pub folder: String,
    /// The computer it runs on: "this Mac", or the other computer's name.
    pub computer: String,
    /// "needs you", "working", "done"; "ended" for one that no longer runs (`--all`).
    pub state: String,
    /// "Needs you", "Working · 2 agents", "Done · 4 min ago".
    pub words: String,
    pub status: String,
    pub agents: u32,
    /// Seconds since 1970 of its last sign of life; 0: not known.
    pub since: f64,
    /// Why no request or message can reach it from here; empty: one can.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub view_only: String,
    /// Nothing can be typed or handed to it, but Claude Code's SendMessage reaches it (a
    /// session of this Mac in the Claude app): `claude-relay request` prints the text to send.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub send_message: bool,
    /// What waits for the user there, one line each.
    pub waiting: Vec<String>,
    /// The last request the home session handed it.
    pub request: Option<Told>,
    /// Its last report.
    pub report: Option<Told>,
    /// When the home session last asked it for a report (0: never).
    #[serde(skip_serializing_if = "is_zero")]
    pub asked: f64,
    /// It finished without a report since: `claude-relay request-report` would tell.
    pub stale: bool,
    pub live: bool,
}

fn is_zero(v: &f64) -> bool { *v == 0.0 }

/// The home session's next reminder.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Next { pub id: String, pub text: String, pub at: f64, pub when: String }

/// Everything.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Overview {
    pub at: f64,
    /// The home session's name; empty: it is switched off.
    pub home: String,
    pub rows: Vec<Row>,
    pub needs_you: usize,
    pub working: usize,
    pub done: usize,
    /// The home session's open tasks (tasks.md), and the first few of them.
    pub tasks_open: usize,
    pub tasks: Vec<String>,
    pub next_reminder: Option<Next>,
    /// The reminders that ring now, waiting for Done or Snooze.
    pub ringing: Vec<String>,
}

/// What the overview is made of; each part read by the caller.
pub struct Parts<'a> {
    pub local: &'a [Session],
    pub remote: &'a [(String, Report)],
    pub asks: &'a [Ask],
    pub kept: &'a [Kept],
    /// The home session's id while it runs: it is the one asking, and is not listed.
    pub home_id: Option<&'a str>,
    pub home_label: &'a str,
    pub tasks: Vec<String>,
    pub next_reminder: Option<Next>,
    pub ringing: Vec<String>,
    pub now: f64,
    /// Also sessions that ended whose reports are still kept.
    pub all: bool,
}

/// A session finished this long after its last report (or with none) is stale: what it did
/// since is not known.
pub const STALE_AFTER: f64 = 300.0;
/// The length of a line said of a report or a request.
pub const LINE: usize = 110;

pub fn assemble(parts: Parts) -> Overview {
    let now = parts.now;
    let mut entries = vec![];
    let mut rows = vec![];
    let sessions = parts.local.iter().map(|s| (s, String::new()))
        .chain(parts.remote.iter().flat_map(|(_, r)| r.sessions.iter().map(move |s| (s, r.computer.clone()))));
    for (s, from) in sessions {
        let here = s.info.computer.is_empty() && from.is_empty();
        if here && parts.home_id == Some(s.id.as_str()) { continue }
        let pid = if here { s.pid } else { 0 };
        let waits: Vec<&Ask> = parts.asks.iter().filter(|a| crate::asks::belongs_to(a, &s.id, pid)).collect();
        let entry = attention::Entry { id: s.id.clone(), status: s.status.clone(), agents: s.agents, since: s.updated,
                                       home: false, waiting: !waits.is_empty(), asks: waits.iter().map(|a| a.id.clone()).collect() };
        let state = entry.state();
        let kept = parts.kept.iter().find(|k| k.session == s.id);
        let report = kept.and_then(Kept::last);
        let computer = if !s.info.computer.is_empty() { s.info.computer.clone() } else if !from.is_empty() { from.clone() } else { "this Mac".into() };
        rows.push(Row {
            id: s.id.clone(),
            title: if s.info.title.is_empty() { kept.map(|k| k.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| s.info.folder()) } else { s.info.title.clone() },
            project: s.info.folder(), folder: s.info.cwd.clone(), computer,
            state: attention::heading(state).to_lowercase(),
            words: attention::words(state, s.agents, s.updated, now),
            status: s.status.clone(), agents: s.agents, since: s.updated,
            view_only: crate::sessions::view_only(s).filter(|_| !by_send_message(s)).map(|w| first_sentence(&w)).unwrap_or_default(),
            send_message: crate::sessions::view_only(s).is_some() && by_send_message(s),
            waiting: waits.iter().map(|a| attention::what(a)).collect(),
            request: kept.and_then(|k| k.request.as_ref()).map(|r| Told::of(r, now, LINE)),
            report: report.map(|r| Told::of(r, now, LINE)),
            asked: kept.map_or(0.0, |k| k.asked),
            stale: state == attention::State::Done && s.updated > 0.0 && report.map_or(true, |r| s.updated - r.at > STALE_AFTER),
            live: true,
        });
        entries.push(entry);
    }
    let order = attention::order(&entries, &parts.asks.iter().map(|a| a.id.clone()).collect::<Vec<_>>());
    let mut rows: Vec<Row> = order.into_iter().map(|i| rows[i].clone()).collect();
    if parts.all {
        let listed: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
        for kept in parts.kept.iter().filter(|k| !listed.contains(&k.session) && parts.home_id != Some(k.session.as_str())) {
            let project = std::path::Path::new(&kept.folder).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            rows.push(Row {
                id: kept.session.clone(),
                title: if kept.title.is_empty() { project.clone() } else { kept.title.clone() },
                project, folder: kept.folder.clone(),
                computer: if kept.computer.is_empty() { "this Mac".into() } else { kept.computer.clone() },
                state: "ended".into(),
                words: format!("Ended · last heard {}", attention::ago(kept.touched(), now).unwrap_or_default()),
                request: kept.request.as_ref().map(|r| Told::of(r, now, LINE)),
                report: kept.last().map(|r| Told::of(r, now, LINE)),
                asked: kept.asked,
                ..Default::default()
            });
        }
    }
    let count = |state: &str| rows.iter().filter(|r| r.state == state).count();
    Overview {
        at: now, home: parts.home_label.to_string(),
        needs_you: count("needs you"), working: count("working"), done: count("done"),
        tasks_open: parts.tasks.len(), tasks: parts.tasks.iter().take(3).cloned().collect(),
        next_reminder: parts.next_reminder, ringing: parts.ringing,
        rows,
    }
}

/// A session of this Mac with a record of its own: SendMessage reaches it, even when nothing
/// can be typed into it.
fn by_send_message(s: &Session) -> bool { s.info.computer.is_empty() && !s.unrecorded }

fn first_sentence(text: &str) -> String {
    let end = text.find(". ").map(|at| at + 1).unwrap_or(text.len());
    reports::short(&text[..end], 140)
}

/// The overview as `claude-relay status` prints it: a head line, then the sessions grouped
/// by needs you, working, done (and ended, with `--all`), each in a few lines that begin with
/// what they say. `all`: the whole of each last report, not only its first line.
pub fn text(overview: &Overview, all: bool) -> String {
    let mut out = String::new();
    let live = overview.rows.iter().filter(|r| r.live).count();
    let mut head = vec![format!("{live} session{}", if live == 1 { "" } else { "s" })];
    if live > 0 { head.push(format!("{} need{} you, {} working, {} done", overview.needs_you, if overview.needs_you == 1 { "s" } else { "" }, overview.working, overview.done)) }
    if !overview.home.is_empty() {
        head.push(format!("tasks: {} open", overview.tasks_open));
        head.push(match &overview.next_reminder { Some(n) => format!("next reminder: {} \"{}\" {}", n.id, reports::short(&n.text, 60), n.when), None => "no reminder set".into() });
    }
    out.push_str(&format!("STATUS: {}\n", head.join(" · ")));
    if !overview.ringing.is_empty() { out.push_str(&format!("RINGING: {}\n", overview.ringing.join(" · "))) }
    if !overview.tasks.is_empty() { out.push_str(&format!("TASKS: {}{}\n", overview.tasks.iter().map(|t| reports::short(t, 60)).collect::<Vec<_>>().join(" · "),
                                                           if overview.tasks_open > overview.tasks.len() { format!(" · and {} more (tasks.md)", overview.tasks_open - overview.tasks.len()) } else { String::new() })) }
    if overview.rows.is_empty() { out.push_str("\nNo other Claude session runs on this Mac or the computers paired with it.\n"); return out }
    for (state, heading) in [("needs you", "NEEDS YOU"), ("working", "WORKING"), ("done", "DONE"), ("ended", "ENDED (no longer running; reports kept a week)")] {
        let group: Vec<&Row> = overview.rows.iter().filter(|r| r.state == state).collect();
        if group.is_empty() { continue }
        out.push_str(&format!("\n{heading} ({})\n", group.len()));
        for row in group {
            let place = [row.project.as_str(), row.computer.as_str()].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");
            out.push_str(&format!("- {}  [{place}]  {}\n", reports::short(&row.title, 70), row.id));
            out.push_str(&format!("    state: {}\n", row.words));
            for what in &row.waiting { out.push_str(&format!("    waits for you: {}\n", reports::short(what, LINE))) }
            if let Some(request) = &row.request { out.push_str(&format!("    on: {} (asked {})\n", request.line, request.ago)) }
            match &row.report {
                Some(report) if all => {
                    out.push_str(&format!("    last report: {}{}:\n", report.ago, if report.state.is_empty() { String::new() } else { format!(" ({})", report.state) }));
                    for line in report.text.lines() { out.push_str(&format!("      {line}\n")) }
                }
                Some(report) => out.push_str(&format!("    last report: {}{}: {}\n", report.ago, if report.state.is_empty() { String::new() } else { format!(" ({})", report.state) }, report.line)),
                None => out.push_str("    last report: none\n"),
            }
            if row.asked > 0.0 && row.report.as_ref().map_or(true, |r| r.at < row.asked) {
                out.push_str(&format!("    report asked {}, not in yet\n", attention::ago(row.asked, overview.at).unwrap_or_default()))
            }
            if row.send_message { out.push_str("    reach: in the Claude app, only with SendMessage (claude-relay request prints the text to send)\n") }
            if !row.view_only.is_empty() { out.push_str(&format!("    view only: {}\n", row.view_only)) }
            if row.stale && row.view_only.is_empty() { out.push_str(&format!("    stale: finished with no report since; ask with: claude-relay request-report {}\n", row.id)) }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionInfo;

    fn session(id: &str, title: &str, cwd: &str, status: &str, updated: f64) -> Session {
        Session { id: id.into(), pid: 10, status: status.into(), updated, place: "iterm".into(), tty: "/dev/ttys001".into(),
                  info: SessionInfo { title: title.into(), cwd: cwd.into(), ..Default::default() }, ..Default::default() }
    }
    fn said(at: f64, text: &str) -> Said { Said { at, state: reports::state_of(text).into(), text: text.into() } }
    fn ask(id: &str, session: &str, question: &str) -> Ask {
        serde_json::from_value(serde_json::json!({"id": id, "kind": "question", "pid": 1, "at": 0.0, "place": "shop", "transcript": format!("/Users/me/.claude/projects/x/{session}.jsonl"),
                                                  "questions": [{"question": question}]})).unwrap()
    }
    fn parts<'a>(local: &'a [Session], remote: &'a [(String, Report)], asks: &'a [Ask], kept: &'a [Kept], now: f64) -> Parts<'a> {
        Parts { local, remote, asks, kept, home_id: Some("home-1"), home_label: "Jarvis", tasks: vec!["Call the bank".into(), "Renew the domain".into()],
                next_reminder: Some(Next { id: "r2".into(), text: "Stretch".into(), at: now + 600.0, when: "today 17:30 (in 10 min)".into() }),
                ringing: vec![], now, all: false }
    }

    #[test]
    fn every_session_with_its_state_request_report_and_what_waits_needs_you_first() {
        let now = 100_000.0;
        let local = vec![
            session("home-1", "", "/Users/me/home", "idle", now - 10.0),
            session("done-1", "Fix the login", "/Users/me/work/shop", "idle", now - 3600.0),
            session("busy-1", "Write the notes", "/Users/me/work/claude-droid", "busy", now - 30.0),
            session("asks-1", "Ship it", "/Users/me/work/site", "idle", now - 60.0),
            session("app-1", "In the app", "/Users/me/work/app", "idle", now - 7200.0),
        ];
        let mut local = local;
        local[4].place = "app".into();
        local[4].tty.clear();
        let mut far = session("far-1", "Render farm", "/Users/you/render", "idle", now - 20.0);
        far.agents = 2;
        far.info.computer = "Mac mini".into();
        far.pid = 99;
        let mut far_view = session("far-2", "", "/Users/you/scripts", "idle", now - 9000.0);
        far_view.place = "app".into();
        far_view.info.computer = "Mac mini".into();
        let remote = vec![("ab12".to_string(), Report { computer: "Mac mini".into(), at: now, sessions: vec![far, far_view] })];
        let asks = vec![ask("q-1", "asks-1", "Ship it now?")];
        let kept = vec![
            Kept { session: "done-1".into(), request: Some(said(now - 4000.0, "Fix the redirect after login")),
                   reports: vec![said(now - 3700.0, "Report: fixed the redirect\nState: done")], ..Default::default() },
            Kept { session: "busy-1".into(), request: Some(said(now - 600.0, "Write the release notes for 0.20")), ..Default::default() },
            Kept { session: "app-1".into(), reports: vec![said(now - 90_000.0, "Blocked on the API key.\nState: blocked")], ..Default::default() },
            Kept { session: "gone-1".into(), title: "Old work".into(), folder: "/Users/me/work/old".into(), reports: vec![said(now - 86_400.0, "All done.\nState: done")], ..Default::default() },
        ];
        let overview = assemble(parts(&local, &remote, &asks, &kept, now));
        let ids: Vec<&str> = overview.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["asks-1", "far-1", "busy-1", "done-1", "app-1", "far-2"], "needs you, working, done, each the one changed last first; the home session is not listed");
        assert_eq!((overview.needs_you, overview.working, overview.done, overview.tasks_open), (1, 2, 3, 2));
        let row = |id: &str| overview.rows.iter().find(|r| r.id == id).unwrap();
        assert_eq!(row("asks-1").waiting, ["Ship it now?"]);
        assert_eq!(row("far-1").words, "Working · 2 agents");
        assert_eq!(row("far-1").computer, "Mac mini");
        assert_eq!(row("done-1").computer, "this Mac");
        assert_eq!(row("done-1").words, "Done · 1 h ago");
        assert_eq!(row("done-1").report.as_ref().unwrap().line, "fixed the redirect");
        assert_eq!(row("done-1").report.as_ref().unwrap().state, "done");
        assert_eq!(row("done-1").request.as_ref().unwrap().ago, "1 h ago");
        assert!(!row("done-1").stale, "reported just before it finished");
        assert!(row("busy-1").request.is_some() && row("busy-1").report.is_none() && !row("busy-1").stale, "working: not stale");
        assert!(row("app-1").stale, "finished long after its last report");
        assert!(row("app-1").view_only.is_empty() && row("app-1").send_message, "this Mac's app session is reached with SendMessage");
        assert!(!row("far-2").send_message, "another computer's is not");
        assert!(row("far-2").view_only.starts_with("On Mac mini, in the Claude app"));
        assert_eq!(row("far-2").title, "scripts", "no title: its folder");
        assert!(!overview.rows.iter().any(|r| r.id == "gone-1"), "an ended one only with --all");

        let text = text(&overview, false);
        assert!(text.starts_with("STATUS: 6 sessions · 1 needs you, 2 working, 3 done · tasks: 2 open · next reminder: r2 \"Stretch\" today 17:30 (in 10 min)\n"), "{text}");
        let needs = text.find("NEEDS YOU (1)").unwrap();
        let working = text.find("WORKING (2)").unwrap();
        let done = text.find("DONE (3)").unwrap();
        assert!(needs < working && working < done, "{text}");
        assert!(text.contains("- Ship it  [site · this Mac]  asks-1\n    state: Needs you\n    waits for you: Ship it now?\n    last report: none\n"), "{text}");
        assert!(text.contains("    on: Write the release notes for 0.20 (asked 10 min ago)\n"), "{text}");
        assert!(text.contains("    last report: 1 h ago (done): fixed the redirect\n"), "{text}");
        assert!(text.contains("- Render farm  [render · Mac mini]  far-1\n    state: Working · 2 agents\n"), "{text}");
        assert!(text.contains("    stale: finished with no report since; ask with: claude-relay request-report far-2") == false, "a view-only one is not offered a request");
        assert!(text.contains("    reach: in the Claude app, only with SendMessage (claude-relay request prints the text to send)\n    stale: finished with no report since; ask with: claude-relay request-report app-1\n"), "{text}");
        assert!(text.contains("    view only: On Mac mini, in the Claude app"), "{text}");
        assert!(text.contains("TASKS: Call the bank · Renew the domain\n"), "{text}");

        // With --all: the ended ones too, and the whole of each report.
        let mut wide = parts(&local, &remote, &asks, &kept, now);
        wide.all = true;
        let overview = assemble(wide);
        let gone = overview.rows.iter().find(|r| r.id == "gone-1").unwrap();
        assert_eq!((gone.state.as_str(), gone.title.as_str(), gone.project.as_str(), gone.live), ("ended", "Old work", "old", false));
        let text = super::text(&overview, true);
        assert!(text.contains("ENDED (no longer running; reports kept a week) (1)\n- Old work  [old · this Mac]  gone-1\n    state: Ended · last heard 1 d ago\n    last report: 1 d ago (done):\n      All done.\n      State: done\n"), "{text}");
        assert!(text.starts_with("STATUS: 6 sessions"), "the head counts the running ones");

        // As JSON: the same, for a program.
        let json: serde_json::Value = serde_json::to_value(&overview).unwrap();
        assert_eq!(json["rows"][0]["id"], "asks-1");
        assert_eq!(json["rows"][0]["waiting"][0], "Ship it now?");
        assert_eq!(json["needs_you"], 1);
        assert_eq!(json["next_reminder"]["id"], "r2");
        assert!(json["rows"][0].get("view_only").is_none(), "empty fields left out");
    }

    #[test]
    fn with_nothing_running_it_says_so() {
        let overview = assemble(Parts { local: &[], remote: &[], asks: &[], kept: &[], home_id: None, home_label: "", tasks: vec![], next_reminder: None, ringing: vec![], now: 5.0, all: false });
        assert_eq!(text(&overview, false), "STATUS: 0 sessions\n\nNo other Claude session runs on this Mac or the computers paired with it.\n");
    }
}

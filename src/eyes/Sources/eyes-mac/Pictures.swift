import AppKit
import AppCore
import EyesKit
import SwiftUI

/// The phone's screens with made-up contents, drawn into files: how they are looked at
/// without a phone, and what the checks compare.
enum Pictures {
    static let names = ["pair", "idle", "away", "permission", "question", "question-many", "shown", "heard", "looking", "following", "following-watched", "watched", "watched-question", "not-listening", "sessions", "session-write", "session-busy", "talking", "understanding", "session-talking", "session-spoken", "session-new", "session-new-starting", "session-new-failed", "question-speaking", "question-heard", "home", "home-sessions", "home-session-first", "home-session-off", "sessions-home", "session-home-relay", "session-home-terminal", "attention", "attention-answer", "attention-empty", "version-banner", "toast", "session-toast", "session-home-lenses", "session-home-lens-preview", "session-home-lens-failed", "home-reminder", "alarm", "home-tasks", "session-home-tasks-button", "attention-reports", "attention-report-open",
                        "question-long", "question-long-large", "question-long-small", "question-several", "permission-long"]

    static func model(_ name: String) -> EyesModel? {
        let model = EyesModel()
        model.fingerprint = "51c2-0d9e"
        model.name = "Kitchen phone"
        model.names = ["claudito"]
        model.pretendTime = Calendar(identifier: .gregorian).date(from: DateComponents(year: 2026, month: 12, day: 7, hour: 9, minute: 41))
        if name == "pair" {
            model.found = [FoundMac(id: "MacBook Pro", name: "MacBook Pro", address: "macbook.local:8378"), FoundMac(id: "Studio", name: "Studio", address: "")]
            model.chosen = "MacBook Pro"; model.code = "482913"
            return model
        }
        model.mac = "MacBook Pro"; model.there = true
        let session = SessionLabel(title: "Fix the login redirect", cwd: "/Users/me/work/shop", line: "shop · feature/login", branch: "feature/login")
        func ask(_ id: String, _ kind: AskKind, _ questions: [AskQuestion] = [], tool: String = "", detail: String = "") -> AskItem {
            AskItem(id: id, kind: kind, pid: 1, place: "shop", questions: questions, tool: tool, detail: detail, session: session, remote: false)
        }
        let which = AskQuestion(question: "Which fix should I apply to the login redirect?", header: "Fix",
                                options: [AskChoice(label: "Server redirect", description: "Send the user on from the server after login. One place to change."),
                                          AskChoice(label: "Client guard", description: "Check the session in the page and move on there."),
                                          AskChoice(label: "Both", description: "Belt and braces; more to keep in step.")], multi: false)
        switch name {
        case "idle": break
        case "away": model.there = false; model.note = "the Mac could not be reached (Connection refused)"
        case "permission": model.asks = [ask("a", .permission, tool: "Bash", detail: "npm run deploy -- --env staging\n\nBuilds the shop and puts it on the staging server."), ask("b", .permission)]
        case "question": model.asks = [ask("a", .question, [which])]
        case "question-many":
            model.asks = [ask("a", .question, [AskQuestion(question: "Which checks should run before every commit?", header: "Checks",
                                                           options: [AskChoice(label: "Type check", description: ""), AskChoice(label: "Unit tests", description: "About a minute."),
                                                                     AskChoice(label: "Lint", description: "")], multi: true), which])]
        // A long question: its first lines and "Show more", the four options below them seen
        // without scrolling; with large text, and on the smallest phone (iPhone SE).
        case "question-long", "question-long-large", "question-long-small":
            model.asks = [ask("a", .question, [AskQuestion(
                question: "The login redirect sends people back to the start page in three places: after a password sign-in, after the magic link from the e-mail is opened, and after a session times out and the user signs in again. "
                    + "The first two go through onLogin in the shop, the third through the session guard in the API, which reads the return address from a cookie that the shop no longer sets since the move to the new domain. "
                    + "I can fix all three now, but the cookie change touches the API's deploy, which the other team owns, and their release is on Thursday. "
                    + "Which way should I go, knowing that whichever I pick I will add a test for each of the three paths and write down what changed in the release notes?",
                header: "Redirect",
                options: [AskChoice(label: "Fix all three now", description: "Shop and API together; the API change waits for Thursday's release."),
                          AskChoice(label: "Shop only", description: "The two shop paths now; the session time-out stays broken until the API team takes it."),
                          AskChoice(label: "Shop now, API as a pull request", description: "Open a pull request on the API for the other team to merge on Thursday."),
                          AskChoice(label: "Wait", description: "Write it all down and change nothing until we talk.")], multi: false)])]
        // Three questions in one ask, the second of them several-choice with long options, one ticked.
        case "question-several":
            let checks = AskQuestion(question: "Which checks should run before every commit on this repository, now that the Rust core, the Mac app and the phone app are built from the same folder?", header: "Checks",
                                     options: [AskChoice(label: "Type check of the Swift and the TypeScript parts", description: "Seconds."),
                                               AskChoice(label: "Unit tests of the Rust core", description: "About a minute on this Mac; longer the first time, while it compiles."),
                                               AskChoice(label: "Lint and format, only of the files that changed", description: ""),
                                               AskChoice(label: "The phone's pictures", description: "Draws every screen and compares it with the kept one."),
                                               AskChoice(label: "End-to-end: the pretend phone and the Mac", description: "Two to three minutes.")], multi: true)
            model.asks = [ask("a", .question, [which, checks, AskQuestion(question: "When?", header: "When", options: [AskChoice(label: "Now", description: "")], multi: false)])]
            model.draft.at = 1; model.draft.answers = [which.question: "Server redirect"]; model.draft.picked = ["Unit tests of the Rust core"]
        // A permission for a long command (the Mac sends its first 600 characters): it
        // scrolls, and Deny and Allow stay below it.
        case "permission-long":
            let command = (["set -euo pipefail", "cd /Users/me/work/shop", "npm ci && npm run build"]
                + (1...12).map { "rsync -az --delete dist/part-\($0)/ staging.shop.test:/var/www/shop/next/part-\($0)/" }).joined(separator: "\n")
            model.asks = [ask("a", .permission, tool: "Bash", detail: String(command.prefix(600)) + "…")]
        case "shown": model.shown = ShownText(id: "s", title: "Done", text: "The login redirect is fixed. **All 42 tests pass.**\n\nI changed `onLogin` to wait for the session before it moves on. Nothing is committed yet.")
        case "heard": model.listening = true; model.words = "run the tests again and tell me what"
        case "looking": model.looking = true
        case "following": model.following = true
        case "following-watched": model.following = true; model.watched = true
        case "not-listening": model.attending = false
        case "talking": model.names = ["claudito"]; model.talking = true; model.talkWords = "run the tests again and tell me"
        case "understanding": model.names = ["claudito"]; model.understanding = true; model.talkWords = "run the tests again and tell me what fails"
        case "session-new":
            model.newOpen = true
            model.folders = [DeviceFolder(path: "/Users/me/work/shop", name: "shop", profile: ""), DeviceFolder(path: "/Users/me/work/shop-api", name: "shop-api", profile: ""),
                             DeviceFolder(path: "/Users/me/Documents/GitHub/claude-droid", name: "claude-droid", profile: ""), DeviceFolder(path: "/Users/me/notes", name: "notes", profile: "personal")]
            model.newFolder = "/Users/me/work/shop-api"
            model.firstMessage = "Look at why the orders endpoint is slow."
        // Start was pressed: Claude is starting in a new tab on the Mac, 12 seconds in; and
        // a start that failed, in the Mac's words, with Retry.
        case "session-new-starting", "session-new-failed":
            model.newOpen = true
            model.folders = [DeviceFolder(path: "/Users/you/work/shop", name: "shop", profile: ""), DeviceFolder(path: "/Users/you/clients/bakery", name: "bakery", profile: "personal"),
                             DeviceFolder(path: "/Users/you/notes", name: "notes", profile: "")]
            model.newFolder = "/Users/you/clients/bakery"
            model.firstMessage = "Add the opening hours to the contact page."
            if name == "session-new-starting" {
                model.starting = true; model.startBegan = model.pretendTime?.addingTimeInterval(-12)
            } else {
                model.startFailed = true
                model.startNote = "Claude is asking whether to trust bakery in the new iTerm2 tab on the Mac. Answer it there once; next time it starts directly."
            }
        case "sessions", "session-write", "session-busy", "session-talking", "session-spoken", "sessions-home", "session-home-relay", "session-toast", "session-home-terminal", "session-home-tasks-button",
             "session-home-lenses", "session-home-lens-preview", "session-home-lens-failed":
            model.names = ["claudito"]
            model.sessions = [
                DeviceSession(id: "a", title: "Fix the login redirect", line: "shop · feature/login · Opus 5.5", status: "idle", whyNot: "", chosen: true, waiting: false, since: 0, agents: 0, home: false, asks: []),
                DeviceSession(id: "b", title: "Write the release notes", line: "claude-droid · main", status: "busy", whyNot: "", chosen: false, waiting: name == "session-busy", since: 0, agents: name == "sessions" ? 1 : 0, home: false, asks: []),
                DeviceSession(id: "c", title: "shop-api", line: "shop-api · main", status: "idle", whyNot: "", chosen: false, waiting: false, since: 0, agents: 0, home: false, asks: [])]
            // The Mac keeps a home session: its card first, apart from the others, working.
            if name == "sessions-home" || name == "session-home-relay" || name == "session-home-terminal" || name.hasPrefix("session-home-lens") || name == "session-home-tasks-button" {
                model.names = ["Jarvis", "claudito"]; model.homeName = "Jarvis"; model.sessions[0].chosen = false
                model.sessions.insert(DeviceSession(id: "h", title: "Jarvis", line: "home · Opus 5.5", status: "busy", whyNot: "", chosen: false, waiting: false, since: 0, agents: 2, home: true, asks: []), at: 0)
            }
            let said = [DeviceLine(user: true, text: "Why does the login send people back to the start page?", lenses: ""),
                        DeviceLine(user: false, text: "`onLogin` moves on before the session is saved, so the next page finds nobody logged in and sends them back.\n\nI can make it **wait for the session** first. One place to change.", lenses: ""),
                        DeviceLine(user: true, text: "Do it.", lenses: "")]
            // The home session's conversation, with another session picked at its top: what
            // is written goes to the home session, which passes it on.
            if name == "session-home-relay" || name == "session-home-tasks-button" {
                model.relays = true; model.sessionsOpen = true; model.picked = "h"
                if name == "session-home-tasks-button" { model.remindersKnown = true; model.tasks = ["Book the dentist", "Send the release notes to Marta"] }
                model.lines = [DeviceLine(user: true, text: "What is running now?", lenses: ""),
                               DeviceLine(user: false, text: "Three sessions: **Fix the login redirect** is done, the release notes are being written, shop-api is idle.", lenses: "")]
                model.relay(to: model.sessions[1])
                model.writing = "Run the tests again and tell me what fails."
            }
            // Lenses in the home session's conversation: English and Software engineer chosen;
            // a message they rewrote shows their tag, and a tap on it what was written. Then
            // what they made of the next one, before it is sent; and when they could not run.
            if name.hasPrefix("session-home-lens") {
                model.relays = true; model.lensesOffered = true; model.sessionsOpen = true; model.picked = "h"
                model.lenses = LensPair(language: "en", expert: "software")
                model.lines = [DeviceLine(user: true, text: "Fix the post-login redirect bug: after signing in, users land on the start page instead of the page they came from.", lenses: "English · Software engineer"),
                               DeviceLine(user: false, text: "Handed to **Fix the login redirect** as a request; it reports back here.", lenses: "")]
                model.originals[EyesModel.originalKey(model.lines[0].text)] = "arregla el login que manda a la gente al inicio"
                let written = "quiero que arregles el bug del login que no redirect bien despues de iniciar sesion"
                if name == "session-home-lenses" { model.writing = written; model.writingSpoken = true; model.originalShown = 0 }
                if name == "session-home-lens-preview" {
                    model.lensPreview = LensPreview(session: "h", original: written, language: "I want you to fix the login bug where it doesn't redirect properly after signing in.",
                                                    last: "Fix the post-login redirect bug.\n\n- After a successful sign-in, the user is not sent back to the page they came from.\n- Find where the redirect target is set and read after authentication, and fix it.\n- Done when signing in returns the user to the original page, with a test covering it.",
                                                    lenses: model.lenses)
                }
                if name == "session-home-lens-failed" { model.lensPreview = LensPreview(session: "h", original: written, lenses: model.lenses, error: "it took longer than 60 s") }
            }
            // The home session's terminal, on a Mac that runs it in one: Claude Code as it shows
            // itself there (made up), the keys its menus need, and the writing box.
            if name == "session-home-terminal" {
                model.relays = true; model.homeTerminal = true; model.showTerminal = true; model.sessionsOpen = true; model.picked = "h"
                model.sessions[0].status = "idle"; model.sessions[0].agents = 0
                // The size the phone's room makes it (the Mac's view is closed).
                model.terminal.pretend(pretendHomeScreen(cols: 46), cols: 46, rows: 22)
            }
            // A session finished while another one's conversation is open: the notice passes
            // at the top, away from the writing box.
            if name == "session-toast" {
                model.sessionsOpen = true; model.picked = "c"; model.lines = said; model.writing = "Run the tests again and tell me what fails."
                model.toast = Toast(id: "t", kind: "done", title: "Fix the login redirect finished", text: "shop · feature/login · Opus 5.5", session: "a")
            }
            if name == "session-write" { model.picked = "a"; model.lines = said; model.writing = "Run the tests again and tell me what fails."; model.toldNote = "Sent to Fix the login redirect" }
            // Said with the Talk button: the words are read, not edited, until they are tapped.
            if name == "session-spoken" { model.picked = "a"; model.lines = said; model.writing = "Run the tests again and tell me what fails."; model.writingSpoken = true }
            if name == "session-talking" { model.picked = "a"; model.lines = said; model.talking = true; model.talkWords = "and then run the tests" }
            // Claude works there and asks something: the phone still writes and talks; what it
            // sends waits on the Mac until Claude is idle.
            if name == "session-busy" {
                model.picked = "b"
                model.lines = [DeviceLine(user: true, text: "Write the release notes for 0.17.", lenses: ""), DeviceLine(user: false, text: "Reading the commits since 0.16.0.", lenses: "")]
                model.toldNote = "Claude is working in Write the release notes: it goes once Claude is idle"
            }
        case "question-speaking":
            model.asks = [ask("a", .question, [which])]
            model.answering = true; model.talking = true; model.talkWords = "the server one, and tell me"
        case "question-heard":
            model.asks = [ask("a", .question, [which])]
            model.draft.heard = "The server one, and tell me when the tests pass."
        // The home session's reminders and tasks: the next one under its card (and one that rang
        // passing at the top), an alarm's card that stays, and its open tasks.
        case "home-reminder", "alarm", "home-tasks":
            let at = (model.pretendTime ?? Date()).timeIntervalSince1970
            model.names = ["Jarvis", "claudito"]; model.homeName = "Jarvis"; model.remindersKnown = true
            model.sessions = [
                DeviceSession(id: "h", title: "Jarvis", line: "home · Opus 5.5", status: "idle", whyNot: "", chosen: false, waiting: false, since: at - 600, agents: 0, home: true, asks: []),
                DeviceSession(id: "a", title: "Fix the login redirect", line: "shop · feature/login · Opus 5.5", status: "busy", whyNot: "", chosen: false, waiting: false, since: at - 300, agents: 0, home: false, asks: []),
                DeviceSession(id: "c", title: "shop-api", line: "shop-api · main", status: "idle", whyNot: "", chosen: false, waiting: false, since: at - 240, agents: 0, home: false, asks: [])]
            model.nextReminder = "Call the bakery about the cake"; model.nextReminderAt = at + 2 * 3600 + 19 * 60
            model.tasks = ["Review the **login redirect** fix once the tests pass", "Book the dentist", "Send the release notes to Marta"]
            if name == "home-reminder" {
                model.toast = Toast(id: "t", kind: "reminder", title: "Reminder", text: "Stretch your legs and refill the water bottle", session: "h")
            }
            if name == "alarm" {
                model.ringing = [DeviceReminder(id: "r4", text: "Leave for the dentist (Calle Mayor 12)", alarm: true, rang: at - 60, missed: "missed at today 08:30")]
            }
        case "home", "home-sessions", "home-session-first", "home-session-off", "toast":
            // The home screen: what waits for an answer, and what each session is doing.
            let at = (model.pretendTime ?? Date()).timeIntervalSince1970
            model.sessions = [
                DeviceSession(id: "b", title: "Write the release notes", line: "claude-droid · main · Opus 5.5", status: "busy", whyNot: "", chosen: false, waiting: false, since: at - 40, agents: 0, home: false, asks: []),
                DeviceSession(id: "a", title: "Fix the login redirect", line: "shop · feature/login · Opus 5.5", status: "busy", whyNot: "", chosen: name == "home", waiting: name == "home", since: at - 300, agents: 0, home: false, asks: []),
                DeviceSession(id: "c", title: "shop-api", line: "shop-api · main", status: "idle", whyNot: "", chosen: false, waiting: false, since: at - 240, agents: 0, home: false, asks: []),
                DeviceSession(id: "d", title: "Render farm scripts", line: "Mac mini · render · main", status: "busy", whyNot: "", chosen: false, waiting: false, since: at - 20, agents: 2, home: false, asks: [])]
            // The Mac keeps a home session: on its own card at the top, and Talk goes to it.
            // Switched on, but not running (the Mac is starting it): its card says so.
            // Claude finished in a session: a passing notice over the home screen, not a card
            // that takes it; a tap opens that session.
            if name == "toast" {
                model.sessions[1].status = "idle"; model.sessions[1].since = at - 2
                model.toast = Toast(id: "t", kind: "done", title: "Fix the login redirect finished", text: "shop · feature/login · Opus 5.5", session: "a")
            }
            if name == "home-session-off" { model.names = ["Jarvis", "claudito"]; model.homeName = "Jarvis" }
            if name == "home-session-first" {
                model.names = ["Jarvis", "claudito"]; model.homeName = "Jarvis"
                model.sessions.append(DeviceSession(id: "h", title: "Jarvis", line: "home · Opus 5.5", status: "idle", whyNot: "", chosen: false, waiting: false, since: at - 600, agents: 0, home: true, asks: []))
            }
            if name == "home" {
                model.asks = [ask("q", .question, [which]),
                              AskItem(id: "p", kind: .permission, pid: 1, place: "render", questions: [], tool: "Bash", detail: "make deploy",
                                      session: SessionLabel(title: "Render farm scripts", cwd: "/Users/me/render", line: "Mac mini · render · main", branch: "main"), remote: true)]
                model.sessions[3].waiting = true
                // Which session each waits in, as the Mac tells it.
                model.sessions[1].asks = ["q"]; model.sessions[3].asks = ["p"]
                model.asksAside = true
            }
        case "attention", "attention-answer", "attention-empty", "version-banner", "attention-reports", "attention-report-open":
            // The Attention screen: every session of the Mac and of the Mac mini paired with
            // it, in three groups; what waits answered right there.
            let at = (model.pretendTime ?? Date()).timeIntervalSince1970
            model.attentionOpen = name != "version-banner"
            if name == "attention-empty" { break }
            model.homeName = "Jarvis"
            model.sessions = [
                DeviceSession(id: "h", title: "Jarvis", line: "home · Opus 5.5", status: "idle", whyNot: "", chosen: false, waiting: false, since: at - 600, agents: 0, home: true, asks: []),
                DeviceSession(id: "a", title: "Fix the login redirect", line: "shop · feature/login · Opus 5.5", status: "busy", whyNot: "", chosen: false, waiting: true, since: at - 300, agents: 0, home: false, asks: ["q"]),
                DeviceSession(id: "b", title: "Write the release notes", line: "claude-droid · main · Opus 5.5", status: "busy", whyNot: "", chosen: false, waiting: false, since: at - 40, agents: 0, home: false, asks: []),
                DeviceSession(id: "d", title: "Render farm scripts", line: "Mac mini · render · main", status: "busy", whyNot: "", chosen: false, waiting: true, since: at - 20, agents: 2, home: false, asks: ["p"]),
                DeviceSession(id: "c", title: "shop-api", line: "shop-api · main", status: "idle", whyNot: "", chosen: false, waiting: false, since: at - 240, agents: 0, home: false, asks: [])]
            model.asks = [ask("q", .question, [which]),
                          AskItem(id: "p", kind: .permission, pid: 1, place: "render", questions: [], tool: "Bash", detail: "make deploy",
                                  session: SessionLabel(title: "Render farm scripts", cwd: "/Users/me/render", line: "Mac mini · render · main", branch: "main"), remote: true)]
            model.asksAside = true
            if name == "attention-answer" { model.opened = "p"; model.asksAside = false; model.attentionAsk = "p" }
            if name == "version-banner" { model.macBanner = deviceVersionBanner(protocol: deviceProtocol() + 1) }
            // Each session's last report under its row, with what it is on; a tap shows it whole.
            if name.hasPrefix("attention-report") {
                model.sessions[1].report = SessionReport(line: "Needs the staging password to test the redirect", at: at - 720, state: "blocked",
                                                         text: "Needs the staging password to test the redirect.\n\n- Done: the redirect now waits for the session to be saved.\n- Open: can't log in to staging without the password.\n- Next: paste it in the session, or test on a local copy.",
                                                         request: "Fix the redirect after login")
                model.sessions[2].report = SessionReport(line: "", at: 0, state: "", text: "", request: "Write the release notes for 0.20")
                model.sessions[4].report = SessionReport(line: "All 214 tests pass on main", at: at - 3 * 3600, state: "done",
                                                         text: "All 214 tests pass on main.\n\nState: done\nNext: tag the release.", request: "Run the API tests")
                if name == "attention-report-open" { model.reportsOpen = ["/a"] }
            }
        case "watched": model.watched = true
        case "watched-question": model.watched = true; model.asks = [ask("a", .question, [which])]
        default: return nil
        }
        return model
    }

    static func bitmap(_ name: String) -> NSBitmapImageRep? {
        guard let model = model(name) else { return nil }
        // A sheet is not drawn into a picture: the sessions are drawn as the sheet's own view.
        let content: AnyView = name.hasPrefix("session") ? AnyView(SessionsSheet(model: model))
            : name == "home-tasks" ? AnyView(TasksSheet(model: model)) : AnyView(EyesView(model: model))
        // The smallest phone (iPhone SE: 375 by 667, less the status bar), and large text.
        let (width, height): (CGFloat, CGFloat) = name.hasSuffix("-small") ? (375, 647) : (390, 760)
        // The Mac draws no larger text for a larger Dynamic Type size: it is told the size (the
        // card's choices follow it), and the screen is drawn smaller and enlarged as the largest
        // text without the accessibility sizes (xxxLarge: 23 points for 17) would make it.
        let large: CGFloat = 23.0 / 17.0
        let sized = name.hasSuffix("-large")
            ? AnyView(content.dynamicTypeSize(.xxxLarge).frame(width: width / large, height: height / large).scaleEffect(large))
            : content
        let view = NSHostingView(rootView: sized.frame(width: width, height: height))
        view.frame = NSRect(x: 0, y: 0, width: width, height: height)
        view.appearance = NSAppearance(named: .darkAqua)
        let window = NSWindow(contentRect: view.frame, styleMask: [.borderless], backing: .buffered, defer: true)
        window.contentView = view
        view.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.3))
        guard let image = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { return nil }
        view.cacheDisplay(in: view.bounds, to: image)
        return image
    }

    /// `name`: one of `names`, or "all" with a folder for `file`.
    static func draw(_ name: String, to file: String) -> Bool {
        _ = NSApplication.shared
        if name == "all" {
            try? FileManager.default.createDirectory(atPath: file, withIntermediateDirectories: true)
            return names.allSatisfy { draw($0, to: "\(file)/eyes-\($0).png") }
        }
        guard let data = bitmap(name)?.representation(using: .png, properties: [:]) else { print("no such picture: \(name) (there are: \(names.joined(separator: ", ")))"); return false }
        return (try? data.write(to: URL(fileURLWithPath: file))) != nil
    }

    /// A picture made here, as a JPEG: what the pretend camera hands over.
    static func jpeg() -> Data? {
        _ = NSApplication.shared
        return bitmap("shown")?.representation(using: .jpeg, properties: [.compressionFactor: 0.7])
    }
}

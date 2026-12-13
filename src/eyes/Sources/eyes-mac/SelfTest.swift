import CoreGraphics
import EyesKit
import Foundation

/// The parts of the phone app that are sums and words, checked without a phone, a camera
/// or a microphone: where a person is from the box around them, whom to follow, and
/// whether a name or "stop" was said, and what goes ahead of a Talk recording.
enum SelfTest {
    static func run() -> Bool {
        var failed = 0
        func expect(_ what: String, _ ok: Bool) { if !ok { failed += 1; print("FAIL: \(what)") } }
        func near(_ a: Float, _ b: Float, _ within: Float) -> Bool { abs(a - b) <= within }

        // A person in the middle is straight ahead; at the edge, half the field of view off.
        let ahead = PersonFinder.target(box: CGRect(x: 0.4, y: 0.2, width: 0.2, height: 0.6), across: 60, upward: 47)
        expect("ahead is 0 degrees", near(ahead.bearing, 0, 0.01))
        let right = PersonFinder.target(box: CGRect(x: 0.9, y: 0.2, width: 0.2, height: 0.6), across: 60, upward: 47)
        expect("the right edge is half the field of view to the right", near(right.bearing, 30, 0.1))
        let left = PersonFinder.target(box: CGRect(x: 0.15, y: 0.2, width: 0.2, height: 0.6), across: 60, upward: 47)
        expect("left of the middle is negative", left.bearing < -10 && left.bearing > -20)
        // A 1.7 m person filling 60 % of a 47 degree picture stands about 3.3 m away; twice
        // as large in the picture, half as far.
        expect("the distance from the height", near(ahead.distance, 1.7 / (2 * tan(47 * .pi / 360) * 0.6), 0.01) && near(ahead.distance, 3.26, 0.05))
        let closer = PersonFinder.target(box: CGRect(x: 0.4, y: 0.03, width: 0.2, height: 0.9), across: 60, upward: 47)
        expect("larger in the picture is nearer", closer.distance < ahead.distance && closer.distance > 0)
        // Cut off at the top or the bottom, the height tells nothing: the distance is not known.
        let cut = PersonFinder.target(box: CGRect(x: 0.4, y: 0.0, width: 0.2, height: 1.0), across: 60, upward: 47)
        expect("a person cut off has no distance", cut.distance == 0)
        let speck = PersonFinder.target(box: CGRect(x: 0.4, y: 0.5, width: 0.01, height: 0.02), across: 60, upward: 47)
        expect("a speck has no distance", speck.distance == 0)

        // Whom to follow: the first time the largest; afterwards the one nearest to where
        // the person was, not whoever walks through.
        let small = CGRect(x: 0.1, y: 0.3, width: 0.1, height: 0.3), large = CGRect(x: 0.6, y: 0.1, width: 0.25, height: 0.8)
        expect("the largest the first time", PersonFinder.choose([small, large], last: nil) == large)
        expect("the nearest to the last place afterwards", PersonFinder.choose([small, large], last: 0.2) == small)
        expect("nobody is nobody", PersonFinder.choose([], last: 0.5) == nil)

        // The name, in the last words, whatever the capitals and accents; whole words only.
        let names = ["claudito", "clato"]
        expect("the name at the end", Listening.hasName("Hey Claudito", names: names))
        expect("the name with what follows", Listening.hasName("claudito, run the tests", names: names))
        expect("an accent does not hide it", Listening.hasName("oye Claudíto", names: names))
        expect("the second name", Listening.hasName("Clato.", names: names))
        expect("no name, no call", !Listening.hasName("run the tests again", names: names))
        expect("a name long ago is not a call", !Listening.hasName("claudito one two three four five six seven", names: names))
        expect("part of a word is not the name", !Listening.hasName("the clatonic scale", names: names))
        expect("stop is heard", Listening.hasName("stop", names: Listening.stopWords) && Listening.hasName("¡Para!", names: Listening.stopWords))
        expect("stop inside a word is not", !Listening.hasName("a stopwatch", names: Listening.stopWords) && !Listening.hasName("in parallel", names: Listening.stopWords))

        // The Talk button takes the half second before it was pressed along: the first word
        // is often said as the finger comes down.
        let heard = (0..<20_000).map(Float.init)
        expect("half a second before the press goes with it", Listening.preRoll(of: heard) == Array(heard[12_000...]))
        expect("less than that: all of it", Listening.preRoll(of: Array(heard[..<3000])).count == 3000)

        print(failed == 0 ? "PASS 21 sums and words" : "FAILED \(failed)")
        return failed == 0
    }
}

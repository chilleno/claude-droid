// make-icon — draws the Droid Eyes app icon and writes it as an asset catalog for Xcode.
//
//   swift make-icon.swift OUT.xcassets
//
// The picture is drawn in code so the repository ships no binary art. It is the same small
// dome-headed robot as on the Droid Ears icon, on the same blue; where that one has sound
// bars (what it hears), this one has a camera's eye and the corners of a viewfinder (what
// it sees). An iPhone icon fills the whole square and has no transparency: iOS rounds the
// corners itself.

import AppKit
import ImageIO
import UniformTypeIdentifiers

func draw(size: Int) -> CGImage {
    let context = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                            space: CGColorSpace(name: CGColorSpace.sRGB)!,
                            bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    let s = CGFloat(size) / 1024   // everything below is laid out on a 1024 grid
    func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) -> NSRect {
        NSRect(x: x * s, y: y * s, width: w * s, height: h * s)
    }
    func color(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> NSColor {
        NSColor(srgbRed: r / 255, green: g / 255, blue: b / 255, alpha: a)
    }

    // The whole square, in the blue of the Droid Ears tile.
    NSGradient(starting: color(58, 134, 255), ending: color(18, 44, 120))!.draw(in: rect(0, 0, 1024, 1024), angle: -90)

    // Body: a white dome on a short neck band.
    let dome = NSBezierPath()
    dome.move(to: NSPoint(x: 232 * s, y: 420 * s))
    dome.appendArc(withCenter: NSPoint(x: 512 * s, y: 420 * s), radius: 280 * s, startAngle: 180, endAngle: 0,
                   clockwise: true)
    dome.close()
    color(255, 255, 255).setFill()
    dome.fill()
    color(214, 226, 247).setFill()
    NSBezierPath(roundedRect: rect(232, 334, 560, 68), xRadius: 24 * s, yRadius: 24 * s).fill()

    // The eye, grown into a camera's: a dark barrel, a ring of glass, the pupil, a glint.
    color(18, 44, 120).setFill()
    NSBezierPath(ovalIn: rect(402, 440, 220, 220)).fill()
    color(92, 200, 255).setFill()
    NSBezierPath(ovalIn: rect(436, 474, 152, 152)).fill()
    color(18, 44, 120).setFill()
    NSBezierPath(ovalIn: rect(474, 512, 76, 76)).fill()
    color(255, 255, 255, 0.9).setFill()
    NSBezierPath(ovalIn: rect(540, 578, 34, 34)).fill()

    // What it sees: the four corners of a viewfinder around it.
    color(140, 222, 255).setStroke()
    let reach: CGFloat = 120
    for (x, y, dx, dy) in [(150, 874, 1, -1), (874, 874, -1, -1), (150, 150, 1, 1), (874, 150, -1, 1)] as [(CGFloat, CGFloat, CGFloat, CGFloat)] {
        let corner = NSBezierPath()
        corner.lineWidth = 40 * s
        corner.lineCapStyle = .round
        corner.lineJoinStyle = .round
        corner.move(to: NSPoint(x: (x + dx * reach) * s, y: y * s))
        corner.line(to: NSPoint(x: x * s, y: y * s))
        corner.line(to: NSPoint(x: x * s, y: (y + dy * reach) * s))
        corner.stroke()
    }
    NSGraphicsContext.restoreGraphicsState()
    return context.makeImage()!
}

guard CommandLine.arguments.count == 2 else {
    print("usage: swift make-icon.swift OUT.xcassets")
    exit(64)
}
let catalog = URL(fileURLWithPath: CommandLine.arguments[1])
let set = catalog.appendingPathComponent("AppIcon.appiconset")
try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
try #"{"info":{"author":"xcode","version":1}}"#.write(to: catalog.appendingPathComponent("Contents.json"), atomically: true, encoding: .utf8)
try #"{"images":[{"filename":"icon-1024.png","idiom":"universal","platform":"ios","size":"1024x1024"}],"info":{"author":"xcode","version":1}}"#
    .write(to: set.appendingPathComponent("Contents.json"), atomically: true, encoding: .utf8)
let file = set.appendingPathComponent("icon-1024.png")
guard let destination = CGImageDestinationCreateWithURL(file as CFURL, UTType.png.identifier as CFString, 1, nil) else {
    print("FAILED: could not write \(file.path)")
    exit(1)
}
CGImageDestinationAddImage(destination, draw(size: 1024), nil)
guard CGImageDestinationFinalize(destination) else {
    print("FAILED: could not write \(file.path)")
    exit(1)
}
print("ICON_OK \(catalog.path)")

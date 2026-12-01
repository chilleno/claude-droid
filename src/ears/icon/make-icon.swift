// make-icon — draws the Droid Ears app icon and writes it as an .iconset folder.
//
//   swift make-icon.swift OUT.iconset        then: iconutil -c icns OUT.iconset
//
// The picture is drawn in code so the plugin ships no binary art: a rounded blue tile, a
// small dome-headed robot with one eye, and sound bars where its mouth would be.

import AppKit

func draw(size: Int) -> NSBitmapImageRep {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
                               bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                               colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let s = CGFloat(size) / 1024   // everything below is laid out on a 1024 grid
    func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) -> NSRect {
        NSRect(x: x * s, y: y * s, width: w * s, height: h * s)
    }
    func color(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> NSColor {
        NSColor(deviceRed: r / 255, green: g / 255, blue: b / 255, alpha: a)
    }

    // The tile: macOS icons leave a margin and have rounded corners.
    let tile = NSBezierPath(roundedRect: rect(100, 100, 824, 824), xRadius: 185 * s, yRadius: 185 * s)
    NSGradient(starting: color(58, 134, 255), ending: color(18, 44, 120))!.draw(in: tile, angle: -90)

    // Body: a white dome on a short neck band.
    let dome = NSBezierPath()
    dome.move(to: NSPoint(x: 262 * s, y: 470 * s))
    dome.appendArc(withCenter: NSPoint(x: 512 * s, y: 470 * s), radius: 250 * s, startAngle: 180, endAngle: 0,
                   clockwise: true)
    dome.close()
    color(255, 255, 255).setFill()
    dome.fill()
    let band = NSBezierPath(roundedRect: rect(262, 392, 500, 62), xRadius: 22 * s, yRadius: 22 * s)
    color(214, 226, 247).setFill()
    band.fill()

    // The eye.
    color(18, 44, 120).setFill()
    NSBezierPath(ovalIn: rect(432, 520, 160, 160)).fill()
    color(92, 200, 255).setFill()
    NSBezierPath(ovalIn: rect(466, 554, 92, 92)).fill()
    color(255, 255, 255, 0.9).setFill()
    NSBezierPath(ovalIn: rect(516, 604, 30, 30)).fill()

    // What it hears: five sound bars under the dome.
    let heights: [CGFloat] = [70, 130, 180, 110, 60]
    color(140, 222, 255).setFill()
    for (i, h) in heights.enumerated() {
        let x = 322 + CGFloat(i) * 84
        NSBezierPath(roundedRect: rect(x, 285 - h / 2, 44, h), xRadius: 22 * s, yRadius: 22 * s).fill()
    }
    NSGraphicsContext.restoreGraphicsState()
    return rep
}

guard CommandLine.arguments.count == 2 else {
    print("usage: swift make-icon.swift OUT.iconset")
    exit(64)
}
let out = URL(fileURLWithPath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
for (points, scale) in [(16, 1), (16, 2), (32, 1), (32, 2), (128, 1), (128, 2), (256, 1), (256, 2), (512, 1), (512, 2)] {
    let name = "icon_\(points)x\(points)" + (scale == 2 ? "@2x" : "") + ".png"
    let data = draw(size: points * scale).representation(using: .png, properties: [:])!
    try data.write(to: out.appendingPathComponent(name))
}
print("ICON_OK \(out.path)")

import CoreGraphics
import CoreImage
import CoreVideo
import Foundation
import ImageIO

/// What the camera sees, made small enough to send five times a second: upright, 320
/// points on its long side, a JPEG that fits one message (about 10 to 20 kB).
enum SmallPicture {
    static func jpeg(_ picture: CVPixelBuffer, orientation: CGImagePropertyOrientation, with drawing: CIContext) -> Data? {
        let upright = CIImage(cvPixelBuffer: picture).oriented(orientation)
        let scale = 320 / max(upright.extent.width, upright.extent.height)
        let shrunk = upright.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
        guard let space = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
        let quality = CIImageRepresentationOption(rawValue: kCGImageDestinationLossyCompressionQuality as String)
        for amount in [0.5, 0.3, 0.15] {
            if let data = drawing.jpegRepresentation(of: shrunk, colorSpace: space, options: [quality: amount]), data.count <= 24_000 { return data }
        }
        return nil
    }
}

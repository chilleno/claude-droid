import AVFoundation
import CoreGraphics
import CoreImage
import Foundation
import Vision
#if os(iOS)
import ARKit
import CoreMotion
#endif

/// While following: finds the person in what the camera sees and says where they are, ten
/// times a second. The pictures are looked at here, on the device, and never leave it:
/// what goes out is numbers. On an iPhone it also says where the phone is and how far it
/// leans (ARKit), so the droid knows how it moved and when it tips.
public final class PersonFinder: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    /// bearing (degrees, right is positive), distance (metres, 0: not known), sure (0 to 1).
    var onTarget: (Float, Float, Float) -> Void = { _, _, _ in }
    /// x, y (metres from where it started), heading and tilt (degrees).
    var onPose: (Float, Float, Float, Float) -> Void = { _, _, _, _ in }

    /// While the Mac's window is open: a small picture of what is seen, five times a
    /// second, with the box around the person followed (from the top left, 0 to 1).
    var onView: (Data, [Float]) -> Void = { _, _ in }
    var watched = false
    private var lastView = Date.distantPast
    private let drawing = CIContext()

    private let queue = DispatchQueue(label: "eyes.finder")
    private var running = false
    private var lastLook = Date.distantPast
    private var lastPose = Date.distantPast
    /// Where the person was last, in the picture (0 to 1 across): the one nearest to that is
    /// followed, not whoever walks through.
    private var lastCentre: CGFloat?
    private var session: AVCaptureSession?
    #if os(iOS)
    private var world: ARSession?
    #endif

    public override init() { super.init() }

    // MARK: the sums (no camera needed)

    /// How tall a standing person is taken to be, in metres.
    static let personHeight: Float = 1.7

    /// Where a person is, from the box found around them. `box`: in the upright picture,
    /// 0 to 1, origin at the bottom left (as Vision gives it). `across` and `upward`: the
    /// camera's field of view in degrees, across and up the upright picture.
    public static func target(box: CGRect, across: Float, upward: Float) -> (bearing: Float, distance: Float) {
        let half = tan(across * .pi / 360)
        let bearing = atan(Float(box.midX - 0.5) * 2 * half) * 180 / .pi
        // The whole person must be in the picture for their height to tell the distance:
        // cut off at the top or the bottom, the box says less than there is.
        let whole = box.minY > 0.02 && box.maxY < 0.98
        let height = Float(box.height)
        let distance = whole && height > 0.05 ? personHeight / (2 * tan(upward * .pi / 360) * height) : 0
        return (bearing, distance)
    }

    /// Of the people found, the one to follow: the one nearest to where the person was
    /// last; the first time, the largest.
    public static func choose(_ boxes: [CGRect], last: CGFloat?) -> CGRect? {
        guard let last else { return boxes.max { $0.width * $0.height < $1.width * $1.height } }
        return boxes.min { abs($0.midX - last) < abs($1.midX - last) }
    }

    // MARK: looking

    public func start() {
        queue.async { [self] in
            guard !running else { return }
            running = true
            lastCentre = nil
            #if os(iOS)
            DispatchQueue.main.async { self.startWorld() }
            #else
            startCamera()
            #endif
        }
    }

    public func stop() {
        queue.async { [self] in
            guard running else { return }
            running = false
            session?.stopRunning(); session = nil
            #if os(iOS)
            DispatchQueue.main.async { self.world?.pause(); self.world = nil }
            #endif
        }
    }

    /// Find the people in one picture and say where the one followed is.
    private func look(_ picture: CVPixelBuffer, orientation: CGImagePropertyOrientation, across: Float, upward: Float) {
        guard running, Date().timeIntervalSince(lastLook) >= 0.09 else { return }
        lastLook = Date()
        let request = VNDetectHumanRectanglesRequest()
        request.upperBodyOnly = false
        try? VNImageRequestHandler(cvPixelBuffer: picture, orientation: orientation).perform([request])
        let people = (request.results ?? []).filter { $0.confidence > 0.3 }
        let found = PersonFinder.choose(people.map(\.boundingBox), last: lastCentre)
        if watched, Date().timeIntervalSince(lastView) >= 0.2 {
            lastView = Date()
            // Vision counts from the bottom left; a picture is drawn from the top left.
            let person: [Float] = found.map { [Float($0.minX), Float(1 - $0.maxY), Float($0.width), Float($0.height)] } ?? []
            if let small = small(picture, orientation: orientation) { DispatchQueue.main.async { self.onView(small, person) } }
        }
        guard let chosen = found,
              let sure = people.first(where: { $0.boundingBox == chosen })?.confidence else {
            DispatchQueue.main.async { self.onTarget(0, 0, 0) }
            return
        }
        lastCentre = chosen.midX
        let (bearing, distance) = PersonFinder.target(box: chosen, across: across, upward: upward)
        DispatchQueue.main.async { self.onTarget(bearing, distance, sure) }
    }

    /// The picture upright, 320 points on its long side, as a JPEG small enough for one
    /// message (about 10 to 20 kB).
    private func small(_ picture: CVPixelBuffer, orientation: CGImagePropertyOrientation) -> Data? {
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

    // MARK: a Mac's camera (the pretend phone): no ARKit, so no position

    private func startCamera() {
        AVCaptureDevice.requestAccess(for: .video) { [self] allowed in
            queue.async { [self] in
                guard allowed, running, let device = AVCaptureDevice.default(for: .video), let input = try? AVCaptureDeviceInput(device: device) else { running = false; return }
                let session = AVCaptureSession()
                session.sessionPreset = .vga640x480
                let output = AVCaptureVideoDataOutput()
                output.alwaysDiscardsLateVideoFrames = true
                output.setSampleBufferDelegate(self, queue: queue)
                guard session.canAddInput(input), session.canAddOutput(output) else { running = false; return }
                session.addInput(input); session.addOutput(output)
                self.session = session
                session.startRunning()
            }
        }
    }

    public func captureOutput(_ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        guard let picture = CMSampleBufferGetImageBuffer(sampleBuffer) else { return }
        // A Mac's camera lies on its side for nobody: the picture is upright as it comes.
        look(picture, orientation: .up, across: 60, upward: 47)
    }
}

#if os(iOS)
// MARK: an iPhone: ARKit gives the pictures, and where the phone is

extension PersonFinder: ARSessionDelegate {
    private func startWorld() {
        guard ARWorldTrackingConfiguration.isSupported else { return }
        let session = ARSession()
        session.delegate = self
        session.delegateQueue = queue
        let configuration = ARWorldTrackingConfiguration()
        configuration.worldAlignment = .gravity
        session.run(configuration)
        world = session
    }

    public func session(_ session: ARSession, didUpdate frame: ARFrame) {
        let camera = frame.camera
        // The phone stands upright on the droid, so the picture (which the camera gives on
        // its side) is turned, and its long side is up.
        let size = camera.imageResolution
        let (fx, fy) = (camera.intrinsics[0][0], camera.intrinsics[1][1])
        let long = 2 * atan(Float(size.width) / (2 * fx)) * 180 / .pi
        let short = 2 * atan(Float(size.height) / (2 * fy)) * 180 / .pi
        look(frame.capturedImage, orientation: .right, across: short, upward: long)
        // Where it is on the floor, which way it points, how far it leans from upright:
        // ten times a second is plenty.
        guard Date().timeIntervalSince(lastPose) >= 0.1 else { return }
        lastPose = Date()
        let t = camera.transform
        let forward = simd_float3(-t.columns.2.x, -t.columns.2.y, -t.columns.2.z)
        let heading = atan2(forward.x, -forward.z) * 180 / .pi
        // Upright: the phone's long side (its y axis) points up, against gravity.
        let up = simd_float3(t.columns.1.x, t.columns.1.y, t.columns.1.z)
        let tilt = acos(max(-1, min(1, up.y))) * 180 / .pi
        let (x, y) = (t.columns.3.x, -t.columns.3.z)
        DispatchQueue.main.async { self.onPose(x, y, heading, tilt) }
    }
}
#endif

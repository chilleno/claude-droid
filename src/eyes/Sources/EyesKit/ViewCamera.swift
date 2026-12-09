import AVFoundation
import CoreImage
import Foundation

/// While the Mac watches and the droid does not follow: what the front camera sees, as a
/// small picture five times a second. The front one, because a phone on a stand has its
/// back against the stand or the wall. Opened when watching starts, closed when it stops;
/// it finds nobody and measures nothing (that is the person finder's, while following).
/// Pictures only leave through `onView`; this class takes none in.
open class ViewCamera: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    public var onView: (Data) -> Void = { _ in }
    private let queue = DispatchQueue(label: "eyes.view")
    private var session: AVCaptureSession?
    private var wanted = false
    private var last = Date.distantPast
    private let drawing = CIContext()
    /// Says how far the picture must be turned to stand upright, however the phone stands.
    private var level: AVCaptureDevice.RotationCoordinator?

    public override init() { super.init() }

    open func start() {
        queue.async { [self] in
            guard !wanted else { return }
            wanted = true
            AVCaptureDevice.requestAccess(for: .video) { [self] allowed in queue.async { [self] in if allowed { open() } } }
        }
    }

    /// Closed before this returns: whoever needs the camera next finds it free.
    open func stop() {
        queue.sync {
            wanted = false
            session?.stopRunning()
            session = nil
            level = nil
        }
    }

    private func open() {
        guard wanted, session == nil, let device = Camera.device("front"), let input = try? AVCaptureDeviceInput(device: device) else { return }
        let session = AVCaptureSession()
        session.sessionPreset = .vga640x480
        let output = AVCaptureVideoDataOutput()
        output.alwaysDiscardsLateVideoFrames = true
        output.setSampleBufferDelegate(self, queue: queue)
        guard session.canAddInput(input), session.canAddOutput(output) else { return }
        session.addInput(input)
        session.addOutput(output)
        // As it is, not as in a mirror: what is on the left of the room is on the left.
        if let connection = output.connection(with: .video), connection.isVideoMirroringSupported {
            connection.automaticallyAdjustsVideoMirroring = false
            connection.isVideoMirrored = false
        }
        level = AVCaptureDevice.RotationCoordinator(device: device, previewLayer: nil)
        self.session = session
        session.startRunning()
    }

    public func captureOutput(_ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        // The camera turns the pictures itself, so that they come upright from here on.
        if let angle = level?.videoRotationAngleForHorizonLevelCapture, connection.videoRotationAngle != angle, connection.isVideoRotationAngleSupported(angle) {
            connection.videoRotationAngle = angle
            return
        }
        guard wanted, Date().timeIntervalSince(last) >= 0.2, let picture = CMSampleBufferGetImageBuffer(sampleBuffer) else { return }
        last = Date()
        if let small = SmallPicture.jpeg(picture, orientation: .up, with: drawing) { DispatchQueue.main.async { self.onView(small) } }
    }
}

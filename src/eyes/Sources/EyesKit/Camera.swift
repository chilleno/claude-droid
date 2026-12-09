import AVFoundation
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// Takes one photo when asked, and nothing otherwise: the camera is opened for the photo
/// and closed after it.
open class Camera: NSObject, AVCapturePhotoCaptureDelegate {
    private let queue = DispatchQueue(label: "eyes.camera")
    private var session: AVCaptureSession?
    private var done: ((Data?, String?) -> Void)?

    public override init() { super.init() }

    /// Ask for the camera when it was never asked for. Nothing is opened.
    open func askOnce() {
        if AVCaptureDevice.authorizationStatus(for: .video) == .notDetermined { AVCaptureDevice.requestAccess(for: .video) { _ in } }
    }

    /// `which`: "front" (also when nothing is said: a phone on a stand has its back against
    /// it), "back" or "wide" (the widest on the back). Answers a JPEG, or why not.
    open func take(_ which: String, _ done: @escaping (Data?, String?) -> Void) {
        AVCaptureDevice.requestAccess(for: .video) { [weak self] allowed in
            guard let self else { return }
            guard allowed else { return done(nil, "The camera is not allowed for the app (the phone's Settings › Privacy › Camera).") }
            self.queue.async { self.open(which, done) }
        }
    }

    static func device(_ which: String) -> AVCaptureDevice? {
        #if os(iOS)
        switch which {
        case "back": return AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back)
        case "wide": return AVCaptureDevice.default(.builtInUltraWideCamera, for: .video, position: .back)
            ?? AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back)
        default: return AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .front)
        }
        #else
        return AVCaptureDevice.default(for: .video)
        #endif
    }

    private func open(_ which: String, _ done: @escaping (Data?, String?) -> Void) {
        guard self.done == nil else { return done(nil, "Another photo is being taken.") }
        guard let device = Camera.device(which), let input = try? AVCaptureDeviceInput(device: device) else {
            return done(nil, "This device has no such camera.")
        }
        let session = AVCaptureSession()
        session.sessionPreset = .photo
        let output = AVCapturePhotoOutput()
        guard session.canAddInput(input), session.canAddOutput(output) else { return done(nil, "The camera could not be opened.") }
        session.addInput(input)
        session.addOutput(output)
        // Upright however the phone stands, and as it is, not as in a mirror.
        let level = AVCaptureDevice.RotationCoordinator(device: device, previewLayer: nil)
        if let connection = output.connection(with: .video) {
            let angle = level.videoRotationAngleForHorizonLevelCapture
            if connection.isVideoRotationAngleSupported(angle) { connection.videoRotationAngle = angle }
            if connection.isVideoMirroringSupported { connection.automaticallyAdjustsVideoMirroring = false; connection.isVideoMirrored = false }
        }
        self.session = session
        self.done = done
        session.startRunning()
        // A moment for the camera to settle on light and focus.
        queue.asyncAfter(deadline: .now() + 0.6) { [weak self] in
            guard let self, self.session === session else { return }
            output.capturePhoto(with: AVCapturePhotoSettings(format: [AVVideoCodecKey: AVVideoCodecType.jpeg]), delegate: self)
        }
    }

    public func photoOutput(_ output: AVCapturePhotoOutput, didFinishProcessingPhoto photo: AVCapturePhoto, error: Error?) {
        queue.async {
            self.session?.stopRunning()
            self.session = nil
            let done = self.done
            self.done = nil
            guard error == nil, let data = photo.fileDataRepresentation() else { done?(nil, "The photo could not be taken."); return }
            done?(Camera.smaller(data, longest: 1600) ?? data, nil)
        }
    }

    /// The picture no larger than `longest` on its long side, upright, as a JPEG: enough to
    /// read and see by, and a fraction of the camera's own size.
    public static func smaller(_ picture: Data, longest: Int) -> Data? {
        guard let source = CGImageSourceCreateWithData(picture as CFData, nil) else { return nil }
        let options: [CFString: Any] = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                                        kCGImageSourceThumbnailMaxPixelSize: longest]
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        let out = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(out, UTType.jpeg.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(destination, image, [kCGImageDestinationLossyCompressionQuality: 0.72] as CFDictionary)
        return CGImageDestinationFinalize(destination) ? out as Data : nil
    }
}

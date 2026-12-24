import AVFoundation
import FreefallCore
import Vision

/// One session on the built-in camera. Start only from an explicit user action.
/// The host owns permission prompts, calibration and the lifetime of the source.
public final class GazeCamera: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    private let queue = DispatchQueue(label: "freefall.gaze.camera", qos: .userInitiated)
    private let clock: SessionClock
    private let model: LocalEyeModel?
    private let landmarks = VNDetectFaceLandmarksRequest()
    private var session: AVCaptureSession?
    private var last = -Double.infinity
    private var receive: (([Double]?, Double) -> Void)?

    public init(clock: SessionClock, model: LocalEyeModel? = nil) {
        self.clock = clock
        self.model = model
    }

    /// Permission must already have been granted. Samples arrive on the main queue.
    public func start(receive: @escaping ([Double]?, Double) -> Void, unavailable: @escaping () -> Void) {
        queue.async { [self] in
            guard session == nil else { return }
            let capture = AVCaptureSession()
            let output = AVCaptureVideoDataOutput()
            guard AVCaptureDevice.authorizationStatus(for: .video) == .authorized,
                let camera = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .unspecified),
                let input = try? AVCaptureDeviceInput(device: camera), capture.canAddInput(input)
            else { return DispatchQueue.main.async { unavailable() } }
            capture.addInput(input)
            if capture.canSetSessionPreset(.hd1280x720) { capture.sessionPreset = .hd1280x720 }
            output.alwaysDiscardsLateVideoFrames = true
            output.videoSettings = [
                kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
            ]
            guard capture.canAddOutput(output) else { return DispatchQueue.main.async { unavailable() } }
            capture.addOutput(output)
            output.setSampleBufferDelegate(self, queue: queue)
            self.receive = receive
            session = capture
            capture.startRunning()
            if !capture.isRunning {
                stop()
                DispatchQueue.main.async { unavailable() }
            }
        }
    }

    public func stop() {
        queue.async { [self] in
            receive = nil
            session?.stopRunning()
            session = nil
        }
    }

    public func captureOutput(
        _ output: AVCaptureOutput, didOutput buffer: CMSampleBuffer,
        from connection: AVCaptureConnection
    ) {
        let now = clock.now()
        guard let receive, now - last >= 0.05 else { return }
        last = now
        let age = CMTimeSubtract(
            CMClockGetTime(CMClockGetHostTimeClock()),
            CMSampleBufferGetPresentationTimeStamp(buffer)
        ).seconds
        guard (0...0.42).contains(age), let image = CMSampleBufferGetImageBuffer(buffer) else {
            return DispatchQueue.main.async { receive(nil, now) }
        }
        let features = autoreleasepool { extract(image) }
        DispatchQueue.main.async { receive(features, now - age) }
    }

    private func extract(_ image: CVPixelBuffer) -> [Double]? {
        do { try VNImageRequestHandler(cvPixelBuffer: image, orientation: .up).perform([landmarks]) } catch {
            return nil
        }
        guard let faces = landmarks.results, faces.count == 1, let face = faces.first,
            let marks = face.landmarks, let l = marks.leftEye, let r = marks.rightEye,
            CVPixelBufferGetPixelFormatType(image) == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
            CVPixelBufferLockBaseAddress(image, .readOnly) == kCVReturnSuccess
        else { return nil }
        defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
        let b = face.boundingBox
        func pixel(_ p: CGPoint) -> CGPoint {
            CGPoint(
                x: (b.minX + p.x * b.width) * Double(CVPixelBufferGetWidth(image)),
                y: (1 - b.minY - p.y * b.height) * Double(CVPixelBufferGetHeight(image)))
        }
        let left = l.normalizedPoints.map(pixel)
        let right = r.normalizedPoints.map(pixel)
        guard let a = eyeFeatures(image, left, marks.leftPupil?.normalizedPoints.first.map(pixel)),
            let z = eyeFeatures(image, right, marks.rightPupil?.normalizedPoints.first.map(pixel))
        else { return nil }
        if let model {
            func center(_ eye: [CGPoint]) -> CGPoint {
                let lid = eye.sorted { $0.x < $1.x }
                return CGPoint(x: (lid[0].x + lid[lid.count - 1].x) / 2, y: (lid[0].y + lid[lid.count - 1].y) / 2)
            }
            return model.features(image, left: center(left), right: center(right))
        }
        let yaw = face.yaw?.doubleValue ?? 0
        let pitch = face.pitch?.doubleValue ?? 0
        return a + z + [yaw * 2, pitch * 2, b.midX * 5, b.midY * 5, b.width * 3]
    }
}

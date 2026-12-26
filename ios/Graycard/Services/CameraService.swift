@preconcurrency import AVFoundation
import CaptureCore
import ImageIO

/// Una foto ya reducida a números. La imagen se descarta aquí mismo.
struct RawSample: Sendable {
    let statistics: RawStatistics
    let levels: SensorLevels
    let duration: Double
    let iso: Double
    let lensPosition: Double
    let aperture: Double
}

/// Cámara principal con enfoque, apertura, ISO y exposición fijos, y solo en RAW Bayer.
actor CameraService {
    /// Infinito: a medio metro desenfoca la rejilla de píxeles y siempre es la misma posición.
    static let lensPosition: Float = 1
    /// Lado del cuadrado que se mide, respecto al lado corto de la foto.
    static let regionFraction = 0.15

    nonisolated let session = AVCaptureSession()
    private let output = AVCapturePhotoOutput()
    private var device: AVCaptureDevice?
    private var reader: PhotoReader?

    func start() async throws {
        guard device == nil else { return }
        guard await AVCaptureDevice.requestAccess(for: .video) else {
            throw MeasureError.cameraDenied
        }
        guard let camera = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back)
        else { throw MeasureError.noCamera }
        let input = try AVCaptureDeviceInput(device: camera)

        session.beginConfiguration()
        session.sessionPreset = .photo
        guard session.canAddInput(input), session.canAddOutput(output) else {
            session.commitConfiguration()
            throw MeasureError.noCamera
        }
        session.addInput(input)
        session.addOutput(output)
        output.maxPhotoQualityPrioritization = .speed
        session.commitConfiguration()
        session.startRunning()
        guard bayerFormat() != nil else { throw MeasureError.noBayerRaw }

        try camera.lockForConfiguration()
        defer { camera.unlockForConfiguration() }
        if camera.isWhiteBalanceModeSupported(.locked) {
            camera.whiteBalanceMode = .locked
        }
        if camera.isLockingFocusWithCustomLensPositionSupported {
            _ = await camera.setFocusModeLocked(lensPosition: Self.lensPosition)
        }
        device = camera
    }

    /// La exposición más larga que admite la cámara, en segundos.
    func longestExposure() throws -> Double {
        guard let device else { throw MeasureError.cameraNotReady }
        return device.activeFormat.maxExposureDuration.seconds
    }

    /// Fija la duración con el ISO al mínimo y la apertura de siempre, y espera a que la cámara la aplique.
    func setExposure(seconds: Double) async throws {
        guard let device else { throw MeasureError.cameraNotReady }
        let format = device.activeFormat
        let wanted = CMTime(seconds: seconds, preferredTimescale: 1_000_000)
        let duration = min(max(wanted, format.minExposureDuration), format.maxExposureDuration)
        try device.lockForConfiguration()
        defer { device.unlockForConfiguration() }
        if #available(iOS 27.0, *), format.minLensAperture < format.maxLensAperture {
            // Sin esto se queda la apertura que hubiera elegido el automático, distinta cada vez.
            let aperture = Aperture.within(format.minLensAperture...format.maxLensAperture)
            _ = await device.setExposureModeCustom(
                lensAperture: aperture, duration: duration, iso: format.minISO)
        } else {
            _ = await device.setExposureModeCustom(duration: duration, iso: format.minISO)
        }
    }

    func capture() async throws -> RawSample {
        guard let device, session.isRunning else { throw MeasureError.cameraNotReady }
        guard let format = bayerFormat() else { throw MeasureError.noBayerRaw }
        let settings = AVCapturePhotoSettings(rawPixelFormatType: format)
        settings.photoQualityPrioritization = .speed

        // Apple pide guardar el delegado hasta que acaba la foto: la salida no lo retiene.
        let reader = PhotoReader()
        self.reader = reader
        defer { self.reader = nil }
        let (statistics, levels) = try await reader.capture(with: output, settings: settings)
        return RawSample(
            statistics: statistics, levels: levels, duration: device.exposureDuration.seconds,
            iso: Double(device.iso), lensPosition: Double(device.lensPosition),
            aperture: Double(device.lensAperture))
    }

    private func bayerFormat() -> OSType? {
        output.availableRawPhotoPixelFormatTypes.first {
            AVCapturePhotoOutput.isBayerRAWPixelFormat($0)
        }
    }
}

/// Recibe una foto y la convierte en números dentro de la propia llamada, sin retener el búfer.
private final class PhotoReader: NSObject, AVCapturePhotoCaptureDelegate, @unchecked Sendable {
    // Se escribe antes de pedir la foto y después solo lo toca la cola de la cámara.
    private var continuation: CheckedContinuation<(RawStatistics, SensorLevels), Error>?

    func capture(
        with output: AVCapturePhotoOutput, settings: AVCapturePhotoSettings
    ) async throws -> (RawStatistics, SensorLevels) {
        try await withCheckedThrowingContinuation { continuation in
            self.continuation = continuation
            output.capturePhoto(with: settings, delegate: self)
        }
    }

    func photoOutput(
        _ output: AVCapturePhotoOutput, didFinishProcessingPhoto photo: AVCapturePhoto,
        error: Error?
    ) {
        if let error {
            finish(.failure(MeasureError.captureFailed(error.localizedDescription)))
        } else {
            finish(Result { try Self.measure(photo) })
        }
    }

    func photoOutput(
        _ output: AVCapturePhotoOutput,
        didFinishCaptureFor resolvedSettings: AVCaptureResolvedPhotoSettings, error: Error?
    ) {
        // Si la captura se corta antes de tener foto, solo llega este aviso.
        let reason = error?.localizedDescription ?? "la cámara no ha dado ninguna foto"
        finish(.failure(MeasureError.captureFailed(reason)))
    }

    private func finish(_ result: Result<(RawStatistics, SensorLevels), Error>) {
        continuation?.resume(with: result)
        continuation = nil
    }

    private static func measure(_ photo: AVCapturePhoto) throws -> (RawStatistics, SensorLevels) {
        guard photo.isRawPhoto, let buffer = photo.pixelBuffer else {
            throw MeasureError.captureFailed("no ha llegado en RAW")
        }
        let pattern: BayerPattern
        switch CVPixelBufferGetPixelFormatType(buffer) {
        case kCVPixelFormatType_14Bayer_RGGB: pattern = .rggb
        case kCVPixelFormatType_14Bayer_BGGR: pattern = .bggr
        case kCVPixelFormatType_14Bayer_GRBG: pattern = .grbg
        case kCVPixelFormatType_14Bayer_GBRG: pattern = .gbrg
        default: throw MeasureError.unknownPixelFormat
        }
        let levels = try SensorLevels(photo: photo)

        CVPixelBufferLockBaseAddress(buffer, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(buffer) else {
            throw MeasureError.captureFailed("la foto ha llegado vacía")
        }
        let height = CVPixelBufferGetHeight(buffer)
        let stride = CVPixelBufferGetBytesPerRow(buffer) / MemoryLayout<UInt16>.stride
        let count = stride * height
        let samples = UnsafeBufferPointer(
            start: base.bindMemory(to: UInt16.self, capacity: count), count: count)
        let mosaic = RawMosaic(
            samples: samples, width: CVPixelBufferGetWidth(buffer), height: height, stride: stride,
            pattern: pattern, levels: levels)
        return (try mosaic.centerStatistics(fraction: CameraService.regionFraction), levels)
    }
}

extension SensorLevels {
    /// Los niveles que declara la foto o, si sus metadatos no los traen, los de su propio DNG.
    fileprivate init(photo: AVCapturePhoto) throws {
        if let levels = Self(dng: photo.metadata) {
            self = levels
            return
        }
        guard let data = photo.fileDataRepresentation(),
            let source = CGImageSourceCreateWithData(data as CFData, nil),
            let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [String: Any],
            let levels = Self(dng: properties)
        else { throw MeasureError.missingLevels }
        self = levels
    }

    private init?(dng properties: [String: Any]) {
        guard let dng = properties[kCGImagePropertyDNGDictionary as String] as? [String: Any],
            let black = Self.numbers(dng[kCGImagePropertyDNGBlackLevel as String]),
            let white = Self.numbers(dng[kCGImagePropertyDNGWhiteLevel as String])?.first
        else { return nil }
        self.init(black: black, white: white)
    }

    /// Un solo número o una lista, según el modelo de iPhone.
    private static func numbers(_ value: Any?) -> [Double]? {
        if let number = value as? NSNumber { return [number.doubleValue] }
        guard let list = value as? [NSNumber], !list.isEmpty else { return nil }
        return list.map(\.doubleValue)
    }
}

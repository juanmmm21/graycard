/// Lo que identifica una toma.
public struct RunIdentity: Equatable, Sendable {
    public let screen: String
    public let placement: Int
    public let test: TestKind
    public let device: String

    public init(screen: String, placement: Int, test: TestKind, device: String) {
        self.screen = Self.clean(screen)
        self.placement = placement
        self.test = test
        self.device = Self.clean(device)
    }

    /// Letras y números en minúscula separados por guiones: vale para el CSV y para el fichero.
    public static func clean(_ name: String) -> String {
        let words = name.lowercased().split { !($0.isLetter || $0.isNumber) }
        return words.isEmpty ? "pantalla" : words.joined(separator: "-")
    }
}

/// Una foto ya medida.
public struct FrameRecord: Equatable, Sendable {
    public let step: Step
    public let frame: Int
    public let time: Double
    public let duration: Double
    public let iso: Double
    public let lensPosition: Double
    /// Número f con el que se hizo la foto.
    public let aperture: Double
    public let levels: SensorLevels
    public let statistics: RawStatistics
    public let thermalState: String

    public init(
        step: Step, frame: Int, time: Double, duration: Double, iso: Double, lensPosition: Double,
        aperture: Double, levels: SensorLevels, statistics: RawStatistics, thermalState: String
    ) {
        self.step = step
        self.frame = frame
        self.time = time
        self.duration = duration
        self.iso = iso
        self.lensPosition = lensPosition
        self.aperture = aperture
        self.levels = levels
        self.statistics = statistics
        self.thermalState = thermalState
    }
}

public enum MeasurementCSV {
    static let columns = [
        "screen", "placement", "test", "device", "slot", "patch_r", "patch_g", "patch_b", "role",
        "frame", "time_s", "duration_s", "iso", "lens", "aperture", "black", "white", "r", "g1", "g2", "b",
        "sd_r", "sd_g1", "sd_g2", "sd_b", "clipped", "thermal",
    ]

    public static func text(run: RunIdentity, frames: [FrameRecord]) -> String {
        let rows = frames.map { row(run: run, frame: $0).joined(separator: ",") }
        return ([columns.joined(separator: ",")] + rows).joined(separator: "\n") + "\n"
    }

    // `description` y no un formateador: el decimal es siempre un punto, diga lo que diga la región.
    private static func row(run: RunIdentity, frame: FrameRecord) -> [String] {
        let s = frame.statistics
        let channels = [s.red, s.green1, s.green2, s.blue]
        let black = frame.levels.black.reduce(0, +) / Double(frame.levels.black.count)
        let numbers: [Double] = [
            frame.time, frame.duration, frame.iso, frame.lensPosition, frame.aperture,
            black, frame.levels.white,
        ]
        var fields: [String] = [
            run.screen, String(run.placement), run.test.rawValue, run.device,
            String(frame.step.slot),
        ]
        fields += frame.step.patch.rgb.map { String($0) }
        fields += [frame.step.patch.role.rawValue, String(frame.frame)]
        fields += numbers.map { $0.description }
        fields += channels.map { $0.mean.description }
        fields += channels.map { $0.deviation.description }
        fields += [s.clipped.description, frame.thermalState]
        return fields
    }
}

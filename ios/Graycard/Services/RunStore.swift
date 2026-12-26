import CaptureCore
import Foundation

/// Los CSV medidos, en la carpeta de documentos de la app.
struct RunStore: Sendable {
    private let folder = URL.documentsDirectory

    func save(_ run: RunIdentity, frames: [FrameRecord], at date: Date) throws {
        let stamp = date.formatted(
            .verbatim(
                "\(year: .defaultDigits)\(month: .twoDigits)\(day: .twoDigits)-\(hour: .twoDigits(clock: .twentyFourHour, hourCycle: .zeroBased))\(minute: .twoDigits)\(second: .twoDigits)",
                locale: Locale(identifier: "en_US_POSIX"), timeZone: .current,
                calendar: Calendar(identifier: .gregorian)))
        let name = "\(run.screen)-\(run.test.rawValue)-\(run.placement)-\(stamp).csv"
        let text = MeasurementCSV.text(run: run, frames: frames)
        try Data(text.utf8).write(to: folder.appending(path: name), options: .atomic)
    }

    /// Los más nuevos primero.
    func files() throws -> [URL] {
        try FileManager.default
            .contentsOfDirectory(at: folder, includingPropertiesForKeys: [.creationDateKey])
            .filter { $0.pathExtension == "csv" }
            .map { ($0, try $0.resourceValues(forKeys: [.creationDateKey]).creationDate ?? .distantPast) }
            .sorted { $0.1 > $1.1 }
            .map(\.0)
    }
}

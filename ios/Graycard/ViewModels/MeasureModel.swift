import CaptureCore
import Foundation
import Observation
import UIKit

@MainActor
@Observable
final class MeasureModel {
    enum Phase: Equatable {
        case starting
        case ready
        case adjusting
        case measuring(done: Int, total: Int)
        case unavailable(String)
    }

    private(set) var phase = Phase.starting
    private(set) var message: String?
    private(set) var files: [URL] = []
    private(set) var exposure: Exposure?
    var placement = 1
    var screen: String {
        didSet {
            UserDefaults.standard.set(screen, forKey: "screen")
            loadExposure()
        }
    }

    let camera = CameraService()
    private let store = RunStore()
    private var task: Task<Void, Never>?

    init() {
        screen = UserDefaults.standard.string(forKey: "screen") ?? "macbook"
        loadExposure()
    }

    var isMeasuring: Bool {
        if case .measuring = phase { true } else { false }
    }

    func start() async {
        do {
            try await camera.start()
            files = try store.files()
            phase = .ready
        } catch {
            phase = .unavailable(error.localizedDescription)
        }
    }

    /// Busca la exposición de esta pantalla. Tiene que estar puesto el blanco, sin el círculo.
    func adjustExposure() {
        run(.adjusting) {
            var candidate = self.exposure ?? Exposure(refreshes: 4)
            let longest = try await self.camera.longestExposure()
            // Cada vuelta acerca mucho: si en diez no se asienta, algo se está moviendo.
            for _ in 0..<10 {
                try await self.camera.setExposure(seconds: candidate.seconds)
                let statistics = try await self.camera.capture().statistics
                switch candidate.advice(
                    brightest: statistics.brightest, clipped: statistics.clipped, longest: longest)
                {
                case .keep:
                    self.saveExposure(candidate)
                    let signal = Int((statistics.brightest * 100).rounded())
                    self.message = "Exposición ajustada: el blanco llega al \(signal) %."
                    return
                case .retry(let next): candidate = next
                case .tooBright: throw MeasureError.tooBright
                case .tooDark: throw MeasureError.tooDark
                }
            }
            throw MeasureError.captureFailed("la luz no se está quieta")
        }
    }

    func measure(_ test: TestKind) {
        let run = RunIdentity(
            screen: screen, placement: placement, test: test, device: Self.deviceModel)
        self.run(.measuring(done: 0, total: 1)) {
            guard let exposure = self.exposure else { throw MeasureError.exposureNotSet }
            // La cuenta empieza al pulsar: es lo que va a la par con la página.
            let clock = ContinuousClock()
            let origin = clock.now
            let steps = Plan.steps(for: test, sequence: try Self.sequence())
            self.phase = .measuring(done: 0, total: steps.count)

            var frames: [FrameRecord] = []
            var fraction = 0.0
            for (index, step) in steps.enumerated() {
                if step.exposureFraction != fraction {
                    fraction = step.exposureFraction
                    try await self.camera.setExposure(seconds: exposure.seconds * fraction)
                }
                try await clock.sleep(until: origin + .seconds(step.start))
                for number in 0..<step.frames {
                    try Task.checkCancellation()
                    let sample = try await self.camera.capture()
                    let time = (clock.now - origin) / .seconds(1)
                    if let deadline = step.deadline, time > deadline {
                        throw MeasureError.tooSlow(slot: step.slot)
                    }
                    guard sample.statistics.clipped <= 0.001 else { throw MeasureError.overexposed }
                    frames.append(
                        FrameRecord(
                            step: step, frame: number, time: time, duration: sample.duration,
                            iso: sample.iso, lensPosition: sample.lensPosition,
                            aperture: sample.aperture,
                            levels: sample.levels, statistics: sample.statistics,
                            thermalState: Self.thermalState))
                }
                self.phase = .measuring(done: index + 1, total: steps.count)
            }
            try self.store.save(run, frames: frames, at: .now)
            self.files = try self.store.files()
            self.message = "Medida guardada."
        }
    }

    func cancel() {
        task?.cancel()
    }

    /// Lanza un trabajo con la cámara y deja la app como estaba, acabe como acabe.
    private func run(_ phase: Phase, _ work: @escaping @MainActor () async throws -> Void) {
        guard self.phase == .ready else { return }
        self.phase = phase
        message = nil
        task = Task {
            let brightness = UIScreen.main.brightness
            if self.isMeasuring {
                // La luz del propio iPhone rebota en la habitación y entra en la medida.
                UIScreen.main.brightness = 0
                UIApplication.shared.isIdleTimerDisabled = true
            }
            do {
                try await work()
            } catch is CancellationError {
                self.message = "Medida cancelada: no se ha guardado nada."
            } catch {
                self.message = error.localizedDescription
            }
            UIScreen.main.brightness = brightness
            UIApplication.shared.isIdleTimerDisabled = false
            self.phase = .ready
        }
    }

    private var exposureKey: String { "exposure.\(RunIdentity.clean(screen))" }

    private func loadExposure() {
        let saved = UserDefaults.standard.integer(forKey: exposureKey)
        exposure = saved > 0 ? Exposure(refreshes: saved) : nil
    }

    private func saveExposure(_ exposure: Exposure) {
        self.exposure = exposure
        UserDefaults.standard.set(exposure.refreshes, forKey: exposureKey)
    }

    private static func sequence() throws -> PatchSequence {
        guard let url = Bundle.main.url(forResource: "sequence", withExtension: "json") else {
            throw MeasureError.damagedSequence("no está en la app")
        }
        do {
            return try JSONDecoder().decode(PatchSequence.self, from: Data(contentsOf: url))
        } catch {
            throw MeasureError.damagedSequence(error.localizedDescription)
        }
    }

    private static var thermalState: String {
        switch ProcessInfo.processInfo.thermalState {
        case .nominal: "nominal"
        case .fair: "fair"
        case .serious: "serious"
        case .critical: "critical"
        @unknown default: "unknown"
        }
    }

    /// Identificador del modelo, como «iPhone17,1»: la matriz solo vale para uno.
    private static var deviceModel: String {
        var info = utsname()
        uname(&info)
        return withUnsafeBytes(of: &info.machine) { bytes in
            String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self)
        }
    }
}

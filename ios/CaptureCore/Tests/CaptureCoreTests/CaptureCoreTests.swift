import Foundation
import XCTest

@testable import CaptureCore

final class RawStatisticsTests: XCTestCase {
    private let levels = SensorLevels(black: [500, 510, 520, 530], white: 4500)!

    /// Cada posición de la celda de 2×2 con su valor; los bordes, con basura.
    private func measure(
        _ cell: [UInt16], pattern: BayerPattern, noise: UInt16 = 0
    ) throws -> RawStatistics {
        let (width, height, stride) = (202, 160, 208)
        var samples = [UInt16](repeating: 9999, count: stride * height)
        for y in 40..<120 {
            for x in 60..<142 {
                let wobble = (x / 2 + y / 2) % 2 == 0 ? noise : 0
                samples[y * stride + x] = cell[(y & 1) * 2 + (x & 1)] + wobble
            }
        }
        return try samples.withUnsafeBufferPointer { buffer in
            try RawMosaic(
                samples: buffer, width: width, height: height, stride: stride, pattern: pattern,
                levels: levels
            ).centerStatistics(fraction: 0.3)
        }
    }

    func testEveryPatternPutsEachChannelInItsPlace() throws {
        // En la celda: posición 0 al 10 %, 1 al 20 %, 2 al 30 % y 3 al 40 %, cada una con su negro.
        let values = zip(levels.black, [0.1, 0.2, 0.3, 0.4]).map { black, signal in
            UInt16((black + signal * (4500 - black)).rounded())
        }
        let expected: [(BayerPattern, [Double])] = [
            (.rggb, [0.1, 0.2, 0.3, 0.4]), (.bggr, [0.4, 0.2, 0.3, 0.1]),
            (.grbg, [0.2, 0.1, 0.4, 0.3]), (.gbrg, [0.3, 0.1, 0.4, 0.2]),
        ]
        for (pattern, wanted) in expected {
            let s = try measure(values, pattern: pattern)
            let found = [s.red.mean, s.green1.mean, s.green2.mean, s.blue.mean]
            for (value, want) in zip(found, wanted) {
                XCTAssertEqual(value, want, accuracy: 2e-4, "\(pattern)")
            }
            XCTAssertEqual(s.clipped, 0)
            XCTAssertEqual(s.red.deviation, 0, accuracy: 1e-9)
        }
    }

    func testTextureShowsInTheDeviation() throws {
        let s = try measure([1000, 1000, 1000, 1000], pattern: .rggb, noise: 400)
        XCTAssertEqual(s.red.deviation, 200 / 4000, accuracy: 1e-3)
    }

    func testClippedPixelsAreCounted() throws {
        let s = try measure([1000, 4500, 1000, 1000], pattern: .rggb)
        XCTAssertEqual(s.clipped, 1)
    }

    func testValuesOutOfTheDeclaredLevelsAreRefused() {
        for value: UInt16 in [100, 9000] {
            XCTAssertThrowsError(try measure([value, 1000, 1000, 1000], pattern: .rggb)) {
                XCTAssertEqual($0 as? RawStatisticsError, .levelsDoNotMatch)
            }
        }
    }

    func testLevelsMustMakeSense() {
        XCTAssertEqual(SensorLevels(black: [528], white: 4095)?.black, [528, 528, 528, 528])
        XCTAssertNil(SensorLevels(black: [], white: 4095))
        XCTAssertNil(SensorLevels(black: [528, 528], white: 4095))
        XCTAssertNil(SensorLevels(black: [5000], white: 4095))
    }
}

final class ExposureTests: XCTestCase {
    /// Ajusta contra una pantalla que da `perRefresh` de señal en cada refresco.
    private func settle(from start: Int, perRefresh: Double) -> (Exposure, Exposure.Advice) {
        var exposure = Exposure(refreshes: start)
        for _ in 0..<12 {
            let signal = Double(exposure.refreshes) * perRefresh
            let advice = exposure.advice(
                brightest: min(signal, 1), clipped: signal >= 1 ? 1 : 0, longest: 1)
            guard case .retry(let next) = advice else { return (exposure, advice) }
            exposure = next
        }
        return (exposure, .retry(exposure))
    }

    func testSettlesFromAnyStart() {
        for perRefresh in [0.015, 0.05, 0.12, 0.21, 0.35, 0.6] {
            for start in [1, 4, 60] {
                let (exposure, advice) = settle(from: start, perRefresh: perRefresh)
                XCTAssertEqual(advice, .keep, "\(perRefresh) from \(start)")
                XCTAssertLessThan(Double(exposure.refreshes) * perRefresh, 0.76)
            }
        }
    }

    func testSaysWhenItCannot() {
        XCTAssertEqual(settle(from: 4, perRefresh: 1.5).1, .tooBright)
        XCTAssertEqual(settle(from: 4, perRefresh: 0.0005).1, .tooDark)
    }

    func testTheApertureStaysInsideTheLens() {
        XCTAssertEqual(Aperture.within(1.48...4), 2.8)
        XCTAssertEqual(Aperture.within(1.5...2), 2)
        XCTAssertEqual(Aperture.within(3.2...8), 3.2)
    }
}

final class PlanTests: XCTestCase {
    private func sequence() throws -> PatchSequence {
        let file = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("lab/patches/sequence.json")
        return try JSONDecoder().decode(PatchSequence.self, from: Data(contentsOf: file))
    }

    func testColorStepsStayInsideTheirSlot() throws {
        let sequence = try sequence()
        let steps = Plan.steps(for: .color, sequence: sequence)
        XCTAssertEqual(steps.count, sequence.patches.count)
        for (index, step) in steps.enumerated() {
            let shown = sequence.leadSeconds + Double(index) * sequence.slotSeconds
            let deadline = try XCTUnwrap(step.deadline)
            XCTAssertGreaterThan(step.start, shown + 1)
            XCTAssertLessThan(deadline, shown + sequence.slotSeconds)
            XCTAssertGreaterThan(deadline - step.start, 2)
            XCTAssertEqual(step.patch.rgb.count, 3)
        }
    }

    func testOnlyLinearityChangesTheExposure() throws {
        for test in TestKind.allCases {
            let fractions = Set(
                Plan.steps(for: test, sequence: try sequence()).map(\.exposureFraction))
            XCTAssertEqual(fractions.count > 1, test == .linearity)
            XCTAssertLessThanOrEqual(fractions.max() ?? 2, 1)
        }
    }
}

final class CSVTests: XCTestCase {
    func testEachRowMatchesTheHeader() throws {
        let channel = ChannelStatistics(mean: 0.5, deviation: 0.01)
        let frame = FrameRecord(
            step: Plan.steps(
                for: .repetition,
                sequence: PatchSequence(leadSeconds: 1, slotSeconds: 1, patches: []))[0],
            frame: 2, time: 5.5, duration: 0.05, iso: 50, lensPosition: 1, aperture: 2.8,
            levels: SensorLevels(black: [528], white: 4095)!,
            statistics: RawStatistics(
                red: channel, green1: channel, green2: channel, blue: channel, clipped: 0),
            thermalState: "nominal")
        let run = RunIdentity(
            screen: "ASUS, corregido", placement: 2, test: .repetition, device: "iPhone17,1")
        let lines = MeasurementCSV.text(run: run, frames: [frame]).split(separator: "\n")
        XCTAssertEqual(lines.count, 2)
        let header = lines[0].split(separator: ",").map(String.init)
        let row = lines[1].split(separator: ",").map(String.init)
        XCTAssertEqual(header.count, row.count)
        let values = Dictionary(uniqueKeysWithValues: zip(header, row))
        XCTAssertEqual(values["screen"], "asus-corregido")
        XCTAssertEqual(values["device"], "iphone17-1")
        XCTAssertEqual(values["test"], "repeat")
        XCTAssertEqual(values["black"], "528.0")
        XCTAssertEqual(values["aperture"], "2.8")
        XCTAssertEqual(values["sd_b"], "0.01")
        XCTAssertEqual(values["role"], "white")
    }

    func testAnEmptyNameStillMakesAFileName() {
        XCTAssertEqual(RunIdentity.clean(" ,/ "), "pantalla")
    }
}

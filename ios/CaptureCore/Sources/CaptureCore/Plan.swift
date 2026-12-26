/// Secuencia de parches: el mismo `sequence.json` que enseña la página.
public struct PatchSequence: Decodable, Equatable, Sendable {
    public struct Patch: Decodable, Equatable, Sendable {
        public enum Role: String, Decodable, Sendable {
            case white, black, fit, control
        }

        public let rgb: [Int]
        public let role: Role

        public init(rgb: [Int], role: Role) {
            self.rgb = rgb
            self.role = role
        }

        public static let white = Patch(rgb: [255, 255, 255], role: .white)
    }

    public let leadSeconds: Double
    public let slotSeconds: Double
    public let patches: [Patch]

    enum CodingKeys: String, CodingKey {
        case leadSeconds = "lead_seconds"
        case slotSeconds = "slot_seconds"
        case patches
    }
}

public enum TestKind: String, CaseIterable, Sendable {
    case repetition = "repeat"
    case linearity
    case color
}

/// Una parada del plan: qué hay en pantalla, cuándo se empieza a medir y con cuánta luz.
public struct Step: Equatable, Sendable {
    public let slot: Int
    public let patch: PatchSequence.Patch
    /// Segundos desde que se pulsa el botón.
    public let start: Double
    /// Momento en que ya no vale seguir, porque la pantalla va a cambiar.
    public let deadline: Double?
    /// Parte de la exposición ajustada; solo cambia en la prueba de linealidad.
    public let exposureFraction: Double
    public let frames: Int
}

public enum Plan {
    /// Tiempo para que el teléfono deje de temblar después de tocarlo.
    static let settle = 5.0
    static let linearityFractions = [1, 0.75, 0.5, 0.35, 0.25, 0.125, 1]

    public static func steps(for test: TestKind, sequence: PatchSequence) -> [Step] {
        switch test {
        case .repetition:
            (0..<10).map { slot in
                Step(
                    slot: slot, patch: .white, start: settle + Double(slot) * 2, deadline: nil,
                    exposureFraction: 1, frames: 3)
            }
        case .linearity:
            linearityFractions.enumerated().map { slot, fraction in
                Step(
                    slot: slot, patch: .white, start: settle, deadline: nil,
                    exposureFraction: fraction, frames: 5)
            }
        case .color:
            sequence.patches.enumerated().map { slot, patch in
                let shown = sequence.leadSeconds + Double(slot) * sequence.slotSeconds
                // Los márgenes a los dos lados perdonan que no se pulse a la vez en los dos sitios.
                return Step(
                    slot: slot, patch: patch, start: shown + sequence.slotSeconds * 0.35,
                    deadline: shown + sequence.slotSeconds * 0.9, exposureFraction: 1, frames: 3)
            }
        }
    }
}

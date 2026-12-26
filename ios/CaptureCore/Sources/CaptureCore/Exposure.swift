/// Exposición en refrescos enteros de 1/60 s, para que el parpadeo de la pantalla no cuente.
public struct Exposure: Equatable, Sendable {
    public static let refresh = 1.0 / 60.0
    /// Señal que se busca en el canal más fuerte del blanco: alta, pero lejos de saturar.
    public static let target = 0.6
    public static let accepted = 0.4...0.75

    public let refreshes: Int

    public init(refreshes: Int) {
        self.refreshes = max(1, refreshes)
    }

    public var seconds: Double { Double(refreshes) * Self.refresh }

    public enum Advice: Equatable, Sendable {
        case keep
        case retry(Exposure)
        case tooBright
        case tooDark
    }

    /// Qué hacer tras medir el blanco con esta exposición.
    public func advice(brightest: Double, clipped: Double, longest: Double) -> Advice {
        let limit = max(1, Int(longest / Self.refresh))
        // Saturada no se sabe cuánto sobra: se baja a la cuarta parte y se vuelve a mirar.
        let ideal = clipped > 0.001
            ? Double(refreshes) / 4
            : Double(refreshes) * Self.target / max(brightest, 1e-4)
        let next = Exposure(refreshes: min(limit, Int(min(ideal, 1e6))))
        if clipped <= 0.001, Self.accepted.contains(brightest) || next == self {
            // Con un solo refresco de diferencia ya no se puede afinar más.
            if brightest > 0.9 { return .tooBright }
            return brightest < 0.1 ? .tooDark : .keep
        }
        return next == self ? .tooBright : .retry(next)
    }
}

/// Apertura fija para los iPhone que pueden cambiarla.
public enum Aperture {
    /// Ni abierta del todo, que satura con pantallas claras, ni cerrada, que deja ver los píxeles.
    public static let preferred: Float = 2.8

    /// La preferida, dentro de lo que admite la lente.
    public static func within(_ range: ClosedRange<Float>) -> Float {
        min(max(preferred, range.lowerBound), range.upperBound)
    }
}

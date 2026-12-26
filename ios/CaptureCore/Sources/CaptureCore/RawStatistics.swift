/// Orden de los filtros en la primera celda de 2×2 del sensor, por filas.
public enum BayerPattern: Sendable {
    case rggb, bggr, grbg, gbrg

    /// Posición en la celda (0 a 3) del rojo, los dos verdes y el azul.
    var cells: (red: Int, green1: Int, green2: Int, blue: Int) {
        switch self {
        case .rggb: (0, 1, 2, 3)
        case .bggr: (3, 1, 2, 0)
        case .grbg: (1, 0, 3, 2)
        case .gbrg: (2, 0, 3, 1)
        }
    }
}

/// Niveles que declara la propia foto. El negro va por posición en la celda de 2×2.
public struct SensorLevels: Equatable, Sendable {
    public let black: [Double]
    public let white: Double

    /// `nil` si la foto no trae unos niveles coherentes: antes que inventarlos, no se mide.
    public init?(black: [Double], white: Double) {
        let perCell = black.count == 1 ? Array(repeating: black[0], count: 4) : black
        guard perCell.count == 4, white.isFinite, perCell.allSatisfy({ $0 >= 0 && $0 < white })
        else { return nil }
        self.black = perCell
        self.white = white
    }
}

public struct ChannelStatistics: Equatable, Sendable {
    /// Señal media sin el negro, de 0 a 1.
    public let mean: Double
    /// Desviación típica entre píxeles, en las mismas unidades.
    public let deviation: Double
}

public struct RawStatistics: Equatable, Sendable {
    public let red: ChannelStatistics
    public let green1: ChannelStatistics
    public let green2: ChannelStatistics
    public let blue: ChannelStatistics
    /// Fracción de píxeles a tope en el canal que más tiene.
    public let clipped: Double

    public var brightest: Double {
        max(red.mean, green1.mean, green2.mean, blue.mean)
    }
}

public enum RawStatisticsError: Error, Equatable {
    case regionTooSmall
    case bufferTooSmall
    /// Los valores no cuadran con los niveles declarados: medir así daría números falsos.
    case levelsDoNotMatch
}

/// Mosaico Bayer de 16 bits por muestra tal como sale del sensor.
public struct RawMosaic {
    public let samples: UnsafeBufferPointer<UInt16>
    public let width: Int
    public let height: Int
    /// Muestras por fila, que pueden ser más que `width`.
    public let stride: Int
    public let pattern: BayerPattern
    public let levels: SensorLevels

    public init(
        samples: UnsafeBufferPointer<UInt16>, width: Int, height: Int, stride: Int,
        pattern: BayerPattern, levels: SensorLevels
    ) {
        self.samples = samples
        self.width = width
        self.height = height
        self.stride = stride
        self.pattern = pattern
        self.levels = levels
    }

    /// Estadística de un cuadrado centrado que ocupa `fraction` del lado corto.
    public func centerStatistics(fraction: Double) throws -> RawStatistics {
        guard width > 0, height > 0, stride >= width, samples.count >= stride * (height - 1) + width
        else { throw RawStatisticsError.bufferTooSmall }
        let side = Int(Double(min(width, height)) * fraction) / 2 * 2
        guard side >= 16, side <= min(width, height) else { throw RawStatisticsError.regionTooSmall }
        // Empezar en par mantiene el orden de los filtros.
        let left = (width - side) / 4 * 2
        let top = (height - side) / 4 * 2

        var cells = [Accumulator](repeating: Accumulator(), count: 4)
        let nearWhite = levels.white * 0.99
        for y in top..<(top + side) {
            for x in left..<(left + side) {
                cells[(y & 1) * 2 + (x & 1)].add(Double(samples[y * stride + x]), nearWhite: nearWhite)
            }
        }

        let results = try zip(cells, levels.black).map { cell, black in
            let range = levels.white - black
            guard cell.highest <= levels.white * 1.02, (cell.mean - black) / range > -0.05
            else { throw RawStatisticsError.levelsDoNotMatch }
            return ChannelStatistics(
                mean: (cell.mean - black) / range, deviation: cell.deviation / range)
        }
        let order = pattern.cells
        return RawStatistics(
            red: results[order.red], green1: results[order.green1],
            green2: results[order.green2], blue: results[order.blue],
            clipped: cells.map(\.clippedFraction).max() ?? 0)
    }
}

/// Media y varianza al vuelo (Welford), sin guardar los píxeles.
private struct Accumulator {
    private var count = 0.0
    private var clipped = 0.0
    private var squares = 0.0
    private(set) var mean = 0.0
    private(set) var highest = 0.0

    mutating func add(_ value: Double, nearWhite: Double) {
        count += 1
        let step = value - mean
        mean += step / count
        squares += step * (value - mean)
        highest = max(highest, value)
        if value >= nearWhite { clipped += 1 }
    }

    var deviation: Double { count > 1 ? (squares / (count - 1)).squareRoot() : 0 }
    var clippedFraction: Double { count > 0 ? clipped / count : 0 }
}

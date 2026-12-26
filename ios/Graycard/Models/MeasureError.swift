import Foundation

/// Lo que puede salir mal al medir, dicho para quien tiene el teléfono en la mano.
enum MeasureError: LocalizedError {
    case cameraDenied
    case noCamera
    case noBayerRaw
    case cameraNotReady
    case unknownPixelFormat
    case missingLevels
    case captureFailed(String)
    case tooSlow(slot: Int)
    case overexposed
    case tooBright
    case tooDark
    case exposureNotSet
    case damagedSequence(String)

    var errorDescription: String? {
        switch self {
        case .cameraDenied:
            "No tengo permiso para usar la cámara. Se da en Ajustes, en graycard."
        case .noCamera:
            "Este iPhone no deja usar la cámara principal."
        case .noBayerRaw:
            "La cámara de este iPhone no da RAW sin procesar, y sin eso no se puede medir."
        case .cameraNotReady:
            "La cámara no está en marcha. Cierra la app y vuelve a abrirla."
        case .unknownPixelFormat:
            "La cámara da un RAW que no conozco."
        case .missingLevels:
            "La foto no dice cuál es su nivel de negro, y no me lo voy a inventar."
        case .captureFailed(let reason):
            "Ha fallado una foto: \(reason)"
        case .tooSlow(let slot):
            "El iPhone no ha llegado a tiempo en el parche \(slot + 1). Repite la secuencia."
        case .overexposed:
            "La foto está saturada. Vuelve a ajustar la exposición sobre el blanco."
        case .tooBright:
            "La pantalla brilla demasiado incluso con la exposición más corta. Bájale el brillo."
        case .tooDark:
            "Llega muy poca luz. ¿Está el blanco puesto y el iPhone apuntando?"
        case .exposureNotSet:
            "Antes hay que ajustar la exposición de esta pantalla sobre el blanco."
        case .damagedSequence(let reason):
            "No puedo leer la secuencia de parches: \(reason)"
        }
    }
}

import CaptureCore
import SwiftUI

struct MeasureView: View {
    @Bindable var model: MeasureModel

    var body: some View {
        ZStack {
            Color.white.ignoresSafeArea()
            if case .unavailable(let reason) = model.phase {
                Text(reason)
                    .font(.title3.weight(.semibold))
                    .multilineTextAlignment(.center)
                    .padding(32)
            } else {
                controls
            }
            if case .measuring(let done, let total) = model.phase {
                MeasuringCover(done: done, total: total, cancel: model.cancel)
            }
        }
        .foregroundStyle(.black)
        .tint(.black)
        .statusBarHidden(model.isMeasuring)
        .persistentSystemOverlays(model.isMeasuring ? .hidden : .automatic)
        .task { await model.start() }
    }

    private var controls: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                viewfinder
                identity
                // Encima de los botones: debajo queda fuera de la pantalla y no se ve.
                if let message = model.message {
                    Text(message).font(.callout.weight(.medium))
                }
                VStack(spacing: 10) {
                    ActionButton(
                        title: "Ajustar exposición", detail: exposureDetail, filled: model.exposure == nil,
                        action: model.adjustExposure)
                    ForEach(TestKind.allCases, id: \.self) { test in
                        ActionButton(
                            title: test.title, detail: test.detail, filled: false,
                            action: { model.measure(test) })
                            .disabled(model.exposure == nil)
                    }
                }
                .disabled(model.phase != .ready)
                if !model.files.isEmpty {
                    results
                }
            }
            .padding(20)
        }
        .scrollDismissesKeyboard(.immediately)
    }

    private var viewfinder: some View {
        CameraPreview(session: model.camera.session)
            .aspectRatio(3 / 4, contentMode: .fit)
            .overlay {
                GeometryReader { area in
                    let side = area.size.width * CameraService.regionFraction
                    Rectangle()
                        .stroke(.red, lineWidth: 2)
                        .frame(width: side, height: side)
                        .position(x: area.size.width / 2, y: area.size.height / 2)
                }
            }
            .background(.black)
            .clipShape(.rect(cornerRadius: 20))
            .frame(maxHeight: 340)
            .frame(maxWidth: .infinity)
            .accessibilityLabel("Cámara. El cuadro rojo es la zona que se mide.")
    }

    private var identity: some View {
        VStack(alignment: .leading, spacing: 12) {
            TextField("Pantalla", text: $model.screen)
                .font(.largeTitle.weight(.bold))
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.done)
            Stepper("Colocación \(model.placement)", value: $model.placement, in: 1...9)
                .font(.body.weight(.medium))
        }
    }

    private var results: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("Medidas").font(.title3.weight(.bold))
                Spacer()
                ShareLink("Enviar todas", items: model.files).font(.body.weight(.semibold))
            }
            ForEach(model.files, id: \.self) { file in
                Text(file.deletingPathExtension().lastPathComponent)
                    .font(.footnote.monospacedDigit())
            }
        }
    }

    private var exposureDetail: String {
        guard let exposure = model.exposure else { return "Con el blanco puesto y sin el círculo" }
        let milliseconds = Int((exposure.seconds * 1000).rounded())
        return "Ahora, \(milliseconds) ms"
    }
}

/// Todo negro para no iluminar la habitación, con lo justo para saber que sigue vivo.
private struct MeasuringCover: View {
    let done: Int
    let total: Int
    let cancel: () -> Void

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            VStack(spacing: 16) {
                Text("\(done) de \(total)").font(.title2.weight(.semibold).monospacedDigit())
                Button("Cancelar", action: cancel)
                    .padding(12)
            }
            .foregroundStyle(Color(white: 0.35))
            .tint(Color(white: 0.35))
        }
    }
}

private struct ActionButton: View {
    let title: String
    let detail: String
    let filled: Bool
    let action: () -> Void
    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.headline)
                Text(detail).font(.subheadline).opacity(0.7)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(16)
            .foregroundStyle(filled ? .white : .black)
            .background(filled ? Color.black : Color(white: 0.95), in: .rect(cornerRadius: 16))
        }
        .buttonStyle(.plain)
        .opacity(isEnabled ? 1 : 0.4)
    }
}

extension TestKind {
    fileprivate var title: String {
        switch self {
        case .repetition: "Repetición"
        case .linearity: "Linealidad"
        case .color: "Secuencia de color"
        }
    }

    fileprivate var detail: String {
        switch self {
        case .repetition: "Diez medidas del blanco sin tocar nada"
        case .linearity: "El blanco con siete exposiciones"
        case .color: "A la vez que la página, cinco minutos y medio"
        }
    }
}

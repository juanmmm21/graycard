import SwiftUI

@main
struct GraycardApp: App {
    @State private var model = MeasureModel()

    var body: some Scene {
        WindowGroup {
            MeasureView(model: model)
        }
    }
}

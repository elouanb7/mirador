import AppKit
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// Réglages, the notch, Linear and the first launch in the control-tower direction (step 5):
    /// the Encoche preview as its settings change, the first setup over the window, and the open
    /// notch above a desk in the window's theme.
    @MainActor
    static func renderSurfacesPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        // Réglages › Encoche: the preview follows « Cartes affichées », the delay and the sound.
        let variants: [(name: String, cards: Int, opening: String, sound: String)] = [
            ("1", 1, "S’ouvre d’un clic", "sans son"),
            ("5", 5, "S’ouvre après 0,8 s de survol", "son Glass"),
        ]
        for variant in variants {
            try write("surfaces-notch-preview-\(variant.name)-\(suffix).png", scheme: scheme, to: directory) {
                NotchIllustration(cards: variant.cards, opening: variant.opening, sound: variant.sound)
                    .padding(Theme.Space.s4)
                    .frame(width: 760)
                    .controlPanel()
                    .padding(24)
                    .background(Palette.paper)
            }
        }

        // The first launch: the sheet over the window, dimmed behind it.
        try write("surfaces-setup-over-window-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(
                data: data,
                selection: .overview,
                title: "Vue d’ensemble",
                height: 900,
                overlay: AnyView(
                    ZStack(alignment: .top) {
                        Color.black.opacity(scheme == .dark ? 0.45 : 0.2)
                            .padding(.top, -52)
                        SetupSheet(
                            settings: setupSettings,
                            loadEditors: { [] },
                            onDone: { _ in },
                            onConnect: { _ in },
                            previewEditors: sampleEditors
                        )
                        .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.xl, style: .continuous))
                        .shadow(color: .black.opacity(0.3), radius: 24, y: 12)
                        .padding(.top, 24)
                    }
                )
            ) {
                Color.clear
            }
        }
    }
}

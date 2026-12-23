import AppKit
import MiradorCore
import SwiftUI
import Vision

/// `MIRADOR_CHECK_LANGUAGE=1 Mirador --render-window-previews <dir>`: whether every text of the
/// real window follows a change of « Langue » where it stands, without leaving the page. Opens
/// the window offscreen with sample data, goes to each page in French, switches to English, and
/// prints the texts still in French: those the window shows that have an English translation
/// in the catalog. The core's language follows as on « Système » when the Mac's changes (its
/// words: dates, « il y a … »). The sample data is written in French: its texts show too and are
/// told apart by hand. Then back to French, and the texts still in English. Neither the core's
/// server nor the hooks' socket starts.
@MainActor
enum LanguageSwitchCheck {
    static func run() {
        NSApplication.shared.setActivationPolicy(.accessory)
        let model = BenchChatModel(conversations: [])
        let state = WindowState()
        let window = MainWindowController.makeWindow(rootView: MainWindowView(model: model, state: state), as: CheckWindow.self)
        window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        window.orderFrontRegardless()
        wait(1.5)
        let english = interfaceCatalog(code: "en")
        let reversed = Dictionary(english.map { ($0.value, $0.key) }, uniquingKeysWith: { first, _ in first })
        var pages: [(String, WindowDestination)] = [
            ("Vue d’ensemble", .overview), ("Activité", .activity), ("Linear", .linear), ("Réglages", .settings),
        ]
        if let workspace = model.workspaces.first { pages.append(("Workspace", .workspace(workspace.id))) }
        for (name, destination) in pages {
            switchLanguage("fr")
            state.destination = destination
            wait(1)
            let shownInFrench = texts(in: window, picture: "\(name)-1-fr")
            switchLanguage("en")
            wait(1)
            let stale = french(in: texts(in: window, picture: "\(name)-2-en"), catalog: english)
            print("Langue, \(name), français → anglais: \(shownInFrench.count) lignes, encore en français: \(stale)")
            switchLanguage("fr")
            wait(1)
            let staleEnglish = french(in: texts(in: window, picture: "\(name)-3-fr"), catalog: reversed)
            print("Langue, \(name), anglais → français: encore en anglais: \(staleEnglish)")
        }
        window.orderOut(nil)
    }

    /// The core's language, then the app's, as when the Mac's changes on « Système ».
    private static func switchLanguage(_ code: String) {
        _ = setSystemLanguages(codes: [code])
        Localizer.shared.adopt(interfaceLanguage())
    }

    private static func wait(_ seconds: Double) { RunLoop.main.run(until: Date().addingTimeInterval(seconds)) }

    /// The lines of text the window shows, read off its picture (an offscreen window gives
    /// nothing to accessibility); the picture goes into `MIRADOR_CHECK_LANGUAGE_DIR` when set.
    private static func texts(in window: NSWindow, picture name: String) -> Set<String> {
        typealias Create = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
        guard let symbol = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage"),
              let image = unsafeBitCast(symbol, to: Create.self)(.null, 8, UInt32(window.windowNumber), 1)?
                .takeRetainedValue()
        else {
            print("Langue, \(name): no capture")
            return []
        }
        if let directory = ProcessInfo.processInfo.environment["MIRADOR_CHECK_LANGUAGE_DIR"] {
            try? NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])?
                .write(to: URL(fileURLWithPath: directory).appendingPathComponent("\(name).png"))
        }
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.recognitionLanguages = ["fr-FR", "en-US"]
        request.usesLanguageCorrection = false
        try? VNImageRequestHandler(cgImage: image).perform([request])
        return Set((request.results ?? []).compactMap { $0.topCandidates(1).first?.string })
    }

    /// The French texts of the catalog (those English writes otherwise) found in `lines`, whole
    /// words, the longest first: « Reprise mercredi 20:59 » gives « Reprise {0} »'s start.
    static func french(in lines: Set<String>, catalog: [String: String]) -> [String] {
        let keys = catalog.filter { $0.key != $0.value && $0.key.count >= 4 }.keys
            .map { $0.split(separator: "{").first.map(String.init)?.trimmingCharacters(in: .whitespaces) ?? $0 }
            .filter { $0.count >= 4 }
        var hits: [String] = []
        for line in lines {
            let words = " " + line + " "
            if let key = keys.filter({ words.contains(" " + $0 + " ") || words.hasPrefix(" " + $0) }).max(by: { $0.count < $1.count }) {
                hits.append("\(line) [\(key)]")
            }
        }
        return hits.sorted()
    }
}

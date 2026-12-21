import AppKit
import Foundation

/// Entry point. `--render-previews <dir>` (notch) and `--render-window-previews <dir>` (main
/// window) draw to PNG files and quit; `--bench-chat-switch <dir>` times the chat's switch
/// between conversations, offscreen, and quits (neither starts the core); otherwise
/// Mirador starts its core and lives in the notch.
@main
enum MiradorMain {
    @MainActor
    static func main() {
        ScrollBars.useThin()
        let arguments = CommandLine.arguments
        let renderers: [(flag: String, render: @MainActor (URL) throws -> Void)] = [
            ("--render-previews", NotchPreviews.render(to:)),
            ("--render-window-previews", WindowPreviews.render(to:)),
            ("--bench-chat-switch", ChatSwitchBench.run(to:)),
        ]
        for (name, render) in renderers {
            guard let flag = arguments.firstIndex(of: name), flag + 1 < arguments.count else { continue }
            let directory = URL(fileURLWithPath: arguments[flag + 1], isDirectory: true)
            do {
                try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
                try render(directory)
            } catch {
                FileHandle.standardError.write(Data("Previews failed: \(error)\n".utf8))
                exit(1)
            }
            exit(0)
        }
        let app = NSApplication.shared
        let delegate = AppDelegate()
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        if DevBuild.isRunning, !DevBuild.takeOver() { exit(0) }
        app.run()
    }
}

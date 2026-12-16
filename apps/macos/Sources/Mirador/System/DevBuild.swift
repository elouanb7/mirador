import AppKit
import Darwin
import MiradorCore

/// « Mirador Dev », the app `apps/macos/dev.sh` builds next to the released one, to try the work
/// in progress with real sessions. It takes the released app's place while it runs:
///
/// - the released app quits first, then comes back when Mirador Dev quits;
/// - it listens where the released app listens, so Claude Code's hooks (which call the released
///   app's `mirador-hook`) reach it without any change in `~/.claude/settings.json`;
/// - it works on a copy of the released app's data, made again each time the released app ran in
///   between: nothing done here, nor a newer database, reaches the real one.
///
/// Sparkle stays off (no feed in its Info.plist): a new build replacing this one on disk is what
/// it offers to relaunch on (`AppUpdater`).
@MainActor
enum DevBuild {
    static let releasedIdentifier = "app.mirador.Mirador"
    private static let reopenKey = "dev.reopenReleasedApp"

    /// This process is Mirador Dev (its bundle's identifier).
    nonisolated static let isRunning = Bundle.main.bundleIdentifier == "app.mirador.Mirador.dev"

    /// The released app: /Applications first, since a bundle built in the repository carries the
    /// same identifier.
    static var releasedApp: URL? {
        let usual = URL(fileURLWithPath: "/Applications/Mirador.app", isDirectory: true)
        if Bundle(url: usual)?.bundleIdentifier == releasedIdentifier { return usual }
        return NSWorkspace.shared.urlForApplication(withBundleIdentifier: releasedIdentifier)
    }

    /// The helper Claude Code's hooks call: the released app's, never this build's, which a next
    /// build replaces.
    static var releasedHook: String? {
        guard let helper = releasedApp?.appendingPathComponent("Contents/Helpers/mirador-hook"),
              FileManager.default.isExecutableFile(atPath: helper.path) else { return nil }
        return helper.path
    }

    // MARK: Launch

    /// Before anything else starts. False when Mirador Dev must not start (the user keeps the
    /// released app, or it did not quit).
    static func takeOver() -> Bool {
        let running = NSRunningApplication.runningApplications(withBundleIdentifier: releasedIdentifier)
        if running.contains(where: { runsSessions($0.processIdentifier) }), !confirmSessionsStop() { return false }
        for app in running { app.terminate() }
        for app in running where !waitForExit(of: app.processIdentifier) {
            let alert = NSAlert()
            alert.messageText = tr("Mirador ne s’est pas fermé")
            alert.informativeText = tr("Quitter Mirador, puis ouvrir Mirador Dev à nouveau.")
            NSApp.activate()
            alert.runModal()
            return false
        }
        // Kept across a relaunch on a new build, when the released app is already closed.
        if !running.isEmpty { UserDefaults.standard.set(true, forKey: reopenKey) }
        useOwnData()
        return true
    }

    /// « Sessions sans éditeur » run in terminals of the released app and stop with it: its only
    /// children with a terminal.
    private static func runsSessions(_ pid: pid_t) -> Bool {
        var children = [pid_t](repeating: 0, count: 256)
        let count = proc_listchildpids(pid, &children, Int32(children.count * MemoryLayout<pid_t>.size))
        guard count > 0 else { return false }
        return children.prefix(Int(count)).contains { child in
            var info = proc_bsdinfo()
            let size = Int32(MemoryLayout<proc_bsdinfo>.size)
            guard child > 0, proc_pidinfo(child, PROC_PIDTBSDINFO, 0, &info, size) == size else { return false }
            return info.pbi_flags & UInt32(PROC_FLAG_CTTY) != 0
        }
    }

    private static func confirmSessionsStop() -> Bool {
        let alert = NSAlert()
        alert.messageText = tr("Mirador fait tourner des sessions")
        alert.informativeText = tr("Les sessions sans éditeur s’arrêtent quand Mirador Dev prend sa place. Leur conversation reste, à reprendre ensuite.")
        alert.addButton(withTitle: tr("Continuer"))
        alert.addButton(withTitle: tr("Annuler"))
        NSApp.activate()
        return alert.runModal() == .alertFirstButtonReturn
    }

    /// Up to ten seconds: the released app closes its sessions before it quits.
    private static func waitForExit(of pid: pid_t) -> Bool {
        for _ in 0..<100 {
            if kill(pid, 0) != 0 { return true }
            usleep(100_000)
        }
        return false
    }

    // MARK: Data

    private static let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first

    /// The core reads these two variables (`core/src/paths.rs`).
    private static func useOwnData() {
        guard let support else { return }
        let released = support.appendingPathComponent("Mirador", isDirectory: true)
        let own = support.appendingPathComponent("Mirador Dev", isDirectory: true)
        if lastWrite(in: released) > lastWrite(in: own) { copyData(from: released, to: own) }
        setenv("MIRADOR_DATA_DIR", own.path, 1)
        setenv("MIRADOR_SOCKET", released.appendingPathComponent("mirador.sock").path, 1)
    }

    private static let database = "mirador.db"

    private static func lastWrite(in folder: URL) -> Date {
        [database, database + "-wal"].compactMap { name in
            let path = folder.appendingPathComponent(name).path
            return try? FileManager.default.attributesOfItem(atPath: path)[.modificationDate] as? Date
        }.max() ?? .distantPast
    }

    /// The released app is closed here: its files do not move while they are copied. The copy is
    /// complete before it replaces the previous one.
    private static func copyData(from released: URL, to own: URL) {
        let files = FileManager.default
        let copy = own.deletingLastPathComponent().appendingPathComponent("Mirador Dev.new", isDirectory: true)
        do {
            try? files.removeItem(at: copy)
            try files.createDirectory(at: copy, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            for name in [database, database + "-wal", "chat-images"] {
                let source = released.appendingPathComponent(name)
                guard files.fileExists(atPath: source.path) else { continue }
                try files.copyItem(at: source, to: copy.appendingPathComponent(name))
            }
            try? files.removeItem(at: own)
            try files.moveItem(at: copy, to: own)
            copyPreferences()
        } catch {
            FileHandle.standardError.write(Data("Mirador Dev: data not copied: \(error)\n".utf8))
        }
    }

    /// The windows' places and the display choices, but not what macOS asks each app once.
    private static func copyPreferences() {
        let defaults = UserDefaults.standard
        guard let identifier = Bundle.main.bundleIdentifier,
              var values = defaults.persistentDomain(forName: releasedIdentifier) else { return }
        let own = defaults.persistentDomain(forName: identifier) ?? [:]
        for key in [reopenKey, AppModel.accessibilityAskedKey] { values[key] = own[key] }
        defaults.setPersistentDomain(values, forName: identifier)
    }

    // MARK: Quit

    /// Quitting Mirador Dev gives its place back to the released app, unless the Mac is logging
    /// out or shutting down.
    static func leave() {
        guard UserDefaults.standard.bool(forKey: reopenKey) else { return }
        UserDefaults.standard.set(false, forKey: reopenKey)
        guard !isSessionEnding, let releasedApp else { return }
        open(releasedApp)
    }

    /// Relaunches on the build that replaced this one; the released app stays closed.
    static func relaunch() {
        isRelaunching = true
        NSApp.terminate(nil)
    }

    /// Called as the app ends, once its sessions are stopped.
    static func willTerminate() {
        if isRelaunching { open(Bundle.main.bundleURL) } else { leave() }
    }

    private static var isRelaunching = false

    private static var isSessionEnding: Bool {
        // `kAEQuitReason`: only a logout, a restart or a shutdown gives one.
        NSAppleEventManager.shared().currentAppleEvent?
            .attributeDescriptor(forKeyword: AEKeyword(kAEQuitReason)) != nil
    }

    /// Opens `app` once this process is gone: it would find the socket still taken.
    private static func open(_ app: URL) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/sh")
        process.arguments = [
            "-c", "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; exec /usr/bin/open \"$2\"",
            "sh", String(ProcessInfo.processInfo.processIdentifier), app.path,
        ]
        try? process.run()
    }

    // MARK: New build

    /// When this build was made: the binary's date.
    static let launchedBuild = buildDate()

    static func buildDate() -> Date? {
        guard let path = Bundle.main.executablePath else { return nil }
        return try? FileManager.default.attributesOfItem(atPath: path)[.modificationDate] as? Date
    }

    /// « dev 17:52 », the build's name in the update notice.
    static func name(of build: Date) -> String {
        "dev \(build.formatted(date: .omitted, time: .shortened))"
    }
}

import AppKit
import ApplicationServices
import Carbon.HIToolbox
import MiradorCore
import Observation
import os

/// « Message de suivi depuis Mirador » (cahier des charges V2): types a short message into a
/// conversation that is open in Cursor. Fragile by nature, so behind a setting that is off by
/// default, and careful at every step:
///
/// 1. The core checks the message and the session (`followUpPlan`).
/// 2. The session's Cursor window comes to the front, then the extension's link brings the
///    conversation's tab.
/// 3. Nothing is typed unless Cursor is the frontmost app (bundle identifier) and the expected
///    window is its focused window.
/// 4. The extension's message box is found by its accessible name and focused. It must be empty
///    (its placeholder aside): a draft of the user's is never sent along.
/// 5. The text goes through the clipboard (⌘V, posted to Cursor only), and the user's clipboard
///    is put back. ↩ is pressed only once the box holds exactly the message, with the same
///    window and box still focused.
///
/// The model and the effort the user picked go the same way, just before the message, each as a
/// message of its own (`/model opus`, `/effort high`): steps 5 again in the same box.
///
/// Mirador sends only after the user's click (or ↩ in the field): never on its own.
@MainActor
@Observable
final class FollowUpSender {
    static let shared = FollowUpSender()

    enum Outcome: Equatable {
        case sent
        /// Nothing was typed, or the typing was stopped before ↩.
        case notSent(String)
        /// ↩ was pressed, but the box did not empty: the message may still be waiting in Cursor.
        case unconfirmed
        /// Mirador may not type into the editor (Accessibility): nothing was typed.
        case accessibilityMissing

        var message: String {
            switch self {
            case .sent: tr("Envoyé à Claude.")
            case .notSent(let reason): reason
            case .unconfirmed: tr("Message collé dans l’éditeur, envoi non confirmé.")
            case .accessibilityMissing: WindowRaiser.missingMessage
            }
        }
    }

    /// The session whose message is on its way, if any (one at a time).
    private(set) var sendingSession: String?
    /// Previews only: shows the fields without a running core.
    var previewEnabled = false

    @ObservationIgnored weak var model: AppModel?

    private init() {}

    /// The setting is on.
    var isEnabled: Bool {
        previewEnabled || (model?.settings?.followUpMessages ?? false)
    }

    // MARK: Sending

    /// `settings`: the commands that go first (`sessionChoiceCommands`).
    func send(_ text: String, after settings: [String] = [], toSession sessionId: String) async -> Outcome {
        guard sendingSession == nil else { return .notSent(tr("Un autre message est en cours d’envoi.")) }
        sendingSession = sessionId
        defer { sendingSession = nil }
        guard let model, let core = model.core else {
            return .notSent(tr("Le cœur de Mirador n’a pas démarré."))
        }

        // All checked before anything is typed.
        let plan: FollowUpPlan
        let texts: [String]
        do {
            plan = try core.followUpPlan(sessionId: sessionId, text: text)
            texts = try settings.map { try core.followUpPlan(sessionId: sessionId, text: $0).text } + [plan.text]
        } catch {
            return .notSent(coreErrorMessage(error))
        }
        guard WindowRaiser.isTrusted else {
            WindowRaiser.requestTrust()
            return .accessibilityMissing
        }
        let started = ContinuousClock.now
        // Once done, the user is back where they were (see `giveBack`).
        let previous = NSWorkspace.shared.frontmostApplication
        func mark(_ step: String) {
            Self.log.notice("\(step, privacy: .public): \(started.duration(to: .now), privacy: .public)")
        }

        // 2. The session's window (its workspace opened when it is closed), then its conversation.
        let editor: NSRunningApplication
        let window: WindowRaiser.EditorWindow
        let opened: Bool
        switch await Self.sessionWindow(core: core, plan: plan, sessionId: sessionId) {
        case .found(let app, let found, let justOpened): (editor, window, opened) = (app, found, justOpened)
        case .failure(let reason): return .notSent(reason)
        }
        mark("window")
        // Cursor builds the tree of its web content meanwhile (see `exposeWebContent`).
        let app = Element(AXUIElementCreateApplication(editor.processIdentifier))
        AXUIElementSetMessagingTimeout(app.element, 1.0)
        let restoreTree = Self.exposeWebContent(of: app)
        defer { restoreTree() }
        defer { Self.giveBack(to: previous, editor: editor, window: window) }

        let target = Element(window.element)
        guard WindowRaiser.raise(window, of: editor) else {
            return .notSent(tr("La fenêtre Cursor n’a pas pu passer devant : message non envoyé."))
        }

        // 3. Cursor in front, with the expected window focused: the extension's link goes to it.
        let expected = Front(bundleIdentifier: plan.editorBundleIdentifier, app: app, window: target)
        guard await Self.wait(seconds: 3, until: { expected.holds() }) else {
            return .notSent(tr("La fenêtre attendue n’est pas passée au premier plan : message non envoyé."))
        }
        func showsConversation() -> Bool {
            guard let name = plan.conversationTitle,
                  let title: String = WindowRaiser.attribute(target.element, kAXTitleAttribute)
            else { return false }
            return windowShowsConversation(windowTitle: title, conversationTitle: name)
        }
        if opened || !showsConversation() {
            if let failure = await Self.openConversation(core: core, sessionId: sessionId) {
                return .notSent(failure)
            }
            // The tab has come when the window's title names it. A window just opened must show
            // it (another conversation may come back with it); otherwise a name the title does
            // not show gets the extension's usual time.
            let shown = await Self.wait(seconds: opened ? 10 : Self.settleSeconds, until: { showsConversation() })
            if shown {
                try? await Task.sleep(for: .milliseconds(200))
            } else if opened {
                return .notSent(tr("La conversation ne s’est pas affichée dans \(plan.editorName) : message non envoyé."))
            }
        }
        mark("conversation")
        guard expected.holds() else {
            return .notSent(tr("La fenêtre attendue n’est plus au premier plan : message non envoyé."))
        }

        // 4. The message box.
        let search = await Self.findInput(app: app, window: target, label: plan.inputLabel)
        let input: Element
        switch search {
        case .found(let element): input = element
        case .ambiguous:
            return .notSent(tr("Plusieurs conversations sont visibles dans cette fenêtre : message non envoyé."))
        case .missing:
            return .notSent(tr("Zone de saisie de Claude introuvable dans \(plan.editorName) : message non envoyé."))
        }
        AXUIElementSetAttributeValue(input.element, kAXFocusedAttribute as CFString, kCFBooleanTrue)
        guard await Self.wait(seconds: 1, until: { expected.holds(focusedOn: input) }) else {
            return .notSent(tr("La zone de saisie de Claude n’a pas pris le focus : message non envoyé."))
        }
        guard Self.isEmpty(input) else {
            return .notSent(tr("Un brouillon attend déjà dans la zone de saisie : message non envoyé."))
        }
        mark("box")

        // 5. Paste, check, send.
        for (index, text) in texts.enumerated() {
            if index > 0 {
                // The extension takes the command in, then gives the box back empty.
                try? await Task.sleep(for: .milliseconds(300))
                guard await Self.wait(seconds: 2, until: { expected.holds(focusedOn: input) && Self.isEmpty(input) }) else {
                    return .notSent(Self.focusLost)
                }
            }
            guard expected.holds(focusedOn: input) else { return .notSent(Self.focusLost) }
            let clipboard = Clipboard.save()
            let ourCopy = Clipboard.put(text)
            Self.press(kVK_ANSI_V, flags: .maskCommand, to: editor.processIdentifier)
            let pasted = await Self.wait(seconds: 1.5) { Self.normalized(input) == Self.normalized(text) }
            clipboard.restore(ifStillOurs: ourCopy)
            guard pasted else {
                return .notSent(tr("Le texte n’a pas pu être collé dans \(plan.editorName) : message non envoyé."))
            }
            guard expected.holds(focusedOn: input) else { return .notSent(Self.focusLost) }
            Self.press(kVK_Return, flags: plan.sendWithModifier ? .maskCommand : [], to: editor.processIdentifier)
            let emptied = await Self.wait(seconds: 2) { Self.isEmpty(input) }
            mark(emptied ? "sent" : "unconfirmed")
            guard emptied else { return .unconfirmed }
        }
        return .sent
    }

    /// How long the extension gets to bring the conversation after its link, when the window's
    /// title cannot tell it has come.
    private static let settleSeconds = 1.5

    /// The steps' times, in the system log (`log show --info --predicate 'subsystem ==
    /// "app.mirador.Mirador"'`).
    private static let log = Logger(subsystem: "app.mirador.Mirador", category: "follow-up")

    private static var focusLost: String { tr("Le focus a quitté la zone de saisie de Claude : message non envoyé.") }

    /// The extension's link (`session=<id>`) brings the conversation's tab in the window in
    /// front. Off the main thread (it runs `open`). Returns the failure.
    private static func openConversation(core: MiradorCore, sessionId: String) async -> String? {
        await Task.detached {
            do {
                try core.openSessionLink(sessionId: sessionId)
                return nil
            } catch {
                return coreErrorMessage(error)
            }
        }.value
    }

    private enum WindowSearch {
        /// The editor, its window on the session, and whether Mirador just opened it.
        case found(NSRunningApplication, WindowRaiser.EditorWindow, Bool)
        case failure(String)
    }

    /// The editor's window on the session. When the editor or that window is closed, the
    /// session's workspace opens and Mirador waits for its window (20 s at most).
    private static func sessionWindow(core: MiradorCore, plan: FollowUpPlan, sessionId: String) async -> WindowSearch {
        if let (editor, window) = locateWindow(core: core, plan: plan, sessionId: sessionId) {
            return .found(editor, window, false)
        }
        let failure: String? = await Task.detached {
            do {
                try core.openSessionWorkspace(sessionId: sessionId)
                return nil
            } catch {
                return coreErrorMessage(error)
            }
        }.value
        if let failure { return .failure(failure) }
        let deadline = Date().addingTimeInterval(20)
        while Date() < deadline {
            try? await Task.sleep(for: .milliseconds(250))
            if let (editor, window) = locateWindow(core: core, plan: plan, sessionId: sessionId) {
                return .found(editor, window, true)
            }
        }
        return .failure(tr("La fenêtre \(plan.editorName) de cette session ne s’est pas ouverte : message non envoyé."))
    }

    private static func locateWindow(
        core: MiradorCore, plan: FollowUpPlan, sessionId: String
    ) -> (NSRunningApplication, WindowRaiser.EditorWindow)? {
        guard let editor = WindowRaiser.runningEditor(plan.editorBundleIdentifier) else { return nil }
        let windows = WindowRaiser.editorWindows(of: editor)
        guard let index = core.editorWindowForSession(sessionId: sessionId, windows: windows.map(\.info)),
              windows.indices.contains(Int(index))
        else { return nil }
        return (editor, windows[Int(index)])
    }

    /// After the message: a window that was minimized goes back to the Dock, and the app the user
    /// was in (Mirador, most often) comes back to the front.
    private static func giveBack(
        to previous: NSRunningApplication?, editor: NSRunningApplication, window: WindowRaiser.EditorWindow
    ) {
        if window.isMinimized {
            AXUIElementSetAttributeValue(window.element, kAXMinimizedAttribute as CFString, kCFBooleanTrue)
        }
        guard let previous, previous.processIdentifier != editor.processIdentifier else { return }
        if previous == NSRunningApplication.current {
            NSApp.activate()
        } else {
            previous.activate()
        }
    }

    // MARK: Front window

    /// What must hold before each keystroke: the editor is the frontmost app and the expected
    /// window is its focused window (and, once found, the message box has the focus).
    private struct Front {
        let bundleIdentifier: String
        let app: Element
        let window: Element

        @MainActor
        func holds(focusedOn input: Element? = nil) -> Bool {
            guard NSWorkspace.shared.frontmostApplication?.bundleIdentifier == bundleIdentifier,
                  let focusedWindow = WindowRaiser.elementAttribute(app.element, kAXFocusedWindowAttribute),
                  CFEqual(focusedWindow, window.element)
            else { return false }
            guard let input else { return true }
            guard let focused = WindowRaiser.elementAttribute(app.element, kAXFocusedUIElementAttribute)
            else { return false }
            return CFEqual(focused, input.element)
        }
    }

    // MARK: Message box

    private enum InputSearch: Sendable {
        case found(Element)
        case missing
        case ambiguous
    }

    /// Cursor (Electron) builds the accessibility tree of its web content only for assistive
    /// apps that ask: `AXManualAccessibility` is that request. Returns how to put it back.
    private static func exposeWebContent(of app: Element) -> () -> Void {
        let name = "AXManualAccessibility" as CFString
        let wasOn: Bool = WindowRaiser.attribute(app.element, name as String) ?? false
        guard !wasOn else { return {} }
        AXUIElementSetAttributeValue(app.element, name, kCFBooleanTrue)
        return { AXUIElementSetAttributeValue(app.element, name, kCFBooleanFalse) }
    }

    /// The message box in `window`: the focused element when it is the box, else the only box
    /// in the window. Retried while Cursor builds its tree (up to 3 s), off the main thread.
    private static func findInput(app: Element, window: Element, label: String) async -> InputSearch {
        let deadline = Date().addingTimeInterval(3)
        while true {
            let result = await Task.detached { Self.search(app: app, window: window, label: label) }.value
            if case .missing = result, Date() < deadline {
                try? await Task.sleep(for: .milliseconds(250))
                continue
            }
            return result
        }
    }

    /// Roles whose children never hold the message box: skipping them keeps the walk short
    /// (the file tree, the code editors, the messages).
    private nonisolated static let leafRoles: Set<String> = [
        kAXStaticTextRole, kAXImageRole, kAXButtonRole, kAXOutlineRole, kAXTableRole,
        kAXRowRole, kAXScrollBarRole, kAXMenuBarRole, kAXMenuButtonRole, kAXCheckBoxRole,
        kAXPopUpButtonRole, kAXTextFieldRole, kAXTextAreaRole,
    ]

    private nonisolated static func search(app: Element, window: Element, label: String) -> InputSearch {
        if let focused = elementValue(app.element, kAXFocusedUIElementAttribute),
           isInput(focused, label: label),
           let owner = elementValue(focused, kAXWindowAttribute), CFEqual(owner, window.element)
        {
            return .found(Element(focused))
        }
        var found: [AXUIElement] = []
        var queue: [AXUIElement] = [window.element]
        var visited = 0
        let deadline = Date().addingTimeInterval(2)
        while !queue.isEmpty, visited < 20_000, Date() < deadline {
            let element = queue.removeFirst()
            visited += 1
            if isInput(element, label: label) {
                found.append(element)
                continue
            }
            let role: String = stringValue(element, kAXRoleAttribute) ?? ""
            guard !leafRoles.contains(role) else { continue }
            var children: CFTypeRef?
            if AXUIElementCopyAttributeValue(element, kAXChildrenAttribute as CFString, &children) == .success,
               let list = children as? [AXUIElement]
            {
                queue.append(contentsOf: list)
            }
        }
        let visible = found.filter { hasArea($0) }
        if visible.count == 1 { return .found(Element(visible[0])) }
        if visible.count > 1 {
            let focused = visible.filter { boolValue($0, kAXFocusedAttribute) == true }
            return focused.count == 1 ? .found(Element(focused[0])) : .ambiguous
        }
        return .missing
    }

    /// A text box named like the extension's (`aria-label` becomes `AXDescription` in
    /// Chromium; the title is checked too).
    private nonisolated static func isInput(_ element: AXUIElement, label: String) -> Bool {
        let role: String? = stringValue(element, kAXRoleAttribute)
        guard role == kAXTextAreaRole || role == kAXTextFieldRole else { return false }
        return stringValue(element, kAXDescriptionAttribute) == label
            || stringValue(element, kAXTitleAttribute) == label
    }

    private nonisolated static func hasArea(_ element: AXUIElement) -> Bool {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, kAXSizeAttribute as CFString, &value) == .success,
              let value, CFGetTypeID(value) == AXValueGetTypeID()
        else { return false }
        var size = CGSize.zero
        return AXValueGetValue(value as! AXValue, .cgSize, &size) && size.width > 1 && size.height > 1
    }

    /// The box holds no text of the user's. The extension draws its placeholder (Claude Code's
    /// suggested reply included) with CSS `::before`, and Chromium puts that text in the box's
    /// value and character count: a box showing only it is empty.
    private static func isEmpty(_ input: Element) -> Bool {
        let count = numberValue(input.element, kAXNumberOfCharactersAttribute)
        let value = stringValue(input.element, kAXValueAttribute) ?? ""
        // Blank: a `<br>` left once everything was erased; harmless next to the message.
        if count == 0 || normalized(value).isEmpty { return true }
        return showsOnlyPlaceholder(input.element, value: value)
    }

    /// Chromium's tree for an empty box: a single group without DOM class (the `::before`),
    /// nothing in it editable, whose text is the whole value. Typed text is editable (its value
    /// is settable) and a mention chip is not wrapped in such a group: both stay drafts.
    private nonisolated static func showsOnlyPlaceholder(_ box: AXUIElement, value: String) -> Bool {
        let children = childElements(box)
        guard children.count == 1, let generated = children.first,
              stringValue(generated, kAXRoleAttribute) == kAXGroupRole,
              domClasses(generated)?.isEmpty == true,
              !containsEditable(generated, depth: 0)
        else { return false }
        let shown = normalized(text(of: generated, depth: 0))
        return !shown.isEmpty && shown == normalized(value)
    }

    /// An element under `element` (or itself) takes typing. Too deep counts as yes: that is not
    /// the placeholder's shape.
    private nonisolated static func containsEditable(_ element: AXUIElement, depth: Int) -> Bool {
        if isSettable(element, kAXValueAttribute) || depth > 4 { return true }
        return childElements(element).contains { containsEditable($0, depth: depth + 1) }
    }

    /// The static texts under `element`, end to end.
    private nonisolated static func text(of element: AXUIElement, depth: Int) -> String {
        if stringValue(element, kAXRoleAttribute) == kAXStaticTextRole {
            return stringValue(element, kAXValueAttribute) ?? ""
        }
        guard depth <= 4 else { return "" }
        return childElements(element).map { text(of: $0, depth: depth + 1) }.joined()
    }

    /// The box's text, trimmed, with its line breaks unified.
    private static func normalized(_ input: Element) -> String {
        normalized(stringValue(input.element, kAXValueAttribute) ?? "")
    }

    private nonisolated static func normalized(_ text: String) -> String {
        text.replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
            .replacingOccurrences(of: "\u{00A0}", with: " ")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    // MARK: Keys

    /// A key press posted to Cursor's process only: if another app came to the front meanwhile,
    /// it receives nothing.
    private static func press(_ key: Int, flags: CGEventFlags, to pid: pid_t) {
        let source = CGEventSource(stateID: .privateState)
        for isDown in [true, false] {
            guard let event = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(key), keyDown: isDown)
            else { continue }
            event.flags = flags
            event.postToPid(pid)
        }
    }

    /// Polls `condition` every 100 ms until it holds or `seconds` pass.
    private static func wait(seconds: Double, until condition: () -> Bool) async -> Bool {
        let deadline = Date().addingTimeInterval(seconds)
        while true {
            if condition() { return true }
            if Date() >= deadline { return false }
            try? await Task.sleep(for: .milliseconds(100))
        }
    }

    // MARK: Accessibility values

    private nonisolated static func stringValue(_ element: AXUIElement, _ name: String) -> String? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
        return value as? String
    }

    private nonisolated static func boolValue(_ element: AXUIElement, _ name: String) -> Bool? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
        return value as? Bool
    }

    private nonisolated static func numberValue(_ element: AXUIElement, _ name: String) -> Int? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
        return (value as? NSNumber)?.intValue
    }

    private nonisolated static func childElements(_ element: AXUIElement) -> [AXUIElement] {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, kAXChildrenAttribute as CFString, &value) == .success
        else { return [] }
        return (value as? [AXUIElement]) ?? []
    }

    /// The DOM classes Chromium gives each web element (`AXDOMClassList`).
    private nonisolated static func domClasses(_ element: AXUIElement) -> [String]? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, "AXDOMClassList" as CFString, &value) == .success
        else { return nil }
        return value as? [String]
    }

    private nonisolated static func isSettable(_ element: AXUIElement, _ name: String) -> Bool {
        var settable = DarwinBoolean(false)
        return AXUIElementIsAttributeSettable(element, name as CFString, &settable) == .success && settable.boolValue
    }

    private nonisolated static func elementValue(_ element: AXUIElement, _ name: String) -> AXUIElement? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success,
              let value, CFGetTypeID(value) == AXUIElementGetTypeID()
        else { return nil }
        return (value as! AXUIElement)
    }
}

/// An accessibility element carried across threads (the API is thread-safe; the type is not
/// marked Sendable).
private struct Element: @unchecked Sendable {
    let element: AXUIElement

    init(_ element: AXUIElement) {
        self.element = element
    }
}

/// The user's clipboard, put back after the paste.
@MainActor
private struct Clipboard {
    let items: [[NSPasteboard.PasteboardType: Data]]

    /// Clipboard managers skip what carries these types (nspasteboard.org).
    private static let transient = NSPasteboard.PasteboardType("org.nspasteboard.TransientType")
    private static let autoGenerated = NSPasteboard.PasteboardType("org.nspasteboard.AutoGeneratedType")

    static func save() -> Clipboard {
        let items = NSPasteboard.general.pasteboardItems ?? []
        return Clipboard(items: items.map { item in
            var data: [NSPasteboard.PasteboardType: Data] = [:]
            for type in item.types {
                if let value = item.data(forType: type) { data[type] = value }
            }
            return data
        })
    }

    /// Puts `text` on the clipboard; returns the clipboard's change count after the write.
    static func put(_ text: String) -> Int {
        let pasteboard = NSPasteboard.general
        pasteboard.clearContents()
        let item = NSPasteboardItem()
        item.setString(text, forType: .string)
        item.setData(Data(), forType: transient)
        item.setData(Data(), forType: autoGenerated)
        pasteboard.writeObjects([item])
        return pasteboard.changeCount
    }

    /// Puts the saved items back, unless something else wrote to the clipboard since `ours`.
    func restore(ifStillOurs ours: Int) {
        let pasteboard = NSPasteboard.general
        guard pasteboard.changeCount == ours else { return }
        pasteboard.clearContents()
        guard !items.isEmpty else { return }
        pasteboard.writeObjects(items.map { data in
            let item = NSPasteboardItem()
            for (type, value) in data { item.setData(value, forType: type) }
            return item
        })
    }
}

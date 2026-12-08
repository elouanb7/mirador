import AppKit
import Carbon.HIToolbox

/// A system-wide keyboard shortcut (default ⌃⌥Space) that calls a closure, through Carbon's
/// `RegisterEventHotKey`. No permission needed (unlike an event tap), and no dependency.
///
/// macOS 15 and later refuse shortcuts whose only modifiers are ⌥ or ⌥⇧: keep ⌃ or ⌘ in them.
/// Registration also fails when another app already holds the same shortcut (`isRegistered`).
@MainActor
final class GlobalShortcut {
    /// Whether macOS accepted the shortcut.
    private(set) var isRegistered = false

    private let identifier: UInt32
    private var hotKey: EventHotKeyRef?

    /// Registers `keyCode` (a virtual key code, `kVK_…`) with Carbon `modifiers`
    /// (`controlKey`, `optionKey`, `shiftKey`, `cmdKey`). `action` runs on the main thread.
    init(keyCode: UInt32, modifiers: UInt32, action: @escaping () -> Void) {
        identifier = Self.nextIdentifier
        Self.nextIdentifier += 1
        Self.installHandlerIfNeeded()
        Self.actions[identifier] = action

        var reference: EventHotKeyRef?
        let status = RegisterEventHotKey(
            keyCode, modifiers, EventHotKeyID(signature: Self.signature, id: identifier),
            GetEventDispatcherTarget(), 0, &reference)
        if status == noErr, let reference {
            hotKey = reference
            isRegistered = true
        } else {
            Self.actions[identifier] = nil
        }
    }

    /// The default shortcut, ⌃⌥Space.
    convenience init(action: @escaping () -> Void) {
        self.init(
            keyCode: UInt32(kVK_Space), modifiers: UInt32(controlKey | optionKey), action: action)
    }

    /// Releases the shortcut. Safe to call more than once.
    func unregister() {
        if let hotKey { UnregisterEventHotKey(hotKey) }
        hotKey = nil
        isRegistered = false
        Self.actions[identifier] = nil
    }

    isolated deinit {
        unregister()
    }

    // MARK: Parsing

    /// Reads a shortcut written with the menu symbols, such as « ⌃⌥Space » or « ⌘⇧K ».
    /// Modifiers: ⌃ ⌥ ⇧ ⌘ (or the words ctrl, control, alt, opt, option, shift, cmd, command,
    /// joined with « + »). Key: a character of the current keyboard layout (« K » is K on
    /// AZERTY too), Space, Return, Tab, Escape, Delete, F1…F12 or an arrow (← → ↑ ↓).
    /// Returns nil when the text has no key or no modifier.
    static func parse(_ text: String) -> (keyCode: UInt32, modifiers: UInt32)? {
        var rest = Substring(text.trimmingCharacters(in: .whitespaces))
        var modifiers = 0

        // Words first (« ctrl+alt+space »), then symbols (« ⌃⌥Space »).
        while let plus = rest.firstIndex(of: "+"), plus != rest.startIndex {
            let word = rest[..<plus].trimmingCharacters(in: .whitespaces).lowercased()
            guard let flag = modifierWords[word] else { break }
            modifiers |= flag
            rest = rest[rest.index(after: plus)...]
        }
        while let first = rest.first, let flag = modifierSymbols[first] {
            modifiers |= flag
            rest = rest.dropFirst()
        }

        let key = rest.trimmingCharacters(in: .whitespaces)
        guard modifiers != 0, !key.isEmpty, let keyCode = keyCode(for: key) else { return nil }
        return (UInt32(keyCode), UInt32(modifiers))
    }

    private static let modifierSymbols: [Character: Int] = [
        "⌃": controlKey, "⌥": optionKey, "⇧": shiftKey, "⌘": cmdKey,
    ]

    private static let modifierWords: [String: Int] = [
        "ctrl": controlKey, "control": controlKey, "⌃": controlKey,
        "alt": optionKey, "opt": optionKey, "option": optionKey, "⌥": optionKey,
        "shift": shiftKey, "⇧": shiftKey,
        "cmd": cmdKey, "command": cmdKey, "⌘": cmdKey,
    ]

    private static let namedKeys: [String: Int] = [
        "space": kVK_Space, "espace": kVK_Space, "␣": kVK_Space,
        "return": kVK_Return, "enter": kVK_Return, "entrée": kVK_Return, "↩": kVK_Return,
        "tab": kVK_Tab, "⇥": kVK_Tab,
        "escape": kVK_Escape, "esc": kVK_Escape, "⎋": kVK_Escape,
        "delete": kVK_Delete, "⌫": kVK_Delete,
        "left": kVK_LeftArrow, "←": kVK_LeftArrow,
        "right": kVK_RightArrow, "→": kVK_RightArrow,
        "up": kVK_UpArrow, "↑": kVK_UpArrow,
        "down": kVK_DownArrow, "↓": kVK_DownArrow,
        "f1": kVK_F1, "f2": kVK_F2, "f3": kVK_F3, "f4": kVK_F4, "f5": kVK_F5, "f6": kVK_F6,
        "f7": kVK_F7, "f8": kVK_F8, "f9": kVK_F9, "f10": kVK_F10, "f11": kVK_F11, "f12": kVK_F12,
    ]

    private static func keyCode(for key: String) -> Int? {
        if let named = namedKeys[key.lowercased()] { return named }
        guard key.count == 1 else { return nil }
        return layoutKeyCode(for: key.lowercased()) ?? ansiKeyCodes[key.lowercased()]
    }

    /// The key that types `character` on the current keyboard layout, without modifiers.
    private static func layoutKeyCode(for character: String) -> Int? {
        guard let source = TISCopyCurrentKeyboardLayoutInputSource()?.takeRetainedValue(),
            let pointer = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData)
        else { return nil }
        let data = Unmanaged<CFData>.fromOpaque(pointer).takeUnretainedValue() as Data
        let keyboardType = UInt32(LMGetKbdType())
        return data.withUnsafeBytes { buffer -> Int? in
            guard let layout = buffer.bindMemory(to: UCKeyboardLayout.self).baseAddress
            else { return nil }
            for code in 0..<128 {
                var deadKeys: UInt32 = 0
                var length = 0
                var characters = [UniChar](repeating: 0, count: 4)
                let status = UCKeyTranslate(
                    layout, UInt16(code), UInt16(kUCKeyActionDisplay), 0, keyboardType,
                    OptionBits(kUCKeyTranslateNoDeadKeysBit), &deadKeys, characters.count,
                    &length, &characters)
                guard status == noErr, length > 0 else { continue }
                let typed = String(utf16CodeUnits: characters, count: length).lowercased()
                if typed == character { return code }
            }
            return nil
        }
    }

    /// US positions, when the layout cannot be read.
    private static let ansiKeyCodes: [String: Int] = [
        "a": kVK_ANSI_A, "b": kVK_ANSI_B, "c": kVK_ANSI_C, "d": kVK_ANSI_D, "e": kVK_ANSI_E,
        "f": kVK_ANSI_F, "g": kVK_ANSI_G, "h": kVK_ANSI_H, "i": kVK_ANSI_I, "j": kVK_ANSI_J,
        "k": kVK_ANSI_K, "l": kVK_ANSI_L, "m": kVK_ANSI_M, "n": kVK_ANSI_N, "o": kVK_ANSI_O,
        "p": kVK_ANSI_P, "q": kVK_ANSI_Q, "r": kVK_ANSI_R, "s": kVK_ANSI_S, "t": kVK_ANSI_T,
        "u": kVK_ANSI_U, "v": kVK_ANSI_V, "w": kVK_ANSI_W, "x": kVK_ANSI_X, "y": kVK_ANSI_Y,
        "z": kVK_ANSI_Z, "0": kVK_ANSI_0, "1": kVK_ANSI_1, "2": kVK_ANSI_2, "3": kVK_ANSI_3,
        "4": kVK_ANSI_4, "5": kVK_ANSI_5, "6": kVK_ANSI_6, "7": kVK_ANSI_7, "8": kVK_ANSI_8,
        "9": kVK_ANSI_9,
    ]

    // MARK: Carbon event handler (one for all shortcuts)

    /// « MRDR », to recognize Mirador's hot keys.
    nonisolated private static let signature: OSType = 0x4D52_4452
    private static var nextIdentifier: UInt32 = 1
    private static var actions: [UInt32: () -> Void] = [:]
    private static var handlerInstalled = false

    private static func installHandlerIfNeeded() {
        guard !handlerInstalled else { return }
        var pressed = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        let status = InstallEventHandler(
            GetEventDispatcherTarget(),
            { _, event, _ -> OSStatus in
                guard let event else { return OSStatus(eventNotHandledErr) }
                var hotKeyID = EventHotKeyID()
                let status = GetEventParameter(
                    event, EventParamName(kEventParamDirectObject),
                    EventParamType(typeEventHotKeyID), nil,
                    MemoryLayout<EventHotKeyID>.size, nil, &hotKeyID)
                guard status == noErr, hotKeyID.signature == GlobalShortcut.signature else {
                    return OSStatus(eventNotHandledErr)
                }
                let identifier = hotKeyID.id
                // Carbon delivers hot keys on the main thread's event loop.
                if Thread.isMainThread {
                    MainActor.assumeIsolated { GlobalShortcut.fire(identifier) }
                } else {
                    Task { @MainActor in GlobalShortcut.fire(identifier) }
                }
                return noErr
            },
            1, &pressed, nil, nil)
        handlerInstalled = status == noErr
    }

    private static func fire(_ identifier: UInt32) {
        actions[identifier]?()
    }
}

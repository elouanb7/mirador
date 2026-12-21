import AppKit
import MiradorCore
import SwiftTerm
import SwiftUI

/// A terminal on screen: SwiftTerm draws it and reads the keyboard, the core holds the shell.
/// It draws what the shell wrote so far, then follows; the same terminal may show in two windows.
struct ShellView: NSViewRepresentable {
    let line: any ShellLine
    let state: TerminalState
    let size: CGSize

    @Environment(\.colorScheme) private var scheme

    func makeNSView(context: Context) -> ShellScreen {
        let screen = ShellScreen(line: line, state: state, size: size)
        screen.paint(for: scheme)
        screen.drawNew()
        state.screens.add(screen)
        return screen
    }

    func updateNSView(_ screen: ShellScreen, context: Context) {
        screen.paint(for: scheme)
    }
}

final class ShellScreen: SwiftTerm.TerminalView {
    let line: any ShellLine
    private let state: TerminalState
    /// The place of what the shell wrote after what is drawn; nil before the first drawing.
    private var next: UInt64?
    private var painted: ColorScheme?
    /// What the shell wrote before is drawn again: the questions its programs asked the terminal
    /// then had their answer, and their bells rang. Set around `feed`, which reads all of it
    /// before returning, on the main thread.
    nonisolated(unsafe) private var isRetelling = false

    init(line: any ShellLine, state: TerminalState, size: CGSize) {
        self.line = line
        self.state = state
        super.init(frame: CGRect(origin: .zero, size: size), font: .monospacedSystemFont(ofSize: 12, weight: .regular))
        terminalDelegate = self
        // ⌥ writes what the keyboard has under it ({, [, |, ~ on a French one), and still moves
        // by a word with the arrows.
        optionAsMetaKey = false
        optionAsMetaKeyForFunctionalKeys = true
        bellStyle = .visual
        minimumContrastRatio = 4.5
        setAccessibilityLabel(tr("Terminal"))
        tellSize()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    /// Draws what the shell wrote since the last time.
    func drawNew() {
        guard let output = line.output(from: next) else { return }
        isRetelling = next == nil || output.startsOver
        if output.startsOver, next != nil {
            resetToInitialState()
            painted.map(install)
        }
        next = output.next
        feed(byteArray: [UInt8](output.bytes)[...])
        isRetelling = false
    }

    func paint(for scheme: ColorScheme) {
        guard painted != scheme else { return }
        painted = scheme
        install(scheme)
    }

    private func install(_ scheme: ColorScheme) {
        let colors = ShellColors(scheme)
        nativeForegroundColor = colors.ink
        nativeBackgroundColor = colors.paper
        caretColor = colors.caret
        selectedTextBackgroundColor = colors.selection
        installColors(colors.ansi)
    }

    private func tellSize() {
        guard let size = terminalInputStateSnapshot()?.dimensions else { return }
        line.resize(rows: size.rows, cols: size.cols)
    }

    /// The lines on screen (the checks).
    var shownText: String { visibleRowsText(0..<1000).joined(separator: "\n") }

    // MARK: The keyboard

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        takeKeyboardIfAsked()
    }

    /// Only when the user just opened or picked this terminal: going to a conversation leaves the
    /// keyboard to its composer.
    func takeKeyboardIfAsked() {
        guard state.takesKeyboard == line.id, let window, window.isKeyWindow || !NSApp.isActive else { return }
        state.takesKeyboard = nil
        window.makeFirstResponder(self)
    }

    // MARK: What the shell's programs ask of the terminal

    nonisolated override func send(source: Terminal, data: ArraySlice<UInt8>) {
        if !isRetelling { super.send(source: source, data: data) }
    }

    nonisolated override func bell(source: Terminal) {
        if !isRetelling { super.bell(source: source) }
    }
}

extension ShellScreen: TerminalViewDelegate {
    func send(source: SwiftTerm.TerminalView, data: ArraySlice<UInt8>) { line.write(Array(data)) }

    func sizeChanged(source: SwiftTerm.TerminalView, newCols: Int, newRows: Int) {
        line.resize(rows: newRows, cols: newCols)
    }

    // The tab shows what runs. The clipboard stays the user's: ⌘C and ⌘V only, a program that
    // asks for it gets nothing.
    func setTerminalTitle(source: SwiftTerm.TerminalView, title: String) {}
    func hostCurrentDirectoryUpdate(source: SwiftTerm.TerminalView, directory: String?) {}
    func scrolled(source: SwiftTerm.TerminalView, position: Double) {}
    func rangeChanged(source: SwiftTerm.TerminalView, startY: Int, endY: Int) {}
}

/// The charter's paper and ink, and the sixteen colors programs name, readable on that paper.
private struct ShellColors {
    let ink, paper, caret, selection: NSColor
    let ansi: [SwiftTerm.Color]

    init(_ scheme: ColorScheme) {
        let isDark = scheme == .dark
        let appearance = NSAppearance(named: isDark ? .darkAqua : .aqua)
        func resolved(_ color: SwiftUI.Color) -> NSColor {
            var found = NSColor(color)
            appearance?.performAsCurrentDrawingAppearance {
                found = NSColor(color).usingColorSpace(.sRGB) ?? found
            }
            return found
        }
        ink = resolved(Palette.ink)
        paper = resolved(Palette.paper)
        caret = resolved(Palette.run)
        selection = resolved(Palette.runSoft)
        ansi = (isDark ? Self.dark : Self.light).map { hex in
            SwiftTerm.Color(
                red: UInt16(hex >> 16 & 0xff) * 257, green: UInt16(hex >> 8 & 0xff) * 257, blue: UInt16(hex & 0xff) * 257)
        }
    }

    /// Black, red, green, yellow, blue, magenta, cyan, white, then the same, bright.
    private static let light: [UInt32] = [
        0x1d1d1f, 0xa3262a, 0x1e7d45, 0x7f5600, 0x1f5fbf, 0x8a3ea8, 0x0f6876, 0x5e5e63,
        0x6e6e73, 0xb83227, 0x1b7640, 0x8a5a00, 0x2766cc, 0x9445b3, 0x117080, 0x1d1d1f,
    ]
    private static let dark: [UInt32] = [
        0x48484a, 0xff8a84, 0x32d74b, 0xf0c45c, 0x7fb2ff, 0xd7a0f0, 0x6fd3e0, 0xd6d6da,
        0x98989d, 0xffa49f, 0x7be495, 0xffdf8a, 0xa6caff, 0xe6bfff, 0xa0e8f0, 0xffffff,
    ]
}

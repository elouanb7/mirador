import MiradorCore
import SwiftUI

/// « Terminal », in the header of a conversation: opens and folds the drawer. A dot when a
/// command runs while it is folded.
struct TerminalToggle: View {
    let sessionId: String
    let action: () -> Void

    @Environment(\.terminalModel) private var model

    var body: some View {
        if let model {
            let state = model.terminals
            let isOpen = state.opened.contains(sessionId)
            let running = (state.lists[sessionId] ?? []).compactMap(\.command)
            ChatIconButton(label: label(isOpen: isOpen, running: running), systemImage: "terminal", isOn: isOpen, action: action)
                .overlay(alignment: .topTrailing) {
                    if !isOpen, !running.isEmpty {
                        Circle()
                            .fill(Palette.run)
                            .frame(width: 6, height: 6)
                            .padding(4)
                            .allowsHitTesting(false)
                            .accessibilityHidden(true)
                    }
                }
                .task(id: TerminalReading(sessionId: sessionId, revision: state.revision)) {
                    await model.readTerminals(of: sessionId)
                }
        }
    }

    private func label(isOpen: Bool, running: [String]) -> String {
        if isOpen { return tr("Replier le terminal (⌃⌥T)") }
        return running.isEmpty
            ? tr("Terminal : un shell dans le dossier de la session (⌃⌥T)")
            : tr("Terminal : \(running.joined(separator: ", ")) (⌃⌥T)")
    }
}

/// The same in the menu of a narrow window.
struct TerminalMenuItem: View {
    let sessionId: String
    let action: () -> Void

    @Environment(\.terminalModel) private var model

    var body: some View {
        if let model {
            Toggle(tr("Terminal"), isOn: Binding(
                get: { model.terminals.opened.contains(sessionId) }, set: { _ in action() }))
        }
    }
}

/// The terminals of a session's folder, under its conversation.
struct TerminalDrawer: View {
    let sessionId: String?
    let onFold: () -> Void

    @Environment(\.terminalModel) private var model

    var body: some View {
        if let model, let sessionId, model.terminals.opened.contains(sessionId) {
            let state = model.terminals
            TerminalPanel(
                terminals: state.lists[sessionId] ?? [],
                front: state.front(of: sessionId),
                isOpening: state.opening.contains(sessionId),
                error: state.errors[sessionId],
                state: state,
                line: { model.line(to: $0) },
                onPick: { model.pickTerminal($0, of: sessionId) },
                onOpen: { Task { await model.openTerminal(for: sessionId) } },
                onClose: { id in Task { await model.closeTerminal(id, of: sessionId) } },
                onFold: onFold
            )
            .task(id: TerminalReading(sessionId: sessionId, revision: state.revision)) {
                // What runs in each, on its tab, while the drawer is there to be seen.
                while !Task.isCancelled {
                    await model.readTerminals(of: sessionId)
                    try? await Task.sleep(for: .seconds(3))
                }
            }
        }
    }
}

private struct TerminalReading: Equatable {
    let sessionId: String
    let revision: UInt64
}

private struct TerminalPanel: View {
    let terminals: [SessionTerminalView]
    let front: SessionTerminalView?
    let isOpening: Bool
    let error: String?
    let state: TerminalState
    let line: (String) -> (any ShellLine)?
    let onPick: (String) -> Void
    let onOpen: () -> Void
    let onClose: (String) -> Void
    let onFold: () -> Void

    /// The terminal ✕ was clicked on while a command runs in it.
    @State private var closing: SessionTerminalView?
    /// On screen: less than `state.height` when the window has no room for it.
    @State private var shownHeight: CGFloat = 0
    @State private var heightAtDrag: CGFloat?

    var body: some View {
        VStack(spacing: 0) {
            bar
            if let error {
                Text(error)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.danger)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Theme.Space.s4)
                    .padding(.vertical, Theme.Space.s2)
            }
            screen
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .frame(minHeight: TerminalState.minHeight, idealHeight: state.height, maxHeight: state.height)
        .background(Palette.paper)
        .overlay(alignment: .top) { edge }
        .onGeometryChange(for: CGFloat.self, of: \.size.height) { shownHeight = $0 }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Terminal"))
        .alert(
            tr("Fermer ce terminal ?"),
            isPresented: Binding(get: { closing != nil }, set: { if !$0 { closing = nil } }),
            presenting: closing
        ) { terminal in
            Button(tr("Arrêter et fermer"), role: .destructive) { onClose(terminal.id) }
            Button(tr("Annuler"), role: .cancel) {}
        } message: { terminal in
            Text(tr("\(terminal.command ?? "") y tourne encore et s’arrêtera."))
        }
    }

    /// The line above, dragged to give the terminal more or less room.
    private var edge: some View {
        Rectangle()
            .fill(Palette.line)
            .frame(height: 1)
            .frame(height: 9, alignment: .center)
            .contentShape(Rectangle())
            .offset(y: -4)
            .pointerStyle(.rowResize)
            .gesture(
                DragGesture(minimumDistance: 1, coordinateSpace: .global)
                    .onChanged { value in
                        let start = heightAtDrag ?? shownHeight
                        heightAtDrag = start
                        state.height = min(1200, max(TerminalState.minHeight, start - value.translation.height))
                    }
                    .onEnded { _ in
                        heightAtDrag = nil
                        // Dragged past what the window could give.
                        state.height = max(TerminalState.minHeight, shownHeight)
                    }
            )
            .accessibilityHidden(true)
    }

    private var bar: some View {
        HStack(spacing: Theme.Space.s1) {
            ForEach(Array(terminals.enumerated()), id: \.element.id) { index, terminal in
                TerminalTab(
                    title: title(of: terminal, at: index),
                    isFront: terminal.id == front?.id,
                    onPick: { onPick(terminal.id) },
                    onClose: { close(terminal) }
                )
            }
            ChatIconButton(label: tr("Nouveau terminal"), systemImage: "plus", size: 24, action: onOpen)
                .disabled(isOpening)
            Spacer(minLength: Theme.Space.s2)
            if let front {
                Text(abbreviated(front.folder))
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .truncationMode(.head)
                    .help(front.folder)
                    .layoutPriority(-1)
            }
            ChatIconButton(label: tr("Replier le terminal (⌃⌥T)"), systemImage: "chevron.down", size: 24, action: onFold)
        }
        .padding(.leading, Theme.Space.s3)
        .padding(.trailing, Theme.Space.s2)
        .frame(height: 34)
    }

    @ViewBuilder
    private var screen: some View {
        if let front, let line = line(front.id) {
            VStack(spacing: 0) {
                GeometryReader { proxy in
                    ShellView(line: line, state: state, size: proxy.size)
                }
                .id(front.id)
                .padding(.leading, Theme.Space.s4)
                .padding(.trailing, Theme.Space.s1)
                .padding(.bottom, Theme.Space.s2)
                if !front.isRunning {
                    Text(tr("Le shell s’est arrêté aussitôt."))
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink2)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, Theme.Space.s4)
                        .padding(.bottom, Theme.Space.s2)
                }
            }
        } else if isOpening {
            BusyIndicator()
        } else {
            Color.clear
        }
    }

    private func close(_ terminal: SessionTerminalView) {
        if terminal.command == nil { onClose(terminal.id) } else { closing = terminal }
    }

    /// « pnpm dev » while it runs, else its number when there are several.
    private func title(of terminal: SessionTerminalView, at index: Int) -> String {
        terminal.command ?? (terminals.count > 1 ? tr("Terminal \(index + 1)") : tr("Terminal"))
    }

    private func abbreviated(_ path: String) -> String { (path as NSString).abbreviatingWithTildeInPath }
}

private struct TerminalTab: View {
    let title: String
    let isFront: Bool
    let onPick: () -> Void
    let onClose: () -> Void

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: Theme.Space.s1) {
            Button(action: onPick) {
                Text(title)
                    .font(.system(size: 12, weight: isFront ? .medium : .regular))
                    .foregroundStyle(isFront ? Palette.ink : Palette.ink2)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .frame(maxWidth: 180, alignment: .leading)
                    .fixedSize(horizontal: true, vertical: false)
                    .settlesSmallText()
                    .frame(height: 24)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(title)
            .accessibilityAddTraits(isFront ? .isSelected : [])
            ChatIconButton(label: tr("Fermer ce terminal"), systemImage: "xmark", size: 18, action: onClose)
                .opacity(isHovered || isFront ? 1 : 0)
        }
        .padding(.leading, Theme.Space.s2)
        .padding(.trailing, 3)
        .background(
            RoundedRectangle(cornerRadius: 6, style: .continuous)
                .fill(isFront ? Palette.controlFill : isHovered ? Palette.hover : .clear)
        )
        .onHover { isHovered = $0 }
        .contextMenu { Button(tr("Fermer ce terminal"), action: onClose) }
    }
}

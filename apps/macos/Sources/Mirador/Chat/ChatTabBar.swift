import AppKit
import MiradorCore
import SwiftUI

/// A tab of a detached window, as its bar shows it.
struct ChatTabItem: Identifiable, Equatable {
    let id: UUID
    var title: String
    /// « ATE·PORTAIL », on hover.
    var place: String? = nil
    /// Nil for a new conversation.
    var state: SessionState? = nil
    var isSelected = false
}

/// Another detached window, by the title of the conversation it shows.
struct ChatWindowChoice: Identifiable, Equatable {
    let id: UUID
    let title: String
}

struct ChatTabActions {
    /// « + », ⌘T: a new conversation in its own tab.
    var new: () -> Void = {}
    var select: (UUID) -> Void = { _ in }
    var close: (UUID) -> Void = { _ in }
    var move: (UUID, Int) -> Void = { _, _ in }
    /// A tab follows the pointer out of its bar, then is back in it.
    var dragOut: (ChatTabItem) -> Void = { _ in }
    var dragBack: () -> Void = {}
    /// Dropped out of its bar: in another window, or in one of its own.
    var drop: (UUID) -> Void = { _ in }
    /// « Déplacer dans… »: to another window, or to one of its own (nil).
    var moveTo: (UUID, UUID?) -> Void = { _, _ in }
    /// « Regrouper les fenêtres ».
    var gather: () -> Void = {}
}

/// « Déplacer dans l’autre fenêtre », « Déplacer dans une nouvelle fenêtre »: what dragging the
/// tab does.
struct ChatTabMoveItems: View {
    let tab: UUID
    /// Its window has other tabs: it can leave it for one of its own.
    let canLeave: Bool
    let windows: [ChatWindowChoice]
    let move: (UUID, UUID?) -> Void

    var body: some View {
        if windows.count == 1 {
            Button(tr("Déplacer dans l’autre fenêtre")) { move(tab, windows[0].id) }
        } else if windows.count > 1 {
            Menu(tr("Déplacer dans la fenêtre")) {
                ForEach(windows) { window in
                    Button(window.title) { move(tab, window.id) }
                }
            }
        }
        if canLeave {
            Button(tr("Déplacer dans une nouvelle fenêtre")) { move(tab, nil) }
        }
    }
}

/// The tabs of a detached window, under its header from the second one on, or as soon as there is
/// another window to take its only tab to. Dragged along the bar a tab changes place; out of it,
/// it goes to the window it is dropped on, or to a new one. A right click offers the same.
struct ChatTabBar: View {
    let tabs: [ChatTabItem]
    var windows: [ChatWindowChoice] = []
    let actions: ChatTabActions

    static let height: CGFloat = 34
    private static let gap: CGFloat = 2
    private static let side: CGFloat = 8
    /// How far from the bar the pointer takes the tab out.
    private static let reach: CGFloat = 22

    /// The tab under the pointer's drag.
    private struct Drag: Equatable {
        let id: UUID
        /// The pointer from the tab's left edge.
        let grab: CGFloat
        var x: CGFloat
        var isOut = false
    }

    @State private var drag: Drag?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.chatStaticRendering) private var isStatic

    var body: some View {
        GeometryReader { proxy in
            let width = tabWidth(in: proxy.size.width)
            if isStatic {
                row(width: width)
            } else {
                ScrollViewReader { scroller in
                    ScrollView(.horizontal) { row(width: width) }
                        .scrollIndicators(.never)
                        .scrollBounceBehavior(.basedOnSize)
                        .onChange(of: tabs.first(where: \.isSelected)?.id, initial: true) { _, id in
                            if let id, drag == nil { scroller.scrollTo(id) }
                        }
                }
            }
        }
        .frame(height: Self.height)
        .background(Palette.sidebar)
        .overlay(alignment: .bottom) { Rectangle().fill(Palette.line).frame(height: 1) }
        // From the editor, one click is enough: as the header above.
        .allowsWindowActivationEvents(true)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Onglets"))
    }

    private func row(width: CGFloat) -> some View {
        HStack(spacing: Self.gap) {
            ForEach(Array(tabs.enumerated()), id: \.element.id) { index, tab in
                ChatTabView(
                    tab: tab, isLifted: drag?.id == tab.id,
                    onSelect: { actions.select(tab.id) }, onClose: { actions.close(tab.id) })
                    .frame(width: width)
                    .opacity(drag?.id == tab.id && drag?.isOut == true ? 0.35 : 1)
                    .offset(x: offset(of: tab, at: index, width: width))
                    .zIndex(drag?.id == tab.id ? 1 : 0)
                    .gesture(dragGesture(tab, at: index, width: width))
                    .contextMenu {
                        ChatTabMoveItems(tab: tab.id, canLeave: tabs.count > 1, windows: windows, move: actions.moveTo)
                        Divider()
                        Button(tr("Fermer l’onglet")) { actions.close(tab.id) }
                    }
                    .id(tab.id)
                    .accessibilityAction(named: tr("Déplacer à gauche")) { if index > 0 { actions.move(tab.id, index - 1) } }
                    .accessibilityAction(named: tr("Déplacer à droite")) {
                        if index + 1 < tabs.count { actions.move(tab.id, index + 1) }
                    }
            }
        }
        .padding(.horizontal, Self.side)
        .frame(height: Self.height)
        .coordinateSpace(.named(Self.space))
        .animation(reduceMotion ? nil : .easeOut(duration: 0.16), value: tabs.map(\.id))
    }

    private static let space = "chat.tabs"

    private func tabWidth(in room: CGFloat) -> CGFloat {
        let count = CGFloat(max(1, tabs.count))
        return min(220, max(92, (room - 2 * Self.side - (count - 1) * Self.gap) / count))
    }

    private func left(of index: Int, width: CGFloat) -> CGFloat {
        Self.side + CGFloat(index) * (width + Self.gap)
    }

    /// The dragged tab stays under the pointer, whichever place it has taken.
    private func offset(of tab: ChatTabItem, at index: Int, width: CGFloat) -> CGFloat {
        guard let drag, drag.id == tab.id, !drag.isOut else { return 0 }
        return drag.x - drag.grab - left(of: index, width: width)
    }

    private func dragGesture(_ tab: ChatTabItem, at index: Int, width: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 4, coordinateSpace: .named(Self.space))
            .onChanged { value in
                if drag?.id != tab.id {
                    drag = Drag(id: tab.id, grab: value.startLocation.x - left(of: index, width: width), x: value.location.x)
                    actions.select(tab.id)
                }
                let isOut = value.location.y < -Self.reach || value.location.y > Self.height + Self.reach
                    || value.location.x < -Self.reach
                    || value.location.x > left(of: tabs.count, width: width) + width + Self.reach
                drag?.x = value.location.x
                if isOut {
                    actions.dragOut(tab)
                } else {
                    if drag?.isOut == true { actions.dragBack() }
                    reorder(tab, width: width)
                }
                if drag?.isOut != isOut { drag?.isOut = isOut }
            }
            .onEnded { _ in
                let wasOut = drag?.isOut == true
                withAnimation(reduceMotion ? nil : .easeOut(duration: 0.16)) { drag = nil }
                if wasOut { actions.drop(tab.id) }
            }
    }

    /// The place whose middle the dragged tab's has passed.
    private func reorder(_ tab: ChatTabItem, width: CGFloat) {
        guard let drag, let index = tabs.firstIndex(where: { $0.id == tab.id }) else { return }
        let middle = drag.x - drag.grab + width / 2
        let target = min(max(0, Int((middle - Self.side) / (width + Self.gap))), tabs.count - 1)
        if target != index { actions.move(tab.id, target) }
    }
}

private struct ChatTabView: View {
    let tab: ChatTabItem
    let isLifted: Bool
    let onSelect: () -> Void
    let onClose: () -> Void

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: 6) {
            ChatTabLabel(tab: tab)
            Spacer(minLength: 0)
            // Its room is kept: the title does not move as the pointer passes.
            Button(action: onClose) {
                Image(systemName: "xmark")
                    .font(.system(size: 8, weight: .bold))
                    .foregroundStyle(Palette.ink2)
                    .frame(width: 18, height: 18)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .opacity(isHovered || tab.isSelected ? 1 : 0)
            .help(tr("Fermer l’onglet (⌘W)"))
            .accessibilityLabel(tr("Fermer l’onglet « \(tab.title) »"))
        }
        .padding(.leading, 10)
        .padding(.trailing, 4)
        .frame(height: 26)
        .background {
            let shape = RoundedRectangle(cornerRadius: 7, style: .continuous)
            shape
                .fill(tab.isSelected ? Palette.paper : isHovered ? Palette.hover : .clear)
                .shadow(color: .black.opacity(isLifted ? 0.18 : 0), radius: 5, y: 2)
                .overlay { if tab.isSelected { shape.strokeBorder(Palette.line, lineWidth: 1) } }
        }
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        .onTapGesture(perform: onSelect)
        .help([tab.title, tab.place].compactMap { $0 }.joined(separator: "\n"))
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tab.title)
        .accessibilityAddTraits(tab.isSelected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction(.default, onSelect)
    }
}

/// The shape of its state and its title; « + » for a new conversation.
private struct ChatTabLabel: View {
    let tab: ChatTabItem

    var body: some View {
        HStack(spacing: 6) {
            Group {
                if let state = tab.state {
                    StateGlyph(state: state, size: 9)
                } else {
                    Image(systemName: "square.and.pencil")
                        .font(.system(size: 10))
                        .foregroundStyle(Palette.ink3)
                        .accessibilityHidden(true)
                }
            }
            .frame(width: 11)
            Text(tab.title)
                .font(.system(size: 12))
                .foregroundStyle(tab.isSelected ? Palette.ink : Palette.ink2)
                .lineLimit(1)
                .truncationMode(.tail)
        }
    }
}

/// The tab that follows the pointer once out of its bar, over every window.
@MainActor
final class ChatTabGhost {
    private static let size = NSSize(width: 220, height: 34)
    private var panel: NSPanel?

    func show(_ tab: ChatTabItem, at point: NSPoint) {
        let panel = panel ?? makePanel(tab)
        self.panel = panel
        panel.setFrameOrigin(NSPoint(x: point.x - 40, y: point.y - Self.size.height / 2))
        if !panel.isVisible { panel.orderFrontRegardless() }
    }

    func hide() {
        panel?.orderOut(nil)
        panel = nil
    }

    private func makePanel(_ tab: ChatTabItem) -> NSPanel {
        let panel = NSPanel(
            contentRect: NSRect(origin: .zero, size: Self.size), styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered, defer: false)
        panel.level = .popUpMenu
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.ignoresMouseEvents = true
        panel.isReleasedWhenClosed = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        var shown = tab
        shown.isSelected = true
        let label = ChatTabLabel(tab: shown)
            .padding(.horizontal, 12)
            .frame(width: Self.size.width, height: Self.size.height, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(Palette.overlay))
            .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(Palette.line, lineWidth: 1))
        panel.contentView = NSHostingView(rootView: label)
        return panel
    }
}

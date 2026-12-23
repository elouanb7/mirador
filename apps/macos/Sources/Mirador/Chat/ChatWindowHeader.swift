import MiradorCore
import SwiftUI

/// The header of the detached conversation, which is also its window's title bar: the title
/// (a click lists the conversations), its project and state, its tokens, « + », « … », the pin
/// and « Réintégrer ». Dragged, it moves the window.
struct ChatWindowHeader: View {
    let title: String
    let subtitle: String
    let state: SessionState?
    let tokens: SessionTokensView?
    let style: ChatWindowStyle
    /// Room for the window's three buttons.
    let leading: CGFloat
    /// The conversations, under the title; nil when they show beside the thread.
    let list: AnyView?
    /// What the wide chat has as buttons; nil when there is nothing to offer.
    let menu: AnyView?
    let actions: ChatActions

    static let height: CGFloat = 48

    @State private var isHovered = false

    var body: some View {
        HStack(alignment: .top, spacing: 2) {
            titleArea
                .layoutPriority(1)
            Spacer(minLength: Theme.Space.s1)
            HStack(spacing: 2) {
                if let tokens, !tokens.totalShort.isEmpty { ChatWindowTokensButton(tokens: tokens) }
                ChatIconButton(
                    label: tr("Nouvelle conversation dans un onglet (⌘T)"), systemImage: "plus", action: actions.tabs.new)
                if let menu { MoreActionsMenu { menu } }
                ChatIconButton(
                    label: style.isPinnedOnTop ? tr("Ne plus garder au premier plan") : tr("Toujours au premier plan"),
                    systemImage: style.isPinnedOnTop ? "pin.fill" : "pin", isOn: style.isPinnedOnTop,
                    action: actions.togglePinOnTop
                )
                ChatIconButton(
                    label: tr("Réintégrer dans la fenêtre de Mirador"), systemImage: "pip.exit", action: actions.reattach)
            }
            .padding(.top, 4)
        }
        .padding(.leading, leading)
        .padding(.trailing, Theme.Space.s2)
        .frame(height: Self.height, alignment: .top)
        .contentShape(Rectangle())
        .gesture(WindowDragGesture())
        .allowsWindowActivationEvents(true)
    }

    /// Two lines, the first level with the window's buttons.
    private var titleArea: some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 5) {
                Text(title)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.tail)
                if list != nil {
                    Image(systemName: "chevron.down")
                        .font(.system(size: 9, weight: .semibold))
                        .foregroundStyle(Palette.ink3)
                        .accessibilityHidden(true)
                }
            }
            HStack(spacing: 5) {
                if let state { StateGlyph(state: state, size: 9) }
                Text(subtitle)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 4)
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(list != nil && (isHovered || style.isListShown) ? Palette.controlFill : .clear)
        )
        .padding(.leading, -6)
        .padding(.top, 4)
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        // A tap, not a button: dragged by its title, the window moves.
        .onTapGesture { if list != nil { actions.showList(true) } }
        .help(list == nil ? title : tr("\(title)\nUn clic liste les conversations (⌘K)"))
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(list == nil ? .isHeader : .isButton)
        .accessibilityAction { if list != nil { actions.showList(true) } }
        .popover(isPresented: Binding(get: { list != nil && style.isListShown }, set: { actions.showList($0) }), arrowEdge: .bottom) {
            list
        }
    }
}

/// « … »: what a narrow header has no room for.
struct MoreActionsMenu<Items: View>: View {
    @ViewBuilder let items: Items

    var body: some View {
        Menu {
            items
        } label: {
            Image(systemName: "ellipsis")
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Palette.ink2)
                .frame(width: 28, height: 28)
                .contentShape(Rectangle())
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .fixedSize()
        .help(tr("Autres actions"))
        .accessibilityLabel(tr("Autres actions"))
    }
}

/// « 1,2 M », the conversation's tokens: under the pointer its context too, a click details them
/// and what they would cost.
private struct ChatWindowTokensButton: View {
    let tokens: SessionTokensView

    @State private var isShowingCost = false
    @State private var isHovered = false

    var body: some View {
        Button { isShowingCost.toggle() } label: {
            HStack(spacing: 4) {
                Image(systemName: "gauge.with.dots.needle.33percent")
                    .font(.system(size: 11))
                    .accessibilityHidden(true)
                Text(tokens.totalShort)
                    .font(.system(size: 11))
                    .monospacedDigit()
            }
            .foregroundStyle(isHovered ? Palette.ink : Palette.ink2)
            .lineLimit(1)
            .padding(.horizontal, 6)
            .frame(height: 28)
            .contentShape(Rectangle())
            .fixedSize()
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(help)
        .accessibilityLabel(help)
        .popover(isPresented: $isShowingCost, arrowEdge: .bottom) { TokenCostDetail(tokens: tokens) }
    }

    /// « 1,2 M tokens · contexte 84 k ».
    private var help: String {
        [tokens.totalLabel, tokens.contextLabel].compactMap { $0 }.joined(separator: " · ")
    }
}

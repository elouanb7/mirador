import MiradorCore
import SwiftUI

/// The header of the detached conversation, which is also its window's title bar: the title
/// (a click lists the conversations), its project and state, the context, « … », the pin and
/// « Réintégrer ». Dragged, it moves the window.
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
    /// What the wide chat has as buttons.
    let menu: AnyView
    let actions: ChatActions

    static let height: CGFloat = 48

    @State private var isHovered = false

    var body: some View {
        HStack(alignment: .top, spacing: 2) {
            titleArea
                .layoutPriority(1)
            Spacer(minLength: Theme.Space.s1)
            HStack(spacing: 2) {
                if let tokens, tokens.contextShort != nil { ChatContextButton(tokens: tokens) }
                more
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
        .popover(isPresented: Binding(get: { list != nil && style.isListShown }, set: actions.showList), arrowEdge: .bottom) {
            list
        }
    }

    private var more: some View {
        Menu {
            menu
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

/// « 84 k », the conversation's context: a click details its tokens and what they would cost.
private struct ChatContextButton: View {
    let tokens: SessionTokensView

    @State private var isShowingCost = false
    @State private var isHovered = false

    var body: some View {
        Button { isShowingCost.toggle() } label: {
            HStack(spacing: 4) {
                Image(systemName: "gauge.with.dots.needle.33percent")
                    .font(.system(size: 11))
                    .accessibilityHidden(true)
                Text(tokens.contextShort ?? "")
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

    /// « Contexte 84 k · 1,2 M tokens ».
    private var help: String {
        let context = tokens.contextLabel.map { $0.prefix(1).uppercased() + $0.dropFirst() }
        return [context, tokens.totalLabel].compactMap { $0 }.joined(separator: " · ")
    }
}

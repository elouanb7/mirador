import SwiftUI

/// The command field of the toolbar: « Nouvelle tâche » (⌘K) opens the chat (Chat/), where the
/// request is written and its project chosen. It shows the new conversation's draft, if any.
struct CommandBarField: View {
    let draft: String
    /// The chat is open: the capsule keeps its focus ring.
    let isOpen: Bool
    let onOpen: () -> Void

    var body: some View {
        Button(action: onOpen) {
            CommandBarChrome(isFocused: isOpen) {
                Text(label)
                    .font(.bodyText)
                    .foregroundStyle(draft.isEmpty ? Palette.ink2 : Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
        }
        .buttonStyle(.plain)
        .help(tr("Conversations avec Claude (⌘K)"))
        .accessibilityLabel(tr("Demander une tâche à Claude"))
        .accessibilityValue(draft)
    }

    /// What the field says when no draft waits.
    static var placeholder: String { tr("Nouvelle tâche") }

    private var label: String {
        let line = draft.split(whereSeparator: \.isNewline).joined(separator: " ")
        return line.isEmpty ? CommandBarField.placeholder : line
    }
}

/// The field of the command bar: `control-fill` at rest, `card` with the focus ring while the
/// chat is open; a plus, the text, the keycaps ⌘ K. Shared by the real field and the previews.
struct CommandBarChrome<Field: View>: View {
    let isFocused: Bool
    @ViewBuilder var field: Field

    @State private var isHovered = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
        HStack(spacing: Theme.Space.s2) {
            Image(systemName: "plus")
                .font(.system(size: 13, weight: .regular))
                .foregroundStyle(Palette.ink2)
            field
                .frame(maxWidth: .infinity, alignment: .leading)
            KeyCaps(keys: ["⌘", "K"])
        }
        .padding(.leading, 10)
        .padding(.trailing, 6)
        .frame(height: 30)
        .frame(minWidth: 224, idealWidth: 320, maxWidth: 420)
        .background(shape.fill(fill))
        .overlay {
            if isFocused {
                // `0 0 0 1px focus-ring, 0 0 0 4px run-soft`.
                shape.strokeBorder(Palette.focusRing, lineWidth: 1)
                RoundedRectangle(cornerRadius: Theme.Radius.md + 2, style: .continuous)
                    .stroke(Palette.runSoft, lineWidth: 3)
                    .padding(-2)
            }
        }
        .contentShape(shape)
        .onHover { isHovered = $0 }
        .animation(.easeOut(duration: 0.12), value: isFocused)
    }

    private var fill: Color {
        if isFocused { return Palette.card }
        return isHovered ? Palette.controlFillHover : Palette.controlFill
    }
}

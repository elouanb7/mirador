import SwiftUI

/// « ? » beside a title: what is worth knowing about it shows in a bubble while the pointer rests
/// there, or on a click. A setting is understood from its title; a sentence under it is kept for
/// what must be seen before acting (a state, an error, what is billed, what leaves the Mac).
struct Hint: View {
    let text: String

    init(_ text: String) {
        self.text = text
    }

    @State private var isHovered = false
    @State private var isShown = false
    /// Opened by a click: it stays when the pointer leaves.
    @State private var isHeld = false

    var body: some View {
        Button {
            isHeld = !(isShown && isHeld)
            isShown = isHeld
        } label: {
            Image(systemName: "questionmark.circle")
                .font(.system(size: 12))
                .foregroundStyle(isHovered || isShown ? Palette.ink2 : Palette.ink3)
                .frame(width: 16, height: 16)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .task(id: isHovered) {
            // Long enough not to flash as the pointer crosses the row.
            try? await Task.sleep(for: .milliseconds(isHovered ? 250 : 120))
            guard !Task.isCancelled, !isHeld else { return }
            isShown = isHovered
        }
        .onChange(of: isShown) { _, shown in
            if !shown { isHeld = false }
        }
        .popover(isPresented: $isShown, arrowEdge: .bottom) {
            Text(text)
                .font(.system(size: 12))
                .lineSpacing(Theme.LineSpacing.small)
                .foregroundStyle(Palette.ink)
                .fixedSize(horizontal: false, vertical: true)
                .frame(width: 280, alignment: .leading)
                .padding(Theme.Space.s3)
        }
        .accessibilityLabel(tr("Aide"))
        .accessibilityHint(text)
    }
}

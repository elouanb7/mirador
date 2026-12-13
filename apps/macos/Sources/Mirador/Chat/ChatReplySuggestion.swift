import SwiftUI

/// « Réponse proposée » (`reply_suggestion` in the core): the reply Jev and Claude Haiku offer
/// when Claude ended its turn with « Fait / À valider / Suite », in the empty field's place, in
/// italics and tertiary ink, the Tab key after it. Tab writes it in the field, where it is
/// edited and sent with ↩ like any message; typing anything hides it.
struct ReplySuggestionPlaceholder: View {
    let text: String

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(text)
                .font(.bodyText)
                .italic()
                .lineSpacing(Theme.LineSpacing.body)
                .foregroundStyle(Palette.ink3)
                .lineLimit(3)
                .fixedSize(horizontal: false, vertical: true)
            KeyCaps(keys: ["Tab"])
        }
        .allowsHitTesting(false)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr("Réponse proposée : \(text). Tab l’écrit dans le champ."))
    }
}

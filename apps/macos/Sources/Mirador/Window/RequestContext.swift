import MiradorCore
import SwiftUI

/// Loads what Claude wrote just before a request (the core reads the session's transcript).
struct RequestContextLoader {
    let load: @MainActor (_ sessionId: String, _ receivedAt: Int64) async -> String?
}

extension EnvironmentValues {
    /// Set by the window and the notch; nil in previews, where the button stays hidden.
    @Entry var requestContext: RequestContextLoader? = nil
}

extension AppModel {
    /// The core reads files: off the main thread.
    var requestContextLoader: RequestContextLoader {
        RequestContextLoader { [weak self] sessionId, receivedAt in
            guard let core = self?.core else { return nil }
            return await Task.detached {
                core.requestContext(sessionId: sessionId, receivedAt: receivedAt)
            }.value
        }
    }
}

/// Where a request's context stands: closed, being read, or shown (nil: Claude wrote nothing).
enum RequestContextState: Equatable {
    case hidden
    case loading
    case shown(String?)

    var isOpen: Bool { self != .hidden }
}

/// « Contexte ⌄ »: a compact, quiet button that opens what Claude wrote before the request.
struct RequestContextButton: View {
    let isOpen: Bool
    /// In the notch: its quiet button, on black.
    var inNotch = false
    let action: () -> Void

    var body: some View {
        styled(Button(action: action) {
            HStack(spacing: Theme.Space.s1) {
                Text(tr("Contexte"))
                Image(systemName: isOpen ? "chevron.up" : "chevron.down")
                    .font(.system(size: 9, weight: .semibold))
            }
        })
        .fixedSize()
        .help(isOpen ? tr("Masquer le contexte") : tr("Ce que Claude a écrit juste avant cette demande"))
        .accessibilityLabel(isOpen ? tr("Masquer le contexte") : tr("Afficher le contexte"))
    }

    @ViewBuilder
    private func styled(_ button: some View) -> some View {
        if inNotch {
            button.buttonStyle(.notch(.quiet))
        } else {
            button.buttonStyle(.window(.quiet, size: .sm))
        }
    }
}

/// What Claude wrote before the request, on `sunken`: whole when short, else its end in a box
/// that scrolls (the last lines are the ones the request follows).
struct RequestContextBox: View {
    let state: RequestContextState
    /// In the notch: sunk like its code, light ink on black, and shorter.
    var inNotch = false

    /// Past about twelve lines, the box keeps this height and scrolls.
    private static let longHeight: CGFloat = 240
    /// The notch has less room: about eight lines.
    private static let notchLongHeight: CGFloat = 150

    private static func isLong(_ text: String) -> Bool {
        text.count > 900 || text.split(separator: "\n", omittingEmptySubsequences: false).count > 12
    }

    var body: some View {
        Group {
            switch state {
            case .hidden:
                EmptyView()
            case .loading:
                Text(tr("Lecture de la conversation…"))
                    .font(.system(size: 12))
                    .foregroundStyle(quietInk)
            case .shown(nil):
                Text(tr("Claude n’a rien écrit avant cette demande."))
                    .font(.system(size: 12))
                    .foregroundStyle(quietInk)
            case .shown(let text?):
                if Self.isLong(text) {
                    ScrollView {
                        body(text)
                    }
                    .defaultScrollAnchor(.bottom)
                    .frame(height: inNotch ? Self.notchLongHeight : Self.longHeight)
                } else {
                    body(text)
                }
            }
        }
        .padding(inNotch ? 10 : Theme.Space.s3)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background { background }
    }

    private var quietInk: Color { inNotch ? Palette.notchInk2 : Palette.ink3 }

    @ViewBuilder
    private var background: some View {
        let shape = RoundedRectangle(cornerRadius: inNotch ? 8 : Theme.Radius.md, style: .continuous)
        if inNotch {
            shape.fill(NotchButtonColors.codeFill)
                .overlay(shape.strokeBorder(Palette.notchLine, lineWidth: 1))
        } else {
            SunkenFill().clipShape(shape)
        }
    }

    private func body(_ text: String) -> some View {
        Text(Self.markdown(text))
            .font(.system(size: 12.5))
            .lineSpacing(Theme.LineSpacing.small)
            .foregroundStyle(inNotch ? Palette.notchInk2 : Palette.ink2)
            .frame(maxWidth: .infinity, alignment: .leading)
            .fixedSize(horizontal: false, vertical: true)
            .textSelection(.enabled)
    }

    /// Inline Markdown (bold, code, links), line breaks kept.
    private static func markdown(_ text: String) -> AttributedString {
        let options = AttributedString.MarkdownParsingOptions(
            interpretedSyntax: .inlineOnlyPreservingWhitespace
        )
        return (try? AttributedString(markdown: text, options: options)) ?? AttributedString(text)
    }
}

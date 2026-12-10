import AppKit
import MiradorCore
import SwiftUI

// What a setting changes, drawn with the current choice (mockups Réglages › Général and
// › Encoche). Illustrations only: invented callsigns and commands, nothing clickable.

/// « Couleur » and « Bouton Autoriser »: a request strip in small (the signal tab, the command,
/// Autoriser and Refuser) and the two states that take the color, « En attente » and « En
/// cours ».
struct ColorIllustration: View {
    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            VStack(alignment: .leading, spacing: Theme.Space.s2) {
                CallsignText("MIR·APP")
                Spacer(minLength: 0)
                Text(tr("Autorisation"))
                    .font(.system(size: 12, weight: .medium))
            }
            .foregroundStyle(Palette.onSignal)
            .padding(.vertical, 10)
            .padding(.horizontal, Theme.Space.s3)
            .frame(width: 112, alignment: .leading)
            .frame(maxHeight: .infinity, alignment: .topLeading)
            .background(Palette.signal)

            VStack(alignment: .leading, spacing: 10) {
                (Text("$ ").foregroundStyle(Palette.ink3) + Text("cargo publish --dry-run").foregroundStyle(Palette.ink))
                    .font(.system(size: 12, design: .monospaced))
                    .lineLimit(1)
                    .padding(.vertical, Theme.Space.s2)
                    .padding(.horizontal, 10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous)))
                HStack(spacing: Theme.Space.s2) {
                    Button(tr("Autoriser")) {}
                        .buttonStyle(.window(.primary, size: .sm))
                    Button(tr("Refuser")) {}
                        .buttonStyle(.window(.deny, size: .sm))
                    Spacer(minLength: Theme.Space.s3)
                    HStack(spacing: Theme.Space.s3) {
                        HStack(spacing: 6) {
                            StateGlyph(state: .waiting, size: 11)
                            Text("2")
                                .font(.system(size: 12, design: .monospaced))
                                .foregroundStyle(ThemeState.shared.inkButtons ? Palette.ink : Palette.signalText)
                            Text(tr("en attente"))
                        }
                        HStack(spacing: 6) {
                            StateGlyph(state: .running, size: 11)
                            Text(tr("En cours"))
                        }
                    }
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink2)
                    .fixedSize()
                }
            }
            .padding(.vertical, Theme.Space.s3)
            .padding(.horizontal, Theme.Space.s4)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .fixedSize(horizontal: false, vertical: true)
        .background(Palette.paper)
        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(Palette.line, lineWidth: 1))
        .allowsHitTesting(false)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr("Aperçu de la couleur et du bouton Autoriser"))
    }
}

/// « Cartes affichées »: the open notch in small, over a menu bar, with as many cards as the
/// setting says and the rest counted below; how it opens and what it plays, above.
struct NotchIllustration: View {
    /// Cards shown.
    let cards: Int
    /// « Thème de l’encoche ».
    let appearance: NotchAppearance
    /// « S’ouvre après 0,4 s de survol », « S’ouvre d’un clic ».
    let opening: String
    /// « son Tink », « sans son ».
    let sound: String

    @Environment(\.colorScheme) private var colorScheme

    /// One more than the most cards, so « + 1 dans Mirador » always has something to count.
    private static var requests: [(callsign: String, title: String)] {
        [
            ("MIR·APP", permission("cargo publish --dry-run")),
            ("ATE·SITE", question(tr("format de la colonne date"))),
            ("ATE·BORNES", permission("pnpm build --filter kiosk")),
            ("STU·EXPORT", permission("git push origin export-pdf")),
            ("MIR·COEUR", permission("cargo clippy --workspace")),
            ("ATE·PORTAIL", question(tr("nom du nouveau scope"))),
        ]
    }

    private static func permission(_ command: String) -> String { tr("Autorisation · \(command)") }
    private static func question(_ topic: String) -> String { tr("Question · \(topic)") }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
                Text(tr(Self.requests.count, one: "Aperçu, avec \(Self.requests.count) demande en attente", other: "Aperçu, avec \(Self.requests.count) demandes en attente"))
                Spacer(minLength: Theme.Space.s2)
                Text("\(opening) · \(sound)")
                    .lineLimit(1)
            }
            .font(.system(size: 12))
            .foregroundStyle(Palette.ink3)

            VStack(spacing: 0) {
                notch
                Spacer(minLength: 0)
            }
            .padding(.bottom, 20)
            .frame(maxWidth: .infinity)
            .background(alignment: .top) {
                ZStack(alignment: .top) {
                    LinearGradient(colors: [Self.deskTop, Palette.desktop], startPoint: .top, endPoint: .bottom)
                    // The menu bar the notch hangs from.
                    Color.black.opacity(0.25).frame(height: 22)
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(Palette.line, lineWidth: 1))
            .animation(.easeOut(duration: 0.2), value: cards)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr(cards, one: "Aperçu de l’encoche : \(cards) carte, \(opening), \(sound)", other: "Aperçu de l’encoche : \(cards) cartes, \(opening), \(sound)"))
    }

    private var notch: some View {
        let rest = Self.requests.count - cards
        return VStack(alignment: .leading, spacing: 6) {
            ForEach(Self.requests.prefix(cards), id: \.callsign) { request in
                HStack(spacing: 0) {
                    Text(request.callsign)
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                        .foregroundStyle(Palette.onNotchSignal)
                        .lineLimit(1)
                        .minimumScaleFactor(0.8)
                        .padding(Theme.Space.s2)
                        .frame(width: 92, alignment: .leading)
                        .frame(maxHeight: .infinity)
                        .background(Palette.notchSignal)
                    Text(request.title)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.notchInk)
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .padding(.horizontal, 10)
                        .padding(.vertical, Theme.Space.s2)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .fixedSize(horizontal: false, vertical: true)
                .background(Palette.notchSurface)
                .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(Palette.notchLine, lineWidth: 1))
                .transition(.opacity)
            }
            if rest > 0 {
                Text(tr("+ \(rest) dans Mirador"))
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.notchInk2)
                    .padding(.horizontal, 4)
                    .padding(.top, 2)
            }
        }
        .padding(.top, 28)
        .padding(.horizontal, 10)
        .padding(.bottom, 10)
        .frame(maxWidth: 400)
        .background(UnevenRoundedRectangle(bottomLeadingRadius: 20, bottomTrailingRadius: 20, style: .continuous).fill(Palette.notchBg))
        .environment(\.colorScheme, ThemeState.notchScheme(appearance, app: colorScheme))
    }

    /// `desk-top`: the top of the desktop behind the window, a little lighter than `desktop`.
    private static let deskTop = Color(nsColor: NSColor(name: "settings-desk-top") { appearance in
        appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            ? NSColor(srgbRed: 0x13 / 255, green: 0x15 / 255, blue: 0x1a / 255, alpha: 1)
            : NSColor(srgbRed: 0xd8 / 255, green: 0xdb / 255, blue: 0xe2 / 255, alpha: 1)
    })
}

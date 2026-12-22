import AppKit
import SwiftUI

// The lists of Réglages in the « tour de contrôle » direction (mockups Réglages › Général and
// › Encoche): a section title like the other pages (`ControlSection`), then a panel whose rows
// are ruled by a `line` the whole width, 14 / 16 inside, the control at the right.

/// A list of settings on a panel (`.controlPanel()`): rows ruled by a one-point `line`.
struct SettingsPanel<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Group(subviews: content) { rows in
                ForEach(rows.indices, id: \.self) { index in
                    if index > 0 {
                        Rectangle()
                            .fill(Palette.line)
                            .frame(height: 1)
                    }
                    rows[index]
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .controlPanel()
    }
}

/// A row of a settings panel: its words at the left, its control at the right, 24 pt apart.
struct SettingsRow<Content: View>: View {
    var alignment: VerticalAlignment = .center
    @ViewBuilder var content: Content

    var body: some View {
        HStack(alignment: alignment, spacing: Theme.Space.s4) {
            content
        }
        .padding(.vertical, 14)
        .padding(.horizontal, Theme.Space.s4)
        .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
    }
}

/// Title (13, `ink`) and line below (12, `ink-3`) of a setting.
struct SettingsRowText: View {
    let title: String
    var subtitle: String?
    var subtitleLines: Int? = nil
    /// Mono title: a callsign, a command.
    var isCode = false
    /// What is worth knowing about it, under a « ? » beside the title.
    var hint: String? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 5) {
                Text(title)
                    .font(isCode ? .system(size: 12, design: .monospaced) : .system(size: 13))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.tail)
                if let hint {
                    Hint(hint)
                }
            }
            if let subtitle, !subtitle.isEmpty {
                Text(subtitle)
                    .font(.system(size: 12))
                    .lineSpacing(Theme.LineSpacing.small)
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(subtitleLines)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A line of text alone in a panel row: « Aucune règle. », « Lecture du trousseau… ».
struct SettingsPanelNote: View {
    let text: String
    var isBusy = false

    var body: some View {
        SettingsRow {
            HStack(spacing: Theme.Space.s2) {
                if isBusy { BusyIndicator() }
                Text(text)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink2)
            }
        }
    }
}

/// Colors of the settings controls that the charter's tokens do not name.
enum SettingsColors {
    /// The pressed segment (`--seg-on`): white in light, 16 % white in dark.
    static let segmentOn = Color(nsColor: NSColor(name: "settings-segment-on") { appearance in
        appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            ? NSColor(white: 1, alpha: 0.16)
            : NSColor(white: 1, alpha: 1)
    })
    /// The chosen entry of the settings' navigation (`--sel`).
    static let selection = Color(nsColor: NSColor(name: "settings-selection") { appearance in
        appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            ? NSColor(white: 1, alpha: 0.1)
            : NSColor(white: 0, alpha: 0.07)
    })
}

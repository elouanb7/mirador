import MiradorCore
import SwiftUI

/// Réglages › Stockage: what Mirador keeps on the disk, then the conversations of Claude Code it
/// reads; each place with its size, what it holds and what empties it, in the core's words
/// (`core/src/storage.rs`). The history goes by its period; « Vider » empties the pasted images
/// and the app's cache, after a confirmation; Claude Code's conversations are Claude Code's:
/// Mirador never writes its settings.
struct StorageTab: View {
    /// nil until first measured.
    let report: StorageReport?
    /// A measure is running: the last sizes stay shown.
    var isMeasuring = false
    /// Why the last « Vider » failed.
    var error: String?
    let settings: SettingsView
    let onChange: (SettingsView) -> Void
    /// « Vider »: asks first (`SettingsConfirmation.clearStorage`).
    let onClear: (StorageItemView) -> Void

    /// The history's periods, in days (the core takes 1…365).
    static let historyPeriods = [7, 30, 90, 365]

    var body: some View {
        ControlSection(title: tr("Stockage")) {
            if let report {
                HStack(spacing: 6) {
                    if isMeasuring { BusyIndicator() }
                    Text(tr("Mirador occupe \(report.miradorTotal)"))
                        .monospacedDigit()
                }
            }
        } content: {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if let report {
                        ForEach(report.items.filter(\.isMirador), id: \.kind) { item in
                            StorageRow(item: item) { control(for: item) }
                                .settingsAnchor(.storage(item.kind))
                        }
                    } else {
                        SettingsPanelNote(text: tr("Mesure de l’espace occupé…"), isBusy: true)
                    }
                }
                if let error {
                    InlineError(text: error)
                        .padding(.horizontal, 4)
                }
            }
        }
        if let report {
            let claude = report.items.filter { !$0.isMirador }
            if !claude.isEmpty {
                ControlSection(title: "Claude Code") {
                    VStack(alignment: .leading, spacing: Theme.Space.s3) {
                        SettingsPanel {
                            ForEach(claude, id: \.kind) { item in
                                StorageRow(item: item) { EmptyView() }
                                    .settingsAnchor(.storage(item.kind))
                            }
                        }
                        HelpText(tr("Mirador ne fait que lire ces conversations. Leur durée de conservation est un réglage de Claude Code : cleanupPeriodDays, dans ~/.claude/settings.json."))
                    }
                }
            }
        }
    }

    /// The history's period, or « Vider »; nothing for Claude Code's conversations.
    @ViewBuilder
    private func control(for item: StorageItemView) -> some View {
        if item.kind == .history {
            SegmentedControl(
                label: tr("Durée de l’historique"),
                options: periods.map { (value: $0, title: Self.periodLabel($0)) },
                selection: Int(settings.historyDays)
            ) { days in
                var next = settings
                next.historyDays = UInt32(days)
                if next != settings { onChange(next) }
            }
        } else if item.canClear {
            Button(tr("Vider")) { onClear(item) }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
                .disabled(item.bytes == 0)
                .help(item.bytes == 0 ? tr("Rien à vider") : tr("Vider « \(item.name) »"))
                .accessibilityLabel(tr("Vider « \(item.name) »"))
        }
    }

    /// The periods offered, with the one saved when it is another (set before these choices).
    private var periods: [Int] {
        let saved = Int(settings.historyDays)
        return Self.historyPeriods.contains(saved) ? Self.historyPeriods : (Self.historyPeriods + [saved]).sorted()
    }

    /// « 7 jours », « 1 an ».
    static func periodLabel(_ days: Int) -> String {
        days == 365 ? tr("1 an") : tr(days, one: "\(days) jour", other: "\(days) jours")
    }
}

/// A place on the disk: its name, what it holds, what empties it; its control, then its size at
/// the right, in tabular figures so the sizes line up from row to row. When the words would get
/// narrower than `textWidth` (the history's period in a narrow window), the control goes under
/// them.
private struct StorageRow<Control: View>: View {
    let item: StorageItemView
    @ViewBuilder var control: Control

    private static var textWidth: CGFloat { 220 }

    var body: some View {
        SettingsRow {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: Theme.Space.s4) {
                    words
                        // What `ViewThatFits` measures; the words take the whole room left.
                        .frame(idealWidth: Self.textWidth, maxWidth: .infinity, alignment: .leading)
                    control
                    size
                }
                HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s4) {
                    VStack(alignment: .leading, spacing: Theme.Space.s3) {
                        words
                        control
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    size
                }
            }
        }
        .accessibilityElement(children: .contain)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 2) {
            SettingsRowText(title: item.name, subtitle: item.detail)
            Text(item.purge)
                .font(.system(size: 12))
                .lineSpacing(Theme.LineSpacing.small)
                .foregroundStyle(Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private var size: some View {
        Text(item.size)
            .font(.system(size: 13).monospacedDigit())
            .foregroundStyle(Palette.ink)
            .lineLimit(1)
            .frame(minWidth: 64, alignment: .trailing)
            .fixedSize()
    }
}

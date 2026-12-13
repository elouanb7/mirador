import AppKit
import MiradorCore
import SwiftUI

/// Réglages › Dictée: who turns the voice into text for the chat's microphone (⇧⌘D), then
/// « Relecture par Haiku ». The core says what leaves the Mac and which key is missing; the keys
/// themselves are in « Clés API ». The dictated text goes into the field, never further.
struct DictationTab: View {
    /// nil while the core is read.
    let setting: DictationSettingView?
    let settings: SettingsView
    let onChange: (SettingsView) -> Void
    let onOpenKey: (ApiKeyKind) -> Void

    @State private var microphoneDenied = Microphone.isDenied

    var body: some View {
        ControlSection(title: tr("Dictée")) {
            Text(tr("Le micro du chat, \(DictationButton.shortcut)"))
        } content: {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if let setting {
                        ForEach(setting.engines, id: \.engine) { engine in
                            DictationEngineRow(
                                engine: engine,
                                isChosen: engine.engine == settings.dictationEngine,
                                onChoose: { choose(engine.engine) },
                                onOpenKey: engine.key.map { key in { onOpenKey(key) } }
                            )
                        }
                    } else {
                        SettingsPanelNote(text: tr("Lecture des réglages…"), isBusy: true)
                    }
                }
                .settingsAnchor(.dictationEngine, isList: true)
                if microphoneDenied {
                    PermissionWarning(text: DictationIssue.microphoneDenied.message) { Microphone.openSettings() }
                }
                HelpText(tr("Le texte dicté s’écrit dans le champ du chat, au curseur ; rien ne part sans ↩. \(setting?.superwhisperNote ?? "")"))
            }
        }
        ControlSection(title: tr("Relecture")) {
            Text(tr("Après chaque dictée"))
        } content: {
            SettingsPanel {
                reviewRow
                    .settingsAnchor(.dictationReview)
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            microphoneDenied = Microphone.isDenied
        }
    }

    private var reviewTitle: String { setting?.reviewTitle ?? SettingsIndex.dictationReview.title }
    private var reviewAvailable: Bool { setting?.reviewAvailable ?? true }

    private var reviewRow: some View {
        SettingsRow {
            SettingsRowText(
                title: reviewTitle,
                subtitle: setting?.reviewDetail ?? SettingsIndex.dictationReview.subtitle,
                subtitleLines: 4
            )
            if !reviewAvailable {
                Button { onOpenKey(.anthropic) } label: {
                    Label(tr("Enregistrer la clé"), systemImage: "key")
                }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
            }
            SettingsSwitch(label: reviewTitle, isOn: settings.dictationReview) { isOn in
                var next = settings
                next.dictationReview = isOn
                onChange(next)
            }
            .disabled(!reviewAvailable && !settings.dictationReview)
        }
    }

    private func choose(_ engine: DictationEngine) {
        guard engine != settings.dictationEngine else { return }
        var next = settings
        next.dictationEngine = engine
        onChange(next)
    }
}

/// An engine: a round mark (one engine at a time), its name and what it sends where, in the
/// core's words; « Enregistrer la clé » when its key is missing. A cloud engine can be chosen
/// before its key is saved: the microphone then says what is missing.
private struct DictationEngineRow: View {
    let engine: DictationEngineView
    let isChosen: Bool
    let onChoose: () -> Void
    /// The engine's key, when it needs one.
    let onOpenKey: (() -> Void)?

    var body: some View {
        SettingsRow(alignment: .top) {
            Button(action: onChoose) {
                HStack(alignment: .top, spacing: Theme.Space.s3) {
                    RadioMark(isOn: isChosen)
                        .padding(.top, 1)
                    SettingsRowText(title: engine.name, subtitle: engine.detail, subtitleLines: 4)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(engine.name)
            .accessibilityValue(isChosen ? tr("Choisi") : "")
            .accessibilityHint(engine.detail)
            .accessibilityAddTraits(isChosen ? .isSelected : [])
            if !engine.available, let onOpenKey {
                Button(action: onOpenKey) {
                    Label(tr("Enregistrer la clé"), systemImage: "key")
                }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
            }
        }
    }
}

/// A round mark, 16 pt: the accent with a dot when chosen (like `CheckboxMark`).
struct RadioMark: View {
    let isOn: Bool

    var body: some View {
        Circle()
            .fill(isOn ? Palette.run : Palette.card)
            .overlay {
                if isOn {
                    Circle()
                        .fill(Palette.onRun)
                        .frame(width: 6, height: 6)
                } else {
                    Circle().strokeBorder(Palette.fieldBorder, lineWidth: 1)
                }
            }
            .frame(width: 16, height: 16)
            .accessibilityHidden(true)
    }
}

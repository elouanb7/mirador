import AppKit
import MiradorCore
import SwiftUI

// MARK: - Clés API

/// « Clés API » : one row per key the core knows (Linear, Anthropic for Claude Haiku, TypeSafe
/// for Jev, ElevenLabs and Wispr Flow for the dictation), in its words. A key is checked by the core with its service before it is saved in
/// the keychain; it is never shown again, never written to a file.
struct ApiKeysTab: View {
    /// nil while the core is read.
    let keys: [ApiKeyView]?
    let onSave: (ApiKeyKind, String) async -> String?
    let onRemove: (ApiKeyKind) async -> String?
    /// « Réessayer » after macOS refused the keychain.
    var onRetry: (ApiKeyKind) async -> Void = { _ in }
    /// Previews only: an error already under a row.
    var previewErrors: [ApiKeyKind: String] = [:]

    var body: some View {
        ControlSection(title: tr("Clés API")) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if let keys {
                        ForEach(keys, id: \.kind) { key in
                            ApiKeyRow(
                                key: key,
                                onSave: { await onSave(key.kind, $0) },
                                onRemove: { await onRemove(key.kind) },
                                onRetry: { await onRetry(key.kind) },
                                initialError: previewErrors[key.kind]
                            )
                            .settingsAnchor(.apiKey(key.kind))
                        }
                    } else {
                        SettingsPanelNote(text: tr("Lecture du trousseau…"), isBusy: true)
                    }
                }
                HelpText(tr("Les clés restent dans le trousseau du Mac, jamais dans un fichier. Chacune est vérifiée auprès de son service avant d’être enregistrée."))
            }
        }
    }
}

/// A key: name and purpose, its state, then the field to paste one (« Enregistrer ») or
/// « Retirer » once saved. « Créer une clé » (« Demander l’accès » for Wispr Flow) opens the page
/// of the service that gives it.
struct ApiKeyRow: View {
    let key: ApiKeyView
    /// Returns the error to show, nil when saved.
    let onSave: (String) async -> String?
    /// Returns the error to show, nil when removed.
    let onRemove: () async -> String?
    /// macOS refused the keychain: asks it again.
    let onRetry: () async -> Void

    @State private var text = ""
    @State private var isBusy = false
    @State private var error: String?
    @State private var isConfirmingRemoval = false
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    init(
        key: ApiKeyView,
        onSave: @escaping (String) async -> String?,
        onRemove: @escaping () async -> String?,
        onRetry: @escaping () async -> Void = {},
        initialError: String? = nil
    ) {
        self.key = key
        self.onSave = onSave
        self.onRemove = onRemove
        self.onRetry = onRetry
        _error = State(initialValue: initialError)
    }

    var body: some View {
        SettingsRow(alignment: .top) {
            VStack(alignment: .leading, spacing: 8) {
                SettingsRowText(title: key.name, subtitle: key.purpose, subtitleLines: 3)
                status
                if !key.saved && !key.locked {
                    field
                }
                if let error {
                    InlineError(text: error)
                }
            }
            trailing
                .padding(.top, 1)
        }
        .alert(tr("Retirer la clé \(key.name) ?"), isPresented: $isConfirmingRemoval) {
            Button(tr("Retirer"), role: .destructive, action: remove)
            Button(tr("Annuler"), role: .cancel) {}
        } message: {
            Text(tr("La clé est effacée du trousseau du Mac."))
        }
    }

    /// « Enregistrée dans le trousseau. » after the check of the states, « Aucune clé. » after
    /// the dash, a key macOS keeps locked after the triangle.
    private var status: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            StateGlyph(state: key.saved ? .review : (key.locked ? .error : .idle), size: 11)
                .alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + 4 }
            Text(key.status)
                .font(.system(size: 12))
                .foregroundStyle(key.saved ? Palette.ink2 : Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }

    private var field: some View {
        HStack(spacing: Theme.Space.s2) {
            Group {
                if drawsFieldsAsText {
                    Text(tr("Saisir la clé \(key.name)"))
                        .foregroundStyle(Palette.ink3)
                        .frame(maxWidth: .infinity, alignment: .leading)
                } else {
                    SecureField(tr("Clé \(key.name)"), text: $text, prompt: Text(tr("Saisir la clé \(key.name)")).foregroundStyle(Palette.ink3))
                        .textFieldStyle(.plain)
                        .foregroundStyle(Palette.ink)
                        .onSubmit(save)
                        .disabled(isBusy)
                        .accessibilityLabel(tr("Clé \(key.name)"))
                }
            }
            .font(.system(size: 12, design: .monospaced))
            .padding(.horizontal, 10)
            .frame(maxWidth: 320, minHeight: Theme.Size.controlMd)
            .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous)))
            .overlay(RoundedRectangle(cornerRadius: 6, style: .continuous).strokeBorder(Palette.line, lineWidth: 1))
            Button(action: save) {
                if isBusy {
                    Label { Text(tr("Vérification…")) } icon: { BusyIndicator(size: 11) }
                } else {
                    Text(tr("Enregistrer"))
                }
            }
            .buttonStyle(.window(.secondary, size: .sm))
            .disabled(trimmed.isEmpty || isBusy)
            .fixedSize()
        }
    }

    @ViewBuilder
    private var trailing: some View {
        if key.locked {
            // The key is there: asking macOS again beats typing it again.
            Button(action: retry) {
                if isBusy {
                    Label { Text(tr("Réessayer")) } icon: { BusyIndicator(size: 11) }
                } else {
                    Text(tr("Réessayer"))
                }
            }
            .buttonStyle(.window(.secondary, size: .sm))
            .disabled(isBusy)
            .fixedSize()
        } else if key.saved {
            Button(tr("Retirer")) { isConfirmingRemoval = true }
                .buttonStyle(.window(.secondary, size: .sm))
                .disabled(isBusy)
                .fixedSize()
        } else if let url = URL(string: key.whereToGet), url.scheme == "https" {
            Button {
                NSWorkspace.shared.open(url)
            } label: {
                OpenLinkLabel(title: key.getKeyLabel)
            }
            .buttonStyle(.window(.quiet, size: .sm))
            .help(url.host() ?? key.whereToGet)
            .fixedSize()
        }
    }

    private var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// The core checks the key with its service (network) before saving it: the caller runs it
    /// off the main thread. The field is emptied once the key is saved; on failure it keeps the
    /// key so a typo can be fixed.
    private func save() {
        let candidate = trimmed
        guard !candidate.isEmpty, !isBusy else { return }
        isBusy = true
        error = nil
        Task {
            let failure = await onSave(candidate)
            isBusy = false
            error = failure
            if failure == nil { text = "" }
        }
    }

    private func retry() {
        guard !isBusy else { return }
        isBusy = true
        error = nil
        Task {
            await onRetry()
            isBusy = false
        }
    }

    private func remove() {
        guard !isBusy else { return }
        isBusy = true
        error = nil
        Task {
            error = await onRemove()
            isBusy = false
        }
    }
}

// MARK: - Choix du projet

/// « Choix du projet » : the cascade that finds the workspace of a request typed in the command
/// bar, in the core's order. Each step only runs when the ones before did not decide. A step
/// that cannot run says why; when a key is missing, a button leads to it.
struct PickerTab: View {
    /// nil while the core is read.
    let steps: [PickerStepView]?
    /// The keys not saved: a step that needs one offers to go and save it.
    let missingKeys: Set<ApiKeyKind>
    let onToggle: (PickerStepKind, Bool) -> Void
    let onOpenKey: (ApiKeyKind) -> Void

    var body: some View {
        ControlSection(title: tr("Choix du projet")) {
            Text(tr("Dans l’ordre, jusqu’à une réponse nette"))
        } content: {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if let steps {
                        ForEach(Array(steps.enumerated()), id: \.element.kind) { index, step in
                            let kind = step.kind
                            PickerStepRow(
                                number: index + 1,
                                step: step,
                                isLocked: kind == .keywords,
                                onToggle: { onToggle(kind, $0) },
                                onOpenKey: kind.key.flatMap { key in
                                    missingKeys.contains(key) ? { onOpenKey(key) } : nil
                                }
                            )
                            .settingsAnchor(.pickerStep(kind))
                        }
                    } else {
                        SettingsPanelNote(text: tr("Lecture des réglages…"), isBusy: true)
                    }
                }
                HelpText(tr("Chaque étape ne sert que si les précédentes n’ont pas tranché. La demande et la liste des workspaces ne quittent le Mac que vers les services activés ici."))
            }
        }
    }
}

// MARK: - Réponse proposée

/// « Réponse proposée » : below the cascade, with the same keys. Off by default, since Claude's
/// closing lines leave the Mac; the core says what is sent where with the keys saved. Without
/// a key the switch waits, and a button leads to « Clés API ».
struct ReplySuggestionSection: View {
    /// nil while the core is read.
    let setting: ReplySuggestionSettingView?
    let isOn: Bool
    let onToggle: (Bool) -> Void
    let onOpenKeys: () -> Void

    private var available: Bool { setting?.available ?? true }

    var body: some View {
        ControlSection(title: tr("Chat")) {
            Text(tr("À la fin d’un tour de Claude"))
        } content: {
            SettingsPanel {
                SettingsRow {
                    SettingsRowText(
                        title: setting?.title ?? SettingsIndex.replySuggestion.title,
                        subtitle: setting?.detail ?? SettingsIndex.replySuggestion.subtitle
                    )
                    if !available {
                        Button(action: onOpenKeys) {
                            Label(tr("Enregistrer une clé"), systemImage: "key")
                        }
                        .buttonStyle(.window(.secondary, size: .sm))
                        .fixedSize()
                    }
                    SettingsSwitch(label: setting?.title ?? SettingsIndex.replySuggestion.title, isOn: isOn, onChange: onToggle)
                        .disabled(!available && !isOn)
                }
                .settingsAnchor(.replySuggestion)
            }
        }
    }
}

/// A step: its place in the cascade, name and detail (or why it cannot run), then its switch.
private struct PickerStepRow: View {
    let number: Int
    let step: PickerStepView
    /// « Mots-clés » : always on.
    let isLocked: Bool
    let onToggle: (Bool) -> Void
    /// The key the step needs, when it is not saved.
    let onOpenKey: (() -> Void)?

    var body: some View {
        SettingsRow {
            // A ruled box, like the figures of a strip.
            Text("\(number)")
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(Palette.ink2)
                .frame(width: 24, height: 24)
                .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 5, style: .continuous)))
                .overlay(RoundedRectangle(cornerRadius: 5, style: .continuous).strokeBorder(Palette.line, lineWidth: 1))
                .accessibilityLabel(tr("Étape \(number)"))
            SettingsRowText(title: step.name, subtitle: step.detail, subtitleLines: 3)
            if !step.available, let onOpenKey {
                Button(action: onOpenKey) {
                    Label(tr("Enregistrer la clé"), systemImage: "key")
                }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
            }
            SettingsSwitch(label: step.name, isOn: isLocked || (step.enabled && step.available)) { isOn in
                onToggle(isOn)
            }
            .disabled(isLocked || !step.available)
            .help(isLocked ? tr("Toujours actif") : step.name)
        }
    }
}

import AppKit
import MiradorCore
import SwiftUI

// MARK: - Clés API

/// « Clés API » : one row per key the core knows, in its words: those that can pay for a session
/// (Anthropic, DeepSeek, Kimi, Meta, Z.ai, OpenRouter), with « Compte par défaut », then those
/// that help Mirador (Linear, TypeSafe for Jev, ElevenLabs and Wispr Flow for the dictation). A
/// key is checked by the core with its service before it is saved in the keychain; it is never
/// shown again, never written to a file.
struct ApiKeysTab: View {
    /// nil while the core is read.
    let keys: [ApiKeyView]?
    let settings: SettingsView
    let onChange: (SettingsView) -> Void
    var openRouterLimit = 0
    var onLoadOpenRouter: () async -> OpenRouterList = { OpenRouterList() }
    let onSave: (ApiKeyKind, String) async -> String?
    let onRemove: (ApiKeyKind) async -> String?
    /// « Réessayer » after macOS refused the keychain.
    var onRetry: (ApiKeyKind) async -> Void = { _ in }
    /// The Linear workspaces whose key is saved: one key each.
    var linearConnections: [LinearConnectionView] = []
    var onRemoveLinear: (String) async -> String? = { _ in nil }
    /// Previews only: an error already under a row.
    var previewErrors: [ApiKeyKind: String] = [:]
    /// Previews only: editors already open.
    var previewEditors: [ApiKeyKind: ApiKeyEditorPreview] = [:]

    private static var keychainHint: String {
        tr("Les clés restent dans le trousseau du Mac, jamais dans un fichier. Chacune est vérifiée auprès de son service avant d’être enregistrée.")
    }

    /// The keys saved that can start a session: OpenRouter's once a model is picked.
    private var accounts: [ApiKeyView] {
        (keys ?? []).filter {
            $0.runsSessions && $0.saved && ($0.kind != .openRouter || !settings.openrouterModels.isEmpty)
        }
    }

    var body: some View {
        ControlSection(
            title: tr("Pour lancer des sessions"),
            hint: tr("Une session lancée avec une clé est facturée au token par son fournisseur, à la place de l’abonnement Claude. Le modèle se choisit au lancement.") + "\n\n" + Self.keychainHint
        ) {
            SettingsPanel {
                if let keys {
                    if !accounts.isEmpty {
                        SessionAccountRow(keys: accounts, settings: settings, onChange: onChange)
                    }
                    ForEach(keys.filter(\.runsSessions), id: \.kind) { key in
                        row(key)
                        if key.kind == .openRouter, key.saved {
                            OpenRouterModelsRow(
                                settings: settings, limit: openRouterLimit, onLoad: onLoadOpenRouter, onChange: onChange)
                        }
                    }
                } else {
                    SettingsPanelNote(text: tr("Lecture du trousseau…"), isBusy: true)
                }
            }
        }
        if let keys {
            ControlSection(title: tr("Pour aider Mirador"), hint: Self.keychainHint) {
                SettingsPanel {
                    ForEach(keys.filter { !$0.runsSessions }, id: \.kind, content: row)
                }
            }
        }
    }

    private func row(_ key: ApiKeyView) -> some View {
        ApiKeyRow(
            key: key,
            onSave: { await onSave(key.kind, $0) },
            onRemove: { await onRemove(key.kind) },
            onRetry: { await onRetry(key.kind) },
            connections: key.kind == .linear ? linearConnections : [],
            onRemoveConnection: onRemoveLinear,
            initialError: previewErrors[key.kind],
            previewEditor: previewEditors[key.kind]
        )
        .settingsAnchor(.apiKey(key.kind))
    }
}

/// Previews only: an editor of « Clés API » already open, and how far it went.
struct ApiKeyEditorPreview {
    /// What was pasted: drawn as dots.
    var text = ""
    /// The core checks the key with its service.
    var isChecking = false
    /// Its focus ring drawn (never while checking).
    var isFocused = true
}

/// A key: name and purpose, its state; at its right « Ajouter la clé » (with « Créer une clé ↗ »,
/// « Demander l’accès ↗ » for Wispr Flow, which opens the page of the service that gives it), or
/// « Remplacer » and « Retirer » once saved, or « Réessayer » when macOS keeps it locked.
/// « Ajouter la clé » and « Remplacer » open the editor under the words: a field to paste the
/// key, « Annuler » and « Enregistrer ». A jump from another screen to a key not saved opens it too.
/// Linear has a key per Linear workspace: each on its line with « Retirer », and « Ajouter une
/// clé » stays.
struct ApiKeyRow: View {
    let key: ApiKeyView
    /// Returns the error to show, nil when saved.
    let onSave: (String) async -> String?
    /// Returns the error to show, nil when removed.
    let onRemove: () async -> String?
    /// macOS refused the keychain: asks it again.
    let onRetry: () async -> Void
    /// Linear's workspaces; empty for the other services.
    let connections: [LinearConnectionView]
    let onRemoveConnection: (String) async -> String?

    @State private var connectionToRemove: LinearConnectionView?
    @State private var isEditing: Bool
    @State private var text: String
    @State private var isBusy: Bool
    @State private var error: String?
    @State private var isConfirmingRemoval = false
    @FocusState private var isFieldFocused: Bool
    /// Previews only: ImageRenderer has no focus, the field draws its ring anyway.
    private let drawsFocus: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText
    @Environment(\.settingsHighlight) private var highlight
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    init(
        key: ApiKeyView,
        onSave: @escaping (String) async -> String?,
        onRemove: @escaping () async -> String?,
        onRetry: @escaping () async -> Void = {},
        connections: [LinearConnectionView] = [],
        onRemoveConnection: @escaping (String) async -> String? = { _ in nil },
        initialError: String? = nil,
        previewEditor: ApiKeyEditorPreview? = nil
    ) {
        self.key = key
        self.onSave = onSave
        self.onRemove = onRemove
        self.onRetry = onRetry
        self.connections = connections
        self.onRemoveConnection = onRemoveConnection
        _error = State(initialValue: initialError)
        _isEditing = State(initialValue: previewEditor != nil)
        _text = State(initialValue: previewEditor?.text ?? "")
        _isBusy = State(initialValue: previewEditor?.isChecking ?? false)
        drawsFocus = previewEditor.map { $0.isFocused && !$0.isChecking } ?? false
    }

    var body: some View {
        SettingsRow(alignment: .top) {
            if connections.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    words
                    if !key.isAbsent {
                        status
                    }
                    editorAndError
                }
                trailing
                    .padding(.top, 1)
            } else {
                // Its lines take the whole width: their buttons line up with those above.
                VStack(alignment: .leading, spacing: 10) {
                    HStack(alignment: .top, spacing: Theme.Space.s3) {
                        words
                        trailing
                            .padding(.top, 1)
                    }
                    connectionList
                    editorAndError
                }
            }
        }
        // « Enregistrer la clé » elsewhere, or a search result: the field, ready to paste.
        .onChange(of: highlight, initial: true) { _, lit in
            if lit == .apiKey(key.kind), !key.saved { edit() }
        }
        .alert(tr("Retirer la clé \(key.name) ?"), isPresented: $isConfirmingRemoval) {
            Button(tr("Retirer"), role: .destructive, action: remove)
            Button(tr("Annuler"), role: .cancel) {}
        } message: {
            Text(tr("La clé est effacée du trousseau du Mac."))
        }
        .alert(
            tr("Retirer la clé de \(connectionToRemove?.name ?? "") ?"),
            isPresented: Binding(get: { connectionToRemove != nil }, set: { if !$0 { connectionToRemove = nil } }),
            presenting: connectionToRemove
        ) { connection in
            Button(tr("Retirer"), role: .destructive) { remove(connection) }
            Button(tr("Annuler"), role: .cancel) {}
        } message: { _ in
            Text(tr("La clé est effacée du trousseau du Mac et les issues de ce workspace Linear ne s’affichent plus. Les workspaces qui lui sont reliés le restent, pour le jour où une clé revient."))
        }
    }

    private var words: some View {
        SettingsRowText(title: key.name, subtitle: key.usage, hint: key.purpose)
    }

    @ViewBuilder
    private var editorAndError: some View {
        if isEditing {
            editor
                .padding(.top, 4)
                .transition(.opacity)
        }
        if let error {
            InlineError(text: error)
        }
    }

    /// Linear's workspaces, one under the other: the name, whose key it is or why it fails.
    private var connectionList: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(connections, id: \.id) { connection in
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    StateGlyph(state: connection.error == nil ? .review : .error, size: 11)
                        .alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + 4 }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(connection.name)
                            .font(.system(size: 12, weight: .medium))
                            .foregroundStyle(Palette.ink)
                        Text(connection.error ?? connection.label)
                            .font(.system(size: 12))
                            .foregroundStyle(connection.error == nil ? Palette.ink3 : Palette.danger)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .accessibilityElement(children: .combine)
                    Spacer(minLength: Theme.Space.s2)
                    Button(tr("Retirer")) { connectionToRemove = connection }
                        .buttonStyle(.window(.quiet, size: .sm))
                        .disabled(isBusy)
                        .fixedSize()
                        .accessibilityLabel(tr("Retirer la clé de \(connection.name)"))
                }
            }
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

    // MARK: Editor

    private var prompt: String { tr("Coller la clé \(key.name)") }

    /// The field, the width of the words, then « Annuler » and « Enregistrer ».
    private var editor: some View {
        HStack(spacing: Theme.Space.s2) {
            field
            Button(tr("Annuler"), action: cancel)
                .buttonStyle(.window(.quiet, size: .sm))
                .disabled(isBusy)
                .fixedSize()
            Button(action: save) {
                // Both labels laid out: the button keeps its width while the core checks.
                ZStack {
                    Text(tr("Enregistrer"))
                        .opacity(isBusy ? 0 : 1)
                        .accessibilityHidden(isBusy)
                    Label {
                        Text(tr("Vérification…"))
                    } icon: {
                        BusyIndicator(size: 11, color: Palette.onRun)
                    }
                    .opacity(isBusy ? 1 : 0)
                    .accessibilityHidden(!isBusy)
                }
            }
            .buttonStyle(.window(.accent, size: .sm))
            // Full strength while the core checks; a second click does nothing.
            .disabled(trimmed.isEmpty)
            .allowsHitTesting(!isBusy)
            .fixedSize()
        }
    }

    /// A key icon, then the key as dots, in the look of « Rechercher ». Return saves, Escape cancels.
    private var field: some View {
        HStack(spacing: Theme.Space.s2) {
            Image(systemName: "key")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
            Group {
                if drawsFieldsAsText {
                    Text(text.isEmpty ? prompt : String(repeating: "•", count: min(text.count, 40)))
                        .foregroundStyle(text.isEmpty ? Palette.ink3 : Palette.ink)
                        .lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .leading)
                } else {
                    SecureField(tr("Clé \(key.name)"), text: $text, prompt: Text(prompt).foregroundStyle(Palette.ink3))
                        .textFieldStyle(.plain)
                        .foregroundStyle(Palette.ink)
                        .focused($isFieldFocused)
                        .onSubmit(save)
                        .onExitCommand(perform: cancel)
                        .accessibilityLabel(tr("Clé \(key.name)"))
                }
            }
            .font(.system(size: 13))
        }
        .opacity(isBusy ? 0.5 : 1)
        .padding(.horizontal, 10)
        .frame(maxWidth: .infinity)
        .frame(height: Theme.Size.controlMd)
        .fieldChrome(isFocused: (isFieldFocused || drawsFocus) && !isBusy)
        .onTapGesture { isFieldFocused = true }
        .disabled(isBusy)
    }

    // MARK: Actions at the right

    /// Locked: « Réessayer ». Otherwise the actions at rest, kept in the layout while the editor
    /// is open (hidden) so the words keep their width; only « Créer une clé ↗ » shows then.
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
        } else {
            ZStack(alignment: .topTrailing) {
                restActions
                    .opacity(isEditing ? 0 : 1)
                    .allowsHitTesting(!isEditing)
                    .accessibilityHidden(isEditing)
                if isEditing {
                    getKeyLink
                }
            }
        }
    }

    @ViewBuilder
    private var restActions: some View {
        HStack(spacing: Theme.Space.s2) {
            if key.kind == .linear, key.saved {
                // A key for the same Linear workspace takes the old one's place.
                getKeyLink
                Button(action: edit) {
                    Label(tr("Ajouter une clé"), systemImage: "key")
                }
                .buttonStyle(.window(.secondary, size: .sm))
                .disabled(isBusy)
                .fixedSize()
                .help(tr("La clé d’un autre workspace Linear, ou une nouvelle clé pour l’un de ceux-ci."))
            } else if key.saved {
                Button(tr("Remplacer"), action: edit)
                    .buttonStyle(.window(.secondary, size: .sm))
                    .disabled(isBusy)
                    .fixedSize()
                Button(tr("Retirer")) { isConfirmingRemoval = true }
                    .buttonStyle(.window(.quiet, size: .sm))
                    .disabled(isBusy)
                    .fixedSize()
            } else {
                getKeyLink
                Button(action: edit) {
                    Label(tr("Ajouter la clé"), systemImage: "key")
                }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
            }
        }
    }

    /// « Créer une clé ↗ » : the service's page, in the browser.
    @ViewBuilder
    private var getKeyLink: some View {
        if let url = URL(string: key.whereToGet), url.scheme == "https" {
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

    // MARK: Doing

    private var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    private var editorAnimation: Animation? { reduceMotion ? nil : .easeOut(duration: 0.15) }

    /// « Ajouter la clé », « Remplacer », or a jump here: the editor, its field focused.
    private func edit() {
        guard !key.locked, !isBusy else { return }
        error = nil
        if !isEditing {
            withAnimation(editorAnimation) { isEditing = true }
        }
        // Once the field exists.
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(50))
            isFieldFocused = true
        }
    }

    /// « Annuler », Escape: the editor closes, what was pasted goes.
    private func cancel() {
        guard !isBusy else { return }
        text = ""
        error = nil
        isFieldFocused = false
        withAnimation(editorAnimation) { isEditing = false }
    }

    /// The core checks the key with its service (network) before saving it: the caller runs it
    /// off the main thread. Saved: the editor closes, the state above says so. Refused: the
    /// error under the field, the key kept so a typo can be fixed.
    private func save() {
        let candidate = trimmed
        guard !candidate.isEmpty, !isBusy else { return }
        isBusy = true
        error = nil
        Task {
            let failure = await onSave(candidate)
            isBusy = false
            if let failure {
                error = failure
                try? await Task.sleep(for: .milliseconds(30))
                isFieldFocused = true
            } else {
                text = ""
                withAnimation(editorAnimation) { isEditing = false }
            }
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

    private func remove(_ connection: LinearConnectionView) {
        guard !isBusy else { return }
        isBusy = true
        error = nil
        Task {
            error = await onRemoveConnection(connection.id)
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
        ControlSection(
            title: tr("Choix du projet"),
            hint: tr("Chaque étape ne sert que si les précédentes n’ont pas tranché. La demande et la liste des workspaces ne quittent le Mac que vers les services activés ici.")
        ) {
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
                        subtitle: SettingsIndex.replySuggestion.subtitle,
                        hint: setting?.detail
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

/// A step: its place in the cascade, its name with what it sends under a « ? » (or why it cannot
/// run, in full), then its switch.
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
            SettingsRowText(title: step.name, subtitle: step.isProblem ? step.detail : nil, hint: step.isProblem ? nil : step.detail)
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

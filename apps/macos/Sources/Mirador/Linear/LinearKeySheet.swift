import AppKit
import MiradorCore
import SwiftUI

/// « Ajouter un workspace Linear », over the Linear page: a personal key pasted, checked with
/// Linear by the core, then saved next to the others (Réglages › Clés API lists them). A key opens
/// one Linear workspace: its issues join the page.
struct LinearKeySheet: View {
    /// The key's page in Linear (« Créer une clé ↗ »); nil until read.
    var info: ApiKeyView?
    let save: (String) async -> LinearKeyOutcome
    /// Saved: the core's sentence (« Connecté à Atelier Nord. »).
    let onDone: (String) -> Void
    let onCancel: () -> Void

    @State private var text = ""
    @State private var isBusy = false
    @State private var error: String?
    @FocusState private var isFieldFocused: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    init(
        info: ApiKeyView?,
        save: @escaping (String) async -> LinearKeyOutcome,
        onDone: @escaping (String) -> Void,
        onCancel: @escaping () -> Void,
        previewText: String = "",
        previewError: String? = nil
    ) {
        self.info = info
        self.save = save
        self.onDone = onDone
        self.onCancel = onCancel
        _text = State(initialValue: previewText)
        _error = State(initialValue: previewError)
    }

    private var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: Theme.Space.s2) {
                Text(tr("Ajouter un workspace Linear"))
                    .font(.system(size: 17, weight: .semibold))
                    .foregroundStyle(Palette.ink)
                Text(tr("Une clé personnelle Linear ouvre un seul workspace Linear : ses issues s’ajoutent à cette page, avec celles des autres clés. Mirador la vérifie auprès de Linear, puis la garde dans le trousseau."))
                    .font(.system(size: 13))
                    .lineSpacing(Theme.LineSpacing.body)
                    .foregroundStyle(Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.bottom, Theme.Space.s4)

            field

            if let error {
                Label {
                    Text(error)
                        .fixedSize(horizontal: false, vertical: true)
                } icon: {
                    Image(systemName: "exclamationmark.triangle")
                        .symbolRenderingMode(.hierarchical)
                }
                .font(.calloutText)
                .foregroundStyle(Palette.danger)
                .padding(.top, Theme.Space.s2)
            }

            HStack(spacing: Theme.Space.s2) {
                getKeyLink
                Spacer(minLength: Theme.Space.s3)
                Button(tr("Annuler"), action: onCancel)
                    .buttonStyle(.window(.secondary))
                    .keyboardShortcut(.cancelAction)
                    .disabled(isBusy)
                    .fixedSize()
                Button(action: submit) {
                    ZStack {
                        Text(tr("Ajouter"))
                            .opacity(isBusy ? 0 : 1)
                        Label {
                            Text(tr("Vérification…"))
                        } icon: {
                            BusyIndicator(size: 11, color: Palette.onRun)
                        }
                        .opacity(isBusy ? 1 : 0)
                        .accessibilityHidden(!isBusy)
                    }
                }
                .buttonStyle(.window(.accent))
                .keyboardShortcut(.defaultAction)
                .disabled(trimmed.isEmpty)
                .allowsHitTesting(!isBusy)
                .fixedSize()
            }
            .padding(.top, Theme.Space.s6)
        }
        .padding(24)
        .frame(width: 480, alignment: .leading)
        .background(Palette.paper)
        .onAppear { isFieldFocused = true }
    }

    /// A key icon, then the key as dots. Return adds it.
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
                    SecureField(tr("Clé Linear"), text: $text, prompt: Text(prompt).foregroundStyle(Palette.ink3))
                        .textFieldStyle(.plain)
                        .foregroundStyle(Palette.ink)
                        .focused($isFieldFocused)
                        .onSubmit(submit)
                        .accessibilityLabel(tr("Clé Linear"))
                }
            }
            .font(.system(size: 13))
        }
        .opacity(isBusy ? 0.5 : 1)
        .padding(.horizontal, 10)
        .frame(maxWidth: .infinity)
        .frame(height: Theme.Size.controlMd)
        .fieldChrome(isFocused: isFieldFocused && !isBusy)
        .onTapGesture { isFieldFocused = true }
        .disabled(isBusy)
    }

    private var prompt: String { tr("Coller la clé \(info?.name ?? "Linear")") }

    /// « Créer une clé ↗ » : Linear's page for personal keys, in the browser.
    @ViewBuilder
    private var getKeyLink: some View {
        if let info, let url = URL(string: info.whereToGet), url.scheme == "https" {
            Button {
                NSWorkspace.shared.open(url)
            } label: {
                OpenLinkLabel(title: info.getKeyLabel)
            }
            .buttonStyle(.window(.quiet, size: .sm))
            .help(url.host() ?? info.whereToGet)
            .fixedSize()
        }
    }

    private func submit() {
        let key = trimmed
        guard !key.isEmpty, !isBusy else { return }
        isBusy = true
        error = nil
        Task {
            let outcome = await save(key)
            isBusy = false
            switch outcome {
            case .connected(let message):
                text = ""
                onDone(message)
            case .refused(let message):
                error = message
                isFieldFocused = true
            }
        }
    }
}
